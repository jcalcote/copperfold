use crate::desktop::surface;
mod datasheets;
mod mouser;
use super::*;
use eda_engine::sourcing::digikey::Environment;
use eda_engine::sourcing::{self as catalog, Page, Product, Query, Supplier};
use eda_model::schematic::{CatalogPart, ResistorMount};
use std::sync::mpsc::{Receiver, TryRecvError};

fn digikey_search_url(number: &str) -> Option<String> {
    let number = number.trim();
    if number.is_empty() {
        return None;
    }
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("keywords", number)
        .finish();
    Some(format!("https://www.digikey.com/en/products?{query}"))
}

fn search_digikey_link(ui: &mut egui::Ui, number: &str) {
    if let Some(url) = digikey_search_url(number) {
        ui.hyperlink_to("Search DigiKey", url)
            .on_hover_text(format!("Search for {number} in your browser"));
    }
}

fn filters(ui: &mut egui::Ui, query: &mut Query, tolerance: &mut String, power: &mut String) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Mount");
        ui.selectable_value(&mut query.mount, None, "Any");
        ui.selectable_value(
            &mut query.mount,
            Some(ResistorMount::Surface),
            "Surface mount",
        );
        ui.selectable_value(
            &mut query.mount,
            Some(ResistorMount::Axial),
            "Axial through-hole",
        );
    });
    ui.horizontal_wrapped(|ui| {
        for (label, value, width) in [
            ("Package", &mut query.package, 95.),
            ("Tolerance (%)", tolerance, 45.),
            ("Power (mW)", power, 55.),
        ] {
            ui.label(label);
            ui.add(egui::TextEdit::singleline(value).desired_width(width));
        }
    });
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Source {
    #[default]
    Datasheets,
    Local,
    DigiKey(Environment),
    Mouser,
}

#[derive(Default)]
pub(super) struct Browser {
    owner: Option<(Option<ProjectRevision>, Tab)>,
    pub(super) candidate: Option<eda_model::sourcing::ManufacturerPart>,
    pub(super) linking: bool,
    pub(super) linked: Option<Product>,
    resolving: Option<(eda_engine::generic::Spec, Option<Id>)>,
    matched: bool,
    prior_reselection: bool,
    pub(super) open: bool,
    query: Query,
    distributor: Source,
    mouser: mouser::Search,
    public: datasheets::Search,
    configure_key: bool,
    exact: bool,
    tolerance: String,
    power: String,
    page: Page,
    selected: Option<usize>,
    offer: usize,
    symbol: Option<Id>,
    footprint: Option<Id>,
    confirmed: bool,
    preview: Option<String>,
    message: String,
    pending: Option<Receiver<Result<Page, String>>>,
}
impl Browser {
    pub(super) fn set_query(&mut self, value: &str) {
        self.query.text = value.to_owned();
    }
    pub(super) fn resolve(
        &mut self,
        spec: eda_engine::generic::Spec,
        id: Option<Id>,
        owner: offline::Owner,
        prior_reselection: bool,
    ) {
        self.start(&spec.value);
        self.owner = Some(owner);
        self.prior_reselection = prior_reselection;
        self.distributor = Source::Local;
        self.public.submit_on_open = false;
        self.resolving = Some((spec, id));
    }
    pub(super) fn start(&mut self, text: &str) {
        *self = Self {
            open: true,
            query: Query {
                text: text.into(),
                ..Default::default()
            },
            exact: !text.is_empty() && catalog::resistance(text).is_none(),
            ..Default::default()
        };
        self.public.submit_on_open = !text.trim().is_empty();
    }
    pub(super) fn mouser_key_changed(&mut self) {
        self.mouser = Default::default();
    }
    fn reset_results(&mut self) {
        self.page = Page::default();
        self.selected = None;
        self.pending = None;
        self.message.clear();
    }
    fn search(&mut self, state: &ProjectState, offset: usize) {
        self.reset_results();
        self.query.tolerance_ppm = if self.tolerance.trim().is_empty() {
            None
        } else {
            let Some(v) = catalog::digikey::tolerance(&self.tolerance).filter(|v| *v > 0) else {
                self.message = "Enter a positive tolerance in percent".into();
                return;
            };
            Some(v)
        };
        self.query.power_milliwatts = if self.power.trim().is_empty() {
            None
        } else {
            let Ok(v) = self.power.trim().parse::<u32>() else {
                self.message = "Enter rated power in whole milliwatts".into();
                return;
            };
            Some(v)
        };
        let q = self.query.clone();
        let exact = self.exact;
        if let Source::DigiKey(environment) = self.distributor {
            let (tx, rx) = std::sync::mpsc::channel();
            self.pending = Some(rx);
            std::thread::spawn(move || {
                let result = catalog::digikey::DigiKey::open(environment).and_then(|provider| {
                    if exact {
                        provider.lookup(&q.text)
                    } else {
                        provider.search(&q, offset)
                    }
                });
                let _ = tx.send(result.map_err(|e| format!("{e:#}")));
            });
        } else {
            let mut local = catalog::project_catalog(state);
            for p in catalog::examples().0 {
                catalog::merge_product(&mut local.0, p);
            }
            match if exact {
                local.lookup(&q.text)
            } else {
                local.search(&q, offset)
            } {
                Ok(p) => self.finish(p),
                Err(e) => self.message = e.to_string(),
            }
        }
    }
    fn finish(&mut self, p: Page) {
        self.message = if p.products.is_empty() {
            "No matching fixed resistors".into()
        } else {
            format!("{} manufacturer part(s) on this page", p.products.len())
        };
        if p.skipped > 0 {
            self.message.push_str(&format!(
                " · {} incomplete or unsupported records",
                p.skipped
            ));
        }
        self.page = p;
    }
    fn choose(&mut self, index: usize, state: &ProjectState) {
        self.selected = Some(index);
        let product = &self.page.products[index];
        self.offer = product
            .offers
            .iter()
            .position(|o| o.sku.eq_ignore_ascii_case(self.query.text.trim()))
            .unwrap_or(0);
        let saved = state.symbols.catalog_parts.iter().find(|p| {
            p.resistor == product.resistor
                && p.supplier == product.supplier
                && p.order_code == product.offers[self.offer].sku
        });
        let sample = catalog::examples()
            .0
            .iter()
            .any(|p| p.resistor == product.resistor);
        self.symbol = Some(saved.map_or(catalog::FIXED_SYMBOL_ID, |p| p.symbol_id));
        self.footprint = saved
            .map(|p| p.footprint_id)
            .or_else(|| sample.then(|| catalog::pattern(product.resistor.mount).id));
        self.confirmed = saved.is_some() || sample;
        self.preview = None;
    }
    fn models(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        p: &Product,
    ) -> Option<CatalogPart> {
        let r = &p.resistor;
        ui.label(format!("{} · {} · {}", r.manufacturer, r.mpn, r.package));
        ui.weak(format!("Source · {}", p.source));
        let reference = catalog::pattern(r.mount);
        let mut footprints: Vec<_> = state.footprints.footprints.iter().collect();
        if !footprints.iter().any(|f| f.id == reference.id) {
            footprints.push(&reference);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} order code", p.supplier));
            egui::ComboBox::from_id_salt("order-code")
                .selected_text(&p.offers[self.offer].sku)
                .show_ui(ui, |ui| {
                    for (i, o) in p.offers.iter().enumerate() {
                        ui.selectable_value(
                            &mut self.offer,
                            i,
                            format!("{} · {}", o.sku, o.packing),
                        );
                    }
                });
            let offer = &p.offers[self.offer];
            ui.label(&offer.packing);
            let number =
                if p.supplier.eq_ignore_ascii_case("DigiKey") && !offer.sku.trim().is_empty() {
                    &offer.sku
                } else {
                    &r.mpn
                };
            search_digikey_link(ui, number);
        });
        if let Some((spec, _)) = &mut self.resolving {
            let mut candidate = spec.clone();
            match candidate.match_resistor(r, &p.supplier, &p.offers[self.offer].sku) {
                Ok(()) => {
                    ui.label(
                        "Check lead spacing, voltage and other ratings against the datasheet.",
                    );
                    if ui.button("Use this order code and review…").clicked() {
                        *spec = candidate;
                        self.matched = true;
                    }
                }
                Err(err) => {
                    ui.label(err.to_string());
                }
            }
            return None;
        }
        let prev = (self.symbol, self.footprint);
        let reference_symbol = catalog::resistor_symbol(reference.id);
        let mut symbols: Vec<_> = state.symbols.symbols.iter().collect();
        if !symbols.iter().any(|s| s.id == reference_symbol.id) {
            symbols.push(&reference_symbol);
        }
        egui::ComboBox::from_label("Resistor symbol")
            .selected_text(
                symbols
                    .iter()
                    .find(|s| Some(s.id) == self.symbol)
                    .map_or("Choose symbol", |s| s.name.as_str()),
            )
            .show_ui(ui, |ui| {
                for s in &symbols {
                    if footprints
                        .iter()
                        .any(|fp| catalog::compatible(s, fp, r.mount))
                    {
                        ui.selectable_value(&mut self.symbol, Some(s.id), &s.name);
                    }
                }
            });
        let symbol = symbols.into_iter().find(|s| Some(s.id) == self.symbol)?;
        let options: Vec<_> = footprints
            .into_iter()
            .filter(|f| catalog::compatible(symbol, f, r.mount))
            .collect();
        egui::ComboBox::from_label("PCB footprint")
            .selected_text(
                options
                    .iter()
                    .find(|f| Some(f.id) == self.footprint)
                    .map_or("Unresolved — assign a land pattern", |f| f.name.as_str()),
            )
            .show_ui(ui, |ui| {
                for fp in &options {
                    ui.selectable_value(&mut self.footprint, Some(fp.id), &fp.name);
                }
            });
        if prev != (self.symbol, self.footprint) {
            self.confirmed = false;
            self.preview = None;
        }
        let fp = options.iter().find(|f| Some(f.id) == self.footprint)?;
        let mm = |n: i64| n as f64 * 0.00000254;
        let a = &fp.pads[0];
        let b = &fp.pads[1];
        ui.label(format!(
            "Pad centers {:.2} mm apart",
            (mm(a.position.x) - mm(b.position.x)).hypot(mm(a.position.y) - mm(b.position.y))
        ));
        for pad in &fp.pads {
            let hole = if pad.drill == 0 {
                "surface land".into()
            } else {
                format!("Ø{:.2} mm drill", mm(pad.drill))
            };
            ui.label(format!(
                "Pin {} → pad {}    {:.2} × {:.2} mm · {hole}",
                pad.number,
                pad.number,
                mm(pad.width),
                mm(pad.height)
            ));
        }
        ui.collapsing("Preview symbol and footprint", |ui| {
            super::super::library::preview_models(ui, symbol, fp, &mut self.preview)
        });
        ui.checkbox(
            &mut self.confirmed,
            "Land pattern and terminal mapping verified for this part",
        );
        if ui
            .add_enabled(self.confirmed, egui::Button::new("Place on schematic"))
            .clicked()
        {
            let offer = &p.offers[self.offer];
            let mut part = CatalogPart {
                id: Id::new_v4(),
                resistor: r.clone(),
                supplier: p.supplier.clone(),
                order_code: offer.sku.clone(),
                packing: offer.packing.clone(),
                source: p.source.clone(),
                symbol_id: symbol.id,
                footprint_id: fp.id,
            };
            if let Some(old) = state.symbols.catalog_parts.iter().find(|c| {
                c.resistor == part.resistor
                    && c.supplier == part.supplier
                    && c.order_code == part.order_code
                    && c.symbol_id == part.symbol_id
                    && c.footprint_id == part.footprint_id
            }) {
                part = old.clone();
            }
            return Some(part);
        }
        None
    }
    fn show(
        &mut self,
        ctx: &egui::Context,
        state: &ProjectState,
        can_place: bool,
    ) -> Option<CatalogPart> {
        if !self.open {
            return None;
        }
        let mut open = true;
        let mut placement = None;
        surface::tool("Manufacturer Part Search")
            .open(&mut open)
            .default_width(590.)
            .default_height(635.)
            .vscroll(true)
            .show(ctx, |ui| {
                let old = (
                    self.query.clone(),
                    self.distributor,
                    self.exact,
                    self.tolerance.clone(),
                    self.power.clone(),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label("Source");
                    if self.resolving.is_none() {
                        ui.selectable_value(
                            &mut self.distributor,
                            Source::Datasheets,
                            "Datasheets.md",
                        );
                    }
                    ui.selectable_value(
                        &mut self.distributor,
                        Source::Local,
                        "Project + examples (offline)",
                    );
                    ui.selectable_value(&mut self.distributor, Source::Mouser, "Mouser");
                    #[cfg(feature = "digikey-production")]
                    ui.selectable_value(
                        &mut self.distributor,
                        Source::DigiKey(Environment::Production),
                        "DigiKey production",
                    );
                    ui.selectable_value(
                        &mut self.distributor,
                        Source::DigiKey(Environment::Sandbox),
                        "DigiKey sandbox",
                    );
                });
                if old.1 != self.distributor {
                    self.mouser = Default::default();
                    self.public = Default::default();
                    self.reset_results();
                }
                if ui.button("Clear search").clicked() {
                    self.query = Default::default();
                    self.exact = false;
                    self.tolerance.clear();
                    self.power.clear();
                    self.mouser = Default::default();
                    self.public = Default::default();
                    self.reset_results();
                }
                if self.distributor == Source::Datasheets {
                    self.public.linking = self.linking;
                    self.public.show(ui, &mut self.query.text, can_place);
                    if let Some(p) = self.public.linked.take() {
                        self.candidate = Some(p);
                    }

                    return;
                }
                if self.distributor == Source::Mouser {
                    if let Some(product) =
                        self.mouser
                            .show(ui, &mut self.query.text, state, &mut self.configure_key)
                    {
                        self.distributor = Source::Local;
                        self.query = Query {
                            text: product.resistor.mpn.clone(),
                            ..Default::default()
                        };
                        self.exact = true;
                        self.finish(Page {
                            products: vec![product],
                            ..Default::default()
                        });
                        self.choose(0, state);
                        self.mouser = Default::default();
                    }
                    return;
                }
                if self.distributor == Source::DigiKey(Environment::Sandbox) {
                    ui.weak(
                        "Sandbox uses example data and requires your DigiKey sandbox credentials.",
                    );
                }
                ui.horizontal(|ui| {
                    ui.strong("Fixed resistors");
                    ui.checkbox(&mut self.exact, "Exact part number");
                });
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.query.text)
                        .hint_text("20k, manufacturer part number or DigiKey order code"),
                );
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !self.exact {
                    filters(ui, &mut self.query, &mut self.tolerance, &mut self.power);
                }
                if old
                    != (
                        self.query.clone(),
                        self.distributor,
                        self.exact,
                        self.tolerance.clone(),
                        self.power.clone(),
                    )
                {
                    self.reset_results();
                }
                if ui.button("Search").clicked() || enter {
                    if catalog::resistance(&self.query.text).is_none()
                        && self.query.mount.is_none()
                        && self.query.package.is_empty()
                        && self.tolerance.is_empty()
                        && self.power.is_empty()
                        && !self.query.text.trim().is_empty()
                    {
                        self.exact = true;
                    }
                    self.search(state, 0);
                }
                if let Some(rx) = &self.pending {
                    match rx.try_recv() {
                        Ok(Ok(p)) => {
                            self.pending = None;
                            self.finish(p);
                        }
                        Ok(Err(e)) => {
                            self.pending = None;
                            self.message = e;
                        }
                        Err(TryRecvError::Disconnected) => {
                            self.pending = None;
                            self.message = "Search interrupted".into();
                        }
                        Err(TryRecvError::Empty) => {
                            ui.spinner();
                            ctx.request_repaint_after(Duration::from_millis(100));
                        }
                    }
                }
                ui.label(&self.message);
                let mut selected = None;
                egui::ScrollArea::vertical()
                    .max_height(140.)
                    .show(ui, |ui| {
                        for (i, p) in self.page.products.iter().enumerate() {
                            let r = &p.resistor;
                            if ui
                                .selectable_label(
                                    self.selected == Some(i),
                                    format!(
                                        "{} {}   ·   {}   ·   ±{}%   ·   {} mW   ·   {}",
                                        r.manufacturer,
                                        r.mpn,
                                        r.value_label(),
                                        r.tolerance_ppm as f64 / 1e4,
                                        r.power_milliwatts,
                                        r.package
                                    ),
                                )
                                .clicked()
                            {
                                selected = Some(i);
                            }
                        }
                    });
                if let Some(index) = selected {
                    self.choose(index, state);
                }
                if let Some(next) = self.page.next
                    && ui.button("Next page").clicked()
                {
                    self.search(state, next);
                }
                if let Some(p) = self.selected.map(|i| self.page.products[i].clone()) {
                    ui.separator();
                    if self.linking {
                        if ui.button("Add Part Choice…").clicked() {
                            self.linked = Some(p);
                        }
                    } else {
                        placement = self.models(ui, state, &p);
                    }
                }
            });
        if self.resolving.is_some()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            open = false;
        }
        self.open = open && self.linked.is_none() && self.candidate.is_none();
        if !self.open {
            self.owner = None;
            self.pending = None;
            self.public = Default::default();
            self.mouser = Default::default();
        }
        placement
    }
}
impl DesktopApp {
    pub(super) fn supplier_dialog(&mut self, ctx: &egui::Context) {
        if !self.sourcing.open {
            return;
        }
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let owner = (self.revision, self.tab);
        if self
            .sourcing
            .owner
            .is_some_and(|previous| previous != owner)
            || self
                .sourcing
                .resolving
                .as_ref()
                .is_some_and(|(_, id)| id.is_some() && *id != self.selection.single())
        {
            self.sourcing = Default::default();
            self.status = "Project or document changed. Search and review the part again.".into();
            return;
        }
        self.sourcing.owner = Some(owner);
        let placement = self.sourcing.show(
            ctx,
            state,
            self.tab.is_schematic() && self.documents.tabs.contains(&self.tab),
        );
        if (!self.sourcing.open || self.sourcing.matched)
            && let Some((spec, id)) = self.sourcing.resolving.take()
        {
            self.sourcing.open = false;
            self.offline.edit(spec, id, owner);
            self.offline.reselected_order =
                self.sourcing.matched || self.sourcing.prior_reselection;
            return;
        }
        if let Some((part, unit, place, value)) = self.sourcing.public.acquired.take() {
            let fp = part.footprint.id;
            if self.acquire_model(part, fp, unit) {
                if let Some(value) = value {
                    self.value = value;
                }
                self.sourcing.open = false;
                if place {
                    self.placement_paused = false;
                    self.tool = Tool::Component;
                    self.status = format!("Click the schematic to place {}", self.value);
                }
            }
            return;
        }
        if std::mem::take(&mut self.sourcing.configure_key) {
            self.open_supplier_preferences();
            return;
        }
        if let Some(p) = placement {
            if !self.tab.is_schematic() || !self.documents.tabs.contains(&self.tab) {
                self.status = "Open a schematic to place this part".into();
                return;
            }
            if !state.symbols.catalog_parts.contains(&p)
                && !self.execute_result(Command::AcquireResistor {
                    part: Box::new(p.clone()),
                })
            {
                return;
            }
            self.sourcing.open = false;
            self.select_catalog_part(&p, true);
        }
    }
    pub(super) fn select_catalog_part(&mut self, p: &CatalogPart, place: bool) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let designator = next_designator(
            state,
            self.documents
                .full_schematic
                .as_ref()
                .unwrap_or(&state.schematic),
            p.symbol_id,
        );

        self.cancel_foreign();
        self.offline.pending = None;
        self.offline.pending_owner = Some((self.revision, self.tab));
        if self.placement_catalog != Some(p.id) {
            self.placement_options = Default::default();
        }
        self.preview_pin = None;
        self.symbol = Some(p.symbol_id);
        self.placement_footprint = Some(p.footprint_id);
        self.placement_catalog = Some(p.id);
        self.placement_package = None;
        self.placement_paused = false;
        self.preview_rotation = 0;
        self.preview_mirrored = false;
        self.designator = designator;
        self.value = p.resistor.value_label();
        self.selection.replace(None);
        if !place {
            return;
        }
        self.tool = Tool::Component;
        self.status = format!("Click the schematic to place {}", p.resistor.mpn);
    }
}

#[cfg(test)]
mod browser_links {
    use super::digikey_search_url;

    #[test]
    fn digikey_search_preserves_orderable_suffixes_in_one_query_value() {
        let url = digikey_search_url("  MCP6H01T-E/LT+A&B#1  ").unwrap();
        assert_eq!(
            url,
            "https://www.digikey.com/en/products?keywords=MCP6H01T-E%2FLT%2BA%26B%231"
        );
        assert!(digikey_search_url("  ").is_none());
    }
}
