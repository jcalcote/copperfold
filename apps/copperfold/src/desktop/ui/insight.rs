//! A popup owns one bounded page. Rendering advances in slices using the
//! live immutable model. One drawing export can run at a time against a
//! revision snapshot prepared on refresh, never by reopening a file.
use super::*;
use egui::{pos2, vec2};
use navigation::EditorView;

use eda_engine::publishing::{Book, preview};
use std::sync::Arc;
pub(super) enum Drawing<'a> {
    Symbol(&'a eda_model::Symbol),
    Footprint(&'a eda_model::Footprint),
    Paper(&'a Arc<ProjectState>, Id, Option<Id>),
    Board(&'a eda_model::Pcb),
    Sheet(&'a eda_model::Schematic, &'a eda_model::Sheet),
}
pub(super) fn library(s: &ProjectState, id: Option<Id>, pcb: bool) -> Option<Drawing<'_>> {
    let id = id?;
    if pcb {
        s.footprints
            .footprints
            .iter()
            .find(|f| f.id == id)
            .map(Drawing::Footprint)
    } else {
        s.symbols
            .symbols
            .iter()
            .find(|f| f.id == id)
            .map(Drawing::Symbol)
    }
}
impl Drawing<'_> {
    pub(super) fn name(&self) -> Option<&str> {
        match self {
            Self::Symbol(s) => Some(&s.name),
            Self::Footprint(f) => Some(&f.name),
            _ => None,
        }
    }
    fn path(&self, i: usize) -> Option<(&[Point], Color32, i32)> {
        use std::slice::from_ref;
        match self {
            Self::Symbol(s) => {
                if let Some(p) = s.pins.get(i) {
                    return Some((from_ref(&p.position), Color32::GOLD, 3));
                }
                let i = i - s.pins.len();
                if let Some(line) = s.artwork.get(i) {
                    return Some((&line.vertices, Color32::LIGHT_BLUE, 0));
                }
                s.annotations
                    .get(i - s.artwork.len())
                    .map(|a| (from_ref(&a.position), Color32::WHITE, 1))
            }
            Self::Footprint(f) => {
                if let Some(p) = f.pads.get(i) {
                    return Some((from_ref(&p.position), Color32::GOLD, 4));
                }
                let i = i - f.pads.len();
                if let Some(line) = f.legend.get(i) {
                    return Some((&line.vertices, Color32::WHITE, 0));
                }
                let i = i - f.legend.len();
                if let Some(h) = f.holes.get(i) {
                    return Some((from_ref(&h.position), Color32::LIGHT_BLUE, 2));
                }
                let i = i - f.holes.len();
                if let Some(line) = f.details.drawings.get(i) {
                    return Some((&line.points, Color32::LIGHT_BLUE, 0));
                }
                let i = i - f.details.drawings.len();
                if let Some(line) = f.details.captions.get(i) {
                    return Some((&line.points, Color32::WHITE, 1));
                }
                let i = i - f.details.captions.len();
                if let Some(line) = f.mask_artwork.get(i) {
                    return Some((&line.vertices, Color32::LIGHT_GREEN, 0));
                }
                f.paste_artwork
                    .get(i - f.mask_artwork.len())
                    .map(|line| (line.vertices.as_slice(), Color32::LIGHT_BLUE, 0))
            }
            _ => None,
        }
    }
}
pub(super) struct Tile<'a> {
    pub name: String,
    pub file: Option<std::path::PathBuf>,
    pub view: Option<EditorView>,
    pub drawing: Option<Drawing<'a>>,
    pub message: String,
}
const W: usize = 300;
const H: usize = 192;
struct Raster {
    image: egui::ColorImage,
    base: [f64; 2],
    scale: f64,
    item: usize,
    vertex: usize,
    texture: Option<egui::TextureHandle>,
    fitting: bool,
    bounds: Option<(Point, Point)>,
    paper: Option<std::sync::mpsc::Receiver<Option<egui::ColorImage>>>,
    problem: Option<&'static str>,
    pad: Vec<Point>,
}
impl Raster {
    fn new(d: &Drawing<'_>) -> Self {
        let (lo, hi) = match d {
            Drawing::Paper(..) | Drawing::Footprint(_) | Drawing::Symbol(_) => {
                (Point::default(), Point::default())
            }
            Drawing::Sheet(_, p) => (Point::default(), Point::new(p.width, p.height)),
            Drawing::Board(b) => {
                let points = &b.board.outline;
                let mut a = points.first().copied().unwrap_or_default();
                let mut z = a;
                for p in points {
                    a.x = a.x.min(p.x);
                    a.y = a.y.min(p.y);
                    z.x = z.x.max(p.x);
                    z.y = z.y.max(p.y)
                }
                (a, z)
            }
        };
        let dx = hi.x as f64 - lo.x as f64;
        let dy = hi.y as f64 - lo.y as f64;
        let scale = ((W - 12) as f64 / dx.max(1.)).min((H - 12) as f64 / dy.max(1.));
        Self {
            base: [
                (W as f64 - dx * scale) * 0.5 - lo.x as f64 * scale,
                (H as f64 - dy * scale) * 0.5 - lo.y as f64 * scale,
            ],
            scale,
            item: 0,
            vertex: 0,
            pad: vec![],
            texture: None,
            fitting: d.name().is_some(),
            bounds: None,
            paper: None,
            problem: None,
            image: egui::ColorImage::filled([W, H], Color32::from_rgb(19, 29, 39)),
        }
    }
    fn advance(&mut self, d: &Drawing<'_>, budget: &mut usize) -> bool {
        if let Drawing::Paper(s, id, page) = d {
            use std::sync::atomic::{AtomicBool, Ordering};
            static RENDERING: AtomicBool = AtomicBool::new(false);
            if let Some(rx) = &self.paper {
                match rx.try_recv() {
                    Ok(Some(image)) => self.image = image,
                    Err(std::sync::mpsc::TryRecvError::Empty) => return false,
                    _ => self.problem = Some("Drawing preview unavailable"),
                }
                return true;
            }
            if !RENDERING.swap(true, Ordering::AcqRel) {
                let (tx, rx) = std::sync::mpsc::channel();
                let (s, id, page) = (Arc::clone(s), *id, *page);
                self.paper = Some(rx);
                std::thread::spawn(move || {
                    struct End;
                    impl Drop for End {
                        fn drop(&mut self) {
                            RENDERING.store(false, Ordering::Release)
                        }
                    }
                    let _end = End;
                    let _ = tx.send((|| {
                        let book = Book::read(&s).ok()?;
                        let doc = book.documents.iter().find(|v| v.id == id)?;
                        let index = if let Some(p) = page {
                            doc.sheets.iter().position(|v| v.id == p)?
                        } else {
                            0
                        };
                        doc.sheets.get(index)?;
                        let (w, h, bytes) = preview(&doc.render(&s, index).ok()?, 600).ok()?;
                        Some(egui::ColorImage::from_rgba_unmultiplied(
                            [w as usize, h as usize],
                            &bytes,
                        ))
                    })());
                });
            }
            return false;
        }
        while *budget > 0 {
            *budget -= 1;
            let mut i = self.item;
            use std::slice::from_ref as point;
            let mut frame = [Point::default(); 5];
            let (path, color, radius, close): (&[Point], _, _, _) = match d {
                Drawing::Paper(..) => unreachable!(),
                Drawing::Symbol(_) | Drawing::Footprint(_) => {
                    let Some((line, color, width)) = d.path(i) else {
                        if !self.fitting {
                            return true;
                        }
                        let Some((a, b)) = self.bounds else {
                            self.problem = Some("Empty item");
                            return true;
                        };
                        let size = [
                            (b.x as f64 - a.x as f64).max(1.),
                            (b.y as f64 - a.y as f64).max(1.),
                        ];
                        self.scale = ((W - 16) as f64 / size[0]).min((H - 16) as f64 / size[1]);
                        self.base = [
                            W as f64 / 2. - (a.x as f64 + b.x as f64) * 0.5 * self.scale,
                            H as f64 / 2. - (a.y as f64 + b.y as f64) * 0.5 * self.scale,
                        ];
                        self.fitting = false;
                        self.item = 0;
                        continue;
                    };
                    let (line, width) = if let Drawing::Footprint(f) = d
                        && let Some(pad) = f.pads.get(i)
                    {
                        if self.vertex == 0 {
                            self.pad = eda_engine::geometry::placed_land(
                                pad,
                                pad.position.into(),
                                0,
                                false,
                            )
                            .outline(16)
                            .into_iter()
                            .map(|q| Point::new(q.x.round() as i64, q.y.round() as i64))
                            .collect();
                            if let Some(&first) = self.pad.first() {
                                self.pad.push(first)
                            }
                        }
                        (self.pad.as_slice(), 1)
                    } else {
                        (line, width)
                    };
                    if self.fitting {
                        if let Some(&v) = line.get(self.vertex) {
                            let (a, b) = self.bounds.get_or_insert((v, v));
                            a.x = a.x.min(v.x);
                            a.y = a.y.min(v.y);
                            b.x = b.x.max(v.x);
                            b.y = b.y.max(v.y);
                            self.vertex += 1;
                        }
                        if self.vertex >= line.len() {
                            self.vertex = 0;
                            self.item += 1
                        }
                        continue;
                    }
                    (line, color, width, false)
                }
                Drawing::Board(b) => {
                    if i == 0 {
                        (&b.board.outline, Color32::WHITE, 0, true)
                    } else if let Some(t) = b.tracks.get(i - 1) {
                        (
                            &t.vertices,
                            if t.layer == Layer::TopCopper {
                                Color32::LIGHT_RED
                            } else {
                                Color32::LIGHT_BLUE
                            },
                            0,
                            false,
                        )
                    } else if let Some(v) = b.vias.get(i - 1 - b.tracks.len()) {
                        (point(&v.position), Color32::LIGHT_GREEN, 1, false)
                    } else if let Some(c) = b.components.get(i - 1 - b.tracks.len() - b.vias.len())
                    {
                        (point(&c.position), Color32::GOLD, 2, false)
                    } else {
                        return true;
                    }
                }
                Drawing::Sheet(s, p) => {
                    if i == 0 {
                        frame[1].x = p.width;
                        frame[2] = Point::new(p.width, p.height);
                        frame[3].y = p.height;
                        (&frame, Color32::WHITE, 0, false)
                    } else {
                        i -= 1;
                        macro_rules! on_sheet {
                            ($x:expr) => {
                                if $x.sheet_id != p.id {
                                    self.item += 1;
                                    continue;
                                }
                            };
                        }
                        if let Some(w) = s.wires.get(i) {
                            on_sheet!(w);
                            (&w.vertices, Color32::LIGHT_GREEN, 0, false)
                        } else if let Some(c) = s.components.get(i - s.wires.len()) {
                            on_sheet!(c);
                            (point(&c.position), Color32::GOLD, 2, false)
                        } else if let Some(l) = s.labels.get(i - s.wires.len() - s.components.len())
                        {
                            on_sheet!(l);
                            (point(&l.position), Color32::LIGHT_BLUE, 1, false)
                        } else if let Some(block) = p
                            .symbols
                            .get(i - s.wires.len() - s.components.len() - s.labels.len())
                        {
                            let a = block.position;
                            let sz = block.dimensions();
                            let z = Point::new(a.x.saturating_add(sz.x), a.y.saturating_add(sz.y));
                            frame = [a, Point::new(z.x, a.y), z, Point::new(a.x, z.y), a];
                            (&frame, Color32::LIGHT_BLUE, 0, false)
                        } else if let Some(bus) = p.buses.get(
                            i - s.wires.len()
                                - s.components.len()
                                - s.labels.len()
                                - p.symbols.len(),
                        ) {
                            (&bus.vertices, Color32::LIGHT_BLUE, 0, false)
                        } else {
                            return true;
                        }
                    }
                }
            };
            let xy = |p: Point| {
                let y = self.base[1] + self.scale * p.y as f64;
                [
                    self.base[0] + self.scale * p.x as f64,
                    if matches!(d, Drawing::Board(_) | Drawing::Footprint(_)) {
                        H as f64 - y
                    } else {
                        y
                    },
                ]
            };
            if let Some(&a) = path.get(self.vertex) {
                let [x, y] = xy(a);
                let [u, v] = xy(path.get(self.vertex + 1).copied().unwrap_or(if close {
                    path[0]
                } else {
                    a
                }));
                let steps = ((u - x).abs().max((v - y).abs()).ceil() as usize).clamp(1, W * 2);
                for j in 0..=steps {
                    let k = j as f64 / steps as f64;
                    let x = (x + (u - x) * k).round() as i32;
                    let y = (y + (v - y) * k).round() as i32;
                    if x >= 0 && x < W as i32 && y >= 0 && y < H as i32 {
                        for dx in -radius..=radius {
                            for dy in -radius..=radius {
                                let a = (x + dx).clamp(0, W as i32 - 1) as usize;
                                let b = (y + dy).clamp(0, H as i32 - 1) as usize;
                                self.image[(a, b)] = color;
                            }
                        }
                    }
                }
                self.vertex += 1;
            }
            if self.vertex >= path.len() {
                self.item += 1;
                self.vertex = 0
            }
        }
        false
    }
}

#[derive(Default)]
struct Popup {
    anchor: Option<egui::Id>,
    revision: u64,
    page: usize,
    capacity: usize,
    last: f64,
    rasters: Vec<Option<Raster>>,
    previous: Option<Rect>,
    blocked: bool,
    checked: Option<f64>,
    missing: Vec<bool>,
}
pub(super) fn icon(r: &egui::Response) -> Rect {
    Rect::from_min_size(r.rect.min, vec2(18., r.rect.height().min(18.)))
}
pub(super) fn trigger<'a>(
    r: &egui::Response,
    rect: Rect,
    identity: impl std::hash::Hash + std::fmt::Debug,
    revision: u64,
    owner: &str,
    count: usize,
    build: impl Fn(usize) -> Tile<'a>,
) -> Option<EditorView> {
    let ctx = &r.ctx;
    let id = egui::Id::unique(("insight", ctx.viewport_id()));
    let state = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<std::sync::Arc<std::sync::Mutex<Popup>>>(id)
            .clone()
    });
    let mut p = state.lock().ok()?;
    let key = r.id.with(identity);
    let (time, mouse, pressed, esc) = ctx.input(|i| {
        (
            i.time,
            i.pointer.hover_pos(),
            i.pointer.any_pressed(),
            i.key_pressed(egui::Key::Escape),
        )
    });
    let over = r.hovered() && mouse.is_some_and(|m| rect.contains(m));
    if over && p.anchor != Some(key) {
        *p = Popup {
            anchor: Some(key),
            revision,
            ..Default::default()
        }
    }
    if p.anchor != Some(key) {
        return None;
    }
    let inside = mouse.is_some_and(|m| p.previous.is_some_and(|area| area.expand(3.).contains(m)));
    if esc || pressed && !inside || p.revision != revision {
        p.blocked = true;
        p.rasters.clear()
    }
    if p.blocked || !over && !inside && time - p.last > 0.26 {
        if !over {
            *p = Popup::default()
        }
        return None;
    }
    if over || inside {
        p.last = time
    } else {
        ctx.request_repaint()
    }

    let screen = ctx.content_rect().shrink(4.);
    let columns = if count > 1 && screen.width() > 430. {
        2
    } else {
        1
    };
    let rows = if count > columns && screen.height() > 370. {
        2
    } else {
        1
    };
    let capacity = columns * rows;
    if p.capacity != capacity {
        p.capacity = capacity;
        p.rasters.clear();
        p.checked = None;
        p.page = 0;
    }
    let pages = count.div_ceil(capacity).max(1);
    p.page = p.page.min(pages - 1);
    let size = vec2(
        screen.width().min(if columns == 1 { 322. } else { 560. }),
        screen.height().min(if rows == 1 { 268. } else { 432. }),
    )
    .max(vec2(80., 80.));
    let x = if rect.right() + size.x <= screen.right() {
        rect.right()
    } else {
        rect.left() - size.x
    };
    let y = if x < screen.left() {
        if rect.bottom() + size.y <= screen.bottom() {
            rect.bottom()
        } else {
            rect.top() - size.y
        }
    } else {
        rect.top() - 16.
    };
    let pos = pos2(x, y).clamp(screen.min, (screen.max - size).max(screen.min));
    let mut selected = None;
    let mut budget = 1800;
    let shown = egui::Area::new(id.with(key))
        .order(egui::Order::Foreground)
        .movable(false)
        .fixed_pos(pos)
        .default_size(size)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let width = size.x - 18.;
                ui.set_width(width);
                ui.add(egui::Label::new(egui::RichText::new(owner).strong()).truncate())
                    .on_hover_text(owner);
                if pages > 1 {
                    let before = p.page;
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(p.page > 0, egui::Button::new("<"))
                            .on_hover_text("Previous")
                            .clicked()
                        {
                            p.page -= 1
                        }
                        ui.label(format!("{} / {}", p.page + 1, pages));
                        if ui
                            .add_enabled(p.page + 1 < pages, egui::Button::new(">"))
                            .on_hover_text("Next")
                            .clicked()
                        {
                            p.page += 1
                        }
                    });
                    if before != p.page {
                        p.checked = None;
                        p.rasters.clear()
                    }
                }
                if count == 0 {
                    ui.label("No schematic or PCB previews available");
                }
                let unit = vec2(
                    (width - 10.) / columns as f32,
                    ((size.y - 78.) / rows as f32).max(24.),
                );
                let start = p.page * capacity;
                let mut visible = visible_page(start, count, capacity, build);
                // Only the visible page, on entry or a periodic disk check.
                // Recheck before activation even between refreshes.
                if p.checked.is_none_or(|t| time - t >= 0.75)
                    || ctx.input(|i| i.pointer.primary_released())
                {
                    p.missing = visible
                        .iter()
                        .map(|t| t.file.as_ref().is_some_and(|path| !path.is_file()))
                        .collect();
                    p.checked = Some(time);
                }
                for (t, missing) in visible.iter_mut().zip(&p.missing) {
                    if *missing {
                        t.drawing = None;
                        t.view = None;
                        t.message = "Missing · Repair project files".into();
                    }
                }
                p.rasters.resize_with(visible.len(), || None);
                for (row, line) in visible.chunks(columns).enumerate() {
                    ui.horizontal(|ui| {
                        for (column, t) in line.iter().enumerate() {
                            let (area, response) = ui.allocate_exact_size(
                                unit,
                                if t.view.is_some() {
                                    egui::Sense::click()
                                } else {
                                    egui::Sense::hover()
                                },
                            );
                            if response.clicked() {
                                selected = t.view
                            }
                            let painter = ui.painter_at(area);
                            painter.rect_filled(
                                area,
                                3.,
                                if response.hovered() {
                                    ui.visuals().selection.bg_fill
                                } else {
                                    ui.visuals().faint_bg_color
                                },
                            );
                            let caption = area.shrink(3.);
                            let mut message = t.message.as_str();
                            if let Some(d) = &t.drawing {
                                let raster = p.rasters[row * columns + column]
                                    .get_or_insert_with(|| Raster::new(d));
                                if raster.texture.is_none() && raster.advance(d, &mut budget) {
                                    raster.texture = Some(ctx.load_texture(
                                        "Design Insight",
                                        raster.image.clone(),
                                        Default::default(),
                                    ))
                                }
                                if let Some(error) = raster.problem {
                                    message = error;
                                } else if let Some(texture) = &raster.texture {
                                    if let Drawing::Symbol(sym) = d
                                        && sym.artwork.is_empty()
                                        && sym.pins.len() <= 512
                                    {
                                        let rect = Rect::from_min_max(
                                            caption.min + vec2(0., 18.),
                                            caption.max,
                                        )
                                        .shrink(5.);
                                        let p = painter.with_clip_rect(rect);
                                        p.rect_filled(rect, 0., Color32::from_rgb(248, 247, 235));
                                        let [lo, _, hi, _] = symbol_body_corners(sym);
                                        let (mut a, mut b) = raster.bounds.unwrap_or((lo, hi));
                                        a.x = a.x.min(lo.x);
                                        a.y = a.y.min(lo.y);
                                        b.x = b.x.max(hi.x);
                                        b.y = b.y.max(hi.y);
                                        let view = View {
                                            rect,
                                            camera: Camera::fit(rect, (a, b)),
                                            pcb_origin: None,
                                        };
                                        symbol_fields::draw_preview(&p, &view, sym);
                                    } else {
                                        let scale = (caption.width() / texture.size_vec2().x).min(
                                            (caption.height() - 18.).max(1.)
                                                / texture.size_vec2().y,
                                        );
                                        painter.image(
                                            texture.id(),
                                            Rect::from_center_size(
                                                caption.center() + vec2(0., 9.),
                                                texture.size_vec2() * scale,
                                            ),
                                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                            Color32::WHITE,
                                        );
                                    }
                                } else {
                                    message = "Rendering…";
                                    ctx.request_repaint()
                                }
                            }
                            painter.text(
                                caption.min,
                                egui::Align2::LEFT_TOP,
                                &t.name,
                                egui::FontId::proportional(13.),
                                ui.visuals().text_color(),
                            );
                            if !message.is_empty() {
                                let galley = painter.layout(
                                    message.into(),
                                    egui::FontId::proportional(13.),
                                    ui.visuals().text_color(),
                                    caption.width(),
                                );
                                painter.galley(
                                    caption.center() - galley.size() / 2.,
                                    galley,
                                    Color32::WHITE,
                                );
                            }
                            response.on_hover_text(format!("{owner}\n{}", t.name));
                        }
                    });
                }
            });
        });
    p.previous = Some(shown.response.rect);
    if selected.is_some() {
        p.blocked = true
    }
    selected
}

fn visible_page<T>(
    start: usize,
    count: usize,
    capacity: usize,
    build: impl Fn(usize) -> T,
) -> Vec<T> {
    (start..count.min(start + capacity)).map(build).collect()
}

/// Replaced atomically with every editor snapshot, including reloads and
/// membership changes. Sheet indices refer to the unprojected schematic.
#[derive(Default)]
pub(super) struct Index {
    pub numbers: HashMap<Id, usize>,
    pub positions: HashMap<Id, usize>,
    pub display: HashMap<Id, usize>,
    pub missing: std::collections::BTreeSet<String>,
    pub checked: Option<Instant>,
    grid: Vec<EditorView>,
    pub parents: HashMap<Id, Id>,
    docs: HashMap<EditorView, usize>,
    sheets: HashMap<Id, usize>,
    source: Option<Arc<ProjectState>>,
}
impl Index {
    pub fn member<'a>(
        &self,
        state: &'a ProjectState,
        v: EditorView,
    ) -> Option<&'a eda_model::DocumentRef> {
        state.manifest.documents.get(*self.docs.get(&v)?)
    }
    pub fn new(state: &ProjectState) -> Self {
        let m = &state.manifest;
        let positions = m
            .project_order()
            .into_iter()
            .enumerate()
            .map(|(i, id)| (id, i + 1))
            .collect::<HashMap<_, _>>();
        let display = m
            .display_order
            .iter()
            .enumerate()
            .map(|(i, &id)| (id, i))
            .collect();
        let mut docs = HashMap::new();
        let mut grid = vec![];
        for (i, d) in m.documents.iter().enumerate() {
            let tab = match d.kind {
                DocumentKind::Schematic if d.id == state.schematic.id => Tab::Schematic,
                DocumentKind::Schematic => Tab::Child(d.id),
                DocumentKind::Pcb => Tab::Pcb,
                DocumentKind::OutputJob => Tab::OutputJob(d.id),
                DocumentKind::Drawing => Tab::Drawing(d.id),
                DocumentKind::ActiveBom => Tab::Bom,
                DocumentKind::SymbolLibrary => Tab::Symbols,
                DocumentKind::FootprintLibrary => Tab::Footprints,
            };
            let v = EditorView::Document(tab);
            docs.insert(v, i);
            if tab.is_schematic() || tab == Tab::Pcb {
                grid.push(v)
            }
        }
        grid.sort_by_key(|v| positions[&m.documents[docs[v]].id]);
        let mut sheets = HashMap::new();
        for (i, p) in state.schematic.sheets.iter().enumerate() {
            sheets.entry(state.schematic.file_id(p)).or_insert(i);
        }
        let files = state
            .schematic
            .sheets
            .iter()
            .map(|s| (s.id, state.schematic.file_id(s)))
            .collect::<HashMap<_, _>>();
        let mut parents = HashMap::new();
        for sheet in &state.schematic.sheets {
            for symbol in &sheet.symbols {
                if let Some(&child) = files.get(&symbol.child)
                    && child != files[&sheet.id]
                {
                    parents.entry(child).or_insert(files[&sheet.id]);
                }
            }
        }
        Self {
            source: m
                .documents
                .iter()
                .any(|v| v.kind == DocumentKind::Drawing)
                .then(|| Arc::new(state.clone())),
            parents,
            numbers: if eda_engine::numbering::automatic(m)
                && let Ok(n) = eda_engine::numbering::load(m, &state.schematic)
            {
                let mut badges = HashMap::new();
                for (i, id) in n.order.iter().enumerate() {
                    if let Some(page) = state.schematic.sheets.iter().find(|p| p.id == *id) {
                        badges.entry(state.schematic.file_id(page)).or_insert(i + 1);
                    }
                }
                badges
            } else {
                HashMap::new()
            },
            positions,
            display,
            docs,
            grid,
            sheets,
            ..Default::default()
        }
    }
}
impl DesktopApp {
    pub(super) fn insight(
        &self,
        r: &egui::Response,
        rect: Rect,
        single: Option<EditorView>,
    ) -> Option<EditorView> {
        let s = self.state.as_ref()?;
        let path = &self.client.record.manifest_path;
        let revision = self.revision?;
        let owner = format!(
            "{} · {}",
            path.parent()?
                .file_name()
                .unwrap_or_default()
                .to_string_lossy(),
            path.display()
        );
        let index = &self.documents.nav.insight;
        let item = match single {
            Some(EditorView::Document(Tab::Drawing(id))) => {
                self.documents.nav.drawing_views.get(&id).map(|v| v.0)
            }
            Some(EditorView::Document(tab)) => {
                tab.library().and_then(|i| self.libraries[i].current_id())
            }
            _ => None,
        };
        trigger(
            r,
            rect,
            (self.session(), path, single, item),
            revision.sequence,
            &owner,
            if single.is_some() {
                1
            } else {
                index.grid.len()
            },
            |i| {
                let v = single.unwrap_or_else(|| index.grid[i]);
                let mut tile = Tile {
                    name: v.kind().into(),
                    file: None,
                    view: None,
                    drawing: None,
                    message: format!("{} · Preview unavailable", v.kind()),
                };
                let Some(doc) = index
                    .docs
                    .get(&v)
                    .and_then(|&n| s.manifest.documents.get(n))
                else {
                    return tile;
                };
                tile.name = format!("{}  {}", index.positions[&doc.id], doc.path);
                if !self.documents.pending.contains_key(&doc.id)
                    && !matches!(v,EditorView::Document(Tab::Drawing(_)) if self.documents.dirty.contains(&doc.id))
                {
                    tile.file = Some(path.with_file_name(&doc.path));
                }
                if index.missing.contains(&doc.path) {
                    tile.message = "Missing · Repair project files".into();
                    return tile;
                }
                if let EditorView::Document(tab) = v
                    && (tab.is_design()
                        || tab.library().is_some()
                        || matches!(tab, Tab::Drawing(_)))
                {
                    if single.is_some()
                        && !self.documents.nav.opened.contains(&doc.id)
                        && !self.documents.tabs.contains(&tab)
                    {
                        tile.message = format!("Open {} to Generate Preview", doc.path);
                        tile.view = Some(v);
                    } else {
                        let sch = self
                            .documents
                            .full_schematic
                            .as_ref()
                            .unwrap_or(&s.schematic);
                        tile.drawing = if let Tab::Drawing(id) = tab {
                            index.source.as_ref().map(|s| Drawing::Paper(s, id, item))
                        } else if let Some(i) = tab.library() {
                            tile.view = Some(v);
                            tile.message = "Empty library or no item selected".into();
                            library(s, item, i == 1)
                        } else if tab == Tab::Pcb {
                            Some(Drawing::Board(&s.pcb))
                        } else {
                            index
                                .sheets
                                .get(&doc.id)
                                .and_then(|&i| sch.sheets.get(i))
                                .map(|p| Drawing::Sheet(sch, p))
                        };
                        if let Some(d) = &tile.drawing {
                            if let Some(name) = d.name() {
                                tile.name = format!("{name} · {}", tile.name);
                            }
                            tile.view = Some(v);
                            tile.message.clear();
                        }
                    }
                }
                tile
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eligible_closed_libraries_remember_the_preview_item() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("closed.edaproj");
        let s = eda_engine::fixture::power_io();
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        for (tab, id) in [
            (Tab::Symbols, s.symbols.symbols.last().unwrap().id),
            (Tab::Footprints, s.footprints.footprints.last().unwrap().id),
        ] {
            let i = tab.library().unwrap();
            app.select_tab(tab);
            app.libraries[i].select(id);
            app.select_tab(Tab::Schematic);
            app.finish_close(tab);
            assert!(!app.documents.tabs.contains(&tab));
            let item = app.libraries[i].current_id();
            assert_eq!(item, Some(id));
            assert!(library(&s, item, i == 1).is_some());
        }
    }
    #[test]
    fn insight_only_materializes_visible_tiles() {
        let page = visible_page(100, 10000, 4, |i| {
            assert!((100..104).contains(&i));
            i
        });
        assert_eq!(page, [100, 101, 102, 103]);
        let mut state = eda_engine::fixture::power_io();
        let first = Index::new(&state);
        state.manifest.addition_order.reverse();
        let second = Index::new(&state);
        assert_eq!(
            first.grid.into_iter().rev().collect::<Vec<_>>(),
            second.grid
        );
        assert_ne!(first.positions, second.positions);
    }
    #[test]
    fn insight_slices_and_refits_live_content() {
        let mut state = eda_engine::fixture::power_io();
        let render = |s: &eda_model::Schematic| {
            let d = Drawing::Sheet(s, &s.sheets[0]);
            let mut raster = Raster::new(&d);
            assert!(!raster.advance(&d, &mut 1));
            assert!(raster.advance(&d, &mut 100000));
            raster.image
        };
        let first = render(&state.schematic);
        state.schematic.components.clear();
        state.schematic.wires.clear();
        assert_ne!(first, render(&state.schematic));
        let d = Drawing::Board(&state.pcb);
        let mut raster = Raster::new(&d);
        assert!(raster.advance(&d, &mut 100000));
        assert!(raster.image.pixels.contains(&Color32::WHITE));
    }
}
