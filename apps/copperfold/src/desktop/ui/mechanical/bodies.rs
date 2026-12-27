use super::*;
use eda_engine::library::authoring::mm;
use eda_model::mechanical::FreeBody;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Tools {
    draft: Option<Draft>,
    pub(super) list: bool,
    inspected: Option<ProjectRevision>,
    notices: Vec<String>,
}
impl Tools {
    pub fn busy(&self) -> bool {
        self.draft.is_some()
    }
    pub fn open(&mut self, b: &FreeBody, rev: ProjectRevision, manifest: &Path) {
        self.draft = Some(Draft::edit(b, rev, manifest));
    }
}
struct Draft {
    body: FreeBody,
    source: Option<PathBuf>,
    revision: ProjectRevision,
    action: Action,
    properties: bool,
    error: String,
    confirm: bool,
    invalid_replacement: bool,
    offline: bool,
    link_status: String,
}
#[derive(PartialEq, Clone, Copy)]
enum Action {
    Edit,
    Place,
    Drag(Point),
}
// The exact path is local to the current manifest AND accepted snapshot.
// A board cannot nominate its own directory, or change the file to be read.
fn key(manifest: &Path, b: &FreeBody) -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    let dirs = directories::ProjectDirs::from("org", "Copperfold", "Copperfold")?;
    let mut hash = Sha256::new();
    hash.update(manifest.as_os_str().as_encoded_bytes());
    hash.update(b.id.as_bytes());
    hash.update(b.filename.as_bytes());
    hash.update([0]);
    hash.update(b.contents.as_bytes());
    Some(
        dirs.config_dir()
            .join("model-links")
            .join(format!("{:x}.json", hash.finalize())),
    )
}
fn remembered(manifest: &Path, b: &FreeBody) -> Option<PathBuf> {
    if !b.linked {
        return None;
    }
    let p: PathBuf = serde_json::from_slice(&std::fs::read(key(manifest, b)?).ok()?).ok()?;
    (p.is_absolute() && p.file_name()?.to_str()? == b.filename).then_some(p)
}
fn remember(manifest: &Path, b: &FreeBody, path: &Path) -> anyhow::Result<()> {
    let file =
        key(manifest, b).ok_or_else(|| anyhow::anyhow!("No local model settings directory"))?;
    std::fs::create_dir_all(file.parent().unwrap())?;
    std::fs::write(file, serde_json::to_vec(path)?)?;
    Ok(())
}
fn snapshot(path: &Path) -> Result<FreeBody, String> {
    if !path.is_file() {
        return Err("Missing source · snapshot retained".into());
    }
    if path.is_symlink() || path.canonicalize().as_deref().ok() != Some(path) {
        return Err("Source redirected · choose the model again".into());
    }
    mech::free_body(path, Point::default()).map_err(|e| format!("Invalid source · {e}"))
}
fn status(b: &FreeBody, path: Option<&Path>) -> String {
    let Some(path) = path else {
        return "Offline · choose a trusted source".into();
    };
    match snapshot(path) {
        Ok(source) if source.contents == b.contents => "Current".into(),
        Ok(_) => "Changed · using accepted snapshot".into(),
        Err(e) => e,
    }
}
fn choose() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("STEP model", &["step", "stp", "STEP", "STP"])
        .pick_file()
}
fn label(b: &FreeBody) -> String {
    format!("{} · {}", b.name, &b.id.to_string()[..8])
}
pub(super) fn millis(ui: &mut egui::Ui, x: &mut i32) {
    let mut v = f64::from(*x) / 1000.;
    if ui
        .add(
            egui::DragValue::new(&mut v)
                .speed(0.01)
                .fixed_decimals(3)
                .range(-1_000_000.0..=1_000_000.),
        )
        .changed()
    {
        *x = (v * 1000.).round() as i32
    }
}
impl Draft {
    fn edit(b: &FreeBody, revision: ProjectRevision, manifest: &Path) -> Self {
        let source = remembered(manifest, b);
        Self {
            body: b.clone(),
            revision,
            action: Action::Edit,
            properties: true,
            error: String::new(),
            confirm: false,
            invalid_replacement: false,
            offline: b.linked,
            link_status: if b.linked {
                status(b, source.as_deref())
            } else {
                String::new()
            },
            source,
        }
    }
    fn stage(&mut self, p: PathBuf) {
        match snapshot(&p) {
            Err(e) => {
                self.error = e;
                self.invalid_replacement = true
            }
            Ok(b) => {
                self.error.clear();
                self.invalid_replacement = false;
                self.body.filename = b.filename;
                self.body.contents = b.contents;
                self.source = Some(p);
                self.confirm = true;
                self.link_status = "Replacement staged · Apply to accept".into();
            }
        }
    }
    fn validate(&self) -> Result<(), String> {
        if self.invalid_replacement {
            return Err(self.error.clone());
        }
        if self.confirm {
            let source = snapshot(self.source.as_deref().ok_or("Choose the linked model")?)?;
            if source.contents != self.body.contents || source.filename != self.body.filename {
                return Err("Source changed again · refresh before applying".into());
            }
        }
        if self.body.linked && self.source.is_none() && !self.offline {
            return Err("Choose a source to link".into());
        }
        Ok(())
    }
    fn controls(&mut self, ui: &mut egui::Ui, origin: Point) {
        let b = &mut self.body;
        ui.strong(if self.action == Action::Place {
            "Placement paused · Generic 3D Body"
        } else {
            "Generic 3D Body"
        });
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.strong("Location · mm");
                ui.checkbox(&mut b.locked, "Locked");
            });
            ui.add_enabled_ui(!b.locked, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (axis, x, o) in [
                        ("X", &mut b.position.x, origin.x),
                        ("Y", &mut b.position.y, origin.y),
                    ] {
                        ui.label(axis);
                        let mut value = length(*x - o);
                        if ui
                            .add(
                                egui::DragValue::new(&mut value)
                                    .speed(0.01)
                                    .fixed_decimals(5)
                                    .range(-990000.0..=990000.),
                            )
                            .changed()
                        {
                            *x = mm(value) + o
                        }
                    }
                });
                ui.small("Relative to PCB origin");
            });
        });
        ui.group(|ui| {
            ui.strong("Properties");
            ui.horizontal(|ui| {
                ui.label("Identifier");
                ui.text_edit_singleline(&mut b.name);
            });
            ui.add_enabled_ui(!b.locked, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Board Side");
                    ui.selectable_value(&mut b.bottom, false, "Top");
                    ui.selectable_value(&mut b.bottom, true, "Bottom");
                });
                for (axis, angle) in ["X", "Y", "Z"].into_iter().zip(&mut b.rotation_mdeg) {
                    ui.horizontal(|ui| {
                        ui.label(format!("Rotation {axis}°"));
                        millis(ui, angle);
                        for (label, d) in [("−90°", -90000), ("+90°", 90000)] {
                            if ui.button(label).clicked() {
                                *angle = (*angle + d) % 360000
                            }
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.label("Standoff Height");
                    millis(ui, &mut b.standoff_um);
                    ui.label("mm");
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut b.mirror[0], "Mirror X");
                    ui.checkbox(&mut b.mirror[1], "Mirror Y");
                });
            });
        });
        ui.group(|ui| {
            ui.strong("Model Source");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.body.linked, false, "Embed Model");
                if ui
                    .selectable_value(&mut self.body.linked, true, "Link to Model")
                    .changed()
                {
                    self.link_status = status(&self.body, self.source.as_deref());
                    if self.source.is_some() {
                        self.confirm = true
                    }
                }
            });
            ui.label(&self.body.filename);
            if self.body.linked {
                if let Some(path) = &self.source {
                    ui.small(path.display().to_string());
                }
                ui.label(&self.link_status);
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Choose…").clicked()
                    && let Some(path) = choose()
                {
                    self.stage(path.canonicalize().unwrap_or(path))
                }
                if self.body.linked {
                    if ui
                        .button("Folder…")
                        .on_hover_text("Look up this filename in a trusted folder only")
                        .clicked()
                        && let Some(dir) = rfd::FileDialog::new().pick_folder()
                    {
                        self.stage(dir.canonicalize().unwrap_or(dir).join(&self.body.filename))
                    }
                    if let Some(path) = self.source.clone() {
                        if ui.button("Check").clicked() {
                            self.link_status = status(&self.body, Some(&path))
                        }
                        if ui.button("Refresh").clicked() {
                            self.stage(path)
                        }
                    }
                }
            });
        });
        ui.group(|ui| {
            ui.strong("Display");
            ui.horizontal_wrapped(|ui| {
                let mut show = !self.body.hidden;
                if ui.checkbox(&mut show, "Show").changed() {
                    self.body.hidden = !show;
                }
                ui.add(
                    egui::Slider::new(&mut self.body.opacity, 0..=100)
                        .suffix("%")
                        .text("Opacity"),
                );
            });
            ui.small("Show off excludes this body from checks and STEP.");
        });
        if !self.error.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.error);
        }
    }
}

fn extent(b: &FreeBody, view: &View) -> Rect {
    let Ok(m) = mech::free_model(b) else {
        return Rect::from_center_size(view.screen(b.position), Vec2::splat(12.));
    };
    let at = mech::free_transform(b, &m, 0.);
    let [a, c] = mech::bounds(m.solids.iter().flatten().flatten().map(|p| at(*p)));
    let screen = |q: V| view.screen(Point::new(mm(q[0]), mm(q[1])));
    Rect::from_two_pos(screen(a), screen(c))
}
pub(in crate::desktop::ui) fn hits(s: &ProjectState, view: &View, p: Pos2) -> Vec<(Id, String)> {
    s.pcb
        .board
        .assembly
        .bodies
        .iter()
        .filter(|b| {
            !b.hidden
                && b.opacity > 0
                && (view.screen(b.position).distance(p) < 6.
                    || extent(b, view).expand(2.).contains(p))
        })
        .map(|b| (b.id, format!("3D Body · {}", label(b))))
        .collect()
}
fn draw(p: &egui::Painter, view: &View, b: &FreeBody, selected: bool) {
    let color = if selected {
        Color32::YELLOW
    } else if b.bottom {
        Color32::LIGHT_BLUE
    } else {
        Color32::from_rgb(210, 140, 245)
    };
    let rect = extent(b, view);
    p.rect_stroke(
        rect,
        0.,
        Stroke::new(if selected { 2. } else { 1. }, color),
        egui::StrokeKind::Middle,
    );
    let o = view.screen(b.position);
    p.circle_stroke(o, 4., (1., color));
    if selected {
        p.line_segment([o - Vec2::X * 10., o + Vec2::X * 10.], (1., color));
        p.line_segment([o - Vec2::Y * 10., o + Vec2::Y * 10.], (1., color));
    }
    p.text(
        rect.left_top(),
        egui::Align2::LEFT_BOTTOM,
        format!("3D · {} {}", b.name, if b.locked { "Locked" } else { "" }),
        egui::FontId::proportional(12.),
        color,
    );
}
pub(in crate::desktop::ui) fn paint(
    p: &egui::Painter,
    view: &View,
    s: &ProjectState,
    selection: &Selection,
) {
    for b in &s.pcb.board.assembly.bodies {
        if !b.hidden && b.opacity > 0 {
            draw(p, view, b, selection.contains(b.id))
        }
    }
}

impl DesktopApp {
    pub(in crate::desktop::ui) fn body_panel(&mut self, ui: &mut egui::Ui) -> bool {
        if self.tool != Tool::Select || self.mechanical.tools.busy() {
            return false;
        }
        let (Some(s), Some(rev)) = (&self.state, self.revision) else {
            return false;
        };
        let Some(b) = s
            .pcb
            .board
            .assembly
            .bodies
            .iter()
            .find(|b| Some(b.id) == self.selection.single())
        else {
            return false;
        };
        ui.strong("Free 3D Body");
        ui.label(label(b));
        ui.label(format!(
            "{} · {} · {}",
            b.filename,
            if b.bottom { "Bottom" } else { "Top" },
            if b.linked { "Linked" } else { "Embedded" }
        ));
        ui.label(format!(
            "Standoff {:.3} mm · {}%",
            f64::from(b.standoff_um) / 1000.,
            b.opacity
        ));
        if b.locked {
            ui.label("Locked");
        }
        if ui.button("Properties…").clicked() {
            self.mechanical
                .tools
                .open(b, rev, &self.client.record.manifest_path);
        }
        if ui.button("3D Models…").clicked() {
            self.mechanical.tools.list = true
        }
        true
    }
    pub(in crate::desktop::ui) fn body_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("3D Body…").clicked() {
            ui.close();
            if let (Some(revision), Some(path)) = (self.revision, choose()) {
                let path = path.canonicalize().unwrap_or(path);
                match mech::free_body(&path, self.pcb_ui.cursor) {
                    Err(e) => self.status = format!("3D Body · {e}"),
                    Ok(body) => {
                        self.mode(false);
                        self.reset_editor_interaction();
                        self.tool = Tool::Select;
                        self.mechanical.tools.draft = Some(Draft {
                            body,
                            source: Some(path),
                            revision,
                            action: Action::Place,
                            properties: false,
                            error: String::new(),
                            confirm: false,
                            invalid_replacement: false,
                            offline: false,
                            link_status: String::new(),
                        });
                        self.status = "Place 3D Body · Tab for Properties · Esc to end".into();
                    }
                }
            }
        }
        if ui.button("3D Models…").clicked() {
            self.mechanical.tools.list = true;
            ui.close()
        }
    }
    fn submit_body(&mut self, d: &mut Draft) -> bool {
        if self.revision != Some(d.revision) {
            d.error = "Project changed · reopen 3D Body".into();
            return false;
        }
        if let Err(error) = d.validate() {
            d.error = error;
            return false;
        }
        let new = d.action == Action::Place;
        let id = if new { Id::nil() } else { d.body.id };
        if !self.execute_result(Command::FreeBody {
            id,
            value: Some(Box::new(d.body.clone())),
        }) {
            d.error.clone_from(&self.status);
            return false;
        }
        let Some(s) = &self.state else { return true };
        let Some(b) = (if new {
            s.pcb.board.assembly.bodies.last()
        } else {
            s.pcb.board.assembly.bodies.iter().find(|b| b.id == id)
        }) else {
            return true;
        };
        self.selection.replace(Some(b.id));
        self.status = format!("3D Body · {} · Save PCB to keep", label(b));
        if b.linked
            && let Some(path) = &d.source
            && let Err(e) = remember(&self.client.record.manifest_path, b, path)
        {
            self.status = format!("Snapshot saved · cannot remember local link · {e}")
        }
        self.mechanical.message.clone_from(&self.status);
        true
    }
    pub(in crate::desktop::ui) fn body_keys(&mut self, ui: &egui::Ui) -> bool {
        if self.tab != Tab::Pcb {
            return false;
        }
        if self.mechanical.active && self.mechanical.measure.mode != Mode::Off {
            return false;
        }
        if self.mechanical.rule_editor.is_some() {
            return true;
        }
        let Some(revision) = self.revision else {
            return false;
        };
        if self
            .mechanical
            .tools
            .draft
            .as_ref()
            .is_some_and(|d| d.properties)
        {
            return true;
        }
        if ui.ctx().text_edit_focused()
            || egui::Popup::is_any_open(ui.ctx())
            || self.tool != Tool::Select
            || self.dragging
        {
            return false;
        }
        let active = self.mechanical.tools.busy();
        let selected = self.state.as_ref().and_then(|s| {
            s.pcb
                .board
                .assembly
                .bodies
                .iter()
                .find(|b| Some(b.id) == self.selection.single())
        });
        if !active && selected.is_none() {
            return false;
        }
        use egui::Key;
        if active && ui.input(|i| i.key_pressed(Key::Escape) || i.pointer.secondary_pressed()) {
            self.mechanical.tools.draft = None;
            self.status = "3D Body placement ended".into();
            return true;
        }
        let pressed = |k| ui.input(|i| i.modifiers.is_none() && i.key_pressed(k));
        let duplicate = !self.mechanical.active
            && free::exact_key(ui, Key::D, |m| m.command && !m.alt && !m.shift);
        let clockwise = free::exact_key(ui, Key::Space, |m| m.shift && !m.command && !m.alt);
        let turn = clockwise || pressed(Key::Space);
        if !active && self.mechanical.active && !(pressed(Key::Delete) || pressed(Key::Enter)) {
            return false;
        }
        if !active
            && !(turn
                || pressed(Key::X)
                || pressed(Key::Y)
                || pressed(Key::Delete)
                || pressed(Key::Enter)
                || duplicate)
        {
            return false;
        }
        let mut d = self.mechanical.tools.draft.take().unwrap_or_else(|| {
            Draft::edit(
                selected.unwrap(),
                revision,
                &self.client.record.manifest_path,
            )
        });
        if active && pressed(Key::Tab) {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            d.properties = true;
        } else if !active && pressed(Key::Delete) {
            if self.execute_result(Command::FreeBody {
                id: d.body.id,
                value: None,
            }) {
                self.selection.replace(None);
            }
            return true;
        } else if !active && duplicate {
            d.action = Action::Place;
            d.properties = false;
            d.body.locked = false;
        } else if turn || pressed(Key::X) || pressed(Key::Y) {
            if !d.body.locked {
                if turn {
                    let step = (f64::from(self.preferences.step()) * 1000.).round() as i32;
                    d.body.rotation_mdeg[2] =
                        (d.body.rotation_mdeg[2] + if clockwise { -step } else { step }) % 360000;
                } else {
                    d.body.mirror[usize::from(pressed(Key::Y))] ^= true;
                }
                if !active {
                    self.submit_body(&mut d);
                    return true;
                }
            } else if !active {
                self.status = "3D Body locked".into();
                return true;
            }
        }
        self.mechanical.tools.draft = Some(d);
        true
    }
    pub(in crate::desktop::ui) fn body_canvas(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        v: &View,
        s: &ProjectState,
    ) -> bool {
        let Some(revision) = self.revision else {
            return false;
        };
        if !s.pcb.board.assembly.bodies.is_empty()
            && !self.mechanical.tools.busy()
            && self.tool == Tool::Select
            && !self.dragging
            && !self.primitive.placing
            && !self.polygon_active()
            && !self.fixed_busy()
            && !self.graphics.busy()
            && (r.drag_started_by(egui::PointerButton::Primary) || r.double_clicked())
            && let Some(p) = ui
                .input(|i| i.pointer.press_origin())
                .or_else(|| r.interact_pointer_pos())
        {
            let choices = self.pick_candidates(s, v, p);
            let id = self
                .selection
                .single()
                .filter(|id| choices.iter().any(|c| c.0 == *id))
                .or_else(|| (choices.len() == 1).then(|| choices[0].0));
            if let Some(b) = s
                .pcb
                .board
                .assembly
                .bodies
                .iter()
                .find(|b| Some(b.id) == id)
            {
                self.selection.replace(id);
                let mut d = Draft::edit(b, revision, &self.client.record.manifest_path);
                if !r.double_clicked() && !b.locked {
                    d.action = Action::Drag(v.native(p, 0.));
                    d.properties = false;
                }
                self.mechanical.tools.draft = Some(d)
            }
        }
        let Some(mut d) = self.mechanical.tools.draft.take() else {
            return false;
        };
        let paint = ui.painter_at(r.rect);
        self.paint_static_board(&paint, s, v, &self.selection);
        if revision != d.revision {
            self.status = "Project changed · 3D Body canceled".into();
            return true;
        }
        if !d.properties {
            if ui.input(|i| i.pointer.secondary_pressed() || i.key_pressed(egui::Key::Escape)) {
                self.status = "3D Body canceled".into();
                return true;
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            let pos = r
                .hover_pos()
                .or_else(|| r.interact_pointer_pos().filter(|p| r.rect.contains(*p)));
            if let Some(p) = pos {
                let offset = if let Action::Drag(anchor) = d.action {
                    let orig = s
                        .pcb
                        .board
                        .assembly
                        .bodies
                        .iter()
                        .find(|b| b.id == d.body.id)
                        .unwrap()
                        .position;
                    v.screen(orig) - v.screen(anchor)
                } else {
                    Vec2::ZERO
                };
                if !d.body.locked {
                    d.body.position = v.native(p + offset, self.snap_step());
                }
            }
            draw(&paint, v, &d.body, true);
            let at = d.body.position;
            let o = self.pcb_ui.origin;
            let feedback = format!(
                "{} · {:.4}, {:.4} mm · Z {:.3}°\nTab Properties · Space Rotate · X/Y Mirror · Esc End",
                d.body.name,
                length(at.x - o.x),
                length(at.y - o.y),
                f64::from(d.body.rotation_mdeg[2]) / 1000.
            );
            canvas_feedback(
                &paint,
                self.feedback_canvas(ui, r.rect),
                v.screen(at),
                &feedback,
                &[],
            );
            let drag = matches!(d.action, Action::Drag(_));
            if drag
                && (pos.is_none() && ui.input(|i| i.pointer.any_released())
                    || !ui.input(|i| i.focused))
            {
                return true;
            }
            let finish = if drag {
                r.drag_stopped_by(egui::PointerButton::Primary)
            } else {
                r.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter))
            };
            if finish && pos.is_some() {
                if self.submit_body(&mut d) {
                    if drag {
                        return true;
                    }
                    d.revision = self.revision.unwrap_or(revision);
                } else {
                    d.properties = true
                }
            }
        }
        self.mechanical.tools.draft = Some(d);
        true
    }
    pub(in crate::desktop::ui) fn body_windows(&mut self, ctx: &egui::Context) {
        if self.tab != Tab::Pcb {
            return;
        }
        let (Some(s), Some(rev)) = (&self.state, self.revision) else {
            return;
        };
        let tools = &mut self.mechanical.tools;
        let manifest = &self.client.record.manifest_path;
        let bodies = &s.pcb.board.assembly.bodies;
        if tools.inspected != Some(rev) {
            tools.inspected = Some(rev);
            tools.notices.clear();
            for b in bodies.iter().filter(|b| b.linked) {
                let result = status(b, remembered(manifest, b).as_deref());
                if result != "Current" {
                    tools.notices.push(format!("{} · {result}", label(b)))
                }
            }
            if !tools.notices.is_empty() {
                tools.list = true;
                self.status.clone_from(&tools.notices[0]);
            }
        }
        let mut remove = None;
        if tools.list {
            let mut open = true;
            surface::tool("PCB • 3D Models")
                .open(&mut open)
                .default_width(360.)
                .default_height(324.)
                .max_height((ctx.content_rect().height() - 78.).max(120.))
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height((ui.available_height() - 100.).max(50.))
                        .show(ui, |ui| {
                            for text in &tools.notices {
                                ui.colored_label(Color32::YELLOW, text);
                            }
                            ui.strong(format!("Free 3D Bodies · {}", bodies.len()));
                            for b in bodies {
                                if ui
                                    .selectable_label(
                                        self.selection.contains(b.id),
                                        format!(
                                            "{} · {}{}",
                                            label(b),
                                            if b.linked { "Linked" } else { "Embedded" },
                                            if b.hidden { " · Hidden" } else { "" }
                                        ),
                                    )
                                    .clicked()
                                {
                                    self.selection.replace(Some(b.id))
                                }
                            }
                        });
                    if let Some(b) = bodies
                        .iter()
                        .find(|b| Some(b.id) == self.selection.single())
                    {
                        ui.separator();
                        ui.label(&b.filename);
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Properties…").clicked() {
                                tools.open(b, rev, manifest);
                                tools.list = false;
                            }
                            if ui.button("Duplicate").clicked() {
                                let mut d = Draft::edit(b, rev, manifest);
                                d.action = Action::Place;
                                d.body.locked = false;
                                d.properties = false;
                                tools.draft = Some(d);
                                tools.list = false;
                                self.mechanical.active = false;
                            }
                            if ui
                                .add_enabled(!b.locked, egui::Button::new("Delete"))
                                .clicked()
                            {
                                remove = Some(b.id)
                            }
                        });
                    }
                    ui.small("Select an occurrence to edit · Enter Properties");
                });
            tools.list &= open;
        }
        if let Some(id) = remove {
            self.execute_result(Command::FreeBody { id, value: None });
            return;
        }
        let Some(mut d) = tools.draft.take() else {
            return;
        };
        if d.revision != rev {
            self.status = "Project changed · reopen 3D Body".into();
            return;
        }
        if d.properties {
            let mut open = true;
            let mut apply = false;
            let mut cancel = false;
            surface::tool("Properties • 3D Body")
                .open(&mut open)
                .default_width(352.)
                .default_height(570.)
                .max_height((ctx.content_rect().height() - 78.).max(120.))
                .show(ctx, |ui| {
                    form(ui, |ui| d.controls(ui, self.pcb_ui.origin));
                    ui.horizontal(|ui| {
                        apply = ui
                            .button(if d.action == Action::Place {
                                "Apply and Resume"
                            } else {
                                "Apply"
                            })
                            .clicked();
                        cancel = ui.button("Cancel").clicked()
                    });
                });
            if cancel || !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.status = "3D Body canceled".into();
                return;
            }
            if apply {
                if let Err(error) = d.validate() {
                    d.error = error
                } else if d.action == Action::Place {
                    d.properties = false;
                    d.error.clear()
                } else if self.submit_body(&mut d) {
                    return;
                }
            }
        }
        self.mechanical.tools.draft = Some(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_is_bound_to_local_choice_and_confirmation_checks_bytes() -> anyhow::Result<()> {
        let mut s = eda_engine::fixture::empty_project("source");
        s.pcb.board.outline = vec![
            Point::default(),
            Point::new(mm(4.), 0),
            Point::new(mm(4.), mm(3.)),
            Point::new(0, mm(3.)),
        ];
        let source = Scene::build(&s, None)?.step(&s)?.0;
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().canonicalize()?;
        let path = dir.join("model.step");
        let project = dir.join("model.cfproj");
        std::fs::write(&path, &source)?;
        let mut b = mech::free_body(&path, Point::default())?;
        b.linked = true;
        let revision = ProjectRevision::new_session();
        let mut edit = Draft::edit(&b, revision, &project);
        assert!(edit.source.is_none());
        edit.stage(path.clone());
        assert!(edit.validate().is_ok());
        std::fs::write(&path, format!("{source}\n"))?;
        assert!(status(&b, Some(&path)).contains("Changed"));
        assert!(edit.validate().is_err());
        edit.stage(path.clone());
        assert!(edit.validate().is_ok());
        let accepted = edit.body.clone();
        std::fs::write(&path, "invalid")?;
        edit.stage(path.clone());
        assert!(edit.validate().is_err());
        assert_eq!(edit.body, accepted);
        std::fs::remove_file(&path)?;
        assert!(status(&b, Some(&path)).contains("Missing"));
        assert!(mech::free_model(&b).is_ok());
        assert_ne!(key(&project, &b), key(&dir.join("copy.cfproj"), &b));
        assert_ne!(key(&project, &b), key(&project, &accepted));
        Ok(())
    }
}
