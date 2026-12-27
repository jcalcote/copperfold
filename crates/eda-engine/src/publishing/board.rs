use super::*;
use crate::{
    export::{Item, plot_items},
    geometry::P,
};
#[derive(Debug, Clone, Copy)]
pub(super) struct Board {
    pub origin: XY,
    pub size: XY,
    pub mirror: bool,
}
impl Board {
    pub fn new(s: &ProjectState, mirror: bool) -> Result<Self> {
        let outline = &s.pcb.board.outline;
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for &pt in outline {
            let [x, y] = xy(pt);
            for (i, v) in [x, -y].into_iter().enumerate() {
                low[i] = low[i].min(v);
                high[i] = high[i].max(v);
            }
        }
        let size = [high[0] - low[0], high[1] - low[1]];
        ensure!(size.iter().all(|w| *w > 0.), "A board outline is required");
        Ok(Self {
            origin: low,
            size,
            mirror,
        })
    }
    pub fn point(&self, p: P) -> XY {
        let x = p.x * MM - self.origin[0];
        [
            if self.mirror { self.size[0] - x } else { x },
            -p.y * MM - self.origin[1],
        ]
    }
    pub fn draw(
        &self,
        p: &mut Page,
        s: &ProjectState,
        layers: &[String],
        holes: Option<u64>,
    ) -> Result<()> {
        ensure!(
            eda_model::OutputJob::valid_layers(layers),
            "Invalid print layers"
        );
        let art = crate::artwork::placed(s);
        for layer in layers {
            if let Some(l) = eda_model::Layer::from_plot(layer) {
                ensure!(l.bit() & s.pcb.board.mask() != 0, "Missing layer {layer}");
            }
            let color = &rgb(layer_color(layer));
            let paint = p.tint(color);
            for item in plot_items(s, layer, &art)? {
                self.item(p, &item, color, &paint);
            }
        }
        if let Some(mask) = holes {
            for group in drills::groups(s)?
                .into_iter()
                .filter(|g| g.layers & mask != 0)
            {
                for &(center, slot) in &group.hits {
                    if let Some((a, b)) = slot {
                        // SVG round caps describe the same swept tool as NC G85.
                        p.line(self.point(a), self.point(b), "black", group.width + 0.05);
                        p.line(
                            self.point(a),
                            self.point(b),
                            "white",
                            (group.width - 0.05).max(0.001),
                        );
                    } else {
                        let [cx, cy] = self.point(center);
                        let radius = group.width / 2.;
                        let _ = write!(
                            p.svg,
                            r#"<circle cx="{cx}" cy="{cy}" r="{radius}" fill="white" stroke="black" stroke-width="0.05"/>"#
                        );
                    }
                }
            }
        }
        Ok(())
    }
    fn item(&self, p: &mut Page, item: &Item, color: &str, paint: &str) {
        match *item {
            Item::Region(ref points) | Item::Clear(ref points) => {
                let fill = if matches!(item, Item::Clear(_)) {
                    "white"
                } else {
                    color
                };
                p.path(
                    &points.iter().map(|&q| self.point(q)).collect::<Vec<_>>(),
                    "none",
                    0.,
                    fill,
                );
            }
            Item::Draw {
                width, from, to, ..
            } => p.line(self.point(from), self.point(to), color, width * MM),
            Item::Flash {
                shape,
                width,
                height,
                at,
                ..
            } => self.flash(
                p,
                at,
                [width, height],
                if shape == "C" { width / 2. } else { 0. },
                paint,
            ),
            Item::RoundedFlash {
                width,
                height,
                radius,
                at,
                angle,
                ..
            } => {
                if angle != 0. {
                    let [x, y] = self.point(at);
                    let t = if self.mirror { angle } else { -angle };
                    let _ = write!(p.svg, r#"<g transform="rotate({t} {x} {y})">"#);
                }
                self.flash(p, at, [width, height], radius, paint);
                if angle != 0. {
                    p.svg.push_str("</g>");
                }
            }
        }
    }
    fn flash(&self, p: &mut Page, at: P, d: XY, r: f64, paint: &str) {
        let [cx, cy] = self.point(at);
        let [w, h] = d.map(|v| v * MM);
        let _ = write!(
            p.svg,
            r#"<rect x="{}" y="{}" width="{w}" height="{h}" rx="{}" fill="{paint}"/>"#,
            cx - w / 2.,
            cy - h / 2.,
            r * MM
        );
    }
}
pub fn layer_color(layer: &str) -> [u8; 3] {
    match layer {
        "top_copper" => [176, 45, 41],
        "bottom_copper" => [38, 88, 145],
        "top_silkscreen" | "bottom_silkscreen" => [16, 35, 39],
        "board_outline" | "mechanical_1" => [17; 3],
        _ if layer.ends_with("_mask") => [39, 129, 110],
        _ if layer.ends_with("_paste") => [128, 100, 151],
        _ => [156, 110, 37],
    }
}

fn foil(layer: &str) -> u64 {
    eda_model::Layer::from_plot(layer).map_or(0, eda_model::Layer::bit)
}

// Keep the board datum centered even with one-sided artwork or mirrored output.
impl Board {
    fn include(&self, size: &mut XY, at: P, aperture: XY) {
        let q = self.point(at);
        for i in 0..2 {
            size[i] = size[i].max((2. * q[i] - self.size[i]).abs() + aperture[i]);
        }
    }
    fn measure(&self, size: &mut XY, item: &Item) {
        match *item {
            Item::Region(ref points) => {
                for &q in points {
                    self.include(size, q, [0.; 2]);
                }
            }
            Item::Clear(_) => (),
            Item::Draw {
                from, to, width, ..
            } => {
                for q in [from, to] {
                    self.include(size, q, [width * MM; 2]);
                }
            }
            Item::Flash {
                at, width, height, ..
            } => self.include(size, at, [width * MM, height * MM]),
            Item::RoundedFlash {
                at,
                width,
                height,
                radius,
                angle,
                ..
            } => {
                let (s, c) = angle.to_radians().sin_cos();
                let (w, h) = (width - 2. * radius, height - 2. * radius);
                self.include(
                    size,
                    at,
                    [
                        (w * c.abs() + h * s.abs() + 2. * radius) * MM,
                        (w * s.abs() + h * c.abs() + 2. * radius) * MM,
                    ],
                );
            }
        }
    }
}
const RIM: f64 = 0.05;

fn default_board_layers(s: &ProjectState) -> Vec<String> {
    let mut layers: Vec<String> = Vec::new();
    for row in s.pcb.board.stackup().into_iter().rev() {
        if row.layer.bit() != 0 {
            let key = row.layer.gerber();
            if !layers.contains(&key) {
                layers.push(key);
            }
        }
    }
    layers.push("top_silkscreen".into());
    layers.push("board_outline".into());
    layers
}

/// Default composite for direct board printing without an explicit profile:
/// all stack copper foils in physical back-to-front order, then top overlay
/// and board outline. Independent of Output Job settings and project state.
pub fn default_board_print(s: &ProjectState) -> Print {
    Print {
        layers: default_board_layers(s),
        ..Book::default().board
    }
}

impl Book {
    /// Board profile when a caller passes no explicit profile. Preserves job
    /// settings, replacing only an uncustomized legacy top-only layer list
    /// with the board's stack copper layers.
    pub fn effective_board_print(&self, s: &ProjectState) -> Print {
        let mut print = self.board.clone();
        if print.layers == Print::default().layers {
            print.layers = default_board_layers(s);
        }
        print
    }
}

struct Bore {
    a: XY,
    b: XY,
    width: f64,
}
impl Bore {
    fn aperture(&self) -> Opening {
        let [x, y] = self.a;
        let [u, v] = self.b;
        let r = self.width / 2.;
        let d = (x - u).hypot(y - v);
        let path = if d == 0. {
            format!(
                "M {} {y} a {r} {r} 0 1 0 {} 0 a {r} {r} 0 1 0 {} 0 Z",
                x + r,
                -2. * r,
                2. * r
            )
        } else {
            let (nx, ny) = ((y - v) * r / d, (u - x) * r / d);
            format!(
                "M {} {} L {} {} A {r} {r} 0 0 0 {} {} L {} {} A {r} {r} 0 0 0 {} {} Z",
                x + nx,
                y + ny,
                u + nx,
                v + ny,
                u - nx,
                v - ny,
                x - nx,
                y - ny,
                x + nx,
                y + ny
            )
        };
        Opening {
            path,
            min: [x.min(u) - r, y.min(v) - r],
            max: [x.max(u) + r, y.max(v) + r],
        }
    }
}

struct Opening {
    path: String,
    min: XY,
    max: XY,
}
impl Opening {
    fn contour(b: &Board, vertices: &[P]) -> Self {
        let mut path = String::from("M");
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for &vertex in vertices {
            let pt = b.point(vertex);
            let _ = write!(path, "{} {} ", pt[0], pt[1]);
            for i in 0..2 {
                min[i] = min[i].min(pt[i]);
                max[i] = max[i].max(pt[i]);
            }
        }
        path.push('Z');
        Self { path, min, max }
    }
}

// Each even-odd path may contain only disjoint openings. Intersect clips
// for overlapping boxes so stacked drills and nested voids never cancel.
// Simple vector clips also avoid unordered soft-mask dictionaries in PDF.
fn clip(p: &mut Page, frame: &str, mut cuts: Vec<&Opening>) -> usize {
    cuts.sort_by(|a, b| a.min[0].total_cmp(&b.min[0]));
    let mut groups: Vec<(String, Vec<&Opening>)> = Vec::new();
    for cut in cuts {
        let index = groups
            .iter_mut()
            .position(|(_, active)| {
                active.retain(|o| o.max[0] >= cut.min[0]);
                active
                    .iter()
                    .all(|o| o.max[1] < cut.min[1] || o.min[1] > cut.max[1])
            })
            .unwrap_or_else(|| {
                groups.push(Default::default());
                groups.len() - 1
            });
        groups[index].0.push_str(&cut.path);
        groups[index].1.push(cut);
    }
    for (path, _) in &groups {
        let n = p.svg.len();
        let _ = write!(
            p.svg,
            r#"<defs><clipPath id="cut{n}"><path clip-rule="evenodd" d="{frame}{path}"/></clipPath></defs><g clip-path="url(#cut{n})">"#
        );
    }
    groups.len()
}

pub fn print(s: &ProjectState, settings: &Print) -> Result<Page> {
    s.manifest
        .require(&[eda_model::DocumentKind::Pcb])
        .map_err(anyhow::Error::msg)?;
    let b = Board::new(s, settings.mirror)?;
    let mut f = settings.clone();
    f.paper.get_or_insert([297., 210.]);
    ensure!(!f.layers.is_empty(), "Select one or more layers");
    ensure!(
        f.layers
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            == f.layers.len(),
        "Invalid or duplicate print layers"
    );
    for layer in f.layers.iter().chain(f.layer_colors.keys()) {
        let bit = foil(layer);
        ensure!(
            if bit != 0 {
                bit & s.pcb.board.mask() != 0
            } else {
                eda_model::OutputJob::GERBER_LAYERS.contains(&layer.as_str())
                    || crate::drawings::layer_id(layer)
                        .is_some_and(|id| s.pcb.board.drawings.get(id).is_some())
            },
            "Missing layer {layer}. Remove it in Pages."
        );
    }
    let art = crate::artwork::placed(s);
    let groups = if f.holes { drills::groups(s)? } else { vec![] };
    let copper = f.layers.iter().any(|l| foil(l) != 0);
    let surface = f
        .layers
        .iter()
        .any(|l| l.starts_with("top_") || l.starts_with("bottom_"));
    let mut extent = b.size;
    let mut layers = Vec::new();
    for layer in &f.layers {
        let drawing = crate::drawings::layer_id(layer);
        let items = if let Some(id) = drawing {
            crate::drawings::plot(s, id)
        } else {
            plot_items(s, layer, &art)?
        };
        for item in &items {
            b.measure(&mut extent, item);
        }
        let span = if drawing.is_some() {
            0
        } else if copper {
            foil(layer)
        } else if layer.starts_with("top_") {
            1
        } else if layer.starts_with("bottom_") {
            2
        } else if !surface && Some(layer) == f.layers.last() {
            u64::MAX
        } else {
            0
        };
        let mut holes = Vec::new();
        for group in groups.iter().filter(|g| g.layers & span != 0) {
            for &(center, slot) in &group.hits {
                let (a, z) = slot.unwrap_or((center, center));
                for q in [a, z] {
                    b.include(&mut extent, q, [group.width + RIM; 2]);
                }
                holes.push(Bore {
                    a: b.point(a),
                    b: b.point(z),
                    width: group.width,
                });
            }
        }
        layers.push((layer, items, holes));
    }
    let (size, origin, scale) = f.layout(extent)?;
    let mut p = Page::new(format!("{} · PCB", s.manifest.name), size, f.color);
    let [x, y] = [0, 1].map(|i| (b.size[i] - extent[i]) / 2.);
    let [w, h] = extent;
    p.group([origin[0] - x * scale, origin[1] - y * scale], scale);
    let mut ink = false;
    let frame = format!("M {x} {y} h {w} v {h} h {} Z", -w);
    for (layer, items, holes) in layers {
        let color = rgb(f
            .layer_colors
            .get(layer)
            .copied()
            .unwrap_or_else(|| layer_color(layer)));
        let paint = if f.color == Color::Mono {
            "black".to_owned()
        } else {
            p.tint(&color)
        };
        let apertures = holes.iter().map(Bore::aperture).collect::<Vec<_>>();
        if paint != "#ffffff" && items.iter().any(|item| !matches!(item, Item::Clear(_))) {
            ink = true;
            let depth = if copper || surface {
                clip(&mut p, &frame, apertures.iter().collect())
            } else {
                0
            };
            // Clear polarity affects all preceding marks on this layer only.
            // Open clips in reverse order, releasing each as we reach that cut.
            let runs = items
                .chunk_by(|a, b| matches!(a, Item::Clear(_)) == matches!(b, Item::Clear(_)))
                .collect::<Vec<_>>();
            let mut end_clips = Vec::new();
            for run in runs.iter().rev() {
                if matches!(run[0], Item::Clear(_)) {
                    let cuts = run
                        .iter()
                        .filter_map(|i| {
                            if let Item::Clear(pts) = i {
                                Some(Opening::contour(&b, pts))
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>();
                    end_clips.push(clip(&mut p, &frame, cuts.iter().collect()));
                }
            }
            for run in runs {
                if matches!(run[0], Item::Clear(_)) {
                    for _ in 0..end_clips.pop().expect("clear clip") {
                        p.end();
                    }
                } else {
                    for item in run {
                        b.item(&mut p, item, &paint, &paint);
                    }
                }
            }
            for _ in 0..depth {
                p.end();
            }
        }
        for (hole, aperture) in holes.iter().zip(apertures) {
            ink = true;
            let stroke = RIM.min(hole.width / 2.);
            let _ = write!(
                p.svg,
                r#"<path d="{}" stroke="black" stroke-width="{stroke}" fill="none"/>"#,
                aperture.path
            );
        }
    }
    ensure!(
        ink,
        "PCB print is blank. Choose layers with artwork or enable holes."
    );
    p.end();
    Ok(p.finish())
}
