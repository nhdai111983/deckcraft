//! Motion paths on the slide: where each one goes, with a handle at both ends to drag.

use super::{Color32, Point, Pos2, Rect, Sense, SlideApp, Stroke, Target, Tokens, ToolKind, Ui, Xf, json, vec2};

/// How far an arrow key moves the end that has the keyboard, in slide points; with Shift, ten times that.
const NUDGE: f64 = 1.0;

/// A path to show: the animation's place in the list and the path in slide points.
struct Shown {
    index: usize,
    points: Vec<Point>,
    /// The middle of the shape it moves, which the path's own numbers are measured from.
    middle: Point,
    shape: String,
}

/// The paths the canvas shows: all of the slide's while the Animation pane is open, and those of the
/// selected shapes on the Animations tab.
fn shown(app: &SlideApp) -> Vec<Shown> {
    let Some(st) = app.session.active() else { return vec![] };
    let all = app.ui.pane.as_deref() == Some("animation");
    if st.selection.target != Target::Slides
        || st.selection.text.is_some()
        || !matches!(app.session.tool.kind, ToolKind::Select)
        || !(all || app.ui.tab == "Animations")
    {
        return vec![];
    }
    let Some(slide) = st.current_slide() else { return vec![] };
    let size = st.doc.slide_size;
    let paths = slide.animations.iter().enumerate().filter(|(_, a)| a.class == deckcraft_model::AnimClass::Path);
    paths
        .filter(|(_, a)| all || st.selection.shapes.contains(&a.shape))
        .filter_map(|(index, a)| {
            let sh = st.shape(a.shape)?;
            let x = deckcraft_engine::cmd::xfrm_of(&st.doc, &st.selection, sh);
            let middle = Point::new(x.x + x.w / 2.0, x.y + x.h / 2.0);
            let own = a.path.as_deref().filter(|p| !p.trim().is_empty());
            let preset = own.is_none().then(|| deckcraft_anim::default_path(&a.effect, &a.option));
            let path = deckcraft_anim::MotionPath::parse(own.or(preset.as_deref())?);
            let points: Vec<Point> = path.points.iter().map(|p| Point::new(middle.x + p.0 * size.width, middle.y + p.1 * size.height)).collect();
            (points.len() > 1).then(|| Shown { index, points, middle, shape: sh.name.clone() })
        })
        .collect()
}

/// Draws the paths and takes the drags and arrow keys on their ends. The start is a dot and the end
/// a square, so they are told apart by more than their colour.
pub(super) fn motion_paths(app: &mut SlideApp, ui: &Ui, painter: &egui::Painter, xf: Xf, t: &Tokens) {
    let (green, red) = (Color32::from_rgb(0x1E, 0x8E, 0x4E), Color32::from_rgb(0xC9, 0x2A, 0x3C));
    let mut moved = None;
    for path in shown(app) {
        let (Some(&first), Some(&last)) = (path.points.first(), path.points.last()) else { continue };
        let line: Vec<Pos2> = path.points.iter().map(|p| xf.to_screen(*p)).collect();
        painter.extend(egui::Shape::dashed_line(&line, Stroke::new(1.5, t.accent), 6.0, 4.0));
        // A path back to its start has one end to hold.
        let closed = (first - last).hypot() < 0.01;
        let ends = [("start", first, "Start of the path of {name}"), ("end", last, "End of the path of {name}")];
        for (key, at, name) in ends.into_iter().take(if closed { 1 } else { 2 }) {
            let id = ui.scope_id().with(("motion_path", path.index, key));
            let resp = ui.interact(Rect::from_center_size(xf.to_screen(at), vec2(14.0, 14.0)), id, Sense::click_and_drag());
            let said = crate::i18n::current(ui.ctx()).fill(name, &[("name", &path.shape)]);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, said.as_str()));
            // Where the button went down to where it is: the first points of a drag count too.
            let held = resp.dragged_by(egui::PointerButton::Primary) || resp.drag_stopped_by(egui::PointerButton::Primary);
            let pulled = held
                .then(|| ui.input(|i| i.pointer.press_origin().zip(i.pointer.latest_pos())))
                .flatten()
                .map(|(from, to)| (to - from) / xf.scale.max(0.01));
            let origin_id = id.with("pulled");
            if let Some(d) = pulled {
                ui.data_mut(|m| m.insert_temp(origin_id, d));
            }
            // The press origin is gone on release: the last pull is what counts.
            let pull = if held { ui.data(|m| m.get_temp::<egui::Vec2>(origin_id)).unwrap_or_default() } else { egui::Vec2::ZERO };
            let to = Point::new(at.x + f64::from(pull.x), at.y + f64::from(pull.y));
            if resp.drag_stopped() {
                ui.data_mut(|m| m.remove::<egui::Vec2>(origin_id));
                if pull != egui::Vec2::ZERO {
                    moved = Some((path.index, key, to, path.middle));
                }
            } else if held {
                let other = if key == "start" { last } else { first };
                painter.line_segment([xf.to_screen(to), xf.to_screen(other)], Stroke::new(1.0, t.accent));
            }
            if resp.clicked() {
                resp.request_focus();
            }
            if resp.has_focus() {
                let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
                ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
                let step = if ui.input(|i| i.modifiers.shift) { NUDGE * 10.0 } else { NUDGE };
                let pressed = |k| ui.input(|i| i.key_pressed(k));
                let d = |less, more| f64::from(i8::from(pressed(more)) - i8::from(pressed(less))) * step;
                let (dx, dy) = (d(egui::Key::ArrowLeft, egui::Key::ArrowRight), d(egui::Key::ArrowUp, egui::Key::ArrowDown));
                if dx != 0.0 || dy != 0.0 {
                    moved = Some((path.index, key, Point::new(at.x + dx, at.y + dy), path.middle));
                }
            }
            if resp.hovered() || held {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
            }
            let c = xf.to_screen(to);
            let edge = if resp.has_focus() || resp.hovered() || held { Stroke::new(2.5, t.accent) } else { Stroke::new(1.5, t.handle_fill) };
            if key == "start" {
                painter.circle(c, 5.5, green, edge);
            } else {
                painter.rect(Rect::from_center_size(c, vec2(10.0, 10.0)), 1.0, red, edge, egui::StrokeKind::Outside);
            }
        }
    }
    if let Some((index, key, to, middle)) = moved {
        let _ = app.run("animation.pathEnds", json!({"index": index, key: [to.x - middle.x, to.y - middle.y]}));
    }
}
