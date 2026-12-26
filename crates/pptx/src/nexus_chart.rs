//! NexusOffice: what `craft-drawingml`'s chart writer leaves out of a chart that is written anew:
//! the secondary axes of a combo chart, the chart's language (`c:lang`), the number formats of its
//! values, the value axis' major unit and whether it is hidden (ECMA-376 Part 1, §21.2.2). The
//! part it writes is completed and handed back as the chart's own XML, which goes out as it is. A
//! chart unchanged since it was read isn't touched.

use craft_drawingml::chart as cd;
use craft_xml::{El, Local, Node};
use deckcraft_model::chart::{Chart, ChartType, Series};

/// The axes `craft-drawingml` writes, and those of the secondary axis.
const PRIMARY: [&str; 2] = ["50001", "50002"];
const SECONDARY: [&str; 2] = ["50003", "50004"];

/// Completes `out`, the chart `c` on its way to the writer, which is new or was edited: what the
/// writer leaves out, and the workbook its data is edited in.
pub(crate) fn complete(c: &Chart, out: &mut cd::Chart) {
    out.raw = None;
    let book = crate::nexus_workbook::make(c);
    if let Some(book) = &book {
        for (s, refs) in out.series.iter_mut().zip(&book.refs) {
            s.refs = refs.clone();
        }
    }
    let (bytes, _) = cd::write::chart_xml(out);
    let Ok(mut root) = craft_drawingml::xmlx::parse(&bytes) else { return };
    if finish(c, &mut root).is_none() {
        return;
    }
    // The parts kept beside the chart it was belong to the old data.
    out.kept = Default::default();
    if let Some(book) = book {
        let link = El::new("c:externalData").with_attr("r:id", crate::nexus_workbook::REL_ID);
        root.push(link.with_child(val("c:autoUpdate", 0)));
        out.kept = book.kept;
    }
    out.raw = Some(root.to_xml());
    out.verbatim = true;
}

/// The number format of a series' values: its own, else its axis'.
fn code<'a>(c: &'a Chart, s: &'a Series) -> Option<&'a str> {
    let axis = if c.on_secondary(s) { &c.y2_format } else { &c.y_format };
    s.number_format.as_deref().or(axis.as_deref()).filter(|f| !f.is_empty() && !f.eq_ignore_ascii_case("general"))
}

fn val(name: &str, v: impl ToString) -> El {
    El::new(name).with_attr("val", v)
}

/// Where the first child named `name` stands.
fn at(e: &El, name: &str) -> Option<usize> {
    e.children.iter().position(|n| matches!(n, Node::El(e) if e.local() == name))
}

fn finish(c: &Chart, root: &mut El) -> Option<()> {
    if let Some(lang) = c.lang.as_deref().filter(|l| !l.is_empty()) {
        // After `c:date1904`, before `c:roundedCorners`.
        let i = at(root, "date1904").map_or(0, |i| i + 1);
        root.children.insert(i, Node::El(val("c:lang", lang)));
    }
    let plot = root.child_mut(Local("chart"))?.child_mut(Local("plotArea"))?;
    // (A scatter chart has a value axis along the bottom too.)
    let primary = |a: &&mut El| a.local() == "valAx" && a.child_attr(Local("axId"), "val") == Some(PRIMARY[1]);
    if let Some(axis) = plot.elements_mut().find(primary) {
        value_axis(axis, c.y_major, c.y_hidden);
        for (name, own, color) in [("majorGridlines", &c.gridline_look, "D9D9D9"), ("minorGridlines", &c.minor_gridline_look, "F2F2F2")] {
            if let Some(lines) = axis.child_mut(Local(name)) {
                lines.children = own.as_deref().and_then(parse_look).or_else(|| parse_look(&grey(color))).map(Node::El).into_iter().collect();
            }
        }
    }
    let mut out = Vec::with_capacity(plot.children.len() + 4);
    let mut second = false;
    for node in std::mem::take(&mut plot.children) {
        let Node::El(mut group) = node else {
            out.push(node);
            continue;
        };
        if !group.local().ends_with("Chart") {
            out.push(Node::El(group));
            continue;
        }
        for s in group.elements_mut().filter(|e| e.local() == "ser") {
            number_format(c, s);
        }
        let (own, other) = split(c, group);
        second |= other.is_some();
        out.extend([own, other].into_iter().flatten().map(Node::El));
    }
    plot.children = out;
    if second {
        // Behind the other axes, before the plot area's own look.
        let i = plot.children.iter().rposition(|n| matches!(n, Node::El(e) if e.local().ends_with("Ax"))).map_or(plot.children.len(), |i| i + 1);
        let [category, value] = second_axes(c, plot)?;
        plot.children.splice(i..i, [Node::El(value), Node::El(category)]);
    }
    Some(())
}

/// The look of the gridlines drawn here. Without one PowerPoint draws them black.
fn grey(color: &str) -> String {
    format!(r#"<c:spPr><a:ln w="9525"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></a:ln></c:spPr>"#)
}

/// A `c:spPr` kept as text, with the usual prefixes.
fn parse_look(xml: &str) -> Option<El> {
    let named = format!(r#"<c:x xmlns:c="{}" xmlns:a="{}">{xml}</c:x>"#, craft_drawingml::ns::NS_C, craft_drawingml::ns::NS_A);
    let root = craft_drawingml::xmlx::parse(named.as_bytes()).ok()?;
    let look = root.child(Local("spPr"))?;
    usual(look).then(|| look.clone())
}

/// Whether the element reads the same in the part we write: our prefixes, and no relationship.
fn usual(e: &El) -> bool {
    e.name == "c:spPr" && e.elements().flat_map(El::descendants).all(|d| d.name.starts_with("a:") && !d.attrs.iter().any(|(k, _)| k.contains(':')))
}

/// Reads into `c` the look its file gives the gridlines, for when the chart is edited.
pub(crate) fn read(raw: &str, c: &mut Chart) {
    let Ok(mut root) = craft_drawingml::xmlx::parse(raw.as_bytes()) else { return };
    craft_drawingml::xmlx::resolve_mc(&mut root);
    let Some(plot) = root.path(&[Local("chart"), Local("plotArea")]) else { return };
    let mut axes: Vec<&El> = plot.children(Local("valAx")).take(2).collect();
    // The first value axis of a scatter chart is the one along the bottom.
    if matches!(c.kind, ChartType::Scatter | ChartType::Bubble) {
        axes.reverse();
    }
    let Some(axis) = axes.first() else { return };
    let look = |name: &str, ours: &str| {
        let own = axis.path(&[Local(name), Local("spPr")]).filter(|e| usual(e))?.to_xml();
        (own != grey(ours) && own.len() <= 4096).then_some(own)
    };
    (c.gridline_look, c.minor_gridline_look) = (look("majorGridlines", "D9D9D9"), look("minorGridlines", "F2F2F2"));
}

/// The major unit and visibility of a value axis the writer wrote.
fn value_axis(axis: &mut El, major: Option<f64>, hidden: bool) {
    if let Some(v) = major.filter(|v| v.is_finite() && *v > 0.0)
        && let Some(i) = at(axis, "crossBetween")
    {
        axis.children.insert(i + 1, Node::El(val("c:majorUnit", v)));
    }
    if hidden && let Some(d) = axis.child_mut(Local("delete")) {
        d.set_attr("val", 1);
    }
}

fn series_of<'a>(c: &'a Chart, ser: &El) -> Option<&'a Series> {
    let i: usize = ser.child_attr(Local("idx"), "val")?.parse().ok()?;
    c.series.get(i)
}

/// Gives the values of `ser` their number format, which its data labels follow.
fn number_format(c: &Chart, ser: &mut El) {
    let Some(code) = series_of(c, ser).and_then(|s| code(c, s)) else { return };
    let name = if ser.child(Local("yVal")).is_some() { "yVal" } else { "val" };
    let cache = ser.child_mut(Local(name)).and_then(|v| v.child_mut(Local("numRef"))).and_then(|r| r.child_mut(Local("numCache")));
    if let Some(f) = cache.and_then(|c| c.child_mut(Local("formatCode"))) {
        f.children = vec![Node::Text(code.to_owned())];
    }
}

/// A plot group as the series on the primary axis and those on the secondary one.
fn split(c: &Chart, group: El) -> (Option<El>, Option<El>) {
    let on_second = |n: &Node| matches!(n, Node::El(e) if e.local() == "ser" && series_of(c, e).is_some_and(|s| c.on_secondary(s)));
    let is_series = |n: &Node| matches!(n, Node::El(e) if e.local() == "ser");
    if !group.children.iter().any(on_second) {
        return (Some(group), None);
    }
    let mut other = group.clone();
    other.children.retain(|n| !is_series(n) || on_second(n));
    for id in other.elements_mut().filter(|e| e.local() == "axId") {
        let to = if id.attr_local("val") == Some(PRIMARY[0]) { SECONDARY[0] } else { SECONDARY[1] };
        id.set_attr("val", to);
    }
    let mut own = group;
    own.children.retain(|n| !on_second(n));
    let own = own.children.iter().any(is_series).then_some(own);
    (own, Some(other))
}

/// The secondary axes: the category axis, which isn't shown, and the value axis on the right. They
/// are the primary ones with what differs, so the text looks the same.
fn second_axes(c: &Chart, plot: &El) -> Option<[El; 2]> {
    let mut category = plot.child(Local("catAx"))?.clone();
    let mut value = plot.children(Local("valAx")).last()?.clone();
    for axis in [&mut category, &mut value] {
        axis.children
            .retain(|n| !matches!(n, Node::El(e) if matches!(e.local(), "title" | "majorGridlines" | "minorGridlines" | "majorUnit" | "numFmt")));
    }
    for (name, v) in [("axId", SECONDARY[0]), ("crossAx", SECONDARY[1]), ("delete", "1")] {
        category.child_mut(Local(name))?.set_attr("val", v);
    }
    let hidden = if c.y2_hidden { "1" } else { "0" };
    for (name, v) in [("axId", SECONDARY[1]), ("crossAx", SECONDARY[0]), ("delete", hidden), ("axPos", "r"), ("crosses", "max")] {
        value.child_mut(Local(name))?.set_attr("val", v);
    }
    let scaling = value.child_mut(Local("scaling"))?;
    scaling.children = vec![Node::El(val("c:orientation", "minMax"))];
    for (name, v) in [("c:max", c.y2_max), ("c:min", c.y2_min)] {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            scaling.children.push(Node::El(val(name, v)));
        }
    }
    let own = c.y2_format.as_deref().filter(|f| !f.is_empty());
    let format = El::new("c:numFmt").with_attr("formatCode", own.unwrap_or("General")).with_attr("sourceLinked", u8::from(own.is_none()));
    let i = at(&value, "axPos")? + 1;
    value.children.insert(i, Node::El(format));
    value_axis(&mut value, c.y2_major, false);
    Some([category, value])
}

#[cfg(test)]
mod tests {
    use deckcraft_model::chart::{Chart, ChartType};
    use deckcraft_model::{Presentation, Shape, ShapeKind, defaults};
    use std::sync::Arc;

    fn deck(c: Chart) -> Presentation {
        let mut p = defaults::new_presentation(None);
        let shape = Shape {
            id: deckcraft_model::ShapeId(p.alloc_id().unwrap()),
            xfrm: Some(deckcraft_geom::Xfrm::new(50.0, 50.0, 400.0, 300.0)),
            kind: ShapeKind::Chart(Box::new(c)),
            ..Default::default()
        };
        Arc::make_mut(&mut p.slides[0]).shapes.push(shape);
        p
    }

    fn chart(p: &Presentation) -> &Chart {
        p.slides[0].shapes.iter().find_map(|s| if let ShapeKind::Chart(c) = &s.kind { Some(&**c) } else { None }).unwrap()
    }

    fn saved(c: &Chart) -> Chart {
        chart(&crate::import(&crate::export(&deck(c.clone())).unwrap()).unwrap()).clone()
    }

    fn combo() -> Chart {
        let mut c = Chart::sample(ChartType::Combo);
        c.series[2].secondary_axis = true;
        c.y_format = Some("#,##0".into());
        (c.y2_min, c.y2_max, c.y2_major) = (Some(0.0), Some(8.0), Some(2.0));
        c.y2_format = Some("0.0%".into());
        c.y_major = Some(5.0);
        c.data_labels = true;
        c.lang = Some("vi-VN".into());
        c
    }

    #[test]
    fn a_combo_keeps_its_secondary_axis_language_and_formats() {
        let c = combo();
        let back = saved(&c);
        assert_eq!(back.kind, ChartType::Combo);
        let kinds = |c: &Chart| c.series.iter().map(|s| (s.name.clone(), s.values.clone(), c.series_kind(s), c.on_secondary(s))).collect::<Vec<_>>();
        assert_eq!(kinds(&back), kinds(&c));
        assert_eq!((back.y2_min, back.y2_max, back.y2_major, back.y2_format.clone()), (c.y2_min, c.y2_max, c.y2_major, c.y2_format.clone()));
        assert_eq!((back.y_major, back.lang.as_deref(), back.y2_hidden), (Some(5.0), Some("vi-VN"), false));
        for (a, b) in c.series.iter().zip(&back.series) {
            assert_eq!(back.data_label(b, 1234.5), c.data_label(a, 1234.5), "the labels read the same");
        }
        // Read once more, unchanged: still all there.
        assert_eq!(saved(&back), back);
        // Every axis a group names is there, once, and crosses one that is.
        let raw = back.raw.unwrap();
        let root = craft_drawingml::xmlx::parse(raw.as_bytes()).unwrap();
        let plot = root.path(&[super::Local("chart"), super::Local("plotArea")]).unwrap();
        let ids = |e: &str, k: &str| {
            let mut v: Vec<String> = plot
                .elements()
                .filter(|x| x.local().ends_with(e))
                .flat_map(|x| x.children(super::Local(k)))
                .filter_map(|i| i.attr_local("val"))
                .map(String::from)
                .collect();
            v.sort();
            v
        };
        assert_eq!(ids("Ax", "axId").len(), 4);
        assert_eq!(ids("Ax", "axId"), ids("Ax", "crossAx"));
        assert_eq!(ids("Chart", "axId"), ids("Ax", "axId"));
    }

    /// One kind of line on each axis: two groups of it.
    #[test]
    fn series_of_one_kind_can_stand_on_both_axes() {
        let mut c = combo();
        c.series[1].kind = Some(ChartType::Line);
        let back = saved(&c);
        assert_eq!(
            back.series.iter().map(|s| (back.series_kind(s), back.on_secondary(s))).collect::<Vec<_>>(),
            [(ChartType::Column, false), (ChartType::Line, false), (ChartType::Line, true)]
        );
    }

    #[test]
    fn a_radar_keeps_its_look() {
        for kind in [ChartType::Radar, ChartType::FilledRadar] {
            let mut c = Chart::sample(kind);
            c.lang = Some("vi-VN".into());
            c.y_max = Some(10.0);
            c.series[1].marker = (kind == ChartType::Radar).then(|| "circle".into());
            c.series[1].number_format = Some("#,##0.0".into());
            let back = saved(&c);
            assert_eq!((back.kind, back.y_max, &back.categories), (kind, c.y_max, &c.categories));
            let dots = |c: &Chart| c.series.iter().map(|s| s.marker.as_deref().is_some_and(|m| m != "none")).collect::<Vec<_>>();
            assert_eq!(dots(&back), dots(&c));
            assert_eq!(back.data_label(&back.series[1], 1234.5), "1.234,5");
        }
    }

    /// The newer parts: a waterfall's totals, colours and axis, and Vietnamese labels everywhere.
    #[test]
    fn a_waterfall_keeps_its_colours_axis_and_formats() {
        let red = deckcraft_model::Fill::Solid { color: deckcraft_model::ColorRef::rgb(deckcraft_color::Rgba::rgb(200, 0, 0)) };
        let mut c = Chart::sample(ChartType::Waterfall);
        c.subtotals = vec![3];
        c.series[0].point_fills = vec![(0, red.clone()), (3, red.clone())];
        c.lang = Some("vi-VN".into());
        c.y_format = Some("#,##0.0".into());
        (c.y_min, c.y_max, c.y_major) = (Some(0.0), Some(20.0), Some(5.0));
        c.axis_titles = (Some("Quý".into()), Some("Tỉ đồng".into()));
        c.gridlines = false;
        c.minor_gridlines = true;
        c.data_labels = true;
        let back = saved(&c);
        assert_eq!((back.kind, &back.subtotals, &back.series[0].point_fills), (c.kind, &c.subtotals, &c.series[0].point_fills));
        assert_eq!((back.y_min, back.y_max, back.y_major, &back.axis_titles), (c.y_min, c.y_max, c.y_major, &c.axis_titles));
        assert_eq!((back.gridlines, back.minor_gridlines, back.y_hidden), (false, true, false));
        assert_eq!((back.axis_label(false, 1234.5), back.data_label(&back.series[0], 1234.5)), ("1.234,5".into(), "1.234,5".into()));
        assert_eq!(saved(&back), back, "unchanged, it goes back as it was");
        let mut edited = back.clone();
        edited.series[0].values[1] = Some(9.0);
        let again = saved(&edited);
        assert_eq!((again.series[0].values.clone(), again.y_max), (edited.series[0].values.clone(), Some(20.0)));
        for kind in ChartType::OFFICE_2016 {
            let mut c = Chart::sample(kind);
            c.lang = Some("vi-VN".into());
            c.y_format = Some("#,##0.0".into());
            c.series[0].fill = Some(red.clone());
            let back = saved(&c);
            assert_eq!((back.kind, back.data_label(&back.series[0], 1234.5)), (kind, "1.234,5".into()));
            assert_eq!(back.series[0].fill, c.series[0].fill, "{kind:?}");
        }
    }

    #[test]
    fn a_hidden_value_axis_and_vietnamese_labels_are_kept() {
        for kind in [ChartType::Column, ChartType::Line, ChartType::Pie, ChartType::Scatter, ChartType::Radar, ChartType::Stock] {
            let mut c = Chart::sample(kind);
            c.lang = Some("vi-VN".into());
            c.y_format = Some("#,##0.0".into());
            c.y_hidden = kind == ChartType::Column;
            let back = saved(&c);
            assert_eq!(back.data_label(&back.series[0], 1234.5), "1.234,5", "{kind:?}");
            assert_eq!(back.y_hidden, c.y_hidden, "{kind:?}");
        }
    }
}
