use super::render3d::{Camera, Frame, canvas};
use super::*;
use eda_engine::{
    library::authoring::length,
    mechanical::{self as mech, Layer, Placement, Scene, Surface, V},
};
use eda_model::schematic::StepModel;
use std::sync::mpsc::Receiver;

#[derive(Default)]
pub(super) struct View3d {
    pub gpu: Option<eframe::egui_wgpu::RenderState>,
    pub active: bool,
    revision: Option<ProjectRevision>,
    scene: Option<Scene>,
    pending: Option<Receiver<Result<Scene, String>>>,
    frame: Option<Frame>,
    camera: Camera,
    variant: Option<Id>,
    rules: V,
    filter: String,
    only_missing: bool,
    measure: bool,
    points: Vec<V>,
    editor: Option<BodyEditor>,
    message: String,
}
fn export(s: &ProjectState, scene: &Scene) -> String {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("STEP", &["step", "stp"])
        .set_file_name("assembly.step")
        .save_file()
    else {
        return "Export cancelled".into();
    };
    match scene.step(s).and_then(|(data, approx)| {
        std::fs::write(&path, data)?;
        Ok(approx)
    }) {
        Ok(a) => format!(
            "Saved {} · {} missing · {} faceted bodies",
            path.display(),
            scene.missing(),
            a.len()
        ),
        Err(e) => e.to_string(),
    }
}
impl DesktopApp {
    pub(super) fn mechanical_view(&mut self, ui: &mut egui::Ui) {
        let (Some(s), Some(rev)) = (&self.state, self.revision) else {
            return;
        };
        let v = &mut self.mechanical;
        if v.revision != Some(rev) {
            v.rules = mech::rules(s);
            v.frame = None;
            v.scene = None;
            v.points.clear();
            v.revision = Some(rev);
            if v.variant
                .is_some_and(|id| !s.manifest.variants.contains_key(&id))
            {
                v.variant = None
            }
            let (tx, rx) = std::sync::mpsc::channel();
            v.pending = Some(rx);
            let state = s.clone();
            let variant = v.variant;
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(Scene::build(&state, variant).map_err(|e| e.to_string()));
                ctx.request_repaint();
            });
        }
        if let Some(rx) = &v.pending {
            match rx.try_recv() {
                Ok(Ok(scene)) => v.scene = Some(scene),
                Ok(Err(e)) => v.message = e,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.spinner();
                    ui.label("Building board and component models…");
                    return;
                }
                Err(_) => v.message = "Could not build 3D scene".into(),
            }
            v.pending = None;
        }
        let Some(scene) = &v.scene else {
            ui.label(&v.message);
            if ui.button("2D Layout Mode").clicked() {
                v.active = false
            }
            return;
        };
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button("2D   2").clicked() {
                v.active = false
            }
            if ui.button("Fit").clicked() {
                v.camera.pan = Vec2::ZERO;
                v.camera.zoom = 1.
            }
            for (name, tilt) in [
                ("Top", 0.),
                ("Bottom", std::f64::consts::PI),
                ("Front", std::f64::consts::FRAC_PI_2),
            ] {
                if ui.button(name).clicked() {
                    v.camera.tilt = tilt;
                    v.camera.yaw = 0.
                }
            }
            ui.toggle_value(&mut v.camera.perspective, "Perspective");
            if ui
                .toggle_value(&mut v.measure, "Measure   Ctrl+M")
                .changed()
            {
                v.points.clear()
            }
            ui.menu_button("Layers", |ui| {
                for (flag, label) in v.camera.show.iter_mut().zip([
                    "Board",
                    "Copper",
                    "Solder mask",
                    "Silkscreen",
                    "Components",
                ]) {
                    ui.checkbox(flag, label);
                }
                if let Some(frame) = &v.frame {
                    ui.separator();
                    ui.small(frame.renderer_name());
                }
            });
            if ui.button("Export STEP…").clicked() {
                v.message = export(s, scene)
            }
        });
        ui.horizontal_wrapped(|ui| {
            let before = v.variant;
            egui::ComboBox::from_id_salt("3d_variant")
                .selected_text(
                    v.variant
                        .and_then(|id| s.manifest.variants.get(&id))
                        .map_or("Base design", |x| &x.name),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut v.variant, None, "Base design");
                    for (id, var) in eda_engine::variants::sorted(s) {
                        ui.selectable_value(&mut v.variant, Some(id), &var.name);
                    }
                });
            if v.variant != before {
                v.revision = None
            }
            let selected = scene.parts.iter().find(|p| self.selection.contains(p.id));
            ui.menu_button(
                format!("{}  ▾", selected.map_or("Components", |p| &p.name)),
                |ui| {
                    ui.text_edit_singleline(&mut v.filter);
                    ui.checkbox(&mut v.only_missing, "Missing models only");
                    egui::ScrollArea::vertical()
                        .max_height(310.)
                        .show(ui, |ui| {
                            for p in &scene.parts {
                                let text = format!(
                                    "{}   {}   {}",
                                    p.name,
                                    p.package,
                                    if p.fitted { &p.model } else { "DNP" }
                                );
                                if (!v.only_missing || p.fitted && p.bounds.is_none())
                                    && text.to_lowercase().contains(&v.filter.to_lowercase())
                                    && ui.button(text).clicked()
                                {
                                    self.selection.replace(Some(p.id));
                                    ui.close();
                                }
                            }
                        });
                },
            );
            if let Some(p) = selected {
                if ui.button("3D Body…").clicked() {
                    v.editor = Some(BodyEditor::new(
                        p.footprint,
                        mech::linked(s, p.footprint).cloned(),
                        rev,
                    ));
                }
                ui.label(if p.fitted { &p.model } else { "Not fitted" });
            }
            ui.menu_button(
                format!(
                    "Checks · {} missing · {} warnings",
                    scene.missing(),
                    scene.issues.len()
                ),
                |ui| {
                    ui.label("Mechanical checks · mm · zero disables a limit");
                    for (r, name) in
                        v.rules
                            .iter_mut()
                            .zip(["Thickness", "Max height", "Clearance"])
                    {
                        ui.horizontal(|ui| {
                            ui.label(name);
                            ui.add(egui::DragValue::new(r).speed(0.01).range(0.0..=10000.0));
                        });
                    }
                    if ui.button("Apply rules").clicked() {
                        let [thickness_um, height_um, clearance_um] =
                            v.rules.map(|v| (v * 1000.).round() as u32);
                        action = Some(Command::MechanicalRules {
                            thickness_um,
                            height_um,
                            clearance_um,
                        });
                        ui.close()
                    }
                    ui.separator();
                    ui.label("Bounding boxes · inspect possible conflicts");
                    egui::ScrollArea::vertical()
                        .max_height(280.)
                        .show(ui, |ui| {
                            for issue in &scene.issues {
                                ui.label(issue);
                            }
                            for p in scene
                                .parts
                                .iter()
                                .filter(|p| p.fitted && p.bounds.is_none())
                            {
                                if ui
                                    .button(format!("{} · {} · {}", p.name, p.package, p.model))
                                    .clicked()
                                {
                                    self.selection.replace(Some(p.id));
                                    ui.close()
                                }
                            }
                        });
                },
            );
        });
        if !v.message.is_empty() {
            ui.label(&v.message);
        }
        if v.measure {
            if let [a, b] = v.points.as_slice() {
                let d = distance(*a, *b);
                ui.label(format!("Distance {d:.3} mm     ΔX {:.3}    ΔY {:.3}    ΔZ {:.3}    ·    Click to start again",b[0]-a[0],b[1]-a[1],b[2]-a[2]));
            } else {
                ui.label("Pick two visible surfaces · Esc to finish");
            }
        } else {
            ui.small("Shift + right drag to rotate   ·   Right drag to pan   ·   Ctrl + wheel to zoom   ·   Select a component to edit its body");
        }
        v.camera.selected = self.selection.single();
        let r = canvas(
            ui,
            &mut v.camera,
            &mut v.frame,
            scene.bounds,
            &scene.surfaces,
            ui.available_size().max(Vec2::splat(1.)),
            v.gpu.as_ref(),
        );
        if v.measure {
            r.clone().on_hover_cursor(egui::CursorIcon::Crosshair);
            if r.secondary_clicked() {
                v.points.clear();
                v.measure = false
            }
        }
        let f = v.frame.as_ref().unwrap();
        if r.clicked()
            && let Some(p) = r.interact_pointer_pos()
        {
            let hit = f.pick(r.rect, p, &scene.surfaces);
            if v.measure {
                if let Some((pt, _)) = hit {
                    if v.points.len() == 2 {
                        v.points.clear()
                    }
                    v.points.push(pt)
                }
            } else {
                self.selection.replace(hit.and_then(|(_, id)| id))
            }
        }
        let paint = ui.painter().with_clip_rect(r.rect);
        let marks = v
            .points
            .iter()
            .map(|&p| f.project(r.rect, p))
            .collect::<Vec<_>>();
        for &p in &marks {
            paint.circle_filled(p, 4., Color32::YELLOW);
        }
        if let [a, b] = marks.as_slice() {
            paint.line_segment([*a, *b], Stroke::new(2., Color32::YELLOW));
        }
        if let Some(c) = s
            .pcb
            .components
            .iter()
            .find(|c| self.selection.contains(c.id))
        {
            let pt = f.project(
                r.rect,
                [
                    length(c.position.x),
                    length(c.position.y),
                    if c.bottom { -scene.rules[0] } else { 0. },
                ],
            );
            paint.circle_stroke(pt, 8., Stroke::new(1.5, Color32::YELLOW));
            paint.text(
                pt + Vec2::splat(9.),
                egui::Align2::LEFT_TOP,
                &c.designator,
                egui::FontId::proportional(15.),
                Color32::YELLOW,
            );
        }
        if let Some(editor) = &mut v.editor {
            if editor.rev != rev {
                v.message = "Project changed. Reopen 3D Body to edit the latest revision.".into();
                v.editor = None;
            } else if let Some(fp) = s.footprints.footprints.iter().find(|f| f.id == editor.fp) {
                let mut open = true;
                egui::Window::new("3D Body")
                    .open(&mut open)
                    .default_width(480.)
                    .show(ui.ctx(), |ui| {
                        ui.label(format!(
                            "{} · affects all placements of this footprint",
                            fp.name
                        ));
                        editor.edit(ui, fp);
                        if ui.button("Apply to Footprint").clicked() {
                            action = Some(Command::SetStepModel {
                                footprint: fp.id,
                                model: editor.model.clone(),
                            })
                        }
                    });
                if !open {
                    v.editor = None
                }
            }
        }
        if let Some(cmd) = action
            && self.execute_result(cmd)
        {
            self.mechanical.editor = None;
            self.mechanical.message = "Mechanical changes applied · Save All to keep".into()
        }
    }
    pub(super) fn measure_3d(&mut self) {
        self.mechanical.measure = true;
        self.mechanical.points.clear()
    }
    pub(super) fn mode(&mut self, on: bool) {
        self.mechanical.active = on;
        if !on {
            self.mechanical.editor = None;
            self.mechanical.measure = false;
            self.mechanical.points.clear()
        }
    }
    pub(super) fn mechanical_keys(&mut self, ui: &egui::Ui) -> bool {
        if self.tab != Tab::Pcb {
            return false;
        }
        if ui.ctx().text_edit_focused() {
            return self.mechanical.active;
        }
        if self.mechanical.editor.is_some() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.mechanical.editor = None
            }
            return true;
        }
        for (key, on) in [(egui::Key::Num3, true), (egui::Key::Num2, false)] {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                self.mode(on);
                return true;
            }
        }
        if self.mechanical.active {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Z)) {
                let show = &mut self.mechanical.camera.show[Layer::Body as usize];
                *show = !*show;
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::M)) {
                self.measure_3d()
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.mechanical.measure = false;
                self.mechanical.points.clear()
            }
        }
        self.mechanical.active
    }
    pub(super) fn export_step(&mut self) {
        if let Some(s) = &self.state {
            let variant = if self.mechanical.active {
                self.mechanical.variant
            } else {
                s.output_job.variant_id
            };
            self.status = match Scene::build(s, variant) {
                Ok(scene) => export(s, &scene),
                Err(e) => e.to_string(),
            };
        }
    }
}
fn distance(a: V, b: V) -> f64 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f64>()
        .sqrt()
}
pub(super) struct BodyEditor {
    fp: Id,
    rev: ProjectRevision,
    pub model: Option<StepModel>,
    camera: Camera,
    frame: Option<Frame>,
    pad: usize,
    anchor: Option<V>,
    error: String,
}
impl BodyEditor {
    pub fn new(fp: Id, model: Option<StepModel>, rev: ProjectRevision) -> Self {
        Self {
            fp,
            model,
            rev,
            camera: Camera::default(),
            frame: None,
            pad: 0,
            anchor: None,
            error: String::new(),
        }
    }
    pub fn edit(&mut self, ui: &mut egui::Ui, fp: &eda_model::Footprint) {
        ui.horizontal(|ui| {
            if ui.button("Load STEP…").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("STEP", &["step", "stp"])
                    .pick_file()
            {
                match mech::read(&path).and_then(|m| mech::decode(&m).map(|_| m)) {
                    Ok(m) => {
                        self.model = Some(m);
                        self.frame = None;
                        self.anchor = None;
                        self.error.clear()
                    }
                    Err(e) => self.error = e.to_string(),
                }
            }
            if ui.button("Revert to library body").clicked() {
                self.model = None;
                self.frame = None;
                self.error.clear()
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.error);
        }
        let Some(m) = &mut self.model else { return };
        ui.label(&m.name);
        let model = match mech::decode(m) {
            Ok(m) => m,
            Err(e) => {
                ui.label(e.to_string());
                return;
            }
        };
        let mut p = Placement::parse(&m.placement).unwrap_or_default();
        let old = p;
        for (row, fields) in [
            ("Offset mm", &mut p.offset),
            ("Rotation °", &mut p.rotation),
        ] {
            ui.horizontal(|ui| {
                ui.label(row);
                for (axis, x) in ["X", "Y", "Z"].into_iter().zip(fields) {
                    ui.label(axis);
                    ui.add(egui::DragValue::new(x).speed(0.1));
                }
            });
        }
        let points = || model.solids.iter().flatten().flatten().copied();
        let b = mech::bounds(points().map(|v| p.apply(v)));
        ui.horizontal_wrapped(|ui| {
            if ui.button("Seat lowest face").clicked() {
                p.offset[2] -= b[0][2]
            }
            if ui.button("Center XY").clicked() {
                for (i, x) in p.offset[..2].iter_mut().enumerate() {
                    *x -= (b[0][i] + b[1][i]) * 0.5
                }
            }
            if !fp.pads.is_empty() && ui.button("Center on pads").clicked() {
                let pads = mech::bounds(
                    fp.pads
                        .iter()
                        .map(|pad| [length(pad.position.x), length(pad.position.y), 0.]),
                );
                for (i, x) in p.offset[..2].iter_mut().enumerate() {
                    *x += (pads[0][i] + pads[1][i] - b[0][i] - b[1][i]) * 0.5;
                }
            }
            if ui.button("Reset").clicked() {
                p = Placement::default();
                self.camera = Camera::default()
            }
        });
        if !fp.pads.is_empty() {
            self.pad = self.pad.min(fp.pads.len() - 1);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("align_pad")
                    .selected_text(format!("Pad {}", fp.pads[self.pad].number))
                    .show_ui(ui, |ui| {
                        for (i, pad) in fp.pads.iter().enumerate() {
                            ui.selectable_value(&mut self.pad, i, &pad.number);
                        }
                    });
                if ui
                    .add_enabled(
                        self.anchor.is_some(),
                        egui::Button::new("Snap vertex to pad XY"),
                    )
                    .clicked()
                    && let Some(v) = self.anchor
                {
                    let a = p.apply(v);
                    let target = fp.pads[self.pad].position;
                    p.offset[0] += length(target.x) - a[0];
                    p.offset[1] += length(target.y) - a[1];
                }
            });
        }
        if old != p {
            m.placement = serde_json::to_string(&p).unwrap();
            self.frame = None
        }
        ui.small(
            "Pick a model vertex for alignment · Drag to rotate · Gold crosses mark pad centers",
        );
        let pads = fp
            .pads
            .iter()
            .map(|pad| [length(pad.position.x), length(pad.position.y), 0.])
            .collect::<Vec<_>>();
        let bounds = mech::bounds(
            points()
                .map(|x| {
                    Placement {
                        offset: [0.; 3],
                        ..p
                    }
                    .apply(x)
                })
                .chain(pads.iter().copied()),
        );
        let surf = Surface {
            owner: None,
            layer: Layer::Body,
            triangles: model
                .solids
                .iter()
                .flatten()
                .map(|t| t.map(|x| p.apply(x)))
                .collect(),
        };
        let r = canvas(
            ui,
            &mut self.camera,
            &mut self.frame,
            bounds,
            &[surf],
            Vec2::new(ui.available_width(), 245.),
            None,
        );
        let f = self.frame.as_ref().unwrap();
        let paint = ui.painter().with_clip_rect(r.rect);
        for pad in pads {
            let a = f.project(r.rect, pad);
            for d in [Vec2::X, Vec2::Y] {
                paint.line_segment([a - d * 5., a + d * 5.], Stroke::new(1.5, Color32::GOLD));
            }
        }
        if r.clicked()
            && let Some(pos) = r.interact_pointer_pos()
            && let Some((world, _)) = f.pick(r.rect, pos, &[])
        {
            let dist = |v: V| distance(p.apply(v), world);
            self.anchor = points().min_by(|a, b| dist(*a).total_cmp(&dist(*b)))
        }
        if let Some(v) = self.anchor {
            paint.circle_stroke(
                f.project(r.rect, p.apply(v)),
                5.,
                Stroke::new(2., Color32::LIGHT_GREEN),
            );
        }
    }
}
