use super::*;
use board::Board;
pub(super) fn placement(b: Board, o: &Object) -> (XY, f64) {
    let [w, h] = o.size;
    let [a, c] = b.size;
    let z = o.scale.unwrap_or_else(|| {
        (w / (a + 4.)).min(h / (c + 4.)) * if o.kind == Kind::Detail { 2. } else { 1. }
    });
    let offset = if o.kind == Kind::Detail {
        let mut offset = o.offset(b);
        if o.bottom && o.view.is_some() {
            offset[0] *= -1.;
        }
        offset
    } else {
        [0., 0.]
    };
    (
        [
            o.at[0] + (w - a * z) / 2. - offset[0] * z,
            o.at[1] + (h - c * z) / 2. - offset[1] * z,
        ],
        z,
    )
}
pub(super) fn draw(
    p: &mut Page,
    s: &ProjectState,
    o: &Object,
    frames: &mut pdf::Frames,
    editor: bool,
) -> Result<()> {
    let b = Board::new(s, o.bottom)?;
    let [x, y] = o.at;
    let [w, h] = o.size;
    let (origin, z) = placement(b, o);
    // Detail frames are intentionally visible crops. Other planar frames
    // only control scale and centering, so expose the visible board extent.
    if o.kind.planar() && o.kind != Kind::Detail {
        let inset = [
            ((w - b.size[0] * z) * 0.5).max(0.),
            ((h - b.size[1] * z) * 0.5).max(0.),
        ];
        p.board_extents
            .insert(o.id, [inset, [w - inset[0], h - inset[1]]]);
    }
    if o.kind == Kind::Isometric {
        return iso(p, s, o);
    }
    if o.kind == Kind::Section {
        if !crate::artwork::placed(s).slots.is_empty() {
            p.warnings.push(
                "Section views cannot represent slots. Remove the section or use a drill view."
                    .into(),
            );
        }
        return section(p, s, o);
    }
    if o.kind != Kind::Detail && (b.size[0] * z > w + 0.001 || b.size[1] * z > h + 0.001) {
        p.warnings.push(format!("{:?} scale clips board", o.kind));
    }
    let _ = write!(
        p.svg,
        r#"<svg x="{x}" y="{y}" width="{w}" height="{h}" overflow="hidden">"#
    );
    let content = p.svg.len();
    p.group([origin[0] - x, origin[1] - y], z);
    let mut bodies = Default::default();
    let layers = match o.kind {
        Kind::Assembly => {
            p.group(b.origin.map(|v| -v), 1.);
            p.svg
                .push_str(&crate::assembly_drawing::fragment(s, o.bottom, &mut bodies));
            p.end();
            vec![]
        }
        Kind::Fabrication | Kind::Detail => {
            if o.film == Film::All {
                p.warnings.push(
                    "All is a template preview. Choose a concrete Layer before publishing.".into(),
                );
            }
            if matches!(o.resolved_film(), Film::Copper(_)) && o.foil() & s.pcb.board.mask() == 0 {
                p.warnings.push(o.film_name(s));
                p.text([1., 4.], "Missing layer", 3., RED);
                vec![]
            } else {
                vec![o.resolved_film().plot(), "board_outline".into()]
            }
        }
        _ => vec!["board_outline".into()],
    };
    if !layers.is_empty() {
        let mask = match o.kind {
            Kind::Profile => None,
            Kind::Drill => Some(u64::MAX),
            _ => (o.foil() != 0).then_some(o.foil()),
        };
        b.draw(p, s, &layers, mask)?;
    }
    if o.kind == Kind::Drill {
        for (index, group) in drills::groups(s)?.iter().enumerate() {
            for &(at, _) in &group.hits {
                let [x, y] = b.point(at);
                let t = 0.7 / z;
                p.line([x - t, y], [x + t, y], INK, 0.15 / z);
                p.line([x, y - t], [x, y + t], INK, 0.15 / z);
                p.text([x + t, y - t], &(index + 1).to_string(), 1.7 / z, INK);
            }
        }
    }
    p.end();
    // Check the actual geometry before applying the nested SVG crop. A drill
    // label or a component can extend beyond the board outline.
    if o.kind != Kind::Detail {
        frames.add(
            &p.svg[content..],
            [0., 0.],
            o.size,
            format!("{:?} view", o.kind),
        );
    }
    p.svg.push_str("</svg>");
    if o.kind == Kind::Assembly {
        captions::draw(p, s, o, bodies, frames, editor)?;
    }
    if o.kind == Kind::Detail {
        p.rect(o.at, o.size, INK, "none");
    }
    Ok(())
}
fn iso(p: &mut Page, s: &ProjectState, o: &Object) -> Result<()> {
    use crate::mechanical::{Layer, Scene};
    let scene = Scene::build(s, s.output_job.variant_id)?;
    let mut triangles = vec![];
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    let sign = if o.bottom { -1. } else { 1. };
    for surf in &scene.surfaces {
        let paint = match surf.layer {
            Layer::Body => "#788ba0",
            Layer::Silk => "#e7edde",
            Layer::Board => "#746442",
            Layer::Copper => "#db9d45",
            Layer::Mask => "#227053",
        };
        for tri in &surf.triangles {
            let mut depth = 0.;
            let pts = tri.map(|[x, y, z]| {
                let y = y * sign;
                let z = z * sign;
                depth += -x - y + z;
                let pt = [
                    (x - y) * std::f64::consts::FRAC_1_SQRT_2,
                    (-x - y - 2. * z) / 6f64.sqrt(),
                ];
                for k in 0..2 {
                    lo[k] = lo[k].min(pt[k]);
                    hi[k] = hi[k].max(pt[k]);
                }
                pt
            });
            triangles.push((depth, pts, paint));
        }
    }
    ensure!(!triangles.is_empty(), "No visible board geometry");
    triangles.sort_by(|a, b| a.0.total_cmp(&b.0));
    let z = (o.size[0] / (hi[0] - lo[0])).min(o.size[1] / (hi[1] - lo[1] + 6.));
    for (_, points, color) in triangles {
        p.path(
            &points.map(|[x, y]| [o.at[0] + (x - lo[0]) * z, o.at[1] + (y - lo[1]) * z]),
            color,
            0.035,
            color,
        );
    }
    if scene.missing() > 0 {
        p.text(
            [o.at[0], o.at[1] + o.size[1]],
            &format!("{} missing models", scene.missing()),
            2.5,
            RED,
        );
    }
    Ok(())
}
fn section(p: &mut Page, s: &ProjectState, o: &Object) -> Result<()> {
    // Horizontal section of the actual outline and through bores. Vertical exaggeration is deliberate.
    let b = Board::new(s, false)?;
    let vertical = o.projection.vertical;
    let j = usize::from(!vertical);
    let cut = b.size[j] / 2. + o.offset(b)[j];
    let span = b.size[1 - j];
    let project = |p| {
        let mut pt = b.point(p);
        if vertical {
            pt.swap(0, 1);
        }
        if o.projection.reverse ^ (o.bottom && !vertical) {
            pt[0] = span - pt[0];
        }
        pt
    };
    let [x, y] = o.at;
    let [w, h] = o.size;
    let z = w / span;
    let stack = s.pcb.board.stackup();
    let thickness = stack
        .iter()
        .map(|l| l.copper_um as f64 + l.dielectric_um as f64)
        .sum::<f64>();
    ensure!(thickness > 0., "Missing board stack");
    let mut hits = vec![];
    let mut intersect = |points: &[Point]| {
        for (a, d) in points.iter().zip(points.iter().cycle().skip(1)) {
            let [x1, y1] = project((*a).into());
            let [x2, y2] = project((*d).into());
            if (y1 > cut) != (y2 > cut) {
                hits.push(x1 + (x2 - x1) * (cut - y1) / (y2 - y1));
            }
        }
    };
    intersect(&s.pcb.board.outline);
    for prim in s.pcb.board.primitives.iter().filter(|p| p.cut()) {
        intersect(&prim.path());
    }
    hits.sort_by(f64::total_cmp);
    ensure!(!hits.is_empty(), "Section misses board");
    let height = (h - 7.).max(1.);
    for part in hits.as_chunks::<2>().0 {
        let mut v = y;
        for layer in &stack {
            for (d, color) in [
                (layer.copper_um, "#c58044"),
                (layer.dielectric_um, "#e3e8c2"),
            ] {
                let t = d as f64 * height / thickness;
                if t > 0. {
                    p.rect(
                        [x + part[0] * z, v],
                        [(part[1] - part[0]) * z, t],
                        "none",
                        color,
                    );
                    v += t;
                }
            }
        }
    }
    for (name, tools) in crate::export::board_drills(s)? {
        if name != "plated" && name != "nonplated" {
            continue;
        }
        for (d, pts) in tools {
            for pt in pts {
                let [cx, cy] = project(pt);
                let t = (d as f64 / 2000.).powi(2) - (cut - cy).powi(2);
                if t > 0. {
                    let r = t.sqrt();
                    p.rect([x + (cx - r) * z, y], [2. * r * z, height], "none", "white");
                }
            }
        }
    }
    p.text(
        [x, y + h],
        &format!(
            "{} = {cut:.2} · stack {:.3} mm · through holes only",
            if vertical { "X" } else { "Y" },
            thickness / 1000.
        ),
        2.4,
        INK,
    );
    Ok(())
}
