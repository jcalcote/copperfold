use super::*;

// Exhaustive references frozen at 737da92e.
fn exhaustive_hits<'a>(
    state: &'a ProjectState,
    view: &View,
    pos: Pos2,
    top: bool,
    bottom: bool,
    active: Layer,
) -> Vec<(&'a eda_model::Track, usize, f32)> {
    let mut hits = Vec::new();
    for track in &state.pcb.tracks {
        if !(track.layer == active && active.bit() > 2
            || top && track.layer == Layer::TopCopper
            || bottom && track.layer == Layer::BottomCopper)
        {
            continue;
        }
        let tolerance = 4. + track.width as f32 * view.camera.scale / (2. * NATIVE_PER_MM);
        if let Some((i, gap)) = track
            .vertices
            .windows(2)
            .enumerate()
            .map(|(i, p)| {
                let a = view.screen(p[0]);
                let ab = view.screen(p[1]) - a;
                let t = ((pos - a).dot(ab) / ab.length_sq().max(f32::EPSILON)).clamp(0., 1.);
                (i, (pos - (a + ab * t)).length())
            })
            .filter(|(_, gap)| *gap <= tolerance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
        {
            hits.push((track, i, gap));
        }
    }
    hits.sort_by(|a, b| {
        a.2.total_cmp(&b.2)
            .then((a.0.layer != active).cmp(&(b.0.layer != active)))
    });
    hits
}

fn exhaustive_draw(
    painter: &egui::Painter,
    state: &ProjectState,
    view: &View,
    selected: &Selection,
    ratsnest: &[(Id, Point, Point)],
    options: PcbViewOptions,
) {
    if options.connections {
        for (net, start, end) in ratsnest {
            painter.line_segment(
                [view.screen(*start), view.screen(*end)],
                Stroke::new(
                    1.0,
                    options
                        .colors
                        .get(net)
                        .copied()
                        .unwrap_or(Color32::from_rgb(180, 180, 90)),
                ),
            );
        }
    }
    for pair in state.pcb.board.outline.windows(2) {
        painter.line_segment(
            [view.screen(pair[0]), view.screen(pair[1])],
            Stroke::new(2.0, Color32::WHITE),
        );
    }
    if let (Some(first), Some(last)) = (
        state.pcb.board.outline.first(),
        state.pcb.board.outline.last(),
    ) {
        painter.line_segment(
            [view.screen(*last), view.screen(*first)],
            Stroke::new(2.0, Color32::WHITE),
        );
    }
    primitive::draw(painter, state, view, options);
    for layer in stack::paint_order(state, options) {
        for track in state.pcb.tracks.iter().filter(|track| track.layer == layer) {
            let color = if selected.contains(track.id) {
                Color32::YELLOW
            } else {
                options.color(layer, options.net_color(layer, Some(track.net_id)))
            };
            let width = (track.width as f32 / NATIVE_PER_MM * view.camera.scale).max(1.0);
            for pair in track.vertices.windows(2) {
                draw_track_segment(
                    painter,
                    [view.screen(pair[0]), view.screen(pair[1])],
                    width,
                    color,
                );
            }
        }
    }
}

use egui::epaint::ClippedShape;
use std::time::{Duration, Instant};

struct Scene {
    ctx: egui::Context,
    state: ProjectState,
    selected: Selection,
    colors: HashMap<Id, Color32>,
    view: View,
    clip: Rect,
    top: bool,
    bottom: bool,
    active: Layer,
}

fn point(x: f32, y: f32) -> Point {
    Point::new(
        (x * NATIVE_PER_MM).round() as i64,
        (y * NATIVE_PER_MM).round() as i64,
    )
}

impl Scene {
    fn new(side: usize) -> Self {
        let mut state = eda_engine::fixture::power_io();
        state.pcb.board.stack = eda_model::stack::preset(4);
        state.pcb.board.outline.clear();
        state.pcb.board.primitives.clear();
        let net = Id::from_u128(1);
        let mut tracks = Vec::new();
        let mut add = |layer, width, vertices| {
            tracks.push(eda_model::Track {
                width_nm: None,
                locked: false,
                id: Id::from_u128(10 + tracks.len() as u128),
                net_id: if tracks.len().is_multiple_of(3) {
                    net
                } else {
                    Id::from_u128(2)
                },
                layer,
                width: point(width, 0.).x,
                vertices,
            });
        };
        // Overlapping tracks, coincident vertices, exact active-layer ties.
        for layer in [
            Layer::TopCopper,
            Layer::BottomCopper,
            Layer::TopCopper,
            Layer::Inner(1),
        ] {
            add(
                layer,
                0.4,
                vec![
                    point(-48., 0.),
                    point(0., 0.),
                    point(0., 0.),
                    point(48., 0.),
                ],
            );
        }
        // At scale 80 the right cap reaches the clip from outside the pane.
        add(Layer::TopCopper, 2., vec![point(-8., 1.), point(-5.75, 1.)]);
        for i in 0..side * side {
            let x = ((i % side) as f32 / side as f32 - 0.5) * 96.;
            let y = ((i / side) as f32 / side as f32 - 0.5) * 96.;
            add(
                [Layer::TopCopper, Layer::BottomCopper, Layer::Inner(1)][i % 3],
                0.12 + (i % 5) as f32 * 0.04,
                vec![point(x, y), point(x + 0.2, y), point(x + 0.3, y + 0.1)],
            );
        }
        let mut selected = Selection::default();
        selected.ids.push(tracks[4].id);
        state.pcb.tracks = tracks;
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        Self {
            ctx: egui::Context::default(),
            state,
            selected,
            colors: HashMap::from([(net, Color32::GREEN)]),
            view: View {
                rect,
                pcb_origin: Some(Point::new(0, 0)),
                camera: Camera {
                    vertical: -1.,
                    center: Vec2::ZERO,
                    scale: 5.,
                },
            },
            clip: rect,
            top: true,
            bottom: true,
            active: Layer::TopCopper,
        }
    }

    fn render(&self, baseline: bool) -> Vec<ClippedShape> {
        let options = PcbViewOptions {
            swatches: &HashMap::new(),
            inner: Layer::Inner(1).bit(),
            colors: &self.colors,
            hide_colors: false,
            dim: 50,
            probes: None,
            variant: None,
            annotations: [false; 3],
            mask: [false; 2],
            paste: [false; 2],
            designators: false,
            plotted: false,
            assembly_overlay: false,
            comments: false,
            top: self.top,
            bottom: self.bottom,
            connections: false,
            highlight: None,
            active: self.active,
            mode: LayerMode::Gray,
        };
        let draw = if baseline { exhaustive_draw } else { draw_pcb };
        let mut output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(self.view.rect),
                ..Default::default()
            },
            |ui| {
                draw(
                    &ui.painter().with_clip_rect(self.clip),
                    &self.state,
                    &self.view,
                    &self.selected,
                    &[],
                    options,
                );
            },
        );
        output.textures_delta.clear();
        output.shapes
    }

    fn check_draw(&self) -> (usize, usize) {
        let mut expected = self.render(true);
        let mut actual = self.render(false);
        let counts = (expected.len(), actual.len());
        for shapes in [&mut expected, &mut actual] {
            shapes.retain(|s| {
                s.shape
                    .visual_bounding_rect()
                    .expand(1. / self.ctx.pixels_per_point())
                    .intersects(s.clip_rect)
            });
        }
        assert_eq!(expected.len(), actual.len());
        for (a, b) in expected.iter().zip(&actual) {
            assert_eq!(a, b);
        }
        counts
    }

    fn query(&self, baseline: bool, pos: Pos2) -> Vec<(&eda_model::Track, usize, f32)> {
        let hits = if baseline {
            exhaustive_hits
        } else {
            track_hits
        };
        hits(
            &self.state,
            &self.view,
            pos,
            self.top,
            self.bottom,
            self.active,
        )
    }

    fn check_hits(&self) {
        let tolerance = 4.
            + self.state.pcb.tracks[0].width as f32 * self.view.camera.scale / (2. * NATIVE_PER_MM);
        for p in [
            point(0., 0.),
            point(48., 0.),
            point(-5.75, 1.),
            point(24., 24.),
        ] {
            let center = self.view.screen(p);
            for d in [0., tolerance - 0.001, tolerance, tolerance + 0.001, 100.] {
                for offset in [Vec2::new(d, 0.), Vec2::new(0., -d)] {
                    let pos = center + offset;
                    assert_eq!(self.query(true, pos), self.query(false, pos));
                }
            }
        }
    }

    fn shift(&mut self, sign: i64) {
        for p in &mut self.state.pcb.tracks[0].vertices {
            p.y += sign * 500_000;
        }
    }
}

#[test]
fn clipped_copper_and_ordered_hits_match_exhaustive_after_navigation_edit_and_undo() {
    let mut s = Scene::new(32);
    let (before, after) = s.check_draw();
    assert_eq!(before, after);
    s.check_hits();
    // Both ends outside, plus a horizontal stroke whose fringe meets the top edge.
    s.state.pcb.tracks[2].vertices = vec![point(-48., 0.), point(48., 0.)];
    s.state.pcb.tracks[5].width = point(0.4, 0.).x;
    s.state.pcb.tracks[5].vertices = vec![point(-1., 3.955), point(1., 3.955)];
    s.view.camera.scale = 80.;
    let (before, after) = s.check_draw();
    assert!(after < before / 2);
    s.check_hits();
    for (top, bottom, active) in [
        (false, true, Layer::BottomCopper),
        (true, true, Layer::Inner(1)),
        (false, false, Layer::Inner(1)),
    ] {
        s.top = top;
        s.bottom = bottom;
        s.active = active;
        s.clip = s.view.rect.shrink(93.);
        s.view.camera.center = Vec2::new(1.25, -0.75);
        for delta in [0, 1, -1] {
            s.shift(delta);
            s.check_draw();
            s.check_hits();
        }
    }
}

// cargo test --locked --release -p copperfold dense_copper_profile -- --ignored --nocapture
// Measures CPU shape submission (including egui pass and output drop), not tessellation,
// GPU presentation, engine transactions or history. Alternate order after warm-up.
#[test]
#[ignore = "explicit release measurement"]
fn dense_copper_profile() {
    let mut scene = Scene::new(224);
    println!("{} tracks", scene.state.pcb.tracks.len());
    for (scale, pan) in [(5., Vec2::ZERO), (80., Vec2::new(2., 1.))] {
        scene.view.camera.center = pan;
        scene.view.camera.scale = scale;
        let counts = scene.check_draw();
        if scale > 5. {
            assert!(counts.1 < counts.0 / 2);
        }
        scene.shift(1);
        let edited = scene.check_draw();
        scene.shift(-1);
        let pointers = std::array::from_fn::<_, 16, _>(|i| {
            Pos2::new(40. + 45. * i as f32, 300. + (i % 4) as f32 * 22.)
        });
        for pos in pointers {
            assert_eq!(scene.query(true, pos), scene.query(false, pos));
        }
        println!("scale {scale} shapes (baseline, candidate) {counts:?} edited {edited:?}");
        let mut samples = [[[Duration::ZERO; 9]; 3]; 2];
        for i in 0..9 {
            for baseline in [i % 2 == 0, i % 2 != 0] {
                let times = &mut samples[usize::from(!baseline)];
                let start = Instant::now();
                scene.view.camera.center = pan;
                scene.view.camera.scale = scale;
                std::hint::black_box(scene.render(baseline));
                times[0][i] = start.elapsed();
                let start = Instant::now();
                for pos in pointers {
                    std::hint::black_box(scene.query(baseline, pos));
                }
                times[1][i] = start.elapsed();
                let start = Instant::now();
                scene.shift(1);
                std::hint::black_box(scene.render(baseline));
                times[2][i] = start.elapsed();
                scene.shift(-1);
            }
        }
        for (name, mut times) in ["737da92e", "candidate"].into_iter().zip(samples) {
            for t in &mut times {
                t.sort();
            }
            println!(
                "{name} redraw {:?}, 16 queries {:?}, vertex translation + redraw {:?}",
                times[0][4], times[1][4], times[2][4]
            );
        }
    }
}
