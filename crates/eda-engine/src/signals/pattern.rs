//! A length tuning union owns physical copper. Replacement is atomic and
//! always starts from the same native attachment points, including bends.
mod shape;
use super::{Id, Layer, ProjectState, Result, Tune, automatic_target, invalid, timing, tune};
use crate::{
    checks,
    geometry::{self, Gap, Shape as CopperShape, separation},
};
use eda_model::{Point, Track, tuning::*};
pub use shape::profile_diagram;
use std::collections::HashSet;

fn lane(track: &Track, segment: usize) -> Lane {
    Lane {
        net_id: track.net_id,
        baseline: track.vertices.clone(),
        segment,
        width: track.width,
        width_nm: track.width_nm,
        members: vec![track.id],
        original: vec![],
        tracks: vec![track.clone()],
        arcs: vec![],
    }
}
fn selection(s: &ProjectState, t: &Tune, profile: Profile) -> Result<Pattern> {
    let pcb = &s.pcb;
    let host = pcb
        .tracks
        .iter()
        .find(|v| v.id == t.track)
        .ok_or(invalid("Choose routed copper"))?;
    if t.segment >= host.vertices.len().saturating_sub(1) {
        return Err(invalid("Choose a straight run"));
    }
    let mut lanes = vec![lane(host, t.segment)];
    if t.paired {
        let mate = pcb
            .board
            .signals
            .pairs
            .iter()
            .find(|p| p.nets().contains(&host.net_id))
            .and_then(|p| p.nets().into_iter().find(|&n| n != host.net_id))
            .ok_or(invalid("Choose a differential pair"))?;
        let mut choices = vec![];
        for a in pcb
            .tracks
            .iter()
            .filter(|a| a.net_id == mate && a.layer == host.layer)
        {
            for (i, v) in a.vertices.windows(2).enumerate() {
                if let Some(d) = shape::compatible(lanes[0].leg(), [v[0], v[1]]) {
                    choices.push((d, a, i));
                }
            }
        }
        choices.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some(&(gap, a, i)) = choices.first() else {
            return Err(invalid("No parallel mate on this layer"));
        };
        if choices.get(1).is_some_and(|b| (gap - b.0).abs() < 0.00254) {
            return Err(invalid("Ambiguous parallel mate. Choose another segment."));
        }
        lanes.push(lane(a, i));
    }
    if lanes.iter().any(|l| pcb.pattern(l.members[0]).is_some()) {
        return Err(invalid(
            "Choose free copper or select the existing pattern to revise it",
        ));
    }
    Ok(Pattern {
        id: Id::new_v4(),
        layer: host.layer,
        profile,
        lanes,
        source: None,
    })
}
pub(super) fn legacy(s: &mut ProjectState, t: &Tune) -> Result<Vec<Id>> {
    let mut g = selection(
        s,
        t,
        Profile {
            target_um: t.added_um,
            flat_um: t.flat_um,
            lobes: t.lobes,
            offset_um: t.offset_um,
            reverse: t.reverse,
            ..Default::default()
        },
    )?;
    let ids = tune::install(s, t)?;
    for l in &mut g.lanes {
        let a = s
            .pcb
            .tracks
            .iter()
            .find(|a| a.id == l.members[0] && ids.contains(&a.id))
            .ok_or(invalid("Ambiguous paired tuning host"))?;
        g.profile.height_um = (((a.vertices[l.segment + 2].x - l.leg()[0].x)
            .abs()
            .min((a.vertices[l.segment + 2].y - l.leg()[0].y).abs()))
            as f64
            * 0.00254)
            .round() as u32;
        l.tracks[0] = a.clone();
    }
    s.pcb.board.patterns.push(g);
    Ok(ids)
}
pub fn net_mm(s: &ProjectState, net: Id) -> Option<f64> {
    let mut found = false;
    let mut mm = 0.;
    let mut owned = HashSet::new();
    for p in &s.pcb.board.patterns {
        for l in p.lanes.iter().filter(|l| l.net_id == net) {
            found = true;
            mm += l.length_mm();
            owned.extend(l.members.iter().copied());
        }
    }
    let len = |v: &[Point]| {
        v.windows(2)
            .map(|w| {
                (w[0].x.abs_diff(w[1].x) as f64).hypot(w[0].y.abs_diff(w[1].y) as f64) * 0.00000254
            })
            .sum::<f64>()
    };
    for t in s
        .pcb
        .tracks
        .iter()
        .filter(|t| t.net_id == net && !owned.contains(&t.id))
    {
        found = true;
        mm += len(&t.vertices);
    }
    for a in s
        .pcb
        .board
        .primitives
        .iter()
        .filter(|a| a.net_id == Some(net) && a.routed && !owned.contains(&a.id))
    {
        found = true;
        mm += len(&a.path());
    }
    found.then_some(mm)
}
pub fn measured_mm(s: &ProjectState, net: Id) -> Result<f64> {
    let measurements = timing::reports(s);
    let mut rows = measurements.iter().filter(|r| r.nets.contains(&net));
    if let Some(first) = rows.next() {
        if rows.next().is_some() || first.branches > 0 {
            return Err(invalid("Select an unambiguous unbranched timing path"));
        }
        return first.signal_mm.ok_or(invalid("Incomplete timing path"));
    }
    net_mm(s, net).ok_or(invalid("Reference has no routed copper"))
}
pub fn reference_mm(s: &ProjectState, reference: Id, paired: bool) -> Result<f64> {
    let mut limit = measured_mm(s, reference)?;
    if paired {
        let pair = s
            .pcb
            .board
            .signals
            .pairs
            .iter()
            .find(|a| a.nets().contains(&reference))
            .ok_or(invalid("Select a reference pair"))?;
        for n in pair.nets() {
            limit = limit.max(measured_mm(s, n)?);
        }
    }
    Ok(limit)
}
/// Absolute choices for a trace. Delay limits stay in ps until both the
/// measured path and the selected layer's propagation rate are available.
pub struct RuleRow {
    pub name: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub delay: bool,
    pub target_mm: Option<f64>,
    pub bounds_mm: [Option<f64>; 2],
}
pub fn rule_rows(s: &ProjectState, track: Id, paired: bool) -> Vec<RuleRow> {
    let timing = &s.pcb.board.timing;
    let rows = timing::reports(s);
    let mut out = vec![];
    let Some(t) = s.pcb.tracks.iter().find(|t| t.id == track) else {
        return out;
    };
    let mate = s
        .pcb
        .board
        .signals
        .pairs
        .iter()
        .filter(|pair| paired && pair.nets().contains(&t.net_id))
        .flat_map(|pair| pair.nets())
        .find(|n| *n != t.net_id);
    for (r, p) in rows
        .iter()
        .zip(&timing.paths)
        .filter(|(r, _)| r.objects.contains(&track) || mate.is_some_and(|id| r.nets.contains(&id)))
    {
        let rate = timing
            .profiles
            .iter()
            .find(|a| a.layer == t.layer && a.name == p.profile)
            .and_then(|a| a.fs_mm)
            .filter(|&x| x > 0)
            .map(|x| x as f64 / 1000.);
        for delay in [false, true] {
            let name = if delay { "Delay" } else { "Length" };
            let range = if delay {
                [p.min_ps.map(|x| x as f64), p.max_ps.map(|x| x as f64)]
            } else {
                [p.min_um.map(|x| x.mm()), p.max_um.map(|x| x.mm())]
            };
            let mut add = |name: String, [min, max]: [Option<f64>; 2], target: Option<f64>| {
                let mm = |value: f64| {
                    if delay {
                        Some(r.signal_mm? + (value - r.delay_ps?) / rate?)
                    } else {
                        Some(value)
                    }
                };
                out.push(RuleRow {
                    name,
                    min,
                    max,
                    delay,
                    target_mm: target.and_then(mm),
                    bounds_mm: [min.and_then(mm), max.and_then(mm)],
                });
            };
            if range.iter().any(Option::is_some) {
                add(format!("{name} · {}", p.name), range, range[0].or(range[1]));
            }
            if p.group.is_empty() {
                continue;
            }
            let Some(limit) = timing
                .paths
                .iter()
                .filter(|q| q.group == p.group)
                .filter_map(|q| {
                    if delay {
                        q.skew_ps.map(|v| v as f64)
                    } else {
                        q.skew_um.map(|v| v as f64 / 1000.)
                    }
                })
                .reduce(f64::min)
            else {
                continue;
            };
            let others: Option<Vec<_>> = rows
                .iter()
                .filter(|q| q.group == r.group && q.name != r.name)
                .map(|q| if delay { q.delay_ps } else { q.signal_mm })
                .collect();
            let members = others.unwrap_or_default();
            let longest = members.iter().copied().reduce(f64::max);
            let shortest = members.iter().copied().reduce(f64::min);
            add(
                format!("Matched {name}s · {} / {}", p.group, p.name),
                [longest.map(|x| x - limit), shortest.map(|x| x + limit)],
                longest,
            );
        }
    }
    out
}
pub fn rule_target(s: &ProjectState, track: Id, paired: bool, choice: Option<&str>) -> Result<f64> {
    let Some(name) = choice else {
        return automatic_target(s, track, paired).map(|t| t.target_mm);
    };
    let row = rule_rows(s, track, paired)
        .into_iter()
        .find(|r| r.name == name)
        .ok_or(invalid("Rule selection is stale. Select another source."))?;
    row.target_mm.ok_or(invalid(
        "Missing matched group measurement or layer delay rate",
    ))
}
fn addition(s: &ProjectState, g: &Pattern) -> Result<Option<f64>> {
    let p = &g.profile;
    let track = g.lanes[0].members[0];
    let paired = g.lanes.len() == 2;
    let net = g.lanes[0].net_id;
    let amount = match p.goal {
        Goal::Height => return Ok(None),
        Goal::Increment => p.target_um as f64,
        Goal::FromRules if p.rule.is_none() => automatic_target(s, track, paired)?.added_um as f64,
        Goal::Manual | Goal::FromNet | Goal::FromRules => {
            let limit = if p.goal == Goal::FromRules {
                rule_target(s, track, paired, p.rule.as_deref())?
            } else if p.goal == Goal::Manual {
                p.target_um as f64 / 1000.
            } else {
                let reference = p
                    .reference
                    .ok_or(invalid("Select a reference net or pair"))?;
                if g.lanes.iter().any(|l| l.net_id == reference) {
                    return Err(invalid("Choose a different reference net"));
                }
                reference_mm(s, reference, paired)?
            };
            let delta = limit - measured_mm(s, net)?;
            if delta <= 0.000005 {
                return Err(invalid("Target already met or exceeded"));
            }
            if paired && (measured_mm(s, g.lanes[1].net_id)? + delta - limit).abs() > 0.00001 {
                return Err(invalid("Tune the shorter member before matching the pair"));
            }
            tune::check_absolute(s, track, paired, delta)?;
            delta * 1000.
        }
    };
    Ok(Some(amount))
}

pub(super) fn place(s: &mut ProjectState, t: &Tune, p: &Profile) -> Result<Vec<Id>> {
    let mut target = t.clone();
    let mut profile = p.clone();
    if !profile.valid() || profile.run.is_some() {
        return Err(invalid("Check positive pattern dimensions and steps"));
    }
    if s.pcb.pattern(t.track).is_some() {
        if t.paired {
            return Err(invalid(
                "Select the coupled pattern itself to revise both lanes",
            ));
        }
        carve_tail(s, &mut target, &mut profile)?;
    }
    let g = selection(s, &target, profile)?;
    replace(s, g, false)
}
pub(super) fn edit(
    s: &mut ProjectState,
    id: Id,
    profile: Option<&Profile>,
    layer: Option<Layer>,
    explode: bool,
) -> Result<Vec<Id>> {
    if !s.pcb.valid_patterns() {
        return Err(invalid("Stale tuning ownership. Reopen the board."));
    }
    let mut g = s
        .pcb
        .board
        .patterns
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or(invalid("Select an existing tuning pattern"))?;
    unlocked(s, &g)?;
    if explode {
        s.pcb.board.patterns.retain(|p| p.id != id);
        return Ok(g.members().collect());
    }
    if let Some(p) = profile {
        if !matches!(p.goal, Goal::FromNet | Goal::FromRules)
            && p == &g.profile
            && layer.is_none_or(|l| l == g.layer)
        {
            return Ok(vec![]);
        }
        if p.shape != g.profile.shape {
            return Err(invalid(
                "Choose the pattern before picking a run. Delete this pattern before changing its type.",
            ));
        }
        if let Some(run) = p.run {
            let l = &mut g.lanes[0];
            if run >= l.baseline.len().saturating_sub(1) {
                return Err(invalid("Choose a baseline segment"));
            }
            l.segment = run;
            let leg = l.leg();
            if let Some(other) = g.lanes.get_mut(1) {
                let mut choices = other
                    .baseline
                    .windows(2)
                    .enumerate()
                    .filter(|(_, e)| shape::compatible(leg, [e[0], e[1]]).is_some());
                let Some((i, _)) = choices.next() else {
                    return Err(invalid("No mate on the next run"));
                };
                if choices.next().is_some() {
                    return Err(invalid("Ambiguous mate across the bend"));
                }
                other.segment = i;
            }
        }
        g.profile = p.clone();
    }
    if let Some(layer) = layer {
        g.layer = layer;
    }
    replace(s, g, profile.is_none())
}
fn unlocked(s: &ProjectState, g: &Pattern) -> Result<()> {
    if g.generator_locked()
        || g.members().any(|id| {
            s.pcb.tracks.iter().any(|t| t.id == id && t.locked)
                || s.pcb
                    .board
                    .primitives
                    .iter()
                    .any(|a| a.id == id && a.locked)
        })
    {
        return Err(invalid("Locked tuning member. Unlock the pattern first."));
    }
    Ok(())
}
fn replace(s: &mut ProjectState, mut g: Pattern, remove: bool) -> Result<Vec<Id>> {
    unlocked(s, &g)?;
    if !g.editable() {
        return Err(invalid(
            "Unsupported source controls or ambiguous baseline. Review and explode to edit free copper.",
        ));
    }
    if !g.profile.valid() || !s.pcb.board.signal(g.layer) {
        return Err(invalid(
            "Check dimensions, positive steps, percentages, angle, count and signal layer",
        ));
    }
    if !remove && let Some(source) = &g.source {
        let value = |k: &str| {
            source
                .fields
                .get(k)
                .and_then(|s| s.parse::<f64>().ok())
                .map(|x| (x * 1000.).round() as u32)
        };
        if value("min_spacing").is_some_and(|space| g.profile.flat_um < space) {
            return Err(invalid(
                "Pitch below imported minimum spacing. Increase space.",
            ));
        }
    }
    let before = s.clone();
    let old: HashSet<_> = g.members().collect();
    let pcb = &mut s.pcb;
    pcb.board.patterns.retain(|p| p.id != g.id);
    if old.iter().any(|id| {
        pcb.board
            .placement
            .groups
            .values()
            .any(|group| group.members.contains(id))
    }) {
        return Err(invalid(
            "Remove external group membership before revising a tuning pattern",
        ));
    }
    pcb.board.primitives.retain(|a| !old.contains(&a.id));
    if let Some(m) = pcb
        .board
        .pours
        .imported_rules
        .as_mut()
        .and_then(|r| r.minima.as_mut())
    {
        m.residuals.retain(|id, _| !old.contains(id));
    }
    for l in &mut g.lanes {
        let original = l
            .original
            .iter()
            .any(|m| m.native.is_some_and(|id| l.members.contains(&id)));
        let id = if original { Id::new_v4() } else { l.members[0] };
        let t = Track {
            id,
            layer: g.layer,
            net_id: l.net_id,
            width: l.width,
            width_nm: l.width_nm,
            locked: false,
            vertices: l.baseline.clone(),
        };
        if original {
            pcb.tracks.retain(|v| !l.members.contains(&v.id));
            pcb.tracks.push(t.clone());
        } else {
            *pcb.tracks
                .iter_mut()
                .find(|v| v.id == id)
                .ok_or(invalid("Missing tuning member"))? = t.clone();
        }
        l.members = vec![id];
        l.tracks = vec![t];
        l.arcs.clear();
    }
    if !remove {
        let target = addition(s, &g)?;
        if g.profile.goal == Goal::FromRules {
            g.profile.target_um = (rule_target(
                s,
                g.lanes[0].members[0],
                g.lanes.len() == 2,
                g.profile.rule.as_deref(),
            )? * 1000.)
                .round() as u32;
        }
        let baseline_lengths: Vec<_> = g.lanes.iter().map(Lane::length_mm).collect();
        let vertices = shape::generate(&mut g, target)?;
        for (l, v) in g.lanes.iter_mut().zip(vertices) {
            let t = s
                .pcb
                .tracks
                .iter_mut()
                .find(|t| t.id == l.members[0])
                .unwrap();
            t.vertices = v;
            l.tracks[0] = t.clone();
        }
        if let Some(add) = target
            && g.lanes
                .iter()
                .zip(baseline_lengths)
                .any(|(l, mm)| (l.length_mm() - mm - add / 1000.).abs() > 0.0001)
        {
            return Err(invalid(
                "Predicted overrun or shortfall after grid rounding. Reduce bends or change target.",
            ));
        }
        s.pcb.board.patterns.push(g.clone());
    }
    let ids: Vec<_> = g.members().collect();
    guard(&before, s, &old, &g, remove)?;
    Ok(old
        .into_iter()
        .chain(
            ids.into_iter()
                .filter(|i| !before.pcb.tracks.iter().any(|t| t.id == *i)),
        )
        .collect())
}

fn guard(
    before: &ProjectState,
    s: &ProjectState,
    old: &HashSet<Id>,
    g: &Pattern,
    remove: bool,
) -> Result<()> {
    let ids: HashSet<_> = g.members().collect();
    let copper = geometry::copper(s);
    let prior = geometry::copper(before);
    let peers = |shapes: &[geometry::Copper], set: &HashSet<Id>| {
        crate::route_nodes::contacts(shapes, set)
            .into_iter()
            .filter_map(|(a, b)| match (set.contains(&a), set.contains(&b)) {
                (true, false) => Some(b),
                (false, true) => Some(a),
                _ => None,
            })
            .collect::<HashSet<_>>()
    };
    if peers(&prior, old) != peers(&copper, &ids) {
        return Err(invalid(
            "Pattern would change a same-net attachment. Restore the layer or move away from the junction.",
        ));
    }
    for l in &g.lanes {
        let v = &l.tracks[0].vertices;
        let mut edges = vec![];
        let mut length = 0.;
        for e in v.windows(2) {
            let shape = CopperShape::Capsule(e[0].into(), e[1].into(), l.width as f64 / 2.);
            if edges.iter().any(|&(other, end)| {
                length - end > l.width as f64 * 1.5 && separation(shape, other) <= 0.
            }) {
                return Err(invalid(
                    "Pattern would short across another bend. Increase pitch.",
                ));
            }
            length += (e[0].x.abs_diff(e[1].x) as f64).hypot(e[0].y.abs_diff(e[1].y) as f64);
            edges.push((shape, length));
        }
    }
    let changed = ids.iter().copied().collect::<Vec<_>>();
    if g.source.is_none() {
        crate::route_nodes::validate(before, s, &changed)?;
        checks::physical::guard(s, &changed)?;
        let prior = checks::drc(before);
        for f in checks::drc(s) {
            let timing_issue = f.rule_id == "DRC_HIGH_SPEED"
                || f.rule_id == "DRC_DIFFERENTIAL_PAIR"
                    && f.explanation
                        .ends_with("Length mismatch exceeds skew limit");
            if timing_issue && (remove || matches!(g.profile.goal, Goal::Increment | Goal::Height))
            {
                continue;
            }
            if !prior.iter().any(|a| {
                a.rule_id == f.rule_id
                    && a.object_ids == f.object_ids
                    && a.explanation == f.explanation
            }) {
                return Err(invalid(&f.explanation));
            }
        }
    } else {
        let old_pairs = super::reports(before);
        for pair in super::reports(s) {
            for issue in &pair.problems {
                if !issue.ends_with("Length mismatch exceeds skew limit")
                    && !old_pairs
                        .iter()
                        .any(|p| p.positive == pair.positive && p.problems.contains(issue))
                {
                    return Err(invalid(issue));
                }
            }
        }
        let rules = checks::constraints(s);
        let outline: Vec<_> = s
            .pcb
            .board
            .outline
            .iter()
            .copied()
            .map(Into::into)
            .collect();
        if crate::keepout::violations(s, &copper)
            .iter()
            .any(|(_, i, _)| ids.contains(i))
        {
            return Err(invalid("Pattern enters a keepout"));
        }
        let holes = geometry::bore_obstacles(s, rules.drill_copper_clearance);
        let art = crate::artwork::placed(s);
        let fixed = |state: &ProjectState, all: &[geometry::Copper], changed: &HashSet<Id>| {
            let selected: Vec<_> = all
                .iter()
                .filter(|c| changed.contains(&c.object_id))
                .copied()
                .collect();
            crate::fixed_copper::attached(state, &selected)
                .into_iter()
                .map(|(item, _)| item)
                .collect::<HashSet<_>>()
        };
        if fixed(before, &prior, old) != fixed(s, &copper, &ids) {
            return Err(invalid("Pattern would change fixed copper contact"));
        }
        for a in copper.iter().filter(|c| ids.contains(&c.object_id)) {
            if !crate::board_shape::edge(s, &outline, a.shape)
                .clears_with(rules.board_edge_clearance, Gap::Native)
                || crate::fixed_copper::obstructs(s, *a, &rules)
                || holes
                    .iter()
                    .any(|h| separation(a.shape, h.shape) < h.required as f64)
                || checks::physical::blocked_by_art(&s.pcb, *a, &art, rules.copper_clearance)
            {
                return Err(invalid("Board edge or fixed copper clearance"));
            }
            for b in &copper {
                if !Gap::Native.touches_other_net(
                    s,
                    *a,
                    *b,
                    rules.copper_clearance,
                    rules.drill_copper_clearance,
                ) {
                    continue;
                }
                let distance = separation(a.shape, b.shape);
                // Standalone sources can already violate local defaults. A pre-existing
                // shortfall at this same neighbour must never become worse.
                if distance <= 0.
                    || !prior
                        .iter()
                        .filter(|c| {
                            old.contains(&c.object_id)
                                && c.net_id == a.net_id
                                && c.layers == a.layers
                        })
                        .any(|c| {
                            if ids.contains(&b.object_id) {
                                prior
                                    .iter()
                                    .filter(|d| {
                                        old.contains(&d.object_id)
                                            && d.net_id == b.net_id
                                            && d.layers == b.layers
                                    })
                                    .any(|d| separation(c.shape, d.shape) <= distance + 2.)
                            } else {
                                separation(c.shape, b.shape) <= distance + 2.
                            }
                        })
                {
                    return Err(invalid(&format!(
                        "Copper or drill clearance to {}. Reduce height or change sides.",
                        b.object_id
                    )));
                }
            }
        }
    }
    Ok(())
}

// A second, independent addition may use the exposed straight lead of a
// previously tuned trace. Split only at a real junction on that lead.
// The first pattern keeps its identity and cannot delete the new one.
fn carve_tail(s: &mut ProjectState, t: &mut Tune, p: &mut Profile) -> Result<()> {
    let Some(g) = s
        .pcb
        .board
        .patterns
        .iter_mut()
        .find(|g| g.members().any(|i| i == t.track))
    else {
        return Err(invalid("Stale pattern"));
    };
    let err = || invalid("Choose a free straight lead outside the existing pattern");
    if g.source.is_some() || g.profile.rotation_deg != 0 || g.profile.shift_um != 0 {
        return Err(err());
    }
    let l = g
        .lanes
        .iter_mut()
        .find(|l| l.members.contains(&t.track))
        .ok_or_else(err)?;
    let host = s
        .pcb
        .tracks
        .iter_mut()
        .find(|a| a.id == t.track)
        .ok_or_else(err)?;
    let start = t.segment == l.segment;
    let last = l.segment + host.vertices.len() - l.baseline.len();
    if !start && t.segment != last || host.locked {
        return Err(err());
    }
    let [a, b] = l.leg();
    let [x, y] = if start {
        [a, host.vertices[l.segment + 1]]
    } else {
        [b, host.vertices[last]]
    };
    if x.x != y.x && x.y != y.y {
        return Err(err());
    }
    let gap = host.width * 2;
    if x.x.abs_diff(y.x).max(x.y.abs_diff(y.y)) <= gap as u64 {
        return Err(err());
    }
    let join = Point::new(
        y.x + (x.x - y.x).signum() * gap,
        y.y + (x.y - y.y).signum() * gap,
    );
    let mut next = host.clone();
    next.id = Id::new_v4();
    if start {
        next.vertices.truncate(t.segment + 1);
        next.vertices.push(join);
        host.vertices.drain(..l.segment);
        host.vertices[0] = join;
        l.baseline.drain(..l.segment);
        l.baseline[0] = join;
        l.segment = 0;
    } else {
        next.vertices.drain(..last);
        next.vertices[0] = join;
        t.segment = 0;
        host.vertices.truncate(last + 1);
        host.vertices.push(join);
        l.baseline.truncate(l.segment + 1);
        l.baseline.push(join);
    }
    let correction = if start { 1 } else { -1 };
    let distance = |p: Point, q: Point| {
        ((p.x.abs_diff(q.x) as f64).hypot(p.y.abs_diff(q.y) as f64) * 0.00254 / 2.).round() as i32
    };
    p.offset_um += correction * distance(join, y);
    l.tracks[0] = host.clone();
    g.profile.run = None;
    let [a, b] = g.lanes[0].leg();
    let same = (a.x < b.x) == (x.x < y.x) && (a.y < b.y) == (x.y < y.y);
    g.profile.offset_um += if same { -1 } else { 1 } * distance(x, join);
    t.track = next.id;
    s.pcb.tracks.push(next);

    Ok(())
}
