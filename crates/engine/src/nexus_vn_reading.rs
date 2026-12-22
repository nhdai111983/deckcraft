//! NexusOffice: whether text in an old Vietnamese font (`.VnTime`, `VNI-Times`…) really is in the
//! old encoding, or was typed in Unicode over that font (Unikey in an old file).
//!
//! The letters alone often don't say: `Có` is Unicode for "có" and TCVN3 for "cú". So each word is
//! read both ways and scored: a reading that isn't spelled like a Vietnamese syllable counts for
//! nothing, one that is counts a little, an everyday word counts more. Text where both readings
//! do equally well is left to the rest of the document ([`Votes`]).

use std::collections::HashSet;
use std::sync::LazyLock;

use crate::nexus_vn_legacy::{Legacy, VOWELS, looks_unicode, to_unicode};

/// What a piece of text turned out to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reading {
    /// Unicode already: converting it would garble it.
    Unicode,
    /// The old encoding.
    Legacy,
    /// It could be either.
    Unclear,
    /// Plain ASCII: the same in both.
    Plain,
}

/// What the clear pieces of a document in each encoding's fonts are, to settle the unclear ones.
#[derive(Clone, Copy, Default, Debug)]
pub struct Votes {
    tcvn3: Count,
    vni: Count,
}

#[derive(Clone, Copy, Default, Debug)]
struct Count {
    unicode: usize,
    legacy: usize,
}

impl Votes {
    pub fn add(&mut self, legacy: Legacy, r: Reading) {
        let count = match legacy {
            Legacy::Tcvn3 => &mut self.tcvn3,
            Legacy::Vni => &mut self.vni,
        };
        match r {
            Reading::Unicode => count.unicode += 1,
            Reading::Legacy => count.legacy += 1,
            Reading::Unclear | Reading::Plain => {}
        }
    }

    /// Whether text in a font of `legacy` that reads as `r` is to be left as it is. Unclear text
    /// follows the majority; with none, the font's name is believed.
    pub fn keep(&self, legacy: Legacy, r: Reading) -> bool {
        let count = match legacy {
            Legacy::Tcvn3 => self.tcvn3,
            Legacy::Vni => self.vni,
        };
        match r {
            Reading::Unicode => true,
            Reading::Legacy | Reading::Plain => false,
            Reading::Unclear => count.unicode > count.legacy,
        }
    }
}

/// How `s`, in a font of the `legacy` encoding, reads.
pub fn reading(s: &str, legacy: Legacy) -> Reading {
    if s.is_ascii() {
        return Reading::Plain;
    }
    if looks_unicode(s) {
        return Reading::Unicode;
    }
    let (mut unicode, mut old) = (0usize, 0usize);
    // Signs up to U+00FF stay in the word: the old encodings use them as letters.
    let between = |c: char| c.is_whitespace() || (c.is_ascii() && !c.is_ascii_alphabetic()) || (c > '\u{FF}' && !c.is_alphabetic());
    for word in s.split(between) {
        if word.is_ascii() {
            continue;
        }
        let as_unicode = score(word);
        let converted = to_unicode(word, legacy, false);
        if converted == word {
            // The encoding has no code for these letters (à in TCVN3), or reads them the same.
            if as_unicode > 0 && word.chars().any(|c| !c.is_ascii() && !same_in_both(c)) {
                unicode += as_unicode;
            }
            continue;
        }
        unicode += as_unicode;
        old += score(&converted);
        // A sign inside a word (`§`, `®`, `¸`) is a letter only in the old encoding.
        if word.chars().count() > 1 && word.chars().any(|c| !c.is_ascii() && split_vowel(c).is_none()) {
            old += 1;
        }
    }
    match unicode.cmp(&old) {
        std::cmp::Ordering::Greater => Reading::Unicode,
        std::cmp::Ordering::Less => Reading::Legacy,
        std::cmp::Ordering::Equal => Reading::Unclear,
    }
}

/// The letters an old encoding writes with the same character as Unicode.
fn same_in_both(c: char) -> bool {
    matches!(c, 'ý' | 'í' | 'ì' | 'Í' | 'Ì')
}

/// An everyday word counts 3, another possible syllable 1, anything else 0.
fn score(word: &str) -> usize {
    let lower = word.to_lowercase();
    if EVERYDAY.contains(lower.as_str()) { 3 } else { usize::from(is_syllable(&lower)) }
}

/// A vowel without its tone, and the tone's place in [`VOWELS`] (0: none).
fn split_vowel(c: char) -> Option<(char, usize)> {
    let c = c.to_lowercase().next().unwrap_or(c);
    VOWELS.iter().find_map(|row| {
        let tone = row.chars().position(|v| v == c)?;
        row.chars().next().map(|base| (base, tone))
    })
}

/// Whether `word` (lowercase) is spelled like a Vietnamese syllable: a first consonant, a rime
/// that exists, at most one tone, and the tones a final c, ch, p or t takes.
fn is_syllable(word: &str) -> bool {
    let mut plain = String::with_capacity(word.len());
    let (mut tone, mut tones) = (0, 0);
    for c in word.chars() {
        match split_vowel(c) {
            Some((base, t)) => {
                plain.push(base);
                if t > 0 {
                    tone = t;
                    tones += 1;
                }
            }
            None if c.is_ascii_lowercase() || c == 'đ' => plain.push(c),
            None => return false,
        }
    }
    if tones > 1 {
        return false;
    }
    let stopped = plain.ends_with(['c', 'p', 't']) || plain.ends_with("ch");
    // Only the acute and the dot below go with a stop.
    if stopped && !matches!(tone, 4 | 5) {
        return false;
    }
    ONSETS.split(' ').chain([""]).any(|onset| {
        plain.strip_prefix(onset).is_some_and(|rime| {
            let front = rime.starts_with(['e', 'ê', 'i', 'y']);
            let fits = match onset {
                "k" | "gh" | "ngh" => front,
                "c" | "ng" => !front,
                "g" => !front || rime.starts_with('i'),
                _ => true,
            };
            fits && KNOWN_RIMES.contains(rime)
        })
    })
}

static EVERYDAY: LazyLock<HashSet<&str>> = LazyLock::new(|| COMMON.split(' ').collect());
static KNOWN_RIMES: LazyLock<HashSet<&str>> = LazyLock::new(|| RIMES.split(' ').collect());

const ONSETS: &str = "b c ch d đ g gh gi h k kh l m n ng ngh nh p ph qu r s t th tr v x";

/// The rimes of Vietnamese, without tones.
const RIMES: &str = "a ac ach ai am an ang anh ao ap at au ay ăc ăm ăn ăng ăp ăt âc âm ân âng âp ât âu ây \
e ec em en eng eo ep et ê êch êm ên ênh êp êt êu i ich im in inh ip it iu ia iêc iêm iên iêng iêp iêt iêu \
o oc oi om on ong op ot oa oac oach oai oam oan oang oanh oao oat oay oăc oăm oăn oăng oăt oe oen oeo oet \
ô ôc ôi ôm ôn ông ôp ôt ơ ơi ơm ơn ơp ơt u uc ui um un ung up ut ua uôc uôi uôm uôn uông uôt uê uêch uênh uơ \
uy uya uych uyên uyêt uynh uyt uyu uân uâng uât uây ư ưc ưi ưng ưt ưu ưa ươc ươi ươm ươn ương ươp ươt ươu \
y ych yêm yên yêng yêt yêu ynh yt";

/// Everyday words, most of them from office papers, that carry a mark.
const COMMON: &str = "biên biết bà bàn bác bán báo bên bí bùi bút bước bạn bản bảng bảo bảy bấm bắc bắt bằng bệnh bị bỏ bố bốn bộ bớt bởi \
chiếc chiều chuyển cháu cháy chèn chép chí chín chính chú chúng chưa chất chậm chẵn chỉ chị chồng chỗ chủ chứ chức chữ \
chữa cuối cá các cách cái cáo cát cân còn có cô công cùng căn cũ cũng cơ cả cấp cần cầu cắt cố cộng cột cụ của cứ cửa \
duyệt dài dán dòng dù dùng dương dưới dạ dấu dầu dịch dụng dừng dự dựng ghế giày giá giám giáo giúp giảm giấy giống giới \
giờ giữa gái gì góc gói góp gạo gọi gốc gồm gỗ gỡ gửi hiểm hiểu hiện hoà hoàn hoàng hoá hoạ hoạch hoả hoặc huyện huế \
huỳnh hà hàng hành hình hòa hóa hôm hơn hạn hạnh hải hết họ họa học họp hỏa hỏi hồ hồng hội hộp hợp khoá khoản khoẻ khá \
khác khách khám khí khó khóa không khấu khỏe khối kiếm kiến kiểm kèm kính ký kế kết kỳ kỹ loá loại luôn luật là làm lá \
lãi lê lên lí lúc lý lĩnh lưu lương lượng lượt lại lạnh lấy lần lập lẻ lỗ lỗi lớn lớp lời lợi lục muốn mà màu máy mã mãi \
mét mình môi mũ mươi mười mấy mẫu mẹ mọi mối mỗi một mới mời mở mục nghiêng nghiệp nghìn nghĩ nghĩa nghỉ nghị ngoài \
nguyễn ngàn ngày ngân ngô người ngắn ngồi ngủ ngừng nhiều nhiệm nhà nhân nhé nhì nhìn nhóm như nhưng nhất nhận nhập nhỏ \
nhớ những nào này nâu nên nó nói nóng nút năm nơi nước nẵng nếu nền nối nổ nội nợ nửa pháp phân phép phê phí phím phòng \
phó phóng phú phúc phút phường phạm phải phần phẩm phận phố phụ quyết quyền quà quá quên quý quả quản quần quận quốc quỹ \
rõ rất rồi rộng sách sáng sáu séc sĩ sơ sơn sản sắt sẽ số sống sổ sở sức sửa sự thiết thiếu thiệu thoại thoả thuý thuật \
thuế thuốc thành tháng thép thêm thì thích thôi thông thùng thúc thúy thơ thư thưởng thấp thất thấy thầy thế thể thị \
thịt thỏa thống thủ thứ thức thực tiết tiền toà toàn toán triệu trách trái trên trình trí trích tròn trăm trước trường \
trưởng trạng trả trấn trần trắng trị trống tuần tuệ tuổi tài tàu tác tám tâm tây tên tìm tình tí tích tím tính tòa tôi \
tý tăng tư tại tạm tạp tấn tế tệp tỉ tỉnh tốc tối tốt tồn tổ tổng tới tờ từ từng tự tỷ uống uỷ viên viết việc viện việt \
và vàng vào vâng vì vô võ vùng văn vũ vải vẫn vậy về vị vốn với vở vợ vụ xoá xuất xuống xám xây xã xét xóa xăng xấu yêu \
à á án áo ô ông ý ăn đang đen đi điều điện đà đá đánh đâu đã đêm đích đó đóng đông đúng đơn đưa đường được đất đầu đậm \
đặng đến đề đều để địa định đọc đỏ đốc đồng đổi đỗ độc đủ đứng ấn ấy ốm ở ủy ứng ừ";

#[cfg(test)]
mod tests {
    use super::*;

    /// Short Unicode words that are also words in the old encodings (Có → "Cú", Không →
    /// "Khụng"…) are known for Unicode on their own.
    #[test]
    fn short_unicode_words_are_known() {
        for word in ["Có", "Không", "Tên", "Giá", "Tháng", "Bo góc…", "“Khác”", "Cách làm"] {
            for legacy in [Legacy::Tcvn3, Legacy::Vni] {
                assert_eq!(reading(word, legacy), Reading::Unicode, "{word} {legacy:?}");
            }
        }
    }

    /// The same words written in the old encodings are still read as such.
    #[test]
    fn short_old_words_are_still_converted() {
        for word in ["Cã", "Kh«ng", "Tªn", "Gi¸", "Th¸ng", "Sè", "céng", "§¬n vÞ"] {
            assert_eq!(reading(word, Legacy::Tcvn3), Reading::Legacy, "{word}");
        }
        for word in ["Coù", "Khoâng", "Teân", "Giaù", "Thaùng", "Soá", "coäng", "Ñôn vò"] {
            assert_eq!(reading(word, Legacy::Vni), Reading::Legacy, "{word}");
        }
    }

    /// A word that is as good either way (`mét`: "mét", or TCVN3 for "một") follows the rest of the
    /// document, and the font's name when there is nothing else.
    #[test]
    fn an_unclear_word_follows_the_document() {
        assert_eq!(reading("mét", Legacy::Tcvn3), Reading::Unclear);
        let mut votes = Votes::default();
        assert!(!votes.keep(Legacy::Tcvn3, Reading::Unclear), "the font's name is believed");
        votes.add(Legacy::Tcvn3, Reading::Unicode);
        assert!(!votes.keep(Legacy::Vni, Reading::Unclear), "each encoding on its own");
        assert!(votes.keep(Legacy::Tcvn3, Reading::Unclear));
        votes.add(Legacy::Tcvn3, Reading::Legacy);
        assert!(!votes.keep(Legacy::Tcvn3, Reading::Unclear), "an even split believes the font too");
        assert!(!votes.keep(Legacy::Tcvn3, Reading::Plain), "plain text only changes font");
    }
}
