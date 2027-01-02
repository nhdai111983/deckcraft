//! NexusOffice: what a Vietnamese keyboard sends the window, and what Undo makes of it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use deckcraft_engine::Session;
use serde_json::json;

use crate::{Services, SlideApp};

/// Keys as the system delivers them: text, and Backspace as a key press.
#[test]
fn a_syllable_mended_by_the_keyboard_never_comes_back_half_made() {
    let mut session = Session::new();
    session.execute("file.new", &json!({})).unwrap();
    session.execute("insert.textBox", &json!({"rect": [50, 50, 500, 80]})).unwrap();
    let app = SlideApp::new(session, Services::default());
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_max_steps(64).build_ui_state(
        |ui, app: &mut SlideApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(8);
    let text = |h: &egui_kittest::Harness<'_, SlideApp>| {
        let st = h.state().session.active().unwrap();
        st.shapes().iter().filter(|s| s.ph.is_none()).filter_map(|s| s.text.as_ref()).map(|t| t.text()).collect::<String>()
    };
    for act in ["V", "i", "e", "<", "ê", "t", "<", "<", "ệt"] {
        if act == "<" {
            h.key_press(egui::Key::Backspace)
        } else {
            h.event(egui::Event::Text(act.into()))
        }
        h.run_steps(6);
    }
    assert_eq!(text(&h), "Việt");
    for want in ["Vi", "V", ""] {
        h.state_mut().run("edit.undo", json!({})).unwrap();
        assert_eq!(text(&h), want);
    }
    for want in ["V", "Vi", "Việt"] {
        h.state_mut().run("edit.redo", json!({})).unwrap();
        assert_eq!(text(&h), want);
    }
}
