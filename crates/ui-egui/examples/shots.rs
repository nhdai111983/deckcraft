//! Offscreen screenshots of the Nexus Slide window for review (headless, wgpu), in Vietnamese
//! (the Nexus default) and in English:
//!
//! ```sh
//! cargo run -p deckcraft-ui-egui --example shots -- <out-dir> [prefix]
//! ```
//!
//! Writes `<prefix>vi-<tab>.png` for the main ribbon tabs, `<prefix>vi-file.png` (File) and
//! `<prefix>en-home.png`. The prefix defaults to `dc-`.

use std::sync::Arc;

use deckcraft_ui_egui::{Platform, SlideApp, nexus_i18n};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

struct Window(SlideApp);

impl eframe::App for Window {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.0.raw_input_hook(ctx, raw);
    }
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.0.logic(ctx);
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.ui(ui);
    }
}

fn window(width: f32, height: f32, vietnamese: bool) -> Harness<'static, Window> {
    let builder = Harness::builder().with_size(egui::vec2(width, height)).with_pixels_per_point(1.0).with_step_dt(1.0 / 60.0).wgpu();
    let mut h = builder.build_eframe(move |cc| {
        let app_info =
            craft::host::AppInfo { id: "nexus-slides", name: deckcraft_ui_egui::flavor::app_name(), version: deckcraft_ui_egui::flavor::version() };
        let mut host = craft::host::Host::builder(app_info).files(Arc::new(craft::host::ScriptedFiles::new()));
        if vietnamese {
            nexus_i18n::use_vietnamese();
            host = host.i18n(nexus_i18n::catalogs()).lang(nexus_i18n::lang_for(None));
        }
        let clipboard = craft::platform::clipboard::Clipboard::new(craft::platform::clipboard::MemoryClipboard::default());
        let platform = Platform {
            install: craft::ui::runtime::InstallSpec::new(Default::default(), Arc::new(craft::window::system::SystemWindows))
                .app_id("nexus-slides")
                .clipboard(clipboard),
            host: host.build(),
            settings: craft::settings::Location::Memory,
            intake: None,
            audio_out: None,
            control: None,
            frame: craft::window::policy::Frame::Native,
            at_exit: None,
        };
        let mut app = SlideApp::new(&cc.egui_ctx, platform).unwrap_or_else(|e| panic!("window: {e}"));
        if !vietnamese {
            // "Tự động" is Vietnamese in the Nexus build: the English shots pick English.
            app.ui.language = "en".into();
        }
        if let Err(e) = deckcraft_engine::sample::open_sample(&mut app.session) {
            eprintln!("sample deck: {e}");
        }
        Window(app)
    });
    h.run_steps(20);
    h
}

fn shot(h: &mut Harness<'_, Window>, dir: &std::path::Path, name: &str) {
    h.run_steps(8);
    match h.render() {
        Ok(img) => {
            let path = dir.join(name);
            match img.save(&path) {
                Ok(()) => println!("{} ({}x{})", path.display(), img.width(), img.height()),
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        }
        Err(e) => eprintln!("{name}: render failed: {e}"),
    }
}

/// Clicks the topmost tab named `label`, if there is one.
fn tab(h: &mut Harness<'_, Window>, label: &str) -> bool {
    match h.query_all_by_label(label).min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y)) {
        Some(n) => {
            n.click();
            true
        }
        None => {
            eprintln!("no widget named {label:?}");
            false
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().unwrap_or_else(|| "shots".into()));
    let prefix = args.next().unwrap_or_else(|| "dc-".into());
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("{}: {e}", dir.display());
        return;
    }
    // English first: the Vietnamese window turns Vietnamese command labels on for the process.
    let mut en = window(1440.0, 900.0, false);
    shot(&mut en, &dir, &format!("{prefix}en-home.png"));
    let mut vi = window(1440.0, 900.0, true);
    shot(&mut vi, &dir, &format!("{prefix}vi-home.png"));
    for (label, name) in [
        ("Chèn", "insert"),
        ("Thiết kế", "design"),
        ("Chuyển tiếp", "transitions"),
        ("Hiệu ứng", "animations"),
        ("Trình chiếu", "slideshow"),
        ("Xem", "view"),
    ] {
        if tab(&mut vi, label) {
            shot(&mut vi, &dir, &format!("{prefix}vi-{name}.png"));
        }
    }
    if tab(&mut vi, "Tệp") {
        shot(&mut vi, &dir, &format!("{prefix}vi-file.png"));
    }
    let mut narrow = window(1024.0, 768.0, true);
    shot(&mut narrow, &dir, &format!("{prefix}vi-1024.png"));
}
