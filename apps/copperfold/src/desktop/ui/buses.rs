use super::*;
use crate::desktop::surface;
use eda_engine::bus::harness_at;
use eda_model::schematic::{Bus, Harness};
pub(super) const INK: Color32 = Color32::from_rgb(24, 105, 154);
pub(super) const FILL: Color32 = Color32::from_rgb(184, 224, 246);

fn choose(ui: &mut egui::Ui, project: Option<&eda_model::Schematic>) -> Option<Harness> {
    let mut chosen = None;
    let mut choices = Vec::<Harness>::new();
    for h in project
        .into_iter()
        .flat_map(|s| &s.labels)
        .filter_map(|l| Harness::read(&l.name))
    {
        if !choices.iter().any(|old| old.matches(&h)) {
            choices.push(h)
        }
    }
    if !choices.is_empty() {
        egui::ComboBox::from_id_salt("project harness")
            .selected_text("Use project harness…")
            .show_ui(ui, |ui| {
                for h in choices {
                    if ui
                        .selectable_label(
                            false,
                            format!("{} · {}", h.caption(), h.members.join(", ")),
                        )
                        .clicked()
                    {
                        chosen = Some(h);
                    }
                }
            });
    }
    chosen
}

pub(super) fn terminal_name(
    ui: &mut egui::Ui,
    project: Option<&eda_model::Schematic>,
    name: &mut String,
) -> bool {
    let mut submit = false;
    if let Some(h) = Harness::fields(name) {
        ui.strong(h.caption());
        ui.label(h.members.join(", "));
        if ui.button("Reset to scalar").clicked() {
            *name = h.link;
        }
    } else {
        submit = ui.text_edit_singleline(name).lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter));
    }
    if let Some(h) = choose(ui, project) {
        *name = h.declaration();
    }
    submit
}

pub(super) fn connector(p: &egui::Painter, at: Pos2, color: Color32) {
    let points =
        [(-9., -7.), (1., -7.), (10., 0.), (1., 7.), (-9., 7.)].map(|(x, y)| at + Vec2::new(x, y));
    p.add(egui::Shape::convex_polygon(
        points.to_vec(),
        FILL,
        Stroke::new(1.5, color),
    ));
    for y in [-4., 0., 4.] {
        p.line_segment(
            [at + Vec2::new(-9., y), at + Vec2::new(-4., y)],
            Stroke::new(1., color),
        );
    }
    p.circle_filled(at, 2., color);
}

const HARNESS: [u8; 3] = [38, 128, 167];
const BLUE: [u8; 3] = [0, 0, 128];

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Draft {
    pub entry: bool,
    #[serde(default)]
    pub(super) harness_entry: bool,
    steps: i64,
    dx: i64,
    dy: i64,
    width: u32,
    color: [u8; 3],
}
impl Draft {
    pub(super) fn end(self, p: Point, grid: f32) -> Point {
        let size = grid_native_step(grid) * self.steps;
        Point::new(p.x + self.dx * size, p.y + self.dy * size)
    }
    pub(super) fn command(self, sheet_id: Id, points: &[Point], split: bool) -> Command {
        Command::SetSchematicBus {
            split,
            sheet_id,
            bus_id: None,
            entry: self.entry,
            width_um: self.width,
            color: Some(self.color),
            vertices: points.iter().copied().map(coordinate).collect(),
        }
    }
    pub(super) fn harness_command(
        self,
        sheet_id: Id,
        points: &[Point],
        harness: eda_engine::bus::Harness,
    ) -> Command {
        Command::PlaceSignalHarness {
            sheet_id,
            vertices: points.iter().copied().map(coordinate).collect(),
            width_um: self.width,
            color: Some(self.color),
            harness,
        }
    }
    pub(super) fn options(
        &mut self,
        ui: &mut egui::Ui,
        harness: Option<&eda_engine::bus::Harness>,
    ) {
        style(
            ui,
            self.entry,
            self.harness_entry || harness.is_some(),
            &mut self.width,
            &mut self.color,
        );
        if self.entry {
            ui.add(
                egui::DragValue::new(&mut self.steps)
                    .range(1..=100)
                    .suffix(" grid steps"),
            );
            ui.label(if self.harness_entry {
                "Click a signal harness · Space rotates · X/Y mirror"
            } else {
                "Click the bus end · Space rotates · X/Y mirror"
            });
        } else if let Some(h) = harness {
            ui.label(h.caption());
            ui.label(h.members.join(", "));
        } else {
            ui.label(
                "Place a Net Label on the bus, e.g. D[0..7]. Label the individual wires D0, D1, …",
            );
        }
    }
}
fn style(
    ui: &mut egui::Ui,
    entry: bool,
    harness: bool,
    width: &mut u32,
    color: &mut [u8; 3],
) -> bool {
    ui.strong(match (entry, harness) {
        (true, true) => "Harness Entry",
        (false, true) => "Signal Harness",
        (true, false) => "Bus Entry",
        _ => "Bus",
    });
    ui.horizontal(|ui| {
        ui.label("Width");
        let changed = ui
            .add(egui::DragValue::new(width).range(10..=5000).suffix(" µm"))
            .changed();
        ui.color_edit_button_srgb(color).changed() || changed
    })
    .inner
}
pub(super) fn lines(s: &ProjectState) -> impl Iterator<Item = &Bus> {
    s.schematic
        .sheets
        .first()
        .into_iter()
        .flat_map(|p| &p.buses)
}
pub(super) fn snap(s: &ProjectState, v: &View, p: Pos2, grid: f32) -> Option<Point> {
    snap_except(s, v, p, grid, None)
}
pub(super) fn snap_except(
    s: &ProjectState,
    v: &View,
    p: Pos2,
    grid: f32,
    exclude: Option<Id>,
) -> Option<Point> {
    lines(s)
        .filter(|b| !b.entry && Some(b.id) != exclude)
        .flat_map(|b| b.vertices.windows(2))
        .filter_map(|w| segment_snap(v, p, grid, w))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, at)| at)
}
impl DesktopApp {
    pub(super) fn harness_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.harness_dialog.take() else {
            return;
        };
        let mut start = None;
        let dialog = surface::dialog(ctx, "signal harness").show(ctx, |ui| {
            surface::title(ui, if draft.connector {"Harness Connector"} else {"Signal Harness"}, surface::Size::Form);
            if let Some(h)=choose(ui,self.documents.full_schematic.as_ref()){
                draft.load(h);
            }
            ui.label("Link name");
            ui.text_edit_singleline(&mut draft.link);
            ui.label("Harness type");
            ui.text_edit_singleline(&mut draft.kind);
            ui.label("Entry names, separated by commas");
            ui.text_edit_singleline(&mut draft.members);
            let h = draft.value();
            ui.label("Wire each entry with its own net label.");
            if !h.valid() {
                ui.label("Use distinct scalar names and a link and type without spaces. Types cannot contain []{}.:");
            }
            if ui
                .add_enabled(h.valid(), egui::Button::new(if draft.edit.is_some(){"Apply"}else if draft.connector {"Place Harness Connector"} else {"Place Signal Harness"}))
                .clicked()
            {
                start = Some(h);
                ui.close();
            }
            if ui.button("Cancel").clicked() {
                ui.close();
            }
        });
        if let Some(h) = start {
            if let Some((label_id, revision)) = draft.edit {
                if self.revision != revision {
                    self.status = "Project changed · reopen Harness Connector Properties".into();
                } else {
                    self.execute(Command::SetNetLabel {
                        label_id,
                        name: Some(h.declaration()),
                        position: None,
                    });
                }
                return;
            }
            self.bar_tool(Tool::Wire);
            self.wire_mode = wiring::Mode::Square;
            self.bus = Some(Draft {
                entry: false,
                harness_entry: false,
                steps: 1,
                dx: 1,
                dy: 1,
                width: 750,
                color: HARNESS,
            });
            self.harness = Some(h);
            self.status = self.wire_status();
        } else if !dialog.should_close() {
            self.harness_dialog = Some(draft);
        }
    }
    pub(super) fn bus_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Harness", |ui| {
            if ui.button("Harness Connector…").clicked() {
                self.harness_dialog = Some(HarnessDraft {
                    connector: true,
                    ..Default::default()
                });
                ui.close();
            }
            if ui.button("Signal Harness…").clicked() {
                self.harness_dialog = Some(HarnessDraft::default());
                ui.close();
            }
            if ui.button("Harness Entry").clicked() {
                self.bar_tool(Tool::Wire);
                self.bus = Some(Draft {
                    entry: true,
                    harness_entry: true,
                    steps: (2.54 / self.grid).round().clamp(1., 100.) as i64,
                    dx: 1,
                    dy: 1,
                    width: 200,
                    color: HARNESS,
                });
                self.status = self.wire_status();
                ui.close();
            }
        });
        for (entry, title) in [(false, "Bus"), (true, "Bus Entry")] {
            if ui.button(title).clicked() {
                self.bar_tool(Tool::Wire);
                let mut d =
                    self.preferences.wiring.bus_defaults[usize::from(entry)].unwrap_or(Draft {
                        entry,
                        harness_entry: false,
                        width: if entry { 200 } else { 500 },
                        color: BLUE,
                        steps: (2.54 / self.grid).round().clamp(1., 100.) as i64,
                        dx: 1,
                        dy: 1,
                    });
                d.entry = entry;
                d.steps = d.steps.clamp(1, 100);
                d.dx = if d.dx < 0 { -1 } else { 1 };
                d.dy = if d.dy < 0 { -1 } else { 1 };
                self.bus = Some(d);
                self.status = self.wire_status();
                ui.close();
            }
        }
    }
    pub(super) fn remember_bus(&mut self) {
        if let Some(d) = self.bus
            && self.harness.is_none()
            && !d.harness_entry
            && !self.preferences.wiring.permanent
        {
            let mut settings = self.preferences.wiring.clone();
            settings.bus_defaults[usize::from(d.entry)] = Some(d);
            self.save_wiring(settings);
        }
    }
    pub(super) fn edit_harness(&mut self, id: Id, h: Harness) {
        let mut draft = HarnessDraft {
            edit: Some((id, self.revision)),
            connector: true,
            ..Default::default()
        };
        draft.load(h);
        self.harness_dialog = Some(draft);
    }
    fn declaration_properties(&mut self, ui: &mut egui::Ui, id: Id, h: Harness) {
        ui.strong("Harness Connector");
        ui.label(format!("Link   {}", h.link));
        ui.label(format!("Type   {}", h.kind));
        ui.label(h.members.join(", "));
        if !h.valid() {
            ui.colored_label(Color32::LIGHT_RED, "Invalid declaration");
        }
        if ui.button("Edit Harness Connector…").clicked() {
            self.edit_harness(id, h);
        }
    }
    pub(super) fn bus_properties(&mut self, ui: &mut egui::Ui, s: &ProjectState) -> bool {
        if let Some(l) = s
            .schematic
            .labels
            .iter()
            .find(|l| Some(l.id) == self.selection.single())
            && let Some(h) = Harness::fields(&l.name)
            && eda_engine::bus::label(s, l)
        {
            self.declaration_properties(ui, l.id, h);
            return true;
        }
        let Some(b) = lines(s).find(|b| Some(b.id) == self.selection.single()) else {
            return false;
        };
        let mut width = b.width_um;
        let harness = harness_at(&s.schematic, b.sheet_id, b.vertices[0]);
        let initial = b
            .color
            .unwrap_or(if harness.is_some() { HARNESS } else { BLUE });
        let mut color = initial;
        if style(ui, b.entry, harness.is_some(), &mut width, &mut color) {
            self.execute(Command::SetSchematicBus {
                split: false,
                sheet_id: b.sheet_id,
                bus_id: Some(b.id),
                entry: b.entry,
                width_um: width,
                color: if color == initial {
                    b.color
                } else {
                    Some(color)
                },
                vertices: b.vertices.iter().copied().map(coordinate).collect(),
            });
        }
        let w = eda_engine::bus::as_wire(b);
        let edge = self.selection.segments.iter().find(|sp| sp.wire == b.id);
        let (a, z) = edge.map_or((b.vertices[0], *b.vertices.last().unwrap()), |sp| {
            (sp.a, sp.b)
        });
        if let Some(sp) = edge {
            ui.label(format!("Segment {}", sp.edge + 1));
        }
        for (name, q) in [("Start", a), ("End", z)] {
            ui.label(format!(
                "{name}  {}, {} mm",
                selection::width_mm(q.x),
                selection::width_mm(q.y)
            ));
        }
        if b.entry {
            let mut size = (a.x - z.x).abs() as f64 * 0.00000254;
            if ui
                .add(
                    egui::DragValue::new(&mut size)
                        .prefix("Size ")
                        .suffix(" mm")
                        .speed(0.01)
                        .range(0.00000254..=1000.),
                )
                .changed()
            {
                let n = (size / 0.00000254).round() as i64;
                let end = Point::new(
                    a.x + (z.x - a.x).signum() * n,
                    a.y + (z.y - a.y).signum() * n,
                );
                self.execute(vertices::replace(
                    Some(b),
                    b.id,
                    vec![coordinate(a), coordinate(end)],
                ));
            }
        }
        if ui.button("Edit Vertices…").clicked() {
            self.wire_vertices = Some((&w).into());
        }
        if let Some((id, h)) = harness {
            self.declaration_properties(ui, id, h);
        }
        for l in &s.schematic.labels {
            if !b.entry
                && l.sheet_id == b.sheet_id
                && eda_engine::bus::hit(b, l.position)
                && let Some(r) = eda_engine::bus::parse(&l.name)
                && r.harness.is_none()
            {
                ui.label(format!(
                    "{} · {} signals",
                    l.name,
                    1 + r.first.abs_diff(r.last)
                ));
            }
        }
        ui.weak("Drag to move · Ctrl toggles connectivity preservation");
        true
    }
    pub(super) fn entry_keys(&mut self, ui: &egui::Ui) -> bool {
        let Some(d) = self.bus.as_mut().filter(|d| d.entry) else {
            return false;
        };
        ui.input(|i| {
            if i.key_pressed(egui::Key::Space) {
                (d.dx, d.dy) = if i.modifiers.shift {
                    (-d.dy, d.dx)
                } else {
                    (d.dy, -d.dx)
                };
            } else if i.key_pressed(egui::Key::X) {
                d.dx = -d.dx
            } else if i.key_pressed(egui::Key::Y) {
                d.dy = -d.dy
            } else {
                return false;
            }
            true
        })
    }
}
pub(super) fn paint(
    p: &egui::Painter,
    s: &ProjectState,
    v: &View,
    selection: &Selection,
    tint: impl Fn(Id) -> Option<[u8; 3]>,
    dots: bool,
) {
    let mut trunks = vec![];
    for b in lines(s) {
        let selected = selection.contains(b.id);
        let harness = harness_at(&s.schematic, b.sheet_id, b.vertices[0]).is_some();
        let c = if selected {
            Color32::from_rgb(203, 92, 0)
        } else {
            rgb(tint(b.id)
                .or(b.color)
                .unwrap_or(if harness { HARNESS } else { BLUE }))
        };
        let width =
            (b.width_um as f32 * v.camera.scale / 1000.).max(if b.entry { 1.5 } else { 3. });
        p.add(egui::Shape::line(
            b.vertices.iter().map(|q| v.screen(*q)).collect(),
            Stroke::new(width, c),
        ));
        if harness {
            if b.entry {
                p.circle_filled(v.screen(b.vertices[0]), 3.5, c);
                p.circle_filled(v.screen(b.vertices[1]), 2.5, c);
            } else {
                for pair in b.vertices.windows(2) {
                    let [a, z] = [v.screen(pair[0]), v.screen(pair[1])];
                    if a.distance(z) > 26. {
                        let dir = (z - a).normalized();
                        let d = (dir + dir.rot90()) * (width * 0.5 + 2.);
                        let mid = a.lerp(z, 0.5);
                        p.line_segment([mid - d, mid + d], Stroke::new(1.8, c));
                    }
                }
            }
        }
        if selected {
            for q in &b.vertices {
                p.circle_filled(v.screen(*q), 3.5, c);
            }
        }
        if !b.entry {
            trunks.push(eda_model::Wire {
                width_um: None,
                id: b.id,
                sheet_id: b.sheet_id,
                vertices: b.vertices.clone(),
                color: b.color,
            });
        }
    }
    if !dots {
        return;
    }
    for (_, q) in eda_engine::connectivity::wire_junctions(&trunks) {
        p.circle_filled(
            v.screen(q),
            4.5,
            rgb(lines(s)
                .find(|b| !b.entry && eda_engine::bus::hit(b, q))
                .and_then(|b| {
                    tint(b.id)
                        .or(b.color)
                        .or_else(|| harness_at(&s.schematic, b.sheet_id, q).map(|_| HARNESS))
                })
                .unwrap_or(BLUE)),
        );
    }
}

pub(super) struct HarnessDraft {
    connector: bool,
    edit: Option<(Id, Option<ProjectRevision>)>,
    link: String,
    kind: String,
    members: String,
}
impl Default for HarnessDraft {
    fn default() -> Self {
        Self {
            connector: false,
            edit: None,
            link: "SPI1".into(),
            kind: "SPI".into(),
            members: "MOSI, MISO, SCLK, CS".into(),
        }
    }
}
impl HarnessDraft {
    fn load(&mut self, h: Harness) {
        self.link = h.link;
        self.kind = h.kind;
        self.members = h.members.join(", ");
    }
    fn value(&self) -> eda_engine::bus::Harness {
        eda_engine::bus::Harness {
            link: self.link.trim().into(),
            kind: self.kind.trim().into(),
            members: self
                .members
                .split(',')
                .map(|m| m.trim().to_owned())
                .collect(),
        }
    }
}

/// Keep the inline connector caption beside the body. At page fit the
/// minimum trunk width and the body still occupy several screen pixels.
pub(super) fn caption_origin(
    state: &ProjectState,
    view: &View,
    placed: &[Rect],
    at: Pos2,
    size: Vec2,
    gap: f32,
) -> Pos2 {
    let clearance = gap.max(10.) + 3.;
    let mut best = (usize::MAX, at);
    for dy in [
        -size.y * 0.5,
        -size.y - gap - 3.,
        gap + 3.,
        -size.y - clearance,
        clearance,
    ] {
        for dx in [clearance, -size.x - clearance] {
            let origin = at + Vec2::new(dx, dy);
            let rect = Rect::from_min_size(origin, size);
            let mut cost = label_ink_penalty(rect.expand(2.), state, view, placed);
            for b in lines(state) {
                let margin = (b.width_um as f32 * view.camera.scale / 2000.).max(1.5) + 2.;
                if b.vertices.windows(2).any(|w| {
                    let a = view.screen(w[0]);
                    let z = view.screen(w[1]);
                    rect.expand(margin).intersects(Rect::from_two_pos(a, z))
                        && (a == z || rect.expand(margin).intersects_ray(a, (z - a).normalized()))
                }) {
                    cost += 8;
                }
            }
            if cost == 0 {
                return origin;
            }
            if cost < best.0 {
                best = (cost, origin);
            }
        }
    }
    best.1
}

#[test]
fn harness_caption_clears_elbow_and_scalar_lead() {
    use eda_model::stack::native_um as u;
    let mut state = eda_engine::fixture::empty_project("Harness");
    let page = &mut state.schematic.sheets[0];
    let point = |x, y| Point::new(u(x), u(y));
    let corner = point(125000, 78000);
    let tap = point(125000, 81000);
    let endpoint = point(150000, 78000);
    let bottom = point(125000, 98000);
    page.buses.push(Bus {
        id: Id::new_v4(),
        sheet_id: page.id,
        entry: false,
        color: None,
        width_um: 500,
        vertices: vec![endpoint, corner, bottom],
    });
    state.schematic.wires.push(eda_model::Wire {
        id: Id::new_v4(),
        sheet_id: page.id,
        width_um: None,
        color: None,
        vertices: vec![point(95000, 80000), point(123000, 80000)],
    });
    for scale in [3., 10.] {
        let view = View {
            pcb_origin: None,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(850., 640.)),
            camera: Camera {
                vertical: 1.,
                center: Vec2::new(125., 81.),
                scale,
            },
        };
        let size = Vec2::new(8., 2.3) * scale;
        let gap = (0.25 * scale).max(1.5);
        let origin = caption_origin(&state, &view, &[], view.screen(tap), size, gap);
        let caption = Rect::from_min_size(origin, size);
        assert_eq!(label_ink_penalty(caption.expand(2.), &state, &view, &[]), 0);
        for end in [endpoint, bottom] {
            assert!(
                !caption.intersects(
                    Rect::from_two_pos(view.screen(corner), view.screen(end)).expand(gap)
                )
            );
        }
    }
}
