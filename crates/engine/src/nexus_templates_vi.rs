//! NexusOffice (W1.3): Vietnamese office presentations — a monthly report, a weekly staff
//! meeting, an internal training session, a company, a product, a project proposal, a business plan and
//! a lesson. Written in Vietnamese (our own text) as starters of
//! the same shape as upstream's (`templates.rs`), so `file.new {"template": "vi.…"}` builds them
//! the same way; `file.templatesVi` lists them. They stay out of upstream's File › New gallery,
//! which shows its own starters by name.

use crate::templates::{SlideSeed, Starter};

pub(crate) mod look;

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
const SALES: &str = "Giới thiệu, bán hàng";

/// The templates, in gallery order.
pub const CATALOG: [TemplateInfo; 8] = [
    TemplateInfo { id: "vi.baocaothang", name: "Báo cáo tháng", group: WORK, keywords: "bao cao thang ket qua kinh doanh" },
    TemplateInfo { id: "vi.giaoban", name: "Họp giao ban", group: WORK, keywords: "hop giao ban tuan cong viec" },
    TemplateInfo { id: "vi.daotao", name: "Đào tạo nội bộ", group: WORK, keywords: "dao tao noi bo bai giang huong dan" },
    TemplateInfo { id: "vi.gioithieu", name: "Giới thiệu công ty", group: SALES, keywords: "gioi thieu cong ty ho so nang luc" },
    TemplateInfo { id: "vi.sanpham", name: "Giới thiệu sản phẩm", group: SALES, keywords: "gioi thieu san pham dich vu chao hang" },
    TemplateInfo { id: "vi.dexuat", name: "Đề xuất dự án", group: WORK, keywords: "de xuat du an phe duyet kinh phi" },
    TemplateInfo { id: "vi.kinhdoanh", name: "Kế hoạch kinh doanh", group: WORK, keywords: "ke hoach kinh doanh nam muc tieu" },
    TemplateInfo { id: "vi.baigiang", name: "Bài giảng", group: WORK, keywords: "bai giang giao an lop hoc giao vien" },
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
    Starter {
        name: "vi.gioithieu",
        summary: "Giới thiệu công ty với khách hàng, đối tác: là ai, làm gì, vì sao nên chọn",
        theme: "Harbor",
        slides: &[
            seed("title", "[Tên công ty]", &["Hồ sơ giới thiệu · [Năm]"], "Giới thiệu bản thân trong một câu rồi vào ngay việc khách quan tâm."),
            seed(
                "titleAndContent",
                "Chúng tôi là ai",
                &["Thành lập năm …, trụ sở tại [địa điểm]\n[Số] nhân sự, [số] chi nhánh\nLĩnh vực chính: [lĩnh vực]\nTầm nhìn: [một câu]"],
                "",
            ),
            seed(
                "titleAndContent",
                "Chúng tôi làm gì",
                &["[Sản phẩm, dịch vụ 1]: [lợi ích chính]\n[Sản phẩm, dịch vụ 2]: [lợi ích chính]\n[Sản phẩm, dịch vụ 3]: [lợi ích chính]"],
                "",
            ),
            seed(
                "twoContent",
                "Vì sao khách chọn chúng tôi",
                &["Năng lực\n\t[Kinh nghiệm, chứng nhận]\n\t[Quy mô, thiết bị]", "Dịch vụ\n\t[Thời gian đáp ứng]\n\t[Bảo hành, hỗ trợ]"],
                "Mỗi ý kèm một con số hoặc ví dụ.",
            ),
            seed(
                "titleAndContent",
                "Khách hàng tiêu biểu",
                &["[Tên khách hàng] — [việc đã làm, kết quả]\n[Tên khách hàng] — [việc đã làm, kết quả]\n[Tên khách hàng] — [việc đã làm, kết quả]"],
                "Chỉ nêu tên khi khách hàng đã đồng ý.",
            ),
            seed("title", "Rất mong được hợp tác", &["[Họ tên] · [Điện thoại] · [Email]"], ""),
        ],
    },
    Starter {
        name: "vi.sanpham",
        summary: "Giới thiệu một sản phẩm: vấn đề của khách, cách giải quyết, giá và bước tiếp theo",
        theme: "Meadow",
        slides: &[
            seed("title", "[Tên sản phẩm]", &["[Một câu nói rõ sản phẩm giúp được gì]"], ""),
            seed(
                "titleAndContent",
                "Khách hàng đang gặp khó gì",
                &["[Khó khăn 1] — mất [thời gian, tiền]\n[Khó khăn 2]\n[Khó khăn 3]"],
                "Hỏi người nghe xem có đúng với họ không.",
            ),
            seed(
                "titleAndContent",
                "Sản phẩm giải quyết thế nào",
                &["[Tính năng 1] → [lợi ích]\n[Tính năng 2] → [lợi ích]\n[Tính năng 3] → [lợi ích]"],
                "Trình diễn trực tiếp nếu được.",
            ),
            seed(
                "twoContent",
                "Trước và sau khi dùng",
                &["Trước\n\t[Cách làm cũ]\n\t[Thời gian, chi phí]", "Sau\n\t[Cách làm mới]\n\t[Thời gian, chi phí]"],
                "",
            ),
            seed(
                "titleAndContent",
                "Giá và ưu đãi",
                &["Gói [tên]: … đồng/tháng — [gồm những gì]\nGói [tên]: … đồng/tháng — [gồm những gì]\nƯu đãi đến ngày …/…: [nội dung]"],
                "",
            ),
            seed("titleAndContent", "Bước tiếp theo", &["Dùng thử [số] ngày\nTriển khai trong [số] ngày\nLiên hệ: [họ tên, số điện thoại]"], ""),
        ],
    },
    Starter {
        name: "vi.dexuat",
        summary: "Trình một dự án để xin duyệt: lý do, phương án, kinh phí, tiến độ, rủi ro",
        theme: "Paper",
        slides: &[
            seed("title", "Đề xuất dự án [tên dự án]", &["[Đơn vị đề xuất] · [Người trình bày] · [Ngày]"], "Nói ngay điều cần được duyệt."),
            seed(
                "titleAndContent",
                "Tóm tắt đề xuất",
                &["Cần làm: [việc]\nLợi ích: [con số]\nKinh phí: … triệu đồng\nThời gian: từ …/… đến …/…"],
                "Người bận chỉ cần xem trang này.",
            ),
            seed(
                "titleAndContent",
                "Vì sao cần làm bây giờ",
                &["Hiện trạng: [số liệu]\nNếu không làm: [hậu quả]\nCơ hội: [thời điểm, chính sách, nhu cầu]"],
                "",
            ),
            seed(
                "twoContent",
                "Các phương án",
                &["Phương án A (đề xuất)\n\tƯu điểm: …\n\tChi phí: …", "Phương án B\n\tƯu điểm: …\n\tChi phí: …"],
                "",
            ),
            seed(
                "titleAndContent",
                "Tiến độ và kinh phí",
                &["Giai đoạn 1 (…/… – …/…): [việc] — … triệu\nGiai đoạn 2 (…/… – …/…): [việc] — … triệu\nGiai đoạn 3 (…/… – …/…): [việc] — … triệu"],
                "",
            ),
            seed("titleAndContent", "Rủi ro và cách xử lý", &["[Rủi ro 1] → [cách phòng, người lo]\n[Rủi ro 2] → [cách phòng, người lo]"], ""),
            seed("title", "Kính đề nghị phê duyệt", &["[Nội dung cụ thể cần duyệt]"], ""),
        ],
    },
    Starter {
        name: "vi.kinhdoanh",
        summary: "Kế hoạch kinh doanh năm: mục tiêu, khách hàng, cách bán, ngân sách, phân công",
        theme: "Harbor",
        slides: &[
            seed("title", "Kế hoạch kinh doanh năm 20…", &["[Công ty, phòng kinh doanh]"], ""),
            seed("titleAndContent", "Nhìn lại năm qua", &["Doanh thu: … tỷ đồng (… % kế hoạch)\nĐiều làm tốt: …\nĐiều chưa được: …"], ""),
            seed(
                "titleAndContent",
                "Mục tiêu năm nay",
                &["Doanh thu: … tỷ đồng, tăng … %\nKhách hàng mới: …\nLợi nhuận: … tỷ đồng"],
                "Mỗi mục tiêu có con số và thời hạn.",
            ),
            seed(
                "twoContent",
                "Khách hàng và đối thủ",
                &["Khách hàng chính\n\t[Nhóm khách, nhu cầu]\n\t[Khu vực]", "Đối thủ\n\t[Tên] — mạnh ở …\n\tTa hơn ở …"],
                "",
            ),
            seed(
                "titleAndContent",
                "Cách bán hàng",
                &["Kênh: [cửa hàng, trực tuyến, đại lý]\nTiếp thị: [hoạt động theo quý]\nChăm sóc khách cũ: [cách làm]"],
                "",
            ),
            seed(
                "titleAndContent",
                "Ngân sách và phân công",
                &["[Hạng mục] — … triệu — [người phụ trách]\n[Hạng mục] — … triệu — [người phụ trách]\nHọp kiểm tra: ngày … hằng tháng"],
                "",
            ),
            seed("title", "Cùng nhau đạt mục tiêu", &["Câu hỏi và góp ý"], ""),
        ],
    },
    Starter {
        name: "vi.baigiang",
        summary: "Bài giảng một tiết: ôn bài, bài mới, ví dụ, luyện tập, dặn dò",
        theme: "Meadow",
        slides: &[
            seed("title", "Bài …: [Tên bài học]", &["Môn … · Lớp … · Giáo viên: [Họ và tên]"], ""),
            seed("titleAndContent", "Ôn bài cũ", &["[Câu hỏi 1]\n[Câu hỏi 2]"], "Khoảng 5 phút."),
            seed("titleAndContent", "Mục tiêu bài học", &["Kiến thức: [học sinh hiểu được …]\nKỹ năng: [học sinh làm được …]\nThái độ: …"], ""),
            seed("sectionHeader", "Bài mới", &["[Tên phần 1]"], ""),
            seed("titleAndContent", "[Khái niệm chính]", &["[Định nghĩa ngắn gọn]\nVí dụ: …\nLưu ý: …"], "Cho học sinh nêu ví dụ trước khi chiếu."),
            seed("twoContent", "Ví dụ và luyện tập", &["Ví dụ\n\t[Đề bài]\n\t[Cách giải]", "Em hãy làm\n\t[Bài 1]\n\t[Bài 2]"], "Khoảng 15 phút."),
            seed(
                "titleAndContent",
                "Ghi nhớ và bài tập về nhà",
                &["[Điều cần nhớ 1]\n[Điều cần nhớ 2]\nBài tập: trang …, bài …\nChuẩn bị cho bài sau: …"],
                "",
            ),
        ],
    },
];

#[cfg(test)]
mod tests;
