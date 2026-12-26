use super::lang_of;
use super::{Dialog, SlideApp, Tokens, Ui, Value, buttons, json};
use crate::i18n::tl;
use crate::i18n::tl_in;

fn seed_theme_fonts(d: &mut Dialog) {
    if d.fields.contains_key("seeded") {
        return;
    }
    let custom = lang_of(d).tr("Custom").into_owned();
    let name = d.params.get("name").and_then(Value::as_str).unwrap_or(&custom);
    let major = d.params.get("major").and_then(Value::as_str).unwrap_or("Inter");
    let minor = d.params.get("minor").and_then(Value::as_str).unwrap_or(major);
    d.fields.insert("schemeName".into(), name.to_string());
    d.fields.insert("major".into(), major.to_string());
    d.fields.insert("minor".into(), minor.to_string());
    d.fields.insert("seeded".into(), "1".into());
}

fn theme_font_choices(app: &SlideApp, selected: &str) -> Vec<String> {
    let mut v = crate::ribbon::font_families(app);
    for scheme in deckcraft_model::theme::builtin_font_schemes() {
        v.push(scheme.major.latin);
        v.push(scheme.minor.latin);
    }
    if !selected.is_empty() {
        v.push(selected.to_string());
    }
    let mut seen = std::collections::HashSet::new();
    v.retain(|face| !face.is_empty() && seen.insert(face.clone()));
    v
}

/// Draw an accessible font combo box and update the selected family; the caller supplies the
/// visible label.
fn font_combo(ui: &mut Ui, width: f32, label: &str, choices: &[String], selected: &mut String) {
    let resp =
        craft_ui::ComboBox::from_id_salt(label).icon(crate::nexus_combo::chevron).selected_text(selected.as_str()).width(width).show_ui(ui, |ui| {
            for face in choices {
                if ui.selectable_label(selected == face, face).clicked() {
                    *selected = face.clone();
                }
            }
        });
    let shown = selected.clone();
    let access = tl(ui, label).into_owned();
    resp.response.widget_info(move || {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, true, access.clone());
        info.current_text_value = Some(shown.clone());
        info
    });
}

fn theme_font_payload(d: &mut Dialog) -> Result<Value, String> {
    let lang = lang_of(d);
    let name = d.get("schemeName", "").trim().to_string();
    if name.is_empty() {
        return Err(lang.lookup("themeFonts.noName").map_or_else(|| lang.tr("Enter a scheme name.").into_owned(), str::to_string));
    }
    let major = d.get("major", "").trim().to_string();
    if major.is_empty() {
        return Err(lang.tr("Choose a heading font.").into_owned());
    }
    let minor = d.get("minor", "").trim().to_string();
    if minor.is_empty() {
        return Err(lang.tr("Choose a body font.").into_owned());
    }
    Ok(json!({"name": name, "major": major, "minor": minor}))
}

/// Create New Theme Fonts. Returns true when the dialog should close.
pub(super) fn theme_fonts_dialog(app: &mut SlideApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    seed_theme_fonts(d);
    let major = d.get("major", "Inter");
    let minor = d.get("minor", "Inter");
    let headings = theme_font_choices(app, &major);
    let bodies = theme_font_choices(app, &minor);
    let mut major = major;
    let mut minor = minor;
    let name = tl(ui, "Heading:");
    crate::nexus_dialog::field_row(ui, &name, false, |ui, width, _| font_combo(ui, width, "Heading font", &headings, &mut major));
    let name = tl(ui, "Body:");
    crate::nexus_dialog::field_row(ui, &name, false, |ui, width, _| font_combo(ui, width, "Body font", &bodies, &mut minor));
    d.fields.insert("major".into(), major.clone());
    d.fields.insert("minor".into(), minor.clone());
    ui.add_space(4.0);
    // Theme faces are not egui families; naming an unbound family panics. The lines show the
    // chosen names at heading and body sizes.
    let lang = crate::i18n::current(ui.ctx());
    ui.label(egui::RichText::new(lang.fill("Heading sample  {font}", &[("font", &major)])).size(20.0));
    ui.label(egui::RichText::new(lang.fill("Body sample  {font}", &[("font", &minor)])).size(14.0));
    ui.add_space(4.0);
    let mut name = d.get("schemeName", "");
    let label = tl(ui, "Name:");
    crate::nexus_dialog::field_row(ui, &label, false, |ui, width, _| {
        let access = tl_in(ui, "themeFonts", "schemeName", "Scheme name");
        let resp = ui.add(crate::nexus_dialog::line(&mut name).desired_width(width).id_salt("schemeName"));
        let shown = name.clone();
        resp.widget_info(move || {
            let mut info = egui::WidgetInfo::labeled(egui::Role::TextInput, true, access.clone());
            info.current_text_value = Some(shown.clone());
            info
        });
    });
    d.fields.insert("schemeName".into(), name);
    ui.label(crate::nexus_dialog::roomy(
        egui::RichText::new(tl(ui, "Heading and body fonts for this presentation.")).size(11.0).color(Tokens::get(ui.ctx()).text_dim),
        11.0,
    ));
    let (ok, cancel) = buttons(ui, "Save");
    if ok {
        match theme_font_payload(d) {
            Ok(payload) => return app.run("design.fonts", payload).is_ok(),
            Err(msg) => {
                app.set_status(msg);
                return false;
            }
        }
    }
    cancel
}
