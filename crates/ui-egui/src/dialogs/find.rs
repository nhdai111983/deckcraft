use super::lang_of;
use super::num;
use super::{Dialog, SlideApp, Ui, Value, check, field, json};
use crate::i18n::Language;
use crate::i18n::tl;
use crate::i18n::units;

/// NexusOffice: a length typed in the Tabs dialog's field `key`, in inches (the dialog's own unit):
/// inches in English (upstream), centimetres (or the unit typed) in Vietnamese.
pub(super) fn typed_inches(d: &mut Dialog, key: &str) -> Option<f64> {
    match lang_of(d) {
        Language::En => Some(num(d, key, f64::NAN)).filter(|v| v.is_finite()),
        lang => units::parse_length(lang, &d.get(key, "")).map(|pt| pt / 72.0),
    }
}

/// Home › Find / Replace: step through matches (slide text, table cells, notes) or replace them.
pub(super) fn find_dialog(app: &mut SlideApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    let replace_mode = d.get("replace", "0") == "1";
    // "Find what:" has the keyboard when the dialog opens, so Ctrl+F and typing finds (#951).
    let mut what = d.get("text", "");
    // NexusOffice: the label in the interface's language, naming the field, in the same two columns
    // as "Replace with:".
    let name = tl(ui, "Find what:");
    crate::nexus_dialog::field_row(ui, &name, false, |ui, width, label| {
        let r = ui.add(crate::nexus_dialog::line(&mut what).desired_width(width)).labelled_by(label);
        // Enter finds the next match and leaves the keyboard here, so the search can be changed.
        if !d.fields.contains_key("focused") || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
            r.request_focus();
            d.fields.insert("focused".into(), "1".into());
        }
    });
    d.fields.insert("text".into(), what);
    if replace_mode {
        field(ui, d, "Replace with:", "with", "");
    }
    let case = check(ui, d, "Match case", "matchCase", false);
    let whole = check(ui, d, "Find whole words only", "wholeWords", false);
    // NexusOffice: off in Find, so "cong van" finds "Công văn"; on in Replace, where taking more
    // than what was typed would change the wrong words.
    let marks_key = if replace_mode { "replaceMarks" } else { "findMarks" };
    let marks = check(ui, d, "Match diacritics", marks_key, replace_mode);
    let text = d.get("text", "");
    let q = json!({"text": text, "matchCase": case, "wholeWords": whole, "matchDiacritics": marks});
    let status = d.get("status", "");
    if !status.is_empty() {
        ui.label(status);
    }
    let has = !text.is_empty();
    // NexusOffice: the shared footer, Find Next (Enter) first.
    let secondary: &[(&str, bool)] =
        if replace_mode { &[("Close", true), ("Replace All", has), ("Replace", has)] } else { &[("Close", true), ("Replace…", true)] };
    let f = crate::nexus_dialog::footer_of(ui, secondary, "Find Next", has);
    let close = f.secondary == Some(0);
    let mut find_next = f.primary;
    match f.secondary {
        Some(1) if !replace_mode => {
            d.fields.insert("replace".into(), "1".into());
        }
        Some(1) => {
            let mut p = q.clone();
            p["with"] = json!(d.get("with", ""));
            let msg = match app.session.execute("text.replace", &p) {
                Ok(v) => {
                    lang_of(d).fill("Replaced {n} occurrence(s).", &[("n", &v.get("replaced").and_then(Value::as_u64).unwrap_or(0).to_string())])
                }
                Err(_) => lang_of(d).fill("Nexus Slide can't find “{text}”.", &[("text", &text)]),
            };
            d.fields.insert("status".into(), msg);
            d.fields.remove("cur");
        }
        Some(2) => {
            let cur: Option<Value> = serde_json::from_str(&d.get("cur", "")).ok();
            if let Some(at) = cur {
                let mut p = q.clone();
                p["with"] = json!(d.get("with", ""));
                p["at"] = at;
                if app.session.execute("text.replace", &p).is_ok() {
                    let n = d.get("next", "1").parse::<usize>().unwrap_or(1);
                    d.fields.insert("next".into(), n.saturating_sub(1).to_string());
                }
            }
            find_next = true;
        }
        _ => {}
    }
    if find_next {
        let list = app.session.execute("text.find", &q).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
        if list.is_empty() {
            let msg = lang_of(d).fill("Nexus Slide can't find “{text}”.", &[("text", &text)]);
            d.fields.insert("status".into(), msg);
            d.fields.remove("cur");
        } else {
            let n = d.get("next", "0").parse::<usize>().unwrap_or(0) % list.len();
            let m = &list[n];
            let _ = app.run("slide.go", json!({"index": m.get("slide").cloned().unwrap_or_default()}));
            if let Some(id) = m.get("shape").filter(|v| !v.is_null()) {
                let _ = app.run("edit.select", json!({"ids": [id]}));
            }
            d.fields.insert("cur".into(), m.to_string());
            d.fields.insert("next".into(), (n + 1).to_string());
            let lang = lang_of(d);
            let template = if m.get("shape").is_some_and(Value::is_null) {
                "Match {n} of {total} on slide {slide} (notes)."
            } else {
                "Match {n} of {total} on slide {slide}."
            };
            let msg = lang.fill(
                template,
                &[
                    ("n", &n.saturating_add(1).to_string()),
                    ("total", &list.len().to_string()),
                    ("slide", &m.get("slide").and_then(Value::as_u64).unwrap_or(0).saturating_add(1).to_string()),
                ],
            );
            d.fields.insert("status".into(), msg);
        }
    }
    close
}
