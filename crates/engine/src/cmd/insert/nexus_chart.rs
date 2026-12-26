//! NexusOffice: one series of a chart at a time (its type and axis in a combo chart, its colour,
//! labels and number format), and numbers shown the Vietnamese way.

use deckcraft_model::chart::{Chart, ChartType, Series};
use deckcraft_model::{Fill, Line};
use serde_json::Value;

use super::chart::with_chart;
use crate::cmd::{bad, color_value, str_param};
use crate::{Result, Session};

const ID: &str = "chart.series";

/// The types a combo chart's series can have.
pub const COMBO_TYPES: [ChartType; 5] = [ChartType::Column, ChartType::StackedColumn, ChartType::Line, ChartType::LineMarkers, ChartType::Area];

/// The formats [`dress`] gives by itself, by how many decimals the data has.
const AUTO: [&str; 3] = ["#,##0", "#,##0.0", "#,##0.00"];

/// The format that shows every value with its decimals (two at most) and groups thousands.
fn format_for(values: impl Iterator<Item = f64>) -> &'static str {
    let mut decimals = 0;
    for v in values.filter(|v| v.is_finite()) {
        let off = |d: i32| {
            let scaled = v * 10f64.powi(d);
            (scaled - scaled.round()).abs() > 1e-6 * scaled.abs().max(1.0)
        };
        decimals = decimals.max(if !off(0) {
            0
        } else if !off(1) {
            1
        } else {
            2
        });
    }
    AUTO.get(decimals).copied().unwrap_or("#,##0.00")
}

/// The format a value axis has by itself: its steps are round, with decimals only where a step has
/// them, and thousands are grouped.
fn axis_format(c: &Chart, secondary: bool) -> &'static str {
    let on_it = c.series.iter().filter(|s| c.on_secondary(s) == secondary);
    let largest = on_it.flat_map(|s| s.values.iter().flatten()).fold(0.0_f64, |m, v| m.max(v.abs()));
    if largest >= 1000.0 { AUTO[0] } else { "General" }
}

/// Whether nobody chose the format: there is none, or it is the one given by itself.
fn unchosen(format: Option<&str>, own: &str) -> bool {
    format.is_none_or(|f| f.is_empty() || f.eq_ignore_ascii_case("general") || f == own)
}

/// Whether nobody chose the format of a series' labels.
pub(super) fn label_unchosen(s: &Series) -> bool {
    unchosen(s.number_format.as_deref(), format_for(s.values.iter().flatten().copied()))
}

/// Which formats nobody chose: the value axes' and each series'. Asked before the data changes,
/// after which a format given by itself couldn't be told from a chosen one.
pub(super) struct Unchosen {
    axes: [bool; 2],
    labels: Vec<bool>,
}

pub(super) fn unchosen_formats(c: &Chart) -> Unchosen {
    Unchosen {
        axes: [unchosen(c.y_format.as_deref(), axis_format(c, false)), unchosen(c.y2_format.as_deref(), axis_format(c, true))],
        labels: c.series.iter().map(label_unchosen).collect(),
    }
}

/// Shows a Vietnamese chart's numbers with their thousands grouped ("1.500.000", "4,2"), on the
/// axes and in the labels, where no format was chosen. Other charts are left alone.
pub(super) fn dress(c: &mut Chart, free: &Unchosen) {
    if !c.lang.as_deref().is_some_and(|l| l.to_ascii_lowercase().starts_with("vi")) {
        return;
    }
    let [first, second] = free.axes;
    // A 100 % chart's axis counts in percent by itself.
    if first && !c.kind.percent() {
        c.y_format = Some(axis_format(c, false).to_owned());
    }
    if second {
        c.y2_format = Some(axis_format(c, true).to_owned());
    }
    let combo = c.kind == ChartType::Combo;
    for (i, s) in c.series.iter_mut().enumerate() {
        if free.labels.get(i).copied().unwrap_or(true) {
            // Labels follow a format chosen for their axis, else show their data's decimals.
            let axis = if combo && s.secondary_axis { second } else { first };
            s.number_format = axis.then(|| format_for(s.values.iter().flatten().copied()).to_owned());
        }
    }
}

/// A combo chart starts as columns with its last series as a line on an axis of its own.
pub(super) fn start_combo(c: &mut Chart) {
    let last = c.series.len().saturating_sub(1);
    for (i, s) in c.series.iter_mut().enumerate() {
        let line = i == last && last > 0;
        s.kind = Some(if line { ChartType::Line } else { ChartType::Column });
        s.secondary_axis = line;
        // Its numbers are the ones the columns' axis doesn't show.
        s.data_labels = line.then_some(true);
    }
}

/// A new waterfall: an opening value, what came in and went out, and the closing total.
pub(super) fn start_waterfall(c: &mut Chart) {
    let vi = c.lang.as_deref().is_some_and(|l| l.to_ascii_lowercase().starts_with("vi"));
    let names = if vi { ["Đầu kỳ", "Thu", "Chi", "Cuối kỳ"] } else { ["Opening", "Income", "Spending", "Closing"] };
    c.categories = names.map(String::from).to_vec();
    if let Some(s) = c.series.first_mut() {
        s.values = [120.0, 45.0, -30.0, 135.0].map(Some).to_vec();
    }
    c.subtotals = vec![0, 3];
    repaint(c, Some([None, None, Some(total_fill())]));
}

/// A new funnel: the stages of a sale, each smaller than the one before, with their numbers.
pub(super) fn start_funnel(c: &mut Chart) {
    let vi = c.lang.as_deref().is_some_and(|l| l.to_ascii_lowercase().starts_with("vi"));
    let names = if vi { ["Tiếp cận", "Quan tâm", "Báo giá", "Ký hợp đồng"] } else { ["Leads", "Interested", "Quotes", "Contracts"] };
    c.categories = names.map(String::from).to_vec();
    if let Some(s) = c.series.first_mut() {
        s.values = [500.0, 320.0, 150.0, 60.0].map(Some).to_vec();
    }
}

/// The names of a waterfall's kinds of bars, as [`Chart::waterfall_roles`] numbers them.
const ROLES: [&str; 3] = ["increase", "decrease", "total"];

/// Totals are grey unless chosen otherwise: neither an increase nor a decrease.
fn total_fill() -> Fill {
    Fill::Solid { color: deckcraft_model::ColorRef::rgb(deckcraft_color::Rgba::rgb(0x7F, 0x7F, 0x7F)) }
}

/// The colours of a waterfall's increases, decreases and totals, when every bar of a kind has the
/// kind's; `None` when bars were coloured one by one, or it is no waterfall.
pub(super) fn role_fills(c: &Chart) -> Option<[Option<Fill>; 3]> {
    if c.kind != ChartType::Waterfall {
        return None;
    }
    let points = &c.series.first()?.point_fills;
    let mut fills: [Option<Option<Fill>>; 3] = Default::default();
    for (i, role) in c.waterfall_roles().into_iter().enumerate() {
        let own = points.iter().find(|(k, _)| *k == i).map(|(_, f)| f.clone());
        let slot = fills.get_mut(role)?;
        match slot {
            Some(f) if *f != own => return None,
            _ => *slot = Some(own),
        }
    }
    let [up, down, total] = fills;
    // Without a total there is no telling: the first one will be grey.
    Some([up.flatten(), down.flatten(), total.unwrap_or_else(|| Some(total_fill()))])
}

/// Gives each bar of a waterfall its kind's colour again, after the bars changed.
pub(super) fn repaint(c: &mut Chart, fills: Option<[Option<Fill>; 3]>) {
    let Some(fills) = fills else { return };
    let roles = c.waterfall_roles();
    if let Some(s) = c.series.first_mut() {
        s.point_fills = roles.into_iter().enumerate().filter_map(|(i, r)| Some((i, fills.get(r)?.clone()?))).collect();
    }
}

/// The colour of one kind of a waterfall's bars.
fn paint_role(c: &mut Chart, role: usize, color: Option<deckcraft_model::ColorRef>) -> Result<()> {
    if c.kind != ChartType::Waterfall {
        return Err(bad(ID, "only a waterfall chart has increases, decreases and totals"));
    }
    let mut fills = role_fills(c).unwrap_or_default();
    if let Some(f) = fills.get_mut(role) {
        *f = color.map(|color| Fill::Solid { color });
    }
    repaint(c, Some(fills));
    Ok(())
}

fn is_line(k: ChartType) -> bool {
    matches!(k, ChartType::Line | ChartType::LineMarkers | ChartType::StackedLine | ChartType::Scatter | ChartType::Radar)
}

/// Whether a combo chart's axes can be told apart again in a saved file: something stands on the
/// primary axis, and the series aren't all of one type.
fn axes_hold(c: &Chart) -> Result<()> {
    if !c.series.iter().any(|s| c.on_secondary(s)) {
        return Ok(());
    }
    if c.series.iter().all(|s| c.on_secondary(s)) {
        return Err(bad(ID, "one series has to stay on the primary axis"));
    }
    let first = c.series.first().map(|s| c.series_kind(s));
    if c.series.iter().all(|s| Some(c.series_kind(s)) == first) {
        return Err(bad(ID, "the secondary axis needs a series of another type"));
    }
    Ok(())
}

/// A given value, null, or nothing said.
fn given<T>(p: &Value, key: &str, read: impl Fn(&Value) -> Option<T>) -> Result<Option<Option<T>>> {
    match p.get(key) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(v) => read(v).map(|v| Some(Some(v))).ok_or_else(|| bad(ID, format!("`{key}` is not valid"))),
    }
}

pub(super) fn series(s: &mut Session, p: &Value) -> Result<Value> {
    let index = p.get("index").and_then(Value::as_u64).and_then(|i| usize::try_from(i).ok()).ok_or_else(|| bad(ID, "`index` is required"))?;
    let role = match str_param(p, "role") {
        None => None,
        Some(r) => Some(ROLES.iter().position(|n| *n == r).ok_or_else(|| bad(ID, "`role` is increase, decrease or total"))?),
    };
    let point = match p.get("point") {
        None => None,
        Some(v) => Some(v.as_u64().and_then(|i| usize::try_from(i).ok()).ok_or_else(|| bad(ID, "`point` is the number of a point"))?),
    };
    let kind = match str_param(p, "type") {
        None => None,
        Some(t) => Some(
            COMBO_TYPES
                .into_iter()
                .find(|k| format!("{k:?}").eq_ignore_ascii_case(t))
                .ok_or_else(|| bad(ID, format!("`{t}` is no type of a combo chart's series")))?,
        ),
    };
    let second = given(p, "secondaryAxis", Value::as_bool)?.flatten();
    let color = given(p, "color", color_value)?;
    let labels = given(p, "dataLabels", Value::as_bool)?;
    let markers = given(p, "markers", Value::as_bool)?;
    let format = given(p, "numberFormat", |v| v.as_str().filter(|f| f.chars().count() <= 255).map(str::to_owned))?;
    with_chart(s, p, ID, |c| {
        let free = unchosen_formats(c);
        if (kind.is_some() || second.is_some()) && c.kind != ChartType::Combo {
            return Err(bad(ID, "only a combo chart's series have a type and an axis of their own"));
        }
        let shown = c.series.get(index).map(|s| c.series_kind(s)).ok_or_else(|| bad(ID, "no such series"))?;
        let Some(sr) = c.series.get_mut(index) else { return Err(bad(ID, "no such series")) };
        if let Some(k) = kind {
            sr.kind = Some(k);
        }
        if let Some(on) = second {
            sr.secondary_axis = on;
        }
        if let (Some(role), Some(color)) = (role, &color) {
            c.raw = None;
            return paint_role(c, role, color.clone());
        }
        let Some(sr) = c.series.get_mut(index) else { return Err(bad(ID, "no such series")) };
        if let (Some(point), Some(color)) = (point, &color) {
            if point >= sr.values.len() {
                return Err(bad(ID, "no such point"));
            }
            sr.point_fills.retain(|(i, _)| *i != point);
            sr.point_fills.extend(color.clone().map(|color| (point, Fill::Solid { color })));
            c.raw = None;
            return Ok(());
        }
        if let Some(color) = &color {
            paint(sr, kind.unwrap_or(shown), color.clone());
        }
        if let Some(on) = markers {
            sr.marker = on.unwrap_or(false).then(|| "circle".to_owned());
        }
        if let Some(on) = labels {
            sr.data_labels = on;
        }
        if let Some(f) = &format {
            sr.number_format = f.clone().filter(|f| !f.trim().is_empty());
        }
        axes_hold(c)?;
        dress(c, &free);
        c.raw = None;
        Ok(())
    })
}

/// Paints a series: a line by its line, the others by their fill; no colour is the palette's.
fn paint(s: &mut Series, kind: ChartType, color: Option<deckcraft_model::ColorRef>) {
    let fill = color.map(|color| Fill::Solid { color });
    if is_line(kind) {
        let line = s.line.get_or_insert_with(Line::default);
        line.fill = fill.clone();
        if fill.is_none() && line.width.is_none() {
            s.line = None;
        }
    }
    s.fill = fill;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::insert::chart::tests_support::{chart_of, deck};
    use serde_json::json;

    #[test]
    fn a_new_combo_has_a_line_on_its_own_axis_and_vietnamese_numbers() {
        let mut s = deck();
        s.execute("insert.chart", &json!({"type": "combo", "language": "vi-VN"})).unwrap();
        let c = chart_of(&s);
        assert_eq!(
            c.series.iter().map(|x| (c.series_kind(x), c.on_secondary(x))).collect::<Vec<_>>(),
            [(ChartType::Column, false), (ChartType::Column, false), (ChartType::Line, true)]
        );
        assert_eq!(c.data_label(&c.series[0], 1234.5), "1.234,5");
        assert_eq!(c.series.iter().map(|x| c.series_data_labels(x)).collect::<Vec<_>>(), [false, false, true], "only the line's numbers show");
        // Big whole numbers lose the decimals and keep the grouping.
        s.execute("chart.data", &json!({"categories": ["A"], "series": [{"name": "x", "values": [1_500_000]}, {"name": "y", "values": [2_000_000]}, {"name": "z", "values": [0.25]}]})).unwrap();
        let c = chart_of(&s);
        assert_eq!((c.axis_label(false, 1_500_000.0), c.axis_label(true, 0.25)), ("1.500.000".into(), "0,25".into()));
        assert!(c.on_secondary(&c.series[2]), "the data changed, not the look");
        // A format of one's own stays through the next change of the data.
        s.execute("chart.options", &json!({"axis": {"format": "0"}})).unwrap();
        s.execute("chart.data", &json!({"series": [{"name": "x", "values": [1234]}, {"name": "y", "values": [1]}, {"name": "z", "values": [1]}]}))
            .unwrap();
        assert_eq!(chart_of(&s).axis_label(false, 1234.0), "1234");
    }

    #[test]
    fn a_series_changes_type_axis_and_colour_alone() {
        let mut s = deck();
        s.execute("insert.chart", &json!({"type": "column"})).unwrap();
        assert!(s.execute(ID, &json!({"index": 0, "secondaryAxis": true})).is_err(), "no combo chart");
        s.execute("chart.type", &json!({"type": "combo"})).unwrap();
        s.execute(ID, &json!({"index": 1, "type": "area", "color": "#FF0000"})).unwrap();
        s.execute(ID, &json!({"index": 2, "secondaryAxis": false})).unwrap();
        let c = chart_of(&s);
        assert_eq!(c.series.iter().map(|x| c.series_kind(x)).collect::<Vec<_>>(), [ChartType::Column, ChartType::Area, ChartType::Line]);
        assert!(!c.series.iter().any(|x| c.on_secondary(x)));
        assert!(c.series[1].fill.is_some() && c.series[0].fill.is_none());
        // What a file couldn't tell apart is refused, and changes nothing.
        s.execute(ID, &json!({"index": 1, "type": "line"})).unwrap();
        s.execute(ID, &json!({"index": 1, "secondaryAxis": true})).unwrap();
        s.execute(ID, &json!({"index": 2, "secondaryAxis": true})).unwrap();
        let before = chart_of(&s);
        assert!(s.execute(ID, &json!({"index": 0, "secondaryAxis": true})).is_err());
        assert!(s.execute(ID, &json!({"index": 0, "type": "line"})).is_err());
        assert!(s.execute(ID, &json!({"index": 9, "color": null})).is_err());
        assert_eq!(chart_of(&s), before);
    }

    #[test]
    fn a_funnel_starts_with_shrinking_stages_and_colours_one() {
        let mut s = deck();
        s.execute("insert.chart", &json!({"type": "funnel", "language": "vi-VN"})).unwrap();
        let c = chart_of(&s);
        assert!(c.series[0].values.windows(2).all(|w| w[0] > w[1]) && c.series_data_labels(&c.series[0]));
        s.execute(ID, &json!({"index": 0, "point": 3, "color": "#C00000"})).unwrap();
        assert_eq!(chart_of(&s).series[0].point_fills.iter().map(|p| p.0).collect::<Vec<_>>(), [3]);
        assert!(s.execute(ID, &json!({"index": 0, "point": 4, "color": "#C00000"})).is_err());
        s.execute(ID, &json!({"index": 0, "point": 3, "color": null})).unwrap();
        assert!(chart_of(&s).series[0].point_fills.is_empty());
        // A chart made a funnel shows its numbers too, until they are turned off.
        s.execute("insert.chart", &json!({"type": "column"})).unwrap();
        s.execute("chart.type", &json!({"type": "funnel"})).unwrap();
        let c = chart_of(&s);
        assert!(c.series_data_labels(&c.series[0]));
        s.execute("chart.options", &json!({"dataLabels": false})).unwrap();
        let c = chart_of(&s);
        assert!(!c.series_data_labels(&c.series[0]));
    }

    /// Axis steps are round numbers; the labels show the decimals the data has.
    #[test]
    fn vietnamese_axes_are_round_and_labels_exact() {
        let mut s = deck();
        s.execute("insert.chart", &json!({"type": "radar", "language": "vi-VN"})).unwrap();
        s.execute("chart.data", &json!({"series": [{"name": "a", "values": [8.5, 6, 7.25]}]})).unwrap();
        let c = chart_of(&s);
        assert_eq!((c.axis_label(false, 10.0), c.axis_label(false, 0.5)), ("10".into(), "0,5".into()));
        assert_eq!(c.data_label(&c.series[0], 8.5), "8,50");
        // A format that was chosen stays, though it could have been the chart's own.
        s.execute("chart.options", &json!({"axis": {"format": "#,##0.00"}})).unwrap();
        s.execute("chart.data", &json!({"series": [{"name": "a", "values": [1, 2, 3]}]})).unwrap();
        let c = chart_of(&s);
        assert_eq!((c.axis_label(false, 2.0), c.data_label(&c.series[0], 2.0)), ("2,00".into(), "2,00".into()));
        // Taken away, the chart's own is back.
        s.execute("chart.options", &json!({"axis": {"format": null}})).unwrap();
        let c = chart_of(&s);
        assert_eq!((c.axis_label(false, 2.0), c.data_label(&c.series[0], 2.0)), ("2".into(), "2".into()));
        // The labels take a format chosen for the axis, and keep it when the data changes.
        s.execute("chart.options", &json!({"axis": {"format": "0%"}})).unwrap();
        s.execute("chart.data", &json!({"series": [{"name": "a", "values": [0.5, 0.25, 1]}]})).unwrap();
        let c = chart_of(&s);
        assert_eq!(c.data_label(&c.series[0], 0.5), "50%");
        s.execute(ID, &json!({"index": 0, "markers": true})).unwrap();
        assert!(chart_of(&s).series[0].marker.is_some());
    }

    /// A waterfall's colours belong to its increases, decreases and totals, and follow the data.
    #[test]
    fn a_waterfalls_colours_follow_its_bars() {
        let mut s = deck();
        s.execute("insert.chart", &json!({"type": "waterfall", "language": "vi-VN"})).unwrap();
        let c = chart_of(&s);
        assert_eq!(c.waterfall_roles(), [2, 0, 1, 2]);
        assert_eq!(c.waterfall_bars().last().map(|b| b.1), c.waterfall_bars().get(2).map(|b| b.1), "the closing total is what the bars add up to");
        s.execute(ID, &json!({"index": 0, "role": "decrease", "color": "#C00000"})).unwrap();
        let colored = |s: &Session| chart_of(s).series[0].point_fills.iter().map(|p| p.0).collect::<Vec<_>>();
        assert_eq!(colored(&s), [0, 2, 3], "and the totals are grey");
        assert_ne!(chart_of(&s).series[0].point_fills[0].1, chart_of(&s).series[0].point_fills[1].1);
        s.execute(
            "chart.data",
            &json!({"categories": ["a", "b", "c", "d", "e"], "series": [{"name": "x", "values": [10, -2, -3, 4, 9]}], "subtotals": [4]}),
        )
        .unwrap();
        assert_eq!(chart_of(&s).subtotals, [4]);
        assert_eq!(colored(&s), [1, 2, 4]);
        s.execute("chart.options", &json!({"subtotals": [1, 4]})).unwrap();
        assert_eq!(colored(&s), [1, 2, 4]);
        s.execute("chart.type", &json!({"type": "column"})).unwrap();
        assert!(colored(&s).is_empty());
        assert!(s.execute(ID, &json!({"index": 0, "role": "total", "color": "#C00000"})).is_err());
    }

    #[test]
    fn the_secondary_axis_has_bounds_and_a_format_of_its_own() {
        let mut s = deck();
        s.execute("insert.chart", &json!({"type": "combo"})).unwrap();
        s.execute("chart.options", &json!({"axis2": {"min": 0, "max": 10, "format": "0%"}})).unwrap();
        let c = chart_of(&s);
        assert_eq!((c.y2_min, c.y2_max, c.y2_format.as_deref()), (Some(0.0), Some(10.0), Some("0%")));
        assert_eq!((c.y_min, c.y_max), (None, None));
        assert!(s.execute("chart.options", &json!({"axis2": {"min": 11}})).is_err());
    }
}
