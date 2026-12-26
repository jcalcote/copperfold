use crate::desktop::surface;
use eda_engine::library::{LibraryEntry, LibraryPart, PROVIDERS, SEARCH_LIMIT, open_source};
use eda_engine::simulation::spice;
use eda_model::{Footprint, Id, Point, Symbol};
use eframe::egui;
use std::sync::mpsc::{self, Receiver};

fn drawing_color(layer: &str) -> egui::Color32 {
    use egui::Color32;
    match layer {
        "F.Fab" | "B.Fab" => Color32::LIGHT_BLUE,
        "F.CrtYd" | "B.CrtYd" => Color32::LIGHT_GREEN,
        _ => match eda_engine::library::kicad_eco_layer(layer) {
            Some(1) => Color32::from_rgb(0, 210, 210),
            Some(2) => Color32::from_rgb(250, 105, 205),
            _ => Color32::GRAY,
        },
    }
}

fn drawing_bounds(d: &eda_model::schematic::DrawingPath) -> impl Iterator<Item = Point> {
    let r = (d.width + 1) / 2;
    d.points
        .iter()
        .flat_map(move |p| [Point::new(p.x - r, p.y - r), Point::new(p.x + r, p.y + r)])
}

enum Lookup {
    Matches(Vec<LibraryEntry>),
    Refreshed(usize),
    Preview(Box<LibraryPart>, String, spice::SourceReview),
}

#[derive(Default)]
pub(super) struct LibraryBrowser {
    pub open: bool,
    owner: Option<eda_model::ProjectRevision>,
    provider: usize,
    initialized: bool,
    locator: String,
    query: String,
    offset: usize,
    entries: Vec<LibraryEntry>,
    loading: Option<Receiver<anyhow::Result<Lookup>>>,
    preview: Option<LibraryPart>,
    source_review: Option<(String, spice::SourceReview)>,
    preview_unit: usize,
    model: Option<Id>,
    pin: Option<String>,
    message: String,
}

impl LibraryBrowser {
    pub fn files(&mut self) {
        *self = Self {
            open: true,
            provider: PROVIDERS.iter().position(|p| p.key == "kicad").unwrap(),
            ..Default::default()
        };
    }

    fn reset(&mut self) {
        self.preview_unit = 0;
        self.loading = None;
        self.offset = 0;
        self.entries.clear();
        self.preview = None;
        self.source_review = None;
        self.message.clear();
    }

    fn lookup(&mut self, ctx: &egui::Context, key: Option<String>, refresh: bool) {
        self.lookup_reviewed(ctx, key, refresh, Default::default())
    }
    fn lookup_reviewed(
        &mut self,
        ctx: &egui::Context,
        key: Option<String>,
        refresh: bool,
        mut review: spice::SourceReview,
    ) {
        self.preview_unit = 0;
        self.preview = None;
        self.source_review = None;
        let query = self.query.clone();
        let offset = self.offset;
        if key.is_none() {
            self.entries.clear();
        }
        self.message = if refresh {
            "Checking the official LibrePCB catalog…"
        } else if key.is_some() {
            "Reading device…"
        } else {
            "Searching…"
        }
        .into();
        let (send, recv) = mpsc::channel();
        self.loading = Some(recv);
        let locator = self.locator.clone();
        let provider = PROVIDERS[self.provider].key;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = if refresh {
                eda_engine::library::refresh_official_catalog().map(Lookup::Refreshed)
            } else {
                open_source(provider, &locator).and_then(|s| match key {
                    Some(key) => s
                        .resolve_with_review(&key, &mut review)
                        .map(|part| Lookup::Preview(Box::new(part), key, review)),
                    None => {
                        let entries = s.search_page(&query, offset)?;
                        if provider == "kicad"
                            && let [entry] = entries.as_slice()
                        {
                            return s.resolve_with_review(&entry.key, &mut review).map(|part| {
                                Lookup::Preview(Box::new(part), entry.key.clone(), review)
                            });
                        }
                        Ok(Lookup::Matches(entries))
                    }
                })
            };
            let _ = send.send(result);
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.loading
            && let Ok(result) = rx.try_recv()
        {
            self.loading = None;
            match result {
                Ok(Lookup::Matches(entries)) => {
                    self.message = if entries.is_empty() {
                        "No more matches".to_owned()
                    } else {
                        format!(
                            "Devices {}–{}",
                            self.offset + 1,
                            self.offset + entries.len()
                        )
                    };
                    self.entries = entries;
                }
                Ok(Lookup::Refreshed(n)) => {
                    self.message = format!("{n} libraries available offline")
                }
                Ok(Lookup::Preview(part, key, review)) => {
                    self.source_review = review.pending.is_some().then_some((key, review));
                    self.model = Some(part.footprint.id);
                    self.pin = None;
                    self.preview = Some(*part);
                    self.message.clear();
                }
                Err(error) => self.message = format!("{error:#}"),
            }
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        revision: Option<eda_model::ProjectRevision>,
    ) -> Option<(LibraryPart, Id, Id)> {
        if !self.initialized {
            self.locator = PROVIDERS[self.provider].default_locator.into();
            self.initialized = true;
        }
        if self.owner.is_some() && self.owner != revision {
            self.reset();
            self.message = "Project changed. Search and review the part again.".into();
        }
        self.owner = revision;
        self.poll();
        let mut open = self.open;
        let mut import = None;
        surface::tool("Import Library Part")
            .open(&mut open)
            .default_pos(egui::pos2(220., 58.))
            .default_width(490.)
            .vscroll(true)
            .show(ctx, |ui| {
                let previous = self.provider;
                egui::ComboBox::from_label("Source")
                    .selected_text(PROVIDERS[self.provider].name)
                    .show_ui(ui, |ui| {
                        for (i, p) in PROVIDERS.iter().enumerate() {
                            ui.selectable_value(&mut self.provider, i, p.name);
                        }
                    });
                if self.provider != previous {
                    self.locator = PROVIDERS[self.provider].default_locator.into();
                    self.reset();
                }
                let provider = &PROVIDERS[self.provider];
                ui.label(provider.locator_label);
                ui.horizontal(|ui| {
                    if provider.folder_picker
                        && ui.text_edit_singleline(&mut self.locator).changed()
                    {
                        self.reset();
                    }
                    if self.locator != provider.default_locator
                        && !provider.default_locator.is_empty()
                        && ui.button("Use default").clicked()
                    {
                        self.locator = provider.default_locator.into();
                        self.reset();
                    }
                    if provider.key == "kicad"
                        && ui.button("Open File…").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter(
                                "KiCad package or project",
                                &["zip", "kicad_pro", "pro", "PRO", "KICAD_PRO"],
                            )
                            .pick_file()
                    {
                        self.reset();
                        self.query.clear();
                        self.locator = path.to_string_lossy().into_owned();
                        self.lookup(ctx, None, false);
                    }
                    if provider.folder_picker
                        && ui
                            .button(if provider.key == "kicad" {
                                "Folder…"
                            } else {
                                "Browse…"
                            })
                            .clicked()
                        && let Some(path) = rfd::FileDialog::new().pick_folder()
                    {
                        self.reset();
                        if let Some(path) = path.to_str() {
                            self.locator = path.into();
                            if provider.key == "kicad" {
                                self.query.clear();
                                self.lookup(ctx, None, false);
                            }
                        } else {
                            self.message = "Library folder must have a UTF-8 path".into();
                        }
                    }
                });
                if provider.key == "kicad"
                    && !self.locator.is_empty()
                    && ui.button("Remove file or folder").clicked()
                {
                    self.reset();
                    self.locator.clear();
                }
                ui.horizontal(|ui| {
                    let input = ui.add(
                        egui::TextEdit::singleline(&mut self.query)
                            .hint_text("Device name or part number"),
                    );
                    if input.changed() {
                        self.reset();
                    }
                    let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let search = ui
                        .add_enabled(!self.locator.is_empty(), egui::Button::new("Search"))
                        .clicked();
                    if (enter || search) && !self.locator.is_empty() {
                        self.offset = 0;
                        self.lookup(ctx, None, false);
                    }
                });
                if provider.key == "librepcb"
                    && self.locator == "official:all"
                    && ui
                        .add_enabled(
                            self.loading.is_none(),
                            egui::Button::new("Refresh official libraries"),
                        )
                        .clicked()
                {
                    self.offset = 0;
                    self.lookup(ctx, None, true);
                }
                ui.label(&self.message);
                if self.offset > 0 || self.entries.len() == SEARCH_LIMIT {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                self.offset > 0 && self.loading.is_none(),
                                egui::Button::new("Previous"),
                            )
                            .clicked()
                        {
                            self.offset = self.offset.saturating_sub(SEARCH_LIMIT);
                            self.lookup(ctx, None, false);
                        }
                        if ui
                            .add_enabled(
                                self.entries.len() == SEARCH_LIMIT && self.loading.is_none(),
                                egui::Button::new("Next"),
                            )
                            .clicked()
                        {
                            self.offset += SEARCH_LIMIT;
                            self.lookup(ctx, None, false);
                        }
                    });
                }
                let mut key = None;
                egui::ScrollArea::vertical()
                    .max_height(150.)
                    .show(ui, |ui| {
                        for entry in &self.entries {
                            let selected = self
                                .preview
                                .as_ref()
                                .and_then(|p| p.symbol.import.as_ref())
                                .is_some_and(|o| o.device_key == entry.key);
                            if ui.selectable_label(selected, &entry.name).clicked() {
                                key = Some(entry.key.clone());
                            }
                        }
                    });
                if key.is_some() {
                    self.lookup(ctx, key, false);
                }
                if self.preview.is_some() && ui.button("Back to selection").clicked() {
                    self.preview = None;
                    self.source_review = None;
                }
                if let Some((_, review)) = &self.source_review
                    && let Some(p) = &review.pending
                {
                    ui.strong("Simulation model · optional attachment");
                    if let Some(confirm) = encoding_review(ui, p) {
                        let (key, mut review) = self.source_review.take().unwrap();
                        if confirm {
                            review.confirm();
                            self.lookup_reviewed(ctx, Some(key), false, review);
                            return;
                        }
                    }
                }
                if let Some(part) = &self.preview {
                    ui.label("Destination · Project symbol and footprint libraries");
                    ui.separator();
                    ui.strong(&part.symbol.name);
                    let models = || std::iter::once(&part.footprint).chain(&part.alternates);
                    let name = models()
                        .find(|f| Some(f.id) == self.model)
                        .map_or("", |f| f.name.as_str());
                    ui.label("Footprint");
                    egui::ComboBox::from_id_salt("import-footprint")
                        .width(ui.available_width())
                        .truncate()
                        .selected_text(name)
                        .show_ui(ui, |ui| {
                            for f in models() {
                                ui.selectable_value(&mut self.model, Some(f.id), &f.name);
                            }
                        });
                    if let Some(f) = models().find(|f| Some(f.id) == self.model) {
                        let units: Vec<_> = std::iter::once(&part.symbol)
                            .chain(&part.other_units)
                            .collect();
                        if self.preview_unit >= units.len() {
                            self.preview_unit = 0;
                        }
                        if units.len() > 1 {
                            egui::ComboBox::from_label("Part")
                                .selected_text(units[self.preview_unit].unit.unwrap().label())
                                .show_ui(ui, |ui| {
                                    for (i, s) in units.iter().enumerate() {
                                        ui.selectable_value(
                                            &mut self.preview_unit,
                                            i,
                                            s.unit.unwrap().label(),
                                        );
                                    }
                                });
                        }
                        preview_models(ui, units[self.preview_unit], f, &mut self.pin);
                    }
                    if let Some(terms) = part
                        .symbol
                        .import
                        .as_ref()
                        .and_then(|o| o.source_notice.as_ref())
                    {
                        ui.collapsing("Source and rights notice", |ui| {
                            ui.label(terms);
                        });
                    }
                    let mut shown = std::collections::BTreeSet::new();
                    for asset in part.simulation_models() {
                        if !shown.insert(&asset.sha256) {
                            continue;
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "SPICE · {} · {}",
                                asset.source,
                                asset.encoding.label()
                            ))
                            .on_hover_text(&asset.sha256);
                            if ui.button("Save model as…").clicked()
                                && let Some(result) = save_model(asset)
                            {
                                self.message = match result {
                                    Ok(text) | Err(text) => text,
                                };
                            }
                        });
                    }
                    for notice in &part.notices {
                        ui.label(notice);
                    }
                    if ui.button("Import into project").clicked() {
                        let selected = std::iter::once(&part.symbol)
                            .chain(&part.other_units)
                            .nth(self.preview_unit)
                            .unwrap_or(&part.symbol)
                            .id;
                        import = self
                            .preview
                            .clone()
                            .zip(self.model)
                            .map(|(part, fp)| (part, fp, selected));
                    }
                }
            });
        self.open = open && import.is_none();
        if !self.open {
            self.reset();
            self.owner = None;
        }
        import
    }
}

pub(super) fn preview_models(
    ui: &mut egui::Ui,
    symbol: &Symbol,
    fp: &Footprint,
    selected: &mut Option<String>,
) {
    use egui::{Color32, Stroke};
    let selected_pin = symbol
        .pins
        .iter()
        .find(|p| p.pad_numbers().any(|n| Some(n) == selected.as_ref()));
    let columns = if ui.available_width() < 225. { 1 } else { 2 };
    ui.columns(columns, |cols| {
        for index in 0..2 {
            let col = &mut cols[index % columns];
            let schematic = index == 0;
            col.label(if schematic {
                "Schematic symbol"
            } else {
                "Footprint · top view"
            });
            let (rect, response) = col.allocate_exact_size(
                egui::vec2(col.available_width(), 128.),
                egui::Sense::click(),
            );
            let painter = col.painter_at(rect);
            let palette = super::palette::Palette::get(&painter);
            painter.rect_filled(
                rect,
                3.,
                if schematic {
                    super::palette::rgb(palette.paper)
                } else {
                    Color32::from_rgb(28, 36, 43)
                },
            );
            let points: Vec<Point> = if schematic {
                symbol
                    .pins
                    .iter()
                    .map(|p| p.position)
                    .chain(symbol.annotations.iter().map(|t| t.position))
                    .chain(super::ui::symbol_fields::library_bounds(symbol))
                    .chain(
                        symbol
                            .artwork
                            .iter()
                            .flat_map(|g| g.vertices.iter().copied()),
                    )
                    .collect()
            } else {
                fp.pads
                    .iter()
                    .flat_map(|p| {
                        let (a, b) =
                            eda_engine::geometry::placed_land(p, p.position.into(), 0, false)
                                .bounds();
                        [
                            Point::new(a.x.floor() as i64, a.y.floor() as i64),
                            Point::new(b.x.ceil() as i64, b.y.ceil() as i64),
                        ]
                    })
                    .chain(
                        fp.details
                            .copper
                            .iter()
                            .flat_map(|r| r.outline.vertices.iter().copied()),
                    )
                    .chain(
                        fp.details
                            .top_legend
                            .iter()
                            .flat_map(|g| g.vertices.iter().copied()),
                    )
                    .chain(fp.holes.iter().flat_map(|h| {
                        let r = h.diameter / 2;
                        [
                            Point::new(h.position.x - r, h.position.y - r),
                            Point::new(h.position.x + r, h.position.y + r),
                        ]
                    }))
                    .chain(
                        fp.details
                            .drawings
                            .iter()
                            .filter(|d| eda_engine::library::kicad_eco_layer(&d.layer).is_some())
                            .flat_map(drawing_bounds),
                    )
                    .chain(fp.details.courtyard.iter().copied())
                    .chain(fp.details.assembly.iter().copied())
                    .chain(
                        fp.details
                            .captions
                            .iter()
                            .chain(&fp.details.dimensions)
                            .flat_map(eda_engine::legend::marks)
                            .flat_map(|l| [l.from, l.to])
                            .map(|q| Point::new(q.x.round() as i64, q.y.round() as i64)),
                    )
                    .chain(fp.legend.iter().flat_map(|g| g.vertices.iter().copied()))
                    .collect()
            };
            if points.is_empty() {
                continue;
            }
            let minx = points.iter().map(|p| p.x).min().unwrap();
            let maxx = points.iter().map(|p| p.x).max().unwrap();
            let miny = points.iter().map(|p| p.y).min().unwrap();
            let maxy = points.iter().map(|p| p.y).max().unwrap();
            let scale = ((rect.width() - 20.) / (maxx - minx).max(1) as f32)
                .min((rect.height() - 20.) / (maxy - miny).max(1) as f32);
            let screen = |p: Point| {
                rect.center()
                    + egui::vec2(
                        (p.x - (minx + maxx) / 2) as f32,
                        (p.y - (miny + maxy) / 2) as f32 * if schematic { 1. } else { -1. },
                    ) * scale
            };
            let color = |number: &String| {
                if selected_pin.is_some_and(|p| p.pad_numbers().any(|n| n == number))
                    || selected.as_ref() == Some(number)
                {
                    Color32::YELLOW
                } else {
                    Color32::from_rgb(215, 130, 82)
                }
            };
            if schematic {
                let ink = super::palette::Ink {
                    palette,
                    local: None,
                    highlight: None,
                };
                super::symbol_art::artwork(&painter, symbol, screen, scale, &ink);
                for text in &symbol.annotations {
                    super::symbol_art::draw_symbol_text(
                        &painter,
                        text,
                        screen(text.position),
                        text.height as f32 * scale,
                        (0, false),
                        ink.pin(),
                    );
                }
                for p in symbol.pins.iter().filter(|p| !p.hidden) {
                    if let Some(bubble) = &p.inversion {
                        painter.circle_stroke(
                            screen(bubble.center),
                            bubble.radius as f32 * scale,
                            Stroke::new(1., ink.pin()),
                        );
                    }
                    if let Some(end) = p.shoulder() {
                        painter.line_segment(
                            [screen(p.position), screen(end)],
                            Stroke::new(1.5, ink.pin()),
                        );
                    }
                    painter.circle_filled(screen(p.position), 4., ink.pin());
                }
                super::ui::symbol_fields::library_text(
                    &painter,
                    symbol,
                    scale * 393700.8,
                    screen,
                    Default::default(),
                );
                if let Some(pin) = symbol
                    .pins
                    .iter()
                    .find(|p| p.pad_numbers().any(|n| Some(n) == selected.as_ref()))
                {
                    painter.circle_filled(screen(pin.position), 4., Color32::YELLOW);
                }
            } else {
                draw_details(
                    &painter,
                    fp,
                    screen,
                    scale,
                    Some(Color32::from_rgb(215, 130, 82)),
                    Some(Color32::LIGHT_GRAY),
                );
                // Imported circles already have their actual drawing below.
                let courtyard = if fp.details.mounting_hole {
                    &[][..]
                } else {
                    fp.details.courtyard.as_slice()
                };
                for (path, color) in [
                    (fp.details.assembly.as_slice(), Color32::LIGHT_BLUE),
                    (courtyard, Color32::LIGHT_GREEN),
                ] {
                    if path.len() > 1 {
                        painter.add(egui::Shape::line(
                            path.iter().map(|&p| screen(p)).collect(),
                            Stroke::new(1., color),
                        ));
                    }
                }
                for d in fp.details.drawings.iter().filter(|d| !d.ink.hidden) {
                    let color = drawing_color(&d.layer);
                    if d.text.is_some()
                        && let Some(at) = d.points.first()
                    {
                        painter.text(
                            screen(*at),
                            egui::Align2::CENTER_CENTER,
                            eda_engine::drawings::lettering(d, &fp.details.drawings),
                            egui::FontId::proportional((d.height as f32 * scale).clamp(4., 36.)),
                            color,
                        );
                    } else if d.points.len() > 1 {
                        painter.add(egui::Shape::line(
                            d.path().iter().map(|&p| screen(p)).collect(),
                            Stroke::new((d.width as f32 * scale).max(1.), color),
                        ));
                    }
                }
                for mark in fp
                    .details
                    .captions
                    .iter()
                    .chain(&fp.details.dimensions)
                    .flat_map(eda_engine::legend::marks)
                {
                    let ends = [mark.from, mark.to]
                        .map(|q| screen(Point::new(q.x.round() as i64, q.y.round() as i64)));
                    painter.line_segment(
                        ends,
                        Stroke::new((mark.width as f32 * scale).max(1.), Color32::LIGHT_GRAY),
                    );
                }
                for line in &fp.legend {
                    painter.add(egui::Shape::line(
                        line.vertices.iter().map(|&p| screen(p)).collect(),
                        Stroke::new((line.width as f32 * scale).max(1.), Color32::LIGHT_GRAY),
                    ));
                }
                for h in &fp.holes {
                    painter.circle(
                        screen(h.position),
                        h.diameter as f32 * scale / 2.,
                        Color32::BLACK,
                        Stroke::new(1., Color32::LIGHT_GRAY),
                    );
                }
                for p in &fp.pads {
                    let size = egui::vec2(p.width as f32, p.height as f32) * scale;
                    let path = eda_engine::geometry::placed_land(p, p.position.into(), 0, false)
                        .outline(16)
                        .into_iter()
                        .map(|q| screen(Point::new(q.x.round() as i64, q.y.round() as i64)))
                        .collect();
                    painter.add(egui::Shape::convex_polygon(
                        path,
                        color(&p.number),
                        Stroke::NONE,
                    ));
                    if fp.details.slots.iter().any(|s| s.pad == p.id) {
                        draw_slot(&painter, fp, p, screen, scale);
                    } else if p.drill > 0 {
                        painter.circle_filled(
                            screen(p.position),
                            p.drill as f32 * scale / 2.,
                            Color32::from_gray(28),
                        );
                    }
                    if !fp.details.pad_arrays.is_empty() && size.min_elem() >= 9. {
                        painter.text(
                            screen(p.position),
                            egui::Align2::CENTER_CENTER,
                            &p.number,
                            egui::FontId::monospace((size.min_elem() * 0.58).min(12.)),
                            if p.drill > 0 {
                                Color32::WHITE
                            } else {
                                Color32::BLACK
                            },
                        );
                    }
                }
            }
            if response.clicked()
                && let Some(at) = response.interact_pointer_pos()
            {
                let hit = if schematic {
                    symbol
                        .pins
                        .iter()
                        .filter(|pin| !pin.hidden && screen(pin.position).distance(at) <= 7.)
                        .min_by(|a, b| {
                            screen(a.position)
                                .distance(at)
                                .total_cmp(&screen(b.position).distance(at))
                        })
                        .map(|pin| &pin.number)
                } else {
                    fp.pads
                        .iter()
                        .find(|pad| {
                            let d = (at - screen(pad.position)) / scale;
                            let cursor = eda_engine::geometry::P {
                                x: d.x as f64,
                                y: -d.y as f64,
                            };
                            eda_engine::geometry::separation(
                                eda_engine::geometry::placed_land(
                                    pad,
                                    Point::default().into(),
                                    0,
                                    false,
                                ),
                                eda_engine::geometry::Shape::Circle(cursor, 0.),
                            ) <= 2. / scale as f64
                        })
                        .map(|pad| &pad.number)
                };
                if let Some(number) = hit {
                    *selected = Some(number.clone());
                }
            }
        }
    });
    let mut mapping = |ui: &mut egui::Ui| {
        ui.horizontal_wrapped(|ui| {
            let mut pins: Vec<_> = symbol.pins.iter().collect();
            if fp.details.pad_arrays.is_empty() {
                pins.sort_by(|a, b| a.number.cmp(&b.number));
            }
            for pin in pins {
                if ui
                    .selectable_label(
                        selected_pin.is_some_and(|p| p.id == pin.id),
                        format!(
                            "{} = {}",
                            pin.name,
                            pin.pad_numbers()
                                .map(String::as_str)
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                    )
                    .clicked()
                {
                    *selected = Some(pin.number.clone());
                }
            }
        });
    };
    if symbol.pins.len() > 32 {
        egui::ScrollArea::vertical()
            .id_salt("pin mapping")
            .max_height(82.)
            .show(ui, mapping);
    } else {
        mapping(ui);
    }
    if let Some(p) = fp
        .pads
        .iter()
        .find(|p| Some(&p.number) == selected.as_ref())
    {
        let mm = |v: i64| v as f64 * 0.00000254;
        ui.label(format!(
            "Pad {} · {:.3} × {:.3} mm · {}",
            p.number,
            mm(p.width),
            mm(p.height),
            if p.drill > 0 {
                format!("{:.3} mm plated drill", mm(p.drill))
            } else {
                "surface mount".into()
            }
        ));
    }
}

pub(super) fn draw_details(
    painter: &egui::Painter,
    fp: &Footprint,
    screen: impl Fn(Point) -> egui::Pos2,
    scale: f32,
    copper: Option<egui::Color32>,
    silk: Option<egui::Color32>,
) {
    if let Some(color) = copper {
        for p in fp.pads.iter().filter(|p| p.custom.is_some()) {
            for ring in eda_engine::custom_land::contours(fp, p, 0) {
                let points = ring.iter().copied().map(&screen).collect();
                let path = eda_model::schematic::SymbolStroke {
                    ink: Default::default(),
                    id: p.id,
                    width: 0,
                    filled: true,
                    vertices: ring,
                };
                super::symbol_art::draw_stroke(
                    painter,
                    &path,
                    points,
                    egui::Stroke::new(0., color),
                );
            }
        }
    }
    for (graphic, color) in fp
        .details
        .copper
        .iter()
        .filter(|r| {
            !r.pad
                .is_some_and(|id| fp.pads.iter().any(|p| p.id == id && p.custom.is_some()))
        })
        .map(|r| (&r.outline, copper))
        .chain(fp.details.top_legend.iter().map(|g| (g, silk)))
    {
        if let Some(color) = color {
            let points = graphic.vertices.iter().copied().map(&screen).collect();
            super::symbol_art::draw_stroke(
                painter,
                graphic,
                points,
                egui::Stroke::new(graphic.width as f32 * scale, color),
            );
        }
    }
}

pub(super) fn draw_slot(
    painter: &egui::Painter,
    fp: &Footprint,
    pad: &eda_model::FootprintPad,
    screen: impl Fn(Point) -> egui::Pos2,
    scale: f32,
) {
    if let Some(slot) = fp.details.slots.iter().find(|s| s.pad == pad.id) {
        let eda_engine::geometry::Shape::Capsule(a, b, _) =
            eda_engine::geometry::placed_bore(pad, Some(slot), pad.position.into(), 0, false)
        else {
            return;
        };
        let ends = [a, b].map(|q| screen(Point::new(q.x.round() as i64, q.y.round() as i64)));
        let diameter = (pad.drill as f32 * scale).max(1.);
        let color = egui::Color32::from_gray(28);
        painter.line_segment(ends, egui::Stroke::new(diameter, color));
        for end in ends {
            painter.circle_filled(end, diameter / 2., color);
        }
    }
}

pub(super) fn encoding_review(ui: &mut egui::Ui, p: &spice::Preview) -> Option<bool> {
    ui.label(egui::RichText::new(format!("{} · {}", p.source, p.encoding.label())).strong())
        .on_hover_text(format!("SHA-256 {}", p.sha256));
    egui::ScrollArea::both()
        .id_salt(("source_preview", &p.source))
        .max_height(120.)
        .show(ui, |ui| {
            ui.monospace(&p.contents);
        });
    ui.horizontal_wrapped(|ui| {
        if ui.button("Confirm Windows-1252").clicked() {
            Some(true)
        } else if ui.button("Cancel").clicked()
            || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            Some(false)
        } else {
            None
        }
    })
    .inner
}

pub(super) fn save_model(asset: &spice::SpiceAsset) -> Option<Result<String, String>> {
    let path = rfd::FileDialog::new()
        .set_file_name("model.lib")
        .save_file()?;
    Some(write_model(asset, &path))
}
fn write_model(asset: &spice::SpiceAsset, path: &std::path::Path) -> Result<String, String> {
    use std::io::Write;
    let write = || -> anyhow::Result<()> {
        let mut tmp =
            tempfile::NamedTempFile::new_in(path.parent().unwrap_or(std::path::Path::new(".")))?;
        tmp.write_all(&eda_format::spice::original_bytes(asset)?)?;
        tmp.persist(path)?;
        Ok(())
    };
    write()
        .map(|()| format!("Saved SPICE source to {}", path.display()))
        .map_err(|e| format!("Cannot save model · {e}"))
}

#[test]
fn vendor_export_distinguishes_success_from_failed_writes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("saved.lib");
    let raw = b"* \xe9 \x80\r\n.model A D";
    let p = spice::Preview::decode("a.lib", raw).unwrap();
    let mut asset = p.discover(Some(&p.sha256)).unwrap().remove(0);
    assert!(
        write_model(&asset, &path)
            .unwrap()
            .contains("Saved SPICE source")
    );
    assert!(
        write_model(&asset, dir.path())
            .unwrap_err()
            .contains("Cannot save model")
    );
    asset.contents.push(' ');
    assert!(write_model(&asset, &path).is_err());
    assert_eq!(std::fs::read(path).unwrap(), raw);
}

#[test]
fn eco_preview_fits_strokes_and_distinguishes_layers() {
    let path = eda_model::schematic::DrawingPath {
        layer: "Eco1.User".into(),
        points: vec![Point::new(-100, 30), Point::new(5, -12)],
        width: 5,
        ..Default::default()
    };
    assert_eq!(
        drawing_bounds(&path).collect::<Vec<_>>(),
        [
            Point::new(-103, 27),
            Point::new(-97, 33),
            Point::new(2, -15),
            Point::new(8, -9)
        ]
    );
    assert_ne!(drawing_color("Eco1.User"), drawing_color("Eco2.User"));
    assert_eq!(drawing_color("Eco1.User"), drawing_color("User.Eco1"));
    assert_eq!(drawing_color("Eco2.User"), drawing_color("User.Eco2"));
}
