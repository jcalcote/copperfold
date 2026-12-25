use super::*;
use eda_model::PcbPad;

pub(super) struct PadMasks {
    original: PcbPad,
    values: [String; 3],
    tented: [bool; 2],
    no_paste: bool,
}
impl PadMasks {
    pub(super) fn pending_edit(&self) -> bool {
        let old = Self::from(&self.original);
        self.values != old.values || self.tented != old.tented || self.no_paste != old.no_paste
    }
}
impl From<&PcbPad> for PadMasks {
    fn from(pad: &PcbPad) -> Self {
        Self {
            original: pad.clone(),
            tented: pad.faces.as_ref().map_or([false; 2], |f| f.tented),
            no_paste: pad.faces.as_ref().is_some_and(|f| f.no_paste),
            values: [
                pad.faces
                    .as_ref()
                    .map_or(pad.mask_expansion, |f| f.solder[0]),
                pad.paste_expansion,
                pad.faces
                    .as_ref()
                    .map_or(pad.mask_expansion, |f| f.solder[1]),
            ]
            .map(|v| v.map_or_else(String::new, selection::width_mm)),
        }
    }
}
impl DesktopApp {
    pub(super) fn pad_masks(&mut self, ui: &mut egui::Ui, pad: &PcbPad, rear: Option<bool>) {
        let surface = rear.is_some();
        let draft = self.pad_masks.get_or_insert_with(|| pad.into());
        if draft.original.id != pad.id || draft.original != *pad && !draft.pending_edit() {
            *draft = pad.into();
        }
        let current = draft.original == *pad;
        if !current {
            ui.label("Pad changed while editing.");
            if ui.button("Reload Pad").clicked() {
                *draft = pad.into();
            }
        }
        ui.label("Radial expansion (mm)");
        for (i, name) in ["Solder mask · front", "Paste mask", "Solder mask · back"]
            .into_iter()
            .enumerate()
        {
            if (i == 1 && !surface) || (i != 1 && rear.is_some_and(|r| r != (i == 2))) {
                continue;
            }
            if i == 1 {
                ui.checkbox(&mut draft.no_paste, "Disable paste");
            } else {
                ui.checkbox(
                    &mut draft.tented[i / 2],
                    if i == 0 { "Tent front" } else { "Tent back" },
                );
            }
            ui.label(name);
            ui.add(egui::TextEdit::singleline(&mut draft.values[i]).hint_text("From rule"));
        }
        if draft.pending_edit()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.pad_masks = None;
            ui.memory_mut(|m| m.stop_text_input());
            return;
        }
        let parsed = draft.values.each_ref().map(|s| {
            if s.trim().is_empty() {
                Some(None)
            } else {
                eda_model::units::parse_length(s, Unit::Millimeter)
                    .ok()
                    .map(Some)
            }
        });
        if let [Some(front), Some(paste_expansion), Some(back)] = parsed {
            let changed = draft.pending_edit();
            if ui
                .add_enabled(current && changed, egui::Button::new("Apply Mask Settings"))
                .clicked()
            {
                let faces = eda_model::pcb::PadFaces {
                    solder: [front, back],
                    tented: draft.tented,
                    no_paste: draft.no_paste,
                };
                let cmd = if !faces.no_paste
                    && faces.tented == [false; 2]
                    && (surface || front == back)
                {
                    Command::SetPadExpansions {
                        pad_id: pad.id,
                        mask_expansion: if rear == Some(true) { back } else { front },
                        paste_expansion,
                    }
                } else {
                    Command::SetPadFaces {
                        pad_id: pad.id,
                        faces,
                        paste_expansion,
                    }
                };
                if self.execute_result(cmd) {
                    self.pad_masks = None;
                }
            }
        } else {
            ui.label("Enter a signed length or clear the field to inherit the rule.");
        }
        if self.pad_masks.as_ref().is_some_and(PadMasks::pending_edit)
            && ui.button("Cancel Mask Settings").clicked()
        {
            self.pad_masks = None;
        }
    }

    pub(super) fn via_tenting(
        &mut self,
        ui: &mut egui::Ui,
        board: &eda_model::Board,
        vias: &[&eda_model::Via],
    ) {
        use eda_engine::export::protection;
        ui.strong("Solder Mask Expansion");
        let locked = vias.iter().any(|v| v.locked);
        if locked {
            ui.label("Unlock selected vias to edit.");
        }
        let mut activate = ui
            .stack()
            .iter()
            .any(|layer| layer.tags().contains("panel-activated"));
        for (side, label) in ["Tent top", "Tent bottom"].into_iter().enumerate() {
            let mut covered = vias.iter().all(|v| v.tented[side]);
            let mixed = !covered && vias.iter().any(|v| v.tented[side]);
            let inherited = vias.iter().all(|v| v.protection.inherit_tenting[side]);
            let source = if inherited {
                "Board"
            } else if vias.iter().any(|v| v.protection.inherit_tenting[side]) {
                "Mixed source"
            } else {
                "Explicit"
            };
            let applies = vias.iter().all(|v| v.layer_mask & (1 << side) != 0);
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(applies && !locked, |ui| {
                    let check = ui.add_sized(
                        [100., 20.],
                        egui::Checkbox::new(&mut covered, label).indeterminate(mixed),
                    );
                    if check.enabled() && (activate || check.clicked()) {
                        check.request_focus();
                        activate = false;
                    }
                    highlight_focus(ui, &check);
                    if check.changed() {
                        self.execute(Command::SetViaTenting {
                            via_ids: vias.iter().map(|v| v.id).collect(),
                            top: (side == 0).then_some(covered),
                            bottom: (side == 1).then_some(covered),
                        });
                    }
                });
                ui.add_sized([80., 20.], egui::Label::new(source));
                let reset = ui
                    .add_enabled(applies && !locked && !inherited, egui::Button::new("Reset"))
                    .on_hover_text(format!(
                        "Use board setting · {}",
                        if board.via_tenting[side] {
                            "Tented"
                        } else {
                            "Open"
                        }
                    ));
                highlight_focus(ui, &reset);
                if reset.clicked() {
                    self.execute(Command::ResetViaTenting {
                        via_ids: vias.iter().map(|v| v.id).collect(),
                        bottom: side == 1,
                    });
                }
            });
            if !applies {
                ui.small("A selected via does not reach this face.");
            }
        }
        ui.strong("Via fabrication");
        let mut summaries = std::collections::BTreeMap::new();
        for v in vias {
            let choices = protection::choices(board, v);
            let mut details = vec![protection::span(board, v)];
            for c in choices
                .iter()
                .filter(|c| c.feature != "Tenting" || !c.applicable && c.enabled)
            {
                details.push(format!(
                    "{} {} · {} · {}",
                    c.scope,
                    c.feature,
                    c.source(),
                    c.status()
                ));
            }
            *summaries.entry(details.join("\n")).or_insert(0) += 1;
        }
        for (text, count) in summaries {
            if vias.len() > 1 {
                ui.strong(format!("{count} selected"));
            }
            ui.label(text);
        }
    }
}

fn highlight_focus(ui: &egui::Ui, response: &egui::Response) {
    if response.has_focus() {
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        ui.painter().rect_stroke(
            response.rect.expand(1.),
            2.,
            egui::Stroke::new(1., ui.visuals().text_color()),
            egui::StrokeKind::Outside,
        );
    }
}

pub(super) fn inspect(ui: &mut egui::Ui, s: &ProjectState, pad: &PcbPad) {
    let Some(land) = s
        .footprints
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .find(|p| p.id == pad.footprint_pad_id)
    else {
        return;
    };
    let intent = pad.source_tenting.or(land.source_tenting);
    let mut source = intent.unwrap_or_default();
    if s.pcb
        .components
        .iter()
        .any(|c| c.id == pad.component_id && c.bottom)
    {
        source.reverse();
    }
    let rules = eda_engine::checks::constraints(s);
    let shapes = eda_engine::geometry::lands(s);
    if intent.is_some() {
        ui.label("KiCad tenting is descriptive. Layers and native overrides control openings.");
    }
    for (i, face) in ["Top", "Bottom"].into_iter().enumerate() {
        let expansion =
            [rules.top_mask_expansion, rules.bottom_mask_expansion][i].unwrap_or_default();
        let open = eda_engine::solder_mask::openings(s, &shapes, 1 << i, expansion)
            .iter()
            .any(|c| c.object_id == pad.id);
        if intent.is_none() {
            ui.label(format!(
                "{face} · mask {}",
                if open { "open" } else { "closed" }
            ));
            continue;
        }
        let intent = match source[i] {
            Some(true) => "yes",
            Some(false) => "no",
            None => "inherit",
        };
        ui.label(format!(
            "{face} · source {intent} · mask {}",
            if open { "open" } else { "closed" }
        ));
    }
}
