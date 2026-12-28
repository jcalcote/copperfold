use super::*;
use eda_engine::exchange::{CONVENTIONS, Report, SCOPE, Settings, Units};
use std::path::Path;

pub(super) struct Draft {
    revision: ProjectRevision,
    source: String,
    destination: String,
    precision: String,
    units: Units,
    error: String,
    result: Option<Report>,
}
impl Draft {
    fn generate(&self, app: &DesktopApp) -> anyhow::Result<Report> {
        let precision = self
            .precision
            .parse::<u8>()
            .map_err(|_| anyhow::anyhow!("Enter 3–6 decimal places"))?;
        let response = app.client.request(Operation::Ipc2581 {
            checked_revision: self.revision,
            destination: self.destination.clone().into(),
            settings: Settings {
                units: self.units,
                precision,
            },
        })?;
        if let Some(message) = response.error_message {
            anyhow::bail!("{message}")
        }
        Ok(serde_json::from_value(response.result.unwrap_or_default())?)
    }
    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.units, Units::Mm, "Metric (mm)");
            ui.selectable_value(&mut self.units, Units::Inch, "Imperial (inch)");
            ui.label("Decimal places (3–6)");
            let response =
                ui.add(egui::TextEdit::singleline(&mut self.precision).desired_width(32.));
            for (symbol, key, delta) in [
                ("↑", egui::Key::ArrowUp, 1),
                ("↓", egui::Key::ArrowDown, -1),
            ] {
                if ui.button(symbol).clicked()
                    || (response.has_focus() && ui.input(|i| i.key_pressed(key)))
                {
                    self.precision = (self
                        .precision
                        .parse::<i8>()
                        .unwrap_or(6)
                        .saturating_add(delta))
                    .clamp(3, 6)
                    .to_string();
                }
            }
        });
        if let Ok(n @ 3..=6) = self.precision.parse::<u8>() {
            ui.label(format!(
                "Resolution {} {}",
                10f64.powi(-i32::from(n)),
                if self.units == Units::Mm {
                    "mm"
                } else {
                    "inch"
                }
            ));
        }
        ui.horizontal(|ui| {
            ui.label("New file");
            ui.add(egui::TextEdit::singleline(&mut self.destination).desired_width(370.));
            if ui.button("Browse…").clicked() {
                let path = Path::new(&self.destination);
                if let Some(p) = rfd::FileDialog::new()
                    .set_directory(path.parent().unwrap_or(Path::new(".")))
                    .set_file_name(path.file_name().unwrap_or_default().to_string_lossy())
                    .add_filter("IPC-2581", &["cvg"])
                    .save_file()
                {
                    self.destination = p.display().to_string()
                }
            }
        });
    }
}
impl DesktopApp {
    pub(super) fn open_exchange(&mut self) {
        let (Some(state), Some(revision)) = (&self.state, self.revision) else {
            return;
        };
        let Some(doc) = state
            .manifest
            .documents
            .iter()
            .find(|d| d.id == state.pcb.id)
        else {
            return;
        };
        let root = self.client.record.manifest_path.parent().unwrap();
        let mut folder = root.join("outputs");
        if !folder.is_dir() {
            folder = root.into()
        }
        let destination = folder
            .join(Path::new(&doc.path).file_name().unwrap_or_default())
            .with_extension("cvg");
        self.exchange = Some(Draft {
            revision,
            source: doc.path.clone(),
            destination: destination.display().to_string(),
            precision: "6".into(),
            units: Units::Mm,
            error: String::new(),
            result: None,
        });
    }
    pub(super) fn exchange_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.exchange.take() else {
            return;
        };
        let mut done = false;
        let modal = surface::dialog(ctx, "ipc2581").show(ctx, |ui| {
            ui.set_width(530.);
            ui.heading(format!("IPC-2581 · Revision A · {}", d.source));
            ui.label(SCOPE);
            ui.label(CONVENTIONS);
            ui.separator();
            if let Some(result) = &d.result {
                ui.label(format!(
                    "Generated · {} · {} additional coincident drill hits preserved for review",
                    result.resolution, result.coincident_drills
                ));
                ui.label(result.path.display().to_string());
                ui.horizontal(|ui| {
                    if ui.button("Open containing folder").clicked() {
                        let opener = if cfg!(windows) {
                            "explorer.exe"
                        } else if cfg!(target_os = "macos") {
                            "open"
                        } else {
                            "xdg-open"
                        };
                        if let Err(e) = std::process::Command::new(opener)
                            .arg(result.path.parent().unwrap())
                            .spawn()
                        {
                            d.error = e.to_string()
                        }
                    }
                    done = ui.button("Close").clicked();
                });
            } else {
                d.controls(ui);
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() {
                        if self.health_blocked() {
                            done = true;
                            return;
                        }
                        match d.generate(self) {
                            Ok(report) => {
                                self.status =
                                    format!("IPC-2581 review · {}", report.path.display());
                                d.error.clear();
                                d.result = Some(report);
                            }
                            Err(e) => {
                                d.error = e.to_string();
                                self.status = d.error.clone();
                            }
                        }
                    }
                    done = ui.button("Cancel").clicked();
                });
            }
            if !d.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &d.error);
            }
        });
        if !done && !modal.should_close() {
            self.exchange = Some(d)
        }
    }
}
