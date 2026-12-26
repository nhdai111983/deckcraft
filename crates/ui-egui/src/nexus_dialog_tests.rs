//! NexusOffice: the dialogs' common look ([`crate::nexus_dialog`]) — visible input frames in the
//! Nexus theme, dialogs as tall as their content — and Insert › Equation driven like a person.

use deckcraft_engine::Session;
use egui::Color32;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use serde_json::json;

use crate::i18n::Language;
use crate::theme::{self, Tokens, contrast_ratio};
use crate::{Services, SlideApp};

type H = Harness<'static, SlideApp>;

/// Nexus Slide as a NexusOffice tab (WPS layout, embedded) in `lang`, with `dialog` open.
fn harness(lang: Language, dialog: &str) -> H {
    let mut session = Session::new();
    session.execute("file.new", &json!({})).unwrap();
    let mut a = SlideApp::new(session, Services::default());
    a.wps = true;
    a.embedded = true;
    a.ui.language = lang;
    let mut h = Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_max_steps(64).build_ui_state(
        |ui, app: &mut SlideApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(12);
    h.state_mut().dialog = Some(crate::dialogs::Dialog::new(dialog));
    h.run_steps(6);
    h
}

fn shape_count(h: &H) -> usize {
    h.state().session.active().and_then(|d| d.current_slide()).map_or(0, |s| s.shapes.len())
}

fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

fn drawn(h: &H) -> Vec<String> {
    let mut out = Vec::new();
    for s in &h.output().shapes {
        texts(&s.shape, &mut out);
    }
    out
}

/// The lowest widget named `label` (the dialog's button, not the ribbon tab "Chèn" above it).
fn button<'a>(h: &'a H, label: &'a str) -> egui_kittest::Node<'a> {
    h.query_all_by_label(label).max_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y)).unwrap_or_else(|| panic!("no {label:?}"))
}

fn type_text(h: &mut H, text: &str) {
    h.input_mut().events.push(egui::Event::Text(text.into()));
    h.run_steps(2);
}

/// The lines of a wrapped sentence stand clear of each other: the marks under one ("ộ", "ệ") don't
/// touch those over the next ("Ấ", "ẫ").
#[test]
fn a_dialogs_sentences_have_room_between_their_lines() {
    let long = "Ộ ệ Ấ ẫ ".repeat(40);
    for (id, params) in
        [("keepInk", json!({})), ("reuseSlides", json!({"path": "a.pptx", "error": long})), ("altText", json!({})), ("encrypt", json!({}))]
    {
        let mut h = harness(Language::Vi, "none");
        let mut d = crate::dialogs::Dialog::new(id);
        d.params = params;
        h.state_mut().dialog = Some(d);
        h.run_steps(6);
        let mut wrapped = 0;
        for s in &h.output().shapes {
            let egui::Shape::Text(t) = &s.shape else { continue };
            for (a, b) in t.galley.rows.iter().zip(t.galley.rows.iter().skip(1)) {
                let (above, below) = (a.row.visuals.mesh_bounds.translate(a.pos.to_vec2()), b.row.visuals.mesh_bounds.translate(b.pos.to_vec2()));
                if above.is_positive() && below.is_positive() {
                    wrapped += 1;
                    assert!(above.bottom() < below.top(), "{id}: {:?}: {above:?} and {below:?}", t.galley.text());
                }
            }
        }
        assert!(wrapped > 0, "{id} has a wrapped sentence");
    }
}

/// The input of Insert › Equation has the keyboard when the dialog opens: typing goes straight in.
#[test]
fn the_equation_input_has_focus_when_the_dialog_opens() {
    let mut h = harness(Language::Vi, "equation");
    let input = h.get_by_role(egui::accesskit::Role::TextInput);
    assert!(input.is_focused(), "the equation input has the keyboard focus");
    type_text(&mut h, "a^2+b^2=c^2");
    let d = h.state().dialog.as_ref().expect("still open");
    assert_eq!(d.fields.get("eq").map(String::as_str), Some("a^2+b^2=c^2"));
}

/// Enter inserts the equation (one text box, pretty-printed); Esc closes without inserting; an
/// empty equation can't be inserted (Chèn is disabled and Enter does nothing).
#[test]
fn enter_inserts_the_equation_esc_cancels_and_empty_inserts_nothing() {
    let mut h = harness(Language::Vi, "equation");
    let before = shape_count(&h);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.state().dialog.is_some(), "Enter on an empty equation keeps the dialog open");
    assert_eq!(shape_count(&h), before);
    assert!(button(&h, "Chèn").accesskit_node().is_disabled(), "Chèn is disabled while the equation is empty");
    assert!(h.get_by_role(egui::accesskit::Role::TextInput).is_focused(), "the input keeps the keyboard");

    type_text(&mut h, "x^2");
    assert!(!button(&h, "Chèn").accesskit_node().is_disabled(), "Chèn is enabled once there is an equation");
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert!(h.state().dialog.is_none(), "Enter inserts and closes");
    assert_eq!(shape_count(&h), before + 1);
    let st = h.state().session.active().unwrap();
    let text = st.current_slide().unwrap().shapes.last().and_then(|s| s.text.as_ref()).map(|t| t.text()).unwrap_or_default();
    assert_eq!(text, "x²");

    let mut h = harness(Language::Vi, "equation");
    let before = shape_count(&h);
    type_text(&mut h, "y=mx+b");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "Esc closes the dialog");
    assert_eq!(shape_count(&h), before, "Esc inserts nothing");
}

/// The dialog shows what will be inserted, live, under the input.
#[test]
fn the_equation_dialog_previews_the_result() {
    let mut h = harness(Language::Vi, "equation");
    type_text(&mut h, "a^2+b^2=c^2");
    h.run_steps(2);
    let shown = drawn(&h);
    assert!(shown.iter().any(|t| t == "Xem trước: a²+b²=c²"), "{shown:?}");
    // Exponents: a sign and digits, or one letter; what follows stays on the line.
    let mut h = harness(Language::Vi, "equation");
    type_text(&mut h, "x^-12+y^n*2");
    let shown = drawn(&h);
    assert!(shown.iter().any(|t| t == "Xem trước: x⁻¹²+yⁿ·2"), "{shown:?}");
}

/// Every text input in the Nexus theme (light, dark, any accent) has a visible 1 px frame: a
/// stroke that isn't transparent, differs from the field and the dialog behind it and reads at
/// 3:1 against both (WCAG non-text contrast); focused, the frame is the accent.
#[test]
fn text_inputs_have_a_visible_frame_in_the_nexus_theme() {
    let mut palettes = vec![Tokens::light(), Tokens::dark()];
    for c in theme::ACCENT_PRESETS.iter().map(|p| p.1).chain([Color32::WHITE, Color32::BLACK, Color32::YELLOW]) {
        palettes.push(theme::with_accent(Tokens::light(), c));
        palettes.push(theme::with_accent(Tokens::dark(), c));
    }
    for t in palettes {
        let ctx = egui::Context::default();
        theme::apply(&ctx, &t);
        let v = ctx.global_style().visuals.clone();
        let field = v.text_edit_bg_color();
        for (state, stroke) in [("inactive", v.widgets.inactive.bg_stroke), ("hovered", v.widgets.hovered.bg_stroke), ("focused", v.selection.stroke)]
        {
            assert!(stroke.width >= 1.0, "dark={} {state}: width {}", t.dark, stroke.width);
            assert_ne!(stroke.color.a(), 0, "dark={} {state}: transparent", t.dark);
            assert_ne!(stroke.color, field, "dark={} {state}: the frame is the field's colour", t.dark);
            assert_ne!(stroke.color, v.window_fill, "dark={} {state}: the frame is the dialog's colour", t.dark);
            for (what, bg) in [("field", field), ("dialog", v.window_fill)] {
                let r = contrast_ratio(stroke.color, bg);
                assert!(r >= 3.0, "dark={} accent={:?} {state} frame on {what}: {r:.2}", t.dark, t.accent);
            }
        }
        // The focused frame is the accent, or the accent shaded towards the text colour to read.
        let f = v.selection.stroke.color;
        let toward = |c: u8, a: u8| if t.dark { c >= a } else { c <= a };
        assert!(
            toward(f.r(), t.accent.r()) && toward(f.g(), t.accent.g()) && toward(f.b(), t.accent.b()),
            "dark={} {f:?} vs accent {:?}",
            t.dark,
            t.accent
        );
        // Text selected in a field stays readable on the selection's fill.
        let r = contrast_ratio(v.selection.stroke.color, v.selection.bg_fill);
        assert!(r >= 4.5, "dark={} accent={:?}: selected text {r:.2}", t.dark, t.accent);
    }
}

/// What the frame actually painted: the Equation dialog's input is drawn with a visible stroke.
#[test]
fn the_equation_input_is_painted_with_a_frame() {
    let h = harness(Language::Vi, "equation");
    let input = h.get_by_role(egui::accesskit::Role::TextInput).rect();
    let field = h.ctx.global_style().visuals.text_edit_bg_color();
    let mut framed = false;
    fn walk(s: &egui::Shape, f: &mut dyn FnMut(&egui::epaint::RectShape)) {
        match s {
            egui::Shape::Rect(r) => f(r),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, f)),
            _ => {}
        }
    }
    for s in &h.output().shapes {
        walk(&s.shape, &mut |r| {
            if r.rect.expand(2.0).contains_rect(input)
                && r.rect.width() < input.width() + 12.0
                && r.stroke.width >= 1.0
                && r.stroke.color.a() > 0
                && r.stroke.color != field
            {
                framed = true;
            }
        });
    }
    assert!(framed, "no visible frame around the input at {input:?}");
}

/// The dialog's buttons are one group in the middle of `window`.
fn assert_in_the_middle(window: egui::Rect, buttons: &[egui::Rect]) {
    let group = buttons.iter().fold(egui::Rect::NOTHING, |a, b| a.union(*b));
    let off = group.center().x - window.center().x;
    assert!(off.abs() <= 1.5, "{off:.1} px from the middle: {buttons:?} in {window:?}");
}

/// The dialog is as tall as its content: no empty band, the buttons sit right under the input, in
/// the middle.
#[test]
fn the_equation_dialog_is_as_tall_as_its_content() {
    let h = harness(Language::Vi, "equation");
    let window = h.ctx.memory(|m| m.area_rect(egui::Id::unique(("dialog", "equation".to_string())))).expect("the dialog is drawn");
    let cancel = button(&h, "Hủy").rect();
    let insert = button(&h, "Chèn").rect();
    let input = h.get_by_role(egui::accesskit::Role::TextInput).rect();
    assert!(window.height() < 260.0, "the dialog is {:.0} px tall", window.height());
    assert!(window.bottom() - insert.bottom() <= 24.0, "{:.0} px under the buttons", window.bottom() - insert.bottom());
    assert!(insert.top() - input.bottom() <= 72.0, "{:.0} px between the input and the buttons", insert.top() - input.bottom());
    assert_in_the_middle(window, &[insert, cancel]);
    assert!(insert.right() <= cancel.left() && (cancel.center().y - insert.center().y).abs() < 1.0, "Chèn, then Hủy, on one line");
    assert!(
        (cancel.height() - insert.height()).abs() < 0.5 && cancel.width() >= 72.0 && insert.width() >= 72.0,
        "the same height and a minimum width"
    );
}

/// Insert › Date and Time in the Vietnamese interface: Tiếng Việt is the default language (the
/// choices are Tiếng Việt and English), the formats are Vietnamese, no "listed for English" note,
/// and OK inserts an automatic field in vi-VN. In English the default stays English (US).
#[test]
fn date_and_time_starts_in_the_interface_language() {
    let mut h = harness(Language::Vi, "dateTime");
    // Upstream names the list "Language" and gives the language as its value.
    let _ = h.get_by_value("Tiếng Việt");
    let now = deckcraft_text::datetime::DateTime::now_local().unwrap();
    let long = deckcraft_text::datetime::field_text("datetime2", Some("vi-VN"), now).unwrap();
    let shown = drawn(&h);
    assert!(shown.contains(&long), "{long:?} in {shown:?}");
    assert!(!shown.iter().any(|t| t.contains("AM") || t.contains("PM") || t.contains("Monday") || t.contains("tiếng Anh")), "{shown:?}");
    h.get_by_label(&long).click();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(4);
    assert!(h.state().dialog.is_none(), "OK inserts and closes");
    let st = h.state().session.active().unwrap();
    let run = st
        .current_slide()
        .unwrap()
        .shapes
        .iter()
        .filter_map(|x| x.text.as_ref())
        .flat_map(|t| t.paragraphs.iter().flat_map(|p| p.runs.iter()))
        .find(|r| matches!(r.kind, deckcraft_model::text::RunKind::Field { ref field } if field == "datetime2"))
        .cloned()
        .expect("a date field");
    assert_eq!(run.props.lang.as_deref(), Some("vi-VN"));
    assert_eq!(run.text, long);

    let h = harness(Language::En, "dateTime");
    assert!(h.query_all_by_value("English (United States)").next().is_some());
    assert_eq!(crate::dialogs::date_default_lang(Language::En), "en-US");
    assert_eq!(crate::dialogs::date_default_lang(Language::Vi), "vi-VN");
}

/// Every Insert dialog is as tall as its content: its lowest button sits at the bottom edge.
#[test]
fn insert_dialogs_end_right_under_their_buttons() {
    for (id, main, cancel) in [
        ("dateTime", "OK", "Hủy"),
        ("equation", "Chèn", "Hủy"),
        ("symbol", "Đóng", "Đóng"),
        ("hyperlink", "OK", "Hủy"),
        ("headerFooter", "Áp dụng cho tất cả", "Hủy"),
        ("table", "Chèn", "Hủy"),
        ("zoom", "OK", "Hủy"),
        ("trim", "OK", "Hủy"),
    ] {
        let h = harness(Language::Vi, id);
        let window = h.ctx.memory(|m| m.area_rect(egui::Id::unique(("dialog", id.to_string())))).expect("the dialog is drawn");
        let main_rect = button(&h, main).rect();
        assert!(window.bottom() - main_rect.bottom() <= 24.0, "{id}: {:.0} px under {main:?}", window.bottom() - main_rect.bottom());
        assert_in_the_middle(window, &[main_rect, button(&h, cancel).rect()]);
    }
}

/// The dialog `id` (Vietnamese), with `fields` set before it is drawn again.
fn dialog_with(id: &str, fields: &[(&str, &str)]) -> H {
    let mut h = harness(Language::Vi, id);
    if let Some(d) = h.state_mut().dialog.as_mut() {
        for (k, v) in fields {
            d.fields.insert((*k).into(), (*v).into());
        }
    }
    h.run_steps(6);
    h
}

fn dialog_rect(h: &H, id: &str) -> egui::Rect {
    h.ctx.memory(|m| m.area_rect(egui::Id::unique(("dialog", id.to_string())))).expect("the dialog is drawn")
}

/// The rectangles drawn in this frame, with their fill and frame.
fn boxes(h: &H) -> Vec<egui::epaint::RectShape> {
    fn walk(s: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
        match s {
            egui::Shape::Rect(r) => out.push(r.clone()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|s| walk(&s.shape, &mut out));
    out
}

/// In a form dialog every field starts and ends at the same two edges, reaches the dialog's right
/// margin, is tall enough for Vietnamese marks and shares its label's centre line.
#[test]
fn form_fields_line_up_with_each_other_and_their_labels() {
    use egui::accesskit::Role;
    for (id, fields) in [
        ("find", &[("replace", "1")][..]),
        ("hyperlink", &[]),
        ("table", &[]),
        ("slideSize", &[]),
        ("headerFooter", &[]),
        ("sizePosition", &[]),
        ("encrypt", &[]),
        ("customShow", &[]),
        ("trim", &[]),
        ("tabs", &[]),
    ] {
        let h = dialog_with(id, fields);
        let window = dialog_rect(&h, id);
        let inside = |r: egui::Rect| window.contains_rect(r);
        let inputs: Vec<egui::Rect> = [Role::TextInput, Role::PasswordInput]
            .into_iter()
            .flat_map(|r| h.query_all_by_role(r).map(|n| n.rect()))
            .filter(|r| inside(*r))
            .collect();
        assert!(inputs.len() >= 2, "{id}: {inputs:?}");
        let first = inputs[0];
        for r in &inputs {
            assert!((r.left() - first.left()).abs() <= 1.0 && (r.right() - first.right()).abs() <= 1.0, "{id}: {r:?} beside {first:?}");
            assert!((window.right() - r.right() - super::GAP_L).abs() <= 2.0, "{id}: {r:?} ends short of {window:?}");
            assert!(r.height() >= 24.0, "{id}: {r:?} is too low");
        }
        for l in h.query_all_by_role(Role::Label).map(|n| n.rect()).filter(|r| inside(*r) && r.right() < first.left()) {
            if let Some(f) = inputs.iter().find(|f| f.y_range().contains(l.center().y)) {
                assert!((f.center().y - l.center().y).abs() <= 1.0, "{id}: label {l:?} and field {f:?}");
            }
        }
    }
}

/// Find and Replace: the buttons are in the shared footer, Find Next first, Close last.
#[test]
fn find_and_replace_ends_in_the_shared_footer() {
    let h = dialog_with("find", &[("replace", "1"), ("text", "a")]);
    let window = dialog_rect(&h, "find");
    let rects: Vec<egui::Rect> = ["Tìm tiếp", "Thay thế", "Thay thế tất cả", "Đóng"].iter().map(|l| button(&h, l).rect()).collect();
    for pair in rects.windows(2) {
        assert!(pair[0].right() < pair[1].left() && (pair[0].center().y - pair[1].center().y).abs() < 1.0, "{rects:?}");
    }
    assert!(rects.iter().all(|r| window.contains_rect(*r)), "{rects:?} in {window:?}");
    assert_in_the_middle(window, &rects);
}

/// Check boxes are white with a frame in a dialog, on the ribbon and in a ribbon menu (whose own
/// styles have no frames): the grey, frameless ones read as disabled.
#[test]
fn check_boxes_have_the_field_colour_and_a_frame_everywhere() {
    use egui::accesskit::Role;
    let check = |h: &H, place: &str| {
        let t = Tokens::light();
        let boxes = boxes(h);
        let mut n = 0;
        for c in h.query_all_by_role(Role::CheckBox).filter(|c| !c.accesskit_node().is_disabled()).map(|c| c.rect()) {
            let drawn = boxes.iter().any(|b| {
                b.rect.width() < 20.0
                    && c.expand(2.0).contains_rect(b.rect)
                    && b.fill == t.field_bg
                    && b.stroke.width >= 1.0
                    && contrast_ratio(b.stroke.color, t.field_bg) >= 3.0
            });
            assert!(drawn, "{place}: no white framed box at {c:?}");
            n += 1;
        }
        assert!(n > 0, "{place}: no check boxes");
    };
    check(&harness(Language::Vi, "setupShow"), "dialog");
    let mut h = harness(Language::Vi, "none");
    h.state_mut().dialog = None;
    h.state_mut().ui.tab = "Slide Show".into();
    h.run_steps(8);
    check(&h, "ribbon");
    h.state_mut().ui.tab = "Insert".into();
    h.run_steps(8);
    h.get_by_label("Thu phóng").click();
    h.run_steps(6);
    check(&h, "menu");
    let shown = drawn(&h);
    for english in ["Slide Zoom", "Section Zoom", "Summary Zoom"] {
        assert!(!shown.iter().any(|s| s == english), "{english} is in English");
    }
}

/// The Icons gallery's groups and icons, and the layout pictures' sample text, are Vietnamese.
#[test]
fn galleries_show_no_english_in_vietnamese() {
    for icon in deckcraft_engine::icons::icons() {
        assert!(Language::Vi.lookup(icon.category).is_some(), "group {}", icon.category);
        assert!(Language::Vi.lookup(&format!("icon.{}", icon.name)).is_some(), "icon {}", icon.name);
    }
    let mut s = Session::new();
    s.execute("file.new", &json!({})).unwrap();
    let doc = s.active().unwrap().doc.clone();
    let vi = crate::ribbon::localized_layouts(&doc, Language::Vi);
    let texts = |d: &deckcraft_model::Presentation| -> Vec<String> {
        d.masters
            .iter()
            .take(1)
            .flat_map(|m| m.shapes.iter().chain(m.layouts.iter().flat_map(|l| l.shapes.iter())))
            .filter_map(|s| s.text.as_ref().map(|t| t.text()))
            .collect()
    };
    assert!(texts(&doc).iter().any(|t| t.contains("Click to edit")), "the presentation keeps its own text");
    assert!(!texts(&vi).iter().any(|t| t.contains("Click to edit")), "{:?}", texts(&vi));
    // The picture is drawn from the Vietnamese text (the master's own: the built-in layouts hold
    // none, an imported file's do).
    let draw = |d: &deckcraft_model::Presentation| {
        let opts = deckcraft_render::RenderOpts { scale: 0.5, edit: true, ..Default::default() };
        deckcraft_render::render_layout(d, 0, None, &opts).pixels
    };
    let vietnamese = draw(&vi);
    assert!(vietnamese.iter().any(|byte| *byte < 128), "a blank picture: no dark text on the white page");
    assert!(draw(&doc) != vietnamese, "the picture kept the English text");
}

/// Share's icon is drawn in the button's text colour alone: its blue dots didn't read on the accent.
#[test]
fn the_share_icon_has_one_colour() {
    let ink = Color32::WHITE;
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let r = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(24.0, 24.0));
        crate::icons::paint_mono(ui.painter(), r, crate::icons::Icon::Share, ink);
    });
    out.textures_delta.clear();
    let mut dots = 0;
    for s in out.shapes.drain(..) {
        if let egui::Shape::Circle(c) = s.shape {
            assert_eq!(c.fill, ink);
            dots += 1;
        }
    }
    assert!(dots >= 3, "{dots} dots");
}

/// Full-screen Slide Show: the controls stand inside their own opaque background, inside the
/// window, whatever its size; the host can tell a show is running.
#[test]
fn the_slide_show_controls_stay_inside_their_background() {
    for size in [egui::vec2(1440.0, 900.0), egui::vec2(1600.0, 860.0), egui::vec2(420.0, 700.0)] {
        let mut h = harness(Language::Vi, "none");
        h.state_mut().dialog = None;
        h.set_size(size);
        h.run_steps(4);
        assert!(!h.state().is_presenting());
        h.state_mut().start_show(0, false);
        h.run_steps(3);
        assert!(h.state().is_presenting());
        for x in [300.0, 320.0] {
            h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(x, 300.0)));
            h.run_steps(2);
        }
        let buttons: Vec<egui::Rect> = ["◀", "▶", "Đen", "Trắng", "Kết thúc"].iter().map(|l| h.get_by_label(l).rect()).collect();
        let all = buttons.iter().copied().reduce(|a, b| a.union(b)).unwrap();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        let pill = boxes(&h)
            .into_iter()
            .find(|b| b.rect.contains_rect(all) && b.rect.height() < 60.0 && b.fill.a() == 255)
            .unwrap_or_else(|| panic!("{size:?}: no opaque background around {all:?}"));
        assert!(screen.contains_rect(pill.rect), "{size:?}: {:?}", pill.rect);
        assert!((pill.rect.center().y - all.center().y).abs() <= 1.0, "{:?} and {all:?}", pill.rect);
        assert!((all.left() - pill.rect.left()) - (pill.rect.right() - all.right()) <= 2.0, "{:?} and {all:?}", pill.rect);
        assert!(contrast_ratio(pill.fill, Color32::WHITE) >= 4.5, "white text on {:?}", pill.fill);
    }
    let mut h = harness(Language::Vi, "none");
    h.state_mut().dialog = None;
    h.state_mut().start_show(0, true);
    h.run_steps(3);
    assert!(!h.state().is_presenting(), "Reading View stays in the window");
}

/// The size the text `text` was last drawn at, and the height of a line of it.
fn drawn_size(h: &H, text: &str) -> Option<(f32, f32)> {
    fn walk(s: &egui::Shape, text: &str, out: &mut Option<(f32, f32)>) {
        match s {
            egui::Shape::Text(t) if t.galley.text() == text => {
                *out = t.galley.job.sections.first().map(|s| (s.format.font_id.size, t.galley.size().y));
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, text, out)),
            _ => {}
        }
    }
    let mut out = None;
    h.output().shapes.iter().for_each(|s| walk(&s.shape, text, &mut out));
    out
}

/// QC 2026-12-24: the Slide Show's controls were hard to read and to hit. Their words are never
/// smaller than a ribbon button's label, in a narrow window too, and each control is at least as
/// tall as a comfortable pointer target and as its own line of text.
#[test]
fn the_slide_show_controls_are_big_enough_to_read_and_hit() {
    // What the review asked of a control: a target a pointer hits without aiming.
    const TARGET: f32 = 28.0;
    for size in [egui::vec2(1600.0, 900.0), egui::vec2(420.0, 700.0), egui::vec2(260.0, 500.0)] {
        let mut h = harness(Language::Vi, "none");
        h.state_mut().dialog = None;
        h.run_steps(4);
        let (ribbon, ribbon_line) = drawn_size(&h, &Language::Vi.tr("Layout")).expect("the ribbon's Layout button");
        h.set_size(size);
        h.state_mut().start_show(0, false);
        h.run_steps(3);
        for x in [100.0, 120.0] {
            h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(x, 300.0)));
            h.run_steps(2);
        }
        for label in ["◀", "▶", "Đen", "Trắng", "Kết thúc"] {
            let button = h.get_by_label(label).rect();
            let (text, line) = drawn_size(&h, label).unwrap_or_else(|| panic!("{label} is drawn"));
            assert!(text >= ribbon, "{size:?}: {label} at {text} pt, the ribbon's labels at {ribbon} pt");
            assert!(button.height() >= line.max(ribbon_line), "{size:?}: {label} is {} high, a line {line}", button.height());
            assert!(button.height() >= TARGET, "{size:?}: {label} is {} high", button.height());
        }
    }
}

/// Paragraph: the second column of fields starts at one edge, whatever stands before it.
#[test]
fn the_paragraph_dialog_has_two_columns() {
    let h = dialog_with("paragraph", &[]);
    let window = dialog_rect(&h, "paragraph");
    let mut lefts: Vec<f32> =
        h.query_all_by_role(egui::accesskit::Role::TextInput).map(|n| n.rect()).filter(|r| window.contains_rect(*r)).map(|r| r.left()).collect();
    lefts.sort_by(f32::total_cmp);
    assert_eq!(lefts.len(), 6, "{lefts:?}");
    assert!(lefts[1] - lefts[0] <= 1.0 && lefts[5] - lefts[2] <= 1.0, "{lefts:?}");
}
