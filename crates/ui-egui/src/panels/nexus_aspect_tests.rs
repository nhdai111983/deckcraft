//! Format Shape › Size: Lock aspect ratio shows and changes what the shape itself has.

use deckcraft_engine::Session;
use egui::accesskit::Toggled;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use serde_json::json;

use crate::i18n::Language;
use crate::{Services, SlideApp};

#[test]
fn the_lock_is_the_selected_shapes_own() {
    let mut s = Session::with_new();
    let mut insert = |x: f64| s.execute("shape.insert", &json!({"preset": "rect", "rect": [x, 80.0, 200.0, 100.0]})).unwrap()["id"].as_u64().unwrap();
    let (a, b) = (insert(60.0), insert(400.0));
    s.execute("edit.select", &json!({"ids": [a]})).unwrap();
    let mut app = SlideApp::new(s, Services::default());
    app.ui.language = Language::Vi;
    app.ui.pane = Some("formatShape".into());
    let mut h = Harness::builder().with_size(egui::vec2(1800.0, 1100.0)).build_ui_state(
        |ui, app: &mut SlideApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        app,
    );
    h.run_steps(3);
    h.get_by_label(&Language::Vi.tr("Size & Properties")).click();
    h.run_steps(3);
    let ticked = |h: &Harness<'_, SlideApp>| h.get_by_label("Khóa tỉ lệ").accesskit_node().toggled() == Some(Toggled::True);
    assert!(!ticked(&h));
    h.get_by_label("Khóa tỉ lệ").click();
    h.run_steps(3);
    assert!(ticked(&h));
    // The other shape has its own, and this one still has its when it is selected again.
    for (id, on) in [(b, false), (a, true)] {
        h.state_mut().run("edit.select", json!({"ids": [id]})).unwrap();
        h.run_steps(3);
        assert_eq!(ticked(&h), on, "shape {id}");
    }
    h.state_mut().run("shape.resize", json!({"w": 300.0})).unwrap();
    let st = h.state().session.active().unwrap();
    let x = st.shape(deckcraft_model::ShapeId(a as u32)).unwrap().xfrm.unwrap();
    assert_eq!((x.w, x.h), (300.0, 150.0));
}
