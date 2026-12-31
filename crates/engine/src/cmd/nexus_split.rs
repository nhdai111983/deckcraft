//! NexusOffice (W1.2): split a presentation into several, one per section or every `n`
//! slides, written beside each other in a folder. Each new deck keeps the masters, layouts
//! and theme; the open presentation doesn't change.

use std::path::Path;

use deckcraft_model::{Presentation, SlideId};
use serde_json::{Value, json};

use super::{CommandSpec, bad, cmd, has_doc, str_param};
use crate::{Result, Session};

pub const ID: &str = "file.splitSlides";

/// The most files one split writes.
const MAX_PARTS: usize = 500;

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(
        query "file.splitSlides",
        "Split Presentation",
        ["File", "Export"],
        None,
        "{dir, every?: n} → {files: [path]}: writes the presentation as several .pptx files in `dir`: one per section, or every `n` slides when `every` is given (or the deck has no sections), named \"<deck> - <section>.pptx\" / \"<deck> - <first>-<last>.pptx\", never over an existing file. The open presentation doesn't change",
        has_doc,
        split
    )]
}

fn split(s: &mut Session, p: &Value) -> Result<Value> {
    let dir = str_param(p, "dir").map(str::trim).filter(|d| !d.is_empty()).ok_or_else(|| bad(ID, "missing `dir`"))?;
    if !crate::io::is_folder_to_write_in(dir).map_err(|e| bad(ID, e))? {
        return Err(bad(ID, format!("`{dir}` is not a folder")));
    }
    let every = match p.get("every") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_u64().filter(|n| *n >= 1).ok_or_else(|| bad(ID, "`every` is a number of slides, 1 or more"))? as usize),
    };
    let st = s.doc()?;
    let doc = &st.doc;
    let stem = Path::new(&st.title).file_stem().and_then(|x| x.to_str()).unwrap_or("Presentation").to_string();
    let groups = parts(doc, every);
    if groups.is_empty() {
        return Err(bad(ID, "no slides to split"));
    }
    if groups.len() > MAX_PARTS {
        return Err(bad(ID, format!("{} files would be written; the most is {MAX_PARTS}", groups.len())));
    }
    let mut files = Vec::new();
    for (label, ids) in groups {
        let part = only(doc, &ids);
        let path = free_path(Path::new(dir), &format!("{} - {}", safe(&stem), safe(&label))).map_err(|e| bad(ID, e))?;
        let bytes = super::file::save_bytes(&part, "pptx")?;
        crate::io::write_file(&path, &bytes).map_err(|e| bad(ID, e))?;
        files.push(path);
    }
    Ok(json!({ "files": files }))
}

/// The slide groups: the deck's sections (empty ones left out, slides in none gathered in a
/// first part), or runs of `every` slides.
fn parts(doc: &Presentation, every: Option<usize>) -> Vec<(String, Vec<SlideId>)> {
    let ids: Vec<SlideId> = doc.slides.iter().map(|sl| sl.id).collect();
    let by_sections = every.is_none() && doc.sections.iter().any(|sec| !sec.slides.is_empty());
    if by_sections {
        // Only the deck's own slides, in section order; slides no section names go first, in
        // a part of their own, so every slide lands in some file.
        let mut groups: Vec<(String, Vec<SlideId>)> = doc
            .sections
            .iter()
            .map(|sec| (sec.name.clone(), sec.slides.iter().copied().filter(|id| ids.contains(id)).collect::<Vec<_>>()))
            .filter(|(_, v)| !v.is_empty())
            .collect();
        let loose: Vec<SlideId> = ids.iter().copied().filter(|id| !doc.sections.iter().any(|sec| sec.slides.contains(id))).collect();
        if !loose.is_empty() {
            groups.insert(0, (crate::nexus_vi::text(doc.default_lang(), "Default Section").into(), loose));
        }
        return groups;
    }
    let n = every.unwrap_or(10);
    ids.chunks(n).enumerate().map(|(k, chunk)| (format!("{}-{}", k * n + 1, k * n + chunk.len()), chunk.to_vec())).collect()
}

/// `doc` with only the slides `ids` (in the deck's order); sections and custom shows that named
/// other slides are dropped with them.
fn only(doc: &Presentation, ids: &[SlideId]) -> Presentation {
    let mut part = doc.clone();
    part.slides.retain(|sl| ids.contains(&sl.id));
    part.sections.retain_mut(|sec| {
        sec.slides.retain(|id| ids.contains(id));
        !sec.slides.is_empty()
    });
    part.custom_shows.clear();
    part
}

/// `name` without the characters a Windows file name can't hold.
fn safe(name: &str) -> String {
    let cleaned: String =
        name.chars().map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() { '_' } else { c }).collect();
    let trimmed = cleaned.trim().trim_end_matches('.').to_string();
    if trimmed.is_empty() { "_".into() } else { trimmed }
}

/// `<dir>/<base>.pptx`, or `<base> (2).pptx`… when that is taken.
fn free_path(dir: &Path, base: &str) -> std::result::Result<String, String> {
    let mut n = 1;
    loop {
        let file = if n == 1 { format!("{base}.pptx") } else { format!("{base} ({n}).pptx") };
        let path = dir.join(file).to_string_lossy().into_owned();
        if !crate::io::is_taken(&path)? || n > 999 {
            return Ok(path);
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("dc-split-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn slides_in(path: &str) -> usize {
        let mut s = Session::with_new();
        s.execute("file.open", &json!({"path": path})).unwrap();
        s.active().unwrap().doc.slides.len()
    }

    /// Every `n` slides make a file, the last one shorter; together they hold every slide, and
    /// the open deck is unchanged.
    #[test]
    fn every_n_slides_make_a_file() {
        let mut s = Session::with_new();
        s.execute("file.new", &json!({"template": "vi.daotao"})).unwrap();
        let total = s.active().unwrap().doc.slides.len();
        let dir = tmp("every");
        let r = s.execute(ID, &json!({"dir": dir.to_string_lossy(), "every": 3})).unwrap();
        let files: Vec<String> = r["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap().to_string()).collect();
        assert_eq!(files.len(), total.div_ceil(3), "{files:?}");
        let counts: Vec<usize> = files.iter().map(|f| slides_in(f)).collect();
        assert_eq!(counts.iter().sum::<usize>(), total, "{counts:?}");
        assert!(counts.iter().all(|c| *c <= 3 && *c >= 1), "{counts:?}");
        assert_eq!(s.active().unwrap().doc.slides.len(), total, "the open deck is untouched");
        let again = s.execute(ID, &json!({"dir": dir.to_string_lossy(), "every": 100})).unwrap();
        assert!(again["files"][0].as_str().unwrap().contains(&format!("1-{total}")), "{again}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A deck with sections splits by section, each file named after its section.
    #[test]
    fn sections_name_the_files() {
        let mut s = Session::with_new();
        s.execute("file.new", &json!({"template": "vi.daotao"})).unwrap();
        let ids: Vec<SlideId> = s.active().unwrap().doc.slides.iter().map(|sl| sl.id).collect();
        let doc = &s.active().unwrap().doc;
        let mut d = (**doc).clone();
        d.sections = vec![
            deckcraft_model::Section { name: "Mở đầu".into(), slides: ids[..2].to_vec() },
            deckcraft_model::Section { name: "Nội dung: phần 1/2".into(), slides: ids[2..].to_vec() },
        ];
        let groups = parts(&d, None);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, "Mở đầu");
        assert_eq!(only(&d, &groups[1].1).slides.len(), ids.len() - 2);
        assert_eq!(safe(&groups[1].0), "Nội dung_ phần 1_2");
    }

    /// A slide no section names (a deck made elsewhere can have one) still lands in a file,
    /// and a section naming a slide the deck no longer has makes no empty file.
    #[test]
    fn slides_outside_every_section_are_kept() {
        let mut s = Session::with_new();
        s.execute("file.new", &json!({"template": "vi.daotao"})).unwrap();
        let mut d = (*s.active().unwrap().doc).clone();
        let ids: Vec<SlideId> = d.slides.iter().map(|sl| sl.id).collect();
        let gone = d.slides.pop().map(|sl| sl.id).unwrap();
        d.sections = vec![
            deckcraft_model::Section { name: "Giữa".into(), slides: ids[1..ids.len() - 2].to_vec() },
            deckcraft_model::Section { name: "Đã xoá".into(), slides: vec![gone] },
        ];
        let groups = parts(&d, None);
        let placed: usize = groups.iter().map(|(_, v)| v.len()).sum();
        assert_eq!(placed, d.slides.len(), "every slide in some part: {groups:?}");
        assert!(groups.iter().all(|(_, v)| !v.is_empty()), "{groups:?}");
    }

    #[test]
    fn a_missing_folder_or_a_bad_count_is_refused() {
        let mut s = Session::with_new();
        s.execute("file.new", &json!({"template": "vi.daotao"})).unwrap();
        assert!(s.execute(ID, &json!({})).is_err());
        assert!(s.execute(ID, &json!({"dir": "/no/such/folder/here"})).is_err());
        let dir = tmp("bad");
        assert!(s.execute(ID, &json!({"dir": dir.to_string_lossy(), "every": 0})).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An agent held to its folders learns nothing about one outside them, not even whether it is
    /// there: asking can contact another computer on Windows.
    #[test]
    fn a_folder_outside_the_automation_roots_is_refused_unasked() {
        let (inside, outside) = (tmp("root"), tmp("outside"));
        let roots = crate::file_access::AutomationRoots::new(std::slice::from_ref(&inside), std::slice::from_ref(&inside)).unwrap();
        let split = |dir: &Path| {
            let mut s = Session::with_new();
            crate::file_access::confine(roots.as_ref(), || s.execute(ID, &json!({"dir": dir.to_string_lossy()})))
                .map(|_| ())
                .map_err(|e| e.to_string().replace(&*dir.to_string_lossy(), "DIR"))
        };
        assert_eq!(split(&outside), split(&outside.join("missing")), "the same words for a folder that is there and one that isn't");
        assert!(split(&outside).is_err());
        assert_eq!(split(&inside), Ok(()));
        for d in [inside, outside] {
            let _ = std::fs::remove_dir_all(&d);
        }
    }
}
