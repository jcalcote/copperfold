use super::*;
use crate::desktop::surface;
use eda_engine::{
    probe_rules::{SearchOrder, Style, specified, style},
    testpoints::Stage,
};

pub(super) struct Draft {
    stage: Stage,
    net: Option<Id>,
    scope: Option<Id>,
    style: Style,
    lengths: [String; 5],
    count: String,
    baseline: Style,
    old_count: Option<u16>,
    message: String,
}
impl Draft {
    pub fn new(s: &ProjectState, stage: Stage, net: Option<Id>) -> Self {
        let style = style(&s.manifest.constraints, stage, s.manifest.id);
        let count = specified(&s.manifest.constraints, stage, net.unwrap_or(s.manifest.id));
        Self {
            stage,
            net,
            scope: net,
            baseline: style,
            old_count: count,
            message: String::new(),
            style,
            lengths: [
                style.min_land,
                style.max_drill,
                style.edge,
                style.grid,
                style.spacing,
            ]
            .map(|n| {
                if n == 0 {
                    String::new()
                } else {
                    selection::width_mm(n)
                }
            }),
            count: count.map_or_else(String::new, |n| n.to_string()),
        }
    }
    fn read_style(&self) -> Option<Style> {
        let mut style = self.style;
        for (text, n) in self.lengths.iter().zip([
            &mut style.min_land,
            &mut style.max_drill,
            &mut style.edge,
            &mut style.grid,
            &mut style.spacing,
        ]) {
            *n = if text.trim().is_empty() {
                0
            } else {
                eda_model::units::parse_length(text, Unit::Millimeter).ok()?
            };
            if *n < 0 {
                return None;
            }
        }
        Some(style)
    }
}
impl DesktopApp {
    pub(super) fn probe_rule_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.testpoints.rules.take() else {
            return;
        };
        let Some(s) = self.state.as_ref() else {
            return;
        };
        let mut command = None;
        let mut review = false;
        let mut reload = false;
        let source = &s.manifest.constraints;
        let target = &s.pcb.applied_constraints;
        let project = s.manifest.id;
        let mut scope = d.scope.unwrap_or(project);
        let current = style(source, d.stage, project);
        let applied = style(target, d.stage, project);
        let modal = surface::dialog(ctx, "probe_rules").show(ctx, |ui| {
            ui.heading(format!("{:?} Testpoint Rules", d.stage));
            ui.label(format!(
                "{} · Project source · apply by Update PCB",
                s.manifest.workflow()
            ));
            egui::ScrollArea::vertical()
                .max_height(430.)
                .show(ui, |ui| {
                    ui.strong("Project style");
                    egui::Grid::new("probe_lengths").show(ui, |ui| {
                        for (label, field) in [
                            "Minimum exposed land",
                            "Maximum hole",
                            "Minimum board edge distance",
                            "Fixture grid pitch",
                            "Minimum probe spacing",
                        ]
                        .into_iter()
                        .zip(&mut d.lengths)
                        {
                            ui.label(label);
                            ui.add(
                                egui::TextEdit::singleline(field)
                                    .desired_width(82.)
                                    .hint_text("Any"),
                            );
                            ui.label("mm");
                            ui.end_row();
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (label, value) in [
                            ("Top", &mut d.style.exclude_top),
                            ("Bottom", &mut d.style.exclude_bottom),
                            ("SMD pads", &mut d.style.exclude_smd),
                            ("Through pads", &mut d.style.exclude_through),
                            ("Vias", &mut d.style.exclude_vias),
                        ] {
                            let mut allow = !*value;
                            if ui.checkbox(&mut allow, label).changed() {
                                *value = !allow;
                            }
                        }
                    });
                    egui::ComboBox::from_label("Search order")
                        .selected_text(match d.style.search_order {
                            SearchOrder::Largest => "Largest exposed land",
                            SearchOrder::PadsFirst => "Pads first",
                            SearchOrder::ViasFirst => "Vias first",
                        })
                        .show_ui(ui, |ui| {
                            for (v, name) in [
                                (SearchOrder::Largest, "Largest exposed land"),
                                (SearchOrder::PadsFirst, "Pads first"),
                                (SearchOrder::ViasFirst, "Vias first"),
                            ] {
                                ui.selectable_value(&mut d.style.search_order, v, name);
                            }
                        });
                    if let Some(new) = d.read_style() {
                        if ui
                            .add_enabled(
                                current == d.baseline && current != new,
                                egui::Button::new("Set Style Rule"),
                            )
                            .clicked()
                        {
                            command = Some(Command::SetProbeStyle {
                                stage: d.stage,
                                style: new,
                            });
                        }
                    } else {
                        ui.label("Enter nonnegative lengths in mm.");
                    }
                    ui.separator();
                    ui.strong("Usage");
                    let old = d.scope;
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut d.scope, None, "All nets");
                        if let Some(id) = d.net
                            && let Some(n) = s.pcb.nets.iter().find(|n| n.id == id)
                        {
                            ui.selectable_value(&mut d.scope, Some(id), &n.name);
                        }
                    });
                    scope = d.scope.unwrap_or(project);
                    if old != d.scope {
                        d.old_count = specified(source, d.stage, scope);
                        d.count = d.old_count.map_or_else(String::new, |n| n.to_string());
                    }
                    ui.horizontal(|ui| {
                        ui.label("Required sites");
                        ui.add(
                            egui::TextEdit::singleline(&mut d.count)
                                .desired_width(75.)
                                .hint_text("Inherit"),
                        );
                    });
                    ui.label("Zero prohibits assignment. Clear the value to inherit.");
                    let parsed = if d.count.trim().is_empty() {
                        Some(None)
                    } else {
                        d.count.trim().parse::<u16>().ok().map(Some)
                    };
                    let actual = specified(source, d.stage, scope);
                    if let Some(n) = parsed {
                        if ui
                            .add_enabled(
                                actual == d.old_count && n != actual,
                                egui::Button::new("Set Usage Rule"),
                            )
                            .clicked()
                        {
                            command = Some(Command::SetProbeUsage {
                                stage: d.stage,
                                net_id: d.scope,
                                count: n,
                            });
                        }
                    } else {
                        ui.label("Enter a whole number between 0 and 65535.");
                    }
                    if d.baseline != current || actual != d.old_count {
                        ui.label("Project rules changed during editing.");
                        reload = ui.button("Reload Rules").clicked();
                    }
                });
            let pending = current != applied
                || specified(source, d.stage, scope) != specified(target, d.stage, scope);
            if pending {
                ui.label("Project rule changes are pending PCB update.");
            }
            if !d.message.is_empty() {
                ui.label(&d.message);
            }
            ui.horizontal(|ui| {
                review = ui.button("Review PCB Update…").clicked();
                if ui.button("Close").clicked() {
                    ui.close();
                }
            });
        });
        if review {
            self.propose();
            return;
        }
        if modal.should_close() {
            self.testpoints.open = true;
            return;
        }
        if let Some(cmd) = command {
            if self.execute_result(cmd) {
                if self
                    .state
                    .as_ref()
                    .is_some_and(|s| s.manifest.managed().is_some())
                {
                    self.request(Operation::SaveDocument {
                        document_id: project,
                    });
                }
                let s = self.state.as_ref().unwrap();
                d.baseline = style(&s.manifest.constraints, d.stage, project);
                d.old_count = specified(&s.manifest.constraints, d.stage, scope);
                d.message = if self.documents.dirty.contains(&project) {
                    format!("Project changed. Save before PCB update. {}", self.status)
                } else {
                    "Project rule saved. Review PCB Update to apply it.".into()
                };
            } else {
                d.message = self.status.clone();
            }
        }
        if reload {
            d = Draft::new(self.state.as_ref().unwrap(), d.stage, d.net);
        }
        self.testpoints.rules = Some(d);
    }
}
