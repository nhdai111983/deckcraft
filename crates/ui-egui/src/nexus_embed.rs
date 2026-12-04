//! NexusOffice: the app in a tab of a host window (the NexusOffice window), sharing that window's
//! egui context, and its one framework runtime, with the other apps' tabs.
//!
//! The host installs the runtime once on its context (`craft::ui::shell::embed::install`), runs the
//! window's close path itself, and each frame hands the tab in front the hooks a window of the app's
//! own runs: [`SlideApp::raw_input_hook`], [`SlideApp::logic`] and [`SlideApp::ui`]. The app is made
//! with [`SlideApp::embedded`]; a tab coming forward calls [`SlideApp::reactivate`] first.

use crate::SlideApp;
use std::sync::atomic::{AtomicU64, Ordering};

/// A number of its own for each tab's app in the process.
pub(crate) fn next_tab_id() -> u64 {
    static TABS: AtomicU64 = AtomicU64::new(0);
    TABS.fetch_add(1, Ordering::Relaxed).saturating_add(1)
}

/// Which tab's app last installed its host services on the context.
fn host_owner() -> egui::Id {
    egui::Id::unique("nexus-embed-host-owner")
}

impl SlideApp {
    /// Whether the app is in a host window's tab ([`SlideApp::embedded`]).
    pub fn is_embedded(&self) -> bool {
        self.embed.is_some()
    }

    /// The tab came forward in the host window: installs this app's interface fonts again when
    /// another tab's app replaced them (rebuilding the font atlas costs a frame), and its host
    /// services.
    pub fn reactivate(&mut self, ctx: &egui::Context) {
        if !self.own_fonts_installed(ctx) {
            crate::app::ui_fonts().ui_language(self.host.language_code()).install(ctx);
        }
        self.claim_host(ctx);
        ctx.request_repaint();
    }

    /// In a host window's tab, puts this app's host services (its name, words, files) on the
    /// context when another tab's app had put its own there.
    pub(crate) fn claim_host(&self, ctx: &egui::Context) {
        let Some(id) = self.embed else { return };
        if ctx.data(|d| d.get_temp::<u64>(host_owner())) != Some(id) {
            self.host.clone().install(ctx);
            ctx.data_mut(|d| d.insert_temp(host_owner(), id));
        }
    }

    /// Whether the window's fonts have this app's interface face (another app's set may not).
    pub(crate) fn own_fonts_installed(&self, ctx: &egui::Context) -> bool {
        ctx.fonts(|f| self.font_faces.iter().all(|name| f.definitions().font_data.contains_key(name)))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::{Platform, SlideApp};

    /// A host window: one egui context, one runtime, the front tab's app drawn in it.
    struct Window {
        tabs: Vec<SlideApp>,
        front: usize,
    }

    impl Window {
        fn front(&mut self) -> &mut SlideApp {
            &mut self.tabs[self.front]
        }
    }

    impl eframe::App for Window {
        fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
            self.front().raw_input_hook(ctx, raw);
        }

        fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
            self.front().logic(ctx);
        }

        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            self.front().ui(ui);
        }
    }

    fn platform(name: &'static str) -> Platform {
        let host = craft::host::Host::builder(craft::host::AppInfo { id: "deckcraft", name, version: crate::flavor::version() })
            .files(Arc::new(craft::host::ScriptedFiles::new()))
            .build();
        let clipboard = craft::platform::clipboard::Clipboard::new(craft::platform::clipboard::MemoryClipboard::default());
        Platform {
            install: craft::ui::runtime::InstallSpec::new(Default::default(), Arc::new(craft::window::system::SystemWindows)).clipboard(clipboard),
            host,
            settings: craft::settings::Location::Memory,
            intake: None,
            audio_out: None,
            control: None,
            frame: craft::window::policy::Frame::Native,
            at_exit: None,
        }
    }

    /// The host window over two embedded apps, the first in front.
    fn window() -> egui_kittest::Harness<'static, Window> {
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_step_dt(1.0 / 60.0).build_eframe(|cc| {
            // The host installs the runtime once, for every tab.
            let mut host_install = platform("NexusOffice").install;
            host_install.jobs = None;
            craft::ui::shell::embed::install(&cc.egui_ctx, host_install, &crate::app::ui_fonts()).expect("the host installs the runtime");
            let tabs = ["Nexus Slide A", "Nexus Slide B"]
                .into_iter()
                .map(|name| SlideApp::embedded(&cc.egui_ctx, platform(name)).expect("an embedded app needs no runtime of its own"))
                .collect();
            Window { tabs, front: 0 }
        });
        h.run_steps(6);
        h
    }

    /// Two apps in tabs of one window, one runtime: a second app installs no runtime of its own,
    /// each keeps its own presentation, the tab in front gets the commands, and its host services
    /// are the ones in force.
    #[test]
    fn two_embedded_apps_share_the_runtime_and_keep_their_own_presentations() {
        let mut h = window();
        let ctx = h.ctx.clone();
        let app_name = |ctx: &egui::Context| craft::host::Host::try_of_ctx(ctx).map(|host| host.app().name.to_string());
        assert!(h.state().tabs.iter().all(SlideApp::is_embedded));
        assert_eq!(app_name(&ctx).as_deref(), Some("Nexus Slide A"), "the tab in front's services");
        h.state_mut().front().session.execute("file.new", &serde_json::json!({})).expect("a new presentation in the first tab");
        h.run_steps(4);
        assert_eq!(h.state().tabs[0].session.documents().len(), 1);
        assert!(h.state().tabs[1].session.documents().is_empty(), "the tab behind gets nothing");

        h.state_mut().front = 1;
        h.state_mut().tabs[1].reactivate(&ctx);
        h.run_steps(4);
        assert_eq!(app_name(&ctx).as_deref(), Some("Nexus Slide B"));
        for _ in 0..2 {
            h.state_mut().front().session.execute("file.new", &serde_json::json!({})).expect("new presentations in the second tab");
        }
        h.run_steps(4);
        assert_eq!(h.state().tabs[1].session.documents().len(), 2);
        assert_eq!(h.state().tabs[0].session.documents().len(), 1, "the first tab keeps its own");

        // Another app installs a font set of its own: back in front, the tab installs its fonts again.
        ctx.set_fonts(egui::FontDefinitions::default());
        h.run_steps(2);
        h.state_mut().front = 0;
        h.state_mut().tabs[0].reactivate(&ctx);
        h.run_steps(4);
        assert!(h.state().tabs[0].own_fonts_installed(&ctx), "the interface fonts are back");
        assert_eq!(app_name(&ctx).as_deref(), Some("Nexus Slide A"));
    }
}
