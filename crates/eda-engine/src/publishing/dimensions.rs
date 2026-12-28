use super::*;
use board::Board;
#[derive(Debug, Clone)]
enum Source {
    Bounds(bool),
    Vertex,
    EdgeEnd,
    Edge([XY; 2]),
    Component {
        bottom: bool,
        linked: bool,
        occurrence: Id,
        outline: Vec<[XY; 2]>,
    },
    Hole,
    Rim(u64, Vec<(u64, f64)>),
    Land {
        layers: u64,
        side: Option<bool>,
        drilled: bool,
    },
}
#[derive(Debug, Serialize, Clone)]
pub struct Feature {
    #[serde(skip)]
    source: Source,
    #[serde(skip)]
    board: Board,
    pub key: String,
    pub name: String,
    pub point: XY,
    pub diameter: Option<f64>,
}
pub fn features(s: &ProjectState) -> Vec<Feature> {
    let mut out = vec![];
    let Ok(b) = Board::new(s, false) else {
        return out;
    };
    for (key, x, y) in [
        ("TL", 0., 0.),
        ("TR", b.size[0], 0.),
        ("BL", 0., b.size[1]),
        ("BR", b.size[0], b.size[1]),
    ] {
        out.push(Feature {
            board: b,
            source: Source::Bounds(
                s.pcb
                    .board
                    .outline
                    .iter()
                    .any(|&pt| b.point(pt.into()) == [x, y]),
            ),
            key: key.into(),
            name: format!("Bounds {key}"),
            point: [x, y],
            diameter: None,
        });
    }
    let outline = &s.pcb.board.outline;
    let mut points = Vec::new();
    for (&a, &c) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        if a == c {
            continue;
        }
        let start = b.point(a.into());
        let end = b.point(c.into());
        // A picked vertex is tied to a real coordinate, even when it
        // currently coincides with a generated overall-bounds reference.
        points.push(Feature {
            board: b,
            source: Source::Vertex,
            key: format!("vertex:{},{}", a.x, a.y),
            name: "Board vertex".into(),
            point: start,
            diameter: None,
        });
        let key = format!("edge:{},{}:{},{}", a.x, a.y, c.x, c.y);
        // A single-edge measurement also requires the edge itself to survive.
        // Retain both endpoint coordinates in each key, so inserting a notch
        // between surviving vertices cannot publish an obsolete length.
        for (i, point) in [start, end].into_iter().enumerate() {
            points.push(Feature {
                board: b,
                source: Source::EdgeEnd,
                key: format!("end:{i}:{key}"),
                name: "Board edge endpoint".into(),
                point,
                diameter: None,
            });
        }
        out.push(Feature {
            board: b,
            source: Source::Edge([start, end]),
            key,
            name: "Board edge".into(),
            point: std::array::from_fn(|i| (start[i] + end[i]) / 2.),
            diameter: None,
        });
    }
    out.extend(points);
    let mut push = |key: String, name: String, pos: Point, diameter, source| {
        out.push(Feature {
            board: b,
            source,
            key,
            name,
            point: b.point(pos.into()),
            diameter,
        })
    };
    for h in &s.pcb.board.mounting_holes {
        push(
            h.id.to_string(),
            "Hole".into(),
            h.position,
            Some(h.diameter as f64 * MM),
            Source::Hole,
        );
    }
    let mut names = std::collections::HashMap::new();
    let footprints: std::collections::HashMap<_, _> =
        s.footprints.footprints.iter().map(|f| (f.id, f)).collect();
    let mut sources = std::collections::HashMap::new();
    for (_, id, name) in crate::channels::occurrences(&s.schematic) {
        let entry = sources.entry(name).or_insert(Some(id));
        if *entry != Some(id) {
            *entry = None;
        }
    }
    let slots: std::collections::HashSet<_> = crate::artwork::placed(s)
        .slots
        .into_iter()
        .map(|s| s.0)
        .collect();
    for c in &s.pcb.components {
        let Some(fp) = footprints.get(&c.footprint_id) else {
            continue;
        };
        // Footprint bores have no persistent object ID. Their manufacturing
        // index changes on reordering and is unsafe as a drawing reference.
        for h in &fp.holes {
            let delta = crate::geometry::rotate(h.position, c.rotation, c.bottom);
            push(
                format!(
                    "bore:{}:{}:{},{}:{}",
                    c.id, fp.id, h.position.x, h.position.y, h.diameter
                ),
                format!("{} bore", c.designator),
                Point::new(c.position.x + delta.x, c.position.y + delta.y),
                Some(h.diameter as f64 * MM),
                Source::Hole,
            );
        }
        let linked = sources.get(&c.designator) == Some(&Some(c.source_component_id));
        let project = |&at: &Point| {
            let offset = crate::geometry::rotate(at, c.rotation, c.bottom);
            b.point(Point::new(c.position.x + offset.x, c.position.y + offset.y).into())
        };
        // Match the assembly renderer's body, fabrication and fallback legend paths.
        let mut outline = Vec::new();
        let mut path = |points: &[Point]| {
            outline.extend(points.windows(2).map(|e| [project(&e[0]), project(&e[1])]))
        };
        path(&fp.details.assembly);
        let mut has_fab = false;
        for drawing in s
            .pcb
            .board
            .drawings
            .overrides
            .get(&c.id)
            .unwrap_or(&fp.details.drawings)
            .iter()
            .filter(|d| d.layer == "F.Fab" && d.text.is_none())
        {
            path(&drawing.path());
            has_fab = true;
        }
        if !has_fab && fp.details.assembly.is_empty() {
            for line in fp.legend.iter().filter(|l| !l.bottom) {
                path(&line.vertices);
            }
        }
        names.insert(c.id, (c.designator.as_str(), c.bottom));
        push(
            c.id.to_string(),
            c.designator.clone(),
            c.position,
            None,
            Source::Component {
                bottom: c.bottom,
                linked,
                occurrence: c.source_component_id,
                outline,
            },
        );
    }
    let pads: std::collections::HashMap<_, _> =
        s.pcb.pads.iter().map(|pad| (pad.id, pad)).collect();
    let mut identities = std::collections::HashSet::new();
    let duplicates: std::collections::HashSet<_> = s
        .pcb
        .pads
        .iter()
        .map(|p| p.id)
        .chain(
            s.pcb
                .board
                .primitives
                .iter()
                .filter(|p| p.land())
                .map(|p| p.id),
        )
        .filter(|id| !identities.insert(*id))
        .collect();
    let mut seen = std::collections::HashSet::new();
    // stack_land emits extra per-layer discs before the shared land owning the bore.
    let lands = crate::geometry::lands(s);
    let mut larger = std::collections::HashMap::<Id, Vec<(u64, f64)>>::new();
    for land in &lands {
        if land.drill.is_none()
            && let crate::geometry::Shape::Circle(_, r) = land.shape
        {
            larger
                .entry(land.object_id)
                .or_default()
                .push((land.layers, 2. * r * MM));
        }
    }
    for land in lands.into_iter().rev() {
        if duplicates.contains(&land.object_id) || !seen.insert(land.object_id) {
            continue;
        }
        let name = if let Some(pad) = pads.get(&land.object_id) {
            format!(
                "{}.{}",
                names.get(&pad.component_id).map_or("?", |c| c.0),
                pad.number
            )
        } else if land.drill.is_some() {
            "Via".into()
        } else {
            continue;
        };
        if let crate::geometry::Shape::Circle(_, r) = land.shape {
            push(
                format!("rim:{}", land.object_id),
                format!("{name} copper"),
                land.shape.center(),
                Some(2. * r * MM),
                Source::Rim(
                    land.layers,
                    larger.remove(&land.object_id).unwrap_or_default(),
                ),
            );
        }
        push(
            land.object_id.to_string(),
            name,
            land.anchor(),
            land.drill
                .filter(|_| !slots.contains(&land.object_id))
                .map(|(_, r)| r * 2. * MM),
            Source::Land {
                layers: land.layers,
                side: pads
                    .get(&land.object_id)
                    .and_then(|p| names.get(&p.component_id))
                    .map(|c| c.1),
                drilled: land.drill.is_some(),
            },
        );
    }
    // An identity collision is never settled by inventory order.
    let mut counts = std::collections::HashMap::new();
    for f in &out {
        *counts.entry(f.key.clone()).or_insert(0usize) += 1;
    }
    out.retain(|f| counts[&f.key] == 1);
    out
}
impl Feature {
    // Generated overall dimensions may deliberately reference the board
    // envelope. Never present an empty envelope corner as picked geometry.
    pub fn pickable(&self) -> bool {
        !matches!(self.source, Source::Bounds(false) | Source::EdgeEnd)
    }
    fn diameter_on(&self, view: &Object) -> Option<f64> {
        if let Source::Rim(_, overrides) = &self.source
            && let Some((_, d)) = overrides.iter().find(|(bits, _)| bits & view.foil() != 0)
        {
            return Some(*d);
        }
        self.diameter
    }
    pub fn rim(&self, view: &Object) -> Option<f64> {
        self.diameter_on(view)
            .map(|d| d * views::placement(self.board, view).1 / 2.)
    }
    pub fn copper_rim(&self) -> bool {
        matches!(self.source, Source::Rim(..))
    }
    pub fn ends(&self, features: &[Self]) -> Option<[String; 2]> {
        let Source::Edge(_) = self.source else {
            return None;
        };
        let keys = [0, 1].map(|i| format!("end:{i}:{}", self.key));
        keys.iter()
            .all(|key| features.iter().any(|f| &f.key == key))
            .then_some(keys)
    }
    pub fn reference_choice(&self, kind: Kind) -> bool {
        self.pickable()
            && (kind != Kind::Center || self.diameter.is_some())
            && !(kind.measurement() && matches!(self.source, Source::Bounds(_)))
    }
    pub fn target(&self, view: &Object, kind: Kind) -> Option<XY> {
        if self.copper_rim() && !matches!(kind, Kind::Diameter | Kind::Radius | Kind::Center) {
            return None;
        }
        match kind {
            Kind::Datum | Kind::SurfaceFinish if self.edge(view).is_none() => return None,
            // Legacy overall bounds remain resolvable. A physical bore that
            // disappears on refresh must never become an arbitrary point.
            Kind::Center
                if !matches!(self.source, Source::Bounds(_)) && !self.reference_choice(kind) =>
            {
                return None;
            }
            Kind::Leader | Kind::FeatureControl if !self.pickable() => return None,
            Kind::Balloon if !matches!(self.source, Source::Component { linked: true, .. }) => {
                return None;
            }
            Kind::Diameter | Kind::Radius if self.diameter.is_none() => return None,
            _ => (),
        }
        self.on_view(view)
    }
    pub fn projection_edges<'a>(&'a self, view: &'a Object) -> impl Iterator<Item = [XY; 2]> + 'a {
        let outline = match &self.source {
            Source::Component { outline, .. } => outline.as_slice(),
            _ => &[],
        };
        outline
            .iter()
            .filter_map(|s| Some([self.project(s[0], view)?, self.project(s[1], view)?]))
    }
    pub fn fraction(&self, view: &Object, at: XY) -> Option<f64> {
        let [a, b] = self.edge(view)?;
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        Some((((at[0] - a[0]) * x + (at[1] - a[1]) * y) / (x * x + y * y).max(1e-12)).clamp(0., 1.))
    }
    pub fn attachment(&self, view: &Object, fraction: Option<f64>) -> Option<XY> {
        let [a, b] = self.edge(view)?;
        Some(std::array::from_fn(|i| {
            a[i] + (b[i] - a[i]) * fraction.unwrap_or(0.5)
        }))
    }
    pub fn edge(&self, view: &Object) -> Option<[XY; 2]> {
        let Source::Edge([a, b]) = self.source else {
            return None;
        };
        Some([self.project(a, view)?, self.project(b, view)?])
    }
    pub fn on_view(&self, view: &Object) -> Option<XY> {
        let kind = if view.kind == Kind::Detail {
            view.projection.source.unwrap_or(view.kind)
        } else {
            view.kind
        };
        let visible = match self.source {
            Source::Bounds(_) | Source::Vertex | Source::EdgeEnd | Source::Edge(_) => kind.planar(),
            Source::Component { bottom, .. } => kind == Kind::Assembly && bottom == view.bottom,
            Source::Rim(layers, _) => {
                matches!(kind, Kind::Fabrication | Kind::Detail) && layers & view.foil() != 0
            }
            Source::Hole => {
                (!matches!(kind, Kind::Detail | Kind::Fabrication) || view.foil() != 0)
                    && matches!(
                        kind,
                        Kind::Assembly | Kind::Drill | Kind::Detail | Kind::Fabrication
                    )
            }
            Source::Land {
                layers,
                side,
                drilled,
            } => match kind {
                Kind::Assembly => side == Some(view.bottom),
                Kind::Fabrication | Kind::Detail => layers & view.foil() != 0,
                Kind::Drill => drilled,
                _ => false,
            },
        };
        if !visible {
            return None;
        }
        self.project(self.point, view)
    }
    fn project(&self, point: XY, view: &Object) -> Option<XY> {
        let b = Board {
            mirror: view.bottom,
            ..self.board
        };
        let (origin, z) = views::placement(b, view);
        let [mut x, y] = point;
        if b.mirror {
            x = b.size[0] - x;
        }
        let q = [origin[0] + x * z, origin[1] + y * z];
        if view.projection.circle {
            let c = view.center();
            if (q[0] - c[0]).hypot(q[1] - c[1]) > view.size[0] / 2. {
                return None;
            }
        }
        (0..2)
            .all(|i| q[i] >= view.at[i] - 0.01 && q[i] <= view.at[i] + view.size[i] + 0.01)
            .then_some(q)
    }
}
/// Project the fixed references onto the dimension line through the label.
/// Used both during pointer motion and for the final printed strokes.
#[derive(Clone, Copy)]
pub struct Linear {
    anchors: [XY; 2],
    normal: XY,
    edges: [Option<[XY; 2]>; 2],
    gap: f64,
    overrun: f64,
    arrows: bool,
    outside: bool,
}
impl Linear {
    pub fn new(kind: Kind, a: XY, d: XY) -> Self {
        let length = (d[0] - a[0]).hypot(d[1] - a[1]);
        let normal = match kind {
            Kind::Horizontal => [0., 1.],
            Kind::Vertical => [1., 0.],
            _ => [(a[1] - d[1]) / length, (d[0] - a[0]) / length],
        };
        Self {
            anchors: [a, d],
            normal,
            edges: [None; 2],
            gap: 0.,
            overrun: 0.,
            arrows: false,
            outside: false,
        }
    }
    pub fn styled(mut self, style: &DimensionStyle) -> Self {
        self.gap = style.gap;
        self.overrun = style.overrun;
        self.arrows = style.arrows;
        self.outside = style.outside;
        self
    }
    pub fn segments(self, at: XY) -> Vec<[XY; 2]> {
        let strokes = self.strokes(at);
        if !self.arrows {
            return strokes.to_vec();
        }
        let [q, r] = strokes[2];
        let dx = r[0] - q[0];
        let dy = r[1] - q[1];
        let len = dx.hypot(dy);
        if len < 1e-6 {
            return strokes.to_vec();
        }
        let mut output = strokes[..3].to_vec();
        let outside = self.outside || len < 6.;
        for (pt, sign) in [(q, 1.), (r, -1.)] {
            let f = if outside { -sign / len } else { sign / len };
            let (u, v) = (dx * f, dy * f);
            if outside {
                output.push([pt, [pt[0] + 4. * u, pt[1] + 4. * v]]);
            }
            for k in [-0.5, 0.5] {
                output.push([pt, [pt[0] + 2. * u + k * v, pt[1] + 2. * v - k * u]]);
            }
        }
        output
    }
    pub fn handles(self, at: XY) -> [XY; 2] {
        [0, 1].map(|i| {
            let Some([a, b]) = self.edges[i] else {
                return self.anchors[i];
            };
            let distance =
                |p: XY| (at[0] - p[0]) * self.normal[0] + (at[1] - p[1]) * self.normal[1];
            let (u, v) = (distance(a), distance(b));
            // When the line lies on the face, don't draw an extension over it.
            if u * v <= 0. && u != v {
                return std::array::from_fn(|j| a[j] + (b[j] - a[j]) * u / (u - v));
            }
            if u.abs() < v.abs() { a } else { b }
        })
    }
    pub fn strokes(self, at: XY) -> [[XY; 2]; 5] {
        let [a, d] = self.handles(at);
        let [nx, ny] = self.normal;
        let [q, r] = [a, d].map(|[x, y]| {
            let offset = nx * (at[0] - x) + ny * (at[1] - y);
            [x + nx * offset, y + ny * offset]
        });
        let tick = |[x, y]: XY| [[x - 0.9, y + 0.9], [x + 0.9, y - 0.9]];
        let extension = |p: XY, t: XY| {
            let len = (t[0] - p[0]).hypot(t[1] - p[1]);
            if len == 0. {
                return [p, t];
            }
            let along = |v: f64| std::array::from_fn(|i| p[i] + (t[i] - p[i]) * v / len);
            [
                if self.gap == 0. {
                    p
                } else {
                    along(self.gap.min(len))
                },
                if self.overrun == 0. {
                    t
                } else {
                    along(len + self.overrun)
                },
            ]
        };
        [extension(a, q), extension(d, r), [q, r], tick(q), tick(r)]
    }
}
/// Resolve the sector containing the label using the two supporting lines.
pub fn angle_sector([a, b]: [XY; 2], [c, d]: [XY; 2], at: XY) -> Option<(XY, f64, f64)> {
    let sub = |a: XY, b: XY| [a[0] - b[0], a[1] - b[1]];
    let cross = |a: XY, b: XY| a[0] * b[1] - a[1] * b[0];
    let (u, v) = (sub(b, a), sub(d, c));
    let den = cross(u, v);
    if den.abs() < 1e-8 {
        return None;
    }
    let t = cross(sub(c, a), v) / den;
    let center = [a[0] + u[0] * t, a[1] + u[1] * t];
    let rel = sub(at, center);
    let phi = rel[1].atan2(rel[0]);
    let rays = [u, v].map(|r| (r[1].atan2(r[0]) - phi).rem_euclid(std::f64::consts::PI));
    let start = phi + rays[0].max(rays[1]) - std::f64::consts::PI;
    Some((center, start, phi + rays[0].min(rays[1]) - start))
}
fn resolve<'a>(
    o: &Object,
    view: &Object,
    features: &'a [Feature],
    i: usize,
) -> Result<(&'a Feature, XY)> {
    let key = o.anchors.get(i).context("Select a feature")?;
    let mut candidates = features.iter().filter(|f| &f.key == key);
    let f = candidates
        .next()
        .context("Feature removed or ambiguous — reattach or delete")?;
    ensure!(candidates.next().is_none(), "Ambiguous feature");
    ensure!(
        o.references
            .get(key)
            .is_none_or(|r| r.identity == f.identity(view)),
        "Feature type, layer or component link changed"
    );
    let q = f
        .target(view, o.kind)
        .context("Feature hidden or incompatible with this view or annotation")?;
    Ok((f, q))
}

fn parallel(edges: [Option<[XY; 2]>; 2]) -> Option<XY> {
    let [Some([a, b]), Some([c, d])] = edges else {
        return None;
    };
    let normal = |a: XY, b: XY| {
        let len = (a[0] - b[0]).hypot(a[1] - b[1]);
        [(a[1] - b[1]) / len, (b[0] - a[0]) / len]
    };
    let [x, y] = normal(a, b);
    let [u, v] = normal(c, d);
    ((x * v - y * u).abs() < 1e-9).then_some([x, y])
}

/// Linear placement chooses the dominant axis except for oblique parallel faces.
pub fn linear_kind(view: &Object, f: &Feature, g: &Feature) -> Kind {
    if let Some([x, y]) = parallel([f.edge(view), g.edge(view)]) {
        if x.abs() < 1e-9 {
            Kind::Vertical
        } else if y.abs() < 1e-9 {
            Kind::Horizontal
        } else {
            Kind::Aligned
        }
    } else if (f.point[1] - g.point[1]).abs() > (f.point[0] - g.point[0]).abs() {
        Kind::Vertical
    } else {
        Kind::Horizontal
    }
}

/// Unrasterized geometry shared by the pointer preview, editor and publication.
pub fn measure(sh: &DrawingSheet, o: &Object, features: &[Feature]) -> Result<Annotation> {
    use Kind::*;
    let view = sh
        .items
        .iter()
        .find(|v| Some(v.id) == o.view && v.kind.planar())
        .context("Select a planar view")?;
    let get = |i| resolve(o, view, features, i);
    let (f, a) = get(0)?;
    let [x, y] = o.at;
    let mut style = o.dimension.clone();
    style.show_units |= sh.hide_heading;
    let mut result = Annotation {
        measurement: true,
        right_align: x < a[0],
        clearance: 0.6 + style.width / 2. + style.height * 0.2,
        ..Default::default()
    };
    result.handles = (0..o.anchors.len())
        .map(|i| get(i).ok().map(|(_, q)| q))
        .collect();
    let mut value = match o.kind {
        Diameter | Radius => {
            let diameter = f.diameter_on(view).context("Choose a round feature")?;
            let radius = f.rim(view).context("Choose a round feature")?;
            let distance = (x - a[0]).hypot(y - a[1]);
            ensure!(distance > 1e-6, "Move label away from center");
            let rim = |side: f64| {
                std::array::from_fn(|i| a[i] + side * radius * (o.at[i] - a[i]) / distance)
            };
            let end = rim(1.);
            let start = if o.kind == Diameter { rim(-1.) } else { a };
            result.lines.push([start, end]);
            result.lines.push([end, o.at]);
            for (tip, side) in [(end, 1.), (start, -1.)] {
                if side < 0. && o.kind == Radius {
                    continue;
                }
                let [u, v] = [0, 1].map(|i| (a[i] - tip[i]) / radius);
                let length = radius.min(1.6);
                for sign in [-0.25, 0.25] {
                    result.lines.push([
                        tip,
                        [
                            tip[0] + length * (u + sign * v),
                            tip[1] + length * (v - sign * u),
                        ],
                    ]);
                }
            }
            if o.kind == Diameter {
                format!("Ø{}", style.label(diameter, false))
            } else {
                format!("R{}", style.label(diameter / 2., false))
            }
        }
        _ => {
            let (g, d) = get(1)?;
            let dx = g.point[0] - f.point[0];
            let dy = f.point[1] - g.point[1];
            let len = dx.hypot(dy);
            let z = views::placement(f.board, view).1;
            ensure!(len > 0.000001, "Coincident features");
            match o.kind {
                Angular if o.anchors.len() == 2 => {
                    let (center, start, sweep) = angle_sector(
                        f.edge(view).context("Choose first edge")?,
                        g.edge(view).context("Choose second edge")?,
                        o.at,
                    )
                    .context("Choose nonparallel edges")?;
                    let radius = (x - center[0]).hypot(y - center[1]);
                    ensure!(radius > 0.01, "Move angle text away from vertex");
                    // Keep the label in the quadrant extending outwards
                    // from the arc, including for a lower external sector.
                    result.right_align = x < center[0];
                    if y > center[1] {
                        result.clearance = -(result.clearance + style.height);
                    }
                    let pt = |angle: f64| {
                        [
                            center[0] + radius * angle.cos(),
                            center[1] + radius * angle.sin(),
                        ]
                    };
                    for angle in [start, start + sweep] {
                        result.lines.push([center, pt(angle)]);
                    }
                    let arc = (0..=48)
                        .map(|i| pt(start + sweep * f64::from(i) / 48.))
                        .collect::<Vec<_>>();
                    result.lines.extend(arc.windows(2).map(|w| [w[0], w[1]]));
                    style.label(sweep.to_degrees(), true)
                }
                Angular => {
                    let (_, e) = get(2)?;
                    ensure!(a != e, "Coincident angle features");
                    let dot = (d[0] - a[0]) * (e[0] - a[0]) + (d[1] - a[1]) * (e[1] - a[1]);
                    let angle = (dot / (len * z * (e[0] - a[0]).hypot(e[1] - a[1])))
                        .clamp(-1., 1.)
                        .acos()
                        .to_degrees();
                    result.lines.push([a, d]);
                    result.lines.push([a, e]);
                    result.lines.push([a, o.at]);
                    style.label(angle, true)
                }
                Ordinate => {
                    result.right_align = x < d[0];
                    result.lines.push([d, o.at]);
                    format!(
                        "X {}   Y {}",
                        style.label(dx, false),
                        style.label(dy, false)
                    )
                }
                _ => {
                    let mut geometry = Linear::new(o.kind, a, d).styled(&style);
                    let edges = [f.edge(view), g.edge(view)];
                    let v = if let Some([nx, ny]) = parallel(edges) {
                        if o.kind == Aligned
                            || (o.kind == Horizontal && ny.abs() < 1e-9)
                            || (o.kind == Vertical && nx.abs() < 1e-9)
                        {
                            geometry.normal = [-ny, nx];

                            ((d[0] - a[0]) * nx + (d[1] - a[1]) * ny).abs() / z
                        } else {
                            anyhow::bail!("Choose a dimension perpendicular to the edges")
                        }
                    } else {
                        match o.kind {
                            Horizontal => dx.abs(),
                            Vertical => dy.abs(),
                            _ => len,
                        }
                    };
                    ensure!(v > 0.000001, "Dimension has zero length");
                    let [nx, ny] = geometry.normal;
                    // A point paired with a face keeps its own attachment.
                    // Slide only face references parallel to the extensions.
                    geometry.edges = edges.map(|edge| {
                        edge.filter(|[a, b]| ((b[0] - a[0]) * ny - (b[1] - a[1]) * nx).abs() < 1e-8)
                    });
                    result.rotation = (-nx).atan2(ny).rem_euclid(std::f64::consts::PI);
                    if result.rotation >= std::f64::consts::FRAC_PI_2 {
                        result.rotation -= std::f64::consts::PI;
                    }
                    for [start, end] in geometry.segments(o.at) {
                        result.lines.push([start, end]);
                    }
                    result.handles = geometry.handles(o.at).map(Some).into();
                    result.linear = Some(geometry);
                    style.label(v, false)
                }
            }
        }
    };
    value.insert_str(0, &style.prefix);
    if !o.text.is_empty() && o.kind != Leader {
        value.push(' ');
        value.push_str(&o.text);
    }

    result.value = value;
    Ok(result)
}
/// Shared geometry for floating, editable and printed callouts. The first
/// N segments correspond to the N anchors, followed by the common elbow.
pub struct Callout {
    pub number: usize,
    pub radius: f64,
    pub segments: Vec<[XY; 2]>,
    pub arrows: Vec<[XY; 3]>,
}

impl Object {
    pub fn callout(
        &self,
        s: &ProjectState,
        variant: Option<Id>,
        view: &Object,
        features: &[Feature],
    ) -> Result<Callout> {
        let variant = variant
            .map(|id| {
                s.manifest
                    .variants
                    .get(&id)
                    .context("Missing drawing variant")
            })
            .transpose()?;
        let rows = crate::assembly::bom_for(s, variant, false);
        let (first, origin) = resolve(self, view, features, 0)?;
        let index = rows
            .iter()
            .position(|row| first.in_row(row))
            .context("Component absent from BOM")?;
        let number = index + 1;
        let radius = (number.to_string().len() as f64 + 0.8).max(3.);
        let [x, y] = self.at;
        let side = if origin[0] < x { -1. } else { 1. };
        let elbow = [x + side * (radius + 4.), y];
        let mut segments = vec![];
        let mut arrows = vec![];
        for i in 0..self.anchors.len() {
            let (f, pt) = resolve(self, view, features, i)?;
            ensure!(
                f.in_row(&rows[index]),
                "Callout sources must share a BOM item"
            );
            ensure!(
                !self.anchors[..i].contains(&f.key),
                "Duplicate callout source"
            );
            let [dx, dy] = [elbow[0] - pt[0], elbow[1] - pt[1]];
            let len = dx.hypot(dy);
            ensure!(len > 0.001, "Move elbow away from source");
            let factor = 2.5_f64.min(len) / len;
            let wing = |k: f64| {
                [
                    pt[0] + factor * (dx + k * dy),
                    pt[1] + factor * (dy - k * dx),
                ]
            };
            arrows.push([pt, wing(0.24), wing(-0.24)]);
            segments.push([pt, elbow]);
        }
        segments.push([elbow, [x + side * radius, y]]);
        Ok(Callout {
            number,
            radius,
            segments,
            arrows,
        })
    }
}

pub(super) fn draw(
    p: &mut Page,
    s: &ProjectState,
    sh: &DrawingSheet,
    o: &Object,
    features: &[Feature],
) -> Result<()> {
    use Kind::*;
    let view = sh
        .items
        .iter()
        .find(|v| Some(v.id) == o.view && v.kind.planar())
        .context("Select a planar view")?;

    let get = |i| resolve(o, view, features, i);
    let (f, a) = get(0)?;
    let [x, y] = o.at;
    ensure!(
        x >= 0. && y >= 0. && x < sh.size[0] && y < sh.size[1],
        "Annotation outside sheet"
    );
    ensure!(
        o.anchors.len() == o.kind.targets()
            || o.kind == Balloon
            || (o.kind == Angular && o.anchors.len() == 2),
        "Invalid reference count"
    );
    let style = &o.dimension;
    let width = style.width;
    let color = "#1c5571";
    let line = |p: &mut Page, a, b| {
        p.annotations.entry(o.id).or_default().lines.push([a, b]);
        p.line(a, b, color, width);
    };
    let mut value = match o.kind {
        Datum | SurfaceFinish | FeatureControl => {
            return marks::draw(
                p,
                sh,
                o,
                f.attachment(view, o.control.edge_fraction).unwrap_or(a),
                f.edge(view),
            );
        }
        Center => {
            p.annotations.entry(o.id).or_default().handles = vec![Some(a)];
            p.group([0., 0.], 1.);
            let [red, green, blue] = o.center_style.color;
            let color = format!("#{red:02x}{green:02x}{blue:02x}");
            for [from, to] in o.center_style.strokes(a) {
                p.annotations
                    .entry(o.id)
                    .or_default()
                    .lines
                    .push([from, to]);
                p.line(from, to, &color, width);
            }
            p.end();
            return Ok(());
        }
        Balloon => {
            let tag = o.callout(s, s.output_job.variant_id, view, features)?;
            p.annotations.entry(o.id).or_default().handles =
                tag.arrows.iter().map(|a| Some(a[0])).collect();
            for [a, b] in tag.segments {
                line(p, a, b);
            }
            for arrow in tag.arrows {
                p.path(&arrow, color, 0.15, color);
            }
            p.group([0., 0.], 1.);
            p.circle(o.at, tag.radius, color, "white");
            let label = tag.number.to_string();
            p.text([x - 0.75 * label.len() as f64, y + 1.], &label, 2.7, color);
            p.end();
            return Ok(());
        }
        Leader => {
            line(p, a, o.at);
            p.circle(a, 0.38, color, color);
            if o.text.is_empty() {
                f.name.clone()
            } else {
                o.text.clone()
            }
        }
        _ => {
            let m = measure(sh, o, features)?;
            for [a, b] in &m.lines {
                p.line(*a, *b, color, width);
            }
            let _ = write!(
                p.svg,
                r#"<g transform="translate({x} {y}) rotate({})">"#,
                m.rotation.to_degrees()
            );
            let alignment = if m.linear.is_some() {
                "middle"
            } else if m.right_align {
                "end"
            } else {
                "start"
            };
            let _ = write!(
                p.svg,
                r#"<text text-anchor="{alignment}" y="{}" font-size="{}" fill="{}">{}</text>"#,
                -m.clearance,
                style.height,
                p.tint(color),
                escape(&m.value)
            );
            p.end();
            p.annotations.insert(o.id, m);
            return Ok(());
        }
    };
    value.insert_str(0, &style.prefix);
    p.text([x, y - 0.8], &value, style.height, color);
    Ok(())
}

// The witness is only a fallback for display. Geometry from a witness must
// never participate in measuring, target search, BOM lookup or publication.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    identity: String,
    point: XY,
}
impl Reference {
    pub(super) fn valid(&self) -> bool {
        self.point.iter().all(|v| v.abs() < 1e9) && self.identity.len() < 512
    }
}

impl Feature {
    fn in_row(&self, row: &crate::assembly::BomLine<'_>) -> bool {
        matches!(self.source,Source::Component{linked:true,occurrence,..} if row.occurrences.contains(&occurrence))
    }
    fn identity(&self, view: &Object) -> String {
        match self.source {
            Source::Component { occurrence, .. } => format!("Component {occurrence}"),
            Source::Rim(..) => format!("Copper {:?}", view.resolved_film()),
            Source::Land { drilled: true, .. } => "Drill".into(),
            Source::Land { .. } => "Pad".into(),
            Source::Hole => "Hole".into(),
            _ => "Outline".into(),
        }
    }
    pub fn description(&self, view: &Object) -> String {
        format!(
            "{} · {} · {} ({:.3}, {:.3})",
            self.name,
            self.identity(view),
            self.key,
            self.point[0],
            self.point[1]
        )
    }
}

#[derive(Debug)]
pub struct Endpoint {
    pub point: Option<XY>,
    pub error: Option<String>,
    pub row: Option<usize>,
}

fn relative(v: &Object, p: XY) -> XY {
    std::array::from_fn(|i| (p[i] - v.at[i]) / v.size[i])
}
fn absolute(v: &Object, p: XY) -> XY {
    std::array::from_fn(|i| v.at[i] + p[i] * v.size[i])
}
impl Object {
    /// Recover surviving branches separately. A row conflict concerns every
    /// member, so there is no privileged "correct" first source.
    pub fn endpoints(
        &self,
        s: &ProjectState,
        variant: Option<Id>,
        view: &Object,
        fs: &[Feature],
    ) -> Vec<Endpoint> {
        let rows = (self.kind == Kind::Balloon).then(|| {
            crate::assembly::bom_for(
                s,
                variant.and_then(|id| s.manifest.variants.get(&id)),
                false,
            )
        });
        let mut ends: Vec<_> = self
            .anchors
            .iter()
            .enumerate()
            .map(|(i, key)| {
                let mut end = Endpoint {
                    point: self.references.get(key).map(|r| absolute(view, r.point)),
                    error: None,
                    row: None,
                };
                let mut check = || -> Result<()> {
                    let (f, p) = resolve(self, view, fs, i)?;
                    end.point = Some(p);
                    if let Some(rows) = &rows {
                        ensure!(
                            variant.is_none_or(|id| s.manifest.variants.contains_key(&id)),
                            "Variant missing"
                        );
                        let mut matches = rows.iter().enumerate().filter(|(_, r)| f.in_row(r));
                        end.row = Some(matches.next().context("Excluded or not fitted")?.0 + 1);
                        ensure!(matches.next().is_none(), "Ambiguous BOM row");
                        ensure!(
                            self.anchors.iter().filter(|v| *v == key).count() == 1,
                            "Duplicate source"
                        );
                    }
                    Ok(())
                };
                end.error = check().err().map(|e| e.to_string());
                end
            })
            .collect();
        if let Some(first) = ends.iter().find_map(|e| e.row)
            && ends.iter().filter_map(|e| e.row).any(|row| row != first)
        {
            for e in &mut ends {
                if let Some(row) = e.row {
                    e.error = Some(format!("Conflicting BOM item {row}"));
                }
            }
        }
        ends
    }
    pub fn remove_source(&mut self, n: usize) {
        let old = self.anchors.remove(n);
        if !self.anchors.contains(&old) {
            self.references.remove(&old);
        }
    }

    /// A repair may leave a *different* missing endpoint. A complete but
    /// geometrically invalid measurement or disagreeing BOM group must fail.
    pub fn validate_pick(
        &self,
        s: &ProjectState,
        variant: Option<Id>,
        sh: &DrawingSheet,
        fs: &[Feature],
        n: usize,
    ) -> Result<()> {
        let view = sh
            .items
            .iter()
            .find(|v| Some(v.id) == self.view && v.kind.planar())
            .context("Choose a view")?;
        let ends = self.endpoints(s, variant, view, fs);
        if let Some(e) = &ends.get(n).context("Choose a reference")?.error {
            anyhow::bail!("{e}");
        }
        if self.kind == Kind::Angular && self.anchors.len() == 2 {
            ensure!(
                resolve(self, view, fs, n)?.0.edge(view).is_some(),
                "Choose an edge"
            );
        }
        if ends.iter().any(|e| e.error.is_some()) {
            ensure!(
                self.anchors
                    .iter()
                    .filter(|v| **v == self.anchors[n])
                    .count()
                    == 1,
                "Choose a distinct target"
            );
            return Ok(());
        }
        if self.kind.measurement() {
            measure(sh, self, fs)?;
        }
        if self.kind == Kind::Balloon {
            self.callout(s, variant, view, fs)?;
        }
        Ok(())
    }
}

impl Drawing {
    pub fn remember_references(&mut self, s: &ProjectState) {
        let fs = features(s);
        for sh in &mut self.sheets {
            sh.sync_projections();
            for i in 0..sh.items.len() {
                let o = &sh.items[i];
                if !(o.kind.measurement() || matches!(o.kind, Kind::Center | Kind::Balloon)) {
                    continue;
                }
                let Some(view) = sh
                    .items
                    .iter()
                    .find(|v| Some(v.id) == o.view && v.kind.planar())
                else {
                    continue;
                };
                let m = o
                    .kind
                    .measurement()
                    .then(|| measure(sh, o, &fs).ok())
                    .flatten();
                let mut refs = std::collections::BTreeMap::new();
                for (n, key) in o.anchors.iter().enumerate() {
                    if let Ok((f, p)) = resolve(o, view, &fs, n) {
                        let at = m
                            .as_ref()
                            .and_then(|m| m.handles.get(n).copied().flatten())
                            .unwrap_or(p);
                        refs.insert(
                            key.clone(),
                            Reference {
                                identity: f.identity(view),
                                point: relative(view, at),
                            },
                        );
                    } else if let Some(old) = o.references.get(key) {
                        refs.insert(key.clone(), old.clone());
                    }
                }
                if let Some(m) = m {
                    sh.items[i].last_lines = m
                        .lines
                        .iter()
                        .map(|line| line.map(|p| relative(view, p)))
                        .collect();
                }
                sh.items[i].references = refs;
            }
        }
    }
}

pub(super) fn unresolved(
    page: &mut Page,
    s: &ProjectState,
    sh: &DrawingSheet,
    o: &Object,
    fs: &[Feature],
    err: anyhow::Error,
) {
    let mut a = Annotation {
        unresolved: true,
        ..Default::default()
    };
    let mut faults = Vec::new();
    let gray = "#777777";
    if let Some(view) = sh
        .items
        .iter()
        .find(|v| Some(v.id) == o.view && v.kind.planar())
    {
        if o.kind.measurement() {
            a.lines = o
                .last_lines
                .iter()
                .map(|l| l.map(|p| absolute(view, p)))
                .collect();
        }
        for (i, end) in o
            .endpoints(s, s.output_job.variant_id, view, fs)
            .into_iter()
            .enumerate()
        {
            a.handles.push(end.point);
            if o.kind == Kind::Balloon
                && let Some(pt) = end.point
            {
                a.lines.push([pt, o.at]);
            }
            if let Some(e) = end.error {
                faults.push(format!(
                    "{} {} — {e}",
                    if o.kind == Kind::Balloon {
                        "Source"
                    } else {
                        "End"
                    },
                    i + 1
                ));
                if let Some([x, y]) = end.point {
                    for sign in [-1., 1.] {
                        page.line([x - 1., y - sign], [x + 1., y + sign], RED, 0.45);
                    }
                }
            }
        }
        for [p, q] in &a.lines {
            page.line(*p, *q, gray, o.dimension.width);
        }
    }
    page.annotations.insert(o.id, a);
    page.text(
        o.at,
        &format!("? {:?} · Broken reference", o.kind),
        3.,
        gray,
    );
    let ordinal = |id| {
        sh.items
            .iter()
            .position(|v| v.id == id)
            .map_or(0, |n| n + 1)
    };
    let details = if faults.is_empty() {
        err.to_string()
    } else {
        faults.join(", ")
    };
    page.warnings.push(format!(
        "{:?} {} · View {} — {details}",
        o.kind,
        ordinal(o.id),
        ordinal(o.view.unwrap_or_default())
    ));
}
