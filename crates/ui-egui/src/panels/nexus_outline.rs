//! NexusOffice: the diagram's outline typed like a list (the arrows go from line to line, several
//! lines pasted become several nodes) and its layout changed with one click under it.

use deckcraft_engine::cmd::smartart::{LAYOUTS, MAX_LEVEL, nodes_from_lines};
use deckcraft_model::{Diagram, DiagramNode};
use egui::text::{CCursor, CCursorRange};
use egui::{Id, Key, Modifiers, Ui, vec2};
use serde_json::json;

use super::run;
use crate::SlideApp;
use crate::i18n::tl;

/// The layouts under the outline: one or two of each family; the rest are in the full gallery.
const COMMON: [&str; 12] =
    ["list", "blockList", "process", "chevron", "timeline", "cycle", "hierarchy", "orgChart", "radial", "pyramid", "matrix", "venn"];
const COLUMNS: usize = 3;
const GAP: f32 = 6.0;

/// The text field of line `i` of the diagram `gid`.
pub(super) fn line_id(gid: u32, i: usize) -> Id {
    Id::unique(("smartart_line", gid, i))
}

/// The line the keyboard is on.
fn row(ui: &Ui, gid: u32, lines: usize) -> Option<usize> {
    let focused = ui.ctx().memory(|m| m.focused())?;
    (0..lines).find(|i| line_id(gid, *i) == focused)
}

/// Up and Down on a line: the line above or below, if there is one.
pub(super) fn arrow(ui: &Ui, gid: u32, lines: usize) -> Option<usize> {
    let i = row(ui, gid, lines)?;
    let (up, down) = ui.input_mut(|inp| (inp.consume_key(Modifiers::NONE, Key::ArrowUp), inp.consume_key(Modifiers::NONE, Key::ArrowDown)));
    match (up, down) {
        (true, false) => i.checked_sub(1),
        (false, true) => Some(i + 1).filter(|n| *n < lines),
        _ => None,
    }
}

/// Several lines pasted into a line: the first one goes in at the cursor, the others become nodes
/// after it, a leading tab deeper each. Returns the outline with them and the last one's place;
/// a paste of one line is left to the field.
pub(super) fn paste(ui: &Ui, gid: u32, lines: &[String], nodes: &[DiagramNode]) -> Option<(Vec<DiagramNode>, usize)> {
    let i = row(ui, gid, lines.len())?;
    let pasted = ui.input_mut(|inp| {
        let at = inp.events.iter().position(|e| matches!(e, egui::Event::Paste(t) if t.trim().lines().nth(1).is_some()))?;
        match inp.events.remove(at) {
            egui::Event::Paste(t) => Some(t),
            _ => None,
        }
    })?;
    let mut new = nodes_from_lines(pasted.lines()).into_iter();
    let first = new.next()?;
    let mut out: Vec<DiagramNode> = nodes.iter().zip(lines).map(|(n, text)| DiagramNode { text: text.clone(), ..n.clone() }).collect();
    let here = out.get_mut(i)?;
    let (base, len) = (here.level, here.text.chars().count());
    let marked = egui::TextEdit::load_state(ui.ctx(), line_id(gid, i)).and_then(|s| s.cursor.char_range());
    let [from, to] = marked.unwrap_or(CCursorRange::one(CCursor::new(len))).sorted_cursors().map(|c| usize::from(c.index).min(len));
    let chars: Vec<char> = here.text.chars().collect();
    let part = |r: &[char]| r.iter().collect::<String>();
    // A space before the first words stands between them and what the line already says.
    let space = if from > 0 && pasted.lines().find(|l| !l.trim().is_empty()).is_some_and(|l| l.starts_with(' ')) { " " } else { "" };
    here.text = format!("{}{space}{}{}", part(chars.get(..from)?), first.text, part(chars.get(to..)?));
    let deeper = |level: u8| level.saturating_sub(first.level).saturating_add(base).min(MAX_LEVEL);
    let rest: Vec<DiagramNode> = new.map(|n| DiagramNode { level: deeper(n.level), ..n }).collect();
    let last = i + rest.len();
    out.splice(i + 1..i + 1, rest);
    Some((out, last))
}

/// The layouts to change to with one click; the outline stays as it is.
pub(super) fn layouts(app: &mut SlideApp, ui: &mut Ui, gid: u32, d: &Diagram) {
    ui.add_space(10.0);
    ui.separator();
    ui.label(egui::RichText::new(tl(ui, "Layouts")).strong());
    let slide = app.session.active().map_or(0, |s| s.selection.slide);
    let width = ((ui.available_width() - GAP * (COLUMNS as f32 - 1.0)) / COLUMNS as f32).clamp(48.0, 110.0);
    let size = vec2(width, width * 0.625);
    let mut chosen = None;
    egui::Grid::new("nexus_outline_layouts").num_columns(COLUMNS).spacing([GAP, GAP]).min_col_width(width).show(ui, |ui| {
        for (i, kind) in COMMON.iter().enumerate() {
            let Some((_, name)) = LAYOUTS.iter().find(|(k, _)| k == kind) else { continue };
            let name = tl(ui, name).into_owned();
            let on = d.kind == *kind;
            let ctx = ui.ctx().clone();
            let picture =
                app.session.active().and_then(|s| app.textures.smartart(&ctx, &s.doc, slide, (kind, d.style.as_str(), d.colors.as_str()), None, 192));
            let button = match &picture {
                Some(t) => egui::Button::image(egui::Image::new(t).fit_to_exact_size(size - vec2(8.0, 8.0))),
                None => egui::Button::new(""),
            };
            let r = ui.add_sized(size, button.selected(on));
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name.as_str()));
            if r.on_hover_text(name).clicked() && !on {
                chosen = Some(*kind);
            }
            if i % COLUMNS == COLUMNS - 1 {
                ui.end_row();
            }
        }
    });
    if let Some(kind) = chosen {
        // What is typed and not in the diagram yet goes in first.
        app.commit_drafts();
        run(app, "smartArt.layout", json!({"id": gid, "kind": kind}));
    }
    ui.add_space(4.0);
    let all = ui.button(tl(ui, "All Layouts…"));
    egui::Popup::menu(&all).show(|ui| {
        crate::ribbon::smartart_gallery(app, ui, "smartArt.layout", json!({"id": gid}), &d.kind, (&d.style, &d.colors), Some(&d.nodes));
    });
}
