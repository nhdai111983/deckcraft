use super::{Icon, ShapeKind, SlideApp, Ui, big, big_button, check_boxes, group, json, run};

pub(super) fn playback(app: &mut SlideApp, ui: &mut Ui) {
    let m = app
        .session
        .active()
        .and_then(|d| d.selected_shapes().into_iter().find_map(|s| if let ShapeKind::Media(m) = &s.kind { Some(m.clone()) } else { None }));
    group(ui, |ui| {
        let playing = app.session.active().and_then(|d| d.selection.shapes.first().copied()).is_some_and(|id| app.media.is_playing(id));
        if big_button(ui, if playing { Icon::Pause } else { Icon::Play }, if playing { "Pause" } else { "Play" }, m.is_some()).clicked() {
            run(app, "media.toggle", json!({}));
        }
        big(app, ui, Icon::TrimMedia, "Trim", "app.dialog", json!({"id": "trim"}));
    });
    group(ui, |ui| {
        let on = |f: fn(&deckcraft_model::MediaClip) -> bool| m.as_ref().is_some_and(f);
        let options = [
            ("Start Automatically", "autoplay", on(|x| x.autoplay)),
            ("Play Across Slides", "acrossSlides", on(|x| x.play_across_slides)),
            ("Loop until Stopped", "loop", on(|x| x.loop_play)),
            ("Hide During Show", "hide", on(|x| x.hide_while_not_playing)),
            ("Rewind after Playing", "rewind", on(|x| x.rewind)),
            ("Play Full Screen", "fullScreen", on(|x| x.full_screen)),
        ];
        let clicked = check_boxes(ui, "playback", 3, &options.map(|(label, _, on)| (label, on)));
        if let Some((key, on)) = clicked.and_then(|(i, on)| options.get(i).map(|o| (o.1, on))) {
            run(app, "media.options", json!({ key: on }));
        }
    });
    group(ui, |ui| {
        let r = big_button(ui, Icon::Volume, "Volume", m.is_some());
        egui::Popup::menu(&r).show(|ui| {
            for (l, v) in [("Low", 0.25), ("Medium", 0.5), ("High", 1.0), ("Mute", 0.0)] {
                if ui.button(crate::i18n::tl(ui, l)).clicked() {
                    run(app, "media.options", json!({"volume": v}));
                }
            }
        });
    });
}
