use super::*;

#[derive(Clone, Copy)]
pub(super) struct RouteTarget {
    pub object: Id,
    pub net: Id,
    pub position: Point,
    pub layer: Layer,
    pub kind: &'static str,
    connection: Option<Connection>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum WidthMode {
    Minimum,
    Preferred,
    Maximum,
    User,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Connection {
    net: Id,
    start: Point,
    end: Point,
}

impl Connection {
    fn reversed(self) -> Self {
        Self {
            start: self.end,
            end: self.start,
            ..self
        }
    }

    fn next(self, lines: &[(Id, Point, Point)]) -> Option<Self> {
        let mut outbound = lines.iter().filter_map(|&(net, a, b)| {
            if net != self.net {
                return None;
            }
            let end = if a == self.start {
                b
            } else if b == self.start {
                a
            } else {
                return None;
            };
            Some(Self {
                net,
                start: self.start,
                end,
            })
        });
        let first = outbound.next()?;
        if first == self {
            return outbound.next();
        }
        let after_current = outbound
            .find(|line| *line == self)
            .and_then(|_| outbound.next());
        after_current.or(Some(first))
    }
}

fn nearest_line(
    lines: &[(Id, Point, Point)],
    hidden: &HashSet<Id>,
    pointer: Pos2,
    screen: impl Fn(Point) -> Pos2,
) -> Option<Connection> {
    lines
        .iter()
        .filter(|(net, _, _)| !hidden.contains(net))
        .filter_map(|&(net, start, end)| {
            let (a, b) = (screen(start), screen(end));
            let line = b - a;
            let t = ((pointer - a).dot(line) / line.length_sq().max(f32::EPSILON)).clamp(0., 1.);
            let distance = (a + t * line).distance_sq(pointer);
            let conn = Connection { net, start, end };
            (distance <= 5.0f32.powi(2))
                .then_some((distance, if t > 0.5 { conn.reversed() } else { conn }))
        })
        .min_by(|(d, _), (e, _)| d.total_cmp(e))
        .map(|(_, line)| line)
}

impl DesktopApp {
    fn line_anchor(&self, state: &ProjectState, line: Connection) -> Option<RouteTarget> {
        use eda_engine::geometry::{Shape, copper, fixed_terminals, separation};
        // A partial route can move either end of the visible ratsnest onto
        // a track or via. A reversal can also return to a mid-track pickup.
        let mask = self.pick_mask();
        let point = Shape::Circle(line.start.into(), 0.);
        let pad = copper(state)
            .into_iter()
            .chain(fixed_terminals(state))
            .filter(|s| s.net_id == Some(line.net) && s.layers & mask != 0)
            .filter(|s| {
                s.anchor() == line.start
                    || match s.shape {
                        Shape::Capsule(a, b, _) => separation(point, Shape::Capsule(a, b, 0.)) < 1.,
                        _ => false,
                    }
            })
            .filter(|s| !self.protected_route(state, s.object_id))
            .min_by_key(|s| (s.layers & self.layer.bit() == 0, s.anchor() != line.start))?;
        let layer = std::iter::once(self.layer)
            .chain(state.pcb.board.layers())
            .into_iter()
            .find(|&l| self.pick_layer(l) && pad.layers & l.bit() != 0)?;
        Some(RouteTarget {
            object: pad.object_id,
            net: line.net,
            position: line.start,
            layer,
            kind: "Connection",
            connection: Some(line),
        })
    }

    fn net_protected(&self) -> bool {
        self.state.as_ref().is_some_and(|s| {
            s.pcb
                .nets
                .iter()
                .any(|n| Some(n.id) == self.net && n.preserve_loops)
        })
    }
    pub(super) fn loop_mode(&self) -> eda_engine::LoopRemoval {
        if !self.remove_loops || self.net_protected() {
            eda_engine::LoopRemoval::Off
        } else if self.remove_via_loops {
            eda_engine::LoopRemoval::WithVias
        } else {
            eda_engine::LoopRemoval::Tracks
        }
    }

    pub(super) fn loop_label(&self) -> &'static str {
        match self.loop_mode() {
            eda_engine::LoopRemoval::Off => "Keep loops",
            eda_engine::LoopRemoval::Tracks => "Remove loops",
            eda_engine::LoopRemoval::WithVias => "Remove loops incl. vias",
        }
    }

    pub(super) fn toggle_loops(&mut self) {
        self.remove_loops = !self.remove_loops;
        self.status = format!("{} · Shift+D toggles loop removal", self.loop_label());
    }

    pub(super) fn loop_properties(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(
            &mut self.remove_loops,
            "Automatically Remove Loops (Shift+D)",
        );
        if self.remove_loops {
            ui.checkbox(&mut self.remove_via_loops, "Remove Loops with Vias");
            ui.checkbox(&mut self.remove_antennas, "Remove Net Antennas")
                .on_hover_text("Trim dangling tracks at the route ends. Keep via stubs, pads and locked copper.");
            if self.net_protected() {
                ui.label("Loops protected in PCB → Nets");
            }
        }
    }

    pub(super) fn start_route_at(&mut self, target: RouteTarget) {
        if self.state.as_ref().is_some_and(|s| {
            !s.pcb
                .board
                .routing
                .planning
                .permits_layer(target.net, target.layer)
        }) {
            self.status = "Routing layer forbidden for this net · choose a permitted layer".into();
            return;
        }
        self.layer = target.layer;
        self.net = Some(target.net);
        self.selection.replace(None);
        self.gesture.revision = self.revision;
        self.route_line = target
            .connection
            .or_else(|| {
                Connection {
                    net: target.net,
                    start: target.position,
                    end: target.position,
                }
                .next(&self.ratsnest)
            })
            .or_else(|| {
                let start = target.position;
                let net = target.net;
                let end = completion_target(
                    self.state.as_ref()?,
                    net,
                    start,
                    target.layer,
                    target.layer,
                    start,
                )?;
                Some(Connection { net, start, end })
            });
        self.pick_start_width(target);
        self.path.push(target.position);
        if self.route_line.is_some() {
            self.status =
                "Connection selected · 9 swap ends · 7 next connection · Ctrl+click complete"
                    .into();
        }
    }

    fn pick_start_width(&mut self, target: RouteTarget) {
        self.set_width_mode(self.width_mode);
        if self.pickup_width
            && let Some(width) = self.state.as_ref().and_then(|s| {
                s.pcb
                    .tracks
                    .iter()
                    .find(|t| t.id == target.object)
                    .map(|t| selection::scalar_mm(t.width, t.width_nm))
                    .or_else(|| {
                        s.pcb
                            .board
                            .primitives
                            .iter()
                            .find(|o| o.id == target.object && o.stroke())
                            .map(|o| selection::scalar_mm(o.width, o.width_nm))
                    })
            })
        {
            self.width = width;
            self.picked_width = true;
            self.status = format!(
                "Picked up {} mm from track · 3 changes width source",
                self.width
            );
        }
    }

    pub(super) fn change_connection(&mut self, swap: bool) {
        if self.path.len() != 1
            || !self.gesture.clicks.is_empty()
            || self.gesture.transition.is_some()
            || self.gesture.following
        {
            self.status = "Choose a connection before placing the first segment".into();
            return;
        }
        let (Some(state), Some(net)) = (&self.state, self.net) else {
            return;
        };
        if !self.view_connections || self.hidden_connections.contains(&net) {
            self.status = "Connections are hidden".into();
            return;
        }
        let start = self.path[0];
        let selected = self.route_line.filter(|l| l.start == start && l.net == net);
        let line = match (selected, swap) {
            (Some(line), true) => Some(line.reversed()),
            (Some(line), false) => line.next(&self.ratsnest),
            (None, _) => Connection {
                net,
                start,
                end: start,
            }
            .next(&self.ratsnest)
            .map(|line| if swap { line.reversed() } else { line }),
        };
        let Some(line) = line else {
            self.status = "No other connection leaves this pad".into();
            return;
        };
        let Some(anchor) = self.line_anchor(state, line) else {
            self.status = "Connection start is on a hidden layer".into();
            return;
        };
        if !state
            .pcb
            .board
            .routing
            .planning
            .permits_layer(net, anchor.layer)
        {
            self.status = "Routing layer forbidden for this net · choose a permitted layer".into();
            return;
        }
        self.layer = anchor.layer;
        self.path[0] = anchor.position;
        self.route_line = Some(line);
        if swap {
            self.focused = Some((Tab::Pcb, anchor.position));
            self.pick_start_width(anchor);
        }
        self.status = if swap {
            "Routing from the other end"
        } else {
            "Next connection selected"
        }
        .into();
    }

    pub(super) fn show_connection(
        &self,
        painter: &egui::Painter,
        view: &View,
        pointer: Option<Pos2>,
    ) {
        if let Some(line) = self.route_line
            && self.tool == Tool::Route
            && !self.path.is_empty()
            && self.view_connections
            && !self.hidden_connections.contains(&line.net)
        {
            let to = view.screen(line.end);
            let from = pointer
                .filter(|p| view.rect.contains(*p))
                .unwrap_or_else(|| view.screen(*self.path.last().unwrap()));
            painter.line_segment(
                [from, to],
                Stroke::new(1.0, Color32::from_rgb(177, 227, 223)),
            );
            painter.circle_stroke(to, 9., Stroke::new(1.5, Color32::LIGHT_GREEN));
            painter.circle_stroke(
                view.screen(line.start),
                6.,
                Stroke::new(1.5, Color32::YELLOW),
            );
        }
    }
}

impl WidthMode {
    pub(super) const ALL: [Self; 4] = [Self::Minimum, Self::Preferred, Self::Maximum, Self::User];
    pub(super) fn next(self) -> Self {
        match self {
            Self::Minimum => Self::Preferred,
            Self::Preferred => Self::Maximum,
            Self::Maximum => Self::User,
            Self::User => Self::Minimum,
        }
    }
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Minimum => "Rule Minimum",
            Self::Preferred => "Rule Preferred",
            Self::Maximum => "Rule Maximum",
            Self::User => "User Choice",
        }
    }
}

fn completion_target(
    state: &ProjectState,
    net: Id,
    start: Point,
    first: Layer,
    active: Layer,
    cursor: Point,
) -> Option<Point> {
    use eda_engine::geometry::{Shape, copper, separation};
    let mut shapes = copper(state);
    shapes.extend(eda_engine::geometry::fixed_terminals(state));
    let members: Vec<_> = shapes.iter().filter(|s| s.net_id == Some(net)).collect();
    let groups = eda_engine::connections::routing_groups(state, &members);
    let mask = Layer::bit;
    let start_hits = eda_engine::custom_land::hits(state, start);
    let end_hits = eda_engine::custom_land::hits(state, cursor);
    let start_index = members.iter().position(|s| {
        s.layers & mask(first) != 0
            && (start_hits.contains(&s.object_id)
                || separation(Shape::Circle(start.into(), 0.), s.shape) == 0.
                || state.pcb.board.fixed_copper.iter().any(|f| {
                    f.id == s.object_id
                        && eda_engine::geometry::inside_polygon(
                            start.into(),
                            &f.vertices
                                .iter()
                                .copied()
                                .map(Into::into)
                                .collect::<Vec<_>>(),
                        )
                }))
    })?;
    let start_group = groups[start_index];
    if members.iter().zip(&groups).any(|(s, g)| {
        *g != start_group
            && s.layers & mask(active) != 0
            && (end_hits.contains(&s.object_id)
                || separation(Shape::Circle(cursor.into(), 0.), s.shape) == 0.)
    }) {
        return Some(cursor);
    }
    let pads: HashSet<_> = state
        .pcb
        .terminal_pad_ids()
        .chain(state.pcb.board.fixed_copper.iter().map(|f| f.id))
        .collect();
    members
        .iter()
        .zip(groups)
        .filter(|(s, g)| {
            *g != start_group && s.layers & mask(active) != 0 && pads.contains(&s.object_id)
        })
        .map(|(s, _)| s.anchor())
        .min_by_key(|p| {
            let dx = i128::from(p.x) - i128::from(cursor.x);
            let dy = i128::from(p.y) - i128::from(cursor.y);
            dx * dx + dy * dy
        })
}

impl DesktopApp {
    pub(super) fn set_width_mode(&mut self, mode: WidthMode) {
        self.picked_width = false;
        self.width_mode = mode;
        if mode == WidthMode::User {
            self.width.clone_from(&self.user_width);
        } else if let Some(state) = &self.state {
            let r = eda_engine::checks::physical::resolve(
                state,
                self.net.unwrap_or_default(),
                self.layer.bit(),
                &eda_engine::checks::constraints(state),
            );
            let [min, pref, max] = r.sizes[0];
            let min = min.unwrap();
            if max.is_some_and(|upper| upper < min) {
                self.width = min.mm().to_string();
                self.status =
                    "Routing width rules conflict: net minimum exceeds the project maximum".into();
                return;
            }
            let preferred = pref
                .unwrap_or(min)
                .clamp(min, max.unwrap_or(eda_model::Microns::MAX.max(min)));
            let width = match mode {
                WidthMode::Minimum => min,
                WidthMode::Maximum => max.unwrap_or(preferred),
                _ => preferred,
            };
            self.width = width.mm().to_string();
        }

        self.status = format!("{} · {} mm", mode.label(), self.width);
    }

    pub(super) fn complete_connection(&mut self, cursor: Point) {
        let (Some(state), Some(net), Some(&last)) = (&self.state, self.net, self.path.last())
        else {
            return;
        };
        let (start, first) = (self.path[0], self.layer);
        if self.gesture.transition.is_some() || self.gesture.following {
            self.status = "Finish the pending transition or contour first".into();
            return;
        }
        let goal = self
            .route_line
            .filter(|line| line.net == net)
            .map(|line| line.end);
        let Some(target) =
            completion_target(state, net, start, first, self.layer, goal.unwrap_or(cursor))
                .filter(|p| goal.is_none_or(|end| end == *p))
        else {
            self.status = "No unconnected destination pad on this layer".into();
            return;
        };
        for forward in [self.corner_forward, !self.corner_forward] {
            let mut path = self.path.clone();
            path.extend(corner_path(last, target, self.corner_style, forward));
            let Some(cmd) = self.route_command(&path) else {
                return;
            };
            if eda_engine::commands::legal_route_completion(state, &cmd) {
                if self.execute_result(cmd) {
                    self.save_sources();
                    self.clear_draft();
                    self.status = "Connection completed".into();
                }
                return;
            }
        }
        self.status =
            "Cannot complete connection here · place another bend or change layers".into();
    }
}

// A direct stroke has no routed vertex to split. Project to its physical
// centerline and round once, even when only the endpoints are lattice points.
fn stroke_snap(view: &View, pointer: Pos2, edge: &[Point]) -> Option<(f32, Point)> {
    let a = edge[0];
    let b = edge[1];
    let p = view.native(pointer, 0.);
    let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
    let t = (((p.x - a.x) as f64 * dx + (p.y - a.y) as f64 * dy) / (dx * dx + dy * dy).max(1.))
        .clamp(0., 1.);
    let at = Point::new(a.x + (dx * t).round() as i64, a.y + (dy * t).round() as i64);
    let gap = view.screen(at).distance_sq(pointer);
    (gap <= 25.).then_some((gap, at))
}
impl DesktopApp {
    pub(super) fn route_overlap(
        &self,
        state: &ProjectState,
        view: &View,
        pointer: Pos2,
        target: RouteTarget,
    ) -> bool {
        if self.tool != Tool::Route || !self.path.is_empty() || target.kind == "Connection" {
            return false;
        }
        let mut nets = fixed::pick_nets(state, target.layer, view.native(pointer, 0.).into());
        nets.insert(target.net);
        nets.len() > 1
    }
    pub(super) fn route_target(
        &self,
        state: &ProjectState,
        view: &View,
        pointer: Pos2,
    ) -> Option<RouteTarget> {
        let starting = self.path.is_empty();
        if self.tool == Tool::Route && !self.snap_to_copper {
            return None;
        }
        let layers: Vec<_> = state
            .pcb
            .board
            .layers()
            .into_iter()
            .filter(|&l| {
                state.pcb.board.signal(l)
                    && self.pick_layer(l)
                    && ((starting && !self.snap_current) || l == self.layer)
            })
            .collect();
        let eligible_net = |net| starting || Some(net) == self.net;
        let mut nearest = None;
        let mut consider = |target: RouteTarget, gap: f32| {
            let inactive = target.layer != self.layer;
            if nearest
                .as_ref()
                .is_none_or(|&(_, d, other)| (gap, inactive) < (d, other))
            {
                nearest = Some((target, gap, inactive));
            }
        };
        let pad_ids: HashSet<_> = state.pcb.terminal_pad_ids().collect();
        let via_ids: HashSet<_> = state
            .pcb
            .vias
            .iter()
            .filter(|v| !(self.preferences.routing.protect_locked && v.locked))
            .map(|v| v.id)
            .collect();
        let custom = eda_engine::custom_land::hits(state, view.native(pointer, 0.));
        for shape in eda_engine::geometry::copper(state) {
            let Some(net) = shape.net_id else {
                continue;
            };
            if !eligible_net(net) {
                continue;
            }
            let kind = if pad_ids.contains(&shape.object_id) {
                "Pad"
            } else if via_ids.contains(&shape.object_id) {
                "Via"
            } else {
                continue;
            };
            let position = shape.anchor();
            let gap = view.screen(position).distance_sq(pointer);
            if (self.tool == Tool::Route && !self.snap_pads)
                || (!custom.contains(&shape.object_id)
                    && gap > 12.0_f32.powi(2)
                    && eda_engine::geometry::separation(
                        eda_engine::geometry::Shape::Circle(view.native(pointer, 0.).into(), 0.),
                        shape.shape,
                    ) > 0.)
            {
                continue;
            }
            for &layer in &layers {
                if shape.layers & layer.bit() != 0 {
                    consider(
                        RouteTarget {
                            object: shape.object_id,
                            net,
                            position,
                            layer,
                            kind,
                            connection: None,
                        },
                        gap,
                    );
                }
            }
        }
        if nearest.is_some() {
            return nearest.map(|(target, _, _)| target);
        }

        let mut hits = Vec::new();
        if self.tool != Tool::Route || self.snap_tracks {
            let mut stroke = |id, net, layer, locked, kind, path: &[Point]| {
                if !eligible_net(net)
                    || !layers.contains(&layer)
                    || self.preferences.routing.protect_locked && locked
                {
                    return;
                }
                if let Some((gap, position)) = path
                    .windows(2)
                    .filter_map(|w| {
                        if kind == "Track" {
                            segment_snap(view, pointer, self.grid, w)
                        } else {
                            stroke_snap(view, pointer, w)
                        }
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                {
                    hits.push((
                        gap,
                        RouteTarget {
                            object: id,
                            net,
                            layer,
                            position,
                            kind,
                            connection: None,
                        },
                    ));
                }
            };
            for t in &state.pcb.tracks {
                stroke(t.id, t.net_id, t.layer, t.locked, "Track", &t.vertices)
            }
            for o in state.pcb.board.primitives.iter().filter(|o| o.stroke()) {
                if let Some(net) = o.net_id
                    && let Some(&layer) = layers.iter().find(|l| o.layers() == l.bit())
                {
                    stroke(
                        o.id,
                        net,
                        layer,
                        o.locked,
                        if o.arc() { "Arc" } else { "Line" },
                        &o.path(),
                    )
                }
            }
        }
        hits.into_iter()
            .min_by(|(x, a), (y, b)| {
                x.total_cmp(y)
                    .then((a.layer != self.layer).cmp(&(b.layer != self.layer)))
            })
            .map(|(_, target)| target)
            .or_else(|| {
                if self.tool != Tool::Route {
                    return None;
                }
                let position = view.native(pointer, self.grid);
                state.pcb.board.fixed_copper.iter().rev().find_map(|f| {
                    let net = f.net_id?;
                    if f.layer != self.layer || !self.pick_layer(f.layer) || !eligible_net(net) {
                        return None;
                    }
                    let ring: Vec<_> = f.vertices.iter().map(|&p| p.into()).collect();
                    eda_engine::geometry::inside_polygon(position.into(), &ring).then_some(
                        RouteTarget {
                            object: f.id,
                            net,
                            position,
                            layer: f.layer,
                            kind: "Fixed copper",
                            connection: None,
                        },
                    )
                })
            })
            .or_else(|| {
                if !starting || self.tool != Tool::Route || !self.view_connections {
                    return None;
                }
                let line = nearest_line(&self.ratsnest, &self.hidden_connections, pointer, |p| {
                    view.screen(p)
                })?;
                self.line_anchor(state, line)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_hit_tracks_zoom_visibility_and_nearest_end() {
        let net = Id::new_v4();
        let other = Id::new_v4();
        let start = Point::new(0, 0);
        let end = Point::new(100, 0);
        let third = Point::new(0, 100);
        let lines = [
            (net, start, end),
            (other, start, third),
            (net, third, start),
        ];
        let first = Connection { net, start, end };
        let next = Connection {
            net,
            start,
            end: third,
        };
        for scale in [0.5, 1., 3.] {
            let at = |x, y, hidden: &HashSet<Id>| {
                nearest_line(&lines, hidden, Pos2::new(x * scale, y), |p| {
                    Pos2::new(p.x as f32 * scale, p.y as f32 * scale)
                })
            };
            let all = HashSet::new();
            assert_eq!(at(24., 4., &all), Some(first));
            assert_eq!(at(70., 0., &all), Some(first.reversed()));
            assert_eq!(at(24., 7., &all), None);
            assert_eq!(at(24., 1., &HashSet::from([net])), None);
        }
        assert_eq!(first.next(&lines), Some(next));
        assert_eq!(next.next(&lines), Some(first));
        assert_eq!(first.reversed().next(&lines), None);
        let fourth = Point::new(-100, 0);
        let branches = [(net, start, end), (net, third, start), (net, start, fourth)];
        let last = Connection {
            net,
            start,
            end: fourth,
        };
        assert_eq!(next.next(&branches), Some(last));
        assert_eq!(last.next(&branches), Some(first));
    }

    #[test]
    fn connection_pickup_reverses_before_a_waypoint_and_restores_width_after_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj");
        let mut state = eda_format::project_io::load_project(&fixture).unwrap();
        let net = state
            .pcb
            .nets
            .iter()
            .find(|n| n.name == "VIN12")
            .unwrap()
            .id;
        state.pcb.tracks.retain(|t| t.net_id != net);
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.tab = Tab::Pcb;
        app.tool = Tool::Route;
        app.view_connections = true;
        app.view_top_copper = true;
        app.layer = Layer::TopCopper;
        let (_, start, end) = app.ratsnest[0];
        let line = Connection { net, start, end };
        let target = app.line_anchor(&state, line).unwrap();
        let track = &state.pcb.tracks[0];
        let tail = Point::new(18_000_000, 9_000_000);
        let mut partial = state.clone();
        partial.pcb.tracks.push(eda_model::Track {
            width_nm: None,
            id: Id::new_v4(),
            net_id: net,
            layer: Layer::BottomCopper,
            width: 196850,
            vertices: vec![start, tail],
            locked: false,
        });
        app.view_bottom_copper = true;
        let anchor = app
            .line_anchor(
                &partial,
                Connection {
                    net,
                    start: tail,
                    end,
                },
            )
            .unwrap();
        assert_eq!(anchor.layer, Layer::BottomCopper);
        assert_eq!(anchor.position, tail);
        app.pickup_width = true;
        app.user_width = "0.75".into();
        app.width_mode = WidthMode::User;
        app.start_route_at(RouteTarget {
            net: track.net_id,
            object: track.id,
            kind: "Track",
            position: track.vertices[0],
            layer: track.layer,
            connection: None,
        });
        assert_eq!(app.width, selection::width_mm(track.width));
        assert!(app.picked_width);
        assert!(app.finish_connection_stage());
        app.state
            .as_mut()
            .unwrap()
            .pcb
            .board
            .routing
            .planning
            .nets
            .entry(net)
            .or_default()
            .allowed = vec![Layer::BottomCopper];
        app.start_route_at(target);
        assert!(app.path.is_empty());
        assert!(app.status.contains("forbidden"));
        app.state
            .as_mut()
            .unwrap()
            .pcb
            .board
            .routing
            .planning
            .nets
            .remove(&net);
        app.start_route_at(target);
        assert_eq!(app.width, "0.75");
        assert!(!app.picked_width);
        assert_eq!(app.path, [start]);
        app.change_connection(true);
        assert_eq!(app.path, [end]);
        assert_eq!(app.route_line, Some(line.reversed()));
        app.path.push(Point::new(4, 5));
        app.change_connection(true);
        assert_eq!(app.path, [end, Point::new(4, 5)]);
        assert!(app.finish_connection_stage());
        assert_eq!(app.route_line, None);
        assert!(app.path.is_empty());
        assert_eq!(app.state.as_ref().unwrap().pcb.tracks, state.pcb.tracks);
    }

    #[test]
    fn pickup_matches_free_pad_and_fixed_stroke_geometry() {
        use eda_model::primitive::{Kind, Primitive};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj");
        let mut s = eda_format::project_io::load_project(&fixture).unwrap();
        let net = s.pcb.nets[0].id;
        let at = |x: i64| Point::new(393701 * x, 393701 * 26);
        let pad = Primitive {
            id: Id::new_v4(),
            points: vec![at(7)],
            width: 400000,
            height: 400000,
            net_id: Some(net),
            ..Default::default()
        };
        let stroke = Primitive {
            id: Id::new_v4(),
            kind: Kind::Line,
            points: vec![at(10), at(14)],
            width: 120000,
            net_id: Some(net),
            ..Default::default()
        };
        s.pcb.board.primitives = vec![pad.clone(), stroke.clone()];
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.tab = Tab::Pcb;
        app.tool = Tool::Route;
        app.view_top_copper = true;
        app.layer = Layer::TopCopper;
        let view = View {
            pcb_origin: None,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(800.)),
            camera: Camera {
                center: Vec2::new(10., 26.),
                scale: 25.,
                vertical: -1.,
            },
        };
        for (id, point) in [(pad.id, at(7)), (stroke.id, at(12))] {
            let hit = app.route_target(&s, &view, view.screen(point)).unwrap();
            assert_eq!((hit.object, hit.net), (id, net));
        }
        let hit = app.route_target(&s, &view, view.screen(at(12))).unwrap();
        app.pickup_width = true;
        app.start_route_at(hit);
        assert_eq!(app.width, selection::width_mm(stroke.width));
        app.clear_draft();
        app.snap_tracks = false;
        app.view_connections = false;
        assert!(app.route_target(&s, &view, view.screen(at(12))).is_none());
        app.snap_tracks = true;
        let arc = Primitive {
            id: Id::new_v4(),
            kind: Kind::Arc,
            points: vec![at(20), at(22), at(22), at(18)],
            ..stroke.clone()
        };
        let mid = Point::new(at(20).x, at(20).y + 2 * 393701);
        s.pcb.board.primitives.push(arc.clone());
        assert_eq!(
            app.route_target(&s, &view, view.screen(mid))
                .unwrap()
                .object,
            arc.id
        );
        assert!(app.route_target(&s, &view, view.screen(at(20))).is_none());
        let origin = at(26);
        let end = Point::new(origin.x + 2000000, origin.y + 1000001);
        let mid = Point::new(origin.x + 1000000, origin.y + 500000);
        let oblique = Primitive {
            id: Id::new_v4(),
            points: vec![origin, end],
            ..stroke.clone()
        };
        s.pcb.board.primitives.push(oblique.clone());
        let zoom = View {
            pcb_origin: None,
            rect: view.rect,
            camera: Camera {
                center: Vec2::new(mid.x as f32, mid.y as f32) / NATIVE_PER_MM,
                scale: 8000.,
                vertical: -1.,
            },
        };
        let pointer = zoom.screen(mid);
        let hit = app.route_target(&s, &zoom, pointer).unwrap();
        assert_eq!(hit.object, oblique.id);
        assert!(hit.position.x.abs_diff(mid.x) <= 2 && hit.position.y.abs_diff(mid.y) <= 2);
        let foreign = s.pcb.nets.iter().find(|n| n.id != net).unwrap().id;
        let region = eda_model::pcb::FixedCopper {
            id: Id::new_v4(),
            net_id: Some(foreign),
            layer: app.layer,
            kind: eda_model::pcb::CopperKind::Region,
            locked: false,
            vertices: eda_model::pcb::FixedCopper::rectangle(
                Point::new(mid.x - 100000, mid.y - 100000),
                Point::new(mid.x + 100000, mid.y + 100000),
            ),
        };
        assert!(!app.route_overlap(&s, &zoom, pointer, hit));
        s.pcb.board.fixed_copper.push(region);
        assert!(app.route_overlap(&s, &zoom, pointer, hit));
        assert_eq!(
            completion_target(&s, net, at(10), app.layer, app.layer, at(7)),
            Some(at(7))
        );
    }

    #[test]
    fn completion_excludes_connected_copper_and_other_nets() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj");
        let mut state = eda_format::project_io::load_project(&path).unwrap();
        let net = state
            .pcb
            .nets
            .iter()
            .find(|n| n.name == "LED_A")
            .unwrap()
            .id;
        let track = state.pcb.tracks.iter().find(|t| t.net_id == net).unwrap();
        let (start, end, layer) = (
            track.vertices[0],
            *track.vertices.last().unwrap(),
            track.layer,
        );
        assert_eq!(
            completion_target(&state, net, start, layer, layer, end),
            None
        );
        state.pcb.tracks.retain(|t| t.net_id != net);
        assert_eq!(
            completion_target(&state, net, start, layer, layer, start),
            Some(end)
        );
        assert_eq!(
            completion_target(
                &state,
                net,
                start,
                layer,
                pcb_workspace::other_layer(layer),
                end
            ),
            None
        );
    }
}
