use super::lang_of;
use super::{Dialog, SlideApp, Ui, Value, check, field, json, num};
use crate::i18n::tl;
use crate::i18n::units;

/// The export dialog's Animated GIF options (size, seconds per slide, loop, slide range, hidden
/// slides) as `file.export` params; a slide range that doesn't fit the deck is an error message.
pub(super) fn gif_options(app: &SlideApp, ui: &mut Ui, d: &mut Dialog) -> Result<Value, String> {
    frame_options(app, ui, d, "medium", |ui, d| ("loop", check(ui, d, "Loop forever", "gifLoop", true)))
}

/// NexusOffice: the video's options: those of a GIF, with sound and slide timings for the loop.
pub(super) fn video_options(app: &SlideApp, ui: &mut Ui, d: &mut Dialog) -> Result<Value, String> {
    let mut timings = true;
    let mut p = frame_options(app, ui, d, "large", |ui, d| {
        timings = check(ui, d, "Use the slides' own timings", "videoTimings", true);
        ("sound", check(ui, d, "With sound", "videoSound", true))
    })?;
    p["useTimings"] = json!(timings);
    Ok(p)
}

/// Size, seconds per slide, slide range and hidden slides, with the format's `own` check boxes
/// (which answer with a parameter) before the last.
fn frame_options(
    app: &SlideApp,
    ui: &mut Ui,
    d: &mut Dialog,
    first_size: &str,
    own: impl FnOnce(&mut Ui, &mut Dialog) -> (&'static str, bool),
) -> Result<Value, String> {
    use deckcraft_engine::gif_export::{MAX_SECONDS, MAX_WIDTH, MIN_SECONDS, MIN_WIDTH, SIZE_PRESETS};
    let n = app.session.active().map_or(0, |s| s.doc.slides.len());
    let size = d.get("gifSize", first_size);
    let size_label = |k: &str| match k {
        "small" => "Small (640 px wide)",
        "large" => "Large (1280 px wide)",
        "extraLarge" => "Extra Large (1920 px wide)",
        "custom" => "Custom width",
        _ => "Medium (960 px wide)",
    };
    ui.add_space(4.0);
    let name = tl(ui, "Size:");
    crate::nexus_dialog::field_row(ui, &name, false, |ui, width, field| {
        let combo = craft_ui::ComboBox::from_id_salt("gif_size")
            .icon(crate::nexus_combo::chevron)
            .width(width)
            .selected_text(tl(ui, size_label(&size)))
            .show_ui(ui, |ui| {
                for k in SIZE_PRESETS.iter().map(|(k, _)| *k).chain(["custom"]) {
                    if ui.selectable_label(size == k, tl(ui, size_label(k))).clicked() {
                        d.fields.insert("gifSize".into(), k.into());
                    }
                }
            });
        let _ = combo.response.labelled_by(field);
    });
    if size == "custom" {
        field(ui, d, "Width (pixels):", "gifWidth", "960");
    }
    field(ui, d, "Seconds per slide:", "gifSeconds", "5");
    let n_text = n.max(1).to_string();
    field(ui, d, "From slide:", "gifFrom", "1");
    field(ui, d, "To slide:", "gifTo", &n_text);
    let (own, on) = own(ui, d);
    let hidden = check(ui, d, "Include hidden slides", "gifHidden", false);

    let width = if size == "custom" {
        let w = num(d, "gifWidth", 960.0).round();
        if !(f64::from(MIN_WIDTH)..=f64::from(MAX_WIDTH)).contains(&w) {
            return Err(lang_of(d).fill("Width: enter {min} to {max} pixels", &[("min", &MIN_WIDTH.to_string()), ("max", &MAX_WIDTH.to_string())]));
        }
        json!(w as u32)
    } else {
        json!(size)
    };
    let seconds = num(d, "gifSeconds", f64::NAN);
    if deckcraft_engine::gif_export::check_seconds(seconds).is_err() {
        let lang = lang_of(d);
        let (min, max) = (units::localize(lang, &MIN_SECONDS.to_string()).into_owned(), units::localize(lang, &MAX_SECONDS.to_string()).into_owned());
        return Err(lang.fill("Seconds per slide: enter {min} to {max}", &[("min", &min), ("max", &max)]));
    }
    let mut p = json!({"width": width, "secondsPerSlide": seconds, "includeHidden": hidden});
    p[own] = json!(on);
    let (from, to) = (num(d, "gifFrom", 1.0).round(), num(d, "gifTo", n as f64).round());
    if !(from >= 1.0 && from <= to && to <= n as f64) {
        return Err(lang_of(d).fill("Slides: choose a range from 1 to {n}", &[("n", &n.to_string())]));
    }
    if from > 1.0 || to < n as f64 {
        p["slides"] = json!(((from as usize - 1)..(to as usize)).collect::<Vec<_>>());
    }
    Ok(p)
}
