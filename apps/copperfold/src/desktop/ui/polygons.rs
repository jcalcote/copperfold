use super::*;
use crate::desktop::surface;
use eda_model::pcb::{Connect, Hatch, Polygon, PourMode, Zone};

#[derive(Default)]
pub(super) struct Manager {
    open: bool,
    draft: Option<Polygon>,
    drawing: bool,
    editing: bool,
    vertex: Option<usize>,
    original: Option<Polygon>,
    context: Option<Id>,
    track_hit: Option<(Id, usize)>,
    copper_context: Option<Id>,
    component_context: Option<Id>,
}
fn length(ui: &mut egui::Ui, n: &mut i64, name: &str) {
    let mut v = *n as f64 / NATIVE_PER_MM as f64;
    ui.label(name);
    if ui
        .add(
            egui::DragValue::new(&mut v)
                .range(0.0..=100.)
                .speed(0.025)
                .suffix(" mm")
                .max_decimals(4),
        )
        .changed()
    {
        *n = (v * NATIVE_PER_MM as f64).round() as i64;
    }
    ui.end_row();
}
fn settings(ui: &mut egui::Ui, z: &mut Polygon, s: &ProjectState) {
    ui.horizontal(|ui| {
        ui.label("Name");
        ui.text_edit_singleline(&mut z.name);
    });
    ui.horizontal(|ui| {
        for layer in s.pcb.board.layers() {
            ui.selectable_value(&mut z.layer, layer, s.pcb.board.title(layer));
        } //"Bottom Layer");
        ui.checkbox(&mut z.shelved, "Shelved");
    });
    let Zone::Pour(ref mut net) = z.zone else {
        ui.label("Excludes polygon copper on this layer.");
        return;
    };
    egui::Grid::new("polygon-properties").show(ui, |ui| {
        ui.label("Net");
        egui::ComboBox::from_id_salt("pour-net")
            .selected_text(
                s.pcb
                    .nets
                    .iter()
                    .find(|n| n.id == *net)
                    .map_or("Choose net", |n| n.name.as_str()),
            )
            .show_ui(ui, |ui| {
                for n in &s.pcb.nets {
                    ui.selectable_value(net, n.id, &n.name);
                }
            });
        ui.end_row();
        ui.label("Priority · highest first");
        ui.add(egui::DragValue::new(&mut z.priority));
        ui.end_row();
        length(ui, &mut z.clearance, "Clearance · 0 uses rules");
        ui.label("Fill Mode");
        let pattern = &mut z.pattern;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut pattern.mode, PourMode::Solid, "Solid");
            ui.selectable_value(&mut pattern.mode, PourMode::Hatched, "Hatched");
            ui.selectable_value(&mut pattern.mode, PourMode::Outline, "Outline Only");
        });
        ui.end_row();
        if pattern.mode == PourMode::Solid {
            length(ui, &mut z.neck, "Remove necks below");
        } else {
            length(ui, &mut pattern.track_width, "Track Width");
            if pattern.mode == PourMode::Hatched {
                length(ui, &mut pattern.grid_size, "Grid Size");
                ui.label("Hatch Mode");
                ui.horizontal(|ui| {
                    for (kind, name) in [
                        (Hatch::Grid45, "45°"),
                        (Hatch::Grid90, "90°"),
                        (Hatch::Horizontal, "Horizontal"),
                        (Hatch::Vertical, "Vertical"),
                    ] {
                        ui.selectable_value(&mut pattern.hatch, kind, name);
                    }
                });
                ui.end_row();
            }
            length(ui, &mut pattern.min_length, "Min Prim Length");
        }
        for (label, style) in [("Pads", &mut z.pads), ("Vias", &mut z.vias)] {
            ui.label(label);
            ui.horizontal(|ui| {
                ui.selectable_value(style, Connect::Thermal, "Relief");
                ui.selectable_value(style, Connect::Direct, "Direct");
                ui.selectable_value(style, Connect::None, "None");
            });
            ui.end_row();
        }
        ui.label("Surface pads");
        ui.horizontal(|ui| {
            for (name, value) in [
                ("Inherit", None),
                ("Direct", Some(Connect::Direct)),
                ("Relief", Some(Connect::Thermal)),
                ("None", Some(Connect::None)),
            ] {
                ui.selectable_value(&mut z.surface, value, name);
            }
        });
        ui.end_row();
        if z.surface == Some(Connect::Thermal) || [z.pads, z.vias].contains(&Connect::Thermal) {
            ui.label("Spoke angle");
            ui.horizontal(|ui| {
                let mut fixed = z.thermal_angle.is_some();
                if ui.checkbox(&mut fixed, "Fixed").changed() {
                    z.thermal_angle = fixed.then_some(45)
                }
                if let Some(a) = &mut z.thermal_angle {
                    ui.add(egui::DragValue::new(a).range(0..=359).suffix("°"));
                } else {
                    ui.label("Follow pad");
                }
            });
            ui.end_row();
            length(ui, &mut z.gap, "Air gap");
            length(ui, &mut z.width, "Conductor width");
            ui.label("Conductors");
            ui.horizontal(|ui| {
                for n in [2, 4] {
                    ui.selectable_value(&mut z.spokes, n, n.to_string());
                }
            });
            ui.end_row();
        }
        ui.label("Islands");
        ui.checkbox(&mut z.remove_dead, "Remove dead copper");
        ui.end_row();
        if !z.remove_dead {
            let scale = (NATIVE_PER_MM as f64).powi(2);
            let mut v = z.min_area as f64 / scale;
            ui.label("Minimum dead area");
            if ui
                .add(
                    egui::DragValue::new(&mut v)
                        .range(0.0..=1e6)
                        .speed(0.1)
                        .suffix(" mm²"),
                )
                .changed()
            {
                z.min_area = (v * scale).round() as i64;
            }
            ui.end_row();
        }
    });
    if let Some(n) = s
        .pcb
        .board
        .stack
        .iter()
        .find(|r| r.layer == z.layer)
        .and_then(|r| r.plane)
        .and_then(|id| s.pcb.nets.iter().find(|n| n.id == id))
    {
        ui.label(format!(
            "Internal plane · {} fills the remaining area",
            n.name
        ));
    }
    ui.collapsing("Component connection overrides", |ui| {
        egui::ComboBox::from_id_salt("override")
            .selected_text("Add component…")
            .show_ui(ui, |ui| {
                for c in &s.pcb.components {
                    if s.pcb
                        .pads
                        .iter()
                        .any(|p| p.component_id == c.id && p.net_id == Some(*net))
                        && ui.button(&c.designator).clicked()
                    {
                        z.relief.entry(c.id).or_insert(eda_model::pcb::Relief {
                            style: z.pads,
                            angle: z.thermal_angle.unwrap_or(45),
                            spokes: z.spokes,
                            width: z.width,
                            gap: z.gap,
                        });
                        ui.close();
                    }
                }
            });
        z.relief.retain(|id, r| {
            let mut keep = true;
            ui.push_id(*id, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(
                        s.pcb
                            .components
                            .iter()
                            .find(|c| c.id == *id)
                            .map_or("Missing", |c| c.designator.as_str()),
                    );
                    for (v, label) in [
                        (Connect::Direct, "Direct"),
                        (Connect::Thermal, "Relief"),
                        (Connect::None, "None"),
                    ] {
                        ui.selectable_value(&mut r.style, v, label);
                    }
                    keep = !ui.button("Remove").clicked();
                });
                if r.style == Connect::Thermal {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut r.angle)
                                .range(0..=359)
                                .suffix("°"),
                        );
                        for n in [2, 4] {
                            ui.selectable_value(&mut r.spokes, n, format!("{n} spokes"));
                        }
                    });
                    egui::Grid::new(("override", *id)).show(ui, |ui| {
                        length(ui, &mut r.width, "Width");
                        length(ui, &mut r.gap, "Air gap");
                    });
                }
            });
            keep
        });
    });
}
impl DesktopApp {
    pub(super) fn polygon_place(&mut self, ui: &mut egui::Ui) {
        self.fixed_menu(ui);
        self.graphic_menu(ui);
        for (label, kind) in [
            ("Polygon Pour", 0),
            ("Split Plane", 3),
            ("Polygon Pour Cutout", 1),
            ("Polygon Pour Keepout", 2),
        ] {
            if ui.button(label).clicked() {
                let zone = match kind {
                    0 | 3 => {
                        let Some(n) = self
                            .state
                            .as_ref()
                            .and_then(|s| s.pcb.nets.iter().min_by_key(|n| n.name != "GND"))
                        else {
                            self.status = "Update PCB with a net first".into();
                            ui.close();
                            return;
                        };
                        Zone::Pour(n.id)
                    }
                    1 => Zone::Cutout,
                    _ => Zone::Keepout,
                };
                self.reset_editor_interaction();
                let mut z = Polygon::new(self.layer, zone, vec![]);
                if kind == 3 {
                    let s = self.state.as_ref().unwrap();
                    let Some(row) = s
                        .pcb
                        .board
                        .stack
                        .iter()
                        .filter(|r| r.plane.is_some())
                        .min_by_key(|r| r.layer != self.layer)
                    else {
                        self.status =
                            "Assign an internal plane in Layer Stack Manager first".into();
                        ui.close();
                        return;
                    };
                    z.layer = row.layer;
                    z.remove_dead = false;
                    z.priority = s
                        .pcb
                        .board
                        .pours
                        .polygons
                        .iter()
                        .map(|z| z.priority)
                        .max()
                        .unwrap_or(0)
                        .saturating_add(1);
                    if let Some(n) = s.pcb.nets.iter().find(|n| Some(n.id) != row.plane) {
                        z.zone = Zone::Pour(n.id)
                    }
                }
                z.name = label.into();
                self.polygons = Manager {
                    open: true,
                    draft: Some(z),
                    ..Default::default()
                };
                ui.close();
            }
        }
    }
    fn repour(&mut self) {
        eda_engine::pours::invalidate();
        if let Some(s) = &self.state {
            let n = eda_engine::pours::fill(s).len();
            self.ratsnest = ratsnest(s);
            self.status = format!("Repoured · {n} copper islands");
        }
    }
    pub(super) fn polygon_tools(&mut self, ui: &mut egui::Ui) {
        if ui.button("Polygon Manager…").clicked() {
            self.reset_editor_interaction();
            self.polygons = Manager {
                open: true,
                ..Default::default()
            };
            ui.close();
        }
        self.copper_button(ui, copper::Mode::Inspect, "Islands and Pour Order…", None);
        if ui.button("Repour All").clicked() {
            self.repour();
            ui.close();
        }
        for (name, shelve) in [("Shelve All", true), ("Restore All", false)] {
            if ui.button(name).clicked() {
                if let Some(s) = &self.state {
                    let mut polygons = s.pcb.board.pours.polygons.clone();
                    if polygons.iter().any(|p| p.shelved != shelve) {
                        for z in &mut polygons {
                            z.shelved = shelve;
                        }
                        self.execute(Command::SetPolygons { polygons });
                    }
                }
                ui.close();
            }
        }
    }
    fn apply_polygon(&mut self, delete: bool) {
        let (Some(s), Some(z)) = (&self.state, self.polygons.draft.clone()) else {
            return;
        };
        let mut polygons = s.pcb.board.pours.polygons.clone();
        if polygons.iter().find(|p| p.id == z.id) != self.polygons.original.as_ref() {
            self.status = "Polygon changed · reopen Polygon Manager".into();
            self.polygons = Manager::default();
            return;
        }
        if !delete && let Some(error) = z.pattern_error() {
            self.status = error.into();
            self.polygons.open = true;
            self.polygons.drawing = false;
            self.polygons.editing = false;
            return;
        }
        if !delete && !eda_engine::board_shape::valid_outline(&z.outline) {
            self.status = "Invalid polygon · Backspace removes the last corner".into();
            return;
        }
        let check_fill = !delete && !z.shelved && matches!(z.zone, Zone::Pour(_));
        let id = z.id;
        if delete {
            polygons.retain(|p| p.id != z.id);
        } else if let Some(p) = polygons.iter_mut().find(|p| p.id == z.id) {
            *p = z;
        } else {
            polygons.push(z);
        }
        if self.execute_result(Command::SetPolygons { polygons }) {
            self.polygons = Manager::default();
            self.status = if check_fill && self.state.as_ref().is_some_and(|s| {
                !eda_engine::pours::fill(s).iter().any(|i| i.polygon == id)
            }) {
                "No copper retained · check dead copper removal, edge clearance and minimum length in Polygon Manager"
            } else {
                "Polygons updated · copper repoured"
            }.into();
        }
    }
    pub(super) fn polygon_window(&mut self, ctx: &egui::Context) {
        if self.tab != Tab::Pcb || !self.polygons.open {
            return;
        }
        let Some(s) = &self.state else { return };
        let mut open = true;
        let mut action = "";
        let manager = &mut self.polygons;
        surface::tool("Polygon Manager").vscroll(true)
            .open(&mut open)
            .default_width(440.)
            .resizable(true)
            .show(ctx, |ui| {
                let all = &s.pcb.board.pours.polygons;
                let fills = eda_engine::pours::fill(s);
                if manager.original == manager.draft && ui.button("Review islands, order and via fields…").clicked() {
                    action = "review";
                }

                if manager.draft.is_none() && all.is_empty() {
                    ui.label("Use Place → Polygon Pour to draw an outline.");
                }
                egui::ScrollArea::vertical()
                    .max_height(145.)
                    .show(ui, |ui| {
                        let mut list: Vec<_> = all.iter().collect();
                        list.sort_by_key(|z| std::cmp::Reverse(z.priority));
                        for z in list {
                            let net = match z.zone {
                                Zone::Pour(id) => s
                                    .pcb
                                    .nets
                                    .iter()
                                    .find(|n| n.id == id)
                                    .map_or("?", |n| &n.name),
                                Zone::Cutout => "Cutout",
                                Zone::Keepout => "Keepout",
                            };
                            let count = fills.iter().filter(|i| i.polygon == z.id).count();
                            let status = if z.shelved {
                                "Shelved".into()
                            } else if matches!(z.zone, Zone::Pour(_)) {
                                let mode = match z.pattern.mode {
                                    PourMode::Solid => "Solid",
                                    PourMode::Hatched => "Hatched",
                                    PourMode::Outline => "Outline Only",
                                };
                                format!("{mode} · {count} islands")
                            } else {
                                "Active".into()
                            };
                            if ui
                                .selectable_label(
                                    manager.draft.as_ref().is_some_and(|p| p.id == z.id),
                                    format!(
                                        "{}   {}   {}   {}   {status}",
                                        z.priority,
                                        z.name,
                                        layer_name(z.layer),
                                        net
                                    ),
                                )
                                .clicked()
                            {
                                manager.draft = Some(z.clone());
                                manager.original = Some(z.clone());
                            }
                        }
                    });
                if let Some(z) = &mut manager.draft {
                    ui.separator();
                    settings(ui, z, s);
                    if let Some(error) = z.pattern_error() {
                        ui.colored_label(Color32::LIGHT_RED, error);
                    } else if z.pattern.mode == PourMode::Hatched && z.pattern.track_width >= z.pattern.grid_size {
                        ui.label("Grid spacing is at or below track width. The interior will be solid.");
                    } else if z.pattern.mode != PourMode::Solid && z.remove_dead {
                        ui.label("Remove dead copper hides any outline or mesh without a same-net contact.");
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if manager.original.is_none() && z.outline.is_empty() {
                            if ui.button("Start Placement").clicked() {
                                action = "draw";
                            }
                            if ui.button("Use Board Outline").clicked() {
                                z.outline = s.pcb.board.outline.clone();
                                action = "apply";
                            }
                        } else {
                            if ui.button("Apply").clicked() {
                                action = "apply";
                            }
                            if ui.button("Edit Vertices").clicked() {
                                action = "edit";
                            }
                            if manager.original.is_some() && ui.button("Delete").clicked() {
                                action = "delete";
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            action = "cancel";
                        }
                    });
                } else if ui.button("Repour All").clicked() {
                    action = "repour";
                }
            });
        if !open || action == "cancel" {
            self.polygons = Manager::default();
            return;
        }
        match action {
            "review" => {
                let id = manager.original.as_ref().map(|z| z.id);
                self.open_copper(copper::Mode::Inspect, id);
            }
            "draw" | "edit" => {
                manager.open = false;
                manager.drawing = action == "draw";
                manager.editing = !manager.drawing;
                self.status = if manager.drawing {
                    "Click corners · Backspace removes · Right-click or Esc closes"
                } else {
                    "Drag corners · Click edge to insert · Delete hovered corner · Right-click finishes · Esc cancels"
                }
                .into();
            }
            "apply" | "delete" => self.apply_polygon(action == "delete"),
            "repour" => self.repour(),
            _ => (),
        }
    }
    pub(super) fn polygon_active(&self) -> bool {
        self.tab == Tab::Pcb && (self.polygons.drawing || self.polygons.editing)
    }
    pub(super) fn polygon_canvas(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        p: &egui::Painter,
        v: &View,
        s: &ProjectState,
    ) -> bool {
        if !self.polygon_active() {
            if self.tool == Tool::Select && !self.polygons.open {
                if r.secondary_clicked() {
                    self.selection.wire_context = r.interact_pointer_pos();
                    self.polygons.component_context =
                        r.hover_pos().and_then(|at| self.component_at(s, v, at));
                    let handle = r.hover_pos().and_then(|at| {
                        route_handle_at(
                            s,
                            v,
                            at,
                            self.pick_layer(Layer::TopCopper),
                            self.pick_layer(Layer::BottomCopper),
                            PcbPick {
                                active: self.layer,
                                filter: self.pcb_ui.filter,
                                selected: self.selection.single(),
                            },
                        )
                    });
                    let handle = handle.filter(|h| self.allows(h.id()));
                    self.polygons.track_hit = match handle {
                        Some(RouteHandle::Segment(id, index, _)) => Some((id, index)),
                        _ => None,
                    };
                    self.polygons.copper_context = handle.map(RouteHandle::id);
                    self.polygons.context = r.hover_pos().and_then(|at| {
                        let point = v.native(at, 0.001);
                        s.pcb
                            .board
                            .pours
                            .polygons
                            .iter()
                            .filter(|z| {
                                self.allows(z.id)
                                    && !z.shelved
                                    && z.layer == self.layer
                                    && eda_engine::geometry::inside_polygon(
                                        point.into(),
                                        &z.outline
                                            .iter()
                                            .copied()
                                            .map(Into::into)
                                            .collect::<Vec<_>>(),
                                    )
                            })
                            .max_by_key(|z| z.priority)
                            .map(|z| z.id)
                    });
                }
                self.drc_cursor(ui, r, v);
                r.context_menu(|ui| {
                    self.drc_context(ui, v);
                    self.selection_context(ui, s, v);
                    self.align_menu(ui);
                    if let Some(id) = self.polygons.component_context {
                        ui.menu_button("Component Actions", |ui| {
                            if let Some(c) = s.pcb.components.iter().find(|c| c.id == id) {
                                for (label, drag) in
                                    [("Move Component", false), ("Drag Component", true)]
                                {
                                    if ui.button(label).clicked() {
                                        self.pickup_part(c, drag);
                                        ui.close();
                                    }
                                }
                            }
                            if ui.button("Configure Part Swapping…").clicked() {
                                self.configure_part_swap(id, true);
                                ui.close();
                            }
                            self.layout_button(
                                ui,
                                layout_tools::Mode::Fanout,
                                "Fanout…",
                                Some((id, 0)),
                            );
                            self.layout_button(
                                ui,
                                layout_tools::Mode::Rooms,
                                "Rooms and Locks…",
                                Some((id, 0)),
                            );
                            if ui.button("Unroute Component").clicked() {
                                self.request_component_unroute(id);
                                ui.close();
                            }
                        });
                    }
                    if let Some(id) = self.polygons.copper_context {
                        self.copper_lock_menu(ui, s, id);
                        if let Some(hit) = self.polygons.track_hit {
                            self.layout_button(
                                ui,
                                layout_tools::Mode::Shield,
                                "Shield Segment…",
                                Some(hit),
                            );
                            self.route_actions(ui, Some(hit));
                        }
                    }
                    ui.menu_button("Place", |ui| {
                        self.fixed_menu(ui);
                        self.graphic_menu(ui)
                    });
                    if let Some(z) = s
                        .pcb
                        .board
                        .pours
                        .polygons
                        .iter()
                        .find(|z| Some(z.id) == self.polygons.context)
                    {
                        ui.menu_button("Polygon Actions", |ui| {
                            for (mode, text) in [
                                (copper::Mode::Inspect, "Review Islands…"),
                                (copper::Mode::Combine, "Combine Selected Polygons…"),
                                (copper::Mode::Subtract, "Subtract Polygons From Selected…"),
                            ] {
                                self.copper_button(ui, mode, text, Some(z.id));
                            }
                            for label in [
                                "Properties…",
                                "Repour Selected",
                                if z.shelved { "Restore" } else { "Shelve" },
                            ] {
                                if ui.button(label).clicked() {
                                    ui.close();
                                    if label == "Repour Selected" {
                                        self.repour();
                                    } else {
                                        self.polygons = Manager {
                                            open: true,
                                            draft: Some(z.clone()),
                                            original: Some(z.clone()),
                                            ..Default::default()
                                        };
                                        if label != "Properties…" {
                                            if let Some(q) = &mut self.polygons.draft {
                                                q.shelved = !q.shelved;
                                            }
                                            self.apply_polygon(false);
                                        }
                                    }
                                }
                            }
                        });
                    }
                });
            }
            return false;
        }
        let m = &mut self.polygons;
        let Some(z) = &mut m.draft else {
            return false;
        };
        let key = |k| ui.input(|i| i.key_pressed(k));
        let esc = key(egui::Key::Escape);
        if esc && (m.editing || z.outline.len() < 3) {
            self.polygons = Manager::default();
            self.status = "Polygon edit cancelled".into();
            return true;
        }
        let cursor = r.hover_pos().map(|pos| v.native(pos, self.grid));
        let mut finish = r.secondary_clicked() || esc;
        if m.drawing {
            if key(egui::Key::Backspace) {
                z.outline.pop();
            }
            if (r.clicked() || key(egui::Key::Enter))
                && let Some(at) = cursor
            {
                if z.outline.len() >= 3 && z.outline.first() == Some(&at) {
                    finish = true;
                } else if z.outline.last() != Some(&at) {
                    z.outline.push(at);
                }
            }
            if finish && z.outline.len() < 3 {
                self.polygons = Manager::default();
                self.status = "Polygon placement cancelled".into();
                return true;
            }
        } else {
            if let Some(pos) = r.hover_pos() {
                let n = z.outline.len();
                let corner = z
                    .outline
                    .iter()
                    .position(|&q| v.screen(q).distance(pos) < 9.);
                if key(egui::Key::Delete)
                    && n > 3
                    && m.vertex.is_none()
                    && let Some(i) = corner
                {
                    z.outline.remove(i);
                } else if r.clicked()
                    && corner.is_none()
                    && let Some(at) = cursor
                    && let Some(i) = (0..n).find(|&i| {
                        primitive::segment_distance(
                            [v.screen(z.outline[i]), v.screen(z.outline[(i + 1) % n])],
                            pos,
                        ) < 7.
                    })
                {
                    z.outline.insert(i + 1, at);
                }
            }
            if r.drag_started()
                && let Some(at) = ui.input(|i| i.pointer.press_origin())
            {
                m.vertex = z
                    .outline
                    .iter()
                    .position(|&a| v.screen(a).distance(at) < 9.);
            }
            if let Some(j) = m.vertex
                && let Some(at) = cursor
            {
                z.outline[j] = at;
            }
            if r.drag_stopped() {
                m.vertex = None;
            }
        }
        let mut path: Vec<_> = z.outline.iter().map(|&a| v.screen(a)).collect();
        for &q in &path {
            p.circle_filled(q, 4., Color32::WHITE);
        }
        if m.drawing
            && let Some(at) = cursor
        {
            path.push(v.screen(at));
        }
        if path.len() > 1 {
            p.add(egui::Shape::closed_line(
                path,
                Stroke::new(2., Color32::YELLOW),
            ));
        }
        if finish {
            self.apply_polygon(false);
        }
        true
    }
    pub(super) fn paint_pours(&self, p: &egui::Painter, s: &ProjectState, v: &View) {
        let options = self.pcb_options();
        let fills = eda_engine::pours::fill(s);
        for layer in stack::paint_order(s, options) {
            let bit = layer.bit();
            for island in fills.iter().filter(|i| i.bit == bit) {
                let color = options
                    .color(layer, options.net_color(layer, Some(island.net)))
                    .gamma_multiply(0.54);
                let mut mesh = egui::Mesh::default();
                for &[x, y] in island.contours.iter().flatten() {
                    mesh.colored_vertex(
                        v.screen(Point::new(x.round() as i64, y.round() as i64)),
                        color,
                    );
                }
                mesh.indices
                    .extend(island.triangles.iter().map(|i| *i as u32));
                p.add(egui::Shape::mesh(mesh));
            }
            self.paint_fixed(p, s, v, layer);
            for z in s
                .pcb
                .board
                .pours
                .polygons
                .iter()
                .filter(|z| !z.shelved && z.layer == layer)
            {
                let color = if matches!(z.zone, Zone::Pour(_)) {
                    pcb_copper_color(layer)
                } else {
                    Color32::LIGHT_RED
                };
                p.add(egui::Shape::closed_line(
                    z.outline.iter().map(|&at| v.screen(at)).collect(),
                    Stroke::new(1., color),
                ));
                for hole in &z.voids {
                    p.add(egui::Shape::closed_line(
                        hole.iter().map(|&at| v.screen(at)).collect(),
                        Stroke::new(1., color),
                    ));
                }
            }
        }
    }
}
