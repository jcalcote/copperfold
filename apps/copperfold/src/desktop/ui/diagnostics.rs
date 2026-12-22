use super::*;
use crate::desktop::surface;
use eda_engine::reporting::{self, ReportMode};
use eda_engine::reporting::{finding_key, unavailable, waivers};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Check {
    #[default]
    Erc,
    Drc,
}
impl Check {
    fn name(self) -> &'static str {
        match self {
            Self::Erc => "ERC",
            Self::Drc => "DRC",
        }
    }
    fn operation(self) -> Operation {
        match self {
            Self::Erc => Operation::ErcRun,
            Self::Drc => Operation::DrcRun,
        }
    }
    fn tab(self) -> Tab {
        match self {
            Self::Erc => Tab::Schematic,
            Self::Drc => Tab::Pcb,
        }
    }
}

use eda_engine::reporting::DRC_RULES as BATCH_RULES;

struct Report {
    omitted: usize,
    revision: ProjectRevision,
    findings: Vec<Finding>,
    selected: Option<usize>,
}

#[derive(Default)]
pub(super) struct Diagnostics {
    page: u8,
    sort: usize,
    group: bool,
    detail: Option<(usize, usize)>,
    parameters: Option<parameters::Draft>,
    waiver: Option<(String, String, ProjectRevision)>,
    filter: String,
    hide_waived: bool,
    reports: [Option<Report>; 2],
    omitted_batch_rules: HashSet<String>,
    active: Check,
    pub(super) swap: Option<(ProjectRevision, String)>,
    pub(super) eco_errors: Vec<String>,
    pub(super) eco_revision: Option<ProjectRevision>,
    eco_active: bool,
    pub(super) marker: Option<(Tab, Point, ProjectRevision)>,
}

pub(super) fn object_name(state: &ProjectState, id: Id) -> String {
    if let Some(part) = state.schematic.components.iter().find(|c| c.id == id) {
        return part.designator.clone();
    }
    if let Some(label) = state.schematic.labels.iter().find(|l| l.id == id) {
        return format!("{} {}", label.kind(), label.name);
    }
    if let Some(track) = state.pcb.tracks.iter().find(|t| t.id == id) {
        let net = state
            .pcb
            .nets
            .iter()
            .find(|n| n.id == track.net_id)
            .map_or("?", |n| &n.name);
        return format!("{} track · {net}", layer_name(track.layer));
    }
    if let Some(pad) = state.pcb.pads.iter().find(|p| p.id == id)
        && let Some(part) = state
            .pcb
            .components
            .iter()
            .find(|c| c.id == pad.component_id)
    {
        return format!("{} pad {}", part.designator, pad.number);
    }
    if let Some(via) = state.pcb.vias.iter().find(|v| v.id == id) {
        let net = state
            .pcb
            .nets
            .iter()
            .find(|n| n.id == via.net_id)
            .map_or("?", |n| &n.name);
        return format!("Via · {net}");
    }
    if state.pcb.board.mounting_holes.iter().any(|h| h.id == id) {
        return "Mounting hole".into();
    }
    if let Some(g) = state.pcb.board.graphics.iter().find(|g| g.id == id) {
        return format!(
            "{} {:?} graphic",
            if g.bottom { "Bottom" } else { "Top" },
            g.material
        );
    }
    if let Some(c) = state.pcb.components.iter().find(|c| c.id == id) {
        return c.designator.clone();
    }
    if let Some(z) = state.pcb.board.pours.polygons.iter().find(|z| z.id == id) {
        return format!("Polygon {}", z.name);
    }
    if let Some(n) = state.pcb.nets.iter().find(|n| n.id == id) {
        return format!("Net {}", n.name);
    }
    if let Some(b) = state
        .schematic
        .sheets
        .iter()
        .flat_map(|p| &p.buses)
        .find(|b| b.id == id)
    {
        return if b.entry { "Bus Entry" } else { "Bus" }.into();
    }
    if state.schematic.wires.iter().any(|w| w.id == id) {
        return "Wire".into();
    }
    format!("Object {id}")
}

impl DesktopApp {
    pub(super) fn design_rule_checker(&mut self, ctx: &egui::Context) {
        if self.drc_dialog && self.state.as_ref().is_some_and(|s| s.pcb.id.is_nil()) {
            self.status = "Add a PCB before running Design Rule Check.".into();
            self.drc_dialog = false;
        }
        self.waiver_dialog(ctx);
        if !self.drc_dialog {
            return;
        }
        let mut run = false;
        let modal = surface::dialog(ctx, "design_rule_checker").show(ctx, |ui| {
            surface::title(ui, "Design Rule Checker", surface::Size::Review);
            ui.label("Rules to check in this batch");
            let settings = self.state.as_ref().map(eda_engine::checks::constraints);
            ui.small("Set limits in Constraint Manager. Unavailable checks are marked below.");
            egui::ScrollArea::vertical()
                .max_height(310.)
                .show(ui, |ui| {
                    for &rule in BATCH_RULES {
                        let mut enabled = !self.diagnostics.omitted_batch_rules.contains(rule);
                        let unset = settings
                            .as_ref()
                            .and_then(|settings| unavailable(self.state.as_ref()?, settings, rule));
                        let title = rule
                            .trim_start_matches("DRC_")
                            .replace('_', " ")
                            .to_lowercase();
                        if ui
                            .checkbox(
                                &mut enabled,
                                if let Some(why) = unset {
                                    format!("{title}  ({why})")
                                } else {
                                    title
                                },
                            )
                            .changed()
                        {
                            if enabled {
                                self.diagnostics.omitted_batch_rules.remove(rule);
                            } else {
                                self.diagnostics.omitted_batch_rules.insert(rule.into());
                            }
                        }
                    }
                });
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.diagnostics.omitted_batch_rules.len() < BATCH_RULES.len(),
                        egui::Button::new("Run Design Rule Check"),
                    )
                    .clicked()
                {
                    run = true;
                    ui.close();
                }
                if ui.button("Close").clicked() {
                    ui.close();
                }
            });
        });
        if run || modal.should_close() {
            self.drc_dialog = false;
        }
        if run {
            self.check(Operation::DrcRun);
        }
    }

    pub(super) fn check(&mut self, operation: Operation) {
        if matches!(operation, Operation::DrcRun)
            && self.diagnostics.omitted_batch_rules.len() == BATCH_RULES.len()
        {
            self.status = "Select at least one rule in the Design Rule Checker".into();
            return;
        }
        if matches!(operation, Operation::ErcRun) {
            self.documents.nav.validated = Default::default();
        }
        let check = if matches!(operation, Operation::DrcRun) {
            Check::Drc
        } else {
            Check::Erc
        };
        match self.client.request(operation) {
            Ok(response) if response.error_code.is_none() => {
                let Some(mut findings) = response
                    .result
                    .and_then(|v| serde_json::from_value::<Vec<Finding>>(v).ok())
                else {
                    self.status = "Could not read check results".into();
                    return;
                };
                if check == Check::Drc {
                    findings.retain(|f| !self.diagnostics.omitted_batch_rules.contains(&f.rule_id));
                }
                if check == Check::Drc || findings.iter().any(|f| f.severity != Severity::Warning) {
                    self.reveal(PanelTab::Messages)
                }
                let omitted = if check == Check::Drc {
                    let limits = self.state.as_ref().map(eda_engine::checks::constraints);
                    BATCH_RULES
                        .iter()
                        .filter(|&&r| {
                            self.diagnostics.omitted_batch_rules.contains(r)
                                || limits
                                    .as_ref()
                                    .and_then(|l| unavailable(self.state.as_ref()?, l, r))
                                    .is_some()
                        })
                        .count()
                } else {
                    self.state.as_ref().map_or(0, |s| {
                        eda_engine::reporting::ERC_RULES
                            .iter()
                            .filter(|(r, _)| {
                                eda_engine::reporting::mode(&s.manifest, r)
                                    == eda_engine::reporting::ReportMode::NoReport
                            })
                            .count()
                    })
                };
                self.status = format!(
                    "{} · {} {} at revision {}",
                    check.name(),
                    findings.len(),
                    if findings.len() == 1 {
                        "finding"
                    } else {
                        "findings"
                    },
                    response.project_revision.sequence
                );
                if omitted > 0 {
                    self.status.push_str(&format!(" · {omitted} rules omitted"));
                }
                if check == Check::Erc && Some(response.project_revision) == self.revision {
                    self.index_validation(response.project_revision);
                }
                if check == Check::Erc {
                    self.diagnostics.detail = None;
                    let result = if findings.is_empty() {
                        "Validation successful"
                    } else if findings.iter().any(|f| f.severity == Severity::Fatal) {
                        "Fatal Error"
                    } else if findings.iter().any(|f| f.severity == Severity::Error) {
                        "Error"
                    } else {
                        "Warning · View → Panels → Messages"
                    };
                    self.status = format!("{result} · {}", self.status);
                }
                self.diagnostics.reports[check as usize] = Some(Report {
                    omitted,
                    revision: response.project_revision,
                    findings,
                    selected: None,
                });
                self.diagnostics.eco_active = false;
                self.diagnostics.active = check;
                self.diagnostics.marker = None;
            }
            Ok(response) => {
                self.status = response
                    .error_message
                    .unwrap_or_else(|| "Check failed".into())
            }
            Err(error) => self.status = error.to_string(),
        }
    }

    pub(super) fn messages_panel(&mut self, ui: &mut egui::Ui) {
        self.jump_messages(ui);
        for &(a, b) in &self.measurement.readings {
            let row = ui.link(format!(
                "Distance {}",
                measure::distances(a, b, self.pcb_grid_mils)
            ));
            if row.clicked() || row.double_clicked() {
                self.focused = Some((Tab::Pcb, b));
                self.jump_marker = self.focused;
                if !self.measurement.visible.contains(&(a, b)) {
                    self.measurement.visible.push((a, b));
                }
                self.status = measure::distances(a, b, self.pcb_grid_mils);
            }
        }
        // Keep the clicked row stationary when its details appear.
        ui.set_min_height(120.0);
        ui.horizontal(|ui| {
            ui.heading("Messages");
            for check in [Check::Erc, Check::Drc] {
                if ui
                    .selectable_label(
                        !self.diagnostics.eco_active && self.diagnostics.active == check,
                        check.name(),
                    )
                    .clicked()
                {
                    self.diagnostics.eco_active = false;
                    self.diagnostics.active = check;
                    self.diagnostics.marker = None;
                }
            }
            if self.diagnostics.eco_revision.is_some()
                && ui
                    .selectable_label(self.diagnostics.eco_active, "ECO")
                    .clicked()
            {
                self.diagnostics.eco_active = true;
                self.diagnostics.marker = None;
            }
            let check = self.diagnostics.active;
            if !self.diagnostics.eco_active && ui.button(format!("Run {}", check.name())).clicked()
            {
                self.check(check.operation());
            }
        });
        if let Some((rev, msg)) = &self.diagnostics.swap {
            ui.label(format!("Part swapping · revision {} · {msg}", rev.sequence));
        }
        if self.diagnostics.eco_active
            && let Some(revision) = self.diagnostics.eco_revision
        {
            ui.label(format!(
                "ECO validation at revision {} · {} errors",
                revision.sequence,
                self.diagnostics.eco_errors.len()
            ));
            egui::ScrollArea::vertical().show(ui, |ui| {
                for reason in &self.diagnostics.eco_errors {
                    ui.label(reason);
                }
            });
            return;
        }
        let check = self.diagnostics.active;
        let Some(report) = self.diagnostics.reports[check as usize].as_mut() else {
            ui.label(format!("Run {} to check this project.", check.name()));
            return;
        };
        if check == Check::Erc {
            self.erc_messages(ui);
            return;
        }
        if report.omitted > 0 {
            ui.label(format!(
                "{} rules disabled, unconfigured or inapplicable",
                report.omitted
            ));
        }
        let fresh = Some(report.revision) == self.revision;
        if fresh {
            ui.label(format!(
                "{} {} at revision {}",
                report.findings.len(),
                if report.findings.len() == 1 {
                    "violation"
                } else {
                    "violations"
                },
                report.revision.sequence
            ));
        } else {
            ui.colored_label(
                Color32::YELLOW,
                format!(
                    "Project changed since revision {}. Run {} again to locate current violations.",
                    report.revision.sequence,
                    check.name()
                ),
            );
        }
        let mut edit = None;
        let mut jump = None;
        let stored = self
            .state
            .as_ref()
            .map(|s| waivers(&s.manifest))
            .unwrap_or_default();
        let mut revoke = None;
        if check == Check::Drc {
            ui.horizontal_wrapped(|ui| {
                ui.label("Filter");
                ui.text_edit_singleline(&mut self.diagnostics.filter);
                ui.checkbox(&mut self.diagnostics.hide_waived, "Hide waived");
                ui.small(format!(
                    "{} saved waivers · raw totals include waived items",
                    stored.len()
                ));
            });
        }
        let query = self.diagnostics.filter.to_lowercase();
        egui::ScrollArea::vertical().show(ui, |ui| {
            if check == Check::Drc && !stored.is_empty() {
                ui.collapsing("Saved waivers", |ui| {
                    for (key, reason) in &stored {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "{} · {reason}",
                                key.chars().take(10).collect::<String>()
                            ));
                            if ui.small_button("Revoke").clicked() {
                                revoke = Some(key.clone());
                            }
                        });
                    }
                });
            }
            for (index, finding) in report.findings.iter().enumerate() {
                let key = if check == Check::Drc {
                    finding_key(finding)
                } else {
                    String::new()
                };
                let reason = stored.get(&key);
                if check == Check::Drc
                    && ((reason.is_some() && self.diagnostics.hide_waived)
                        || (!query.is_empty()
                            && !format!(
                                "{} {} {}",
                                finding.rule_id,
                                finding.explanation,
                                reason.map_or("", String::as_str)
                            )
                            .to_lowercase()
                            .contains(&query)))
                {
                    continue;
                }
                let badge = if reason.is_some() { "[Waived] " } else { "" };
                let severity = match finding.severity {
                    Severity::Fatal => "Fatal Error",
                    Severity::Error => "Error",
                    Severity::Warning => "Warning",
                };
                let row = ui.selectable_label(
                    report.selected == Some(index),
                    format!(
                        "{badge}{severity}   {}   {}",
                        finding.rule_id, finding.explanation
                    ),
                );
                if fresh && check == Check::Drc {
                    row.context_menu(|ui| {
                        if reason.is_some() {
                            if ui.button("Revoke Waiver").clicked() {
                                revoke = Some(key.clone());
                                ui.close();
                            }
                        } else if ui.button("Waive Selected Violations…").clicked() {
                            self.diagnostics.waiver =
                                Some((key.clone(), String::new(), report.revision));
                            ui.close();
                        }
                    });
                }
                if row.clicked() || row.double_clicked() {
                    report.selected = Some(index);
                }
                if fresh && row.double_clicked() {
                    jump = Some((finding.clone(), None));
                }
                if report.selected != Some(index) {
                    continue;
                }
                ui.indent(index, |ui| {
                    if fresh && check == Check::Drc {
                        if let Some(reason) = reason {
                            ui.label(format!("Waived · {reason}"));
                            if ui.button("Revoke Waiver").clicked() {
                                revoke = Some(key.clone());
                            }
                        } else if ui.button("Waive Violation…").clicked() {
                            self.diagnostics.waiver =
                                Some((key.clone(), String::new(), report.revision));
                        }
                    }
                    if let Some(measured) = finding.measured {
                        let mut info = format!("Measured {} mm", selection::width_mm(measured));
                        if let Some(required) = finding.required {
                            info.push_str(&format!(
                                "   Required {} mm",
                                selection::width_mm(required)
                            ));
                        }
                        ui.label(info);
                    }
                    ui.add_enabled_ui(fresh, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if let Some((_, tail)) = finding.explanation.split_once(" · Rule #")
                                && let Some(row) = tail
                                    .split_whitespace()
                                    .next()
                                    .and_then(|s| s.parse::<usize>().ok())
                                && ui.button("Edit Rule").clicked()
                            {
                                edit = Some((0, row.saturating_sub(1)))
                            } else if finding.explanation.contains(" · Profile · ")
                                && ui.button("Edit Profile").clicked()
                            {
                                edit = Some((2, 0))
                            }
                            if ui.button("Locate violation").clicked() {
                                jump = Some((finding.clone(), None));
                            }
                            let Some(state) = &self.state else {
                                return;
                            };
                            let mut seen = HashSet::new();
                            for &id in &finding.object_ids {
                                if seen.insert(id)
                                    && object_position(state, check.tab(), id).is_some()
                                    && ui
                                        .link(object_name(state, id))
                                        .on_hover_text(id.to_string())
                                        .clicked()
                                {
                                    jump = Some((finding.clone(), Some(id)));
                                }
                            }
                        })
                    });
                });
            }
        });
        if let Some(key) = revoke {
            self.apply_waiver(key, String::new(), false);
        }
        if let Some((tab, row)) = edit {
            self.physical_ui.tab = tab;
            self.physical_ui.row = row;
            self.open_requirement(1);
        }
        if let Some((finding, target)) = jump {
            self.locate_finding(check, &finding, target);
        }
    }

    fn locate_finding(&mut self, check: Check, finding: &Finding, target: Option<Id>) {
        if check == Check::Erc {
            let Some(t) = finding.targets.first() else {
                self.status = "No drawing target available".into();
                return;
            };
            let (object, channel) = self
                .documents
                .full_schematic
                .as_ref()
                .and_then(|s| eda_engine::channels::locate(s, t.object_id))
                .map_or((t.object_id, None), |(part, channel, _)| (part.id, channel));
            let tab = self.tab_for_object(object);
            if self.document_id(tab) != Some(t.document_id) {
                self.status = "Drawing target unavailable. Validate again.".into();
                return;
            }
            self.select_tab(tab);
            if self.tab != tab || self.flow.editing() {
                return;
            }
            self.reset_editor_interaction();
            self.documents.hierarchy.compiled = channel;
            self.selection.replace(Some(object));
            self.focused = Some((tab, t.position));
            self.diagnostics.marker = self.revision.map(|r| (tab, t.position, r));
            self.status = target_text(t);
            return;
        }
        let tab = check.tab();
        self.select_tab(tab);
        let Some(state) = &self.state else {
            return;
        };
        let position_for = |id: Id| object_position(state, tab, id);
        let mut ids = finding.object_ids.clone();
        selection::retain_present(&mut ids, state, tab);
        ids.sort_unstable();
        ids.dedup();
        let position = target
            .and_then(position_for)
            .or(finding.position)
            .or_else(|| ids.first().copied().and_then(position_for));
        let Some(position) = position else {
            return;
        };
        let layer = target
            .into_iter()
            .chain(ids.iter().copied())
            .find_map(|id| {
                state
                    .pcb
                    .tracks
                    .iter()
                    .find(|t| t.id == id)
                    .map(|t| t.layer)
            });
        self.select_tab(tab);
        self.reset_editor_interaction();
        if let Some(id) = target {
            self.selection.replace(Some(id));
        } else {
            self.selection.ids = ids;
        }
        if let Some(layer) = layer {
            self.activate_layer(layer);
            if layer.bit() > 2 {
                self.stack_ui.hidden &= !layer.bit()
            } else if layer == Layer::TopCopper {
                self.view_top_copper = true;
            } else {
                self.view_bottom_copper = true;
            }
        }
        self.focused = Some((tab, position));
        self.diagnostics.marker = self.revision.map(|revision| (tab, position, revision));
    }
}

impl DesktopApp {
    pub(super) fn project_options(&mut self, ctx: &egui::Context) {
        if !self.show_project_options {
            self.diagnostics.parameters = None;
            return;
        }
        let (Some(state), Some(revision)) = (self.state.as_ref(), self.revision) else {
            return;
        };

        let mut apply = false;
        let mut cancel = false;
        let draft = self
            .diagnostics
            .parameters
            .get_or_insert_with(|| parameters::Draft::new(revision, &state.manifest));
        surface::tool("Options for PCB Project")
            .default_width(595.)
            .default_height(590.)
            .vscroll(true)
            .open(&mut self.show_project_options)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "{} · {}",
                        state.manifest.name,
                        state.manifest.workflow()
                    ));
                    for (page, label) in [
                        "Error Reporting",
                        "Connection Matrix",
                        "Parameters",
                        "Comparator",
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        ui.selectable_value(&mut self.diagnostics.page, page as u8, label);
                    }
                });
                ui.separator();
                let valid = eda_model::parameters::Parameter::validate(&draft.grid.rows);
                if let Err(e) = &valid {
                    ui.colored_label(Color32::LIGHT_RED, e);
                }
                if draft.revision != revision {
                    ui.colored_label(
                        Color32::YELLOW,
                        "Project changed. Copy your edits, then use Parameters · Refresh.",
                    );
                }
                if !draft.error.is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, &draft.error);
                }
                ui.horizontal(|ui| {
                    apply = ui
                        .add_enabled(
                            valid.is_ok() && draft.revision == revision,
                            egui::Button::new("OK"),
                        )
                        .clicked();
                    cancel = ui.button("Cancel").clicked();
                });
                if self.diagnostics.page == 3 {
                    if let Err(e) = self.comparator.ui(ui, &self.client.record.manifest_path) {
                        draft.error = format!("Cannot save comparator · {e:#}");
                    }
                } else if self.diagnostics.page == 2 {
                    if draft.grid.options(ui) {
                        *draft = parameters::Draft::new(revision, &state.manifest);
                    }
                } else {
                    erc_controls(ui, draft, self.diagnostics.page == 1, &mut self.preferences);
                }
                ui.separator();
                ui.small(
                    "OK applies parameters and ERC together. Save the project to persist them.",
                );
            });
        draft.grid.properties(ctx);
        let pending = draft.pending();
        if cancel || !self.show_project_options {
            self.show_project_options = false;
            self.diagnostics.parameters = None;
        } else if apply {
            let parameters = draft.grid.rows.clone();
            let modes = draft.modes.clone();
            if (!pending && modes.is_empty())
                || self.execute_result(Command::SetProjectOptions {
                    parameters: pending.then_some(parameters),
                    modes,
                })
            {
                self.show_project_options = false;
                self.diagnostics.parameters = None;
            } else if let Some(d) = &mut self.diagnostics.parameters {
                d.error = self.status.clone();
            }
        }
    }
}

impl DesktopApp {}

impl DesktopApp {
    pub(super) fn violations_panel(&mut self, ui: &mut egui::Ui) {
        if self.state.as_ref().is_some_and(|s| s.pcb.id.is_nil()) {
            ui.label("Add a PCB before checking design rules.");
            return;
        }
        if ui
            .add_enabled(
                self.diagnostics.omitted_batch_rules.len() < BATCH_RULES.len(),
                egui::Button::new("Run Design Rule Check"),
            )
            .clicked()
        {
            self.check(Operation::DrcRun);
        }
        let Some(report) = &mut self.diagnostics.reports[Check::Drc as usize] else {
            ui.label("Run DRC to inspect violations.");
            return;
        };
        if report.omitted > 0 {
            ui.label(format!(
                "{} rules disabled, unconfigured or inapplicable",
                report.omitted
            ));
        }
        let fresh = Some(report.revision) == self.revision;
        ui.label(format!(
            "{} violations · revision {}",
            report.findings.len(),
            report.revision.sequence
        ));
        if !fresh {
            ui.colored_label(
                Color32::YELLOW,
                "Board changed. Rerun DRC to locate violations.",
            );
        }
        let stored = self
            .state
            .as_ref()
            .map(|s| waivers(&s.manifest))
            .unwrap_or_default();
        let mut revoke = None;
        ui.checkbox(&mut self.diagnostics.hide_waived, "Hide waived");
        let mut groups = std::collections::BTreeMap::new();
        for (index, finding) in report.findings.iter().enumerate() {
            if self.diagnostics.hide_waived && stored.contains_key(&finding_key(finding)) {
                continue;
            }
            groups
                .entry(&finding.rule_id)
                .or_insert_with(Vec::new)
                .push((index, finding));
        }
        let mut jump = None;
        for (rule, items) in groups {
            egui::CollapsingHeader::new(format!("{rule} ({})", items.len()))
                .id_salt(rule)
                .show(ui, |ui| {
                    for (i, f) in items {
                        ui.push_id(i, |ui| {
                            let selected = report.selected == Some(i);
                            let key = finding_key(f);
                            let reason = stored.get(&key);
                            let label = if reason.is_some() {
                                format!("[Waived] {}", f.explanation)
                            } else {
                                f.explanation.clone()
                            };
                            let row =
                                ui.add_enabled(fresh, egui::Button::selectable(selected, label));
                            if fresh {
                                row.context_menu(|ui| {
                                    if reason.is_some() {
                                        if ui.button("Revoke Waiver").clicked() {
                                            revoke = Some(key.clone());
                                            ui.close();
                                        }
                                    } else if ui.button("Waive Selected Violations…").clicked() {
                                        self.diagnostics.waiver =
                                            Some((key.clone(), String::new(), report.revision));
                                        ui.close();
                                    }
                                });
                            }
                            if selected && let Some(why) = reason {
                                ui.label(why);
                            }
                            if row.clicked() {
                                report.selected = Some(i);
                                jump = Some(f.clone());
                            }
                            if report.selected == Some(i) {
                                if let (Some(m), Some(r)) = (f.measured, f.required) {
                                    ui.label(format!(
                                        "Measured {} mm · required {} mm",
                                        selection::width_mm(m),
                                        selection::width_mm(r)
                                    ));
                                }
                                if let Some(state) = &self.state {
                                    for &id in &f.object_ids {
                                        ui.label(object_name(state, id));
                                    }
                                }
                            }
                        });
                    }
                });
        }
        if let Some(key) = revoke {
            self.apply_waiver(key, String::new(), false);
        }
        if let Some(f) = jump {
            self.locate_finding(Check::Drc, &f, None);
        }
    }
}

impl DesktopApp {
    fn apply_waiver(&mut self, key: String, reason: String, enabled: bool) {
        if self.execute_result(Command::SetDrcWaiver {
            key,
            reason,
            enabled,
        }) {
            self.check(Operation::DrcRun);
        }
    }
    fn waiver_dialog(&mut self, ctx: &egui::Context) {
        let Some((key, mut reason, rev)) = self.diagnostics.waiver.take() else {
            return;
        };
        let mut apply = false;
        let fresh = self.revision == Some(rev);
        let modal = surface::dialog(ctx, "waiver").show(ctx, |ui| {
            surface::title(ui, "Waive Violation", surface::Size::Form);
            ui.label("Reason for accepting this exact result");
            let response = ui.text_edit_singleline(&mut reason);
            if !fresh {
                ui.colored_label(
                    Color32::YELLOW,
                    "Project changed. Cancel and run DRC again.",
                );
            }
            let ready = fresh && !reason.trim().is_empty() && reason.len() <= 512;
            ui.horizontal(|ui| {
                if ui.add_enabled(ready, egui::Button::new("Waive")).clicked()
                    || (ready
                        && response.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    apply = true;
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if apply {
            self.apply_waiver(key, reason, true);
        } else if !modal.should_close() {
            self.diagnostics.waiver = Some((key, reason, rev));
        }
    }
}

const MODES: [ReportMode; 5] = [
    ReportMode::NoReport,
    ReportMode::Warning,
    ReportMode::Error,
    ReportMode::Fatal,
    ReportMode::Inherit,
];
fn stage(d: &mut parameters::Draft, key: String, mode: ReportMode) {
    if reporting::set(&mut d.manifest, &key, mode).is_ok() {
        d.modes.insert(key, mode);
    }
}
fn erc_controls(
    ui: &mut egui::Ui,
    d: &mut parameters::Draft,
    matrix: bool,
    prefs: &mut preferences::Preferences,
) {
    let types = reporting::PIN_TYPES;
    let mut keys = vec![];
    if matrix {
        for (i, &a) in types.iter().enumerate() {
            for &b in &types[..=i] {
                keys.push(reporting::pair_key(a, b))
            }
            keys.push(reporting::unconnected_key(a));
        }
    } else {
        keys.extend(reporting::ERC_RULES.iter().map(|(key, _)| key.to_string()));
    }
    ui.horizontal_wrapped(|ui| {
        if !matrix {
            ui.add_enabled_ui(!d.selected.is_empty(), |ui| {
                ui.menu_button(format!("Set Selected ({})", d.selected.len()), |ui| {
                    for mode in MODES {
                        if ui.button(mode.label()).clicked() {
                            for i in d.selected.clone() {
                                stage(d, keys[i].clone(), mode);
                            }
                            ui.close();
                        }
                    }
                });
            });
        }
        ui.menu_button(
            if matrix {
                "Set All Cells"
            } else {
                "Set All Rules"
            },
            |ui| {
                for mode in MODES {
                    if ui.button(mode.label()).clicked() {
                        for key in &keys {
                            stage(d, key.clone(), mode);
                        }
                        ui.close();
                    }
                }
            },
        );
        ui.menu_button("Defaults", |ui| {
            ui.small("Applies to this page");
            if ui.button("Installation Defaults").clicked() {
                for key in &keys {
                    stage(d, key.clone(), ReportMode::Inherit)
                }
                ui.close();
            }
            if let Some(defaults) = &prefs.erc_defaults
                && keys.iter().any(|k| defaults.contains_key(k))
                && ui.button("Restore User Defaults").clicked()
            {
                for key in &keys {
                    if let Some(&mode) = defaults.get(key) {
                        stage(d, key.clone(), mode)
                    }
                }
                ui.close();
            }
            if ui.button("Save User Defaults Now").clicked() {
                let mut next = prefs.clone();
                let defaults = next.erc_defaults.get_or_insert_with(Default::default);
                for key in keys.iter() {
                    defaults.insert(
                        key.clone(),
                        d.manifest
                            .extensions
                            .get("extension.erc")
                            .and_then(|m| m.get(key))
                            .and_then(|s| serde_json::from_str(s).ok())
                            .unwrap_or(ReportMode::Inherit),
                    );
                }
                match next.save_checked(prefs) {
                    Ok(()) => *prefs = next,
                    Err(e) => d.error = e.to_string(),
                }
                ui.close();
            }
        });
    });
    if matrix {
        ui.small("Click to cycle · right-click to inherit · dot marks override. Ports, entries and No Connect use separate checks.");
        egui::Grid::new("pin_matrix")
            .spacing([4., 3.])
            .show(ui, |ui| {
                ui.strong("Pin type");
                for (j, b) in types.iter().enumerate() {
                    ui.label((j + 1).to_string())
                        .on_hover_text(format!("{b:?}"));
                }
                ui.end_row();
                for i in 0..=types.len() {
                    let a = types.get(i).copied();
                    let label = a.map_or("Unconnected".into(), |a| format!("{}  {a:?}", i + 1));
                    ui.label(&label);
                    for &b in types.iter().take(i + 1) {
                        let ((current, custom), key) = match a {
                            Some(a) => (
                                reporting::pair_mode(&d.manifest, a, b),
                                reporting::pair_key(a, b),
                            ),
                            None => (
                                reporting::unconnected(&d.manifest, b),
                                reporting::unconnected_key(b),
                            ),
                        };
                        let (mark, color, next) = match current {
                            ReportMode::Inherit | ReportMode::NoReport => {
                                ("–", Color32::LIGHT_GREEN, ReportMode::Warning)
                            }
                            ReportMode::Warning => ("W", Color32::YELLOW, ReportMode::Error),
                            ReportMode::Error => ("E", Color32::ORANGE, ReportMode::Fatal),
                            ReportMode::Fatal => ("F", Color32::LIGHT_RED, ReportMode::NoReport),
                        };
                        let cell = ui
                            .add_sized(
                                [29., 20.],
                                egui::Button::new(
                                    egui::RichText::new(format!(
                                        "{mark}{}",
                                        if custom { "·" } else { "" }
                                    ))
                                    .color(Color32::BLACK),
                                )
                                .fill(color),
                            )
                            .on_hover_text(format!("{b:?} × {label} · {}", current.label()));
                        if cell.clicked() || cell.secondary_clicked() {
                            stage(
                                d,
                                key,
                                if cell.secondary_clicked() {
                                    ReportMode::Inherit
                                } else {
                                    next
                                },
                            );
                        }
                    }
                    ui.end_row();
                }
            });
        ui.small("– No Report     W Warning     E Error     F Fatal Error");
        return;
    }
    ui.small("Ctrl/Shift-click violation names to select. Unused sub-part defaults to No Report in Copperfold.");
    egui::ScrollArea::vertical()
        .max_height(380.)
        .show(ui, |ui| {
            for (group, start, end) in [
                ("Hierarchy and nets", 0, 10),
                ("Drawing and connectivity", 10, 18),
                ("Components and electrical checks", 18, keys.len()),
            ] {
                egui::CollapsingHeader::new(group)
                    .default_open(true)
                    .show(ui, |ui| {
                        egui::Grid::new(group).striped(true).show(ui, |ui| {
                            for i in start..end {
                                let (rule, name) = reporting::ERC_RULES[i];
                                let row = ui
                                    .selectable_label(d.selected.contains(&i), name)
                                    .on_hover_text(rule);
                                if row.clicked() {
                                    let m = ui.input(|i| i.modifiers);
                                    if !m.command {
                                        d.selected.clear()
                                    }
                                    if m.shift {
                                        d.selected.extend(i.min(d.anchor)..=i.max(d.anchor));
                                    } else {
                                        d.anchor = i;
                                        if !d.selected.insert(i) {
                                            d.selected.remove(&i);
                                        }
                                    }
                                }
                                let original = reporting::mode(&d.manifest, rule);
                                let mut edited = original;
                                egui::ComboBox::from_id_salt(rule)
                                    .selected_text(edited.label())
                                    .show_ui(ui, |ui| {
                                        for mode in MODES {
                                            ui.selectable_value(&mut edited, mode, mode.label());
                                        }
                                    });
                                if original != edited {
                                    stage(d, rule.into(), edited)
                                }
                                ui.end_row();
                            }
                        });
                    });
            }
        });
}
impl DesktopApp {
    pub(super) fn previous_message(&mut self) {
        self.reveal(PanelTab::Messages);
        let check = self.diagnostics.active;
        if self.diagnostics.eco_active {
            return;
        }
        let Some(report) = self.diagnostics.reports[check as usize].as_mut() else {
            return;
        };
        if report.findings.is_empty() || Some(report.revision) != self.revision {
            return;
        }
        let index = report
            .selected
            .unwrap_or(0)
            .checked_sub(1)
            .unwrap_or(report.findings.len() - 1);
        report.selected = Some(index);
        let finding = report.findings[index].clone();
        self.locate_finding(check, &finding, None)
    }
}
impl DesktopApp {
    fn erc_messages(&mut self, ui: &mut egui::Ui) {
        let Some(report) = self.diagnostics.reports[0].as_mut() else {
            return;
        };
        let fresh = self.revision == Some(report.revision);
        let mut jump = None;
        let mut clear = None;
        let mut all = false;
        let mut export = false;
        let mut copy = None;
        let mut group = self.diagnostics.group;
        let mut sort = self.diagnostics.sort;
        let menu = |ui: &mut egui::Ui, group: &mut bool, sort: &mut usize| {
            ui.checkbox(group, "Group by rule");
            for (i, name) in ["Rule", "Severity", "Message"].iter().enumerate() {
                ui.selectable_value(sort, i, format!("Sort by {name}"));
            }
        };
        ui.horizontal_wrapped(|ui| {
            let project = self.state.as_ref().map_or("", |s| s.manifest.name.as_str());
            ui.label(format!(
                "{project} · revision {} · {} shown",
                report.revision.sequence,
                report.findings.len()
            ))
            .on_hover_text(format!(
                "{} rules omitted. Clearing messages only changes this list.",
                report.omitted
            ));
            ui.menu_button("Messages…", |ui| {
                menu(ui, &mut group, &mut sort);
                if let Some(i) = report.selected {
                    if ui.button("Copy Selected").clicked() {
                        copy = Some(i);
                        ui.close()
                    }
                    if ui.button("Clear Selected").clicked() {
                        clear = Some(i);
                        ui.close()
                    }
                }
                if ui.button("Clear All").clicked() {
                    all = true;
                    ui.close()
                }
                if ui.button("Export Report…").clicked() {
                    export = true;
                    ui.close()
                }
            });
        });
        if !fresh {
            ui.colored_label(
                Color32::ORANGE,
                "Project changed. Validate again before locating objects.",
            );
        }
        let mut order = (0..report.findings.len()).collect::<Vec<_>>();
        order.sort_by_key(|&i| {
            let f = &report.findings[i];
            (
                if group || sort == 0 {
                    &f.rule_id[..]
                } else {
                    ""
                },
                if sort == 1 { f.severity as u8 } else { 0 },
                if sort == 2 { &f.explanation[..] } else { "" },
            )
        });
        let mut heading = None;
        ui.columns(2, |columns| {
            let [summary, details] = columns else {
                unreachable!()
            };
            egui::ScrollArea::vertical()
                .id_salt("summary")
                .min_scrolled_height(22.)
                .auto_shrink([false, false])
                .show(summary, |ui| {
                    for i in order {
                        let f = &report.findings[i];
                        if group && heading != Some(&f.rule_id) {
                            ui.strong(&f.rule_id);
                            heading = Some(&f.rule_id);
                        }
                        let row = ui
                            .selectable_label(
                                report.selected == Some(i),
                                format!("{:?}   {}   {}", f.severity, f.rule_id, f.explanation),
                            )
                            .on_hover_text(message_text(f));
                        if row.clicked() || row.secondary_clicked() {
                            report.selected = Some(i);
                        }
                        if fresh && row.double_clicked() {
                            jump = Some((i, 0));
                        }
                        row.context_menu(|ui| {
                            if ui.button("Copy").clicked() {
                                copy = Some(i);
                                ui.close()
                            }
                            if ui.button("Clear Selected").clicked() {
                                clear = Some(i);
                                ui.close()
                            }
                            if ui.button("Clear All").clicked() {
                                all = true;
                                ui.close()
                            }
                            if ui.button("Export Report…").clicked() {
                                export = true;
                                ui.close()
                            }
                            menu(ui, &mut group, &mut sort);
                        });
                    }
                });
            self.diagnostics.sort = sort;
            self.diagnostics.group = group;
            egui::ScrollArea::vertical()
                .id_salt("objects")
                .min_scrolled_height(22.)
                .show(details, |ui| {
                    if let Some(i) = report.selected {
                        let f = &report.findings[i];
                        if f.targets.is_empty() {
                            ui.label("No drawing target available.");
                        }
                        for (j, t) in f.targets.iter().enumerate() {
                            let r = ui
                                .selectable_label(
                                    self.diagnostics.detail == Some((i, j)),
                                    target_text(t),
                                )
                                .on_hover_text(format!(
                                    "{} · {} · {:?}\nDouble-click to locate",
                                    t.document_id, t.object_id, t.pin_id
                                ));
                            if r.clicked() {
                                self.diagnostics.detail = Some((i, j))
                            }
                            if fresh && r.double_clicked() {
                                jump = Some((i, j));
                            }
                        }
                    } else {
                        ui.weak("Select a message to see its objects. Double-click to locate.");
                    }
                });
        });
        if let Some(i) = copy {
            ui.ctx().copy_text(message_text(&report.findings[i]))
        }
        if export
            && let Some(path) = rfd::FileDialog::new()
                .set_file_name("validation.json")
                .save_file()
        {
            let data = serde_json::json!({"revision":report.revision,"findings":report.findings,"omitted_rules":report.omitted,"stale":!fresh});
            self.status = match std::fs::File::create_new(path)
                .and_then(|f| serde_json::to_writer_pretty(f, &data).map_err(std::io::Error::other))
            {
                Ok(()) => "Exported displayed messages".into(),
                Err(e) => format!("Choose a new report file · {e}"),
            };
        }
        if all || clear.is_some() {
            if all {
                report.findings.clear()
            } else if let Some(i) = clear {
                report.findings.remove(i);
            }
            report.selected = None;
            self.diagnostics.marker = None;
            self.diagnostics.detail = None;
        } else if let Some((i, j)) = jump {
            let mut f = report.findings[i].clone();
            if j < f.targets.len() {
                f.targets.swap(0, j);
            }
            let target = f.targets.first().map(|t| t.object_id);
            self.locate_finding(Check::Erc, &f, target);
        }
    }
    pub(super) fn erc_markers(&self, ui: &egui::Ui, view: &View, painter: &egui::Painter) {
        if !self.tab.is_schematic() {
            return;
        }
        let Some(report) = self.diagnostics.reports[0]
            .as_ref()
            .filter(|r| Some(r.revision) == self.revision)
        else {
            return;
        };
        let doc = self.document_id(self.tab);
        let mut drawn = HashSet::new();
        // One hover target and one squiggle per anchor, highest severity first.
        for severity in [Severity::Fatal, Severity::Error, Severity::Warning] {
            for (index, f) in report
                .findings
                .iter()
                .enumerate()
                .filter(|(_, f)| f.severity == severity)
            {
                for t in &f.targets {
                    if Some(t.document_id) != doc {
                        continue;
                    }
                    let p = view.screen(t.position);
                    if !painter.clip_rect().contains(p)
                        || !drawn.insert((p.x.round() as i32, p.y.round() as i32))
                    {
                        continue;
                    }
                    let color = match f.severity {
                        Severity::Warning => Color32::YELLOW,
                        Severity::Error => Color32::ORANGE,
                        Severity::Fatal => Color32::RED,
                    };
                    painter.add(egui::Shape::line(
                        (0..=8)
                            .map(|i| p + egui::vec2((i * 3 - 12) as f32, 6. + (i % 2) as f32 * 3.))
                            .collect(),
                        Stroke::new(1.5, color),
                    ));
                    let rect = egui::Rect::from_center_size(p, egui::vec2(26., 20.));
                    if ui.rect_contains_pointer(rect) {
                        ui.interact(
                            rect,
                            ui.scope_id().with(("erc", index, t.object_id, t.pin_id)),
                            egui::Sense::hover(),
                        )
                        .on_hover_text(message_text(f));
                    }
                }
            }
        }
    }
}
fn target_text(t: &eda_model::rules::FindingTarget) -> String {
    format!(
        "{}   ({}, {}) mm",
        t.name,
        requirements::length(t.position.x, true),
        requirements::length(t.position.y, true)
    )
}
fn message_text(f: &Finding) -> String {
    format!(
        "{:?} · {} · {}\n{}",
        f.severity,
        f.rule_id,
        f.explanation,
        f.targets
            .iter()
            .map(target_text)
            .collect::<Vec<_>>()
            .join("\n")
    )
}
