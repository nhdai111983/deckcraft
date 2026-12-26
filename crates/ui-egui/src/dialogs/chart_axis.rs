use super::{Color32, Dialog, SlideApp, Ui, Value, buttons, check, field, json, lang_of, num_text};
use crate::i18n::tl;
use crate::i18n::units;

/// The selected chart and its shape id.
fn selected_chart(app: &SlideApp) -> Option<(deckcraft_model::chart::Chart, u64)> {
    app.session.active().and_then(|s| {
        s.selected_shapes()
            .into_iter()
            .find_map(|x| if let deckcraft_model::ShapeKind::Chart(c) = &x.kind { Some(((**c).clone(), u64::from(x.id.0))) } else { None })
    })
}

/// A typed bound: empty is automatic (null), otherwise a number in the interface's language.
fn bound(lang: crate::i18n::Language, text: &str) -> Result<Value, ()> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(Value::Null);
    }
    units::parse_number(lang, t).filter(|n| n.is_finite()).map(|n| json!(n)).ok_or(())
}

/// NexusOffice: Format Axis for the selected chart's value axis: its bounds, a logarithmic scale,
/// its number format, and the categories' order (no major unit: a saved .pptx wouldn't keep it).
/// Nothing changes until OK, which makes one `chart.options` call; an empty box is automatic.
pub(super) fn chart_axis_dialog(app: &mut SlideApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    let Some((c, id)) = selected_chart(app) else {
        ui.label(tl(ui, "Select a chart first"));
        let (ok, cancel) = buttons(ui, "OK");
        return ok || cancel;
    };
    let lang = lang_of(d);
    let shown = |v: Option<f64>| v.map(|n| units::localize(lang, &num_text(n)).into_owned()).unwrap_or_default();
    // The chart's own format is an empty box.
    let shown_format = |f: &Option<String>| f.clone().filter(|f| !f.eq_ignore_ascii_case("general")).unwrap_or_default();
    crate::nexus_dialog::section(ui, "Bounds");
    field(ui, d, "Minimum:", "min", &shown(c.y_min));
    field(ui, d, "Maximum:", "max", &shown(c.y_max));
    ui.label(egui::RichText::new(tl(ui, "Leave a box empty for automatic.")).small());
    ui.add_space(4.0);
    let log = check(ui, d, "Logarithmic scale", "log", c.y_log_base.is_some());
    if log {
        field(ui, d, "  Base:", "base", &shown(Some(c.y_log_base.unwrap_or(10.0))));
    }
    field(ui, d, "Number format:", "format", &shown_format(&c.y_format));
    let reverse = check(ui, d, "Categories in reverse order", "reverse", c.cat_reversed);
    let second = c.series.iter().any(|s| c.on_secondary(s));
    if second {
        ui.add_space(4.0);
        crate::nexus_dialog::section(ui, "Secondary axis");
        field(ui, d, "Minimum:", "min2", &shown(c.y2_min));
        field(ui, d, "Maximum:", "max2", &shown(c.y2_max));
        field(ui, d, "Number format:", "format2", &shown_format(&c.y2_format));
    }
    if let Some(err) = d.fields.get("error").cloned().filter(|s| !s.is_empty()) {
        ui.add_space(4.0);
        // The problem in the interface's language (the command's own is English).
        let err = crate::i18n::message(crate::i18n::current(ui.ctx()), &err);
        ui.label(crate::nexus_dialog::roomy(egui::RichText::new(err).color(Color32::from_rgb(0xB0, 0x30, 0x30)), 13.0));
    }
    let (ok, cancel) = buttons(ui, "OK");
    if ok {
        let text = |k: &str| d.fields.get(k).cloned().unwrap_or_default();
        let base = if log { bound(lang, &text("base")).map(|b| if b.is_null() { json!(10.0) } else { b }) } else { Ok(Value::Null) };
        let (Ok(min), Ok(max), Ok(base)) = (bound(lang, &text("min")), bound(lang, &text("max")), base) else {
            d.fields.insert("error".into(), "Enter a number, or leave the box empty for automatic".into());
            return false;
        };
        let (Ok(min2), Ok(max2)) = (bound(lang, &text("min2")), bound(lang, &text("max2"))) else {
            d.fields.insert("error".into(), "Enter a number, or leave the box empty for automatic".into());
            return false;
        };
        let code = |k: &str| Some(text(k)).filter(|f| !f.trim().is_empty()).map_or(Value::Null, Value::String);
        let format = code("format");
        let axis = json!({"min": min, "max": max, "logBase": base, "format": format, "reverseCategories": reverse});
        let mut p = json!({"id": id, "axis": axis});
        if second {
            p["axis2"] = json!({"min": min2, "max": max2, "format": code("format2")});
        }
        return match app.run("chart.options", p) {
            Ok(_) => true,
            Err(e) => {
                d.fields.insert("error".into(), e);
                false
            }
        };
    }
    cancel
}
