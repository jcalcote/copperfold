//! Applied routing-via limits, shared by placement, previews and batch DRC.
use super::*;
use crate::EngineError;
use eda_model::{Microns, dimension::scalar};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeMode {
    Minimum,
    #[default]
    Preferred,
    Maximum,
}

pub use eda_model::requirements::VIA as RULES;
fn choose(range: [Option<i64>; 3], mode: SizeMode, fallback: i64) -> Result<i64, EngineError> {
    let [lo, preferred, hi] = range;
    let min = lo.unwrap_or(1);
    let max = hi.unwrap_or(i64::MAX);
    if min > max || preferred.is_some_and(|p| p < min || p > max) {
        return Err(EngineError::SlideBlocked("Conflicting routing via limits"));
    }
    let normal = preferred.unwrap_or(fallback.clamp(min, max));
    Ok(match mode {
        SizeMode::Minimum => lo.unwrap_or(normal),
        SizeMode::Preferred => normal,
        SizeMode::Maximum => hi.unwrap_or(normal),
    })
}

// Match the annulus check on physical lands. Each radial edge tolerates
// one native tick when whole micrometre dimensions are converted separately.
fn allowance(rules: &RuleSettings) -> i64 {
    rules
        .annular_ring
        .unwrap_or(0)
        .saturating_sub(1)
        .saturating_mul(2)
        .max(1)
}

pub(super) fn fit_limits(r: &mut RuleSettings) -> Result<(), &'static str> {
    let annulus = allowance(r);
    let max_land = r.via_diameter[2].unwrap_or(i64::MAX);
    let max_hole = r.via_drill[2].unwrap_or(i64::MAX).min(max_land - annulus);
    let min_hole = r.via_drill[0].unwrap_or(1);
    if min_hole > max_hole {
        return Err("Conflicting drill, diameter or annular ring limits");
    }
    if let Some(h) = r.via_drill[1] {
        r.via_drill[1] = Some(h.clamp(min_hole, max_hole));
    }
    if let Some(d) = r.via_diameter[1] {
        let h = r.via_drill[1]
            .unwrap_or_else(|| eda_model::stack::native_um(300).clamp(min_hole, max_hole));
        r.via_diameter[1] = Some(fit_land(d, h, r, max_land));
    }
    Ok(())
}
fn fit_land(d: i64, h: i64, r: &RuleSettings, max: i64) -> i64 {
    if d - h >= allowance(r) {
        return d;
    }
    // Prefer a nominal full ring when possible.
    let outer = h.saturating_add(r.annular_ring.unwrap_or(0).saturating_mul(2).max(1));
    let nominal = eda_model::stack::native_um((outer as f64 * 0.00254).round() as u32);
    if nominal.abs_diff(outer) <= 2 && nominal - h >= allowance(r) {
        nominal.min(max)
    } else {
        outer.min(max)
    }
}

pub fn size(rules: &RuleSettings, width: i64, mode: SizeMode) -> Result<(i64, i64), EngineError> {
    let mm = |v| parse_length(v, Unit::Millimeter).unwrap();
    let drill = choose(rules.via_drill, mode, mm("0.30"))?;
    let fallback = width
        .checked_mul(2)
        .ok_or(EngineError::InvalidGeometry)?
        .max(mm("0.60"));
    let diameter = choose(rules.via_diameter, mode, fallback)?;
    let max = rules.via_diameter[2].unwrap_or(i64::MAX);
    let drill = drill.min(max - allowance(rules));
    let diameter = fit_land(diameter, drill, rules, max);
    validate(rules, diameter, drill)?;
    Ok((diameter, drill))
}

/// Choose physical drill and diameter before projecting onto the routing grid.
/// A one-tick tolerance used by legacy native lands must not undersize a
/// nanometre-defined ring.
pub fn precise_size(
    r: &physical::Effective,
    width: i64,
    mode: SizeMode,
) -> Result<(Microns, Microns), EngineError> {
    let (d, h) = size(&r.settings, width, mode)?;
    let index = match mode {
        SizeMode::Minimum => 0,
        SizeMode::Preferred => 1,
        SizeMode::Maximum => 2,
    };
    let select = |row: usize, n: i64| {
        let limits = r.sizes[row];
        let v = limits[index]
            .or(limits[1])
            .filter(|v| v.native() == n)
            .unwrap_or_else(|| scalar(n, None));
        v.max(limits[0].unwrap_or_default())
            .min(limits[2].unwrap_or(v.max(limits[0].unwrap_or_default())))
    };
    let mut hole = select(2, h);
    let mut land = select(1, d);
    let diff = (2 * r.ring.unwrap_or_default().nm()).max(1);
    if let Some(max) = r.sizes[1][2] {
        hole = hole.min(Microns::from_nm(max.nm().saturating_sub(diff)).unwrap());
    }
    land = land.max(Microns::from_nm(hole.nm() + diff).ok_or(EngineError::InvalidGeometry)?);
    validate_exact(r, land, hole)?;
    Ok((land, hole))
}

fn violation(rules: &RuleSettings, diameter: i64, drill: i64) -> Option<(i64, i64, &'static str)> {
    for (value, limits, description) in [
        (
            diameter,
            rules.via_diameter,
            "Via diameter outside routing limits",
        ),
        (drill, rules.via_drill, "Via drill outside routing limits"),
    ] {
        if let Some(limit) = limits[0]
            .filter(|&lo| value < lo)
            .or_else(|| limits[2].filter(|&hi| value > hi))
        {
            return Some((value, limit, description));
        }
    }
    None
}

pub fn validate(rules: &RuleSettings, diameter: i64, drill: i64) -> Result<(), EngineError> {
    if drill <= 0 || drill >= diameter {
        return Err(EngineError::SlideBlocked(
            "Via diameter must exceed a positive drill",
        ));
    }
    if let Some((_, _, message)) = violation(rules, diameter, drill) {
        return Err(EngineError::SlideBlocked(message));
    }
    if rules.minimum_hole.is_some_and(|v| drill < v)
        || rules.maximum_hole.is_some_and(|v| drill > v)
    {
        return Err(EngineError::SlideBlocked(
            "Via drill outside hole size limits",
        ));
    }
    if rules
        .annular_ring
        .is_some_and(|ring| (diameter - drill) / 2 + 1 < ring)
    {
        return Err(EngineError::SlideBlocked("Via annular ring is too small"));
    }
    Ok(())
}

/// Check span-specific annuli as well as the nominal routing diameter.
pub fn validate_span(
    state: &ProjectState,
    mask: u64,
    rules: &RuleSettings,
    diameter: i64,
    drill: i64,
) -> Result<(), EngineError> {
    validate(rules, diameter, drill)?;
    let b = &state.pcb.board;
    if let Some(ty) = b.via_type(if mask == b.mask() { 3 } else { mask }) {
        for (_, d) in &ty.lands_um {
            validate(rules, eda_model::stack::native_um(*d), drill)?;
        }
    }
    Ok(())
}

pub(crate) fn placed_settings(state: &ProjectState, v: &eda_model::Via) -> RuleSettings {
    let board = &state.pcb.board;
    physical::resolve_process(
        state,
        v.net_id,
        board.expand(v.layer_mask),
        &constraints(state),
        board.laser(v),
    )
    .settings
}

fn exact_violation(
    r: &physical::Effective,
    diameter: Microns,
    drill: Microns,
) -> Option<(Microns, Microns, &'static str)> {
    for (value, limits, message) in [
        (diameter, r.sizes[1], "Via diameter outside routing limits"),
        (drill, r.sizes[2], "Via drill outside routing limits"),
    ] {
        if let Some(limit) = limits[0]
            .filter(|&v| value < v)
            .or_else(|| limits[2].filter(|&v| value > v))
        {
            return Some((value, limit, message));
        }
    }
    None
}
pub fn validate_exact(
    r: &physical::Effective,
    diameter: Microns,
    drill: Microns,
) -> Result<(), EngineError> {
    if let Some((_, _, msg)) = exact_violation(r, diameter, drill) {
        return Err(EngineError::SlideBlocked(msg));
    }
    if diameter <= drill
        || drill.nm() == 0
        || r.ring
            .is_some_and(|v| diameter.nm() - drill.nm() < 2 * v.nm())
    {
        return Err(EngineError::SlideBlocked("Via annular ring is too small"));
    }
    Ok(())
}

pub(super) fn inspect(state: &ProjectState, rules: &RuleSettings, findings: &mut Vec<Finding>) {
    let board = &state.pcb.board;
    let free = board
        .primitives
        .iter()
        .filter(|o| o.kind == eda_model::primitive::Kind::Via)
        .map(|o| {
            (
                o.id,
                o.points[0],
                Id::nil(),
                scalar(o.width, o.width_nm),
                scalar(o.drill, o.drill_nm),
                o.via_mask(board),
                o.via_micro,
                o.via_protection
                    .and_then(|_| board.via_type(o.via_mask(board))),
            )
        });
    let routed = state.pcb.vias.iter().map(|v| {
        (
            v.id,
            v.position,
            v.net_id,
            scalar(v.diameter, v.diameter_nm),
            scalar(v.drill, v.drill_nm),
            v.layer_mask,
            board.laser(v),
            board.via_type(v.layer_mask),
        )
    });
    for (id, position, net, diameter, drill, span, laser, ty) in free.chain(routed) {
        let effective = physical::resolve_process(state, net, board.expand(span), rules, laser);
        let mut lands = std::iter::once(diameter).chain(
            ty.into_iter()
                .flat_map(|t| &t.lands_um)
                .map(|(_, d)| Microns::whole(*d)),
        );
        if let Some((actual, required, why)) =
            lands.find_map(|d| exact_violation(&effective, d, drill))
        {
            let mut hit = measured_finding(
                "DRC_ROUTING_VIA_STYLE",
                state.pcb.id,
                vec![id],
                actual.native() as f64,
                required.native(),
                &format!(
                    "{why} · {} mm {} {} mm",
                    actual.mm(),
                    if actual < required { "<" } else { ">" },
                    required.mm()
                ),
            );
            hit.dimensions_pm = Some([actual, required].map(|v| v.nm() as i64 * 1000));
            let mut source = effective.sources[if why.contains("drill") { 2 } else { 1 }]
                [if actual < required { 0 } else { 2 }];
            if why.contains("drill")
                && actual < required
                && effective.settings.minimum_hole == Some(required.native())
            {
                source = None;
            }
            super::physical::explain(&mut hit, &state.pcb, source);
            hit.position = Some(position);
            findings.push(hit);
        }
    }
}

// Check each bound independently. The routing style DRC reports only the
// first failure per via, which could otherwise mask a new drill violation.
pub(crate) fn guard_resize(
    before: &ProjectState,
    after: &ProjectState,
    ids: &[Id],
) -> Result<(), EngineError> {
    let bad =
        EngineError::SlideBlocked("Via resize would introduce or worsen a design rule violation");
    let old_rules = constraints(before);
    let rules = constraints(after);
    let deficits = |s: &ProjectState, v: &eda_model::Via, base: &RuleSettings| {
        let r = physical::resolve_process(
            s,
            v.net_id,
            s.pcb.board.expand(v.layer_mask),
            base,
            s.pcb.board.laser(v),
        );
        let diameter = scalar(v.diameter, v.diameter_nm).nm();
        let drill = scalar(v.drill, v.drill_nm).nm();
        let (small, large) = s
            .pcb
            .board
            .via_type(v.layer_mask)
            .into_iter()
            .flat_map(|t| &t.lands_um)
            .map(|(_, n)| Microns::whole(*n).nm())
            .fold((diameter, diameter), |(lo, hi), x| (lo.min(x), hi.max(x)));
        let low = |v: u64, m: Option<Microns>| m.map_or(0, |n| n.nm().saturating_sub(v));
        let high = |v: u64, m: Option<Microns>| m.map_or(0, |n| v.saturating_sub(n.nm()));
        [
            low(small, r.sizes[1][0]),
            high(large, r.sizes[1][2]),
            low(drill, r.sizes[2][0]),
            high(drill, r.sizes[2][2]),
            (drill + 2 * r.ring.unwrap_or_default().nm()).saturating_sub(small),
        ]
    };
    for v in after.pcb.vias.iter().filter(|v| ids.contains(&v.id)) {
        let old = before
            .pcb
            .vias
            .iter()
            .find(|o| o.id == v.id)
            .ok_or(EngineError::UnknownId)?;
        if old.locked && v != old {
            return Err(crate::copper_lock::LOCKED);
        }
        if deficits(before, old, &old_rules)
            .into_iter()
            .zip(deficits(after, v, &rules))
            .any(|(a, b)| b > a)
        {
            return Err(bad);
        }
    }
    crate::route_edit::preserve(before, after, ids, &HashMap::new())?;
    let affected = |f: &Finding| {
        f.rule_id != "DRC_ROUTING_VIA_STYLE"
            && (f.rule_id != "DRC_VIA_LAMINATION" || f.severity == eda_model::Severity::Error)
            && f.object_ids.iter().any(|id| ids.contains(id))
    };
    let deficit = |f: &Finding| {
        f.dimensions_pm.map(|[a, b]| a.abs_diff(b)).or_else(|| {
            f.measured
                .zip(f.required)
                .map(|(x, y)| x.abs_diff(y).saturating_mul(2540))
        })
    };
    let mut existing: Vec<_> = drc(before).into_iter().filter(affected).collect();
    for hit in drc(after).into_iter().filter(affected) {
        let Some((i, _)) = existing
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                f.rule_id == hit.rule_id
                    && f.object_ids == hit.object_ids
                    && f.required == hit.required
                    && deficit(f) >= deficit(&hit)
            })
            .min_by_key(|(_, f)| deficit(f))
        else {
            return Err(bad);
        };
        existing.swap_remove(i);
    }
    Ok(())
}
