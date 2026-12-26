use super::lang_of;
use super::std_number;
use super::{Dialog, SlideApp, Ui, buttons, check, choice, color_label, finite_pt, json, json_text, labeled_text, seed_once};
use crate::i18n::Language;
use crate::i18n::tl;
use crate::i18n::units;
use crate::nexus_dialog::Inputs as _;

/// The two label columns, and the gap before the second.
const COL: f32 = 96.0;
const COL_2: f32 = 80.0;
const GAP: f32 = 8.0;
/// The colour button, as wide as the drop-downs above and below it.
const COLOR_W: f32 = 140.0;

fn seed_font_fields(d: &mut Dialog) {
    let lang = lang_of(d);
    seed_once(d, "family", json_text(d.params.get("family"), ""));
    seed_once(d, "size", units::localize(lang, &json_text(d.params.get("size"), "18")).into_owned());
    seed_once(d, "bold", json_text(d.params.get("bold"), "0"));
    seed_once(d, "italic", json_text(d.params.get("italic"), "0"));
    seed_once(d, "underline", json_text(d.params.get("underline"), "none"));
    seed_once(d, "strike", json_text(d.params.get("strike"), "none"));
    seed_once(d, "baseline", json_text(d.params.get("baseline"), "none"));
    seed_once(d, "caps", json_text(d.params.get("caps"), "none"));
    seed_once(d, "spacing", units::localize(lang, &json_text(d.params.get("spacing"), "0")).into_owned());
    let shown = d.params.get("color").map(color_label).unwrap_or_default();
    // The whole colour (a tint of a theme colour too) where it is one, so the chip shows it.
    let shown = d.params.get("color").filter(|v| v.is_object()).map_or(shown, serde_json::Value::to_string);
    seed_once(d, "color", shown.clone());
    seed_once(d, "colorSeed", shown);
}

/// NexusOffice: the number typed in field `key` (points, a percent, a multiple), read in the
/// dialog's language.
pub(super) fn pt_field(d: &mut Dialog, key: &str, default: &str) -> Option<f64> {
    let lang = lang_of(d);
    finite_pt(&std_number(lang, &d.get(key, default)))
}

/// NexusOffice: the Paragraph dialog param field `key` was seeded from (`indentLeft` for "before").
fn param_of(key: &str) -> &str {
    match key {
        "before" => "indentLeft",
        "after" => "indentRight",
        "by" => "specialBy",
        other => other,
    }
}

/// NexusOffice: in Vietnamese, field `key` still showing what it was seeded with keeps the exact
/// value it was seeded from (the text rounds: 27 pt shows "0,95" cm); `None` when it wasn't seeded
/// from a number. English reads the text as upstream does.
fn kept_value(d: &mut Dialog, key: &str, default: &str) -> Option<f64> {
    if lang_of(d) == Language::En {
        return None;
    }
    let seed = d.fields.get(&format!("{key}Seed")).cloned()?;
    if d.get(key, default) != seed {
        return None;
    }
    match d.params.get(param_of(key)) {
        // Seeded from the paragraph: exactly that; a malformed one is the field's default, as the
        // seed showed it (line spacing 1, the rest 0).
        Some(v) => Some(v.as_f64().filter(|v| v.is_finite()).unwrap_or(if key == "lineValue" { 1.0 } else { 0.0 })),
        // Seeded from the default: an indent's 0 is exact; anything else reads from the text.
        None => (seed == "0").then_some(0.0),
    }
}

/// NexusOffice: a Paragraph length in points, exact while untouched ([`kept_value`]).
pub(super) fn len_kept(d: &mut Dialog, key: &str, default: &str) -> Option<f64> {
    kept_value(d, key, default).or_else(|| len_field(d, key, default))
}

/// NexusOffice: a Paragraph number (points, a multiple), exact while untouched ([`kept_value`]).
pub(super) fn pt_kept(d: &mut Dialog, key: &str, default: &str) -> Option<f64> {
    kept_value(d, key, default).or_else(|| pt_field(d, key, default))
}

/// NexusOffice: the length typed in field `key`, in points: inches in English (upstream),
/// centimetres (or the unit typed) in Vietnamese.
fn len_field(d: &mut Dialog, key: &str, default: &str) -> Option<f64> {
    match lang_of(d) {
        Language::En => finite_pt(&d.get(key, default)).map(|inches| inches * 72.0),
        lang => units::parse_length(lang, &d.get(key, default)),
    }
}

/// NexusOffice: the colour kept in the dialog's field: a theme colour or RGB as the command takes
/// it (`{"scheme":"accent2"}`), or its plain name or hex.
fn color_param(text: &str) -> serde_json::Value {
    serde_json::from_str(text).ok().filter(serde_json::Value::is_object).unwrap_or_else(|| json!(text.trim()))
}

/// NexusOffice: the font colour, a chip of the colour in use on a button that opens the colour
/// menu. A field with the colour's file name in it ("lt1") told nobody which colour it is.
fn color_field(app: &SlideApp, ui: &mut Ui, d: &mut Dialog) {
    let scheme = crate::ribbon::scheme(app);
    ui.label_cell(COL_2, tl(ui, "Color"));
    let button = crate::widgets::drop_button(ui, "", egui::vec2(COLOR_W, crate::nexus_dialog::FIELD_H), true);
    let name = tl(ui, "Color").into_owned();
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.as_str()));
    let border = crate::theme::Tokens::get(ui.ctx()).border;
    let chip = button.rect.shrink2(egui::vec2(6.0, 5.0));
    let chip = egui::Rect::from_min_max(chip.min, egui::pos2(chip.max.x - 14.0, chip.max.y));
    if let Some(c) = deckcraft_engine::cmd::color_value(&color_param(&d.get("color", ""))) {
        let c = c.resolve(&scheme, None);
        let fill = egui::Color32::from_rgb(c.r, c.g, c.b);
        ui.painter().rect(chip, 3.0, fill, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
    }
    crate::widgets::color_popup(&button).show(|ui| {
        if let Some(Some(c)) = crate::widgets::color_grid(ui, &scheme, None) {
            d.fields.insert("color".into(), crate::ribbon::cref_param(&c).to_string());
        }
    });
}

/// Home › Font › Font…, the shape menu and Cmd+T. One OK applies every field together.
pub(super) fn font_dialog(app: &mut SlideApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    ui.set_min_width(460.0);
    seed_font_fields(d);
    let mut fams = crate::ribbon::font_families(app);
    let family = d.get("family", "");
    if !family.is_empty() && !fams.iter().any(|f| f == &family) {
        fams.insert(0, family.clone());
    }
    ui.horizontal(|ui| {
        let field = ui.label_cell(COL, tl(ui, "Font"));
        let combo = craft_ui::ComboBox::from_id_salt("font_dialog_family")
            .icon(crate::nexus_combo::chevron)
            .selected_text(if family.is_empty() { " " } else { family.as_str() })
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    for f in &fams {
                        if ui.selectable_label(family == *f, f).clicked() {
                            d.fields.insert("family".into(), f.clone());
                        }
                    }
                });
            });
        let _ = combo.response.labelled_by(field.id);
    });
    ui.horizontal(|ui| {
        let _ = labeled_text(ui, d, "Size", "size", (COL, 140.0));
        ui.add_space(GAP);
        check(ui, d, "Bold", "bold", false);
        check(ui, d, "Italic", "italic", false);
    });
    ui.horizontal(|ui| {
        ui.label_cell(COL, tl(ui, "Underline"));
        choice(
            ui,
            d,
            "font_dialog_underline",
            "Underline",
            "underline",
            &[("none", "None"), ("sng", "Single"), ("dbl", "Double"), ("heavy", "Heavy"), ("dotted", "Dotted"), ("dash", "Dash"), ("wavy", "Wavy")],
        );
        ui.add_space(GAP);
        color_field(app, ui, d);
    });
    ui.horizontal(|ui| {
        ui.label_cell(COL, tl(ui, "Strikethrough"));
        choice(ui, d, "font_dialog_strike", "Strikethrough", "strike", &[("none", "None"), ("sng", "Single"), ("dbl", "Double")]);
    });
    ui.horizontal(|ui| {
        ui.label_cell(COL, tl(ui, "Baseline"));
        choice(ui, d, "font_dialog_baseline", "Baseline", "baseline", &[("none", "None"), ("super", "Superscript"), ("sub", "Subscript")]);
        ui.add_space(GAP);
        ui.label_cell(COL_2, tl(ui, "Caps"));
        choice(ui, d, "font_dialog_caps", "Caps", "caps", &[("none", "None"), ("small", "Small caps"), ("all", "All caps")]);
    });
    ui.horizontal(|ui| {
        ui.label_cell(COL, tl(ui, "Spacing"));
        let mut spacing = d.get("spacing", "0");
        let edited = ui.add(crate::nexus_dialog::line(&mut spacing).desired_width(64.0).hint_text("pt"));
        let mut picked = None;
        let lang = crate::i18n::current(ui.ctx());
        let presets = [("-3", "Very tight"), ("-1.5", "Tight"), ("0", "Normal"), ("3", "Loose"), ("6", "Very loose")]
            .map(|(v, l)| (units::localize(lang, v).into_owned(), tl(ui, l)));
        let combo = craft_ui::ComboBox::from_id_salt("font_dialog_spacing")
            .icon(crate::nexus_combo::chevron)
            .selected_text(presets.iter().find(|(v, _)| *v == spacing).map_or(spacing.as_str(), |(_, l)| l.as_ref()))
            .width(120.0)
            .show_ui(ui, |ui| {
                for (v, l) in &presets {
                    if ui.selectable_label(spacing == *v, l.as_ref()).clicked() {
                        picked = Some(v.to_string());
                    }
                }
            });
        combo.response.widget_info({
            let said = crate::i18n::tl(ui, "Spacing").to_string();
            move || egui::WidgetInfo::labeled(egui::Role::ComboBox, true, said.as_str())
        });
        let _ = edited;
        if let Some(v) = picked {
            d.fields.insert("spacing".into(), v);
        } else {
            d.fields.insert("spacing".into(), spacing);
        }
    });
    let bold = d.get("bold", "0") == "1";
    let italic = d.get("italic", "0") == "1";
    let underline = d.get("underline", "none");
    let strike = d.get("strike", "none");
    let shown = pt_field(d, "size", "18").unwrap_or(18.0).clamp(12.0, 28.0) as f32;
    let mut sample = egui::RichText::new("AaBbCcDd").size(shown);
    if bold {
        sample = sample.strong();
    }
    if italic {
        sample = sample.italics();
    }
    if underline != "none" {
        sample = sample.underline();
    }
    if strike != "none" {
        sample = sample.strikethrough();
    }
    ui.add_space(6.0);
    ui.label(sample);
    let (ok, cancel) = buttons(ui, "OK");
    if ok {
        let family = d.get("family", "");
        let family = family.trim();
        if family.is_empty() {
            app.set_status("Choose a font");
            return false;
        }
        let Some(size) = pt_field(d, "size", "") else {
            app.set_status("Font size must be a number");
            return false;
        };
        let Some(spacing) = pt_field(d, "spacing", "0") else {
            app.set_status("Character spacing must be a number");
            return false;
        };
        let mut params = json!({
            "family": family,
            "size": size,
            "bold": d.get("bold", "0") == "1",
            "italic": d.get("italic", "0") == "1",
            "underline": d.get("underline", "none"),
            "strike": d.get("strike", "none"),
            "baseline": d.get("baseline", "none"),
            "caps": d.get("caps", "none"),
            "spacing": spacing,
        });
        let color = d.get("color", "");
        let seed = d.get("colorSeed", "");
        if color == seed {
            if let Some(c) = d.params.get("color").filter(|v| !v.is_null()) {
                params["color"] = c.clone();
            }
        } else if !color.trim().is_empty() {
            params["color"] = color_param(&color);
        }
        let _ = app.run("format.fontDialog", params);
    }
    ok || cancel
}
