use super::*;
use eda_engine::testpoints::{Site, Stage, sites};

#[derive(Default)]
pub(super) struct Manager {
    pub open: bool,
    stage: Stage,
    bottom: bool,
    net: Option<Id>,
    filter: String,
    missing: bool,
}
impl DesktopApp {
    pub(super) fn testpoint_properties(&mut self, ui: &mut egui::Ui, state: &ProjectState, id: Id) {
        if let Some(site) = sites(state).into_iter().find(|p| p.id == id) {
            if let Some(p) = state.pcb.pads.iter().find(|p| p.id == id) {
                let mut enabled = p.assembly_accessible;
                if ui.checkbox(&mut enabled,"Probe accessible on component side").on_hover_text("Allow this pad on the mounting face after assembly. Check the physical footprint and component body.").changed(){
                    self.execute(Command::SetPadProbeAccess{pad_id:id,enabled});
                }
            }
            for stage in [Stage::Fabrication, Stage::Assembly] {
                ui.horizontal(|ui| {
                    ui.label(format!("{stage:?}"));
                    for bottom in [false, true] {
                        let i = stage.index(bottom);
                        let mut value = site.assigned[i];
                        if ui
                            .add_enabled(
                                value || site.reason[i].is_none(),
                                egui::Checkbox::new(
                                    &mut value,
                                    if bottom { "Bottom" } else { "Top" },
                                ),
                            )
                            .on_disabled_hover_text(site.reason[i].unwrap_or_default())
                            .changed()
                        {
                            self.execute(Command::SetTestpoint {
                                object_id: id,
                                stage,
                                bottom,
                                assigned: value,
                            });
                        }
                    }
                });
            }
        }
    }
    pub(super) fn testpoint_manager(&mut self, ctx: &egui::Context) {
        if !self.testpoints.open || self.tab != Tab::Pcb {
            return;
        }
        let Some(s) = self.state.as_ref() else {
            return;
        };
        let rows = sites(s);
        let mut by_net = std::collections::HashMap::<Id, Vec<&Site>>::new();
        for site in &rows {
            if let Some(n) = site.net {
                by_net.entry(n).or_default().push(site);
            }
        }
        let mut nets: Vec<_> = s.pcb.nets.iter().collect();
        nets.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        let m = &mut self.testpoints;
        let mut command = None;
        let mut locate = None;
        let mut open = m.open;
        egui::Window::new("Testpoint Manager")
            .open(&mut open)
            .default_width(570.)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut m.stage, Stage::Fabrication, "Fabrication");
                    ui.selectable_value(&mut m.stage, Stage::Assembly, "Assembly");
                    ui.separator();
                    ui.selectable_value(&mut m.bottom, false, "Top");
                    ui.selectable_value(&mut m.bottom, true, "Bottom");
                });
                ui.horizontal(|ui| {
                    ui.label("Net");
                    ui.text_edit_singleline(&mut m.filter);
                    ui.checkbox(&mut m.missing, "Uncovered only");
                });
                let i = m.stage.index(m.bottom);
                let mut scope = Vec::new();
                egui::ScrollArea::vertical()
                    .id_salt("probe_nets")
                    .max_height(160.)
                    .show(ui, |ui| {
                        for net in &nets {
                            let candidates =
                                by_net.get(&net.id).map(Vec::as_slice).unwrap_or_default();
                            let available =
                                candidates.iter().filter(|p| p.reason[i].is_none()).count();
                            let assigned = candidates
                                .iter()
                                .filter(|p| p.assigned[i] && p.reason[i].is_none())
                                .count();
                            if (!m.missing || assigned == 0)
                                && net.name.to_lowercase().contains(&m.filter.to_lowercase())
                            {
                                scope.push(net.id);
                                if ui
                                    .selectable_label(
                                        m.net == Some(net.id),
                                        format!(
                                            "{}     {assigned} assigned / {available} eligible",
                                            net.name
                                        ),
                                    )
                                    .clicked()
                                {
                                    m.net = Some(net.id);
                                }
                            }
                        }
                    });
                if !scope.iter().any(|id| Some(*id) == m.net) {
                    m.net = None;
                }
                ui.horizontal_wrapped(|ui| {
                    for (label, assign, selected) in [
                        ("Assign Listed", true, false),
                        ("Clear Listed", false, false),
                        ("Assign Net", true, true),
                        ("Clear Net", false, true),
                    ] {
                        let ids = if selected {
                            m.net.into_iter().collect()
                        } else {
                            scope.clone()
                        };
                        if ui
                            .add_enabled(!ids.is_empty(), egui::Button::new(label))
                            .clicked()
                        {
                            command = Some(Command::ManageTestpoints {
                                net_ids: ids,
                                stage: m.stage,
                                bottom: m.bottom,
                                assign,
                            });
                        }
                    }
                });
                if let Some(id) = m.net {
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("probe_sites")
                        .max_height(200.)
                        .show(ui, |ui| {
                            for site in by_net.get(&id).into_iter().flatten() {
                                ui.horizontal(|ui| {
                                    let mut assigned = site.assigned[i];
                                    if ui
                                        .add_enabled(
                                            assigned || site.reason[i].is_none(),
                                            egui::Checkbox::new(&mut assigned, &site.name),
                                        )
                                        .changed()
                                    {
                                        command = Some(Command::SetTestpoint {
                                            object_id: site.id,
                                            stage: m.stage,
                                            bottom: m.bottom,
                                            assigned,
                                        });
                                    }
                                    ui.label(site.reason[i].unwrap_or("Exposed"));
                                    if let Some(p) = site.position
                                        && ui.small_button("Locate").clicked()
                                    {
                                        locate = Some((site.id, p));
                                    }
                                });
                            }
                        });
                }
            });
        m.open = open;
        if let Some((id, p)) = locate {
            m.open = false;
            self.selection.replace(Some(id));
            self.focused = Some((Tab::Pcb, p));
            self.jump_marker = self.focused;
        }
        if let Some(command) = command {
            self.execute(command);
        }
    }
}
