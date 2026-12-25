//! Some STEP tessellations put subdivision vertices on only one side of
//! a straight seam. At output precision the triangles between the seams
//! become collinear. Transfer the subdivision to the opposite face, without
//! moving any point or changing any boundary edge. Only indexed, closed
//! source solids qualify. A degenerate placement still fails independently.
use super::*;
use std::cmp::Reverse;
use stepmesh::SolidMesh;

type Indices = [u32; 3];

fn rotations([a, b, c]: Indices) -> [Indices; 3] {
    [[a, b, c], [b, c, a], [c, a, b]]
}

fn normal([a, b, c]: Tri) -> V {
    let [x, y, z] = std::array::from_fn(|i| b[i] - a[i]);
    let [u, v, w] = std::array::from_fn(|i| c[i] - a[i]);
    [y * w - z * v, z * u - x * w, x * v - y * u]
}

pub(super) fn resolve(s: &mut SolidMesh) -> Result<()> {
    let points = |t: Indices| t.map(|i| s.positions[i as usize]);
    let mut flat = vec![];
    for (i, &t) in s.triangles.iter().enumerate() {
        let tri = points(t);
        if exchange::usable(tri) {
            continue;
        }
        let q = exchange::decimal_points(tri).context("Invalid STEP subdivision")?;
        // All three must be distinct and form a strict subdivision at
        // written precision. Source coordinates are bounded by 10^6 mm,
        // so the integer cross products fit in i128.
        let [a, b, c] = q;
        ensure!(
            normal(tri) != [0.; 3]
                && (0..3).all(|j| {
                    let k = (j + 1) % 3;
                    (b[j] - a[j]) * (c[k] - a[k]) == (c[j] - a[j]) * (b[k] - a[k])
                }),
            "Invalid or degenerate STEP source triangle"
        );
        let [u, v, w] = rotations([0, 1, 2])
            .into_iter()
            .find(|&[u, v, w]| {
                let [a, b, c] = [u, v, w].map(|j| q[j as usize]);
                a.min(b) < c && c < a.max(b)
            })
            .context("Coincident vertices in degenerate STEP triangle")?
            .map(|j| j as usize);
        let extent = (0..3).map(|j| (q[u][j] - q[v][j]).abs()).max().unwrap();
        flat.push((Reverse(extent), i, [t[u], t[v], t[w]]));
    }
    if flat.is_empty() {
        return Ok(());
    }
    // Nested subdivisions must first split the longest edge. Each step
    // removes one sliver and yields two usable triangles, in a single pass.
    flat.sort_unstable();
    let mut edges = HashMap::new();
    for (i, &t) in s.triangles.iter().enumerate() {
        for [a, b, c] in rotations(t) {
            ensure!(
                a != b && edges.insert((a, b), (i, c)).is_none(),
                "Non-manifold STEP seam"
            );
        }
    }
    ensure!(
        edges.keys().all(|&(a, b)| edges.contains_key(&(b, a))),
        "Open STEP seam"
    );
    for (_, i, [a, b, c]) in flat {
        let (j, d) = edges[&(b, a)];
        let adjacent = points(s.triangles[j]);
        ensure!(
            exchange::usable(adjacent) && !edges.contains_key(&(c, d)) && c != d,
            "Ambiguous STEP subdivision"
        );
        let n = normal(adjacent);
        // ABC + BAD and BCD + CAD have the same directed perimeter.
        edges.remove(&(a, b));
        edges.remove(&(b, a));
        for (index, t) in [(i, [b, c, d]), (j, [c, a, d])] {
            let tri = points(t);
            ensure!(
                exchange::usable(tri)
                    && normal(tri).iter().zip(n).map(|(x, y)| x * y).sum::<f64>() > 0.,
                "Invalid STEP subdivision orientation"
            );
            s.triangles[index] = t;
            for [u, v, w] in rotations(t) {
                edges.insert((u, v), (index, w));
            }
        }
    }
    let volume = s.volume();
    ensure!(volume.is_finite() && volume > 0., "Degenerate STEP volume");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    // Two intermediate points on a shared edge. One side of the tetrahedron
    // uses the complete chain, the other still uses the spanning edge.
    fn split_edge() -> SolidMesh {
        SolidMesh {
            name: None,
            positions: vec![
                [0.; 3],
                [3., 0., 0.],
                [0., 3., 0.],
                [0., 0., 3.],
                [1., 1e-13, 1e-13],
                [2., 1e-13, 1e-13],
            ],
            triangles: vec![
                [0, 5, 4],
                [0, 1, 5],
                [1, 0, 2],
                [0, 4, 3],
                [4, 5, 3],
                [5, 1, 3],
                [0, 3, 2],
                [1, 2, 3],
            ],
        }
    }
    #[test]
    fn nested_subdivision_keeps_oriented_shell_and_step_volume() -> Result<()> {
        let mut mesh = split_edge();
        let original = mesh.clone();
        resolve(&mut mesh)?;
        assert_eq!(mesh.positions, original.positions);
        assert_eq!(mesh.triangles.len(), original.triangles.len());
        assert!((mesh.volume() - original.volume()).abs() < 1e-11);
        let edges: HashSet<_> = mesh
            .triangles
            .iter()
            .flat_map(|&t| rotations(t))
            .map(|[a, b, _]| (a, b))
            .collect();
        assert_eq!(edges.len(), mesh.triangles.len() * 3);
        assert!(edges.iter().all(|&(a, b)| edges.contains(&(b, a))));
        let faces = mesh
            .triangles
            .iter()
            .map(|t| t.map(|i| mesh.positions[i as usize]))
            .collect::<Vec<_>>();
        let mut p = Placement {
            rotation: [-90., 0., 0.],
            ..Placement::default()
        };
        let model = Model {
            solids: vec![faces],
            ..Default::default()
        };
        check_geometry(&model, "split", |v| p.apply(v))?;
        let data = model.package_step("split")?;
        assert!(!data.contains("NaN"));
        let read = stepmesh::read_step(data.as_bytes(), &stepmesh::Options::default())?;
        assert_eq!(read.solids.len(), 1);
        assert!((read.solids[0].volume() - 4.5).abs() < 1e-9);
        for factor in [1e-10, 1e-20, 1e-320] {
            p.scale = [factor; 3];
            assert!(check_geometry(&model, "tiny", |v| p.apply(v)).is_err());
        }
        Ok(())
    }

    #[test]
    fn no_closure_or_topology_guesses() {
        let mut mesh = split_edge();
        mesh.triangles.pop();
        assert!(resolve(&mut mesh).is_err());
        let mut mesh = split_edge();
        mesh.positions[4] = [2., 2e-13, 1e-13];
        assert!(resolve(&mut mesh).is_err());
        let mut mesh = split_edge();
        mesh.triangles[2].swap(0, 1);
        assert!(resolve(&mut mesh).is_err());
        let mut mesh = split_edge();
        mesh.positions[5] = [2., 0., 0.];
        assert!(resolve(&mut mesh).is_err());
        let mut mesh = split_edge();
        mesh.positions[4][0] = f64::NAN;
        assert!(resolve(&mut mesh).is_err());
    }
}
