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
    boards: u32,
    query: String,
    draft: Option<(Option<usize>, Choice)>,
    revision: Option<ProjectRevision>,
    message: String,
    search: bool,
}
#[derive(PartialEq, Eq)]
struct RowKey {
    design: Id,
    designators: Vec<String>,
}
impl RowKey {
    fn new(l: &assembly::BomLine<'_>) -> Self {
        Self {
            design: bom::design_id(l),
            designators: l.designators.clone(),
        }
    }
    fn matches(&self, l: &assembly::BomLine<'_>) -> bool {
        self.designators == l.designators && self.design == bom::design_id(l)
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
impl DesktopApp {
    pub(super) fn bom_dialog(&mut self, ctx: &egui::Context) {
        let (Some(mut d), Some(rev)) = (self.bom.take(), self.revision) else {
            return;
        };
        if self.state.as_ref().is_some_and(|s| s.schematic.id.is_nil()) {
            self.status = "Add a schematic before opening ActiveBOM.".into();
            return;
        }
        if self.sourcing.open {
            self.bom = Some(d);
            return;
        }
        if d.revision.is_some_and(|r| r != rev) {
            d.draft = None;
            d.message = "Project changed. Review the refreshed choices.".into();
            self.sourcing.linked = None;
            self.sourcing.candidate = None;
        }
        let Some(project) = d.project.get(self, rev) else {
            return;
        };
        let s = project.as_ref();
        d.revision = Some(rev);
        d.boards = d.boards.max(1);
        let mut close = false;
        let mut edit = None;
        let lines = assembly::bom_for(
            s,
            assembly::population(s, eda_model::outputs::Generator::Bom),
            true,
        );
        if !lines
            .iter()
            .any(|l| d.selected.as_ref().is_some_and(|key| key.matches(l)))
        {
            d.selected = s
                .schematic
                .components
                .iter()
                .find(|c| Some(c.id) == self.selection.single())
                .and_then(|c| lines.iter().find(|l| l.designators.contains(&c.designator)))
                .or(lines.first())
                .map(RowKey::new);
        }
        let modal = surface::dialog(ctx, "active_bom").show(ctx, |ui| {
            (edit, close) = d.contents(ui, s, &lines, &mut self.sourcing);
        });
        if d.search {
            d.search = false;
            if let Some(l) = lines
                .iter()
                .find(|l| d.selected.as_ref().is_some_and(|key| key.matches(l)))
            {
                self.sourcing.start("");
                self.sourcing.linking = true;
                self.sourcing.set_query(l.value);
            }
        }
        if let Some(edit) = edit
            && let Some(design_id) = d.selected.as_ref().map(|key| key.design)
        {
            if self.execute_result(Command::EditSolutions {
                design_id,
                edit: Box::new(edit),
            }) {
                d.draft = None;
                d.message = "Saved · Undo available".into();
                d.revision = None;
            } else {
                d.message = self.status.clone();
            }
        }
        if !close && !modal.should_close() {
            self.bom = Some(d);
        }
    }
}

impl Dialog {
    fn contents(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        lines: &[assembly::BomLine<'_>],
        browser: &mut sourcing::Browser,
    ) -> (Option<Edit>, bool) {
        let d = self;
        let mut edit = None;
        let mut close = false;
        ui.set_width(870.);
        ui.set_min_height(540.);
        ui.heading("ActiveBOM");
        let checked = bom::check_population(s);
        if let Err(msg) = &checked {
            ui.colored_label(Color32::DARK_RED, msg);
        }
        ui.horizontal(|ui| {
            ui.label(
                assembly::population(s, eda_model::outputs::Generator::Bom)
                    .map_or("Base design", |v| &v.name),
            );
            ui.label("Boards");
            ui.add(egui::DragValue::new(&mut d.boards).range(1..=1000000));
            ui.add(
                egui::TextEdit::singleline(&mut d.query)
                    .hint_text("Designator, value, MPN…")
                    .desired_width(200.),
            );
            if ui
                .add_enabled(checked.is_ok(), egui::Button::new("Export order review…"))
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_file_name("procurement.csv")
                    .save_file()
            {
                d.message = match std::fs::write(path, bom::procurement(s, d.boards)) {
                    Ok(()) => "Saved procurement CSV".into(),
                    Err(e) => e.to_string(),
                };
            }
        });
        if d.draft.is_none() {
            egui::ScrollArea::both()
                .id_salt("items")
                .max_height(160.)
                .show(ui, |ui| {
                    egui::Grid::new("lines").striped(true).show(ui, |ui| {
                        for name in [
                            "Designators",
                            "Value",
                            "Footprint",
                            "Qty",
                            "MPN",
                            "Supplier",
                            "Order",
                            "Cost",
                            "Checks",
                        ] {
                            ui.strong(name);
                        }
                        ui.end_row();
                        for l in lines {
                            let row = bom::line(s, l, d.boards);
                            let refs = l.designators.join(", ");
                            if !format!(
                                "{refs} {} {} {} {}",
                                l.value, l.footprint, row.manufacturer, row.mpn
                            )
                            .to_lowercase()
                            .contains(&d.query.to_lowercase())
                            {
                                continue;
                            }
                            if ui
                                .selectable_label(
                                    d.selected.as_ref().is_some_and(|key| key.matches(l)),
                                    &refs,
                                )
                                .clicked()
                            {
                                d.selected = Some(RowKey::new(l));
                                d.message.clear();
                            }
                            ui.label(l.value);
                            ui.label(l.footprint);
                            ui.label(if l.fitted {
                                row.quantity.to_string()
                            } else {
                                "DNP".into()
                            });
                            ui.label(row.mpn);
                            ui.label(row.supplier);
                            ui.label(row.order.map(|n| n.to_string()).unwrap_or_default());
                            ui.label(format!(
                                "{} {}",
                                row.total.unwrap_or_default(),
                                row.currency
                            ));
                            ui.label(row.warnings.len().to_string())
                                .on_hover_text(row.warnings.join("\n"));
                            ui.end_row();
                        }
                    });
                });
        }
        ui.separator();
        if let Some(l) = lines
            .iter()
            .find(|l| d.selected.as_ref().is_some_and(|key| key.matches(l)))
        {
            let row = bom::line(s, l, d.boards);
            ui.strong(format!(
                "{}   ·   {}   ·   {}",
                l.designators.join(", "),
                l.value,
                l.footprint
            ));
            let r = &row.required;
            ui.small(format!(
                "Required   ±{} ppm   {} mW   {} mV   {} mA   {} ppm/K   {}   ·   0 = unspecified",
                r.tolerance_ppm,
                r.power_mw,
                r.voltage_mv,
                r.current_ma,
                r.tempco_ppm,
                r.construction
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
                                        o.stock
                                            .map(|v| v.to_string())
                                            .unwrap_or_else(|| "?".into()),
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
        }
        if !d.message.is_empty() {
            ui.label(&d.message);
        }
        if ui.button("Close").clicked() {
            close = true;
        }

        (edit, close)
    }
}

#[test]
fn selection_distinguishes_purchase_rows_sharing_a_design() {
    let s = eda_engine::fixture::power_io();
    let mut rows = assembly::bom_for(&s, None, true);
    let mut first = rows.remove(0);
    first.designators = vec!["R1".into()];
    let mut other = assembly::bom_for(&s, None, true).remove(0);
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
