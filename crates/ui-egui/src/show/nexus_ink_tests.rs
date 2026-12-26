//! Writing on slides while presenting: each slide keeps its marks, the eraser takes lines away,
//! and the question at the end keeps them as ink (one undo step) or drops them.

use deckcraft_engine::Session;
use deckcraft_model::{InkStroke, ShapeKind};
use egui::{Key, Modifiers, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::{Tip, Tool};
use crate::{Services, SlideApp};

type App = Harness<'static, SlideApp>;

/// A show of two blank slides, on the first.
fn show() -> App {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    s.execute("slide.delete", &json!({"index": 0})).unwrap();
    let app = SlideApp::new(s, Services::default());
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_step_dt(1.0 / 60.0).build_ui_state(
        |ui, app: &mut SlideApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        app,
    );
    h.run_steps(3);
    h.state_mut().start_show(0, false);
    h.run_steps(2);
    h
}

fn drag(h: &mut App, points: &[(f32, f32)]) {
    let mut last = pos2(0.0, 0.0);
    for (i, (x, y)) in points.iter().enumerate() {
        last = pos2(*x, *y);
        if i == 0 {
            h.hover_at(last);
            h.run_steps(1);
            h.drag_at(last);
        } else {
            h.hover_at(last);
        }
        h.run_steps(1);
    }
    h.drop_at(last);
    h.run_steps(2);
}

fn command(h: &mut App, key: Key) {
    h.key_press_modifiers(Modifiers::COMMAND, key);
    h.run_steps(2);
}

fn press(h: &mut App, key: Key) {
    h.key_press(key);
    h.run_steps(3);
}

/// Lines on the slide on screen.
fn marks(h: &App) -> usize {
    let app = h.state();
    let (show, d) = (app.show.as_ref().unwrap(), app.session.active().unwrap());
    show.ink.marks(d.uid, show.written_on(&d.doc)).len()
}

fn ink(h: &App, slide: usize) -> Vec<InkStroke> {
    let doc = &h.state().session.active().unwrap().doc;
    doc.slides[slide]
        .shapes
        .iter()
        .filter_map(|s| if let ShapeKind::Ink { strokes } = &s.kind { Some(strokes.clone()) } else { None })
        .flatten()
        .collect()
}

fn dialog(h: &App) -> Option<&str> {
    h.state().dialog.as_ref().map(|d| d.id.as_str())
}

/// Highlight the first slide, write on the second, end the show.
fn write_on_both(h: &mut App) {
    command(h, Key::I);
    drag(h, &[(300.0, 300.0), (400.0, 300.0), (500.0, 300.0)]);
    press(h, Key::ArrowRight);
    assert_eq!(marks(h), 0, "the next slide starts clean");
    command(h, Key::P);
    drag(h, &[(300.0, 400.0), (400.0, 450.0)]);
    press(h, Key::ArrowLeft);
    assert_eq!(marks(h), 1, "going back finds the marks again");
    press(h, Key::Escape);
    assert!(h.state().show.is_none());
}

#[test]
fn kept_marks_become_ink_on_their_slides_in_one_undo_step() {
    let mut h = show();
    write_on_both(&mut h);
    assert_eq!(dialog(&h), Some("keepInk"));
    assert!(ink(&h, 0).is_empty(), "nothing is on the slides before the answer");
    h.get_by_label("Keep").click();
    h.run_steps(3);
    assert_eq!(dialog(&h), None);
    let (first, second) = (ink(&h, 0), ink(&h, 1));
    assert_eq!((first.len(), second.len()), (1, 1));
    assert!(first[0].highlighter && !second[0].highlighter);
    assert!(first[0].width > second[0].width);
    let (start, end) = (first[0].points[0], first[0].points[first[0].points.len() - 1]);
    assert!(end.0 > start.0 && (end.1 - start.1).abs() < 1.0, "the line keeps its shape: {start:?} {end:?}");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert!(ink(&h, 0).is_empty() && ink(&h, 1).is_empty(), "one step takes all of it back");
}

#[test]
fn discarded_marks_leave_the_presentation_as_it_was() {
    let mut h = show();
    write_on_both(&mut h);
    h.get_by_label("Discard").click();
    h.run_steps(3);
    assert_eq!(dialog(&h), None);
    assert!(ink(&h, 0).is_empty() && ink(&h, 1).is_empty());
}

/// Ending through a command asks too, and closing the question without an answer loses nothing.
#[test]
fn closing_the_question_keeps_the_ink() {
    let mut h = show();
    command(&mut h, Key::P);
    drag(&mut h, &[(300.0, 300.0), (400.0, 300.0)]);
    h.state_mut().run("show.end", json!({})).unwrap();
    h.run_steps(3);
    assert_eq!(dialog(&h), Some("keepInk"));
    press(&mut h, Key::Escape);
    assert_eq!(dialog(&h), None);
    assert_eq!(ink(&h, 0).len(), 1);
}

#[test]
fn the_eraser_takes_the_lines_it_touches_and_e_wipes_the_slide() {
    let mut h = show();
    command(&mut h, Key::P);
    drag(&mut h, &[(300.0, 300.0), (500.0, 300.0)]);
    drag(&mut h, &[(300.0, 400.0), (500.0, 400.0)]);
    drag(&mut h, &[(300.0, 500.0), (500.0, 500.0)]);
    assert_eq!(marks(&h), 3);
    command(&mut h, Key::E);
    // Across the middle of the first line only, between the points it was drawn with.
    drag(&mut h, &[(400.0, 260.0), (400.0, 340.0)]);
    assert_eq!(marks(&h), 2);
    press(&mut h, Key::E);
    assert_eq!(marks(&h), 0);
    press(&mut h, Key::Escape);
    assert!(h.state().show.is_none());
    assert_eq!(dialog(&h), None, "nothing left to ask about");
}

/// A host closing the tab in the middle of a show gets the question instead of losing the ink.
#[test]
fn a_host_closing_the_tab_asks_about_the_ink_first() {
    let mut h = show();
    h.state_mut().embedded = true;
    let ctx = h.ctx.clone();
    assert!(!h.state_mut().end_show_for_close(&ctx), "nothing was written: the tab can close");
    assert!(h.state().show.is_none(), "the show is over either way");
    h.state_mut().start_show(0, false);
    h.run_steps(2);
    command(&mut h, Key::P);
    drag(&mut h, &[(300.0, 300.0), (400.0, 300.0)]);
    assert!(h.state_mut().end_show_for_close(&ctx));
    h.run_steps(3);
    assert!(h.state_mut().end_show_for_close(&ctx), "still asking");
    h.get_by_label("Keep").click();
    h.run_steps(3);
    assert!(!h.state_mut().end_show_for_close(&ctx), "answered");
    assert_eq!(ink(&h, 0).len(), 1);
}

/// Lines drawn on the slide in the presenter's window: how many, and where they start in the slide.
fn presenter_draws(show: super::Show, doc: std::sync::Arc<deckcraft_model::Presentation>) -> Vec<egui::Pos2> {
    let mut h = Harness::builder().with_size(egui::vec2(1100.0, 700.0)).build_ui_state(
        |ui, (doc, show, keep): &mut (std::sync::Arc<deckcraft_model::Presentation>, super::Show, bool)| {
            crate::show::presenter_window(ui.ctx(), show, doc, 0.0, keep);
        },
        (doc, show, true),
    );
    h.run_steps(2);
    let lines = |s: &egui::Shape| if let egui::Shape::Path(p) = s { (!p.closed).then(|| p.points[0]) } else { None };
    h.output().shapes.iter().filter_map(|s| lines(&s.shape)).collect()
}

/// The presenter's own window shows the ink of the slide on screen, and only that slide's.
#[test]
fn the_presenters_window_shows_the_ink() {
    let doc = show().state().session.active().unwrap().doc.clone();
    let written = |slide: usize| {
        let mut show = super::Show::new(&doc, slide, false, true);
        for x in [0.25, 0.75] {
            show.ink.draw_to(1, Some(doc.slides[0].id), pos2(x, 0.5));
        }
        show
    };
    let drawn = presenter_draws(written(0), doc.clone());
    assert_eq!(drawn.len(), 1);
    assert!(drawn[0].x < 550.0, "on the current slide, left of the next one: {drawn:?}");
    assert!(presenter_draws(written(1), doc.clone()).is_empty());
}

/// The black screen is a board to write on; what is written there is on no slide.
#[test]
fn marks_on_the_black_screen_are_not_the_slides() {
    let mut h = show();
    command(&mut h, Key::P);
    press(&mut h, Key::B);
    drag(&mut h, &[(300.0, 300.0), (500.0, 300.0)]);
    assert_eq!(marks(&h), 1);
    press(&mut h, Key::B);
    assert_eq!(marks(&h), 0);
    press(&mut h, Key::Escape);
    assert_eq!(dialog(&h), None);
}

/// Each tool is a named button in the bar that says whether it is in hand; one is at a time.
#[test]
fn the_bars_buttons_pick_one_tool() {
    let mut h = show();
    h.hover_at(pos2(600.0, 300.0));
    h.run_steps(2);
    for (name, tool) in
        [("Highlighter", Tool::Mark(Tip::Highlighter)), ("Eraser", Tool::Mark(Tip::Eraser)), ("Laser", Tool::Laser), ("Pen", Tool::Mark(Tip::Pen))]
    {
        h.get_by_label(name).click();
        h.run_steps(2);
        let show = h.state().show.as_ref().unwrap();
        let on: Vec<Tool> = [Tool::Mark(Tip::Pen), Tool::Mark(Tip::Highlighter), Tool::Mark(Tip::Eraser), Tool::Laser]
            .into_iter()
            .filter(|t| show.uses(*t))
            .collect();
        assert_eq!(on, [tool], "{name}");
        assert_eq!(marks(&h), 0, "a click on the bar is not a mark");
    }
}
