use super::*;
use eda_engine::eco::NetChange;
use std::collections::BTreeSet;

pub(super) fn description(change: &NetChange) -> (&'static str, String) {
    let names = |nets: &[eda_model::Net]| {
        nets.iter()
            .map(|net| net.name.as_str())
            .collect::<Vec<_>>()
            .join(" + ")
    };
    let action = match (change.before.len(), change.after.len()) {
        (1, _) => "Split",
        (_, 1) => "Merge",
        _ => "Regroup",
    };
    (
        action,
        format!("{} to {}", names(&change.before), names(&change.after)),
    )
}

pub(super) fn pad_name(state: &ProjectState, id: Id, proposal: &EcoProposal) -> String {
    let pad = state.pcb.pads.iter().find(|p| p.id == id).or_else(|| {
        proposal.rows.iter().find_map(|r| match &r.operation {
            EcoOperation::UpdateFootprint { pads, .. }
            | EcoOperation::AddComponent { pads, .. } => pads.iter().find(|p| p.id == id),
            _ => None,
        })
    });
    let Some(pad) = pad else {
        return id.to_string();
    };
    let component = state
        .pcb
        .components
        .iter()
        .find(|c| c.id == pad.component_id)
        .or_else(|| {
            proposal.rows.iter().find_map(|r| match &r.operation {
                EcoOperation::AddComponent { component, .. }
                    if component.id == pad.component_id =>
                {
                    Some(component.as_ref())
                }
                _ => None,
            })
        });
    let Some(part) = component else {
        return format!("Pad {}", pad.number);
    };
    let mut label = format!("{}-{}", part.designator, pad.number);
    if let Some(source) = state
        .schematic
        .components
        .iter()
        .find(|c| c.physical_id() == part.source_component_id)
        && let Some(symbol) = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == source.symbol_id)
        && let Some(pin) = symbol.pins.iter().find(|pin| {
            eda_engine::eco::mapped_footprint_pads(state, source.id, pin.id, &pin.number)
                .contains(&pad.footprint_pad_id)
        })
        && pin.number != pad.number
    {
        label = format!(
            "{} pin {} to pad {}",
            part.designator, pin.number, pad.number
        );
    }
    label
}

impl DesktopApp {
    pub(super) fn review_nets(
        &mut self,
        ui: &mut egui::Ui,
        row: Id,
        change: &NetChange,
        proposal: &EcoProposal,
        editable: bool,
    ) {
        let mut selected = change.retain;
        if change.before.len() == 1 || change.after.len() == 1 {
            ui.add_enabled_ui(editable, |ui| {
                let options: Vec<_> = change
                    .before
                    .iter()
                    .flat_map(|old| {
                        change.after.iter().map(move |new| {
                            ((old.id, new.id), format!("{} to {}", old.name, new.name))
                        })
                    })
                    .collect();
                let label = options
                    .iter()
                    .find(|(pair, _)| Some(*pair) == selected)
                    .map_or("Choose net…", |(_, name)| name.as_str());
                ui.label("Keep PCB identity");
                egui::ComboBox::from_id_salt(("eco-retain", row))
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for (pair, name) in options {
                            ui.selectable_value(&mut selected, Some(pair), name);
                        }
                    });
            });
        }
        if selected != change.retain
            && let Some(r) = self
                .eco
                .as_mut()
                .and_then(|p| p.rows.iter_mut().find(|r| r.id == row))
            && let EcoOperation::ReviewNets { change } = &mut r.operation
        {
            change.retain = selected;
            self.clear_eco_checks();
        }
        if let Some(problem) = change.problem() {
            ui.colored_label(Color32::YELLOW, problem);
        }
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let mut locate = None;
        egui::CollapsingHeader::new("Pins, pads and routed copper")
            .id_salt(row)
            .default_open(true)
            .show(ui, |ui| {
                let pads: BTreeSet<_> = change
                    .before
                    .iter()
                    .chain(&change.after)
                    .flat_map(|n| n.member_pad_ids.iter().copied())
                    .collect();
                let mut pad_rows: Vec<_> = pads
                    .iter()
                    .map(|&id| (pad_name(state, id, proposal), id))
                    .collect();
                pad_rows.sort();
                for (name, id) in pad_rows {
                    let old = change
                        .before
                        .iter()
                        .find(|n| n.member_pad_ids.contains(&id))
                        .map_or("unassigned", |n| n.name.as_str());
                    let new = change
                        .after
                        .iter()
                        .find(|n| n.member_pad_ids.contains(&id))
                        .map_or("unassigned", |n| n.name.as_str());
                    ui.horizontal(|ui| {
                        let present = state.pcb.pads.iter().any(|pad| pad.id == id);
                        if ui
                            .add_enabled(present, egui::Link::new(name))
                            .on_disabled_hover_text("This pad will be placed by the ECO.")
                            .clicked()
                        {
                            locate = Some(id);
                        }
                        if old == new {
                            ui.weak(old);
                        } else {
                            ui.label(format!("{old} to {new}"));
                        }
                    });
                }
                for (i, island) in change.islands.iter().enumerate() {
                    let targets = change.destinations(island);
                    let impact = match targets.as_slice() {
                        [] => "No attached destination pad".to_owned(),
                        [one] => format!("Copper follows {}", one.name),
                        _ => format!(
                            "Copper bridges {} · repair after execution",
                            targets
                                .iter()
                                .map(|n| n.name.as_str())
                                .collect::<Vec<_>>()
                                .join(" and ")
                        ),
                    };
                    egui::CollapsingHeader::new(format!(
                        "{impact} (tracks: {}, vias: {}, routed arcs: {})",
                        island.tracks.len(),
                        island.vias.len(),
                        island.arcs.len()
                    ))
                    .id_salt((row, i))
                    .show(ui, |ui| {
                        for id in island.tracks.iter().chain(&island.vias).chain(&island.arcs) {
                            if let Some(point) = object_position(state, Tab::Pcb, *id) {
                                let label = format!(
                                    "{} at {:.2}, {:.2} mm",
                                    if island.arcs.contains(id) {
                                        format!("Routed arc {id}")
                                    } else {
                                        diagnostics::object_name(state, *id)
                                    },
                                    point.x as f32 / NATIVE_PER_MM,
                                    point.y as f32 / NATIVE_PER_MM
                                );
                                if ui.link(label).clicked() {
                                    locate = Some(*id);
                                }
                            }
                        }
                    });
                }
            });
        if let Some(id) = locate
            && let Some(point) = object_position(state, Tab::Pcb, id)
        {
            let layer = state
                .pcb
                .tracks
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.layer)
                .or_else(|| {
                    use eda_model::primitive::Face;
                    let arc = state
                        .pcb
                        .board
                        .primitives
                        .iter()
                        .find(|o| o.id == id && o.routed)?;
                    match arc.face {
                        Face::Top => Some(Layer::TopCopper),
                        Face::Bottom => Some(Layer::BottomCopper),
                        Face::Inner(i) => Some(Layer::Inner(i)),
                        _ => None,
                    }
                });
            self.select_tab(Tab::Pcb);
            self.reset_editor_interaction();
            self.selection.replace(Some(id));
            if let Some(layer) = layer {
                self.activate_layer(layer);
                if layer.bit() > 2 {
                    self.stack_ui.hidden &= !layer.bit()
                } else if layer == Layer::TopCopper {
                    self.view_top_copper = true;
                } else {
                    self.view_bottom_copper = true;
                }
            }
            self.focused = Some((Tab::Pcb, point));
            self.diagnostics.marker = self.revision.map(|rev| (Tab::Pcb, point, rev));
        }
    }
}
