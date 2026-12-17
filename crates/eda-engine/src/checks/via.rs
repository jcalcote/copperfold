//! Applied routing-via limits, shared by placement, previews and batch DRC.
use super::*;
use crate::EngineError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeMode {
    Minimum,
    Preferred,
    Maximum,
}

pub const RULES: [&str; 6] = [
    "VIA_DIAMETER_MIN",
    "VIA_DIAMETER_PREFERRED",
    "VIA_DIAMETER_MAX",
    "VIA_DRILL_MIN",
    "VIA_DRILL_PREFERRED",
    "VIA_DRILL_MAX",
];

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

pub(super) fn inspect(state: &ProjectState, rules: &RuleSettings, findings: &mut Vec<Finding>) {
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
