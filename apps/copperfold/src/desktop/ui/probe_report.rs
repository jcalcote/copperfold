use super::*;
use crate::desktop::surface;
use anyhow::Context as _;
use eda_engine::testpoints::{ReportRow, Stage, report_csv, report_rows};
use std::io::Write;

pub(super) struct Report {
    stage: Stage,
    side: Option<bool>,
    filter: String,
    mils: bool,
    invalid: bool,
    cache: Option<(ProjectRevision, Vec<ReportRow>)>,
}
impl Report {
    pub fn new(stage: Stage) -> Self {
        Self {
            stage,
            side: None,
            filter: String::new(),
            mils: false,
            invalid: false,
            cache: None,
        }
    }
}
impl DesktopApp {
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
        let mut open = true;
        let mut locate = None;
        surface::tool(format!("{:?} Test Point Report", report.stage))
            .open(&mut open)
            .default_width(520.)
            .show(ctx, |ui| {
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
                        ui.selectable_value(&mut report.side, value, name);
                    }
                    ui.separator();
                    ui.selectable_value(&mut report.mils, false, "mm");
                    ui.selectable_value(&mut report.mils, true, "mil");
                });
                let term = report.filter.trim().to_lowercase();
                let shown: Vec<_> = rows
                    .iter()
                    .filter(|r| {
                        report.side.is_none_or(|b| r.bottom == b)
                            && (!report.invalid || r.access != "Exposed")
                            && (r.net.to_lowercase().contains(&term)
                                || r.site.to_lowercase().contains(&term))
                    })
                    .collect();
                ui.label(format!("{} of {} assignments", shown.len(), rows.len()));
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
                                for number in [r.position.map(|p| p.x), r.position.map(|p| p.y)] {
                                    ui.label(number.map_or_else(String::new, |n| {
                                        format!(
                                            "{:.4}",
                                            n as f64
                                                * if report.mils { 0.0001 } else { 0.00000254 }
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
                        ctx.copy_text(report_csv(&shown, report.mils));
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
                                file.write_all(report_csv(&shown, report.mils).as_bytes())?;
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
        if let Some((id, p, bottom)) = locate {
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
