use super::*;
use eda_engine::connections::{self, Edit};
use eda_model::connections::Connections;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Tools {
    draft: Option<Draft>,
    place: Option<(Id, Option<Id>)>,
    pick: Option<(bool, bool)>,
    name: Option<String>,
    list: bool,
    not_found: bool,
    search: String,
    n_menu: Option<Pos2>,
}
impl Tools {
    pub(super) fn interacting(&self) -> bool {
        self.pick.is_some() || self.place.is_some() || self.n_menu.is_some() || self.list
    }
}
struct Draft {
    rev: Option<ProjectRevision>,
    kind: Kind,
    id: Id,
    model: Option<Id>,
    discrete: bool,
    comment: String,
    duplicate: bool,
    groups: String,
    original: Connections,
    local: Connections,
    reset: bool,
    duplicate_edited: bool,
    groups_edited: bool,
    own: bool,
    jumpers: BTreeMap<Id, String>,
    error: String,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Symbol,
    Pins,
    Footprint,
    Pads,
}
impl Kind {
    fn pin(self) -> bool {
        matches!(self, Self::Symbol | Self::Pins)
    }
    fn library(self) -> bool {
        matches!(self, Self::Symbol | Self::Footprint)
    }
    fn title(self) -> &'static str {
        if self.pin() {
            "Pin Connections"
        } else {
            "Pad Connections"
        }
    }
}
fn fmt(g: &Connections) -> String {
    format!(
        "Duplicates {} · {}",
        if g.duplicates.is_none() {
            "unset"
        } else if g.duplicates == Some(true) {
            "on"
        } else {
            "off"
        },
        g.groups
            .as_ref()
            .map(|v| v
                .iter()
                .map(|row| row.join(", "))
                .collect::<Vec<_>>()
                .join(" / "))
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| if g.groups.is_none() {
                "Groups unset".into()
            } else {
                "No groups".into()
            })
    )
}
impl Draft {
    fn new(s: &ProjectState, rev: Option<ProjectRevision>, id: Id, kind: Kind) -> Option<Self> {
        let (model, discrete, comment, effective, local, ids) = match kind {
            Kind::Symbol => {
                let sym = s.symbols.symbols.iter().find(|v| v.id == id)?;
                (
                    None,
                    false,
                    None,
                    sym.display.pin_connections.clone(),
                    sym.display.pin_connections.clone(),
                    BTreeMap::new(),
                )
            }
            Kind::Pins => {
                let c = s.schematic.components.iter().find(|v| v.id == id)?;
                (
                    c.footprint_id,
                    c.part_options.jumper,
                    c.part_options.comment.clone(),
                    connections::pins(s, c),
                    c.part_options.pin_connections.clone(),
                    BTreeMap::new(),
                )
            }
            Kind::Footprint => {
                let f = s.footprints.footprints.iter().find(|v| v.id == id)?;
                (
                    Some(id),
                    false,
                    None,
                    f.details.connections(),
                    f.details.connections(),
                    f.details.jumpers.clone(),
                )
            }
            Kind::Pads => {
                let b = s.pcb.components.iter().find(|v| v.id == id)?;
                let f = s
                    .footprints
                    .footprints
                    .iter()
                    .find(|v| v.id == b.footprint_id)?;
                (
                    Some(f.id),
                    b.connections.discrete,
                    b.connections.comment.clone(),
                    connections::pads(b, f),
                    b.connections.local.clone(),
                    b.connections.jumpers.clone(),
                )
            }
        };
        Some(Self {
            rev,
            kind,
            id,
            model,
            discrete,
            comment: comment.unwrap_or_default(),
            original: effective.clone(),
            duplicate: effective.duplicates.unwrap_or_default(),
            groups: effective
                .groups
                .unwrap_or_default()
                .iter()
                .map(|v| v.join(", "))
                .collect::<Vec<_>>()
                .join("\n"),
            own: kind.library() || !local.absent(),
            local,
            reset: false,
            duplicate_edited: false,
            groups_edited: false,
            jumpers: ids.into_iter().map(|(id, n)| (id, n.to_string())).collect(),
            error: String::new(),
        })
    }
    fn command(&self) -> Result<Edit, String> {
        let settings = if !self.own {
            Connections::default()
        } else {
            let groups = self
                .groups
                .lines()
                .map(|line| {
                    if line.split(',').any(|q| q.trim().is_empty()) {
                        return Err(
                            "Enter a group of at least two numbers on each line.".to_owned()
                        );
                    }
                    Ok(line
                        .split([',', ' ', '\t'])
                        .filter(|v| !v.is_empty())
                        .map(str::to_owned)
                        .collect())
                })
                .collect::<Result<Vec<_>, _>>()?;
            Connections {
                duplicates: if self.duplicate_edited {
                    Some(self.duplicate)
                } else {
                    self.local.duplicates
                },
                groups: if self.groups_edited {
                    Some(groups)
                } else {
                    self.local.groups.clone()
                },
            }
        };
        let jumpers = self
            .jumpers
            .iter()
            .map(|(id, v)| {
                v.parse::<u16>()
                    .ok()
                    .filter(|n| *n <= 1000)
                    .map(|n| (*id, n))
                    .ok_or_else(|| "Jumper must be an integer from 0 through 1000.".to_owned())
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        let comment = (!self.comment.is_empty()).then(|| self.comment.clone());
        let component = self.id;
        let discrete = self.discrete;
        Ok(match self.kind {
            Kind::Symbol => Edit::Symbol {
                symbol: component,
                settings,
            },
            Kind::Footprint => Edit::Footprint {
                footprint: component,
                settings,
                jumpers,
            },
            Kind::Pins => Edit::Pins {
                component,
                settings,
                discrete,
                comment,
                footprint: self.model,
            },
            Kind::Pads => Edit::Pads {
                reset: self.reset && !self.own,
                component,
                settings,
                discrete,
                comment,
                footprint: self.model.ok_or("Choose a footprint.")?,
                jumpers,
            },
        })
    }
    fn controls(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        ui.set_max_width(ui.available_width().clamp(180., 340.));
        if !self.kind.library() {
            egui::ComboBox::from_label("Component Type")
                .selected_text(if self.discrete { "Jumper" } else { "Standard" })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.discrete, false, "Standard");
                    ui.selectable_value(&mut self.discrete, true, "Jumper");
                });
            if self.discrete {
                let old = self.model;
                let labels = footprint_manager::binding_labels(&s.footprints.footprints);
                ui.label("Footprint Name");
                egui::ComboBox::from_id_salt("jumper_model")
                    .selected_text(
                        old.and_then(|id| labels.get(&id))
                            .map_or("Choose…", String::as_str),
                    )
                    .width(ui.available_width().min(300.))
                    .wrap()
                    .show_ui(ui, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        for f in &s.footprints.footprints {
                            ui.selectable_value(&mut self.model, Some(f.id), &labels[&f.id]);
                        }
                    });
                if self.model != old {
                    self.jumpers.clear();
                }
                ui.label("Comment");
                ui.text_edit_singleline(&mut self.comment);
                ui.weak("PCB pad nets stay on the board. Use matching nonzero Jumper IDs.");
            }
        }
        if !self.kind.pin()
            && (self.discrete || self.kind.library())
            && let Some(f) = s
                .footprints
                .footprints
                .iter()
                .find(|f| Some(f.id) == self.model)
        {
            ui.separator();
            ui.strong("Jumper · 0 off, 1–1000");
            for p in f.pads.iter().filter(|p| !p.number.is_empty()) {
                ui.horizontal(|ui| {
                    ui.label(format!("Pad {}", p.number));
                    let mut value = self.jumpers.get(&p.id).cloned().unwrap_or_else(|| {
                        f.details
                            .jumpers
                            .get(&p.id)
                            .copied()
                            .unwrap_or_default()
                            .to_string()
                    });
                    let mut changed = ui
                        .add(egui::TextEdit::singleline(&mut value).desired_width(48.))
                        .changed();
                    for (label, delta) in [("−", -1), ("+", 1)] {
                        if ui.small_button(label).clicked()
                            && let Ok(n) = value.parse::<i32>()
                            && (0..=1000).contains(&n)
                            && (0..=1000).contains(&(n + delta))
                        {
                            value = (n + delta).to_string();
                            changed = true;
                        }
                    }
                    if changed {
                        self.error.clear();
                        self.jumpers.insert(p.id, value);
                    }
                    if self.jumpers.contains_key(&p.id) && ui.small_button("Reset").clicked() {
                        self.jumpers.remove(&p.id);
                    }
                });
            }
        }
        ui.separator();
        ui.strong(self.kind.title());
        ui.checkbox(
            &mut self.own,
            if self.kind.library() {
                "Define here"
            } else {
                "Override inherited settings"
            },
        );
        ui.add_enabled_ui(self.own, |ui| {
            if ui
                .checkbox(&mut self.duplicate, "Connect duplicate numbers")
                .changed()
            {
                self.error.clear();
            }
            self.duplicate_edited |= self.duplicate != self.original.duplicates.unwrap_or_default();
            ui.label("One group per line · spaces or commas");
            if ui
                .add(
                    egui::TextEdit::multiline(&mut self.groups)
                        .desired_rows(3)
                        .hint_text("1, 2, 3\n4, 5"),
                )
                .changed()
            {
                self.groups_edited = true;
                self.error.clear();
            }
        });
        if ui.button("Reset to inherited").clicked() {
            self.reset = true;
            self.own = false;
            self.error.clear();
        }
    }
}
impl DesktopApp {
    pub(super) fn connection_button(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        id: Id,
        kind: Kind,
    ) {
        if let Some(d) = Draft::new(s, self.revision, id, kind) {
            if kind == Kind::Pins
                && let Some(c) = s.schematic.components.iter().find(|c| c.id == id)
            {
                ui.label(format!(
                    "Component Type · {}",
                    c.part_options.component_type()
                ));
                if c.part_options.linked_hardware || c.part_options.mechanical.is_some() {
                    return;
                }
                ui.weak(format!(
                    "{} · {}",
                    if d.own { "Local" } else { "Symbol" },
                    fmt(&connections::pins(s, c))
                ));
            }
            if kind.library() {
                ui.weak(fmt(&d.original));
            }
            if kind == Kind::Pads {
                ui.label(if d.discrete {
                    "Component Type · Jumper"
                } else {
                    "Component Type · Standard"
                });
            }
            if ui
                .button(format!("{}…", kind.title()))
                .on_hover_text("Edit internal connections and jumper settings")
                .clicked()
            {
                self.jumpers.draft = Some(d);
            }
        }
    }
    pub(super) fn pad_connections(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        id: Id,
        pad: Option<&eda_model::PcbPad>,
    ) {
        let Some(b) = s.pcb.components.iter().find(|c| c.id == id) else {
            return;
        };
        let Some(f) = s
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == b.footprint_id)
        else {
            return;
        };
        self.connection_button(ui, s, id, Kind::Pads);
        let spec = connections::pads(b, f);
        let origin = |local: bool, library: bool| {
            if b.connections.source_board {
                "Source board"
            } else if local {
                "Local"
            } else if library {
                "Footprint"
            } else if b.id == b.source_component_id {
                "Unset"
            } else {
                "Symbol"
            }
        };
        let library = f.details.connections();
        let local = &b.connections.local;
        let dup = origin(local.duplicates.is_some(), library.duplicates.is_some());
        let groups = origin(local.groups.is_some(), library.groups.is_some());
        if dup == groups {
            ui.weak(format!("{groups} · {}", fmt(&spec)));
        } else {
            ui.weak(format!("Duplicates · {dup} / Groups · {groups}"));
            ui.weak(fmt(&spec));
        }
        if b.id != b.source_component_id && spec != b.connections.from_symbol {
            ui.colored_label(
                Color32::YELLOW,
                format!(
                    "Review symbol difference · {}",
                    fmt(&b.connections.from_symbol)
                ),
            );
        }
        if let Some(p) = pad {
            ui.label(format!(
                "Jumper   {}",
                connections::jumper(b, f, p.footprint_pad_id)
            ));
            if b.connections.discrete {
                let mut net = p.net_id;
                egui::ComboBox::from_label("Net")
                    .selected_text(
                        s.pcb
                            .nets
                            .iter()
                            .find(|n| Some(n.id) == net)
                            .map_or("No Net", |n| n.name.as_str()),
                    )
                    .show_ui(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.jumpers.search)
                                .hint_text("Search nets")
                                .desired_width(160.),
                        );
                        ui.selectable_value(&mut net, None, "No Net");
                        let query = self.jumpers.search.to_lowercase();
                        for n in s
                            .pcb
                            .nets
                            .iter()
                            .filter(|n| n.name.to_lowercase().contains(&query))
                        {
                            ui.selectable_value(&mut net, Some(n.id), &n.name);
                        }
                    });
                if net != p.net_id {
                    self.jumpers.search.clear();
                    self.execute(Command::Connections {
                        edit: Edit::Net { pad: p.id, net },
                    });
                }
            }
        } else {
            if b.connections.discrete {
                ui.label(format!(
                    "{} · {}",
                    footprint_manager::binding_labels(&s.footprints.footprints)[&f.id],
                    b.connections.comment.as_deref().unwrap_or_default()
                ));
            }
            if b.connections.discrete || b.source_component_id == b.id {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Copy Component").clicked() {
                        self.begin_model(f.id, Some(id));
                    }
                    if ui.button("Delete Component").clicked() {
                        self.execute(Command::Connections {
                            edit: Edit::Remove { component: id },
                        });
                    }
                });
            }
        }
    }
    fn begin_model(&mut self, id: Id, copy: Option<Id>) {
        self.reset_editor_interaction();
        self.tool = Tool::Select;
        self.jumpers.place = Some((id, copy));
        self.status = "Place Component · click to place · Esc cancels".into();
    }
    pub(super) fn jumper_place(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Component", |ui| {
            let Some(s) = &self.state else { return };
            if s.footprints.footprints.is_empty() {
                ui.label("Add a project footprint first.");
            }
            let labels = footprint_manager::binding_labels(&s.footprints.footprints);
            let mut place = None;
            ui.set_max_width(300.);
            egui::ScrollArea::vertical()
                .max_height((ui.ctx().content_rect().height() * 0.65).min(420.))
                .show(ui, |ui| {
                    for f in &s.footprints.footprints {
                        if ui.add(egui::Button::new(&labels[&f.id]).wrap()).clicked() {
                            place = Some(f.id);
                            ui.close();
                        }
                    }
                });
            if let Some(id) = place {
                self.begin_model(id, None);
            }
        });
    }
    fn display(&mut self, visible: bool, component: Option<Id>, net: Option<Id>) {
        self.jumpers = Tools::default();
        self.execute(Command::Connections {
            edit: Edit::Display {
                visible,
                component,
                net,
            },
        });
    }
    pub(super) fn jumper_menu(&mut self, ui: &mut egui::Ui, n: bool) {
        for show in [true, false] {
            let verb = if show { "Show" } else { "Hide" };
            let branch = |ui: &mut egui::Ui| {
                for (index, label) in ["Net", "On Component", "All"].into_iter().enumerate() {
                    let label = if n {
                        label.to_owned()
                    } else {
                        format!("{verb} Jumpers · {label}")
                    };
                    if ui.button(label).clicked() {
                        ui.close();
                        self.reset_editor_interaction();
                        self.tool = Tool::Select;
                        if index == 2 {
                            self.display(show, None, None);
                        } else {
                            self.jumpers.pick = Some((show, index == 1));
                            self.status=if index==1{"Pick a jumper component or click empty space to enter its designator"}else{"Pick a pad or connection, or click empty space to enter a net name"}.into();
                        }
                    }
                }
            };
            if n {
                egui::containers::menu::SubMenuButton::new(format!("{verb} Jumpers"))
                    .ui(ui, branch);
            } else {
                let mut branch = branch;
                branch(ui);
                if show {
                    ui.separator();
                }
            }
        }
    }
    pub(super) fn jumper_canvas(&mut self, r: &egui::Response, s: &ProjectState, v: &View) -> bool {
        if self.jumpers.pick.is_none() && self.jumpers.place.is_none() {
            return false;
        }
        if r.secondary_clicked() {
            self.jumpers = Tools::default();
            return true;
        }
        if r.clicked()
            && let Some(pos) = r.hover_pos()
        {
            if let Some((fp, copy)) = self.jumpers.place {
                let designator = (1..)
                    .map(|i| format!("JP{i}"))
                    .find(|d| {
                        !s.pcb
                            .components
                            .iter()
                            .any(|b| b.designator.eq_ignore_ascii_case(d))
                    })
                    .unwrap();
                let position = v.native(pos, self.grid);
                self.execute(Command::Connections {
                    edit: Edit::Place {
                        footprint: fp,
                        designator,
                        position,
                        copy,
                    },
                });
            } else if let Some((show, part)) = self.jumpers.pick {
                let hit = if part {
                    self.component_hits(s, v, pos)
                        .into_iter()
                        .find(|b| b.connections.discrete)
                        .map(|b| b.id)
                } else {
                    self.pick_candidates(s, v, pos)
                        .iter()
                        .find_map(|(id, _)| {
                            s.pcb
                                .nets
                                .iter()
                                .find(|n| {
                                    n.member_pad_ids.contains(id)
                                        || s.pcb
                                            .tracks
                                            .iter()
                                            .any(|t| t.id == *id && t.net_id == n.id)
                                })
                                .map(|n| n.id)
                        })
                        .or_else(|| {
                            self.ratsnest
                                .iter()
                                .find(|(_, a, b)| {
                                    let p = v.screen(*a);
                                    let delta = v.screen(*b) - p;
                                    let t = ((pos - p).dot(delta) / delta.length_sq().max(0.001))
                                        .clamp(0., 1.);
                                    pos.distance(p + t * delta) < 5.
                                })
                                .map(|(id, _, _)| *id)
                        })
                };
                if let Some(id) = hit.or_else(|| indicator_hit(s, v, pos, part)) {
                    self.display(show, part.then_some(id), (!part).then_some(id));
                } else {
                    self.jumpers.name = Some(String::new());
                }
            }
        }
        true
    }
    pub(super) fn jumper_keys(&mut self, ui: &egui::Ui) -> bool {
        if ui.input(|i| i.key_pressed(egui::Key::Escape))
            && (self.jumpers.draft.is_some()
                || self.jumpers.pick.is_some()
                || self.jumpers.place.is_some()
                || self.jumpers.n_menu.is_some())
        {
            self.jumpers = Tools::default();
            self.status = "Canceled".into();
            return true;
        }
        if self.jumpers.draft.is_some() || self.jumpers.name.is_some() {
            return true;
        }
        if self.tab == Tab::Pcb
            && self.tool == Tool::Select
            && !self.dragging
            && !ui.ctx().egui_wants_keyboard_input()
            && !egui::Popup::is_any_open(ui.ctx())
        {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::N)) {
                self.jumpers.n_menu = Some(ui.ctx().pointer_hover_pos().unwrap_or_default());
                return true;
            }
            if let Some(component) = self.selection.single()
                && self.state.as_ref().is_some_and(|s| {
                    s.pcb.components.iter().any(|c| {
                        c.id == component
                            && (c.connections.discrete || c.source_component_id == c.id)
                    })
                })
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete))
            {
                self.execute(Command::Connections {
                    edit: Edit::Remove { component },
                });
                return true;
            }
        }
        false
    }
    pub(super) fn jumper_dialog(&mut self, ctx: &egui::Context) {
        if let Some(pos) = self.jumpers.n_menu {
            let r = egui::Area::new(egui::Id::unique("jumpers"))
                .fixed_pos(pos)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_min_width(146.);
                        self.jumper_menu(ui, true);
                    })
                });
            if r.response.clicked_elsewhere() && !egui::Popup::is_any_open(ctx) {
                self.jumpers.n_menu = None;
            }
        }
        if let Some(mut d) = self.jumpers.draft.take() {
            let Some(s) = self.state.as_ref() else { return };
            let mut open = true;
            let mut apply = false;
            let mut cancel = false;
            surface::tool(d.kind.title())
                .open(&mut open)
                .vscroll(true)
                .show(ctx, |ui| {
                    d.controls(ui, s);
                    ui.horizontal(|ui| {
                        apply = ui.button("Apply").clicked();
                        cancel = ui.button("Cancel").clicked();
                    });
                    if !d.error.is_empty() {
                        ui.colored_label(Color32::LIGHT_RED, &d.error);
                    }
                });
            if apply {
                if self.revision != d.rev {
                    d.error = "Project changed. Cancel and reopen Properties.".into();
                } else {
                    match d.command() {
                        Err(msg) => d.error = msg,
                        Ok(edit) => {
                            let moving = d.kind == Kind::Pads
                                && self.tab == Tab::Pcb
                                && self.dragging
                                && self.placement_paused
                                && self.selection.single() == Some(d.id);
                            let (rotation, bottom, connected) = (
                                self.pcb_ui.pickup.rotation,
                                self.preview_mirrored,
                                self.pcb_ui.pickup.connected,
                            );
                            if Draft::new(s, d.rev, d.id, d.kind)
                                .and_then(|draft| draft.command().ok())
                                .as_ref()
                                == Some(&edit)
                            {
                                return;
                            }
                            if self.execute_result(Command::Connections { edit }) {
                                self.component_draft = None;
                                // Refresh invalidates PCB gestures. Pick up the updated
                                // package at its origin with no stale pad anchor.
                                if moving
                                    && let Some(c) = self
                                        .state
                                        .as_ref()
                                        .and_then(|s| {
                                            s.pcb.components.iter().find(|c| c.id == d.id)
                                        })
                                        .cloned()
                                {
                                    self.pickup_part(&c, connected);
                                    self.pcb_ui.pickup.rotation = rotation;
                                    self.preview_mirrored = bottom;
                                    self.placement_paused = true;
                                    self.status = "Jumper updated · Resume to place".into();
                                }
                                return;
                            }
                            d.error = self.status.clone();
                        }
                    }
                }
            }
            if open && !cancel {
                self.jumpers.draft = Some(d);
            }
        }
        if let Some((show, part)) = self.jumpers.pick
            && let Some(name) = &mut self.jumpers.name
            && let Some(s) = &self.state
        {
            let mut open = true;
            let mut chosen = None;
            let items: Vec<_> = if part {
                s.pcb
                    .components
                    .iter()
                    .filter(|c| c.connections.discrete)
                    .map(|c| (&c.designator, c.id))
                    .collect()
            } else {
                s.pcb.nets.iter().map(|n| (&n.name, n.id)).collect()
            };
            surface::tool(if self.jumpers.list {
                if part {
                    "Components Placed"
                } else {
                    "Nets Loaded"
                }
            } else if part {
                "Component Designator"
            } else {
                "Net Name"
            })
            .open(&mut open)
            .vscroll(true)
            .show(ctx, |ui| {
                if self.jumpers.list {
                    for (label, id) in &items {
                        if ui.button(*label).clicked() {
                            chosen = Some(*id);
                        }
                    }
                } else {
                    ui.label("Enter ? to list choices");
                    let field = ui.text_edit_singleline(name);
                    if field.changed() {
                        self.jumpers.not_found = false;
                    }
                    field.request_focus();
                    if self.jumpers.not_found {
                        ui.colored_label(Color32::LIGHT_RED, "No match. Enter ? to list choices.");
                    }
                    if ui.button("OK").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        if name == "?" {
                            self.jumpers.list = true;
                        } else {
                            chosen = items.iter().find(|(n, _)| **n == *name).map(|(_, id)| *id);
                            self.jumpers.not_found = chosen.is_none();
                        }
                    }
                }
            });
            if let Some(id) = chosen {
                self.display(show, part.then_some(id), (!part).then_some(id));
            } else if !open {
                self.jumpers = Tools::default();
            }
        }
    }
}
fn indicators(s: &ProjectState, v: &View, mut visit: impl FnMut(Id, Id, [Pos2; 3])) {
    for b in s.pcb.components.iter().filter(|b| b.connections.discrete) {
        let Some(f) = s
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == b.footprint_id)
        else {
            continue;
        };
        let owner = b.id;
        for (id, lands) in connections::discrete_groups(b, f) {
            if b.connections.hidden.contains(&id) {
                continue;
            }
            let mut members = lands.iter().filter_map(|id| {
                let p = s
                    .pcb
                    .pads
                    .iter()
                    .find(|p| p.component_id == b.id && p.footprint_pad_id == *id)?;
                let offset = eda_engine::geometry::rotate(
                    f.pads.iter().find(|p| p.id == *id)?.position,
                    b.rotation,
                    b.bottom,
                );
                Some((
                    v.screen(Point::new(b.position.x + offset.x, b.position.y + offset.y)),
                    p.net_id?,
                ))
            });
            let Some((a, net)) = members.next() else {
                continue;
            };
            for (b, n) in members {
                if n != net {
                    continue;
                }
                let mid = a + (b - a) * 0.5 + (b - a).rot90() * 0.38;
                visit(owner, net, [a, mid, b]);
            }
        }
    }
}
fn indicator_hit(s: &ProjectState, v: &View, pos: Pos2, part: bool) -> Option<Id> {
    let mut hit = None;
    indicators(s, v, |owner, net, [a, mid, b]| {
        let mut prev = a;
        for i in 1..=24 {
            let t = i as f32 / 24.;
            let p = a.lerp(mid, t).lerp(mid.lerp(b, t), t);
            let d = p - prev;
            let u = ((pos - prev).dot(d) / d.length_sq().max(0.001)).clamp(0., 1.);
            if pos.distance(prev + u * d) < 5. {
                hit = Some(if part { owner } else { net });
                break;
            }
            prev = p;
        }
    });
    hit
}
pub(super) fn draw(painter: &egui::Painter, s: &ProjectState, v: &View, options: PcbViewOptions) {
    indicators(s, v, |_, net, [a, mid, b]| {
        let color = options
            .colors
            .get(&net)
            .copied()
            .or_else(|| {
                s.pcb
                    .nets
                    .iter()
                    .find(|n| n.id == net)?
                    .color
                    .map(|[r, g, b]| Color32::from_rgb(r, g, b))
            })
            .unwrap_or(Color32::from_rgb(180, 180, 90));
        painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
            [a, mid, b],
            false,
            Color32::TRANSPARENT,
            Stroke::new(1.8, color),
        ));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unrelated_property_keeps_inherited_group_and_explicit_duplicate_choice() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/internal_connections/Pair.kicad_pro");
        let mut s = eda_engine::kicad_project::convert_project(&file).unwrap().0;
        let b = s
            .pcb
            .components
            .iter_mut()
            .find(|b| b.designator == "R1")
            .unwrap();
        let id = b.id;
        b.connections.source_board = false;
        b.connections.local.groups = None;
        let mut d = Draft::new(&s, None, id, Kind::Pads).unwrap();
        assert!(!d.groups.is_empty());
        d.comment = "Only the comment".into();
        let Edit::Pads {
            settings, reset, ..
        } = d.command().unwrap()
        else {
            unreachable!()
        };
        assert!(!reset);
        assert_eq!(settings.duplicates, Some(false));
        assert!(settings.groups.is_none());
    }
}
