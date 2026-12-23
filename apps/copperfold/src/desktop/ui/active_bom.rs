use super::*;
use crate::desktop::surface;
use eda_engine::{
    active_bom::{self as bom, Edit},
    assembly,
};
use eda_model::sourcing::*;

#[derive(Default)]
pub(super) struct Dialog {
    change: Option<Id>,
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
    prices: Vec<String>,
    revision: Option<ProjectRevision>,
    message: String,
    search: bool,
    search_target: Option<(ProjectRevision, RowKey)>,
    supplier_link: Option<(ProjectRevision, Id, eda_engine::sourcing::Product)>,
}
impl Dialog {
    fn clear_draft(&mut self) {
        self.draft = None;
        self.prices.clear();
    }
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
    ui.add_sized([175., 20.], egui::TextEdit::singleline(s).id_salt(label));
}
fn parse_price(text: &str) -> Option<u64> {
    let (whole, fraction) = text.trim().split_once('.').unwrap_or((text.trim(), ""));
    if (whole.is_empty() && fraction.is_empty())
        || fraction.len() > 6
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let whole = if whole.is_empty() {
        0
    } else {
        whole.parse::<u64>().ok()?
    };
    let micros = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<u64>().ok()? * 10u64.pow(6 - fraction.len() as u32)
    };
    whole.checked_mul(1_000_000)?.checked_add(micros)
}

fn draft(
    ui: &mut egui::Ui,
    l: &assembly::BomLine<'_>,
    c: &mut Choice,
    prices: &mut Vec<String>,
) -> bool {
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
    let mut valid = true;
    prices.extend(c.offers[prices.len()..].iter().map(|o| {
        o.unit_micros
            .map(|n| bom::money(n.into()))
            .unwrap_or_default()
    }));
    for (i, o) in c.offers.iter_mut().enumerate() {
        let price_id = ui.make_persistent_id(("offer price", i));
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
                    prices[i] = if known { bom::money(0) } else { String::new() };
                }
                if let Some(amount) = o.unit_micros.as_mut() {
                    ui.add(
                        egui::TextEdit::singleline(&mut prices[i])
                            .id(price_id)
                            .desired_width(180.),
                    );
                    if let Some(value) = parse_price(&prices[i]) {
                        *amount = value;
                    } else {
                        valid = false;
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut o.currency)
                            .id_salt("currency")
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
        prices.remove(i);
    }
    if ui.button("Add supplier offer").clicked() {
        c.offers.push(Offer {
            minimum: 1,
            multiple: 1,
            ..Default::default()
        });
    }
    valid
}
use eda_model::bom::{Key, Set, Settings, Sort};
mod export;
mod grid;
use grid::Review;
mod creation;
pub(super) use creation::Creation;

impl DesktopApp {
    pub(super) fn open_bom(&mut self) {
        self.review_component(self.selection.single(), None);
    }
    pub(super) fn review_component(
        &mut self,
        initial: Option<Id>,
        product: Option<eda_engine::sourcing::Product>,
    ) {
        let supplier_link = self
            .revision
            .zip(initial)
            .zip(product)
            .map(|((r, id), p)| (r, id, p));
        if self.document_id(Tab::Bom).is_some() {
            self.select_tab(Tab::Bom);
            if self.tab == Tab::Bom && initial.is_some() {
                self.bom_editor.initial = initial;
                self.bom_editor.supplier_link = supplier_link;
            }
        } else {
            self.bom = Some(Dialog {
                initial,
                supplier_link,
                ..Default::default()
            })
        }
    }
    pub(super) fn bom_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.bom.take() else { return };
        if d.draft.is_none() && self.state.as_ref().is_some_and(|s| s.active_bom.is_some()) {
            self.open_bom();
            return;
        }
        if self.sourcing.open || self.library_updates.is_some() {
            self.bom = Some(d);
            return;
        }
        let mut close = false;
        let modal = surface::dialog(ctx, "active_bom").show(ctx, |ui| {
            ui.set_width(870.);
            ui.set_min_height(520.);
            ui.heading("ActiveBOM · Temporary order review");
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 120.).max(260.))
                .show(ui, |ui| {
                    ui.set_width(850.);
                    self.show_bom(ui, &mut d, false);
                });
            close = ui.button("Close").clicked();
        });
        close |= modal.should_close();
        if close && d.draft.is_some() {
            d.message = "Save choice or Cancel edit before closing.".into();
            self.bom = Some(d);
        } else if !close {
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
            if let Some((_, choice)) = &d.draft {
                ui.colored_label(Color32::ORANGE, "Project changed. This draft cannot be applied to refreshed rows. Copy any needed values before discarding it.");
                egui::ScrollArea::vertical()
                    .max_height(320.)
                    .show(ui, |ui| {
                        for (i, price) in d.prices.iter().enumerate().filter(|(_, p)| !p.is_empty())
                        {
                            ui.label(format!("Offer {} · entered price {price}", i + 1));
                        }
                        ui.monospace(serde_json::to_string_pretty(choice).unwrap_or_default());
                    });
                if ui.button("Discard stale draft and refresh").clicked() {
                    d.clear_draft();
                }
                return;
            }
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
        if bom::missing_population(s) {
            ui.colored_label(
                Color32::ORANGE,
                "Missing BOM variant. Choose a valid output variant before reviewing choices.",
            );
            return;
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
                let target = rows.iter().find(|r| r.key.occurrences.contains(&physical));
                if d.draft.is_none() {
                    d.query.clear();
                    d.filter = None;
                }
                let pending = d.supplier_link.take();
                d.retarget(target.map(|r| r.key.clone()));
                if let Some((owner, source, product)) = pending
                    && d.draft.is_none()
                    && let Some(r) = target
                {
                    if owner == rev && source == id {
                        d.link_product(s, &r.line(), &product);
                    } else {
                        d.message =
                            "Project changed. Search and review the supplier link again.".into();
                    }
                }
            }
            if let Some((owner, key)) = d.search_target.take() {
                let linked = self.sourcing.linked.take();
                let candidate = self.sourcing.candidate.take();
                if owner == rev
                    && Some(&key) == d.selected.as_ref()
                    && d.draft.is_none()
                    && let Some(target) = rows.iter().find(|r| r.key == key)
                {
                    let l = target.line();
                    if let Some(p) = linked {
                        d.draft = Some((None, bom::from_product(&l, &p)));
                    } else if let Some(mut part) = candidate {
                        part.package = l.footprint.into();
                        d.draft = Some((
                            None,
                            Choice {
                                part,
                                ..Default::default()
                            },
                        ));
                    }
                } else {
                    d.message = "Target changed. Search and review the part again.".into();
                }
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
                        if d.export.is_none() {
                            d.message = "Export canceled.".into();
                        }
                    }
                });
                selection_visible = d.grid(ui, rows, member);
                if let Some(id) = d.change.take() {
                    self.open_updates(Some(id));
                    return;
                }
            }
            if selection_visible
                && let Some(r) = rows.iter().find(|r| Some(&r.key) == d.selected.as_ref())
            {
                let l = r.line();
                let shared = rows
                    .iter()
                    .filter(|other| other.key.design == r.key.design)
                    .flat_map(|other| other.designators.iter().cloned())
                    .collect::<Vec<_>>();
                ui.label(format!("Choices and approvals apply to this design across variants · matching instances here: {}",shared.join(", ")));
                let edit = d.solutions(ui, s, &l);
                if d.search {
                    d.search = false;
                    d.search_target = Some((rev, r.key.clone()));
                    self.sourcing.start("");
                    self.sourcing.linking = true;
                    self.sourcing.set_query(l.value);
                }
                if let Some(edit) = edit {
                    if self.execute_result(Command::EditSolutions {
                        design_id: r.key.design,
                        edit: Box::new(edit),
                    }) {
                        d.clear_draft();
                        d.message =
                            "Part Choices changed · Save Symbol Library to keep approvals.".into();
                        d.revision = None;
                    } else {
                        d.message = self.status.clone();
                    }
                }
            }
            if let Some(path) = d.export.take() {
                d.message = if before.is_some_and(|b| b != &d.settings) {
                    "Review changed settings and retry.".into()
                } else {
                    match export::save(self, &path, &data, rev) {
                        Ok(()) => "Saved procurement CSV · all fitted rows".into(),
                        Err(e) => format!("CSV not saved · {e:#}"),
                    }
                };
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
    fn link_product(
        &mut self,
        s: &ProjectState,
        l: &assembly::BomLine<'_>,
        p: &eda_engine::sourcing::Product,
    ) {
        let mut draft = bom::from_product(l, p);
        if let Some((i, existing)) = bom::group(s, bom::design_id(l)).and_then(|g| {
            g.choices.iter().enumerate().find(|(_, c)| {
                c.part
                    .manufacturer
                    .eq_ignore_ascii_case(&draft.part.manufacturer)
                    && c.part.mpn == draft.part.mpn
            })
        }) {
            let mut choice = existing.clone();
            for o in draft.offers {
                if !choice.offers.iter().any(|old| {
                    old.supplier.eq_ignore_ascii_case(&o.supplier) && old.order_code == o.order_code
                }) {
                    choice.offers.push(o);
                }
            }
            self.message = if choice.offers.len() == existing.offers.len() {
                "Already linked. Review or edit the existing offer.".into()
            } else {
                "Review the additional supplier offer before saving.".into()
            };
            self.draft = Some((Some(i), choice));
        } else {
            draft.project_only = true;
            self.message.clear();
            self.draft = Some((None, draft));
        }
    }
    fn solutions(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        l: &assembly::BomLine<'_>,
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
        if let Some((index, c)) = &mut d.draft {
            let valid = egui::ScrollArea::vertical()
                .id_salt("edit")
                .max_height(395.)
                .show(ui, |ui| draft(ui, l, c, &mut d.prices))
                .inner;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(valid, egui::Button::new("Save choice"))
                    .on_disabled_hover_text("Correct invalid unit prices before saving.")
                    .clicked()
                {
                    edit = Some(Edit::Save {
                        index: *index,
                        choice: Box::new(c.clone()),
                    });
                }
                ui.label("Approval is a separate step.");
            });
            // Keep validation below the scroll area so typing never moves its fields.
            if let Some(i) = c
                .offers
                .iter()
                .zip(&d.prices)
                .position(|(o, price)| o.unit_micros.is_some() && parse_price(price).is_none())
            {
                warning(
                    ui,
                    format!(
                        "Offer {} · Enter 0 to 18446744073709.551615 with up to six decimal places.",
                        i + 1
                    ),
                );
            } else if c.offers.iter().any(|o| o.unit_micros == Some(0)) {
                warning(ui, "A zero price is unavailable for cost comparison.");
            } else {
                ui.label("Use up to six decimal places for unit prices.");
            }
            if ui.button("Cancel edit").clicked() {
                d.clear_draft();
                d.message.clear();
            }
        } else {
            if !row.warnings.is_empty() {
                warning(ui, row.warnings.join(" · "));
            }
            if row.solutions.is_none_or(|g| g.choices.is_empty()) {
                ui.label(
                    "Add a manufacturer and drawing, check pins and fit, then save and approve.",
                );
            }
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
            ui.small("Stock priority: sufficient, unknown, insufficient. Then priced offers, lowest comparable total and input order. Edit to refresh observations.");
            let selected = bom::selected(s, l);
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
                            comparison(
                                ui,
                                c,
                                &row,
                                selected.is_some_and(|active| std::ptr::eq(active, c)),
                            );
                        });
                    }
                });
        }
        edit
    }
}
fn warning(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    // The horizontally scrollable editor can be much wider than its viewport.
    let width = (ui.clip_rect().right() - ui.next_widget_position().x - 20.)
        .clamp(1., ui.available_width().max(1.));
    ui.scope(|ui| {
        ui.set_width(width);
        ui.add(egui::Label::new(egui::RichText::new(text.into()).color(Color32::ORANGE)).wrap())
    })
    .inner
}

fn comparison(ui: &mut egui::Ui, c: &Choice, row: &bom::Line<'_>, selected: bool) {
    if selected && row.fitted {
        ui.strong("Selected manufacturer");
    }
    if c.offers.is_empty() {
        ui.label("Edit to add a supplier offer.");
    }
    if bom::mixed_currencies(c) {
        ui.colored_label(
            Color32::ORANGE,
            "Mixed currencies · input order breaks stock ties between priced offers.",
        );
    }
    let best = bom::best_offer(c, row.quantity);
    for o in &c.offers {
        let winner = best.is_some_and(|x| std::ptr::eq(o, x)) && row.fitted;
        let order = bom::order_quantity(o, row.quantity).filter(|_| row.fitted);
        let stock = o.stock.map_or_else(
            || "unknown".into(),
            |n| {
                format!(
                    "{n} {}",
                    if order.is_some_and(|q| q > u64::from(n)) {
                        "insufficient"
                    } else {
                        ""
                    }
                )
            },
        );
        let unit = match o.unit_micros {
            None => "unknown".into(),
            Some(0) => "zero · unavailable".into(),
            Some(n) => bom::money(n.into()),
        };
        let total = bom::extended(o, row.quantity)
            .map(bom::money)
            .unwrap_or_else(|| "—".into());
        ui.group(|ui| {
            ui.strong(format!(
                "{}{} · {}  {}",
                if winner { "Best offer · " } else { "" },
                o.supplier,
                o.order_code,
                o.packing
            ));
            ui.label(format!(
                "Demand {} · MOQ {} · multiple {} · stock {} · order {} · unit {} {} · total {} {}",
                row.quantity,
                o.minimum.max(1),
                o.multiple.max(1),
                stock,
                order.map_or_else(|| "—".into(), |n| n.to_string()),
                unit,
                o.currency,
                total,
                o.currency
            ));
            ui.small(format!("Observed {} · source {}", o.observed, o.source));
        });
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

#[test]
fn supplier_result_appends_only_new_codes_to_the_matching_choice_draft() {
    let mut s = eda_engine::fixture::power_io();
    let mut product = eda_engine::sourcing::examples().0.remove(0);
    product.offers.truncate(1);
    let line = assembly::bom_for(&s, None, true).remove(0);
    let mut d = Dialog::default();
    d.link_product(&s, &line, &product);
    let (index, mut choice) = d.draft.take().unwrap();
    assert!(index.is_none() && choice.project_only);
    choice.project_only = false;
    choice.part.notes = "Engineering notes".into();
    choice.offers[0].source = "Updated".into();
    s.symbols.solutions.push(Solutions {
        id: bom::design_id(&line),
        revision: 1,
        choices: vec![choice.clone()],
    });
    let line = assembly::bom_for(&s, None, true).remove(0);
    d.link_product(&s, &line, &product);
    assert_eq!(d.draft.take(), Some((Some(0), choice.clone())));
    product.offers[0].sku = "Different".into();
    d.link_product(&s, &line, &product);
    let (index, updated) = d.draft.take().unwrap();
    assert_eq!(index, Some(0));
    assert_eq!(updated.part, choice.part);
    assert!(!updated.project_only);
    assert_eq!(updated.offers.len(), 2);
    assert_eq!(updated.offers[0], choice.offers[0]);
    assert_eq!(updated.offers[1].order_code, "Different");
    assert_eq!(s.symbols.solutions[0].choices[0], choice);
}

#[test]
fn price_draft_preserves_exact_micros_and_blocks_invalid_input() {
    let s = eda_engine::fixture::power_io();
    let l = assembly::bom_for(&s, None, true).remove(0);
    let mut choice = bom::blank(&l);
    let mut prices = vec![];
    for amount in [1, 999_999_999_999_999_999, u64::MAX] {
        choice.offers.push(Offer {
            unit_micros: Some(amount),
            ..Default::default()
        });
    }
    let before = choice.clone();
    let ctx = egui::Context::default();
    let render = |choice: &mut Choice, prices: &mut Vec<String>| {
        let mut valid = false;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            valid = draft(ui, &l, choice, prices);
        });
        output.textures_delta.clear();
        valid
    };
    assert!(render(&mut choice, &mut prices));
    assert_eq!(before, choice);
    assert_eq!(
        prices,
        ["0.000001", "999999999999.999999", "18446744073709.551615"]
    );
    for invalid in [
        "",
        "-1",
        "1e2",
        ".",
        "1.0000001",
        "18446744073709.551616",
        "999999999999999999999999",
    ] {
        prices[0] = invalid.into();
        assert!(!render(&mut choice, &mut prices));
        assert_eq!(choice, before);
    }
    prices[0] = ".01".into();
    assert!(render(&mut choice, &mut prices));
    assert_eq!(choice.offers[0].unit_micros, Some(10_000));
}

#[test]
fn second_offer_price_keeps_focus_through_zero_and_invalid_input() {
    let s = eda_engine::fixture::power_io();
    let line = assembly::bom_for(&s, None, true).remove(0);
    let mut choice = bom::blank(&line);
    choice.offers = vec![
        Offer {
            unit_micros: Some(123),
            ..Default::default()
        };
        2
    ];
    let mut prices = vec![];
    let ctx = egui::Context::default();
    let mut frame = |events: Vec<egui::Event>, focus: bool| {
        let mut valid = false;
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let id = ui.make_persistent_id(("offer price", 1usize));
                if focus {
                    ui.memory_mut(|m| m.request_focus(id));
                }
                valid = draft(ui, &line, &mut choice, &mut prices);
                assert!(ui.memory(|m| m.has_focus(id)));
            },
        );
        output.textures_delta.clear();
        (prices[1].clone(), valid)
    };
    frame(vec![], true);
    let select = || egui::Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    for input in ["0.0123456", "0", "123"] {
        frame(vec![select()], false);
        let mut expected = String::new();
        for ch in input.chars() {
            expected.push(ch);
            let (actual, valid) = frame(vec![egui::Event::Text(ch.to_string())], false);
            assert_eq!(actual, expected);
            assert_eq!(valid, expected != "0.0123456");
        }
    }
}

#[test]
fn order_warning_wraps_inside_clipped_editor() {
    let ctx = egui::Context::default();
    for visible in [390., 620.] {
        let mut output=ctx.run_ui(Default::default(),|ui|{
            ui.set_width(1100.);
            let mut clip=ui.clip_rect();
            clip.max.x=clip.min.x+visible;
            ui.set_clip_rect(clip);
            let response=warning(ui,"Mixed currencies · input priority for equally available priced offers · Manual observation · refresh stock and price in Edit");
            assert!(response.rect.right()<=clip.right());
            assert!(response.rect.height()>ui.text_style_height(&egui::TextStyle::Body));
        });
        output.textures_delta.clear();
    }
}
