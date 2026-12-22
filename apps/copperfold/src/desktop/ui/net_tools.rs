//! Net-wide routing edits, with a revision-bound choice for locked copper.
use super::*;
use crate::desktop::surface;
use eda_engine::unroute::{duplicates, routing};

fn name(state: &ProjectState, net: Option<Id>) -> &str {
    net.and_then(|id| state.pcb.nets.iter().find(|n| n.id == id))
        .map_or("all nets", |n| &n.name)
}

fn removal_color(locked: bool) -> Color32 {
    if locked {
        Color32::ORANGE
    } else {
        Color32::YELLOW
    }
}

pub(super) struct Pending {
    revision: ProjectRevision,
    command: Command,
    scope: String,
    locked: usize,
    total: usize,
}
impl DesktopApp {
    // Pick within each foil first. An inactive pad must not hide the
    // active track, even where their projected centers coincide.
    fn removal_hit(
        &self,
        s: &ProjectState,
        v: &View,
        at: Pos2,
    ) -> Result<Option<(Id, Id, Point)>, ()> {
        use eda_engine::geometry::{Shape, separation};
        let pointer = v.native(at, 0.);
        let shapes = eda_engine::geometry::copper(s);
        for side in std::iter::once(self.layer)
            .chain(s.pcb.board.layers())
            .filter(|&l| self.pick_layer(l))
        {
            let mut hits = Vec::new();
            for shape in shapes.iter().filter(|p| p.layers & side.bit() != 0) {
                let gap = separation(shape.shape, Shape::Circle(pointer.into(), 0.)) as f32
                    * v.camera.scale
                    / NATIVE_PER_MM;
                if gap > 4. {
                    continue;
                }
                let id = shape.object_id;
                if self.protected_route(s, id) {
                    continue;
                }
                let Some(net) = shape.net_id else { continue };
                let land = s.pcb.terminal_pad_ids().any(|p| p == id)
                    || s.pcb.vias.iter().any(|v| v.id == id);
                let pos = if land {
                    shape.shape.center()
                } else if s.pcb.tracks.iter().any(|t| t.id == id)
                    || s.pcb
                        .board
                        .primitives
                        .iter()
                        .any(|o| o.id == id && o.routed)
                {
                    pointer
                } else {
                    continue;
                };
                hits.push((gap, !land, id, net, pos));
            }
            hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            if let Some(&(gap, track, id, net, pos)) = hits.first() {
                if !self.allows(id)
                    || hits.iter().any(|&(d, line, other, n, _)| {
                        d == gap
                            && id != other
                            && (net != n
                                || (self.tool == Tool::UnrouteConnection && (track || !line)))
                    })
                {
                    return Err(());
                }
                return Ok(Some((id, net, pos)));
            }
        }
        Ok(None)
    }

    pub(super) fn clean_tracks(&mut self, net_id: Option<Id>) {
        let Some(s) = &self.state else { return };
        let plan = duplicates(&s.pcb, net_id);
        let count = plan.intervals.len();
        let scope = name(s, net_id).to_owned();
        if !self.routing_allowed(&plan) {
            return;
        }
        if count == 0 {
            self.status = format!("No removable stacked segments on {scope}");
        } else if self.execute_result(Command::CleanNets { net_id }) {
            self.status = format!("Cleaned {scope} · stacked segments removed {count}");
        }
    }

    pub(super) fn component_at(&self, s: &ProjectState, v: &View, pos: Pos2) -> Option<Id> {
        let hits = self.pick_candidates(s, v, pos);
        hits.iter()
            .find_map(|(id, _)| s.pcb.components.iter().find(|c| c.id == *id).map(|c| c.id))
            .or_else(|| {
                hits.iter().find_map(|(id, _)| {
                    s.pcb
                        .pads
                        .iter()
                        .find(|p| p.id == *id)
                        .map(|p| p.component_id)
                        .filter(|id| self.pcb_ui.filter.components && self.allows(*id))
                })
            })
    }

    pub(super) fn request_component_unroute(&mut self, id: Id) {
        let Some(s) = &self.state else { return };
        match eda_engine::unroute::component(s, id) {
            Ok(plan) => self.request_plan(
                Command::UnrouteComponent {
                    component_id: id,
                    include_locked: false,
                },
                &plan,
            ),
            Err(err) => self.status = err.to_string(),
        }
    }

    pub(super) fn request_unroute(&mut self, net: Option<Id>) {
        let Some(s) = &self.state else { return };
        let result = routing(&s.pcb, net, true);
        let scope = name(s, net).to_owned();
        if !self.targets_allowed(result.ids.iter().copied()) {
            self.status = "Routing includes objects excluded by the selection filter".into();
            return;
        }
        let command = match net {
            Some(net_id) => Command::UnrouteNet {
                net_id,
                include_locked: Some(false),
            },
            None => Command::UnrouteAll {
                include_locked: false,
            },
        };
        self.begin_removal(command, scope, result.locked, result.ids.len());
    }
    fn routing_allowed(&mut self, plan: &eda_engine::unroute::Connection) -> bool {
        if self.targets_allowed(
            plan.intervals
                .iter()
                .map(|p| p.track)
                .chain(plan.vias.iter().copied()),
        ) {
            return true;
        }
        self.status = "Routing includes objects excluded by the selection filter".into();
        false
    }
    fn request_plan(&mut self, command: Command, plan: &eda_engine::unroute::Connection) {
        if !self.routing_allowed(plan) {
            return;
        }
        let Some(s) = &self.state else { return };
        let scope = if let Command::UnrouteComponent { component_id, .. } = &command {
            s.pcb
                .components
                .iter()
                .find(|c| c.id == *component_id)
                .map_or("component", |c| c.designator.as_str())
        } else {
            "connection"
        };
        self.begin_removal(
            command,
            scope.to_owned(),
            plan.locked_count(&s.pcb),
            plan.track_count() + plan.vias.len(),
        );
    }
    fn begin_removal(&mut self, command: Command, scope: String, locked: usize, total: usize) {
        let Some(revision) = self.revision else {
            return;
        };
        let request = Pending {
            command,
            scope,
            revision,
            locked,
            total,
        };
        if locked > 0 {
            self.unroute_pending = Some(request);
        } else {
            self.clear_routing(request, false);
        }
    }
    fn clear_routing(&mut self, mut request: Pending, include: bool) {
        if include {
            match &mut request.command {
                Command::UnrouteNet { include_locked, .. }
                | Command::UnrouteConnection { include_locked, .. } => *include_locked = Some(true),
                Command::UnrouteAll { include_locked }
                | Command::UnrouteComponent { include_locked, .. } => *include_locked = true,
                _ => return,
            }
        }
        let count = if include {
            request.total
        } else {
            request.total - request.locked
        };
        if count == 0 {
            self.status = format!("No removable routing on {}", request.scope);
        } else if self.execute_result(request.command) {
            self.selection.replace(None);
            self.status = format!(
                "Un-routed {} · {} routing objects changed",
                request.scope, count
            );
        }
    }
    pub(super) fn unroute_dialog(&mut self, ctx: &egui::Context) {
        let Some(request) = self.unroute_pending.take() else {
            return;
        };
        if Some(request.revision) != self.revision || self.tab != Tab::Pcb {
            self.status = "Board changed · choose routing again".into();
            return;
        }
        let mut choice = None;
        let modal = surface::dialog(ctx, "locked_unroute").show(ctx, |ui| {
            ui.heading(format!("Un-Route {}", request.scope));
            ui.label(format!(
                "{} of {} routing objects are locked.",
                request.locked, request.total
            ));
            ui.label(format!(
                "Keep Locked changes {} unlocked objects and preserves {} locked objects.",
                request.total - request.locked,
                request.locked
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
            self.clear_routing(request, include);
        } else if modal.should_close() {
            self.status = "Un-Route canceled".into();
        } else {
            self.unroute_pending = Some(request);
        }
    }

    pub(super) fn unroute_canvas(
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
        let (plan, command, name) = if self.tool == Tool::UnrouteComponent {
            let Some(id) = self.component_at(s, v, at) else {
                if accept {
                    self.net_name_query = Some(String::new());
                }
                return;
            };
            let name = s
                .pcb
                .components
                .iter()
                .find(|c| c.id == id)
                .map_or("component", |c| c.designator.as_str());
            (
                eda_engine::unroute::component(s, id).ok(),
                Command::UnrouteComponent {
                    component_id: id,
                    include_locked: false,
                },
                name,
            )
        } else {
            let (id, _, position) = match self.removal_hit(s, v, at) {
                Ok(Some(hit)) => hit,
                Ok(None) => return,
                Err(()) => {
                    connection_hint(p, r.rect, at, "Ambiguous or filtered copper · pick an arm");
                    return;
                }
            };
            (
                eda_engine::unroute::connection(s, id, position, self.layer),
                Command::UnrouteConnection {
                    object_id: id,
                    position: coordinate(position),
                    layer: self.layer,
                    include_locked: Some(false),
                },
                "connection",
            )
        };
        let Some(plan) = plan else {
            connection_hint(p, r.rect, at, "No unique connection · pick a single arm");
            return;
        };
        let locked: HashSet<_> = s
            .pcb
            .tracks
            .iter()
            .filter(|t| t.locked)
            .map(|t| t.id)
            .chain(
                s.pcb
                    .board
                    .primitives
                    .iter()
                    .filter(|o| o.routed && o.locked)
                    .map(|o| o.id),
            )
            .collect();
        for piece in &plan.intervals {
            p.line_segment(
                piece.ends.map(|pt| v.screen(pt)),
                Stroke::new(3., removal_color(locked.contains(&piece.track))),
            );
        }
        for via in s.pcb.vias.iter().filter(|v| plan.vias.contains(&v.id)) {
            p.circle_stroke(
                v.screen(via.position),
                6.,
                Stroke::new(2., removal_color(via.locked)),
            );
        }
        let message = format!(
            "Un-route {name} · {} tracks · {} vias · {} locked (orange)",
            plan.track_count(),
            plan.vias.len(),
            plan.locked_count(&s.pcb)
        );
        connection_hint(p, r.rect, at, &message);
        if accept {
            self.request_plan(command, &plan);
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
        let (_, net, position) = match self.removal_hit(s, v, at) {
            Ok(Some(hit)) => hit,
            Ok(None) => {
                if accept {
                    self.net_name_query = Some(String::new())
                }
                return;
            }
            Err(()) => {
                connection_hint(
                    p,
                    r.rect,
                    at,
                    "Ambiguous or filtered copper · pick a clear point",
                );
                return;
            }
        };
        let net = Some(net);
        let label = name(s, net);
        p.circle_stroke(v.screen(position), 9., Stroke::new(2., Color32::YELLOW));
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
            for track in s.pcb.tracks.iter().filter(|t| Some(t.net_id) == net) {
                p.add(egui::Shape::line(
                    track.vertices.iter().map(|&q| v.screen(q)).collect(),
                    Stroke::new(3., removal_color(track.locked)),
                ));
            }
            for arc in s
                .pcb
                .board
                .primitives
                .iter()
                .filter(|o| o.routed && o.net_id == net)
            {
                p.add(egui::Shape::line(
                    arc.path().into_iter().map(|q| v.screen(q)).collect(),
                    Stroke::new(3., removal_color(arc.locked)),
                ));
            }
            for via in s.pcb.vias.iter().filter(|q| Some(q.net_id) == net) {
                p.circle_stroke(
                    v.screen(via.position),
                    6.,
                    Stroke::new(2., removal_color(via.locked)),
                );
            }
            if accept {
                self.request_unroute(net);
            }
            format!(
                "Un-route {label} · {} tracks · {} vias · {} locked (orange)",
                result.tracks,
                result.ids.len() - result.tracks,
                result.locked
            )
        };
        connection_hint(p, r.rect, at, &message);
    }
}
