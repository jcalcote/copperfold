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
        pins.push(candidates[0]);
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
    Ok((ids, vec![s.schematic.id, s.pcb.id], vec![]))
}
