//! NexusOffice: Vietnamese text written in the 8-bit encodings that came before Unicode, read
//! back as Unicode.
//!
//! Older Vietnamese documents were typed with fonts that put Vietnamese letters on the places of
//! Western European ones. A file keeps those Western letters, so without the old font the text
//! reads as `TiÕng ViÖt` or `Tieáng Vieät`. Two encodings cover nearly all such files:
//!
//! - **TCVN3** (TCVN 5712:1993, the "VN3" table, also called ABC): one byte per letter. Fonts are
//!   named `.Vn…`. Only lowercase letters with marks have codes; uppercase text uses the same
//!   codes with an all-capitals font, whose name ends in `H` (`.VnTimeH`).
//! - **VNI** (VNI-Windows): a base letter followed by a mark character. Fonts are named `VNI-…`.
//!
//! The tables come from the published layout of each encoding (TCVN 5712:1993 for TCVN3), not from
//! another program. Characters a table doesn't name are kept as they are.

/// The vowels with their tone marks, in the order: none, grave, hook above, tilde, acute, dot
/// below.
pub(crate) const VOWELS: [&str; 12] =
    ["aàảãáạ", "ăằẳẵắặ", "âầẩẫấậ", "eèẻẽéẹ", "êềểễếệ", "iìỉĩíị", "oòỏõóọ", "ôồổỗốộ", "ơờởỡớợ", "uùủũúụ", "ưừửữứự", "yỳỷỹýỵ"];

/// A vowel row of [`VOWELS`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    A,
    ABreve,
    ACirc,
    E,
    ECirc,
    I,
    O,
    OCirc,
    OHorn,
    U,
    UHorn,
    Y,
}

/// The tone marks, in [`VOWELS`] order after "none".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tone {
    Grave = 1,
    Hook = 2,
    Tilde = 3,
    Acute = 4,
    Dot = 5,
}

/// The letter of `row` with `tone` (or none), lowercase.
fn letter(row: Row, tone: Option<Tone>) -> char {
    let col = tone.map_or(0, |t| t as usize);
    VOWELS.get(row as usize).and_then(|r| r.chars().nth(col)).unwrap_or('?')
}

/// The legacy encodings this module reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Legacy {
    Tcvn3,
    Vni,
}

impl Legacy {
    /// The name used in parameters and results.
    pub fn name(self) -> &'static str {
        match self {
            Legacy::Tcvn3 => "tcvn3",
            Legacy::Vni => "vni",
        }
    }
}

/// The legacy encoding a font's name says it uses, and whether it is an all-capitals font.
/// `.VnTime` → TCVN3, `.VnTimeH` → TCVN3 in capitals, `VNI-Times` → VNI.
pub fn legacy_of_font(name: &str) -> Option<(Legacy, bool)> {
    let name = name.trim();
    let lower = name.to_ascii_lowercase();
    if lower.starts_with(".vn") && name.len() > 3 {
        return Some((Legacy::Tcvn3, name.ends_with('H')));
    }
    let vni = lower.strip_prefix("vni").is_some_and(|rest| rest.starts_with(['-', ' ', '_']) && rest.len() > 1);
    vni.then_some((Legacy::Vni, false))
}

/// Whether `s` already holds Unicode Vietnamese: a letter (ă đ ĩ ũ ơ ư, a vowel with a tone mark
/// below or a hook) or a combining tone mark that no TCVN3 or VNI byte can stand for. Such text
/// was typed (or converted) after the file left the old fonts, and converting it again would garble
/// it (`á` read as TCVN3 becomes `ỏ`).
pub fn looks_unicode(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c as u32,
            0x0102
                | 0x0103
                | 0x0110
                | 0x0111
                | 0x0128
                | 0x0129
                | 0x0168
                | 0x0169
                | 0x01A0
                | 0x01A1
                | 0x01AF
                | 0x01B0
                | 0x0300
                | 0x0301
                | 0x0303
                | 0x0309
                | 0x0323
                | 0x1EA0..=0x1EF9
        )
    })
}

/// The Unicode font that takes the place of a legacy one: the same kind of face.
pub fn unicode_font_for(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("narrow") {
        "Arial Narrow"
    } else if ["arial", "helve", "univers", "swiss"].iter().any(|k| lower.contains(k)) {
        "Arial"
    } else if lower.contains("cour") {
        "Courier New"
    } else {
        "Times New Roman"
    }
}

/// One TCVN3 letter, as Unicode (lowercase). `c` is the character a file keeps for the byte: the
/// bytes TCVN3 uses (0xA1–0xFE) read as the same Latin-1 character.
fn tcvn3_char(c: char) -> Option<char> {
    use Row::*;
    use Tone::*;
    let toned = |row, tone| Some(letter(row, Some(tone)));
    match c as u32 {
        0xA1 => Some('Ă'),
        0xA2 => Some('Â'),
        0xA3 => Some('Ê'),
        0xA4 => Some('Ô'),
        0xA5 => Some('Ơ'),
        0xA6 => Some('Ư'),
        0xA7 => Some('Đ'),
        0xA8 => Some('ă'),
        0xA9 => Some('â'),
        0xAA => Some('ê'),
        0xAB => Some('ô'),
        0xAC => Some('ơ'),
        0xAD => Some('ư'),
        0xAE => Some('đ'),
        0xB5 => toned(A, Grave),
        0xB6 => toned(A, Hook),
        0xB7 => toned(A, Tilde),
        0xB8 => toned(A, Acute),
        0xB9 => toned(A, Dot),
        0xBB => toned(ABreve, Grave),
        0xBC => toned(ABreve, Hook),
        0xBD => toned(ABreve, Tilde),
        0xBE => toned(ABreve, Acute),
        0xC6 => toned(ABreve, Dot),
        0xC7 => toned(ACirc, Grave),
        0xC8 => toned(ACirc, Hook),
        0xC9 => toned(ACirc, Tilde),
        0xCA => toned(ACirc, Acute),
        0xCB => toned(ACirc, Dot),
        0xCC => toned(E, Grave),
        0xCE => toned(E, Hook),
        0xCF => toned(E, Tilde),
        0xD0 => toned(E, Acute),
        0xD1 => toned(E, Dot),
        0xD2 => toned(ECirc, Grave),
        0xD3 => toned(ECirc, Hook),
        0xD4 => toned(ECirc, Tilde),
        0xD5 => toned(ECirc, Acute),
        0xD6 => toned(ECirc, Dot),
        0xD7 => toned(I, Grave),
        0xD8 => toned(I, Hook),
        0xDC => toned(I, Tilde),
        0xDD => toned(I, Acute),
        0xDE => toned(I, Dot),
        0xDF => toned(O, Grave),
        0xE1 => toned(O, Hook),
        0xE2 => toned(O, Tilde),
        0xE3 => toned(O, Acute),
        0xE4 => toned(O, Dot),
        0xE5 => toned(OCirc, Grave),
        0xE6 => toned(OCirc, Hook),
        0xE7 => toned(OCirc, Tilde),
        0xE8 => toned(OCirc, Acute),
        0xE9 => toned(OCirc, Dot),
        0xEA => toned(OHorn, Grave),
        0xEB => toned(OHorn, Hook),
        0xEC => toned(OHorn, Tilde),
        0xED => toned(OHorn, Acute),
        0xEE => toned(OHorn, Dot),
        0xEF => toned(U, Grave),
        0xF1 => toned(U, Hook),
        0xF2 => toned(U, Tilde),
        0xF3 => toned(U, Acute),
        0xF4 => toned(U, Dot),
        0xF5 => toned(UHorn, Grave),
        0xF6 => toned(UHorn, Hook),
        0xF7 => toned(UHorn, Tilde),
        0xF8 => toned(UHorn, Acute),
        0xF9 => toned(UHorn, Dot),
        0xFA => toned(Y, Grave),
        0xFB => toned(Y, Hook),
        0xFC => toned(Y, Tilde),
        0xFD => toned(Y, Acute),
        0xFE => toned(Y, Dot),
        _ => None,
    }
}

/// TCVN3 text as Unicode. `capitals`: the text was in an all-capitals font (`.VnTimeH`), so it is
/// shown in capitals.
pub fn tcvn3_to_unicode(s: &str, capitals: bool) -> String {
    let out: String = s.chars().map(|c| tcvn3_char(c).unwrap_or(c)).collect();
    if capitals { out.to_uppercase() } else { out }
}

/// What a VNI mark character adds to the letter before it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mark {
    /// A tone mark on its own.
    Tone(Tone),
    /// The circumflex (â ê ô), with a tone or none.
    Circ(Option<Tone>),
    /// The breve (ă), with a tone or none.
    Breve(Option<Tone>),
}

/// A VNI mark character, either case.
fn vni_mark(c: char) -> Option<Mark> {
    use Tone::{Acute, Dot, Grave, Hook, Tilde};
    Some(match c.to_lowercase().next().unwrap_or(c) {
        'ù' => Mark::Tone(Acute),
        'ø' => Mark::Tone(Grave),
        'û' => Mark::Tone(Hook),
        'õ' => Mark::Tone(Tilde),
        'ï' => Mark::Tone(Dot),
        'â' => Mark::Circ(None),
        'á' => Mark::Circ(Some(Acute)),
        'à' => Mark::Circ(Some(Grave)),
        'å' => Mark::Circ(Some(Hook)),
        'ã' => Mark::Circ(Some(Tilde)),
        'ä' => Mark::Circ(Some(Dot)),
        'ê' => Mark::Breve(None),
        'é' => Mark::Breve(Some(Acute)),
        'è' => Mark::Breve(Some(Grave)),
        'ú' => Mark::Breve(Some(Hook)),
        'ü' => Mark::Breve(Some(Tilde)),
        'ë' => Mark::Breve(Some(Dot)),
        _ => return None,
    })
}

/// A VNI letter that stands alone (lowercase form): ơ, ư, đ and i with a tone.
fn vni_single(c: char) -> Option<char> {
    Some(match c {
        'ô' => 'ơ',
        'ö' => 'ư',
        'ñ' => 'đ',
        'í' => 'í',
        'ì' => 'ì',
        'æ' => 'ỉ',
        'ó' => 'ĩ',
        'ò' => 'ị',
        _ => return None,
    })
}

/// The vowel row a VNI base letter starts (lowercase), before any mark.
fn vni_base(c: char) -> Option<Row> {
    Some(match c {
        'a' => Row::A,
        'e' => Row::E,
        'o' => Row::O,
        'u' => Row::U,
        'y' => Row::Y,
        'i' => Row::I,
        'ô' => Row::OHorn,
        'ö' => Row::UHorn,
        _ => return None,
    })
}

/// The letter a VNI base and mark make, if the mark belongs on that base.
fn vni_join(row: Row, mark: Mark) -> Option<char> {
    match (row, mark) {
        (_, Mark::Tone(t)) => Some(letter(row, Some(t))),
        (Row::A, Mark::Circ(t)) => Some(letter(Row::ACirc, t)),
        (Row::E, Mark::Circ(t)) => Some(letter(Row::ECirc, t)),
        (Row::O, Mark::Circ(t)) => Some(letter(Row::OCirc, t)),
        (Row::A, Mark::Breve(t)) => Some(letter(Row::ABreve, t)),
        _ => None,
    }
}

/// `c` in the case of `like`.
fn cased(c: char, like: char) -> String {
    if like.is_uppercase() { c.to_uppercase().collect() } else { c.to_string() }
}

/// VNI text as Unicode. The base letter decides the case of the result.
pub fn vni_to_unicode(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let lower = c.to_lowercase().next().unwrap_or(c);
        let joined = vni_base(lower).and_then(|row| chars.get(i + 1).and_then(|&m| vni_mark(m)).and_then(|mark| vni_join(row, mark)));
        if let Some(j) = joined {
            out.push_str(&cased(j, c));
            i += 2;
            continue;
        }
        match vni_single(lower) {
            Some(single) => out.push_str(&cased(single, c)),
            None => out.push(c),
        }
        i += 1;
    }
    out
}

/// Text in `legacy` as Unicode.
pub fn to_unicode(s: &str, legacy: Legacy, capitals: bool) -> String {
    match legacy {
        Legacy::Tcvn3 => tcvn3_to_unicode(s, capitals),
        Legacy::Vni => vni_to_unicode(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Typical TCVN3 text reads as the Vietnamese it was typed as; plain ASCII stays.
    #[test]
    fn tcvn3_reads_back_as_vietnamese() {
        assert_eq!(tcvn3_to_unicode("Céng hoµ x· héi chñ nghÜa ViÖt Nam", false), "Cộng hoà xã hội chủ nghĩa Việt Nam");
        assert_eq!(tcvn3_to_unicode("§éc lËp - Tù do - H¹nh phóc", false), "Độc lập - Tự do - Hạnh phúc");
        assert_eq!(tcvn3_to_unicode("Quy\u{00D5}t \u{00AE}\u{00DE}nh s\u{00E8} 12/Q\u{00A7}", false), "Quyết định số 12/QĐ");
        assert_eq!(tcvn3_to_unicode("\u{00AE}\u{00AD}\u{00EE}c ng\u{00AD}\u{00EA}i", false), "được người");
        assert_eq!(tcvn3_to_unicode("Plain ASCII 123", false), "Plain ASCII 123");
    }

    /// An all-capitals font's text comes out in capitals, marks and all.
    #[test]
    fn tcvn3_capital_fonts_give_capitals() {
        assert_eq!(tcvn3_to_unicode("quyÕt \u{00AE}\u{00DE}nh", true), "QUYẾT ĐỊNH");
    }

    /// Typical VNI text reads back, in both cases; a mark that can't go on the letter before it is
    /// left alone.
    #[test]
    fn vni_reads_back_as_vietnamese() {
        assert_eq!(vni_to_unicode("Tieáng Vieät coù daáu"), "Tiếng Việt có dấu");
        assert_eq!(vni_to_unicode("ñöôïc ngöôøi nhö theá naøo"), "được người như thế nào");
        assert_eq!(vni_to_unicode("Naêm hoïc, baèng, chæ, nghóa, vò trí"), "Năm học, bằng, chỉ, nghĩa, vị trí");
        assert_eq!(vni_to_unicode("COÄNG HOØA XAÕ HOÄI CHUÛ NGHÓA VIEÄT NAM"), "CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM");
        assert_eq!(vni_to_unicode("ÑOÄC LAÄP - TÖÏ DO"), "ĐỘC LẬP - TỰ DO");
        assert_eq!(vni_to_unicode("Plain 123"), "Plain 123");
    }

    /// Fonts name their encoding; anything else is left to Unicode.
    #[test]
    fn fonts_name_their_encoding() {
        assert_eq!(legacy_of_font(".VnTime"), Some((Legacy::Tcvn3, false)));
        assert_eq!(legacy_of_font(".VnTimeH"), Some((Legacy::Tcvn3, true)));
        assert_eq!(legacy_of_font("VNI-Times"), Some((Legacy::Vni, false)));
        assert_eq!(legacy_of_font("Times New Roman"), None);
        assert_eq!(legacy_of_font("Vni"), None);
        assert_eq!(unicode_font_for(".VnArial NarrowH"), "Arial Narrow");
        assert_eq!(unicode_font_for("VNI-Helve"), "Arial");
        assert_eq!(unicode_font_for(".VnTime"), "Times New Roman");
    }
}
