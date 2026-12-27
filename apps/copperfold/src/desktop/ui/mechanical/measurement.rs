use super::*;
use mech::{
    Tri,
    measure::{closest, face},
};

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Mode {
    #[default]
    Off,
    Point,
    Vertex,
    Object,
}
struct Pick {
    name: String,
    index: usize,
    mesh: Vec<Tri>,
    point: V,
}
#[derive(Clone)]
struct ResultLine {
    mode: Mode,
    text: String,
    lines: Vec<[V; 2]>,
}
#[derive(Default)]
pub(super) struct Measurement {
    pub(super) mode: Mode,
    nominated: Option<usize>,
    first: Option<Pick>,
    result: Option<ResultLine>,
    history: Vec<ResultLine>,
    messages: bool,
    mil: bool,
}

fn units(mm: f64) -> String {
    format!("{mm:.4} mm / {:.3} mil", mm / 0.0254)
}
fn summary([a, b]: [V; 2]) -> String {
    let mut text = format!("Direct {}", units(distance(a, b)));
    for (i, label) in ["X", "Y", "Z"].into_iter().enumerate() {
        text.push_str(&format!("    Δ{label} {}", units(b[i] - a[i])));
    }
    text
}
fn location(s: &ProjectState, scene: &Scene, pick: &Pick) -> ResultLine {
    let surface = &scene.surfaces[pick.index];
    let bottom = s
        .pcb
        .components
        .iter()
        .any(|c| Some(c.id) == surface.owner && c.bottom)
        || s.pcb
            .board
            .assembly
            .bodies
            .iter()
            .any(|b| Some(b.id) == surface.owner && b.bottom);
    let plane = if bottom { -scene.rules[0] } else { 0. };
    let [low, high] = mech::bounds(pick.mesh.iter().flatten().copied());
    let (seat, height) = if bottom {
        (plane - high[2], plane - low[2])
    } else {
        (low[2], high[2])
    };
    // Project onto the mounting plane for the plan-view perimeter distance.
    // The reference offset goes to the actual perimeter in 3D.
    let outline = &s.pcb.board.outline;
    let at = |p: &Point| [length(p.x), length(p.y), plane];
    let rim = outline
        .iter()
        .zip(outline.iter().cycle().skip(1))
        .map(|(a, b)| [at(a), at(b), at(b)])
        .collect::<Vec<_>>();
    let flat = pick
        .mesh
        .iter()
        .map(|t| t.map(|[x, y, _]| [x, y, plane]))
        .collect::<Vec<_>>();
    let mut text = format!(
        "{} · underside {} · height {}",
        pick.name,
        units(seat),
        units(height)
    );
    let mut lines = vec![];
    if let Some(&tip) = pick.mesh.iter().flatten().min_by(|a, b| {
        let sign = if bottom { -1. } else { 1. };
        (sign * a[2]).total_cmp(&(sign * b[2]))
    }) {
        lines.push([tip, [tip[0], tip[1], plane]]);
    }
    if let Some([a, b]) = closest(&flat, &rim) {
        text.push_str(&format!(" · edge XY {}", units(distance(a, b))));
        lines.push([a, b]);
    }
    if let Some(pair) = closest(&pick.mesh, &rim) {
        text.push_str(&format!("\nTo board perimeter · {}", summary(pair)));
        lines.push(pair);
    }
    ResultLine {
        mode: Mode::Object,
        text,
        lines,
    }
}
impl Measurement {
    pub(super) fn start(&mut self, mode: Mode) {
        self.mode = mode;
        self.first = None;
        self.nominated = None;
        self.result = None;
    }
    pub(super) fn invalidate(&mut self) {
        self.history.clear();
        self.start(self.mode)
    }
    pub(super) fn keys(&mut self, ui: &egui::Ui) {
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::M)) {
            self.start(Mode::Point)
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::C)) {
            self.start(self.mode)
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.start(Mode::Off)
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Q)) {
            self.mil = !self.mil
        }
        if let Some(result) = &self.result
            && ui.input(|i| {
                i.events.iter().any(|e| matches!(e, egui::Event::Copy))
                    || i.key_pressed(egui::Key::C) && i.modifiers.command
            })
        {
            ui.ctx().copy_text(result.text.clone())
        }
    }
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        if ui
            .selectable_label(self.mode == Mode::Point, "Points   Ctrl+M")
            .clicked()
        {
            self.start(if self.mode == Mode::Point {
                Mode::Off
            } else {
                Mode::Point
            });
        }
        if ui
            .button(format!("Messages ({})", self.history.len()))
            .clicked()
        {
            self.messages = !self.messages
        }
        if self.messages {
            crate::desktop::surface::tool("Messages · 3D measurements")
                .open(&mut self.messages)
                .vscroll(true)
                .default_width(520.)
                .show(ui.ctx(), |ui| {
                    ui.small("Double-click a result to show its measurement lines");
                    for entry in self.history.iter().rev() {
                        if ui.button(&entry.text).double_clicked() {
                            self.first = None;
                            self.nominated = None;
                            self.mode = entry.mode;
                            self.result = Some(entry.clone())
                        }
                    }
                });
        }
    }
    pub(super) fn status(&self, ui: &mut egui::Ui) {
        let prompt = match self.mode {
            Mode::Off => {
                "Shift + right drag to rotate   ·   Right drag to pan   ·   Ctrl + wheel to zoom   ·   Select a component to edit its body"
            }
            Mode::Point => "Pick two visible points · Esc to finish",
            Mode::Vertex if self.nominated.is_none() => {
                "Click a model to nominate it for vertex measurement · Esc to finish"
            }
            Mode::Vertex => {
                "Pick the blue vertex or click another model to nominate it · Esc to finish"
            }
            Mode::Object => {
                "Click or Enter for a solid · Ctrl for a face · Q units · Ctrl+C copy · Shift+C clear · Esc to finish"
            }
        };
        if self.mode == Mode::Off {
            ui.small(prompt);
            return;
        }
        // Keep the canvas pixel transform fixed between picks. Long names
        // and narrow windows can scroll within the reserved result area.
        let height =
            3. * (ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y);
        egui::ScrollArea::vertical()
            .id_salt("3d_measurement_result")
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.small(prompt);
                if let Some(result) = &self.result {
                    ui.label(&result.text);
                }
            });
    }
    fn accept(&mut self, s: &ProjectState, scene: &Scene, pick: Pick) {
        if let Some(first) = self.first.take() {
            let (pair, kind) = if self.mode == Mode::Object {
                let Some(pair) = closest(&first.mesh, &pick.mesh) else {
                    return;
                };
                (pair, "Mesh surfaces · containment unchecked")
            } else {
                ([first.point, pick.point], "Points")
            };
            let entry = ResultLine {
                mode: self.mode,
                text: format!("{} → {} · {kind}\n{}", first.name, pick.name, summary(pair)),
                lines: vec![pair],
            };
            self.history.push(entry.clone());
            self.result = Some(entry);
            self.nominated = None;
        } else {
            self.result = (self.mode == Mode::Object).then(|| location(s, scene, &pick));
            self.first = Some(pick)
        }
    }
    pub(super) fn interact(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        f: &Frame,
        s: &ProjectState,
        scene: &Scene,
    ) -> bool {
        if self.mode == Mode::Off {
            return false;
        }
        r.clone().on_hover_cursor(egui::CursorIcon::Crosshair);
        if r.secondary_clicked() {
            self.start(Mode::Off);
            return true;
        }
        let paint = ui.painter().with_clip_rect(r.rect);
        let project = |p| f.project(r.rect, p);
        let marker = |p, color| {
            paint.circle_filled(project(p), 4., color);
        };
        let highlight = |mesh: &[Tri], color| {
            let mut overlay = egui::Mesh::default();
            for tri in mesh {
                let i = overlay.vertices.len() as u32;
                for &p in tri {
                    overlay.colored_vertex(project(p), color);
                }
                overlay.add_triangle(i, i + 1, i + 2)
            }
            paint.add(egui::Shape::mesh(overlay));
        };
        if let Some(first) = &self.first {
            highlight(
                &first.mesh,
                Color32::from_rgba_unmultiplied(255, 210, 0, 64),
            );
            if self.mode != Mode::Object {
                marker(first.point, Color32::YELLOW);
            }
        }
        if let Some(pos) = r.hover_pos() {
            let confirm = r.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
            if self.mode == Mode::Point {
                if confirm && let Some((point, _)) = f.pick(r.rect, pos, &scene.surfaces) {
                    self.accept(
                        s,
                        scene,
                        Pick {
                            name: "Point".into(),
                            point,
                            index: 0,
                            mesh: vec![],
                        },
                    );
                }
            } else {
                let hit = f
                    .triangle(r.rect, pos, &scene.surfaces)
                    .filter(|(index, _)| scene.surfaces[*index].layer == Layer::Body);
                let previous = self.nominated;
                if self.mode == Mode::Vertex
                    && let Some(index) = self.nominated
                {
                    let mesh = &scene.surfaces[index].triangles;
                    highlight(mesh, Color32::from_rgba_unmultiplied(0, 240, 80, 50));
                    let screen = |p| project(p).distance(pos);
                    if let Some(point) = mesh.iter().flatten().copied().min_by(|&a, &b| {
                        screen(a)
                            .total_cmp(&screen(b))
                            .then_with(|| f.depth(b).total_cmp(&f.depth(a)))
                    }) && hit.is_none_or(|(i, _)| i == index)
                    {
                        let center = project(point);
                        for theta in [0., PI / 3., -PI / 3.] {
                            let delta = Vec2::angled(theta as f32) * 9.;
                            paint.line_segment(
                                [center - delta, center + delta],
                                Stroke::new(2., Color32::LIGHT_BLUE),
                            );
                        }
                        if confirm {
                            self.accept(
                                s,
                                scene,
                                Pick {
                                    name: format!("{} vertex", body_name(scene, index)),
                                    index,
                                    mesh: vec![],
                                    point,
                                },
                            );
                        }
                    }
                }
                if let Some((index, triangle)) = hit {
                    let mesh = &scene.surfaces[index].triangles;
                    let specific = self.mode == Mode::Object && ui.input(|i| i.modifiers.ctrl);
                    let face_mesh = specific.then(|| face(mesh, triangle));
                    let selected = face_mesh.as_ref().unwrap_or(mesh);
                    highlight(selected, Color32::from_rgba_unmultiplied(0, 255, 70, 100));
                    let name = format!(
                        "{}{}",
                        body_name(scene, index),
                        if specific { " face" } else { "" }
                    );
                    paint.text(
                        pos + Vec2::splat(12.),
                        egui::Align2::LEFT_TOP,
                        &name,
                        egui::FontId::proportional(14.),
                        Color32::LIGHT_GREEN,
                    );
                    if confirm {
                        if self.mode == Mode::Vertex {
                            if previous != Some(index) {
                                self.nominated = Some(index);
                            }
                        } else {
                            self.accept(
                                s,
                                scene,
                                Pick {
                                    name,
                                    index,
                                    point: selected[0][0],
                                    mesh: selected.clone(),
                                },
                            );
                        }
                    }
                }
            }
        }
        if let Some(result) = &self.result {
            for &[a, b] in &result.lines {
                let draw = |start, end, color, label: &str| {
                    let d = distance(start, end);
                    if d < 1e-8 {
                        return;
                    }
                    let segment = [project(start), project(end)];
                    paint.line_segment(segment, Stroke::new(2., color));
                    let value = if self.mil {
                        format!("{:.2} mil", d / 0.0254)
                    } else {
                        format!("{d:.3} mm")
                    };
                    paint.text(
                        segment[0].lerp(segment[1], 0.5),
                        if color == Color32::YELLOW {
                            egui::Align2::CENTER_BOTTOM
                        } else {
                            egui::Align2::CENTER_TOP
                        },
                        format!("{label}{value}"),
                        egui::FontId::proportional(13.),
                        color,
                    );
                };
                let mut p = a;
                for (axis, label) in ["X ", "Y ", "Z "].into_iter().enumerate() {
                    let mut end = p;
                    end[axis] = b[axis];
                    draw(p, end, Color32::LIGHT_BLUE, label);
                    p = end;
                }
                draw(a, b, Color32::YELLOW, "");
                marker(a, Color32::YELLOW);
                marker(b, Color32::YELLOW);
            }
        }
        true
    }
}
fn body_name(scene: &Scene, index: usize) -> String {
    let id = scene.surfaces[index].owner;
    let name = scene
        .parts
        .iter()
        .find(|p| Some(p.id) == id)
        .map_or_else(|| "Model".into(), mech::Part::occurrence_label);
    let number = scene.surfaces[index].occurrence + 1;
    format!("{name} body {number}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn equal_free_names_stay_distinct_across_measurement_warnings_and_omissions()
    -> anyhow::Result<()> {
        let mut s = eda_engine::fixture::empty_project("Case");
        let mm = eda_engine::library::authoring::mm;
        s.pcb.board.outline = [(0., 0.), (10., 0.), (10., 10.), (0., 10.)]
            .map(|(x, y)| Point::new(mm(x), mm(y)))
            .to_vec();
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("Case.step");
        std::fs::write(&file, Scene::build(&s, None)?.step(&s)?.0)?;
        for _ in 0..2 {
            s.pcb
                .board
                .assembly
                .bodies
                .push(mech::free_body(&file, Point::default())?);
        }
        let scene = Scene::build(&s, None)?;
        for body in &s.pcb.board.assembly.bodies {
            let index = scene
                .surfaces
                .iter()
                .position(|f| f.owner == Some(body.id))
                .unwrap();
            let short = &body.id.to_string()[..8];
            assert!(body_name(&scene, index).contains(short));
            assert!(scene.issues[0].contains(short));
            assert!(scene.export_details(0, true).contains(short));
        }
        Ok(())
    }
    #[test]
    fn measurements_distinguish_picks_from_surfaces_and_forget_stale_results() {
        let mut s = eda_engine::fixture::empty_project("Inspection");
        let mm = eda_engine::library::authoring::mm;
        s.pcb.board.outline = [(0., 0.), (10., 0.), (10., 10.), (0., 10.)]
            .map(|(x, y)| Point::new(mm(x), mm(y)))
            .to_vec();
        let scene = Scene::build(&s, None).unwrap();
        let mut tool = Measurement::default();
        let pick = |x, z| Pick {
            name: "Test".into(),
            point: [x, 2., z],
            mesh: vec![[[2., 2., z], [5., 2., z], [2., 5., z]]],
            index: 0,
        };
        tool.start(Mode::Object);
        tool.accept(&s, &scene, pick(2., 1.));
        let reference = &tool.result.as_ref().unwrap().text;
        assert!(reference.contains("underside 1.0000 mm"));
        assert!(reference.contains("edge XY 2.0000 mm"));
        tool.accept(&s, &scene, pick(5., 5.));
        assert!(tool.history[0].text.contains("Direct 4.0000 mm"));
        tool.start(Mode::Vertex);
        tool.accept(&s, &scene, pick(2., 1.));
        tool.accept(&s, &scene, pick(5., 5.));
        assert!(
            tool.history[1]
                .text
                .contains("Direct 5.0000 mm / 196.850 mil")
        );
        tool.invalidate();
        assert!(tool.history.is_empty() && tool.result.is_none() && tool.first.is_none());
    }

    #[test]
    fn canvas_rect_stays_fixed_after_picking_and_clearing() {
        let ctx = egui::Context::default();
        let mut tool = Measurement::default();
        tool.start(Mode::Object);
        let mut initial = None;
        let long = "Long result ".repeat(100);
        for text in [
            None,
            Some("Height and edge clearance\nReference offsets"),
            Some(long.as_str()),
            None,
        ] {
            tool.result = text.map(|text| ResultLine {
                mode: Mode::Object,
                text: text.into(),
                lines: vec![],
            });
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280., 800.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    tool.status(ui);
                    let rect = ui.available_rect_before_wrap();
                    assert_eq!(*initial.get_or_insert(rect), rect);
                },
            )
            .textures_delta
            .clear();
        }
    }
}
