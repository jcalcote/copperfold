//! Compile directives share selection, clipboard, filtered edits and rigid
//! moves with other schematic objects. Only the corner gesture is special.
use super::*;
use eda_model::schematic::CompileMask as Mask;

#[derive(Default)]
pub(super) struct Editor {
    placing: Option<Mask>,
    corner: Option<Point>,
    resize: Option<(Mask, usize)>,
    draft: Option<Draft>,
}
impl Editor {
    pub(super) fn resizing(&self) -> bool {
        self.resize.is_some()
    }

    pub(super) fn cancel_drag(&mut self) {
        self.resize = None;
    }
}
struct Draft {
    originals: Vec<Mask>,
    mask: Mask,
    fields: [String; 4],
    mils: bool,
    unlock_all: bool,
}
impl Draft {
    fn new(originals: Vec<Mask>, mils: bool) -> Self {
        let mask = originals[0];
        let fields = [
            mask.start.x,
            mask.start.y,
            mask.end.x - mask.start.x,
            mask.end.y - mask.start.y,
        ]
        .map(|v| {
            format!(
                "{:.8}",
                if mils {
                    v as f64 / 10000.
                } else {
                    v as f64 * 0.00000254
                }
            )
            .trim_end_matches('0')
            .trim_end_matches('.')
            .into()
        });
        Self {
            originals,
            mask,
            fields,
            mils,
            unlock_all: false,
        }
    }
    fn value(&self) -> Option<Mask> {
        let [Some(x), Some(y), Some(w), Some(h)] = self
            .fields
            .each_ref()
            .map(|s| schematic_length(s, self.mils))
        else {
            return None;
        };
        let m = Mask {
            start: Point::new(x, y),
            end: Point::new(x.checked_add(w)?, y.checked_add(h)?),
            ..self.mask
        };
        // A pause at the first corner (or aligned with it) has no
        // rectangle yet. Preserve this pointer preview across Resume and
        // unit changes. Numeric placement always needs a valid rectangle.
        let base = self.originals[0];
        (m.valid()
            || (base.start.x == base.end.x || base.start.y == base.end.y)
                && m.start == base.start
                && m.end == base.end)
            .then_some(m)
    }
    fn toggle_units(&mut self) {
        if let Some(mask) = self.value() {
            self.fields = Self::new(vec![mask], !self.mils).fields;
            self.mils = !self.mils;
        }
    }
    fn numeric_value(&self) -> Option<Mask> {
        self.value().filter(Mask::valid)
    }
    fn show(&mut self, ui: &mut egui::Ui) {
        let multi = self.originals.len() > 1;
        ui.heading(if multi {
            "Compile Masks"
        } else {
            "Compile Mask"
        });
        let locked = self.originals.iter().any(|m| m.locked);
        ui.add_enabled_ui(!locked, |ui| {
            if !multi {
                ui.horizontal(|ui| {
                    ui.strong("Location");
                    if ui.button(if self.mils { "mil" } else { "mm" }).clicked() {
                        self.toggle_units();
                    }
                });
                egui::Grid::new("compile mask size").show(ui, |ui| {
                    for (s, label) in self.fields.iter_mut().zip(["X", "Y", "Width", "Height"]) {
                        ui.label(label);
                        ui.add(egui::TextEdit::singleline(s).desired_width(118.));
                        ui.end_row();
                    }
                });
            } else {
                ui.weak("Only changed common properties will apply.");
            }
            ui.strong("Properties");
            ui.horizontal_wrapped(|ui| {
                ui.label("Border");
                ui.add(
                    egui::DragValue::new(&mut self.mask.width_um)
                        .range(10..=5000)
                        .suffix(" µm"),
                );
                ui.color_edit_button_srgb(&mut self.mask.border);
            });
            ui.horizontal(|ui| {
                ui.label("Fill Color");
                ui.color_edit_button_srgb(&mut self.mask.fill);
            });
            ui.checkbox(&mut self.mask.collapsed, "Collapsed and Disabled");
        });
        if locked && multi {
            ui.checkbox(&mut self.unlock_all, "Unlock all");
        } else {
            ui.checkbox(&mut self.mask.locked, "Locked");
        }
        if self.value().is_none() {
            ui.colored_label(
                Color32::ORANGE,
                "Check coordinates and positive width and height in mm or mil.",
            );
        }
    }
}

pub(super) fn bounds(v: &View, m: &Mask) -> Rect {
    let a = v.screen(m.start);
    if m.collapsed {
        Rect::from_min_size(a, Vec2::new(26., 17.))
    } else {
        Rect::from_two_pos(a, v.screen(m.end))
    }
}
fn toggle(r: Rect) -> Rect {
    Rect::from_min_size(r.min + Vec2::splat(4.), Vec2::splat(10.))
}
fn handles(r: Rect) -> [Pos2; 8] {
    [
        r.left_top(),
        r.center_top(),
        r.right_top(),
        r.right_center(),
        r.right_bottom(),
        r.center_bottom(),
        r.left_bottom(),
        r.left_center(),
    ]
}
fn render(p: &egui::Painter, v: &View, m: &Mask, selected: bool) {
    let rect = bounds(v, m);
    let [r, g, b] = m.fill;
    let [x, y, z] = m.border;
    let color = Color32::from_rgb(x, y, z);
    p.rect_filled(
        rect,
        0.,
        Color32::from_rgba_unmultiplied(r, g, b, if m.collapsed { 230 } else { 146 }),
    );
    p.rect_stroke(
        rect,
        0.,
        Stroke::new((m.width_um as f32 * v.camera.scale / 1000.).max(1.), color),
        egui::StrokeKind::Middle,
    );
    let t = toggle(rect);
    let pts = if m.collapsed {
        [t.left_top(), t.right_center(), t.left_bottom()]
    } else {
        [t.left_top(), t.right_top(), t.center_bottom()]
    };
    p.add(egui::Shape::convex_polygon(
        pts.to_vec(),
        color,
        Stroke::NONE,
    ));
    if selected && !m.collapsed && !m.locked {
        for at in handles(rect) {
            p.rect_filled(
                Rect::from_center_size(at, Vec2::splat(6.)),
                0.,
                Color32::from_rgb(17, 125, 64),
            );
        }
    }
}
pub(super) fn paint(p: &egui::Painter, v: &View, s: &ProjectState, selection: &Selection) {
    for m in s.schematic.sheets.iter().flat_map(|page| &page.masks) {
        render(p, v, m, selection.contains(m.id));
    }
}
impl DesktopApp {
    pub(super) fn directive_menu(&mut self, ui: &mut egui::Ui) {
        for (tool, label) in [
            (Tool::ParameterSet, "Parameter Set"),
            (Tool::Blanket, "Blanket"),
        ] {
            if ui
                .add_enabled(self.drawing_target().is_some(), egui::Button::new(label))
                .clicked()
            {
                self.start_directive(tool);
                ui.close();
            }
        }
        if ui
            .add_enabled(
                self.drawing_target().is_some(),
                egui::Button::new("Compile Mask"),
            )
            .on_disabled_hover_text("Switch to Editor to edit the shared source")
            .clicked()
        {
            self.bar_tool(Tool::CompileMask);
            self.status =
                "Compile Mask · click or Enter at two corners · Tab for Properties · Esc to finish"
                    .into();
            ui.close();
        }
        self.signal_button(ui, signal_tools::Page::Sheet, "Differential Pair…");
    }
    pub(super) fn mask_properties(&mut self, ui: &mut egui::Ui) -> bool {
        if self.block_editor.busy() {
            return false;
        }
        let placing = self.tool == Tool::CompileMask;
        let masks = if placing {
            if !self.placement_paused {
                ui.heading("Compile Mask");
                ui.label("Click two corners · Tab pauses for Properties");
                return true;
            }
            self.compile_mask.placing.into_iter().collect::<Vec<_>>()
        } else if self.tool == Tool::Select && !self.selection.ids.is_empty() {
            let Some(s) = self.state.as_ref() else {
                return false;
            };
            let masks = s
                .schematic
                .sheets
                .iter()
                .flat_map(|p| &p.masks)
                .filter(|m| self.selection.contains(m.id))
                .copied()
                .collect::<Vec<_>>();
            if masks.len() != self.selection.ids.len() {
                return false;
            }
            masks
        } else {
            return false;
        };
        if masks.is_empty() {
            return false;
        }
        let e = &mut self.compile_mask;
        if e.draft.as_ref().is_none_or(|d| d.originals != masks) {
            e.draft = Some(Draft::new(masks, self.preferences.wiring.mils));
        }
        let d = e.draft.as_mut().unwrap();
        d.show(ui);
        let numeric = d.numeric_value();
        let next = if placing { d.value() } else { numeric };
        if ui
            .add_enabled(
                next.is_some(),
                egui::Button::new(if placing { "Resume" } else { "Apply" }),
            )
            .clicked()
            && let Some(m) = next
        {
            if placing {
                e.placing = Some(m);
                if let Some(a) = e.corner {
                    let base = d.originals[0];
                    e.corner = Some(Point::new(
                        if a.x == base.start.x {
                            m.start.x
                        } else {
                            m.end.x
                        },
                        if a.y == base.start.y {
                            m.start.y
                        } else {
                            m.end.y
                        },
                    ));
                }
                e.draft = None;
                self.resume_interaction();
            } else {
                let base = d.originals[0];
                let mut masks = d.originals.clone();
                if masks.len() == 1 {
                    masks[0] = m;
                } else {
                    for old in &mut masks {
                        if base.width_um != m.width_um {
                            old.width_um = m.width_um;
                        }
                        if base.border != m.border {
                            old.border = m.border;
                        }
                        if base.fill != m.fill {
                            old.fill = m.fill;
                        }
                        if base.collapsed != m.collapsed {
                            old.collapsed = m.collapsed;
                        }
                        if d.unlock_all {
                            old.locked = false;
                        } else if base.locked != m.locked {
                            old.locked = m.locked;
                        }
                    }
                }
                e.draft = None;
                self.execute(Command::SetCompileMasks { masks });
            }
        }
        if placing
            && ui
                .add_enabled(
                    numeric.is_some(),
                    egui::Button::new("Place at entered coordinates"),
                )
                .clicked()
            && let Some(m) = numeric
            && self.execute_result(Command::SetCompileMasks { masks: vec![m] })
        {
            self.compile_mask.placing = Some(m);
            self.compile_mask.corner = None;
            self.compile_mask.draft = None;
            self.resume_interaction();
        }
        if ui.button("Cancel").clicked() {
            self.compile_mask.draft = None;
            if placing {
                self.bar_tool(Tool::Select);
            }
        }
        true
    }
    pub(super) fn mask_context(&mut self, ui: &mut egui::Ui, s: &ProjectState, v: &View) {
        let Some(id) = self.selection.wire_context.and_then(|at| {
            s.schematic
                .sheets
                .iter()
                .flat_map(|p| p.masks.iter().rev())
                .find(|m| bounds(v, m).contains(at) && self.allows(m.id))
                .map(|m| m.id)
        }) else {
            return;
        };
        if self.sch_filter.masks
            && ui
                .button("Properties")
                .on_hover_text("Compile Mask")
                .clicked()
        {
            if !self.selection.contains(id) {
                self.selection.replace(Some(id));
            }
            self.reveal(PanelTab::Properties);
            ui.close();
        }
    }

    pub(super) fn mask_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        v: &View,
        s: &ProjectState,
        pointer: Option<Pos2>,
    ) -> bool {
        let Some(page) = s.schematic.sheets.first() else {
            return false;
        };
        let p = ui.painter_at(v.rect);
        let step = self.snap_step();
        if self.tool == Tool::CompileMask {
            self.paint_sheet(&p, s, v, &self.selection);
            if response.secondary_clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Escape)) && !self.placement_paused
            {
                self.bar_tool(Tool::Select);
                self.status = "Compile Mask placement ended".into();
                return true;
            }
            if self.placement_paused {
                if let Some(mask) = self.compile_mask.placing {
                    render(&p, v, &mask, false);
                }
                return true;
            }
            let Some(pos) = pointer.or_else(|| response.hover_pos()) else {
                return true;
            };
            let at = v.native(pos, step);
            let q = v.screen(at);
            response
                .clone()
                .on_hover_cursor(egui::CursorIcon::Crosshair);
            let ink = Stroke::new(1., Color32::from_black_alpha(110));
            p.vline(q.x, v.rect.y_range(), ink);
            p.hline(v.rect.x_range(), q.y, ink);
            let e = &mut self.compile_mask;
            let mut m = e.placing.unwrap_or(Mask {
                id: Id::nil(),
                sheet_id: page.id,
                start: at,
                end: Point::new(at.x.saturating_add(12000000), at.y.saturating_add(6000000)),
                width_um: 100,
                border: [202, 40, 40],
                fill: [192, 192, 192],
                locked: false,
                collapsed: false,
            });
            if let Some(a) = e.corner {
                m.corners(a, at);
                render(
                    &p,
                    v,
                    &Mask {
                        collapsed: false,
                        ..m
                    },
                    false,
                );
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
                e.placing = Some(m);
                e.draft = None;
                self.pause_position = at;
                self.pause_properties();
            } else if response.clicked()
                || !ui.ctx().text_edit_focused() && ui.input(|i| i.key_pressed(egui::Key::Enter))
            {
                if e.corner.is_none() {
                    e.corner = Some(at);
                    self.status = "Compile Mask · choose opposite corner".into();
                } else if !m.valid() {
                    self.status =
                        "Use a positive width and height within the sheet coordinate range".into();
                } else if self.execute_result(Command::SetCompileMasks { masks: vec![m] }) {
                    self.compile_mask.corner = None;
                    self.compile_mask.placing = Some(m);
                    self.status = "Compile Mask · choose first corner · Esc to finish".into();
                }
            }
            return true;
        }
        if self.tool != Tool::Select
            || self.block_editor.busy()
            || self.dragging
            || self.drawing.busy()
            || !self.sch_filter.masks
            || self.sch_filter.text.active()
            || self.similar.picking
            || self.selection.rectangle.is_some()
        {
            return false;
        }
        let started = response.drag_started_by(egui::PointerButton::Primary);
        if self.compile_mask.resize.is_none()
            && let Some(at) = if started {
                ui.input(|i| i.pointer.press_origin())
            } else {
                response.hover_pos()
            }
        {
            for m in page.masks.iter().rev().filter(|m| self.allows(m.id)) {
                let rect = bounds(v, m);
                if !started && toggle(rect).contains(at) && self.admit_id(s, m.id, false) {
                    response
                        .clone()
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(if m.locked {
                            "Locked · unlock in Properties"
                        } else if m.collapsed {
                            "Expand Compile Mask"
                        } else {
                            "Collapse and disable Compile Mask"
                        });
                    if response.clicked() {
                        if m.locked {
                            self.selection.replace(Some(m.id));
                            self.reveal(PanelTab::Properties);
                        } else {
                            self.execute(Command::SetCompileMasks {
                                masks: vec![Mask {
                                    collapsed: !m.collapsed,
                                    ..*m
                                }],
                            });
                        }
                        return true;
                    }
                }
                if self.selection.single() == Some(m.id)
                    && !m.collapsed
                    && !m.locked
                    && let Some(k) = handles(rect).iter().position(|q| q.distance(at) < 5.)
                {
                    response.clone().on_hover_cursor(match k {
                        1 | 5 => egui::CursorIcon::ResizeVertical,
                        3 | 7 => egui::CursorIcon::ResizeHorizontal,
                        0 | 4 => egui::CursorIcon::ResizeNwSe,
                        _ => egui::CursorIcon::ResizeNeSw,
                    });
                    if started {
                        self.compile_mask.resize = Some((*m, k));
                        break;
                    }
                }
                if started
                    && rect.contains(at)
                    && self.admit_id(s, m.id, true)
                    && self.selection.ids.len() <= 1
                    && (self.selection.contains(m.id)
                        || self.primary_candidates(s, v, at).len() <= 1)
                {
                    if m.locked {
                        self.status = "Unlock Compile Mask in Properties".into();
                        return true;
                    }
                    self.pick_object(m.id, v.native(at, step), true, false);
                    break;
                }
            }
        }
        if let Some((mut m, k)) = self.compile_mask.resize {
            let Some(at) = pointer.or_else(|| ui.input(|i| i.pointer.interact_pos())) else {
                self.compile_mask.resize = None;
                return true;
            };
            if ui.input(|i| {
                i.key_pressed(egui::Key::Escape) || !i.focused || i.pointer.secondary_pressed()
            }) || !page.masks.contains(&m)
            {
                self.compile_mask.resize = None;
                return true;
            }
            let pt = v.native(at, step);
            if matches!(k, 0 | 6 | 7) {
                m.start.x = pt.x
            }
            if matches!(k, 0..=2) {
                m.start.y = pt.y
            }
            if matches!(k, 2..=4) {
                m.end.x = pt.x
            }
            if matches!(k, 4..=6) {
                m.end.y = pt.y
            }
            let mut preview = s.clone();
            preview.schematic.sheets[0].masks.retain(|x| x.id != m.id);
            self.paint_sheet(&p, &preview, v, &self.selection);
            render(&p, v, &m, true);
            if !ui.input(|i| i.pointer.primary_down()) {
                self.compile_mask.resize = None;
                if !response.drag_stopped_by(egui::PointerButton::Primary) {
                    return true;
                }
                if m.valid() {
                    self.execute(Command::SetCompileMasks { masks: vec![m] });
                } else {
                    self.status =
                        "Invalid size · move the handle without crossing the opposite edge".into();
                }
            }
            return true;
        }
        false
    }
}

#[test]
fn compile_mask_immediate_pause_allows_resume_but_not_zero_size_commit() {
    let start = Point::new(100000, 250000);
    let mask = Mask {
        id: Id::nil(),
        sheet_id: Id::nil(),
        start,
        end: start,
        width_um: 100,
        border: [0; 3],
        fill: [0; 3],
        locked: false,
        collapsed: false,
    };
    let mut draft = Draft::new(vec![mask], false);
    draft.mask.width_um = 250;
    draft.toggle_units();
    assert!(draft.mils);
    assert_eq!(draft.fields, ["10", "25", "0", "0"]);
    assert_eq!(draft.value().unwrap().width_um, 250);
    assert!(draft.numeric_value().is_none());
    draft.fields[2] = "10".into();
    assert!(draft.numeric_value().is_none());
    draft.fields[3] = "5".into();
    assert_eq!(
        draft.numeric_value().unwrap().end,
        Point::new(200000, 300000)
    );
    draft.fields[3] = "-5".into();
    assert!(draft.numeric_value().is_none());
}
