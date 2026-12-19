//! Print confirmation belongs to the preview window. Printer settings are
//! local to this machine and never become part of a portable Output Job.
use super::*;

#[cfg(unix)]
#[derive(Default)]
struct Queues {
    names: Vec<String>,
    default: Option<String>,
}
#[cfg(unix)]
impl Queues {
    fn parse(text: &str) -> Result<Self> {
        let mut queues = Self::default();
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("system default destination: ") {
                queues.default = Some(name.trim().to_owned());
            } else if let Some((name, status)) = line.split_once(' ')
                && status.starts_with("accepting requests")
                && !name.is_empty()
            {
                queues.names.push(name.to_owned());
            }
        }
        queues.default = queues.default.filter(|name| queues.names.contains(name));
        anyhow::ensure!(
            !queues.names.is_empty(),
            "No printers are accepting jobs. Check your system printer settings or use Export PDF."
        );
        Ok(queues)
    }
    fn discover() -> Result<Self> {
        let result = std::process::Command::new("lpstat")
            .env("LC_ALL", "C")
            .args(["-a", "-d"])
            .output()
            .map_err(|e| {
                anyhow::anyhow!("Cannot list printers ({e}). Install CUPS tools or use Export PDF.")
            })?;
        if !result.status.success() && !result.stderr.is_empty() {
            anyhow::bail!(
                "Cannot list printers. {}",
                String::from_utf8_lossy(&result.stderr).trim()
            );
        }
        Self::parse(&String::from_utf8_lossy(&result.stdout))
    }
}

#[derive(Default, Clone)]
pub(super) struct Request {
    #[cfg(unix)]
    queue: String,
    #[cfg(unix)]
    copies: u16,
}
#[cfg(unix)]
impl Request {
    fn command(&self, file: &std::path::Path) -> std::process::Command {
        let mut cmd = std::process::Command::new("lp");
        cmd.arg("-d")
            .arg(&self.queue)
            .arg("-n")
            .arg(self.copies.to_string())
            .args(["-o", "print-scaling=none", "--"])
            .arg(file);
        cmd
    }
    pub(super) fn submit(&self, pages: &[Page]) -> Result<String> {
        anyhow::ensure!(
            !self.queue.is_empty() && (1..=999).contains(&self.copies),
            "Choose a printer and copies"
        );
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("drawing.pdf");
        pubdoc::save_pdf(pages, &file)?;
        let result = self.command(&file).output().map_err(|e| {
            anyhow::anyhow!("Cannot start CUPS lp ({e}). Use Export PDF to print from a viewer.")
        })?;
        anyhow::ensure!(
            result.status.success(),
            "{} rejected the job ({}). {}",
            self.queue,
            result.status,
            String::from_utf8_lossy(&result.stderr).trim()
        );
        Ok(format!(
            "Submitted to {} · {}",
            self.queue,
            String::from_utf8_lossy(&result.stdout).trim()
        ))
    }
}
pub(super) struct Dialog {
    request: Request,
    #[cfg(unix)]
    queues: Queues,
    #[cfg(unix)]
    search: Option<Job<Queues>>,
    #[cfg(unix)]
    error: String,
}
impl Dialog {
    pub(super) fn open() -> Self {
        Self {
            #[cfg(unix)]
            request: Request {
                queue: String::new(),
                copies: 1,
            },
            #[cfg(not(unix))]
            request: Request::default(),
            #[cfg(unix)]
            queues: Queues::default(),
            #[cfg(unix)]
            search: Some(Job::start(Queues::discover)),
            #[cfg(unix)]
            error: String::new(),
        }
    }
    #[cfg(not(unix))]
    fn settings(&mut self, ui: &mut Ui) -> bool {
        ui.label("Save the PDF, then choose Print in the viewer to select a printer and copies.");
        true
    }
    #[cfg(unix)]
    fn settings(&mut self, ui: &mut Ui) -> bool {
        if let Some(job) = &self.search
            && let Some(result) = job.poll(ui.ctx())
        {
            self.search = None;
            match result {
                Ok(queues) => {
                    if !queues.names.contains(&self.request.queue) {
                        self.request.queue = queues.default.clone().unwrap_or_default();
                    }
                    self.queues = queues;
                }
                Err(e) => {
                    self.queues = Queues::default();
                    self.error = e.to_string();
                }
            }
        }
        ui.horizontal(|ui| {
            ui.label("Printer");
            if self.search.is_some() {
                rendering::loading(ui, "Looking for printers…");
            } else {
                egui::ComboBox::from_id_salt("printer_queue")
                    .width(305.)
                    .selected_text(if self.request.queue.is_empty() {
                        "Choose a printer…"
                    } else {
                        &self.request.queue
                    })
                    .show_ui(ui, |ui| {
                        for name in &self.queues.names {
                            ui.selectable_value(&mut self.request.queue, name.clone(), name);
                        }
                    });
                if ui.button("Refresh").clicked() {
                    self.error.clear();
                    self.search = Some(Job::start(Queues::discover));
                }
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.error);
        } else if self.search.is_none() && self.request.queue.is_empty() {
            ui.label("No default printer. Choose a destination above.");
        }
        ui.horizontal(|ui| {
            ui.label("Copies");
            ui.add(DragValue::new(&mut self.request.copies).range(1..=999));
        });
        ui.small("Print at the preview scale without additional printer scaling.");
        self.search.is_none() && self.queues.names.contains(&self.request.queue)
    }
}
impl Editor {
    pub(super) fn print_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.print.take() else {
            return;
        };
        let (name, count) = match self.mode {
            Mode::Board => ("PCB", 1),
            Mode::Schematic => (
                "Schematic",
                if self.book.schematic.sheets.is_empty() {
                    self.source.schematic.sheets.len()
                } else {
                    self.book.schematic.sheets.len()
                },
            ),
            Mode::Drawing => {
                let d = &self.book.documents[self.doc];
                (d.title.as_str(), d.sheets.len())
            }
        };
        let mut send = false;
        let response = surface::dialog(ctx, "print_destination").show(ctx, |ui| {
            surface::title(ui, "Print", surface::Size::Review);
            ui.strong(format!(
                "{name} · {count} selected page{}",
                if count == 1 { "" } else { "s" }
            ));
            let ready = dialog.settings(ui);
            ui.separator();
            ui.horizontal(|ui| {
                let label = if cfg!(unix) {
                    "Print"
                } else {
                    "Save and Open PDF…"
                };
                send = ui
                    .add_enabled(ready && count > 0, egui::Button::new(label))
                    .clicked();
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if send {
            self.publish(Some(dialog.request));
        } else if !response.should_close() {
            self.print = Some(dialog);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn no_default_requires_explicit_selection() {
        let q=Queues::parse("One accepting requests since today\nTwo accepting requests since today\nno system default destination").unwrap();
        assert_eq!(q.names, ["One", "Two"]);
        assert_eq!(q.default, None);
        assert!(
            Queues::parse(
                "One not accepting requests since today\nsystem default destination: One"
            )
            .is_err()
        );
    }
    #[test]
    fn only_available_defaults_and_explicit_arguments() {
        let q =
            Queues::parse("One accepting requests since today\nsystem default destination: One")
                .unwrap();
        let request = Request {
            queue: q.default.unwrap(),
            copies: 3,
        };
        let cmd = request.command(std::path::Path::new("sample.pdf"));
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [
                "-d",
                "One",
                "-n",
                "3",
                "-o",
                "print-scaling=none",
                "--",
                "sample.pdf"
            ]
        );
    }
}
