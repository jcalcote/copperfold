use super::*;
use anyhow::{Context, Result, ensure};
use eda_engine::publishing::{self, Page};
use eda_model::outputs::ReportTemplate;
use std::{io::Read, path::Path};
#[derive(Default)]
pub(super) struct Manager {
    columns: bool,
    preview: bool,
    page: usize,
    cached: Option<(Vec<u8>, Vec<Page>)>,
    image: Option<(usize, egui::TextureHandle)>,
    file: Option<PathBuf>,
    failure: String,
}
fn load(path: &Path) -> Result<ReportTemplate> {
    let source = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("Choose a local template")?
        .to_owned();
    eda_format::recovery::safe(path)?;
    ensure!(path.is_file(), "Select a regular template file");
    let mut bytes = vec![];
    std::fs::File::open(path)?
        .take(ReportTemplate::LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= ReportTemplate::LIMIT,
        "Template exceeds 16 KiB"
    );
    Ok(ReportTemplate {
        source,
        content: serde_json::from_slice(&bytes)?,
    })
}
impl Draft {
    fn template(&mut self, path: PathBuf) -> Result<()> {
        let template = load(&path)?;
        let mut next = self.settings.clone();
        next.report.template = Some(template);
        next.report.pdf = true;
        let s = next.snapshot(&self.project).map_err(anyhow::Error::msg)?;
        publishing::bom_pages(&s)?;
        self.manager.file = Some(path);
        self.settings = next;
        Ok(())
    }
    fn properties(&mut self, ui: &mut egui::Ui) -> Result<()> {
        ui.strong("Properties");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.manager.columns, false, "General");
            ui.selectable_value(&mut self.manager.columns, true, "Columns");
        });
        ui.separator();
        let r = &mut self.settings.report;
        if self.manager.columns {
            let mut all = self.settings.clone();
            all.report.columns.clear();
            all.report.template = None;
            all.report.designators.clear();
            let available =
                assembly::bom_table(&all.snapshot(&self.project).map_err(anyhow::Error::msg)?)
                    .columns;
            let r = &mut self.settings.report;
            if ui.link("Reset columns").clicked() {
                r.columns.clear()
            }
            ui.label("Report columns · required identity fields stay visible");
            let order = if r.columns.is_empty() {
                available.clone()
            } else {
                r.columns
                    .iter()
                    .cloned()
                    .chain(available.iter().filter(|n| !r.columns.contains(n)).cloned())
                    .collect()
            };
            for (i, c) in order.iter().enumerate() {
                ui.horizontal(|ui| {
                    let mut shown = r.columns.is_empty() || r.columns.contains(c);
                    if ui
                        .add_enabled(
                            !assembly::required(G::Bom).contains(&c.as_str()),
                            egui::Checkbox::without_text(&mut shown),
                        )
                        .changed()
                    {
                        if r.columns.is_empty() {
                            r.columns.clone_from(&available)
                        }
                        if shown {
                            r.columns.push(c.clone())
                        } else {
                            r.columns.retain(|n| n != c)
                        }
                    }
                    if ui
                        .add_enabled(shown && i > 0, egui::Button::new("Up").small())
                        .on_hover_text("Move column up")
                        .clicked()
                    {
                        if r.columns.is_empty() {
                            r.columns.clone_from(&available)
                        }
                        r.columns.swap(i, i - 1);
                    }
                    ui.label(c);
                });
            }
            return Ok(());
        }
        ui.strong("BOM Items");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut r.flat, false, "Grouped");
            ui.selectable_value(&mut r.flat, true, "Flat");
        });
        let flag = A::BomNotFitted;
        let mut show = self.settings.flags.contains(&flag);
        if ui.checkbox(&mut show, "Show Not Fitted").changed() {
            self.settings.flags.retain(|a| a != &flag);
            if show {
                self.settings.flags.push(flag)
            }
        }
        ui.label("Designator filter");
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("R1, R2")
                .desired_width(180.),
        );
        if ui.link("Clear filter").clicked() {
            self.filter.clear()
        }
        r.designators = if self.filter.trim().is_empty() {
            vec![]
        } else {
            self.filter
                .split(',')
                .map(|s| s.trim().to_string())
                .collect()
        };
        ui.checkbox(&mut r.exclude_filter, "Exclude Filter Parameters");
        ui.separator();
        ui.strong("Export Options");
        ui.horizontal(|ui| {
            ui.label("Format");
            ui.selectable_value(&mut r.pdf, false, "CSV");
            ui.selectable_value(&mut r.pdf, true, "PDF");
        });
        ui.small("Applies to Export and Folder Structure. A PDF container always uses PDF.");
        ui.label("Template · project-owned PDF");
        if let Some(t) = &r.template {
            ui.strong(format!("{} · snapshot", t.source));
            ui.label(format!("{} · Rev {}", t.content.title, t.content.revision))
                .on_hover_text(
                    t.content
                        .columns
                        .iter()
                        .map(|c| format!("{} as {}", c.field, c.heading))
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
        } else {
            ui.weak("Standard layout");
        }
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Browse…").clicked() {
                picked = crate::desktop::file_dialog()
                    .add_filter("BOM template", &["json"])
                    .pick_file();
            }
            if ui
                .add_enabled(r.template.is_some(), egui::Button::new("Reload…"))
                .clicked()
            {
                picked = self.manager.file.clone().or_else(|| {
                    crate::desktop::file_dialog()
                        .add_filter("BOM template", &["json"])
                        .set_file_name(&r.template.as_ref().unwrap().source)
                        .pick_file()
                });
            }
            if ui.button("Reset").clicked() {
                r.template = None;
                self.manager.file = None;
                self.manager.failure.clear();
            }
        });
        if let Some(p) = picked {
            self.manager.failure = self
                .template(p)
                .err()
                .map_or_else(String::new, |e| format!("Template unchanged · {e:#}"));
        }
        ui.small("JSON ≤16 KiB · title 64 · revision 24 · 2–16 fields · heading 32 · 10,000 rows · 4,096 characters per cell · 4 MiB data.");
        Ok(())
    }
    fn grid(&mut self, ui: &mut egui::Ui, height: f32) -> Result<()> {
        ensure!(self.manager.failure.is_empty(), "{}", self.manager.failure);
        let state = self
            .settings
            .snapshot(&self.project)
            .map_err(anyhow::Error::msg)?;
        let pop = assembly::review(&state, G::Bom).map_err(anyhow::Error::msg)?;
        let table = assembly::bom_table(&state);
        let count = table.rows.len();
        if self.manager.preview
            || self.settings.report.pdf
            || self.settings.report.template.is_some()
        {
            let key = serde_json::to_vec(&self.settings)?;
            if self
                .manager
                .cached
                .as_ref()
                .is_none_or(|(prior, _)| *prior != key)
            {
                self.manager.cached = None;
                self.manager.image = None;
                self.manager.page = 0;
                self.manager.cached = Some((key, publishing::bom_pages(&state)?));
            }
        }
        if self.manager.preview {
            let (_, pages) = self.manager.cached.as_ref().unwrap();
            let i = &mut self.manager.page;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(*i > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    *i -= 1;
                }
                if ui
                    .add_enabled(*i + 1 < pages.len(), egui::Button::new("Next"))
                    .clicked()
                {
                    *i += 1;
                }
                ui.label(format!("{}/{} · {}", *i + 1, pages.len(), pages[*i].title));
            });
            if self.manager.image.as_ref().is_none_or(|(n, _)| n != i) {
                let (w, h, data) = publishing::preview(&pages[*i], 1600)?;
                self.manager.image = Some((
                    *i,
                    ui.ctx().load_texture(
                        "BOM page",
                        egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], &data),
                        Default::default(),
                    ),
                ));
            }
            egui::ScrollArea::both()
                .id_salt("page")
                .max_height(height - 75.)
                .show(ui, |ui| {
                    let image = &self.manager.image.as_ref().unwrap().1;
                    ui.add(egui::Image::new(image).fit_to_exact_size(image.size_vec2() * 0.8));
                });
        } else {
            egui::ScrollArea::both()
                .id_salt("bom grid")
                .max_height(height - 40.)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("bom columns").striped(true).show(ui, |ui| {
                        ui.strong("Line");
                        for title in &table.columns {
                            ui.strong(title);
                        }
                        ui.end_row();
                        for (i, (_, cells)) in table.rows.iter().enumerate() {
                            ui.weak((i + 1).to_string());
                            for v in cells {
                                ui.add(egui::Label::new(v).extend());
                            }
                            ui.end_row();
                        }
                    });
                });
        }
        ui.label(format!(
            "{count} rows · {} · {} sourcing warnings",
            pop.name,
            pop.warnings.len()
        ))
        .on_hover_text(pop.warnings.join("\n"));
        Ok(())
    }
    pub(super) fn manager(&mut self, ui: &mut egui::Ui, app: &mut DesktopApp) -> bool {
        let width = ui.available_width();
        let height = (ui.ctx().content_rect().height() - 205.).clamp(210., 550.);
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.manager.preview, false, "Data");
            ui.selectable_value(&mut self.manager.preview, true, "Preview PDF");
            ui.label("Project");
            if self.direct.is_some() {
                variants::choice(
                    ui,
                    &self.project,
                    "report_population",
                    &mut self.settings.variant,
                );
            } else {
                ui.label(
                    assembly::population(&self.project, G::Bom).map_or("Base design", |v| &v.name),
                );
            }
        });
        let mut ready = true;
        let panel = 235.;
        let (area, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let boundary = area.right() - panel;
        let mut left = area;
        left.max.x = boundary - 14.;
        let mut right = area;
        right.min.x = boundary;
        ui.painter().vline(
            boundary - 7.,
            area.y_range(),
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
        let mut child = |rect: egui::Rect| {
            let mut side = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            side.set_clip_rect(side.clip_rect().intersect(rect));
            side
        };
        let mut fields = child(right);
        let mut grid = child(left);
        let props = egui::ScrollArea::vertical()
            .id_salt("report properties")
            .max_height(height)
            .show(&mut fields, |ui| {
                ui.set_width(panel - 18.);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                self.properties(ui)
            })
            .inner;
        if let Err(e) = props.and_then(|()| self.grid(&mut grid, height)) {
            ready = false;
            grid.colored_label(grid.visuals().error_fg_color, format!("{e:#}"));
        }
        ui.separator();
        if !self.error.is_empty() {
            ui.label(&self.error);
        }
        let mut done = false;
        plot_setup::actions(ui, |ui| {
            done = ui.button("Cancel").clicked();
            if ui.add_enabled(ready, egui::Button::new("OK")).clicked() {
                if self.direct.is_some() {
                    match self.remember() {
                        Ok(()) => done = true,
                        Err(e) => self.error = e.to_string(),
                    }
                } else {
                    match self.apply(app) {
                        Ok(()) => done = true,
                        Err(e) => self.error = e.to_string(),
                    }
                }
            }
            if ui
                .add_enabled(ready, egui::Button::new("Export…"))
                .clicked()
                && let Some(dir) = crate::desktop::file_dialog()
                    .set_title("Choose a new or empty report folder")
                    .pick_folder()
            {
                let path = dir.display().to_string();
                self.error = match app.client.request(Operation::DirectReport {
                    destination: dir,
                    checked_revision: self.revision,
                    choices: Box::new(self.settings.clone()),
                }) {
                    Ok(r) => r
                        .error_message
                        .unwrap_or_else(|| format!("Exported · {path}")),
                    Err(e) => e.to_string(),
                };
            }
        });
        done
    }
    pub(super) fn remember(&self) -> Result<()> {
        let path = self.direct.as_ref().context("Direct report settings")?;
        let dir = path.parent().context("Settings directory")?;
        std::fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&serde_json::to_vec_pretty(&self.settings)?)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn template_reload_keeps_prior_snapshot_after_invalid_data() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("assembly.json");
        let raw = include_str!("../../../../../../docs/examples/assembly-bom.json");
        let mut draft = Draft {
            manager: Default::default(),
            absolute: true,
            origin: Default::default(),
            revision: ProjectRevision::new_session(),
            project: std::sync::Arc::new(eda_format::project_io::load_project(
                &Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/power_io_routed/power_io.edaproj"),
            )?),
            direct: None,
            destination: String::new(),
            settings: DirectReport {
                generator: G::Bom,
                report: Default::default(),
                variant: None,
                flags: vec![],
            },
            filter: String::new(),
            error: String::new(),
        };
        std::fs::write(&path, raw)?;
        draft.template(path.clone())?;
        let before = draft.settings.report.clone();
        for text in [
            raw.replace("A3", ""),
            raw.replace("copperfold-bom-1", "html"),
            raw.replace("Quantity", "Unknown"),
            raw.replace("\"title\":", "\"title\":\"shadow\",\"title\":"),
            format!("{raw}{}", " ".repeat(16384)),
        ] {
            std::fs::write(&path, text)?;
            assert!(draft.template(path.clone()).is_err());
            assert_eq!(draft.settings.report, before);
        }
        std::fs::write(&path, raw.replace("A3", "B4"))?;
        draft.template(path.clone())?;
        std::fs::remove_file(&path)?;
        assert!(draft.template(path).is_err());
        assert_eq!(
            draft.settings.report.template.unwrap().content.revision,
            "B4"
        );
        Ok(())
    }
}
