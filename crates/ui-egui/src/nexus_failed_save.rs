//! NexusOffice: a save that failed, said in full. The status bar has room for the beginning of the
//! sentence only, and what to do next is at its end; so while the bar shows it cut short, all of
//! it is in a box just above, clear of the notices over the window's bottom edge.

use egui::{CornerRadius, Id, Rect, Stroke, Vec2, pos2, vec2};

use crate::theme::{self, Tokens};

/// The widest the box gets, and what it keeps clear of the window's sides, the bar and a notice.
const WIDEST: f32 = 460.0;
const BESIDE: f32 = 12.0;
const GAP: f32 = 6.0;
const PAD: Vec2 = vec2(12.0, 10.0);
/// The text's lines, with room for Vietnamese marks above and below the letters in any font.
const SIZE: f32 = 13.0;
const LINE: f32 = 19.0;

/// How long the sentence stays on the status bar, in milliseconds: long enough to read it all.
pub(crate) const LINGER_MS: f64 = 20_000.0;

/// Where the box was painted in the pass of that number.
#[derive(Clone, Copy)]
struct Painted(u64, Rect);

fn id() -> Id {
    Id::unique("nexus_failed_save")
}

/// The box with the whole of `message`, which the bar at `bar` shows from `left` cut short. It is
/// only painted: pointer and keyboard go on to the slide, and a screen reader has the whole
/// sentence from the bar's live text.
pub(crate) fn show_whole(ctx: &egui::Context, message: &str, left: f32, bar: Rect) {
    let t = Tokens::get(ctx);
    let window = ctx.content_rect().shrink2(vec2(BESIDE, 0.0));
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, id()));
    let width = WIDEST.min(window.width()) - 2.0 * PAD.x;
    let look = egui::TextFormat { line_height: Some(LINE), ..egui::TextFormat::simple(theme::font(SIZE), t.text) };
    let mut job = egui::text::LayoutJob::single_section(message.to_owned(), look);
    job.wrap.max_width = width;
    let text = painter.layout_job(job);
    let size = text.size() + 2.0 * PAD;
    let left = left.min(window.right() - size.x).max(window.left());
    let area = Rect::from_min_size(pos2(left, bar.top() - GAP - size.y), size);
    painter.rect(area, CornerRadius::same(6), t.card, Stroke::new(1.0, t.card_border), egui::StrokeKind::Inside);
    let edge = Rect::from_min_max(area.min + vec2(0.0, 6.0), pos2(area.left() + 3.0, area.bottom() - 6.0));
    painter.rect_filled(edge, 1.5, t.accent);
    painter.galley(area.min + PAD, text, t.text);
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(id(), Painted(pass, area)));
}

/// How far above the window's bottom edge a notice belongs: `usual`, or over the box when this
/// pass painted one.
pub(crate) fn notice_lift(ctx: &egui::Context, usual: f32) -> f32 {
    let pass = ctx.cumulative_pass_nr();
    match ctx.data(|d| d.get_temp::<Painted>(id())) {
        Some(Painted(at, area)) if at == pass => usual.max(ctx.content_rect().bottom() - area.top() + GAP),
        _ => usual,
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::{Services, SlideApp};

    /// The texts painted to their end, each with where.
    fn painted(shape: &egui::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Text(text) if !text.galley.elided => out.push((text.galley.text().to_owned(), text.visual_bounding_rect())),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| painted(shape, out)),
            _ => {}
        }
    }

    /// What the app says when a save ran out of disk, as the engine words it.
    fn disk_full() -> String {
        let code = if cfg!(windows) { 112 } else { 28 };
        format!("Couldn't save Báo cáo doanh thu tháng 12.pptx: /x/Báo cáo doanh thu tháng 12.pptx: No space left (os error {code})")
    }

    /// The window, `width` points wide, in Vietnamese with the notice about missing fonts up.
    fn with_a_notice(width: f32) -> Harness<'static, SlideApp> {
        let mut app = SlideApp::new(deckcraft_engine::Session::with_new(), Services::default());
        app.ui.language = crate::i18n::Language::Vi;
        let mut h = Harness::builder().with_size(vec2(width, 768.0)).build_ui_state(
            |ui, app: &mut SlideApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            app,
        );
        h.run_steps(2);
        let fonts = ["Qqq Nonexistent Sans".to_string(), "Qqq Nonexistent Serif".to_string()];
        h.state_mut().notify(crate::toast::missing_fonts_message_in(crate::i18n::Language::Vi, &fonts).unwrap());
        h.run_steps(3);
        h
    }

    fn notice(h: &Harness<'_, SlideApp>) -> Rect {
        h.ctx.memory(|m| m.area_rect(Id::unique("toast"))).unwrap()
    }

    /// The disk is full while the notice about missing fonts is up: what to do next is on the
    /// screen in a window of any usual width, above the bar and clear of that notice, and a screen
    /// reader says all of it once.
    #[test]
    fn a_failed_save_can_be_read_to_its_end() {
        for width in [900.0, 1366.0] {
            let mut h = with_a_notice(width);
            let before = notice(&h);
            h.state_mut().set_status(disk_full());
            h.run_steps(3);
            let said = h.state_mut().fresh_status().unwrap();
            assert!(said.ends_with("Lưu thành để lưu sang ổ khác."), "{said}");
            let mut texts = Vec::new();
            h.output().shapes.iter().for_each(|clipped| painted(&clipped.shape, &mut texts));
            let whole = texts.iter().find(|(text, _)| *text == said).unwrap_or_else(|| panic!("all of it is shown at {width}: {texts:?}")).1;
            let window = h.ctx.content_rect();
            assert!(window.contains_rect(whole) && whole.bottom() < window.bottom() - 28.0, "inside, above the bar: {whole:?}");
            let toast = notice(&h);
            assert!(window.contains_rect(toast) && !toast.intersects(whole.expand2(PAD)), "{width}: {toast:?} over {whole:?}");
            assert_eq!(h.query_all_by_value(&said).count(), 1, "a screen reader says it whole, once");
            // Said and gone: the notice is back where it was.
            h.state_mut().set_status("Đã lưu");
            h.run_steps(3);
            assert_eq!(notice(&h).bottom(), before.bottom());
        }
    }

    /// It stays long enough to be read; what fits the bar goes as soon as it did.
    #[test]
    fn a_failed_save_stays_longer_than_other_messages() {
        let mut app = SlideApp::new(deckcraft_engine::Session::with_new(), Services::default());
        app.ui.language = crate::i18n::Language::Vi;
        let ago = crate::now_ms() - LINGER_MS / 2.0;
        app.status = Some((disk_full(), ago));
        assert!(app.fresh_status().is_some());
        app.status = Some(("Copied".into(), ago));
        assert!(app.fresh_status().is_none());
    }
}
