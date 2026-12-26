//! Clip the ink, including the aperture radius, at plot time only.
use super::{Cam, ExportError, Item, P, Shape};
use crate::geometry::board_distance;
use eda_model::Point;
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::{
        overlay::{FloatOverlay, OverlayOptions},
        single::SingleFloatOverlay,
    },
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

// Approximate round ends with at most 1/8 plot step of chord error.
// A fixed angle loses material in proportion to the plotted line width.
fn stroke(a: XY, b: XY, diameter: f64) -> Vec<XY> {
    use std::f64::consts::{FRAC_PI_2, PI};
    let radius = diameter / 2.;
    let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
    // r * (1 - cos(pi / (2n))) <= r * pi² / (8n²).
    let count = ((PI * radius.sqrt()).ceil() as usize)
        .max(32)
        .next_multiple_of(2);
    let mut path = Vec::with_capacity(2 * (count + 1));
    for (center, start) in [(a, angle + FRAC_PI_2), (b, angle - FRAC_PI_2)] {
        for i in 0..count + usize::from(a != b) {
            let (y, x) = (start + PI * i as f64 / count as f64).sin_cos();
            path.push([center[0] + x * radius, center[1] + y * radius]);
        }
    }
    path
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
                if a != b && diameter <= 400. {
                    // Preserve legacy films where 0.1 radian caps are already
                    // within a quarter step of the nominal stroke.
                    let style = StrokeStyle::new(diameter)
                        .start_cap(LineCap::Round(0.1))
                        .end_cap(LineCap::Round(0.1));
                    [a, b].stroke(style, false)
                } else {
                    vec![vec![stroke(a, b, diameter)]]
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
                .map(|p| {
                    i128::from(p[0][0]) * i128::from(p[1][1])
                        - i128::from(p[0][1]) * i128::from(p[1][0])
                })
                .sum::<i128>()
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

/// Recover connected contours before rounding, including internal voids.
/// Clipping a mesh one triangle at a time can leave islands at T junctions.
/// Hole-bearing shapes need positive pieces so they never clear other ink.
pub(super) fn graphic(
    cam: Cam,
    fill: &eda_model::pcb::BoardGraphic,
    outline: &[Point],
) -> Result<Vec<Item>, ExportError> {
    let lost = || {
        ExportError::Layout(if cam.nm() == 1 {
            "Overlay contour collapses at metric 4:6. Inspect and repair the Overlay artwork"
        } else {
            "Overlay contour collapses at this precision. Select metric 4:6 and retry"
        })
    };
    let mesh: Vec<_> = fill
        .triangles
        .iter()
        .map(|t| {
            let mut r = t.map(|p| [p.x as f64, p.y as f64]).to_vec();
            if crate::pours::area(&r) < 0. {
                r.reverse();
            }
            r
        })
        .collect();
    let board: Vec<_> = outline.iter().map(|p| [p.x as f64, p.y as f64]).collect();
    let mut out = vec![];
    // Point contacts can join a positive island to its surrounding hole
    // in a single walk. Extract separate simple rings before grid rounding
    // so the island keeps its winding and new grid collapses still fail.
    let mut overlay = FloatOverlay::with_subj_and_clip_custom(
        &mesh,
        &board,
        OverlayOptions::ogc(),
        Default::default(),
    );
    for shape in overlay.overlay(OverlayRule::Intersect, FillRule::NonZero) {
        let mut xy = vec![];
        let mut holes = vec![];
        let mut vertices = vec![];
        for path in shape {
            let mut grid = path
                .into_iter()
                .map(|p| {
                    let q = cam.point(point(p))?;
                    let (x, y) = cam.physical(q);
                    if cam.nm() > 100
                        && fill.triangles.len() > 1
                        && (p[0] * 2.54 - x as f64).hypot(p[1] * 2.54 - y as f64) > 100.
                    {
                        return Err(lost());
                    }
                    Ok(q)
                })
                .collect::<Result<Vec<_>, _>>()?;
            grid.dedup();
            if grid.first() == grid.last() {
                grid.pop();
            }
            if !crate::board_shape::valid_outline(&grid) {
                return Err(lost());
            }
            if !vertices.is_empty() {
                holes.push(vertices.len());
            }
            for q in grid {
                xy.extend([q.x as f64, q.y as f64]);
                let (x, y) = cam.physical(q);
                vertices.push(P {
                    x: x as f64 / 2.54,
                    y: y as f64 / 2.54,
                });
            }
        }
        if holes.is_empty() {
            vertices.push(vertices[0]);
            out.push(Item::Region(vertices));
        } else {
            let indices = earcutr::earcut(&xy, &holes, 2).map_err(|_| lost())?;
            if indices.is_empty() || earcutr::deviation(&xy, &holes, 2, &indices) > 1e-8 {
                return Err(lost());
            }
            for &[a, b, c] in indices.as_chunks::<3>().0 {
                out.push(Item::Region(vec![
                    vertices[a],
                    vertices[b],
                    vertices[c],
                    vertices[a],
                ]));
            }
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
    fn overlay_island_touching_a_hole_preserves_all_ink_at_either_origin() {
        use eda_model::{
            outputs::{Grid, Registration},
            pcb::BoardGraphic,
        };
        // All source vertices lie exactly on the nanometre grid.
        let at = |x: i64, y: i64| Point::new(x * 500, y * 500);
        let outline = [at(0, 0), at(100, 0), at(100, 100), at(0, 100)];
        let mut triangles = vec![[at(20, 50), at(50, 40), at(50, 60)]];
        for (l, b, r, t) in [
            (10, 10, 90, 20),
            (10, 20, 20, 80),
            (80, 20, 90, 80),
            (10, 80, 90, 90),
        ] {
            triangles.push([at(l, b), at(r, b), at(r, t)]);
            triangles.push([at(r, t), at(l, t), at(l, b)]);
        }
        let mut fill = BoardGraphic {
            id: eda_model::Id::new_v4(),
            bottom: true,
            triangles,
            locked: false,
            material: eda_model::pcb::GraphicMaterial::Overlay,
        };
        let expected: Vec<_> = fill
            .triangles
            .iter()
            .map(|t| t.map(|p| [p.x as f64, p.y as f64]).to_vec())
            .collect();
        for origin_nm in [[0, 0], [-17_000_000, 28_000_001]] {
            let cam = Cam(Some(Registration {
                format: Grid::Mm46,
                origin_nm,
                ..Default::default()
            }));
            let plotted: Vec<_> = graphic(cam, &fill, &outline)
                .unwrap()
                .into_iter()
                .map(|item| {
                    let Item::Region(path) = item else {
                        panic!("expected positive regions")
                    };
                    path.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>()
                })
                .collect();
            assert!(
                expected
                    .overlay(&plotted, OverlayRule::Xor, FillRule::NonZero)
                    .is_empty()
            );
            let area = plotted
                .iter()
                .map(|p| crate::pours::area(p).abs())
                .sum::<f64>();
            assert!((area - (80. * 80. - 60. * 60. + 300.) * 500_f64.powi(2)).abs() < 0.001);
        }
        // This nonzero sliver really does flatten to (0,0), (3,5), (15,25) nm.
        fill.triangles = vec![[Point::new(0, 0), Point::new(1, 2), Point::new(6, 10)]];
        let cam = Cam(Some(Registration {
            format: Grid::Mm46,
            ..Default::default()
        }));
        let err = graphic(cam, &fill, &outline)
            .err()
            .expect("collapsed sliver");
        assert!(err.to_string().contains("repair the Overlay"));
    }

    #[test]
    fn large_clipped_round_marks_keep_their_radius_within_one_plot_step() {
        let outline = [(0, 0), (10000, 0), (10000, 10000), (0, 10000)].map(|(x, y)| {
            Point::new(
                (x as f64 * UM).round() as i64,
                (y as f64 * UM).round() as i64,
            )
        });
        for x in [0., 2000.] {
            let mark = Item::Draw {
                exact: false,
                from: p(0., 5000.),
                to: p(x, 5000.),
                width: 8000. * UM,
            };
            let parts = clip(Cam::default(), vec![mark], &outline).unwrap();
            let [Item::Region(path)] = parts.as_slice() else {
                panic!()
            };
            for edge in path.windows(2) {
                let mx = (edge[0].x + edge[1].x) / (2. * UM);
                let my = (edge[0].y + edge[1].y) / (2. * UM);
                if mx > x {
                    assert!(((mx - x).hypot(my - 5000.) - 4000.).abs() <= 1.);
                }
            }
        }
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
                exact: false,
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
                exact: false,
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
            function: None,
            exact: false,
            at: p(x, 100.),
            shape: "C",
            width: 100. * UM,
            height: 100. * UM,
        };
        let line = |y| Item::Draw {
            exact: false,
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
