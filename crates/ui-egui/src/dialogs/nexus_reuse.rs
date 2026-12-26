//! NexusOffice: Reuse Slides with a picture of each slide. The file is read and its slides are
//! drawn on other threads, one slide at a time and only those in view, so a long presentation
//! neither holds the window up nor fills the memory. A file that can't be read says why here,
//! and nothing is inserted.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use deckcraft_model::Presentation;
use deckcraft_render::RenderOpts;
use egui::{Align2, Color32, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2};
use serde_json::{Value, json};

use super::Dialog;
use crate::SlideApp;
use crate::i18n::{Language, tl};
use crate::nexus_dialog::{self, Inputs as _};
use crate::theme::{self, Tokens};

/// A picture's width in points, how many stand in a row, and the room for a slide's name below.
const TILE_W: f32 = 172.0;
const COLUMNS: usize = 4;
const NAME_H: f32 = 24.0;
/// The tallest a picture gets, for an upright slide.
const TILE_MAX_H: f32 = 200.0;
const GAP: f32 = 12.0;
/// Over a picture, for its frame.
const EDGE: f32 = 4.0;
const LIST_H: f32 = 380.0;
/// Most pictures kept; the ones farthest from those in view go first.
const KEPT: usize = 160;
/// A file up to this size is read at once: a thread would only add a flicker.
const READ_AT_ONCE: usize = 256 * 1024;

type Read = Result<(Presentation, usize), String>;

/// The file being chosen from.
pub(crate) struct Preview {
    reading: Option<Receiver<Read>>,
    deck: Option<Arc<Presentation>>,
    pictures: Vec<(usize, TextureHandle)>,
    /// The slide being drawn on another thread.
    drawing: Option<(usize, Receiver<egui::ColorImage>)>,
    /// Pictures drawn so far.
    #[cfg(test)]
    pub(crate) drawn: usize,
}

/// Does `work` on a thread of its own, or here where there are none.
fn in_background(name: &str, work: impl FnOnce() + Send + 'static) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // A failed spawn drops `work` and its sender: the receiver reports it.
        let _ = std::thread::Builder::new().name(name.into()).spawn(work);
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = name;
        work();
    }
}

/// A presentation, with the number of its slides that couldn't be read.
fn read(name: &str, bytes: &[u8]) -> Read {
    deckcraft_engine::cmd::file::open_checked(name, bytes).map(|(p, damage)| (p, damage.slides.len())).map_err(|e| e.to_string())
}

impl Preview {
    /// Starts reading the file `name`, whose contents are `bytes`.
    pub(crate) fn start(name: String, bytes: Vec<u8>) -> Preview {
        let (tx, rx) = channel();
        let small = bytes.len() <= READ_AT_ONCE;
        let work = move || {
            let _ = tx.send(read(&name, &bytes));
        };
        if small {
            work()
        } else {
            in_background("reuse-read", work)
        }
        Preview {
            reading: Some(rx),
            deck: None,
            pictures: vec![],
            drawing: None,
            #[cfg(test)]
            drawn: 0,
        }
    }

    /// Takes the picture that was being drawn, if it is done.
    fn take_picture(&mut self, ctx: &egui::Context) {
        let Some((i, rx)) = &self.drawing else { return };
        match rx.try_recv() {
            Ok(img) => {
                self.pictures.push((*i, crate::textures::upload(ctx, format!("reuse-{i}"), img)));
                #[cfg(test)]
                {
                    self.drawn += 1;
                }
                self.drawing = None;
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(30)),
            Err(TryRecvError::Disconnected) => self.drawing = None,
        }
    }

    /// Draws the first slide of `in_view` that has no picture yet, and forgets those far away.
    fn draw_next(&mut self, ctx: &egui::Context, in_view: std::ops::Range<usize>) {
        self.take_picture(ctx);
        if self.pictures.len() > KEPT {
            let middle = usize::midpoint(in_view.start, in_view.end);
            self.pictures.sort_by_key(|(i, _)| i.abs_diff(middle));
            self.pictures.truncate(KEPT);
        }
        if self.drawing.is_some() {
            return;
        }
        let Some(deck) = &self.deck else { return };
        let Some(next) = in_view.into_iter().find(|i| *i < deck.slides.len() && !self.pictures.iter().any(|(k, _)| k == i)) else { return };
        let size = picture_size(deck);
        let scale = f64::from(ctx.pixels_per_point().clamp(1.0, 2.0)) * f64::from(size.x) / deck.slide_size.width.max(1.0);
        let px = |v: f64| (v * scale).round().max(1.0) as u32;
        let size = (px(deck.slide_size.width), px(deck.slide_size.height));
        let (tx, rx) = channel();
        let (deck, ctx) = (deck.clone(), ctx.clone());
        in_background("reuse-draw", move || {
            let img = deckcraft_render::render_slide(&deck, next, &RenderOpts { scale, size: Some(size), ..Default::default() });
            let _ = tx.send(crate::textures::to_color_image(&img, false));
            ctx.request_repaint();
        });
        self.drawing = Some((next, rx));
    }
}

/// The size of a slide's picture in points.
fn picture_size(deck: &Presentation) -> egui::Vec2 {
    let (w, h) = (deck.slide_size.width.max(1.0), deck.slide_size.height.max(1.0));
    let height = (f64::from(TILE_W) * h / w) as f32;
    if height <= TILE_MAX_H { vec2(TILE_W, height.max(8.0)) } else { vec2((f64::from(TILE_MAX_H) * w / h) as f32, TILE_MAX_H) }
}

/// Why the file `path` can't be used, for the person.
fn reason(lang: Language, error: &str, path: &str) -> String {
    if deckcraft_engine::cmd::file::needs_password(error) {
        let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        return lang.fill("{name} has a password. Open it, take its password off, save it, then choose it again.", &[("name", &name)]);
    }
    crate::i18n::open_error(lang, error, path)
}

/// Takes the file once it is read: its slides are listed, all ticked, or the reason is kept.
fn take_file(app: &mut SlideApp, ctx: &egui::Context, d: &mut Dialog) {
    let Some(preview) = &mut app.reuse_preview else { return };
    let Some(rx) = &preview.reading else { return };
    let done = match rx.try_recv() {
        Ok(done) => done,
        Err(TryRecvError::Empty) => {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            return;
        }
        Err(TryRecvError::Disconnected) => Err("damaged".into()),
    };
    preview.reading = None;
    let Some(params) = d.params.as_object_mut() else { return };
    match done {
        Ok((deck, lost)) => {
            let list: Vec<Value> =
                deck.slides.iter().enumerate().map(|(index, s)| json!({"index": index, "title": s.title(), "hidden": s.hidden})).collect();
            params.insert("slides".into(), Value::Array(list));
            params.insert("lost".into(), json!(lost));
            preview.deck = Some(Arc::new(deck));
        }
        Err(e) => {
            let path = params.get("path").and_then(Value::as_str).unwrap_or_default().to_owned();
            params.insert("error".into(), json!(reason(app.ui.language, &e, &path)));
        }
    }
}

fn is_off(d: &Dialog, i: usize) -> bool {
    d.fields.get(&format!("off{i}")).is_some_and(|v| v == "1")
}

fn tick(d: &mut Dialog, i: usize, on: bool) {
    let key = format!("off{i}");
    if on {
        d.fields.remove(&key);
    } else {
        d.fields.insert(key, "1".into());
    }
}

/// One slide: its picture, a tick box in the corner, and its number and title. Returns whether it
/// was pressed (a click, or Space with the keyboard on it).
fn tile(ui: &mut Ui, picture: Option<&TextureHandle>, size: egui::Vec2, on: bool, name: &str) -> bool {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(TILE_W, EDGE + size.y + NAME_H), Sense::click());
    let usable = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, usable, on, name));
    let slide = Rect::from_center_size(pos2(rect.center().x, rect.top() + EDGE + size.y / 2.0), size);
    let p = ui.painter();
    p.rect_filled(slide, 2.0, Color32::WHITE);
    match picture {
        Some(tex) => {
            p.image(tex.id(), slide, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            p.text(slide.center(), Align2::CENTER_CENTER, "…", theme::font(16.0), Color32::from_gray(110));
        }
    }
    let ink = nexus_dialog::input_border(&t);
    let edge = if on { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, ink) };
    p.rect_stroke(slide, 2.0, edge, StrokeKind::Outside);
    if resp.has_focus() {
        p.rect_stroke(rect.expand(3.0), 4.0, Stroke::new(2.0, nexus_dialog::focus_color(&t)), StrokeKind::Outside);
    } else if resp.hovered() {
        p.rect_stroke(slide.expand(2.0), 3.0, Stroke::new(1.0, nexus_dialog::input_border_hover(&t)), StrokeKind::Outside);
    }
    // In the right corner: a slide's title starts in the left one.
    let mark = Rect::from_min_size(slide.right_top() + vec2(-24.0, 6.0), vec2(18.0, 18.0));
    p.rect_filled(mark, 3.0, if on { t.accent } else { t.field_bg });
    p.rect_stroke(mark, 3.0, Stroke::new(1.0, if on { t.accent } else { ink }), StrokeKind::Inside);
    if on {
        crate::icons::paint_mono(p, mark.shrink(2.0), crate::icons::Icon::Check, t.accent_text);
    }
    let at = Rect::from_min_max(pos2(rect.left(), rect.top() + EDGE + size.y + 4.0), rect.max);
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), theme::font(12.5), t.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width(at.width());
    let galley = p.layout_job(job);
    p.galley(pos2(at.center().x - galley.size().x / 2.0, at.top()), galley, t.text);
    resp.on_hover_text(name).clicked()
}

/// The dialog's contents; whether it closes.
pub(super) fn show(app: &mut SlideApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    take_file(app, ui.ctx(), d);
    let lang = app.ui.language;
    let path = d.params.get("path").and_then(Value::as_str).unwrap_or("").to_string();
    let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(path);
    ui.set_width(TILE_W * COLUMNS as f32 + GAP * (COLUMNS - 1) as f32 + 24.0);
    if let Some(error) = d.params.get("error").and_then(Value::as_str) {
        nexus_dialog::sentence(ui, error);
        return nexus_dialog::footer_with(ui, &[], "Close", true).primary;
    }
    if app.reuse_preview.as_ref().is_some_and(|p| p.reading.is_some()) {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(18.0));
            ui.label(lang.fill("Reading {name}…", &[("name", &name)]));
        });
        return nexus_dialog::footer(ui, "Insert", false).1;
    }
    let slides: Vec<(usize, String)> = d
        .params
        .get("slides")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|x| {
            Some((usize::try_from(x.get("index")?.as_u64()?).ok()?, x.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string()))
        })
        .collect();
    nexus_dialog::sentence(ui, lang.fill("Insert slides from {name} after the current slide:", &[("name", &name)]));
    match d.params.get("lost").and_then(Value::as_u64).unwrap_or(0) {
        0 => {}
        lost => {
            let said = if lost == 1 {
                "1 slide in this file couldn't be read and was left out".to_owned()
            } else {
                format!("{lost} slides in this file couldn't be read and were left out")
            };
            ui.label(crate::i18n::message(lang, &said));
        }
    }
    ui.horizontal(|ui| {
        for (label, on) in [("Select All", true), ("Select None", false)] {
            if ui.button(tl(ui, label)).clicked() {
                slides.iter().for_each(|(i, _)| tick(d, *i, on));
            }
        }
        let count = slides.iter().filter(|(i, _)| !is_off(d, *i)).count();
        ui.label(lang.fill("{n} of {total} selected", &[("n", &count.to_string()), ("total", &slides.len().to_string())]));
    });
    let size = app.reuse_preview.as_ref().and_then(|p| p.deck.as_ref()).map_or(vec2(TILE_W, TILE_W * 9.0 / 16.0), |deck| picture_size(deck));
    let mut seen = 0..0;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        egui::ScrollArea::vertical().max_height(LIST_H).auto_shrink([false, true]).show_rows(
            ui,
            EDGE + size.y + NAME_H,
            slides.len().div_ceil(COLUMNS),
            |ui, rows| {
                seen = rows.start * COLUMNS..(rows.end * COLUMNS).min(slides.len());
                for row in rows {
                    ui.horizontal(|ui| {
                        // Room for the frames of the first column.
                        ui.add_space(EDGE);
                        for (i, title) in slides.iter().skip(row * COLUMNS).take(COLUMNS) {
                            let on = !is_off(d, *i);
                            let said = if title.is_empty() {
                                lang.fill("{n}  (no title)", &[("n", &(i + 1).to_string())])
                            } else {
                                format!("{}  {title}", i + 1)
                            };
                            let picture = app.reuse_preview.as_ref().and_then(|p| p.pictures.iter().find(|(k, _)| k == i)).map(|(_, tex)| tex);
                            if ui.push_id(i, |ui| tile(ui, picture, size, on, &said)).inner {
                                tick(d, *i, !on);
                            }
                        }
                    });
                }
            },
        );
    });
    if let Some(preview) = &mut app.reuse_preview {
        preview.draw_next(ui.ctx(), seen);
    }
    let mut keep = d.params.get("keep").and_then(Value::as_bool).unwrap_or(false);
    if ui.check_box(&mut keep, tl(ui, "Keep source formatting")).changed()
        && let Some(o) = d.params.as_object_mut()
    {
        o.insert("keep".into(), json!(keep));
    }
    let picked: Vec<usize> = slides.iter().map(|(i, _)| *i).filter(|i| !is_off(d, *i)).collect();
    let (insert, cancel) = nexus_dialog::footer(ui, "Insert", !picked.is_empty());
    if insert {
        // A failed insert keeps the dialog (and the ticked slides) open; the error is in the status bar.
        let source = d.params.get("source").cloned().unwrap_or_default();
        return app.reuse_slides(&source, keep, &picked);
    }
    cancel
}

#[cfg(test)]
#[path = "nexus_reuse_tests.rs"]
mod tests;
