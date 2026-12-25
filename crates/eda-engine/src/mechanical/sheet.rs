//! Only the topology and face APIs of the pinned stepmesh version are used for
//! sheets. The solid reader and exchange writer never see the adapter records.
use super::*;
use stepmesh::{
    internals::{VRef, decode_brep, decode_model, edge_polylines, tessellate_face},
    p21::{self, Value},
};

const TRIANGLE_LIMIT: usize = 200_000;
#[derive(Debug)]
pub(super) struct ShellLimit;
impl std::fmt::Display for ShellLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "STEP surface shell limit (4096)")
    }
}
impl std::error::Error for ShellLimit {}

// The solid reader treats geometric sets as construction geometry. A set
// can also carry real surfaces, so only ignore recognized points and curves.
// Validate direct members, never recursively expand nested or cyclic sets.
fn check_set(exchange: &p21::Exchange, id: u64, record: &p21::Record) -> Result<()> {
    let [Value::Str(_), Value::List(items)] = record.params.as_slice() else {
        anyhow::bail!("Unsupported STEP geometric set #{id}")
    };
    ensure!(!items.is_empty(), "Empty STEP geometric set #{id}");
    for item in items {
        let Value::Ref(member) = item else {
            anyhow::bail!("Invalid STEP geometric set #{id}")
        };
        let entity = exchange
            .entities
            .get(member)
            .context("Missing STEP geometric set member")?;
        for r in &entity.records {
            ensure!(
                matches!(
                    r.name.as_str(),
                    "CARTESIAN_POINT"
                        | "POINT_ON_CURVE"
                        | "POINT_ON_SURFACE"
                        | "LINE"
                        | "CIRCLE"
                        | "ELLIPSE"
                        | "HYPERBOLA"
                        | "PARABOLA"
                        | "POLYLINE"
                        | "COMPOSITE_CURVE"
                        | "TRIMMED_CURVE"
                        | "PCURVE"
                        | "SURFACE_CURVE"
                        | "SEAM_CURVE"
                        | "OFFSET_CURVE_2D"
                        | "OFFSET_CURVE_3D"
                        | "B_SPLINE_CURVE"
                        | "B_SPLINE_CURVE_WITH_KNOTS"
                        | "RATIONAL_B_SPLINE_CURVE"
                        | "BEZIER_CURVE"
                        | "UNIFORM_CURVE"
                        | "QUASI_UNIFORM_CURVE"
                        | "BOUNDED_CURVE"
                        | "CURVE"
                        | "GEOMETRIC_REPRESENTATION_ITEM"
                        | "REPRESENTATION_ITEM"
                ),
                "Unsupported STEP {} #{member} in geometric set #{id}. Only points and curves can be omitted.",
                r.name
            );
        }
    }
    Ok(())
}

pub(super) fn preview(bytes: &[u8]) -> Result<Option<Model>> {
    let mut exchange = p21::parse(bytes)?;
    let mut surface = None;
    let mut solid = false;
    let mut faces = 0;
    let mut shells = 0;
    for (&id, entity) in &exchange.entities {
        for record in &entity.records {
            match record.name.as_str() {
                "MANIFOLD_SOLID_BREP" | "BREP_WITH_VOIDS" | "FACETED_BREP" | "SOLID_MODEL" => {
                    solid = true
                }
                "GEOMETRIC_SET" | "GEOMETRIC_CURVE_SET" => check_set(&exchange, id, record)?,
                "SHELL_BASED_SURFACE_MODEL" => {
                    ensure!(
                        surface.replace(id).is_none() && entity.records.len() == 1,
                        "Multiple or complex STEP surface models unsupported"
                    );
                }
                "FACE_BASED_SURFACE_MODEL" | "TESSELLATED_SHELL" | "TESSELLATED_SOLID" => {
                    anyhow::bail!("Unsupported STEP representation {}", record.name)
                }
                "ADVANCED_FACE" | "FACE_SURFACE" => faces += 1,
                name if name.ends_with("_SOLID") || name.ends_with("_BREP") => solid = true,
                "CLOSED_SHELL" | "OPEN_SHELL" => shells += 1,
                _ => {}
            }
        }
    }
    let Some(id) = surface else { return Ok(None) };
    ensure!(!solid, "Mixed STEP surface and solid models unsupported");
    if faces > TRIANGLE_LIMIT {
        return Err(stepmesh::Error::TriangleLimit {
            count: faces,
            limit: TRIANGLE_LIMIT,
        }
        .into());
    }
    ensure!(
        shells > 0 && faces > 0,
        "Expected STEP surface shells with 1–200000 faces"
    );

    // Reject repeated bound and loop references before expanding the graph.
    // Edges can be shared, but a sheet never needs to duplicate an entire
    // loop across an unbounded number of faces.
    let mut bounds = std::collections::HashSet::new();
    let mut loops = std::collections::HashSet::new();
    for entity in exchange.entities.values() {
        for record in &entity.records {
            match record.name.as_str() {
                "ADVANCED_FACE" | "FACE_SURFACE" => {
                    let Some(Value::List(items)) = record.params.get(1) else {
                        anyhow::bail!("Invalid STEP face bounds")
                    };
                    ensure!(
                        items
                            .iter()
                            .all(|b| matches!(b, Value::Ref(id) if bounds.insert(id))),
                        "Repeated or invalid STEP face bound"
                    );
                }
                "FACE_BOUND" | "FACE_OUTER_BOUND" => {
                    ensure!(
                        matches!(record.params.get(1),Some(Value::Ref(id)) if loops.insert(id)),
                        "Repeated or invalid STEP surface loop"
                    );
                }
                _ => {}
            }
        }
    }

    // The generic topology decoder only exposes a shell via a B-rep
    // container. Alias the two record tags in this temporary graph to read
    // the identical face list, without closing edges or computing a volume.
    let item = &mut exchange.entities.get_mut(&id).unwrap().records[0];
    let [Value::Str(_), Value::List(items)] = item.params.as_slice() else {
        anyhow::bail!("Invalid STEP surface parameters")
    };
    ensure!(!items.is_empty(), "Missing STEP surface shell");
    if items.len() > 4096 {
        return Err(ShellLimit.into());
    }
    let ids = items
        .iter()
        .map(|v| match v {
            Value::Ref(id) => Ok(*id),
            _ => anyhow::bail!("Invalid STEP shell reference"),
        })
        .collect::<Result<Vec<_>>>()?;
    item.name = "MANIFOLD_SOLID_BREP".into();
    item.params[1] = Value::Ref(ids[0]);
    let mut seen = std::collections::HashSet::new();
    let mut unique = std::collections::HashSet::new();
    for &shell in &ids {
        if !unique.insert(shell) {
            continue;
        }
        let entity = exchange
            .entities
            .get_mut(&shell)
            .context("Missing STEP surface shell")?;
        let [record] = entity.records.as_mut_slice() else {
            anyhow::bail!("Complex STEP shell unsupported")
        };
        ensure!(
            matches!(record.name.as_str(), "OPEN_SHELL" | "CLOSED_SHELL"),
            "Unsupported STEP shell {}",
            record.name
        );
        let [Value::Str(_), Value::List(refs)] = record.params.as_slice() else {
            anyhow::bail!("Invalid STEP shell parameters")
        };
        ensure!(
            !refs.is_empty()
                && refs
                    .iter()
                    .all(|v| matches!(v,Value::Ref(i) if seen.insert(*i))),
            "Empty or duplicate STEP surface face list"
        );
        record.name = "CLOSED_SHELL".into();
    }
    ensure!(
        seen.len() == faces && unique.len() == shells,
        "Incomplete STEP surface shell list"
    );
    let model = decode_model(&exchange)?;
    let [root] = model.roots.as_slice() else {
        anyhow::bail!("Expected one STEP surface root")
    };
    let part = &model.parts[root.part];
    let [(body, units)] = part.breps.as_slice() else {
        anyhow::bail!("Expected one STEP surface item")
    };
    ensure!(
        *body == id && part.children.is_empty(),
        "STEP surface assemblies unsupported"
    );
    let mut sheets = Vec::new();
    let mut total = 0;
    let mut surface_faces = 0;
    let mut approximate_faces = 0;
    for shell in ids {
        exchange.entities.get_mut(&id).unwrap().records[0].params[1] = Value::Ref(shell);
        let topology = decode_brep(&exchange, id, *units)?;
        surface_faces += topology.shells[0].faces.len();
        let options = stepmesh::Options {
            linear_deflection: if shells > 1 { 0.04 } else { 0.01 },
            angular_deflection: if shells > 1 { 0.5 } else { 0.2 },
            max_triangles: Some(TRIANGLE_LIMIT),
        };
        let edges = edge_polylines(&topology, &options)?;
        let mut sheet = Vec::new();
        for face in &topology.shells[0].faces {
            let mesh = match tessellate_face(face, &edges, &options) {
                Err(stepmesh::Error::Projection {
                    reason: "a boundary point lies off the surface",
                    ..
                }) => {
                    let triangles = cone_boundary(face, &topology, &edges)?;
                    if total + sheet.len() + triangles.len() > TRIANGLE_LIMIT {
                        return Err(stepmesh::Error::TriangleLimit {
                            count: total + sheet.len() + triangles.len(),
                            limit: TRIANGLE_LIMIT,
                        }
                        .into());
                    }
                    for tri in triangles {
                        let points = tri.map(|p| root.transform.apply(p));
                        ensure!(
                            points
                                .iter()
                                .flatten()
                                .all(|x| x.is_finite() && x.abs() < 1e6),
                            "Invalid STEP surface coordinate"
                        );
                        sheet.push(points);
                    }
                    approximate_faces += 1;
                    continue;
                }
                other => other?,
            };
            let count = total + mesh.tris.len() + sheet.len();
            if count > TRIANGLE_LIMIT {
                return Err(stepmesh::Error::TriangleLimit {
                    count,
                    limit: TRIANGLE_LIMIT,
                }
                .into());
            }
            ensure!(!mesh.tris.is_empty(), "Empty STEP surface face");
            for tri in mesh.tris {
                let points = tri.map(|v| {
                    root.transform.apply(match v {
                        VRef::Edge { edge, i } => edges[&edge][i],
                        VRef::Inner(i) => mesh.inner[i],
                    })
                });
                ensure!(
                    points
                        .iter()
                        .flatten()
                        .all(|x| x.is_finite() && x.abs() < 1e6),
                    "Invalid STEP surface coordinate"
                );
                sheet.push(points);
            }
        }
        total += sheet.len();
        sheets.push(sheet);
    }
    Ok(Some(Model {
        sheets,
        surface_faces,
        approximate_faces,
        ..Default::default()
    }))
}

// A source can supply a conical patch with its reference radius at the
// wrong axial station. Only display the actual boundary samples. This is
// never used for solids, missing faces, inner loops or open boundaries.
fn cone_boundary(
    face: &stepmesh::internals::Face,
    brep: &stepmesh::internals::Brep,
    samples: &HashMap<u64, Vec<V>>,
) -> Result<Vec<Tri>> {
    use stepmesh::internals::{Curve, Loop, Surface};
    let [(Loop::Edges(edges), sense)] = face.loops.as_slice() else {
        anyhow::bail!("Unsupported STEP face boundary")
    };
    ensure!(
        matches!(face.surface, Surface::Cone { .. }) && matches!(edges.len(), 3 | 4),
        "Off-surface STEP boundary"
    );
    let mut arcs = vec![];
    for (i, &(id, forward)) in edges.iter().enumerate() {
        let edge = &brep.edges[&id];
        let (next, dir) = edges[(i + 1) % edges.len()];
        let next = &brep.edges[&next];
        ensure!(
            edge.start_vertex != edge.end_vertex
                && (if forward {
                    edge.end_vertex
                } else {
                    edge.start_vertex
                }) == (if dir {
                    next.start_vertex
                } else {
                    next.end_vertex
                }),
            "Disconnected STEP cone boundary"
        );
        match edge.curve {
            Curve::Circle { .. } | Curve::Nurbs(_) => arcs.push(i),
            Curve::Line { .. } if samples[&id].len() == 2 => {}
            _ => anyhow::bail!("Unsupported STEP cone boundary"),
        }
    }
    ensure!(arcs.len() + 2 == edges.len(), "Unsupported STEP cone sides");
    let directed = |i: usize| {
        let (id, forward) = edges[i];
        let mut points = samples[&id].clone();
        if !forward {
            points.reverse();
        }
        points
    };
    let i = arcs[0];
    let base = directed(i);
    ensure!((3..=1024).contains(&base.len()), "Invalid STEP cone arc");
    let mut tris = Vec::new();
    if arcs.len() == 1 {
        let apex = directed((i + 1) % 3)[1];
        for pair in base.windows(2) {
            tris.push([pair[0], pair[1], apex]);
        }
    } else {
        ensure!(arcs[1] == i + 2, "Invalid STEP cone sides");
        let mut top = directed(arcs[1]);
        top.reverse();
        ensure!(top.len() == base.len(), "Incompatible STEP cone arcs");
        for (a, b) in base.windows(2).zip(top.windows(2)) {
            tris.extend([[a[0], a[1], b[1]], [a[0], b[1], b[0]]]);
        }
    }
    // A ruled patch must project to a single non-folded strip.
    let mut sum = [0.; 3];
    let normals = tris
        .iter()
        .map(|&[a, b, c]| {
            let u: V = std::array::from_fn(|i| b[i] - a[i]);
            let v: V = std::array::from_fn(|i| c[i] - a[i]);
            let normal: V = std::array::from_fn(|i| {
                u[(i + 1) % 3] * v[(i + 2) % 3] - v[(i + 1) % 3] * u[(i + 2) % 3]
            });
            for i in 0..3 {
                sum[i] += normal[i];
            }
            normal
        })
        .collect::<Vec<_>>();
    ensure!(
        normals
            .iter()
            .all(|n| (0..3).map(|i| n[i] * sum[i]).sum::<f64>() > 0.),
        "Folded STEP cone strip"
    );
    if !sense {
        for t in &mut tris {
            t.swap(1, 2);
        }
    }
    Ok(tris)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stepmesh::internals::{Brep, Curve, Edge, Face, Frame, Loop, Surface};

    #[test]
    fn cone_preview_requires_a_complete_nonfolded_boundary() {
        let frame = Frame::new([0.; 3], [0., 0., 1.], [1., 0., 0.]).unwrap();
        let mut brep = Brep {
            id: 1,
            shells: vec![],
            edges: HashMap::new(),
        };
        let mut face = Face {
            id: 2,
            surface: Surface::Cone {
                frame: frame.clone(),
                r: 1.,
                half_angle: 0.5,
            },
            same_sense: true,
            outer: Some(0),
            loops: vec![(
                Loop::Edges(vec![(0, true), (1, true), (2, true), (3, true)]),
                true,
            )],
        };
        let mut samples = HashMap::new();
        let points = [[1., 0., 0.], [0., 1., 0.], [0., 0.5, 1.], [0.5, 0., 1.]];
        for i in 0..4 {
            let a = points[i];
            let b = points[(i + 1) % 4];
            let curve = if i % 2 == 0 {
                let k = if i == 0 { 0.7 } else { 0.35 };
                samples.insert(i as u64, vec![a, [k, k, a[2]], b]);
                Curve::Circle {
                    frame: frame.clone(),
                    r: if i == 0 { 1. } else { 0.5 },
                }
            } else {
                samples.insert(i as u64, vec![a, b]);
                Curve::Line {
                    origin: a,
                    dir: std::array::from_fn(|j| b[j] - a[j]),
                }
            };
            brep.edges.insert(
                i as u64,
                Edge {
                    curve,
                    start: a,
                    end: b,
                    start_vertex: i as u64,
                    end_vertex: ((i + 1) % 4) as u64,
                    same_sense: true,
                },
            );
        }
        let tris = cone_boundary(&face, &brep, &samples).unwrap();
        assert_eq!(tris.len(), 4);
        for pair in samples.values().flat_map(|p| p.windows(2)) {
            assert!(
                tris.iter()
                    .any(|tri| (0..3).any(|j| tri[j] == pair[0] && tri[(j + 1) % 3] == pair[1]))
            );
        }
        samples.get_mut(&2).unwrap().reverse();
        assert!(cone_boundary(&face, &brep, &samples).is_err());
        samples.get_mut(&2).unwrap().reverse();
        brep.edges.get_mut(&2).unwrap().end_vertex = 77;
        assert!(cone_boundary(&face, &brep, &samples).is_err());
        brep.edges.get_mut(&2).unwrap().end_vertex = 3;
        face.loops.push(face.loops[0].clone());
        assert!(cone_boundary(&face, &brep, &samples).is_err());
    }
}
