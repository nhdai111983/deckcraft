//! NexusOffice: a syllable that a Vietnamese keyboard mends while it is typed never comes back half made,
//! and what Backspace took comes back.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use deckcraft_engine::Session;
use deckcraft_engine::tools::Mods;
use serde_json::{Value, json};

/// `<` is Backspace, anything else is typed as it stands.
const TELEX: [&str; 23] = ["V", "i", "e", "<", "ê", "t", "<", "<", "ệt", " ", "N", "a", "m", " ", "d", "<", "đ", "e", "p", "<", "<", "ẹp", " "];
const VNI: [&str; 19] = ["V", "i", "e", "<", "ê", "<", "ệ", "t", " ", "d", "<", "đ", "e", "p", "<", "<", "ẹ", "p", " "];

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.execute(id, &params).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn text_box() -> Session {
    let mut s = Session::with_new();
    run(&mut s, "insert.textBox", json!({"rect": [50, 50, 500, 80]}));
    s
}

/// As the window sends them: typed text, and the Backspace key.
fn send(s: &mut Session, acts: &[&str]) {
    for act in acts {
        match *act {
            "<" => s.key("Backspace", Mods::default()).unwrap(),
            text => s.type_text(text).unwrap(),
        };
    }
}

fn here(s: &Session) -> String {
    let st = s.doc().unwrap();
    let Some(t) = &st.selection.text else { return String::new() };
    deckcraft_engine::cmd::text::body_of(st, t).map(|b| b.paragraphs.iter().map(|p| p.text()).collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

fn depth(s: &Session) -> usize {
    s.doc().unwrap().history.undo.len()
}

/// The text after each Undo until `to` steps are left.
fn undone(s: &mut Session, to: usize) -> Vec<String> {
    let mut out = Vec::new();
    while depth(s) > to {
        run(s, "edit.undo", json!({}));
        out.push(here(s));
    }
    out
}

#[test]
fn undo_never_shows_a_half_made_syllable() {
    let telex = ["Việt Nam đẹp", "Việt Nam đ", "Việt Nam ", "Việt Nam", "Việt Na", "Việt N", "Việt ", "Việt", "Vi", "V", ""];
    let vni = ["Việt đẹp", "Việt đẹ", "Việt đ", "Việt ", "Việt", "Việ", "Vi", "V", ""];
    for (acts, last, steps) in [(TELEX.as_slice(), "Việt Nam đẹp ", telex.as_slice()), (VNI.as_slice(), "Việt đẹp ", vni.as_slice())] {
        let mut s = text_box();
        let start = depth(&s);
        send(&mut s, acts);
        assert_eq!(here(&s), last);
        assert_eq!(undone(&mut s, start), steps);
        for step in steps.iter().rev().skip(1).chain([&last]) {
            run(&mut s, "edit.redo", json!({}));
            assert_eq!(here(&s), *step);
        }
    }
}

#[test]
fn cells_and_notes_join_too() {
    let mut cell = Session::with_new();
    let id = run(&mut cell, "insert.table", json!({"rows": 2, "cols": 2}))["id"].clone();
    run(&mut cell, "text.edit", json!({"id": id, "cell": [1, 1]}));
    let mut notes = Session::with_new();
    run(&mut notes, "text.edit", json!({"notes": true}));
    for mut s in [cell, notes] {
        let (start, before) = (depth(&s), here(&s));
        send(&mut s, &["V", "i", "e", "<", "ê", "t", "<", "<", "ệt"]);
        assert_eq!(here(&s), format!("{before}Việt"));
        assert_eq!(undone(&mut s, start), [format!("{before}Vi"), format!("{before}V"), before]);
    }
}

/// Until typing goes on, a Backspace is undone by itself, however many there were.
#[test]
fn undo_right_after_backspaces_brings_back_what_they_took() {
    let passage = "Một đoạn văn dài vừa gõ xong";
    let letters: Vec<String> = passage.chars().map(String::from).collect();
    for presses in [3, 20] {
        let mut s = text_box();
        send(&mut s, &letters.iter().map(String::as_str).collect::<Vec<_>>());
        let typed = depth(&s);
        send(&mut s, &vec!["<"; presses]);
        assert_eq!(here(&s).chars().count(), passage.chars().count() - presses);
        assert_eq!(undone(&mut s, typed).last().map(String::as_str), Some(passage));
    }
}

/// More than a syllable taken back is a deletion, and typing on doesn't hide it.
#[test]
fn typing_on_after_many_backspaces_folds_nothing() {
    for (presses, folds) in [(8, true), (9, false)] {
        let mut s = text_box();
        let start = depth(&s);
        send(&mut s, &["abcdefghijkl"]);
        send(&mut s, &vec!["<"; presses]);
        send(&mut s, &["x"]);
        assert_eq!(depth(&s) == start + 1, folds, "{presses}");
        assert_eq!(undone(&mut s, start).contains(&"abcdefghijkl".to_owned()), !folds);
    }
}

#[test]
fn backspaces_past_the_typing_fold_nothing() {
    let mut s = text_box();
    run(&mut s, "text.insert", json!({"text": "cũ"}));
    // Another command between: the text is there from before.
    run(&mut s, "format.bold", json!({}));
    let start = depth(&s);
    send(&mut s, &["a", "<", "<", "b"]);
    assert_eq!(here(&s), "cb");
    assert_eq!(undone(&mut s, start), ["c", "cũ", "cũa", "cũ"]);
}

#[test]
fn a_backspace_elsewhere_is_a_step() {
    let mut s = text_box();
    send(&mut s, &["a", "b", "c"]);
    run(&mut s, "text.move", json!({"to": "left"}));
    let start = depth(&s);
    send(&mut s, &["<", "x"]);
    assert_eq!((here(&s).as_str(), depth(&s)), ("axc", start + 2));
    assert_eq!(undone(&mut s, start), ["ac", "abc"]);
}

/// Backspace and typing right after an Undo keep the step Undo went back to.
#[test]
fn typing_on_after_an_undo_keeps_what_undo_went_back_to() {
    let mut s = text_box();
    let start = depth(&s);
    send(&mut s, &["a", "b", "c"]);
    run(&mut s, "edit.undo", json!({}));
    send(&mut s, &["<", "x"]);
    assert_eq!(here(&s), "ax");
    assert!(undone(&mut s, start).contains(&"ab".to_owned()));
}

/// Text typed over a selection: taking the typing back leaves the step that removed the selection.
#[test]
fn typing_over_a_selection_keeps_its_step() {
    let mut s = text_box();
    send(&mut s, &["cũ"]);
    let start = depth(&s);
    run(&mut s, "text.selectAll", json!({}));
    send(&mut s, &["e", "<", "ê"]);
    assert_eq!(here(&s), "ê");
    assert_eq!(undone(&mut s, start).last().map(String::as_str), Some("cũ"));
}

#[test]
fn letters_with_separate_marks_join_too() {
    let mut s = text_box();
    let start = depth(&s);
    send(&mut s, &["N", "e\u{302}", "<", "e\u{302}\u{303}"]);
    // Backspace takes a mark at a time here: the letter it left was typed on.
    assert_eq!(here(&s), "Nee\u{302}\u{303}");
    assert_eq!(undone(&mut s, start), ["N", ""]);
}

/// A word replaced as it was finished comes back as typed, in one Undo, as before.
#[test]
fn an_autocorrection_is_undone_as_before() {
    let mut s = text_box();
    send(&mut s, &["X", " ", "t", "a", "<", "e", "h"]);
    let start = depth(&s);
    send(&mut s, &[" "]);
    assert_eq!(here(&s), "X the ");
    assert_eq!(undone(&mut s, start), ["X teh"]);
}
