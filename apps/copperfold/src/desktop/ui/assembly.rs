use super::*;
impl DesktopApp {
    pub(super) fn assembly_panel(&mut self, ui: &mut egui::Ui) {
        ui.strong("Components");
        ui.add(
            egui::TextEdit::singleline(&mut self.assembly_search)
                .hint_text("Designator, value or footprint"),
        );
        let q = self.assembly_search.trim().to_lowercase();
        let Some(state) = &self.state else {
            return;
        };
        for part in eda_engine::assembly::placements(state) {
            if [part.designator, part.value, part.footprint]
                .iter()
                .any(|s| s.to_lowercase().contains(&q))
                && ui
                    .selectable_label(
                        self.selection.contains(part.id),
                        format!("{} · {}", part.designator, part.value),
                    )
                    .on_hover_text(part.footprint)
                    .clicked()
            {
                if !self.pcb_ui.filter.components
                    || !self.allows(part.id)
                    || !self.pick_layer(
                        if state
                            .pcb
                            .components
                            .iter()
                            .any(|c| c.id == part.id && c.bottom)
                        {
                            Layer::BottomCopper
                        } else {
                            Layer::TopCopper
                        },
                    )
                {
                    self.status = "Component excluded by selection filter or hidden layer".into();
                    continue;
                }
                self.selection.pick(
                    Some(part.id),
                    ui.input(|i| i.modifiers.shift || i.modifiers.command),
                );
                self.focused = Some((Tab::Pcb, part.position));
                self.jump_marker = self.focused;
            }
        }
    }
}
