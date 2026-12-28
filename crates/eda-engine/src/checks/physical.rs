//! Ordered, board-local overrides of applied design rules.
use super::*;
use crate::geometry::Copper;
use eda_model::{
    Pcb,
    routing::{Build, Rule},
    stack::native_um,
};

use eda_model::{Microns, dimension::scalar};
pub struct Effective {
    /// Exact rule cells before projection onto the coordinate grid.
    pub sizes: [[Option<Microns>; 3]; 3],
    pub gap: Microns,
    pub ring: Option<Microns>,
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
pub fn board_minima(p: &Pcb) -> Option<&eda_model::pcb::Minima> {
    p.board.pours.imported_rules.as_ref()?.minima.as_ref()
}
pub(super) fn base_gap(p: &Pcb, n: i64) -> Microns {
    let profile = p.board.routing.profile().map(|v| v.clearance);
    let board = board_minima(p).and_then(|v| v.clearance);
    profile
        .max(board)
        .filter(|v| v.native() == n)
        .unwrap_or_else(|| scalar(n, None))
}
pub fn floor(p: &Pcb, net: Option<Id>, mask: u64) -> (i64, Option<usize>) {
    for (i, r) in p.board.routing.rules.iter().enumerate() {
        if let Some(c) = r.clearance
            && matches(p, r, net, mask)
        {
            return ((c).native(), Some(i));
        }
    }
    (0, None)
}
pub fn gap(p: &Pcb, a: Option<Id>, b: Option<Id>, mask: u64, base: i64) -> (i64, Option<usize>) {
    let (v, i) = scoped_gap(p, a, b, mask, base, None);
    (v.native(), i)
}
/// Native scalar and matrix floors combine by maximum. An ordered custom
/// clearance shadows lower priority rows on *both* operands for this foil.
/// Generic routing queries also recognize a uniform all-object pair.
fn scoped_gap(
    p: &Pcb,
    a: Option<Id>,
    b: Option<Id>,
    mut bits: u64,
    base: i64,
    key: Option<&str>,
) -> (Microns, Option<usize>) {
    let mut best = (base_gap(p, base), None);
    if p.board.routing.rules.is_empty() {
        return best;
    }
    while bits != 0 {
        let bit = 1 << bits.trailing_zeros();
        bits &= bits - 1;
        let mut scalar = [false; 2];
        let mut matrix = [false; 2];
        for (i, r) in p.board.routing.rules.iter().enumerate() {
            let cell = if let Some(k) = key {
                r.pair_um.get(k).copied()
            } else if r.ordered_clearance && r.pair_um.len() == eda_model::routing::PAIRS.len() {
                let first = r.pair_um.values().next().copied();
                first.filter(|v| r.pair_um.values().all(|x| x == v))
            } else {
                None
            };
            if cell.is_none() && r.clearance.is_none() {
                continue;
            }
            let mut hit = false;
            for (j, (net, other)) in [(a, b), (b, a)].into_iter().enumerate() {
                if !matches(p, r, net, bit) {
                    continue;
                }
                let mut record = |value: eda_model::Microns, seen: &mut bool| {
                    hit = true;
                    if !*seen
                        && (value > best.0
                            || (value == best.0
                                && !precise_limit(p, best)
                                && !value.nm().is_multiple_of(1000)))
                    {
                        best = (value, Some(i));
                    }
                    *seen = true;
                };
                if let Some(value) = r.clearance {
                    record(value, &mut scalar[j]);
                }
                if let Some(value) = cell
                    && r.opposing_net.is_none_or(|n| Some(n) == other)
                {
                    record(value, &mut matrix[j]);
                }
            }
            if hit && r.ordered_clearance {
                break;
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
        .map_or(0, eda_model::Microns::native)
}
fn matrix_floor(
    p: &Pcb,
    net: Option<Id>,
    opposite: Option<Id>,
    bit: u64,
    key: &str,
) -> Option<(i64, usize)> {
    p.board
        .routing
        .rules
        .iter()
        .enumerate()
        .find_map(|(i, row)| {
            let value = row.pair_um.get(key)?;
            (row.opposing_net.is_none_or(|n| Some(n) == opposite) && matches(p, row, net, bit))
                .then(|| ((*value).native(), i))
        })
}
pub(crate) fn object_gap(
    p: &Pcb,
    a: Option<Id>,
    b: Option<Id>,
    mask: u64,
    base: i64,
    kinds: impl FnOnce() -> [usize; 2],
) -> (i64, Option<usize>) {
    let (v, i) = exact_gap(p, a, b, mask, base, kinds);
    (v.native(), i)
}
pub(crate) fn exact_gap(
    p: &Pcb,
    a: Option<Id>,
    b: Option<Id>,
    mask: u64,
    base: i64,
    kinds: impl FnOnce() -> [usize; 2],
) -> (Microns, Option<usize>) {
    let key = p
        .board
        .routing
        .rules
        .iter()
        .any(|r| !r.disabled && !r.pair_um.is_empty())
        .then(|| {
            let [first, second] = kinds();
            eda_model::routing::pair_name(first, second)
        });
    scoped_gap(p, a, b, mask, base, key)
}
pub fn apply_profile(p: &Pcb, r: &mut RuleSettings) {
    if let Some(min) = board_minima(p).and_then(|b| b.clearance) {
        r.copper_clearance = r.copper_clearance.max(min.native());
    }
    if let Some(profile) = p.board.routing.profile() {
        r.copper_clearance = r.copper_clearance.max((profile.clearance).native());
        r.minimum_hole = Some(r.minimum_hole.unwrap_or(0).max((profile.drill).native()));
        r.annular_ring = Some(r.annular_ring.unwrap_or(0).max((profile.ring).native()));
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
        .max(p.board.routing.via_ring_um.map(eda_model::Microns::native));
    let layer = p.board.layers().into_iter().find(|l| l.bit() == mask);
    let widths = super::applied_on(s, net, base, layer);
    let mut sizes =
        [widths, r.via_diameter, r.via_drill].map(|row| row.map(|v| v.map(|n| scalar(n, None))));
    let board = board_minima(p);
    let profile = p.board.routing.profile();
    let board_width = board.and_then(|b| b.width).filter(|v| v.valid());
    if let Some(w) = board_width
        && widths[0] == Some(w.native())
    {
        sizes[0][0] = Some(w);
    }
    let mut floors = [None; 3];
    let mut sources = [[None; 3]; 3];
    for (i, row) in
        p.board.routing.rules.iter().enumerate().filter(|(_, row)| {
            row.laser.is_none_or(|v| v == laser) && matches(p, row, Some(net), mask)
        })
    {
        for (property, range) in [row.width, row.diameter, row.drill].into_iter().enumerate() {
            if let Some(range) = range {
                if row.manufacturing
                    && let Some(n) = range[0]
                    && floors[property].is_none_or(|(v, _)| v < n)
                {
                    floors[property] = Some((n, i));
                }
                for (cell, value) in range.into_iter().enumerate() {
                    if let Some(value) = value
                        && sources[property][cell].is_none()
                    {
                        sizes[property][cell] = Some(value);
                        sources[property][cell] = Some(i);
                    }
                }
            }
        }
    }
    for (i, guard) in floors.into_iter().enumerate() {
        if let Some((minimum, owner)) = guard
            && sizes[i][0] < Some(minimum)
        {
            sizes[i][0] = Some(minimum);
            sources[i][0] = Some(owner);
        }
    }
    // Imported class preferences are choices, never additional bounds.
    for (cells, owners) in sizes.iter_mut().zip(sources) {
        if owners[1].is_some_and(|i| p.board.routing.rules[i].class_default)
            && let [min, Some(value), max] = *cells
        {
            cells[1] = Some(
                value
                    .max(min.unwrap_or(value))
                    .min(max.unwrap_or(Microns::MAX)),
            );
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
                    format!("{label} {} mm ({owner})", n.mm())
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
    let mut actual = sizes;
    let (_, clearance) = floor(p, Some(net), mask);
    let gap = base_gap(p, r.copper_clearance).max(
        clearance
            .and_then(|i| p.board.routing.rules[i].clearance)
            .unwrap_or_default(),
    );
    r.copper_clearance = gap.native();
    let width_floor = profile.map(|f| f.width).max(board_width);
    if let Some(min) = width_floor {
        actual[0][0] = actual[0][0].max(Some(min));
        let minimum = actual[0][0].unwrap();
        if mask.count_ones() == 1 && actual[0][2].is_some_and(|max| max < minimum) {
            conflict.get_or_insert_with(|| {
                (
                    "DRC_TRACK_WIDTH",
                    format!(
                        "Profile minimum {} mm exceeds maximum · {}",
                        minimum.mm(),
                        describe(0)
                    ),
                )
            });
        }
        actual[0][1] = actual[0][1].map(|v| v.max(minimum));
    }
    let hole = profile
        .filter(|f| !laser || !f.mechanical_drill_only)
        .map(|f| f.drill);
    let ring = p.board.routing.via_ring_um.max(profile.map(|f| f.ring));
    let refine = |native: Option<i64>, exact: Option<Microns>| {
        native.map(|n| {
            exact
                .filter(|v| v.native() == n)
                .unwrap_or_else(|| scalar(n, None))
        })
    };
    let ring = refine(r.annular_ring, ring);
    actual[2][0] = actual[2][0].max(refine(r.minimum_hole, hole));
    if let Some(max) = r.maximum_hole {
        let max = scalar(max, None);
        actual[2][2] = Some(actual[2][2].unwrap_or(max).min(max));
    }
    let [widths, diameters, drills] = actual.map(|cells| cells.map(|v| v.map(Microns::native)));
    r.default_track_width = widths[0].unwrap();
    r.preferred_track_width = widths[1];
    r.maximum_track_width = widths[2];
    r.via_diameter = diameters;
    r.via_drill = drills;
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
    for (i, values) in [(1, r.via_diameter), (2, r.via_drill)] {
        actual[i][1] = refine(values[1], actual[i][1]);
    }
    Effective {
        sizes: actual,
        ring,
        gap,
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
    via_effective(s, net, mask).settings
}
pub fn via_effective(s: &ProjectState, net: Id, mask: u64) -> Effective {
    let board = &s.pcb.board;
    let span = if mask == board.mask() { 3 } else { mask };
    let laser = board.via_type(span).is_some_and(|ty| ty.micro);
    resolve_process(s, net, board.expand(span), &constraints(s), laser)
}

pub fn settings(s: &ProjectState, net: Id, mask: u64) -> RuleSettings {
    resolve(s, net, mask, &constraints(s)).settings
}

/// Candidate width and process still use unary scopes. Leave clearance at
/// the board floor until the other object and shared layers are known.
pub(crate) fn candidate_settings(s: &ProjectState, net: Id, mask: u64) -> RuleSettings {
    let base = constraints(s);
    let mut candidate = resolve(s, net, mask, &base).settings;
    candidate.copper_clearance = base.copper_clearance;
    candidate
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
            "DRC_TRACK_WIDTH" => f.required == Some((profile.width).native()),
            "DRC_ROUTING_VIA_STYLE" if f.explanation.contains("drill") => {
                f.required == Some((profile.drill).native())
            }
            "DRC_MIN_HOLE_SIZE" => f.required == Some((profile.drill).native()),
            "DRC_ANNULAR_RING" => f.required == Some((profile.ring).native()),
            "DRC_CLEARANCE" => f.required == Some((profile.clearance).native()),
            _ => false,
        }
    {
        f.explanation
            .push_str(&format!(" · Profile · {}", profile.name));
    } else if let Some(board) = board_minima(p)
        && match f.rule_id.as_str() {
            "DRC_TRACK_WIDTH" => board.width,
            "DRC_CLEARANCE" => board.clearance,
            "DRC_ANNULAR_RING" => p.board.routing.via_ring_um,
            _ => None,
        }
        .is_some_and(|v| Some(v.native()) == f.required)
    {
        f.explanation
            .push_str(" · KiCad board minimum (manufacturing guard)");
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
    let free = crate::primitive::free_vias(b).collect::<Vec<_>>();
    for v in s.pcb.vias.iter().chain(&free) {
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
    nm: Option<i64>,
) -> Result<(), crate::EngineError> {
    let r = resolve(s, net, mask, base);
    let rows = &s.pcb.applied_constraints;
    let layer = s.pcb.board.layers().into_iter().find(|l| l.bit() == mask);
    let explicit_minimum = crate::requirements::project_cells(rows, layer)[0].is_some()
        || crate::requirements::scoped_on(rows, net, layer).map_err(crate::EngineError::Signal)?[0]
            .is_some();
    let width = scalar(width, nm);
    if ((explicit_minimum
        || r.width.is_some()
        || s.pcb.board.routing.active.is_some()
        || board_minima(&s.pcb).is_some())
        && width < r.sizes[0][0].unwrap())
        || r.sizes[0][2].is_some_and(|max| width > max)
    {
        return Err(crate::EngineError::SlideBlocked(
            "Track width outside effective routing limits",
        ));
    }
    Ok(())
}

pub(crate) fn has_source_bounds(p: &Pcb) -> bool {
    p.board.routing.via_ring_um.is_some()
        || board_minima(p).is_some_and(|b| b.width.is_some())
        || p.applied_constraints.iter().any(|c| {
            matches!(
                c.rule_id.as_str(),
                "DRC_TRACK_WIDTH" | "DRC_TRACK_WIDTH_MAX"
            ) || crate::requirements::group(c).is_some_and(|g| {
                g.width[0].is_some() || g.width[2].is_some() || !g.layers.is_empty()
            })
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
        guard_width(s, &base, t.net_id, t.layer.bit(), t.width, t.width_nm)?;
    }
    if policy.rules.is_empty()
        && policy.active.is_none()
        && board_minima(p).and_then(|m| m.clearance).is_none()
    {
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
            let space = exact_gap(
                p,
                a.net_id,
                b.net_id,
                a.layers & b.layers,
                base.copper_clearance.max(a.clearance).max(b.clearance),
                || [kind(p, a), kind(p, b)],
            );
            if (policy.active.is_some()
                || board_minima(p).is_some()
                || space.0 > base_gap(p, base.copper_clearance)
                || precise_limit(p, space))
                && violates_limit(
                    p,
                    separation(
                        crate::geometry::measured_copper(p, a),
                        crate::geometry::measured_copper(p, b),
                    ),
                    space,
                )
            {
                return Err(SlideBlocked("Physical rule clearance"));
            }
        }
    }
    Ok(())
}

/// Ctrl+W draws the same different-net clearances as route preview.
/// Use actual stroke edges (without closing open paths) and fixed regions.
/// Repourable polygons are not fixed routing obstacles.
pub fn route_boundaries(
    s: &ProjectState,
    net: Id,
    layer: eda_model::Layer,
    via: bool,
) -> Vec<(Shape, i64)> {
    let bit = layer.bit();
    let active = if via { VIA } else { TRACK };
    let rules = constraints(s);
    let art = crate::artwork::placed(s);
    let mut bounds = Vec::new();
    for c in copper(s)
        .into_iter()
        .filter(|c| c.physical_layers(s) & bit != 0 && (c.net_id != Some(net) || c.forbids(s, bit)))
    {
        let floor = object_gap(
            &s.pcb,
            Some(net),
            c.net_id,
            bit,
            rules.copper_clearance.max(c.clearance),
            || [active, kind(&s.pcb, &c)],
        )
        .0;
        if c.layers & bit != 0 {
            bounds.push((c.shape, floor));
        }
        if let Some((at, r)) = c.drill
            && (rules.drill_copper_clearance > floor || c.layers & bit == 0)
        {
            bounds.push((art.bore(c.object_id, at, r), rules.drill_copper_clearance));
        }
    }
    for r in art
        .regions
        .iter()
        .filter(|r| !r.legend && r.bit == bit && r.net != Some(net))
    {
        let floor = object_gap(
            &s.pcb,
            Some(net),
            r.net,
            bit,
            rules.copper_clearance.max(r.clearance()),
            || [active, r.kind()],
        )
        .0;
        let points: Vec<P> = r.points.iter().copied().map(Into::into).collect();
        bounds.extend(r.edges(&points).map(|edge| (edge, floor)));
    }
    bounds.extend(
        crate::geometry::bore_obstacles(s, rules.drill_copper_clearance)
            .into_iter()
            .map(|b| (b.shape, b.required)),
    );
    bounds
}

pub(crate) fn blocked_by_art(p: &Pcb, c: Copper, art: &crate::artwork::Artwork, base: i64) -> bool {
    art.regions
        .iter()
        .filter(|r| {
            !r.legend
                && r.bit & c.layers != 0
                && r.id != c.object_id
                && (r.net.is_none() || r.net != c.net_id)
        })
        .any(|r| {
            let floor = exact_gap(
                p,
                c.net_id,
                r.net,
                r.bit,
                base.max(c.clearance).max(r.clearance()),
                || [kind(p, &c), r.kind()],
            );
            let poly: Vec<P> = r.points.iter().copied().map(Into::into).collect();
            r.filled && crate::geometry::inside_polygon(c.shape.center().into(), &poly)
                || poly
                    .iter()
                    .zip(poly.iter().cycle().skip(1))
                    .take(poly.len().saturating_sub(usize::from(!r.filled)))
                    .any(|(&a, &b)| {
                        violates_limit(
                            p,
                            separation(
                                crate::geometry::measured_copper(p, &c),
                                Shape::Capsule(a, b, r.width as f64 / 2.),
                            ),
                            floor,
                        )
                    })
        })
}

// A native-tick floor can convert to a fractional µm value. Preserve its
// original rounding unless the applicable rule actually supplies nm precision.
type GapLimit = (Microns, Option<usize>);
pub(crate) fn precise_limit(p: &Pcb, (limit, owner): GapLimit) -> bool {
    board_minima(p).is_some()
        || (!limit.nm().is_multiple_of(1000)
            && (owner.is_some()
                || p.board
                    .routing
                    .profile()
                    .is_some_and(|f| f.clearance == limit)))
}
pub(crate) fn gap_ticks(p: &Pcb, resolved: GapLimit) -> f64 {
    let limit = resolved.0;
    if precise_limit(p, resolved) {
        limit.nm() as f64 / 2.54
    } else {
        limit.native() as f64
    }
}
pub(crate) fn violates_limit(p: &Pcb, gap: f64, resolved: GapLimit) -> bool {
    let limit = resolved.0;
    if precise_limit(p, resolved) {
        gap <= 0. || (gap * 2.54).round() < limit.nm() as f64
    } else {
        violates_clearance(gap, limit.native())
    }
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
                    && o.width_nm == t.width_nm
                    && o.net_id == t.net_id
                    && o.layer == t.layer
                    && o.vertices == t.vertices
            }) {
                continue;
            }
            guard_width(s, &base, t.net_id, t.layer.bit(), t.width, t.width_nm)?;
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
                    && a.width_nm == o.width_nm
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
                guard_width(
                    s,
                    &base,
                    o.net_id.unwrap_or_default(),
                    o.layers(),
                    o.width,
                    o.width_nm,
                )?;
            }
        }
    }
    if (local || p.board.routing.via_ring_um.is_some()) && old.vias != p.vias {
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
            let effective = resolve_process(
                s,
                v.net_id,
                p.board.expand(v.layer_mask),
                &base,
                p.board.laser(v),
            );
            let drill = scalar(v.drill, v.drill_nm);
            super::via::validate_exact(&effective, scalar(v.diameter, v.diameter_nm), drill)?;
            if let Some(ty) = p.board.via_type(v.layer_mask) {
                for (_, n) in &ty.lands_um {
                    super::via::validate_exact(&effective, Microns::whole(*n), drill)?;
                }
            }
            let r = effective.settings;
            super::via::validate_span(s, v.layer_mask, &r, v.diameter, v.drill)?;
        }
    }
    if !placed.is_empty()
        && (p.board.routing.active.is_some()
            || max_gap(p) > 0
            || board_minima(p).and_then(|b| b.clearance).is_some())
    {
        guard(s, &placed)?;
    }
    Ok(())
}

mod inspection;
pub use inspection::{PairLimit, pair_limits};
pub fn object_rules(s: &ProjectState, id: Id, net: Id, mask: u64) -> Effective {
    let laser = s
        .pcb
        .vias
        .iter()
        .any(|v| v.id == id && s.pcb.board.laser(v))
        || s.pcb
            .board
            .primitives
            .iter()
            .any(|p| p.id == id && p.via_micro);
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
