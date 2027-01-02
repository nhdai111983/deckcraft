//! NexusOffice: a Backspace over what was just typed belongs to the typing.
//!
//! A Vietnamese keyboard mends the syllable as it is typed: "Việt" arrives as `V i e`, Backspace,
//! `ê t`, two Backspaces, `ệt`. Were each Backspace an undo step, Undo would go back through the
//! half-made syllables.

use deckcraft_model::Presentation;
use deckcraft_model::text::TextBody;
use serde_json::Value;

use crate::cmd::text::body_of_view;
use crate::{DocState, HistoryEntry, Selection, TextSel};

/// The label of a step that typed text.
const TYPED: &str = "Type Text";

/// Whether the command `id`, which has just changed `old` (with the selection `sel`) into the
/// presentation of `st`, was a Backspace that took back only text of the newest typing step. That
/// step then covers it; one with nothing left of it is dropped.
pub(crate) fn join_backspace(st: &mut DocState, id: &str, params: &Value, old: &Presentation, sel: &Selection) -> bool {
    let backward = params.get("dir").and_then(Value::as_str).unwrap_or("backward") == "backward";
    // After an Undo the steps left are what the user went back to, not typing going on.
    if id != "text.delete" || !backward || !st.history.redo.is_empty() {
        return false;
    }
    let Some(step) = st.history.undo.last().filter(|step| step.label == TYPED) else { return false };
    match taken_back(st, step, old, sel) {
        None => false,
        Some(Left::Some) => true,
        Some(Left::Nothing) => {
            st.history.undo.pop();
            true
        }
    }
}

/// What a Backspace left of a typing step.
enum Left {
    Some,
    Nothing,
}

fn taken_back(st: &DocState, step: &HistoryEntry, old: &Presentation, sel: &Selection) -> Option<Left> {
    let (first, typed, now) = (step.selection.text.as_ref()?, sel.text.as_ref()?, st.selection.text.as_ref()?);
    let owner = |t: &TextSel| (t.shape, t.cell, t.notes);
    let place = |s: &Selection| (s.slide, s.target);
    if [owner(typed), owner(now)] != [owner(first); 2] || [place(sel), place(&st.selection)] != [place(&step.selection); 2] {
        return None;
    }
    if typed.is_range() || now.is_range() {
        return None;
    }
    let (from, to) = first.ordered();
    let ((para, caret), (now_para, now_caret)) = (typed.caret, now.caret);
    if (para, now_para) != (from.0, from.0) || now_caret < from.1 || now_caret >= caret {
        return None;
    }
    // The step put its text where its own caret was and changed nothing else: up to there and from
    // the caret on, the paragraph reads as before it.
    let empty = TextBody::default();
    let before = body_of_view(&step.doc, &step.selection, first).unwrap_or(&empty);
    let after = body_of_view(old, sel, typed)?;
    let line = |body: &TextBody, para: usize| -> Vec<char> { body.paragraphs.get(para).map(|p| p.text().chars().collect()).unwrap_or_default() };
    let (head, tail, whole) = (line(before, from.0), line(before, to.0), line(after, para));
    if whole.get(..from.1) != head.get(..from.1) || whole.get(caret..) != tail.get(to.1..) {
        return None;
    }
    let same = body_of_view(&st.doc, &st.selection, now).is_some_and(|body| body.paragraphs == before.paragraphs);
    Some(if same { Left::Nothing } else { Left::Some })
}
