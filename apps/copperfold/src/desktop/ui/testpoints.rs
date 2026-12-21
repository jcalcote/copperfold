use super::*;
use crate::desktop::surface;
use eda_engine::testpoints::{Site, Stage, sites};

#[derive(Default)]
pub(super) struct Cache(Option<(ProjectRevision, std::sync::Arc<Vec<Site>>)>);
impl Cache {
    fn get(
        &mut self,
        state: &ProjectState,
        revision: Option<ProjectRevision>,
    ) -> std::sync::Arc<Vec<Site>> {
        if let Some((last, rows)) = &self.0
            && Some(*last) == revision
        {
            return rows.clone();
        }
        let rows = std::sync::Arc::new(sites(state));
        self.0 = revision.map(|r| (r, rows.clone()));
        rows
    }
}
#[derive(Default)]
pub(super) struct Manager {
    pub open: bool,
    pub overlay: Option<Stage>,
    pub rules: Option<super::probe_rules::Draft>,
    stage: Stage,
    bottom: bool,
    net: Option<Id>,
    filter: String,
    missing: bool,
}
impl DesktopApp {
    pub(super) fn testpoint_properties(&mut self, ui: &mut egui::Ui, state: &ProjectState, id: Id) {
        let rows = self.probe_cache.get(state, self.revision);
        if let Some(site) = rows.iter().find(|p| p.id == id) {
            if let Some(p) = state.pcb.pads.iter().find(|p| p.id == id) {
                let mut enabled = p.assembly_accessible;
                if ui
                    .checkbox(&mut enabled, "Probe accessible on component side")
                    .on_hover_text("Allow this pad on the mounting face after assembly. Check the physical footprint and component body.")
                    .changed()
                {
                    self.execute(Command::SetPadProbeAccess { pad_id: id, enabled });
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
        let rows = self.probe_cache.get(s, self.revision);
        let mut by_net = std::collections::HashMap::<Id, Vec<&Site>>::new();
        for site in rows.iter() {
            if let Some(n) = site.net {
                by_net.entry(n).or_default().push(site);
            }
        }
        let mut nets: Vec<_> = s.pcb.nets.iter().collect();
        nets.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        let m = &mut self.testpoints;
        let mut rules = false;
        let mut show = false;
        let mut command = None;
        let mut locate = None;
        let mut open = m.open;
        surface::tool("Testpoint Manager")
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
                let coverage = eda_engine::testpoints::coverage(&rows, m.stage);
                let empty = eda_engine::testpoints::Coverage::default();
                let filter = m.filter.to_lowercase();
                let i = m.stage.index(m.bottom);
                let (mut covered, mut illegal, mut missing) = (0, 0, 0);
                for n in &nets {
                    let counts = coverage.get(&n.id).unwrap_or(&empty);
                    let required = eda_engine::probe_rules::usage(s, m.stage, n.id).unwrap_or(1);
                    illegal += counts.illegal;
                    if counts.valid < usize::from(required) {
                        missing += 1;
                    } else if required > 0 {
                        covered += 1;
                    }
                }
                ui.label(format!(
                    "Both faces · {covered}/{} nets covered · {missing} incomplete · {illegal} illegal sites",
                    covered + missing
                ));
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
                            let required = eda_engine::probe_rules::usage(s, m.stage, net.id);
                            let counts = coverage.get(&net.id).unwrap_or(&empty);
                            let status = counts.status(required);
                            let missing = match required {
                                Some(_) => matches!(status, "Incomplete" | "Illegal"),
                                None => assigned == 0 || counts.illegal > 0,
                            };
                            if (!m.missing || missing) && net.name.to_lowercase().contains(&filter) {
                                let progress = required.map_or_else(String::new, |r| format!(" ({}/{r})", counts.valid));
                                scope.push(net.id);
                                if ui
                                    .selectable_label(
                                        m.net == Some(net.id),
                                        format!(
                                            "{}     {assigned} assigned / {available} eligible · {status}{progress}",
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
                ui.horizontal_wrapped(|ui| {
                    rules = ui.button("Testpoint Rules…").clicked();
                    show = ui.button("Show on PCB")
                        .on_hover_text("Mark this stage on the selected copper face")
                        .clicked();
                    if ui.button("Copy Coverage").clicked() {
                        ui.ctx().copy_text(eda_engine::testpoints::coverage_report(s));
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
                                    if site.assigned[i ^ 1] && let Some(reason) = site.reason[i ^ 1] {
                                        ui.colored_label(egui::Color32::LIGHT_RED, format!("Other face illegal · {reason}"));
                                    }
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
        if rules {
            m.rules = Some(super::probe_rules::Draft::new(s, m.stage, m.net));
            m.open = false;
        }
        if show {
            m.open = false;
            m.overlay = Some(m.stage);
            self.layer = if m.bottom {
                Layer::BottomCopper
            } else {
                Layer::TopCopper
            };
            if m.bottom {
                self.view_bottom_copper = true;
            } else {
                self.view_top_copper = true;
            }
        }
        if let Some((id, p)) = locate {
            m.open = false;
            self.layer = if m.bottom {
                self.view_bottom_copper = true;
                Layer::BottomCopper
            } else {
                self.view_top_copper = true;
                Layer::TopCopper
            };
            self.selection.replace(Some(id));
            self.focused = Some((Tab::Pcb, p));
            self.jump_marker = self.focused;
        }
        if rules {
            self.open_probe_requirements();
        }
        if let Some(command) = command {
            self.execute(command);
        }
    }
}
