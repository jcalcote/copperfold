use super::*;
use eda_engine::placement::Action;
use eda_model::BoardComponent;

#[derive(Default)]
pub(super) struct Pickup {
    pub sequence: Option<Sequence>,
    pub center: bool,
    pub rotate: Option<Rotate>,
    pub draft: Option<(Id, Angle, String)>,
    pub rotation: eda_model::Angle,
    pub local: Point,
    pub command: Option<bool>,
    pub choose: bool,
    pub cursor_to_part: bool,
    pub anchor: Option<(Pos2, Point)>,
    pub connected: bool,
    pub collision: usize,
    pub lines: usize,
    pub all_lines: bool,
    pub connection: Option<(bool, bool)>,
}
impl DesktopApp {
    pub(super) fn move_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Rotate Selection…").clicked() {
            self.start_rotate();
            ui.close();
        }
        if ui.button("Move").clicked() {
            self.reset_editor_interaction();
            self.primitive.detached = true;
            self.status =
                "Move · pick free pad or drawing, then click destination · leaves routes in place"
                    .into();
            ui.close();
        }
        for (label, drag) in [("Move Component", false), ("Drag Component", true)] {
            if ui.button(label).clicked() {
                self.reset_editor_interaction();
                self.pcb_ui.pickup.command = Some(drag);
                self.status = "Click a component or empty space to choose · Esc cancels".into();
                ui.close();
            }
        }
    }
    pub(super) fn pickup_part(&mut self, c: &BoardComponent, drag: bool) {
        self.pcb_ui.pickup.command = None;
        if self.state.as_ref().is_some_and(|s| locked(s, c.id)) {
            self.status = "Unlock the component before moving".into();
            return;
        }
        self.pcb_ui.pickup.local = Point::default();
        self.pcb_ui.pickup.draft = None;
        self.pcb_ui.pickup.choose = false;
        self.selection.replace(Some(c.id));
        self.pcb_ui.pickup.rotation = c.rotation;
        self.preview_mirrored = c.bottom;
        self.pcb_ui.pickup.anchor = None;
        self.drag_offset = Point::default();
        self.pcb_ui.pickup.connected = drag && self.connected_tracks;

        self.dragging = true;
        self.pcb_ui.click_to_place = true;
    }
    pub(super) fn choose_part(&mut self, ctx: &egui::Context) {
        if !self.pcb_ui.pickup.choose {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        let mut cursor = self.pcb_ui.pickup.cursor_to_part;
        let mut selected = None;
        let modal = crate::desktop::surface::dialog(ctx, "choose_part").show(ctx, |ui| {
            ui.heading(
                if self.pcb_ui.pickup.connection.is_some_and(|(_, part)| !part) {
                    "Choose Net"
                } else {
                    "Choose Component"
                },
            );
            if self.pcb_ui.pickup.connection.is_none() {
                ui.checkbox(&mut cursor, "Move cursor to component");
            }
            egui::ScrollArea::vertical()
                .max_height(380.)
                .show(ui, |ui| {
                    if self.pcb_ui.pickup.connection.is_some_and(|(_, part)| !part) {
                        for net in &state.pcb.nets {
                            if ui.button(&net.name).clicked() {
                                selected = Some(net.id);
                            }
                        }
                    } else {
                        for c in &state.pcb.components {
                            if self.pick_layer(if c.bottom {
                                Layer::BottomCopper
                            } else {
                                Layer::TopCopper
                            }) && self.allows(c.id)
                                && ui.button(&c.designator).clicked()
                            {
                                selected = Some(c.id);
                            }
                        }
                    }
                });
            if ui.button("Cancel").clicked() {
                ui.close();
            }
        });
        self.pcb_ui.pickup.cursor_to_part = cursor;
        if let Some(id) = selected {
            self.pcb_ui.pickup.choose = false;
            if let Some((show, part)) = self.pcb_ui.pickup.connection {
                self.connection_visibility(id, part, show);
            } else if let Some(c) = state.pcb.components.iter().find(|c| c.id == id).cloned() {
                let drag = self.pcb_ui.pickup.command.unwrap_or_default();
                self.pickup_part(&c, drag);
                if self.pcb_ui.pickup.cursor_to_part {
                    self.focused = Some((Tab::Pcb, c.position));
                    self.pcb_ui.pickup.anchor = ctx
                        .input(|i| i.pointer.latest_pos())
                        .map(|p| (p, c.position));
                }
            }
        } else if modal.should_close() {
            self.reset_editor_interaction();
        }
    }
    pub(super) fn connection_visibility(&mut self, id: Id, part: bool, show: bool) {
        let Some(s) = &self.state else {
            return;
        };
        let mut ids = HashSet::new();
        if part {
            ids.extend(
                s.pcb
                    .pads
                    .iter()
                    .filter(|p| p.component_id == id)
                    .filter_map(|p| p.net_id),
            );
        } else {
            ids.insert(id);
        }
        if show {
            self.view_connections = true;
            self.hidden_connections.retain(|i| !ids.contains(i));
        } else {
            self.hidden_connections.extend(ids);
        }
    }
    pub(super) fn pickup_canvas(&mut self, r: &egui::Response, s: &ProjectState, v: &View) -> bool {
        if self.pcb_ui.pickup.command.is_none() && self.pcb_ui.pickup.connection.is_none() {
            return false;
        }
        if r.secondary_clicked() {
            self.reset_editor_interaction();
            return true;
        }
        if r.clicked()
            && let Some(pos) = r.hover_pos()
        {
            let c = self.component_hits(s, v, pos).first().copied();
            if let Some((show, part)) = self.pcb_ui.pickup.connection {
                let id = if part {
                    c.map(|c| c.id)
                } else {
                    self.pick_candidates(s, v, pos).iter().find_map(|(id, _)| {
                        s.pcb
                            .nets
                            .iter()
                            .find(|n| {
                                n.member_pad_ids.contains(id)
                                    || s.pcb.tracks.iter().any(|t| t.id == *id && t.net_id == n.id)
                                    || s.pcb.vias.iter().any(|t| t.id == *id && t.net_id == n.id)
                            })
                            .map(|n| n.id)
                    })
                };
                if let Some(id) = id {
                    self.connection_visibility(id, part, show);
                } else {
                    self.pcb_ui.pickup.choose = true;
                }
            } else if let Some(c) = c {
                self.pickup_part(c, self.pcb_ui.pickup.command.unwrap());
                self.set_pickup_anchor(c, s, v, pos);
            } else {
                self.pcb_ui.pickup.choose = true;
            }
        }
        true
    }
    pub(super) fn pickup_keys(&mut self, ui: &egui::Ui) {
        use egui::Key;
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let key = |k| ui.input(|i| i.key_pressed(k));
        let pick = &mut self.pcb_ui.pickup;
        if key(Key::N) {
            pick.lines = (pick.lines + 1) % 3;
        }
        if let Some(q) = &pick.sequence {
            self.status = q.notice();
            return;
        }
        if !pick.connected && !ui.input(|i| i.modifiers.shift) && key(Key::R) {
            pick.collision = (pick.collision + 1) % 3;
        }
        self.status = format!(
            "{} · Shift+R toggle tracks · N {} · Tab Properties · Esc cancel",
            if pick.connected {
                "Drag Connected Tracks · rotation, flip and push disabled"
            } else {
                ["Move · R Ignore", "Move · R Push", "Move · R Avoid"][pick.collision]
            },
            ["Breaks", "Pad To Pad", "Hidden"][pick.lines]
        );
    }
    pub(super) fn assist_action(&self, id: Id, position: Point) -> Action {
        Action::Place {
            id,
            position,
            rotation: self.pcb_ui.pickup.rotation,
            bottom: self.preview_mirrored,
            push: self.pcb_ui.pickup.collision == 1,
        }
    }
    pub(super) fn assist_position(&self, ui: &egui::Ui, mut dest: Point) -> Point {
        let Some(s) = self
            .pcb_ui
            .pickup
            .sequence
            .as_ref()
            .map(|q| &q.staged)
            .or(self.state.as_ref())
        else {
            return dest;
        };
        let Some(c) = s
            .pcb
            .components
            .iter()
            .find(|c| Some(c.id) == self.selection.single())
        else {
            return dest;
        };
        let m = ui.input(|i| i.modifiers);
        if m.alt {
            if dest.x.abs_diff(c.position.x) > dest.y.abs_diff(c.position.y) {
                dest.y = c.position.y;
            } else {
                dest.x = c.position.x;
            }
        } else if (m.shift || m.ctrl) && !self.pcb_ui.pickup.connected {
            let mut dx = grid_native_step(self.grid);
            let mut dy = dx;
            let landmarks = |c: &BoardComponent| {
                let Some(fp) = s
                    .footprints
                    .footprints
                    .iter()
                    .find(|fp| fp.id == c.footprint_id)
                else {
                    return vec![];
                };
                if m.ctrl {
                    eda_engine::geometry::placed_footprint_corners(
                        c,
                        eda_engine::geometry::footprint_bounds(fp),
                    )
                    .to_vec()
                } else {
                    fp.pads
                        .iter()
                        .map(|p| symbol_world(c.position, p.position, (c.rotation, c.bottom)))
                        .collect()
                }
            };
            let mut moving = c.clone();
            moving.position = dest;
            moving.rotation = self.pcb_ui.pickup.rotation;
            moving.bottom = self.preview_mirrored;
            let points = landmarks(&moving);
            for q in s
                .pcb
                .components
                .iter()
                .filter(|o| o.id != c.id && o.bottom == moving.bottom)
                .flat_map(landmarks)
            {
                for p in &points {
                    if p.x.abs_diff(q.x) < dx.unsigned_abs() {
                        dx = q.x - p.x;
                    }
                    if p.y.abs_diff(q.y) < dy.unsigned_abs() {
                        dy = q.y - p.y;
                    }
                }
            }
            if dx != grid_native_step(self.grid) {
                dest.x += dx;
            }
            if dy != grid_native_step(self.grid) {
                dest.y += dy;
            }
        }
        dest
    }
}

pub(super) fn anchored_cursor(part: Pos2, chooser: Pos2, pointer: Pos2) -> Pos2 {
    part + (pointer - chooser)
}
#[test]
fn chooser_motion_is_relative_to_package() {
    let part = Pos2::new(42., 89.);
    let chooser = Pos2::new(670., 500.);
    assert_eq!(anchored_cursor(part, chooser, chooser), part);
    assert_eq!(
        anchored_cursor(part, chooser, chooser + Vec2::X),
        part + Vec2::X
    );
}

use eda_model::Angle;
pub(super) struct Rotate {
    members: Vec<Id>,
    revision: Option<ProjectRevision>,
    input: String,
    focus: bool,
    delta: Option<Angle>,
}
fn parse_delta(raw: &str) -> Option<Angle> {
    let micro = Angle::parse_micro(&raw.trim().replace('−', "-")).ok()?;
    (micro != 0 && micro % 1000 == 0).then(|| Angle::from_micro(micro))
}
pub(super) fn locked(s: &ProjectState, id: Id) -> bool {
    let plan = &s.pcb.board.placement;
    plan.locked.contains(&id)
        || plan
            .rooms
            .iter()
            .any(|r| r.members_locked && r.members.contains(&id))
}
/// A marquee includes pad and text children in addition to their component.
/// Collapse those children only when their parent was selected independently.
fn rotation_members(s: &ProjectState, ids: &[Id]) -> Option<Vec<Id>> {
    let mut selected: HashSet<_> = ids.iter().copied().collect();
    let members: Vec<_> = s
        .pcb
        .components
        .iter()
        .filter(|c| selected.remove(&c.id))
        .map(|c| c.id)
        .collect();
    if members.is_empty() {
        return None;
    }
    let owners: HashSet<_> = members.iter().copied().collect();
    for pad in &s.pcb.pads {
        if owners.contains(&pad.component_id) {
            selected.remove(&pad.id);
        }
    }
    for text in &s.pcb.board.primitives {
        if text.caption_owner().is_some_and(|id| owners.contains(&id)) {
            selected.remove(&text.id);
        }
    }
    selected.is_empty().then_some(members)
}
impl DesktopApp {
    fn start_rotate(&mut self) {
        let Some(s) = &self.state else { return };
        let Some(members) = rotation_members(s, &self.selection.ids) else {
            self.status =
                "Rotate Selection requires components only. Select one or more components.".into();
            return;
        };
        if members.iter().any(|id| locked(s, *id)) {
            self.status = "Unlock all selected components before rotating".into();
            return;
        }
        self.reset_editor_interaction();
        self.selection.ids = members.clone();
        self.pcb_ui.pickup.rotate = Some(Rotate {
            members,
            revision: self.revision,
            input: String::new(),
            focus: true,
            delta: None,
        });
    }
    pub(super) fn rotation_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.pcb_ui.pickup.rotate else {
            return;
        };
        if d.delta.is_some() {
            return;
        }
        let mut cancel = false;
        let modal = crate::desktop::surface::dialog(ctx, "rotate_selection").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Rotation Angle (Degrees)");
                cancel = ui.small_button("×").on_hover_text("Close").clicked();
            });
            ui.label("Positive rotates counterclockwise");
            let response = ui.add(egui::TextEdit::singleline(&mut d.input).desired_width(196.));
            if std::mem::take(&mut d.focus) {
                response.request_focus()
            }
            let delta = parse_delta(&d.input);
            if delta.is_none() && !d.input.is_empty() {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    "Enter ±0.001° to ±360° in 0.001° steps.",
                );
            }
            ui.horizontal(|ui| {
                if (ui
                    .add_enabled(delta.is_some(), egui::Button::new("OK"))
                    .clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    && delta.is_some()
                {
                    d.delta = delta;
                    response.surrender_focus();
                    self.status = format!("Rotate {}° · click the pivot · Esc cancels", d.input);
                }
                cancel |= ui.button("Cancel").clicked();
            });
        });
        if cancel || modal.should_close() {
            self.pcb_ui.pickup.rotate = None;
            self.status = "Rotation canceled".into();
            ctx.memory_mut(|m| m.stop_text_input());
        }
    }
    pub(super) fn pivot_canvas(
        &mut self,
        r: &egui::Response,
        painter: &egui::Painter,
        v: &View,
        s: &ProjectState,
    ) -> bool {
        let Some(d) = &self.pcb_ui.pickup.rotate else {
            return false;
        };
        let Some(rotation) = d.delta else { return true };
        if self.revision != d.revision || r.secondary_clicked() {
            self.pcb_ui.pickup.rotate = None;
            self.status = "Rotation canceled".into();
            return true;
        }
        if let Some(pos) = r.hover_pos() {
            r.ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            let origin = s
                .pcb
                .components
                .iter()
                .map(|c| c.position)
                .chain(eda_engine::geometry::lands(s).iter().map(|p| p.anchor()))
                .chain(s.pcb.board.outline.iter().copied())
                .chain(s.pcb.vias.iter().map(|v| v.position))
                .chain(s.pcb.tracks.iter().flat_map(|t| t.vertices.iter().copied()))
                .filter(|q| v.screen(*q).distance(pos) < 8.)
                .min_by(|a, b| {
                    v.screen(*a)
                        .distance(pos)
                        .total_cmp(&v.screen(*b).distance(pos))
                })
                .unwrap_or_else(|| v.native(pos, self.grid));
            let at = v.screen(origin);
            for axis in [Vec2::X, Vec2::Y] {
                painter.line_segment(
                    [at - axis * 10., at + axis * 10.],
                    Stroke::new(1.5, Color32::YELLOW),
                );
            }
            connection_hint(painter, v.rect, at, &format!("{}° · Click pivot", d.input));
            if r.clicked() {
                let members = d.members.clone();
                self.pcb_ui.pickup.rotate = None;
                if self.execute_result(Command::BoardTools {
                    spec: Action::Transform {
                        members,
                        origin,
                        delta: Point::default(),
                        rotation,
                        flip: false,
                        room: None,
                    },
                }) {
                    self.status = "Selection rotated · review connectivity and run DRC".into();
                }
            }
        }
        true
    }
    pub(super) fn component_orientation(
        &mut self,
        ui: &mut egui::Ui,
        c: &BoardComponent,
        moving: bool,
    ) {
        let angle = if moving {
            self.pcb_ui.pickup.rotation
        } else {
            c.rotation
        };
        let mut bottom = if moving {
            self.preview_mirrored
        } else {
            c.bottom
        };
        let initial = bottom;
        let rotation_visible = moving || self.property_context.matches("Location Rotation angle");
        let layer_visible = moving
            || self
                .property_context
                .matches("Location Layer side top bottom");
        let draft = &mut self.pcb_ui.pickup.draft;
        if draft
            .as_ref()
            .is_none_or(|(id, a, _)| (*id, *a) != (c.id, angle))
        {
            *draft = Some((c.id, angle, angle.signed().to_string()));
        }
        let text = &mut draft.as_mut().unwrap().2;
        let mut apply = false;
        if rotation_visible {
            ui.horizontal_wrapped(|ui| {
                ui.label("Rotation");
                let r = ui.add(egui::TextEdit::singleline(text).desired_width(96.));
                ui.label("°");
                apply = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    *text = angle.signed().to_string();
                }
            });
        }
        let value = if !rotation_visible {
            Some(angle)
        } else {
            Angle::parse_micro(&text.trim().replace('−', "-"))
                .ok()
                .map(Angle::from_micro)
        };
        if value.is_none() {
            ui.colored_label(
                Color32::LIGHT_RED,
                "Enter −360 to 360° with up to six decimals.",
            );
        }
        if value.is_some_and(|v| v != angle) {
            apply |= ui.button("Apply Rotation").clicked()
        }
        if rotation_visible
            && *text != angle.signed().to_string()
            && ui.button("Cancel Rotation").clicked()
        {
            *text = angle.signed().to_string();
        }
        if layer_visible {
            ui.horizontal_wrapped(|ui| {
                ui.label("Layer");
                egui::ComboBox::from_id_salt("component_layer")
                    .selected_text(if bottom { "Bottom Layer" } else { "Top Layer" })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut bottom, false, "Top Layer");
                        ui.selectable_value(&mut bottom, true, "Bottom Layer");
                    });
            });
        }
        if (apply || initial != bottom)
            && let Some(rotation) = value
        {
            if moving {
                self.preview_mirrored = bottom;
                self.set_move_rotation(rotation)
            } else {
                self.execute(Command::MovePcbComponent {
                    component_id: c.id,
                    position: coordinate(c.position),
                    rotation,
                    bottom,
                })
            }
        }
    }
    pub(super) fn pcb_general(&mut self, ui: &mut egui::Ui, s: &ProjectState, c: &BoardComponent) {
        let plan = &s.pcb.board.placement;
        let mut fixed = plan.locked.contains(&c.id);
        if self.property_context.matches("Location Locked") || locked(s, c.id) {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(&mut fixed, "Locked")
                    .on_hover_text("Lock position, rotation and side together")
                    .changed()
                {
                    let mut plan = plan.clone();
                    if fixed {
                        plan.locked.push(c.id)
                    } else {
                        plan.locked.retain(|id| *id != c.id)
                    }
                    self.execute(Command::BoardTools {
                        spec: Action::Configure { plan },
                    });
                }
            });
        }
        if locked(s, c.id) {
            ui.weak(if fixed {
                "Unlock to edit position, rotation or layer."
            } else {
                "Room members locked. Unlock them in the room first."
            });
        }
        ui.add_enabled_ui(!locked(s, c.id), |ui| {
            if self.property_context.matches("Location X Y mm") {
                self.position_editor(ui, c.id, c.position, c.rotation, c.bottom);
            }
            self.component_orientation(ui, c, false);
        });
    }
    pub(super) fn set_pickup_anchor(
        &mut self,
        c: &BoardComponent,
        s: &ProjectState,
        v: &View,
        pos: Pos2,
    ) {
        let local = if self.smart_component_snap && !self.pcb_ui.pickup.center {
            s.footprints
                .footprints
                .iter()
                .find(|f| f.id == c.footprint_id)
                .and_then(|f| component_pad_pickup(c, f, v, pos))
                .map(|(p, _)| p)
                .unwrap_or_default()
        } else {
            Point::default()
        };
        self.pcb_ui.pickup.local = local;
        self.set_move_rotation(c.rotation);
    }
}

#[test]
fn selection_delta_limits() {
    for a in [
        "",
        "0",
        "-0.0001",
        "0.123456",
        "37.0000000000000001",
        "-360.000000000000001",
        "360.001",
        "NaN",
        "1e999",
    ] {
        assert_eq!(parse_delta(a), None)
    }
    for a in ["-360", "0.001", "-22.5", "359.999"] {
        assert!(parse_delta(a).is_some())
    }
}
#[test]
fn precise_placement_marquee_requires_owner_for_every_pad() {
    let s = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/catalog_power_io/design.edaproj"),
    )
    .unwrap();
    let a = s.pcb.components[0].id;
    let b = s.pcb.components[1].id;
    let pad = s.pcb.pads.iter().find(|p| p.component_id == a).unwrap().id;
    assert_eq!(rotation_members(&s, &[a, pad, b]), Some(vec![a, b]));
    for ids in [vec![pad], vec![b, pad], vec![a, b, pad, Id::new_v4()]] {
        assert!(rotation_members(&s, &ids).is_none())
    }
}

#[test]
fn precise_placement_cancel_clears_pivot_prompt() {
    let mut workspace = pcb_workspace::PcbWorkspace::default();
    workspace.pickup.rotate = Some(Rotate {
        members: vec![Id::new_v4()],
        revision: None,
        input: "12.345".into(),
        focus: false,
        delta: parse_delta("12.345"),
    });
    let mut status = "Rotate 12.345° · click the pivot · Esc cancels".to_owned();
    workspace.clear_gesture(&mut status);
    assert!(workspace.pickup.rotate.is_none());
    assert_eq!(status, "Rotation canceled");
}

use eda_engine::placement::Destination;

pub(super) struct Sequence {
    owner: Id,
    revision: Option<ProjectRevision>,
    order: Vec<Id>,
    done: Vec<Destination>,
    pub staged: ProjectState,
    problem: String,
}
impl Sequence {
    fn part(&self) -> &BoardComponent {
        let id = self.order[self.done.len()];
        self.staged
            .pcb
            .components
            .iter()
            .find(|p| p.id == id)
            .expect("validated order")
    }
    pub fn current(&self, app: &DesktopApp) -> bool {
        app.tab == Tab::Pcb
            && app.dragging
            && app.tool == Tool::Select
            && app.session() == self.owner
            && app.revision == self.revision
            && app.selection.single() == Some(self.part().id)
            && self.order.iter().all(|id| app.allows(*id))
    }
    pub(super) fn notice(&self) -> String {
        format!(
            "Reposition {}/{} · {} · {}Click to place · Space rotate · L flip · Esc cancels all",
            self.done.len() + 1,
            self.order.len(),
            self.part().designator,
            self.problem
        )
    }
}
impl DesktopApp {
    pub(super) fn reposition_selected(&mut self) {
        if self.tab != Tab::Pcb || self.dragging || !self.can_activate() {
            return;
        }
        let before = self.selection.ids.len();
        self.refresh_selection();
        if before != self.selection.ids.len()
            || self.selection.ids.iter().any(|id| !self.allows(*id))
        {
            self.status = "Review filtered or hidden selection before repositioning".into();
            return;
        }
        let Some(s) = &self.state else { return };
        let order: Vec<_> = self
            .selection
            .in_pick_order()
            .into_iter()
            .filter(|&id| s.pcb.components.iter().any(|c| c.id == id))
            .collect();
        if order.is_empty() {
            self.status = "Select PCB components to reposition".into();
            return;
        }
        if order.iter().any(|id| {
            s.pcb
                .components
                .iter()
                .any(|c| c.id == *id && c.pending_gate_swap.is_some())
        }) {
            self.status = "Resolve pending gate swaps before repositioning".into();
            return;
        }
        if order.iter().any(|id| locked(s, *id)) {
            self.status = "Unlock selected components and rooms before repositioning".into();
            return;
        }
        let q = Sequence {
            owner: self.session(),
            revision: self.revision,
            order,
            done: vec![],
            staged: s.clone(),
            problem: String::new(),
        };
        self.documents.cross.clear_linked();
        self.reset_editor_interaction();
        self.pickup_part(q.part(), false);
        self.status = q.notice();
        self.pcb_ui.pickup.sequence = Some(q);
    }
    pub(super) fn cancel_sequence(&mut self) {
        if let Some(q) = self.pcb_ui.pickup.sequence.take() {
            self.reset_editor_interaction();
            if q.owner == self.session() && self.tab == Tab::Pcb {
                self.selection.restore_ids(q.order);
            }
            self.status = "Reposition canceled · no placements applied".into();
        }
    }
    pub(super) fn place_sequence(&mut self, position: Point) {
        let Some(q) = self.pcb_ui.pickup.sequence.as_ref() else {
            return;
        };
        if !q.current(self) {
            self.cancel_sequence();
            return;
        }
        let mut q = self.pcb_ui.pickup.sequence.take().unwrap();
        if !self.targets_allowed(q.order.iter().copied()) {
            self.pcb_ui.pickup.sequence = Some(q);
            self.cancel_sequence();
            self.status = "Reposition canceled · selection eligibility changed".into();
            return;
        }
        let d = Destination {
            id: q.part().id,
            position,
            rotation: self.pcb_ui.pickup.rotation,
            bottom: self.preview_mirrored,
        };
        match eda_engine::placement::preview(
            &q.staged,
            &Action::Place {
                id: d.id,
                position,
                rotation: d.rotation,
                bottom: d.bottom,
                push: false,
            },
        ) {
            Err(e) => q.problem = format!("{e} · "),
            Ok(staged) => {
                q.done.push(d);
                if q.done.len() == q.order.len() {
                    self.dragging = false;
                    self.pcb_ui.click_to_place = false;
                    if self.execute_result(Command::BoardTools {
                        spec: Action::Reposition {
                            destinations: q.done,
                        },
                    }) {
                        self.status = format!("Repositioned {} component(s)", q.order.len());
                    }
                    self.selection.restore_ids(q.order);
                    return;
                }
                q.problem.clear();
                q.staged = staged;
                self.pickup_part(q.part(), false);
            }
        }
        self.status = q.notice();
        self.pcb_ui.pickup.sequence = Some(q);
    }
}
