//! Reversible operations on authored polygons and materialized via fields.
use super::*;
use crate::{
    EngineError,
    checks::{self, physical, via},
};
use eda_model::{Via, pcb::Polygon, stack::native_um};
use serde::{Deserialize, Serialize};
type Result<T> = std::result::Result<T, EngineError>;
fn fail(msg: &'static str) -> EngineError {
    EngineError::Signal(msg.into())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    RemoveIsland {
        polygon: Id,
        index: usize,
    },
    Combine {
        base: Id,
        other: Id,
    },
    Subtract {
        base: Id,
        other: Id,
    },
    Order {
        polygon: Id,
        raise: bool,
    },
    Shelve {
        polygons: Vec<Id>,
        shelved: bool,
    },
    Stitch {
        polygon: Id,
        #[serde(default)]
        island: Option<usize>,
        #[serde(default)]
        area: Vec<Point>,
        pitch_um: u32,
        #[serde(default)]
        stagger: bool,
    },
    Shield {
        signal: Id,
        net: Id,
        pitch_um: u32,
        offset_um: u32,
        #[serde(default)]
        paired: bool,
    },
}
#[derive(Debug, Serialize)]
pub struct Status {
    pub polygon: Id,
    pub index: usize,
    pub net: Id,
    pub layer: String,
    pub area_mm2: f64,
    pub contacts: usize,
    pub pad_connected: bool,
    pub plane: bool,
}
pub fn report(s: &ProjectState) -> Vec<Status> {
    let islands = fill(s);
    let shapes = geometry::copper(s);
    let pads: HashSet<_> = s
        .pcb
        .pads
        .iter()
        .map(|p| p.id)
        .chain(
            s.pcb
                .board
                .primitives
                .iter()
                .filter(|p| p.kind == eda_model::primitive::Kind::Pad)
                .map(|p| p.id),
        )
        .collect();
    let mut connected = HashSet::new();
    for n in islands.iter().map(|i| i.net).collect::<HashSet<_>>() {
        let members: Vec<_> = shapes.iter().filter(|a| a.net_id == Some(n)).collect();
        let ids = groups(s, &members);
        let good: HashSet<_> = members
            .iter()
            .zip(&ids)
            .filter(|(a, _)| pads.contains(&a.object_id))
            .map(|(_, id)| *id)
            .collect();
        connected.extend(
            members
                .iter()
                .zip(ids)
                .filter(|(_, id)| good.contains(id))
                .map(|(a, _)| a.object_id),
        );
    }
    islands
        .iter()
        .enumerate()
        .map(|(index, i)| Status {
            polygon: i.polygon,
            index,
            net: i.net,
            layer: s
                .pcb
                .board
                .layers()
                .iter()
                .find(|l| l.bit() == i.bit)
                .map(|l| l.key())
                .unwrap_or_default(),
            area_mm2: i.contours.iter().map(area).sum::<f64>().abs() * 0.00000254f64.powi(2),
            contacts: i.contacts.len(),
            pad_connected: !i.contacts.is_disjoint(&connected),
            plane: !s.pcb.board.pours.polygons.iter().any(|z| z.id == i.polygon),
        })
        .collect()
}
fn region(z: &Polygon) -> Areas {
    let mut paths = vec![vec![ring(&z.outline)]];
    for h in &z.voids {
        paths = paths.overlay(&ring(h), Difference, FillRule::NonZero);
    }
    paths
}
fn boolean(s: &mut ProjectState, base: Id, other: Id, combine: bool) -> Result<Vec<Id>> {
    let zones = &mut s.pcb.board.pours.polygons;
    let get = |id| {
        zones
            .iter()
            .find(|z| z.id == id)
            .cloned()
            .ok_or(fail("Select two existing pours"))
    };
    let mut a = get(base)?;
    let b = get(other)?;
    if base == other
        || a.layer != b.layer
        || !matches!(a.zone, Zone::Pour(_))
        || !matches!(b.zone, Zone::Pour(_))
        || a.shelved
        || b.shelved
        || combine && a.zone != b.zone
    {
        return Err(fail(
            "Choose distinct active pours on one layer. Combining requires the same net",
        ));
    }
    let first = region(&a);
    let second = region(&b);
    if first
        .overlay(&second, Intersect, FillRule::NonZero)
        .is_empty()
        && !combine
    {
        return Err(fail("The cutting polygon does not overlap the base"));
    }
    let result = first.overlay(
        &second,
        if combine { Union } else { Difference },
        FillRule::NonZero,
    );
    if result.is_empty() || combine && result.len() != 1 {
        return Err(fail(
            "Combination needs touching pours. Subtraction must leave copper",
        ));
    }
    let convert = |r: &Ring| -> Result<Vec<Point>> {
        let pts: Vec<_> = r
            .iter()
            .map(|p| Point::new(p[0].round() as i64, p[1].round() as i64))
            .collect();
        if !crate::board_shape::valid_outline(&pts) {
            return Err(fail(
                "Intersection cannot be represented on the native grid",
            ));
        }
        Ok(pts)
    };
    let mut ids = vec![base];
    let mut parts = vec![];
    for (i, shape) in result.iter().enumerate() {
        if i > 0 {
            a.id = Id::new_v4();
            ids.push(a.id)
        }
        a.outline = convert(&shape[0])?;
        a.voids = shape[1..].iter().map(convert).collect::<Result<_>>()?;
        parts.push(a.clone())
    }
    if combine {
        zones.retain(|z| z.id != other);
        ids.push(other)
    }
    let k = zones.iter().position(|z| z.id == base).unwrap();
    zones.splice(k..=k, parts);
    if !s.pcb.board.pours.valid(&s.pcb.nets) {
        return Err(fail("Review merged size or hatch settings"));
    }
    Ok(ids)
}
fn reorder(zones: &mut [Polygon], id: Id, raise: bool) -> Result<Vec<Id>> {
    let mut order: Vec<_> = zones
        .iter()
        .enumerate()
        .filter(|(_, z)| matches!(z.zone, Zone::Pour(_)))
        .map(|(i, _)| i)
        .collect();
    order.sort_by_key(|&i| std::cmp::Reverse(zones[i].priority));
    let at = order
        .iter()
        .position(|&i| zones[i].id == id)
        .ok_or(fail("Choose a pour"))?;
    let other = if raise {
        at.checked_sub(1)
    } else {
        Some(at + 1)
    }
    .filter(|i| *i < order.len())
    .ok_or(fail("Already at end of pour order"))?;
    order.swap(at, other);
    for (rank, &i) in order.iter().rev().enumerate() {
        zones[i].priority = rank as i32
    }
    Ok(order.iter().map(|&i| zones[i].id).collect())
}
const LIMIT: usize = 16384;
fn grid(outline: &[Vec<P>], pitch: i64, stagger: bool) -> Result<Vec<Point>> {
    let first = &outline[0];
    let bounds = |f: fn(&P) -> f64| {
        first
            .iter()
            .map(f)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
                (a.min(x), b.max(x))
            })
    };
    let (x, right) = bounds(|p| p.x);
    let (y, top) = bounds(|p| p.y);
    let cols = ((right - x) / pitch as f64).ceil() as usize;
    let rows = ((top - y) / pitch as f64).ceil() as usize;
    if rows.saturating_mul(cols) > LIMIT {
        return Err(fail("Increase pitch or choose a smaller polygon"));
    }
    let mut pts = vec![];
    for j in 0..rows {
        for i in 0..cols {
            pts.push(Point::new(
                x.round() as i64
                    + i as i64 * pitch
                    + if stagger && j % 2 == 1 {
                        pitch
                    } else {
                        pitch / 2
                    },
                y.round() as i64 + j as i64 * pitch + pitch / 2,
            ))
        }
    }
    Ok(pts)
}
fn fences(
    s: &ProjectState,
    signal: Id,
    net: Id,
    pitch: i64,
    offset: i64,
    paired: bool,
) -> Result<Vec<Point>> {
    let nets = if paired {
        s.pcb
            .board
            .signals
            .pairs
            .iter()
            .find(|d| d.nets().contains(&signal))
            .ok_or(fail("Choose a differential pair member"))?
            .nets()
            .to_vec()
    } else {
        vec![signal]
    };
    if nets.contains(&net)
        || offset == 0
        || s.pcb
            .board
            .primitives
            .iter()
            .any(|a| a.routed && a.net_id.is_some_and(|n| nets.contains(&n)))
    {
        return Err(fail(
            "Use distinct shield and routed nets, positive offset and straight track segments",
        ));
    }
    let runs: Vec<_> = s
        .pcb
        .tracks
        .iter()
        .filter(|t| nets.contains(&t.net_id))
        .collect();
    if nets.iter().any(|n| !runs.iter().any(|t| t.net_id == *n)) {
        return Err(fail("Route each selected signal first"));
    }
    let mut pts = vec![];
    for t in &runs {
        for w in t.vertices.windows(2) {
            let a = P::from(w[0]);
            let b = P::from(w[1]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len = dx.hypot(dy);
            if len == 0. {
                continue;
            }
            let count = (len / pitch as f64).ceil() as usize;
            if pts.len() + 2 * (count + 1) > LIMIT {
                return Err(fail("Increase shielding pitch"));
            }
            for j in 0..=count {
                let f = j as f64 / count as f64;
                let center = P {
                    x: a.x + f * dx,
                    y: a.y + f * dy,
                };
                for sign in [-1., 1.] {
                    let at = P {
                        x: center.x - sign * dy * offset as f64 / len,
                        y: center.y + sign * dx * offset as f64 / len,
                    };
                    // Reject the inside row when the offset points toward the mate.
                    if paired
                        && runs
                            .iter()
                            .filter(|o| o.net_id != t.net_id && o.layer == t.layer)
                            .any(|o| {
                                o.vertices.windows(2).any(|v| {
                                    let seg = Shape::Capsule(v[0].into(), v[1].into(), 0.);
                                    let d = geometry::separation(seg, Shape::Circle(center, 0.));
                                    d < 2. * offset as f64
                                        && geometry::separation(seg, Shape::Circle(at, 0.)).powi(2)
                                            < d * d + (offset as f64).powi(2) - 2. * offset as f64
                                })
                            })
                    {
                        continue;
                    }
                    pts.push(Point::new(at.x.round() as i64, at.y.round() as i64))
                }
            }
        }
    }
    Ok(pts)
}
#[derive(Default, Serialize)]
pub struct Summary {
    pub clearance_conflicts: Vec<(Id, Point)>,
    pub candidates: usize,
    pub skipped: usize,
    pub ids: Vec<Id>,
}
fn contained(shape: Shape, outline: &[Vec<P>]) -> bool {
    let (inside, gap) = geometry::board_distance(shape, &outline[0]);
    inside
        && gap > 0.
        && outline[1..].iter().all(|r| {
            let (inside, gap) = geometry::board_distance(shape, r);
            !inside && gap > 0.
        })
}
// Check one contour first. Adjacent same-net zones can together span a trace.
pub(crate) fn covers(s: &ProjectState, bit: u64, net: Id, shape: Shape) -> bool {
    let copper = fill(s);
    let mut areas = Areas::new();
    for i in copper.iter().filter(|i| i.bit == bit && i.net == net) {
        if contained(shape, &i.outline()) {
            return true;
        }
        areas.push(i.contours.clone());
    }
    if areas.len() < 2 {
        return false;
    }
    let first = areas.pop().unwrap();
    first
        .overlay(&areas, Union, FillRule::NonZero)
        .iter()
        .any(|island| {
            let outline: Vec<Vec<_>> = island
                .iter()
                .map(|r| r.iter().map(|&[x, y]| P { x, y }).collect())
                .collect();
            contained(shape, &outline)
        })
}
fn generate(s: &mut ProjectState, action: &Action) -> Result<Summary> {
    let before = s.clone();
    let b = &s.pcb.board;
    let copper = fill(s);
    let mut boundary = None;
    let (net, points, source, required) = match *action {
        Action::Stitch {
            polygon,
            island,
            ref area,
            pitch_um,
            stagger,
        } if pitch_um > 0 => {
            if !area.is_empty()
                && (area.len() > 512
                    || area.iter().any(|p| {
                        p.x.unsigned_abs() >= 10_000_000_000 || p.y.unsigned_abs() >= 10_000_000_000
                    })
                    || !crate::board_shape::valid_outline(area))
            {
                return Err(fail("Draw a simple stitching area with 3 to 512 corners"));
            }
            let mut points = vec![];
            let mut net = None;
            for (index, i) in copper
                .iter()
                .enumerate()
                .filter(|(j, i)| i.polygon == polygon && island.is_none_or(|k| k == *j))
            {
                net = Some(i.net);
                if !area.is_empty() {
                    let region = vec![area.iter().copied().map(P::from).collect::<Vec<_>>()];
                    points.extend(
                        grid(&region, native_um(pitch_um), stagger)?
                            .into_iter()
                            .map(|p| (p, island)),
                    );
                    boundary = Some(region);
                    break;
                }
                for pt in grid(&i.outline(), native_um(pitch_um), stagger)? {
                    if points.len() >= LIMIT {
                        return Err(fail("Too many grid points"));
                    }
                    points.push((pt, Some(index)))
                }
            }
            (
                net.ok_or(fail(
                    "No retained copper. Restore the pour or retain islands first",
                ))?,
                points,
                Some(polygon),
                2,
            )
        }
        Action::Shield {
            signal,
            net,
            pitch_um,
            offset_um,
            paired,
        } if pitch_um > 0 => (
            net,
            fences(
                s,
                signal,
                net,
                native_um(pitch_um),
                native_um(offset_um),
                paired,
            )?
            .into_iter()
            .map(|p| (p, None))
            .collect(),
            None,
            1,
        ),
        _ => return Err(fail("Choose a positive pitch")),
    };
    let rules = physical::settings(s, net, b.mask());
    let (diameter, drill) = via::size(&rules, rules.default_track_width, via::SizeMode::Preferred)?;
    let outlines: Vec<_> = copper.iter().map(Island::outline).collect();
    let shapes = geometry::copper(s);
    let mut ids = vec![];
    let candidates = points.len();
    let spacing = diameter.max(drill + rules.hole_clearance.unwrap_or(0));
    let tented = b.via_tenting;
    for (pt, index) in points {
        let circle = Shape::Circle(pt.into(), diameter as f64 / 2.);
        if boundary.as_ref().is_some_and(|a| {
            !contained(circle, a)
                || !copper
                    .iter()
                    .zip(&outlines)
                    .any(|(i, o)| Some(i.polygon) == source && contained(circle, o))
        }) {
            continue;
        }
        if index.is_some_and(|j| !contained(circle, &outlines[j])) {
            continue;
        }
        let mut layers = 0u64;
        for (i, outline) in copper.iter().zip(&outlines) {
            if i.net == net && contained(circle, outline) {
                layers |= i.bit
            }
        }
        if layers.count_ones() < required {
            continue;
        }
        if shapes.iter().any(|c| {
            geometry::separation(c.shape, circle)
                <= if c.net_id == Some(net) {
                    0.
                } else {
                    physical::object_gap(
                        &s.pcb,
                        Some(net),
                        c.net_id,
                        c.layers,
                        rules.copper_clearance,
                        || [physical::VIA, physical::kind(&s.pcb, c)],
                    )
                    .0
                    .max(c.clearance) as f64
                }
        }) {
            continue;
        }
        if s.pcb.vias.iter().any(|v| {
            ((v.position.x - pt.x) as f64).hypot((v.position.y - pt.y) as f64) < spacing as f64
        }) {
            continue;
        }
        if ids.len() >= 1024 {
            return Err(fail("More than 1024 vias. Increase pitch"));
        }
        let id = Id::new_v4();
        s.pcb.vias.push(Via {
            micro: None,
            id,
            position: pt,
            diameter,
            drill,
            net_id: net,
            layer_mask: 3,
            tented,
            locked: false,
            testpoints: [false; 4],
        });
        ids.push(id);
    }
    if ids.is_empty() {
        return Err(fail(
            "No sites with retained copper and space. Stitching requires two layers and shielding requires one",
        ));
    }
    crate::route_nodes::validate(&before, s, &ids)?;
    physical::guard(s, &ids)?;
    let after = fill(s);
    for id in &ids {
        let mut layers = 0u64;
        let mut anchored = source.is_none();
        for i in after
            .iter()
            .filter(|i| i.net == net && i.contacts.contains(id))
        {
            layers |= i.bit;
            anchored |= source == Some(i.polygon);
        }
        if !anchored || layers.count_ones() < required {
            return Err(fail(
                "Repour lost a via connection. Check via connection style",
            ));
        }
    }
    let changed: HashSet<_> = ids.iter().copied().collect();
    if let Some(f) = checks::drc(s).into_iter().find(|f| {
        f.object_ids.iter().any(|i| changed.contains(i))
            && !matches!(f.rule_id.as_str(), "DRC_UNROUTED" | "DRC_HIGH_SPEED")
    }) {
        return Err(EngineError::Signal(f.explanation));
    }
    Ok(Summary {
        candidates,
        skipped: candidates - ids.len(),
        ids,
        ..Default::default()
    })
}
fn run(s: &mut ProjectState, action: &Action) -> Result<Summary> {
    let ids = match action {
        Action::RemoveIsland { polygon, index } => {
            let islands = fill(s);
            let i = islands
                .get(*index)
                .filter(|i| i.polygon == *polygon && i.contacts.is_empty() && i.contours.len() == 1)
                .ok_or(fail(
                    "Select an isolated island without contacts or internal holes",
                ))?;
            let layer = s
                .pcb
                .board
                .layers()
                .into_iter()
                .find(|l| l.bit() == i.bit)
                .ok_or(fail("Missing layer"))?;
            // Round outwards by two native units so a rounded cut leaves no sliver.
            let expanded = offset(&vec![i.contours.clone()], 2.);
            if expanded.len() != 1
                || islands.iter().enumerate().any(|(k, other)| {
                    k != *index
                        && other.bit == i.bit
                        && !expanded
                            .overlay(&other.contours, Intersect, FillRule::NonZero)
                            .is_empty()
                })
            {
                return Err(fail(
                    "Cannot isolate this contour without cutting nearby copper",
                ));
            }
            let mut points: Vec<_> = expanded.first().ok_or(fail("Empty island"))?[0]
                .iter()
                .map(|p| Point::new(p[0].round() as i64, p[1].round() as i64))
                .collect();
            points.dedup();
            if points.first() == points.last() {
                points.pop();
            }
            if !crate::board_shape::valid_outline(&points) {
                return Err(fail("Island boundary is below grid resolution"));
            }
            let mut z = Polygon::new(layer, Zone::Cutout, points);
            z.name = "Island cutout".into();
            let id = z.id;
            s.pcb.board.pours.polygons.push(z);
            if !s.pcb.board.pours.valid(&s.pcb.nets) {
                return Err(fail("Cannot represent island cutout"));
            }
            vec![id]
        }
        Action::Combine { base, other } | Action::Subtract { base, other } => {
            boolean(s, *base, *other, matches!(action, Action::Combine { .. }))?
        }
        Action::Order { polygon, raise } => {
            reorder(&mut s.pcb.board.pours.polygons, *polygon, *raise)?
        }
        Action::Shelve { polygons, shelved } => {
            if polygons.is_empty() {
                return Err(fail("Select polygons"));
            }
            for id in polygons {
                let z = s
                    .pcb
                    .board
                    .pours
                    .polygons
                    .iter_mut()
                    .find(|p| p.id == *id)
                    .ok_or(fail("Unknown polygon"))?;
                z.shelved = *shelved;
            }
            polygons.clone()
        }
        _ => return generate(s, action),
    };
    Ok(Summary {
        ids,
        ..Default::default()
    })
}
pub fn preview(s: &ProjectState, action: &Action) -> Result<(ProjectState, Summary)> {
    let mut next = s.clone();
    let mut summary = run(&mut next, action)?;
    summary.clearance_conflicts = clearance_errors(
        &next,
        &geometry::copper(&next),
        &checks::constraints(&next),
        &crate::artwork::placed(&next),
    )
    .into_iter()
    .map(|f| (f.polygon, f.at))
    .collect();
    Ok((next, summary))
}
pub(crate) fn apply(s: &mut ProjectState, action: &Action) -> Result<Vec<Id>> {
    Ok(run(s, action)?.ids)
}
