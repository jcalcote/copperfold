//! Orthographic technical illustration. Only the board solid and known fitted
//! bodies are opaque. Detect silhouettes and creases *after* visibility testing.
use super::*;
use crate::mechanical::{Layer, Scene};
use base64::{Engine, engine::general_purpose::STANDARD};
type V = [f64; 3];

impl Object {
    pub(super) fn variant(&self, default: Option<Id>) -> Option<Id> {
        self.iso_variant.or(default).filter(|id| !id.is_nil())
    }
    fn project(&self, [x, y, z]: V) -> V {
        let (x, y, z) = if self.bottom {
            (x, -y, -z)
        } else if !self.upright {
            (x, y, z)
        } else {
            (x, -z, y)
        };
        [
            (x - y) * std::f64::consts::FRAC_1_SQRT_2,
            (-x - y - 2. * z) / 6_f64.sqrt(),
            (-x - y + z) / 3_f64.sqrt(),
        ]
    }
}

#[derive(Clone, Copy)]
struct Pixel {
    depth: f32,
    normal: [f32; 3],
}
impl Pixel {
    fn edge(self, other: Self, step: f32) -> bool {
        if self.depth == f32::NEG_INFINITY {
            return false;
        }
        let [x, y, z] = self.normal;
        let [a, b, c] = other.normal;
        self.depth - other.depth > step / z.abs().max(0.03) || (x * a + y * b + z * c).abs() < 0.92
    }
}

struct Buffer {
    width: usize,
    height: usize,
    pixels: Vec<Pixel>,
    budget: usize,
}
impl Buffer {
    fn triangle(&mut self, [a, b, c]: [V; 3], step: XY) -> Result<()> {
        let [dx, dy, dz] = [0, 1, 2].map(|i| b[i] - a[i]);
        let [ex, ey, ez] = [0, 1, 2].map(|i| c[i] - a[i]);
        let det = dx * ey - dy * ex;
        if det.abs() < 1e-14 {
            return Ok(());
        }
        let nx = dy * ez - dz * ey;
        let ny = dz * ex - dx * ez;
        let norm = nx.hypot(ny).hypot(det);
        let normal = [nx, ny, det].map(|v| (v / norm) as f32);
        let [xr, yr] = [0, 1].map(|i| {
            let lo = a[i].min(b[i]).min(c[i]) / step[i];
            let hi = a[i].max(b[i]).max(c[i]) / step[i];
            (lo as usize)..(hi.ceil() as usize).min([self.width, self.height][i])
        });
        self.budget = self
            .budget
            .checked_sub(xr.len() * yr.len())
            .context("Isometric view exceeds drawing complexity limit")?;
        for j in yr {
            let y = (j as f64 + 0.5) * step[1] - a[1];
            for i in xr.clone() {
                let x = (i as f64 + 0.5) * step[0] - a[0];
                let u = (x * ey - y * ex) / det;
                let v = (dx * y - dy * x) / det;
                if u >= -1e-9 && v >= -1e-9 && u + v <= 1. + 1e-9 {
                    let depth = (a[2] + u * dz + v * ez) as f32;
                    let pixel = &mut self.pixels[j * self.width + i];
                    if depth > pixel.depth {
                        *pixel = Pixel { depth, normal };
                    }
                }
            }
        }
        Ok(())
    }
    fn image(&self, step: XY) -> Result<String> {
        let mut image = resvg::tiny_skia::Pixmap::new(self.width as u32, self.height as u32)
            .context("Invalid isometric extent")?;
        let outside = Pixel {
            depth: f32::NEG_INFINITY,
            normal: [0.; 3],
        };
        let threshold = step[0].max(step[1]) as f32 * 1.08;
        for (i, rgba) in image
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let p = self.pixels[i];
            if p.depth == f32::NEG_INFINITY {
                continue;
            }
            let x = i % self.width;
            let y = i / self.width;
            let dark = [
                if x > 0 { self.pixels[i - 1] } else { outside },
                if x + 1 < self.width {
                    self.pixels[i + 1]
                } else {
                    outside
                },
                if y > 0 {
                    self.pixels[i - self.width]
                } else {
                    outside
                },
                if y + 1 < self.height {
                    self.pixels[i + self.width]
                } else {
                    outside
                },
            ]
            .into_iter()
            .any(|q| p.edge(q, threshold));
            rgba.copy_from_slice(if dark { &[0, 0, 0, 255] } else { &[255; 4] });
        }
        Ok(STANDARD.encode(image.encode_png()?))
    }
}

pub(super) fn draw(
    p: &mut Page,
    s: &ProjectState,
    o: &Object,
    frames: &mut pdf::Frames,
) -> Result<()> {
    let scene = Scene::build(s, o.variant(s.output_job.variant_id))
        .context("Cannot build isometric view. Check PCB, models and Variation.")?;
    let triangles = || {
        scene
            .surfaces
            .iter()
            .filter(|f| matches!(f.layer, Layer::Board | Layer::Body))
            .flat_map(|f| &f.triangles)
            .map(|t| t.map(|pt| o.project(pt)))
    };
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for pt in triangles().flatten() {
        for i in 0..2 {
            lo[i] = lo[i].min(pt[i]);
            hi[i] = hi[i].max(pt[i]);
        }
    }
    let span = [0, 1].map(|i| hi[i] - lo[i]);
    ensure!(
        span.iter().all(|v| v.is_finite() && *v > 0.),
        "Empty isometric projection"
    );
    let missing = scene.missing();
    let extra = if missing > 0 { 5. } else { 0. };
    let warning = format!("{missing} missing models");
    let width = if missing > 0 {
        2.5 * warning.chars().map(schematic::advance).sum::<f64>()
    } else {
        0.
    };
    let scale = o
        .scale
        .unwrap_or_else(|| (o.size[0] / span[0]).min((o.size[1] - extra) / span[1]));
    ensure!(scale > 0., "Increase isometric frame height");
    let [w, h] = span.map(|v| v * scale);
    let [dx, dy] = [(o.size[0] - w) / 2., (o.size[1] - h - extra) / 2.];
    let [x, y] = [o.at[0] + dx, o.at[1] + dy];
    p.board_extents
        .insert(o.id, [[dx, dy], [dx + w.max(width), dy + h + extra]]);
    p.view_scales.insert(
        o.id,
        ViewScale {
            factor: scale,
            warning_height: extra,
        },
    );

    // Cap the longest dimension and number of candidate samples, independent
    // of sheet zoom, PDF resolution and mesh tessellation.
    let pixels = (w.max(h) * 10.).clamp(600., 1800.);
    let [width, height] = span.map(|v| (pixels * v / span[0].max(span[1])).ceil() as usize);
    let step = [span[0] / width as f64, span[1] / height as f64];
    let mut buffer = Buffer {
        width,
        height,
        pixels: vec![
            Pixel {
                depth: f32::NEG_INFINITY,
                normal: [0.; 3]
            };
            width * height
        ],
        budget: 250_000_000,
    };
    for t in triangles() {
        buffer.triangle(t.map(|[x, y, z]| [x - lo[0], y - lo[1], z]), step)?;
    }
    let image = buffer.image(step)?;
    write!(
        p.svg,
        r#"<image x="{x}" y="{y}" width="{w}" height="{h}" preserveAspectRatio="none" xlink:href="data:image/png;base64,{image}"/>"#
    )?;
    if x < -0.001 || y < -0.001 || x + w > p.size[0] + 0.001 || y + h + extra > p.size[1] + 0.001 {
        p.warnings
            .push("Isometric view outside paper. Move it or reduce Scale.".into());
    }
    if missing > 0 {
        let start = p.svg.len();
        p.text([x, y + h + 4.], &warning, 2.5, RED);
        frames.add(
            &p.svg[start..],
            [0., 0.],
            p.size,
            "Isometric model warning".into(),
        );
    }
    Ok(())
}
