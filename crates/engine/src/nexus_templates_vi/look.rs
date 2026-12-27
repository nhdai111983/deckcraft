//! What the Vietnamese templates look like: our own shapes and colours on the layouts, so slides
//! added later match. Three looks, by the template's theme; every colour is one of the theme's,
//! so another theme or colour set recolours them.
//!
//! Boxes are in points of a 960×540 slide and scaled to the presentation's size.

use deckcraft_geom::Xfrm;
use deckcraft_model::text::{Align, LevelStyle};
use deckcraft_model::{Background, ColorRef, Fill, Geom, Layout, LayoutType, Presentation, SchemeSlot, Shape, ShapeId};

type Box4 = [f64; 4];

struct Draw<'a> {
    next: &'a mut u32,
    size: (f64, f64),
    shapes: Vec<Shape>,
}

impl Draw<'_> {
    fn put(&mut self, geom: &str, at: Box4, colour: SchemeSlot) {
        *self.next += 1;
        self.shapes.push(Shape {
            id: ShapeId(*self.next),
            name: format!("Trang trí {}", self.shapes.len() + 1),
            xfrm: Some(place(at, self.size)),
            geom: Geom::Preset { name: geom.into(), adj: vec![] },
            fill: Some(Fill::solid(ColorRef::scheme(colour))),
            decorative: true,
            ..Default::default()
        });
    }
}

fn place([x, y, w, h]: Box4, (sx, sy): (f64, f64)) -> Xfrm {
    Xfrm { x: x * sx, y: y * sy, w: w * sx, h: h * sy, ..Default::default() }
}

/// White text on the theme's dark colour, for this layout.
fn dark(l: &mut Layout) {
    let to = |a: &str, b: &str| (a.to_string(), b.to_string());
    l.color_map = Some(vec![to("bg1", "dk2"), to("tx1", "lt1"), to("bg2", "dk1"), to("tx2", "lt2")]);
    l.background = Some(Background::Fill { fill: Fill::solid(ColorRef::scheme(SchemeSlot::Bg1)) });
}

/// Move the title and the text under it, from the left edge, the title at `size` points.
fn words(l: &mut Layout, scale: (f64, f64), title: Box4, under: Box4, size: f64) {
    let boxes = [(title, Some(size)), (under, None)];
    for (s, (at, size)) in l.shapes.iter_mut().filter(|s| s.ph.is_some()).zip(boxes) {
        s.xfrm = Some(place(at, scale));
        if let Some(t) = s.text.as_mut() {
            let mut level: LevelStyle = t.list_style.level(0).cloned().unwrap_or_default();
            level.para.align = Some(Align::Left);
            if size.is_some() {
                level.run.size = size;
            }
            t.list_style.set(0, level);
        }
    }
}

/// Dress the layouts of `doc`, a presentation just built from a Vietnamese template.
pub(crate) fn dress(doc: &mut Presentation) {
    use SchemeSlot::{Accent1, Accent2, Accent3, Accent4, Bg2};
    let scale = (doc.slide_size.width / 960.0, doc.slide_size.height / 540.0);
    let mut next = doc.next_id;
    let Some(m) = doc.masters.first_mut().map(std::sync::Arc::make_mut) else { return };
    let look = m.theme.name.clone();
    for l in &mut m.layouts {
        let mut d = Draw { next: &mut next, size: scale, shapes: vec![] };
        let opening = l.kind == LayoutType::Title;
        let section = l.kind == LayoutType::SectionHeader;
        match look.as_str() {
            // Circles rising at the right.
            "Harbor" => {
                if opening || section {
                    dark(l);
                    d.put("ellipse", [610.0, -150.0, 520.0, 520.0], Accent1);
                    d.put("ellipse", [770.0, 270.0, 330.0, 330.0], Accent2);
                    d.put("ellipse", [640.0, 400.0, 56.0, 56.0], Accent3);
                    d.put("rect", [67.0, 322.0, 72.0, 5.0], Accent3);
                    words(l, scale, [60.0, 120.0, 530.0, 190.0], [60.0, 340.0, 530.0, 90.0], 46.0);
                } else {
                    d.put("ellipse", [780.0, 380.0, 300.0, 300.0], Bg2);
                    d.put("rect", [0.0, 0.0, 960.0, 12.0], Accent1);
                    d.put("rect", [0.0, 0.0, 180.0, 12.0], Accent3);
                }
            }
            // Bars growing at the right.
            "Meadow" => {
                if opening || section {
                    if section {
                        dark(l);
                    } else {
                        l.background = Some(Background::Fill { fill: Fill::solid(ColorRef::scheme(Bg2)) });
                    }
                    for (x, top, colour) in [(660.0, 380.0, Accent2), (730.0, 290.0, Accent1), (800.0, 180.0, Accent3), (870.0, 60.0, Accent4)] {
                        d.put("round2SameRect", [x, top, 54.0, 540.0 - top], colour);
                    }
                    d.put("rect", [67.0, 322.0, 72.0, 5.0], Accent1);
                    words(l, scale, [60.0, 120.0, 570.0, 190.0], [60.0, 340.0, 570.0, 90.0], 46.0);
                } else {
                    d.put("rect", [0.0, 0.0, 18.0, 540.0], Accent1);
                    d.put("rect", [0.0, 0.0, 18.0, 133.0], Accent4);
                    for (x, top) in [(840.0, 460.0), (874.0, 430.0), (908.0, 390.0)] {
                        d.put("round2SameRect", [x, top, 26.0, 540.0 - top], Bg2);
                    }
                }
            }
            // A band and thin rules, for a paper to be decided on.
            _ => {
                if opening || section {
                    if section {
                        dark(l);
                    }
                    d.put("rect", [0.0, 0.0, 250.0, 540.0], Accent3);
                    d.put("rect", [250.0, 0.0, 14.0, 540.0], Accent2);
                    d.put("rect", [327.0, 322.0, 72.0, 5.0], Accent3);
                    words(l, scale, [320.0, 120.0, 580.0, 190.0], [320.0, 340.0, 580.0, 90.0], 46.0);
                } else {
                    d.put("rect", [0.0, 29.0, 14.0, 104.0], Accent3);
                    d.put("rect", [67.0, 134.0, 826.0, 1.5], Accent2);
                    d.put("rect", [67.0, 132.0, 120.0, 4.5], Accent3);
                }
            }
        }
        // Under the placeholders.
        let mut shapes = d.shapes;
        shapes.append(&mut l.shapes);
        l.shapes = shapes;
    }
    doc.next_id = next;
}
