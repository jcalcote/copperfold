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
    revision: ProjectRevision,
    project: PathBuf,
    board: String,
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
    fn layers(&mut self, ui: &mut Ui) {
        ui.vertical(|ui| {
            ui.strong("Layers");
            for (flag, label) in
                self.classes
                    .iter_mut()
                    .zip(["Signal/Plane", "Mask", "Paste", "Silk"])
            {
                ui.checkbox(flag, label)
                    .on_hover_text("Applies to template views set to All");
            }
        });
    }
    fn catalog(&mut self, ui: &mut Ui, width: f32) {
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.strong("Templates");
            egui::Frame::group(ui.style())
                .fill(ui.visuals().extreme_bg_color)
                .show(ui, |ui| {
                    let height = (ui.ctx().content_rect().height() * 0.34).clamp(114., 230.);
                    egui::ScrollArea::vertical()
                        .id_salt("template list")
                        .auto_shrink([false, false])
                        .max_height(height)
                        .show(ui, |ui| {
                            if self.scan.is_some() {
                                rendering::loading(ui, "Loading templates…");
                                return;
                            }
                            let mut pick = None;
                            let mut row = |ui: &mut Ui, choice: Choice, label: &str| {
                                let button =
                                    egui::Button::selectable(self.choice == choice, label).wrap();
                                if ui.add_sized([ui.available_width(), 22.], button).clicked() {
                                    pick = Some(choice);
                                }
                            };
                            row(ui, Choice::Blank, "[Default]   Blank A4");
                            ui.strong("Local");
                            row(
                                ui,
                                Choice::Standard,
                                "Board documentation · Fabrication and assembly",
                            );
                            if self.settings.drawings_visible() {
                                for path in &self.paths {
                                    row(
                                        ui,
                                        Choice::Local(path.clone()),
                                        &path.display().to_string(),
                                    );
                                }
                            }
                            if let Some(choice) = pick {
                                self.explicit = true;
                                self.select(choice);
                            }
                        });
                });
        });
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
        // This command can run on a parked project. A nested menu's close
        // event need not reach the Projects popup in the same frame.
        self.show_owner();
        if self.state.as_ref().is_none_or(|s| s.pcb.id.is_nil()) {
            self.status = "Add a PCB before creating a Draftsman document.".into();
            return;
        }
        if !self.flush_drawing() {
            return;
        }
        let Some(revision) = self.revision else {
            return;
        };
        self.new_drawing = Some(NewDocument {
            revision,
            project: self.client.record.manifest_path.clone(),
            board: self.document_name(Tab::Pcb),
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
        if self.revision != Some(form.revision)
            || self.client.record.manifest_path != form.project
            || self.document_name(Tab::Pcb) != form.board
        {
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
                    self.verify_owner(form.revision)?;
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
            let width = (ctx.content_rect().width() - 42.).clamp(100., 560.);
            ui.set_width(width);
            ui.vertical_centered(|ui| {ui.strong("New Document");});
            ui.separator();
            egui::ScrollArea::vertical().id_salt("creation options")
                .max_height((ctx.content_rect().height()-120.).max(60.))
                .show(ui, |ui| {
                    let w = ui.available_width();
                    if w < 380. {
                        form.catalog(ui, w);
                        form.layers(ui);
                    } else {
                        ui.horizontal_top(|ui| {
                            form.catalog(ui, w - 150.);
                            form.layers(ui);
                        });
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Templates…").clicked() {
                            form.loading = None;
                            form.returning = true;
                        }
                        if form.settings.drawings_visible() && ui.button("Local template…").clicked()
                            && let Some(path) = rfd::FileDialog::new()
                                .add_filter("Drawing template", &eda_format::native::DRAWING_TEMPLATE.0).pick_file() {
                            form.paths.insert(path.clone());
                            form.explicit = true;
                            form.select(Choice::Local(path));
                        }
                    });
                    if form.loading.is_some() {
                        rendering::loading(ui, "Reviewing template…");
                    }
                    if let Some(r) = &form.reviewed { r.summary(ui); }
                    if !form.error.is_empty() {
                        ui.colored_label(ui.visuals().error_fg_color, &form.error);
                    }
                    ui.separator();
                    let project = form.project.display().to_string();
                    for (label, value) in [("Project", &project), ("Document", &form.board)] {
                        ui.horizontal_top(|ui| {
                            ui.add_sized([76.,20.],egui::Label::new(label));
                            ui.add(egui::Label::new(egui::RichText::new(value).strong()).wrap());
                        });
                    }
                    let guidance = "To change the source, cancel and start from the desired project in Projects.";
                    ui.small(guidance);
                });
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui| {
                cancel = ui.add_sized([80.,24.],egui::Button::new("Cancel")).clicked();
                let ready = form.choice != Choice::Unavailable
                    && form.scan.is_none()
                    && (!matches!(form.choice, Choice::Local(_)) || form.reviewed.is_some());
                let ok = egui::Button::new("OK")
                    .min_size(egui::vec2(80.,24.))
                    .stroke(egui::Stroke::new(1.,ui.visuals().selection.bg_fill));
                create = ui.add_enabled(ready, ok).clicked()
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
