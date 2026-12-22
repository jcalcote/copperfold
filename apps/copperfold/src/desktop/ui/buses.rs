use super::*;
use crate::desktop::surface;
use eda_model::schematic::Bus;
const BLUE: [u8; 3] = [0, 0, 128];

#[derive(Clone, Copy)]
pub(super) struct Draft {
    pub entry: bool,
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
    pub(super) fn command(self, sheet_id: Id, points: &[Point]) -> Command {
        Command::SetSchematicBus {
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
        style(ui, self.entry, &mut self.width, &mut self.color);
        if self.entry {
            ui.add(
                egui::DragValue::new(&mut self.steps)
                    .range(1..=100)
                    .suffix(" grid steps"),
            );
            ui.label("Click the bus end · Space rotates · X/Y mirror");
        } else if let Some(h) = harness {
            ui.label(h.declaration());
        } else {
            ui.label(
                "Place a Net Label on the bus, e.g. D[0..7]. Label the individual wires D0, D1, …",
            );
        }
    }
}
fn style(ui: &mut egui::Ui, entry: bool, width: &mut u32, color: &mut [u8; 3]) -> bool {
    ui.strong(if entry { "Bus Entry" } else { "Bus" });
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
    lines(s)
        .filter(|b| !b.entry)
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
            surface::title(ui, "Signal Harness", surface::Size::Form);
            ui.label("Link name");
            ui.text_edit_singleline(&mut draft.link);
            ui.label("Harness type");
            ui.text_edit_singleline(&mut draft.kind);
            ui.label("Entry names, separated by commas");
            ui.text_edit_singleline(&mut draft.members);
            let h = draft.value();
            ui.label("Wire each entry with its own net label.");
            if !h.valid() {
                ui.label("Use distinct names with no spaces or commas inside a name.");
            }
            if ui
                .add_enabled(h.valid(), egui::Button::new("Place Signal Harness"))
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
            self.bar_tool(Tool::Wire);
            self.wire_mode = wiring::Mode::Square;
            self.bus = Some(Draft {
                entry: false,
                steps: 1,
                dx: 1,
                dy: 1,
                width: 750,
                color: [38, 128, 167],
            });
            self.harness = Some(h);
            self.status = self.wire_status();
        } else if !dialog.should_close() {
            self.harness_dialog = Some(draft);
        }
    }
    pub(super) fn bus_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Harness", |ui| {
            if ui.button("Signal Harness…").clicked() {
                self.harness_dialog = Some(HarnessDraft::default());
                ui.close();
            }
            if ui.button("Harness Entry").clicked() {
                self.bar_tool(Tool::Wire);
                self.bus = Some(Draft {
                    entry: true,
                    steps: (2.54 / self.grid).round().clamp(1., 100.) as i64,
                    dx: 1,
                    dy: 1,
                    width: 200,
                    color: [38, 128, 167],
                });
                self.status = self.wire_status();
                ui.close();
            }
        });
        for (entry, title) in [(false, "Bus"), (true, "Bus Entry")] {
            if ui.button(title).clicked() {
                self.bar_tool(Tool::Wire);
                if self.wire_mode == wiring::Mode::Auto {
                    self.wire_mode = wiring::Mode::Square
                }
                self.bus = Some(Draft {
                    entry,
                    width: if entry { 200 } else { 500 },
                    color: BLUE,
                    steps: (2.54 / self.grid).round().clamp(1., 100.) as i64,
                    dx: 1,
                    dy: 1,
                });
                self.status = self.wire_status();
                ui.close();
            }
        }
    }
    pub(super) fn bus_properties(&mut self, ui: &mut egui::Ui, s: &ProjectState) -> bool {
        let Some(b) = lines(s).find(|b| Some(b.id) == self.selection.single()) else {
            return false;
        };
        let mut width = b.width_um;
        let mut color = b.color.unwrap_or(BLUE);
        if style(ui, b.entry, &mut width, &mut color) {
            self.execute(Command::SetSchematicBus {
                sheet_id: b.sheet_id,
                bus_id: Some(b.id),
                entry: b.entry,
                width_um: width,
                color: Some(color),
                vertices: b.vertices.iter().copied().map(coordinate).collect(),
            });
        }
        for l in &s.schematic.labels {
            if !b.entry
                && eda_engine::bus::hit(b, l.position)
                && let Some(r) = eda_engine::bus::parse(&l.name)
            {
                if let Some(h) = r.harness {
                    ui.strong(format!("{} · {}", h.link, h.kind));
                    ui.label(h.members.join(", "));
                    ui.label("To connect another sheet use this port and sheet entry name");
                    ui.horizontal(|ui| {
                        ui.monospace(h.declaration());
                        if ui.button("Copy").clicked() {
                            ui.ctx().copy_text(h.declaration());
                        }
                    });
                    continue;
                }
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
pub(super) fn paint(p: &egui::Painter, s: &ProjectState, v: &View, selection: &Selection) {
    let mut trunks = vec![];
    for b in lines(s) {
        let selected = selection.contains(b.id);
        let c = if selected {
            Color32::from_rgb(203, 92, 0)
        } else {
            rgb(b.color.unwrap_or(BLUE))
        };
        let width =
            (b.width_um as f32 * v.camera.scale / 1000.).max(if b.entry { 1.5 } else { 3. });
        p.add(egui::Shape::line(
            b.vertices.iter().map(|q| v.screen(*q)).collect(),
            Stroke::new(width, c),
        ));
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
    for (_, q) in eda_engine::connectivity::wire_junctions(&trunks) {
        p.circle_filled(v.screen(q), 4.5, rgb(BLUE));
    }
}

pub(super) struct HarnessDraft {
    link: String,
    kind: String,
    members: String,
}
impl Default for HarnessDraft {
    fn default() -> Self {
        Self {
            link: "SPI1".into(),
            kind: "SPI".into(),
            members: "MOSI, MISO, SCLK, CS".into(),
        }
    }
}
impl HarnessDraft {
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
