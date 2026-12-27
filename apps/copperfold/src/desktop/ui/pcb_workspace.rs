use super::*;
use crate::desktop::surface;

pub(super) const COPPER_LAYERS: [Layer; 2] = [Layer::TopCopper, Layer::BottomCopper];

#[cfg(test)]
pub(super) fn other_layer(layer: Layer) -> Layer {
    if layer == Layer::TopCopper {
        Layer::BottomCopper
    } else {
        Layer::TopCopper
    }
}
pub(super) fn layer_name(layer: Layer) -> &'static str {
    if matches!(layer, Layer::Inner(_)) {
        return "Mid-Layer";
    }
    if layer == Layer::TopCopper {
        "Top Layer"
    } else {
        "Bottom Layer"
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum LayerMode {
    #[default]
    Normal,
    Hide,
    Gray,
    Mono,
}
impl LayerMode {
    const MODES: [Self; 4] = [Self::Normal, Self::Hide, Self::Gray, Self::Mono];
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Normal => "Multilayer",
            Self::Hide => "Hide Other Layers",
            Self::Gray => "Gray Scale Other Layers",
            Self::Mono => "Monochrome Other Layers",
        }
    }
    pub(super) fn color(self, color: Color32) -> Color32 {
        match self {
            Self::Gray => Color32::from_gray(
                ((u16::from(color.r()) * 3 + u16::from(color.g()) * 6 + u16::from(color.b())) / 14)
                    as u8,
            ),
            Self::Mono => Color32::from_gray(75),
            _ => color,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct SelectionFilter {
    pub cutout: bool,
    pub slot: bool,
    pub mask: bool,
    pub paste: bool,
    pub string: bool,
    pub dimension: bool,
    pub other: bool,
    pub fixed: bool,
    pub polygons: bool,
    pub tracks: bool,
    pub components: bool,
    pub vias: bool,
    pub pads: bool,
}
impl Default for SelectionFilter {
    fn default() -> Self {
        Self {
            cutout: true,
            slot: true,
            mask: true,
            paste: true,
            string: true,
            dimension: true,
            other: true,
            fixed: true,
            polygons: true,
            tracks: true,
            components: true,
            vias: true,
            pads: true,
        }
    }
}

/// Axis-aligned local extents rotate with the footprint.
#[derive(Clone, Copy)]
pub(super) struct FootprintBody {
    min: Point,
    max: Point,
}

impl FootprintBody {
    pub(super) fn from_model(fp: &eda_model::Footprint) -> Self {
        if fp.details.mounting_hole {
            let (min, max) = eda_engine::geometry::footprint_bounds(fp);
            return Self { min, max };
        }
        let mut lo = Point::new(i64::MAX, i64::MAX);
        let mut hi = Point::new(i64::MIN, i64::MIN);
        let mut include = |p: Point, dx: i64, dy: i64| {
            lo.x = lo.x.min(p.x - dx);
            lo.y = lo.y.min(p.y - dy);
            hi.x = hi.x.max(p.x + dx);
            hi.y = hi.y.max(p.y + dy);
        };
        let margin = (NATIVE_PER_MM * 0.45).round() as i64;
        for p in &fp.pads {
            let (a, b) = eda_engine::geometry::placed_land(p, p.position.into(), 0, false).bounds();
            include(
                Point::new(a.x.floor() as i64, a.y.floor() as i64),
                margin,
                margin,
            );
            include(
                Point::new(b.x.ceil() as i64, b.y.ceil() as i64),
                margin,
                margin,
            );
        }
        for stroke in &fp.legend {
            for &vertex in &stroke.vertices {
                include(vertex, stroke.width / 2, stroke.width / 2);
            }
        }
        if lo.x > hi.x {
            lo = Point::new(-margin, -margin);
            hi = Point::new(margin, margin);
        }
        Self { min: lo, max: hi }
    }

    pub(super) fn shape(
        self,
        c: &eda_model::BoardComponent,
        view: &View,
    ) -> eda_engine::geometry::Shape {
        selection::screen_shape(
            view,
            eda_engine::geometry::placed_body(c, (self.min, self.max)),
        )
    }
    pub(super) fn screen(self, c: &eda_model::BoardComponent, view: &View) -> Rect {
        let (a, b) = self.shape(c, view).bounds();
        Rect::from_two_pos(
            Pos2::new(a.x as f32, a.y as f32),
            Pos2::new(b.x as f32, b.y as f32),
        )
    }
}

pub(super) struct PcbWorkspace {
    pub legend: Option<designators::Drag>,
    pub cursor: Point,
    pub origin: Point,
    pub setting_origin: bool,
    pub grid_dialog: bool,
    pub outline: board_shape::Options,
    pub excluded: u64,
    pub view_options: bool,
    pub swatches: HashMap<u64, Color32>,
    pub net_class: String,
    pub terminal: String,
    pub pickup: board_move::Pickup,
    pub bodies: HashMap<Id, FootprintBody>,
    pub mode: LayerMode,
    pub enabled_modes: [bool; 3],
    pub filter: SelectionFilter,

    pub picker: Option<(Pos2, Vec<(Id, String)>)>,
    pub cycle: bool,
    pub picker_toggle: bool,
    pub hover: usize,
    pub last_pick: Option<Point>,
    pub plane: Option<(Layer, Id, ProjectRevision)>,
    pub layer_list: bool,
    pub click_to_place: bool,
}
impl Default for PcbWorkspace {
    fn default() -> Self {
        Self {
            legend: None,
            cursor: Point::default(),
            origin: Point::default(),
            setting_origin: false,
            grid_dialog: false,
            outline: Default::default(),
            excluded: 0,
            view_options: false,
            swatches: Default::default(),
            net_class: String::new(),
            terminal: String::new(),
            pickup: Default::default(),
            bodies: HashMap::new(),
            mode: LayerMode::Normal,
            enabled_modes: [true, false, false],
            filter: SelectionFilter::default(),

            picker: None,
            cycle: false,
            picker_toggle: false,
            hover: 0,
            last_pick: None,
            plane: None,
            layer_list: false,
            click_to_place: false,
        }
    }
}
impl PcbWorkspace {
    pub fn clear_gesture(&mut self, status: &mut String) {
        self.setting_origin = false;
        self.grid_dialog = false;
        self.legend = None;
        if self.pickup.sequence.take().is_some() {
            *status = "Reposition canceled · no placements applied".into();
        }
        self.pickup.anchor = None;
        if self.pickup.rotate.take().is_some() {
            *status = "Rotation canceled".into();
        }
        self.pickup.draft = None;
        self.pickup.command = None;
        self.pickup.connection = None;
        self.pickup.choose = false;
        self.picker = None;
        self.cycle = false;
        self.last_pick = None;
        self.click_to_place = false;
        self.layer_list = false;
    }
    fn cycle_mode(&mut self) {
        let start = LayerMode::MODES
            .iter()
            .position(|m| *m == self.mode)
            .unwrap();
        for step in 1..=4 {
            let i = (start + step) % 4;
            if i == 0 || self.enabled_modes[i - 1] {
                self.mode = LayerMode::MODES[i];
                break;
            }
        }
    }
    pub fn mode_config(&mut self, ui: &mut egui::Ui) {
        ui.collapsing("Single Layer Modes", |ui| {
            for (enabled, mode) in self.enabled_modes.iter_mut().zip(&LayerMode::MODES[1..]) {
                if ui.checkbox(enabled, mode.name()).changed() && !*enabled && self.mode == *mode {
                    self.mode = LayerMode::Normal;
                }
            }
        });
    }
}

impl DesktopApp {
    pub(super) fn layer_shown(&self, layer: Layer) -> bool {
        if layer.bit() > 2 {
            return self.stack_ui.hidden & layer.bit() == 0;
        }
        if layer == Layer::TopCopper {
            self.view_top_copper
        } else {
            self.view_bottom_copper
        }
    }
    pub(super) fn pick_mask(&self) -> u64 {
        self.board_layers()
            .into_iter()
            .filter(|&l| self.pick_layer(l))
            .fold(0, |m, l| m | l.bit())
    }
    pub(super) fn pick_layer(&self, layer: Layer) -> bool {
        self.layer_shown(layer) && (self.pcb_ui.mode == LayerMode::Normal || layer == self.layer)
    }
    pub(super) fn activate_layer(&mut self, layer: Layer) {
        if self.pcb_ui.mode != LayerMode::Normal && self.pcb_ui.excluded & layer.bit() != 0 {
            self.pcb_ui.mode = LayerMode::Normal;
        }
        self.set_fixed_layer(layer);
        self.drawing_layers.active = None;
        self.artwork = None;
        self.primitive.set_layer(layer);
        if self.path.is_empty() || self.layer == layer {
            if self.gesture.transition.take().is_some() {
                self.gesture.mask = 0;
                self.status = "Via canceled".into();
            }
            self.layer = layer;
        } else {
            self.switch_route_layer(layer);
        }
        if self.layer == layer {
            if layer.bit() > 2 {
                self.stack_ui.hidden &= !layer.bit()
            } else if layer == Layer::TopCopper {
                self.view_top_copper = true;
            } else {
                self.view_bottom_copper = true;
            }
            self.pcb_ui.picker = None;
        }
    }
    fn visibility(&mut self, l: Layer, shown: bool) {
        let next = self.next_layer();
        if !shown && l == self.layer && (!self.path.is_empty() || next == l) {
            self.status = "Keep one active layer visible".into();
            return;
        }
        match l {
            Layer::TopCopper => self.view_top_copper = shown,
            Layer::BottomCopper => self.view_bottom_copper = shown,
            _ => {
                if shown {
                    self.stack_ui.hidden &= !l.bit()
                } else {
                    self.stack_ui.hidden |= l.bit()
                }
            }
        }
        if !shown && self.layer == l {
            self.activate_layer(next);
        }
        if shown && !self.layer_shown(self.layer) {
            self.activate_layer(l);
        }
        self.pcb_ui.picker = None;
    }
    pub(super) fn layer_tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.pcb_ui.outline.planning {
                ui.strong("Board Planning Mode");
            }
            self.artwork_menu(ui);
            ui.menu_button("Layers", |ui| self.layer_visibility(ui));
            ui.menu_button("LS", |ui| self.layer_set_choices(ui))
                .response
                .on_hover_text("Layer Sets");
            for layer in self.board_layers() {
                if !self.layer_shown(layer) {
                    continue;
                }
                let active = self.drawing_layers.active.is_none()
                    && self.artwork.is_none()
                    && self.layer == layer;
                let text = egui::RichText::new(self.numbered_title(layer));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    let color = self
                        .pcb_ui
                        .swatches
                        .get(&layer.bit())
                        .copied()
                        .unwrap_or_else(|| pcb_copper_color(layer));
                    let (swatch, response) =
                        ui.allocate_exact_size(Vec2::splat(9.), Sense::click());
                    ui.painter().rect_filled(swatch, 1., color);
                    let row = ui
                        .selectable_label(active, if active { text.strong() } else { text })
                        .union(response);
                    if row.double_clicked() {
                        self.pcb_ui.view_options = false;
                        self.reveal(PanelTab::View);
                    }
                    row.context_menu(|ui| {
                        ui.color_edit_button_srgba(
                            self.pcb_ui.swatches.entry(layer.bit()).or_insert(color),
                        );
                        if ui.button("Hide Layer").clicked() {
                            self.visibility(layer, false);
                            ui.close();
                        }
                        if ui.button("Show All Layers").clicked() {
                            for l in self.board_layers() {
                                self.visibility(l, true);
                            }
                            ui.close();
                        }
                        if ui.button("Highlight Layer").clicked() {
                            self.activate_layer(layer);
                            self.pcb_ui.mode = LayerMode::Gray;
                            ui.close();
                        }
                        if ui.button("View Configuration").clicked() {
                            self.pcb_ui.view_options = false;
                            self.reveal(PanelTab::View);
                            ui.close();
                        }
                        if ui.button("Layer Stack Manager").clicked() {
                            self.open_stack();
                            ui.close();
                        }
                    });
                    if row.clicked() {
                        self.activate_layer(layer);
                    }
                });
            }
            self.drawing_tabs(ui);
            if self.pcb_ui.mode != LayerMode::Normal {
                ui.separator();
                ui.label(self.pcb_ui.mode.name());
            }
        });
    }

    pub(super) fn layer_visibility(&mut self, ui: &mut egui::Ui) {
        for layer in self.board_layers() {
            let mut shown = self.layer_shown(layer);
            ui.horizontal_wrapped(|ui| {
                ui.color_edit_button_srgba(
                    self.pcb_ui
                        .swatches
                        .entry(layer.bit())
                        .or_insert_with(|| pcb_copper_color(layer)),
                );
                if ui.checkbox(&mut shown, self.layer_title(layer)).changed() {
                    self.visibility(layer, shown);
                }
                let mut included = self.pcb_ui.excluded & layer.bit() == 0;
                if ui
                    .checkbox(&mut included, "Single")
                    .on_hover_text("Include in Single Layer Mode")
                    .changed()
                {
                    self.pcb_ui.excluded ^= layer.bit();
                    self.ensure_included();
                }
            });
        }
    }
    fn ensure_included(&mut self) {
        if self.pcb_ui.mode != LayerMode::Normal && self.pcb_ui.excluded & self.layer.bit() != 0 {
            if let Some(l) = self
                .board_layers()
                .into_iter()
                .find(|&l| self.layer_shown(l) && self.pcb_ui.excluded & l.bit() == 0)
            {
                self.activate_layer(l);
            } else {
                self.pcb_ui.mode = LayerMode::Normal;
            }
        }
    }

    pub(super) fn visible_signals(&self) -> Vec<Layer> {
        self.board_layers()
            .into_iter()
            .filter(|&l| {
                self.layer_shown(l)
                    && (self.pcb_ui.mode == LayerMode::Normal
                        || self.pcb_ui.excluded & l.bit() == 0)
                    && self.state.as_ref().is_some_and(|s| s.pcb.board.signal(l))
            })
            .collect()
    }
    fn numbered_title(&self, l: Layer) -> String {
        self.visible_signals()
            .iter()
            .position(|&x| x == l)
            .map_or_else(
                || self.layer_title(l),
                |n| {
                    let title = self.layer_title(l);
                    if let Some(depth) = self.board_layers().iter().position(|&x| x == l)
                        && depth != n
                    {
                        format!("{} · L{} · {title}", n + 1, depth + 1)
                    } else {
                        format!("{} · {title}", n + 1)
                    }
                },
            )
    }
    pub(super) fn keypad_layer(&mut self, ui: &egui::Ui) -> bool {
        use egui::Key::*;
        let Some(index) = ui.input(|i| {
            i.events.iter().find_map(|event| {
                if let egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                    && modifiers.is_none()
                {
                    [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9]
                        .iter()
                        .position(|x| x == key)
                } else {
                    None
                }
            })
        }) else {
            return false;
        };
        if let Some(&layer) = self.visible_signals().get(index) {
            self.activate_layer(layer)
        } else {
            self.status = format!("No visible signal layer {}", index + 1)
        }
        true
    }
    pub(super) fn pcb_shortcuts(&mut self, ui: &mut egui::Ui) {
        if self.routing_keys(ui) {
            return;
        }
        let key = |mods, k| ui.input_mut(|i| i.consume_key(mods, k));
        if key(egui::Modifiers::NONE, egui::Key::Q) {
            if let Some(&(a, b)) = self
                .measurement
                .readings
                .iter()
                .rev()
                .find(|&&(a, b)| self.status == measure::distances(a, b, self.pcb_grid_mils))
            {
                self.status = measure::distances(a, b, !self.pcb_grid_mils);
            }
            self.pcb_grid_mils ^= true;
        }
        // consume_key(NONE, G) also accepts Shift+G. Leave the latter
        // available to the length tuning overlay, including selected patterns.
        if free::exact_key(ui, egui::Key::G, |m| m.is_none()) {
            self.pcb_ui.grid_dialog = true;
            if self.dragging {
                self.pcb_ui.click_to_place = true;
            }
        }
        if key(egui::Modifiers::CTRL, egui::Key::End) {
            self.jump_marker = Some((Tab::Pcb, self.pcb_ui.origin));
            self.focused = self.jump_marker;
        }
        if self.dragging && self.route_drag.is_none() {
            if key(egui::Modifiers::NONE, egui::Key::L) && !self.pcb_ui.pickup.connected {
                self.preview_mirrored ^= true;
                self.set_move_rotation(-self.pcb_ui.pickup.rotation);
            }
            return;
        }
        if self.tool == Tool::Select && self.align_key(ui) {
            return;
        }
        if self.tool == Tool::Route {
            if key(egui::Modifiers::SHIFT, egui::Key::W) {
                self.choose_width();
                return;
            }
            if key(egui::Modifiers::SHIFT, egui::Key::V) {
                self.choose_via();
                return;
            }
            if key(egui::Modifiers::SHIFT, egui::Key::D) {
                self.toggle_loops();
                return;
            }
            for (binding, swap) in [(egui::Key::Num9, true), (egui::Key::Num7, false)] {
                if key(egui::Modifiers::NONE, binding) {
                    self.change_connection(swap);
                    return;
                }
            }
            if key(egui::Modifiers::NONE, egui::Key::Num4) {
                self.cycle_via_mode();
                return;
            }
        }
        if self.tool == Tool::Route && key(egui::Modifiers::NONE, egui::Key::Num3) {
            self.set_width_mode(self.width_mode.next());
        }
        if key(egui::Modifiers::SHIFT, egui::Key::S) {
            self.pcb_ui.cycle_mode();
            self.ensure_included();
            self.pcb_ui.picker = None;
        }
        if key(egui::Modifiers::CTRL, egui::Key::D) {
            self.pcb_ui.view_options = true;
            self.reveal(PanelTab::View);
            return;
        }
        if key(egui::Modifiers::NONE, egui::Key::Plus) {
            self.step_layers(1);
        }
        if key(egui::Modifiers::NONE, egui::Key::Minus) {
            self.step_layers(-1);
        }
        if key(egui::Modifiers::CTRL, egui::Key::L) {
            self.pcb_ui.layer_list = true;
        } else if key(egui::Modifiers::NONE, egui::Key::L) {
            if self.tool == Tool::Route && !self.path.is_empty() {
                if self.path.len() == 1 && self.gesture.clicks.is_empty() {
                    self.activate_layer(self.next_layer());
                    if self.gesture.transition.take().is_some() {
                        self.status =
                            "L requires a spanning pad or via · use Ctrl+L to add a via".into()
                    }
                } else {
                    self.status = "Use Ctrl+L or numpad * to change layers with a via".into();
                }
            } else {
                self.pcb_ui.view_options = false;
                self.reveal(PanelTab::View);
            }
        }
        if ui.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Text(t) if t=="*"))
        }) {
            self.activate_layer(self.next_layer());
        }
    }

    pub(super) fn drag_filter(&self, s: &ProjectState) -> SelectionFilter {
        let mut f = self.pcb_ui.filter;
        let id = self.selection.single();
        f.tracks &= !self.guards("Track") || s.pcb.tracks.iter().any(|t| Some(t.id) == id);
        f.vias &= !self.guards("Via") || s.pcb.vias.iter().any(|v| Some(v.id) == id);
        f.components &=
            !self.guards("Component") || s.pcb.components.iter().any(|c| Some(c.id) == id);
        f
    }
    // A single board object can live in a specialized geometry editor.
    // Keep this identity when cycling, taking a snapshot or forming a group.
    pub(super) fn board_editor_id(&self) -> Option<Id> {
        self.fixed
            .selected
            .or_else(|| self.primitive.original.as_ref().map(|o| o.id))
    }
    pub(super) fn selected_members(&self) -> Vec<Id> {
        let mut ids = self.selection.in_pick_order();
        if self.tab == Tab::Pcb && ids.is_empty() {
            ids.extend(self.board_editor_id());
        }
        ids
    }
    pub(super) fn activate_board_editor(&mut self) {
        if self.tab == Tab::Pcb
            && let Some(id) = self.selection.single()
            && (self.picked_fixed(id) || self.picked_primitive(id))
        {
            self.free.docks.retain_canvas_focus();
        }
    }
    pub(super) fn board_pick(&mut self, hit: Option<Id>, toggle: bool) {
        if toggle && self.selection.ids.is_empty() {
            self.selection.replace(self.board_editor_id());
        }
        self.fixed = Default::default();
        self.primitive = Default::default();
        self.graphics = Default::default();
        self.pick_pattern_member(hit, toggle);
        if hit.is_some() {
            self.status = self.selection.selected_count();
        }
        self.activate_board_editor();
    }
    pub(super) fn choose_object(
        &mut self,
        _state: &ProjectState,
        view: &View,
        pos: Pos2,
        cycle: bool,
        candidates: Vec<(Id, String)>,
    ) {
        let toggle = !cycle && self.navigation.primary.shift;
        let double = !cycle && self.navigation.primary.double;
        self.pcb_ui.last_pick = Some(view.native(pos, 0.));
        if candidates.len() > 1 && !cycle && (self.preferences.popup_enabled || double) {
            if double
                && let Some((rev, before, editor)) = self.navigation.primary.first_click.take()
                && rev == self.revision
            {
                self.fixed = Default::default();
                self.primitive = Default::default();
                self.selection = before;
                if let Some(id) = editor {
                    self.selection.replace(Some(id));
                    self.activate_board_editor();
                }
            }
            self.pcb_ui.hover = 0;
            self.pcb_ui.picker_toggle = toggle;
            self.pcb_ui.picker = Some((pos, candidates));
            return;
        }
        let next = if (cycle || !toggle) && candidates.len() > 1 {
            candidates
                .iter()
                .position(|(id, _)| {
                    Some(*id) == self.selection.single().or_else(|| self.board_editor_id())
                })
                .map_or(0, |i| (i + 1) % candidates.len())
        } else {
            0
        };
        let hit = candidates.get(next).map(|r| r.0);
        if cycle && hit.is_none() {
            return;
        }
        self.board_pick(hit, toggle);
        self.pcb_ui.picker = None;
    }

    pub(super) fn board_choices(
        &self,
        s: &ProjectState,
        v: &View,
        pos: Pos2,
        cycle: bool,
    ) -> Vec<(Id, String)> {
        let mut items = self.pick_candidates(s, v, pos);
        items.retain(|(id, _)| self.admit_id(s, *id, false));
        if let Some(z) = self.polygon_at(s, v, pos)
            && self.admit("Polygon", false)
        {
            items.push((z.id, format!("Polygon · {}", self.layer_title(z.layer))));
        }
        for o in &s.pcb.board.primitives {
            let kind = primitive::guarded_kind(o.kind);
            if self.pcb_ui.filter.primitive(o.kind)
                && self.allows(o.id)
                && s.pcb.pattern(o.id).is_none()
                && self.primitive_visible(s, o)
                && primitive::hit(o, v, pos)
                && self.admit(kind, false)
            {
                items.push((o.id, format!("{kind} · {}", fixed::label(s, o.net_id))));
            }
        }
        for f in &s.pcb.board.fixed_copper {
            let kind = fixed::guarded_kind(f.kind);
            if self.hits_fixed(f, v, pos) && self.admit(kind, false) {
                items.push((f.id, format!("{kind} · {}", fixed::label(s, f.net_id))));
            }
        }
        let mut seen = HashSet::new();
        items.retain(|(id, _)| seen.insert(*id) && (!cycle || !board_move::locked(s, *id)));

        items.sort_by_cached_key(|(id, label)| {
            let row = self.object_list.rows.iter().find(|r| r.id == *id);
            let layers = row.map_or_else(
                || {
                    s.pcb
                        .board
                        .primitives
                        .iter()
                        .find(|o| o.id == *id)
                        .map_or(self.layer.bit(), |o| o.layers())
                },
                |r| r.layers,
            );
            let rank = match row
                .map_or_else(|| label.split_whitespace().next().unwrap_or(""), |r| r.kind)
            {
                "Pad" => 0,
                "Via" => 1,
                "Track" | "Arc" => 2,
                "Component" => 3,
                "Polygon" => 4,
                "Region" | "Fill" => 5,
                "String" => 6,
                _ => 7,
            };
            (layers & self.layer.bit() == 0, rank, *id)
        });
        items
    }
    pub(super) fn component_hits<'a>(
        &self,
        state: &'a ProjectState,
        view: &View,
        pos: Pos2,
    ) -> Vec<&'a eda_model::BoardComponent> {
        if !self.pcb_ui.filter.components {
            return Vec::new();
        }
        let mut hits: Vec<_> = state
            .pcb
            .components
            .iter()
            .filter_map(|c| {
                let side = if c.bottom {
                    Layer::BottomCopper
                } else {
                    Layer::TopCopper
                };
                if !self.allows(c.id) || !self.pick_layer(side) {
                    return None;
                }
                let body = self.pcb_ui.bodies.get(&c.footprint_id)?;
                let rect = body.screen(c, view);
                use eda_engine::geometry::{P, Shape, separation};
                (rect.expand(3.5).contains(pos)
                    && separation(
                        body.shape(c, view),
                        Shape::Circle(
                            P {
                                x: pos.x.into(),
                                y: pos.y.into(),
                            },
                            3.5,
                        ),
                    ) <= 0.)
                    .then_some((c, side, rect))
            })
            .collect();
        hits.sort_by(|(a, side_a, ra), (b, side_b, rb)| {
            rb.contains(pos)
                .cmp(&ra.contains(pos))
                .then_with(|| {
                    (Some(b.id) == self.selection.single())
                        .cmp(&(Some(a.id) == self.selection.single()))
                })
                .then_with(|| (*side_b == self.layer).cmp(&(*side_a == self.layer)))
                .then_with(|| ra.area().total_cmp(&rb.area()))
                .then_with(|| {
                    view.screen(a.position)
                        .distance_sq(pos)
                        .total_cmp(&view.screen(b.position).distance_sq(pos))
                })
                .then_with(|| a.id.cmp(&b.id))
        });
        hits.into_iter().map(|(c, _, _)| c).collect()
    }

    pub(super) fn pick_candidates(
        &self,
        state: &ProjectState,
        view: &View,
        pos: Pos2,
    ) -> Vec<(Id, String)> {
        let filter = self.pcb_ui.filter;
        let top = self.pick_layer(Layer::TopCopper);
        let bottom = self.pick_layer(Layer::BottomCopper);
        let mask = self.pick_mask();
        let net_name = |id| {
            state
                .pcb
                .nets
                .iter()
                .find(|n| Some(n.id) == id)
                .map_or("No Net", |n| n.name.as_str())
        };
        let mut hits = Vec::new();
        if filter.pads && mask != 0 {
            for h in &state.pcb.board.mounting_holes {
                if view.screen(h.position).distance(pos)
                    <= (h.diameter as f32 / NATIVE_PER_MM * view.camera.scale * 0.5).max(5.)
                {
                    hits.push((
                        h.id,
                        format!("NPTH · Ø {} mm · {}", selection::width_mm(h.diameter), h.id),
                    ))
                }
            }
            let p = view.native(pos, 0.);
            let pointer = eda_engine::geometry::Shape::Circle(p.into(), 0.);
            let pads: HashMap<_, _> = state.pcb.pads.iter().map(|p| (p.id, p)).collect();
            let hits_custom = eda_engine::custom_land::hits(state, p);
            for shape in eda_engine::geometry::copper(state) {
                if shape.layers & mask != 0
                    && let Some(pad) = pads.get(&shape.object_id)
                    && (hits_custom.contains(&shape.object_id)
                        || eda_engine::geometry::separation(shape.shape, pointer) == 0.)
                {
                    let owner = state
                        .pcb
                        .components
                        .iter()
                        .find(|c| c.id == pad.component_id);
                    let designator = owner.map_or("?", |c| c.designator.as_str());
                    let link = owner
                        .filter(|b| b.connections.discrete)
                        .and_then(|b| {
                            let f = state
                                .footprints
                                .footprints
                                .iter()
                                .find(|f| f.id == b.footprint_id)?;
                            Some(format!(
                                " · Jumper {}",
                                eda_engine::connections::jumper(b, f, pad.footprint_pad_id)
                            ))
                        })
                        .unwrap_or_default();
                    hits.push((
                        pad.id,
                        format!(
                            "Pad {designator}-{} · {}{link}",
                            pad.number,
                            net_name(pad.net_id)
                        ),
                    ));
                }
            }
        }
        if filter.vias {
            for via in &state.pcb.vias {
                if state.pcb.board.expand(via.layer_mask) & mask != 0
                    && view.screen(via.position).distance(pos)
                        <= (via.diameter as f32 / NATIVE_PER_MM * view.camera.scale * 0.5).max(5.)
                {
                    hits.push((via.id, format!("Via · {}", net_name(Some(via.net_id)))));
                }
            }
        }
        if filter.tracks {
            for (track, _, _) in track_hits(state, view, pos, top, bottom, self.layer) {
                hits.push((
                    track.id,
                    format!(
                        "Track · {} · {}",
                        net_name(Some(track.net_id)),
                        self.layer_title(track.layer)
                    ),
                ));
            }
        }
        hits.extend(self.component_hits(state, view, pos).into_iter().map(|c| {
            (
                c.id,
                format!(
                    "{} · {}",
                    if c.connections.discrete {
                        "Jumper"
                    } else {
                        "Component"
                    },
                    c.designator
                ),
            )
        }));
        if filter.tracks {
            for g in state
                .pcb
                .board
                .patterns
                .iter()
                .filter(|g| self.pick_layer(g.layer))
            {
                if let Some(a) = g
                    .lanes
                    .iter()
                    .flat_map(|l| &l.arcs)
                    .find(|a| primitive::hit(a, view, pos))
                {
                    hits.push((a.id, String::new()));
                }
            }
        }
        hits.extend(mechanical::bodies::hits(state, view, pos));
        let mut unique = HashSet::new();
        hits.retain(|r| {
            unique.insert(r.0)
                && self.allows(r.0)
                && !self.protected_route(state, r.0)
                && (self.navigation.primary.double || !board_move::locked(state, r.0))
        });
        let mut grouped = std::collections::HashSet::new();
        hits.retain_mut(|(id, label)| {
            if let Some(g) = state.pcb.pattern(*id) {
                *label = format!(
                    "{:?} · {} · {} routed members",
                    g.profile.shape,
                    net_name(Some(g.lanes[0].net_id)),
                    g.members().count()
                );
                return grouped.insert(g.id);
            }
            true
        });
        hits
    }
    pub(super) fn workspace_dialogs(&mut self, ctx: &egui::Context) {
        self.choose_part(ctx);
        self.rotation_dialog(ctx);
        if self.pcb_ui.grid_dialog {
            let modal = surface::dialog(ctx, "grid_menu").show(ctx, |ui| {
                ui.heading("Snap Grid");
                let choices: &[f32] = if self.pcb_grid_mils {
                    &[1., 5., 10., 20., 25., 50., 100.]
                } else {
                    &[0.025, 0.05, 0.1, 0.25, 0.5, 1., 2.5]
                };
                for &value in choices {
                    let (unit, scale) = if self.pcb_grid_mils {
                        ("mil", MM_PER_MIL)
                    } else {
                        ("mm", 1.)
                    };
                    if ui.button(format!("{value} {unit}")).clicked() {
                        self.grid = value * scale;
                        ui.close();
                    }
                }
            });
            if modal.should_close() {
                self.pcb_ui.grid_dialog = false;
            }
        }
        if let Some((layer, mut net, revision)) = self.pcb_ui.plane.take()
            && self.tab == Tab::Pcb
            && let Some(s) = &self.state
        {
            let mut apply = false;
            let mut cancel = false;
            let dialog = surface::dialog(ctx, "split-plane").show(ctx, |ui| {
                ui.heading("Split Plane");
                ui.label("Changing net may disconnect pads. Check airwires after rebuilding.");
                ui.label(s.pcb.board.title(layer));
                egui::ComboBox::from_label("Connect to Net")
                    .selected_text(fixed::label(s, Some(net)))
                    .show_ui(ui, |ui| {
                        for n in &s.pcb.nets {
                            ui.selectable_value(&mut net, n.id, &n.name);
                        }
                    });
                ui.horizontal(|ui| {
                    apply = ui.button("OK").clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
            if Some(revision) != self.revision {
                self.status = "Board changed · open Split Plane again".into()
            } else if apply {
                let mut stack = s.pcb.board.stack.clone();
                if let Some(row) = stack.iter_mut().find(|r| r.layer == layer)
                    && row.plane != Some(net)
                {
                    row.plane = Some(net);
                    self.execute(Command::SetStack { stack });
                }
            } else if !cancel && !dialog.should_close() {
                self.pcb_ui.plane = Some((layer, net, revision))
            }
        }
        if self.tab == Tab::Pcb && self.pcb_ui.layer_list {
            let mut open = true;
            surface::tool("Choose Routing Layer")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.set_width((ctx.content_rect().width() - 60.).clamp(180., 270.));
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, true])
                        .max_height((ctx.content_rect().height() - 120.).clamp(80., 440.))
                        .show(ui, |ui| {
                            for layer in self.visible_signals() {
                                if ui
                                    .selectable_label(
                                        self.layer == layer,
                                        self.numbered_title(layer),
                                    )
                                    .on_hover_text(self.layer_title(layer))
                                    .clicked()
                                {
                                    self.activate_layer(layer);
                                    self.pcb_ui.layer_list = false;
                                }
                            }
                        });
                });
            self.pcb_ui.layer_list &= open;
        }
        if let Some((pos, items)) = &self.pcb_ui.picker {
            let mut open = true;
            let mut chosen = None;
            let width = (ctx.content_rect().width() - 36.).clamp(190., 426.);
            let pcb = self.tab == Tab::Pcb;
            let mut hover = self.pcb_ui.hover.min(items.len().saturating_sub(1));
            let popup = surface::tool("Select Object")
                .order(egui::Order::Foreground)
                .open(&mut open)
                .title_bar(!pcb)
                .fixed_pos(*pos + Vec2::splat(3.))
                .resizable(false)
                .show(ctx, |ui| {
                    ui.set_width(width);
                    let preview = pcb.then(|| {
                        ui.allocate_exact_size(Vec2::new(width, 90.), egui::Sense::hover())
                            .0
                    });
                    ui.spacing_mut().item_spacing.y = 1.;
                    egui::ScrollArea::vertical()
                        .max_height((ctx.content_rect().height() - 166.).clamp(44., 248.))
                        .show(ui, |ui| {
                            for (index, (id, label)) in items.iter().enumerate() {
                                let row = self.object_list.rows.iter().find(|r| r.id == *id);
                                let text = if pcb {
                                    row.map_or_else(
                                        || format!("{label} · {:.8}", id.to_string()),
                                        |r| {
                                            let layer = if r.layers == 1 {
                                                "Top".into()
                                            } else if r.layers == 2 {
                                                "Bottom".into()
                                            } else if r.layers.count_ones() == 1 {
                                                self.board_layers()
                                                    .into_iter()
                                                    .find(|layer| layer.bit() == r.layers)
                                                    .map_or_else(
                                                        || "Layer".into(),
                                                        |layer| self.layer_title(layer),
                                                    )
                                            } else {
                                                "Multi-Layer".into()
                                            };
                                            format!(
                                                "      {}   {}   ({:.3}, {:.3}) mm   {layer}",
                                                r.kind,
                                                r.name,
                                                r.at.x as f64 * 0.00000254,
                                                r.at.y as f64 * 0.00000254
                                            )
                                        },
                                    )
                                } else {
                                    label.clone()
                                };
                                let response = ui.add_sized(
                                    [width - 12., 21.],
                                    egui::Button::new(text).selected(hover == index).truncate(),
                                );
                                if pcb {
                                    let p = ui.painter();
                                    let c = response.rect.left_center() + Vec2::new(11., 0.);
                                    let color = Color32::from_rgb(232, 195, 109);
                                    match row.map(|r| r.kind) {
                                        Some("Pad" | "Via") => {
                                            p.circle_filled(c, 5., color);
                                            p.circle_filled(c, 2., Color32::BLACK);
                                        }
                                        Some("Track" | "Arc") => {
                                            p.line_segment(
                                                [c + Vec2::new(-4., 4.), c + Vec2::new(4., -4.)],
                                                Stroke::new(2., Color32::LIGHT_BLUE),
                                            );
                                        }
                                        _ => {
                                            p.rect_stroke(
                                                Rect::from_center_size(c, Vec2::new(10., 8.)),
                                                1.,
                                                Stroke::new(1.4, color),
                                                egui::StrokeKind::Inside,
                                            );
                                        }
                                    }
                                }
                                if response.hovered() {
                                    hover = index;
                                }
                                if response.clicked() {
                                    chosen = Some(*id);
                                }
                            }
                        });
                    if let Some(rect) = preview
                        && let Some((id, _)) = items.get(hover)
                    {
                        let mut graphic = rect;
                        graphic.max.y -= 16.;
                        self.selection.preview_object(ui.painter(), graphic, *id);
                        ui.painter().rect_filled(
                            Rect::from_min_max(graphic.left_bottom(), rect.max),
                            0.,
                            Color32::BLACK,
                        );
                        ui.painter().text(
                            rect.left_bottom() + Vec2::new(3., -3.),
                            egui::Align2::LEFT_BOTTOM,
                            format!("ID {id}"),
                            egui::FontId::monospace(11.),
                            Color32::LIGHT_GRAY,
                        );
                    }
                });
            self.pcb_ui.hover = hover;
            if let Some(id) = chosen
                && self.targets_allowed(std::iter::once(id))
            {
                if self.tool == Tool::SelectConnection {
                    self.select_connection(id);
                } else if self.similar.picking {
                    self.similar_reference(id);
                } else if self.allows(id) {
                    if !self.pcb_ui.picker_toggle {
                        self.selection.replace(None);
                    }
                    self.board_pick(Some(id), self.pcb_ui.picker_toggle);
                    self.documents.cross.deliberate = self.tab.is_schematic()
                        && self.selection.contains(id)
                        && self
                            .state
                            .as_ref()
                            .is_some_and(|s| s.schematic.components.iter().any(|c| c.id == id));
                    self.reveal(PanelTab::Properties);
                    self.free.docks.retain_canvas_focus();
                }
            }
            if !open
                || ctx.input(|i| i.pointer.secondary_pressed())
                || chosen.is_some()
                || popup.is_some_and(|w| {
                    ctx.input(|i| {
                        i.pointer.any_pressed()
                            && i.pointer
                                .interact_pos()
                                .is_some_and(|pos| !w.response.rect.contains(pos))
                    })
                })
            {
                self.pcb_ui.picker = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounting_hole_body_uses_courtyard_centerline() {
        use eda_model::stack::native_um;
        let mut fp = eda_engine::library::authoring::blank().footprint;
        fp.pads.clear();
        fp.details.mounting_hole = true;
        let r = native_um(2600);
        fp.details.courtyard = vec![
            Point::new(-r, -r),
            Point::new(r, -r),
            Point::new(r, r),
            Point::new(-r, r),
            Point::new(-r, -r),
        ];
        let body = FootprintBody::from_model(&fp);
        let rect = Rect::from_two_pos(
            Pos2::new(body.min.x as f32, body.min.y as f32),
            Pos2::new(body.max.x as f32, body.max.y as f32),
        );
        assert!(rect.contains(Pos2::new(native_um(2500) as f32, 0.)));
        assert!(!rect.contains(Pos2::new(native_um(2630) as f32, 0.)));
    }

    #[test]
    fn single_layer_cycle_skips_disabled_modes_and_can_return_to_multilayer() {
        let mut workspace = PcbWorkspace {
            enabled_modes: [false, true, true],
            ..Default::default()
        };
        for mode in [LayerMode::Gray, LayerMode::Mono, LayerMode::Normal] {
            workspace.cycle_mode();
            assert!(workspace.mode == mode);
        }
        workspace.enabled_modes = [false; 3];
        workspace.cycle_mode();
        assert!(workspace.mode == LayerMode::Normal);
    }

    #[test]
    fn power_io_crossing_hits_both_tracks_and_respects_each_layer_mask() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj");
        let state = eda_format::project_io::load_project(&manifest).unwrap();
        let view = View {
            pcb_origin: None,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.)),
            camera: Camera {
                center: Vec2::new(42.42, 13.08),
                vertical: -1.,
                scale: 25.,
            },
        };
        for (top, bottom, count) in [
            (true, true, 2),
            (true, false, 1),
            (false, true, 1),
            (false, false, 0),
        ] {
            let hits = track_hits(
                &state,
                &view,
                view.rect.center(),
                top,
                bottom,
                Layer::TopCopper,
            );
            assert_eq!(hits.len(), count);
            for (track, _, _) in hits {
                let net = state
                    .pcb
                    .nets
                    .iter()
                    .find(|n| n.id == track.net_id)
                    .unwrap();
                match track.layer {
                    Layer::TopCopper => assert!(top && net.name == "IO_IN"),
                    Layer::BottomCopper => assert!(bottom && net.name == "GND"),
                    _ => unreachable!(),
                }
            }
        }
    }
}

#[test]
fn selection_priority_cycle_and_popup_on_routed_pad() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    let state = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.select_tab(Tab::Pcb);
    app.activate_layer(Layer::TopCopper);
    app.object_list
        .update(&state, app.revision.unwrap(), app.tab);
    let row = app
        .object_list
        .rows
        .iter()
        .find(|r| r.name == "J1-2")
        .unwrap();
    let pad = row.id;
    let view = View {
        pcb_origin: None,
        rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.)),
        camera: Camera {
            center: Vec2::ZERO,
            scale: 20.,
            vertical: -1.,
        },
    };
    let pos = view.screen(row.at);
    let choices = app.board_choices(&state, &view, pos, false);
    assert_eq!(choices[0].0, pad);
    assert!(choices.len() >= 2);
    for expected in &choices {
        app.choose_object(&state, &view, pos, false, choices.clone());
        assert_eq!(app.selection.single(), Some(expected.0));
    }
    app.choose_object(&state, &view, pos, true, choices.clone());
    assert_eq!(app.selection.single(), Some(pad));
    app.preferences.popup_enabled = true;
    app.choose_object(&state, &view, pos, false, choices);
    assert!(app.pcb_ui.picker.is_some());
    assert_eq!(app.selection.single(), Some(pad));
    app.pcb_ui.filter.pads = false;
    assert!(
        !app.board_choices(&state, &view, pos, false)
            .iter()
            .any(|r| r.0 == pad)
    );
}
