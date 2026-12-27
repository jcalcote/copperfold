use super::*;
use crate::desktop::surface;
use eda_model::pcb::{Connect, Hatch, Polygon, PourMode, Zone};

#[derive(Default)]
pub(super) struct Manager {
    open: bool,
    revision: Option<ProjectRevision>,
    anchor: Option<Point>,
    moving: bool,
    paused: bool,
    style: Option<CornerStyle>,
    reverse: bool,
    single: bool,
    warning: String,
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
impl Manager {
    pub(super) fn panning(&self) -> bool {
        !self.paused
            && (self.drawing || self.editing && (self.vertex.is_some() || self.anchor.is_some()))
    }

    pub(super) fn cancel_drag(&mut self) {
        if self.editing {
            *self = Default::default();
        }
    }
}
fn length(ui: &mut egui::Ui, n: &mut i64, name: &str) {
    let mut v = *n as f64 / NATIVE_PER_MM as f64;
    ui.label(name);
    let range = if matches!(name, "Track Width" | "Grid Size" | "Min Prim Length") {
        -10000.0..=10000.0
    } else {
        0.0..=100.0
    };
    if ui
        .add(
            egui::DragValue::new(&mut v)
                .range(range)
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
fn hatch_sample(ui: &mut egui::Ui, p: &eda_model::pcb::PourPattern) {
    let (r, response) = ui.allocate_exact_size(egui::vec2(90., 30.), egui::Sense::hover());
    response.on_hover_text("Hatch direction and width relative to grid spacing. Inspect the board after Apply for actual contacts and clearances.");
    let painter = ui.painter_at(r);
    painter.rect_filled(r, 0., Color32::from_rgb(23, 29, 36));
    let w = (12. * p.track_width as f32 / p.grid_size.max(1) as f32).clamp(1., 12.);
    for angle in match p.hatch {
        Hatch::Grid45 => &[45_f32, -45.][..],
        Hatch::Grid90 => &[0., 90.],
        Hatch::Horizontal => &[0.],
        Hatch::Vertical => &[90.],
        Hatch::Angled(_) => return,
    } {
        let axis = egui::Vec2::angled(angle.to_radians());
        for i in -4..=4 {
            let center = r.center() + axis.rot90() * (i as f32 * 12.);
            painter.line_segment(
                [center - axis * 60., center + axis * 60.],
                egui::Stroke::new(w, Color32::GOLD),
            );
        }
    }
}

fn preview(ui: &mut egui::Ui, z: &Polygon, s: &ProjectState) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 152.), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2., Color32::from_rgb(23, 29, 36));
    let bounds =
        s.pcb
            .board
            .outline
            .iter()
            .chain(&z.outline)
            .fold(egui::Rect::NOTHING, |mut r, p| {
                r.extend_with(egui::pos2(p.x as f32, -(p.y as f32)));
                r
            });
    let scale =
        ((rect.width() - 15.) / bounds.width()).min((rect.height() - 15.) / bounds.height());
    if !scale.is_finite() || scale <= 0. {
        return;
    }
    let draw = |points: &[Point], color| {
        if points.len() >= 3 {
            painter.add(egui::Shape::closed_line(
                points
                    .iter()
                    .map(|p| {
                        rect.center()
                            + (egui::pos2(p.x as f32, -(p.y as f32)) - bounds.center()) * scale
                    })
                    .collect(),
                egui::Stroke::new(1.5, color),
            ));
        }
    };
    draw(&s.pcb.board.outline, Color32::GRAY);
    draw(&z.outline, Color32::GOLD);
    for hole in &z.voids {
        draw(hole, Color32::LIGHT_RED);
    }
}
fn source(ui: &mut egui::Ui, z: &Polygon, s: &ProjectState) {
    let Zone::Pour(net) = z.zone else {
        return;
    };
    if let Some(metadata) = &z.kicad {
        ui.weak("Isolated zones retain all fragments. Removal and area limits affect only floating fragments of connected zones.");
        ui.collapsing("KiCad source settings", |ui| {
            ui.weak("Original values for review. Native settings above govern repour.");
            if let Some(id) = metadata.uuid {
                ui.label(format!("Tie order by UUID {id}"));
            }
            ui.label(format!(
                "Corner tolerance {} nm",
                metadata.max_error_nm.unwrap_or(5000)
            ));
            for (key, value) in &metadata.controls {
                ui.label(format!("{key}  {value}"));
            }
        });
    }
    ui.collapsing("Effective pad connections", |ui| {
        ui.weak("Priority from highest to lowest is component rule, pad, footprint, polygon.");
        egui::ScrollArea::vertical()
            .id_salt("pad-connections")
            .max_height(145.)
            .show(ui, |ui| {
                let lands: std::collections::HashMap<_, _> = s
                    .footprints
                    .footprints
                    .iter()
                    .flat_map(|f| {
                        f.pads
                            .iter()
                            .map(move |p| (p.id, (p, f.details.zone_connect)))
                    })
                    .collect();
                let owners: std::collections::HashMap<_, _> =
                    s.pcb.components.iter().map(|c| (c.id, c)).collect();
                for pad in s.pcb.pads.iter().filter(|p| p.net_id == Some(net)) {
                    let Some(&(land, fp)) = lands.get(&pad.footprint_pad_id) else {
                        continue;
                    };
                    let Some(c) = owners.get(&pad.component_id) else {
                        continue;
                    };
                    let rule = z.relief.get(&c.id);
                    let style = rule
                        .map(|v| v.style)
                        .or(land.zone_style(fp))
                        .or(if land.drill == 0 { z.surface } else { None })
                        .unwrap_or(z.pads);
                    let name = match style {
                        Connect::None => "None",
                        Connect::Thermal => "Relief",
                        Connect::Direct => "Direct",
                    };
                    let via = if rule.is_some() {
                        "Component"
                    } else if land.zone_connect.is_some() {
                        "Pad"
                    } else if fp.is_some() {
                        "Footprint"
                    } else {
                        "Polygon"
                    };
                    let code =
                        |n: Option<u16>| n.map_or_else(|| "–".to_string(), |v| v.to_string());
                    ui.label(format!(
                        "{}-{}   {name} · {via}   (pad {}, footprint {})",
                        c.designator,
                        pad.number,
                        code(land.zone_connect),
                        code(fp)
                    ));
                    if style == Connect::Thermal {
                        let gap = rule.map(|v| v.gap).or(land.zone_rules.gap).unwrap_or(z.gap);
                        let width = rule
                            .map(|v| v.width)
                            .or(land.zone_rules.width)
                            .unwrap_or(z.width);
                        ui.weak(format!(
                            "Target gap {:.4} mm · width {:.4} mm",
                            gap as f64 * 0.00000254,
                            width as f64 * 0.00000254
                        ));
                    }
                }
            });
    });
}
fn settings(ui: &mut egui::Ui, z: &mut Polygon, s: &ProjectState) {
    ui.horizontal(|ui| {
        ui.label("Name");
        ui.text_edit_singleline(&mut z.name);
    });
    ui.horizontal_wrapped(|ui| {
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
                    .map_or(if net.is_nil() { "No Net" } else { "Choose net" }, |n| {
                        n.name.as_str()
                    }),
            )
            .show_ui(ui, |ui| {
                if z.kicad.is_some() {
                    ui.selectable_value(net, Id::nil(), "No Net");
                }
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
                if let Hatch::Angled(a) = &mut pattern.hatch {
                    ui.label("Grid angle");
                    let mut value = f64::from(*a) * 1e-6;
                    if ui
                        .add(
                            egui::DragValue::new(&mut value)
                                .suffix("°")
                                .range(-360.0..=360.),
                        )
                        .changed()
                    {
                        *a = (value * 1e6).round() as i32;
                    }
                    ui.end_row();
                }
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
                if z.kicad.is_none() && !net.is_nil() {
                    ui.label("Pattern preview");
                    hatch_sample(ui,pattern);
                    ui.end_row();
                    ui.label("Hatch connections");
                    ui.checkbox(&mut pattern.automatic_links, "Automatic pad and via links")
                        .on_hover_text("Join lands to nearby hatch tracks on repour. Relief adds a band and spokes. None stays isolated.");
                    ui.end_row();
                    if !pattern.automatic_links {
                        ui.weak("Legacy pattern");
                        ui.weak("Enable links to bridge openings on Apply.");
                        ui.end_row();
                    }
                }
            }
            if z.pattern.hatch_windows(z.kicad.is_some()) {
                length(ui, &mut z.neck, "Min Thickness");
            } else {
                length(ui, &mut z.pattern.min_length, "Min Prim Length");
            }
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
        if z.kicad.is_some()
            || z.surface == Some(Connect::Thermal)
            || [z.pads, z.vias].contains(&Connect::Thermal)
        {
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
        use eda_model::pcb::SameNet;
        ui.label("Pour over same net");
        ui.horizontal(|ui| {
            if z.same_net.is_none() {
                ui.label("Legacy");
            }
            for (label, mode) in [
                ("None", SameNet::None),
                ("Polygons Only", SameNet::PolygonsOnly),
                ("All", SameNet::All),
            ] {
                ui.selectable_value(&mut z.same_net, Some(mode), label);
            }
        });
        ui.end_row();
        ui.label("Islands");
        ui.checkbox(&mut z.remove_dead, "Remove dead copper");
        ui.end_row();
        if z.same_net.is_some() && z.kicad.is_none() || !z.remove_dead {
            let scale = (NATIVE_PER_MM as f64).powi(2);
            let mut v = z.min_area as f64 / scale;
            ui.label(if z.kicad.is_some() {
                "Min floating area"
            } else if z.same_net.is_some() {
                "Minimum area"
            } else {
                "Minimum dead area"
            });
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
impl Manager {
    fn selected(z: &Polygon, revision: Option<ProjectRevision>) -> Self {
        Self {
            draft: Some(z.clone()),
            original: Some(z.clone()),
            revision,
            ..Default::default()
        }
    }
}
pub(super) fn edge(points: &[Point], v: &View, pos: Pos2) -> Option<usize> {
    (0..points.len()).find(|&i| {
        primitive::segment_distance(
            [
                v.screen(points[i]),
                v.screen(points[(i + 1) % points.len()]),
            ],
            pos,
        ) < 6.
    })
}

impl DesktopApp {
    pub(super) fn polygon_at<'a>(
        &self,
        s: &'a ProjectState,
        v: &View,
        pos: Pos2,
    ) -> Option<&'a Polygon> {
        if !self.pcb_ui.filter.polygons || !self.pick_layer(self.layer) {
            return None;
        }
        let point = v.native(pos, 0.).into();
        let fills = eda_engine::pours::fill(s);
        s.pcb
            .board
            .pours
            .polygons
            .iter()
            .rev()
            .filter(|z| !z.shelved && z.layer == self.layer && self.allows(z.id))
            .filter_map(|z| {
                let boundary = edge(&z.outline, v, pos).is_some()
                    || z.voids.iter().any(|r| edge(r, v, pos).is_some());
                let hit = boundary
                    || if matches!(z.zone, Zone::Pour(_)) {
                        fills.iter().any(|i| {
                            i.polygon == z.id
                                && i.contours
                                    .iter()
                                    .filter(|ring| {
                                        eda_engine::geometry::inside_polygon(
                                            point,
                                            &ring
                                                .iter()
                                                .map(|&[x, y]| eda_engine::geometry::P { x, y })
                                                .collect::<Vec<_>>(),
                                        )
                                    })
                                    .count()
                                    % 2
                                    == 1
                        })
                    } else {
                        eda_engine::geometry::inside_polygon(
                            point,
                            &z.outline
                                .iter()
                                .copied()
                                .map(Into::into)
                                .collect::<Vec<_>>(),
                        )
                    };
                hit.then_some((boundary, z))
            })
            .max_by_key(|(boundary, z)| (*boundary, z.priority))
            .map(|(_, z)| z)
    }
    pub(super) fn polygon_delete(&mut self, ui: &egui::Ui) -> bool {
        if self.tab != Tab::Pcb
            || self.tool != Tool::Select
            || self.polygon_active()
            || self.polygons.open
            || ui.ctx().egui_wants_keyboard_input()
            || !ui.input(|i| i.key_pressed(egui::Key::Delete))
        {
            return false;
        }
        let Some(z) = self.state.as_ref().and_then(|s| {
            s.pcb.board.pours.polygons.iter().find(|z| {
                Some(z.id) == self.selection.single()
                    && !z.shelved
                    && self.pick_layer(z.layer)
                    && self.allows(z.id)
            })
        }) else {
            return false;
        };
        self.polygons = Manager::selected(z, self.revision);
        self.apply_polygon(true);
        true
    }
    pub(super) fn polygon_pick(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        v: &View,
        s: &ProjectState,
    ) -> bool {
        let drag = r.drag_started_by(egui::PointerButton::Primary);
        if !(drag || r.clicked())
            || self.tool != Tool::Select
            || self.dragging
            || self.polygons.open
            || self.pcb_ui.setting_origin
            || self.pcb_ui.pickup.command.is_some()
            || self.pcb_ui.pickup.connection.is_some()
            || s.pcb.board.pours.polygons.is_empty()
        {
            return false;
        }
        let Some(pos) = (if drag {
            ui.input(|i| i.pointer.press_origin())
        } else {
            r.hover_pos()
        }) else {
            return false;
        };
        let Some(z) = self.polygon_at(s, v, pos) else {
            return false;
        };
        if !self.admit("Polygon", drag && self.selection.contains(z.id))
            || !self.primary_candidates(s, v, pos).is_empty()
        {
            return false;
        }
        let selected = self.selection.single() == Some(z.id);
        let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
        let corner = z
            .outline
            .iter()
            .position(|&a| v.screen(a).distance(pos) < 8.);
        if drag && !selected && !ctrl {
            return false;
        }
        if !drag && ui.input(|i| i.modifiers.shift) {
            if self.selection.contains(z.id) {
                self.selection.ids.retain(|id| *id != z.id);
            } else {
                self.selection.ids.push(z.id);
            }
            self.status = format!(
                "{} selected · Polygon Actions uses the first selection as base",
                self.selection.ids.len()
            );
            return true;
        }
        self.selection.replace(Some(z.id));
        self.status = format!(
            "{} · Drag body or vertex · Ctrl+edge inserts · Double-click for Properties",
            z.name
        );
        if r.double_clicked() {
            self.polygons = Manager::selected(z, self.revision);
            self.polygons.open = true;
        } else if ctrl
            && corner.is_none()
            && let Some(i) = edge(&z.outline, v, pos)
        {
            self.polygons = Manager::selected(z, self.revision);
            self.polygons
                .draft
                .as_mut()
                .unwrap()
                .outline
                .insert(i + 1, v.native(pos, self.grid));
            self.polygons.editing = true;
            self.polygons.vertex = Some(i + 1);
            self.status = "Drag new corner · Right-click finishes · Esc cancels".into();
        } else if drag {
            self.polygons = Manager::selected(z, self.revision);
            self.polygons.editing = true;
            self.polygons.vertex = corner;
            if corner.is_none() {
                self.polygons.anchor = Some(v.native(pos, self.grid));
            }
            self.status = "Release to position · Right-click finishes · Esc cancels".into();
        }
        true
    }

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
                    revision: self.revision,
                    draft: Some(z),
                    ..Default::default()
                };
                ui.close();
            }
        }
    }
    pub(super) fn split_menu(&mut self, ui: &mut egui::Ui) {
        for (name, current) in [
            ("Rebuild Split Planes on Current Layer", true),
            ("Rebuild Split Planes on All Layers", false),
        ] {
            if ui.button(name).clicked()
                && let Some(s) = &self.state
            {
                ui.close();
                let mask = s
                    .pcb
                    .board
                    .stack
                    .iter()
                    .filter(|r| r.plane.is_some() && (!current || r.layer == self.layer))
                    .fold(0, |m, r| m | r.layer.bit());
                if mask == 0 {
                    self.status = "No assigned plane in this scope".into();
                    return;
                }
                let before = eda_engine::pours::fill(s);
                eda_engine::pours::invalidate();
                let after = eda_engine::pours::fill(s);
                self.ratsnest = ratsnest(s);
                let checked = after.iter().filter(|i| i.bit & mask != 0);
                let rebuilt = checked.clone().fold(0, |bits, i| bits | i.bit);
                self.status = if rebuilt != mask || checked.clone().any(|i| i.triangles.is_empty())
                {
                    "Rebuild needs review · empty or undrawable plane"
                } else if before
                    .iter()
                    .filter(|i| i.bit & mask != 0)
                    .map(|i| (&i.polygon, &i.contours))
                    .eq(checked.map(|i| (&i.polygon, &i.contours)))
                {
                    "Split planes rebuilt · copper already current"
                } else {
                    "Split planes rebuilt · check airwires"
                }
                .into();
            }
        }
    }
    pub(super) fn split_panel(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.state else { return };
        let fills = eda_engine::pours::fill(s);
        let mut activate = None;
        let pads: HashSet<_> = s.pcb.terminal_pad_ids().collect();
        for row in s.pcb.board.stack.iter().filter(|r| r.plane.is_some()) {
            ui.heading(s.pcb.board.title(row.layer));
            let parent = eda_engine::pours::plane_id(s.pcb.board.id, row.layer.bit());
            let regions = std::iter::once((parent, row.plane.unwrap(), "Parent")).chain(
                s.pcb
                    .board
                    .pours
                    .polygons
                    .iter()
                    .filter_map(|z| match z.zone {
                        Zone::Pour(net) if !z.shelved && z.layer == row.layer => {
                            Some((z.id, net, z.name.as_str()))
                        }
                        _ => None,
                    }),
            );
            for (id, net, name) in regions {
                let selected = self.selection.single() == Some(id);
                let contacts: HashSet<_> = fills
                    .iter()
                    .filter(|i| i.polygon == id)
                    .flat_map(|i| i.contacts.intersection(&pads))
                    .collect();
                let response = ui.selectable_label(
                    selected,
                    format!(
                        "{} · {} · {} pads",
                        name,
                        fixed::label(s, Some(net)),
                        contacts.len()
                    ),
                );
                if response.clicked() {
                    activate = Some(row.layer);
                    self.selection.replace(Some(id));
                }
                if selected {
                    for pad in s.pcb.pads.iter().filter(|p| contacts.contains(&p.id)) {
                        if let Some(c) = s.pcb.components.iter().find(|c| c.id == pad.component_id)
                        {
                            ui.label(format!("{}-{}", c.designator, pad.number));
                        }
                    }
                }
                if response.double_clicked() || selected && ui.button("Properties…").clicked() {
                    if id == parent {
                        if let Some(r) = self.revision {
                            self.pcb_ui.plane = Some((row.layer, net, r));
                        }
                    } else if let Some(z) = s.pcb.board.pours.polygons.iter().find(|z| z.id == id) {
                        self.polygons = Manager::selected(z, self.revision);
                        self.polygons.open = true;
                    }
                }
            }
        }
        if let Some(layer) = activate {
            self.activate_layer(layer);
        }
    }
    fn repour(&mut self) {
        self.repour_scope(None);
    }
    fn repour_scope(&mut self, selected: Option<Id>) {
        if let Some(s) = &self.state
            && s.pcb.board.land_policies.values().any(|p| {
                matches!(
                    p.mode,
                    eda_model::pcb::LandMode::Connected | eda_model::pcb::LandMode::KeepEnds
                )
            })
        {
            let revision = self.revision;
            if !self.execute_result(Command::RepourPolygons { selected }) {
                return;
            }
            if self.polygons.revision == revision {
                self.polygons.revision = self.revision;
            }
        }
        eda_engine::pours::invalidate();
        if let Some(s) = &self.state {
            let n = eda_engine::pours::fill(s).len();
            self.ratsnest = ratsnest(s);
            self.status = format!("Repoured · {n} copper islands");
        }
    }
    pub(super) fn polygon_tools(&mut self, ui: &mut egui::Ui) {
        if ui.button("Polygon Manager…").clicked() && !self.polygons.open {
            self.reset_editor_interaction();
            self.polygons.open = true;
            self.polygons.revision = self.revision;
            ui.close();
        }
        self.copper_button(ui, copper::Mode::Inspect, "Islands and Pour Order…", None);
        let selected = self.state.as_ref().is_some_and(|s| {
            s.pcb
                .board
                .pours
                .polygons
                .iter()
                .any(|z| Some(z.id) == self.selection.single())
        });
        if ui
            .add_enabled(selected, egui::Button::new("Repour Selected"))
            .clicked()
        {
            self.repour_scope(self.selection.single());
            ui.close();
        }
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
        if self.polygons.revision != self.revision
            || polygons.iter().find(|p| p.id == z.id) != self.polygons.original.as_ref()
        {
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
            self.status =
                "Invalid polygon · Correct corners or press Backspace while drawing".into();
            return;
        }
        if !delete && self.polygons.original.as_ref() == Some(&z) {
            self.polygons = Manager::default();
            self.status = "Polygon unchanged".into();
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
            self.selection.replace((!delete).then_some(id));
            self.status = if check_fill && self.state.as_ref().is_some_and(|s| {
                !eda_engine::pours::fill(s).iter().any(|i| i.polygon == id)
            }) {
                "No copper retained · check dead copper removal, edge clearance and minimum length in Polygon Manager"
            } else {
                "Polygons updated · copper repoured"
            }.into();
        } else {
            self.polygons.warning = self.status.clone();
            if self.polygons.drawing {
                self.polygons.drawing = false;
                self.polygons.paused = true;
                self.polygons.open = true;
            }
        }
    }
    pub(super) fn polygon_window(&mut self, ctx: &egui::Context) {
        if self.tab != Tab::Pcb || !self.polygons.open {
            return;
        }
        let Some(s) = &self.state else { return };
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input() {
            self.polygons = Manager::default();
            self.status = "Polygon edit cancelled".into();
            return;
        }
        let mut open = true;
        let mut action = "";
        let manager = &mut self.polygons;
        surface::tool("Polygon Manager")
            .vscroll(true)
            .open(&mut open)
            .default_width((ctx.content_rect().width() - 96.).clamp(435., 900.))
            .default_height((ctx.content_rect().height() - 120.).clamp(260., 680.))
            .resizable(true)
            .show(ctx, |ui| {
                let all = &s.pcb.board.pours.polygons;
                let fills = eda_engine::pours::fill(s);
                if ui
                    .add_enabled(
                        manager.original == manager.draft,
                        egui::Button::new("Review islands, order and via fields…"),
                    )
                    .clicked()
                {
                    action = "review";
                }

                if manager.revision != self.revision && manager.draft.is_some() {
                    manager.warning = "Project changed · Cancel and reopen to refresh".into();
                }
                ui.horizontal(|ui| {
                    if manager.original.is_some() && ui.button("Repour Selected").clicked() {
                        action = "repour selected";
                    }
                    if ui.button("Repour All").clicked() {
                        action = "repour";
                    }
                });
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(if manager.warning.is_empty() {
                            " "
                        } else {
                            &manager.warning
                        })
                        .color(Color32::LIGHT_RED),
                    )
                    .truncate(),
                );
                if manager.draft.is_none() && all.is_empty() {
                    ui.label("Use Place → Polygon Pour to draw an outline.");
                }
                let wide = ui.available_width() >= 850.;
                let mut contents = |ui: &mut egui::Ui| {
                    ui.vertical(|ui| {
                        if wide {
                            ui.set_width(382.);
                        }
                        egui::ScrollArea::vertical()
                            .id_salt("polygon-list")
                            .max_height(if wide { 290. } else { 145. })
                            .show(ui, |ui| {
                                let mut list: Vec<_> = all.iter().collect();
                                list.sort_by_key(|z| z.pour_order());
                                for z in list {
                                    let net = match z.zone {
                                        Zone::Pour(id) if id.is_nil() => "No Net",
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
                                        if manager.original != manager.draft {
                                            manager.warning =
                                        "Apply or Cancel your changes before selecting another row"
                                            .into();
                                            continue;
                                        }
                                        manager.revision = self.revision;
                                        manager.warning.clear();
                                        manager.draft = Some(z.clone());
                                        manager.original = Some(z.clone());
                                    }
                                }
                            });
                        if wide && let Some(z) = &manager.draft {
                            preview(ui, z, s);
                        }
                    });
                    ui.vertical(|ui| {
                        if let Some(z) = &mut manager.draft {
                            let locked = manager.original.as_ref().is_some_and(|p| p.locked);
                            ui.separator();
                            ui.horizontal(|ui| {
                                if manager.paused {
                                    if ui.button("Resume Placement").clicked() {
                                        action = "draw";
                                    }
                                } else if manager.original.is_none() && z.outline.is_empty() {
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
                                    if ui
                                        .add_enabled(!locked, egui::Button::new("Edit Vertices"))
                                        .clicked()
                                    {
                                        action = "edit";
                                    }
                                    if manager.original.is_some()
                                        && ui
                                            .add_enabled(!locked, egui::Button::new("Delete"))
                                            .clicked()
                                    {
                                        action = "delete";
                                    }
                                }
                                if ui.button("Cancel").clicked() {
                                    action = "cancel";
                                }
                            });
                            if manager.original.as_ref().is_some_and(|o| o.zone != z.zone) {
                                ui.colored_label(
                            Color32::YELLOW,
                            "Changing net may disconnect pads. Check airwires after rebuilding.",
                        );
                            }
                            ui.checkbox(&mut z.locked, "Locked");
                            if locked {
                                ui.weak("Clear Locked and Apply before editing.");
                            }
                            ui.add_enabled_ui(!locked, |ui| settings(ui, z, s));
                            source(ui, z, s);
                            if let Some(error) = z.pattern_error() {
                                ui.colored_label(Color32::LIGHT_RED, error);
                            } else if z.pattern.mode == PourMode::Hatched
                                && z.pattern.track_width >= z.pattern.grid_size
                            {
                                ui.label(if z.pattern.hatch_windows(z.kicad.is_some()) {
                                    "Tracks meet or overlap. No openings remain."
                                } else {
                                    "Tracks meet or overlap. Min Prim Length still filters each span."
                                });
                            } else if z.kicad.is_none()
                                && z.pattern.mode != PourMode::Solid
                                && z.remove_dead
                            {
                                ui.label(if z.same_net.is_some() {
                                    "Remove dead copper hides islands without a path to a pad."
                                } else {
                                    "Legacy removal requires a same-net contact."
                                });
                            }
                        }
                    });
                };
                if wide {
                    ui.horizontal_top(contents);
                } else {
                    contents(ui);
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
                manager.paused = false;
                let layer = manager.draft.as_ref().unwrap().layer;
                manager.drawing = action == "draw";
                manager.editing = !manager.drawing;
                self.status = if manager.drawing {
                    "Click corners · Backspace removes · Right-click or Esc closes"
                } else {
                    "Drag corners · Click edge to insert · Delete hovered corner · Right-click finishes · Esc cancels"
                }
                .into();
                self.activate_layer(layer);
            }
            "apply" | "delete" => self.apply_polygon(action == "delete"),
            "repour selected" => {
                let selected = manager.original.as_ref().map(|z| z.id);
                self.repour_scope(selected);
            }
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
                if self.room_canvas(ui, r, p, v, s) {
                    return true;
                }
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
                                protect_locked: self.preferences.routing.protect_locked,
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
                    self.polygons.context = r
                        .hover_pos()
                        .and_then(|at| self.polygon_at(s, v, at))
                        .map(|z| z.id);
                }
                self.drc_cursor(ui, r, v);
                r.context_menu(|ui| {
                    self.room_context(ui,s,v);self.fixed_context(ui,s,v);
                    if self.physical_ui.picking.is_none(){
                        self.rule_context(ui,s,v);
                    }
                    self.drc_context(ui, v);
                    self.selection_context(ui, s, v);
                    self.selected_path(ui,s);
                    ui.menu_button("Pin/Part Swapping",|ui|self.interactive_swaps(ui));
                    self.union_menu(ui, s, v);
                    self.align_menu(ui);
                    if let Some(id) = self.polygons.component_context {
                        ui.menu_button("Component Actions", |ui| {
                            if ui.button("Auto Route Component").clicked() {
                                self.batch_component(id);
                                ui.close();
                            }
                            if let Some(c) = s.pcb.components.iter().find(|c| c.id == id) {
                                for (label, drag) in
                                    [("Move Component", false), ("Drag Component", true)]
                                {
                                    if ui.button(label).clicked() {
                                        self.pickup_part(c, drag); if let Some(pos)=self.selection.wire_context{self.set_pickup_anchor(c,s,v,pos);}
                                        ui.close();
                                    }
                                }
                            }
                            if ui.button("Configure Pin/Part Swapping…").clicked() {
                                self.configure_part_swap(id, true);
                                ui.close();
                            }
                            self.layout_button(
                                ui,
                                layout_tools::Mode::Fanout,
                                "Fanout Component…",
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
                    if self.polygons.context.is_none() && let Some(pos)=self.selection.wire_context && eda_engine::pours::plane_at(s,self.layer,v.native(pos,0.)).is_some(){
                        let id=eda_engine::pours::plane_id(s.pcb.board.id,self.layer.bit());
                        ui.menu_button("Polygon Actions",|ui|self.copper_button(ui,copper::Mode::Inspect,"Review Islands…",Some(id)));
                    }
                    self.cutout_actions(ui);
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
                                "Properties…","Polygon Manager…","Edit Vertices","Move Polygon","Delete",
                                "Repour Selected",
                                if z.shelved { "Restore" } else { "Shelve" },
                            ] {
                                if ui.button(label).clicked() {
                                    ui.close();
                                    if label == "Repour Selected" {
                                        self.repour_scope(Some(z.id));
                                    } else {
                                        let anchor=self.selection.wire_context.map(|pos|v.native(pos,self.grid));
                                        self.selection.replace(Some(z.id));
                                        self.polygons=Manager::selected(z,self.revision);
                                        match label {
                                            "Properties…"|"Polygon Manager…"=>self.polygons.open=true,
                                            "Edit Vertices"|"Move Polygon"=>{
                                                self.polygons.editing=true;
                                                self.polygons.moving=label=="Move Polygon";
                                                if self.polygons.moving{self.polygons.anchor=anchor;}
                                                self.status=if self.polygons.moving{"Click to place · Esc to cancel"}else{"Drag corners · Ctrl+edge inserts · Delete hovered corner · Right-click finishes · Esc cancels"}.into();
                                            }
                                            "Delete"=>self.apply_polygon(true),
                                            _=>{
                                                self.polygons.draft.as_mut().unwrap().shelved = !z.shelved;
                                                self.apply_polygon(false);
                                            }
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
        // The interactive branch returns before the normal component pass.
        // Paint lands and component artwork beneath the draft and handles.
        draw_pcb_components(p, s, v, &self.selection, self.pcb_options());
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
        let cursor = self.navigation.hover(r).map(|pos| v.native(pos, self.grid));
        let mut finish = r.secondary_clicked() || esc;
        let mut preview = vec![];
        let mut ghost = None;
        if m.drawing {
            if key(egui::Key::Tab) {
                m.paused = true;
                m.drawing = false;
                m.open = true;
                return true;
            }
            let style = m.style.get_or_insert(CornerStyle::Track45);
            if key(egui::Key::Space) {
                if ui.input(|i| i.modifiers.shift) {
                    *style = style.next();
                } else {
                    m.reverse = !m.reverse;
                }
            }
            if key(egui::Key::Num1) {
                m.single = !m.single;
            }
            if key(egui::Key::Backspace) {
                z.outline.pop();
            }
            if let Some(at) = cursor {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                p.circle_stroke(v.screen(at), 5., Stroke::new(1., Color32::WHITE));
                p.text(
                    v.screen(at) + Vec2::new(12., 10.),
                    egui::Align2::LEFT_TOP,
                    format!(
                        "{} · {} · Shift+Space mode · Space bend · 1 edges · Tab properties",
                        style.label(),
                        if m.single { "One edge" } else { "Two edges" }
                    ),
                    egui::FontId::proportional(12.),
                    Color32::WHITE,
                );
                let closing = z.outline.len() >= 3 && z.outline.first() == Some(&at);
                preview = if closing || finish {
                    vec![]
                } else if let Some(&last) = z.outline.last() {
                    corner_path(last, at, *style, !m.reverse)
                } else {
                    vec![at]
                };
                if m.single && preview.len() == 2 {
                    ghost = preview.pop();
                }
                if r.clicked() || key(egui::Key::Enter) {
                    if closing {
                        finish = true;
                    } else {
                        z.outline.append(&mut preview);
                    }
                }
            }
            if finish && z.outline.len() < 3 {
                self.polygons = Manager::default();
                self.status = "Polygon placement cancelled".into();
                return true;
            }
        } else if let Some(anchor) = m.anchor {
            if let (Some(at), Some(original)) = (cursor, &m.original) {
                for (q, a) in z
                    .outline
                    .iter_mut()
                    .chain(z.voids.iter_mut().flatten())
                    .zip(
                        original
                            .outline
                            .iter()
                            .chain(original.voids.iter().flatten()),
                    )
                {
                    *q = Point::new(a.x + at.x - anchor.x, a.y + at.y - anchor.y);
                }
                finish |= m.moving && (r.clicked() || key(egui::Key::Enter));
            }
            if !m.moving && r.drag_stopped() {
                m.anchor = None;
            }
        } else {
            if let Some(pos) = self.navigation.hover(r) {
                let n = z.outline.len();
                let corner = z
                    .outline
                    .iter()
                    .position(|&q| v.screen(q).distance(pos) < 9.);
                if key(egui::Key::Delete)
                    && n > 3
                    && let Some(i) = m.vertex.or(corner)
                {
                    z.outline.remove(i);
                    m.vertex = None;
                } else if r.clicked() && m.vertex.is_some() {
                    if let (Some(i), Some(at)) = (m.vertex.take(), cursor) {
                        z.outline[i] = at;
                    }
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
                    if ui.input(|i| i.modifiers.command || i.modifiers.ctrl) {
                        m.vertex = Some(i + 1);
                    }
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
        path.extend(preview.iter().map(|&a| v.screen(a)));
        if let (Some(q), Some(last)) = (ghost, path.last()) {
            p.line_segment([*last, v.screen(q)], Stroke::new(1., Color32::LIGHT_GRAY));
        }
        for ring in &z.voids {
            p.add(egui::Shape::closed_line(
                ring.iter().map(|&a| v.screen(a)).collect(),
                Stroke::new(2., Color32::YELLOW),
            ));
        }
        if path.len() > 1 {
            let points: Vec<_> = z.outline.iter().chain(&preview).copied().collect();
            let invalid = points.len() >= 3 && !eda_engine::board_shape::valid_outline(&points);
            let color = if invalid {
                Color32::LIGHT_RED
            } else {
                Color32::YELLOW
            };
            p.line_segment([path[0], *path.last().unwrap()], Stroke::new(1., color));
            p.add(egui::Shape::line(path, Stroke::new(2., color)));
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
                let color = if self.selection.contains(island.polygon) && layer == self.layer {
                    Color32::GOLD.gamma_multiply(0.72)
                } else {
                    options
                        .color(layer, options.net_color(layer, Some(island.net)))
                        .gamma_multiply(0.54)
                };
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
                let color = if self.selection.contains(z.id) && z.layer == self.layer {
                    for &a in &z.outline {
                        p.circle_filled(v.screen(a), 4., Color32::YELLOW);
                    }
                    Color32::YELLOW
                } else if matches!(z.zone, Zone::Pour(_)) {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn polygon_placement_pause_and_stale_edit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pours.edaproj");
        let initial = eda_engine::fixture::empty_project("Pour");
        eda_format::project_io::save_all(&path, &initial).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.select_tab(Tab::Pcb);
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.));
        let frame = |app: &mut DesktopApp, pos: Pos2, key: egui::Key, shift| {
            let modifiers = egui::Modifiers {
                shift,
                ..Default::default()
            };
            for pressed in [true, false] {
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(rect),
                        events: vec![
                            egui::Event::ModifiersChanged(modifiers),
                            egui::Event::PointerMoved(pos),
                            egui::Event::Key {
                                key,
                                physical_key: None,
                                pressed,
                                repeat: false,
                                modifiers,
                            },
                        ],
                        ..Default::default()
                    },
                    |ui| {
                        app.editor_keys(ui);
                        app.editor(ui);
                    },
                )
                .textures_delta
                .clear();
            }
        };
        let a = Pos2::new(300., 300.);
        let b = Pos2::new(550., 450.);
        frame(&mut app, a, egui::Key::Escape, false);
        app.polygons = Manager {
            drawing: true,
            revision: app.revision,
            draft: Some(Polygon::new(app.layer, Zone::Cutout, vec![])),
            ..Default::default()
        };
        frame(&mut app, a, egui::Key::Enter, false);
        frame(&mut app, b, egui::Key::Space, true);
        frame(&mut app, b, egui::Key::Num1, false);
        frame(&mut app, b, egui::Key::Enter, false);
        let before = app.polygons.draft.clone().unwrap().outline;
        assert!(app.polygons.single);
        assert!(!app.pcb_ui.outline.planning);
        assert_eq!(before.len(), 2);
        assert_eq!(before[0].y, before[1].y);
        frame(&mut app, b, egui::Key::Tab, false);
        assert!(app.polygons.paused && app.polygons.open);
        assert_eq!(app.polygons.draft.as_ref().unwrap().outline, before);
        app.polygons.open = false;
        app.polygons.paused = false;
        app.polygons.drawing = true;
        frame(&mut app, b, egui::Key::Enter, false);
        frame(&mut app, Pos2::new(a.x, b.y), egui::Key::Enter, false);
        frame(&mut app, a, egui::Key::Enter, false);
        let z = &app.state.as_ref().unwrap().pcb.board.pours.polygons[0];
        assert_eq!(z.outline.len(), 4);
        app.polygons = Manager::selected(z, app.revision);
        app.polygons.draft.as_mut().unwrap().name = "New".into();
        let draft = app.polygons.draft.clone();
        app.repour();
        assert_eq!(app.polygons.draft, draft);
        assert_eq!(app.polygons.revision, app.revision);
        app.change_history(false);
        app.apply_polygon(false);
        assert!(app.status.contains("reopen"));
        assert!(
            app.client
                .snapshot()
                .unwrap()
                .pcb
                .board
                .pours
                .polygons
                .is_empty()
        );
    }
}
