//! A live routing gesture holds only the next run. Each accepted click
//! corresponds to one revision-checked PCB history transaction.
use super::*;
use eda_engine::commands::interactive::Step;

pub(super) struct Click {
    transaction: Id,
    start: Point,
    layer: Layer,
    placed: Vec<Id>,
    rejoined: bool,
    width: String,
    source: route_pick::WidthMode,
    picked: bool,
    sizes: [String; 3],
    via_mode: route_pick::WidthMode,
}
#[derive(Default)]
pub(super) struct Gesture {
    pub clicks: Vec<Click>,
    pub revision: Option<ProjectRevision>,
    pub transition: Option<Layer>,
    pub mask: u64,
    pub explicit: bool,
    pub following: bool,
    pub contour: Option<(Point, Point, i64)>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Options {
    pub width: route_pick::WidthMode,
    pub via: route_pick::WidthMode,
    pub sizes: [String; 3],
    pub pickup: bool,
    pub terminate: bool,
    pub protect_locked: bool,
    pub lookahead: bool,
    pub center: bool,
    pub center_slides: bool,
    pub center_ratio: u8,
    pub gloss: u8,
    pub neighbor: u8,
    pub move_free: bool,
    pub enabled: [bool; 5],
}
impl Default for Options {
    fn default() -> Self {
        Self {
            width: route_pick::WidthMode::Preferred,
            via: route_pick::WidthMode::Preferred,
            sizes: ["0.25".into(), "0.6".into(), "0.3".into()],
            pickup: false,
            terminate: true,
            protect_locked: false,
            lookahead: true,
            center: false,
            center_slides: true,
            center_ratio: 2,
            gloss: 0,
            neighbor: 0,
            move_free: false,
            enabled: [true; 5],
        }
    }
}
pub(super) fn draw_run(p: &egui::Painter, [a, b]: [Pos2; 2], width: f32, hollow: bool) {
    let t = (b - a).normalized();
    let n = Vec2::new(-t.y, t.x) * width.max(3.) * 0.5;
    let stroke = Stroke::new(1., Color32::YELLOW);
    for side in [n, -n] {
        p.line_segment([a + side, b + side], stroke);
    }
    if !hollow {
        for i in 0..((b - a).length() / 4.).ceil() as usize {
            let at = a + t * (i as f32 * 4.);
            p.line_segment([at - n, at + n + t * 3.], stroke);
        }
    }
}
impl DesktopApp {
    pub(super) fn save_sources(&mut self) {
        let mut draft = self.preferences.clone();
        let o = &mut draft.routing;
        o.width = self.width_mode;
        o.via = self.via_mode;
        o.pickup = self.pickup_width;
        o.sizes = [
            self.user_width.clone(),
            self.via_diameter.clone(),
            self.via_drill.clone(),
        ];
        if draft.routing != self.preferences.routing {
            match draft.save_checked(&self.preferences) {
                Ok(()) => self.preferences = draft,
                Err(e) => self.status = format!("Routing preferences could not be saved · {e}"),
            }
        }
    }
    pub(super) fn route_command(&self, path: &[Point]) -> Option<Command> {
        let start = *path.first()?;
        // Keep every click for Backspace, but only pass copper placed
        // since the last rejoin to the next replacement candidate.
        let pending = self.gesture.clicks.rsplit(|c| c.rejoined).next()?;
        let first = pending
            .first()
            .map_or((start, self.layer), |c| (c.start, c.layer));
        let transition = if let Some(target) = self.gesture.transition
            && !eda_engine::geometry::lands(self.state.as_ref()?)
                .iter()
                .any(|p| {
                    p.net_id == self.net
                        && Some(&p.anchor()) == path.last()
                        && p.layers & target.bit() != 0
                        && p.layers & self.layer.bit() != 0
                }) {
            let (d, h) = self
                .via_on(
                    self.state.as_ref()?,
                    self.state.as_ref()?.pcb.board.expand(self.gesture.mask),
                )
                .ok()?;
            Some((
                target,
                eda_engine::RouteVia {
                    diameter: d.mm().to_string(),
                    drill: h.mm().to_string(),
                    unit: Unit::Millimeter,
                },
                self.gesture.mask,
            ))
        } else {
            None
        };
        Some(Command::RouteStep {
            step: Box::new(Step {
                net: self.net,
                layer: self.layer,
                vertices: self.route_vertices(path),
                width: self.width.clone(),
                radius_um: None,
                radius_native: (self.corner_style.curved() && path.len() > 2)
                    .then(|| (self.radius_mm / 0.00000254).round() as i64),
                transition,
                origin: first,
                prior: pending
                    .iter()
                    .flat_map(|c| c.placed.iter().copied())
                    .collect(),
                loop_removal: self.loop_mode(),
                trim: self.remove_antennas,
                walk: self.routing_mode.walks(),
                push: self.routing_mode.pushes(),
                push_vias: self.push_vias,
                ignore: self.routing_mode == ConflictMode::Ignore,
                auto_neck: self.auto_neck,
                center_ratio: if self.preferences.routing.center {
                    self.preferences.routing.center_ratio
                } else {
                    0
                },
                gloss: self.preferences.routing.gloss,
                neighbor_gloss: self.preferences.routing.neighbor,
            }),
        })
    }
    pub(super) fn live_path(
        &self,
        last: Point,
        target: Point,
        contact: bool,
    ) -> (Vec<Point>, Option<Point>) {
        let mut path = vec![last];
        // The previous bend may have snapped off the nominal grid by a few
        // native units. A second click there reuses the actual endpoint.
        if !contact && super::route_rounding::close(last, target) {
            return (path, None);
        }
        if let Some((a, b, gap)) = self.gesture.contour {
            let dx = (b.x - a.x) as f64;
            let dy = (b.y - a.y) as f64;
            let length = dx.hypot(dy);
            let (x, y) = (dx / length, dy / length);
            let side =
                (((last.y - a.y) as f64 * x - (last.x - a.x) as f64 * y).signum()) * gap as f64;
            for p in [last, target] {
                let t = (x * (p.x - a.x) as f64 + y * (p.y - a.y) as f64).clamp(0., length);
                path.push(Point::new(
                    a.x + (t * x - side * y).round() as i64,
                    a.y + (t * y + side * x).round() as i64,
                ));
            }
            path.dedup();
            return (path, None);
        }
        path.extend(corner_path(
            last,
            target,
            self.corner_style,
            self.corner_forward,
        ));
        // Native unit conversion can leave a sub-micron corner when the
        // snapped cursor and pad are nominally aligned. Keep exact contacts.
        if path.len() == 3
            && path
                .windows(2)
                .any(|e| super::route_rounding::close(e[0], e[1]))
        {
            let bend = path.remove(1);
            if !contact && self.gesture.transition.is_none() {
                let end = if super::route_rounding::close(last, bend) {
                    Point::new(last.x + (target.x - bend.x), last.y + (target.y - bend.y))
                } else {
                    bend
                };
                if end != last {
                    path[1] = end;
                }
            }
        }
        let tail = if self.preferences.routing.lookahead
            && !contact
            && self.gesture.transition.is_none()
            && !self.corner_style.curved()
            && path.len() > 2
        {
            path.pop()
        } else {
            None
        };
        (path, tail)
    }
    pub(super) fn place_run(&mut self, path: &[Point], finish: bool) {
        if path.len() < 2 && self.gesture.transition.is_none() {
            return;
        }
        let Some(cmd) = self.route_command(path) else {
            self.status = "Check via size and span".into();
            return;
        };
        let ids = |s: &ProjectState| {
            s.pcb
                .tracks
                .iter()
                .map(|t| t.id)
                .chain(s.pcb.vias.iter().map(|v| v.id))
                .chain(s.pcb.board.primitives.iter().map(|p| p.id))
                .collect::<HashSet<_>>()
        };
        let board = self.state.as_ref().unwrap();
        let rejoined = self.net.is_some_and(|net| {
            let end = *path.last().unwrap();
            // A via placed in place at a free waypoint touches the previous
            // click by construction. Only the destination layer can rejoin.
            (path.len() > 1
                && eda_engine::commands::interactive::rejoins(board, net, end, self.layer))
                || self.gesture.transition.is_some_and(|target| {
                    eda_engine::commands::interactive::rejoins(board, net, end, target)
                })
        });
        let hint = match &cmd {
            Command::RouteStep { step } if rejoined => step.retention_hint(board),
            _ => None,
        };
        let old = (!rejoined && !finish).then(|| ids(board));
        let revision = self.revision;
        if !self.execute_result(cmd) || self.revision == revision {
            return;
        }
        if !revision.zip(self.revision).is_some_and(|(a, b)| {
            a.session_id == b.session_id && a.sequence.checked_add(1) == Some(b.sequence)
        }) {
            self.clear_draft();
            self.status = "Board changed · inspect routing before continuing".into();
            return;
        }
        self.save_sources();
        if finish {
            self.clear_draft();
            self.status = hint
                .unwrap_or("Connection completed · choose the next start")
                .into();
            return;
        }
        let Some(action) = &self.history_actions[0] else {
            self.clear_draft();
            return;
        };
        self.gesture.clicks.push(Click {
            transaction: action.transaction_id,
            start: path[0],
            layer: self.layer,
            rejoined,
            placed: old
                .map(|old| {
                    ids(self.state.as_ref().unwrap())
                        .difference(&old)
                        .copied()
                        .collect()
                })
                .unwrap_or_default(),
            width: self.width.clone(),
            source: self.width_mode,
            picked: self.picked_width,
            sizes: [
                self.user_width.clone(),
                self.via_diameter.clone(),
                self.via_drill.clone(),
            ],
            via_mode: self.via_mode,
        });
        self.gesture.revision = self.revision;
        self.gesture.following = false;
        self.gesture.contour = None;
        self.path = vec![*path.last().unwrap()];
        if let Some(target) = self.gesture.transition.take() {
            self.layer = target;
            self.activate_layer(target);
            if !self.picked_width {
                self.set_width_mode(self.width_mode)
            }
        }
        self.status = hint
            .unwrap_or("Run placed · Backspace retracts · Esc keeps placed copper")
            .into();
    }
    pub(super) fn retract_run(&mut self) {
        if self.gesture.following {
            self.gesture.following = false;
            self.gesture.contour = None;
            self.status = "Regular interactive routing".into();
        } else if self.gesture.transition.take().is_some() {
            self.status = "Via canceled".into()
        } else if let Some(click) = self.gesture.clicks.pop() {
            if self.gesture.revision == self.revision
                && self.history_actions[0]
                    .as_ref()
                    .is_some_and(|a| a.transaction_id == click.transaction)
                && self.execute_result(Command::Undo {
                    transaction_id: click.transaction,
                })
            {
                self.gesture.revision = self.revision;
                self.path = vec![click.start];
                self.layer = click.layer;
                self.activate_layer(click.layer);
                [self.user_width, self.via_diameter, self.via_drill] = click.sizes;
                self.via_mode = click.via_mode;
                self.width = click.width;
                self.width_mode = click.source;
                self.picked_width = click.picked;
                self.status = "Last routing click undone".into()
            } else {
                self.clear_draft();
                self.status = "History changed · choose routing start again".into()
            }
        } else {
            self.clear_draft()
        }
    }
    pub(super) fn switch_route_layer(&mut self, target: Layer) {
        let Some(s) = &self.state else { return };
        if !s.pcb.board.signal(target) || self.net.is_none() {
            self.status = "Choose a routed net and signal layer".into();
            return;
        }
        if let Some(&start) = self.path.first()
            && eda_engine::geometry::lands(s).iter().any(|p| {
                p.net_id == self.net
                    && p.anchor() == start
                    && p.layers & target.bit() != 0
                    && p.layers & self.layer.bit() != 0
            })
        {
            self.layer = target;
            self.gesture.transition = None;
            if !self.picked_width {
                self.set_width_mode(self.width_mode)
            }
        } else {
            let board = &s.pcb.board;
            if self.gesture.transition.is_some() && self.gesture.explicit {
                let m = self.gesture.mask;
                if m != 3
                    && (board.via_type(m).is_none()
                        || m & target.bit() == 0
                        || m & self.layer.bit() == 0)
                {
                    self.status="Chosen span cannot reach this layer. Select another via type or cancel the transition.".into();
                    return;
                }
            } else {
                self.gesture.explicit = false;
                self.gesture.mask = board.transition(self.layer, target);
            }
            self.gesture.transition = Some(target);
            self.status = format!(
                "Click to place {} · 6 cycle · 8 list",
                board.via_name(self.gesture.mask)
            );
        }
    }
}
impl DesktopApp {
    pub(super) fn capture_contour(&mut self, s: &ProjectState, v: &View, at: Pos2) {
        let rules = eda_engine::checks::constraints(s);
        let Ok(width) = eda_model::dimension::parse_size(&self.width, Unit::Millimeter) else {
            return;
        };
        let mut best = 100.;
        let mut consider = |a: Point, b: Point, gap: i64| {
            let d = v.screen(b) - v.screen(a);
            let p = at - v.screen(a);
            let dist = (p - d * (p.dot(d) / d.length_sq()).clamp(0., 1.)).length_sq();
            if dist < best && a != b {
                best = dist;
                self.gesture.contour = Some((a, b, gap + width / 2 + 2))
            }
        };
        for t in s.pcb.tracks.iter().filter(|t| t.layer == self.layer) {
            let gap = eda_engine::checks::physical::gap(
                &s.pcb,
                self.net,
                Some(t.net_id),
                self.layer.bit(),
                rules.copper_clearance,
            )
            .0;
            for e in t.vertices.windows(2) {
                consider(e[0], e[1], gap + t.width / 2)
            }
        }
        let edge = &s.pcb.board.outline;
        for (&a, &b) in edge.iter().zip(edge.iter().cycle().skip(1)) {
            consider(a, b, rules.board_edge_clearance)
        }
    }
    fn spans(&self) -> Vec<(u64, String)> {
        let mut result = vec![(3, "Through".into())];
        if let Some(target) = self.gesture.transition
            && let Some(s) = &self.state
        {
            let board = &s.pcb.board;
            result[0].1 = board.via_name(3);
            for row in &board.stack {
                for ty in &row.via_types {
                    if let Some(mask) = board.span(row.layer, ty.end)
                        && mask != 3
                        && mask & target.bit() != 0
                        && mask & self.layer.bit() != 0
                    {
                        result.push((mask, board.via_name(mask)))
                    }
                }
            }
        }
        result
    }
    pub(super) fn via_types_dialog(&mut self, ctx: &egui::Context) {
        if !self.via_list {
            return;
        }
        let dialog = crate::desktop::surface::dialog(ctx, "route settings").show(ctx, |ui| {
            if self.gesture.transition.is_some() && !self.snap_dialog {
                ui.heading("Via Types");
                for (mask, name) in self.spans() {
                    if ui
                        .selectable_value(&mut self.gesture.mask, mask, &name)
                        .clicked()
                    {
                        self.gesture.explicit = true;
                        self.status = format!("Via type · {name}");
                        ui.close()
                    }
                }
            } else {
                ui.heading("Snap Options");
                ui.checkbox(&mut self.snap_to_copper, "Snap to objects");
                ui.checkbox(&mut self.snap_current, "Current layer only");
                ui.checkbox(&mut self.snap_pads, "Pads and vias");
                ui.checkbox(&mut self.snap_tracks, "Tracks");
            }
        });
        if dialog.should_close() {
            self.via_list = false
        }
    }
    pub(super) fn routing_keys(&mut self, ui: &mut egui::Ui) -> bool {
        use egui::{Key::*, Modifiers as M};
        let key = |m, k| ui.input_mut(|i| i.consume_key(m, k));
        if key(M::CTRL | M::SHIFT, G) {
            let mut draft = self.preferences.clone();
            draft.routing.gloss = (draft.routing.gloss.saturating_add(1)) % 3;
            self.status = format!(
                "Gloss effort (routed) · {}",
                ["Off", "Weak", "Strong"][draft.routing.gloss as usize]
            );
            self.save_routing(draft);
        } else if self.tool == Tool::Select && !self.dragging && key(M::CTRL | M::ALT, G) {
            self.gloss_selection();
        } else if matches!(self.route_drag, Some((RouteHandle::Corner(..), _)))
            && ui.input(|i| i.modifiers.is_none())
            && key(M::NONE, Space)
        {
            self.vertex_action = (self.vertex_action + 1) % 3;
            self.last_legal_slide = None;
            self.status = ["Deform", "Scale", "Smooth"][self.vertex_action as usize].into()
        } else if self.route_drag.is_some() && key(M::SHIFT, Space) {
            self.hugging = (self.hugging + 1) % 3;
            self.last_legal_slide = None;
            self.status =
                ["45° hugging", "Mixed hugging", "Rounded hugging"][self.hugging as usize].into()
        } else if self.tool == Tool::Select
            && !self.dragging
            && !self.selection.ids.is_empty()
            && !self.free.docks.has_keyboard_focus()
            && free::exact_key(ui, Tab, |m| m.is_none())
        {
            self.expand_routes();
        } else if self.tool != Tool::Route {
            return false;
        } else if key(M::SHIFT, E) {
            (self.snap_to_copper, self.snap_current) =
                match (self.snap_to_copper, self.snap_current) {
                    (true, false) => (true, true),
                    (true, true) => (false, false),
                    _ => (true, false),
                };
            self.status = if !self.snap_to_copper {
                "Object snap off"
            } else if self.snap_current {
                "Snap current layer"
            } else {
                "Snap all layers"
            }
            .into()
        } else if key(M::CTRL, E) {
            self.via_list = true;
            self.snap_dialog = true
        } else if key(M::NONE, Num1) {
            let mut draft = self.preferences.clone();
            draft.routing.lookahead ^= true;
            self.status = format!(
                "Look-ahead {}",
                if draft.routing.lookahead { "on" } else { "off" }
            );
            self.save_routing(draft);
        } else if key(M::SHIFT, F) && !self.path.is_empty() {
            self.gesture.following ^= true;
            self.gesture.contour = None;
            self.status = if self.gesture.following {
                "Follow · point at a track or edge"
            } else {
                "Regular routing"
            }
            .into()
        } else if key(M::NONE, Num2) && self.net.is_some() && !self.path.is_empty() {
            self.gesture.transition = Some(self.layer);
            self.gesture.explicit = true;
            self.gesture.mask = 3;
            self.status = "Place via and continue on this layer".into()
        } else if self.gesture.transition.is_some() && key(M::NONE, Num8) {
            self.via_list = true;
            self.snap_dialog = false
        } else if self.gesture.transition.is_some() && key(M::NONE, Num6) {
            let types = self.spans();
            let i = types
                .iter()
                .position(|x| x.0 == self.gesture.mask)
                .unwrap_or(0);
            let (mask, name) = &types[(i + 1) % types.len()];
            self.gesture.explicit = true;
            self.gesture.mask = *mask;
            self.status = format!("Via type · {name}")
        } else if self.corner_style.curved()
            && ui.input(|i| {
                i.key_pressed(Comma)
                    || i.key_pressed(Period)
                    || i.events
                        .iter()
                        .any(|e| matches!(e,egui::Event::Text(t) if t=="<"||t==">"))
            })
        {
            let step = ui.input(|i| if i.modifiers.shift { 0.254 } else { 0.0254 });
            self.radius_mm = (self.radius_mm
                + if ui.input(|i| {
                    i.key_pressed(Comma)
                        || i.events
                            .iter()
                            .any(|e| matches!(e,egui::Event::Text(t) if t=="<"))
                }) {
                    -step
                } else {
                    step
                })
            .clamp(0.001, 1000.);
            self.status = format!("Arc radius {:.4} mm", self.radius_mm)
        } else {
            return false;
        }
        true
    }
    pub(super) fn save_routing(&mut self, draft: preferences::Preferences) {
        if draft != self.preferences {
            match draft.save_checked(&self.preferences) {
                Ok(()) => self.preferences = draft,
                Err(e) => self.status = e.to_string(),
            }
        }
    }
}
impl DesktopApp {
    pub(super) fn drag_options(&self) -> eda_engine::commands::interactive::Drag {
        eda_engine::commands::interactive::Drag {
            free: self.drag_free,
            center_ratio: if self.preferences.routing.center
                && self.preferences.routing.center_slides
            {
                self.preferences.routing.center_ratio
            } else {
                0
            },
            ignore: self.slide_mode == ConflictMode::Ignore,
            walk: self.slide_mode == ConflictMode::Walkaround,
            vertex: self.vertex_action,
            middle: self.middle,
            hugging: self.hugging,
            neighbor: self.preferences.routing.neighbor,
        }
    }
    pub(super) fn routing_options(&mut self, ui: &mut egui::Ui) {
        let mut draft = self.preferences.clone();
        let o = &mut draft.routing;
        ui.collapsing("Interactive routing and sliding", |ui| {
            ui.checkbox(&mut o.center, "Track centering (beta)");
            if o.center {
                ui.horizontal(|ui| {
                    ui.label("Extra clearance ×");
                    ui.add(egui::DragValue::new(&mut o.center_ratio).range(1..=10));
                });
                ui.checkbox(&mut o.center_slides, "Center during sliding");
            }
            if self.tool != Tool::Route {
                ui.label("Hugging style (Shift+Space)");
                ui.horizontal(|ui| {
                    for (i, name) in ["45°", "Mixed", "Rounded"].into_iter().enumerate() {
                        ui.selectable_value(&mut self.hugging, i as u8, name);
                    }
                });
            }
            ui.checkbox(&mut o.move_free, "Move without connections · Ctrl reverses");
            ui.checkbox(&mut o.lookahead, "Look-ahead (1)");
            for (label, v) in [
                ("Gloss effort (routed)", &mut o.gloss),
                ("Gloss effort (neighbor)", &mut o.neighbor),
            ] {
                ui.label(label);
                ui.horizontal(|ui| {
                    for (i, name) in ["Off", "Weak", "Strong"].into_iter().enumerate() {
                        ui.selectable_value(v, i as u8, name);
                    }
                });
            }
            ui.label("Enabled for Shift+R");
            for &m in ConflictMode::choices() {
                ui.checkbox(&mut o.enabled[m as usize], m.label());
            }
            if !o.enabled.contains(&true) {
                o.enabled[self.conflict_mode() as usize] = true
            }
        });
        self.save_routing(draft);
    }
    pub(super) fn allowed_copper(&self, s: &ProjectState, id: Id) -> bool {
        let f = self.pcb_ui.filter;
        self.allows(id)
            && !self.protected_route(s, id)
            && ((f.tracks
                && (s.pcb.tracks.iter().any(|t| t.id == id)
                    || s.pcb
                        .board
                        .primitives
                        .iter()
                        .any(|o| o.id == id && o.stroke())))
                || (f.vias && s.pcb.vias.iter().any(|v| v.id == id))
                || (f.pads && s.pcb.terminal_pad_ids().any(|p| p == id))
                || (f.fixed && s.pcb.board.fixed_copper.iter().any(|o| o.id == id)))
    }
    fn expand_routes(&mut self) {
        let Some(s) = &self.state else { return };
        let seeds: HashSet<_> = self
            .selection
            .ids
            .iter()
            .copied()
            .filter(|&id| self.allowed_copper(s, id))
            .collect();
        if seeds.is_empty() {
            return;
        }
        let mut result = seeds.clone();
        for layer in [Some(self.layer.bit()), None] {
            result.extend(
                eda_engine::route_selection::routed_connection(s, &seeds, layer)
                    .into_iter()
                    .filter(|&id| self.allowed_copper(s, id)),
            );
            if result.len() > seeds.len() {
                break;
            }
        }
        if result == seeds {
            let shapes = eda_engine::geometry::copper(s);
            let nets: HashSet<_> = shapes
                .iter()
                .filter(|p| seeds.contains(&p.object_id))
                .filter_map(|p| p.net_id)
                .collect();
            result.extend(
                shapes
                    .iter()
                    .filter(|p| {
                        p.net_id.is_some_and(|n| nets.contains(&n))
                            && self.allowed_copper(s, p.object_id)
                    })
                    .map(|p| p.object_id),
            );
        }
        self.selection.ids = result.into_iter().collect();
        self.selection.ids.sort_unstable();
        self.status = format!("Selected {} copper objects", self.selection.ids.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejoin_starts_a_new_bypass_and_backspace_restores_the_previous_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj");
        let state = eda_format::project_io::load_project(&fixture).unwrap();
        let track = &state.pcb.tracks[0];
        let start = track.vertices[0];
        let end = track.vertices[1];
        let mid = Point::new(start.x.midpoint(end.x), start.y);
        let turn = Point::new(start.x.midpoint(mid.x), start.y + 400000);
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.tab = Tab::Pcb;
        app.tool = Tool::Route;
        app.net = Some(track.net_id);
        app.layer = track.layer;
        app.width = selection::width_mm(track.width);
        app.path = vec![start];
        app.remove_loops = false;
        let command = |app: &DesktopApp, target| {
            let Command::RouteStep { step } = app.route_command(&[app.path[0], target]).unwrap()
            else {
                unreachable!()
            };
            (step.origin, step.prior)
        };
        app.place_run(&[start, turn], false);
        assert_eq!(app.path, [turn], "{}", app.status);
        let before = command(&app, mid);
        assert_eq!(before.0, (start, track.layer));
        assert_eq!(before.1.len(), 1);
        app.place_run(&[turn, mid], false);
        assert_eq!(app.path, [mid], "{}", app.status);
        app.toggle_loops();
        assert_eq!(command(&app, end), ((mid, track.layer), vec![]));
        app.retract_run();
        assert_eq!(command(&app, mid), before);
        app.place_run(&[turn, mid], false);
        assert_eq!(command(&app, end), ((mid, track.layer), vec![]));
    }

    #[test]
    fn routing_clicks_are_independent_history_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj");
        let mut state = eda_format::project_io::load_project(&fixture).unwrap();
        let track = state.pcb.tracks.remove(0);
        let start = track.vertices[0];
        let end = track.vertices[1];
        let mid = Point::new(start.x.midpoint(end.x), start.y);
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.tab = Tab::Pcb;
        app.tool = Tool::Route;
        app.net = Some(track.net_id);
        app.layer = track.layer;
        app.width = selection::width_mm(track.width);
        app.path = vec![start];
        app.preferences.routing.lookahead = true;
        for forward in [true, false] {
            app.corner_forward = forward;
            for target in [
                Point::new(mid.x, start.y + 9),
                Point::new(start.x + 8, mid.y + 400000),
                Point::new(start.x + 400000, start.y + 400009),
            ] {
                for contact in [false, true] {
                    let (run, tail) = app.live_path(start, target, contact);
                    assert_eq!(run.len(), 2);
                    assert!(tail.is_none());
                    if contact {
                        assert_eq!(run[1], target);
                    } else {
                        let end = run[1];
                        assert!(super::super::route_rounding::close(end, target));
                        assert!(
                            end.x == start.x
                                || end.y == start.y
                                || start.x.abs_diff(end.x) == start.y.abs_diff(end.y)
                        );
                    }
                }
            }
        }
        let (path, tail) = app.live_path(start, Point::new(end.x, start.y + 400000), false);
        assert_eq!(path.len(), 2);
        assert!(tail.is_some());
        app.place_run(&[start, mid], false);
        assert_eq!(app.path, [mid], "{}", app.status);
        assert_eq!(
            app.state
                .as_ref()
                .unwrap()
                .pcb
                .tracks
                .last()
                .unwrap()
                .vertices,
            [start, mid]
        );
        app.switch_route_layer(Layer::BottomCopper);
        assert_eq!(app.gesture.transition, Some(Layer::BottomCopper));
        app.activate_layer(track.layer);
        assert!(app.gesture.transition.is_none());
        app.step_layers(1);
        assert_eq!(app.gesture.transition, Some(Layer::BottomCopper));
        app.step_layers(-1);
        assert!(app.gesture.transition.is_none());
        app.step_layers(1);
        let before_via = app.state.as_ref().unwrap().pcb.tracks.clone();
        for sign in [-1, 1] {
            let snapped = Point::new(mid.x + sign * 9, mid.y - sign * 9);
            assert_eq!(app.live_path(mid, snapped, false), (vec![mid], None));
            assert_eq!(
                app.live_path(mid, snapped, true),
                (vec![mid, snapped], None)
            );
        }
        let (run, _) = app.live_path(mid, Point::new(mid.x + 9, mid.y - 9), false);
        let (_, new_tracks) = eda_engine::commands::preview_route_copper(
            app.state.as_ref().unwrap(),
            app.route_command(&run).unwrap(),
        )
        .unwrap();
        assert!(new_tracks.is_empty());
        app.place_run(&run, false);
        assert_eq!(app.state.as_ref().unwrap().pcb.tracks, before_via);
        assert_eq!(app.layer, Layer::BottomCopper, "{}", app.status);
        let Command::RouteStep { step } = app.route_command(&[mid, end]).unwrap() else {
            unreachable!()
        };
        assert_eq!(step.origin, (start, track.layer));
        assert_eq!(step.prior.len(), 2);
        assert_eq!(
            app.state
                .as_ref()
                .unwrap()
                .pcb
                .vias
                .last()
                .unwrap()
                .position,
            mid
        );
        app.retract_run();
        assert_eq!(app.layer, track.layer);
        assert_eq!(app.state.as_ref().unwrap().pcb.vias, state.pcb.vias);
        app.retract_run();
        assert_eq!(app.path, [start], "{}", app.status);
        assert_eq!(app.state.as_ref().unwrap().pcb.tracks, state.pcb.tracks);
        app.place_run(&[start, mid], false);
        assert!(app.finish_connection_stage());
        assert!(app.path.is_empty());
        assert_eq!(
            app.state
                .as_ref()
                .unwrap()
                .pcb
                .tracks
                .last()
                .unwrap()
                .vertices,
            [start, mid]
        );
    }
    #[test]
    fn requirements_routing_resolves_new_layer_after_via_and_retract() {
        use eda_engine::requirements::{Group, Stack};
        use route_pick::WidthMode;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layers.cfproj");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj");
        let mut state = eda_format::project_io::load_project(&fixture).unwrap();
        state.manifest.set_workflow(true);
        state.pcb.board.stack = eda_model::stack::preset(4);
        state.pcb.board.copper_layers = 4;
        let track = state.pcb.tracks.remove(0);
        let start = track.vertices[0];
        let end = track.vertices[1];
        let mid = Point::new(start.x.midpoint(end.x), start.y);
        let inner = Layer::Inner(1);
        let target = eda_model::Microns::whole(320).native();
        let mut row = Group {
            name: "All Nets".into(),
            width: [
                Some(eda_model::Microns::whole(250).native()),
                Some(track.width),
                None,
            ],
            stack: Some(Stack::new(&state.pcb)),
            layers: vec![(inner, [None, Some(target), Some(target)])],
            ..Default::default()
        }
        .row(state.manifest.id, false);
        row.scope_kind = "project".into();
        state.pcb.applied_constraints = vec![row];
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.tab = Tab::Pcb;
        app.tool = Tool::Route;
        app.net = Some(track.net_id);
        app.layer = track.layer;
        app.path = vec![start];
        app.set_width_mode(WidthMode::Preferred);
        let before = app.width.clone();
        app.place_run(&[start, mid], false);
        assert_eq!(app.path, [mid], "{}", app.status);
        app.switch_route_layer(inner);
        assert_eq!(app.gesture.transition, Some(inner));
        app.place_run(&[mid], false);
        assert_eq!(app.layer, inner, "{}", app.status);
        assert_eq!(app.width_mode, WidthMode::Preferred);
        assert_eq!(app.width, "0.32");
        let (_, segments) = eda_engine::commands::preview_route_copper(
            app.state.as_ref().unwrap(),
            app.route_command(&[mid, end]).unwrap(),
        )
        .unwrap();
        assert!(
            segments
                .iter()
                .any(|t| t.layer == inner && t.width == target)
        );
        app.retract_run();
        assert_eq!(app.layer, track.layer);
        assert_eq!(app.width, before);
    }
}
