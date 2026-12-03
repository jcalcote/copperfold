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
