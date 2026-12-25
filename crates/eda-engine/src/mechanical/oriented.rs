//! Some vendor files describe a closed, directed edge topology but produce
//! inconsistent tessellator windings at planar/cylindrical transitions.
//! Recover winding only when every face matches its complete source boundary.
//! Never weld vertices, add triangles or infer closure from a volume alone.
use super::*;
use std::collections::HashSet;
use stepmesh::internals::{Loop, VRef, decode_brep, decode_model, edge_polylines, tessellate_face};

type Point = [u64; 3];
fn key(p: V) -> Point {
    p.map(|x| if x == 0. { 0 } else { x.to_bits() })
}
type Edge = (Point, Point);

fn insert(edges: &mut HashSet<Edge>, a: V, b: V) -> Result<()> {
    ensure!(
        a != b && edges.insert((key(a), key(b))),
        "Degenerate or non-manifold STEP edge"
    );
    Ok(())
}

pub(super) fn recover(bytes: &[u8]) -> Result<Model> {
    let exchange = stepmesh::p21::parse(bytes)?;
    let model = decode_model(&exchange)?;
    let [root] = model.roots.as_slice() else {
        anyhow::bail!("Expected one STEP root")
    };
    let part = &model.parts[root.part];
    ensure!(
        part.children.is_empty() && !part.breps.is_empty(),
        "Expected a single STEP product"
    );
    let options = stepmesh::Options {
        linear_deflection: 0.01,
        angular_deflection: 0.2,
        max_triangles: Some(200_000),
    };
    let mut out = Model::default();
    let mut count = 0;
    for &(id, units) in &part.breps {
        let topology = decode_brep(&exchange, id, units)?;
        let samples = edge_polylines(&topology, &options)?;
        let mut solid = vec![];
        let mut net_volume = 0.;
        for shell in topology.shells {
            let mut directed = HashSet::new();
            let mut topology_edges = HashSet::new();
            let mut mesh = stepmesh::SolidMesh {
                name: None,
                positions: vec![],
                triangles: vec![],
            };
            for face in &shell.faces {
                let mut boundary = HashSet::new();
                for (ring, sense) in &face.loops {
                    let Loop::Edges(edges) = ring else {
                        anyhow::bail!("Unsupported vertex loop")
                    };
                    for &(edge, orientation) in edges {
                        let forward = orientation == *sense;
                        ensure!(
                            topology_edges.insert((edge, forward)),
                            "Duplicate STEP edge use"
                        );
                        for pair in samples[&edge].windows(2) {
                            insert(
                                &mut boundary,
                                pair[usize::from(!forward)],
                                pair[usize::from(forward)],
                            )?;
                        }
                    }
                }
                let tess = tessellate_face(face, &samples, &options)?;
                ensure!(
                    !boundary.is_empty() && !tess.tris.is_empty(),
                    "Empty STEP face"
                );
                count += tess.tris.len();
                if count > 200_000 {
                    return Err(stepmesh::Error::TriangleLimit {
                        count,
                        limit: 200_000,
                    }
                    .into());
                }
                let mut edges = HashSet::new();
                let mut tris = Vec::new();
                for t in tess.tris {
                    let tri = t.map(|v| match v {
                        VRef::Edge { edge, i } => samples[&edge][i],
                        VRef::Inner(i) => tess.inner[i],
                    });
                    for i in 0..3 {
                        insert(&mut edges, tri[i], tri[(i + 1) % 3])?;
                    }
                    tris.push(tri);
                }
                let perimeter = edges
                    .iter()
                    .filter(|(a, b)| !edges.contains(&(*b, *a)))
                    .copied()
                    .collect::<HashSet<_>>();
                let reverse = perimeter != boundary;
                ensure!(
                    !reverse
                        || (perimeter.len() == boundary.len()
                            && perimeter.iter().all(|(a, b)| boundary.contains(&(*b, *a)))),
                    "STEP face boundary mismatch"
                );
                for mut tri in tris {
                    if reverse != shell.reversed {
                        tri.swap(1, 2);
                    }
                    let tri = tri.map(|p| root.transform.apply(p));
                    ensure!(
                        tri.iter().flatten().all(|x| x.is_finite() && x.abs() < 1e6),
                        "Invalid STEP coordinate"
                    );
                    for i in 0..3 {
                        insert(&mut directed, tri[i], tri[(i + 1) % 3])?;
                    }
                    let n = mesh.positions.len() as u32;
                    mesh.positions.extend(tri);
                    mesh.triangles.push([n, n + 1, n + 2]);
                }
            }
            let volume = mesh.volume();
            ensure!(
                topology_edges
                    .iter()
                    .all(|(e, f)| topology_edges.contains(&(*e, !f)))
                    && directed.iter().all(|(a, b)| directed.contains(&(*b, *a)))
                    && volume.is_finite()
                    && volume != 0.
                    && (volume < 0.) == shell.void,
                "STEP shell #{} not closed or incorrectly oriented ({volume})",
                shell.id
            );
            net_volume += volume;
            solid.extend(
                mesh.triangles
                    .iter()
                    .map(|t| t.map(|i| mesh.positions[i as usize])),
            );
        }
        ensure!(
            net_volume.is_finite() && net_volume > 0.,
            "Nonpositive STEP solid volume"
        );
        out.solids.push(solid);
    }
    Ok(out)
}
