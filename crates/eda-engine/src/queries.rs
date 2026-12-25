use eda_model::{Id, ProjectState};
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Debug, Serialize)]
pub struct ObjectView {
    pub id: Id,
    pub document_id: Id,
    pub kind: &'static str,
    pub value: Value,
}

#[derive(Clone, Debug, Serialize)]
pub struct ObjectPage {
    pub items: Vec<ObjectView>,
    pub next_cursor: Option<usize>,
}

fn view<T: Serialize>(id: Id, document_id: Id, kind: &'static str, value: &T) -> ObjectView {
    ObjectView {
        id,
        document_id,
        kind,
        value: serde_json::to_value(value).expect("serializable object"),
    }
}

fn redact_images(doc: &mut eda_model::Schematic) {
    for g in doc.sheets.iter_mut().flat_map(|s| &mut s.graphics) {
        if let Some(i) = &mut g.image {
            i.data = None;
        }
    }
}
pub fn document_get(state: &ProjectState, id: Id) -> Option<Value> {
    if id == state.manifest.id {
        return serde_json::to_value(&state.manifest).ok();
    }
    if !state.manifest.documents.iter().any(|d| d.id == id) {
        return None;
    }
    if let Some(mut doc) = state.schematic.document(id) {
        redact_images(&mut doc);
        return serde_json::to_value(&doc).ok();
    }
    if id == state.pcb.id {
        return serde_json::to_value(&state.pcb).ok();
    }
    if id == state.symbols.id {
        return serde_json::to_value(&state.symbols).ok();
    }
    if id == state.footprints.id {
        return serde_json::to_value(&state.footprints).ok();
    }
    if let Some(doc) = state.active_bom.as_ref().filter(|doc| doc.id == id) {
        return serde_json::to_value(doc).ok();
    }
    if let Some(doc) = state.drawings.get(&id) {
        return serde_json::to_value(doc).ok();
    }
    if id == state.output_job.id {
        return serde_json::to_value(&state.output_job).ok();
    }
    None
}

pub fn objects(state: &ProjectState, document_id: Id) -> Option<Vec<ObjectView>> {
    let mut result = Vec::new();
    if !state.manifest.documents.iter().any(|d| d.id == document_id) {
        return None;
    }
    if let Some(mut doc) = state.schematic.document(document_id) {
        redact_images(&mut doc);
        for item in &doc.sheets {
            result.push(view(item.id, document_id, "sheet", item));
            for g in &item.graphics {
                if let Some(i) = &g.image {
                    result.push(view(i.id, document_id, "image", g));
                }
            }
            result.extend(
                item.directives
                    .iter()
                    .map(|d| view(d.id, document_id, "directive", d)),
            );
            result.extend(
                item.masks
                    .iter()
                    .map(|m| view(m.id, document_id, "compile_mask", m)),
            );
            result.extend(item.buses.iter().map(|b| {
                view(
                    b.id,
                    document_id,
                    if b.entry { "bus_entry" } else { "bus" },
                    b,
                )
            }));
            for symbol in &item.symbols {
                result.push(view(symbol.id, document_id, "sheet_symbol", symbol));
                result.extend(
                    symbol
                        .entries
                        .iter()
                        .map(|t| view(t.id, document_id, "sheet_entry", t)),
                );
            }
            result.extend(
                item.ports
                    .iter()
                    .map(|t| view(t.id, document_id, "port", t)),
            );
        }
        for item in &doc.components {
            result.push(view(item.id, document_id, "component", item));
        }
        for item in &doc.wires {
            result.push(view(item.id, document_id, "wire", item));
        }
        for item in &doc.junctions {
            result.push(view(item.id, document_id, "junction", item));
        }
        for item in &doc.labels {
            result.push(view(
                item.id,
                document_id,
                if item.is_power_flag() {
                    "power_flag"
                } else if item.power.is_some() {
                    "power_port"
                } else {
                    "net_label"
                },
                item,
            ));
        }
        for item in &doc.bindings {
            result.push(view(item.id, document_id, "pin_binding", item));
        }
    } else if document_id == state.pcb.id {
        result.push(view(
            state.pcb.board.id,
            document_id,
            "board",
            &state.pcb.board,
        ));
        for item in &state.pcb.components {
            result.push(view(item.id, document_id, "pcb_component", item));
        }
        for item in &state.pcb.pads {
            result.push(view(item.id, document_id, "pcb_pad", item));
        }
        for item in &state.pcb.nets {
            result.push(view(item.id, document_id, "pcb_net", item));
        }
        for item in &state.pcb.tracks {
            result.push(view(item.id, document_id, "track", item));
        }
        for item in &state.pcb.vias {
            result.push(view(item.id, document_id, "via", item));
        }
    } else if document_id == state.symbols.id {
        for item in &state.symbols.symbols {
            result.push(view(item.id, document_id, "symbol", item));
            for graphic in &item.artwork {
                result.push(view(graphic.id, document_id, "symbol_graphic", graphic));
            }
            for pin in &item.pins {
                result.push(view(pin.id, document_id, "symbol_pin", pin));
            }
        }
    } else if document_id == state.footprints.id {
        for item in &state.footprints.footprints {
            result.push(view(item.id, document_id, "footprint", item));
            for graphic in &item.legend {
                result.push(view(graphic.id, document_id, "footprint_graphic", graphic));
            }
            for pad in &item.pads {
                result.push(view(pad.id, document_id, "footprint_pad", pad));
            }
        }
    } else {
        return None;
    }
    Some(result)
}

pub fn object_get(state: &ProjectState, id: Id) -> Option<ObjectView> {
    for doc in [
        state.schematic.id,
        state.pcb.id,
        state.symbols.id,
        state.footprints.id,
    ]
    .into_iter()
    .chain(
        state
            .schematic
            .sheets
            .iter()
            .filter_map(|s| s.file.map(|f| f.0)),
    ) {
        if doc.is_nil() {
            continue;
        }
        if let Some(found) = objects(state, doc)?
            .into_iter()
            .find(|object| object.id == id)
        {
            return Some(found);
        }
    }
    None
}

pub fn object_find(
    state: &ProjectState,
    document_id: Id,
    kind: Option<&str>,
    cursor: usize,
    limit: usize,
) -> Option<ObjectPage> {
    let items = objects(state, document_id)?;
    let filtered: Vec<_> = items
        .into_iter()
        .filter(|item| kind.is_none_or(|kind| item.kind == kind))
        .collect();
    if cursor > filtered.len() {
        return None;
    }
    let end = cursor
        .saturating_add(limit.clamp(1, 500))
        .min(filtered.len());
    let next_cursor = (end < filtered.len()).then_some(end);
    Some(ObjectPage {
        items: filtered
            .into_iter()
            .skip(cursor)
            .take(end - cursor)
            .collect(),
        next_cursor,
    })
}

/// All electrical primitives belonging to the named logical nets, including
/// disconnected islands which remain part of their assigned net.
pub fn net_objects(pcb: &eda_model::Pcb, nets: &std::collections::HashSet<Id>) -> Vec<Id> {
    let mut ids: Vec<_> = pcb
        .pads
        .iter()
        .filter(|p| p.net_id.is_some_and(|n| nets.contains(&n)))
        .map(|p| p.id)
        .chain(
            pcb.tracks
                .iter()
                .filter(|t| nets.contains(&t.net_id))
                .map(|t| t.id),
        )
        .chain(
            pcb.vias
                .iter()
                .filter(|v| nets.contains(&v.net_id))
                .map(|v| v.id),
        )
        .collect();
    ids.sort_unstable();
    ids
}
