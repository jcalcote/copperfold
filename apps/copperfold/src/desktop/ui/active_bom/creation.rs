use super::*;
pub(in super::super) struct Creation {
    revision: ProjectRevision,
    name: String,
    review: anyhow::Result<Option<templates::BomReview>>,
    standard: bool,
    error: String,
}
fn review() -> anyhow::Result<Option<templates::BomReview>> {
    preferences::Preferences::load()?.templates.bom_default()
}
impl DesktopApp {
    pub(in super::super) fn new_bom(&mut self) {
        if self.document_id(Tab::Bom).is_some() {
            self.select_tab(Tab::Bom);
            return;
        }
        if !self.flush_drawing() || !self.finish_label_name() {
            return;
        }
        if let Some(revision) = self.revision {
            self.bom_creation = Some(Creation {
                revision,
                name: "BOM1".into(),
                review: review(),
                standard: false,
                error: String::new(),
            })
        }
    }
    pub(in super::super) fn remove_bom(&mut self) {
        if let Some(expected_revision) = self.revision {
            self.request(Operation::RemoveBom { expected_revision });
            if self.document_id(Tab::Bom).is_none() {
                self.bom_editor = Default::default();
                self.status =
                    "Removed ActiveBOM from project. File and design approvals retained.".into();
            }
        }
    }
    pub(in super::super) fn bom_creation(&mut self, ctx: &egui::Context) {
        let Some(mut c) = self.bom_creation.take() else {
            return;
        };
        let mut save = false;
        let mut cancel = false;
        let modal = surface::dialog(ctx, "new_bom").show(ctx, |ui| {
            ui.set_width(420.);
            ui.heading("Save As · ActiveBOM Document");
            ui.horizontal(|ui| {
                ui.label("File name");
                ui.text_edit_singleline(&mut c.name);
                ui.label(".edabom");
            });
            ui.label(
                "Save creates the file and adds it to this project. Other edits stay unsaved.",
            );
            match &c.review {
                Ok(Some(r)) => {
                    egui::ScrollArea::vertical()
                        .max_height(290.)
                        .show(ui, |ui| r.summary(ui));
                }
                Ok(None) => {
                    ui.label("Standard settings · Production Quantity 1");
                }
                Err(e) => {
                    ui.colored_label(Color32::ORANGE, format!("{e:#}"));
                    if ui.button("Preferences…").clicked() {
                        self.open_template_preferences();
                        cancel = true;
                    }
                    if ui.button("Use standard settings").clicked() {
                        c.standard = true;
                        c.review = Ok(None);
                    }
                }
            }
            ui.colored_label(Color32::ORANGE, &c.error);
            ui.horizontal(|ui| {
                save = ui
                    .add_enabled(c.review.is_ok(), egui::Button::new("Save"))
                    .clicked();
                cancel |= ui.button("Cancel").clicked();
            });
        });
        if cancel || modal.should_close() {
            return;
        }
        if save {
            let verified = match &c.review {
                Ok(Some(r)) => r.verify(),
                Ok(None) if c.standard => Ok(()),
                _ => review().and_then(|r| {
                    anyhow::ensure!(r.is_none(), "Preferences changed. Retry creation.");
                    Ok(())
                }),
            };
            if let Err(e) = verified {
                c.review = Err(e);
            } else {
                let settings = c
                    .review
                    .as_ref()
                    .ok()
                    .and_then(|r| r.as_ref())
                    .map_or_else(Settings::default, |r| r.settings.clone());
                let result = self.client.request(Operation::AddBom {
                    expected_revision: c.revision,
                    name: c.name.clone(),
                    settings: Box::new(settings),
                });
                match result {
                    Ok(r) if r.error_code.is_none() => {
                        self.refresh();
                        self.bom_editor = Default::default();
                        self.open_bom();
                        self.status = "Saved ActiveBOM and project membership".into();
                        return;
                    }
                    Ok(r) => c.error = r.error_message.unwrap_or_default(),
                    Err(e) => c.error = e.to_string(),
                }
            }
        }
        self.bom_creation = Some(c);
    }
}
