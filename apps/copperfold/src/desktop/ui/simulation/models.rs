//! Per-experiment choices. A provider attachment is a candidate until reviewed.
use super::*;
use sim::{
    Part,
    spice::{self, Assignment, SpiceAsset},
};

impl Dashboard {
    pub(in super::super) fn component_models(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        component: &eda_model::Component,
        available: usize,
        unit_excluded: impl Fn(u16) -> bool,
    ) {
        if component.part_options.mechanical.is_some() || component.part_options.linked_hardware {
            self.property_part = None;
            ui.weak("Pinless component · no simulation terminals");
            return;
        }
        if component.part_options.exclude_from_sim {
            self.property_part = None;
            ui.strong("Excluded from simulation");
            ui.weak(if component.package_id.is_some() {
                "Clear Exclude unit from simulation in General to assign a model."
            } else {
                "Clear Exclude from simulation in General to assign a model."
            });
            return;
        }
        let logical = component.designator.as_str();
        self.inspecting = true;
        if !self.initialized {
            ui.ctx().request_repaint();
        }
        let occurrence = self.targets.occurrence(id);
        let (name, selected) = occurrence.unwrap_or((logical, 1));
        let name = name.to_string();
        let pkg = occurrence.and_then(|_| self.targets.packages.get(&name));
        let count = pkg.map_or(1, |p| p.count);
        let mut unit = self
            .property_part
            .filter(|(c, _)| *c == id)
            .map_or(selected, |(_, n)| n);
        let mut open = false;
        ui.horizontal_wrapped(|ui| {
            open |= ui
                .add_enabled(
                    pkg.is_some_and(|p| p.sections.contains_key(&unit)),
                    egui::Label::new(egui::RichText::new("Simulation model").strong())
                        .sense(egui::Sense::click()),
                )
                .double_clicked();
            ui.label(format!("Part {unit}/{count}"));
            if ui.add_enabled(unit > 1, egui::Button::new("‹")).clicked() {
                unit -= 1;
            }
            if ui
                .add_enabled(unit < count, egui::Button::new("›"))
                .clicked()
            {
                unit += 1;
            }
        });
        self.property_part = pkg.map(|_| (id, unit));
        if unit_excluded(unit) {
            ui.weak(format!("Part {unit} is excluded from simulation. Select that unit and clear Exclude unit from simulation in General."));
            return;
        }
        let Some(section) = pkg.and_then(|p| p.sections.get(&unit)) else {
            if pkg.is_some() {
                ui.weak(format!("Part {unit} is unplaced · choose a placed part"));
            } else if self.initialized {
                ui.weak("Missing or ambiguous component · check the physical designator");
            }
            ui.add_enabled(false, egui::Button::new("Add Model…"));
            return;
        };
        ui.weak(format!("{name}{} · {}", section.label(), section.sheet));
        let rows = self
            .setup
            .parts
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.reference == name
                    && b.model != empty_diode()
                    && (count == 1
                        || b.instance.package
                        || pkg.and_then(|p| p.suggested_unit(b)) == Some(unit))
            })
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if rows.is_empty() {
            if available > 0 {
                ui.label(format!("{available} available"));
            }
            if ui.button("Add Model…").clicked() || open {
                self.focus_part = Some((section.component, name));
                self.reveal = true;
                self.open = true;
            }
            return;
        }
        let several = rows.len() > 1;
        for row in rows {
            ui.push_id(("instance", row), |ui| {
                let b = &self.setup.parts[row];
                if several {
                    ui.label(format!("Pins {}", b.pins().join(", ")));
                }
                let title = match &b.model {
                    Model::Spice(m) => format!(
                        "{} · {}",
                        m.asset.definition,
                        if m.reviewed {
                            "reviewed"
                        } else {
                            "review required"
                        }
                    ),
                    Model::Diode(_) => "Diode fit".into(),
                    model => format!("{model:?}"),
                };
                ui.horizontal_wrapped(|ui| {
                    open |= ui
                        .add(egui::Label::new(title).sense(egui::Sense::click()))
                        .double_clicked();
                    if b.instance.excluded {
                        ui.strong("Excluded");
                    }
                    open |= ui.button("Edit Model…").clicked();
                });
                if let Err(e) = self
                    .targets
                    .check_link(b)
                    .and_then(|()| self.targets.check_model(b))
                {
                    ui.colored_label(Color32::ORANGE, e.to_string());
                } else if b.instance.link.is_none() {
                    ui.weak("Untracked · review the model to bind this occurrence");
                }
                if open {
                    self.reveal = true;
                    self.reveal_review = true;
                    self.open = true;
                    self.page = 0;
                    self.search = name.clone();
                    self.edit_row(&name, Some(unit), Some(row));
                    open = false;
                }
                self.component_values(ui, row, count > 1);
            });
        }
    }
    pub(super) fn focus_model(&mut self) {
        if let Some((id, logical)) = self.focus_part.take() {
            let Some((name, unit)) = self.targets.occurrence(id) else {
                self.message = format!("{logical} changed · select the placed part again");
                return;
            };
            let name = name.to_string();
            self.page = 0;
            self.reveal_review = true;
            self.search = name.clone();
            self.message = if self.parts.contains_key(&name) {
                self.edit_row(&name, Some(unit), None);
                "Choose a source and review model pins.".into()
            } else {
                "Connect two or more pins before verification. For repeated sheets choose a physical reference.".into()
            };
        }
    }
}

pub(super) fn suggested(name: &str, part: &Part, targets: &sim::Targets) -> Binding {
    let assets = targets.models.get(name).map_or(&[][..], AsRef::as_ref);
    let passive = targets.passive_model(name);
    let mut b = Binding::suggest(name, part)
        .filter(|_| passive.is_none())
        .unwrap_or_else(|| Binding {
            instance: Default::default(),
            reference: name.into(),
            positive: part.pins.keys().next().cloned().unwrap_or_default(),
            negative: part.pins.keys().nth(1).cloned().unwrap_or_default(),
            model: passive.cloned().unwrap_or_else(empty_diode),
        });
    if let [asset] = assets
        && let Ok(m) = Assignment::suggest(asset.clone(), part)
    {
        b.model = Model::Spice(Box::new(m));
    }
    b
}

#[derive(Default)]
pub(super) struct Draft {
    text: Vec<String>,
    evidence: Option<(String, Box<sim::extraction::Recipe>)>,
    pub(super) files: Files,
    pending: Option<Import>,
    export: Option<Result<String, String>>,
    pub(super) error: Option<String>,
}

fn parameters(t: &sim::generic::Template, asset: &SpiceAsset) -> Option<Vec<f64>> {
    if asset.source != format!("Generic {}.lib", t.name) {
        return None;
    }
    let values = asset
        .contents
        .lines()
        .filter_map(|line| {
            line.strip_prefix(".param ")?
                .split_once('=')?
                .1
                .parse::<f64>()
                .ok()
        })
        .collect::<Vec<_>>();
    (t.asset(&values).ok()? == *asset).then_some(values)
}

fn unit(key: &str) -> &'static str {
    match key {
        "Ohms" | "Rin" | "Ron" | "Roff" | "Contact" | "Rout" => "Ω",
        "Henry" => "H",
        "Cap" => "F",
        "Lag" => "s",
        "Amps" => "A",
        "Kp" => "A/V²",
        "Ratio" | "Gain" => "",
        "Slope" => "1/V",
        _ => "V",
    }
}

impl Draft {
    pub(super) fn blocked(&self) -> Option<String> {
        self.pending
            .as_ref()
            .map(|p| {
                if p.error.is_some() {
                    "Source error · retry or cancel"
                } else {
                    "Review source or cancel"
                }
                .into()
            })
            .or_else(|| self.error.clone())
    }
    fn from_values(values: &[f64]) -> Self {
        // Editing one field reparses every sibling. Both formats must round-trip.
        let text = values
            .iter()
            .map(|v| {
                let decimal = v.to_string();
                let scientific = format!("{v:e}");
                if scientific.len() < decimal.len() {
                    scientific
                } else {
                    decimal
                }
            })
            .collect();
        Self {
            text,
            ..Default::default()
        }
    }

    fn apply(&mut self, t: &sim::generic::Template, m: &mut Assignment) {
        self.export = None;
        m.reviewed = false;
        let values = self
            .text
            .iter()
            .map(|v| spice::analysis_number(v))
            .collect::<anyhow::Result<Vec<_>>>();
        match values.and_then(|v| t.asset(&v)) {
            Ok(asset) => {
                m.asset = asset;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("{} · {e} · check Models", t.name)),
        }
    }
}

/// Keep the path only until a manual choice is made or a draft is applied.
/// An embedded experiment copy has no dependency on the original file.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub(super) enum Source {
    #[default]
    Embedded,
    Indexed(Box<sim::discovery::Origin>),
    Loaded(PathBuf),
}
impl Source {
    pub(super) fn check(&self, asset: &SpiceAsset) -> anyhow::Result<()> {
        let path = match self {
            Self::Indexed(origin) => origin.path.as_ref(),
            Self::Loaded(path) => Some(path),
            Self::Embedded => None,
        };
        if let Some(path) = path {
            let current = sim::discovery::preview(path)?.discover(Some(&asset.sha256))?;
            anyhow::ensure!(
                current.contains(asset),
                "Source changed or missing · reload the file"
            );
        }
        Ok(())
    }
}
#[derive(Default)]
pub(super) struct Files {
    pub(super) source: Source,
    pub(super) choices: Vec<SpiceAsset>,
    pub(super) stale: bool,
}
impl Files {
    fn resolve(&self, asset: &SpiceAsset, part: &Part) -> anyhow::Result<Assignment> {
        anyhow::ensure!(!self.stale, "Source changed or missing · reselect");
        self.source.check(asset)?;
        Assignment::suggest(asset.clone(), part)
    }
    pub(super) fn populate(&mut self, b: &Binding) {
        if self.stale || !self.choices.is_empty() {
            return;
        }
        if let Model::Spice(m) = &b.model
            && spice::definition(&m.asset).is_ok()
            && let Ok(mut definitions) = spice::siblings(&m.asset)
        {
            for asset in &mut definitions {
                if asset.definition == m.asset.definition {
                    asset.pin_hints.clone_from(&m.asset.pin_hints);
                }
            }
            self.choices = definitions;
        }
    }
}

struct Import {
    reveal: bool,
    path: PathBuf,
    preview: Option<spice::Preview>,
    choices: Vec<SpiceAsset>,
    error: Option<String>,
}
enum ImportAction {
    Wait,
    Cancel,
    Select(Box<Assignment>),
}
impl Import {
    fn open(path: PathBuf, confirmed: Option<&str>) -> Self {
        let mut result = Self {
            reveal: true,
            path,
            preview: None,
            choices: vec![],
            error: None,
        };
        match sim::discovery::preview(&result.path) {
            Err(e) => result.error = Some(format!("{e:#}")),
            Ok(p) => {
                if p.encoding.is_utf8() || confirmed.is_some() {
                    match p.discover(confirmed) {
                        Ok(choices) => result.choices = choices,
                        Err(e) => result.error = Some(format!("{e:#}")),
                    }
                }
                result.preview = Some(p);
            }
        }
        result
    }
    fn show(&mut self, ui: &mut egui::Ui, part: &Part) -> ImportAction {
        if let [asset] = self.choices.as_slice()
            && self.error.is_none()
        {
            return match Assignment::suggest(asset.clone(), part) {
                Ok(m) => ImportAction::Select(Box::new(m)),
                Err(e) => {
                    self.error = Some(format!("{e:#}"));
                    ImportAction::Wait
                }
            };
        }
        ui.add(egui::Label::new(self.path.display().to_string()).wrap());
        if let Some(p) = &self.preview
            && self.error.is_none()
            && self.choices.is_empty()
        {
            return match crate::desktop::library::encoding_review(ui, p) {
                Some(true) => {
                    *self = Self::open(self.path.clone(), Some(&p.sha256));
                    ui.ctx().request_repaint();
                    ImportAction::Wait
                }
                Some(false) => ImportAction::Cancel,
                None => ImportAction::Wait,
            };
        }
        if let Some(p) = &self.preview {
            ui.label(p.encoding.label());
            egui::ScrollArea::both()
                .id_salt("import_text")
                .max_height(120.)
                .show(ui, |ui| ui.monospace(&p.contents));
        }
        if let Some(error) = &self.error {
            ui.colored_label(
                Color32::LIGHT_RED,
                "! Model import failed · correct the file and retry",
            );
            egui::ScrollArea::vertical()
                .id_salt("import_error")
                .max_height(100.)
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(error).color(Color32::LIGHT_RED))
                            .wrap(),
                    );
                });
        }
        ui.horizontal_wrapped(|ui| {
            let mut selected = None;
            if self.error.is_none() {
                ui.menu_button(format!("From file ({})", self.choices.len()), |ui| {
                    for asset in &self.choices {
                        let kind = spice::definition(asset).map(|d| d.kind()).unwrap_or("?");
                        if ui
                            .button(format!("{} · {kind}", asset.definition))
                            .clicked()
                        {
                            selected = Some(asset);
                            ui.close();
                        }
                    }
                });
                ui.label("Choose a definition");
            }
            if let Some(asset) = selected {
                match Source::Loaded(self.path.clone())
                    .check(asset)
                    .and_then(|()| Assignment::suggest(asset.clone(), part))
                {
                    Ok(m) => return ImportAction::Select(Box::new(m)),
                    Err(e) => self.error = Some(format!("{e:#}")),
                }
            }
            if ui.button("Retry").clicked() {
                *self = Self::open(self.path.clone(), None);
            }
            if ui.button("Cancel").clicked()
                || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                return ImportAction::Cancel;
            }
            ImportAction::Wait
        })
        .inner
    }
}

pub(super) fn editor(
    ui: &mut egui::Ui,
    b: &mut Binding,
    part: &Part,
    assets: &[SpiceAsset],
    message: &mut String,
    draft: &mut Draft,
) -> Option<Source> {
    let mut files = std::mem::take(&mut draft.files);
    files.populate(b);
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.menu_button("Generic model…", |ui| {
            for t in sim::generic::LIBRARY {
                if ui.button(t.name).on_hover_text(t.note).clicked() {
                    if matches!(&b.model, Model::Spice(m) if parameters(t,&m.asset).is_some()) {
                        ui.close();
                        continue;
                    }
                    let vals = t.defaults.iter().map(|x| x.1).collect::<Vec<_>>();
                    match t
                        .asset(&vals)
                        .and_then(|asset| Assignment::suggest(asset, part))
                    {
                        Ok(mut m) => {
                            if let Model::Spice(old) = &b.model
                                && let Ok(a) = spice::definition(&old.asset)
                                && let Ok(b) = spice::definition(&m.asset)
                                && a.terminals == b.terminals
                                && b.valid_mapping(&old.pins)
                            {
                                m.pins.clone_from(&old.pins);
                            }
                            picked = Some(Source::Embedded);
                            *draft = Draft::default();
                            b.model = Model::Spice(Box::new(m));
                        }
                        Err(e) => *message = e.to_string(),
                    }
                    ui.close();
                }
            }
        });
        if ui.button("Load SPICE file…").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("SPICE", spice::EXTENSIONS)
                .pick_file()
        {
            draft.pending = Some(Import::open(path, None));
        }
        if draft.pending.is_some() {
            return;
        }
        for (label, choices, from_file) in [
            ("From part", assets, false),
            ("From file", files.choices.as_slice(), true),
        ] {
            if choices.is_empty() {
                continue;
            }
            ui.menu_button(format!("{label} ({})", choices.len()), |ui| {
                for m in choices {
                    if ui
                        .button(format!("{} · {}", m.definition, m.source))
                        .clicked()
                    {
                        let choice = if from_file {
                            files.resolve(m, part)
                        } else {
                            Assignment::suggest(m.clone(), part)
                        };
                        match choice {
                            Ok(a) => {
                                picked = Some(if from_file {
                                    files.source.clone()
                                } else {
                                    Source::Embedded
                                });
                                *draft = Draft::default();
                                b.model = Model::Spice(Box::new(a));
                            }
                            Err(e) => *message = format!("{e:#}"),
                        }
                        ui.close();
                    }
                }
            });
        }
    });
    if picked == Some(Source::Embedded) {
        files = Files::default();
    }
    if let Some(mut pending) = draft.pending.take() {
        let reveal = std::mem::take(&mut pending.reveal);
        if let Model::Spice(m) = &b.model
            && let Ok(def) = spice::definition(&m.asset)
        {
            let mapping = def
                .terminals
                .iter()
                .zip(&m.pins)
                .map(|(term, pin)| format!("{term} = {pin}"))
                .collect::<Vec<_>>()
                .join(" · ");
            ui.weak(format!(
                "Current {} ({}) · {mapping}",
                m.asset.definition,
                def.kind()
            ));
        }
        match pending.show(ui, part) {
            ImportAction::Wait => {
                if reveal {
                    ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                }
                draft.pending = Some(pending);
                draft.files = files;
                return picked;
            }
            ImportAction::Select(m) => {
                let source = Source::Loaded(pending.path);
                picked = Some(source.clone());
                files = Files {
                    source,
                    choices: pending.choices,
                    stale: false,
                };
                *draft = Draft::default();
                b.model = Model::Spice(m);
                *message = "Review model and terminal mapping".into();
            }
            ImportAction::Cancel => message.clear(),
        }
    }
    mapping(ui, b, part, draft);
    if picked.is_some() {
        ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
    }
    draft.files = files;
    picked
}
fn mapping(ui: &mut egui::Ui, b: &mut Binding, part: &Part, draft: &mut Draft) {
    let Model::Spice(m) = &mut b.model else {
        *draft = Draft::default();
        return;
    };
    if let Some((t, values)) = sim::generic::LIBRARY
        .iter()
        .find_map(|t| Some((t, parameters(t, &m.asset)?)))
    {
        if draft.text.is_empty() {
            *draft = Draft::from_values(&values);
        }
        ui.weak(t.note);
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            for ((key, _), text) in t.defaults.iter().zip(&mut draft.text) {
                ui.label(format!("{key} {}", unit(key)));
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(text)
                            .id_salt(key)
                            .desired_width(84.),
                    )
                    .changed();
            }
        });
        if changed {
            draft.apply(t, m);
        }
        if let Some(error) = &draft.error {
            ui.colored_label(Color32::YELLOW, error);
            return;
        }
    }
    let def = match spice::definition(&m.asset) {
        Ok(d) if d.terminals.len() == m.pins.len() => d,
        invalid => {
            let error = invalid
                .err()
                .map_or_else(|| "Wrong terminal count".into(), |e| format!("{e:#}"));
            ui.colored_label(
                Color32::YELLOW,
                format!(
                    "{} · {} · {error} · reload the source",
                    m.asset.definition, m.asset.source
                ),
            );
            return;
        }
    };
    ui.strong(format!(
        "{} · {} · {} · {}",
        m.asset.definition,
        def.kind(),
        m.asset.source,
        m.asset.encoding.label()
    ))
    .on_hover_text(format!("SHA-256 {}", m.asset.sha256));
    if def.kind() == "D"
        && m.asset
            .contents
            .lines()
            .any(|line| line.starts_with("* Copperfold extraction v1 "))
    {
        egui::CollapsingHeader::new("Model Wizard · Curve evidence")
            .id_salt(("curve", &m.asset.sha256))
            .show(ui, |ui| {
                if draft
                    .evidence
                    .as_ref()
                    .is_none_or(|(hash, _)| hash != &m.asset.sha256)
                {
                    match sim::extraction::Recipe::reopen(&m.asset) {
                        Ok(recipe) => {
                            draft.evidence = Some((m.asset.sha256.clone(), Box::new(recipe)))
                        }
                        Err(e) => {
                            ui.colored_label(
                                Color32::ORANGE,
                                format!("Evidence unavailable · {e:#}"),
                            );
                            return;
                        }
                    }
                }
                if let Some((_, recipe)) = &draft.evidence
                    && let Err(e) = super::super::model_wizard::show_evidence(ui, recipe)
                {
                    ui.colored_label(Color32::ORANGE, format!("Evidence unavailable · {e:#}"));
                }
            });
    }
    ui.collapsing("View SPICE source", |ui| {
        if ui.button("Save model as…").clicked() {
            draft.export = crate::desktop::library::save_model(&m.asset);
        }
        if let Some(result) = &draft.export {
            let label = match result {
                Ok(status) => egui::RichText::new(status),
                Err(error) => egui::RichText::new(error).color(Color32::LIGHT_RED),
            };
            ui.add(egui::Label::new(label).wrap());
        }
        egui::ScrollArea::both().max_height(160.).show(ui, |ui| {
            ui.monospace(&m.asset.contents);
        });
    });
    let pins = part.pins.keys().cloned().collect();
    egui::ScrollArea::horizontal()
        .id_salt("mapping")
        .show(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            egui::Grid::new("terminal_map")
                .min_col_width(88.)
                .striped(true)
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new("Model terminal").strong()).extend(),
                    );
                    ui.add(egui::Label::new(egui::RichText::new("Symbol pin").strong()).extend());
                    ui.strong("Net");
                    ui.end_row();
                    for (i, (term, pin)) in def.terminals.iter().zip(&mut m.pins).enumerate() {
                        ui.label(term);
                        let old = pin.clone();
                        choose(ui, &format!("pin_{i}"), pin, &pins);
                        if old != *pin {
                            m.reviewed = false
                        }
                        ui.label(
                            part.pins
                                .get(pin)
                                .map_or("Unassigned or disconnected", String::as_str),
                        );
                        ui.end_row();
                    }
                });
        });
    for text in m.mapping_warnings(&def) {
        ui.colored_label(Color32::YELLOW, text);
    }
    if def.is_mosfet() && ui.small_button("Tie body to source").clicked() {
        m.pins[3] = m.pins[2].clone();
        m.reviewed = false;
    }
    if m.pins.iter().all(|p| part.pins.contains_key(p)) && def.valid_mapping(&m.pins) {
        ui.checkbox(
            &mut m.reviewed,
            "I reviewed the model, pin mapping and operating range",
        );
    } else {
        ui.colored_label(
            Color32::YELLOW,
            "Map every terminal to a different connected pin.",
        );
    }
    ui.weak("Save setup as… retains this model and mapping with the experiment.");
}

#[test]
fn generic_model_identity_and_recovery() {
    let template = |name| {
        sim::generic::LIBRARY
            .iter()
            .find(|t| t.name == name)
            .unwrap()
    };
    let imported = spice::discover(
        "Generic Load.lib",
        ".subckt LOAD PLUS MINUS\nR1 PLUS MINUS 50\n.ends",
    )
    .unwrap()
    .remove(0);
    assert!(parameters(template("Load"), &imported).is_none());

    let t = template("Relay NO");
    let values = t.defaults.iter().map(|p| p.1).collect::<Vec<_>>();
    let mut m = Assignment {
        asset: t.asset(&values).unwrap(),
        pins: vec!["1".into(), "2".into(), "3".into(), "4".into()],
        reviewed: true,
    };
    let sibling = m.clone();
    let mut draft = Draft::from_values(&values);
    for input in ["0.8", "0.5", "", "1e"] {
        draft.text[2] = input.into();
        draft.apply(t, &mut m);
        assert!(draft.error.is_some() && !m.reviewed);
        assert_eq!(m.asset, sibling.asset);
    }
    let mut fields = fields::Fields::default();
    fields.models.insert(1, draft);
    fields.remove_model(0);
    assert!(fields.error().is_some());
    let draft = fields.models.get_mut(&0).unwrap();
    draft.text[2] = "3".into();
    draft.apply(t, &mut m);
    assert!(fields.error().is_none() && !m.reviewed && sibling.reviewed);
    assert_eq!(parameters(t, &m.asset).unwrap()[2], 3.);
    assert_ne!(m.asset.sha256, sibling.asset.sha256);
    assert_eq!(m.pins, sibling.pins);
}

#[test]
fn generic_model_compact_values_survive_sibling_edits() {
    let t = sim::generic::LIBRARY
        .iter()
        .find(|t| t.name == "Schmitt buffer")
        .unwrap();
    let values = [3., 1.5, 1e9, 1e-11];
    let mut draft = Draft::from_values(&values);
    assert_eq!(draft.text, ["3", "1.5", "1e9", "1e-11"]);
    let mut m = Assignment {
        asset: t.asset(&values).unwrap(),
        pins: vec!["1".into(), "2".into(), "3".into(), "4".into()],
        reviewed: true,
    };
    draft.text[3] = "1.2345678901234567e-11".into();
    draft.apply(t, &mut m);
    assert!(draft.error.is_none());
    let mut values = parameters(t, &m.asset).unwrap();
    let mut reopened = Draft::from_values(&values);
    reopened.text[0] = "2.75".into();
    reopened.apply(t, &mut m);
    values[0] = 2.75;
    assert_eq!(parameters(t, &m.asset).unwrap(), values);
}

#[test]
fn manual_siblings_are_rechecked_but_applied_snapshots_remain_available() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("manual.lib");
    std::fs::write(&path, ".model DEV D\n.model EXTRA D").unwrap();
    let files = Files {
        choices: sim::discovery::read_file(&path).unwrap(),
        source: Source::Loaded(path.clone()),
        ..Default::default()
    };
    let a = files
        .choices
        .iter()
        .find(|a| a.definition == "EXTRA")
        .unwrap();
    let part = Part {
        value: "DEV".into(),
        pins: [("1".into(), "V".into()), ("2".into(), "0".into())].into(),
    };
    let m = files.resolve(a, &part).unwrap();
    std::fs::write(&path, ".model DEV D").unwrap();
    assert!(files.resolve(a, &part).is_err());
    let b = Binding {
        instance: Default::default(),
        reference: "D1".into(),
        positive: "1".into(),
        negative: "2".into(),
        model: Model::Spice(Box::new(m)),
    };
    let mut embedded = Files::default();
    embedded.populate(&b);
    assert_eq!(embedded.choices.len(), 2);
    assert!(embedded.resolve(a, &part).is_ok());
}

#[test]
fn vendor_preview_is_pending_until_confirmed_and_reopened() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("manual.lib");
    std::fs::write(&path, b"* \x80\n.model BASE D\n.model CHILD AKO:BASE").unwrap();
    let initial = Import::open(path.clone(), None);
    assert!(initial.choices.is_empty());
    let digest = initial.preview.unwrap().sha256;
    let approved = Import::open(path.clone(), Some(&digest));
    assert_eq!(approved.choices.len(), 2);
    std::fs::write(&path, "* é\n.model BASE D").unwrap();
    let stale = Import::open(path.clone(), Some(&digest));
    assert!(stale.error.unwrap().contains("Source changed"));
    assert!(
        Source::Loaded(path.clone())
            .check(&approved.choices[0])
            .is_err()
    );
    let fresh = Import::open(path, None);
    assert_eq!(fresh.choices[0].contents, "* é\n.model BASE D");
}

#[test]
fn vendor_export_status_is_separate_from_assignment_validation() {
    for result in [Ok("Saved".into()), Err("Cannot save".into())] {
        let draft = Draft {
            export: Some(result),
            ..Default::default()
        };
        assert!(draft.blocked().is_none());
    }
}

#[test]
fn s11_edit_model_curve_overlay_preserves_adjustment_and_review() -> anyhow::Result<()> {
    use sim::extraction::{Curve, Family, Recipe};
    let mut curve = Curve {
        reference: "Synthetic".into(),
        revision: "C".into(),
        page_figure: "Fig. 2".into(),
        conditions: "Forward".into(),
        temperature: "27".into(),
        volts: "V".into(),
        amps: "mA".into(),
        ..Default::default()
    };
    curve.points=curve.csv(b"V,mA,check\n0.718170275,0.01,0\n0.769384214,0.03,0\n0.825668413,0.1,0\n0.935839559,1,0\n1.072740705,10,0\n1.279671091,50,1")?;
    let recipe = Recipe {
        name: "CF_FORWARD".into(),
        description: "voltage linear · current log".into(),
        family: Family::Forward {
            curve,
            adjusted: ["2e-12".into(), "1.8".into(), "3.5".into()],
        },
    };
    let asset = recipe.preview(&recipe.source()?)?;
    let mut b = Binding {
        reference: "D2".into(),
        instance: Default::default(),
        positive: String::new(),
        negative: String::new(),
        model: Model::Spice(Box::new(Assignment {
            asset,
            pins: vec!["2".into(), "1".into()],
            reviewed: false,
        })),
    };
    let before = b.clone();
    let part = Part {
        value: "D".into(),
        pins: [("1".into(), "GND".into()), ("2".into(), "A".into())].into(),
    };
    let mut draft = Draft::default();
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|s| s.animation_time = 0.);
    let mut frame = |events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 1200.))),
                events,
                ..Default::default()
            },
            |ui| {
                mapping(ui, &mut b, &part, &mut draft);
            },
        );
        out.textures_delta.clear();
        out.shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => {
                    Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5))
                }
                _ => None,
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    frame(vec![]);
    let labels = frame(vec![]);
    let pos = labels["Model Wizard · Curve evidence"];
    assert!(!labels.contains_key("Calculated"));
    for pressed in [true, false] {
        frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Default::default(),
            },
        ]);
    }
    frame(vec![]);
    let labels = frame(vec![]);
    for label in [
        "Calculated",
        "Measured",
        "Error (mV)",
        "Check · extrapolated",
        "Synthetic · revision C · Fig. 2",
    ] {
        assert!(labels.contains_key(label), "{labels:?}");
    }
    assert!(labels.keys().any(|k| k.contains("RS 3.5 Ω")));
    assert_eq!(before, b);
    Ok(())
}
