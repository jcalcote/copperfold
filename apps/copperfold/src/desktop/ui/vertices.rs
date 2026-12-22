use super::*;
use crate::desktop::surface;
use eda_engine::wire_edit::Span;

pub(super) fn path(s: &ProjectState, id: Id) -> Option<std::borrow::Cow<'_, eda_model::Wire>> {
    s.schematic
        .wires
        .iter()
        .find(|w| w.id == id)
        .map(std::borrow::Cow::Borrowed)
        .or_else(|| {
            eda_engine::bus::find(s, id)
                .map(|b| std::borrow::Cow::Owned(eda_engine::bus::as_wire(b)))
        })
}
pub(super) fn replace(
    bus: Option<&eda_model::schematic::Bus>,
    wire_id: Id,
    vertices: Vec<Coordinate>,
) -> Command {
    if let Some(b) = bus {
        Command::SetSchematicBus {
            sheet_id: b.sheet_id,
            bus_id: Some(b.id),
            entry: b.entry,
            width_um: b.width_um,
            color: b.color,
            vertices,
            split: false,
        }
    } else {
        Command::SetWireVertices { wire_id, vertices }
    }
}
pub(super) struct Vertices {
    original: eda_model::Wire,
    rows: Vec<Coordinate>,
    selected: usize,
}
impl From<&eda_model::Wire> for Vertices {
    fn from(w: &eda_model::Wire) -> Self {
        Self {
            original: w.clone(),
            rows: w
                .vertices
                .iter()
                .map(|p| Coordinate {
                    x: selection::width_mm(p.x),
                    y: selection::width_mm(p.y),
                    unit: Unit::Millimeter,
                })
                .collect(),
            selected: 0,
        }
    }
}
impl DesktopApp {
    pub(super) fn vertex_dialog(&mut self, ctx: &egui::Context) {
        if self
            .wire_vertices
            .as_ref()
            .is_some_and(|d| !self.wire_allowed(d.original.id))
        {
            self.wire_vertices = None;
            self.status = "Wire excluded by selection filter".into();
            return;
        }
        let Some(d) = &mut self.wire_vertices else {
            return;
        };
        let current = self.state.as_ref().and_then(|s| path(s, d.original.id));
        let current = current.as_deref();
        let bus = self
            .state
            .as_ref()
            .and_then(|s| eda_engine::bus::find(s, d.original.id));
        let mut command = None;
        let dialog = surface::dialog(ctx, "wire_vertex_editor").show(ctx, |ui| {
            ui.set_min_width(360.0);
            ui.heading(if bus.is_some() {
                "Bus Vertices"
            } else {
                "Wire Vertices"
            });
            let entry = bus.is_some_and(|b| b.entry);
            if bus.is_some() {
                let mil = d.rows[0].unit == Unit::Mil;
                if ui
                    .button(if mil {
                        "Convert to mm"
                    } else {
                        "Convert to mil"
                    })
                    .clicked()
                    && let Ok(points) = d
                        .rows
                        .iter()
                        .map(Coordinate::to_native)
                        .collect::<Result<Vec<_>, _>>()
                {
                    let value = |n| {
                        if mil {
                            selection::width_mm(n)
                        } else {
                            format!("{:.4}", n as f64 / 10000.)
                        }
                    };
                    d.rows = points
                        .into_iter()
                        .map(|q| Coordinate {
                            x: value(q.x),
                            y: value(q.y),
                            unit: if mil { Unit::Millimeter } else { Unit::Mil },
                        })
                        .collect();
                }
            }
            if current != Some(&d.original) {
                ui.label("The wire changed while editing.");
                if let Some(w) = current
                    && ui.button("Reload Wire").clicked()
                {
                    *d = w.into();
                }
            }
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    egui::Grid::new("wire_points")
                        .min_col_width(95.0)
                        .striped(true)
                        .show(ui, |ui| {
                            for name in if d.rows[0].unit == Unit::Mil {
                                ["Index", "X (mil)", "Y (mil)"]
                            } else {
                                ["Index", "X (mm)", "Y (mm)"]
                            } {
                                ui.strong(name);
                            }
                            ui.end_row();
                            for (i, point) in d.rows.iter_mut().enumerate() {
                                ui.selectable_value(&mut d.selected, i, (i + 1).to_string());
                                for value in [&mut point.x, &mut point.y] {
                                    if ui
                                        .add(egui::TextEdit::singleline(value).desired_width(95.0))
                                        .has_focus()
                                    {
                                        d.selected = i;
                                    }
                                }
                                ui.end_row();
                            }
                        });
                });
            ui.horizontal(|ui| {
                if !entry && ui.button("Add").clicked() {
                    let pos = d.selected;
                    d.rows.insert(pos + 1, d.rows[pos].clone());
                    d.selected += 1;
                }
                if ui
                    .add_enabled(d.rows.len() > 2, egui::Button::new("Remove"))
                    .clicked()
                {
                    d.rows.remove(d.selected);
                    d.selected = d.selected.min(d.rows.len() - 1);
                }
            });
            let points = d
                .rows
                .iter()
                .map(Coordinate::to_native)
                .collect::<Result<Vec<_>, _>>();
            let valid = points.as_ref().is_ok_and(|p| {
                bus.map_or_else(
                    || eda_engine::connectivity::valid_wire(p),
                    |b| {
                        let mut draft = b.clone();
                        draft.vertices.clone_from(p);
                        draft.valid()
                            && p.iter().collect::<std::collections::HashSet<_>>().len() == p.len()
                    },
                )
            });
            if !valid {
                ui.label(if entry {
                    "Entry must be diagonal with equal X and Y distances."
                } else {
                    "Use distinct vertices and valid X and Y values."
                });
            }
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
                if ui
                    .add_enabled(
                        valid
                            && current == Some(&d.original)
                            && points.as_ref().ok() != Some(&d.original.vertices),
                        egui::Button::new("Apply Vertices"),
                    )
                    .clicked()
                {
                    command = Some(replace(bus, d.original.id, d.rows.clone()));
                    ui.close();
                }
            });
        });
        if dialog.should_close() {
            self.wire_vertices = None;
        }
        if let Some(c) = command {
            self.execute(c);
        }
    }
}

pub(super) fn span_at(s: &ProjectState, v: &View, p: Pos2, id: Id) -> Option<Span> {
    let (_, edge) = wire_segment_at(s, v, p, id)?;
    if eda_engine::bus::find(s, id).is_some_and(|b| b.entry) {
        return None;
    }
    let w = path(s, id)?;
    let distance = |span: &Span| {
        let a = v.screen(span.a);
        let d = v.screen(span.b) - a;
        (a + d * ((p - a).dot(d) / d.length_sq().max(f32::EPSILON)).clamp(0., 1.)).distance_sq(p)
    };
    eda_engine::wire_edit::segments(s, &w)
        .into_iter()
        .filter(|sp| sp.edge == edge)
        .min_by(|l, r| distance(l).total_cmp(&distance(r)))
}

impl DesktopApp {
    pub(super) fn single_wire_handle(
        &self,
        s: &ProjectState,
        v: &View,
        p: Pos2,
    ) -> Option<(Id, usize)> {
        let id = self
            .selection
            .single()
            .filter(|id| self.wire_allowed(*id))?;
        wire_vertex_at(s, v, p, id).or_else(|| {
            if eda_engine::bus::find(s, id).is_some() {
                None
            } else {
                wire_segment_at(s, v, p, id)
            }
        })
    }
    pub(super) fn endpoint_hotspot(
        &self,
        s: &ProjectState,
        v: &View,
        p: Pos2,
        id: Id,
    ) -> Option<Point> {
        if !self.preferences.wiring.electrical {
            return None;
        }
        schematic_hotspot_radius(
            s,
            v,
            p,
            self.snap_step(),
            Some(id),
            f32::from(self.preferences.wiring.radius.clamp(1, 64)),
        )
    }
    pub(super) fn vertex_target(&self, s: &ProjectState, v: &View, p: Pos2) -> Point {
        if let Some((id, i)) = self.wire_vertex_drag
            && let Some(w) = path(s, id)
            && (i == 0 || i + 1 == w.vertices.len())
            && let Some(at) = self.endpoint_hotspot(s, v, p, id)
        {
            return at;
        }
        v.native(p, self.snap_step())
    }
    pub(super) fn wire_feedback(
        &self,
        p: &egui::Painter,
        r: &egui::Response,
        s: &ProjectState,
        v: &View,
    ) {
        let red = Color32::from_rgb(225, 33, 30);
        for span in &self.selection.segments {
            if !self.selection.contains(span.wire) {
                continue;
            }
            let ends = [v.screen(span.a), v.screen(span.b)];
            p.line_segment(ends, Stroke::new(2.5, red));
            for at in ends {
                p.rect_filled(Rect::from_center_size(at, Vec2::splat(7.)), 0., red);
            }
        }
        if let Some(pos) = r.hover_pos()
            && let Some(id) = self.selection.single()
            && let Some(w) = path(s, id)
        {
            let ink = Color32::from_rgb(5, 127, 176);
            if let Some((_, i)) = wire_vertex_at(s, v, pos, id) {
                p.circle_stroke(v.screen(w.vertices[i]), 6., Stroke::new(1.5, ink));
                p.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            } else if let Some((_, i)) = wire_segment_at(s, v, pos, id) {
                let a = v.screen(w.vertices[i]);
                let b = v.screen(w.vertices[i + 1]);
                p.ctx().set_cursor_icon(if a.x == b.x {
                    egui::CursorIcon::ResizeHorizontal
                } else if a.y == b.y {
                    egui::CursorIcon::ResizeVertical
                } else {
                    egui::CursorIcon::Grab
                });
                if self.selection.segments.is_empty() {
                    p.line_segment([a, b], Stroke::new(2., ink));
                }
            }
        }
    }
    pub(super) fn delete_spans(&mut self) {
        if self.execute_result(Command::DeleteWireSegments {
            segments: self.selection.segments.clone(),
        }) {
            self.selection.replace(None);
        }
    }
    fn remove_vertex(&mut self, id: Id, i: usize) {
        let Some(w) = self.state.as_ref().and_then(|s| path(s, id)) else {
            return;
        };
        if w.vertices.len() <= 2 || i >= w.vertices.len() {
            self.status = "Select the segment to delete the last wire span".into();
            return;
        }
        let mut path = w.vertices.clone();
        path.remove(i);
        self.execute(replace(
            self.state
                .as_ref()
                .and_then(|s| eda_engine::bus::find(s, id)),
            id,
            path.into_iter().map(coordinate).collect(),
        ));
    }
    pub(super) fn wire_edit_keys(&mut self, ui: &egui::Ui) -> bool {
        if !self.tab.is_schematic()
            || self.tool != Tool::Select
            || ui.ctx().egui_wants_keyboard_input()
            || egui::Popup::is_any_open(ui.ctx())
        {
            return false;
        }
        if !self.selection.segments.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.selection.segments.clear();
            self.status = "Whole wire selected".into();
            return true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            if let Some((id, i)) = self.wire_vertex_drag.take().or(self
                .selection
                .held_vertex
                .take()
                .filter(|_| ui.input(|i| i.pointer.primary_down())))
            {
                self.dragging = false;
                self.remove_vertex(id, i);
                return true;
            }
            if !self.selection.segments.is_empty() {
                self.delete_spans();
                return true;
            }
            if self.dragging || ui.input(|i| i.pointer.primary_down()) {
                return true;
            }
        }
        false
    }
    pub(super) fn insert_vertex(&mut self, w: &eda_model::Wire, span: Span, v: &View, at: Pos2) {
        let mut draft = Vertices::from(w);
        draft.selected = span.edge + 1;
        let pos = segment_snap(v, at, self.snap_step(), &[span.a, span.b])
            .map_or_else(|| v.native(at, self.snap_step()), |(_, p)| p);
        draft.rows.insert(
            draft.selected,
            Coordinate {
                x: selection::width_mm(pos.x),
                y: selection::width_mm(pos.y),
                unit: Unit::Millimeter,
            },
        );
        self.wire_vertices = Some(draft);
    }
    pub(super) fn wire_menu(&mut self, ui: &mut egui::Ui, s: &ProjectState, v: &View) {
        let Some(at) = self.selection.wire_context else {
            return;
        };
        let Some(id) = wire_at(s, v, at).filter(|id| self.wire_allowed(*id)) else {
            return;
        };
        let Some(w) = path(s, id) else {
            return;
        };
        let kind = if eda_engine::bus::find(s, id).is_some() {
            "Bus"
        } else {
            "Wire"
        };
        if let Some((_, i)) = wire_vertex_at(s, v, at, id) {
            if ui.button(format!("Edit {kind} Vertex {}", i + 1)).clicked() {
                self.wire_vertices = Some(Vertices {
                    selected: i,
                    ..w.as_ref().into()
                });
                ui.close();
            }
            if w.vertices.len() > 2 && ui.button(format!("Delete {kind} Vertex")).clicked() {
                self.remove_vertex(id, i);
                ui.close();
            }
        } else if let Some(span) = span_at(s, v, at, id) {
            if ui.button(format!("Insert {kind} Vertex…")).clicked() {
                self.insert_vertex(&w, span, v, at);
                ui.close();
            }
            if ui.button(format!("Delete {kind} Segment")).clicked() {
                self.selection.segments = vec![span];
                self.delete_spans();
                ui.close();
            }
        }
    }
}
