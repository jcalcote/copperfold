use super::*;
use egui::Key as K;
pub(super) const BENDS: [(&str, CornerStyle, bool); 5] = [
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
// A later hover can be delivered with the click in one frame. Both
// hover_pos and interact_pointer_pos then point at the next target.
pub(in super::super) fn release_position(
    ui: &egui::Ui,
    r: &egui::Response,
    button: egui::PointerButton,
) -> Option<Pos2> {
    let pos = ui.input(|i| {
        i.events.iter().rev().find_map(|event| match event {
            egui::Event::PointerButton {
                pos,
                button: b,
                pressed: false,
                ..
            } if *b == button => Some(*pos),
            _ => None,
        })
    })?;
    Some(
        ui.ctx()
            .layer_transform_from_global(r.layer_id)
            .map_or(pos, |t| t * pos),
    )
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
        let vertex_key = ui.input(|i| {
            i.pointer.primary_down() && (i.key_pressed(K::Insert) || i.key_pressed(K::Delete))
        }) && self.drawing.selected()
            && r.contains_pointer();
        let drag = r.drag_started_by(egui::PointerButton::Primary) || vertex_key;
        if !drag && !r.clicked_by(egui::PointerButton::Primary) && !r.secondary_clicked() {
            return false;
        }
        let Some(pos) = (if drag {
            ui.input(|i| i.pointer.press_origin())
        } else {
            let button = if r.secondary_clicked() {
                egui::PointerButton::Secondary
            } else {
                egui::PointerButton::Primary
            };
            release_position(ui, r, button).or_else(|| r.interact_pointer_pos())
        }) else {
            return false;
        };
        let s = &state.schematic.sheets[0];
        let p = ui.painter_at(v.rect);
        let mut ks = matching(
            s,
            self.sch_filter,
            &p,
            v,
            Rect::from_center_size(pos, Vec2::splat(8.)),
            true,
        );
        let e = &self.drawing;
        ks.retain(|k| {
            self.admit(
                if matches!(k, Key::Text(_)) {
                    "Text"
                } else {
                    "Graphic"
                },
                drag && e.selected.contains(k),
            )
        });
        let mut handle = None;
        if let [Key::Figure(i)] = e.selected.as_slice() {
            handle = handles(v, &s.graphics[*i])
                .into_iter()
                .filter(|(q, _)| q.distance(pos) <= 6.)
                .min_by(|a, b| a.0.distance(pos).total_cmp(&b.0.distance(pos)))
                .map(|(_, m)| m);
            let g = &s.graphics[*i];
            if handle.is_none() && drag {
                let near = render::outline(g, v).array_windows().any(|&[a, b]| {
                    let d = b - a;
                    (a + d * ((pos - a).dot(d) / d.length_sq().max(1e-8)).clamp(0., 1.))
                        .distance(pos)
                        <= 5. + g.width_mm() as f32 * v.camera.scale / 2.
                });
                handle = match g.kind {
                    Arc | Circle if near => Some(Handle::Radius),
                    Polygon | Line => edge_at(v, g, pos).map(Handle::Edge),
                    _ => None,
                };
            }
        }
        if let [Key::Text(i)] = e.selected.as_slice()
            && s.notes[*i].table().is_none()
            && let Some(g) = frame_rect(&s.notes[*i])
        {
            handle = handles(v, &g)
                .into_iter()
                .filter(|(q, _)| q.distance(pos) <= 6.)
                .min_by(|a, b| a.0.distance(pos).total_cmp(&b.0.distance(pos)))
                .map(|(_, h)| h);
        }
        let shift = self.navigation.primary.shift;
        let circuit = self.selection.circuit_hit(pos)
            || self.sch_filter.wires && wire_at(state, v, pos).is_some()
            || self.sch_filter.components && schematic_component_at(state, v, pos, 4.).is_some();
        if ks.is_empty() && (!drag || handle.is_none()) {
            if !shift
                && !drag
                && (!self.keep_blank()
                    || circuit && !self.primary_candidates(state, v, pos).is_empty())
            {
                self.drawing = Editor::default();
            }
            if shift
                && self.drawing.selected()
                && circuit
                && self
                    .drawing
                    .selected
                    .iter()
                    .any(|k| matches!(k, Key::Figure(_)))
            {
                self.mixed();
                return true;
            }
            return false;
        }
        if self.mixed_text() && drag {
            self.status = "Select one family to move".into();
            return true;
        }
        if shift && self.circuit_selected() && !ks.is_empty() {
            let mut keys = self.drawing.selected.clone();
            if keys.contains(&ks[0]) {
                keys.retain(|k| *k != ks[0])
            } else {
                keys.push(ks[0])
            }
            self.select_mixed_text(s, keys);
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
            if e.selected.iter().any(|k| k.read(s).locked()) {
                self.status = "Unlock drawing in Properties first".into();
                return true;
            }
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
            self.drawing.panel.context = match self.drawing.selected.as_slice() {
                [Key::Figure(i)] if matches!(s.graphics[*i].kind, Line | Polygon) => {
                    handles(v, &s.graphics[*i])
                        .into_iter()
                        .filter(|(q, _)| q.distance(pos) <= 6.)
                        .min_by(|a, b| a.0.distance(pos).total_cmp(&b.0.distance(pos)))
                        .and_then(|(_, h)| {
                            if let Handle::Vertex(j) = h {
                                Some(j)
                            } else {
                                None
                            }
                        })
                }
                _ => None,
            };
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
            let k = ks[selected.unwrap()];
            self.select_drawings(s, vec![k]);
            if let Key::Figure(i) = k {
                self.drawing.edge = edge_at(v, &s.graphics[i], pos);
            }
            self.reveal(PanelTab::Properties);
        } else if let [Key::Figure(i)] = e.selected.as_slice()
            && selected.is_some()
            && let Some(edge) = edge_at(v, &s.graphics[*i], pos)
            && e.edge != Some(edge)
        {
            self.drawing.edge = Some(edge);
            self.status =
                "Segment selected · hold and Insert to add a vertex · click again to cycle".into();
        } else if ks.len() == 1
            && !circuit
            && matches!(ks[0], Key::Text(i) if s.notes[i].table().is_none()&&!s.notes[i].locked())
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
        if let [Key::Text(i)] = self.drawing.selected.as_slice() {
            let t = &s.notes[*i];
            let q = v.native(pos, 0.);
            let local = Point::new(q.x - t.position.x, q.y - t.position.y);
            if let Some(cell) = eda_engine::sheet_text::layout::hit_cell(t, local) {
                self.drawing.panel.cell = cell;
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
                highlight(p, v, s, k, e.edge);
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
            if let Mode::Place { previous, bend, .. } = &g.mode
                && let Item::Figure(f) = &g.items[0]
            {
                placement::preview(p, v, f, previous, *bend, q);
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
            || held
                && ui.input(|i| {
                    !i.focused || !i.pointer.primary_down() && !i.pointer.primary_released()
                });
        if cancel {
            if let Mode::Place { previous, .. } = &mut g.mode
                && matches!(&g.items[0],Item::Figure(f) if f.kind==Image)
                && previous.pop().is_some()
            {
                g.origin = None;
                e.paused = false;
                self.status = "Image · choose first corner · Esc exits".into();
                return true;
            }
            if !e.paused
                && let Mode::Place {
                    redraw, previous, ..
                } = &mut g.mode
                && !previous.is_empty()
                && let Item::Figure(f) = &g.items[0]
                && (matches!(f.kind, Line | Polygon) || f.kind == Bezier && r.secondary_clicked())
            {
                let needed = match f.kind {
                    Line => 2,
                    Polygon => 3,
                    _ => usize::MAX,
                };
                if previous.len() >= needed {
                    let mut item = f.clone();
                    item.collapsed = false;
                    item.set_points(previous);
                    if !item.valid() {
                        self.status = "Invalid vertices · Backspace retracts".into();
                        return true;
                    }
                    let k =
                        Item::Figure(item).put(s, if *redraw { Some(e.selected[0]) } else { None });
                    if !self.commit_drawing(e, s) {
                        return false;
                    }
                    if *redraw {
                        e.select(s, vec![k]);
                        return false;
                    }
                } else if *redraw {
                    *e = Editor::default();
                    self.status = "Redraw canceled".into();
                    return false;
                }
                previous.clear();
                g.origin = None;
                self.status = format!("{} · click to start another · Esc exits", kind_name(f.kind));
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
        if let Mode::Place { previous, .. } = &mut g.mode
            && let Item::Figure(f) = &g.items[0]
            && (key(K::Backspace) || key(K::Delete))
        {
            previous.pop();
            g.origin = previous.last().copied();
            self.status = format!("{} · last point removed", kind_name(f.kind));
            return true;
        }
        let pos = self
            .navigation
            .logical_cursor()
            .or_else(|| release_position(ui, r, egui::PointerButton::Primary))
            .or_else(|| r.hover_pos())
            .or_else(|| r.interact_pointer_pos())
            .filter(|p| v.rect.contains(*p));
        if held && r.drag_stopped() && pos.is_none() {
            self.status = "Move canceled".into();
            return false;
        }
        let Some(mut q) = pos.map(|p| v.native(p, self.snap_step())).or(e.cursor) else {
            return true;
        };
        // Capture precise off-grid drawing vertices without creating an
        // electrical attachment. Explicit grid override disables capture too.
        if let Some(pos) = pos
            && self.snap_step() > 0.
            && matches!(
                g.mode,
                Mode::Place { .. }
                    | Mode::Move {
                        handle: Some(Handle::Vertex(_) | Handle::Insert(_)),
                        ..
                    }
            )
            && matches!(g.items[0], Item::Figure(_))
        {
            let mut best = 5.;
            for p in s.graphics.iter().flat_map(SheetGraphic::points) {
                let d = v.screen(p).distance(pos);
                if d < best {
                    best = d;
                    q = p;
                }
            }
        }
        let corner = if let Mode::Place { previous, .. } = &g.mode
            && (matches!(&g.items[0],Item::Text(t) if t.frame().is_some())
                || matches!(&g.items[0],Item::Figure(f) if f.kind==Image))
        {
            previous.first().copied()
        } else {
            None
        };
        if ui.input(|i| i.modifiers.alt)
            && corner.is_none()
            && let Some(a) = g.origin.or(e.cursor)
        {
            let a = *g.origin.get_or_insert(a);
            if q.x.abs_diff(a.x) > q.y.abs_diff(a.y) {
                q.y = a.y;
            } else {
                q.x = a.x;
            }
        } else if let Some(a) = corner {
            if ui.input(|i| i.modifiers.alt) {
                let size = q.x.abs_diff(a.x).min(q.y.abs_diff(a.y)) as i64;
                q = Point::new(
                    a.x + (q.x - a.x).signum() * size,
                    a.y + (q.y - a.y).signum() * size,
                );
            }
        } else if matches!(g.mode, Mode::Place { .. }) && matches!(g.items[0], Item::Text(_)) {
            g.origin = None;
        }
        e.cursor = Some(q);
        let click = if held {
            ui.input(|i| i.pointer.primary_released())
        } else {
            r.clicked_by(egui::PointerButton::Primary) || key(K::Enter)
        };
        if !focus && let Some((turn, flip)) = transform_key(ui) {
            if let Mode::Place { bend, .. } = &mut g.mode
                && matches!(&g.items[0],Item::Figure(f) if f.kind==Line)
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
            Mode::Place { previous, bend, .. } => match &mut items[0] {
                Item::Text(t) if t.frame().is_some() => {
                    if let Some(a) = corner {
                        set_frame(t, a, q);
                    } else if click {
                        previous.push(q);
                        g.origin = Some(q);
                        self.status = "Text Frame · click opposite corner · Esc cancels".into();
                        return true;
                    } else {
                        t.position = q;
                    }
                }
                Item::Text(t) => t.position = q,
                Item::Figure(f) if f.kind == Image => {
                    if !click {
                        return true;
                    }
                    let Some(a) = corner else {
                        previous.push(q);
                        g.origin = Some(q);
                        self.status =
                            "Image · choose opposite corner to browse · Esc restarts".into();
                        return true;
                    };
                    f.start = a;
                    f.end = q;
                    picture::normalize(f);
                    if f.start.x == f.end.x || f.start.y == f.end.y {
                        self.status = "Image · choose a nonzero width and height".into();
                        return true;
                    }
                    match picture::browse(f.image.as_mut().unwrap()) {
                        Ok(true) => {}
                        Ok(false) => {
                            previous.clear();
                            g.origin = None;
                            self.status = "Image canceled · choose first corner · Esc exits".into();
                            return true;
                        }
                        Err(err) => {
                            self.status = format!("Image · {err:#} · click to retry");
                            return true;
                        }
                    }
                }
                Item::Figure(f) => {
                    if !placement::place(f, previous, *bend, q, click, &mut self.status) {
                        g.origin = previous.last().copied();
                        return true;
                    }
                }
            },
            Mode::Move {
                handle: Some(handle),
                ..
            } => {
                if let Item::Text(t) = &mut items[0]
                    && let Some(mut rect) = frame_rect(t)
                {
                    resize(&mut rect, *handle, g.origin.unwrap(), q, false);
                    set_frame(t, rect.start, rect.end);
                }
                if let Item::Figure(f) = &mut items[0] {
                    if matches!(f.kind, Line | Polygon) {
                        if let Handle::Vertex(i) = *handle
                            && key(K::Delete)
                        {
                            *handle = Handle::Remove(i);
                        }
                        if let Handle::Edge(i) = *handle
                            && key(K::Insert)
                        {
                            *handle = Handle::Insert(i);
                        }
                        e.edge = if let Handle::Edge(i) = *handle {
                            Some(i)
                        } else {
                            None
                        };
                    }
                    if !resize(
                        f,
                        *handle,
                        g.origin.unwrap(),
                        q,
                        ui.input(|i| i.modifiers.ctrl),
                    ) {
                        self.status =
                            "Invalid edit · check minimum vertices or arc geometry".into();
                        return !click;
                    }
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
        if let Mode::Paste { repeat } = g.mode {
            let rotation = match &items[0] {
                Item::Text(t) => t.frame().map_or(t.rotation, |f| f.turn),
                Item::Figure(f) => f.image.as_ref().map_or(0, |v| v.turn),
            };
            self.status = format!(
                "{} · {}, {} mm · {}° · Space rotates · Esc cancels",
                if repeat { "Duplicate" } else { "Paste" },
                selection::width_mm(q.x),
                selection::width_mm(q.y),
                rotation
            );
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
                previous.clear();
                if let Item::Figure(f) = &items[0]
                    && f.kind == Bezier
                {
                    previous.push(f.end);
                    g.origin = Some(f.end);
                    self.status =
                        "Bezier · choose next control · right-click to restart · Esc exits".into();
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
