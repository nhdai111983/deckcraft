use super::{Icon, SlideApp, Ui, big, big_button, big_toggle, check_boxes, group, json, run};

// ---------- Slide Show / Record / Review / View ----------

pub(super) fn slide_show(app: &mut SlideApp, ui: &mut Ui) {
    group(ui, |ui| {
        if big_button(ui, Icon::PlayFromStart, "Play from\nStart", true).clicked() {
            app.start_show(app.show_start_index(), false);
        }
        if big_button(ui, Icon::PlayFromCurrent, "Play from\nCurrent Slide", true).clicked() {
            let i = app.session.active().map(|d| d.selection.slide).unwrap_or(0);
            app.start_show(i, false);
        }
        let on = app.ui.presenter_view;
        if big_toggle(ui, Icon::PresenterView, "Presenter\nView", true, on).clicked() {
            app.ui.presenter_view = !on;
        }
        big(app, ui, Icon::CustomShow, "Custom\nShow", "app.dialog", json!({"id": "customShow"}));
    });
    group(ui, |ui| {
        big(app, ui, Icon::SetUpShow, "Set Up\nSlide Show", "app.dialog", json!({"id": "setupShow"}));
        let hidden = app.session.active().and_then(|d| d.current_slide().map(|s| s.hidden)).unwrap_or(false);
        if big_toggle(ui, Icon::HideSlide, "Hide\nSlide", true, hidden).clicked() {
            run(app, "slide.hide", json!({}));
        }
    });
    group(ui, |ui| {
        if big_button(ui, Icon::RehearseTimings, "Rehearse\nTimings", true).clicked() {
            app.start_show(app.show_start_index(), false);
            if let Some(s) = app.show.as_mut() {
                s.rehearse = true;
            }
        }
        let r = big_button(ui, Icon::Record, "Record", false);
        let _ = r.on_hover_text(crate::i18n::tl(ui, "Recording narration needs audio capture (coming soon)"));
    });
    group(ui, |ui| {
        let show = app.session.active().map(|d| &d.doc.show);
        let options = [
            ("Use Timings", show.is_none_or(|s| s.use_timings)),
            ("Play Narrations", show.is_none_or(|s| !s.without_narration)),
            ("Show Media Controls", show.is_none_or(|s| s.show_media_controls)),
        ];
        match check_boxes(ui, "slideShow", 3, &options) {
            Some((0, on)) => run(app, "show.setup", json!({"useTimings": on})),
            Some((1, on)) => run(app, "show.setup", json!({"noNarration": !on})),
            Some((_, on)) => run(app, "show.setup", json!({"showMediaControls": on})),
            None => {}
        }
    });
}

pub(super) fn record(app: &mut SlideApp, ui: &mut Ui) {
    group(ui, |ui| {
        let r = big_button(ui, Icon::Cameo, "Cameo", false);
        let _ = r.on_hover_text(crate::i18n::tl(ui, "Camera capture is not available yet"));
        if big_button(ui, Icon::PlayFromStart, "From\nBeginning", true).clicked() {
            app.start_show(app.show_start_index(), false);
            if let Some(s) = app.show.as_mut() {
                s.rehearse = true;
            }
        }
        if big_button(ui, Icon::PlayFromCurrent, "From\nCurrent Slide", true).clicked() {
            let i = app.session.active().map(|d| d.selection.slide).unwrap_or(0);
            app.start_show(i, false);
            if let Some(s) = app.show.as_mut() {
                s.rehearse = true;
            }
        }
    });
    group(ui, |ui| {
        if big_button(ui, Icon::Help, "Learn\nMore", true).clicked() {
            app.open_url(deckcraft_engine::links::APP_PAGE);
        }
    });
}
