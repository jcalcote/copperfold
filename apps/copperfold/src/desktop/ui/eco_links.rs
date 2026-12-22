//! Draft physical links and manual net matches. Only Perform Update writes a PCB.
use super::*;
use crate::desktop::surface;
use std::collections::BTreeMap;

struct Item {
    id: Id,
    name: String,
    footprint: Option<Id>,
    description: String,
}
impl Item {
    fn new(id: Id, name: String, footprint: Option<Id>, s: &ProjectState) -> Self {
        let description = s
            .footprints
            .footprints
            .iter()
            .find(|f| Some(f.id) == footprint)
            .map_or_else(|| name.clone(), |f| format!("{name} · {}", f.name));
        Self {
            id,
            name,
            footprint,
            description,
        }
    }
}

pub(super) struct Draft {
    revision: ProjectRevision,
    nets: bool,
    prompt: bool,
    resume: bool,
    sides: [Vec<Item>; 2],
    picks: [Option<Id>; 2],
    mask: [String; 2],
    original: BTreeMap<Id, Id>,
    pairs: BTreeMap<Id, Id>,
    matched: Option<Id>,
    properties: [bool; 2],
    confirm: bool,
    error: String,
}

impl Draft {
    fn new(revision: ProjectRevision, nets: bool, prompt: bool) -> Self {
        Self {
            revision,
            nets,
            prompt,
            resume: prompt,
            sides: Default::default(),
            picks: [None; 2],
            mask: Default::default(),
            original: BTreeMap::new(),
            pairs: BTreeMap::new(),
            matched: None,
            properties: [true, false],
            confirm: false,
            error: String::new(),
        }
    }
    fn available(&self, side: usize) -> Vec<&Item> {
        self.sides[side]
            .iter()
            .filter(|v| {
                !self.pairs.iter().any(|(&b, &s)| [s, b][side] == v.id)
                    && v.description
                        .to_lowercase()
                        .contains(&self.mask[side].to_lowercase())
            })
            .collect()
    }
    fn auto(&mut self) {
        let [by_name, by_fp] = self.properties;
        let sources = self.available(0);
        let targets = self.available(1);
        let same = |a: &Item, b: &Item| {
            (by_name || by_fp)
                && (!by_name || a.name.eq_ignore_ascii_case(&b.name))
                && (!by_fp || a.footprint.is_some() && a.footprint == b.footprint)
        };
        let mut matches = vec![];
        for b in targets.iter() {
            let mut candidates = sources.iter().filter(|a| same(a, b));
            if let Some(a) = candidates.next()
                && candidates.next().is_none()
                && targets.iter().filter(|t| same(a, t)).count() == 1
            {
                matches.push((b.id, a.id));
            }
        }
        self.pairs.extend(matches);
        self.picks = [None; 2];
    }
    fn controls(&mut self, ui: &mut egui::Ui) {
        let mut pair = false;
        ui.columns(2, |cols| {
            for (i, ui) in cols.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.strong(if i == 0 {
                        "Unmatched reference · Schematic"
                    } else {
                        "Unmatched target · PCB"
                    });
                    if ui
                        .add(egui::TextEdit::singleline(&mut self.mask[i]).hint_text("Filter mask"))
                        .changed()
                    {
                        self.picks[i] = None;
                    }
                    let mut pick = self.picks[i];
                    egui::ScrollArea::vertical()
                        .max_height(156.)
                        .show(ui, |ui| {
                            for value in self.available(i) {
                                let response = if self.nets {
                                    egui::CollapsingHeader::new(&value.name)
                                        .id_salt(value.id)
                                        .show(ui, |ui| {
                                            ui.selectable_label(
                                                pick == Some(value.id),
                                                &value.description,
                                            )
                                        })
                                        .body_returned
                                } else {
                                    Some(ui.selectable_label(
                                        pick == Some(value.id),
                                        &value.description,
                                    ))
                                };
                                if let Some(r) = response
                                    && r.clicked()
                                {
                                    pick = Some(value.id);
                                    pair |= r.double_clicked();
                                }
                            }
                        });
                    self.picks[i] = pick;
                });
            }
        });
        ui.horizontal(|ui| {
            pair |= ui
                .add_enabled(
                    self.picks.iter().all(Option::is_some),
                    egui::Button::new("Pair"),
                )
                .clicked();
            if !self.nets {
                ui.checkbox(&mut self.properties[0], "Designator");
                ui.checkbox(&mut self.properties[1], "Footprint");
                if ui.button("Pair All by Properties").clicked() {
                    self.auto();
                }
            }
        });
        if !self.nets {
            ui.small("Matching uses every checked property. Comment is unavailable because PCB components have no stored comment.");
        }
        if pair && let [Some(a), Some(b)] = self.picks {
            self.pairs.insert(b, a);
            self.picks = [None; 2];
        }
        ui.separator();
        ui.strong(format!("Matched ({})", self.pairs.len()));
        let mut remove = false;
        egui::ScrollArea::vertical()
            .id_salt("matched")
            .max_height(142.)
            .show(ui, |ui| {
                for (&b, &a) in &self.pairs {
                    let name = |i: usize, id| {
                        self.sides[i]
                            .iter()
                            .find(|v| v.id == id)
                            .map_or("?", |v| v.description.as_str())
                    };
                    let status = if self.original.get(&b) == Some(&a) || self.nets {
                        ""
                    } else {
                        " · Link Modified"
                    };
                    let r = ui.selectable_label(
                        self.matched == Some(b),
                        format!("{} <-> {}{status}", name(0, a), name(1, b)),
                    );
                    if r.clicked() {
                        self.matched = Some(b);
                        remove = r.double_clicked()
                    }
                }
            });
        ui.horizontal(|ui| {
            remove |= ui
                .add_enabled(self.matched.is_some(), egui::Button::new("Unpair"))
                .clicked();
            if ui.button("Unpair All").clicked() {
                self.pairs.clear();
                self.matched = None;
            }
            let removed = self
                .original
                .keys()
                .filter(|id| !self.pairs.contains_key(id))
                .count();
            if removed > 0 {
                ui.label(format!("Link Removed · {removed}"));
            }
        });
        if remove && let Some(id) = self.matched.take() {
            self.pairs.remove(&id);
        }
    }
}

impl DesktopApp {
    pub(super) fn component_links(&mut self, prompt: bool) {
        let (Some(s), Some(revision)) = (&self.state, self.revision) else {
            return;
        };
        let mut d = Draft::new(revision, false, prompt);
        let sch = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&s.schematic);
        let mut ids = HashSet::new();
        for (c, id, name) in eda_engine::channels::occurrences(sch) {
            if c.part_options.mechanical.is_none() && ids.insert(id) {
                d.sides[0].push(Item::new(id, name, c.footprint_id, s));
            }
        }
        for c in &s.pcb.components {
            d.sides[1].push(Item::new(
                c.id,
                c.designator.clone(),
                Some(c.footprint_id),
                s,
            ));
            if ids.contains(&c.source_component_id) {
                d.original.insert(c.id, c.source_component_id);
            }
        }
        d.pairs.clone_from(&d.original);
        if prompt && (d.available(0).is_empty() || d.available(1).is_empty()) {
            self.net_prompt();
            return;
        }
        self.links = Some(d);
    }

    pub(super) fn net_prompt(&mut self) {
        let (Some(p), Some(s)) = (&self.eco, &self.state) else {
            return;
        };
        let mut d = Draft::new(p.project_revision, true, true);
        for r in &p.rows {
            let (side, n) = match &r.operation {
                EcoOperation::UpsertNet { net } if !s.pcb.nets.iter().any(|n| n.id == net.id) => {
                    (0, net)
                }
                EcoOperation::RemoveNet { net_id } => {
                    let Some(n) = s.pcb.nets.iter().find(|n| n.id == *net_id) else {
                        continue;
                    };
                    (1, n)
                }
                _ => continue,
            };
            let pads = n
                .member_pad_ids
                .iter()
                .map(|id| eco_nets::pad_name(s, *id, p))
                .collect::<Vec<_>>()
                .join(", ");
            d.sides[side].push(Item {
                id: r.id,
                name: n.name.clone(),
                description: format!("{} · {pads}", n.name),
                footprint: None,
            });
        }
        if d.sides.iter().all(|v| !v.is_empty()) {
            self.links = Some(d)
        }
    }

    pub(super) fn link_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.links.take() else {
            return;
        };
        let mut open = true;
        let mut apply = false;
        let mut skip = false;
        let title = match (d.nets, d.prompt) {
            (true, true) => "Unmatched Nets",
            (true, false) => "Match Nets",
            (false, true) => "Failed to Match Unique Identifiers",
            _ => "Edit Component Links",
        };
        let window = surface::tool(title).default_width(630.).open(&mut open);
        window.show(ctx, |ui| {
            if self.revision != Some(d.revision) {
                ui.label("Project changed. Close and compare again.");
                skip = ui.button("Close").clicked();
            } else if d.prompt {
                if d.nets {
                    ui.label(
                        "Manually match unmatched nets? No keeps separate additions and removals.",
                    );
                    if ui.button("Yes").clicked() {
                        d.prompt = false
                    }
                    skip = ui.button("No").clicked();
                } else {
                    ui.label("Cancel compares separate additions and removals.");
                    if ui.button("Automatically Match by Designator").clicked() {
                        d.auto();
                        d.prompt = false
                    }
                    if ui.button("Manual Component Links…").clicked() {
                        d.prompt = false
                    }
                    skip = ui.button("Cancel").clicked();
                }
            } else if d.confirm {
                ui.label("Remove or replace the selected PCB source links?");
                apply = ui.button("Yes").clicked();
                if ui.button("No").clicked() {
                    d.confirm = false
                }
            } else {
                d.controls(ui);
                ui.horizontal(|ui| {
                    if ui
                        .button(if d.nets { "Continue" } else { "Perform Update" })
                        .clicked()
                    {
                        d.confirm = d.original.iter().any(|(id, s)| d.pairs.get(id) != Some(s));
                        apply = !d.confirm;
                    }
                    if ui.button("Cancel").clicked() {
                        skip = true;
                    }
                });
                ui.colored_label(ui.visuals().error_fg_color, &d.error);
            }
        });
        if skip || !open {
            if d.resume && !d.nets {
                self.net_prompt()
            } else if d.nets && (!skip || !d.prompt) {
                self.eco = None
            }
            return;
        }
        if apply {
            if d.nets {
                if let (Some(p), Some(s)) = (&mut self.eco, &self.state) {
                    let matches = d.pairs.into_iter().collect::<Vec<_>>();
                    match p.match_nets(s, &matches) {
                        Ok(()) => {
                            self.eco_view = eco_dialog::Review::new(p, Some(s));
                            self.enabled = p.rows.iter().map(|r| r.id).collect();
                        }
                        Err(e) => {
                            self.eco = None;
                            self.status = e
                        }
                    }
                }
                return;
            }
            let changes = d.sides[1]
                .iter()
                .filter(|v| d.pairs.get(&v.id) != d.original.get(&v.id))
                .map(|v| (v.id, d.pairs.get(&v.id).copied()))
                .collect::<Vec<_>>();
            let status = changes
                .iter()
                .map(|(id, s)| {
                    format!(
                        "{} · Link {}",
                        d.sides[1].iter().find(|v| v.id == *id).unwrap().name,
                        if s.is_some() { "Modified" } else { "Removed" }
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            if changes.is_empty() || self.execute_result(Command::SetComponentLinks { changes }) {
                if d.resume {
                    self.compare_board(false)
                }
                if !status.is_empty() {
                    self.status = status
                }
                return;
            }
            d.error = self.status.clone();
            d.confirm = false;
        }
        self.links = Some(d);
    }
}
