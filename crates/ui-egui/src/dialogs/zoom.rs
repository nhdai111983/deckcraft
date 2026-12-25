use super::lang_of;
use super::std_number;
use super::{Dialog, SlideApp, Ui, buttons};
use crate::i18n::tl;
use crate::nexus_dialog::Inputs as _;

/// Preset percents in the Zoom dialog, largest first.
const ZOOM_PRESETS: &[u32] = &[400, 200, 150, 100, 75, 66, 50, 33];

/// A typed zoom percent (10%–400%) as a scale ([`crate::zoom_scale`]). `None` when it is not a finite number.
pub fn parse_zoom_percent(text: &str) -> Option<f32> {
    let t = text.trim().trim_end_matches('%').trim();
    if t.is_empty() {
        return None;
    }
    let v = t.parse::<f64>().ok().filter(|n| n.is_finite())?;
    Some(crate::zoom_scale(v as f32))
}

/// Zoom dialog: a percent or Fit. Nothing changes until OK.
pub(super) fn zoom_dialog(app: &mut SlideApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    if !d.fields.contains_key("mode") {
        let shown = app.ui.zoom.unwrap_or(app.canvas_scale);
        let pct = if shown.is_finite() { crate::zoom_percent(shown).round().clamp(10.0, 400.0) } else { 100.0 };
        d.fields.insert("mode".into(), if app.ui.zoom.is_none() { "fit".into() } else { "percent".into() });
        d.fields.insert("percent".into(), format!("{pct:.0}"));
    }
    let mut mode = d.get("mode", "percent");
    let mut percent = d.get("percent", "100");
    crate::nexus_dialog::section(ui, "Zoom to");
    if ui.radio_button(mode == "fit", tl(ui, "Fit")).clicked() {
        mode = "fit".into();
    }
    for pct in ZOOM_PRESETS {
        let on = mode == "percent" && percent == pct.to_string();
        if ui.radio_button(on, format!("{pct}%")).clicked() {
            mode = "percent".into();
            percent = pct.to_string();
        }
    }
    let label = tl(ui, "Percent:");
    crate::nexus_dialog::field_row(ui, &label, false, |ui, _, label| {
        let edit = ui.add(crate::nexus_dialog::line(&mut percent).desired_width(72.0)).labelled_by(label);
        if edit.changed() {
            mode = "percent".into();
        }
        ui.label("%");
    });
    d.fields.insert("mode".into(), mode.clone());
    d.fields.insert("percent".into(), percent.clone());
    let (ok, cancel) = buttons(ui, "OK");
    if ok {
        if mode == "fit" {
            app.ui.zoom = None;
            return true;
        }
        match parse_zoom_percent(&std_number(lang_of(d), &percent)) {
            Some(scale) => app.ui.zoom = Some(scale),
            None => {
                app.set_status("Enter a zoom percent");
                return false;
            }
        }
    }
    ok || cancel
}

#[cfg(test)]
mod zoom_tests {
    use super::parse_zoom_percent;

    fn near(v: f32, want: f32) -> bool {
        (v - want).abs() < 1.0e-4
    }

    #[test]
    fn zoom_percent_accepts_a_number_and_clamps() {
        // 100 % is actual size: 96 screen points for the 72 points of an inch.
        let actual = 96.0 / 72.0;
        assert!(parse_zoom_percent("150").is_some_and(|v| near(v, 1.5 * actual)));
        assert!(parse_zoom_percent("150%").is_some_and(|v| near(v, 1.5 * actual)));
        assert!(parse_zoom_percent("  100 ").is_some_and(|v| near(v, actual)));
        assert!(parse_zoom_percent("1").is_some_and(|v| near(v, 0.1 * actual)));
        assert!(parse_zoom_percent("900").is_some_and(|v| near(v, 4.0 * actual)));
        assert!(parse_zoom_percent("").is_none());
        assert!(parse_zoom_percent("fit").is_none());
        assert!(parse_zoom_percent("nan").is_none());
        assert!(parse_zoom_percent("inf").is_none());
    }
}
