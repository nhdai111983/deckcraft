//! NexusOffice: writing on slides while presenting. A pen, a highlighter and an eraser beside the
//! laser pointer; each slide keeps its own marks while the show moves about, and when the show
//! ends it asks whether to keep them. Kept marks become ink on their slides in one undo step
//! (`show.keepInk`).

use deckcraft_model::{Presentation, SlideId};
use egui::{Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use serde_json::{Value, json};

use super::Show;
use super::zoom::{lay_out_controls, norm_on_slide, slide_to_screen};
use crate::SlideApp;
use crate::dialogs::Dialog;
use crate::icons::{self, Icon};
use crate::theme::{self, Tokens};

/// What a drag on the slide does while the show's pen is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tip {
    #[default]
    Pen,
    Highlighter,
    Eraser,
}

/// The drawn buttons in the show's bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    Mark(Tip),
    Laser,
}

/// A line's width in slide points, so it looks the same during the show and on the slide.
const PEN_WIDTH: f32 = 2.0;
const HIGHLIGHTER_WIDTH: f32 = 12.0;
const HIGHLIGHTER: Color32 = Color32::from_rgb(0xFF, 0xE6, 0x00);
/// How solid highlighter ink is; the renderer draws kept ink the same.
const HIGHLIGHTER_ALPHA: u8 = 102;
/// The eraser's reach around the pointer, in screen points.
const ERASER_RADIUS: f32 = 12.0;
/// Side of a tool's picture in the show's bar.
pub(super) const TOOL_ICON: f32 = 20.0;

/// The show's bar laid out: each button with its text size, and the background or two behind them.
pub(super) struct Bars {
    pub(super) buttons: Vec<(Rect, f32)>,
    pub(super) pills: Vec<Rect>,
}

/// Lay the bar out in one row. In a window too narrow for that the tools (the controls without a
/// name) stand in a row of their own right above the rest.
pub(super) fn lay_out(full: Rect, sizes: (f32, f32), names: &[String], width_of: &dyn Fn(&str, f32) -> f32) -> Bars {
    let whole = lay_out_controls(full, sizes, names, width_of);
    let top = |rects: &[Rect]| rects.iter().map(|r| r.min.y).fold(f32::INFINITY, f32::min);
    if whole.buttons.iter().all(|r| r.min.y <= top(&whole.buttons)) {
        return Bars { buttons: whole.buttons.iter().map(|r| (*r, whole.text)).collect(), pills: vec![whole.pill] };
    }
    let (tools, words): (Vec<String>, Vec<String>) = names.iter().cloned().partition(|n| n.is_empty());
    let words = lay_out_controls(full, sizes, &words, width_of);
    let above = Rect::from_min_max(full.min, pos2(full.max.x, words.pill.min.y + BAR_GAP));
    let tools = lay_out_controls(above, sizes, &tools, width_of);
    let (mut w, mut d) = (words.buttons.iter(), tools.buttons.iter());
    let buttons =
        names.iter().filter_map(|n| if n.is_empty() { d.next().map(|r| (*r, tools.text)) } else { w.next().map(|r| (*r, words.text)) }).collect();
    Bars { buttons, pills: vec![words.pill, tools.pill] }
}

/// How far the tools' own row reaches into the space a bar keeps under it.
const BAR_GAP: f32 = 8.0;

/// One line, in parts of the slide's width and height.
struct Mark {
    points: Vec<Pos2>,
    highlighter: bool,
}

/// Everything written during a show.
#[derive(Default)]
pub(crate) struct Ink {
    pub(super) tip: Tip,
    /// The presentation the marks belong to.
    doc: u64,
    slides: Vec<(SlideId, Vec<Mark>)>,
    /// Marks on the black or white screen: gone with the slide, never kept.
    board: Vec<Mark>,
    /// Where the running drag last was; none between drags and off the slide.
    last: Option<Pos2>,
}

impl Ink {
    /// Whether any slide has marks to keep.
    pub(crate) fn has_marks(&self) -> bool {
        self.slides.iter().any(|(_, marks)| !marks.is_empty())
    }

    /// The show moved to another slide: that ends the line being drawn and empties the board.
    pub(crate) fn leave_slide(&mut self) {
        self.last = None;
        self.board.clear();
    }

    fn marks(&self, doc: u64, slide: Option<SlideId>) -> &[Mark] {
        match slide {
            None => &self.board,
            Some(id) if self.doc == doc => self.slides.iter().find(|(s, _)| *s == id).map_or(&[], |(_, marks)| marks.as_slice()),
            Some(_) => &[],
        }
    }

    fn marks_mut(&mut self, slide: Option<SlideId>) -> Option<&mut Vec<Mark>> {
        match slide {
            None => Some(&mut self.board),
            Some(id) => self.slides.iter_mut().find(|(s, _)| *s == id).map(|(_, marks)| marks),
        }
    }

    /// The pen or the highlighter reached `p`: a new line when it just touched the slide.
    fn draw_to(&mut self, doc: u64, slide: Option<SlideId>, p: Pos2) {
        if self.doc != doc {
            self.slides.clear();
            self.doc = doc;
        }
        if let Some(id) = slide
            && !self.slides.iter().any(|(s, _)| *s == id)
        {
            self.slides.push((id, vec![]));
        }
        let (from, highlighter) = (self.last.replace(p), self.tip == Tip::Highlighter);
        let Some(marks) = self.marks_mut(slide) else { return };
        match marks.last_mut() {
            Some(line) if from.is_some() => {
                if from != Some(p) {
                    line.points.push(p);
                }
            }
            _ => marks.push(Mark { points: vec![p], highlighter }),
        }
    }

    /// The eraser moved to `p`: every line it touched on the way goes. `screen` places a point.
    fn erase_to(&mut self, slide: Option<SlideId>, p: Pos2, screen: &dyn Fn(Pos2) -> Pos2) {
        let from = screen(self.last.replace(p).unwrap_or(p));
        let to = screen(p);
        let steps = (from.distance(to) / ERASER_RADIUS).ceil().clamp(1.0, 500.0) as usize;
        let way: Vec<Pos2> = (0..=steps).map(|i| from.lerp(to, i as f32 / steps as f32)).collect();
        if let Some(marks) = self.marks_mut(slide) {
            marks.retain(|m| {
                let line: Vec<Pos2> = m.points.iter().map(|q| screen(*q)).collect();
                !way.iter().any(|e| touches(&line, *e))
            });
        }
    }

    /// The marks as `show.keepInk` takes them, in slide points; none when nothing is left to keep.
    fn params(&self, doc: &Presentation) -> Option<Value> {
        let (w, h) = (doc.slide_size.width, doc.slide_size.height);
        let pen = doc.show.pen_color;
        let slides: Vec<Value> = self
            .slides
            .iter()
            .filter(|(id, marks)| !marks.is_empty() && doc.slides.iter().any(|s| s.id == *id))
            .map(|(id, marks)| {
                let strokes: Vec<Value> = marks
                    .iter()
                    .map(|m| {
                        let points: Vec<[f64; 2]> = m.points.iter().map(|p| [f64::from(p.x) * w, f64::from(p.y) * h]).collect();
                        let c = if m.highlighter { HIGHLIGHTER } else { theme::to_color32(pen) };
                        let (width, _) = look(m, HIGHLIGHTER);
                        json!({"points": points, "color": format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()), "width": width, "highlighter": m.highlighter})
                    })
                    .collect();
                json!({"slide": id, "strokes": strokes})
            })
            .collect();
        (!slides.is_empty()).then(|| json!({"doc": self.doc, "slides": slides}))
    }
}

/// A line's width in slide points and its colour on screen.
fn look(m: &Mark, pen: Color32) -> (f32, Color32) {
    if m.highlighter {
        let c = HIGHLIGHTER;
        (HIGHLIGHTER_WIDTH, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), HIGHLIGHTER_ALPHA))
    } else {
        (PEN_WIDTH, pen)
    }
}

/// Whether the eraser at `e` reaches the line through `points`.
fn touches(points: &[Pos2], e: Pos2) -> bool {
    match points {
        [one] => one.distance(e) <= ERASER_RADIUS,
        _ => points.iter().zip(points.iter().skip(1)).any(|(a, b)| {
            let along = *b - *a;
            let t = ((e - *a).dot(along) / along.length_sq().max(1e-6)).clamp(0.0, 1.0);
            (*a + along * t).distance(e) <= ERASER_RADIUS
        }),
    }
}

impl Show {
    /// A tool's key or button: picks it, or puts it away when it is the one in hand.
    pub(super) fn toggle_tip(&mut self, tip: Tip) {
        let on = !self.uses(Tool::Mark(tip));
        self.set_pen(on);
        self.ink.tip = tip;
        self.ink.last = None;
    }

    pub(super) fn uses(&self, tool: Tool) -> bool {
        match tool {
            Tool::Mark(tip) => self.pen && self.ink.tip == tip,
            Tool::Laser => self.laser,
        }
    }

    /// E: wipes the slide on screen (or the black or white screen); other slides keep their marks.
    pub(super) fn clear_ink(&mut self, doc: &Presentation) {
        let slide = self.written_on(doc);
        if let Some(marks) = self.ink.marks_mut(slide) {
            marks.clear();
        }
    }

    /// The slide a mark goes on; none on the black or white screen.
    fn written_on(&self, doc: &Presentation) -> Option<SlideId> {
        if self.blank.is_some() { None } else { doc.slides.get(self.state.slide).map(|s| s.id) }
    }
}

fn name(tool: Tool) -> (&'static str, &'static str) {
    match tool {
        Tool::Mark(Tip::Pen) => ("Pen", "Cmd+P"),
        Tool::Mark(Tip::Highlighter) => ("Highlighter", "Cmd+I"),
        Tool::Mark(Tip::Eraser) => ("Eraser", "Cmd+E"),
        Tool::Laser => ("Laser", "Cmd+L"),
    }
}

/// Take this frame's drag with the tool in hand. Returns whether one is.
pub(super) fn input(ui: &mut Ui, show: &mut Show, doc: &Presentation, doc_uid: u64, full: Rect, srect: Rect) -> bool {
    let resp = ui.interact(full, ui.scope_id().with("show_pen"), if show.pen { Sense::drag() } else { Sense::hover() });
    if !show.pen {
        return false;
    }
    let tip = show.ink.tip;
    let said = crate::i18n::tl(ui, name(Tool::Mark(tip)).0).to_string();
    resp.widget_info(move || egui::WidgetInfo::labeled(egui::Role::Button, true, said.as_str()));
    let uv = show.zoom_uv();
    let slide = show.written_on(doc);
    if resp.dragged_by(egui::PointerButton::Primary) && !show.ended && !show.grid {
        // Off the slide the line ends; coming back starts another.
        match resp.interact_pointer_pos().and_then(|p| norm_on_slide(srect, uv, p)) {
            Some((x, y)) if tip == Tip::Eraser => show.ink.erase_to(slide, pos2(x, y), &|q| slide_to_screen(srect, uv, q.x, q.y)),
            Some((x, y)) => show.ink.draw_to(doc_uid, slide, pos2(x, y)),
            None => show.ink.last = None,
        }
    } else {
        show.ink.last = None;
    }
    let over_bar = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| show.bar.is_some_and(|b| b.contains(p)));
    if !over_bar {
        ui.ctx().set_cursor_icon(if tip == Tip::Eraser { egui::CursorIcon::None } else { egui::CursorIcon::Crosshair });
    }
    true
}

/// One line as every window of the show draws it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct InkLine {
    /// In parts of the slide's width and height.
    points: Vec<[f32; 2]>,
    /// In parts of the slide's width.
    width: f32,
    /// Red, green, blue and opacity.
    color: [u8; 4],
}

/// The lines on the slide (or the black or white screen) the audience sees.
fn lines(show: &Show, doc: &Presentation, doc_uid: u64) -> Vec<InkLine> {
    let pen = theme::to_color32(doc.show.pen_color);
    let across = (doc.slide_size.width as f32).max(1.0);
    let line = |m: &Mark| {
        let (width, color) = look(m, pen);
        InkLine { points: m.points.iter().map(|p| [p.x, p.y]).collect(), width: width / across, color: color.to_srgba_unmultiplied() }
    };
    show.ink.marks(doc_uid, show.written_on(doc)).iter().map(line).collect()
}

/// The lines for the presenter's own window; none on the end screen.
pub(super) fn presenter_lines(show: &Show, doc: &Presentation) -> Vec<InkLine> {
    if show.ended { vec![] } else { lines(show, doc, show.ink.doc) }
}

/// Draws `lines` on the slide in `area`, of which `uv` shows.
pub(crate) fn paint_lines(painter: &egui::Painter, area: Rect, uv: Rect, lines: &[InkLine]) {
    let clip = painter.with_clip_rect(area.intersect(painter.clip_rect()));
    let across = area.width() / uv.width().max(1e-4);
    for l in lines {
        let [r, g, b, a] = l.color;
        let (width, color) = (l.width * across, Color32::from_rgba_unmultiplied(r, g, b, a));
        let line: Vec<Pos2> = l.points.iter().map(|[x, y]| slide_to_screen(area, uv, *x, *y)).collect();
        match line.as_slice() {
            [dot] => {
                clip.circle_filled(*dot, width * 0.5, color);
            }
            _ => {
                clip.add(egui::Shape::line(line, Stroke::new(width, color)));
            }
        }
    }
}

/// Draw the marks of the slide on screen, and the eraser's reach.
pub(super) fn paint(ctx: &egui::Context, show: &Show, doc: &Presentation, doc_uid: u64, srect: Rect, painter: &egui::Painter) {
    if show.ended {
        return;
    }
    // A slide still coming in shows its marks once it has arrived.
    if show.trans.is_none() || show.blank.is_some() {
        paint_lines(painter, srect, show.zoom_uv(), &lines(show, doc, doc_uid));
    }
    if show.uses(Tool::Mark(Tip::Eraser))
        && !show.grid
        && let Some(p) = ctx.input(|i| i.pointer.hover_pos()).filter(|p| !show.bar.is_some_and(|b| b.contains(*p)))
    {
        // Two rings: one shows on a light slide, the other on a dark one.
        painter.circle_stroke(p, ERASER_RADIUS, Stroke::new(1.5, Color32::BLACK));
        painter.circle_stroke(p, ERASER_RADIUS - 1.5, Stroke::new(1.5, Color32::WHITE));
    }
}

/// A tool's button in the show's bar: its picture, filled while the tool is in hand.
pub(super) fn tool_button(ui: &mut Ui, rect: Rect, tool: Tool, on: bool, doc: &Presentation) -> Response {
    let t = Tokens::dark();
    let (label, keys) = name(tool);
    let label = crate::i18n::tl(ui, label).into_owned();
    let resp = ui.interact(rect, ui.scope_id().with(("show_tool", name(tool).0)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label.as_str()));
    let ink = if on { t.accent_text } else { t.text };
    if on {
        ui.painter().rect_filled(rect, CornerRadius::same(6), t.accent);
    }
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, t.text), StrokeKind::Inside);
    }
    let side = TOOL_ICON.min(rect.width()).min(rect.height());
    let at = Rect::from_center_size(rect.center(), vec2(side, side));
    let icon = match tool {
        Tool::Mark(Tip::Pen) => Some(Icon::Pen),
        Tool::Mark(Tip::Highlighter) => Some(Icon::HighlighterPen),
        Tool::Mark(Tip::Eraser) => Some(Icon::Eraser),
        Tool::Laser => None,
    };
    match icon {
        Some(icon) if on => icons::paint_mono(ui.painter(), at, icon, ink),
        Some(icon) => icons::paint(ui.painter(), at, icon, ink, false),
        None => {
            // The laser's own dot, in a ring that reads on the bar whatever its colour.
            ui.painter().circle_filled(at.center(), side * 0.2, if on { ink } else { theme::to_color32(doc.show.laser_color) });
            ui.painter().circle_stroke(at.center(), side * 0.36, Stroke::new(1.5, ink));
        }
    }
    resp.on_hover_text(format!("{label} ({})", crate::ribbon::pretty_shortcut(keys)))
}

/// A show ended: when slides were written on, ask whether to keep the ink.
pub(crate) fn ask(app: &mut SlideApp, show: &mut Show) {
    let ink = std::mem::take(&mut show.ink);
    let params = app.session.documents().iter().find(|d| d.uid == ink.doc).and_then(|d| ink.params(&d.doc));
    if let Some(params) = params {
        let mut d = Dialog::new("keepInk");
        d.params = params;
        app.dialog = Some(d);
    }
}

impl SlideApp {
    /// For a host window about to close this presentation's tab, or itself: ends a running Slide
    /// Show and, when slides were written on, asks whether to keep the ink. Returns whether that
    /// question is open: the host keeps the tab until it is answered (then this returns false, and
    /// kept ink makes the presentation a changed one, which the host asks about as usual).
    pub fn end_show_for_close(&mut self, ctx: &egui::Context) -> bool {
        if let Some(show) = self.show.take() {
            super::ui::close(self, show, ctx, ctx.input(|i| i.time));
            ctx.request_repaint();
        }
        self.dialog.as_ref().is_some_and(|d| d.id == "keepInk")
    }
}

/// The question. Returns true when it was answered.
pub(crate) fn question(app: &mut SlideApp, ui: &mut Ui, d: &Dialog) -> bool {
    let said = crate::i18n::tl(ui, "You drew on the slides while presenting. Keep the ink?");
    crate::nexus_dialog::sentence(ui, said);
    let said = crate::i18n::tl(ui, "Kept ink becomes a drawing on the slide. One Undo removes it.");
    crate::nexus_dialog::sentence(ui, said);
    let answer = crate::nexus_dialog::footer_with(ui, &["Discard"], "Keep", true);
    // Ink that could not be kept (the status bar says why) leaves the question open.
    if answer.primary { keep(app, d) } else { answer.secondary.is_some() }
}

/// Put the marks on their slides, in the presentation that was shown. Returns whether there is
/// nothing left to do: they are there, or that presentation is closed.
pub(crate) fn keep(app: &mut SlideApp, d: &Dialog) -> bool {
    let shown = d.params.get("doc").and_then(Value::as_u64);
    let Some(at) = app.session.documents().iter().position(|d| Some(d.uid) == shown) else { return true };
    let view = app.session.active_index();
    app.session.set_active(at);
    let done = app.run("show.keepInk", json!({"slides": d.params.get("slides")}));
    if let Some(view) = view {
        app.session.set_active(view);
    }
    // A failure is already in the status bar (`run`).
    if done.is_ok() {
        app.set_status(app.ui.language.tr("The ink is kept on the slides. Undo removes it.").into_owned());
    }
    done.is_ok()
}

#[cfg(test)]
#[path = "nexus_ink_tests.rs"]
mod tests;
