//! NexusOffice: a syllable mended while it is typed is one undo step.
//!
//! A Vietnamese keyboard corrects the syllable with Backspace and new letters: "Việt" arrives as
//! `V i e`, Backspace, `ê t`, two Backspaces, `ệt`. Undo would go back through the half-made syllables,
//! so when typing goes on after a few Backspaces over just-typed letters, those, the Backspaces and the
//! new text become one step. Until then a Backspace is a step of its own: Undo right after it brings back
//! what it took.

use std::sync::Arc;

use deckcraft_model::Presentation;
use deckcraft_model::text::TextBody;

use crate::cmd::text::body_of_view;
use crate::{History, HistoryEntry, Selection, TextSel};

/// The labels of `text.insert` and `text.delete`.
const TYPED: &str = "Type Text";
const DELETED: &str = "Delete Text";
/// The most Backspaces that mend a syllable: the longest Vietnamese one has seven letters.
const MOST: usize = 8;

/// `text` was typed into `old`, with the selection `sel`. When that mends what was just typed, takes the
/// steps it replaces off `history` and gives the first of them, the step of it all.
pub(crate) fn fold_mended(history: &mut History, id: &str, old: &Presentation, sel: &Selection) -> Option<HistoryEntry> {
    if id != "text.insert" {
        return None;
    }
    let first = first_mended(&history.undo, old, sel)?;
    // The steps an Undo or Redo went back to are not typing that goes on.
    let fence = history.undone_to;
    if history.undo.get(first..)?.iter().any(|step| fence != 0 && Arc::as_ptr(&step.doc) as usize == fence) {
        return None;
    }
    let step = history.undo.get(first).cloned();
    history.undo.truncate(first);
    step
}

/// The caret of a selection that is one.
fn caret(sel: &Selection) -> Option<(&TextSel, (usize, usize))> {
    sel.text.as_ref().filter(|t| !t.is_range()).map(|t| (t, t.caret))
}

/// Whether two selections are in the same text.
fn same_text(a: &Selection, b: &Selection) -> bool {
    let place = |s: &Selection| (s.slide, s.target, s.text.as_ref().map(|t| (t.shape, t.cell, t.notes)));
    place(a) == place(b)
}

/// The first of the typing steps that the Backspaces at the end of `steps` reached into.
fn first_mended(steps: &[HistoryEntry], old: &Presentation, sel: &Selection) -> Option<usize> {
    let (_, (para, left)) = caret(sel)?;
    let presses = steps.iter().rev().take_while(|step| step.label == DELETED).count();
    if !(1..=MOST).contains(&presses) {
        return None;
    }
    // Each took the one character before the caret.
    let mut at = steps.len();
    let mut end = left;
    for _ in 0..presses {
        at = at.checked_sub(1)?;
        let step = steps.get(at)?;
        end += 1;
        if caret(&step.selection)?.1 != (para, end) || !same_text(&step.selection, sel) {
            return None;
        }
    }
    // Back through the typing, until a step that began at or before where they stopped.
    loop {
        let after = steps.get(at).map_or((old, sel), |step| (&*step.doc, &step.selection));
        at = at.checked_sub(1)?;
        let step = steps.get(at).filter(|step| step.label == TYPED && same_text(&step.selection, sel))?;
        let start = typed_from(step, after.0, after.1)?;
        if start <= left {
            return Some(at);
        }
        // What is before it was typed right before it too.
        caret(&step.selection)?;
    }
}

/// Where the text a step typed begins, when typing it is all the step did to the paragraph: up to there and
/// from the caret after it on, `after` reads as before the step.
fn typed_from(step: &HistoryEntry, after: &Presentation, sel: &Selection) -> Option<usize> {
    let typed = step.selection.text.as_ref()?;
    let (now, (para, end)) = caret(sel)?;
    let (from, to) = typed.ordered();
    if from.0 != para || end <= from.1 {
        return None;
    }
    let empty = TextBody::default();
    let before = body_of_view(&step.doc, &step.selection, typed).unwrap_or(&empty);
    let line = |body: &TextBody, para: usize| -> Vec<char> { body.paragraphs.get(para).map(|p| p.text().chars().collect()).unwrap_or_default() };
    let (head, tail, whole) = (line(before, from.0), line(before, to.0), line(body_of_view(after, sel, now)?, para));
    (whole.get(..from.1) == head.get(..from.1) && whole.get(end..) == tail.get(to.1..)).then_some(from.1)
}
