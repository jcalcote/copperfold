use super::*;
use crate::desktop::surface;
use eda_engine::eco::{EcoRow, RowCheck};

#[derive(Default)]
pub(super) struct Review {
    objects: HashMap<Id, (&'static str, String)>,
    selected: HashSet<Id>,
    anchor: Option<Id>,
    errors_only: bool,
    report: Option<String>,
    error: Option<String>,
}

impl Review {
    pub(super) fn new(proposal: &EcoProposal, state: Option<&ProjectState>) -> Self {
        Self {
            objects: proposal
                .rows
                .iter()
                .map(|r| (r.id, describe(&r.operation, proposal, state)))
                .collect(),
            selected: proposal.rows.first().map(|r| r.id).into_iter().collect(),
            anchor: proposal.rows.first().map(|r| r.id),
            ..Self::default()
        }
    }
}

// Capture names at comparison time so deleted/renamed objects remain recognizable in the receipt.
fn describe(
    operation: &EcoOperation,
    proposal: &EcoProposal,
    state: Option<&ProjectState>,
) -> (&'static str, String) {
    let part = |id: Id| {
        state
            .and_then(|s| s.pcb.components.iter().find(|p| p.id == id))
            .map_or_else(|| id.to_string(), |p| p.designator.clone())
    };
    let rule = |c: &eda_model::Constraint| {
        if let Some(g) = eda_engine::requirements::group(c) {
            let members = g
                .nets
                .iter()
                .map(|id| {
                    proposal
                        .rows
                        .iter()
                        .find_map(|r| match &r.operation {
                            EcoOperation::UpsertNet { net } if net.id == *id => {
                                Some(net.name.clone())
                            }
                            _ => None,
                        })
                        .or_else(|| {
                            state?
                                .pcb
                                .nets
                                .iter()
                                .find(|n| n.id == *id)
                                .map(|n| n.name.clone())
                        })
                        .unwrap_or_else(|| id.to_string())
                })
                .collect::<Vec<_>>();
            return format!(
                "{} · {} · {} · width (mm) {}",
                c.scope_kind,
                g.name,
                members.join(", "),
                g.width
                    .map(|v| v.map_or("inherit".into(), |v| super::requirements::length(v, true)))
                    .join(" / ")
            );
        }
        let scope = if c.scope_kind == "net" {
            state
                .and_then(|s| s.pcb.nets.iter().find(|n| n.id == c.scope_id))
                .map_or_else(|| c.scope_id.to_string(), |n| n.name.clone())
        } else {
            "Project".into()
        };
        let label = match c.rule_id.as_str() {
            "DRC_TRACK_WIDTH" => "Minimum width",
            "TRACK_WIDTH_PREFERRED" => "Preferred width",
            "DRC_TRACK_WIDTH_MAX" => "Maximum width",
            other => other,
        };
        format!("{scope} · {label} · {} {}", c.value, c.unit)
    };
    match operation {
        EcoOperation::AddComponent { component, .. } => {
            ("Add component", component.designator.clone())
        }
        EcoOperation::UpdateDesignator {
            pcb_component_id,
            designator,
        } => (
            "Change designator",
            format!("{} to {designator}", part(*pcb_component_id)),
        ),
        EcoOperation::RemoveComponent { pcb_component_id } => {
            ("Remove component", part(*pcb_component_id))
        }
        EcoOperation::UpdateFootprint {
            pcb_component_id,
            footprint_id,
            affected_pad_ids,
            affected_route_ids,
            ..
        } => {
            let fp = state
                .and_then(|s| {
                    s.footprints
                        .footprints
                        .iter()
                        .find(|f| f.id == *footprint_id)
                })
                .map_or("unassigned", |f| f.name.as_str());
            let pads: Vec<_> = state
                .into_iter()
                .flat_map(|s| &s.pcb.pads)
                .filter(|p| affected_pad_ids.contains(&p.id))
                .map(|p| p.number.as_str())
                .collect();
            (
                "Change footprint",
                format!(
                    "{} to {fp} · changed pads [{}] · {} routes may detach",
                    part(*pcb_component_id),
                    pads.join(", "),
                    affected_route_ids.len()
                ),
            )
        }
        EcoOperation::ReviewNets { change } => eco_nets::description(change),
        EcoOperation::UpsertNet { net } => {
            let old = state.and_then(|s| s.pcb.nets.iter().find(|n| n.id == net.id));
            let mut label = match old {
                Some(n) if n.name != net.name => format!("{} to {}", n.name, net.name),
                _ => net.name.clone(),
            };
            label.push_str(&format!(" ({} pads)", net.member_pad_ids.len()));
            if old.and_then(|n| n.color) != net.color {
                label.push_str(&net.color.map_or_else(
                    || " · clear color".into(),
                    |[r, g, b]| format!(" · color #{r:02X}{g:02X}{b:02X}"),
                ));
            }
            if let Some(n) = old {
                for r in &proposal.rows {
                    if let EcoOperation::AddComponent { component, pads } = &r.operation {
                        for p in pads.iter().filter(|p| {
                            net.member_pad_ids.contains(&p.id) && !n.member_pad_ids.contains(&p.id)
                        }) {
                            label
                                .push_str(&format!(" · add {}-{}", component.designator, p.number));
                        }
                    }
                }
            }
            (
                if old.is_some() {
                    "Update net"
                } else {
                    "Add net"
                },
                label,
            )
        }
        EcoOperation::RemoveNet { net_id } => (
            "Remove net",
            state
                .and_then(|s| s.pcb.nets.iter().find(|n| n.id == *net_id))
                .map_or_else(|| net_id.to_string(), |n| n.name.clone()),
        ),
        EcoOperation::UpsertConstraint { constraint } => ("Update rule", rule(constraint)),
        EcoOperation::DifferentialPairs { pairs } => (
            "Update differential pairs",
            if pairs.is_empty() {
                "Remove schematic pair assignments".into()
            } else {
                pairs
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            },
        ),
        EcoOperation::RemoveConstraint { constraint_id } => (
            "Remove rule",
            state
                .and_then(|s| {
                    s.pcb
                        .applied_constraints
                        .iter()
                        .find(|c| c.id == *constraint_id)
                })
                .map_or_else(|| constraint_id.to_string(), rule),
        ),
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Status {
    Blank,
    Passed,
    Failed,
    Done,
    Pending,
    Skipped,
}

impl Status {
    fn text(self) -> &'static str {
        match self {
            Self::Blank => "",
            Self::Passed => "Pass",
            Self::Failed => "Fail",
            Self::Done => "Done",
            Self::Pending => "Pending",
            Self::Skipped => "Skipped",
        }
    }

    fn cell(self, ui: &mut egui::Ui) {
        if !matches!(self, Self::Passed | Self::Failed | Self::Done) {
            ui.weak(self.text());
            return;
        }
        let failed = self == Self::Failed;
        let color = if failed {
            ui.visuals().error_fg_color
        } else if ui.visuals().dark_mode {
            Color32::LIGHT_GREEN
        } else {
            Color32::DARK_GREEN
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
            let p = |x, y| rect.min + Vec2::new(x, y);
            let stroke = Stroke::new(2.0, color);
            if failed {
                ui.painter().line_segment([p(2., 2.), p(10., 10.)], stroke);
                ui.painter().line_segment([p(2., 10.), p(10., 2.)], stroke);
            } else {
                ui.painter().line_segment([p(1., 6.), p(4., 9.)], stroke);
                ui.painter().line_segment([p(4., 9.), p(11., 2.)], stroke);
            }
            ui.colored_label(color, self.text());
        });
    }
}

struct RowStatus<'a> {
    check: Status,
    done: Status,
    message: &'a str,
}

fn row_status<'a>(
    row: &'a EcoRow,
    check: Option<&'a RowCheck>,
    enabled: bool,
    receipt: Option<&eda_engine::CommandResult>,
) -> RowStatus<'a> {
    let problem = match &row.operation {
        EcoOperation::ReviewNets { change } => change.problem(),
        _ => None,
    };
    let bridge = matches!(&row.operation, EcoOperation::ReviewNets {change} if change.islands.iter().any(|island| change.destinations(island).len() > 1));
    let mut message = check
        .filter(|_| enabled)
        .and_then(|c| c.reason.as_deref())
        .or(row.reason.as_deref())
        .or(problem)
        .unwrap_or("");
    if message.is_empty() && bridge {
        message =
            "Existing copper bridges the split nets. Repair routing and run DRC after execution.";
    }
    RowStatus {
        check: match check {
            _ if !enabled => Status::Skipped,
            None => Status::Blank,
            Some(c) if c.valid => Status::Passed,
            Some(_) => Status::Failed,
        },
        done: match receipt {
            None => Status::Blank,
            Some(r) if r.changed_object_ids.contains(&row.id) => Status::Done,
            Some(_) if !enabled => Status::Skipped,
            Some(_) => Status::Pending,
        },
        message,
    }
}

impl DesktopApp {
    pub(super) fn clear_eco_checks(&mut self) {
        self.eco_checks.clear();
        self.eco_view.error = None;
        self.eco_view.report = None;
    }

    fn validate_eco(&mut self, proposal: &EcoProposal) -> bool {
        self.clear_eco_checks();
        let result = self.client.request(Operation::EcoValidate {
            proposal: proposal.clone(),
            enabled_row_ids: self.enabled.iter().copied().collect(),
        });
        let error = match result {
            Ok(response) if response.error_code.is_none() => {
                if let Some(rows) = response
                    .result
                    .and_then(|v| serde_json::from_value::<Vec<RowCheck>>(v["rows"].clone()).ok())
                {
                    self.diagnostics.eco_errors = rows
                        .iter()
                        .filter(|r| r.enabled && !r.valid)
                        .map(|r| {
                            let (action, object) = &self.eco_view.objects[&r.row_id];
                            format!(
                                "{action} {object} — {}",
                                r.reason.as_deref().unwrap_or("Validation failed")
                            )
                        })
                        .collect();
                    self.diagnostics.eco_revision = Some(proposal.project_revision);
                    self.eco_checks = rows.into_iter().map(|r| (r.row_id, r)).collect();
                    return true;
                }
                "Could not read ECO validation results".into()
            }
            Ok(response) => response
                .error_message
                .unwrap_or_else(|| "ECO validation failed".into()),
            Err(error) => error.to_string(),
        };
        self.eco_view.error = Some(error);
        false
    }

    fn eco_report(&self, proposal: &EcoProposal, doc: &str) -> String {
        use std::fmt::Write;
        let mut output = format!(
            "Engineering Change Order · {doc} · revision {}\n\n",
            proposal.project_revision.sequence
        );
        for row in &proposal.rows {
            let enabled = self.enabled.contains(&row.id);
            let s = row_status(
                row,
                self.eco_checks.get(&row.id),
                enabled,
                self.eco_done.as_ref(),
            );
            let (action, object) = &self.eco_view.objects[&row.id];
            writeln!(
                output,
                "{} · {action} · {object}",
                if enabled { "Enabled" } else { "Disabled" }
            )
            .unwrap();
            writeln!(
                output,
                "  Check: {}   Done: {}",
                if s.check == Status::Blank {
                    "Unchecked"
                } else {
                    s.check.text()
                },
                if s.done == Status::Blank {
                    "Unexecuted"
                } else {
                    s.done.text()
                }
            )
            .unwrap();
            if !s.message.is_empty() {
                writeln!(output, "  {}", s.message).unwrap();
            }
        }
        output
    }

    fn eco_summary(&self, ui: &mut egui::Ui, proposal: &EcoProposal, stale: bool) {
        let skipped = proposal.rows.len() - self.enabled.len();
        if let Some(done) = &self.eco_done {
            let pending = done.pending_eco_row_ids.len().saturating_sub(skipped);
            ui.strong(format!(
                "Execution complete · {} done · {pending} pending · {skipped} skipped",
                done.changed_object_ids.len()
            ));
        } else if stale {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Project changed. Refresh the comparison before execution.",
            );
        } else if !self.eco_checks.is_empty() {
            let checked = self
                .eco_checks
                .values()
                .filter(|c| c.enabled && c.valid)
                .count();
            let failed = self.enabled.len() - checked;
            ui.strong(format!(
                "Validation complete · {checked} passed · {failed} failed · {skipped} skipped"
            ));
        } else if proposal.rows.is_empty() {
            ui.strong("Schematic and PCB are synchronized.");
        } else {
            ui.strong(format!(
                "{} of {} modifications enabled",
                self.enabled.len(),
                proposal.rows.len()
            ));
        }
        if let Some(err) = &self.eco_view.error {
            ui.colored_label(ui.visuals().error_fg_color, err);
        }
    }

    fn set_eco_enabled(&mut self, id: Id, enabled: bool) {
        let changed = if enabled {
            self.enabled.insert(id)
        } else {
            self.enabled.remove(&id)
        };
        if changed {
            self.clear_eco_checks();
        }
    }

    fn eco_row(
        &mut self,
        ui: &mut egui::Ui,
        row: &EcoRow,
        visible: &[&EcoRow],
        doc: &str,
        editable: bool,
    ) {
        let mut enabled = self.enabled.contains(&row.id);
        if ui
            .add_enabled(
                editable && row.enabled,
                egui::Checkbox::without_text(&mut enabled),
            )
            .changed()
        {
            self.set_eco_enabled(row.id, enabled);
        }
        let (action, object) = &self.eco_view.objects[&row.id];
        let selected = self.eco_view.selected.contains(&row.id);
        let action_cell = ui.selectable_label(selected, *action);
        let object_cell = ui.selectable_label(selected, object);
        let response = action_cell.union(object_cell);
        if response.clicked() {
            let modifiers = ui.input(|i| i.modifiers);
            if modifiers.shift
                && let Some(start) = visible
                    .iter()
                    .position(|r| Some(r.id) == self.eco_view.anchor)
                && let Some(end) = visible.iter().position(|r| r.id == row.id)
            {
                self.eco_view.selected = visible[start.min(end)..=start.max(end)]
                    .iter()
                    .map(|r| r.id)
                    .collect();
            } else {
                if !modifiers.command {
                    self.eco_view.selected.clear();
                }
                if modifiers.command && selected {
                    self.eco_view.selected.remove(&row.id);
                } else {
                    self.eco_view.selected.insert(row.id);
                }
                self.eco_view.anchor = Some(row.id);
            }
        }
        if editable {
            if response.secondary_clicked() && !selected {
                self.eco_view.selected = HashSet::from([row.id]);
                self.eco_view.anchor = Some(row.id);
            }
            response.context_menu(|ui| {
                for (label, enable) in [("Enable Selected", true), ("Disable Selected", false)] {
                    if ui.button(label).clicked() {
                        for r in visible {
                            if r.enabled && self.eco_view.selected.contains(&r.id) {
                                self.set_eco_enabled(r.id, enable);
                            }
                        }
                        ui.close();
                    }
                }
            });
        }
        ui.label(doc);
        let s = row_status(
            row,
            self.eco_checks.get(&row.id),
            self.enabled.contains(&row.id),
            self.eco_done.as_ref(),
        );
        s.check.cell(ui);
        s.done.cell(ui);
        ui.add(egui::Label::new(s.message).wrap());
        ui.end_row();
    }

    fn eco_table(&mut self, ui: &mut egui::Ui, proposal: &EcoProposal, doc: &str, editable: bool) {
        let rows: Vec<_> = proposal
            .rows
            .iter()
            .filter(|r| {
                !self.eco_view.errors_only
                    || self
                        .eco_checks
                        .get(&r.id)
                        .is_some_and(|c| c.enabled && !c.valid)
            })
            .collect();
        egui::ScrollArea::both()
            .id_salt("eco-table")
            .max_height((ui.ctx().content_rect().height() * 0.45).min(400.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("eco-modifications")
                    .striped(true)
                    .min_col_width(38.0)
                    .max_col_width(215.0)
                    .show(ui, |ui| {
                        for label in ["Modifications", "", "", "", "Status", "", ""] {
                            ui.strong(label);
                        }
                        ui.end_row();
                        for label in [
                            "Enable",
                            "Action",
                            "Affected Object",
                            "Affected Document",
                            "Check",
                            "Done",
                            "Message",
                        ] {
                            ui.strong(label);
                        }
                        ui.end_row();
                        for row in &rows {
                            self.eco_row(ui, row, &rows, doc, editable);
                        }
                    });
                if self.eco_view.errors_only && rows.is_empty() {
                    ui.label(if self.eco_checks.is_empty() {
                        "Validate changes to see failures."
                    } else {
                        "No validation failures."
                    });
                }
                if self.eco_view.selected.len() == 1
                    && let Some(row) = rows.iter().find(|r| self.eco_view.selected.contains(&r.id))
                    && let EcoOperation::ReviewNets { change } = &row.operation
                {
                    ui.separator();
                    self.review_nets(ui, row.id, change, proposal, editable);
                }
            });
    }

    fn execute_eco(&mut self, proposal: &EcoProposal) {
        if !self.validate_eco(proposal) || !self.eco_checks.values().any(|c| c.enabled && c.valid) {
            return;
        }
        let applied = self.execute_result(Command::ApplyEco {
            proposal: proposal.clone(),
            enabled_row_ids: self.enabled.iter().copied().collect(),
        });
        if !applied {
            self.eco_view.error = Some(self.status.clone());
        }
    }

    pub(super) fn eco_dialog(&mut self, ui: &mut egui::Ui) {
        let Some(proposal) = self.eco.clone() else {
            return;
        };
        let stale = self.revision != Some(proposal.project_revision);
        let editable = !stale && self.eco_done.is_none();
        let doc = self.document_name(Tab::Pcb);
        let mut open = true;
        let mut close = false;
        let screen = ui.ctx().content_rect();
        surface::tool("Engineering Change Order")
            .default_pos(
                screen.min
                    + Vec2::new(
                        ((screen.width() - 850.0) / 2.0).max(0.0),
                        screen.height() * 0.15,
                    ),
            )
            .open(&mut open)
            .default_width(850.0)
            .show(ui.ctx(), |ui| {
                self.eco_summary(ui, &proposal, stale);
                ui.separator();
                self.eco_table(ui, &proposal, &doc, editable);
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            editable && !proposal.rows.is_empty(),
                            egui::Button::new("Validate Changes"),
                        )
                        .clicked()
                    {
                        self.validate_eco(&proposal);
                    }
                    if ui
                        .add_enabled(
                            editable && !self.enabled.is_empty(),
                            egui::Button::new("Execute Changes"),
                        )
                        .clicked()
                    {
                        self.execute_eco(&proposal);
                    }
                    if ui.button("Report Changes…").clicked() {
                        self.eco_view.report = Some(self.eco_report(&proposal, &doc));
                    }
                    ui.checkbox(&mut self.eco_view.errors_only, "Only Show Errors");
                    if ui.button("Refresh Comparison").clicked() {
                        self.propose();
                    }
                    close = ui.button("Close").clicked();
                });
            });
        if !open || close {
            self.eco = None;
            return;
        }
        if let Some(report) = &self.eco_view.report {
            let mut visible = true;
            surface::tool("Engineering Change Order Report")
                .open(&mut visible)
                .default_width(580.0)
                .show(ui.ctx(), |ui| {
                    if ui.button("Copy Report").clicked() {
                        ui.ctx().copy_text(report.clone());
                    }
                    egui::ScrollArea::both()
                        .max_height(360.0)
                        .show(ui, |ui| ui.monospace(report));
                });
            if !visible {
                self.eco_view.report = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_receipt_keeps_checks_and_skips_distinct() {
        let row = EcoRow {
            id: Id::new_v4(),
            valid: true,
            enabled: true,
            reason: None,
            operation: EcoOperation::RemoveNet {
                net_id: Id::new_v4(),
            },
            dependencies: vec![],
        };
        let mut check = RowCheck {
            row_id: row.id,
            valid: false,
            enabled: true,
            reason: Some("missing prerequisite".into()),
            dependencies: vec![],
        };
        let revision = ProjectRevision::new_session();
        let mut receipt = eda_engine::CommandResult {
            transaction_id: None,
            previous_revision: revision,
            new_revision: revision,
            changed_object_ids: vec![],
            changed_document_ids: vec![],
            pending_eco_row_ids: vec![row.id],
        };
        let blocked = row_status(&row, Some(&check), true, Some(&receipt));
        assert_eq!(
            (blocked.check, blocked.done, blocked.message),
            (Status::Failed, Status::Pending, "missing prerequisite")
        );
        check.enabled = false;
        let skipped = row_status(&row, Some(&check), false, Some(&receipt));
        assert_eq!(
            (skipped.check, skipped.done, skipped.message),
            (Status::Skipped, Status::Skipped, "")
        );
        check.enabled = true;
        check.valid = true;
        check.reason = None;
        let validated = row_status(&row, Some(&check), true, None);
        assert_eq!(
            (validated.check, validated.done),
            (Status::Passed, Status::Blank)
        );
        receipt.pending_eco_row_ids.clear();
        receipt.changed_object_ids.push(row.id);
        let executed = row_status(&row, Some(&check), true, Some(&receipt));
        assert_eq!(
            (executed.check, executed.done),
            (Status::Passed, Status::Done)
        );
    }
}
