use super::*;
use eda_model::{Component, Footprint, Symbol, schematic::GenericRatings};

struct Candidate {
    symbol: usize,
    footprint: usize,
    columns: [String; 5],
    description: String,
    search: String,
    category: String,
    requirements: GenericRatings,
}

fn ratings(s: &ProjectState, c: &Component) -> GenericRatings {
    let mut r = c.part_options.generic.clone().unwrap_or_default();
    if let Some(p) = s
        .symbols
        .catalog_parts
        .iter()
        .find(|p| Some(p.id) == c.part_options.catalog_part)
    {
        r.power_mw = p.resistor.power_milliwatts;
        r.tolerance_ppm = p.resistor.tolerance_ppm;
    }
    r
}
fn specs(value: &str, r: &GenericRatings) -> Vec<(String, String)> {
    let mut out = vec![("Value".into(), value.to_owned())];
    for (key, v) in [
        ("Power (mW)", r.power_mw),
        ("Tolerance (ppm)", r.tolerance_ppm),
        ("Voltage (mV)", r.voltage_mv),
        ("Current (mA)", r.current_ma),
        ("Tempco (ppm/K)", r.tempco_ppm),
    ] {
        if v > 0 {
            out.push((key.into(), v.to_string()));
        }
    }
    if !r.construction.is_empty() {
        out.push(("Construction".into(), r.construction.clone()));
    }
    out
}

pub(super) struct Chooser {
    rows: Vec<Candidate>,
    focus: bool,
    query: String,
    category: String,
    sort: usize,
    descending: bool,
    selected: Option<usize>,
    filters: Vec<(String, String, bool)>,
    pub direct: bool,
}

impl Chooser {
    pub fn new(s: &ProjectState, c: &Component, old: &Symbol, direct: bool) -> Self {
        let mut rows = vec![];
        let mut examples = HashMap::<_, Vec<_>>::new();
        for item in &s.schematic.components {
            examples
                .entry((item.symbol_id, item.footprint_id))
                .or_default()
                .push(item);
        }
        let fps: HashMap<_, _> = s
            .footprints
            .footprints
            .iter()
            .enumerate()
            .map(|(i, f)| (f.id, i))
            .collect();
        for (symbol, sym) in s.symbols.symbols.iter().enumerate() {
            if sym.unit.is_some()
                || sym.pins.len() != old.pins.len()
                || sym
                    .pins
                    .iter()
                    .any(|p| p.hidden || p.shared || p.hidden_net.is_some())
            {
                continue;
            }
            let Some(src) = &sym.import else {
                continue;
            };
            let category = generic::family_of(sym)
                .map_or_else(|| src.provider.clone(), |f| f.group.to_owned());
            let description = src
                .parameters
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("description"))
                .map_or_else(|| src.device_key.clone(), |(_, v)| v.clone());
            for fid in std::iter::once(&src.footprint_id).chain(&src.alternate_footprint_ids) {
                let Some(&footprint) = fps.get(fid) else {
                    continue;
                };
                let fp = &s.footprints.footprints[footprint];
                let mut add = |item: Option<&Component>| {
                    let requirements = item.map(|v| ratings(s, v)).unwrap_or_default();
                    let columns = [
                        sym.name.clone(),
                        item.map_or_else(String::new, |v| v.value.clone()),
                        fp.name.clone(),
                        item.map_or_else(|| "Library".into(), |v| v.designator.clone()),
                        format!("{:.8} / {:.8}", sym.id.to_string(), fp.id.to_string()),
                    ];
                    let search = format!(
                        "{} {} {} {} {} {:?}",
                        columns.join(" "),
                        description,
                        sym.id,
                        fp.id,
                        category,
                        src.parameters
                    )
                    .to_lowercase();
                    rows.push(Candidate {
                        symbol,
                        footprint,
                        columns,
                        description: description.clone(),
                        search,
                        category: category.clone(),
                        requirements,
                    });
                };
                if let Some(items) = examples.get(&(sym.id, Some(*fid))) {
                    for item in items {
                        add(Some(item));
                    }
                } else {
                    add(None);
                }
            }
        }
        let filters = if c.part_options.generic.is_some() {
            specs(&c.value, &ratings(s, c))
                .into_iter()
                .map(|(k, v)| (k, v, true))
                .collect()
        } else {
            vec![]
        };
        Self {
            rows,
            focus: true,
            query: String::new(),
            category: String::new(),
            sort: 0,
            descending: false,
            selected: None,
            filters,
            direct,
        }
    }

    fn matches(&self, row: &Candidate) -> bool {
        let values = specs(&row.columns[1], &row.requirements);
        self.filters
            .iter()
            .all(|(k, v, on)| !*on || values.iter().any(|(key, value)| key == k && v == value))
    }

    fn results(&mut self) -> Vec<usize> {
        let query = self.query.to_lowercase();
        let mut visible: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                ((self.category.is_empty() || r.category == self.category)
                    && query.split_whitespace().all(|word| r.search.contains(word))
                    && self.matches(r))
                .then_some(i)
            })
            .collect();
        visible.sort_by_key(|i| &self.rows[*i].columns[self.sort]);
        if self.descending {
            visible.reverse();
        }
        self.selected = self.selected.filter(|i| visible.contains(i));
        visible
    }

    fn details(&self, ui: &mut egui::Ui, s: &ProjectState, iec: bool) {
        ui.strong("Details");
        let Some(i) = self.selected else {
            ui.label("Select a result to inspect its models and specifications.");
            return;
        };
        let r = &self.rows[i];
        let sym = &s.symbols.symbols[r.symbol];
        let fp = &s.footprints.footprints[r.footprint];
        ui.label(format!("{} · {} · {}", sym.name, r.columns[1], fp.name));
        ui.label(&r.description);
        super::super::super::library::preview_models(
            ui,
            &generic::display_symbol(sym, iec),
            fp,
            &mut None,
        );
        ui.label(format!(
            "{} terminals · {} pads",
            sym.pins.len(),
            fp.pads.len()
        ));
        ui.strong("Exemplar parameters");
        let values = specs(&r.columns[1], &r.requirements);
        for (key, v, _) in &self.filters {
            match values.iter().find(|(k, val)| k == key && !val.is_empty()) {
                Some((_, actual)) if actual != v => {
                    ui.colored_label(Color32::ORANGE, format!("{key} differs · {actual} vs {v}"));
                }
                None => {
                    ui.colored_label(Color32::ORANGE, format!("{key} unavailable · verify {v}"));
                }
                _ => {}
            }
        }
        for (key, v) in values {
            if !v.is_empty() {
                ui.label(format!("{key} · {v}"));
            }
        }
        ui.label("Unlisted ratings are unavailable. Verify function, polarity and fit independently. Only the value is proposed from an exemplar.");
        let src = sym.import.as_ref().unwrap();
        ui.label(format!(
            "{} · {} · {} SPICE models",
            src.provider,
            src.device_key,
            src.spice_models.len()
        ));
        for (key, value) in &src.parameters {
            ui.label(format!("{key} · {value}"));
        }
        ui.label(format!("Symbol {}\nFootprint {}", sym.id, fp.id));
        for model in linked(s, sym) {
            ui.label(format!("Linked · {} · {}", model.name, model.id));
        }
    }

    fn table(&mut self, ui: &mut egui::Ui, visible: &[usize], h: f32) {
        ui.strong(format!("Project components ({})", visible.len()));
        if visible.is_empty() {
            ui.label("No matches. Clear search or remove filters.");
            return;
        }
        let widths = [116., 72., 112., 82., 145.];
        egui::ScrollArea::both()
            .id_salt("project results")
            .auto_shrink([false, false])
            .max_height(h)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, k) in ["Name", "Value", "Footprint", "Source", "Symbol / Model"]
                        .iter()
                        .enumerate()
                    {
                        let arrow = if i != self.sort {
                            ""
                        } else if self.descending {
                            " v"
                        } else {
                            " ^"
                        };
                        if ui
                            .add_sized([widths[i], 21.], egui::Button::new(format!("{k}{arrow}")))
                            .clicked()
                        {
                            self.descending = self.sort == i && !self.descending;
                            self.sort = i;
                        }
                    }
                });
                for &i in visible {
                    ui.horizontal(|ui| {
                        for (v, w) in self.rows[i].columns.iter().zip(widths) {
                            if ui
                                .add_sized(
                                    [w, 21.],
                                    egui::Button::selectable(
                                        self.selected == Some(i),
                                        if v.is_empty() { "—" } else { v },
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(v)
                                .clicked()
                            {
                                self.selected = Some(i);
                            }
                        }
                    });
                }
            });
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        row: &Row,
        iec: bool,
        cancel: &mut bool,
    ) -> Option<Action> {
        let c = s
            .schematic
            .components
            .iter()
            .find(|c| c.id == row.component_id)?;
        let old = s.symbols.symbols.iter().find(|sym| sym.id == c.symbol_id)?;
        let fp = s
            .footprints
            .footprints
            .iter()
            .find(|f| Some(f.id) == c.footprint_id);
        egui::ScrollArea::vertical()
            .id_salt("original")
            .max_height(50.)
            .show(ui, |ui| {
                ui.strong(format!(
                    "Original · {} · {} · {} · {} · {}",
                    row.references.join(", "),
                    row.sheet,
                    old.name,
                    c.value,
                    fp.map_or("—", |f| &f.name)
                ));
            });
        ui.horizontal_wrapped(|ui| {
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width(215.)
                    .hint_text("Search project components"),
            );
            if std::mem::take(&mut self.focus) {
                response.request_focus();
            }
            if ui.button("Clear").clicked() {
                self.query.clear();
                response.request_focus();
            }
            egui::ComboBox::from_id_salt("categories")
                .selected_text(if self.category.is_empty() {
                    "All categories"
                } else {
                    &self.category
                })
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut self.category, String::new(), "All categories")
                        .changed()
                    {
                        self.selected = None;
                    }
                    for category in self
                        .rows
                        .iter()
                        .map(|r| &r.category)
                        .collect::<std::collections::BTreeSet<_>>()
                    {
                        if ui
                            .selectable_value(&mut self.category, category.clone(), category)
                            .changed()
                        {
                            self.selected = None;
                        }
                    }
                });
        });
        if !self.filters.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label("Exact filters");
                for (key, v, on) in &mut self.filters {
                    ui.checkbox(on, format!("{key} {v}"));
                }
                if ui.button("Remove all").clicked() {
                    for (_, _, on) in &mut self.filters {
                        *on = false;
                    }
                }
            });
        }
        let visible = self.results();
        let h = (ui.available_height() - 65.).max(155.);
        let w = ui.available_width();
        ui.horizontal_top(|ui| {
            let left = w * 0.59;
            ui.allocate_ui_with_layout(
                egui::vec2(left, h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    self.table(ui, &visible, h - 28.);
                },
            );
            ui.separator();
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt(("result details", self.selected))
                        .max_height(h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.details(ui, s, iec));
                },
            );
        });
        ui.separator();
        let mut ok = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Check terminal assignments before applying. OK stages this source only.");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                *cancel |= ui.button("Cancel").clicked();
                ok = ui
                    .add_enabled(self.selected.is_some(), egui::Button::new("OK"))
                    .clicked();
            });
        });
        if !ok {
            return None;
        }
        let result = &self.rows[self.selected?];
        let sym = &s.symbols.symbols[result.symbol];
        Some(Action::Replace {
            symbol_id: sym.id,
            footprint_id: s.footprints.footprints[result.footprint].id,
            value: if result.columns[1].is_empty() {
                c.value.clone()
            } else {
                result.columns[1].clone()
            },
            pin_map: old
                .pins
                .iter()
                .map(|p| {
                    (
                        p.number.clone(),
                        sym.pins
                            .iter()
                            .find(|q| q.number == p.number)
                            .map(|q| q.number.clone())
                            .unwrap_or_default(),
                    )
                })
                .collect(),
        })
    }
}

pub(super) fn linked<'a>(
    s: &'a ProjectState,
    sym: &'a Symbol,
) -> impl Iterator<Item = &'a Footprint> {
    let src = sym.import.as_ref().unwrap();
    s.footprints
        .footprints
        .iter()
        .filter(move |f| src.footprint_id == f.id || src.alternate_footprint_ids.contains(&f.id))
}

#[test]
fn generic_constraints_are_per_exemplar_and_hidden_results_cannot_be_staged() {
    use eda_engine::{Coordinate, Engine};
    let mut e = Engine::new(eda_engine::fixture::empty_project("chooser"));
    let sheet_id = e.snapshot().schematic.sheets[0].id;
    for (index, power) in [100, 100, 0, 200].into_iter().enumerate() {
        let mut spec = generic::search("1k 0805").remove(0);
        spec.ratings.power_mw = power;
        e.execute(
            e.revision(),
            Command::PutGeneric {
                spec: Box::new(spec),
                target: generic::Target::Place {
                    sheet_id,
                    designator: format!("R{}", index + 1),
                    position: Coordinate {
                        x: (20 + index * 20).to_string(),
                        y: "45".into(),
                        unit: eda_model::Unit::Millimeter,
                    },
                    rotation: 0,
                    mirrored: false,
                    cut_wire: None,
                },
            },
        )
        .unwrap();
    }
    let s = e.snapshot();
    let c = &s.schematic.components[0];
    let sym = s
        .symbols
        .symbols
        .iter()
        .find(|sym| sym.id == c.symbol_id)
        .unwrap();
    let mut chooser = Chooser::new(s, c, sym, false);
    let filtered = chooser.results();
    assert_eq!(filtered.len(), 2);
    chooser.selected = Some(filtered[0]);
    chooser.query = "no such source".into();
    assert!(chooser.results().is_empty());
    assert!(chooser.selected.is_none());
    chooser.query.clear();
    for (key, _, on) in &mut chooser.filters {
        if key == "Power (mW)" {
            *on = false;
        }
    }
    assert_eq!(chooser.results().len(), 4);
    chooser.query = "r4".into();
    let matches = chooser.results();
    assert_eq!(matches.len(), 1);
    assert_eq!(chooser.rows[matches[0]].requirements.power_mw, 200);
}
