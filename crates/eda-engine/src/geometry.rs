use eda_model::{Id, PadShape, Point, ProjectState};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct P {
    pub x: f64,
    pub y: f64,
}
impl From<Point> for P {
    fn from(p: Point) -> Self {
        Self {
            x: p.x as f64,
            y: p.y as f64,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Circle(P, f64),
    Rect(P, P),
    RoundedRect(P, P, f64),
    Capsule(P, P, f64),
    /// Unrotated corners, corner radius and CCW degrees about center.
    Oriented(P, P, f64, f64),
}

impl Shape {
    pub fn center(self) -> Point {
        let p = self.midpoint();
        if matches!(self, Self::Capsule(..)) {
            Point::new(p.x as i64, p.y as i64)
        } else {
            Point::new(p.x.round() as i64, p.y.round() as i64)
        }
    }
    pub fn midpoint(self) -> P {
        match self {
            Self::Circle(p, _) => p,
            Self::Oriented(a, b, ..)
            | Self::Rect(a, b)
            | Self::RoundedRect(a, b, _)
            | Self::Capsule(a, b, _) => P {
                x: (a.x + b.x) * 0.5,
                y: (a.y + b.y) * 0.5,
            },
        }
    }
    pub fn bounds(self) -> (P, P) {
        let (a, b, r) = match self {
            Self::Circle(p, r) => (p, p, r),
            Self::Capsule(a, b, r) => (a, b, r),
            Self::Rect(a, b) | Self::RoundedRect(a, b, _) => return (a, b),
            Self::Oriented(a, b, r, t) => {
                let (s, c) = t.to_radians().sin_cos();
                let (w, h) = ((b.x - a.x) / 2. - r, (b.y - a.y) / 2. - r);
                let (x, y) = (w * c.abs() + h * s.abs() + r, w * s.abs() + h * c.abs() + r);
                let p = self.midpoint();
                return (
                    P {
                        x: p.x - x,
                        y: p.y - y,
                    },
                    P {
                        x: p.x + x,
                        y: p.y + y,
                    },
                );
            }
        };
        (
            P {
                x: a.x.min(b.x) - r,
                y: a.y.min(b.y) - r,
            },
            P {
                x: a.x.max(b.x) + r,
                y: a.y.max(b.y) + r,
            },
        )
    }
    /// Rounded rectangle perimeter for screen rendering.
    pub fn outline(self, steps: usize) -> Vec<P> {
        let (a, b, r, t) = match self {
            Self::Oriented(a, b, r, t) => (a, b, r, t),
            Self::RoundedRect(a, b, r) => (a, b, r, 0.),
            Self::Rect(a, b) => (a, b, 0., 0.),
            Self::Circle(_, r) => {
                let (a, b) = self.bounds();
                (a, b, r, 0.)
            }
            Self::Capsule(a, b, r) => {
                let p = self.midpoint();
                let w = distance(a, b) / 2. + r;
                (
                    P {
                        x: p.x - w,
                        y: p.y - r,
                    },
                    P {
                        x: p.x + w,
                        y: p.y + r,
                    },
                    r,
                    (b.y - a.y).atan2(b.x - a.x).to_degrees(),
                )
            }
        };
        let mut out = Vec::new();
        let n = steps.max(1);
        for (i, (x, y)) in [
            (b.x - r, b.y - r),
            (a.x + r, b.y - r),
            (a.x + r, a.y + r),
            (b.x - r, a.y + r),
        ]
        .into_iter()
        .enumerate()
        {
            for j in 0..=if r == 0. { 0 } else { n } {
                let (sin, cos) =
                    ((i as f64 + j as f64 / n as f64) * std::f64::consts::FRAC_PI_2).sin_cos();
                out.push(
                    P {
                        x: x + cos * r,
                        y: y + sin * r,
                    }
                    .around(self.midpoint(), t),
                );
            }
        }
        out
    }
    /// Signed minimum copper around a circular or swept tool. Distance to
    /// the complement of a convex land is concave along the tool path.
    pub fn annulus(self, bore: Shape) -> f64 {
        let (a, b, r) = match bore {
            Self::Circle(p, r) => (p, p, r),
            Self::Capsule(a, b, r) => (a, b, r),
            _ => return f64::NEG_INFINITY,
        };
        let inset = |p: P| match self {
            Self::Circle(c, r) => r - distance(c, p),
            Self::Capsule(x, y, r) => r - point_segment(p, x, y),
            Self::Rect(lo, hi) | Self::RoundedRect(lo, hi, _) | Self::Oriented(lo, hi, ..) => {
                let (r, t) = match self {
                    Self::RoundedRect(_, _, r) => (r, 0.),
                    Self::Oriented(_, _, r, t) => (r, t),
                    _ => (0., 0.),
                };
                let p = p.around(self.midpoint(), -t);
                let x = (lo.x - p.x).max(p.x - hi.x) + r;
                let y = (lo.y - p.y).max(p.y - hi.y) + r;
                r - x.max(y).min(0.) - x.max(0.).hypot(y.max(0.))
            }
        };
        inset(a).min(inset(b)) - r
    }
}
impl P {
    pub fn around(self, center: P, angle: f64) -> P {
        if angle == 0. {
            return self;
        }
        let (s, c) = match angle.rem_euclid(360.) {
            90. => (1., 0.),
            180. => (0., -1.),
            270. => (-1., 0.),
            _ => angle.to_radians().sin_cos(),
        };
        let (x, y) = (self.x - center.x, self.y - center.y);
        P {
            x: center.x + x * c - y * s,
            y: center.y + y * c + x * s,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Copper {
    pub clearance: i64,
    pub object_id: Id,
    pub net_id: Option<Id>,
    pub layers: u64,
    pub shape: Shape,
    pub drill: Option<(P, f64)>,
}

impl Copper {
    /// Actual span of a plated drill even if no annulus is flashed.
    pub fn physical_layers(&self, state: &ProjectState) -> u64 {
        if self.drill.is_none() || !state.pcb.board.land_policies.contains_key(&self.object_id) {
            return self.layers;
        }
        state.pcb.board.expand(
            state
                .pcb
                .vias
                .iter()
                .find(|v| v.id == self.object_id)
                .map_or_else(
                    || {
                        state
                            .pcb
                            .board
                            .primitives
                            .iter()
                            .find(|p| {
                                p.id == self.object_id && p.kind == eda_model::primitive::Kind::Via
                            })
                            .map_or(3, |p| p.via_mask(&state.pcb.board))
                    },
                    |v| v.layer_mask,
                ),
        )
    }

    pub(crate) fn forbids(&self, state: &ProjectState, mask: u64) -> bool {
        state
            .pcb
            .board
            .land_policies
            .get(&self.object_id)
            .is_some_and(|p| p.mode == eda_model::pcb::LandMode::EndsOnly)
            && self.physical_layers(state) & mask & !self.layers != 0
    }

    /// Resolve the tool centerline when the caller is checking a single
    /// obstacle. Bulk checks use the precomputed artwork slot table.
    pub(crate) fn bore(&self, state: &ProjectState) -> Option<Shape> {
        let (p, r) = self.drill?;
        if state
            .footprints
            .footprints
            .iter()
            .any(|f| !f.details.slots.is_empty())
            && let Some(link) = state.pcb.pads.iter().find(|x| x.id == self.object_id)
            && let Some(c) = state
                .pcb
                .components
                .iter()
                .find(|c| c.id == link.component_id)
            && let Some(fp) = state
                .footprints
                .footprints
                .iter()
                .find(|f| f.id == c.footprint_id)
            && let Some(slot) = fp
                .details
                .slots
                .iter()
                .find(|s| s.pad == link.footprint_pad_id)
            && let Some(pad) = fp.pads.iter().find(|x| x.id == slot.pad)
        {
            return Some(placed_bore(pad, Some(slot), p, c.rotation, c.bottom));
        }
        Some(Shape::Circle(p, r))
    }
    /// Route and pin identity remain at the drill, even on eccentric pads.
    pub fn anchor(&self) -> Point {
        self.drill.map_or_else(
            || self.shape.center(),
            |(p, _)| Point::new(p.x as i64, p.y as i64),
        )
    }
}

/// Validation compares a measured gap at native precision. A width search
/// must fit the unrounded corridor, even when a radius falls on a half unit.
#[derive(Clone, Copy)]
pub(crate) enum Gap {
    Native,
    Exact,
}
impl Gap {
    pub(crate) fn below(self, distance: f64, required: i64) -> bool {
        let gap = match self {
            Self::Native => distance.round(),
            Self::Exact => distance,
        };
        gap < required as f64
    }
    pub(crate) fn violates(self, distance: f64, required: i64) -> bool {
        distance <= 0. || self.below(distance, required)
    }
    pub(crate) fn touches_other_net(
        self,
        state: &ProjectState,
        a: Copper,
        b: Copper,
        clearance: i64,
        drill_gap: i64,
    ) -> bool {
        if (a.net_id.is_some()
            && a.net_id == b.net_id
            && !a.forbids(state, b.layers)
            && !b.forbids(state, a.layers))
            || a.object_id == b.object_id
        {
            return false;
        }
        if a.layers & b.layers == 0 {
            return a.physical_layers(state) & b.layers != 0
                && a.bore(state)
                    .is_some_and(|hole| self.violates(separation(hole, b.shape), drill_gap))
                || b.physical_layers(state) & a.layers != 0
                    && b.bore(state)
                        .is_some_and(|hole| self.violates(separation(hole, a.shape), drill_gap));
        }
        let pcb = &state.pcb;
        use crate::checks::physical;
        let limit = physical::exact_gap(
            pcb,
            a.net_id,
            b.net_id,
            a.layers & b.layers,
            clearance.max(a.clearance).max(b.clearance),
            || [physical::kind(pcb, &a), physical::kind(pcb, &b)],
        );
        let distance = separation(measured_copper(pcb, &a), measured_copper(pcb, &b));
        let blocked = match self {
            Self::Native => physical::violates_limit(pcb, distance, limit),
            Self::Exact => distance <= 0. || distance < physical::gap_ticks(pcb, limit),
        };
        blocked
            || a.bore(state)
                .is_some_and(|tool| separation(tool, b.shape) < drill_gap as f64)
            || b.bore(state)
                .is_some_and(|tool| separation(tool, a.shape) < drill_gap as f64)
    }
}
pub fn rotate(point: Point, rotation: impl Into<eda_model::Angle>, bottom: bool) -> Point {
    rotation.into().rotate(point, bottom)
}

/// Bounds relative to the library origin, including pad edges and legend strokes.
pub fn footprint_bounds(footprint: &eda_model::Footprint) -> (Point, Point) {
    let mut min = Point::default();
    let mut max = Point::default();
    let mut include = |p: Point, w: i64, h: i64| {
        min.x = min.x.min(p.x - (w + 1) / 2);
        min.y = min.y.min(p.y - (h + 1) / 2);
        max.x = max.x.max(p.x + (w + 1) / 2);
        max.y = max.y.max(p.y + (h + 1) / 2);
    };
    if footprint.details.mounting_hole {
        if let [lo, _, hi, ..] = footprint.details.courtyard.as_slice() {
            return (*lo, *hi);
        }
        for hole in &footprint.holes {
            include(hole.position, hole.diameter, hole.diameter);
        }
    }
    for pad in &footprint.pads {
        let (a, b) = placed_land(pad, pad.position.into(), 0, false).bounds();
        include(Point::new(a.x.floor() as i64, a.y.floor() as i64), 0, 0);
        include(Point::new(b.x.ceil() as i64, b.y.ceil() as i64), 0, 0);
    }
    for region in &footprint.details.copper {
        for &v in &region.outline.vertices {
            include(v, region.outline.width, region.outline.width);
        }
    }
    for line in &footprint.legend {
        for point in &line.vertices {
            include(*point, line.width, line.width);
        }
    }
    (min, max)
}

/// Transform a local body rectangle without replacing a tilted body with its AABB.
pub fn placed_body(component: &eda_model::BoardComponent, (a, b): (Point, Point)) -> Shape {
    let u = P {
        x: (a.x + b.x) as f64 / 2.,
        y: (a.y + b.y) as f64 / 2.,
    };
    let p = P {
        x: if component.bottom { -u.x } else { u.x },
        y: u.y,
    }
    .around(Point::default().into(), component.rotation.degrees());
    let x = p.x + component.position.x as f64;
    let y = p.y + component.position.y as f64;
    let w = (b.x - a.x) as f64 / 2.;
    let h = (b.y - a.y) as f64 / 2.;
    let angle = component.rotation.degrees();
    if component.rotation.cardinal() {
        let (w, h) = if matches!(angle, 90. | 270.) {
            (h, w)
        } else {
            (w, h)
        };
        Shape::Rect(P { x: x - w, y: y - h }, P { x: x + w, y: y + h })
    } else {
        Shape::Oriented(
            P { x: x - w, y: y - h },
            P { x: x + w, y: y + h },
            0.,
            angle,
        )
    }
}
pub fn placed_footprint_corners(
    component: &eda_model::BoardComponent,
    bounds: (Point, Point),
) -> [Point; 2] {
    let (a, b) = placed_body(component, bounds).bounds();
    [
        Point::new(a.x.floor() as i64, a.y.floor() as i64),
        Point::new(b.x.ceil() as i64, b.y.ceil() as i64),
    ]
}

/// Board holes and the round nonplated bores of placed footprints.
pub fn nonplated_holes(state: &ProjectState) -> Vec<eda_model::pcb::MountingHole> {
    let mut holes = state.pcb.board.mounting_holes.clone();
    for (hole, _, _) in footprint_bores(state) {
        holes.push(hole);
    }
    holes
}

pub(crate) struct Bore {
    pub id: Id,
    pub position: Point,
    pub shape: Shape,
    pub required: i64,
}

/// Keep physical drill geometry independent of its copper exclusion distance.
pub(crate) fn bore_obstacles(state: &ProjectState, floor: i64) -> Vec<Bore> {
    state
        .pcb
        .board
        .mounting_holes
        .iter()
        .cloned()
        .map(|h| (h, None, None))
        .chain(footprint_bores(state))
        .map(|(h, _, local)| Bore {
            id: h.id,
            position: h.position,
            shape: Shape::Circle(h.position.into(), h.diameter as f64 / 2.),
            required: local.map_or(floor, |gap| gap.max(floor)),
        })
        .collect()
}

type PlacedBore = (eda_model::pcb::MountingHole, Option<i64>, Option<i64>);
pub(crate) fn footprint_bores(state: &ProjectState) -> Vec<PlacedBore> {
    use sha2::{Digest, Sha256};
    let definitions: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .filter(|f| !f.holes.is_empty())
        .map(|f| (f.id, &f.holes))
        .collect();
    let mut holes = Vec::new();
    if definitions.is_empty() {
        return holes;
    }
    for c in &state.pcb.components {
        let Some(local) = definitions.get(&c.footprint_id) else {
            continue;
        };
        for (index, h) in local.iter().enumerate() {
            let delta = rotate(h.position, c.rotation, c.bottom);
            let mut digest = Sha256::new();
            digest.update(c.id.as_bytes());
            digest.update(c.footprint_id.as_bytes());
            digest.update((index as u64).to_le_bytes());
            let id = Id::from_bytes(digest.finalize()[..16].try_into().unwrap());
            holes.push((
                eda_model::pcb::MountingHole {
                    mask_open: if c.bottom {
                        [h.films.mask[1], h.films.mask[0]]
                    } else {
                        h.films.mask
                    },
                    id,
                    position: Point::new(c.position.x + delta.x, c.position.y + delta.y),
                    diameter: h.diameter,
                },
                h.mask_expansion,
                h.clearance,
            ));
        }
    }
    holes
}

pub fn copper(state: &ProjectState) -> Vec<Copper> {
    let mut out = nominal_copper(state);
    crate::land_policy::apply(state, &mut out, false);
    out
}
pub(crate) fn nominal_copper(state: &ProjectState) -> Vec<Copper> {
    let mut out = build_copper(state, &state.pcb.tracks);
    crate::captions::append_copper(&state.pcb, &mut out);
    out.extend(
        state
            .pcb
            .board
            .primitives
            .iter()
            .flat_map(|p| crate::legend::marks::film(p, eda_model::marks::Film::Drawing)),
    );
    for o in state
        .pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.stroke() && o.layers() != 0)
    {
        for w in o.path().windows(2) {
            out.push(Copper {
                object_id: o.id,
                net_id: o.net_id,
                layers: o.layers(),
                clearance: 0,
                shape: Shape::Capsule(
                    w[0].into(),
                    w[1].into(),
                    eda_model::dimension::physical_ticks(o.width, o.width_nm) / 2.,
                ),
                drill: None,
            });
        }
    }
    out
}
/// One addressable point per assigned boundary for the connection graph.
/// The full copper area participates through fixed_copper::contacts. Never
/// use these points for plotting, clearance or pad/drill counts.
pub fn fixed_terminals(state: &ProjectState) -> impl Iterator<Item = Copper> + '_ {
    state
        .pcb
        .board
        .fixed_copper
        .iter()
        .filter(|f| f.net_id.is_some())
        .map(|f| Copper {
            object_id: f.id,
            net_id: f.net_id,
            layers: f.bit(),
            shape: Shape::Circle(f.vertices[0].into(), 0.),
            drill: None,
            clearance: 0,
        })
}
pub fn placed_bore(
    pad: &eda_model::FootprintPad,
    slot: Option<&eda_model::schematic::PlatedSlot>,
    center: P,
    parent: impl Into<eda_model::Angle>,
    bottom: bool,
) -> Shape {
    let r = pad.drill as f64 / 2.;
    let Some(slot) = slot else {
        return Shape::Circle(center, r);
    };
    let tilt = pad.frame.hole_rotation as f64 / 1e6;
    let t = pad.frame.angle(parent, bottom) + if bottom { -tilt } else { tilt };
    let end = |k: f64| {
        P {
            x: center.x + if bottom { -k } else { k } * (slot.width - pad.drill) as f64,
            y: center.y + k * (slot.height - pad.drill) as f64,
        }
        .around(center, t)
    };
    Shape::Capsule(end(-0.5), end(0.5), r)
}
pub fn placed_land(
    pad: &eda_model::FootprintPad,
    anchor: P,
    parent: impl Into<eda_model::Angle>,
    bottom: bool,
) -> Shape {
    let t = pad.frame.angle(parent, bottom);
    let d = pad.frame.offset;
    let center = P {
        x: anchor.x + if bottom { -(d.x as f64) } else { d.x as f64 },
        y: anchor.y + d.y as f64,
    }
    .around(anchor, t);
    let (width, height) = if matches!(t, 90. | 270.) {
        (pad.height, pad.width)
    } else {
        (pad.width, pad.height)
    };
    match pad.shape {
        PadShape::Circle => Shape::Circle(center, width as f64 / 2.0),
        PadShape::Rectangle | PadShape::RoundedRectangle | PadShape::Obround => {
            let min = P {
                x: center.x - width as f64 / 2.0,
                y: center.y - height as f64 / 2.0,
            };
            let max = P {
                x: center.x + width as f64 / 2.0,
                y: center.y + height as f64 / 2.0,
            };
            if t % 90. != 0. {
                let radius = match pad.shape {
                    PadShape::RoundedRectangle => pad
                        .corner_radius
                        .map_or(width.min(height) as f64 / 4., |r| r as f64),
                    PadShape::Obround => width.min(height) as f64 / 2.,
                    _ => 0.,
                };
                Shape::Oriented(min, max, radius, t)
            } else if pad.shape == PadShape::Obround {
                Shape::RoundedRect(min, max, width.min(height) as f64 / 2.0)
            } else if pad.shape == PadShape::RoundedRectangle {
                Shape::RoundedRect(
                    min,
                    max,
                    pad.corner_radius
                        .map_or(width.min(height) as f64 / 4.0, |r| r as f64),
                )
            } else {
                Shape::Rect(min, max)
            }
        }
    }
}
pub fn placed_slots(state: &ProjectState) -> HashMap<Id, Shape> {
    crate::artwork::placed(state).slots.into_iter().collect()
}
/// Potential route endpoints. A new route can restore a conditional annulus,
/// but it cannot turn an end-only via into an inner-layer connection.
pub fn lands(state: &ProjectState) -> Vec<Copper> {
    let mut out = physical_lands(state);
    crate::land_policy::targets(&state.pcb.board, &mut out);
    out
}
pub(crate) fn physical_lands(state: &ProjectState) -> Vec<Copper> {
    build_copper(state, &[])
}
fn build_copper(state: &ProjectState, tracks: &[eda_model::Track]) -> Vec<Copper> {
    let mut shapes = Vec::new();
    let components: HashMap<_, _> = state
        .pcb
        .components
        .iter()
        .map(|item| (item.id, item))
        .collect();
    let pads: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .flat_map(|footprint| {
            footprint
                .pads
                .iter()
                .map(move |pad| (pad.id, (footprint.id, pad)))
        })
        .collect();
    for pcb_pad in &state.pcb.pads {
        let Some(component) = components.get(&pcb_pad.component_id) else {
            continue;
        };
        let Some((footprint_id, pad)) = pads.get(&pcb_pad.footprint_pad_id) else {
            continue;
        };
        if *footprint_id != component.footprint_id {
            continue;
        }
        let local = rotate(pad.position, component.rotation, component.bottom);
        let center = P {
            x: (component.position.x + local.x) as f64,
            y: (component.position.y + local.y) as f64,
        };
        let shape = crate::custom_land::inner_anchor(
            pad,
            placed_land(pad, center, component.rotation, component.bottom),
        );
        let layers = if component.bottom {
            ((pad.layer_mask & 1) << 1) | ((pad.layer_mask & 2) >> 1)
        } else {
            pad.layer_mask & 3
        };
        let land = Copper {
            clearance: pad.clearance.unwrap_or(0),
            object_id: pcb_pad.id,
            net_id: pcb_pad.net_id,
            layers: state.pcb.board.expand(layers),
            shape,
            drill: (pad.drill > 0).then_some((center, pad.drill as f64 / 2.0)),
        };
        if let Some(entries) = state.pcb.board.placement.inner.get(&pcb_pad.id) {
            let sizes: Vec<_> = entries.iter().copied().filter(|(_, d)| *d > 0).collect();
            stack_land(&mut shapes, &state.pcb.board, land, &sizes);
        } else {
            shapes.push(land)
        }
    }
    let board = &state.pcb.board;
    for p in board.primitives.iter().filter(|p| p.land()) {
        let mut pad = crate::primitive::pad(p);
        pad.layers = board.expand(if p.kind == eda_model::primitive::Kind::Via {
            p.via_mask(board)
        } else {
            pad.layers
        });
        stack_land(&mut shapes, board, pad, &p.lands_um);
    }
    for track in tracks {
        let layer = track.layer.bit();
        for segment in track.vertices.windows(2) {
            shapes.push(Copper {
                clearance: 0,
                object_id: track.id,
                net_id: Some(track.net_id),
                layers: layer,
                shape: Shape::Capsule(
                    segment[0].into(),
                    segment[1].into(),
                    eda_model::dimension::physical_ticks(track.width, track.width_nm) / 2.0,
                ),
                drill: None,
            });
        }
    }
    for via in &state.pcb.vias {
        let center = P::from(via.position);
        let land = Copper {
            clearance: 0,
            object_id: via.id,
            net_id: Some(via.net_id),
            layers: board.expand(via.layer_mask),
            shape: Shape::Circle(
                center,
                eda_model::dimension::physical_ticks(via.diameter, via.diameter_nm) / 2.,
            ),
            drill: Some((
                center,
                eda_model::dimension::physical_ticks(via.drill, via.drill_nm) / 2.,
            )),
        };
        stack_land(
            &mut shapes,
            board,
            land,
            board
                .via_type(via.layer_mask)
                .map_or(&[], |v| v.lands_um.as_slice()),
        );
    }
    shapes
}

// The common annulus joins every foil and owns the sole drill. Wider lands
// overlap it on just their own foil. CAM emits the largest disc per layer.
pub fn via_land_diameter(
    board: &eda_model::pcb::Board,
    via: &eda_model::Via,
    layer: eda_model::Layer,
) -> i64 {
    board
        .via_type(via.layer_mask)
        .map_or(via.diameter, |ty| ty.diameter(layer, via.diameter))
}
pub(crate) fn stack_land(
    out: &mut Vec<Copper>,
    board: &eda_model::pcb::Board,
    mut land: Copper,
    overrides: &[(eda_model::Layer, u32)],
) {
    if !overrides.is_empty()
        && let Shape::Circle(center, r) = land.shape
    {
        let layers = board.layers();
        let radii = layers
            .iter()
            .filter(|l| l.bit() & land.layers != 0)
            .map(|l| {
                (
                    l.bit(),
                    overrides
                        .iter()
                        .find(|(k, _)| k == l)
                        .map_or(r, |(_, d)| eda_model::stack::native_um(*d) as f64 / 2.),
                )
            });
        let min = radii.clone().map(|(_, r)| r).fold(f64::INFINITY, f64::min);
        for (bit, radius) in radii {
            if radius > min {
                out.push(Copper {
                    layers: bit,
                    shape: Shape::Circle(center, radius),
                    drill: None,
                    ..land
                });
            }
        }
        land.shape = Shape::Circle(center, min);
    }
    out.push(land);
}

fn sq(x: f64) -> f64 {
    x * x
}
fn distance(a: P, b: P) -> f64 {
    (sq(a.x - b.x) + sq(a.y - b.y)).sqrt()
}
fn point_segment(p: P, a: P, b: P) -> f64 {
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let denominator = sq(abx) + sq(aby);
    if denominator == 0.0 {
        return distance(p, a);
    }
    let t = (((p.x - a.x) * abx + (p.y - a.y) * aby) / denominator).clamp(0.0, 1.0);
    distance(
        p,
        P {
            x: a.x + t * abx,
            y: a.y + t * aby,
        },
    )
}
fn orientation(a: P, b: P, c: P) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}
pub(crate) fn segments_intersect(a: P, b: P, c: P, d: P) -> bool {
    let o1 = orientation(a, b, c);
    let o2 = orientation(a, b, d);
    let o3 = orientation(c, d, a);
    let o4 = orientation(c, d, b);
    o1 * o2 <= 0.0
        && o3 * o4 <= 0.0
        && a.x.min(b.x) <= c.x.max(d.x)
        && c.x.min(d.x) <= a.x.max(b.x)
        && a.y.min(b.y) <= c.y.max(d.y)
        && c.y.min(d.y) <= a.y.max(b.y)
}
fn segment_segment(a: P, b: P, c: P, d: P) -> f64 {
    if segments_intersect(a, b, c, d) {
        0.0
    } else {
        point_segment(a, c, d)
            .min(point_segment(b, c, d))
            .min(point_segment(c, a, b))
            .min(point_segment(d, a, b))
    }
}
fn point_rect(p: P, min: P, max: P) -> f64 {
    let dx = (min.x - p.x).max(0.0).max(p.x - max.x);
    let dy = (min.y - p.y).max(0.0).max(p.y - max.y);
    (sq(dx) + sq(dy)).sqrt()
}
fn rect_edges(min: P, max: P) -> [(P, P); 4] {
    let a = min;
    let b = P { x: max.x, y: min.y };
    let c = max;
    let d = P { x: min.x, y: max.y };
    [(a, b), (b, c), (c, d), (d, a)]
}
fn segment_rect(a: P, b: P, min: P, max: P) -> f64 {
    if point_rect(a, min, max) == 0.0 || point_rect(b, min, max) == 0.0 {
        return 0.0;
    }
    rect_edges(min, max)
        .into_iter()
        .map(|(c, d)| segment_segment(a, b, c, d))
        .fold(f64::INFINITY, f64::min)
}
pub fn separation(a: Shape, b: Shape) -> f64 {
    match (a, b) {
        (s @ Shape::Oriented(a, b, r, t), other) | (other, s @ Shape::Oriented(a, b, r, t)) => {
            let c = s.midpoint();
            let local = |p: P| p.around(c, -t);
            let core = Shape::RoundedRect(a, b, r);
            match other {
                Shape::Circle(p, d) => separation(core, Shape::Circle(local(p), d)),
                Shape::Capsule(p, q, d) => separation(core, Shape::Capsule(local(p), local(q), d)),
                _ => {
                    // For two oriented cores, test containment as well as
                    // the distance of every rotated edge to the first core.
                    let (edges, radius) = core_edges(other);
                    if separation(Shape::Circle(c, 0.), other) == 0. {
                        return 0.;
                    }
                    edges
                        .into_iter()
                        .map(|(p, q)| separation(core, Shape::Capsule(local(p), local(q), radius)))
                        .fold(f64::INFINITY, f64::min)
                }
            }
        }
        // A rounded rectangle is the inset rectangle expanded by a disk.
        (Shape::RoundedRect(lo, hi, r), other) | (other, Shape::RoundedRect(lo, hi, r)) => {
            let core = Shape::Rect(
                P {
                    x: lo.x + r,
                    y: lo.y + r,
                },
                P {
                    x: hi.x - r,
                    y: hi.y - r,
                },
            );
            (separation(core, other) - r).max(0.0)
        }
        (Shape::Circle(a, ar), Shape::Circle(b, br)) => (distance(a, b) - ar - br).max(0.0),
        (Shape::Circle(c, r), Shape::Rect(min, max))
        | (Shape::Rect(min, max), Shape::Circle(c, r)) => (point_rect(c, min, max) - r).max(0.0),
        (Shape::Rect(amin, amax), Shape::Rect(bmin, bmax)) => {
            let dx = (bmin.x - amax.x).max(0.0).max(amin.x - bmax.x);
            let dy = (bmin.y - amax.y).max(0.0).max(amin.y - bmax.y);
            (sq(dx) + sq(dy)).sqrt()
        }
        (Shape::Capsule(a, b, r), Shape::Circle(c, cr))
        | (Shape::Circle(c, cr), Shape::Capsule(a, b, r)) => {
            (point_segment(c, a, b) - r - cr).max(0.0)
        }
        (Shape::Capsule(a, b, r), Shape::Rect(min, max))
        | (Shape::Rect(min, max), Shape::Capsule(a, b, r)) => {
            (segment_rect(a, b, min, max) - r).max(0.0)
        }
        (Shape::Capsule(a, b, r), Shape::Capsule(c, d, cr)) => {
            (segment_segment(a, b, c, d) - r - cr).max(0.0)
        }
    }
}

fn interpolate(p: P, q: P, t: f64) -> P {
    P {
        x: p.x + (q.x - p.x) * t,
        y: p.y + (q.y - p.y) * t,
    }
}
pub(crate) fn closest(p: P, a: P, b: P) -> P {
    let length = sq(b.x - a.x) + sq(b.y - a.y);
    if length == 0. {
        return a;
    }
    interpolate(
        a,
        b,
        (((p.x - a.x) * (b.x - a.x) + (p.y - a.y) * (b.y - a.y)) / length).clamp(0., 1.),
    )
}

// For reporting only. Each copper primitive is a point, line or rectangle
// expanded by a radius. Find the nearest core points, then the facing surfaces.
fn core_edges(shape: Shape) -> (Vec<(P, P)>, f64) {
    match shape {
        Shape::Oriented(a, b, r, t) => {
            let (edges, r) = core_edges(Shape::RoundedRect(a, b, r));
            let c = shape.midpoint();
            (
                edges
                    .into_iter()
                    .map(|(p, q)| (p.around(c, t), q.around(c, t)))
                    .collect(),
                r,
            )
        }
        Shape::Circle(p, r) => (vec![(p, p)], r),
        Shape::Capsule(p, q, r) => (vec![(p, q)], r),
        Shape::Rect(lo, hi) => (rect_edges(lo, hi).to_vec(), 0.),
        Shape::RoundedRect(lo, hi, r) => (
            rect_edges(
                P {
                    x: lo.x + r,
                    y: lo.y + r,
                },
                P {
                    x: hi.x - r,
                    y: hi.y - r,
                },
            )
            .to_vec(),
            r,
        ),
    }
}
pub fn gap_position(a: Shape, b: Shape) -> Point {
    let (left, ar) = core_edges(a);
    let (right, br) = core_edges(b);
    let mut best = (f64::INFINITY, left[0].0, right[0].0);
    for &(p, q) in &left {
        for &(s, t) in &right {
            let divisor = (q.x - p.x) * (t.y - s.y) - (q.y - p.y) * (t.x - s.x);
            if divisor != 0. && segments_intersect(p, q, s, t) {
                let cross = interpolate(
                    p,
                    q,
                    ((s.x - p.x) * (t.y - s.y) - (s.y - p.y) * (t.x - s.x)) / divisor,
                );
                return Point::new(cross.x.round() as i64, cross.y.round() as i64);
            }
            for (l, r) in [
                (p, closest(p, s, t)),
                (q, closest(q, s, t)),
                (closest(s, p, q), s),
                (closest(t, p, q), t),
            ] {
                let gap = distance(l, r);
                if gap < best.0 {
                    best = (gap, l, r);
                }
            }
        }
    }
    let (gap, l, r) = best;
    // Containment has no intervening gap: mark a point in the intersection.
    let point = if separation(Shape::Circle(l, 0.), b) == 0. {
        l
    } else if separation(a, Shape::Circle(r, 0.)) == 0. {
        r
    } else {
        interpolate(l, r, ((gap + ar - br) / (2. * gap)).clamp(0., 1.))
    };
    Point::new(point.x.round() as i64, point.y.round() as i64)
}

pub fn inside_polygon(p: P, polygon: &[P]) -> bool {
    if polygon.len() < 3 {
        return false;
    }
    let mut inside = false;
    for i in 0..polygon.len() {
        let a = polygon[i];
        let b = polygon[(i + 1) % polygon.len()];
        if point_segment(p, a, b) == 0.0 {
            return true;
        }
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

// Does a boundary segment enter the open interior of this primitive?
pub(crate) fn penetrates(shape: Shape, a: P, b: P) -> bool {
    match shape {
        Shape::Oriented(lo, hi, r, t) => penetrates(
            Shape::RoundedRect(lo, hi, r),
            a.around(shape.midpoint(), -t),
            b.around(shape.midpoint(), -t),
        ),
        Shape::Circle(p, r) => point_segment(p, a, b) < r,
        Shape::Capsule(p, q, r) => segment_segment(a, b, p, q) < r,
        Shape::RoundedRect(lo, hi, r) if r > 0. => {
            segment_rect(
                a,
                b,
                P {
                    x: lo.x + r,
                    y: lo.y + r,
                },
                P {
                    x: hi.x - r,
                    y: hi.y - r,
                },
            ) < r
        }
        Shape::Rect(lo, hi) | Shape::RoundedRect(lo, hi, _) => {
            // Intersect the two open intervals for the segment parameter.
            let (mut start, mut end) = (0.0_f64, 1.0_f64);
            for (p, q, min, max) in [(a.x, b.x, lo.x, hi.x), (a.y, b.y, lo.y, hi.y)] {
                if p == q {
                    if p <= min || p >= max {
                        return false;
                    }
                } else {
                    let u = (min - p) / (q - p);
                    let v = (max - p) / (q - p);
                    start = start.max(u.min(v));
                    end = end.min(u.max(v));
                }
            }
            start < end
        }
    }
}

pub fn board_distance(shape: Shape, polygon: &[P]) -> (bool, f64) {
    let points: Vec<P> = match shape {
        Shape::Circle(center, _) => vec![center],
        Shape::Oriented(lo, hi, ..) | Shape::RoundedRect(lo, hi, _) => vec![P {
            x: (lo.x + hi.x) / 2.0,
            y: (lo.y + hi.y) / 2.0,
        }],
        Shape::Rect(min, max) => vec![min, P { x: min.x, y: max.y }, max, P { x: max.x, y: min.y }],
        Shape::Capsule(a, b, _) => vec![a, b],
    };
    let mut min_distance = f64::INFINITY;
    for i in 0..polygon.len() {
        let a = polygon[i];
        let b = polygon[(i + 1) % polygon.len()];
        let edge = Shape::Capsule(a, b, 0.0);
        min_distance = min_distance.min(separation(shape, edge));
    }
    (
        min_distance > 0.0
            && points
                .into_iter()
                .all(|point| inside_polygon(point, polygon)),
        min_distance,
    )
}

/// Electrical islands of a single net, indexed in the same order as the input.
pub fn copper_groups(shapes: &[&Copper]) -> Vec<usize> {
    let mut parent: Vec<_> = (0..shapes.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (i, a) in shapes.iter().enumerate() {
        for (j, b) in shapes.iter().enumerate().skip(i + 1) {
            if a.layers & b.layers != 0 && separation(a.shape, b.shape) == 0.0 {
                let left = root(&mut parent, i);
                let right = root(&mut parent, j);
                parent[right] = left;
            }
        }
    }
    (0..shapes.len()).map(|i| root(&mut parent, i)).collect()
}

/// Flood physically touching copper on intersecting layers, including shorts
/// across logical net names. A multi-segment track retains one selection ID.
pub fn connected_copper(state: &ProjectState, seed: Id) -> Vec<Id> {
    let shapes = copper(state);
    let mut reached: std::collections::HashSet<Id> = std::collections::HashSet::new();
    let mut queue: Vec<Id> = Vec::new();
    let mut by_id: HashMap<Id, Vec<usize>> = HashMap::new();
    for (i, s) in shapes.iter().enumerate() {
        by_id.entry(s.object_id).or_default().push(i);
    }
    let mut contacts =
        crate::fixed_copper::contacts(state, &shapes.iter().collect::<Vec<_>>(), None);
    contacts.extend(
        crate::connections::board_groups(state)
            .0
            .into_iter()
            .map(|ids| ids.into_iter().collect()),
    );
    if by_id.contains_key(&seed) || contacts.iter().any(|ids| ids.contains(&seed)) {
        reached.insert(seed);
        queue.push(seed);
    }
    while let Some(current) = queue.pop() {
        for ids in contacts.iter().filter(|ids| ids.contains(&current)) {
            for id in ids {
                if reached.insert(*id) {
                    queue.push(*id);
                }
            }
        }
        for &i in by_id.get(&current).into_iter().flatten() {
            let a = shapes[i];
            for b in &shapes {
                if a.layers & b.layers != 0
                    && !reached.contains(&b.object_id)
                    && separation(a.shape, b.shape) == 0.
                {
                    reached.insert(b.object_id);
                    queue.push(b.object_id);
                }
            }
        }
    }
    let mut ids: Vec<_> = reached.into_iter().collect();
    ids.sort_unstable();
    ids
}

/// Reconstruct source centerlines only for measurement. Moving an endpoint
/// invalidates the affected offsets without changing the connectivity grid.
pub(crate) fn metric_point(p: &eda_model::Pcb, id: Id, point: Point, end: usize) -> P {
    let mut at = P::from(point);
    if let Some(d) = crate::checks::physical::board_minima(p).and_then(|m| m.residuals.get(&id)) {
        at.x += d[end].x as f64 / 127.;
        at.y += d[end].y as f64 / 127.;
    }
    at
}
pub(crate) fn measured_copper(p: &eda_model::Pcb, c: &Copper) -> Shape {
    let Some(offset) =
        crate::checks::physical::board_minima(p).and_then(|m| m.residuals.get(&c.object_id))
    else {
        return c.shape;
    };
    let shift = |v: P, i: usize| P {
        x: v.x + offset[i].x as f64 / 127.,
        y: v.y + offset[i].y as f64 / 127.,
    };
    let dimension =
        |value: f64| eda_model::dimension::scalar(value.round() as i64, None).nm() as f64 / 2.54;
    let corners = |a: P, b: P| {
        let at = shift(
            P {
                x: (a.x + b.x) * 0.5,
                y: (a.y + b.y) * 0.5,
            },
            0,
        );
        let w = dimension(b.x - a.x) * 0.5;
        let h = dimension(b.y - a.y) * 0.5;
        (
            P {
                x: at.x - w,
                y: at.y - h,
            },
            P {
                x: at.x + w,
                y: at.y + h,
            },
        )
    };
    match c.shape {
        Shape::Oriented(a, b, r, t) => {
            let (a, b) = corners(a, b);
            Shape::Oriented(a, b, r, t)
        }
        Shape::Circle(a, r) => Shape::Circle(
            shift(a, 0),
            if c.drill.is_some() {
                r
            } else {
                dimension(2. * r) / 2.
            },
        ),
        Shape::Capsule(a, b, r) => Shape::Capsule(shift(a, 0), shift(b, 1), r),
        Shape::Rect(a, b) => {
            let (a, b) = corners(a, b);
            Shape::Rect(a, b)
        }
        Shape::RoundedRect(a, b, r) => {
            let (a, b) = corners(a, b);
            Shape::RoundedRect(a, b, r)
        }
    }
}

#[cfg(test)]
mod diagnostic_points {
    use super::*;
    fn p(x: f64, y: f64) -> P {
        P { x, y }
    }
    #[test]
    fn crossing_clearance_and_containment_locate_on_the_relevant_geometry() {
        let horizontal = Shape::Capsule(p(0., 0.), p(100., 0.), 2.);
        let crossing = Shape::Capsule(p(75., -20.), p(75., 20.), 3.);
        assert_eq!(gap_position(horizontal, crossing), Point::new(75, 0));
        let hole = Shape::Circle(p(80., 10.), 4.);
        assert_eq!(gap_position(horizontal, hole), Point::new(80, 4));
        assert_eq!(gap_position(hole, horizontal), Point::new(80, 4));
        let pad = Shape::RoundedRect(p(0., 0.), p(60., 60.), 10.);
        assert_eq!(
            gap_position(Shape::Circle(p(20., 25.), 1.), pad),
            Point::new(20, 25)
        );
    }
}
