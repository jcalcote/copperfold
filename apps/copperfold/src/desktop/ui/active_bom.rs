use super::*;
use crate::desktop::surface;
use eda_engine::{
    active_bom::{self as bom, Edit},
    assembly,
};
use eda_model::sourcing::*;

#[derive(Default)]
pub(super) struct Dialog {
    project: library_updates::ProjectView,
    selected: Option<RowKey>,
    settings: Settings,
    initial: Option<Id>,
    initialized: bool,
    columns: String,
    name: String,
    rename: Option<usize>,
    chosen: Option<usize>,
    alias: Option<(Key, String)>,
    filter: Option<(Key, String)>,
    drag: Option<Key>,
    worker: Option<std::thread::JoinHandle<Review>>,
    ready: Option<std::sync::Arc<Review>>,
    export: Option<std::path::PathBuf>,
    query: String,
    draft: Option<(Option<usize>, Choice)>,
    revision: Option<ProjectRevision>,
    message: String,
    search: bool,
}
impl Dialog {
    pub(super) fn pending_edit(&self) -> bool {
        self.draft.is_some() || self.alias.is_some() || self.rename.is_some()
    }
}
#[derive(Clone, PartialEq, Eq)]
struct RowKey {
    design: Id,
    occurrences: Vec<Id>,
}
impl RowKey {
    fn new(l: &assembly::BomLine<'_>) -> Self {
        Self {
            design: bom::design_id(l),
            occurrences: l.occurrences.clone(),
        }
    }
    #[cfg(test)]
    fn matches(&self, l: &assembly::BomLine<'_>) -> bool {
        self.occurrences == l.occurrences && self.design == bom::design_id(l)
    }
}
fn field(ui: &mut egui::Ui, label: &str, s: &mut String) {
    ui.label(label);
    ui.add_sized([175., 20.], egui::TextEdit::singleline(s));
}
fn draft(ui: &mut egui::Ui, l: &assembly::BomLine<'_>, c: &mut Choice) {
    let p = &mut c.part;
    ui.horizontal(|ui| {
        ui.checkbox(&mut c.project_only, "Project Manufacturer Link")
            .on_hover_text("Leave clear for a reusable Part Choice");
        egui::ComboBox::from_label("Lifecycle")
            .selected_text(format!("{:?}", p.lifecycle))
            .show_ui(ui, |ui| {
                for v in [
                    Lifecycle::Unknown,
                    Lifecycle::Active,
                    Lifecycle::Nrnd,
                    Lifecycle::Obsolete,
                ] {
                    ui.selectable_value(&mut p.lifecycle, v, format!("{v:?}"));
                }
            });
    });
    egui::Grid::new("part").num_columns(4).show(ui, |ui| {
        field(ui, "Manufacturer", &mut p.manufacturer);
        field(ui, "MPN", &mut p.mpn);
        ui.end_row();
        field(ui, "Datasheet / source", &mut p.document);
        field(ui, "Drawing revision", &mut p.revision);
        ui.end_row();
        field(ui, "Page", &mut p.page);
        field(ui, "Notes", &mut p.notes);
        ui.end_row();
        field(ui, "Value", &mut p.value);
        field(ui, "Assigned footprint", &mut p.package);
        ui.end_row();
        field(ui, "Construction", &mut p.ratings.construction);
    });
    ui.horizontal_wrapped(|ui| {
        for (label, v) in [
            ("± ppm", &mut p.ratings.tolerance_ppm),
            ("mW", &mut p.ratings.power_mw),
            ("mV", &mut p.ratings.voltage_mv),
            ("mA", &mut p.ratings.current_ma),
            ("ppm/K", &mut p.ratings.tempco_ppm),
        ] {
            ui.label(label);
            ui.add(egui::DragValue::new(v));
        }
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut p.pin_map_checked, "Pin mapping and polarity checked");
        ui.checkbox(&mut p.fit_checked, "Lands, height and fit checked");
    });
    for msg in bom::blockers(l, p) {
        ui.colored_label(Color32::ORANGE, msg);
    }
    ui.separator();
    let mut remove = None;
    for (i, o) in c.offers.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal_wrapped(|ui| {
                field(ui, "Supplier", &mut o.supplier);
                field(ui, "Order code", &mut o.order_code);
                if ui.button("Remove offer").clicked() {
                    remove = Some(i);
                }
            });
            ui.horizontal_wrapped(|ui| {
                field(ui, "Packing", &mut o.packing);
                ui.label("MOQ");
                ui.add(egui::DragValue::new(&mut o.minimum));
                ui.label("Multiple");
                ui.add(egui::DragValue::new(&mut o.multiple));
                let mut known = o.stock.is_some();
                if ui.checkbox(&mut known, "Stock").changed() {
                    o.stock = known.then_some(0);
                }
                if let Some(stock) = o.stock.as_mut() {
                    ui.add(egui::DragValue::new(stock));
                }
            });
            ui.horizontal_wrapped(|ui| {
                let mut known = o.unit_micros.is_some();
                if ui.checkbox(&mut known, "Unit price").changed() {
                    o.unit_micros = known.then_some(0);
                }
                if let Some(amount) = o.unit_micros.as_mut() {
                    let mut value = *amount as f64 / 1e6;
                    if ui
                        .add(
                            egui::DragValue::new(&mut value)
                                .speed(0.001)
                                .fixed_decimals(6)
                                .range(0.0..=1e9),
                        )
                        .changed()
                    {
                        *amount = (value * 1e6).round() as u64;
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut o.currency)
                            .desired_width(40.)
                            .hint_text("USD"),
                    );
                }
                field(ui, "Observed", &mut o.observed);
                field(ui, "Source", &mut o.source);
            });
            ui.separator();
        });
    }
    if let Some(i) = remove {
        c.offers.remove(i);
    }
    if ui.button("Add supplier offer").clicked() {
        c.offers.push(Offer {
            minimum: 1,
            multiple: 1,
            ..Default::default()
        });
    }
}
use eda_model::bom::{Key, Set, Settings, Sort};
mod grid;
use grid::Review;
mod creation;
pub(super) use creation::Creation;

impl DesktopApp {
    pub(super) fn open_bom(&mut self) {
        if self.document_id(Tab::Bom).is_some() {
            if let Some(id) = self.selection.single() {
                self.bom_editor.initial = Some(id);
            }
            self.select_tab(Tab::Bom);
        } else {
            self.bom = Some(Dialog {
                initial: self.selection.single(),
                ..Default::default()
            })
        }
    }
    pub(super) fn bom_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.bom.take() else { return };
        if self.state.as_ref().is_some_and(|s| s.active_bom.is_some()) {
            self.open_bom();
            return;
        }
        if self.sourcing.open {
            self.bom = Some(d);
            return;
        }
        let mut close = false;
        let modal = surface::dialog(ctx, "active_bom").show(ctx, |ui| {
            ui.set_width(870.);
            ui.set_min_height(520.);
            ui.heading("ActiveBOM · Temporary order review");
            self.show_bom(ui, &mut d, false);
            close = ui.button("Close").clicked();
        });
        if !close && !modal.should_close() {
            self.bom = Some(d);
        }
    }
    pub(super) fn bom_editor(&mut self, ui: &mut egui::Ui) {
        let mut d = std::mem::take(&mut self.bom_editor);
        egui::ScrollArea::both()
            .id_salt("ActiveBOM")
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(640.));
                ui.heading("ActiveBOM");
                if !self.sourcing.open {
                    self.show_bom(ui, &mut d, true);
                }
            });
        self.bom_editor = d;
    }
    fn show_bom(&mut self, ui: &mut egui::Ui, d: &mut Dialog, member: bool) {
        let Some(rev) = self.revision else { return };
        if d.revision.is_some_and(|r| r != rev) {
            d.draft = None;
            d.alias = None;
            d.rename = None;
            d.chosen = None;
            d.message = "Project changed. Review the refreshed choices.".into();
            self.sourcing.linked = None;
            self.sourcing.candidate = None;
        }
        let Some(project) = d.project.get(self, rev) else {
            return;
        };
        let s = project.as_ref();
        d.revision = Some(rev);
        if let Some(b) = &s.active_bom {
            d.settings.clone_from(&b.settings);
        }
        let checked = bom::check_population(s);
        if let Err(msg) = &checked {
            ui.colored_label(Color32::ORANGE, msg);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "Output variant · {}",
                assembly::population(s, eda_model::outputs::Generator::Bom)
                    .map_or("Base design", |v| &v.name)
            ));
            ui.label("Production Quantity");
            ui.add_enabled(
                d.draft.is_none(),
                egui::DragValue::new(&mut d.settings.quantity).range(1..=1_000_000),
            );
            ui.add_enabled(
                d.draft.is_none(),
                egui::Checkbox::new(&mut d.settings.show_not_fitted, "Show Not Fitted"),
            );
        });
        if self.documents.dirty.contains(&s.symbols.id)
            && ui
                .button("Save Part Choices · Symbol Library")
                .on_hover_text("Save all pending symbol library edits independently of ActiveBOM")
                .clicked()
        {
            self.request(Operation::SaveDocument {
                document_id: s.symbols.id,
            });
            d.message = self.status.clone();
            return;
        }
        let before = s.active_bom.as_ref().map(|b| &b.settings);
        let ready = d.review(ui, project.clone(), rev);
        if let Some(data) = ready {
            let rows = &data.rows;
            if let Some(id) = d.initial.take() {
                let physical = s
                    .schematic
                    .components
                    .iter()
                    .find(|c| c.id == id)
                    .map_or(id, |c| c.physical_id());
                d.retarget(
                    rows.iter()
                        .find(|r| r.key.occurrences.contains(&physical))
                        .map(|r| r.key.clone()),
                );
            }
            let mut selection_visible = true;
            if rows.is_empty() {
                ui.label("No BOM items. Place a component on a schematic to populate ActiveBOM.");
            }
            if d.draft.is_none() {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut d.query)
                            .hint_text("Search items…")
                            .desired_width(148.),
                    );
                    if let Some((key, v)) = &mut d.filter {
                        ui.label(format!("{key:?} contains"));
                        ui.add(egui::TextEdit::singleline(v).desired_width(90.));
                    }
                    if ui.button("Clear filters").clicked() {
                        d.query.clear();
                        d.filter = None;
                    }
                    if ui
                        .add_enabled(
                            checked.is_ok() && !rows.is_empty(),
                            egui::Button::new("Export order review…"),
                        )
                        .on_hover_text("All fitted rows, regardless of filters")
                        .clicked()
                    {
                        d.export = rfd::FileDialog::new()
                            .set_file_name("procurement.csv")
                            .add_filter("CSV", &["csv"])
                            .save_file();
                    }
                });
                selection_visible = d.grid(ui, rows, member);
            }
            if selection_visible
                && let Some(r) = rows.iter().find(|r| Some(&r.key) == d.selected.as_ref())
            {
                let l = r.line();
                let edit = d.solutions(ui, s, &l, &mut self.sourcing);
                if d.search {
                    d.search = false;
                    self.sourcing.start("");
                    self.sourcing.linking = true;
                    self.sourcing.set_query(l.value);
                }
                if let Some(edit) = edit {
                    if self.execute_result(Command::EditSolutions {
                        design_id: r.key.design,
                        edit: Box::new(edit),
                    }) {
                        d.draft = None;
                        d.message =
                            "Part Choices changed · Save Symbol Library to keep approvals.".into();
                        d.revision = None;
                    } else {
                        d.message = self.status.clone();
                    }
                }
            }
            if let Some(path) = d.export.take() {
                d.message = match self.client.request(Operation::BomSnapshot) {
                    Ok(r)
                        if r.error_code.is_none()
                            && r.project_revision == rev
                            && before.is_none_or(|b| b == &d.settings)
                            && path
                                .extension()
                                .is_some_and(|x| x.eq_ignore_ascii_case("csv")) =>
                    {
                        match std::fs::write(path, &data.csv) {
                            Ok(()) => "Saved procurement CSV · all fitted rows".into(),
                            Err(e) => e.to_string(),
                        }
                    }
                    Ok(r) => r.error_message.unwrap_or_else(|| {
                        "Review current data and retry with a .csv file.".into()
                    }),
                    Err(e) => e.to_string(),
                }
            }
        }
        if before.is_some_and(|b| b != &d.settings) {
            if self.execute_result(Command::SetActiveBom {
                settings: Box::new(d.settings.clone()),
            }) {
                d.layout_changed(self.revision);
            } else {
                d.message = self.status.clone();
            }
        }
        if !d.message.is_empty() {
            ui.label(&d.message);
        }
    }
}
impl Dialog {
    fn retarget(&mut self, requested: Option<RowKey>) {
        if self.draft.is_some() {
            self.message =
                "Save or cancel the current Part Choice before selecting another item.".into();
            return;
        }
        self.initialized = true;
        self.selected = requested;
        if self.selected.is_none() {
            self.message =
                "Selected component has no order row. Select an item to review its choices.".into();
        }
    }
    fn solutions(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        l: &assembly::BomLine<'_>,
        browser: &mut sourcing::Browser,
    ) -> Option<Edit> {
        let d = self;
        let mut edit = None;
        ui.separator();
        let row = bom::line(s, l, d.settings.quantity);
        ui.strong(format!(
            "{}   ·   {}   ·   {}",
            l.designators.join(", "),
            l.value,
            l.footprint
        ));
        let r = &row.required;
        ui.small(format!(
            "Required   ±{} ppm   {} mW   {} mV   {} mA   {} ppm/K   {}   ·   0 = unspecified",
            r.tolerance_ppm, r.power_mw, r.voltage_mv, r.current_ma, r.tempco_ppm, r.construction
        ));
        if let Some(p) = browser.linked.take() {
            d.draft = Some((None, bom::from_product(l, &p)));
        }
        if let Some(mut p) = browser.candidate.take() {
            p.package = l.footprint.into();
            d.draft = Some((
                None,
                Choice {
                    part: p,
                    ..Default::default()
                },
            ));
        }
        if let Some((index, c)) = &mut d.draft {
            egui::ScrollArea::vertical()
                .id_salt("edit")
                .max_height(395.)
                .show(ui, |ui| draft(ui, l, c));
            ui.horizontal(|ui| {
                if ui.button("Save choice").clicked() {
                    edit = Some(Edit::Save {
                        index: *index,
                        choice: Box::new(c.clone()),
                    });
                }
                ui.label("Approval is a separate step.");
            });
            if ui.button("Cancel edit").clicked() {
                d.draft = None;
                d.message.clear();
            }
        } else {
            ui.colored_label(Color32::ORANGE, row.warnings.join(" · "));
            ui.horizontal(|ui| {
                if ui.button("Add Part Choice…").clicked() {
                    d.draft = Some((None, bom::blank(l)));
                }
                if ui.button("Add Manufacturer Link…").clicked() {
                    let mut c = bom::blank(l);
                    c.project_only = true;
                    d.draft = Some((None, c));
                }
                if ui.button("Manufacturer Part Search…").clicked() {
                    d.search = true;
                }
            });
            if !l.fitted {
                ui.small("Not Fitted · excluded from orders.");
            } else if let Some(a) = l.alternate {
                ui.small(format!(
                    "Variant alternate · {} {} · ranking does not override this selection.",
                    a.manufacturer, a.mpn
                ));
            } else {
                ui.small(
                    "Uses the first approved choice unless the variant specifies an alternate.",
                );
            }
            ui.small("Offers use recorded stock and extended cost in a common currency. Verify quotes before ordering.");
            egui::ScrollArea::vertical()
                .id_salt("choices")
                .max_height(215.)
                .show(ui, |ui| {
                    for (i, c) in row
                        .solutions
                        .into_iter()
                        .flat_map(|g| &g.choices)
                        .enumerate()
                    {
                        let p = &c.part;
                        ui.push_id(i, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(format!(
                                    "{}. {} {} · {:?}",
                                    i + 1,
                                    p.manufacturer,
                                    p.mpn,
                                    p.lifecycle
                                ));
                                ui.label(if c.project_only {
                                    "Manufacturer Link"
                                } else {
                                    "Part Choice"
                                });
                                if ui.button("Edit…").clicked() {
                                    d.draft = Some((Some(i), c.clone()));
                                }
                                if row.reviews[i].is_empty() {
                                    ui.label("Approved");
                                    if i > 0 && ui.button("Prefer").clicked() {
                                        edit = Some(Edit::Prefer { index: i });
                                    }
                                    if ui.button("Withdraw").clicked() {
                                        edit = Some(Edit::Withdraw { index: i });
                                    }
                                } else if ui
                                    .add_enabled(
                                        bom::blockers(l, p).is_empty(),
                                        egui::Button::new("Approve"),
                                    )
                                    .clicked()
                                {
                                    edit = Some(Edit::Approve { index: i });
                                }
                                if ui.button("Remove").clicked() {
                                    edit = Some(Edit::Remove { index: i });
                                }
                            });
                            if !row.reviews[i].is_empty() {
                                ui.colored_label(Color32::ORANGE, row.reviews[i].join(" · "));
                            }
                            if p.document.starts_with("https://") {
                                ui.hyperlink_to("Source", &p.document);
                            } else {
                                ui.label(&p.document);
                            }
                            for o in &c.offers {
                                ui.small(format!(
                                    "{}  {}  {}  ·  stock {}  ·  {} {}  ·  {}",
                                    o.supplier,
                                    o.order_code,
                                    o.packing,
                                    o.stock.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
                                    o.unit_micros
                                        .map(|v| bom::money(v.into()))
                                        .unwrap_or_default(),
                                    o.currency,
                                    o.observed
                                ));
                            }
                        });
                    }
                });
        }
        edit
    }
}
#[test]
fn selection_distinguishes_purchase_rows_sharing_a_design() {
    let s = eda_engine::fixture::power_io();
    let mut rows = assembly::bom_for(&s, None, true);
    let mut first = rows.remove(0);
    first.designators = vec!["R1".into()];
    let mut other = assembly::bom_for(&s, None, true).remove(0);
    other.occurrences = vec![Id::new_v4()];
    other.designators = vec!["R2X".into()];
    assert_eq!(bom::design_id(&first), bom::design_id(&other));
    let key = RowKey::new(&other);
    assert!(!key.matches(&first));
    assert!(key.matches(&other));
    assert_eq!(
        [first, other]
            .iter()
            .find(|l| key.matches(l))
            .unwrap()
            .designators,
        ["R2X"]
    );
}
