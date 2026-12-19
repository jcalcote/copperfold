use super::*;
use board::Board;
#[derive(Debug, Serialize, Clone)]
pub struct Feature {
    pub key: String,
    pub name: String,
    pub point: XY,
    pub diameter: Option<f64>,
}
pub fn features(s: &ProjectState) -> Vec<Feature> {
    let mut out = vec![];
    let Ok(b) = Board::new(s, false) else {
        return out;
    };
    for (key, x, y) in [
        ("TL", 0., 0.),
        ("TR", b.size[0], 0.),
        ("BL", 0., b.size[1]),
        ("BR", b.size[0], b.size[1]),
    ] {
        out.push(Feature {
            key: key.into(),
            name: format!("Bounds {key}"),
            point: [x, y],
            diameter: None,
        });
    }
    let mut push = |key: String, name: String, pos: Point, diameter| {
        out.push(Feature {
            key,
            name,
            point: b.point(pos.into()),
            diameter,
        })
    };
    for h in crate::geometry::nonplated_holes(s) {
        push(
            h.id.to_string(),
            "Hole".into(),
            h.position,
            Some(h.diameter as f64 * MM),
        );
    }
    let mut names = std::collections::HashMap::new();
    for c in &s.pcb.components {
        names.insert(c.id, c.designator.as_str());
        push(c.id.to_string(), c.designator.clone(), c.position, None);
    }
    let pads: std::collections::HashMap<_, _> =
        s.pcb.pads.iter().map(|pad| (pad.id, pad)).collect();
    let mut seen = std::collections::HashSet::new();
    for land in crate::geometry::lands(s) {
        if !seen.insert(land.object_id) {
            continue;
        }
        let name = if let Some(pad) = pads.get(&land.object_id) {
            format!(
                "{}.{}",
                names.get(&pad.component_id).unwrap_or(&"?"),
                pad.number
            )
        } else if land.drill.is_some() {
            "Via".into()
        } else {
            continue;
        };
        push(
            land.object_id.to_string(),
            name,
            land.shape.center(),
            land.drill.map(|(_, r)| r * 2. * MM),
        );
    }
    out
}
impl Feature {
    pub fn on_view(&self, s: &ProjectState, view: &Object) -> Option<XY> {
        let b = Board::new(s, view.bottom).ok()?;
        let (origin, z) = views::placement(b, view);
        let [mut x, y] = self.point;
        if b.mirror {
            x = b.size[0] - x;
        }
        let q = [origin[0] + x * z, origin[1] + y * z];
        (0..2)
            .all(|i| q[i] >= view.at[i] - 0.01 && q[i] <= view.at[i] + view.size[i] + 0.01)
            .then_some(q)
    }
}
pub(super) fn draw(
    p: &mut Page,
    s: &ProjectState,
    sh: &DrawingSheet,
    o: &Object,
    features: &[Feature],
) -> Result<()> {
    use Kind::*;
    let view = sh
        .items
        .iter()
        .find(|v| Some(v.id) == o.view && v.kind.planar())
        .context("Select a planar view")?;

    let (_, z) = views::placement(Board::new(s, view.bottom)?, view);
    let get = |i: usize| -> Result<(&Feature, XY)> {
        let key = o.anchors.get(i).context("Select a feature")?;
        let f = features
            .iter()
            .find(|f| &f.key == key)
            .context("Feature removed — reattach or delete dimension")?;
        let q = f.on_view(s, view).context("Feature outside view")?;
        Ok((f, q))
    };
    let (f, a) = get(0)?;
    let [x, y] = o.at;
    ensure!(
        x >= 0. && y >= 0. && x < sh.size[0] && y < sh.size[1],
        "Annotation outside sheet"
    );
    let color = "#1c5571";
    let line = |p: &mut Page, a, b| p.line(a, b, color, 0.18);
    let mut value = match o.kind {
        Center => {
            line(p, [a[0] - 2., a[1]], [a[0] + 2., a[1]]);
            line(p, [a[0], a[1] - 2.], [a[0], a[1] + 2.]);
            return Ok(());
        }
        Leader | Balloon | Diameter | Radius => {
            line(p, a, o.at);
            p.circle(a, 0.38, color, color);
            match o.kind {
                Diameter => format!("Ø{:.3}", f.diameter.context("Choose a drilled feature")?),
                Radius => format!(
                    "R{:.3}",
                    f.diameter.context("Choose a drilled feature")? / 2.
                ),
                Balloon => {
                    let label = crate::assembly::bom_for(s, crate::assembly::job_variant(s), true)
                        .iter()
                        .position(|row| row.designators.contains(&f.name))
                        .context("Select an assembly component")?;
                    p.circle(o.at, 3., color, "white");
                    p.text(
                        [x - 0.75 * (label + 1).to_string().len() as f64, y + 1.],
                        &(label + 1).to_string(),
                        2.7,
                        color,
                    );
                    return Ok(());
                }
                _ => {
                    if o.text.is_empty() {
                        f.name.clone()
                    } else {
                        o.text.clone()
                    }
                }
            }
        }
        _ => {
            let (g, d) = get(1)?;
            let dx = g.point[0] - f.point[0];
            let dy = f.point[1] - g.point[1];
            let len = dx.hypot(dy);
            ensure!(len > 0.000001, "Coincident features");
            match o.kind {
                Angular => {
                    let (_, e) = get(2)?;
                    ensure!(a != e, "Coincident angle features");
                    let dot = (d[0] - a[0]) * (e[0] - a[0]) + (d[1] - a[1]) * (e[1] - a[1]);
                    let angle = (dot / (len * z * (e[0] - a[0]).hypot(e[1] - a[1])))
                        .clamp(-1., 1.)
                        .acos()
                        .to_degrees();
                    line(p, a, d);
                    line(p, a, e);
                    line(p, a, o.at);
                    format!("{angle:.2}°")
                }
                Ordinate => {
                    line(p, d, o.at);
                    format!("X {dx:.3}   Y {dy:.3}")
                }
                _ => {
                    let (q, r, v) = match o.kind {
                        Horizontal => ([a[0], y], [d[0], y], dx.abs()),
                        Vertical => ([x, a[1]], [x, d[1]], dy.abs()),
                        _ => {
                            let n = [(a[1] - d[1]) / (len * z), (d[0] - a[0]) / (len * z)];
                            let offset = n[0] * (x - a[0]) + n[1] * (y - a[1]);
                            let project = |pt: XY| [pt[0] + n[0] * offset, pt[1] + n[1] * offset];
                            (project(a), project(d), len)
                        }
                    };
                    ensure!(v > 0.000001, "Dimension has zero length");
                    line(p, a, q);
                    line(p, d, r);
                    line(p, q, r);
                    for [u, v] in [q, r] {
                        line(p, [u - 0.9, v + 0.9], [u + 0.9, v - 0.9]);
                    }
                    format!("{v:.3}")
                }
            }
        }
    };
    if !o.text.is_empty() && o.kind != Leader {
        value.push(' ');
        value.push_str(&o.text);
    }
    if o.kind == Vertical {
        let _ = write!(p.svg, r#"<g transform="translate({x} {y}) rotate(-90)">"#);
        p.text([-0.7 * value.len() as f64, -0.8], &value, 2.7, color);
        p.end();
    } else {
        p.text(
            [
                if matches!(o.kind, Aligned | Horizontal) {
                    x - 0.7 * value.len() as f64
                } else {
                    x
                },
                y - 0.8,
            ],
            &value,
            2.7,
            color,
        );
    }
    Ok(())
}
