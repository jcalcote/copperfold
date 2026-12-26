mod controls;
use controls::*;
// Staging area for Add/Edit Model and Assign Automatically. No setup mutation
// until every proposed mapping has passed review and source revalidation.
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
    parked: BTreeMap<(String, Slot), Proposal>,
    active: Option<String>,
    browse: Option<Tier>,
    query: String,
    automatic: bool,
    applying: bool,
    pub(super) messages: bool,
    notes: Vec<String>,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
enum Slot {
    Row(usize),
    Unit(u16),
}
#[derive(Default)]
struct Proposal {
    unit: u16,
    package: bool,
    excluded: bool,
    stale_link: String,
    property: bool,
    show_parameters: bool,
    filter: usize,
    start: Option<Binding>,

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
    fn slot(&self) -> Slot {
        self.original
            .as_ref()
            .map_or(Slot::Unit(self.unit), |(i, _)| Slot::Row(*i))
    }
    fn changed(&self) -> bool {
        self.binding != self.start
            || self.generic.blocked().is_some()
            || self.reviewed_passive
            || self.stale
    }
    fn attributes(&mut self, multipart: bool) {
        if let Some(b) = &mut self.binding {
            b.instance.package = self.package;
            b.instance.unit = (multipart && !self.package).then_some(self.unit);
            b.instance.excluded = self.excluded;
        }
    }
    fn choose(&mut self, entry: &Entry, name: &str, part: &Part) {
        match entry.suggest(part) {
            Ok(m) => {
                let mut next = Binding {
                    instance: Default::default(),
                    reference: name.into(),
                    positive: String::new(),
                    negative: String::new(),
                    model: Model::Spice(Box::new(m)),
                };
                if let Some(old) = &self.binding {
                    migrate(old, &mut next);
                }
                self.property = false;
                self.binding = Some(next);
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
        // Do not silently refresh a pending physical proposal when Edit
        // Model drops its link for editing. Require a fresh handoff instead.
        if let Some((_, old)) = &self.original
            && matches!(&old.model, Model::Spice(m) if !m.reviewed)
            && let Err(e) = targets.check_link(old)
        {
            anyhow::bail!("{e} · discard this pending model and request a new assignment")
        }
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
        for (name, draft) in self
            .drafts
            .iter_mut()
            .chain(self.parked.iter_mut().map(|((n, _), d)| (n, d)))
        {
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
            if targets.has_source_model(name) && !targets.models.contains_key(name) {
                draft.status = "Imported simulation is unbound · choose manually".into();
                continue;
            }
            let device = targets.devices.get(name).cloned().unwrap_or_default();
            let matches = index.search(&device, part);
            draft.status = match matches.winners {
                _ if index.incomplete => "Incomplete scan · choose manually".into(),
                0 if matches.rows.is_empty() => "No match".into(),
                0 => "No compatible match".into(),
                1 if !self.automatic => "Match available · choose or assign".into(),
                1 => {
                    draft.choose(matches.first().unwrap(), name, part);
                    draft.attributes(targets.packages.get(name).is_some_and(|p| p.count > 1));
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
        for (name, active) in &self.drafts {
            let part = parts
                .get(name)
                .ok_or_else(|| anyhow::anyhow!("{name} is missing"))?;
            let others = self
                .parked
                .iter()
                .filter(|((n, _), _)| n == name)
                .map(|(_, d)| d);
            let include = active.changed() || others.clone().next().is_none();
            for draft in others.chain(include.then_some(active)) {
                let mut b = draft
                    .validate(part, targets)
                    .map_err(|e| anyhow::anyhow!("{name} part {} · {e:#}", draft.unit))?
                    .clone();
                if let Model::Spice(m) = &b.model {
                    draft
                        .source
                        .check(&m.asset)
                        .map_err(|e| anyhow::anyhow!("{name} · reload the source · {e}"))?;
                }
                targets.track(&mut b);
                if let Some((i, old)) = &draft.original {
                    anyhow::ensure!(
                        next.get(*i) == Some(old),
                        "{name} changed · reopen the editor"
                    );
                    next[*i] = b;
                } else if let Some(i) = next.iter().position(|x| x.reference == *name && empty(x)) {
                    next[i] = b;
                } else {
                    anyhow::ensure!(
                        b.instance.unit.is_some() || !next.iter().any(|x| x.reference == *name),
                        "{name} already assigned"
                    );
                    next.push(b);
                }
            }
            sim::check_channels(
                &next
                    .iter()
                    .filter(|b| b.reference == *name)
                    .cloned()
                    .collect::<Vec<_>>(),
            )?;
        }
        anyhow::ensure!(next.len() <= 1000, "Select at most 1000 models");
        Ok(next)
    }
}

impl Dashboard {
    pub(super) fn begin_review(&mut self, name: &str) {
        self.edit_row(name, None, None);
    }
    pub(super) fn edit_row(&mut self, name: &str, unit: Option<u16>, row: Option<usize>) {
        if !self.review.drafts.contains_key(name) && self.review.drafts.len() >= 64 {
            self.message = "Review up to 64 parts per batch".into();
            return;
        }
        if !self.review.drafts.contains_key(name) || unit.is_some() || row.is_some() {
            let pkg = self.targets.packages.get(name);
            let original = self
                .setup
                .parts
                .iter()
                .enumerate()
                .find(|(i, b)| {
                    b.reference == name
                        && !empty(b)
                        && row.is_none_or(|r| r == *i)
                        && unit.is_none_or(|n| {
                            b.instance.package
                                || pkg.is_some_and(|p| p.suggested_unit(b) == Some(n))
                        })
                })
                .map(|(i, b)| (i, b.clone()));
            let mut binding = original.as_ref().map(|(_, b)| b.clone());
            let number = unit
                .or_else(|| pkg?.suggested_unit(binding.as_ref()?))
                .or_else(|| pkg?.sections.keys().next().copied())
                .unwrap_or(1);
            let mut stale_link = String::new();
            if let Some(b) = &mut binding {
                if let Err(err) = self.targets.check_link(b) {
                    stale_link = err.to_string();
                }
                if b.instance.link.is_none() || !stale_link.is_empty() {
                    unreview(b);
                }
                b.instance.link = None;
            }
            let mut proposal = Proposal {
                unit: number,
                package: binding.as_ref().is_some_and(|b| b.instance.package),
                excluded: binding.as_ref().is_some_and(|b| b.instance.excluded),
                original,
                binding,
                stale_link,
                status: "Awaiting choice".into(),
                ..Default::default()
            };
            proposal.attributes(pkg.is_some_and(|p| p.count > 1));
            proposal.start = proposal.binding.clone();
            let key = (name.to_owned(), proposal.slot());
            if let Some(old) = self.review.drafts.remove(name)
                && (old.changed() || old.slot() == key.1)
            {
                self.review.parked.insert((name.into(), old.slot()), old);
            }
            let mut selected = self.review.parked.remove(&key).unwrap_or(proposal);
            if selected.package {
                selected.unit = number;
            }
            self.review.drafts.insert(name.into(), selected);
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
                for pin in self.setup.currents.clone() {
                    if self.review.drafts.contains_key(&pin.reference)
                        && !self.setup.probe_links.contains_key(&pin.label())
                    {
                        self.targets.track_probe(&mut self.setup, &pin);
                    }
                }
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
        if !self.circuit.details.is_empty() && !self.circuit.stale && !self.review.pending() {
            egui::ScrollArea::vertical()
                .id_salt("verification messages")
                .max_height(145.)
                .show(ui, |ui| {
                    ui.strong("Simulation Verification");
                    for msg in &self.circuit.details {
                        ui.label(msg);
                    }
                });
            ui.separator();
        }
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
                self.verification_status(ui);
                if self.setup.parts.iter().any(|b| b.instance.link.is_none()) {
                    ui.weak("Untracked assignments · review to confirm physical identity");
                }
                for b in &self.setup.parts {
                    if self.targets.circuit.skipped.contains(&b.reference) {
                        continue;
                    }
                    if let Err(e) = self.targets.check_link(b) {
                        ui.colored_label(Color32::ORANGE, e.to_string());
                    }
                }
                self.library.status(ui);
                if self.review.applying {
                    ui.label("Rechecking sources before Apply…");
                    return;
                }
                let mut missing_fits = self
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
                missing_fits.extend(
                    self.parts
                        .keys()
                        .filter(|name| {
                            !self.review.drafts.contains_key(*name)
                                && !self.setup.parts.iter().any(|b| &b.reference == *name)
                        })
                        .cloned(),
                );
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
                        ui.weak(format!(
                            "{name} · draft outside scope · restore circuit to review"
                        ));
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
                    self.review.parked.retain(|(n, _), _| n != &name);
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
                                        .chain(self.review.parked.values())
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
        let package = self.targets.packages.get(name);
        let multipart = package.is_some_and(|p| p.count > 1);
        let count = package.map_or(1, |p| p.count);
        let mut unit = d.unit;
        let mut switch = None;
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Part {unit}/{count}"));
            if ui
                .add_enabled(unit > 1, egui::Button::new("‹"))
                .on_hover_text("Previous part")
                .clicked()
            {
                unit -= 1;
            }
            if ui
                .add_enabled(unit < count, egui::Button::new("›"))
                .on_hover_text("Next part")
                .clicked()
            {
                unit += 1;
            }
            if let Some(s) = package.and_then(|p| p.sections.get(&unit)) {
                ui.label(format!("{name}{} · {}", s.label(), s.sheet));
            } else {
                ui.weak("Unplaced");
            }
        });
        let mut rows = self
            .setup
            .parts
            .iter()
            .enumerate()
            .filter(|(_, b)| b.reference == name && !empty(b))
            .peekable();
        if rows.clone().count() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.label("Channels");
                for (n, (i, b)) in rows.by_ref().enumerate() {
                    let label = package
                        .and_then(|p| p.suggested_unit(b))
                        .filter(|_| multipart)
                        .map_or_else(|| format!("{}", n + 1), |n| format!("Part {n}"));
                    if ui
                        .selectable_label(
                            d.slot() == Slot::Row(i),
                            format!("{label} ({})", b.pins().join(", ")),
                        )
                        .clicked()
                    {
                        switch = Some(i);
                    }
                }
            });
        }
        if d.package && switch.is_none() {
            d.unit = unit;
        }
        if unit != d.unit || switch.is_some() {
            self.edit_row(name, switch.is_none().then_some(unit), switch);
            return;
        }
        for ((n, _), other) in &self.review.parked {
            if n == name {
                ui.label(format!(
                    "Part {} · {}",
                    other.unit,
                    other.summary(part, &self.targets)
                ));
            }
        }
        if !d.stale_link.is_empty() {
            ui.colored_label(Color32::ORANGE, &d.stale_link);
        }
        if let Some(pkg) = package {
            if multipart {
                if d.original
                    .as_ref()
                    .is_some_and(|(_, b)| !b.instance.package && b.instance.unit.is_none())
                {
                    ui.label(
                        "Legacy channel · review every channel before applying part assignments",
                    );
                    if !d.package {
                        let old = d.unit;
                        egui::ComboBox::from_label("Assign channel to")
                            .selected_text(format!("Part {}", d.unit))
                            .show_ui(ui, |ui| {
                                for (&number, s) in &pkg.sections {
                                    ui.selectable_value(
                                        &mut d.unit,
                                        number,
                                        format!("Part {number} · {name}{}", s.label()),
                                    );
                                }
                            });
                        if d.unit != old {
                            if let Some(b) = &mut d.binding {
                                unreview(b);
                            }
                            d.reviewed_passive = false;
                        }
                    }
                }
                if ui
                    .checkbox(&mut d.package, "One model for the entire package")
                    .changed()
                {
                    d.excluded = false;
                    d.reviewed_passive = false;
                    if let Some(b) = &mut d.binding {
                        unreview(b);
                    }
                }
                if d.package {
                    ui.weak("All parts share this model. Partial exclusion and other channels are unavailable.");
                }
            }
            let placed = pkg.sections.contains_key(&d.unit);
            ui.add_enabled(
                multipart && placed && !d.package && d.binding.is_some(),
                egui::Checkbox::new(&mut d.excluded, "Exclude part from simulation"),
            );
            if d.excluded {
                ui.strong("Excluded · mapping retained");
            }
            if !placed && !d.package {
                ui.label("This part is unplaced. Choose a placed part to assign a model.");
                return;
            }
            if multipart && !d.package && d.binding.is_none() {
                for other in self.setup.parts.iter().filter(|b| b.reference == name) {
                    let Some(from) = pkg.suggested_unit(other) else {
                        continue;
                    };
                    if from != unit
                        && matches!(other.model, Model::Spice(_))
                        && ui.button(format!("Reuse model from Part {from}")).clicked()
                    {
                        d.reuse(pkg, from, other);
                    }
                }
                for ((n, slot), other) in &self.review.parked {
                    if n == name
                        && matches!(slot, Slot::Unit(_))
                        && let Some(b) = &other.binding
                        && matches!(b.model, Model::Spice(_))
                        && ui
                            .button(format!("Reuse draft from Part {}", other.unit))
                            .clicked()
                    {
                        d.reuse(pkg, other.unit, b);
                        d.source = other.source.clone();
                        d.generic.files.source = d.source.clone();
                        d.stale = other.stale;
                    }
                }
            }
        }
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
            instance: Default::default(),
            reference: name.into(),
            positive: part.pins.keys().next().cloned().unwrap_or_default(),
            negative: part.pins.keys().nth(1).cloned().unwrap_or_default(),
            model: empty_diode(),
        });
        let before = b.clone();
        ui.push_id((name, d.slot()), |ui| {
            let assets = self.targets.models.get(name).map_or(&[][..], AsRef::as_ref);
            if let Some(source) =
                models::editor(ui, &mut b, part, assets, &mut d.error, &mut d.generic)
            {
                migrate(&before, &mut b);
                d.property = false;
                d.source = source;
                d.stale = false;
                d.error.clear();
            }
            if let Model::Diode(f) = &mut b.model
                && d.original.is_some()
            {
                fit_ui(ui, f);
                if let Ok(asset) = sim::spice::fitted_diode(f)
                    && ui.button("Use estimated SPICE model").clicked()
                {
                    b.model = Model::Spice(Box::new(sim::spice::Assignment {
                        asset,
                        pins: vec![b.positive.clone(), b.negative.clone()],
                        reviewed: false,
                    }));
                    d.generic = Default::default();
                    d.source = ModelSource::Embedded;
                    d.property = false;
                }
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
        if let Some(pkg) = package
            && multipart
            && !empty(&b)
            && !d.package
        {
            let external = pkg.external_signals(d.unit, &b);
            b.instance.common.retain(|p| external.contains(p));
            for p in external {
                let mut common = b.instance.common.contains(&p);
                if ui
                    .checkbox(
                        &mut common,
                        format!("Use pin {p} from another part as a common terminal"),
                    )
                    .changed()
                {
                    if common {
                        b.instance.common.insert(p);
                    } else {
                        b.instance.common.remove(&p);
                    }
                    unreview(&mut b);
                    d.reviewed_passive = false;
                }
            }
        } else {
            b.instance.common.clear();
        }
        if let Model::Spice(m) = &mut b.model {
            if let Some((_, old)) = &d.original
                && let Model::Spice(a) = &old.model
                && (a.asset != m.asset)
            {
                comparison(ui, old, &b);
            }
            if let Model::Spice(m) = &mut b.model {
                ui.push_id(
                    (
                        name,
                        d.unit,
                        d.slot(),
                        m.asset.sha256.clone(),
                        m.asset.definition.clone(),
                    ),
                    |ui| {
                        parameters(
                            ui,
                            m,
                            &mut b.instance.parameters,
                            &mut d.show_parameters,
                            &mut d.filter,
                        )
                    },
                );
            }
        }
        if let Some(s) = package.and_then(|p| p.sections.get(&d.unit)) {
            symbol_map(ui, s, part, &b);
        }
        if !empty(&b) {
            d.binding = Some(b);
            d.attributes(multipart);
        }
        if !d.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &d.error);
        }
        if let Err(e) = d.validate(part, &self.targets) {
            ui.colored_label(Color32::ORANGE, format!("{name} · {e:#}"));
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
                instance: Default::default(),
                reference: "D3".into(),
                model: Model::Spice(Box::new(sibling.clone())),
                positive: String::new(),
                negative: String::new(),
            });
        }
        let saved = d.setup.clone();
        d.plot = Some(Plot {
            operating: None,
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

    #[test]
    fn s11_edit_model_rechecks_pending_physical_link() -> anyhow::Result<()> {
        let mut project = eda_engine::fixture::power_io();
        let (parts, targets) = sim::schematic_targets(&project);
        let asset = sim::spice::discover("d.lib", ".model DTEST D(IS=1p N=1.8)")?.remove(0);
        let mut b = Binding {
            reference: "D2".into(),
            positive: String::new(),
            negative: String::new(),
            instance: Default::default(),
            model: Model::Spice(Box::new(sim::spice::Assignment {
                asset,
                pins: vec!["2".into(), "1".into()],
                reviewed: false,
            })),
        };
        targets.track(&mut b);
        let mut d = Dashboard {
            parts,
            targets,
            ..Default::default()
        };
        d.setup.parts.push(b);
        d.begin_review("D2");
        approve(&mut d.review, "D2");
        let approved = d.review.changes(&d.parts, &d.targets, &d.setup)?;
        d.targets.check_link(&approved[0])?;
        project
            .schematic
            .components
            .iter_mut()
            .find(|c| c.designator == "D2")
            .unwrap()
            .id = eda_model::Id::new_v4();
        let (parts, targets) = sim::schematic_targets(&project);
        assert!(d.review.changes(&parts, &targets, &d.setup).is_err());
        Ok(())
    }

    #[test]
    fn require_all_legacy_channel_scopes_before_apply() {
        let mut d = Dashboard::default();
        let part = Part {
            value: "1k".into(),
            pins: [
                ("1".into(), "A".into()),
                ("2".into(), "B".into()),
                ("7".into(), "GND".into()),
            ]
            .into(),
        };
        for pin in ["1", "2"] {
            d.setup.parts.push(Binding {
                reference: "U1".into(),
                positive: pin.into(),
                negative: "7".into(),
                model: Model::Resistor,
                instance: Default::default(),
            });
        }
        d.parts.insert("U1".into(), part);
        let original = d.setup.clone();
        for row in [0, 1] {
            d.edit_row("U1", None, Some(row));
            let draft = d.review.drafts.get_mut("U1").unwrap();
            draft.unit = 1 + row as u16;
            draft.attributes(true);
            draft.reviewed_passive = true;
            d.apply_review();
            if row == 0 {
                assert_eq!(d.setup, original);
                assert!(d.message.contains("unscoped"), "{}", d.message);
            }
        }
        assert!(!d.review.pending(), "{}", d.message);
        assert_eq!(d.setup.parts[0].instance.unit, Some(1));
        assert_eq!(d.setup.parts[1].instance.unit, Some(2));
    }

    #[test]
    fn reorder_terminals_preserve_settings_and_target_only_one_channel() {
        use sim::spice::{Assignment, Setting, discover};
        let asset = discover("initial.lib", ".subckt PAIR A B R=1k\nR1 A B {R}\n.ends")
            .unwrap()
            .remove(0);
        let mut d = Dashboard::default();
        d.parts.insert(
            "U1".into(),
            Part {
                value: "test".into(),
                pins: [
                    ("1".into(), "P".into()),
                    ("2".into(), "G".into()),
                    ("3".into(), "Q".into()),
                ]
                .into(),
            },
        );
        for signal in ["1", "3"] {
            d.setup.parts.push(Binding {
                reference: "U1".into(),
                positive: String::new(),
                negative: String::new(),
                instance: sim::Instance {
                    parameters: vec![Setting {
                        name: "R".into(),
                        value: "3k".into(),
                        show: true,
                    }],
                    ..Default::default()
                },
                model: Model::Spice(Box::new(Assignment {
                    asset: asset.clone(),
                    pins: vec![signal.into(), "2".into()],
                    reviewed: true,
                })),
            });
        }
        let original = d.setup.clone();
        d.edit_row("U1", None, Some(1));
        let proposal = d.review.drafts.get_mut("U1").unwrap();
        let b = proposal.binding.as_mut().unwrap();
        let before = b.clone();
        let Model::Spice(m) = &mut b.model else {
            panic!()
        };
        m.asset = discover(
            "revision.lib",
            ".subckt PAIR B A TOP=1k\nR1 A B {TOP}\n.ends",
        )
        .unwrap()
        .remove(0);
        migrate(&before, b);
        assert_eq!(b.pins(), ["2", "3"]);
        assert_eq!(b.instance.parameters, before.instance.parameters);
        let Model::Spice(m) = &mut b.model else {
            panic!()
        };
        assert!(!m.reviewed);
        m.reviewed = true;
        d.edit_row("U1", None, Some(0));
        d.apply_review();
        assert_eq!(original, d.setup);
        assert!(d.message.contains("Unknown parameter R"), "{}", d.message);
        d.edit_row("U1", None, Some(1));
        let b = d
            .review
            .drafts
            .get_mut("U1")
            .unwrap()
            .binding
            .as_mut()
            .unwrap();
        b.instance.parameters.clear();
        d.apply_review();
        assert!(!d.review.pending(), "{}", d.message);
        assert_eq!(original.parts[0], d.setup.parts[0]);
        assert_eq!(d.setup.parts[1].pins(), ["2", "3"]);
    }
}
