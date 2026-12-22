//! NexusOffice: Review › Language › Convert Encoding. Slide text typed in the old TCVN3 (`.Vn…`)
//! and VNI (`VNI-…`) fonts becomes Unicode text in a Unicode font, so it reads right on any
//! computer (see [`crate::nexus_vn_legacy`]).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use deckcraft_model::resolve::{self, Ctx};
use deckcraft_model::text::RunKind;
use deckcraft_model::{Paragraph, Presentation, Shape, ShapeKind, Slide, TextBody};
use serde_json::{Value, json};

use super::{CommandSpec, bad, cmd, has_doc, str_param};
use crate::nexus_vn_legacy::{Legacy, legacy_of_font, to_unicode, unicode_font_for};
use crate::nexus_vn_reading::{Reading, Votes, reading};
use crate::{Result, Selection, Session, Target};

pub const ID: &str = "tools.vietnameseEncoding";

/// How deep groups are followed.
const MAX_DEPTH: usize = 64;

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(
        "tools.vietnameseEncoding",
        "Convert Vietnamese Encoding",
        ["Review", "Language"],
        None,
        "{from?: auto|tcvn3|vni, font?} → {runs, slides, skipped, fonts: {old: new}}. auto (default): text in TCVN3 (.Vn…) and VNI (VNI-…) fonts on every slide and in the notes becomes Unicode in the matching Unicode font. tcvn3|vni: the text of the selected shapes, whatever its font (font: the font to give it; default keeps a Unicode font). Text that already holds Unicode Vietnamese is left as it is and counted in `skipped`",
        has_doc,
        convert
    )]
}

/// Where a run lives on a slide: shape (None = notes), table cell, paragraph, run.
type Key = (Option<u64>, Option<(usize, usize)>, usize, usize);

/// What one run needs.
#[derive(Clone, Debug)]
struct Plan {
    legacy: Legacy,
    capitals: bool,
    /// The font to give the run, or `None` to keep its own.
    font: Option<String>,
    /// The legacy font it was in, if it was in one.
    from_font: Option<String>,
    /// How the run's text reads.
    read: Reading,
    /// The run already holds Unicode Vietnamese: leave it, count it as skipped.
    skip: bool,
}

/// What the command was asked for.
struct Job {
    forced: Option<Legacy>,
    chosen_font: Option<String>,
}

/// What a run in `font` needs.
fn plan_for(font: &str, job: &Job) -> Option<Plan> {
    let named = legacy_of_font(font);
    let (legacy, capitals) = match (job.forced, named) {
        (Some(f), Some((l, caps))) if f == l => (l, caps),
        (Some(f), _) => (f, false),
        (None, Some(found)) => found,
        (None, None) => return None,
    };
    let to = job.chosen_font.clone().or_else(|| named.map(|_| unicode_font_for(font).to_string()));
    Some(Plan { legacy, capitals, font: to, from_font: named.map(|_| font.to_string()), read: Reading::Plain, skip: false })
}

/// The runs to convert on one slide, by where they are.
fn slide_plans(p: &Presentation, slide: &Slide, job: &Job, picked: Option<&[u64]>) -> HashMap<Key, Plan> {
    let mut out = HashMap::new();
    let Some(ctx) = Ctx::for_slide(p, slide) else { return out };
    shapes_plans(&ctx, &slide.shapes, job, picked, false, 0, &mut out);
    if picked.is_none() {
        // Notes have no placeholder chain worth following here: their runs name the font or not.
        body_plans(&slide.notes, (None, None), &mut out, |para, run| {
            run.props.font.as_deref().or(para.def_props.font.as_deref()).and_then(|f| plan_for(f, job))
        });
    }
    out
}

fn shapes_plans(ctx: &Ctx, shapes: &[Shape], job: &Job, picked: Option<&[u64]>, inside: bool, depth: usize, out: &mut HashMap<Key, Plan>) {
    if depth > MAX_DEPTH {
        return;
    }
    for s in shapes {
        let id = u64::from(s.id.0);
        let wanted = inside || picked.is_none_or(|ids| ids.contains(&id));
        let plan = |body: &TextBody, cell, out: &mut HashMap<Key, Plan>| {
            body_plans(body, (Some(id), cell), out, |para, run| plan_for(&resolve::font_family(ctx, &resolve::run(ctx, s, para, &run.props)), job));
        };
        if wanted && let Some(body) = &s.text {
            plan(body, None, out);
        }
        match &s.kind {
            ShapeKind::Table(t) if wanted => {
                for (r, row) in t.rows.iter().enumerate() {
                    for (c, cell) in row.cells.iter().enumerate() {
                        plan(&cell.text, Some((r, c)), out);
                    }
                }
            }
            ShapeKind::Group { children, .. } => shapes_plans(ctx, children, job, picked, wanted && picked.is_some(), depth + 1, out),
            _ => {}
        }
    }
}

fn body_plans(
    body: &TextBody,
    at: (Option<u64>, Option<(usize, usize)>),
    out: &mut HashMap<Key, Plan>,
    plan: impl Fn(&Paragraph, &deckcraft_model::Run) -> Option<Plan>,
) {
    for (pi, para) in body.paragraphs.iter().enumerate() {
        for (ri, run) in para.runs.iter().enumerate() {
            if run.kind != RunKind::Text || run.text.is_empty() {
                continue;
            }
            if let Some(mut p) = plan(para, run) {
                // Unicode typed over an old font (Unikey into `.VnTime`) already reads right:
                // converting it again would garble it.
                p.read = reading(&run.text, p.legacy);
                p.skip = p.read == Reading::Unicode;
                out.insert((at.0, at.1, pi, ri), p);
            }
        }
    }
}

/// Every text body on a slide with where it is: shapes depth-first (groups, table cells), then the
/// notes.
fn bodies_mut(slide: &mut Slide, f: &mut dyn FnMut((Option<u64>, Option<(usize, usize)>), &mut TextBody)) {
    fn rec(shapes: &mut [Shape], depth: usize, f: &mut dyn FnMut((Option<u64>, Option<(usize, usize)>), &mut TextBody)) {
        if depth > MAX_DEPTH {
            return;
        }
        for sh in shapes {
            let id = Some(u64::from(sh.id.0));
            if let Some(t) = &mut sh.text {
                f((id, None), t);
            }
            match &mut sh.kind {
                ShapeKind::Table(t) => {
                    for (r, row) in t.rows.iter_mut().enumerate() {
                        for (c, cell) in row.cells.iter_mut().enumerate() {
                            f((id, Some((r, c))), &mut cell.text);
                        }
                    }
                }
                ShapeKind::Group { children, .. } => rec(children, depth + 1, f),
                _ => {}
            }
        }
    }
    rec(&mut slide.shapes, 0, f);
    f((None, None), &mut slide.notes);
}

/// Counts for the result.
#[derive(Default)]
struct Tally {
    runs: usize,
    slides: usize,
    fonts: BTreeMap<String, String>,
}

/// Rewrite the planned runs of `slide`.
fn apply(slide: &mut Slide, plans: &HashMap<Key, Plan>, tally: &mut Tally) {
    bodies_mut(slide, &mut |at, body| {
        for (pi, para) in body.paragraphs.iter_mut().enumerate() {
            for (ri, run) in para.runs.iter_mut().enumerate() {
                let Some(plan) = plans.get(&(at.0, at.1, pi, ri)).filter(|p| !p.skip) else { continue };
                run.text = to_unicode(&run.text, plan.legacy, plan.capitals);
                if let Some(font) = &plan.font {
                    run.props.font = Some(font.clone());
                    if let Some(old) = &plan.from_font {
                        tally.fonts.insert(old.clone(), font.clone());
                    }
                }
                tally.runs = tally.runs.saturating_add(1);
            }
        }
    });
}

fn convert(s: &mut Session, p: &Value) -> Result<Value> {
    let forced = match str_param(p, "from").unwrap_or("auto") {
        "auto" => None,
        "tcvn3" => Some(Legacy::Tcvn3),
        "vni" => Some(Legacy::Vni),
        other => return Err(bad(ID, format!("unknown encoding `{other}` (auto, tcvn3 or vni)"))),
    };
    let chosen_font = str_param(p, "font").map(str::trim).filter(|f| !f.is_empty()).map(str::to_string);
    if chosen_font.as_ref().is_some_and(|f| f.len() > 256 || f.chars().any(char::is_control)) {
        return Err(bad(ID, "`font` is not a font name"));
    }
    let job = Job { forced, chosen_font };
    let st = s.doc()?;
    let picked: Option<(usize, Vec<u64>)> = match job.forced {
        None => None,
        Some(_) => {
            if st.selection.target != Target::Slides || st.selection.shapes.is_empty() {
                return Err(bad(ID, "select the shapes whose text to convert"));
            }
            Some((st.selection.slide, st.selection.shapes.iter().map(|id| u64::from(id.0)).collect()))
        }
    };
    // Plan on the document as it is, so a run that finds nothing leaves no undo step.
    let mut all: Vec<(usize, HashMap<Key, Plan>)> = st
        .doc
        .slides
        .iter()
        .enumerate()
        .filter(|(i, _)| picked.as_ref().is_none_or(|(at, _)| at == i))
        .map(|(i, slide)| (i, slide_plans(&st.doc, slide, &job, picked.as_ref().map(|(_, ids)| ids.as_slice()))))
        .collect();
    // Text that could be either follows the rest of the deck in the same encoding's fonts; a given
    // encoding is believed.
    if job.forced.is_none() {
        let mut votes = Votes::default();
        all.iter().flat_map(|(_, plan)| plan.values()).for_each(|p| votes.add(p.legacy, p.read));
        all.iter_mut().flat_map(|(_, plan)| plan.values_mut()).for_each(|p| p.skip = votes.keep(p.legacy, p.read));
    }
    let skipped = all.iter().map(|(_, plan)| plan.values().filter(|p| p.skip).count()).sum::<usize>();
    let plans: Vec<(usize, HashMap<Key, Plan>)> = all.into_iter().filter(|(_, plan)| plan.values().any(|p| !p.skip)).collect();
    if plans.is_empty() {
        return Ok(json!({"runs": 0, "slides": 0, "skipped": skipped, "fonts": {}}));
    }
    let tally = s.edit(|doc, sel| {
        let mut tally = Tally::default();
        for (i, plan) in &plans {
            let Some(slp) = doc.slides.get_mut(*i) else { continue };
            let mut slide = (**slp).clone();
            apply(&mut slide, plan, &mut tally);
            *slp = Arc::new(slide);
            tally.slides = tally.slides.saturating_add(1);
        }
        // The masters, layouts and theme that name an old font name the Unicode one, so new text
        // typed there doesn't fall back to the old encoding.
        if job.forced.is_none() {
            for (old, new) in &tally.fonts {
                crate::fonts::replace_font(doc, old, new);
            }
        }
        leave_text(sel);
        Ok(tally)
    })?;
    let st = s.doc_mut()?;
    st.missing_fonts = crate::fonts::missing_fonts(&st.doc);
    Ok(json!({"runs": tally.runs, "slides": tally.slides, "skipped": skipped, "fonts": tally.fonts}))
}

/// The text changed length under any caret: keep the shape selected, out of text editing.
fn leave_text(sel: &mut Selection) {
    sel.text = None;
}

/// Whether any slide has text in a TCVN3 or VNI font that isn't plain ASCII (what reads wrong
/// without the old font).
pub fn has_legacy_text(p: &Presentation) -> bool {
    let job = Job { forced: None, chosen_font: None };
    p.slides.iter().any(|slide| {
        let plans = slide_plans(p, slide, &job, None);
        if plans.is_empty() {
            return false;
        }
        let mut slide = slide.as_ref().clone();
        let mut found = false;
        bodies_mut(&mut slide, &mut |at, body| {
            for (pi, para) in body.paragraphs.iter().enumerate() {
                for (ri, run) in para.runs.iter().enumerate() {
                    found |= plans.get(&(at.0, at.1, pi, ri)).is_some_and(|p| p.read == Reading::Legacy) && !run.text.is_ascii();
                }
            }
        });
        found
    })
}

#[cfg(test)]
mod tests;
