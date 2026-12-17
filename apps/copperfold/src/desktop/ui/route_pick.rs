use super::*;

#[derive(Clone, Copy)]
pub(super) struct RouteTarget {
    pub object: Id,
    pub net: Id,
    pub position: Point,
    pub layer: Layer,
    pub kind: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WidthMode {
    Minimum,
    Preferred,
    Maximum,
    User,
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
    let shapes = copper(state);
    let members: Vec<_> = shapes.iter().filter(|s| s.net_id == Some(net)).collect();
    let groups = eda_engine::pours::groups(state, &members);
    let mask = |layer| if layer == Layer::TopCopper { 1 } else { 2 };
    let start_index = members.iter().position(|s| {
        s.layers & mask(first) != 0 && separation(Shape::Circle(start.into(), 0.), s.shape) == 0.
    })?;
    let start_group = groups[start_index];
    let pads: HashSet<_> = state.pcb.pads.iter().map(|p| p.id).collect();
    members
        .iter()
        .zip(groups)
        .filter(|(s, g)| {
            *g != start_group && s.layers & mask(active) != 0 && pads.contains(&s.object_id)
        })
        .map(|(s, _)| s.shape.center())
        .min_by_key(|p| {
            let dx = i128::from(p.x) - i128::from(cursor.x);
            let dy = i128::from(p.y) - i128::from(cursor.y);
            dx * dx + dy * dy
        })
}

impl DesktopApp {
    pub(super) fn set_width_mode(&mut self, mode: WidthMode) {
        let previous = self.width.clone();
        self.width_mode = mode;
        if mode == WidthMode::User {
            self.width.clone_from(&self.user_width);
        } else if let Some(state) = &self.state {
            let rules = eda_engine::checks::constraints(state);
            let min = eda_engine::checks::route_width(state, self.net.unwrap_or_default(), &rules);
            let max = rules.maximum_track_width;
            if max.is_some_and(|upper| upper < min) {
                self.width = selection::width_mm(min);
                self.status =
                    "Routing width rules conflict: net minimum exceeds the project maximum".into();
                return;
            }
            let preferred = rules
                .preferred_track_width
                .unwrap_or(min)
                .clamp(min, max.unwrap_or(i64::MAX));
            let width = match mode {
                WidthMode::Minimum => min,
                WidthMode::Maximum => max.unwrap_or(preferred),
                _ => preferred,
            };
            self.width = selection::width_mm(width);
        }
        self.freeze_width(previous);
        self.status = format!("{} · {} mm", mode.label(), self.width);
    }

    pub(super) fn complete_connection(&mut self, cursor: Point) {
        let (Some(state), Some(net), Some(&last)) = (&self.state, self.net, self.path.last())
        else {
            return;
        };
        let (start, first) = match self.route_legs.first() {
            Some(leg) => (
                leg.vertices[0].to_native().expect("native route anchor"),
                leg.layer,
            ),
            None => (self.path[0], self.layer),
        };
        let Some(target) = completion_target(state, net, start, first, self.layer, cursor) else {
            self.status = "No unconnected destination pad on this layer".into();
            return;
        };
        for forward in [self.corner_forward, !self.corner_forward] {
            let mut path = self.path.clone();
            path.extend(corner_path(last, target, self.corner_style, forward));
            let Some(cmd) = self.route_command(path.into_iter().map(coordinate).collect()) else {
                return;
            };
            if eda_engine::commands::legal_route_completion(state, &cmd) {
                if self.execute_result(cmd) {
                    self.path.clear();
                    self.route_legs.clear();
                    self.status = "Connection completed".into();
                }
                return;
            }
        }
        self.status =
            "Cannot complete connection here · place another bend or change layers".into();
    }
}

impl DesktopApp {
    pub(super) fn route_target(
        &self,
        state: &ProjectState,
        view: &View,
        pointer: Pos2,
    ) -> Option<RouteTarget> {
        let starting = self.path.is_empty();
        if !starting && !self.snap_to_copper {
            return None;
        }
        let layers =
            COPPER_LAYERS.map(|layer| self.pick_layer(layer) && (starting || layer == self.layer));
        let eligible_net = |net| starting || !self.routing_mode.walks() || Some(net) == self.net;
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
        let pad_ids: HashSet<_> = state.pcb.pads.iter().map(|p| p.id).collect();
        let via_ids: HashSet<_> = state.pcb.vias.iter().map(|v| v.id).collect();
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
            let position = shape.shape.center();
            let gap = view.screen(position).distance_sq(pointer);
            if gap > 12.0_f32.powi(2) {
                continue;
            }
            for (i, layer) in COPPER_LAYERS.into_iter().enumerate() {
                if layers[i] && shape.layers & (1 << i) != 0 {
                    consider(
                        RouteTarget {
                            object: shape.object_id,
                            net,
                            position,
                            layer,
                            kind,
                        },
                        gap,
                    );
                }
            }
        }
        if nearest.is_some() {
            return nearest.map(|(target, _, _)| target);
        }
        state
            .pcb
            .tracks
            .iter()
            .filter(|t| eligible_net(t.net_id))
            .filter(|t| {
                COPPER_LAYERS
                    .iter()
                    .zip(layers)
                    .any(|(&l, visible)| visible && l == t.layer)
            })
            .flat_map(|t| {
                t.vertices.windows(2).filter_map(move |edge| {
                    segment_snap(view, pointer, self.grid, edge).map(|(gap, position)| {
                        (
                            RouteTarget {
                                object: t.id,
                                net: t.net_id,
                                position,
                                layer: t.layer,
                                kind: "Track",
                            },
                            gap,
                        )
                    })
                })
            })
            .min_by(|(a, x), (b, y)| {
                (Some(a.net) != self.net && !starting)
                    .cmp(&(Some(b.net) != self.net && !starting))
                    .then_with(|| x.total_cmp(y))
                    .then((a.layer != self.layer).cmp(&(b.layer != self.layer)))
            })
            .map(|(target, _)| target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
