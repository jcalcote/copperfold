use super::*;

#[derive(Default)]
pub(super) struct ZoomHistory {
    views: Vec<Camera>,
    last_motion: Option<Instant>,
}
impl ZoomHistory {
    pub(super) fn remember(&mut self, camera: Camera, continuous: bool) {
        if !continuous
            || self
                .last_motion
                .is_none_or(|t| t.elapsed() > Duration::from_millis(350))
        {
            if self.views.len() == 32 {
                self.views.remove(0);
            }
            if self.views.last() != Some(&camera) {
                self.views.push(camera);
            }
        }
        self.last_motion = continuous.then(Instant::now);
    }
    pub(super) fn pop(&mut self) -> Option<Camera> {
        self.last_motion = None;
        self.views.pop()
    }
}
impl DesktopApp {
    pub(super) fn zoom_menu(&mut self, ui: &mut egui::Ui) {
        if ui
            .add_enabled(
                !self.selection.ids.is_empty(),
                egui::Button::new("Selected Objects"),
            )
            .clicked()
        {
            self.fit_view = Some(FitTarget::Selected);
            self.zoom_open = false;
            ui.close();
        }
        if ui
            .add_enabled(
                !self.zoom_history[usize::from(self.tab == Tab::Pcb)]
                    .views
                    .is_empty(),
                egui::Button::new("Zoom Last"),
            )
            .clicked()
        {
            self.restore_view = true;
            self.zoom_open = false;
            ui.close();
        }
    }
    pub(super) fn zoom_dialog(&mut self, ctx: &egui::Context) {
        if !self.zoom_open {
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("zoom_choices")).show(ctx, |ui| {
            ui.heading("Zoom");
            self.zoom_menu(ui);
            if ui.button("Fit Document").clicked() {
                self.fit_view = Some(FitTarget::Document);
                ui.close();
            }
        });
        if modal.should_close() {
            self.zoom_open = false;
        }
    }
}
