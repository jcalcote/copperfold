use super::*;

impl DesktopApp {
    pub(super) fn board_report_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_board_report {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        let text = eda_engine::board_report::board_information(state);
        let modal = egui::Modal::new(egui::Id::unique("board_information")).show(ctx, |ui| {
            ui.heading("Board Information");
            ui.monospace(&text);
            ui.horizontal(|ui| {
                if ui.button("Copy Report").clicked() {
                    ctx.copy_text(text);
                }
                if ui.button("Close").clicked() {
                    ui.close();
                }
            });
        });
        if modal.should_close() {
            self.show_board_report = false;
        }
    }
}
