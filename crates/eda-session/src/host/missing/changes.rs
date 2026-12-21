//! Explain identity-preserving replacements at the definition and usage level.
//! Identity by itself says nothing about pin meaning or board connectivity.
use super::*;

fn mappings(s: &ProjectState) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for sheet in &s.schematic.sheets {
        for symbol in &sheet.symbols {
            out.insert(
                format!("Sheet {} · instance {}", sheet.name, symbol.id),
                format!(
                    "child {} · channel {} · {:?}",
                    symbol.child,
                    symbol.channel.as_deref().unwrap_or("primary"),
                    symbol.annotations
                ),
            );
        }
    }
    for c in &s.schematic.components {
        out.insert(
            format!("{} · component {}", c.designator, c.id),
            format!(
                "sheet {} · symbol {} · footprint {:?}",
                c.sheet_id, c.symbol_id, c.footprint_id
            ),
        );
        for b in s
            .schematic
            .bindings
            .iter()
            .filter(|b| b.component_id == c.id)
        {
            out.insert(
                format!("{} · pin {}", c.designator, b.symbol_pin_id),
                format!("pad {}", b.footprint_pad_id),
            );
        }
    }
    for c in &s.pcb.components {
        out.insert(
            format!("{} · PCB component {}", c.designator, c.id),
            format!(
                "source {} · footprint {}",
                c.source_component_id, c.footprint_id
            ),
        );
        for p in s.pcb.pads.iter().filter(|p| p.component_id == c.id) {
            let net = p
                .net_id
                .and_then(|id| s.pcb.nets.iter().find(|n| n.id == id))
                .map_or("unconnected", |n| &n.name);
            out.insert(
                format!("{} · pad {} · {}", c.designator, p.number, p.id),
                format!("{} · {net} {:?}", p.footprint_pad_id, p.net_id),
            );
        }
    }
    out
}

fn definitions(s: &ProjectState) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for sym in &s.symbols.symbols {
        let refs = s
            .schematic
            .components
            .iter()
            .filter(|c| c.symbol_id == sym.id)
            .map(|c| c.designator.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        out.insert(
            format!("Symbol {}", sym.id),
            format!("{} · used by {refs}", sym.name),
        );
        for pin in &sym.pins {
            out.insert(
                format!("{} · {} · pin {} · {}", sym.name, refs, pin.number, pin.id),
                format!(
                    "{} · {:?} · {:?} · hidden net {:?} · additional pads {:?}",
                    pin.name,
                    pin.electrical_type,
                    pin.position,
                    pin.hidden_net,
                    pin.additional_pad_numbers
                ),
            );
        }
    }
    for fp in &s.footprints.footprints {
        let refs = s
            .pcb
            .components
            .iter()
            .filter(|c| c.footprint_id == fp.id)
            .map(|c| c.designator.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        out.insert(
            format!("Footprint {}", fp.id),
            format!("{} · used by {refs}", fp.name),
        );
        for p in &fp.pads {
            out.insert(
                format!("{} · {} · pad {}", fp.name, refs, p.id),
                format!(
                    "{} · {:?} · {:?} · {} × {} · drill {}",
                    p.number, p.position, p.shape, p.width, p.height, p.drill
                ),
            );
        }
    }
    out
}

fn compare(
    notes: &mut Vec<String>,
    before: BTreeMap<String, String>,
    after: BTreeMap<String, String>,
    unknown: bool,
) {
    for (key, old) in &before {
        if !after.contains_key(key) {
            notes.push(format!("Removed · {key} · {old}"));
        }
    }
    for (key, value) in after {
        match before.get(&key) {
            Some(old) if old != &value => notes.push(format!("{key} · {old} → {value}")),
            None => notes.push(format!(
                "{} · {key} · {value}",
                if unknown { "Proposed" } else { "Added" }
            )),
            _ => (),
        }
    }
}

pub(super) fn describe(
    old: &ProjectState,
    next: &ProjectState,
    baseline: &Baseline,
    choices: &[Choice],
    notes: &mut Vec<String>,
) {
    let mut unknown = false;
    for c in choices {
        if let Some(doc) = old.manifest.documents.iter().find(|d| d.path == c.name)
            && !baseline.hashes.contains_key(&doc.path)
        {
            unknown = true;
            notes.push(format!("{} · original unavailable at open. Cannot verify previous contents or mappings. Check proposed definitions and connections before applying.",doc.path));
        }
    }
    if old.symbols != next.symbols || old.footprints != next.footprints {
        notes.push("Library definitions or revisions differ. Review pin names, pad assignments and component usage.".into());
        compare(notes, definitions(old), definitions(next), unknown);
        for sym in &old.symbols.symbols {
            if let Some(new) = next.symbols.symbols.iter().find(|s| s.id == sym.id)
                && sym != new
            {
                notes.push(format!("Changed symbol {} · {}. Check the replacement artwork, units and pin definitions.",sym.name,sym.id));
            }
        }
        for fp in &old.footprints.footprints {
            if let Some(new) = next.footprints.footprints.iter().find(|f| f.id == fp.id)
                && fp != new
            {
                notes.push(format!("Changed footprint {} · {}. Check the replacement geometry and pad definitions.",fp.name,fp.id));
            }
        }
    }
    if old.pcb.applied_constraints != next.pcb.applied_constraints {
        notes.push(format!(
            "PCB rules · {:?} → {:?}",
            old.pcb.applied_constraints, next.pcb.applied_constraints
        ));
    }
    compare(notes, mappings(old), mappings(next), unknown);
}
