//! Reuse Slides shows each slide before it is inserted, says why a file can't be used, and draws
//! a long file's slides a few at a time.

use deckcraft_engine::Session;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use serde_json::json;

use crate::i18n::Language;
use crate::{Services, SlideApp};

fn deck(slides: usize) -> Session {
    let mut s = Session::with_new();
    for i in 1..slides {
        s.execute("slide.new", &json!({"layout": "titleAndContent", "title": format!("Trang {i}")})).unwrap();
    }
    s
}

fn window(file: Vec<u8>, name: &'static str) -> Harness<'static, SlideApp> {
    let services = Services {
        pick_open: Some(Box::new(move |_| Some(format!("/tmp/{name}")))),
        read: Some(Box::new(move |_| Ok(file.clone()))),
        ..Services::default()
    };
    let mut app = SlideApp::new(Session::with_new(), services);
    app.ui.language = Language::Vi;
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_step_dt(1.0 / 60.0).build_ui_state(
        |ui, app: &mut SlideApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        app,
    );
    h.run_steps(3);
    h.state_mut().run("app.reuseSlidesDialog", json!({})).unwrap();
    h.run_steps(3);
    h
}

/// Steps until `done`, giving the drawing thread time.
fn wait(h: &mut Harness<'_, SlideApp>, done: impl Fn(&Harness<'_, SlideApp>) -> bool) {
    for _ in 0..600 {
        if done(h) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.run_steps(1);
    }
    panic!("it never came");
}

fn count(h: &Harness<'_, SlideApp>) -> usize {
    h.state().session.active().unwrap().doc.slides.len()
}

#[test]
fn slides_are_chosen_by_their_pictures_and_inserted_in_one_step() {
    let file = deckcraft_engine::cmd::file::save_bytes(&deck(5).doc().unwrap().doc, "pptx").unwrap();
    let mut h = window(file, "nguon.pptx");
    wait(&mut h, |h| h.state().reuse_preview.as_ref().is_some_and(|p| p.drawn == 5));
    // A slide is a tick box named by its number and title; the box for the look is here too.
    h.get_by_label("3  Trang 2").click();
    h.get_by_label("Giữ định dạng gốc").click();
    h.run_steps(3);
    assert!(h.query_by_label("Đã chọn 4/5").is_some());
    let masters = h.state().session.active().unwrap().doc.masters.len();
    h.query_all_by_label("Chèn").last().unwrap().click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    let doc = &h.state().session.active().unwrap().doc;
    assert_eq!(doc.slides.len(), 5);
    assert!(!doc.slides.iter().any(|s| s.title() == "Trang 2"));
    assert!(doc.masters.len() > masters, "the source's look came along");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(count(&h), 1, "one step takes all of them back");
    h.run_steps(2);
    assert!(h.state().reuse_preview.is_none(), "the file is let go");
}

#[test]
fn a_file_that_cant_be_used_says_why_and_inserts_nothing() {
    let mut s = deck(3);
    let whole = deckcraft_engine::cmd::file::save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
    s.execute("file.encrypt", &json!({"password": "bimat"})).unwrap();
    let path = std::env::temp_dir().join(format!("nexus-reuse-{}.pptx", std::process::id()));
    s.execute("file.saveAs", &json!({"path": path.to_str().unwrap()})).unwrap();
    let locked = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    for (file, says) in [(whole[..whole.len() / 2].to_vec(), "hỏng"), (locked, "mật khẩu"), (b"hello".to_vec(), "không")] {
        let mut h = window(file, "nguon.pptx");
        // A line of text carries its words as its value.
        let said = h
            .query_all_by_label_contains("nguon.pptx")
            .filter_map(|n| n.accesskit_node().label().or_else(|| n.accesskit_node().value()))
            .collect::<String>();
        assert!(said.contains(says), "{says}: {said:?}");
        assert!(h.query_by_label("Giữ định dạng gốc").is_none(), "nothing to choose from");
        h.query_all_by_label("Đóng").last().unwrap().click();
        h.run_steps(3);
        assert!(h.state().dialog.is_none());
        assert_eq!(count(&h), 1);
    }
}

/// Only the slides in view are drawn, off the window's thread, so a long file opens at once.
#[test]
fn a_long_file_is_drawn_a_few_slides_at_a_time() {
    let file = deckcraft_engine::cmd::file::save_bytes(&deck(300).doc().unwrap().doc, "pptx").unwrap();
    let mut h = window(file, "dai.pptx");
    wait(&mut h, |h| h.query_by_label("Đã chọn 300/300").is_some());
    wait(&mut h, |h| h.state().reuse_preview.as_ref().is_some_and(|p| p.drawn >= 8));
    h.run_steps(30);
    std::thread::sleep(std::time::Duration::from_millis(200));
    h.run_steps(30);
    let drawn = h.state().reuse_preview.as_ref().unwrap().drawn;
    assert!(drawn < 40, "{drawn} slides were drawn, and a dozen or so are in view");
    // Clearing the choice leaves nothing to insert.
    h.get_by_label("Bỏ chọn tất cả").click();
    h.run_steps(3);
    let insert = h.query_all_by_label("Chèn").last().unwrap();
    assert!(insert.accesskit_node().is_disabled());
}
