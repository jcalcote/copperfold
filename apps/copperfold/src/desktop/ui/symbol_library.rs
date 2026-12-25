//! Single set of authoring options shared by all symbols of a local library.
use super::{
    footprint_library::{LocalFile, valid_name},
    templates::storage::Snapshot,
    *,
};
use crate::desktop::surface;
use anyhow::{Result, ensure};
use eda_format::{cfb, model_codec};
use eda_model::{Symbol, SymbolLibrary, symbol_view::Options};
use std::path::PathBuf;

pub(super) fn units(metric: bool) -> &'static str {
    if metric { "mm" } else { "mil" }
}
pub(super) fn display(n: i64, metric: bool) -> f64 {
    if metric {
        let x = eda_engine::library::authoring::length(n);
        // Prefer the familiar decimal label when it maps to the exact same native value.
        let rounded = (x * 100_000.).round() / 100_000.;
        if native(rounded, true) == n {
            rounded
        } else {
            x
        }
    } else {
        n as f64 / 10000.
    }
}
pub(super) fn native(n: f64, metric: bool) -> i64 {
    if metric {
        eda_engine::library::authoring::mm(n)
    } else {
        (n * 10000.).round() as i64
    }
}
pub(super) fn spacing(o: Options, n: i64, on: bool) -> String {
    format!(
        "{} {}{}",
        display(n, o.metric),
        units(o.metric),
        if on { "" } else { " (off)" }
    )
}
pub(super) struct General {
    draft: Options,
    snap: String,
    visible: String,
}
impl General {
    pub fn new(o: Options) -> Self {
        Self {
            draft: o,
            snap: display(o.snap_step, o.metric).to_string(),
            visible: display(o.visible_step, o.metric).to_string(),
        }
    }
    fn values(&self) -> Option<Options> {
        let mut v = self.draft;
        let parse = |s: &str| {
            let n = s.trim().parse::<f64>().ok()?;
            let x = native(n, v.metric);
            (n.is_finite() && n >= display(1, v.metric)).then_some(x)
        };
        v.snap_step = parse(&self.snap)?;
        v.visible_step = parse(&self.visible)?;
        v.validate().ok()?;
        Some(v)
    }
    pub fn show(&mut self, ui: &mut egui::Ui, target: &mut Option<Options>) -> bool {
        ui.strong("Library Options · General");
        let metric = self.draft.metric;
        ui.horizontal(|ui| {
            ui.label("Units");
            for m in [false, true] {
                if ui.selectable_label(metric == m, units(m)).clicked()
                    && let Some(mut v) = self.values()
                {
                    v.metric = m;
                    *self = Self::new(v)
                }
            }
        });
        let o = &mut self.draft;
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut o.snap, "Snap grid");
            ui.add(egui::TextEdit::singleline(&mut self.snap).desired_width(100.));
            ui.checkbox(&mut o.visible, "Visible grid");
            ui.add(egui::TextEdit::singleline(&mut self.visible).desired_width(100.));
            ui.label(units(o.metric));
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut o.border, "Border");
            ui.color_edit_button_srgb(&mut o.border_color);
            ui.label("Paper");
            ui.color_edit_button_srgb(&mut o.paper);
            ui.checkbox(&mut o.designator, "Show Designator");
            ui.checkbox(&mut o.comment, "Show Comment");
            ui.checkbox(&mut o.hidden, "Show Hidden Pins");
        });
        let valid = self.values();
        if valid.is_none() {
            ui.label("Enter positive grid spacings from one native unit through 1000 mm before switching units or applying.");
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(valid.is_some(), egui::Button::new("Apply"))
                .clicked()
            {
                *target = valid;
                true
            } else {
                ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape))
            }
        })
        .inner
    }
}
pub(super) fn blank(name: String) -> Symbol {
    Symbol {
        display: Default::default(),
        id: Id::new_v4(),
        name,
        view: None,
        unit: None,
        pin_name_offset: None,
        artwork: vec![],
        annotations: vec![],
        import: None,
        pins: vec![],
    }
}
#[derive(Clone)]
struct Draft {
    lib: SymbolLibrary,
    index: usize,
}
pub(super) struct Editor {
    toolbar: graphical::Toolbar,
    file: Option<LocalFile>,
    saved: Option<SymbolLibrary>,
    draft: Draft,
    undo: Vec<Draft>,
    redo: Vec<Draft>,
    drag: bool,
    canvas: component_editor::Editor,
    naming: Option<(bool, String, bool)>,
    message: String,
    pub discard: bool,
}
impl Editor {
    fn from_library(lib: SymbolLibrary, file: Option<LocalFile>) -> Self {
        Self {
            toolbar: Default::default(),
            saved: file.as_ref().map(|_| lib.clone()),
            file,
            draft: Draft { lib, index: 0 },
            undo: vec![],
            redo: vec![],
            drag: false,
            canvas: component_editor::Editor::new(),
            naming: None,
            message: String::new(),
            discard: false,
        }
    }
    pub fn new(options: Options) -> Self {
        Self::from_library(
            SymbolLibrary {
                id: Id::new_v4(),
                view: Some(options),
                symbols: vec![blank("Component_1".into())],
                ..Default::default()
            },
            None,
        )
    }
    pub fn open(path: PathBuf) -> Result<Self> {
        ensure!(
            path.extension()
                .is_some_and(|e| eda_format::native::SYMBOLS.matches(e)),
            "Select a .cfschlib"
        );
        let snapshot = Snapshot::read(&path, &mut (128 * 1024 * 1024))?;
        let lib = model_codec::editable_symbols(&cfb::read_bytes(&snapshot.bytes)?)?;
        Ok(Self::from_library(
            lib,
            Some(LocalFile {
                lease: free::Lease::acquire(&path, true)?,
                path,
                snapshot,
            }),
        ))
    }
    fn save(&mut self, as_new: bool, copy: bool) -> Result<()> {
        ensure!(
            !as_new || !self.canvas.gesture(),
            "Finish or cancel the current tool before saving"
        );
        let path = if !as_new && let Some(file) = &self.file {
            file.path.clone()
        } else {
            let Some(mut path) = rfd::FileDialog::new()
                .add_filter("Schematic Library", &eda_format::native::SYMBOLS.0)
                .save_file()
            else {
                return Ok(());
            };
            if path.extension().is_none() {
                path.set_extension(eda_format::native::SYMBOLS.primary());
            }
            ensure!(
                path.extension()
                    .is_some_and(|e| eda_format::native::SYMBOLS.matches(e)),
                "Choose a .cfschlib file"
            );
            if copy {
                ensure!(
                    !self
                        .file
                        .as_ref()
                        .is_some_and(|file| file.lease.matches(&path)),
                    "Choose a separate path for the copy"
                );
                if !documents::confirm_copy(&path, 2, false) {
                    return Ok(());
                }
            }
            path
        };
        self.write_snapshot(path, copy)
    }
    #[cfg(test)]
    fn write(&mut self, path: PathBuf) -> Result<()> {
        self.write_snapshot(path, false)
    }
    fn write_snapshot(&mut self, path: PathBuf, copy: bool) -> Result<()> {
        for s in &self.draft.lib.symbols {
            if !linked(&self.draft.lib, s) {
                let mut numbers = std::collections::HashSet::new();
                for p in &s.pins {
                    ensure!(
                        valid_name(&p.number) && numbers.insert(p.number.trim()),
                        "Enter unique pin numbers on {}",
                        s.name
                    );
                }
            }
        }
        let doc = model_codec::encode_symbols(&self.draft.lib)?;
        ensure!(
            model_codec::editable_symbols(&doc)? == self.draft.lib,
            "Cannot save without changing library data"
        );
        let next = LocalFile::save(self.file.as_ref(), &path, &doc)?;
        if copy {
            self.message = format!("Copy saved {}", path.display());
            return Ok(());
        }
        self.file = Some(next);
        self.saved = Some(self.draft.lib.clone());
        self.message = format!("Saved {}", path.display());
        Ok(())
    }
    fn name(&mut self, add: bool, text: &str) -> Result<()> {
        let text = text.trim();
        let d = &mut self.draft;
        ensure!(valid_name(text)&&!d.lib.symbols.iter().enumerate().any(|(i,s)|(add||i!=d.index)&&s.name.trim().eq_ignore_ascii_case(text)),"Enter a unique Design Item ID");
        if add {
            d.index = d.lib.symbols.len();
            d.lib.symbols.push(blank(text.into()));
        } else {
            d.lib.symbols[d.index].name = text.into();
        }
        Ok(())
    }
    fn show_name(&mut self, ui: &mut egui::Ui) {
        let (add, mut name, focus) = self.naming.take().unwrap();
        ui.horizontal(|ui| {
            ui.label("Design Item ID");
            let r = ui.text_edit_singleline(&mut name);
            if focus {
                r.request_focus();
            }
            if ui.button("OK").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                match self.name(add, &name) {
                    Ok(()) => return,
                    Err(e) => self.message = e.to_string(),
                }
            }
            if !ui.button("Cancel").clicked() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.naming = Some((add, name, false));
            } else {
                self.message.clear()
            }
        });
    }
    pub fn show(&mut self, ctx: &egui::Context, app: &mut DesktopApp) -> bool {
        let mut close = false;
        surface::dialog(ctx, "Schematic Library").show(ctx, |ui| {
            // Modal area size follows the previous frame. A short name or
            // options form must not collapse the next canvas viewport.
            ui.set_height((ctx.content_rect().height() - 85.).clamp(300., 610.));
            ui.set_width((ctx.content_rect().width() - 60.).clamp(460., 1100.));
            let dirty = self.saved.as_ref() != Some(&self.draft.lib);
            ui.heading(format!(
                "Schematic Library · {}{} · {}",
                self.file
                    .as_ref()
                    .and_then(|f| f.path.file_name())
                    .unwrap_or_default()
                    .to_string_lossy(),
                if dirty { " *" } else { "" },
                self.draft.lib.symbols[self.draft.index].name
            ));
            if self.discard {
                ui.horizontal(|ui| {
                    ui.label("Discard unsaved library edits?");
                    close = ui.button("Discard").clicked();
                    if ui.button("Keep Editing").clicked() {
                        self.discard = false;
                    }
                });
                return;
            }
            if self.naming.is_none() && self.canvas.general.is_none() {
                ui.horizontal_wrapped(|ui| {
                    for (as_new, copy, title) in [
                        (false, false, "Save"),
                        (true, false, "Save As…"),
                        (true, true, "Save Copy As…"),
                    ] {
                        if (ui.button(title).clicked()
                            || !as_new
                                && ui.input_mut(|i| {
                                    i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)
                                }))
                            && let Err(err) = self.save(as_new, copy)
                        {
                            self.message = format!("{err:#}")
                        }
                    }
                    if footprint_library::history(
                        ui,
                        &mut self.draft,
                        &mut self.undo,
                        &mut self.redo,
                    ) {
                        self.canvas = component_editor::Editor::new();
                        self.message.clear();
                    }
                    if ui.button("Preferences…").clicked() {
                        app.open_template_preferences()
                    }
                    if ui.button("Close").clicked() {
                        self.discard = dirty;
                        close = !dirty
                    }
                });
            }
            ui.label(&self.message);
            let old = self.draft.clone();
            if self.naming.is_some() {
                self.show_name(ui)
            } else {
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 190.).max(180.))
                    .show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            let d = &mut self.draft;
                            ui.add_enabled_ui(self.canvas.general.is_none(), |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(145.);
                                    ui.strong("Design Item ID");
                                    let mut edit = false;
                                    for (i, s) in d.lib.symbols.iter().enumerate() {
                                        let r = ui.add(
                                            egui::Button::selectable(i == d.index, &s.name)
                                                .truncate(),
                                        );
                                        if r.clicked() {
                                            d.index = i;
                                        }
                                        edit |= r.double_clicked();
                                    }
                                    ui.horizontal(|ui| {
                                        if ui.button("Add").clicked() {
                                            self.naming = Some((true, String::new(), true))
                                        }
                                        let s = &d.lib.symbols[d.index];
                                        let can_edit = !linked(&d.lib, s);
                                        if (ui
                                            .add_enabled(can_edit, egui::Button::new("Edit"))
                                            .clicked()
                                            || edit
                                            || !ui.ctx().egui_wants_keyboard_input()
                                                && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                            && can_edit
                                        {
                                            self.naming = Some((false, s.name.clone(), true));
                                        }
                                    });
                                });
                            });
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width());
                                let (id, save) = self.toolbar.show(
                                    ui,
                                    &d.lib.symbols,
                                    &d.lib.symbols[d.index],
                                    true,
                                );
                                if save
                                    && let Some(unit) = d.lib.symbols[d.index].unit
                                    && let Some(root) =
                                        d.lib.symbols.iter_mut().find(|s| s.id == unit.family)
                                {
                                    root.display.placement_style =
                                        (unit.style != 1).then_some(unit.style);
                                }
                                d.index = d
                                    .lib
                                    .symbols
                                    .iter()
                                    .position(|s| s.id == id)
                                    .unwrap_or(d.index);
                                let locked = linked(&d.lib, &d.lib.symbols[d.index]);
                                if self.canvas.symbol(
                                    ui,
                                    &mut d.lib.symbols[d.index],
                                    &mut d.lib.view,
                                    locked,
                                ) {
                                    self.naming = Some((true, String::new(), true))
                                }
                            });
                        });
                    });
            }
            let down = ui.input(|i| i.pointer.primary_down());
            if !down {
                self.drag = false
            }
            if old.lib != self.draft.lib {
                self.message.clear();
                if !self.drag {
                    if self.undo.len() >= 64 {
                        self.undo.remove(0);
                    }
                    self.undo.push(old);
                    self.drag = down;
                }
                self.redo.clear();
            }
        });
        if self.canvas.take_wizard() {
            if app.state.is_some() {
                app.open_wizard(None);
            } else {
                self.message = "Open a project to save a simulation component.".into();
            }
        }
        close
    }
}
pub(super) fn linked(lib: &SymbolLibrary, s: &Symbol) -> bool {
    s.import.is_some()
        || s.unit.is_some()
        || lib.swap_groups.contains_key(&s.id)
        || lib.catalog_parts.iter().any(|c| c.symbol_id == s.id)
        || s.pins
            .iter()
            .any(|p| p.shared || p.inversion.is_some() || !p.additional_pad_numbers.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_engine::library::authoring::{mm, pin};
    use std::{fs, path::Path};
    #[test]
    fn symbol_library_shared_defaults_and_conflicts() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("A.edaschlib");
        let mut e = Editor::new(Options::default());
        assert!(e.draft.lib.symbols[0].pins.is_empty());
        e.name(false, "A")?;
        assert!(e.name(true, " a ").is_err());
        let pins = vec![
            pin("1", Point::new(-1_000_000, 0)),
            pin("2", Point::new(123456, mm(1.27))),
        ];
        e.draft.lib.symbols[0].pins = pins.clone();
        e.name(true, "B")?;
        assert_eq!(e.draft.index, 1);
        assert!(e.draft.lib.symbols[1].pins.is_empty());
        e.draft.lib.view.as_mut().unwrap().cycle(false);
        e.write(path.clone())?;
        let expected = e.draft.lib.clone();
        drop(e);
        let mut reopened = Editor::open(path.clone())?;
        assert_eq!(reopened.draft.lib, expected);
        assert_eq!(reopened.draft.lib.symbols[0].pins, pins);
        assert_eq!(reopened.draft.lib.view.unwrap().snap_step, 100000);
        fs::write(tmp.path().join("active.edaproj"), "")?;
        assert!(reopened.write(path.clone()).is_err());
        fs::remove_file(tmp.path().join("active.edaproj"))?;
        fs::write(&path, "External change")?;
        assert!(reopened.write(path.clone()).is_err());
        assert_eq!(fs::read_to_string(path)?, "External change");
        Ok(())
    }
    #[test]
    fn symbol_library_legacy_and_hidden_pins() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        for source in ["compat/0.1.0", "power_io_routed"] {
            let input = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures")
                .join(source)
                .join("symbols.edaschlib");
            let path = tmp.path().join("legacy.edaschlib");
            fs::copy(input, &path)?;
            let mut editor = Editor::open(path.clone())?;
            let lib = &mut editor.draft.lib;
            assert!(lib.view.is_none());
            let mut p = pin("99", lib.symbols[0].pins[0].position);
            p.hidden = true;
            p.hidden_net = Some("VCC".into());
            lib.symbols[0].pins.push(p);
            lib.view = Some(Options {
                hidden: true,
                ..Default::default()
            });
            editor.write(path.clone())?;
            let expected = editor.draft.lib.clone();
            drop(editor);
            assert_eq!(Editor::open(path)?.draft.lib, expected);
        }
        Ok(())
    }
    #[test]
    fn symbol_library_rejects_opaque_nested_metadata() -> Result<()> {
        let mut e = Editor::new(Options::default());
        let mut s = eda_engine::library::authoring::blank().symbol;
        s.import
            .as_mut()
            .unwrap()
            .bodies
            .push(eda_engine::library::authoring::body());
        e.draft.lib.symbols.push(s);
        let mut doc = model_codec::encode_symbols(&e.draft.lib)?;
        let bodies = doc
            .streams
            .get_mut("Symbols/Data")
            .unwrap()
            .iter_mut()
            .flat_map(|r| &mut r.fields)
            .find(|f| f.id == 18)
            .unwrap();
        let mut json: serde_json::Value = serde_json::from_slice(&bodies.bytes)?;
        json[0]["later_property"] = true.into();
        bodies.bytes = serde_json::to_vec(&json)?;
        assert!(model_codec::decode_symbols(&doc).is_err());
        assert!(model_codec::editable_symbols(&doc).is_err());
        Ok(())
    }
    #[test]
    fn symbol_library_options_precision_and_presets() {
        let mut o = Options {
            snap: false,
            snap_step: 123456,
            visible_step: 765432,
            ..Default::default()
        };
        for (reverse, expected) in [
            (true, 100000),
            (true, 1000000),
            (false, 100000),
            (false, 500000),
        ] {
            o.cycle(reverse);
            assert_eq!(o.snap_step, expected);
        }
        o.metric = true;
        for expected in [2.5, 0.25, 0.5, 1.] {
            o.cycle(false);
            assert_eq!(o.snap_step, mm(expected));
        }
        assert!(!o.snap);
        assert_eq!(o.visible_step, 765432);
        for i in 0..100 {
            o.metric = i % 2 == 0;
            assert_eq!(General::new(o).values(), Some(o));
        }
        let mut edit = General::new(o);
        for invalid in ["-1", "NaN", "inf", "0.00000001", "0", "1e80"] {
            edit.snap = invalid.into();
            assert!(edit.values().is_none());
        }
    }
}
