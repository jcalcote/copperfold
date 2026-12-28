//! Printer selection in the Print dialog. Printer settings are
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
    pub(super) queue: String,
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
    pub(super) fn submit(
        &self,
        pages: &[Page],
        check: impl FnOnce() -> Result<()>,
    ) -> Result<String> {
        self.submit_using(pages, check, |file| self.send(file))
    }
    fn submit_using(
        &self,
        pages: &[Page],
        check: impl FnOnce() -> Result<()>,
        sink: impl FnOnce(&std::path::Path) -> Result<String>,
    ) -> Result<String> {
        anyhow::ensure!(
            !self.queue.is_empty() && (1..=999).contains(&self.copies),
            "Choose a printer and copies"
        );
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("drawing.pdf");
        pubdoc::save_pdf(pages, &file)?;
        check()?;
        sink(&file)
    }
    fn send(&self, file: &std::path::Path) -> Result<String> {
        let result = self.command(file).output().map_err(|e| {
            anyhow::anyhow!(
                "Cannot start CUPS lp for {} ({e}). Use Export PDF to print from a viewer.",
                self.queue
            )
        })?;
        anyhow::ensure!(
            result.status.success(),
            "{} rejected the job ({}). {}",
            self.queue,
            result.status,
            String::from_utf8_lossy(&result.stderr).trim()
        );
        Ok(format!(
            "Submitted to {} · {} {} · {}",
            self.queue,
            self.copies,
            if self.copies == 1 { "copy" } else { "copies" },
            String::from_utf8_lossy(&result.stdout).trim()
        ))
    }
}
pub(super) struct Printer {
    pub(super) request: Request,
    #[cfg(unix)]
    copies_before_edit: Option<u16>,
    #[cfg(unix)]
    queues: Queues,
    #[cfg(unix)]
    search: Option<Job<Queues>>,
    #[cfg(unix)]
    error: String,
}
impl Printer {
    pub(super) fn available(&self) -> bool {
        #[cfg(unix)]
        {
            self.search.is_none() && self.queues.names.contains(&self.request.queue)
        }
        #[cfg(not(unix))]
        {
            true
        }
    }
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
            copies_before_edit: None,
            #[cfg(unix)]
            queues: Queues::default(),
            #[cfg(unix)]
            search: Some(Job::start(Queues::discover)),
            #[cfg(unix)]
            error: String::new(),
        }
    }
    #[cfg(not(unix))]
    pub(super) fn settings(&mut self, ui: &mut Ui) -> bool {
        ui.label("Save the PDF, then choose Print in the viewer to select a printer and copies.");
        true
    }
    #[cfg(unix)]
    fn copies_field(&mut self, ui: &mut Ui) -> egui::Response {
        // DragValue writes each keystroke and can report lost focus for
        // another frame. Roll back before any Print action reads the request.
        let old = self.request.copies;
        let response = ui.add(DragValue::new(&mut self.request.copies).range(1..=999));
        if response.has_focus() {
            self.copies_before_edit.get_or_insert(old);
        } else if let Some(previous) = self.copies_before_edit.take()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.request.copies = previous;
            ui.ctx().request_repaint();
        }
        response
    }
    #[cfg(unix)]
    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        if let Some(job) = &self.search
            && let Some(result) = job.poll(ctx)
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
    }
    #[cfg(unix)]
    pub(super) fn settings(&mut self, ui: &mut Ui) -> bool {
        ui.horizontal(|ui| {
            ui.label("Printer");
            if self.search.is_some() {
                rendering::loading(ui, "Looking for printers…");
            } else {
                egui::ComboBox::from_id_salt("printer_queue")
                    .width(138.)
                    .truncate()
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
            self.copies_field(ui);
        });
        ui.small("Print at the preview scale without additional printer scaling.");
        self.available()
    }
}
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn escape_in_copies_restores_the_previous_request_and_consumes_the_key() {
        let ctx = egui::Context::default();
        let mut printer = Printer {
            request: Request {
                queue: "Mock".into(),
                copies: 1,
            },
            copies_before_edit: None,
            queues: Queues::default(),
            search: None,
            error: String::new(),
        };
        let mut frame = |focus: bool, events: Vec<egui::Event>| {
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let r = printer.copies_field(ui);
                    if focus {
                        r.request_focus();
                    }
                    assert!(!ui.input(|i| i.key_pressed(egui::Key::Escape)));
                },
            )
            .textures_delta
            .clear();
            printer.request.clone()
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let replace = |text: &str| {
            vec![
                egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                },
                egui::Event::Text(text.into()),
            ]
        };
        frame(true, vec![]);
        frame(false, vec![]);
        assert_eq!(frame(false, replace("8")).copies, 8);
        assert_eq!(frame(false, vec![key(egui::Key::Escape)]).copies, 1);
        let request = frame(false, vec![]);
        assert_eq!(
            request
                .command(std::path::Path::new("sample.pdf"))
                .get_args()
                .nth(3)
                .unwrap(),
            "1"
        );
        frame(true, vec![]);
        frame(false, vec![]);
        frame(false, replace("5"));
        assert_eq!(frame(false, vec![key(egui::Key::Enter)]).copies, 5);
    }
    #[test]
    fn discovery_completes_without_displaying_general_settings() {
        let ctx = egui::Context::default();
        let mut printer = Printer {
            request: Request::default(),
            copies_before_edit: None,
            queues: Queues::default(),
            search: Some(Job::start(|| {
                Queues::parse(
                    "Mock accepting requests since today\nsystem default destination: Mock",
                )
            })),
            error: String::new(),
        };
        assert!(!printer.available());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while printer.search.is_some() {
            printer.poll(&ctx);
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert!(printer.available());
        assert_eq!(printer.request.queue, "Mock");
    }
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
    #[cfg(unix)]
    #[test]
    fn revision_print_sink_checks_range_sibling_and_last_moment_invalidation() {
        let s = eda_engine::fixture::power_io();
        let mut book = Book {
            documents: vec![Drawing::new(&s, "Clean"), Drawing::new(&s, "Stale")],
            ..Default::default()
        };
        book.documents[1].source.clear();
        let queue = Request {
            queue: "disposable".into(),
            copies: 1,
        };
        let sent = std::cell::Cell::new(0);
        let print = |d: &Drawing, range, current| {
            let pages = book.drawing_output.print_pages(d, &s, range)?;
            queue.submit_using(
                &pages,
                || {
                    anyhow::ensure!(current, "Obsolete");
                    Ok(())
                },
                |file| {
                    assert!(std::fs::read(file)?.starts_with(b"%PDF"));
                    sent.set(sent.get() + 1);
                    Ok("Accepted".into())
                },
            )
        };
        let mut d = book.documents[0].clone();
        d.sheets.push(DrawingSheet::blank("Hidden"));
        for range in [None, Some((1, 1))] {
            assert!(print(&d, range, true).is_ok());
            assert!(print(&d, range, false).is_err());
            assert!(print(&book.documents[1], range, true).is_err());
        }
        d.sheets[1]
            .items
            .push(Object::new(Kind::Diameter, [50., 50.]));
        for range in [None, Some((1, 1))] {
            assert!(
                print(&d, range, true)
                    .unwrap_err()
                    .to_string()
                    .contains("Hidden")
            );
        }
        assert_eq!(sent.get(), 2);
    }
}
