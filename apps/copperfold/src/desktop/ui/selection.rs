mod area;
use super::*;
use eda_engine::geometry::{P, Shape, separation};
use std::collections::BTreeMap;

pub(super) fn is_pad(state: &ProjectState, id: Id) -> bool {
    state.pcb.pads.iter().any(|p| p.id == id)
        || state
            .pcb
            .board
            .primitives
            .iter()
            .any(|o| o.id == id && o.kind == eda_model::primitive::Kind::Pad)
}
#[derive(Clone, Default)]
pub(super) struct Narrowed {
    pub original: Vec<Id>,
    pub subset: Vec<Id>,
    pub spans: Vec<eda_engine::wire_edit::Span>,
}
#[derive(Default)]
pub(super) struct Selection {
    pub pins: Vec<(Id, Id)>,
    pub ids: Vec<Id>,
    // ids stays sorted for paint-time binary searches.
    acquisition: Vec<Id>,
    pub antenna: Option<(ProjectRevision, bool)>,
    pub segments: Vec<eda_engine::wire_edit::Span>,
    pub wire_context: Option<Pos2>,
    pub held_vertex: Option<(Id, usize)>,
    pub captions: HashSet<captions::Key>,
    pub all_captions: bool,
    pub rectangle: Option<area::Gesture>,
    pub menu: Option<(bool, Pos2)>,
    pub(super) narrowed: Option<Narrowed>,
    pub origin: Option<Pos2>,
    pads_only: bool,
    geometry: Option<(GeometryKey, PickGeometry)>,
    draft: Option<PropertyDraft>,
}
impl Selection {
    pub(super) fn membership(&self) -> Self {
        Self {
            ids: self.ids.clone(),
            acquisition: self.acquisition.clone(),
            pins: self.pins.clone(),
            segments: self.segments.clone(),
            captions: self.captions.clone(),
            all_captions: self.all_captions,
            narrowed: self.narrowed.clone(),
            antenna: self.antenna,
            ..Default::default()
        }
    }
    pub(super) fn pending_edit(&self) -> bool {
        self.draft.as_ref().is_some_and(|d| d.text != d.baseline)
    }
}
struct PropertyDraft {
    ids: Vec<Id>,
    values: Vec<String>,
    text: String,
    baseline: String,
    conflicted: bool,
}
pub(super) fn retain_present(ids: &mut Vec<Id>, state: &ProjectState, tab: Tab) {
    if ids.is_empty() {
        return;
    }
    let mut found = HashSet::new();
    macro_rules! include {
        ($items:expr) => {
            found.extend($items.iter().map(|item| item.id))
        };
    }
    match tab {
        Tab::Schematic | Tab::Child(_) => {
            include!(state.schematic.components);
            include!(state.schematic.wires);
            include!(state.schematic.labels);
            include!(state.schematic.junctions);
            for p in &state.schematic.sheets {
                include!(p.buses);
                include!(p.directives);
                include!(p.masks);
                include!(p.ports);
                include!(p.symbols);
                for s in &p.symbols {
                    include!(s.entries);
                }
            }
        }
        Tab::Pcb => {
            include!(state.pcb.components);
            include!(state.pcb.board.assembly.bodies);
            include!(state.pcb.tracks);
            include!(state.pcb.board.pours.polygons);
            include!(state.pcb.board.primitives);
            include!(state.pcb.board.fixed_copper);
            include!(state.pcb.pads);
            include!(state.pcb.vias);
            include!(state.pcb.board.mounting_holes);
        }
        Tab::Symbols
        | Tab::Footprints
        | Tab::Stackup
        | Tab::Bom
        | Tab::OutputJob(_)
        | Tab::Drawing(_) => {}
    }
    ids.retain(|id| found.contains(id));
}

pub(super) fn scalar_mm(value: i64, nm: Option<i64>) -> String {
    eda_model::dimension::retained_nm(value, nm)
        .map_or_else(|| width_mm(value), |n| (n as f64 / 1e6).to_string())
}
pub(super) fn width_mm(width: i64) -> String {
    let mm = width as f64 * 0.00000254;
    for precision in 0..8 {
        let text = format!("{mm:.precision$}");
        if eda_model::units::parse_length(&text, Unit::Millimeter) == Ok(width) {
            return text;
        }
    }
    format!("{mm:.8}")
}

impl Selection {
    pub(super) fn selected_count(&self) -> String {
        if !self.captions.is_empty() {
            return format!("{} captions selected", self.captions.len());
        }
        let count = self.ids.len() + self.pins.len();
        format!(
            "{count} object{} selected",
            if count == 1 { "" } else { "s" }
        )
    }

    pub(super) fn circuit_hit(&self, p: Pos2) -> bool {
        self.geometry.as_ref().is_some_and(|(_, g)| {
            !g.matching(Rect::from_center_size(p, Vec2::splat(0.1)), true)
                .is_empty()
        })
    }
    pub fn contains(&self, id: Id) -> bool {
        self.ids.binary_search(&id).is_ok()
    }
    pub(super) fn hit_selected(&self, at: Pos2, revision: Option<ProjectRevision>) -> bool {
        self.geometry.as_ref().is_some_and(|(k, g)| {
            k.revision == revision
                && k.editor.is_schematic()
                && g.matching(Rect::from_center_size(at, Vec2::splat(7.)), true)
                    .iter()
                    .any(|id| self.contains(*id))
        })
    }
    pub fn single(&self) -> Option<Id> {
        match self.ids.as_slice() {
            [id] => Some(*id),
            _ => None,
        }
    }
    // A revision or an inactive tab cannot retain live segment handles.
    // Never leave their owner IDs behind as a whole-object selection.
    pub(super) fn discard_partial(&mut self) -> bool {
        if self.segments.is_empty()
            && self.captions.is_empty()
            && !self.all_captions
            && self.narrowed.is_none()
            && self.held_vertex.is_none()
        {
            return false;
        }
        if self.narrowed.is_some() || self.all_captions {
            self.replace(None);
        } else {
            let mut ids = std::mem::take(&mut self.ids);
            ids.retain(|id| {
                !self.segments.iter().any(|span| span.wire == *id)
                    && !self.captions.iter().any(|(owner, _)| owner == id)
                    && !self.held_vertex.is_some_and(|(owner, _)| owner == *id)
            });
            self.replace(None);
            self.ids = ids;
        }
        true
    }
    pub(super) fn clear_objects(&mut self) {
        self.segments.clear();
        self.held_vertex = None;
        self.ids.clear();
        self.acquisition.clear();
        self.pins.clear();
        self.antenna = None;
        self.draft = None;
        self.narrowed = None;
    }
    pub fn replace(&mut self, id: Option<Id>) {
        self.clear_objects();
        self.all_captions = false;
        self.captions.clear();
        self.ids.extend(id);
        self.acquisition.extend(id);
    }
    pub(super) fn in_pick_order(&self) -> Vec<Id> {
        let mut pending = self.ids.iter().copied().collect::<HashSet<_>>();
        self.acquisition
            .iter()
            .chain(&self.ids)
            .copied()
            .filter(|id| pending.remove(id))
            .collect()
    }
    pub(super) fn restore_ids(&mut self, ids: Vec<Id>) {
        self.narrowed = None;
        self.acquisition = ids;
        self.ids.clone_from(&self.acquisition);
        self.ids.sort_unstable();
        self.ids.dedup();
    }
    // Partial wires are represented by an owner ID and one or more spans.
    // Set algebra must never turn a surviving span into its entire owner.
    pub(super) fn regroup(&mut self, ids: Vec<Id>) {
        let mut spans = std::mem::take(&mut self.segments);
        self.replace(None);
        self.restore_ids(ids);
        spans.retain(|s| self.contains(s.wire));
        self.segments = spans;
    }
    pub(super) fn filter_types(&mut self, original: Vec<Id>, ids: Vec<Id>, restore: bool) {
        if let Some(before) = self.narrowed.take() {
            self.segments = before.spans;
        }
        let spans = self.segments.clone();
        self.regroup(ids);
        if !restore {
            self.narrowed = Some(Narrowed {
                original,
                subset: self.ids.clone(),
                spans,
            });
        }
    }
    pub fn pick(&mut self, hit: Option<Id>, toggle: bool) {
        self.narrowed = None;
        self.all_captions = false;
        self.captions.clear();
        if toggle {
            if let Some(id) = hit {
                if self.ids.contains(&id) {
                    self.ids.retain(|&i| i != id);
                    self.acquisition.retain(|&i| i != id);
                    self.segments.retain(|s| s.wire != id);
                } else {
                    self.acquisition = self.in_pick_order();
                    self.acquisition.push(id);
                    self.ids.push(id);
                    self.ids.sort_unstable();
                }
            }
        } else {
            self.replace(hit);
        }
    }
    pub(super) fn canvas_pick(&mut self, hit: Option<Id>, toggle: bool) {
        if !toggle && hit == self.single() {
            self.replace(None);
        } else {
            self.pick(hit, toggle);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct SchematicFilter {
    pub interfaces: bool,
    pub ports: bool,
    pub power: bool,
    pub buses: bool,
    pub directives: bool,
    pub masks: bool,
    pub notes: bool,
    pub graphics: bool,
    pub text: captions::Filter,
    pub components: bool,
    pub wires: bool,
    pub labels: bool,
    pub junctions: bool,
}
impl Default for SchematicFilter {
    fn default() -> Self {
        Self {
            interfaces: true,
            ports: true,
            power: true,
            buses: true,
            directives: true,
            masks: true,
            notes: true,
            graphics: true,
            text: Default::default(),
            components: true,
            wires: true,
            labels: true,
            junctions: true,
        }
    }
}

// Work in screen coordinates so line widths, pin tips and text agree at any zoom.
fn p(point: Pos2) -> P {
    P {
        x: point.x.into(),
        y: point.y.into(),
    }
}
fn rect_shape(rect: Rect) -> Shape {
    Shape::Rect(p(rect.min), p(rect.max))
}
fn extent(shape: Shape) -> Rect {
    let (a, b) = shape.bounds();
    Rect::from_two_pos(
        Pos2::new(a.x as f32, a.y as f32),
        Pos2::new(b.x as f32, b.y as f32),
    )
}
pub(super) fn screen_shape(view: &View, shape: Shape) -> Shape {
    let map = |q: P| p(view.screen(Point::new(q.x.round() as i64, q.y.round() as i64)));
    let scale = f64::from(view.camera.scale / NATIVE_PER_MM);
    match shape {
        Shape::Circle(c, r) => Shape::Circle(map(c), r * scale),
        Shape::Capsule(a, b, r) => Shape::Capsule(map(a), map(b), r * scale),
        Shape::Oriented(a, b, ..) | Shape::Rect(a, b) | Shape::RoundedRect(a, b, _) => {
            let (a, b) = (map(a), map(b));
            let lo = P {
                x: a.x.min(b.x),
                y: a.y.min(b.y),
            };
            let hi = P {
                x: a.x.max(b.x),
                y: a.y.max(b.y),
            };
            if let Shape::Oriented(_, _, r, t) = shape {
                Shape::Oriented(lo, hi, r * scale, t * view.camera.vertical as f64)
            } else if let Shape::RoundedRect(_, _, r) = shape {
                Shape::RoundedRect(lo, hi, r * scale)
            } else {
                Shape::Rect(lo, hi)
            }
        }
    }
}

#[derive(Default)]
// Power captions enlarge the selection outline, never the body hit target.
struct PickGeometry(BTreeMap<Id, Vec<Shape>>, BTreeMap<Id, Rect>);

pub(super) fn type_button(ui: &mut egui::Ui, label: &str, clear: bool) -> bool {
    let response = ui.button(format!("      {label}"));
    let center = response.rect.left_center() + Vec2::new(10., 0.);
    let stroke = Stroke::new(1.4, ui.visuals().text_color());
    let pos = |x, y| center + Vec2::new(x, y);
    if clear {
        ui.painter().add(egui::Shape::closed_line(
            vec![
                pos(-5., -4.),
                pos(5., -4.),
                pos(1., 0.),
                pos(1., 4.),
                pos(-1., 4.),
                pos(-1., 0.),
            ],
            stroke,
        ));
    } else {
        ui.painter().arrow(pos(-5., 0.), Vec2::new(10., 0.), stroke);
    }
    response.clicked()
}

#[derive(PartialEq, Clone, Copy)]
pub(super) struct Visibility {
    board: SelectionFilter,
    sheet: SchematicFilter,
    layer: Layer,
    copper: u64,
    annotation: [bool; 3],
    mask: [bool; 2],
    paste: [bool; 2],
}
impl DesktopApp {
    pub(super) fn visibility_key(&self) -> Visibility {
        Visibility {
            board: self.pcb_ui.filter,
            sheet: self.sch_filter,
            layer: self.layer,
            copper: self.pick_mask(),
            annotation: self.annotation_visible,
            mask: self.mask_visible,
            paste: self.paste_visible,
        }
    }
    pub(super) fn hidden_primitives(&self, s: &ProjectState) -> HashSet<Id> {
        if self.tab != Tab::Pcb {
            return HashSet::new();
        }
        s.pcb
            .board
            .primitives
            .iter()
            .filter(|o| !self.primitive_visible(s, o))
            .map(|o| o.id)
            .collect()
    }
}
#[derive(PartialEq)]
struct GeometryKey {
    revision: Option<ProjectRevision>,
    editor: Tab,
    view: View,
    pixels_per_point: f32,
    schematic: SchematicFilter,
    visibility: Visibility,
}
impl PickGeometry {
    fn add(&mut self, id: Id, part: Shape) {
        self.0.entry(id).or_default().push(part);
    }
    fn matching(&self, rect: Rect, crossing: bool) -> Vec<Id> {
        self.0
            .iter()
            .filter(|(_, shapes)| {
                if crossing {
                    shapes
                        .iter()
                        .any(|&s| separation(s, rect_shape(rect)) <= 0.)
                } else {
                    shapes.iter().all(|&s| rect.contains_rect(extent(s)))
                }
            })
            .map(|(&id, _)| id)
            .collect()
    }
    // Keep the original pad, via and component rendering visible through the
    // tint. Stroke matches are redrawn along their paths, never their boxes.
    fn shade(&self, painter: &egui::Painter, view: Rect, ids: &[Id], alpha: u8) {
        let mut areas = vec![view];
        let mut divided = Vec::new();
        for &shape in ids.iter().filter_map(|id| self.0.get(id)).flatten() {
            if matches!(shape, Shape::Capsule(..)) {
                continue;
            }
            let ink = extent(shape);
            if !ink.intersects(view) {
                continue;
            }
            // Bound the cost for dense boards. They retain a lighter tint and
            // the individual outlines even when apertures would be expensive.
            if areas.len() > 400 {
                painter.rect_filled(
                    view,
                    0.,
                    Color32::from_black_alpha(alpha.saturating_sub(alpha / 4)),
                );
                return;
            }
            for rect in areas.drain(..) {
                if !rect.intersects(ink) {
                    divided.push(rect);
                    continue;
                }
                let cut = ink.intersect(rect);
                let (above, rest) = rect.split_top_bottom_at_y(cut.top());
                let (middle, below) = rest.split_top_bottom_at_y(cut.bottom());
                let (left, rest) = middle.split_left_right_at_x(cut.left());
                let (_, right) = rest.split_left_right_at_x(cut.right());
                divided.extend(
                    [above, left, right, below]
                        .into_iter()
                        .filter(Rect::is_positive),
                );
            }
            std::mem::swap(&mut areas, &mut divided);
        }
        for rect in areas {
            painter.rect_filled(rect, 0., Color32::from_black_alpha(alpha));
        }
    }
    fn handles(&self, painter: &egui::Painter, ids: &[Id], color: Color32) {
        for (id, shapes) in ids.iter().filter_map(|id| self.0.get(id).map(|v| (id, v))) {
            let bounds = shapes
                .iter()
                .fold(Rect::NOTHING, |r, &s| r.union(extent(s)));
            if let Some(caption) = self.1.get(id) {
                let rect = bounds.union(*caption).expand(2.);
                painter.extend(egui::Shape::dashed_line(
                    &[
                        rect.left_top(),
                        rect.right_top(),
                        rect.right_bottom(),
                        rect.left_bottom(),
                        rect.left_top(),
                    ],
                    Stroke::new(1.25, Color32::from_rgb(0, 140, 48)),
                    5.,
                    3.,
                ));
                continue;
            }
            for point in [
                bounds.left_top(),
                bounds.right_top(),
                bounds.left_bottom(),
                bounds.right_bottom(),
            ] {
                painter.rect_filled(Rect::from_center_size(point, Vec2::splat(4.)), 0., color);
            }
        }
    }
}

impl DesktopApp {
    fn selection_geometry(
        &self,
        painter: &egui::Painter,
        state: &ProjectState,
        view: &View,
        hits: &captions::SheetHits,
    ) -> PickGeometry {
        let mut geom = PickGeometry::default();
        if self.tab.is_schematic() {
            let f = self.sch_filter;
            if f.text.active() {
                return geom;
            }
            if f.directives {
                let lettering = eda_engine::directives::display_overrides(state);
                for d in state.schematic.sheets.iter().flat_map(|p| &p.directives) {
                    for (a, b) in directives::segments(d, view) {
                        geom.add(d.id, Shape::Capsule(p(a), p(b), 2.));
                    }
                    for (_, rect) in directives::text_boxes(lettering.get(&d.id).unwrap_or(d), view)
                    {
                        geom.add(d.id, rect_shape(rect));
                    }
                }
            }
            if f.masks {
                for m in state.schematic.sheets.iter().flat_map(|p| &p.masks) {
                    geom.add(m.id, rect_shape(compile_mask::bounds(view, m)));
                }
            }
            for page in &state.schematic.sheets {
                if f.ports {
                    for port in &page.ports {
                        let bounds = hierarchy::port_rect(painter, view, state, port).union(
                            Rect::from_center_size(view.screen(port.position), Vec2::ZERO),
                        );
                        geom.add(port.id, rect_shape(bounds));
                    }
                }
                if !f.interfaces {
                    continue;
                }
                for symbol in &page.symbols {
                    geom.add(symbol.id, rect_shape(hierarchy::symbol_rect(view, symbol)));
                    for t in &symbol.entries {
                        geom.add(
                            t.id,
                            rect_shape(Rect::from_center_size(
                                view.screen(t.position),
                                Vec2::splat(6.),
                            )),
                        );
                    }
                }
            }
            if f.buses {
                for b in buses::lines(state) {
                    for w in b.vertices.windows(2) {
                        geom.add(
                            b.id,
                            Shape::Capsule(p(view.screen(w[0])), p(view.screen(w[1])), 2.),
                        );
                    }
                }
            }
            if f.wires {
                for wire in &state.schematic.wires {
                    for edge in wire.vertices.windows(2) {
                        geom.add(
                            wire.id,
                            Shape::Capsule(p(view.screen(edge[0])), p(view.screen(edge[1])), 1.),
                        );
                    }
                }
            }
            if f.components {
                for c in &state.schematic.components {
                    if let Some(symbol) = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id)
                    {
                        let at =
                            |q| view.screen(symbol_world(c.position, q, (c.rotation, c.mirrored)));
                        let bounds = Rect::from_points(&symbol_body_corners(symbol).map(at));
                        geom.add(c.id, rect_shape(bounds));
                        for pin in &symbol.pins {
                            let tip = at(pin.position);
                            let end = pin.shoulder().map(at).unwrap_or_else(|| bounds.clamp(tip));
                            geom.add(c.id, Shape::Capsule(p(tip), p(end), 1.));
                            geom.add(c.id, Shape::Circle(p(tip), 2.));
                        }
                    }
                }
            }
            if f.labels || f.power {
                geom.1.extend(
                    state
                        .schematic
                        .labels
                        .iter()
                        .filter(|l| l.power.is_some())
                        .map(|l| (l.id, Rect::NOTHING)),
                );
                for hit in &hits.captions {
                    if hit.field == captions::CaptionField::Power
                        && let Some(bounds) = geom.1.get_mut(&hit.id)
                    {
                        *bounds = hit.rect;
                    }
                }
                for &(id, rect) in &hits.labels {
                    if if geom.1.contains_key(&id) {
                        f.power
                    } else {
                        f.labels
                    } {
                        geom.add(id, rect_shape(rect));
                    }
                }
            }
            if f.junctions {
                for j in &state.schematic.junctions {
                    geom.add(j.id, Shape::Circle(p(view.screen(j.position)), 4.));
                }
            }
        } else {
            let filter = self.pcb_ui.filter;
            let mask = self.pick_mask();
            let pads: HashSet<_> = state.pcb.pads.iter().map(|p| p.id).collect();
            let vias: HashSet<_> = state.pcb.vias.iter().map(|v| v.id).collect();
            let hidden = self.hidden_primitives(state);
            let primitives: HashMap<_, _> = state
                .pcb
                .board
                .primitives
                .iter()
                .map(|o| (o.id, o))
                .collect();
            for copper in eda_engine::geometry::copper(state) {
                let shape = screen_shape(view, copper.shape);
                let enabled = if let Some(o) = primitives.get(&copper.object_id) {
                    filter.primitive(o.kind) && !hidden.contains(&o.id)
                } else if pads.contains(&copper.object_id) {
                    filter.pads
                } else if vias.contains(&copper.object_id) {
                    filter.vias
                } else {
                    filter.tracks
                };
                if enabled && copper.layers & mask != 0 {
                    geom.add(copper.object_id, shape);
                }
            }
            for o in &state.pcb.board.primitives {
                if hidden.contains(&o.id) || !filter.primitive(o.kind) || geom.0.contains_key(&o.id)
                {
                    continue;
                }
                if o.annotation() {
                    for l in eda_engine::legend::marks(o) {
                        geom.add(
                            o.id,
                            screen_shape(view, Shape::Capsule(l.from, l.to, l.width / 2.)),
                        );
                    }
                } else if o.stroke() || o.keepout() || o.cut() {
                    for pair in o.path().windows(2) {
                        geom.add(
                            o.id,
                            screen_shape(
                                view,
                                Shape::Capsule(
                                    pair[0].into(),
                                    pair[1].into(),
                                    o.width.max(1) as f64 / 2.,
                                ),
                            ),
                        );
                    }
                } else if let Some(&q) = o.points.first() {
                    let (w, h) = o.dimensions();
                    geom.add(
                        o.id,
                        rect_shape(Rect::from_center_size(
                            view.screen(q),
                            Vec2::new(w as f32, h as f32) * view.camera.scale / NATIVE_PER_MM,
                        )),
                    );
                }
            }
            for f in &state.pcb.board.fixed_copper {
                if filter.fixed && self.pick_layer(f.layer) {
                    for (a, b) in f.vertices.iter().zip(f.vertices.iter().cycle().skip(1)) {
                        geom.add(
                            f.id,
                            Shape::Capsule(p(view.screen(*a)), p(view.screen(*b)), 0.01),
                        );
                    }
                }
            }
            for h in &state.pcb.board.mounting_holes {
                if filter.pads && mask != 0 {
                    geom.add(
                        h.id,
                        Shape::Circle(
                            p(view.screen(h.position)),
                            f64::from(h.diameter as f32 / NATIVE_PER_MM * view.camera.scale / 2.),
                        ),
                    );
                }
            }
            for z in &state.pcb.board.pours.polygons {
                if filter.polygons && !z.shelved && self.pick_layer(z.layer) {
                    for path in std::iter::once(&z.outline).chain(&z.voids) {
                        for (a, b) in path.iter().zip(path.iter().cycle().skip(1)) {
                            geom.add(
                                z.id,
                                Shape::Capsule(p(view.screen(*a)), p(view.screen(*b)), 0.01),
                            );
                        }
                    }
                }
            }
            if filter.components {
                for c in &state.pcb.components {
                    if self.pick_layer(if c.bottom {
                        Layer::BottomCopper
                    } else {
                        Layer::TopCopper
                    }) && let Some(body) = self.pcb_ui.bodies.get(&c.footprint_id)
                    {
                        geom.add(c.id, body.shape(c, view));
                    }
                }
            }
        }
        geom
    }

    pub(super) fn prepare_selection(
        &mut self,
        painter: &egui::Painter,
        state: &ProjectState,
        view: &View,
        hits: &captions::SheetHits,
        response: &egui::Response,
    ) {
        if self.selection.rectangle.is_none()
            && self.pcb_ui.picker.is_none()
            && !response.clicked()
            && !self.documents.filters.contains_key(&self.tab)
            && (!self.tab.is_schematic()
                && self.selection.ids.is_empty()
                && self.selection.origin.is_none()
                && !response.drag_started_by(egui::PointerButton::Primary)
                || !matches!(self.tool, Tool::Select | Tool::SelectConnection))
        {
            return;
        }
        let key = GeometryKey {
            revision: self.revision,
            editor: self.tab,
            view: *view,
            pixels_per_point: painter.ctx().pixels_per_point(),
            schematic: self.sch_filter,
            visibility: self.visibility_key(),
        };
        if self
            .selection
            .geometry
            .as_ref()
            .is_none_or(|(cached, _)| *cached != key)
        {
            self.selection.geometry =
                Some((key, self.selection_geometry(painter, state, view, hits)));
        }
        let geom = &self
            .selection
            .geometry
            .as_ref()
            .expect("current pick geometry")
            .1;
        let active = self.documents.filters.get(&self.tab);
        if let Some(f) = active
            && f.display != query_panel::Display::Normal
        {
            geom.shade(
                painter,
                view.rect,
                &f.ids,
                if f.display == query_panel::Display::Mask {
                    self.queries[usize::from(self.tab == Tab::Pcb)].levels.mask
                } else {
                    self.queries[1].levels.dim
                },
            );
            for shape in f.ids.iter().filter_map(|id| geom.0.get(id)).flatten() {
                let color = Color32::from_rgb(20, 220, 210);
                if let Shape::Capsule(a, b, r) = shape {
                    let pos = |q: &P| Pos2::new(q.x as f32, q.y as f32);
                    painter.line_segment(
                        [pos(a), pos(b)],
                        Stroke::new((*r as f32 * 2.).max(1.), color),
                    );
                } else {
                    painter.rect_stroke(
                        extent(*shape),
                        0.,
                        Stroke::new(1.5, color),
                        egui::StrokeKind::Outside,
                    );
                }
            }
        }
        if matches!(self.fit_view, Some(FitTarget::Filtered)) {
            painter.ctx().request_repaint();
        }
    }
    pub(super) fn selection_gesture(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        painter: &egui::Painter,
        state: &ProjectState,
        view: &View,
        hits: &captions::SheetHits,
    ) -> bool {
        if self.tool != Tool::Select || self.pcb_ui.click_to_place || self.dragging {
            return false;
        }
        if self.tab.is_schematic() {
            self.selection.held_vertex =
                if response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()) {
                    self.selection
                        .single()
                        .filter(|id| self.wire_allowed(*id))
                        .and_then(|id| {
                            wire_vertex_at(state, view, ui.input(|i| i.pointer.press_origin())?, id)
                        })
                } else {
                    None
                };
        }
        let started = response.drag_started_by(egui::PointerButton::Primary);
        if !started
            && self.selection.origin.is_none()
            && self.selection.ids.is_empty()
            && !self.documents.filters.contains_key(&self.tab)
            && !self.tab.is_schematic()
            && !matches!(self.fit_view, Some(FitTarget::Filtered))
        {
            return false;
        }
        let Some((_, geom)) = &self.selection.geometry else {
            return false;
        };
        let color = if self.tab == Tab::Pcb {
            Color32::YELLOW
        } else {
            Color32::from_rgb(190, 78, 0)
        };
        let active = self.documents.filters.get(&self.tab);
        let protected: HashSet<_> =
            if self.tab == Tab::Pcb && self.preferences.routing.protect_locked {
                state
                    .pcb
                    .tracks
                    .iter()
                    .filter(|t| t.locked)
                    .map(|t| t.id)
                    .chain(state.pcb.vias.iter().filter(|v| v.locked).map(|v| v.id))
                    .collect()
            } else {
                HashSet::new()
            };
        let allowed = |id: &Id| {
            !protected.contains(id)
                && (self.tab != Tab::Pcb || !board_move::locked(state, *id))
                && active.is_none_or(|f| f.allows(*id))
        };
        // A selected tuning union has its own oriented sleeve. Per-member
        // bounding boxes obscure both the grip zones and adjacent objects.
        if self.tab == Tab::Pcb && !state.pcb.board.patterns.is_empty() {
            let ordinary: Vec<_> = self
                .selection
                .ids
                .iter()
                .copied()
                .filter(|&id| state.pcb.pattern(id).is_none())
                .collect();
            geom.handles(painter, &ordinary, color);
        } else if self.selection.segments.is_empty() {
            geom.handles(painter, &self.selection.ids, color);
        }
        if started && let Some(origin) = ui.input(|i| i.pointer.press_origin()) {
            let target = Rect::from_center_size(origin, Vec2::splat(7.));
            let mut hits = geom.matching(target, true);
            hits.retain(allowed);
            self.selection.pads_only = self.tab == Tab::Pcb && self.navigation.primary.ctrl_start;
            if self.selection.pads_only {
                self.selection.origin = Some(origin);
            } else if hits.is_empty() && self.navigation.primary.blocked.get() {
                return true;
            } else if self.selection.ids.len() > 1
                && hits.iter().any(|id| self.selection.ids.contains(id))
            {
                self.status = "Select one object to drag its geometry".into();
                return true;
            }
            if hits.is_empty()
                && !(self.tab.is_schematic()
                    && self.single_wire_handle(state, view, origin).is_some())
            {
                self.selection.origin = Some(origin);
            }
        }
        let Some(origin) = self.selection.origin else {
            return false;
        };
        if let Some(end) = ui.input(|i| i.pointer.interact_pos()) {
            let origin = self.navigation.primary.anchor.map_or(origin, |world| {
                view.rect.center()
                    + (world - view.camera.center)
                        * Vec2::new(1., view.camera.vertical)
                        * view.camera.scale
            });
            let rect = Rect::from_two_pos(origin, end);
            let crossing = self.preferences.directional_selection && end.x < origin.x;
            let color = if crossing {
                Color32::from_rgb(45, 185, 95)
            } else {
                Color32::from_rgb(50, 140, 250)
            };
            painter.rect_filled(rect, 0., color.gamma_multiply(0.18));
            painter.rect_stroke(rect, 0., Stroke::new(1., color), egui::StrokeKind::Inside);
            if response.drag_stopped_by(egui::PointerButton::Primary) {
                self.selection.narrowed = None;
                let mut ids = geom.matching(rect, crossing);
                ids.sort_by_key(|id| {
                    let pt = object_position(state, self.tab, *id)
                        .map(|p| view.screen(p))
                        .unwrap_or(Pos2::ZERO);
                    (pt.y as i32, pt.x as i32, *id)
                });
                ids.retain(allowed);
                if self.selection.pads_only {
                    ids.retain(|id| is_pad(state, *id));
                }

                self.documents.cross.deliberate = self.tab.is_schematic()
                    && state
                        .schematic
                        .components
                        .iter()
                        .any(|c| ids.contains(&c.id));
                let extend = ui.input(|i| i.modifiers.shift);
                if (self.sch_filter.components
                    || self.sch_filter.labels
                    || self.sch_filter.text.active())
                    && self.tab.is_schematic()
                    && ids.is_empty()
                    && (!extend || self.selection.ids.is_empty())
                {
                    if !extend {
                        self.selection.replace(None);
                    }
                    self.selection
                        .add_captions(&hits.captions, rect, crossing, self.sch_filter);
                    self.selection.captions.retain(|(id, _)| allowed(id));
                } else {
                    let mut next = if extend {
                        self.selected_members()
                    } else {
                        Vec::new()
                    };
                    if self.tab == Tab::Pcb {
                        self.fixed = Default::default();
                        self.primitive = Default::default();
                    }
                    next.extend(ids);
                    self.selection.regroup(next);
                }
                // Entry handles are editable individually. When the whole symbol
                // is enclosed, keep only its owner in the group.
                if self.tab.is_schematic() {
                    for symbol in state.schematic.sheets.iter().flat_map(|p| &p.symbols) {
                        if self.selection.contains(symbol.id) {
                            self.selection
                                .ids
                                .retain(|id| !symbol.entries.iter().any(|e| e.id == *id));
                        }
                    }
                }
                self.status = self.selection.selected_count();
                if self.tab.is_schematic()
                    && let Some(s) = state.schematic.sheets.first()
                {
                    self.drawing_box(s, painter, view, rect, (crossing, extend, false));
                }
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.selection.origin = None;
        }
        true
    }

    pub(super) fn post_selection(&mut self, ui: &mut egui::Ui) {
        if self.tool != Tool::Select
            || !self.tab.is_design()
            || self.tab.is_schematic() && self.documents.hierarchy.compiled.is_some()
        {
            return;
        }
        if self
            .selection
            .narrowed
            .as_ref()
            .is_some_and(|before| before.subset != self.selection.ids)
        {
            self.selection.narrowed = None;
        }
        let show_context = self.state.as_ref().is_some_and(|s| {
            if self.tab == Tab::Pcb {
                s.pcb
                    .components
                    .iter()
                    .any(|c| self.selection.contains(c.id))
            } else {
                s.schematic
                    .labels
                    .iter()
                    .any(|l| l.power.is_none() && self.selection.contains(l.id))
            }
        });
        if !show_context && self.selection.narrowed.is_none() && self.selection.ids.len() < 2 {
            return;
        }
        let (Some(s), Some(rev)) = (&self.state, self.revision) else {
            return;
        };
        self.object_list.update(s, rev, self.tab);
        let original = self.selection.narrowed.as_ref().map_or_else(
            || self.selection.in_pick_order(),
            |before| before.original.clone(),
        );
        let lookup = self
            .object_list
            .rows
            .iter()
            .map(|r| (r.id, r.kind))
            .collect::<HashMap<_, _>>();
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for &id in &original {
            if let Some(kind) = lookup.get(&id) {
                groups.entry(*kind).or_default().push(id);
            }
        }
        if !show_context && groups.len() < 2 && self.selection.narrowed.is_none() {
            return;
        }
        let mut restore = false;
        let mut choice = None;
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!(
                "{} of {}",
                self.selection.ids.len(),
                original.len()
            ));
            ui.add_enabled_ui(self.selection.narrowed.is_some(), |ui| {
                restore = type_button(ui, "Clear", true);
            });
            ui.menu_button(("Types", windows::dropdown()), |ui| {
                let mixed = groups.len() > 1;
                for (kind, ids) in groups {
                    if ui
                        .selectable_label(
                            ids.len() == self.selection.ids.len()
                                && ids.iter().all(|id| self.selection.contains(*id)),
                            format!("{kind} ({})", ids.len()),
                        )
                        .on_hover_text("Show only this type from the current selection")
                        .clicked()
                        && mixed
                    {
                        choice = Some(ids);
                        ui.close();
                    }
                }
            });
        });
        if restore || choice.is_some() {
            let mut ids = choice.unwrap_or_else(|| original.clone());
            retain_present(&mut ids, s, self.tab);
            self.selection.filter_types(original, ids, restore);
            self.refresh_selection();
            self.status = self.selection.selected_count();
        }
    }
    pub(super) fn selection_properties(&mut self, ui: &mut egui::Ui, state: &ProjectState) -> bool {
        if self.tool == Tool::Select && self.tab.is_schematic() && self.selection.ids.len() > 1 {
            let selected: Vec<_> = state
                .schematic
                .components
                .iter()
                .filter(|c| self.selection.ids.contains(&c.id))
                .collect();
            if selected.len() == self.selection.ids.len() {
                self.placed_modes(ui, state, &selected);
            }
        }
        let ids = &self.selection.ids;
        if ids.is_empty() || self.tool != Tool::Select {
            return false;
        }
        let multiple = ids.len() > 1;
        let selected: HashSet<_> = ids.iter().copied().collect();
        let tracks: Vec<_> = state
            .pcb
            .tracks
            .iter()
            .filter(|t| selected.contains(&t.id))
            .collect();
        let parts: Vec<_> = state
            .schematic
            .components
            .iter()
            .filter(|c| selected.contains(&c.id))
            .collect();
        if multiple {
            ui.strong(self.selection.selected_count());
            let names = parts
                .iter()
                .map(|c| c.designator.as_str())
                .collect::<Vec<_>>();
            if !names.is_empty() {
                ui.label(names.join(", "));
            }
            let mut counts = BTreeMap::new();
            for (kind, count) in [
                ("tracks", tracks.len()),
                (
                    "pads",
                    state
                        .pcb
                        .pads
                        .iter()
                        .filter(|p| selected.contains(&p.id))
                        .count(),
                ),
                (
                    "vias",
                    state
                        .pcb
                        .vias
                        .iter()
                        .filter(|v| selected.contains(&v.id))
                        .count(),
                ),
                (
                    "footprints",
                    state
                        .pcb
                        .components
                        .iter()
                        .filter(|c| selected.contains(&c.id))
                        .count(),
                ),
                (
                    "wires",
                    state
                        .schematic
                        .wires
                        .iter()
                        .filter(|w| selected.contains(&w.id))
                        .count(),
                ),
                (
                    "net labels",
                    state
                        .schematic
                        .labels
                        .iter()
                        .filter(|l| selected.contains(&l.id))
                        .count(),
                ),
                (
                    "junctions",
                    state
                        .schematic
                        .junctions
                        .iter()
                        .filter(|j| selected.contains(&j.id))
                        .count(),
                ),
            ] {
                if count > 0 {
                    counts.insert(kind, count);
                }
            }
            if !counts.is_empty() {
                ui.label(
                    counts
                        .into_iter()
                        .map(|(kind, n)| format!("{kind} ({n})"))
                        .collect::<Vec<_>>()
                        .join(", "),
                );
            }
        }
        let track_width = tracks.len() == ids.len();
        let footprints: Vec<_> = state
            .pcb
            .components
            .iter()
            .filter(|p| selected.contains(&p.id))
            .collect();
        let legend_width = multiple && footprints.len() == ids.len();
        let labels = multiple
            && state
                .schematic
                .labels
                .iter()
                .filter(|l| l.power.is_none() && selected.contains(&l.id))
                .count()
                == ids.len();
        if !multiple && self.tab.is_schematic() && self.object_list.single_dialog() {
            self.single_smart(ui, None);
            return false;
        }
        if labels {
            ui.strong("Net Labels");
            self.property_search(ui);
            if self
                .property_context
                .matches("Name Net Label Scope Global Sheet-local Case-sensitive")
            {
                let selected = state
                    .schematic
                    .labels
                    .iter()
                    .filter(|l| self.selection.contains(l.id));
                let scope = if self.global_label_scope(state) || selected.clone().all(|l| l.global)
                {
                    "Global"
                } else if selected.clone().all(|l| !l.global) {
                    "Sheet-local"
                } else {
                    "Mixed scope"
                };
                ui.weak(if state.manifest.exact_names() {
                    format!("{scope} · Case-sensitive")
                } else {
                    scope.into()
                });
            } else {
                ui.weak("No matching group properties");
                return true;
            }
        }
        let ids = &self.selection.ids;
        if track_width || labels || (multiple && parts.len() == ids.len()) {
            self.list_properties(ui);
            return multiple;
        }
        if legend_width {
            if self.component_details(ui, state, &footprints) {
                return true;
            }
            let ids = &self.selection.ids;
            let label = "Designator stroke width (mm)";
            let values: Vec<_> = footprints
                .iter()
                .map(|p| width_mm(eda_engine::legend::editable_style(p).stroke))
                .collect();
            let value = values[0].clone();
            let mixed = values.iter().any(|v| *v != value);
            let baseline = if mixed { String::new() } else { value.clone() };
            let draft = self.selection.draft.get_or_insert_with(|| PropertyDraft {
                ids: ids.clone(),
                values: values.clone(),
                text: baseline.clone(),
                baseline: baseline.clone(),
                conflicted: false,
            });
            if draft.ids != *ids {
                *draft = PropertyDraft {
                    ids: ids.clone(),
                    values,
                    text: baseline.clone(),
                    baseline: baseline.clone(),
                    conflicted: false,
                };
            } else if draft.values != values {
                draft.conflicted = draft.text != draft.baseline && draft.text != baseline;
                if !draft.conflicted {
                    draft.text = baseline.clone();
                }
                draft.baseline = baseline.clone();
                draft.values = values;
            }
            if draft.conflicted {
                ui.label("Selected properties changed in the session.");
                if ui.button("Reload values").clicked() {
                    draft.text = baseline.clone();
                    draft.conflicted = false;
                }
            }
            ui.label(label);
            let response = ui.add(
                egui::TextEdit::singleline(&mut draft.text).hint_text(if mixed {
                    "Multiple values"
                } else {
                    ""
                }),
            );
            let changed = if mixed {
                !draft.text.is_empty()
            } else {
                draft.text != value
            };
            let valid =
                eda_model::units::parse_length(&draft.text, Unit::Millimeter).is_ok_and(|v| {
                    v > 0
                        && footprints
                            .iter()
                            .all(|p| eda_engine::legend::editable_style(p).height > v)
                });
            if ui
                .add_enabled(
                    changed && valid && !draft.conflicted,
                    egui::Button::new("Apply Width"),
                )
                .clicked()
            {
                let width = draft.text.clone();
                self.execute(Command::SetDesignatorStroke {
                    component_ids: ids.clone(),
                    width,
                    unit: Unit::Millimeter,
                });
                return multiple;
            }
            if changed && !valid {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    "Enter a positive width within the allowed size.",
                );
            }
            if changed && ui.button("Cancel edit").clicked() {
                draft.text = baseline.clone();
                draft.conflicted = false;
                return multiple;
            }
            response.on_hover_text("Applies to every selected object");
        } else if multiple {
            let vias: Vec<_> = state
                .pcb
                .vias
                .iter()
                .filter(|v| selected.contains(&v.id))
                .collect();
            if vias.len() == ids.len() {
                self.via_tenting(ui, &state.pcb.board, &vias);
            } else if tracks.len() + vias.len() != ids.len() {
                ui.label("These objects have no shared editable property.");
            }
        }
        multiple
    }
}

impl Selection {
    pub(super) fn preview_object(&self, painter: &egui::Painter, rect: Rect, id: Id) {
        painter.rect_filled(rect, 0., Color32::BLACK);
        let Some(parts) = self.geometry.as_ref().and_then(|(_, geom)| geom.0.get(&id)) else {
            return;
        };
        let bounds = parts.iter().fold(Rect::NOTHING, |r, &s| r.union(extent(s)));
        let scale = (rect.width() / bounds.width())
            .min(rect.height() / bounds.height())
            .min(4.)
            * 0.78;
        let map =
            |q: P| rect.center() + (Pos2::new(q.x as f32, q.y as f32) - bounds.center()) * scale;
        let color = Color32::from_rgb(218, 196, 113);
        for &shape in parts {
            match shape {
                Shape::Circle(c, r) => {
                    painter.circle_filled(map(c), r as f32 * scale, color);
                    painter.circle_filled(map(c), r as f32 * scale * 0.45, Color32::BLACK);
                }
                Shape::Capsule(a, b, r) => {
                    painter.line_segment(
                        [map(a), map(b)],
                        Stroke::new((2. * r as f32 * scale).max(1.), color),
                    );
                }
                _ => {
                    let (a, b) = shape.bounds();
                    painter.rect_filled(Rect::from_two_pos(map(a), map(b)), 1., color);
                }
            }
        }
    }
    pub(super) fn geometry_current(&self, tab: Tab, revision: Option<ProjectRevision>) -> bool {
        self.geometry
            .as_ref()
            .is_some_and(|(key, _)| key.editor == tab && key.revision == revision)
    }
    pub(super) fn visible_bounds(
        &self,
        tab: Tab,
        revision: Option<ProjectRevision>,
    ) -> Option<(Point, Point)> {
        self.bounds_for(tab, revision, &self.ids)
    }
    pub(super) fn bounds_for(
        &self,
        tab: Tab,
        revision: Option<ProjectRevision>,
        ids: &[Id],
    ) -> Option<(Point, Point)> {
        let (key, geometry) = self.geometry.as_ref()?;
        if key.editor != tab || key.revision != revision {
            return None;
        }
        let bounds = ids
            .iter()
            .filter_map(|id| geometry.0.get(id))
            .flatten()
            .fold(Rect::NOTHING, |bounds, &shape| bounds.union(extent(shape)));
        if !bounds.is_finite() {
            return None;
        }
        let a = key.view.world_mm(bounds.min);
        let b = key.view.world_mm(bounds.max);
        let native = |v: Vec2| {
            Point::new(
                (v.x * NATIVE_PER_MM).round() as i64,
                (v.y * NATIVE_PER_MM).round() as i64,
            )
        };
        Some((
            native(a.min(b) - Vec2::splat(1.)),
            native(a.max(b) + Vec2::splat(1.)),
        ))
    }
}

impl DesktopApp {
    fn finish_route_selection(
        &mut self,
        state: &ProjectState,
        seeds: &HashSet<Id>,
        layer: Option<Layer>,
    ) {
        let layer = layer.map(Layer::bit);
        self.selection.ids = eda_engine::route_selection::routed_connection(state, seeds, layer);
        self.tool = Tool::Select;
        self.status = format!(
            "Selected {} routed objects up to terminal pads",
            self.selection.ids.len()
        );
        self.reveal(PanelTab::Properties);
    }
    pub(super) fn begin_copper_selection(&mut self, tool: Tool) {
        self.reset_editor_interaction();
        self.tool = tool;
        self.status = match tool {
            Tool::SelectNet => "Click copper, or click empty space to choose a net",
            Tool::SelectPhysical | Tool::SelectPhysicalLayer => {
                "Click routed copper to select its connection up to the next pad"
            }
            Tool::SelectComponentConnections => "Click a component to select its pad-to-pad routes",
            Tool::SelectComponentNets => "Click a component to select the nets on its pads",
            _ => "Click copper to select its physical connections · Esc to cancel",
        }
        .into();
    }
    pub(super) fn pick_copper_selection(
        &mut self,
        r: &egui::Response,
        view: &View,
        state: &ProjectState,
    ) {
        if r.secondary_clicked() {
            self.reset_editor_interaction();
            return;
        }
        if r.clicked()
            && let Some(pos) = r.interact_pointer_pos()
        {
            let hits = self.pick_candidates(state, view, pos);
            if matches!(
                self.tool,
                Tool::SelectComponentNets | Tool::SelectComponentConnections
            ) {
                if let Some(id) = hits
                    .iter()
                    .find_map(|(id, _)| {
                        state
                            .pcb
                            .components
                            .iter()
                            .find(|c| c.id == *id)
                            .map(|c| c.id)
                    })
                    .or_else(|| {
                        hits.iter().find_map(|(id, _)| {
                            state
                                .pcb
                                .pads
                                .iter()
                                .find(|p| p.id == *id)
                                .map(|p| p.component_id)
                        })
                    })
                {
                    if self.tool == Tool::SelectComponentConnections {
                        let seeds = state
                            .pcb
                            .pads
                            .iter()
                            .filter(|p| p.component_id == id)
                            .map(|p| p.id)
                            .collect();
                        self.finish_route_selection(state, &seeds, None);
                        return;
                    }
                    let nets = state
                        .pcb
                        .pads
                        .iter()
                        .filter(|p| p.component_id == id)
                        .filter_map(|p| p.net_id)
                        .collect();
                    self.select_net_ids(nets);
                }
                return;
            }
            let seed = hits
                .into_iter()
                .map(|(id, _)| id)
                .find(|id| !state.pcb.components.iter().any(|c| c.id == *id));
            if self.tool == Tool::SelectNet {
                if let Some(id) = seed {
                    let net = state
                        .pcb
                        .pads
                        .iter()
                        .find(|p| p.id == id)
                        .and_then(|p| p.net_id)
                        .or_else(|| {
                            state
                                .pcb
                                .tracks
                                .iter()
                                .find(|t| t.id == id)
                                .map(|t| t.net_id)
                        })
                        .or_else(|| state.pcb.vias.iter().find(|v| v.id == id).map(|v| v.net_id));
                    if let Some(n) = net {
                        self.select_net_ids(HashSet::from([n]));
                    } else {
                        self.status = "This object has no net".into();
                    }
                } else {
                    self.net_name_query = Some(String::new());
                }
                return;
            }
            if let Some(id) = seed {
                if matches!(self.tool, Tool::SelectPhysical | Tool::SelectPhysicalLayer) {
                    let layer = if self.tool == Tool::SelectPhysicalLayer {
                        Some(
                            state
                                .pcb
                                .tracks
                                .iter()
                                .find(|t| t.id == id)
                                .map_or(self.layer, |t| t.layer),
                        )
                    } else {
                        None
                    };
                    self.finish_route_selection(state, &HashSet::from([id]), layer);
                    return;
                }
                self.selection.ids = eda_engine::geometry::connected_copper(state, id)
                    .into_iter()
                    .filter(|&id| self.allowed_copper(state, id))
                    .collect();
                self.tool = Tool::Select;
                self.status = format!(
                    "Selected {} connected copper objects",
                    self.selection.ids.len()
                );
                self.reveal(PanelTab::Properties);
            }
        }
    }
}

impl DesktopApp {
    pub(super) fn type_controls(&mut self, ui: &mut egui::Ui) {
        let pcb = self.tab == Tab::Pcb;
        let old = self.sch_filter;

        let f = &mut self.pcb_ui.filter;
        let s = &mut self.sch_filter;
        let toggles: &mut [(&str, &mut bool)] = if pcb {
            &mut [
                ("Components", &mut f.components),
                ("Pads", &mut f.pads),
                ("Tracks", &mut f.tracks),
                ("Polygons", &mut f.polygons),
                ("Vias", &mut f.vias),
                ("Fills / Regions", &mut f.fixed),
                ("Cutouts", &mut f.cutout),
                ("Slots", &mut f.slot),
                ("Strings", &mut f.string),
                ("Dimensions", &mut f.dimension),
                ("Solder Mask", &mut f.mask),
                ("Paste", &mut f.paste),
                ("Other", &mut f.other),
            ]
        } else {
            &mut [
                ("Components", &mut s.components),
                ("Wires", &mut s.wires),
                ("Buses", &mut s.buses),
                ("Power Ports", &mut s.power),
                ("Ports", &mut s.ports),
                ("Junctions", &mut s.junctions),
                ("Net Labels", &mut s.labels),
                ("Sheet Symbols", &mut s.interfaces),
                ("Directives", &mut s.directives),
                ("Compile Masks", &mut s.masks),
                ("Texts", &mut s.notes),
                ("Drawing objects", &mut s.graphics),
            ]
        };
        ui.add_enabled_ui(pcb || !s.text.active(), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (name, on) in [("All On", true), ("All Off", false)] {
                    if ui
                        .selectable_label(toggles.iter().all(|(_, v)| **v == on), name)
                        .clicked()
                    {
                        for (_, v) in toggles.iter_mut() {
                            **v = on;
                        }
                    }
                }
                if toggles.iter().any(|(_, v)| **v) && toggles.iter().any(|(_, v)| !**v) {
                    ui.label("Custom");
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (name, v) in toggles.iter_mut() {
                    if ui
                        .add(egui::Button::new(egui::RichText::new(*name).small()).selected(**v))
                        .clicked()
                    {
                        **v = !**v;
                    }
                }
            });
        });
        if !pcb {
            self.caption_filter(ui);
        }
        if !pcb && old != self.sch_filter {
            self.drawing = Default::default();
            self.clear_caption_edit();
        }
        self.refresh_selection();
    }
    pub(super) fn selection_choices(&mut self, ui: &mut egui::Ui, select: bool) {
        if !self.shortcut_idle()
            || self.tab.is_schematic() && self.documents.hierarchy.compiled.is_some()
        {
            ui.disable();
        }
        if !select
            && self.tab.is_schematic()
            && (ui.button("All Sheets    X, D").clicked()
                || (ui.is_enabled()
                    && egui::Popup::is_id_open(ui.ctx(), egui::Id::unique("area_selection"))
                    && free::exact_key(ui, egui::Key::D, |m| m.is_none())))
        {
            self.selection.replace(None);
            self.documents
                .selections
                .retain(|tab, _| !tab.is_schematic());
            self.clear_navigation();
            ui.close();
            return;
        }
        if ui
            .button(if select { "All    Ctrl+A" } else { "All" })
            .clicked()
            || (ui.is_enabled()
                && egui::Popup::is_id_open(ui.ctx(), egui::Id::unique("area_selection"))
                && free::exact_key(ui, egui::Key::A, |m| m.is_none()))
        {
            if !select {
                self.drawing = Default::default();
                self.selection.replace(None);
            } else if self.tab.is_schematic() {
                self.select_all_on_sheet();
                self.refresh_selection();
            } else if let (Some(s), Some(rev)) = (&self.state, self.revision) {
                self.object_list.update(s, rev, self.tab);
                self.selection.replace(None);
                self.selection.ids = self.object_list.rows.iter().map(|r| r.id).collect();
                self.selection.ids.sort_unstable();
                self.refresh_selection();
            }
            ui.close();
        }
        self.area_commands(ui, select);
        if select && self.tab.is_schematic() {
            if ui.button("Connection").clicked() {
                self.bar_tool(Tool::SelectConnection);
                ui.close();
            }
            if ui.add_enabled(self.selection.single().is_some(), egui::Button::new("Physical Connection"))
                .on_hover_text("Select touching wires, labels and junctions from a selected wire, ordinary label or junction")
                .clicked() {
                self.physical_connection();
                ui.close();
            }
        }
    }
    fn terminal_description(state: &ProjectState, id: Id) -> Option<String> {
        for sheet in &state.schematic.sheets {
            if let Some(port) = sheet.ports.iter().find(|p| p.id == id) {
                return Some(format!("Port · {}", port.caption()));
            }
            for symbol in &sheet.symbols {
                if let Some(entry) = symbol.entries.iter().find(|e| e.id == id) {
                    return Some(format!("Sheet Entry · {}", entry.caption()));
                }
            }
        }
        None
    }

    pub(super) fn context_candidates(
        &self,
        state: &ProjectState,
        view: &View,
        pos: Pos2,
    ) -> Vec<(Id, String)> {
        if self.tab == Tab::Pcb {
            return self.pick_candidates(state, view, pos);
        }
        let Some((key, geom)) = &self.selection.geometry else {
            return vec![];
        };
        if key.editor != self.tab
            || key.revision != self.revision
            || key.view != *view
            || key.schematic != self.sch_filter
        {
            return vec![];
        }
        geom.matching(Rect::from_center_size(pos, Vec2::splat(7.)), true)
            .into_iter()
            .filter(|id| self.allows(*id))
            .map(|id| {
                let label = self
                    .object_list
                    .rows
                    .iter()
                    .find(|r| r.id == id)
                    .map_or_else(
                        || Self::terminal_description(state, id).unwrap_or_else(|| id.to_string()),
                        |r| {
                            if let Some(h) = eda_engine::bus::Harness::fields(&r.name) {
                                let kind = if r.kind == "Bus" {
                                    "Signal Harness"
                                } else {
                                    "Harness Connector"
                                };
                                format!("{kind} · {}", h.caption())
                            } else if let Some(b) = eda_engine::bus::find(state, id)
                                && let Some((_, h)) = eda_engine::bus::harness_at(
                                    &state.schematic,
                                    b.sheet_id,
                                    b.vertices[0],
                                )
                            {
                                let kind = if b.entry {
                                    "Harness Entry"
                                } else {
                                    "Signal Harness"
                                };
                                format!("{kind} · {}", h.caption())
                            } else {
                                format!("{} · {}", r.kind, r.name)
                            }
                        },
                    );
                (id, label)
            })
            .collect()
    }
    pub(super) fn selection_context(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        view: &View,
    ) {
        self.jump_menu(ui);
        self.command_button(ui, EditorAction::ClearFilter);
        if let Some(rev) = self.revision {
            self.object_list.update(state, rev, self.tab);
        }
        if let Some(pos) = self.selection.wire_context {
            let candidates = self.context_candidates(state, view, pos);
            for (id, label) in candidates {
                ui.label(label);
                if ui.button("Properties").clicked() {
                    self.selection.replace(Some(id));
                    self.reveal(PanelTab::Properties);
                    ui.close();
                }
                if ui.button("Find Similar Objects…").clicked() {
                    self.similar_reference(id);
                    ui.close();
                }
            }
        }
        if !self.selection.ids.is_empty() && ui.button("Properties of Selection").clicked() {
            self.reveal(PanelTab::Properties);
            ui.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_filter_keeps_scope_independent_from_selection_and_rechecks_types() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let state = eda_engine::fixture::power_io();
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let expr = "IsPart And Designator Like 'J*'";
        let ids = eda_engine::filter::matching(&state, state.schematic.id, expr).unwrap();
        assert_eq!(ids.len(), 3);
        let other = state
            .schematic
            .components
            .iter()
            .find(|c| c.designator == "D1")
            .unwrap()
            .id;
        app.apply_results(
            ids.clone(),
            query_panel::Options {
                select: true,
                clear: true,
                display: query_panel::Display::Mask,
                ..Default::default()
            },
            Some(expr.into()),
            None,
        );
        assert_eq!(app.selection.ids.len(), 3);
        assert!(!app.allows(other));
        app.selection.canvas_pick(Some(ids[0]), false);
        app.selection.canvas_pick(Some(ids[0]), false);
        assert!(app.selection.ids.is_empty());
        assert_eq!(app.documents.filters[&Tab::Schematic].ids.len(), 3);
        app.selection.pick(Some(ids[0]), true);
        app.clear_filter();
        assert_eq!(app.selection.single(), Some(ids[0]));
        assert!(app.allows(other));
        app.sch_filter.components = false;
        app.refresh_selection();
        assert!(app.selection.ids.is_empty());
        app.sch_filter.components = true;
        app.refresh_selection();
        assert!(app.selection.ids.is_empty());
        app.apply_results(
            ids.clone(),
            query_panel::Options {
                select: true,
                display: query_panel::Display::Dim,
                ..Default::default()
            },
            None,
            Some(vec![ids[2]]),
        );
        assert!(app.allows(other));
        assert_eq!(app.selection.single(), Some(ids[2]));
    }
    #[test]
    fn rotating_a_mirrored_selection_updates_handles_in_the_same_frame() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let mut state = eda_engine::fixture::power_io();
        eda_engine::fixture::layout_power_io_schematic(&mut state);
        let part = state
            .schematic
            .components
            .iter_mut()
            .find(|c| c.designator == "R1")
            .unwrap();
        part.position = Point::default();
        part.mirrored = true;
        let id = part.id;
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.selection.replace(Some(id));
        let ctx = egui::Context::default();
        let frame = |app: &mut DesktopApp, events| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.))),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| app.editor(ui))
                .textures_delta
                .clear();
        };
        let bounds = |app: &DesktopApp| {
            let (key, g) = app.selection.geometry.as_ref().unwrap();
            assert_eq!(key.revision, app.revision);
            g.0[&id]
                .iter()
                .fold(Rect::NOTHING, |r, &s| r.union(extent(s)))
                .size()
        };
        frame(
            &mut app,
            vec![egui::Event::PointerMoved(Pos2::new(500., 400.))],
        );
        frame(&mut app, vec![]);
        let initial = bounds(&app);
        assert!(initial.y > initial.x);
        frame(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Space,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let part = app
            .state
            .as_ref()
            .unwrap()
            .schematic
            .components
            .iter()
            .find(|c| c.id == id)
            .unwrap();
        assert_eq!((part.rotation, part.mirrored), (270, true));
        for _ in 0..2 {
            let size = bounds(&app);
            assert!(
                (size.x - initial.y).abs() < 0.01 && (size.y - initial.x).abs() < 0.01,
                "handle extents {initial:?} -> {size:?}"
            );
            frame(&mut app, vec![]);
        }
    }

    #[test]
    fn power_outline_encloses_the_caption_without_a_body_hit_or_handles() {
        let mut geometry = PickGeometry::default();
        let id = Id::new_v4();
        let glyph = Rect::from_center_size(Pos2::new(60., 30.), Vec2::splat(20.));
        let caption = Rect::from_center_size(Pos2::new(60., 80.), Vec2::new(72., 12.));
        geometry.add(id, rect_shape(glyph));
        geometry.1.insert(id, caption);
        assert!(geometry.matching(caption, true).is_empty());
        let mut frame = egui::Context::default().run_ui(Default::default(), |ui| {
            geometry.handles(ui.painter(), &[id], Color32::YELLOW)
        });
        frame.textures_delta.clear();
        let mut bounds = Rect::NOTHING;
        let mut segments = 0;
        for item in frame.shapes {
            if let egui::Shape::LineSegment { points, stroke } = item.shape {
                assert!(stroke.color.g() > stroke.color.r());
                segments += 1;
                bounds = bounds.union(Rect::from_points(&points));
            }
        }
        assert!(segments > 4 && bounds.contains_rect(glyph.union(caption)));
    }
    #[test]
    fn directional_box_uses_all_segments_for_enclosure_and_real_ink_for_crossing() {
        let diagonal = Id::new_v4();
        let part = Id::new_v4();
        let rect = |x, y, a, b| Rect::from_two_pos(Pos2::new(x, y), Pos2::new(a, b));
        let mut geometry = PickGeometry::default();
        geometry.add(
            diagonal,
            Shape::Capsule(p(Pos2::new(0., 0.)), p(Pos2::new(30., 30.)), 1.),
        );
        geometry.add(
            diagonal,
            Shape::Capsule(p(Pos2::new(30., 30.)), p(Pos2::new(40., 30.)), 1.),
        );
        geometry.add(part, rect_shape(rect(3., 15., 8., 20.)));
        assert_eq!(geometry.matching(rect(2., 14., 10., 21.), true), vec![part]);
        assert_eq!(geometry.matching(rect(1., 1., 20., 21.), false), vec![part]);
        assert_eq!(geometry.matching(rect(1., 1., 20., 21.), true).len(), 2);
        assert!(
            geometry
                .matching(rect(-1., -1., 40., 10.), false)
                .is_empty()
        );
        let mut selection = Selection::default();
        selection.pick(Some(diagonal), false);
        selection.pick(Some(part), true);
        assert!(selection.single().is_none() && selection.contains(diagonal));
        selection.pick(Some(diagonal), true);
        assert_eq!(selection.single(), Some(part));
    }
}
