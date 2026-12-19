use super::*;
use crate::desktop::surface;
use eda_session::local_history::Version;
pub(super) struct Versions {
    document_id: Id,
    name: String,
    versions: Vec<Version>,
    selected: Option<usize>,
    revision: ProjectRevision,
}
impl DesktopApp {
    pub(super) fn open_local_history(&mut self) {
        let Some(document_id) = self.document_id(self.tab) else {
            return;
        };
        match self
            .client
            .request(Operation::LocalVersions { document_id })
        {
            Ok(response) => match response.result.and_then(|v| serde_json::from_value(v).ok()) {
                Some(versions) => {
                    self.local_versions = Some(Versions {
                        document_id,
                        name: self.document_name(self.tab),
                        versions,
                        selected: None,
                        revision: response.project_revision,
                    })
                }
                None => {
                    self.status = response
                        .error_message
                        .unwrap_or_else(|| "Cannot read local history".into())
                }
            },
            Err(e) => self.status = e.to_string(),
        }
    }
    pub(super) fn history_dialog(&mut self, ctx: &egui::Context) {
        let Some(h) = &mut self.local_versions else {
            return;
        };
        let mut operation = None;
        let mut refresh = false;
        let dialog = surface::dialog(ctx, "local_history").show(ctx, |ui| {
            ui.set_min_width(350.);
            ui.heading("Local History");
            ui.label(&h.name);
            if h.versions.is_empty() {
                ui.label("No earlier saves for this document.");
            }
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            for (i, v) in h.versions.iter().enumerate() {
                let minutes = now.saturating_sub(v.saved_unix_seconds) / 60;
                ui.selectable_value(
                    &mut h.selected,
                    Some(i),
                    format!(
                        "Revision {} · {} min ago · {} bytes",
                        v.revision, minutes, v.bytes
                    ),
                );
            }
            let fresh = self.revision == Some(h.revision);
            if !fresh {
                ui.label("Project changed. Refresh to review current versions.");
            }
            ui.label("Restoring replaces this document in the editor. Review it before saving.");
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
                if ui.button("Refresh").clicked() {
                    refresh = true;
                }
                if ui
                    .add_enabled(
                        fresh && h.selected.is_some(),
                        egui::Button::new("Restore to Editor"),
                    )
                    .clicked()
                    && let Some(i) = h.selected
                {
                    operation = Some(Operation::RestoreLocalVersion {
                        document_id: h.document_id,
                        key: h.versions[i].key.clone(),
                        expected_revision: h.revision,
                    });
                    ui.close();
                }
            });
        });
        if dialog.should_close() {
            self.local_versions = None;
        }
        if refresh {
            self.open_local_history();
        }
        if let Some(op) = operation {
            self.request(op);
        }
    }
}
