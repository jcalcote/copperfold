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
    automatic_target(s, track, false).into_iter().collect()
}

/// Intersect added-length intervals on every affected xSignal. A paired
/// accordion changes both paths equally and cannot remove intra-pair skew.
pub fn automatic_target(s: &ProjectState, track: Id, paired: bool) -> Result<Target> {
    target(
        s,
        track,
        if paired { Scope::Pair } else { Scope::Solo },
        None,
    )
}

#[derive(PartialEq)]
enum Scope {
    Solo,
    Pair,
    BatchStage,
}

/// Internal candidate only. Batch routing tunes group members sequentially
/// and checks the complete group before returning any proposals.
pub(crate) fn staged_target(s: &ProjectState, track: Id) -> Option<Target> {
    target(s, track, Scope::BatchStage, None).ok()
}

pub(super) fn check_absolute(
    s: &ProjectState,
    track: Id,
    paired: bool,
    amount_mm: f64,
) -> Result<()> {
    target(
        s,
        track,
        if paired { Scope::Pair } else { Scope::Solo },
        Some(amount_mm),
    )
    .map(|_| ())
}
fn target(s: &ProjectState, track: Id, scope: Scope, explicit: Option<f64>) -> Result<Target> {
    let paired = scope == Scope::Pair;
    let pcb = &s.pcb;
    let src = pcb
        .tracks
        .iter()
        .find(|a| a.id == track)
        .ok_or(invalid("Pick a track first"))?;
    let mate = if paired {
        Some(
            pcb.board
                .signals
                .pairs
                .iter()
                .find(|d| d.nets().contains(&src.net_id))
                .and_then(|d| d.nets().into_iter().find(|id| *id != src.net_id))
                .ok_or(invalid("Select a differential pair"))?,
        )
    } else {
        None
    };
    let rows = timing::reports(s);
    let plan = &pcb.board.timing;
    let mut required = 0_f64;
    let mut ceiling = f64::INFINITY;
    let mut length_precision = 0.00001;
    // Pair skew uses planar trace totals, independently of xSignal groups.
    if let Some(pair) = pcb
        .board
        .signals
        .pairs
        .iter()
        .find(|p| p.nets().contains(&src.net_id))
        && let Some(limit) = pcb
            .tracks
            .iter()
            .filter(|t| pair.nets().contains(&t.net_id))
            .filter_map(|t| effective(pcb, &pcb.board.signals, pair, t.layer).skew_um)
            .min()
    {
        let report = reports(s)
            .into_iter()
            .find(|r| r.positive == pair.positive)
            .ok_or(invalid("Missing differential pair"))?;
        let i = usize::from(src.net_id == pair.negative);
        let deficit = report.length_mm[1 - i] - report.length_mm[i];
        let tolerance = limit as f64 / 1000.;
        if paired && deficit.abs() > tolerance + 0.00001 {
            return Err(invalid(
                "Pair skew exceeds limit. Tune the shorter member separately",
            ));
        }
        if !paired {
            if deficit > tolerance + 0.00001 {
                required = deficit;
            }
            ceiling = ceiling.min(deficit + tolerance);
        }
    }
    let mut primary = None;
    let mut delay_rates = vec![0.; rows.len()];
    let mut delay_limits = std::collections::HashMap::new();
    for (i, (r, p)) in rows.iter().zip(&plan.paths).enumerate() {
        let relevant = |n| n == src.net_id || Some(n) == mate;
        if r.signal_mm.is_none()
            && p.legs.iter().any(|l| {
                pcb.pads
                    .iter()
                    .any(|a| [l.start, l.end].contains(&a.id) && a.net_id.is_some_and(relevant))
            })
        {
            return Err(invalid("Incomplete xSignal path"));
        }
        let affected = r.nets.iter().filter(|&&n| relevant(n)).count();
        if affected == 0 {
            continue;
        }
        if affected > 1 || r.branches > 0 {
            return Err(invalid(
                "Automatic match requires one unbranched lane per path",
            ));
        }
        let mut length = r.signal_mm.ok_or(invalid("Missing path length"))?;
        if p.length_rule.is_some()
            || [p.min_um, p.max_um]
                .into_iter()
                .flatten()
                .any(|n| !n.nm().is_multiple_of(1000))
        {
            // The tuning tool still steps in µm, but a single nm of
            // overrun or shortfall must affect its feasibility decision.
            length = (length * 1e6).round() / 1e6;
            length_precision = 0.0000005;
        }
        if r.objects.contains(&track) {
            primary = Some((p.name.clone(), length));
        }
        let group = || {
            plan.paths
                .iter()
                .filter(|q| !p.group.is_empty() && q.group == p.group)
        };
        let length_limit = group().filter_map(|q| q.skew_um).min();
        let delay_limit = group().filter_map(|q| q.skew_ps).min();
        let match_mm = length_limit.is_some();
        let match_ps = delay_limit.is_some();

        let mut goal = p.min_um.unwrap_or_default().mm();
        let mut time = p.min_ps.unwrap_or_default() as f64;
        if match_mm || match_ps {
            if group().count() < 2 {
                return Err(invalid("Incomplete matched group"));
            }
            for other in rows.iter().filter(|o| o.group == p.group) {
                if paired
                    && other.nets.iter().any(|&n| relevant(n))
                    && match_mm
                    && other
                        .signal_mm
                        .is_some_and(|mm| (mm - length).abs() > 0.00001)
                {
                    return Err(invalid(
                        "Equal additions do not correct pair mismatch. Tune the shorter member separately",
                    ));
                }
                if scope != Scope::BatchStage
                    && !other.nets.iter().any(|&n| relevant(n))
                    && let Some(limit) = length_limit
                {
                    let other_mm = other.signal_mm.ok_or(invalid("Incomplete matched group"))?;
                    ceiling = ceiling.min(other_mm + limit as f64 / 1000. - length);
                }
                if match_mm {
                    goal = goal.max(other.signal_mm.ok_or(invalid("Incomplete matched group"))?)
                }
                if match_ps {
                    time = time.max(
                        other
                            .delay_ps
                            .ok_or(invalid("Missing group propagation data"))?,
                    )
                }
            }
        }
        required = required.max(goal - length);
        if let Some(max) = p.max_um {
            ceiling = ceiling.min(max.mm() - length)
        }
        if p.min_ps.is_some() || p.max_ps.is_some() || match_ps {
            let ps = r.delay_ps.ok_or(invalid("Missing propagation data"))?;
            let rate = plan
                .profiles
                .iter()
                .find(|a| a.layer == src.layer && a.name == p.profile)
                .and_then(|a| a.fs_mm)
                .filter(|v| *v > 0)
                .ok_or(invalid("Missing layer rate"))? as f64
                / 1000.;
            required = required.max((time - ps) / rate);
            if let Some(max) = p.max_ps {
                ceiling = ceiling.min((max as f64 - ps) / rate);
            }
            if scope != Scope::BatchStage
                && let Some(limit) = delay_limit
            {
                delay_limits.insert(&p.group, limit);
                delay_rates[i] = rate;
            }
        }
    }
    if let Some(add) = explicit {
        if add + length_precision < required {
            return Err(invalid(
                "Target is below the required length or delay, or outside the skew budget",
            ));
        }
        required = add;
        if primary.is_none() {
            primary = Some((String::new(), 0.));
        }
    }
    let (path, length_mm) = primary.ok_or(invalid("No measured xSignal on this track"))?;
    if ceiling < -length_precision {
        return Err(invalid("Already over maximum length, delay or skew"));
    }
    if required <= length_precision {
        return Err(invalid(
            "Target already met or exceeded, or no minimum specified",
        ));
    }
    let addition = if explicit.is_some() {
        required * 1000.
    } else {
        (required * 1000. - 1e-8).ceil()
    };
    if addition > u32::MAX as f64 || addition / 1000. > ceiling + length_precision {
        return Err(invalid(
            "No feasible addition within length, delay and skew limits",
        ));
    }
    // Equal length additions on different profiles do not preserve delay
    // matching. Fixed members retain their original delay (zero increment).
    for (group, limit) in delay_limits {
        let mut earliest = f64::INFINITY;
        let mut latest = f64::NEG_INFINITY;
        for (row, rate) in rows
            .iter()
            .zip(&delay_rates)
            .filter(|(r, _)| &r.group == group)
        {
            let ps = row
                .delay_ps
                .ok_or(invalid("Missing group propagation data"))?
                + rate * addition / 1000.;
            earliest = earliest.min(ps);
            latest = latest.max(ps);
        }
        if latest - earliest > limit as f64 {
            return Err(invalid("Projected group delay mismatch exceeds skew limit"));
        }
    }
    Ok(Target {
        path,
        length_mm,
        target_mm: length_mm + required,
        added_um: addition as u32,
    })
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
            && !(f.rule_id == "DRC_DIFFERENTIAL_PAIR"
                && f.explanation
                    .ends_with("Length mismatch exceeds skew limit"))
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
