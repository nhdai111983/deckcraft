//! NexusOffice: the interface catalogs Nexus Slide hands the craft runtime.
//!
//! Upstream DeckCraft draws English literals; the craft runtime translates every [`Word`] a
//! control shows through the host's catalogs ([`craft::platform`]'s `Host::builder(..).i18n(..)`),
//! looking a word with no id up by its English text. So one Vietnamese catalog keyed by the English
//! labels translates the ribbon, the title bar, the menus and the dialogs without touching each
//! call site: `nexus/locales/vi/deckcraft.tsv` (this fork's wording, always embedded) over
//! craft-i18n's `locales/vi/common.tsv` (the framework's shared words, embedded when the build has
//! `CRAFT_I18N_DIR`). A label with no row shows in English.
//!
//! [`Word`]: craft::i18n::Word

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};

use craft::i18n::{I18n, Lang};

/// The fork's own Vietnamese catalog.
const APP_VI: &str = include_str!("../../../nexus/locales/vi/deckcraft.tsv");
/// craft-i18n's shared Vietnamese catalog, empty in a build without `CRAFT_I18N_DIR`.
const COMMON_VI: &str = include_str!(concat!(env!("OUT_DIR"), "/craft_i18n_common_vi.tsv"));

/// The locale code of the Vietnamese interface.
pub const VI: &str = "vi";

static CATALOGS: LazyLock<Arc<I18n>> = LazyLock::new(|| {
    let (i18n, problems) = I18n::from_owned([(VI.to_owned(), COMMON_VI.to_owned(), APP_VI.to_owned())], &[VI]);
    for problem in problems {
        log::warn!("interface catalog: {problem}");
    }
    Arc::new(i18n)
});

/// The catalogs for `Host::builder(..).i18n(..)`.
pub fn catalogs() -> Arc<I18n> {
    Arc::clone(&CATALOGS)
}

/// The interface language for a saved preference: `"en"` keeps upstream's English, anything else
/// (no preference included) is Vietnamese, the NexusOffice default.
pub fn lang_for(pref: Option<&str>) -> Lang {
    let code = match pref.map(str::trim) {
        Some(code) if code.eq_ignore_ascii_case("en") => "en",
        _ => VI,
    };
    CATALOGS.from_code(code).unwrap_or(Lang::EN)
}

/// The Vietnamese text of `english` (English when the catalog has no row), for text drawn outside
/// the runtime's words (status messages, toasts).
pub fn vi(english: &str) -> &str {
    CATALOGS.t(lang_for(None), english)
}

/// Whether this process draws the Vietnamese interface: the app sets it once, before its window is
/// built, beside the host's catalogs; tests and upstream's English leave it off.
static VIETNAMESE: AtomicBool = AtomicBool::new(false);

/// Turns the Vietnamese interface on for the command labels this process builds (the command
/// catalogue keeps its labels as text, outside the runtime's words).
pub fn use_vietnamese() {
    VIETNAMESE.store(true, Ordering::Relaxed);
}

/// Whether [`use_vietnamese`] was called.
pub fn vietnamese() -> bool {
    VIETNAMESE.load(Ordering::Relaxed)
}

/// `def`'s label in Vietnamese when the interface is, the English kept as an alias so search
/// still finds it.
pub(crate) fn localize_command(def: &mut craft::keymap::CommandDef) {
    if !vietnamese() {
        return;
    }
    let text = vi(&def.label).to_owned();
    if text != def.label {
        let english = std::mem::replace(&mut def.label, text);
        def.aliases.push(english);
    }
}

/// What new presentations are called before their number, and their language, in Vietnamese.
pub(crate) fn vietnamese_new_documents(session: &mut deckcraft_engine::Session) {
    const PREFIX: &str = "Trình chiếu ";
    const LANGUAGE: &str = "vi-VN";
    if session.untitled_prefix != PREFIX {
        session.untitled_prefix = PREFIX.to_owned();
    }
    if session.new_language.as_deref() != Some(LANGUAGE) {
        session.new_language = Some(LANGUAGE.to_owned());
    }
}

/// `text` in the interface language, for a label held in a variable (a table of labels, a value
/// shown as its name): Vietnamese when [`use_vietnamese`] was called and the catalog has it, else
/// the text as given.
pub fn tr(text: impl AsRef<str>) -> String {
    let text = text.as_ref();
    if vietnamese() { vi(text).to_owned() } else { text.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row of the fork's catalog parses: a bad row (a lost placeholder, a stray tab) would
    /// silently show English.
    #[test]
    fn the_vietnamese_catalog_has_no_bad_rows() {
        let problems: Vec<String> = catalogs().check_all().into_iter().filter(|p| p.starts_with("vi/app")).collect();
        assert!(problems.is_empty(), "{problems:#?}");
    }

    /// The interface is Vietnamese unless English is chosen, and a label the catalog has reads in
    /// Vietnamese while one it lacks stays English.
    #[test]
    fn labels_read_in_vietnamese_by_default() {
        let i18n = catalogs();
        assert_ne!(i18n.t(lang_for(None), "Insert"), "Insert");
        assert_eq!(i18n.t(lang_for(Some("en")), "Insert"), "Insert");
        assert_eq!(vi("No such label, only for this test"), "No such label, only for this test");
    }
}
