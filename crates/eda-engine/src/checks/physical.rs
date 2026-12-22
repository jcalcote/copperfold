//! Ordered, board-local overrides of applied design rules.
use super::*;
use crate::geometry::Copper;
use eda_model::{
    Pcb,
    routing::{Build, Rule},
    stack::native_um,
};

pub struct Effective {
    pub sources: [[Option<usize>; 3]; 3],
    pub settings: RuleSettings,
    pub width: Option<usize>,
    pub clearance: Option<usize>,
    pub diameter: Option<usize>,
    pub drill: Option<usize>,
}
fn matches(p: &Pcb, r: &Rule, net: Option<Id>, mask: u64) -> bool {
    !r.disabled
        && r.layer.is_none_or(|l| l.bit() & mask != 0)
        && r.net.is_none_or(|n| Some(n) == net)
        && net.is_none_or(|id| !r.exclude_nets.contains(&id))
        && r.class.as_ref().is_none_or(|name| {
            net.is_some_and(|n| {
                p.board
                    .routing
                    .classes
                    .iter()
                    .any(|c| c.name == *name && c.nets.contains(&n))
            })
        })
        && r.component.is_none_or(|id| {
            net.is_some()
                && p.pads
                    .iter()
                    .any(|pad| pad.component_id == id && pad.net_id == net)
        })
}
pub fn floor(p: &Pcb, net: Option<Id>, mask: u64) -> (i64, Option<usize>) {
    for (i, r) in p.board.routing.rules.iter().enumerate() {
        if let Some(c) = r.clearance
            && matches(p, r, net, mask)
        {
            return (native_um(c), Some(i));
        }
    }
    (0, None)
}
pub fn gap(p: &Pcb, a: Option<Id>, b: Option<Id>, mask: u64, base: i64) -> (i64, Option<usize>) {
    let mut best = (base, None);
    if p.board.routing.rules.is_empty() {
        return best;
    }
    let mut bits = mask;
    while bits != 0 {
        let bit = 1 << bits.trailing_zeros();
        bits &= bits - 1;
        for net in [a, b] {
            let next = floor(p, net, bit);
            if next.0 > best.0 {
                best = next;
            }
        }
    }
    best
}
pub fn between(p: &Pcb, a: &Copper, b: &Copper, base: i64) -> i64 {
    object_gap(p, a.net_id, b.net_id, a.layers & b.layers, base, || {
        [kind(p, a), kind(p, b)]
    })
    .0
}
pub(crate) const TRACK: usize = 0;
pub(crate) const PAD: usize = 1;
pub(crate) const VIA: usize = 2;
pub(crate) const REGION: usize = 3;
pub(crate) const POLYGON: usize = 4;
pub(crate) fn kind(p: &Pcb, c: &Copper) -> usize {
    use eda_model::primitive::Kind;
    if let Some(o) = p.board.primitives.iter().find(|o| o.id == c.object_id) {
        return match o.kind {
            Kind::Pad => PAD,
            Kind::Via => VIA,
            _ => TRACK,
        };
    }
    if p.pads.iter().any(|pad| pad.id == c.object_id) {
        PAD
    } else if c.drill.is_some() || p.vias.iter().any(|v| v.id == c.object_id) {
        VIA
    } else {
        TRACK
    }
}
pub(crate) fn max_gap(p: &Pcb) -> i64 {
    p.board
        .routing
        .rules
        .iter()
        .filter(|r| !r.disabled)
        .flat_map(|r| r.clearance.into_iter().chain(r.pair_um.values().copied()))
        .max()
        .map_or(0, native_um)
}
pub(crate) fn object_gap(
    p: &Pcb,
    a: Option<Id>,
    b: Option<Id>,
    mask: u64,
    base: i64,
    kinds: impl FnOnce() -> [usize; 2],
) -> (i64, Option<usize>) {
    let mut best = gap(p, a, b, mask, base);
    let rows = &p.board.routing.rules;
    if !rows.iter().any(|r| !r.disabled && !r.pair_um.is_empty()) {
        return best;
    }
    let [first, second] = kinds();
    let key = eda_model::routing::pair_name(first, second);
    let mut bits = mask;
    while bits != 0 {
        let bit = 1 << bits.trailing_zeros();
        bits &= bits - 1;
        for (net, opposite) in [(a, b), (b, a)] {
            for (i, row) in rows.iter().enumerate() {
                if let Some(&value) = row.pair_um.get(key)
                    && row.opposing_net.is_none_or(|n| Some(n) == opposite)
                    && matches(p, row, net, bit)
                {
                    if native_um(value) > best.0 {
                        best = (native_um(value), Some(i));
                    }
                    break;
                }
            }
        }
    }
    best
}
pub fn apply_profile(p: &Pcb, r: &mut RuleSettings) {
    if let Some(profile) = p.board.routing.profile() {
        r.copper_clearance = r.copper_clearance.max(native_um(profile.clearance));
        r.minimum_hole = Some(r.minimum_hole.unwrap_or(0).max(native_um(profile.drill)));
        r.annular_ring = Some(r.annular_ring.unwrap_or(0).max(native_um(profile.ring)));
    }
}
pub fn resolve(s: &ProjectState, net: Id, mask: u64, base: &RuleSettings) -> Effective {
    resolve_process(s, net, mask, base, false)
}
pub(crate) fn resolve_process(
    s: &ProjectState,
    net: Id,
    mask: u64,
    base: &RuleSettings,
    laser: bool,
) -> Effective {
    let p = &s.pcb;
    let mut r = base.clone();
    r.annular_ring = r
        .annular_ring
        .max(p.board.routing.via_ring_um.map(native_um));
    let widths = super::applied_widths(s, net, base);
    let mut sizes = [widths, r.via_diameter, r.via_drill];
    let mut sources = [[None; 3]; 3];
    for (i, row) in
        p.board.routing.rules.iter().enumerate().filter(|(_, row)| {
            row.laser.is_none_or(|v| v == laser) && matches(p, row, Some(net), mask)
        })
    {
        for (property, range) in [row.width, row.diameter, row.drill].into_iter().enumerate() {
            if let Some(range) = range {
                for (cell, value) in range.into_iter().enumerate() {
                    if let Some(value) = value
                        && sources[property][cell].is_none()
                    {
                        sizes[property][cell] = Some(native_um(value));
                        sources[property][cell] = Some(i);
                    }
                }
            }
        }
    }
    let [width, diameter, drill] = sources.map(|s| s.into_iter().flatten().min());
    r.default_track_width = sizes[0][0].unwrap();
    r.preferred_track_width = sizes[0][1];
    r.maximum_track_width = sizes[0][2];
    r.via_diameter = sizes[1];
    r.via_drill = sizes[2];
    let (clear, clearance) = floor(p, Some(net), mask);
    r.copper_clearance = r.copper_clearance.max(clear);
    if let Some(profile) = p.board.routing.profile() {
        r.default_track_width = r.default_track_width.max(native_um(profile.width));
        r.via_drill[0] = Some(r.minimum_hole.unwrap_or(0).max(r.via_drill[0].unwrap_or(0)));
    }
    Effective {
        sources,
        settings: r,
        width,
        clearance,
        diameter,
        drill,
    }
}
/// Resolve the process for a newly requested drill. Callers may pass either
/// the through marker or its expanded physical mask.
pub fn via_settings(s: &ProjectState, net: Id, mask: u64) -> RuleSettings {
    let board = &s.pcb.board;
    let span = if mask == board.mask() { 3 } else { mask };
    let laser = board.via_type(span).is_some_and(|ty| ty.micro);
    resolve_process(s, net, board.expand(span), &constraints(s), laser).settings
}

pub fn settings(s: &ProjectState, net: Id, mask: u64) -> RuleSettings {
    resolve(s, net, mask, &constraints(s)).settings
}

pub(super) fn explain(f: &mut Finding, p: &Pcb, index: Option<usize>) {
    if let Some(i) = index {
        f.explanation.push_str(&format!(
            " · Rule #{} · {}",
            i + 1,
            p.board.routing.rules[i].name
        ));
    } else if let Some(profile) = p.board.routing.profile()
        && match f.rule_id.as_str() {
            "DRC_FABRICATION_SPAN" => true,
            "DRC_TRACK_WIDTH" => f.required == Some(native_um(profile.width)),
            "DRC_MIN_HOLE_SIZE" => f.required == Some(native_um(profile.drill)),
            "DRC_ANNULAR_RING" => f.required == Some(native_um(profile.ring)),
            "DRC_CLEARANCE" => f.required == Some(native_um(profile.clearance)),
            _ => false,
        }
    {
        f.explanation
            .push_str(&format!(" · Profile · {}", profile.name));
    }
}

pub(super) fn inspect(s: &ProjectState, findings: &mut Vec<Finding>) {
    let b = &s.pcb.board;
    let Some(profile) = b.routing.profile() else {
        return;
    };
    for f in findings.iter_mut().filter(|f| {
        f.rule_id == "DRC_VIA_LAMINATION"
            && matches!(profile.build, Build::Standard | Build::Reversed)
    }) {
        f.severity = eda_model::Severity::Error;
        f.explanation
            .push_str(&format!(" · Profile · {}", profile.name));
    }
    for v in &s.pcb.vias {
        let span = b.expand(v.layer_mask);
        let partial = v.layer_mask != 3;
        let laser = b.laser(v);
        let start = b
            .stack
            .iter()
            .position(|l| span & l.layer.bit() != 0)
            .unwrap_or(0)
            + 1;
        let invalid = match profile.build {
            Build::Review => false,
            Build::ThroughOnly => partial || laser,
            Build::Standard | Build::Reversed => {
                partial
                    && !laser
                    && (!span.count_ones().is_multiple_of(2)
                        || start.is_multiple_of(2) != (profile.build == Build::Standard))
            }
        };
        if invalid {
            let mut f = finding(
                "DRC_FABRICATION_SPAN",
                s.pcb.id,
                vec![v.id],
                format!(
                    "Via at L{start} violates {:?} drill construction",
                    profile.build
                ),
            );
            explain(&mut f, &s.pcb, None);
            findings.push(located(f, v.position));
        }
    }
}

pub(crate) fn guard(s: &ProjectState, ids: &[Id]) -> Result<(), crate::EngineError> {
    use crate::{
        EngineError::SlideBlocked,
        geometry::{copper, separation},
    };
    let p = &s.pcb;
    let policy = &p.board.routing;
    if p.board.primitives.iter().any(|o| o.keepout())
        && crate::keepout::board_violations(s, &copper(s))
            .iter()
            .any(|(_, id, _)| ids.contains(id))
    {
        return Err(SlideBlocked("Board keepout clearance"));
    }
    if !policy.planning.empty()
        && let Some(f) = super::planning::inspect(s, Some(&ids.iter().copied().collect())).first()
    {
        return Err(crate::EngineError::Signal(f.explanation.clone()));
    }
    let base = constraints(s);
    for t in p.tracks.iter().filter(|t| ids.contains(&t.id)) {
        let r = resolve(s, t.net_id, t.layer.bit(), &base);
        let explicit_minimum = p.applied_constraints.iter().any(|c| {
            c.rule_id == "DRC_TRACK_WIDTH" && (c.scope_kind == "project" || c.scope_id == t.net_id)
        });
        if ((explicit_minimum || r.width.is_some() || policy.active.is_some())
            && t.width < r.settings.default_track_width)
            || r.settings
                .maximum_track_width
                .is_some_and(|hi| t.width > hi)
        {
            return Err(SlideBlocked("Track width outside effective routing limits"));
        }
    }
    if policy.rules.is_empty() && policy.active.is_none() {
        return Ok(());
    }
    if policy.active.is_some() && p.vias.iter().any(|v| ids.contains(&v.id)) {
        let mut violations = super::lamination::review(p, &p.board.stack, false).warnings;
        inspect(s, &mut violations);
        if violations.iter().any(|f| {
            f.severity == eda_model::Severity::Error
                && f.object_ids.iter().any(|id| ids.contains(id))
        }) {
            return Err(SlideBlocked("Via span conflicts with fabrication profile"));
        }
    }
    let shapes = copper(s);
    let art = crate::artwork::placed(s);
    for a in shapes.iter().filter(|c| ids.contains(&c.object_id)) {
        if blocked_by_art(&s.pcb, *a, &art, base.copper_clearance)
            || crate::fixed_copper::obstructs(s, *a, &base)
        {
            return Err(SlideBlocked("Fixed copper clearance"));
        }
        for b in shapes
            .iter()
            .filter(|b| a.layers & b.layers != 0 && a.net_id != b.net_id)
        {
            let space = between(p, a, b, base.copper_clearance);
            if (policy.active.is_some() || space > base.copper_clearance)
                && violates_clearance(
                    separation(a.shape, b.shape),
                    space.max(a.clearance).max(b.clearance),
                )
            {
                return Err(SlideBlocked("Physical rule clearance"));
            }
        }
    }
    Ok(())
}

pub(super) fn blocked_by_art(p: &Pcb, c: Copper, art: &crate::artwork::Artwork, base: i64) -> bool {
    art.regions
        .iter()
        .filter(|r| {
            !r.legend
                && r.bit & c.layers != 0
                && r.id != c.object_id
                && (r.net.is_none() || r.net != c.net_id)
        })
        .any(|r| {
            let floor = object_gap(p, c.net_id, r.net, r.bit, base.max(c.clearance), || {
                [kind(p, &c), REGION]
            })
            .0;
            let poly: Vec<P> = r.points.iter().copied().map(Into::into).collect();
            r.filled && crate::geometry::inside_polygon(c.shape.center().into(), &poly)
                || poly
                    .iter()
                    .zip(poly.iter().cycle().skip(1))
                    .take(poly.len().saturating_sub(usize::from(!r.filled)))
                    .any(|(&a, &b)| {
                        violates_clearance(
                            separation(c.shape, Shape::Capsule(a, b, r.width as f64 / 2.)),
                            floor,
                        )
                    })
        })
}

pub(super) fn violates_clearance(gap: f64, required: i64) -> bool {
    gap.round() < required as f64 || (gap <= 0. && required == 0)
}
