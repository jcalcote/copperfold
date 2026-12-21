//! Schematic requirements and their separately owned PCB snapshots.
use crate::{
    EngineError, checks,
    commands::{Command, apply},
};
use eda_model::{Constraint, Id, ProjectState, Unit};

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub use eda_model::requirements::{GROUP, Group, WIDTH, group, number, scoped};
/// A name may change. A split, merge or changed pin set needs explicit review.
pub fn nets(s: &ProjectState) -> BTreeMap<Id, String> {
    crate::connectivity::compile(s)
        .into_iter()
        .filter_map(|n| {
            if n.pins.is_empty() || n.names.len() != 1 {
                return None;
            }
            let mut pins = n
                .pins
                .iter()
                .map(|p| (p.component_id, p.symbol_pin_id))
                .collect::<Vec<_>>();
            pins.sort();
            let mut h = Sha256::new();
            for (a, b) in pins {
                h.update(a.as_bytes());
                h.update(b.as_bytes());
            }
            Some((
                Id::from_bytes(h.finalize()[..16].try_into().unwrap()),
                n.names[0].clone(),
            ))
        })
        .collect()
}
/// Implicit width when no individual net or class minimum applies.
pub fn inherited_minimum(s: &ProjectState, name: &str, project: Option<i64>) -> i64 {
    let defaults = eda_model::RuleSettings::default();
    if project.is_none()
        && let Some(imported) = &s.pcb.board.pours.imported_rules
    {
        return imported.min_track;
    }
    if (project.is_none()
        || s.manifest.managed().is_none()
        || s.manifest
            .extensions
            .contains_key("extension.legacy_power_width"))
        && matches!(name, "VIN12" | "VIN_FUSED" | "+5V")
    {
        defaults.power_track_width
    } else {
        project.unwrap_or(defaults.default_track_width)
    }
}
fn validate_groups(s: &ProjectState, board: bool) -> Result<(), String> {
    eda_model::requirements::native(s)?;
    if board {
        return Ok(());
    }
    let map = nets(s);
    // Legacy net cells refer to PCB ids. Project them into the same namespace
    // as compiled cells before checking duplicate ownership and inherited limits.
    let mut rows = s.manifest.constraints.clone();
    for row in rows.iter_mut().filter(|c| c.scope_kind == "net") {
        if let Some(name) = s
            .pcb
            .nets
            .iter()
            .find(|n| n.id == row.scope_id)
            .map(|n| &n.name)
            && let Some((&id, _)) = map.iter().find(|(_, v)| *v == name)
        {
            row.scope_id = id;
        }
    }
    eda_model::requirements::validate(&rows, s.manifest.managed(), None, Some(map.clone()))?;
    let defaults = WIDTH.map(|key| {
        rows.iter()
            .find(|c| c.scope_kind == "project" && c.rule_id == key)
            .and_then(number)
    });
    for (id, name) in map.into_iter().chain([(Id::nil(), "All Nets".into())]) {
        let cells = scoped(&rows, id)?;
        let mut limits = [0, 1, 2].map(|i| cells[i].as_ref().map(|v| v.0).or(defaults[i]));
        limits[0] = Some(
            cells[0]
                .as_ref()
                .map_or_else(|| inherited_minimum(s, &name, defaults[0]), |v| v.0),
        );
        if !limits.into_iter().flatten().is_sorted() {
            return Err(format!(
                "{name}: minimum, preferred and maximum widths conflict {limits:?}"
            ));
        }
    }
    Ok(())
}
pub fn board(s: &ProjectState) -> Result<(), String> {
    validate_groups(s, true)?;
    let base = checks::constraints(s);
    for n in &s.pcb.nets {
        let mask = s.pcb.board.mask();
        for bit in s
            .pcb
            .board
            .layers()
            .into_iter()
            .map(|layer| layer.bit())
            .chain([mask])
        {
            let effective = checks::physical::resolve(s, n.id, bit, &base);
            let r = effective.settings;
            if (r.via_diameter.iter().any(Option::is_some)
                || r.via_drill[1].is_some()
                || r.via_drill[2].is_some())
                && let Err(reason) = checks::via::size(
                    &r,
                    crate::planning::route_width(&r),
                    checks::via::SizeMode::Preferred,
                )
            {
                return Err(format!(
                    "{}: {reason} · diameter {:?} · drill {:?} · PCB rules {:?}",
                    n.name,
                    r.via_diameter,
                    r.via_drill,
                    effective.sources[1..]
                        .iter()
                        .flatten()
                        .flatten()
                        .map(|&j| &s.pcb.board.routing.rules[j].name)
                        .collect::<Vec<_>>()
                ));
            }

            for (i, cells) in [
                [
                    Some(r.default_track_width),
                    r.preferred_track_width,
                    r.maximum_track_width,
                ],
                r.via_diameter,
                r.via_drill,
            ]
            .into_iter()
            .enumerate()
            {
                if !cells.into_iter().flatten().is_sorted() {
                    return Err(format!(
                        "{}: conflicting {} limits {cells:?} · PCB rules {:?}",
                        n.name,
                        ["width", "via", "hole"][i],
                        effective.sources[i].map(|j| j.map(|j| &s.pcb.board.routing.rules[j].name))
                    ));
                }
            }
        }
    }
    Ok(())
}
pub fn validate_source(s: &ProjectState) -> Result<(), String> {
    validate_groups(s, false)?;
    let mut trial = s.clone();
    trial.manifest.constraints.clear();
    for c in &s.manifest.constraints {
        if c.rule_id == GROUP
            || matches!(
                c.rule_id.as_str(),
                "TESTPOINT_FAB_STYLE"
                    | "TESTPOINT_ASSY_STYLE"
                    | "TESTPOINT_FAB_USAGE"
                    | "TESTPOINT_ASSY_USAGE"
            )
        {
            continue;
        }
        let unit = match c.unit.as_str() {
            "mm" => Unit::Millimeter,
            "mil" => Unit::Mil,
            _ => return Err(format!("Unsupported units for {}", c.rule_id)),
        };
        apply(
            &mut trial,
            Command::SetConstraint {
                scope_kind: c.scope_kind.clone(),
                scope_id: c.scope_id,
                rule_id: c.rule_id.clone(),
                value: c.value.clone(),
                unit,
            },
        )
        .map_err(|e| format!("{}: {e}", c.rule_id))?;
    }
    Ok(())
}
pub fn replace(s: &mut ProjectState, rows: Vec<Constraint>) -> Result<(), EngineError> {
    let probes = |v: &[Constraint]| {
        v.iter()
            .filter(|c| c.rule_id.starts_with("TESTPOINT_"))
            .cloned()
            .collect::<Vec<_>>()
    };
    if s.manifest.managed().is_none() || probes(&rows) != probes(&s.manifest.constraints) {
        return Err(EngineError::InvalidGeometry);
    }
    let mut next = s.clone();
    next.manifest.constraints = rows;
    validate_source(&next).map_err(EngineError::Signal)?;
    eda_format::project_io::validate_project(&next)
        .map_err(|e| EngineError::Signal(e.to_string()))?;
    s.manifest.constraints = next.manifest.constraints;
    s.manifest.mark_constraints_saved();
    Ok(())
}
pub fn compatible(s: &ProjectState) -> Result<(), String> {
    validate_source(s)?;
    let mut target = s.clone();
    target.manifest.constraints = s.pcb.applied_constraints.clone();
    target.manifest.constraints.retain(|c| c.rule_id != GROUP);
    validate_source(&target)?;
    board(s)
}
