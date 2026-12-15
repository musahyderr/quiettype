//! Simplified → Traditional Chinese, for Cantonese. SenseVoice hears Cantonese well but writes
//! Simplified characters (两周), while Hong Kong writes Traditional (兩週). On the test clips
//! this alone took errors from 35% to 3%.
//!
//! Uses OpenCC's tables (Apache 2.0, assets/opencc/): first the longest matching phrase (some
//! Simplified characters stand for different Traditional ones depending on the word), then
//! character by character.

use std::collections::HashMap;
use std::sync::OnceLock;

const CHARACTERS: &str = include_str!("../../assets/opencc/STCharacters.txt");
const PHRASES: &str = include_str!("../../assets/opencc/STPhrases.txt");

struct Tables {
    chars: HashMap<char, &'static str>,
    phrases: HashMap<&'static str, &'static str>,
    /// The longest phrase, in characters.
    longest: usize,
}

/// `"两\t兩 倆"` → ("两", "兩"): the first choice is the usual one.
fn entries(table: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    table.lines().filter_map(|l| {
        let (from, to) = l.split_once('\t')?;
        Some((from, to.split(' ').next()?))
    })
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let chars = entries(CHARACTERS).filter_map(|(f, t)| Some((f.chars().next()?, t))).collect();
        let phrases: HashMap<_, _> = entries(PHRASES).collect();
        let longest = phrases.keys().map(|k| k.chars().count()).max().unwrap_or(1);
        Tables { chars, phrases, longest }
    })
}

/// Rewrites Simplified Chinese in Traditional characters; everything else passes through.
pub fn to_traditional(text: &str) -> String {
    let t = tables();
    let chars: Vec<char> = text.chars().collect();
    // Byte offset of each character, to look phrases up as slices of `text`.
    let offsets: Vec<usize> = text.char_indices().map(|(i, _)| i).chain(std::iter::once(text.len())).collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let phrase = (2..=t.longest.min(chars.len() - i))
            .rev()
            .find_map(|n| t.phrases.get(&text[offsets[i]..offsets[i + n]]).map(|to| (n, *to)));
        match phrase {
            Some((n, to)) => {
                out.push_str(to);
                i += n;
            }
            None => {
                match t.chars.get(&chars[i]) {
                    Some(to) => out.push_str(to),
                    None => out.push(chars[i]),
                }
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::to_traditional;

    #[test]
    fn simplified_becomes_traditional() {
        assert_eq!(to_traditional("在短短两周内美军就解放了南法"), "在短短兩週內美軍就解放了南法");
        assert_eq!(to_traditional("史密斯飞船已经取消"), "史密斯飛船已經取消");
    }

    #[test]
    fn other_text_passes_through() {
        assert_eq!(to_traditional("Hello, 123!"), "Hello, 123!");
        assert_eq!(to_traditional("繁體字"), "繁體字");
        assert_eq!(to_traditional(""), "");
    }
}
