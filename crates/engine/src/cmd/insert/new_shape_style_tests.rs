//! `shape.insert`: a new shape's outline is the line style its theme names for new shapes
//! (`a:objectDefaults/a:spDef/a:style/a:lnRef`), measured in the file the deck saves.

use std::sync::Arc;

use deckcraft_model::resolve::{self, Ctx};
use deckcraft_model::style::ShapeStyle;
use deckcraft_model::{Geom, SchemeSlot};
use serde_json::json;

use crate::Session;

/// A theme's shape default that draws new shapes with its line style number `idx`.
fn shape_default(idx: &str) -> String {
    format!(
        r#"<a:objectDefaults><a:spDef><a:spPr/><a:bodyPr/><a:lstStyle/><a:style><a:lnRef idx="{idx}"><a:schemeClr val="accent1"/></a:lnRef><a:fillRef idx="3"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="2"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></a:style></a:spDef></a:objectDefaults><a:extraClrSchemeLst/>"#
    )
}

/// A new deck whose theme has three line styles of the given widths and keeps `extra` beside
/// them.
fn deck(widths: [f64; 3], extra: Option<String>) -> Session {
    let mut s = Session::with_new();
    let doc = Arc::make_mut(&mut s.doc_mut().unwrap().doc);
    let theme = &mut Arc::make_mut(&mut doc.masters[0]).theme;
    assert_eq!(theme.format.lines.len(), 3);
    for (line, w) in theme.format.lines.iter_mut().zip(widths) {
        line.width = Some(w);
    }
    theme.raw_extra = extra;
    s
}

/// Inserts `preset`, saves the deck as .pptx and reads it back: the outline's width of the new
/// shape there, the widths of the theme's line styles, and the shape's style.
fn saved_outline(s: &mut Session, preset: &str) -> (f64, Vec<f64>, ShapeStyle) {
    s.execute("shape.insert", &json!({"preset": preset, "rect": [50, 400, 100, 80]})).unwrap();
    let bytes = deckcraft_pptx::export(&s.doc().unwrap().doc).unwrap();
    let back = deckcraft_pptx::import(&bytes).unwrap();
    let slide = &back.slides[s.doc().unwrap().selection.slide];
    let shape =
        slide.shapes.iter().rev().find(|x| matches!(&x.geom, Geom::Preset { name, .. } if name == preset)).expect("the new shape is in the file");
    let ctx = Ctx::for_slide(&back, slide).unwrap();
    let width = resolve::line(&ctx, shape).0.width.expect("an outline with a width");
    let theme = back.masters[0].theme.format.lines.iter().map(|l| l.width.unwrap_or(0.0)).collect();
    (width, theme, shape.style.clone().expect("a style"))
}

const PRESETS: [&str; 5] = ["ellipse", "roundRect", "rightArrow", "star5", "triangle"];

/// QC 2026-12-24: on a deck whose theme draws new shapes with its first line style, every new
/// shape came out with the second one's width. The width is the one the theme's shape default
/// names, whichever it is, and whatever the theme's widths are; fill and colours stay as they were.
#[test]
fn a_new_shapes_outline_is_the_line_style_the_theme_names_for_new_shapes() {
    for (widths, idx) in [([0.75, 2.0, 3.0], 1usize), ([0.5, 1.0, 1.5], 1), ([0.75, 2.0, 3.0], 3)] {
        let mut s = deck(widths, Some(shape_default(&idx.to_string())));
        for preset in PRESETS {
            let (width, theme, style) = saved_outline(&mut s, preset);
            assert_eq!(width, theme[idx - 1], "{preset}: line style {idx} of {theme:?}");
            assert!(theme.iter().enumerate().all(|(i, w)| i == idx - 1 || *w != width), "{preset}: {width} is only style {idx} of {theme:?}");
            let usual = ShapeStyle::accent(SchemeSlot::Accent1);
            assert_eq!(
                (style.fill_ref, style.line_ref.1, style.effect_ref, style.font_ref),
                (usual.fill_ref, usual.line_ref.1, usual.effect_ref, usual.font_ref)
            );
        }
    }
}

/// A theme that names no line style for new shapes, or names one it doesn't have (kept theme XML
/// is input: it may say anything), leaves the outline as it was: the theme's second line style.
#[test]
fn without_a_usable_shape_default_the_outline_is_the_second_line_style() {
    let unusable = [
        None,
        Some(String::new()),
        Some("<a:objectDefaults/><a:extraClrSchemeLst/>".to_string()),
        Some(shape_default("0")),
        Some(shape_default("4")),
        Some(shape_default("4294967297")),
        Some(shape_default("-1")),
        Some(shape_default("one")),
        // A line default is for lines and connectors, not shapes.
        Some(r#"<a:objectDefaults><a:lnDef><a:spPr/><a:style><a:lnRef idx="1"><a:schemeClr val="accent1"/></a:lnRef></a:style></a:lnDef></a:objectDefaults>"#.to_string()),
    ];
    for extra in unusable {
        let said = format!("{extra:?}");
        let mut s = deck([0.75, 2.0, 3.0], extra);
        let (width, theme, _) = saved_outline(&mut s, "ellipse");
        assert_eq!(width, theme[1], "{said}");
    }
}
