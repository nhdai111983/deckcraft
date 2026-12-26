//! NexusOffice: Format pane › Chart Options: each series of the chart with its colour and, in a
//! combo chart, its own type and axis.

use deckcraft_engine::cmd::insert::nexus_chart::COMBO_TYPES;
use deckcraft_model::chart::{Chart, ChartType};
use egui::Ui;
use serde_json::{Value, json};

use super::color_button;
use crate::i18n::tl;
use crate::nexus_dialog::Inputs as _;
use crate::theme;
use crate::{SlideApp, ribbon::cref_param};

/// Most series listed; a chart of more is a cloud of lines.
const MOST: usize = 24;

pub(super) fn show(app: &mut SlideApp, ui: &mut Ui, id: u32, c: &Chart) {
    // One value per point: these colour their points, not their series.
    let by_point = matches!(c.kind, ChartType::Pie | ChartType::Doughnut | ChartType::Treemap | ChartType::Sunburst);
    if by_point || c.series.is_empty() {
        return;
    }
    ui.add_space(8.0);
    ui.separator();
    ui.label(egui::RichText::new(tl(ui, "Chart Series")).font(theme::bold(13.0)));
    if c.kind == ChartType::Waterfall {
        waterfall_rows(app, ui, id, c);
        return;
    }
    for (i, s) in c.series.iter().enumerate().take(MOST) {
        ui.push_id(("chart-series", i), |ui| {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(&s.name).strong());
            if c.kind == ChartType::Combo {
                combo_rows(app, ui, id, c, i);
            }
            if c.kind == ChartType::Radar {
                let mut on = s.marker.as_deref().is_some_and(|m| m != "none");
                if ui.check_box(&mut on, tl(ui, "Markers")).changed() {
                    super::run(app, "chart.series", json!({"id": id, "index": i, "markers": on}));
                }
            }
            let line = s.line.as_ref().and_then(|l| l.fill.as_ref());
            let now = match line.or(s.fill.as_ref()) {
                Some(deckcraft_model::Fill::Solid { color }) => Some(theme::to_color32(color.resolve(&super::scheme(app), None))),
                _ => Some(palette(app, i)),
            };
            color_button(app, ui, "Color", now, Some("The chart's colors"), |color| {
                ("chart.series".into(), json!({"id": id, "index": i, "color": color.as_ref().map(cref_param)}))
            });
            if c.kind == ChartType::Funnel && i == 0 {
                stage_rows(app, ui, id, c, now.unwrap_or_else(|| palette(app, 0)));
            }
        });
    }
}

/// Whether the chart has axes to name and set.
pub(super) fn has_axes(kind: ChartType) -> bool {
    use ChartType as T;
    !matches!(kind, T::Pie | T::Doughnut | T::Funnel | T::Treemap | T::Sunburst | T::RegionMap)
}

/// A funnel's stages, each with its colour.
fn stage_rows(app: &mut SlideApp, ui: &mut Ui, id: u32, c: &Chart, all: egui::Color32) {
    let Some(s) = c.series.first() else { return };
    ui.add_space(4.0);
    for (i, name) in c.categories.iter().enumerate().take(MOST) {
        let now = match s.point_fills.iter().find(|(k, _)| *k == i) {
            Some((_, deckcraft_model::Fill::Solid { color })) => theme::to_color32(color.resolve(&super::scheme(app), None)),
            _ => all,
        };
        ui.push_id(("chart-stage", i), |ui| {
            color_button(app, ui, name, Some(now), Some("The chart's colors"), |color| {
                ("chart.series".into(), json!({"id": id, "index": 0, "point": i, "color": color.as_ref().map(cref_param)}))
            });
        });
    }
}

/// The colour the theme gives series (or kind of bar) `i`.
fn palette(app: &SlideApp, i: usize) -> egui::Color32 {
    use deckcraft_color::SchemeSlot as S;
    let slot = [S::Accent1, S::Accent2, S::Accent3, S::Accent4, S::Accent5, S::Accent6].get(i % 6).copied().unwrap_or(S::Accent1);
    theme::to_color32(deckcraft_model::ColorRef::scheme(slot).resolve(&super::scheme(app), None))
}

/// A waterfall's three kinds of bars, each with its colour.
fn waterfall_rows(app: &mut SlideApp, ui: &mut Ui, id: u32, c: &Chart) {
    let roles = c.waterfall_roles();
    let fills = c.series.first().map_or(&[][..], |s| s.point_fills.as_slice());
    for (role, (name, label)) in [("increase", "Increase"), ("decrease", "Decrease"), ("total", "Total")].into_iter().enumerate() {
        let now = match fills.iter().find(|(i, _)| roles.get(*i) == Some(&role)) {
            Some((_, deckcraft_model::Fill::Solid { color })) => theme::to_color32(color.resolve(&super::scheme(app), None)),
            _ => palette(app, role),
        };
        ui.push_id(("chart-role", role), |ui| {
            color_button(app, ui, label, Some(now), Some("The chart's colors"), |color| {
                ("chart.series".into(), json!({"id": id, "index": 0, "role": name, "color": color.as_ref().map(cref_param)}))
            });
        });
    }
}

/// A combo chart's series: its type, and whether it stands on the secondary axis.
fn combo_rows(app: &mut SlideApp, ui: &mut Ui, id: u32, c: &Chart, i: usize) {
    let Some(s) = c.series.get(i) else { return };
    let kind = c.series_kind(s);
    let mut pick: Option<Value> = None;
    let names = COMBO_TYPES.map(|k| crate::ribbon::chart_name(ui, k).into_owned());
    let shown = crate::ribbon::chart_name(ui, kind).into_owned();
    let said = crate::i18n::current(ui.ctx()).fill("Chart type of {name}", &[("name", &s.name)]);
    let combo = craft_ui::ComboBox::from_id_salt("kind").icon(crate::nexus_combo::chevron).selected_text(shown).width(190.0).show_ui(ui, |ui| {
        for (k, name) in COMBO_TYPES.iter().zip(&names) {
            if ui.selectable_label(*k == kind, name.as_str()).clicked() {
                pick = Some(json!({"type": format!("{k:?}")}));
            }
        }
    });
    combo.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, said.as_str()));
    let mut on = s.secondary_axis;
    if ui.check_box(&mut on, tl(ui, "Secondary axis")).changed() {
        pick = Some(json!({"secondaryAxis": on}));
    }
    let mut labels = c.series_data_labels(s);
    if ui.check_box(&mut labels, tl(ui, "Data Labels")).changed() {
        pick = Some(json!({"dataLabels": labels}));
    }
    if let Some(mut p) = pick {
        p["id"] = json!(id);
        p["index"] = json!(i);
        super::run(app, "chart.series", p);
    }
}

#[cfg(test)]
mod tests {
    use deckcraft_engine::Session;
    use deckcraft_model::ShapeKind;
    use deckcraft_model::chart::{Chart, ChartType};
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use serde_json::json;

    use crate::i18n::Language;
    use crate::{Services, SlideApp};

    fn chart(h: &Harness<'_, SlideApp>) -> Chart {
        let st = h.state().session.active().unwrap();
        st.selected_shapes().into_iter().find_map(|x| if let ShapeKind::Chart(c) = &x.kind { Some((**c).clone()) } else { None }).unwrap()
    }

    /// The pane gives a combo chart's series another type and takes it off the secondary axis.
    #[test]
    fn a_series_of_a_combo_chart_is_changed_in_the_pane() {
        let mut app = SlideApp::new(Session::with_new(), Services::default());
        app.ui.language = Language::Vi;
        app.run("insert.chart", json!({"type": "Combo"})).unwrap();
        app.ui.pane = Some("format".into());
        app.ui.format_tab = "chart".into();
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1100.0)).build_ui_state(
            |ui, app: &mut SlideApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            app,
        );
        h.run_steps(4);
        let c = chart(&h);
        assert!(c.on_secondary(&c.series[2]));
        assert_eq!(c.data_label(&c.series[0], 1234.5), "1.234,5", "numbers as Vietnamese readers write them");
        h.query_all_by_role_and_label(Role::CheckBox, "Trục phụ").last().unwrap().click();
        h.run_steps(3);
        assert!(!chart(&h).series[2].secondary_axis);
        let name = Language::Vi.fill("Chart type of {name}", &[("name", &c.series[1].name)]);
        h.get_by_role_and_label(Role::ComboBox, &name).click();
        h.run_steps(3);
        h.get_by_label(&Language::Vi.tr("Line with Markers")).click();
        h.run_steps(3);
        let c = chart(&h);
        assert_eq!(c.series_kind(&c.series[1]), ChartType::LineMarkers);
    }

    /// Chart Data ticks a waterfall's totals; a row emptied is a point taken out, and the totals
    /// stay with their rows.
    #[test]
    fn chart_data_ticks_totals_and_drops_empty_rows() {
        let mut app = SlideApp::new(Session::with_new(), Services::default());
        app.ui.language = Language::Vi;
        app.run("insert.chart", json!({"type": "Waterfall"})).unwrap();
        app.dialog = Some(crate::dialogs::Dialog::new("chartData"));
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1100.0)).build_ui_state(
            |ui, app: &mut SlideApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            app,
        );
        h.run_steps(4);
        let before = chart(&h);
        assert_eq!(before.subtotals, [0, 3]);
        // The third point becomes a total, and the second one goes.
        h.query_all_by_role_and_label(Role::CheckBox, "Tổng").nth(2).unwrap().click();
        h.run_steps(3);
        let d = h.state_mut().dialog.as_mut().unwrap();
        for cell in d.params["grid"][2].as_array_mut().unwrap() {
            *cell = json!("");
        }
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(4);
        assert!(h.state().dialog.is_none());
        let after = chart(&h);
        assert_eq!(after.categories, [0, 2, 3].map(|i: usize| before.categories[i].clone()));
        assert_eq!(after.subtotals, [0, 1, 2]);
    }
}
