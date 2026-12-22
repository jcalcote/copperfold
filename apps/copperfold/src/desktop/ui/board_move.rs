use super::*;
use eda_engine::placement::Action;
use eda_model::BoardComponent;

#[derive(Default)]
pub(super) struct Pickup {
    pub center: bool,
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
        self.pcb_ui.pickup.choose = false;
        self.selection.replace(Some(c.id));
        self.preview_rotation = c.rotation;
        self.preview_mirrored = c.bottom;
        self.pcb_ui.pickup.anchor = None;
        self.drag_offset = Point::default();
        self.pcb_ui.pickup.connected = drag && self.connected_tracks;
        self.pcb_ui.pickup.lines = 0;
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
            ["Hidden", "Breaks", "Pad To Pad"][pick.lines]
        );
    }
    pub(super) fn assist_action(&self, id: Id, position: Point) -> Action {
        Action::Place {
            id,
            position,
            rotation: self.preview_rotation,
            bottom: self.preview_mirrored,
            push: self.pcb_ui.pickup.collision == 1,
        }
    }
    pub(super) fn assist_position(&self, ui: &egui::Ui, mut dest: Point) -> Point {
        let Some(s) = &self.state else {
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
            moving.rotation = self.preview_rotation;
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
