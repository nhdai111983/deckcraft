use serde_json::json;

use super::ID;
use crate::Session;

/// The current slide's text shapes: (text, first run's font).
fn texts(s: &Session) -> Vec<(String, Option<String>)> {
    let st = s.active().expect("doc");
    let slide = &st.doc.slides[st.selection.slide];
    slide
        .shapes
        .iter()
        .filter_map(|sh| sh.text.as_ref())
        .map(|t| {
            let text = t.paragraphs.iter().map(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n");
            (text, t.paragraphs.first().and_then(|p| p.runs.first()).and_then(|r| r.props.font.clone()))
        })
        .collect()
}

fn text_box(s: &mut Session, y: f64, text: &str, font: &str) {
    s.execute("insert.textBox", &json!({"rect": [10, y, 400, 40], "text": text})).unwrap();
    s.execute("text.exit", &json!({})).unwrap();
    s.execute("format.font", &json!({"family": font})).unwrap();
}

fn find<'a>(all: &'a [(String, Option<String>)], text: &str) -> Option<&'a (String, Option<String>)> {
    all.iter().find(|(t, _)| t == text)
}

#[test]
fn legacy_fonts_become_unicode_text_in_unicode_fonts() {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    text_box(&mut s, 10.0, "b\u{00B6}ng l\u{00AD}\u{00AC}ng", ".VnTimeH");
    text_box(&mut s, 60.0, "H\u{00E4} v\u{00B5} t\u{00AA}n", ".VnTime");
    text_box(&mut s, 110.0, "COÄNG HOØA", "VNI-Times");
    text_box(&mut s, 160.0, "Đã là Unicode", "Arial");
    let before = texts(&s);

    let r = s.execute(ID, &json!({})).unwrap();
    assert!(r["runs"].as_u64().unwrap_or(0) >= 3, "{r}");
    let after = texts(&s);
    for (text, font) in
        [("BẢNG LƯƠNG", "Times New Roman"), ("Họ và tên", "Times New Roman"), ("CỘNG HÒA", "Times New Roman"), ("Đã là Unicode", "Arial")]
    {
        let got = find(&after, text).unwrap_or_else(|| panic!("{text} missing in {after:?}"));
        assert_eq!(got.1.as_deref(), Some(font), "{got:?}");
    }

    // One undo step brings the old text back.
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(texts(&s), before);
    // Converted text is left alone the second time.
    s.execute("edit.redo", &json!({})).unwrap();
    let again = s.execute(ID, &json!({})).unwrap();
    assert_eq!(again["runs"], 0, "{again}");
    assert_eq!(texts(&s), after);
}

#[test]
fn a_given_encoding_converts_the_selected_shapes() {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    text_box(&mut s, 10.0, "M\u{00E9}t s\u{00E8} ch\u{00F7} TCVN3", "Arial");
    text_box(&mut s, 60.0, "M\u{00E9}t", "Arial");
    // Only the box just inserted is selected.
    let r = s.execute(ID, &json!({"from": "tcvn3"})).unwrap();
    assert_eq!(r["runs"], 1, "{r}");
    let all = texts(&s);
    assert_eq!(find(&all, "Một").and_then(|t| t.1.as_deref()), Some("Arial"), "{all:?}");
    assert!(find(&all, "M\u{00E9}t s\u{00E8} ch\u{00F7} TCVN3").is_some(), "the other box is untouched: {all:?}");

    assert!(s.execute(ID, &json!({"from": "big5"})).is_err());
    s.execute("edit.deselect", &json!({})).unwrap();
    assert!(s.execute(ID, &json!({"from": "vni"})).is_err(), "nothing selected");
}

#[test]
fn opening_spots_legacy_text() {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    text_box(&mut s, 10.0, "Ha Noi", ".VnTime");
    assert!(!super::has_legacy_text(&s.active().unwrap().doc), "plain ASCII reads the same");
    text_box(&mut s, 60.0, "H\u{00E4} v\u{00B5} t\u{00AA}n", ".VnTime");
    assert!(super::has_legacy_text(&s.active().unwrap().doc));
}

/// Text typed in Unicode into a box that still has an old font (Unikey over `.VnTime`) is left as
/// it is and counted as skipped, rather than read as TCVN3 or VNI and garbled.
#[test]
fn unicode_text_in_an_old_font_is_kept() {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    text_box(&mut s, 10.0, "Tiếng Việt có dấu", ".VnTime");
    text_box(&mut s, 60.0, "Cộng hòa", "VNI-Times");
    assert!(!super::has_legacy_text(&s.active().unwrap().doc), "Unicode text reads right already");
    let before = texts(&s);
    let r = s.execute(ID, &json!({})).unwrap();
    assert_eq!(r["runs"], 0, "{r}");
    assert_eq!(r["skipped"], 2, "{r}");
    assert_eq!(texts(&s), before);
    // The box just inserted is selected: a given encoding doesn't garble it either.
    s.execute(ID, &json!({"from": "vni"})).unwrap();
    assert_eq!(texts(&s), before);
}

/// Short words typed in Unicode over an old font are kept, a word that could be either follows
/// them, and old text in the same deck is still converted.
#[test]
fn short_unicode_boxes_are_kept() {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    let words = ["Có", "Không", "Tên", "Giá", "mét"];
    for (y, word) in (0..).zip(words) {
        text_box(&mut s, 10.0 + 40.0 * f64::from(y), word, ".VnTime");
    }
    text_box(&mut s, 300.0, "S\u{00E8} l\u{00AD}\u{00EE}ng", ".VnTime");
    s.execute(ID, &json!({})).unwrap();
    let all = texts(&s);
    for word in words {
        assert!(find(&all, word).is_some(), "{word} is kept: {all:?}");
    }
    assert!(find(&all, "Số lượng").is_some(), "{all:?}");
}
