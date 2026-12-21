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
    parameters: Option<parameters::Draft>,
    waiver: Option<(String, String, ProjectRevision)>,
    filter: String,
    hide_waived: bool,
    reports: [Option<Report>; 2],
    omitted_batch_rules: HashSet<String>,
    active: Check,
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
                if check == Check::Drc || !findings.is_empty() {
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
        let tab = if check.tab().is_schematic() {
            target
                .or_else(|| finding.object_ids.first().copied())
                .map_or(Tab::Schematic, |id| self.tab_for_object(id))
        } else {
            check.tab()
        };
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
        let mut change = None;
        let mut apply = false;
        let mut cancel = false;
        let draft = self
            .diagnostics
            .parameters
            .get_or_insert_with(|| parameters::Draft::new(revision, &state.manifest));
        surface::tool("Options for PCB Project")
            .default_width(490.)
            .vscroll(true)
            .open(&mut self.show_project_options)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(state.manifest.workflow());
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
                if self.diagnostics.page == 3 {
                    if let Err(e) = self.comparator.ui(ui, &self.client.record.manifest_path) {
                        draft.error = format!("Cannot save comparator · {e:#}");
                    }
                } else if self.diagnostics.page == 2 {
                    if draft.grid.options(ui) {
                        *draft = parameters::Draft::new(revision, &state.manifest);
                    }
                } else {
                    if draft.pending() {
                        ui.colored_label(
                            Color32::YELLOW,
                            "Apply parameters with OK or Cancel before editing ERC.",
                        );
                    }
                    ui.add_enabled_ui(!draft.pending() && draft.revision == revision, |ui| {
                        erc_controls(ui, state, self.diagnostics.page == 1, &mut change);
                    });
                }
                ui.separator();
                ui.small("ERC changes apply immediately. Cancel discards parameter edits only.");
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
            });
        draft.grid.properties(ctx);
        let pending = draft.pending();
        if cancel || !self.show_project_options {
            self.show_project_options = false;
            self.diagnostics.parameters = None;
        } else if apply {
            let parameters = draft.grid.rows.clone();
            if !pending || self.execute_result(Command::SetProjectParameters { parameters }) {
                self.show_project_options = false;
                self.diagnostics.parameters = None;
            } else if let Some(d) = &mut self.diagnostics.parameters {
                d.error = self.status.clone();
            }
        } else if let Some(change) = change
            && !pending
            && draft.revision == revision
            && self.execute_result(change)
        {
            self.diagnostics.parameters = None;
        }
    }
}

impl DesktopApp {
    pub(super) fn annotation_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut duplicates) = self.annotate else {
            return;
        };
        let Some(state) = &self.state else {
            return;
        };
        let mut apply = false;
        let mut pack = None;
        let mut scope = None;
        let mut full = state.clone();
        if let Some(sch) = &self.documents.full_schematic {
            full.schematic = sch.clone();
        }
        let dialog = surface::dialog(ctx, "annotate_schematic").show(ctx, |ui| {
            surface::title(ui, "Annotate Schematics", surface::Size::Review);
            ui.checkbox(
                &mut self.numbering.renumber,
                "Reset all unlocked designators",
            );
            ui.add_enabled_ui(!self.numbering.renumber, |ui| {
                ui.checkbox(&mut duplicates, "Reset duplicate designators");
            });
            ui.horizontal(|ui| {
                ui.label("Start at");
                ui.add(egui::DragValue::new(&mut self.numbering.start).range(1..=u32::MAX));
                ui.selectable_value(&mut self.numbering.columns_first, false, "Across then down");
                ui.selectable_value(&mut self.numbering.columns_first, true, "Down then across");
            });
            ui.checkbox(&mut self.pack_sheet_only, "Active sheet only");
            scope = self
                .pack_sheet_only
                .then(|| state.schematic.sheets.first().map(|s| s.id))
                .flatten();
            if full
                .schematic
                .components
                .iter()
                .any(|c| c.package_id.is_some())
            {
                ui.collapsing("Complete Existing Packages", |ui| {
                    ui.checkbox(&mut self.pack_strict, "Require matching PartId");
                    let plans = eda_engine::multipart::packing(&full, scope, self.pack_strict);
                    for row in &plans {
                        ui.label(format!("{} → {}", row.current, row.proposed));
                    }
                    if ui
                        .add_enabled(
                            !plans.is_empty(),
                            egui::Button::new("Apply packaging changes"),
                        )
                        .clicked()
                    {
                        pack = Some(Command::PackComponents {
                            sheet_id: scope,
                            strict_matching: self.pack_strict,
                        });
                        ui.close();
                    }
                });
            }
            let rows = eda_engine::annotation::plan(&full, duplicates, scope, self.numbering);
            ui.strong(format!("Proposed changes ({})", rows.len()));
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    egui::Grid::new("annotation_changes")
                        .striped(true)
                        .show(ui, |ui| {
                            ui.strong("Current");
                            ui.strong("Proposed");
                            ui.strong("Parts");
                            ui.end_row();
                            for row in &rows {
                                ui.label(row.current);
                                ui.label(&row.proposed);
                                if let Some(c) = full
                                    .schematic
                                    .components
                                    .iter()
                                    .find(|c| c.id == row.component_id)
                                {
                                    let mut parts: Vec<_> = full
                                        .schematic
                                        .components
                                        .iter()
                                        .filter(|p| {
                                            p.package_id.is_some() && p.package_id == c.package_id
                                        })
                                        .filter_map(|p| {
                                            full.symbols
                                                .symbols
                                                .iter()
                                                .find(|s| s.id == p.symbol_id)?
                                                .unit
                                                .map(|u| u.suffix())
                                        })
                                        .collect();
                                    parts.sort();
                                    ui.label(parts.join(", "));
                                }
                                ui.end_row();
                            }
                        });
                });
            ui.horizontal(|ui| {
                if ui.button("Close").clicked() {
                    ui.close();
                }
                if ui
                    .add_enabled(!rows.is_empty(), egui::Button::new("Accept Changes"))
                    .clicked()
                {
                    apply = true;
                    ui.close();
                }
            });
        });
        self.annotate = (!dialog.should_close()).then_some(duplicates);
        if let Some(cmd) = pack {
            self.execute(cmd);
        }
        if apply {
            self.execute(Command::AnnotateSchematic {
                numbering: self.numbering,
                sheet_id: scope,
                reset_duplicates: duplicates,
            });
        }
    }
}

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

fn erc_controls(
    ui: &mut egui::Ui,
    state: &ProjectState,
    matrix: bool,
    change: &mut Option<Command>,
) {
    if matrix {
        ui.label("Pin pairs · Click to cycle severity. Right-click to inherit. A dot marks a custom cell.");
        ui.small("No-connect pins use Connected no-connect pins under Error Reporting.");
        egui::Grid::new("pin_matrix")
            .striped(true)
            .spacing([4., 3.])
            .show(ui, |ui| {
                ui.strong("Pin type");
                for j in 0..reporting::PIN_TYPES.len() {
                    ui.add_sized(
                        [28., 20.],
                        egui::Label::new(egui::RichText::new((j + 1).to_string()).strong()),
                    );
                }
                ui.end_row();
                for (i, &a) in reporting::PIN_TYPES.iter().enumerate() {
                    ui.label(format!("{}  {a:?}", i + 1));
                    for &b in &reporting::PIN_TYPES[..=i] {
                        let (current, custom) = reporting::pair_mode(&state.manifest, a, b);
                        let (mark, color, next) = match current {
                            ReportMode::NoReport | ReportMode::Inherit => {
                                ("–", Color32::GRAY, ReportMode::Warning)
                            }
                            ReportMode::Warning => ("W", Color32::YELLOW, ReportMode::Error),
                            ReportMode::Error => ("E", Color32::LIGHT_RED, ReportMode::Fatal),
                            ReportMode::Fatal => {
                                ("F", Color32::from_rgb(255, 90, 130), ReportMode::NoReport)
                            }
                        };
                        let cell = ui
                            .add_sized(
                                [28., 20.],
                                egui::Button::new(
                                    egui::RichText::new(format!(
                                        "{mark}{}",
                                        if custom { "·" } else { "" }
                                    ))
                                    .color(color),
                                ),
                            )
                            .on_hover_text(format!("{a:?} × {b:?} · {}", current.label()));
                        if cell.clicked() || cell.secondary_clicked() {
                            *change = Some(Command::SetErcMode {
                                rule_id: reporting::pair_key(a, b),
                                mode: if cell.secondary_clicked() {
                                    ReportMode::Inherit
                                } else {
                                    next
                                },
                            });
                        }
                    }
                    ui.end_row();
                }
            });
        ui.small("– No Report     W Warning     E Error     F Fatal Error");
        return;
    }
    egui::Grid::new("report_modes")
        .striped(true)
        .show(ui, |ui| {
            ui.strong("Violation");
            ui.strong("Report Mode");
            ui.end_row();
            for &(rule, name) in reporting::ERC_RULES {
                let original = reporting::mode(&state.manifest, rule);
                let mut edited = original;
                ui.label(name);
                egui::ComboBox::from_id_salt(rule)
                    .selected_text(edited.label())
                    .show_ui(ui, |ui| {
                        for mode in [
                            ReportMode::NoReport,
                            ReportMode::Warning,
                            ReportMode::Error,
                            ReportMode::Fatal,
                        ] {
                            ui.selectable_value(&mut edited, mode, mode.label());
                        }
                    });
                ui.end_row();
                if edited != original {
                    *change = Some(Command::SetErcMode {
                        rule_id: rule.into(),
                        mode: edited,
                    });
                }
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
