//! NexusOffice: where the values of bars and lines stand, so that none is drawn over another. The
//! marks are drawn first and their labels are collected; then the lines' labels are placed (there
//! are few, and they say what the bars don't), and the bars' around them: above the bars, smaller,
//! or upright inside them, the same way for the whole chart. What finds no room isn't drawn.

use deckcraft_color::{Rgba, SchemeSlot};
use deckcraft_model::resolve::Ctx;
use deckcraft_model::style::ColorRef;
use deckcraft_model::text::{Align, Anchor};
use kurbo::{Affine, Point, Rect};
use vello_cpu::RenderContext;

use crate::chart::{LabelStyle, label};
use crate::color;

/// Most labels placed; a chart of more is unreadable with them all.
const MOST: usize = 600;
/// Most bars the labels keep clear of; past that only of each other.
const MOST_BARS: usize = 3000;

pub(crate) struct BarLabel {
    pub(crate) text: String,
    pub(crate) bar: Rect,
    pub(crate) fill: Rgba,
    /// On a bar others stand on: its place is inside.
    pub(crate) stacked: bool,
}

pub(crate) struct PointLabel {
    pub(crate) text: String,
    pub(crate) at: Point,
    /// From the point to its label.
    pub(crate) gap: f64,
}

/// The labels a chart asks for, and what they shouldn't cover.
#[derive(Default)]
pub(crate) struct Labels {
    pub(crate) bars: Vec<BarLabel>,
    pub(crate) points: Vec<PointLabel>,
    pub(crate) drawn_bars: Vec<Rect>,
    pub(crate) drawn_lines: Vec<(Point, Point)>,
}

/// A label with its place.
#[derive(Clone, Debug)]
pub(crate) struct Placed {
    pub(crate) text: String,
    pub(crate) rect: Rect,
    size: f64,
    upright: bool,
    /// The bar it stands in.
    on: Option<Rgba>,
    /// Over a bar that isn't its own: on a plate of the background.
    plate: bool,
}

/// About how wide `text` is, on the wide side.
fn width(text: &str, size: f64) -> f64 {
    let em = |c: char| match c {
        '.' | ',' | ' ' | '\u{a0}' => 0.32,
        '%' => 0.95,
        '-' => 0.5,
        _ => 0.64,
    };
    text.chars().map(em).sum::<f64>() * size + 2.0
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    a.x0 < b.x1 - 0.01 && b.x0 < a.x1 - 0.01 && a.y0 < b.y1 - 0.01 && b.y0 < a.y1 - 0.01
}

/// Whether the line from `a` to `b` goes through `r`.
fn crosses(r: &Rect, (a, b): (Point, Point)) -> bool {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (from, step, lo, hi) in [(a.x, b.x - a.x, r.x0, r.x1), (a.y, b.y - a.y, r.y0, r.y1)] {
        if step.abs() < 1e-9 {
            if from <= lo || from >= hi {
                return false;
            }
            continue;
        }
        let (u, v) = ((lo - from) / step, (hi - from) / step);
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
    }
    t0 < t1
}

struct Room<'a> {
    bounds: Rect,
    bars: &'a [Rect],
    lines: &'a [(Point, Point)],
}

impl Room<'_> {
    fn inside(&self, r: &Rect) -> bool {
        r.x0 >= self.bounds.x0 && r.x1 <= self.bounds.x1 && r.y0 >= self.bounds.y0 && r.y1 <= self.bounds.y1
    }
    fn clear_of_bars(&self, r: &Rect) -> bool {
        !self.bars.iter().any(|b| overlap(r, b))
    }
    fn clear_of_lines(&self, r: &Rect) -> bool {
        !self.lines.iter().any(|l| crosses(r, *l))
    }
    fn free(&self, r: &Rect) -> bool {
        self.inside(r) && self.clear_of_bars(r) && self.clear_of_lines(r)
    }
}

fn taken(placed: &[Placed], r: &Rect) -> bool {
    placed.iter().any(|p| overlap(&p.rect, r))
}

/// A line's label: above its point, else below, beside or further up.
fn place_point(room: &Room<'_>, placed: &[Placed], l: &PointLabel, size: f64) -> Option<Placed> {
    let (w, h) = (width(&l.text, size), size * 1.3);
    let (Point { x, y }, g) = (l.at, l.gap);
    let centred = |top: f64| Rect::new(x - w / 2.0, top, x + w / 2.0, top + h);
    let beside = |left: f64| Rect::new(left, y - h / 2.0, left + w, y + h / 2.0);
    let places = [centred(y - g - h), centred(y + g), centred(y - g - 2.0 * h), centred(y + g + h), beside(x + g), beside(x - g - w)];
    let open = |r: &&Rect| room.inside(r) && !taken(placed, r);
    let found = places.iter().filter(open).find(|r| room.clear_of_bars(r)).map(|r| (*r, false));
    let (rect, plate) = found.or_else(|| places.iter().find(open).map(|r| (*r, true)))?;
    Some(Placed { text: l.text.clone(), rect, size, upright: false, on: None, plate })
}

/// The bar's label above it, level.
fn above(l: &BarLabel, size: f64) -> Placed {
    let (w, h, x) = (width(&l.text, size), size * 1.3, l.bar.center().x);
    let rect = Rect::new(x - w / 2.0, l.bar.y0 - h, x + w / 2.0, l.bar.y0);
    Placed { text: l.text.clone(), rect, size, upright: false, on: None, plate: false }
}

/// The bar's label level in its middle, if it fits.
fn within(l: &BarLabel, size: f64) -> Option<Placed> {
    let (w, h, c) = (width(&l.text, size), size * 1.3, l.bar.center());
    let fits = w <= l.bar.width() && h <= l.bar.height();
    let rect = Rect::new(c.x - w / 2.0, c.y - h / 2.0, c.x + w / 2.0, c.y + h / 2.0);
    fits.then(|| Placed { text: l.text.clone(), rect, size, upright: false, on: Some(l.fill), plate: false })
}

/// The bar's label upright in it, as large as the bar is wide: at its top, middle or foot, clear
/// of the lines where it can be.
fn upright(room: &Room<'_>, placed: &[Placed], l: &BarLabel, size: f64) -> Option<Placed> {
    let size = size.min(l.bar.width() / 1.25);
    let long = width(&l.text, size);
    if size < 5.0 || long + 4.0 > l.bar.height() {
        return None;
    }
    let (x, half) = (l.bar.center().x, size * 0.6);
    let at = |top: f64| Rect::new(x - half, top, x + half, top + long);
    let places = [at(l.bar.y0 + 2.0), at(l.bar.center().y - long / 2.0), at(l.bar.y1 - long - 2.0)];
    let open = |r: &&Rect| !taken(placed, r);
    let rect = *places.iter().filter(open).find(|r| room.clear_of_lines(r)).or_else(|| places.iter().find(open))?;
    Some(Placed { text: l.text.clone(), rect, size, upright: true, on: Some(l.fill), plate: false })
}

/// Every bar's label the way `one` places it, if each has a place.
fn all(placed: &[Placed], bars: &[BarLabel], one: impl Fn(&BarLabel) -> Option<Placed>) -> Option<Vec<Placed>> {
    let mut out = placed.to_vec();
    for l in bars {
        let p = one(l).filter(|p| !taken(&out, &p.rect))?;
        out.push(p);
    }
    Some(out)
}

/// Places the labels of a chart whose marks stand in `bounds`, written `size` points high. `level`
/// says that the bars lie on their side.
pub(crate) fn place(labels: &Labels, bounds: Rect, size: f64, level: bool) -> Vec<Placed> {
    let bars: &[Rect] = if labels.drawn_bars.len() > MOST_BARS { &[] } else { &labels.drawn_bars };
    let lines: &[(Point, Point)] = if labels.drawn_lines.len() > MOST_BARS { &[] } else { &labels.drawn_lines };
    let room = Room { bounds, bars, lines };
    let mut placed: Vec<Placed> = vec![];
    for l in labels.points.iter().take(MOST) {
        placed.extend(place_point(&room, &placed, l, size));
    }
    let wanted = labels.bars.get(..labels.bars.len().min(MOST)).unwrap_or_default();
    if level {
        for l in wanted {
            let (w, h, y) = (width(&l.text, size), size * 1.3, l.bar.center().y);
            let rect = Rect::new(l.bar.x1 + 2.0, y - h / 2.0, l.bar.x1 + 2.0 + w, y + h / 2.0);
            let beside = Placed { text: l.text.clone(), rect, size, upright: false, on: None, plate: false };
            let own = if l.stacked { within(l, size) } else { Some(beside).filter(|p| room.clear_of_bars(&p.rect)) };
            placed.extend(own.filter(|p| !taken(&placed, &p.rect)));
        }
        return placed;
    }
    if wanted.iter().any(|l| l.stacked) {
        if let Some(done) = all(&placed, wanted, |l| within(l, size)) {
            return done;
        }
    } else {
        for size in [size, size * 0.82] {
            if let Some(done) = all(&placed, wanted, |l| Some(above(l, size)).filter(|p| room.free(&p.rect))) {
                return done;
            }
        }
    }
    for l in wanted {
        let small = size * 0.82;
        let own = upright(&room, &placed, l, size)
            .or_else(|| within(l, small).filter(|p| l.stacked && !taken(&placed, &p.rect)))
            .or_else(|| Some(above(l, small)).filter(|p| !l.stacked && room.free(&p.rect) && !taken(&placed, &p.rect)));
        placed.extend(own);
    }
    placed
}

/// How a chart's labels are drawn.
pub(crate) struct Look {
    pub(crate) transform: Affine,
    /// How far they may reach.
    pub(crate) bounds: Rect,
    pub(crate) size: f64,
    /// The bars lie on their side.
    pub(crate) level: bool,
    pub(crate) text: Rgba,
}

/// Places the labels and draws them.
pub(crate) fn draw(ctx: &mut RenderContext, rctx: &Ctx, labels: &Labels, look: &Look) {
    let Look { transform: m, bounds, size, level, text } = *look;
    let placed = place(labels, bounds, size, level);
    for p in &placed {
        let dark = Rgba::rgb(0x26, 0x26, 0x26);
        let col = match p.on {
            Some(fill) if fill.contrast(Rgba::WHITE) >= fill.contrast(dark) => Rgba::WHITE,
            Some(_) => dark,
            None => text,
        };
        if p.plate {
            ctx.set_transform(m);
            ctx.set_paint(color(rctx.color(&ColorRef::scheme(SchemeSlot::Bg1), None), 0.85));
            ctx.fill_rect(&p.rect);
        }
        let style = LabelStyle { size: p.size, align: Align::Center, anchor: Anchor::Middle, col, bold: false };
        if p.upright {
            let c = p.rect.center();
            let turned = m * Affine::translate(c.to_vec2()) * Affine::rotate(-std::f64::consts::FRAC_PI_2);
            let (w, h) = (p.rect.height() / 2.0, p.rect.width() / 2.0);
            label(ctx, rctx, turned, &p.text, Rect::new(-w, -h, w, h), style);
        } else {
            label(ctx, rctx, m, &p.text, p.rect, style);
        }
    }
    #[cfg(test)]
    tests::LAST.with(|l| *l.borrow_mut() = placed);
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use deckcraft_model::chart::{Chart, ChartType, Series};
    use deckcraft_model::{Shape, ShapeId, ShapeKind, defaults};

    use super::*;

    thread_local! {
        /// The labels the last chart was drawn with.
        pub(crate) static LAST: RefCell<Vec<Placed>> = const { RefCell::new(vec![]) };
    }

    fn drawn(c: Chart) -> Vec<Placed> {
        let mut p = defaults::new_presentation(None);
        let slide = std::sync::Arc::make_mut(&mut p.slides[0]);
        slide.shapes = vec![Shape {
            id: ShapeId(900),
            xfrm: Some(deckcraft_geom::Xfrm::new(140.0, 80.0, 670.0, 380.0)),
            kind: ShapeKind::Chart(Box::new(c)),
            ..Default::default()
        }];
        LAST.with(|l| l.borrow_mut().clear());
        let _ = crate::render_slide(&p, 0, &crate::RenderOpts::default());
        LAST.with(|l| l.borrow().clone())
    }

    fn quarters(kind: ChartType, values: &[&[f64]]) -> Chart {
        let series = values.iter().map(|v| Series { name: "s".into(), values: v.iter().copied().map(Some).collect(), ..Default::default() });
        Chart {
            kind,
            categories: ["Quý 1", "Quý 2", "Quý 3", "Quý 4"].map(String::from).to_vec(),
            series: series.collect(),
            legend: Some("b".into()),
            data_labels: true,
            y_format: Some("#,##0".into()),
            lang: Some("vi-VN".into()),
            ..Default::default()
        }
    }

    fn assert_apart(placed: &[Placed]) {
        for (i, a) in placed.iter().enumerate() {
            for b in placed.iter().skip(i + 1) {
                assert!(!overlap(&a.rect, &b.rect), "{a:?}\n{b:?}");
            }
        }
    }

    const REVENUE: &[f64] = &[1_500_000.0, 1_820_000.0, 1_640_000.0, 2_350_000.0];
    const COST: &[f64] = &[1_100_000.0, 1_250_000.0, 1_190_000.0, 1_480_000.0];

    #[test]
    fn the_labels_of_columns_and_a_line_stand_apart() {
        let mut c = quarters(ChartType::Combo, &[REVENUE, COST, &[0.267, 0.313, 0.274, 0.37]]);
        c.series[2].kind = Some(ChartType::LineMarkers);
        c.series[2].secondary_axis = true;
        c.series[2].number_format = Some("0.0%".into());
        let placed = drawn(c);
        assert_eq!(placed.len(), 12, "all of them have a place: {placed:#?}");
        assert_apart(&placed);
        // A column's label is over its own column or over none.
        assert!(placed.iter().filter(|p| p.text.ends_with("000")).all(|p| p.on.is_some()), "{placed:#?}");
    }

    #[test]
    fn labels_never_cover_each_other_whatever_the_chart() {
        for kind in [ChartType::Column, ChartType::StackedColumn, ChartType::Bar, ChartType::StackedBar, ChartType::Line, ChartType::Waterfall] {
            assert_apart(&drawn(quarters(kind, &[REVENUE, COST, REVENUE])));
        }
        // Lines on one another: the first keeps its labels, the others give way or go.
        let same = drawn(quarters(ChartType::Line, &[REVENUE; 9]));
        assert_apart(&same);
        assert!(same.len() >= 4 && same.len() < 36, "{}", same.len());
    }

    #[test]
    fn labels_with_room_stay_above_their_columns() {
        let placed = drawn(quarters(ChartType::Column, &[&[4.0, 3.0, 5.0, 2.0]]));
        assert_eq!(placed.len(), 4);
        assert!(placed.iter().all(|p| p.on.is_none() && !p.upright));
    }
}
