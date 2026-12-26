//! Only an unchanged, explicitly generated boundary follows its two hosts.
use crate::{
    EngineError, checks,
    geometry::{self, Copper, Shape},
};
use eda_model::{
    Id, Point, ProjectState, Track,
    pcb::{CopperKind, DropOwner, DropPad, DropSettings, FixedCopper},
};

fn runs(t: &Track) -> impl Iterator<Item = (Point, Point)> + '_ {
    t.vertices
        .windows(2)
        .flat_map(|w| [(w[0], w[1]), (w[1], w[0])])
}
/// Find a route leaving the land and passing through the narrow end of
/// the clipped region. A second segment can own the tip after a bend.
/// Center overlap alone would select every branch at a junction.
fn attachment(
    s: &ProjectState,
    lands: &[Copper],
    f: &FixedCopper,
) -> Result<DropOwner, &'static str> {
    let ring = crate::fixed_copper::outline(f);
    let tracks: Vec<_> = s
        .pcb
        .tracks
        .iter()
        .filter(|t| Some(t.net_id) == f.net_id && t.layer == f.layer)
        .collect();
    let mut candidates = std::collections::BTreeMap::new();
    for land in lands.iter().filter(|l| {
        l.net_id == f.net_id
            && l.layers & f.bit() != 0
            && crate::fixed_copper::gap(&ring, l.shape) == 0.
    }) {
        let distance = |p| geometry::separation(land.shape, Shape::Circle(p, 0.));
        let tip = ring
            .iter()
            .max_by(|&&a, &&b| distance(a).total_cmp(&distance(b)))
            .unwrap();
        if distance(*tip) <= 0. {
            continue;
        }
        for &t in &tracks {
            let radius = t.width as f64 / 2.;
            for (a, b) in runs(t) {
                if distance(a.into()) > 0.
                    || crate::fixed_copper::gap(&ring, Shape::Capsule(a.into(), b.into(), radius))
                        > 0.
                {
                    continue;
                }
                let reaches = |a: Point, b: Point, radius: f64| {
                    geometry::separation(
                        Shape::Circle(*tip, 0.),
                        Shape::Capsule(a.into(), b.into(), radius),
                    ) <= 2.
                };
                let mut add = |next: Option<&Track>| {
                    let continuation = next.map(|r| r.id);
                    let routes = std::iter::once(t).chain(next).cloned().collect();
                    candidates.insert(
                        (land.object_id, t.id, continuation),
                        eda_model::pcb::DropAttachment {
                            anchor: land.anchor(),
                            continuation,
                            routes,
                        },
                    );
                };
                if reaches(a, b, radius) {
                    add(None);
                } else if distance(b.into()) > 0.
                    && crate::fixed_copper::gap(&ring, Shape::Circle(b.into(), radius)) == 0.
                {
                    // A segment wholly inside the terminal cannot own
                    // the taper. Start at the exiting segment instead.
                    for &next in &tracks {
                        if next.id != t.id
                            && runs(next)
                                .any(|(q, r)| q == b && reaches(q, r, next.width as f64 / 2.))
                        {
                            add(Some(next));
                        }
                    }
                }
            }
        }
    }
    if candidates.len() > 1 {
        return Err("ambiguous route or terminal");
    }
    let ((land, track, _), attachment) = candidates
        .pop_first()
        .ok_or("missing terminal or route contact")?;
    Ok(DropOwner {
        land,
        track,
        pad: DropPad::capture(s, land),
        shape: f.clone(),
        imported: Some(attachment),
    })
}
pub(crate) fn attach(
    s: &mut ProjectState,
    items: Vec<FixedCopper>,
    notes: &mut std::collections::BTreeSet<String>,
) {
    if items.is_empty() {
        return;
    }
    let lands = geometry::lands(s);
    let mut linked = 0;
    for f in items {
        match attachment(s, &lands, &f) {
            Ok(owner) => {
                s.pcb.board.drops.owners.insert(f.id, owner);
                linked += 1;
            }
            Err(reason) => {
                let p = f.vertices[0];
                let message = format!(
                    "Teardrop {:?} ({:.6}, {:.6}) mm · {reason}. Delete the detached region and regenerate, or refill the source and reimport before output.",
                    f.layer,
                    p.x as f64 * 0.00000254,
                    p.y as f64 * 0.00000254
                );
                notes.insert(message.clone());
                s.pcb.board.drops.unresolved.insert(f.id, message);
            }
        }
        s.pcb.board.fixed_copper.push(f);
    }
    notes.insert(format!(
        "{linked} teardrops attached to routing. {} unresolved.",
        s.pcb.board.drops.unresolved.len()
    ));
}

pub(crate) fn retire(
    before: &ProjectState,
    after: &mut ProjectState,
    changed: &mut Vec<Id>,
) -> Result<(), EngineError> {
    let pcb = &mut after.pcb;
    let board = &mut pcb.board;
    board
        .drops
        .via_settings
        .retain(|id, _| pcb.vias.iter().any(|v| v.id == *id));
    board
        .drops
        .unresolved
        .retain(|id, _| board.fixed_copper.iter().any(|f| f.id == *id));
    if board.drops.owners.is_empty() {
        return Ok(());
    }
    let old = geometry::lands(before);
    let new = geometry::lands(after);
    let mut removals = vec![];
    let pads: std::collections::HashMap<_, _> = after
        .pcb
        .board
        .drops
        .owners
        .values()
        .map(|o| (o.land, DropPad::capture(after, o.land)))
        .collect();
    for (&id, o) in &mut after.pcb.board.drops.owners {
        let Some(item) = after.pcb.board.fixed_copper.iter().find(|f| f.id == id) else {
            removals.push(id);
            continue;
        };
        o.shape.locked = item.locked;
        if o.shape != *item {
            // A deliberate contour edit makes this an authored region.
            removals.push(id);
            continue;
        }
        let Some(original) = before.pcb.board.drops.owners.get(&id) else {
            continue;
        };
        if o.shape.vertices != original.shape.vertices {
            continue;
        }
        let on_layer = |c: &&Copper| c.object_id == o.land && c.layers & item.bit() != 0;
        let track_changed = |track| {
            !before
                .pcb
                .tracks
                .iter()
                .find(|t| t.id == track)
                .is_some_and(|t| after.pcb.tracks.iter().any(|v| t.same_copper(v)))
        };
        if track_changed(o.track)
            || o.imported
                .as_ref()
                .and_then(|v| v.continuation)
                .is_some_and(track_changed)
            || !old.iter().filter(on_layer).eq(new.iter().filter(on_layer))
            || o.pad != pads[&o.land]
        {
            if item.locked || original.shape.locked {
                return Err(EngineError::RouteEdit(format!(
                    "Locked teardrop {id} · unlock the teardrop in Properties before editing its host"
                )));
            }
            after.pcb.board.fixed_copper.retain(|f| f.id != id);
            changed.push(id);
            removals.push(id);
        }
    }
    for id in removals {
        after.pcb.board.drops.owners.remove(&id);
    }
    Ok(())
}

fn outline(
    t: &Track,
    land: &Copper,
    b: Point,
    percent: [u16; 2],
    smd: bool,
    scale: f64,
) -> Option<FixedCopper> {
    let a = land.anchor();
    let (dx, dy) = (b.x as f64 - a.x as f64, b.y as f64 - a.y as f64);
    let length = dx.hypot(dy);
    let (x, y) = (dx / length, dy / length);
    let (low, high) = land.shape.bounds();
    let diagonal = (high.x - low.x).hypot(high.y - low.y);
    let (depth, span) = if a != land.shape.center() {
        // From a displaced drill, shoulders can be different distances
        // from the anchor. Fit the taper to the narrower side.
        let radius = |dx: f64, dy: f64| {
            let (mut lo, mut hi) = (0., diagonal);
            for _ in 0..32 {
                let mid = (lo + hi) / 2.;
                let p = geometry::P {
                    x: a.x as f64 + mid * dx,
                    y: a.y as f64 + mid * dy,
                };
                if geometry::separation(land.shape, Shape::Circle(p, 0.)) == 0. {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            lo
        };
        (radius(x, y), radius(y, -x).min(radius(-y, x)))
    } else {
        match land.shape {
            Shape::Circle(_, r) | Shape::Capsule(_, _, r) => (r, r),
            Shape::Oriented(p, q, ..) | Shape::Rect(p, q) | Shape::RoundedRect(p, q, _) => {
                let (x, y) = if let Shape::Oriented(_, _, _, t) = land.shape {
                    let (s, c) = t.to_radians().sin_cos();
                    (x * c + y * s, y * c - x * s)
                } else {
                    (x, y)
                };
                let (w, h) = ((q.x - p.x).abs() / 2., (q.y - p.y).abs() / 2.);
                (
                    (w / x.abs()).min(h / y.abs()),
                    (w / y.abs()).min(h / x.abs()),
                )
            }
        }
    };
    let half = t.width as f64 / 2.;
    let unit = if smd { 2. * half } else { 2. * span };
    let reach = depth + scale * unit * f64::from(percent[0]) / 100.;
    let base = half + scale * (unit * f64::from(percent[1]) / 200. - half);
    if reach > length || base <= half || base > span {
        return None;
    }
    let point = |u: f64, v: f64| {
        Point::new(
            (a.x as f64 + x * u - y * v).round() as i64,
            (a.y as f64 + y * u + x * v).round() as i64,
        )
    };
    // Locate each shoulder on the actual boundary (including rounded pads).
    let shoulder = |v: f64| {
        let (mut lo, mut hi) = (0., diagonal);
        for _ in 0..32 {
            let mid = (lo + hi) / 2.;
            if geometry::separation(land.shape, Shape::Circle(point(mid, v).into(), 0.)) == 0. {
                lo = mid
            } else {
                hi = mid
            }
        }
        point(lo, v)
    };
    let region = FixedCopper {
        id: Id::new_v4(),
        kind: CopperKind::Teardrop,
        locked: false,
        layer: t.layer,
        net_id: Some(t.net_id),
        vertices: vec![
            a,
            shoulder(-base),
            point(reach, -half),
            point(reach, half),
            shoulder(base),
        ],
    };
    region.valid_geometry().then_some(region)
}

pub(crate) fn apply(
    s: &mut ProjectState,
    ids: Option<&[Id]>,
    remove: bool,
    settings: DropSettings,
    rows: &mut Vec<String>,
) -> Result<Vec<Id>, EngineError> {
    if !s.valid_drop_hosts()
        || ids.is_some_and(<[Id]>::is_empty)
        || settings
            .round_percent
            .into_iter()
            .chain(settings.smd_percent)
            .any(|v| v == 0 || v > 1000)
    {
        return Err(EngineError::InvalidGeometry);
    }
    let lands = geometry::lands(s);
    let mut changed = Vec::new();
    let tracks = s.pcb.tracks.clone();
    let mut pending = Vec::new();
    let mut occupied = std::collections::HashSet::new();
    for (&id, o) in &s.pcb.board.drops.owners {
        if o.imported.is_none() && !o.shape.locked {
            continue;
        }
        occupied.insert((o.land, o.track));
        let more = o.imported.as_ref().and_then(|a| a.continuation);
        if ids.is_some_and(|scope| {
            !scope.contains(&o.track)
                && !scope.contains(&o.land)
                && !scope.contains(&id)
                && !more.is_some_and(|n| scope.contains(&n))
        }) {
            continue;
        }
        let enabled = match &o.pad {
            Some(p) if p.drill == 0 => settings.smd,
            Some(_) => settings.through,
            None => settings.vias,
        };
        if !enabled {
            continue;
        }
        let result = if o.shape.locked {
            "locked teardrop · unlock in Properties"
        } else if s
            .pcb
            .tracks
            .iter()
            .any(|t| (t.id == o.track || Some(t.id) == more) && t.locked)
        {
            "locked track"
        } else if remove {
            changed.push(id);
            "removed"
        } else {
            "imported contour unchanged · remove before resizing"
        };
        rows.push(format!("{:?} · {id} · {result}", o.shape.layer));
    }
    for id in &changed {
        s.pcb.board.drops.owners.remove(id);
        s.pcb.board.fixed_copper.retain(|f| f.id != *id);
    }
    rows.extend(s.pcb.board.drops.unresolved.values().cloned());
    for t in &tracks {
        let n = t.vertices.len();
        for (a, b) in [
            (t.vertices[0], t.vertices[1]),
            (t.vertices[n - 1], t.vertices[n - 2]),
        ] {
            let Some(land) = lands.iter().rev().find(|l| {
                l.net_id == Some(t.net_id) && l.anchor() == a && l.layers & t.layer.bit() != 0
            }) else {
                continue;
            };
            if occupied.contains(&(land.object_id, t.id)) {
                continue;
            }
            if ids.is_some_and(|v| !v.contains(&t.id) && !v.contains(&land.object_id)) {
                continue;
            }
            let via =
                s.pcb.vias.iter().any(|v| v.id == land.object_id)
                    || s.pcb.board.primitives.iter().any(|p| {
                        p.id == land.object_id && p.kind == eda_model::primitive::Kind::Via
                    });
            let smd = !via && land.drill.is_none() && land.layers.count_ones() == 1;
            if !(if via {
                settings.vias
            } else if smd {
                settings.smd
            } else {
                settings.through
            }) {
                continue;
            }
            let loc = format!(
                "{:?} ({:.3}, {:.3}) mm",
                t.layer,
                a.x as f64 * 0.00000254,
                a.y as f64 * 0.00000254
            );
            if t.locked {
                rows.push(format!("{loc} · locked track"));
                continue;
            }
            let board = &mut s.pcb.board;
            let existing = board.fixed_copper.iter().position(|f| {
                board.drops.owns(f)
                    && board
                        .drops
                        .owners
                        .get(&f.id)
                        .is_some_and(|o| o.land == land.object_id && o.track == t.id)
            });
            if remove {
                if let Some(i) = existing {
                    let id = board.fixed_copper.remove(i).id;
                    board.drops.owners.remove(&id);
                    changed.push(id);
                    rows.push(format!("{loc} · removed"));
                } else {
                    rows.push(format!("{loc} · no generated drop"))
                }
                continue;
            }
            let sizes = if smd {
                settings.smd_percent
            } else {
                settings.round_percent
            };
            let id = existing.map_or_else(Id::new_v4, |i| board.fixed_copper[i].id);
            pending.push((t, land, b, sizes, smd, loc, id));
        }
    }
    // Validate the board once per adjustment pass, regardless of scope size.
    for step in 0..if settings.adjust { 10 } else { 1 } {
        if pending.is_empty() {
            break;
        }
        let mut trial = s.clone();
        let mut proposed = std::collections::HashMap::new();
        for &(t, land, b, sizes, smd, _, id) in &pending {
            let Some(mut shape) = outline(t, land, b, sizes, smd, 1. - f64::from(step) / 10.)
            else {
                continue;
            };
            shape.id = id;
            let owner = DropOwner {
                imported: None,
                track: t.id,
                land: land.object_id,
                pad: DropPad::capture(s, land.object_id),
                shape,
            };
            let board = &mut trial.pcb.board;
            if let Some(old) = board.fixed_copper.iter_mut().find(|f| f.id == id) {
                *old = owner.shape.clone()
            } else {
                board.fixed_copper.push(owner.shape.clone())
            }
            board.drops.owners.insert(id, owner.clone());
            proposed.insert(id, owner);
        }
        if proposed.is_empty() {
            continue;
        }
        for f in checks::drc(&trial) {
            if f.severity != eda_model::Severity::Warning && f.rule_id != "DRC_UNROUTED" {
                for id in f.object_ids {
                    proposed.remove(&id);
                }
            }
        }
        pending.retain(|(_, _, _, _, _, loc, id)| {
            let Some(owner) = proposed.remove(id) else {
                return true;
            };
            let board = &mut s.pcb.board;
            if let Some(old) = board.fixed_copper.iter_mut().find(|f| f.id == *id) {
                if *old == owner.shape {
                    rows.push(format!("{loc} · unchanged"));
                    return false;
                }
                *old = owner.shape.clone()
            } else {
                board.fixed_copper.push(owner.shape.clone())
            }
            changed.push(*id);
            board.drops.owners.insert(*id, owner);
            let result = if step == 0 {
                "added"
            } else {
                "added · adjusted to fit"
            };
            rows.push(format!("{loc} · {result}"));
            false
        });
    }
    for (_, _, _, _, _, loc, _) in pending {
        rows.push(format!("{loc} · blocked by clearance or insufficient room"))
    }
    if settings != s.pcb.board.drops.settings {
        s.pcb.board.drops.settings = settings;
        changed.push(s.pcb.board.id);
    }
    if rows.is_empty() {
        rows.push("No eligible centered track ends in scope".into());
    }
    Ok(changed)
}
