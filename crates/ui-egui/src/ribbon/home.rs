use super::arrange::arrange_menu;
use super::galleries::{cref_param, effects_menu, outline_menu, quick_styles, shapes_gallery, smartart_gallery};
use super::{
    Color32, CornerRadius, Icon, Rect, Sense, SlideApp, Stroke, Tokens, Ui, Value, big, big_button, big_button_ex, color_split, dropdown, enabled,
    fmt_state, group, icon_toggle, json, pos2, rows, run, scheme, small, small_button, small_button_ex, small_button_named, toggle, vec2, widgets,
};

// ---------- Home ----------

fn clipboard_group(app: &mut SlideApp, ui: &mut Ui) {
    group(ui, |ui| {
        let (main, arrow) = big_button_ex(ui, Icon::Paste, "Paste", enabled(app, "edit.paste"), true, false);
        if main.on_hover_text(crate::i18n::tl(ui, "Paste (⌘V)")).clicked() {
            run(app, "edit.paste", json!({}));
        }
        if let Some(a) = arrow {
            egui::Popup::menu(&a).show(|ui| {
                if ui.button(crate::i18n::tr(ui.ctx(), "Paste")).clicked() {
                    run(app, "edit.paste", json!({}));
                }
                if ui.button(crate::i18n::tr(ui.ctx(), "Paste and Match Formatting")).clicked() {
                    run(app, "edit.pasteText", json!({}));
                }
                if ui.button(crate::i18n::tr(ui.ctx(), "Paste Special…")).clicked() {
                    run(app, "app.pasteSpecial", json!({}));
                }
                if ui.button(crate::i18n::tr(ui.ctx(), "Paste Formatting")).clicked() {
                    run(app, "format.painterApply", json!({}));
                }
            });
        }
        rows(ui, |ui| {
            small(app, ui, Icon::Cut, "Cut", "edit.cut", json!({}));
            small(app, ui, Icon::Copy, "Copy", "edit.copy", json!({}));
            let on = app.session.painter.is_some();
            let en = enabled(app, "format.painter");
            let r = small_button(ui, Icon::FormatPainter, "Format", en, on);
            widgets::mark_toggle(&r, "Format", en, on);
            let r = r.on_hover_text(crate::i18n::tl(ui, "Format Painter (double-click to keep it on)"));
            if r.double_clicked() {
                run(app, "format.painter", json!({"sticky": true}));
            } else if r.clicked() {
                if on {
                    app.session.painter = None;
                } else {
                    run(app, "format.painter", json!({}));
                }
            }
        });
    });
}

/// NexusOffice: `doc` as the layout pictures show it: the standard sample text of its first master
/// ("Click to edit Master title style", "Second level"…) in `lang`. The presentation itself, and
/// any other text its layouts hold, stays as it is.
pub(crate) fn localized_layouts(
    doc: &std::sync::Arc<deckcraft_model::Presentation>,
    lang: crate::i18n::Language,
) -> std::sync::Arc<deckcraft_model::Presentation> {
    fn shapes(list: &mut [deckcraft_model::Shape], lang: crate::i18n::Language) {
        for s in list.iter_mut().filter(|s| s.ph.is_some()) {
            for p in s.text.iter_mut().flat_map(|t| t.paragraphs.iter_mut()) {
                let text: String = p.runs.iter().map(|r| r.text.as_str()).collect();
                let known = text.starts_with("Click ") || text.ends_with(" level");
                let Some(shown) = lang.lookup(text.trim()).filter(|_| known) else { continue };
                p.runs.truncate(1);
                if let Some(r) = p.runs.first_mut() {
                    r.text = shown.to_string();
                }
            }
        }
    }
    if lang == crate::i18n::Language::En {
        return doc.clone();
    }
    let mut out = doc.clone();
    if let Some(m) = std::sync::Arc::make_mut(&mut out).masters.first_mut() {
        let m = std::sync::Arc::make_mut(m);
        shapes(&mut m.shapes, lang);
        for l in &mut m.layouts {
            shapes(&mut l.shapes, lang);
        }
    }
    out
}

/// NexusOffice: a picture of each layout of the first master, kept while the deck and the language
/// stay the same. They were drawn again in every frame the menu was open, which held up the pointer.
fn layout_pictures(app: &SlideApp, ctx: &egui::Context, lang: crate::i18n::Language) -> std::sync::Arc<Vec<egui::TextureHandle>> {
    type Kept = ((u64, u64, &'static str), std::sync::Arc<Vec<egui::TextureHandle>>);
    let Some(d) = app.session.active() else { return Default::default() };
    let key = (d.uid, d.revision, lang.code());
    let id = egui::Id::unique("layout_pictures");
    if let Some((kept, pictures)) = ctx.data(|data| data.get_temp::<Kept>(id))
        && kept == key
    {
        return pictures;
    }
    let doc = localized_layouts(&d.doc, lang);
    let count = doc.masters.first().map_or(0, |m| m.layouts.len());
    let pictures: Vec<_> = (0..count)
        .map(|li| {
            let img = deckcraft_render::render_layout(
                &doc,
                0,
                Some(li),
                &deckcraft_render::RenderOpts {
                    scale: 192.0 / doc.slide_size.width.max(1.0),
                    edit: true,
                    size: Some((192, 108)),
                    prompt: crate::i18n::layout_prompt_fn(lang),
                    ..Default::default()
                },
            );
            crate::textures::upload_editor(ctx, format!("layout-{li}"), crate::textures::to_color_image(&img, false))
        })
        .collect();
    let pictures = std::sync::Arc::new(pictures);
    ctx.data_mut(|data| data.insert_temp(id, (key, pictures.clone())));
    pictures
}

pub(crate) fn layout_menu(app: &mut SlideApp, ui: &mut Ui, cmd: &str) {
    let layouts: Vec<(String, deckcraft_model::LayoutId)> = app
        .session
        .active()
        .and_then(|d| d.doc.masters.first().map(|m| m.layouts.iter().map(|l| (l.name.clone(), l.id)).collect()))
        .unwrap_or_default();
    // NexusOffice: the pictures' sample text in the interface's language.
    let lang = app.ui.language;
    let pictures = layout_pictures(app, ui.ctx(), lang);
    egui::Grid::new(("layouts", cmd)).spacing(vec2(6.0, 6.0)).show(ui, |ui| {
        for (k, (name, id)) in layouts.iter().enumerate() {
            let idx = app.session.active().and_then(|d| d.doc.masters.first().and_then(|m| m.layouts.iter().position(|l| l.id == *id)));
            let resp = ui.vertical(|ui| {
                let (rect, resp) = ui.allocate_exact_size(vec2(96.0, 54.0), Sense::click());
                if let Some(tex) = idx.and_then(|li| pictures.get(li)) {
                    let at = crate::textures::device_pixel_rect(rect, ui.ctx().pixels_per_point());
                    ui.painter().image(tex.id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                let t = Tokens::get(ui.ctx());
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::ZERO,
                    Stroke::new(if resp.hovered() { 2.0 } else { 1.0 }, if resp.hovered() { t.accent } else { t.border }),
                    egui::StrokeKind::Outside,
                );
                // NexusOffice: a built-in layout's name in the interface's language (the file keeps its own).
                ui.add_sized(vec2(96.0, 14.0), egui::Label::new(egui::RichText::new(crate::i18n::tl(ui, name)).size(10.5)).truncate());
                resp
            });
            if resp.inner.clicked() {
                run(app, cmd, json!({"layout": id.0}));
                ui.close();
            }
            if k % 4 == 3 {
                ui.end_row();
            }
        }
    });
}

/// Render the Home Slides group: New Slide, Layout, Reset, and Section controls.
fn slides_group(app: &mut SlideApp, ui: &mut Ui) {
    group(ui, |ui| {
        let (main, arrow) = big_button_ex(ui, Icon::NewSlide, "New\nSlide", enabled(app, "slide.new"), true, false);
        if main.on_hover_text(crate::i18n::tl(ui, "New Slide (⇧⌘N)")).clicked() {
            run(app, "slide.new", json!({}));
        }
        if let Some(a) = arrow {
            egui::Popup::menu(&a).width(420.0).show(|ui| new_slide_menu(app, ui));
        }
        rows(ui, |ui| {
            let (main, arrow) = small_button_ex(ui, Icon::Layout, "Layout", enabled(app, "slide.layout"), false, true);
            if let Some(arrow) = arrow {
                widgets::split_menu(&main, &arrow, |ui| layout_menu(app, ui, "slide.layout"));
            }
            small(app, ui, Icon::ResetSlide, "Reset", "slide.reset", json!({}));
            let (main, arrow) = small_button_ex(ui, Icon::Section, "Section", enabled(app, "section.add"), false, true);
            if let Some(arrow) = arrow {
                widgets::split_menu(&main, &arrow, |ui| section_menu(app, ui));
            }
        });
    });
}

/// The New Slide button's menu: layouts, duplication, outline import and slide reuse.
fn new_slide_menu(app: &mut SlideApp, ui: &mut Ui) {
    layout_menu(app, ui, "slide.new");
    ui.separator();
    if ui.button(crate::i18n::tr(ui.ctx(), "Duplicate Selected Slides")).clicked() {
        run(app, "slide.duplicate", json!({}));
    }
    if ui.button(crate::i18n::tr(ui.ctx(), "Slides from Outline…")).clicked() {
        app.dialog = Some(crate::dialogs::Dialog::new("outline"));
    }
    let desktop = app.services.pick_open.is_some();
    for (label, keep) in [("Reuse Slides…", false), ("Reuse Slides (Keep Source Formatting)…", true)] {
        let r = ui.add_enabled(desktop, egui::Button::new(crate::i18n::tr(ui.ctx(), label)));
        if r.clicked() {
            run(app, "app.reuseSlidesDialog", json!({"keepFormatting": keep}));
        }
        r.on_disabled_hover_text(crate::i18n::tl(ui, "Choosing a presentation to reuse needs the desktop app"));
    }
}

/// The Section split button's menu.
fn section_menu(app: &mut SlideApp, ui: &mut Ui) {
    if ui.button(crate::i18n::tr(ui.ctx(), "Add Section")).clicked() {
        run(app, "section.add", json!({}));
    }
    if ui.button(crate::i18n::tr(ui.ctx(), "Remove All Sections")).clicked() {
        run(app, "section.removeAll", json!({}));
    }
}

pub fn font_families(app: &SlideApp) -> Vec<String> {
    let mut v = vec![];
    if let Some(m) = app.session.active().and_then(|d| d.doc.masters.first()) {
        v.push(m.theme.fonts.major.latin.clone());
        v.push(m.theme.fonts.minor.latin.clone());
    }
    v.extend(deckcraft_fonts::FontDb::global().families());
    v.dedup();
    v
}

fn font_group(app: &mut SlideApp, ui: &mut Ui, st: &Value) {
    let en = enabled(app, "format.bold");
    group(ui, |ui| {
        rows(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let font = st.get("font").and_then(Value::as_str).unwrap_or("").to_string();
                let size = st.get("size").and_then(Value::as_f64);
                let fams = font_families(app);
                let theme_fonts: Vec<String> = fams.iter().take(2).cloned().collect();
                dropdown(ui, "Font", &font, 150.0, en, |ui| {
                    let lang = crate::i18n::current(ui.ctx());
                    for (k, f) in fams.iter().enumerate() {
                        let label = if k == 0 && theme_fonts.len() == 2 {
                            lang.fill("{font} (Headings)", &[("font", f)])
                        } else if k == 1 && theme_fonts.len() == 2 {
                            lang.fill("{font} (Body)", &[("font", f)])
                        } else {
                            f.clone()
                        };
                        if ui.button(egui::RichText::new(label)).clicked() {
                            run(app, "format.font", json!({"family": f}));
                            ui.close();
                        }
                        if k == 1 {
                            ui.separator();
                        }
                    }
                    ui.separator();
                    // Fonts installed while DeckCraft runs (e.g. into ~/.local/share/fonts).
                    if ui.button(crate::i18n::tr(ui.ctx(), "Rescan Installed Fonts")).clicked() {
                        run(app, "font.rescan", json!({}));
                        ui.close();
                    }
                });
                let size_text = size.map(|s| widgets::fmt_num(s, "")).unwrap_or_default();
                dropdown(ui, "Font size", &size_text, 52.0, en, |ui| {
                    for s in deckcraft_engine::cmd::format::SIZES.iter() {
                        if ui.button(widgets::fmt_num(*s, "")).clicked() {
                            run(app, "format.size", json!({"size": s}));
                            ui.close();
                        }
                    }
                });
                toggle(app, ui, Icon::FontGrow, "Increase Font Size", "format.grow", false);
                toggle(app, ui, Icon::FontShrink, "Decrease Font Size", "format.shrink", false);
                toggle(app, ui, Icon::ClearFormatting, "Clear All Formatting", "format.clear", false);
            });
            widgets::row_gap(ui, 3.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                let b = |k: &str| st.get(k).and_then(Value::as_bool).unwrap_or(false);
                toggle(app, ui, Icon::Bold, "Bold", "format.bold", b("bold"));
                toggle(app, ui, Icon::Italic, "Italic", "format.italic", b("italic"));
                toggle(app, ui, Icon::Underline, "Underline", "format.underline", b("underline"));
                toggle(app, ui, Icon::Strikethrough, "Strikethrough", "format.strikethrough", b("strike"));
                toggle(app, ui, Icon::Superscript, "Superscript", "format.superscript", b("superscript"));
                toggle(app, ui, Icon::Subscript, "Subscript", "format.subscript", b("subscript"));
                let r = icon_toggle(ui, Icon::CharSpacing, "Character Spacing", en, false);
                egui::Popup::menu(&r).show(|ui| {
                    for (label, pt) in [("Very Tight", -3.0), ("Tight", -1.5), ("Normal", 0.0), ("Loose", 3.0), ("Very Loose", 6.0)] {
                        if ui.button(crate::i18n::tl(ui, label)).clicked() {
                            run(app, "format.spacing", json!({"pt": pt}));
                        }
                    }
                });
                let r = icon_toggle(ui, Icon::ChangeCase, "Change Case", en, false);
                egui::Popup::menu(&r).show(|ui| {
                    for (label, mode) in [
                        ("Sentence case.", "sentence"),
                        ("lowercase", "lower"),
                        ("UPPERCASE", "upper"),
                        ("Capitalize Each Word", "title"),
                        ("tOGGLE cASE", "toggle"),
                    ] {
                        if ui.button(crate::i18n::tl(ui, label)).clicked() {
                            run(app, "format.case", json!({"mode": mode}));
                        }
                    }
                });
                let sc = scheme(app);
                let (m, a) = color_split(ui, Icon::Highlight, "Text Highlight Color", Color32::from_rgb(255, 230, 0), en);
                if m.clicked() {
                    run(app, "format.highlight", json!({"color": "#FFFF00"}));
                }
                widgets::color_popup(&a).show(|ui| {
                    if let Some(c) = widgets::color_grid(ui, &sc, Some("No Color")) {
                        run(app, "format.highlight", json!({"color": c.map(|c| serde_json::to_value(cref_param(&c)).unwrap_or_default())}));
                    }
                });
                let (m, a) = color_split(ui, Icon::FontColor, "Font Color", Color32::from_rgb(0xD8, 0x3F, 0x3F), en);
                if m.clicked() {
                    run(app, "format.color", json!({"color": "#C00000"}));
                }
                widgets::color_popup(&a).show(|ui| {
                    if let Some(Some(c)) = widgets::color_grid(ui, &sc, None) {
                        run(app, "format.color", json!({"color": cref_param(&c)}));
                    }
                });
                if widgets::dialog_button(ui, "Font…", "Font", en).clicked() {
                    run(app, "format.fontDialog", json!({}));
                }
            });
        });
    });
}

/// Render paragraph formatting controls using the current paragraph state.
fn paragraph_group(app: &mut SlideApp, ui: &mut Ui, st: &Value) {
    let en = enabled(app, "format.bullets");
    group(ui, |ui| {
        rows(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                let b = |k: &str| st.get(k).and_then(Value::as_bool).unwrap_or(false);
                let (m, a) = small_button_named(ui, Icon::Bullets, "", "Bullets", en, b("bullets"), true);
                widgets::mark_toggle(&m, "Bullets", en, b("bullets"));
                if m.on_hover_text(crate::i18n::tl(ui, "Bullets")).clicked() {
                    run(app, "format.bullets", json!({}));
                }
                if let Some(a) = a {
                    egui::Popup::menu(&a).show(|ui| {
                        if ui.button(crate::i18n::tr(ui.ctx(), "None")).clicked() {
                            run(app, "format.bullets", json!({"on": false}));
                        }
                        for ch in ["•", "○", "■", "□", "◆", "➢", "✓", "–", "★"] {
                            if ui.button(egui::RichText::new(format!("{ch}  {}", crate::i18n::tl(ui, "Bullet"))).size(14.0)).clicked() {
                                run(app, "format.bullets", json!({"on": true, "char": ch}));
                            }
                        }
                        ui.separator();
                        if ui.button(crate::i18n::tr(ui.ctx(), "Bullets and Numbering…")).clicked() {
                            let mut dlg = crate::dialogs::Dialog::new("bullets");
                            dlg.fields.insert("tab".into(), "bulleted".into());
                            app.dialog = Some(dlg);
                        }
                    });
                }
                let (m, a) = small_button_named(ui, Icon::Numbering, "", "Numbering", en, b("numbering"), true);
                widgets::mark_toggle(&m, "Numbering", en, b("numbering"));
                if m.on_hover_text(crate::i18n::tl(ui, "Numbering")).clicked() {
                    run(app, "format.numbering", json!({}));
                }
                if let Some(a) = a {
                    egui::Popup::menu(&a).show(|ui| {
                        if ui.button(crate::i18n::tr(ui.ctx(), "None")).clicked() {
                            run(app, "format.numbering", json!({"on": false}));
                        }
                        for (label, sch) in [
                            ("1. 2. 3.", "arabicPeriod"),
                            ("1) 2) 3)", "arabicParenR"),
                            ("I. II. III.", "romanUcPeriod"),
                            ("i. ii. iii.", "romanLcPeriod"),
                            ("A. B. C.", "alphaUcPeriod"),
                            ("a) b) c)", "alphaLcParenR"),
                            ("a. b. c.", "alphaLcPeriod"),
                        ] {
                            if ui.button(crate::i18n::tl(ui, label)).clicked() {
                                run(app, "format.numbering", json!({"on": true, "scheme": sch}));
                            }
                        }
                        ui.separator();
                        if ui.button(crate::i18n::tr(ui.ctx(), "Bullets and Numbering…")).clicked() {
                            let mut dlg = crate::dialogs::Dialog::new("bullets");
                            dlg.fields.insert("tab".into(), "numbered".into());
                            app.dialog = Some(dlg);
                        }
                    });
                }
                toggle(app, ui, Icon::DecreaseIndent, "Decrease List Level", "format.outdent", false);
                toggle(app, ui, Icon::IncreaseIndent, "Increase List Level", "format.indent", false);
                let r = icon_toggle(ui, Icon::LineSpacing, "Line Spacing", en, false);
                egui::Popup::menu(&r).show(|ui| {
                    for v in [1.0, 1.5, 2.0, 2.5, 3.0] {
                        // NexusOffice: with the interface's decimal mark.
                        let shown = format!("{v:.1}").replace('.', &crate::i18n::units::decimal_separator(app.ui.language).to_string());
                        if ui.button(shown).clicked() {
                            run(app, "format.lineSpacing", json!({"lines": v}));
                        }
                    }
                    if ui.button(crate::i18n::tr(ui.ctx(), "Line Spacing Options…")).clicked() {
                        run(app, "format.paragraphDialog", json!({}));
                    }
                    if ui.button(crate::i18n::tr(ui.ctx(), "Tabs…")).clicked() {
                        app.dialog = Some(crate::dialogs::Dialog::new("tabs"));
                    }
                });
                let r = icon_toggle(ui, Icon::Columns, "Columns", en, false);
                egui::Popup::menu(&r).show(|ui| {
                    for n in 1..=3 {
                        if ui
                            .button(crate::i18n::current(ui.ctx()).fill(if n > 1 { "{n} Columns" } else { "{n} Column" }, &[("n", &n.to_string())]))
                            .clicked()
                        {
                            run(app, "format.columns", json!({"count": n, "spacing": 18}));
                        }
                    }
                    if ui.button(crate::i18n::tl(ui, "More Columns…")).clicked() {
                        run(app, "format.columns", json!({}));
                    }
                });
            });
            widgets::row_gap(ui, 3.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                let al = st.get("align").and_then(Value::as_str).unwrap_or("");
                toggle(app, ui, Icon::AlignLeft, "Align Left", "format.alignLeft", al == "l");
                toggle(app, ui, Icon::AlignCenter, "Center", "format.alignCenter", al == "ctr");
                toggle(app, ui, Icon::AlignRight, "Align Right", "format.alignRight", al == "r");
                toggle(app, ui, Icon::Justify, "Justify", "format.justify", al == "just");
                let r = icon_toggle(ui, Icon::TextDirection, "Text Direction", en, false);
                egui::Popup::menu(&r).show(|ui| {
                    for (l, d) in [
                        ("Horizontal", "horizontal"),
                        ("Rotate all text 90°", "rotate90"),
                        ("Rotate all text 270°", "rotate270"),
                        ("Stacked", "stacked"),
                    ] {
                        if ui.button(crate::i18n::tl(ui, l)).clicked() {
                            run(app, "format.direction", json!({"dir": d}));
                        }
                    }
                });
                let r = icon_toggle(ui, Icon::AlignText, "Align Text", en, false);
                egui::Popup::menu(&r).show(|ui| {
                    for (l, a) in [("Top", "top"), ("Middle", "middle"), ("Bottom", "bottom")] {
                        if ui.button(crate::i18n::tl(ui, l)).clicked() {
                            run(app, "format.anchor", json!({"anchor": a}));
                        }
                    }
                });
                let r = icon_toggle(ui, Icon::SmartArt, "Convert to Diagram", enabled(app, "smartArt.fromText"), false);
                egui::Popup::menu(&r).show(|ui| smartart_gallery(app, ui, "smartArt.fromText", json!({}), "", ("", ""), None));
                if widgets::dialog_button(ui, "Paragraph…", "Paragraph", en).clicked() {
                    run(app, "format.paragraphDialog", json!({}));
                }
            });
        });
    });
}

/// Render drawing controls for shapes, text, arrange, quick styles, fill, and outline.
fn drawing_group(app: &mut SlideApp, ui: &mut Ui) {
    group(ui, |ui| {
        let en = enabled(app, "shape.insert");
        let r = big_button(ui, Icon::Shapes, "Shapes", en).on_hover_text(crate::i18n::tl(ui, "Shapes"));
        egui::Popup::menu(&r).show(|ui| {
            if let Some(p) = shapes_gallery(ui) {
                app.session.set_tool(deckcraft_engine::ToolKind::Shape { preset: p.to_string() });
            }
        });
        big(app, ui, Icon::TextBox, "Text Box", "insert.textBox", json!({}));
        let sel = enabled(app, "shape.fill");
        let r = big_button(ui, Icon::Arrange, "Arrange", sel);
        egui::Popup::menu(&r).show(|ui| arrange_menu(app, ui));
        let r = big_button(ui, Icon::QuickStyles, "Quick\nStyles", sel);
        egui::Popup::menu(&r).width(330.0).show(|ui| quick_styles(app, ui));
        rows(ui, |ui| {
            let sc = scheme(app);
            let (m, a) = small_button_ex(ui, Icon::ShapeFill, "Shape Fill", sel, false, true);
            if m.clicked() {
                let c = app.last_fill.clone();
                run(app, "shape.fill", json!({"color": c}));
            }
            if let Some(a) = a {
                widgets::color_popup(&a).show(|ui| {
                    if let Some(c) = widgets::color_grid(ui, &sc, Some("No Fill")) {
                        match c {
                            Some(c) => {
                                app.last_fill = cref_param(&c);
                                run(app, "shape.fill", json!({"color": cref_param(&c)}));
                            }
                            None => run(app, "shape.fill", json!({"none": true})),
                        }
                    }
                });
            }
            let (m, a) = small_button_ex(ui, Icon::ShapeOutline, "Shape Outline", sel, false, true);
            if m.clicked() {
                let c = app.last_outline.clone();
                run(app, "shape.line", json!({"color": c}));
            }
            if let Some(a) = a {
                widgets::color_popup(&a).show(|ui| outline_menu(app, ui, &sc));
            }
            let (main, arrow) = small_button_ex(ui, Icon::ShapeEffects, "Shape Effects", sel, false, true);
            if let Some(arrow) = arrow {
                widgets::split_menu(&main, &arrow, |ui| effects_menu(app, ui));
            }
        });
    });
}

pub(super) fn home(app: &mut SlideApp, ui: &mut Ui) {
    let st = fmt_state(app);
    clipboard_group(app, ui);
    slides_group(app, ui);
    font_group(app, ui, &st);
    paragraph_group(app, ui, &st);
    group(ui, |ui| {
        big(app, ui, Icon::Picture, "Picture", "app.insertPictureDialog", json!({}));
    });
    drawing_group(app, ui);
    // Editing, as in PowerPoint: Find, Replace and Replace Fonts, then the Selection Pane.
    group(ui, |ui| {
        rows(ui, |ui| {
            small(app, ui, Icon::Search, "Find", "app.find", json!({}));
            small(app, ui, Icon::Spelling, "Replace", "app.replace", json!({}));
            // The label without its "…" in a translated interface; the accessible name keeps it.
            let label = crate::i18n::face(ui.ctx(), "Replace Fonts…").into_owned();
            if small_button_named(ui, Icon::Fonts, &label, "Replace Fonts…", enabled(app, "font.replace"), false, false).0.clicked() {
                app.dialog = Some(crate::dialogs::Dialog::new("replaceFonts"));
            }
        });
        // Also under Arrange, but that is disabled until something is selected (#132).
        big(app, ui, Icon::SelectionPane, "Selection\nPane", "view.pane", json!({"pane": "selection"}));
    });
    group(ui, |ui| {
        big(app, ui, Icon::DesignIdeas, "Design\nIdeas", "view.pane", json!({"pane": "designer"}));
    });
}
