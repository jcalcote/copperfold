use super::*;
use std::sync::Arc;
pub(super) struct Review {
    revision: ProjectRevision,
    quantity: u32,
    pub rows: Vec<Row>,
    pub csv: Result<String, String>,
}
pub(super) struct Row {
    sources: Vec<(Id, String, bool)>,
    pub key: RowKey,
    cells: [String; 10],
    search: String,
    warnings: String,
    alternate: Option<eda_model::project::Alternate>,
    generic: Option<eda_model::schematic::GenericRatings>,
    catalog: Option<eda_model::schematic::CatalogPart>,
    library: String,
    pub(super) designators: Vec<String>,
    symbol_id: Id,
    footprint_id: Option<Id>,
    fitted: bool,
}
impl Row {
    fn new(s: &ProjectState, l: &assembly::BomLine<'_>, quantity: u32) -> Self {
        let r = bom::line(s, l, quantity);
        let cells = [
            l.designators.join(", "),
            l.value.to_owned(),
            l.footprint.to_owned(),
            if l.fitted {
                r.quantity.to_string()
            } else {
                "DNP".into()
            },
            r.mpn.to_owned(),
            r.supplier.to_owned(),
            r.order.map(|v| v.to_string()).unwrap_or_default(),
            format!("{} {}", r.total.unwrap_or_default(), r.currency),
            r.warnings.len().to_string(),
            if l.fitted { "Yes" } else { "No" }.into(),
        ];
        Self {
            sources: vec![],
            key: RowKey::new(l),
            search: format!("{} {}", cells.join(" "), r.manufacturer).to_lowercase(),
            cells,
            warnings: r.warnings.join("\n"),
            alternate: l.alternate.cloned(),
            generic: l.generic.cloned(),
            catalog: l.catalog.cloned(),
            library: l.library_reference.into(),
            designators: l.designators.clone(),
            symbol_id: l.symbol_id,
            footprint_id: l.footprint_id,
            fitted: l.fitted,
        }
    }
    pub fn line(&self) -> assembly::BomLine<'_> {
        assembly::BomLine {
            occurrences: self.key.occurrences.clone(),
            alternate: self.alternate.as_ref(),
            generic: self.generic.as_ref(),
            catalog: self.catalog.as_ref(),
            library_reference: &self.library,
            value: &self.cells[1],
            footprint: &self.cells[2],
            designators: self.designators.clone(),
            fitted: self.fitted,
            symbol_id: self.symbol_id,
            footprint_id: self.footprint_id,
        }
    }
    fn compare(&self, other: &Self, key: Key) -> std::cmp::Ordering {
        let (a, b) = (&self.cells[key as usize], &other.cells[key as usize]);
        match key {
            Key::Qty | Key::Order | Key::Checks => a.parse::<u64>().ok().cmp(&b.parse().ok()),
            Key::Cost => {
                fn price(s: &str) -> Option<(&str, u128)> {
                    let (amount, currency) = s.split_once(' ')?;
                    Some((currency, amount.replace('.', "").parse().ok()?))
                }
                price(a).cmp(&price(b))
            }
            _ => a.cmp(b),
        }
    }
}
impl Dialog {
    // Layout-only commands preserve computed rows. Never reuse work across a
    // second concurrent commit or a quantity change.
    pub(super) fn layout_changed(&mut self, next: Option<ProjectRevision>) {
        if let (Some(prev), Some(new)) = (self.revision, next)
            && prev.next() == new
        {
            if let Some(r) = self.ready.as_mut().and_then(Arc::get_mut)
                && r.revision == prev
            {
                r.revision = new;
            }
            self.revision = Some(new);
        }
    }
    pub(super) fn review(
        &mut self,
        ui: &mut egui::Ui,
        s: Arc<ProjectState>,
        revision: ProjectRevision,
    ) -> Option<Arc<Review>> {
        let quantity = self.settings.quantity;
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            self.ready = self.worker.take()?.join().ok().map(Arc::new);
        }
        if let Some(r) = &self.ready
            && r.revision == revision
            && r.quantity == quantity
        {
            return Some(r.clone());
        }
        if self.worker.is_none() {
            self.worker = Some(std::thread::spawn(move || {
                let sources: HashMap<_, _> = eda_engine::channels::occurrences(&s.schematic)
                    .map(|(c, id, _)| {
                        (
                            id,
                            (
                                c.id,
                                c.designator.clone(),
                                c.package_id.is_none()
                                    && !c.part_options.locked
                                    && !c.part_options.lock_part,
                            ),
                        )
                    })
                    .collect();
                let rows = assembly::bom_for(
                    &s,
                    assembly::population(&s, eda_model::outputs::Generator::Bom),
                    true,
                )
                .iter()
                .map(|l| {
                    let mut row = Row::new(&s, l, quantity);
                    row.sources = l
                        .occurrences
                        .iter()
                        .filter_map(|id| sources.get(id).cloned())
                        .collect();
                    row.sources.sort_by_key(|(id, name, _)| (name.clone(), *id));
                    row.sources.dedup();
                    row
                })
                .collect();
                Review {
                    revision,
                    quantity,
                    rows,
                    csv: bom::procurement(&s, quantity),
                }
            }));
        }
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Compiling ActiveBOM and checking availability…");
        });
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(25));
        None
    }

    pub(super) fn grid(&mut self, ui: &mut egui::Ui, rows: &[Row], member: bool) -> bool {
        let editing = self.pending_edit();
        let query = self.query.to_lowercase();
        let show = self.settings.show_not_fitted;
        let layout = &mut self.settings.current;
        let visible = |c: &eda_model::bom::Column| c.visible || (c.key == Key::Fitted && show);
        let mut filtered: Vec<_> = rows
            .iter()
            .filter(|r| {
                (show || r.fitted)
                    && r.search.contains(&query)
                    && self.filter.as_ref().is_none_or(|(k, v)| {
                        r.cells[*k as usize]
                            .to_lowercase()
                            .contains(&v.to_lowercase())
                    })
            })
            .collect();
        filtered.sort_by(|a, b| {
            for order in &layout.sort {
                let cmp = a.compare(b, order.key);
                if !cmp.is_eq() {
                    return if order.descending { cmp.reverse() } else { cmp };
                }
            }
            std::cmp::Ordering::Equal
        });
        if !self.initialized {
            self.selected = filtered.first().map(|r| r.key.clone());
            self.initialized = true;
        }
        let hidden = self
            .selected
            .as_ref()
            .is_some_and(|key| !filtered.iter().any(|r| &r.key == key));
        if hidden {
            ui.label("Selection hidden or removed. Clear filters, show Not Fitted or select a visible item.");
        }
        ui.small(format!(
            "{} of {} items · click to sort · Shift-click to sub-sort · right-click for options",
            filtered.len(),
            rows.len()
        ));
        let mut reorder = None;
        egui::ScrollArea::both()
            .id_salt("bom_items")
            .max_height(if member {
                (ui.available_height() * 0.42).clamp(155., 360.)
            } else {
                155.
            })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                ui.horizontal(|ui| {
                    for col in &mut layout.columns {
                        if !visible(col) {
                            continue;
                        }
                        let key = col.key;
                        let mut title = col.title();
                        if let Some((i, sort)) =
                            layout.sort.iter().enumerate().find(|(_, s)| s.key == key)
                        {
                            title = format!(
                                "{}{} {title}",
                                if sort.descending { "Desc " } else { "Asc " },
                                i + 1
                            );
                        }
                        let header = ui
                            .add_sized(
                                [f32::from(col.width) - 8., 23.],
                                egui::Button::new(title)
                                    .truncate()
                                    .sense(egui::Sense::click_and_drag()),
                            )
                            .on_hover_text(format!("{key:?} · drag to move"));
                        if header.clicked() {
                            let desc = layout
                                .sort
                                .iter()
                                .find(|s| s.key == key)
                                .is_some_and(|s| !s.descending);
                            if !ui.input(|i| i.modifiers.shift) {
                                layout.sort.clear();
                            }
                            if let Some(s) = layout.sort.iter_mut().find(|s| s.key == key) {
                                s.descending = desc;
                            } else {
                                layout.sort.push(Sort {
                                    key,
                                    descending: desc,
                                });
                            }
                        }
                        if header.drag_started() {
                            self.drag = Some(key);
                        }
                        if let Some(from) = self.drag
                            && header.contains_pointer()
                            && ui.input(|i| i.pointer.any_released())
                        {
                            reorder = Some((from, key));
                        }
                        let painter = ui.painter().clone();
                        let fit = || {
                            let text = rows
                                .iter()
                                .map(|r| &r.cells[key as usize])
                                .max_by_key(|s| s.chars().count())
                                .cloned()
                                .unwrap_or_default();
                            let measure = |s| {
                                painter
                                    .layout_no_wrap(
                                        s,
                                        egui::FontId::proportional(14.),
                                        Color32::WHITE,
                                    )
                                    .size()
                                    .x
                            };
                            (measure(text).max(measure(col.title())) + 32.).clamp(48., 1200.) as u16
                        };
                        let mut auto = false;
                        header.context_menu(|ui| {
                            if member && ui.button("Rename Column…").clicked() {
                                self.alias = Some((key, col.alias.clone()));
                                ui.close();
                            }
                            if ui.button("Fit Width").clicked() {
                                auto = true;
                                ui.close();
                            }
                            if ui.button("Filter by value…").clicked() {
                                self.filter = Some((key, String::new()));
                                ui.close();
                            }
                            if ui.button("Clear sorting").clicked() {
                                layout.sort.clear();
                                ui.close();
                            }
                        });
                        let (rect, edge) = ui.allocate_exact_size(
                            egui::vec2(8., 23.),
                            egui::Sense::click_and_drag(),
                        );
                        let edge = edge
                            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
                            .on_hover_text("Drag to resize · double-click to fit");
                        ui.painter().vline(
                            rect.center().x,
                            rect.shrink(3.).y_range(),
                            ui.style().interact(&edge).fg_stroke,
                        );
                        if auto || edge.double_clicked() {
                            col.width = fit();
                        } else if edge.dragged() {
                            col.width = (f32::from(col.width) + edge.drag_delta().x)
                                .round()
                                .clamp(48., 1200.) as u16;
                        }
                    }
                });
                for r in filtered {
                    ui.horizontal(|ui| {
                        for c in layout.columns.iter().filter(|c| visible(c)) {
                            let v = &r.cells[c.key as usize];
                            let cell = ui
                                .add_sized(
                                    [f32::from(c.width), 20.],
                                    egui::Button::selectable(
                                        Some(&r.key) == self.selected.as_ref(),
                                        v,
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(if c.key == Key::Checks { &r.warnings } else { v });
                            cell.context_menu(|ui| {
                                ui.menu_button("Operations", |ui| {
                                    if editing {
                                        ui.label("Finish editing before changing components.");
                                    } else if r.alternate.is_some() {
                                        ui.label(
                                            "Change unavailable for alternate purchasing lines.",
                                        );
                                    } else {
                                        ui.label(
                                            "Change one schematic source and all its channels",
                                        );
                                        for (id, name, enabled) in &r.sources {
                                            if ui
                                                .add_enabled(
                                                    *enabled,
                                                    egui::Button::new(format!("Change…  {name}")),
                                                )
                                                .on_hover_text(id.to_string())
                                                .on_disabled_hover_text(
                                                    "Locked or multipart source",
                                                )
                                                .clicked()
                                            {
                                                self.change = Some(*id);
                                                ui.close();
                                            }
                                        }
                                    }
                                });
                            });
                            if cell.clicked() {
                                self.selected = Some(r.key.clone());
                                self.message.clear();
                            }
                        }
                    });
                }
            });
        if ui.input(|i| i.pointer.any_released()) {
            self.drag = None;
        }
        if let Some((from, to)) = reorder {
            let pos = |key| layout.columns.iter().position(|c| c.key == key).unwrap();
            let (a, b) = (pos(from), pos(to));
            let col = layout.columns.remove(a);
            layout.columns.insert(b, col);
        }
        if let Some((key, name)) = &mut self.alias {
            let mut close = false;
            ui.horizontal(|ui| {
                ui.label(format!("Rename Column · {key:?}"));
                ui.text_edit_singleline(name);
                if ui.button("Apply").clicked() {
                    layout
                        .columns
                        .iter_mut()
                        .find(|c| c.key == *key)
                        .unwrap()
                        .alias = name.trim().into();
                    close = true;
                }
                close |= ui.button("Cancel").clicked();
            });
            if close {
                self.alias = None;
            }
        }
        !hidden
    }
}

fn variant_command(job: &eda_model::OutputJob, variant_id: Option<Id>) -> Command {
    if job
        .layout
        .as_ref()
        .is_some_and(|l| l.active.publication.separate)
    {
        Command::EditOutputs {
            edit: eda_engine::outputs::Edit::SetPopulation {
                generator: eda_model::outputs::Generator::Bom,
                variant_id,
            },
        }
    } else {
        Command::SetOutputVariant { variant_id }
    }
}
impl DesktopApp {
    pub(in super::super) fn bom_properties(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.state else { return };
        let Some(b) = &s.active_bom else { return };
        let mut settings = b.settings.clone();
        ui.heading("ActiveBOM Properties");
        if self.bom_editor.draft.is_some() {
            ui.label("Save or cancel the choice before changing settings.");
            return;
        }
        let bom = eda_model::outputs::Generator::Bom;
        let mut variant = s.output_job.population(bom);
        if !s.output_job.id.is_nil() {
            let separate = s
                .output_job
                .layout
                .as_ref()
                .is_some_and(|l| l.active.publication.separate);
            ui.label(if separate {
                "BOM output variant"
            } else {
                "Shared Output Job variant"
            });
            if separate
                && s.output_job
                    .layout
                    .as_ref()
                    .is_some_and(|l| !l.active.rows.contains(&bom))
            {
                ui.label("Add Bill of Materials to this Output Job to choose its variant.");
            } else {
                variants::choice(ui, s, "bom_variant", &mut variant);
                if variant != s.output_job.population(bom) {
                    self.execute(variant_command(&s.output_job, variant));
                    return;
                }
            }
        }
        let d = &mut self.bom_editor;
        if d.revision.is_some_and(|r| self.revision != Some(r)) {
            d.chosen = None;
            d.rename = None;
        }
        ui.label("Production Quantity");
        ui.add(egui::DragValue::new(&mut settings.quantity).range(1..=1_000_000));
        ui.checkbox(&mut settings.show_not_fitted, "Show Not Fitted");
        ui.separator();
        ui.strong("BOM Sets");
        let mut delete = None;
        for (i, set) in settings.sets.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if eye(ui, true).on_hover_text("Apply BOM Set").clicked() {
                        settings.current.clone_from(&set.layout);
                        d.chosen = Some(i);
                        d.alias = None;
                    }
                    if d.rename == Some(i) {
                        ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(90.));
                        if ui.button("OK").clicked() {
                            set.name = d.name.trim().into();
                            d.rename = None;
                            d.name.clear();
                        }
                        if ui.button("Cancel").clicked() {
                            d.rename = None;
                            d.name.clear();
                        }
                    } else if ui
                        .selectable_label(d.chosen == Some(i), &set.name)
                        .on_hover_text("Click again to rename")
                        .clicked()
                    {
                        if d.chosen == Some(i) {
                            d.rename = Some(i);
                            d.name.clone_from(&set.name);
                        }
                        d.chosen = Some(i);
                    }
                    if ui.small_button("Update").clicked() {
                        set.layout.clone_from(&settings.current);
                    }
                    if ui.small_button("Delete").clicked() {
                        delete = Some(i);
                    }
                });
            });
        }
        if let Some(i) = delete {
            settings.sets.remove(i);
            d.chosen = None;
            d.rename = None;
            d.name.clear();
        }
        if d.rename.is_none() {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut d.name)
                        .hint_text("New set name")
                        .desired_width(120.),
                );
                if ui.button("Add").clicked() {
                    let mut name = d.name.trim().to_owned();
                    if name.is_empty() {
                        name = (1..)
                            .map(|n| format!("BOM Set {n}"))
                            .find(|n| !settings.sets.iter().any(|s| s.name.eq_ignore_ascii_case(n)))
                            .unwrap();
                    }
                    settings.sets.push(Set {
                        name,
                        layout: settings.current.clone(),
                    });
                    d.name.clear();
                }
            });
        }
        ui.separator();
        ui.strong("Columns");
        ui.add(egui::TextEdit::singleline(&mut d.columns).hint_text("Search columns…"));
        for c in &mut settings.current.columns {
            if !format!("{:?}", c.key)
                .to_lowercase()
                .contains(&d.columns.to_lowercase())
            {
                continue;
            }
            ui.push_id(c.key as usize, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let forced = c.key == Key::Designators
                        || (c.key == Key::Fitted && settings.show_not_fitted);
                    let visible = forced || c.visible;
                    ui.add_enabled_ui(!forced, |ui| {
                        let toggle = eye(ui, visible)
                            .on_hover_text("Show or hide column")
                            .clicked();
                        if ui
                            .selectable_label(visible, format!("{:?}", c.key))
                            .clicked()
                            || toggle
                        {
                            c.visible = !visible;
                        }
                    });
                    ui.add(
                        egui::DragValue::new(&mut c.width)
                            .range(48..=1200)
                            .suffix(" px"),
                    );
                });
                ui.add(
                    egui::TextEdit::singleline(&mut c.alias)
                        .hint_text("Alias")
                        .desired_width(160.),
                );
            });
        }
        if b.settings != settings {
            if self.execute_result(Command::SetActiveBom {
                settings: Box::new(settings),
            }) {
                self.bom_editor.layout_changed(self.revision);
            } else {
                self.bom_editor.message = self.status.clone();
            }
        }
    }
}

fn eye(ui: &mut egui::Ui, visible: bool) -> egui::Response {
    let response = ui.add_sized([24., 20.], egui::Button::new(""));
    let center = response.rect.center();
    let stroke = ui.style().interact(&response).fg_stroke;
    let paint = ui.painter();
    let points = [
        (-8., 0.),
        (-4., -3.5),
        (0., -4.5),
        (4., -3.5),
        (8., 0.),
        (4., 3.5),
        (0., 4.5),
        (-4., 3.5),
    ]
    .map(|(x, y)| center + egui::vec2(x, y));
    paint.add(egui::Shape::closed_line(points.to_vec(), stroke));
    paint.circle_filled(center, 2.3, stroke.color);
    if !visible {
        paint.line_segment(
            [center - egui::vec2(7., 6.), center + egui::vec2(7., 6.)],
            stroke,
        );
    }
    response
}

#[test]
fn retarget_preserves_draft_owner_and_hidden_selection() {
    let s = eda_engine::fixture::power_io();
    let rows: Vec<_> = assembly::bom_for(&s, None, true)
        .iter()
        .map(|l| Row::new(&s, l, 1))
        .collect();
    let (a, b) = (&rows[0], &rows[1]);
    let mut d = Dialog::default();
    d.retarget(Some(a.key.clone()));
    d.draft = Some((Some(0), bom::blank(&a.line())));
    d.retarget(Some(b.key.clone()));
    assert_eq!(d.selected.as_ref().unwrap().design, a.key.design);
    assert!(matches!(d.draft, Some((Some(0), _))));
    d.draft = None;
    d.retarget(Some(b.key.clone()));
    d.filter = Some((Key::Designators, a.cells[0].clone()));
    egui::__run_test_ui(|ui| assert!(!d.grid(ui, &rows, true)));
    assert!(d.selected.as_ref() == Some(&b.key));
    d.filter = None;
    egui::__run_test_ui(|ui| assert!(d.grid(ui, &rows, true)));
    assert!(d.selected.as_ref() == Some(&b.key));
}

#[test]
fn separate_bom_variant_drives_procurement_without_changing_other_outputs() {
    use eda_engine::{Engine, fixture, outputs::Edit};
    use eda_model::{
        outputs::Generator::*,
        project::{AssemblyVariant, PartVariation},
    };
    let mut s = fixture::power_io();
    let r = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap()
        .id;
    let v = Id::new_v4();
    s.manifest.variants.insert(
        v,
        AssemblyVariant {
            name: "Without R1".into(),
            description: String::new(),
            vary_paste: false,
            parts: [(
                r,
                PartVariation {
                    not_fitted: true,
                    ..Default::default()
                },
            )]
            .into(),
        },
    );
    let mut e = Engine::new(s);
    for edit in [
        Edit::AddJob {
            name: "Separate".into(),
        },
        Edit::Add { generator: Bom },
        Edit::Add {
            generator: PickPlace,
        },
        Edit::SetSeparate { separate: true },
    ] {
        e.execute(e.revision(), Command::EditOutputs { edit })
            .unwrap();
    }
    let csv = bom::procurement(e.snapshot(), 25).unwrap();
    assert!(csv.contains("R1"));
    for variant in [Some(v), None] {
        let cmd = variant_command(&e.snapshot().output_job, variant);
        e.execute(e.revision(), cmd).unwrap();
        let s = e.snapshot();
        assert_eq!(s.output_job.population(Bom), variant);
        assert_eq!(s.output_job.population(PickPlace), None);
        assert_eq!(s.output_job.variant_id, None);
        assert_eq!(
            bom::procurement(s, 25).unwrap().contains("R1"),
            variant.is_none()
        );
    }
}

#[test]
fn costs_sort_by_currency_before_exact_extended_price() {
    let s = eda_engine::fixture::power_io();
    let mut rows = assembly::bom_for(&s, None, true)
        .iter()
        .map(|l| Row::new(&s, l, 1))
        .collect::<Vec<_>>();
    let (first, rest) = rows.split_first_mut().unwrap();
    let second = &mut rest[0];
    first.cells[Key::Cost as usize] = "18446744073709.551615 EUR".into();
    second.cells[Key::Cost as usize] = "0.000001 USD".into();
    assert!(first.compare(second, Key::Cost).is_lt());
    second.cells[Key::Cost as usize] = "18446744073709.551614 EUR".into();
    assert!(first.compare(second, Key::Cost).is_gt());
}
