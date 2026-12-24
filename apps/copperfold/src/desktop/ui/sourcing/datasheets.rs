use super::*;
use eda_engine::library::{
    LibraryPart,
    datasheets::{Asset, Cad, Catalog, Detail, Hit},
};
use std::sync::{Arc, mpsc};

#[derive(Default)]
enum Load<T> {
    #[default]
    Idle,
    Pending(Receiver<anyhow::Result<T>>),
    Ready(T),
    Error(String),
}
impl<T: Send + 'static> Load<T> {
    fn start(
        ctx: &egui::Context,
        job: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
    ) -> Self {
        let (send, recv) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = send.send(job());
            ctx.request_repaint();
        });
        Self::Pending(recv)
    }
    fn poll(&mut self, ui: &mut egui::Ui, label: &str) {
        if let Self::Pending(rx) = self {
            *self = match rx.try_recv() {
                Ok(Ok(v)) => Self::Ready(v),
                Ok(Err(e)) => Self::Error(format!("{e:#}")),
                Err(TryRecvError::Disconnected) => Self::Error("Request interrupted".into()),
                Err(TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(label);
                    });
                    return;
                }
            };
        }
        if let Self::Error(e) = self {
            ui.label(e.as_str());
        }
    }
}
#[derive(Default)]
struct Selection {
    hit: Option<Hit>,
    expected: Option<Detail>,
    details: Load<Detail>,
    cad: Load<Arc<Cad>>,
    model: Load<LibraryPart>,
    unit: usize,
    pin: Option<String>,
}
struct Results {
    rows: Vec<(Hit, String, Option<Detail>)>,
    message: String,
    total: usize,
    examined: usize,
    limit: usize,
}
#[derive(Default)]
pub(super) struct Search {
    pub(super) generated: super::GeneratedChoice,
    pub(super) simulation: Filter,
    pub(super) linking: bool,
    pub(super) linked: Option<eda_model::sourcing::ManufacturerPart>,
    pub(super) submit_on_open: bool,
    page: Load<Results>,
    keyword: bool,
    compact: bool,
    expanded: bool,
    filter: Query,
    tolerance: String,
    power: String,
    offset: usize,
    selection: Selection,
    download: Load<String>,
    pub(super) acquired: Option<(LibraryPart, Id, bool, Option<String>)>,
}
const COUNT: usize = 20;
impl Search {
    fn search(&mut self, ctx: &egui::Context, text: &str, offset: usize) {
        self.offset = offset;
        self.selection = Selection::default();
        let text = text.to_owned();
        let by_value = !self.keyword && catalog::resistance(&text).is_some();
        let mut filter = self.filter.clone();
        filter.text.clone_from(&text);
        let tolerance = self.tolerance.clone();
        let power = self.power.clone();
        self.page = Load::start(ctx, move || {
            let service = Catalog::default();
            if by_value {
                if !tolerance.trim().is_empty() {
                    filter.tolerance_ppm = Some(
                        catalog::digikey::tolerance(&tolerance)
                            .filter(|v| *v > 0)
                            .ok_or_else(|| {
                                anyhow::anyhow!("Enter a positive tolerance in percent")
                            })?,
                    );
                }
                if !power.trim().is_empty() {
                    filter.power_milliwatts = Some(
                        power
                            .trim()
                            .parse::<u32>()
                            .ok()
                            .filter(|v| *v > 0)
                            .ok_or_else(|| anyhow::anyhow!("Enter positive power in milliwatts"))?,
                    );
                }
                let limit = 40;
                let p = service.resistors(&filter, offset, limit)?;
                let message = format!(
                    "Verified matches · {} of {} candidates checked · {} incomplete · {} unavailable",
                    p.matches.len(),
                    p.examined,
                    p.incomplete,
                    p.unavailable
                );
                let rows = p
                    .matches
                    .into_iter()
                    .map(|(hit, detail, r)| {
                        let label = format!(
                            "{} · {} · ±{}% · {} mW",
                            r.value_label(),
                            r.package,
                            r.tolerance_ppm as f64 / 10000.,
                            r.power_milliwatts
                        );
                        (hit, label, Some(detail))
                    })
                    .collect();
                Ok(Results {
                    rows,
                    message,
                    total: p.total_candidates,
                    examined: p.examined,
                    limit,
                })
            } else {
                let page = service.find(&text, offset, COUNT)?;
                let message = if page.total_count == 0 {
                    "No matches. Try a shorter part number or another source.".into()
                } else {
                    format!("Catalog matches · {}", page.total_count)
                };
                let examined = page.components.len();
                let rows = page
                    .components
                    .into_iter()
                    .map(|h| {
                        let label = h.category.clone().unwrap_or_default();
                        (h, label, None)
                    })
                    .collect();
                Ok(Results {
                    rows,
                    message,
                    total: page.total_count,
                    examined,
                    limit: COUNT,
                })
            }
        });
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, text: &mut String, can_place: bool) {
        self.show_with(ui, text, can_place, |ctx, id| {
            Load::start(ctx, move || Catalog::default().detail(id))
        })
    }
    fn show_with(
        &mut self,
        ui: &mut egui::Ui,
        text: &mut String,
        can_place: bool,
        load: impl Fn(&egui::Context, Id) -> Load<Detail>,
    ) {
        let field = search_field(ui, text, "Search manufacturer parts…");
        let before = (
            self.keyword,
            self.filter.clone(),
            self.tolerance.clone(),
            self.power.clone(),
        );
        if catalog::resistance(text).is_some() {
            ui.checkbox(&mut self.keyword, "Search as literal part number");
            if !self.keyword {
                filters(ui, &mut self.filter, &mut self.tolerance, &mut self.power);
            }
        }
        if field.changed()
            || before
                != (
                    self.keyword,
                    self.filter.clone(),
                    self.tolerance.clone(),
                    self.power.clone(),
                )
        {
            self.page = Load::Idle;
            self.selection = Selection::default();
        }
        let submit = std::mem::take(&mut self.submit_on_open)
            || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        if (ui
            .add_enabled(
                !text.trim().is_empty() && !matches!(self.page, Load::Pending(_)),
                egui::Button::new("Search"),
            )
            .clicked()
            || submit)
            && !matches!(self.page, Load::Pending(_))
            && !text.trim().is_empty()
        {
            self.search(ui.ctx(), text, 0);
        }
        self.page.poll(ui, "Searching the public catalog…");
        let mut selected = None;
        let mut offset = None;
        let mut coverage = vec![];
        if let Load::Ready(page) = &self.page {
            for (hit, _, cached) in &page.rows {
                let selected = self
                    .selection
                    .hit
                    .as_ref()
                    .is_some_and(|h| h.uuid == hit.uuid);
                let detail = match &self.selection.details {
                    Load::Ready(d) if selected => Some(d),
                    _ => cached.as_ref(),
                };
                let package = detail
                    .and_then(|d| d.metadata.first()?.package.as_deref())
                    .unwrap_or_default();
                coverage.push(self.simulation.supplier(&Device::supplier(
                    &hit.manufacturer,
                    &hit.part_number,
                    package,
                )));
            }
        }
        self.simulation.show(ui, coverage.iter().copied(), false);
        if let Load::Ready(page) = &self.page {
            if self.selection.hit.as_ref().is_some_and(|h| {
                !page
                    .rows
                    .iter()
                    .zip(&coverage)
                    .any(|((hit, _, _), c)| hit.uuid == h.uuid && self.simulation.allows(*c))
            }) {
                self.selection = Selection::default();
            }
            ui.checkbox(&mut self.compact, "Compact results");
            result_header(ui);
            egui::ScrollArea::vertical()
                .id_salt("datasheets-results")
                .max_height(
                    (ui.available_height().min(ui.clip_rect().height()) - 110.)
                        .clamp(110., if self.expanded { 280. } else { 900. }),
                )
                .show(ui, |ui| {
                    for ((hit, label, cached), c) in page.rows.iter().zip(&coverage) {
                        if !self.simulation.allows(*c) {
                            continue;
                        }
                        let active = self
                            .selection
                            .hit
                            .as_ref()
                            .is_some_and(|h| h.uuid == hit.uuid);
                        let mut description = label.clone();
                        if active {
                            if let Load::Ready(d) = &self.selection.details
                                && let Some(m) = d.metadata.first()
                                && let Some(desc) = m.description.as_ref().or(m.package.as_ref())
                            {
                                description.clone_from(desc);
                            }
                            let status = match (&self.selection.model, &self.selection.cad) {
                                (Load::Ready(_), _) => Some("CAD preview"),
                                (_, Load::Ready(c))
                                    if c.symbol.is_err() || c.footprint.is_err() =>
                                {
                                    Some("CAD incomplete")
                                }
                                (Load::Error(_), _) | (_, Load::Error(_)) => {
                                    Some("CAD check failed")
                                }
                                _ => None,
                            };
                            if let Some(status) = status {
                                description.push_str(&format!(" · {status}"));
                            }
                        }
                        let row = result_row(
                            ui,
                            active,
                            &hit.part_number,
                            &hit.manufacturer,
                            &description,
                            self.compact,
                            *c,
                        );
                        let mut inspect = row.clicked();
                        row.context_menu(|ui| {
                            if ui.button("View details").clicked() {
                                inspect = true;
                                ui.close();
                            }
                            search_digikey_link(ui, &hit.part_number);
                        });
                        if inspect {
                            selected = Some((hit.clone(), cached.clone()));
                        }
                    }
                });
            let visible = self.simulation.visible_count(&coverage);
            if visible != coverage.len() {
                ui.weak(format!(
                    "{visible} of {} shown on this page · before simulation filter · {}",
                    coverage.len(),
                    page.message
                ));
            } else {
                ui.weak(&page.message);
            }
            ui.horizontal_wrapped(|ui| {
                if self.offset > 0 && ui.button("Previous").clicked() {
                    offset = Some(self.offset.saturating_sub(page.limit));
                }
                let end = self.offset + page.examined;
                if end < page.total && end > self.offset && ui.button("Next").clicked() {
                    offset = Some(end);
                }
            });
        }
        if let Some(offset) = offset {
            self.search(ui.ctx(), text, offset);
        }
        if let Some((id, cached)) = selected {
            self.expanded = true;
            self.selection = Selection {
                details: load(ui.ctx(), id.uuid),
                hit: Some(id),
                expected: cached,
                ..Default::default()
            };
        }
        self.download.poll(ui, "Saving download…");
        if let Load::Ready(path) = &self.download {
            ui.label(format!("Saved {path}"));
        }
        let sel = &mut self.selection;
        let Some(hit) = sel.hit.clone() else { return };
        if !details(ui, &mut self.expanded) {
            return;
        }
        let id = hit.uuid;
        ui.strong(format!("{} · {}", hit.manufacturer, hit.part_number));
        ui.separator();
        ui.hyperlink_to(
            "Open catalog record",
            format!("https://app.datasheets.md/public/uuid/{id}"),
        );
        sel.details.poll(ui, "Loading part details…");
        if matches!(sel.details, Load::Error(_)) && ui.button("Retry part details").clicked() {
            sel.details = load(ui.ctx(), id);
        }
        if let Load::Ready(d) = &sel.details
            && (d.uuid != id
                || d.metadata.iter().any(|m| {
                    !m.manufacturer.eq_ignore_ascii_case(&hit.manufacturer)
                        || !m.part_number.eq_ignore_ascii_case(&hit.part_number)
                })
                || sel
                    .expected
                    .as_ref()
                    .is_some_and(|old| d.fixed_resistor() != old.fixed_resistor()))
        {
            sel.details =
                Load::Error("Catalog identity or specifications changed. Search again.".into());
        }
        if let Load::Ready(d) = &sel.details {
            if let Some(r) = d.fixed_resistor() {
                ui.label(format!(
                    "{} · ±{}% · {} mW",
                    r.value_label(),
                    r.tolerance_ppm as f64 / 10000.,
                    r.power_milliwatts
                ));
            }
            ui.weak("Datasheets.md · Supplier order and lifecycle unchecked");
            for m in &d.metadata {
                if self.linking
                    && ui
                        .button(format!(
                            "Add Part Choice · {} {}",
                            m.manufacturer, m.part_number
                        ))
                        .clicked()
                {
                    self.linked = Some(eda_model::sourcing::ManufacturerPart {
                        manufacturer: m.manufacturer.clone(),
                        mpn: m.part_number.clone(),
                        document: format!("https://app.datasheets.md/public/uuid/{id}"),
                        notes: m.package.clone().unwrap_or_default(),
                        ..Default::default()
                    });
                }
                search_digikey_link(ui, &m.part_number);
                if let Some(package) = &m.package {
                    ui.label(format!("Package · {package}"));
                }
                if let Some(desc) = &m.description {
                    ui.label(desc);
                }
            }
            if d.documents.is_empty() {
                ui.weak("No public datasheet listed");
            }
            for doc in &d.documents {
                ui.push_id(doc.uuid, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let name = std::path::Path::new(&doc.filename)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("datasheet.pdf");
                        if ui
                            .add_enabled(
                                !matches!(self.download, Load::Pending(_)),
                                egui::Button::new("Download PDF…"),
                            )
                            .clicked()
                            && let Some(path) =
                                rfd::FileDialog::new().set_file_name(name).save_file()
                        {
                            let uuid = doc.uuid;
                            self.download = Load::start(ui.ctx(), move || {
                                Catalog::default().download_pdf(id, uuid, &path)?;
                                Ok(path.display().to_string())
                            });
                        }
                        if doc.is_main_datasheet {
                            ui.strong("Main datasheet");
                        }
                        ui.label(name);
                    })
                });
            }
        }
        if self.linking {
            return;
        }
        sel.cad.poll(ui, "Checking CAD availability…");
        if matches!(sel.cad, Load::Idle | Load::Error(_))
            && ui.button("Inspect symbol and footprint").clicked()
        {
            let hit = hit.clone();
            sel.cad = Load::start(ui.ctx(), move || {
                let cad = Catalog::default().cad(id)?;
                anyhow::ensure!(
                    cad.matches(&hit),
                    "CAD manufacturer or part number does not match the selected record"
                );
                Ok(Arc::new(cad))
            });
        }
        if let Load::Ready(cad) = &sel.cad {
            for (symbol, result, label) in [
                (true, &cad.symbol, "symbol"),
                (false, &cad.footprint, "footprint"),
            ] {
                match result {
                    Ok(asset) => {
                        if ui
                            .add_enabled(
                                !matches!(self.download, Load::Pending(_)),
                                egui::Button::new(format!("Download {label}…")),
                            )
                            .clicked()
                            && let Some(path) = rfd::FileDialog::new()
                                .set_file_name(asset.download_name())
                                .save_file()
                        {
                            let cad = cad.clone();
                            self.download = Load::start(ui.ctx(), move || {
                                let asset: &Asset =
                                    (if symbol { &cad.symbol } else { &cad.footprint })
                                        .as_ref()
                                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                                asset.save(&path)?;
                                Ok(path.display().to_string())
                            });
                        }
                    }
                    Err(e) => {
                        ui.weak(format!("{label} unavailable · {e}"));
                    }
                }
            }
            if matches!(sel.model, Load::Idle)
                && cad.symbol.is_ok()
                && cad.footprint.is_ok()
                && let Load::Ready(detail) = &sel.details
            {
                let cad = cad.clone();
                let detail = detail.clone();
                sel.model = Load::start(ui.ctx(), move || cad.reviewed_preview(&detail));
            }
        }
        sel.model.poll(ui, "Validating pin and pad mapping…");
        if let Load::Ready(part) = &sel.model {
            let units: Vec<_> = std::iter::once(&part.symbol)
                .chain(&part.other_units)
                .collect();
            if units.len() > 1 {
                egui::ComboBox::from_label("Part")
                    .selected_text(units[sel.unit].unit.unwrap().label())
                    .show_ui(ui, |ui| {
                        for (i, u) in units.iter().enumerate() {
                            ui.selectable_value(&mut sel.unit, i, u.unit.unwrap().label());
                        }
                    });
            }
            let sym = units[sel.unit];
            if !matches!(sel.details, Load::Ready(_)) {
                ui.weak("Confirm catalog details before acquisition");
                return;
            }
            ui.strong(&part.symbol.name);
            if can_place
                && self.generated.show(
                    ui,
                    &self.simulation.index,
                    &Device::supplier(&hit.manufacturer, &hit.part_number, &part.footprint.name),
                )
            {
                return;
            }
            ui.horizontal_wrapped(|ui| {
                let acquire = ui.button("Acquire into project").clicked();
                let place = ui
                    .add_enabled(can_place, egui::Button::new("Place on schematic"))
                    .clicked();
                if acquire || place {
                    self.acquired = Some((
                        part.clone(),
                        sym.id,
                        place,
                        match &sel.details {
                            Load::Ready(d) => d.fixed_resistor().map(|r| r.value_label()),
                            _ => None,
                        },
                    ));
                }
            });
            crate::desktop::library::preview_models(ui, sym, &part.footprint, &mut sel.pin);
            ui.collapsing("Source and import notes", |ui| {
                if let Some(n) = sym.import.as_ref().and_then(|o| o.source_notice.as_ref()) {
                    ui.label(n);
                }
                for n in &part.notices {
                    ui.label(n);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton};

    #[test]
    fn narrow_catalog_switches_identity_and_discards_late_detail() {
        let ctx = egui::Context::default();
        let mut search = Search::default();
        let hits = [1, 2].map(|n| Hit {
            uuid: Id::from_u128(n),
            manufacturer: "Acme".into(),
            part_number: format!("TEST-{n}"),
            category: Some("Connector".into()),
        });
        search.page = Load::Ready(Results {
            rows: hits
                .iter()
                .map(|h| (h.clone(), "Connector".into(), None))
                .collect(),
            message: "Catalog matches · 2".into(),
            total: 2,
            examined: 2,
            limit: COUNT,
        });
        let frame = |search: &mut Search, events| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(256., 900.))),
                events,
                ..Default::default()
            };
            let detail = |_: &egui::Context, id| {
                let h = hits.iter().find(|h| h.uuid == id).unwrap();
                let metadata = serde_json::json!({
                    "manufacturer":h.manufacturer,
                    "part_number":h.part_number,
                    "package":"2 pins"
                });
                let body = serde_json::json!({"uuid":id,"metadata":[metadata],"documents":[]});
                Load::Ready(serde_json::from_value(body).unwrap())
            };
            let mut out = ctx.run_ui(input, |ui| {
                search.show_with(ui, &mut "TEST".to_owned(), true, detail);
            });
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .filter_map(|shape| {
                    if let egui::Shape::Text(t) = shape.shape {
                        Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5))
                    } else {
                        None
                    }
                })
                .collect::<std::collections::HashMap<_, _>>()
        };
        let click = |search: &mut Search, label: &str| {
            let labels = frame(search, vec![]);
            let pos = labels[label];
            assert!(pos.x < 256.);
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(search, vec![Event::PointerMoved(pos), button(true)]);
            frame(search, vec![button(false)]);
        };
        click(&mut search, "TEST-1");
        assert_eq!(search.selection.hit.as_ref().unwrap().uuid, hits[0].uuid);
        let footprint = catalog::pattern(ResistorMount::Surface);
        let symbol = catalog::resistor_symbol(footprint.id);
        let unit = symbol.id;
        search.selection.model = Load::Ready(LibraryPart {
            symbol,
            footprint,
            other_units: vec![],
            alternates: vec![],
            notices: vec![],
        });
        click(&mut search, "Place on schematic");
        let (_, chosen, place, _) = search.acquired.take().unwrap();
        assert_eq!(chosen, unit);
        assert!(place);
        click(&mut search, "- Details");
        let collapsed = frame(&mut search, vec![]);
        assert!(
            collapsed.contains_key("Catalog matches · 2")
                && !collapsed.contains_key("Place on schematic")
        );
        let (tx, rx) = mpsc::channel();
        search.selection.details = Load::Pending(rx);
        click(&mut search, "TEST-2");
        assert!(tx.send(Err(anyhow::anyhow!("late"))).is_err());
        assert_eq!(search.selection.hit.as_ref().unwrap().uuid, hits[1].uuid);
        search.selection.cad = Load::Error("Model unavailable".into());
        let labels = frame(&mut search, vec![]);
        assert!(labels.contains_key("Model unavailable") && labels.contains_key("Acme · TEST-2"));
        assert!(!labels.contains_key("Place on schematic") && search.acquired.is_none());
        search.linking = true;
        click(&mut search, "Add Part Choice · Acme TEST-2");
        assert_eq!(search.linked.unwrap().mpn, "TEST-2");
    }
}
