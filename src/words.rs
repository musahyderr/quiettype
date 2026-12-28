//! Block 13: your word list. Names and terms mello should spell your way.
//!
//! It's a plain text file, `words.txt` in mello's data folder (`mello --words` opens it):
//!
//! ```text
//! # Lines starting with # are notes.
//! Priya Raman          ← a word or name: mello listens out for it and spells it like this
//! NEET
//! Aisha -> Ayesha     ← a fix: whenever mello writes "Aisha", it types "Ayesha" instead
//! ```
//!
//! Words are used twice:
//! 1. **Before**: the speech engine is told about them, so it leans towards them when it is unsure.
//! 2. **After**: the text is tidied, so fixes are applied and listed words get your capitals
//!    ("neet" becomes "NEET").
//!
//! The file is read again for every dictation, so a saved change works straight away.

use std::path::{Path, PathBuf};

/// What's in your word list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WordList {
    /// Words and names to listen out for, spelled the way you want them.
    pub words: Vec<String>,
    /// `(heard, wanted)` pairs from `heard -> wanted` lines.
    pub fixes: Vec<(String, String)>,
}

impl WordList {
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.fixes.is_empty()
    }
}

/// The longest word or phrase kept. A whole paragraph pasted by mistake isn't a word.
const MAX_LEN: usize = 60;
/// The most words handed to the speech engine. Very long lists make it slower and
/// more likely to "hear" a listed word that wasn't said.
pub const MAX_WORDS: usize = 200;

/// Reads the list from its text.
pub fn parse(text: &str) -> WordList {
    let mut list = WordList::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix('\\').unwrap_or(line);
        if let Some((heard, wanted)) = line.split_once("->") {
            let (heard, wanted) = (tidy(heard), tidy(wanted));
            if !heard.is_empty() && !wanted.is_empty() && fits(&heard) && fits(&wanted) {
                add_word(&mut list.words, &wanted);
                list.fixes.push((heard, wanted));
            }
        } else {
            let word = tidy(line);
            if !word.is_empty() && fits(&word) {
                add_word(&mut list.words, &word);
            }
        }
    }
    list
}

/// Counted in letters, not bytes: a Hindi letter takes three.
fn fits(text: &str) -> bool {
    text.chars().count() <= MAX_LEN
}

/// A line that starts with # is a note, so a word such as "#Team" is written "\\#Team".
fn escaped(text: &str) -> String {
    if text.starts_with(['#', '\\']) { format!("\\{text}") } else { text.to_string() }
}

/// Squeezes runs of spaces into one.
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Adds `word` unless it is already there (in any capitals).
fn add_word(words: &mut Vec<String>, word: &str) {
    if !words.iter().any(|w| same_text(w, word)) {
        words.push(word.to_string());
    }
}

/// Reads the list from a file. A missing file is an empty list; an unreadable one is
/// reported and treated as empty, so dictation still works.
pub fn load(path: &Path) -> WordList {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => WordList::default(),
        Err(e) => {
            eprintln!("  (couldn't read your word list {}: {e})", path.display());
            WordList::default()
        }
    }
}

/// Where your word list lives.
pub fn path() -> PathBuf {
    crate::paths::data_dir().join("words.txt")
}

/// What a new word list starts with.
pub const STARTER: &str = "\
# Your mello word list.
# Add names and words that mello gets wrong, one per line, spelled the way you want them.
# Save the file, and the next thing you dictate uses them. No restart needed.
#
# If mello keeps writing a name a different way, add a fix line:
#   what mello writes -> what you want
#
# Examples (remove the # to use one):
# Priya Raman
# NEET
# Aisha -> Ayesha
";

/// Makes the file if needed and opens it in Notepad.
pub fn open_in_editor() -> anyhow::Result<PathBuf> {
    let path = path();
    if !path.exists() {
        std::fs::write(&path, STARTER)?;
    }
    crate::system::open(crate::system::Place::TextFile(&path))?;
    Ok(path)
}

/// Tidies dictated text with the list: fixes first, then your capitals for listed words.
/// Only whole words are touched: "Priya" never changes "Priyanka".
pub fn apply(text: &str, list: &WordList) -> String {
    let mut out = text.to_string();
    for (heard, wanted) in &list.fixes {
        out = replace_whole(&out, heard, wanted);
    }
    for word in &list.words {
        out = replace_whole(&out, word, word);
    }
    out
}

/// The list as the app window edits it: the plain words and the fixes, each in the order
/// they are in the file (a fix's wanted spelling isn't repeated as a plain word).
pub fn for_editing(text: &str) -> (Vec<String>, Vec<(String, String)>) {
    let list = parse(text);
    let plain = list.words.into_iter().filter(|w| !list.fixes.iter().any(|(_, wanted)| same_text(w, wanted))).collect();
    (plain, list.fixes)
}

/// Writes the list back as a file: the usual notes at the top, then one word per line, then
/// one fix per line. Empty and too-long entries are left out, as `parse` would.
pub fn to_text(words: &[String], fixes: &[(String, String)]) -> String {
    let ok = |t: &str| !t.is_empty() && fits(t) && !t.contains("->");
    let mut out = String::from(STARTER);
    out.push('\n');
    for w in words.iter().map(|w| tidy(w)).filter(|w| ok(w)) {
        out.push_str(&escaped(&w));
        out.push('\n');
    }
    for (heard, wanted) in fixes.iter().map(|(h, w)| (tidy(h), tidy(w))) {
        if ok(&heard) && ok(&wanted) {
            out.push_str(&format!("{} -> {wanted}\n", escaped(&heard)));
        }
    }
    out
}

/// The same text, ignoring capitals.
fn same_text(a: &str, b: &str) -> bool {
    a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase))
}

/// Part of a word? Letters, digits and the joining marks some scripts use. An apostrophe
/// isn't, so "priya's" becomes "Priya's".
fn in_word(c: char) -> bool {
    c.is_alphanumeric() || c == '\u{200C}' || c == '\u{200D}'
}

/// Replaces every whole-word, any-capitals match of `find` in `text` with `with`.
fn replace_whole(text: &str, find: &str, with: &str) -> String {
    let n = find.chars().count();
    if n == 0 {
        return text.to_string();
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let end = i + n;
        let fits = end <= chars.len()
            && (i == 0 || !in_word(chars[i - 1].1))
            && (end == chars.len() || !in_word(chars[end].1))
            && same_text(&slice(text, &chars, i, end), find);
        if fits {
            out.push_str(with);
            i = end;
        } else {
            out.push(chars[i].1);
            i += 1;
        }
    }
    out
}

/// The text between char positions `from` and `to`.
fn slice(text: &str, chars: &[(usize, char)], from: usize, to: usize) -> String {
    let start = chars[from].0;
    let end = chars.get(to).map_or(text.len(), |c| c.0);
    text[start..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_words_fixes_and_skips_notes() {
        let list = parse("# a note\n\n  Priya   Raman \nNEET\nAisha -> Ayesha\nneet\n");
        assert_eq!(list.words, vec!["Priya Raman", "NEET", "Ayesha"], "no duplicates, any capitals");
        assert_eq!(list.fixes, vec![("Aisha".to_string(), "Ayesha".to_string())]);
    }

    #[test]
    fn audit_everything_saved_comes_back() {
        let words: Vec<String> = ["#Team", &"क".repeat(20), &"क".repeat(21), "a  b", &"x".repeat(60)].map(String::from).to_vec();
        let fixes = vec![("#tag".to_string(), "Tag".to_string())];
        let (back, back_fixes) = for_editing(&to_text(&words, &fixes));
        let lost: Vec<_> = words.iter().map(|w| tidy(w)).filter(|w| !back.contains(w)).collect();
        assert!(lost.is_empty() && back_fixes == fixes, "lost: {lost:?}, fixes: {back_fixes:?}");
        let many: Vec<String> = (0..260).map(|i| format!("word{i}")).collect();
        assert_eq!(for_editing(&to_text(&many, &[])).0.len(), 260, "a long list loses its end");
    }

    #[test]
    fn the_window_round_trips_the_list() {
        let words = vec!["Priya Raman".to_string(), " NEET ".to_string(), String::new(), "a -> b".to_string()];
        let fixes = vec![("Aisha".to_string(), "Ayesha".to_string()), ("half".to_string(), String::new())];
        let text = to_text(&words, &fixes);
        let (plain, fixes_back) = for_editing(&text);
        assert_eq!(plain, vec!["Priya Raman", "NEET"], "blank and arrow lines are dropped");
        assert_eq!(fixes_back, vec![("Aisha".to_string(), "Ayesha".to_string())]);
        assert_eq!(parse(&text).words, vec!["Priya Raman", "NEET", "Ayesha"]);
    }

    #[test]
    fn the_starter_file_is_an_empty_list() {
        assert!(parse(STARTER).is_empty());
    }

    #[test]
    fn half_fixes_and_huge_lines_are_ignored() {
        let long = "x".repeat(MAX_LEN + 1);
        let list = parse(&format!("-> Ayesha\nAisha ->\n{long}\n"));
        assert!(list.is_empty(), "{list:?}");
    }

    #[test]
    fn list_is_capped() {
        let text: String = (0..MAX_WORDS + 50).map(|i| format!("word{i}\n")).collect();
        assert_eq!(parse(&text).words.len(), MAX_WORDS + 50, "all are kept; the voice is given the first {MAX_WORDS}");
    }

    #[test]
    fn fixes_and_capitals_apply_to_whole_words_only() {
        let list = parse("NEET\nAisha -> Ayesha\nPriya\n");
        assert_eq!(apply("i passed neet, tell aisha.", &list), "i passed NEET, tell Ayesha.");
        assert_eq!(apply("Priyanka and NEETS stay", &list), "Priyanka and NEETS stay");
        assert_eq!(apply("priya's book", &list), "Priya's book");
    }

    #[test]
    fn phrases_and_other_scripts_work() {
        let list = parse("sherpa onnx -> sherpa-onnx\nकराची\n");
        assert_eq!(apply("I use Sherpa  onnx. Sherpa onnx!", &list), "I use Sherpa  onnx. sherpa-onnx!");
        assert_eq!(apply("मैं कराची में", &list), "मैं कराची में");
    }

    #[test]
    fn missing_file_is_an_empty_list() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load(&dir.path().join("nope.txt")).is_empty());
        std::fs::write(dir.path().join("w.txt"), "Priya\n").unwrap();
        assert_eq!(load(&dir.path().join("w.txt")).words, vec!["Priya"]);
    }

    #[test]
    fn empty_list_changes_nothing() {
        assert_eq!(apply("Hello there", &WordList::default()), "Hello there");
    }
}
