use super::*;
use crate::desktop::surface;
#[derive(Default)]
pub(super) struct HoleEditor {
    open: bool,
    selected: Option<eda_model::pcb::MountingHole>,
    x: String,
    y: String,
    size: String,
    mask_open: [bool; 2],
}
impl HoleEditor {
    pub(super) fn edit(h: &eda_model::pcb::MountingHole) -> Self {
        Self {
            selected: Some(h.clone()),
            x: selection::width_mm(h.position.x),
            y: selection::width_mm(h.position.y),
            size: selection::width_mm(h.diameter),
            mask_open: h.mask_open,
            open: true,
        }
    }
    pub(super) fn new() -> Self {
        Self {
            open: true,
            mask_open: [true; 2],
            x: "0".into(),
            y: "0".into(),
            size: "3.2".into(),
            selected: None,
        }
    }
}
impl DesktopApp {
    pub(super) fn hole_dialog(&mut self, ctx: &egui::Context) {
        if !self.holes.open {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        let mut command = None;
        let h = &mut self.holes;
        let modal = surface::dialog(ctx, "mounting_holes").show(ctx, |ui| {
            surface::title(ui, "Nonplated Mounting Holes", surface::Size::Review);
            egui::ScrollArea::vertical()
                .max_height(120.)
                .show(ui, |ui| {
                    for hole in &state.pcb.board.mounting_holes {
                        let (x, y, size) = (
                            selection::width_mm(hole.position.x),
                            selection::width_mm(hole.position.y),
                            selection::width_mm(hole.diameter),
                        );
                        if ui
                            .selectable_label(
                                h.selected.as_ref() == Some(hole),
                                format!("({x}, {y}) mm · Ø {size} mm"),
                            )
                            .clicked()
                        {
                            h.selected = Some(hole.clone());
                            h.x = x;
                            h.y = y;
                            h.size = size;
                            h.mask_open = hole.mask_open;
                            self.focused = Some((Tab::Pcb, hole.position));
                        }
                    }
                });
            if ui.button("New Hole").clicked() {
                *h = HoleEditor::new();
            }
            for (label, value) in [
                ("Center X (mm)", &mut h.x),
                ("Center Y (mm)", &mut h.y),
                ("Diameter (mm)", &mut h.size),
            ] {
                ui.label(label);
                ui.text_edit_singleline(value);
            }
            ui.horizontal(|ui| {
                ui.label("Solder mask openings");
                ui.checkbox(&mut h.mask_open[0], "Top");
                ui.checkbox(&mut h.mask_open[1], "Bottom");
            });
            let position = Coordinate {
                x: h.x.clone(),
                y: h.y.clone(),
                unit: Unit::Millimeter,
            };
            let current = h
                .selected
                .as_ref()
                .is_none_or(|old| state.pcb.board.mounting_holes.contains(old));
            if !current {
                ui.label("Hole changed. Select it again to edit.");
            }
            let valid = current
                && position.to_native().is_ok()
                && eda_model::units::parse_length(&h.size, Unit::Millimeter).is_ok_and(|v| v > 0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        valid,
                        egui::Button::new(if h.selected.is_some() {
                            "Apply Changes"
                        } else {
                            "Place Hole"
                        }),
                    )
                    .clicked()
                {
                    command = Some(Command::SetMountingHole {
                        mask_open: Some(h.mask_open),
                        hole_id: h.selected.as_ref().map(|v| v.id),
                        position,
                        diameter: h.size.clone(),
                        unit: Unit::Millimeter,
                    });
                }
                if let Some(old) = &h.selected
                    && ui
                        .add_enabled(current, egui::Button::new("Delete Hole"))
                        .clicked()
                {
                    command = Some(Command::RemoveMountingHole { hole_id: old.id });
                }
                if ui.button("Close").clicked() {
                    ui.close();
                }
            });
        });
        if let Some(cmd) = command
            && self.execute_result(cmd)
        {
            self.holes = HoleEditor::new();
        }
        if modal.should_close() {
            self.holes.open = false;
        }
    }
}

#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub(super) enum PcbPanelMode {
    #[default]
    Nets,
    Components,
    Planes,
    Holes,
}
impl PcbPanelMode {
    fn name(self) -> &'static str {
        match self {
            Self::Nets => "Nets",
            Self::Components => "Components",
            Self::Holes => "Hole Size Editor",
            Self::Planes => "Split Plane Editor",
        }
    }
}
impl DesktopApp {
    pub(super) fn board_panel_modes(&mut self, ui: &mut egui::Ui) {
        egui::ComboBox::from_id_salt("pcb_panel_mode")
            .selected_text(self.panel_mode.name())
            .show_ui(ui, |ui| {
                for mode in [
                    PcbPanelMode::Nets,
                    PcbPanelMode::Components,
                    PcbPanelMode::Holes,
                    PcbPanelMode::Planes,
                ] {
                    ui.selectable_value(&mut self.panel_mode, mode, mode.name());
                }
            });
        match self.panel_mode {
            PcbPanelMode::Nets => self.board_nets_panel(ui),
            PcbPanelMode::Components => self.assembly_panel(ui),
            PcbPanelMode::Holes => self.hole_size_panel(ui),
            PcbPanelMode::Planes => self.split_panel(ui),
        }
    }
    fn hole_size_panel(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.state else {
            return;
        };
        if ui.button("Copy NC Drill Tool Report").clicked() {
            match eda_engine::export::drill_report(s) {
                Ok(report) => {
                    ui.ctx().copy_text(report);
                    self.status = "Copied NC drill tools, hit counts and travel (mm)".into();
                }
                Err(error) => self.status = error.to_string(),
            }
        }
        let mut groups = std::collections::BTreeMap::new();
        let components: HashMap<_, _> = s
            .pcb
            .components
            .iter()
            .map(|c| (c.id, &c.designator))
            .collect();
        let pads: HashMap<_, _> = s.pcb.pads.iter().map(|p| (p.id, p)).collect();
        for shape in eda_engine::geometry::copper(s) {
            if let Some((center, radius)) = shape.drill {
                let (kind, label) = if let Some(pad) = pads.get(&shape.object_id) {
                    (
                        "Plated pad",
                        format!("{}-{}", components[&pad.component_id], pad.number),
                    )
                } else {
                    ("Via", "Via".into())
                };
                groups
                    .entry((kind, (2. * radius).round() as i64))
                    .or_insert_with(Vec::new)
                    .push((
                        label,
                        shape.object_id,
                        Point::new(center.x as i64, center.y as i64),
                    ));
            }
        }
        for h in eda_engine::geometry::nonplated_holes(s) {
            groups.entry(("Nonplated", h.diameter)).or_default().push((
                "Hole".into(),
                h.id,
                h.position,
            ));
        }
        for ((kind, size), mut rows) in groups {
            rows.sort_by_key(|(label, id, p)| (label.clone(), p.x, p.y, *id));
            let heading = format!("{kind} Ø {} mm ({})", selection::width_mm(size), rows.len());
            egui::CollapsingHeader::new(heading)
                .id_salt((kind, size))
                .show(ui, |ui| {
                    if kind == "Via" && ui.button("Edit Group Drill…").clicked() {
                        self.drill_group = Some(DrillGroup {
                            ids: rows.iter().map(|r| r.1).collect(),
                            old: size,
                            text: selection::width_mm(size),
                            revision: self.revision,
                        });
                    }
                    for (label, id, position) in &rows {
                        if ui
                            .selectable_label(
                                self.selection.contains(*id),
                                format!(
                                    "{label}  ({}, {})",
                                    selection::width_mm(position.x),
                                    selection::width_mm(position.y)
                                ),
                            )
                            .clicked()
                        {
                            self.selection.replace(Some(*id));
                            self.focused = Some((Tab::Pcb, *position));
                            self.jump_marker = self.focused;
                        }
                    }
                });
        }
    }
}

pub(super) struct DrillGroup {
    ids: Vec<Id>,
    old: i64,
    text: String,
    revision: Option<ProjectRevision>,
}
impl DesktopApp {
    pub(super) fn drill_group_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.drill_group else {
            return;
        };
        let mut cmd = None;
        let modal = surface::dialog(ctx, "edit_via_group").show(ctx, |ui| {
            surface::title(ui, "Edit Via Drill Size", surface::Size::Form);
            ui.label(format!(
                "{} vias · current drill {} mm",
                d.ids.len(),
                selection::width_mm(d.old)
            ));
            ui.label("New drill diameter (mm)");
            ui.text_edit_singleline(&mut d.text);
            let fresh = d.revision == self.revision;
            let max = self
                .state
                .as_ref()
                .and_then(|s| {
                    s.pcb
                        .vias
                        .iter()
                        .filter(|v| v.drill == d.old)
                        .map(|v| v.diameter)
                        .min()
                })
                .unwrap_or_default();
            let valid = eda_model::units::parse_length(&d.text, Unit::Millimeter)
                .is_ok_and(|n| n > 0 && n < max && n != d.old);
            if !fresh {
                ui.label("Project changed. Reopen the group to edit its current members.");
            }
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
                if ui
                    .add_enabled(valid && fresh, egui::Button::new("Apply to Group"))
                    .clicked()
                {
                    cmd = Some(Command::SetViaDrills {
                        via_ids: d.ids.clone(),
                        drill: d.text.clone(),
                        unit: Unit::Millimeter,
                    });
                    ui.close();
                }
            });
        });
        if modal.should_close() {
            self.drill_group = None;
        }
        if let Some(c) = cmd {
            self.execute(c);
        }
    }
}
