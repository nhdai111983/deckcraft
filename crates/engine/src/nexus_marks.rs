//! NexusOffice: Find without diacritics, as people type in a hurry: "cong van" finds "Công văn",
//! "duong" finds "đường". A search that has a mark compares marks, in either spelling (one
//! character for "ố", or an "o" and its combining marks).

use icu_normalizer::DecomposingNormalizerBorrowed;

/// How two letters are compared.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Compare {
    pub case: bool,
    /// Compare diacritics.
    pub marks: bool,
}

impl Compare {
    /// For a search for `what`: marks count when the user asked, or typed one.
    pub fn new(what: &str, case: bool, marks: bool) -> Self {
        Compare { case, marks: marks || has_marks(what) }
    }
}

fn combining(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

fn decomposed(c: impl Iterator<Item = char>) -> impl Iterator<Item = char> {
    DecomposingNormalizerBorrowed::new_nfd().normalize_iter(c)
}

fn has_marks(s: &str) -> bool {
    !s.is_ascii() && decomposed(s.chars()).any(|c| combining(c) || matches!(c, 'đ' | 'Đ'))
}

/// A letter with the combining marks after it.
struct Letter {
    /// Where it is in the text, in characters.
    at: (usize, usize),
    /// What it is compared by.
    key: String,
}

fn letters(text: &[char], by: Compare) -> Vec<Letter> {
    let mut out: Vec<Letter> = Vec::with_capacity(text.len());
    let mut i = 0;
    while let Some(&c) = text.get(i) {
        let end = i + 1 + text.iter().skip(i + 1).take_while(|c| combining(**c)).count();
        let key = if end == i + 1 && c.is_ascii() {
            let c = if by.case { c } else { c.to_ascii_lowercase() };
            c.to_string()
        } else {
            let whole = text.iter().skip(i).take(end - i).copied();
            let kept = decomposed(whole).filter(|c| by.marks || !combining(*c)).map(|c| match c {
                'đ' if !by.marks => 'd',
                'Đ' if !by.marks => 'D',
                c => c,
            });
            if by.case { kept.collect() } else { kept.flat_map(char::to_lowercase).collect() }
        };
        out.push(Letter { at: (i, end), key });
        i = end;
    }
    out
}

/// Where `what` is in `text`, as character ranges that don't overlap. A match takes whole
/// letters, so no mark is left behind.
pub(crate) fn find(text: &[char], what: &[char], by: Compare) -> Vec<(usize, usize)> {
    let (text, what) = (letters(text, by), letters(what, by));
    let mut out = vec![];
    let mut i = 0;
    while !what.is_empty() && i + what.len() <= text.len() {
        let Some(part) = text.get(i..i + what.len()) else { break };
        if part.iter().zip(&what).all(|(a, b)| a.key == b.key)
            && let (Some(a), Some(b)) = (part.first(), part.last())
        {
            out.push((a.at.0, b.at.1));
            i += what.len();
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, what: &str, case: bool, marks: bool) -> Vec<String> {
        let t: Vec<char> = text.chars().collect();
        let w: Vec<char> = what.chars().collect();
        find(&t, &w, Compare::new(what, case, marks)).into_iter().map(|(a, b)| t[a..b].iter().collect()).collect()
    }

    /// "Nguyễn" with every mark a character of its own.
    const APART: &str = "Nguye\u{302}\u{303}n";

    #[test]
    fn plain_letters_find_marked_ones_whole() {
        assert_eq!(found(&format!("Nguyễn {APART} nguyen Nguyên"), "nguyen", false, false), ["Nguyễn", APART, "nguyen", "Nguyên"]);
        assert_eq!(found("Đường đi, d\u{75}\u{31B}\u{6F}\u{31B}\u{300}ng", "duong", false, false), ["Đường", "d\u{75}\u{31B}\u{6F}\u{31B}\u{300}ng"]);
        assert_eq!(found("Hà hà", "ha", true, false), ["hà"]);
        assert_eq!(found("Über café", "uber", false, false), ["Über"]);
    }

    #[test]
    fn a_mark_typed_or_asked_for_counts_in_either_spelling() {
        assert_eq!(found(&format!("Nguyễn {APART} Nguyên nguyen"), "nguyễn", false, false), ["Nguyễn", APART]);
        assert_eq!(found("đa đa\u{301} da", "đa", false, false), ["đa"]);
        assert_eq!(found("Công cong", "cong", false, true), ["cong"]);
    }
}
