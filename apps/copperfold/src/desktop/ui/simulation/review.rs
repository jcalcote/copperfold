//! Staging area for Add/Edit Model and Assign Automatically. No setup mutation
//! until every proposed mapping has passed review and source revalidation.
use super::*;
use models::Source as ModelSource;
use sim::{
    Part,
    discovery::{Entry, Index, Tier},
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Review {
    drafts: BTreeMap<String, Proposal>,
    active: Option<String>,
    browse: Option<Tier>,
    query: String,
    automatic: bool,
    applying: bool,
    pub(super) messages: bool,
    notes: Vec<String>,
}
#[derive(Default)]
struct Proposal {
    original: Option<(usize, Binding)>,
    binding: Option<Binding>,
    source: ModelSource,
    stale: bool,
    generic: models::Draft,
    status: String,
    error: String,
    reviewed_passive: bool,
}
fn empty(b: &Binding) -> bool {
    b.model == empty_diode()
}
impl Proposal {
    fn choose(&mut self, entry: &Entry, name: &str, part: &Part) {
        match entry.suggest(part) {
            Ok(m) => {
                self.binding = Some(Binding {
                    reference: name.into(),
                    positive: String::new(),
                    negative: String::new(),
                    model: Model::Spice(Box::new(m)),
                });
                self.generic = Default::default();
                self.source = ModelSource::Indexed(Box::new(entry.origin.clone()));
                self.generic.files.source = self.source.clone();
                self.error.clear();
                self.status = entry.title();
                self.stale = false;
            }
            Err(e) => self.error = format!("{e:#}"),
        }
    }
    fn present(&self, index: &Index) -> bool {
        let Some(Binding {
            model: Model::Spice(m),
            ..
        }) = &self.binding
        else {
            return true;
        };
        match &self.source {
            ModelSource::Embedded => true,
            ModelSource::Indexed(origin) => index
                .entries
                .iter()
                .any(|e| e.origin == **origin && e.asset == m.asset),
            ModelSource::Loaded(_) => self.source.check(&m.asset).is_ok(),
        }
    }
    fn validate(&self, part: &Part, targets: &sim::Targets) -> anyhow::Result<&Binding> {
        anyhow::ensure!(!self.stale, "Source changed or missing · reselect");
        if let Some(e) = self.generic.blocked() {
            anyhow::bail!("{e}")
        }
        let b = self
            .binding
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Choose a definition"))?;

        if !matches!(b.model, Model::Spice(_) | Model::Diode(_)) {
            anyhow::ensure!(self.reviewed_passive, "Review the model and mapping");
        }
        targets.check_assignment(part, b)?;
        Ok(b)
    }
    fn summary(&self, part: &Part, targets: &sim::Targets) -> String {
        if self.stale {
            return "Source changed or missing · reselect".into();
        }
        if let Some(e) = self.generic.blocked() {
            return e;
        }
        if self.binding.is_none() {
            return self.status.clone();
        }
        match self.validate(part, targets) {
            Ok(_) => "Reviewed · pending Apply".into(),
            Err(e) => format!("Pending · {e}"),
        }
    }
}
impl Review {
    pub(super) fn supersede(&mut self) {
        self.automatic = false;
        self.applying = false;
    }
    pub(super) fn pending(&self) -> bool {
        !self.drafts.is_empty()
    }
    pub(super) fn scanned(&mut self, index: &Index, parts: &Catalog, targets: &sim::Targets) {
        for (name, draft) in &mut self.drafts {
            if !draft.present(index) {
                draft.stale = true;
                if draft.generic.files.source == draft.source {
                    draft.generic.files.choices.clear();
                    draft.generic.files.stale = true;
                }
            }
            if draft.binding.is_some()
                || draft.original.is_some()
                || draft.generic.blocked().is_some()
            {
                continue;
            }
            let Some(part) = parts.get(name) else {
                continue;
            };
            let device = targets.devices.get(name).cloned().unwrap_or_default();
            let matches = index.search(&device, part);
            draft.status = match matches.winners {
                _ if index.incomplete => "Incomplete scan · choose manually".into(),
                0 if matches.rows.is_empty() => "No match".into(),
                0 => "No compatible match".into(),
                1 if !self.automatic => "Match available · choose or assign".into(),
                1 => {
                    draft.choose(matches.first().unwrap(), name, part);
                    continue;
                }
                n => format!("Tied · choose one of {n}"),
            };
        }
        self.automatic = false;
    }
    fn changes(
        &self,
        parts: &Catalog,
        targets: &sim::Targets,
        setup: &Setup,
    ) -> anyhow::Result<Vec<Binding>> {
        let mut next = setup.parts.clone();
        for (name, draft) in &self.drafts {
            let part = parts
                .get(name)
                .ok_or_else(|| anyhow::anyhow!("{name} is missing"))?;
            let b = draft
                .validate(part, targets)
                .map_err(|e| anyhow::anyhow!("{name} · {e}"))?;
            if let ModelSource::Loaded(_) = &draft.source
                && let Model::Spice(m) = &b.model
            {
                draft
                    .source
                    .check(&m.asset)
                    .map_err(|e| anyhow::anyhow!("{name} · reload the source · {e}"))?;
            }
            let row = if let Some((i, old)) = &draft.original {
                anyhow::ensure!(
                    next.get(*i) == Some(old),
                    "{name} changed · reopen the editor"
                );
                Some(*i)
            } else {
                anyhow::ensure!(
                    !next.iter().any(|x| x.reference == *name && !empty(x)),
                    "{name} already assigned"
                );
                next.iter().position(|x| x.reference == *name)
            };
            let pins = b.pins().into_iter().collect::<BTreeSet<_>>();
            anyhow::ensure!(
                !next.iter().enumerate().any(|(i, x)| Some(i) != row
                    && x.reference == *name
                    && pins == x.pins().into_iter().collect()),
                "Duplicate channel pin set on {name}"
            );
            if let Some(i) = row {
                next[i] = b.clone();
            } else {
                next.push(b.clone());
            }
        }
        anyhow::ensure!(next.len() <= 1000, "Select at most 1000 models");
        Ok(next)
    }
}

impl Dashboard {
    pub(super) fn begin_review(&mut self, name: &str) {
        if !self.review.drafts.contains_key(name) {
            if self.review.drafts.len() >= 64 {
                self.message = "Review up to 64 parts per batch".into();
                return;
            }
            let original = self
                .setup
                .parts
                .iter()
                .enumerate()
                .find(|(_, b)| b.reference == name && !empty(b))
                .map(|(i, b)| (i, b.clone()));
            let binding = original.as_ref().map(|(_, b)| b.clone());
            self.review.drafts.insert(
                name.into(),
                Proposal {
                    original,
                    binding,
                    status: "Awaiting choice".into(),
                    ..Default::default()
                },
            );
        }
        self.message = "Pending model review · Apply or Cancel before Verify or Run".into();
        self.review.active = Some(name.into());
        self.review.messages = true;
        self.review.browse = None;
        self.review.query.clear();
        self.review.notes.clear();
    }
    fn apply_review(&mut self) {
        match self.review.changes(&self.parts, &self.targets, &self.setup) {
            Ok(next) => {
                self.fields
                    .models
                    .retain(|i, _| self.setup.parts.get(*i) == next.get(*i));
                self.setup.parts = next;
                self.invalidate();
                self.message = "Assignments applied · verify before running".into();
                self.review = Default::default();
            }
            Err(e) => {
                self.review.applying = false;
                self.message = e.to_string();
            }
        }
    }
    pub(in super::super) fn model_messages(&mut self, ui: &mut egui::Ui) {
        if !self.review.notes.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("model messages")
                .max_height(74.)
                .show(ui, |ui| {
                    for msg in &self.review.notes {
                        ui.label(msg);
                    }
                });
            ui.separator();
        }
    }
    pub(super) fn verification(&mut self, ui: &mut egui::Ui) {
        self.library.activate(ui);
        if self.review.applying && self.library.ready {
            self.apply_review();
        }
        if !self.library.busy() && !self.library.ready {
            self.review.applying = false;
            self.review.automatic = false;
        }
        egui::CollapsingHeader::new("1. Verification")
            .default_open(true)
            .open(std::mem::take(&mut self.reveal_review).then_some(true))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("Simulation Models");
                    if self.review.pending()
                        || self.setup.parts.iter().any(|b| {
                            self.parts
                                .get(&b.reference)
                                .is_none_or(|p| self.targets.check_assignment(p, b).is_err())
                        })
                    {
                        ui.colored_label(Color32::ORANGE, "! Needs review");
                    } else {
                        ui.weak(format!(
                            "{} assigned · verify setup",
                            self.setup.parts.len()
                        ));
                    }
                });
                self.library.status(ui);
                if self.review.applying {
                    ui.label("Rechecking sources before Apply…");
                    return;
                }
                let missing_fits = self
                    .setup
                    .parts
                    .iter()
                    .filter(|b| {
                        empty(b)
                            && !self.review.drafts.contains_key(&b.reference)
                            && self.parts.contains_key(&b.reference)
                            && !self
                                .setup
                                .parts
                                .iter()
                                .any(|other| other.reference == b.reference && !empty(other))
                    })
                    .map(|b| b.reference.clone())
                    .collect::<BTreeSet<_>>();
                let missing = self
                    .review
                    .drafts
                    .values()
                    .filter(|d| d.original.is_none())
                    .count()
                    + missing_fits.len();
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!("Components without Models ({missing})"));
                    if ui
                        .add_enabled(
                            missing > 0 && !self.library.busy(),
                            egui::Link::new("Assign Automatically"),
                        )
                        .clicked()
                    {
                        if self.review.drafts.len() + missing_fits.len() > 64 {
                            self.message = "Review up to 64 parts per batch".into();
                            return;
                        }
                        for name in &missing_fits {
                            self.begin_review(name);
                        }
                        self.review.automatic = true;
                        self.library.refresh();
                        ui.ctx().request_repaint();
                    }
                });
                let mut focus = None;
                let mut remove = None;
                for (name, draft) in &self.review.drafts {
                    let Some(part) = self.parts.get(name) else {
                        continue;
                    };
                    ui.horizontal_wrapped(|ui| {
                        let mut keep = true;
                        if ui
                            .checkbox(&mut keep, "")
                            .on_hover_text("Deselect this draft")
                            .changed()
                        {
                            remove = Some(name.clone());
                        }
                        if ui
                            .selectable_label(
                                self.review.active.as_ref() == Some(name),
                                format!("{name}  {}", part.value),
                            )
                            .clicked()
                        {
                            focus = Some(name.clone());
                        }
                        if ui
                            .link(if draft.binding.is_some() {
                                "Edit Model"
                            } else {
                                "+ Add Model"
                            })
                            .clicked()
                        {
                            focus = Some(name.clone());
                        }
                    });
                    ui.colored_label(
                        Color32::ORANGE,
                        format!("! {}", draft.summary(part, &self.targets)),
                    );
                }
                if let Some(name) = remove {
                    self.review.drafts.remove(&name);
                    if self.review.active.as_ref() == Some(&name) {
                        self.review.active = self.review.drafts.keys().next().cloned();
                        self.review.notes.clear();
                    }
                    if !self.review.pending() {
                        self.message = "Drafts discarded".into();
                        self.review = Default::default();
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label("Scope");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Reference or value")
                            .desired_width(134.),
                    );
                    if ui.small_button("Clear").clicked() {
                        self.search.clear();
                    }
                });
                let q = self.search.trim().to_lowercase();
                let mut include = None;
                egui::ScrollArea::vertical()
                    .id_salt("scope")
                    .max_height(104.)
                    .show(ui, |ui| {
                        for (name, part) in &self.parts {
                            if self.review.drafts.contains_key(name)
                                || (!name.to_lowercase().contains(&q)
                                    && !part.value.to_lowercase().contains(&q))
                            {
                                continue;
                            }
                            let assigned = self.setup.parts.iter().find(|b| b.reference == *name);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(format!("{name}  {}", part.value));
                                if assigned.is_none_or(empty) {
                                    ui.weak(if assigned.is_some() {
                                        "Missing"
                                    } else {
                                        "Excluded"
                                    });
                                    if ui.link("Include").clicked() {
                                        include = Some(name.clone());
                                    }
                                    if ui.link("+ Add Model").clicked() {
                                        focus = Some(name.clone());
                                    }
                                } else if ui.link("Edit Model").clicked() {
                                    focus = Some(name.clone());
                                }
                            });
                        }
                    });
                if let Some(name) = include {
                    self.begin_review(&name);
                    self.review.active = None;
                    self.review.messages = false;
                }
                if let Some(name) = focus {
                    self.begin_review(&name);
                }
                if self.review.pending() {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                !self.library.busy(),
                                egui::Button::new("Apply reviewed models"),
                            )
                            .clicked()
                        {
                            match self.review.changes(&self.parts, &self.targets, &self.setup) {
                                Err(e) => self.message = e.to_string(),
                                Ok(_)
                                    if self
                                        .review
                                        .drafts
                                        .values()
                                        .any(|d| matches!(d.source, ModelSource::Indexed(_))) =>
                                {
                                    self.review.applying = true;
                                    self.library.refresh();
                                    ui.ctx().request_repaint();
                                }
                                Ok(_) => self.apply_review(),
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.review = Default::default();
                            self.message = "Drafts discarded".into();
                        }
                    });
                    if let Some(name) = self.review.active.clone() {
                        self.candidate_editor(ui, &name);
                    }
                    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                        self.review = Default::default();
                        self.message = "Drafts discarded".into();
                    }
                }
            });
    }
    fn candidate_editor(&mut self, ui: &mut egui::Ui, name: &str) {
        let Some(part) = self.parts.get(name) else {
            return;
        };
        let Some(d) = self.review.drafts.get_mut(name) else {
            return;
        };
        let index = &self.library.index;
        let device = self.targets.devices.get(name).cloned().unwrap_or_default();
        let matches = index.search(&device, part);
        let mut notes = vec![format!(
            "Simulation Models · {name} · {}",
            d.summary(part, &self.targets)
        )];
        ui.separator();
        ui.strong(format!("Sim Model · {name}"));
        ui.horizontal_wrapped(|ui| {
            ui.label("Source");
            ui.selectable_value(&mut self.review.browse, None, "Matches");
            for tier in Tier::ALL {
                ui.selectable_value(&mut self.review.browse, Some(tier), tier.label());
            }
        });
        if self.review.browse.is_some() {
            ui.add(
                egui::TextEdit::singleline(&mut self.review.query)
                    .hint_text("Browse by definition or file")
                    .desired_width(158.),
            );
        }
        if self.library.ready {
            egui::ScrollArea::vertical()
                .id_salt("candidates")
                .max_height(154.)
                .show(ui, |ui| {
                    if let Some(tier) = self.review.browse {
                        let q = self.review.query.trim().to_lowercase();
                        let mut count = 0;
                        for e in &index.entries {
                            if e.origin.tier != tier || !e.title().to_lowercase().contains(&q) {
                                continue;
                            }
                            count += 1;
                            candidate(ui, d, e, "Manual override", name, part);
                        }
                        if count == 0 {
                            ui.weak("No definitions in this source");
                        }
                    } else {
                        if matches.rows.is_empty() {
                            ui.weak("No match · browse another source or load a file");
                        }
                        for row in matches.rows {
                            for e in std::iter::once(row.entry).chain(row.aliases) {
                                let reason = if std::ptr::eq(e, row.entry) {
                                    row.reason
                                } else {
                                    "Duplicate · same bytes and hints"
                                };
                                notes.push(format!(
                                    "{name} · {} · {} · {}",
                                    e.title(),
                                    reason,
                                    if row.eligible {
                                        "Candidate"
                                    } else {
                                        "Incompatible connected pins"
                                    }
                                ));
                                candidate(ui, d, e, reason, name, part);
                            }
                        }
                    }
                });
        }
        notes.extend(index.diagnostics.iter().map(|n| format!("{name} · {n}")));
        self.review.notes = notes;
        if d.original.is_some() {
            ui.weak("Editing an experiment copy · Cancel keeps the current assignment");
        }
        if let ModelSource::Indexed(o) = &d.source {
            ui.label(format!("{} · {}", o.tier.label(), o.label));
        }
        let mut b = d.binding.take().unwrap_or_else(|| Binding {
            reference: name.into(),
            positive: part.pins.keys().next().cloned().unwrap_or_default(),
            negative: part.pins.keys().nth(1).cloned().unwrap_or_default(),
            model: empty_diode(),
        });
        let before = b.clone();
        ui.push_id(name, |ui| {
            let assets = self.targets.models.get(name).map_or(&[][..], AsRef::as_ref);
            if let Some(source) =
                models::editor(ui, &mut b, part, assets, &mut d.error, &mut d.generic)
            {
                d.source = source;
                d.stale = false;
                d.error.clear();
            }
            if let Model::Diode(f) = &mut b.model
                && d.original.is_some()
            {
                fit_ui(ui, f);
            }
            if !matches!(b.model, Model::Spice(_)) && d.original.is_some() {
                let keys = part.pins.keys().cloned().collect();
                ui.horizontal_wrapped(|ui| {
                    ui.label("+");
                    choose(ui, "p", &mut b.positive, &keys);
                    ui.label("−");
                    choose(ui, "n", &mut b.negative, &keys);
                });
                if b.positive != before.positive || b.negative != before.negative {
                    d.reviewed_passive = false;
                    if let Model::Diode(f) = &mut b.model {
                        f.reviewed = false;
                    }
                }
                if !matches!(b.model, Model::Diode(_)) {
                    ui.checkbox(&mut d.reviewed_passive, "Reviewed model and mapping");
                }
            }
        });
        if !empty(&b) {
            d.binding = Some(b);
        }
        if !d.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &d.error);
        }
        if let Err(e) = d.validate(part, &self.targets) {
            ui.colored_label(Color32::ORANGE, format!("{name} · {e}"));
        }
    }
}
fn candidate(
    ui: &mut egui::Ui,
    d: &mut Proposal,
    e: &Entry,
    reason: &str,
    name: &str,
    part: &Part,
) {
    let active = matches!(&d.source,ModelSource::Indexed(o) if **o==e.origin)
        && matches!(&d.binding,Some(Binding{model:Model::Spice(m),..}) if m.asset==e.asset);
    let status = if e.compatible(part) {
        reason.to_owned()
    } else {
        format!(
            "Incompatible · needs {} distinct connected pins on different nets",
            e.required
        )
    };
    if ui
        .selectable_label(active, format!("{} · {status}", e.title()))
        .on_hover_text("Select to inspect source and repair the pin map")
        .clicked()
    {
        d.choose(e, name, part);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::discovery::{Libraries, Scan};
    use std::fs;

    fn approve(review: &mut Review, name: &str) {
        let Model::Spice(m) = &mut review
            .drafts
            .get_mut(name)
            .unwrap()
            .binding
            .as_mut()
            .unwrap()
            .model
        else {
            panic!()
        };
        m.reviewed = true;
    }
    fn part(value: &str, keys: [&str; 2]) -> Part {
        Part {
            value: value.into(),
            pins: [(keys[0].into(), "V".into()), (keys[1].into(), "0".into())].into(),
        }
    }
    fn scan(lib: &Libraries) -> Index {
        Scan::default().run(lib, Index::default()).unwrap()
    }
    #[test]
    fn atomic_partial_cancel_correct_relocate() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("devices.lib");
        fs::write(&path, ".model GOOD D\n.model PARTIAL D").unwrap();
        let libs = Libraries {
            installed: vec![path.clone()],
            ..Default::default()
        };
        let index = scan(&libs);
        let mut d = Dashboard::default();
        d.parts.insert("D1".into(), part("GOOD", ["1", "2"]));
        d.parts.insert("D2".into(), part("PARTIAL", ["1", "3"]));
        let mut sibling =
            sim::spice::Assignment::suggest(index.entries[0].asset.clone(), &d.parts["D1"])
                .unwrap();
        sibling.reviewed = true;
        for pins in [["1", "2"], ["3", "4"]] {
            sibling.pins = pins.map(String::from).into();
            d.setup.parts.push(Binding {
                reference: "D3".into(),
                model: Model::Spice(Box::new(sibling.clone())),
                positive: String::new(),
                negative: String::new(),
            });
        }
        let saved = d.setup.clone();
        d.plot = Some(Plot {
            axis: vec![1.],
            traces: vec![],
            analysis: Analysis::OperatingPoint,
            more: vec![],
            varied: Default::default(),
            readings: vec![],
            comparisons: vec![],
        });
        let start = |d: &mut Dashboard| {
            d.begin_review("D1");
            d.begin_review("D2");
            d.review.automatic = true;
            d.review.scanned(&index, &d.parts, &d.targets);
            assert!(
                d.review.drafts["D2"]
                    .summary(&d.parts["D2"], &d.targets)
                    .contains("Partly assigned")
            );
            approve(&mut d.review, "D1");
            d.apply_review();
            assert_eq!(d.setup, saved);
            assert!(d.plot.is_some());
        };
        start(&mut d);
        d.review.drafts.remove("D2");
        assert!(d.review.changes(&d.parts, &d.targets, &d.setup).is_ok());
        d.review = Review::default();
        assert_eq!(d.setup, saved);
        assert_eq!(d.plot.as_ref().unwrap().axis, [1.]);
        start(&mut d);
        let Model::Spice(m) = &mut d
            .review
            .drafts
            .get_mut("D2")
            .unwrap()
            .binding
            .as_mut()
            .unwrap()
            .model
        else {
            panic!()
        };
        m.pins[1] = "3".into();
        d.apply_review();
        assert_eq!(d.setup, saved);
        approve(&mut d.review, "D2");
        d.apply_review();
        assert!(!d.review.pending() && d.plot.is_none());
        assert_eq!(d.setup.parts[..2], saved.parts);
        assert_eq!(d.setup.parts.len(), 4);
        let setup = root.path().join("run.cfsim");
        sim::save(&setup, &d.setup).unwrap();
        fs::remove_file(path).unwrap();
        let moved = root.path().join("moved.cfsim");
        fs::rename(setup, &moved).unwrap();
        assert_eq!(sim::load(&moved).unwrap(), d.setup);
    }
    #[test]
    fn override_survives_refresh_until_source_changes() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("local");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("a.lib"), ".model DEV D").unwrap();
        let path = root.path().join("b.lib");
        fs::write(&path, ".model DEV D(IS=1e-13)").unwrap();
        let libs = Libraries {
            folder: Some(folder),
            installed: vec![path.clone()],
            show: true,
        };
        let mut d = Dashboard::default();
        d.parts.insert("D1".into(), part("DEV", ["1", "2"]));
        d.begin_review("D1");
        let index = scan(&libs);
        let installed = &index.entries[1];
        d.review
            .drafts
            .get_mut("D1")
            .unwrap()
            .choose(installed, "D1", &d.parts["D1"]);
        approve(&mut d.review, "D1");
        d.review.automatic = true;
        d.review.scanned(&scan(&libs), &d.parts, &d.targets);
        assert!(d.review.changes(&d.parts, &d.targets, &d.setup).is_ok());
        assert_eq!(
            d.review.drafts["D1"].source,
            ModelSource::Indexed(Box::new(installed.origin.clone()))
        );
        fs::write(path, ".model DEV D(IS=1e-11)").unwrap();
        d.review.scanned(&scan(&libs), &d.parts, &d.targets);
        d.apply_review();
        assert!(d.review.drafts["D1"].stale && d.setup.parts.is_empty());
    }

    #[test]
    fn refresh_replaces_no_match_and_invalidates_all_siblings() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("source.lib");
        let libs = Libraries {
            folder: Some(root.path().into()),
            ..Default::default()
        };
        let mut d = Dashboard::default();
        d.parts.insert("D1".into(), part("SMAJ15A", ["1", "2"]));
        d.begin_review("D1");
        d.review.automatic = true;
        d.review.scanned(&scan(&libs), &d.parts, &d.targets);
        assert_eq!(d.review.drafts["D1"].status, "No match");
        fs::write(&path, ".model SMAJ15A D\n.model EXTRA D").unwrap();
        let index = scan(&libs);
        d.review.scanned(&index, &d.parts, &d.targets);
        assert!(d.review.drafts["D1"].status.contains("Match available"));
        assert!(d.review.drafts["D1"].binding.is_none());
        d.review.automatic = true;
        d.review.scanned(&index, &d.parts, &d.targets);
        let draft = d.review.drafts.get_mut("D1").unwrap();
        draft
            .generic
            .files
            .populate(draft.binding.as_ref().unwrap());
        assert_eq!(draft.generic.files.choices.len(), 2);
        fs::write(&path, ".model SMAJ15A D").unwrap();
        d.review.scanned(&scan(&libs), &d.parts, &d.targets);
        let draft = d.review.drafts.get_mut("D1").unwrap();
        draft
            .generic
            .files
            .populate(draft.binding.as_ref().unwrap());
        assert!(draft.stale && draft.generic.files.choices.is_empty());
        approve(&mut d.review, "D1");
        d.apply_review();
        assert!(d.setup.parts.is_empty());
    }
}
