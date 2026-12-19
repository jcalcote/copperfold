//! PCB track and via geometry locks.
use super::*;
use crate::desktop::surface;

fn items(state: &ProjectState) -> impl Iterator<Item = (Id, &'static str, bool)> + '_ {
    state
        .pcb
        .tracks
        .iter()
        .map(|t| (t.id, "Track", t.locked))
        .chain(state.pcb.vias.iter().map(|v| (v.id, "Via", v.locked)))
}

impl DesktopApp {
    pub(super) fn select_locked(&mut self) {
        let Some(s) = &self.state else { return };
        let mut ids: Vec<_> = items(s).filter(|t| t.2).map(|t| t.0).collect();
        ids.sort_unstable();
        self.reset_editor_interaction();
        self.tool = Tool::Select;
        self.selection.replace(None);
        self.status = format!("{} locked tracks and vias selected", ids.len());
        self.selection.ids = ids;
        self.reveal(PanelTab::Properties);
    }

    pub(super) fn copper_lock_properties(&mut self, ui: &mut egui::Ui, state: &ProjectState) {
        if self.tab != Tab::Pcb
            || self.tool != Tool::Select
            || self.selection.ids.is_empty()
            || self.dragging
        {
            return;
        }
        let mut count = 0;
        let mut locked = 0;
        for (_, _, flag) in items(state).filter(|t| self.selection.contains(t.0)) {
            count += 1;
            locked += usize::from(flag);
        }
        if count != self.selection.ids.len() {
            return;
        }
        let mut enabled = locked == count;
        let mixed = locked > 0 && !enabled;
        if ui
            .add(egui::Checkbox::new(&mut enabled, "Locked").indeterminate(mixed))
            .on_hover_text(
                "Protect the selected tracks and vias from movement, resizing and removal",
            )
            .changed()
        {
            self.execute(Command::SetCopperLocked {
                object_ids: self.selection.ids.clone(),
                enabled,
            });
        }
    }

    pub(super) fn copper_lock_menu(&mut self, ui: &mut egui::Ui, state: &ProjectState, id: Id) {
        let Some((_, kind, mut enabled)) = items(state).find(|t| t.0 == id) else {
            return;
        };
        if ui
            .checkbox(&mut enabled, format!("{kind} Locked"))
            .changed()
        {
            self.execute(Command::SetCopperLocked {
                object_ids: vec![id],
                enabled,
            });
            ui.close();
        }
    }

    pub(super) fn confirm_locked_drag(&mut self, state: &ProjectState, id: Id) -> bool {
        if let Some((_, kind, true)) = items(state).find(|t| t.0 == id) {
            self.unlock_copper = Some((id, kind));
            true
        } else {
            false
        }
    }

    pub(super) fn unlock_dialog(&mut self, ctx: &egui::Context) {
        let Some((id, kind)) = self.unlock_copper else {
            return;
        };
        let mut unlock = false;
        let mut cancel = false;
        let modal = surface::dialog(ctx, "unlock copper").show(ctx, |ui| {
            ui.heading(format!("{kind} is locked"));
            ui.label("Unlock this object and drag it again to move it.");
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").clicked();
                unlock = ui.button("Unlock").clicked();
            });
        });
        if cancel || unlock || modal.should_close() {
            self.unlock_copper = None;
            if unlock
                && self.execute_result(Command::SetCopperLocked {
                    object_ids: vec![id],
                    enabled: false,
                })
            {
                self.status = format!("{kind} unlocked · drag to move");
            }
        }
    }
}
