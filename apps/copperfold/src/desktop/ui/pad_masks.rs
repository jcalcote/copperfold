use super::*;
use eda_model::PcbPad;

pub(super) struct PadMasks {
    original: PcbPad,
    values: [String; 2],
}
impl PadMasks {
    pub(super) fn pending_edit(&self) -> bool {
        self.values != Self::from(&self.original).values
    }
}
impl From<&PcbPad> for PadMasks {
    fn from(pad: &PcbPad) -> Self {
        Self {
            original: pad.clone(),
            values: [pad.mask_expansion, pad.paste_expansion]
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
        for (i, name) in ["Solder mask", "Paste mask"].into_iter().enumerate() {
            if i == 1 && !surface {
                continue;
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
        if let [Some(mask_expansion), Some(paste_expansion)] = parsed {
            let changed =
                (mask_expansion, paste_expansion) != (pad.mask_expansion, pad.paste_expansion);
            if ui
                .add_enabled(current && changed, egui::Button::new("Apply Mask Settings"))
                .clicked()
            {
                self.pad_masks = None;
                self.execute(Command::SetPadExpansions {
                    pad_id: pad.id,
                    mask_expansion,
                    paste_expansion,
                });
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
