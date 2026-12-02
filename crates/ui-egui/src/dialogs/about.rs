use craft::ui::dialog::{DialogHost, DialogId};
use craft::ui::patterns::form_dialogs::{AboutImage, AboutInfo, AboutLayout, AboutLink, AboutTab, HostedAbout};
use deckcraft_engine::links;
use serde_json::Value;

use crate::SlideApp;

/// Product information shared by every opening of About. NexusOffice: Nexus Slide's About, with the
/// attribution to upstream in its text and no community links.
fn about_info() -> AboutInfo {
    use deckcraft_engine::nexus::{ABOUT_SUITE, ATTRIBUTION, COPYRIGHT, UPSTREAM_COPYRIGHT};
    AboutInfo::new(
        crate::flavor::app_name(),
        format!(
            "Presentations and slide shows, in pure Rust.\n{}\nAn open-source, clean-room project. Not affiliated with Microsoft.\n{}",
            ABOUT_SUITE.0, ATTRIBUTION.0
        ),
        build_version(),
    )
    .mark(AboutImage::svg(crate::flavor::app_name(), include_bytes!("../../../../nexus/assets/nexus-slide.svg")))
    .links([AboutLink::new("Source on GitHub", links::GITHUB), AboutLink::new("Report a problem", links::ISSUES)])
    .built_with(format!("{COPYRIGHT} · {UPSTREAM_COPYRIGHT}"))
}

/// "Version X.Y.Z", with the build of [`build_version`].
pub fn version_line() -> String {
    format!("Version {}", build_version())
}

/// "X.Y.Z" plus, for release builds, the short commit and build date. The version comes from
/// `[workspace.package] version` (the single source of truth, `cargo xtask version`); the release
/// workflow sets `DECKCRAFT_BUILD_SHA` / `DECKCRAFT_BUILD_DATE` at build time.
fn build_version() -> String {
    let mut s = crate::flavor::version().to_string();
    let sha = option_env!("DECKCRAFT_BUILD_SHA").map(|s| s.get(..9).unwrap_or(s)).filter(|s| !s.is_empty());
    let date = option_env!("DECKCRAFT_BUILD_DATE").filter(|s| !s.is_empty());
    match (sha, date) {
        (Some(sha), Some(date)) => s.push_str(&format!(" ({sha}, {date})")),
        (Some(x), None) | (None, Some(x)) => s.push_str(&format!(" ({x})")),
        (None, None) => {}
    }
    s
}

/// Opens the product information or the requested credits tab.
pub(crate) fn open(_app: &mut SlideApp, _ctx: &egui::Context, host: &mut DialogHost, params: &Value) -> Result<Option<DialogId>, String> {
    let tab = match params.get("tab").and_then(Value::as_str) {
        Some("contributors") => AboutTab::Contributors,
        Some("models") => AboutTab::Models,
        _ => AboutTab::About,
    };
    Ok(Some(host.open(HostedAbout::new(about_info(), super::credits::credits()).layout(AboutLayout::Column).tab(tab))))
}

/// Opens each activated product or contributor link once, including across passes of a frame.
pub(crate) fn pump(app: &mut SlideApp, _ctx: &egui::Context, host: &mut DialogHost) {
    if let Some(url) = host.get_mut::<HostedAbout>().and_then(HostedAbout::take_link) {
        app.open_url(&url);
    }
}
