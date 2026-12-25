//! Shared camera for the GPU board viewport and standalone software previews.
mod gpu;
mod navigation;
use super::*;
use eda_engine::mechanical::{Bounds, Layer, Surface, V};
pub(super) use navigation::Navigation;
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Camera {
    pub roll: f64,
    pub yaw: f64,
    pub tilt: f64,
    pub pan: Vec2,
    pub zoom: f64,
    pub perspective: bool,
    pub embedded: bool,
    pub show: [bool; 5],
    pub selected: Option<Id>,
    pub occurrence: Option<usize>,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            roll: 0.,
            yaw: std::f64::consts::FRAC_PI_4,
            tilt: (1. / 3f64.sqrt()).acos(),
            pan: Vec2::ZERO,
            zoom: 1.,
            perspective: false,
            embedded: false,
            show: [true; 5],
            selected: None,
            occurrence: None,
        }
    }
}
#[derive(Clone, Copy)]
struct Transform {
    center: V,
    origin: V,
    right: V,
    up: V,
    front: V,
    scale: f64,
    lens: f64,
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
impl Transform {
    fn new(c: Camera, b: Bounds, [w, h]: [usize; 2]) -> Self {
        let center = std::array::from_fn(|i| (b[0][i] + b[1][i]) / 2.);
        let [x, y, z] = sub(b[1], b[0]);
        let span = x.max(y).max(z).max(0.1);
        let scale = 0.78
            * c.zoom
            * (w as f64 / x.max(span * 0.35)).min(h as f64 / y.max(z).max(span * 0.35));
        let [right, up, front] = c.axes();
        // Embedded previews stay inside the document viewport as they orbit.
        let scale = if c.embedded {
            let dx = dot(right.map(f64::abs), [x, y, z]);
            let dy = dot(up.map(f64::abs), [x, y, z]);
            0.85 * c.zoom * (w as f64 / dx.max(0.01)).min(h as f64 / dy.max(0.01))
        } else {
            scale
        };
        Self {
            center,
            origin: [
                w as f64 / 2. + c.pan.x as f64,
                h as f64 / 2. + c.pan.y as f64,
                0.,
            ],
            right,
            up,
            front,
            scale,
            lens: if c.perspective { 0.36 / span } else { 0. },
        }
    }
    fn project(&self, v: V) -> V {
        let d = sub(v, self.center);
        let z = dot(d, self.front);
        let f = 1. / (1. - self.lens * z).max(0.01);
        [
            self.origin[0] + self.scale * dot(d, self.right) * f,
            self.origin[1] - self.scale * dot(d, self.up) * f,
            z * f,
        ]
    }
    // Intersect the cursor ray with the top board plane. Near edge-on,
    // or when the cursor is off the board, orbit about the scene center.
    fn board_pivot(&self, at: Vec2, b: Bounds) -> V {
        let [x, y] = [at.x as f64, at.y as f64];
        let zero = self.world([x, y, 0.]);
        let slope = self.front[2] + self.lens * self.center[2];
        if self.front[2].abs() > 1e-6 && slope.abs() > 1e-6 {
            let q = self.world([x, y, -zero[2] / slope]);
            if (0..2).all(|i| (b[0][i]..=b[1][i]).contains(&q[i])) {
                return q;
            }
        }
        self.center
    }
    fn world(&self, [x, y, z]: V) -> V {
        let f = 1. + self.lens * z;
        std::array::from_fn(|i| {
            self.center[i]
                + ((x - self.origin[0]) * self.right[i] / self.scale
                    - (y - self.origin[1]) * self.up[i] / self.scale
                    + z * self.front[i])
                    / f
        })
    }
}
pub(super) struct Frame {
    ratio: f32,
    bounds: Bounds,
    size: [usize; 2],
    camera: Camera,
    t: Transform,
    backend: Backend,
}
enum Backend {
    Gpu(Box<gpu::Renderer>),
    Software {
        z: Vec<f64>,
        owners: Vec<Option<Id>>,
        image: egui::TextureHandle,
    },
}
impl Frame {
    pub fn renderer_name(&self) -> String {
        match &self.backend {
            Backend::Gpu(g) => g.adapter_name(),
            Backend::Software { .. } => "Software rasterizer".into(),
        }
    }
    fn draw(ui: &egui::Ui, size: [usize; 2], c: Camera, b: Bounds, surfaces: &[Surface]) -> Self {
        let [w, h] = size;
        let t = Transform::new(c, b, size);
        let mut image = egui::ColorImage::filled(size, Color32::from_rgb(25, 34, 47));
        let mut z = vec![f64::NEG_INFINITY; w * h];
        let mut owners = vec![None; w * h];
        let mut sorted = surfaces
            .iter()
            .filter(|s| s.opacity > 0.)
            .collect::<Vec<_>>();
        sorted.sort_by_cached_key(|s| {
            (
                s.opacity < 1.,
                if s.opacity < 1. {
                    s.triangles
                        .first()
                        .map_or(0, |tri| (t.project(tri[0])[2] * 1e6) as i64)
                } else {
                    0
                },
            )
        });
        for surf in sorted {
            if !c.show[surf.layer as usize] {
                continue;
            }
            let color: [f64; 3] = match surf.layer {
                Layer::Board => [127., 108., 63.],
                Layer::Mask => [28., 119., 88.],
                Layer::Silk => [241., 240., 220.],
                Layer::Copper => [221., 158., 69.],
                Layer::Body
                    if surf.owner.is_some()
                        && surf.owner == c.selected
                        && c.occurrence.is_none_or(|i| i == surf.occurrence) =>
                {
                    [255., 168., 54.]
                }
                Layer::Body => surf.color.unwrap_or([143, 161, 184]).map(f64::from),
            };
            for tri in &surf.triangles {
                let [a, b, d] = tri.map(|v| t.project(v));
                let [x, y, _] = a;
                let [bx, by, bz] = sub(b, a);
                let [dx, dy, dz] = sub(d, a);
                let det = bx * dy - by * dx;
                if det.abs() < 1e-9 {
                    continue;
                }
                let x0 = x.min(b[0]).min(d[0]).floor() as usize;
                let x1 = w.min(x.max(b[0]).max(d[0]).ceil() as usize);
                let y0 = y.min(b[1]).min(d[1]).floor() as usize;
                let y1 = h.min(y.max(b[1]).max(d[1]).ceil() as usize);
                if x0 >= x1 || y0 >= y1 {
                    continue;
                }
                let nx = (by * dz - bz * dy) * t.scale;
                let ny = (bz * dx - bx * dz) * t.scale;
                let light = 0.50
                    + 0.50
                        * ((-0.28 * nx - 0.42 * ny + 0.86 * det)
                            / (nx * nx + ny * ny + det * det).sqrt())
                        .abs();
                let [r, g, blue] = color.map(|v| (v * light) as u8);
                let paint = Color32::from_rgb(r, g, blue);
                for j in y0..y1 {
                    let py = j as f64 + 0.5 - y;
                    for i in x0..x1 {
                        let px = i as f64 + 0.5 - x;
                        let u = (px * dy - py * dx) / det;
                        let v = (py * bx - px * by) / det;
                        if u < -1e-9 || v < -1e-9 || u + v > 1.000000001 {
                            continue;
                        }
                        let depth = a[2] + u * bz + v * dz;
                        let idx = j * w + i;
                        if depth > z[idx] {
                            z[idx] = depth;
                            owners[idx] = surf.owner;
                            image.pixels[idx] =
                                if surf.layer == Layer::Mask && image.pixels[idx].r() > 150 {
                                    Color32::from_rgb(44, 137, 96)
                                } else {
                                    let [r, g, b, _] = image.pixels[idx].to_array();
                                    let blend = |a: u8, b: u8| {
                                        (f64::from(a) * (1. - surf.opacity)
                                            + f64::from(b) * surf.opacity)
                                            .round() as u8
                                    };
                                    Color32::from_rgb(
                                        blend(r, paint.r()),
                                        blend(g, paint.g()),
                                        blend(b, paint.b()),
                                    )
                                };
                        }
                    }
                }
            }
        }
        Self {
            size,
            camera: c,
            t,
            bounds: b,
            ratio: 1.,
            backend: Backend::Software {
                z,
                owners,
                image: ui
                    .ctx()
                    .load_texture("Mechanical", image, egui::TextureOptions::LINEAR),
            },
        }
    }
    // Resolve a single sample on demand. Orbit never waits for a GPU readback.
    fn hit(&self, x: f64, y: f64, surfaces: &[Surface]) -> (f64, Option<(usize, usize)>) {
        let mut best = (f64::NEG_INFINITY, None);
        for (index, surf) in surfaces
            .iter()
            .enumerate()
            .filter(|(_, s)| s.opacity > 0. && self.camera.show[s.layer as usize])
        {
            for (face, tri) in surf.triangles.iter().enumerate() {
                let [a, b, c] = tri.map(|p| self.t.project(p));
                let [bx, by, bz] = sub(b, a);
                let [cx, cy, cz] = sub(c, a);
                let det = bx * cy - by * cx;
                if det.abs() < 1e-9 {
                    continue;
                }
                let u = ((x - a[0]) * cy - (y - a[1]) * cx) / det;
                let v = ((y - a[1]) * bx - (x - a[0]) * by) / det;
                if u >= 0. && v >= 0. && u + v <= 1. {
                    let z = a[2] + u * bz + v * cz;
                    if z > best.0 {
                        best = (z, Some((index, face)))
                    }
                }
            }
        }
        best
    }
    pub fn project(&self, r: Rect, v: V) -> Pos2 {
        let [x, y, _] = self.t.project(v);
        r.min
            + Vec2::new(
                x as f32 * r.width() / self.size[0] as f32,
                y as f32 * r.height() / self.size[1] as f32,
            )
    }
    pub fn depth(&self, p: V) -> f64 {
        self.t.project(p)[2]
    }
    pub fn triangle(&self, r: Rect, p: Pos2, surfaces: &[Surface]) -> Option<(usize, usize)> {
        let x = (p.x - r.left()) / r.width() * self.size[0] as f32;
        let y = (p.y - r.top()) / r.height() * self.size[1] as f32;
        self.hit(x.into(), y.into(), surfaces).1
    }
    pub fn pick(&self, r: Rect, p: Pos2, surfaces: &[Surface]) -> Option<(V, Option<Id>)> {
        let [w, h] = self.size;
        let x = ((p.x - r.left()) / r.width() * w as f32) as usize;
        let y = ((p.y - r.top()) / r.height() * h as f32) as usize;
        if x >= w || y >= h {
            return None;
        }
        let idx = y * w + x;
        let (z, owner) = match &self.backend {
            Backend::Software { z, owners, .. } => (z[idx], owners[idx]),
            Backend::Gpu(_) => {
                let (z, hit) = self.hit(x as f64 + 0.5, y as f64 + 0.5, surfaces);
                (z, hit.and_then(|(i, _)| surfaces[i].owner))
            }
        };
        z.is_finite()
            .then(|| (self.t.world([x as f64 + 0.5, y as f64 + 0.5, z]), owner))
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn canvas(
    ui: &mut egui::Ui,
    c: &mut Camera,
    frame: &mut Option<Frame>,
    bounds: Bounds,
    surfaces: &[Surface],
    size: Vec2,
    navigation: &mut Navigation,
    gpu: Option<&eframe::egui_wgpu::RenderState>,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let ratio = (1200. / size.x.max(size.y)).min(1.);
    let size = [size.x, size.y].map(|n| ((n * ratio) as usize).max(1));
    navigation.prepare(c, bounds, size, ratio, surfaces);
    navigation.input(ui, &r, c, bounds, size, ratio);
    if frame
        .as_ref()
        .is_none_or(|f| f.camera != *c || f.size != size)
    {
        let t = Transform::new(*c, bounds, size);
        let reuse = frame.take().and_then(|f| match f.backend {
            Backend::Gpu(g) if f.size == size => Some(g),
            _ => None,
        });
        *frame = Some(
            if let Some(renderer) = reuse.or_else(|| {
                gpu.and_then(|g| gpu::Renderer::new(g, size, surfaces, t.center))
                    .map(Box::new)
            }) {
                renderer.draw(size, *c, t);
                Frame {
                    size,
                    camera: *c,
                    t,
                    ratio,
                    bounds,
                    backend: Backend::Gpu(renderer),
                }
            } else {
                Frame::draw(ui, size, *c, bounds, surfaces)
            },
        );
    }
    frame.as_mut().unwrap().ratio = ratio;
    let id = match &frame.as_ref().unwrap().backend {
        Backend::Gpu(g) => g.id,
        Backend::Software { image, .. } => image.id(),
    };
    ui.painter().image(
        id,
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
        Color32::WHITE,
    );
    navigation.paint(ui, rect);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trimmed_sheet_picks_both_sides_and_leaves_hole_clear() {
        use eda_engine::mechanical::{decode, read};
        let model = decode(
            &read(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/mechanical/sheet.step"),
            )
            .unwrap(),
        )
        .unwrap();
        let owner = Some(Id::new_v4());
        let surfaces = [Surface {
            color: None,
            occurrence: 0,
            opacity: 1.,
            layer: Layer::Body,
            owner,
            triangles: model.meshes().next().unwrap().clone(),
        }];
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for tilt in [0., std::f64::consts::PI] {
                for show in [true, false] {
                    let mut camera = Camera {
                        tilt,
                        yaw: 0.,
                        ..Default::default()
                    };
                    camera.show[Layer::Body as usize] = show;
                    let frame = Frame::draw(ui, [400, 300], camera, model.bounds(), &surfaces);
                    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(400., 300.));
                    for (x, material) in [(0., false), (2., true), (-2., true)] {
                        let pos = frame.project(rect, [x, 0., 1.]);
                        assert_eq!(
                            frame.triangle(rect, pos, &surfaces).is_some(),
                            show && material
                        );
                        assert_eq!(
                            frame.pick(rect, pos, &surfaces).and_then(|(_, id)| id),
                            if show && material { owner } else { None }
                        );
                    }
                }
            }
        });
        output.textures_delta.clear();
    }
    #[test]
    fn transparent_sibling_does_not_steal_the_visible_pick() {
        let owner = Some(Id::new_v4());
        let surfaces = [0., 0.4].map(|opacity| Surface {
            color: None,
            occurrence: usize::from(opacity > 0.),
            owner,
            opacity,
            layer: Layer::Body,
            triangles: vec![[[-1., -1., 1.], [1., -1., 1.], [0., 1., 1.]]],
        });
        let camera = Camera {
            tilt: 0.,
            yaw: 0.,
            selected: owner,
            occurrence: Some(1),
            ..Default::default()
        };
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            let frame = Frame::draw(ui, [100, 100], camera, [[-1.; 3], [1.; 3]], &surfaces);
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.));
            let point = rect.center();
            assert_eq!(frame.triangle(rect, point, &surfaces), Some((1, 0)));
            assert_eq!(frame.pick(rect, point, &surfaces).unwrap().1, owner);
            assert!(frame.triangle(rect, point, &surfaces[..1]).is_none());
        });
        output.textures_delta.clear();
    }
    #[test]
    fn orbit_anchor_tracks_board_and_falls_back_at_edge() {
        let bounds = [[0., 0., -1.6], [50., 30., 0.]];
        for perspective in [false, true] {
            let t = Transform::new(
                Camera {
                    perspective,
                    ..Default::default()
                },
                bounds,
                [780, 591],
            );
            let p = [14., 23., 0.];
            let [x, y, _] = t.project(p);
            let q = t.board_pivot(Vec2::new(x as f32, y as f32), bounds);
            assert!(sub(p, q).iter().all(|v| v.abs() < 1e-5));
            assert_eq!(t.board_pivot(Vec2::splat(-500.), bounds), t.center);
        }
        let t = Transform::new(
            Camera {
                tilt: std::f64::consts::FRAC_PI_2,
                ..Default::default()
            },
            bounds,
            [780, 591],
        );
        assert_eq!(t.board_pivot(Vec2::ZERO, bounds), t.center);
    }
    #[test]
    fn surface_measurements_invert_both_projections() {
        for perspective in [false, true] {
            let camera = Camera {
                perspective,
                zoom: 2.4,
                pan: Vec2::new(19., -40.),
                ..Default::default()
            };
            let t = Transform::new(camera, [[0., 0., -1.6], [50., 30., 0.]], [780, 591]);
            for p in [[24., 8., -1.6], [2., 12., 3.5], [18., 10., 0.]] {
                let q = t.world(t.project(p));
                assert!(sub(q, p).iter().all(|d| d.abs() < 1e-8));
            }
        }
    }
}

#[cfg(test)]
mod projection_tests {
    use super::*;
    #[test]
    fn shallow_view_converges_only_in_perspective() {
        for perspective in [true, false] {
            let camera = Camera {
                perspective,
                yaw: 0.,
                tilt: 1.42,
                ..Default::default()
            };
            let t = Transform::new(camera, [[0., 0., -1.6], [270., 135., 0.]], [1000, 600]);
            let width = |y| t.project([270., y, 0.])[0] - t.project([0., y, 0.])[0];
            if perspective {
                assert!(width(0.) > width(135.))
            } else {
                assert_eq!(width(0.), width(135.))
            }
        }
    }
    #[test]
    fn default_isometric_axes_have_equal_screen_lengths() {
        let t = Transform::new(Camera::default(), [[0.; 3], [1.; 3]], [1000, 600]);
        let len = |v| {
            let [x, y, _] = sub(t.project(v), t.project([0.; 3]));
            x.hypot(y)
        };
        let x = len([1., 0., 0.]);
        assert!((x - len([0., 1., 0.])).abs() < 1e-8);
        assert!((x - len([0., 0., 1.])).abs() < 1e-8);
    }
}
