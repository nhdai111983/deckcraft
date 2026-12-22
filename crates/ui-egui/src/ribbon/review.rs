use super::{Icon, SlideApp, Ui, Value, big, big_button, big_toggle, enabled, group, json, rows, run, small_button, tip};

fn comment_nav(app: &mut SlideApp, ui: &mut Ui, forward: bool) {
    let (icon, label, id) = if forward { (Icon::NextComment, "Next", "comment.next") } else { (Icon::PrevComment, "Previous", "comment.prev") };
    if small_button(ui, icon, label, enabled(app, id), false).on_hover_text(tip(id, label)).clicked() {
        let params = match app.ui.comment_focus {
            Some((slide, index)) if app.session.active().is_some_and(|d| d.selection.slide == slide) => json!({"slide": slide, "index": index}),
            _ => json!({}),
        };
        if let Ok(v) = app.run(id, params)
            && let (Some(slide), Some(index)) = (v.get("slide").and_then(Value::as_u64), v.get("index").and_then(Value::as_u64))
            && let (Ok(slide), Ok(index)) = (usize::try_from(slide), usize::try_from(index))
        {
            app.ui.comment_focus = Some((slide, index));
            app.ui.pane = Some("comments".into());
        }
    }
}

/// NexusOffice: text in the old TCVN3 and VNI fonts to Unicode, saying in the status bar what
/// happened.
fn convert_encoding(app: &mut SlideApp, ui: &mut Ui) {
    use deckcraft_engine::cmd::nexus_vn_encoding::ID;
    let label = "Convert\nEncoding";
    let r = big_button(ui, Icon::TextDirection, label, enabled(app, ID)).on_hover_text(tip(ID, "Convert Vietnamese Encoding"));
    if r.clicked()
        && let Ok(v) = app.run(ID, json!({}))
    {
        let none = v.get("runs").and_then(Value::as_u64) == Some(0);
        app.set_status(if none { "No text in TCVN3 or VNI fonts was found." } else { "Vietnamese text converted to Unicode" });
    }
    crate::qat::ribbon_menu(app, &r, Icon::TextDirection, label, ID, &json!({}));
}

pub(super) fn review(app: &mut SlideApp, ui: &mut Ui) {
    group(ui, |ui| {
        big(app, ui, Icon::Spelling, "Spelling", "app.dialog", json!({"id": "spelling"}));
        big(app, ui, Icon::Thesaurus, "Thesaurus", "review.thesaurusPane", json!({}));
    });
    group(ui, |ui| {
        big(app, ui, Icon::Accessibility, "Check\nAccessibility", "app.dialog", json!({"id": "accessibility"}));
    });
    group(ui, |ui| {
        let r = big_button(ui, Icon::Translate, "Translate", false);
        let _ = r.on_hover_text(crate::i18n::tl(ui, "Translation needs a language model (not bundled)"));
        big(app, ui, Icon::Language, "Language", "app.dialog", json!({"id": "language"}));
        convert_encoding(app, ui);
    });
    group(ui, |ui| {
        big(app, ui, Icon::Compare, "Compare", "app.compareDialog", json!({}));
        let comparing = enabled(app, "review.endCompare");
        if big_button(ui, Icon::Check, "Accept\nAll", comparing).clicked() {
            run(app, "review.accept", json!({"all": true}));
        }
        if big_button(ui, Icon::Close, "End\nReview", comparing).clicked() {
            run(app, "review.endCompare", json!({}));
            if app.ui.pane.as_deref() == Some("revisions") {
                app.ui.pane = None;
            }
        }
    });
    group(ui, |ui| {
        big(app, ui, Icon::NewComment, "New\nComment", "app.dialog", json!({"id": "comment"}));
        rows(ui, |ui| {
            comment_nav(app, ui, false);
            comment_nav(app, ui, true);
        });
        big(app, ui, Icon::DeleteComment, "Delete", "comment.delete", json!({}));
        let show = app.ui.pane.as_deref() == Some("comments");
        if big_toggle(ui, Icon::ShowComments, "Show\nComments", true, show).clicked() {
            let _ = app.run("view.pane", json!({"pane": "comments", "toggle": true}));
        }
    });
}
