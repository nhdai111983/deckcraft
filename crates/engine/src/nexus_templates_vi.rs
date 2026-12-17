//! NexusOffice (W1.3): Vietnamese office presentations — a monthly report, a weekly staff
//! meeting and an internal training session. Written in Vietnamese (our own text) as starters of
//! the same shape as upstream's (`templates.rs`), so `file.new {"template": "vi.…"}` builds them
//! the same way; `file.templatesVi` lists them. They stay out of upstream's File › New gallery,
//! which shows its own starters by name.

use crate::templates::{SlideSeed, Starter};

/// One template of the Home gallery.
#[derive(Clone, Copy, Debug)]
pub struct TemplateInfo {
    /// The `file.new` template name.
    pub id: &'static str,
    /// Its name, as the gallery shows it.
    pub name: &'static str,
    /// The gallery group.
    pub group: &'static str,
    /// Words people search for it by, without marks.
    pub keywords: &'static str,
}

const WORK: &str = "Họp, báo cáo, đào tạo";

/// The templates, in gallery order.
pub const CATALOG: [TemplateInfo; 3] = [
    TemplateInfo { id: "vi.baocaothang", name: "Báo cáo tháng", group: WORK, keywords: "bao cao thang ket qua kinh doanh" },
    TemplateInfo { id: "vi.giaoban", name: "Họp giao ban", group: WORK, keywords: "hop giao ban tuan cong viec" },
    TemplateInfo { id: "vi.daotao", name: "Đào tạo nội bộ", group: WORK, keywords: "dao tao noi bo bai giang huong dan" },
];

const fn seed(layout: &'static str, title: &'static str, bodies: &'static [&'static str], notes: &'static str) -> SlideSeed {
    SlideSeed { layout, title, bodies, notes }
}

/// The starters behind [`CATALOG`], named by their ids.
pub const STARTERS: &[Starter] = &[
    Starter {
        name: "vi.baocaothang",
        summary: "Báo cáo kết quả tháng: số liệu chính, việc đã làm, khó khăn và kế hoạch tháng tới",
        theme: "Harbor",
        slides: &[
            seed(
                "title",
                "Báo cáo kết quả tháng …/20…",
                &["[Tên phòng, ban] · [Người trình bày]"],
                "Mở đầu bằng một câu: tháng này đạt hay chưa đạt mục tiêu.",
            ),
            seed(
                "titleAndContent",
                "Số liệu chính",
                &["Doanh thu: … triệu đồng (… % kế hoạch)\n\tSo với tháng trước: tăng/giảm … %\nKhách hàng mới: …\nChi phí: … triệu đồng"],
                "Nêu con số trước, giải thích sau.",
            ),
            seed(
                "twoContent",
                "Việc đã làm và chưa làm",
                &["Đã hoàn thành\n\t[Việc 1]\n\t[Việc 2]", "Chưa hoàn thành\n\t[Việc 3] — lý do\n\t[Việc 4] — lý do"],
                "",
            ),
            seed("titleAndContent", "Khó khăn, vướng mắc", &["[Khó khăn 1] → đề xuất xử lý\n[Khó khăn 2] → cần lãnh đạo hỗ trợ"], ""),
            seed(
                "titleAndContent",
                "Kế hoạch tháng tới",
                &["Mục tiêu: …\nNhiệm vụ trọng tâm\n\t[Nhiệm vụ] — người phụ trách — hạn\n\t[Nhiệm vụ] — người phụ trách — hạn"],
                "",
            ),
            seed("title", "Xin cảm ơn", &["Câu hỏi và ý kiến góp ý"], ""),
        ],
    },
    Starter {
        name: "vi.giaoban",
        summary: "Họp giao ban tuần: việc tuần qua, việc tuần này, cần quyết định gì",
        theme: "Meadow",
        slides: &[
            seed("title", "Họp giao ban tuần …", &["Ngày … tháng … năm 20… · [Phòng họp]"], ""),
            seed(
                "titleAndContent",
                "Nội dung họp",
                &["Kết quả tuần qua\nViệc tuần này\nVấn đề cần quyết định\nPhân công"],
                "Giữ mỗi phần dưới 10 phút.",
            ),
            seed(
                "twoContent",
                "Tuần qua và tuần này",
                &["Tuần qua\n\t[Việc đã xong]\n\t[Việc chậm] — vì sao", "Tuần này\n\t[Việc] — [người làm]\n\t[Việc] — [người làm]"],
                "",
            ),
            seed("titleAndContent", "Cần quyết định", &["[Vấn đề 1]: phương án A / phương án B\n[Vấn đề 2]: …"], ""),
            seed("titleAndContent", "Kết luận và phân công", &["[Việc] — [người phụ trách] — hạn …/…\n[Việc] — [người phụ trách] — hạn …/…"], ""),
        ],
    },
    Starter {
        name: "vi.daotao",
        summary: "Buổi đào tạo nội bộ: mục tiêu, nội dung, thực hành và kiểm tra lại",
        theme: "Paper",
        slides: &[
            seed("title", "[Tên chuyên đề đào tạo]", &["Đào tạo nội bộ · [Giảng viên] · [Ngày]"], ""),
            seed(
                "titleAndContent",
                "Sau buổi học, anh chị sẽ",
                &["Hiểu [khái niệm chính]\nLàm được [kỹ năng]\n\tTheo đúng quy trình của công ty\nBiết hỏi ai khi gặp vướng mắc"],
                "",
            ),
            seed("sectionHeader", "Phần 1: Kiến thức", &["Khái niệm, quy định liên quan"], ""),
            seed("titleAndContent", "Những điểm chính", &["[Điểm 1]\n[Điểm 2]\n[Điểm 3]"], "Mỗi điểm một ví dụ từ công việc thật."),
            seed("sectionHeader", "Phần 2: Thực hành", &["Làm theo từng bước"], ""),
            seed("titleAndContent", "Các bước", &["Bước 1: …\nBước 2: …\nBước 3: …"], ""),
            seed("titleAndContent", "Kiểm tra nhanh", &["[Câu hỏi 1]\n[Câu hỏi 2]\n[Câu hỏi 3]"], ""),
            seed("title", "Cảm ơn anh chị", &["Tài liệu tham khảo: [đường dẫn]"], ""),
        ],
    },
];

#[cfg(test)]
mod tests;
