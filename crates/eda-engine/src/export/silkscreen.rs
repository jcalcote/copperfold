//! Clip the ink, including the aperture radius, at plot time only.
use super::{Cam, ExportError, Item, P, Shape};
use crate::geometry::board_distance;
use eda_model::Point;
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::single::SingleFloatOverlay,
    mesh::float::{
        outline::offset::OutlineOffset,
        stroke::offset::StrokeOffset,
        style::{LineCap, OutlineStyle, StrokeStyle},
    },
};

#[cfg(test)]
const UM: f64 = 50_000. / 127.;
type XY = [f64; 2];

fn point([x, y]: XY) -> P {
    P { x, y }
}

pub(super) fn clip(
    cam: Cam,
    items: Vec<Item>,
    outline: &[Point],
) -> Result<Vec<Item>, ExportError> {
    let plotted = |p| cam.point(p).map(|q| [q.x as f64, q.y as f64]);
    let [ox, oy] = cam.settings().origin_nm;
    // Work in the same integer steps as the perimeter Gerber. A diagonal
    // intersection can round outward by up to sqrt(0.5) steps in the final plot.
    let board = outline
        .iter()
        .map(|&p| plotted(p.into()))
        .collect::<Result<Vec<_>, _>>()?;
    let edges: Vec<_> = board.iter().copied().map(point).collect();
    let orthogonal = board
        .iter()
        .zip(board.iter().cycle().skip(1))
        .all(|(a, b)| a[0] == b[0] || a[1] == b[1]);
    let boundary = if orthogonal {
        vec![vec![board]]
    } else {
        let normalized = board.overlay(&board, OverlayRule::Union, FillRule::NonZero);
        normalized.outline(&OutlineStyle::new(-1.))
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let ink = match &item {
            Item::Draw { from, width, .. }
            | Item::Flash {
                at: from, width, ..
            } => {
                let a = plotted(*from)?;
                let b = if let Item::Draw { to, .. } = &item {
                    plotted(*to)?
                } else {
                    a
                };
                let diameter = cam.size(*width)? as f64;
                if board_distance(Shape::Capsule(point(a), point(b), diameter / 2.), &edges).0 {
                    out.push(item);
                    continue;
                }
                if a == b {
                    let disk = (0..64)
                        .map(|i| {
                            let (y, x) = (i as f64 * std::f64::consts::TAU / 64.).sin_cos();
                            [a[0] + x * diameter / 2., a[1] + y * diameter / 2.]
                        })
                        .collect::<Vec<_>>();
                    vec![vec![disk]]
                } else {
                    let style = StrokeStyle::new(diameter)
                        .start_cap(LineCap::Round(0.1))
                        .end_cap(LineCap::Round(0.1));
                    [a, b].stroke(style, false)
                }
            }
            Item::Region(path) => vec![vec![
                path.iter()
                    .copied()
                    .map(plotted)
                    .collect::<Result<Vec<_>, _>>()?,
            ]],
            Item::Clear(_) | Item::RoundedFlash { .. } => {
                unreachable!("legend uses only positive regions, round strokes and dots")
            }
        };
        // Intersection of a single simple mark and a simple board may be
        // disconnected (a stroke crossing a notch), but has no interior holes.
        for shape in ink.overlay(&boundary, OverlayRule::Intersect, FillRule::NonZero) {
            let mut path: Vec<_> = shape[0]
                .iter()
                .map(|[x, y]| [x.round() as i64, y.round() as i64])
                .collect();
            path.dedup();
            if path.first() == path.last() {
                path.pop();
            }
            if path.len() < 3 {
                continue;
            }
            path.push(path[0]);
            if path
                .windows(2)
                .map(|p| p[0][0] * p[1][1] - p[0][1] * p[1][0])
                .sum::<i64>()
                == 0
            {
                continue;
            }
            out.push(Item::Region(
                path.into_iter()
                    .map(|[x, y]| P {
                        x: (x * cam.nm() + ox) as f64 * 50. / 127.,
                        y: (y * cam.nm() + oy) as f64 * 50. / 127.,
                    })
                    .collect(),
            ));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::to_um;
    use super::*;
    fn p(x: f64, y: f64) -> P {
        P {
            x: x * UM,
            y: y * UM,
        }
    }
    fn board() -> Vec<Point> {
        [
            (0, 0),
            (1000, 0),
            (1000, 1000),
            (600, 1000),
            (600, 300),
            (400, 300),
            (400, 1000),
            (0, 1000),
        ]
        .into_iter()
        .map(|(x, y)| {
            Point::new(
                (x as f64 * UM).round() as i64,
                (y as f64 * UM).round() as i64,
            )
        })
        .collect()
    }
    #[test]
    fn rounded_output_stays_inside_a_diagonal_edge() {
        let outline = [(0, 0), (0, 1000), (1000, 0)].map(|(x, y)| {
            Point::new(
                (x as f64 * UM).round() as i64,
                (y as f64 * UM).round() as i64,
            )
        });
        let result = clip(
            Cam::default(),
            vec![Item::Draw {
                from: p(200., 200.),
                to: p(800., 800.),
                width: 127. * UM,
            }],
            &outline,
        )
        .unwrap();
        let [Item::Region(path)] = result.as_slice() else {
            panic!()
        };
        assert!(
            path.iter()
                .all(|q| to_um(q.x).unwrap() + to_um(q.y).unwrap() <= 1000)
        );
        assert!(
            path.iter()
                .any(|q| to_um(q.x).unwrap() + to_um(q.y).unwrap() >= 997)
        );
    }

    #[test]
    fn crossing_a_notch_separates_ink_and_keeps_round_ends() {
        let mut outline = board();
        outline.reverse();
        let parts = clip(
            Cam::default(),
            vec![Item::Draw {
                from: p(100., 500.),
                to: p(900., 500.),
                width: 100. * UM,
            }],
            &outline,
        )
        .unwrap();
        assert_eq!(parts.len(), 2);
        let mut ranges = vec![];
        for item in parts {
            let Item::Region(path) = item else { panic!() };
            let xs: Vec<_> = path.iter().map(|q| to_um(q.x).unwrap()).collect();
            assert_eq!(xs.first(), xs.last());
            ranges.push((*xs.iter().min().unwrap(), *xs.iter().max().unwrap()));
        }
        ranges.sort();
        assert_eq!(ranges, [(50, 400), (600, 950)]);
    }
    #[test]
    fn clips_dots_fills_and_overhanging_width_without_changing_interior_strokes() {
        let dot = |x| Item::Flash {
            at: p(x, 100.),
            shape: "C",
            width: 100. * UM,
            height: 100. * UM,
        };
        let line = |y| Item::Draw {
            from: p(100., y),
            to: p(900., y),
            width: 100. * UM,
        };
        let parts = clip(
            Cam::default(),
            vec![
                dot(-100.),
                dot(-25.),
                line(25.),
                Item::Region(vec![
                    p(-100., 10.),
                    p(150., 10.),
                    p(150., 50.),
                    p(-100., 10.),
                ]),
                line(200.),
            ],
            &board(),
        )
        .unwrap();
        assert_eq!(parts.len(), 4);
        for item in &parts[..3] {
            let Item::Region(path) = item else { panic!() };
            assert!(path.iter().all(|q| q.x >= 0. && q.y >= 0.));
            assert!(path.iter().any(|q| q.x == 0. || q.y == 0.));
        }
        assert!(matches!(parts.last(), Some(Item::Draw { .. })));
    }
}
