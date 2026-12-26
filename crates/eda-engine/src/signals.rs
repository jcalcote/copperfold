//! Pair intent, transfer and coupled edits. Only normal tracks and vias are manufactured.
mod measure;
mod route;
mod swap;
pub use swap::{Suggestion, groups, suggestions};
pub(crate) use swap::{check_assignment, check_gates};
pub mod pattern;
pub mod timing;
mod tune;
use crate::{
    EngineError,
    commands::ApplyEffects,
    eco::{self, EcoOperation, EcoProposal, EcoRow},
};
use eda_model::{
    Id, Layer, Pcb, ProjectState,
    signals::{Directive, Pair, Plan, Rule},
};
pub use measure::{Report, reports};
pub use route::{Bundle, Lane, Mode, dimensions, pair_lanes, terminals};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
pub(crate) use tune::staged_target;
pub use tune::{Tune, automatic_target, tuning_targets};
type Result<T> = std::result::Result<T, EngineError>;
fn invalid(reason: &str) -> EngineError {
    EngineError::Signal(reason.to_string())
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    ReverseGateSwap {
        component: Id,
    },
    ApproveSwap {
        component: Id,
        proposal: String,
        first: Vec<Id>,
        second: Vec<Id>,
        parts: bool,
        reviewed: bool,
    },
    SwapGroups {
        symbol: Id,
        instance: Option<Id>,
        groups: Option<eda_model::signals::SwapGroups>,
    },
    EnableSwapping {
        component: Id,
        enabled: bool,
    },
    SwapParts {
        first: Id,
        second: Id,
        reviewed: bool,
    },
    Timing {
        plan: eda_model::timing::Plan,
    },
    PlacePattern {
        tune: Tune,
        profile: eda_model::tuning::Profile,
    },
    RevisePattern {
        id: Id,
        profile: eda_model::tuning::Profile,
        layer: Option<Layer>,
    },
    PatternStyle {
        ids: Vec<Id>,
        style: eda_model::tuning::Style,
        layer: Option<Layer>,
    },
    RemovePattern {
        id: Id,
    },
    ExplodePattern {
        id: Id,
    },
    Tune {
        tune: Tune,
    },
    Directives {
        sheet: Id,
        pairs: Vec<Directive>,
    },
    Configure {
        plan: Plan,
    },
    Route {
        bundle: Bundle,
    },
    Swap {
        first: Vec<Id>,
        second: Vec<Id>,
        reviewed: bool,
    },
}
pub fn discover(p: &Pcb, pos: &str, neg: &str) -> Vec<Pair> {
    let mut found = Vec::new();
    if pos.is_empty() || neg.is_empty() || pos == neg {
        return found;
    }
    let mut used: HashSet<_> = p.board.signals.pairs.iter().flat_map(Pair::nets).collect();
    for a in &p.nets {
        let Some(name) = a.name.strip_suffix(pos) else {
            continue;
        };
        if name.is_empty()
            || used.contains(&a.id)
            || p.nets.iter().filter(|n| n.name == a.name).count() != 1
        {
            continue;
        }
        let wanted = format!("{name}{neg}");
        let mut candidates = p.nets.iter().filter(|n| n.name == wanted);
        if let Some(b) = candidates.next()
            && candidates.next().is_none()
            && !used.contains(&b.id)
        {
            used.extend([a.id, b.id]);
            found.push(Pair {
                name: name.into(),
                positive: a.id,
                negative: b.id,
                class: String::new(),
                schematic: false,
            });
        }
    }
    found
}
fn text(s: &str) -> bool {
    !s.trim().is_empty() && s.trim() == s && s.len() <= 160 && !s.chars().any(char::is_control)
}
pub fn effective(p: &Pcb, plan: &Plan, pair: &Pair, layer: Layer) -> Rule {
    applicable(p, plan, pair, layer).0
}
#[derive(Default)]
struct Owners {
    width: [Option<usize>; 2],
    gap: [Option<usize>; 2],
    uncoupled: Option<usize>,
}
fn applicable(p: &Pcb, plan: &Plan, pair: &Pair, layer: Layer) -> (Rule, Owners) {
    let mut owner = Owners::default();
    let mut window = false;
    let mut out = Rule::default();
    for (i, r) in plan.rules.iter().enumerate() {
        if r.layer.is_some_and(|l| l != layer)
            || (!r.pair.is_empty() && r.pair != pair.name)
            || (!r.class.is_empty() && r.class != pair.class)
            || (!r.net_class.is_empty()
                && !p.board.routing.classes.iter().any(|c| {
                    c.name == r.net_class && pair.nets().iter().all(|n| c.nets.contains(n))
                }))
        {
            continue;
        }
        for (slot, cell) in owner.width.iter_mut().zip([r.min_width_um, r.max_width_um]) {
            if cell.is_some() {
                slot.get_or_insert(i);
            }
        }
        out.min_width_um = out.min_width_um.or(r.min_width_um);
        out.max_width_um = out.max_width_um.or(r.max_width_um);
        out.width_um = out.width_um.or(r.width_um);
        if !window {
            for (slot, cell) in owner.gap.iter_mut().zip([r.min_gap_um, r.max_gap_um]) {
                if cell.is_some() {
                    slot.get_or_insert(i);
                }
            }
            window = r.kicad_window
                && [r.gap_um, r.min_gap_um, r.max_gap_um]
                    .iter()
                    .any(Option::is_some);
            out.kicad_window |= r.kicad_window;
            out.gap_um = out.gap_um.or(r.gap_um);
            out.min_gap_um = out.min_gap_um.or(r.min_gap_um);
            out.max_gap_um = out.max_gap_um.or(r.max_gap_um);
        }
        if out.uncoupled_um.is_none() && r.uncoupled_um.is_some() {
            owner.uncoupled = Some(i);
            out.uncoupled_um = r.uncoupled_um;
        }
        out.skew_um = out.skew_um.or(r.skew_um);
    }
    (out, owner)
}
pub(crate) fn validate(p: &Pcb, plan: &Plan) -> Result<()> {
    if plan.empty() {
        return Ok(());
    }
    let mut names = HashSet::new();
    let mut used = HashSet::new();
    for pair in &plan.pairs {
        if !text(&pair.name)
            || !names.insert(pair.name.to_lowercase())
            || pair
                .nets()
                .iter()
                .any(|&i| !used.insert(i) || !p.nets.iter().any(|n| n.id == i))
        {
            return Err(invalid(
                "Pairs require unique names and two distinct, unassigned PCB nets",
            ));
        }
    }
    names.clear();
    for r in &plan.rules {
        if !text(&r.name)
            || !names.insert(r.name.to_lowercase())
            || r.layer.is_some_and(|l| !p.board.signal(l))
            || (!r.net_class.is_empty()
                && !p
                    .board
                    .routing
                    .classes
                    .iter()
                    .any(|c| c.name == r.net_class))
            || [
                r.gap_um,
                r.min_gap_um,
                r.max_gap_um,
                r.width_um,
                r.min_width_um,
                r.max_width_um,
            ]
            .into_iter()
            .flatten()
            .any(|x| x == eda_model::Microns::whole(0) || x > eda_model::Microns::whole(100000))
        {
            return Err(invalid(
                "Check pair rule name, net class, signal layer and dimensions",
            ));
        }
    }
    for pair in &plan.pairs {
        for l in p.board.layers() {
            let r = effective(p, plan, pair, l);
            let low = r.min_width_um.unwrap_or(eda_model::Microns::whole(0));
            let high = r.max_width_um.unwrap_or(eda_model::Microns::MAX);
            if low > high || r.width_um.is_some_and(|w| w < low || w > high) {
                return Err(invalid("Preferred width is outside the effective bounds"));
            }
            let lo = r.min_gap_um.unwrap_or(eda_model::Microns::whole(0));
            let hi = r.max_gap_um.unwrap_or(eda_model::Microns::MAX);
            if lo > hi || r.gap_um.is_some_and(|g| g < lo || g > hi) {
                return Err(invalid(
                    "Pair gap must be within the effective minimum and maximum",
                ));
            }
        }
    }
    Ok(())
}
/// Identify directives by wire or label identity. A net rename is not a new assignment.
pub fn drawings(s: &ProjectState, sheet: Id) -> Vec<(Id, String)> {
    let mut out = vec![];
    for net in crate::connectivity::compile(s) {
        if let Some(id) = net
            .drawing_ids
            .iter()
            .find(|i| {
                s.schematic
                    .labels
                    .iter()
                    .any(|l| l.sheet_id == sheet && l.id == **i)
            })
            .or_else(|| {
                net.drawing_ids.iter().find(|i| {
                    s.schematic
                        .wires
                        .iter()
                        .any(|l| l.sheet_id == sheet && l.id == **i)
                })
            })
        {
            out.push((
                *id,
                net.names
                    .first()
                    .cloned()
                    .unwrap_or_else(|| format!("Unnamed {}", &id.to_string()[..8])),
            ))
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}
pub(crate) fn resolve(s: &ProjectState) -> Result<Vec<Pair>> {
    let mut out: Vec<_> = s
        .pcb
        .board
        .signals
        .pairs
        .iter()
        .filter(|p| !p.schematic)
        .cloned()
        .collect();
    let nets = crate::connectivity::compile(s);
    let find = |anchor: Id| -> Result<Id> {
        let net = nets
            .iter()
            .find(|n| n.drawing_ids.contains(&anchor))
            .ok_or(invalid("A pair directive has lost its wire or label"))?;
        let mut found = HashSet::new();
        for pin in &net.pins {
            let Some(source) = s
                .schematic
                .components
                .iter()
                .find(|c| c.id == pin.component_id)
            else {
                continue;
            };
            let Some(component) = s
                .pcb
                .components
                .iter()
                .find(|c| c.source_component_id == source.physical_id())
            else {
                continue;
            };
            for pad in
                eco::mapped_footprint_pads(s, pin.component_id, pin.symbol_pin_id, &pin.number)
            {
                if let Some(id) = s
                    .pcb
                    .pads
                    .iter()
                    .find(|p| p.component_id == component.id && p.footprint_pad_id == pad)
                    .and_then(|p| p.net_id)
                {
                    found.insert(id);
                }
            }
        }
        if found.len() != 1 {
            return Err(invalid(
                "A differential pair member needs one unambiguous physical net",
            ));
        }
        Ok(*found.iter().next().unwrap())
    };
    for d in s.schematic.sheets.iter().flat_map(|sh| &sh.pairs) {
        out.push(Pair {
            name: d.name.clone(),
            class: d.class.clone(),
            positive: find(d.positive)?,
            negative: find(d.negative)?,
            schematic: true,
        });
    }
    let mut plan = s.pcb.board.signals.clone();
    plan.pairs = out.clone();
    validate(&s.pcb, &plan)?;
    Ok(out)
}
pub(crate) fn propose(s: &ProjectState, proposal: &mut EcoProposal, id: Id) {
    if s.schematic.sheets.iter().all(|sh| sh.pairs.is_empty())
        && !s.pcb.board.signals.pairs.iter().any(|p| p.schematic)
    {
        return;
    }
    let mut trial = s.clone();
    let dependencies: Vec<_> = proposal
        .rows
        .iter()
        .filter(|r| {
            !matches!(
                r.operation,
                EcoOperation::UpsertConstraint { .. }
                    | EcoOperation::RemoveConstraint { .. }
                    | EcoOperation::UpdateDesignator { .. }
            )
        })
        .map(|r| r.id)
        .collect();
    eco::execute_verified(&mut trial, proposal, &dependencies);
    let (pairs, reason) = match resolve(&trial) {
        Ok(pairs) if pairs == s.pcb.board.signals.pairs => return,
        Ok(pairs) => (pairs, None),
        Err(e) => (vec![], Some(e.to_string())),
    };
    proposal.rows.push(EcoRow {
        id,
        enabled: true,
        valid: reason.is_none(),
        reason,
        dependencies,
        operation: EcoOperation::DifferentialPairs { pairs },
    });
}
pub(crate) struct Issue {
    pub objects: Vec<Id>,
    pub message: String,
    pub dimensions: Option<[i64; 2]>,
}
pub(crate) fn issues(s: &ProjectState) -> Vec<Issue> {
    reports(s)
        .into_iter()
        .flat_map(|r| {
            r.problems.into_iter().map(move |msg| {
                let message = format!("{} · {msg}", r.name);
                if let Some((objects, dimensions)) = r.details.get(&msg) {
                    return Issue {
                        objects: objects.clone(),
                        message,
                        dimensions: Some(*dimensions),
                    };
                }
                let mut ids = Vec::new();
                if matches!(msg.as_str(), measure::VIA_SPAN | measure::VIA_COUNT) {
                    // Locate opens the first object. Keep the lane tracks
                    // available after the transitions being compared.
                    ids.extend(
                        s.pcb
                            .vias
                            .iter()
                            .filter(|v| [r.positive, r.negative].contains(&v.net_id))
                            .map(|v| v.id),
                    );
                }
                ids.extend_from_slice(&r.tracks);
                Issue {
                    objects: ids,
                    message,
                    dimensions: None,
                }
            })
        })
        .collect()
}
pub fn preview(s: &ProjectState, spec: &Action) -> Result<ProjectState> {
    let mut trial = s.clone();
    apply(&mut trial, spec)?;
    Ok(trial)
}
pub(crate) fn apply(s: &mut ProjectState, spec: &Action) -> Result<ApplyEffects> {
    let ids = match spec {
        Action::ReverseGateSwap { component } => {
            crate::multipart::reverse_board_swap(s, *component)?
        }
        Action::ApproveSwap {
            component,
            reviewed,
            first,
            second,
            parts,
            ..
        } => {
            let mut original = spec.clone();
            if let Action::ApproveSwap { reviewed, .. } = &mut original {
                *reviewed = false;
            }
            if !reviewed
                || !suggestions(s, *component)?
                    .iter()
                    .any(|r| r.action == original)
            {
                return Err(invalid("Review a current, unchanged optimizer proposal"));
            }
            if !parts {
                return swap::exchange(s, first, second, true);
            }
            crate::multipart::stage_board_swap(s, first[0], second[0])?
        }
        Action::SwapGroups {
            symbol,
            instance,
            groups,
        } => return swap::configure(s, *symbol, *instance, groups.clone()),
        Action::EnableSwapping { component, enabled } => {
            let c = s
                .pcb
                .components
                .iter_mut()
                .find(|c| c.id == *component)
                .ok_or(EngineError::UnknownId)?;
            if c.pending_gate_swap.is_some() {
                return Err(invalid("Resolve the pending gate swap first"));
            }
            c.swap_enabled = Some(*enabled);
            vec![*component]
        }
        Action::SwapParts {
            first,
            second,
            reviewed,
        } => {
            if !reviewed {
                return Err(invalid("Review the proposed gate mapping"));
            }
            swap::check_pre_route_gates(s, *first, *second)?;
            crate::multipart::stage_board_swap(s, *first, *second)?
        }
        Action::Timing { plan } => {
            timing::validate(s, plan)?;
            s.pcb.board.timing = plan.clone();
            vec![s.pcb.board.id]
        }
        Action::Tune { tune } => pattern::legacy(s, tune)?,
        Action::PlacePattern { tune, profile } => pattern::place(s, tune, profile)?,
        Action::RevisePattern { id, profile, layer } => {
            pattern::edit(s, *id, Some(profile), *layer, false)?
        }
        Action::PatternStyle { ids, style, layer } => {
            if ids.len() < 2 || ids.iter().collect::<HashSet<_>>().len() != ids.len() {
                return Err(invalid("Select distinct tuning patterns"));
            }
            let mut edits = vec![];
            for id in ids {
                let g = s
                    .pcb
                    .board
                    .patterns
                    .iter()
                    .find(|p| p.id == *id)
                    .ok_or(invalid("Select existing tuning patterns"))?;
                if g.profile.shape == eda_model::tuning::Shape::Sawtooth {
                    return Err(invalid(
                        "Sawtooth has independent rounding. Select accordions and trombones for a common corner style.",
                    ));
                }
                let mut p = g.profile.clone();
                p.style = *style;
                edits.extend(pattern::edit(s, *id, Some(&p), *layer, false)?);
            }
            edits
        }
        Action::RemovePattern { id } => pattern::edit(s, *id, None, None, false)?,
        Action::ExplodePattern { id } => pattern::edit(s, *id, None, None, true)?,
        Action::Directives { sheet, pairs } => {
            let nets = crate::connectivity::compile(s);
            let mut used = HashSet::new();
            let mut names = HashSet::new();
            for d in pairs {
                if !text(&d.name) || !names.insert(d.name.to_lowercase()) {
                    return Err(invalid("Use distinct differential pair names"));
                }
                for id in [d.positive, d.negative] {
                    if !s
                        .schematic
                        .wires
                        .iter()
                        .any(|w| w.id == id && w.sheet_id == *sheet)
                        && !s
                            .schematic
                            .labels
                            .iter()
                            .any(|l| l.id == id && l.sheet_id == *sheet)
                    {
                        return Err(invalid("Select a wire or net label on this sheet"));
                    }
                    if !nets
                        .iter()
                        .position(|n| n.drawing_ids.contains(&id))
                        .is_some_and(|i| used.insert(i))
                    {
                        return Err(invalid("Use distinct connected nets for each polarity"));
                    }
                }
            }
            let sh = s
                .schematic
                .sheets
                .iter_mut()
                .find(|sh| sh.id == *sheet)
                .ok_or(EngineError::InvalidGeometry)?;
            sh.pairs = pairs.clone();
            return Ok((vec![*sheet], vec![s.schematic.id], vec![]));
        }
        Action::Configure { plan } => {
            if !plan.pairs.iter().filter(|p| p.schematic).eq(s
                .pcb
                .board
                .signals
                .pairs
                .iter()
                .filter(|p| p.schematic))
            {
                return Err(invalid(
                    "Edit schematic pairs at their source and update the PCB",
                ));
            }
            validate(&s.pcb, plan)?;
            s.pcb.board.signals = plan.clone();
            vec![s.pcb.board.id]
        }
        Action::Route { bundle } => route::install(s, bundle)?,
        Action::Swap {
            first,
            second,
            reviewed,
        } => return swap::exchange(s, first, second, *reviewed),
    };
    Ok((ids, vec![s.pcb.id], vec![]))
}
