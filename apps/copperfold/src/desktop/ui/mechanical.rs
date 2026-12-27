pub(super) mod bodies;
mod checks;
mod measurement;
use super::render3d::{Camera, Frame, canvas};
use super::*;
use crate::desktop::surface;
use eda_engine::{
    library::authoring::length,
    mechanical::{self as mech, Layer, Placement, Scene, Surface, V},
};
use eda_model::schematic::StepModel;
use measurement::{Measurement, Mode};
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
    pub navigation: render3d::Navigation,
    variant: Option<Id>,
    rules: V,
    filter: String,
    only_missing: bool,
    picked: Option<(Id, usize)>,
    measure: Measurement,
    visible: [bool; 5],
    editor: Option<BodyEditor>,
    tools: bodies::Tools,
    rule_editor: Option<checks::Rules>,
    witness: Option<usize>,
    skip_free: bool,
    message: String,
}
impl View3d {
    pub(super) fn pending_edit(&self) -> bool {
        self.editor.is_some() || self.tools.busy() || self.rule_editor.is_some()
    }
}
// Scroll the form alone. Keep Apply and Cancel outside the scroll viewport
// even when desktop scaling leaves less space than the expanded sections.
fn form(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .max_height((ui.available_height() - 38.).max(60.))
        .show(ui, contents);
    ui.separator();
}
fn export(s: &ProjectState, scene: &Scene, skip_free: bool) -> String {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("STEP", &["step", "stp"])
        .set_file_name("assembly.step")
        .save_file()
    else {
        return "Export cancelled".into();
    };
    match scene.step_options(s, skip_free).and_then(|(data, approx)| {
        mech::save_new(&path, &data)?;
        Ok(approx)
    }) {
        Ok(a) => format!(
            "Saved {} · {} · {}",
            path.display(),
            scene.export_details(a.len(), skip_free),
            mech::STEP_LIMITS
        ),
        Err(e) => e.to_string(),
    }
}
fn body_status(p: &mech::Part) -> String {
    if !p.fitted {
        "DNP".into()
    } else if p.preview_only {
        format!("Surface preview ×{} · {}", p.previews(), p.model)
    } else {
        p.model.clone()
    }
}
fn body_details(ui: &mut egui::Ui, p: &mech::Part) {
    for body in &p.bodies {
        ui.label(format!(
            "#{} {} · {} · opacity {}",
            body.number, body.name, body.disposition, body.opacity
        ));
        if let Some(note) = &body.note {
            ui.label(note);
        }
        if body.preview_only {
            ui.label(format!(
                "{} faces · no solid clearance or STEP export",
                body.surface_faces
            ));
        }
        if let Some(error) = &body.error {
            ui.label(error);
        }
        if let Some([low, high]) = body.bounds {
            ui.label(format!("XYZ mm · {low:.3?} to {high:.3?}"));
        }
    }
}
fn component_menu(
    ui: &mut egui::Ui,
    label: &str,
    scene: &Scene,
    filter: &mut String,
    only_missing: &mut bool,
) -> Option<Id> {
    let mut picked = None;
    egui::containers::menu::MenuButton::new(format!("{label}  ▾"))
        .config(
            egui::containers::menu::MenuConfig::new()
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
        )
        .ui(ui, |ui| {
            ui.add(egui::TextEdit::singleline(filter).hint_text("Search components"));
            ui.checkbox(only_missing, "Missing models only");
            let query = filter.to_lowercase();
            egui::ScrollArea::vertical()
                .max_height(310.)
                .show(ui, |ui| {
                    for p in &scene.parts {
                        let text = format!("{}   {}   {}", p.name, body_status(p), p.package);
                        if (!*only_missing || p.missing())
                            && text.to_lowercase().contains(&query)
                            && ui
                                .add(egui::Button::new(text).wrap())
                                .on_hover_ui(|ui| body_details(ui, p))
                                .clicked()
                        {
                            picked = Some(p.id);
                            ui.close();
                        }
                    }
                });
        });
    picked
}
impl DesktopApp {
    pub(super) fn mechanical_view(&mut self, ui: &mut egui::Ui) {
        let (Some(s), Some(rev)) = (&self.state, self.revision) else {
            return;
        };
        let v = &mut self.mechanical;
        if v.revision != Some(rev) {
            v.witness = None;
            v.rules = mech::rules(s);
            v.frame = None;
            v.navigation.reset();
            v.scene = None;
            v.measure.invalidate();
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
                Ok(Ok(scene)) => {
                    if v.scene.is_none() && v.camera == Camera::default() {
                        v.navigation.fit = true;
                    }
                    v.scene = Some(scene);
                }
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
        if v.scene.is_none() {
            ui.label(&v.message);
            if ui.button("2D Layout Mode").clicked() {
                v.navigation.reset();
                v.measure.start(Mode::Off);
                v.active = false
            }
            return;
        }
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            if v.editor.is_some() {
                ui.disable();
            }
            if ui.button("2D   2").clicked() {
                v.navigation.reset();
                v.measure.start(Mode::Off);
                v.active = false
            }
            if ui.button("Fit").clicked() {
                v.fit();
            }
            for (label, o) in [
                ("Top", Top),
                ("Bottom", Bottom),
                ("Front", Front),
                ("Isometric", Isometric),
            ] {
                if ui.button(label).clicked() {
                    v.orient(o)
                }
            }
            ui.menu_button("Views", |ui| v.orientations(ui));
            egui::ComboBox::from_id_salt("3d_projection")
                .selected_text(if v.camera.perspective {
                    "Perspective"
                } else {
                    "Orthographic"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut v.camera.perspective, false, "Orthographic");
                    ui.selectable_value(&mut v.camera.perspective, true, "Perspective");
                })
                .response
                .on_hover_text("Projection · independent of view orientation");
            v.measure.toolbar(ui);
            ui.menu_button("Layers", |ui| {
                v.layers(ui);
                if let Some(frame) = &v.frame {
                    ui.separator();
                    ui.small(frame.renderer_name());
                }
            });
            if !s.pcb.board.assembly.bodies.is_empty() {
                if ui.button("3D Models…").clicked() {
                    v.tools.list = true
                }
                ui.checkbox(&mut v.skip_free, "Skip Free");
            }
            if ui.button("Export STEP…").clicked() {
                v.message = export(s, v.scene.as_ref().unwrap(), v.skip_free)
            }
        });
        let scene = v.scene.as_ref().unwrap();
        ui.horizontal_wrapped(|ui| {
            if v.editor.is_some() {
                ui.disable();
            }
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
            if let Some(id) = component_menu(
                ui,
                selected.map_or("Components", |p| &p.name),
                scene,
                &mut v.filter,
                &mut v.only_missing,
            ) {
                self.selection.replace(Some(id));
                v.picked = None;
            }
            if let Some(p) = selected {
                if let Some(b) = s.pcb.board.assembly.bodies.iter().find(|b| b.id == p.id) {
                    if ui.button("Properties…").clicked() {
                        v.tools.open(b, rev, &self.client.record.manifest_path)
                    }
                } else if ui.button("3D Body…").clicked() {
                    let mut editor =
                        BodyEditor::new(p.footprint, mech::linked(s, p.footprint).cloned(), rev);
                    if editor.model.is_some() && !p.bodies.is_empty() {
                        editor.decoded = Some(p.bodies.clone());
                    }
                    editor.index = v
                        .picked
                        .filter(|(id, _)| *id == p.id)
                        .map_or(0, |(_, index)| index);
                    v.editor = Some(editor);
                }
                if let Some((_, index)) = v.picked.filter(|(id, _)| *id == p.id)
                    && let Some(b) = p.bodies.get(index)
                {
                    ui.strong(format!("#{} {} · {}", b.number, b.name, b.disposition));
                }
                ui.label(body_status(p))
                    .on_hover_ui(|ui| body_details(ui, p));
            }
            egui::containers::menu::MenuButton::new(format!(
                "Checks · {} missing · {} previews · {} warnings",
                scene.missing(),
                scene.previews().count(),
                scene.issues.len()
            ))
            .config(
                egui::containers::menu::MenuConfig::new()
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
            )
            .ui(ui, |ui| {
                ui.set_max_width(420.);
                if ui.button("Component Clearance…").clicked() {
                    v.rule_editor = Some(checks::Rules::new(s, rev));
                    ui.close();
                }
                ui.label("Global checks · mm · zero permits contact");
                for (r, name) in v
                    .rules
                    .iter_mut()
                    .zip(["Thickness", "Max height", "Clearance"])
                {
                    ui.horizontal(|ui| {
                        ui.label(name);
                        if name == "Thickness" && !s.pcb.board.stack.is_empty() {
                            ui.label(format!("{:.3} · Layer Stack Manager", scene.rules[0]));
                        } else {
                            ui.add(egui::DragValue::new(r).speed(0.01).fixed_decimals(3));
                        }
                    });
                }
                let valid = (0.01..=50.).contains(&v.rules[0])
                    && v.rules[1..].iter().all(|v| (0.0..=10000.).contains(v));
                if !valid {
                    ui.colored_label(Color32::LIGHT_RED, "Thickness 0.01–50, limits 0–10000 mm");
                }
                if ui
                    .add_enabled(valid, egui::Button::new("Apply rules"))
                    .clicked()
                {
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
                let fitted = scene.parts.iter().filter(|p| p.fitted&&!p.free).count();
                let free=scene.parts.iter().filter(|p|p.free).count();
                ui.label(format!(
                    "{fitted} fitted · {free} free · {} with solids · {} with previews · {} missing",
                    scene.parts.iter().filter(|p| p.solids() > 0).count(),
                    scene.previews().count(),
                    scene.missing()
                ));
                ui.label(format!(
                    "{} STEP attachments · {} placements in assembly",
                    scene.attachments(),
                    scene.parts.iter().map(|p| p.bodies.len()).sum::<usize>()
                ));
                ui.label("Unmatched pairs use boxes · board penetration not checked");
                ui.small(format!(
                    "{} scoped pairs · {} DNP · H / V measured vs required in mm",
                    scene.checks.len(),
                    scene.parts.iter().filter(|p| !p.fitted).count()
                ));
                let hidden = scene.parts.iter().map(mech::Part::hidden).sum::<usize>();
                if hidden > 0 {
                    ui.label(format!(
                        "{hidden} hidden bodies excluded from checks and STEP · incomplete coverage"
                    ));
                }
                if scene.previews().next().is_some() {
                    ui.label(
                        "Incomplete solid coverage · surface previews omitted from STEP export",
                    );
                }
                egui::ScrollArea::vertical()
                    .max_height(280.)
                    .show(ui, |ui| {
                        let mut pairs=scene.checks.iter().enumerate().collect::<Vec<_>>();
                        pairs.sort_by_key(|(_,c)|if c.result.starts_with("Violation"){0}else if c.witness.is_some(){1}else{2});
                        for (i,c) in pairs {
                            if ui.add(egui::Button::new(c.label()).wrap()).clicked() {
                                self.selection.replace(Some(c.ids[0]));
                                v.picked = None;
                                v.witness = Some(i);
                                v.navigation.fit = true;
                                ui.close()
                            }
                        }
                        for issue in &scene.issues {
                            ui.label(issue);
                        }
                        for p in scene.parts.iter().filter(|p| p.fitted) {
                            if ui
                                .add(
                                    egui::Button::new(format!(
                                        "{} · {} · {}",
                                        p.name,
                                        body_status(p),
                                        p.package
                                    ))
                                    .wrap(),
                                )
                                .clicked()
                            {
                                self.selection.replace(Some(p.id));
                                v.picked = None;
                                ui.close()
                            }
                            body_details(ui, p);
                        }
                    });
            });
        });
        if v.revision.is_none() {
            v.measure.invalidate();
            v.frame = None;
            ui.ctx().request_repaint();
            return;
        }
        if v.visible != v.camera.show {
            v.measure.invalidate();
            v.visible = v.camera.show;
        }
        if !v.message.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("mechanical-message")
                .max_height(70.)
                .show(ui, |ui| {
                    ui.label(&v.message);
                });
        }
        v.measure.status(ui);
        v.camera.selected = self.selection.single();
        v.camera.occurrence = v.editor.as_ref().map(|e| e.index).or_else(|| {
            v.picked
                .filter(|(id, _)| Some(*id) == v.camera.selected)
                .map(|(_, index)| index)
        });
        v.navigation.blocked = v.editor.is_some()
            || self.preferences_dialog.draft.is_some()
            || self.show_project_options;
        let r = canvas(
            ui,
            &mut v.camera,
            &mut v.frame,
            scene.bounds,
            &scene.surfaces,
            ui.available_size().max(Vec2::splat(1.)),
            &mut v.navigation,
            v.gpu.as_ref(),
        );
        let f = v.frame.as_ref().unwrap();
        if !v.navigation.blocked
            && !v.measure.interact(ui, &r, f, s, scene)
            && r.clicked()
            && let Some(p) = r.interact_pointer_pos()
        {
            v.picked = f.triangle(r.rect, p, &scene.surfaces).and_then(|(i, _)| {
                let surface = &scene.surfaces[i];
                Some((surface.owner?, surface.occurrence))
            });
            self.selection.replace(v.picked.map(|(id, _)| id));
        }
        let paint = ui
            .painter()
            .with_clip_rect(r.rect.intersect(ui.clip_rect()));
        for (index, c) in scene.checks.iter().enumerate() {
            if (v.witness == Some(index) || c.show_distances && c.result.starts_with("Violation"))
                && let Some(pair) = c.witness
            {
                let points = pair.map(|p| f.project(r.rect, p));
                let color = if c.result.starts_with("Violation") {
                    Color32::LIGHT_RED
                } else {
                    Color32::YELLOW
                };
                paint.line_segment(points, (2., color));
                for a in points {
                    paint.circle_stroke(a, 5., (1.5, color));
                }
                let label = paint.layout(
                    c.annotation(),
                    egui::FontId::proportional(14.),
                    color,
                    (r.rect.width() - 12.).clamp(60., 400.),
                );
                let hi = r.rect.max - label.size() - Vec2::splat(4.);
                let at = (points[0] + Vec2::splat(6.))
                    .min(hi)
                    .max(r.rect.min + Vec2::splat(4.));
                paint.rect_filled(
                    Rect::from_min_size(at, label.size()).expand(3.),
                    2.,
                    Color32::from_black_alpha(184),
                );
                paint.galley(at, label, color);
            }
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
                surface::tool("3D Body")
                    .open(&mut open)
                    .default_width(480.)
                    .vscroll(true)
                    .show(ui.ctx(), |ui| {
                        let affected = scene
                            .parts
                            .iter()
                            .filter(|p| p.footprint == fp.id)
                            .map(|p| p.name.as_str())
                            .collect::<Vec<_>>();
                        ui.label(format!(
                            "{} · affects {} placements",
                            fp.name,
                            affected.len()
                        ));
                        egui::ScrollArea::vertical().max_height(60.).show(ui, |ui| {
                            ui.label(affected.join(", "));
                        });
                        editor.edit(ui, fp, true);
                        if let Some(id) = v.camera.selected {
                            v.picked = Some((id, editor.index));
                        }
                        if editor.revert {
                            ui.strong("Apply restores every library occurrence and discards all draft changes.");
                        }
                        if ui
                            .add_enabled(
                                editor.pending.is_none() && editor.error.is_empty() && (editor.model.is_some() || editor.revert),
                                egui::Button::new("Apply to Footprint"),
                            )
                            .clicked()
                        {
                            action = Some(Command::SetStepModel {
                                footprint: fp.id,
                                model: if editor.revert { None } else { editor.model.clone() },
                            })
                        }
                    });
                if !open || ui.input(|i| i.pointer.secondary_clicked()) {
                    v.editor = None
                }
            }
        }
        if let Some(cmd) = action {
            if self.execute_result(cmd) {
                self.mechanical.editor = None;
                self.mechanical.message = "Mechanical changes applied · Save All to keep".into()
            } else if let Some(editor) = &mut self.mechanical.editor {
                editor.error.clone_from(&self.status);
            }
        }
    }
    pub(super) fn measure_3d(&mut self) {
        self.mechanical.measure.start(Mode::Object)
    }
    pub(super) fn vertex_3d(&mut self) {
        self.mechanical.measure.start(Mode::Vertex)
    }
    pub(super) fn mode(&mut self, on: bool) {
        if self.pcb_ui.outline.planning {
            self.pcb_ui.outline.planning = false;
            self.reset_editor_interaction();
        }
        self.mechanical.navigation.reset();
        self.mechanical.active = on;
        if !on {
            self.mechanical.navigation.transfer = None;
            self.mechanical.editor = None;
            self.mechanical.measure.start(Mode::Off)
        }
    }
    pub(super) fn mechanical_keys(&mut self, ui: &egui::Ui) -> bool {
        if self.tab != Tab::Pcb {
            return false;
        }
        if ui.ctx().text_edit_focused()
            || egui::Popup::is_any_open(ui.ctx())
            || !ui.input(|i| i.focused)
        {
            return self.mechanical.active;
        }
        if self.mechanical.editor.is_some() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.mechanical.editor = None
            }
            return true;
        }
        if self.mechanical.active && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.mechanical.navigation.reset();
        }
        for (key, on) in [(egui::Key::Num3, true), (egui::Key::Num2, false)] {
            if free::exact_key(ui, key, |m| m.ctrl && m.alt && !m.shift) {
                if self.mechanical.active != on {
                    if on {
                        self.mechanical.navigation.transfer = self.pcb_camera;
                    } else if let Some(frame) = &self.mechanical.frame {
                        let (view, normalized) = frame.planar();
                        self.pcb_camera = Some(view);
                        if normalized {
                            self.status = "2D uses top orientation · edge or off-board views use board center".into();
                        }
                    }
                    self.mode(on);
                }
                return true;
            }
        }
        if self.mechanical.active {
            for (k, options) in [(egui::Key::L, false), (egui::Key::D, true)] {
                if free::exact_key(ui, k, |m| m.ctrl == options && !m.alt && !m.shift) {
                    self.pcb_ui.view_options = options;
                    self.reveal(PanelTab::View);
                    return true;
                }
            }
            if free::exact_key(ui, egui::Key::F, |m| m.ctrl && !m.alt && !m.shift) {
                self.mechanical.camera.orbit(0., PI, 0.);
                return true;
            }
            if free::exact_key(ui, egui::Key::PageDown, |m| m.ctrl && !m.alt && !m.shift) {
                self.mechanical.fit();
                return true;
            }
        }
        if self.mechanical.active
            && self.mechanical.view_key(
                ui,
                self.preferences.scene_steps().unwrap_or([PI / 6., 12.7]),
            )
        {
            return true;
        }
        if !self.mechanical.active && self.tool == Tool::Route {
            return false;
        }
        if self.tool == Tool::Select
            && !self.dragging
            && !self.primitive.placing
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Num1))
        {
            self.mode(false);
            self.pcb_ui.outline.planning = true;
            self.status =
                "Board Planning Mode · Design → Edit Board Shape · 2 for 2D Layout".into();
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
            for (key, redo) in [(egui::Key::Z, false), (egui::Key::Y, true)] {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key)) {
                    self.change_history(redo);
                }
            }
            self.mechanical.measure.keys(ui);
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
                Ok(scene) => export(s, &scene, self.mechanical.skip_free),
                Err(e) => e.to_string(),
            };
            if self.mechanical.active {
                self.mechanical.message.clone_from(&self.status);
            }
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
type LoadedBodies = anyhow::Result<(StepModel, Vec<mech::Body>)>;
pub(super) struct BodyEditor {
    pending: Option<std::thread::JoinHandle<LoadedBodies>>,
    decoded: Option<Vec<mech::Body>>,
    preview: Option<(Placement, mech::Bounds, Vec<Surface>)>,
    generated: PackagePreview,
    index: usize,
    revert: bool,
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
            generated: Default::default(),
            pending: None,
            decoded: None,
            preview: None,
            index: 0,
            revert: false,
            model,
            rev,
            camera: Camera::default(),
            frame: None,
            pad: 0,
            anchor: None,
            error: String::new(),
        }
    }
    fn load(&mut self, ui: &egui::Ui, path: Option<std::path::PathBuf>) {
        let mut draft = self.model.clone();
        let index = self.index;
        let ctx = ui.ctx().clone();
        self.pending = Some(std::thread::spawn(move || {
            let result = (|| {
                if let Some(path) = path {
                    let m = mech::read(&path)?;
                    mech::decode(&m)?;
                    if let Some(prev) = &mut draft {
                        prev.replace_asset(index, m);
                    } else {
                        draft = Some(m);
                    }
                }
                let m = draft.unwrap();
                let bodies = mech::step_bodies(&m)?;
                Ok((m, bodies))
            })();
            ctx.request_repaint();
            result
        }));
    }
    pub fn edit(&mut self, ui: &mut egui::Ui, fp: &eda_model::Footprint, board: bool) {
        if self.model.is_some()
            && self.decoded.is_none()
            && self.pending.is_none()
            && self.error.is_empty()
        {
            self.load(ui, None);
        }
        if let Some(handle) = &self.pending {
            if !handle.is_finished() {
                ui.spinner();
                ui.label("Reading 3D model…");
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(50));
                return;
            }
            match self.pending.take().unwrap().join() {
                Ok(Ok((model, bodies))) => {
                    self.model = Some(model);
                    self.decoded = Some(bodies);
                    self.generated.invalidate();
                    self.frame = None;
                    self.preview = None;
                    self.anchor = None;
                    self.error.clear();
                }
                Ok(Err(e)) => self.error = format!("Load failed · {e} · previous body kept"),
                Err(_) => self.error = "Model worker stopped · previous body kept".into(),
            }
        }
        if board && fp.details.step_before_override.is_some() {
            if ui
                .checkbox(&mut self.revert, "Revert ALL bodies to library on Apply")
                .changed()
            {
                self.error.clear();
            }
            if self.revert {
                if !self.error.is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, &self.error);
                }
                return;
            }
        }
        if let Some(bodies) = &mut self.decoded {
            self.index = self.index.min(bodies.len() - 1);
            let previous = self.index;
            let label = |b: &mech::Body| {
                format!(
                    "#{} · {} · {}{}",
                    b.number,
                    b.name,
                    b.disposition,
                    if b.hidden && b.missing {
                        " · missing"
                    } else {
                        ""
                    }
                )
            };
            if bodies.len() > 1 {
                egui::ComboBox::from_id_salt("step_occurrence")
                    .width(ui.available_width().min(440.))
                    .selected_text(label(&bodies[self.index]))
                    .show_ui(ui, |ui| {
                        for (index, b) in bodies.iter().enumerate() {
                            ui.selectable_value(&mut self.index, index, label(b));
                        }
                    });
                if previous != self.index {
                    self.preview = None;
                    self.frame = None;
                    self.anchor = None;
                    self.camera = Camera::default();
                    self.error.clear();
                }
                ui.small("Changes to all bodies stay in this draft until Apply or Save.");
            }
            let current = &bodies[self.index];
            ui.strong(label(current));
            let mut show = !current.hidden;
            let mut opacity = current.opacity;
            let m = self.model.as_mut().unwrap();
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut show, "Show").changed() {
                    m.binding_mut(self.index).hidden = !show;
                }
                ui.label("Opacity");
                if ui
                    .add(
                        egui::DragValue::new(&mut opacity)
                            .range(0.0..=1.0)
                            .speed(0.01)
                            .max_decimals(4),
                    )
                    .changed()
                {
                    m.binding_mut(self.index).opacity = opacity.to_string();
                    self.preview = None;
                    self.frame = None;
                }
            });
            if !show {
                ui.label("Hidden · isolated preview only. Excluded from checks and STEP export.");
            }
            if opacity == 0. {
                ui.label("Transparent · increase opacity to see the body.");
            }
            if current.missing {
                ui.label(
                    "Model unavailable. Load STEP to repair this placement and keep its alignment.",
                );
            }
            if let Some(error) = &current.error {
                ui.colored_label(Color32::LIGHT_RED, format!("{error} · Load STEP to repair"));
            }
            bodies[self.index].opacity = opacity;
            bodies[self.index].hidden = !show;
            bodies[self.index].disposition = if show {
                bodies[self.index].source_status
            } else {
                "hidden"
            };
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Load STEP…").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("STEP", &["step", "stp"])
                    .pick_file()
            {
                self.load(ui, Some(path));
            }
            if !board
                && self.model.as_ref().is_some_and(|m| m.count() == 1)
                && ui.button("Remove STEP · restore primitives").clicked()
            {
                self.model = None;
                self.decoded = None;
                self.preview = None;
                self.frame = None;
                self.error.clear();
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.error)
                .scroll_to_me(Some(egui::Align::Center));
            if ui.button("Dismiss").clicked() {
                self.error.clear();
            }
        }
        let Some(m) = &mut self.model else {
            self.generated.show(ui, fp, false);
            return;
        };
        let Some(bodies) = &mut self.decoded else {
            return;
        };
        let body = &mut bodies[self.index];
        if let Some(note) = &body.note {
            ui.small(note);
        }
        if body.sha256.is_some() {
            ui.small(format!("Embedded · Scale XYZ {:?}", body.placement.scale));
        }
        if body.preview_only {
            ui.label("Surface preview only · no solid clearance or STEP export");
        }
        let mut p = body.placement;
        let old = p;
        for (row, fields) in [
            ("Offset mm", &mut p.offset),
            ("Rotation °", &mut p.rotation),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.label(row);
                for (axis, x) in ["X", "Y", "Z"].into_iter().zip(fields) {
                    ui.label(axis);
                    ui.add(egui::DragValue::new(x).speed(0.1).fixed_decimals(4));
                }
            });
        }
        if p.offset
            .iter()
            .chain(&p.rotation)
            .any(|x| !x.is_finite() || x.abs() > 1e6)
        {
            self.error = "Invalid STEP transform · previous values kept".into();
            return;
        }
        let transform = if self.index == 0 {
            &mut m.placement
        } else {
            &mut m.additional_placements[self.index - 1]
        };
        let Some(model) = &body.model else {
            if old != p {
                body.placement = p;
                *transform = serde_json::to_string(&p).unwrap();
            }
            return;
        };
        let points = || model.meshes().flatten().flatten().copied();
        let build = |p: Placement| {
            let surfaces = model
                .meshes()
                .enumerate()
                .map(|(i, tris)| {
                    let (color, alpha) = model.style(i);
                    Surface {
                        color,
                        occurrence: self.index,
                        opacity: body.opacity * alpha,
                        owner: None,
                        layer: Layer::Body,
                        triangles: tris.iter().map(|t| t.map(|v| p.apply(v))).collect(),
                    }
                })
                .collect::<Vec<_>>();
            let bounds = mech::bounds(
                surfaces
                    .iter()
                    .flat_map(|s| s.triangles.iter().flatten().copied()),
            );
            (p, bounds, surfaces)
        };
        if self
            .preview
            .as_ref()
            .is_some_and(|(cached, _, _)| *cached != p)
        {
            self.preview = None;
        }
        let b = self.preview.get_or_insert_with(|| build(p)).1;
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
            if ui
                .add_enabled(self.anchor.is_some(), egui::Button::new("Seat vertex"))
                .clicked()
                && let Some(v) = self.anchor
            {
                p.offset[2] -= p.apply(v)[2];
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
            if Placement::parse(&serde_json::to_string(&p).unwrap()).is_err() {
                self.error = "Invalid STEP transform · previous values kept".into();
                return;
            }
            self.error.clear();
            body.placement = p;
            *transform = serde_json::to_string(&p).unwrap();
            self.frame = None
        }
        if self
            .preview
            .as_ref()
            .is_none_or(|(cached, _, _)| *cached != p)
        {
            self.preview = Some(build(p));
        }
        let (_, b, surfaces) = self.preview.as_ref().unwrap();
        ui.small(format!(
            "Z range {:.4} … {:.4} mm · Seat includes projecting leads",
            b[0][2], b[1][2]
        ));
        if let Some(point) = self.anchor {
            let [x, y, z] = p.apply(point);
            ui.label(format!("Vertex · X {x:.4} Y {y:.4} Z {z:.4} mm"));
        }
        ui.small(
            "Click vertex · Shift+click second for midpoint · Drag to rotate · Gold pad centers",
        );
        let pads = fp
            .pads
            .iter()
            .map(|pad| [length(pad.position.x), length(pad.position.y), 0.])
            .collect::<Vec<_>>();
        let bounds = mech::bounds(b.iter().copied().chain(pads.iter().copied()));
        self.camera.embedded = true;
        let r = canvas(
            ui,
            &mut self.camera,
            &mut self.frame,
            bounds,
            surfaces,
            Vec2::new(ui.available_width(), 245.),
            &mut render3d::Navigation::default(),
            None,
        );
        let f = self.frame.as_ref().unwrap();
        let paint = ui
            .painter()
            .with_clip_rect(r.rect.intersect(ui.clip_rect()));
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
            let vertex = points().min_by(|a, b| dist(*a).total_cmp(&dist(*b)));
            self.anchor = match (self.anchor, vertex) {
                (Some(a), Some(b)) if ui.input(|i| i.modifiers.shift) => {
                    Some(std::array::from_fn(|i| (a[i] + b[i]) * 0.5))
                }
                _ => vertex,
            }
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Orientation {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
    Isometric,
    Flipped,
    Quarter,
    Orthogonal,
}
use Orientation::{Back, Bottom, Flipped, Front, Isometric, Left, Orthogonal, Quarter, Right, Top};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

impl Orientation {
    const PRESETS: [(Self, &'static str, &'static str); 10] = [
        (Top, "Top", "0 / Num 1"),
        (Bottom, "Bottom", "Ctrl+Num 1"),
        (Left, "Left", "Num 3"),
        (Right, "Right", "Ctrl+Num 3"),
        (Front, "Front", "Num 7"),
        (Back, "Back", "Ctrl+Num 7"),
        (Isometric, "Isometric", "Num 0"),
        (Flipped, "Isometric Flipped", "Ctrl+Num 0"),
        (Quarter, "Top Rotated 90°", "9 / Num 9"),
        (Orthogonal, "Orthogonal Rotation", "8"),
    ];
    fn shortcut(key: egui::Key, pad: bool, ctrl: bool) -> Option<Self> {
        use egui::Key::{Num0, Num1, Num3, Num7, Num8, Num9};
        Some(match (pad, key, ctrl) {
            (false, Num0, false) | (true, Num1, false) => Top,
            (true, Num1, true) => Bottom,
            (true, Num3, false) => Left,
            (true, Num3, true) => Right,
            (true, Num7, false) => Front,
            (true, Num7, true) => Back,
            (true, Num0, false) => Isometric,
            (true, Num0, true) => Flipped,
            (_, Num9, false) => Quarter,
            (false, Num8, false) => Orthogonal,
            _ => return None,
        })
    }
    fn angles(self) -> (f64, f64) {
        let iso = (1. / 3f64.sqrt()).acos();
        match self {
            Top => (0., 0.),
            Bottom => (0., PI),
            Front => (0., FRAC_PI_2),
            Back => (PI, FRAC_PI_2),
            Left => (FRAC_PI_2, FRAC_PI_2),
            Right => (-FRAC_PI_2, FRAC_PI_2),
            Isometric => (FRAC_PI_4, iso),
            Flipped => (FRAC_PI_4, PI - iso),
            Quarter => (FRAC_PI_2, 0.),
            Orthogonal => unreachable!("snap uses all three axes"),
        }
    }
}
impl View3d {
    fn layers(&mut self, ui: &mut egui::Ui) {
        for (flag, label) in self.camera.show.iter_mut().zip([
            "Board substrate",
            "Copper",
            "Solder mask",
            "Silkscreen overlay",
            "Show 3D Bodies",
        ]) {
            ui.checkbox(flag, label);
        }
    }
    pub(super) fn display_options(&mut self, ui: &mut egui::Ui) {
        ui.heading("3D Projection");
        ui.radio_value(&mut self.camera.perspective, false, "Orthographic");
        ui.radio_value(&mut self.camera.perspective, true, "Perspective");
        self.layers(ui);
    }
    fn orient(&mut self, o: Orientation) {
        if o == Orthogonal {
            self.camera.snap();
        } else {
            self.camera.roll = 0.;
            (self.camera.yaw, self.camera.tilt) = o.angles();
        }
        self.fit();
    }
    pub(super) fn menu_zoom(&mut self, factor: f64) {
        self.camera.zoom_at(Vec2::ZERO, factor);
    }
    pub(super) fn fit(&mut self) {
        self.camera.pan = Vec2::ZERO;
        self.camera.zoom = 1.;
        self.navigation.fit = true;
    }
    pub(super) fn orientations(&mut self, ui: &mut egui::Ui) {
        for (o, label, key) in Orientation::PRESETS {
            if ui
                .add(egui::Button::new(label).shortcut_text(key))
                .clicked()
            {
                self.orient(o);
                ui.close();
            }
        }
    }
    fn view_key(&mut self, ui: &egui::Ui, [step, mm]: [f64; 2]) -> bool {
        let event = ui.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    modifiers,
                    ..
                } = e
                    && !modifiers.shift
                    && !modifiers.alt
                    && !modifiers.mac_cmd
                    && matches!(
                        key,
                        egui::Key::Num0
                            | egui::Key::Num1
                            | egui::Key::Num2
                            | egui::Key::Num3
                            | egui::Key::Num4
                            | egui::Key::Num6
                            | egui::Key::Num7
                            | egui::Key::Num8
                            | egui::Key::Num9
                    )
                {
                    Some((*key, physical_key.is_none(), *modifiers))
                } else {
                    None
                }
            })
        });
        let Some((key, pad, mods)) = event else {
            return false;
        };
        if let Some(o) = Orientation::shortcut(key, pad, mods.ctrl) {
            self.orient(o)
        } else if pad {
            let direction = match key {
                egui::Key::Num4 => -Vec2::X,
                egui::Key::Num6 => Vec2::X,
                egui::Key::Num8 => -Vec2::Y,
                egui::Key::Num2 => Vec2::Y,
                _ => return false,
            };
            if mods.ctrl {
                if let Some(frame) = &self.frame {
                    frame.pan_step(&mut self.camera, direction, mm);
                }
            } else {
                self.camera.orbit(
                    f64::from(direction.x) * step,
                    f64::from(direction.y) * step,
                    0.,
                );
            }
        } else {
            return false;
        }
        ui.input_mut(|i| i.consume_key(mods, key));
        true
    }
}

#[derive(Default)]
pub(super) struct PackagePreview {
    key: Option<Id>,
    camera: Camera,
    frame: Option<Frame>,
    flat: bool,
    message: Option<Result<String, String>>,
}
impl PackagePreview {
    pub(super) fn invalidate(&mut self) {
        self.key = None;
        self.frame = None;
        self.message = None;
        self.camera.pan = Vec2::ZERO;
        self.camera.zoom = 1.;
    }

    fn save(&mut self, model: &mech::Model, name: &str, destination: Option<&std::path::Path>) {
        self.message = destination.map(|path| {
            model
                .package_step(name)
                .and_then(|data| mech::save_new(path, &data))
                .map(|()| format!("Saved {}", path.display()))
                .map_err(|e| format!("Cannot save {} · {}", path.display(), e.root_cause()))
        });
    }

    pub fn show(&mut self, ui: &mut egui::Ui, fp: &eda_model::Footprint, allow_flat: bool) -> bool {
        let Some(package) = fp
            .details
            .physical
            .as_ref()
            .filter(|p| p.recipe.body.is_some())
        else {
            self.invalidate();
            return false;
        };
        if self.key != Some(fp.id) {
            self.invalidate();
            self.key = Some(fp.id);
        }
        let model = match mech::package_model(package) {
            Ok(m) => m,
            Err(e) => {
                self.invalidate();
                ui.colored_label(Color32::LIGHT_RED, e.to_string());
                return false;
            }
        };
        ui.horizontal_wrapped(|ui| {
            if allow_flat {
                ui.selectable_value(&mut self.flat, true, "2D");
                ui.selectable_value(&mut self.flat, false, "3D");
            }
            if !self.flat {
                for (name, view) in [("Top", Top), ("Front", Front), ("ISO", Isometric)] {
                    if ui.button(name).clicked() {
                        let (yaw, tilt) = view.angles();
                        self.camera = Camera {
                            yaw,
                            tilt,
                            ..Default::default()
                        };
                    }
                }
            }
            if ui.button("Save STEP…").clicked() {
                let destination = rfd::FileDialog::new()
                    .add_filter("STEP", &["step", "stp"])
                    .set_file_name("package.step")
                    .save_file();
                self.save(&model, &fp.name, destination.as_deref());
            }
        });
        match &self.message {
            Some(Ok(message)) => {
                ui.label(message);
            }
            Some(Err(message)) => {
                ui.colored_label(Color32::LIGHT_RED, message);
            }
            None => {}
        }
        if self.flat {
            return false;
        }
        let bounds = model.bounds();
        let [a, b] = bounds;
        ui.label(format!(
            "Faceted preview · {:.3} × {:.3} mm · Z {:.3} to {:.3} mm",
            b[0] - a[0],
            b[1] - a[1],
            a[2],
            b[2]
        ));
        let surfaces = model
            .solids
            .into_iter()
            .enumerate()
            .map(|(i, triangles)| Surface {
                color: None,
                occurrence: 0,
                opacity: 1.,
                layer: if i == 0 { Layer::Body } else { Layer::Copper },
                owner: None,
                triangles,
            })
            .collect::<Vec<_>>();
        self.camera.embedded = true;
        let r = canvas(
            ui,
            &mut self.camera,
            &mut self.frame,
            bounds,
            &surfaces,
            Vec2::new(ui.available_width(), 235.),
            &mut render3d::Navigation::default(),
            None,
        );
        let frame = self.frame.as_ref().unwrap();
        let paint = ui
            .painter()
            .with_clip_rect(r.rect.intersect(ui.clip_rect()));
        for pad in &fp.pads {
            let pt = frame.project(r.rect, [length(pad.position.x), length(pad.position.y), 0.]);
            for axis in [Vec2::X, Vec2::Y] {
                paint.line_segment(
                    [pt - axis * 4., pt + axis * 4.],
                    Stroke::new(1.5, Color32::GOLD),
                );
            }
            if pad.number == "1" {
                paint.circle_stroke(pt, 7., Stroke::new(1., Color32::WHITE));
            }
        }
        ui.weak("Drag to rotate · gold crosses mark pad centers · ring marks pad 1");
        true
    }
}
#[cfg(test)]
mod orientation_tests {
    use super::*;
    #[test]
    fn component_menu_keeps_filters_open_until_pick_or_escape() {
        use egui::{Event, Key, Modifiers, Pos2};
        let ctx = egui::Context::default();
        let mut state = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        let fp = state.pcb.components[0].footprint_id;
        let footprint = state
            .footprints
            .footprints
            .iter_mut()
            .find(|f| f.id == fp)
            .unwrap();
        footprint.details.step = Some(
            mech::read(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/mechanical/sheet.step"),
            )
            .unwrap(),
        );
        let mut scene = Scene::build(&state, None).unwrap();
        let part = &mut scene.parts[0];
        assert!(part.preview_only && !part.missing());
        part.name = "J72".into();
        let part = &scene.parts[0];
        let mut filter = String::new();
        let mut missing = false;
        let mut picked = None;
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    if let Some(id) =
                        component_menu(ui, "Components", &scene, &mut filter, &mut missing)
                    {
                        picked = Some(id);
                    }
                },
            );
            out.textures_delta.clear();
            let labels = out
                .shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            move |prefix: &str| {
                labels
                    .iter()
                    .find(|(t, _)| t.starts_with(prefix))
                    .map(|(_, p)| *p)
            }
        };
        let click = |pos: Pos2| {
            let button = |pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            vec![Event::PointerMoved(pos), button(true), button(false)]
        };
        let menu = frame(vec![])("Components").unwrap();
        let _ = frame(click(menu));
        let search = frame(vec![])("Search components").unwrap();
        let _ = frame(click(search));
        let _ = frame(vec![Event::Text(part.name.clone())]);
        let checkbox = frame(vec![])("Missing models only").unwrap();
        let _ = frame(click(checkbox));
        let row = format!("{}   ", part.name);
        assert!(frame(vec![])(&row).is_none());
        let _ = frame(click(checkbox));
        let target = frame(vec![])(&row).unwrap();
        let _ = frame(click(target));
        assert!(!egui::Popup::is_any_open(&ctx));
        let _ = frame(click(menu));
        let _ = frame(vec![]);
        let _ = frame(vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        assert!(!egui::Popup::is_any_open(&ctx));
        assert_eq!(filter, part.name);
        assert_eq!(picked, Some(part.id));
    }

    #[test]
    fn package_step_feedback_tracks_last_attempt_and_draft() {
        let mut recipe = eda_model::physical::Recipe::radial(10000, 12500);
        recipe.body = Some(eda_model::physical::GeneratedBody {
            below_face_um: 3000,
        });
        let fp = eda_engine::generic::physical::generate(&recipe).unwrap();
        let model = mech::package_model(fp.details.physical.as_ref().unwrap()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("package.step");
        let mut preview = PackagePreview::default();
        preview.save(&model, &fp.name, Some(&path));
        assert!(
            preview
                .message
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .contains(&path.display().to_string())
        );
        preview.save(&model, &fp.name, None);
        assert!(preview.message.is_none());
        preview.save(&model, "replacement", Some(&path));
        assert!(
            preview
                .message
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap_err()
                .contains(&path.display().to_string())
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            model.package_step(&fp.name).unwrap()
        );
        let retry = dir.path().join("retry.step");
        preview.save(&model, &fp.name, Some(&retry));
        assert!(preview.message.as_ref().unwrap().is_ok());
        preview.invalidate();
        assert!(preview.message.is_none());
    }

    #[test]
    fn number_row_and_keypad_have_distinct_commands() {
        use egui::Key::{Num0, Num1, Num2, Num3, Num7, Num8, Num9};
        for (key, pad, expected) in [
            (Num0, false, Top),
            (Num0, true, Isometric),
            (Num9, true, Quarter),
            (Num9, false, Quarter),
            (Num8, false, Orthogonal),
        ] {
            assert_eq!(Orientation::shortcut(key, pad, false), Some(expected));
        }
        for (key, normal, reverse) in [
            (Num1, Top, Bottom),
            (Num3, Left, Right),
            (Num7, Front, Back),
            (Num0, Isometric, Flipped),
        ] {
            assert_eq!(Orientation::shortcut(key, true, false), Some(normal));
            assert_eq!(Orientation::shortcut(key, true, true), Some(reverse));
        }
        assert_eq!(Orientation::shortcut(Num2, false, false), None);
        assert_eq!(Orientation::shortcut(Num3, false, false), None);
    }

    #[test]
    fn orientation_preserves_projection_and_clears_residual_angles() {
        let mut v = View3d::default();
        for projection in [true, false] {
            v.camera.perspective = projection;
            for (o, _, _) in Orientation::PRESETS {
                v.camera.yaw = 0.018;
                v.camera.tilt = 1.48;
                v.orient(o);
                assert_eq!(v.camera.perspective, projection);
                if matches!(o, Front | Orthogonal) {
                    assert_eq!((v.camera.yaw, v.camera.tilt), (0., FRAC_PI_2));
                }
            }
        }
    }
}
