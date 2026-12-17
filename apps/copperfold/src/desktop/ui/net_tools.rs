//! Net-wide routing edits, with a revision-bound choice for locked copper.
use super::*;
use eda_engine::unroute::{duplicates, routing};

fn name(state: &ProjectState, net: Option<Id>) -> &str {
    net.and_then(|id| state.pcb.nets.iter().find(|n| n.id == id))
        .map_or("all nets", |n| &n.name)
}

impl DesktopApp {
    pub(super) fn clean_tracks(&mut self, net_id: Option<Id>) {
        let Some(s) = &self.state else { return };
        let count = duplicates(&s.pcb, net_id).intervals.len();
        let scope = name(s, net_id).to_owned();
        if count == 0 {
            self.status = format!("No removable stacked segments on {scope}");
        } else if self.execute_result(Command::CleanNets { net_id }) {
            self.status = format!("Cleaned {scope} · stacked segments removed {count}");
        }
    }

    pub(super) fn request_unroute(&mut self, net: Option<Id>) {
        let (Some(s), Some(rev)) = (&self.state, self.revision) else {
            return;
        };
        if routing(&s.pcb, net, true).locked > 0 {
            self.unroute_pending = Some((rev, net));
        } else {
            self.clear_routing(net, false);
        }
    }

    fn clear_routing(&mut self, net: Option<Id>, include_locked: bool) {
        let Some(s) = &self.state else { return };
        let result = routing(&s.pcb, net, include_locked);
        let scope = name(s, net).to_owned();
        let command = match net {
            Some(net_id) => Command::UnrouteNet {
                net_id,
                include_locked: Some(include_locked),
            },
            None => Command::UnrouteAll { include_locked },
        };
        if result.ids.is_empty() {
            self.status = format!("No removable routing on {scope}");
        } else if self.execute_result(command) {
            self.status = format!(
                "Un-routed {scope} · {} tracks · {} vias",
                result.tracks,
                result.ids.len() - result.tracks
            );
        }
    }

    pub(super) fn unroute_dialog(&mut self, ctx: &egui::Context) {
        let Some((revision, net)) = self.unroute_pending else {
            return;
        };
        if Some(revision) != self.revision || self.tab != Tab::Pcb {
            self.unroute_pending = None;
            self.status = "Board changed · choose routing again".into();
            return;
        }
        let Some(s) = &self.state else { return };
        let result = routing(&s.pcb, net, true);
        let mut choice = None;
        let modal = egui::Modal::new(egui::Id::unique("locked_unroute")).show(ctx, |ui| {
            ui.heading(format!("Un-Route {}", name(s, net)));
            ui.label(format!(
                "{} of {} routing objects are locked.",
                result.locked,
                result.ids.len()
            ));
            ui.label("Include locked copper in this operation?");
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
                if ui.button("Keep Locked").clicked() {
                    choice = Some(false);
                }
                if ui.button("Include Locked").clicked() {
                    choice = Some(true);
                }
            });
        });
        if let Some(include) = choice {
            self.unroute_pending = None;
            self.clear_routing(net, include);
        } else if modal.should_close() {
            self.unroute_pending = None;
            self.status = "Un-Route canceled".into();
        }
    }

    pub(super) fn net_tool_canvas(
        &mut self,
        r: &egui::Response,
        p: &egui::Painter,
        v: &View,
        s: &ProjectState,
    ) {
        if self.unroute_pending.is_some() || self.net_name_query.is_some() {
            return;
        }
        if r.secondary_clicked() {
            self.reset_editor_interaction();
            return;
        }
        let Some(at) = r.hover_pos() else { return };
        r.ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        let accept = r.clicked() || r.ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let Some(hit) = self.route_target(s, v, at) else {
            if accept {
                self.net_name_query = Some(String::new());
            }
            return;
        };
        let net = Some(hit.net);
        let label = name(s, net);
        p.circle_stroke(v.screen(hit.position), 9., Stroke::new(2., Color32::YELLOW));
        let message = if self.tool == Tool::CleanNet {
            let plan = duplicates(&s.pcb, net);
            for piece in &plan.intervals {
                p.line_segment(
                    piece.ends.map(|point| v.screen(point)),
                    Stroke::new(3., Color32::YELLOW),
                );
            }
            if accept {
                self.clean_tracks(net);
            }
            format!("Clean {label} · stacked segments {}", plan.intervals.len())
        } else {
            let result = routing(&s.pcb, net, true);
            if accept {
                self.request_unroute(net);
            }
            format!(
                "Un-route {label} · {} tracks · {} vias · {} locked",
                result.tracks,
                result.ids.len() - result.tracks,
                result.locked
            )
        };
        connection_hint(p, r.rect, at, &message);
    }
}
