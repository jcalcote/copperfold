mod live;
use super::*;
use eda_engine::testpoints::Stage;
use eda_model::routing::{CHECKER_CONTROLS, Checker, Policy, online_supported};
use std::{collections::BTreeMap, io::Write, path::PathBuf};

fn rules() -> impl Iterator<Item = &'static str> {
    CHECKER_CONTROLS.iter().copied()
}
fn key(f: &Finding) -> &str {
    f.probe_rule
        .as_deref()
        .unwrap_or_else(|| reporting::drc_control(&f.rule_id))
}
fn category(id: &str) -> &'static str {
    match id {
        "DRC_CLEARANCE" | "DRC_POLYGON_CLEARANCE" | "DRC_UNROUTED" | "DRC_UNCONNECTED_PIN" => {
            "Electrical"
        }
        "DRC_TRACK_WIDTH"
        | "DRC_TRACK_WIDTH_MAX"
        | "DRC_ROUTING_VIA_STYLE"
        | "DRC_ROUTING_PLAN"
        | "DRC_DIFFERENTIAL_PAIR"
        | "DRC_VIA_LAMINATION" => "Routing",
        "DRC_BOARD_KEEPOUT" | "DRC_FOOTPRINT_KEEPOUT" | "DRC_PLACEMENT" => "Placement",
        "DRC_HIGH_SPEED" | "DRC_DAISY_STUB" => "High Speed",
        "DRC_SMD_TO_PLANE" => "SMT",
        _ if id.starts_with("TESTPOINT_") => "Testpoint",
        _ => "Manufacturing",
    }
}
pub(super) fn name(r: &str) -> String {
    match r {
        "DRC_ACUTE_ANGLE" => "Acute Angle · tracks only".into(),
        "DRC_SMD_TO_PLANE" => "SMD To Plane".into(),
        "DRC_UNCONNECTED_PIN" => "Un-Connected Pin".into(),
        "DRC_UNROUTED" => "Un-Routed Net".into(),
        "DRC_INCOMPLETE_CONNECTION" => "Un-Routed Net · poor contact".into(),
        "DRC_PLACEMENT" => "Placement · permitted layers and rooms".into(),
        "DRC_BOARD_EDGE" => "Board Outline Clearance".into(),
        "DRC_NET_ANTENNAE" => "Net Antennae".into(),
        "TESTPOINT_FAB_STYLE" => "Fabrication Testpoint Style".into(),
        "TESTPOINT_FAB_USAGE" => "Fabrication Testpoint Usage".into(),
        "TESTPOINT_ASSY_STYLE" => "Assembly Testpoint Style".into(),
        "TESTPOINT_ASSY_USAGE" => "Assembly Testpoint Usage".into(),
        _ => r
            .trim_start_matches("DRC_")
            .replace('_', " ")
            .to_lowercase(),
    }
}
#[derive(Clone, Default)]
struct Settings {
    disabled: HashSet<String>,
    online: HashSet<String>,
    master: bool,
    no_markers: bool,
    file: bool,
    cap: usize,
    category: &'static str,
    page: usize,
    health: bool,
    forced: HashSet<Id>,
    sort: usize,
    reverse: bool,
}
impl Settings {
    fn load(p: &Policy) -> Self {
        let c = &p.checker;
        Self {
            disabled: c.disabled.iter().cloned().collect(),
            online: c.online.iter().cloned().collect(),
            master: c.master,
            no_markers: c.no_markers,
            file: c.file,
            health: c.health,
            cap: c.cap,
            forced: p.sets.iter().filter(|g| g.force).map(|g| g.id).collect(),
            ..Default::default()
        }
    }
    fn checker(&self) -> Checker {
        Checker {
            disabled: self.disabled.iter().cloned().collect(),
            online: self.online.iter().cloned().collect(),
            master: self.master,
            no_markers: self.no_markers,
            file: self.file,
            health: self.health,
            cap: self.cap,
        }
    }
    fn pages(&mut self, ui: &mut egui::Ui, s: &ProjectState, height: f32) {
        ui.horizontal_top(|ui| {
            ui.set_height(height);
            ui.vertical(|ui| {
                ui.set_width(155.);
                egui::ScrollArea::vertical()
                    .id_salt("pages")
                    .max_height(height)
                    .show(ui, |ui| {
                        for (i, page) in ["Report Options", "Rule Sets to Check", "Rules to Check"]
                            .into_iter()
                            .enumerate()
                        {
                            if ui.selectable_label(self.page == i, page).clicked() {
                                self.page = i;
                                self.category = "All";
                            }
                        }
                        ui.indent("classes", |ui| {
                            for c in &CLASSES[1..] {
                                if ui
                                    .selectable_label(
                                        self.page == 2 && self.category == *c,
                                        (surface::gutter("Rule Class"), *c),
                                    )
                                    .clicked()
                                {
                                    self.page = 2;
                                    self.category = c;
                                }
                            }
                        });
                    });
            });
            ui.add_space(5.);
            ui.vertical(|ui| {
                if self.page == 2 {
                    self.grid(ui, s, height);
                    return;
                }
                egui::ScrollArea::both()
                    .id_salt("checker page")
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.page == 0 {
                            self.report_options(ui);
                        } else {
                            self.force_page(ui, s);
                        }
                    });
            });
        });
    }

    fn report_options(&mut self, ui: &mut egui::Ui) {
        ui.strong("DRC Options");
        ui.checkbox(&mut self.file, "Create Report File");
        ui.indent("report health", |ui| {
            ui.add_enabled_ui(self.file, |ui| {
                ui.checkbox(&mut self.health, "Report PCB Health Issues")
            });
        });
        let mut markers = !self.no_markers;
        if ui.checkbox(&mut markers, "Create Violations").changed() {
            self.no_markers = !markers;
        }
        ui.horizontal(|ui| {
            ui.label("Stop after errors (0 unlimited)");
            ui.add(egui::DragValue::new(&mut self.cap).range(0..=1_000_000));
        });
        ui.separator();
        ui.checkbox(
            &mut self.master,
            "Online DRC · check on each project revision",
        );
        ui.small(
            "Save the PCB to retain checker settings. Results apply only to the checked revision.",
        );
    }
    fn force_page(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        egui::Grid::new("force").striped(true).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_width(340.);
                ui.strong("Rule Set");
            });
            ui.strong("Force Batch Check");
            ui.end_row();
            ui.horizontal(|ui| {
                ui.add(
                    egui::Button::new((surface::gutter("Default Rule Set"), "Default Rule Set"))
                        .frame(false),
                );
            });
            ui.horizontal(|ui| {
                ui.add_space(40.);
                ui.weak("—");
            });
            ui.end_row();
            for set in &s.pcb.board.routing.sets {
                ui.add(
                    egui::Button::new((surface::gutter("Rule Set"), set.name.as_str()))
                        .frame(false),
                );
                let mut yes = self.forced.contains(&set.id);
                let label = if set.disabled {
                    if yes { "Suspended" } else { "Disabled" }
                } else {
                    ""
                };
                ui.horizontal(|ui| {
                    ui.add_space(40.);
                    if ui.checkbox(&mut yes, label).changed() {
                        if yes {
                            self.forced.insert(set.id);
                        } else {
                            self.forced.remove(&set.id);
                        }
                    }
                });
                ui.end_row();
            }
        });
        ui.small(
            "After ordinary checks, test each requested set’s own enabled Width limits in order.",
        );
    }
}
impl BoardReview {
    fn sync_phase(&mut self, p: &Policy) {
        if let Some(Some(id)) = self.phase
            && !p.group(Some(id)).is_some_and(|set| set.force)
        {
            self.phase = None;
        }
    }
}
fn toggle(set: &mut HashSet<String>, id: &str, enabled: bool) {
    if enabled {
        set.insert(id.into());
    } else {
        set.remove(id);
    }
}
fn applies(s: &ProjectState, limits: &eda_model::RuleSettings, id: &str) -> Option<&'static str> {
    if id.ends_with("_USAGE") && !s.pcb.applied_constraints.iter().any(|c| c.rule_id == id) {
        return Some("optional · no minimum");
    }
    unavailable(s, limits, id)
}
const CLASSES: [&str; 8] = [
    "All",
    "Electrical",
    "Routing",
    "Manufacturing",
    "Testpoint",
    "Placement",
    "High Speed",
    "SMT",
];
impl Settings {
    fn grid(&mut self, ui: &mut egui::Ui, s: &ProjectState, height: f32) {
        let limits = eda_engine::checks::constraints(s);
        if self.category.is_empty() {
            self.category = "All";
        }
        let mut displayed: Vec<_> = rules()
            .filter(|r| self.category == "All" || self.category == category(r))
            .collect();
        match self.sort {
            1 => displayed.sort_by_key(|r| name(r)),
            2 => displayed.sort_by_key(|r| category(r)),
            3 => displayed.sort_by_key(|r| !self.online.contains(*r)),
            4 => displayed.sort_by_key(|r| self.disabled.contains(*r)),
            _ => {}
        }
        if self.reverse {
            displayed.reverse();
        }
        egui::ScrollArea::both()
            .id_salt(("check rows", self.category))
            .auto_shrink([false, false])
            .max_height(height)
            .min_scrolled_height(48.)
            .show(ui, |ui| {
                egui::Grid::new("checks").striped(true).show(ui, |ui| {
                    for (i, h) in ["Rule", "Category", "Online", "Batch"].iter().enumerate() {
                        if ui.selectable_label(self.sort == i + 1, *h).clicked() {
                            self.reverse = self.sort == i + 1 && !self.reverse;
                            self.sort = i + 1;
                        }
                    }
                    ui.end_row();
                    for &id in &displayed {
                        let reason = applies(s, &limits, id);
                        let mut online = self.online.contains(id);
                        let mut batch = !self.disabled.contains(id);
                        let row = ui
                            .add(egui::Label::new(name(id)).sense(egui::Sense::click()))
                            .on_hover_text(id);
                        ui.label(category(id));
                        let on = ui.add_enabled(
                            online_supported(id),
                            egui::Checkbox::without_text(&mut online),
                        );
                        if on.changed() {
                            toggle(&mut self.online, id, online);
                        }
                        let check = ui.checkbox(&mut batch, "");
                        if check.changed() {
                            toggle(&mut self.disabled, id, !batch);
                        }
                        row.union(on).union(check).context_menu(|ui| {
                            for mode in ["Batch", "Online"] {
                                for action in ["Used On", "All On", "All Off"] {
                                    if ui.button(format!("{mode} DRC {action}")).clicked() {
                                        for &r in &displayed {
                                            let enabled = action == "All On"
                                                || action == "Used On"
                                                    && applies(s, &limits, r).is_none();
                                            if mode == "Online" {
                                                toggle(
                                                    &mut self.online,
                                                    r,
                                                    enabled && online_supported(r),
                                                );
                                            } else {
                                                toggle(&mut self.disabled, r, !enabled);
                                            }
                                        }
                                        ui.close();
                                    }
                                }
                            }
                        });
                        match (online_supported(id), reason) {
                            (false, Some(why)) => {
                                ui.weak(format!("Batch only · {why}"));
                            }
                            (false, None) => {
                                ui.weak("Batch only");
                            }
                            (true, Some(why)) => {
                                ui.weak(why);
                            }
                            (true, None) => {}
                        }
                        ui.end_row();
                    }
                });
            });
    }
}
#[derive(Clone, Default)]
struct Coverage {
    policy: Option<serde_json::Value>,
    checks: Vec<(&'static str, &'static str)>,
    truncated: usize,
    partial: bool,
    markers: bool,
    notes: Vec<String>,
    health: Option<Vec<eda_engine::health::Issue>>,
}
impl Coverage {
    fn label(&self) -> String {
        let skipped = self.checks.iter().filter(|(_, v)| *v != "Enabled").count();
        format!(
            "{} · {skipped} disabled or unavailable · {} truncated{}",
            if self.partial {
                "Partial DRC"
            } else {
                "Batch DRC"
            },
            self.truncated,
            if self.markers {
                ""
            } else {
                " · Create Violations off"
            }
        )
    }
}
struct Generated {
    metadata: BTreeMap<String, reporting::WaiverMetadata>,
    labels: BTreeMap<Id, String>,
    path: PathBuf,
    bytes: Vec<u8>,
    report: Report,
    coverage: Coverage,
    rule: Option<String>,
    tab: Id,
}
#[derive(Default)]
pub(super) struct BoardReview {
    cursor: Option<(ProjectRevision, Id, Point)>,
    browse: bool,
    reveal_selection: bool,
    reset: Option<ProjectRevision>,
    settings: Settings,
    settings_revision: Option<ProjectRevision>,
    draft_revision: Option<ProjectRevision>,
    phase: Option<Option<Id>>,
    draft: Option<Settings>,
    coverage: Coverage,
    full: Option<(Report, Coverage)>,
    failure: String,
    live: live::Live,
    pub(super) online: Option<Report>,
    pub(super) show_online: bool,
    files: Vec<Generated>,
    remove: Option<usize>,
    class: &'static str,
    rule: Option<String>,
    options: Option<query_panel::Options>,
    highlight: Option<(ProjectRevision, Vec<Finding>)>,
    details: Option<(ProjectRevision, Vec<Finding>)>,
}
impl BoardReview {
    pub(super) fn notice(&self, ui: &mut egui::Ui) {
        if !self.failure.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.failure);
        }
        if self.show_online {
            self.live_notice(ui);
        } else if !self.coverage.checks.is_empty() {
            ui.label(self.coverage.label());
            for note in &self.coverage.notes {
                ui.small(note);
            }
        }
    }
}
impl DesktopApp {
    pub(super) fn drc_windows(&mut self, ctx: &egui::Context) {
        let b = &mut self.diagnostics.board;
        if b.settings_revision != self.revision
            && let Some(s) = &self.state
        {
            b.settings_revision = self.revision;
            b.settings = Settings::load(&s.pcb.board.routing);
        }
        self.update_online(ctx);
        self.violation_details(ctx);
        self.remove_report(ctx);
        let b = &mut self.diagnostics.board;
        let Some(s) = &self.state else { return };
        if !self.drc_dialog {
            b.draft = None;
            return;
        }
        if b.draft.is_none() {
            b.draft_revision = self.revision;
        }
        let draft = b
            .draft
            .get_or_insert_with(|| Settings::load(&s.pcb.board.routing));
        let stale = b.draft_revision != self.revision;
        let mut run = false;
        let mut ok = false;
        let modal = surface::dialog(ctx, "design_rule_checker").show(ctx, |ui| {
            let bounds = surface::title(ui, "Design Rule Checker (mm)", surface::Size::Checker);
            draft.pages(ui, s, (bounds.y - 146.).clamp(110., 410.));
            if stale {
                ui.colored_label(Color32::ORANGE, "Project changed · cancel and reopen");
            }
            ui.separator();
            ui.horizontal(|ui| {
                run = ui
                    .add_enabled(
                        !stale && rules().any(|id| !draft.disabled.contains(id)),
                        egui::Button::new("Run Design Rule Check"),
                    )
                    .clicked();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        ui.close_kind(egui::UiKind::Modal);
                    }
                    ok = ui.add_enabled(!stale, egui::Button::new("OK")).clicked();
                });
            });
        });
        if run || ok {
            let mut policy = s.pcb.board.routing.clone();
            policy.checker = draft.checker();
            for set in &mut policy.sets {
                set.force = draft.forced.contains(&set.id);
            }
            let changed = policy != s.pcb.board.routing;
            let settings = draft.clone();
            if changed && !self.execute_result(Command::SetRoutingPolicy { policy }) {
                return;
            }
            let b = &mut self.diagnostics.board;
            b.settings = settings;
            b.settings_revision = self.revision;
            b.invalidate_live();
            b.highlight = None;
            b.details = None;
            self.diagnostics.marker = None;
            b.show_online = ok && b.settings.master && !b.settings.online.is_empty();
            ctx.request_repaint();
            b.draft = None;
            self.drc_dialog = false;
            if run {
                self.drc_batch(None);
            } else if b.show_online {
                self.diagnostics.history.active = false;
                self.diagnostics.active = Check::Drc;
                self.diagnostics.eco_active = false;
                self.reveal(PanelTab::Messages);
            }
        } else if modal.should_close() {
            b.draft = None;
            self.drc_dialog = false;
        }
    }
    pub(super) fn drc_batch(&mut self, scope: Option<Vec<String>>) {
        self.diagnostics.board.failure.clear();
        self.production(
            "Design Rule Check",
            Operation::DrcOrdinary,
            move |app, reply| {
                if let Err(err) = reply
                    .map_err(anyhow::Error::from)
                    .and_then(|reply| app.complete_batch(scope, reply))
                {
                    app.status = format!("DRC failed · {err} · previous results unchanged");
                    app.diagnostics.board.failure = app.status.clone();
                }
            },
        );
    }
    #[cfg(test)]
    fn try_batch(&mut self, scope: Option<Vec<String>>) -> anyhow::Result<()> {
        assert!(self.production.is_none());
        self.drc_batch(scope);
        self.await_batch()
    }
    #[cfg(test)]
    fn await_batch(&mut self) -> anyhow::Result<()> {
        // Keyboard, waiver and scoped runs all complete in the UI frame
        // callback, including the report snapshot and navigation updates.
        assert!(self.production.is_some(), "No DRC started: {}", self.status);
        let ctx = egui::Context::default();
        let start = std::time::Instant::now();
        while self.production.is_some() {
            anyhow::ensure!(
                start.elapsed() < std::time::Duration::from_secs(30),
                "DRC did not complete"
            );
            ctx.run_pass(Default::default(), |ctx| {
                self.production_dialog(ctx);
            })
            .textures_delta
            .clear();
            std::thread::yield_now();
        }
        anyhow::ensure!(
            self.diagnostics.board.failure.is_empty(),
            "{}",
            self.diagnostics.board.failure
        );
        Ok(())
    }
    fn complete_batch(
        &mut self,
        scope: Option<Vec<String>>,
        response: eda_session::ipc::Response,
    ) -> anyhow::Result<()> {
        use anyhow::{Context, ensure};
        let s = self.state.as_ref().context("Open a project")?;
        let b = &self.diagnostics.board;
        let limits = eda_engine::checks::constraints(s);
        let enabled = |r: &str| {
            scope.as_ref().map_or_else(
                || !b.settings.disabled.contains(r),
                |v| v.iter().any(|id| id == r),
            )
        };
        ensure!(rules().any(enabled), "Select rules to check");

        ensure!(
            response.error_code.is_none(),
            "{}",
            response.error_message.unwrap_or_default()
        );
        ensure!(
            Some(response.project_revision) == self.revision,
            "Project changed · rerun DRC"
        );
        let findings: Vec<Finding> =
            serde_json::from_value(response.result.context("Missing results")?)?;
        let review = reporting::WaiverReview::new(&s.manifest, &findings);
        let batch =
            eda_engine::checks::batch::finish(s, findings, &b.settings.checker(), scope.as_deref());
        let mut review = review;
        review.applied.extend(
            reporting::WaiverReview::new(&s.manifest, &batch.findings)
                .applied
                .into_iter()
                .filter(|(k, _)| !review.ambiguous.contains(k)),
        );
        let policy = (b.settings.file && scope.is_none())
            .then(|| batch.board_policy(s, &b.settings.checker(), &review));
        let findings = batch.findings;
        let coverage = Coverage {
            policy,
            checks: rules()
                .map(|id| {
                    (
                        id,
                        if !enabled(id) {
                            "Disabled"
                        } else {
                            applies(s, &limits, id).unwrap_or("Enabled")
                        },
                    )
                })
                .collect(),
            partial: batch.incomplete || !b.settings.disabled.is_empty(),
            markers: !b.settings.no_markers,
            truncated: batch.truncated,
            notes: batch.notes,
            health: (b.settings.file && b.settings.health).then(|| eda_engine::health::inspect(s)),
        };
        let report = Report {
            document: s.pcb.id,
            review,
            revision: response.project_revision,
            omitted: coverage
                .checks
                .iter()
                .filter(|(_, v)| *v != "Enabled")
                .count(),
            findings,
            selected: None,
        };
        if b.settings.file && scope.is_none() {
            self.generate_report(&report, &coverage)?;
        }
        let d = &mut self.diagnostics;
        self.status = format!(
            "{} · {} findings · revision {}",
            coverage.label(),
            report.findings.len(),
            report.revision.sequence
        );
        if !coverage.partial {
            d.board.full = Some((report.clone(), coverage.clone()));
        }
        d.board.coverage = coverage;
        d.board.reset = None;
        d.board.show_online = false;
        d.board.highlight = None;
        d.board.details = None;
        d.marker = None;
        d.reports[1] = Some(report);
        d.eco_active = false;
        d.active = Check::Drc;
        self.reveal(PanelTab::Messages);
        Ok(())
    }
}

fn current_file(file: &Generated) -> anyhow::Result<()> {
    let meta = file.path.symlink_metadata()?;
    anyhow::ensure!(
        meta.is_file()
            && meta.len() == file.bytes.len() as u64
            && std::fs::read(&file.path)? == file.bytes,
        "Report file changed. Refusing to use the replacement."
    );
    Ok(())
}
impl DesktopApp {
    fn generate_report(&mut self, report: &Report, coverage: &Coverage) -> anyhow::Result<()> {
        let root = self.client.record.manifest_path.canonicalize()?;
        let path = root.with_file_name(format!(
            "Design Rule Verification Report - {}.cfdrc",
            Id::new_v4()
        ));
        let state = self.state.as_ref().unwrap();
        let reasons = &report.review.applied;
        let mut metadata = reporting::waiver_metadata(&state.manifest);
        metadata.retain(|k, _| reasons.contains_key(k));
        let labels: BTreeMap<_, _> = report
            .findings
            .iter()
            .flat_map(|f| {
                f.object_ids
                    .iter()
                    .filter(move |&&id| finding_position(state, Tab::Pcb, f, id).is_some())
            })
            .map(|&id| (id, object_name(state, id)))
            .collect();
        let rows: Vec<_> = report
            .findings
            .iter()
            .map(|f| {
                let k = finding_key(f);
                serde_json::json!({"finding":f,"waiver":reasons.get(&k),"waiver_metadata":metadata.get(&k),"ambiguous":report.review.ambiguous.contains(&k)})
            })
            .collect();
        let waived = rows.iter().filter(|r| r["waiver"].is_string()).count();
        let mut data = serde_json::json!({
            "rule_sets":coverage.notes,"policy":coverage.policy,
            "project":root.file_name().unwrap().to_string_lossy(),"revision":report.revision,"coverage":coverage.label(),
            "checks":coverage.checks,"count":rows.len(),"active_count":rows.len()-waived,"waived_count":waived,"findings":rows,"object_labels":labels
        });
        if coverage.health.is_some() {
            data["pcb_health"] = eda_engine::health::report(state);
        }
        let bytes = serde_json::to_vec_pretty(&data)?;
        let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist_noclobber(&path)?;
        let tab = self
            .free
            .detached(free::Snapshot::read_reserved(&path, None)?);
        self.diagnostics.board.files.push(Generated {
            labels,
            metadata,
            path,
            bytes,
            report: report.clone(),
            coverage: coverage.clone(),
            rule: None,
            tab,
        });
        self.activate_free(tab);
        Ok(())
    }
    pub(in crate::desktop::ui) fn drc_tree(&mut self, ui: &mut egui::Ui) {
        let mut open = None;
        for (i, file) in self.diagnostics.board.files.iter().enumerate() {
            let link = ui
                .link(format!(
                    "DRC Report · revision {}",
                    file.report.revision.sequence
                ))
                .on_hover_text(file.path.display().to_string());
            if link.clicked() {
                open = Some(i);
            }
            link.context_menu(|ui| {
                if ui.button("Remove From Project…").clicked() {
                    self.diagnostics.board.remove = Some(i);
                    ui.close();
                }
            });
        }
        if let Some(i) = open {
            let file = &mut self.diagnostics.board.files[i];
            match current_file(file).and_then(|_| {
                if let Some(id) = self.free.existing(&file.path) {
                    Ok(id)
                } else {
                    Ok(self
                        .free
                        .detached(free::Snapshot::read_reserved(&file.path, None)?))
                }
            }) {
                Ok(id) => {
                    file.tab = id;
                    self.activate_free(id);
                }
                Err(e) => self.status = e.to_string(),
            }
        }
    }
    pub(in crate::desktop::ui) fn remove_report(&mut self, ctx: &egui::Context) {
        let Some(i) = self.diagnostics.board.remove else {
            return;
        };
        let file = &self.diagnostics.board.files[i];
        let mut remove = false;
        let mut delete = false;
        let modal = surface::dialog(ctx, "remove_drc").show(ctx, |ui| {
            ui.heading("Remove From Project");
            ui.label(file.path.display().to_string());
            remove = ui.button("Remove · Keep File").clicked();
            delete = ui.button("Delete from Disk").clicked();
            if ui.button("Cancel").clicked() {
                ui.close();
            }
        });
        if remove || delete || modal.should_close() {
            self.diagnostics.board.remove = None;
        }
        if delete
            && let Err(e) = current_file(file).and_then(|_| {
                std::fs::remove_file(&file.path)?;
                Ok(())
            })
        {
            self.open_feedback(format!("Cannot delete · {e}"));
            return;
        }
        if remove || delete {
            let file = self.diagnostics.board.files.remove(i);
            self.remove_free(file.tab);
            self.status = if delete {
                "Deleted DRC report"
            } else {
                "Removed DRC report · file retained"
            }
            .into();
        }
    }
    pub(in crate::desktop::ui) fn drc_report_tab(&mut self, ui: &mut egui::Ui, id: Id) -> bool {
        let Some((i, file)) = self
            .diagnostics
            .board
            .files
            .iter_mut()
            .enumerate()
            .find(|(_, f)| f.tab == id)
        else {
            return false;
        };
        let report = &file.report;
        let mut jump = None;
        let mut messages = false;
        ui.heading("Design Rule Verification Report");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Remove From Project…").clicked() {
                self.diagnostics.board.remove = Some(i);
            }
            messages = ui.button("Latest DRC Messages").clicked();
            if ui.button("All Findings").clicked() {
                file.rule = None;
            }
            ui.label(format!(
                "Revision {} · {} · {} active warnings",
                report.revision.sequence,
                report.totals(),
                report
                    .findings
                    .iter()
                    .filter(|f| f.severity == Severity::Warning
                        && !report.review.applied.contains_key(&finding_key(f)))
                    .count()
            ));
        });
        let fresh =
            current_file(file).is_ok() && report.current(self.revision, self.state.as_ref());
        if !fresh {
            ui.colored_label(
                Color32::ORANGE,
                "Stale report · run Design Rule Check again to navigate",
            );
        }
        ui.label(file.coverage.label());
        let stored = &report.review.applied;
        ui.columns(2, |columns| {
            egui::ScrollArea::vertical()
                .id_salt("checks")
                .show(&mut columns[0], |ui| {
                    for note in &file.coverage.notes {
                        ui.small(note);
                    }
                    if let Some(policy) = &file.coverage.policy {
                        for bound in policy["effective_bounds"].as_array().into_iter().flatten() {
                            ui.small(bound.as_str().unwrap_or_default());
                        }
                        ui.collapsing("Batch policy and rules", |ui| {
                            ui.monospace(serde_json::to_string_pretty(policy).unwrap_or_default());
                        });
                    }
                    if let Some(issues) = &file.coverage.health {
                        ui.strong(format!("PCB Health Issues ({})", issues.len()));
                        for issue in issues {
                            ui.label(&issue.label);
                        }
                        ui.separator();
                    }
                    for &(rule, state) in &file.coverage.checks {
                        let rows = report.findings.iter().filter(|f| key(f) == rule);
                        let count = rows.clone().count();
                        let waived = rows
                            .filter(|f| stored.contains_key(&finding_key(f)))
                            .count();
                        let counts = if waived == 0 {
                            count.to_string()
                        } else {
                            format!("{} active · {waived} waived", count - waived)
                        };
                        if ui
                            .selectable_label(
                                file.rule.as_deref() == Some(rule),
                                format!("{} · {state} · {counts}", name(rule)),
                            )
                            .clicked()
                        {
                            file.rule = Some(rule.into());
                        }
                    }
                });
            egui::ScrollArea::vertical()
                .id_salt(("issues", &file.rule))
                .show(&mut columns[1], |ui| {
                    for f in report
                        .findings
                        .iter()
                        .filter(|f| file.rule.as_ref().is_none_or(|r| r == key(f)))
                    {
                        ui.add_enabled_ui(fresh, |ui| {
                            if ui
                                .link(format!(
                                    "{:?} · {} · {}",
                                    f.severity, f.rule_id, f.explanation
                                ))
                                .clicked()
                            {
                                jump = Some((f.clone(), None));
                            }
                            measurements(ui, f);
                            if let Some(reason) = stored.get(&finding_key(f)) {
                                ui.label(format!("Waived · {reason}"));
                                ui.label(attribution(file.metadata.get(&finding_key(f))));
                            }
                            for &id in &f.object_ids {
                                if let Some(label) = file.labels.get(&id)
                                    && ui.link(label).on_hover_text(id.to_string()).clicked()
                                {
                                    jump = Some((f.clone(), Some(id)));
                                }
                            }
                            ui.separator();
                        });
                    }
                });
        });
        if messages {
            self.select_tab(Tab::Pcb);
            self.diagnostics.history.active = false;
            self.diagnostics.active = Check::Drc;
            self.diagnostics.eco_active = false;
            self.reveal(PanelTab::Messages);
        }
        if let Some((f, target)) = jump {
            self.locate_finding(Check::Drc, &f, target);
        }
        true
    }
}

impl DesktopApp {
    fn panel_report(&self) -> Option<&Report> {
        let b = &self.diagnostics.board;
        if b.show_online {
            return b.online.as_ref();
        }
        self.diagnostics.reports[1]
            .as_ref()
            .filter(|_| b.coverage.markers)
    }
    pub(in crate::desktop::ui) fn edit_check(&mut self, id: &str, finding: Option<&Finding>) {
        if let Some(f) = finding {
            if let Some(owner) = &f.width_owner {
                if let Some(row) = self.state.as_ref().and_then(|s| {
                    s.pcb
                        .board
                        .routing
                        .rules
                        .iter()
                        .position(|r| r.id == Some(owner.row) && r.set == owner.set)
                }) {
                    self.edit_report_owner(0, row);
                }
                return;
            }
            if f.explanation.contains(" · Profile · ") {
                self.edit_report_owner(2, 0);
                return;
            }
            if let Some((_, tail)) = f.explanation.split_once(" · Rule #")
                && let Some(index) = tail
                    .split_whitespace()
                    .next()
                    .and_then(|n| n.parse::<usize>().ok())
            {
                let row = index.saturating_sub(1);
                if id == "DRC_CLEARANCE"
                    && let Some(s) = &self.state
                    && let [a, b] = f.object_ids.as_slice()
                    && let Some(key) = eda_engine::checks::physical::pair_limits(s, *a, *b)
                        .iter()
                        .filter(|p| Some(p.required) == f.required)
                        .find_map(|p| p.matrix.filter(|(i, _)| *i == row).map(|(_, key)| key))
                {
                    self.open_report_rule(0, row, Some(key));
                } else {
                    self.edit_report_owner(0, row);
                }
                return;
            }
        }
        match id {
            "DRC_UNCONNECTED_PIN" | "DRC_ACUTE_ANGLE" | "DRC_SMD_TO_PLANE" => {
                return self.edit_report_owner(6, 0);
            }
            "DRC_ROUTING_PLAN" => return self.edit_report_owner(5, 0),
            "DRC_PLACEMENT" => {
                let hit = finding.and_then(|f| f.object_ids.first().map(|&id| (id, 0)));
                return self.open_layout(layout_tools::Mode::Rooms, hit);
            }
            "DRC_BOARD_EDGE" | "DRC_OUTSIDE_BOARD" => {
                let Some(state) = &self.state else {
                    return;
                };
                if self.flow.dirty(0) || self.flow.dirty(1) || self.show_constraints {
                    self.status =
                        "Finish or discard pending rule edits before opening the reported rule."
                            .into();
                    return;
                }
                let value = state
                    .manifest
                    .constraints
                    .iter()
                    .find(|c| c.rule_id == "DRC_BOARD_EDGE" && c.scope_kind == "project")
                    .and_then(|c| {
                        eda_model::units::parse_length(
                            &c.value,
                            if c.unit == "mm" {
                                Unit::Millimeter
                            } else {
                                Unit::Mil
                            },
                        )
                        .ok()
                    })
                    .unwrap_or_else(|| eda_engine::checks::constraints(state).board_edge_clearance);
                self.constraint_value = selection::width_mm(value);
                self.constraint_net = None;
                self.constraint_rule = "DRC_BOARD_EDGE".into();
                self.physical_ui.tab = 4;
                return self.open_electrical_rules();
            }
            "DRC_UNROUTED" | "DRC_INCOMPLETE_CONNECTION" => return self.edit_report_owner(10, 0),
            _ => {}
        }
        if id.starts_with("TESTPOINT_")
            && let Some(s) = &self.state
        {
            let stage = if id.contains("_ASSY_") {
                Stage::Assembly
            } else {
                Stage::Fabrication
            };
            let net = finding.and_then(|f| usage_net(s, stage, f));
            self.testpoints.rules = Some(probe_rules::Draft::new(s, stage, net));
            self.open_probe_requirements();
        } else {
            if matches!(
                id,
                "DRC_MIN_HOLE_SIZE"
                    | "DRC_MAX_HOLE_SIZE"
                    | "DRC_HOLE_CLEARANCE"
                    | "DRC_ANNULAR_RING"
                    | "DRC_MASK_SLIVER"
                    | "DRC_SILK_MASK"
                    | "DRC_SILK_CLEARANCE"
                    | "DRC_SILK_TEXT_WIDTH"
                    | "DRC_DRILL_COPPER"
            ) {
                self.open_electrical_rules();
                return;
            }
            let tab = match id {
                "DRC_CLEARANCE" => 9,
                "DRC_TRACK_WIDTH" | "DRC_TRACK_WIDTH_MAX" | "DRC_ROUTING_VIA_STYLE" => 8,
                "DRC_PROCESS_OPENING" | "DRC_PASTE_BRIDGE" => 6,
                _ => 0,
            };
            self.open_physical_tab(tab);
        }
    }
    pub(in crate::desktop::ui) fn violations_panel(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.state.as_ref().filter(|s| !s.pcb.id.is_nil()) else {
            ui.label("Add a PCB to check design rules.");
            return;
        };
        let metadata = reporting::waiver_metadata(&s.manifest);
        let d = &mut self.diagnostics;
        let b = &mut d.board;
        let mut run = None;
        let mut edit = None;
        if ui.button("Run Design Rule Check").clicked() {
            run = Some(None);
        }
        if b.settings.master && !b.settings.online.is_empty() {
            let old = b.show_online;
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut b.show_online, false, "Batch");
                ui.selectable_value(&mut b.show_online, true, "Online · supported only");
            });
            if old != b.show_online {
                b.highlight = None;
                b.details = None;
                d.marker = None;
            }
        }
        b.notice(ui);
        if b.coverage.partial
            && let Some((full, c)) = &b.full
            && ui
                .button(format!("Previous batch · rev {}", full.revision.sequence))
                .clicked()
        {
            d.reports[1] = Some(full.clone());
            b.coverage = c.clone();
            b.show_online = false;
        }
        if b.class.is_empty() {
            b.class = "All";
        }
        b.sync_phase(&s.pcb.board.routing);
        if !s.pcb.board.routing.sets.is_empty() {
            let phase = |phase: Option<Option<Id>>| match phase {
                None => "All".to_string(),
                Some(None) => "Ordinary".to_string(),
                Some(Some(id)) => format!(
                    "Force Checked {}",
                    eda_engine::rule_sets::owner(&s.pcb.board.routing, Some(id))
                ),
            };
            egui::ComboBox::from_label("Pass")
                .selected_text(phase(b.phase))
                .show_ui(ui, |ui| {
                    for v in [None, Some(None)].into_iter().chain(
                        s.pcb
                            .board
                            .routing
                            .sets
                            .iter()
                            .filter(|set| set.force)
                            .map(|set| Some(Some(set.id))),
                    ) {
                        ui.selectable_value(&mut b.phase, v, phase(v));
                    }
                });
        } else {
            b.phase = None;
        }
        let visible = |f: &Finding| {
            b.phase.is_none_or(|id| {
                f.width_owner
                    .as_ref()
                    .filter(|o| o.forced)
                    .and_then(|o| o.set)
                    == id
            })
        };
        egui::ComboBox::from_label("Rule Class")
            .selected_text(b.class)
            .show_ui(ui, |ui| {
                for c in CLASSES {
                    let row = ui.selectable_value(&mut b.class, c, c);
                    if row.changed() {
                        b.rule = None;
                    }
                    row.context_menu(|ui| {
                        if ui.button("Run DRC Class").clicked() {
                            run = Some(Some(
                                rules()
                                    .filter(|r| c == "All" || category(r) == c)
                                    .map(str::to_owned)
                                    .collect(),
                            ));
                            ui.close();
                        }
                    });
                }
            });
        egui::ComboBox::from_label("Rule")
            .selected_text(b.rule.as_deref().map_or("All".into(), name))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut b.rule, None, "All");
                for r in rules().filter(|r| b.class == "All" || category(r) == b.class) {
                    let row = ui.selectable_value(&mut b.rule, Some(r.into()), name(r));
                    if row.double_clicked() {
                        edit = Some(r.to_owned());
                    }
                    row.context_menu(|ui| {
                        if ui.button("Run DRC Rule").clicked() {
                            run = Some(Some(vec![r.to_owned()]));
                            ui.close();
                        }
                        if ui.button("Edit Rule").clicked() {
                            edit = Some(r.to_owned());
                            ui.close();
                        }
                    });
                }
            });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Run Class").clicked() {
                run = Some(Some(
                    rules()
                        .filter(|r| b.class == "All" || category(r) == b.class)
                        .map(str::to_owned)
                        .collect(),
                ));
            }
            if let Some(id) = &b.rule {
                if ui.button("Run Rule").clicked() {
                    run = Some(Some(vec![id.clone()]));
                }
                if ui.button("Edit Rule").clicked() {
                    edit = Some(id.clone());
                }
            }
        });
        if let Some(scope) = run {
            self.drc_batch(scope);
            return;
        }
        if let Some(id) = edit {
            self.edit_check(&id, None);
            return;
        }
        let options = b.options.get_or_insert(query_panel::Options {
            select: true,
            clear: true,
            zoom: true,
            ..Default::default()
        });
        ui.horizontal_wrapped(|ui| {
            options.display.controls(ui, true);
            ui.checkbox(&mut options.select, "Select");
            ui.checkbox(&mut options.zoom, "Zoom");
            ui.checkbox(&mut options.clear, "Clear Existing");
        });
        let options = *options;
        let (mut apply, mut clear, mut magnify) = (false, false, false);
        ui.horizontal_wrapped(|ui| {
            apply = ui.button("Apply").clicked();
            clear = ui.button("Clear").clicked();
            magnify = ui.button("Magnify").clicked();
        });
        if clear {
            b.highlight = None;
            d.marker = None;
            self.select_tab(Tab::Pcb);
            self.clear_filter();
            self.selection.replace(None);
            return;
        }
        hide_waived(ui, &mut d.show_waived);
        let Some(report) = (if b.show_online {
            b.online.as_mut()
        } else {
            d.reports[1].as_mut().filter(|_| b.coverage.markers)
        }) else {
            if !b.show_online {
                ui.label("Run DRC with Create Violations on.");
            }
            return;
        };
        let fresh = report.current(self.revision, Some(s));
        let stored = &report.review.applied;
        if !fresh {
            ui.colored_label(Color32::ORANGE, "Stale · rerun to inspect");
        }
        let mut groups = [BTreeMap::new(), BTreeMap::new()];
        for (i, f) in report.findings.iter().enumerate() {
            let id = key(f);
            if !visible(f)
                || b.class != "All" && category(id) != b.class
                || b.rule.as_ref().is_some_and(|r| r != id)
            {
                continue;
            }
            groups[usize::from(stored.contains_key(&finding_key(f)))]
                .entry(id)
                .or_insert_with(Vec::new)
                .push((i, f));
        }
        ui.label(format!(
            "{} · r{}",
            report.totals(),
            report.revision.sequence
        ));
        let mut ids = vec![];
        let mut revoke = None;
        let mut focus = None;
        let mut selected = report.selected;
        // A previous row above the click can still have its details laid out
        // this frame. Reveal once after that extra height has gone away.
        let reveal = std::mem::take(&mut b.reveal_selection);
        for (section, group) in groups.into_iter().enumerate() {
            let count = group.values().map(Vec::len).sum::<usize>();
            if section == 1 && count == 0 {
                continue;
            }
            let title = if section == 0 {
                "Violations"
            } else {
                "Waived Violations"
            };
            if section == 1 && !d.show_waived {
                if ui.link(format!("Show {count} waived")).clicked() {
                    d.show_waived = true;
                }
                continue;
            }
            ui.strong(format!("{title} ({count})"));
            egui::ScrollArea::vertical()
                .id_salt(title)
                .animated(!reveal)
                .max_height((ui.clip_rect().height() * 0.26).max(80.))
                .show(ui, |ui| {
                    for (id, items) in group {
                        let header =
                            egui::CollapsingHeader::new(format!("{} ({})", name(id), items.len()))
                                .id_salt((section, id))
                                .default_open(true)
                                .show(ui, |ui| {
                                    for (i, f) in items {
                                        let k = finding_key(f);
                                        let reason = stored.get(&k);
                                        let label = if reason.is_some() {
                                            format!("[Waived] {}", f.explanation)
                                        } else {
                                            f.explanation.clone()
                                        };
                                        let row = ui
                                            .push_id((report.revision.sequence, i, &k), |ui| {
                                                ui.add_enabled(
                                                    fresh,
                                                    egui::Button::selectable(
                                                        selected == Some(i),
                                                        &label,
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(&label)
                                            })
                                            .inner;
                                        if reveal && report.selected == Some(i) {
                                            row.scroll_to_me(None);
                                        }
                                        if row.clicked() {
                                            b.reveal_selection = true;
                                            selected = Some(i);
                                            focus = Some(f.clone());
                                        }
                                        if row.double_clicked() {
                                            b.details = Some((report.revision, vec![f.clone()]));
                                        }
                                        if fresh {
                                            row.context_menu(|ui| {
                                                if ui
                                                    .button("Properties · Violation Details")
                                                    .clicked()
                                                {
                                                    b.details =
                                                        Some((report.revision, vec![f.clone()]));
                                                    ui.close();
                                                }
                                                if reason.is_some() {
                                                    if ui
                                                        .button("Unwaive Selected Violations")
                                                        .clicked()
                                                    {
                                                        revoke = Some(k.clone());
                                                        ui.close();
                                                    }
                                                } else if ui
                                                    .add_enabled(
                                                        !report.review.ambiguous.contains(&k),
                                                        egui::Button::new(
                                                            "Waive Selected Violations…",
                                                        ),
                                                    )
                                                    .clicked()
                                                {
                                                    d.waiver = report.draft(f);
                                                    ui.close();
                                                }
                                            });
                                        }
                                        if selected == Some(i) {
                                            if let Some(reason) = reason {
                                                ui.label(reason);
                                                if fresh {
                                                    ui.label(attribution(metadata.get(&k)));
                                                }
                                            }
                                            ui.label(&f.explanation);
                                            measurements(ui, f);
                                            for &id in &f.object_ids {
                                                ui.label(object_name(s, id));
                                            }
                                        }
                                    }
                                });
                        if header.header_response.double_clicked() {
                            edit = Some(id.to_owned());
                        }
                        header.header_response.context_menu(|ui| {
                            if ui.button("Run DRC Rule").clicked() {
                                run = Some(Some(vec![id.to_owned()]));
                                ui.close();
                            }
                            if ui.button("Edit Rule").clicked() {
                                edit = Some(id.to_owned());
                                ui.close();
                            }
                        });
                    }
                });
        }
        report.selected = selected;
        if let Some(k) = revoke {
            self.apply_waiver(k, String::new(), false, String::new());
            return;
        }
        if let Some(id) = edit {
            self.edit_check(&id, None);
            return;
        }
        if let Some(scope) = run {
            self.drc_batch(scope);
            return;
        }
        if !fresh {
            return;
        }
        if apply || magnify {
            for (i, f) in report.findings.iter().enumerate() {
                if visible(f)
                    && (b.class == "All" || category(key(f)) == b.class)
                    && b.rule.as_ref().is_none_or(|r| r == key(f))
                    && (d.show_waived || !stored.contains_key(&finding_key(f)))
                    && (!magnify || report.selected == Some(i))
                {
                    ids.extend(&f.object_ids);
                    if magnify {
                        focus = Some(f.clone());
                    }
                }
            }
        }
        if let Some(f) = focus {
            ids = f.object_ids.clone();
            b.highlight = Some((report.revision, vec![f.clone()]));
            if options.zoom || magnify {
                let old = self.selection.ids.clone();
                self.locate_finding(Check::Drc, &f, None);
                if !options.select || !options.clear {
                    self.selection.ids = old;
                }
            } else if let Some(layer) = finding_layer(s, &f, None) {
                self.show_finding_layer(layer);
            }
        }
        if !ids.is_empty() {
            self.select_tab(Tab::Pcb);
            if self.tab != Tab::Pcb || self.flow.editing() {
                return;
            }
            if !options.clear
                && let Some(previous) = self.documents.filters.get(&Tab::Pcb)
            {
                ids.extend(&previous.ids);
            }
            ids.sort_unstable();
            ids.dedup();
            self.apply_results(
                ids,
                query_panel::Options {
                    zoom: options.zoom || magnify,
                    ..options
                },
                None,
                None,
            );
        }
    }
}
// Usage deficits include the net ID. A prohibited contact identifies the
// offending pad or via instead. Resolve against the applied scope in both cases.
fn usage_net(s: &ProjectState, stage: Stage, f: &Finding) -> Option<Id> {
    if key(f) != stage.usage_key() {
        return None;
    }
    let net = f.object_ids.iter().find_map(|&id| {
        if s.pcb.nets.iter().any(|n| n.id == id) {
            return Some(id);
        }
        s.pcb
            .pads
            .iter()
            .find(|p| p.id == id)
            .and_then(|p| p.net_id)
            .or_else(|| s.pcb.vias.iter().find(|v| v.id == id).map(|v| v.net_id))
    })?;
    eda_engine::probe_rules::specified(&s.pcb.applied_constraints, stage, net).map(|_| net)
}
pub(super) fn measurements(ui: &mut egui::Ui, f: &Finding) {
    if f.width_owner.is_some()
        && let Some(pos) = f.position
    {
        ui.label(format!(
            "Location ({}, {}) mm",
            selection::width_mm(pos.x),
            selection::width_mm(pos.y)
        ));
    }
    if let Some([m, r]) = f.dimensions_pm {
        ui.label(format!(
            "Measured {} mm · required {} mm",
            m as f64 / 1e9,
            r as f64 / 1e9
        ));
    } else if let (Some(m), Some(r)) = (f.measured, f.required) {
        ui.label(format!(
            "Measured {} mm · required {} mm",
            selection::width_mm(m),
            selection::width_mm(r)
        ));
    }
}
impl DesktopApp {
    fn violation_details(&mut self, ctx: &egui::Context) {
        let Some((revision, findings)) = &self.diagnostics.board.details else {
            return;
        };
        if self.revision != Some(*revision)
            || !self
                .state
                .as_ref()
                .is_some_and(|s| findings.iter().all(|f| f.document_id == s.pcb.id))
        {
            self.diagnostics.board.details = None;
            return;
        }
        let mut open = true;
        let mut jump = None;
        let mut edit = None;
        let mut highlight = None;
        let Some(report) = self
            .panel_report()
            .filter(|r| r.current(self.revision, self.state.as_ref()))
        else {
            return;
        };
        let mut draft = None;
        let mut revoke = None;
        let metadata = self
            .state
            .as_ref()
            .map(|s| reporting::waiver_metadata(&s.manifest))
            .unwrap_or_default();
        surface::tool("Violation Details [mm]")
            .open(&mut open)
            .default_width(480.)
            .vscroll(true)
            .show(ctx, |ui| {
                for f in findings {
                    let k = finding_key(f);
                    ui.strong(name(key(f)));
                    ui.label(&f.explanation);
                    measurements(ui, f);
                    if let Some(reason) = report.review.applied.get(&k) {
                        ui.label(format!("Waived · {reason}"));
                        ui.label(attribution(metadata.get(&k)));
                        if ui.button("Revoke Waiver").clicked() {
                            revoke = Some(k);
                        }
                    } else if report.review.ambiguous.contains(&k) {
                        ui.label("Duplicate evidence · cannot waive");
                    } else if ui.button("Waive this violation…").clicked() {
                        draft = report.draft(f);
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Jump").clicked() {
                            jump = Some((f.clone(), None));
                        }
                        if ui.button("Highlight").clicked() {
                            highlight = Some((*revision, vec![f.clone()]));
                        }
                        if ui.button("Edit Rule…").clicked() {
                            edit = Some(f.clone());
                        }
                    });
                    if let Some(s) = &self.state {
                        for &id in &f.object_ids {
                            if ui
                                .add_enabled(
                                    finding_position(s, Tab::Pcb, f, id).is_some(),
                                    egui::Link::new(format!("{} · {id}", object_name(s, id))),
                                )
                                .clicked()
                            {
                                jump = Some((f.clone(), Some(id)));
                            }
                        }
                    }
                    ui.separator();
                }
            });
        if let Some(k) = revoke {
            self.apply_waiver(k, String::new(), false, String::new());
            return;
        }
        if draft.is_some() {
            self.diagnostics.waiver = draft;
        }
        if !open || edit.is_some() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.diagnostics.board.details = None;
        }
        if let Some((f, target)) = jump {
            self.locate_finding(Check::Drc, &f, target);
        }
        if let Some(f) = edit {
            self.edit_check(key(&f), Some(&f));
        }
        if highlight.is_some() {
            self.diagnostics.board.highlight = highlight;
        }
    }
    fn near_checks(&self, v: &View, pos: Pos2) -> Vec<Finding> {
        let Some(s) = &self.state else { return vec![] };
        let Some(report) = self.panel_report().filter(|r| {
            r.current(self.revision, Some(s)) && self.diagnostics.board.reset != self.revision
        }) else {
            return vec![];
        };
        let hits = self.context_candidates(s, v, pos);
        report
            .findings
            .iter()
            .filter(|f| {
                f.position.is_some_and(|p| v.screen(p).distance(pos) <= 10.)
                    || f.object_ids.iter().any(|id| {
                        hits.iter().any(|(hit, _)| hit == id)
                            || object_position(s, Tab::Pcb, *id)
                                .is_some_and(|p| v.screen(p).distance(pos) <= 8.)
                    })
            })
            .cloned()
            .collect()
    }
    pub(in crate::desktop::ui) fn reset_error_markers(&mut self) {
        let b = &mut self.diagnostics.board;
        b.reset = self.revision;
        b.highlight = None;
        b.details = None;
        self.diagnostics.marker = None;
        self.status = "Error markers reset · findings and waivers retained".into();
    }
    pub(in crate::desktop::ui) fn browse_violations(&mut self) {
        self.diagnostics.board.browse = true;
    }
    pub(in crate::desktop::ui) fn drc_cursor(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        v: &View,
    ) {
        let b = &mut self.diagnostics.board;
        if r.clicked() {
            b.highlight = None;
            b.details = None;
        }
        if !b.browse
            && let (Some(pos), Some(revision), Some(s)) =
                (r.hover_pos(), self.revision, self.state.as_ref())
        {
            b.cursor = Some((revision, s.pcb.id, v.native_at_step(pos, 1)));
        }
        if std::mem::take(&mut b.browse)
            || (!ui.ctx().egui_wants_keyboard_input()
                && ui.memory(|m| m.top_modal_layer().is_none())
                && free::exact_key(ui, egui::Key::V, |m| m.shift && !m.alt && !m.ctrl))
        {
            let target = b.cursor.filter(|(rev, id, _)| {
                Some(*rev) == self.revision && self.state.as_ref().is_some_and(|s| s.pcb.id == *id)
            });
            b.highlight = None;
            let list = target
                .map(|(_, _, p)| v.screen(p))
                .filter(|p| v.rect.contains(*p))
                .map(|p| self.near_checks(v, p))
                .unwrap_or_default();
            if list.is_empty() {
                self.status = "No current violations at cursor".into();
                self.diagnostics.board.details = None;
            } else {
                self.diagnostics.board.details = self.revision.map(|rev| (rev, list));
            }
        }
    }
    pub(in crate::desktop::ui) fn drc_context(&mut self, ui: &mut egui::Ui, v: &View) {
        let Some(at) = self.selection.wire_context else {
            return;
        };
        let hits = self.near_checks(v, at);
        if hits.is_empty() {
            return;
        }
        ui.menu_button("Violations", |ui| {
            if ui.button("Show All Violations").clicked() {
                self.diagnostics.board.details = self.revision.map(|rev| (rev, hits.clone()));
                ui.close();
            }
            for f in &hits {
                ui.menu_button(&f.explanation, |ui| {
                    if ui.button("Jump").clicked() {
                        self.locate_finding(Check::Drc, f, None);
                        ui.close();
                    }
                    if ui.button("Highlight").clicked() {
                        self.diagnostics.board.highlight =
                            self.revision.map(|rev| (rev, vec![f.clone()]));
                        ui.close();
                    }
                    if ui.button("Details").clicked() {
                        self.diagnostics.board.details =
                            self.revision.map(|rev| (rev, vec![f.clone()]));
                        ui.close();
                    }
                });
            }
        });
    }
    pub(in crate::desktop::ui) fn jump_errors(&self) -> Vec<(String, Point)> {
        let Some(s) = &self.state else { return vec![] };
        let Some(report) = self.panel_report().filter(|r| {
            r.current(self.revision, Some(s)) && self.diagnostics.board.reset != self.revision
        }) else {
            return vec![];
        };
        let mut rows = vec![];
        for f in &report.findings {
            let label = if report.review.applied.contains_key(&finding_key(f)) {
                format!("Waived · {}", f.rule_id)
            } else {
                f.rule_id.clone()
            };
            if let Some(p) = f.position {
                rows.push((label, p))
            } else {
                rows.extend(f.object_ids.iter().filter_map(|id| {
                    object_position(s, Tab::Pcb, *id).map(|p| (label.clone(), p))
                }));
            }
        }
        rows
    }
    pub(in crate::desktop::ui) fn drc_markers(&self, v: &View, p: &egui::Painter) {
        if self.tab != Tab::Pcb {
            return;
        }
        let Some(s) = &self.state else { return };
        let Some(report) = self.panel_report().filter(|r| {
            r.current(self.revision, Some(s)) && self.diagnostics.board.reset != self.revision
        }) else {
            return;
        };
        let stored = &report.review.applied;
        let draw = |f: &Finding, bright: bool| {
            let waived = !stored.is_empty() && stored.contains_key(&finding_key(f));
            let mark = |at| {
                p.circle_stroke(
                    v.screen(at),
                    if bright {
                        14.
                    } else if waived {
                        10.
                    } else {
                        6.
                    },
                    Stroke::new(
                        2.,
                        if bright {
                            Color32::YELLOW
                        } else if waived {
                            Color32::LIGHT_BLUE
                        } else {
                            Color32::LIGHT_RED
                        },
                    ),
                )
            };
            if let Some(at) = f.position {
                mark(at);
            }
            if f.position.is_none()
                || bright
                    && !matches!(
                        f.rule_id.as_str(),
                        "DRC_NET_ANTENNAE" | "DRC_INCOMPLETE_CONNECTION"
                    )
            {
                for &id in &f.object_ids {
                    if let Some(at) = object_position(s, Tab::Pcb, id) {
                        mark(at);
                    }
                }
            }
        };
        for f in &report.findings {
            draw(f, false);
        }
        if let Some((rev, hits)) = &self.diagnostics.board.highlight
            && Some(*rev) == self.revision
        {
            for f in hits {
                draw(f, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_edge_link_reloads_project_value_without_discarding_an_open_edit() -> anyhow::Result<()>
    {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.edaproj");
        let state = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/compat/0.1.0/power_io.edaproj"),
        )?;
        let hit = eda_engine::checks::drc(&state)
            .into_iter()
            .find(|f| f.rule_id == "DRC_BOARD_EDGE")
            .unwrap();
        eda_format::project_io::save_all(&path, &state)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut app = DesktopApp::new(Client::attach(&path)?, Some(host));
        app.locate_finding(Check::Drc, &hit, None);
        app.edit_check(&hit.rule_id, Some(&hit));
        assert!(app.show_constraints);
        assert_eq!(app.physical_ui.tab, 4);
        assert_eq!(app.constraint_rule, "DRC_BOARD_EDGE");
        assert_eq!(app.constraint_value, "0.25");
        app.constraint_value = "9".into();
        app.edit_check(&hit.rule_id, Some(&hit));
        assert_eq!(app.constraint_value, "9");
        app.show_constraints = false;
        app.edit_check(&hit.rule_id, Some(&hit));
        assert_eq!(app.constraint_value, "0.25");
        app.show_constraints = false;
        let s = app.state.as_mut().unwrap();
        s.manifest.constraints.push(eda_model::Constraint {
            id: Id::new_v4(),
            rule_id: "DRC_BOARD_EDGE".into(),
            scope_kind: "project".into(),
            scope_id: s.manifest.id,
            value: "10".into(),
            unit: "mil".into(),
        });
        app.edit_check(&hit.rule_id, Some(&hit));
        assert_eq!(app.constraint_value, "0.254");
        Ok(())
    }
    #[test]
    fn probe_details_target_the_applied_override() -> anyhow::Result<()> {
        use eda_engine::{probe_rules, testpoints as tp};
        let mut s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )?;
        let stage = Stage::Fabrication;
        let site = tp::sites(&s)
            .into_iter()
            .find(|r| r.name == "J2-1")
            .unwrap();
        tp::set(&mut s, site.id, stage, false, true)?;
        for (scope, count) in [(None, 0), (site.net, 0), (site.net, 2)] {
            probe_rules::set_usage(&mut s, stage, scope, Some(count))?;
            s.pcb.applied_constraints = s.manifest.constraints.clone();
            let hit = eda_engine::checks::drc(&s)
                .into_iter()
                .find(|f| key(f) == stage.usage_key())
                .unwrap();
            assert_eq!(usage_net(&s, stage, &hit), scope);
        }
        Ok(())
    }
    #[test]
    fn locate_pair_transition_keeps_via_focus_before_sorted_tracks() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.edaproj");
        let mut s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )?;
        s.pcb.vias.truncate(1);
        let via = &mut s.pcb.vias[0];
        via.id = Id::from_u128(u128::MAX);
        let track = s
            .pcb
            .tracks
            .iter()
            .find(|t| t.net_id != via.net_id && t.vertices[0] != via.position)
            .unwrap();
        s.pcb.board.signals.pairs.push(eda_model::signals::Pair {
            name: "Probe".into(),
            positive: via.net_id,
            negative: track.net_id,
            class: String::new(),
            schematic: false,
        });
        let (via_id, via_position) = (via.id, via.position);
        let finding = eda_engine::checks::drc(&s)
            .into_iter()
            .find(|f| f.rule_id == "DRC_DIFFERENTIAL_PAIR" && f.explanation.contains("via counts"))
            .unwrap();
        assert_eq!(finding.object_ids[0], via_id);
        assert!(track.id < via_id);
        eda_format::project_io::save_all(&path, &s)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut app = DesktopApp::new(Client::attach(&path)?, Some(host));
        app.locate_finding(Check::Drc, &finding, None);
        assert!(app.focused == Some((Tab::Pcb, via_position)));
        assert!(app.selection.ids.contains(&track.id));
        assert!(app.selection.ids.contains(&via_id));
        app.locate_finding(Check::Drc, &finding, Some(track.id));
        assert!(app.focused == Some((Tab::Pcb, track.vertices[0])));
        assert_eq!(app.selection.single(), Some(track.id));
        Ok(())
    }
    #[test]
    fn locate_antenna_guards_longer_records_and_leaves_manual_pick_available() -> anyhow::Result<()>
    {
        assert_eq!(category("DRC_NET_ANTENNAE"), "Manufacturing");
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.edaproj");
        let mut s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )?;
        let t = &mut s.pcb.tracks[0];
        let original = t.clone();
        let pad = t.vertices[0];
        let tip = Point::new(pad.x, pad.y - 787402);
        t.vertices.insert(0, tip);
        let f = eda_engine::checks::drc(&s)
            .into_iter()
            .find(|f| f.rule_id == "DRC_NET_ANTENNAE")
            .unwrap();
        eda_format::project_io::save_all(&path, &s)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut app = DesktopApp::new(Client::attach(&path)?, Some(host));
        app.locate_finding(Check::Drc, &f, None);
        assert_eq!(app.selection.single(), Some(original.id));
        assert!(!app.delete_routing_selection());
        assert!(app.status.contains("Un-Route"));
        assert_eq!(app.state.as_ref().unwrap().pcb.tracks, s.pcb.tracks);
        app.selection.replace(Some(original.id));
        assert!(app.selection.antenna.is_none());
        assert!(app.execute_result(Command::UnrouteConnection {
            object_id: original.id,
            position: coordinate(tip),
            layer: original.layer,
            include_locked: Some(false)
        }));
        assert_eq!(app.state.as_ref().unwrap().pcb.tracks[0], original);
        Ok(())
    }
    #[test]
    fn locate_antenna_delete_protects_off_center_contact_but_removes_separate_branch()
    -> anyhow::Result<()> {
        for shared in [true, false] {
            let dir = tempfile::tempdir()?;
            let path = dir.path().join("test.edaproj");
            let mut s = eda_format::project_io::load_project(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/power_io_routed/power_io.edaproj"),
            )?;
            let original = s.pcb.tracks.clone();
            let mut t = original[0].clone();
            if shared {
                let pad = t.vertices[1];
                t.vertices[1] = Point::new(pad.x + 800_000, pad.y + 100_000);
                s.pcb.tracks[0] = t.clone();
            } else {
                t.id = Id::new_v4();
                let p = t.vertices[0];
                t.vertices[1] = Point::new(p.x, p.y - 800_000);
                s.pcb.tracks.push(t.clone());
            }
            let mut f = eda_engine::checks::drc(&s)
                .into_iter()
                .find(|f| f.rule_id == "DRC_NET_ANTENNAE")
                .unwrap();
            // Exercise the independent connectivity guard even if the
            // diagnostic were to report the entire track as the stub.
            let [a, b] = [t.vertices[0], t.vertices[1]];
            f.measured = Some(
                (a.x.abs_diff(b.x) as f64)
                    .hypot(a.y.abs_diff(b.y) as f64)
                    .round() as i64,
            );
            eda_format::project_io::save_all(&path, &s)?;
            let host = Host::start(&path, SessionMode::Visible)?;
            let mut app = DesktopApp::new(Client::attach(&path)?, Some(host));
            app.locate_finding(Check::Drc, &f, None);
            assert_eq!(app.delete_routing_selection(), !shared);
            if shared {
                assert!(app.status.contains("reroute pad to pad"));
                assert_eq!(app.state.as_ref().unwrap().pcb.tracks, s.pcb.tracks);
            } else {
                assert_eq!(app.state.as_ref().unwrap().pcb.tracks, original);
                assert!(eda_engine::checks::drc(app.state.as_ref().unwrap()).is_empty());
            }
        }
        Ok(())
    }
    #[test]
    fn waiver_navigation_follows_visible_rows_and_keeps_snapshot() -> anyhow::Result<()> {
        use egui::{Key, Modifiers};
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.edaproj");
        let s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/compat/0.1.0/power_io.edaproj"),
        )?;
        eda_format::project_io::save_all(&path, &s)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut app = DesktopApp::new(Client::attach(&path)?, Some(host));
        app.select_tab(Tab::Pcb);
        let ctx = egui::Context::default();
        let press = |app: &mut DesktopApp, key| {
            for pressed in [true, false] {
                ctx.run_ui(
                    egui::RawInput {
                        events: vec![egui::Event::Key {
                            key,
                            pressed,
                            physical_key: None,
                            repeat: false,
                            modifiers: Modifiers::NONE,
                        }],
                        ..Default::default()
                    },
                    |ui| app.editor_frame_with_menus(ui),
                )
                .textures_delta
                .clear();
            }
        };
        for k in [Key::T, Key::D, Key::R] {
            press(&mut app, k);
        }
        app.await_batch()?;
        let before = app.panel_report().unwrap().clone();
        let hits = before.drc_order("unro", false);
        assert!(hits.len() >= 3);
        let k = finding_key(&before.findings[hits[0]]);
        app.diagnostics.board.settings.file = true;
        app.apply_waiver(k.clone(), "test".into(), true, "Ada".into());
        app.await_batch()?;
        let file = &app.diagnostics.board.files[0];
        let bytes: serde_json::Value = serde_json::from_slice(&file.bytes)?;
        assert_eq!(bytes["waived_count"], 1);
        assert_eq!(
            bytes["findings"][hits[0]]["waiver_metadata"]["author"],
            "Ada"
        );
        assert!(!before.current(app.revision, app.state.as_ref()));
        let after = app.panel_report().unwrap().clone();
        assert_eq!(after.drc_order("UnRo", true), hits);
        assert_eq!(after.drc_order("UnRo", false), hits[1..]);
        app.select_tab(Tab::Pcb);
        app.diagnostics.filter = "unro".into();
        app.diagnostics.reports[1].as_mut().unwrap().selected = Some(hits[0]);
        for (step, i) in [
            (MessageStep::Next, hits[1]),
            (MessageStep::Previous, *hits.last().unwrap()),
            (MessageStep::Next, hits[1]),
        ] {
            app.step_message(step);
            assert_eq!(app.panel_report().unwrap().selected, Some(i));
            assert!(app.diagnostics.scroll_message);
        }
        app.diagnostics.filter = "absent".into();
        app.step_message(MessageStep::Next);
        assert_eq!(app.panel_report().unwrap().selected, Some(hits[1]));
        for k in [Key::T, Key::M] {
            press(&mut app, k);
        }
        assert_eq!(app.diagnostics.board.reset, app.revision);
        assert_eq!(app.panel_report().unwrap().review.applied[&k], "test");
        app.state.as_mut().unwrap().pcb.id = Id::new_v4();
        assert!(!after.current(app.revision, app.state.as_ref()));
        app.state.as_mut().unwrap().pcb.id = s.pcb.id;
        app.diagnostics.board.settings.file = false;
        app.apply_waiver(k.clone(), String::new(), false, String::new());
        app.await_batch()?;
        assert_eq!(app.panel_report().unwrap().drc_order("unro", false), hits);
        let file = &app.diagnostics.board.files[0];
        assert_eq!(file.metadata[&k].author, "Ada");
        assert!(!file.report.current(app.revision, app.state.as_ref()));
        Ok(())
    }

    #[test]
    fn through_pad_mask_review_activates_reported_face_and_fits_default_dock() -> anyhow::Result<()>
    {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("mask.edaproj");
        let mut s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )?;
        s.pcb
            .applied_constraints
            .retain(|c| c.rule_id != "DRC_MASK_SLIVER");
        s.pcb.applied_constraints.push(eda_model::Constraint {
            id: Id::new_v4(),
            rule_id: "DRC_MASK_SLIVER".into(),
            scope_kind: "project".into(),
            scope_id: s.manifest.id,
            value: "2".into(),
            unit: "mm".into(),
        });
        eda_format::project_io::save_all(&path, &s)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut app = DesktopApp::new(Client::attach(&path)?, Some(host));
        app.select_tab(Tab::Pcb);
        app.try_batch(None)?;
        let raw = &app.panel_report().unwrap().findings;
        let bottom = raw
            .iter()
            .find(|f| {
                f.rule_id == "DRC_MASK_SLIVER"
                    && f.explanation.starts_with("bottom ")
                    && f.object_ids.iter().all(|&id| {
                        eda_model::pcb::DropPad::capture(&s, id).is_some_and(|p| p.layers & 3 == 3)
                    })
            })
            .unwrap()
            .clone();
        let top = raw
            .iter()
            .find(|f| {
                f.rule_id == bottom.rule_id
                    && f.explanation.starts_with("top ")
                    && f.object_ids == bottom.object_ids
            })
            .unwrap()
            .clone();
        assert_ne!(finding_key(&bottom), finding_key(&top));
        let mut plain = bottom.clone();
        plain.rule_id = "DRC_CLEARANCE".into();
        assert_eq!(finding_layer(&s, &plain, None), None);
        for target in [None, Some(bottom.object_ids[0])] {
            app.locate_finding(Check::Drc, &bottom, target);
            assert_eq!(app.layer, Layer::BottomCopper);
            app.locate_finding(Check::Drc, &top, target);
            assert_eq!(app.layer, Layer::TopCopper);
        }
        app.apply_waiver(finding_key(&top), "review".into(), true, String::new());
        app.await_batch()?;
        app.diagnostics.filter = "bottom solder mask".into();
        app.step_message(MessageStep::Next);
        assert_eq!(app.layer, Layer::BottomCopper);
        let report = app.panel_report().unwrap();
        let f = &report.findings[report.selected.unwrap()];
        let primitive = object_name(&s, f.object_ids[0]);
        for width in [836., 1276.] {
            let ctx = egui::Context::default();
            surface::install(&ctx);
            for frame in 0..4 {
                let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 103.));
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(bounds),
                        ..Default::default()
                    },
                    |ui| {
                        egui::ScrollArea::both()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_max_width(bounds.width());
                                ui.set_max_height(bounds.height());
                                app.messages_panel(ui);
                            });
                    },
                );
                out.textures_delta.clear();
                if frame == 3 {
                    for label in [
                        "Saved waivers",
                        "Error   DRC_MASK_SLIVER",
                        "Waive Violation",
                        "Edit Rule",
                        "Locate violation",
                        &primitive,
                    ] {
                        assert!(
                            out.shapes.iter().any(|item| {
                                let egui::Shape::Text(t) = &item.shape else {
                                    return false;
                                };
                                let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                                t.galley.text().starts_with(label)
                                    && item
                                        .clip_rect
                                        .intersect(bounds)
                                        .expand(1.)
                                        .contains_rect(rect)
                            }),
                            "{label} clipped at {width}"
                        );
                    }
                }
            }
        }
        Ok(())
    }
    #[test]
    fn selecting_after_scrolling_reveals_reflowed_row_only_once() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("review.edaproj");
        let state = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/compat/0.1.0/power_io.edaproj"),
        )?;
        eda_format::project_io::save_all(&path, &state)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut app = DesktopApp::new(Client::attach(&path)?, Some(host));
        app.select_tab(Tab::Pcb);
        app.try_batch(None)?;
        // Two rows with more than a viewport of detail each. Selecting the second
        // removes the first row's details on the following layout pass.
        let report = app.diagnostics.reports[1].as_mut().unwrap();
        let mut hit = report.findings[0].clone();
        hit.object_ids = state.pcb.pads.iter().take(16).map(|pad| pad.id).collect();
        report.findings = vec![hit.clone(), hit];
        report.findings[0].explanation = "First".into();
        report.findings[1].explanation = "Later".into();
        report.selected = Some(0);
        let ctx = egui::Context::default();
        surface::install(&ctx);
        let frame = |app: &mut DesktopApp, label: &str, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(300., 600.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.violations_panel(ui);
                },
            );
            out.textures_delta.clear();
            out.shapes.iter().find_map(|item| {
                let egui::Shape::Text(t) = &item.shape else {
                    return None;
                };
                let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                (t.galley.text() == label && item.clip_rect.expand(1.).contains_rect(rect))
                    .then(|| rect.center())
            })
        };
        let scroll = |app: &mut DesktopApp, pos| {
            frame(
                app,
                "Later",
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: egui::vec2(0., -25.),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers: Default::default(),
                    },
                ],
            );
            for _ in 0..40 {
                frame(app, "Later", vec![]);
            }
        };
        frame(&mut app, "First", vec![]);
        let first = frame(&mut app, "First", vec![]).unwrap();
        scroll(&mut app, first);
        let pos = frame(&mut app, "Later", vec![]).unwrap();
        for pressed in [true, false] {
            frame(
                &mut app,
                "Later",
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
        assert_eq!(app.panel_report().unwrap().selected, Some(1));
        frame(&mut app, "Later", vec![]);
        let later = frame(&mut app, "Later", vec![]).unwrap();
        scroll(&mut app, later);
        assert!(frame(&mut app, "Later", vec![]).is_none());
        Ok(())
    }
    #[test]
    fn checker_pages_render_in_compact_and_standard_dialogs() {
        let mut s = eda_engine::fixture::power_io();
        s.pcb.board.routing.sets.push(eda_model::routing::RuleSet {
            id: Id::new_v4(),
            name: "Fab".into(),
            force: true,
            disabled: true,
        });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("checker.edaproj");
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.refresh();
        app.select_tab(Tab::Pcb);
        app.drc_dialog = true;
        for size in [Vec2::new(900., 600.), Vec2::new(1280., 800.)] {
            let ctx = egui::Context::default();
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            for (page, expected) in ["Create Report File", "Force Batch Check", "Batch"]
                .into_iter()
                .enumerate()
            {
                let mut draft = Settings::load(&s.pcb.board.routing);
                draft.page = page;
                app.diagnostics.board.draft = Some(draft);
                app.diagnostics.board.draft_revision = app.revision;
                let mut text = Vec::new();
                for _ in 0..3 {
                    let mut out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |ui| app.drc_windows(ui.ctx()),
                    );
                    out.textures_delta.clear();
                    text = out
                        .shapes
                        .into_iter()
                        .filter_map(|item| match item.shape {
                            egui::Shape::Text(t)
                                if screen.contains(t.pos) && item.clip_rect.contains(t.pos) =>
                            {
                                Some(t.galley.text().to_string())
                            }
                            _ => None,
                        })
                        .collect();
                }
                for label in [
                    "Report Options",
                    "Run Design Rule Check",
                    "OK",
                    "Cancel",
                    expected,
                ] {
                    assert!(
                        text.iter().any(|l| l == label),
                        "{size:?} missing {label} · {text:?}"
                    );
                }
            }
        }
    }
    #[test]
    fn removed_force_resets_pass_even_with_another_set() {
        let mut p = Policy::default();
        for name in ["First", "Second"] {
            p.sets.push(eda_model::routing::RuleSet {
                id: Id::new_v4(),
                name: name.into(),
                disabled: false,
                force: true,
            });
        }
        let phase = Some(Some(p.sets[0].id));
        let mut b = BoardReview {
            phase,
            ..Default::default()
        };
        b.sync_phase(&p);
        assert_eq!(b.phase, phase);
        p.sets[0].force = false;
        b.sync_phase(&p);
        assert_eq!(b.phase, None);
        b.phase = phase;
        p.sets.remove(0);
        b.sync_phase(&p);
        assert_eq!(b.phase, None);
    }
    #[test]
    fn passing_force_evidence_matches_assigned_drc_report() -> anyhow::Result<()> {
        use eda_engine::release::{self, Config, DataSet};
        use eda_model::{
            Microns,
            routing::{Rule, RuleSet},
        };
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("design.edaproj");
        let mut s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )?;
        let set = Id::new_v4();
        let policy = &mut s.pcb.board.routing;
        policy.checker.file = true;
        policy.sets.push(RuleSet {
            id: set,
            name: "Fab".into(),
            disabled: false,
            force: true,
        });
        policy.rules = vec![Rule {
            id: Some(Id::new_v4()),
            name: "Floor".into(),
            set: Some(set),
            width: Some([Some(Microns::whole(100)), None, None]),
            ..Default::default()
        }];
        eda_format::project_io::save_all(&path, &s)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut a = DesktopApp::new(Client::attach(&path)?, Some(host));
        a.diagnostics.board.settings = Settings::load(&s.pcb.board.routing);
        a.try_batch(None)?;
        let file = &a.diagnostics.board.files[0];
        let saved: serde_json::Value = serde_json::from_slice(&file.bytes)?;
        assert!(saved["rule_sets"].is_array());
        assert_eq!(saved["policy"]["forced_rows"]["0"][0], "DRC_TRACK_WIDTH");
        assert!(
            saved["policy"]["effective_bounds"][0]
                .as_str()
                .unwrap()
                .contains("Floor · minimum 0.1 mm")
        );
        let config = Config {
            destination: dir.path().join("out"),
            zip: false,
            sources: "Sources".into(),
            sets: vec![DataSet {
                kind: release::Kind::Fabrication,
                variant: None,
                child: "Fab".into(),
                jobs: vec![s.output_job.id],
            }],
        };
        let prepared = release::prepare(&s, &path, a.revision.unwrap(), config, false, |_| Ok(()))?;
        let check = &prepared.report().inventory["checks"][1];
        assert_eq!(check["status"], "passed");
        assert_eq!(check["policy"], saved["policy"]);
        Ok(())
    }
    #[test]
    fn original_batch_catalog_keeps_all_checks() {
        assert!(
            rules().eq(reporting::DRC_RULES
                .iter()
                .copied()
                .filter(|r| reporting::drc_control(r) == *r && !r.starts_with("DRC_TESTPOINT_"))
                .chain([
                    Stage::Fabrication.style_key(),
                    Stage::Fabrication.usage_key(),
                    Stage::Assembly.style_key(),
                    Stage::Assembly.usage_key(),
                ]))
        );
        assert_eq!(rules().filter(|r| *r == "DRC_UNROUTED").count(), 1);
        assert!(!rules().any(|r| r == "DRC_INCOMPLETE_CONNECTION"));
        assert!(!online_supported(reporting::drc_control(
            "DRC_INCOMPLETE_CONNECTION"
        )));
        for (id, class) in [
            ("DRC_UNROUTED", "Electrical"),
            ("DRC_UNCONNECTED_PIN", "Electrical"),
            ("DRC_BOARD_EDGE", "Manufacturing"),
            ("DRC_ACUTE_ANGLE", "Manufacturing"),
            ("DRC_SMD_TO_PLANE", "SMT"),
            ("DRC_PLACEMENT", "Placement"),
        ] {
            assert!(rules().any(|r| r == id));
            assert!(CLASSES.contains(&class));
            assert_eq!(category(id), class);
        }
        for id in [
            "CLEARANCE",
            "TRACK_WIDTH",
            "TRACK_WIDTH_MAX",
            "DRILL_COPPER",
            "BOARD_EDGE",
            "OUTSIDE_BOARD",
            "UNROUTED",
            "ANNULAR_RING",
            "MIN_HOLE_SIZE",
            "MAX_HOLE_SIZE",
            "HOLE_CLEARANCE",
            "SILK_MASK",
            "SILK_CLEARANCE",
            "SILK_TEXT_WIDTH",
            "MASK_SLIVER",
            "TESTPOINT_ACCESS",
            "TESTPOINT_USAGE",
            "FOOTPRINT_KEEPOUT",
            "PASTE_BRIDGE",
            "PROCESS_OPENING",
        ] {
            let rule = format!("DRC_{id}");
            assert!(reporting::DRC_RULES.contains(&rule.as_str()));
            if !id.starts_with("TESTPOINT") {
                assert!(rules().any(|r| r == rule));
            }
        }
        assert_eq!(rules().filter(|id| category(id) == "Testpoint").count(), 4);
    }
    #[test]
    fn scoped_and_capped_drc_leave_full_snapshot_and_engine_unchanged() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.edaproj");
        let mut s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )?;
        for v in &mut s.pcb.vias {
            v.tented[0] = true;
            v.testpoints[0] = true;
            v.testpoints[2] = true;
        }
        eda_format::project_io::save_all(&path, &s)?;
        let host = Host::start(&path, SessionMode::Visible)?;
        let mut a = DesktopApp::new(Client::attach(&path)?, Some(host));
        let count = eda_engine::checks::drc(&s).len();
        assert!(count >= 16);
        a.diagnostics.board.settings.file = true;
        a.try_batch(None)?;
        assert_eq!(a.panel_report().unwrap().findings.len(), count);
        let file = &a.diagnostics.board.files[0];
        current_file(file)?;
        assert_eq!(a.free.active, Some(file.tab));
        let first = &file.report.findings[0];
        let k = finding_key(first);
        assert!(file.labels.contains_key(&first.object_ids[0]));
        let saved: serde_json::Value = serde_json::from_slice(&file.bytes)?;
        assert!(saved["findings"][0]["waiver"].is_null());
        assert_eq!(
            saved["object_labels"][first.object_ids[0].to_string()],
            file.labels[&first.object_ids[0]]
        );
        std::fs::write(&file.path, b"unrelated")?;
        assert!(current_file(file).is_err());
        assert!(a.execute_result(Command::SetDrcWaiver {
            author: String::new(),
            key: k.clone(),
            reason: "Review".into(),
            enabled: true
        }));
        assert!(waivers(&a.state.as_ref().unwrap().manifest).contains_key(&k));
        assert!(
            !a.diagnostics.board.files[0]
                .report
                .review
                .applied
                .contains_key(&k)
        );
        a.try_batch(Some(vec![Stage::Assembly.style_key().into()]))?;
        let hits = &a.panel_report().unwrap().findings;
        assert_eq!(hits.len(), s.pcb.vias.len());
        assert!(hits.iter().all(|f| key(f) == Stage::Assembly.style_key()));
        let opts = &mut a.diagnostics.board.settings;
        opts.file = false;
        opts.cap = 1;
        opts.no_markers = true;
        a.try_batch(None)?;
        assert!(a.panel_report().is_none());
        assert_eq!(a.diagnostics.reports[1].as_ref().unwrap().findings.len(), 1);
        assert_eq!(a.diagnostics.board.coverage.truncated, count - 1);
        assert_eq!(
            a.diagnostics.board.full.as_ref().unwrap().0.findings.len(),
            count
        );
        assert_eq!(
            eda_engine::checks::drc(a.state.as_ref().unwrap()).len(),
            count
        );
        Ok(())
    }
}
