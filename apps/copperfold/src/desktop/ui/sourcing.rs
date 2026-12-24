use crate::desktop::surface;
mod datasheets;
use eda_engine::simulation::discovery::Device;
use simulation_filter::{Filter, indicator};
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

pub(super) fn search_field(ui: &mut egui::Ui, text: &mut String, hint: &str) -> egui::Response {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.), Sense::hover());
        let center = rect.center() - Vec2::splat(2.);
        let stroke = Stroke::new(1.4, ui.visuals().text_color());
        ui.painter().circle_stroke(center, 4., stroke);
        ui.painter()
            .line_segment([center + Vec2::splat(3.), rect.right_bottom()], stroke);
        ui.add(
            egui::TextEdit::singleline(text)
                .desired_width(ui.available_width() - 10.)
                .hint_text(hint),
        )
    })
    .inner
}

fn result_header(ui: &mut egui::Ui) {
    if ui.available_width() < 225. {
        ui.strong("Manufacturer Part");
        ui.separator();
        return;
    }
    ui.columns(2, |cols| {
        cols[0].strong("Manufacturer Part");
        cols[1].strong("Description");
    });
    ui.separator();
}

fn result_row(
    ui: &mut egui::Ui,
    selected: bool,
    number: &str,
    maker: &str,
    description: &str,
    compact: bool,
    coverage: simulation_filter::Coverage,
) -> egui::Response {
    let tooltip = format!("{number}\n{maker}\n{description}");
    let bg = ui.painter().add(egui::Shape::Noop);
    let narrow = ui.available_width() < 225.;
    let row = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 1.;
        if narrow {
            ui.horizontal_wrapped(|ui| {
                indicator(ui, coverage);
                ui.strong(number);
            });
            if !compact {
                ui.label(maker);
            }
            if !description.is_empty() {
                ui.label(description);
            }
            return;
        }
        ui.columns(2, |cols| {
            cols[0].horizontal(|ui| {
                indicator(ui, coverage);
                ui.add(
                    egui::Label::new(egui::RichText::new(number).strong())
                        .truncate()
                        .sense(Sense::hover()),
                );
            });
            if !compact {
                cols[0].add(egui::Label::new(maker).truncate().sense(Sense::hover()));
            }
            cols[1].add(egui::Label::new(description).wrap().sense(Sense::hover()));
        });
    });
    let rect = row.response.rect;
    let response = ui.interact(rect, row.response.id.with("part"), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, response.enabled(), selected, &tooltip)
    });
    if selected || response.hovered() || response.has_focus() {
        let color = if selected {
            ui.visuals().selection.bg_fill
        } else {
            ui.visuals().widgets.hovered.bg_fill
        };
        ui.painter()
            .set(bg, egui::Shape::rect_filled(rect, 0., color));
    }
    if !narrow {
        ui.painter().vline(
            rect.center().x,
            rect.y_range(),
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
    }
    let availability = match coverage {
        simulation_filter::Coverage::Yes => "Has Simulation · acquired model",
        simulation_filter::Coverage::No => "No simulation model",
        simulation_filter::Coverage::Unknown => "Simulation availability unknown",
    };
    response.on_hover_text(format!("{tooltip}\n{availability}"))
}

fn details(ui: &mut egui::Ui, expanded: &mut bool) -> bool {
    ui.separator();
    if ui
        .selectable_label(false, if *expanded { "- Details" } else { "+ Details" })
        .clicked()
    {
        *expanded = !*expanded;
    }
    *expanded
}

fn filters(ui: &mut egui::Ui, query: &mut Query, tolerance: &mut String, power: &mut String) {
    ui.collapsing("Filters", |ui| {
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
        let fields = [
            ("Package", &mut query.package, 95.),
            ("Tolerance (%)", &mut *tolerance, 45.),
            ("Power (mW)", &mut *power, 55.),
        ];
        if ui.available_width() < 205. {
            for (label, value, _) in fields {
                ui.label(label);
                ui.add(
                    egui::TextEdit::singleline(value)
                        .desired_width((ui.available_width() - 12.).max(36.)),
                );
            }
        } else {
            egui::Grid::new("resistor filters")
                .num_columns(2)
                .show(ui, |ui| {
                    for (label, value, width) in fields {
                        ui.label(label);
                        ui.add(egui::TextEdit::singleline(value).desired_width(width));
                        ui.end_row();
                    }
                });
        }
    });
    ui.horizontal_wrapped(|ui| {
        if let Some(m) = query.mount
            && ui
                .button(match m {
                    ResistorMount::Surface => "Surface ×",
                    ResistorMount::Axial => "Axial ×",
                })
                .clicked()
        {
            query.mount = None;
        }
        for (label, value) in [
            ("Package", &mut query.package),
            ("Tolerance %", tolerance),
            ("Power mW", power),
        ] {
            if !value.is_empty() && ui.button(format!("{label} {value} ×")).clicked() {
                value.clear();
            }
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
    generated: GeneratedChoice,
    simulation: Filter,
    owner: Option<offline::Owner>,
    pub(super) placing: Option<Id>,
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
    offsets: Vec<usize>,
    expanded: bool,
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
        self.offsets.clear();
        self.page = Page::default();
        self.selected = None;
        self.pending = None;
        self.message.clear();
    }
    fn search(&mut self, state: &ProjectState, offset: usize) {
        let mut offsets = std::mem::take(&mut self.offsets);
        self.reset_results();
        if offset > 0 {
            offsets.retain(|v| *v < offset);
            self.offsets = offsets;
        }
        self.offsets.push(offset);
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
            "No matching fixed resistors. Clear filters or try 20k.".into()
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
        self.expanded = true;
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
        if self.resolving.is_none()
            && self
                .generated
                .show(ui, &self.simulation.index, &Device::resistor(r))
        {
            return None;
        }
        let reference = catalog::pattern(r.mount);
        let mut footprints: Vec<_> = state.footprints.footprints.iter().collect();
        if !footprints.iter().any(|f| f.id == reference.id) {
            footprints.push(&reference);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} order code", p.supplier));
            egui::ComboBox::from_id_salt("order-code")
                .wrap()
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
        let mut symbols: Vec<_> = state
            .symbols
            .symbols
            .iter()
            .filter(|s| !s.simulation_only())
            .collect();
        if !symbols.iter().any(|s| s.id == reference_symbol.id) {
            symbols.push(&reference_symbol);
        }
        ui.label("Resistor symbol");
        egui::ComboBox::from_id_salt("Resistor symbol")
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
        ui.label("PCB footprint");
        egui::ComboBox::from_id_salt("PCB footprint")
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
                "Pin {} to pad {}    {:.2} × {:.2} mm · {hole}",
                pad.number,
                pad.number,
                mm(pad.width),
                mm(pad.height)
            ));
        }
        let preview = if ui.available_width() < 225. {
            "Preview models"
        } else {
            "Preview symbol and footprint"
        };
        ui.collapsing(preview, |ui| {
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
    fn show(&mut self, ctx: &egui::Context, state: &ProjectState) {
        let mut open = true;
        surface::tool("Manufacturer Part Search")
            .open(&mut open)
            .default_width(590.)
            .default_height(635.)
            .vscroll(true)
            .show(ctx, |ui| {
                self.contents(ui, state, false);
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
    }
    fn contents(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        can_place: bool,
    ) -> Option<CatalogPart> {
        // Both hosts scroll vertically. Reserve full height for wrapped rows.
        ui.set_max_height(f32::INFINITY);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        let mut placement = None;
        let old = (
            self.query.clone(),
            self.distributor,
            self.exact,
            self.tolerance.clone(),
            self.power.clone(),
        );
        let clear = ui
            .horizontal_wrapped(|ui| {
                let sources = [
                    (Source::Datasheets, "Datasheets.md"),
                    (Source::Local, "Project + examples (offline)"),
                    (Source::Mouser, "Mouser"),
                    #[cfg(feature = "digikey-production")]
                    (
                        Source::DigiKey(Environment::Production),
                        "DigiKey production",
                    ),
                    (Source::DigiKey(Environment::Sandbox), "DigiKey sandbox"),
                ];
                egui::ComboBox::from_id_salt("Source")
                    .width((ui.available_width() - 65.).max(100.))
                    .selected_text(
                        sources
                            .iter()
                            .find(|(s, _)| *s == self.distributor)
                            .map_or("Source", |(_, name)| *name),
                    )
                    .show_ui(ui, |ui| {
                        for (source, name) in sources {
                            if source != Source::Datasheets || self.resolving.is_none() {
                                ui.selectable_value(&mut self.distributor, source, name);
                            }
                        }
                    });
                ui.button("Clear").clicked()
            })
            .inner;
        if old.1 != self.distributor || clear {
            let text = if clear {
                String::new()
            } else {
                std::mem::take(&mut self.query.text)
            };
            self.query = Query {
                text,
                ..Default::default()
            };
            self.simulation.clear();
            self.exact = false;
            self.tolerance.clear();
            self.power.clear();
            self.mouser = Default::default();
            self.public = Default::default();
            self.reset_results();
        }
        if self.distributor == Source::Datasheets {
            self.public.generated.enabled = self.generated.enabled;
            self.public.simulation.index = self.simulation.index.clone();
            self.public.linking = self.linking;
            self.public.show(ui, &mut self.query.text, can_place);
            if let Some(p) = self.public.linked.take() {
                self.candidate = Some(p);
            }

            return None;
        }
        if self.distributor == Source::Mouser {
            self.mouser.simulation.index = self.simulation.index.clone();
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
            return None;
        }
        if self.distributor == Source::DigiKey(Environment::Sandbox) {
            ui.weak("Sandbox uses example data and requires your DigiKey sandbox credentials.");
        }
        let field = search_field(ui, &mut self.query.text, "20k, part number or order code");
        let submit = ui
            .horizontal_wrapped(|ui| {
                let submit = ui.button("Search").clicked();
                ui.checkbox(&mut self.exact, "Exact part number");
                submit
            })
            .inner;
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
        if submit || enter {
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
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                }
            }
        }
        let mut selected = None;
        let coverage = self
            .page
            .products
            .iter()
            .map(|p| self.simulation.supplier(&Device::resistor(&p.resistor)))
            .collect::<Vec<_>>();
        self.simulation.show(ui, coverage.iter().copied(), false);
        if self
            .selected
            .is_some_and(|i| coverage.get(i).is_none_or(|c| !self.simulation.allows(*c)))
        {
            self.selected = None;
            self.confirmed = false;
            self.preview = None;
        }
        if !self.page.products.is_empty() {
            result_header(ui);
            let examples = catalog::examples();
            egui::ScrollArea::vertical()
                .id_salt("offline-results")
                .max_height(
                    (ui.available_height().min(ui.clip_rect().height()) - 100.).clamp(120., 370.),
                )
                .show(ui, |ui| {
                    for (i, p) in self.page.products.iter().enumerate() {
                        if !self.simulation.allows(coverage[i]) {
                            continue;
                        }
                        let r = &p.resistor;
                        let mut description = format!(
                            "{} · ±{}% · {} mW · {}",
                            r.value_label(),
                            r.tolerance_ppm as f64 / 1e4,
                            r.power_milliwatts,
                            r.package
                        );
                        if state
                            .symbols
                            .catalog_parts
                            .iter()
                            .any(|part| part.resistor == *r)
                        {
                            description.push_str(" · Project models");
                        } else if self.distributor == Source::Local
                            && examples.0.iter().any(|example| example.resistor == *r)
                        {
                            description.push_str(" · Example models");
                        }
                        if result_row(
                            ui,
                            self.selected == Some(i),
                            &r.mpn,
                            &r.manufacturer,
                            &description,
                            false,
                            coverage[i],
                        )
                        .clicked()
                        {
                            selected = Some(i);
                        }
                    }
                });
        }
        let visible = self.simulation.visible_count(&coverage);
        if visible != coverage.len() {
            ui.weak(format!(
                "{visible} of {} manufacturer parts shown · {} incomplete or unsupported records",
                coverage.len(),
                self.page.skipped
            ));
        } else {
            ui.weak(&self.message);
        }
        if self.offsets.len() > 1 && ui.button("Previous page").clicked() {
            self.search(state, self.offsets[self.offsets.len() - 2]);
            return None;
        }
        if let Some(index) = selected {
            self.choose(index, state);
        }
        if let Some(next) = self.page.next
            && ui.button("Next page").clicked()
        {
            self.search(state, next);
        }
        if let Some(p) = self.selected.map(|i| self.page.products[i].clone())
            && details(ui, &mut self.expanded)
        {
            ui.separator();
            if self.linking {
                if ui.button("Add Part Choice…").clicked() {
                    self.linked = Some(p);
                }
            } else {
                placement = self.models(ui, state, &p);
            }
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
        self.sourcing.simulation.index = self.simulation.library.index.clone();
        self.sourcing.show(ctx, state);
        if (!self.sourcing.open || self.sourcing.matched)
            && let Some((spec, id)) = self.sourcing.resolving.take()
        {
            self.sourcing.open = false;
            self.offline.edit(spec, id, owner);
            self.offline.reselected_order =
                self.sourcing.matched || self.sourcing.prior_reselection;
            return;
        }
        if std::mem::take(&mut self.sourcing.configure_key) {
            self.open_supplier_preferences();
        }
    }
    pub(super) fn search_manufacturer(&mut self) {
        self.manufacturer.start(&self.component_search);
        self.manufacturer.owner = Some((self.revision, self.tab));
        self.reveal(PanelTab::Manufacturer);
    }
    pub(super) fn sync_manufacturer(&mut self, open: bool) {
        if self.tool != Tool::Component || self.symbol != self.manufacturer.placing {
            self.manufacturer.placing = None;
        }
        if !open
            || self
                .manufacturer
                .owner
                .is_some_and(|previous| previous != (self.revision, self.tab))
        {
            if self.manufacturer.placing.is_some() {
                self.placement_paused = false;
                self.tool = Tool::Select;
                self.status = "Placement canceled".into();
            }
            let source = self.manufacturer.distributor;
            self.manufacturer = Browser {
                distributor: source,
                ..Default::default()
            };
        }
    }
    pub(super) fn advance_manufacturer(&mut self, previous: offline::Owner) {
        if self.manufacturer.placing.is_some()
            && self.manufacturer.owner == Some(previous)
            && self.revision == previous.0.map(ProjectRevision::next)
        {
            self.manufacturer.owner = Some((self.revision, self.tab));
            self.manufacturer.placing = self.symbol;
        }
    }
    pub(super) fn manufacturer_panel(&mut self, ui: &mut egui::Ui) {
        self.sync_manufacturer(true);
        self.manufacturer.generated.enabled = self.preferences.generate_symbol;
        // set_max_height resets the vertical cursor. Apply before either section.
        ui.set_max_width((ui.available_width() - 8.).max(90.));
        ui.set_max_height(f32::INFINITY);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        self.acquired_models(ui);
        ui.separator();
        let Some(state) = self.state.as_ref() else {
            return;
        };
        self.manufacturer.owner = Some((self.revision, self.tab));
        self.simulation.library.activate(ui);
        self.manufacturer.simulation.index = self.simulation.library.index.clone();
        let prior_selection = self.manufacturer.selected;
        // Keep the provider's scrolling region local so its height reset
        // cannot move the cursor back above the acquired-model section.
        let placement = ui
            .scope(|ui| {
                self.manufacturer.contents(
                    ui,
                    state,
                    self.tab.is_schematic() && self.documents.tabs.contains(&self.tab),
                )
            })
            .inner;
        if let Some(s) = self
            .manufacturer
            .generated
            .chosen
            .take()
            .or_else(|| self.manufacturer.public.generated.chosen.take())
        {
            let name = s.name.clone();
            self.begin_virtual(s, name, None, None);
            return;
        }
        if prior_selection.is_some()
            && self.manufacturer.selected.is_none()
            && self.manufacturer.placing.take().is_some()
        {
            self.placement_paused = false;
            self.tool = Tool::Select;
            self.status = "Selection changed · placement canceled".into();
        }
        if let Some(index) = self.manufacturer.selected
            && let Some(product) = self.manufacturer.page.products.get(index)
            && let Some(offer) = product.offers.get(self.manufacturer.offer)
        {
            let target = self
                .selection
                .single()
                .filter(|_| self.tab.is_schematic())
                .and_then(|id| state.schematic.components.iter().find(|c| c.id == id));
            if let Some(c) = target {
                ui.label(format!(
                    "Review {} for {} · {}",
                    offer.sku, c.designator, c.value
                ));
            }
            if ui
                .add_enabled(target.is_some(), egui::Button::new("Add Supplier Link…"))
                .on_disabled_hover_text(
                    "Select one placed schematic component to review this offer.",
                )
                .on_hover_text(format!(
                    "Review {} {} for the selected design",
                    product.supplier, offer.sku
                ))
                .clicked()
            {
                let mut link = product.clone();
                link.offers = vec![offer.clone()];
                self.review_component(target.map(|c| c.id), Some(link));
                return;
            }
        }
        if let Some((part, unit, place, value)) = self.manufacturer.public.acquired.take() {
            let fp = part.footprint.id;
            if self.acquire_model(part, fp, unit) {
                if let Some(value) = value {
                    self.value = value;
                }
                self.manufacturer.owner = Some((self.revision, self.tab));
                if place {
                    self.manufacturer.placing = self.symbol;
                    self.placement_paused = false;
                    self.tool = Tool::Component;
                    self.status = format!("Click the schematic to place {}", self.value);
                }
            }
            return;
        }
        if std::mem::take(&mut self.manufacturer.configure_key) {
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
            self.select_catalog_part(&p, true);
            self.manufacturer.owner = Some((self.revision, self.tab));
            self.manufacturer.placing = self.symbol;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resistor_resolution_preserves_draft_and_drops_changed_owner() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("choice.edaproj");
        let state = eda_engine::fixture::power_io();
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.select_tab(Tab::Schematic);
        let id = Some(state.schematic.components[0].id);
        app.selection.replace(id);
        let owner = (app.revision, app.tab);
        let mut spec = eda_engine::generic::search("20k 0603").remove(0);
        spec.ratings.order_code = "old".into();
        let ctx = egui::Context::default();
        let frame = |app: &mut DesktopApp, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1024., 850.))),
                    events,
                    ..Default::default()
                },
                |ui| app.supplier_dialog(ui.ctx()),
            );
            out.textures_delta.clear();
            out.shapes.into_iter().find_map(|s| match s.shape {
                egui::Shape::Text(t) if t.galley.text().starts_with("Use this order") => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
        };
        app.sourcing.resolve(spec.clone(), id, owner, true);
        app.search_manufacturer();
        app.sync_manufacturer(false);
        frame(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        assert!(app.offline.reselected_order);
        app.offline.assert_resolution(id, "old");
        app.offline.clear_draft();
        app.sourcing.resolve(spec.clone(), id, owner, false);
        app.sourcing.search(&state, 0);
        app.sourcing.choose(0, &state);
        let sku = app.sourcing.page.products[0].offers[0].sku.clone();
        frame(&mut app, vec![]);
        let pos = frame(&mut app, vec![]).expect("matching offer");
        let click = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(&mut app, vec![egui::Event::PointerMoved(pos), click(true)]);
        frame(&mut app, vec![click(false)]);
        assert!(app.offline.reselected_order);
        app.offline.assert_resolution(id, &sku);
        app.offline.clear_draft();
        app.sourcing.resolve(spec, id, owner, true);
        app.search_manufacturer();
        let (tx, rx) = std::sync::mpsc::channel();
        app.manufacturer.pending = Some(rx);
        app.tab = Tab::Pcb;
        app.sync_manufacturer(true);
        frame(&mut app, vec![]);
        assert!(tx.send(Ok(Page::default())).is_err());
        assert!(app.sourcing.resolving.is_none() && !app.sourcing.open);
        assert!(app.manufacturer.owner.is_none());
    }

    #[test]
    fn minimum_width_offline_inspection() {
        let state = eda_engine::fixture::power_io();
        let mut browser = Browser {
            distributor: Source::Local,
            ..Default::default()
        };
        browser.set_query("20k");
        browser.search(&state, 0);
        browser.choose(1, &state);
        let ctx = egui::Context::default();
        ctx.memory_mut(|m| m.set_everything_is_visible(true));
        let mut labels = std::collections::HashMap::new();
        for _ in 0..4 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(152., 810.))),
                    ..Default::default()
                },
                |ui| {
                    egui::ScrollArea::both()
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            ui.set_max_width(144.);
                            ui.style_mut().animation_time = 0.;
                            ui.set_max_height(810.);
                            browser.contents(ui, &state, true);
                            assert!(ui.min_rect().width() <= 145., "{:?}", ui.min_rect());
                        });
                },
            );
            out.textures_delta.clear();
            labels.clear();
            for shape in out.shapes {
                if let egui::Shape::Text(t) = shape.shape {
                    labels.insert(
                        t.galley.text().to_owned(),
                        Rect::from_min_size(t.pos, t.galley.size()),
                    );
                }
            }
        }
        let mut previous = f32::NEG_INFINITY;
        for prefix in [
            "Pin 1 to pad",
            "Pin 2 to pad",
            "Preview models",
            "Schematic symbol",
            "Footprint · top",
            "Land pattern",
            "Place on schematic",
        ] {
            let rect = labels
                .iter()
                .find(|(s, _)| s.starts_with(prefix))
                .unwrap_or_else(|| panic!("Missing {prefix}: {labels:?}"))
                .1;
            assert!(rect.top() >= previous, "{prefix} overlaps: {labels:?}");
            previous = rect.bottom();
        }
        assert!(previous <= 810.);
    }

    #[test]
    fn component_enter_follows_focus() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("enter.edaproj");
        let state = eda_engine::fixture::power_io();
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.select_tab(Tab::Schematic);
        let symbol = &state.symbols.symbols[0];
        app.component_source = 1;
        app.component_search = symbol.name.clone();
        app.open_parts();
        let ctx = egui::Context::default();
        let frame = |app: &mut DesktopApp, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 800.))),
                    events,
                    ..Default::default()
                },
                |ui| app.component_browser(ui),
            );
            out.textures_delta.clear();
            out.shapes.into_iter().find_map(|s| match s.shape {
                egui::Shape::Text(t) if t.galley.text() == symbol.name && t.pos.y > 72. => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
        };
        let enter = |pressed| egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Default::default(),
        };
        frame(&mut app, vec![]);
        frame(&mut app, vec![enter(true)]);
        assert_eq!(app.manufacturer.query.text, symbol.name);
        assert!(app.manufacturer.public.submit_on_open);
        assert!(app.tool == Tool::Select);
        app.sync_manufacturer(false);
        let pos = frame(&mut app, vec![enter(false)]).unwrap();
        let click = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(&mut app, vec![egui::Event::PointerMoved(pos), click(true)]);
        frame(&mut app, vec![click(false)]);
        frame(&mut app, vec![enter(true)]);
        assert_eq!(app.symbol, Some(symbol.id));
        assert!(app.tool == Tool::Component);
        assert!(!app.manufacturer.public.submit_on_open);
        app.component_search = "no-such-project-result".into();
        frame(&mut app, vec![enter(false)]);
        assert!(app.tool == Tool::Select, "Hidden placement must cancel");
        app.tool = Tool::Component;
        frame(&mut app, vec![]);
        assert!(
            app.tool == Tool::Component,
            "An unrelated placement must remain active"
        );
    }
}

/// An exact acquired model is still a choice, even under the generation
/// preference. An incomplete search result does not assert availability.
#[derive(Default)]
struct GeneratedChoice {
    enabled: bool,
    chosen: Option<eda_model::Symbol>,
}
impl GeneratedChoice {
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        index: &eda_engine::simulation::discovery::Index,
        device: &Device,
    ) -> bool {
        if !self.enabled {
            return false;
        }
        let choices = index.supplier_models(device);
        if choices.is_empty() {
            ui.weak("Simulation availability unknown · supplied physical symbol");
            return false;
        }
        ui.label("Choose an acquired definition · generated virtual symbol");
        for e in choices {
            ui.push_id(e.title(), |ui| {
                ui.collapsing(e.title(), |ui| {
                    let provenance = format!(
                        "{} {} {} · {} · {:?}",
                        device.maker, device.mpn, device.package, e.origin.label, e.asset.pin_hints
                    );
                    match eda_engine::simulation::virtual_parts::generate(
                        e.asset.clone(),
                        Some(&provenance),
                    ) {
                        Ok(s) => {
                            model_place::details(ui, &s);
                            if ui.button("Place virtual").clicked() {
                                self.chosen = Some(s)
                            }
                        }
                        Err(err) => {
                            ui.label(format!("{err:#}"));
                        }
                    }
                });
            });
        }
        true
    }
}

#[test]
fn s5_acquired_header_precedes_provider_after_reset() -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("test.edaproj");
    let state = eda_engine::fixture::power_io();
    eda_format::project_io::save_all(&path, &state)?;
    let host = Host::start(&path, SessionMode::Visible)?;
    let mut app = DesktopApp::new(Client::attach(&path)?, Some(host));
    app.select_tab(Tab::Schematic);
    let ctx = egui::Context::default();
    for enabled in [true, false] {
        app.sync_manufacturer(false);
        app.preferences.generate_symbol = enabled;
        app.manufacturer.distributor = Source::Datasheets;
        let mut frame = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(265., 730.))),
                ..Default::default()
            },
            |ui| app.manufacturer_panel(ui),
        );
        let mut labels = std::collections::HashMap::new();
        frame.textures_delta.clear();
        for s in frame.shapes {
            if let egui::Shape::Text(t) = s.shape {
                labels.insert(
                    t.galley.text().to_owned(),
                    Rect::from_min_size(t.pos, t.galley.size()),
                );
            }
        }
        assert_eq!(app.manufacturer.public.generated.enabled, enabled);
        assert!(
            labels["Acquired simulation models"].bottom() < labels["Datasheets.md"].top(),
            "{labels:?}"
        );
    }
    Ok(())
}
