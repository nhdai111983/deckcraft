use super::{
    AnimClass, CornerRadius, Icon, Rect, Sense, SlideApp, Tokens, Ui, big, big_button, big_toggle, dropdown, enabled, group, icons, json, pos2, rows,
    run, theme, vec2, widgets,
};

// ---------- Animations ----------

/// Render animation preview, gallery, add/effect options, trigger, timing, and playback controls.
pub(super) fn animations(app: &mut SlideApp, ui: &mut Ui) {
    let has_sel = app.session.active().is_some_and(|d| !d.selection.shapes.is_empty());
    let cur: Option<deckcraft_model::Animation> = app.session.active().and_then(|d| {
        let s = d.current_slide()?;
        let id = d.selection.shapes.first()?;
        s.animations.iter().find(|a| a.shape == *id).cloned()
    });
    group(ui, |ui| {
        let playing = app.anim_preview_active();
        let resp = big_toggle(ui, Icon::Preview, "Preview", true, playing);
        if resp.on_hover_text(crate::i18n::tl(ui, "Play this slide's animations on the canvas")).clicked() {
            run(app, "animation.preview", json!({}));
        }
    });
    group(ui, |ui| {
        let quick: Vec<_> = deckcraft_model::anim::ANIMATIONS
            .iter()
            .filter(|a| {
                matches!(
                    a.0,
                    "appear"
                        | "fade"
                        | "fly"
                        | "float"
                        | "split"
                        | "wipe"
                        | "zoom"
                        | "pulse"
                        | "spin"
                        | "growShrink"
                        | "fadeOut"
                        | "flyOut"
                        | "lines"
                )
            })
            .collect();
        let sel = cur.as_ref().and_then(|c| quick.iter().position(|a| a.0 == c.effect));
        let tiles: Vec<(&str, AnimClass)> = quick.iter().map(|a| (a.1, a.2)).collect();
        if let Some(i) = effect_tiles(ui, &tiles, sel, has_sel)
            && let Some(a) = quick.get(i)
        {
            run(app, "animation.set", json!({"effect": a.0, "class": a.2.xml()}));
        }
        let more = widgets::drop_button(ui, "", vec2(14.0, 52.0), has_sel);
        // The arrow has no words on it: its name is for screen readers.
        let more_name = crate::i18n::tr(ui.ctx(), "More Effects").into_owned();
        more.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, has_sel, more_name.as_str()));
        // Six tiles to a row.
        let menu_w = 6.0 * MENU_TILE.x + 5.0 * ui.spacing().item_spacing.x;
        egui::Popup::menu(&more).width(menu_w).show(|ui| {
            for (cls, label) in
                [(AnimClass::Entrance, "Entrance"), (AnimClass::Emphasis, "Emphasis"), (AnimClass::Exit, "Exit"), (AnimClass::Path, "Motion Paths")]
            {
                ui.label(egui::RichText::new(crate::i18n::tr(ui.ctx(), label)).font(theme::bold(12.0)));
                ui.horizontal_wrapped(|ui| {
                    for a in deckcraft_model::anim::ANIMATIONS.iter().filter(|a| a.2 == cls) {
                        let (r, resp) = ui.allocate_exact_size(MENU_TILE, Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(r, CornerRadius::same(4), Tokens::get(ui.ctx()).hover);
                        }
                        paint_anim_tile(ui.painter(), r.shrink(2.0), a.1, a.2, true);
                        // A name cut short in its tile is whole in the tooltip and to a screen reader.
                        let name = crate::i18n::tr(ui.ctx(), a.1).into_owned();
                        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.as_str()));
                        if resp.on_hover_text(name.as_str()).clicked() {
                            if a.0 == "customPath" {
                                draw_path(app, ui, deckcraft_engine::tools::MOTION_PATH_REPLACE);
                            } else {
                                run(app, "animation.set", json!({"effect": a.0, "class": a.2.xml()}));
                            }
                            ui.close();
                        }
                    }
                });
            }
        });
        let effect_rows = cur.as_ref().map(|c| animation_effect_rows(&c.effect, c.class, Some(c.option.as_str()))).unwrap_or_default();
        let effect = cur.as_ref().map(|c| c.effect.as_str()).unwrap_or_default();
        let build = cur.as_ref().map(|c| text_build_id(c.text_build));
        let build_rows = marked_options(&["asOne", "byParagraph"], build);
        let r = big_button(ui, Icon::EffectOptions, "Effect\nOptions", !effect_rows.is_empty());
        egui::Popup::menu(&r).show(|ui| {
            for &(o, on) in &effect_rows {
                if ui.selectable_label(on, crate::i18n::tl(ui, &animation_option_label(effect, o)).into_owned()).clicked() {
                    run(app, "animation.options", json!({"option": o}));
                    ui.close();
                }
            }
            ui.separator();
            for &(id, on) in &build_rows {
                let label = if id == "byParagraph" { "By Paragraph" } else { "As One Object" };
                if ui.selectable_label(on, crate::i18n::tr(ui.ctx(), label)).clicked() {
                    run(app, "animation.options", json!({"textBuild": id}));
                    ui.close();
                }
            }
        });
    });
    group(ui, |ui| {
        let r = big_button(ui, Icon::AddAnimation, "Add\nAnimation", has_sel);
        // Every effect in one column is taller than a 1440p screen, so cap the height and scroll (#1370).
        // The menu opens under the title bar and the ribbon; keep that chrome out of the cap.
        let max_h = (r.ctx.viewport_rect().height() - 160.0).max(120.0);
        egui::Popup::menu(&r).width(260.0).show(|ui| {
            egui::ScrollArea::vertical().id_salt("add_animation").max_height(max_h).show(ui, |ui| {
                for a in deckcraft_model::anim::ANIMATIONS.iter().filter(|a| a.2 != AnimClass::Media) {
                    if ui
                        .button(format!(
                            "{} — {}",
                            crate::i18n::tr(ui.ctx(), a.1),
                            crate::i18n::tr(
                                ui.ctx(),
                                match a.2 {
                                    AnimClass::Entrance => "Entrance",
                                    AnimClass::Emphasis => "Emphasis",
                                    AnimClass::Exit => "Exit",
                                    _ => "Motion",
                                }
                            )
                        ))
                        .clicked()
                    {
                        if a.0 == "customPath" {
                            draw_path(app, ui, deckcraft_engine::tools::MOTION_PATH);
                        } else {
                            run(app, "animation.add", json!({"effect": a.0, "class": a.2.xml()}));
                        }
                    }
                }
            });
        });
        big(app, ui, Icon::AnimationPane, "Animation\nPane", "view.pane", json!({"pane": "animation"}));
        let r = big_button(ui, Icon::Trigger, "Trigger", cur.is_some());
        egui::Popup::menu(&r).show(|ui| {
            if ui.button(crate::i18n::tr(ui.ctx(), "On Click of… (none)")).clicked() {
                run(app, "animation.timing", json!({"trigger": null}));
            }
            let shapes: Vec<(u32, String)> =
                app.session.active().map(|d| d.shapes().iter().map(|s| (s.id.0, s.name.clone())).collect()).unwrap_or_default();
            for (id, name) in shapes {
                if ui.button(crate::i18n::current(ui.ctx()).fill("On Click of {name}", &[("name", &name)])).clicked() {
                    run(app, "animation.timing", json!({"trigger": id}));
                }
            }
        });
        let on = app.session.anim_painter.is_some();
        let en = enabled(app, "animation.painter");
        let r = big_toggle(ui, Icon::AnimationPainter, "Animation\nPainter", en, on);
        let r = r.on_hover_text(crate::i18n::tl(ui, "Animation Painter (double-click to keep it on)"));
        if r.double_clicked() {
            run(app, "animation.painter", json!({"sticky": true}));
        } else if r.clicked() {
            if on {
                app.session.anim_painter = None;
            } else {
                run(app, "animation.painter", json!({}));
            }
        }
    });
    group(ui, |ui| {
        rows(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(crate::i18n::tr(ui.ctx(), "Start:"));
                let s = cur.as_ref().map(|c| match c.start {
                    deckcraft_model::AnimStart::OnClick => "On Click",
                    deckcraft_model::AnimStart::WithPrevious => "With Previous",
                    deckcraft_model::AnimStart::AfterPrevious => "After Previous",
                });
                dropdown(ui, "Start", s.unwrap_or(""), 112.0, cur.is_some(), |ui| {
                    for (l, v) in [("On Click", "onClick"), ("With Previous", "withPrevious"), ("After Previous", "afterPrevious")] {
                        if ui.button(crate::i18n::tl(ui, l)).clicked() {
                            run(app, "animation.timing", json!({"start": v}));
                            ui.close();
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(crate::i18n::tr(ui.ctx(), "Duration:"));
                if let Some(v) =
                    widgets::spinner(ui, "adur", "Duration", cur.as_ref().map(|c| c.duration_ms as f64 / 1000.0).unwrap_or(0.5), 0.25, "", 46.0)
                {
                    run(app, "animation.timing", json!({"duration": (v.max(0.0) * 1000.0).round() as u64}));
                }
            });
            ui.horizontal(|ui| {
                ui.label(crate::i18n::tr(ui.ctx(), "Delay:"));
                if let Some(v) =
                    widgets::spinner(ui, "adelay", "Delay", cur.as_ref().map(|c| c.delay_ms as f64 / 1000.0).unwrap_or(0.0), 0.25, "", 46.0)
                {
                    run(app, "animation.timing", json!({"delay": (v.max(0.0) * 1000.0).round() as u64}));
                }
            });
        });
    });
}

/// Custom Path: the next clicks on the slide place the path's points.
fn draw_path(app: &mut SlideApp, ui: &Ui, tool: &str) {
    app.session.set_tool(deckcraft_engine::ToolKind::Shape { preset: tool.into() });
    app.set_status(crate::i18n::tl(ui, "Click to place the points of the path, or drag to draw it. Press Enter or double-click to finish."));
}

pub fn paint_anim_tile(p: &egui::Painter, r: Rect, label: &str, class: AnimClass, enabled: bool) {
    let t = Tokens::get(p.ctx());
    let icon = match class {
        AnimClass::Entrance => Icon::AnimEntrance,
        AnimClass::Emphasis => Icon::AnimEmphasis,
        AnimClass::Exit => Icon::AnimExit,
        _ => Icon::AnimPath,
    };
    icons::paint(p, Rect::from_center_size(pos2(r.center().x, r.min.y + 18.0), vec2(28.0, 28.0)), icon, t.text, !enabled);
    // The name never leaves the tile: one too long for it ends in "…" (a translation may be
    // twice as long as the English it stands for), so it can't run into its neighbour's.
    let colour = if enabled { t.text } else { t.text_faint };
    let mut job = egui::text::LayoutJob::simple_singleline(crate::i18n::tr(p.ctx(), label).into_owned(), tile_font(), colour);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width());
    let name = p.layout_job(job);
    p.galley(pos2(r.center().x - name.size().x / 2.0, r.max.y - 8.0 - name.size().y / 2.0), name, colour);
}

/// The font of a tile's name.
fn tile_font() -> egui::FontId {
    theme::font(10.0)
}

/// A tile of the strip's gallery, before its name widens it: as upstream's gallery draws it.
const TILE: egui::Vec2 = vec2(50.0, 56.0);
/// The widest a tile of the strip gets for a long name.
const TILE_MAX_W: f32 = 96.0;
/// A tile of the gallery's menu, which holds every effect: wide enough for most names.
const MENU_TILE: egui::Vec2 = vec2(72.0, 54.0);

/// The strip's gallery of effects (name, class): each tile as wide as its name in the interface
/// language needs, so the names stand whole and apart. Returns the tile clicked.
fn effect_tiles(ui: &mut Ui, effects: &[(&str, AnimClass)], selected: Option<usize>, enabled: bool) -> Option<usize> {
    let t = Tokens::get(ui.ctx());
    // NexusOffice WPS strip: tiles taller than its two rows shrink to fit, as `widgets::gallery`'s.
    let scale = (widgets::content_h(ui) / TILE.y).min(1.0);
    let mut clicked = None;
    for (i, (label, class)) in effects.iter().enumerate() {
        let name = crate::i18n::tr(ui.ctx(), label).into_owned();
        // The tile draws its picture and name 3 or 4 px in; the rest keeps the names apart.
        let name_w = ui.fonts_mut(|f| f.layout_no_wrap(name.clone(), tile_font(), t.text).size().x);
        let w = (name_w + 10.0).ceil().clamp(TILE.x * scale, TILE_MAX_W);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, TILE.y * scale), Sense::click());
        let painter = ui.painter_at(rect.expand(2.0));
        let sel = selected == Some(i);
        let (frame, inner) = widgets::tile_boxes(ui, rect);
        if sel || resp.hovered() {
            painter.rect_filled(frame, CornerRadius::same(4), if sel { t.selected } else { t.hover });
        }
        paint_anim_tile(&painter, inner, label, *class, enabled);
        if sel {
            painter.rect_stroke(frame, CornerRadius::same(4), egui::Stroke::new(1.5, t.accent), egui::StrokeKind::Inside);
        }
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, sel, name.as_str()));
        if resp.on_hover_text(name.as_str()).clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// The stored id is the one marked row. Every other id stays unmarked.
pub(super) fn marked_options<'a>(options: &'a [&'a str], current: Option<&str>) -> Vec<(&'a str, bool)> {
    options.iter().copied().map(|o| (o, current == Some(o))).collect()
}

/// One row of Animations ▸ Effect Options for the selected effect.
pub(super) fn animation_effect_rows(effect: &str, class: AnimClass, current: Option<&str>) -> Vec<(&'static str, bool)> {
    let opts = deckcraft_model::anim::animation_info(effect, class).map(|x| x.5).unwrap_or(&[]);
    marked_options(opts, current)
}

fn animation_option_label(effect: &str, option: &str) -> String {
    let direction = match option {
        "b" => Some("From Bottom"),
        "lb" => Some("From Bottom-Left"),
        "l" => Some("From Left"),
        "lt" => Some("From Top-Left"),
        "t" => Some("From Top"),
        "rt" => Some("From Top-Right"),
        "r" => Some("From Right"),
        "rb" => Some("From Bottom-Right"),
        _ => None,
    };
    if matches!(effect, "fly" | "flyOut" | "wipe" | "wipeOut" | "peek" | "peekOut" | "crawl" | "crawlOut")
        && let Some(label) = direction
    {
        if matches!(effect, "flyOut" | "peekOut" | "crawlOut") {
            return label.replacen("From", "To", 1);
        }
        return label.into();
    }

    match (effect, option) {
        ("float" | "floatOut", "u") => "Up".into(),
        ("float" | "floatOut", "d") => "Down".into(),
        ("split" | "splitOut", "horzIn") => "Horizontal In".into(),
        ("split" | "splitOut", "horzOut") => "Horizontal Out".into(),
        ("split" | "splitOut", "vertIn") => "Vertical In".into(),
        ("split" | "splitOut", "vertOut") => "Vertical Out".into(),
        ("shape" | "shapeOut", o) if o.ends_with("In") => format!("{} In", title_first(shape_option_name(o))),
        ("shape" | "shapeOut", o) if o.ends_with("Out") => format!("{} Out", title_first(shape_option_name(o))),
        ("wheel" | "wheelOut", "1") => "1 Spoke".into(),
        ("wheel" | "wheelOut", n) => format!("{n} Spokes"),
        ("box" | "boxOut" | "circle" | "diamond" | "diamondOut", "in") => format!("{} In", title_first(effect.trim_end_matches("Out"))),
        ("box" | "boxOut" | "circle" | "diamond" | "diamondOut", "out") => format!("{} Out", title_first(effect.trim_end_matches("Out"))),
        ("zoom" | "zoomOut", "in") => "Zoom In".into(),
        ("zoom" | "zoomOut", "out") => "Zoom Out".into(),
        ("strips" | "stripsOut", "lu") => "Left Up".into(),
        ("strips" | "stripsOut", "ru") => "Right Up".into(),
        ("strips" | "stripsOut", "ld") => "Left Down".into(),
        ("strips" | "stripsOut", "rd") => "Right Down".into(),
        (_, "horz") => "Horizontal".into(),
        (_, "vert") => "Vertical".into(),
        (_, "across") => "Across".into(),
        (_, "down") => "Down".into(),
        (_, "up") => "Up".into(),
        (_, "right") => "Right".into(),
        (_, "left") => "Left".into(),
        (_, "clockwise") => "Clockwise".into(),
        (_, "counterClockwise") => "Counterclockwise".into(),
        (_, "in") => "In".into(),
        (_, "out") => "Out".into(),
        (_, other) => super::transitions::option_label(other),
    }
}

fn shape_option_name(option: &str) -> &str {
    option.strip_suffix("In").or_else(|| option.strip_suffix("Out")).unwrap_or(option)
}

fn title_first(value: &str) -> String {
    let mut chars = value.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

pub(super) fn text_build_id(build: deckcraft_model::anim::TextBuild) -> &'static str {
    match build {
        deckcraft_model::anim::TextBuild::ByParagraph => "byParagraph",
        deckcraft_model::anim::TextBuild::ByWord => "byWord",
        deckcraft_model::anim::TextBuild::ByLetter => "byLetter",
        deckcraft_model::anim::TextBuild::AsOne => "asOne",
    }
}

#[cfg(test)]
mod animation_option_label_tests {
    use super::animation_option_label;
    use deckcraft_model::anim::ANIMATIONS;

    #[test]
    fn labels_every_animation_gallery_option_without_changing_its_code() {
        for &(effect, _, _, _, _, options) in ANIMATIONS {
            for &option in options {
                let label = animation_option_label(effect, option);
                assert!(!label.is_empty(), "{effect}/{option}");
                assert_ne!(label, option, "raw option shown for {effect}/{option}");
                assert!(crate::i18n::Language::Vi.lookup(&label).is_some(), "no Vietnamese for {label:?}");
            }
        }
        assert_eq!(animation_option_label("fly", "lb"), "From Bottom-Left");
        assert_eq!(animation_option_label("flyOut", "rt"), "To Top-Right");
        assert_eq!(animation_option_label("flyOut", "b"), "To Bottom");
        assert_eq!(animation_option_label("peekOut", "l"), "To Left");
        assert_eq!(animation_option_label("wipe", "b"), "From Bottom");
        assert_eq!(animation_option_label("wheel", "1"), "1 Spoke");
        assert_eq!(animation_option_label("split", "vertOut"), "Vertical Out");
        assert_eq!(animation_option_label("shape", "circleIn"), "Circle In");
        assert_eq!(animation_option_label("diamond", "out"), "Diamond Out");
        assert_eq!(animation_option_label("diamondOut", "in"), "Diamond In");
        assert_eq!(animation_option_label("diamondOut", "out"), "Diamond Out");
        assert_eq!(animation_option_label("strips", "lu"), "Left Up");
        assert_eq!(animation_option_label("strips", "ru"), "Right Up");
        assert_eq!(animation_option_label("strips", "ld"), "Left Down");
        assert_eq!(animation_option_label("strips", "rd"), "Right Down");
        assert_eq!(animation_option_label("crawl", "b"), "From Bottom");
        assert_eq!(animation_option_label("crawl", "l"), "From Left");
        assert_eq!(animation_option_label("crawl", "t"), "From Top");
        assert_eq!(animation_option_label("crawl", "r"), "From Right");
        assert_eq!(animation_option_label("crawlOut", "l"), "To Left");
        assert_eq!(animation_option_label("crawlOut", "r"), "To Right");
        assert_eq!(animation_option_label("plus", "in"), "In");
        assert_eq!(animation_option_label("plus", "out"), "Out");
        assert_eq!(animation_option_label("changeFontSize", "increase"), "Increase");
        assert_eq!(animation_option_label("changeFontSize", "decrease"), "Decrease");
    }
}
