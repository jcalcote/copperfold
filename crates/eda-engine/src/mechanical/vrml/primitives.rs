use super::*;
use std::f64::consts::TAU;

pub(super) fn triangles(n: &Node) -> Result<Vec<Tri>> {
    let mut out = Vec::new();
    if n.kind == "Box" {
        let size = n.xyz("size", [2.; 3]);
        ensure!(size.iter().all(|&x| x > 0.), "Invalid VRML box");
        for axis in 0..3 {
            for sign in [-1., 1.] {
                let [a, b, c, d] = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, y)| {
                    let mut p = [0.; 3];
                    p[axis] = sign;
                    p[(axis + 1) % 3] = x;
                    p[(axis + 2) % 3] = y * sign;
                    std::array::from_fn(|i| p[i] * size[i] * 0.5)
                });
                out.extend([[a, b, c], [a, c, d]]);
            }
        }
        return Ok(out);
    }
    let radius = n.num("radius", n.num("bottomRadius", 1.));
    let h = n.num("height", 2.) * 0.5;
    ensure!(radius > 0. && h > 0., "Invalid VRML primitive dimensions");
    const N: usize = 32;
    let ring = |i: usize, r: f64, y: f64| {
        let (s, c) = (TAU * (i % N) as f64 / N as f64).sin_cos();
        [r * c, y, -r * s]
    };
    for i in 0..N {
        if n.kind == "Sphere" {
            let point = |a, j: usize| match j {
                0 => [0., -radius, 0.],
                16 => [0., radius, 0.],
                _ => {
                    let (s, c) = ((j as f64 - 8.) * TAU / 32.).sin_cos();
                    ring(a, radius * c, radius * s)
                }
            };
            for j in 0..16 {
                let a = point(i, j);
                let b = point(i + 1, j);
                let c = point(i + 1, j + 1);
                let d = point(i, j + 1);
                if j != 0 {
                    out.push([a, b, c]);
                }
                if j != 15 {
                    out.push([a, c, d]);
                }
            }
        } else {
            let a = ring(i, radius, -h);
            let b = ring(i + 1, radius, -h);
            let c = ring(i + 1, radius, h);
            let d = ring(i, radius, h);
            if n.num("bottom", 1.) != 0. {
                out.push([[0., -h, 0.], b, a]);
            }
            if n.kind == "Cylinder" && n.num("top", 1.) != 0. {
                out.push([[0., h, 0.], d, c]);
            }
            if n.num("side", 1.) != 0. {
                if n.kind == "Cone" {
                    out.push([a, b, [0., h, 0.]]);
                } else {
                    out.extend([[a, b, c], [a, c, d]]);
                }
            }
        }
    }
    Ok(out)
}
