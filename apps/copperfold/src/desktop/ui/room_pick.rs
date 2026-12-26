//! Transient PCB picks and room edits. Only engine commands touch the project.
use super::*;
use eda_engine::{
    geometry,
    placement::{self, Action},
};
use eda_model::placement::Room;
use egui::Key;
use layout_tools::Mode;

pub(super) struct Pick {
    revision: Option<eda_model::ProjectRevision>,
    stage: Stage,
}
impl Pick {
    pub(super) fn carrying(&self) -> bool {
        matches!(self.stage, Stage::Carry { .. })
    }
}
#[derive(Clone, Copy)]
pub(super) enum Stage {
    Move,
    Unroute,
    Copy(Option<usize>),
    Fanout(bool),
    Carry {
        index: usize,
        origin: Point,
        angle: u16,
        drag: bool,
        handle: Handle,
    },
}
#[derive(Clone, Copy)]
pub(super) enum Handle {
    Body,
    Vertex(usize),
    Edge(usize),
}
pub(super) fn hit(rooms: &[Room], v: &View, at: Pos2) -> Option<(usize, Handle)> {
    for (i, r) in rooms.iter().enumerate() {
        if let Some(j) = r
            .outline
            .iter()
            .position(|&a| v.screen(a).distance(at) < 7.)
        {
            return Some((i, Handle::Vertex(j)));
        }
        if let Some(j) = polygons::edge(&r.outline, v, at) {
            return Some((i, Handle::Edge(j)));
        }
    }
    rooms
        .iter()
        .position(|r| {
            geometry::inside_polygon(
                v.native(at, 0.).into(),
                &r.outline
                    .iter()
                    .copied()
                    .map(Into::into)
                    .collect::<Vec<_>>(),
            )
        })
        .map(|i| (i, Handle::Body))
}

fn unambiguous(rooms: &[Room], v: &View, at: Pos2) -> Result<usize, &'static str> {
    let mut hits = rooms
        .iter()
        .enumerate()
        .filter(|(_, room)| hit(std::slice::from_ref(*room), v, at).is_some());
    let (index, _) = hits.next().ok_or("No room here · retry or Esc")?;
    if hits.next().is_some() {
        return Err("Overlapping rooms · pick a unique area or edge");
    }
    Ok(index)
}
impl DesktopApp {
    pub(super) fn start_pick(&mut self, stage: Stage) {
        self.reset_editor_interaction();
        self.room_pick = Some(Pick {
            revision: self.revision,
            stage,
        });
        self.status=match stage{
            Stage::Unroute=>"Un-Route Room · pick a room · click or Enter · Esc cancels",
            Stage::Move=>"Pick room to move · click or Enter · Esc cancels",
            Stage::Copy(None)=>"Copy Room Formats · pick source room · click or Enter · Esc cancels",
            Stage::Copy(Some(_))=>"Pick destination room · click or Enter · Esc cancels",
            Stage::Fanout(true)=>"Pick an assigned surface pad · Esc cancels",
            Stage::Fanout(false)=>"Pick a component to fan out · Esc cancels",
            Stage::Carry{handle:Handle::Body,..}=>"Move Room · Space / Shift+Space rotate · Shift pad axes · Ctrl edges · click or Enter · Esc cancels",
            Stage::Carry{..}=>"Drag handle · release to apply · Esc cancels",
        }.into();
    }
    pub(super) fn room_context(&mut self, ui: &mut egui::Ui, s: &ProjectState, v: &View) {
        let Some(at) = self.selection.wire_context else {
            return;
        };
        let Some((index, _)) = hit(&s.pcb.board.placement.rooms, v, at) else {
            return;
        };
        ui.menu_button("Room Actions", |ui| {
            if ui.button("Unroute Room").clicked() {
                self.reset_editor_interaction();
                match unambiguous(&s.pcb.board.placement.rooms, v, at) {
                    Ok(i) => self.request_room_unroute(&s.pcb.board.placement.rooms[i].name),
                    Err(message) => self.status = message.into(),
                }
                ui.close();
            }
            if ui.button("Auto Route Room").clicked() {
                self.batch_room(s.pcb.board.placement.rooms[index].name.clone());
                ui.close();
            }
            if ui.button("Move Room").clicked() {
                self.start_pick(Stage::Carry {
                    index,
                    origin: v.native(at, self.grid),
                    angle: 0,
                    drag: false,
                    handle: Handle::Body,
                });
                ui.close()
            }
            if ui.button("Properties…").clicked() {
                self.picked_layout(Mode::Rooms, index, 0);
                ui.close()
            }
        });
    }
    pub(super) fn room_canvas(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        p: &egui::Painter,
        v: &View,
        s: &ProjectState,
    ) -> bool {
        let rooms = &s.pcb.board.placement.rooms;
        let key = |k| ui.input(|i| i.key_pressed(k));
        let mods = ui.input(|i| i.modifiers);
        let drag = r.drag_started_by(egui::PointerButton::Primary);
        let cursor = self
            .navigation
            .hover(r)
            .or_else(|| r.interact_pointer_pos());
        if self.room_pick.is_none() {
            if rooms.is_empty()
                || self.dragging
                || self.layout_tools.is_some()
                || self.pcb_ui.click_to_place
            {
                return false;
            }
            let Some(at) = (if drag {
                ui.input(|i| i.pointer.press_origin())
            } else {
                cursor
            }) else {
                return false;
            };
            let Some((index, handle)) = hit(rooms, v, at) else {
                return false;
            };
            if !self.admit("Room", false)
                || matches!(handle, Handle::Body) && !self.primary_candidates(s, v, at).is_empty()
            {
                return false;
            }
            let room = &rooms[index];
            for &a in &room.outline {
                p.circle_filled(v.screen(a), 4., Color32::LIGHT_BLUE);
            }
            if r.double_clicked() {
                self.picked_layout(Mode::Rooms, index, 0);
                return false;
            }
            if drag {
                self.start_pick(Stage::Carry {
                    index,
                    origin: v.native(at, self.grid),
                    angle: 0,
                    drag: true,
                    handle,
                });
            } else {
                let mut plan = s.pcb.board.placement.clone();
                let outline = &mut plan.rooms[index].outline;
                match handle {
                    Handle::Edge(j) if mods.ctrl && r.clicked() => {
                        outline.insert(j + 1, v.native(at, self.grid))
                    }
                    Handle::Vertex(j)
                        if self.selection.ids.is_empty()
                            && key(Key::Delete)
                            && !ui.ctx().egui_wants_keyboard_input() =>
                    {
                        outline.remove(j);
                    }
                    _ => return false,
                }
                self.execute_result(Command::BoardTools {
                    spec: Action::Configure { plan },
                });
                draw_pcb_components(p, s, v, &self.selection, self.pcb_options());
                return true;
            }
        }
        draw_pcb_components(p, s, v, &self.selection, self.pcb_options());
        let Some(mut pick) = self.room_pick.take() else {
            return true;
        };
        if self.revision != pick.revision || key(Key::Escape) || r.secondary_clicked() {
            self.status = if self.revision != pick.revision {
                "Layout changed · retry"
            } else {
                "Cancelled"
            }
            .into();
            return true;
        }
        let Some(at) = cursor else {
            if !r.drag_stopped() {
                self.room_pick = Some(pick);
            }
            return true;
        };
        let confirm = r.clicked() || key(Key::Enter);
        let mut point = v.native(at, self.grid);
        match pick.stage {
            Stage::Unroute => {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                match unambiguous(rooms, v, at) {
                    Ok(i) => {
                        paint_outline(p, v, &rooms[i], Color32::GOLD);
                        self.status = format!(
                            "Un-Route Room · {} · click or Enter · Esc cancels",
                            rooms[i].name
                        );
                        if confirm {
                            self.request_room_unroute(&rooms[i].name);
                            return true;
                        }
                    }
                    Err(message) if confirm => self.status = message.into(),
                    Err(_) if !self.status.contains("retry") => {
                        self.status =
                            "Un-Route Room · pick a room · click or Enter · Esc cancels".into()
                    }
                    Err(_) => {}
                }
            }
            Stage::Move | Stage::Copy(_) => {
                if let Some((index, _)) = hit(rooms, v, at) {
                    paint_outline(p, v, &rooms[index], Color32::GOLD);
                    if confirm {
                        match pick.stage {
                            Stage::Copy(None) => self.start_pick(Stage::Copy(Some(index))),
                            Stage::Copy(Some(from)) => self.picked_layout(Mode::Copy, from, index),
                            _ => self.start_pick(Stage::Carry {
                                index,
                                origin: point,
                                angle: 0,
                                drag: false,
                                handle: Handle::Body,
                            }),
                        }
                        return true;
                    }
                }
            }
            Stage::Fanout(pad) if confirm => {
                if pad {
                    if let Some(d) = self.pick_candidates(s, v, at).iter().find_map(|(id, _)| {
                        s.pcb
                            .pads
                            .iter()
                            .find(|d| d.id == *id && d.net_id.is_some())
                    }) {
                        self.picked_fanout(d.component_id, Some(d.id));
                        return true;
                    }
                } else if let Some(id) = self.component_at(s, v, at) {
                    self.picked_fanout(id, None);
                    return true;
                }
                self.status = "No matching target · retry or Esc".into()
            }
            Stage::Fanout(_) => (),
            Stage::Carry {
                index,
                origin,
                mut angle,
                drag,
                handle,
            } => {
                let room = &rooms[index];
                if key(Key::Space) && matches!(handle, Handle::Body) {
                    angle = (angle + if mods.shift { 270 } else { 90 }) % 360;
                    pick.stage = Stage::Carry {
                        index,
                        origin,
                        angle,
                        drag,
                        handle,
                    };
                }
                if matches!(handle, Handle::Body) && (mods.shift || mods.ctrl) {
                    guide(s, v, p, room, origin, angle, &mut point, mods.ctrl);
                }
                let delta = Point::new(point.x - origin.x, point.y - origin.y);
                let action = match handle {
                    Handle::Body => Action::Transform {
                        members: room.members.clone(),
                        origin,
                        delta,
                        rotation: angle.into(),
                        flip: false,
                        room: Some(room.name.clone()),
                    },
                    _ => {
                        let mut plan = s.pcb.board.placement.clone();
                        let outline = &mut plan.rooms[index].outline;
                        match handle {
                            Handle::Vertex(j) => outline[j] = point,
                            Handle::Edge(j) => {
                                let k = (j + 1) % outline.len();
                                let dx = (outline[k].x - outline[j].x) as f64;
                                let dy = (outline[k].y - outline[j].y) as f64;
                                let f = (dx * delta.y as f64 - dy * delta.x as f64)
                                    / (dx * dx + dy * dy);
                                for i in [j, k] {
                                    outline[i].x -= (f * dy).round() as i64;
                                    outline[i].y += (f * dx).round() as i64;
                                }
                            }
                            Handle::Body => unreachable!(),
                        }
                        Action::Configure { plan }
                    }
                };
                let finish = if drag { r.drag_stopped() } else { confirm };
                match placement::preview(s, &action) {
                    Ok(next) => {
                        paint_outline(p, v, &next.pcb.board.placement.rooms[index], Color32::GOLD);
                        if matches!(handle, Handle::Body) {
                            for id in &room.members {
                                p.add(egui::Shape::closed_line(
                                    placement::enclose(&next, &[*id], 0)
                                        .into_iter()
                                        .map(|q| v.screen(q))
                                        .collect(),
                                    Stroke::new(1., Color32::GOLD),
                                ));
                            }
                            for (a, b) in s
                                .pcb
                                .tracks
                                .iter()
                                .zip(&next.pcb.tracks)
                                .filter(|(a, b)| a != b)
                            {
                                p.add(egui::Shape::line(
                                    b.vertices.iter().map(|&q| v.screen(q)).collect(),
                                    Stroke::new(
                                        (a.width as f32 * v.camera.scale / NATIVE_PER_MM).max(1.),
                                        Color32::GOLD,
                                    ),
                                ));
                            }
                        }
                        if finish {
                            if next.pcb != s.pcb
                                && self.execute_result(Command::BoardTools { spec: action })
                            {
                                self.status = "Room updated · Ctrl+Z to undo".into()
                            }
                            return true;
                        }
                    }
                    Err(err) => {
                        self.status = err.to_string();
                        p.text(
                            at + Vec2::splat(10.),
                            egui::Align2::LEFT_TOP,
                            &self.status,
                            egui::FontId::proportional(12.),
                            Color32::LIGHT_RED,
                        );
                        if finish && drag {
                            return true;
                        }
                    }
                }
            }
        }
        self.room_pick = Some(pick);
        true
    }
}
fn paint_outline(p: &egui::Painter, v: &View, r: &Room, color: Color32) {
    p.add(egui::Shape::closed_line(
        r.outline.iter().map(|&a| v.screen(a)).collect(),
        Stroke::new(2., color),
    ));
}
#[allow(clippy::too_many_arguments)]
fn guide(
    s: &ProjectState,
    v: &View,
    p: &egui::Painter,
    r: &Room,
    origin: Point,
    angle: u16,
    point: &mut Point,
    edges: bool,
) {
    let mut moving = vec![];
    let mut fixed = vec![];
    if edges {
        moving.clone_from(&r.outline);
        for other in &s.pcb.board.placement.rooms {
            if other.name != r.name {
                fixed.extend_from_slice(&other.outline)
            }
        }
        for c in &s.pcb.components {
            if !r.members.contains(&c.id) {
                fixed.extend(placement::enclose(s, &[c.id], 0))
            }
        }
    } else {
        for land in geometry::lands(s) {
            if let Some(pad) = s.pcb.pads.iter().find(|pad| pad.id == land.object_id) {
                if r.members.contains(&pad.component_id) {
                    moving.push(land.anchor())
                } else {
                    fixed.push(land.anchor())
                }
            }
        }
    }
    let limit = (9. * NATIVE_PER_MM / v.camera.scale) as i64;
    let mut best = [None, None];
    for a in moving {
        let rel = geometry::rotate(Point::new(a.x - origin.x, a.y - origin.y), angle, false);
        for b in &fixed {
            for (axis, d) in [b.x - point.x - rel.x, b.y - point.y - rel.y]
                .into_iter()
                .enumerate()
            {
                if d.abs() <= limit
                    && best[axis].is_none_or(|(old, _): (i64, Point)| d.abs() < old.abs())
                {
                    best[axis] = Some((d, *b))
                }
            }
        }
    }
    let stroke = Stroke::new(1., Color32::LIGHT_GREEN);
    if let Some((dx, b)) = best[0] {
        point.x += dx;
        p.vline(v.screen(b).x, v.rect.y_range(), stroke);
    }
    if let Some((dy, b)) = best[1] {
        point.y += dy;
        p.hline(v.rect.x_range(), v.screen(b).y, stroke);
    }
}
