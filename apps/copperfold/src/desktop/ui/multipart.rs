use super::*;
use crate::desktop::surface;

impl DesktopApp {
    pub(super) fn package_picker(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        symbol: &eda_model::Symbol,
    ) {
        let Some(unit) = symbol.unit else {
            graphical::placement(ui, &state.symbols.symbols, symbol, &mut self.symbol);
            return;
        };
        let schematic = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        let units: Vec<_> = state
            .symbols
            .symbols
            .iter()
            .filter(|s| !s.pins.is_empty() && s.unit.is_some_and(|u| u.family == unit.family))
            .collect();
        let slots = units
            .iter()
            .filter_map(|s| s.unit.map(|u| u.number))
            .collect::<HashSet<_>>()
            .len();
        let mut seen = HashSet::new();
        let packages: Vec<_> =
            schematic
                .components
                .iter()
                .filter(|c| {
                    state.symbols.symbols.iter().any(|s| {
                        s.id == c.symbol_id && s.unit.is_some_and(|u| u.family == unit.family)
                    }) && seen.insert(c.package_id)
                })
                .collect();
        let current = self.placement_package;
        egui::ComboBox::from_label("Package")
            .selected_text(
                packages
                    .iter()
                    .find(|c| c.package_id == current)
                    .map_or("New package", |c| &c.designator),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.placement_package, None, "New package");
                for c in packages {
                    let placed = units
                        .iter()
                        .filter(|s| {
                            s.unit.is_some_and(|u| u.style == 1)
                                && schematic.components.iter().any(|p| {
                                    p.package_id == c.package_id
                                        && same_slot(state, p.symbol_id, s.id)
                                })
                        })
                        .count();
                    ui.add_enabled_ui(placed < slots, |ui| {
                        ui.selectable_value(
                            &mut self.placement_package,
                            c.package_id,
                            format!("{} ({placed}/{slots})", c.designator),
                        );
                    });
                }
            });
        let occupied = |id| {
            self.placement_package.is_some()
                && schematic.components.iter().any(|c| {
                    c.package_id == self.placement_package && same_slot(state, c.symbol_id, id)
                })
        };
        if current != self.placement_package {
            if let Some(c) = self.placement_package.and_then(|id| {
                schematic
                    .components
                    .iter()
                    .find(|c| c.package_id == Some(id))
            }) {
                self.designator = c.designator.clone();
                self.value = c.value.clone();
                self.placement_footprint = c.footprint_id;
            } else {
                self.designator = next_designator(state, schematic, symbol.id);
            }
            if occupied(symbol.id) {
                self.symbol = units
                    .iter()
                    .find(|s| !occupied(s.id))
                    .map(|s| graphical::preferred(&state.symbols.symbols, s).id);
            }
        }
        let selected = units
            .iter()
            .find(|s| Some(s.id) == self.symbol)
            .and_then(|s| s.unit);
        let active = selected.unwrap_or(unit);
        if slots > 1 {
            egui::ComboBox::from_label("Part")
                .selected_text(active.suffix())
                .show_ui(ui, |ui| {
                    let mut seen = HashSet::new();
                    for s in &units {
                        let u = s.unit.unwrap();
                        if !seen.insert(u.number) {
                            continue;
                        }
                        let target = units.iter().find(|t| {
                            t.unit
                                .is_some_and(|v| v.number == u.number && v.style == active.style)
                                && !occupied(t.id)
                        });
                        if ui
                            .add_enabled(
                                target.is_some(),
                                egui::Button::selectable(active.number == u.number, u.suffix()),
                            )
                            .on_disabled_hover_text("Occupied or unavailable in this mode")
                            .clicked()
                        {
                            self.symbol = target.map(|t| t.id);
                        }
                    }
                });
        }
        if let Some(current) = units.iter().find(|s| Some(s.id) == self.symbol) {
            graphical::placement(ui, &state.symbols.symbols, current, &mut self.symbol);
            if let Some(next) = state
                .symbols
                .symbols
                .iter()
                .find(|s| Some(s.id) == self.symbol)
                && next.id != symbol.id
            {
                if next.unit.is_some_and(|n| n.same_slot(unit)) {
                    for (n, a) in &self.placement_options.pin_assignments {
                        let compatible = next.validate_assignment(n, a).is_ok()
                            && symbol
                                .pins
                                .iter()
                                .find(|p| p.number == *n)
                                .zip(next.pins.iter().find(|p| p.number == *n))
                                .is_some_and(|(a, b)| {
                                    symbol.active_function(a, &self.placement_options)
                                        == next.active_function(b, &self.placement_options)
                                });
                        if !compatible {
                            self.status = format!(
                                "Incompatible pin {n}. Reset the assignment before switching modes."
                            );
                            self.symbol = Some(symbol.id);
                            break;
                        }
                    }
                } else {
                    self.placement_options.pin_assignments.clear();
                }
            }
        }
    }
    pub(super) fn reset_mode_choice(&mut self) {
        if self.tool == Tool::Component
            && let Some(state) = &self.state
            && let Some(s) = state
                .symbols
                .symbols
                .iter()
                .find(|s| Some(s.id) == self.symbol)
            && let Some(unit) = s.unit
            && let Some(root) = state.symbols.symbols.iter().find(|s| s.id == unit.family)
        {
            self.symbol = Some(graphical::preferred(&state.symbols.symbols, root).id);
            self.placement_package = None;
        }
    }
    pub(super) fn advance_placement(&mut self, symbol: &eda_model::Symbol) {
        let Some(state) = &self.state else { return };
        let sch = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        let Some(placed) = sch.components.iter().rev().find(|c| {
            c.symbol_id == symbol.id
                && c.designator == self.designator
                && (self.placement_package.is_none() || c.package_id == self.placement_package)
        }) else {
            return;
        };
        let unit = symbol.unit.unwrap();
        let mut available: Vec<_> = state
            .symbols
            .symbols
            .iter()
            .filter(|s| {
                !s.pins.is_empty()
                    && s.unit.is_some_and(|u| u.family == unit.family)
                    && !sch.components.iter().any(|c| {
                        c.package_id == placed.package_id && same_slot(state, c.symbol_id, s.id)
                    })
            })
            .collect();
        available.sort_by_key(|s| {
            let n = s.unit.unwrap().number;
            (
                n <= unit.number,
                n,
                s.unit.unwrap().style != unit.style,
                s.unit.unwrap().style,
            )
        });
        if let Some(next) = available.first() {
            self.symbol = Some(next.id);
            self.placement_package = placed.package_id;
        } else {
            self.symbol = Some(
                state
                    .symbols
                    .symbols
                    .iter()
                    .find(|s| {
                        s.unit.is_some_and(|u| {
                            u.family == unit.family && u.number == 1 && u.style == unit.style
                        })
                    })
                    .map_or(unit.family, |s| s.id),
            );
            self.placement_package = None;
            self.designator = repeat_reference(sch, &self.designator)
                .unwrap_or_else(|| next_designator(state, sch, symbol.id));
        }
    }
}

impl DesktopApp {
    fn free_parts<'a>(
        &self,
        state: &'a ProjectState,
        c: &eda_model::Component,
    ) -> Vec<&'a eda_model::Symbol> {
        let Some(unit) = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == c.symbol_id)
            .and_then(|s| s.unit)
        else {
            return vec![];
        };
        let schematic = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        let mut parts: Vec<_> = state
            .symbols
            .symbols
            .iter()
            .filter(|s| {
                !s.pins.is_empty()
                    && s.unit.is_some_and(|u| u.family == unit.family)
                    && !schematic.components.iter().any(|p| {
                        p.package_id == c.package_id
                            && p.id != c.id
                            && same_slot(state, p.symbol_id, s.id)
                    })
            })
            .collect();
        parts.sort_by_key(|s| s.unit.map(|u| (u.number, u.style)));
        parts
    }

    pub(super) fn placed_part_picker(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        c: &eda_model::Component,
    ) {
        let origin = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == c.symbol_id)
            .and_then(|s| s.import.as_ref());
        let parameters = c
            .part_options
            .mechanical
            .as_ref()
            .or_else(|| {
                (!c.part_options.source_parameters.is_empty())
                    .then_some(&c.part_options.source_parameters)
            })
            .or_else(|| origin.map(|o| &o.parameters));
        let pdf = origin
            .map(|o| o.datasheet_pdf.as_slice())
            .unwrap_or_default();
        if let Some(parameters) = parameters
            && (!parameters.is_empty() || !pdf.is_empty())
        {
            ui.collapsing("Imported parameters", |ui| {
                for (name, value) in parameters {
                    ui.label(format!("{name} · {value}"));
                }
                if !pdf.is_empty()
                    && ui.button("Save datasheet copy…").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_file_name("datasheet.pdf")
                        .save_file()
                {
                    self.status = match std::fs::write(path, pdf) {
                        Ok(()) => "Saved datasheet copy".into(),
                        Err(e) => format!(
                            "Datasheet copy failed · {e}. Choose a writable file and try again."
                        ),
                    };
                }
            });
        }
        if !c.part_options.no_connect.is_empty() {
            ui.collapsing("Imported no-connect pins", |ui| {
                for number in &c.part_options.no_connect {
                    ui.horizontal(|ui| {
                        ui.label(format!("Pin {number}"));
                        if ui.small_button("Remove mark").clicked() {
                            let mut options = eda_engine::parameters::options(state, c);
                            options.no_connect.retain(|n| n != number);
                            self.execute(Command::SetPartOptions {
                                component_id: c.id,
                                options,
                            });
                        }
                    });
                }
            });
        }
        if ui.button("Configure Pin Swapping…").clicked() {
            self.configure_part_swap(c.id, false);
            return;
        }
        if c.package_id.is_none() {
            return;
        }
        let mut options = eda_engine::parameters::options(state, c);
        ui.collapsing("Annotation options", |ui| {
            let changed = ui
                .checkbox(&mut options.lock_part, "Lock sub-part")
                .changed()
                | ui.checkbox(&mut options.lock_designator, "Lock package designator")
                    .changed();
            ui.horizontal(|ui| {
                ui.label("PartId");
                let edit = ui.text_edit_singleline(&mut options.matching_id);
                if changed || edit.changed() {
                    self.execute(Command::SetPartOptions {
                        component_id: c.id,
                        options,
                    });
                }
            });
        });
    }
    pub(super) fn unit_picker(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        c: &eda_model::Component,
    ) {
        let parts = self.free_parts(state, c);
        if let Some(active) = parts
            .iter()
            .find(|s| s.id == c.symbol_id)
            .and_then(|s| s.unit)
            && parts
                .iter()
                .any(|s| s.unit.unwrap().number != active.number)
        {
            egui::ComboBox::from_label("Part")
                .selected_text(active.suffix())
                .show_ui(ui, |ui| {
                    let mut seen = HashSet::new();
                    for s in &parts {
                        let u = s.unit.unwrap();
                        if !seen.insert(u.number) {
                            continue;
                        }
                        let target = parts.iter().find(|t| {
                            t.unit
                                .is_some_and(|v| v.number == u.number && v.style == active.style)
                        });
                        if ui
                            .add_enabled(
                                target.is_some() && !c.part_options.lock_part,
                                egui::Button::selectable(active.number == u.number, u.suffix()),
                            )
                            .on_disabled_hover_text("Locked or unavailable in this mode")
                            .clicked()
                            && active.number != u.number
                        {
                            self.part_change =
                                self.revision.zip(target).map(|(r, t)| (c.id, t.id, r));
                        }
                    }
                });
        }
    }
    pub(super) fn increment_part_menu(&mut self, ui: &mut egui::Ui) {
        let Some(state) = &self.state else {
            return;
        };
        let Some(c) = state
            .schematic
            .components
            .iter()
            .find(|c| Some(c.id) == self.selection.single())
        else {
            return;
        };
        if ui.button("Configure Pin Swapping…").clicked() {
            self.configure_part_swap(c.id, false);
            ui.close();
            return;
        }
        if c.package_id.is_none() {
            return;
        }
        let parts = self.free_parts(state, c);
        let Some(u) = parts
            .iter()
            .find(|s| s.id == c.symbol_id)
            .and_then(|s| s.unit)
        else {
            return;
        };
        let next = parts
            .iter()
            .filter(|s| {
                s.unit
                    .is_some_and(|p| p.number != u.number && p.style == u.style)
            })
            .min_by_key(|s| {
                let n = s.unit.unwrap().number;
                (n <= u.number, n)
            });
        if next.is_none() {
            ui.label("No free part in this package");
        }
        if ui
            .add_enabled(
                next.is_some() && !c.part_options.locked && !c.part_options.lock_part,
                egui::Button::new("Increment Part Number"),
            )
            .clicked()
        {
            self.part_change = self.revision.zip(next).map(|(r, s)| (c.id, s.id, r));
            ui.close();
        }
    }

    pub(super) fn review_part_change(&mut self, ctx: &egui::Context) {
        let Some((id, target, revision)) = self.part_change else {
            return;
        };
        let Some(state) = self.state.clone() else {
            return;
        };
        let Some(c) = state.schematic.components.iter().find(|c| c.id == id) else {
            self.part_change = None;
            return;
        };
        let (Some(old), Some(new)) = (
            state.symbols.symbols.iter().find(|s| s.id == c.symbol_id),
            state.symbols.symbols.iter().find(|s| s.id == target),
        ) else {
            return;
        };
        let nets = eda_engine::connectivity::compile(&state);
        surface::tool("Change Component Part")
            .collapsible(false)
            .show(ctx, |ui| {
                ui.heading(format!(
                    "{} → {}",
                    old.part_designator(&c.designator),
                    new.part_designator(&c.designator)
                ));
                ui.horizontal(|ui| {
                    ui.label("Current");
                    for p in &old.pins {
                        ui.label(&p.number);
                    }
                });
                if let Some(fp) = state
                    .footprints
                    .footprints
                    .iter()
                    .find(|f| Some(f.id) == c.footprint_id)
                {
                    super::super::library::preview_models(ui, new, fp, &mut self.preview_pin);
                }
                for p in &old.pins {
                    if let Some(net) = nets.iter().find(|n| {
                        (n.wired || !n.names.is_empty() || n.pins.len() > 1)
                            && n.pins
                                .iter()
                                .any(|v| v.component_id == id && v.symbol_pin_id == p.id)
                    }) {
                        let name = net.names.first().map_or("connected wire", String::as_str);
                        let to = new
                            .pins
                            .iter()
                            .find(|n| n.position == p.position)
                            .map_or("wire loses pin contact", |n| n.number.as_str());
                        ui.label(format!("{name}: pad {} → {to}", p.number));
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Apply").clicked() {
                        if self.revision == Some(revision) {
                            self.execute(Command::SetComponentUnit {
                                component_id: id,
                                symbol_id: target,
                            });
                        } else {
                            self.status =
                                "Project changed. Select the part again to review its pin mapping."
                                    .into();
                        }
                        self.part_change = None;
                    }
                    if ui.button("Cancel").clicked() {
                        self.part_change = None;
                    }
                });
            });
    }
}

fn same_slot(state: &ProjectState, a: Id, b: Id) -> bool {
    let symbol = |id| state.symbols.symbols.iter().find(|s| s.id == id);
    symbol(a)
        .zip(symbol(b))
        .is_some_and(|(a, b)| a.overlaps_unit(b))
}

impl DesktopApp {
    pub(super) fn board_units(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        board: &eda_model::BoardComponent,
    ) {
        let sch = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        let mut units: Vec<_> = sch
            .components
            .iter()
            .filter(|c| c.package_id == Some(board.source_component_id))
            .collect();
        let mut toggle = None;
        {
            ui.collapsing("General · Swapping Options", |ui| {
                let mut enabled = board.swap_enabled == Some(true);
                if ui
                    .checkbox(
                        &mut enabled,
                        if units.is_empty() {
                            "Enable Pin Swapping"
                        } else {
                            "Enable Part Swapping"
                        },
                    )
                    .changed()
                {
                    toggle = Some(Command::SignalTools {
                        spec: eda_engine::signals::Action::EnableSwapping {
                            component: board.id,
                            enabled,
                        },
                    });
                }
            });
        }
        if let Some(command) = toggle {
            self.execute(command);
            return;
        }
        if ui.button("Configure Pin/Part Swapping…").clicked() {
            self.configure_part_swap(board.id, true);
            return;
        }
        if board.pending_gate_swap.is_some()
            && ui.button("Review pending schematic update…").clicked()
        {
            self.review_back_annotation = true;
        }
        if units.is_empty() {
            return;
        }
        let label = |c: &eda_model::Component| {
            state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == c.symbol_id)
                .unwrap()
                .part_designator(&c.designator)
        };
        units.sort_by_key(|c| label(c));
        ui.collapsing("Schematic parts", |ui| {
            for (i, c) in units.iter().enumerate() {
                let sheet = sch
                    .sheets
                    .iter()
                    .find(|s| s.id == c.sheet_id)
                    .map_or("", |s| s.name.as_str());
                ui.label(format!("{} · {sheet}", label(c)));
                for other in units[i + 1..]
                    .iter()
                    .filter(|_| board.pending_gate_swap.is_none())
                {
                    if !c.part_options.lock_part
                        && !other.part_options.lock_part
                        && eda_engine::multipart::interchangeable(
                            state,
                            c.symbol_id,
                            other.symbol_id,
                        )
                        && ui
                            .button(format!("Swap {} and {}…", label(c), label(other)))
                            .clicked()
                    {
                        self.gate_swap = self.revision.map(|r| (c.id, other.id, r));
                    }
                }
            }
        });
    }
    pub(super) fn review_gate_swap(&mut self, ctx: &egui::Context) {
        let Some((first, second, rev)) = self.gate_swap else {
            return;
        };
        let Some(state) = &self.state else {
            return;
        };
        let sch = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        let Some((a, b)) = sch
            .components
            .iter()
            .find(|c| c.id == first)
            .zip(sch.components.iter().find(|c| c.id == second))
        else {
            self.gate_swap = None;
            return;
        };
        let sym = |id| state.symbols.symbols.iter().find(|s| s.id == id);
        let Some((sa, sb)) = sym(a.symbol_id).zip(sym(b.symbol_id)) else {
            return;
        };
        let mut apply = false;
        surface::tool("Swap package gates").show(ctx, |ui| {
            let left = sa.part_designator(&a.designator);
            let right = sb.part_designator(&b.designator);
            ui.heading(format!("{left} <-> {right}"));
            for pin in &sa.pins {
                if let Some(other) = sb.pins.iter().find(|p| p.position == pin.position) {
                    ui.label(format!("Pad {} <-> pad {}", pin.number, other.number));
                }
            }
            ui.label("Exchange these PCB pad nets and their connected copper. Design → Update Schematics transfers the part assignments back to the drawing.");
            apply = ui.button("Swap on PCB").clicked();
            if ui.button("Cancel").clicked() { self.gate_swap = None; }
        });
        if apply {
            if self.revision == Some(rev) {
                if self.execute_result(Command::StageBoardGateSwap { first, second }) {
                    self.status = "Gates swapped on PCB. Use Design → Update Schematics to review the part assignments.".into();
                }
            } else {
                self.status = "Project changed. Review the gate assignments again.".into();
            }
            self.gate_swap = None;
        }
    }
}

impl DesktopApp {
    pub(super) fn back_annotation_dialog(&mut self, ctx: &egui::Context) {
        if self.review_back_annotation
            && let Some(s) = &self.state
            && let Err(e) = s.manifest.require(&[
                eda_model::DocumentKind::Schematic,
                eda_model::DocumentKind::Pcb,
            ])
        {
            self.status = e;
            self.review_back_annotation = false;
        }
        if !self.review_back_annotation {
            return;
        }
        let Some(state) = &self.state else {
            return;
        };
        let mut open = true;
        let mut action = None;
        let mut reverse = None;
        let mut jumper = None;
        surface::tool("Update Schematics · Engineering Change Order")
            .open(&mut open)
            .show(ctx, |ui| {
                let mut rows = 0;
                for board in &state.pcb.components {
                    if eda_engine::connections::pending(state, board) {
                        rows += 1;
                        let labels =
                            footprint_manager::binding_labels(&state.footprints.footprints);
                        let model = labels.get(&board.footprint_id).map_or("?", String::as_str);
                        ui.strong(format!(
                            "{} · Jumper · {model} · {}",
                            board.designator,
                            board.connections.comment.as_deref().unwrap_or_default()
                        ));
                        if ui.button("Update footprint and Comment").clicked() {
                            jumper = Some(board.id);
                        }
                    }
                    let Some(swap) = board.pending_gate_swap else {
                        continue;
                    };
                    rows += 1;
                    let label = |id: Id| {
                        state
                            .symbols
                            .symbols
                            .iter()
                            .find(|s| s.id == id)
                            .map_or_else(
                                || id.to_string(),
                                |s| s.part_designator(&board.designator),
                            )
                    };
                    ui.push_id(board.id, |ui| {
                        let left = label(swap.first_symbol);
                        let right = label(swap.second_symbol);
                        ui.strong(format!("Change Sub-Part ID · {left} <-> {right}"));
                        ui.horizontal(|ui| {
                            if ui.button("Reverse PCB swap").clicked() {
                                reverse = Some(board.id);
                            }
                            if ui.button("Execute schematic change").clicked() {
                                action = Some((board.id, true));
                            }
                            if ui
                                .button("Discard request")
                                .on_hover_text("Keep PCB edits for review in Update PCB Document")
                                .clicked()
                            {
                                action = Some((board.id, false));
                            }
                        });
                    });
                }
                if rows == 0 {
                    ui.label("No PCB gate swaps await a schematic update.");
                }
            });
        self.review_back_annotation = open;
        if let Some(component) = jumper {
            self.execute(Command::Connections {
                edit: eda_engine::connections::Edit::BackAnnotate { component },
            });
        }
        if let Some(component) = reverse {
            self.execute(Command::SignalTools {
                spec: eda_engine::signals::Action::ReverseGateSwap { component },
            });
        }
        if let Some((board_component_id, back_annotate)) = action
            && self.execute_result(Command::ResolveBoardGateSwap {
                board_component_id,
                back_annotate,
            })
        {
            self.status = if back_annotate {
                "Applied PCB gate assignments to the schematic"
            } else {
                "Discarded the back-annotation request. PCB pad assignments are retained."
            }
            .into();
        }
    }
}

pub(super) struct ManualSwap {
    revision: ProjectRevision,
    source: Option<Id>,
    pairs: HashSet<(Id, Id)>,
    targets: Vec<(Id, Point)>,
}
impl DesktopApp {
    fn swap_message(&mut self, message: String) {
        self.diagnostics.swap = self.revision.map(|rev| (rev, message.clone()));
        self.status = message;
    }

    pub(super) fn begin_manual_swap(&mut self) {
        self.bar_tool(Tool::Select);
        if !self.preferences.pin_swapping {
            self.swap_message(
                "Pin Swapping is off. Enable it in Interactive Routing → Tab → Properties.".into(),
            );
            return;
        }
        let (Some(mut s), Some(revision)) = (self.state.clone(), self.revision) else {
            return;
        };
        if let Some(full) = &self.documents.full_schematic {
            s.schematic.clone_from(full);
        }
        let mut pairs = HashSet::new();
        let mut pads = std::collections::HashMap::new();
        let mut reason =
            "Configure and enable two unlocked interchangeable gates first".to_string();
        for board in &s.pcb.components {
            let units: Vec<_> = s
                .schematic
                .components
                .iter()
                .filter(|c| c.package_id == Some(board.source_component_id))
                .collect();
            for (i, left) in units.iter().enumerate() {
                for right in &units[..i] {
                    if !eda_engine::multipart::interchangeable(&s, left.symbol_id, right.symbol_id)
                    {
                        continue;
                    }
                    match eda_engine::multipart::interactive_pads(&s, left.id, right.id) {
                        Ok([a, b]) => {
                            pairs.insert((left.id, right.id));
                            pairs.insert((right.id, left.id));
                            pads.extend(a.into_iter().map(|p| (p, left.id)));
                            pads.extend(b.into_iter().map(|p| (p, right.id)));
                        }
                        Err(e) => reason = e.to_string(),
                    }
                }
            }
        }
        if pairs.is_empty() {
            self.swap_message(reason);
            return;
        }
        let targets = eda_engine::geometry::lands(&s)
            .into_iter()
            .filter_map(|c| Some((*pads.get(&c.object_id)?, c.anchor())))
            .collect();
        self.manual_swap = Some(ManualSwap {
            revision,
            source: None,
            pairs,
            targets,
        });
        self.status =
            "Interactive Part Swapping · select a highlighted source pad · Esc cancels".into();
    }
    pub(super) fn manual_swap_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        painter: &egui::Painter,
        view: &View,
    ) {
        let Some(draft) = &mut self.manual_swap else {
            return;
        };
        if self.revision != Some(draft.revision) || response.secondary_clicked() {
            self.manual_swap = None;
            self.status = "Part swapping canceled".into();
            return;
        }
        painter.rect_filled(painter.clip_rect(), 0., Color32::from_black_alpha(148));
        let mut hits = vec![];
        for &(gate, point) in &draft.targets {
            let source = Some(gate) == draft.source;
            if !source
                && draft
                    .source
                    .is_some_and(|first| !draft.pairs.contains(&(first, gate)))
            {
                continue;
            }
            let at = view.screen(point);
            painter.circle_stroke(
                at,
                9.,
                Stroke::new(
                    2.,
                    if source {
                        Color32::YELLOW
                    } else {
                        Color32::LIGHT_GREEN
                    },
                ),
            );
            if !source
                && let Some(pointer) = response.hover_pos()
                && pointer.distance(at) <= 10.
            {
                hits.push((pointer.distance(at), gate));
            }
        }
        if response.clicked() || response.hovered() && ui.input(|i| i.key_pressed(egui::Key::Enter))
        {
            if let Some((_, gate)) = hits.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)) {
                if let Some(first) = draft.source {
                    self.manual_swap = None;
                    if self.execute_result(Command::InteractiveGateSwap {
                        first,
                        second: gate,
                    }) {
                        self.swap_message("PCB gates swapped · Design → Update Schematics to review Change Sub-Part ID".into());
                    } else {
                        self.swap_message(self.status.clone());
                    }
                } else {
                    draft.source = Some(gate);
                    self.status = "Select a highlighted target gate pad · Esc cancels".into();
                }
            } else {
                self.swap_message("Choose a highlighted eligible pad · Esc cancels".into());
            }
        }
    }
}

/// Package choices do not affect the simulation mask on other units.
pub(super) fn participation(
    ui: &mut egui::Ui,
    opts: &mut eda_model::schematic::PartOptions,
    package_editable: bool,
    multipart: bool,
) {
    ui.add_enabled_ui(package_editable, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("Type");
            egui::ComboBox::from_id_salt("component_type")
                .selected_text(opts.component_type())
                .show_ui(ui, |ui| {
                    if opts.linked_hardware {
                        ui.selectable_value(
                            &mut opts.exclude_from_bom,
                            false,
                            "Mechanical (linked)",
                        );
                        ui.selectable_value(&mut opts.exclude_from_bom, true, "Graphical (linked)");
                    } else if opts.mechanical.is_some() {
                        ui.selectable_value(&mut opts.exclude_from_bom, false, "Mechanical");
                        ui.selectable_value(&mut opts.exclude_from_bom, true, "Graphical");
                    } else {
                        for (name, only, no_bom) in [
                            ("Standard", false, false),
                            ("Jumper", false, false),
                            ("Standard (No BOM)", false, true),
                            ("Schematic Only", true, opts.exclude_from_bom),
                        ] {
                            if ui
                                .selectable_label(opts.component_type() == name, name)
                                .clicked()
                            {
                                opts.jumper = name == "Jumper";
                                opts.schematic_only = only;
                                opts.exclude_from_bom = no_bom;
                            }
                        }
                    }
                });
        });
        if opts.linked_hardware {
            let mut on_board = !opts.schematic_only;
            ui.checkbox(&mut on_board, "On board");
            opts.schematic_only = !on_board;
        }
        if opts.mechanical.is_none() {
            ui.checkbox(
                &mut opts.exclude_from_pos_files,
                "Exclude from position files",
            );
            if opts.source_footprint.is_some() {
                ui.small(format!(
                    "Source in_pos_files · {}",
                    match opts.source_in_pos_files {
                        Some(true) => "yes",
                        Some(false) => "no",
                        None => "absent (included)",
                    }
                ));
            }
        }
        if opts.schematic_only || opts.linked_hardware {
            ui.checkbox(&mut opts.exclude_from_bom, "Exclude from BOM");
        }
        ui.checkbox(&mut opts.dnp, "Not Fitted (base)");
    });
    if opts.mechanical.is_none() {
        ui.checkbox(
            &mut opts.exclude_from_sim,
            if multipart {
                "Exclude unit from simulation"
            } else {
                "Exclude from simulation"
            },
        );
    }
    ui.small(if opts.linked_hardware {
        "Linked hardware · no simulation terminals. Review placement changes in ECO. Purchasing follows the schematic. Pick and place follows PCB settings."
    } else if opts.mechanical.is_some() {
        if opts.exclude_from_sim {
            "Pinless · no PCB · simulation excluded"
        } else {
            "Pinless · no PCB · no simulation terminals"
        }
    } else if opts.schematic_only {
        "Electrical pins stay connected · no PCB transfer"
    } else {
        "Transfers to PCB with a mapped footprint"
    });
    if multipart {
        ui.small("Type and fitting apply to the whole package.");
    }
}
