use super::*;
use egui::Key as K;
const BENDS: [(&str, CornerStyle, bool); 5] = [
    ("Any Angle", CornerStyle::AnyAngle, true),
    ("Horizontal first", CornerStyle::Orthogonal, true),
    ("Vertical first", CornerStyle::Orthogonal, false),
    ("Diagonal first", CornerStyle::Track45, true),
    ("Diagonal last", CornerStyle::Track45, false),
];

pub(super) fn transform_key(ui: &egui::Ui) -> Option<(u16, [bool; 2])> {
    ui.input(|i| {
        if i.modifiers.command || i.modifiers.ctrl {
            return None;
        }
        if i.key_pressed(K::Space) {
            Some((if i.modifiers.shift { 90 } else { 270 }, [false; 2]))
        } else if i.key_pressed(K::X) {
            Some((0, [true, false]))
        } else if i.key_pressed(K::Y) {
            Some((0, [false, true]))
        } else {
            None
        }
    })
}
impl DesktopApp {
    fn drawing_pick(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        v: &View,
        state: &ProjectState,
    ) -> bool {
        if !self.drawing_pickable()
            || self.selection.rectangle.is_some()
            || self.selection.origin.is_some()
        {
            return false;
        }
        let drag = r.drag_started_by(egui::PointerButton::Primary);
        if !drag && !r.clicked_by(egui::PointerButton::Primary) && !r.secondary_clicked() {
            return false;
        }
        let Some(pos) = (if drag {
            ui.input(|i| i.pointer.press_origin())
        } else {
            r.interact_pointer_pos()
        }) else {
            return false;
        };
        let s = &state.schematic.sheets[0];
        let p = ui.painter_at(v.rect);
        let ks = matching(
            s,
            self.sch_filter,
            &p,
            v,
            Rect::from_center_size(pos, Vec2::splat(8.)),
            true,
        );
        let e = &self.drawing;
        let mut handle = None;
        if drag && let [Key::Figure(i)] = e.selected.as_slice() {
            handle = handles(v, &s.graphics[*i])
                .into_iter()
                .filter(|(q, _)| q.distance(pos) <= 6.)
                .min_by(|a, b| a.0.distance(pos).total_cmp(&b.0.distance(pos)))
                .map(|(_, m)| m);
        }
        let shift = ui.input(|i| i.modifiers.shift);
        let circuit = self.selection.circuit_hit(pos)
            || self.sch_filter.wires && wire_at(state, v, pos).is_some()
            || self.sch_filter.components && schematic_component_at(state, v, pos, 4.).is_some();
        if ks.is_empty() && handle.is_none() {
            if !shift && !drag {
                self.drawing = Editor::default();
            }
            if shift && self.drawing.selected() && circuit {
                self.mixed();
                return true;
            }
            return false;
        }
        if shift && self.circuit_selected() {
            self.mixed();
            return true;
        }
        let selected = ks.iter().position(|k| e.selected.contains(k));
        if drag {
            if handle.is_none() && selected.is_none() {
                if circuit && self.circuit_selected() {
                    return false;
                }
                self.select_drawings(s, vec![ks[0]]);
            }
            let step = self.snap_step();
            let e = &mut self.drawing;
            e.gesture = Some(Gesture {
                origin: Some(v.native(pos, step)),
                items: e.selected.iter().map(|k| k.read(s)).collect(),
                mode: Mode::Move { held: true, handle },
            });
            self.status = "Release to place · Space rotates · Esc cancels".into();
            return true;
        }
        if r.secondary_clicked() {
            if selected.is_none() {
                self.select_drawings(s, vec![ks[0]]);
            }
            return false;
        }
        let now = ui.input(|i| i.time);
        if shift {
            let mut picked = e.selected.clone();
            if let Some(k) = ks.iter().find(|k| !picked.contains(k)) {
                picked.push(*k);
            } else {
                picked.retain(|k| *k != ks[0]);
            }
            self.select_drawings(s, picked);
        } else if r.double_clicked() && selected.is_some() {
            self.select_drawings(s, vec![ks[selected.unwrap()]]);
            self.reveal(PanelTab::Properties);
        } else if ks.len() == 1
            && !circuit
            && matches!(ks[0], Key::Text(_))
            && selected.is_some()
            && e.selected.len() == 1
            && e.clicked.is_some_and(|last| now - last > 0.3)
        {
            self.drawing.inline = Some(true);
        } else {
            let next = selected.map_or(0, |i| i + 1);
            if next == ks.len() && circuit {
                self.drawing = Editor::default();
                return false;
            }
            self.select_drawings(s, vec![ks[next % ks.len()]]);
            self.drawing.clicked = Some(now);
            if ks.len() > 1 || circuit {
                self.status =
                    "Overlapping objects · click again to cycle · double-click Properties".into();
            }
        }
        true
    }
    pub(in super::super) fn drawing_canvas(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        v: &View,
        state: &mut ProjectState,
    ) -> bool {
        if !self.check_drawing() {
            return true;
        }
        if !self.drawing.busy() && !self.drawing_pick(ui, r, v, state) {
            return false;
        }
        let mut e = std::mem::take(&mut self.drawing);
        let Some(s) = state.schematic.sheets.first_mut() else {
            return true;
        };
        if let Some(mut g) = e.gesture.take()
            && self.run_gesture(ui, r, v, s, &mut e, &mut g)
            && e.target.is_some()
        {
            e.gesture = Some(g);
        }
        self.drawing = e;
        true
    }
    pub(in super::super) fn drawing_overlay(&self, p: &egui::Painter, v: &View, s: &Sheet) {
        let e = &self.drawing;
        for &k in &e.selected {
            if match k {
                Key::Figure(i) => i < s.graphics.len(),
                Key::Text(i) => i < s.notes.len(),
            } {
                highlight(p, v, s, k);
            }
        }
        if let (Some(g), Some(q)) = (&e.gesture, e.cursor) {
            let pos = v.screen(q);
            let color = Color32::from_rgb(40, 110, 196);
            p.hline(
                v.rect.x_range(),
                pos.y,
                Stroke::new(1., color.gamma_multiply(0.55)),
            );
            p.vline(
                pos.x,
                v.rect.y_range(),
                Stroke::new(1., color.gamma_multiply(0.55)),
            );
            if let Mode::Place { bend, .. } = g.mode
                && let Some(a) = g.origin
                && matches!(&g.items[0],Item::Figure(f) if f.kind==Line)
            {
                let (_, style, forward) = BENDS[bend];
                if let [mid, _] = corner_path(a, q, style, forward).as_slice() {
                    p.extend(egui::Shape::dashed_line(
                        &[v.screen(*mid), pos],
                        Stroke::new(1.5, color),
                        4.,
                        3.,
                    ));
                }
            }
            if e.paused {
                p.rect_filled(v.rect, 0., Color32::from_black_alpha(70));
            }
            connection_hint(
                p,
                v.rect,
                pos,
                if e.paused {
                    "Paused · edit Properties then click to resume"
                } else {
                    &self.status
                },
            );
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn run_gesture(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        v: &View,
        s: &mut Sheet,
        e: &mut Editor,
        g: &mut Gesture,
    ) -> bool {
        let focus = ui.ctx().text_edit_focused() || egui::Popup::is_any_open(ui.ctx());
        let key = |k| !focus && ui.input(|i| i.key_pressed(k));
        let held = matches!(g.mode, Mode::Move { held: true, .. });
        let cancel = r.secondary_clicked()
            || key(K::Escape)
            || held && ui.input(|i| !i.focused || !i.pointer.primary_down() && !r.drag_stopped());
        if cancel {
            if !e.paused
                && let Mode::Place {
                    redraw: false,
                    previous,
                    ..
                } = &mut g.mode
                && g.origin.is_some()
                && matches!(g.items[0],Item::Figure(f) if f.kind==Line)
            {
                previous.clear();
                g.origin = None;
                self.status = "Line finished · click to start another · Esc exits".into();
                return true;
            }
            self.status = "Drawing canceled".into();
            *e = Editor::default();
            return false;
        }
        if e.paused {
            if r.clicked_by(egui::PointerButton::Primary) || key(K::Enter) {
                if properties::placement_valid(&g.items[0]) {
                    e.paused = false;
                    self.status = "Click or Enter to place · Esc cancels".into();
                } else {
                    self.status = "Check drawing properties before resuming".into();
                }
            }
            return true;
        }
        if key(K::Tab) && matches!(g.mode, Mode::Place { .. }) {
            e.paused = true;
            self.reveal(PanelTab::Properties);
            self.status = "Paused · click canvas to resume".into();
            return true;
        }
        if r.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if let Mode::Place {
            previous,
            redraw: false,
            ..
        } = &mut g.mode
            && matches!(g.items[0],Item::Figure(f) if f.kind==Line)
            && (key(K::Backspace) || key(K::Delete))
        {
            if let Some(a) = previous.pop() {
                s.graphics.pop();
                if !self.commit_drawing(e, s) {
                    return false;
                }
                g.origin = Some(a);
            } else {
                g.origin = None;
            }
            self.status = "Line · last vertex removed".into();
            return true;
        }
        let pos = r
            .hover_pos()
            .or_else(|| r.interact_pointer_pos())
            .filter(|p| v.rect.contains(*p));
        if held && r.drag_stopped() && pos.is_none() {
            self.status = "Move canceled".into();
            return false;
        }
        let Some(mut q) = pos.map(|p| v.native(p, self.snap_step())).or(e.cursor) else {
            return true;
        };
        if ui.input(|i| i.modifiers.alt)
            && let Some(a) = g.origin.or(e.cursor)
        {
            let a = *g.origin.get_or_insert(a);
            if q.x.abs_diff(a.x) > q.y.abs_diff(a.y) {
                q.y = a.y;
            } else {
                q.x = a.x;
            }
        } else if matches!(g.mode, Mode::Place { .. }) && matches!(g.items[0], Item::Text(_)) {
            g.origin = None;
        }
        e.cursor = Some(q);
        let click = if held {
            r.drag_stopped_by(egui::PointerButton::Primary)
        } else {
            r.clicked_by(egui::PointerButton::Primary) || key(K::Enter)
        };
        if !focus && let Some((turn, flip)) = transform_key(ui) {
            if let Mode::Place { bend, .. } = &mut g.mode
                && matches!(g.items[0],Item::Figure(f) if f.kind==Line)
            {
                if turn != 0 {
                    *bend = (*bend + if turn == 90 { 4 } else { 1 }) % 5;
                    self.status = format!("Line · {} · Space mode · Esc finish", BENDS[*bend].0);
                }
            } else if !matches!(
                g.mode,
                Mode::Move {
                    handle: Some(_),
                    ..
                }
            ) {
                let a = g.origin.unwrap_or(q);
                for item in &mut g.items {
                    if item.transform(a, a, turn, flip).is_none() {
                        self.status = "Drawing exceeds coordinate range".into();
                        return false;
                    }
                }
            }
        }
        let mut items = g.items.clone();
        match &mut g.mode {
            Mode::Place { bend, .. } => match &mut items[0] {
                Item::Text(t) => t.position = q,
                Item::Figure(f) => {
                    let Some(a) = g.origin else {
                        if click {
                            g.origin = Some(q);
                            self.status = if f.kind == Line {
                                format!(
                                    "Line · {} · Space mode · Backspace retract · Esc finish",
                                    BENDS[*bend].0
                                )
                            } else {
                                "Click opposite corner · Esc cancels".into()
                            };
                        }
                        return true;
                    };
                    f.start = a;
                    let (_, style, forward) = BENDS[*bend];
                    f.end = if f.kind == Line {
                        corner_path(a, q, style, forward)
                            .first()
                            .copied()
                            .unwrap_or(q)
                    } else {
                        q
                    };
                }
            },
            Mode::Move {
                handle: Some(mask), ..
            } => {
                if let Item::Figure(f) = &mut items[0] {
                    resize(f, *mask, q);
                }
            }
            _ => {
                for item in &mut items {
                    if item
                        .transform(g.origin.unwrap(), q, 0, [false; 2])
                        .is_none()
                    {
                        self.status = "Drawing exceeds coordinate range".into();
                        return false;
                    }
                }
            }
        }
        if !items.iter().all(Item::valid) {
            if click {
                self.status =
                    "Invalid drawing · choose distinct points and nonzero dimensions".into();
                if let Mode::Move { held, .. } = &mut g.mode {
                    *held = false;
                }
            }
            return true;
        }
        let replace = matches!(g.mode, Mode::Move { .. } | Mode::Place { redraw: true, .. });
        let ks = items
            .iter()
            .enumerate()
            .map(|(i, item)| item.put(s, if replace { Some(e.selected[i]) } else { None }))
            .collect::<Vec<_>>();
        if !click {
            return true;
        }
        if !self.commit_drawing(e, s) {
            return false;
        }
        match &mut g.mode {
            Mode::Place {
                previous,
                redraw: false,
                ..
            } => {
                if let Item::Figure(f) = items[0]
                    && f.kind == Line
                {
                    previous.push(f.start);
                    g.origin = Some(f.end);
                    self.status = "Line · continue · Backspace retract · Esc finish".into();
                } else {
                    g.origin = None;
                    self.status = "Click to place another · Tab Properties · Esc exits".into();
                }
                true
            }
            Mode::Paste { repeat: true } => {
                self.status = "Duplicate · click again or Esc to finish".into();
                true
            }
            _ => {
                e.select(s, ks);
                false
            }
        }
    }
}
