//! NexusOffice: choices a dialog opens with again next time, in this window and after a restart
//! (`UiState::kept_choices`). Only how the user works is kept (the format to export, whether case
//! counts), never what belongs to one presentation (a slide range, the text searched for).

use std::collections::BTreeMap;

use crate::dialogs::Dialog;

const KEPT: &[(&str, &[&str])] = &[
    ("find", &["matchCase", "wholeWords", "findMarks", "replaceMarks"]),
    (
        "export",
        &[
            "fmt",
            "pdfLayout",
            "pdfHidden",
            "pngTransparent",
            "gifLoop",
            "gifHidden",
            "gifSize",
            "gifWidth",
            "gifSeconds",
            "videoSound",
            "videoTimings",
        ],
    ),
];

/// Longer values aren't a choice one of these dialogs made.
const MAX_LEN: usize = 32;

pub type Choices = BTreeMap<String, String>;

fn keys(id: &str) -> &'static [&'static str] {
    KEPT.iter().find(|(d, _)| *d == id).map_or(&[], |(_, k)| *k)
}

/// Fills in what the dialog doesn't say yet (it may have been opened for one format).
pub(crate) fn fill(d: &mut Dialog, kept: &Choices) {
    for k in keys(&d.id) {
        if let Some(v) = kept.get(&format!("{}.{k}", d.id)).filter(|v| v.len() <= MAX_LEN)
            && !d.fields.contains_key(*k)
        {
            d.fields.insert((*k).into(), v.clone());
        }
    }
}

/// Keeps the dialog's choices as it closes.
pub(crate) fn keep(d: &Dialog, kept: &mut Choices) {
    for k in keys(&d.id) {
        if let Some(v) = d.fields.get(*k).filter(|v| v.len() <= MAX_LEN) {
            kept.insert(format!("{}.{k}", d.id), v.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialog_opens_with_last_times_choices_but_not_its_document() {
        let mut kept = Choices::new();
        let mut d = Dialog::new("export");
        for (k, v) in [("fmt", "mp4"), ("gifTo", "12"), ("videoSound", "0")] {
            d.fields.insert(k.into(), v.into());
        }
        keep(&d, &mut kept);
        let mut next = Dialog::new("export");
        fill(&mut next, &kept);
        assert_eq!(next.fields.get("fmt").map(String::as_str), Some("mp4"));
        assert_eq!(next.fields.get("videoSound").map(String::as_str), Some("0"));
        assert!(!next.fields.contains_key("gifTo"));
        // Opened for a format of its own, that one stays.
        let mut pdf = Dialog::new("export");
        pdf.fields.insert("fmt".into(), "pdf".into());
        fill(&mut pdf, &kept);
        assert_eq!(pdf.fields.get("fmt").map(String::as_str), Some("pdf"));
        let mut other = Dialog::new("table");
        fill(&mut other, &kept);
        assert!(other.fields.is_empty());
    }
}
