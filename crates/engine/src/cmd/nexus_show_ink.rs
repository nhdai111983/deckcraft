//! NexusOffice: the marks made while presenting become ink on their slides. One command takes
//! every slide's marks, so keeping them is one undo step however many slides were written on.

use std::sync::Arc;

use deckcraft_color::Rgba;
use deckcraft_geom::Xfrm;
use deckcraft_model::{InkStroke, Shape, ShapeId, ShapeKind, SlideId};
use serde_json::{Value, json};

use super::{CommandSpec, NO_ID_SPACE, bad, cmd, has_slide};
use crate::{Result, Session};

pub const ID: &str = "show.keepInk";

/// The widest stroke taken, in points.
const MAX_WIDTH: f64 = 200.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(
        "show.keepInk",
        "Keep Slide Show Ink",
        [],
        None,
        "{slides: [{slide: slide id, strokes: [{points: [[x, y]], color?: \"#RRGGBB\", width?: pt, highlighter?: bool}]}]} → {strokes, ink: [shape ids], missing}: adds the strokes (slide points) to each slide as an ink shape, all in one undo step. `missing` counts the slides that are no longer in the presentation",
        has_slide,
        keep
    )]
}

fn keep(s: &mut Session, p: &Value) -> Result<Value> {
    let given = p.get("slides").and_then(Value::as_array).ok_or_else(|| bad(ID, "missing `slides`"))?;
    let mut slides: Vec<(SlideId, Vec<InkStroke>)> = vec![];
    for one in given {
        let id = one.get("slide").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).ok_or_else(|| bad(ID, "missing `slide`"))?;
        let strokes = one.get("strokes").and_then(Value::as_array).ok_or_else(|| bad(ID, "missing `strokes`"))?;
        let strokes = strokes.iter().map(stroke).collect::<Result<Vec<_>>>()?;
        if !strokes.is_empty() {
            slides.push((SlideId(id), strokes));
        }
    }
    if slides.is_empty() {
        return Err(bad(ID, "no strokes to keep"));
    }
    s.edit(|doc, _| {
        let size = doc.slide_size;
        let (mut kept, mut missing, mut ink) = (0, 0, vec![]);
        for (slide, strokes) in slides {
            let Some(at) = doc.slides.iter().position(|s| s.id == slide) else {
                missing += 1;
                continue;
            };
            let id = ShapeId(doc.alloc_id().ok_or_else(|| bad(ID, NO_ID_SPACE))?);
            let Some(slide) = doc.slides.get_mut(at) else { continue };
            kept += strokes.len();
            ink.push(id);
            Arc::make_mut(slide).shapes.push(Shape {
                id,
                name: "Ink".into(),
                xfrm: Some(Xfrm::new(0.0, 0.0, size.width, size.height)),
                kind: ShapeKind::Ink { strokes },
                ..Default::default()
            });
        }
        if ink.is_empty() {
            return Err(bad(ID, "the slides written on are no longer in the presentation"));
        }
        Ok(json!({"strokes": kept, "ink": ink, "missing": missing}))
    })
}

fn stroke(v: &Value) -> Result<InkStroke> {
    let number = |v: Option<&Value>| v.and_then(Value::as_f64).filter(|n| n.is_finite());
    let points = v.get("points").and_then(Value::as_array).ok_or_else(|| bad(ID, "missing `points`"))?;
    let mut points = points
        .iter()
        .map(|p| Some((number(p.get(0))?, number(p.get(1))?, 1.0_f32)))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| bad(ID, "`points` must be pairs of numbers"))?;
    match points.as_slice() {
        [] => return Err(bad(ID, "a stroke needs a point")),
        // A dot: a stroke is drawn from two points on.
        [(x, y, w)] => {
            let end = (x + 0.1, *y, *w);
            points.push(end);
        }
        _ => {}
    }
    let color = match v.get("color").and_then(Value::as_str) {
        Some(c) => Rgba::from_hex(c).ok_or_else(|| bad(ID, format!("`{c}` is not a color")))?,
        None => Rgba::rgb(0xFF, 0, 0),
    };
    Ok(InkStroke {
        points,
        color,
        width: number(v.get("width")).unwrap_or(2.0).clamp(0.25, MAX_WIDTH),
        highlighter: v.get("highlighter").and_then(Value::as_bool).unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(s: &Session, slide: usize) -> Vec<InkStroke> {
        let doc = &s.active().unwrap().doc;
        doc.slides[slide]
            .shapes
            .iter()
            .filter_map(|s| if let ShapeKind::Ink { strokes } = &s.kind { Some(strokes.clone()) } else { None })
            .flatten()
            .collect()
    }

    /// Marks on two slides become ink on those slides, and one undo takes all of it back.
    #[test]
    fn marks_on_two_slides_are_one_undo_step() {
        let mut s = Session::with_new();
        s.execute("slide.new", &json!({})).unwrap();
        let ids: Vec<SlideId> = s.active().unwrap().doc.slides.iter().map(|s| s.id).collect();
        let r = s
            .execute(
                ID,
                &json!({"slides": [
                    {"slide": ids[0], "strokes": [{"points": [[10, 10], [50, 60]]}, {"points": [[5, 5]]}]},
                    {"slide": ids[1], "strokes": [{"points": [[10, 10], [50, 10]], "highlighter": true, "color": "#FFE600", "width": 10}]},
                    {"slide": 4_000_000, "strokes": [{"points": [[1, 1], [2, 2]]}]},
                ]}),
            )
            .unwrap();
        assert_eq!((r["strokes"].as_u64(), r["missing"].as_u64()), (Some(3), Some(1)));
        assert_eq!((ink(&s, 0).len(), ink(&s, 1).len()), (2, 1));
        assert!(ink(&s, 1)[0].highlighter && !ink(&s, 0)[0].highlighter);
        assert!(ink(&s, 0)[1].points.len() > 1, "a dot can be drawn");
        s.execute("edit.undo", &json!({})).unwrap();
        assert!(ink(&s, 0).is_empty() && ink(&s, 1).is_empty(), "one step");
    }

    /// Bad marks are refused whole: nothing lands on any slide.
    #[test]
    fn bad_marks_change_nothing() {
        let mut s = Session::with_new();
        let id = s.active().unwrap().doc.slides[0].id;
        for strokes in [json!([]), json!([{"points": []}]), json!([{"points": [[1, "a"]]}]), json!([{"points": [[1, 1]], "color": "nope"}])] {
            assert!(s.execute(ID, &json!({"slides": [{"slide": id, "strokes": strokes}]})).is_err(), "{strokes}");
        }
        assert!(s.execute(ID, &json!({})).is_err());
        assert!(ink(&s, 0).is_empty());
    }
}
