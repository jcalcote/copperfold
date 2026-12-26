use super::*;
use eda_engine::directives as engine;
use eda_model::{
    directives::*,
    schematic::{FillStyle, GraphicFill, GraphicStyle, PenStyle, SymbolField, TextAnchor},
};
mod properties;
#[derive(Default)]
pub(super) struct Editor {
    placement: Option<Directive>,
    owner: Option<drawing::Target>,
    corners: Vec<Point>,
    mode: u8,
    drag: Option<(Directive, Handle, Point)>,
    draft: Option<(Directive, Directive)>,
    search: String,
    filter: u8,
    row: Option<usize>,
    focus: bool,
    choose: Option<(Directive, Vec<(Id, String)>)>,
}
#[derive(Clone, Copy)]
enum Handle {
    Move,
    Vertex(usize),
    Edge(usize),
    Text(Option<usize>),
}
fn template(tool: Tool, sheet: Id) -> Directive {
    let kind = if tool == Tool::Blanket {
        Kind::Blanket(Blanket {
            vertices: vec![],
            width_um: 120,
            collapsed: false,
            exclude: Default::default(),
            style: GraphicStyle {
                pen: PenStyle::Dash,
                fill: Some(GraphicFill {
                    style: FillStyle::Solid,
                    color: [255; 3],
                    alpha: 75,
                }),
                ..Default::default()
            },
        })
    } else {
        Kind::Set(ParameterSet {
            position: Point::default(),
            style: Marker::Large,
            caption: "Parameter Set".into(),
            caption_offset: Point::new(500000, -1000000),
            length: 1_000_000,
            rotation: 0,
            hidden: false,
            fields: vec![],
            target: None,
        })
    };
    Directive {
        id: Id::nil(),
        sheet_id: sheet,
        color: [208, 31, 39],
        source: None,
        locked: false,
        kind,
    }
}
fn toggle(b: &Blanket, v: &View) -> Rect {
    let origin = b
        .vertices
        .iter()
        .map(|p| v.screen(*p))
        .reduce(Pos2::min)
        .unwrap_or_default();
    Rect::from_min_size(origin + Vec2::splat(4.), Vec2::splat(11.))
}
pub(super) fn segments(d: &Directive, v: &View) -> Vec<(Pos2, Pos2)> {
    let mut result = vec![];
    match &d.kind {
        Kind::Set(p) => {
            let path = engine::marker(p);
            if matches!(p.style, Marker::Small | Marker::Large | Marker::Diamond)
                && let Some(&q) = path.first()
            {
                result.push((v.screen(p.position), v.screen(q)))
            }
            result.extend(edges(&path).map(|(a, b)| (v.screen(a), v.screen(b))));
        }
        Kind::Blanket(b) if b.collapsed => {
            let r = toggle(b, v);
            result.push((r.left_top(), r.right_bottom()))
        }
        Kind::Blanket(b) => {
            result.extend(edges(&b.vertices).map(|(a, b)| (v.screen(a), v.screen(b))))
        }
    }
    result
}
fn add(a: Point, b: Point) -> Point {
    Point::new(a.x + b.x, a.y + b.y)
}
fn sub(a: Point, b: Point) -> Point {
    Point::new(a.x - b.x, a.y - b.y)
}
pub(super) fn text_boxes(d: &Directive, v: &View) -> Vec<(Option<usize>, Rect)> {
    let Kind::Set(p) = &d.kind else { return vec![] };
    engine::labels(p, d.color)
        .into_iter()
        .map(|(i, l)| {
            let (x, y, w, h) = l.metrics();
            let r = egui::emath::Rot2::from_angle((l.angle as f32).to_radians());
            let at = v.screen(add(p.position, l.offset));
            let q = |x: f64, y: f64| at + r * Vec2::new(x as f32, y as f32) * v.camera.scale;
            (i, Rect::from_two_pos(q(x, y), q(x + w, y + h)).expand(1.))
        })
        .collect()
}
fn dash(p: &egui::Painter, points: &[Pos2], ink: Color32) {
    p.extend(egui::Shape::dashed_line(
        points,
        Stroke::new(1., ink),
        4.,
        3.,
    ));
}
fn render(p: &egui::Painter, v: &View, d: &Directive, selected: bool, preview: bool) {
    let ink = rgb(d.color);
    let green = Color32::from_rgb(7, 118, 70);
    match &d.kind {
        Kind::Blanket(b) => {
            if preview {
                for (a, b) in segments(d, v) {
                    dash(p, &[a, b], ink)
                }
            }
            let r = toggle(b, v);
            let triangle = if b.collapsed {
                p.rect_filled(r.expand(4.), 2., Color32::LIGHT_GRAY);
                [r.left_top(), r.right_center(), r.left_bottom()]
            } else {
                [r.left_top(), r.right_top(), r.center_bottom()]
            };
            p.add(egui::Shape::convex_polygon(
                triangle.to_vec(),
                ink,
                Stroke::NONE,
            ));
            if selected && !b.collapsed {
                for (a, z) in segments(d, v) {
                    dash(p, &[a, z], green);
                    for (at, size) in [(a, 7.), (a.lerp(z, 0.5), 5.)] {
                        p.rect_filled(Rect::from_center_size(at, Vec2::splat(size)), 0., green);
                    }
                }
            }
        }
        Kind::Set(set) => {
            let start = v.screen(set.position);
            let mut bounds = Rect::from_center_size(start, Vec2::splat(5.));
            for (a, b) in segments(d, v) {
                bounds.extend_with(a);
                bounds.extend_with(b);
                p.line_segment([a, b], Stroke::new((0.15 * v.camera.scale).max(1.1), ink));
            }
            if set.style == Marker::Dot {
                p.circle_filled(start, (0.3 * v.camera.scale).max(1.), ink);
            }
            for (id, label) in engine::labels(set, d.color) {
                let anchor = v.screen(add(set.position, label.offset));
                if id.is_some() && (d.source.is_none() || selected) {
                    dash(p, &[start, anchor], ink.gamma_multiply(0.58))
                }
                symbol_fields::paint(
                    p,
                    anchor,
                    v.camera.scale,
                    &label,
                    rgb(label.font.color.unwrap_or(d.color)),
                );
            }
            if selected {
                let r = bounds.expand(3.);
                dash(
                    p,
                    &[
                        r.left_top(),
                        r.right_top(),
                        r.right_bottom(),
                        r.left_bottom(),
                        r.left_top(),
                    ],
                    green,
                );
                p.rect_filled(Rect::from_center_size(start, Vec2::splat(5.)), 0., green);
            }
        }
    }
}
pub(super) fn paint(p: &egui::Painter, v: &View, s: &ProjectState, sel: &Selection) {
    let lettering = engine::display_overrides(s);
    for d in s.schematic.sheets.iter().flat_map(|p| &p.directives) {
        render(
            p,
            v,
            lettering.get(&d.id).unwrap_or(d),
            sel.contains(d.id),
            false,
        )
    }
}
fn polygon(points: &[Point]) -> Vec<Point> {
    match points {
        [a, b] => vec![*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y)],
        _ => points.to_vec(),
    }
}
fn constrained(a: Point, p: Point, mode: u8) -> Point {
    let delta = sub(p, a);
    let min = delta.x.abs().min(delta.y.abs());
    match mode {
        1 => {
            if delta.x.abs() > delta.y.abs() {
                Point::new(p.x, a.y)
            } else {
                Point::new(a.x, p.y)
            }
        }
        2 => Point::new(a.x + delta.x.signum() * min, a.y + delta.y.signum() * min),
        _ => p,
    }
}
impl Editor {
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub(super) fn choosing(&self) -> bool {
        self.choose.is_some()
    }

    pub(super) fn reset_interaction(&mut self) {
        if self.pending() {
            self.placement = None;
            self.drag = None;
            self.choose = None;
            self.corners.clear();
        } else {
            *self = Self::default();
        }
    }
}

impl DesktopApp {
    pub(super) fn finish_directive_first(&mut self) -> bool {
        if !self.directive.pending() {
            return false;
        }
        self.reveal(PanelTab::Properties);
        self.status = "Apply or cancel the pending directive edit in Properties first".into();
        true
    }
    pub(super) fn start_directive(&mut self, tool: Tool) {
        if self.finish_directive_first() {
            return;
        }
        let Some(target) = self.drawing_target() else {
            return;
        };
        self.bar_tool(tool);
        self.last_directive = Some(tool);
        self.directive.owner = Some(target);
        self.directive.placement = Some(template(tool, target.sheet));
        self.status=if tool==Tool::Blanket{"Blanket · click corners · Enter or right-click closes · Backspace removes last · Space changes corner mode"}else{"Parameter Set · click or Enter to attach · Tab for Properties · Space to rotate · X/Y to mirror"}.into();
    }
    fn directive_snap(&self, s: &ProjectState, v: &View, pos: Pos2) -> Point {
        let grid = v.native(pos, self.snap_step());
        let Some(page) = s.schematic.sheets.first() else {
            return grid;
        };
        let area = page
            .directives
            .iter()
            .filter_map(|d| match &d.kind {
                Kind::Blanket(b) => Some(b),
                _ => None,
            })
            .flat_map(|b| edges(&b.vertices))
            .filter_map(|(a, b)| segment_snap_radius(v, pos, self.snap_step(), &[a, b], 8.))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        area.map(|(_, p)| p)
            .or_else(|| self.wire_hotspot(s, v, pos))
            .or_else(|| buses::snap(s, v, pos, self.snap_step()))
            .or_else(|| {
                page.symbols
                    .iter()
                    .filter_map(|sym| eda_engine::hierarchy::edge_point(sym, grid).ok())
                    .find(|p| v.screen(*p).distance(pos) < 8.)
            })
            .unwrap_or(grid)
    }
    fn commit_directive(&mut self, s: &ProjectState, mut d: Directive) {
        if let Kind::Set(p) = &mut d.kind
            && p.style != Marker::Label
            && p.target.is_none()
            && (d.source.is_none()
                || !s
                    .schematic
                    .sheets
                    .iter()
                    .flat_map(|page| &page.directives)
                    .any(|old| old.id == d.id && old.origin() == p.position))
        {
            let hits = engine::targets(s, d.sheet_id, p.position);
            if hits.len() > 1 {
                self.directive.choose = Some((d, hits));
                self.status = "Select the attachment target".into();
                return;
            }
            if hits.len() == 1 {
                p.target = Some(hits[0].0)
            }
        }
        let repeat = d.id.is_nil();
        if self.execute_result(Command::SetDirective { directive: d }) {
            self.directive.owner = self.drawing_target();
            self.directive.draft = None;
            if repeat {
                self.directive.corners.clear();
                self.status = "Placed · click to repeat · Esc finishes".into();
            }
        }
    }
    pub(super) fn directive_canvas(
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
        let painter = ui.painter_at(v.rect);
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape)) || response.secondary_clicked();
        let target = self.drawing_target();
        if (self.directive.drag.is_some()
            || matches!(self.tool, Tool::ParameterSet | Tool::Blanket)
            || self.directive.choose.is_some())
            && self.directive.owner != target
        {
            self.bar_tool(Tool::Select);
            self.status = "Sheet changed · restart directive placement".into();
            return true;
        }
        if let Some((mut d, hits)) = self.directive.choose.take() {
            self.paint_sheet(&painter, s, v, &self.selection);
            render(&painter, v, &d, true, true);
            let mut cancel = escape;
            let mut selected = None;
            surface::tool("Choose attachment")
                .vscroll(true)
                .show(ui.ctx(), |ui| {
                    for (id, name) in &hits {
                        if ui
                            .button(format!("{name} · {}", &id.to_string()[..8]))
                            .clicked()
                        {
                            selected = Some(*id)
                        }
                    }
                    cancel |= ui.button("Cancel").clicked();
                });
            if let Some(id) = selected
                && let Kind::Set(p) = &mut d.kind
            {
                p.target = Some(id);
                self.commit_directive(s, d)
            } else if !cancel {
                self.directive.choose = Some((d, hits))
            }
            return true;
        }
        if matches!(self.tool, Tool::Blanket | Tool::ParameterSet) {
            self.paint_sheet(&painter, s, v, &self.selection);
            if self.placement_paused {
                if let Some(d) = &self.directive.placement {
                    render(&painter, v, d, true, true)
                }
                let pos = v.screen(self.pause_position).clamp(
                    v.rect.min,
                    (v.rect.max - Vec2::new(85., 26.)).max(v.rect.min),
                );
                egui::Area::new(egui::Id::unique("directive paused"))
                    .fixed_pos(pos)
                    .movable(false)
                    .show(ui.ctx(), |ui| {
                        if ui.button("Resume").clicked() {
                            ui.memory_mut(|m| m.stop_text_input());
                            self.resume_interaction();
                        }
                    });
                if escape {
                    self.bar_tool(Tool::Select)
                }
                return true;
            }
            let entering =
                !ui.ctx().text_edit_focused() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            // Space rotates even after Tab gave the canvas keyboard focus.
            let clicked = response.clicked_by(egui::PointerButton::Primary);
            let pos = self
                .navigation
                .logical_cursor()
                .or_else(|| {
                    drawing::release_position(ui, response, egui::PointerButton::Primary)
                        .filter(|p| clicked && v.rect.contains(*p))
                })
                .or(pointer)
                .or_else(|| response.hover_pos());
            let Some(pos) = pos.or_else(|| (escape || entering).then_some(v.rect.center())) else {
                return true;
            };
            let mut at = if self.tool == Tool::ParameterSet {
                self.directive_snap(s, v, pos)
            } else {
                v.native(pos, self.snap_step())
            };
            let alt = ui.input(|i| i.modifiers.alt);
            let mut d = self
                .directive
                .placement
                .clone()
                .unwrap_or_else(|| template(self.tool, page.id));
            let e = &mut self.directive;
            if escape && e.corners.len() < 2 {
                self.bar_tool(Tool::Select);
                self.status = "Directive placement ended".into();
                return true;
            }
            let space = ui.input(|i| i.key_pressed(egui::Key::Space));
            let mut commit = false;
            match &mut d.kind {
                Kind::Set(p) => {
                    p.position = at;
                    p.target = None;
                    if space {
                        engine::orient(
                            p,
                            if ui.input(|i| i.modifiers.shift) {
                                90
                            } else {
                                270
                            },
                            false,
                        )
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::X)) {
                        engine::orient(p, 0, true)
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Y)) {
                        engine::orient(p, 180, true)
                    }
                    commit = clicked || entering;
                }
                Kind::Blanket(b) => {
                    if space {
                        e.mode = (e.mode + 1) % 3;
                        self.status = format!(
                            "Blanket · {}",
                            ["Any angle", "Horizontal / vertical", "45 degrees"][e.mode as usize]
                        );
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Backspace)) {
                        e.corners.pop();
                    }
                    if let Some(&last) = e.corners.last() {
                        at = constrained(last, at, if alt { 1 } else { e.mode })
                    }
                    if (entering || escape) && e.corners.len() >= 2 {
                        b.vertices = polygon(&e.corners);
                        commit = true;
                    } else {
                        let mut preview = e.corners.clone();
                        preview.push(at);
                        if (clicked || entering) && e.corners.last() != Some(&at) {
                            if preview.len() >= 3 && at == preview[0] {
                                b.vertices = polygon(&e.corners);
                                commit = true
                            } else {
                                b.vertices = polygon(&preview);
                                if preview.len() < 3 || b.valid() {
                                    e.corners = preview
                                } else {
                                    self.status =
                                        "Blanket edges cannot cross. Choose another corner.".into();
                                }
                            }
                        } else {
                            b.vertices = polygon(&preview)
                        }
                    }
                }
            }
            response
                .clone()
                .on_hover_cursor(egui::CursorIcon::Crosshair);
            let q = v.screen(at);
            let ink = Stroke::new(1., Color32::from_black_alpha(100));
            painter.vline(q.x, v.rect.y_range(), ink);
            painter.hline(v.rect.x_range(), q.y, ink);
            render(&painter, v, &d, false, true);
            e.placement = Some(d.clone());
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
                self.pause_position = at;
                self.pause_properties()
            } else if commit {
                self.commit_directive(s, d)
            }
            return true;
        }
        if self.directive.pending()
            && self.tool == Tool::Select
            && (response.clicked() || response.drag_started() || response.secondary_clicked())
        {
            self.finish_directive_first();
            self.paint_sheet(&painter, s, v, &self.selection);
            return true;
        }
        if self.tool != Tool::Select
            || self.block_editor.busy()
            || self.dragging
            || self.drawing.busy()
            || !self.sch_filter.directives
            || self.sch_filter.text.active()
            || self.similar.picking
            || self.selection.rectangle.is_some()
        {
            return false;
        }
        let started = response.drag_started_by(egui::PointerButton::Primary);
        if self.directive.drag.is_none()
            && let Some(pos) = if started {
                ui.input(|i| i.pointer.press_origin())
            } else {
                drawing::release_position(ui, response, egui::PointerButton::Primary)
                    .or_else(|| response.hover_pos())
            }
        {
            for d in page.directives.iter().rev() {
                if !self.allows(d.id) {
                    continue;
                }
                let mut h = None;
                if let Kind::Blanket(b) = &d.kind {
                    if toggle(b, v).contains(pos)
                        && response.clicked()
                        && self.admit_id(s, d.id, false)
                    {
                        if d.locked {
                            self.status = "Unlock in Properties first".into()
                        } else {
                            let mut changed = d.clone();
                            if let Kind::Blanket(bb) = &mut changed.kind {
                                bb.collapsed = !b.collapsed
                            }
                            self.execute(Command::SetDirective { directive: changed });
                        }
                        return true;
                    }
                    if self.selection.single() == Some(d.id) && !b.collapsed {
                        for (k, (a, z)) in segments(d, v).into_iter().enumerate() {
                            if pos.distance(a) < 6. {
                                h = Some(Handle::Vertex(k));
                                break;
                            }
                            if pos.distance(a.lerp(z, 0.5)) < 6. {
                                h = Some(Handle::Edge(k));
                                break;
                            }
                        }
                    }
                }
                if let Some((i, _)) = text_boxes(d, v).into_iter().find(|(_, r)| r.contains(pos)) {
                    h = Some(Handle::Text(i))
                }
                if h.is_none()
                    && segments(d, v).iter().any(|(a, b)| {
                        let delta = *b - *a;
                        (*a + delta
                            * ((pos - *a).dot(delta) / delta.length_sq().max(0.001)).clamp(0., 1.))
                        .distance(pos)
                            < 5.
                    })
                {
                    h = Some(Handle::Move)
                }
                let Some(h) = h else { continue };
                if !self.admit_id(s, d.id, started) {
                    continue;
                }
                if !self.selection.contains(d.id) && self.primary_candidates(s, v, pos).len() > 1 {
                    continue;
                }
                if started && self.selection.ids.len() <= 1 {
                    if d.locked {
                        self.status = "Locked · unlock in Properties".into();
                        return true;
                    }
                    self.selection.replace(Some(d.id));
                    self.directive.owner = target;
                    self.directive.drag = Some((d.clone(), h, v.native(pos, self.snap_step())));
                    break;
                }
            }
        }
        if let Some((mut d, h, start)) = self.directive.drag.clone() {
            if escape || target.is_none() {
                self.directive.drag = None;
                return true;
            }
            let Some(pos) = self
                .navigation
                .logical_cursor()
                .or_else(|| drawing::release_position(ui, response, egui::PointerButton::Primary))
                .or_else(|| ui.input(|i| i.pointer.interact_pos()))
            else {
                self.directive.drag = None;
                return true;
            };
            let mut at = v.native(pos, self.snap_step());
            if ui.input(|i| i.modifiers.alt) {
                at = constrained(start, at, 1)
            }
            let delta = sub(at, start);
            match (&mut d.kind, h) {
                (Kind::Set(p), Handle::Text(Some(i))) => {
                    p.fields[i].offset = add(p.fields[i].offset, delta)
                }
                (Kind::Set(p), Handle::Text(None)) => {
                    p.caption_offset = add(p.caption_offset, delta)
                }
                (Kind::Set(p), _) if p.style != Marker::Label => {
                    let next = self.directive_snap(s, v, v.screen(add(p.position, delta)));
                    if next != p.position {
                        p.position = next;
                        p.target = None;
                    }
                }
                (Kind::Blanket(b), Handle::Vertex(i)) => {
                    if b.rectangle() {
                        let old = b.vertices[i];
                        for point in &mut b.vertices {
                            if point.x == old.x {
                                point.x = at.x
                            }
                            if point.y == old.y {
                                point.y = at.y
                            }
                        }
                    } else {
                        b.vertices[i] = at
                    }
                }
                (Kind::Blanket(b), Handle::Edge(i)) => {
                    let next = (i + 1) % b.vertices.len();
                    let mut move_by = delta;
                    if b.rectangle() {
                        if b.vertices[i].x == b.vertices[next].x {
                            move_by.y = 0
                        } else {
                            move_by.x = 0
                        }
                    }
                    for k in [i, next] {
                        b.vertices[k] = add(b.vertices[k], move_by)
                    }
                }
                _ => d.translate(delta),
            }
            self.paint_sheet(&painter, s, v, &self.selection);
            render(&painter, v, &d, true, true);
            if !ui.input(|i| i.pointer.primary_down()) {
                self.directive.drag = None;
                self.commit_directive(s, d)
            }
            return true;
        }
        false
    }
}

#[cfg(test)]
#[test]
fn directive_pending_edit_survives_switch_attempts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("directives.cfproj");
    let mut state = eda_engine::fixture::power_io();
    let sheet = &mut state.schematic.sheets[0];
    let mut d = template(Tool::ParameterSet, sheet.id);
    d.id = Id::new_v4();
    sheet.directives.push(d.clone());
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.select_tab(Tab::Schematic);
    app.selection.replace(Some(d.id));
    let mut draft = d.clone();
    if let Kind::Set(p) = &mut draft.kind {
        p.caption = "Pending".into();
    }
    app.directive.owner = app.drawing_target();
    app.directive.draft = Some((d, draft.clone()));
    app.start_directive(Tool::Blanket);
    assert!(app.tool == Tool::Select);
    assert!(app.status.contains("Apply or cancel"));
    app.select_tab(Tab::Pcb);
    assert!(app.tab == Tab::Schematic);
    app.reset_editor_interaction();
    assert_eq!(app.directive.draft.as_ref().unwrap().1, draft);
}
