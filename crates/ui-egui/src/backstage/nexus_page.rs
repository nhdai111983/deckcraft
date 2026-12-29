//! NexusOffice: the File page of the WPS layout: the side menu, Home and New, drawn as in every
//! Nexus app (`nexus_file_page`). Upstream's own layout keeps upstream's page (`files`).

use deckcraft_engine::nexus_templates_vi::CATALOG;

use super::files::recent_list;
use super::{Backstage, Color32, Nav, Outcome, Page, SlideApp, Stroke, StrokeKind, Tokens, Ui, act, commit_props, entries, icons, json, theme, vec2};
use super::{arrow_link, dim_raw, search};
use crate::i18n::{Language, current, tr};
use crate::nexus_file_page as page;

/// A tile's picture: the shape of a slide.
const TILE: egui::Vec2 = vec2(168.0, 94.5);

pub(super) fn look(t: &Tokens) -> page::Look {
    let selected = crate::nexus_wps::band(t).lerp_to_gamma(t.accent, 0.12);
    page::Look {
        text: t.text,
        off: t.text_faint,
        selected,
        selected_text: crate::nexus_wps::file_ink(t, selected),
        bar: t.accent,
        hover: t.hover,
        line: t.border,
        link: t.accent,
        regular: theme::font,
        bold: theme::bold,
        rtl: false,
    }
}

/// The side menu; Options and About stand at its foot, and a window too short for all of it
/// scrolls. The rows are [`entries`], so the arrow keys walk what is drawn.
pub(super) fn side_menu(app: &mut SlideApp, ui: &mut Ui, bs: &mut Backstage, out: &mut Outcome) {
    let t = Tokens::get(ui.ctx());
    let look = look(&t);
    let has_doc = app.session.active().is_some();
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.add_space(12.0);
    if has_doc {
        let back = page::back_row(ui, &look, &tr(ui.ctx(), "Back"));
        if back.on_hover_text(tr(ui.ctx(), "Back (Esc)")).clicked() {
            out.close = true;
        }
        ui.add_space(8.0);
    }
    let (top, bottom) = entries(has_doc);
    egui::ScrollArea::vertical().id_salt("backstage_nav_rows").auto_shrink([false, false]).show(ui, |ui| {
        let (room, from) = (ui.available_height() - 12.0, ui.cursor().top());
        for (i, nav) in top.iter().chain(&bottom).enumerate() {
            if i == 3 && has_doc {
                page::nav_line(ui, &look);
            }
            if i == top.len() {
                let foot = page::ROW_H * bottom.len() as f32;
                ui.add_space((room - (ui.cursor().top() - from) - foot).max(8.0));
            }
            let label = tr(ui.ctx(), nav.label());
            let row = page::Row { label: &label, selected: *nav == Nav::Page(bs.page), enabled: true };
            // The pictures every Nexus app has for these two.
            let icon = match nav {
                Nav::Close => super::Icon::Close,
                Nav::Page(Page::About) => super::Icon::Info,
                _ => nav.icon(),
            };
            let resp = page::nav_row(ui, &look, &row, |ui, r, ink| icons::paint(ui.painter(), r, icon, ink, false));
            if bs.focus == Some(i) {
                // The arrow keys' place in the menu.
                ui.painter().rect_stroke(resp.rect.shrink2(vec2(8.0, 1.0)), 6.0, Stroke::new(1.5, look.bar), StrokeKind::Inside);
            }
            if resp.clicked() {
                bs.focus = None;
                commit_props(app, bs);
                match act(app, *nav, bs.page) {
                    None => out.close = true,
                    Some(p) => out.page = Some(p),
                }
            }
        }
    });
}

/// A template: its `file.new` name (`None` is the sample deck), what it is called, what it is for and the group it stands in.
struct Ready {
    id: Option<&'static str>,
    name: &'static str,
    summary: &'static str,
    group: &'static str,
}

/// The templates that match `query`: in Vietnamese the office decks first, then upstream's.
fn ready(ctx: &egui::Context, query: &str) -> Vec<Ready> {
    let lang = current(ctx);
    let q = query.trim().to_lowercase();
    let ours = CATALOG
        .iter()
        .filter(|t| lang == Language::Vi && (q.is_empty() || t.name.to_lowercase().contains(&q) || t.keywords.contains(&q)))
        .map(|t| Ready { id: Some(t.id), name: t.name, summary: "", group: t.group });
    let code = Some(lang.code());
    let theirs = deckcraft_engine::nexus_vi::matching(query).into_iter().map(|s| Ready {
        id: Some(s.name),
        name: deckcraft_engine::nexus_vi::text(code, s.name),
        summary: deckcraft_engine::nexus_vi::text(code, s.summary),
        group: "Other samples",
    });
    const SAMPLE: &str = "Sample deck: Northern Lights";
    let sample = lang.lookup(SAMPLE).unwrap_or(SAMPLE);
    let sample = sample.to_lowercase().contains(&q).then_some(Ready { id: None, name: sample, summary: "", group: "Other samples" });
    ours.chain(theirs).chain(sample).collect()
}

/// The first slide of template `id`, or of the sample deck, `wide` pixels across.
fn first_slide(id: Option<&str>, language: &str, wide: f32) -> Option<egui::ColorImage> {
    let mut session = deckcraft_engine::Session::new();
    match id {
        Some(id) => session.execute("file.new", &json!({"template": id, "language": language})).map(|_| ()).ok()?,
        None => deckcraft_engine::sample::open_sample_in(&mut session, Some(language)).ok()?,
    }
    let doc = &session.active()?.doc;
    let scale = f64::from(wide) / doc.slide_size.width.max(1.0);
    let opts = deckcraft_render::RenderOpts { scale: scale as _, ..Default::default() };
    Some(crate::textures::to_color_image(&deckcraft_render::render_slide(doc, 0, &opts), false))
}

fn blank_tile(app: &mut SlideApp, ui: &mut Ui) {
    let look = look(&Tokens::get(ui.ctx()));
    if page::tile(ui, &look, TILE, &tr(ui.ctx(), "Blank Presentation"), Color32::WHITE, None).clicked() {
        let _ = app.run("file.new", json!({}));
    }
}

/// A template's tile; a click opens the deck and leaves the File page.
fn template_tile(app: &mut SlideApp, ui: &mut Ui, t: &Ready) {
    let (look, lang, id) = (look(&Tokens::get(ui.ctx())), current(ui.ctx()).code(), t.id);
    let wide = (TILE.x * ui.ctx().pixels_per_point()).round().clamp(1.0, 4096.0);
    let key = format!("slide:{}:{lang}:{wide}", id.unwrap_or_default());
    let picture = page::picture(ui.ctx(), &key, || Box::new(move || first_slide(id, lang, wide)));
    let resp = page::tile(ui, &look, TILE, t.name, Color32::WHITE, picture.as_ref());
    let resp = if t.summary.is_empty() { resp } else { resp.on_hover_text(t.summary) };
    if !resp.clicked() {
        return;
    }
    if let Some(id) = id {
        let _ = app.run("file.new", json!({"template": id, "language": lang}));
    } else if let Err(e) = deckcraft_engine::sample::open_sample_in(&mut app.session, Some(lang)) {
        app.set_status(e.to_string());
    }
}

/// Home: a blank presentation and as many templates as one row holds, then Recent. The same page
/// is the start screen.
pub(super) fn home(app: &mut SlideApp, ui: &mut Ui, bs: &mut Backstage, out: &mut Outcome) {
    let look = look(&Tokens::get(ui.ctx()));
    if page::section(ui, &look, &tr(ui.ctx(), "New"), Some(&tr(ui.ctx(), "See all templates ›"))) {
        out.page = Some(Page::New);
    }
    let fit = page::in_a_row(ui.available_width(), TILE.x);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = page::GAP;
        blank_tile(app, ui);
        for t in ready(ui.ctx(), "").iter().take(fit - 1) {
            template_tile(app, ui, t);
        }
    });
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tr(ui.ctx(), "Recent")).font(theme::bold(16.0)).color(look.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            search(ui, &mut bs.query, "Search for a file", 280.0);
        });
    });
    ui.add_space(8.0);
    recent_list(app, ui, &bs.query.clone(), 8);
    if app.ui.recent.len() > 8 {
        ui.add_space(6.0);
        if arrow_link(ui, "More presentations") {
            out.page = Some(Page::Open);
        }
    }
}

/// New: a blank presentation, every template under its group, then the themes; the search box
/// covers them all.
pub(super) fn new_page(app: &mut SlideApp, ui: &mut Ui, bs: &mut Backstage) {
    let (look, lang) = (look(&Tokens::get(ui.ctx())), current(ui.ctx()));
    search(ui, &mut bs.query, "Search for themes and templates", 380.0);
    ui.add_space(18.0);
    let q = bs.query.trim().to_lowercase();
    if q.is_empty() {
        blank_tile(app, ui);
        ui.add_space(20.0);
    }
    let found = ready(ui.ctx(), &q);
    for (i, first) in found.iter().enumerate() {
        if found.iter().take(i).any(|t| t.group == first.group) {
            continue;
        }
        page::section(ui, &look, &tr(ui.ctx(), first.group), None);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(page::GAP, 14.0);
            for t in found.iter().filter(|t| t.group == first.group) {
                template_tile(app, ui, t);
            }
        });
        ui.add_space(20.0);
    }
    let themes: Vec<deckcraft_model::Theme> = deckcraft_model::theme::builtin_themes()
        .into_iter()
        .filter(|th| q.is_empty() || th.name.to_lowercase().contains(&q) || tr(ui.ctx(), &th.name).to_lowercase().contains(&q))
        .collect();
    if !themes.is_empty() {
        page::section(ui, &look, &tr(ui.ctx(), "Themes"), None);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(page::GAP, 14.0);
            for th in &themes {
                let resp = page::tile(ui, &look, TILE, &tr(ui.ctx(), &th.name), Color32::WHITE, None);
                let picture = egui::Rect::from_min_size(resp.rect.min, TILE).shrink(2.0);
                crate::ribbon::paint_theme_tile(ui.painter(), picture, th);
                if resp.clicked() {
                    let _ = app.run("file.new", json!({"theme": th.name}));
                }
            }
        });
    } else if found.is_empty() {
        let text = lang.fill("No themes or templates match “{q}”.", &[("q", bs.query.trim())]);
        dim_raw(ui, &text);
    }
}

#[cfg(test)]
mod tests;
