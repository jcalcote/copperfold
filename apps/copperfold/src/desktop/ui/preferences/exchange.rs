//! Preferences file picker and review. Keep the reviewed file identity and
//! contents until confirmation, including when overwriting an existing file.
use super::*;
use anyhow::{Context, Result, ensure};
use navigation::{GROUPS, PAGES};
use std::path::{Component, Path};
use templates::storage::Snapshot;

const LIMIT: u64 = 128 * 1024;

fn check(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute() && !path.components().any(|c| c == Component::ParentDir),
        "Use an absolute file path without '..'"
    );
    ensure!(
        path.extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("cfprefs")),
        "Use the .cfprefs extension"
    );
    eda_engine::export::reject_links(path.parent().context("Choose a file")?)?;
    Ok(())
}

fn read(path: &Path) -> Result<Snapshot> {
    check(path)?;
    let mut limit = LIMIT;
    Snapshot::read(path, &mut limit).context("Choose a regular, unlinked file up to 128 KiB")
}

fn publish(path: &Path, bytes: &[u8], replace: Option<&Snapshot>) -> Result<()> {
    check(path)?;
    ensure!(bytes.len() as u64 <= LIMIT, "Preferences exceed 128 KiB");
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().context("Choose a file")?)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if let Some(expected) = replace {
        // Windows byte-range locks also
        // prevent the second read used to confirm the reviewed contents.
        ensure!(
            path.symlink_metadata()?.is_file(),
            "Expected a regular file"
        );
        #[cfg(unix)]
        let lock = std::fs::File::open(path)?;
        #[cfg(unix)]
        lock.try_lock()
            .map_err(|_| anyhow::anyhow!("File busy. Retry Save."))?;
        ensure!(
            &read(path)? == expected,
            "File changed. Review it before retrying Save."
        );
        // The reviewed snapshot still holds the destination open on Windows.
        crate::desktop::ui::free::replace_saved(temp, path)?;
    } else {
        temp.persist_noclobber(path)?;
    }
    Ok(())
}

struct Review {
    legacy: bool,
    source: Preferences,
    startup: bool,
    selected: Vec<PreferencePage>,
    file: Snapshot,
}

impl Review {
    fn options(&mut self, ui: &mut egui::Ui, startup: bool) {
        let limited = startup || self.startup;
        ui.strong(if self.startup {
            "Startup file"
        } else {
            "Project file"
        });
        if limited {
            ui.label("Shared settings only. General includes Reopen Last Project Group and Advanced. View includes only Restore open documents. Panel and tab settings stay local.");
        }
        ui.colored_label(Color32::LIGHT_YELLOW,"OK replaces any pending portable edits on checked pages. Review the draft before Apply.");
        ui.horizontal(|ui| {
            if ui.button("Apply all").clicked() {
                self.selected = all(limited, self.legacy);
            }
            if ui.button("Apply none").clicked() {
                self.selected.clear();
            }
            ui.label(format!("{} selected", self.selected.len()));
        });
        let h = (ui.ctx().content_rect().height() - 300.).clamp(90., 400.);
        // The first review frame must already have its final viewport. Otherwise
        // egui grows it from the previous area size on later pointer events.
        egui::ScrollArea::vertical()
            .min_scrolled_height(h)
            .max_height(h)
            .auto_shrink([false, false])
            .id_salt("apply pages")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("Options page");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(6.);
                        ui.strong("Apply");
                    });
                });
                for (i, name) in GROUPS.iter().enumerate() {
                    egui::CollapsingHeader::new(*name)
                        .default_open(true)
                        .show(ui, |ui| {
                            for &p in PAGES.iter().filter(|p| p.info().0 == i) {
                                let enabled = offered(p, limited, self.legacy);
                                let mut selected = self.selected.contains(&p);
                                ui.horizontal(|ui| {
                                    ui.add_enabled(enabled, egui::Label::new(p.info().1));
                                    if !enabled {
                                        ui.weak(if !p.matches(startup, "") {
                                            "Open a project"
                                        } else if !p.matches(self.startup, "")
                                            || !offered(p, false, self.legacy)
                                                && portable::available(p, false)
                                        {
                                            "Outside file scope"
                                        } else {
                                            "Local only"
                                        });
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.add_space(14.);
                                            if ui
                                                .add_enabled(
                                                    enabled,
                                                    egui::Checkbox::without_text(&mut selected),
                                                )
                                                .on_hover_text(p.heading())
                                                .changed()
                                            {
                                                if selected {
                                                    self.selected.push(p);
                                                } else {
                                                    self.selected.retain(|&page| page != p);
                                                }
                                            }
                                        },
                                    );
                                });
                            }
                        });
                }
            });
    }
}

fn offered(p: PreferencePage, limited: bool, legacy: bool) -> bool {
    portable::available(p, limited)
        && !(legacy
            && matches!(
                p,
                PreferencePage::SchShortcuts | PreferencePage::PcbShortcuts
            ))
}
fn all(limited: bool, legacy: bool) -> Vec<PreferencePage> {
    PAGES
        .iter()
        .copied()
        .filter(|&p| offered(p, limited, legacy))
        .collect()
}

pub(super) struct Exchange {
    save: bool,
    path: String,
    overwrite: Option<Snapshot>,
    review: Option<Review>,
    error: String,
}
impl Exchange {
    pub(super) fn new(save: bool) -> Self {
        Self {
            save,
            path: String::new(),
            overwrite: None,
            review: None,
            error: String::new(),
        }
    }
    fn submit(
        &mut self,
        startup: bool,
        draft: &mut Preferences,
        saved: &Preferences,
        notice: &mut String,
    ) -> Result<bool> {
        let path = Path::new(&self.path);
        check(path)?;
        if self.save {
            if let Some((p, msg)) = draft.problem(saved) {
                anyhow::bail!("{} · {msg}", p.heading());
            }
            if draft.recovery != saved.recovery {
                draft.recovery.validate()?;
            }
            draft.templates.validate_change(&saved.templates)?;
            let bytes = portable::encode(draft, startup)?;
            if self.overwrite.is_none() && path.try_exists()? {
                self.overwrite = Some(read(path)?);
                return Ok(false);
            }
            publish(path, &bytes, self.overwrite.as_ref())?;
            *notice = "Saved portable draft. Applied settings unchanged.".into();
        } else {
            let file = read(path)?;
            if let Some(review) = &self.review {
                ensure!(file == review.file, "File changed. Load it again.");
                ensure!(!review.selected.is_empty(), "Select a page");
                portable::stage(
                    draft,
                    &review.source,
                    startup || review.startup,
                    &review.selected,
                );
                let count = review.selected.len();
                let noun = if count == 1 { "page" } else { "pages" };
                *notice = format!("Loaded {count} {noun} into draft. Review before Apply.");
            } else {
                let (mut source, limited, version) =
                    portable::decode_for_draft(&file.bytes, draft)?;
                let legacy = version == 1;
                // Older files cannot overwrite controls added to existing pages later.
                if version < 6 {
                    source.cross = draft.cross;
                }
                if version < 5 {
                    source.popup_enabled = draft.popup_enabled;
                    source.confirm_pcb_memory = draft.confirm_pcb_memory;
                    source.confirm_sch_memory = draft.confirm_sch_memory;
                }
                if version < 4 {
                    source.highlight.clone_from(&draft.highlight);
                    source.hints.clone_from(&draft.hints);
                }
                if version < 3 {
                    source.sheet_mouse.clone_from(&draft.sheet_mouse);
                    source.pcb_mouse.clone_from(&draft.pcb_mouse);
                }
                self.review = Some(Review {
                    file,
                    source,
                    startup: limited,
                    legacy,
                    selected: all(startup || limited, legacy),
                });
                return Ok(false);
            }
        }
        Ok(true)
    }
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        startup: bool,
        draft: &mut Preferences,
        saved: &Preferences,
        notice: &mut String,
    ) -> bool {
        let mut cancel = false;
        let mut confirm = false;
        // Center each step independently. A short path prompt must not inherit
        // the review list's height or keyboard focus when a file is reopened.
        let id = if self.review.is_some() {
            "preferences review"
        } else if self.overwrite.is_some() {
            "preferences replace"
        } else if !self.error.is_empty() {
            "preferences file error"
        } else {
            "preferences file"
        };
        let modal = surface::dialog(ctx, id).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 48.).min(560.));
            ui.strong(if self.save {
                "Save to file"
            } else {
                "Load from file"
            });
            ui.label(if startup {
                "Startup · General, View, Backup and Local History"
            } else {
                "Project · System, Data Management, Schematic, PCB Editor and Simulation"
            });
            ui.small(concat!(
                "Portable controls only. Excludes paths, credentials, providers, layouts, ",
                "identity, title text, templates, placement defaults and project data."
            ));
            ui.separator();
            let mut button = if self.save { "Save" } else { "Load" };
            if let Some(review) = &mut self.review {
                review.options(ui, startup);
                button = "OK";
            } else if self.overwrite.is_some() {
                ui.strong("Replace existing file?");
                ui.add(egui::Label::new(&self.path).truncate())
                    .on_hover_text(&self.path);
                button = "Replace";
            } else {
                ui.label("Copperfold Preferences (.cfprefs)");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.path)
                            .desired_width(ui.available_width() - 92.)
                            .hint_text("Absolute file path"),
                    );
                    if ui.button("Browse…").clicked() {
                        let picker = rfd::FileDialog::new()
                            .add_filter("Copperfold Preferences", &["cfprefs"]);
                        let selected = if self.save {
                            picker.set_file_name("Preferences.cfprefs").save_file()
                        } else {
                            picker.pick_file()
                        };
                        if let Some(path) = selected {
                            if let Some(name) = path.to_str() {
                                self.path = name.into();
                                self.error.clear();
                            } else {
                                self.error = "Choose a path with a UTF-8 name.".into();
                            }
                        }
                    }
                });
            }
            if !self.error.is_empty() {
                egui::ScrollArea::vertical().max_height(70.).show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&self.error).color(Color32::LIGHT_RED),
                        )
                        .wrap(),
                    );
                });
            }
            ui.separator();
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), ui.spacing().interact_size.y),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    cancel = ui.button("Cancel").clicked();
                    confirm = ui
                        .add_enabled(
                            !self.path.is_empty()
                                && self.review.as_ref().is_none_or(|r| !r.selected.is_empty()),
                            egui::Button::new(button),
                        )
                        .clicked();
                },
            );
        });
        // Re-center after a window resize or a different amount of wrapped text,
        // even on an idle desktop with no further pointer events.
        if (modal.response.rect.center() - ctx.content_rect().center()).length() > 1.
            && ctx.content_rect().contains_rect(modal.response.rect)
        {
            ctx.request_repaint();
        }
        if cancel || modal.should_close() {
            return true;
        }
        if confirm {
            ctx.request_repaint();
            self.error.clear();
            match self.submit(startup, draft, saved, notice) {
                Ok(close) => return close,
                Err(e) => {
                    self.review = None;
                    self.overwrite = None;
                    self.error = format!("{e:#}");
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PreferencePage::*;
    use std::fs;

    #[test]
    fn shortcuts_transfer_per_editor_and_legacy_files_skip_both() -> Result<()> {
        use shortcuts::{Action, Editor};
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("keys.cfprefs");
        let mut source = Preferences::default();
        source.schematic_shortcuts.assign(
            Editor::Sch,
            Action::Wire,
            [Some("Shift+F".into()), None],
        );
        source
            .pcb_shortcuts
            .assign(Editor::Pcb, Action::Route, [None, None]);
        let saved = Preferences::default();
        let mut draft = saved.clone();
        let mut notice = String::new();
        let bytes = portable::encode(&source, false)?;
        fs::write(&path, &bytes)?;
        for page in [SchShortcuts, PcbShortcuts] {
            let mut load = Exchange::new(false);
            load.path = path.to_str().unwrap().into();
            assert!(!load.submit(false, &mut draft, &saved, &mut notice)?);
            let review = load.review.as_mut().unwrap();
            assert!(review.selected.contains(&page));
            review.selected = vec![page];
            assert!(load.submit(false, &mut draft, &saved, &mut notice)?);
            assert_eq!(draft.schematic_shortcuts, source.schematic_shortcuts);
            assert_eq!(
                draft.pcb_shortcuts == source.pcb_shortcuts,
                page == PcbShortcuts
            );
        }
        let mut file: serde_json::Value = serde_json::from_slice(&bytes)?;
        let fields = file["settings"].as_object_mut().unwrap();
        fields.remove("schematic_shortcuts");
        fields.remove("pcb_shortcuts");
        fields.remove("sheet_mouse");
        fields.remove("pcb_mouse");
        fields.remove("hints");
        for key in ["popup_enabled", "confirm_sch_memory", "confirm_pcb_memory"] {
            fields.remove(key);
        }
        fields.remove("highlight");
        fields.remove("cross");
        fields.remove("references");
        fields.remove("clipboard_template");
        fields.remove("clipboard_hotspot");
        file["settings"]["files"]
            .as_object_mut()
            .unwrap()
            .remove("numbers");
        assert!(portable::decode(&serde_json::to_vec(&file)?).is_err());
        file["version"] = 1.into();
        for key in ["hints", "highlight", "cross", "references"] {
            let mut invalid = file.clone();
            let current: serde_json::Value = serde_json::from_slice(&bytes)?;
            invalid["settings"][key] = current["settings"][key].clone();
            assert!(portable::decode(&serde_json::to_vec(&invalid)?).is_err());
        }
        // Version 1 includes preview and cross-selection settings but cannot
        // override newer navigation or cross-reference options in the current draft.
        draft.previews[0] = !source.previews[0];
        draft.cross_select = !source.cross_select;
        draft.hints.delay = 27;
        draft.highlight.graph = true;
        draft.references.sheet = eda_engine::cross_references::SheetStyle::Number;
        source.references = draft.references;
        let mut options = serde_json::to_value(draft.files)?;
        options["numbers"] = false.into();
        draft.files = serde_json::from_value(options)?;
        source.files = draft.files;
        draft.clipboard_template = true;
        draft.clipboard_hotspot = true;
        source.clipboard_template = true;
        source.clipboard_hotspot = true;
        source.hints.clone_from(&draft.hints);
        source.highlight.clone_from(&draft.highlight);
        fs::write(&path, serde_json::to_vec(&file)?)?;
        let mut load = Exchange::new(false);
        load.path = path.to_str().unwrap().into();
        assert!(!load.submit(false, &mut draft, &saved, &mut notice)?);
        let review = load.review.as_ref().unwrap();
        assert!(review.selected.contains(&Wiring));
        assert!(!review.selected.contains(&SchShortcuts));
        assert!(!review.selected.contains(&PcbShortcuts));
        assert!(load.submit(false, &mut draft, &saved, &mut notice)?);
        assert_eq!(draft, source);
        Ok(())
    }
    #[test]
    fn selective_load_pending_and_cross_host() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.cfprefs");
        let saved = Preferences::default();
        let mut source = Preferences {
            restore_documents: true,
            ..Default::default()
        };
        source.panels.delay = 977;
        source.panels.far = 17;
        let mut notice = String::new();
        let mut save = Exchange::new(true);
        save.path = path.to_str().unwrap().into();
        assert!(save.submit(false, &mut source, &saved, &mut notice)?);
        for startup in [false, true] {
            let mut dialog = PreferencesDialog {
                draft: Some(saved.clone()),
                ..Default::default()
            };
            dialog.provider.key = "SECRET".into();
            let draft = dialog.draft.as_mut().unwrap();
            draft.panels.delay = 311;
            draft.panels.far = 42;
            draft.document_path = dir.path().to_str().unwrap().into();
            let mut load = Exchange::new(false);
            load.path = save.path.clone();
            let before = draft.clone();
            assert!(!load.submit(startup, draft, &saved, &mut notice)?);
            assert_eq!(&before, draft);
            let review = load.review.as_mut().unwrap();
            assert_eq!(review.selected.contains(&Transparency), !startup);
            review.selected.clear();
            assert!(load.submit(startup, draft, &saved, &mut notice).is_err());
            assert_eq!(&before, draft);
            load.review.as_mut().unwrap().selected.push(View);
            assert!(load.submit(startup, draft, &saved, &mut notice)?);
            assert_eq!(notice, "Loaded 1 page into draft. Review before Apply.");
            let mut expected = before;
            expected.restore_documents = true;
            if !startup {
                expected.panels.delay = 977;
            }
            assert_eq!(draft, &expected);
            assert_eq!(dialog.provider.key, "SECRET");
            assert!(!fs::read_to_string(&path)?.contains("SECRET"));
        }
        Ok(())
    }
    #[test]
    fn review_and_recheck_identity_before_replace_or_load() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.cfprefs");
        let saved = Preferences::default();
        let mut draft = Preferences {
            last_tab: true,
            ..Default::default()
        };
        let bytes = portable::encode(&saved, false)?;
        publish(&path, &bytes, None)?;
        assert!(publish(&path, b"bad", None).is_err());
        let mut notice = String::new();
        for save in [true, false] {
            let mut x = Exchange::new(save);
            x.path = path.to_str().unwrap().into();
            assert!(!x.submit(false, &mut draft, &saved, &mut notice)?);
            assert_eq!(fs::read(&path)?, bytes);
            let old = read(&path)?;
            publish(&path, &bytes, Some(&old))?;
            assert!(x.submit(false, &mut draft, &saved, &mut notice).is_err());
            assert!(draft.last_tab);
            assert_eq!(fs::read(&path)?, bytes);
        }
        let old = read(&path)?;
        fs::write(&path, b"changed")?;
        assert!(publish(&path, &bytes, Some(&old)).is_err());
        assert_eq!(fs::read(&path)?, b"changed");
        let mut x = Exchange::new(true);
        x.path = path.to_str().unwrap().into();
        assert!(!x.submit(false, &mut draft, &saved, &mut notice)?);
        assert!(x.submit(false, &mut draft, &saved, &mut notice)?);
        assert!(portable::decode(&fs::read(&path)?)?.0.last_tab);
        Ok(())
    }
    #[test]
    fn first_review_frame_and_reopened_file_prompt_are_stable() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("review.cfprefs");
        let saved = Preferences::default();
        fs::write(&path, portable::encode(&saved, false)?)?;
        let ctx = egui::Context::default();
        surface::install(&ctx);
        let mut draft = saved.clone();
        let mut notice = String::new();
        for startup in [true, false] {
            for size in [Vec2::new(1280., 800.), Vec2::new(900., 600.)] {
                let mut file = Exchange::new(false);
                file.path = path.to_str().unwrap().into();
                let frame = |file: &mut Exchange, id: &str, pointer: bool| {
                    let mut out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                            events: if pointer {
                                vec![egui::Event::PointerMoved((size / 2.).to_pos2())]
                            } else {
                                vec![]
                            },
                            ..Default::default()
                        },
                        |ui| {
                            file.show(
                                ui.ctx(),
                                startup,
                                &mut saved.clone(),
                                &saved,
                                &mut String::new(),
                            );
                        },
                    );
                    out.textures_delta.clear();
                    ctx.memory(|m| m.area_rect(egui::Id::unique(id))).unwrap()
                };
                for _ in 0..3 {
                    let prompt = frame(&mut file, "preferences file", false);
                    assert!(prompt.height() < 220., "{prompt:?}");
                }
                assert!(!file.submit(startup, &mut draft, &saved, &mut notice)?);
                let initial = frame(&mut file, "preferences review", false);
                let idle = frame(&mut file, "preferences review", false);
                let moved = frame(&mut file, "preferences review", true);
                assert_eq!(initial.size(), idle.size());
                assert_eq!(idle, moved);
                assert!(moved.height() <= size.y, "{moved:?}");
                file.review = None;
                file.error = "File changed. Load it again.".into();
                for _ in 0..3 {
                    let error = frame(&mut file, "preferences file error", false);
                    assert!(error.height() < 250., "{error:?}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn reject_unsafe_paths_and_large_inputs() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.cfprefs");
        let big = vec![0; LIMIT as usize + 1];
        fs::write(&path, &big)?;
        let error = format!("{:#}", read(&path).unwrap_err());
        assert!(
            error.contains("128 KiB") && !error.contains("Template"),
            "{error}"
        );
        assert!(publish(&dir.path().join("a.json"), b"bad", None).is_err());
        assert!(check(Path::new("a.cfprefs")).is_err());
        assert!(check(&dir.path().join("../a.cfprefs")).is_err());
        #[cfg(unix)]
        {
            let link = dir.path().join("link.cfprefs");
            std::os::unix::fs::symlink(&path, &link)?;
            assert!(read(&link).is_err());
            assert!(publish(&link, b"bad", None).is_err());
        }
        assert_eq!(fs::read(&path)?, big);
        Ok(())
    }
}
