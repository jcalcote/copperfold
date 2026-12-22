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
    project_count: Option<u16>,
    net_count: Option<u16>,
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
            project_count: specified(&s.manifest.constraints, stage, s.manifest.id),
            net_count: net.and(count),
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
    // Both editors share one draft. A successful write can acknowledge only
    // its own field, even if refresh observes another session edit as well.
    fn stale(&self, s: &ProjectState) -> bool {
        let source = &s.manifest.constraints;
        let project = s.manifest.id;
        self.baseline != style(source, self.stage, project)
            || self.project_count != specified(source, self.stage, project)
            || self.net.is_some_and(|net| {
                !s.pcb.nets.iter().any(|n| n.id == net)
                    || self.net_count != specified(source, self.stage, net)
            })
    }
    fn acknowledge(&mut self, command: &Command) {
        match command {
            Command::SetProbeStyle { style, .. } => self.baseline = *style,
            Command::SetProbeUsage {
                net_id: Some(_),
                count,
                ..
            } => self.net_count = *count,
            Command::SetProbeUsage {
                net_id: None,
                count,
                ..
            } => self.project_count = *count,
            _ => unreachable!(),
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
        let stale = d.stale(s);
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
                    if d.style.search_order != SearchOrder::Largest {
                        let pads = d.style.search_order == SearchOrder::PadsFirst;
                        let mut change = ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowUp)
                                || i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowDown)
                        });
                        ui.horizontal(|ui| {
                            for (first, name) in [
                                (true, if pads { "1 Pads" } else { "1 Vias" }),
                                (false, if pads { "2 Vias" } else { "2 Pads" }),
                            ] {
                                ui.label(name)
                                    .on_hover_text("Shift+Up/Down to change priority")
                                    .context_menu(|ui| {
                                        if ui
                                            .button(if first { "Move Down" } else { "Move Up" })
                                            .clicked()
                                        {
                                            change = true;
                                            ui.close();
                                        }
                                    });
                            }
                        });
                        if change {
                            d.style.search_order = if pads {
                                SearchOrder::ViasFirst
                            } else {
                                SearchOrder::PadsFirst
                            };
                        }
                    }
                    if let Some(new) = d.read_style() {
                        if ui
                            .add_enabled(
                                !stale && current != new,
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
                        d.count = specified(source, d.stage, scope)
                            .map_or_else(String::new, |n| n.to_string());
                    }
                    ui.horizontal(|ui| {
                        ui.label("Required sites");
                        ui.add(
                            egui::TextEdit::singleline(&mut d.count)
                                .desired_width(75.)
                                .hint_text("Inherit"),
                        );
                    });
                    ui.label("0 prohibits. Blank inherits. No project minimum means optional.");
                    let describe =
                        |group: &[eda_model::Constraint]| match specified(group, d.stage, scope)
                            .or_else(|| specified(group, d.stage, project))
                        {
                            None => "optional".to_owned(),
                            Some(0) => "prohibited".to_owned(),
                            Some(n) => format!("{n} required"),
                        };
                    ui.label(format!(
                        "Source · {}     PCB · {}",
                        describe(source),
                        describe(target)
                    ));
                    let parsed = if d.count.trim().is_empty() {
                        Some(None)
                    } else {
                        d.count.trim().parse::<u16>().ok().map(Some)
                    };
                    let actual = specified(source, d.stage, scope);
                    if let Some(n) = parsed {
                        if ui
                            .add_enabled(!stale && n != actual, egui::Button::new("Set Usage Rule"))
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
                });
            if stale {
                ui.colored_label(
                    Color32::ORANGE,
                    "Project rules changed during editing. Reload before applying either rule.",
                );
                reload = ui.button("Reload Rules").clicked();
            }
            let pending = current != applied
                || specified(source, d.stage, project) != specified(target, d.stage, project)
                || specified(source, d.stage, scope) != specified(target, d.stage, scope);
            if current != applied {
                ui.label(format!("PCB search order · {:?}", applied.search_order))
                    .on_hover_text(format!("Applied style (native units) · {applied:?}"));
            }
            if pending {
                ui.label("Project rule changes are pending PCB update.");
            }
            if !d.message.is_empty() {
                ui.label(&d.message);
            }
            ui.horizontal(|ui| {
                review = ui
                    .add_enabled(!stale, egui::Button::new("Review PCB Update…"))
                    .clicked();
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
            if !stale && self.execute_result(cmd.clone()) {
                d.acknowledge(&cmd);
                if self
                    .state
                    .as_ref()
                    .is_some_and(|s| s.manifest.managed().is_some())
                {
                    self.request(Operation::SaveDocument {
                        document_id: project,
                    });
                }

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
            let s = self.state.as_ref().unwrap();
            let net = d.net.filter(|id| s.pcb.nets.iter().any(|n| n.id == *id));
            let all = d.scope.is_none();
            d = Draft::new(s, d.stage, net);
            if all {
                d.scope = None;
                d.count = d.project_count.map_or_else(String::new, |n| n.to_string());
            }
        }
        self.testpoints.rules = Some(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn probe_editor_never_acknowledges_an_unrelated_write() {
        let mut s = eda_engine::fixture::project_only("stale");
        let stage = Stage::Fabrication;
        let style = Style {
            exclude_top: true,
            spacing: 393701,
            ..Default::default()
        };
        let mut d = Draft::new(&s, stage, None);
        eda_engine::probe_rules::set_style(&mut s, stage, style).unwrap();
        assert!(d.stale(&s));
        d.acknowledge(&Command::SetProbeUsage {
            stage,
            net_id: None,
            count: None,
        });
        assert!(d.stale(&s));
        let mut d = Draft::new(&s, stage, None);
        assert!(!d.stale(&s));
        assert_eq!(d.read_style(), Some(style));
        eda_engine::probe_rules::set_usage(&mut s, stage, None, Some(1)).unwrap();
        assert!(d.stale(&s));
        d.acknowledge(&Command::SetProbeStyle { stage, style });
        assert!(d.stale(&s));
        let d = Draft::new(&s, stage, None);
        assert!(!d.stale(&s));
        assert_eq!(d.count, "1");
    }
}
