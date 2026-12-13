//! How wrong is a transcript? Word error rate (WER) and character error rate (CER).
//! Used by the language check (`examples/language_check.rs`) to decide which languages to offer.

/// Is `c` punctuation (in any script)? Letters, digits and combining marks (like the vowel
/// signs in Hindi, ि ा े) are not; removing those would break the words.
fn is_punctuation(c: char) -> bool {
    c.is_ascii_punctuation()
        || matches!(c as u32,
            0x2000..=0x206F     // general punctuation: “ ” ‘ ’ — … ‐
            | 0x3000..=0x303F   // CJK: 。 、 「 」
            | 0xFF01..=0xFF0F | 0xFF1A..=0xFF20 | 0xFF3B..=0xFF40 | 0xFF5B..=0xFF65) // full-width ， ！ ？
        || "।॥،؟؛۔«»¿¡·".contains(c)
}

/// Lowercase, punctuation removed, spaces squashed: so "Hello, World!" and "hello world" match.
/// Apostrophes vanish without a space ("don't" → "dont"); other punctuation becomes a space.
pub fn normalise(text: &str) -> String {
    let spaced: String = text
        .to_lowercase()
        .chars()
        .filter(|&c| c != '\'' && c != '’')
        .map(|c| if is_punctuation(c) { ' ' } else { c })
        .collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The fewest single-item changes (insert, delete, replace) that turn `a` into `b`.
fn edit_distance<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, y) in b.iter().enumerate() {
            let replace = prev[j] + usize::from(x != y);
            cur[j + 1] = replace.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

fn rate(errors: usize, reference_len: usize) -> f32 {
    if reference_len == 0 {
        return if errors == 0 { 0.0 } else { 1.0 };
    }
    errors as f32 / reference_len as f32
}

/// Word error rate: word changes needed ÷ words in the reference. 0.0 is perfect; 0.25 means
/// one word in four was wrong, missing or extra.
pub fn word_error_rate(reference: &str, hypothesis: &str) -> f32 {
    let (r, h) = (normalise(reference), normalise(hypothesis));
    let (r, h): (Vec<&str>, Vec<&str>) = (r.split(' ').filter(|w| !w.is_empty()).collect(), h.split(' ').filter(|w| !w.is_empty()).collect());
    rate(edit_distance(&r, &h), r.len())
}

/// Character error rate, ignoring spaces: for Chinese, Japanese and Thai, which don't put
/// spaces between words, so "words" can't be counted.
pub fn char_error_rate(reference: &str, hypothesis: &str) -> f32 {
    let chars = |t: &str| normalise(t).chars().filter(|c| !c.is_whitespace()).collect::<Vec<char>>();
    let (r, h) = (chars(reference), chars(hypothesis));
    rate(edit_distance(&r, &h), r.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_is_zero() {
        assert_eq!(word_error_rate("hello world", "hello world"), 0.0);
        assert_eq!(char_error_rate("你好世界", "你好世界"), 0.0);
    }

    #[test]
    fn one_wrong_word_in_four_is_quarter() {
        assert!((word_error_rate("the cat sat down", "the dog sat down") - 0.25).abs() < 1e-6);
        assert!((word_error_rate("the cat sat down", "the cat sat") - 0.25).abs() < 1e-6, "a missing word counts");
    }

    #[test]
    fn char_rate_ignores_spaces() {
        assert_eq!(char_error_rate("你好 世界", "你好世界"), 0.0);
        assert!((char_error_rate("你好世界", "你好世间") - 0.25).abs() < 1e-6);
    }

    #[test]
    fn normalise_strips_punctuation_in_every_script() {
        assert_eq!(normalise("Hello, World!"), "hello world");
        assert_eq!(normalise("नमस्ते, दुनिया।"), "नमस्ते दुनिया");
        assert_eq!(normalise("مرحبا، بالعالم؟"), "مرحبا بالعالم");
        assert_eq!(normalise("你好，世界。"), "你好 世界");
        assert_eq!(normalise("  many   spaces  "), "many spaces");
    }

    #[test]
    fn scores_compare_normalised_text() {
        assert_eq!(word_error_rate("Hello, world.", "hello world"), 0.0);
    }
}
