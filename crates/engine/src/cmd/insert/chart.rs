use super::{
    Chart, ChartType, Result, RunKind, Session, Shape, ShapeKind, Value, Xfrm, add_shape, bad, bool_param, color_value, edit_shapes, json,
    nexus_chart, rect_param, str_param,
};

pub fn chart_type(name: &str) -> ChartType {
    match name.to_ascii_lowercase().replace(['-', '_', ' '], "").as_str() {
        "bar" | "clusteredbar" => ChartType::Bar,
        "stackedbar" => ChartType::StackedBar,
        "percentbar" => ChartType::PercentBar,
        "line" => ChartType::Line,
        "linemarkers" | "linewithmarkers" => ChartType::LineMarkers,
        "stackedline" => ChartType::StackedLine,
        "area" => ChartType::Area,
        "stackedarea" => ChartType::StackedArea,
        "pie" => ChartType::Pie,
        "doughnut" | "donut" => ChartType::Doughnut,
        "scatter" | "xy" => ChartType::Scatter,
        "bubble" => ChartType::Bubble,
        "radar" => ChartType::Radar,
        "filledradar" => ChartType::FilledRadar,
        "stackedcolumn" => ChartType::StackedColumn,
        "percentcolumn" => ChartType::PercentColumn,
        "waterfall" => ChartType::Waterfall,
        "funnel" => ChartType::Funnel,
        "histogram" => ChartType::Histogram,
        "pareto" => ChartType::Pareto,
        "treemap" => ChartType::Treemap,
        "sunburst" => ChartType::Sunburst,
        "boxwhisker" | "box" => ChartType::BoxWhisker,
        "stock" => ChartType::Stock,
        "surface" => ChartType::Surface,
        "combo" => ChartType::Combo,
        _ => ChartType::Column,
    }
}

pub(super) fn chart(s: &mut Session, p: &Value) -> Result<Value> {
    let kind = chart_type(str_param(p, "type").unwrap_or("column"));
    let mut c = Chart::sample(kind);
    // The sample's series names in the user's language ("Series 1" → "Chuỗi 1"); names the
    // caller gives in `series` win.
    if let Some(word) = str_param(p, "seriesName").map(str::trim).filter(|w| !w.is_empty()) {
        for (i, sr) in c.series.iter_mut().enumerate() {
            if sr.name == format!("Series {}", i + 1) {
                sr.name = format!("{word} {}", i + 1);
            }
        }
    }
    if let Some(cats) = p.get("categories").and_then(Value::as_array) {
        c.categories = cats.iter().map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string())).collect();
    }
    if let Some(series) = p.get("series").and_then(Value::as_array) {
        c.series = series
            .iter()
            .map(|sv| deckcraft_model::chart::Series {
                name: sv.get("name").and_then(Value::as_str).unwrap_or("Series").to_string(),
                values: sv.get("values").and_then(Value::as_array).map(|a| a.iter().map(Value::as_f64).collect()).unwrap_or_default(),
                ..Default::default()
            })
            .collect();
    }
    if let Some(t) = p.get("title") {
        c.title = t.as_str().map(String::from);
    }
    // NexusOffice: a combo chart's line has an axis of its own; numbers in the chart's language.
    if kind == ChartType::Combo {
        nexus_chart::start_combo(&mut c);
    }
    c.lang = str_param(p, "language").map(String::from);
    if kind == ChartType::Waterfall && p.get("categories").is_none() && p.get("series").is_none() {
        nexus_chart::start_waterfall(&mut c);
    }
    if kind == ChartType::Funnel {
        c.data_labels = true;
        if p.get("categories").is_none() && p.get("series").is_none() {
            nexus_chart::start_funnel(&mut c);
        }
    }
    let free = nexus_chart::unchosen_formats(&c);
    nexus_chart::dress(&mut c, &free);
    let size = s.doc()?.doc.slide_size;
    let rect = rect_param(p, "rect").unwrap_or(Xfrm::new(size.width * 0.15, size.height * 0.15, size.width * 0.7, size.height * 0.7));
    let id = add_shape(s, "insert.chart", Shape { xfrm: Some(rect), kind: ShapeKind::Chart(Box::new(c)), ..Default::default() }, true)?;
    Ok(json!({"id": id}))
}

#[allow(dead_code)]
fn _kinds() -> RunKind {
    RunKind::Text
}

pub(super) fn with_chart(s: &mut Session, p: &Value, cmd: &str, f: impl Fn(&mut Chart) -> Result<()>) -> Result<Value> {
    edit_shapes(s, p, cmd, |sh| match &mut sh.kind {
        ShapeKind::Chart(c) => f(c),
        _ => Err(bad(cmd, "not a chart")),
    })
}

pub(super) fn chart_type_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let k = chart_type(str_param(p, "type").unwrap_or("column"));
    with_chart(s, p, "chart.type", |c| {
        let free = nexus_chart::unchosen_formats(c);
        if k == ChartType::Combo && c.kind != k && c.series.iter().all(|s| s.kind.is_none()) {
            nexus_chart::start_combo(c);
        }
        if c.kind != k && nexus_chart::role_fills(c).is_some() {
            nexus_chart::repaint(c, Some(Default::default()));
        }
        if k == ChartType::Funnel && c.kind != k {
            c.data_labels = true;
        }
        c.kind = k;
        let roles = nexus_chart::role_fills(c);
        nexus_chart::repaint(c, roles);
        nexus_chart::dress(c, &free);
        c.vary_colors =
            matches!(k, ChartType::Pie | ChartType::Doughnut | ChartType::Funnel | ChartType::Treemap | ChartType::Sunburst | ChartType::Waterfall)
                || c.series.len() == 1 && c.vary_colors;
        if matches!(k, ChartType::Waterfall | ChartType::Histogram | ChartType::Pareto | ChartType::BoxWhisker) {
            c.gridlines = true;
        }
        c.raw = None;
        Ok(())
    })
}

pub(super) fn chart_data(s: &mut Session, p: &Value) -> Result<Value> {
    let cats: Option<Vec<String>> = p
        .get("categories")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string())).collect());
    let series: Option<Vec<deckcraft_model::chart::Series>> = p.get("series").and_then(Value::as_array).map(|a| {
        a.iter()
            .map(|sv| deckcraft_model::chart::Series {
                name: sv.get("name").and_then(Value::as_str).unwrap_or("Series").to_string(),
                values: sv.get("values").and_then(Value::as_array).map(|v| v.iter().map(Value::as_f64).collect()).unwrap_or_default(),
                ..Default::default()
            })
            .collect()
    });
    let levels: Option<Vec<Vec<String>>> = p.get("levels").and_then(Value::as_array).map(|a| {
        a.iter()
            .take(deckcraft_model::chart::MAX_LEVELS)
            .map(|l| {
                l.as_array().map(|v| v.iter().map(|x| x.as_str().map(String::from).unwrap_or_else(|| x.to_string())).collect()).unwrap_or_default()
            })
            .collect()
    });
    let subtotals: Option<Vec<usize>> =
        p.get("subtotals").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).map(|i| i as usize).collect());
    with_chart(s, p, "chart.data", |c| {
        let free = nexus_chart::unchosen_formats(c);
        let roles = nexus_chart::role_fills(c);
        if let Some(cs) = &cats {
            c.categories = cs.clone();
        }
        if let Some(l) = &levels {
            c.category_levels = l.clone();
        }
        if let Some(se) = &series {
            // Keep series formatting by position.
            let old = std::mem::take(&mut c.series);
            c.series = se
                .iter()
                .enumerate()
                .map(|(i, n)| {
                    let mut x = old.get(i).cloned().unwrap_or_default();
                    x.name = n.name.clone();
                    x.values = n.values.clone();
                    x
                })
                .collect();
        }
        if c.lang.is_none() {
            c.lang = str_param(p, "language").map(String::from);
        }
        apply_subtotals_and_bars(c, &Value::Null, subtotals.as_deref());
        nexus_chart::repaint(c, roles);
        nexus_chart::dress(c, &free);
        c.raw = None;
        Ok(())
    })
}

fn apply_bin_options(c: &mut deckcraft_model::chart::Chart, bin_count: Option<Option<u32>>, bin_size: Option<Option<f64>>) {
    if let Some(n) = bin_count {
        c.bin_count = n;
        if n.is_some() {
            c.bin_size = None;
        }
    }
    if let Some(w) = bin_size {
        c.bin_size = w;
        if w.is_some() {
            c.bin_count = None;
        }
    }
}

fn apply_subtotals_and_bars(c: &mut deckcraft_model::chart::Chart, p: &Value, subtotals: Option<&[usize]>) {
    if let Some(t) = subtotals {
        let n = c.series.first().map_or(0, |s| s.values.len());
        let mut t: Vec<usize> = t.iter().copied().filter(|i| *i < n).collect();
        t.sort_unstable();
        t.dedup();
        c.subtotals = t;
    }
    if let Some(b) = p.get("upDownBars").and_then(Value::as_bool) {
        c.up_down_bars = b;
        c.raw = None;
    }
    if let Some(q) = p.get("quartiles").and_then(Value::as_str) {
        c.inclusive_quartiles = q.eq_ignore_ascii_case("inclusive");
        c.raw = None;
    }
}

/// NexusOffice: Format Axis for the value axis. Each bound is a number, or null for automatic;
/// a key left out keeps what the chart has.
#[derive(Default)]
struct AxisOptions {
    min: Option<Option<f64>>,
    max: Option<Option<f64>>,
    major: Option<Option<f64>>,
    log_base: Option<Option<f64>>,
    format: Option<Option<String>>,
    reverse_categories: Option<bool>,
}

impl AxisOptions {
    /// NexusOffice: [`apply`](Self::apply) for a combo chart's secondary axis.
    fn apply_second(&self, c: &mut Chart) -> Result<()> {
        if self.log_base.is_some() || self.reverse_categories.is_some() {
            return Err(bad("chart.options", "`axis2` takes min, max, major and format"));
        }
        if let (Some(lo), Some(hi)) = (self.min.unwrap_or(c.y2_min), self.max.unwrap_or(c.y2_max))
            && lo >= hi
        {
            return Err(bad("chart.options", "the axis minimum must be below its maximum"));
        }
        c.y2_min = self.min.unwrap_or(c.y2_min);
        c.y2_max = self.max.unwrap_or(c.y2_max);
        c.y2_major = self.major.unwrap_or(c.y2_major);
        if let Some(v) = &self.format {
            c.y2_format = v.clone();
            labels_follow(c, true);
        }
        Ok(())
    }

    /// Sets what was named; refused (the chart unchanged) when the bounds it ends with cross.
    fn apply(&self, c: &mut Chart) -> Result<()> {
        if let (Some(lo), Some(hi)) = (self.min.unwrap_or(c.y_min), self.max.unwrap_or(c.y_max))
            && lo >= hi
        {
            return Err(bad("chart.options", "the axis minimum must be below its maximum"));
        }
        if let Some(v) = self.min {
            c.y_min = v;
        }
        if let Some(v) = self.max {
            c.y_max = v;
        }
        if let Some(v) = self.major {
            c.y_major = v;
        }
        if let Some(v) = self.log_base {
            c.y_log_base = v;
        }
        if let Some(v) = &self.format {
            c.y_format = v.clone();
            labels_follow(c, false);
        }
        if let Some(v) = self.reverse_categories {
            c.cat_reversed = v;
        }
        Ok(())
    }
}

/// Labels nobody chose a format for take the one the axis has just been given.
fn labels_follow(c: &mut Chart, secondary: bool) {
    let combo = c.kind == ChartType::Combo;
    for s in &mut c.series {
        if (combo && s.secondary_axis) == secondary && nexus_chart::label_unchosen(s) {
            s.number_format = None;
        }
    }
}

fn axis_number(a: &Value, key: &str, what: &str) -> Result<Option<Option<f64>>> {
    match a.get(key) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(v) => match v.as_f64().filter(|n| n.is_finite()) {
            Some(n) => Ok(Some(Some(n))),
            None => Err(bad("chart.options", format!("`axis.{key}` ({what}) is a number, or null for automatic"))),
        },
    }
}

fn axis_options(a: &Value) -> Result<AxisOptions> {
    if !a.is_object() {
        return Err(bad("chart.options", "`axis` is an object: {min?, max?, major?, logBase?, format?, reverseCategories?}"));
    }
    let o = AxisOptions {
        min: axis_number(a, "min", "the lowest value")?,
        max: axis_number(a, "max", "the highest value")?,
        major: axis_number(a, "major", "the major unit")?,
        log_base: axis_number(a, "logBase", "the logarithm base")?,
        format: match a.get("format") {
            None => None,
            Some(Value::Null) => Some(None),
            Some(Value::String(f)) if f.trim().is_empty() => Some(None),
            Some(Value::String(f)) if f.chars().count() <= 255 => Some(Some(f.clone())),
            Some(_) => return Err(bad("chart.options", "`axis.format` is a number format of up to 255 characters, or null")),
        },
        reverse_categories: match a.get("reverseCategories") {
            None => None,
            Some(v) => Some(v.as_bool().ok_or_else(|| bad("chart.options", "`axis.reverseCategories` is true or false"))?),
        },
    };
    if o.major.flatten().is_some_and(|m| m <= 0.0) {
        return Err(bad("chart.options", "the major unit must be above 0"));
    }
    if o.log_base.flatten().is_some_and(|b| !(2.0..=1000.0).contains(&b)) {
        return Err(bad("chart.options", "the logarithm base is from 2 to 1000"));
    }
    Ok(o)
}

pub(super) fn chart_options(s: &mut Session, p: &Value) -> Result<Value> {
    // Histogram bins: a count or a width (setting one clears the other; null for automatic).
    let bin_count = p.get("binCount").map(|v| v.as_u64().map(|n| n.clamp(1, deckcraft_model::chart::MAX_BINS as u64) as u32));
    let bin_size = p.get("binSize").map(|v| v.as_f64().filter(|w| w.is_finite() && *w > 0.0));
    if p.get("binSize").is_some_and(|v| !v.is_null()) && bin_size.flatten().is_none() {
        return Err(bad("chart.options", "binSize must be a positive number"));
    }
    // Waterfall total points.
    let subtotals: Option<Vec<usize>> =
        p.get("subtotals").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).map(|i| i as usize).collect());
    // Colour of the chart's text (title, axes, legend, data labels); null goes back to PowerPoint's
    // default (tx1 at lumMod 65 % / lumOff 35 %).
    let text_color = match p.get("textColor") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(v) => {
            Some(Some(color_value(v).ok_or_else(|| bad("chart.options", "`textColor` is a colour: #RRGGBB, accent1…accent6, tx1…, or null"))?))
        }
    };
    let axis = p.get("axis").map(axis_options).transpose()?;
    let axis2 = p.get("axis2").map(axis_options).transpose()?;
    with_chart(s, p, "chart.options", |c| {
        if let Some(a) = &axis {
            a.apply(c)?;
        }
        if let Some(a) = &axis2 {
            a.apply_second(c)?;
        }
        if [&axis, &axis2].into_iter().flatten().any(|a| a.format == Some(None)) {
            // A format taken away leaves the chart's own.
            let free = nexus_chart::unchosen_formats(c);
            nexus_chart::dress(c, &free);
        }
        if let Some(t) = &text_color {
            c.text_color = t.clone();
            c.legend_entries.iter_mut().for_each(|e| e.color = None);
        }
        apply_bin_options(c, bin_count, bin_size);
        let roles = nexus_chart::role_fills(c);
        apply_subtotals_and_bars(c, p, subtotals.as_deref());
        nexus_chart::repaint(c, roles);
        if bin_count.is_some() || bin_size.is_some() || subtotals.is_some() {
            c.raw = None;
        }
        if let Some(t) = p.get("title") {
            c.title = t.as_str().map(String::from);
        }
        if let Some(l) = p.get("legend") {
            c.legend = l.as_str().map(String::from);
        }
        if let Some(v) = bool_param(p, "dataLabels") {
            c.data_labels = v;
            // A series' own setting would otherwise keep overriding the chart-wide switch.
            for series in &mut c.series {
                series.data_labels = None;
            }
        }
        if let Some(v) = bool_param(p, "gridlines") {
            c.gridlines = v;
        }
        if let Some(v) = bool_param(p, "minorGridlines") {
            c.minor_gridlines = v;
        }
        // NexusOffice: Add Chart Element › Axes and Axis Titles.
        if let Some(v) = bool_param(p, "valueAxis") {
            c.y_hidden = !v;
        }
        if let Some(t) = p.get("axisTitles") {
            if let Some(v) = t.get("category") {
                c.axis_titles.0 = v.as_str().map(String::from);
            }
            if let Some(v) = t.get("value") {
                c.axis_titles.1 = v.as_str().map(String::from);
            }
        }
        if let Some(v) = str_param(p, "palette") {
            c.palette = v.to_string();
        }
        c.raw = None;
        Ok(())
    })
}

#[cfg(test)]
pub(super) mod tests_support {
    use super::*;

    pub fn deck() -> Session {
        let mut s = Session::with_new();
        s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
        s
    }

    /// The selected chart.
    pub fn chart_of(s: &Session) -> Chart {
        s.active()
            .unwrap()
            .selected_shapes()
            .into_iter()
            .find_map(|x| if let ShapeKind::Chart(c) = &x.kind { Some((**c).clone()) } else { None })
            .unwrap()
    }
}
