//! The top row at every width: nothing overlaps, and the tabs are the last to give way.

use egui_kittest::kittest::Queryable;

use super::*;
use crate::i18n::Language;

type H = egui_kittest::Harness<'static, SlideApp>;

/// A document with a table selected, so its tabs are there.
fn harness(lang: Language) -> H {
    let mut session = deckcraft_engine::Session::new();
    session.execute("file.new", &json!({})).unwrap();
    let mut a = SlideApp::new(session, crate::Services::default());
    a.run("insert.table", json!({"rows": 2, "cols": 2, "rect": [80, 80, 600, 160]})).unwrap();
    a.wps = true;
    a.embedded = true;
    a.ui.language = lang;
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1366.0, 700.0)).with_max_steps(64).build_ui_state(
        |ui, app: &mut SlideApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(6);
    h
}

fn at(h: &mut H, width: f32) -> Items {
    h.set_size(vec2(width, 700.0));
    h.run_steps(4);
    h.ctx.data(|d| d.get_temp(items_id())).unwrap_or_default()
}

fn main_tabs(h: &mut H) -> Vec<String> {
    let contextual = crate::ribbon::contextual(h.state());
    let tabs = shown_tabs(h.state());
    assert!(tabs.contains(&CONTEXTUAL) && contextual.contains(&CONTEXTUAL));
    tabs.iter().filter(|t| !contextual.contains(t)).map(|t| t.to_string()).collect()
}

fn set_tab(h: &mut H, tab: &str) {
    h.state_mut().ui.tab = tab.into();
}

const LANGS: [Language; 2] = [Language::En, Language::Vi];
const CONTEXTUAL: &str = "Table Design";

/// The window's widths in points: each of these is a window's width in pixels, at the interface's
/// three sizes.
fn widths() -> Vec<f32> {
    let mut all: Vec<f32> = (700..=1600).step_by(50).chain([1366, 1920, 2560]).flat_map(|w| [1.0, 1.25, 1.5].map(|s| w as f32 / s)).collect();
    all.sort_by(f32::total_cmp);
    all
}

fn has(items: &Items, name: &str) -> bool {
    items.iter().any(|(n, _)| n == name)
}

/// At every width no item touches another or leaves the row, no tab is hidden while something
/// beside the tabs still has its full size, and the current tab is there.
#[test]
fn nothing_overlaps_and_tabs_give_way_last() {
    for lang in LANGS {
        let mut h = harness(lang);
        let mains = main_tabs(&mut h);
        for tab in [CONTEXTUAL, "Home"] {
            set_tab(&mut h, tab);
            for width in widths() {
                let row = at(&mut h, width);
                let mut sorted = row.clone();
                sorted.sort_by(|a, b| a.1.min.x.total_cmp(&b.1.min.x));
                let names: Vec<_> = sorted.iter().map(|(n, r)| format!("{n} {:.0}–{:.0}", r.min.x, r.max.x)).collect();
                for pair in sorted.windows(2) {
                    assert!(pair[0].1.max.x <= pair[1].1.min.x + 0.5, "{lang:?} {width}: {names:?}");
                }
                assert!(sorted.first().is_some_and(|i| i.1.min.x >= 0.0) && sorted.last().is_some_and(|i| i.1.max.x <= width), "{names:?}");
                assert!(has(&row, tab), "{lang:?} {width}: the current tab, {names:?}");
                if has(&row, "More tabs") {
                    let wide = |n: &str, w: f32| row.iter().any(|(m, r)| m == n && r.width() > w + 0.5);
                    assert!(!wide("Search", SEARCH_BUTTON) && !wide("Comments", ICON_W), "{lang:?} {width}: {names:?}");
                } else {
                    assert!(mains.iter().all(|m| has(&row, m)), "{lang:?} {width}: {names:?}");
                }
            }
        }
    }
}

/// On the commonest laptop every main tab is in the row, whichever is current.
#[test]
fn a_laptop_shows_every_main_tab() {
    for lang in LANGS {
        let mut h = harness(lang);
        for tab in ["Home", CONTEXTUAL] {
            set_tab(&mut h, tab);
            let row = at(&mut h, 1366.0);
            let missing: Vec<_> = main_tabs(&mut h).into_iter().filter(|m| !has(&row, m)).collect();
            assert!(missing.is_empty(), "{lang:?} {tab}: {missing:?}");
        }
    }
}

/// What the row has no room for in the smallest window is in the "⋯" menu.
#[test]
fn what_the_row_drops_is_in_its_menu() {
    let mut h = harness(LANGS[0]);
    let row = at(&mut h, 400.0);
    assert!(!has(&row, "Search") && !has(&row, "Comments"), "{row:?}");
    let more = h.ctx.read_response(more_button_id()).map(|r| r.rect.center()).unwrap();
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerMoved(more));
        h.input_mut().events.push(egui::Event::PointerButton {
            pos: more,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        });
        h.run_steps(2);
    }
    for label in ["Search", "Comments", "Undo"] {
        assert!(h.query_all_by_label_contains(label).next().is_some(), "{label}");
    }
}
