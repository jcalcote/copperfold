//! A bank of constant-spacing 45 degree accordions cut into existing straight runs.
use super::*;
use crate::{
    checks,
    geometry::{self, Shape},
};
use eda_model::{Point, stack::native_um};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tune {
    pub track: Id,
    pub segment: usize,
    pub added_um: u32,
    pub lobes: u32,
    pub flat_um: u32,
    #[serde(default)]
    pub reverse: bool,
    #[serde(default)]
    pub paired: bool,
    #[serde(default)]
    pub offset_um: i32,
}
#[derive(Clone, Debug, Serialize)]
pub struct Target {
    pub path: String,
    pub length_mm: f64,
    pub target_mm: f64,
    pub added_um: u32,
}
pub fn tuning_targets(s: &ProjectState, track: Id) -> Vec<Target> {
    let rows = timing::reports(s);
    let mut targets = vec![];
    for (r, p) in rows.iter().zip(&s.pcb.board.timing.paths) {
        let Some(length) = r.signal_mm else { continue };
        if !r.objects.contains(&track) {
            continue;
        }
        let mut goal = p.min_um.unwrap_or_default() as f64 / 1000.;
        if !p.group.is_empty()
            && s.pcb
                .board
                .timing
                .paths
                .iter()
                .any(|q| p.group == q.group && q.skew_um.is_some())
        {
            for other in rows.iter().filter(|o| o.group == p.group) {
                if let Some(mm) = other.signal_mm {
                    goal = goal.max(mm)
                }
            }
        }
        if let Some(ps) = r.delay_ps
            && let Some(t) = s.pcb.tracks.iter().find(|a| a.id == track)
            && let Some(rate) = s
                .pcb
                .board
                .timing
                .profiles
                .iter()
                .find(|a| a.layer == t.layer && a.name == p.profile)
                .and_then(|a| a.fs_mm)
                .filter(|v| *v > 0)
        {
            let mut time = p.min_ps.unwrap_or_default() as f64;
            if !p.group.is_empty()
                && s.pcb
                    .board
                    .timing
                    .paths
                    .iter()
                    .any(|q| p.group == q.group && q.skew_ps.is_some())
            {
                for other in rows.iter().filter(|o| o.group == p.group) {
                    if let Some(v) = other.delay_ps {
                        time = time.max(v)
                    }
                }
            }
            goal = goal.max(length + (time - ps) * 1000. / rate as f64);
        }
        if goal - length > 0.00001 {
            targets.push(Target {
                path: p.name.clone(),
                length_mm: length,
                target_mm: goal,
                added_um: ((goal - length) * 1000.).ceil() as u32,
            });
        }
    }
    targets
}
pub(super) fn install(s: &mut ProjectState, t: &Tune) -> Result<Vec<Id>> {
    if t.added_um == 0 || !(1..=64).contains(&t.lobes) || t.flat_um == 0 {
        return Err(invalid(
            "Choose a positive addition, 1–64 lobes and positive flat spacing",
        ));
    }
    let before = s.clone();
    let p = &before.pcb;
    let src = p
        .tracks
        .iter()
        .find(|a| a.id == t.track)
        .ok_or(invalid("Select routed copper"))?;
    let w = src
        .vertices
        .windows(2)
        .nth(t.segment)
        .ok_or(invalid("Choose a track segment"))?;
    let vertical = w[0].x == w[1].x;
    let local = |a: Point| if vertical { Point::new(a.y, a.x) } else { a };
    let bounds = |v: &[Point]| {
        let a = local(v[0]);
        let b = local(v[1]);
        (a.x.min(b.x), a.x.max(b.x), a.y)
    };
    let (mut left, mut right, y) = bounds(w);
    if y != local(w[1]).y {
        return Err(invalid("Choose a horizontal or vertical run"));
    }
    let mut lanes = vec![(src, t.segment, y)];
    if t.paired {
        let mate = p
            .board
            .signals
            .pairs
            .iter()
            .find(|d| d.nets().contains(&src.net_id))
            .and_then(|d| d.nets().into_iter().find(|n| n != &src.net_id))
            .ok_or(invalid("Select a differential pair member"))?;
        let mut choices = vec![];
        for a in p
            .tracks
            .iter()
            .filter(|a| a.net_id == mate && a.layer == src.layer)
        {
            for (i, v) in a.vertices.windows(2).enumerate() {
                let (l, r, z) = bounds(v);
                if z != y && z == local(v[1]).y && l < right && r > left {
                    choices.push((y.abs_diff(z), a, i, z, l, r))
                }
            }
        }
        let (_, other, i, z, l, r) = choices
            .into_iter()
            .min_by_key(|c| c.0)
            .ok_or(invalid("No parallel mate on this layer"))?;
        lanes.push((other, i, z));
        left = left.max(l);
        right = right.min(r);
    }
    let mid = (y + lanes.last().unwrap().2) / 2;
    let factor = std::f64::consts::SQRT_2 - 1.;
    let n = i64::from(t.lobes);
    let height = (native_um(t.added_um) as f64 / (2. * factor * n as f64)).round() as i64;
    let flat = native_um(t.flat_um);
    let step = 2 * (height + flat);
    let origin = (left + right - n * step + flat) / 2
        + native_um(t.offset_um.unsigned_abs()) * i64::from(t.offset_um.signum());
    let sign = if t.reverse { -1 } else { 1 };
    let mut ids = vec![];
    let original_shapes = geometry::copper(&before);
    for (a, i, z) in lanes {
        let m = (sign as f64 * factor * (z - mid) as f64).round() as i64;
        if flat <= 2 * m.abs() + a.width
            || origin - m.abs() <= left + a.width
            || origin + n * step - flat + m.abs() >= right - a.width
        {
            return Err(invalid(
                "Accordion does not fit. Reduce length or lobes, or adjust spacing",
            ));
        }
        let mut points = vec![];
        for j in 0..n {
            let x = origin + j * step;
            let top = z + sign * height;
            points.extend(
                [
                    Point::new(x - m, z),
                    Point::new(x + height - m, top),
                    Point::new(x + height + flat + m, top),
                    Point::new(x + 2 * height + flat + m, z),
                ]
                .map(local),
            );
        }
        if local(a.vertices[i]).x > local(a.vertices[i + 1]).x {
            points.reverse()
        }
        let edited = s.pcb.tracks.iter_mut().find(|v| v.id == a.id).unwrap();
        edited.vertices.splice(i + 1..i + 1, points);
        ids.push(a.id);
        // Avoid introducing shortcuts that would invalidate the added length.
        let edges: Vec<_> = edited
            .vertices
            .windows(2)
            .map(|q| Shape::Capsule(q[0].into(), q[1].into(), a.width as f64 / 2.))
            .collect();
        for k in i..=i + 4 * t.lobes as usize {
            // The first and last shortened pieces are already part of the
            // original path. A new lobe must not create a same-net shortcut.
            if k != i
                && k != i + 4 * t.lobes as usize
                && original_shapes.iter().any(|q| {
                    q.object_id != a.id
                        && q.net_id == Some(a.net_id)
                        && q.layers & a.layer.bit() != 0
                        && geometry::separation(edges[k], q.shape) <= 0.
                })
            {
                return Err(invalid("Accordion would touch other copper on this net"));
            }

            if edges
                .iter()
                .enumerate()
                .any(|(j, e)| j.abs_diff(k) > 1 && geometry::separation(*e, edges[k]) <= 0.)
            {
                return Err(invalid("Accordion touches another bend"));
            }
        }
    }
    crate::route_nodes::validate(&before, s, &ids)?;
    checks::physical::guard(s, &ids)?;
    let old = checks::drc(&before);
    for f in checks::drc(s) {
        if f.rule_id != "DRC_HIGH_SPEED"
            && (f.object_ids.iter().any(|id| ids.contains(id)) || f.rule_id == "DRC_UNROUTED")
            && !old.iter().any(|o| {
                o.rule_id == f.rule_id
                    && o.object_ids == f.object_ids
                    && o.explanation == f.explanation
            })
        {
            return Err(invalid(&f.explanation));
        }
    }
    Ok(ids)
}
