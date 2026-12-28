use super::*;
use crate::desktop::surface;
use eda_engine::health::{Issue, inspect};

#[derive(Default)]
pub(super) struct Health {
    owner: Option<Id>,
    revision: Option<u64>,
    issues: Vec<Issue>,
    active: bool,
    disabled: bool,
    only: bool,
    selected: bool,
    issue: Option<Id>,
    preview: Option<(ProjectRevision, Vec<Id>)>,
    warning: Option<String>,
    search: String,
}
impl Health {
    fn run(&mut self, s: &ProjectState) {
        self.revision = (!self.disabled).then_some(s.pcb.revision);
        self.issues = if self.disabled { vec![] } else { inspect(s) };
        self.issue = None;
    }
    fn open(&mut self, s: &ProjectState) {
        if self.owner != Some(s.pcb.id) {
            *self = Self {
                owner: Some(s.pcb.id),
                selected: true,
                ..Default::default()
            };
            self.run(s);
        }
    }
    fn tools(&mut self, ui: &mut egui::Ui, run: &mut bool, fix: &mut bool, can_fix: bool) {
        *run |= ui
            .add_enabled(!self.disabled, egui::Button::new("Run Check"))
            .clicked();
        *fix |= ui
            .add_enabled(can_fix, egui::Button::new("Fix Issues…"))
            .clicked();
    }
}
impl DesktopApp {
    pub(super) fn health_properties(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(s) = self.state.as_ref() else {
            return false;
        };
        let h = &mut self.health;
        h.open(s);
        let stale = h.revision.is_some_and(|r| r != s.pcb.revision);
        let status = if h.disabled {
            "Disabled".into()
        } else if stale {
            "Stale".into()
        } else if h.revision.is_none() {
            "Unchecked".into()
        } else if h.issues.is_empty() {
            "Clean".into()
        } else {
            format!("{} critical", h.issues.len())
        };
        let color = if h.disabled || h.revision.is_none() {
            ui.visuals().weak_text_color()
        } else if stale {
            egui::Color32::LIGHT_BLUE
        } else if h.issues.is_empty() {
            egui::Color32::LIGHT_GREEN
        } else {
            ui.visuals().warn_fg_color
        };
        ui.strong("Board");
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut h.active, false, "General");
            ui.selectable_value(
                &mut h.active,
                true,
                egui::RichText::new(format!("Health Check · {status}")).color(color),
            );
        });
        if !h.active {
            return false;
        }
        let mut run = false;
        let mut fix = false;
        ui.add(
            egui::TextEdit::singleline(&mut h.search)
                .hint_text("Search checks")
                .desired_width(ui.available_width()),
        );
        if stale {
            egui::Frame::new()
                .fill(Color32::from_rgb(41, 102, 153))
                .inner_margin(5)
                .show(ui, |ui| {
                    ui.colored_label(Color32::WHITE, "Health Check results are outdated");
                    run |= ui.button("Check All").clicked();
                });
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong("Checks");
            ui.checkbox(&mut h.only, "Show issues only");
            if h.only {
                ui.small("Severity (high first)");
            }
        });
        let mut enabled = !h.disabled;
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Category · Issues ({status})"));
            ui.checkbox(&mut enabled, "All");
        });
        let can_fix = !stale && !h.disabled && h.issues.iter().any(|i| !i.locked);
        let visible = (!h.only || !h.issues.is_empty())
            && "polygons shelved/modified polygons".contains(&h.search.to_lowercase());
        if visible {
            ui.label(format!("Polygons · {status}"));
            ui.horizontal_wrapped(|ui| {
                let r = ui.selectable_label(h.selected, "Shelved/Modified Polygons");
                if r.clicked() || r.secondary_clicked() {
                    h.selected = true;
                }
                r.context_menu(|ui| {
                    h.tools(ui, &mut run, &mut fix, can_fix);
                    if run || fix {
                        ui.close();
                    }
                });
                ui.checkbox(&mut enabled, &status);
            });
        }
        if enabled == h.disabled {
            h.disabled = !enabled;
            h.revision = None;
            h.issues.clear();
            h.issue = None;
        }
        run |= ui.button("Check All").clicked();
        if visible && h.selected {
            ui.separator();
            ui.colored_label(color, format!("Issues · {status}"));
            let mut locate = None;
            egui::ScrollArea::vertical()
                .max_height(120.)
                .show(ui, |ui| {
                    for issue in &h.issues {
                        if ui
                            .add_enabled(
                                !stale,
                                egui::Button::selectable(
                                    h.issue == Some(issue.id),
                                    (surface::gutter("Health Warning"), issue.label.as_str()),
                                ),
                            )
                            .clicked()
                        {
                            h.issue = Some(issue.id);
                            locate = Some((issue.id, issue.position));
                        }
                    }
                });
            ui.horizontal_wrapped(|ui| h.tools(ui, &mut run, &mut fix, can_fix));
            ui.label(
                "Info · Critical for fabrication. Shelved polygons omit copper from the board.",
            );
            ui.label("How to fix · Review the affected polygons, restore intended copper, then verify fills and rerun DRC.");
            if let Some((id, position)) = locate {
                let layer = s
                    .pcb
                    .board
                    .pours
                    .polygons
                    .iter()
                    .find(|z| z.id == id)
                    .map(|z| z.layer);
                if let Some(layer) = layer {
                    self.activate_layer(layer);
                }
                self.focused = Some((Tab::Pcb, position));
                self.jump_marker = self.focused;
                return true;
            }
        }
        if run {
            h.run(s);
        }
        if fix && let Some(rev) = self.revision {
            h.preview = Some((rev, vec![]));
        }
        ui.small(
            "User mode · active fills follow current geometry. Output safeguards always apply.",
        );
        true
    }
    pub(super) fn health_blocked(&mut self) -> bool {
        if let Some(reason) = self.state.as_ref().and_then(eda_engine::health::blocker) {
            self.health.warning = Some(reason);
            return true;
        }
        false
    }
    pub(super) fn health_windows(&mut self, ctx: &egui::Context) {
        if self.tab == Tab::Pcb
            && let Some(s) = &self.state
        {
            self.health.open(s);
        }
        if let Some(message) = self.health.warning.take() {
            let mut show = false;
            let modal = surface::dialog(ctx, "health output").show(ctx, |ui| {
                surface::title(
                    ui,
                    "PCB Health Check Issues Detected",
                    surface::Size::Review,
                );
                ui.colored_label(Color32::ORANGE, message.as_str());
                ui.horizontal_wrapped(|ui| {
                    show = ui.button("Open PCB Health Check").clicked();
                    ui.add_enabled(false, egui::Button::new("Generate Outputs"));
                    if ui.button("Cancel").clicked() {
                        ui.close_kind(egui::UiKind::Modal);
                    }
                });
            });
            if show {
                self.select_tab(Tab::Pcb);
                self.reset_editor_interaction();
                self.selection.replace(None);
                if let Some(s) = &self.state {
                    let h = &mut self.health;
                    h.open(s);
                    h.active = true;
                    h.selected = true;
                    h.only = false;
                    h.search.clear();
                    h.run(s);
                }
                self.reveal(PanelTab::Properties);
            } else if !modal.should_close() {
                self.health.warning = Some(message);
            }
        }
        if let Some((rev, mut ids)) = self.health.preview.take() {
            let mut restore = false;
            let modal=surface::dialog(ctx,"restore polygons").show(ctx,|ui|{
                surface::title(ui,"Fix Issues · Shelved Polygons",surface::Size::Review);
                ui.label("Restore checked polygons only. Repouring updates dependent lands and can change clearances and connectivity.");
                egui::ScrollArea::vertical().max_height(200.).show(ui,|ui|{
                    for issue in &self.health.issues{
                        let mut yes=ids.contains(&issue.id);
                        if ui.add_enabled(!issue.locked,egui::Checkbox::new(&mut yes,format!("{}{}",issue.label,if issue.locked{" · Locked"}else{""}))).changed(){
                            if yes{ids.push(issue.id);}else{ids.retain(|&id|id!=issue.id);}
                        }
                    }
                });
                if Some(rev)!=self.revision{ui.colored_label(Color32::ORANGE,"Stale preview · cancel and check again");}
                ui.horizontal(|ui|{
                    restore=ui.add_enabled(!ids.is_empty()&&Some(rev)==self.revision,egui::Button::new("Restore and Repour")).clicked();
                    if ui.button("Cancel").clicked(){ui.close_kind(egui::UiKind::Modal);}
                });
            });
            if restore {
                let spec = eda_engine::pours::Action::Shelve {
                    polygons: ids,
                    shelved: false,
                };
                if self.execute_result(Command::CopperTools { spec })
                    && let Some(s) = &self.state
                {
                    let count = eda_engine::pours::fill(s).len();
                    self.health.run(s);
                    self.status = format!(
                        "Repoured · {count} islands · {} remaining health issues · rerun DRC",
                        self.health.issues.len()
                    );
                }
            } else if !modal.should_close() {
                self.health.preview = Some((rev, ids));
            }
        }
    }
}
