use super::*;
use eda_model::routing::{Build, NetClass, Policy, Profile, Rule};
#[derive(Default)]
pub(super) struct Editor {
    planning: super::planning::Controls,
    draft: Option<Policy>,
    revision: Option<ProjectRevision>,
    pub(super) tab: usize,
    pub(super) row: usize,
    class: usize,
    filter: String,
    net: Option<Id>,
    layer: Option<Layer>,
}
impl DesktopApp {
    pub(super) fn physical_manager(&mut self, ctx: &egui::Context, mut state: ProjectState) {
        let mut open = true;
        let mut ed = std::mem::take(&mut self.physical_ui);
        let mut p = ed.draft.take().unwrap_or_else(|| {
            ed.revision = self.revision;
            state.pcb.board.routing.clone()
        });
        let mut apply = false;
        let mut reload = false;
        let window = egui::Window::new("Constraint Manager")
            .open(&mut open)
            .default_width(860.);
        window.show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, title) in [
                    "Physical Rules",
                    "Net Classes",
                    "Fabrication",
                    "Applicable Rules",
                    "Source Rules",
                    "Routing Topology",
                    "Clearance & Escape",
                    "Routing Costs",
                ]
                .into_iter()
                .enumerate()
                {
                    ui.selectable_value(&mut ed.tab, i, title);
                }
            });
            ui.separator();
            egui::ScrollArea::both()
                .id_salt(ed.tab)
                .max_height((ctx.content_rect().height() - 225.).max(190.))
                .show(ui, |ui| {
                    ui.set_min_width(815.);
                    match ed.tab {
                        0 => ed.rules(ui, &mut p, &state),
                        1 => ed.classes(ui, &mut p, &state),
                        2 => profiles(ui, &mut p),
                        3 => {
                            state.pcb.board.routing = p.clone();
                            ed.inspect(ui, &state)
                        }
                        5 => ed.planning.intent(ui, &state, &mut p.planning),
                        6 => super::planning::escape(ui, &state, &mut p.planning),
                        7 => super::planning::weights(ui, &state, &mut p.planning),
                        _ => self.constraint_editor(ui, &state),
                    }
                });
            ui.separator();
            let stale = ed.revision != self.revision;
            let valid = p.validate(&state.pcb);
            if stale {
                ui.colored_label(
                    Color32::ORANGE,
                    "Board changed. Reload before applying PCB rules.",
                );
            } else if let Err(msg) = valid {
                ui.colored_label(Color32::ORANGE, msg);
            }
            ui.horizontal(|ui| {
                apply = ui
                    .add_enabled(
                        !stale
                            && valid.is_ok()
                            && self
                                .state
                                .as_ref()
                                .is_some_and(|s| s.pcb.board.routing != p),
                        egui::Button::new("Apply PCB Rules"),
                    )
                    .clicked();
                reload = ui
                    .button("Reload")
                    .on_hover_text("Discard the working copy and reload PCB rules")
                    .clicked();
                ui.small("Close to discard unapplied PCB edits. Dimensions in µm.");
            });
        });
        if apply && self.execute_result(Command::SetRoutingPolicy { policy: p.clone() }) {
            ed.revision = self.revision;
            self.status =
                "PCB rules applied. Run Design Rule Check to review existing copper.".into();
        }
        if !reload && open {
            ed.draft = Some(p)
        }
        self.physical_ui = ed;
        self.show_constraints = open;
    }
}
fn field(ui: &mut egui::Ui, v: &mut u32) {
    ui.add(egui::DragValue::new(v).range(1..=100000));
}
pub(super) fn pick<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut Option<T>,
    choices: impl Iterator<Item = (T, String)>,
) {
    let options: Vec<_> = choices.collect();
    let title = options
        .iter()
        .find(|(k, _)| Some(k) == value.as_ref())
        .map_or("All", |(_, s)| s.as_str());
    egui::ComboBox::from_label(name)
        .selected_text(title)
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, "All");
            for (id, s) in options {
                ui.selectable_value(value, Some(id), s);
            }
        });
}
fn unique(prefix: &str, names: impl Iterator<Item = String>) -> String {
    let names: Vec<_> = names.collect();
    (1..)
        .map(|i| format!("{prefix} {i}"))
        .find(|n| !names.contains(n))
        .unwrap()
}
impl Editor {
    fn classes(&mut self, ui: &mut egui::Ui, p: &mut Policy, s: &ProjectState) {
        ui.horizontal(|ui| {
            if ui.button("Add Class").clicked() {
                self.class = p.classes.len();
                p.classes.push(NetClass {
                    name: unique("Class", p.classes.iter().map(|c| c.name.clone())),
                    nets: vec![],
                });
            }
            ui.label("Nets can belong to multiple classes.");
        });
        ui.horizontal_wrapped(|ui| {
            for (i, c) in p.classes.iter().enumerate() {
                ui.selectable_value(&mut self.class, i, format!("{} ({})", c.name, c.nets.len()));
            }
        });
        self.class = self.class.min(p.classes.len().saturating_sub(1));
        let Some(c) = p.classes.get_mut(self.class) else {
            return;
        };
        let old = c.name.clone();
        let mut remove = false;
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut c.name);
            remove = ui
                .add_enabled(
                    !p.rules.iter().any(|r| r.class.as_ref() == Some(&old)),
                    egui::Button::new("Remove Class"),
                )
                .on_disabled_hover_text("Remove class references from rules first")
                .clicked();
            ui.label("Filter");
            ui.text_edit_singleline(&mut self.filter);
        });
        if remove {
            p.classes.remove(self.class);
            return;
        }
        if old != c.name {
            for r in &mut p.rules {
                if r.class.as_ref() == Some(&old) {
                    r.class = Some(c.name.clone())
                }
            }
        }
        let query = self.filter.to_lowercase();
        for n in &s.pcb.nets {
            if n.name.to_lowercase().contains(&query) {
                let mut yes = c.nets.contains(&n.id);
                if ui.checkbox(&mut yes, &n.name).changed() {
                    if yes {
                        c.nets.push(n.id)
                    } else {
                        c.nets.retain(|id| *id != n.id)
                    }
                }
            }
        }
    }
    fn rules(&mut self, ui: &mut egui::Ui, p: &mut Policy, s: &ProjectState) {
        ui.horizontal(|ui| {
            if ui.button("Add Rule").clicked() {
                self.row = p.rules.len();
                p.rules.push(Rule {
                    name: unique("Rule", p.rules.iter().map(|r| r.name.clone())),
                    width: Some([150, 250, 500].map(Some)),
                    ..Default::default()
                });
            }
            ui.label("Highest priority first. Each size cell uses its first enabled match. A dash means inherit.");
        });
        self.row = self.row.min(p.rules.len().saturating_sub(1));
        egui::Grid::new("priority").striped(true).show(ui, |ui| {
            for label in [
                "Priority",
                "Enabled",
                "Rule",
                "Width",
                "Clearance",
                "Via Ø",
                "Drill",
            ] {
                ui.strong(label);
            }
            ui.end_row();
            for (i, r) in p.rules.iter_mut().enumerate() {
                let mut yes = !r.disabled;
                if ui
                    .selectable_label(self.row == i, format!("#{}", i + 1))
                    .clicked()
                {
                    self.row = i
                }
                ui.checkbox(&mut yes, "");
                r.disabled = !yes;
                if ui.selectable_label(self.row == i, &r.name).clicked() {
                    self.row = i
                }
                let range = |v: Option<[Option<u32>; 3]>| {
                    v.map_or("—".into(), |r| {
                        r.map(|v| v.map_or("—".into(), |n| n.to_string()))
                            .join(" / ")
                    })
                };
                ui.label(range(r.width));
                ui.label(r.clearance.map_or("—".into(), |v| v.to_string()));
                ui.label(range(r.diameter));
                ui.label(range(r.drill));
                ui.end_row();
            }
        });
        if p.rules.is_empty() {
            ui.label("Using the applied project and net settings. Add a rule to override routing sizes or increase clearance.");
            return;
        }
        let i = self.row;
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut p.rules[i].name);
            if ui
                .add_enabled(i > 0, egui::Button::new("Move Up"))
                .clicked()
            {
                p.rules.swap(i, i - 1);
                self.row -= 1;
            }
            if ui
                .add_enabled(i + 1 < p.rules.len(), egui::Button::new("Move Down"))
                .clicked()
            {
                p.rules.swap(i, i + 1);
                self.row += 1;
            }
            if ui.button("Remove Rule").clicked() {
                p.rules.remove(i);
            }
        });
        let Some(r) = p.rules.get_mut(self.row) else {
            return;
        };
        if let Some(laser) = r.laser {
            ui.label(if laser {
                "Laser microvias only"
            } else {
                "Mechanical vias only"
            });
        }
        ui.label(
            "Match all selected conditions. Component scope includes every net touching its pads.",
        );
        ui.horizontal_wrapped(|ui| {
            pick(
                ui,
                "Class",
                &mut r.class,
                p.classes.iter().map(|c| (c.name.clone(), c.name.clone())),
            );
            pick(
                ui,
                "Net",
                &mut r.net,
                s.pcb.nets.iter().map(|n| (n.id, n.name.clone())),
            );
            pick(
                ui,
                "Component",
                &mut r.component,
                s.pcb
                    .components
                    .iter()
                    .map(|c| (c.id, c.designator.clone())),
            );
            pick(
                ui,
                "Layer",
                &mut r.layer,
                s.pcb
                    .board
                    .layers()
                    .into_iter()
                    .map(|l| (l, s.pcb.board.title(l))),
            );
        });
        egui::Grid::new("limits").striped(true).show(ui, |ui| {
            for h in ["Constraint", "Minimum", "Preferred", "Maximum"] {
                ui.strong(h);
            }
            ui.end_row();
            for (label, limits, init) in [
                ("Width", &mut r.width, [150, 250, 500]),
                ("Via diameter", &mut r.diameter, [500, 650, 900]),
                ("Drill", &mut r.drill, [200, 300, 400]),
            ] {
                let mut enabled = limits.is_some();
                if ui.checkbox(&mut enabled, label).changed() {
                    *limits = enabled.then_some(init.map(Some));
                }
                if let Some(values) = limits {
                    for (v, start) in values.iter_mut().zip(init) {
                        ui.horizontal(|ui| {
                            let mut set = v.is_some();
                            if ui
                                .checkbox(&mut set, "")
                                .on_hover_text("Unchecked values inherit from lower priority rows")
                                .changed()
                            {
                                *v = set.then_some(start);
                            }
                            if let Some(n) = v {
                                field(ui, n);
                            }
                        });
                    }
                }
                ui.end_row();
            }
            let mut enabled = r.clearance.is_some();
            if ui.checkbox(&mut enabled, "Clearance").changed() {
                r.clearance = enabled.then_some(250);
            }
            if let Some(v) = &mut r.clearance {
                field(ui, v)
            }
            ui.end_row();
        });
        ui.small("Clearance can only increase the project minimum. Check the result under Applicable Rules.");
    }
    fn inspect(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        let b = &s.pcb.board;
        let p = &b.routing;
        let Some(first) = s.pcb.nets.first() else {
            ui.label("Update the PCB to inspect nets.");
            return;
        };
        let n = self
            .net
            .filter(|n| s.pcb.nets.iter().any(|x| x.id == *n))
            .unwrap_or(first.id);
        let mut layer = self
            .layer
            .filter(|l| b.mask() & l.bit() != 0)
            .unwrap_or(b.layers()[0]);
        let mut id = n;
        ui.horizontal(|ui| {
            egui::ComboBox::from_label("Net")
                .selected_text(&s.pcb.nets.iter().find(|v| v.id == n).unwrap().name)
                .show_ui(ui, |ui| {
                    for v in &s.pcb.nets {
                        ui.selectable_value(&mut id, v.id, &v.name);
                    }
                });
            egui::ComboBox::from_label("Layer")
                .selected_text(b.title(layer))
                .show_ui(ui, |ui| {
                    for l in b.layers() {
                        ui.selectable_value(&mut layer, l, b.title(l));
                    }
                });
        });
        self.net = Some(id);
        self.layer = Some(layer);
        let base = eda_engine::checks::constraints(s);
        let r = eda_engine::checks::physical::resolve(s, id, layer.bit(), &base);
        let v = &r.settings;
        ui.label(format!(
            "Draft including manufacturing limits · {}",
            p.active.as_deref().unwrap_or("No active profile")
        ));
        egui::Grid::new("winners").striped(true).show(ui, |ui| {
            for h in [
                "Property",
                "Minimum",
                "Preferred",
                "Maximum",
                "Matching override",
            ] {
                ui.strong(h);
            }
            ui.end_row();
            for (label, values, sources) in [
                (
                    "Width",
                    [
                        Some(v.default_track_width),
                        v.preferred_track_width,
                        v.maximum_track_width,
                    ],
                    r.sources[0],
                ),
                (
                    "Clearance",
                    [Some(v.copper_clearance), None, None],
                    [r.clearance, None, None],
                ),
                ("Via diameter", v.via_diameter, r.sources[1]),
                ("Drill", v.via_drill, r.sources[2]),
            ] {
                ui.label(label);
                let mut seen = vec![];
                for (x, source) in values.into_iter().zip(sources) {
                    let mut display =
                        x.map_or("—".into(), |n| format!("{} mm", selection::width_mm(n)));
                    if let Some(i) = source {
                        display.push_str(&format!("  #{}", i + 1));
                        if !seen.contains(&i) {
                            seen.push(i);
                        }
                    }
                    ui.label(display);
                }
                ui.label(if seen.is_empty() {
                    "Inherited".to_string()
                } else {
                    seen.iter()
                        .map(|&i| format!("#{} {}", i + 1, p.rules[i].name))
                        .collect::<Vec<_>>()
                        .join("\n")
                });
                ui.end_row();
            }
        });
        if v.maximum_track_width
            .is_some_and(|max| max < v.default_track_width)
        {
            ui.colored_label(
                Color32::ORANGE,
                "No valid track width. Check the profile minimum and rule maximum.",
            );
        }
        if let Err(reason) = eda_engine::checks::via::size(
            v,
            v.preferred_track_width.unwrap_or(v.default_track_width),
            eda_engine::checks::via::SizeMode::Preferred,
        ) {
            ui.colored_label(
                Color32::ORANGE,
                format!("Preferred via unavailable · {reason}"),
            );
        }
        ui.small("A via uses the first matching size rule across its span. Different nets use the larger clearance on each shared layer.");
    }
}
fn profiles(ui: &mut egui::Ui, p: &mut Policy) {
    ui.horizontal(|ui| {
        if ui.button("Add Profile").clicked() {
            p.profiles.push(Profile {
                name: unique("Profile", p.profiles.iter().map(|f| f.name.clone())),
                width: 150,
                clearance: 150,
                drill: 300,
                ring: 125,
                build: Build::Review,
            });
        }
        ui.radio_value(&mut p.active, None, "No profile");
    });
    ui.label("Use your fabricator’s limits. Starting values are examples. All four dimensions are minimums.");
    let mut remove = None;
    egui::Grid::new("profiles").striped(true).show(ui, |ui| {
        for label in [
            "Use",
            "Profile",
            "Width",
            "Gap",
            "Drill",
            "Ring",
            "Drill construction",
            "",
        ] {
            ui.strong(label);
        }
        ui.end_row();
        for (i, f) in p.profiles.iter_mut().enumerate() {
            ui.radio_value(&mut p.active, Some(f.name.clone()), "");
            let active = p.active.as_ref() == Some(&f.name);
            ui.add_sized([145., 21.], egui::TextEdit::singleline(&mut f.name));
            if active {
                p.active = Some(f.name.clone())
            }
            for v in [&mut f.width, &mut f.clearance, &mut f.drill, &mut f.ring] {
                field(ui, v)
            }
            let builds = [
                (Build::Review, "Review only"),
                (Build::Standard, "Standard"),
                (Build::Reversed, "Reversed"),
                (Build::ThroughOnly, "Through only"),
            ];
            egui::ComboBox::from_id_salt(i)
                .selected_text(builds.iter().find(|v| v.0 == f.build).unwrap().1)
                .show_ui(ui, |ui| {
                    for (k, label) in builds {
                        ui.selectable_value(&mut f.build, k, label);
                    }
                });
            if ui.button("Remove").clicked() {
                remove = Some(i);
                if active {
                    p.active = None
                }
            }
            ui.end_row();
        }
    });
    if let Some(i) = remove {
        p.profiles.remove(i);
    }
    ui.small("Standard and reversed check conventional sub-stack drilling. Confirm laser and sequential build-up with the fabricator.");
}
