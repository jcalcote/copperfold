use super::*;
use std::{collections::BTreeSet, path::PathBuf};
use templates::{DrawingReview, Settings};

#[derive(Clone, Default, PartialEq)]
enum Choice {
    #[default]
    Unavailable,
    Blank,
    Standard,
    Local(PathBuf),
}
type Catalog = (Settings, BTreeSet<PathBuf>, Option<PathBuf>);
pub(in crate::desktop::ui) struct NewDocument {
    revision: Option<ProjectRevision>,
    classes: [bool; 4],
    choice: Choice,
    explicit: bool,
    settings: Settings,
    paths: BTreeSet<PathBuf>,
    scan: Option<Job<Catalog>>,
    loading: Option<Job<DrawingReview>>,
    reviewed: Option<Arc<DrawingReview>>,
    preparing: Option<Job<Drawing>>,
    error: String,
    returning: bool,
}

impl NewDocument {
    fn select(&mut self, choice: Choice) {
        self.choice = choice;
        self.error.clear();
        self.reviewed = None;
        self.loading = if let Choice::Local(path) = &self.choice {
            let settings = self.settings.clone();
            let path = path.clone();
            Some(Job::start(move || settings.review_drawing(&path)))
        } else {
            None
        };
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(result) = self.scan.as_ref().and_then(|job| job.poll(ctx)) {
            self.scan = None;
            match result {
                Err(e) => {
                    self.choice = Choice::Unavailable;
                    self.explicit = false;
                    self.error = format!("Cannot load template settings · {e:#}");
                    self.reviewed = None;
                    self.loading = None;
                }
                Ok((settings, paths, active)) => {
                    self.settings = settings;
                    self.paths = paths;
                    if !self.explicit {
                        self.select(active.map_or(Choice::Blank, Choice::Local));
                    } else if let Choice::Local(path) = &self.choice {
                        if self.settings.drawings_visible() {
                            self.paths.insert(path.clone());
                            // Don't silently replace an explicitly reviewed snapshot.
                            if self.reviewed.is_none() {
                                self.select(self.choice.clone());
                            }
                        } else {
                            self.loading = None;
                            self.reviewed = None;
                            self.error="Local templates are hidden. Choose a built-in template or change Templates…".into();
                        }
                    }
                }
            }
        }
        if let Some(result) = self.loading.as_ref().and_then(|job| job.poll(ctx)) {
            self.loading = None;
            match result {
                Ok(r) => self.reviewed = Some(Arc::new(r)),
                Err(e) => self.error = format!("{e:#}"),
            }
        }
    }
    fn verify(&self) -> Result<()> {
        if let Some(r) = &self.reviewed {
            r.verify(&self.settings)?;
        }
        Ok(())
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn begin_draftsman(&mut self) {
        if self.state.as_ref().is_none_or(|s| s.pcb.id.is_nil()) {
            self.status = "Add a PCB before creating a Draftsman document.".into();
            return;
        }
        if !self.flush_drawing() {
            return;
        }
        self.new_drawing = Some(NewDocument {
            revision: self.revision,
            classes: [true; 4],
            choice: Choice::Blank,
            explicit: false,
            settings: Settings::default(),
            paths: Default::default(),
            scan: Some(Job::start(Settings::drawings)),
            loading: None,
            reviewed: None,
            preparing: None,
            error: String::new(),
            returning: false,
        });
    }
    pub(super) fn new_document(&mut self, ctx: &egui::Context) {
        if self.preferences_dialog.draft.is_some() {
            return;
        }
        let Some(mut form) = self.new_drawing.take() else {
            return;
        };
        if self.revision != form.revision {
            self.status = "Project changed. Reopen New Document.".into();
            return;
        }
        if std::mem::take(&mut form.returning) {
            form.scan = Some(Job::start(Settings::drawings));
            ctx.request_repaint();
            self.new_drawing = Some(form);
            return;
        }
        if let Some(job) = &form.preparing {
            let wait = surface::dialog(ctx, "draft_wait").show(ctx, |ui| {
                rendering::loading(ui, "Preparing drawing…");
                ui.button("Cancel").clicked()
            });
            if wait.inner || wait.should_close() {
                return;
            }
            if let Some(result) = job.poll(ctx) {
                form.preparing = None;
                match result.and_then(|d| {
                    form.verify()?;
                    Ok(d)
                }) {
                    Ok(d) => {
                        let Some(mut e) = self.publication(Mode::Drawing) else {
                            return;
                        };
                        let index = e.book.documents.len();
                        e.doc = index;
                        e.editable = true;
                        let id = d.id;
                        e.book.documents.push(d);
                        self.draftsman = Some(e);
                        if self.flush_drawing() {
                            self.select_tab(Tab::Drawing(id));
                            ctx.request_repaint();
                            return;
                        }
                        self.draftsman = None;
                        form.error = self.status.clone();
                    }
                    Err(e) => form.error = format!("{e:#}"),
                }
                ctx.request_repaint();
            }
            self.new_drawing = Some(form);
            return;
        }
        form.poll(ctx);
        let mut create = false;
        let mut cancel = false;
        let dialog = surface::dialog(ctx, "new_draftsman").show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 42.).clamp(100., 490.));
            ui.heading("New Document");
            if let Some(s) = &self.state {
                ui.label(format!("Project   {}", s.manifest.name));
            }
            ui.label(format!("Source   {}", self.document_name(Tab::Pcb)));
            ui.separator();
            ui.horizontal(|ui| {
                ui.strong("Document template");
                if ui.button("Templates…").clicked() {
                    form.loading = None;
                    form.returning = true;
                }
            });
            if form.scan.is_some() {
                rendering::loading(ui, "Loading templates…");
            } else {
                egui::ScrollArea::vertical()
                    .max_height(ctx.content_rect().height() * 0.46)
                    .show(ui, |ui| {
                        let mut pick = None;
                        if ui
                            .radio(form.choice == Choice::Blank, "[Default]   Blank A4")
                            .clicked()
                        {
                            pick = Some(Choice::Blank);
                        }
                        if ui
                            .radio(
                                form.choice == Choice::Standard,
                                "Board documentation   ·   Fabrication and assembly",
                            )
                            .clicked()
                        {
                            pick = Some(Choice::Standard);
                        }
                        if form.settings.drawings_visible() {
                            if ui.button("Local template…").clicked()
                                && let Some(p) = rfd::FileDialog::new()
                                    .add_filter("Drawing template", &["edadtemplate"])
                                    .pick_file()
                            {
                                form.paths.insert(p.clone());
                                pick = Some(Choice::Local(p));
                            }
                            for path in &form.paths {
                                let choice = Choice::Local(path.clone());
                                if ui
                                    .radio(
                                        form.choice == choice,
                                        format!("Local · {}", path.display()),
                                    )
                                    .clicked()
                                {
                                    pick = Some(choice);
                                }
                            }
                        }
                        if let Some(choice) = pick {
                            form.explicit = true;
                            form.select(choice);
                        }
                        if form.loading.is_some() {
                            rendering::loading(ui, "Reviewing template…");
                        }
                        if let Some(r) = &form.reviewed {
                            r.summary(ui);
                        }
                        if !form.error.is_empty() {
                            ui.colored_label(ui.visuals().error_fg_color, &form.error);
                        }
                    });
            }
            ui.separator();
            ui.label("Layers for views set to All");
            ui.horizontal_wrapped(|ui| {
                for (flag, label) in
                    form.classes
                        .iter_mut()
                        .zip(["Signal/Plane", "Mask", "Paste", "Silk"])
                {
                    ui.checkbox(flag, label);
                }
            });
            ui.horizontal(|ui| {
                let ready = form.choice != Choice::Unavailable
                    && form.scan.is_none()
                    && (!matches!(form.choice, Choice::Local(_)) || form.reviewed.is_some());
                create = ui.add_enabled(ready, egui::Button::new("OK")).clicked()
                    || (ready
                        && !ui.input(|i| {
                            i.events.iter().any(|e| {
                                matches!(
                                    e,
                                    egui::Event::Key {
                                        key: egui::Key::Enter,
                                        repeat: true,
                                        ..
                                    }
                                )
                            })
                        })
                        && ui
                            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)));
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel || dialog.should_close() {
            return;
        }
        if form.returning {
            self.open_template_preferences();
        } else if create {
            match form.verify() {
                Err(e) => form.error = format!("{e:#}"),
                Ok(()) => {
                    let Some(e) = self.publication(Mode::Drawing) else {
                        return;
                    };
                    let s = e.source;
                    let number = e.book.documents.len() + 1;
                    let classes = form.classes;
                    form.preparing = Some(match form.choice {
                        Choice::Unavailable => return,
                        Choice::Standard => rendering::standard(s),
                        Choice::Blank => {
                            Job::start(move || Ok(Drawing::new(&s, &format!("Drawing{number}"))))
                        }
                        Choice::Local(_) => {
                            let r = form.reviewed.clone().unwrap();
                            Job::start(move || r.create(&s, classes))
                        }
                    });
                    ctx.request_repaint();
                }
            }
        }
        self.new_drawing = Some(form);
    }
}
