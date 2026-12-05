use super::*;

#[derive(Clone, Copy)]
pub(super) struct RouteTarget {
    pub object: Id,
    pub net: Id,
    pub position: Point,
    pub layer: Layer,
    pub kind: &'static str,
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
