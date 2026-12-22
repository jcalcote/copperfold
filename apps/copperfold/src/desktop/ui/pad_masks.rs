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
    pub(super) fn pad_masks(&mut self, ui: &mut egui::Ui, pad: &PcbPad, surface: bool) {
        let draft = self.pad_masks.get_or_insert_with(|| pad.into());
        if draft.original.id != pad.id {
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
            if (i == 1 && !surface) || (i == 2 && surface) {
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
                        mask_expansion: front,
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
    }

    pub(super) fn via_tenting(&mut self, ui: &mut egui::Ui, vias: &[&eda_model::Via]) {
        for (side, label) in ["Tent top", "Tent bottom"].into_iter().enumerate() {
            let mut covered = vias.iter().all(|v| v.tented[side]);
            let mixed = !covered && vias.iter().any(|v| v.tented[side]);
            if ui
                .add(egui::Checkbox::new(&mut covered, label).indeterminate(mixed))
                .changed()
            {
                self.execute(Command::SetViaTenting {
                    via_ids: vias.iter().map(|v| v.id).collect(),
                    top: (side == 0).then_some(covered),
                    bottom: (side == 1).then_some(covered),
                });
            }
        }
    }
}
