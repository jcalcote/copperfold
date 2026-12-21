use super::*;
use std::{path::PathBuf, sync::mpsc};
pub(super) struct Import {
    input: Input,
    paths: String,
    worker: Option<mpsc::Receiver<Result<Snapshot, String>>>,
    preview: Option<Snapshot>,
}
pub(super) fn report(ui: &mut Ui, s: &Snapshot) {
    if let Some(r) = &s.ipc {
        ui.label(format!(
            "{} · {} IPC terminals · 0.0001 in · ±{} pm",
            r.path.display(),
            r.terminals.len(),
            r.tick_pm / 2
        ));
    }
    for l in &s.layers {
        let f = l.format;
        ui.label(format!(
            "{}   {} features   {} {}:{}   {}{}{}",
            l.path.display(),
            l.features.len(),
            if f.unit_pm == MM { "mm" } else { "in" },
            f.whole,
            f.decimal,
            if f.suppression == "keep" {
                "keep zeros"
            } else {
                "suppress "
            },
            if f.suppression == "keep" {
                ""
            } else {
                f.suppression
            },
            if l.negative {
                " · Negative mask shown as openings"
            } else {
                ""
            }
        ));
        if l.drill {
            for (id, tool) in &l.tools {
                ui.label(format!(
                    "    T{id:02}   Ø {:.6} {}",
                    tool.width as f64 / f.unit_pm as f64,
                    if f.unit_pm == MM { "mm" } else { "in" }
                ));
            }
        }
    }
    for path in &s.skipped {
        ui.label(format!(
            "Skipped · {} (excluded or unsupported)",
            path.display()
        ));
    }
}
impl Editor {
    pub(super) fn begin(&mut self, input: Input) {
        self.mode = Mode::Idle;
        self.page = Page::Import;
        self.failure.clear();
        self.import = Some(Import {
            input,
            paths: String::new(),
            worker: None,
            preview: None,
        });
    }
    pub(super) fn load_page(&mut self, ui: &mut Ui) {
        let d = self.import.as_mut().unwrap();
        let folder = matches!(d.input, Input::Folder { .. });
        let refresh = d.input == Input::Refresh;
        let append = !folder && !refresh;
        let mut back = false;
        let mut cancel = false;
        let mut apply = false;
        ui.horizontal(|ui| {
            ui.heading(match d.input {
                Input::Gerber => "Import Gerber",
                Input::Netlist => "Import Netlist (.ipc)",
                Input::Drill => "Import Drill Data",
                Input::Folder { .. } => "Quick Load",
                Input::Refresh => "Refresh from disk",
            });
            if ui.button("Cancel").clicked() {
                cancel = true
            }
        });
        ui.label(if append {
            "Append to loaded snapshot. Duplicate filenames rejected."
        } else {
            "Replace snapshot after confirmation. Resets layer assignments and measurements."
        });
        if let Some(rx) = &d.worker {
            match rx.try_recv() {
                Ok(Ok(data)) => {
                    d.preview = Some(data);
                    d.worker = None
                }
                Ok(Err(e)) => {
                    self.failure = e;
                    d.worker = None
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.failure = "Load interrupted".into();
                    d.worker = None
                }
                _ => {
                    ui.spinner();
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(50));
                }
            }
        }
        if let Some(s) = &d.preview {
            if s.layers.iter().any(|l| l.drill) {
                ui.strong("Import Drill Data · confirm format and tool data before applying");
            }
            ui.horizontal(|ui| {
                apply = ui.button("Apply").clicked();
                if ui.button("Back").clicked() {
                    back = true
                }
            });
            egui::ScrollArea::vertical().show(ui, |ui| report(ui, s));
        } else if d.worker.is_none() {
            if !refresh {
                ui.label(if folder {
                    "Folder"
                } else {
                    "File paths · one per line"
                });
                if folder {
                    ui.add(egui::TextEdit::singleline(&mut d.paths).desired_width(f32::INFINITY));
                } else {
                    ui.add(
                        egui::TextEdit::multiline(&mut d.paths)
                            .desired_width(f32::INFINITY)
                            .desired_rows(4),
                    );
                }
                ui.horizontal(|ui| {
                    if ui.button("Browse…").clicked() {
                        let picker = rfd::FileDialog::new();
                        if folder {
                            if let Some(p) = picker.pick_folder() {
                                d.paths = p.display().to_string()
                            }
                        } else {
                            let ext = if d.input == Input::Netlist {
                                "ipc"
                            } else if d.input == Input::Gerber {
                                "gbr"
                            } else {
                                "drl"
                            };
                            if let Some(paths) = picker.add_filter(ext, &[ext]).pick_files() {
                                d.paths = paths
                                    .iter()
                                    .map(|p| p.display().to_string())
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            }
                        }
                    }
                    if let Input::Folder { gerber, drill } = &mut d.input {
                        ui.checkbox(gerber, "Gerber");
                        ui.checkbox(drill, "NC Drill");
                        ui.label("Includes .ipc if present");
                    }
                });
            }
            if ui.button("Detect").clicked() {
                let (tx, rx) = mpsc::channel();
                d.worker = Some(rx);
                self.failure.clear();
                let input = d.input;
                let text = d.paths.clone();
                let existing = self.data.clone();
                std::thread::spawn(move || {
                    let result = (|| {
                        let paths = if folder {
                            plan(text.as_ref())?
                        } else if refresh {
                            existing
                                .layers
                                .iter()
                                .map(|l| l.path.clone())
                                .chain(existing.ipc.iter().map(|r| r.path.clone()))
                                .collect()
                        } else {
                            text.lines().map(PathBuf::from).collect()
                        };
                        Snapshot::load(&paths, input, append.then_some(existing.as_ref()))
                    })();
                    let _ = tx.send(result.map_err(|e| {
                        format!("Import failed · {e:#} · previous snapshot unchanged")
                    }));
                });
            }
            if refresh {
                egui::ScrollArea::vertical()
                    .max_height(180.)
                    .show(ui, |ui| report(ui, &self.data));
            }
            ui.colored_label(Color32::LIGHT_RED, &self.failure);
        }
        if apply {
            let data = d.preview.take().unwrap();
            if append && data.layers.is_empty() {
                self.nets.comparison = None;
            } else {
                self.nets = Default::default()
            }
            if append {
                let old = self.data.assignments();
                Arc::make_mut(&mut self.data).append(data);
                let mut assignments = self.data.assignments();
                for ((a, prev), default) in assignments.iter_mut().zip(&self.assignments).zip(old) {
                    if *prev != default {
                        *a = *prev
                    }
                }
                self.assignments = assignments;
            } else {
                self.data = Arc::new(data);
                self.assignments = self.data.assignments();
                self.styles.clear();
                self.current = 0;
            }
            self.issues = self.data.issues(&self.assignments);
            for (i, l) in self.data.layers.iter().enumerate().skip(self.styles.len()) {
                let palette = [
                    Color32::LIGHT_BLUE,
                    Color32::LIGHT_GREEN,
                    Color32::LIGHT_RED,
                    Color32::GOLD,
                    Color32::KHAKI,
                    Color32::LIGHT_GRAY,
                ];
                let color = if l.drill {
                    Color32::WHITE
                } else {
                    palette[i % palette.len()]
                };
                self.styles.push(Style { on: true, color });
            }
            self.measurements.clear();
            self.cycle = None;
            self.selected = None;
            self.empty = false;
            self.camera = None;
            self.image = None;
            self.render = None;
            self.import = None;
            self.page = Page::Report;
        } else if cancel {
            self.dismiss();
        } else if back {
            d.preview = None;
        }
    }
}
