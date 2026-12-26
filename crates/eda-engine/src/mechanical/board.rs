use super::*;
use crate::{
    geometry::{self, Shape},
    pours,
};
use i_overlay::{
    core::{
        fill_rule::FillRule::NonZero,
        overlay_rule::OverlayRule::{Difference, Intersect},
    },
    float::single::SingleFloatOverlay,
};
type Ring = Vec<[f64; 2]>;
pub(super) type Area = Vec<Ring>;
fn outline(shape: Shape) -> Ring {
    let mut r = pours::envelope(shape, 0.);
    r.dedup();
    r
}
fn face(area: &Area, z: f64, flip: bool, output: &mut Vec<Tri>) -> Result<()> {
    let mut vertices = Vec::new();
    let mut holes = Vec::new();
    for r in area {
        if !vertices.is_empty() {
            holes.push(vertices.len())
        }
        vertices.extend(r)
    }
    let indices = earcutr::earcut(
        &vertices.iter().flatten().copied().collect::<Vec<_>>(),
        &holes,
        2,
    )?;
    for idx in indices.as_chunks::<3>().0 {
        let mut t = [0, 1, 2].map(|i| {
            let [x, y] = vertices[idx[i]];
            [x * length(1), y * length(1), z]
        });
        if flip {
            t.swap(0, 1)
        }
        output.push(t)
    }
    Ok(())
}
pub(super) fn build(s: &ProjectState, t: f64) -> Result<(Vec<Surface>, Vec<Area>)> {
    let copper = geometry::copper(s);
    let art = crate::artwork::placed(s);
    let mut holes: Area = copper
        .iter()
        .filter(|c| c.physical_layers(s) & 3 == 3)
        .filter_map(|c| c.drill.map(|(p, r)| outline(art.bore(c.object_id, p, r))))
        .collect();
    holes.extend(
        geometry::nonplated_holes(s)
            .iter()
            .map(|h| outline(Shape::Circle(h.position.into(), h.diameter as f64 / 2.))),
    );
    let path =
        |p: &[eda_model::Point]| p.iter().map(|p| [p.x as f64, p.y as f64]).collect::<Ring>();
    for o in s.pcb.board.primitives.iter().filter(|o| o.cut()) {
        let mut ring = path(&o.path());
        if pours::area(&ring) < 0. {
            ring.reverse();
        }
        holes.push(ring);
    }
    let board = path(&s.pcb.board.outline).overlay(&holes, Difference, NonZero);
    ensure!(!board.is_empty(), "Draw a board outline first");
    let mut out = Vec::new();
    let section = |bit: u64| {
        let bores: Area = copper
            .iter()
            .filter(|c| c.physical_layers(s) & 3 != 3 && c.physical_layers(s) & bit != 0)
            .filter_map(|c| c.drill.map(|(p, r)| outline(Shape::Circle(p, r))))
            .collect();
        if bores.is_empty() {
            board.clone()
        } else {
            board.overlay(&vec![bores], Difference, NonZero)
        }
    };
    let top = section(1);
    let bottom = section(2);
    for (areas, z, flip) in [(&top, 0., false), (&bottom, -t, true)] {
        let mut triangles = vec![];
        for area in areas {
            face(area, z, flip, &mut triangles)?;
        }
        out.push(Surface {
            color: None,
            occurrence: 0,
            opacity: 1.,
            layer: Layer::Board,
            owner: None,
            triangles,
        });
    }
    for area in &board {
        let mut triangles = Vec::new();

        for r in area {
            for (a, b) in r.iter().zip(r.iter().cycle().skip(1)) {
                let [a, b] = [a, b].map(|[x, y]| [x * length(1), y * length(1), 0.]);
                let [c, d] = [a, b].map(|[x, y, _]| [x, y, -t]);
                triangles.extend([[a, c, d], [a, d, b]])
            }
        }
        out.push(Surface {
            color: None,
            occurrence: 0,
            opacity: 1.,
            layer: Layer::Board,
            owner: None,
            triangles,
        });
    }
    let rules = crate::checks::constraints(s);
    for (bit, base, sign, exp) in [
        (1, 0., 1., rules.top_mask_expansion),
        (2, -t, -1., rules.bottom_mask_expansion),
    ] {
        let board = if bit == 1 { &top } else { &bottom };
        let mut paint = |layer, areas: &[Area], height| -> Result<()> {
            let mut triangles = Vec::new();
            for area in areas {
                face(area, base + sign * height, sign < 0., &mut triangles)?
            }
            out.push(Surface {
                color: None,
                occurrence: 0,
                opacity: 1.,
                layer,
                owner: None,
                triangles,
            });
            Ok(())
        };
        let mut metal: Vec<Area> = copper
            .iter()
            .filter(|c| c.layers & bit != 0)
            .map(|c| vec![outline(c.shape)])
            .collect();
        metal.extend(
            pours::fill(s)
                .iter()
                .filter(|i| i.bit == bit)
                .map(|i| i.contours.clone()),
        );
        let mut openings: Vec<Area> =
            crate::solder_mask::openings(s, &copper, bit, exp.unwrap_or_default())
                .iter()
                .map(|c| vec![outline(c.shape)])
                .collect();
        let mut silk: Vec<Area> = crate::legend::strokes(s, bit == 2)
            .iter()
            .map(|l| vec![outline(Shape::Capsule(l.from, l.to, l.width / 2.))])
            .collect();
        let stroke =
            |target: &mut Vec<Area>, points: &[eda_model::Point], filled: bool, width: i64| {
                if filled {
                    let mut r = path(points);
                    if pours::area(&r) < 0. {
                        r.reverse()
                    }
                    target.push(vec![r])
                }
                if width > 0 {
                    target.extend(points.windows(2).map(|e| {
                        vec![outline(Shape::Capsule(
                            e[0].into(),
                            e[1].into(),
                            width as f64 / 2.,
                        ))]
                    }))
                }
            };
        for fill in &s.pcb.board.graphics {
            if fill.material == eda_model::pcb::GraphicMaterial::Overlay
                && fill.bottom == (bit == 2)
            {
                for triangle in &fill.triangles {
                    stroke(&mut silk, triangle, true, 0);
                }
            }
        }
        for r in art.regions.iter().filter(|r| r.bit == bit) {
            stroke(
                if r.legend { &mut silk } else { &mut metal },
                &r.points,
                r.filled,
                r.width,
            )
        }
        for r in crate::solder_mask::process_artwork(s, bit, false, None) {
            stroke(&mut openings, &r.vertices, r.filled, r.width)
        }
        paint(
            Layer::Copper,
            &board.overlay(&metal, Intersect, NonZero),
            0.008,
        )?;
        paint(
            Layer::Mask,
            &board.overlay(&openings, Difference, NonZero),
            0.016,
        )?;
        paint(
            Layer::Silk,
            &board.overlay(&silk, Intersect, NonZero),
            0.024,
        )?;
    }
    let mut z = 0.;
    for row in &s.pcb.board.stack {
        let bit = row.layer.bit();
        if bit > 2 {
            let mut metal: Vec<Area> = copper
                .iter()
                .filter(|c| c.layers & bit != 0)
                .map(|c| vec![outline(c.shape)])
                .collect();
            metal.extend(
                pours::fill(s)
                    .iter()
                    .filter(|i| i.bit == bit)
                    .map(|i| i.contours.clone()),
            );
            let mut triangles = Vec::new();
            for area in section(bit).overlay(&metal, Intersect, NonZero) {
                face(&area, z, false, &mut triangles)?;
            }
            out.push(Surface {
                color: None,
                occurrence: 0,
                opacity: 1.,
                layer: Layer::Copper,
                owner: None,
                triangles,
            });
        }
        z -= row.copper_um.mm() + row.dielectric_um.mm();
    }
    Ok((out, board))
}
