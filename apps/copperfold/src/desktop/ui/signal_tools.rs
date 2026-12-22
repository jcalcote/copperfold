use super::*;
use crate::desktop::surface;
use eda_engine::checks::via::SizeMode;
use eda_engine::signals::{self, Action, Bundle, Mode};
use eda_model::{
    Layer,
    signals::{Directive, Pair, Plan, Rule},
};
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Page {
    Sheet,
    Pairs,
    PairRoute,
    Bus,
    Swap,
}
use Page::*;
type Alternatives = Result<Vec<signals::Suggestion>, String>;
#[derive(Default)]
struct SwapEditor {
    tab: usize,
    target: Id,
    data: eda_model::signals::SwapGroups,
    inherit: bool,
    enabled: bool,
    result: Option<Alternatives>,
    worker: Option<std::sync::mpsc::Receiver<Alternatives>>,
    selected: usize,
}
impl SwapEditor {
    fn controls(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        reviewed: &mut bool,
    ) -> Option<Action> {
        let old = self.tab;
        ui.horizontal(|ui| {
            for (i, title) in ["Manual", "Library", "Schematic", "PCB", "Optimize"]
                .iter()
                .enumerate()
            {
                ui.selectable_value(&mut self.tab, i, *title);
            }
        });
        if self.tab != old {
            *reviewed = false;
            self.target = Id::nil();
            self.worker = None;
            self.result = None;
        }
        if self.tab == 0 {
            return None;
        }
        let items: Vec<_> = match self.tab {
            1 => s
                .symbols
                .symbols
                .iter()
                .map(|v| {
                    (
                        v.id,
                        format!(
                            "{} {}",
                            v.name,
                            v.unit.map(|u| u.label()).unwrap_or_default()
                        ),
                    )
                })
                .collect(),
            2 => s
                .schematic
                .components
                .iter()
                .map(|c| {
                    (
                        c.id,
                        format!(
                            "{} · {}",
                            c.designator,
                            s.symbols
                                .symbols
                                .iter()
                                .find(|v| v.id == c.symbol_id)
                                .map(|v| v
                                    .unit
                                    .map(|u| u.label())
                                    .unwrap_or_else(|| v.name.clone()))
                                .unwrap_or_default()
                        ),
                    )
                })
                .collect(),
            _ => s
                .pcb
                .components
                .iter()
                .map(|c| (c.id, c.designator.clone()))
                .collect(),
        };
        let old = self.target;
        if self.target.is_nil()
            && let Some((id, _)) = items.first()
        {
            self.target = *id
        }
        ui.horizontal(|ui| {
            choice(
                ui,
                if self.tab == 1 { "Symbol" } else { "Component" },
                &mut self.target,
                &items,
            )
        });
        let changed = self.target != old;
        if changed {
            self.worker = None;
            self.result = None;
            *reviewed = false;
            self.selected = 0;
        }
        if self.tab >= 3 {
            let c = s.pcb.components.iter().find(|c| c.id == self.target);
            if changed {
                self.enabled = c.is_some_and(|c| c.swap_enabled == Some(true));
            }
            if self.tab == 3 {
                ui.checkbox(&mut self.enabled, "Enable in PCB");
                ui.label("Enable after defining interchangeable functions. Disabling also blocks manual PCB swaps.");
                return Some(Action::EnableSwapping {
                    component: self.target,
                    enabled: self.enabled,
                });
            }
            if let Some(worker) = &self.worker {
                match worker.try_recv() {
                    Ok(result) => {
                        self.result = Some(result);
                        self.worker = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ui.spinner();
                        ui.label("Comparing assignments…");
                    }
                    Err(_) => {
                        self.result = Some(Err("Swap analysis stopped".into()));
                        self.worker = None;
                    }
                }
            }
            if ui
                .add_enabled(
                    self.worker.is_none(),
                    egui::Button::new("Find improvements"),
                )
                .clicked()
            {
                let (tx, rx) = std::sync::mpsc::channel();
                let snapshot = s.clone();
                let target = self.target;
                let ctx = ui.ctx().clone();
                self.worker = Some(rx);
                self.result = None;
                std::thread::spawn(move || {
                    let _ =
                        tx.send(signals::suggestions(&snapshot, target).map_err(|e| e.to_string()));
                    ctx.request_repaint();
                });
                self.selected = 0;
                *reviewed = false;
            }
            ui.small("Estimates for the current placement. Apply one change, then compare again before routing.");
            match &self.result {
                Some(Err(e)) => {
                    ui.label(e);
                }
                Some(Ok(rows)) if rows.is_empty() => {
                    ui.label("No eligible improvement found within the search limit.");
                }
                Some(Ok(rows)) => {
                    for (i, row) in rows.iter().enumerate() {
                        if ui
                            .selectable_value(
                                &mut self.selected,
                                i,
                                format!(
                                    "Group {} · {} · {:.2} to {:.2} mm · {} to {} crossings",
                                    row.group,
                                    row.changes[0].replace("→", "to"),
                                    row.before_mm,
                                    row.after_mm,
                                    row.before_crossings,
                                    row.after_crossings
                                ),
                            )
                            .changed()
                        {
                            *reviewed = false
                        }
                    }
                    let row = &rows[self.selected];
                    ui.separator();
                    for text in &row.changes {
                        ui.monospace(text);
                    }
                    let mut action = row.action.clone();
                    ui.label(if matches!(action, Action::SwapParts { .. }) {
                        "Stages a gate swap. Use Update Schematics to back-annotate or revert."
                    } else {
                        "Changes PCB pad assignments and schematic pin bindings together."
                    });
                    ui.checkbox(
                        reviewed,
                        "I checked electrical functions, firmware assignments and this mapping",
                    );
                    match &mut action {
                        Action::Swap { reviewed: r, .. }
                        | Action::SwapParts { reviewed: r, .. } => *r = *reviewed,
                        _ => unreachable!(),
                    }
                    return Some(action);
                }
                None => {}
            }
            return Some(Action::Swap {
                first: vec![],
                second: vec![],
                reviewed: false,
            });
        }
        let component = s
            .schematic
            .components
            .iter()
            .find(|c| self.tab == 2 && c.id == self.target);
        let symbol = component.map_or(self.target, |c| c.symbol_id);
        if changed {
            self.inherit = component.is_some_and(|c| c.part_options.swap_groups.is_none());
            self.data = component
                .and_then(|c| signals::groups(s, c))
                .or_else(|| s.symbols.swap_groups.get(&symbol))
                .cloned()
                .unwrap_or_default();
        }
        if component.is_some() {
            if ui
                .checkbox(&mut self.inherit, "Inherit library groups")
                .changed()
                && self.inherit
            {
                self.data = s
                    .symbols
                    .swap_groups
                    .get(&symbol)
                    .cloned()
                    .unwrap_or_default();
            }
        } else {
            ui.small("Library defaults apply to every instance that inherits this symbol.");
        }
        if let Some(sym) = s.symbols.symbols.iter().find(|v| v.id == symbol) {
            ui.add_enabled_ui(!self.inherit,|ui|{
                let unit=sym.unit.is_some();
                if unit{
                    ui.horizontal(|ui|{name(ui,"Part group",&mut self.data.part);
                        if ui.button("Number by pin position").clicked(){
                            let mut pins=sym.pins.iter().collect::<Vec<_>>();
                            pins.sort_by_key(|p|(p.position.y,p.position.x,&p.name));
                            for (i,p) in pins.into_iter().enumerate(){self.data.pins.entry(p.id).or_default().sequence=(i+1).to_string();}
                        }
                    });
                }else{ui.small("Give interchangeable pins the same group. For pairs, assign both polarities of each pair the same pair group. Blank excludes a pin.");}
                egui::Grid::new("swap_attributes").striped(true).show(ui,|ui|{
                    ui.strong("Pin");ui.strong("Name");ui.strong("Type");
                    if unit{ui.strong("Sequence ID");}else{ui.strong("Pin group");ui.strong("Pair group");}
                    ui.end_row();
                    for p in &sym.pins{
                        ui.label(&p.number);ui.label(&p.name);ui.label(format!("{:?}",p.electrical_type));
                        let entry=self.data.pins.entry(p.id).or_default();
                        let field=|ui:&mut egui::Ui,v:&mut String|{ui.add(egui::TextEdit::singleline(v).desired_width(98.).char_limit(48));};
                        if unit{field(ui,&mut entry.sequence)}
                        else if p.hidden||p.shared||!p.additional_pad_numbers.is_empty(){ui.label("Unavailable");}
                        else{field(ui,&mut entry.pin);field(ui,&mut entry.pair)}
                        ui.end_row();
                    }
                });
                if ui.button("Clear groups").clicked(){self.data=Default::default()}
            });
        }
        self.data.pins.retain(|_, v| *v != Default::default());
        Some(Action::SwapGroups {
            symbol,
            instance: component.map(|c| c.id),
            groups: (!self.inherit).then(|| self.data.clone()),
        })
    }
}

pub(super) struct Edit {
    groups: SwapEditor,
    revision: Option<eda_model::ProjectRevision>,
    page: Page,
    plan: Plan,
    sheet: Id,
    dirs: Vec<Directive>,
    suffix: [String; 2],
    bundle: Bundle,
    swap: [Id; 4],
    eligible_sources: HashMap<Id, bool>,
    double: bool,
    reviewed: bool,
    gap_cycle: usize,
    user_gap: Option<u32>,
    reversed: bool,
    fixed_offset: Option<Pos2>,
    width_cycle: usize,
    user_width: Option<u32>,
    live: bool,
    trial: Option<(Action, Result<ProjectState, String>)>,
}
pub(super) fn choice(ui: &mut egui::Ui, label: &str, id: &mut Id, items: &[(Id, String)]) {
    ui.label(label);
    egui::ComboBox::from_id_salt(label)
        .width(132.)
        .selected_text(
            items
                .iter()
                .find(|x| x.0 == *id)
                .map_or("Choose…", |x| x.1.as_str()),
        )
        .show_ui(ui, |ui| {
            for (i, name) in items {
                ui.selectable_value(id, *i, name);
            }
        });
}
pub(super) fn name(ui: &mut egui::Ui, label: &str, s: &mut String) {
    ui.label(label);
    ui.add(egui::TextEdit::singleline(s).desired_width(88.));
}
pub(super) fn dimension(ui: &mut egui::Ui, label: &str, n: &mut Option<u32>, value: u32) {
    let mut enabled = n.is_some();
    if ui.checkbox(&mut enabled, label).changed() {
        *n = enabled.then_some(value)
    }
    if let Some(x) = n {
        ui.add(egui::DragValue::new(x).suffix(" µm"));
    }
}
pub(super) fn layer(
    ui: &mut egui::Ui,
    s: &ProjectState,
    label: &str,
    l: &mut Option<Layer>,
    empty: &str,
) {
    ui.label(label);
    egui::ComboBox::from_id_salt(label)
        .selected_text(l.map_or_else(|| empty.into(), |x| format!("{x:?}")))
        .show_ui(ui, |ui| {
            if !empty.is_empty() {
                ui.selectable_value(l, None, empty);
            }
            for x in s
                .pcb
                .board
                .layers()
                .into_iter()
                .filter(|x| s.pcb.board.signal(*x))
            {
                ui.selectable_value(l, Some(x), format!("{x:?}"));
            }
        });
}
fn pair_row(
    ui: &mut egui::Ui,
    items: &[(Id, String)],
    title: &mut String,
    class: &mut String,
    p: &mut Id,
    n: &mut Id,
    focus: egui::Id,
) -> bool {
    ui.horizontal(|ui| {
        ui.label("Pair");
        ui.add(
            egui::TextEdit::singleline(title)
                .id(focus)
                .desired_width(88.),
        );
        name(ui, "Class", class);
        choice(ui, "+", p, items);
        choice(ui, "−", n, items);
        ui.button("Delete").clicked()
    })
    .inner
}
fn stats(r: &signals::Report) -> String {
    format!(
        "{}   Planar P {:.3} / N {:.3} mm   skew {:.3}   min gap {}   vias {} / {}",
        r.name,
        r.length_mm[0],
        r.length_mm[1],
        r.skew_mm,
        r.minimum_gap_mm.map_or("—".into(), |v| format!("{v:.3}")),
        r.vias[0],
        r.vias[1]
    )
}
impl Edit {
    fn setup(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        highlight: &mut Option<[Id; 2]>,
    ) -> Action {
        let items = if self.page == Sheet {
            signals::drawings(s, self.sheet)
        } else {
            s.pcb.nets.iter().map(|n| (n.id, n.name.clone())).collect()
        };
        let mut add = false;
        ui.horizontal(|ui| {
            add = ui.button("Add Pair").clicked();
            if self.page == Pairs {
                name(ui, "Positive suffix", &mut self.suffix[0]);
                name(ui, "Negative", &mut self.suffix[1]);
                if ui.button("Create from Nets").clicked() {
                    let mut pcb = s.pcb.clone();
                    pcb.board.signals = self.plan.clone();
                    self.plan.pairs.extend(signals::discover(
                        &pcb,
                        &self.suffix[0],
                        &self.suffix[1],
                    ));
                }
            }
        });
        let mut free = items
            .iter()
            .filter(|(id, _)| {
                if self.page == Sheet {
                    !self
                        .dirs
                        .iter()
                        .any(|d| [d.positive, d.negative].contains(id))
                } else {
                    !self.plan.pairs.iter().any(|d| d.nets().contains(id))
                }
            })
            .map(|x| x.0);
        let positive = free.next().unwrap_or_default();
        let negative = free.next().unwrap_or_default();
        if self.page == Sheet {
            ui.label("Choose the positive and negative nets on this sheet. Run Design → Update PCB to transfer.");
            if add {
                self.dirs.push(Directive {
                    name: String::new(),
                    class: String::new(),
                    positive,
                    negative,
                })
            }
            let mut i = 0;
            self.dirs.retain_mut(|d| {
                i += 1;
                !ui.push_id(i, |ui| {
                    pair_row(
                        ui,
                        &items,
                        &mut d.name,
                        &mut d.class,
                        &mut d.positive,
                        &mut d.negative,
                        egui::Id::unique(("directive-name", i)),
                    )
                })
                .inner
            });
            return Action::Directives {
                sheet: self.sheet,
                pairs: self.dirs.clone(),
            };
        }
        if add {
            self.plan.pairs.push(Pair {
                name: String::new(),
                class: String::new(),
                positive,
                negative,
                schematic: false,
            })
        }
        let mut i = 0;
        let reports = signals::reports(s);
        self.plan.pairs.retain_mut(|d| {
            i += 1;
            let focus = egui::Id::unique(("pcb-pair-name", i));
            ui.push_id(i, |ui| {
                let remove = ui
                    .add_enabled_ui(!d.schematic, |ui| {
                        pair_row(
                            ui,
                            &items,
                            &mut d.name,
                            &mut d.class,
                            &mut d.positive,
                            &mut d.negative,
                            focus,
                        )
                    })
                    .inner;
                if let Some(r) = reports.iter().find(|r| r.name == d.name) {
                    ui.horizontal(|ui| {
                        if ui.button("Highlight").clicked() {
                            *highlight = Some(d.nets())
                        }
                        let row = ui.selectable_label(false, stats(r));
                        if (row.double_clicked() || ui.button("Edit").clicked()) && !d.schematic {
                            ui.memory_mut(|m| m.request_focus(focus));
                        }
                    });
                    ui.small(format!(
                        "{}   Coupled {:.3} / {:.3} mm   Uncoupled {:.3} / {:.3} mm",
                        if d.schematic {
                            "Schematic directive"
                        } else {
                            "PCB"
                        },
                        r.coupled_mm[0],
                        r.coupled_mm[1],
                        r.uncoupled_mm[0],
                        r.uncoupled_mm[1]
                    ));
                    for p in &r.problems {
                        ui.colored_label(Color32::YELLOW, p);
                    }
                }
                ui.separator();
                !remove
            })
            .inner
        });
        ui.horizontal(|ui| {
            ui.strong("Differential Pairs Routing");
            if ui.button("Add Rule").clicked() {
                self.plan.rules.push(Rule {
                    name: format!("Rule {}", self.plan.rules.len() + 1),
                    ..Default::default()
                })
            }
        });
        ui.small("First matching value wins. Blank scope matches all. Measurements above reflect the current board.");
        let mut up = None;
        let mut remove = None;
        for (j, r) in self.plan.rules.iter_mut().enumerate() {
            ui.push_id(("rule", j), |ui| {
                ui.horizontal(|ui| {
                    name(ui, "Name", &mut r.name);
                    name(ui, "Pair", &mut r.pair);
                    name(ui, "Class", &mut r.class);
                    name(ui, "Net class", &mut r.net_class);
                });
                ui.horizontal(|ui| {
                    layer(ui, s, "Layer", &mut r.layer, "Any");
                    dimension(ui, "Width", &mut r.width_um, 250);
                    dimension(ui, "Gap", &mut r.gap_um, 350);
                    if j > 0 && ui.button("Raise").clicked() {
                        up = Some(j)
                    }
                    if ui.button("Remove").clicked() {
                        remove = Some(j)
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    dimension(ui, "Min width", &mut r.min_width_um, 200);
                    dimension(ui, "Max width", &mut r.max_width_um, 350);
                    dimension(ui, "Min gap", &mut r.min_gap_um, 250);
                    dimension(ui, "Max gap", &mut r.max_gap_um, 450);
                    dimension(ui, "Uncoupled", &mut r.uncoupled_um, 5000);
                    dimension(ui, "Skew", &mut r.skew_um, 200);
                });
                ui.separator();
            });
        }
        if let Some(j) = up {
            self.plan.rules.swap(j, j - 1)
        }
        if let Some(j) = remove {
            self.plan.rules.remove(j);
        }
        Action::Configure {
            plan: self.plan.clone(),
        }
    }
    fn controls(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        highlight: &mut Option<[Id; 2]>,
    ) -> Action {
        if matches!(self.page, Sheet | Pairs) {
            return self.setup(ui, s, highlight);
        }
        if self.page == Swap
            && let Some(spec) = self.groups.controls(ui, s, &mut self.reviewed)
        {
            return spec;
        }
        let pads: Vec<_> = s
            .pcb
            .pads
            .iter()
            .filter_map(|p| {
                let c = s.pcb.components.iter().find(|c| c.id == p.component_id)?;
                let n = s.pcb.nets.iter().find(|n| Some(n.id) == p.net_id)?;
                Some((p.id, format!("{}-{}  {}", c.designator, p.number, n.name)))
            })
            .collect();
        if self.page == Swap {
            let old = (self.double, self.swap);
            ui.checkbox(&mut self.double, "Exchange differential pairs in P/N order");
            for j in 0..=usize::from(self.double) {
                ui.horizontal(|ui| {
                    choice(ui, ["First pin", "First N"][j], &mut self.swap[j], &pads);
                    choice(
                        ui,
                        ["Exchange with", "Second N"][j],
                        &mut self.swap[j + 2],
                        &pads,
                    );
                });
            }
            if old != (self.double, self.swap) {
                self.reviewed = false
            }
            ui.label("Verify interchangeable functions in the datasheet. Apply changes both the PCB pad assignments and the schematic pin map.");
            ui.checkbox(&mut self.reviewed, "I reviewed and approve this mapping");
            let n = if self.double { 2 } else { 1 };
            return Action::Swap {
                first: self.swap[..n].to_vec(),
                second: self.swap[2..2 + n].to_vec(),
                reviewed: self.reviewed,
            };
        }
        let b = &mut self.bundle;
        if self.page == PairRoute {
            ui.label("Pick either pad on the board or choose a pair below.");
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(b.pair.is_none(), "Pick on PCB")
                    .clicked()
                {
                    b.replace = false;
                    b.pair = None;
                    b.lanes.clear()
                }
                for d in &self.plan.pairs {
                    if ui
                        .selectable_label(b.pair.as_ref() == Some(&d.name), &d.name)
                        .clicked()
                    {
                        if b.pair.as_ref() != Some(&d.name) {
                            b.replace = false;
                        }
                        b.pair = Some(d.name.clone());
                        b.lanes = signals::pair_lanes(s, d, None).unwrap_or_default();
                    }
                }
            });
            if self.plan.pairs.is_empty() {
                ui.label("Define pairs in Design → Differential Pairs Editor first.");
            }
        } else {
            ui.label(
                "Select 2–32 two-pad connections. Reverse individual lanes to align the pad banks.",
            );
            ui.horizontal(|ui| {
                if ui.button("All").clicked() {
                    b.lanes = s
                        .pcb
                        .nets
                        .iter()
                        .filter_map(|n| signals::terminals(s, n.id, None))
                        .collect()
                }
                if ui.button("Clear").clicked() {
                    b.lanes.clear()
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("lanes")
                .max_height(230.)
                .show(ui, |ui| {
                    for n in &s.pcb.nets {
                        let Some(lane) = signals::terminals(s, n.id, None) else {
                            continue;
                        };
                        ui.horizontal(|ui| {
                            let index = b
                                .lanes
                                .iter()
                                .position(|l| l.start == lane.start || l.start == lane.end);
                            let mut on = index.is_some();
                            if ui.checkbox(&mut on, &n.name).changed() {
                                if let Some(i) = index {
                                    b.lanes.remove(i);
                                } else {
                                    b.lanes.push(lane)
                                }
                                return;
                            }
                            if let Some(i) = index {
                                let l = &mut b.lanes[i];
                                for id in [l.start, l.end] {
                                    if let Some(p) = pads.iter().find(|x| x.0 == id) {
                                        ui.label(&p.1);
                                    }
                                }
                                if ui.button("Reverse").clicked() {
                                    std::mem::swap(&mut l.start, &mut l.end)
                                }
                            }
                        });
                    }
                });
        }
        ui.separator();
        ui.horizontal(|ui| {
            let mut start = Some(b.layer);
            layer(ui, s, "Start", &mut start, "");
            b.layer = start.unwrap();
            layer(ui, s, "Via to", &mut b.exit, "Same layer");
            if b.exit.is_some() {
                ui.label("Via offset");
                ui.add(egui::DragValue::new(&mut b.via_offset_um).suffix(" µm"));
            }
        });
        ui.horizontal(|ui| {
            dimension(ui, "Width", &mut b.width_um, 250);
            dimension(ui, "Gap", &mut b.gap_um, 350);
            ui.label("Offset");
            ui.add(egui::DragValue::new(&mut b.offset_um).suffix(" µm"));
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut b.mode, Mode::Stop, "Stop");
            ui.selectable_value(&mut b.mode, Mode::Walk, "Walk around");
            ui.selectable_value(&mut b.mode, Mode::Push, "Push");
            ui.checkbox(&mut b.replace, "Replace complete unlocked routes");
        });
        ui.small(bank_summary(s, b));
        if b.replace {
            ui.colored_label(Color32::YELLOW,"Replacement rebuilds both paths using the displayed settings. Previous bends and via positions will be lost.");
        }
        Action::Route { bundle: b.clone() }
    }
    fn test(&mut self, s: &ProjectState, spec: &Action) -> &Result<ProjectState, String> {
        if self.trial.as_ref().is_none_or(|x| &x.0 != spec) {
            self.trial = Some((
                spec.clone(),
                signals::preview(s, spec).map_err(|e| e.to_string()),
            ))
        }
        &self.trial.as_ref().unwrap().1
    }
}
impl DesktopApp {
    pub(super) fn signal_button(&mut self, ui: &mut egui::Ui, page: Page, title: &str) {
        if !ui.button(title).clicked() {
            return;
        }
        ui.close();
        self.open_signal_tool(page, None);
    }
    pub(super) fn pair_action(&mut self, ui: &mut egui::Ui, ids: &[Id]) {
        let Some(s) = &self.state else { return };
        let mut matching = s.pcb.board.signals.pairs.iter().filter(|d| {
            s.pcb
                .tracks
                .iter()
                .any(|t| ids.contains(&t.id) && d.nets().contains(&t.net_id))
        });
        if let Some(pair) = matching.next()
            && matching.next().is_none()
            && ui.button(format!("Re-route Pair {}…", pair.name)).clicked()
        {
            let pair = pair.clone();
            ui.close();
            self.open_signal_tool(PairRoute, Some(pair))
        }
    }
    pub(super) fn interactive_swaps(&mut self, ui: &mut egui::Ui) {
        for (title, double) in [
            ("Interactive Pin/Net Swapping", false),
            ("Interactive Differential-Pair Swapping", true),
        ] {
            if ui.button(title).clicked() {
                ui.close();
                self.open_signal_tool(Swap, None);
                if let Some(e) = &mut self.signal_edit {
                    e.double = double;
                    e.live = true;
                }
            }
        }
    }
    pub(super) fn bank_wheel(&mut self, steps: i32) -> bool {
        let Some(e) = self
            .signal_edit
            .as_mut()
            .filter(|e| e.live && matches!(e.page, Bus | PairRoute))
        else {
            return false;
        };
        if let Some(s) = &self.state {
            step_layer(s, &mut e.bundle, steps);
        }
        true
    }
    pub(super) fn configure_part_swap(&mut self, id: Id, pcb: bool) {
        self.open_signal_tool(Swap, None);
        if let Some(edit) = &mut self.signal_edit {
            edit.groups.tab = if pcb { 3 } else { 2 };
            edit.groups.target = id;
            if let Some(s) = &self.state {
                if pcb {
                    edit.groups.enabled = s
                        .pcb
                        .components
                        .iter()
                        .any(|c| c.id == id && c.swap_enabled == Some(true));
                } else if let Some(c) = s.schematic.components.iter().find(|c| c.id == id) {
                    edit.groups.inherit = c.part_options.swap_groups.is_none();
                    edit.groups.data = signals::groups(s, c).cloned().unwrap_or_default();
                }
            }
        }
    }
    fn open_signal_tool(&mut self, page: Page, source: Option<Pair>) {
        let selected = self.selection.ids.clone();
        self.reset_editor_interaction();
        let Some(s) = &self.state else { return };
        let Some(sh) = s.schematic.sheets.first() else {
            return;
        };
        let mut bundle = Bundle {
            layer: self.layer,
            ..Default::default()
        };
        if let Some(pair) = source {
            bundle.lanes = signals::pair_lanes(s, &pair, None).unwrap_or_default();
            let mut run = s.pcb.tracks.iter().filter(|t| t.net_id == pair.positive);
            if let Some(t) = run.next() {
                bundle.layer = t.layer;
                bundle.exit = run.find(|other| other.layer != t.layer).map(|t| t.layer);
            }
            bundle.pair = Some(pair.name);
            bundle.replace = true;
        }
        if page == Bus {
            for n in &s.pcb.nets {
                if let Some(mut l) = signals::terminals(s, n.id, None)
                    && (selected.contains(&l.start)
                        || selected.contains(&l.end)
                        || s.pcb
                            .tracks
                            .iter()
                            .any(|t| t.net_id == n.id && selected.contains(&t.id)))
                {
                    if selected.contains(&l.end) && !selected.contains(&l.start) {
                        std::mem::swap(&mut l.start, &mut l.end);
                    }
                    bundle.lanes.push(l)
                }
            }
        }
        let mut dirs = sh.pairs.clone();
        if page == Sheet
            && selected.len() == 1
            && s.schematic
                .wires
                .iter()
                .any(|w| w.sheet_id == sh.id && selected.contains(&w.id))
        {
            let items = signals::drawings(s, sh.id);
            if let Some(net) = eda_engine::connectivity::compile(s)
                .into_iter()
                .find(|n| n.drawing_ids.contains(&selected[0]))
                && let Some((anchor, label)) =
                    items.iter().find(|(id, _)| net.drawing_ids.contains(id))
                && !dirs.iter().any(|d| {
                    net.drawing_ids.contains(&d.positive) || net.drawing_ids.contains(&d.negative)
                })
            {
                let negative = label.ends_with("_N");
                let base = label.strip_suffix(if negative { "_N" } else { "_P" });
                let mate = base
                    .and_then(|name| {
                        items.iter().find(|(_, other)| {
                            other == &format!("{name}{}", if negative { "_P" } else { "_N" })
                        })
                    })
                    .map(|x| x.0)
                    .unwrap_or_default();
                dirs.push(Directive {
                    name: base.unwrap_or_default().into(),
                    class: String::new(),
                    positive: if negative { mate } else { *anchor },
                    negative: if negative { *anchor } else { mate },
                });
            }
        }
        self.signal_edit = Some(Edit {
            revision: self.revision,
            page,
            plan: s.pcb.board.signals.clone(),
            sheet: sh.id,
            dirs,
            suffix: ["_P".into(), "_N".into()],
            bundle,
            groups: SwapEditor::default(),
            swap: [Id::nil(); 4],
            eligible_sources: HashMap::new(),
            reviewed: false,
            double: false,
            gap_cycle: 0,
            user_gap: None,
            reversed: false,
            fixed_offset: None,
            width_cycle: 0,
            user_width: None,
            live: false,
            trial: None,
        });
    }
    pub(super) fn signal_dialog(&mut self, ctx: &egui::Context) {
        if self.signal_edit.as_ref().is_none_or(|e| e.live) {
            return;
        }
        let mut edit = self.signal_edit.take().unwrap();
        if edit.revision != self.revision {
            self.status = "Project changed · reopen editor".into();
            return;
        }
        let Some(s) = &self.state else { return };
        let mut apply = None;
        let mut cancel = false;
        let mut highlight = None;
        let modal = surface::dialog(ctx, "signals").show(ctx, |ui| {
            ui.set_width(715.);
            ui.heading(match edit.page {
                Sheet => "Differential Pair Directives",
                Pairs => "Differential Pairs Editor",
                PairRoute => "Interactive Differential Pair Routing",
                Bus => "Interactive Multi-Routing",
                Swap => "Configure Pin Swapping",
            });
            ui.separator();
            let spec = egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 215.).max(180.))
                .show(ui, |ui| edit.controls(ui, s, &mut highlight))
                .inner;
            let pick = edit.page == PairRoute && edit.bundle.pair.is_none();
            let route = matches!(edit.page, PairRoute | Bus);
            let valid = if pick || edit.page == Swap && edit.groups.tab == 4 && !edit.reviewed {
                false
            } else {
                match edit.test(s, &spec) {
                    Err(err) => {
                        ui.colored_label(Color32::YELLOW, err);
                        false
                    }
                    Ok(next) => {
                        if let Action::Route { bundle } = &spec {
                            ui.label(format!(
                                "{} lanes · {} tracks · {} vias on board",
                                bundle.lanes.len(),
                                next.pcb.tracks.len(),
                                next.pcb.vias.len()
                            ));
                            if let Some(r) = signals::reports(next)
                                .iter()
                                .find(|r| Some(&r.name) == bundle.pair.as_ref())
                            {
                                ui.label(stats(r));
                            }
                        }
                        true
                    }
                }
            };
            ui.separator();
            ui.horizontal(|ui| {
                if route
                    && ui
                        .add_enabled(
                            (pick && !edit.plan.pairs.is_empty()) || edit.bundle.lanes.len() >= 2,
                            egui::Button::new("Route on PCB"),
                        )
                        .clicked()
                {
                    edit.live = true;
                }
                if ui
                    .add_enabled(
                        valid,
                        egui::Button::new(if route { "Commit at Offset" } else { "Apply" }),
                    )
                    .clicked()
                {
                    apply = Some(spec)
                }
                cancel = ui.button("Cancel").clicked();
            });
        });
        if let Some(ids) = highlight {
            self.select_net_ids(ids.into_iter().collect());
        } else if let Some(spec) = apply {
            if self.execute_result(Command::SignalTools { spec }) {
                self.status = "Signals updated · Ctrl+Z to undo".into()
            }
        } else if !cancel && !modal.should_close() {
            self.signal_edit = Some(edit)
        }
    }
    pub(super) fn signal_canvas(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        p: &egui::Painter,
        s: &ProjectState,
        v: &View,
    ) -> bool {
        if self.signal_edit.as_ref().is_none_or(|e| !e.live) {
            return false;
        }
        let mut edit = self.signal_edit.take().unwrap();
        if edit.revision != self.revision
            || response.secondary_clicked()
            || ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.status = "Signal editing cancelled".into();
            return true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Tab)) {
            edit.live = false;
            self.signal_edit = Some(edit);
            return true;
        }
        let Some(pos) = response.hover_pos() else {
            self.signal_edit = Some(edit);
            return true;
        };
        draw_pcb_components(p, s, v, &self.selection, self.pcb_options());
        let lands = eda_engine::geometry::lands(s);
        let at = |id| {
            lands
                .iter()
                .find(|l| l.object_id == id)
                .map(|l| l.shape.center())
        };
        let click = response.clicked();
        if edit.page == Swap {
            let source = edit.swap[0].is_nil();
            let mut prompt = format!(
                "Pick {} {} · Esc cancel",
                if source {
                    "source"
                } else {
                    "compatible target"
                },
                if edit.double { "pair pad" } else { "pin" }
            );
            let candidates = self.pick_candidates(s, v, pos);
            if let Some((id, name)) = candidates
                .iter()
                .find(|(id, _)| s.pcb.pads.iter().any(|q| q.id == *id))
            {
                prompt.push_str(&format!(" · {name}"));
                let group = swap_side(s, *id, edit.double);
                let result = group.and_then(|ids| {
                    if source {
                        let eligible=edit.eligible_sources.entry(*id).or_insert_with(||has_swap_target(s,*id,&ids));
                        if !*eligible{return Err("No eligible exchange for this source · check swap groups, timing and routing".into());}
                    } else {
                        signals::preview(
                            s,
                            &Action::Swap {
                                first: edit.swap[..ids.len()].to_vec(),
                                second: ids.clone(),
                                reviewed: true,
                            },
                        )
                        .map_err(|e| e.to_string())?;
                    }
                    Ok(ids)
                });
                match result {
                    Err(reason) => prompt = reason,
                    Ok(ids) => {
                        for id in &ids {
                            if let Some(q) = at(*id) {
                                p.circle_stroke(
                                    v.screen(q),
                                    10.,
                                    Stroke::new(2., Color32::LIGHT_GREEN),
                                );
                            }
                        }
                        if click {
                            let i = if source { 0 } else { 2 };
                            edit.swap[i..i + ids.len()].copy_from_slice(&ids);
                            edit.live = source;
                        }
                    }
                }
            }
            bank_prompt(p, response.rect, prompt, Color32::YELLOW);
            self.signal_edit = Some(edit);
            return true;
        }
        let b = &mut edit.bundle;
        use egui::Key;
        let shift = ui.input(|i| i.modifiers.shift);
        let key = |k| ui.input(|i| i.key_pressed(k));
        if shift && key(Key::R) {
            b.mode = match b.mode {
                Mode::Stop => Mode::Walk,
                Mode::Walk => Mode::Push,
                Mode::Push => Mode::Stop,
            };
        }
        if key(Key::Num4) {
            b.via_size = match b.via_size {
                SizeMode::Minimum => SizeMode::Preferred,
                SizeMode::Preferred => SizeMode::Maximum,
                SizeMode::Maximum => SizeMode::Minimum,
            };
        }
        if ui.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e,egui::Event::Text(t) if t=="*"))
        }) {
            step_layer(s, b, 1);
        }
        if key(Key::Space) && !shift {
            edit.reversed = !edit.reversed;
        }
        if key(Key::Backspace) && b.exit.take().is_none() {
            edit.fixed_offset = Some(pos);
            b.offset_um = 0;
        }
        if shift
            && key(Key::Num6)
            && let Some(pair) = edit
                .plan
                .pairs
                .iter()
                .find(|p| Some(&p.name) == b.pair.as_ref())
        {
            let r = signals::effective(&s.pcb, &edit.plan, pair, b.layer);
            if edit.gap_cycle == 0 {
                edit.user_gap = b.gap_um;
            }
            b.gap_um = [r.min_gap_um, r.gap_um, r.max_gap_um, edit.user_gap][edit.gap_cycle];
            edit.gap_cycle = (edit.gap_cycle + 1) % 4;
        }
        if edit.page == Bus && (key(Key::B) || key(Key::C)) {
            let mut defaults = b.clone();
            defaults.gap_um = None;
            if let Ok(d) = signals::dimensions(s, &defaults) {
                let min = (d.minimum as f64 * 0.00254).round().max(1.) as u32;
                let current = b
                    .gap_um
                    .unwrap_or(((d.pitch - d.width) as f64 * 0.00254).round() as u32);
                let step = (self.grid * 1000.).round().max(1.) as u32;
                b.gap_um = Some(if key(Key::C) {
                    min
                } else if shift {
                    current.saturating_sub(step).max(min)
                } else {
                    current.saturating_add(step).max(min)
                });
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Num3))
            && let Some(pair) = edit
                .plan
                .pairs
                .iter()
                .find(|p| Some(&p.name) == b.pair.as_ref())
        {
            let rule = signals::effective(&s.pcb, &edit.plan, pair, b.layer);
            if edit.width_cycle == 0 {
                edit.user_width = b.width_um
            }
            b.width_um = [
                rule.min_width_um,
                rule.width_um,
                rule.max_width_um,
                edit.user_width,
            ][edit.width_cycle];
            edit.width_cycle = (edit.width_cycle + 1) % 4;
        }
        let mut msg = "Click a paired pad · Tab options · Esc cancel".to_string();
        let mut color = Color32::LIGHT_GREEN;
        if b.lanes.is_empty() {
            let pad = s
                .pcb
                .pads
                .iter()
                .filter_map(|pad| {
                    let center = v.screen(at(pad.id)?);
                    let net = pad.net_id?;
                    let pair = edit.plan.pairs.iter().find(|d| d.nets().contains(&net))?;
                    Some((pos.distance(center), center, pad.id, pair))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((distance, center, id, pair)) = pad.filter(|x| x.0 < 18.) {
                p.circle_stroke(center, distance.max(9.), egui::Stroke::new(2., color));
                msg = format!("{} · click to start", pair.name);
                if click {
                    if let Some(lanes) = signals::pair_lanes(s, pair, Some(id)) {
                        b.lanes = lanes;
                        b.pair = Some(pair.name.clone())
                    } else {
                        self.status = "Choose a pair with two pads per member".into();
                        return true;
                    }
                }
            }
        } else {
            let points: Vec<_> = b
                .lanes
                .iter()
                .flat_map(|l| [l.start, l.end])
                .filter_map(at)
                .collect();
            if points.len() != 2 * b.lanes.len() {
                self.status = "Missing pad geometry".into();
                return true;
            }
            let vertical = points[0].y.abs_diff(points[1].y) > points[0].x.abs_diff(points[1].x);
            let axis = |p: Point| if vertical { p.x } else { p.y };
            let mut starts: Vec<_> = points
                .as_chunks::<2>()
                .0
                .iter()
                .map(|w| axis(w[0]))
                .collect();
            starts.sort();
            let mut ends: Vec<_> = points
                .as_chunks::<2>()
                .0
                .iter()
                .map(|w| axis(w[1]))
                .collect();
            ends.sort();
            let center = (starts[0] + ends[0] + starts.last().unwrap() + ends.last().unwrap()) / 4;
            if edit.fixed_offset != Some(pos) {
                edit.fixed_offset = None;
                b.offset_um =
                    ((axis(v.native(pos, self.grid)) - center) as f64 * 0.00254).round() as i32;
                if edit.reversed {
                    b.offset_um = b.offset_um.saturating_neg();
                }
            }
            let spec = Action::Route { bundle: b.clone() };
            let caption = format!(
                "{} µm · click to commit · Tab options · Esc cancel",
                b.offset_um
            );
            let pair = b.pair.clone();
            match edit.test(s, &spec) {
                Err(e) => {
                    color = Color32::YELLOW;
                    msg = format!("{e} · Tab options · Esc cancel")
                }
                Ok(next) => {
                    for t in &next.pcb.tracks {
                        if !s.pcb.tracks.contains(t) {
                            p.add(egui::Shape::line(
                                t.vertices.iter().map(|x| v.screen(*x)).collect(),
                                egui::Stroke::new(
                                    3.,
                                    if t.layer == self.layer {
                                        color
                                    } else {
                                        Color32::LIGHT_BLUE
                                    },
                                ),
                            ));
                        }
                    }
                    for via in &next.pcb.vias {
                        if !s.pcb.vias.contains(via) {
                            p.circle_stroke(
                                v.screen(via.position),
                                5.,
                                egui::Stroke::new(2., Color32::WHITE),
                            );
                        }
                    }
                    msg = signals::reports(next)
                        .iter()
                        .find(|r| Some(&r.name) == pair.as_ref())
                        .map_or_else(|| caption.clone(), |r| format!("{}\n{caption}", stats(r)));
                    if let Some(via) = next.pcb.vias.iter().find(|v| !s.pcb.vias.contains(v)) {
                        msg.push_str(&format!(
                            " · via Ø{:.0}/{:.0} µm",
                            via.diameter as f64 * 0.00254,
                            via.drill as f64 * 0.00254
                        ));
                    }
                    if click {
                        if self.execute_result(Command::SignalTools { spec }) {
                            self.status = "Group routed · Ctrl+Z to undo".into()
                        }
                        return true;
                    }
                }
            }
        }
        msg.push_str(&format!("\n{}", bank_summary(s, &edit.bundle)));
        bank_prompt(p, response.rect, msg, color);
        self.signal_edit = Some(edit);
        true
    }
}
fn bank_prompt(p: &egui::Painter, rect: egui::Rect, msg: String, color: Color32) {
    let loc = rect.left_top() + egui::vec2(10., 54.);
    let text = p.layout(
        msg,
        egui::FontId::proportional(14.),
        color,
        rect.width() - 25.,
    );
    p.rect_filled(
        egui::Rect::from_min_size(loc, text.size()).expand(4.),
        3.,
        Color32::BLACK,
    );
    p.galley(loc, text, color);
}
// Use the same transaction validation as the final review before offering
// a pickup. Only pads on this component can be compatible targets.
fn has_swap_target(s: &ProjectState, id: Id, first: &[Id]) -> bool {
    let Some(source) = s.pcb.pads.iter().find(|p| p.id == id) else {
        return false;
    };
    s.pcb
        .pads
        .iter()
        .filter(|p| p.component_id == source.component_id && !first.contains(&p.id))
        .filter_map(|p| swap_side(s, p.id, first.len() == 2).ok())
        .any(|second| {
            signals::preview(
                s,
                &Action::Swap {
                    first: first.to_vec(),
                    second,
                    reviewed: true,
                },
            )
            .is_ok()
        })
}
fn swap_side(s: &ProjectState, id: Id, double: bool) -> Result<Vec<Id>, String> {
    let pad = s
        .pcb
        .pads
        .iter()
        .find(|p| p.id == id)
        .ok_or("Pick an assigned pad")?;
    let net = pad.net_id.ok_or("Pick an assigned pad")?;
    if s.pcb
        .components
        .iter()
        .any(|c| c.id == pad.component_id && c.swap_enabled == Some(false))
    {
        return Err("Swapping disabled on PCB".into());
    }
    let pair = s
        .pcb
        .board
        .signals
        .pairs
        .iter()
        .find(|p| p.nets().contains(&net));
    match (pair, double) {
        (None, false) => Ok(vec![id]),
        (None, true) => Err("Pick a differential pair".into()),
        (Some(_), false) => Err("Use differential-pair swapping".into()),
        (Some(pair), true) => pair
            .nets()
            .into_iter()
            .map(|n| {
                let mut pins = s
                    .pcb
                    .pads
                    .iter()
                    .filter(|p| p.net_id == Some(n) && p.component_id == pad.component_id);
                let pin = pins.next().ok_or("Missing pair pad")?;
                if pins.next().is_some() {
                    return Err("Ambiguous pair assignment".into());
                }
                Ok(pin.id)
            })
            .collect(),
    }
}
fn step_layer(s: &ProjectState, b: &mut Bundle, steps: i32) {
    if steps == 0 {
        return;
    }
    let layers: Vec<_> = s
        .pcb
        .board
        .layers()
        .into_iter()
        .filter(|l| s.pcb.board.signal(*l))
        .collect();
    if let Some(i) = layers.iter().position(|l| *l == b.exit.unwrap_or(b.layer)) {
        let next = layers[(i as i64 + i64::from(steps)).rem_euclid(layers.len() as i64) as usize];
        b.exit = (next != b.layer).then_some(next);
    }
}
fn bank_summary(s: &ProjectState, b: &Bundle) -> String {
    let mut text = format!(
        "{:?} (Shift+R) · fixed 45° (Shift+Space) · Space mirror · {:?} → {:?} (*) · via {:?} (4)",
        b.mode,
        b.layer,
        b.exit.unwrap_or(b.layer),
        b.via_size
    );
    if let Ok(d) = signals::dimensions(s, b) {
        text.push_str(&format!(
            "\nWidth {:.0} · edge gap {:.0} · pitch {:.0} µm",
            d.width as f64 * 0.00254,
            (d.pitch - d.width) as f64 * 0.00254,
            d.pitch as f64 * 0.00254
        ));
    }
    if let Some(pair) = s
        .pcb
        .board
        .signals
        .pairs
        .iter()
        .find(|p| Some(&p.name) == b.pair.as_ref())
    {
        let r = signals::effective(&s.pcb, &s.pcb.board.signals, pair, b.layer);
        let value = |n: Option<u32>| n.map_or("default".into(), |v| v.to_string());
        text.push_str(&format!(
            "\n3 width {}/{}/{} · Shift+6 gap {}/{}/{} · then custom",
            value(r.min_width_um),
            value(r.width_um),
            value(r.max_width_um),
            value(r.min_gap_um),
            value(r.gap_um),
            value(r.max_gap_um)
        ));
    } else if b.lanes.is_empty() {
        text.push_str(" · select a bank to see dimensions");
    } else {
        text.push_str(" · B/Shift+B gap · C clearance");
    }
    text.push_str("\n5/6/8 · aligned bank only · no stagger or alternate span patterns");
    text
}
pub(super) fn markers(p: &egui::Painter, s: &ProjectState, v: &View) {
    let sch = &s.schematic;
    for d in sch.sheets.iter().flat_map(|sh| &sh.pairs) {
        for (id, sign) in [(d.positive, "+"), (d.negative, "−")] {
            if let Some(pos) = sch
                .labels
                .iter()
                .find(|l| l.id == id)
                .map(|l| l.position)
                .or_else(|| {
                    sch.wires
                        .iter()
                        .find(|w| w.id == id)?
                        .vertices
                        .first()
                        .copied()
                })
            {
                p.text(
                    v.screen(pos),
                    egui::Align2::RIGHT_TOP,
                    format!("Δ{}{sign}", d.name),
                    egui::FontId::proportional(11.),
                    Color32::from_rgb(134, 40, 115),
                );
            }
        }
    }
}
