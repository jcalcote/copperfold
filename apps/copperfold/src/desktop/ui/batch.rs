use super::*;
use crate::desktop::surface;
use eda_engine::planning::{
    Graph, Job, Scope,
    batch::{Power, Request, Retry, Strategy},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    All,
    Net,
    Class,
    Connection,
    Area,
    Room,
    Component,
    Groups,
    On,
    Between,
}
const MODES: [(Target, &str); 10] = [
    (Target::All, "All…"),
    (Target::Net, "Net"),
    (Target::Class, "Net Class"),
    (Target::Connection, "Connection"),
    (Target::Area, "Area"),
    (Target::Room, "Room"),
    (Target::Component, "Component"),
    (Target::Groups, "Component Class"),
    (Target::On, "Connections On Selected Components"),
    (Target::Between, "Connections Between Selected Components"),
];

fn toggle<T: PartialEq + Clone>(ui: &mut egui::Ui, selection: &mut Vec<T>, id: &T, label: &str) {
    let mut active = selection.contains(id);
    if ui.checkbox(&mut active, label).changed() {
        if active {
            selection.push(id.clone())
        } else {
            selection.retain(|x| x != id)
        }
    }
}
const FACTORY: [(Strategy, &str); 5] = [
    (Strategy::Default, "Default (2 Layer)"),
    (Strategy::Default, "Default (Multi Layer)"),
    (Strategy::GloballyOptimizedMain, "Globally Optimized Main"),
    (Strategy::ViaMiser, "Via Miser"),
    (Strategy::Orthogonal, "General Orthogonal"),
];
fn profile(spec: &Request) -> Request {
    Request {
        placement: None,
        layers: vec![],
        power: vec![],
        scope: Default::default(),
        analysis_only: false,
        ..spec.clone()
    }
}
fn load_profile(spec: &mut Request, source: &Request) {
    *spec = Request {
        layers: spec.layers.clone(),
        power: spec.power.clone(),
        scope: spec.scope.clone(),
        ..source.clone()
    };
}
fn custom_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.trim() == name
        && name.chars().count() <= 64
        && !name.eq_ignore_ascii_case("Default")
        && !FACTORY.iter().any(|(_, n)| n.eq_ignore_ascii_case(name))
}
pub(super) fn valid_profiles(prefs: &preferences::Preferences) -> bool {
    let mut names = HashSet::new();
    prefs.routing_strategies.iter().all(|(name, s)| {
        custom_name(name)
            && names.insert(name.to_lowercase())
            && s == &profile(s)
            && s.validate_strategy().is_ok()
    })
}
enum Edit {
    Up,
    Down,
    Insert,
    Remove,
}
pub(super) struct Panel {
    rev: ProjectRevision,
    spec: Request,
    target: Target,
    job: Option<Job>,
    first: Option<Point>,
    factory: Option<&'static str>,
    setup: bool,
    accepted: bool,
    groups: Vec<Id>,
    name: String,
    original: Option<String>,
    prior: Option<(String, Request)>,
    note: String,
    preview: Option<ProjectState>,
    filter: String,
    selected: Vec<Id>,
    heat: bool,
    focus: Option<usize>,
}
impl Panel {
    fn ready(&self) -> bool {
        let s = &self.spec.scope;
        !self.spec.layers.is_empty()
            && self
                .spec
                .placement
                .as_ref()
                .is_none_or(|p| !p.groups.is_empty())
            && match self.target {
                Target::All => true,
                Target::Net => !s.nets.is_empty(),
                Target::Class => !s.classes.is_empty(),
                Target::Groups => {
                    !s.components.is_empty() && (!s.between || s.components.len() > 1)
                }
                Target::Connection => s.connection.is_some(),
                Target::Area => s.area.len() >= 3,
                Target::Room => s.room.is_some(),
                Target::Component | Target::On => !s.components.is_empty(),
                Target::Between => s.components.len() >= 2,
            }
    }
    fn strategy_label(&self, multilayer: bool, prefs: &preferences::Preferences) -> String {
        let current = profile(&self.spec);
        if let Some(name) = &self.original {
            return if prefs.routing_strategies.get(name) == Some(&current)
                && self.name.trim() == name
            {
                name.clone()
            } else {
                format!("{name} · modified")
            };
        }
        if self.prior.is_some() || !self.name.trim().is_empty() {
            return "Custom · unsaved".into();
        }
        let strategy = current.strategy;
        if current
            != (Request {
                strategy,
                ..Default::default()
            })
        {
            return "Custom · modified".into();
        }
        if strategy == Strategy::Default
            && let Some(title) = self.factory
            && FACTORY[..2].iter().any(|&(_, t)| t == title)
        {
            return title.into();
        }
        if multilayer && strategy == Strategy::Default {
            return FACTORY[1].1.into();
        }
        FACTORY
            .iter()
            .find(|(v, _)| *v == strategy)
            .unwrap()
            .1
            .into()
    }
    fn strategy_editor(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        prefs: &mut preferences::Preferences,
    ) {
        let spec = &mut self.spec;

        let saved = &prefs.routing_strategies;
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Load", |ui| {
                for (name, r) in saved {
                    if ui.button(name).clicked() {
                        self.original = Some(name.clone());
                        self.name = name.clone();
                        load_profile(spec, r);
                        self.prior = None;
                        self.note.clear();
                        ui.close();
                    }
                }
                if saved.is_empty() {
                    ui.label("No saved strategies");
                }
            });
            let add = ui.button("Add").clicked();
            let duplicate = ui.button("Duplicate").clicked();
            let edit = ui
                .add_enabled(self.original.is_some(), egui::Button::new("Edit"))
                .clicked();
            if add || duplicate || edit {
                self.prior = Some((self.original.clone().unwrap_or_default(), profile(spec)));
                if add || duplicate {
                    self.original = None;
                    self.name.clear();
                }
                if add {
                    load_profile(spec, &Request::default());
                }
                // An editable copy can switch Main without losing the preset's restrictions.
                if matches!(spec.strategy, Strategy::Orthogonal | Strategy::ViaMiser) {
                    spec.strict_orthogonal |= spec.strategy == Strategy::Orthogonal;
                    spec.via_miser |= spec.strategy == Strategy::ViaMiser;
                    spec.strategy = Strategy::Default;
                }
                self.note.clear();
            }
            if ui
                .add_enabled(self.prior.is_some(), egui::Button::new("Cancel edit"))
                .clicked()
                && let Some((name, previous)) = self.prior.take()
            {
                self.original = (!name.is_empty()).then_some(name.clone());
                self.name = name;
                load_profile(spec, &previous);
                self.note.clear();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(
                egui::TextEdit::singleline(&mut self.name)
                    .desired_width(210.)
                    .char_limit(64),
            );
        });
        ui.horizontal(|ui| {
            ui.label("Description");
            ui.add(
                egui::TextEdit::singleline(&mut spec.description)
                    .desired_width(210.)
                    .char_limit(256),
            );
        });
        let name = self.name.trim().to_string();
        let valid = custom_name(&name)
            && !saved.keys().any(|n| {
                Some(n) != self.original.as_ref() && n.to_lowercase() == name.to_lowercase()
            });
        if !valid && !name.is_empty() {
            ui.colored_label(Color32::YELLOW, "Choose a unique custom name.");
        }
        ui.horizontal(|ui| {
            let exists = self.original.is_some();
            let save = ui
                .add_enabled(
                    valid,
                    egui::Button::new(if exists {
                        "Update strategy"
                    } else {
                        "Save strategy"
                    }),
                )
                .clicked();
            let remove = ui
                .add_enabled(exists, egui::Button::new("Remove strategy"))
                .clicked();
            if save || remove {
                let mut next = prefs.clone();
                if let Some(key) = &self.original {
                    next.routing_strategies.remove(key);
                }
                if save {
                    next.routing_strategies.insert(name.clone(), profile(spec));
                }
                match next.save_checked(prefs) {
                    Ok(()) => {
                        *prefs = next;
                        self.original = save.then_some(name.clone());
                        self.prior = None;
                        self.name = self.original.clone().unwrap_or_default();
                        self.note = if save { "Saved" } else { "Removed" }.into();
                    }
                    Err(e) => self.note = e.to_string(),
                }
            }
        });
        ui.small(&self.note);
        ui.small("Scope, layers and ratings stay with this job.");
        if self.prior.is_some() {
            ui.horizontal(|ui| {
                ui.label("Main");
                ui.add_enabled_ui(
                    spec.retries.is_empty() && !spec.propagate && spec.placement.is_none(),
                    |ui| {
                        ui.radio_value(&mut spec.strategy, Strategy::Default, "Default");
                    },
                )
                .response
                .on_disabled_hover_text("Remove Global retries, placement and reservations first.");
                ui.radio_value(
                    &mut spec.strategy,
                    Strategy::GloballyOptimizedMain,
                    "Global",
                );
            });
        }
        if spec.strategy == Strategy::ViaMiser {
            ui.label("Via Miser · prefers fewer vias");
        } else {
            ui.checkbox(&mut spec.via_miser, "Prefer fewer vias");
        }
        if spec.strategy == Strategy::Orthogonal {
            ui.label("General Orthogonal · strict orthogonal");
        } else {
            ui.checkbox(&mut spec.strict_orthogonal, "Strict orthogonal");
        }
        ui.checkbox(&mut spec.reverse_order, "Reverse equal-priority lane order");
        if spec.strategy == Strategy::GloballyOptimizedMain {
            ui.label("Pass 1 · Main");
            let mut change = None;
            let count = spec.retries.len();
            for (i, r) in spec.retries.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!("{}", i + 2));
                        ui.add(
                            egui::DragValue::new(&mut r.grid_um)
                                .range(50..=2000)
                                .suffix(" µm"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut r.max_nodes)
                                .range(1..=250000)
                                .speed(500)
                                .suffix(" nodes"),
                        );
                        if ui.add_enabled(i > 0, egui::Button::new("Up")).clicked() {
                            change = Some((i, Edit::Up))
                        }
                        if ui.add_enabled(i+1<count,egui::Button::new("Down")).clicked(){change=Some((i,Edit::Down));}
                    });
                    ui.horizontal(|ui|{
                        if ui.add_enabled(count<7,egui::Button::new("Insert before")).clicked(){change=Some((i,Edit::Insert));}
                        if ui.button("Remove").clicked() {
                            change = Some((i, Edit::Remove))
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut r.reverse, "Reverse");
                        ui.checkbox(&mut r.displace, "Rip-up");
                        ui.checkbox(&mut r.via_miser, "Via Miser");
                    });
                    ui.horizontal(|ui|{
                        let mut active=r.fallback_um.is_some();
                        if ui.checkbox(&mut active,"Unspecified width").on_hover_text("Only when minimum and preferred widths are both missing or zero. Confirm fabrication limits first.").changed(){r.fallback_um=active.then_some(250)}
                        if let Some(w)=&mut r.fallback_um{ui.add(egui::DragValue::new(w).range(1..=100000).suffix(" µm"));}
                    });
                });
            }
            if let Some((i, action)) = change {
                match action {
                    Edit::Up => spec.retries.swap(i - 1, i),
                    Edit::Down => spec.retries.swap(i, i + 1),
                    Edit::Insert => spec.retries.insert(i, spec.retries[i].clone()),
                    Edit::Remove => {
                        spec.retries.remove(i);
                    }
                }
            }
            if ui
                .add_enabled(spec.retries.len() < 7, egui::Button::new("Add retry pass"))
                .clicked()
            {
                spec.retries.push(Retry {
                    fallback_um: None,
                    grid_um: spec.grid_um,
                    max_nodes: spec.max_nodes,
                    reverse: true,
                    displace: true,
                    via_miser: false,
                });
            }
            if !spec.retries.is_empty() {
                ui.small("Listed retries replace automatic passes.");
            }
        }
        if !self.setup {
            ui.collapsing("Power ratings", |ui| Self::ratings(ui, s, spec));
        }
    }
    fn ratings(ui: &mut egui::Ui, s: &ProjectState, spec: &mut Request) {
        ui.small("Use qualified limits for this stack and via type. Zero via rating prevents layer changes.");
        ui.menu_button("Add net", |ui| {
            egui::ScrollArea::vertical()
                .max_height(155.)
                .show(ui, |ui| {
                    for n in &s.pcb.nets {
                        if !spec.power.iter().any(|v| v.net == n.id) && ui.button(&n.name).clicked()
                        {
                            spec.power.push(Power {
                                net: n.id,
                                ..Default::default()
                            });
                            ui.close()
                        }
                    }
                });
        });
        spec.power.retain_mut(|p| {
            let mut keep = true;
            ui.push_id(p.net, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(
                        s.pcb
                            .nets
                            .iter()
                            .find(|n| n.id == p.net)
                            .map_or("Unknown", |n| n.name.as_str()),
                    );
                    keep = !ui.button("Remove").clicked();
                });
                for (name, v) in [
                    ("Load (mA)", &mut p.load_ma),
                    ("Qualified width (µm)", &mut p.width_um),
                    ("Track rating (mA)", &mut p.rated_ma),
                    ("Via rating (mA)", &mut p.via_ma),
                    ("Min drill (µm)", &mut p.min_drill_um),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(name);
                        ui.add(egui::DragValue::new(v));
                    });
                }
            });
            keep
        });
    }
    fn settings(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        prefs: &mut preferences::Preferences,
    ) {
        let old = self.spec.clone();
        let p = &s.pcb;
        let scope = &mut self.spec.scope;
        ui.strong(MODES.iter().find(|m| m.0 == self.target).unwrap().1);
        match self.target {
            Target::All => {
                ui.label("Entire board · all open connections");
            }
            Target::Net | Target::Connection => {
                let mut id = scope.nets.first().copied();
                if self.target == Target::Net {
                    physical::pick(
                        ui,
                        "Net",
                        &mut id,
                        p.nets.iter().map(|n| (n.id, n.name.clone())),
                    );
                    scope.nets = id.into_iter().collect();
                } else if let Some(n) = p.nets.iter().find(|n| Some(n.id) == id) {
                    ui.label(&n.name);
                }
                ui.small(if self.target == Target::Net {
                    "Click a net object or airwire, or point and press Enter."
                } else {
                    "Click an airwire on the board."
                });
                if scope.connection.is_some() {
                    ui.label("Connection selected");
                }
            }
            Target::Component => {
                let mut id = scope.components.first().copied();
                physical::pick(
                    ui,
                    "Component",
                    &mut id,
                    p.components.iter().map(|c| (c.id, c.designator.clone())),
                );
                scope.components = id.into_iter().collect();
                ui.small("Click a component or point and press Enter.");
            }
            Target::Class => {
                ui.label("Select one or more net classes");
                for c in &p.board.routing.classes {
                    toggle(ui, &mut scope.classes, &c.name, &c.name);
                }
            }
            Target::Groups => {
                ui.label("Select placement groups (local class source)");
                scope.components.clear();
                for (id, g) in &p.board.placement.groups {
                    if g.name.trim().is_empty() {
                        continue;
                    }
                    let members: Vec<_> = g
                        .members
                        .iter()
                        .copied()
                        .filter(|id| p.components.iter().any(|c| c.id == *id))
                        .collect();
                    ui.push_id(id, |ui| {
                        ui.add_enabled_ui(!members.is_empty(), |ui| {
                            toggle(
                                ui,
                                &mut self.groups,
                                id,
                                &format!("{} · {} components", g.name, members.len()),
                            );
                        })
                    });
                    if self.groups.contains(id) {
                        scope.components.extend(members);
                    }
                }
                scope.components.sort_unstable();
                scope.components.dedup();
                ui.radio_value(&mut scope.between, false, "At least one end");
                ui.radio_value(&mut scope.between, true, "Both ends");
                ui.label(format!("{} components", scope.components.len()));
            }
            Target::Room => {
                ui.small("Click a room or point and press Enter.");
                physical::pick(
                    ui,
                    "Room",
                    &mut scope.room,
                    p.board
                        .placement
                        .rooms
                        .iter()
                        .map(|r| (r.name.clone(), r.name.clone())),
                );
            }
            Target::Area => {
                ui.label("Click opposite corners on the PCB.");
                ui.small("Both ends must lie inside. The path may leave the area.");
            }
            Target::On | Target::Between => {
                ui.label(format!("{} selected components", scope.components.len()));
            }
        }
        if !self.setup && self.target != Target::All && !self.ready() {
            ui.colored_label(Color32::YELLOW, "Choose a scope and enable a signal layer.");
        }
        ui.separator();
        egui::ComboBox::from_label("Strategy")
            .selected_text(self.strategy_label(p.board.layers().len() > 2, prefs))
            .show_ui(ui, |ui| {
                for (strategy, title) in FACTORY {
                    if ui.button(title).clicked() {
                        load_profile(
                            &mut self.spec,
                            &Request {
                                strategy,
                                ..Default::default()
                            },
                        );
                        self.name.clear();
                        self.factory = Some(title);
                        self.original = None;
                        self.prior = None;
                        ui.close();
                    }
                }
                for (name, r) in &prefs.routing_strategies {
                    if ui.button(name).clicked() {
                        load_profile(&mut self.spec, r);
                        self.original = Some(name.clone());
                        self.name = name.clone();
                        self.prior = None;
                        ui.close();
                    }
                }
            });
        if self.spec.strategy != Strategy::GloballyOptimizedMain {
            self.spec.retries.clear();
            self.spec.propagate = false;
            self.spec.placement = None;
        } else {
            ui.checkbox(&mut self.spec.propagate, "Reserve scarce channels")
                .on_hover_text("Favor narrow escapes and recheck nearby pads after each route.");
            if self.target == Target::All && !self.setup {
                self.placement_controls(ui, s);
            }
        }
        ui.collapsing("Strategy Editor", |ui| self.strategy_editor(ui, s, prefs));
        ui.horizontal(|ui| {
            ui.label("Search grid");
            ui.add(
                egui::DragValue::new(&mut self.spec.grid_um)
                    .range(50..=2000)
                    .suffix(" µm"),
            );
            ui.label("Vias per path");
            ui.add(egui::DragValue::new(&mut self.spec.max_vias).range(0..=8));
        });
        ui.horizontal(|ui| {
            ui.label("Passes");
            if self.spec.retries.is_empty() {
                ui.add(egui::DragValue::new(&mut self.spec.passes).range(1..=8));
            } else {
                ui.label((self.spec.retries.len() + 1).to_string());
            }
            ui.label("Search limit");
            ui.add(
                egui::DragValue::new(&mut self.spec.max_nodes)
                    .range(1..=250000)
                    .speed(500)
                    .suffix(" nodes"),
            );
        });
        if self.spec.strategy == Strategy::GloballyOptimizedMain {
            ui.small(if self.spec.passes == 1 && self.spec.retries.is_empty() {
                "One pass only. Increase Passes to negotiate conflicts."
            } else {
                "Later passes may move routes created during this run."
            });
        }
        ui.checkbox(&mut self.spec.cleanup, "Cleanup routes");
        ui.small("Pre-routes protected. Select both lanes of a pair.");
        egui::CollapsingHeader::new(format!(
            "Signal layers · {} enabled",
            self.spec.layers.len()
        ))
        .id_salt("batch_layer_selection")
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("batch_layers")
                .max_height(115.)
                .show(ui, |ui| {
                    for l in p.board.layers().into_iter().filter(|l| p.board.signal(*l)) {
                        let mut enabled = self.spec.layers.contains(&l);
                        if ui.checkbox(&mut enabled, p.board.title(l)).changed() {
                            if enabled {
                                self.spec.layers.push(l)
                            } else {
                                self.spec.layers.retain(|k| *k != l)
                            }
                        }
                    }
                });
        });
        if !p.board.routing.import_notes.is_empty() {
            ui.collapsing("Review imported rule limitations", |ui| {
                for note in &p.board.routing.import_notes {
                    ui.label(note);
                }
            });
        }
        if self.spec != old {
            self.job = None;
            self.preview = None;
        }
    }
    fn placement_controls(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        let mut enabled = self.spec.placement.is_some();
        if ui.checkbox(&mut enabled, "Optimize placement").changed() {
            self.spec.placement = enabled.then(Default::default);
            if enabled {
                self.spec.propagate = true;
            }
        }
        let Some(intent) = &mut self.spec.placement else {
            return;
        };
        ui.small("Only checked components may move. Analyze for placement alone, or route to compare both layouts.");
        ui.horizontal(|ui| {
            ui.label("Step");
            ui.add(
                egui::DragValue::new(&mut intent.step_um)
                    .range(50..=10000)
                    .suffix(" µm"),
            );
            ui.checkbox(&mut intent.rotate, "Allow rotation");
        });
        ui.checkbox(&mut intent.refine, "Refine near remaining opens");
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !self.selected.is_empty(),
                    egui::Button::new("Use PCB selection"),
                )
                .clicked()
            {
                intent.groups = self.selected.iter().map(|&id| vec![id]).collect();
            }
            if ui.button("Clear").clicked() {
                intent.groups.clear()
            }
        });
        ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Filter by designator"));
        let query = self.filter.to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("placement_parts")
            .max_height(84.)
            .show(ui, |ui| {
                for c in &s.pcb.components {
                    if !c.designator.to_lowercase().contains(&query) {
                        continue;
                    }
                    let locked = s.pcb.board.placement.locked.contains(&c.id);
                    let mut yes = intent.groups.iter().any(|g| g.contains(&c.id));
                    if ui
                        .add_enabled(
                            !locked,
                            egui::Checkbox::new(
                                &mut yes,
                                if locked {
                                    format!("{} · locked", c.designator)
                                } else {
                                    c.designator.clone()
                                },
                            ),
                        )
                        .changed()
                    {
                        if yes {
                            intent.groups.push(vec![c.id])
                        } else {
                            for g in &mut intent.groups {
                                g.retain(|&id| id != c.id)
                            }
                            intent.groups.retain(|g| !g.is_empty());
                        }
                    }
                }
            });
        ui.horizontal(|ui| {
            let ids: Vec<_> = intent.groups.iter().flatten().copied().collect();
            ui.label(format!("{} checked", ids.len()));
            if ui
                .add_enabled(ids.len() > 1, egui::Button::new("Group"))
                .on_hover_text("Translate checked parts together without rotation")
                .clicked()
            {
                intent.groups = vec![ids.clone()]
            }
            if ui.button("Separate").clicked() {
                intent.groups = ids.into_iter().map(|id| vec![id]).collect()
            }
        });
        if intent.groups.iter().any(|v| v.len() > 1) {
            ui.small("Grouped · fixed relative positions");
        }
        ui.collapsing("Keep near", |ui| {
            let all = &s.pcb.components;
            if all.len() >= 2 && ui.button("Add distance limit").clicked() {
                intent.proximity.push((all[0].id, all[1].id, 5000));
            }
            let mut remove = None;
            for (i, (a, b, max)) in intent.proximity.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    for (key, id) in [("From", a), ("To", b)] {
                        let mut value = Some(*id);
                        physical::pick(
                            ui,
                            key,
                            &mut value,
                            all.iter().map(|c| (c.id, c.designator.clone())),
                        );
                        if let Some(v) = value {
                            *id = v;
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(max)
                                .range(1..=1000000)
                                .suffix(" µm max"),
                        );
                        if ui.button("Remove").clicked() {
                            remove = Some(i)
                        }
                    });
                });
            }
            if let Some(i) = remove {
                intent.proximity.remove(i);
            }
        });
    }
    fn controls(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        prefs: &mut preferences::Preferences,
    ) -> bool {
        let busy = self
            .job
            .as_ref()
            .is_some_and(|j| !j.status.lock().unwrap().finished);
        ui.add_enabled_ui(!busy, |ui| self.settings(ui, s, prefs));
        if self.spec.layers.is_empty() {
            ui.colored_label(Color32::YELLOW, "Enable at least one signal layer.");
        }
        if self.setup {
            self.accepted = ui
                .add_enabled(self.ready(), egui::Button::new("OK"))
                .clicked();
            ui.small("Use these settings for subsequent routing. Close to cancel.");
            return false;
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !busy && self.ready(),
                    egui::Button::new("Route All in Scope"),
                )
                .clicked()
            {
                self.focus = None;
                self.preview = None;
                self.job = Some(Job::batch(s.clone(), self.rev, self.spec.clone()))
            }
            if self.spec.strategy == Strategy::GloballyOptimizedMain
                && ui
                    .add_enabled(!busy && self.ready(), egui::Button::new("Analyze"))
                    .clicked()
            {
                self.heat = true;
                self.focus = None;
                self.preview = None;
                self.job = Some(Job::batch(
                    s.clone(),
                    self.rev,
                    Request {
                        analysis_only: true,
                        ..self.spec.clone()
                    },
                ))
            }
            if ui.button("Reset").clicked() {
                self.job = None
            }
        });
        let Some(job) = &self.job else { return false };
        let status = job.status.lock().unwrap();
        if !status.finished {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
            if let Some(u) = &status.routing {
                if u.pass == 0 {
                    ui.label("Checking board and scope…");
                } else {
                    ui.label(format!(
                        "Pass {} · {} · {} routed · {} remaining",
                        u.pass,
                        u.net,
                        u.completed,
                        u.requested.saturating_sub(u.completed)
                    ));
                    ui.add(
                        egui::ProgressBar::new(u.done as f32 / u.total.max(1) as f32)
                            .show_percentage(),
                    );
                }
            }
            let paused = status.paused;
            drop(status);
            ui.horizontal(|ui| {
                if ui.button(if paused { "Resume" } else { "Pause" }).clicked() {
                    job.pause(!paused)
                }
                if ui
                    .button("Stop")
                    .on_hover_text("Keep completed paths for review")
                    .clicked()
                {
                    job.stop()
                }
                if ui.button("Cancel").clicked() {
                    job.cancel()
                }
            });
            return false;
        }
        if let Some(err) = &status.error {
            ui.colored_label(Color32::YELLOW, err);
        }
        let Some(r) = &status.batch else { return false };
        ui.separator();
        ui.strong(format!(
            "{} · {} of {} connected",
            if r.stopped {
                "Stopped"
            } else if r.passes == 0 {
                "Analysis"
            } else {
                "Preview"
            },
            r.completed,
            r.requested
        ));
        ui.label(format!(
            "{:.2} mm · {} vias · {} bends",
            r.length_mm,
            r.vias.len(),
            r.bends
        ));
        if let Some(c) = &r.placement {
            ui.strong(format!(
                "Moves {} · candidates {} · rejected {}",
                c.moves.len(),
                c.evaluated,
                c.rejected
            ));
            if !c.fixed.is_empty() {
                ui.small(format!("Held fixed · {}", c.fixed.join(", ")));
            }
            for (i, t) in c.trials.iter().enumerate() {
                let tag = if i == 0 {
                    "Original".to_owned()
                } else {
                    format!("Trial {i}")
                };
                ui.label(format!(
                    "{}{} · {:.1} mm airwires · {} crossings · {} passes · {} open",
                    if i == c.selected { "✓ " } else { "" },
                    tag,
                    t.estimate.mm,
                    t.estimate.crossings,
                    t.passes,
                    t.remaining
                ));
                ui.small(format!(
                    "{} scarce · {} bottlenecks · {} joined · {} vias · {:.1} mm",
                    t.scarce, t.bottlenecks, t.completed, t.vias, t.length_mm
                ));
            }
            for m in &c.moves {
                ui.label(format!(
                    "{}   Δ {:+.2}, {:+.2} mm   {}° → {}°",
                    m.name,
                    (m.to.x - m.from.x) as f64 * 0.00000254,
                    (m.to.y - m.from.y) as f64 * 0.00000254,
                    m.before,
                    m.after
                ));
            }
        }
        if r.pairs + r.timed > 0 {
            ui.small(format!("{} pairs · {} timed connections", r.pairs, r.timed));
        }
        if let Some(m) = &r.optimization {
            if self.spec.propagate {
                ui.small(format!(
                    "{} reservations · {} rescans · {} promotions",
                    m.reserved, m.rescanned, m.promoted
                ));
            }
            ui.checkbox(
                &mut self.heat,
                format!("Congestion · {} cells", m.hotspots.len()),
            )
            .on_hover_text("Amber = estimated shortage, red = contested. Enabled layers combined.");

            ui.small(format!(
                "{} recovered · {} displaced · {} optimized · {} vias saved",
                m.recovered, m.displaced, m.optimized, m.vias_saved
            ))
            .on_hover_text(format!(
                "{} estimated bottlenecks · {} conflicts · {} rollbacks",
                m.bottlenecks, m.conflicts, m.rollbacks
            ));
        }
        ui.small(format!(
            "{} {} · {:.2} s · {} initial board findings",
            r.passes,
            if r.passes == 1 { "pass" } else { "passes" },
            r.elapsed_ms as f64 / 1000.,
            r.baseline_findings
        ));
        if !r.remaining.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("batch_left")
                .max_height(135.)
                .show(ui, |ui| {
                    for (i, item) in r.remaining.iter().enumerate() {
                        let reason =
                            if r.passes == 0 && item.reason.as_deref() == Some("Not attempted") {
                                "Unrouted"
                            } else {
                                item.reason.as_deref().unwrap_or("Open")
                            };
                        if ui
                            .selectable_label(
                                self.focus == Some(i),
                                format!("{} · {}", item.name, reason),
                            )
                            .clicked()
                        {
                            self.focus = if self.focus == Some(i) { None } else { Some(i) };
                        }
                        if self.focus == Some(i) {
                            if !item.nearby.is_empty() {
                                ui.small(format!(
                                    "Nearby context, not confirmed blockers · {}",
                                    item.nearby.join(", ")
                                ));
                            }
                            ui.small(if reason.contains("budget") {
                                "Try a different order or raise the search limit."
                            } else {
                                "Review access layers, pitch and clearances."
                            });
                        }
                    }
                });
        }
        if r.placement.as_ref().is_some_and(|c| !c.moves.is_empty()) {
            return ui
                .button(if r.proposals.is_empty() {
                    "Apply placement"
                } else if r.remaining.is_empty() {
                    "Apply placement and routes"
                } else {
                    "Apply placement and partial routes"
                })
                .clicked();
        }
        if r.passes == 0 {
            return false;
        }
        ui.add_enabled(
            !r.proposals.is_empty(),
            egui::Button::new(if r.remaining.is_empty() {
                "Apply reviewed routes"
            } else {
                "Apply partial result"
            }),
        )
        .clicked()
    }
}

impl DesktopApp {
    pub(super) fn batch_all(&mut self, setup: bool, selected: Vec<Id>) {
        self.start_batch_with_selection(Target::All, selected);
        if let Some(p) = &mut self.batch {
            p.setup = setup;
        }
    }
    pub(super) fn batch_component(&mut self, id: Id) {
        self.start_batch(Target::Component);
        if let Some(p) = &mut self.batch {
            p.spec.scope.components = vec![id];
        }
    }
    pub(super) fn batch_room(&mut self, name: String) {
        self.start_batch(Target::Room);
        if let Some(p) = &mut self.batch {
            p.spec.scope.room = Some(name);
        }
    }
    fn start_batch(&mut self, target: Target) {
        self.start_batch_with_selection(target, self.selection.ids.clone());
    }
    fn start_batch_with_selection(&mut self, target: Target, selected: Vec<Id>) {
        self.reset_editor_interaction();
        let (Some(s), Some(rev)) = (&self.state, self.revision) else {
            return;
        };
        let mut scope = Scope::default();
        if matches!(target, Target::On | Target::Between) {
            scope.components = s
                .pcb
                .components
                .iter()
                .filter(|c| selected.contains(&c.id))
                .map(|c| c.id)
                .collect();
            scope.between = target == Target::Between;
        }
        let mut layers: Vec<_> = s
            .pcb
            .board
            .layers()
            .into_iter()
            .filter(|l| s.pcb.board.signal(*l))
            .collect();
        if !self.batch_defaults.layers.is_empty() {
            layers.retain(|l| self.batch_defaults.layers.contains(l));
        }
        let original = self
            .batch_strategy_name
            .clone()
            .filter(|name| self.preferences.routing_strategies.contains_key(name));
        self.batch = Some(Panel {
            groups: vec![],
            factory: None,
            setup: false,
            accepted: false,
            name: original.clone().unwrap_or_default(),
            original,
            prior: None,
            rev,
            spec: Request {
                scope,
                layers,
                ..self.batch_defaults.clone()
            },
            job: None,
            target,
            first: None,
            note: String::new(),
            preview: None,
            filter: String::new(),
            selected: s
                .pcb
                .components
                .iter()
                .filter(|c| selected.contains(&c.id))
                .map(|c| c.id)
                .collect(),
            heat: false,
            focus: None,
        });
    }
    pub(super) fn batch_menu(&mut self, ui: &mut egui::Ui) {
        for (target, title) in MODES {
            if ui.button(title).clicked() {
                ui.close();
                if target == Target::All {
                    self.start_preflight(true)
                } else {
                    self.start_batch(target)
                }
            }
        }
        if let Some(e) = &mut self.batch
            && let Some(job) = &e.job
        {
            let paused = job.status.lock().unwrap().paused;
            if ui.button(if paused { "Resume" } else { "Pause" }).clicked() {
                job.pause(!paused);
                ui.close()
            }
            if ui.button("Stop").clicked() {
                job.stop();
                ui.close()
            }
            if ui.button("Reset").clicked() {
                e.job = None;
                ui.close()
            }
        }
    }
    pub(super) fn batch_window(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.batch.take() else {
            return;
        };
        if self.tab != Tab::Pcb || Some(e.rev) != self.revision {
            self.status = "Auto Route expired · reopen to recheck".into();
            return;
        }
        let Some(s) = &self.state else { return };
        let mut open = true;
        let mut apply = false;
        surface::tool("Auto Route · Routing Strategies")
            .default_pos([22., 98.])
            .default_height((ctx.content_rect().height() - 150.).clamp(260., 760.))
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(328.);
                egui::ScrollArea::vertical()
                    .id_salt("batch_controls")
                    .max_height((ctx.content_rect().height() - 140.).max(230.))
                    .show(ui, |ui| {
                        apply = e.controls(ui, s, &mut self.preferences);
                    });
            });
        if e.accepted {
            self.batch_strategy_name = e.original;
            self.batch_defaults = Request {
                layers: e.spec.layers.clone(),
                ..profile(&e.spec)
            };
            self.status = "Routing strategy updated".into()
        } else if apply {
            let status = e.job.as_ref().unwrap().status.lock().unwrap();
            let result = status.batch.as_ref().unwrap();
            let what = if result
                .placement
                .as_ref()
                .is_some_and(|p| !p.moves.is_empty())
            {
                if result.proposals.is_empty() {
                    "Placement"
                } else if result.remaining.is_empty() {
                    "Placement and routes"
                } else {
                    "Placement and partial routes"
                }
            } else {
                "Auto Route"
            };
            let command = result.command();
            drop(status);
            if self.execute_result(command) {
                self.status = format!("{what} applied · Ctrl+Z to undo")
            }
        } else if open {
            self.batch = Some(e)
        }
    }
    pub(super) fn batch_canvas(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        s: &ProjectState,
        v: &View,
    ) -> bool {
        if self.batch.is_none() {
            return false;
        }
        let p = ui.painter_at(v.rect);
        p.rect_filled(v.rect, 0., self.workspace_color);
        // Render proposed pads with the regular board painter. Build the
        // detached view once, and drop it when the reviewed job changes.
        let panel = self.batch.as_mut().unwrap();
        if let Some(job) = &panel.job {
            let state = job.status.lock().unwrap();
            if let Some(result) = &state.batch {
                if panel.preview.is_none()
                    && let Some(layout) = &result.placement
                    && !layout.moves.is_empty()
                {
                    let mut preview = s.clone();
                    for m in &layout.moves {
                        if let Some(c) = preview.pcb.components.iter_mut().find(|c| c.id == m.id) {
                            c.position = m.to;
                            c.rotation = m.after;
                        }
                    }
                    panel.preview = Some(preview);
                }
            } else {
                panel.preview = None;
            }
        } else {
            panel.preview = None;
        }
        let shown = self.batch.as_ref().unwrap().preview.as_ref().unwrap_or(s);
        self.paint_board(&p, shown, v, &self.selection, self.grid, false);
        self.paint_rooms(&p, shown, v);
        draw_pcb_components(&p, shown, v, &self.selection, self.pcb_options());
        if response.secondary_clicked() {
            self.batch = None;
            self.status = "Auto Route cancelled".into();
            return true;
        }
        let picked = response.clicked()
            || !ui.ctx().egui_wants_keyboard_input()
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let at = response.hover_pos().filter(|_| picked);
        let target = self.batch.as_ref().unwrap().target;
        let component = at
            .filter(|_| target == Target::Component)
            .and_then(|q| self.component_at(s, v, q));
        let net = at.filter(|_| target == Target::Net).and_then(|q| {
            use eda_engine::geometry::{Shape, copper, separation};
            let point = Shape::Circle(v.native(q, 0.).into(), 0.);
            let mask = self.pick_mask();
            copper(s)
                .into_iter()
                .filter(|c| {
                    c.net_id.is_some() && c.layers & mask != 0 && separation(point, c.shape) <= 0.
                })
                .min_by_key(|c| c.layers & self.layer.bit() == 0)
                .and_then(|c| c.net_id)
        });
        let e = self.batch.as_mut().unwrap();
        let scope = &mut e.spec.scope;
        let busy = e
            .job
            .as_ref()
            .is_some_and(|j| !j.status.lock().unwrap().finished);
        if let Some(pos) = response.hover_pos()
            && !busy
            && matches!(
                e.target,
                Target::Net | Target::Area | Target::Connection | Target::Component | Target::Room
            )
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            if let Some(first) = e.first {
                p.rect_stroke(
                    Rect::from_two_pos(v.screen(first), pos),
                    0.,
                    Stroke::new(1., Color32::LIGHT_BLUE),
                    egui::StrokeKind::Inside,
                );
            }
            if picked {
                e.job = None;
                e.focus = None;
                *scope = Scope::default();
                if e.target == Target::Component {
                    scope.components = component.into_iter().collect();
                } else if e.target == Target::Room {
                    let rooms = &s.pcb.board.placement.rooms;
                    scope.room = room_pick::hit(rooms, v, pos).map(|(i, _)| rooms[i].name.clone());
                } else if let Some(id) = net {
                    scope.nets = vec![id];
                } else if e.target == Target::Area {
                    let q = v.native(pos, self.grid);
                    if let Some(a) = e.first.take() {
                        if a.x != q.x && a.y != q.y {
                            scope.area = vec![a, Point::new(q.x, a.y), q, Point::new(a.x, q.y)]
                        }
                    } else {
                        scope.area.clear();
                        e.first = Some(q)
                    }
                    e.job = None;
                } else if let Some(&(id, a, b)) = self
                    .ratsnest
                    .iter()
                    .filter(|c| !self.hidden_connections.contains(&c.0))
                    .filter(|c| guided::hit(v.screen(c.1), v.screen(c.2), pos) < 7.)
                    .min_by(|x, y| {
                        guided::hit(v.screen(x.1), v.screen(x.2), pos).total_cmp(&guided::hit(
                            v.screen(y.1),
                            v.screen(y.2),
                            pos,
                        ))
                    })
                {
                    scope.nets = vec![id];
                    if e.target == Target::Connection
                        && let Some(n) = s.pcb.nets.iter().find(|n| n.id == id)
                    {
                        scope.connection = Graph::build(s, n)
                            .connections
                            .iter()
                            .find(|c| c.start.position == a && c.end.position == b)
                            .map(|c| [c.start.id, c.end.id]);
                    }
                    e.job = None;
                }
            }
        }
        if !scope.nets.is_empty()
            || !scope.components.is_empty()
            || scope.room.is_some()
            || !scope.classes.is_empty()
        {
            let connection = scope.connection.and_then(|ids| {
                let n = s.pcb.nets.iter().find(|n| scope.nets.contains(&n.id))?;
                Graph::build(s, n)
                    .connections
                    .into_iter()
                    .find(|c| [c.start.id, c.end.id] == ids)
                    .map(|c| (c.start.position, c.end.position))
            });
            for &(net, a, b) in &self.ratsnest {
                if scope.nets.contains(&net)
                    && (scope.connection.is_none() || connection == Some((a, b)))
                    || s.pcb
                        .board
                        .routing
                        .classes
                        .iter()
                        .any(|c| scope.classes.contains(&c.name) && c.nets.contains(&net))
                {
                    p.line_segment([v.screen(a), v.screen(b)], Stroke::new(2., Color32::YELLOW));
                }
            }
            for c in s
                .pcb
                .components
                .iter()
                .filter(|c| scope.components.contains(&c.id))
            {
                p.circle_stroke(v.screen(c.position), 12., Stroke::new(2., Color32::YELLOW));
            }
            if let Some(room) = s
                .pcb
                .board
                .placement
                .rooms
                .iter()
                .find(|r| Some(&r.name) == scope.room.as_ref())
            {
                p.add(egui::Shape::closed_line(
                    room.outline.iter().map(|&q| v.screen(q)).collect(),
                    Stroke::new(2., Color32::YELLOW),
                ));
            }
        }
        if scope.area.len() == 4 {
            p.rect_stroke(
                Rect::from_two_pos(v.screen(scope.area[0]), v.screen(scope.area[2])),
                0.,
                Stroke::new(2., Color32::LIGHT_BLUE),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(job) = &e.job
            && let Some(r) = &job.status.lock().unwrap().batch
        {
            if e.heat
                && let Some(m) = &r.optimization
            {
                let mm = |x: i64| (x as f64 * 1_000_000. / 2.54).round() as i64;
                for &(_, x, y, _, _, history) in &m.hotspots {
                    let rect = Rect::from_two_pos(
                        v.screen(Point::new(mm(x), mm(y))),
                        v.screen(Point::new(mm(x + 1), mm(y + 1))),
                    );
                    p.rect_filled(
                        rect,
                        0.,
                        Color32::from_rgba_unmultiplied(
                            255,
                            if history > 0 { 36 } else { 165 },
                            0,
                            99,
                        ),
                    );
                }
            }
            if let Some(i) = e.focus
                && let Some(t) = r.remaining.get(i)
            {
                let ends = [v.screen(t.start.position), v.screen(t.end.position)];
                p.line_segment(ends, Stroke::new(2., Color32::YELLOW));
                for q in ends {
                    p.circle_stroke(q, 9., Stroke::new(2., Color32::YELLOW));
                }
            }
            if let Some(c) = &r.placement {
                for m in &c.moves {
                    let a = v.screen(m.from);
                    let b = v.screen(m.to);
                    if a != b {
                        p.arrow(a, b - a, Stroke::new(2., Color32::LIGHT_GREEN));
                    }
                    p.circle_stroke(b, 6., Stroke::new(2., Color32::LIGHT_GREEN));
                    p.text(
                        b,
                        egui::Align2::LEFT_BOTTOM,
                        format!("{} {}°", m.name, m.after),
                        egui::FontId::proportional(13.),
                        Color32::LIGHT_GREEN,
                    );
                }
            }
            for t in &r.tracks {
                for w in t.vertices.windows(2) {
                    p.line_segment(
                        [v.screen(w[0]), v.screen(w[1])],
                        Stroke::new(
                            (t.width as f32 * v.camera.scale / NATIVE_PER_MM).max(2.),
                            pcb_copper_color(t.layer),
                        ),
                    );
                }
            }
            for h in &r.vias {
                let q = v.screen(h.position);
                p.circle_filled(
                    q,
                    (h.diameter as f32 * v.camera.scale / NATIVE_PER_MM / 2.).max(3.),
                    Color32::LIGHT_GRAY,
                );
                p.circle_filled(
                    q,
                    (h.drill as f32 * v.camera.scale / NATIVE_PER_MM / 2.).max(1.),
                    Color32::BLACK,
                );
            }
        }
        true
    }
}
