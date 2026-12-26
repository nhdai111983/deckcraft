//! NexusOffice: password-protected presentations. `openPassword` asks for the password of a file
//! that needs one (`file.open {path, password}`); `encrypt` is File › Info › Protect
//! Presentation › Encrypt with Password (`file.encrypt`).

use super::{Dialog, SlideApp, Ui, Value, buttons, json};
use crate::i18n::tl;

/// One masked password box bound to `key`; returns whether Enter was pressed in it.
fn password_box(ui: &mut Ui, d: &mut Dialog, label: &str, key: &str, focus: bool) -> bool {
    let mut v = d.get(key, "");
    let mut enter = false;
    let name = tl(ui, label);
    crate::nexus_dialog::field_row(ui, &name, false, |ui, width, label| {
        let r = ui.add(crate::nexus_dialog::line(&mut v).password(true).desired_width(width)).labelled_by(label);
        if focus && !d.fields.contains_key("focused") {
            r.request_focus();
        }
        enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    });
    d.fields.insert(key.into(), v);
    enter
}

/// The password a file needs to open. A wrong password keeps the dialog open and says so.
pub(super) fn open_password_dialog(app: &mut SlideApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    let path = d.params.get("path").and_then(Value::as_str).unwrap_or_default().to_string();
    let name = std::path::Path::new(&path).file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().to_string());
    ui.label(format!("{} {name}", tl(ui, "Type the password to open")));
    let enter = password_box(ui, d, "Password:", "password", true);
    d.fields.insert("focused".into(), "1".into());
    if let Some(err) = d.fields.get("error").cloned() {
        ui.colored_label(ui.visuals().error_fg_color, tl(ui, &err));
    }
    let (ok, cancel) = buttons(ui, "OK");
    if cancel {
        return true;
    }
    if !(ok || enter) {
        return false;
    }
    let password = d.get("password", "");
    match app.session.execute("file.open", &json!({"path": path, "password": password})) {
        Ok(_) => {
            app.note_recent(&path);
            true
        }
        Err(e) => {
            let e = e.to_string();
            let shown = if e.ends_with("is incorrect.") { "The password is incorrect. Check that Caps Lock is off.".to_string() } else { e };
            d.fields.insert("error".into(), shown);
            d.fields.insert("password".into(), String::new());
            // Back in the box, ready for another try.
            d.fields.remove("focused");
            false
        }
    }
}

/// Encrypt with Password: typed twice; an empty password takes the protection off.
pub(super) fn encrypt_dialog(app: &mut SlideApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    ui.label(tl(ui, "Encrypt the contents of this file"));
    let first = password_box(ui, d, "Password:", "password", true);
    d.fields.insert("focused".into(), "1".into());
    let second = password_box(ui, d, "Reenter password:", "confirm", false);
    let said = tl(ui, "A lost or forgotten password can't be recovered. Saved as .pptx, the presentation opens only with it.");
    crate::nexus_dialog::sentence(ui, said);
    if let Some(err) = d.fields.get("error").cloned() {
        ui.colored_label(ui.visuals().error_fg_color, tl(ui, &err));
    }
    let (ok, cancel) = buttons(ui, "OK");
    if cancel {
        return true;
    }
    if !(ok || first || second) {
        return false;
    }
    let (password, confirm) = (d.get("password", ""), d.get("confirm", ""));
    if password != confirm {
        d.fields.insert("error".into(), "The passwords don't match.".into());
        return false;
    }
    match app.run("file.encrypt", json!({"password": password})) {
        Ok(r) => {
            let on = r.get("protected").and_then(Value::as_bool).unwrap_or(false);
            app.set_status(if on { "Password set: save the presentation as .pptx to apply it." } else { "Password removed: save to apply." });
            true
        }
        Err(e) => {
            d.fields.insert("error".into(), e);
            false
        }
    }
}
