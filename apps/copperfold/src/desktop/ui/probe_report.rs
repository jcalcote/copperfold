use super::*;
use crate::desktop::surface;
use anyhow::Context as _;
use eda_engine::testpoints::{ReportRow, Stage, report_csv_from, report_rows};
use std::io::Write;

pub(super) struct Report {
    stage: Stage,
    generator: eda_model::outputs::Generator,
    job: Option<(ProjectRevision, Id)>,
    key: String,
    options: eda_model::outputs::Report,
    filter: String,

    invalid: bool,
    cache: Option<(ProjectRevision, Vec<ReportRow>)>,
}
impl DesktopApp {
    pub(super) fn open_probe_report(&mut self, stage: Stage, job: bool) {
        use eda_model::outputs::Generator as G;
        let (Some(s), Some(revision)) = (&self.state, self.revision) else {
            return;
        };
        let generator = if stage == Stage::Fabrication {
            G::FabTests
        } else {
            G::AssemblyTests
        };
        let key = format!(
            "{generator:?}-{}",
            eda_engine::export::direct_settings_name(
                s.manifest.id,
                &self.client.record.manifest_path
            )
        );
        let options = if job {
            self.tab
                .job_id()
                .and_then(|id| s.job(id))
                .and_then(|j| j.report(generator))
        } else {
            self.preferences.probe_reports.get(&key)
        }
        .cloned()
        .unwrap_or_default();
        self.probe_report = Some(Report {
            stage,
            generator,
            job: job.then_some((revision, self.tab.job_id().unwrap_or_default())),
            key,
            options,
            filter: String::new(),
            invalid: false,
            cache: None,
        });
    }
    pub(super) fn probe_report_window(&mut self, ctx: &egui::Context) {
        let Some(mut report) = self.probe_report.take() else {
            return;
        };
        let (Some(s), Some(revision)) = (&self.state, self.revision) else {
            return;
        };
        if report
            .cache
            .as_ref()
            .is_none_or(|(last, _)| *last != revision)
        {
            report.cache = Some((revision, report_rows(s, report.stage)));
        }
        let rows = &report.cache.as_ref().unwrap().1;
        if report
            .job
            .is_some_and(|(rev, id)| rev != revision || self.tab.job_id() != Some(id))
        {
            self.status = "Project changed. Reopen OutJob settings.".into();
            return;
        }
        let mut apply = false;
        let mut cancel = false;
        let mut open = true;
        let mut locate = None;
        surface::tool(format!("{:?} Test Point Report", report.stage))
            .open(&mut open)
            .default_width(520.)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    apply = ui.button("OK").clicked();
                    cancel = ui.button("Cancel").clicked();
                    ui.label(if report.job.is_some() {
                        "OutJob · usable sites only"
                    } else {
                        "Direct · OK remembers settings"
                    });
                });
                ui.horizontal(|ui| {
                    ui.label("Net or site");
                    ui.text_edit_singleline(&mut report.filter);
                    ui.checkbox(&mut report.invalid, "Illegal only");
                });
                ui.horizontal_wrapped(|ui| {
                    for (value, name) in [
                        (None, "Both faces"),
                        (Some(false), "Top"),
                        (Some(true), "Bottom"),
                    ] {
                        ui.selectable_value(&mut report.options.bottom, value, name);
                    }
                    ui.separator();
                    ui.selectable_value(&mut report.options.probe_mils, false, "mm");
                    ui.selectable_value(&mut report.options.probe_mils, true, "mil");
                });
                ui.horizontal_wrapped(|ui| {
                    let value = &mut report.options.probe_origin;
                    ui.selectable_value(value, None, "Absolute");
                    if ui
                        .selectable_label(value.is_some(), "Relative to PCB origin")
                        .on_hover_text("Capture the current Edit → Origin location")
                        .clicked()
                    {
                        *value = Some(self.pcb_ui.origin);
                    }
                    if let Some(p) = value {
                        ui.label(format!(
                            "({}, {}) mm",
                            selection::width_mm(p.x),
                            selection::width_mm(p.y)
                        ));
                    }
                });
                let origin = report.options.probe_origin.unwrap_or_default();
                let term = report.filter.trim().to_lowercase();
                let shown: Vec<_> = rows
                    .iter()
                    .filter(|r| {
                        report.options.bottom.is_none_or(|b| r.bottom == b)
                            && (!report.invalid || r.access != "Exposed")
                            && (r.net.to_lowercase().contains(&term)
                                || r.site.to_lowercase().contains(&term))
                    })
                    .collect();
                ui.label(format!(
                    "{} of {} assignments · {} illegal (diagnostic only)",
                    shown.len(),
                    rows.len(),
                    rows.iter().filter(|r| r.access != "Exposed").count()
                ));
                if report.job.is_some() {
                    ui.small("Filter affects preview only. Save the OutJob after OK.");
                }
                egui::ScrollArea::both().max_height(235.).show(ui, |ui| {
                    egui::Grid::new("probe_report_table")
                        .striped(true)
                        .show(ui, |ui| {
                            for h in ["Net", "Site", "Face", "X", "Y", "Access"] {
                                ui.strong(h);
                            }
                            ui.end_row();
                            for r in &shown {
                                ui.label(&r.net);
                                if ui.link(&r.site).on_hover_text("Locate on PCB").clicked()
                                    && let Some(p) = r.position
                                {
                                    locate = Some((r.object_id, p, r.bottom));
                                }
                                ui.label(if r.bottom { "Bottom" } else { "Top" });
                                for number in [
                                    r.position.map(|p| i128::from(p.x) - i128::from(origin.x)),
                                    r.position.map(|p| i128::from(p.y) - i128::from(origin.y)),
                                ] {
                                    ui.label(number.map_or_else(String::new, |n| {
                                        format!(
                                            "{:.6}",
                                            n as f64
                                                * if report.options.probe_mils {
                                                    0.0001
                                                } else {
                                                    0.00000254
                                                }
                                        )
                                    }));
                                }
                                ui.label(r.access);
                                ui.end_row();
                            }
                        });
                });
                ui.horizontal(|ui| {
                    if ui.button("Copy Displayed CSV").clicked() {
                        ctx.copy_text(report_csv_from(&shown, report.options.probe_mils, origin));
                    }
                    if ui.button("Save Displayed CSV…").clicked() {
                        let name =
                            format!("{:?}-testpoints.csv", report.stage).to_ascii_lowercase();
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("CSV", &["csv"])
                            .set_file_name(name)
                            .save_file()
                        {
                            let saved = (|| -> anyhow::Result<()> {
                                let mut file = tempfile::NamedTempFile::new_in(
                                    path.parent().context("report directory")?,
                                )?;
                                file.write_all(
                                    report_csv_from(&shown, report.options.probe_mils, origin)
                                        .as_bytes(),
                                )?;
                                file.as_file().sync_all()?;
                                file.persist_noclobber(&path)?;
                                Ok(())
                            })();
                            self.status = match saved {
                                Ok(()) => format!("Saved {}", path.display()),
                                Err(e) => e.to_string(),
                            };
                        }
                    }
                });
            });
        if cancel || !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        if apply {
            if report.job.is_some() {
                if !self.execute_result(Command::EditOutputs {
                    edit: eda_engine::outputs::Edit::ConfigureReport {
                        generator: report.generator,
                        report: report.options.clone(),
                        flags: vec![],
                    },
                }) {
                    self.probe_report = Some(report);
                }
            } else {
                let mut prefs = self.preferences.clone();
                prefs
                    .probe_reports
                    .insert(report.key.clone(), report.options.clone());
                match prefs.save_checked(&self.preferences) {
                    Ok(()) => self.preferences = prefs,
                    Err(e) => {
                        self.status = e.to_string();
                        self.probe_report = Some(report);
                    }
                }
            }
        } else if let Some((id, p, bottom)) = locate {
            self.select_tab(Tab::Pcb);
            self.layer = if bottom {
                Layer::BottomCopper
            } else {
                Layer::TopCopper
            };
            if bottom {
                self.view_bottom_copper = true;
            } else {
                self.view_top_copper = true;
            }
            self.selection.replace(Some(id));
            self.focused = Some((Tab::Pcb, p));
            self.jump_marker = self.focused;
        } else if open {
            self.probe_report = Some(report);
        }
    }
}
