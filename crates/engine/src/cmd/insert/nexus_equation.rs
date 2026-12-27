//! NexusOffice: Insert ▸ Equation, as Office Math in the text.

use deckcraft_model::edit as ed;
use deckcraft_model::text::{Run, RunKind, RunProps};
use deckcraft_pptx::nexus_math;
use serde_json::{Value, json};

use super::{bad, str_param};
use crate::{Result, Session, TextSel};

/// The letters of an equation in a box of its own, in points.
const SIZE: f64 = 28.0;

/// An open serif face the app always has; PowerPoint uses the equation's own, Cambria Math.
const FONT: &str = "Liberation Serif";

/// What the slide will show for the equation `typed`, or `None` when it isn't one.
pub fn shown(typed: &str) -> Option<String> {
    nexus_math::typed(typed, true, SIZE).map(|e| e.shown)
}

pub(super) fn equation(s: &mut Session, p: &Value) -> Result<Value> {
    let text = str_param(p, "text").ok_or_else(|| bad("insert.equation", "missing `text`"))?;
    let in_text = s.doc()?.selection.text.is_some();
    // Among words it is as large as they are.
    let size = if in_text { crate::cmd::format::current_run(s).size.unwrap_or(SIZE) } else { SIZE };
    let eq = nexus_math::typed(text, !in_text, size).ok_or_else(|| bad("insert.equation", "this isn't an equation"))?;
    if !in_text {
        let size = s.doc()?.doc.slide_size;
        s.execute("insert.textBox", &json!({"rect": [size.width / 2.0 - 150.0, size.height / 2.0 - 25.0, 300, 50], "text": ""}))?;
    }
    let shown = eq.shown.clone();
    crate::cmd::text::edit_text(s, move |body, t: &mut TextSel| {
        let (a, b) = t.ordered();
        let at = ed::delete(body, a, b);
        let props = RunProps { italic: Some(true), font: Some(FONT.into()), ..ed::props_at(body, at) };
        let end = ed::insert(body, at, &eq.shown, Some(props));
        // The text just put in becomes the equation, a run of its own, also where it joined words
        // that look the same (an older deck's italic serif "equation").
        let Some(para) = body.paragraphs.get_mut(at.0) else { return };
        let n = eq.shown.chars().count();
        let mut from = 0;
        for i in 0..para.runs.len() {
            let Some(r) = para.runs.get(i) else { break };
            let len = r.char_len();
            if r.kind == RunKind::Text && from <= at.1 && at.1 + n <= from + len {
                let k = at.1 - from;
                let before: String = r.text.chars().take(k).collect();
                let after: String = r.text.chars().skip(k + n).collect();
                let props = r.props.clone();
                let math = Run { text: eq.shown.clone(), props: props.clone(), kind: RunKind::Math { omml: eq.omml.clone() } };
                para.runs.splice(i..=i, [Run::with(before, props.clone()), math, Run::with(after, props)]);
                // Takes out the empty pieces; an equation never joins the words beside it.
                para.normalize();
                break;
            }
            from += len;
        }
        (t.anchor, t.caret) = (end, end);
    })?;
    if !in_text {
        s.execute("text.exit", &json!({}))?;
        s.execute("format.size", &json!({"size": SIZE}))?;
    }
    Ok(json!({"shown": shown}))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn runs(s: &Session) -> Vec<(String, bool)> {
        let doc = &s.doc().unwrap().doc;
        let shape = doc.slides[0].shapes.last().unwrap();
        let body = shape.text.as_ref().unwrap();
        body.paragraphs[0].runs.iter().map(|r| (r.text.clone(), matches!(r.kind, RunKind::Math { .. }))).collect()
    }

    fn deck() -> Session {
        let mut s = Session::with_new();
        s.execute("slide.layout", &json!({"layout": "blank"})).unwrap();
        s
    }

    #[test]
    fn an_equation_gets_a_box_and_survives_a_pptx() {
        let mut s = deck();
        let v = s.execute("insert.equation", &json!({"text": "a^2/b"})).unwrap();
        assert_eq!(v["shown"], "(a²)/b");
        assert_eq!(runs(&s), [("(a²)/b".to_string(), true)]);
        assert!(s.doc().unwrap().selection.text.is_none());
        let path = std::env::temp_dir().join(format!("nexus-eq-{}.pptx", std::process::id()));
        s.execute("file.saveAs", &json!({"path": path.to_str().unwrap()})).unwrap();
        let mut again = Session::new();
        again.execute("file.open", &json!({"path": path.to_str().unwrap()})).unwrap();
        assert_eq!(runs(&again), [("(a²)/b".to_string(), true)]);
        let _ = std::fs::remove_file(path);
        assert!(s.execute("insert.equation", &json!({"text": " "})).is_err());
    }

    #[test]
    fn in_text_it_goes_in_at_the_caret_as_one_piece() {
        let mut s = deck();
        s.execute("insert.textBox", &json!({"text": ""})).unwrap();
        s.execute("text.insert", &json!({"text": "Diện tích "})).unwrap();
        s.execute("insert.equation", &json!({"text": "pi r^2"})).unwrap();
        s.execute("text.insert", &json!({"text": " m"})).unwrap();
        let r = runs(&s);
        let look = |i: usize| s.doc().unwrap().doc.slides[0].shapes.last().unwrap().text.as_ref().unwrap().paragraphs[0].runs[i].props.clone();
        assert_eq!(look(2), look(0), "words after it look like the words before");
        assert_eq!(r.iter().map(|(t, m)| (t.starts_with('π'), *m)).collect::<Vec<_>>(), [(false, false), (true, true), (false, false)], "{r:?}");
        // Backspace after it takes the whole equation, never a part that no longer matches it.
        s.execute("edit.undo", &json!({})).unwrap();
        s.execute("text.delete", &json!({"dir": "backward"})).unwrap();
        assert!(runs(&s).iter().all(|(_, math)| !math), "{:?}", runs(&s));
    }

    #[test]
    fn after_words_that_look_like_an_equation_it_is_still_one() {
        let mut s = deck();
        s.execute("insert.textBox", &json!({"text": ""})).unwrap();
        // Words in the face and slant an equation's letters get (how older decks wrote them).
        s.execute("format.font", &json!({"family": FONT})).unwrap();
        s.execute("format.italic", &json!({"on": true})).unwrap();
        s.execute("text.insert", &json!({"text": "x = "})).unwrap();
        s.execute("insert.equation", &json!({"text": "a^2"})).unwrap();
        assert!(runs(&s).iter().any(|(t, math)| *math && t.contains('²')), "{:?}", runs(&s));
    }
}
