//! Independent file editor. Project documents stay under session ownership.
use super::templates::storage::{Snapshot, project_directory};
use super::*;
use crate::desktop::surface;
use anyhow::{Context, Result, ensure};
use eda_format::{cfb, model_codec};
use eda_model::{Footprint, FootprintLibrary, footprint_view::Profile};
use std::path::{Path, PathBuf};

struct LocalFile {
    path: PathBuf,
    snapshot: Snapshot,
}
impl LocalFile {
    fn read(path: PathBuf) -> Result<Self> {
        ensure!(
            path.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("edapcblib")),
            "Select an .edapcblib"
        );
        let snapshot = Snapshot::read(&path, &mut (128 * 1024 * 1024))?;
        Ok(Self { path, snapshot })
    }
    fn save(previous: Option<&Self>, path: &Path, doc: &cfb::NativeDocument) -> Result<Self> {
        let parent = path.parent().context("Choose a local folder")?;
        eda_engine::export::reject_links(parent)?;
        let staged = tempfile::NamedTempFile::new_in(parent)?;
        cfb::write(staged.path(), doc)?;
        staged.as_file().sync_all()?;
        let snapshot = Snapshot::read(staged.path(), &mut (128 * 1024 * 1024))?;
        if let Some(old) = previous.filter(|old| old.path == path) {
            ensure!(
                !project_directory(parent),
                "Project folder. Save As outside the project to protect session documents."
            );
            old.snapshot
                .verify(path)
                .context("Library changed or unavailable. Reopen it or Save As another name.")?;
            staged.persist(path)?;
        } else {
            staged
                .persist_noclobber(path)
                .context("Choose an unused filename. Open an existing library to edit it.")?;
        }
        Ok(Self {
            path: path.into(),
            snapshot,
        })
    }
}
#[derive(Clone, PartialEq)]
struct Draft {
    lib: FootprintLibrary,
    index: usize,
}
pub(super) struct Editor {
    file: Option<LocalFile>,
    saved: Option<FootprintLibrary>,
    draft: Draft,
    undo: Vec<Draft>,
    redo: Vec<Draft>,
    canvas: component_editor::Editor,
    message: String,
    discard: bool,
}
fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 128 && !name.chars().any(char::is_control)
}
impl Editor {
    fn from_library(lib: FootprintLibrary, file: Option<LocalFile>) -> Self {
        Self {
            saved: file.as_ref().map(|_| lib.clone()),
            draft: Draft { lib, index: 0 },
            file,
            undo: vec![],
            redo: vec![],
            canvas: component_editor::Editor::new(),
            message: String::new(),
            discard: false,
        }
    }
    fn open(path: PathBuf) -> Result<Self> {
        let file = LocalFile::read(path)?;
        let lib = model_codec::decode_footprints(&cfb::read_bytes(&file.snapshot.bytes)?)?;
        ensure!(!lib.footprints.is_empty(), "No footprints in this library");
        Ok(Self::from_library(lib, Some(file)))
    }
    fn blank(lib: &FootprintLibrary) -> Footprint {
        let mut f = eda_engine::library::authoring::blank().footprint;
        f.pads.clear();
        f.name = (1..)
            .map(|i| format!("PCBCOMPONENT_{i}"))
            .find(|n| {
                !lib.footprints
                    .iter()
                    .any(|f| f.name.eq_ignore_ascii_case(n))
            })
            .unwrap();
        f
    }
    fn new(view: Profile) -> Self {
        let mut lib = FootprintLibrary {
            id: Id::new_v4(),
            profile: Some(view.clone()),
            ..Default::default()
        };
        let mut f = Self::blank(&lib);
        f.details.view = Some(view);
        lib.footprints.push(f);
        Self::from_library(lib, None)
    }
    fn record(&mut self, old: Draft) {
        if self.undo.len() >= 64 {
            self.undo.remove(0);
        }
        self.undo.push(old);
        self.redo.clear();
    }
    pub fn append(&mut self, f: Footprint) -> Result<()> {
        ensure!(
            valid_name(&f.name)
                && !self
                    .draft
                    .lib
                    .footprints
                    .iter()
                    .any(|old| old.name.trim().eq_ignore_ascii_case(f.name.trim())),
            "Choose a unique footprint name"
        );
        self.record(self.draft.clone());
        self.draft.index = self.draft.lib.footprints.len();
        self.draft.lib.footprints.push(f);
        Ok(())
    }
    fn save(&mut self, as_new: bool) -> Result<()> {
        let lib = &self.draft.lib;
        let mut names = std::collections::HashSet::new();
        for f in &lib.footprints {
            ensure!(
                valid_name(&f.name) && names.insert(f.name.trim().to_ascii_lowercase()),
                "Enter unique footprint names"
            );
            let mut pads = std::collections::HashSet::new();
            for p in &f.pads {
                ensure!(
                    valid_name(&p.number)
                        && pads.insert(&p.number)
                        && p.drill >= 0
                        && p.drill < p.width.min(p.height),
                    "Check pad number, size and drill on {}",
                    f.name
                );
            }
        }
        let path = if !as_new && let Some(file) = &self.file {
            file.path.clone()
        } else {
            let Some(mut path) = rfd::FileDialog::new()
                .add_filter("PCB Library", &["edapcblib"])
                .save_file()
            else {
                return Ok(());
            };
            if !path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("edapcblib"))
            {
                path.set_extension("edapcblib");
            }
            path
        };
        let mut doc = model_codec::encode_footprints(lib)?;
        if let Some(file) = &self.file {
            model_codec::preserve_unknown(&cfb::read_bytes(&file.snapshot.bytes)?, &mut doc)?
        }
        self.file = Some(LocalFile::save(self.file.as_ref(), &path, &doc)?);
        self.saved = Some(lib.clone());
        self.message = format!("Saved {}", path.display());
        Ok(())
    }
}
#[derive(Clone, Copy)]
pub(super) enum Request {
    Library,
    Blank,
    Wizard,
    Component,
}
pub(super) fn tools(ui: &mut egui::Ui, request: &mut Option<Request>) {
    for (name, kind) in [
        ("New Blank Footprint", Request::Blank),
        ("Footprint Wizard…", Request::Wizard),
    ] {
        if ui.button(name).clicked() {
            *request = Some(kind);
            ui.close()
        }
    }
}
impl DesktopApp {
    pub(super) fn library_file_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Open PCB Library…").clicked() {
            ui.close();
            if let Some(p) = rfd::FileDialog::new()
                .add_filter("PCB Library", &["edapcblib"])
                .pick_file()
            {
                match Editor::open(p) {
                    Ok(e) => self.library = Some(Box::new(e)),
                    Err(e) => self.library_error = Some((None, format!("{e:#}"))),
                }
            }
        }
    }
    pub(super) fn footprint_request(&mut self, kind: Request, fallback: bool) {
        let empty = FootprintLibrary::default();
        let lib = if let Some(e) = &self.library {
            &e.draft.lib
        } else {
            self.state.as_ref().map_or(&empty, |s| &s.footprints)
        };
        let view = (|| -> Result<_> {
            let preferred = if fallback {
                Some(Profile::default())
            } else {
                self.preferences.templates.footprint_default()?
            };
            if matches!(kind, Request::Library) {
                return Ok(preferred.unwrap_or_default());
            }
            lib.resolve_profile(
                preferred
                    .or_else(|| lib.profile.clone())
                    .unwrap_or_default(),
                None,
            )
            .map_err(anyhow::Error::msg)
        })();
        let view = match view {
            Ok(v) => v,
            Err(err) => {
                self.library_error = Some((Some(kind), format!("{err:#}")));
                return;
            }
        };
        match kind {
            Request::Library => self.library = Some(Box::new(Editor::new(view))),
            Request::Component => {
                let mut part = eda_engine::library::authoring::blank();
                part.footprint.details.view = Some(view);
                self.component_editor = Some(component_editor::Editor::from_part(part, None));
            }
            Request::Blank => {
                let mut f = Editor::blank(lib);
                f.details.view = Some(view);
                if let Some(e) = &mut self.library
                    && let Err(err) = e.append(f)
                {
                    e.message = err.to_string()
                }
            }
            Request::Wizard => {
                self.package_wizard = Some(layout_tools::Wizard(
                    eda_engine::library::packages::Family::Bga.preset(),
                    String::new(),
                    view,
                    String::new(),
                ))
            }
        }
    }
    pub(super) fn library_dialog(&mut self, ctx: &egui::Context) {
        if self.preferences_dialog.draft.is_some() || self.package_wizard.is_some() {
            return;
        }
        if let Some((kind, msg)) = self.library_error.take() {
            surface::dialog(ctx, "library error").show(ctx, |ui| {
                ui.set_width(460.);
                ui.label(&msg);
                if let Some(k) = kind {
                    if ui.button("Use standard layers").clicked() {
                        self.footprint_request(k, true);
                        return;
                    }
                    if ui.button("Preferences…").clicked() {
                        self.open_template_preferences();
                        return;
                    }
                }
                if !ui.button("Cancel").clicked() {
                    self.library_error = Some((kind, msg))
                }
            });
            return;
        }
        if self.new_library {
            surface::dialog(ctx, "New Library").show(ctx, |ui| {
                ui.heading("New Library");
                ui.label("File · Local library");
                let _ = ui.selectable_label(true, "PCB Library");
                if ui.button("Create").clicked() {
                    self.new_library = false;
                    self.footprint_request(Request::Library, false)
                }
                if ui.button("Cancel").clicked() {
                    self.new_library = false
                }
            });
            return;
        }
        let Some(mut e) = self.library.take() else {
            return;
        };
        let mut close = false;
        let mut request = None;
        surface::dialog(ctx, "PCB Library").show(ctx, |ui| {
            Self::editor_contents(self, ui, ctx, &mut e, &mut close, &mut request);
        });
        if !close {
            self.library = Some(e);
            if let Some(kind) = request {
                self.footprint_request(kind, false)
            }
        }
    }
    fn editor_contents(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        e: &mut Editor,
        close: &mut bool,
        request: &mut Option<Request>,
    ) {
        ui.set_width((ctx.content_rect().width() - 60.).clamp(460., 1180.));
        let dirty = e.saved.as_ref() != Some(&e.draft.lib);
        ui.heading(format!(
            "PCB Library · {}{} · {}",
            e.file
                .as_ref()
                .and_then(|f| f.path.file_name())
                .unwrap_or_default()
                .to_string_lossy(),
            if dirty { " *" } else { "" },
            e.draft.lib.footprints[e.draft.index].name
        ));
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Tools", |ui| tools(ui, request));
            for (as_new, title) in [(false, "Save"), (true, "Save As…")] {
                if (ui.button(title).clicked()
                    || !as_new
                        && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)))
                    && let Err(err) = e.save(as_new)
                {
                    e.message = format!("{err:#}")
                }
            }
            if ui
                .add_enabled(!e.undo.is_empty(), egui::Button::new("Undo"))
                .clicked()
            {
                e.redo
                    .push(std::mem::replace(&mut e.draft, e.undo.pop().unwrap()));
                e.canvas = component_editor::Editor::new()
            }
            if ui
                .add_enabled(!e.redo.is_empty(), egui::Button::new("Redo"))
                .clicked()
            {
                e.undo
                    .push(std::mem::replace(&mut e.draft, e.redo.pop().unwrap()));
                e.canvas = component_editor::Editor::new()
            }
            if ui.button("Preferences…").clicked() {
                self.open_template_preferences()
            }
            if ui.button("Close").clicked() {
                e.discard = dirty;
                *close = !dirty
            }
        });
        if e.discard {
            ui.horizontal(|ui| {
                ui.label("Discard unsaved library edits?");
                if ui.button("Discard").clicked() {
                    *close = true
                }
                if ui.button("Keep Editing").clicked() {
                    e.discard = false
                }
            });
        }
        ui.label(&e.message);
        let old = e.draft.clone();
        egui::ScrollArea::vertical()
            .max_height((ctx.content_rect().height() - 210.).max(180.))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(145.);
                        ui.strong("Footprints");
                        if ui.button("Add").clicked() {
                            *request = Some(Request::Blank)
                        }
                        for (i, f) in e.draft.lib.footprints.iter().enumerate() {
                            let r = ui.add(
                                egui::Button::selectable(i == e.draft.index, &f.name).truncate(),
                            );
                            if r.clicked() {
                                e.draft.index = i
                            }
                            r.context_menu(|ui| tools(ui, request));
                        }
                    });
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        let mut definitions = old.lib.clone();
                        let single = definitions.footprints.len() == 1;
                        if single {
                            definitions.profile = None;
                        }
                        let f = &mut e.draft.lib.footprints[e.draft.index];
                        e.canvas.standalone(ui, f, &definitions);
                        if let Some(kind) = e.canvas.request.take() {
                            *request = Some(kind);
                        }
                        if single && old.lib.footprints[0].details.view != f.details.view
                            || ui
                                .button("Use current settings as library default")
                                .clicked()
                        {
                            e.draft.lib.profile = Some(f.details.view.clone().unwrap_or_default());
                        }
                        ui.small(if single {
                            "Layer edits seed the library default."
                        } else {
                            "New footprints use Preferences first, then the saved library default."
                        });
                        if f.details.view == e.draft.lib.profile {
                            ui.label("Matches library default");
                        }
                    });
                });
            });
        if old.lib != e.draft.lib {
            e.message.clear();
            e.record(old)
        }
    }
    pub(super) fn library_busy(&self) -> bool {
        self.library.is_some() || self.new_library || self.library_error.is_some()
    }
    pub(super) fn request_library_discard(&mut self) {
        if let Some(e) = &mut self.library {
            e.discard = true
        } else {
            self.new_library = false;
            self.library_error = None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_model::footprint_view::{Layer, Mechanical, Style};
    fn layer(number: u16) -> Layer {
        Layer {
            number,
            name: format!("M{number}"),
            style: Style::new([0, 0, 255]),
        }
    }
    fn pair(role: &str, n: u16) -> Mechanical {
        Mechanical {
            role: role.into(),
            first: layer(n),
            bottom: Some(layer(n + 1)),
        }
    }
    #[test]
    fn footprint_unknown_nested_payload_and_orphan_slot_refused() -> Result<()> {
        let mut e = Editor::new(Profile::default());
        let mut g = eda_engine::library::packages::Family::Pga.preset();
        g.slot_um = 1050;
        e.append(eda_engine::library::packages::generate(&g)?.footprint)?;
        let doc = model_codec::encode_footprints(&e.draft.lib)?;
        assert!(model_codec::decode_footprint_template(&doc).is_ok());
        let mut future = doc.clone();
        let details = future
            .streams
            .get_mut("Footprints/Data")
            .unwrap()
            .iter_mut()
            .find(|r| r.tag == 30)
            .unwrap()
            .fields
            .iter_mut()
            .find(|f| f.id == 7)
            .unwrap();
        details.bytes.splice(
            1..1,
            br#""future_layers":{"unsupported":true},"#.iter().copied(),
        );
        assert!(model_codec::decode_footprint_template(&future).is_err());
        assert!(model_codec::decode_footprints(&future).is_err());
        let mut orphan = doc;
        let pad = e.draft.lib.footprints[1].pads.remove(0);
        orphan
            .streams
            .get_mut("Pads/Data")
            .unwrap()
            .retain(|r| r.id != pad.id);
        assert!(model_codec::encode_footprints(&e.draft.lib).is_err());
        assert!(model_codec::decode_footprint_template(&orphan).is_err());
        Ok(())
    }
    #[test]
    fn footprint_profiles_are_independent_and_merge_by_class_then_number() -> Result<()> {
        let mut blue = Profile::default();
        blue.mechanical.extend([
            pair("Assembly", 41),
            pair("Dimensions", 51),
            Mechanical {
                role: "Dimensions".into(),
                first: layer(61),
                bottom: None,
            },
            pair("Unassigned", 71),
        ]);
        let mut e = Editor::new(blue.clone());
        assert!(e.draft.lib.footprints[0].pads.is_empty());
        let mut red = Profile::default();
        red.mechanical.push(pair("Assembly", 81));
        red.mechanical[0].first.style = Style {
            color: [255, 0, 0],
            visible: false,
        };
        let resolve = |v| e.draft.lib.resolve_profile(v, None);
        let mapped = resolve(red.clone()).unwrap();
        assert_eq!(mapped.mechanical[0].numbers(), [Some(41), Some(42)]);
        assert_eq!(footprint_layers::outline(&mapped, "Assembly"), None);
        assert_eq!(
            footprint_layers::outline(&blue, "Assembly"),
            Some(egui::Color32::BLUE)
        );
        for extra in [
            pair("Assembly", 91),
            pair("Courtyard", 60),
            pair("Board", 11),
            pair("Courtyard", 71),
            pair("Unassigned", 42),
            pair("Courtyard", 0),
        ] {
            let mut invalid = red.clone();
            invalid.mechanical.push(extra);
            assert!(resolve(invalid).is_err())
        }
        red.mechanical[0].bottom = Some(layer(81));
        assert!(resolve(red).is_err());
        let mut generated = eda_engine::library::packages::generate(
            &eda_engine::library::packages::Family::Bga.preset(),
        )?
        .footprint;
        generated.details.view = Some(mapped);
        assert!(!generated.pads.is_empty());
        e.append(generated.clone())?;
        assert!(e.append(generated).is_err());
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("test.edapcblib");
        let doc = model_codec::encode_footprints(&e.draft.lib)?;
        let file = LocalFile::save(None, &path, &doc)?;
        assert!(LocalFile::save(None, &path, &doc).is_err());
        let reopened = Editor::open(path.clone())?;
        assert_eq!(e.draft.lib, reopened.draft.lib);
        assert_eq!(reopened.draft.lib.profile, Some(blue));
        let next = LocalFile::save(Some(&file), &path, &doc)?;
        assert!(LocalFile::save(Some(&file), &path, &doc).is_err());
        let replacement = vec![42; next.snapshot.bytes.len() + 1];
        std::fs::write(&path, &replacement)?;
        let err = LocalFile::save(Some(&next), &path, &doc).err().unwrap();
        assert!(err.to_string().contains("Library changed or unavailable"));
        assert_eq!(std::fs::read(path)?, replacement);
        Ok(())
    }
}
