use super::*;
mod matrix;
mod sets;
mod sheet;
use crate::desktop::surface;
use eda_model::routing::{Build, NetClass, Policy, Profile, Rule};
#[derive(Default)]
pub(super) struct Editor {
    sets: sets::Sets,
    pub(super) mm: Option<bool>,
    pub(super) hide_defaults: bool,
    pub(super) planning: super::planning::Controls,
    draft: Option<Policy>,
    revision: Option<ProjectRevision>,
    pub(super) tab: usize,
    pub(super) row: usize,
    class: usize,
    filter: String,
    cells: sheet::Cells,
    pair: Option<matrix::Entry>,
    report_pair: Option<&'static str>,
    reveal_matrix: bool,
    net: Option<Id>,
    layer: Option<Layer>,
    pub(super) rows: requirements::RowActions,
    pub(super) cross_mode: bool,
    pub(super) selected_nets: Vec<Id>,
    pub(super) picking: Option<(ProjectRevision, Id)>,
    choices: Vec<(Id, String)>,
    result: Option<(ProjectRevision, Id, Option<Id>)>,
}
impl DesktopApp {
    /// Report row numbers belong to the committed policy, never a reordered draft.
    pub(super) fn edit_report_owner(&mut self, tab: usize, row: usize) {
        self.open_report_rule(tab, row, None);
    }
    pub(super) fn open_report_rule(&mut self, tab: usize, row: usize, pair: Option<&'static str>) {
        let Some(s) = self.state.as_ref() else {
            return;
        };
        if self.flow.dirty(1)
            || self.physical_ui.pending_cell()
            || self
                .physical_ui
                .draft
                .as_ref()
                .is_some_and(|p| *p != s.pcb.board.routing)
        {
            self.status =
                "Finish or discard pending PCB rule edits before opening the reported rule.".into();
            return;
        }
        self.physical_ui.tab = tab;
        self.physical_ui.row = row;
        self.open_requirement(1);
        if tab == 0 && pair.is_none() {
            self.physical_ui.reveal_owner(row);
        }
        if pair.is_some()
            && self
                .state
                .as_ref()
                .is_some_and(|s| s.manifest.managed() == Some(false))
        {
            self.physical_ui.tab = 9;
        }
        self.physical_ui.report_pair = pair;
        self.physical_ui.reveal_matrix = pair.is_some();
    }
    pub(super) fn open_physical_tab(&mut self, tab: usize) {
        if self.physical_ui.pending_cell() {
            self.status = "Finish or cancel the cell edit before switching rules.".into();
            return;
        }
        self.physical_ui.tab = tab;
        self.open_requirement(1);
    }
    pub(super) fn physical_manager(&mut self, ctx: &egui::Context, mut state: ProjectState) {
        let mut open = true;
        let mut ed = std::mem::take(&mut self.physical_ui);
        let mut p = ed.draft.take().unwrap_or_else(|| {
            ed.revision = self.revision;
            state.pcb.board.routing.clone()
        });
        let mut apply = false;
        let mut reload = false;
        let window = surface::tool("Constraint Manager")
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
                    "Physical by Net",
                ]
                .into_iter()
                .enumerate()
                {
                    ed.tab_button(ui, i, title);
                }
                ed.tab_button(ui, 10, "Electrical");
            });
            ui.separator();
            egui::ScrollArea::both()
                .id_salt(ed.tab)
                .max_height((ctx.content_rect().height() - 225.).max(190.))
                .show(ui, |ui| {
                    if ed.tab != 8 {
                        ui.set_min_width(815.);
                    }
                    match ed.tab {
                        0 => ed.rules(ui, &mut p, &state),
                        1 => ed.classes(ui, &mut p, &state),
                        2 => profiles(ui, &mut p, None),
                        3 => {
                            state.pcb.board.routing = p.clone();
                            ed.inspect(ui, &state)
                        }
                        8 => {
                            state.pcb.board.routing = p.clone();
                            ed.sheet(ui, &state, &mut p);
                        }
                        10 => super::planning::unrouted(ui, &mut p.planning),
                        5 => ed.planning.intent(ui, &state, &mut p.planning),
                        6 => super::planning::escape(ui, &state, &mut p.planning),
                        7 => super::planning::weights(ui, &state, &mut p.planning),
                        _ => self.constraint_editor(ui, &state),
                    }
                });
            ui.separator();
            if !ed.pending_cell()
                && self
                    .state
                    .as_ref()
                    .is_some_and(|s| s.pcb.board.routing == p)
            {
                ed.revision = self.revision;
            }
            let stale = ed.revision != self.revision;
            state.pcb.board.routing = p.clone();
            let valid = p
                .validate(&state.pcb)
                .map_err(str::to_owned)
                .and_then(|_| eda_engine::requirements::board(&state));
            if stale {
                ui.colored_label(
                    Color32::ORANGE,
                    "Project changed. Reload before applying PCB rules.",
                );
            } else if let Err(msg) = &valid {
                ui.colored_label(Color32::ORANGE, msg);
            }
            ui.horizontal(|ui| {
                apply = ui
                    .add_enabled(
                        !stale
                            && !ed.pending_cell()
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
        } else {
            ed.cancel_cell();
        }
        self.physical_ui = ed;
        self.show_constraints = open;
    }
}
use eda_model::Microns;
fn display(v: Microns, mm: Option<bool>) -> String {
    match mm {
        None => v.to_string(),
        Some(true) => {
            if v.nm().is_multiple_of(1000) {
                format!("{:.3}", v.mm())
            } else {
                format!("{:.6}", v.mm())
            }
        }
        Some(false) => format!("{:.6}", v.um() / 25.4),
    }
}
pub(super) fn field(
    ui: &mut egui::Ui,
    v: &mut Microns,
    mm: Option<bool>,
    zero: bool,
) -> egui::Response {
    let mut nm = v.nm();
    let drag = egui::DragValue::new(&mut nm)
        .speed(1000.)
        .range(u64::from(!zero)..=100_000_000)
        .update_while_editing(false)
        .custom_formatter(move |x, _| display(Microns::from_nm(x as u64).unwrap_or_default(), mm))
        .custom_parser(move |text| {
            Microns::parse(text, sheet::units(mm))
                .filter(|x| *x <= Microns::MAX && (zero || x.valid()))
                .map(|v| v.nm() as f64)
        });
    let response = ui.add_sized([96., 21.], drag);
    if response.changed() {
        *v = Microns::from_nm(nm).unwrap();
    }
    response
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
    fn tab_button(&mut self, ui: &mut egui::Ui, tab: usize, title: &str) {
        let button =
            egui::Button::selectable(self.tab == tab, title).wrap_mode(egui::TextWrapMode::Extend);
        if ui.add_enabled(!self.pending_cell(), button).clicked() && self.tab != tab {
            self.tab = tab;
            self.cancel_cell();
        }
    }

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
        if !p.component_classes.is_empty() {
            ui.collapsing("Component Classes · edit on schematic", |ui| {
                for (name, ids) in &p.component_classes {
                    let members = s
                        .pcb
                        .components
                        .iter()
                        .filter(|c| ids.contains(&c.source_component_id))
                        .map(|c| c.designator.as_str())
                        .collect::<Vec<_>>();
                    ui.label(format!("{name} · {}", members.join(", ")));
                }
            });
        }
        self.class = self.class.min(p.classes.len().saturating_sub(1));
        let Some(c) = p.classes.get_mut(self.class) else {
            return;
        };
        if let Some(origin) = p.generated_classes.get(&c.name) {
            ui.strong(format!("{} · Generated · {origin}", c.name));
            ui.label("Edit membership on the schematic and use Update PCB Document.");
            for net in s.pcb.nets.iter().filter(|n| c.nets.contains(&n.id)) {
                ui.label(&net.name);
            }
            return;
        }
        let owner = p.user_classes.get(&c.name);
        if owner.is_some() {
            ui.label(
                "Generated members are locked. Edit the schematic and run Update PCB Document.",
            );
        }
        let old = c.name.clone();
        let mut remove = false;
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add_enabled(owner.is_none(), egui::TextEdit::singleline(&mut c.name));
            remove = ui
                .add_enabled(
                    owner.is_none() && !p.rules.iter().any(|r| r.class.as_ref() == Some(&old)),
                    egui::Button::new("Remove Class"),
                )
                .on_disabled_hover_text("Remove class references from rules first")
                .clicked();
            ui.label("Filter");
            ui.text_edit_singleline(&mut self.filter);
            if ui.button("Clear").clicked() {
                self.filter.clear()
            }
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
                if ui
                    .add_enabled(
                        !owner.is_some_and(|o| o.members.contains(&n.id)),
                        egui::Checkbox::new(&mut yes, &n.name),
                    )
                    .changed()
                {
                    if yes {
                        c.nets.push(n.id)
                    } else {
                        c.nets.retain(|id| *id != n.id)
                    }
                }
            }
        }
    }
    fn rule_scope(&mut self, ui: &mut egui::Ui, p: &mut Policy, s: &ProjectState) {
        ui.horizontal(|ui| {
            let add = ui.button("Add Rule").clicked();
            let clearance = ui.button("Add Clearance Rule").clicked();
            if add || clearance {
                self.reveal_matrix = clearance;
                self.report_pair = None;
                self.row = 0;
                p.rules.insert(
                    0,
                    Rule {
                        name: unique(
                            if clearance { "Clearance" } else { "Rule" },
                            p.rules.iter().map(|r| r.name.clone()),
                        ),
                        width: add.then_some([150, 250, 500].map(|n| Some(Microns::whole(n)))),
                        ..Default::default()
                    },
                );
            }
            ui.label("Highest priority first · First enabled match per cell · A dash inherits");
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
                let range = |v: Option<[Option<Microns>; 3]>| {
                    v.map_or("—".into(), |r| {
                        r.map(|v| v.map_or("—".into(), |n| display(n, self.mm)))
                            .join(" / ")
                    })
                };
                ui.label(range(r.width));
                ui.label(r.clearance.map_or("—".into(), |v| display(v, self.mm)));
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
            if ui.button("Duplicate").clicked() {
                let mut copy = p.rules[self.row].clone();
                copy.id = Some(Id::new_v4());
                copy.name = unique("Copy", p.rules.iter().map(|r| r.name.clone()));
                self.row += 1;
                p.rules.insert(self.row, copy);
            }
            if ui.button("Remove Rule").clicked() {
                self.report_pair = None;
                p.rules.remove(self.row);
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
        ui.collapsing(format!("Excluded nets ({})", r.exclude_nets.len()), |ui| {
            ui.horizontal_wrapped(|ui| {
                for n in &s.pcb.nets {
                    let mut yes = r.exclude_nets.contains(&n.id);
                    if ui.checkbox(&mut yes, &n.name).changed() {
                        if yes {
                            r.exclude_nets.push(n.id)
                        } else {
                            r.exclude_nets.retain(|id| *id != n.id)
                        }
                    }
                }
            });
        });
    }
    fn rules(&mut self, ui: &mut egui::Ui, p: &mut Policy, s: &ProjectState) {
        let row = self.row;
        ui.add_enabled_ui(self.pair.is_none(), |ui| self.rule_scope(ui, p, s));
        if self.row != row {
            self.report_pair = None;
        }
        let Some(r) = p.rules.get_mut(self.row) else {
            return;
        };
        self.matrix(ui, r, s);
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
                    *limits = enabled.then_some(init.map(|n| Some(Microns::whole(n))));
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
                                *v = set.then_some(Microns::whole(start));
                            }
                            if let Some(n) = v {
                                field(ui, n, self.mm, false);
                            }
                        });
                    }
                }
                ui.end_row();
            }
            let mut enabled = r.clearance.is_some();
            if ui.checkbox(&mut enabled, "Clearance").changed() {
                r.clearance = enabled.then_some(eda_model::Microns::whole(250));
            }
            if let Some(v) = &mut r.clearance {
                field(ui, v, self.mm, true);
            }
            ui.end_row();
        });
        if [&r.width, &r.diameter, &r.drill]
            .into_iter()
            .flatten()
            .any(|cells| cells.iter().all(Option::is_none))
        {
            ui.label("Uncheck the empty constraint or remove this rule to inherit all cells.");
        }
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
        if ui.link("Back to Physical by Net").clicked() {
            self.tab = 8;
        }
        self.net = Some(id);
        self.layer = Some(layer);
        let base = eda_engine::checks::constraints(s);
        let r = eda_engine::checks::physical::resolve(s, id, layer.bit(), &base);
        let v = &r.settings;
        let rows = &s.pcb.applied_constraints;
        for c in rows {
            if let Some(g) = eda_engine::requirements::group(c)
                && (c.scope_kind == "project" || g.nets.contains(&id))
            {
                let set = g
                    .set
                    .and_then(|k| eda_engine::requirements::definition(rows, k))
                    .map_or(String::new(), |g| format!(" · Constraint Set {}", g.name));
                ui.label(format!("{}{} · {}", g.name, set, g.comment))
                    .on_hover_text(format!(
                        "Scope {} · compiled {:?} · PCB {:?}",
                        c.scope_id, g.compiled, g.nets
                    ));
            }
        }
        if let Ok(mut cells) = eda_engine::requirements::scoped_on(rows, id, Some(layer)) {
            for (v, p) in cells
                .iter_mut()
                .zip(eda_engine::requirements::project_cells(rows, Some(layer)))
            {
                if v.is_none() {
                    *v = p;
                }
            }
            ui.label(format!(
                "Source widths · min / preferred / max · {}",
                cells
                    .map(|v| v.map_or("Default".to_owned(), |(v, name)| format!(
                        "{name} {} mm",
                        super::requirements::length(v, true)
                    )))
                    .join(" / ")
            ));
        }
        ui.label(format!(
            "Draft including manufacturing limits · {}",
            p.active.as_deref().unwrap_or("No active profile")
        ));
        if let Some(f) = p.profile() {
            ui.label(format!(
                "Profile floors (µm) · width {} · clearance {} · drill {}{} · ring {}",
                f.width,
                f.clearance,
                f.drill,
                if f.mechanical_drill_only {
                    " mechanical"
                } else {
                    ""
                },
                f.ring
            ));
        }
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
                ("Width", r.sizes[0], r.sources[0]),
                (
                    "Clearance",
                    [Some(r.gap), None, None],
                    [r.clearance, None, None],
                ),
                ("Via diameter", r.sizes[1], r.sources[1]),
                ("Drill", r.sizes[2], r.sources[2]),
            ] {
                ui.label(label);
                let mut seen = vec![];
                for (x, source) in values.into_iter().zip(sources) {
                    let mut display = x.map_or("—".into(), |n| {
                        if self.mm == Some(false) {
                            format!("{} mil", display(n, Some(false)))
                        } else {
                            format!("{} mm", display(n, Some(true)))
                        }
                    });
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
fn profiles(ui: &mut egui::Ui, p: &mut Policy, mm: Option<bool>) {
    ui.horizontal(|ui| {
        if ui.button("Add Profile").clicked() {
            p.profiles.push(Profile {
                mechanical_drill_only: false,
                name: unique("Profile", p.profiles.iter().map(|f| f.name.clone())),
                width: eda_model::Microns::whole(150),
                clearance: eda_model::Microns::whole(150),
                drill: eda_model::Microns::whole(300),
                ring: eda_model::Microns::whole(125),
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
            ui.radio_value(
                &mut p.active,
                Some(f.name.clone()),
                if f.mechanical_drill_only {
                    "Mechanical drill"
                } else {
                    ""
                },
            );
            let active = p.active.as_ref() == Some(&f.name);
            ui.add_sized([145., 21.], egui::TextEdit::singleline(&mut f.name));
            if active {
                p.active = Some(f.name.clone())
            }
            for v in [&mut f.width, &mut f.clearance, &mut f.drill, &mut f.ring] {
                field(ui, v, mm, false);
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

// A spreadsheet edit must never alter the other nets in a shared rule.
fn scoped_cell(
    p: &mut Policy,
    net: Id,
    layer: Layer,
    column: usize,
    source: Option<usize>,
    value: Option<Microns>,
) {
    let local = source.filter(|&i| p.rules[i].set.is_none() && p.rules[i].local_cell(net, layer));
    let i = if let Some(i) = local {
        i
    } else if value.is_some() {
        let name = unique("Net override", p.rules.iter().map(|r| r.name.clone()));
        p.rules.insert(
            0,
            Rule {
                name,
                net: Some(net),
                layer: Some(layer),
                ..Default::default()
            },
        );
        0
    } else {
        return;
    };
    let r = &mut p.rules[i];
    if column == 3 {
        r.clearance = value
    } else {
        let mut triple = r.width.unwrap_or_default();
        triple[column] = value;
        r.width = triple.iter().any(Option::is_some).then_some(triple);
    }
    if r.width.is_none()
        && r.clearance.is_none()
        && r.diameter.is_none()
        && r.drill.is_none()
        && r.pair_um.is_empty()
    {
        p.rules.remove(i);
    }
}

impl Editor {
    pub(super) fn document(
        &mut self,
        ui: &mut egui::Ui,
        mut s: ProjectState,
        p: &mut Policy,
        dialog: bool,
    ) -> (bool, bool, bool, bool) {
        let mut action = (false, false, false, false);
        ui.horizontal_wrapped(|ui| {
            for (i, title) in [
                (9, "Clearances"),
                (8, "Physical"),
                (10, "Electrical"),
                (0, "All Rules"),
                (1, "Net Classes"),
                (2, "Fabrication"),
                (3, "Applicable Rules"),
                (5, "Routing Topology"),
                (6, "Clearance & Escape"),
                (7, "Routing Costs"),
            ] {
                self.tab_button(ui, i, title);
            }
        });
        ui.horizontal_wrapped(|ui|{
 if self.mm.is_some(){self.view_options(ui);}
 ui.strong(match self.mm{None=>"µm",Some(true)=>"mm",Some(false)=>"mil"});
 ui.small("PCB overrides · 1 nm precision. First enabled match per cell. Save PCB separately.");
 });
        let mut candidate = s.clone();
        candidate.pcb.board.routing = p.clone();
        let valid = p
            .validate(&s.pcb)
            .map_err(str::to_owned)
            .and_then(|_| eda_engine::requirements::board(&candidate));
        if let Err(e) = &valid {
            ui.colored_label(Color32::ORANGE, e);
        }
        if dialog {
            ui.horizontal(|ui| {
                action.0 = ui
                    .add_enabled(
                        valid.is_ok() && !self.pending_cell(),
                        egui::Button::new("Apply"),
                    )
                    .clicked();
                action.1 = ui
                    .add_enabled(
                        valid.is_ok() && !self.pending_cell(),
                        egui::Button::new("OK"),
                    )
                    .clicked();
                action.2 = ui.button("Cancel").clicked();
                action.3 = ui.button("Switch to Document View").clicked();
            });
        }
        if self.tab != 0 {
            self.reset_sets();
        }
        if self.tab == 0 && s.manifest.managed() == Some(false) {
            self.sets_editor(ui, p, &s);
            return action;
        }
        egui::ScrollArea::both().id_salt(("pcb rules",self.tab)).max_height((ui.ctx().content_rect().height()-260.).max(170.)).show(ui,|ui|{
 if self.tab!=8 {ui.set_min_width(815.);}
 match self.tab{
 1=>{for g in s.pcb.applied_constraints.iter().filter_map(eda_engine::requirements::group){ui.label(format!("Source · {} · {}",g.name,s.pcb.nets.iter().filter(|n|g.nets.contains(&n.id)).map(|n|n.name.as_str()).collect::<Vec<_>>().join(", ")));}self.classes(ui,p,&s)}
 2=>profiles(ui,p,self.mm),
 3=>{s.pcb.board.routing=p.clone();self.inspect(ui,&s)}
 5=>self.planning.intent(ui,&s,&mut p.planning),
 6=>super::planning::escape(ui,&s,&mut p.planning),
 7=>super::planning::weights(ui,&s,&mut p.planning),
 8=>{s.pcb.board.routing=p.clone();self.sheet(ui,&s,p);}
 10=>{super::planning::unrouted(ui,&mut p.planning);ui.label("Applied source values · edit in the schematic and transfer by ECO");for c in &s.pcb.applied_constraints{ui.label(format!("{}  {} {}",c.rule_id,c.value,c.unit));}super::planning::escape(ui,&s,&mut p.planning)}
 _=>{if self.tab==9{ui.label("All Nets · use an unscoped clearance rule. Object pairs are under Minimum Clearance Matrix.");}self.rules(ui,p,&s)}
 }
 });
        action
    }
}
fn probe_name(s: &ProjectState, id: Id) -> String {
    let name = diagnostics::object_name(s, id);
    if let Some(item) = s.pcb.board.fixed_copper.iter().find(|f| f.id == id) {
        return format!(
            "{:?} · {} · {}",
            item.kind,
            s.pcb.board.title(item.layer),
            fixed::label(s, item.net_id)
        );
    }
    let net = if let Some(z) = s.pcb.board.pours.polygons.iter().find(|z| z.id == id)
        && let eda_model::pcb::Zone::Pour(net) = z.zone
    {
        Some(net)
    } else {
        eda_engine::geometry::copper(s)
            .iter()
            .find(|c| c.object_id == id)
            .and_then(|c| c.net_id)
    };
    let label = fixed::label(s, net);
    if name.ends_with(&format!(" · {label}")) {
        name
    } else {
        format!("{name} · {label}")
    }
}

impl DesktopApp {
    fn rule_targets(&self, s: &ProjectState, v: &View, pos: Pos2) -> Vec<(Id, String)> {
        let shapes = eda_engine::geometry::copper(s);
        let mut hits = self.pick_candidates(s, v, pos);
        hits.retain(|(id, _)| shapes.iter().any(|c| c.object_id == *id));
        let point = eda_engine::geometry::Shape::Circle(v.native(pos, 0.).into(), 0.);
        for c in shapes {
            if c.layers & self.pick_mask() != 0
                && self.allows(c.object_id)
                && eda_engine::geometry::separation(c.shape, point) == 0.
                && !hits.iter().any(|(id, _)| *id == c.object_id)
            {
                hits.push((c.object_id, diagnostics::object_name(s, c.object_id)));
            }
        }
        hits
    }
    fn area_targets(&self, s: &ProjectState, v: &View, pos: Pos2) -> Vec<(Id, String)> {
        let mut hits = vec![];
        for f in &s.pcb.board.fixed_copper {
            if self.hits_fixed(f, v, pos) {
                hits.push((f.id, probe_name(s, f.id)));
            }
        }
        let point = v.native(pos, 0.);
        for i in eda_engine::pours::fill(s).iter() {
            if i.bit & self.pick_mask() != 0
                && self.allows(i.polygon)
                && s.pcb.board.pours.polygons.iter().any(|z| z.id == i.polygon)
                && !hits.iter().any(|(id, _)| *id == i.polygon)
                && i.contains(point)
            {
                hits.push((i.polygon, probe_name(s, i.polygon)));
            }
        }
        hits
    }
    pub(super) fn rule_context(&mut self, ui: &mut egui::Ui, s: &ProjectState, v: &View) {
        let (Some(pos), Some(rev)) = (self.selection.wire_context, self.revision) else {
            return;
        };
        let mut hits = self.rule_targets(s, v, pos);
        for binary in [false, true] {
            if binary {
                hits.extend(self.area_targets(s, v, pos));
            }
            if hits.is_empty() {
                continue;
            }
            let label = if binary {
                "Applicable Binary Rules"
            } else {
                "Applicable Unary Rules"
            };
            let mut choose = |ui: &mut egui::Ui, id| {
                if binary {
                    self.physical_ui.choices.clear();
                    self.physical_ui.result = None;
                    self.physical_ui.picking = Some((rev, id));
                    self.status = format!(
                        "First · {} · Pick second copper object · Esc or right-click cancels",
                        probe_name(s, id)
                    );
                } else {
                    self.physical_ui.result = Some((rev, id, None));
                }
                ui.close();
            };
            if hits.len() == 1 {
                if ui.button(label).clicked() {
                    choose(ui, hits[0].0);
                }
            } else {
                ui.menu_button(label, |ui| {
                    for (id, name) in &hits {
                        if ui.button(name).clicked() {
                            choose(ui, *id);
                        }
                    }
                });
            }
        }
    }
    pub(super) fn rule_probe(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        s: &ProjectState,
        v: &View,
    ) -> bool {
        if let Some((rev, id)) = self.physical_ui.picking {
            if self.revision != Some(rev)
                || self.tool != Tool::Select
                || r.secondary_clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Escape))
            {
                self.physical_ui.picking = None;
                self.status = "Rule inspection canceled".into();
            } else if !self.physical_ui.choices.is_empty() {
                let mut open = true;
                let mut chosen = None;
                surface::tool("Choose second copper object")
                    .open(&mut open)
                    .show(ui.ctx(), |ui| {
                        for (other, label) in &self.physical_ui.choices {
                            if ui.button(label).on_hover_text(other.to_string()).clicked() {
                                chosen = Some(*other);
                            }
                        }
                    });
                if let Some(other) = chosen {
                    self.physical_ui.result = Some((rev, id, Some(other)));
                    self.physical_ui.picking = None;
                    self.status = "Applicable Binary Rules".into();
                } else if !open {
                    self.physical_ui.picking = None;
                    self.status = "Rule inspection canceled".into();
                }
            } else if r.clicked()
                && let Some(pos) = r.interact_pointer_pos()
            {
                let mut hits = self.rule_targets(s, v, pos);
                hits.extend(self.area_targets(s, v, pos));
                hits.retain(|(other, _)| *other != id);
                match hits.as_slice() {
                    [] => self.status = "Pick another copper object or press Esc".into(),
                    [(other, _)] => {
                        self.physical_ui.result = Some((rev, id, Some(*other)));
                        self.physical_ui.picking = None;
                        self.status = "Applicable Binary Rules".into();
                    }
                    _ => self.physical_ui.choices = hits,
                }
            } else {
                r.clone().on_hover_cursor(egui::CursorIcon::Crosshair);
            }
            return true;
        }
        if let Some((rev, id, other)) = self.physical_ui.result {
            let mut open = true;
            let title = if other.is_some() {
                "Applicable Binary Rules"
            } else {
                "Applicable Unary Rules"
            };
            surface::tool(title).open(&mut open).show(ui.ctx(), |ui| {
                if self.revision != Some(rev) {
                    ui.label("Board changed. Pick again.");
                    return;
                }
                if let Err(msg) = eda_engine::requirements::board(s) {
                    ui.colored_label(Color32::ORANGE, msg);
                    return;
                }
                ui.strong(probe_name(s, id));
                if let Some(other) = other {
                    ui.strong(probe_name(s, other));
                    let pairs = eda_engine::checks::physical::pair_limits(s, id, other);
                    if pairs.is_empty() {
                        ui.label("No shared copper layers · clearance inapplicable");
                    }
                    for pair in pairs {
                        ui.label(format!(
                            "{} · Gap {} mm · Required {} mm",
                            s.pcb.board.title(pair.layer),
                            format_args!("{:.6}", pair.gap_mm),
                            pair.limit.mm()
                        ));
                        ui.label(pair.owner);
                    }
                } else {
                    unary(ui, s, id, self.layer);
                }
            });
            if !open {
                self.physical_ui.result = None;
            }
        }
        false
    }
}
fn unary(ui: &mut egui::Ui, s: &ProjectState, id: Id, active: Layer) {
    let b = &s.pcb.board;
    let copper = eda_engine::geometry::copper(s);
    let Some(obj) = copper.iter().find(|o| o.object_id == id) else {
        return;
    };
    let mask = copper
        .iter()
        .filter(|o| o.object_id == id)
        .fold(0, |m, o| m | o.layers);
    let net = obj.net_id.unwrap_or_default();
    let via = s.pcb.vias.iter().any(|v| v.id == id);
    let layer = if mask & active.bit() != 0 {
        active
    } else {
        b.layers()
            .into_iter()
            .find(|l| mask & l.bit() != 0)
            .unwrap_or(active)
    };
    let rule = eda_engine::checks::physical::object_rules(
        s,
        id,
        net,
        if via { mask } else { layer.bit() },
    );

    if let Some(f) = b.routing.profile() {
        ui.label(format!(
            "Profile · {} · width {} · gap {} · drill {}{} · ring {} µm",
            f.name,
            f.width,
            f.clearance,
            f.drill,
            if f.mechanical_drill_only {
                " mechanical"
            } else {
                ""
            },
            f.ring
        ));
    }
    let source = |i: Option<usize>| i.map_or("Inherited", |j| b.routing.rules[j].name.as_str());
    ui.label(if via {
        "Via span".to_owned()
    } else {
        b.title(layer)
    });
    ui.label("Minimum / Preferred / Maximum · mm");
    for (name, cells, sources) in [
        ("Width", rule.sizes[0], rule.sources[0]),
        ("Via diameter", rule.sizes[1], rule.sources[1]),
        ("Drill", rule.sizes[2], rule.sources[2]),
    ] {
        if via && name == "Width" {
            continue;
        }
        ui.label(format!(
            "{name} · {}",
            cells
                .map(|n| n.map_or("—".to_owned(), |n| n.mm().to_string()))
                .join(" / ")
        ));
        ui.small(sources.map(source).join(" / "));
    }
    for l in b.layers().into_iter().filter(|l| mask & l.bit() != 0) {
        let r = eda_engine::checks::physical::resolve(
            s,
            net,
            l.bit(),
            &eda_engine::checks::constraints(s),
        );
        ui.label(format!(
            "{} clearance · {} mm · {}",
            b.title(l),
            r.gap.mm(),
            source(r.clearance)
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sheet_cell_never_changes_the_shared_rule() {
        let net = Id::new_v4();
        let layer = Layer::TopCopper;
        let general = Rule {
            name: "Board".into(),
            width: Some([Some(eda_model::Microns::whole(125)), None, None]),
            ..Default::default()
        };
        let mut p = Policy {
            rules: vec![general.clone()],
            ..Default::default()
        };
        scoped_cell(
            &mut p,
            net,
            layer,
            0,
            Some(0),
            Some(eda_model::Microns::whole(333)),
        );
        assert_eq!(p.rules[1], general);
        assert_eq!(p.rules[0].net, Some(net));
        assert_eq!(p.rules[0].layer, Some(layer));
        scoped_cell(&mut p, net, layer, 0, Some(0), None);
        assert_eq!(p.rules, [general]);
        scoped_cell(&mut p, net, layer, 0, Some(0), None);
        assert_eq!(p.rules.len(), 1);
    }
}
