use eda_model::Point;

/// Slide one edge of an axis-aligned rectangular perimeter without changing winding.
pub fn move_edge(outline: &[Point], edge: usize, target: Point) -> Option<Vec<Point>> {
    if outline.len() != 4 || edge >= 4 {
        return None;
    }
    let a = outline[edge];
    let next = (edge + 1) % 4;
    let b = outline[next];
    let c = outline[(edge + 2) % 4];
    let d = outline[(edge + 3) % 4];
    let mut changed = outline.to_vec();
    if a.x == b.x && c.x == d.x && a.y == d.y && b.y == c.y && a.y != b.y {
        if target.x.cmp(&c.x) != a.x.cmp(&c.x) || a.x == c.x {
            return None;
        }
        changed[edge].x = target.x;
        changed[next].x = target.x;
    } else if a.y == b.y && c.y == d.y && a.x == d.x && b.x == c.x && a.x != b.x {
        if target.y.cmp(&c.y) != a.y.cmp(&c.y) || a.y == c.y {
            return None;
        }
        changed[edge].y = target.y;
        changed[next].y = target.y;
    } else {
        return None;
    }
    Some(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supports_both_windings_and_rejects_a_collapsed_or_inverted_board() {
        let mut r = [
            Point::new(0, 0),
            Point::new(10, 0),
            Point::new(10, 20),
            Point::new(0, 20),
        ];
        for _ in 0..2 {
            for i in 0..4 {
                assert!(move_edge(&r, i, r[i]).is_some());
                let opposite = r[(i + 2) % 4];
                assert!(move_edge(&r, i, opposite).is_none());
            }
            r.reverse();
        }
    }
}

/// A closed perimeter may touch itself only at consecutive edges' common vertex.
pub fn valid_outline(points: &[Point]) -> bool {
    use crate::geometry::{P, segments_intersect};
    if points.len() < 3 {
        return false;
    }
    let n = points.len();
    for i in 0..n {
        let (a, b, c) = (points[i], points[(i + 1) % n], points[(i + 2) % n]);
        if a == b {
            return false;
        }
        let (a, b, c) = (P::from(a), P::from(b), P::from(c));
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let (ex, ey) = (c.x - b.x, c.y - b.y);
        if dx * ey == dy * ex && dx * ex + dy * ey <= 0.0 {
            return false;
        }
        for j in i + 2..n {
            if (j + 1) % n != i
                && segments_intersect(a, b, points[j].into(), points[(j + 1) % n].into())
            {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod polygon_tests {
    use super::*;
    #[test]
    fn accepts_a_notch_but_rejects_crossings_and_folded_edges() {
        let p = |pairs: &[(i64, i64)]| {
            pairs
                .iter()
                .map(|&(x, y)| Point::new(x, y))
                .collect::<Vec<_>>()
        };
        assert!(valid_outline(&p(&[
            (0, 0),
            (4, 0),
            (4, 2),
            (2, 2),
            (2, 4),
            (0, 4)
        ])));
        for invalid in [
            &[(0, 0), (4, 4), (4, 0), (0, 4)][..],
            &[(0, 0), (4, 0), (2, 0), (2, 2)],
            &[(0, 0), (2, 2), (4, 4)],
            &[(0, 0), (1, 0), (1, 0), (0, 2)],
        ] {
            assert!(!valid_outline(&p(invalid)));
        }
    }
}

/// Classify the complete path, including spans between vertices. Touches are
/// ambiguous (e.g. a trace straddling a cut) and fail closed.
fn contained(path: &[Point], closed: bool, width: i64, polygon: &[P]) -> Result<bool, EngineError> {
    let invalid = EngineError::InvalidGeometry;
    let first = *path.first().ok_or(invalid)?;
    let inside = geometry::inside_polygon(first.into(), polygon);
    for (&a, &b) in path
        .iter()
        .zip(path.iter().cycle().skip(1))
        .take(if closed {
            path.len()
        } else {
            path.len().saturating_sub(1).max(1)
        })
    {
        if geometry::board_distance(
            Shape::Capsule(a.into(), b.into(), width as f64 / 2.),
            polygon,
        )
        .1 <= 0.
        {
            return Err(EngineError::Signal(
                "Object touches or crosses the board perimeter".into(),
            ));
        }
    }
    if closed
        && !inside
        && geometry::inside_polygon(
            polygon[0],
            &path.iter().copied().map(P::from).collect::<Vec<_>>(),
        )
    {
        return Err(EngineError::InvalidGeometry);
    }
    Ok(inside)
}

use crate::commands::EngineError;
pub(crate) fn translate_board(
    state: &mut ProjectState,
    offset: Point,
) -> Result<Vec<eda_model::Id>, EngineError> {
    // Work on a copy until room membership and all additions have succeeded.
    let mut pcb = state.pcb.clone();
    let polygon: Vec<_> = pcb.board.outline.iter().copied().map(P::from).collect();
    if polygon.len() < 3 {
        return Err(EngineError::InvalidGeometry);
    }
    let translate = |p: &mut Point| -> Result<(), EngineError> {
        *p = Point::new(
            p.x.checked_add(offset.x)
                .ok_or(EngineError::InvalidGeometry)?,
            p.y.checked_add(offset.y)
                .ok_or(EngineError::InvalidGeometry)?,
        );
        Ok(())
    };
    pcb.board.outline.iter_mut().try_for_each(translate)?;
    let target: Vec<_> = pcb.board.outline.iter().copied().map(P::from).collect();
    let member = |path: &[Point], closed, width| -> Result<bool, EngineError> {
        let yes = contained(path, closed, width, &polygon)?;
        if !yes && contained(path, closed, width, &target)? {
            return Err(EngineError::Signal(
                "Move would enclose staged objects".into(),
            ));
        }
        Ok(yes)
    };
    let mut changed = vec![pcb.board.id];
    let mut parts = std::collections::HashMap::new();
    for c in &mut pcb.components {
        let fp = state
            .footprints
            .footprints
            .iter()
            .find(|fp| fp.id == c.footprint_id)
            .ok_or(EngineError::UnknownId)?;
        let boundary: Vec<_> = geometry::placed_body(c, geometry::footprint_bounds(fp))
            .outline(1)
            .into_iter()
            .map(|p| Point::new(p.x.round() as i64, p.y.round() as i64))
            .collect();
        let yes = member(&boundary, true, 0)?;
        parts.insert(c.id, yes);
        if yes {
            translate(&mut c.position)?;
            changed.push(c.id);
        }
    }
    let mut rooms = std::collections::HashMap::new();
    for room in &mut pcb.board.placement.rooms {
        let yes = member(&room.outline, true, 0)?;
        if room.members.iter().any(|id| parts.get(id) != Some(&yes)) {
            return Err(EngineError::Signal(format!(
                "Room {} and members would separate",
                room.name
            )));
        }
        rooms.insert(room.name.clone(), yes);
        if yes {
            room.outline.iter_mut().try_for_each(translate)?;
        }
    }
    for (id, pos, d) in pcb
        .vias
        .iter_mut()
        .map(|v| (v.id, &mut v.position, v.diameter))
        .chain(
            pcb.board
                .mounting_holes
                .iter_mut()
                .map(|h| (h.id, &mut h.position, h.diameter)),
        )
    {
        if member(&[*pos], false, d)? {
            translate(pos)?;
            changed.push(id);
        }
    }
    for item in &mut pcb.board.primitives {
        use eda_model::primitive::Kind;
        // Resolve dimension membership after the physical owners move.
        // Extension and text positions can be outside the board.
        if item.kind == Kind::Dimension {
            continue;
        }
        if item.copper_text() && !item.hidden_text() {
            let mut on_board = None;
            for pen in crate::legend::marks(item) {
                let stroke = Shape::Capsule(pen.from, pen.to, pen.width / 2.);
                let (inside, gap) = geometry::board_distance(stroke, &polygon);
                if gap <= 0. || on_board.is_some_and(|b| b != inside) {
                    return Err(EngineError::Signal(
                        "Copper text crosses the board perimeter".into(),
                    ));
                }
                let (enclosed, remaining) = geometry::board_distance(stroke, &target);
                if !inside && (enclosed || remaining <= 0.) {
                    return Err(EngineError::Signal(
                        "Move would enclose staged copper lettering".into(),
                    ));
                }
                on_board = Some(inside);
            }
            if on_board == Some(true) {
                if item.locked && offset != Point::default() {
                    return Err(crate::copper_lock::LOCKED);
                }
                translate(&mut item.points[0])?;
                changed.push(item.id);
            }
            continue;
        }
        let (path, closed, width) =
            if matches!(item.kind, Kind::Via | Kind::Pad | Kind::Mask | Kind::Paste) {
                let p = item.points[0];
                let (w, h) = (item.dimensions().0 / 2, item.dimensions().1 / 2);
                (
                    eda_model::pcb::FixedCopper::rectangle(
                        Point::new(p.x - w, p.y - h),
                        Point::new(p.x + w, p.y + h),
                    ),
                    true,
                    0,
                )
            } else {
                (
                    item.path(),
                    item.cut() || item.points.len() > 2 && !item.arc(),
                    if item.cut() { 0 } else { item.width },
                )
            };
        if member(&path, closed, width)? {
            if item.locked && offset != Point::default() {
                return Err(crate::copper_lock::LOCKED);
            }
            item.points.iter_mut().try_for_each(translate)?;
            if let Some(q) = &mut item.text_position {
                translate(q)?;
            }
            changed.push(item.id);
        }
    }
    for (id, points, closed, width) in pcb
        .tracks
        .iter_mut()
        .map(|t| (t.id, &mut t.vertices, false, t.width))
        .chain(
            pcb.board
                .fixed_copper
                .iter_mut()
                .map(|f| (f.id, &mut f.vertices, true, 0)),
        )
        .chain(
            pcb.board
                .legend
                .iter_mut()
                .map(|l| (l.id, &mut l.vertices, false, l.width)),
        )
    {
        if member(points, closed, width)? {
            points.iter_mut().try_for_each(translate)?;
            changed.push(id);
        }
    }
    for fill in &mut pcb.board.graphics {
        let mut yes = None;
        for t in &fill.triangles {
            let this = member(t, true, 0)?;
            if yes.replace(this).is_some_and(|old| old != this) {
                return Err(EngineError::InvalidGeometry);
            }
        }
        if yes == Some(true) {
            fill.triangles
                .iter_mut()
                .flatten()
                .try_for_each(translate)?;
            changed.push(fill.id);
        }
    }
    for z in &mut pcb.board.pours.polygons {
        let yes = member(&z.outline, true, 0)?;
        for ring in &z.voids {
            if member(ring, true, 0)? != yes {
                return Err(EngineError::InvalidGeometry);
            }
        }
        if yes {
            z.outline
                .iter_mut()
                .chain(z.voids.iter_mut().flatten())
                .try_for_each(translate)?;
            changed.push(z.id);
        }
    }
    let mut moved = changed
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    // Check all plotted land diameters, including the wider annuli on
    // individual foils. The pad belongs to its footprint even when its
    // center is outside the package body used in the first pass.
    let owners = pcb
        .pads
        .iter()
        .map(|p| (p.id, p.component_id))
        .collect::<std::collections::HashMap<_, _>>();
    for item in pcb
        .board
        .primitives
        .iter_mut()
        .filter(|o| o.kind == eda_model::primitive::Kind::Dimension)
    {
        let follows = if item.references == [None; 2] {
            member(&item.points[..item.points.len().min(2)], false, 0)?
        } else {
            item.references.iter().flatten().all(|r| {
                r.owner == pcb.id || moved.contains(owners.get(&r.owner).unwrap_or(&r.owner))
            })
        };
        if follows {
            if item.locked && offset != Point::default() {
                return Err(crate::copper_lock::LOCKED);
            }
            item.points
                .iter_mut()
                .chain(item.text_position.iter_mut())
                .try_for_each(translate)?;
            moved.insert(item.id);
            changed.push(item.id)
        }
    }
    for land in geometry::lands(state) {
        let owner = owners.get(&land.object_id).unwrap_or(&land.object_id);
        let inside = moved.contains(owner);
        let (enclosed, gap) = geometry::board_distance(land.shape, &polygon);
        if gap <= 0.
            || inside != enclosed
            || !inside
                && (geometry::board_distance(land.shape, &target).1 <= 0.
                    || geometry::inside_polygon(land.shape.center().into(), &target))
        {
            return Err(EngineError::Signal(
                "A pad or via land crosses the board boundary or would separate from its owner"
                    .into(),
            ));
        }
    }
    for group in pcb.board.placement.groups.values() {
        let mut flags = group.members.iter().map(|id| moved.contains(id)).chain(
            group
                .rooms
                .iter()
                .filter_map(|name| rooms.get(name).copied()),
        );
        if let Some(first) = flags.next()
            && flags.any(|v| v != first)
        {
            return Err(EngineError::Signal(format!(
                "Move would split group {}",
                group.name
            )));
        }
    }
    state.pcb = pcb;
    Ok(changed)
}

#[test]
fn board_move_tests_full_span() {
    let poly = [
        (0, 0),
        (10, 0),
        (10, 10),
        (6, 10),
        (6, 5),
        (4, 5),
        (4, 10),
        (0, 10),
    ]
    .map(|(x, y)| P::from(Point::new(x, y)));
    assert!(contained(&[Point::new(2, 8), Point::new(8, 8)], false, 1, &poly).is_err());
    assert!(contained(&[Point::new(2, 2), Point::new(8, 2)], false, 1, &poly).unwrap());
    assert!(!contained(&[Point::new(2, 12)], false, 1, &poly).unwrap());
}
use crate::geometry::{self, P, Shape};
use eda_model::{ProjectState, pcb::Board};

/// A zero unsigned separation can be either a valid tangent or copper crossing
/// the profile. Only a contained object has a meaningful clearance.
pub(crate) enum Edge {
    Inside(f64, Shape),
    Outside,
    Crossing,
}

impl Edge {
    pub(crate) fn clears(&self, minimum: i64) -> bool {
        self.clears_with(minimum, geometry::Gap::Native)
    }
    pub(crate) fn clears_with(&self, minimum: i64, precision: geometry::Gap) -> bool {
        matches!(self, Self::Inside(gap, _) if !precision.below(*gap,minimum))
    }
}

pub(crate) fn edge(s: &ProjectState, outline: &[P], shape: Shape) -> Edge {
    let center = match shape {
        Shape::Circle(p, _) => p,
        Shape::Capsule(a, b, _)
        | Shape::Rect(a, b)
        | Shape::Oriented(a, b, ..)
        | Shape::RoundedRect(a, b, _) => P {
            x: (a.x + b.x) / 2.,
            y: (a.y + b.y) / 2.,
        },
    };
    let mut closest = Edge::Outside;
    let mut best = f64::INFINITY;
    let mut inspect = |ring: &[P], cut: bool| {
        let outside = geometry::inside_polygon(center, ring) == cut;
        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let boundary = Shape::Capsule(a, b, 0.);
            let d = geometry::separation(shape, boundary);
            if d == 0. && geometry::penetrates(shape, a, b) {
                return Some(Edge::Crossing);
            }
            if d < best {
                best = d;
                closest = Edge::Inside(d, boundary);
            }
        }
        outside.then_some(Edge::Outside)
    };
    if let Some(result) = inspect(outline, false) {
        return result;
    }
    for cut in s.pcb.board.primitives.iter().filter(|o| o.cut()) {
        let ring = cut.path().into_iter().map(P::from).collect::<Vec<_>>();
        if let Some(result) = inspect(&ring, true) {
            return result;
        }
    }
    closest
}

/// Unlike a stroked track, a filled contour has zero-width edges. A shared
/// boundary is legal at zero clearance. Only positive area beyond it crosses.
pub(crate) fn area_edge(s: &ProjectState, outline: &[P], poly: &[P]) -> (Edge, Point) {
    use i_overlay::{
        core::{fill_rule::FillRule, overlay_rule::OverlayRule},
        float::single::SingleFloatOverlay,
    };
    let cuts: Vec<Vec<P>> = s
        .pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.cut())
        .map(|o| o.path().into_iter().map(P::from).collect())
        .collect();
    let rings = std::iter::once(outline).chain(cuts.iter().map(Vec::as_slice));
    let edges = |p: &[P]| {
        p.iter()
            .zip(p.iter().cycle().skip(1))
            .map(|(&a, &b)| Shape::Capsule(a, b, 0.))
            .collect::<Vec<_>>()
    };
    let contours = edges(poly);
    let mut best = f64::INFINITY;
    let mut closest = (Edge::Outside, contours[0].center());
    for ring in rings.clone() {
        for boundary in edges(ring) {
            for &segment in &contours {
                let d = geometry::separation(segment, boundary);
                if d < best {
                    best = d;
                    closest = (
                        Edge::Inside(d, boundary),
                        geometry::gap_position(segment, boundary),
                    );
                }
            }
        }
    }
    if best > 0. {
        if !geometry::inside_polygon(poly[0], outline)
            || cuts
                .iter()
                .any(|cut| geometry::inside_polygon(poly[0], cut))
        {
            return (Edge::Outside, contours[0].center());
        }
        if let Some(p) = rings
            .filter_map(|ring| ring.first())
            .find(|&&p| geometry::inside_polygon(p, poly))
        {
            return (Edge::Crossing, Shape::Circle(*p, 0.).center());
        }
        return closest;
    }
    let xy = |ring: &[P]| ring.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>();
    let area = xy(poly);
    let board = rings.map(xy).collect::<Vec<_>>();
    if !area
        .overlay(&board, OverlayRule::Difference, FillRule::EvenOdd)
        .is_empty()
    {
        closest.0 = if area
            .overlay(&board, OverlayRule::Intersect, FillRule::EvenOdd)
            .is_empty()
        {
            Edge::Outside
        } else {
            Edge::Crossing
        };
    }
    closest
}

pub(crate) fn cut_gap(s: &ProjectState, shape: Shape) -> f64 {
    s.pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.cut())
        .map(|o| {
            let ring = o.path().into_iter().map(P::from).collect::<Vec<_>>();
            crate::fixed_copper::gap(&ring, shape)
        })
        .fold(f64::INFINITY, f64::min)
}
pub(crate) fn valid_cuts(board: &Board) -> bool {
    board.valid_profiles()
}

/// Replace a right-angle vertex with a tangent quarter circle. Existing outline
/// editors and manufacturing consumers retain the sampled boundary.
pub fn round_corner(points: &[Point], i: usize, target: Point) -> Option<Vec<Point>> {
    let b = *points.get(i)?;
    let a = points[(i + points.len() - 1) % points.len()];
    let c = points[(i + 1) % points.len()];
    let delta = |p: Point| (p.x - b.x, p.y - b.y);
    let (ax, ay) = delta(a);
    let (cx, cy) = delta(c);
    if !(ax == 0 && cy == 0 || ay == 0 && cx == 0) {
        return None;
    }
    let (x, y) = delta(target);
    let r = x.abs().max(y.abs());
    if r == 0 || r >= ax.abs().max(ay.abs()).min(cx.abs().max(cy.abs())) {
        return None;
    }
    let (u, v) = (ax.signum() * r, ay.signum() * r);
    let (w, z) = (cx.signum() * r, cy.signum() * r);
    let start = Point::new(b.x + u, b.y + v);
    let arc = eda_model::primitive::Primitive {
        kind: eda_model::primitive::Kind::Arc,
        points: vec![
            Point::new(b.x + u + w, b.y + v + z),
            start,
            start,
            Point::new(b.x + w, b.y + z),
        ],
        clockwise: (w as i128) * (v as i128) < (z as i128) * (u as i128),
        ..Default::default()
    };
    let mut out = points.to_vec();
    out.splice(i..=i, arc.path());
    valid_outline(&out).then_some(out)
}

/// Recover only a run that reproduces the exact native samples. This also
/// works after reopening a legacy outline without a separate arc record.
pub fn revise_corner(points: &[Point], i: usize, target: Point) -> Option<Vec<Point>> {
    let n = points.len();
    if n < 3 || i >= n {
        return None;
    }
    let axial = |a: Point, b: Point| a.x == b.x || a.y == b.y;
    let mut first = i;
    while first > 0 && !axial(points[first - 1], points[first]) {
        first -= 1
    }
    let mut last = i;
    while last + 1 < n && !axial(points[last], points[last + 1]) {
        last += 1
    }
    if first == last {
        return round_corner(points, i, target);
    }
    let a = points[first];
    let b = points[last];
    let prev = points[(first + n - 1) % n];
    let corner = if prev.x == a.x {
        Point::new(a.x, b.y)
    } else {
        Point::new(b.x, a.y)
    };
    let mut base = points.to_vec();
    base.splice(first..=last, [corner]);
    if base.len() < 3 || round_corner(&base, first, a)? != points {
        return None;
    }
    round_corner(&base, first, target)
}
