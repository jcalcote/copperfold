use super::*;
use crate::desktop::surface;
use eda_model::routing::{Build, NetClass, Policy, Profile, Rule};
#[derive(Default)]
pub(super) struct Editor {
    pub(super) mm: Option<bool>,
    pub(super) hide_defaults: bool,
    pub(super) planning: super::planning::Controls,
    draft: Option<Policy>,
    revision: Option<ProjectRevision>,
    pub(super) tab: usize,
    pub(super) row: usize,
    class: usize,
    filter: String,
    copied: Option<u32>,
    net: Option<Id>,
    layer: Option<Layer>,
    selected_nets: Vec<Id>,
    pub(super) picking: Option<(ProjectRevision, Id)>,
    result: Option<(ProjectRevision, Id, Option<Id>)>,
}
impl DesktopApp {
    /// Report row numbers belong to the committed policy, never a reordered draft.
    pub(super) fn edit_report_owner(&mut self, tab: usize, row: usize) {
        let Some(s) = self.state.as_ref() else {
            return;
        };
        if self.flow.dirty(1)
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
                        2 => profiles(ui, &mut p, None),
                        3 => {
                            state.pcb.board.routing = p.clone();
                            ed.inspect(ui, &state)
                        }
                        8 => {
                            state.pcb.board.routing = p.clone();
                            ed.sheet(ui, &state, &mut p);
                        }
                        5 => ed.planning.intent(ui, &state, &mut p.planning),
                        6 => super::planning::escape(ui, &state, &mut p.planning),
                        7 => super::planning::weights(ui, &state, &mut p.planning),
                        _ => self.constraint_editor(ui, &state),
                    }
                });
            ui.separator();
            if self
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
fn display(v: u32, mm: Option<bool>) -> String {
    match mm {
        None => v.to_string(),
        Some(true) => format!("{:.3}", f64::from(v) / 1000.),
        Some(false) => format!("{:.4}", f64::from(v) / 25.4),
    }
}
fn field(ui: &mut egui::Ui, v: &mut u32, mm: Option<bool>, native: Option<i64>) -> egui::Response {
    let mut drag = egui::DragValue::new(v)
        .range(1..=100000)
        .update_while_editing(false);
    if let Some(metric) = mm {
        drag = drag.custom_formatter(move |x, _| {
            native
                .filter(|n| (*n as f64 * 0.00254).round() == x)
                .map_or_else(
                    || display(x as u32, mm),
                    |n| super::requirements::length(n, metric),
                )
        });
    }
    drag = drag.custom_parser(move |text| {
        let t = text.trim().to_ascii_lowercase();
        let (number, factor) = [("mm", 1000.), ("mil", 25.4), ("µm", 1.), ("um", 1.)]
            .into_iter()
            .find_map(|(suffix, scale)| t.strip_suffix(suffix).map(|n| (n, scale)))
            .unwrap_or((
                &t,
                match mm {
                    Some(true) => 1000.,
                    Some(false) => 25.4,
                    None => 1.,
                },
            ));
        let value = (number.trim().parse::<f64>().ok()? * factor).round();
        (1.0..=100000.).contains(&value).then_some(value)
    });
    ui.add(drag)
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
                self.row = 0;
                p.rules.insert(0,Rule {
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
                copy.name = unique("Copy", p.rules.iter().map(|r| r.name.clone()));
                self.row += 1;
                p.rules.insert(self.row, copy);
            }
            if ui.button("Remove Rule").clicked() {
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
        let title = format!("Minimum Clearance Matrix ({} overrides)", r.pair_um.len());
        egui::CollapsingHeader::new(title).id_salt("physical_clearances").show(ui,|ui|{
            use eda_model::routing::{OBJECTS,pair_name};
            ui.small("Additional spacing. Click + to set a pair. Right-click to inherit. The larger floor applies.");
            pick(ui,"Opposing net (matrix only)", &mut r.opposing_net,s.pcb.nets.iter().map(|n|(n.id,n.name.clone())));
            egui::Grid::new("pair_clearances").striped(true).show(ui,|ui|{
                ui.label("");
                for name in OBJECTS {ui.label(name);}
                ui.end_row();
                for (i,name) in OBJECTS.iter().enumerate(){
                    ui.label(*name);
                    for j in 0..=i {
                        let key=pair_name(i,j);
                        if let Some(value)=r.pair_um.get_mut(key){
                            if field(ui,value,self.mm,None).on_hover_text("Right-click to inherit").secondary_clicked(){
                                r.pair_um.remove(key);
                                if r.pair_um.is_empty(){r.opposing_net=None;}
                            }
                        }else if ui.small_button("+").clicked(){
                            r.pair_um.insert(key.into(),r.clearance.unwrap_or(250));
                        }
                    }
                    ui.end_row();
                }
            });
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
                                field(ui, n, self.mm, None);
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
                field(ui, v, self.mm, None);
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
        self.net = Some(id);
        self.layer = Some(layer);
        let base = eda_engine::checks::constraints(s);
        let r = eda_engine::checks::physical::resolve(s, id, layer.bit(), &base);
        let v = &r.settings;
        if let Ok(cells) = eda_engine::requirements::scoped(&s.pcb.applied_constraints, id) {
            ui.label(format!(
                "Source widths · min / preferred / max · {}",
                cells
                    .map(|v| v.map_or("All Nets".to_owned(), |(_, name)| name))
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
                    let mut display = x.map_or("—".into(), |n| {
                        if self.mm == Some(false) {
                            format!("{} mil", super::requirements::length(n, false))
                        } else {
                            format!("{} mm", super::requirements::length(n, true))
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
                field(ui, v, mm, None);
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
    value: Option<u32>,
) {
    let local = source.filter(|&i| {
        let r = &p.rules[i];
        r.net == Some(net)
            && r.layer == Some(layer)
            && r.class.is_none()
            && r.component.is_none()
            && r.laser.is_none()
    });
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
    fn sheet(&mut self, ui: &mut egui::Ui, s: &ProjectState, p: &mut Policy) {
        let b = &s.pcb.board;
        let mut layer = self
            .layer
            .filter(|l| b.mask() & l.bit() != 0)
            .unwrap_or(b.layers()[0]);
        ui.horizontal(|ui| {
            egui::ComboBox::from_label("Copper layer")
                .selected_text(b.title(layer))
                .show_ui(ui, |ui| {
                    for l in b.layers() {
                        ui.selectable_value(&mut layer, l, b.title(l));
                    }
                });
            ui.label("Filter nets");
            ui.text_edit_singleline(&mut self.filter);
        });
        self.layer = Some(layer);
        ui.small("Effective values · Drag or click a value to override this net on this layer. Right-click for Copy, Paste and Remove. Select a net for details.");
        let base = eda_engine::checks::constraints(s);
        let query = self.filter.to_lowercase();
        let mut nets: Vec<_> = s
            .pcb
            .nets
            .iter()
            .filter(|n| n.name.to_lowercase().contains(&query))
            .collect();
        nets.sort_by_key(|n| &n.name);
        let mut edit = None;
        egui::Grid::new("effective_net_table")
            .striped(true)
            .min_col_width(105.)
            .show(ui, |ui| {
                for title in [
                    "Net",
                    "Min width",
                    "Preferred",
                    "Max width",
                    "Clearance",
                    "Limits",
                ] {
                    ui.strong(title);
                }
                ui.end_row();
                for n in nets {
                    let e = eda_engine::checks::physical::resolve(s, n.id, layer.bit(), &base);
                    let v = &e.settings;
                    let selected = self.selected_nets.contains(&n.id);
                    let response = ui.selectable_label(selected, &n.name).on_hover_text(
                        "Ctrl-click multiple nets, then right-click to create a class",
                    );
                    if response.clicked() {
                        if ui.input(|i| i.modifiers.command || i.modifiers.ctrl) {
                            if selected {
                                self.selected_nets.retain(|id| *id != n.id)
                            } else {
                                self.selected_nets.push(n.id)
                            }
                        } else {
                            self.selected_nets = vec![n.id];
                            self.net = Some(n.id);
                            self.tab = 3;
                        }
                    }
                    response.context_menu(|ui| {
                        ui.menu_button("Classes", |ui| {
                            ui.menu_button("Add Selected to Class", |ui| {
                                if ui.button("New Class").clicked() {
                                    let mut nets = if selected {
                                        self.selected_nets.clone()
                                    } else {
                                        vec![n.id]
                                    };
                                    nets.retain(|id| s.pcb.nets.iter().any(|n| n.id == *id));
                                    self.class = p.classes.len();
                                    p.classes.push(NetClass {
                                        name: unique(
                                            "Class",
                                            p.classes.iter().map(|c| c.name.clone()),
                                        ),
                                        nets,
                                    });
                                    self.filter.clear();
                                    self.tab = 1;
                                    ui.close();
                                }
                            });
                        });
                    });
                    let values = [
                        Some(v.default_track_width),
                        v.preferred_track_width,
                        v.maximum_track_width,
                        Some(v.copper_clearance),
                    ];
                    for (col, cell) in values.into_iter().enumerate() {
                        let src = if col == 3 {
                            e.clearance
                        } else {
                            e.sources[0][col]
                        };
                        let label = src.map_or_else(
                            || "Inherited".to_string(),
                            |i| format!("#{} {}", i + 1, b.routing.rules[i].name),
                        );
                        let mut um =
                            (cell.unwrap_or(v.default_track_width) as f64 * 0.00254).round() as u32;
                        let hidden = self.hide_defaults && src.is_none();
                        let response = if cell.is_some() && !hidden {
                            field(ui, &mut um, self.mm, cell)
                        } else {
                            ui.button("+")
                        }
                        .on_hover_text(label);
                        if response.changed() || ((cell.is_none() || hidden) && response.clicked())
                        {
                            edit = Some((n.id, col, src, Some(um.clamp(1, 100000))));
                        }
                        response.context_menu(|ui| {
                            if cell.is_some() && ui.button("Copy (whole µm)").clicked() {
                                self.copied = Some(um);
                                ui.ctx().copy_text(display(um, self.mm));
                                ui.close();
                            }
                            if let Some(v) = self.copied
                                && (1..=100000).contains(&v)
                                && ui.button("Paste copied cell").clicked()
                            {
                                edit = Some((n.id, col, src, Some(v)));
                                ui.close();
                            }
                            if let Some(i) = src {
                                let r = &p.rules[i];
                                if r.net == Some(n.id)
                                    && r.layer == Some(layer)
                                    && r.class.is_none()
                                    && r.component.is_none()
                                    && r.laser.is_none()
                                    && ui.button("Remove rule for this cell").clicked()
                                {
                                    edit = Some((n.id, col, src, None));
                                    ui.close();
                                }
                            }
                        });
                    }
                    if e.conflict.is_some() || !values[..3].iter().flatten().is_sorted() {
                        ui.colored_label(Color32::ORANGE, "Conflict");
                    } else {
                        ui.label(
                            if e.sources[0].iter().any(Option::is_some) || e.clearance.is_some() {
                                "Scoped"
                            } else {
                                "Inherited"
                            },
                        );
                    }
                    ui.end_row();
                }
            });
        if let Some((net, col, src, value)) = edit {
            scoped_cell(p, net, layer, col, src, value);
        }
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
                ui.selectable_value(&mut self.tab, i, title);
            }
        });
        ui.horizontal_wrapped(|ui|{
 if self.mm.is_some(){let mut show=!self.hide_defaults;ui.checkbox(&mut show,"Show Default Values");self.hide_defaults = !show;}
 ui.strong(match self.mm{None=>"µm",Some(true)=>"mm",Some(false)=>"mil"});
 ui.small("PCB overrides · Whole µm precision. First enabled match per cell. Save PCB separately.");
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
                    .add_enabled(valid.is_ok(), egui::Button::new("Apply"))
                    .clicked();
                action.1 = ui
                    .add_enabled(valid.is_ok(), egui::Button::new("OK"))
                    .clicked();
                action.2 = ui.button("Cancel").clicked();
                action.3 = ui.button("Switch to Document View").clicked();
            });
        }
        egui::ScrollArea::both().id_salt(("pcb rules",self.tab)).max_height((ui.ctx().content_rect().height()-260.).max(170.)).show(ui,|ui|{
 ui.set_min_width(815.);
 match self.tab{
 1=>{for g in s.pcb.applied_constraints.iter().filter_map(eda_engine::requirements::group){ui.label(format!("Source · {} · {}",g.name,s.pcb.nets.iter().filter(|n|g.nets.contains(&n.id)).map(|n|n.name.as_str()).collect::<Vec<_>>().join(", ")));}self.classes(ui,p,&s)}
 2=>profiles(ui,p,self.mm),
 3=>{s.pcb.board.routing=p.clone();self.inspect(ui,&s)}
 5=>self.planning.intent(ui,&s,&mut p.planning),
 6=>super::planning::escape(ui,&s,&mut p.planning),
 7=>super::planning::weights(ui,&s,&mut p.planning),
 8=>{s.pcb.board.routing=p.clone();self.sheet(ui,&s,p);}
 10=>{ui.label("Applied source values · edit in the schematic and transfer by ECO");for c in &s.pcb.applied_constraints{ui.label(format!("{}  {} {}",c.rule_id,c.value,c.unit));}super::planning::escape(ui,&s,&mut p.planning)}
 _=>{if self.tab==9{ui.label("All Nets · use an unscoped clearance rule. Object pairs are under Minimum Clearance Matrix.");}self.rules(ui,p,&s)}
 }
 });
        action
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
    pub(super) fn rule_context(&mut self, ui: &mut egui::Ui, s: &ProjectState, v: &View) {
        let (Some(pos), Some(rev)) = (self.selection.wire_context, self.revision) else {
            return;
        };
        let hits = self.rule_targets(s, v, pos);
        if hits.is_empty() {
            return;
        }
        for binary in [false, true] {
            let label = if binary {
                "Applicable Binary Rules"
            } else {
                "Applicable Unary Rules"
            };
            let mut choose = |ui: &mut egui::Ui, id| {
                if binary {
                    self.physical_ui.result = None;
                    self.physical_ui.picking = Some((rev, id));
                    self.status = format!(
                        "First · {} · Pick second copper object · Esc or right-click cancels",
                        diagnostics::object_name(s, id)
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
            } else if r.clicked()
                && let Some(pos) = r.interact_pointer_pos()
            {
                if let Some((other, _)) = self
                    .rule_targets(s, v, pos)
                    .into_iter()
                    .find(|(other, _)| *other != id)
                {
                    self.physical_ui.result = Some((rev, id, Some(other)));
                    self.physical_ui.picking = None;
                    self.status = "Applicable Binary Rules".into();
                } else {
                    self.status = "Pick another copper object or press Esc".into();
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
                ui.strong(diagnostics::object_name(s, id));
                if let Some(other) = other {
                    ui.strong(diagnostics::object_name(s, other));
                    let pairs = eda_engine::checks::physical::pair_limits(s, id, other);
                    if pairs.is_empty() {
                        ui.label("No shared copper layers · clearance inapplicable");
                    }
                    for pair in pairs {
                        ui.label(format!(
                            "{} · Gap {} mm · Required {} mm",
                            s.pcb.board.title(pair.layer),
                            selection::width_mm(pair.gap),
                            selection::width_mm(pair.required)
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
    let v = &rule.settings;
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
        (
            "Width",
            [
                Some(v.default_track_width),
                v.preferred_track_width,
                v.maximum_track_width,
            ],
            rule.sources[0],
        ),
        ("Via diameter", v.via_diameter, rule.sources[1]),
        ("Drill", v.via_drill, rule.sources[2]),
    ] {
        if via && name == "Width" {
            continue;
        }
        ui.label(format!(
            "{name} · {}",
            cells
                .map(|n| n.map_or("—".to_owned(), selection::width_mm))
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
            selection::width_mm(r.settings.copper_clearance),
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
            width: Some([Some(125), None, None]),
            ..Default::default()
        };
        let mut p = Policy {
            rules: vec![general.clone()],
            ..Default::default()
        };
        scoped_cell(&mut p, net, layer, 0, Some(0), Some(333));
        assert_eq!(p.rules[1], general);
        assert_eq!(p.rules[0].net, Some(net));
        assert_eq!(p.rules[0].layer, Some(layer));
        scoped_cell(&mut p, net, layer, 0, Some(0), None);
        assert_eq!(p.rules, [general]);
        scoped_cell(&mut p, net, layer, 0, Some(0), None);
        assert_eq!(p.rules.len(), 1);
    }
}
