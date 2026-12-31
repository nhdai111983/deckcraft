//! NexusOffice: status-bar, toast and dialog messages in the interface's language.
//!
//! The engine, the control channel and MCP speak English (upstream's wording, which agents and
//! tests read), so messages are stored as they were raised and translated only where they are
//! shown ([`message`]): the status bar ([`crate::SlideApp::fresh_status`]) and toasts
//! ([`crate::toast::show`]). A message that can't be told apart is never shown in English in
//! Vietnamese: it becomes a general "couldn't do that", and the English goes to the log.
//!
//! What is recognised, in order:
//! 1. a catalogue row for the whole message;
//! 2. the engine's frames ([`deckcraft_engine::EngineError`]): a disabled command, invalid
//!    parameters, an internal error, an unknown command, with the command's label and the reason
//!    translated;
//! 3. a message template ([`super::vi::MESSAGES`]), whose `{error}` / `{reason}` part is
//!    translated again;
//! 4. an operating-system file error (`… (os error 32)`, "Access is denied"…);
//! 5. a message of several sentences, each recognised by itself;
//! 6. text already in the interface's language (a message built with [`Language::fill`]).

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use super::{Language, VI_LETTERS};

/// The general message for one that can't be told apart (catalogue key).
pub(super) const FALLBACK: &str = "Couldn't do that";
/// The general reason inside a message whose reason can't be told apart (catalogue key).
const SOMETHING_WRONG: &str = "something went wrong";

/// `raw` (as a command, the engine or the operating system said it) in `language`. English is
/// returned as it is; Vietnamese never shows the English source (see the module docs).
pub fn message(language: Language, raw: &str) -> String {
    let text = raw.trim();
    if language == Language::En || text.is_empty() {
        return raw.to_string();
    }
    // A save that failed says that the work is still there and what to do.
    if let Some((name, error)) = text.strip_prefix("Couldn't save ").and_then(|rest| rest.split_once(": "))
        && name != "AutoRecover information"
        && let Some(said) = save_failed(Some(name), error)
    {
        return said;
    }
    if let Some(s) = sentence(language, text).or_else(|| sentences(language, text)) {
        return s;
    }
    if looks_translated(text) {
        return text.to_string();
    }
    warn_once(text);
    language.tr(FALLBACK).into_owned()
}

/// What kind of file error the operating system reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Io {
    Busy,
    NotFound,
    NoFolder,
    Denied,
    DiskFull,
    ReadOnly,
    TooLong,
    BadName,
    Exists,
    IsFolder,
    Network,
    Device,
    TooLarge,
    NotAFile,
    Outside,
}

impl Io {
    /// The reason's catalogue key (English, lower case: it is said after a file's name).
    pub(super) fn key(self) -> &'static str {
        match self {
            Io::Busy => "the file is open in another program; close it there and try again",
            Io::NotFound => "the file can't be found",
            Io::NoFolder => "the folder can't be found",
            Io::Denied => "there is no permission to use this file or folder",
            Io::DiskFull => "the disk is full",
            Io::ReadOnly => "the disk is read-only",
            Io::TooLong => "the file name or path is too long",
            Io::BadName => "the file name isn't valid",
            Io::Exists => "the file already exists",
            Io::IsFolder => "this is a folder, not a file",
            Io::Network => "the network folder can't be reached",
            Io::Device => "the disk couldn't be read or written",
            Io::TooLarge => "the file is too large (2 GiB at most)",
            Io::NotAFile => "this isn't a file",
            Io::Outside => "the path is outside the folders automation may use",
        }
    }
}

/// The file error in `lower` (a lower-cased message), by its `os error N` code or its wording.
pub(super) fn io_kind(lower: &str) -> Option<Io> {
    if let Some(code) = os_error_code(lower) {
        let by_code = match code {
            2 => Some(Io::NotFound),
            3 => Some(Io::NoFolder),
            1 | 13 => Some(Io::Denied),
            // Windows: access denied; elsewhere EIO.
            5 if cfg!(windows) => Some(Io::Denied),
            5 => Some(Io::Device),
            32 | 33 | 26 => Some(Io::Busy),
            28 | 39 | 112 => Some(Io::DiskFull),
            19 | 30 => Some(Io::ReadOnly),
            36 | 63 | 206 => Some(Io::TooLong),
            123 => Some(Io::BadName),
            17 | 80 | 183 => Some(Io::Exists),
            21 => Some(Io::IsFolder),
            53 | 59 | 64 | 67 => Some(Io::Network),
            _ => None,
        };
        if by_code.is_some() {
            return by_code;
        }
    }
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if has(&["being used by another process", "sharing violation", "text file busy"]) {
        Some(Io::Busy)
    } else if has(&["access is denied", "permission denied", "operation not permitted"]) {
        Some(Io::Denied)
    } else if has(&["no such file", "cannot find the file", "not found"]) && has(&["file", "path"]) {
        Some(Io::NotFound)
    } else if has(&["cannot find the path"]) {
        Some(Io::NoFolder)
    } else if has(&["no space left", "not enough space", "disk is full"]) {
        Some(Io::DiskFull)
    } else if has(&["read-only file system", "write-protected", "write protected"]) {
        Some(Io::ReadOnly)
    } else if has(&["file name too long", "filename too long"]) {
        Some(Io::TooLong)
    } else if has(&["exceeds 2 gib limit"]) {
        Some(Io::TooLarge)
    } else if has(&["not a regular file"]) {
        Some(Io::NotAFile)
    } else if has(&["is a directory"]) {
        Some(Io::IsFolder)
    } else if has(&["automation path rejected", "automation filesystem access is not granted"]) {
        Some(Io::Outside)
    } else {
        None
    }
}

/// `N` of the last "os error N" in `lower`.
fn os_error_code(lower: &str) -> Option<u32> {
    let at = lower.rfind("os error ")?;
    let digits: String = lower.get(at + "os error ".len()..)?.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The whole of `text` as one message, if it is recognised.
fn sentence(language: Language, text: &str) -> Option<String> {
    if let Some(t) = language.lookup(text).or_else(|| language.lookup(text.trim_end_matches('.'))) {
        return Some(t.to_string());
    }
    if let Some(s) = frame(language, text) {
        return Some(s);
    }
    if let Some(s) = template(language, text) {
        return Some(capitalize(&s));
    }
    let io = io_kind(&text.to_lowercase())?;
    let reason = language.tr(io.key()).into_owned();
    Some(match file_named(text) {
        Some(name) => format!("{name}: {reason}"),
        None => capitalize(&reason),
    })
}

/// A message of several sentences ("A. B. C."), when each is recognised.
fn sentences(language: Language, text: &str) -> Option<String> {
    let parts: Vec<&str> = text.split(". ").map(|p| p.trim().trim_end_matches('.')).filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    let done: Option<Vec<String>> = parts.iter().map(|p| sentence(language, p)).collect();
    let done = done?;
    let mut out = done.iter().map(|s| s.trim_end_matches('.')).collect::<Vec<_>>().join(". ");
    out.push('.');
    Some(out)
}

/// `text` as the reason inside another message (lower case), if it is recognised.
fn reason(language: Language, text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(t) = language.lookup(text).or_else(|| language.lookup(text.trim_end_matches('.'))) {
        return Some(decapitalize(t));
    }
    if let Some(s) = frame(language, text) {
        return Some(decapitalize(&s));
    }
    if let Some(s) = template(language, text) {
        return Some(s);
    }
    // A file error's reason is said without the file's name: the message around it names it.
    if let Some(io) = io_kind(&text.to_lowercase()) {
        return Some(language.tr(io.key()).into_owned());
    }
    looks_translated(text).then(|| text.to_string())
}

/// The reason, or the general one.
fn reason_or_general(language: Language, text: &str) -> String {
    reason(language, text).unwrap_or_else(|| language.tr(SOMETHING_WRONG).into_owned())
}

/// The engine's error frames (`EngineError`'s wording).
fn frame(language: Language, text: &str) -> Option<String> {
    if let Some(rest) = text.strip_prefix("command `")
        && let Some((id, why)) = rest.split_once("` is not available right now: ")
    {
        let label = label_of(language, id);
        let why = reason(language, why);
        let (template, values): (&str, Vec<(&str, String)>) = match (label, why) {
            (Some(l), Some(r)) => ("“{label}” isn't available right now: {reason}", vec![("label", l), ("reason", r)]),
            (None, Some(r)) => ("This command isn't available right now: {reason}", vec![("reason", r)]),
            (Some(l), None) => ("“{label}” isn't available right now", vec![("label", l)]),
            (None, None) => ("This command isn't available right now", vec![]),
        };
        return Some(fill(language, template, &values));
    }
    if let Some(rest) = text.strip_prefix("invalid parameters for `")
        && let Some((id, why)) = rest.split_once("`: ")
    {
        if let Some(r) = reason(language, why) {
            return Some(capitalize(&r));
        }
        return Some(couldnt_run(language, id));
    }
    if let Some(rest) = text.strip_prefix("internal error in `") {
        let id = rest.split_once('`').map_or("", |(id, _)| id);
        return Some(match label_of(language, id) {
            Some(l) => fill(language, "“{label}” ran into a problem; the presentation was kept as it was", &[("label", l)]),
            None => language.tr("This command ran into a problem; the presentation was kept as it was").into_owned(),
        });
    }
    if text.starts_with("unknown command `") || text.starts_with("unknown UI command `") {
        return Some(language.tr("There is no such command").into_owned());
    }
    None
}

fn couldnt_run(language: Language, id: &str) -> String {
    match label_of(language, id) {
        Some(l) => fill(language, "Couldn't run “{label}”", &[("label", l)]),
        None => language.tr("Couldn't run this command").into_owned(),
    }
}

/// The label of command `id` in `language`, when the catalogue translates it (an English label
/// is left out rather than shown).
fn label_of(language: Language, id: &str) -> Option<String> {
    let label = deckcraft_engine::find_command(id).map(|c| c.label).or_else(|| crate::UI_COMMANDS.iter().find(|c| c.0 == id).map(|c| c.1))?;
    let shown = language.tr(label);
    if shown == label {
        return None;
    }
    Some(shown.trim_end_matches('…').trim_end_matches("...").to_string())
}

/// The first message template `text` matches, filled in.
fn template(language: Language, text: &str) -> Option<String> {
    for (en, translated) in language.messages() {
        if !en.contains('{') {
            if *en == text || en.trim_end_matches('.') == text.trim_end_matches('.') {
                return Some((*translated).to_string());
            }
            continue;
        }
        if let Some(values) = match_template(en, text) {
            let filled: Vec<(&str, String)> = values
                .into_iter()
                .map(|(k, v)| if matches!(k, "error" | "reason") { (k, reason_or_general(language, v)) } else { (k, v.to_string()) })
                .collect();
            return Some(fill(Language::En, translated, &filled));
        }
    }
    None
}

/// The values of `template`'s `{name}`s in `text`, when `text` has the template's shape. A
/// value is never empty; a placeholder runs to the first occurrence of the text after it.
fn match_template<'t, 'a>(template: &'t str, text: &'a str) -> Option<Vec<(&'t str, &'a str)>> {
    let mut values = Vec::new();
    let mut tpl = template;
    let mut at = 0usize;
    while !tpl.is_empty() {
        if let Some(rest) = tpl.strip_prefix('{') {
            let (name, after) = rest.split_once('}')?;
            let literal_end = after.find('{').unwrap_or(after.len());
            let literal = after.get(..literal_end)?;
            let remaining = text.get(at..)?;
            let len = if literal.is_empty() {
                if literal_end < after.len() {
                    return None; // two placeholders in a row can't be told apart
                }
                remaining.len()
            } else {
                remaining.find(literal)?
            };
            let value = remaining.get(..len)?;
            if value.trim().is_empty() {
                return None;
            }
            values.push((name, value));
            at += len;
            tpl = after;
        } else {
            let literal_end = tpl.find('{').unwrap_or(tpl.len());
            let literal = tpl.get(..literal_end)?;
            if !text.get(at..)?.starts_with(literal) {
                return None;
            }
            at += literal.len();
            tpl = tpl.get(literal_end..)?;
        }
    }
    (at == text.len()).then_some(values)
}

/// `template` translated, filled with owned values.
fn fill(language: Language, template: &str, values: &[(&str, String)]) -> String {
    let refs: Vec<(&str, &str)> = values.iter().map(|(k, v)| (*k, v.as_str())).collect();
    language.fill(template, &refs)
}

/// The file a file error names first (`D:\Họp\a.pptx: Access is denied.` → `a.pptx`).
fn file_named(text: &str) -> Option<String> {
    let (path, _) = text.split_once(": ")?;
    if !(path.contains('/') || path.contains('\\') || path.contains('.')) {
        return None;
    }
    let name = std::path::Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path);
    let name = name.rsplit(['\\', '/']).next().unwrap_or(name);
    (!name.trim().is_empty()).then(|| name.to_string())
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The first letter lowered, unless the text starts with a name ("Nexus Slide …", "PDF …").
fn decapitalize(s: &str) -> String {
    let mut chars = s.chars();
    let (Some(first), second) = (chars.next(), chars.next()) else { return s.to_string() };
    if s.starts_with("Nexus") || !first.is_uppercase() || second.is_some_and(char::is_uppercase) {
        return s.to_string();
    }
    first.to_lowercase().chain(s.chars().skip(1)).collect()
}

/// English words that mark a sentence as English (whole words, lower case).
const ENGLISH_WORDS: &[&str] = &[
    "the",
    "is",
    "isn't",
    "isn’t",
    "are",
    "aren't",
    "was",
    "were",
    "can't",
    "can’t",
    "couldn't",
    "couldn’t",
    "cannot",
    "not",
    "a",
    "an",
    "to",
    "of",
    "be",
    "has",
    "have",
    "no",
    "must",
    "it",
    "this",
    "that",
    "for",
    "with",
    "in",
    "on",
    "and",
    "or",
    "by",
    "from",
    "only",
    "yet",
    "needs",
    "error",
    "failed",
    "invalid",
    "missing",
    "select",
    "open",
    "file",
    "slide",
    "slides",
    "there",
    "please",
];

/// Whether `text` is already a Vietnamese sentence (a message built with [`Language::fill`], or a
/// host's own): more words with Vietnamese letters than English words, not counting quoted
/// names, paths and file names.
pub(super) fn looks_translated(text: &str) -> bool {
    let (mut vi, mut en, mut quoted) = (0usize, 0usize, false);
    for w in text.split_whitespace() {
        let opens = w.contains('“');
        let closes = w.contains('”');
        if quoted || opens {
            quoted = !closes && (quoted || opens);
            continue;
        }
        let core = w.trim_matches(|c: char| !c.is_alphanumeric());
        if core.is_empty() || w.contains(['/', '\\']) || has_extension(core) {
            continue;
        }
        if core.chars().any(|c| VI_LETTERS.contains(c)) {
            vi += 1;
        } else if ENGLISH_WORDS.contains(&core.to_lowercase().as_str()) {
            en += 1;
        }
    }
    vi > 0 && vi >= en
}

/// `name.ext` with a short extension.
fn has_extension(word: &str) -> bool {
    word.rsplit_once('.')
        .is_some_and(|(stem, ext)| !stem.is_empty() && (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// Whether `text` is logged for the first time: what is on screen is said again every frame.
fn first_time(text: &str) -> bool {
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let seen = SEEN.get_or_init(|| Mutex::new(HashSet::new()));
    match seen.lock() {
        Ok(mut s) => {
            if s.len() > 256 {
                s.clear();
            }
            s.insert(text.to_string())
        }
        Err(_) => false,
    }
}

/// Logs an English message that had no translation, once per message.
fn warn_once(text: &str) {
    if first_time(text) {
        log::warn!("untranslated message shown as a general one: {text}");
    }
}

/// How what [`save_failed`] says begins.
const NOT_SAVED: &str = "Chưa lưu được";

/// Whether a message already in the interface's language tells of a save that failed, and what
/// to do about it.
pub fn is_failed_save(said: &str) -> bool {
    said.starts_with(NOT_SAVED)
}

/// What the writer adds to an "access denied" from Windows when it is the folder that refuses.
const FOLDER_REFUSES: &str = ". This folder doesn't let the app create files in it";

/// Why a save can't be made, when the person can do something about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SaveTrouble {
    NoFolder,
    Full,
    Denied,
    Busy,
    /// Windows says "access denied" for a file another program has open, and for a folder that
    /// lets nothing be replaced.
    BusyOrDenied,
}

impl SaveTrouble {
    /// What the system's error `code` means for a save: other numbers on Windows than elsewhere.
    /// `folder`: the new file could not even be made beside the old one.
    fn of(code: i64, windows: bool, folder: bool) -> Option<Self> {
        Some(match (windows, code) {
            // The folder, the drive or the network place it is on is gone.
            (true, 2 | 3 | 15 | 20 | 21 | 53 | 55 | 59 | 64 | 67 | 121 | 1167 | 1222 | 1231 | 1232) | (false, 2 | 6 | 19) => Self::NoFolder,
            (true, 39 | 112) | (false, 28) => Self::Full,
            (true, 5) if !folder => Self::BusyOrDenied,
            (true, 5 | 19) | (false, 1 | 13 | 30) => Self::Denied,
            (true, 32 | 33 | 1224) | (false, 16 | 26) => Self::Busy,
            _ => return None,
        })
    }

    /// Why, and what to do. The commands are named as this app's menus name them.
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::NoFolder => {
                ("không thấy thư mục chứa tệp. Có thể USB đã rút hoặc mất kết nối mạng", "cắm lại rồi bấm Lưu, hoặc dùng Lưu thành để lưu chỗ khác")
            }
            Self::Full => ("ổ đĩa đã đầy", "xóa bớt tệp rồi bấm Lưu, hoặc dùng Lưu thành để lưu sang ổ khác"),
            Self::Denied => ("không được phép ghi vào thư mục này", "dùng Lưu thành để lưu chỗ khác"),
            Self::Busy => ("tệp đang mở ở chương trình khác", "đóng tệp ở đó rồi bấm Lưu, hoặc dùng Lưu thành để lưu chỗ khác"),
            Self::BusyOrDenied => (
                "tệp có thể đang mở ở chương trình khác, hoặc thư mục không cho ghi",
                "đóng tệp ở chương trình kia rồi bấm Lưu, hoặc dùng Lưu thành để lưu chỗ khác",
            ),
        }
    }
}

/// What a save of the file `name` that failed with `error` says in Vietnamese: that it isn't
/// saved, why, that the document is still there, and what to do. `None` for an error the person
/// can't act on, which is said as any other. Without a `name` the file is the one `error` starts
/// with (`{path}: {the system's words} (os error N)`).
fn save_failed(name: Option<&str>, error: &str) -> Option<String> {
    said_of_save(name, error, cfg!(windows))
}

fn said_of_save(name: Option<&str>, error: &str, windows: bool) -> Option<String> {
    let at = error.rfind("(os error ")?;
    let (before, rest) = (error.get(..at)?, error.get(at + "(os error ".len()..)?);
    let (code, after) = rest.split_once(')')?;
    let folder = after == FOLDER_REFUSES;
    if !(folder || after.trim_matches(['.', ' ']).is_empty()) {
        return None;
    }
    let (why, what_now) = SaveTrouble::of(code.trim().parse().ok()?, windows, folder)?.words();
    if first_time(error) {
        log::warn!("a save failed: {error}");
    }
    let path = name.or_else(|| before.rfind(": ").and_then(|end| before.get(..end))).unwrap_or_default();
    // Either separator: a Windows path is written with `\` whatever system reads the message.
    let file = path.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    let file = if file.is_empty() { String::new() } else { format!(" “{file}”") };
    Some(format!("{NOT_SAVED}{file}: {why}. Tài liệu vẫn đang mở: {what_now}."))
}

#[cfg(test)]
mod save_tests {
    use super::*;

    /// Whoever pressed Save is told that it isn't saved, why, that the work is still there, and
    /// what to do, whichever system says so in whatever language.
    #[test]
    fn a_failed_save_says_why_and_what_to_do() {
        let says = |code: i64, windows: bool| said_of_save(None, &format!("C:\\Sổ sách\\Sổ quỹ.pptx: Lỗi. (os error {code})"), windows);
        for (codes, windows, why, what_now) in [
            (&[2, 3, 15, 21, 53, 55, 64, 67, 1167, 1222][..], true, "không thấy thư mục", "cắm lại"),
            (&[2], false, "không thấy thư mục", "cắm lại"),
            (&[39, 112], true, "đã đầy", "xóa bớt"),
            (&[28], false, "đã đầy", "xóa bớt"),
            (&[19], true, "không được phép ghi", "Lưu thành"),
            (&[5], true, "có thể đang mở ở chương trình khác, hoặc thư mục không cho ghi", "đóng tệp"),
            (&[1, 13, 30], false, "không được phép ghi", "Lưu thành"),
            (&[32, 33], true, "chương trình khác", "đóng tệp"),
        ] {
            for &code in codes {
                let said = says(code, windows).unwrap_or_else(|| panic!("{code} says nothing"));
                assert!(said.starts_with("Chưa lưu được “Sổ quỹ.pptx”: "), "{said}");
                assert!(said.contains("Tài liệu vẫn đang mở") && said.contains("Lưu thành"), "{said}");
                assert!(said.contains(why) && said.contains(what_now), "{code}: {said}");
            }
        }
        assert_eq!(says(9999, true), None, "said as any other error");
        assert_eq!(says(5, false), None, "elsewhere 5 is a failing drive");
        // The folder refuses the new file itself: nothing is open anywhere.
        let refused = said_of_save(None, &format!("C:\\Sổ sách\\a.x: Từ chối. (os error 5){FOLDER_REFUSES}"), true).unwrap_or_default();
        assert!(refused.contains("không được phép ghi vào thư mục") && !refused.contains("chương trình khác"), "{refused}");
        assert!(include_str!("../../../engine/src/nexus_save.rs").contains(FOLDER_REFUSES), "the writer says it otherwise");
        // An export that is refused so says what it said.
        let export = "/a/b.pdf: Permission denied (os error 13)";
        assert_eq!(message(Language::Vi, &format!("{export}{FOLDER_REFUSES}")), message(Language::Vi, export));
        assert_eq!(said_of_save(None, "Sorting isn't allowed", false), None);
        assert!(said_of_save(Some("/a/b.pptx"), "No such file (os error 2)", false).is_some_and(|said| said.contains("“b.pptx”")));
    }

    /// Only a save: opening a file says what it said.
    #[test]
    fn a_save_is_told_from_an_open_by_its_message() {
        let error = "/x/Giới thiệu.pptx: Permission denied (os error 13)";
        let (saved, opened) = (message(Language::Vi, &format!("Couldn't save Giới thiệu.pptx: {error}")), message(Language::Vi, error));
        if !cfg!(windows) {
            assert!(saved.starts_with("Chưa lưu được “Giới thiệu.pptx”: "), "{saved}");
        }
        assert!(!opened.contains("Chưa lưu"), "{opened}");
        assert_eq!(Language::Vi.tr("Save"), "Lưu");
        assert_eq!(Language::Vi.tr("Save As"), "Lưu thành");
    }
}
