//! NexusOffice: Insert › Screenshot, as a screen clipping (`insert.screenshot`).
//!
//! The operating system's own clipping tool takes the picture and puts it on the clipboard
//! (Windows: the Snipping Tool's screen clip; macOS: `screencapture`; Linux: `gnome-screenshot`
//! or `spectacle`). The presentation waits for a new picture there and inserts it on the slide.
//! This window never reads the screen itself; a clipping the person cancels inserts nothing, and
//! after [`WAIT`] the wait ends with a message.

use std::hash::{Hash, Hasher};
use std::time::Duration;

use serde_json::{Value, json};
use web_time::Instant;

use crate::SlideApp;

/// How long the presentation waits for the clipping.
pub(crate) const WAIT: Duration = Duration::from_secs(120);
/// How often the clipboard is looked at while waiting.
const POLL: Duration = Duration::from_millis(400);

/// A clipping being taken: when the wait ends, when to look next, and what the clipboard held
/// before (so the picture that was already there isn't taken for the clipping).
#[derive(Clone, Debug)]
pub(crate) struct Waiting {
    pub(crate) until: Instant,
    pub(crate) next: Instant,
    pub(crate) before: Option<u64>,
}

fn fingerprint(png: &[u8]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    png.hash(&mut h);
    h.finish()
}

fn clipboard_picture(app: &mut SlideApp) -> Option<Vec<u8>> {
    app.services.clipboard_image.as_mut().and_then(|read| read())
}

/// Opens the system's clipping tool, or says why it can't.
#[cfg(not(target_arch = "wasm32"))]
fn open_clipping_tool() -> Result<(), &'static str> {
    use std::process::{Command, Stdio};
    let tries: &[(&str, &[&str])] = if cfg!(target_os = "windows") {
        &[("explorer.exe", &["ms-screenclip:"])]
    } else if cfg!(target_os = "macos") {
        &[("screencapture", &["-i", "-c"])]
    } else {
        &[("gnome-screenshot", &["-a", "-c"]), ("spectacle", &["-b", "-r", "-c"])]
    };
    for (program, args) in tries {
        if Command::new(program).args(*args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok() {
            return Ok(());
        }
    }
    Err("No screen clipping tool was found on this computer.")
}

#[cfg(target_arch = "wasm32")]
fn open_clipping_tool() -> Result<(), &'static str> {
    Err("Screen clipping works in the desktop app.")
}

/// Starts a screen clipping: notes the clipboard, opens the system's tool and waits.
pub(crate) fn start(app: &mut SlideApp) -> Result<Value, String> {
    if app.services.clipboard_image.is_none() {
        return Err("Screen clipping works in the desktop app.".into());
    }
    if app.session.active().is_none() {
        return Err("No presentation is open.".into());
    }
    let before = clipboard_picture(app).as_deref().map(fingerprint);
    open_clipping_tool().map_err(str::to_string)?;
    let now = Instant::now();
    app.screen_clip = Some(Waiting { until: now + WAIT, next: now + POLL, before });
    app.set_status("Select an area of the screen; it is inserted on the slide.");
    Ok(json!({"pending": "screenClipping"}))
}

/// While a clipping is being taken: inserts the new clipboard picture once it is there.
pub(crate) fn poll(app: &mut SlideApp, ctx: &egui::Context) {
    let Some(w) = app.screen_clip.clone() else { return };
    let now = Instant::now();
    ctx.request_repaint_after(POLL);
    if now < w.next {
        return;
    }
    if let Some(png) = clipboard_picture(app)
        && Some(fingerprint(&png)) != w.before
    {
        app.screen_clip = None;
        let data = deckcraft_engine::cmd::base64_encode(&png);
        match app.session.execute("insert.picture", &json!({"name": "Screen clipping.png", "data": data})) {
            Ok(_) => app.set_status("Screen clipping inserted"),
            Err(_) => app.set_status("The screen clipping couldn't be inserted."),
        }
        return;
    }
    if now > w.until {
        app.screen_clip = None;
        app.set_status("No screen clipping was taken.");
        return;
    }
    if let Some(w) = app.screen_clip.as_mut() {
        w.next = now + POLL;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Two different pictures: the first slide drawn at two sizes.
    fn png(scale: f64) -> Vec<u8> {
        let s = deckcraft_engine::Session::with_new();
        let d = s.active().unwrap();
        deckcraft_engine::cmd::file::render_png(&d.doc, 0, scale, false).0
    }

    fn app() -> SlideApp {
        SlideApp::new(deckcraft_engine::Session::with_new(), crate::Services::default())
    }

    fn pictures(a: &SlideApp) -> usize {
        a.session.active().map_or(0, |d| d.shapes().iter().filter(|s| matches!(s.kind, deckcraft_model::ShapeKind::Picture { .. })).count())
    }

    /// A clipping inserts the new clipboard picture, not the one already there, and only once.
    #[test]
    fn a_clipping_inserts_the_new_clipboard_picture() {
        let clip = Rc::new(RefCell::new(png(0.1)));
        let mut a = app();
        let read = clip.clone();
        a.services.clipboard_image = Some(Box::new(move || Some(read.borrow().clone())));
        let before = clipboard_picture(&mut a).as_deref().map(fingerprint);
        let past = Instant::now();
        a.screen_clip = Some(Waiting { until: past + WAIT, next: past, before });
        let ctx = egui::Context::default();
        poll(&mut a, &ctx);
        assert_eq!(pictures(&a), 0, "the picture already there is not the clipping");
        assert!(a.screen_clip.is_some(), "still waiting");
        *clip.borrow_mut() = png(0.2);
        if let Some(w) = a.screen_clip.as_mut() {
            w.next = Instant::now();
        }
        poll(&mut a, &ctx);
        assert_eq!(pictures(&a), 1, "the clipping is inserted");
        assert!(a.screen_clip.is_none(), "and the wait is over");
    }

    /// The wait ends with a message when nothing comes; without a clipboard there is no clipping.
    #[test]
    fn a_clipping_that_never_comes_ends_the_wait() {
        let mut a = app();
        a.services.clipboard_image = Some(Box::new(|| None));
        let now = Instant::now();
        a.screen_clip = Some(Waiting { until: now, next: now, before: None });
        std::thread::sleep(Duration::from_millis(5));
        poll(&mut a, &egui::Context::default());
        assert!(a.screen_clip.is_none());
        assert_eq!(pictures(&a), 0);
        let mut b = app();
        assert!(start(&mut b).is_err(), "no clipboard, no clipping");
    }
}
