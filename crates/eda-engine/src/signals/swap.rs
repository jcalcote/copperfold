use super::*;
use crate::geometry::{copper, separation};
use eda_model::PinBinding;
pub(crate) fn check_assignment(s: &ProjectState, ids: &[Id], nets: &[Id]) -> Result<()> {
    if nets.iter().any(|id| {
        s.pcb
            .board
            .routing
            .planning
            .nets
            .get(id)
            .is_some_and(|p| p.protect)
    }) || s
        .pcb
        .board
        .timing
        .paths
        .iter()
        .flat_map(|p| &p.legs)
        .any(|l| {
            s.pcb.pads.iter().any(|p| {
                [l.start, l.end].contains(&p.id) && p.net_id.is_some_and(|n| nets.contains(&n))
            })
        })
    {
        return Err(invalid("Protected net or timing path endpoint"));
    }
    if s.pcb
        .pads
        .iter()
        .filter(|p| ids.contains(&p.id))
        .any(|pad| {
            let mut membership = s
                .pcb
                .nets
                .iter()
                .filter(|n| n.member_pad_ids.contains(&pad.id));
            membership.next().map(|n| n.id) != pad.net_id || membership.next().is_some()
        })
        || s.pcb.board.timing.pins.keys().any(|id| ids.contains(id))
    {
        return Err(invalid("Stale pad assignment or package timing data"));
    }
    Ok(())
}
fn check_pre_route(s: &ProjectState, ids: &[Id], nets: &[Id]) -> Result<()> {
    check_assignment(s, ids, nets)?;
    let shapes = copper(s);
    if ids
        .iter()
        .any(|id| !shapes.iter().any(|p| p.object_id == *id))
    {
        return Err(invalid("Missing copper shape for swap pad"));
    }
    if shapes
        .iter()
        .filter(|p| ids.contains(&p.object_id))
        .any(|p| {
            shapes.iter().any(|q| {
                p.object_id != q.object_id
                    && p.layers & q.layers != 0
                    && separation(p.shape, q.shape) == 0.
            })
        })
        || !s.pcb.board.pours.polygons.is_empty()
        || s.pcb
            .board
            .stack
            .iter()
            .any(|r| r.plane.is_some_and(|n| nets.contains(&n)))
        || !s.pcb.board.fixed_copper.is_empty()
    {
        return Err(invalid(
            "Swap before routing or adding pours and fixed copper",
        ));
    }
    Ok(())
}
pub(super) fn check_pre_route_gates(s: &ProjectState, first: Id, second: Id) -> Result<()> {
    let ids = crate::multipart::gate_pads(s, first, second, false)?.concat();
    let nets: Vec<_> = s
        .pcb
        .pads
        .iter()
        .filter(|p| ids.contains(&p.id))
        .filter_map(|p| p.net_id)
        .collect();
    if nets.iter().any(|n| {
        s.pcb
            .board
            .signals
            .pairs
            .iter()
            .any(|p| p.nets().contains(n))
    }) {
        return Err(invalid(
            "Swap declared pairs together using ordered P/N groups",
        ));
    }
    check_pre_route(s, &ids, &nets)
}
/// A reviewed exchange is deliberately restricted to a single unpacked component.
/// Update its explicit pin bindings in the same transaction as the PCB assignment.
pub(super) fn exchange(
    s: &mut ProjectState,
    a: &[Id],
    b: &[Id],
    reviewed: bool,
) -> Result<ApplyEffects> {
    let ids: Vec<_> = a.iter().chain(b).copied().collect();
    if !reviewed
        || a.len() != b.len()
        || !(1..=2).contains(&a.len())
        || ids.iter().collect::<HashSet<_>>().len() != ids.len()
    {
        return Err(invalid(
            "Review one compatible pin or two ordered P/N pins per side",
        ));
    }
    let pads = ids
        .iter()
        .map(|&id| {
            s.pcb
                .pads
                .iter()
                .find(|p| p.id == id)
                .cloned()
                .ok_or(invalid("Unknown swap pad"))
        })
        .collect::<Result<Vec<_>>>()?;
    let comp = s
        .pcb
        .components
        .iter()
        .find(|c| c.id == pads[0].component_id)
        .ok_or(EngineError::InvalidGeometry)?;
    let logical = s
        .schematic
        .components
        .iter()
        .find(|c| c.id == comp.source_component_id && c.package_id.is_none())
        .ok_or(invalid("Use gate swap for multipart packages"))?;
    if logical.part_options.locked || logical.part_options.lock_part {
        return Err(invalid("Unlock the schematic component before swapping"));
    }
    if comp.pending_gate_swap.is_some()
        || s.schematic
            .sheets
            .iter()
            .flat_map(|sh| &sh.symbols)
            .any(|sym| sym.child == logical.sheet_id && sym.channel.is_some())
        || pads
            .iter()
            .any(|p| p.component_id != comp.id || p.net_id.is_none())
    {
        return Err(invalid("Select assigned pads on one independent package"));
    }
    let nets: Vec<_> = pads.iter().filter_map(|p| p.net_id).collect();
    if nets.iter().collect::<HashSet<_>>().len() != nets.len() {
        return Err(invalid("Choose different nets"));
    }
    if a.len() == 2
        && nets.iter().any(|n| {
            s.pcb
                .pads
                .iter()
                .filter(|p| p.component_id == comp.id && p.net_id == Some(*n))
                .count()
                != 1
        })
    {
        return Err(invalid("Ambiguous pair assignment"));
    }
    for half in nets.chunks(a.len()) {
        let mut matching = s
            .pcb
            .board
            .signals
            .pairs
            .iter()
            .filter(|p| p.nets().iter().any(|id| half.contains(id)));
        let pair = matching.next();
        if matching.next().is_some()
            || (a.len() == 1 && pair.is_some())
            || (a.len() == 2 && !pair.is_some_and(|p| p.nets() == half))
        {
            return Err(invalid(
                "Swap differential pairs as ordered positive and negative groups",
            ));
        }
    }
    if comp.swap_enabled == Some(false) {
        return Err(invalid("Swapping disabled on PCB"));
    }
    check_pre_route(s, &ids, &nets)?;
    let sym = s
        .symbols
        .symbols
        .iter()
        .find(|x| x.id == logical.symbol_id)
        .ok_or(EngineError::MissingLibraryObject)?;
    let mut pins = vec![];
    for pad in &pads {
        let candidates: Vec<_> = sym
            .pins
            .iter()
            .filter(|pin| {
                eco::mapped_footprint_pads(s, logical.id, pin.id, &pin.number)
                    .contains(&pad.footprint_pad_id)
            })
            .collect();
        if candidates.len() != 1
            || candidates[0].hidden
            || candidates[0].shared
            || !candidates[0].additional_pad_numbers.is_empty()
            || eco::mapped_footprint_pad(s, logical.id, candidates[0].id, &candidates[0].number)
                .is_none()
        {
            return Err(invalid("Need an unambiguous visible pin mapping"));
        }
        if s.schematic
            .bindings
            .iter()
            .filter(|b| b.component_id == logical.id && b.symbol_pin_id == candidates[0].id)
            .count()
            > 1
        {
            return Err(invalid("Ambiguous pin bindings"));
        }
        pins.push(candidates[0]);
    }
    if let Some(g) = groups(s, logical) {
        if g.pins
            .keys()
            .any(|id| !sym.pins.iter().any(|p| p.id == *id))
        {
            return Err(invalid("Review stale swap groups after symbol changes"));
        }
        let mut label = None;
        for pin in &pins {
            let v = g
                .pins
                .get(&pin.id)
                .map(|p| if a.len() == 1 { &p.pin } else { &p.pair });
            if v.is_none_or(|v| !text(v)) || label.is_some() && label != v {
                return Err(invalid(
                    "Choose pins declared in the same nonempty swap group",
                ));
            }
            label = v;
        }
    } else if comp.swap_enabled == Some(true) {
        return Err(invalid("Configure swap groups first"));
    }
    let role = |p: &eda_model::Pin| {
        sym.active_function(p, &logical.part_options)
            .map_or(p.electrical_type, |f| f.electrical_type)
    };
    for i in 0..a.len() {
        if role(pins[i]) != role(pins[i + a.len()]) {
            return Err(invalid("Pin electrical types differ"));
        }
    }
    for (i, pin) in pins.iter().enumerate() {
        let target = &pads[(i + a.len()) % pads.len()];
        if let Some(x) = s
            .schematic
            .bindings
            .iter_mut()
            .find(|x| x.component_id == logical.id && x.symbol_pin_id == pin.id)
        {
            x.footprint_pad_id = target.footprint_pad_id
        } else {
            s.schematic.bindings.push(PinBinding {
                id: Id::new_v4(),
                component_id: logical.id,
                symbol_pin_id: pin.id,
                footprint_pad_id: target.footprint_pad_id,
            })
        }
        s.pcb
            .pads
            .iter_mut()
            .find(|p| p.id == target.id)
            .unwrap()
            .net_id = pads[i].net_id;
        // These references name logical terminals, which move with the net.
        if let Some(intent) = s.pcb.board.routing.planning.nets.get_mut(&nets[i]) {
            if let Some(role) = intent.roles.remove(&pads[i].id) {
                intent.roles.insert(target.id, role);
            }
            for id in intent
                .order
                .iter_mut()
                .chain(intent.from_to.iter_mut().flatten())
            {
                if *id == pads[i].id {
                    *id = target.id;
                }
            }
        }
        for net in &mut s.pcb.nets {
            if net.id == nets[i] {
                for member in &mut net.member_pad_ids {
                    if *member == pads[i].id {
                        *member = target.id
                    }
                }
                net.member_pad_ids.sort();
            }
        }
    }
    s.pcb
        .board
        .routing
        .planning
        .validate(&s.pcb)
        .map_err(invalid)?;
    if eco::propose(s, eda_model::ProjectRevision::new_session())
        .rows
        .iter()
        .any(|row| {
            matches!(
                row.operation,
                EcoOperation::UpsertNet { .. }
                    | EcoOperation::ReviewNets { .. }
                    | EcoOperation::RemoveNet { .. }
                    | EcoOperation::UpdateFootprint { .. }
                    | EcoOperation::DifferentialPairs { .. }
            )
        })
    {
        return Err(invalid(
            "Schematic and PCB assignments disagree. Resolve pending connectivity changes before swapping",
        ));
    }
    Ok((ids, vec![s.schematic.id, s.pcb.id], vec![]))
}

use eda_model::{Component, signals::SwapGroups};
pub fn groups<'a>(s: &'a ProjectState, c: &'a Component) -> Option<&'a SwapGroups> {
    c.part_options
        .swap_groups
        .as_deref()
        .or_else(|| s.symbols.swap_groups.get(&c.symbol_id))
}
pub(super) fn configure(
    s: &mut ProjectState,
    symbol: Id,
    instance: Option<Id>,
    groups: Option<SwapGroups>,
) -> Result<ApplyEffects> {
    let sym = s
        .symbols
        .symbols
        .iter()
        .find(|x| x.id == symbol)
        .ok_or(EngineError::UnknownId)?;
    if s.pcb.components.iter().any(|b| {
        b.pending_gate_swap
            .is_some_and(|g| [g.first_symbol, g.second_symbol].contains(&symbol))
    }) {
        return Err(invalid("Resolve pending swaps before editing these groups"));
    }
    if let Some(g) = &groups {
        if !g.part.is_empty() && (!text(&g.part) || sym.unit.is_none()) {
            return Err(invalid("Part groups require a multipart symbol"));
        }
        let mut seq = HashSet::new();
        for (id, v) in &g.pins {
            let p = sym
                .pins
                .iter()
                .find(|p| p.id == *id)
                .ok_or(EngineError::UnknownId)?;
            if [&v.pin, &v.pair, &v.sequence]
                .iter()
                .any(|t| !t.is_empty() && !text(t))
                || (!v.pin.is_empty() || !v.pair.is_empty())
                    && (p.hidden
                        || p.shared
                        || !p.additional_pad_numbers.is_empty()
                        || sym.unit.is_some())
                || (!v.pin.is_empty() && !v.pair.is_empty())
            {
                return Err(invalid(
                    "Choose one pin or pair group per independent visible pin",
                ));
            }
            if !v.sequence.is_empty() && (g.part.is_empty() || !seq.insert(&v.sequence)) {
                return Err(invalid("Use unique sequence IDs within a part group"));
            }
        }
        if !g.part.is_empty() && seq.len() != sym.pins.len() {
            return Err(invalid("Assign each gate pin a unique sequence ID"));
        }
    }
    if let Some(id) = instance {
        let c = s
            .schematic
            .components
            .iter_mut()
            .find(|c| c.id == id && c.symbol_id == symbol)
            .ok_or(EngineError::UnknownId)?;
        c.part_options.swap_groups = groups.map(Box::new);
        Ok((vec![id], vec![s.schematic.id], vec![]))
    } else {
        if let Some(g) = groups {
            s.symbols.swap_groups.insert(symbol, g);
        } else {
            s.symbols.swap_groups.remove(&symbol);
        }
        Ok((vec![symbol], vec![s.symbols.id], vec![]))
    }
}
pub(crate) fn check_gates(s: &ProjectState, a: &Component, b: &Component) -> Result<()> {
    let (ga, gb) = (groups(s, a), groups(s, b));
    let board = s
        .pcb
        .components
        .iter()
        .find(|c| c.source_component_id == a.physical_id());
    match board.and_then(|c| c.swap_enabled) {
        Some(false) => return Err(invalid("Swapping disabled on PCB")),
        Some(true) if ga.is_none() || gb.is_none() => {
            return Err(invalid("Declare both part groups before swapping"));
        }
        _ => {}
    }
    if ga.is_none() && gb.is_none() {
        return Ok(());
    }
    let err = || invalid("Choose gates in the same part group with corresponding sequence IDs");
    let (ga, gb) = ga.zip(gb).ok_or_else(err)?;
    if !text(&ga.part) || ga.part != gb.part {
        return Err(err());
    }
    let sym = |id| {
        s.symbols
            .symbols
            .iter()
            .find(|v| v.id == id)
            .ok_or_else(err)
    };
    let right = sym(b.symbol_id)?;
    if ga.pins.len() != sym(a.symbol_id)?.pins.len() || gb.pins.len() != right.pins.len() {
        return Err(err());
    }
    let mut keys = HashSet::new();
    for p in &sym(a.symbol_id)?.pins {
        let q = right
            .pins
            .iter()
            .find(|q| {
                q.position == p.position
                    && q.name == p.name
                    && q.electrical_type == p.electrical_type
            })
            .ok_or_else(err)?;
        let key = &ga.pins.get(&p.id).ok_or_else(err)?.sequence;
        if !text(key) || !keys.insert(key) || *key != gb.pins.get(&q.id).ok_or_else(err)?.sequence {
            return Err(err());
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    pub group: String,
    pub changes: Vec<String>,
    pub before_mm: f64,
    pub after_mm: f64,
    pub before_crossings: usize,
    pub after_crossings: usize,
    pub action: Action,
}
fn score(s: &ProjectState) -> (u128, usize) {
    let edges = crate::planning::ratsnest(s);
    let mut length = 0u128;
    let mut crossings = 0;
    for (i, &(n, a, b)) in edges.iter().enumerate() {
        length += u128::from(a.x.abs_diff(b.x)) + u128::from(a.y.abs_diff(b.y));
        for &(other, p, q) in &edges[..i] {
            if other != n
                && crate::geometry::segments_intersect(a.into(), b.into(), p.into(), q.into())
            {
                crossings += 1
            }
        }
    }
    (length, crossings)
}
/// Compare independent alternatives. Never compose recommendations across revisions.
pub fn suggestions(s: &ProjectState, component: Id) -> Result<Vec<Suggestion>> {
    let board = s
        .pcb
        .components
        .iter()
        .find(|b| b.id == component)
        .ok_or(EngineError::UnknownId)?;
    if board.swap_enabled != Some(true) || board.pending_gate_swap.is_some() {
        return Err(invalid(
            "Enable swapping on this PCB component and resolve any pending gate swap",
        ));
    }
    let mut candidates = vec![];
    let mut parts = vec![];
    let mut slots = std::collections::BTreeMap::<(String, bool), Vec<Vec<Id>>>::new();
    for c in s
        .schematic
        .components
        .iter()
        .filter(|c| c.physical_id() == board.source_component_id)
    {
        let Some(g) = groups(s, c) else { continue };
        if c.package_id.is_some() {
            if !g.part.is_empty() {
                parts.push((c.id, &g.part))
            }
            continue;
        }
        let sym = s
            .symbols
            .symbols
            .iter()
            .find(|v| v.id == c.symbol_id)
            .ok_or(EngineError::MissingLibraryObject)?;
        let mut pairs = Vec::new();
        for pin in &sym.pins {
            let Some(v) = g.pins.get(&pin.id) else {
                continue;
            };
            let land = eco::mapped_footprint_pad(s, c.id, pin.id, &pin.number);
            let Some(p) = s
                .pcb
                .pads
                .iter()
                .find(|p| p.component_id == component && Some(p.footprint_pad_id) == land)
            else {
                continue;
            };
            let Some(net) = p.net_id else { continue };
            if !v.pin.is_empty() {
                slots
                    .entry((v.pin.clone(), false))
                    .or_default()
                    .push(vec![p.id])
            }
            if !v.pair.is_empty() {
                pairs.push((net, p.id, &v.pair))
            }
        }
        for pair in &s.pcb.board.signals.pairs {
            let [Some(a), Some(b)] = pair.nets().map(|n| pairs.iter().find(|p| p.0 == n)) else {
                continue;
            };
            if a.2 == b.2 {
                slots
                    .entry((a.2.clone(), true))
                    .or_default()
                    .push(vec![a.1, b.1]);
            }
        }
    }
    for (i, &(first, g)) in parts.iter().enumerate() {
        for &(second, h) in &parts[..i] {
            if g == h && candidates.len() < 128 {
                candidates.push((
                    g.clone(),
                    Action::SwapParts {
                        first,
                        second,
                        reviewed: true,
                    },
                ))
            }
        }
    }
    // Bound full graph rebuilds. Rank distant out-of-order pins first.
    let centers: std::collections::HashMap<_, _> = crate::geometry::lands(s)
        .iter()
        .map(|z| (z.object_id, z.anchor()))
        .collect();
    let mut ends = std::collections::HashMap::new();
    for net in &s.pcb.nets {
        if let [a, b] = net.member_pad_ids.as_slice() {
            ends.insert(*a, *b);
            ends.insert(*b, *a);
        }
    }
    let mut ranked = vec![];
    for ((g, _), sets) in slots {
        for (i, first) in sets.iter().enumerate() {
            for second in &sets[..i] {
                let mut gain = 0i64;
                for (a, b) in first.iter().zip(second) {
                    if let (Some(&x), Some(&y), Some(&p), Some(&q)) = (
                        centers.get(a),
                        centers.get(b),
                        ends.get(a).and_then(|k| centers.get(k)),
                        ends.get(b).and_then(|k| centers.get(k)),
                    ) {
                        let dist = |z: eda_model::Point, w: eda_model::Point| {
                            (z.x - w.x).abs() + (z.y - w.y).abs()
                        };
                        gain += dist(x, p) + dist(y, q) - dist(x, q) - dist(y, p);
                    }
                }
                ranked.push((
                    gain,
                    g.clone(),
                    Action::Swap {
                        first: first.clone(),
                        second: second.clone(),
                        reviewed: true,
                    },
                ));
                if ranked.len() > 256 {
                    ranked.sort_by_key(|r| std::cmp::Reverse(r.0));
                    ranked.truncate(128);
                }
            }
        }
    }
    ranked.sort_by_key(|r| std::cmp::Reverse(r.0));
    candidates.extend(ranked.into_iter().take(128).map(|(_, g, a)| (g, a)));
    if candidates.is_empty() {
        return Err(invalid(
            "Declare matching swap groups on at least two assigned pins, pairs or parts",
        ));
    }
    let mut result = vec![];
    let (before_mm, before_crossings) = score(s);
    let name = |id| {
        s.pcb
            .nets
            .iter()
            .find(|n| Some(n.id) == id)
            .map_or("—", |n| n.name.as_str())
    };
    let mut logical_pins = std::collections::HashMap::new();
    for c in s
        .schematic
        .components
        .iter()
        .filter(|c| c.physical_id() == board.source_component_id)
    {
        if let Some(sym) = s.symbols.symbols.iter().find(|sym| sym.id == c.symbol_id) {
            for pin in &sym.pins {
                for land in eco::mapped_footprint_pads(s, c.id, pin.id, &pin.number) {
                    logical_pins.insert(
                        land,
                        format!(
                            "{}-{} {}",
                            sym.part_designator(&board.designator),
                            pin.number,
                            pin.name
                        ),
                    );
                }
            }
        }
    }
    let mut blocked = None;
    let mut eligible = false;
    for (group, action) in candidates {
        let next = match preview(s, &action) {
            Ok(next) => next,
            Err(err) => {
                blocked.get_or_insert(err);
                continue;
            }
        };
        eligible = true;
        if next.pcb.tracks != s.pcb.tracks || next.pcb.vias != s.pcb.vias {
            continue;
        }
        let changes: Vec<_> = s
            .pcb
            .pads
            .iter()
            .zip(&next.pcb.pads)
            .filter(|(p, q)| p.net_id != q.net_id)
            .map(|(p, q)| {
                format!(
                    "{}-{}   {} → {}   ({})",
                    board.designator,
                    p.number,
                    name(p.net_id),
                    name(q.net_id),
                    logical_pins
                        .get(&p.footprint_pad_id)
                        .map_or("unknown", String::as_str)
                )
            })
            .collect();
        if changes.is_empty() {
            continue;
        }
        let (after_mm, after_crossings) = score(&next);
        if after_crossings > before_crossings
            || after_mm > before_mm
            || (after_crossings == before_crossings && after_mm == before_mm)
        {
            continue;
        }
        use sha2::{Digest, Sha256};
        let proposal = format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&(
                    component,
                    s.pcb.revision,
                    s.schematic.revision,
                    s.symbols.revision,
                    &action,
                    &group,
                    &changes,
                    before_mm,
                    after_mm,
                    before_crossings,
                    after_crossings
                ))
                .expect("serializable swap")
            )
        );
        let (first, second, parts) = match action {
            Action::Swap { first, second, .. } => (first, second, false),
            Action::SwapParts { first, second, .. } => (vec![first], vec![second], true),
            _ => unreachable!(),
        };
        let action = Action::ApproveSwap {
            component,
            proposal,
            first,
            second,
            parts,
            reviewed: false,
        };
        let before_mm = before_mm as f64 * 0.00000254;
        let after_mm = after_mm as f64 * 0.00000254;
        result.push(Suggestion {
            group,
            changes,
            before_mm,
            after_mm,
            before_crossings,
            after_crossings,
            action,
        });
    }
    if !eligible && let Some(err) = blocked {
        return Err(err);
    }
    result.sort_by(|a, b| {
        a.after_crossings
            .cmp(&b.after_crossings)
            .then_with(|| a.after_mm.total_cmp(&b.after_mm))
    });
    result.truncate(12);
    Ok(result)
}
