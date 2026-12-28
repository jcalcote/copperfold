mod manager;
use super::*;
use crate::desktop::surface;
use eda_engine::{assembly, export::DirectReport};
use eda_model::{outputs::Generator as G, project::AssemblyOutput as A};
use std::{io::Write, path::PathBuf};

pub(super) struct Draft {
    manager: manager::Manager,
    absolute: bool,
    origin: [String; 2],
    revision: ProjectRevision,
    project: std::sync::Arc<ProjectState>,
    direct: Option<PathBuf>,
    destination: String,
    settings: DirectReport,
    filter: String,
    error: String,
}
impl DesktopApp {
    pub(super) fn open_report(&mut self, g: G, direct: bool) {
        let Some(revision) = self.revision else {
            return;
        };
        let Some(project) = library_updates::ProjectView::default().get(self, revision) else {
            return;
        };
        let project = if direct {
            project
        } else {
            let Some(id) = self.tab.job_id() else { return };
            let Ok(view) = project.job_view(id) else {
                return;
            };
            std::sync::Arc::new(view)
        };
        let j = &project.output_job;
        let mut settings = DirectReport {
            generator: g,
            variant: j.population(g),
            report: j.report(g).cloned().unwrap_or_default(),
            flags: assembly::flags(g)
                .iter()
                .copied()
                .filter(|f| j.assembly_enabled(*f))
                .collect(),
        };
        let path = if direct {
            let Ok(file) = preferences::Preferences::path() else {
                self.status = "Cannot open preferences".into();
                return;
            };
            let name = eda_engine::export::direct_settings_name(
                project.manifest.id,
                &self.client.record.manifest_path,
            );
            let file = file.with_file_name(format!("{g:?}-{name}"));
            settings.report = Default::default();
            settings.flags.clear();
            if file.exists() {
                match std::fs::read(&file)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<DirectReport>(&b).ok())
                {
                    Some(prev) if prev.generator == g => settings = prev,
                    _ => {
                        self.status = format!("Invalid settings in {}", file.display());
                        return;
                    }
                }
            }
            settings.variant = self.variants.active;
            Some(file)
        } else {
            None
        };
        let filter = settings.report.designators.join(", ");
        self.report_setup = Some(Draft {
            manager: Default::default(),
            absolute: settings.report.placement_origin_nm.is_none(),
            origin: settings
                .report
                .placement_origin_nm
                .unwrap_or_default()
                .map(|n| (n as f64 / 1e6).to_string()),
            revision,
            project,
            direct: path,
            destination: self.output_dir.clone(),
            settings,
            filter,
            error: String::new(),
        });
    }
    pub(super) fn report_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.report_setup.take() else {
            return;
        };
        if self.revision != Some(d.revision)
            || (d.direct.is_none() && self.tab.job_id() != Some(d.project.output_job.id))
        {
            self.status = "Project changed. Reopen report settings.".into();
            return;
        }
        let mut done = false;
        let modal = surface::dialog(ctx, "assembly_report").show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 70.).min(880.));
            let g = d.settings.generator;
            ui.heading(if g == G::Bom {
                "Report Manager · Bill of Materials · Source: Project (per board)"
            } else {
                "Pick and Place Setup"
            });
            if g == G::Bom {
                done = d.manager(ui, self);
                return;
            }
            let mut valid = true;
            ui.horizontal_wrapped(|ui| {
                if d.direct.is_some() {
                    variants::choice(ui, &d.project, "direct_population", &mut d.settings.variant);
                    ui.label("Folder");
                    ui.text_edit_singleline(&mut d.destination);
                    if ui.button("Browse…").clicked()
                        && let Some(folder) = rfd::FileDialog::new().pick_folder()
                    {
                        d.destination = folder.display().to_string()
                    }
                } else {
                    ui.label(
                        assembly::population(&d.project, g).map_or("Base design", |v| &v.name),
                    );
                }
            });
            if !d.error.is_empty() {
                ui.colored_label(Color32::DARK_RED, &d.error);
            }
            egui::ScrollArea::vertical()
                .max_height(ctx.content_rect().height() * 0.66)
                .show(ui, |ui| {
                    valid = match d.controls(ui, self.pcb_ui.origin, |id, position| {
                        self.select_tab(Tab::Pcb);
                        self.selection.replace(Some(id));
                        self.focused = Some((Tab::Pcb, position));
                        self.jump_marker = self.focused;
                    }) {
                        Ok(v) => v,
                        Err(msg) => {
                            ui.colored_label(Color32::DARK_RED, msg);
                            false
                        }
                    };
                });

            let apply = plot_setup::actions(ui, |ui| {
                done = ui.button("Cancel").clicked();
                ui.add_enabled(
                    valid,
                    egui::Button::new(if d.direct.is_some() { "Generate" } else { "OK" }),
                )
                .clicked()
            })
            .inner;
            if apply {
                match d.apply(self) {
                    Ok(()) => done = true,
                    Err(e) => d.error = e.to_string(),
                }
            }
        });
        if !done && !modal.should_close() {
            self.report_setup = Some(d)
        }
    }
}
impl Draft {
    fn apply(&self, app: &mut DesktopApp) -> anyhow::Result<()> {
        let Some(file) = &self.direct else {
            anyhow::ensure!(
                app.execute_result(Command::EditOutputs {
                    edit: eda_engine::outputs::Edit::ConfigureReport {
                        generator: self.settings.generator,
                        report: self.settings.report.clone(),
                        flags: self.settings.flags.clone()
                    }
                }),
                "{}",
                app.status
            );
            return Ok(());
        };
        anyhow::ensure!(
            !self.destination.trim().is_empty(),
            "Choose a new or empty destination"
        );
        if eda_engine::health::affected(&self.settings.generator) && app.health_blocked() {
            return Ok(());
        }
        let parent = file.parent().unwrap();
        std::fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        temp.write_all(&serde_json::to_vec_pretty(&self.settings)?)?;
        temp.as_file().sync_all()?;
        let response = app.client.request(Operation::DirectReport {
            destination: self.destination.clone().into(),
            checked_revision: self.revision,
            choices: Box::new(self.settings.clone()),
        })?;
        anyhow::ensure!(
            response.error_code.is_none(),
            "{}",
            response.error_message.unwrap_or("Generation failed".into())
        );
        app.status = format!("Generated · not_checked · {}", self.destination);
        if let Err(e) = temp.persist(file) {
            app.status
                .push_str(&format!(" · could not remember settings: {e}"))
        }
        Ok(())
    }
    fn controls(
        &mut self,
        ui: &mut egui::Ui,
        pcb_origin: Point,
        locate: impl FnMut(Id, Point),
    ) -> Result<bool, String> {
        let mut error = None;
        let g = self.settings.generator;
        let r = &mut self.settings.report;
        if g == G::PickPlace {
            ui.horizontal_wrapped(|ui| {
                ui.radio_value(&mut self.absolute, true, "Native absolute (0,0)");
                ui.radio_value(&mut self.absolute, false, "Relative");
                ui.add_enabled_ui(!self.absolute, |ui| {
                    for (name, n) in ["X mm", "Y mm"].iter().zip(&mut self.origin) {
                        ui.label(*name);
                        ui.add(egui::TextEdit::singleline(n).desired_width(78.));
                    }
                });
                if ui.button("Copy PCB origin").clicked() {
                    let p = pcb_origin;
                    self.absolute = false;
                    self.origin = [p.x, p.y].map(|v| format!("{:.6}", v as f64 * 0.00000254));
                }
            });
            plot_setup::references(ui, &self.project, &mut self.origin, &mut self.absolute);
            if self.absolute {
                r.placement_origin_nm = None;
            } else {
                match plot_setup::read_origin(&self.origin) {
                    Ok(pair) => r.placement_origin_nm = Some(pair),
                    Err(e) => error = Some(e.to_string()),
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Designators");
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("R1, R2"));
            if g == G::PickPlace {
                ui.selectable_value(&mut r.bottom, None, "Both");
                ui.selectable_value(&mut r.bottom, Some(false), "Top");
                ui.selectable_value(&mut r.bottom, Some(true), "Bottom");
            }
            if ui.button("Clear filter").clicked() {
                self.filter.clear();
                r.bottom = None
            }
            ui.checkbox(&mut r.exclude_filter, "Exclude Filter Parameters")
                .on_hover_text("Designators always identify each row");
        });
        r.designators = if self.filter.trim().is_empty() {
            vec![]
        } else {
            self.filter
                .split(',')
                .map(|d| d.trim().to_owned())
                .collect()
        };
        let result = self.preview(ui, error.as_deref(), locate);
        let r = &mut self.settings.report;
        ui.horizontal_wrapped(|ui| {
            if g == G::Bom {
                ui.label("UTF-8 CSV");
                ui.selectable_value(&mut r.flat, false, "Grouped");
                ui.selectable_value(&mut r.flat, true, "Flat");
            } else {
                let mut csv = !r.omit_csv;
                ui.checkbox(&mut csv, "CSV");
                r.omit_csv = !csv;
                ui.checkbox(&mut r.text, "Text (tab)");
                ui.checkbox(&mut r.no_bom, "Include Standard (No BOM)");
                ui.checkbox(&mut r.show_units, "Show units");
                ui.checkbox(&mut r.space, "Space before unit");
            }
            for &f in assembly::flags(g) {
                let mut on = self.settings.flags.contains(&f);
                let changed = if f == A::PlacementMils {
                    ui.selectable_value(&mut on, false, "Metric (mm)").changed()
                        || ui
                            .selectable_value(&mut on, true, "Imperial (mil)")
                            .changed()
                } else {
                    ui.checkbox(
                        &mut on,
                        match f {
                            A::PlacementCenters => "Center X/Y",
                            A::PlacementPadOne => "Pad 1 X/Y",
                            A::FlipBottomY => "Y-flip bottom Ref and Pad",
                            _ => "Show Not Fitted",
                        },
                    )
                    .changed()
                };
                if changed {
                    self.settings.flags.retain(|i| *i != f);
                    if on {
                        self.settings.flags.push(f)
                    }
                    if matches!(f, A::PlacementCenters | A::PlacementPadOne)
                        && !r.columns.is_empty()
                    {
                        let prefix = if f == A::PlacementCenters {
                            "Center"
                        } else {
                            "Pad"
                        };
                        r.columns.retain(|c| !c.starts_with(prefix));
                        if on {
                            r.columns
                                .extend(["X", "Y"].map(|axis| format!("{prefix} {axis}")))
                        }
                    }
                }
            }
        });
        result.map(|()| error.is_none())
    }
    fn preview(
        &mut self,
        ui: &mut egui::Ui,
        error: Option<&str>,
        mut locate: impl FnMut(Id, Point),
    ) -> Result<(), String> {
        let g = self.settings.generator;
        let mut all = self.settings.clone();
        all.report.columns.clear();
        all.report.exclude_filter = false;
        let table = |s: &ProjectState| {
            if g == G::Bom {
                assembly::bom_table(s)
            } else {
                assembly::placement_table(s)
            }
        };
        let available: Vec<_> = table(&all.snapshot(&self.project)?)
            .columns
            .iter()
            .map(|c| assembly::key(c).to_owned())
            .collect();
        ui.horizontal_top(|ui| -> Result<(), String> {
            if ui.available_width() > 520. {
                ui.vertical(|ui| {
                    ui.set_width(145.);
                    let r = &mut self.settings.report;
                    ui.strong("Columns");
                    egui::ScrollArea::vertical()
                        .id_salt("quick_columns")
                        .max_height(265.)
                        .show(ui, |ui| {
                            for c in &available {
                                let mut show = r.columns.is_empty() || r.columns.contains(c);
                                if ui
                                    .add_enabled(
                                        !assembly::required(g).contains(&c.as_str()),
                                        egui::Checkbox::new(&mut show, c),
                                    )
                                    .changed()
                                {
                                    if r.columns.is_empty() {
                                        r.columns = available.clone();
                                    }
                                    if show {
                                        r.columns.push(c.clone())
                                    } else {
                                        r.columns.retain(|x| x != c)
                                    }
                                }
                            }
                        });
                });
            }
            ui.vertical(|ui| -> Result<(), String> {
                let r = &mut self.settings.report;
                ui.collapsing("All Columns", |ui| {
                    if r.columns.is_empty() {
                        r.columns = available.clone()
                    }
                    ui.horizontal_wrapped(|ui| {
                        for c in &available {
                            let mut show = r.columns.contains(c);
                            if ui
                                .add_enabled(
                                    !assembly::required(g).contains(&c.as_str()),
                                    egui::Checkbox::new(&mut show, c),
                                )
                                .changed()
                            {
                                if show {
                                    r.columns.push(c.clone())
                                } else {
                                    r.columns.retain(|x| x != c)
                                }
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Move left");
                        for i in 1..r.columns.len() {
                            if ui.small_button(format!("← {}", r.columns[i])).clicked() {
                                r.columns.swap(i, i - 1)
                            }
                        }
                        if ui.button("Reset columns").clicked() {
                            r.columns.clear()
                        }
                    });
                });
                let s = self.settings.snapshot(&self.project)?;
                let review = assembly::review(&s, g)?;
                ui.label(format!("Population · {}", review.name));
                if g == G::PickPlace {
                    let excluded = assembly::placements(&s)
                        .into_iter()
                        .filter(|p| p.hardware.is_some_and(|h| h.exclude_from_pos_files))
                        .map(|p| p.designator)
                        .collect::<Vec<_>>();
                    if !excluded.is_empty() {
                        ui.label(format!(
                            "Excluded from position files ({}) · {}{}",
                            excluded.len(),
                            excluded[..excluded.len().min(8)].join(", "),
                            if excluded.len() > 8 { "…" } else { "" }
                        ))
                        .on_hover_text(excluded.join(", "));
                    }
                }
                if !review.warnings.is_empty() {
                    ui.label(format!("{} sourcing warnings", review.warnings.len()))
                        .on_hover_text(review.warnings.join("\n"));
                }
                let mut t = table(&s);
                let r = &self.settings.report;
                // Keep the preview and controls in place while typing. A row
                // computed with the last valid offset would be misleading.
                if let Some(msg) = error {
                    t.rows.clear();
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(msg).color(ui.visuals().error_fg_color),
                        )
                        .truncate(),
                    )
                    .on_hover_text(msg);
                } else {
                    ui.label(format!(
                        "{} rows · {}",
                        t.rows.len(),
                        if g == G::Bom {
                            "bill-of-materials.csv"
                        } else if r.omit_csv {
                            "pick-place.txt"
                        } else if r.text {
                            "pick-place.csv, pick-place.txt"
                        } else {
                            "pick-place.csv"
                        }
                    ));
                }
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .max_height(235.)
                    .show(ui, |ui| {
                        egui::Grid::new("assembly_table")
                            .striped(true)
                            .show(ui, |ui| {
                                for title in &t.columns {
                                    ui.strong(title);
                                }
                                ui.end_row();
                                for (id, row) in t.rows {
                                    for (title, value) in t.columns.iter().zip(row) {
                                        if title == "Designator" {
                                            if ui.link(value).clicked()
                                                && let Some(p) =
                                                    s.pcb.components.iter().find(|p| p.id == id)
                                            {
                                                locate(id, p.position);
                                            }
                                        } else {
                                            ui.label(value);
                                        }
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                Ok(())
            })
            .inner
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_origin_blanks_placements_without_hiding_controls() {
        let project = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        let mut draft = Draft {
            manager: Default::default(),
            absolute: false,
            origin: ["1".into(), "2".into()],
            revision: ProjectRevision::new_session(),
            project: std::sync::Arc::new(project),
            direct: None,
            destination: String::new(),
            settings: DirectReport {
                generator: G::PickPlace,
                report: Default::default(),
                flags: vec![],
                variant: None,
            },
            filter: "D2".into(),
            error: String::new(),
        };
        let ctx = egui::Context::default();
        let mut baseline = None;
        for value in ["1", "q", "-", "1.5"] {
            draft.origin[0] = value.into();
            let mut labels = std::collections::HashMap::new();
            let expected = value.parse::<f64>().is_ok();
            for _ in 0..4 {
                let mut frame = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1100., 800.),
                        )),
                        ..Default::default()
                    },
                    |root| {
                        surface::dialog(root.ctx(), "assembly_report").show(root.ctx(), |ui| {
                            ui.set_width(880.);
                            let valid = draft.controls(ui, Point::default(), |_, _| {}).unwrap();
                            assert_eq!(valid, expected);
                            plot_setup::actions(ui, |ui| {
                                ui.add_enabled(valid, egui::Button::new("OK"));
                            });
                        });
                    },
                );
                frame.textures_delta.clear();
                labels.clear();
                for shape in frame.shapes {
                    if let egui::Shape::Text(t) = shape.shape {
                        labels
                            .entry(t.galley.text().to_owned())
                            .or_insert((t.pos, 0))
                            .1 += 1;
                    }
                }
            }
            let positions =
                ["X mm", "Designators", "Columns", "CSV", "OK"].map(|name| labels[name].0);
            assert_eq!(positions, *baseline.get_or_insert(positions));
            assert_eq!(labels["D2"].1, if expected { 2 } else { 1 });
            assert_eq!(
                labels.keys().any(|s| s.starts_with("Enter finite")),
                !expected
            );
        }
    }
}
