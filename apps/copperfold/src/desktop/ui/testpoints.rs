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
    selected: Vec<Id>,
    anchor: Option<Id>,
    result: String,
    filter: String,
    missing: bool,
}
fn stage_summary(
    s: &ProjectState,
    stage: Stage,
    counts: &std::collections::HashMap<Id, eda_engine::testpoints::Coverage>,
) -> String {
    let empty = eda_engine::testpoints::Coverage::default();
    let (mut covered, mut illegal, mut missing, mut optional) = (0, 0, 0, 0);
    for net in &s.pcb.nets {
        let c = counts.get(&net.id).unwrap_or(&empty);
        illegal += c.illegal;
        match eda_engine::probe_rules::usage(s, stage, net.id) {
            Some(0) => (),
            Some(min) if c.valid < usize::from(min) => missing += 1,
            None if c.valid == 0 => optional += 1,
            _ => covered += 1,
        }
    }
    format!(
        "{stage:?} · both faces · {covered}/{} covered · {missing} required missing · {optional} optional uncovered · {illegal} illegal",
        covered + missing + optional
    )
}
impl Manager {
    pub(super) fn clear_targets(&mut self) {
        self.net = None;
        self.selected.clear();
        self.anchor = None;
        self.result.clear();
    }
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
                let old=(m.stage,m.bottom,m.missing,m.filter.clone());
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
                if old!=(m.stage,m.bottom,m.missing,m.filter.clone()){
                    m.clear_targets();
                }
                let empty = eda_engine::testpoints::Coverage::default();
                let filter = m.filter.to_lowercase();
                let i = m.stage.index(m.bottom);
                let counts_by_stage=[Stage::Fabrication,Stage::Assembly].map(|stage|{
                    let counts=eda_engine::testpoints::coverage(&rows,stage);
                    ui.label(stage_summary(s,stage,&counts));
                    counts
                });
                let coverage=&counts_by_stage[i/2];
                let mut click=None;
                let mut context=None;
                if !m.result.is_empty(){ui.label(&m.result);}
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
                            let valid = candidates
                                .iter()
                                .filter(|p| p.assigned[i] && p.reason[i].is_none())
                                .count();
                            let required = eda_engine::probe_rules::usage(s, m.stage, net.id);
                            let counts = coverage.get(&net.id).unwrap_or(&empty);
                            let status = counts.status(required);
                            let missing = match required {
                                Some(_) => matches!(status, "Incomplete" | "Illegal"),
                                None => valid == 0 || counts.illegal > 0,
                            };
                            if (!m.missing || missing) && net.name.to_lowercase().contains(&filter) {
                                let assigned=if m.bottom{counts.bottom}else{counts.top};
                                let illegal=assigned-valid;
                                let progress=match required{
                                    Some(0)=>"prohibited".to_string(),
                                    Some(r)=>format!("{}/{r} required",counts.valid),
                                    None=>"optional".to_string(),
                                };
                                scope.push(net.id);
                                let row=ui.selectable_label(m.selected.contains(&net.id),format!("{}     {assigned} assigned · {valid} valid · {illegal} illegal · {available} eligible · {status} ({progress})",net.name));
                                if row.clicked() || row.secondary_clicked() && !m.selected.contains(&net.id){
                                    click=Some((net.id,ui.input(|i|i.modifiers)));
                                }
                                row.context_menu(|ui|{
                                    for (label,assign) in [("Assign Net(s)",true),("Clear Net(s)",false)]{
                                        if ui.button(label).clicked(){context=Some(assign);ui.close();}
                                    }
                                    if ui.button("Testpoint Rules…").clicked(){rules=true;ui.close();}
                                });
                            }
                        }
                    });
                m.selected.retain(|id|scope.contains(id));
                if let Some((id,mods))=click{
                    if !mods.command {m.selected.clear();}
                    if mods.shift && let Some(start)=scope.iter().position(|n|Some(*n)==m.anchor) {
                        let end=scope.iter().position(|n|*n==id).unwrap();
                        m.selected.extend_from_slice(&scope[start.min(end)..=start.max(end)]);
                        m.selected.sort_unstable();m.selected.dedup();
                    }else{
                        m.anchor=Some(id);
                        if m.selected.contains(&id){m.selected.retain(|n|*n!=id);}else{m.selected.push(id);}
                    }
                    m.net=Some(id);
                }
                if !m.net.is_some_and(|id|m.selected.contains(&id)){m.net=m.selected.last().copied();}
                if let Some(assign)=context && !m.selected.is_empty(){
                    command=Some(Command::ManageTestpoints{net_ids:m.selected.clone(),stage:m.stage,bottom:m.bottom,assign});
                }
                ui.horizontal_wrapped(|ui| {
                    for (label, assign, selected) in [
                        ("Assign Listed", true, false),
                        ("Clear Listed", false, false),
                        ("Assign Net(s)", true, true),
                        ("Clear Net(s)", false, true),
                    ] {
                        let ids = if selected {
                            m.selected.clone()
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
                    rules |= ui.button("Testpoint Rules…").clicked();
                    ui.label(format!("{} selected",m.selected.len()));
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
            let stage = self.testpoints.stage;
            let bottom = self.testpoints.bottom;
            let i = stage.index(bottom);
            let success = self.execute_result(command.clone());
            let mut result = self.status.clone();
            if success && let Some(state) = &self.state {
                let next = self.probe_cache.get(state, self.revision);
                let changed = rows
                    .iter()
                    .zip(next.iter())
                    .filter(|(a, b)| a.assigned[i] != b.assigned[i])
                    .count();
                let mut reasons = std::collections::BTreeMap::new();
                for site in next.iter() {
                    if let Some(reason) = site.reason[i]
                        && match &command {
                            Command::ManageTestpoints { net_ids, .. } => {
                                site.net.is_some_and(|n| net_ids.contains(&n))
                            }
                            Command::SetTestpoint { object_id, .. } => site.id == *object_id,
                            _ => false,
                        }
                    {
                        *reasons.entry(reason).or_insert(0) += 1;
                    }
                }
                result = format!(
                    "{stage:?} {} · {changed} changed",
                    if bottom { "bottom" } else { "top" }
                );
                for (reason, n) in reasons {
                    result.push_str(&format!(" · {reason} × {n}"));
                }
            }
            self.testpoints.result = result;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn probe_summary_separates_optional_and_mandatory_shortfalls() -> anyhow::Result<()> {
        use eda_engine::{probe_rules, testpoints as tp};
        let mut s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )?;
        let stage = Stage::Assembly;
        let nets = s.pcb.nets.iter().map(|n| n.id).collect::<Vec<_>>();
        tp::manage(&mut s, &nets, stage, true, true)?;
        let summary = |s: &ProjectState| stage_summary(s, stage, &tp::coverage(&sites(s), stage));
        assert!(summary(&s).contains("6/7 covered · 0 required missing · 1 optional uncovered"));
        let led = s.pcb.nets.iter().find(|n| n.name == "LED_A").unwrap().id;
        probe_rules::set_usage(&mut s, stage, Some(led), Some(1))?;
        s.pcb.applied_constraints = s.manifest.constraints.clone();
        assert!(summary(&s).contains("6/7 covered · 1 required missing · 0 optional uncovered"));
        Ok(())
    }
}
