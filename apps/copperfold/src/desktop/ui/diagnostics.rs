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

mod drc;
mod history;
use drc::*;
#[derive(Clone)]

struct Report {
    document: Id,
    review: reporting::WaiverReview,
    omitted: usize,
    revision: ProjectRevision,
    findings: Vec<Finding>,
    selected: Option<usize>,
}

#[derive(Default)]
pub(super) struct Diagnostics {
    history: history::History,
    pub(super) page: u8,
    sort: usize,
    group: bool,
    detail: Option<(usize, usize)>,
    parameters: Option<parameters::Draft>,
    waiver: Option<WaiverDraft>,
    filter: String,
    erc_filter: String,
    erc_clean: bool,
    show_waived: bool,
    reports: [Option<Report>; 2],
    board: BoardReview,
    active: Check,
    pub(super) swap: Option<(ProjectRevision, String)>,
    pub(super) eco_errors: Vec<String>,
    pub(super) eco_revision: Option<ProjectRevision>,
    eco_active: bool,
    pub(super) marker_channel: Option<Id>,
    scroll_message: bool,
    pub(super) marker: Option<(Tab, Point, ProjectRevision)>,
}

struct WaiverDraft {
    finding: Finding,
    revision: ProjectRevision,
    author: String,
    reason: String,
    focus: bool,
}

impl Report {
    fn current(&self, revision: Option<ProjectRevision>, state: Option<&ProjectState>) -> bool {
        revision == Some(self.revision) && state.is_some_and(|s| s.pcb.id == self.document)
    }

    fn draft(&self, f: &Finding) -> Option<WaiverDraft> {
        let k = finding_key(f);
        (!self.review.ambiguous.contains(&k)
            && !self.review.applied.contains_key(&k)
            && self.document == f.document_id)
            .then(|| WaiverDraft {
                finding: f.clone(),
                revision: self.revision,
                author: String::new(),
                reason: String::new(),
                focus: true,
            })
    }
    fn totals(&self) -> String {
        let raw = self.findings.len();
        let waived = self
            .findings
            .iter()
            .filter(|f| self.review.applied.contains_key(&finding_key(f)))
            .count();
        format!("{} active · {waived} waived · {raw} raw", raw - waived)
    }
    fn drc_order(&self, filter: &str, show_waived: bool) -> Vec<usize> {
        let query = filter.trim().to_lowercase();
        self.findings
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                let reason = self.review.applied.get(&finding_key(f));
                if reason.is_some() && !show_waived {
                    return None;
                }
                (query.is_empty()
                    || format!(
                        "{} {} {} {} {}",
                        drc::name(&f.rule_id),
                        f.rule_id,
                        f.probe_rule.as_deref().unwrap_or_default(),
                        f.explanation,
                        reason.map_or("", String::as_str)
                    )
                    .to_lowercase()
                    .contains(&query))
                .then_some(i)
            })
            .collect()
    }
}
fn attribution(meta: Option<&reporting::WaiverMetadata>) -> String {
    let Some(m) = meta else {
        return "Author and creation time unavailable".into();
    };
    let time = project_picker::local_date(
        std::time::UNIX_EPOCH + std::time::Duration::from_nanos(m.created_unix_ns),
    )
    .unwrap_or_else(|| "unavailable".into());
    format!(
        "Created {time} · {}",
        if m.author.is_empty() {
            "No author recorded"
        } else {
            &m.author
        }
    )
}
fn hide_waived(ui: &mut egui::Ui, show: &mut bool) {
    let mut hide = !*show;
    ui.checkbox(&mut hide, "Hide waived");
    *show = !hide;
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
        return format!("{} · Polygon {}", state.pcb.board.title(z.layer), z.name);
    }
    if let Some(layer) = plane_layer(state, id) {
        return format!("{} · Plane", state.pcb.board.title(layer));
    }
    if let Some(o) = state
        .pcb
        .board
        .primitives
        .iter()
        .find(|o| o.id == id && (o.land() || o.aperture()))
    {
        return format!("Free {:?} · {:?}", o.kind, o.face);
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
        self.drc_windows(ctx);
    }

    pub(super) fn check(&mut self, operation: Operation) {
        if matches!(operation, Operation::DrcRun) {
            self.drc_batch(None);
            return;
        }
        self.clear_project_navigation();
        self.documents.nav.validated = Default::default();
        let check = Check::Erc;
        match self.client.request(operation) {
            Ok(response) if response.error_code.is_none() => {
                let Some(findings) = response
                    .result
                    .and_then(|v| serde_json::from_value::<Vec<Finding>>(v).ok())
                else {
                    self.status = "Could not read check results".into();
                    return;
                };
                if findings.iter().any(|f| f.severity != Severity::Warning) {
                    self.reveal(PanelTab::Messages)
                }
                let omitted = {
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
                    self.diagnostics.erc_filter.clear();
                    self.diagnostics.erc_clean = findings.is_empty();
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
                    document: Id::nil(),
                    review: Default::default(),
                    omitted,
                    revision: response.project_revision,
                    findings,
                    selected: None,
                });
                self.diagnostics.history.active = false;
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
        if self.diagnostics.history.active {
            self.import_history(ui);
            return;
        }
        self.simulation.model_messages(ui);
        self.jump_messages(ui);
        self.similar_messages(ui);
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
        // The default bottom dock has about 103 points above the tab strip.
        // Keep the DRC list and details independently scrollable within that space.
        if self.diagnostics.active != Check::Drc || self.diagnostics.eco_active {
            ui.set_min_height(120.0);
        }
        let mut revoke = None;
        ui.horizontal_wrapped(|ui| {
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
            if self.state.as_ref().is_some_and(|s| {
                s.manifest
                    .extensions
                    .contains_key(import_wizard::record::SECTION)
                    || self
                        .client
                        .record
                        .manifest_path
                        .with_file_name("KiCad import.txt")
                        .symlink_metadata()
                        .is_ok()
            }) && ui.selectable_label(false, "Import").clicked()
            {
                self.diagnostics.history.active = true;
                self.diagnostics.history.loaded = false;
            }
            let check = self.diagnostics.active;
            if !self.diagnostics.eco_active && ui.button(format!("Run {}", check.name())).clicked()
            {
                self.check(check.operation());
            }
            if check == Check::Drc
                && !self.diagnostics.eco_active
                && let Some(report) = (if self.diagnostics.board.show_online {
                    self.diagnostics.board.online.as_ref()
                } else {
                    self.diagnostics.reports[1].as_ref()
                })
                && let Some(state) = &self.state
            {
                ui.label("Filter");
                ui.add(
                    egui::TextEdit::singleline(&mut self.diagnostics.filter).desired_width(134.),
                );
                hide_waived(ui, &mut self.diagnostics.show_waived);
                if report.current(self.revision, Some(state)) {
                    let stored = waivers(&state.manifest);
                    if !stored.is_empty() {
                        ui.menu_button(format!("Saved waivers ({})", stored.len()), |ui| {
                            ui.set_width(350_f32.min(ui.ctx().content_rect().width() - 40.));
                            let metadata = reporting::waiver_metadata(&state.manifest);
                            egui::ScrollArea::vertical()
                                .max_height(220.)
                                .show(ui, |ui| {
                                    for (k, reason) in &stored {
                                        let status = if report.review.ambiguous.contains(k) {
                                            "Ambiguous"
                                        } else if report.review.applied.contains_key(k) {
                                            "Waived"
                                        } else {
                                            "Detached"
                                        };
                                        ui.horizontal(|ui| {
                                            if ui.button("Revoke").clicked() {
                                                revoke = Some(k.clone());
                                                ui.close();
                                            }
                                            ui.label(format!(
                                                "{status} · {}",
                                                k.chars().take(10).collect::<String>()
                                            ))
                                            .on_hover_text(k);
                                        });
                                        ui.label(reason);
                                        ui.small(attribution(metadata.get(k)));
                                        ui.separator();
                                    }
                                });
                        });
                    }
                    let document = state
                        .manifest
                        .documents
                        .iter()
                        .find(|doc| doc.id == report.document)
                        .map_or("PCB", |doc| doc.path.as_str());
                    ui.add(egui::Label::new(egui::RichText::new(document).small()).truncate())
                        .on_hover_text(report.document.to_string());
                }
            }
        });
        if let Some(key) = revoke {
            self.apply_waiver(key, String::new(), false, String::new());
            return;
        }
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
        let Some(report) = (if check == Check::Drc && self.diagnostics.board.show_online {
            self.diagnostics.board.online.as_ref()
        } else {
            self.diagnostics.reports[check as usize].as_ref()
        }) else {
            if check == Check::Drc {
                self.diagnostics.board.notice(ui);
                if self.diagnostics.board.show_online {
                    return;
                }
            }
            ui.label(format!("Run {} to check this project.", check.name()));
            return;
        };
        if check == Check::Erc {
            self.erc_messages(ui);
            return;
        }
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let fresh = report.current(self.revision, Some(state));
        ui.horizontal_wrapped(|ui| {
            if fresh {
                ui.label(format!(
                    "{} · r{} · {} omitted",
                    report.totals(),
                    report.revision.sequence,
                    report.omitted
                ));
            } else {
                ui.colored_label(
                    Color32::YELLOW,
                    "Project changed · rerun DRC to locate violations",
                );
            }
            self.diagnostics.board.notice(ui);
        });
        let mut edit = None;
        let mut jump = None;
        let mut step = None;
        let metadata = reporting::waiver_metadata(&state.manifest);
        let order = report.drc_order(&self.diagnostics.filter, self.diagnostics.show_waived);
        let visible = (ui.clip_rect().bottom() - ui.cursor().top())
            .min(ui.available_height())
            .max(0.);
        let available = (visible - ui.spacing().item_spacing.y - 2.).max(44.);
        let summary = (available * 0.52).min(available - 22.);
        let mut selected = report.selected;
        let scroll = std::mem::take(&mut self.diagnostics.scroll_message);
        egui::ScrollArea::vertical()
            .id_salt("DRC rows")
            .min_scrolled_height(22.)
            .max_height(summary)
            .show(ui, |ui| {
                if order.is_empty() {
                    ui.weak("No matching violations");
                }
                for &index in &order {
                    let f = &report.findings[index];
                    let k = finding_key(f);
                    let waived = report.review.applied.contains_key(&k);
                    let badge = if waived { "[Waived] " } else { "" };
                    let text = format!(
                        "{badge}{:?}   {}   {}",
                        f.severity, f.rule_id, f.explanation
                    );
                    let row = ui
                        .push_id((report.revision.sequence, index, &k), |ui| {
                            ui.add(
                                egui::Button::selectable(selected == Some(index), &text).truncate(),
                            )
                            .on_hover_text(&text)
                        })
                        .inner;
                    if scroll && selected == Some(index) {
                        row.scroll_to_me(None);
                    }
                    if row.clicked() || row.double_clicked() {
                        selected = Some(index);
                    }
                    if !fresh {
                        continue;
                    }
                    if row.double_clicked() {
                        jump = Some((f.clone(), None));
                    }
                    row.context_menu(|ui| {
                        if ui.button("Cross Probe").clicked() {
                            selected = Some(index);
                            jump = Some((f.clone(), None));
                            ui.close();
                        }
                        for (label, direction) in [
                            (
                                "Cross Probe Next Message    Shift+Ctrl+F3",
                                MessageStep::Next,
                            ),
                            (
                                "Cross Probe Previous Message    Shift+Ctrl+F4",
                                MessageStep::Previous,
                            ),
                        ] {
                            if ui.button(label).clicked() {
                                selected = Some(index);
                                step = Some(direction);
                                ui.close();
                            }
                        }
                        if ui.button("Edit Rule…").clicked() {
                            edit = Some(f.clone());
                            ui.close();
                        }
                        if waived {
                            if ui.button("Revoke Waiver").clicked() {
                                revoke = Some(k.clone());
                                ui.close();
                            }
                        } else if ui
                            .add_enabled(
                                !report.review.ambiguous.contains(&k),
                                egui::Button::new("Waive Violation…"),
                            )
                            .clicked()
                        {
                            self.diagnostics.waiver = report.draft(f);
                            ui.close();
                        }
                    });
                }
            });
        if let Some(i) = selected.filter(|i| order.contains(i)) {
            let f = &report.findings[i];
            let k = finding_key(f);
            egui::ScrollArea::vertical()
                .id_salt(("DRC selection", i))
                .min_scrolled_height(22.)
                .max_height(available - summary)
                .show(ui, |ui| {
                    ui.add_enabled_ui(fresh, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if report.review.applied.contains_key(&k) {
                                if ui.button("Revoke Waiver").clicked() {
                                    revoke = Some(k.clone());
                                }
                            } else if report.review.ambiguous.contains(&k) {
                                ui.label("Duplicate evidence · cannot waive");
                            } else if ui.button("Waive Violation…").clicked() {
                                self.diagnostics.waiver = report.draft(f);
                            }
                            if ui
                                .button(if f.explanation.contains(" · Profile · ") {
                                    "Edit Profile"
                                } else {
                                    "Edit Rule"
                                })
                                .clicked()
                            {
                                edit = Some(f.clone());
                            }
                            if ui.button("Locate violation").clicked() {
                                jump = Some((f.clone(), None));
                            }
                            let mut seen = HashSet::new();
                            for &id in &f.object_ids {
                                if seen.insert(id)
                                    && finding_position(state, check.tab(), f, id).is_some()
                                    && ui
                                        .link(object_name(state, id))
                                        .on_hover_text(id.to_string())
                                        .clicked()
                                {
                                    jump = Some((f.clone(), Some(id)));
                                }
                            }
                        })
                    });
                    ui.label(&f.explanation);
                    drc::measurements(ui, f);
                    if let Some(reason) = report.review.applied.get(&k) {
                        ui.label(format!("Waived · {reason}"));
                        if fresh {
                            ui.label(attribution(metadata.get(&k)));
                        }
                    }
                });
        }
        if let Some(report) = if self.diagnostics.board.show_online {
            self.diagnostics.board.online.as_mut()
        } else {
            self.diagnostics.reports[1].as_mut()
        } {
            report.selected = selected;
        }
        if let Some(key) = revoke {
            self.apply_waiver(key, String::new(), false, String::new());
        }
        if let Some(f) = edit {
            self.edit_check(f.probe_rule.as_deref().unwrap_or(&f.rule_id), Some(&f));
        }
        if let Some((finding, target)) = jump {
            self.locate_finding(check, &finding, target);
        }
        if let Some(step) = step {
            self.step_message(step);
        }
    }

    pub(super) fn delete_routing_selection(&mut self) -> bool {
        if let Some((rev, whole)) = self.selection.antenna {
            if Some(rev) != self.revision {
                self.status = "Board changed · run Design Rule Check again before repair".into();
                return false;
            }
            let Some(state) = &self.state else {
                return false;
            };
            if !whole
                || !eda_engine::checks::antenna_delete_preserves_connections(
                    state,
                    &self.selection.ids,
                )
            {
                self.status = "Shared copper · Un-Route → Connection only if preview isolates the stub. Otherwise reroute pad to pad first and recheck DRC.".into();
                return false;
            }
        }
        self.execute_result(Command::DeleteRoutedCopper {
            object_ids: self.selection.ids.clone(),
        })
    }

    pub(super) fn locate_finding(&mut self, check: Check, finding: &Finding, target: Option<Id>) {
        if check == Check::Erc {
            let Some(t) = finding.targets.first() else {
                self.status = "No drawing target available".into();
                return;
            };
            let Some(s) = self
                .documents
                .full_schematic
                .as_ref()
                .or_else(|| self.state.as_ref().map(|s| &s.schematic))
            else {
                return;
            };
            let Some((object, channel)) = eda_engine::channels::locate_target(s, t) else {
                self.status = "Drawing target unavailable. Validate again.".into();
                return;
            };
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
            self.diagnostics.marker_channel = channel;
            self.diagnostics.marker = self.revision.map(|r| (tab, t.position, r));
            self.status = target_text(t);
            return;
        }
        let tab = check.tab();
        self.select_tab(tab);
        let Some(state) = &self.state else {
            return;
        };
        if self.tab != tab || self.flow.editing() {
            return;
        }
        if state.pcb.id != finding.document_id {
            self.status = "PCB changed · rerun DRC".into();
            return;
        }
        // A synthesized plane has no selectable polygon. Keep the via or
        // pad selected and locate its interrupted connection on that plane.
        let target = target.filter(|&id| {
            finding.rule_id != "DRC_THERMAL_SPOKES" || plane_layer(state, id).is_none()
        });
        let position_for = |id: Id| finding_position(state, tab, finding, id);
        let mut ids = finding.object_ids.clone();
        selection::retain_present(&mut ids, state, tab);
        // A pair transition finding lists the vias before its lane tracks.
        // Preserve that focus independently of the sorted multi-selection.
        let transition = (finding.rule_id == "DRC_DIFFERENTIAL_PAIR")
            .then(|| ids.first().copied())
            .flatten()
            .filter(|id| state.pcb.vias.iter().any(|v| v.id == *id));
        ids.sort_unstable();
        ids.dedup();
        if target.is_some_and(|id| position_for(id).is_none()) {
            self.status = "Target unavailable · rerun DRC".into();
            return;
        }
        let position = target
            .and_then(position_for)
            .or(finding.position)
            .or_else(|| {
                transition
                    .or_else(|| ids.first().copied())
                    .and_then(position_for)
            });
        let Some(position) = position else {
            self.status = "No drawing target available".into();
            return;
        };
        let layer = finding_layer(state, finding, target);
        // Delete operates on entire records. Do not let locating a short
        // antenna implicitly authorize deleting a longer, shared record.
        let antenna = self
            .revision
            .filter(|_| finding.rule_id == "DRC_NET_ANTENNAE")
            .map(|rev| {
                let length: f64 = state
                    .pcb
                    .tracks
                    .iter()
                    .filter(|t| ids.contains(&t.id))
                    .flat_map(|t| t.vertices.windows(2))
                    .map(|w| (w[0].x.abs_diff(w[1].x) as f64).hypot(w[0].y.abs_diff(w[1].y) as f64))
                    .sum();
                let whole = finding.measured == Some(length.round() as i64)
                    && !state
                        .pcb
                        .board
                        .primitives
                        .iter()
                        .any(|o| ids.contains(&o.id));
                (rev, whole)
            });
        self.select_tab(tab);
        self.reset_editor_interaction();
        if let Some(id) = target {
            self.selection.replace(Some(id));
        } else {
            self.selection.ids = ids;
        }
        self.selection.antenna = antenna;
        if let Some(layer) = layer {
            self.show_finding_layer(layer);
        }
        self.focused = Some((tab, position));
        self.diagnostics.marker = self.revision.map(|revision| (tab, position, revision));
    }
    fn show_finding_layer(&mut self, layer: Layer) {
        self.activate_layer(layer);
        if layer.bit() > 2 {
            self.stack_ui.hidden &= !layer.bit()
        } else if layer == Layer::TopCopper {
            self.view_top_copper = true;
        } else {
            self.view_bottom_copper = true;
        }
    }
}

impl DesktopApp {
    pub(super) fn open_bus_alias(&mut self, index: usize) {
        let (Some(s), Some(rev)) = (&self.state, self.revision) else {
            return;
        };
        let draft = self
            .diagnostics
            .parameters
            .get_or_insert_with(|| parameters::Draft::new(rev, &s.manifest));
        draft.buses.selected = index;
        self.diagnostics.page = 6;
        self.show_project_options = true;
    }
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
            .default_width(690.)
            .max_width((ctx.content_rect().width()-36.).max(240.))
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
                        "ECO Generation",
                        "Class Generation",
                        "Bus Aliases",
                        "Options",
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
                if self.diagnostics.page == 7 {
                    ui.checkbox(&mut draft.automatic, "Automatic Sheet Numbering");
                    automatic_refs::options(ui,&mut draft.references,self.preferences.references);
                } else if self.diagnostics.page == 6 {
                    draft.buses.aliases(ui,self.documents.full_schematic.as_ref().unwrap_or(&state.schematic),&state.symbols);
                } else if self.diagnostics.page == 5 {
                    draft.buses.generation(ui);
                } else if self.diagnostics.page == 4 {
                    ui.checkbox(&mut draft.net_colors.generate, "Generate net color changes");
                    ui.label("Net colors transfer only when comparison and ECO generation are both enabled.");
                } else if self.diagnostics.page == 3 {
                    for (label,ignore) in [("Extra Net Classes",&mut draft.buses.options.ignore_nets),("Extra Component Classes",&mut draft.buses.options.ignore_components)]{
 ui.horizontal(|ui|{ui.label(label);egui::ComboBox::from_id_salt(label).selected_text(if *ignore{"Ignore Differences"}else{"Find Differences"}).show_ui(ui,|ui|{
 ui.selectable_value(ignore,false,"Find Differences");ui.selectable_value(ignore,true,"Ignore Differences");});});}
 ui.checkbox(&mut draft.net_colors.compare, "Compare net colors");
                    ui.separator();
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
                ui.horizontal(|ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    cancel = ui.button("Cancel").clicked();
                    apply = ui
                        .add_enabled(
                            valid.is_ok() && draft.revision == revision && draft.buses.ready(),
                            egui::Button::new(if self.diagnostics.page==6{"Apply"}else{"OK"}),
                        )
                        .clicked();
                }));
                ui.small(
                    "Apply all project options together. Save the project to persist them.",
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
            let net_colors = (draft.net_colors
                != eda_engine::appearance::NetColorOptions::read(&state.manifest))
            .then_some(draft.net_colors);
            let buses = (draft.buses.options != state.manifest.bus_options())
                .then(|| draft.buses.options.clone());
            let automatic = (draft.automatic != eda_engine::numbering::automatic(&state.manifest))
                .then_some(draft.automatic);
            let references = (draft.references
                != eda_engine::cross_references::Settings::read(&state.manifest))
            .then_some(draft.references);
            if (automatic.is_none()
                && references.is_none()
                && !pending
                && modes.is_empty()
                && net_colors.is_none()
                && buses.is_none())
                || self.execute_result(Command::SetProjectOptions {
                    references,
                    automatic,
                    buses,
                    net_colors,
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

impl DesktopApp {
    fn apply_waiver(&mut self, key: String, reason: String, enabled: bool, author: String) {
        if self.execute_result(Command::SetDrcWaiver {
            key,
            reason,
            enabled,
            author,
        }) {
            self.check(Operation::DrcRun);
        }
    }
    fn waiver_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.diagnostics.waiver.take() else {
            return;
        };
        let f = &draft.finding;
        let fresh = self.revision == Some(draft.revision)
            && self
                .state
                .as_ref()
                .is_some_and(|s| s.pcb.id == f.document_id);
        let mut apply = false;
        let modal = surface::dialog(ctx, "waiver").show(ctx, |ui| {
            let bounds = surface::title(ui, "Waived Violation Info", surface::Size::Form);
            egui::ScrollArea::vertical()
                .max_height((bounds.y - 235.).clamp(40., 160.))
                .show(ui, |ui| {
                    ui.strong(&f.rule_id);
                    ui.label(&f.explanation);
                    drc::measurements(ui, f);
                    if let Some(s) = self.state.as_ref().filter(|_| fresh) {
                        for &id in &f.object_ids {
                            ui.label(format!("{} · {id}", object_name(s, id)));
                        }
                    }
                });
            ui.label("Created At · recorded on confirmation");
            ui.label("Author (optional, local)");
            let author = ui.text_edit_singleline(&mut draft.author);
            if std::mem::take(&mut draft.focus) {
                author.request_focus();
            }
            ui.label("Reason · required, one line, up to 512 bytes");
            let response = ui.text_edit_singleline(&mut draft.reason);
            let ready = fresh && reporting::valid_waiver(&draft.reason, &draft.author);
            if !fresh {
                ui.colored_label(
                    Color32::YELLOW,
                    "Project changed. Cancel and run DRC again.",
                );
            } else if !ready && (!draft.reason.is_empty() || draft.author.len() > 512) {
                ui.colored_label(
                    Color32::YELLOW,
                    "Check both fields · one line, 512 bytes each.",
                );
            }
            ui.horizontal(|ui| {
                apply = ui.add_enabled(ready, egui::Button::new("OK")).clicked()
                    || (ready
                        && response.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if !modal.should_close() && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if apply {
                self.apply_waiver(finding_key(f), draft.reason, true, draft.author);
            } else {
                self.diagnostics.waiver = Some(draft);
            }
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
fn draw_matrix(ui: &mut egui::Ui, d: &mut parameters::Draft, keys: &[String]) {
    use eda_model::ElectricalType::*;
    let rows = [
        Input,
        Bidirectional,
        Output,
        OpenCollector,
        Passive,
        TriState,
        OpenEmitter,
        PowerInput,
        PowerOutput,
        Free,
        Unspecified,
    ];
    let names = [
        "Input",
        "Bidirectional",
        "Output",
        "Open Collector",
        "Passive",
        "Tri-State",
        "Open Emitter",
        "Power Input",
        "Power Output",
        "Free",
        "Unspecified",
        "Unconnected",
    ];
    let ink = ui.visuals().text_color();
    let font = egui::FontId::proportional(12.);
    let pitch = 21.;
    let mut feedback = None;
    egui::ScrollArea::horizontal()
        .id_salt("matrix")
        .show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(
                egui::vec2(365., 102. + pitch * rows.len() as f32),
                egui::Sense::hover(),
            );
            let origin = area.left_top() + egui::vec2(0., 102.);
            for (i, &name) in names.iter().enumerate() {
                let text = ui.painter().layout_no_wrap(name.into(), font.clone(), ink);
                let at = origin
                    + egui::vec2(
                        (i as f32 + 0.5) * pitch + text.size().y * 0.5,
                        -text.size().x - 4.,
                    );
                ui.painter().add(
                    egui::epaint::TextShape::new(at, text, ink)
                        .with_angle(std::f32::consts::FRAC_PI_2),
                );
            }
            for (i, &a) in rows.iter().enumerate() {
                let y = (i as f32 + 0.5) * pitch;
                ui.painter().text(
                    origin + egui::vec2(names.len() as f32 * pitch + 3., y),
                    egui::Align2::LEFT_CENTER,
                    names[i],
                    font.clone(),
                    ink,
                );
                for (j, &name) in names.iter().enumerate().skip(i) {
                    let ((mode, custom), key) = if let Some(&b) = rows.get(j) {
                        (
                            reporting::pair_mode(&d.manifest, a, b),
                            reporting::pair_key(a, b),
                        )
                    } else {
                        (
                            reporting::unconnected(&d.manifest, a),
                            reporting::unconnected_key(a),
                        )
                    };
                    let (mark, color, next) = cell_style(mode);
                    let center = origin + egui::vec2((j as f32 + 0.5) * pitch, y);
                    let rect = egui::Rect::from_center_size(center, egui::vec2(18., 18.));
                    let cell = ui.interact(rect, ui.scope_id().with(&key), egui::Sense::click());
                    ui.painter().rect_filled(rect, 2., color);
                    ui.painter().text(
                        center,
                        egui::Align2::CENTER_CENTER,
                        mark,
                        font.clone(),
                        Color32::BLACK,
                    );
                    if custom {
                        ui.painter().circle_filled(
                            rect.right_top() + egui::vec2(-3., 3.),
                            1.7,
                            Color32::BLACK,
                        );
                    }
                    if cell.hovered() || cell.has_focus() || cell.context_menu_opened() {
                        ui.painter().rect_stroke(
                            rect.expand(1.),
                            2.,
                            Stroke::new(1., ink),
                            egui::StrokeKind::Outside,
                        );
                        feedback = Some(format!(
                            "{} × {name} · {} ({})",
                            names[i],
                            mode.label(),
                            if custom { "override" } else { "inherited" }
                        ));
                    }
                    if cell.clicked() {
                        stage(d, key.clone(), next);
                    }
                    cell.context_menu(|ui| {
                        ui.label(format!("{} × {name}", names[i]));
                        if ui.button("Inherit this cell").clicked() {
                            stage(d, key.clone(), ReportMode::Inherit);
                            ui.close();
                        }
                        ui.separator();
                        for (label, mode) in [
                            "All Off",
                            "All Warning",
                            "All Error",
                            "All Fatal",
                            "Default (inherit all)",
                        ]
                        .into_iter()
                        .zip(MODES)
                        {
                            if ui.button(label).clicked() {
                                for k in keys {
                                    stage(d, k.clone(), mode);
                                }
                                ui.close();
                            }
                        }
                    });
                    cell.on_hover_text(format!("{} × {name} · {}\n{key}", names[i], mode.label()));
                }
            }
        });
    ui.label(
        feedback
            .as_deref()
            .unwrap_or("Click to cycle · right-click for defaults or inheritance"),
    );
    ui.horizontal_wrapped(|ui| {
        for mode in MODES[..4].iter().rev() {
            let (square, _) = ui.allocate_exact_size(egui::vec2(12., 12.), egui::Sense::hover());
            ui.painter().rect_filled(square, 1., cell_style(*mode).1);
            ui.small(mode.label());
        }
        ui.small("Dot = override");
    });
    ui.small("Ports, sheet entries and No Connect use separate checks.");
}

fn cell_style(mode: ReportMode) -> (&'static str, Color32, ReportMode) {
    match mode {
        ReportMode::Inherit | ReportMode::NoReport => {
            ("–", Color32::LIGHT_GREEN, ReportMode::Warning)
        }
        ReportMode::Warning => ("W", Color32::YELLOW, ReportMode::Error),
        ReportMode::Error => ("E", Color32::ORANGE, ReportMode::Fatal),
        ReportMode::Fatal => ("F", Color32::LIGHT_RED, ReportMode::NoReport),
    }
}

fn defaults(
    ui: &mut egui::Ui,
    d: &mut parameters::Draft,
    keys: &[String],
    prefs: &mut preferences::Preferences,
) {
    ui.menu_button("Defaults", |ui| {
        ui.small("Applies to this page");
        if ui.button("Installation Defaults").clicked() {
            for key in keys {
                stage(d, key.clone(), ReportMode::Inherit)
            }
            ui.close();
        }
        if let Some(defaults) = &prefs.erc_defaults
            && keys.iter().any(|k| defaults.contains_key(k))
            && ui.button("Restore User Defaults").clicked()
        {
            for key in keys {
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
}
fn erc_controls(
    ui: &mut egui::Ui,
    d: &mut parameters::Draft,
    matrix: bool,
    prefs: &mut preferences::Preferences,
) {
    let types = reporting::PIN_TYPES;
    let mut rules = reporting::ERC_RULES.to_vec();
    let group = |rule: &str| match rule {
        "ERC_BUS" | "ERC_BUS_ORDER" | "ERC_BUS_SCALAR" => "Buses",
        "ERC_PACKAGE_CONFLICT"
        | "ERC_HIDDEN_NET"
        | "ERC_PIN_VISIBILITY"
        | "ERC_UNANNOTATED"
        | "ERC_DUPLICATE_DESIGNATOR"
        | "ERC_GENERIC_COMPONENT"
        | "ERC_UNUSED_SUBPART"
        | "ERC_MISSING_FOOTPRINT"
        | "ERC_UNMAPPED_PIN" => "Components",
        "ERC_SHEET_REFERENCE"
        | "ERC_MULTIPLE_ROOTS"
        | "ERC_SHEET_NAME"
        | "ERC_SHEET_INTERFACE"
        | "ERC_DUPLICATE_TERMINAL" => "Documents",
        "ERC_OFF_GRID" | "ERC_OUTSIDE_SHEET" => "Others",
        _ => "Nets",
    };
    let mut keys = vec![];
    if matrix {
        for (i, &a) in types.iter().enumerate() {
            for &b in &types[..=i] {
                keys.push(reporting::pair_key(a, b))
            }
            keys.push(reporting::unconnected_key(a));
        }
    } else {
        rules.sort_by_key(|&(rule, name)| (group(rule), name));
        keys.extend(rules.iter().map(|(key, _)| key.to_string()));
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
    });
    if matrix {
        draw_matrix(ui, d, &keys);
        defaults(ui, d, &keys, prefs);
        return;
    }
    defaults(ui, d, &keys, prefs);
    ui.small("Ctrl/Shift-click violation names to select. Unused sub-part defaults to No Report in Copperfold.");
    egui::ScrollArea::vertical()
        .max_height(380.)
        .show(ui, |ui| {
            let mut start = 0;
            for section in rules.chunk_by(|a, b| group(a.0) == group(b.0)) {
                let title = group(section[0].0);
                egui::CollapsingHeader::new(title)
                    .default_open(true)
                    .show(ui, |ui| {
                        egui::Grid::new(title).striped(true).show(ui, |ui| {
                            for (offset, &(rule, name)) in section.iter().enumerate() {
                                let i = start + offset;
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
                                row.context_menu(|ui| {
                                    for (label, mode) in [
                                        "All Off",
                                        "All Warning",
                                        "All Error",
                                        "All Fatal",
                                        "Default",
                                    ]
                                    .into_iter()
                                    .zip(MODES)
                                    {
                                        if ui.button(label).clicked() {
                                            for key in &keys {
                                                stage(d, key.clone(), mode);
                                            }
                                            ui.close();
                                        }
                                    }
                                    ui.separator();
                                    ui.add_enabled_ui(!d.selected.is_empty(), |ui| {
                                        for mode in MODES {
                                            if ui
                                                .button(format!("Selected · {}", mode.label()))
                                                .clicked()
                                            {
                                                for i in d.selected.clone() {
                                                    stage(d, keys[i].clone(), mode);
                                                }
                                                ui.close();
                                            }
                                        }
                                    });
                                });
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
                start += section.len();
            }
        });
}
fn erc_order(findings: &[Finding], filter: &str, group: bool, sort: usize) -> Vec<usize> {
    let query = filter.trim().to_lowercase();
    let mut order: Vec<_> = (0..findings.len())
        .filter(|&i| query.is_empty() || message_text(&findings[i]).to_lowercase().contains(&query))
        .collect();
    order.sort_by_key(|&i| {
        let f = &findings[i];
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
    order
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum MessageStep {
    Next,
    Previous,
}

pub(super) fn message_key(ui: &egui::Ui) -> Option<MessageStep> {
    let chord = |m: egui::Modifiers| m.ctrl && m.shift && !m.alt;
    if free::exact_key(ui, egui::Key::F3, chord) {
        Some(MessageStep::Next)
    } else if free::exact_key(ui, egui::Key::F4, chord) {
        Some(MessageStep::Previous)
    } else {
        None
    }
}

impl MessageStep {
    fn index(self, order: &[usize], selected: Option<usize>) -> Option<usize> {
        let position = selected.and_then(|i| order.iter().position(|&j| i == j));
        match self {
            Self::Next => order
                .get(position.map_or(0, |i| i + 1))
                .or_else(|| order.first()),
            Self::Previous => position
                .and_then(|i| i.checked_sub(1))
                .map(|i| &order[i])
                .or_else(|| order.last()),
        }
        .copied()
    }
}

impl DesktopApp {
    pub(super) fn step_message(&mut self, step: MessageStep) {
        let check = self.diagnostics.active;
        self.reveal(PanelTab::Messages);
        if self.diagnostics.history.active {
            self.diagnostics.history.step(step);
            return;
        }
        if self.diagnostics.eco_active {
            return;
        }
        let Some(report) = (if check == Check::Drc && self.diagnostics.board.show_online {
            self.diagnostics.board.online.as_mut()
        } else {
            self.diagnostics.reports[check as usize].as_mut()
        }) else {
            return;
        };
        if report.findings.is_empty() || Some(report.revision) != self.revision {
            return;
        }
        let index = if check == Check::Erc {
            let order = erc_order(
                &report.findings,
                &self.diagnostics.erc_filter,
                self.diagnostics.group,
                self.diagnostics.sort,
            );
            let Some(index) = step.index(&order, report.selected) else {
                return;
            };
            self.diagnostics.detail = None;
            self.diagnostics.scroll_message = true;
            index
        } else {
            if !report.current(self.revision, self.state.as_ref()) {
                return;
            }
            let order = report.drc_order(&self.diagnostics.filter, self.diagnostics.show_waived);
            let Some(index) = step.index(&order, report.selected) else {
                return;
            };
            self.diagnostics.scroll_message = true;
            index
        };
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
                "{project} · revision {} · {} messages",
                report.revision.sequence,
                report.findings.len()
            ))
            .on_hover_text(format!(
                "{} rules omitted. Clearing messages only changes this list.",
                report.omitted
            ));
            ui.add(
                egui::TextEdit::singleline(&mut self.diagnostics.erc_filter)
                    .hint_text("Filter messages")
                    .desired_width(125.),
            );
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
        let order = erc_order(&report.findings, &self.diagnostics.erc_filter, group, sort);
        if report.selected.is_some_and(|i| !order.contains(&i)) {
            report.selected = None;
            self.diagnostics.detail = None;
        }
        let mut heading = None;
        // The panel may clip the minimum height requested by Messages.
        // Reserve a whole selectable row below the divider even then.
        let visible = ui
            .available_height()
            .min(ui.clip_rect().bottom() - ui.cursor().top());
        let height = (visible - 16.).max(44.);
        let summary = (height * 0.55).min(height - 22.);
        let scroll = std::mem::take(&mut self.diagnostics.scroll_message);
        ui.scope(|ui| {
            egui::ScrollArea::vertical()
                .id_salt("summary")
                .min_scrolled_height(22.)
                .auto_shrink([false, false])
                .max_height(summary)
                .show(ui, |ui| {
                    if fresh && self.diagnostics.erc_clean {
                        ui.colored_label(Color32::LIGHT_GREEN, "Validation successful");
                    } else if order.is_empty() && !report.findings.is_empty() {
                        ui.weak("No matching messages");
                    }
                    for &i in &order {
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
                        if scroll && report.selected == Some(i) {
                            row.scroll_to_me(None);
                        }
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
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(height - summary)
                .id_salt(("objects", report.selected))
                .min_scrolled_height(22.)
                .show(ui, |ui| {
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
            let shown: Vec<_> = order.iter().map(|&i| &report.findings[i]).collect();
            let data = serde_json::json!({"revision":report.revision,"findings":shown,"omitted_rules":report.omitted,"stale":!fresh});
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
        let scope = self.documents.full_schematic.as_ref().and_then(|s| {
            eda_engine::channels::drawing_scope(s, self.documents.hierarchy.compiled)
        });
        let Some(s) = self.state.as_ref().map(|s| &s.schematic) else {
            return;
        };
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
                    if Some(t.document_id) != doc
                        || !s.sheets.iter().any(|p| {
                            scope.map_or(p.id, |c| eda_engine::channels::scoped(c, p.id))
                                == t.sheet_id
                        })
                    {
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

#[test]
fn message_steps_follow_visible_rows_in_both_directions() {
    use MessageStep::{Next, Previous};
    let row = |rule: &str, text: &str, name: &str| Finding {
        rule_id: rule.into(),
        explanation: text.into(),
        foil: None,
        width_owner: None,
        dimensions_pm: None,
        probe_rule: None,
        measured: None,
        required: None,
        document_id: Id::nil(),
        object_ids: vec![],
        position: None,
        severity: Severity::Warning,
        targets: vec![eda_model::rules::FindingTarget {
            document_id: Id::nil(),
            sheet_id: Id::nil(),
            object_id: Id::new_v4(),
            pin_id: None,
            position: Point::default(),
            name: name.into(),
        }],
    };
    let rows = [
        row("A", "C1", "Receiver"),
        row("A", "D1", "J2_Second"),
        row("B", "A1", "J2_Second"),
        row("C", "E1", "J2_Second"),
    ];
    let order = erc_order(&rows, "second", false, 2);
    assert_eq!(order, [2, 1, 3]);
    assert_eq!(erc_order(&rows, "SECOND", true, 2), [1, 2, 3]);
    assert_eq!(Next.index(&order, None), Some(2));
    assert_eq!(Previous.index(&order, None), Some(3));
    assert_eq!(Previous.index(&order, Some(2)), Some(3));
    assert_eq!(Next.index(&order, Some(3)), Some(2));
    assert_eq!(Previous.index(&order, Some(1)), Some(2));
    assert_eq!(Next.index(&order, Some(1)), Some(3));
    for step in [Next, Previous] {
        assert_eq!(step.index(&[], Some(2)), None);
        assert_eq!(step.index(&[1], Some(1)), Some(1));
    }
    let ctx = egui::Context::default();
    let shift_ctrl = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;
    for (key, modifiers, step) in [
        (egui::Key::F3, shift_ctrl, Some(Next)),
        (egui::Key::F4, shift_ctrl, Some(Previous)),
        (egui::Key::F4, egui::Modifiers::CTRL, None),
        (egui::Key::F4, egui::Modifiers::SHIFT, None),
    ] {
        ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat: false,
                    physical_key: None,
                }],
                ..Default::default()
            },
            |ui| {
                assert_eq!(message_key(ui), step);
                assert_eq!(message_key(ui), None);
            },
        )
        .textures_delta
        .clear();
    }
}

fn plane_layer(state: &ProjectState, id: Id) -> Option<Layer> {
    let board = &state.pcb.board;
    board
        .stack
        .iter()
        .find(|r| r.plane.is_some() && eda_engine::pours::plane_id(board.id, r.layer.bit()) == id)
        .map(|r| r.layer)
}

fn finding_position(state: &ProjectState, tab: Tab, finding: &Finding, id: Id) -> Option<Point> {
    // Locate the interruption, even when the polygon outline is far away.
    if finding.rule_id == "DRC_THERMAL_SPOKES" && finding.object_ids.first() == Some(&id) {
        return finding.position;
    }
    if tab == Tab::Pcb
        && let Some(o) = state
            .pcb
            .board
            .primitives
            .iter()
            .find(|o| o.id == id && o.aperture())
    {
        return o.points.first().copied();
    }
    object_position(state, tab, id)
}

fn finding_layer(state: &ProjectState, finding: &Finding, target: Option<Id>) -> Option<Layer> {
    if let Some(layer) = finding.foil {
        return Some(layer);
    }
    if finding.rule_id == "DRC_THERMAL_SPOKES" {
        // The first object is the pour. A via or through pad target alone
        // cannot identify which foil lost a connection.
        let polygon = *finding.object_ids.first()?;
        let board = &state.pcb.board;
        return board
            .pours
            .polygons
            .iter()
            .find(|z| z.id == polygon)
            .map(|z| z.layer)
            .or_else(|| plane_layer(state, polygon));
    }
    // Surface checks and probe access encode the face in a fixed part of
    // the R9 explanation. Never infer a face from user-supplied object names.
    let mut words = finding.explanation.split_whitespace();
    let face = match finding.rule_id.as_str() {
        "DRC_SILK_TEXT_WIDTH"
        | "DRC_SILK_MASK"
        | "DRC_SILK_CLEARANCE"
        | "DRC_MASK_SLIVER"
        | "DRC_MASK_BRIDGE"
        | "DRC_PROCESS_OPENING" => words.next(),
        "DRC_PASTE_BRIDGE" if words.next() == Some("Touching") => words.next(),
        "DRC_TESTPOINT_ACCESS" if matches!(words.next(), Some("Assembly" | "Fabrication")) => {
            words.next()
        }
        _ => None,
    };
    match face {
        Some("bottom") => return Some(Layer::BottomCopper),
        Some("top") => return Some(Layer::TopCopper),
        _ => {}
    }
    target
        .into_iter()
        .chain(finding.object_ids.iter().copied())
        .find_map(|id| {
            state
                .pcb
                .tracks
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.layer)
                .or_else(|| {
                    let mask = eda_model::pcb::DropPad::capture(state, id)?.layers;
                    state
                        .pcb
                        .board
                        .layers()
                        .into_iter()
                        .find(|l| l.bit() == mask)
                })
                .or_else(|| {
                    let arc = state
                        .pcb
                        .board
                        .primitives
                        .iter()
                        .find(|o| o.id == id && o.routed)?;
                    state
                        .pcb
                        .board
                        .layers()
                        .into_iter()
                        .find(|l| l.bit() == arc.layers())
                })
        })
}

#[test]
fn thermal_navigation_uses_the_pour_even_when_targeting_a_via() {
    use eda_model::pcb::{Connect, Polygon, Zone};
    let mut s = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    let via = &s.pcb.vias[0];
    let p = via.position;
    let mut z = Polygon::new(
        Layer::BottomCopper,
        Zone::Pour(via.net_id),
        [
            (-1000, -500000),
            (500000, -500000),
            (500000, 500000),
            (-1000, 500000),
        ]
        .map(|(x, y)| eda_model::Point::new(p.x + x, p.y + y))
        .to_vec(),
    );
    z.vias = Connect::Thermal;
    let polygon = z.id;
    s.pcb.board.pours.polygons.push(z);
    s.pcb.board.routing.planning.check_thermals = true;
    let mut finding = eda_engine::checks::drc(&s)
        .into_iter()
        .find(|f| f.rule_id == "DRC_THERMAL_SPOKES" && f.object_ids == [polygon, via.id])
        .unwrap();
    assert!(object_name(&s, polygon).contains("Bottom Layer · Polygon"));
    assert_eq!(finding_position(&s, Tab::Pcb, &finding, polygon), Some(p));
    for target in [None, Some(via.id), Some(polygon)] {
        assert_eq!(
            finding_layer(&s, &finding, target),
            Some(Layer::BottomCopper)
        );
    }
    let b = &mut s.pcb.board;
    b.stack = eda_model::stack::preset(4);
    b.copper_layers = 4;
    b.stack[1].plane = Some(via.net_id);
    finding.object_ids[0] = eda_engine::pours::plane_id(b.id, Layer::Inner(1).bit());
    assert_eq!(
        finding_layer(&s, &finding, Some(via.id)),
        Some(Layer::Inner(1))
    );
}
