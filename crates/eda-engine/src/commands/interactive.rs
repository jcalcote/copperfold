//! One click of the PCB router. Only the new run is solved. Prior clicks are
//! already in the document and serve as anchors, never as replaceable loops.
use super::*;
use eda_model::{
    Layer,
    primitive::{Face, Kind, Primitive},
};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub net: Option<Id>,
    pub layer: Layer,
    pub vertices: Vec<Coordinate>,
    pub width: String,
    pub radius_um: Option<u32>,
    #[serde(default)]
    pub radius_native: Option<i64>,
    pub transition: Option<(Layer, RouteVia, u64)>,
    pub origin: (Point, Layer),
    pub prior: Vec<Id>,
    pub loop_removal: LoopRemoval,
    pub trim: bool,
    pub walk: bool,
    pub push: bool,
    pub push_vias: bool,
    pub ignore: bool,
    pub auto_neck: bool,
    pub gloss: u8,
    pub neighbor_gloss: u8,
    #[serde(default)]
    pub center_ratio: u8,
}

/// A rejoin ends the current bypass, even if loop removal was disabled
/// on that click. Use centerline contacts, not proximity to the old width.
pub fn rejoins(s: &ProjectState, net: Id, p: Point, layer: Layer) -> bool {
    contact(s, &crate::geometry::lands(s), net, p, layer)
}

fn contact(
    s: &ProjectState,
    lands: &[crate::geometry::Copper],
    net: Id,
    p: Point,
    layer: Layer,
) -> bool {
    s.pcb.tracks.iter().any(|t| {
        t.net_id == net
            && t.layer == layer
            && t.vertices
                .windows(2)
                .any(|w| crate::connectivity::on_segment(p, w[0], w[1]))
    }) || lands.iter().any(|land| {
        land.net_id == Some(net) && land.layers & layer.bit() != 0 && land.anchor() == p
    })
}

type PriorPath = Vec<(Id, (Point, Layer))>;

impl Step {
    /// The caller's prior IDs and origin are hints, not permission to cut
    /// arbitrary spans. Prove a unique directed walk to this click first.
    fn prior_path(&self, s: &ProjectState, net: Id, start: Point) -> Option<PriorPath> {
        let prior: HashSet<_> = self.prior.iter().copied().collect();
        let mut pieces = Vec::new();
        for t in s
            .pcb
            .tracks
            .iter()
            .filter(|t| prior.contains(&t.id) && t.net_id == net)
        {
            pieces.push((t.id, t.layer, *t.vertices.first()?, *t.vertices.last()?));
        }
        for o in s
            .pcb
            .board
            .primitives
            .iter()
            .filter(|o| prior.contains(&o.id) && o.routed && o.net_id == Some(net))
        {
            let path = o.path();
            let layer = s
                .pcb
                .board
                .layers()
                .into_iter()
                .find(|l| l.bit() == o.layers())?;
            pieces.push((o.id, layer, *path.first()?, *path.last()?));
        }
        let mut vias: Vec<_> = s
            .pcb
            .vias
            .iter()
            .filter(|v| prior.contains(&v.id) && v.net_id == net)
            .collect();
        if pieces.len() + vias.len() != self.prior.len() {
            return None;
        }
        let mut path = Vec::new();
        let mut site = self.origin;
        while site != (start, self.layer) {
            if let Some(index) = vias.iter().position(|v| v.position == site.0) {
                let v = vias.swap_remove(index);
                let mask = s.pcb.board.expand(v.layer_mask);
                if mask & site.1.bit() == 0 {
                    return None;
                }
                let layer = if site.0 == start {
                    self.layer
                } else {
                    let mut exits = pieces
                        .iter()
                        .filter(|(_, l, p, _)| *p == site.0 && mask & l.bit() != 0);
                    let layer = exits.next()?.1;
                    if exits.next().is_some() {
                        return None;
                    }
                    layer
                };
                if mask & layer.bit() == 0 || site.1 == layer {
                    return None;
                }
                site.1 = layer;
                path.push((v.id, site));
            } else {
                let mut candidates = pieces
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, l, a, _))| (*a, *l) == site);
                let index = candidates.next()?.0;
                if candidates.next().is_some() {
                    return None;
                }
                let (id, _, _, b) = pieces.swap_remove(index);
                site.0 = b;
                path.push((id, site));
            }
        }
        // Older clients included the surviving split tail in their ID
        // delta. It is old copper at this rejoin, never part of the walk.
        if path.is_empty()
            || !vias.is_empty()
            || pieces.len() > 1
            || pieces
                .iter()
                .any(|(_, l, a, b)| *l != self.layer || (*a != start && *b != start))
        {
            return None;
        }
        Some(path)
    }

    fn replacement(
        &self,
        s: &ProjectState,
        net: Id,
        start: Point,
        end: Point,
    ) -> Option<(crate::unroute::Connection, Vec<Id>)> {
        if self.loop_removal == LoopRemoval::Off || !s.pcb.board.signal(self.origin.1) {
            return None;
        }
        let mut old = std::borrow::Cow::Borrowed(s);
        let mut active = Vec::new();
        let mut origin = self.origin;
        if !self.prior.is_empty() {
            let path = self.prior_path(s, net, start)?;
            let walked: HashSet<_> = path.iter().map(|(id, _)| *id).collect();
            old.to_mut().pcb.tracks.retain(|t| !walked.contains(&t.id));
            old.to_mut().pcb.vias.retain(|v| !walked.contains(&v.id));
            old.to_mut()
                .pcb
                .board
                .primitives
                .retain(|o| !walked.contains(&o.id));
            let lands = crate::geometry::lands(&old);
            for (id, site) in path {
                active.push(id);
                if contact(&old, &lands, net, site.0, site.1) {
                    origin = site;
                    active.clear();
                }
            }
        } else if origin != (start, self.layer) {
            return None;
        }
        // A click in free space commits a waypoint. Only a subsequent
        // rejoin may cut off a tail at the original contact.
        if self.trim && !contact(&old, &crate::geometry::lands(&old), net, end, self.layer) {
            return None;
        }
        let plan = crate::unroute::replacement(
            &old,
            net,
            origin,
            (end, self.layer),
            self.loop_removal,
            self.trim,
        )?;
        Some((plan, active))
    }

    /// Explain a retained span only if both terminals are on prior routing.
    /// A new pad-to-pad connection may have no old span to remove.
    pub fn retention_hint(&self, s: &ProjectState) -> Option<&'static str> {
        let net = self.net?;
        let start = self.vertices.first()?.to_native().ok()?;
        let end = self.vertices.last()?.to_native().ok()?;
        if self.loop_removal == LoopRemoval::Off || self.vertices.len() < 2 {
            return None;
        }
        let old_at = |(p, l)| {
            s.pcb.tracks.iter().any(|t| {
                t.net_id == net
                    && t.layer == l
                    && !self.prior.contains(&t.id)
                    && t.vertices
                        .windows(2)
                        .any(|w| crate::connectivity::on_segment(p, w[0], w[1]))
            })
        };
        if !old_at(self.origin) || !old_at((end, self.layer)) {
            return None;
        }
        let Some((plan, prior)) = self.replacement(s, net, start, end) else {
            return Some(
                "Kept existing copper · no unique safe span. Check grazing contacts, branches and locks.",
            );
        };
        let width = eda_model::dimension::parse_size(&self.width, Unit::Millimeter).ok()?;
        let narrowest = s
            .pcb
            .tracks
            .iter()
            .filter(|t| prior.contains(&t.id))
            .map(|t| t.width)
            .fold(width, i64::min);
        s.pcb
            .tracks
            .iter()
            .any(|t| t.width > narrowest && plan.intervals.iter().any(|e| e.track == t.id))
            .then_some("Kept wider routing · match the existing width along the full bypass.")
    }

    pub(super) fn commit(self, s: &mut ProjectState) -> Result<ApplyEffects, EngineError> {
        let bad = EngineError::InvalidGeometry;
        let width = eda_model::dimension::parse_size(&self.width, Unit::Millimeter)
            .map_err(|_| EngineError::InvalidGeometry)?;
        let points = self
            .vertices
            .iter()
            .map(Coordinate::to_native)
            .collect::<Result<Vec<_>, _>>()?;
        let layer = self.layer;
        if !s.pcb.board.signal(layer)
            || width <= 0
            || points.is_empty()
            || points.windows(2).any(|p| p[0] == p[1])
            || (points.len() == 1 && self.transition.is_none())
        {
            return Err(bad);
        }
        let end = *points.last().unwrap();
        let mut ids = Vec::new();
        let Some(net) = self.net else {
            if self.transition.is_some() || self.radius_um.is_some() || self.radius_native.is_some()
            {
                return Err(EngineError::SlideBlocked(
                    "No Net supports single-layer straight tracks only",
                ));
            }
            let face = match layer {
                Layer::TopCopper => Face::Top,
                Layer::BottomCopper => Face::Bottom,
                Layer::Inner(n) => Face::Inner(n),
                _ => return Err(bad),
            };
            let mut previous = s
                .pcb
                .board
                .primitives
                .iter()
                .rev()
                .find(|p| self.prior.contains(&p.id))
                .cloned();
            for pair in points.windows(2) {
                let line = Primitive {
                    joined_from: previous.as_ref().map(|p| p.id),
                    id: Id::new_v4(),
                    points: pair.to_vec(),
                    kind: Kind::Line,
                    width,
                    width_nm: eda_model::dimension::entered_nm(&self.width, Unit::Millimeter),
                    face,
                    ..Default::default()
                };
                if !line.valid() || previous.as_ref().is_some_and(|p| !line.joined_to(p)) {
                    return Err(bad);
                }
                previous = Some(line.clone());
                ids.push(line.id);
                s.pcb.board.primitives.push(line);
            }
            crate::route_nodes::validate(s, s, &ids)?;
            return Ok((ids, vec![s.pcb.id], vec![]));
        };
        if !s.pcb.nets.iter().any(|n| n.id == net) {
            return Err(EngineError::UnknownId);
        }
        let plan = &s.pcb.board.routing.planning;
        if !plan.permits_layer(net, layer)
            || self
                .transition
                .as_ref()
                .is_some_and(|(target, _, _)| !plan.permits_layer(net, *target))
        {
            return Err(EngineError::SlideBlocked(
                "Routing layer forbidden for this net",
            ));
        }
        let replacement = if points.len() > 1 {
            self.replacement(s, net, points[0], end)
        } else {
            None
        };
        if points.len() > 1 {
            let id = Id::new_v4();
            s.pcb.tracks.push(Track {
                width_nm: eda_model::dimension::entered_nm(&self.width, Unit::Millimeter),
                id,
                net_id: net,
                layer,
                width,
                vertices: points,
                locked: false,
            });
            ids.push(id);
        }
        if let Some((target, ref via, layer_mask)) = self.transition {
            if !s.pcb.board.signal(target) {
                return Err(bad);
            }
            let span = s.pcb.board.expand(layer_mask);
            if (layer_mask != 3 && s.pcb.board.via_type(layer_mask).is_none())
                || span & layer.bit() == 0
                || span & target.bit() == 0
            {
                return Err(bad);
            }
            let (diameter, drill) = via.dimensions()?;
            let rules = crate::checks::physical::via_settings(s, net, layer_mask);
            crate::checks::via::validate_span(s, layer_mask, &rules, diameter, drill)?;
            if crate::geometry::lands(s)
                .iter()
                .any(|p| p.anchor() == end && p.layers & span != 0)
            {
                return Err(EngineError::SlideBlocked(
                    "A pad or via already occupies this position",
                ));
            }
            let id = Id::new_v4();
            let (diameter_nm, drill_nm) = via.nanometres();
            s.pcb.vias.push(Via {
                protection: eda_model::pcb::ViaProtection::inherited(),
                diameter_nm,
                drill_nm,
                id,
                position: end,
                net_id: net,
                layer_mask,
                diameter,
                drill,
                tented: s.pcb.board.via_tenting,
                locked: false,
                micro: None,
                testpoints: [false; 4],
            });
            ids.push(id);
        }
        if self.auto_neck && !self.ignore && (self.push || self.walk) {
            crate::neck::apply(s, &mut ids)?
        }
        let removed = replacement
            .map(|(plan, active)| crate::unroute::replace_if_wide(s, Some(plan), &ids, &active))
            .unwrap_or_default();
        let created = ids.len();
        finish_route(s, &mut ids, self.walk, self.push, self.push_vias)?;
        for (set, effort) in [
            (&ids[..created], self.gloss),
            (&ids[created..], self.neighbor_gloss),
        ] {
            if effort != 0 {
                let before = s.clone();
                let changed = crate::gloss::effort(s, Some(&set.iter().copied().collect()), effort);
                if !changed.is_empty() {
                    crate::route_nodes::validate(&before, s, &changed)?
                }
            }
        }
        if !self.ignore && (self.push || self.walk) {
            crate::hug::center(s, &ids[..created], self.center_ratio);
        }
        if let Some(radius) = self
            .radius_native
            .or_else(|| self.radius_um.map(eda_model::stack::native_um))
        {
            crate::route_edit::round_route(s, &mut ids, created, radius)?
        }
        crate::checks::physical::guard(s, &ids)?;
        if !self.ignore || self.transition.is_some() {
            crate::route_nodes::validate(s, s, &ids)?
        }
        if self.trim
            && self.loop_removal != LoopRemoval::Off
            && self.radius_native.is_none()
            && self.radius_um.is_none()
        {
            let cuts = crate::unroute::trim_interior(s, net, &ids[..created], &self.prior);
            ids.extend(cuts);
        }
        ids.extend(removed);
        Ok((ids, vec![s.pcb.id], vec![]))
    }
}

pub(crate) fn revise(
    s: &mut ProjectState,
    ids: &[Id],
    vias: bool,
    effort: Option<u8>,
) -> Result<Vec<Id>, EngineError> {
    let scope = if vias {
        ids.to_vec()
    } else {
        crate::unroute::revision_span(s, ids)?
    };
    let ids = &scope[..];
    if s.pcb.tracks.iter().any(|t| ids.contains(&t.id) && t.locked)
        || s.pcb
            .board
            .primitives
            .iter()
            .any(|o| ids.contains(&o.id) && o.locked)
    {
        return Err(crate::copper_lock::LOCKED);
    }
    let mut trial = s.clone();
    let mut changed = Vec::new();
    if let Some(level) = effort {
        let selected: HashSet<_> = ids
            .iter()
            .copied()
            .filter(|id| {
                !s.pcb
                    .board
                    .primitives
                    .iter()
                    .any(|o| o.id == *id && o.routed)
            })
            .collect();
        if s.pcb
            .tracks
            .iter()
            .filter(|t| selected.contains(&t.id))
            .count()
            != selected.len()
        {
            return Err(EngineError::UnknownId);
        }
        if level != 0 {
            changed = crate::gloss::effort(&mut trial, Some(&selected), level)
        }
    } else {
        for &id in ids {
            if vias {
                let via = trial
                    .pcb
                    .vias
                    .iter_mut()
                    .find(|v| v.id == id)
                    .ok_or(EngineError::UnknownId)?;
                if via.locked {
                    return Err(crate::copper_lock::LOCKED);
                }
                let effective = crate::checks::physical::object_rules(
                    s,
                    id,
                    via.net_id,
                    s.pcb.board.expand(via.layer_mask),
                );
                let rules = &effective.settings;
                let (land, drill) = crate::checks::via::precise_size(
                    &effective,
                    rules
                        .preferred_track_width
                        .unwrap_or(rules.default_track_width),
                    crate::checks::via::SizeMode::Preferred,
                )?;
                let (d, h) = (land.native(), drill.native());
                crate::checks::via::validate_span(s, via.layer_mask, rules, d, h)?;
                if (land, drill)
                    != (
                        eda_model::dimension::scalar(via.diameter, via.diameter_nm),
                        eda_model::dimension::scalar(via.drill, via.drill_nm),
                    )
                {
                    (via.diameter, via.drill) = (d, h);
                    via.diameter_nm = Some(land.nm() as i64);
                    via.drill_nm = Some(drill.nm() as i64);
                    changed.push(id)
                }
            } else {
                let (net, layer, width, nm, locked) =
                    if let Some(t) = trial.pcb.tracks.iter_mut().find(|t| t.id == id) {
                        (
                            t.net_id,
                            t.layer.bit(),
                            &mut t.width,
                            &mut t.width_nm,
                            t.locked,
                        )
                    } else if let Some(o) = trial
                        .pcb
                        .board
                        .primitives
                        .iter_mut()
                        .find(|o| o.id == id && o.routed && o.arc())
                    {
                        (
                            o.net_id.ok_or(EngineError::UnknownId)?,
                            o.layers(),
                            &mut o.width,
                            &mut o.width_nm,
                            o.locked,
                        )
                    } else {
                        return Err(EngineError::UnknownId);
                    };
                if locked {
                    return Err(crate::copper_lock::LOCKED);
                }
                let (w, exact) = retrace_width(s, id, net, layer)?;
                if eda_model::dimension::scalar(w, exact)
                    != eda_model::dimension::scalar(*width, *nm)
                {
                    *width = w;
                    *nm = exact;
                    changed.push(id)
                }
            }
        }
    }
    if !changed.is_empty() {
        crate::checks::physical::guard(&trial, &changed)?;
        crate::route_nodes::validate(s, &trial, &changed)?;
        *s = trial;
    }
    Ok(changed)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drag {
    pub free: bool,
    pub ignore: bool,
    pub walk: bool,
    pub vertex: u8,
    pub middle: bool,
    pub hugging: u8,
    pub neighbor: u8,
    #[serde(default)]
    pub center_ratio: u8,
}
impl Drag {
    pub(super) fn apply(self, s: &mut ProjectState, cmd: &Command) -> Result<Vec<Id>, EngineError> {
        let mut trial = s.clone();
        let bad = EngineError::InvalidGeometry;
        let id = match cmd {
            Command::SlideTrackSegment { track_id, .. }
            | Command::DragRouteJunction { track_id, .. }
            | Command::DeformRouteCorner { track_id, .. } => *track_id,
            Command::DragVia { via_id, .. } => *via_id,
            _ => return Err(bad),
        };
        let ids = if self.free {
            if let Command::DragVia { position, .. } = cmd {
                trial
                    .pcb
                    .vias
                    .iter_mut()
                    .find(|v| v.id == id)
                    .ok_or(EngineError::UnknownId)?
                    .position = position.to_native()?;
            } else {
                let t = trial
                    .pcb
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == id)
                    .ok_or(EngineError::UnknownId)?;
                let delta = match cmd {
                    Command::SlideTrackSegment { offset, .. }
                    | Command::DeformRouteCorner { offset, .. } => offset.to_native()?,
                    Command::DragRouteJunction {
                        position, origin, ..
                    } => {
                        let (p, q) = (position.to_native()?, origin.to_native()?);
                        Point::new(
                            p.x.checked_sub(q.x).ok_or(EngineError::InvalidGeometry)?,
                            p.y.checked_sub(q.y).ok_or(EngineError::InvalidGeometry)?,
                        )
                    }
                    _ => return Err(bad),
                };
                for p in &mut t.vertices {
                    p.x =
                        p.x.checked_add(delta.x)
                            .ok_or(EngineError::InvalidGeometry)?;
                    p.y =
                        p.y.checked_add(delta.y)
                            .ok_or(EngineError::InvalidGeometry)?;
                }
            }
            crate::route_nodes::validate(&trial, &trial, &[id])?;
            vec![id]
        } else if let Command::DeformRouteCorner {
            vertex_index,
            offset,
            ..
        } = cmd
            && self.vertex != 0
        {
            let delta = offset.to_native()?;
            if self.vertex == 1 {
                let t = trial
                    .pcb
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == id)
                    .ok_or(EngineError::UnknownId)?;
                if !crate::route_nodes::is_square_corner(t, *vertex_index) {
                    return Err(bad);
                }
                let p = &mut t.vertices[*vertex_index];
                *p = Point::new(
                    p.x.checked_add(delta.x)
                        .ok_or(EngineError::InvalidGeometry)?,
                    p.y.checked_add(delta.y)
                        .ok_or(EngineError::InvalidGeometry)?,
                );
                if t.vertices.windows(2).any(|p| p[0] == p[1]) {
                    return Err(bad);
                }
                crate::route_nodes::validate(s, &trial, &[id])?;
                vec![id]
            } else {
                let radius = ((delta.x as f64).hypot(delta.y as f64) * 0.00254).round() as u32;
                if radius == 0 {
                    return Ok(vec![]);
                }
                crate::route_edit::edit(
                    &mut trial,
                    vec![id],
                    crate::RouteAction::Round,
                    Some(
                        vertex_index
                            .checked_sub(1)
                            .ok_or(EngineError::InvalidGeometry)?,
                    ),
                    Some(radius),
                )?
            }
        } else if self.middle
            && let Command::SlideTrackSegment {
                segment_index,
                offset,
                ..
            } = cmd
        {
            let t = trial
                .pcb
                .tracks
                .iter_mut()
                .find(|t| t.id == id)
                .ok_or(EngineError::UnknownId)?;
            let (a, b) = t
                .vertices
                .windows(2)
                .nth(*segment_index)
                .map(|p| (p[0], p[1]))
                .ok_or(EngineError::InvalidGeometry)?;
            let delta = offset.to_native()?;
            if delta == Point::default() {
                return Ok(vec![]);
            }
            let mid = Point::new(
                a.x.midpoint(b.x)
                    .checked_add(delta.x)
                    .ok_or(EngineError::InvalidGeometry)?,
                a.y.midpoint(b.y)
                    .checked_add(delta.y)
                    .ok_or(EngineError::InvalidGeometry)?,
            );
            let left = crate::gloss::corners(a, mid).ok_or(EngineError::InvalidGeometry)?[0];
            let right = crate::gloss::corners(mid, b).ok_or(EngineError::InvalidGeometry)?[1];
            t.vertices
                .splice(segment_index + 1..segment_index + 1, [left, mid, right]);
            t.vertices.dedup();
            if t.vertices
                .windows(3)
                .any(|p| eda_model::primitive::retraces(p[0], p[1], p[2]))
            {
                return Err(EngineError::SlideBlocked("Midpoint drag would double back"));
            }
            crate::route_nodes::validate(s, &trial, &[id])?;
            vec![id]
        } else if self.ignore {
            // Ignore movable and fixed foreign routing. Preserve same-net
            // connectivity, mechanical limits, lands, keepouts and drills.
            let net = s
                .pcb
                .tracks
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.net_id)
                .or_else(|| s.pcb.vias.iter().find(|v| v.id == id).map(|v| v.net_id))
                .ok_or(EngineError::UnknownId)?;
            let mut isolated = s.clone();
            isolated.pcb.tracks.retain(|t| t.net_id == net);
            let ids = edit_routed_copper(&mut isolated, cmd)?;
            for t in isolated.pcb.tracks {
                if let Some(old) = trial.pcb.tracks.iter_mut().find(|o| o.id == t.id) {
                    *old = t
                }
            }
            trial.pcb.vias = isolated.pcb.vias;
            ids
        } else {
            let ids = edit_routed_copper(&mut trial, cmd)?;
            if self.walk
                && matches!(cmd, Command::SlideTrackSegment { .. })
                && ids.iter().any(|&i| i != id)
            {
                return Err(EngineError::SlideBlocked(
                    "Walkaround requires displacing nearby routing",
                ));
            }
            if self.neighbor != 0 {
                let before = trial.clone();
                let neighbors = ids.iter().copied().filter(|&i| i != id).collect();
                let changed = crate::gloss::effort(&mut trial, Some(&neighbors), self.neighbor);
                if !changed.is_empty() {
                    crate::route_nodes::validate(&before, &trial, &changed)?
                }
            }
            ids
        };
        let mut ids = ids;
        if !self.free
            && !self.ignore
            && matches!(
                cmd,
                Command::SlideTrackSegment {
                    hug_at: Some(_),
                    ..
                }
            )
            && ids.contains(&id)
        {
            crate::hug::center(&mut trial, &[id], self.center_ratio);
        }
        if !self.free
            && self.hugging != 0
            && matches!(cmd, Command::SlideTrackSegment { .. })
            && ids.contains(&id)
        {
            let t = trial
                .pcb
                .tracks
                .iter()
                .find(|t| t.id == id)
                .ok_or(EngineError::UnknownId)?;
            let nearby_curve = trial.pcb.vias.iter().any(|v| {
                v.net_id != t.net_id
                    && t.vertices.iter().any(|&p| {
                        crate::geometry::separation(
                            crate::geometry::Shape::Circle(p.into(), t.width as f64),
                            crate::geometry::Shape::Circle(v.position.into(), v.diameter as f64),
                        ) < 1.
                    })
            });
            if self.hugging == 2 || nearby_curve {
                ids.extend(crate::route_edit::edit(
                    &mut trial,
                    vec![id],
                    crate::RouteAction::Round,
                    None,
                    Some(500),
                )?);
                ids.sort_unstable();
                ids.dedup();
            }
        }
        crate::copper_lock::check(&s.pcb, &trial.pcb)?;
        *s = trial;
        Ok(ids)
    }
}

pub(crate) fn retrace_width(
    s: &ProjectState,
    id: Id,
    net: Id,
    mask: u64,
) -> Result<(i64, Option<i64>), EngineError> {
    let effective = crate::checks::physical::object_rules(s, id, net, mask);
    let settings = effective.settings;
    let limits = effective.sizes[0];
    let min = settings.default_track_width;
    let target = settings
        .preferred_track_width
        .unwrap_or(min)
        .max(min)
        .min(settings.maximum_track_width.unwrap_or(i64::MAX));
    if min <= 0 || target < min {
        return Err(EngineError::RouteEdit(
            "No valid routing width rule for this layer and net".into(),
        ));
    }
    let mut trial = s.clone();
    let size = |w| {
        let n = if w == target {
            limits[1].or(limits[0])
        } else if w == min {
            limits[0]
        } else {
            None
        };
        (w, n.filter(|n| n.native() == w).map(|n| n.nm() as i64))
    };
    let mut fits = |w| {
        if let Some(t) = trial.pcb.tracks.iter_mut().find(|t| t.id == id) {
            (t.width, t.width_nm) = size(w)
        } else if let Some(a) = trial
            .pcb
            .board
            .primitives
            .iter_mut()
            .find(|o| o.id == id && o.arc() && o.routed)
        {
            (a.width, a.width_nm) = size(w);
            if !a.valid() {
                return false;
            }
        } else {
            return false;
        }
        crate::checks::physical::guard(&trial, &[id]).is_ok()
            && crate::route_nodes::validate_with(&trial, &trial, &[id], crate::geometry::Gap::Exact)
                .is_ok()
    };
    if fits(target) {
        return Ok(size(target));
    }
    if !fits(min) {
        return Err(EngineError::RouteEdit(
            "Retrace blocked even at the minimum rule width".into(),
        ));
    }
    Ok(size(crate::neck::widest(min, target - 1, fits)))
}
