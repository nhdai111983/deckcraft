//! Format Shape: every row shows what the selected shape has, not only the buttons that change it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use deckcraft_engine::Session;
use egui::accesskit::{Role, Toggled};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use crate::{Services, SlideApp};

/// The Format pane at `tab` with one selected rectangle, after `edits` ran on it.
fn pane(tab: &str, edits: &[(&str, Value)]) -> Harness<'static, SlideApp> {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    let id = s.execute("shape.insert", &json!({"preset": "rect", "rect": [72.0, 36.0, 144.0, 108.0]})).unwrap()["id"].as_u64().unwrap();
    s.execute("edit.select", &json!({"ids": [id]})).unwrap();
    for (cmd, p) in edits {
        s.execute(cmd, p).unwrap();
    }
    let mut app = SlideApp::new(s, Services::default());
    app.ui.pane = Some("format".into());
    app.ui.format_tab = tab.into();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1000.0)).build_ui_state(
        |ui, app: &mut SlideApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        app,
    );
    h.run_steps(3);
    h
}

/// Whether the control named `name` reads as chosen.
fn chosen(h: &Harness<'_, SlideApp>, name: &str) -> bool {
    h.query_all_by_label(name).any(|n| {
        let node = n.accesskit_node();
        node.toggled() == Some(Toggled::True) || node.is_selected() == Some(true)
    })
}

#[test]
fn text_options_mark_the_alignment_and_the_fit_in_use() {
    let mut h = pane("text", &[("format.anchor", json!({"anchor": "bottom"})), ("format.autofit", json!({"mode": "shrink"}))]);
    assert!(chosen(&h, "Bottom") && !chosen(&h, "Middle"));
    assert!(chosen(&h, "Shrink text on overflow") && !chosen(&h, "Do not Autofit"));
    h.get_by_label("Resize shape to fit text").click();
    h.run_steps(3);
    assert!(chosen(&h, "Resize shape to fit text") && !chosen(&h, "Shrink text on overflow"));
}

#[test]
fn a_reflection_preset_is_marked_while_it_is_the_one_in_use() {
    let mut h = pane("effects", &[("shape.effects", json!({"reflection": "half"}))]);
    assert!(chosen(&h, "Half") && !chosen(&h, "Full"));
    h.state_mut().run("shape.effects", json!({"reflectionProps": {"size": 0.7}})).unwrap();
    h.run_steps(3);
    assert!(!chosen(&h, "Half"), "a size of the user's own is no preset");
}

#[test]
fn the_line_rows_show_the_dash_and_set_the_transparency() {
    let mut h = pane("fill", &[("shape.line", json!({"color": "accent2", "width": 3, "dash": "lgDashDot"}))]);
    let dash =
        |h: &Harness<'_, SlideApp>| h.query_all_by_role(Role::ComboBox).any(|n| n.accesskit_node().value().is_some_and(|v| v == "Long Dash Dot"));
    assert!(dash(&h), "the Dash type menu names the dash in use");
    let alpha = |h: &Harness<'_, SlideApp>| {
        let st = h.state().session.active().unwrap();
        let line = st.shape(st.selection.shapes[0]).unwrap().line.clone().unwrap();
        match line.fill {
            Some(deckcraft_model::Fill::Solid { color }) => color.alpha(),
            _ => 0.0,
        }
    };
    assert!((alpha(&h) - 1.0).abs() < 1e-9);
    // A click at the slider's middle.
    h.get_by_role_and_label(Role::Slider, "Transparency of the line").click();
    h.run_steps(3);
    assert!((0.1..0.9).contains(&alpha(&h)), "{}", alpha(&h));
    assert!(dash(&h), "the dash stays");
}
