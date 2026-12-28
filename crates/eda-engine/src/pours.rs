//! Rebuildable positive copper. All geometry is in native board coordinates.
mod hatch;
mod links;
mod thermal;
mod tools;
use crate::geometry::{self, Copper, P, Shape};
use eda_model::{
    Id, Point, ProjectState,
    pcb::{Connect, Zone},
};
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule::*},
    float::single::SingleFloatOverlay,
    mesh::float::{
        outline::offset::OutlineOffset,
        style::{LineJoin, OutlineStyle},
    },
};
use std::{cell::RefCell, collections::HashSet, rc::Rc};
pub use tools::{Action, Status, Summary, preview, report};
pub(crate) use tools::{apply, covers};
type XY = [f64; 2];
type Ring = Vec<XY>;
type Area = Vec<Ring>;
type Areas = Vec<Area>;
#[derive(Clone)]
pub struct Island {
    pub polygon: Id,
    pub bit: u64,
    pub net: Id,
    pub contours: Area,
    pub contacts: HashSet<Id>,
    // Resolved per zone, including component and footprint overrides.
    pub(crate) thermal: std::sync::Arc<HashSet<Id>>,
    pub triangles: Vec<usize>,
}
impl Island {
    /// Test the generated copper, including its voids, rather than the authored boundary.
    pub fn contains(&self, point: Point) -> bool {
        touches(Shape::Circle(point.into(), 0.), &self.outline())
    }

    pub(crate) fn outline(&self) -> Vec<Vec<P>> {
        self.contours
            .iter()
            .map(|r| r.iter().map(|&[x, y]| P { x, y }).collect())
            .collect()
    }
}
// Revision and display colors are not inputs to copper generation. Align
// only those fields in the private key, then compare the entire board so
// new geometry fields automatically participate in invalidation.
fn same_pour_inputs(key: &mut eda_model::Pcb, pcb: &eda_model::Pcb) -> bool {
    key.revision = pcb.revision;
    for (cached, current) in key.nets.iter_mut().zip(&pcb.nets) {
        cached.color = current.color;
    }
    key == pcb
}

struct Cache {
    pcb: eda_model::Pcb,
    parts: eda_model::FootprintLibrary,
    result: Rc<Vec<Island>>,
}
thread_local! {static LAST:RefCell<Option<Cache>>=const{RefCell::new(None)};}
pub fn invalidate() {
    LAST.with(|c| *c.borrow_mut() = None);
}
/// A cold pour built off the editor thread. Keep geometry and its cache key
/// together so a concurrent board or footprint edit cannot install stale copper.
pub struct PreparedFill {
    pcb: eda_model::Pcb,
    parts: eda_model::FootprintLibrary,
    islands: Vec<Island>,
}

impl PreparedFill {
    /// Copy only existing, matching copper to a background checker. A miss
    /// must never initiate a synchronous pour on the requesting thread.
    pub fn cached(state: &ProjectState) -> Option<Self> {
        LAST.with(|slot| {
            let mut slot = slot.borrow_mut();
            let hit = slot.as_mut()?;
            (same_pour_inputs(&mut hit.pcb, &state.pcb) && hit.parts == state.footprints).then(
                || Self {
                    pcb: hit.pcb.clone(),
                    parts: hit.parts.clone(),
                    islands: (*hit.result).clone(),
                },
            )
        })
    }

    pub fn compute(state: ProjectState) -> Self {
        let islands = build(&state, None);
        Self {
            pcb: state.pcb,
            parts: state.footprints,
            islands,
        }
    }

    pub fn install(mut self, current: &ProjectState) -> bool {
        if !same_pour_inputs(&mut self.pcb, &current.pcb) || self.parts != current.footprints {
            return false;
        }
        LAST.with(|slot| {
            *slot.borrow_mut() = Some(Cache {
                pcb: self.pcb,
                parts: self.parts,
                result: Rc::new(self.islands),
            });
        });
        true
    }
}

pub fn fill(s: &ProjectState) -> Rc<Vec<Island>> {
    if s.pcb.board.pours.polygons.is_empty() && s.pcb.board.stack.iter().all(|r| r.plane.is_none())
    {
        return Rc::default();
    }
    LAST.with(|c| {
        let mut slot = c.borrow_mut();
        if let Some(hit) = slot.as_mut()
            && same_pour_inputs(&mut hit.pcb, &s.pcb)
            && hit.parts == s.footprints
        {
            return hit.result.clone();
        }
        let result = Rc::new(build(s, None));
        *slot = Some(Cache {
            pcb: s.pcb.clone(),
            parts: s.footprints.clone(),
            result: result.clone(),
        });
        result
    })
}
/// A clear Gerber contour cuts through every previously painted region.
/// Merge overlapping dark regions before assigning film polarity, while
/// retaining separate source contours for editing and diagnostics.
pub(crate) fn film(s: &ProjectState, bit: u64) -> Areas {
    film_with_nets(s, bit)
        .into_iter()
        .map(|(area, _)| area)
        .collect()
}
/// Same film contours as `film`, paired with the contributing net IDs of each
/// outer ring (`Area` outer contour index 0). Merged cross-net unions list all
/// contributing nets so callers never mislabel a merged contour with one net.
pub(crate) fn film_with_nets(s: &ProjectState, bit: u64) -> Vec<(Area, Vec<Id>)> {
    let fills = fill(s);
    let islands: Vec<_> = fills.iter().filter(|i| i.bit == bit).collect();
    let mut areas: Areas = islands.iter().map(|i| i.contours.clone()).collect();
    let all_island_nets: Vec<Id> = islands.iter().map(|i| i.net).collect();
    if areas.len() > 1
        && s.pcb.board.pours.polygons.iter().any(|z| {
            z.bit() == bit
                && !z.shelved
                && matches!(
                    z.same_net,
                    Some(eda_model::pcb::SameNet::All | eda_model::pcb::SameNet::PolygonsOnly)
                )
                && fills.iter().any(|i| {
                    i.polygon == z.id
                        && fills
                            .iter()
                            .any(|j| j.bit == bit && j.net == i.net && j.polygon != i.polygon)
                })
        })
    {
        let last = areas.pop().unwrap();
        let merged: Areas = last.overlay(&areas, Union, FillRule::NonZero);
        return merged
            .into_iter()
            .map(|out_area| {
                let mut nets = std::collections::BTreeSet::new();
                if !out_area.is_empty() {
                    // Include hole contours in the subject (EvenOdd parity excludes
                    // voids) so an isolated net island inside a moat hole does NOT
                    // get tagged onto the surrounding plane's outer ring.
                    let subject: Area = out_area.clone();
                    for isl in &islands {
                        let hit: Vec<Area> =
                            subject.overlay(&isl.contours, Intersect, FillRule::EvenOdd);
                        let overlaps_area = hit
                            .iter()
                            .flat_map(|shape| shape.iter())
                            .any(|ring| area(ring).abs() > 0.0);
                        if overlaps_area {
                            nets.insert(isl.net);
                        }
                    }
                }
                let mut ids: Vec<Id> = if nets.is_empty() {
                    all_island_nets.clone()
                } else {
                    nets.into_iter().collect()
                };
                ids.sort();
                ids.dedup();
                (out_area, ids)
            })
            .collect();
    }
    areas
        .into_iter()
        .zip(islands.iter().map(|i| vec![i.net]))
        .collect()
}
pub(crate) fn area(r: &Ring) -> f64 {
    r.iter()
        .zip(r.iter().cycle().skip(1))
        .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
        .sum::<f64>()
        * 0.5
}
/// Allow only source-to-native coordinate rounding at the edges of
/// a saved teardrop. A detached or differently sized cache cannot
/// replace the source generator's footprint.
pub(crate) fn inside_source(source: &[Point], saved: &[Point]) -> bool {
    let bounds = offset(&vec![vec![ring(source)]], 3.);
    ring(saved)
        .overlay(&bounds, Difference, FillRule::NonZero)
        .is_empty()
}
fn ring(points: &[Point]) -> Ring {
    let mut r: Ring = points.iter().map(|p| [p.x as f64, p.y as f64]).collect();
    if area(&r) < 0. {
        r.reverse();
    }
    r
}
// A custom pad may request the convex envelope for *zone clearances*
// only. The copper, drill and contact paths still use its original shape.
fn clearance_ring(mut outline: Ring, pad: Option<&&eda_model::FootprintPad>) -> Ring {
    if pad.and_then(|p| p.custom.as_ref())
        != Some(&eda_model::schematic::CustomClearance::ConvexHull)
    {
        return outline;
    }
    outline.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    outline.dedup();
    let side = |pts: &[XY]| {
        let mut side: Ring = vec![];
        for &p in pts {
            while side.len() >= 2 {
                let q = side[side.len() - 2];
                let r = side[side.len() - 1];
                if (r[0] - q[0]) * (p[1] - q[1]) > (r[1] - q[1]) * (p[0] - q[0]) {
                    break;
                }
                side.pop();
            }
            side.push(p);
        }
        side.pop();
        side
    };
    let mut result = side(&outline);
    outline.reverse();
    result.extend(side(&outline));
    result
}
fn offset(a: &Areas, d: f64) -> Areas {
    if d == 0. || a.is_empty() {
        return a.clone();
    }
    a.outline(&OutlineStyle::new(d).line_join(LineJoin::Round(0.16)))
}
// The corners of a floating fragment contribute to its threshold area.
// KiCad 10 refill controls (013-m08r) use a 1 µm inset allowance and a
// whole-circle segment count set by the project chord error. Apply this
// to the actual fill, independent of whether pruning is currently enabled.
fn neck_opening(body: &Areas, zone: &eda_model::pcb::Polygon) -> Areas {
    let half = zone.neck as f64 * 0.5;
    let Some(source) = &zone.kicad else {
        return offset(&offset(body, -half), half);
    };
    let radius = half - 1000. / 2.54;
    if radius <= 0. {
        return body.clone();
    }
    let tolerance = f64::from(source.max_error_nm.unwrap_or(5000).max(1)) / 2.54;
    let half_angle = (1. - (tolerance / radius).min(1.)).acos();
    let segments = (std::f64::consts::PI / half_angle).round().max(8.);
    let join = LineJoin::Round(std::f64::consts::TAU / segments);
    let style = |d| OutlineStyle::new(d).line_join(join.clone());
    body.outline(&style(-radius)).outline(&style(radius))
}
// Native units are 2.54 nm. A nominal whole-µm clearance can round
// down by half a native unit. The two plotted axial coordinates can then
// straddle a rounding threshold and lose a full µm. Round that final
// fraction outward, leaving exactly representable tangencies unchanged.
fn plot_floor(distance: f64) -> f64 {
    let microns = distance * 127. / 50000.;
    distance.max((microns.round() * 50000. / 127.).ceil())
}
// Round offset joins use inscribed chords. Cover their shortfall with
// circumscribed discs. Allow for independent 1 µm Gerber coordinate
// rounding on oblique chords, preserving the exact axial tangents.
fn protect_clearance(cuts: &mut Areas, distance: f64, contour: &Area) {
    if distance <= 0. {
        return;
    }
    let margin = 1.5 / 0.00254;
    for ring in contour {
        for (&[x, y], &[u, v]) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            // The two sides of a gap each move by at most sqrt(2)/2 µm on
            // the plot grid. Guard the whole slope, including shallow spans
            // where both ends of the offset round toward the obstacle.
            if x != u && y != v {
                let dx = u - x;
                let dy = v - y;
                cuts.push(vec![spoke(
                    (x + u) / 2.,
                    (y + v) / 2.,
                    dx.hypot(dy) / 2.,
                    distance + margin,
                    dy.atan2(dx).to_degrees(),
                )]);
            }
            // Intersect instead of clamping vertices. Shortening an
            // oblique chord would remove the rounding allowance.
            let disc = envelope(Shape::Circle(P { x, y }, distance), margin);
            cuts.extend(disc.overlay(
                &rect(x, y, distance, distance),
                Intersect,
                FillRule::NonZero,
            ));
        }
    }
}
fn spoke(x: f64, y: f64, span: f64, half_width: f64, angle: f64) -> Ring {
    let (sin, cos) = angle.to_radians().sin_cos();
    rect(0., 0., span, half_width)
        .into_iter()
        .map(|[u, v]| [x + u * cos - v * sin, y + u * sin + v * cos])
        .collect()
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> Ring {
    vec![
        [x - w, y - h],
        [x + w, y - h],
        [x + w, y + h],
        [x - w, y + h],
    ]
}
// Circumscribe the rounded core so chords cannot reduce clearance.
pub(crate) fn envelope(shape: Shape, gap: f64) -> Ring {
    envelope_with_segments(shape, gap, 40)
}
fn envelope_with_segments(shape: Shape, gap: f64, n: usize) -> Ring {
    let (a, b, r, segment) = match shape {
        Shape::Oriented(a, b, r, t) => {
            let c = shape.midpoint();
            // Limit circumscribed arc error to 49 native ticks (0.125 µm).
            let radius = (r + gap).max(0.);
            let n = ((std::f64::consts::PI / (radius / (radius + 49.)).acos()).ceil() as usize)
                .max(40)
                .next_multiple_of(4);
            return envelope_with_segments(Shape::RoundedRect(a, b, r), gap, n)
                .into_iter()
                .map(|[x, y]| {
                    let p = P { x, y }.around(c, t);
                    [p.x, p.y]
                })
                .collect();
        }
        Shape::Circle(p, r) => (p, p, r, true),
        Shape::Capsule(a, b, r) => (a, b, r, true),
        Shape::Rect(a, b) => (a, b, 0., false),
        Shape::RoundedRect(a, b, r) => (a, b, r, false),
    };
    let mut path = Vec::new();
    let radius = (r + gap) / (std::f64::consts::PI / n as f64).cos();
    let start = if segment {
        (b.y - a.y).atan2(b.x - a.x)
    } else {
        0.
    };
    for i in 0..n {
        let (y, x) = (start + (i as f64 + 0.5) * std::f64::consts::TAU / n as f64).sin_cos();
        let p = if segment {
            if !(n / 4..3 * n / 4).contains(&i) {
                b
            } else {
                a
            }
        } else {
            P {
                x: if x > 0. { b.x - r } else { a.x + r },
                y: if y > 0. { b.y - r } else { a.y + r },
            }
        };
        path.push([p.x + x * radius, p.y + y * radius]);
    }
    path
}
pub(crate) fn touches(shape: Shape, outline: &[Vec<P>]) -> bool {
    within(shape, outline, 0.)
}

fn within(shape: Shape, outline: &[Vec<P>], tolerance: f64) -> bool {
    within_rings(shape, outline.iter(), tolerance)
}

// A board-wide ground pour can have thousands of holes. Prepare
// conservative boxes once per island, without changing the contact
// test for any candidate edge or center (including rounded centers).
fn contact_test(outline: &[Vec<P>]) -> impl Fn(Shape) -> bool + '_ {
    let bounds: Vec<_> = outline
        .iter()
        .map(|ring| {
            let (mut a, mut b) = (ring[0], ring[0]);
            for p in ring {
                a.x = a.x.min(p.x);
                a.y = a.y.min(p.y);
                b.x = b.x.max(p.x);
                b.y = b.y.max(p.y);
            }
            (a, b)
        })
        .collect();
    move |shape| {
        let (a, b) = shape.bounds();
        let overlaps = |(lo, hi): (P, P)| {
            lo.x <= a.x.max(b.x) + 1.
                && lo.y <= a.y.max(b.y) + 1.
                && hi.x >= a.x.min(b.x) - 1.
                && hi.y >= a.y.min(b.y) - 1.
        };
        overlaps(bounds[0])
            && within_rings(
                shape,
                outline
                    .iter()
                    .zip(&bounds)
                    .filter_map(|(ring, &rect)| overlaps(rect).then_some(ring)),
                0.,
            )
    }
}
fn within_rings<'a>(
    shape: Shape,
    rings: impl Iterator<Item = &'a Vec<P>> + Clone,
    tolerance: f64,
) -> bool {
    let p = shape.center().into();
    let mut contours = rings.clone();
    if geometry::inside_polygon(p, contours.next().unwrap())
        && !contours.any(|h| geometry::inside_polygon(p, h))
    {
        return true;
    }
    let (a, b) = shape.bounds();
    let r = tolerance;
    let (x, y, u, v) = (
        a.x.min(b.x) - r,
        a.y.min(b.y) - r,
        a.x.max(b.x) + r,
        a.y.max(b.y) + r,
    );
    let mut rings = rings;
    rings.any(|ring| {
        ring.iter()
            .zip(ring.iter().cycle().skip(1))
            .any(|(&c, &d)| {
                c.x.min(d.x) <= u
                    && c.x.max(d.x) >= x
                    && c.y.min(d.y) <= v
                    && c.y.max(d.y) >= y
                    && geometry::separation(shape, Shape::Capsule(c, d, 0.)) <= tolerance
            })
    })
}
/// Canvas selections and MCP object references use a single PCB ID space.
/// Preserve an unchanged orphaned override left by an earlier component
/// removal, but never create one through a full-array replacement.
pub(crate) fn valid_references(pcb: &eda_model::Pcb, polygons: &[eda_model::pcb::Polygon]) -> bool {
    if polygons.is_empty() {
        return true;
    }
    let b = &pcb.board;
    let ids: HashSet<_> = polygons.iter().map(|z| z.id).collect();
    let mut reserved = [pcb.id, b.id]
        .into_iter()
        .chain(pcb.tracks.iter().map(|t| t.id))
        .chain(pcb.vias.iter().map(|t| t.id))
        .chain(pcb.components.iter().map(|t| t.id))
        .chain(pcb.pads.iter().map(|t| t.id))
        .chain(pcb.nets.iter().map(|t| t.id))
        .chain(pcb.applied_constraints.iter().map(|t| t.id))
        .chain(b.primitives.iter().map(|t| t.id))
        .chain(b.graphics.iter().map(|t| t.id))
        .chain(b.legend.iter().map(|t| t.id))
        .chain(b.mounting_holes.iter().map(|t| t.id))
        .chain(b.fixed_copper.iter().map(|t| t.id))
        .chain(b.placement.groups.keys().copied())
        .chain(
            b.stack
                .iter()
                .filter(|r| r.plane.is_some())
                .map(|r| plane_id(b.id, r.layer.bit())),
        );
    !reserved.any(|id| ids.contains(&id))
        && polygons.iter().all(|z| {
            z.relief.iter().all(|(id, relief)| {
                pcb.components.iter().any(|c| c.id == *id)
                    || b.pours
                        .polygons
                        .iter()
                        .find(|p| p.id == z.id)
                        .and_then(|p| p.relief.get(id))
                        == Some(relief)
            })
        })
}
pub fn plane_id(board: Id, bit: u64) -> Id {
    Id::from_u128(board.as_u128() ^ u128::from(bit))
}

pub fn plane_at(s: &ProjectState, layer: eda_model::Layer, at: Point) -> Option<Id> {
    let id = plane_id(s.pcb.board.id, layer.bit());
    let net = s.pcb.board.stack.iter().find(|r| r.layer == layer)?.plane?;
    fill(s)
        .iter()
        .any(|island| {
            island.polygon == id && touches(Shape::Circle(at.into(), 0.), &island.outline())
        })
        .then_some(net)
}

fn planes(s: &ProjectState) -> Vec<eda_model::pcb::Polygon> {
    let b = &s.pcb.board;
    b.stack
        .iter()
        .filter_map(|r| {
            let mut z =
                eda_model::pcb::Polygon::new(r.layer, Zone::Pour(r.plane?), b.outline.clone());
            z.same_net = None;
            z.id = plane_id(b.id, r.layer.bit());
            z.priority = i32::MIN;
            z.remove_dead = false;
            Some(z)
        })
        .collect()
}
struct Probe {
    polygon: Id,
    object: Id,
    center: Point,
    rays: Vec<(P, P)>,
    land: Option<Areas>,
}
pub(crate) fn interrupted(s: &ProjectState) -> Vec<(Id, Id, Point, usize, usize)> {
    let mut probes = vec![];
    let islands = build(s, Some(&mut probes));
    let mut out = vec![];
    for probe in probes {
        if let Some(metal) = &probe.land {
            if !islands
                .iter()
                .any(|i| i.polygon == probe.polygon && links::overlaps(metal, &i.contours))
            {
                out.push((probe.polygon, probe.object, probe.center, 0, 0));
            }
            if probe.rays.is_empty() {
                continue;
            }
        } else if !s.pcb.board.routing.planning.check_thermals {
            continue;
        }
        let contours: Vec<_> = islands
            .iter()
            .filter(|i| i.polygon == probe.polygon && i.contacts.contains(&probe.object))
            .map(Island::outline)
            .collect();
        let count = probe
            .rays
            .iter()
            .filter(|&&(start, end)| {
                contours.iter().any(|rings| {
                    geometry::inside_polygon(start, &rings[0])
                        && !rings
                            .iter()
                            .skip(1)
                            .any(|h| geometry::inside_polygon(start, h))
                        && !rings.iter().any(|ring| {
                            ring.iter()
                                .zip(ring.iter().cycle().skip(1))
                                .any(|(&a, &b)| geometry::segments_intersect(start, end, a, b))
                        })
                })
            })
            .count();
        if count < probe.rays.len() {
            out.push((
                probe.polygon,
                probe.object,
                probe.center,
                count,
                probe.rays.len(),
            ));
        }
    }
    out
}
fn build(s: &ProjectState, mut probes: Option<&mut Vec<Probe>>) -> Vec<Island> {
    // A dead contour stops clearing lower priorities, but can itself gain
    // a connection as a result. Keep evaluating these candidates until the
    // same contours drop out twice in succession. A mutually blocking pair
    // can oscillate, so bound the passes and fall back to a deterministic
    // priority sweep. Preserve stable exclusions, so an oscillation on
    // another layer cannot reset an already connected component.
    let mut rejected = std::collections::HashMap::new();
    let limit = s.pcb.board.pours.polygons.len().saturating_add(2);
    let last = limit.saturating_mul(2);
    for pass in 0..=last {
        if let Some(p) = probes.as_deref_mut() {
            p.clear();
        }
        let sweep = pass >= limit;
        let mut next = std::collections::HashMap::new();
        let mut result = build_pass(
            s,
            probes.as_deref_mut(),
            &rejected,
            &mut next,
            sweep,
            pass == last,
        );
        if pass == last || !sweep && next == rejected {
            // If a pathological dependency graph exhausts the sweep,
            // conservatively omit any remaining unreachable copper.
            result.retain(|i| {
                !next
                    .get(&i.polygon)
                    .is_some_and(|areas| areas.contains(&i.contours))
            });
            return result;
        }
        if sweep {
            if next.is_empty() {
                return result;
            }
            // The sweep only adds exclusions, highest priority first.
            for (id, areas) in next {
                rejected.entry(id).or_default().extend(areas);
            }
        } else if pass + 1 == limit {
            // Restart only the sources that are still changing.
            rejected.retain(|id, areas| next.get(id) == Some(areas));
        } else {
            rejected = next;
        }
    }
    unreachable!()
}
type Exclusions = std::collections::HashMap<Id, Areas>;
fn removed(exclusions: &Exclusions, i: &Island) -> bool {
    exclusions
        .get(&i.polygon)
        // A changed overlay extent can shift otherwise identical vertices
        // below native resolution. Only the obstacle prediction tolerates
        // this noise. Convergence still requires identical full contours.
        .is_some_and(|areas| {
            areas.iter().any(|candidate| {
                candidate.len() == i.contours.len()
                    && candidate.iter().zip(&i.contours).all(|(a, b)| {
                        a.len() == b.len()
                            && a.iter()
                                .flatten()
                                .zip(b.iter().flatten())
                                .all(|(x, y)| x.round() == y.round())
                    })
            })
        })
}
fn build_pass(
    s: &ProjectState,
    mut probes: Option<&mut Vec<Probe>>,
    rejected: &Exclusions,
    next: &mut Exclusions,
    sweep: bool,
    final_pass: bool,
) -> Vec<Island> {
    let rules = crate::checks::constraints(s);
    let pcb = &s.pcb;
    let mut all = geometry::nominal_copper(s);
    crate::land_policy::apply(s, &mut all, true);
    let extensions = if crate::artwork::has_extensions(s) {
        crate::artwork::extensions(s, &all.iter().collect::<Vec<_>>())
    } else {
        vec![]
    };
    let defaults: std::collections::HashMap<_, _> = s
        .footprints
        .footprints
        .iter()
        .filter_map(|f| f.details.zone_connect.map(|z| (f, z)))
        .flat_map(|(f, z)| f.pads.iter().map(move |p| (p.id, z)))
        .collect();
    let overrides: std::collections::HashMap<_, _> = s
        .footprints
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .map(|p| (p.id, p))
        .collect();
    let land_rules: std::collections::HashMap<_, _> = pcb
        .pads
        .iter()
        .filter_map(|p| Some((p.id, *overrides.get(&p.footprint_pad_id)?)))
        .collect();
    let pads: std::collections::HashMap<_, _> = pcb
        .pads
        .iter()
        .map(|p| {
            (
                p.id,
                land_rules
                    .get(&p.id)
                    .and_then(|land| land.zone_style(defaults.get(&land.id).copied())),
            )
        })
        .chain(
            pcb.board
                .primitives
                .iter()
                .filter(|p| p.kind == eda_model::primitive::Kind::Pad)
                .map(|p| (p.id, None)),
        )
        .collect();
    let rotations = pcb
        .components
        .iter()
        .map(|c| (c.id, (c.rotation.degrees(), c.bottom)))
        .collect::<std::collections::HashMap<_, _>>();
    let owners: std::collections::HashMap<_, _> =
        pcb.pads.iter().map(|p| (p.id, p.component_id)).collect();
    let angles = pcb
        .pads
        .iter()
        .filter_map(|p| {
            let land = overrides.get(&p.footprint_pad_id)?;
            let (rot, bottom) = rotations.get(&p.component_id)?;
            let angle = land
                .thermal_angle
                .as_deref()
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|a| a.is_finite())
                .unwrap_or(if land.shape == eda_model::PadShape::Circle {
                    45.
                } else {
                    0.
                });
            Some((p.id, rot + if *bottom { -angle } else { angle }))
        })
        .collect::<std::collections::HashMap<_, _>>();
    let planes = planes(s);
    let mut zones: Vec<_> = pcb
        .board
        .pours
        .polygons
        .iter()
        .chain(&planes)
        .filter(|z| !z.shelved)
        .collect();
    zones.sort_by_key(|z| z.pour_order());
    let board = offset(
        &vec![vec![ring(&pcb.board.outline)]],
        -(rules.board_edge_clearance as f64),
    );
    let art = crate::artwork::placed(s);
    let mut result: Vec<Island> = Vec::new();
    let mut adjacency: Vec<Vec<usize>> = Vec::new();
    for z in &zones {
        let Zone::Pour(net) = z.zone else { continue };
        let bit = z.bit();
        use eda_model::pcb::SameNet;
        let avoid = matches!(z.same_net, Some(SameNet::None | SameNet::PolygonsOnly));
        use crate::checks::physical as phys;
        // A modern loose PCB carries no project clearance rule. Its explicit
        // positive zone clearance controls repour until a native rule is set.
        // Keep DRC independent: it still checks the full native fallback.
        let floor = if z.kicad.is_some()
            && z.clearance > 0
            && pcb.board.pours.imported_rules.is_none()
            && pcb.board.routing.profile().is_none()
            && !pcb
                .applied_constraints
                .iter()
                .any(|c| c.rule_id == "DRC_CLEARANCE")
        {
            z.clearance
        } else {
            rules.copper_clearance
        };
        let raises_floor = |other, distance: f64, base: i64| {
            let (floor, owner) =
                phys::gap(pcb, Some(net), other, bit, base.max(z.clearance).max(floor));
            distance > floor as f64
                || owner.is_some_and(|i| pcb.board.routing.rules[i].opposing_net.is_some())
        };
        let spacing = |other, kind| {
            let limit = phys::exact_gap(pcb, Some(net), other, bit, floor.max(z.clearance), || {
                [phys::POLYGON, kind]
            });
            // Offset in physical units. Reserve one coordinate tick for
            // contour quantization on fractional-micrometre clearances.
            phys::gap_ticks(pcb, limit)
                + if !phys::precise_limit(pcb, limit) || limit.0.nm().is_multiple_of(1000) {
                    0.
                } else {
                    1.
                }
        };
        let clearance = phys::gap(pcb, Some(net), None, bit, floor.max(z.clearance)).0 as f64;
        let windows = z.pattern.hatch_windows(z.kicad.is_some());
        let solid = z.pattern.mode == eda_model::pcb::PourMode::Solid || windows;
        let mut body = if solid {
            board.overlay(&ring(&z.outline), Intersect, FillRule::NonZero)
        } else {
            board.overlay(&hatch::metal(z), Intersect, FillRule::NonZero)
        };
        let mut lands = vec![];
        let automatic = z.links_enabled();
        let inside = |center: P, ring: &[Point]| {
            geometry::inside_polygon(
                center,
                &ring.iter().copied().map(Into::into).collect::<Vec<_>>(),
            )
        };
        let candidate = |center: P| {
            inside(center, &z.outline)
                && !z.voids.iter().any(|v| inside(center, v))
                && !pcb
                    .board
                    .primitives
                    .iter()
                    .any(|o| o.cut() && inside(center, &o.path()))
                && !zones
                    .iter()
                    .any(|q| q.bit() == bit && q.zone == Zone::Cutout && inside(center, &q.outline))
        };
        let mut thermal_ids = HashSet::new();
        let mut smt = thermal::Reliefs::default();
        let mut cuts: Areas = zones
            .iter()
            .filter(|q| q.bit() == bit && !matches!(q.zone, Zone::Pour(_)))
            .map(|q| vec![ring(&q.outline)])
            .collect();
        cuts.extend(z.voids.iter().map(|r| vec![ring(r)]));
        for island in result
            .iter()
            .filter(|i| i.bit == bit && !removed(rejected, i))
        {
            let mut other_clearance = 0;
            let distance = if net == island.net {
                match z.same_net {
                    Some(SameNet::All | SameNet::PolygonsOnly) => continue,
                    Some(SameNet::None) => clearance,
                    None => 0.,
                }
            } else {
                other_clearance = zones
                    .iter()
                    .find(|p| p.id == island.polygon)
                    .unwrap()
                    .clearance;
                spacing(Some(island.net), phys::POLYGON).max(other_clearance as f64)
            };
            let distance =
                if net != island.net && raises_floor(Some(island.net), distance, other_clearance) {
                    let d = plot_floor(distance);
                    protect_clearance(&mut cuts, d, &island.contours);
                    d
                } else {
                    distance
                };
            cuts.extend(offset(&vec![island.contours.clone()], distance));
        }
        for cut in pcb.board.primitives.iter().filter(|o| o.cut()) {
            cuts.extend(offset(
                &vec![vec![ring(&cut.path())]],
                rules.board_edge_clearance as f64,
            ));
        }
        for k in pcb.board.primitives.iter().filter(|o| {
            o.keepout() && o.restrictions[4] && s.pcb.board.expand(o.layers()) & bit != 0
        }) {
            let areas = crate::keepout::areas(k)
                .into_iter()
                .map(|r| vec![r])
                .collect();
            if z.kicad.is_some() && k.source_keepout {
                cuts.extend(areas);
            } else {
                cuts.extend(offset(&areas, clearance.max(floor as f64)));
            }
        }
        for k in crate::keepout::placed(s) {
            if k.layers & bit != 0 && k.rules.pours {
                cuts.push(vec![ring(&k.contour)]);
            }
        }
        for r in art.regions.iter().filter(|r| {
            !r.legend
                && r.bit == bit
                && (r.net != Some(net)
                    || avoid && pcb.board.fixed_copper.iter().any(|f| f.id == r.id))
        }) {
            let contour = vec![clearance_ring(ring(&r.points), land_rules.get(&r.id))];
            let distance = spacing(r.net, r.kind()).max(r.clearance() as f64);
            let width = r.width as f64 / 2.;
            let d = if r.net != Some(net)
                && (pcb.board.fixed_copper.iter().any(|f| f.id == r.id)
                    || raises_floor(r.net, distance, 0))
            {
                let d = plot_floor(distance) + width;
                protect_clearance(&mut cuts, d, &contour);
                d
            } else {
                distance + width
            };
            cuts.extend(offset(&vec![contour], d));
        }
        for h in &geometry::bore_obstacles(s, rules.drill_copper_clearance) {
            cuts.push(vec![envelope(h.shape, h.required as f64)]);
        }
        // An omitted annulus never removes the plated hole. Isolate even a
        // same-net pour from the barrel on a forbidden skip layer.
        if !pcb.board.land_policies.is_empty() {
            for c in &all {
                if let Some((p, r)) = c.drill
                    && c.layers & bit == 0
                    && c.physical_layers(s) & bit != 0
                {
                    cuts.push(vec![envelope(
                        art.bore(c.object_id, p, r),
                        (rules.drill_copper_clearance as f64).max(clearance).max(1.),
                    )]);
                }
            }
        }
        for c in all.iter().filter(|c| c.layers & bit != 0) {
            let gap = spacing(
                c.net_id,
                if pcb
                    .board
                    .routing
                    .rules
                    .iter()
                    .any(|r| !r.pair_um.is_empty())
                {
                    phys::kind(pcb, c)
                } else {
                    phys::TRACK
                },
            )
            .max(c.clearance as f64);
            if c.net_id != Some(net) {
                cuts.push(vec![envelope(geometry::measured_copper(pcb, c), gap)]);
                if let Some((p, r)) = c.drill {
                    cuts.push(vec![envelope(
                        art.bore(c.object_id, p, r),
                        rules.drill_copper_clearance as f64,
                    )]);
                }
                continue;
            }
            if avoid && c.drill.is_none() && !pads.contains_key(&c.object_id) {
                cuts.push(vec![envelope(c.shape, gap.max(clearance))]);
                continue;
            }
            let relief = owners.get(&c.object_id).and_then(|id| z.relief.get(id));
            let style = if let Some(r) = relief {
                r.style
            } else if let Some(style) = pads.get(&c.object_id) {
                style
                    .or(
                        if land_rules
                            .get(&c.object_id)
                            .map_or(c.drill.is_none(), |p| p.drill == 0)
                        {
                            z.surface
                        } else {
                            None
                        },
                    )
                    .unwrap_or(z.pads)
            } else if c.drill.is_some() {
                z.vias
            } else {
                Connect::Direct
            };
            let local = land_rules.get(&c.object_id).map(|land| &land.zone_rules);
            let air =
                relief.map_or_else(|| local.and_then(|r| r.gap).unwrap_or(z.gap), |r| r.gap) as f64;
            let extension = extensions.iter().find(|e| {
                e.pad == c.object_id
                    && e.bit == bit
                    && pcb
                        .pads
                        .iter()
                        .find(|pad| pad.id == e.pad)
                        .and_then(|pad| overrides.get(&pad.footprint_pad_id))
                        .is_some_and(|p| p.custom.is_some())
            });
            let relief_mask = |distance| {
                if let Some(ext) = extension {
                    let mut contour: Ring = ext.ring.iter().map(|v| [v.x, v.y]).collect();
                    if area(&contour) < 0. {
                        contour.reverse();
                    }
                    return offset(
                        &vec![vec![clearance_ring(contour, land_rules.get(&c.object_id))]],
                        distance,
                    );
                }
                vec![vec![envelope(c.shape, distance)]]
            };
            let center = c.shape.midpoint();
            let link = automatic
                && style != Connect::None
                && (pads.contains_key(&c.object_id) || c.drill.is_some())
                && candidate(center);
            if link {
                let metal = links::metal(
                    c.shape,
                    extension.map(|ext| ext.ring.as_slice()),
                    c.drill.map(|(p, r)| art.bore(c.object_id, p, r)),
                );
                if style == Connect::Direct
                    && let Some(checks) = probes.as_deref_mut()
                {
                    checks.push(Probe {
                        polygon: z.id,
                        object: c.object_id,
                        center: c.shape.center(),
                        rays: vec![],
                        land: Some(metal.clone()),
                    });
                }
                lands.push(links::Land {
                    id: c.object_id,
                    center,
                    metal,
                    relief: None,
                });
            }
            match style {
                Connect::Direct => (),
                Connect::None => cuts.extend(relief_mask(
                    if z.kicad.is_some()
                        && relief.is_none()
                        && land_rules.contains_key(&c.object_id)
                    {
                        gap
                    } else {
                        gap.max(air)
                    },
                )),
                Connect::Thermal => {
                    thermal_ids.insert(c.object_id);
                    let masks = relief_mask(air);
                    let mask = &masks[0][0];
                    // KiCad generates custom spokes at the center of the
                    // whole copper extent, independent of its anchor.
                    let custom = extension.filter(|_| z.kicad.is_some() && relief.is_none());
                    let p = custom.map_or_else(
                        || c.shape.midpoint(),
                        |ext| {
                            let axis =
                                |f: fn(&P) -> f64| {
                                    let (lo, hi) =
                                        ext.ring.iter().map(f).fold(
                                            (f64::INFINITY, f64::NEG_INFINITY),
                                            |(lo, hi), v| (lo.min(v), hi.max(v)),
                                        );
                                    (lo + hi) * 0.5
                                };
                            P {
                                x: axis(|v| v.x),
                                y: axis(|v| v.y),
                            }
                        },
                    );
                    let (x, y, w) = (
                        p.x,
                        p.y,
                        relief.map_or_else(
                            || local.and_then(|r| r.width).unwrap_or(z.width),
                            |r| r.width,
                        ) as f64
                            / 2.,
                    );
                    let span = mask
                        .iter()
                        .map(|a| (a[0] - x).hypot(a[1] - y))
                        .fold(0., f64::max)
                        + 1.;
                    let angle = relief
                        .map(|r| r.angle)
                        .or(z.thermal_angle)
                        .map(f64::from)
                        .unwrap_or_else(|| angles.get(&c.object_id).copied().unwrap_or_default());
                    let eligible = extension.is_none()
                        && z.kicad_thermals
                        && z.pattern.mode == eda_model::pcb::PourMode::Solid
                        && relief.is_none()
                        && c.drill.is_none()
                        && owners.contains_key(&c.object_id)
                        && matches!(c.shape, Shape::Rect(..))
                        && angle % 90. == 0.;
                    let center = P { x, y };
                    let rays: Vec<_> = if eligible || link || probes.is_some() {
                        let n = relief.map_or(z.spokes, |r| r.spokes);
                        let boundary: Vec<_> = mask.iter().map(|&[x, y]| P { x, y }).collect();
                        // Extend each ray just past the convex relief envelope.
                        (0..n)
                            .map(|i| {
                                let (sin, cos) = (angle + 360. * f64::from(i) / f64::from(n))
                                    .to_radians()
                                    .sin_cos();
                                let point = |d: f64| P {
                                    x: x + cos * d,
                                    y: y + sin * d,
                                };
                                let (mut lo, mut hi) = (0., span);
                                for _ in 0..32 {
                                    let mid = (lo + hi) * 0.5;
                                    if geometry::inside_polygon(point(mid), &boundary) {
                                        lo = mid
                                    } else {
                                        hi = mid
                                    }
                                }
                                point(hi + 1.)
                            })
                            .collect()
                    } else {
                        vec![]
                    };
                    if eligible && let Shape::Rect(lo, hi) = c.shape {
                        smt.add(mask.clone(), center, &rays, w, lo, hi);
                    }
                    if let Some(checks) = probes.as_deref_mut()
                        && candidate(center)
                    {
                        checks.push(Probe {
                            polygon: z.id,
                            object: c.object_id,
                            center: c.shape.center(),
                            land: link.then(|| lands.last().unwrap().metal.clone()),
                            rays: rays
                                .iter()
                                .copied()
                                .map(|end| {
                                    (
                                        thermal::land_contact(
                                            c.shape,
                                            custom.map(|ext| ext.ring.as_slice()),
                                            center,
                                            end,
                                        ),
                                        end,
                                    )
                                })
                                .collect(),
                        });
                    }
                    if link {
                        lands.last_mut().unwrap().relief = Some(links::Relief {
                            mask: masks,
                            tips: rays,
                            width: (2. * w) as i64,
                        });
                        continue;
                    }
                    if eligible {
                        continue;
                    }
                    let mut bars = vec![spoke(x, y, span, w, angle)];
                    if relief.map_or(z.spokes, |r| r.spokes) == 4 {
                        bars.push(spoke(x, y, span, w, angle + 90.));
                    }
                    cuts.extend(masks.overlay(&bars, Difference, FillRule::NonZero));
                }
            }
        }
        body = smt.clip(body.overlay(&cuts, Difference, FillRule::NonZero));
        if !lands.is_empty() {
            let minimum = phys::resolve(s, net, bit, &rules).sizes[0][0].unwrap();
            body = links::join(z, body, &board, &cuts, &lands, minimum);
        }
        if solid && z.neck > 0 && !body.is_empty() {
            let mut opened = neck_opening(&body, z);
            // The floating-point offset can create pinholes smaller than a
            // native unit. Remove these numerical residues *before* clipping
            // back to the source so all explicit voids and cuts still apply.
            for shape in &mut opened {
                let mut outer = true;
                shape.retain(|ring| {
                    let keep = outer
                        || (0..2).any(|axis| {
                            let (min, max) = ring
                                .iter()
                                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                                    (a.min(p[axis]), b.max(p[axis]))
                                });
                            max - min >= 1.
                        });
                    outer = false;
                    keep
                });
            }
            body = opened.overlay(&body, Intersect, FillRule::NonZero);
        }
        if windows {
            body = hatch::windows(z, body);
        }
        let thermal = std::sync::Arc::new(thermal_ids);
        for contours in body {
            if sweep
                && rejected
                    .get(&z.id)
                    .is_some_and(|removed| removed.contains(&contours))
            {
                continue;
            }
            if z.kicad.is_none()
                && z.same_net.is_some()
                && contours.iter().map(area).sum::<f64>().abs() < z.min_area as f64
            {
                continue;
            }
            let outline: Vec<Vec<_>> = contours
                .iter()
                .map(|r| r.iter().map(|&[x, y]| P { x, y }).collect())
                .collect();
            let touches_fill = contact_test(&outline);
            let mut contacts: HashSet<_> = all
                .iter()
                .filter(|c| c.net_id == Some(net) && c.layers & bit != 0 && touches_fill(c.shape))
                .map(|c| c.object_id)
                .collect();
            for item in pcb
                .board
                .fixed_copper
                .iter()
                .filter(|f| f.net_id == Some(net) && f.bit() == bit)
            {
                if crate::fixed_copper::meets(&crate::fixed_copper::outline(item), &outline) {
                    contacts.insert(item.id);
                }
            }
            for r in &extensions {
                if r.bit == bit
                    && all
                        .iter()
                        .any(|c| c.object_id == r.pad && c.net_id == Some(net))
                    && crate::fixed_copper::meets(&r.ring, &outline)
                {
                    contacts.insert(r.pad);
                }
            }
            for land in &lands {
                if contacts.contains(&land.id) && !links::overlaps(&land.metal, &contours) {
                    contacts.remove(&land.id);
                }
            }
            // A higher-priority polygon can supply a return path through a shared edge.
            // Propagate the union of its terminals when the two fills form one area.
            let adjacent: Vec<_> = result
                .iter()
                .enumerate()
                .filter(|(_, other)| {
                    other.net == net
                        && other.bit == bit
                        && other.polygon != z.id
                        && other
                            .contours
                            .overlay(&contours, Union, FillRule::NonZero)
                            .len()
                            == 1
                })
                .map(|(i, _)| i)
                .collect();
            for &i in &adjacent {
                contacts.extend(&result[i].contacts);
            }
            for &i in &adjacent {
                result[i].contacts.clone_from(&contacts);
            }
            if z.same_net.is_none()
                && contacts.is_empty()
                && (z.remove_dead
                    || contours.iter().map(area).sum::<f64>().abs() < z.min_area as f64)
            {
                continue;
            }
            let mut coords = Vec::new();
            let mut holes = Vec::new();
            for r in &contours {
                if !coords.is_empty() {
                    holes.push(coords.len() / 2);
                }
                coords.extend(r.iter().flatten().copied());
            }
            let triangles = earcutr::earcut(&coords, &holes, 2).unwrap_or_default();
            let index = result.len();
            for &other in &adjacent {
                adjacency[other].push(index);
            }
            adjacency.push(adjacent);
            result.push(Island {
                polygon: z.id,
                bit,
                net,
                contours,
                contacts,
                thermal: thermal.clone(),
                triangles,
            });
        }
    }
    // Complete the component after legacy per-pour retention decisions.
    // An earlier island may gain its only contact through several neighbors.
    let mut seen = vec![false; result.len()];
    for start in 0..result.len() {
        if seen[start] || adjacency[start].is_empty() {
            continue;
        }
        let mut pending = vec![start];
        let mut group = vec![];
        let mut contacts = HashSet::new();
        while let Some(index) = pending.pop() {
            if std::mem::replace(&mut seen[index], true) {
                continue;
            }
            pending.extend(&adjacency[index]);
            contacts.extend(&result[index].contacts);
            group.push(index);
        }
        for index in group {
            result[index].contacts.clone_from(&contacts);
        }
    }
    // Build connectivity from all surviving areas, including the opposite
    // foil. Calling fill() here would recurse into this same computation.
    let mut paths = std::collections::HashMap::new();
    for z in zones {
        let Zone::Pour(net) = z.zone else { continue };
        if z.same_net.is_none() || !(z.remove_dead || z.kicad.is_some() && z.min_area > 0) {
            continue;
        }
        let connected = paths.entry(net).or_insert_with(|| {
            let members: Vec<_> = all.iter().filter(|c| c.net_id == Some(net)).collect();
            reachable(s, &members, net, &result)
        });
        // KiCad only prunes disconnected fragments when a terminal can
        // reach at least one island on this foil. A wholly floating zone
        // survives, but gains no fictitious terminals.
        if z.kicad.is_some()
            && !result
                .iter()
                .any(|i| i.polygon == z.id && !i.contacts.is_disjoint(connected))
        {
            continue;
        }
        let removed: Areas = result
            .iter()
            .filter(|i| {
                i.polygon == z.id
                    && i.contacts.is_disjoint(connected)
                    && (z.remove_dead
                        || i.contours.iter().map(area).sum::<f64>().abs().round()
                            < z.min_area as f64)
            })
            .map(|i| i.contours.clone())
            .collect();
        if !removed.is_empty() {
            next.insert(z.id, removed);
            if sweep && !final_pass {
                break;
            }
        }
    }
    result
}
fn reachable(
    state: &ProjectState,
    members: &[&Copper],
    net: Id,
    islands: &[Island],
) -> HashSet<Id> {
    let mut ids: HashSet<_> = state.pcb.terminal_pad_ids().collect();
    let groups = geometry::copper_groups(members);
    let mut traces = std::collections::HashMap::<usize, HashSet<Id>>::new();
    for (c, g) in members.iter().zip(groups) {
        traces.entry(g).or_default().insert(c.object_id);
    }
    let mut sets = crate::fixed_copper::contacts_for(state, members, Some(net), islands);
    sets.extend(traces.into_values());
    loop {
        let before = ids.len();
        sets.retain(|set| {
            if set.is_disjoint(&ids) {
                true
            } else {
                ids.extend(set);
                false
            }
        });
        if before == ids.len() {
            return ids;
        }
    }
}
pub fn groups(state: &ProjectState, members: &[&Copper]) -> Vec<usize> {
    let mut groups = geometry::copper_groups(members);
    let Some(net) = members.first().and_then(|c| c.net_id) else {
        return groups;
    };
    if !crate::artwork::has_extensions(state)
        && !state.pcb.board.stack.iter().any(|r| r.plane == Some(net))
        && !state
            .pcb
            .board
            .pours
            .polygons
            .iter()
            .any(|z| !z.shelved && z.zone == Zone::Pour(net))
        && !state
            .pcb
            .board
            .fixed_copper
            .iter()
            .any(|f| f.net_id == Some(net))
    {
        return groups;
    }
    for contacts in crate::fixed_copper::contacts(state, members, Some(net)) {
        let joined: HashSet<_> = members
            .iter()
            .zip(&groups)
            .filter(|(c, _)| contacts.contains(&c.object_id))
            .map(|(_, g)| *g)
            .collect();
        if let Some(&first) = joined.iter().min() {
            for g in &mut groups {
                if joined.contains(g) {
                    *g = first;
                }
            }
        }
    }
    groups
}

pub(crate) struct PourConflict {
    pub polygon: Id,
    pub contact: Option<Id>,
    pub at: Point,
}

/// With zero clearance the subtraction leaves coincident boundaries. An
/// area intersection cannot see a short along such an edge or at a point.
fn check_contacts(
    island: &Island,
    islands: &[Island],
    shapes: &[Copper],
    art: &crate::artwork::Artwork,
    reported: &mut HashSet<(Id, Id)>,
    errors: &mut Vec<PourConflict>,
) {
    let outline = island.outline();
    // Overlay quantization can move a tangent edge slightly off its
    // supporting line. Use half a native unit for the short check only.
    // Connectivity must never gain a contact from this tolerance.
    let contact = |shape| within(shape, &outline, 0.5);
    let mut report = |other: Id, at| {
        if reported.insert((island.polygon, other)) {
            errors.push(PourConflict {
                polygon: island.polygon,
                contact: Some(other),
                at,
            });
        }
    };
    for c in shapes {
        if c.layers & island.bit != 0 && c.net_id != Some(island.net) && contact(c.shape) {
            report(c.object_id, c.shape.center());
        }
    }
    for r in &art.regions {
        if r.legend || r.bit != island.bit || r.net == Some(island.net) || r.points.is_empty() {
            continue;
        }
        let points: Vec<P> = r.points.iter().copied().map(Into::into).collect();
        if (r.filled && geometry::inside_polygon(outline[0][0], &points))
            || r.edges(&points).any(contact)
        {
            report(r.id, r.points[0]);
        }
    }
    for other in islands {
        if other.bit != island.bit || other.net == island.net || other.polygon >= island.polygon {
            continue;
        }
        for ring in other.outline() {
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                if contact(Shape::Capsule(a, b, 0.)) {
                    report(
                        other.polygon,
                        Point::new(a.x.round() as i64, a.y.round() as i64),
                    );
                    break;
                }
            }
        }
    }
}

/// Recheck final regions after neck filtering and priority clipping. Allow one
/// native unit for float overlay quantization at coincident boundaries.
pub(crate) fn clearance_errors(
    s: &ProjectState,
    shapes: &[Copper],
    rules: &eda_model::RuleSettings,
    art: &crate::artwork::Artwork,
) -> Vec<PourConflict> {
    let mut errors = Vec::new();
    let islands = fill(s);
    let mut reported = HashSet::new();
    if rules.copper_clearance <= 1 {
        for island in islands.iter() {
            check_contacts(island, &islands, shapes, art, &mut reported, &mut errors);
        }
    }
    for z in s.pcb.board.pours.polygons.iter().chain(&planes(s)) {
        let Zone::Pour(net) = z.zone else { continue };
        let body: Areas = islands
            .iter()
            .filter(|i| i.polygon == z.id)
            .map(|i| i.contours.clone())
            .collect();
        if body.is_empty() {
            continue;
        }
        let gaps: Area = shapes
            .iter()
            .filter(|c| c.layers & z.bit() != 0 && c.net_id != Some(net))
            .map(|c| {
                use crate::checks::physical;
                let limit = physical::exact_gap(
                    &s.pcb,
                    Some(net),
                    c.net_id,
                    z.bit(),
                    rules.copper_clearance.max(z.clearance).max(c.clearance),
                    || {
                        [
                            crate::checks::physical::POLYGON,
                            crate::checks::physical::kind(&s.pcb, c),
                        ]
                    },
                );
                let slack = if !physical::precise_limit(&s.pcb, limit)
                    || limit.0.nm().is_multiple_of(1000)
                {
                    1.
                } else {
                    0.5 / 2.54
                };
                envelope(
                    geometry::measured_copper(&s.pcb, c),
                    (physical::gap_ticks(&s.pcb, limit) - slack).max(0.),
                )
            })
            .collect();
        if let Some([x, y]) = body
            .overlay(&gaps, Intersect, FillRule::NonZero)
            .first()
            .and_then(|a| a.first())
            .and_then(|r| r.first())
        {
            if rules.copper_clearance > 1 {
                for island in islands.iter().filter(|i| i.polygon == z.id) {
                    check_contacts(island, &islands, shapes, art, &mut reported, &mut errors);
                }
            }
            if !reported.iter().any(|&(id, _)| id == z.id) {
                errors.push(PourConflict {
                    polygon: z.id,
                    contact: None,
                    at: Point::new(*x as i64, *y as i64),
                });
            }
        }
    }
    errors
}

// Fault injection is confined to the unit test. No command can install stale copper.
#[test]
fn stale_pour_catches_foreign_track_and_repour_recovers() {
    use eda_model::{Layer, pcb::Polygon};
    let mut s = crate::fixture::empty_project("Repour");
    let board = &mut s.pcb.board;
    let p = |x: i64, y: i64| Point::new(x * 400000, y * 400000);
    board.outline = vec![p(0, 0), p(20, 0), p(20, 20), p(0, 20)];
    let mut poly = Polygon::new(
        Layer::TopCopper,
        Zone::Pour(Id::new_v4()),
        board.outline.clone(),
    );
    poly.remove_dead = false;
    board.pours.polygons.push(poly);
    let stale = fill(&s);
    assert!(!stale.is_empty());
    s.pcb.tracks.push(eda_model::Track {
        width_nm: None,
        id: Id::new_v4(),
        net_id: Id::new_v4(),
        layer: Layer::TopCopper,
        width: 100000,
        locked: false,
        vertices: vec![p(3, 10), p(17, 10)],
    });
    LAST.with(|slot| {
        *slot.borrow_mut() = Some(Cache {
            pcb: s.pcb.clone(),
            parts: s.footprints.clone(),
            result: stale,
        })
    });
    let count = || {
        crate::checks::drc(&s)
            .iter()
            .filter(|f| f.rule_id == "DRC_POLYGON_CLEARANCE")
            .count()
    };
    assert_eq!(count(), 1);
    invalidate();
    assert_eq!(count(), 0);
}

#[test]
fn filtered_contact_matches_full_outline_with_holes_and_tangencies() {
    let square = |x, y, half| {
        rect(x, y, half, half)
            .into_iter()
            .map(|[x, y]| P { x, y })
            .collect()
    };
    let outline = vec![
        square(0., 0., 40.),
        square(-18., 0., 12.),
        square(18., 0., 12.),
    ];
    let contact = contact_test(&outline);
    for x in -45..=45 {
        for y in [
            -41., -13., -12., -11., -0.75, 0., 11., 11.75, 12., 39.5, 40., 41.,
        ] {
            let p = P { x: f64::from(x), y };
            let q = P {
                x: p.x + 8.,
                y: y + 3.,
            };
            for shape in [
                Shape::Circle(p, 0.),
                Shape::Circle(p, 1.),
                Shape::Capsule(p, q, 2.),
                Shape::Oriented(p, q, 1., 35.),
            ] {
                assert_eq!(contact(shape), touches(shape, &outline));
            }
        }
    }
}

#[cfg(test)]
mod film_net_unit_tests {
    use super::*;
    use crate::fixture;
    use eda_model::pcb::{Polygon, Zone};

    #[test]
    fn film_with_nets_matches_film_and_isolates_nested_moat_island() {
        let mut st = fixture::empty_project("PoursNetMoat");
        st.pcb.components.clear();
        st.pcb.pads.clear();
        let na = Id::from_u128(101);
        let nb = Id::from_u128(102);
        for (id, name) in [(na, "NetA"), (nb, "NetB")] {
            st.pcb.nets.push(eda_model::Net {
                id,
                color: Default::default(),
                member_pad_ids: vec![],
                preserve_loops: false,
                name: name.into(),
            });
        }
        let mm = |x: i64, y: i64| eda_model::Point::new(x * 393701, y * 393701);
        let rect = |a: i64, b: i64, c: i64, d: i64| vec![mm(a, b), mm(c, b), mm(c, d), mm(a, d)];
        st.pcb.board.outline = rect(0, 0, 40, 32);
        st.pcb.board.stack = eda_model::stack::preset(2);
        st.pcb.board.copper_layers = 2;
        let mut q1 = Polygon::new(
            eda_model::Layer::BottomCopper,
            Zone::Pour(na),
            rect(2, 2, 38, 30),
        );
        q1.id = Id::from_u128(201);
        q1.remove_dead = false;
        q1.voids = vec![rect(10, 8, 26, 20)];
        let mut q2 = Polygon::new(
            eda_model::Layer::BottomCopper,
            Zone::Pour(na),
            rect(4, 3, 34, 5),
        );
        q2.id = Id::from_u128(202);
        q2.remove_dead = false;
        let mut q3 = Polygon::new(
            eda_model::Layer::BottomCopper,
            Zone::Pour(nb),
            rect(12, 10, 24, 18),
        );
        q3.id = Id::from_u128(203);
        q3.remove_dead = false;
        st.pcb.board.pours.polygons = vec![q1, q2, q3];
        let bit = eda_model::Layer::BottomCopper.bit();
        let merged = film_with_nets(&st, bit);
        assert!(
            merged.len() >= 2,
            "expected outer plane plus nested island: {}",
            merged.len()
        );
        let via_film = film(&st, bit);
        let contours_only: Areas = merged.iter().map(|(a, _)| a.clone()).collect();
        assert_eq!(
            via_film, contours_only,
            "film must return exact film_with_nets contours"
        );

        let mut saw_pure_na_outer = false;
        let mut saw_pure_nb_island = false;
        for (out_area, nets) in &merged {
            if out_area.len() > 1 {
                assert_eq!(
                    nets.as_slice(),
                    &[na],
                    "outer plane must not include moat NetB"
                );
                saw_pure_na_outer = true;
            } else {
                assert!(
                    nets.len() == 1,
                    "each single-contour island has one net, got {nets:?}"
                );
                if nets[0] == nb {
                    saw_pure_nb_island = true;
                }
            }
        }
        assert!(saw_pure_na_outer && saw_pure_nb_island);

        let mut single = st.clone();
        single.pcb.board.pours.polygons.truncate(1);
        single.pcb.board.pours.polygons[0].voids = vec![];
        let sep = film_with_nets(&single, bit);
        assert!(!sep.is_empty());
        assert!(sep.iter().all(|(_, nets)| nets.as_slice() == [na]));
    }
}
