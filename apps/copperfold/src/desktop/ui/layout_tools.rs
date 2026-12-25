use super::pad_arrays::{mm, offset};
use super::*;
use crate::desktop::surface;
use eda_engine::{
    library::{
        authoring,
        packages::{self, Family, Package},
    },
    placement::{self, Action},
};
use eda_model::{
    Layer,
    placement::{Plan, Room},
};
#[derive(PartialEq, Clone, Copy)]
pub(super) enum Mode {
    Rooms,
    Move,
    Copy,
    Fanout,
    Thermal,
    Lands,
    Shield,
}
use Mode::*;
pub(super) struct Layout {
    revision: Option<eda_model::ProjectRevision>,
    inspected: Option<Id>,
    copy: Option<(Id, usize)>,
    copy_error: Option<String>,
    mode: Mode,
    plan: Plan,
    ids: Vec<Id>,
    room: usize,
    target: usize,
    carry: bool,
    routing: bool,
    flip: bool,
    angle: u16,
    dx: i32,
    dy: i32,
    pads: Vec<Id>,
    track: Option<Id>,
    edge: usize,
    net: Option<Id>,
    offset: u32,
    pitch: u32,
    rows: u8,
    cols: u8,
    layer: Layer,
    horizontal: bool,
    exact_span: bool,
    both: bool,
    run: u32,
    trial: Option<(Action, Result<ProjectState, String>)>,
}
fn tick(ui: &mut egui::Ui, list: &mut Vec<Id>, id: Id, text: &str) {
    let mut checked = list.contains(&id);
    if ui.checkbox(&mut checked, text).changed() {
        if checked {
            list.push(id)
        } else {
            list.retain(|i| *i != id)
        }
    }
}
fn choose(ui: &mut egui::Ui, plan: &Plan, label: &str, i: &mut usize) {
    egui::ComboBox::from_label(label)
        .selected_text(plan.rooms.get(*i).map_or("Choose", |r| &r.name))
        .show_ui(ui, |ui| {
            for (k, r) in plan.rooms.iter().enumerate() {
                ui.selectable_value(i, k, &r.name);
            }
        });
}
fn xy(ui: &mut egui::Ui, p: &mut Point) {
    for v in [&mut p.x, &mut p.y] {
        let mut d = authoring::length(*v);
        if ui
            .add(
                egui::DragValue::new(&mut d)
                    .speed(0.05)
                    .range(-10000.0..=10000.),
            )
            .changed()
        {
            *v = authoring::mm(d)
        }
    }
}
impl Layout {
    fn create(&mut self, s: &ProjectState) {
        self.room = self.plan.rooms.len();
        self.plan.rooms.push(Room {
            locked: false,
            members_locked: false,
            placement_only: false,
            name: (1..)
                .map(|i| format!("Room {i}"))
                .find(|n| self.plan.rooms.iter().all(|r| r.name != *n))
                .unwrap(),
            outline: placement::enclose(s, &self.ids, 2000),
            members: self.ids.clone(),
            max_height_um: 0,
            exclude_others: false,
        });
    }

    fn inspect_stack(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        let mut rows = vec![];
        let mut inspected_hole = false;
        for hole in s
            .pcb
            .board
            .mounting_holes
            .iter()
            .filter(|h| self.ids.contains(&h.id))
        {
            inspected_hole = true;
            ui.push_id(hole.id, |ui| pad_stack::free_hole(ui, hole));
        }
        for c in s.pcb.components.iter().filter(|c| self.ids.contains(&c.id)) {
            let Some(fp) = s
                .footprints
                .footprints
                .iter()
                .find(|f| f.id == c.footprint_id)
            else {
                continue;
            };
            if !fp.holes.is_empty() || !fp.process_windows.is_empty() {
                inspected_hole = true;
                ui.push_id(c.id, |ui| {
                    pad_stack::nonconductive(ui, c, fp);
                    if c.hardware.is_some() {
                        let source = s
                            .schematic
                            .components
                            .iter()
                            .find(|p| p.physical_id() == c.source_component_id);
                        pad_stack::participation(ui, c, source.map(|p| &p.part_options));
                    }
                });
            }
            for (index, p) in fp.pads.iter().enumerate() {
                if let Some(child) = s
                    .pcb
                    .pads
                    .iter()
                    .find(|x| x.component_id == c.id && x.footprint_pad_id == p.id)
                {
                    rows.push((c, fp, index, p, child.id));
                }
            }
        }
        if rows.is_empty() {
            if !inspected_hole {
                ui.label("Select a component or free hole above.");
            }
            return;
        }
        if !rows.iter().any(|r| Some(r.4) == self.inspected) {
            self.inspected = Some(rows[0].4);
        }
        let label = |i: usize| {
            let (c, _, j, p, _) = rows[i];
            format!("{} · Pad {} · #{}", c.designator, p.number, j + 1)
        };
        let mut i = rows
            .iter()
            .position(|r| Some(r.4) == self.inspected)
            .unwrap();
        egui::ComboBox::from_label("Pad Properties")
            .selected_text(label(i))
            .show_ui(ui, |ui| {
                for k in 0..rows.len() {
                    ui.selectable_value(&mut i, k, label(k));
                }
            });
        let (c, fp, index, p, id) = rows[i];
        if self.inspected != Some(id) {
            self.copy_error = None;
        }
        self.inspected = Some(id);
        let locked = self.plan.locked.contains(&c.id);
        let a = p.frame.angle(c.rotation, c.bottom);
        let d = eda_engine::geometry::rotate(p.position, c.rotation, c.bottom);
        ui.strong(format!(
            "{} · {} · {}",
            c.designator,
            fp.name,
            if locked {
                "Placement locked"
            } else {
                "Placement unlocked"
            }
        ));
        ui.label(format!(
            "{} · {} · X {:.5} mm   Y {:.5} mm   Rotation {a:.6}°",
            pad_stack::layer(p, c.bottom),
            if c.bottom { "Bottom" } else { "Top" },
            authoring::length(c.position.x + d.x),
            authoring::length(c.position.y + d.y)
        ));
        let slot = fp.details.slots.iter().find(|slot| slot.pad == p.id);
        ui.strong("Pad Stack");
        if let Some(policy) = &p.custom {
            ui.label(format!(
                "Shape · Custom Shape   /   Zone clearance · {policy:?}"
            ));
            pad_stack::custom::preview(ui, fp, p, c.rotation, c.bottom);
        } else {
            pad_stack::preview(ui, p, slot, c.rotation, c.bottom);
        }
        for (i, r) in fp
            .mask_artwork
            .iter()
            .enumerate()
            .filter(|(_, r)| pad_stack::custom::rectangle(r))
        {
            let a = r.vertices[0];
            let b = r.vertices[2];
            ui.label(format!(
                "{} Solder Mask · Independent rectangle {} · {:.5} × {:.5} mm",
                if c.bottom { "Bottom" } else { "Top" },
                i + 1,
                authoring::length((a.x - b.x).abs()),
                authoring::length((a.y - b.y).abs())
            ));
        }
        if p.custom.is_some() {
            ui.small(format!(
                "Mask bridges · Footprint {} · Board {} · Exclude from BOM {}",
                fp.details.allow_soldermask_bridges,
                s.pcb.board.allow_soldermask_bridges_in_footprints,
                fp.details.exclude_from_bom
            ));
        }
        ui.label(format!(
            "{} · {:?}   {:.5} × {:.5} mm · Local rotation {:.6}°",
            if p.custom.is_some() {
                "Anchor"
            } else {
                "Copper"
            },
            p.shape,
            authoring::length(p.width),
            authoring::length(p.height),
            p.frame.angle(0, false)
        ));
        if p.drill > 0 {
            let kind = if let Some(s) = slot {
                let angle = (p.frame.hole_rotation as f64 / 1e6
                    + if s.height > s.width { 90. } else { 0. })
                    % 360.;
                format!(
                    "Slot · Length {:.5} mm · Local rotation {angle:.6}°",
                    authoring::length(s.width.max(s.height))
                )
            } else {
                "Round".to_owned()
            };
            ui.label(format!(
                "Hole · Plated Ø {:.5} mm · {kind}",
                authoring::length(p.drill)
            ));
            ui.label(format!(
                "Copper Offset · Local X {:.5} mm   Y {:.5} mm",
                authoring::length(p.frame.offset.x),
                authoring::length(p.frame.offset.y)
            ));
        } else {
            ui.label("Hole · None (surface mount)");
        }
        if let Some(pad) = s.pcb.pads.iter().find(|pad| pad.id == id) {
            pad_stack::placed_films(ui, pad, p, c.bottom);
        }
        ui.horizontal_wrapped(|ui|{
            if ui.button("Save as Copy…").clicked(){self.copy=Some((c.id,index));}
            ui.small("Protected definition · Edit a new component in Component Editor > PCB Footprint. Existing placements stay unchanged.");
        });
        if let Some(err) = &self.copy_error {
            ui.colored_label(Color32::ORANGE, err);
        }
        ui.separator();
    }
    fn controls(&mut self, ui: &mut egui::Ui, s: &ProjectState) -> Option<Action> {
        let b = &s.pcb.board;
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in [
                (Rooms, "Rooms"),
                (Move, "Move selection"),
                (Copy, "Copy Room Formats"),
                (Fanout, "Fanout"),
                (Thermal, "Thermal vias"),
                (Shield, "Shield"),
                (Lands, "Pad stacks"),
            ] {
                if ui.selectable_label(self.mode == mode, label).clicked() && mode != self.mode {
                    if matches!(mode, Move | Fanout) {
                        self.dx = if mode == Move { 0 } else { 635 };
                        self.dy = self.dx;
                    }
                    self.mode = mode;
                    self.plan = b.placement.clone();
                }
            }
        });
        ui.separator();
        if matches!(self.mode, Move | Rooms | Fanout | Thermal | Lands) {
            ui.label("Components");
            egui::ScrollArea::vertical()
                .id_salt("parts")
                .max_height(76.)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for c in &s.pcb.components {
                            tick(ui, &mut self.ids, c.id, &c.designator);
                        }
                        if self.mode == Lands {
                            for (i, h) in b.mounting_holes.iter().enumerate() {
                                tick(ui, &mut self.ids, h.id, &format!("Free hole {}", i + 1));
                            }
                        }
                    });
                });
        }
        match self.mode {
            Lands => {
                self.inspect_stack(ui, s);
                if b.copper_layers == 2 {
                    return None;
                }

                ui.label("Round plated pads · inner diameter in mm · zero requests unused flash removal in CAM");
                ui.label("Uncheck to restore. Connections and ambiguous pours retain the land. Holes and clearance remain.");
                for pad in s
                    .pcb
                    .pads
                    .iter()
                    .filter(|p| self.ids.contains(&p.component_id))
                {
                    let Some(def) =
                        s.footprints
                            .footprints
                            .iter()
                            .flat_map(|f| &f.pads)
                            .find(|p| {
                                p.id == pad.footprint_pad_id
                                    && p.drill > 0
                                    && p.shape == eda_model::PadShape::Circle
                                    && p.frame.offset == Point::default()
                            })
                    else {
                        continue;
                    };
                    ui.push_id(pad.id, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "Pad {} · drill {:.3}",
                                pad.number,
                                authoring::length(def.drill)
                            ));
                            for l in b
                                .layers()
                                .into_iter()
                                .filter(|l| matches!(l, Layer::Inner(_)))
                            {
                                let entries = self.plan.inner.entry(pad.id).or_default();
                                let mut enabled = entries.iter().any(|(k, _)| *k == l);
                                if ui.checkbox(&mut enabled, b.title(l)).changed() {
                                    if enabled {
                                        entries.push((
                                            l,
                                            (authoring::length(def.width) * 1000.).round() as u32,
                                        ))
                                    } else {
                                        entries.retain(|(k, _)| *k != l)
                                    }
                                }
                                if let Some((_, size)) = entries.iter_mut().find(|(k, _)| *k == l) {
                                    mm(ui, "Ø", size)
                                }
                            }
                        });
                    });
                }
                self.plan.inner.retain(|_, v| !v.is_empty());
                if b.copper_layers == 2 {
                    ui.label("Add inner signal layers in Design → Layer Stack Manager first.");
                }
                Some(Action::Configure {
                    plan: self.plan.clone(),
                })
            }
            Rooms => {
                ui.horizontal(|ui| {
                    mm(ui, "Body clearance (mm)", &mut self.plan.clearance_um);
                    ui.label("0 disables");
                    if ui.button("Lock selection").clicked() {
                        for id in &self.ids {
                            if !self.plan.locked.contains(id) {
                                self.plan.locked.push(*id)
                            }
                        }
                    }
                    if ui.button("Unlock").clicked() {
                        self.plan.locked.retain(|id| !self.ids.contains(id))
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for c in s.pcb.components.iter().filter(|c| self.ids.contains(&c.id)) {
                        let mut permitted = self.plan.required_bottom.get(&c.id).copied();
                        egui::ComboBox::from_id_salt(("side", c.id))
                            .selected_text(format!(
                                "{} · {}",
                                c.designator,
                                match permitted {
                                    None => "Either side",
                                    Some(false) => "Top only",
                                    Some(true) => "Bottom only",
                                }
                            ))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut permitted, None, "Either side");
                                ui.selectable_value(&mut permitted, Some(false), "Top only");
                                ui.selectable_value(&mut permitted, Some(true), "Bottom only");
                            });
                        if let Some(bottom) = permitted {
                            self.plan.required_bottom.insert(c.id, bottom);
                        } else {
                            self.plan.required_bottom.remove(&c.id);
                        }
                        let mut height =
                            self.plan.heights_um.get(&c.id).copied().unwrap_or_default();
                        mm(
                            ui,
                            &format!(
                                "{} height{}",
                                c.designator,
                                if self.plan.locked.contains(&c.id) {
                                    " 🔒"
                                } else {
                                    ""
                                }
                            ),
                            &mut height,
                        );
                        if height == 0 {
                            self.plan.heights_um.remove(&c.id);
                        } else {
                            self.plan.heights_um.insert(c.id, height);
                        }
                    }
                });
                if !self.plan.groups.is_empty() {
                    ui.collapsing("Imported PCB groups", |ui| {
                        for (i, group) in self.plan.groups.values().enumerate() {
                            let ids = s
                                .pcb
                                .components
                                .iter()
                                .filter(|c| group.members.contains(&c.id))
                                .map(|c| c.id)
                                .collect::<Vec<_>>();
                            ui.horizontal(|ui| {
                                ui.label(format!(
                                    "{} {} · {} objects · {}",
                                    i + 1,
                                    group.name,
                                    group.members.len(),
                                    group.rooms.join(", ")
                                ));
                                if !ids.is_empty()
                                    && ui
                                        .button(format!("Select {} components", ids.len()))
                                        .clicked()
                                {
                                    self.ids = ids;
                                }
                            });
                        }
                    });
                }
                ui.horizontal(|ui| {
                    choose(ui, &self.plan, "Room", &mut self.room);
                    if ui
                        .add_enabled(
                            !self.ids.is_empty(),
                            egui::Button::new("Create from selection"),
                        )
                        .clicked()
                    {
                        self.create(s);
                    }
                    if self.room < self.plan.rooms.len() && ui.button("Remove").clicked() {
                        self.plan.rooms.remove(self.room);
                        self.room = 0;
                    }
                });
                if let Some(r) = self.plan.rooms.get_mut(self.room) {
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut r.name);
                        mm(ui, "Height limit", &mut r.max_height_um);
                        ui.checkbox(&mut r.placement_only, "Allow members outside");
                        ui.checkbox(&mut r.exclude_others, "Exclusive");
                    });
                    ui.horizontal(|ui| {
                        if ui
                            .button(format!("Select {} members", r.members.len()))
                            .clicked()
                        {
                            self.ids = r.members.clone()
                        }
                        if ui.button("Replace members").clicked() {
                            r.members = self.ids.clone()
                        }
                        if ui.button("Fit rectangle").clicked() {
                            r.outline = placement::enclose(s, &r.members, 2000)
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut r.locked, "Lock room geometry");
                        ui.checkbox(&mut r.members_locked, "Lock members together");
                    });
                    ui.label("Same-side planar bounds only · no 3D clearance check");
                    ui.label("Boundary vertices · X / Y in mm");
                    let mut insert = None;
                    let mut remove = None;
                    egui::ScrollArea::vertical()
                        .id_salt("vertices")
                        .max_height(120.)
                        .show(ui, |ui| {
                            for (i, p) in r.outline.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(format!("{}", i + 1));
                                    xy(ui, p);
                                    if ui.small_button("+").clicked() {
                                        insert = Some(i)
                                    }
                                    if ui.small_button("−").clicked() {
                                        remove = Some(i)
                                    }
                                });
                            }
                        });
                    if let Some(i) = insert {
                        let a = r.outline[i];
                        let b = r.outline[(i + 1) % r.outline.len()];
                        r.outline
                            .insert(i + 1, Point::new((a.x + b.x) / 2, (a.y + b.y) / 2));
                    }
                    if let Some(i) = remove {
                        r.outline.remove(i);
                    }
                }
                Some(Action::Configure {
                    plan: self.plan.clone(),
                })
            }
            Move => {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.carry, "Move whole room");
                    choose(ui, &self.plan, "Room", &mut self.room);
                });
                let r = self.plan.rooms.get(self.room);
                let members = if self.carry {
                    r?.members.clone()
                } else {
                    self.ids.clone()
                };
                let origin = s
                    .pcb
                    .components
                    .iter()
                    .find(|c| Some(&c.id) == members.first())?;
                ui.horizontal(|ui| {
                    ui.label(format!("Pivot {} · mm", origin.designator));
                    offset(ui, "ΔX", &mut self.dx);
                    offset(ui, "ΔY", &mut self.dy);
                });
                ui.horizontal(|ui| {
                    for a in [0, 90, 180, 270] {
                        ui.selectable_value(&mut self.angle, a, format!("{a}°"));
                    }
                    ui.checkbox(&mut self.flip, "Flip side");
                });
                Some(Action::Transform {
                    members,
                    origin: origin.position,
                    delta: Point::new(
                        authoring::mm(self.dx as f64 / 1000.),
                        authoring::mm(self.dy as f64 / 1000.),
                    ),
                    rotation: self.angle.into(),
                    flip: self.flip,
                    room: r.filter(|_| self.carry).map(|r| r.name.clone()),
                })
            }
            Copy => {
                ui.label(
                    "Match repeated sheet components. The first boundary vertices set the offset.",
                );
                choose(ui, &self.plan, "Source", &mut self.room);
                choose(ui, &self.plan, "Destination", &mut self.target);
                ui.checkbox(
                    &mut self.routing,
                    "Copy contained tracks and vias to unrouted destination",
                );
                let a = self.plan.rooms.get(self.room)?;
                let target = self.plan.rooms.get(self.target)?;
                ui.label(format!(
                    "Copy {} vertices and source poses · ΔX {:.3}, ΔY {:.3} mm",
                    a.outline.len(),
                    authoring::length(target.outline[0].x - a.outline[0].x),
                    authoring::length(target.outline[0].y - a.outline[0].y)
                ));
                for c in s
                    .pcb
                    .components
                    .iter()
                    .filter(|c| a.members.contains(&c.id))
                {
                    let logical =
                        |id| eda_engine::channels::locate(&s.schematic, id).map(|(p, _, _)| p.id);
                    let matched = s.pcb.components.iter().find(|d| {
                        target.members.contains(&d.id)
                            && logical(c.source_component_id).is_some()
                            && logical(d.source_component_id) == logical(c.source_component_id)
                    });
                    ui.label(format!(
                        "{} → {} · {}° · {}",
                        c.designator,
                        matched.map_or("unmatched", |d| d.designator.as_str()),
                        c.rotation,
                        if c.bottom { "Bottom" } else { "Top" }
                    ));
                }
                Some(Action::Replicate {
                    source: self.plan.rooms.get(self.room)?.name.clone(),
                    target: self.plan.rooms.get(self.target)?.name.clone(),
                    routing: self.routing,
                })
            }
            Fanout | Thermal => {
                let pads: Vec<_> = s
                    .pcb
                    .pads
                    .iter()
                    .filter(|p| self.ids.contains(&p.component_id) && p.net_id.is_some())
                    .collect();
                self.pads.retain(|id| pads.iter().any(|p| p.id == *id));
                if self.ids.len() != 1 {
                    ui.label("Choose exactly one component.");
                    return None;
                }
                ui.label("Select assigned pads in escape order · dimensions in mm");
                egui::ScrollArea::vertical()
                    .id_salt("pads")
                    .max_height(96.)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for p in pads {
                                let Some(c) =
                                    s.pcb.components.iter().find(|c| c.id == p.component_id)
                                else {
                                    continue;
                                };
                                tick(
                                    ui,
                                    &mut self.pads,
                                    p.id,
                                    &format!("{}-{}", c.designator, p.number),
                                );
                            }
                        });
                    });
                if self.mode == Thermal {
                    ui.horizontal(|ui| {
                        ui.label("Rows × columns");
                        ui.add(egui::DragValue::new(&mut self.rows).range(1..=32));
                        ui.add(egui::DragValue::new(&mut self.cols).range(1..=32));
                        mm(ui, "Pitch", &mut self.pitch);
                    });
                    ui.label("Select one rectangular pad. Confirm via filling and capping with the fabricator.");
                    if self.pads.len() != 1 {
                        return None;
                    }
                    Some(Action::Thermal {
                        pad: self.pads[0],
                        rows: self.rows,
                        columns: self.cols,
                        pitch_um: self.pitch,
                    })
                } else {
                    ui.horizontal(|ui| {
                        offset(ui, "Via ΔX", &mut self.dx);
                        offset(ui, "ΔY", &mut self.dy);
                        mm(ui, "Escape length", &mut self.run);
                        ui.checkbox(&mut self.horizontal, "Along X");
                    });
                    ui.checkbox(
                        &mut self.exact_span,
                        "Require exact pad-to-exit via span (no through fallback)",
                    );
                    egui::ComboBox::from_label("Exit layer")
                        .selected_text(b.title(self.layer))
                        .show_ui(ui, |ui| {
                            for l in b.layers().into_iter().filter(|l| b.signal(*l)) {
                                ui.selectable_value(&mut self.layer, l, b.title(l));
                            }
                        });
                    ui.label(
                        "Use equal offsets for a diagonal. Zero escape length ends at the via.",
                    );
                    if self.pads.is_empty() {
                        return None;
                    }
                    Some(Action::Fanout {
                        exact_span: self.exact_span,
                        pads: self.pads.clone(),
                        dx_um: self.dx,
                        dy_um: self.dy,
                        run_um: self.run,
                        layer: self.layer,
                        horizontal: self.horizontal,
                    })
                }
            }
            Shield => {
                ui.label("Left of directed edge · center offset and maximum center pitch in mm · zero pitch for traces only.");
                ui.label("Altium uses edge distances. Check actual copper gaps and connect the return net before release.");
                let t = s.pcb.tracks.iter().find(|t| Some(t.id) == self.track)?;
                ui.horizontal(|ui| {
                    ui.label("Segment (from 0)");
                    ui.add(
                        egui::DragValue::new(&mut self.edge)
                            .range(0..=t.vertices.len().saturating_sub(2)),
                    );
                    mm(ui, "Offset", &mut self.offset);
                    mm(ui, "Max pitch", &mut self.pitch);
                    ui.checkbox(&mut self.both, "Both sides");
                });
                if let Some(edge) = t.vertices.windows(2).nth(self.edge) {
                    ui.label(format!(
                        "({:.3}, {:.3}) → ({:.3}, {:.3}) mm",
                        authoring::length(edge[0].x),
                        authoring::length(edge[0].y),
                        authoring::length(edge[1].x),
                        authoring::length(edge[1].y)
                    ));
                }
                egui::ComboBox::from_label("Shield net")
                    .selected_text(
                        s.pcb
                            .nets
                            .iter()
                            .find(|n| Some(n.id) == self.net)
                            .map_or("Choose", |n| &n.name),
                    )
                    .show_ui(ui, |ui| {
                        for n in &s.pcb.nets {
                            ui.selectable_value(&mut self.net, Some(n.id), &n.name);
                        }
                    });
                Some(Action::Shield {
                    track_id: t.id,
                    segment: self.edge,
                    net: self.net?,
                    offset_um: self.offset,
                    pitch_um: self.pitch,
                    both: self.both,
                })
            }
        }
    }
}
impl DesktopApp {
    pub(super) fn layout_button(
        &mut self,
        ui: &mut egui::Ui,
        mode: Mode,
        label: &str,
        hit: Option<(Id, usize)>,
    ) {
        if !ui.button(label).clicked() {
            return;
        }
        self.open_layout(mode, hit);
        ui.close();
    }
    pub(super) fn open_layout(&mut self, mode: Mode, hit: Option<(Id, usize)>) {
        let Some(s) = &self.state else { return };
        let mut ids = self.selection.ids.clone();
        if let Some((i, _)) = hit {
            ids = vec![i]
        }
        let track = s
            .pcb
            .tracks
            .iter()
            .find(|t| ids.contains(&t.id))
            .map(|t| t.id);
        let mut inspected = None;
        if mode == Lands {
            for child in s
                .pcb
                .pads
                .iter()
                .filter(|p| self.selection.ids.contains(&p.id))
            {
                if hit.is_none() || ids.contains(&child.id) {
                    inspected.get_or_insert(child.id);
                    if !ids.contains(&child.component_id) {
                        ids.push(child.component_id);
                    }
                }
            }
        }
        ids.retain(|i| {
            s.pcb.components.iter().any(|c| c.id == *i)
                || mode == Lands && s.pcb.board.mounting_holes.iter().any(|h| h.id == *i)
        });
        self.layout_tools = Some(Layout {
            inspected,
            copy_error: None,
            copy: None,
            revision: self.revision,
            mode,
            ids,
            track,
            edge: hit.map_or(0, |h| h.1),
            plan: s.pcb.board.placement.clone(),
            room: 0,
            target: 1,
            carry: false,
            routing: true,
            angle: 0,
            flip: false,
            dx: if mode == Fanout { 635 } else { 0 },
            dy: if mode == Fanout { 635 } else { 0 },
            pads: vec![],
            net: s.pcb.nets.iter().find(|n| n.name == "GND").map(|n| n.id),
            offset: 1000,
            pitch: 1500,
            rows: 2,
            cols: 2,
            layer: Layer::BottomCopper,
            horizontal: false,
            exact_span: false,
            both: true,
            run: 0,
            trial: None,
        });
    }
    pub(super) fn create_room(&mut self) {
        self.open_layout(Rooms, None);
        if let Some(edit) = self.layout_tools.as_mut() {
            if edit.ids.is_empty() {
                self.layout_tools = None;
                self.status = "Select one or more components first".into();
            } else {
                edit.create(self.state.as_ref().unwrap());
            }
        }
    }
    pub(super) fn selected_fanout(&mut self) {
        self.open_layout(Fanout, None);
        if self.layout_tools.as_ref().is_some_and(|e| e.ids.len() != 1) {
            self.layout_tools = None;
            self.status = "Fanout requires exactly one selected component".into();
        }
    }
    pub(super) fn picked_layout(&mut self, mode: Mode, index: usize, target: usize) {
        self.open_layout(mode, None);
        if let Some(edit) = &mut self.layout_tools {
            edit.room = index;
            edit.target = target;
            edit.ids = edit.plan.rooms[index].members.clone();
        }
    }
    pub(super) fn picked_fanout(&mut self, id: Id, pad: Option<Id>) {
        self.open_layout(Fanout, Some((id, 0)));
        if let Some(edit) = &mut self.layout_tools {
            edit.pads.extend(pad)
        }
    }
    pub(super) fn layout_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut edit) = self.layout_tools.take() else {
            return;
        };
        if self.revision != edit.revision {
            self.status = "Layout changed · reopen tools".into();
            return;
        }
        let Some(s) = &self.state else { return };
        let mut apply = None;
        let mut cancel = false;
        let modal = surface::dialog(ctx, "layout").show(ctx, |ui| {
            ui.set_width(if edit.mode==Lands {(ctx.content_rect().width()-55.).clamp(280.,615.)}else{615.});
            ui.heading("PCB layout");
            if edit.mode==Lands{ui.small(format!("Active layer · {}",self.layer_title(self.layer)));}
            ui.set_min_height((ctx.content_rect().height() - 80.).clamp(
                180.,
                if edit.mode == Lands {
                    620.
                } else if matches!(edit.mode, Fanout | Thermal | Rooms) {
                    565.
                } else {
                    404.
                },
            ));
            let request = egui::ScrollArea::vertical()
                .max_height(if edit.mode==Lands && s.pcb.board.copper_layers==2 {(ctx.content_rect().height()-165.).clamp(120.,525.)}else{(ctx.content_rect().height() - 320.).clamp(120., 390.)})
                .show(ui, |ui| edit.controls(ui, s))
                .inner;
            if let Some(spec) = request {
                if edit.trial.as_ref().is_none_or(|(old, _)| old != &spec) {
                    edit.trial = Some((
                        spec.clone(),
                        placement::preview(s, &spec).map_err(|e| e.to_string()),
                    ))
                }
                match &edit.trial.as_ref().unwrap().1 {
                    Ok(next) => {
                        if edit.mode!=Lands{diagram(ui, s, next, &edit.ids);}
                        if let Action::Shield {
                            track_id,
                            offset_um,
                            ..
                        } = &spec
                        {
                            let src = s.pcb.tracks.iter().find(|t| t.id == *track_id).unwrap();
                            let gap = |w| {
                                f64::from(*offset_um) / 1000.
                                    - authoring::length(src.width + w) / 2.
                            };
                            let trace = &next.pcb.tracks[s.pcb.tracks.len()];
                            let via = next
                                .pcb
                                .vias
                                .get(s.pcb.vias.len())
                                .map_or(String::new(), |v| {
                                    format!(" · via {:.3} mm", gap(eda_engine::geometry::via_land_diameter(&next.pcb.board,v,src.layer)))
                                });
                            ui.label(format!("Edge gaps · trace {:.3} mm{via}", gap(trace.width)));
                        }
                        if edit.mode==Lands{
                            let requested=edit.plan.inner.values().flatten().filter(|(_,size)|*size==0).count();
                            if requested>0{
                                let omitted=eda_engine::export::omitted_lands(next).len();
                                ui.label(format!("CAM · {omitted} omitted · {} retained due to contacts or uncertainty",requested-omitted));
                            }
                        }
                        let issues = placement::issues(next);
                        if let Some((_, msg)) = issues.first() {
                            ui.colored_label(
                                Color32::ORANGE,
                                format!("{} placement issues · {msg}", issues.len()),
                            );
                        }
                        ui.label(format!(
                            "{} components moved · +{} tracks · +{} vias",
                            s.pcb
                                .components
                                .iter()
                                .zip(&next.pcb.components)
                                .filter(|(a, b)| a != b)
                                .count(),
                            next.pcb.tracks.len() - s.pcb.tracks.len(),
                            next.pcb.vias.len() - s.pcb.vias.len()
                        ));
                        if ui
                            .add_enabled(next.pcb != s.pcb, egui::Button::new("Apply"))
                            .clicked()
                        {
                            apply = Some(spec)
                        }
                    }
                    Err(msg) => {
                        ui.colored_label(
                            Color32::ORANGE,
                            msg.trim_start_matches("Slide blocked: "),
                        );
                    }
                }
            } else {
                edit.trial = None;
                if edit.mode!=Lands{ui.label("Complete the selection to preview.");}
            }
            cancel = ui.button("Cancel").clicked();
        });
        if let Some((owner, index)) = edit.copy.take() {
            match authoring::placed_copy(s, owner) {
                Ok(part) => {
                    let mut editor = component_editor::Editor::from_part(part, None);
                    editor.edit_pad(index, self.revision);
                    self.component_editor = Some(editor);
                }
                Err(err) => {
                    edit.copy_error = Some(format!("Cannot copy this definition · {err:#}"));
                    self.layout_tools = Some(edit);
                }
            }
        } else if let Some(spec) = apply {
            if self.execute_result(Command::BoardTools { spec }) {
                self.status = "Board updated · Ctrl+Z to undo · run DRC before fabrication".into()
            }
        } else if !cancel && !modal.should_close() {
            self.layout_tools = Some(edit)
        }
    }
    pub(super) fn paint_rooms(&self, p: &egui::Painter, s: &ProjectState, v: &View) {
        let next = self
            .layout_tools
            .as_ref()
            .and_then(|e| e.trial.as_ref())
            .and_then(|(_, r)| r.as_ref().ok())
            .unwrap_or(s);
        let color = Color32::from_rgb(90, 218, 206);
        for r in &next.pcb.board.placement.rooms {
            p.add(egui::Shape::closed_line(
                r.outline.iter().map(|&a| v.screen(a)).collect(),
                Stroke::new(1.4, color),
            ));
            if let Some(&a) = r.outline.first() {
                p.text(
                    v.screen(a),
                    egui::Align2::LEFT_BOTTOM,
                    &r.name,
                    egui::FontId::proportional(12.),
                    color,
                );
            }
        }
    }
}
// A separate top view keeps the preview visible even when the modal covers the selection.
fn diagram(ui: &mut egui::Ui, before: &ProjectState, next: &ProjectState, ids: &[Id]) {
    let pcb = &next.pcb;
    let mut area = Rect::NOTHING;
    let world = |p: Point| Pos2::new(p.x as f32, -(p.y as f32));
    let tracks = &pcb.tracks[before.pcb.tracks.len()..];
    let vias = &pcb.vias[before.pcb.vias.len()..];
    let mut boxes = vec![];
    for (a, b) in before.pcb.components.iter().zip(&pcb.components) {
        if a != b || ids.contains(&b.id) {
            let corners = placement::enclose(next, &[b.id], 0);
            for &p in &corners {
                area.extend_with(world(p))
            }
            boxes.push((b, corners));
        }
    }
    for p in tracks
        .iter()
        .flat_map(|t| t.vertices.iter())
        .chain(vias.iter().map(|v| &v.position))
        .chain(pcb.board.placement.rooms.iter().flat_map(|r| &r.outline))
    {
        area.extend_with(world(*p));
    }
    if !area.is_positive() {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(Vec2::new(596., 126.), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4., Color32::from_rgb(15, 30, 42));
    let scale = (570. / area.width()).min(102. / area.height());
    let at = |p: Point| rect.center() + (world(p) - area.center()) * scale;
    for r in &pcb.board.placement.rooms {
        painter.add(egui::Shape::closed_line(
            r.outline.iter().copied().map(at).collect(),
            Stroke::new(1., Color32::LIGHT_BLUE),
        ));
    }

    for (c, points) in boxes {
        painter.add(egui::Shape::closed_line(
            points.into_iter().map(at).collect(),
            Stroke::new(1., Color32::GRAY),
        ));
        painter.text(
            at(c.position),
            egui::Align2::CENTER_CENTER,
            &c.designator,
            egui::FontId::proportional(11.),
            Color32::WHITE,
        );
    }
    for c in &pcb.components {
        if let Some(f) = next
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)
        {
            for pad in &f.pads {
                let q = eda_engine::geometry::rotate(pad.position, c.rotation, c.bottom);
                let p = Point::new(q.x + c.position.x, q.y + c.position.y);
                if area.contains(world(p)) {
                    let screen = |q: eda_engine::geometry::P| {
                        at(Point::new(q.x.round() as i64, q.y.round() as i64))
                    };
                    pad_stack::paint(
                        &painter,
                        eda_engine::geometry::placed_land(pad, p.into(), c.rotation, c.bottom),
                        screen,
                        Color32::from_rgb(199, 141, 80),
                        Stroke::NONE,
                    );
                    if pad.drill > 0 {
                        let slot = f.details.slots.iter().find(|s| s.pad == pad.id);
                        pad_stack::paint(
                            &painter,
                            eda_engine::geometry::placed_bore(
                                pad,
                                slot,
                                p.into(),
                                c.rotation,
                                c.bottom,
                            ),
                            screen,
                            Color32::from_rgb(15, 30, 42),
                            Stroke::NONE,
                        );
                    }
                }
            }
        }
    }
    for t in tracks {
        painter.add(egui::Shape::line(
            t.vertices.iter().copied().map(at).collect(),
            Stroke::new(
                (t.width as f32 * scale).max(1.),
                if t.layer == Layer::TopCopper {
                    Color32::LIGHT_RED
                } else {
                    Color32::LIGHT_GREEN
                },
            ),
        ));
    }
    let foil = tracks.first().map(|t| t.layer).unwrap_or_else(|| {
        if pcb
            .components
            .iter()
            .any(|c| ids.contains(&c.id) && c.bottom)
        {
            Layer::BottomCopper
        } else {
            Layer::TopCopper
        }
    });
    for v in vias {
        let diameter = eda_engine::geometry::via_land_diameter(&pcb.board, v, foil);
        painter.circle_filled(
            at(v.position),
            (diameter as f32 * scale / 2.).max(2.),
            Color32::GOLD,
        );
    }
}
pub(super) struct Wizard(
    pub Package,
    pub String,
    pub eda_model::footprint_view::Profile,
    pub eda_model::symbol_view::Options,
    pub String,
);
impl DesktopApp {
    pub(super) fn package_dialog(&mut self, ctx: &egui::Context) {
        let Some(wizard) = self.package_wizard.take() else {
            return;
        };
        self.package_wizard = wizard.show(ctx, self.library.is_some(), |part| {
            if let Some(e) = &mut self.library {
                e.append(part.footprint)?;
            } else {
                self.component_editor = Some(component_editor::Editor::from_part(part, None));
            }
            Ok(())
        });
    }
}
impl Wizard {
    pub(super) fn show(
        self,
        ctx: &egui::Context,
        standalone: bool,
        mut finish: impl FnMut(eda_engine::library::LibraryPart) -> anyhow::Result<()>,
    ) -> Option<Self> {
        let Wizard(mut g, mut omit, view, symbol, mut error) = self;
        let mut cancel = false;
        let modal = surface::dialog(ctx, "package").show(ctx, |ui| {
            ui.set_width(540.);
            ui.heading("Footprint Wizard");
            ui.label("Starting dimensions in mm · check the package drawing before use");
            ui.horizontal(|ui| {
                for family in packages::FAMILIES {
                    if ui
                        .selectable_label(family == g.family, format!("{family:?}").to_uppercase())
                        .clicked()
                    {
                        g = family.preset();
                        omit.clear();
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut g.name);
            });
            ui.horizontal(|ui| {
                if !matches!(g.family, Family::Sot | Family::Dpak) {
                    ui.label("Rows");
                    ui.add(egui::DragValue::new(&mut g.rows).range(1..=32));
                    if g.family != Family::Dfn {
                        ui.label("Columns");
                        ui.add(egui::DragValue::new(&mut g.columns).range(1..=32));
                    }
                }
                mm(ui, "Pitch", &mut g.pitch_um);
                if !g.family.grid() {
                    mm(ui, "Span", &mut g.span_um)
                }
            });
            ui.horizontal(|ui| {
                mm(ui, "Width", &mut g.width_um);
                if g.family == Family::Bga {
                    g.length_um = g.width_um
                } else {
                    mm(ui, "Length", &mut g.length_um)
                }
                if g.family == Family::Pga {
                    mm(ui, "Drill", &mut g.drill_um);
                    mm(ui, "Slot", &mut g.slot_um);
                }
            });
            if g.family.grid() {
                ui.horizontal(|ui| {
                    ui.label("Omit positions (A1 A2 …)");
                    ui.text_edit_singleline(&mut omit);
                });
                g.omit = omit.split_whitespace().map(str::to_uppercase).collect();
            }
            if matches!(g.family, Family::Qfp | Family::Qfn | Family::Dfn) {
                ui.horizontal(|ui| {
                    mm(ui, "Center pad", &mut g.exposed_um);
                    if g.exposed_um > 0 {
                        ui.label("Windows per axis");
                        ui.add(egui::DragValue::new(&mut g.windows).range(1..=12));
                        mm(ui, "Web", &mut g.web_um);
                    }
                });
            }
            match packages::generate(&g) {
                Ok(mut part) => {
                    part.symbol.view = Some(symbol);
                    part.footprint.details.view = Some(view.clone());
                    let f = &part.footprint;
                    let (a, b) = eda_engine::geometry::footprint_bounds(f);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(540., 270.), Sense::hover());
                    let scale = (500. / (b.x - a.x) as f32).min(245. / (b.y - a.y) as f32);
                    let draw = |p: Point, w: i64, h: i64, color, round: bool| {
                        let center = rect.center()
                            + Vec2::new(
                                (p.x - (a.x + b.x) / 2) as f32,
                                ((a.y + b.y) / 2 - p.y) as f32,
                            ) * scale;
                        let size = Vec2::new(w as f32, h as f32) * scale;
                        if round {
                            ui.painter().circle_filled(center, size.x / 2., color);
                        } else {
                            ui.painter().rect_filled(
                                Rect::from_center_size(center, size),
                                0.,
                                color,
                            );
                        }
                        center
                    };
                    for pad in &f.pads {
                        let Some(fill) = footprint_layers::pad(&view, pad) else {
                            continue;
                        };
                        let center = draw(
                            pad.position,
                            pad.width,
                            pad.height,
                            fill,
                            pad.shape == eda_model::PadShape::Circle,
                        );
                        if pad.drill > 0 {
                            if let Some(slot) =
                                f.details.slots.iter().find(|slot| slot.pad == pad.id)
                            {
                                let dy =
                                    Vec2::new(0., (slot.height - slot.width) as f32 * scale / 2.);
                                ui.painter().line_segment(
                                    [center - dy, center + dy],
                                    Stroke::new(slot.width as f32 * scale, Color32::BLACK),
                                );
                            } else {
                                draw(pad.position, pad.drill, pad.drill, Color32::BLACK, true);
                            }
                        }
                        if pad.width.min(pad.height) as f32 * scale > 12. {
                            ui.painter().text(
                                center,
                                egui::Align2::CENTER_CENTER,
                                &pad.number,
                                egui::FontId::proportional(10.),
                                Color32::WHITE,
                            );
                        }
                    }
                    for w in &f.process_windows {
                        draw(w.position, w.width, w.height, Color32::LIGHT_GRAY, false);
                    }
                    ui.label(format!(
                        "{} pads · {} paste windows · edit pin names and mapping before use",
                        f.pads.len(),
                        f.process_windows.len()
                    ));
                    if ui
                        .button(if standalone {
                            "Finish"
                        } else {
                            "Open in Component Editor"
                        })
                        .clicked()
                    {
                        match finish(part) {
                            Ok(()) => cancel = true,
                            Err(err) => error = format!("{err:#}"),
                        }
                    }
                    if !error.is_empty() {
                        ui.colored_label(Color32::ORANGE, &error);
                    }
                }
                Err(err) => {
                    ui.colored_label(Color32::ORANGE, err.to_string());
                }
            }
            if ui.button("Cancel").clicked() {
                cancel = true
            }
        });
        (!cancel && !modal.should_close()).then_some(Wizard(g, omit, view, symbol, error))
    }
}
