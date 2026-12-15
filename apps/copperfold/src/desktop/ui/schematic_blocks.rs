use super::*;
use eda_engine::schematic_selection::{Block, Transform};

#[derive(Clone, Copy)]
enum Action {
    Move { keep: bool },
    Paste,
}
struct Gesture {
    action: Action,
    anchor: Point,
    rotation: u16,
    mouse_drag: bool,
    ids: Vec<Id>,
}
#[derive(Default)]
pub(super) struct BlockEditor {
    clipboard: Option<(Id, Block)>,
    gesture: Option<Gesture>,
    offset: Option<[String; 2]>,
}
impl BlockEditor {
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
            Action::Paste => self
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
                action,
                anchor,
                rotation: 0,
                mouse_drag: false,
                ids: self.selection.ids.clone(),
            });
            self.status = "Click to place selection · Space rotates · Esc cancels".into();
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
        let modal = egui::Modal::new(egui::Id::unique("selection offset")).show(ctx, |ui| {
            ui.heading("Move Selection by X, Y");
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
        let Some(state) = &self.state else { return };
        let mut ids: Vec<_> = sheet_ids(&state.schematic).into_iter().collect();
        ids.sort_unstable();
        self.reset_editor_interaction();
        self.tool = Tool::Select;
        self.status = format!(
            "{} objects selected · drag a selected object to reposition",
            ids.len()
        );
        self.selection.ids = ids;
    }
    pub(super) fn block_keys(&mut self, ui: &mut egui::Ui) {
        if self.tool != Tool::Select || self.block_editor.gesture.is_some() {
            return;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
            self.select_all_on_sheet();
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
                if let Some(data) =
                    data.filter(|(id, _)| self.state.as_ref().is_some_and(|s| s.manifest.id == *id))
                {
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
            && self.selection.ids.len() > 1
            && response.drag_started_by(egui::PointerButton::Primary)
            && let Some(at) = ui.input(|i| i.pointer.press_origin())
            && self.selection.hit_selected(at, self.revision)
        {
            self.block_editor.gesture = Some(Gesture {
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
        if response.secondary_clicked() {
            self.block_editor.gesture = None;
            self.status = "Canceled".into();
            return true;
        }
        let pointer = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos());
        let Some(pointer) = pointer else { return true };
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
        let preview = match g.action {
            Action::Paste => {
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
                eda_engine::schematic_selection::reposition(s, &g.ids, t, keep).map(|_| {
                    Command::RepositionSchematicSelection {
                        object_ids: g.ids.clone(),
                        transform: t,
                        keep_connections: keep,
                    }
                })
            }
        };
        let wording = match g.action {
            Action::Move { keep: true } => "Drag selection",
            Action::Move { keep: false } => "Move selection",
            Action::Paste => "Paste",
        };
        let tip = preview.as_ref().map_or_else(
            |e| format!("{wording} · {e}"),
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
            self.block_editor.gesture = None;
            if let Ok(command) = preview {
                let paste = matches!(&command, Command::PasteSchematicSelection { .. });
                let old = self
                    .state
                    .as_ref()
                    .map(|s| sheet_ids(&s.schematic))
                    .unwrap_or_default();
                if self.execute_result(command)
                    && paste
                    && let Some(state) = &self.state
                {
                    let mut ids: Vec<_> = sheet_ids(&state.schematic)
                        .difference(&old)
                        .copied()
                        .collect();
                    ids.sort_unstable();
                    self.selection.ids = ids;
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
