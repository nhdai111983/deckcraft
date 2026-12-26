#[cfg(not(target_arch = "wasm32"))]
use super::updates_ui;
use super::{SlideApp, UI_COMMANDS, Value, ViewMode, backstage, dialogs, doc_window, json, media, qat, theme};

fn grid_options_touched(p: &Value) -> bool {
    ["spacing", "snap", "smartGuides", "gridlines", "guides"].iter().any(|k| p.get(*k).is_some())
}

fn grid_flag(p: &Value, key: &str) -> Result<Option<bool>, String> {
    match p.get(key) {
        None => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(format!("`{key}` must be true or false")),
    }
}

impl SlideApp {
    fn chart_sample_words(&self, params: Value) -> Value {
        let mut p = if params.is_object() { params } else { json!({}) };
        if let Some(o) = p.as_object_mut() {
            if !o.contains_key("title") {
                o.insert("title".into(), json!(self.ui.language.tr("Chart Title")));
            }
            if !o.contains_key("seriesName") {
                o.insert("seriesName".into(), json!(self.ui.language.tr("Series")));
            }
            if self.ui.language == crate::i18n::Language::Vi && !o.contains_key("language") {
                o.insert("language".into(), json!("vi-VN"));
            }
        }
        p
    }

    /// Run a command by id (UI commands here, everything else in the engine). Errors show in the
    /// status bar and are returned.
    pub fn run(&mut self, id: &str, params: Value) -> Result<Value, String> {
        // NexusOffice: the host's tabs take new presentations; this one stays as it is.
        if id == "file.new"
            && let Some(new) = &self.services.new_document
        {
            new(if params.is_object() { params } else { json!({}) });
            if self.session.active().is_some() {
                self.backstage = None;
            }
            return Ok(json!({"host": "file.new"}));
        }
        // NexusOffice: a new chart's sample title and series names in the interface language
        // ("Tiêu đề biểu đồ", "Chuỗi 1"), wherever it is inserted from.
        let params = if id == "insert.chart" { self.chart_sample_words(params) } else { params };
        let r = if UI_COMMANDS.iter().any(|c| c.0 == id) {
            self.run_ui(id, &params)
        } else if let Some(png) = self.system_clipboard_picture(id, &params) {
            // Paste from the ribbon, a menu or the palette with a picture on the system clipboard
            // (a screenshot, an image copied in a browser): the picture, as Ctrl+V pastes it.
            // `edit.paste` alone only knows what this window copied.
            let data = deckcraft_engine::cmd::base64_encode(&png);
            self.session.execute("insert.picture", &json!({"name": "Pasted image.png", "data": data})).map_err(|e| e.to_string())
        } else if id == "file.save" && self.services.host_save.is_some() && params.get("path").is_none() {
            // A page that keeps the files (`?host=parent`): Save by id (the command palette) goes
            // to the page like Ctrl+S. The engine would write to the presentation's path, which a
            // browser can't.
            self.save_to_host(None).map(|name| json!({"path": name}))
        } else {
            self.session.execute(id, &params).map_err(|e| e.to_string())
        };
        match &r {
            // Copy and Cut from the ribbon, menus, the slide's context menu or the control channel
            // put the text on the system clipboard, as Ctrl+C and Ctrl+X do (#431).
            Ok(v) if matches!(id, "edit.copy" | "edit.cut") => {
                if let Some(t) = v.get("text").and_then(Value::as_str) {
                    self.pending_copy = Some(t.to_string());
                }
            }
            Ok(_) => {}
            Err(e) => self.set_status(e.clone()),
        }
        // NexusOffice (#223): a command whose result shows away from the focused button says it,
        // in the status bar's live region.
        // A copy at a caret copies nothing, so it says nothing.
        let copied_nothing = matches!(id, "edit.copy" | "edit.cut")
            && r.as_ref().is_ok_and(|v| v.get("text").and_then(Value::as_str).is_none_or(str::is_empty))
            && self.session.clipboard.shapes.is_empty()
            && self.session.clipboard.slides.is_empty();
        if r.is_ok()
            && !copied_nothing
            && let Some(said) = done_message(id)
        {
            self.set_status(said);
        }
        self.drain_requests();
        r
    }

    /// The system clipboard's picture, for a plain `edit.paste` (no params of its own).
    fn system_clipboard_picture(&mut self, id: &str, params: &Value) -> Option<Vec<u8>> {
        if id != "edit.paste" || params.as_object().is_some_and(|o| !o.is_empty()) {
            return None;
        }
        self.services.clipboard_image.as_mut().and_then(|f| f())
    }

    fn flag(&mut self, params: &Value, cur: bool) -> bool {
        params.get("on").and_then(Value::as_bool).unwrap_or(!cur)
    }

    fn run_ui(&mut self, id: &str, p: &Value) -> Result<Value, String> {
        match id {
            "view.normal" => {
                self.ui.view = ViewMode::Normal;
                // NexusOffice: Normal in a master view goes back to the slides. The button looked
                // pressed there and did nothing.
                if self.session.active().is_some_and(|d| d.selection.target != crate::Target::Slides) {
                    self.session.execute("view.closeMaster", &json!({})).map_err(|e| e.to_string())?;
                }
            }
            "view.outline" => self.ui.view = ViewMode::Outline,
            "view.sorter" => self.ui.view = ViewMode::Sorter,
            "view.notesPage" => self.ui.view = ViewMode::NotesPage,
            "view.reading" => self.start_show(self.session.active().map(|d| d.selection.slide).unwrap_or(0), true),
            "view.notes" => self.ui.notes = self.flag(p, self.ui.notes),
            "view.ruler" => self.ui.ruler = self.flag(p, self.ui.ruler),
            "view.gridlines" => self.ui.gridlines = self.flag(p, self.ui.gridlines),
            "view.guides" => {
                self.ui.guides = self.flag(p, self.ui.guides);
                // A presentation without guides gets PowerPoint's two centre guides.
                if self.ui.guides && self.session.active().is_some_and(|d| d.doc.guides.is_empty()) {
                    let _ = self.session.execute("guide.add", &json!({"defaults": true}));
                }
            }
            "view.gridOptions" => {
                if grid_options_touched(p) {
                    let spacing = match p.get("spacing") {
                        None => None,
                        Some(raw) => {
                            let n = raw.as_f64().filter(|v| v.is_finite()).ok_or("`spacing` must be a finite number of points")?;
                            if !(1.0..=288.0).contains(&n) {
                                return Err("`spacing` must be from 1 to 288 points".into());
                            }
                            Some(n)
                        }
                    };
                    let snap = grid_flag(p, "snap")?;
                    let smart = grid_flag(p, "smartGuides")?;
                    let gridlines = grid_flag(p, "gridlines")?;
                    let guides = grid_flag(p, "guides")?;
                    if let Some(n) = spacing {
                        self.session.prefs.grid_spacing = n;
                    }
                    if let Some(b) = snap {
                        self.session.prefs.snap_to_grid = b;
                    }
                    if let Some(b) = smart {
                        self.session.prefs.smart_guides = b;
                        self.ui.smart_guides = b;
                    }
                    if let Some(b) = gridlines {
                        self.ui.gridlines = b;
                    }
                    if let Some(b) = guides {
                        self.ui.guides = b;
                        // As View › Guides: a presentation without guides gets the two centre guides.
                        if b && self.session.active().is_some_and(|d| d.doc.guides.is_empty()) {
                            let _ = self.session.execute("guide.add", &json!({"defaults": true}));
                        }
                    }
                } else {
                    self.dialog = Some(dialogs::Dialog::new("gridOptions"));
                }
                return Ok(json!({
                    "spacing": self.session.prefs.grid_spacing,
                    "snap": self.session.prefs.snap_to_grid,
                    "smartGuides": self.session.prefs.smart_guides,
                    "gridlines": self.ui.gridlines,
                    "guides": self.ui.guides,
                }));
            }
            "view.zoomIn" | "view.zoomOut" => {
                let cur = crate::zoom_percent(self.ui.zoom.unwrap_or(self.canvas_scale));
                let steps = [10.0, 25.0, 33.0, 50.0, 66.0, 75.0, 100.0, 125.0, 150.0, 200.0, 300.0, 400.0];
                let next = if id == "view.zoomIn" {
                    steps.iter().copied().find(|s| *s > cur + 1.0).unwrap_or(400.0)
                } else {
                    steps.iter().rev().copied().find(|s| *s < cur - 1.0).unwrap_or(10.0)
                };
                self.ui.zoom = Some(crate::zoom_scale(next));
            }
            "view.zoom" => {
                let pct = p.get("percent").and_then(Value::as_f64).ok_or("missing `percent`")?;
                self.ui.zoom = Some(crate::zoom_scale(pct as f32));
            }
            "view.zoomDialog" => self.dialog = Some(dialogs::Dialog::new("zoom")),
            "insert.screenshot" => return crate::nexus_screen_clip::start(self),
            "view.fit" => self.ui.zoom = None,
            "review.thesaurusPane" => {
                let word = match p.get("word").and_then(Value::as_str) {
                    Some(w) => w.to_string(),
                    None => self
                        .session
                        .execute("review.thesaurus", &json!({}))
                        .ok()
                        .and_then(|r| r["word"].as_str().map(String::from))
                        .unwrap_or_default(),
                };
                self.thesaurus_query = word;
                self.ui.pane = Some("thesaurus".into());
            }
            "view.pane" => {
                let pane = p.get("pane").and_then(Value::as_str).map(String::from);
                self.ui.pane =
                    if pane.is_some() && pane == self.ui.pane && p.get("toggle").and_then(Value::as_bool).unwrap_or(false) { None } else { pane };
                if let Some(tab) = p.get("tab").and_then(Value::as_str) {
                    self.ui.format_tab = tab.to_string();
                }
            }
            "view.tab" => {
                let tab = p.get("tab").and_then(Value::as_str).ok_or("missing `tab`")?;
                self.ui.tab = tab.to_string();
                self.ui.ribbon_collapsed = false;
            }
            "view.collapseRibbon" => self.ui.ribbon_collapsed = !self.ui.ribbon_collapsed,
            "view.dark" => {
                let on = self.flag(p, self.ui.brightness == theme::Brightness::Dark);
                self.ui.brightness = if on { theme::Brightness::Dark } else { theme::Brightness::Light };
                self.restyle = true;
            }
            "view.grayscale" => self.ui.grayscale = self.flag(p, self.ui.grayscale),
            "view.newWindow" => return doc_window::command(self, p),
            "show.start" => {
                if let Some(name) = p.get("custom").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    self.start_custom_show(name, false);
                } else if p.get("presenter").and_then(Value::as_bool) == Some(true) {
                    // NexusOffice: Presenter View asked for, on any display.
                    let from = self.show_from(p)?.unwrap_or_else(|| self.show_start_index());
                    self.start_presenter_view(from);
                } else {
                    let from = self.show_from(p)?.unwrap_or_else(|| self.show_start_index());
                    self.start_show(from, false);
                }
            }
            "show.presenter" => {
                self.ui.presenter_view = self.flag(p, self.ui.presenter_view);
                // The browser build has one viewport: presenter view is drawn inside the page.
                return Ok(json!({"on": self.ui.presenter_view, "window": !cfg!(target_arch = "wasm32")}));
            }
            "show.keepCursor" => {
                self.ui.show_keep_cursor = self.flag(p, self.ui.show_keep_cursor);
                if let Some(s) = self.show.as_mut() {
                    s.keep_cursor = self.ui.show_keep_cursor;
                }
            }
            "show.end" => {
                if let Some(mut s) = self.show.take() {
                    crate::show::nexus_ink::ask(self, &mut s);
                }
                self.media.stop_owned(media::Owner::Show);
            }
            "animation.preview" => {
                if p.get("on").and_then(Value::as_bool) == Some(false) {
                    self.anim_preview = None;
                    return Ok(json!({"playing": false}));
                }
                let from = match p.get("from") {
                    None | Some(Value::Null) => None,
                    Some(v) => Some(v.as_u64().map(|v| usize::try_from(v).unwrap_or(usize::MAX)).ok_or("`from` must be an effect index")?),
                };
                return self.start_anim_preview(from);
            }
            "app.home" => {
                let on = self.flag(p, self.backstage_open());
                if on {
                    self.open_backstage(backstage::Page::Home);
                } else {
                    self.close_backstage();
                }
            }
            "app.backstage" => {
                if !p.get("on").and_then(Value::as_bool).unwrap_or(true) {
                    self.close_backstage();
                    return Ok(json!({"page": self.backstage.as_ref().map(|b| b.page.id())}));
                }
                let page = match p.get("page").and_then(Value::as_str) {
                    Some(id) => backstage::Page::parse(id).ok_or_else(|| format!("unknown File page `{id}`"))?,
                    None => backstage::Page::Home,
                };
                if page.needs_doc() && self.session.active().is_none() {
                    return Err(format!("File › {} needs an open presentation", page.label()));
                }
                self.open_backstage(page);
                return Ok(json!({"page": page.id()}));
            }
            "app.closePresentation" => self.close_presentation(),
            "app.print" => {
                if self.session.active().is_none() {
                    return Err("nothing to print: no presentation is open".into());
                }
                return Ok(json!({"printed": self.print_pdf(p.clone())}));
            }
            "app.about" => self.dialog = Some(dialogs::Dialog::new("about")),
            "app.checkUpdates" => {
                #[cfg(not(target_arch = "wasm32"))]
                updates_ui::request_check(self);
                #[cfg(target_arch = "wasm32")]
                return Err("updates are handled by the browser: reload the page".into());
            }
            "app.palette" => self.palette = Some((String::new(), 0)),
            "app.preferences" => self.dialog = Some(dialogs::Dialog::new("preferences")),
            "app.openDialog" => self.pick_and_open(),
            "app.insertPictureDialog" => self.pick_and_insert("picture", "insert.picture"),
            "app.smartArtPictureDialog" => {
                if !self.can_pick_files() {
                    return Err("picking a Diagram picture needs the desktop app".into());
                }
                self.pick_and_run("picture", "smartArt.picture", p);
            }
            "app.changePictureDialog" => self.pick_and_insert("picture", "picture.change"),
            "app.insertAudioDialog" => self.pick_and_insert("audio", "insert.audio"),
            "app.reuseSlidesDialog" => self.pick_and_reuse(p.get("keepFormatting").and_then(Value::as_bool).unwrap_or(false)),
            "app.insertVideoDialog" => self.pick_and_insert("video", "insert.video"),
            "app.saveAsDialog" => self.save_as_dialog("deckcraft"),
            "app.exportDialog" => self.dialog = Some(dialogs::Dialog::new("export")),
            "app.pasteSpecial" => self.dialog = Some(dialogs::Dialog::new("pasteSpecial")),
            "app.browseThemeDialog" => {
                if self.session.active().is_none() {
                    return Err("open a presentation first".into());
                }
                if self.can_pick_files() {
                    self.pick_and_insert("theme", "design.browseTheme");
                } else {
                    // The browser's asynchronous picker would open the file as a new document.
                    self.set_status("Browse for Themes needs the desktop app for now".to_string());
                }
            }
            "app.qat" => return qat::command(self, p),
            "app.find" | "app.replace" if self.session.active().is_some() => {
                let mut d = dialogs::Dialog::new("find");
                d.fields.insert("replace".into(), if id == "app.replace" { "1" } else { "0" }.into());
                self.dialog = Some(d);
            }
            "app.find" | "app.replace" => self.palette = Some((String::new(), 0)),
            "app.compareDialog" => {
                if self.session.active().is_none() {
                    return Err("open the presentation to compare first".into());
                }
                if self.can_pick_files() {
                    self.pick_and_insert("open", "review.compare");
                } else {
                    // The browser's asynchronous picker would open the file as a new document.
                    self.set_status("Compare needs the desktop app for now".to_string());
                }
            }
            "app.dialog" => {
                let d = p.get("id").and_then(Value::as_str).ok_or("missing `id`")?;
                self.dialog = Some(dialogs::Dialog::new(d));
            }
            "app.links" => {
                use deckcraft_engine::links::{APP_PAGE, GITHUB, ISSUES};
                return Ok(json!({"appPage": APP_PAGE, "github": GITHUB, "issues": ISSUES}));
            }
            "ui.accent" => {
                // NexusOffice: `{"value": "#RRGGBB"}` sets the accent colour, `""` or `null` goes
                // back to the app's own Amber; no value reads it. Applied on the next frame.
                if let Some(v) = p.get("value") {
                    match v.as_str().map(str::trim).filter(|h| !h.is_empty()) {
                        None if v.is_null() || v.is_string() => self.ui.accent = None,
                        None => return Err("the accent colour is a string: \"#RRGGBB\", or \"\" for the app's own".into()),
                        Some(hex) => match theme::parse_hex(hex) {
                            Some(c) => self.ui.accent = Some(theme::to_hex(c)),
                            None => {
                                let shown: String = hex.chars().take(24).collect();
                                return Err(format!("unknown colour {shown:?}; use \"#RRGGBB\""));
                            }
                        },
                    }
                }
                return Ok(json!({"accent": self.ui.accent}));
            }
            _ => return Err(format!("unknown UI command `{id}`")),
        }
        Ok(Value::Null)
    }
}

/// What a command says once it has run, when nothing near the focused button shows it.
fn done_message(id: &str) -> Option<&'static str> {
    Some(match id {
        "edit.copy" => "Copied",
        "edit.cut" => "Cut to the clipboard",
        "slide.reset" => "Slide reset to its layout",
        "transition.applyAll" => "Transition applied to all slides",
        "insert.slideNumber" => "Slide numbers updated",
        "comment.delete" => "Comment deleted",
        _ => return None,
    })
}
