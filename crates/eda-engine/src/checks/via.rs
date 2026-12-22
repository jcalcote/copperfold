//! Applied routing-via limits, shared by placement, previews and batch DRC.
use super::*;
use crate::EngineError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeMode {
    Minimum,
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

pub fn size(rules: &RuleSettings, width: i64, mode: SizeMode) -> Result<(i64, i64), EngineError> {
    let mm = |v| parse_length(v, Unit::Millimeter).unwrap();
    let drill = choose(rules.via_drill, mode, mm("0.30"))?;
    let fallback = width
        .checked_mul(2)
        .ok_or(EngineError::InvalidGeometry)?
        .max(mm("0.60"));
    let diameter = choose(rules.via_diameter, mode, fallback)?;
    validate(rules, diameter, drill)?;
    Ok((diameter, drill))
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
        .is_some_and(|ring| (diameter - drill) / 2 < ring)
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

pub(super) fn inspect(state: &ProjectState, rules: &RuleSettings, findings: &mut Vec<Finding>) {
    for item in state
        .pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.kind == eda_model::primitive::Kind::Via)
    {
        if let Some((actual, required, why)) = violation(rules, item.width, item.drill) {
            let mut hit = measured_finding(
                "DRC_ROUTING_VIA_STYLE",
                state.pcb.id,
                vec![item.id],
                actual as f64,
                required,
                why,
            );
            hit.position = Some(item.points[0]);
            findings.push(hit)
        }
    }
    for via in &state.pcb.vias {
        let effective = super::physical::resolve_process(
            state,
            via.net_id,
            state.pcb.board.expand(via.layer_mask),
            rules,
            state.pcb.board.laser(via),
        );
        if let Some((actual, required, why)) =
            violation(&effective.settings, via.diameter, via.drill)
        {
            let mut hit = measured_finding(
                "DRC_ROUTING_VIA_STYLE",
                state.pcb.id,
                vec![via.id],
                actual as f64,
                required,
                why,
            );
            super::physical::explain(
                &mut hit,
                &state.pcb,
                effective.sources[if why.contains("drill") { 2 } else { 1 }]
                    [if actual < required { 0 } else { 2 }],
            );
            hit.position = Some(via.position);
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
        )
        .settings;
        let low =
            |value: i64, bound: Option<i64>| bound.map_or(0, |n| n.saturating_sub(value).max(0));
        let high =
            |value: i64, bound: Option<i64>| bound.map_or(0, |n| value.saturating_sub(n).max(0));
        let (small, large) = s
            .pcb
            .board
            .via_type(v.layer_mask)
            .into_iter()
            .flat_map(|t| &t.lands_um)
            .map(|(_, d)| eda_model::stack::native_um(*d))
            .fold((v.diameter, v.diameter), |(lo, hi), x| {
                (lo.min(x), hi.max(x))
            });
        [
            low(small, r.via_diameter[0]),
            high(large, r.via_diameter[2]),
            low(v.drill, r.via_drill[0]),
            high(v.drill, r.via_drill[2]),
            low(v.drill, r.minimum_hole),
            high(v.drill, r.maximum_hole),
            low((small - v.drill) / 2, r.annular_ring),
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
    let deficit = |f: &Finding| f.measured.zip(f.required).map(|(x, y)| x.abs_diff(y));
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
