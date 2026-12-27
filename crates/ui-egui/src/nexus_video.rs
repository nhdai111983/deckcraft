//! NexusOffice: writing a video in the background. It takes minutes for a long deck, so it runs on
//! a thread over a copy of the presentation, with a window that shows how far it is; Cancel (or
//! Escape) stops it and leaves no file.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

use serde_json::Value;

use crate::SlideApp;

/// `progress` counts in these.
const WHOLE: f64 = 10_000.0;
/// The time left is guessed only after this many seconds.
const GUESS_AFTER: f64 = 3.0;

/// A video being written on a thread.
pub struct VideoJob {
    path: String,
    started_ms: f64,
    progress: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    rx: Receiver<Result<(), String>>,
}

impl Drop for VideoJob {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Whether `file.export` writes `format` as a video.
pub(crate) fn is_video(format: &str) -> bool {
    matches!(format, "mp4" | "webm")
}

impl SlideApp {
    /// Write the presentation shown as a video at `path`, without blocking the window.
    pub(crate) fn export_video(&mut self, path: &str, format: &str, params: Value) {
        if self.video_job.is_some() {
            return;
        }
        let Some(doc) = self.session.active().map(|d| d.doc.clone()) else { return };
        let (tx, rx) = std::sync::mpsc::channel();
        let job = VideoJob {
            path: path.to_string(),
            started_ms: crate::now_ms(),
            progress: Arc::new(AtomicU32::new(0)),
            stop: Arc::new(AtomicBool::new(false)),
            rx,
        };
        let (progress, stop) = (job.progress.clone(), job.stop.clone());
        let (file, format) = (path.to_string(), format.to_string());
        let write = move || {
            let mut tell = |done: f64| {
                progress.store((done * WHOLE) as u32, Ordering::Relaxed);
                !stop.load(Ordering::Relaxed)
            };
            let r = deckcraft_engine::cmd::file::write_video(&doc, &file, &format, &params, &mut tell);
            let _ = tx.send(r.map(|_| ()).map_err(|e| e.to_string()));
        };
        // Without threads (the web build) it is written at once.
        #[cfg(target_arch = "wasm32")]
        write();
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(e) = std::thread::Builder::new().name("deckcraft-video".into()).spawn(write) {
            self.set_status(e.to_string());
            return;
        }
        self.video_job = Some(job);
    }

    /// The progress window over everything while a video is written; the result when it is done.
    pub(crate) fn video_ui(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.video_job else { return };
        let lang = self.ui.language;
        let done = match job.rx.try_recv() {
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(lang.tr("The video export stopped unexpectedly").into_owned())),
            Ok(r) => Some(r),
        };
        if let Some(r) = done {
            let path = job.path.clone();
            self.video_job = None;
            match r {
                Ok(()) => self.set_status(lang.fill("Exported {path}", &[("path", &path)])),
                Err(e) => {
                    let name = crate::file_dialogs::file_name(&path);
                    let e = lang.tr(&e).into_owned();
                    self.notify(lang.fill("Couldn't export {name}: {error}", &[("name", &name), ("error", &e)]));
                }
            }
            return;
        }
        let part = f64::from(job.progress.load(Ordering::Relaxed)) / WHOLE;
        let gone = ((crate::now_ms() - job.started_ms) / 1000.0).max(0.0);
        let name = crate::file_dialogs::file_name(&job.path);
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("nexus-video")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.vertical_centered(|ui| ui.strong(lang.fill("Exporting {name}…", &[("name", &name)])));
            ui.add_space(8.0);
            ui.add(egui::ProgressBar::new(part as f32).desired_height(8.0));
            ui.add_space(4.0);
            let percent = format!("{:.0}", part * 100.0);
            let left = if part > 0.0 && gone > GUESS_AFTER { Some((gone * (1.0 - part) / part).ceil() as u64) } else { None };
            ui.weak(match left {
                Some(s) => lang.fill("{percent}% · about {time} left", &[("percent", &percent), ("time", &format!("{}:{:02}", s / 60, s % 60))]),
                None => lang.fill("{percent}%", &[("percent", &percent)]),
            });
            ui.add_space(8.0);
            crate::nexus_button_row::show(ui, false, |ui| cancel = ui.button(lang.tr("Cancel")).clicked());
        });
        if cancel || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.video_job = None;
            self.set_status(lang.tr("The video export was cancelled").into_owned());
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use egui::vec2;
    use egui_kittest::kittest::Queryable as _;
    use serde_json::json;

    use super::*;

    type Window = egui_kittest::Harness<'static, SlideApp>;

    /// The Export… dialog with a video chosen, saving to `path`.
    fn dialog(path: &std::path::Path) -> Window {
        let picked = path.to_string_lossy().to_string();
        let services = crate::Services { pick_save: Some(Box::new(move |_: &str| Some(picked.clone()))), ..Default::default() };
        let mut session = deckcraft_engine::Session::with_new();
        session.execute("slide.new", &json!({})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1200.0, 900.0)).build_ui_state(
            |ui, app: &mut SlideApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            SlideApp::new(session, services),
        );
        h.run_steps(2);
        h.state_mut().run("app.exportDialog", json!({})).unwrap();
        h.run_steps(2);
        h.get_by_label("Video (.mp4)").click_accesskit();
        h.run_steps(2);
        h.get_by_label("With sound");
        h
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("nexus-video-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn set(h: &mut Window, field: &str, value: &str) {
        h.state_mut().dialog.as_mut().unwrap().fields.insert(field.into(), value.into());
    }

    #[test]
    fn the_file_tab_leads_to_a_video() {
        let dir = folder("page");
        let mut h = dialog(&dir.join("deck.mp4"));
        h.state_mut().dialog = None;
        h.state_mut().run("app.backstage", json!({"page": "export"})).unwrap();
        h.run_steps(3);
        h.get_by_label("Create a Video").click();
        h.run_steps(3);
        h.get_by_label("Create Video").click();
        h.run_steps(3);
        // The Export window is over the page, on the video's own options, and takes a click.
        h.get_by_label("With sound").click();
        h.run_steps(2);
        assert_eq!(h.state().dialog.as_ref().and_then(|d| d.fields.get("fmt")).map(String::as_str), Some("mp4"));
        let sound = h.state().dialog.as_ref().map(|d| d.fields.values().any(|v| v == "false"));
        assert_eq!(sound, Some(true), "the click reached the window");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_video_is_written_while_the_window_goes_on() {
        let dir = folder("write");
        let path = dir.join("deck.mp4");
        let mut h = dialog(&path);
        for (k, v) in [("gifSize", "custom"), ("gifWidth", "160"), ("gifSeconds", "1")] {
            set(&mut h, k, v);
        }
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        assert!(h.state().dialog.is_none(), "the dialog closes at once");
        for _ in 0..600 {
            if h.state().video_job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
            h.run_steps(1);
        }
        let info = deckcraft_media::probe(&Arc::new(std::fs::read(&path).unwrap())).unwrap();
        assert!((info.duration() - 2.0).abs() < 0.2, "two slides of a second: {}", info.duration());
        assert!(h.state().status.as_ref().is_some_and(|(m, _)| m.contains("deck.mp4")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_leaves_no_file() {
        let dir = folder("cancel");
        let path = dir.join("deck.mp4");
        let mut h = dialog(&path);
        set(&mut h, "gifSeconds", "600");
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        let progress = h.state().video_job.as_ref().map(|j| (j.progress.clone(), j.stop.clone())).expect("it is being written");
        h.get_by_label("Cancel").click_accesskit();
        h.run_steps(2);
        assert!(h.state().video_job.is_none() && progress.1.load(Ordering::Relaxed), "the thread is told to stop");
        for _ in 0..600 {
            // The thread's own copies are gone when it has ended.
            if Arc::strong_count(&progress.0) == 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(Arc::strong_count(&progress.0) == 1 && !path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
