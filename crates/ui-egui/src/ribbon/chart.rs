use super::arrange::arrange_group;
use super::insert::{chart_menu_types, chart_name};
use super::{Icon, SlideApp, Ui, big, big_button, group, json};

pub(super) fn chart_design(app: &mut SlideApp, ui: &mut Ui) {
    group(ui, |ui| {
        let r = big_button(ui, Icon::ChangeChartType, "Change\nChart Type", true);
        egui::Popup::menu(&r).show(|ui| {
            for k in chart_menu_types() {
                let Some(k) = k else {
                    ui.separator();
                    continue;
                };
                if ui.button(chart_name(ui, k)).clicked() {
                    // Replace the chart's type keeping its data.
                    if let Some(id) = app.session.active().and_then(|d| d.selection.shapes.first().copied()) {
                        let _ = app.run("chart.type", json!({"id": id.0, "type": format!("{k:?}")}));
                    }
                }
            }
        });
        big(app, ui, Icon::EditData, "Edit\nData", "app.dialog", json!({"id": "chartData"}));
        add_chart_element(app, ui);
    });
    arrange_group(app, ui);
}

/// The selected chart and its shape id.
fn selected_chart(app: &SlideApp) -> Option<(deckcraft_model::chart::Chart, u64)> {
    app.session.active().and_then(|s| {
        s.selected_shapes()
            .into_iter()
            .find_map(|x| if let deckcraft_model::ShapeKind::Chart(c) = &x.kind { Some(((**c).clone(), u64::from(x.id.0))) } else { None })
    })
}

/// Chart Design › Add Chart Element: titles, axes, gridlines, labels and the legend, each shown
/// with whether the chart has it (a selectable item, so its state is read out too).
fn add_chart_element(app: &mut SlideApp, ui: &mut Ui) {
    let r = big_button(ui, Icon::ChartElements, "Add Chart\nElement", true);
    egui::Popup::menu(&r).show(|ui| {
        let Some((c, id)) = selected_chart(app) else { return };
        let mut pick: Option<serde_json::Value> = None;
        let mut open_axis = false;
        let mut item = |ui: &mut Ui, on: bool, label: &str, params: serde_json::Value| {
            if ui.selectable_label(on, crate::i18n::tl(ui, label)).clicked() {
                pick = Some(params);
            }
        };
        item(
            ui,
            c.title.is_some(),
            "Chart Title",
            json!({"title": if c.title.is_some() { serde_json::Value::Null } else { json!(crate::i18n::tl(ui, "Chart Title")) }}),
        );
        ui.separator();
        let axis_title = crate::i18n::tl(ui, "Axis Title").to_string();
        item(
            ui,
            c.axis_titles.0.is_some(),
            "Horizontal Axis Title",
            json!({"axisTitles": {"category": if c.axis_titles.0.is_some() { serde_json::Value::Null } else { json!(axis_title) }}}),
        );
        item(
            ui,
            c.axis_titles.1.is_some(),
            "Vertical Axis Title",
            json!({"axisTitles": {"value": if c.axis_titles.1.is_some() { serde_json::Value::Null } else { json!(axis_title) }}}),
        );
        item(ui, !c.y_hidden, "Vertical Axis", json!({"valueAxis": c.y_hidden}));
        // NexusOffice: the value axis' bounds, unit, scale, format and the categories' order.
        if ui.button(crate::i18n::tl(ui, "Axis Options…")).clicked() {
            open_axis = true;
        }
        ui.separator();
        item(ui, c.gridlines, "Major Gridlines", json!({"gridlines": !c.gridlines}));
        item(ui, c.minor_gridlines, "Minor Gridlines", json!({"minorGridlines": !c.minor_gridlines}));
        item(ui, c.data_labels, "Data Labels", json!({"dataLabels": !c.data_labels}));
        ui.separator();
        for (label, at) in
            [("No Legend", None), ("Legend Right", Some("r")), ("Legend Top", Some("t")), ("Legend Left", Some("l")), ("Legend Bottom", Some("b"))]
        {
            item(ui, c.legend.as_deref() == at, label, json!({"legend": at}));
        }
        if let Some(mut p) = pick {
            p["id"] = json!(id);
            let _ = app.run("chart.options", p);
        }
        if open_axis {
            app.dialog = Some(crate::dialogs::Dialog::new("chartAxis"));
        }
    });
}
