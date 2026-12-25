//! Static VRML97 display meshes for KiCad model references, in KiCad's
//! deci-inch convention. No general scene execution or solid conversion.
mod parser;
mod primitives;
use super::*;
use parser::Node;

#[derive(Debug)]
struct Limit(&'static str);
impl std::fmt::Display for Limit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VRML {} exceeds import limit", self.0)
    }
}
impl std::error::Error for Limit {}
pub(super) fn excessive(e: &anyhow::Error) -> bool {
    e.is::<Limit>()
}
fn limit(ok: bool, reason: &'static str) -> Result<()> {
    if !ok {
        return Err(Limit(reason).into());
    }
    Ok(())
}

fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn cross([a, b, c]: V, [d, e, f]: V) -> V {
    [b * f - c * e, c * d - a * f, a * e - b * d]
}
fn dot(a: V, b: V) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn rotate(v: V, r: &[f64], sign: f64) -> Result<V> {
    let &[x, y, z, angle] = r else { return Ok(v) };
    let axis = [x, y, z];
    let n = dot(axis, axis).sqrt();
    ensure!(n.is_finite() && n > 0., "Invalid VRML rotation axis");
    let u = axis.map(|x| x / n);
    let (s, c) = (angle * sign).sin_cos();
    let w = cross(u, v);
    let d = dot(u, v) * (1. - c);
    Ok(std::array::from_fn(|i| v[i] * c + w[i] * s + u[i] * d))
}
#[derive(Clone, Copy)]
struct Frame {
    origin: V,
    basis: [V; 3],
}
impl Frame {
    fn vector(&self, v: V) -> V {
        std::array::from_fn(|i| (0..3).map(|j| v[j] * self.basis[j][i]).sum())
    }
    fn apply(&self, v: V) -> V {
        let w = self.vector(v);
        std::array::from_fn(|i| w[i] + self.origin[i])
    }
    fn child(&self, n: &Node) -> Result<Self> {
        let c = n.xyz("center", [0.; 3]);
        let t = n.xyz("translation", [0.; 3]);
        let s = n.xyz("scale", [1.; 3]);
        ensure!(s.iter().all(|&x| x > 0.), "Invalid VRML scale");
        let sr = n.values("scaleOrientation");
        let linear = |v| -> Result<V> {
            let q = rotate(v, sr, -1.)?;
            let p = rotate(std::array::from_fn(|i| q[i] * s[i]), sr, 1.)?;
            rotate(p, n.values("rotation"), 1.)
        };
        let offset = linear(c)?;
        let origin = self.apply(std::array::from_fn(|i| c[i] + t[i] - offset[i]));
        let mut basis = [[0.; 3]; 3];
        for (i, col) in basis.iter_mut().enumerate() {
            col[i] = 1.;
            *col = self.vector(linear(*col)?);
        }
        ensure!(
            origin
                .iter()
                .chain(basis.iter().flatten())
                .all(|x| x.is_finite() && x.abs() < 1e6),
            "Invalid VRML transform"
        );
        Ok(Self { origin, basis })
    }
}

#[derive(Default)]
struct Builder {
    model: Model,
    visits: usize,
    triangles: usize,
    vertex_color: bool,
    poles: usize,
    corners: usize,
    coalesced: bool,
}
pub(super) fn preview(bytes: &[u8]) -> Result<Model> {
    let mut scene = parser::parse(bytes)?;
    let mut builder = Builder::default();
    let frame = Frame {
        origin: [0.; 3],
        basis: [[2.54, 0., 0.], [0., 2.54, 0.], [0., 0., 2.54]],
    };
    for &root in &scene.roots {
        builder.visit(&scene, root, frame, 1)?;
    }
    ensure!(builder.triangles > 0, "Empty VRML scene");
    if builder.vertex_color {
        scene.notes.insert("vertex colors ignored");
    }
    if builder.coalesced {
        scene.notes.insert("coincident polygon corners combined");
    }
    builder.model.notes = scene.notes.into_iter().map(str::to_string).collect();
    if builder.poles > 0 {
        builder
            .model
            .notes
            .push(format!("{} zero-area pole rings omitted", builder.poles));
    }
    Ok(builder.model)
}

impl Builder {
    fn visit(
        &mut self,
        scene: &parser::Scene,
        id: usize,
        frame: Frame,
        depth: usize,
    ) -> Result<()> {
        self.visits += 1;
        limit(
            self.visits <= 65_536 && depth <= 48,
            "expanded nodes or depth",
        )?;
        let node = &scene.nodes[id];
        match node.kind {
            "WorldInfo" => {}
            "Group" | "Transform" => {
                let frame = if node.kind == "Transform" {
                    frame.child(node)?
                } else {
                    frame
                };
                for &id in &node.children {
                    self.visit(scene, id, frame, depth + 1)?;
                }
            }
            "Shape" => {
                let material = node
                    .refs
                    .get("appearance")
                    .and_then(|&a| scene.nodes[a].refs.get("material"))
                    .map(|&i| &scene.nodes[i]);
                let rgb = material.map_or([0.8; 3], |m| m.xyz("diffuseColor", [0.8; 3]));
                let opacity = material.map_or(1., |m| 1. - m.num("transparency", 0.));
                let id = node.refs.get("geometry").context("Missing VRML geometry")?;
                let g = &scene.nodes[*id];
                let before = self.triangles;
                if g.kind == "IndexedFaceSet" {
                    self.indexed(scene, g, frame, rgb, opacity)?;
                } else {
                    for tri in primitives::triangles(g)? {
                        self.add(tri, frame, rgb, opacity)?;
                        self.model.surface_faces += 1;
                    }
                }
                ensure!(self.triangles > before, "Empty VRML geometry");
            }
            kind => anyhow::bail!("Invalid VRML child {kind}"),
        }
        Ok(())
    }

    fn add(&mut self, tri: Tri, frame: Frame, rgb: V, opacity: f64) -> Result<()> {
        self.triangles += 1;
        limit(self.triangles <= 200_000, "triangle count")?;
        let tri = tri.map(|v| frame.apply(v));
        ensure!(
            tri.iter().flatten().all(|x| x.is_finite() && x.abs() < 1e6),
            "Invalid VRML coordinate"
        );
        let [a, b, c] = tri;
        let normal = cross(sub(b, a), sub(c, a));
        ensure!(dot(normal, normal) > 0., "Degenerate VRML triangle");
        let style = (rgb.map(|v| (255. * v).round() as u8), opacity);
        if self.model.styles.last() != Some(&style) {
            limit(self.model.styles.len() < 8192, "material groups")?;
            self.model.styles.push(style);
            self.model.sheets.push(Vec::new());
        }
        self.model.sheets.last_mut().unwrap().push(tri);
        Ok(())
    }

    fn indexed(
        &mut self,
        scene: &parser::Scene,
        g: &Node,
        frame: Frame,
        base: V,
        opacity: f64,
    ) -> Result<()> {
        let xyz =
            scene.nodes[*g.refs.get("coord").context("Missing VRML coordinates")?].values("point");
        let colors = g
            .refs
            .get("color")
            .map(|&id| scene.nodes[id].values("color"));
        ensure!(
            xyz.len().is_multiple_of(3) && colors.is_none_or(|v| v.len().is_multiple_of(3)),
            "Incomplete VRML vector"
        );
        let vertex = g.num("colorPerVertex", 1.) != 0.;
        self.vertex_color |= vertex && colors.is_some();
        let indices = g.values("coordIndex");
        self.corners += indices.len();
        limit(self.corners <= 2_000_000, "expanded coordinate indices")?;
        let ci = g.values("colorIndex");
        let mut points = vec![];
        let mut face = 0;
        for (i, &value) in indices.iter().enumerate() {
            if value >= 0. {
                limit(points.len() < 1024, "polygon size")?;
                points.push(triple(xyz, value)?);
                if vertex && let Some(colors) = colors {
                    triple(
                        colors,
                        if ci.is_empty() {
                            value
                        } else {
                            *ci.get(i).context("Missing VRML color index")?
                        },
                    )?;
                }
            }
            if value < 0. || i + 1 == indices.len() {
                // Wings exports can repeat the pole of a surface of
                // revolution as an entire ring of roundoff-sized points.
                // Reject one- and two-point faces, including repeated indices.
                let coincident = |a: V, b: V| {
                    let d = sub(a, b);
                    let m = frame.vector(d);
                    dot(d, d) < 1e-24 && dot(m, m) < 1e-20
                };
                if points.len() >= 4 && points.iter().all(|&p| coincident(p, points[0])) {
                    let unique = points
                        .iter()
                        .map(|p| p.map(|x| if x == 0. { 0 } else { x.to_bits() }))
                        .collect::<std::collections::HashSet<_>>();
                    ensure!(unique.len() >= 4, "Degenerate VRML face");
                    self.poles += 1;
                    points.clear();
                    face += 1;
                    continue;
                }
                let before = points.len();
                points.dedup_by(|a, b| coincident(*a, *b));
                if points.len() > 1 && coincident(points[0], *points.last().unwrap()) {
                    points.pop();
                }
                self.coalesced |= before != points.len();
                ensure!(points.len() >= 3, "Incomplete VRML face");
                let rgb = if !vertex && let Some(colors) = colors {
                    triple(
                        colors,
                        if ci.is_empty() {
                            face as f64
                        } else {
                            *ci.get(face).context("Missing VRML face color index")?
                        },
                    )?
                } else {
                    base
                };
                if g.num("ccw", 1.) == 0. {
                    points.reverse();
                }
                for tri in triangulate(&points)? {
                    self.add(tri, frame, rgb, opacity)?;
                }
                self.model.surface_faces += 1;
                points.clear();
                face += 1;
            }
        }
        Ok(())
    }
}
fn triple(data: &[f64], v: f64) -> Result<V> {
    let i = v as usize * 3;
    ensure!(v >= 0. && i + 2 < data.len(), "VRML index out of range");
    Ok([data[i], data[i + 1], data[i + 2]])
}

// Earcut uses a fixed output winding. Project along the dominant normal
// component and restore the orientation of the source polygon.
fn triangulate(points: &[V]) -> Result<Vec<Tri>> {
    if let &[a, b, c] = points {
        return Ok(vec![[a, b, c]]);
    }
    if let &[a, b, c, d] = points {
        let n = cross(sub(b, a), sub(c, a));
        if dot(n, sub(d, a)).abs() > 1e-10 * dot(n, n).sqrt() {
            return Ok(vec![[a, b, c], [a, c, d]]);
        }
    }
    let mut normal = [0.; 3];
    for p in points[1..].windows(2) {
        let n = cross(sub(p[0], points[0]), sub(p[1], points[0]));
        for i in 0..3 {
            normal[i] += n[i];
        }
    }
    let axis = (0..3)
        .max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs()))
        .unwrap();
    ensure!(
        normal[axis].is_finite() && normal[axis] != 0.,
        "Degenerate VRML polygon"
    );
    let flat = points
        .iter()
        .flat_map(|p| [p[(axis + 1) % 3], p[(axis + 2) % 3]])
        .collect::<Vec<_>>();
    let ids =
        earcutr::earcut(&flat, &[], 2).map_err(|_| anyhow::anyhow!("Invalid VRML polygon"))?;
    ensure!(
        ids.len() == 3 * (points.len() - 2),
        "Incomplete VRML triangulation"
    );
    let mut triangles = Vec::new();
    let mut area = 0.;
    for t in ids.as_chunks::<3>().0 {
        let [a, b, c] = [points[t[0]], points[t[1]], points[t[2]]];
        let d = cross(sub(b, a), sub(c, a))[axis];
        area += d.abs();
        triangles.push(if d.signum() == normal[axis].signum() {
            [a, b, c]
        } else {
            [a, c, b]
        });
    }
    ensure!(
        (area - normal[axis].abs()).abs() <= area * 1e-8,
        "Invalid VRML polygon area"
    );
    Ok(triangles)
}
