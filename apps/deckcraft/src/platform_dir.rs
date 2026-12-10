//! The stable settings folder by the platform's convention, shared with `deckcraft-cli`, which
//! finds the open window's agent connection and the agent settings there (`app_dirs.rs` has the
//! whole resolution, Nightly profiles included).

use std::ffi::OsString;
use std::path::PathBuf;

/// The platform's settings directory. Read from the environment every call, so tests can vary it.
/// NexusOffice: Nexus Slide's own folder names (`deckcraft_engine::nexus`), never DeckCraft's.
pub fn platform_dir(env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        env("HOME").map(|h| PathBuf::from(h).join("Library/Application Support").join(deckcraft_engine::nexus::SETTINGS_DIR))
    } else if cfg!(windows) {
        env("APPDATA").map(|a| PathBuf::from(a).join(deckcraft_engine::nexus::SETTINGS_DIR))
    } else {
        // An empty or relative XDG_CONFIG_HOME is ignored, as the XDG Base Directory spec says.
        env("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|c| c.is_absolute())
            .or_else(|| env("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|c| c.join(deckcraft_engine::nexus::SETTINGS_DIR_XDG))
    }
}
