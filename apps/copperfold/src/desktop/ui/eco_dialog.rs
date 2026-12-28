use super::*;
use crate::desktop::surface;
use eda_engine::eco::{EcoRow, RowCheck};

#[derive(Default)]
pub(super) struct Review {
    class_notice: Option<String>,
    color_notice: Option<&'static str>,
    objects: HashMap<Id, (&'static str, String)>,
    selected: HashSet<Id>,
    anchor: Option<Id>,
    errors_only: bool,
    collapsed: HashSet<&'static str>,
    focus: Option<Id>,
    report: Option<String>,
    error: Option<String>,
}

fn color_notice(options: eda_engine::appearance::NetColorOptions) -> Option<&'static str> {
    match (options.compare, options.generate) {
        (true, true) => None,
        (false, true) => {
            Some("Net colors excluded · comparison disabled in Project Options → Comparator.")
        }
        (true, false) => Some(
            "Net color changes excluded · generation disabled in Project Options → ECO Generation.",
        ),
        (false, false) => {
            Some("Net colors excluded · comparison and ECO generation disabled in Project Options.")
        }
    }
}

impl Review {
    pub(super) fn new(proposal: &EcoProposal, state: Option<&ProjectState>) -> Self {
        Self {
            class_notice:state.and_then(|s|{let o=s.manifest.bus_options();(o.ignore_nets||o.ignore_components).then(||format!("Ignoring extra {} classes. Membership and associated rules may be out of date. Enable Find Differences in Project Options → Comparator.",match(o.ignore_nets,o.ignore_components){(true,true)=>"net and component",(true,_)=>"net",_=>"component"}))}),
            color_notice: state.and_then(|s| {
                color_notice(eda_engine::appearance::NetColorOptions::read(&s.manifest))
            }),
            objects: proposal
                .rows
                .iter()
                .map(|r| (r.id, describe(&r.operation, proposal, state)))
                .collect(),
            selected: proposal.rows.first().map(|r| r.id).into_iter().collect(),
            focus: proposal.rows.first().map(|r| r.id),
            anchor: proposal.rows.first().map(|r| r.id),
            ..Self::default()
        }
    }
}

// Capture the actual scope contributions on each affected layer, including
// overrides that intentionally stay at their old value after a set edit.
fn set_impact(state: &ProjectState, key: Id) -> String {
    use eda_engine::requirements::{self as req, Group};
    let old = &state.pcb.applied_constraints;
    let new = &state.manifest.constraints;
    let before = req::definition(old, key);
    let after = req::definition(new, key);
    let users = old
        .iter()
        .chain(new)
        .filter_map(|c| {
            let g = req::group(c)?;
            (g.set == Some(key)).then_some(c.scope_id)
        })
        .collect::<std::collections::BTreeSet<_>>();
    let mut text = String::new();
    let get = |rows: &[eda_model::Constraint], id| {
        rows.iter()
            .find(|c| c.scope_id == id && c.rule_id == req::GROUP)
            .and_then(req::group)
    };
    for l in state
        .pcb
        .board
        .layers()
        .into_iter()
        .filter(|l| state.pcb.board.signal(*l))
    {
        let layer = Some(l);
        let values = |g: Option<&Group>, rows: &[eda_model::Constraint]| {
            g.map_or([None; 3], |g| {
                g.contributions(rows, layer).map(|x| x.map(|x| x.0))
            })
        };
        let a = values(before.as_ref(), old);
        let b = values(after.as_ref(), new);
        for i in 0..3 {
            if a[i] == b[i] {
                continue;
            }
            let show = |n: Option<i64>| {
                n.map_or("inherit".into(), |v| super::requirements::length(v, true))
            };
            let field = ["Min", "Preferred", "Max"][i];
            text.push_str(&format!(
                "\n{} · {field} {} to {} mm",
                state.pcb.board.title(l),
                show(a[i]),
                show(b[i])
            ));
            for &id in &users {
                let origin = get(old, id);
                let target = get(new, id);
                let Some(group) = target.as_ref().or(origin.as_ref()) else {
                    continue;
                };
                let local = |g: &Group| g.width[i].is_some() || g.local(layer)[i].is_some();
                let note = if target.as_ref().is_some_and(local) {
                    " (local override)"
                } else if origin.as_ref().is_some_and(local) {
                    " (was local)"
                } else {
                    ""
                };
                let prior = values(origin.as_ref(), old)[i];
                let next = values(target.as_ref(), new)[i];
                text.push_str(&format!(
                    "\n{} {} to {}{note}",
                    group.name,
                    show(prior),
                    show(next)
                ));
            }
        }
    }
    if text.is_empty() && !users.is_empty() {
        let names = users
            .into_iter()
            .filter_map(|id| get(new, id).or_else(|| get(old, id)))
            .map(|g| g.name)
            .collect::<Vec<_>>();
        text.push_str(&format!(" · Subscribers {}", names.join(", ")));
    }
    text
}

// Capture names at comparison time so deleted/renamed objects remain recognizable in the receipt.
pub(super) fn describe(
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
            let show = |values: eda_engine::requirements::Width| {
                values
                    .map(|v| v.map_or("inherit".into(), |v| super::requirements::length(v, true)))
                    .join(" / ")
            };
            let mut text = format!(
                "{} · {} · {} · width (mm) {}",
                match c.scope_kind.as_str() {
                    eda_engine::requirements::SET => "Width Set",
                    "source_net" => "Net",
                    "class" => "Class",
                    "project" => "Project",
                    other => other,
                },
                g.name,
                members.join(", "),
                show(g.width)
            );
            if c.scope_kind == eda_engine::requirements::SET
                && let Some(s) = state
            {
                text.push_str(&set_impact(s, c.scope_id));
            }
            let shared = g.set.and_then(|id| {
                state.and_then(|s| {
                    let rows = if matches!(operation, EcoOperation::RemoveConstraint { .. }) {
                        &s.pcb.applied_constraints
                    } else {
                        &s.manifest.constraints
                    };
                    eda_engine::requirements::definition(rows, id)
                })
            });
            for rule in std::iter::once(&g).chain(shared.as_ref()) {
                if !std::ptr::eq(rule, &g) {
                    text.push_str(&format!(" · Set {} {}", rule.name, show(rule.width)));
                }
                for (l, w) in &rule.layers {
                    let title = state.map_or_else(|| l.key(), |s| s.pcb.board.title(*l));
                    text.push_str(&format!(" · {title} {}", show(*w)));
                }
            }
            if !g.comment.is_empty() {
                text.push_str(&format!(" · Comment {}", g.comment));
            }
            text.push_str(&format!(" · Scope {}", c.scope_id));
            if let Some(id) = g.set {
                text.push_str(&format!(" · Set {id}"));
            }
            return text;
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
        EcoOperation::Assembly {
            pcb_component_id,
            flags,
            ..
        } => (
            "Change PCB assembly choices",
            format!(
                "{} · BOM {} · Positions {} · {}",
                part(*pcb_component_id),
                !flags.exclude_from_bom,
                !flags.exclude_from_pos_files,
                if flags.dnp { "Not Fitted" } else { "Fitted" }
            ),
        ),
        EcoOperation::Connections {
            pcb_component_id,
            settings,
        } => (
            "Change internal connections",
            format!(
                "{} · {} · {}",
                part(*pcb_component_id),
                if settings.discrete {
                    "Jumper"
                } else {
                    "Standard"
                },
                settings.comment.as_deref().unwrap_or_default()
            ),
        ),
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
                    "{} to {fp} · changed pads [{}] · {} routes may detach · {}",
                    part(*pcb_component_id),
                    pads.join(", "),
                    affected_route_ids.len(),
                    affected_route_ids
                        .iter()
                        .map(Id::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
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
        EcoOperation::DirectiveClass {
            name,
            members,
            packages,
        } => (
            if packages.is_some() {
                "Component class"
            } else {
                "Net class"
            },
            format!(
                "{name} · schematic · {}",
                if members.is_empty() {
                    "Remove membership".into()
                } else {
                    members.join(", ")
                }
            ),
        ),
        EcoOperation::GeneratedClasses { updates, remove } => (
            "Update net classes",
            updates
                .iter()
                .map(|c| format!("{} · {} · {}", c.name, c.origin, c.members.join(", ")))
                .chain(remove.iter().map(|name| format!("Remove {name}")))
                .collect::<Vec<_>>()
                .join("  /  "),
        ),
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
        self.eco_view.errors_only = false;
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
        self.diagnostics.eco_revision = Some(proposal.project_revision);
        self.diagnostics.eco_errors = vec![error.clone()];
        self.eco_view.error = Some(error);
        false
    }

    fn eco_report(&self, proposal: &EcoProposal, doc: &str) -> String {
        use std::fmt::Write;
        let mut output = format!(
            "Engineering Change Order · {doc} · revision {}\n\n",
            proposal.project_revision.sequence
        );
        if let Some(message) = &self.eco_view.class_notice {
            writeln!(output, "{message}").unwrap();
        }
        if let Some(message) = self.eco_view.color_notice {
            writeln!(output, "{message}").unwrap();
        }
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
            if let EcoOperation::ReviewNets { change } = &row.operation {
                for island in &change.islands {
                    for arc in &island.arcs {
                        writeln!(
                            output,
                            "  Routed arc {arc} · {}",
                            change
                                .destinations(island)
                                .iter()
                                .map(|n| n.name.as_str())
                                .collect::<Vec<_>>()
                                .join(" / ")
                        )
                        .unwrap();
                    }
                }
            }
            if !s.message.is_empty() {
                writeln!(output, "  {}", s.message).unwrap();
            }
        }
        output
    }

    fn eco_summary(&self, ui: &mut egui::Ui, proposal: &EcoProposal, stale: bool) {
        for issue in &proposal.unplaced_terminals {
            ui.colored_label(ui.visuals().error_fg_color, issue);
        }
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
            ui.strong("No ECO changes generated.");
        } else {
            ui.strong(format!(
                "{} of {} modifications enabled",
                self.enabled.len(),
                proposal.rows.len()
            ));
        }
        if let Some(message) = &self.eco_view.class_notice {
            ui.colored_label(ui.visuals().warn_fg_color, message);
        }
        if let Some(message) = self.eco_view.color_notice {
            ui.colored_label(ui.visuals().warn_fg_color, message);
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
            self.eco_view.focus = Some(row.id);
            self.eco_view.anchor = Some(row.id);
            self.eco_view.selected = HashSet::from([row.id]);
            self.set_eco_enabled(row.id, enabled);
        }
        let (action, object) = &self.eco_view.objects[&row.id];
        let selected = self.eco_view.selected.contains(&row.id);
        let action_cell = ui.selectable_label(selected, *action);
        let object_cell = ui.selectable_label(selected, object);
        let response = action_cell.union(object_cell);
        if response.clicked() || response.secondary_clicked() {
            self.eco_view.focus = Some(row.id);
        }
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
        if response.secondary_clicked() && !selected {
            self.eco_view.selected = HashSet::from([row.id]);
            self.eco_view.anchor = Some(row.id);
        }
        let kind = *action;
        response.context_menu(|ui| {
            ui.add_enabled_ui(editable, |ui| {
                for (scope, suffix) in ["Selected", "All", "Same Kind"].iter().enumerate() {
                    for (label, value) in [("Enable", true), ("Disable", false)] {
                        if ui.button(format!("{label} {suffix}")).clicked() {
                            let ids = self
                                .eco_view
                                .objects
                                .iter()
                                .filter(|(id, (name, _))| match scope {
                                    0 => self.eco_view.selected.contains(id),
                                    1 => true,
                                    _ => *name == kind,
                                })
                                .map(|(id, _)| *id)
                                .collect::<Vec<_>>();
                            for id in ids {
                                self.set_eco_enabled(id, value);
                            }
                            ui.close();
                        }
                    }
                }
            });
            ui.small("All and Same Kind include hidden rows.");
            if ui.button("Invert Selection · visible").clicked() {
                self.eco_view.selected = visible
                    .iter()
                    .filter(|r| !self.eco_view.selected.contains(&r.id))
                    .map(|r| r.id)
                    .collect();
                ui.close();
            }
            for (label, reference) in [
                ("Cross Probe to Reference", true),
                ("Cross Probe to Target", false),
            ] {
                if ui.button(label).clicked() {
                    self.eco_probe(row, reference);
                    ui.close();
                }
            }
            if ui.button("Create Report").clicked() {
                if let Some(p) = &self.eco {
                    self.eco_view.report = Some(self.eco_report(p, doc));
                }
                ui.close();
            }
            self.eco_expand(ui);
        });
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

    fn eco_probe(&mut self, row: &EcoRow, reference: bool) {
        let Some(s) = &self.state else { return };
        let Some(proposal) = &self.eco else { return };
        let member = |nets: &[eda_model::Net]| {
            let mut ids = nets.iter().flat_map(|n| &n.member_pad_ids).copied();
            ids.clone()
                .find(|id| s.pcb.pads.iter().any(|p| p.id == *id))
                .or_else(|| ids.next())
        };
        let board = match &row.operation {
            EcoOperation::AddComponent { component, .. } => Some(component.id),
            EcoOperation::UpdateFootprint {
                pcb_component_id, ..
            }
            | EcoOperation::Assembly {
                pcb_component_id, ..
            }
            | EcoOperation::Connections {
                pcb_component_id, ..
            }
            | EcoOperation::UpdateDesignator {
                pcb_component_id, ..
            }
            | EcoOperation::RemoveComponent { pcb_component_id } => Some(*pcb_component_id),
            EcoOperation::UpsertNet { net } => member(std::slice::from_ref(net)),
            EcoOperation::ReviewNets { change } => member(if reference {
                &change.after
            } else {
                &change.before
            }),
            EcoOperation::RemoveNet { net_id } => s
                .pcb
                .pads
                .iter()
                .find(|p| p.net_id == Some(*net_id))
                .map(|p| p.id),
            _ => None,
        };
        let label = self.eco_view.objects[&row.id].1.clone();
        let candidate = if reference && let Some(id) = board {
            // A replacement may retain a PCB pad ID while changing its land.
            let pad = proposal
                .rows
                .iter()
                .find_map(|r| match &r.operation {
                    EcoOperation::UpdateFootprint { pads, .. }
                    | EcoOperation::AddComponent { pads, .. } => pads.iter().find(|p| p.id == id),
                    _ => None,
                })
                .or_else(|| s.pcb.pads.iter().find(|p| p.id == id));
            let component = pad.map_or(id, |p| p.component_id);
            let owner = s
                .pcb
                .components
                .iter()
                .find(|c| c.id == component)
                .or_else(|| {
                    proposal.rows.iter().find_map(|r| match &r.operation {
                        EcoOperation::AddComponent { component: c, .. } if c.id == component => {
                            Some(c.as_ref())
                        }
                        _ => None,
                    })
                });
            let mut full = s.clone();
            if let Some(sch) = &self.documents.full_schematic {
                full.schematic.clone_from(sch)
            }
            owner.and_then(|c| {
                eda_engine::eco::reference_target(
                    &full,
                    c.source_component_id,
                    pad.map(|p| p.footprint_pad_id),
                )
            })
        } else {
            None
        };
        if let Some((id, channel, at)) = candidate {
            self.show_probe_target(Tab::Schematic, id, at, label);
            if self.tab == self.tab_for_object(id) {
                self.documents.hierarchy.compiled = channel;
            }
        } else if !reference
            && let Some(id) = board
            && let Some(at) = object_position(s, Tab::Pcb, id)
        {
            self.show_probe_target(Tab::Pcb, id, at, label);
        } else {
            self.status = "Cross Probe · No placed object on this side".into();
        }
    }

    fn eco_expand(&mut self, ui: &mut egui::Ui) {
        if ui.button("Expand All").clicked() {
            self.eco_view.collapsed.clear();
        }
        if ui.button("Contract All").clicked() {
            self.eco_view.collapsed = self.eco_view.objects.values().map(|x| x.0).collect();
        }
    }

    fn eco_table(&mut self, ui: &mut egui::Ui, proposal: &EcoProposal, doc: &str, editable: bool) {
        let mut filtered: Vec<_> = proposal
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
        let kind = |r: &&EcoRow| self.eco_view.objects[&r.id].0;
        filtered.sort_by_key(kind);
        let rows = filtered
            .iter()
            .copied()
            .filter(|r| !self.eco_view.collapsed.contains(kind(r)))
            .collect::<Vec<_>>();
        let visible = |id: &Id| rows.iter().any(|r| r.id == *id);
        let view = &mut self.eco_view;
        view.selected.retain(visible);
        view.anchor = view.anchor.filter(visible);
        view.focus = view.focus.filter(visible);
        if editable
            && let Some(id) = view.focus
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space))
        {
            let enable = !self.enabled.contains(&id);
            let selected = view.selected.clone();
            for id in selected {
                self.set_eco_enabled(id, enable);
            }
        }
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
                        for group in filtered
                            .chunk_by(|a, b| {
                                self.eco_view.objects[&a.id].0 == self.eco_view.objects[&b.id].0
                            })
                            .collect::<Vec<_>>()
                        {
                            let name = self.eco_view.objects[&group[0].id].0;
                            let collapsed = self.eco_view.collapsed.contains(name);
                            if ui.small_button(if collapsed { "+" } else { "-" }).clicked() {
                                if collapsed {
                                    self.eco_view.collapsed.remove(name);
                                } else {
                                    self.eco_view.collapsed.insert(name);
                                }
                            }
                            ui.strong(format!("{name} ({})", group.len()));
                            ui.end_row();
                            if !collapsed {
                                for row in group {
                                    self.eco_row(ui, row, &rows, doc, editable);
                                }
                            }
                        }
                    });
                if self.eco_view.errors_only && filtered.is_empty() {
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
        if stale && self.eco_done.is_none() {
            self.clear_eco_checks();
        }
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
                ui.horizontal_wrapped(|ui|{
                    self.eco_expand(ui);
                    ui.small("Components, pads, nets, differential pairs and supported rules · Physical Differences filters apply only to history.");
                });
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
    fn appearance_eco_notice_identifies_disabled_steps() {
        for (compare, generate, expected) in [
            (false, true, "Comparator"),
            (true, false, "ECO Generation"),
            (false, false, "comparison and ECO generation"),
        ] {
            assert!(
                color_notice(eda_engine::appearance::NetColorOptions { compare, generate })
                    .unwrap()
                    .contains(expected)
            );
        }
        assert!(
            color_notice(eda_engine::appearance::NetColorOptions {
                compare: true,
                generate: true
            })
            .is_none()
        );
    }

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
            teardrop_report: vec![],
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
    #[test]
    fn requirements_set_impact_includes_unchanged_overrides_and_previous_definition() {
        use eda_engine::requirements::{self as req, Group};
        let mut state = eda_engine::fixture::power_io();
        state.manifest.set_workflow(true);
        let set = Id::new_v4();
        let preferred = |n| [None, Some(eda_model::Microns::whole(n).native()), None];
        let shared = |n| {
            let mut c = Group {
                name: "Shared".into(),
                layers: vec![(Layer::TopCopper, preferred(n))],
                stack: Some(req::Stack::new(&state.pcb)),
                ..Default::default()
            }
            .row(set, false);
            c.scope_kind = req::SET.into();
            c
        };
        let old = shared(400);
        let new = shared(450);
        let rows = ["Power", "IO_IN", "IO_OUT"].map(|name| {
            Group {
                name: name.into(),
                set: Some(set),
                width: if name == "IO_IN" {
                    preferred(400)
                } else {
                    [None; 3]
                },
                ..Default::default()
            }
            .row(Id::new_v4(), false)
        });
        state.pcb.applied_constraints = vec![old];
        state.pcb.applied_constraints.extend(rows.clone());
        state.manifest.constraints = vec![new.clone()];
        state.manifest.constraints.extend(rows.clone());
        let proposal = eda_engine::eco::propose(
            &state,
            eda_model::ProjectRevision {
                session_id: Id::new_v4(),
                sequence: 0,
            },
        );
        let text = describe(
            &EcoOperation::UpsertConstraint { constraint: new },
            &proposal,
            Some(&state),
        )
        .1;
        for expected in [
            "Top Layer",
            "Power 0.4 to 0.45",
            "IO_OUT 0.4 to 0.45",
            "IO_IN 0.4 to 0.4 (local override)",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        let removal = describe(
            &EcoOperation::RemoveConstraint {
                constraint_id: rows[0].id,
            },
            &proposal,
            Some(&state),
        )
        .1;
        assert!(
            removal.contains("0.4") && !removal.contains("0.45"),
            "{removal}"
        );
    }
}
