use super::*;
use eda_model::mechanical::{Clearance, Scope};
pub(super) struct Rules {
    revision: ProjectRevision,
    draft: Vec<Clearance>,
    index: usize,
    error: String,
}
impl Rules {
    pub fn new(s: &ProjectState, revision: ProjectRevision) -> Self {
        Self {
            revision,
            draft: s.pcb.board.assembly.rules.clone(),
            index: 0,
            error: String::new(),
        }
    }
    fn add(&mut self) {
        let mut n = 1;
        while self
            .draft
            .iter()
            .any(|r| r.name == format!("Clearance {n}"))
        {
            n += 1
        }
        self.index = self.draft.len();
        self.draft.push(Clearance {
            name: format!("Clearance {n}"),
            show_distances: true,
            ..Default::default()
        });
    }
    fn edit(&mut self, ui: &mut egui::Ui, scene: &Scene) {
        ui.strong("Placement • Component Clearance");
        ui.small("Highest priority first. First matching pair in either order wins.");
        ui.horizontal_wrapped(|ui| {
            if ui.button("+ New Rule").clicked() {
                self.add()
            }
            if ui
                .add_enabled(!self.draft.is_empty(), egui::Button::new("Delete"))
                .clicked()
            {
                self.draft.remove(self.index);
                self.index = self.index.min(self.draft.len().saturating_sub(1));
            }
            for (delta, title) in [(-1, "Higher"), (1, "Lower")] {
                let n = self
                    .index
                    .checked_add_signed(delta)
                    .filter(|&i| i < self.draft.len());
                if ui
                    .add_enabled(n.is_some(), egui::Button::new(title))
                    .clicked()
                {
                    let n = n.unwrap();
                    self.draft.swap(n, self.index);
                    self.index = n;
                }
            }
        });
        let label = |scope: Scope| match scope {
            Scope::All => "All".into(),
            Scope::Occurrence(id) => scene.parts.iter().find(|p| p.id == id).map_or_else(
                || format!("Unresolved · {id}"),
                |p| {
                    format!(
                        "{} · {} [{}]",
                        p.name,
                        if p.free { "Free" } else { "Component" },
                        &id.to_string()[..8]
                    )
                },
            ),
        };
        egui::ScrollArea::vertical()
            .id_salt("order")
            .max_height(76.)
            .show(ui, |ui| {
                for (i, r) in self.draft.iter().enumerate() {
                    ui.selectable_value(
                        &mut self.index,
                        i,
                        format!(
                            "{}  {} {}",
                            i + 1,
                            r.name,
                            if r.disabled() { "· Disabled" } else { "" }
                        ),
                    );
                }
            });
        if let Some(rule) = self.draft.get_mut(self.index) {
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut rule.name);
            });
            for (i, scope) in rule.scopes.iter_mut().enumerate() {
                ui.label(
                    [
                        "Where the First Object Matches",
                        "Where the Second Object Matches",
                    ][i],
                );
                egui::ComboBox::from_id_salt(("scope", i))
                    .width(ui.available_width())
                    .selected_text(label(*scope))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(scope, Scope::All, "All");
                        for p in &scene.parts {
                            let item = Scope::Occurrence(p.id);
                            ui.selectable_value(scope, item, label(item));
                        }
                    });
            }
            ui.separator();
            ui.strong("Constraints · mm");
            ui.horizontal_wrapped(|ui| {
                ui.label("Horizontal Clearance");
                super::bodies::millis(ui, &mut rule.horizontal_um);
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Vertical Clearance");
                ui.radio_value(&mut rule.infinite, true, "Infinite");
                ui.radio_value(&mut rule.infinite, false, "Specified");
                ui.add_enabled_ui(!rule.infinite, |ui| {
                    super::bodies::millis(ui, &mut rule.vertical_um)
                });
            });
            ui.small("Negative disables the matched pair. Zero permits touching.");
            ui.checkbox(&mut rule.boundary, "Check clearance by component boundary");
            ui.checkbox(
                &mut rule.exclude_missing,
                "Exclude components without 3D bodies",
            );
            ui.checkbox(&mut rule.show_distances, "Show actual violation distances");
        }
        ui.small("Boundary uses axis-aligned footprint or free-model boxes. Missing geometry needs a footprint and known component height for fallback.");
        if !self.error.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.error);
        }
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn rule_window(&mut self, ctx: &egui::Context) {
        let v = &mut self.mechanical;
        let Some(mut rules) = v.rule_editor.take() else {
            return;
        };
        if self.revision != Some(rules.revision) || !v.active {
            self.status = "Project changed · draft dismissed. Reopen Component Clearance.".into();
            return;
        }
        let Some(scene) = &v.scene else { return };
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        surface::tool("PCB Rules and Constraints")
            .default_width(414.)
            .default_height(538.)
            .max_height((ctx.content_rect().height() - 78.).max(120.))
            .open(&mut open)
            .show(ctx, |ui| {
                form(ui, |ui| rules.edit(ui, scene));
                ui.horizontal(|ui| {
                    apply = ui.button("Apply and Check").clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if !open || cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        if apply {
            if self.execute_result(Command::ComponentClearance {
                rules: rules.draft.clone(),
            }) {
                self.mechanical.message =
                    "Component Clearance applied · see Checks for results".into();
                return;
            }
            rules.error.clone_from(&self.status);
        }
        self.mechanical.rule_editor = Some(rules)
    }
}
