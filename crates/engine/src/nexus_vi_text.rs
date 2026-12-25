//! NexusOffice: which paragraphs read as Vietnamese though their text is marked English.
//!
//! Most Vietnamese documents are written in a Word whose language is English, so their text says
//! `en-US` and an English speller underlined "Hà Nội, ngày 15 tháng 10". The proofing library
//! already lets a paragraph with enough letters of its own (`ơ`, `ư`, `ộ`…) pass; a short one often
//! has none ("Máy tính xách tay", "Ngày báo giá"). Here its words are read as syllables instead:
//! Vietnamese is written one syllable a word, and few syllables are possible.

/// A vowel's six tones, its unmarked form first.
const VOWELS: [&str; 12] = ["aàáảãạ", "ăằắẳẵặ", "âầấẩẫậ", "eèéẻẽẹ", "êềếểễệ", "iìíỉĩị", "oòóỏõọ", "ôồốổỗộ", "ơờớởỡợ", "uùúủũụ", "ưừứửữự", "yỳýỷỹỵ"];

/// What can come before the vowels, longest first.
const ONSETS: [&str; 27] = [
    "ngh", "ch", "gh", "gi", "kh", "ng", "nh", "ph", "qu", "th", "tr", "b", "c", "d", "đ", "g", "h", "k", "l", "m", "n", "p", "r", "s", "t", "v", "x",
];

/// Every rime (vowels and final consonant) of a syllable, without its tone.
const RIMES: &str = " a ac ach ai am an ang anh ao ap at au ay ăc ăm ăn ăng ăp ăt âc âm ân âng âp ât âu ây e ec em en eng eo ep et \
ê êch êm ên ênh êp êt êu i ia ich iêc iêm iên iêng iêp iêt iêu im in inh ip it iu o oa oac oach oai oam oan oang oanh oao oap oat oay oăc \
oăm oăn oăng oăt oc oe oen oeo oet oi om on ong oong op ot ô ôc ôi ôm ôn ông ôp ôt ơ ơi ơm ơn ơp ơt u ua uân uâng uât uây uc uê uêch uênh \
ui um un ung uôc uôi uôm uôn uông uôt up ut uy uya uych uyên uyêt uynh uyt uyu uơ ư ưa ưc ưi ưm ưn ưng ươc ươi ươm ươn ương ươp ươt ươu ưt \
ưu y yêm yên yêng yêt yêu ";

/// `c` without its tone, and whether it had one or is a letter English lacks.
fn plain(c: char) -> (char, bool) {
    VOWELS.iter().find(|v| v.contains(c)).and_then(|v| v.chars().next()).map_or((c, c == 'đ'), |base| (base, base != c || !base.is_ascii()))
}

/// Whether `word` (lowercase) can be a Vietnamese syllable, and whether it carries a mark.
fn syllable(word: &str) -> (bool, bool) {
    // The longest syllable, "nghiêng", has seven letters.
    if word.chars().count() > 7 {
        return (false, !word.is_ascii());
    }
    let mut marked = false;
    let base: String = word
        .chars()
        .map(|c| {
            let (b, m) = plain(c);
            marked |= m;
            b
        })
        .collect();
    let rime = |r: &str| !r.is_empty() && RIMES.contains(&format!(" {r} "));
    // "gì", "gìn": the onset's own i is the vowel.
    let fits = rime(&base) || ONSETS.iter().any(|o| base.strip_prefix(o).is_some_and(rime)) || base.strip_prefix('g').is_some_and(rime);
    (fits, marked || !base.is_ascii())
}

/// Whether a paragraph reads as Vietnamese: it has marked words, every one of them a possible
/// syllable, and so are at least three in four of all its words. Capitals (`STT`, `GTGT`), numbers
/// and codes don't count either way.
pub fn reads_vietnamese(text: &str) -> bool {
    let (mut words, mut fitting, mut marked) = (0usize, 0usize, 0usize);
    // The first words tell; a very long paragraph isn't read to its end.
    for w in text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(200) {
        if w.chars().any(char::is_numeric) || (w.is_ascii() && w.chars().all(char::is_uppercase)) {
            continue;
        }
        let (fits, mark) = syllable(&w.to_lowercase());
        if mark && !fits {
            return false;
        }
        words += 1;
        fitting += usize::from(fits);
        marked += usize::from(mark);
    }
    marked > 0 && fitting * 4 >= words * 3
}

#[cfg(test)]
mod tests {
    use super::reads_vietnamese;

    #[test]
    fn short_vietnamese_lines_read_as_vietnamese_and_others_do_not() {
        for vi in [
            "Máy tính xách tay",
            "Ngày báo giá: 15 tháng 10 năm 2026",
            "Hà Nội, ngày 15 tháng 10 năm 2026",
            "Tên hàng hóa",
            "Số tiền bằng chữ: Một trăm hai mươi bảy triệu đồng (chưa gồm thuế GTGT).",
            "Nghiêng quá, gìn giữ, khuỷu tay, quyển sách",
        ] {
            assert!(reads_vietnamese(vi), "{vi}");
        }
        for other in
            ["", "The quarterly report", "Le déjeuner à la carte", "A café in Hà Nội with friends and family", "Résumé", "naïve façade", "STT 12"]
        {
            assert!(!reads_vietnamese(other), "{other}");
        }
    }
}
