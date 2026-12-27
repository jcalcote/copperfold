use super::*;
mod smart;
use crate::desktop::surface;
use eda_engine::schematic_selection::{Block, OrientedTransform, Transform, Translation};

#[derive(Clone, Copy)]
enum Action {
    Move { keep: bool },
    Paste,
    Smart { sheet: Id },
    Snippet { sheet: Id },
    Duplicate { sheet: Id },
}
#[derive(Clone, Copy, PartialEq)]
enum Capture {
    Copy,
    Cut,
    Duplicate,
}
impl Capture {
    fn clipboard(cut: bool) -> Self {
        if cut { Self::Cut } else { Self::Copy }
    }
}
struct Gesture {
    snippet: Option<std::sync::Arc<snippets::Item>>,
    revision: Option<ProjectRevision>,
    action: Action,
    anchor: Point,
    rotation: u16,
    mirrored: bool,
    alternate_bend: bool,
    repeat_pickup: bool,
    mouse_drag: bool,
    hotspot_offset: Option<Vec2>,
    axis: Option<bool>,
    ids: Vec<Id>,
}
#[derive(Default)]
pub(super) struct BlockEditor {
    previous: Option<(ProjectRevision, Translation, eda_model::Schematic)>,
    conflicts: HashSet<Id>,
    connected: Option<bool>,
    pub(super) clipboard: Option<(Id, Block, Option<Point>)>,
    native: smart::Native,
    pending: Option<smart::Pending>,
    dialog: Option<smart::Draft>,
    plan: Option<smart::Plan>,
    contact: Option<(Point, bool)>,
    art_reference: Option<(drawing::Target, bool, Vec<drawing::geometry::Item>)>,
    reference: Option<(Option<ProjectRevision>, Vec<Id>, bool)>,
    cursor: Option<Point>,
    duplicate_cursor: Option<Point>,
    gesture: Option<Gesture>,
    offset: Option<Offset>,
}
struct Offset {
    revision: Option<ProjectRevision>,
    ids: Vec<Id>,
    fields: [String; 2],
}
// The selected end is the transform origin. When sliding an entry, snap
// its transformed bus end to its original trunk, including off-grid trunks.
fn snap_entry(s: &ProjectState, view: &View, id: Id, pose: &mut OrientedTransform, radius: f32) {
    let Some(entry) = buses::lines(s).find(|b| b.entry && b.id == id) else {
        return;
    };
    let tip = entry.vertices[0];
    let Ok(proposed) = pose.point(tip) else {
        return;
    };
    if let Some((_, at)) = buses::lines(s)
        .filter(|b| !b.entry && eda_engine::bus::hit(b, tip))
        .flat_map(|b| b.vertices.windows(2))
        .filter_map(|e| {
            let (a, b) = (e[0], e[1]);
            let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
            let t = ((proposed.x - a.x) as f64 * dx + (proposed.y - a.y) as f64 * dy)
                / (dx * dx + dy * dy);
            let q = wiring::project(a, b, t.clamp(0., 1.));
            let d = view.screen(proposed).distance(view.screen(q));
            (d <= radius).then_some((d, q))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
    {
        let dest = &mut pose.transform.destination;
        dest.x += at.x - proposed.x;
        dest.y += at.y - proposed.y;
    }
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
        if let Some((point, connected)) = self.contact {
            net_labels::hotspot(painter, view.screen(point), connected)
        }
        if let Some(destination) = self.duplicate_cursor {
            let at = view.screen(destination);
            let stroke = Stroke::new(1., Color32::from_black_alpha(86));
            painter.hline(view.rect.x_range(), at.y, stroke);
            painter.vline(at.x, view.rect.y_range(), stroke);
        }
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
        let at = view.rect.shrink(11.).clamp(pointer + Vec2::new(16., -15.));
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
        self.art_reference.is_some()
            || self.reference.is_some()
            || self.gesture.is_some()
            || self.offset.is_some()
    }
    pub(super) fn cancel(&mut self) {
        self.reference = None;
        self.pending = None;
        self.dialog = None;
        self.plan = None;
        self.art_reference = None;
        self.gesture = None;
        self.offset = None;
    }
}
// Hierarchical editors display a projection. Validate against the same
// complete project revision as the command, then draw only the active file.
fn preview_paste(
    state: &mut ProjectState,
    full: Option<&eda_model::Schematic>,
    block: Block,
    sheet: Id,
    transform: Transform,
    reset: bool,
) -> Result<Command, eda_engine::EngineError> {
    let document = state.schematic.id;
    if let Some(full) = full {
        state.schematic.clone_from(full);
    }
    let result = block.clone().paste(state, sheet, transform, reset);
    if full.is_some() {
        state.schematic = state
            .schematic
            .document(document)
            .expect("active schematic file");
    }
    result.map(|_| Command::PasteSchematicSelection {
        block: Box::new(block),
        sheet_id: sheet,
        transform,
        reset_designators: reset,
    })
}

impl DesktopApp {
    pub(super) fn whole_schematic_selection(&self) -> bool {
        self.tab.is_schematic()
            && self.documents.hierarchy.compiled.is_none()
            && !self.sch_filter.text.active()
            && !self.selection.ids.is_empty()
            && self.selection.pins.is_empty()
            && self.selection.held_vertex.is_none()
            && !self.drawing.selected()
            && self.selection.captions.is_empty()
            && !self.selection.all_captions
            && self.selection.segments.is_empty()
            && self.selection.narrowed.is_none()
    }

    fn clipboard_block(&mut self) -> Option<Block> {
        if !self.whole_schematic_selection() {
            self.status = "Select whole objects on an editable schematic first".into();
            return None;
        }
        if !self.targets_allowed(self.selection.ids.clone().into_iter()) {
            self.status = "Clipboard operation blocked by selection filter".into();
            return None;
        }
        match Block::capture(self.state.as_ref()?, &self.selection.ids) {
            Ok(block) => Some(block),
            Err(eda_engine::EngineError::UnknownId) => {
                self.status =
                    "Reselect whole objects · exclude ports, sheet symbols and sheet entries"
                        .into();
                None
            }
            Err(e) => {
                self.status = format!("Cannot capture selection · {e}");
                None
            }
        }
    }

    fn capture_selection(&mut self, ctx: &egui::Context, mode: Capture, anchor: Option<Point>) {
        let cut = mode == Capture::Cut;
        let duplicate = mode == Capture::Duplicate;
        let ids = self.selection.ids.clone();
        if !self.whole_schematic_selection() || !self.targets_allowed(ids.iter().copied()) {
            self.status = "Select whole objects allowed by the selection filter".into();
            return;
        }
        let Some(s) = &self.state else { return };
        let mut native = match smart::Native::capture(s, &ids, self.session()) {
            Ok(c) => c,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        if !native.terms.is_empty() {
            if mode != Capture::Copy {
                self.status = "Interface children require Smart Paste · Copy first".into();
                return;
            }
            if let Err(e) = native.seal(s, false) {
                self.status = e;
                return;
            }
            self.publish_clip(ctx, native);
            self.status = "Copied interface data · use Smart Paste for conversion".into();
            return;
        }
        let Some(block) = native.block.as_ref() else {
            return;
        };
        if cut && block.components.iter().any(|c| c.part_options.locked) {
            self.status = "Unlock all selected components before cutting".into();
            return;
        }
        if !duplicate
            && self.preferences.clipboard_reference
            && self.block_editor.reference.is_none()
        {
            self.block_editor.reference = Some((self.revision, ids, cut));
            self.status = "Click clipboard reference point · Enter accepts · Esc cancels".into();
            return;
        }
        let Some(sheet) = s.schematic.sheets.first().map(|s| s.id) else {
            return;
        };
        if !duplicate && let Err(e) = native.seal(s, self.preferences.clipboard_template) {
            self.status = e;
            return;
        }
        native.pickup(s, anchor, self.preferences.clipboard_hotspot && !duplicate);
        let data = (s.manifest.id, native.block.clone().unwrap(), native.at);
        let count = ids.len();
        if cut {
            if !self.execute_result(Command::DeleteSchematicSelection { object_ids: ids }) {
                return;
            }
            self.selection.replace(None);
            self.component_draft = None;
        }
        if !duplicate {
            self.publish_clip(ctx, native);
        }
        self.block_editor.clipboard = Some(data);
        if duplicate {
            self.begin_block(Action::Duplicate { sheet });
            return;
        }
        self.status = format!(
            "{} {count} schematic object{}{}",
            if cut { "Cut" } else { "Copied" },
            if count == 1 { "" } else { "s" },
            if self.preferences.clipboard_template {
                " · SVG with template"
            } else {
                ""
            }
        );
    }
    fn begin_block(&mut self, action: Action) {
        let Some(s) = &self.state else { return };
        let anchor = match action {
            Action::Paste | Action::Duplicate { .. } => self
                .block_editor
                .clipboard
                .as_ref()
                .filter(|(id, ..)| *id == s.manifest.id)
                .and_then(|(_, b, at)| at.or_else(|| b.anchor())),
            Action::Smart { .. } => self.block_editor.plan.as_ref().map(|p| p.anchor),
            Action::Snippet { .. } => self
                .snippets
                .selected
                .as_ref()
                .and_then(|i| i.block.anchor()),
            Action::Move { .. } => Block::move_anchor(s, &self.selection.ids).ok(),
        };
        if let Some(anchor) = anchor {
            self.tool = Tool::Select;
            self.block_editor.gesture = Some(Gesture {
                snippet: if matches!(action, Action::Snippet { .. }) {
                    self.snippets.selected.clone()
                } else {
                    None
                },
                repeat_pickup: false,
                hotspot_offset: None,
                axis: None,
                revision: self.revision,
                action,
                anchor,
                rotation: 0,
                mirrored: false,
                alternate_bend: false,
                mouse_drag: false,
                ids: self.selection.ids.clone(),
            });
            self.status = "Click to place selection · Space rotates · Esc cancels".into();
        }
    }
    fn block_menu(&mut self, ui: &mut egui::Ui) {
        let selected = self.whole_schematic_selection() && !self.block_editor.busy();
        for (action, name, key) in [
            (Capture::Cut, "Cut", "Ctrl+X"),
            (Capture::Copy, "Copy", "Ctrl+C"),
        ] {
            if ui
                .add_enabled(
                    selected,
                    egui::Button::new((surface::gutter(name), name)).shortcut_text(key),
                )
                .clicked()
            {
                self.capture_selection(ui.ctx(), action, None);
                ui.close()
            }
        }
        self.extra_clip_menu(
            ui,
            !self.selection.ids.is_empty() || !self.selection.captions.is_empty(),
        );
        if ui
            .add_enabled(
                selected,
                egui::Button::new((surface::gutter("Copy"), "Duplicate")).shortcut_text("Ctrl+R"),
            )
            .clicked()
        {
            self.capture_selection(ui.ctx(), Capture::Duplicate, None);
            ui.close()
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
        if self.drawing_edit_menu(ui) {
            return;
        }
        self.block_menu(ui);
        if ui.button("Design Reuse…").clicked() {
            self.reveal(PanelTab::Reuse);
            ui.close();
        }
        ui.menu_button("Move", |ui| {
            for (label, keep) in [("Move", false), ("Drag", true)] {
                if ui.button(label).clicked() {
                    self.arm_pickup(label, keep);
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
    pub(super) fn arm_pickup(&mut self, name: &str, keep: bool) {
        self.bar_tool(Tool::Select);
        self.next_drag_mode = Some(keep);
        self.status = format!("{name} · click a component, port, power port or wire");
    }

    pub(super) fn pick_object(&mut self, id: Id, anchor: Point, mouse_drag: bool, ctrl: bool) {
        let explicit = self.next_drag_mode.take();
        let keep = explicit.unwrap_or(self.preferences.always_drag ^ ctrl);
        self.selection.replace(Some(id));
        self.block_editor.gesture = Some(Gesture {
            snippet: None,
            repeat_pickup: explicit.is_some() && !mouse_drag,
            hotspot_offset: None,
            axis: None,
            revision: self.revision,
            action: Action::Move { keep },
            anchor,
            rotation: 0,
            mirrored: false,
            alternate_bend: false,
            mouse_drag,
            ids: vec![id],
        });
        self.status = if keep {
            "Drag · attached wires follow"
        } else {
            "Move · wires stay in place"
        }
        .into();
    }

    pub(super) fn start_power_drag(
        &mut self,
        label: &eda_model::NetLabel,
        grab: Vec2,
        mouse_drag: bool,
        ctrl: bool,
    ) {
        let keep = self
            .next_drag_mode
            .take()
            .unwrap_or(self.preferences.always_drag ^ ctrl);
        self.selection.replace(Some(label.id));
        self.block_editor.gesture = Some(Gesture {
            snippet: None,
            repeat_pickup: false,
            revision: self.revision,
            action: Action::Move { keep },
            anchor: label.position,
            rotation: 0,
            mirrored: false,
            alternate_bend: false,
            mouse_drag,
            ids: vec![label.id],
            hotspot_offset: Some(grab),
            axis: None,
        });
    }
    pub(super) fn begin_selection_move(&mut self, keep: bool) {
        self.begin_block(Action::Move { keep });
    }
    pub(super) fn block_move_menu(&mut self, ui: &mut egui::Ui) {
        self.entry_actions(ui);
        ui.add_enabled_ui(!self.selection.ids.is_empty(), |ui| {
            for (label, keep) in [("Move Selection", false), ("Drag Selection", true)] {
                if ui.button(label).clicked() {
                    self.begin_selection_move(keep);
                    ui.close();
                }
            }
            if ui.button("Move Selection by X, Y…").clicked() {
                self.block_editor.offset = Some(Offset {
                    revision: self.revision,
                    ids: self.selection.ids.clone(),
                    fields: ["0".into(), "0".into()],
                });
                ui.close();
            }
        });
    }
    pub(super) fn offset_dialog(&mut self, ctx: &egui::Context) {
        let Some(offset) = &mut self.block_editor.offset else {
            return;
        };
        if offset.revision != self.revision || offset.ids != self.selection.ids {
            self.block_editor.offset = None;
            self.status = "Move canceled · drawing or selection changed".into();
            return;
        }
        let fields = &mut offset.fields;
        let mils = self.preferences.wiring.mils;
        let unit = if mils { "mil" } else { "mm" };
        let mut apply = None;
        let modal = surface::dialog(ctx, "selection offset").show(ctx, |ui| {
            surface::title(ui, "Move Selection by X, Y", surface::Size::Form);
            for (name, val) in ["ΔX", "ΔY"].into_iter().zip(fields.iter_mut()) {
                ui.horizontal(|ui| {
                    ui.label(format!("{name} ({unit})"));
                    ui.text_edit_singleline(val);
                });
            }
            let p = selection_delta(fields, mils);
            if p.is_none() {
                ui.label("Enter a nonzero offset using mm or mil.");
            }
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
        if self.select_all_drawings() {
            return;
        }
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
        self.selection.replace(None);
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
        if self.tool != Tool::Select || self.block_editor.busy() || self.dragging {
            return;
        }
        if self.align_key(ui) {
            return;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
            self.select_all_on_sheet();
            return;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::R)) {
            self.capture_selection(ui.ctx(), Capture::Duplicate, None);
            return;
        }
        let copy = ui.input(|i| {
            i.events.contains(&egui::Event::Copy)
                || i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::C)
        });
        let cut = ui.input(|i| {
            i.events.iter().any(|e| matches!(e, egui::Event::Cut))
                || (i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::X))
        });
        if copy || cut {
            self.capture_selection(ui.ctx(), Capture::clipboard(cut), self.block_editor.cursor);
        }
    }
    pub(super) fn block_properties(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(g) = &mut self.block_editor.gesture else {
            return false;
        };
        ui.heading("Selection");
        if matches!(g.action, Action::Duplicate { .. }) {
            ui.label(format!(
                "Duplicate · {} objects · {}°",
                g.ids.len(),
                g.rotation
            ));
        }
        if let Action::Move { keep } = &mut g.action {
            ui.checkbox(keep, "Drag attached wires");
            if *keep {
                ui.checkbox(&mut g.alternate_bend, "Alternate bend");
            }
        }
        ui.checkbox(&mut g.mirrored, "Mirrored");
        if ui.button("Rotate 90°").clicked() {
            g.rotation = (g.rotation + 270) % 360;
        }
        if ui.button("Resume").clicked() {
            self.resume_interaction();
        }
        true
    }
    // After a deposit the selection follows the copies. Keep checking the
    // original source IDs even when a later stamp has a different selection.
    fn duplicate_current(&mut self) -> bool {
        let Some(Gesture {
            action: Action::Duplicate { sheet },
            revision,
            ids,
            ..
        }) = &self.block_editor.gesture
        else {
            return true;
        };
        self.revision == *revision
            && self.documents.hierarchy.compiled.is_none()
            && self
                .state
                .as_ref()
                .and_then(|s| s.schematic.sheets.first())
                .is_some_and(|p| p.id == *sheet)
            && self.targets_allowed(ids.clone().into_iter())
    }

    pub(super) fn block_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &View,
        s: &mut ProjectState,
    ) -> bool {
        self.block_editor.duplicate_cursor = None;
        self.block_editor.contact = None;
        self.block_editor.cursor = self
            .navigation
            .hover(response)
            .map(|p| view.native(p, self.grid));
        let pickup_enter =
            self.block_editor.cursor.is_some() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if let Some((target, cut, items)) = &self.block_editor.art_reference {
            if Some(*target) != self.drawing_target()
                || self.clipboard_art() != *items
                || response.secondary_clicked()
            {
                self.block_editor.cancel();
                self.status = "Clipboard operation canceled".into()
            } else if response.clicked() || pickup_enter {
                let cut = *cut;
                self.block_editor.art_reference = None;
                self.finish_art_reference(
                    ui.ctx(),
                    cut,
                    self.block_editor.cursor.unwrap_or_default(),
                );
            }
            return true;
        }
        if let Some((rev, ids, cut)) = &self.block_editor.reference {
            if self.revision != *rev || self.selection.ids != *ids || response.secondary_clicked() {
                self.status = "Clipboard operation canceled".into();
                self.block_editor.cancel();
            } else if response.clicked() || pickup_enter {
                self.capture_selection(
                    ui.ctx(),
                    Capture::clipboard(*cut),
                    self.block_editor.cursor,
                );
                self.block_editor.reference = None;
            }
            return true;
        }
        let step = if ui.input(|i| i.modifiers.ctrl) {
            0.
        } else {
            self.snap_step()
        };
        let held = response.drag_started_by(egui::PointerButton::Primary);
        let explicit = self.next_drag_mode.is_some();
        let pickup = if held {
            ui.input(|i| i.pointer.press_origin())
        } else if explicit && response.clicked() {
            response.interact_pointer_pos()
        } else {
            None
        };
        if self.block_editor.gesture.is_none()
            && self.tool == Tool::Select
            && (self.sch_filter.wires || self.sch_filter.buses)
            && !self.sch_filter.text.active()
            && !self.dragging
            && let Some(at) = pickup
            && (explicit || self.single_wire_handle(s, view, at).is_none())
            && let Some(id) = self
                .selection
                .single()
                .filter(|id| {
                    buses::lines(s).any(|b| {
                        b.id == *id
                            && b.vertices
                                .windows(2)
                                .any(|e| segment_snap(view, at, 0., e).is_some())
                    })
                })
                .or_else(|| wire_at(s, view, at))
            && self.wire_allowed(id)
            && (explicit || self.admit_id(s, id, true))
            && self.selection.rectangle.is_none()
            && (explicit
                || !self.selection.contains(id)
                || (self.selection.single() == Some(id) && buses::lines(s).any(|b| b.id == id)))
            && schematic_component_at(s, view, at, 8.).is_none_or(|id| {
                !self.sch_filter.components || !self.allows(id) || !self.admit_id(s, id, true)
            })
            && !s.schematic.labels.iter().any(|l| {
                view.screen(l.position).distance(at) < 10.
                    && self.label_allowed(s, l.id)
                    && self.admit_id(s, l.id, true)
            })
        {
            let anchor = buses::lines(s)
                .find(|b| b.entry && b.id == id)
                .and_then(|b| {
                    b.vertices
                        .iter()
                        .min_by(|a, b| {
                            view.screen(**a)
                                .distance_sq(at)
                                .total_cmp(&view.screen(**b).distance_sq(at))
                        })
                        .copied()
                });
            self.pick_object(
                id,
                anchor.unwrap_or_else(|| view.native(at, step)),
                held,
                ui.input(|i| i.modifiers.ctrl),
            );
            if let Some(q) = anchor
                && let Some(g) = &mut self.block_editor.gesture
            {
                g.hotspot_offset = Some(view.screen(q) - at);
            }
            if !held {
                // Consume the pickup click before testing for a placement click.
                self.block_editor.connected = None;
                self.block_editor.conflicts.clear();
                return true;
            }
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
                snippet: None,
                repeat_pickup: false,
                hotspot_offset: None,
                axis: None,
                revision: self.revision,
                action: Action::Move {
                    keep: self.preferences.always_drag ^ ui.input(|i| i.modifiers.ctrl),
                },
                anchor: view.native(at, step),
                rotation: 0,
                mirrored: false,
                alternate_bend: false,
                mouse_drag: true,
                ids: self.selection.ids.clone(),
            });
        }
        if !self.duplicate_current() {
            self.block_editor.cancel();
            self.placement_paused = false;
            self.status = "Duplicate canceled · drawing or selection filter changed".into();
            return true;
        }
        let contact = if self.block_editor.gesture.as_ref().is_some_and(|g| {
            matches!(
                g.action,
                Action::Smart { .. } | Action::Paste | Action::Duplicate { .. }
            )
        }) && let Some(pos) = self.navigation.hover(response)
        {
            self.wire_hotspot(s, view, pos)
        } else {
            None
        };
        let Some(g) = &mut self.block_editor.gesture else {
            return false;
        };
        if !ui.input(|i| i.focused)
            || g.revision != self.revision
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
            self.block_editor.plan = None;
            self.placement_paused = false;
            self.status = "Canceled".into();
            return true;
        }
        let pointer = self
            .placement_paused
            .then(|| view.screen(self.pause_position))
            .or_else(|| {
                self.jump_marker
                    .filter(|(tab, _)| *tab == self.tab)
                    .map(|(_, p)| view.screen(p))
            })
            .or_else(|| response.interact_pointer_pos())
            .or_else(|| self.navigation.hover(response));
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
        if !self.placement_paused && !ui.ctx().text_edit_focused() {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
                g.mouse_drag = false;
                self.pause_position = view.native(pointer, step);
                self.pause_properties();
                return true;
            }
            ui.input(|i| {
                use egui::Key;
                if i.modifiers.ctrl || i.modifiers.command {
                    if matches!(g.action, Action::Move { keep: true }) && i.key_pressed(Key::Space)
                    {
                        g.alternate_bend = !g.alternate_bend;
                    }
                } else if !i.modifiers.alt {
                    if i.key_pressed(Key::Space) {
                        g.rotation = (g.rotation + if i.modifiers.shift { 90 } else { 270 }) % 360;
                    } else if i.key_pressed(Key::X) || i.key_pressed(Key::Y) {
                        g.rotation =
                            ((if i.key_pressed(Key::X) { 360 } else { 540 }) - g.rotation) % 360;
                        g.mirrored = !g.mirrored;
                    }
                }
            });
        }
        let mut destination = view.native(pointer, step);
        if let Some(grab) = g.hotspot_offset {
            let pos = pointer + grab;
            destination = if self.preferences.wiring.electrical {
                schematic_hotspot_radius(
                    s,
                    view,
                    pos,
                    step,
                    Some(g.ids[0]),
                    f32::from(self.preferences.wiring.radius.clamp(1, 64)),
                )
            } else {
                None
            }
            .unwrap_or_else(|| view.native(pos, step));
        }
        if ui.input(|i| i.modifiers.alt) {
            net_labels::lock_axis(&mut destination, g.anchor, &mut g.axis);
        } else {
            g.axis = None;
        }
        if matches!(
            g.action,
            Action::Smart { .. } | Action::Paste | Action::Duplicate { .. }
        ) {
            if let Action::Smart { .. } = g.action
                && let Some(plan) = &self.block_editor.plan
                && let Some(edge) = plan.edge
            {
                if edge < 2 {
                    destination.x = g.anchor.x
                } else {
                    destination.y = g.anchor.y
                }
            } else if !self.placement_paused {
                if let Some(at) = contact {
                    destination = at
                }
                self.block_editor.contact = Some((destination, contact.is_some()));
            }
        }
        if matches!(
            g.action,
            Action::Smart { .. }
                | Action::Paste
                | Action::Duplicate { .. }
                | Action::Snippet { .. }
        ) && !self.placement_paused
        {
            response
                .clone()
                .on_hover_cursor(egui::CursorIcon::Crosshair);
            self.block_editor.duplicate_cursor = Some(destination);
        }
        let t = Transform {
            anchor: g.anchor,
            destination,
            rotation: g.rotation,
        };
        let mut pose = OrientedTransform {
            transform: t,
            mirrored: g.mirrored,
            alternate_bend: g.alternate_bend && matches!(g.action, Action::Move { keep: true }),
        };
        if g.hotspot_offset.is_some()
            && matches!(g.action, Action::Move { keep: true })
            && self.preferences.wiring.electrical
        {
            snap_entry(
                s,
                view,
                g.ids[0],
                &mut pose,
                f32::from(self.preferences.wiring.radius.clamp(1, 64)),
            );
        }
        let t = pose.transform;
        let finished = !self.placement_paused
            && !ui.ctx().text_edit_focused()
            && !egui::Popup::is_any_open(ui.ctx())
            && if g.mouse_drag {
                response.drag_stopped_by(egui::PointerButton::Primary)
            } else {
                response.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter))
            };
        let translation = if !pose.mirrored
            && !pose.alternate_bend
            && matches!(g.action, Action::Move { keep: true })
        {
            Translation::new(&g.ids, t)
        } else {
            None
        };
        let preview = match g.action {
            Action::Smart { sheet } => {
                let Some(plan) = &self.block_editor.plan else {
                    return true;
                };
                if self.documents.hierarchy.compiled.is_some()
                    || s.schematic.sheets.first().is_none_or(|p| p.id != sheet)
                {
                    self.block_editor.cancel();
                    self.status = "Destination changed · paste canceled".into();
                    return true;
                }
                let document = s.schematic.id;
                if let Some(full) = &self.documents.full_schematic {
                    s.schematic.clone_from(full)
                }
                let mut set = plan.set.clone();
                let oriented = (|| {
                    if g.mirrored {
                        for b in &mut set.blocks {
                            b.mirror(g.anchor)?
                        }
                        for term in &mut set.terminals {
                            term.position = OrientedTransform {
                                transform: Transform {
                                    destination: g.anchor,
                                    rotation: 0,
                                    ..t
                                },
                                ..pose
                            }
                            .point(term.position)?;
                            if matches!(
                                term.facing,
                                eda_model::schematic::PortFacing::Left
                                    | eda_model::schematic::PortFacing::Right
                            ) {
                                term.facing = term.facing.rotated(180)
                            }
                        }
                    }
                    set.clone().paste(s, sheet, t)
                })();
                if self.documents.full_schematic.is_some() {
                    s.schematic = s.schematic.document(document).expect("active schematic")
                }
                oriented.map(|_| Command::SmartPaste {
                    set: Box::new(set),
                    sheet_id: sheet,
                    transform: t,
                })
            }

            Action::Paste | Action::Duplicate { .. } | Action::Snippet { .. } => {
                let Some(sheet) = s.schematic.sheets.first().map(|x| x.id) else {
                    return true;
                };
                let b = if let Action::Snippet { sheet: target } = g.action {
                    let Some(item) = &g.snippet else {
                        return true;
                    };
                    if sheet != target
                        || self.documents.hierarchy.compiled.is_some()
                        || (finished && item.check().is_err())
                    {
                        self.block_editor.cancel();
                        self.status =
                            "Snippet or target changed · refresh Design Reuse and place again"
                                .into();
                        return true;
                    }
                    &item.block
                } else if let Some((_, b, _)) = &self.block_editor.clipboard {
                    b
                } else {
                    return true;
                };
                let reset = self.preferences.reset_designators_on_paste;
                let mut b = b.clone();
                let oriented = if g.mirrored {
                    b.mirror(g.anchor)
                } else {
                    Ok(())
                };
                oriented.and_then(|()| {
                    preview_paste(
                        s,
                        self.documents.full_schematic.as_ref(),
                        b,
                        sheet,
                        t,
                        reset,
                    )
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
                        pose,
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
                result.map(|_| {
                    if pose.mirrored || pose.alternate_bend {
                        Command::OrientSchematicSelection {
                            object_ids: g.ids.clone(),
                            transform: pose,
                            keep_connections: keep,
                        }
                    } else {
                        Command::RepositionSchematicSelection {
                            object_ids: g.ids.clone(),
                            transform: t,
                            keep_connections: keep,
                        }
                    }
                })
            }
        };
        let wording = match g.action {
            Action::Move { keep: true } => "Drag · connectivity OK",
            Action::Move { keep: false } => "Move selection",
            Action::Paste => "Paste",
            Action::Smart { .. } => "Smart Paste",
            Action::Snippet { .. } => "Place Snippet",
            Action::Duplicate { .. } => "Duplicate",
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
        self.status = if self.placement_paused {
            "Paused · edit Properties, then resume".into()
        } else {
            let bend = if pose.alternate_bend {
                " · alternate bend"
            } else {
                ""
            };
            let mirror = if pose.mirrored { " · mirrored" } else { "" };
            format!("{tip}{bend}{mirror} · {}° · Tab properties", g.rotation)
        };
        if matches!(
            g.action,
            Action::Smart { .. } | Action::Paste | Action::Duplicate { .. }
        ) {
            self.status += &format!(
                " · {}, {} mm · {}",
                selection::width_mm(destination.x),
                selection::width_mm(destination.y),
                if contact.is_some() { "contact" } else { "free" }
            );
            if preview.is_err() {
                return true;
            }
        }
        if finished {
            self.block_editor.plan = None;
            if g.repeat_pickup
                && let Action::Move { keep } = g.action
            {
                self.next_drag_mode = Some(keep);
            }
            let repeat = matches!(g.action, Action::Duplicate { .. })
                .then(|| (g.action, g.rotation, g.mirrored, std::mem::take(&mut g.ids)));
            self.block_editor.gesture = None;
            if let Ok(command) = preview {
                let paste = matches!(
                    &command,
                    Command::SmartPaste { .. } | Command::PasteSchematicSelection { .. }
                );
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
                    && let Some(state) = &self.state
                {
                    self.block_editor.previous =
                        Some((rev, t.after_cleanup(&prior, &state.schematic), prior));
                }
                if paste && let Some(state) = &self.state {
                    let mut ids: Vec<_> = sheet_ids(&state.schematic)
                        .difference(&old)
                        .copied()
                        .collect();
                    ids.sort_unstable();
                    self.selection.replace(None);
                    self.selection.ids = ids;
                    if let Some((action, rotation, mirrored, sources)) = repeat {
                        self.begin_block(action);
                        if let Some(g) = &mut self.block_editor.gesture {
                            g.ids = sources;
                            g.rotation = rotation;
                            g.mirrored = mirrored;
                        }
                    }
                }
            }
        }
        true
    }
}
fn selection_delta([x, y]: &[String; 2], mils: bool) -> Option<Point> {
    let delta = Point::new(schematic_length(x, mils)?, schematic_length(y, mils)?);
    (delta != Point::default()).then_some(delta)
}

#[test]
fn selection_offset_units_and_bounds() {
    let delta = |x: &str, y: &str, mils| selection_delta(&[x.into(), y.into()], mils);
    assert_eq!(
        delta("2.54 mm", "-5mil", true),
        Some(Point::new(1_000_000, -50_000))
    );
    assert_eq!(
        delta("100", "-0.127mm", true),
        delta("2.54", "-5 MIL", false)
    );
    for bad in ["0", "1cm", "1e5", "9223372036854775808"] {
        assert!(delta(bad, "0", false).is_none());
    }
}

fn sheet_ids(s: &eda_model::Schematic) -> HashSet<Id> {
    s.components
        .iter()
        .map(|x| x.id)
        .chain(s.sheets.iter().flat_map(|p| &p.buses).map(|b| b.id))
        .chain(s.sheets.iter().flat_map(|p| &p.directives).map(|d| d.id))
        .chain(s.sheets.iter().flat_map(|p| &p.masks).map(|m| m.id))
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

mod snippets;
pub(super) use snippets::Snippets;

#[cfg(test)]
use super::hierarchy::controller::bus as bus_fixture;

#[test]
fn bus_entry_snap_uses_transformed_trunk_tip_for_both_pickups() {
    let s = bus_fixture::local();
    let page = &s.schematic.sheets[0];
    let entry = &page.buses[6];
    let view = View {
        pcb_origin: None,
        rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(1200.)),
        camera: Camera {
            scale: 25.,
            vertical: 1.,
            center: Vec2::ZERO,
        },
    };
    let tip = entry.vertices[0];
    for &anchor in &entry.vertices {
        for (mirrored, rotation, alternate_bend) in [
            (false, 0, false),
            (false, 0, true),
            (true, 0, false),
            (true, 180, false),
        ] {
            let mut pose = OrientedTransform {
                transform: Transform {
                    anchor,
                    destination: anchor,
                    rotation,
                },
                mirrored,
                alternate_bend,
            };
            let rotated = pose.point(tip).unwrap();
            let end = Point::new(
                anchor.x + tip.x - rotated.x,
                anchor.y + tip.y - rotated.y + grid_native_step(0.5) * 3,
            );
            pose.transform.destination = view.native(view.screen(end), 0.5);
            snap_entry(&s, &view, entry.id, &mut pose, 12.);
            let at = pose.point(tip).unwrap();
            assert_eq!(at.x, tip.x);
            assert!(eda_engine::bus::hit(&page.buses[0], at));
            assert_eq!(pose.alternate_bend, alternate_bend);
            if !mirrored {
                let mut trial = s.clone();
                eda_engine::schematic_selection::preview_with_options(
                    &mut trial,
                    &[entry.id],
                    pose,
                    true,
                    true,
                    &mut HashSet::new(),
                )
                .unwrap();
                assert!(eda_engine::checks::erc(&trial).is_empty());
            }
        }
    }
}

#[test]
fn bus_trace_maps_repeated_channels_and_follows_document_switches() {
    let mut s = bus_fixture::build();
    let parent = &s.schematic.sheets[0];
    let child = &s.schematic.sheets[1];
    let parent_id = parent.id;
    let child_id = child.id;
    let tab = Tab::Child(child.file.unwrap().0);
    let trunk = parent.buses[0].id;
    let other = child.buses[0].id;
    let member = s.schematic.wires[4].id;
    let mut e = eda_engine::Engine::new(s);
    let second = e
        .execute(
            e.revision(),
            Command::PlaceSheetInstance {
                parent: parent_id,
                child: child_id,
                name: "Copy".into(),
                position: coordinate(Point::new(60_000_000, 60_000_000)),
            },
        )
        .unwrap()
        .changed_object_ids[0];
    s = e.snapshot().clone();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Signals.edaproj");
    eda_format::project_io::save_all(&file, &s).unwrap();
    let host = Host::start(&file, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&file).unwrap(), Some(host));
    app.preferences = Default::default();
    app.select_tab(Tab::Schematic);
    app.navigate_wire(&s, trunk);
    assert!(app.selection.ids.contains(&trunk));
    app.select_tab(tab);
    assert!(app.selection.ids.contains(&other));
    assert!(app.selection.ids.contains(&member));
    app.documents.hierarchy.compiled = Some(second);
    app.show_trace();
    assert!(app.selection.ids.is_empty());
    app.navigate_wire(&s, other);
    assert!(app.selection.ids.contains(&other));
    assert!(app.selection.ids.contains(&member));
    app.select_tab(Tab::Schematic);
    assert!(!app.selection.ids.contains(&trunk));
    app.release_trace(false);
    assert!(app.selection.ids.is_empty());
}

#[test]
fn duplicate_rechecks_whole_source_without_overwriting_clipboard_on_failure() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    let state = eda_engine::fixture::power_io();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    let ctx = egui::Context::default();
    let wire = &state.schematic.wires[0];
    let part = &state.schematic.components[0];
    app.preferences.clipboard_reference = true;
    app.selection.replace(Some(part.id));
    app.capture_selection(&ctx, Capture::Duplicate, None);
    let gesture = app.block_editor.gesture.as_ref().unwrap();
    assert_eq!(gesture.anchor, part.position);
    assert!(app.duplicate_current());
    app.sch_filter.components = false;
    assert!(!app.duplicate_current());
    app.sch_filter.components = true;
    app.revision.as_mut().unwrap().sequence += 1;
    assert!(!app.duplicate_current());
    app.block_editor.cancel();
    app.selection.replace(Some(wire.id));
    app.selection.segments.push(eda_engine::wire_edit::Span {
        wire: wire.id,
        edge: 0,
        a: wire.vertices[0],
        b: wire.vertices[1],
    });
    app.capture_selection(&ctx, Capture::Duplicate, None);
    assert!(!app.block_editor.busy());
    app.selection.segments.clear();
    app.selection.narrowed = Some(selection::Narrowed {
        original: vec![part.id, wire.id],
        subset: vec![wire.id],
        ..Default::default()
    });
    app.capture_selection(&ctx, Capture::Duplicate, None);
    assert!(!app.block_editor.busy());
    app.selection.narrowed = None;
    app.selection.ids.push(Id::new_v4());
    app.capture_selection(&ctx, Capture::Duplicate, None);
    assert!(!app.block_editor.busy());
    assert_eq!(
        app.block_editor.clipboard.as_ref().unwrap().1.components[0].id,
        part.id
    );
}

#[test]
fn revision_change_drops_partial_owners_before_duplicate_or_delete() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    let state = eda_engine::fixture::power_io();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    let ctx = egui::Context::default();
    let wire = state
        .schematic
        .wires
        .iter()
        .find(|w| w.vertices.len() > 2)
        .unwrap();
    let part = state.schematic.components[0].id;
    let sheet = &state.schematic.sheets[0];
    for kind in 0..3 {
        app.selection.replace(Some(wire.id));
        match kind {
            0 => app.selection.segments.push(eda_engine::wire_edit::Span {
                wire: wire.id,
                edge: 0,
                a: wire.vertices[0],
                b: wire.vertices[1],
            }),
            1 => {
                app.selection.replace(Some(part));
                app.selection
                    .captions
                    .insert((part, captions::CaptionField::Designator));
            }
            _ => {
                app.selection.narrowed = Some(selection::Narrowed {
                    original: vec![part, wire.id],
                    subset: vec![wire.id],
                    ..Default::default()
                })
            }
        }
        let response = app
            .client
            .execute(
                app.revision.unwrap(),
                Command::SetSchematicGrid {
                    sheet_id: sheet.id,
                    snap_grid_native: sheet.snap_grid_native,
                    visible_grid: if kind == 1 {
                        sheet.visible_grid
                    } else {
                        !sheet.visible_grid
                    },
                },
            )
            .unwrap();
        assert!(response.error_code.is_none());
        app.refresh();
        assert!(
            app.status.contains("Partial selection cleared"),
            "{}",
            app.status
        );
        assert!(app.selection.ids.is_empty());
        app.capture_selection(&ctx, Capture::Duplicate, None);
        assert!(!app.block_editor.busy());
        ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Delete,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| app.editor_keys(ui),
        )
        .textures_delta
        .clear();
        assert_eq!(app.revision, Some(response.project_revision));
        assert_eq!(
            app.state.as_ref().unwrap().schematic.wires,
            state.schematic.wires
        );
    }
}

#[test]
fn hierarchical_paste_validates_full_project_and_previews_only_active_file() {
    let state = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    let root = &app.state.as_ref().unwrap().schematic;
    let entry = root.sheets[0].symbols[0].entries[0].id;
    app.selection.ids = vec![root.components[0].id, entry];
    assert!(app.clipboard_block().is_none());
    assert!(app.status.contains("sheet entries"), "{}", app.status);
    app.selection.replace(None);
    let child = state
        .schematic
        .sheets
        .iter()
        .find_map(|s| s.file)
        .unwrap()
        .0;
    for (tab, name) in [(Tab::Schematic, "TP3"), (Tab::Child(child), "U2")] {
        app.select_tab(tab);
        let original = &app.state.as_ref().unwrap().schematic;
        let part = original
            .components
            .iter()
            .find(|c| c.designator == name)
            .unwrap();
        let sheet = part.sheet_id;
        let anchor = part.position;
        let block = Block::capture(app.state.as_ref().unwrap(), &[part.id]).unwrap();
        let count = original.components.len();
        for i in 1..=2 {
            let mut preview = app.state.clone().unwrap();
            let transform = Transform {
                anchor,
                destination: Point::new(i * 10_000_000, 10_000_000),
                rotation: 90,
            };
            let command = preview_paste(
                &mut preview,
                app.documents.full_schematic.as_ref(),
                block.clone(),
                sheet,
                transform,
                true,
            )
            .unwrap();
            assert_eq!(preview.schematic.sheets.len(), 1);
            assert_eq!(preview.schematic.components.len(), count + i as usize);
            assert!(app.execute_result(command), "{}", app.status);
            assert_eq!(
                app.state.as_ref().unwrap().schematic.components.len(),
                count + i as usize
            );
        }
    }
}
