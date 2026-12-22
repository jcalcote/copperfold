use super::*;
use crate::geometry::{copper, separation};
use eda_model::PinBinding;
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
    for half in nets.chunks(a.len()) {
        let pair = s
            .pcb
            .board
            .signals
            .pairs
            .iter()
            .find(|p| p.nets().contains(&half[0]));
        if (a.len() == 1 && pair.is_some())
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
    if pads.iter().any(|pad| {
        let mut membership = s
            .pcb
            .nets
            .iter()
            .filter(|n| n.member_pad_ids.contains(&pad.id));
        membership.next().map(|n| n.id) != pad.net_id || membership.next().is_some()
    }) || s.pcb.board.timing.pins.keys().any(|id| ids.contains(id))
    {
        return Err(invalid("Stale pad assignment or package timing data"));
    }
    let shapes = copper(s);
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
                !pin.hidden
                    && pin.additional_pad_numbers.is_empty()
                    && eco::mapped_footprint_pad(s, logical.id, pin.id, &pin.number)
                        == Some(pad.footprint_pad_id)
            })
            .collect();
        if candidates.len() != 1 {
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
    for i in 0..a.len() {
        if pins[i].electrical_type != pins[i + a.len()].electrical_type {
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
    if ga.is_none() && gb.is_none() {
        return Ok(());
    }
    let err = || invalid("Choose gates in the same part group with corresponding sequence IDs");
    let (ga, gb) = ga.zip(gb).ok_or_else(err)?;
    if ga.part.is_empty() || ga.part != gb.part {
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
        if key.trim().is_empty()
            || !keys.insert(key)
            || *key != gb.pins.get(&q.id).ok_or_else(err)?.sequence
        {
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
fn score(s: &ProjectState) -> (f64, usize) {
    let edges = crate::planning::ratsnest(s);
    let mut length = 0.;
    let mut crossings = 0;
    for (i, &(n, a, b)) in edges.iter().enumerate() {
        length += (a.x.abs_diff(b.x) + a.y.abs_diff(b.y)) as f64 * 0.00000254;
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
        .map(|z| (z.object_id, z.shape.center()))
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
    for (group, mut action) in candidates {
        let Ok(next) = preview(s, &action) else {
            continue;
        };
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
                    "{}-{}   {} → {}",
                    board.designator,
                    p.number,
                    name(p.net_id),
                    name(q.net_id)
                )
            })
            .collect();
        if changes.is_empty() {
            continue;
        }
        let (after_mm, after_crossings) = score(&next);
        if after_crossings > before_crossings
            || after_mm > before_mm + 0.00001
            || (after_crossings == before_crossings && after_mm >= before_mm - 0.00001)
        {
            continue;
        }
        match &mut action {
            Action::Swap { reviewed, .. } | Action::SwapParts { reviewed, .. } => *reviewed = false,
            _ => unreachable!(),
        }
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
    result.sort_by(|a, b| {
        a.after_crossings
            .cmp(&b.after_crossings)
            .then_with(|| a.after_mm.total_cmp(&b.after_mm))
    });
    result.truncate(12);
    Ok(result)
}
