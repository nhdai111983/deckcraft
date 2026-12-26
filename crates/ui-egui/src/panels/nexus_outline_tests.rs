//! The diagram's outline pane: lines pasted, the arrows, lines removed, and the layouts under it.

use deckcraft_engine::Session;
use egui::{Event, Key};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use serde_json::json;

use crate::i18n::Language;
use crate::{Services, SlideApp};

type App = Harness<'static, SlideApp>;

fn pane(items: &[&str]) -> App {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    s.execute("insert.smartArt", &json!({"kind": "process", "items": items})).unwrap();
    let mut app = SlideApp::new(s, Services::default());
    app.ui.language = Language::Vi;
    app.ui.pane = Some("smartart".into());
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
        |ui, app: &mut SlideApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        app,
    );
    h.run_steps(3);
    h
}

fn outline(h: &App) -> Vec<(String, u8)> {
    let (_, d) = deckcraft_engine::cmd::smartart::selected(h.state().session.active().unwrap()).unwrap();
    d.nodes.into_iter().map(|n| (n.text, n.level)).collect()
}

fn said(lines: &[(&str, u8)]) -> Vec<(String, u8)> {
    lines.iter().map(|(t, l)| ((*t).to_string(), *l)).collect()
}

fn undos(h: &App) -> usize {
    h.state().session.active().unwrap().history.undo.len()
}

fn click_line(h: &mut App, text: &str) {
    h.get_all_by_value(text).find(|n| n.accesskit_node().role() == egui::accesskit::Role::TextInput).unwrap().click();
    h.run_steps(2);
    press(h, Key::End);
}

fn press(h: &mut App, key: Key) {
    h.key_press(key);
    h.run_steps(4);
}

fn say(h: &mut App, event: Event) {
    h.event(event);
    h.run_steps(4);
}

#[test]
fn pasted_lines_are_nodes_in_one_undo_step() {
    let mut h = pane(&["Một", "Hai"]);
    click_line(&mut h, "Một");
    let before = undos(&h);
    say(&mut h, Event::Paste(" phần\nChi tiết\n\tSâu hơn\n".into()));
    let pasted = said(&[("Một phần", 0), ("Chi tiết", 0), ("Sâu hơn", 1), ("Hai", 0)]);
    assert_eq!(outline(&h), pasted);
    assert_eq!(undos(&h), before + 1);
    // The keyboard is on the last of them.
    say(&mut h, Event::Text("!".into()));
    press(&mut h, Key::ArrowDown);
    assert_eq!(outline(&h)[2].0, "Sâu hơn!");
    say(&mut h, Event::Text("?".into()));
    press(&mut h, Key::ArrowUp);
    assert_eq!(outline(&h)[3].0, "Hai?", "the arrow went to the next line, and leaving it kept its text");
}

#[test]
fn a_line_emptied_goes_away_with_its_shape() {
    let mut h = pane(&["Một", "A", "Ba"]);
    click_line(&mut h, "A");
    press(&mut h, Key::Backspace);
    assert_eq!(outline(&h).len(), 3, "the last letter goes first");
    let before = undos(&h);
    press(&mut h, Key::Backspace);
    assert_eq!(outline(&h), said(&[("Một", 0), ("Ba", 0)]));
    assert_eq!(undos(&h), before + 1);
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(outline(&h), said(&[("Một", 0), ("A", 0), ("Ba", 0)]), "one step brings the line back with its text");
}

#[test]
fn tab_on_the_first_line_keeps_the_keyboard_there() {
    let mut h = pane(&["Một", "Hai"]);
    click_line(&mut h, "Một");
    press(&mut h, Key::Tab);
    say(&mut h, Event::Text("!".into()));
    press(&mut h, Key::ArrowDown);
    assert_eq!(outline(&h), said(&[("Một!", 0), ("Hai", 0)]));
}

#[test]
fn one_click_under_the_outline_changes_the_layout() {
    let _gpu = crate::gpu_lock::gpu_lock();
    let mut h = pane(&["Một", "\tHai"]);
    click_line(&mut h, "Hai");
    say(&mut h, Event::Text(" nữa".into()));
    let name = Language::Vi.tr("Basic Cycle").into_owned();
    h.get_by_role_and_label(egui::accesskit::Role::Button, &name).click();
    h.run_steps(4);
    let kind = deckcraft_engine::cmd::smartart::selected(h.state().session.active().unwrap()).unwrap().1.kind;
    assert_eq!(kind, "cycle");
    assert_eq!(outline(&h), said(&[("Một", 0), ("Hai nữa", 1)]), "with what was being typed");
}
