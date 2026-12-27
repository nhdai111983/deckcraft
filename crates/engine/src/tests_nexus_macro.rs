#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Read as _;

use serde_json::json;

use crate::{Session, UiRequest};

const PROJECT: &[u8] = b"\xD0\xCF\x11\xE0 a macro project, carried as it is";

struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("nexus-macro-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn part(file: &str, name: &str) -> Option<Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(file).unwrap()).unwrap();
    let mut out = vec![];
    z.by_name(name).ok()?.read_to_end(&mut out).unwrap();
    Some(out)
}

fn main_type(file: &str) -> String {
    let types = String::from_utf8(part(file, "[Content_Types].xml").unwrap()).unwrap();
    let at = types.find(".main+xml").unwrap();
    types[..at].rsplit('.').next().map(|kind| format!("{kind} {}", types.contains("macroEnabled.main+xml"))).unwrap()
}

/// A two-slide deck with macros at `path`.
fn with_macros(path: &str) {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({})).unwrap();
    s.doc_mut().unwrap().macros = Some(std::sync::Arc::new(PROJECT.to_vec()));
    s.execute("file.saveAs", &json!({"path": path})).unwrap();
}

fn told(s: &Session, what: &str) -> bool {
    s.ui_requests.iter().any(|r| matches!(r, UiRequest::Message { text } if text.contains(what)))
}

/// Save on an opened macro file used to write our own format over it.
#[test]
fn a_macro_presentation_saves_back_with_its_macros() {
    let dir = Folder::new("back");
    let path = dir.path("báo cáo.pptm");
    with_macros(&path);
    let mut s = Session::new();
    s.execute("file.open", &json!({"path": path})).unwrap();
    assert!(told(&s, "does not run them"));
    s.execute("slide.new", &json!({})).unwrap();
    s.execute("file.save", &json!({})).unwrap();
    assert_eq!(part(&path, "ppt/vbaProject.bin").as_deref(), Some(PROJECT));
    assert!(main_type(&path).ends_with("true"), "{}", main_type(&path));
    let mut again = Session::new();
    again.execute("file.open", &json!({"path": path})).unwrap();
    assert_eq!(again.doc().unwrap().doc.slides.len(), 3);
    assert_eq!(again.doc().unwrap().macros.as_ref().map(|m| m.as_slice()), Some(PROJECT));
}

#[test]
fn a_plain_file_leaves_the_macros_out_and_says_so() {
    let dir = Folder::new("plain");
    let (from, to) = (dir.path("a.pptm"), dir.path("a.pptx"));
    with_macros(&from);
    let mut s = Session::new();
    s.execute("file.open", &json!({"path": from})).unwrap();
    s.ui_requests.clear();
    s.execute("file.saveAs", &json!({"path": to})).unwrap();
    assert!(part(&to, "ppt/vbaProject.bin").is_none() && main_type(&to).ends_with("false"));
    assert!(told(&s, "macros are not in this file"));
}

/// Templates and shows too, with a password, and a deck that never had macros.
#[test]
fn every_macro_type_is_written_as_itself() {
    let dir = Folder::new("types");
    for ext in ["pptm", "potm", "ppsm"] {
        let path = dir.path(&format!("a.{ext}"));
        with_macros(&path);
        assert!(main_type(&path).ends_with("true"), "{ext}");
        let locked = dir.path(&format!("khoa.{ext}"));
        let mut s = Session::new();
        s.execute("file.open", &json!({"path": path})).unwrap();
        s.execute("file.encrypt", &json!({"password": "mật khẩu"})).unwrap();
        s.execute("file.saveAs", &json!({"path": locked})).unwrap();
        let mut back = Session::new();
        assert!(back.execute("file.open", &json!({"path": locked})).is_err(), "{ext}: it asks for the password");
        back.execute("file.open", &json!({"path": locked, "password": "mật khẩu"})).unwrap();
        assert_eq!(back.doc().unwrap().macros.as_ref().map(|m| m.as_slice()), Some(PROJECT), "{ext}");
    }
    let path = dir.path("moi.pptm");
    Session::with_new().execute("file.saveAs", &json!({"path": path})).unwrap();
    assert!(main_type(&path).ends_with("true") && part(&path, "ppt/vbaProject.bin").is_none());
}
