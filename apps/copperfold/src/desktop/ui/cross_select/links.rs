//! Join project constraint rows and applied PCB connectivity through the
//! physical terminals. A pending split/merge cannot be resolved by net name.
use super::*;
use eda_engine::channels::{drawing_scope, physical_occurrences, scoped};

#[derive(Clone, Copy, Debug)]
pub(super) struct Part {
    pub source: Id,
    pub channel: Option<Id>,
    pub board: Id,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Pin {
    pub part: Part,
    pub pin: Id,
    pub pad: Id,
}
pub(super) struct Network {
    pub row: Id,
    pub board: Option<Id>,
    pub drawings: Vec<(Id, Option<Id>)>,
    pub pins: Vec<(Id, Id, Option<Id>)>,
}
#[derive(Default)]
pub(super) struct Links {
    pub parts: Vec<Part>,
    pub pins: Vec<Pin>,
    pub nets: Vec<Network>,
}
impl Links {
    pub fn new(s: &ProjectState) -> Self {
        let sch = &s.schematic;
        let mut result = Self::default();
        let mut pin_map = HashMap::new();
        let mut drawing_map = HashMap::new();
        for (id, page) in sch
            .wires
            .iter()
            .map(|w| (w.id, w.sheet_id))
            .chain(sch.labels.iter().map(|l| (l.id, l.sheet_id)))
        {
            let views = eda_engine::channels::views(sch, page);
            if views.len() < 2 {
                drawing_map.insert(id, (id, None));
            } else {
                for (tab, _) in views {
                    let compiled = drawing_scope(sch, Some(tab)).map_or(id, |t| scoped(t, id));
                    drawing_map.insert(compiled, (id, Some(tab)));
                }
            }
        }
        for (c, package, channel, _) in physical_occurrences(sch) {
            if !c.part_options.on_board() {
                continue;
            }
            let mut targets = s
                .pcb
                .components
                .iter()
                .filter(|b| b.source_component_id == package);
            let Some(b) = targets.next() else { continue };
            if targets.next().is_some()
                || b.pending_gate_swap.is_some()
                || Some(b.footprint_id) != c.footprint_id
            {
                continue;
            }
            let part = Part {
                source: c.id,
                channel,
                board: b.id,
            };
            result.parts.push(part);
            let Some(sym) = s.symbols.symbols.iter().find(|sym| sym.id == c.symbol_id) else {
                continue;
            };
            let compiled = drawing_scope(sch, channel).map_or(c.id, |t| scoped(t, c.id));
            let explicit = sch.bindings.iter().any(|k| k.component_id == c.id);
            for p in &sym.pins {
                if explicit
                    && !sch
                        .bindings
                        .iter()
                        .any(|k| k.component_id == c.id && k.symbol_pin_id == p.id)
                {
                    continue;
                }
                let lands = eda_engine::eco::mapped_footprint_pads(s, c.id, p.id, &p.number);
                if lands.is_empty() {
                    continue;
                }
                let mut mapped = vec![];
                for land in &lands {
                    let mut pads =
                        s.pcb.pads.iter().filter(|pad| {
                            pad.component_id == b.id && pad.footprint_pad_id == *land
                        });
                    if let Some(pad) = pads.next()
                        && pads.next().is_none()
                    {
                        mapped.push(pad.id);
                    }
                }
                if mapped.len() != lands.len() {
                    continue;
                }
                if !p.hidden {
                    result.pins.extend(mapped.iter().map(|&pad| Pin {
                        part,
                        pin: p.id,
                        pad,
                    }));
                }
                pin_map.insert((compiled, p.id), (part, mapped));
            }
        }
        for (row, n) in eda_engine::requirements::net_members(s) {
            let mut pads = HashSet::new();
            let mut pins = vec![];
            for p in &n.pins {
                if let Some((part, mapped)) = pin_map.get(&(p.component_id, p.symbol_pin_id)) {
                    pads.extend(mapped.iter().copied());
                    pins.push((part.source, p.symbol_pin_id, part.channel));
                }
            }
            let board = if pins.len() == n.pins.len() && !pads.is_empty() {
                s.pcb
                    .nets
                    .iter()
                    .find(|net| {
                        net.member_pad_ids.len() == pads.len()
                            && net.member_pad_ids.iter().all(|id| pads.contains(id))
                            && s.pcb
                                .pads
                                .iter()
                                .filter(|p| pads.contains(&p.id))
                                .all(|p| p.net_id == Some(net.id))
                    })
                    .map(|net| net.id)
            } else {
                None
            };
            result.nets.push(Network {
                row,
                board,
                drawings: n
                    .drawing_ids
                    .iter()
                    .filter_map(|id| drawing_map.get(id).copied())
                    .collect(),
                pins,
            });
        }
        result
    }
}
