use super::{Icon, SlideApp, Ui, big_button, big_toggle, group, json, run};

// ---------- Draw ----------

pub(super) fn draw(app: &mut SlideApp, ui: &mut Ui) {
    use deckcraft_engine::ToolKind;
    let cur = app.session.tool.kind.clone();
    group(ui, |ui| {
        let sel = matches!(cur, ToolKind::Select);
        if big_toggle(ui, Icon::LassoSelect, "Select", true, sel).clicked() {
            app.session.set_tool(ToolKind::Select);
        }
    });
    group(ui, |ui| {
        let pens: [(Icon, &str, &str, deckcraft_color::Rgba, f64); 5] = [
            (Icon::PenBlack, "Black Pen", "pen", deckcraft_color::Rgba::rgb(20, 20, 20), 1.5),
            (Icon::PenRed, "Red Pen", "pen", deckcraft_color::Rgba::rgb(0xD8, 0x3F, 0x3F), 1.5),
            (Icon::Pen, "Blue Pen", "pen", deckcraft_color::Rgba::rgb(0x2E, 0x6F, 0xD8), 1.5),
            (Icon::Pencil, "Pencil", "pen", deckcraft_color::Rgba::rgb(90, 90, 90), 1.0),
            (Icon::HighlighterPen, "Highlighter", "highlighter", deckcraft_color::Rgba::rgb(255, 230, 0), 10.0),
        ];
        for (icon, label, mode, color, width) in pens {
            let on = matches!(&cur, ToolKind::Ink { mode: m, color: c, .. } if m == mode && *c == color);
            if big_toggle(ui, icon, label, true, on).clicked() {
                app.session.set_tool(ToolKind::Ink { mode: mode.into(), color, width });
            }
        }
        // NexusOffice: the eraser after the pens, where the other Nexus apps' Draw tabs have it.
        let er = matches!(&cur, ToolKind::Ink { mode, .. } if mode == "eraser");
        if big_toggle(ui, Icon::Eraser, "Eraser", true, er).clicked() {
            app.session.set_tool(ToolKind::Ink { mode: "eraser".into(), color: deckcraft_color::Rgba::BLACK, width: 2.0 });
        }
    });
    group(ui, |ui| {
        let has_ink = app.session.doc().is_ok_and(|d| d.shapes().iter().any(|s| matches!(s.kind, deckcraft_model::ShapeKind::Ink { .. })));
        let r = big_button(ui, Icon::InkToShape, "Ink to\nShape", has_ink);
        if r.on_hover_text(crate::i18n::tl(ui, "Ink to Shape: turn drawn lines, rectangles, ovals and triangles into shapes")).clicked() {
            app.session.set_tool(ToolKind::Select);
            run(app, "draw.inkToShape", json!({}));
        }
        let r = big_button(ui, Icon::InkToText, "Ink to\nText", false);
        let _ = r.on_hover_text(crate::i18n::tl(ui, "Ink to Text (coming soon)"));
        let r = big_button(ui, Icon::InkToMath, "Ink to\nMath", false);
        let _ = r.on_hover_text(crate::i18n::tl(ui, "Ink to Math (coming soon)"));
    });
}
