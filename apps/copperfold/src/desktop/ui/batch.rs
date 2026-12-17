use super::*;
use eda_engine::planning::{
    Graph, Job, Scope,
    batch::{Request, Strategy},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    All,
    Net,
    Class,
    Connection,
    Area,
    Room,
    Component,
    On,
    Between,
}
const MODES: [(Target, &str); 9] = [
    (Target::All, "All…"),
    (Target::Net, "Net"),
    (Target::Class, "Net Class"),
    (Target::Connection, "Connection"),
    (Target::Area, "Area"),
    (Target::Room, "Room"),
    (Target::Component, "Component"),
    (Target::On, "Connections On Selected Components"),
    (Target::Between, "Connections Between Selected Components"),
];
pub(super) struct Panel {
    rev: ProjectRevision,
    spec: Request,
    target: Target,
    job: Option<Job>,
    first: Option<Point>,
}
impl Panel {
    fn ready(&self) -> bool {
        let s = &self.spec.scope;
        !self.spec.layers.is_empty()
            && match self.target {
                Target::All => true,
                Target::Net => !s.nets.is_empty(),
                Target::Class => s.class.is_some(),
                Target::Connection => s.connection.is_some(),
                Target::Area => s.area.len() >= 3,
                Target::Room => s.room.is_some(),
                Target::Component | Target::On => !s.components.is_empty(),
                Target::Between => s.components.len() >= 2,
            }
    }
    fn settings(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        let old = self.spec.clone();
        let p = &s.pcb;
        let scope = &mut self.spec.scope;
        ui.strong(MODES.iter().find(|m| m.0 == self.target).unwrap().1);
        match self.target {
            Target::All => {
                ui.label("Entire board · all open connections");
            }
            Target::Net | Target::Connection => {
                let mut id = scope.nets.first().copied();
                if self.target == Target::Net {
                    physical::pick(
                        ui,
                        "Net",
                        &mut id,
                        p.nets.iter().map(|n| (n.id, n.name.clone())),
                    );
                    scope.nets = id.into_iter().collect();
                } else if let Some(n) = p.nets.iter().find(|n| Some(n.id) == id) {
                    ui.label(&n.name);
                }
                ui.small("Click an airwire on the board.");
            }
            Target::Component => {
                let mut id = scope.components.first().copied();
                physical::pick(
                    ui,
                    "Component",
                    &mut id,
                    p.components.iter().map(|c| (c.id, c.designator.clone())),
                );
                scope.components = id.into_iter().collect();
            }
            Target::Class => physical::pick(
                ui,
                "Class",
                &mut scope.class,
                p.board
                    .routing
                    .classes
                    .iter()
                    .map(|c| (c.name.clone(), c.name.clone())),
            ),
            Target::Room => physical::pick(
                ui,
                "Room",
                &mut scope.room,
                p.board
                    .placement
                    .rooms
                    .iter()
                    .map(|r| (r.name.clone(), r.name.clone())),
            ),
            Target::Area => {
                ui.label("Click opposite corners on the PCB.");
                ui.small("Both ends must lie inside. The path may leave the area.");
            }
            Target::On | Target::Between => {
                ui.label(format!("{} selected components", scope.components.len()));
            }
        }
        ui.separator();
        egui::ComboBox::from_label("Strategy")
            .selected_text(match self.spec.strategy {
                Strategy::Default => "Default",
                Strategy::GloballyOptimizedMain => "Globally Optimized Main",
                Strategy::Orthogonal => "General Orthogonal",
                Strategy::ViaMiser => "Via Miser",
            })
            .show_ui(ui, |ui| {
                for (v, title) in [
                    (Strategy::Default, "Default"),
                    (Strategy::GloballyOptimizedMain, "Globally Optimized Main"),
                    (Strategy::ViaMiser, "Via Miser"),
                    (Strategy::Orthogonal, "General Orthogonal"),
                ] {
                    ui.selectable_value(&mut self.spec.strategy, v, title);
                }
            });
        ui.horizontal(|ui| {
            ui.label("Search grid");
            ui.add(
                egui::DragValue::new(&mut self.spec.grid_um)
                    .range(50..=2000)
                    .suffix(" µm"),
            );
            ui.label("Vias per path");
            ui.add(egui::DragValue::new(&mut self.spec.max_vias).range(0..=8));
        });
        ui.horizontal(|ui| {
            ui.label("Passes");
            ui.add(egui::DragValue::new(&mut self.spec.passes).range(1..=8));
            ui.label("Search limit");
            ui.add(
                egui::DragValue::new(&mut self.spec.max_nodes)
                    .range(1..=250000)
                    .speed(500)
                    .suffix(" nodes"),
            );
        });
        if self.spec.strategy == Strategy::GloballyOptimizedMain {
            ui.small(if self.spec.passes == 1 {
                "One pass only. Increase Passes to negotiate conflicts."
            } else {
                "Later passes may move routes created during this run."
            });
        }
        ui.checkbox(&mut self.spec.cleanup, "Cleanup routes");
        ui.small("All pre-routes protected. Route differential pairs separately.");
        egui::CollapsingHeader::new(format!(
            "Signal layers · {} enabled",
            self.spec.layers.len()
        ))
        .id_salt("batch_layer_selection")
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("batch_layers")
                .max_height(115.)
                .show(ui, |ui| {
                    for l in p.board.layers().into_iter().filter(|l| p.board.signal(*l)) {
                        let mut enabled = self.spec.layers.contains(&l);
                        if ui.checkbox(&mut enabled, p.board.title(l)).changed() {
                            if enabled {
                                self.spec.layers.push(l)
                            } else {
                                self.spec.layers.retain(|k| *k != l)
                            }
                        }
                    }
                });
        });
        if !p.board.routing.import_notes.is_empty() {
            ui.collapsing("Review imported rule limitations", |ui| {
                for note in &p.board.routing.import_notes {
                    ui.label(note);
                }
            });
        }
        if self.spec != old {
            self.job = None
        }
    }
    fn controls(&mut self, ui: &mut egui::Ui, s: &ProjectState) -> bool {
        let busy = self
            .job
            .as_ref()
            .is_some_and(|j| !j.status.lock().unwrap().finished);
        ui.add_enabled_ui(!busy, |ui| self.settings(ui, s));
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !busy && self.ready(),
                    egui::Button::new("Route All in Scope"),
                )
                .clicked()
            {
                self.job = Some(Job::batch(s.clone(), self.rev, self.spec.clone()))
            }
            if ui.button("Reset").clicked() {
                self.job = None
            }
        });
        let Some(job) = &self.job else { return false };
        let status = job.status.lock().unwrap();
        if !status.finished {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
            if let Some(u) = &status.routing {
                if u.pass == 0 {
                    ui.label("Checking board and scope…");
                } else {
                    ui.label(format!(
                        "Pass {} · {} · {} routed",
                        u.pass, u.net, u.completed
                    ));
                    ui.add(
                        egui::ProgressBar::new(u.done as f32 / u.total.max(1) as f32)
                            .show_percentage(),
                    );
                }
            }
            let paused = status.paused;
            drop(status);
            ui.horizontal(|ui| {
                if ui.button(if paused { "Resume" } else { "Pause" }).clicked() {
                    job.pause(!paused)
                }
                if ui
                    .button("Stop")
                    .on_hover_text("Keep completed paths for review")
                    .clicked()
                {
                    job.stop()
                }
                if ui.button("Cancel").clicked() {
                    job.cancel()
                }
            });
            return false;
        }
        if let Some(err) = &status.error {
            ui.colored_label(Color32::YELLOW, err);
        }
        let Some(r) = &status.batch else { return false };
        ui.separator();
        ui.strong(format!(
            "{} · {} of {} connected",
            if r.stopped { "Stopped" } else { "Preview" },
            r.completed,
            r.requested
        ));
        ui.label(format!(
            "{:.2} mm · {} vias · {} bends",
            r.length_mm,
            r.vias.len(),
            r.bends
        ));
        if let Some(m) = &r.optimization {
            ui.small(format!(
                "{} recovered · {} displaced · {} optimized · {} vias saved",
                m.recovered, m.displaced, m.optimized, m.vias_saved
            ))
            .on_hover_text(format!(
                "{} estimated bottlenecks · {} conflicts · {} rollbacks",
                m.bottlenecks, m.conflicts, m.rollbacks
            ));
        }
        ui.small(format!(
            "{} {} · {:.2} s · {} initial board findings",
            r.passes,
            if r.passes == 1 { "pass" } else { "passes" },
            r.elapsed_ms as f64 / 1000.,
            r.baseline_findings
        ));
        if !r.remaining.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("batch_left")
                .max_height(135.)
                .show(ui, |ui| {
                    for item in &r.remaining {
                        ui.colored_label(
                            Color32::YELLOW,
                            format!(
                                "{} · {}",
                                item.name,
                                item.reason.as_deref().unwrap_or("Open")
                            ),
                        );
                    }
                });
        }
        ui.add_enabled(
            !r.proposals.is_empty(),
            egui::Button::new(if r.remaining.is_empty() {
                "Apply reviewed routes"
            } else {
                "Apply partial result"
            }),
        )
        .clicked()
    }
}

impl DesktopApp {
    pub(super) fn batch_menu(&mut self, ui: &mut egui::Ui) {
        for (target, title) in MODES {
            if ui.button(title).clicked() {
                ui.close();
                self.reset_editor_interaction();
                let (Some(s), Some(rev)) = (&self.state, self.revision) else {
                    return;
                };
                let mut scope = Scope::default();
                if matches!(target, Target::On | Target::Between) {
                    scope.components = s
                        .pcb
                        .components
                        .iter()
                        .filter(|c| self.selection.ids.contains(&c.id))
                        .map(|c| c.id)
                        .collect();
                    scope.between = target == Target::Between;
                }
                let layers = s
                    .pcb
                    .board
                    .layers()
                    .into_iter()
                    .filter(|l| s.pcb.board.signal(*l))
                    .collect();
                self.batch = Some(Panel {
                    rev,
                    spec: Request {
                        scope,
                        layers,
                        ..Default::default()
                    },
                    job: None,
                    target,
                    first: None,
                });
            }
        }
        if let Some(e) = &mut self.batch
            && let Some(job) = &e.job
        {
            let paused = job.status.lock().unwrap().paused;
            if ui.button(if paused { "Resume" } else { "Pause" }).clicked() {
                job.pause(!paused);
                ui.close()
            }
            if ui.button("Stop").clicked() {
                job.stop();
                ui.close()
            }
            if ui.button("Reset").clicked() {
                e.job = None;
                ui.close()
            }
        }
    }
    pub(super) fn batch_window(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.batch.take() else {
            return;
        };
        if self.tab != Tab::Pcb || Some(e.rev) != self.revision {
            self.status = "Auto Route expired · reopen to recheck".into();
            return;
        }
        let Some(s) = &self.state else { return };
        let mut open = true;
        let mut apply = false;
        egui::Window::new("Auto Route · Routing Strategies")
            .default_pos([22., 98.])
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(328.);
                apply = e.controls(ui, s);
            });
        if apply {
            let proposals = e
                .job
                .as_ref()
                .unwrap()
                .status
                .lock()
                .unwrap()
                .batch
                .as_ref()
                .unwrap()
                .proposals
                .clone();
            if self.execute_result(Command::ApplyRouteBatch { proposals }) {
                self.status = "Auto Route applied · Ctrl+Z to undo".into()
            }
        } else if open {
            self.batch = Some(e)
        }
    }
    pub(super) fn batch_canvas(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        s: &ProjectState,
        v: &View,
    ) -> bool {
        if self.batch.is_none() {
            return false;
        }
        let p = ui.painter_at(v.rect);
        p.rect_filled(v.rect, 0., self.workspace_color);
        self.paint_board(&p, s, v, &self.selection, self.grid, false);
        self.paint_rooms(&p, s, v);
        draw_pcb_components(&p, s, v, &self.selection, self.pcb_options());
        let e = self.batch.as_mut().unwrap();
        let scope = &mut e.spec.scope;
        let busy = e
            .job
            .as_ref()
            .is_some_and(|j| !j.status.lock().unwrap().finished);
        if let Some(pos) = response.hover_pos()
            && !busy
            && matches!(e.target, Target::Net | Target::Area | Target::Connection)
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            if let Some(first) = e.first {
                p.rect_stroke(
                    Rect::from_two_pos(v.screen(first), pos),
                    0.,
                    Stroke::new(1., Color32::LIGHT_BLUE),
                    egui::StrokeKind::Inside,
                );
            }
            if response.clicked() {
                if e.target == Target::Area {
                    let q = v.native(pos, self.grid);
                    if let Some(a) = e.first.take() {
                        if a.x != q.x && a.y != q.y {
                            scope.area = vec![a, Point::new(q.x, a.y), q, Point::new(a.x, q.y)]
                        }
                    } else {
                        scope.area.clear();
                        e.first = Some(q)
                    }
                    e.job = None;
                } else if let Some(&(id, a, b)) = self
                    .ratsnest
                    .iter()
                    .filter(|c| !self.hidden_connections.contains(&c.0))
                    .filter(|c| guided::hit(v.screen(c.1), v.screen(c.2), pos) < 7.)
                    .min_by(|x, y| {
                        guided::hit(v.screen(x.1), v.screen(x.2), pos).total_cmp(&guided::hit(
                            v.screen(y.1),
                            v.screen(y.2),
                            pos,
                        ))
                    })
                {
                    scope.nets = vec![id];
                    if e.target == Target::Connection
                        && let Some(n) = s.pcb.nets.iter().find(|n| n.id == id)
                    {
                        scope.connection = Graph::build(s, n)
                            .connections
                            .iter()
                            .find(|c| c.start.position == a && c.end.position == b)
                            .map(|c| [c.start.id, c.end.id]);
                    }
                    e.job = None;
                }
            }
        }
        if scope.area.len() == 4 {
            p.rect_stroke(
                Rect::from_two_pos(v.screen(scope.area[0]), v.screen(scope.area[2])),
                0.,
                Stroke::new(2., Color32::LIGHT_BLUE),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(job) = &e.job
            && let Some(r) = &job.status.lock().unwrap().batch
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
            for h in &r.vias {
                let q = v.screen(h.position);
                p.circle_filled(
                    q,
                    (h.diameter as f32 * v.camera.scale / NATIVE_PER_MM / 2.).max(3.),
                    Color32::LIGHT_GRAY,
                );
                p.circle_filled(q, 2., Color32::BLACK);
            }
        }
        true
    }
}
