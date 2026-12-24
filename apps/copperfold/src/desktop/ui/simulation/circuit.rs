use super::*;

#[derive(Default)]
pub(super) struct CircuitView {
    pub active: sim::Scope,
    pub project: String,
    pub document: String,
    variant: String,
    pub available: bool,
    pub mismatch: bool,
    pub checked: Option<Setup>,
    pub stale: bool,
    pub verify: bool,
    pub details: Vec<String>,
    deck: String,
    ready: bool,
    models: bool,
    electrical: bool,
}

impl Dashboard {
    pub(super) fn update_scope(
        &mut self,
        s: &ProjectState,
        full: &eda_model::Schematic,
        compiled: Option<Id>,
        variant: Option<Id>,
        revision: Option<ProjectRevision>,
    ) {
        let Some(page) = s.schematic.sheets.first() else {
            return;
        };
        let views = eda_engine::channels::views(full, page.id);
        let occurrence = compiled.or_else(|| (views.len() == 1).then(|| views[0].0));
        let active = sim::Scope {
            document: Some(page.id),
            occurrence,
            variant,
        };
        let v = &mut self.circuit;
        v.project = s.manifest.name.clone();
        v.document = format!("{}/{}", v.project, page.name);
        if let Some((_, name)) = views.iter().find(|(id, _)| Some(*id) == occurrence) {
            v.document.push_str(&format!(" · {name}"));
        } else if views.len() > 1 {
            v.document.push_str(" · choose compiled tab");
        }
        v.variant = variant
            .and_then(|id| s.manifest.variants.get(&id))
            .map_or("Base design", |v| v.name.as_str())
            .into();
        let desired = if self.setup.scope.document.is_some() {
            active
        } else {
            sim::Scope {
                variant,
                ..Default::default()
            }
        };
        if self
            .setup
            .scope
            .variant
            .is_some_and(|id| !s.manifest.variants.contains_key(&id))
            || self
                .setup
                .scope
                .document
                .is_some_and(|id| !full.sheets.iter().any(|p| p.id == id))
            || self
                .setup
                .scope
                .document
                .zip(self.setup.scope.occurrence)
                .is_some_and(|(id, tab)| {
                    !eda_engine::channels::views(full, id)
                        .iter()
                        .any(|(i, _)| *i == tab)
                })
        {
            v.mismatch = true;
        }
        if v.mismatch && self.setup.scope == desired {
            v.mismatch = false;
        }
        if !v.mismatch {
            self.setup.scope = desired;
        }
        v.active = active;
        if self.revision != revision
            || self.targets.circuit.scope != self.setup.scope
            || self.targets.circuit.title.is_empty()
        {
            v.stale = v.checked.is_some();
            v.details.clear();
            self.review.supersede();
            (self.parts, self.targets) = if std::ptr::eq(full, &s.schematic) {
                sim::scoped_targets(s, &self.setup.scope)
            } else {
                let mut project = s.clone();
                project.schematic = full.clone();
                sim::scoped_targets(&project, &self.setup.scope)
            };
            if self.revision.is_some() {
                self.message = "Circuit changed · Update verification".into();
            }
            let mut design = full.clone();
            design.revision = 0;
            for page in &mut design.sheets {
                if let Some((_, r)) = &mut page.file {
                    *r = 0
                }
            }
            self.data.identity =
                sim::data::digest(&(s.manifest.id, &design, &self.parts, &s.manifest.variants))
                    .unwrap_or_default();
            self.revision = revision;
            self.invalidate();
        }
    }
    fn set_scope(&mut self, scope: sim::Scope) {
        self.setup.scope = scope;
        self.circuit.mismatch = false;
        self.circuit.stale = self.circuit.checked.is_some();
        self.circuit.details.clear();
        self.invalidate();
    }
    pub(super) fn affect(&mut self, ui: &mut egui::Ui) {
        let doc = format!("Document ({})", self.circuit.document);
        let project = format!("Project ({})", self.circuit.project);
        let active = self.circuit.active;
        ui.horizontal_wrapped(|ui| {
            ui.label("Affect");
            egui::ComboBox::from_id_salt("Affect")
                .width((ui.available_width() - 6.).clamp(110., 430.))
                .selected_text(if self.setup.scope.document.is_some() {
                    &doc
                } else {
                    &project
                })
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(self.setup.scope.document.is_some(), &doc)
                        .clicked()
                    {
                        self.set_scope(active);
                    }
                    if ui
                        .selectable_label(self.setup.scope.document.is_none(), &project)
                        .clicked()
                    {
                        self.set_scope(sim::Scope {
                            variant: active.variant,
                            ..Default::default()
                        });
                    }
                });
        });
        ui.weak(format!(
            "Active · {} · {}",
            self.circuit.variant, self.circuit.document
        ));
        if self.circuit.mismatch {
            ui.colored_label(Color32::ORANGE,format!("Saved target differs · {}. Restore tab and variant or choose Affect to retarget.",self.targets.circuit.title));
            if ui.button("Use active tab and variant").clicked() {
                self.set_scope(if self.setup.scope.document.is_some() {
                    active
                } else {
                    sim::Scope {
                        variant: active.variant,
                        ..Default::default()
                    }
                });
            }
        }
        for error in &self.targets.circuit.errors {
            ui.colored_label(Color32::ORANGE, error);
        }
        let count = self
            .setup
            .parts
            .iter()
            .filter(|b| !b.instance.excluded && self.parts.contains_key(&b.reference))
            .map(|b| &b.reference)
            .collect::<BTreeSet<_>>()
            .len();
        ui.weak(format!(
            "{} · {count}/{} loads modeled · {} outside scope",
            self.targets.circuit.title,
            self.parts.len(),
            self.targets.circuit.skipped.len()
        ));
    }
    pub(super) fn prepare_studies(
        &self,
        selected: BTreeSet<Analysis>,
    ) -> Vec<(Analysis, anyhow::Result<sim::Deck>)> {
        selected
            .into_iter()
            .map(|a| {
                let result = if let Some(error) = self.fields.study_error(a) {
                    Err(anyhow::anyhow!(error))
                } else {
                    self.targets.study(&self.parts, &self.setup, a)
                };
                (a, result)
            })
            .collect()
    }
    pub(super) fn verify_now(
        &mut self,
        selected: BTreeSet<Analysis>,
    ) -> Vec<(Analysis, anyhow::Result<sim::Deck>)> {
        let mut lines = self.targets.summary(&self.parts, &self.setup);
        let mut models = !self.parts.is_empty();
        for (name, p) in &self.parts {
            let mut included = false;
            for b in self.setup.parts.iter().filter(|b| &b.reference == name) {
                included = true;
                if let Err(err) = self.targets.check_assignment(p, b) {
                    lines.insert(0, format!("{name} · Edit Model · {err:#}"));
                    models = false;
                }
            }
            models &= included;
        }
        let prepared = self.prepare_studies(selected);
        let mut failures = Vec::new();
        if prepared.is_empty() {
            failures.push("Enable at least one analysis for F9".into());
        }
        let c = &mut self.circuit;
        c.stale = false;
        c.ready = !prepared.is_empty() && prepared.iter().all(|(_, result)| result.is_ok());
        c.electrical = c.ready && self.targets.circuit.electrical.is_empty();
        c.models = models && c.ready;
        c.checked = Some(self.setup.clone());
        c.deck.clear();
        for (a, result) in &prepared {
            match result {
                Ok(deck) => {
                    c.deck += &format!("* {}\n{}", a.title(), deck.text);
                    lines.push(format!("{} · verified", a.title()));
                    lines.extend(self.setup.warnings(*a));
                }
                Err(error) => failures.push(format!("{} · {error:#}", a.title())),
            }
        }
        self.message = if !failures.is_empty() {
            failures.join(" · ")
        } else if !self.setup.excited() {
            "No stimulus · zero bias (AC needs excitation)".into()
        } else if !c.electrical {
            "Electrical findings · check coverage and boundaries in Details".into()
        } else if models {
            "Verified · Details for node aliases and deck".into()
        } else {
            "Partial experiment · unmodeled loads skipped · Details".into()
        };
        lines.splice(0..0, failures);
        c.details = lines;
        prepared
    }
    pub(super) fn verification_status(&mut self, ui: &mut egui::Ui) {
        let pending = self.source_pending();
        let c = &mut self.circuit;
        let valid = !pending
            && c.checked.as_ref() == Some(&self.setup)
            && !c.stale
            && !self.review.pending()
            && self.fields.error().is_none()
            && !c.mismatch;
        for (title, status) in [
            ("Electrical Rule Check", c.electrical),
            ("Simulation Models", c.models),
        ] {
            ui.horizontal(|ui| {
                ui.strong(title);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if valid && status {
                        ui.colored_label(Color32::from_rgb(73, 164, 94), "✓");
                    } else if valid {
                        ui.colored_label(Color32::ORANGE, "! Review");
                    } else {
                        ui.weak("—");
                    }
                });
            });
        }
        ui.horizontal_wrapped(|ui| {
            if c.stale {
                ui.colored_label(Color32::ORANGE, "Out of date");
            }
            if ui
                .add_enabled(
                    !c.mismatch,
                    egui::Button::new(if c.stale {
                        "Update"
                    } else {
                        "Start Verification"
                    }),
                )
                .clicked()
            {
                c.verify = true;
            }
            if ui
                .add_enabled(valid, egui::Link::new("Details"))
                .on_hover_text("Show Messages")
                .clicked()
            {
                self.review.messages = true;
            }
        });
        if valid {
            let stimulus =
                self.setup.sources.iter().filter(|s| s.enabled).count() + self.setup.buses.len();
            if stimulus == 0 {
                ui.colored_label(Color32::ORANGE, "Preparation · no stimulus");
            } else {
                ui.weak(format!("Preparation · {stimulus} active drives or buses"));
            }
            ui.collapsing("Circuit summary and generated deck", |ui| {
                for line in &c.details {
                    ui.label(line);
                }
                if c.ready {
                    ui.weak("Generated aliases protect solver syntax. Ground is 0. Read only.");
                    ui.monospace(&c.deck);
                }
            });
        }
    }
    pub(super) fn rebind_ui(&mut self, ui: &mut egui::Ui) {
        for name in self.setup.active_nets() {
            if !self.targets.endpoint_issue(&self.setup, &name) {
                continue;
            }
            ui.colored_label(
                Color32::ORANGE,
                format!("{name:?} missing or split · check reference, sources and probes"),
            );
            if self.targets.circuit.nodes.contains_key(&name) {
                let pins = self
                    .parts
                    .iter()
                    .flat_map(|(r, p)| {
                        p.pins
                            .iter()
                            .filter(|(_, n)| **n == name)
                            .map(move |(pin, _)| format!("{r}.{pin}"))
                    })
                    .collect::<Vec<_>>();
                ui.label(pins.join(", "));
                if ui.button(format!("Rebind {name} to these pins")).clicked() {
                    self.targets.rebind(&mut self.setup, &name);
                }
            }
        }
    }
}

#[test]
fn saved_scope_requires_explicit_resolution_and_live_changes_expire_results() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let state =
        eda_format::project_io::load_project(&root.join("power_io_hierarchical/power_io.edaproj"))
            .unwrap();
    let full = &state.schematic;
    let sheet = full.sheets.iter().find(|p| p.file.is_some()).unwrap();
    let scope = sim::Scope {
        document: Some(sheet.id),
        occurrence: Some(full.instances(sheet.id).next().unwrap().id),
        variant: None,
    };
    let mut d = Dashboard::default();
    d.setup.scope = scope;
    d.circuit.mismatch = true;
    let rev = Some(ProjectRevision::new_session());
    d.update_scope(&state, full, None, None, rev);
    assert!(d.circuit.mismatch);
    assert_eq!(d.setup.scope, scope);
    let mut child = state.clone();
    child.schematic = full.document(full.file_id(sheet)).unwrap();
    d.update_scope(&child, full, None, None, rev);
    assert!(!d.circuit.mismatch);
    assert!(d.parts.contains_key("U2"));
    d.begin_review("U2");
    d.circuit.checked = Some(d.setup.clone());
    d.update_scope(&state, full, None, None, rev);
    assert!(d.circuit.stale);
    assert!(!d.parts.contains_key("U2"));
    assert!(d.review.pending());
    d.update_scope(&child, full, None, None, rev);
    assert!(d.parts.contains_key("U2"));
    assert!(d.review.pending());
}
