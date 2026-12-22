use super::*;
use crate::desktop::surface;
use eda_engine::schematic_selection::{Block, Transform, Translation};

#[derive(Clone, Copy)]
enum Action {
    Move { keep: bool },
    Paste,
    Duplicate,
}
struct Gesture {
    revision: Option<ProjectRevision>,
    action: Action,
    anchor: Point,
    rotation: u16,
    mouse_drag: bool,
    ids: Vec<Id>,
}
#[derive(Default)]
pub(super) struct BlockEditor {
    previous: Option<(ProjectRevision, Translation, eda_model::Schematic)>,
    conflicts: HashSet<Id>,
    connected: Option<bool>,
    clipboard: Option<(Id, Block)>,
    gesture: Option<Gesture>,
    offset: Option<[String; 2]>,
}
impl BlockEditor {
    pub(super) fn paint_feedback(
        &self,
        painter: &egui::Painter,
        view: &View,
        original: &ProjectState,
        trial: &ProjectState,
        pointer: Pos2,
    ) {
        let Some(ok) = self.connected else {
            return;
        };
        let ink = if ok {
            Color32::from_rgb(0, 119, 69)
        } else {
            Color32::from_rgb(200, 38, 36)
        };
        let stroke = Stroke::new(2.5, ink);
        if !ok {
            for wire in trial
                .schematic
                .wires
                .iter()
                .filter(|w| self.conflicts.contains(&w.id))
            {
                painter.line(
                    wire.vertices.iter().map(|p| view.screen(*p)).collect(),
                    stroke,
                );
            }
            for sheet in &trial.schematic.sheets {
                for term in sheet
                    .ports
                    .iter()
                    .chain(sheet.symbols.iter().flat_map(|sym| &sym.entries))
                {
                    if self.conflicts.contains(&term.id) {
                        painter.circle_stroke(view.screen(term.position), 7., stroke);
                    }
                }
            }
            for &id in &self.conflicts {
                if let Some(p) = object_position(trial, Tab::Schematic, id) {
                    painter.circle_stroke(view.screen(p), 7., stroke);
                }
            }
        }
        let old: HashSet<_> = eda_engine::connectivity::schematic_junctions(original)
            .into_iter()
            .collect();
        for j in eda_engine::connectivity::schematic_junctions(trial) {
            if !old.contains(&j) {
                painter.circle_stroke(view.screen(j.1), 6., stroke);
            }
        }
        let at = pointer + Vec2::new(16., -15.);
        painter.circle_filled(at, 10., ink);
        let white = Stroke::new(2.2, Color32::WHITE);
        if ok {
            painter.line(
                vec![
                    at + Vec2::new(-5., 0.),
                    at + Vec2::new(-1., 4.),
                    at + Vec2::new(5., -4.),
                ],
                white,
            );
        } else {
            painter.line_segment([at - Vec2::Y * 6., at + Vec2::Y], white);
            painter.circle_filled(at + Vec2::Y * 5., 1.4, Color32::WHITE);
        }
    }
    pub(super) fn busy(&self) -> bool {
        self.gesture.is_some() || self.offset.is_some()
    }
    pub(super) fn cancel(&mut self) {
        self.gesture = None;
        self.offset = None;
    }
}
impl DesktopApp {
    fn copy_schematic_selection(&mut self, ctx: &egui::Context) {
        if let Some(state) = &self.state {
            match Block::capture(state, &self.selection.ids) {
                Ok(block) => {
                    let data = (state.manifest.id, block);
                    if let Ok(text) = serde_json::to_string(&data) {
                        ctx.copy_text(format!("Copperfold schematic selection\n{text}"));
                    }
                    self.block_editor.clipboard = Some(data);
                    self.status = format!("Copied {} schematic objects", self.selection.ids.len());
                }
                Err(e) => self.status = e.to_string(),
            }
        }
    }
    fn begin_block(&mut self, action: Action) {
        let Some(s) = &self.state else { return };
        let anchor = match action {
            Action::Paste | Action::Duplicate => self
                .block_editor
                .clipboard
                .as_ref()
                .filter(|(id, _)| *id == s.manifest.id)
                .and_then(|(_, b)| b.anchor()),
            Action::Move { .. } => Block::move_anchor(s, &self.selection.ids).ok(),
        };
        if let Some(anchor) = anchor {
            self.tool = Tool::Select;
            self.block_editor.gesture = Some(Gesture {
                revision: self.revision,
                action,
                anchor,
                rotation: 0,
                mouse_drag: false,
                ids: self.selection.ids.clone(),
            });
            self.status = "Click to place selection · Space rotates · Esc cancels".into();
        }
    }
    fn duplicate_selection(&mut self) {
        let Some(s) = &self.state else { return };
        if self.documents.hierarchy.compiled.is_some() {
            return;
        }
        match Block::capture(s, &self.selection.ids) {
            Ok(block) => {
                self.block_editor.clipboard = Some((s.manifest.id, block));
                self.begin_block(Action::Duplicate);
            }
            Err(e) => self.status = format!("Cannot duplicate selection · {e}"),
        }
    }
    fn block_menu(&mut self, ui: &mut egui::Ui) {
        if ui
            .add_enabled(!self.selection.ids.is_empty(), egui::Button::new("Copy"))
            .clicked()
        {
            self.copy_schematic_selection(ui.ctx());
            ui.close();
        }
        if ui
            .add_enabled(
                !self.selection.ids.is_empty(),
                egui::Button::new("Duplicate").shortcut_text("Ctrl+R"),
            )
            .clicked()
        {
            self.duplicate_selection();
            ui.close();
        }
        let can_paste = self
            .block_editor
            .clipboard
            .as_ref()
            .zip(self.state.as_ref())
            .is_some_and(|((id, _), s)| *id == s.manifest.id);
        if ui
            .add_enabled(can_paste, egui::Button::new("Paste"))
            .clicked()
        {
            self.begin_block(Action::Paste);
            ui.close();
        }
    }
    pub(super) fn rotate_selection(&mut self, turn: u16) {
        let Some(state) = &self.state else { return };
        if let Some(c) = state
            .schematic
            .components
            .iter()
            .find(|c| Some(c.id) == self.selection.single())
            .cloned()
        {
            self.orient_part(&c, (c.rotation + turn) % 360, c.mirrored);
        } else if let Ok(anchor) = Block::move_anchor(state, &self.selection.ids) {
            self.execute(Command::RepositionSchematicSelection {
                object_ids: self.selection.ids.clone(),
                transform: Transform {
                    anchor,
                    destination: anchor,
                    rotation: turn,
                },
                keep_connections: false,
            });
        }
    }
    pub(super) fn schematic_edit_menu(&mut self, ui: &mut egui::Ui) {
        self.block_menu(ui);
        if ui.button("Design Reuse…").clicked() {
            self.reveal(PanelTab::Reuse);
            ui.close();
        }
        ui.menu_button("Move", |ui| {
            for (label, keep) in [("Move", false), ("Drag", true)] {
                if ui.button(label).clicked() {
                    self.reset_editor_interaction();
                    self.next_drag_mode = Some(keep);
                    self.status = format!("{label} · click a component to pick it up");
                    ui.close();
                }
            }
            self.block_move_menu(ui);
            ui.add_enabled_ui(!self.selection.ids.is_empty(), |ui| {
                for (label, turn) in [
                    ("Rotate Selection", 270),
                    ("Rotate Selection Clockwise", 90),
                ] {
                    if ui.button(label).clicked() {
                        self.rotate_selection(turn);
                        ui.close();
                    }
                }
            });
        });
    }
    fn block_move_menu(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(!self.selection.ids.is_empty(), |ui| {
            for (label, keep) in [("Move Selection", false), ("Drag Selection", true)] {
                if ui.button(label).clicked() {
                    self.begin_block(Action::Move { keep });
                    ui.close();
                }
            }
            if ui.button("Move Selection by X, Y…").clicked() {
                self.block_editor.offset = Some(["0".into(), "0".into()]);
                ui.close();
            }
        });
    }
    pub(super) fn offset_dialog(&mut self, ctx: &egui::Context) {
        let Some(fields) = &mut self.block_editor.offset else {
            return;
        };
        let mut apply = None;
        let modal = surface::dialog(ctx, "selection offset").show(ctx, |ui| {
            surface::title(ui, "Move Selection by X, Y", surface::Size::Form);
            for (name, val) in ["ΔX (mm)", "ΔY (mm)"].into_iter().zip(fields.iter_mut()) {
                ui.horizontal(|ui| {
                    ui.label(name);
                    ui.text_edit_singleline(val);
                });
            }
            let p = Coordinate {
                x: fields[0].clone(),
                y: fields[1].clone(),
                unit: Unit::Millimeter,
            }
            .to_native()
            .ok()
            .filter(|p| *p != Point::default());
            if ui
                .add_enabled(p.is_some(), egui::Button::new("Move"))
                .clicked()
            {
                apply = p;
                ui.close();
            }
            if ui.button("Cancel").clicked() {
                ui.close();
            }
        });
        if let Some(delta) = apply {
            self.execute(Command::RepositionSchematicSelection {
                object_ids: self.selection.ids.clone(),
                transform: Transform {
                    anchor: Point::default(),
                    destination: delta,
                    rotation: 0,
                },
                keep_connections: false,
            });
        }
        if modal.should_close() {
            self.block_editor.offset = None;
        }
    }
    pub(super) fn select_all_on_sheet(&mut self) {
        if self.documents.hierarchy.compiled.is_some() {
            return;
        }
        if self.sch_filter.text.active() {
            self.reset_editor_interaction();
            self.tool = Tool::Select;
            self.selection.replace(None);
            self.selection.all_captions = true;
            return;
        }
        let Some(state) = &self.state else { return };
        let mut ids: Vec<_> = sheet_ids(&state.schematic).into_iter().collect();
        ids.sort_unstable();
        self.reset_editor_interaction();
        self.tool = Tool::Select;
        self.selection.ids = ids;
        self.refresh_selection();
        self.status = format!(
            "{} · drag a selected object to reposition",
            self.selection.selected_count()
        );
    }
    pub(super) fn block_keys(&mut self, ui: &mut egui::Ui) {
        if self.tool != Tool::Select || self.block_editor.gesture.is_some() {
            return;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
            self.select_all_on_sheet();
            return;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::R)) {
            self.duplicate_selection();
            return;
        }
        let (copy, paste) = ui.input(|i| {
            let ctrl = i.modifiers.command || i.modifiers.ctrl;
            (
                i.events.iter().any(|e| matches!(e, egui::Event::Copy))
                    || ctrl && i.key_pressed(egui::Key::C),
                i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)))
                    || ctrl && i.key_pressed(egui::Key::V),
            )
        });
        if copy {
            self.copy_schematic_selection(ui.ctx());
        }
        if paste {
            if let Some(text) = ui.input(|i| {
                i.events.iter().find_map(|e| {
                    if let egui::Event::Paste(text) = e {
                        Some(text.clone())
                    } else {
                        None
                    }
                })
            }) {
                let data = text
                    .strip_prefix("Copperfold schematic selection\n")
                    .and_then(|json| serde_json::from_str::<(Id, Block)>(json).ok());
                if let Some(data) = data.filter(|(id, block)| {
                    !block.portable() && self.state.as_ref().is_some_and(|s| s.manifest.id == *id)
                }) {
                    self.block_editor.clipboard = Some(data);
                } else {
                    self.status = "Clipboard contains no schematic objects for this project".into();
                    return;
                }
            }
            self.begin_block(Action::Paste);
        }
    }
    pub(super) fn block_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &View,
        s: &mut ProjectState,
    ) -> bool {
        if self.block_editor.gesture.is_none()
            && self.tool == Tool::Select
            && self.sch_filter.wires
            && !self.sch_filter.text.active()
            && response.drag_started_by(egui::PointerButton::Primary)
            && let Some(at) = ui.input(|i| i.pointer.press_origin())
            && self.single_wire_handle(s, view, at).is_none()
            && let Some(id) = wire_at(s, view, at)
            && self.allows(id)
            && self.selection.rectangle.is_none()
            && (!self.selection.contains(id)
                || (self.selection.single() == Some(id) && buses::lines(s).any(|b| b.id == id)))
            && schematic_component_at(s, view, at, 8.).is_none()
            && !s
                .schematic
                .labels
                .iter()
                .any(|l| view.screen(l.position).distance(at) < 10.)
        {
            self.selection.replace(Some(id));
            self.block_editor.gesture = Some(Gesture {
                revision: self.revision,
                action: Action::Move {
                    keep: self.preferences.always_drag ^ ui.input(|i| i.modifiers.ctrl),
                },
                anchor: view.native(at, self.grid),
                rotation: 0,
                mouse_drag: true,
                ids: vec![id],
            });
        }
        self.block_editor.connected = None;
        self.block_editor.conflicts.clear();
        if self.block_editor.gesture.is_none()
            && self.tool == Tool::Select
            && self.selection.ids.len() > 1
            && response.drag_started_by(egui::PointerButton::Primary)
            && let Some(at) = ui.input(|i| i.pointer.press_origin())
            && self.selection.rectangle.is_none()
            && self.selection.hit_selected(at, self.revision)
        {
            self.block_editor.gesture = Some(Gesture {
                revision: self.revision,
                action: Action::Move {
                    keep: self.preferences.always_drag ^ ui.input(|i| i.modifiers.ctrl),
                },
                anchor: view.native(at, self.grid),
                rotation: 0,
                mouse_drag: true,
                ids: self.selection.ids.clone(),
            });
        }
        let Some(g) = &mut self.block_editor.gesture else {
            return false;
        };
        if g.revision != self.revision
            || response.secondary_clicked()
            || ui.input(|i| i.pointer.secondary_released())
            || (g.mouse_drag
                && ui.input(|i| i.pointer.secondary_down())
                && response.drag_stopped_by(egui::PointerButton::Primary))
            || (g.mouse_drag
                && !ui.input(|i| i.pointer.primary_down())
                && !response.drag_stopped_by(egui::PointerButton::Primary))
        {
            self.block_editor.gesture = None;
            self.status = "Canceled".into();
            return true;
        }
        let pointer = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos());
        let Some(pointer) = pointer else {
            if g.mouse_drag && !ui.input(|i| i.pointer.primary_down()) {
                self.block_editor.cancel();
            }
            return true;
        };
        if g.mouse_drag
            && response.drag_stopped_by(egui::PointerButton::Primary)
            && !response.rect.contains(pointer)
        {
            self.block_editor.cancel();
            self.status = "Canceled · outside sheet view".into();
            return true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Space)) {
            g.rotation = (g.rotation
                + if ui.input(|i| i.modifiers.shift) {
                    90
                } else {
                    270
                })
                % 360;
        }
        let t = Transform {
            anchor: g.anchor,
            destination: view.native(pointer, self.grid),
            rotation: g.rotation,
        };
        let finished = if g.mouse_drag {
            response.drag_stopped_by(egui::PointerButton::Primary)
        } else {
            response.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter))
        };
        let translation = if matches!(g.action, Action::Move { keep: true }) {
            Translation::new(&g.ids, t)
        } else {
            None
        };
        let preview = match g.action {
            Action::Paste | Action::Duplicate => {
                let Some((_, b)) = &self.block_editor.clipboard else {
                    return true;
                };
                let Some(sheet) = s.schematic.sheets.first().map(|x| x.id) else {
                    return true;
                };
                let reset = self.preferences.reset_designators_on_paste;
                b.clone()
                    .paste(s, sheet, t, reset)
                    .map(|_| Command::PasteSchematicSelection {
                        block: Box::new(b.clone()),
                        sheet_id: sheet,
                        transform: t,
                        reset_designators: reset,
                    })
            }
            Action::Move { keep } => {
                let result = if let Some((rev, last, before)) = &self.block_editor.previous
                    && Some(*rev) == self.revision
                    && before.id == s.schematic.id
                    && translation.as_ref().is_some_and(|new| new.reverses(last))
                {
                    s.schematic.clone_from(before);
                    Ok(())
                } else {
                    eda_engine::schematic_selection::preview_with_options(
                        s,
                        &g.ids,
                        t,
                        keep,
                        self.preferences.optimize_wires,
                        &mut self.block_editor.conflicts,
                    )
                };
                if keep {
                    self.block_editor.connected = Some(result.is_ok());
                    if result.is_err() && self.block_editor.conflicts.is_empty() {
                        self.block_editor.conflicts.extend(&g.ids);
                    }
                }
                result.map(|_| Command::RepositionSchematicSelection {
                    object_ids: g.ids.clone(),
                    transform: t,
                    keep_connections: keep,
                })
            }
        };
        let wording = match g.action {
            Action::Move { keep: true } => "Drag · connectivity OK",
            Action::Move { keep: false } => "Move selection",
            Action::Paste => "Paste",
            Action::Duplicate => "Duplicate",
        };
        let tip = preview.as_ref().map_or_else(
            |e| {
                if matches!(g.action, Action::Move { keep: true }) {
                    if matches!(e, eda_engine::EngineError::ConnectivityChanged) {
                        "Blocked · connectivity would change · try another position".to_owned()
                    } else {
                        format!("Blocked · {e}")
                    }
                } else {
                    format!("{wording} · {e}")
                }
            },
            |_| {
                format!(
                    "{wording} · {} · Esc cancels",
                    if g.mouse_drag {
                        "release to place"
                    } else {
                        "click to place"
                    }
                )
            },
        );
        self.status = tip;
        if finished {
            let repeat = matches!(g.action, Action::Duplicate).then_some(g.rotation);
            self.block_editor.gesture = None;
            if let Ok(command) = preview {
                let paste = matches!(&command, Command::PasteSchematicSelection { .. });
                let old = self
                    .state
                    .as_ref()
                    .map(|s| sheet_ids(&s.schematic))
                    .unwrap_or_default();
                let prior = translation.and_then(|t| {
                    self.state
                        .as_ref()
                        .map(|state| (t, state.schematic.clone()))
                });
                if !self.execute_result(command) {
                    return true;
                }
                if let Some((t, prior)) = prior
                    && let Some(rev) = self.revision
                {
                    self.block_editor.previous = Some((rev, t, prior));
                }
                if paste && let Some(state) = &self.state {
                    let mut ids: Vec<_> = sheet_ids(&state.schematic)
                        .difference(&old)
                        .copied()
                        .collect();
                    ids.sort_unstable();
                    self.selection.ids = ids;
                    if let Some(rotation) = repeat {
                        self.begin_block(Action::Duplicate);
                        if let Some(g) = &mut self.block_editor.gesture {
                            g.rotation = rotation;
                        }
                    }
                }
            }
        }
        true
    }
}
fn sheet_ids(s: &eda_model::Schematic) -> HashSet<Id> {
    s.components
        .iter()
        .map(|x| x.id)
        .chain(s.sheets.iter().flat_map(|p| &p.buses).map(|b| b.id))
        .chain(s.wires.iter().map(|x| x.id))
        .chain(s.labels.iter().map(|x| x.id))
        .chain(s.junctions.iter().map(|x| x.id))
        .chain(s.sheets.iter().flat_map(|p| {
            p.ports
                .iter()
                .map(|t| t.id)
                .chain(p.symbols.iter().map(|sym| sym.id))
        }))
        .collect()
}

#[derive(Default)]
pub(super) struct Snippets {
    folder: Option<std::path::PathBuf>,
    files: Vec<std::path::PathBuf>,
    selected: Option<(String, Block)>,
    name: String,
    query: String,
    message: String,
}
impl Snippets {
    fn scan(&mut self) {
        self.selected = None;
        self.files.clear();
        let Some(folder) = &self.folder else { return };
        match std::fs::read_dir(folder) {
            Ok(files) => {
                self.files = files
                    .flatten()
                    .filter(|f| f.file_type().is_ok_and(|t| t.is_file()))
                    .map(|f| f.path())
                    .filter(|p| p.extension().is_some_and(|e| e == "edasnip"))
                    .collect();
                self.files.sort();
                self.message = format!("{} local snippets", self.files.len());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.message = "Save a selection to create this folder.".into()
            }
            Err(e) => self.message = e.to_string(),
        }
    }
    fn save(&mut self, s: &ProjectState, ids: &[Id]) -> anyhow::Result<()> {
        use std::io::Write;
        let folder = self
            .folder
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("Choose a folder"))?;
        let name = self.name.trim();
        anyhow::ensure!(
            !name.is_empty()
                && name.len() <= 100
                && name
                    .chars()
                    .all(|c| c.is_alphanumeric() || " _-".contains(c)),
            "Use letters, numbers, spaces, underscores or hyphens."
        );
        let snippet = Block::snippet(s, ids)?;
        std::fs::create_dir_all(folder)?;
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        serde_json::to_writer(&mut file, &snippet)?;
        file.flush()?;
        file.persist_noclobber(folder.join(format!("{name}.edasnip")))?;
        self.scan();
        self.name.clear();
        self.query.clear();
        Ok(())
    }
    fn read(path: &std::path::Path) -> anyhow::Result<Block> {
        let block: Block =
            serde_json::from_reader(std::io::BufReader::new(std::fs::File::open(path)?))?;
        anyhow::ensure!(
            block.portable() && block.anchor().is_some(),
            "Invalid snippet"
        );
        Ok(block)
    }
}
impl DesktopApp {
    pub(super) fn reuse_panel(&mut self, ui: &mut egui::Ui) {
        let Some(state) = &self.state else { return };
        let editor = self.documents.hierarchy.compiled.is_none();
        let d = &mut self.snippets;
        if d.folder.is_none()
            && let Ok(path) = preferences::Preferences::path()
        {
            d.folder = Some(path.with_file_name("Snippets"));
            d.scan();
        }
        ui.strong("Local snippets");
        ui.horizontal(|ui| {
            if ui.button("Choose folder…").clicked()
                && let Some(path) = rfd::FileDialog::new().pick_folder()
            {
                d.folder = Some(path);
                d.scan();
            }
            if ui.button("Refresh").clicked() {
                d.scan();
            }
        });
        if let Some(p) = &d.folder {
            ui.weak(p.display().to_string());
        }
        ui.add(egui::TextEdit::singleline(&mut d.name).hint_text("New snippet name"));
        if ui
            .add_enabled(
                editor && !self.selection.ids.is_empty(),
                egui::Button::new("Save Selection"),
            )
            .clicked()
        {
            d.message = match d.save(state, &self.selection.ids) {
                Ok(()) => "Saved local snippet".into(),
                Err(e) => e.to_string(),
            };
        }
        ui.weak("Includes referenced libraries and embedded assets. Check redistribution rights before sharing.");
        ui.separator();
        ui.add(egui::TextEdit::singleline(&mut d.query).hint_text("Find a snippet"));
        egui::ScrollArea::vertical()
            .id_salt("snippet_list")
            .max_height(210.)
            .show(ui, |ui| {
                for path in &d.files {
                    let name = path.file_stem().unwrap_or_default().to_string_lossy();
                    if name.to_lowercase().contains(&d.query.to_lowercase())
                        && ui
                            .selectable_label(
                                d.selected.as_ref().is_some_and(|(n, _)| n == &name),
                                name.as_ref(),
                            )
                            .clicked()
                    {
                        d.selected = None;
                        match Snippets::read(path) {
                            Ok(b) => {
                                d.selected = Some((name.into_owned(), b));
                                d.message.clear();
                            }
                            Err(e) => d.message = e.to_string(),
                        }
                    }
                }
            });
        ui.label(&d.message);
        if let Some((name, b)) = &d.selected {
            ui.strong(name);
            let (symbols, footprints) = b.inventory().unwrap_or_default();
            ui.label(format!(
                "{} components · {} wires\n{symbols} symbols · {footprints} footprints",
                b.components.len(),
                b.wires.len()
            ));
            for c in b.components.iter().take(6) {
                ui.label(format!("{}  {}", c.designator, c.value));
            }
            if ui
                .add_enabled(editor, egui::Button::new("Place Snippet"))
                .clicked()
            {
                self.block_editor.clipboard = Some((state.manifest.id, b.clone()));
                self.begin_block(Action::Paste);
            }
        }
    }
}
