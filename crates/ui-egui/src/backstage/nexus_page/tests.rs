use egui::accesskit::Role;
use egui::{Key, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::{CATALOG, Language, Page, SlideApp};
use crate::Services;

type H = Harness<'static, SlideApp>;

fn harness(lang: Language, page: Page, w: f32, h: f32) -> H {
    let mut session = deckcraft_engine::Session::new();
    session.execute("file.new", &json!({})).unwrap();
    let mut a = SlideApp::new(session, Services::default());
    (a.wps, a.embedded, a.ui.language) = (true, true, lang);
    a.ui.recent = (1..=6).map(|i| format!("/home/me/Bao cao {i}.pptx")).collect();
    let mut h = Harness::builder().with_size(vec2(w, h)).build_ui_state(
        |ui, app: &mut SlideApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        a,
    );
    h.run_steps(2);
    h.state_mut().open_backstage(page);
    h.run_steps(4);
    h
}

fn button(h: &H, label: &str) -> Option<Rect> {
    h.query_all_by_role_and_label(Role::Button, label).map(|n| n.rect()).next()
}

/// One row of tiles, the Vietnamese decks right after the blank one, and the recent files in sight.
#[test]
fn home_shows_one_row_of_tiles_and_the_recent_files_in_sight() {
    for (w, height) in [(900.0, 700.0), (1100.0, 700.0), (1366.0, 726.0), (1920.0, 1000.0)] {
        let h = harness(Language::Vi, Page::Home, w, height);
        let blank = button(&h, "Bản trình chiếu trống").unwrap();
        let tiles: Vec<Rect> = CATALOG.iter().map_while(|t| button(&h, t.name)).collect();
        assert!(tiles.len() >= 2, "{w}: {} tiles", tiles.len());
        for t in &tiles {
            assert!((t.top() - blank.top()).abs() < 0.5 && t.left() > blank.left() && t.right() <= w - 32.0, "{w}: {t:?}");
        }
        for i in 1..=3 {
            let recent = button(&h, &format!("Bao cao {i}.pptx")).unwrap();
            assert!(recent.top() > blank.bottom() && recent.bottom() < height, "{w}: {recent:?} in sight");
        }
    }
}

/// New: the decks under their groups, then the themes in a group of their own, named in
/// Vietnamese; a theme opens by its own name.
#[test]
fn new_has_the_templates_under_their_groups_and_the_themes_named_in_vietnamese() {
    let mut h = harness(Language::Vi, Page::New, 1366.0, 1600.0);
    for t in CATALOG {
        let (tile, group) = (button(&h, t.name).unwrap(), h.get_by_role_and_label(Role::Label, t.group).rect());
        assert!(tile.top() > group.top(), "{} under {}", t.name, t.group);
    }
    let themes = h.get_by_role_and_label(Role::Label, "Chủ đề").rect();
    for th in deckcraft_model::theme::builtin_themes() {
        let shown = Language::Vi.tr(&th.name).into_owned();
        assert!(shown != th.name || th.name == deckcraft_engine::nexus::THEME_NAME, "{} has no Vietnamese name", th.name);
        assert!(button(&h, &shown).unwrap().top() > themes.top(), "{shown}");
    }
    h.get_by_role_and_label(Role::Button, "Bến cảng").click();
    h.run_steps(3);
    assert_eq!(h.state().session.active().unwrap().doc.masters[0].theme.name, "Harbor");
    assert!(h.state().backstage.is_none());
}

#[test]
fn the_side_menu_has_the_nexus_order() {
    let h = harness(Language::En, Page::Info, 1366.0, 726.0);
    let order = ["Back", "Home", "New", "Open", "Info", "Save", "Save As", "Print", "Export", "Close", "Options", "About"];
    let rows: Vec<Rect> = order
        .iter()
        .map(|l| h.query_all_by_label(l).map(|n| n.rect()).find(|r| r.right() <= 210.0 && r.height() > 30.0).unwrap_or_else(|| panic!("no {l}")))
        .collect();
    for (pair, names) in rows.windows(2).zip(order.windows(2)) {
        assert!(pair[0].bottom() <= pair[1].top() + 0.5 && (pair[0].height() - pair[1].height()).abs() < 0.1, "{names:?} {pair:?}");
    }
    assert!(726.0 - rows[11].bottom() < 30.0, "About is at the foot: {:?}", rows[11]);
}

/// Tab reaches the tiles and Enter opens one.
#[test]
fn a_tile_opens_from_the_keyboard() {
    let mut h = harness(Language::Vi, Page::Home, 1366.0, 726.0);
    let focused = |h: &H| h.query_all_by_role_and_label(Role::Button, "Báo cáo tháng").any(|n| n.is_focused());
    for _ in 0..40 {
        h.key_press(Key::Tab);
        h.run_steps(1);
        if focused(&h) {
            break;
        }
    }
    assert!(focused(&h), "Tab reaches the tile");
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(h.state().backstage.is_none());
    assert!(h.state().session.active().unwrap().doc.slides[0].title().contains("Báo cáo kết quả tháng"));
}
