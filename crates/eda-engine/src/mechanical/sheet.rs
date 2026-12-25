//! Only the topology and face APIs of the pinned stepmesh version are used for
//! sheets. The solid reader and exchange writer never see the adapter records.
use super::*;
use stepmesh::{
    internals::{VRef, decode_brep, decode_model, edge_polylines, tessellate_face},
    p21::{self, Value},
};

const TRIANGLE_LIMIT: usize = 200_000;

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
        shells == 1 && faces > 0,
        "Expected one STEP surface shell with 1–200000 faces"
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
    let [Value::Ref(shell)] = items.as_slice() else {
        anyhow::bail!("Expected one STEP surface shell reference")
    };
    let shell = *shell;
    item.name = "MANIFOLD_SOLID_BREP".into();
    item.params[1] = Value::Ref(shell);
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
    let mut seen = std::collections::HashSet::new();
    ensure!(
        refs.len() == faces
            && refs
                .iter()
                .all(|v| matches!(v,Value::Ref(i) if seen.insert(i))),
        "Incomplete or duplicate STEP surface face list"
    );
    record.name = "CLOSED_SHELL".into();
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
    let topology = decode_brep(&exchange, id, *units)?;
    let options = stepmesh::Options {
        linear_deflection: 0.01,
        angular_deflection: 0.2,
        max_triangles: Some(TRIANGLE_LIMIT),
    };
    let edges = edge_polylines(&topology, &options)?;
    let mut sheet = Vec::new();
    for face in &topology.shells[0].faces {
        let mesh = tessellate_face(face, &edges, &options)?;
        let count = mesh.tris.len() + sheet.len();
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
    Ok(Some(Model {
        solids: vec![],
        sheets: vec![sheet],
        surface_faces: faces,
    }))
}
