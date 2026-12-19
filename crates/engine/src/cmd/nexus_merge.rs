//! NexusOffice (W1.2): merge presentations: every slide of each file is added at the end of
//! the open one, in the order given, through Reuse Slides (so pictures, media, table styles and
//! links come along). The whole merge is one undo step.

use serde_json::{Value, json};

use super::{CommandSpec, bad, bool_or, cmd, has_doc};
use crate::{Result, Session};

pub const ID: &str = "file.mergeSlides";

/// The most files one merge brings in.
const MAX_FILES: usize = 100;

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(
        "file.mergeSlides",
        "Merge Presentations",
        ["File", "Open"],
        None,
        "{paths: [path], keepFormatting?: bool} → {added, slides}: adds every slide of each presentation (.pptx, .ppt, .odp…) after the open deck's slides, in order. The slides take the open deck's look unless `keepFormatting` brings their own masters. One undo step",
        has_doc,
        merge
    )]
}

fn merge(s: &mut Session, p: &Value) -> Result<Value> {
    let paths: Vec<&str> = p.get("paths").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    if paths.is_empty() {
        return Err(bad(ID, "missing `paths`"));
    }
    if paths.len() > MAX_FILES {
        return Err(bad(ID, format!("at most {MAX_FILES} files at once")));
    }
    let keep = bool_or(p, "keepFormatting", false);
    let before = s.doc()?.doc.slides.len();
    for path in paths {
        let at = s.doc()?.doc.slides.len();
        // Run as a nested command: the outer one is the only undo step, and a failure rolls
        // every file back.
        s.execute("slide.reuse", &json!({"path": path, "at": at, "keepFormatting": keep}))?;
    }
    let slides = s.doc()?.doc.slides.len();
    Ok(json!({"added": slides - before, "slides": slides}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("dc-merge-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Two decks merge into a third after its own slides, in order; one undo takes it back, and a
    /// file that fails leaves the deck as it was.
    #[test]
    fn each_deck_joins_after_the_open_one() {
        let dir = tmp("join");
        let save = |name: &str, template: &str| {
            let mut b = Session::with_new();
            b.execute("file.new", &json!({"template": template})).unwrap();
            let path = dir.join(name).to_string_lossy().into_owned();
            b.execute("file.saveAs", &json!({"path": path})).unwrap();
            (path, b.active().unwrap().doc.slides.len())
        };
        let (a, na) = save("a.pptx", "vi.daotao");
        let (b, nb) = save("b.pptx", "vi.daotao");
        let mut s = Session::with_new();
        let own = s.active().unwrap().doc.slides.len();
        assert!(s.execute(ID, &json!({"paths": [a.clone(), "/no/such/deck.pptx"]})).is_err());
        assert_eq!(s.active().unwrap().doc.slides.len(), own, "a failed file rolls the earlier ones back");
        let r = s.execute(ID, &json!({"paths": [a, b]})).unwrap();
        assert_eq!(r["added"], json!(na + nb), "{r}");
        assert_eq!(s.active().unwrap().doc.slides.len(), own + na + nb);
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(s.active().unwrap().doc.slides.len(), own, "one undo step");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// No files, or a file that isn't there, changes nothing.
    #[test]
    fn nothing_or_a_missing_file_is_refused() {
        let mut s = Session::with_new();
        let own = s.active().unwrap().doc.slides.len();
        assert!(s.execute(ID, &json!({})).is_err());
        assert!(s.execute(ID, &json!({"paths": ["/no/such/deck.pptx"]})).is_err());
        assert_eq!(s.active().unwrap().doc.slides.len(), own);
    }
}
