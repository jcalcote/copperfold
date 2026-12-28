//! Schematic requirements and their separately owned PCB snapshots.
use crate::{
    EngineError, checks,
    commands::{Command, apply},
};
use eda_model::{Constraint, Id, ProjectState, Unit};

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub use eda_model::requirements::{
    GROUP, Group, SET, Stack, WIDTH, Width, definition, group, number, project_cells, scoped,
    scoped_on, valid_width,
};
/// A name may change. A split, merge or changed pin set needs explicit review.
pub fn nets(s: &ProjectState) -> BTreeMap<Id, String> {
    net_members(s)
        .map(|(id, n)| (id, n.names[0].clone()))
        .collect()
}
/// Resolve a physical source row and its compiled connectivity together.
pub fn net_members(
    s: &ProjectState,
) -> impl Iterator<Item = (Id, crate::connectivity::CompiledNet)> + use<> {
    crate::connectivity::board_nets(s)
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
            Some((Id::from_bytes(h.finalize()[..16].try_into().unwrap()), n))
        })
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
        return width_ranges(
            s,
            &s.pcb.applied_constraints,
            s.pcb.nets.iter().map(|n| (n.id, n.name.clone())),
        );
    }
    let mut map = nets(s);
    // Only compiled identities may enter a group. The legacy PCB-only
    // fallback below is for scalar limits and must never bind a stale group.
    for g in s.manifest.constraints.iter().filter_map(group) {
        if g.nets.iter().any(|id| !map.contains_key(id)) {
            return Err(format!(
                "{}: membership changed or missing. Review and reassign members",
                g.name
            ));
        }
    }
    // A PCB net can have a legacy width even when its source has no single
    // compiled name. Keep it in the inheritance check under its PCB identity.
    for net in &s.pcb.nets {
        if !map.values().any(|name| name == &net.name) {
            map.insert(net.id, net.name.clone());
        }
    }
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
    width_ranges(s, &rows, map)
}

// Keep ordinary decimal entries readable, adding digits until the displayed
// millimetres resolve to the exact native width (one step is 0.00000254 mm).
pub(crate) fn width_mm(width: i64) -> String {
    let exact = i128::from(width).abs() * 254;
    for digits in 2..=6 {
        let factor = 10_i128.pow(8 - digits);
        let rounded = (exact + factor / 2) / factor;
        let scale = 10_i128.pow(digits);
        let sign = if width < 0 { "-" } else { "" };
        let text = format!(
            "{sign}{}.{:0precision$}",
            rounded / scale,
            rounded % scale,
            precision = digits as usize
        );
        if eda_model::units::parse_length(&text, Unit::Millimeter) == Ok(width) {
            return text;
        }
    }
    unreachable!("Six decimal places distinguish adjacent native widths")
}

#[test]
fn width_display_preserves_neighbouring_values() {
    assert_eq!(width_mm(236220), "0.60");
    assert_eq!(width_mm(216535), "0.55");
    for value in [1, 236219, 236220, 236221, i64::MAX] {
        assert_eq!(
            eda_model::units::parse_length(&width_mm(value), Unit::Millimeter),
            Ok(value)
        );
    }
}

fn width_ranges(
    s: &ProjectState,
    rows: &[Constraint],
    map: impl IntoIterator<Item = (Id, String)>,
) -> Result<(), String> {
    let mut layers = vec![None];
    for g in rows.iter().filter_map(group) {
        for (l, _) in g.layers {
            if !layers.contains(&Some(l)) {
                layers.push(Some(l))
            }
        }
    }
    for (id, name) in map.into_iter().chain([(Id::nil(), "All Nets".into())]) {
        for &layer in &layers {
            let defaults = project_cells(rows, layer).map(|v| v.map(|v| v.0));
            let cells = scoped_on(rows, id, layer)?;
            let mut limits = [0, 1, 2].map(|i| cells[i].as_ref().map(|v| v.0).or(defaults[i]));
            limits[0] = Some(
                cells[0]
                    .as_ref()
                    .map_or_else(|| inherited_minimum(s, &name, defaults[0]), |v| v.0),
            );
            if !limits.into_iter().flatten().is_sorted() {
                let values = ["minimum", "preferred", "maximum"]
                    .into_iter()
                    .zip(limits)
                    .filter_map(|(label, width)| {
                        width.map(|v| format!("{label} {} mm", width_mm(v)))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let face = layer.map_or(String::new(), |l| format!(" · {}", s.pcb.board.title(l)));
                return Err(format!("{name} width conflict · {values}{face}"));
            }
        }
    }
    Ok(())
}
pub fn board(s: &ProjectState) -> Result<(), String> {
    board_conflict(s).map_err(|(_, msg)| msg)
}
pub(crate) fn board_conflict(s: &ProjectState) -> Result<(), (&'static str, String)> {
    validate_groups(s, true).map_err(|msg| ("DRC_TRACK_WIDTH", msg))?;
    let base = checks::constraints(s);
    let b = &s.pcb.board;
    let mut scopes = std::collections::BTreeSet::from([(b.mask(), false)]);
    scopes.extend(b.layers().into_iter().map(|l| (l.bit(), false)));
    for row in &b.stack {
        for ty in &row.via_types {
            if let Some(mask) = b.span(row.layer, ty.end) {
                scopes.insert((b.expand(mask), ty.micro));
            }
        }
    }
    scopes.extend(
        s.pcb
            .vias
            .iter()
            .map(|v| (b.expand(v.layer_mask), b.laser(v))),
    );
    // A free stroke has no inherited net identity. Validate only the
    // foils used by actual strokes, and the span of actual free vias.
    let free: std::collections::BTreeSet<_> = b
        .primitives
        .iter()
        .filter(|o| o.net_id.is_none())
        .filter_map(|o| {
            if o.stroke() && o.layers() != 0 {
                Some((o.layers(), false))
            } else if o.kind == eda_model::primitive::Kind::Via {
                Some((b.expand(o.via_mask(b)), o.via_micro))
            } else {
                None
            }
        })
        .collect();
    for (id, name, contexts) in s
        .pcb
        .nets
        .iter()
        .map(|n| (n.id, n.name.as_str(), &scopes))
        .chain([(Id::nil(), "No Net", &free)])
    {
        for &(mask, laser) in contexts {
            let effective = checks::physical::resolve_process(s, id, mask, &base, laser);
            if let Some((rule, reason)) = effective.conflict {
                if id.is_nil() && mask.count_ones() == 1 && rule != "DRC_TRACK_WIDTH" {
                    continue;
                }
                let layers = b
                    .layers()
                    .into_iter()
                    .filter(|l| l.bit() & mask != 0)
                    .map(|l| b.title(l))
                    .collect::<Vec<_>>()
                    .join(", ");
                let profile = b
                    .routing
                    .active
                    .as_ref()
                    .map_or(String::new(), |n| format!(" · Profile {n}"));
                return Err((rule, format!("{name} · {layers} · {reason}{profile}")));
            }
        }
    }
    Ok(())
}
pub fn validate_source(s: &ProjectState) -> Result<(), String> {
    if s.manifest.managed().is_none() {
        return width_ranges(
            s,
            &s.manifest.constraints,
            s.pcb.nets.iter().map(|n| (n.id, n.name.clone())),
        );
    }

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
