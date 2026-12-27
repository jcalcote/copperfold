//! Sheet decoration has no electrical identity. Images carry instance IDs.
//! Only use indexes against the exact projected sheet and revision we picked.
use super::*;
use eda_model::{
    Sheet,
    schematic::{
        DrawingKind::{self, *},
        FillStyle, GraphicFill, PenStyle, SheetGraphic, SymbolText, TextAnchor,
    },
};
pub(super) mod geometry;
use geometry::*;
mod actions;
mod gesture;
pub(super) use gesture::release_position;
mod panel;
mod picture;
mod placement;
mod properties;
pub(super) mod render;
use eda_engine::sheet_art::{self, Sweep};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Target {
    revision: ProjectRevision,
    tab: Tab,
    document: Id,
    pub(super) sheet: Id,
}
impl Target {
    pub(super) fn next(self) -> Self {
        Self {
            revision: self.revision.next(),
            ..self
        }
    }
}
impl DesktopApp {
    pub(super) fn drawing_target(&self) -> Option<Target> {
        let s = &self.state.as_ref()?.schematic;
        if !self.tab.is_schematic() || self.documents.hierarchy.compiled.is_some() {
            return None;
        }
        let sheet = s.sheets.first()?;
        if self.tab != sheet.file.map_or(Tab::Schematic, |f| Tab::Child(f.0)) {
            return None;
        }
        Some(Target {
            revision: self.revision?,
            tab: self.tab,
            document: s.id,
            sheet: sheet.id,
        })
    }
    fn page(&self) -> Option<&Sheet> {
        self.state.as_ref()?.schematic.sheets.first()
    }
}
#[derive(Default)]
pub(super) struct Editor {
    target: Option<Target>,
    original: (Vec<SymbolText>, Vec<SheetGraphic>),
    selected: Vec<Key>,
    draft: Option<Item>,
    gesture: Option<Gesture>,
    inline: Option<bool>,
    clicked: Option<f64>,
    paused: bool,
    cursor: Option<Point>,
    edge: Option<usize>,
    panel: panel::Panel,
}
struct Gesture {
    items: Vec<Item>,
    mode: Mode,
    origin: Option<Point>,
}
enum Mode {
    Place {
        redraw: bool,
        previous: Vec<Point>,
        bend: usize,
    },
    Move {
        held: bool,
        handle: Option<Handle>,
    },
    Paste {
        repeat: bool,
    },
}
impl Editor {
    pub(super) fn panning(&self) -> bool {
        self.gesture.is_some() && !self.paused
    }

    pub(super) fn cancel_drag(&mut self) {
        if matches!(
            self.gesture.as_ref().map(|g| &g.mode),
            Some(Mode::Move { held: true, .. })
        ) {
            self.gesture = None;
        }
    }
    pub(super) fn busy(&self) -> bool {
        self.gesture.is_some() || self.inline.is_some()
    }
    pub(super) fn selected(&self) -> bool {
        !self.selected.is_empty()
    }
    pub(super) fn tool(&self) -> Option<&'static str> {
        self.gesture.as_ref()?.items.first().map(Item::name)
    }
    fn matches(&self, target: Option<Target>, s: &Sheet) -> bool {
        self.target.is_some()
            && self.target == target
            && self.original.0 == s.notes
            && self.original.1 == s.graphics
    }
    fn bind(&mut self, t: Option<Target>, s: &Sheet) {
        self.target = t;
        self.original = (s.notes.clone(), s.graphics.clone());
    }
    fn select(&mut self, s: &Sheet, mut keys: Vec<Key>) {
        // Preserve source stacking order when stamping a mixed drawing block.
        keys.sort_unstable();
        self.draft = match keys.as_slice() {
            [k] => Some(k.read(s)),
            _ => None,
        };
        self.edge = None;
        self.panel = Default::default();
        self.selected = keys;
        self.clicked = None;
        self.inline = None;
    }
}
pub(super) fn paint(painter: &egui::Painter, v: &View, s: &Sheet) {
    for g in s.graphics.iter().filter(|g| g.image.is_some()) {
        render::paint(painter, v, g);
    }
    for d in &s.directives {
        if let eda_model::directives::Kind::Blanket(b) = &d.kind
            && !b.collapsed
        {
            render::paint(painter, v, &b.graphic(d.color));
        }
    }
    for g in s.graphics.iter().filter(|g| g.image.is_none()) {
        render::paint(painter, v, g);
    }
}
fn update(s: &Sheet) -> Command {
    Command::SetSheetDrawing {
        sheet_id: s.id,
        notes: s.notes.clone(),
        graphics: s.graphics.clone(),
    }
}
impl DesktopApp {
    pub(super) fn clipboard_art(&self) -> Vec<Item> {
        self.page()
            .filter(|p| self.drawing.matches(self.drawing_target(), p))
            .map(|s| self.drawing.selected.iter().map(|k| k.read(s)).collect())
            .unwrap_or_default()
    }
    pub(super) fn float_art(&mut self, items: Vec<Item>, origin: Point) {
        self.bar_tool(Tool::Select);
        let Some(s) = self.page().cloned() else {
            return;
        };
        self.drawing.bind(self.drawing_target(), &s);
        self.drawing.gesture = Some(Gesture {
            origin: Some(origin),
            items,
            mode: Mode::Paste { repeat: false },
        });
        self.status = "Paste drawings · click or Enter · Esc cancel".into();
    }
    pub(super) fn check_drawing(&mut self) -> bool {
        if self.drawing.target.is_none() {
            return true;
        }
        if self.drawing.selected() && self.circuit_selected() && !self.mixed_text() {
            self.mixed();
            return false;
        }
        if self.tool != Tool::Select
            || self.drawing.selected()
                && (self.sch_filter.text.active()
                    || self.documents.filters.contains_key(&self.tab)
                    || self.drawing.selected.iter().any(|k| match k {
                        Key::Figure(_) => !self.sch_filter.graphics,
                        Key::Text(_) => !self.sch_filter.notes,
                    }))
            || !self
                .page()
                .is_some_and(|s| self.drawing.matches(self.drawing_target(), s))
        {
            self.drawing = Editor::default();
            self.status = "Drawing canceled · sheet, selection filter or revision changed".into();
            return false;
        }
        true
    }
    fn commit_drawing(&mut self, e: &mut Editor, s: &Sheet) -> bool {
        let target = self.drawing_target();
        if !self
            .page()
            .is_some_and(|p| p.id == s.id && e.matches(target, p))
        {
            self.status = "Sheet changed · drawing canceled".into();
            *e = Editor::default();
            return false;
        }
        if !self.execute_result(update(s)) {
            return false;
        }
        let next = self.drawing_target();
        if let (Some(before), Some(after), Some(page)) = (target, next, self.page())
            && after == before.next()
            && page.notes == s.notes
            && page.graphics == s.graphics
        {
            e.bind(next, page);
            true
        } else {
            *e = Editor::default();
            self.status = "Drawing saved · sheet changed again, reselect before editing".into();
            false
        }
    }
    fn start_drawing(&mut self, item: Item, redraw: bool) {
        let Some(target) = self.drawing_target() else {
            return;
        };
        if item.locked() {
            self.status = "Unlock in Properties first".into();
            return;
        }
        if redraw {
            if !self.check_drawing() || self.drawing.selected.len() != 1 {
                return;
            }
        } else {
            self.bar_tool(Tool::Select);
        }
        let mut e = std::mem::take(&mut self.drawing);
        if let Some(s) = self.page() {
            e.bind(Some(target), s);
            e.gesture = Some(Gesture {
                items: vec![item],
                mode: Mode::Place {
                    redraw,
                    previous: vec![],
                    bend: 0,
                },
                origin: None,
            });
            e.draft = None;
            self.drawing = e;
            self.status =
                "Click or Enter to place · Tab Properties · Space rotate / mode · Esc cancel"
                    .into();
        }
    }
    pub(super) fn place_string(&mut self) {
        self.start_drawing(Item::Text(default_text(false)), false);
    }
    pub(super) fn place_frame(&mut self) {
        self.start_drawing(Item::Text(default_text(true)), false);
        self.status="Text Frame · click or Enter at first corner · Tab Properties · Space rotate · X/Y reflect".into();
    }
    pub(super) fn figure_menu(&mut self, ui: &mut egui::Ui) {
        for kind in [
            Ellipse,
            Line,
            Rectangle,
            RoundRectangle,
            Polygon,
            Arc,
            Circle,
            Bezier,
            Image,
        ] {
            let icon = egui::Atom::paint(Vec2::new(17., 16.), move |ui, args| {
                let c = args.rect.center();
                let stroke = Stroke::new(1.6, Color32::LIGHT_BLUE);
                let p = ui.painter();
                match kind {
                    Arc | Bezier => {
                        let points = (0..=20)
                            .map(|i| {
                                let t = i as f32 / 20.;
                                if kind == Arc {
                                    let a = t * std::f32::consts::PI;
                                    c + Vec2::new(a.cos() * 7., 3. - a.sin() * 7.)
                                } else {
                                    c + Vec2::new(
                                        t * 14. - 7.,
                                        -(t * std::f32::consts::TAU).sin() * 4.,
                                    )
                                }
                            })
                            .collect();
                        p.add(egui::Shape::line(points, stroke));
                    }
                    Polygon => {
                        p.add(egui::Shape::convex_polygon(
                            vec![
                                c + Vec2::new(-7., 4.),
                                c + Vec2::new(-3., -5.),
                                c + Vec2::new(2., -4.),
                                c + Vec2::new(7., 4.),
                            ],
                            Color32::from_rgb(130, 132, 84),
                            stroke,
                        ));
                    }
                    Circle => {
                        p.circle_stroke(c, 6., stroke);
                    }
                    Ellipse => {
                        p.add(egui::Shape::ellipse_stroke(c, Vec2::new(7., 5.), stroke));
                    }
                    Line => {
                        p.line_segment([c + Vec2::new(-6., 5.), c + Vec2::new(6., -5.)], stroke);
                    }
                    Image => {
                        p.rect_stroke(
                            Rect::from_center_size(c, Vec2::new(15., 12.)),
                            1.,
                            stroke,
                            egui::StrokeKind::Middle,
                        );
                        p.circle_filled(c + Vec2::new(3., -2.), 1.4, Color32::GOLD);
                        p.line_segment([c + Vec2::new(-6., 4.), c + Vec2::new(-2., -2.)], stroke);
                        p.line_segment([c + Vec2::new(-2., -2.), c + Vec2::new(4., 4.)], stroke);
                    }
                    Rectangle | RoundRectangle => {
                        p.rect_stroke(
                            Rect::from_center_size(c, Vec2::new(12., 11.)),
                            if kind == RoundRectangle { 4. } else { 0. },
                            stroke,
                            egui::StrokeKind::Middle,
                        );
                    }
                }
            });
            if ui
                .button((
                    icon,
                    if kind == Image {
                        "Graphic (Image)"
                    } else {
                        kind_name(kind)
                    },
                ))
                .clicked()
            {
                self.start_drawing(
                    Item::Figure(SheetGraphic {
                        kind,
                        image: (kind == Image).then(|| {
                            Box::new(eda_model::schematic::SheetImage {
                                linked: true,
                                ..Default::default()
                            })
                        }),
                        start: Point::default(),
                        end: Point::default(),
                        width_um: 250,
                        color: [34, 58, 107],
                        corner_radius: (kind == RoundRectangle).then_some(393701),
                        style: eda_model::schematic::GraphicStyle {
                            border: kind != Image,
                            fill: (kind == Polygon).then_some(GraphicFill {
                                style: FillStyle::Solid,
                                color: [255, 244, 181],
                                alpha: 255,
                            }),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                    false,
                );
                if kind == Image {
                    self.status =
                        "Image · click or Enter at first corner · Tab Properties · Esc exits"
                            .into();
                }
                ui.close();
            }
        }
    }
    pub(super) fn drawing_menu(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(self.drawing_target().is_some(), |ui| {
            if ui
                .button((
                    egui::RichText::new("A").strong().color(Color32::LIGHT_BLUE),
                    "Text String",
                ))
                .clicked()
            {
                self.place_string();
                ui.close();
            }
            if ui
                .button((
                    egui::Atom::paint(Vec2::new(18., 16.), |ui, args| {
                        frame_icon(ui.painter(), args.rect.center(), Color32::LIGHT_BLUE)
                    }),
                    "Text Frame",
                ))
                .clicked()
            {
                self.place_frame();
                ui.close();
            }
            ui.menu_button("Drawing Tools", |ui| self.figure_menu(ui));
        });
    }
    // Text export alone can share a selection across the two editors.
    // Do not silently drop either half for a destructive operation.
    fn mixed_text(&self) -> bool {
        self.circuit_selected()
            && self.drawing.selected()
            && self
                .drawing
                .selected
                .iter()
                .all(|k| matches!(k, Key::Text(_)))
    }
    fn select_mixed_text(&mut self, s: &Sheet, keys: Vec<Key>) {
        if keys.iter().any(|k| !matches!(k, Key::Text(_))) {
            self.mixed();
            return;
        }
        self.drawing.bind(self.drawing_target(), s);
        self.drawing.select(s, keys);
        self.drawing.draft = None;
        self.status =
            "Mixed selection · Edit → Copy As Text · select one object family to edit".into();
    }
    fn mixed(&mut self) {
        self.drawing = Editor::default();
        self.selection.replace(None);
        self.status="Mixed selection canceled · select drawings and electrical objects separately using Selection Filter".into();
    }
    fn circuit_selected(&self) -> bool {
        !self.selection.ids.is_empty() || !self.selection.captions.is_empty()
    }
    fn select_drawings(&mut self, s: &Sheet, keys: Vec<Key>) {
        if !self
            .page()
            .is_some_and(|p| p.id == s.id && p.graphics == s.graphics && p.notes == s.notes)
        {
            return;
        }
        self.selection.replace(None);
        self.drawing = Editor::default();
        if !keys.is_empty() {
            self.drawing.bind(self.drawing_target(), s);
            self.status = format!(
                "{} drawing objects selected · drag to move · double-click Properties",
                keys.len()
            );
            self.drawing.select(s, keys);
        }
    }
    // Decorations have no persistent electrical ID. Reuse the sheet
    // editor's revision-bound selection, never a parent circuit ID.
    pub(super) fn drawing_outline(
        &mut self,
        s: &Sheet,
        p: &egui::Painter,
        v: &View,
        select: bool,
        extend: bool,
        mut matches: impl FnMut(&[eda_engine::geometry::Shape], &[Pos2]) -> bool,
    ) -> bool {
        if !self.drawing_pickable() {
            return false;
        }
        use eda_engine::geometry::{P, Shape};
        let point = |q: Pos2| P {
            x: q.x.into(),
            y: q.y.into(),
        };
        let mut hits: Vec<_> = keys(s, self.sch_filter)
            .filter(|key| match *key {
                Key::Text(i) => {
                    let r = text_rect(p, v, s, &s.notes[i]);
                    r.is_positive() && matches(&[Shape::Rect(point(r.min), point(r.max))], &[])
                }
                Key::Figure(i) => {
                    let g = &s.graphics[i];
                    let mut path = render::outline(g, v);
                    if g.kind == Image {
                        let r = render::region_bounds(&path, g, v);
                        return matches(&[Shape::Rect(point(r.min), point(r.max))], &[]);
                    }
                    let filled = g.style.fill.is_some();
                    if filled
                        && g.kind == Arc
                        && g.start != g.end
                        && let Some(arc) = sweep(g)
                    {
                        path.push(v.screen(arc.center_point()));
                    }
                    if filled && let Some(&a) = path.first() {
                        path.push(a);
                    }
                    let half = if g.style.border {
                        (g.width_mm() * f64::from(v.camera.scale) / 2.).max(0.25)
                    } else {
                        0.001
                    };
                    let parts = path
                        .windows(2)
                        .map(|w| Shape::Capsule(point(w[0]), point(w[1]), half))
                        .collect::<Vec<_>>();
                    !parts.is_empty() && matches(&parts, if filled { &path } else { &[] })
                }
            })
            .collect();
        if hits.is_empty() || !select && !self.drawing.selected() {
            return false;
        }
        if !select {
            hits = self
                .drawing
                .selected
                .iter()
                .filter(|k| !hits.contains(k))
                .copied()
                .collect();
        } else if extend {
            if self.circuit_selected() {
                self.status = "Select drawing objects separately · selection unchanged".into();
                return true;
            }
            for k in &self.drawing.selected {
                if !hits.contains(k) {
                    hits.push(*k);
                }
            }
        }
        self.select_drawings(s, hits);
        true
    }
    pub(super) fn drawing_box(
        &mut self,
        s: &Sheet,
        p: &egui::Painter,
        v: &View,
        r: Rect,
        (cross, extend, remove): (bool, bool, bool),
    ) {
        if !self.drawing_pickable() {
            return;
        }
        let mut ks = matching(s, self.sch_filter, p, v, r, cross);
        if remove {
            self.drawing.selected.retain(|k| !ks.contains(k));
            ks = self.drawing.selected.clone();
        } else if extend {
            for k in &self.drawing.selected {
                if !ks.contains(k) {
                    ks.push(*k);
                }
            }
        }
        if ks.is_empty() {
            self.drawing = Editor::default();
        } else if self.circuit_selected() {
            self.select_mixed_text(s, ks);
        } else {
            self.select_drawings(s, ks);
        }
    }
    fn drawing_pickable(&self) -> bool {
        self.drawing_target().is_some()
            && self.tool == Tool::Select
            && !self.sch_filter.text.active()
            && !self.documents.filters.contains_key(&self.tab)
            && !self.dragging
            && !self.documents.hierarchy.gesture()
            && !self.block_editor.busy()
            && self.caption_drag.is_none()
            && !self.simulation.is_placing()
            && !self.similar.picking
    }
    pub(super) fn select_all_drawings(&mut self) -> bool {
        if !self.drawing_pickable() {
            return false;
        }
        let Some(s) = self.page().cloned() else {
            return false;
        };
        let ks: Vec<_> = keys(&s, self.sch_filter).collect();
        if ks.is_empty() {
            return false;
        }
        let f = self.sch_filter;
        let sch = &self.state.as_ref().unwrap().schematic;
        if f.components && !sch.components.is_empty()
            || f.wires && !sch.wires.is_empty()
            || f.buses && !s.buses.is_empty()
            || sch
                .labels
                .iter()
                .any(|l| if l.power.is_some() { f.power } else { f.labels })
            || f.junctions && !sch.junctions.is_empty()
            || f.directives && !s.directives.is_empty()
            || f.masks && !s.masks.is_empty()
            || f.interfaces && !s.symbols.is_empty()
            || f.ports && !s.ports.is_empty()
        {
            self.mixed();
        } else {
            self.select_drawings(&s, ks);
        }
        true
    }
}

#[cfg(test)]
mod tests;

pub(super) fn power_figure(p: &egui::Painter, v: &View, g: &SheetGraphic) {
    render::paint(p, v, g);
}

pub(super) fn frame_icon(p: &egui::Painter, c: Pos2, color: Color32) {
    let line = Stroke::new(1.4, color);
    p.rect_stroke(
        Rect::from_center_size(c, Vec2::new(17., 14.)),
        1.,
        line,
        egui::StrokeKind::Inside,
    );
    for y in [-3., 0., 3.] {
        p.line_segment(
            [
                c + Vec2::new(-5., y),
                c + Vec2::new(if y == 3. { 1. } else { 5. }, y),
            ],
            line,
        );
    }
}

pub(super) fn default_text(frame: bool) -> SymbolText {
    if !frame {
        return SymbolText {
            sheet: None,
            value: "Text".into(),
            spans: vec![],
            position: Point::default(),
            height: (2. * NATIVE_PER_MM) as i64,
            rotation: 0,
            bold: false,
            italic: false,
            horizontal: TextAnchor::Start,
            vertical: TextAnchor::Center,
        };
    }
    use eda_model::schematic::{SheetText, TextFrame};
    let frame = TextFrame {
        outline: SheetGraphic {
            kind: Rectangle,
            width_um: 200,
            color: [34, 58, 107],
            end: Point::new(12_000_000, 5_000_000),
            ..Default::default()
        },
        margins: [400000; 4],
        wrap: true,
        clip: true,
        spill_vertical: false,
        turn: 0,
        reflected: false,
    };
    SymbolText {
        value: "Text".into(),
        spans: vec![],
        position: Point::default(),
        height: 800000,
        rotation: 0,
        bold: false,
        italic: false,
        horizontal: TextAnchor::Start,
        vertical: TextAnchor::Start,
        sheet: Some(Box::new(SheetText {
            frame: Some(frame),
            ..Default::default()
        })),
    }
}
