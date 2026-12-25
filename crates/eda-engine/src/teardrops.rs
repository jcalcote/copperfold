//! Only an unchanged, explicitly generated boundary follows its two hosts.
use crate::{
    EngineError, checks,
    geometry::{self, Copper, Shape},
};
use eda_model::{
    Id, Point, ProjectState, Track,
    pcb::{CopperKind, DropOwner, DropPad, DropSettings, FixedCopper},
};

pub(crate) fn retire(before: &ProjectState, after: &mut ProjectState, changed: &mut Vec<Id>) {
    if after.pcb.board.drops.owners.is_empty() {
        return;
    }
    let old = geometry::lands(before);
    let new = geometry::lands(after);
    let changed_pads: std::collections::HashSet<_> = after
        .pcb
        .board
        .drops
        .owners
        .values()
        .filter(|o| o.pad != DropPad::capture(after, o.land))
        .map(|o| o.land)
        .collect();
    let pcb = &mut after.pcb;
    let board = &mut pcb.board;
    let owners = &mut board.drops.owners;
    owners.retain(|id, o| {
        if !board.fixed_copper.contains(&o.shape)
            || o.shape.id != *id
            || o.shape.locked
            || o.shape.kind != CopperKind::Teardrop
        {
            return false;
        }
        if !before.pcb.board.drops.owns(&o.shape) {
            return true;
        }
        let unchanged = before
            .pcb
            .tracks
            .iter()
            .find(|t| t.id == o.track)
            .is_some_and(|t| {
                pcb.tracks.iter().any(|v| {
                    v.id == o.track
                        && v.net_id == t.net_id
                        && v.width == t.width
                        && v.layer == t.layer
                        && v.vertices == t.vertices
                })
            });
        if o.pad != DropPad::capture(before, o.land)
            || !old.iter().any(|l| {
                l.object_id == o.land
                    && l.net_id == o.shape.net_id
                    && l.layers & o.shape.bit() != 0
                    && Some(&l.anchor()) == o.shape.vertices.first()
            })
        {
            return false;
        }
        let on_layer = |c: &&Copper| c.object_id == o.land && c.layers & o.shape.bit() != 0;
        if !unchanged
            || changed_pads.contains(&o.land)
            || !old.iter().filter(on_layer).eq(new.iter().filter(on_layer))
        {
            board.fixed_copper.retain(|f| f.id != *id);
            changed.push(*id);
            false
        } else {
            true
        }
    });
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
