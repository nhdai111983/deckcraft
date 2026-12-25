//! Animations ▸ the effect gallery: every tile's name is drawn inside its own tile, in the strip
//! and in the gallery's menu, whatever the interface language makes of its length.

use deckcraft_engine::Session;
use egui::Rect;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use crate::i18n::Language;
use crate::{Services, SlideApp};

type H = Harness<'static, SlideApp>;

/// The Animations strip of the NexusOffice layout in Vietnamese, with a shape selected.
fn harness() -> H {
    let mut session = Session::with_new();
    let id = session.execute("shape.insert", &json!({"preset": "rect", "rect": [80.0, 80.0, 200.0, 120.0]})).unwrap()["id"].as_u64().unwrap();
    session.execute("edit.select", &json!({"ids": [id]})).unwrap();
    let mut app = SlideApp::new(session, Services::default());
    app.wps = true;
    app.embedded = true;
    app.ui.language = Language::Vi;
    app.ui.tab = "Animations".into();
    let mut h = Harness::builder().with_size(egui::vec2(1600.0, 900.0)).with_max_steps(64).build_ui_state(
        |ui, app: &mut SlideApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(16);
    h
}

/// A name the last frame drew: its whole text, where it stands, what it was clipped to, and
/// whether it was cut short with "…".
struct Drawn {
    text: String,
    rect: Rect,
    clip: Rect,
    cut: bool,
}

fn drawn(h: &H) -> Vec<Drawn> {
    fn walk(shape: &egui::Shape, clip: Rect, out: &mut Vec<Drawn>) {
        match shape {
            egui::Shape::Text(t) => {
                out.push(Drawn { text: t.galley.text().to_string(), rect: t.galley.rect.translate(t.pos.to_vec2()), clip, cut: t.galley.elided })
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for s in &h.output().shapes {
        walk(&s.shape, s.clip_rect, &mut out);
    }
    out
}

/// The tile named `name` that holds `text` (other buttons may share the name: Zoom).
fn tile_of(h: &H, name: &str, text: Rect) -> Rect {
    h.query_all_by_label(name)
        .map(|n| n.rect())
        .find(|r| r.contains(text.center()))
        .unwrap_or_else(|| panic!("no tile named {name:?} around its text at {text:?}"))
}

/// Each name with its tile, left to right then top to bottom, for the effects named in `names`
/// whose text stands in `area`. A name stands inside its tile, uncut by any clip.
fn tiles(h: &H, names: &[String], area: Rect) -> Vec<(String, Rect, Rect, bool)> {
    let shown: Vec<Drawn> = drawn(h).into_iter().filter(|d| names.contains(&d.text) && area.contains(d.rect.center())).collect();
    for d in &shown {
        assert!(d.clip.expand(0.5).contains_rect(d.rect), "{:?} is cut off: it needs {:?}, its tile shows {:?}", d.text, d.rect, d.clip);
    }
    let mut out = Vec::new();
    for d in shown {
        let tile = tile_of(h, &d.text, d.rect);
        assert!(tile.expand(0.5).contains_rect(d.rect), "{:?} at {:?} leaves its tile {tile:?}", d.text, d.rect);
        out.push((d.text, d.rect, tile, d.cut));
    }
    out.sort_by(|a, b| (a.2.min.y, a.2.min.x).partial_cmp(&(b.2.min.y, b.2.min.x)).unwrap());
    out
}

/// No name runs into the next one.
fn assert_apart(tiles: &[(String, Rect, Rect, bool)]) {
    for pair in tiles.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        assert!(!a.1.intersects(b.1), "{:?} at {:?} runs into {:?} at {:?}", a.0, a.1, b.0, b.1);
        assert!(!a.2.shrink(0.5).intersects(b.2.shrink(0.5)), "the tiles of {:?} and {:?} overlap", a.0, b.0);
    }
}

fn vi(name: &str) -> String {
    Language::Vi.tr(name).into_owned()
}

/// QC 2026-12-24: on the Vietnamese strip the names under the stars ran into each other ("Quay
/// tròn" into the next tile's name, itself cut at both ends). Every name is whole inside its own
/// tile now.
#[test]
fn the_strips_effect_names_stay_whole_in_their_tiles() {
    let h = harness();
    let strip = Rect::from_min_max(egui::pos2(0.0, crate::nexus_wps::BAR_H), egui::pos2(1600.0, crate::nexus_wps::BAR_H + crate::nexus_wps::STRIP_H));
    let quick = ["Appear", "Fly In", "Float In", "Split", "Wipe", "Zoom", "Pulse", "Spin", "Grow/Shrink", "Fly Out", "Lines"];
    let names: Vec<String> = quick.iter().map(|n| vi(n)).collect();
    let tiles = tiles(&h, &names, strip);
    for name in &names {
        assert!(tiles.iter().any(|t| t.0 == *name), "{name:?} is not on the strip: {:?}", tiles.iter().map(|t| &t.0).collect::<Vec<_>>());
    }
    assert_apart(&tiles);
    let cut: Vec<&String> = tiles.iter().filter(|t| t.3).map(|t| &t.0).collect();
    assert!(cut.is_empty(), "cut short on a 1600 px strip: {cut:?}");
}

/// The gallery's menu holds every effect; a name too long for its tile ends in "…" inside the
/// tile, and the tile still says the whole name to a screen reader.
#[test]
fn the_menus_effect_names_stay_in_their_tiles() {
    let mut h = harness();
    // Tall enough for every kind: on a shorter window the menu scrolls (#1370).
    h.set_size(egui::vec2(1600.0, 1500.0));
    h.run_steps(2);
    h.get_by_label(vi("More Effects").as_str()).click();
    h.run_steps(4);
    let names: Vec<String> = deckcraft_model::anim::ANIMATIONS.iter().map(|a| vi(a.1)).collect();
    let below = Rect::from_min_max(egui::pos2(0.0, crate::nexus_wps::BAR_H + crate::nexus_wps::STRIP_H), egui::pos2(1600.0, 1500.0));
    let tiles = tiles(&h, &names, below);
    assert!(tiles.len() > 30, "the menu shows {} effects", tiles.len());
    assert_apart(&tiles);
    // The longest name of the menu is one of those cut short, if any is; its tile is named in full.
    let longest = tiles.iter().max_by(|a, b| a.0.chars().count().cmp(&b.0.chars().count())).unwrap();
    assert!(h.query_all_by_label(longest.0.as_str()).any(|n| n.rect() == longest.2), "{:?} names its tile", longest.0);
}
