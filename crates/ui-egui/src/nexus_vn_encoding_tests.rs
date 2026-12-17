//! NexusOffice: a deck typed in the old TCVN3 fonts says so when it opens, and Review › Convert
//! Encoding turns its text into Unicode.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use crate::{Services, SlideApp};
use deckcraft_engine::Session;

fn first_text(app: &SlideApp) -> String {
    let st = app.session.active().unwrap();
    let slide = &st.doc.slides[st.selection.slide];
    slide.shapes.iter().filter_map(|s| s.text.as_ref()).flat_map(|t| &t.paragraphs).flat_map(|p| &p.runs).map(|r| r.text.as_str()).collect()
}

#[test]
fn a_tcvn3_deck_offers_convert_encoding_and_converts() {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    s.execute("insert.textBox", &json!({"rect": [10, 10, 400, 40], "text": "H\u{00E4} v\u{00B5} t\u{00AA}n"})).unwrap();
    s.execute("text.exit", &json!({})).unwrap();
    s.execute("format.font", &json!({"family": ".VnTime"})).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1600.0, 900.0)).build_ui_state(
        |ui, app: &mut SlideApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        SlideApp::new(s, Services::default()),
    );
    h.run_steps(2);
    assert_eq!(h.state().toast.as_ref().map(|t| t.text.as_str()), Some(crate::toast::LEGACY_HINT));

    h.state_mut().ui.tab = "Review".into();
    h.run_steps(2);
    h.get_by_label("Convert Encoding").click();
    h.run_steps(2);
    assert_eq!(first_text(h.state()), "Họ và tên");
    assert_eq!(h.state().status.as_ref().map(|s| s.0.as_str()), Some("Vietnamese text converted to Unicode"));
}
