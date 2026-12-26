//! NexusOffice: what `craft-drawingml` leaves out of the newer chart parts (waterfall, funnel and
//! the others of [MS-ODRAWXML] §2.24.3, `cx:chartSpace`), read and written: the number format of
//! the values and of the value axis, its bounds, titles, gridlines and whether it is hidden, and
//! the colours of the series and of single points. The part has no place for the chart's language;
//! a Vietnamese one is told by the locale its number formats name (`[$-42A]`, vi-VN).

use craft_drawingml::chart as cd;
use craft_drawingml::ns::NS_A;
use craft_xml::{El, Local, Node, Writer, value};
use deckcraft_model::chart::{Chart, ChartType, DataRefs, Series};
use deckcraft_model::style::Fill;

const VIETNAMESE: &str = "[$-42A]";

/// Most points whose own colour is kept.
const MAX_POINTS: usize = 1000;

fn is_vietnamese(c: &Chart) -> bool {
    c.lang.as_deref().is_some_and(|l| l.to_ascii_lowercase().starts_with("vi"))
}

/// Whether the chart has something the library would lose.
fn lacks(c: &Chart) -> bool {
    c.lang.is_some()
        || c.y_format.is_some()
        || c.y_min.is_some()
        || c.y_max.is_some()
        || c.y_major.is_some()
        || c.y_hidden
        || c.minor_gridlines
        || !c.gridlines && has_value_axis(c.kind)
        || c.axis_titles != (None, None)
        || c.series.iter().any(|s| s.fill.is_some() || !s.point_fills.is_empty())
}

fn has_value_axis(k: ChartType) -> bool {
    matches!(k, ChartType::Waterfall | ChartType::Histogram | ChartType::Pareto | ChartType::BoxWhisker)
}

/// Completes `out`, the chart `c` on its way to the writer. `read` is how a part is read, to tell a
/// chart that is as its file has it: that part goes back as it is, with its workbook. Any other
/// gets the workbook its data is edited in.
pub(crate) fn complete(c: &Chart, out: &mut cd::Chart, read: impl Fn(cd::Chart) -> Chart) {
    if c.verbatim {
        return;
    }
    if let Some(mut same) = out.raw.as_ref().and_then(|raw| cd::chartex::read_chartex_xml(raw.as_bytes())) {
        same.kept = out.kept.clone();
        if read(same.clone()) == *c {
            *out = same;
            return;
        }
    }
    let book = crate::nexus_workbook::make(c);
    if book.is_none() && !lacks(c) {
        return;
    }
    let Ok(mut root) = craft_drawingml::xmlx::parse(&cd::write::build_chartex(out)) else { return };
    if finish(c, &mut root).is_none() || book.as_ref().is_some_and(|b| link(b, &mut root).is_none()) {
        return;
    }
    // Read back, the library finds the chart to be the one its XML says, and writes that XML. It
    // reads so many points only: a longer chart is left to the library.
    let whole = |done: &cd::Chart| {
        done.categories.len() == c.categories.len() && done.series.iter().zip(&c.series).all(|(a, b)| a.values.len() == b.values.len())
    };
    if let Some(done) = cd::chartex::read_chartex_xml(root.to_xml().as_bytes()).filter(whole) {
        *out = done;
        out.kept = book.map(|b| b.kept).unwrap_or_default();
    }
}

/// Points the data at the cells of the workbook that hold it.
fn link(book: &crate::nexus_workbook::Made, root: &mut El) -> Option<()> {
    let formula = |f: &Option<String>| {
        let e = El::new("cx:f").with_text(f.as_deref()?);
        Some(Node::El(if book.across { e.with_attr("dir", "row") } else { e }))
    };
    let all = root.child_mut(Local("chartData"))?;
    for (data, refs) in all.elements_mut().filter(|e| e.local() == "data").zip(&book.refs) {
        for dim in data.elements_mut() {
            let f = if dim.attr_local("type") == Some("cat") { &refs.categories } else { &refs.values };
            dim.children.splice(0..0, formula(f));
        }
    }
    let external = El::new("cx:externalData").with_attr("r:id", crate::nexus_workbook::REL_ID).with_attr("cx:autoUpdate", 0);
    all.children.insert(0, Node::El(external));
    let region = root.child_mut(Local("chart"))?.child_mut(Local("plotArea"))?.child_mut(Local("plotAreaRegion"))?;
    for (s, refs) in region.elements_mut().filter(|e| e.local() == "series").zip(&book.refs) {
        let Some(tx) = s.child_mut(Local("tx")).and_then(|t| t.child_mut(Local("txData"))) else { continue };
        tx.children.splice(0..0, refs.name.as_deref().map(|f| Node::El(El::new("cx:f").with_text(f))));
    }
    Some(())
}

/// The series the part shows, in order.
fn shown_series(root: &El) -> impl Iterator<Item = &El> {
    let region = root.child(Local("chart")).and_then(|c| c.child(Local("plotArea"))).and_then(|p| p.child(Local("plotAreaRegion")));
    region
        .into_iter()
        .flat_map(|r| r.children(Local("series")))
        .filter(|s| s.attr_local("layoutId") != Some("paretoLine") && s.attr_local("hidden").and_then(value::to_bool) != Some(true))
}

/// The formulas each series' data comes from.
fn refs(root: &El) -> Vec<DataRefs> {
    let text = |e: &El| e.child(Local("f")).map(|f| f.text().trim().to_owned()).filter(|f| !f.is_empty() && f.len() <= 8192);
    let of = |s: &El| {
        let id = s.child_attr(Local("dataId"), "val").unwrap_or("0");
        let data = root.child(Local("chartData")).and_then(|d| d.children(Local("data")).find(|d| d.attr_local("id").unwrap_or("0") == id));
        let dim = |cat: bool| data?.elements().find(|e| (e.attr_local("type") == Some("cat")) == cat && e.local().ends_with("Dim")).and_then(text);
        let name = s.child(Local("tx")).and_then(|t| t.child(Local("txData"))).and_then(text);
        DataRefs { name, categories: dim(true), values: dim(false), sizes: None }
    };
    let all: Vec<DataRefs> = shown_series(root).take(1000).map(of).collect();
    if all.iter().all(|r| *r == DataRefs::default()) { vec![] } else { all }
}

/// The format of a series' values, with the locale of a Vietnamese chart.
fn code(c: &Chart, s: &Series) -> Option<String> {
    let own = s.number_format.as_deref().or(c.y_format.as_deref()).filter(|f| !f.is_empty());
    localized(c, own)
}

fn localized(c: &Chart, format: Option<&str>) -> Option<String> {
    match (format, is_vietnamese(c)) {
        (Some(f), false) => Some(f.to_owned()),
        // Each section on its own: the locale stands at the front of the first.
        (f, true) => Some(format!("{VIETNAMESE}{}", f.unwrap_or("General"))),
        (None, false) => None,
    }
}

/// The colour elements `f` is written with, in a `cx:spPr`.
fn look(f: &Fill) -> Option<El> {
    let Fill::Solid { color } = f else { return None };
    let mut w = Writer::document();
    w.tag("cx:spPr").attr("xmlns:cx", cd::write::NS_CX).attr("xmlns:a", NS_A).open();
    craft_drawingml::write::solid(&mut w, &crate::convert::color_ref_to(color));
    w.close();
    let mut e = craft_drawingml::xmlx::parse(&w.into_bytes()).ok()?;
    e.remove_attr("xmlns:cx");
    e.remove_attr("xmlns:a");
    Some(e)
}

fn at(e: &El, name: &str) -> Option<usize> {
    e.children.iter().position(|n| matches!(n, Node::El(e) if e.local() == name))
}

fn finish(c: &Chart, root: &mut El) -> Option<()> {
    for (data, s) in root.child_mut(Local("chartData"))?.elements_mut().filter(|e| e.local() == "data").zip(&c.series) {
        let level = data.child_mut(Local("numDim")).and_then(|d| d.child_mut(Local("lvl")));
        if let (Some(level), Some(code)) = (level, code(c, s)) {
            level.set_attr("formatCode", code);
        }
    }
    let plot = root.child_mut(Local("chart"))?.child_mut(Local("plotArea"))?;
    for (e, s) in plot.child_mut(Local("plotAreaRegion"))?.elements_mut().filter(|e| e.local() == "series").zip(&c.series) {
        // Behind the name: the series' own look, then its points'.
        let mut own: Vec<Node> = s.fill.iter().filter_map(look).map(Node::El).collect();
        for (i, f) in s.point_fills.iter().take(MAX_POINTS) {
            if let Some(l) = look(f) {
                own.push(Node::El(El::new("cx:dataPt").with_attr("idx", i).with_child(l)));
            }
        }
        let i = at(e, "tx").map_or(0, |i| i + 1);
        e.children.splice(i..i, own);
    }
    for axis in plot.elements_mut().filter(|e| e.local() == "axis") {
        if axis.child(Local("catScaling")).is_some() {
            title(axis, c.axis_titles.0.as_deref());
        } else if axis.attr_local("id") == Some("1") {
            value_axis(c, axis);
        }
    }
    Some(())
}

/// Puts a title behind the axis' scaling.
fn title(axis: &mut El, text: Option<&str>) {
    let Some(text) = text else { return };
    let v = El::new("cx:v").with_text(text);
    let title = El::new("cx:title").with_child(El::new("cx:tx").with_child(El::new("cx:txData").with_child(v)));
    axis.children.insert(1.min(axis.children.len()), Node::El(title));
}

fn value_axis(c: &Chart, axis: &mut El) {
    if let Some(s) = axis.child_mut(Local("valScaling")) {
        for (name, v) in [("max", c.y_max), ("min", c.y_min), ("majorUnit", c.y_major)] {
            if let Some(v) = v.filter(|v| v.is_finite()) {
                s.set_attr(name, v);
            }
        }
    }
    if c.minor_gridlines
        && let Some(i) = at(axis, "tickLabels")
    {
        axis.children.insert(i, Node::El(El::new("cx:minorGridlines")));
    }
    if let Some(f) = c.y_format.as_deref().filter(|f| !f.is_empty()).and_then(|f| localized(c, Some(f))) {
        axis.children.push(Node::El(El::new("cx:numFmt").with_attr("formatCode", f).with_attr("sourceLinked", 0)));
    }
    if c.y_hidden {
        axis.set_attr("hidden", 1);
    }
    title(axis, c.axis_titles.1.as_deref());
}

/// The format without the Vietnamese locale, and whether it had it.
fn plain(format: &str) -> (&str, bool) {
    match format.strip_prefix(VIETNAMESE).or_else(|| format.strip_prefix("[$-42a]")) {
        Some(rest) => (rest, true),
        None => (format, false),
    }
}

fn color_of(e: &El) -> Option<Fill> {
    let color = craft_drawingml::read::color(e.child(Local("spPr"))?.child(Local("solidFill"))?)?;
    Some(Fill::Solid { color: crate::convert::color_ref_from(color) })
}

/// Reads into `c` what the part `raw` says that the library doesn't read.
pub(crate) fn read(raw: &str, c: &mut Chart) {
    let Ok(mut root) = craft_drawingml::xmlx::parse(raw.as_bytes()) else { return };
    craft_drawingml::xmlx::resolve_mc(&mut root);
    let mut vietnamese = false;
    for s in &mut c.series {
        if let Some(f) = &mut s.number_format {
            let (rest, vi) = plain(f);
            vietnamese |= vi;
            *f = rest.to_owned();
        }
    }
    c.data_refs = refs(&root);
    let Some(plot) = root.child(Local("chart")).and_then(|c| c.child(Local("plotArea"))) else { return };
    for (e, s) in shown_series(&root).zip(&mut c.series) {
        s.fill = color_of(e);
        s.point_fills = e
            .children(Local("dataPt"))
            .take(MAX_POINTS)
            .filter_map(|p| Some((p.attr_local("idx").and_then(value::to_u32_lossy)? as usize, color_of(p)?)))
            .collect();
    }
    let words = |a: &El| a.child(Local("title")).and_then(cd::read::rich_text).filter(|t| !t.is_empty());
    if let Some(a) = plot.children(Local("axis")).find(|a| a.child(Local("catScaling")).is_some()) {
        c.axis_titles.0 = words(a);
    }
    if has_value_axis(c.kind)
        && let Some(a) = plot.children(Local("axis")).find(|a| a.child(Local("valScaling")).is_some())
    {
        // "auto" is no number: automatic.
        let number = |k: &str| a.child(Local("valScaling"))?.attr_local(k)?.parse::<f64>().ok().filter(|v| v.is_finite());
        (c.y_min, c.y_max, c.y_major) = (number("min"), number("max"), number("majorUnit"));
        c.axis_titles.1 = words(a);
        c.gridlines = a.child(Local("majorGridlines")).is_some();
        c.minor_gridlines = a.child(Local("minorGridlines")).is_some();
        c.y_hidden = a.attr_local("hidden").and_then(value::to_bool) == Some(true) || a.child(Local("tickLabels")).is_none();
        let format = a.child(Local("numFmt")).filter(|n| n.attr_local("sourceLinked").and_then(value::to_bool) != Some(true));
        c.y_format = format.and_then(|n| n.attr_local("formatCode")).filter(|f| !f.is_empty()).map(|f| {
            let (rest, vi) = plain(f);
            vietnamese |= vi;
            rest.to_owned()
        });
    }
    if vietnamese {
        c.lang = Some("vi-VN".into());
    }
}
