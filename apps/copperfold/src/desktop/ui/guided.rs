use super::*;
use eda_engine::planning::{Job, guided::Request};
type Edge = (Id, Point, Point);
pub(super) struct Panel {
    rev: ProjectRevision,
    spec: Request,
    drawing: bool,
    drag: Option<Pos2>,
    job: Option<Job>,
}
fn toggle<T: PartialEq>(v: &mut Vec<T>, x: T) {
    if let Some(i) = v.iter().position(|t| *t == x) {
        v.remove(i);
    } else {
        v.push(x)
    }
}
fn hit(a: Pos2, b: Pos2, pos: Pos2) -> f32 {
    let d = b - a;
    pos.distance(a + d * ((pos - a).dot(d) / d.length_sq().max(0.001)).clamp(0., 1.))
}
fn box_hit(a: Pos2, b: Pos2, origin: Pos2, end: Pos2) -> bool {
    use eda_engine::geometry::{P, Shape, separation};
    let r = Rect::from_two_pos(origin, end);
    if end.x >= origin.x {
        return r.contains(a) && r.contains(b);
    }
    let p = |x: Pos2| P {
        x: x.x.into(),
        y: x.y.into(),
    };
    separation(
        Shape::Capsule(p(a), p(b), 0.),
        Shape::Rect(p(r.min), p(r.max)),
    ) == 0.
}
impl Panel {
    fn start(&mut self, s: &ProjectState) {
        if !self.spec.connections.is_empty() && !self.spec.layers.is_empty() {
            self.drawing = false;
            self.job = Some(Job::guided(s.clone(), self.rev, self.spec.clone()));
        }
    }
    fn default_width(&mut self, s: &ProjectState) {
        let Some(layer) = self.spec.layers.first() else {
            return;
        };
        let total = self
            .spec
            .connections
            .iter()
            .map(|(id, ..)| {
                let r = eda_engine::checks::physical::settings(s, *id, layer.bit());
                (r.preferred_track_width.unwrap_or(r.default_track_width) + r.copper_clearance)
                    as f64
                    * 0.00254
            })
            .sum::<f64>();
        self.spec.width_um = (total * 1.3 / self.spec.layers.len() as f64)
            .round()
            .clamp(1., 100000.) as u32;
    }
}
impl DesktopApp {
    pub(super) fn open_guided(&mut self, run: bool) {
        self.reset_editor_interaction();
        let (Some(s), Some(rev)) = (&self.state, self.revision) else {
            return;
        };
        let chosen = |id| self.selection.ids.contains(&id);
        let connections = self
            .ratsnest
            .iter()
            .copied()
            .filter(|(n, _, _)| {
                !self.hidden_connections.contains(n)
                    && (chosen(*n)
                        || s.pcb.pads.iter().any(|p| {
                            p.net_id == Some(*n) && (chosen(p.id) || chosen(p.component_id))
                        })
                        || s.pcb.tracks.iter().any(|t| t.net_id == *n && chosen(t.id)))
            })
            .collect();
        let mut e = Panel {
            rev,
            spec: Request {
                connections,
                layers: vec![Layer::TopCopper],
                guide: vec![],
                width_um: 1500,
            },
            drawing: false,
            drag: None,
            job: None,
        };
        if run {
            e.start(s)
        }
        self.guided = Some(e)
    }
    pub(super) fn guided_keys(&mut self, ui: &mut egui::Ui) -> bool {
        if self.tab != Tab::Pcb || ui.ctx().text_edit_focused() {
            return self.guided.is_some();
        }
        let run = ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::A));
        if run && self.guided.is_none() {
            self.open_guided(true);
            return true;
        }
        let Some(e) = self.guided.as_mut() else {
            return false;
        };
        let pressed = |key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        if pressed(egui::Key::Escape) {
            if e.drawing {
                e.drawing = false;
                e.spec.guide.clear()
            } else {
                self.guided = None
            }
            return true;
        }
        if e.drawing {
            if pressed(egui::Key::Backspace) {
                e.spec.guide.pop();
            }
            if pressed(egui::Key::ArrowUp) {
                e.spec.width_um = (e.spec.width_um + 100).min(100000)
            }
            if pressed(egui::Key::ArrowDown) {
                e.spec.width_um = e.spec.width_um.saturating_sub(100).max(1)
            }
        }
        if pressed(egui::Key::Tab) {
            let nets: HashSet<_> = e.spec.connections.iter().map(|c| c.0).collect();
            e.spec.connections = self
                .ratsnest
                .iter()
                .copied()
                .filter(|c| nets.contains(&c.0) && !self.hidden_connections.contains(&c.0))
                .collect();
            e.job = None;
        }
        if run && let Some(s) = &self.state {
            e.start(s)
        }
        true
    }
    pub(super) fn guided_canvas(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        s: &ProjectState,
        v: &View,
    ) -> bool {
        if self.guided.is_none()
            && response.drag_started_by(egui::PointerButton::Primary)
            && ui.input(|i| i.modifiers.alt)
        {
            self.open_guided(false)
        }
        if self.guided.is_none() {
            return false;
        }
        let p = ui.painter_at(v.rect);
        p.rect_filled(v.rect, 0., self.workspace_color);
        self.paint_board(&p, s, v, &self.selection, self.grid, false);
        self.paint_rooms(&p, s, v);
        draw_pcb_components(&p, s, v, &self.selection, self.pcb_options());
        let e = self.guided.as_mut().unwrap();
        let selected = &mut e.spec.connections;
        let visible = |c: &&Edge| !self.hidden_connections.contains(&c.0);
        if e.drawing {
            if response.secondary_clicked() {
                e.drawing = false
            }
            if response.clicked()
                && let Some(pos) = response.hover_pos()
            {
                let q = v.native(pos, self.grid);
                if e.spec.guide.last() != Some(&q) {
                    e.spec.guide.push(q);
                }
            }
        } else {
            if response.drag_started_by(egui::PointerButton::Primary) {
                e.drag = ui.input(|i| i.pointer.press_origin())
            }
            if let (Some(origin), Some(pos)) = (e.drag, response.interact_pointer_pos()) {
                p.rect_stroke(
                    Rect::from_two_pos(origin, pos),
                    0.,
                    Stroke::new(1., Color32::LIGHT_BLUE),
                    egui::StrokeKind::Inside,
                );
                if response.drag_stopped() {
                    if !ui.input(|i| i.modifiers.shift) {
                        selected.clear()
                    }
                    for &c in self.ratsnest.iter().filter(visible) {
                        if box_hit(v.screen(c.1), v.screen(c.2), origin, pos)
                            && !selected.contains(&c)
                        {
                            selected.push(c)
                        }
                    }
                    e.drag = None;
                    e.job = None;
                }
            }
            if response.clicked()
                && let Some(pos) = response.hover_pos()
            {
                let distance = |c: &Edge| hit(v.screen(c.1), v.screen(c.2), pos);
                if let Some(c) = self
                    .ratsnest
                    .iter()
                    .filter(visible)
                    .filter(|c| distance(c) < 7.)
                    .min_by(|a, b| distance(a).total_cmp(&distance(b)))
                {
                    toggle(selected, *c);
                    e.job = None;
                }
            }
        }
        for &(_, a, b) in selected.iter() {
            p.line_segment([v.screen(a), v.screen(b)], Stroke::new(2., Color32::YELLOW));
        }
        let mut guide = e.spec.guide.clone();
        if e.drawing
            && let Some(q) = response.hover_pos()
        {
            guide.push(v.native(q, self.grid))
        }
        let color = if e.spec.layers.len() == 1 {
            pcb_copper_color(e.spec.layers[0])
        } else {
            Color32::LIGHT_BLUE
        };
        let width = e.spec.width_um as f32 * v.camera.scale / 1000.;
        for w in guide.windows(2) {
            let line = [v.screen(w[0]), v.screen(w[1])];
            p.line_segment(line, Stroke::new(width.max(2.), color.gamma_multiply(0.4)));
            p.line_segment(line, Stroke::new(1., Color32::WHITE));
        }
        for q in &e.spec.guide {
            p.circle_filled(v.screen(*q), 3., Color32::WHITE);
        }
        if let Some(job) = &e.job
            && let Some(r) = &job.status.lock().unwrap().guided
        {
            for t in &r.tracks {
                for w in t.vertices.windows(2) {
                    p.line_segment(
                        [v.screen(w[0]), v.screen(w[1])],
                        Stroke::new(
                            (t.width as f32 * v.camera.scale / NATIVE_PER_MM).max(2.),
                            pcb_copper_color(t.layer),
                        ),
                    );
                }
            }
        }
        true
    }
    pub(super) fn guided_window(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.guided.take() else {
            return;
        };
        if Some(e.rev) != self.revision || self.tab != Tab::Pcb {
            self.status = "ActiveRoute selection expired".into();
            return;
        }
        let Some(s) = &self.state else { return };
        let mut open = true;
        let mut apply = false;
        let contents = |ui: &mut egui::Ui| {
            ui.set_width(295.);
            let old = e.spec.clone();
            ui.label(format!("{} selected", e.spec.connections.len()));
            ui.small("Click airwires or drag a box. Shift adds. Tab extends to nets. Pairs route together.");
            ui.horizontal(|ui| {
                if ui.button("Select visible").clicked() {
                    e.spec.connections = self
                        .ratsnest
                        .iter()
                        .copied()
                        .filter(|c| !self.hidden_connections.contains(&c.0))
                        .collect()
                }
                if ui.button("Clear selection").clicked() {
                    e.spec.connections.clear()
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("connections")
                .max_height(110.)
                .show(ui, |ui| {
                    for (i, &c) in self
                        .ratsnest
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| !self.hidden_connections.contains(&c.0))
                    {
                        let name = s
                            .pcb
                            .nets
                            .iter()
                            .find(|n| n.id == c.0)
                            .map_or("?", |n| n.name.as_str());
                        if ui
                            .selectable_label(
                                e.spec.connections.contains(&c),
                                format!(
                                    "{}   {}   {:.2} mm",
                                    i + 1,
                                    name,
                                    ((c.1.x - c.2.x) as f64).hypot((c.1.y - c.2.y) as f64)
                                        * 0.00000254
                                ),
                            )
                            .clicked()
                        {
                            toggle(&mut e.spec.connections, c)
                        }
                    }
                });
            ui.separator();
            ui.strong("Routing layers");
            egui::ScrollArea::vertical()
                .id_salt("layers")
                .max_height(98.)
                .show(ui, |ui| {
                    for l in s
                        .pcb
                        .board
                        .layers()
                        .into_iter()
                        .filter(|&l| s.pcb.board.signal(l))
                    {
                        if ui
                            .checkbox(&mut e.spec.layers.contains(&l), s.pcb.board.title(l))
                            .changed()
                        {
                            toggle(&mut e.spec.layers, l)
                        }
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .button(if e.drawing {
                        "Finish guide"
                    } else {
                        "Route Guide"
                    })
                    .clicked()
                {
                    if !e.drawing {
                        if e.spec.guide.is_empty() {
                            e.default_width(s)
                        }
                        e.job = None
                    }
                    e.drawing = !e.drawing;
                }
                if ui.button("Clear guide").clicked() {
                    e.spec.guide.clear();
                    e.drawing = false
                }
            });
            ui.horizontal(|ui| {
                ui.label("Width");
                ui.add(
                    egui::DragValue::new(&mut e.spec.width_um)
                        .range(1..=100000)
                        .suffix(" µm"),
                );
                ui.label(format!("{} points", e.spec.guide.len()));
            });
            if e.drawing {
                ui.small("Click points • ↑ ↓ width • Backspace unwinds • right-click finishes");
            }
            if old != e.spec {
                e.job = None
            }
            let busy = e
                .job
                .as_ref()
                .is_some_and(|j| !j.status.lock().unwrap().finished);
            if ui
                .add_enabled(
                    !busy
                        && !e.spec.connections.is_empty()
                        && !e.spec.layers.is_empty()
                        && e.spec.guide.len() != 1,
                    egui::Button::new("ActiveRoute    Shift+A"),
                )
                .clicked()
            {
                e.start(s)
            }
            if let Some(job) = &e.job {
                let status = job.status.lock().unwrap();
                if !status.finished {
                    ctx.request_repaint_after(Duration::from_millis(50));
                    ui.add(egui::ProgressBar::new(
                        status.done as f32 / status.total.max(1) as f32,
                    ));
                    if ui.button("Stop").clicked() {
                        job.cancel()
                    }
                } else if let Some(msg) = &status.error {
                    ui.colored_label(Color32::YELLOW, msg);
                    ui.small("No changes. Adjust layers or guide and retry.");
                } else if let Some(r) = &status.guided {
                    ui.label(format!(
                        "Preview · {} tracks · {} pairs · no new vias",
                        r.tracks.len(),
                        r.pairs
                    ));
                    for l in &e.spec.layers {
                        let n = r.tracks.iter().filter(|t| t.layer == *l).count();
                        if n != 0 {
                            ui.label(format!("{} · {n}", s.pcb.board.title(*l)));
                        }
                    }
                    apply = ui.button("Apply reviewed routes").clicked();
                }
            }
        };
        egui::Window::new("PCB ActiveRoute")
            .open(&mut open)
            .default_pos([24., 100.])
            .default_width(290.)
            .resizable(false)
            .show(ctx, contents);

        if apply {
            if self.execute_result(Command::ApplyGuidedRoutes { spec: e.spec }) {
                self.status = "ActiveRoute applied · Ctrl+Z to undo".into()
            }
        } else if open {
            self.guided = Some(e)
        }
    }
}
