//! Ordered, board-local overrides of applied design rules.
use super::*;
use crate::geometry::Copper;
use eda_model::{
    Pcb,
    routing::{Build, Rule},
    stack::native_um,
};

pub struct Effective {
    /// Conflicts are recorded before manufacturing floors adjust preferences.
    pub conflict: Option<(&'static str, String)>,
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
    if laser
        && p.board
            .routing
            .profile()
            .is_some_and(|f| f.mechanical_drill_only)
    {
        r.minimum_hole = super::project_constraints(s).minimum_hole;
    }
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
    // A local minimum constrains the inherited routing target. Keep the
    // original preference on its owner so removing the minimum restores it.
    if let Some(i) = sources[0][0]
        && let Some(layer) = p.board.routing.rules[i].layer
        && mask == layer.bit()
        && p.board.routing.rules[i].local_cell(net, layer)
        && sources[0][1].is_none_or(|j| j > i && !p.board.routing.rules[j].local_cell(net, layer))
        && let Some(pref) = sizes[0][1]
    {
        sizes[0][1] = Some(pref.max(sizes[0][0].unwrap()));
    }
    let dimension = |n: i64| format!("{} mm", crate::requirements::width_mm(n));
    let describe = |i: usize| {
        let values = sizes[i]
            .iter()
            .zip(sources[i])
            .zip(["minimum", "preferred", "maximum"])
            .filter_map(|((&n, source), label)| {
                n.map(|n| {
                    let owner =
                        source.map_or("inherited", |j| p.board.routing.rules[j].name.as_str());
                    format!("{label} {} ({owner})", dimension(n))
                })
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!("{} {values}", ["width", "via diameter", "drill"][i])
    };
    let mut conflict = sizes.iter().enumerate().find_map(|(i, cells)| {
        if i == 0 && mask.count_ones() > 1 {
            return None;
        }
        (!cells.iter().flatten().is_sorted()).then(|| {
            (
                if i == 0 {
                    "DRC_TRACK_WIDTH"
                } else {
                    "DRC_ROUTING_VIA_STYLE"
                },
                format!("Conflicting {}", describe(i)),
            )
        })
    });
    if sizes[1][1].zip(sizes[2][1]).is_some_and(|(d, h)| d <= h) {
        conflict.get_or_insert_with(|| {
            (
                "DRC_ROUTING_VIA_STYLE",
                format!(
                    "Preferred land must exceed drill · {} · {}",
                    describe(1),
                    describe(2)
                ),
            )
        });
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
        if mask.count_ones() == 1
            && r.maximum_track_width
                .is_some_and(|max| max < r.default_track_width)
        {
            conflict.get_or_insert_with(|| {
                (
                    "DRC_TRACK_WIDTH",
                    format!(
                        "Profile minimum {} exceeds maximum · {}",
                        dimension(r.default_track_width),
                        describe(0)
                    ),
                )
            });
        }
        r.preferred_track_width = r
            .preferred_track_width
            .map(|w| w.max(r.default_track_width));
    }
    r.via_drill[0] = r.via_drill[0].max(r.minimum_hole);
    if let Some(max) = r.maximum_hole {
        r.via_drill[2] = Some(max.min(r.via_drill[2].unwrap_or(max)));
    }
    if conflict.is_none()
        && let Err(reason) = super::via::fit_limits(&mut r)
    {
        let minimum = r.via_drill[0].map_or("—".into(), dimension);
        let ring = r.annular_ring.map_or("—".into(), dimension);
        conflict = Some((
            "DRC_ROUTING_VIA_STYLE",
            format!(
                "{reason} · {} · {} · effective minimum drill {minimum}, ring {ring}",
                describe(1),
                describe(2)
            ),
        ));
    }
    Effective {
        conflict,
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
            "DRC_ROUTING_VIA_STYLE" if f.explanation.contains("drill") => {
                f.required == Some(native_um(profile.drill))
            }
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
        let start = b
            .stack
            .iter()
            .position(|l| span & l.layer.bit() != 0)
            .unwrap_or(0)
            + 1;
        let invalid = !construction_allowed(&s.pcb, v.layer_mask, b.laser(v));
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

fn guard_width(
    s: &ProjectState,
    base: &RuleSettings,
    net: Id,
    mask: u64,
    width: i64,
) -> Result<(), crate::EngineError> {
    let r = resolve(s, net, mask, base);
    let rows = &s.pcb.applied_constraints;
    let explicit_minimum = rows
        .iter()
        .any(|c| c.scope_kind == "project" && c.rule_id == "DRC_TRACK_WIDTH")
        || crate::requirements::scoped(rows, net).map_err(crate::EngineError::Signal)?[0].is_some();
    if ((explicit_minimum || r.width.is_some() || s.pcb.board.routing.active.is_some())
        && width < r.settings.default_track_width)
        || r.settings
            .maximum_track_width
            .is_some_and(|max| width > max)
    {
        return Err(crate::EngineError::SlideBlocked(
            "Track width outside effective routing limits",
        ));
    }
    Ok(())
}

pub(crate) fn has_source_bounds(p: &Pcb) -> bool {
    p.applied_constraints.iter().any(|c| {
        matches!(
            c.rule_id.as_str(),
            "DRC_TRACK_WIDTH" | "DRC_TRACK_WIDTH_MAX"
        ) || crate::requirements::group(c)
            .is_some_and(|g| g.width[0].is_some() || g.width[2].is_some())
    })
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
    if !policy.rules.is_empty() || policy.active.is_some() {
        crate::requirements::board(s).map_err(crate::EngineError::Signal)?;
    }
    let base = constraints(s);
    for t in p.tracks.iter().filter(|t| ids.contains(&t.id)) {
        guard_width(s, &base, t.net_id, t.layer.bit(), t.width)?;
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
    let joints = super::line_joints(s);
    let shapes = copper(s);
    let art = crate::artwork::placed(s);
    for a in shapes.iter().filter(|c| ids.contains(&c.object_id)) {
        if blocked_by_art(&s.pcb, *a, &art, base.copper_clearance)
            || crate::fixed_copper::obstructs(s, *a, &base)
        {
            return Err(SlideBlocked("Fixed copper clearance"));
        }
        for b in shapes.iter().filter(|b| {
            a.layers & b.layers != 0
                && a.object_id != b.object_id
                && (a.net_id.is_none() || a.net_id != b.net_id)
                && !joints.contains(&(a.object_id, b.object_id))
        }) {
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

pub(crate) fn violates_clearance(gap: f64, required: i64) -> bool {
    crate::geometry::Gap::Native.violates(gap, required)
}

/// Recheck changed geometry regardless of which editor produced it. Applying
/// rules or changing a lock never resizes or invalidates existing copper.
pub(crate) fn guard_sizes(
    before: &ProjectState,
    s: &ProjectState,
    direct_copper: bool,
) -> Result<(), crate::EngineError> {
    use crate::EngineError::SlideBlocked;
    let old = &before.pcb;
    let p = &s.pcb;
    let base = constraints(s);
    let local = p.board.routing.active.is_some() || !p.board.routing.rules.is_empty();
    if old.tracks != p.tracks {
        let previous: std::collections::HashMap<_, _> =
            old.tracks.iter().map(|t| (t.id, t)).collect();
        let mut moved = HashSet::new();
        for t in &p.tracks {
            if previous.get(&t.id).is_some_and(|o| {
                o.width == t.width
                    && o.net_id == t.net_id
                    && o.layer == t.layer
                    && o.vertices == t.vertices
            }) {
                continue;
            }
            guard_width(s, &base, t.net_id, t.layer.bit(), t.width)?;
            if local
                && p.board.routing.planning.min_angle_deg.is_some()
                && previous.get(&t.id).is_none_or(|old| {
                    old.vertices != t.vertices || old.layer != t.layer || old.net_id != t.net_id
                })
            {
                moved.insert(t.id);
            }
        }
        if !moved.is_empty()
            && let Some(hit) = super::board_rules::angles(s, Some(&moved)).first()
        {
            return Err(crate::EngineError::Signal(hit.explanation.clone()));
        }
    }
    let mut placed = vec![];
    if old.board.primitives != p.board.primitives {
        let previous: std::collections::HashMap<_, _> =
            old.board.primitives.iter().map(|o| (o.id, o)).collect();
        for o in &p.board.primitives {
            if previous.get(&o.id).is_some_and(|a| {
                a.kind == o.kind
                    && a.clockwise == o.clockwise
                    && a.net_id == o.net_id
                    && a.height == o.height
                    && a.lands_um == o.lands_um
                    && a.rectangular == o.rectangular
                    && a.rotation == o.rotation
                    && a.width == o.width
                    && a.points == o.points
                    && a.layers() == o.layers()
                    && a.drill == o.drill
            }) {
                continue;
            }
            if local && direct_copper && o.layers() != 0 && (o.stroke() || o.land()) {
                placed.push(o.id);
            }
            if local && o.kind == eda_model::primitive::Kind::Via {
                let r = resolve(s, Id::nil(), p.board.mask(), &base);
                super::via::validate(&r.settings, o.width, o.drill)?;
            }
            if o.kind == eda_model::primitive::Kind::Pad
                && o.drill > 0
                && p.board.routing.active.is_some()
            {
                if base.minimum_hole.is_some_and(|min| o.drill < min)
                    || base.maximum_hole.is_some_and(|max| o.drill > max)
                {
                    return Err(SlideBlocked("Pad drill outside hole size limits"));
                }
                let smallest = o
                    .lands_um
                    .iter()
                    .map(|(_, size)| native_um(*size))
                    .fold(o.width.min(o.height), i64::min);
                if base
                    .annular_ring
                    .is_some_and(|min| (smallest - o.drill) / 2 < min)
                {
                    return Err(SlideBlocked("Pad annular ring is too small"));
                }
            }
            if o.stroke() && o.layers() != 0 {
                guard_width(s, &base, o.net_id.unwrap_or_default(), o.layers(), o.width)?;
            }
        }
    }
    if local && old.vias != p.vias {
        let previous: std::collections::HashMap<_, _> =
            old.vias.iter().map(|v| (v.id, v)).collect();
        for v in &p.vias {
            // A pure resize is already checked for new or worsened deficits
            // by guard_resize, so a partial repair remains possible.
            if previous.get(&v.id).is_some_and(|a| {
                a.net_id == v.net_id
                    && a.position == v.position
                    && a.layer_mask == v.layer_mask
                    && old.board.laser(a) == p.board.laser(v)
            }) {
                continue;
            }
            if direct_copper {
                placed.push(v.id);
            }
            let r = super::via::placed_settings(s, v);
            super::via::validate_span(s, v.layer_mask, &r, v.diameter, v.drill)?;
        }
    }
    if !placed.is_empty() && (p.board.routing.active.is_some() || max_gap(p) > 0) {
        guard(s, &placed)?;
    }
    Ok(())
}

/// Inspect the closest separation on each shared foil using the same
/// scoped and package-specific floors as batch DRC.
pub struct PairLimit {
    pub layer: eda_model::Layer,
    pub gap: i64,
    pub required: i64,
    pub owner: String,
}
pub fn pair_limits(s: &ProjectState, first: Id, second: Id) -> Vec<PairLimit> {
    let p = &s.pcb;
    let joined = super::line_joints(s).contains(&(first, second));
    let copper = crate::geometry::copper(s);
    let base = constraints(s).copper_clearance;
    let component = |id| {
        p.pads
            .iter()
            .find(|pad| pad.id == id)
            .map(|pad| pad.component_id)
    };
    let internal = component(first)
        .filter(|&c| Some(c) == component(second))
        .and_then(|id| {
            p.board
                .pours
                .imported_rules
                .as_ref()?
                .internal
                .get(&id)
                .copied()
        });
    let profile = p.board.routing.profile();
    p.board
        .layers()
        .into_iter()
        .filter_map(|layer| {
            let bit = layer.bit();
            let a = copper
                .iter()
                .filter(|a| a.object_id == first && a.layers & bit != 0);
            let b = copper
                .iter()
                .filter(|b| b.object_id == second && b.layers & bit != 0);
            let (gap, a, b) = a
                .flat_map(|a| {
                    b.clone().map(move |b| {
                        (
                            crate::geometry::separation(a.shape, b.shape).round() as i64,
                            a,
                            b,
                        )
                    })
                })
                .min_by_key(|t| t.0)?;
            if joined || (a.net_id.is_some() && a.net_id == b.net_id) {
                return Some(PairLimit {
                    layer,
                    gap,
                    required: 0,
                    owner: if joined {
                        "Joined No Net lines · clearance inapplicable"
                    } else {
                        "Same net · different-net clearance inapplicable"
                    }
                    .into(),
                });
            }
            let mut required = internal.unwrap_or(base).max(a.clearance).max(b.clearance);
            let mut owner = if internal.is_some() {
                "Internal package"
            } else if required > base {
                "Object clearance"
            } else {
                "Project"
            }
            .to_string();
            if let Some(f) = profile
                && native_um(f.clearance) >= required
            {
                required = native_um(f.clearance);
                owner = format!("Profile · {}", f.name);
            }
            if internal.is_none() {
                let (limit, row) = object_gap(p, a.net_id, b.net_id, bit, required, || {
                    [kind(p, a), kind(p, b)]
                });
                if let Some(i) = row {
                    let rule = &p.board.routing.rules[i];
                    let mut sides = vec![];
                    for (side, id, other) in [
                        ("First", a.net_id, b.net_id),
                        ("Second", b.net_id, a.net_id),
                    ] {
                        if floor(p, id, bit) == (limit, Some(i))
                            || (matches(p, rule, id, bit)
                                && rule.opposing_net.is_none_or(|n| Some(n) == other)
                                && rule
                                    .pair_um
                                    .get(eda_model::routing::pair_name(kind(p, a), kind(p, b)))
                                    .is_some_and(|&v| native_um(v) == limit))
                        {
                            sides.push(side);
                        }
                    }
                    owner = format!("{} · Rule #{} · {}", sides.join(" + "), i + 1, rule.name);
                    required = limit;
                }
            }
            Some(PairLimit {
                layer,
                gap,
                required,
                owner,
            })
        })
        .collect()
}

pub fn object_rules(s: &ProjectState, id: Id, net: Id, mask: u64) -> Effective {
    let laser = s
        .pcb
        .vias
        .iter()
        .any(|v| v.id == id && s.pcb.board.laser(v));
    resolve_process(s, net, mask, &constraints(s), laser)
}

pub(crate) fn construction_allowed(p: &Pcb, mask: u64, laser: bool) -> bool {
    use eda_model::routing::Build;
    let b = &p.board;
    let Some(profile) = b.routing.profile() else {
        return true;
    };
    let span = b.expand(mask);
    let start = b
        .stack
        .iter()
        .position(|l| span & l.layer.bit() != 0)
        .unwrap_or(0)
        + 1;
    match profile.build {
        Build::Review => true,
        Build::ThroughOnly => mask == 3 && !laser,
        Build::Standard | Build::Reversed => {
            mask == 3
                || laser
                || (span.count_ones().is_multiple_of(2)
                    && start.is_multiple_of(2) == (profile.build == Build::Standard))
        }
    }
}
