#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

#[test]
fn languages_parse_from_tags_and_junk_is_english() {
    assert_eq!(Language::parse("vi"), Some(Language::Vi));
    assert_eq!(Language::parse("vi-VN"), Some(Language::Vi));
    assert_eq!(Language::parse(" VI_vn "), Some(Language::Vi));
    assert_eq!(Language::parse("en-US"), Some(Language::En));
    assert_eq!(Language::parse("xx"), None);
    assert_eq!(Language::parse(""), None);
    let ui: crate::UiState = serde_json::from_str(r#"{"language": 42}"#).unwrap();
    assert_eq!(ui.language, Language::En, "a malformed value reads as English");
    let ui: crate::UiState = serde_json::from_str(r#"{"language": "vi"}"#).unwrap();
    assert_eq!(ui.language, Language::Vi);
    // English is written too, so the Nexus apps' Vietnamese default doesn't override the choice.
    let saved = serde_json::to_value(crate::UiState::default()).unwrap();
    assert_eq!(saved_language(&saved), Some(Language::En));
    assert_eq!(saved_language(&serde_json::json!({"language": "vi-VN"})), Some(Language::Vi));
    assert_eq!(saved_language(&serde_json::json!({})), None);
}

#[test]
fn labels_translate_with_line_breaks_and_shortcuts() {
    let vi = Language::Vi;
    assert_eq!(vi.tr("File"), "Tệp");
    assert_eq!(vi.tr("New\nSlide"), "Trang chiếu mới");
    assert_eq!(vi.tr("Bold (Ctrl+B)"), "In đậm (Ctrl+B)");
    assert_eq!(vi.tr("Unknown label"), "Unknown label", "untranslated stays English");
    assert_eq!(Language::En.tr("File"), "File");
    assert_eq!(vi.fill("{n} slides per page", &[("n", "3")]), "3 trang chiếu mỗi trang");
}

/// Every Vietnamese entry is written in NFC (precomposed), as Vietnamese text must be.
#[test]
fn the_catalogue_is_nfc_and_has_no_empty_entries() {
    for (en, vi) in vi::ENTRIES {
        assert!(!vi.trim().is_empty(), "{en:?} has an empty translation");
        assert!(!vi.chars().any(|c| ('\u{0300}'..='\u{0323}').contains(&c)), "{en:?} → {vi:?} has a combining mark (not NFC)");
    }
    let mut keys: Vec<&str> = vi::ENTRIES.iter().map(|(en, _)| *en).collect();
    keys.sort_unstable();
    let before = keys.len();
    keys.dedup();
    assert_eq!(before, keys.len(), "a label is translated twice");
}

/// QC bấm khắp nơi 14/12 (NexusOffices #202): every shape in Insert › Shapes, and the freehand
/// tools beside the lines, has a Vietnamese name, so a preset the catalog gains shows up here.
#[test]
fn every_shape_in_the_gallery_has_a_vietnamese_name() {
    let vi = Language::Vi;
    let missing: Vec<&str> = deckcraft_geom::preset::CATALOG
        .iter()
        .map(|p| p.label)
        .chain(deckcraft_engine::tools::FREEFORM_TOOLS.iter().map(|(_, label)| *label))
        .filter(|label| label.chars().any(|c| c.is_ascii_alphabetic()) && vi.tr(label) == *label)
        .collect();
    assert!(missing.is_empty(), "shapes without a Vietnamese name: {missing:?}");
}

/// Values are filled in one pass: a value holding `{name}` stays as it is.
#[test]
fn fill_substitutes_once() {
    assert_eq!(Language::Vi.fill("Saved {path}", &[("path", "/tmp/{path}.pptx")]), "Đã lưu /tmp/{path}.pptx");
    assert_eq!(Language::En.fill("{a}{b}{", &[("a", "{b}"), ("b", "x")]), "{b}x{");
}

/// The reason a file didn't open is told apart without its name: a file called "password.pptx"
/// that isn't there is "not found", not "password-protected".
#[test]
fn open_errors_ignore_the_file_name() {
    let e = open_error(Language::Vi, "/tmp/password.pptx: No such file or directory (os error 2)", "/tmp/password.pptx");
    assert_eq!(e, "password.pptx: không tìm thấy tệp");
    let e = open_error(Language::Vi, "a.pptx is password-protected. Nexus Slide can't open password-protected presentations yet.", "/x/a.pptx");
    assert!(e.contains("mật khẩu"), "{e}");
    assert_eq!(open_error(Language::En, "boom", "x"), "boom");
}

/// The English words of `raw` that a Vietnamese message must not show (`keep` are names the
/// message may repeat, such as a file's).
fn english_words<'a>(raw: &'a str, keep: &[&str]) -> Vec<&'a str> {
    raw.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| w.len() >= 4 && !keep.iter().any(|k| k.contains(*w))).collect()
}

fn assert_vietnamese(raw: &str, keep: &[&str]) -> String {
    let shown = message(Language::Vi, raw);
    assert!(!shown.trim().is_empty(), "{raw:?} shows nothing");
    for w in english_words(raw, keep) {
        assert!(!shown.contains(w), "{raw:?} → {shown:?} still shows {w:?}");
    }
    shown
}

/// Engine errors, file errors and unknown messages are never shown in English in Vietnamese.
#[test]
fn engine_and_file_errors_show_no_english() {
    let undo = assert_vietnamese("command `edit.undo` is not available right now: nothing to undo", &[]);
    let bold = assert_vietnamese("command `format.bold` is not available right now: select text or a shape", &[]);
    assert_ne!(undo, bold, "the reason is told apart");
    assert_vietnamese("invalid parameters for `text.edit`: this object doesn't hold text", &[]);
    assert_vietnamese("internal error in `shape.merge` (the presentation was kept as it was): index out of bounds", &[]);
    let busy = r"D:\Họp\Báo cáo.pptx: The process cannot access the file because it is being used by another process. (os error 32)";
    let shown = assert_vietnamese(busy, &["Báo cáo.pptx"]);
    assert!(shown.contains("Báo cáo.pptx"), "the file is named: {shown}");
    let save = format!("Couldn't save Báo cáo.pptx: {busy}");
    let saved = assert_vietnamese(&save, &["Báo cáo.pptx"]);
    assert!(saved.len() > shown.len() && saved.matches("Báo cáo.pptx").count() == 1, "says what failed, names the file once: {saved}");
    assert_vietnamese("the flux capacitor overheated near the warp coil", &[]);
    assert_vietnamese(
        "1 slide in this file couldn't be read and was left out. It was opened as a repaired copy; save it under a new name to keep the original file.",
        &[],
    );
    assert_vietnamese("clip.wmv was inserted, but it can't be played (WMV2 isn't supported yet)", &["clip.wmv"]);
}

/// Why the engine turned a command down is said in Vietnamese, not only that it was: every reason
/// written in the engine's sources, but for those about a parameter only an agent can get wrong.
#[test]
fn every_reason_for_turning_a_command_down_is_translated() {
    const FOR_AGENTS: [&str; 9] = [
        "slide",
        "media",
        "spacing kind must be pts or pct",
        "index is required",
        "give title or footers",
        "at most 8 adjust values",
        "adjust values must be finite numbers",
        "binSize must be a positive number",
        "rect needs a positive width and height",
    ];
    let mut dirs = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine/src/cmd")];
    let general = message(Language::Vi, "invalid parameters for `edit.undo`: the flux capacitor overheated");
    let mut missing = std::collections::BTreeSet::new();
    let mut seen = 0;
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for call in source.split("bad(").skip(1) {
                let Some((_, rest)) = call.split_once(", \"").filter(|(cmd, _)| !cmd.contains([',', ')', ';'])) else { continue };
                let Some((why, _)) = rest.split_once('"') else { continue };
                if why.contains(['`', '{', '\\', ':']) || FOR_AGENTS.contains(&why) {
                    continue;
                }
                seen += 1;
                if message(Language::Vi, &format!("invalid parameters for `edit.undo`: {why}")) == general {
                    missing.insert(why.to_string());
                }
            }
        }
    }
    assert!(seen > 100, "the engine's reasons were found: {seen}");
    assert!(missing.is_empty(), "no Vietnamese for {missing:#?}");
}

/// A message already in Vietnamese is shown as it is; English stays English.
#[test]
fn translated_and_english_messages_pass_through() {
    let done = Language::Vi.fill("Saved {path}", &[("path", "/tmp/the report.pptx")]);
    assert_eq!(message(Language::Vi, &done), done);
    let raw = "command `edit.undo` is not available right now: nothing to undo";
    assert_eq!(message(Language::En, raw), raw);
    assert_eq!(message(Language::Vi, "Choose a font"), Language::Vi.tr("Choose a font"));
}

/// The message templates are NFC, each written once, and never empty.
#[test]
fn the_message_templates_are_nfc_and_unique() {
    let mut keys: Vec<&str> = Vec::new();
    for (en, vi) in vi::MESSAGES {
        assert!(!vi.trim().is_empty(), "{en:?} has an empty translation");
        assert!(!vi.chars().any(|c| ('\u{0300}'..='\u{0323}').contains(&c)), "{en:?} → {vi:?} is not NFC");
        keys.push(en);
    }
    let before = keys.len();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(before, keys.len(), "a message is translated twice");
}

/// An open error the keywords don't know is said without its English reason.
#[test]
fn unknown_open_errors_keep_no_english() {
    let e = open_error(Language::Vi, "/x/a.ppt: the presentation was made by PowerPoint 95 or earlier", "/x/a.ppt");
    assert!(e.starts_with("a.ppt: ") && !e.contains("earlier"), "{e}");
    let e = open_error(Language::Vi, "/x/a.pptx: frobnication of the quux failed", "/x/a.pptx");
    assert!(!e.contains("frobnication") && !e.contains("failed"), "{e}");
}

/// Every name a gallery or menu takes from the engine's or the shape library's lists has its
/// Vietnamese: these lists are drawn by loops, so no label audit of the code sees them.
#[test]
fn gallery_names_from_the_engine_are_translated() {
    use deckcraft_engine::cmd::smartart::{COLORS, LAYOUTS, STYLES};
    let mut names: Vec<String> = [&LAYOUTS[..], &STYLES[..], &COLORS[..]].concat().into_iter().map(|(_, name)| name.to_string()).collect();
    names.extend(deckcraft_model::table::table_styles().into_iter().map(|(_, name)| name));
    names.extend(deckcraft_geom::warp::CATALOG.iter().map(|w| w.label.to_string()));
    names.extend(deckcraft_model::anim::ANIMATIONS.iter().map(|a| a.1.to_string()));
    for (kind, name, category, _, options) in deckcraft_model::anim::TRANSITIONS {
        names.extend([name.to_string(), category.to_string()]);
        names.extend(options.iter().filter(|o| !o.is_empty()).map(|o| deckcraft_model::anim::transition_option_label(kind, o).to_string()));
    }
    names.extend(["Entrance", "Emphasis", "Exit", "Motion Paths"].map(String::from));
    // "5%" reads the same in both languages.
    names.extend(crate::fillui::pattern_gallery().map(crate::fillui::pattern_label).filter(|l| l.contains(char::is_alphabetic)).map(String::from));
    let bevels = crate::ribbon::galleries::BEVELS;
    for preset in deckcraft_engine::cmd::three_d::BEVELS {
        assert!(bevels.iter().any(|(id, _)| id == preset), "the Bevel menu lists {preset}");
    }
    names.extend(bevels.iter().map(|(_, name)| name.to_string()));
    let missing: Vec<&String> = names.iter().filter(|n| Language::Vi.lookup(n).is_none()).collect();
    assert!(missing.is_empty(), "no Vietnamese for {missing:?}");
}
