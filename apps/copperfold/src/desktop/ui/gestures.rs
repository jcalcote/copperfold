//! Per-editor graphical editing preferences and the staged primitive list.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const SHEET: &[&str] = &[
    "Blanket",
    "Bus",
    "Bus Entry",
    "Comment",
    "Compile Mask",
    "Component",
    "Designator",
    "Graphic",
    "Junction",
    "Net Label",
    "Parameter",
    "Parameter Set",
    "Port",
    "Power Port",
    "Sheet Entry",
    "Sheet Symbol",
    "Text",
    "Value",
    "Wire",
];
const BOARD: &[&str] = &[
    "Arc",
    "Component",
    "Cutout",
    "Dimension",
    "Fill",
    "Graphic",
    "Mask",
    "Pad",
    "Paste",
    "Polygon",
    "Region",
    "Room",
    "Slot",
    "Split Plane",
    "String",
    "Teardrop",
    "Track",
    "Via",
];
fn kinds(pcb: bool) -> &'static [&'static str] {
    if pcb { BOARD } else { SHEET }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Style {
    Off,
    Fixed,
    Center,
    Accelerate,
    Decelerate,
    Ballistic,
    Adaptive,
}
use Style::*;
fn styles(pcb: bool) -> &'static [(Style, &'static str)] {
    if pcb {
        &[
            (Center, "Re-Center"),
            (Fixed, "Fixed Size Jump"),
            (Accelerate, "Shift Accelerate"),
            (Decelerate, "Shift Decelerate"),
            (Ballistic, "Ballistic"),
            (Adaptive, "Adaptive"),
        ]
    } else {
        &[
            (Off, "Auto Pan Off"),
            (Fixed, "Auto Pan Fixed Jump"),
            (Center, "Auto Pan ReCenter"),
        ]
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Options {
    pub clear: bool,
    pub shift: bool,
    pub guarded: BTreeSet<String>,
    pub enabled: bool,
    pub style: Style,
    pub steps: [String; 2],
    pub speed: String,
    pub mils: bool,
    pub rate: u8,
}
impl Options {
    pub fn new(pcb: bool) -> Self {
        Self {
            clear: true,
            shift: false,
            guarded: kinds(pcb).iter().map(|s| s.to_string()).collect(),
            enabled: true,
            style: if pcb { Adaptive } else { Fixed },
            steps: ["300mil".into(), "1000mil".into()],
            speed: "1200".into(),
            mils: false,
            rate: 60,
        }
    }
    pub fn bounds(&self) -> Option<[i64; 2]> {
        let step = |s: &String| schematic_length(s, true).filter(|n| *n > 0 && s.len() <= 64);
        Some([step(&self.steps[0])?, step(&self.steps[1])?])
    }
    pub fn speed(&self) -> Option<f32> {
        self.speed
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|v| self.speed.len() <= 64 && v.is_finite() && *v > 0.)
    }
    pub fn valid(&self, pcb: bool) -> bool {
        self.bounds().is_some_and(|[a, b]| !pcb || a <= b)
            && self.speed().is_some()
            && self.rate <= 100
            && styles(pcb).iter().any(|x| x.0 == self.style)
            && self
                .guarded
                .iter()
                .all(|s| kinds(pcb).contains(&s.as_str()))
    }
    pub fn selection(&mut self, ui: &mut egui::Ui, pcb: bool, dialog: &mut Option<PrimitiveList>) {
        if pcb {
            ui.checkbox(&mut self.clear, "Click Clears Selection");
        }
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.shift, "Shift Click To Select");
            if ui
                .add_enabled(self.shift, egui::Button::new("Primitives…"))
                .clicked()
            {
                *dialog = Some(PrimitiveList {
                    pcb,
                    selected: 0,
                    checked: self.guarded.clone(),
                });
            }
        });
        if !pcb {
            ui.checkbox(&mut self.clear, "Click Clears Selection");
        }
    }
    pub fn pan(&mut self, ui: &mut egui::Ui, pcb: bool) {
        preferences::navigation::band(
            ui,
            if pcb {
                "Autopan Options"
            } else {
                "Auto Pan Options"
            },
        );
        ui.checkbox(&mut self.enabled, "Enable Auto Pan");
        ui.add_enabled_ui(self.enabled, |ui| {
            ui.spacing_mut().text_edit_width = 126.;
            ui.spacing_mut().slider_width = 128.;
            let modes = styles(pcb);
            egui::Grid::new(("auto pan", pcb))
                .min_col_width(84.)
                .spacing([6., 7.])
                .show(ui, |ui| {
                    ui.label("Style");
                    egui::ComboBox::from_id_salt("style")
                        .width(166.)
                        .selected_text(modes.iter().find(|x| x.0 == self.style).unwrap().1)
                        .show_ui(ui, |ui| {
                            for &(v, label) in modes {
                                ui.selectable_value(&mut self.style, v, label);
                            }
                        });
                    ui.end_row();
                    if !pcb {
                        ui.label("Speed");
                        ui.add_enabled(
                            self.style != Off,
                            egui::Slider::new(&mut self.rate, 0..=100).show_value(false),
                        );
                        ui.end_row();
                        ui.label("");
                        ui.horizontal(|ui| {
                            ui.small("Slower");
                            ui.add_space(44.);
                            ui.small("Faster");
                        });
                        ui.end_row();
                    }
                    if pcb && self.style == Adaptive {
                        ui.label("Speed");
                        ui.text_edit_singleline(&mut self.speed);
                        ui.end_row();
                    } else if !pcb || self.style != Center {
                        for (step, title) in
                            self.steps.iter_mut().zip(["Step Size", "Shift Step Size"])
                        {
                            ui.label(title);
                            ui.add_enabled(self.style != Off, egui::TextEdit::singleline(step));
                            ui.end_row();
                        }
                    }
                });
            if pcb && self.style == Adaptive {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.mils, false, "Pixels/Sec");
                    ui.radio_value(&mut self.mils, true, "Mils/Sec");
                });
            }
        });
    }
}

pub(super) struct PrimitiveList {
    pcb: bool,
    selected: usize,
    checked: BTreeSet<String>,
}
impl PrimitiveList {
    pub fn show(&mut self, ctx: &egui::Context, draft: &mut preferences::Preferences) -> bool {
        let mut close = false;
        let mut save = false;
        let rows = kinds(self.pcb);
        let dialog = crate::desktop::surface::dialog(ctx, "primitive list").show(ctx, |ui| {
            ui.set_width(318.);
            ui.spacing_mut().item_spacing.y = 2.;
            ui.horizontal(|ui| {
                ui.add_space(65.);
                ui.strong(if self.pcb {
                    "Shift Click To Select"
                } else {
                    "Must Hold Shift To Select"
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = ui.button("×").clicked();
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                let header = ui.add_sized([182., 19.], egui::Label::new("Primitive"));
                let tip = header.rect.right_center() - Vec2::new(8., 2.);
                ui.painter().add(egui::Shape::convex_polygon(
                    vec![tip, tip + Vec2::new(-4., 4.), tip + Vec2::new(4., 4.)],
                    ui.visuals().text_color(),
                    Stroke::NONE,
                ));
                ui.label("Use Shift");
            });
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 140.).clamp(70., 318.))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (i, &name) in rows.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized(
                                    [182., 19.],
                                    egui::Button::selectable(self.selected == i, name),
                                )
                                .clicked()
                            {
                                self.selected = i;
                            }
                            ui.add_space(20.);
                            let mut checked = self.checked.contains(name);
                            if ui.checkbox(&mut checked, "").changed() {
                                if checked {
                                    self.checked.insert(name.into());
                                } else {
                                    self.checked.remove(name);
                                }
                            }
                        });
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_sized([68., 23.], egui::Button::new("All On"))
                    .clicked()
                {
                    self.checked = rows.iter().map(|s| s.to_string()).collect();
                }
                if ui
                    .add_sized([68., 23.], egui::Button::new("All Off"))
                    .clicked()
                {
                    self.checked.clear();
                }
                ui.add_space(7.);
                save = ui.add_sized([68., 23.], egui::Button::new("OK")).clicked();
                close |= ui
                    .add_sized([68., 23.], egui::Button::new("Cancel"))
                    .clicked();
            });
        });
        if save {
            let options = if self.pcb {
                &mut draft.pcb_mouse
            } else {
                &mut draft.sheet_mouse
            };
            options.guarded = std::mem::take(&mut self.checked);
        }
        close || save || dialog.should_close()
    }
}

// egui resolves a widget's click/drag state once per pass. If a drag starts
// and ends inside one native batch it drops the press origin before widgets
// see it. Feed each transition once, retaining the suffix in original order.
// In particular a release establishes focus *before* subsequent text/keys.
pub(super) fn ordered_input(ctx: &egui::Context, raw: &mut egui::RawInput) {
    // Both the launcher-hosted desktop and direct editor share this hook.
    #[cfg(not(target_os = "macos"))]
    ctx.options_mut(|o| o.quit_shortcuts.retain(|s| s.logical_key != egui::Key::Q));
    use egui::{Event, PointerButton::Primary};
    let id = egui::Id::unique(("canvas event suffix", ctx.viewport_id()));
    if let Some(mut pending) = ctx.data_mut(|d| d.remove_temp::<Vec<Event>>(id)) {
        pending.append(&mut raw.events);
        raw.events = pending;
    }
    let (mut origin, dragging) =
        ctx.input(|i| (i.pointer.press_origin(), i.pointer.is_decidedly_dragging()));
    let mut motion = false;
    let mut pressed = false;
    let mut released = false;
    let mut boundary = None;
    for (idx, e) in raw.events.iter().enumerate() {
        match e {
            Event::PointerButton {
                button: Primary,
                pressed: true,
                pos,
                ..
            } => {
                if released {
                    boundary = Some(idx);
                    break;
                }
                origin = Some(*pos);
                pressed = true;
            }
            Event::PointerMoved(pos) => {
                if released {
                    boundary = Some(idx);
                    break;
                }
                if origin.is_some_and(|q| q.distance(*pos) > 6.) {
                    if pressed {
                        boundary = Some(idx);
                        break;
                    }
                    motion = true;
                }
            }
            Event::PointerButton {
                button: Primary,
                pressed: false,
                ..
            } => {
                if !dragging && motion {
                    boundary = Some(idx);
                    break;
                }
                released = true;
            }
            Event::Key { pressed: true, .. } | Event::Text(_) | Event::Paste(_) if released => {
                boundary = Some(idx);
                break;
            }
            _ => {}
        }
    }
    if let Some(idx) = boundary {
        let pending = raw.events.split_off(idx);
        ctx.data_mut(|d| d.insert_temp(id, pending));
        ctx.request_repaint();
    }
}

#[derive(Default)]
pub(super) struct Primary {
    pub shift: bool,
    pub ctrl_start: bool,
    pub blocked: std::cell::Cell<bool>,
    pub double: bool,
    last: Option<Pos2>,
    pub anchor: Option<Vec2>,
    before: Option<Selection>,
    pub first_click: Option<(Option<ProjectRevision>, Selection, Option<Id>)>,
    cancelled: bool,
}
impl DesktopApp {
    pub(super) fn mouse(&self) -> &Options {
        if self.tab == Tab::Pcb {
            &self.preferences.pcb_mouse
        } else {
            &self.preferences.sheet_mouse
        }
    }
    pub(super) fn guards(&self, kind: &str) -> bool {
        let options = self.mouse();
        options.shift && !self.navigation.primary.shift && options.guarded.contains(kind)
    }
    // Only mark a blocked hit once its geometry, visibility and live filter
    // have matched. An eligible hit behind it must still be considered.
    pub(super) fn admit(&self, kind: &str, selected_drag: bool) -> bool {
        if !selected_drag && self.guards(kind) {
            self.navigation.primary.blocked.set(true);
            false
        } else {
            true
        }
    }
    pub(super) fn keep_blank(&self) -> bool {
        !self.mouse().clear || self.navigation.primary.blocked.get()
    }
    pub(super) fn admit_id(&self, s: &ProjectState, id: Id, drag: bool) -> bool {
        if !self.mouse().shift
            || self.navigation.primary.shift
            || drag && self.selection.contains(id)
        {
            return true;
        }
        let kind = if self.tab == Tab::Pcb {
            if s.pcb.components.iter().any(|o| o.id == id) {
                "Component"
            } else if s.pcb.vias.iter().any(|o| o.id == id) {
                "Via"
            } else if s.pcb.tracks.iter().any(|o| o.id == id) || s.pcb.pattern(id).is_some() {
                "Track"
            } else {
                "Pad"
            }
        } else if s.schematic.components.iter().any(|o| o.id == id) {
            "Component"
        } else if s.schematic.wires.iter().any(|o| o.id == id) {
            "Wire"
        } else if s.schematic.junctions.iter().any(|o| o.id == id) {
            "Junction"
        } else if let Some(l) = s.schematic.labels.iter().find(|o| o.id == id) {
            if l.power.is_some() {
                "Power Port"
            } else {
                "Net Label"
            }
        } else if let Some(b) = buses::lines(s).find(|o| o.id == id) {
            if b.entry { "Bus Entry" } else { "Bus" }
        } else if let Some(d) = s
            .schematic
            .sheets
            .iter()
            .flat_map(|p| &p.directives)
            .find(|o| o.id == id)
        {
            if matches!(d.kind, eda_model::directives::Kind::Blanket(_)) {
                "Blanket"
            } else {
                "Parameter Set"
            }
        } else if s
            .schematic
            .sheets
            .iter()
            .flat_map(|p| &p.masks)
            .any(|o| o.id == id)
        {
            "Compile Mask"
        } else if s
            .schematic
            .sheets
            .iter()
            .flat_map(|p| &p.ports)
            .any(|o| o.id == id)
        {
            "Port"
        } else if s
            .schematic
            .sheets
            .iter()
            .flat_map(|p| &p.symbols)
            .any(|o| o.id == id)
        {
            "Sheet Symbol"
        } else {
            "Sheet Entry"
        };
        self.admit(kind, false)
    }
    pub(super) fn primary_candidates(
        &self,
        s: &ProjectState,
        v: &View,
        p: Pos2,
    ) -> Vec<(Id, String)> {
        self.context_candidates(s, v, p)
            .into_iter()
            .filter(|(id, _)| self.admit_id(s, *id, false))
            .collect()
    }
    pub(super) fn restore_primary(&mut self) {
        if let Some(before) = self.navigation.primary.before.take() {
            self.selection = before;
            self.selection.rectangle = None;
            self.selection.origin = None;
        }
    }
    pub(super) fn swallow_release(&mut self) {
        self.navigation.primary.cancelled = true;
        self.navigation.primary.before = None;
    }
    pub(super) fn interrupt_primary(&mut self, ui: &egui::Ui) -> bool {
        if self.navigation.primary.before.is_none() {
            return false;
        }
        let cancel = self.command_help && self.selection.origin.is_some()
            || ui.input(|i| {
                !i.focused || i.pointer.secondary_pressed() || i.key_pressed(egui::Key::Escape)
            });
        if !cancel {
            return false;
        }
        self.restore_primary();
        self.navigation.primary.cancelled = true;
        self.pcb_ui.clear_gesture(&mut self.status);
        self.block_editor.cancel();
        self.directive.reset_interaction();
        self.compile_mask.cancel_drag();
        self.documents.hierarchy.cancel_placement();
        self.drawing.cancel_drag();
        self.primitive.cancel_drag();
        self.fixed.cancel_drag();
        self.graphics.cancel_drag();
        self.room_pick = None;
        self.polygons.cancel_drag();
        self.label_drag = None;
        self.caption_drag = None;
        self.dragging = false;
        self.wire_segment_drag = None;
        self.wire_vertex_drag = None;
        self.route_drag = None;
        self.status = "Canceled".into();
        ui.ctx().stop_dragging();
        true
    }
    pub(super) fn primary_event(&mut self, ui: &egui::Ui, r: &egui::Response, v: &View) -> bool {
        if self.selection.rectangle.is_some() {
            return false;
        }
        self.interrupt_primary(ui);
        let placement = self.placing_fixed() || self.polygon_active();
        let editor = self.board_editor_id();
        let primary = &mut self.navigation.primary;
        primary.blocked.set(false);
        if let Some(ctrl) = ui.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers,
                    ..
                } = e
                {
                    Some(modifiers.ctrl)
                } else {
                    None
                }
            })
        }) {
            primary.ctrl_start = ctrl;
        }
        primary.shift = ui.input(|i| {
            i.events
                .iter()
                .rev()
                .find_map(|e| match e {
                    egui::Event::PointerButton {
                        button: egui::PointerButton::Primary,
                        modifiers,
                        ..
                    } => Some(modifiers.shift),
                    _ => None,
                })
                .unwrap_or(i.modifiers.shift)
        });
        if primary.cancelled && ui.input(|i| i.pointer.primary_pressed()) {
            primary.cancelled = false;
        }
        if primary.cancelled {
            primary.cancelled = ui.input(|i| i.pointer.any_down());
            return true;
        }
        if r.clicked() {
            let p = r.interact_pointer_pos();
            primary.double = !primary.shift
                && r.double_clicked()
                && p.zip(primary.last)
                    .is_some_and(|(a, b)| a.distance(b) <= 6.);
            primary.last = p;
            if !primary.double && self.tab == Tab::Pcb {
                primary.first_click = Some((self.revision, self.selection.membership(), editor));
            }
        }
        if self.tool != Tool::Select
            || self.pcb_ui.click_to_place
            || self.command_help
            || !ui.input(|i| i.pointer.primary_down())
        {
            primary.before = None;
            if self.selection.origin.is_none() {
                primary.anchor = None;
            }
        } else if r.is_pointer_button_down_on()
            && primary.before.is_none()
            && !self.dragging
            && !self.block_editor.busy()
            && !self.drawing.busy()
            && !self.primitive.placing
            && !placement
            && !self.graphics.busy()
            && !self.documents.hierarchy.gesture()
        {
            primary.anchor = ui
                .input(|i| i.pointer.press_origin())
                .map(|p| v.world_mm(p));
            primary.before = Some(self.selection.membership());
        }
        false
    }
}
