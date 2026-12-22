//! Remove grid conversion slivers from a single 45-degree draft leg.
use super::{Coordinate, Point, coordinate};

// Half a micron. Never move either endpoint or approximate an intersection.
const TOLERANCE: u64 = 196;

pub(super) fn close(a: Point, b: Point) -> bool {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y)) <= TOLERANCE
}

fn direction(a: Point, b: Point) -> Option<(i128, i128)> {
    let (x, y) = (
        i128::from(b.x) - i128::from(a.x),
        i128::from(b.y) - i128::from(a.y),
    );
    (x == 0 || y == 0 || x.abs() == y.abs()).then_some((x.signum(), y.signum()))
}

fn exact_corner(run: &[Point]) -> Option<Point> {
    let mut lines = run.windows(2).filter(|s| !close(s[0], s[1]));
    let first = lines.next()?;
    let last = lines.next()?;
    if lines.next().is_some() {
        return None;
    }
    let a = run[0];
    let b = *run.last()?;
    let u = direction(first[0], first[1])?;
    let v = direction(last[0], last[1])?;
    let det = u.0 * v.1 - u.1 * v.0;
    let cross =
        (i128::from(b.x) - i128::from(a.x)) * v.1 - (i128::from(b.y) - i128::from(a.y)) * v.0;
    if det == 0 || cross % det != 0 || cross / det <= 0 {
        return None;
    }
    let point = Point::new(
        (i128::from(a.x) + u.0 * (cross / det)).try_into().ok()?,
        (i128::from(a.y) + u.1 * (cross / det)).try_into().ok()?,
    );
    (direction(point, b) == Some(v)
        && close(a, first[0])
        && close(b, last[1])
        && close(point, first[1])
        && close(point, last[0]))
    .then_some(point)
}

pub(super) fn vertices(path: &[Point]) -> Vec<Coordinate> {
    let mut points = path.to_vec();
    for size in (4..=6).rev() {
        let mut i = 0;
        while i + size <= points.len() {
            let run = &points[i..i + size];
            if run.windows(2).all(|s| direction(s[0], s[1]).is_some())
                && let Some(corner) = exact_corner(run)
            {
                points.splice(i + 1..i + size - 1, [corner]);
            } else {
                i += 1;
            }
        }
    }
    points.into_iter().map(coordinate).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vin12_grid_slivers_collapse_but_half_native_corners_and_real_jogs_survive() {
        let a = Point::new(1_181_102, 4_724_409);
        let b = Point::new(3_149_606, 4_724_409);
        let path = [
            a,
            Point::new(2_165_350, 3_740_161),
            Point::new(2_165_350, 3_740_150),
            Point::new(3_149_606, 4_724_406),
            b,
        ];
        let clean = |v: &[Point]| {
            vertices(v)
                .iter()
                .map(|p| p.to_native().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(clean(&path), [a, Point::new(2_165_354, 3_740_157), b]);
        let mut odd = path;
        odd[4].y += 1;
        assert_eq!(clean(&odd), odd);
        let jog = [
            Point::new(0, 0),
            Point::new(500, 500),
            Point::new(500, 800),
            Point::new(1000, 300),
        ];
        assert_eq!(clean(&jog), jog);
    }
}
