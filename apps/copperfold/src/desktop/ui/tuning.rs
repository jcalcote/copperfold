//! Docked tuning profiles and on-board previews share the same engine action.
mod canvas;
mod properties;
use super::*;
use eda_engine::signals::{
    self, Action, Tune,
    pattern::{measured_mm, net_mm},
};
use eda_model::tuning::{Goal, Pattern, Profile, Shape, Style};

#[derive(Default)]
pub(super) struct State {
    last: Profile,
    edit: Option<Edit>,
    search: String,
    hide_gauge: bool,
    help: bool,
}
struct Edit {
    revision: Option<ProjectRevision>,
    ids: Vec<Id>,
    profile: Profile,
    layer: Layer,
    tune: Option<Tune>,
    paused: bool,
    pickup: Option<Point>,
    sweep: Option<u32>,
    drag: Option<canvas::Drag>,
    trial: Option<(Action, Result<ProjectState, String>)>,
}
impl Edit {
    fn action(&self) -> Action {
        if let Some(t) = &self.tune {
            let mut profile = self.profile.clone();
            if let Some(n) = self.sweep {
                profile.lobes = profile.lobes.min(n);
            }
            return Action::PlacePattern {
                tune: t.clone(),
                profile,
            };
        }
        if self.ids.len() > 1 {
            return Action::PatternStyle {
                ids: self.ids.clone(),
                style: self.profile.style,
                layer: Some(self.layer),
            };
        }
        Action::RevisePattern {
            id: self.ids[0],
            profile: self.profile.clone(),
            layer: Some(self.layer),
        }
    }
    fn preview(&mut self, s: &ProjectState) -> &Result<ProjectState, String> {
        let cmd = self.action();
        if self.trial.as_ref().is_none_or(|(a, _)| a != &cmd) {
            let next = signals::preview(s, &cmd).map_err(|e| e.to_string());
            self.trial = Some((cmd, next));
        }
        &self.trial.as_ref().unwrap().1
    }
}
impl State {
    pub(super) fn active(&self) -> bool {
        self.edit
            .as_ref()
            .is_some_and(|e| e.tune.is_some() || e.drag.is_some())
    }
    pub(super) fn cancel(&mut self) {
        self.edit = None;
        self.help = false;
    }
}

impl DesktopApp {
    pub(super) fn tune_buttons(&mut self, ui: &mut egui::Ui, hit: Option<(Id, usize)>) {
        for (label, paired) in [
            ("Interactive Length Tuning", false),
            ("Interactive Diff Pair Length Tuning", true),
        ] {
            if ui.button(label).clicked() {
                ui.close();
                let (track, segment) = hit.unwrap_or_default();
                if hit.is_some()
                    && !self.state.as_ref().is_some_and(|s| {
                        s.pcb
                            .tracks
                            .iter()
                            .any(|a| a.id == track && a.layer == self.layer && self.allows(track))
                    })
                {
                    self.status = "Select a straight run on the active layer".into();
                    return;
                }
                self.reset_editor_interaction();
                self.selection.replace(None);
                let profile = self.tuning.last.clone();
                self.tuning.edit = Some(Edit {
                    revision: self.revision,
                    ids: vec![],
                    profile: profile.clone(),
                    layer: self.layer,
                    tune: Some(Tune {
                        track,
                        segment,
                        paired,
                        added_um: profile.target_um,
                        lobes: profile.lobes,
                        flat_um: profile.flat_um,
                        reverse: profile.reverse,
                        offset_um: 0,
                    }),
                    paused: hit.is_some(),
                    pickup: None,
                    sweep: None,
                    drag: None,
                    trial: None,
                });
                self.reveal(PanelTab::Properties);
                self.status = "Choose a routed track · Tab for Properties".into();
            }
        }
    }

    pub(super) fn pick_pattern_member(&mut self, id: Option<Id>, toggle: bool) {
        let Some(g) = self.state.as_ref().and_then(|s| s.pcb.pattern(id?)) else {
            self.selection.canvas_pick(id, toggle);
            return;
        };
        let members: Vec<_> = g.members().collect();
        if !self.targets_allowed(members.iter().copied()) {
            self.status = "Clear the selection filter to select all pattern members".into();
            return;
        }
        let deselect = members.iter().all(|i| self.selection.ids.contains(i));
        if !toggle {
            self.selection.replace(None);
        }
        self.selection.ids.retain(|i| !members.contains(i));
        if !deselect {
            self.selection.ids.extend(members);
            self.selection.ids.sort_unstable();
            self.reveal(PanelTab::Properties);
        }
        self.tuning.cancel();
    }
    pub(super) fn selected_patterns(&self, s: &ProjectState) -> Option<Vec<Id>> {
        if self.selection.ids.is_empty() || s.pcb.board.patterns.is_empty() {
            return None;
        }
        let mut ids = vec![];
        for &id in &self.selection.ids {
            let g = s.pcb.pattern(id)?;
            if !ids.contains(&g.id) {
                if !g
                    .members()
                    .all(|i| self.selection.ids.contains(&i) && self.allows(i))
                {
                    return None;
                }
                ids.push(g.id);
            }
        }
        Some(ids)
    }
    fn sync_pattern(&mut self) {
        if self
            .tuning
            .edit
            .as_ref()
            .is_some_and(|e| e.revision != self.revision)
        {
            self.tuning.cancel();
        }
        if self.tuning.active() {
            return;
        }
        let Some(s) = self.state.as_ref() else {
            return;
        };
        let Some(ids) = self
            .selected_patterns(s)
            .filter(|_| self.tool == Tool::Select)
        else {
            self.tuning.cancel();
            return;
        };
        if self.tuning.edit.as_ref().is_some_and(|e| e.ids == ids) {
            return;
        }
        let g = s.pcb.pattern(ids[0]).unwrap();
        self.tuning.edit = Some(Edit {
            revision: self.revision,
            ids,
            profile: g.profile.clone(),
            layer: g.layer,
            tune: None,
            paused: false,
            pickup: None,
            sweep: None,
            drag: None,
            trial: None,
        });
    }
    fn commit_pattern(&mut self, e: &mut Edit) -> bool {
        if e.revision != self.revision {
            return false;
        }
        let spec = e.action();
        let selected = e.ids.clone();
        if !self.execute_result(Command::SignalTools { spec }) {
            return false;
        }
        self.tuning.last = e.profile.clone();
        self.tuning.last.offset_um = 0;
        self.tuning.last.shift_um = 0;
        self.tuning.last.rotation_deg = 0;
        self.tuning.last.pivot = 0;
        self.tuning.last.run = None;
        self.selection.replace(None);
        if let Some(t) = &mut e.tune {
            t.track = Id::nil();
            e.pickup = None;
            e.sweep = None;
            t.offset_um = 0;
            e.profile = self.tuning.last.clone();
            e.revision = self.revision;
            e.paused = false;
            e.trial = None;
            self.status = "Length tuning placed · pick another run or Esc to exit".into();
        } else if let Some(s) = &self.state {
            self.selection.ids = s
                .pcb
                .board
                .patterns
                .iter()
                .filter(|p| selected.contains(&p.id))
                .flat_map(Pattern::members)
                .collect();
            self.selection.ids.sort_unstable();
            self.status = "Tuning pattern updated · review skew and DRC".into();
        }
        true
    }
    pub(super) fn explode_menu(&mut self, ui: &mut egui::Ui) {
        let ids = self
            .state
            .as_ref()
            .and_then(|s| self.selected_patterns(s))
            .unwrap_or_default();
        if ui
            .add_enabled(
                ids.len() == 1,
                egui::Button::new("Explode Length Tuning to Free Primitives"),
            )
            .on_disabled_hover_text("Select one complete tuning pattern")
            .clicked()
        {
            ui.close();
            if self.execute_result(Command::SignalTools {
                spec: Action::ExplodePattern { id: ids[0] },
            }) {
                self.tuning.cancel();
                self.selection.replace(None);
                self.status = "Pattern exploded · Undo restores the tuning controls".into();
            }
        }
    }
    pub(super) fn pattern_keys(&mut self, ui: &egui::Ui) -> bool {
        if self.tool != Tool::Select
            || self.dragging
            || ui.ctx().text_edit_focused()
            || egui::Popup::is_any_open(ui.ctx())
        {
            return false;
        }
        let Some(s) = self.state.as_ref() else {
            return false;
        };
        if !self
            .selection
            .ids
            .iter()
            .any(|&i| s.pcb.pattern(i).is_some())
        {
            return false;
        }
        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::C)) {
            self.status = "Explode the tuning pattern before copying its free primitives".into();
            return true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            let Some(ids) = self.selected_patterns(s).filter(|v| v.len() == 1) else {
                self.status="Select one complete tuning pattern without other objects to restore its baseline".into();
                return true;
            };
            if self.execute_result(Command::SignalTools {
                spec: Action::RemovePattern { id: ids[0] },
            }) {
                self.selection.replace(None);
                self.tuning.cancel();
                self.status = "Baseline restored · Undo restores the pattern".into();
            }
            return true;
        }
        false
    }
}
