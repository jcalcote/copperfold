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
    pub(super) fn protected_route(&self, state: &ProjectState, id: Id) -> bool {
        self.preferences.routing.protect_locked
            && items(state).any(|(object, _, locked)| object == id && locked)
    }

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
            self.unlock_copper = self.revision.map(|revision| (id, kind, revision));
            true
        } else {
            false
        }
    }

    pub(super) fn unlock_dialog(&mut self, ctx: &egui::Context) {
        let Some((id, kind, revision)) = self.unlock_copper else {
            return;
        };
        if self.revision != Some(revision) || self.tab != Tab::Pcb {
            self.unlock_copper = None;
            self.status = "Board changed · inspect the lock again".into();
            return;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_preselected_tracks_and_vias_do_not_offer_drag_handles() {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj");
        let mut state = eda_format::project_io::load_project(&fixture).unwrap();
        let view = View {
            pcb_origin: None,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(800.)),
            camera: Camera {
                center: Vec2::ZERO,
                scale: 100.,
                vertical: -1.,
            },
        };
        let via = &mut state.pcb.vias[0];
        via.locked = true;
        let via_pick = (via.id, via.position);
        let t = &mut state.pcb.tracks[0];
        t.locked = true;
        let [a, b] = [t.vertices[0], t.vertices[1]];
        let track_pick = (t.id, Point::new((a.x + b.x) / 2, (a.y + b.y) / 2));
        let active = t.layer;
        for (id, at) in [via_pick, track_pick] {
            let pick = |protect_locked| {
                route_handle_at(
                    &state,
                    &view,
                    view.screen(at),
                    true,
                    true,
                    PcbPick {
                        protect_locked,
                        active,
                        selected: Some(id),
                        filter: SelectionFilter {
                            components: false,
                            tracks: id == track_pick.0,
                            vias: id == via_pick.0,
                            ..Default::default()
                        },
                    },
                )
                .map(RouteHandle::id)
            };
            assert_eq!(pick(false), Some(id));
            assert_ne!(pick(true), Some(id));
        }
    }
}
