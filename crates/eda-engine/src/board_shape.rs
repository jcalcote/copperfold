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

pub(crate) fn translate_board(
    pcb: &mut eda_model::Pcb,
    offset: Point,
) -> Result<Vec<eda_model::Id>, crate::commands::EngineError> {
    use crate::commands::EngineError;
    let polygon: Vec<_> = pcb.board.outline.iter().copied().map(Into::into).collect();
    let inside = |p: Point| crate::geometry::inside_polygon(p.into(), &polygon);
    let translate = |p: &mut Point| -> Result<(), EngineError> {
        *p = Point::new(
            p.x.checked_add(offset.x)
                .ok_or(EngineError::InvalidGeometry)?,
            p.y.checked_add(offset.y)
                .ok_or(EngineError::InvalidGeometry)?,
        );
        Ok(())
    };
    let mut changed = vec![pcb.board.id];
    for item in &mut pcb.board.primitives {
        for p in &mut item.points {
            translate(p)?;
        }
        changed.push(item.id);
    }
    for item in &mut pcb.board.fixed_copper {
        for p in &mut item.vertices {
            translate(p)?;
        }
        changed.push(item.id);
    }
    for fill in &mut pcb.board.graphics {
        for p in fill.triangles.iter_mut().flatten() {
            translate(p)?;
        }
    }
    for line in &mut pcb.board.legend {
        for p in &mut line.vertices {
            translate(p)?;
        }
    }
    for z in &mut pcb.board.pours.polygons {
        for p in &mut z.outline {
            translate(p)?;
        }
    }
    for p in &mut pcb.board.outline {
        translate(p)?;
    }
    for (id, p) in pcb
        .components
        .iter_mut()
        .map(|c| (c.id, &mut c.position))
        .chain(pcb.vias.iter_mut().map(|v| (v.id, &mut v.position)))
        .chain(
            pcb.board
                .mounting_holes
                .iter_mut()
                .map(|h| (h.id, &mut h.position)),
        )
    {
        if inside(*p) {
            translate(p)?;
            changed.push(id);
        }
    }
    for t in &mut pcb.tracks {
        if t.vertices.iter().any(|p| inside(*p)) {
            if !t.vertices.iter().all(|p| inside(*p)) {
                return Err(EngineError::InvalidGeometry);
            }
            for p in &mut t.vertices {
                translate(p)?;
            }
            changed.push(t.id);
        }
    }
    Ok(changed)
}
