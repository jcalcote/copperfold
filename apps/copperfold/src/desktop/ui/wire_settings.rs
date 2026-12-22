use super::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum GridStyle {
    #[default]
    Lines,
    Dots,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Settings {
    pub automatic_entries: bool,
    pub entry_direction: bool,
    pub bus_defaults: [Option<buses::Draft>; 2],
    pub permanent: bool,
    pub power_default: Option<(String, eda_model::schematic::PowerPort)>,
    pub interface_names: [String; 3],
    pub interface_io: [eda_model::schematic::PortDirection; 2],
    pub port_facing: eda_model::schematic::PortFacing,
    pub snap: bool,
    pub electrical: bool,
    pub radius: u16,
    pub grid_style: GridStyle,
    pub visible_um: u16,
    pub mils: bool,
    pub metric: [u16; 6],
    pub imperial: [u16; 6],
    pub dots: bool,
    pub split: bool,
    pub crossover: bool,
    pub in_place: bool,
    pub mark_manual: bool,
    pub increment: u16,
    pub mode: u8,
    pub multiple: u8,
    pub length_um: u16,
    pub box_display: u8,
    pub ends: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            automatic_entries: false,
            entry_direction: true,
            bus_defaults: Default::default(),
            permanent: false,
            power_default: None,
            interface_names: ["Port1".into(), "Entry1".into(), "Sheet1".into()],
            interface_io: Default::default(),
            port_facing: Default::default(),
            snap: true,
            electrical: true,
            radius: 12,
            grid_style: GridStyle::Lines,
            visible_um: 0,
            mils: false,
            metric: [100, 250, 500, 1000, 1270, 2540],
            imperial: [5, 10, 25, 50, 100, 200],
            dots: true,
            split: false,
            crossover: false,
            in_place: true,
            mark_manual: false,
            increment: 1,
            mode: 0,
            multiple: 2,
            length_um: 1000,
            box_display: 2,
            ends: 2,
        }
    }
}
const MODES: [&str; 3] = ["Grid multiple", "Fixed length", "Segment"];
impl Settings {
    pub fn cycle(&self, grid: f32, back: bool) -> f32 {
        let mut list = if self.mils {
            self.imperial
                .map(|m| f32::from(m.clamp(2, 393)) * MM_PER_MIL)
        } else {
            self.metric.map(|m| f32::from(m.clamp(50, 10000)) / 1000.)
        };
        list.sort_by(f32::total_cmp);
        if back {
            list.reverse()
        }
        list.iter()
            .copied()
            .find(|v| {
                if back {
                    *v < grid - 0.00001
                } else {
                    *v > grid + 0.00001
                }
            })
            .unwrap_or(list[0])
    }
    pub fn grids(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.mils, "Use mils");
        ui.checkbox(&mut self.snap, "Snap Grid");
        ui.checkbox(&mut self.electrical, "Electrical Grid (Shift+E)");
        ui.add(
            egui::DragValue::new(&mut self.radius)
                .range(1..=64)
                .prefix("Electrical radius ")
                .suffix(" px"),
        );
        ui.add(
            egui::DragValue::new(&mut self.visible_um)
                .range(0..=10000)
                .prefix("Visible grid ")
                .suffix(" µm"),
        );
        ui.weak("Zero follows the snap interval");
    }
    pub fn controls(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(
            &mut self.automatic_entries,
            "Place Sheet Entries automatically",
        );
        ui.checkbox(&mut self.entry_direction, "Sheet Entry Direction");
        ui.checkbox(&mut self.dots, "Show automatic junctions");
        ui.checkbox(&mut self.split, "Break wires at automatic junctions");
        ui.checkbox(&mut self.crossover, "Show wire crossovers");
        ui.checkbox(
            &mut self.permanent,
            "Permanent · preserve sheet symbol, entry, port, bus and power defaults",
        );
        ui.checkbox(&mut self.mark_manual, "Mark Manual Parameters");
        ui.checkbox(&mut self.in_place, "Enable in-place editing");
        ui.add(
            egui::DragValue::new(&mut self.increment)
                .range(0..=999)
                .prefix("Primary increment "),
        );
        ui.collapsing("Grids", |ui| {
            ui.horizontal(|ui| {
                ui.label("Visible grid style");
                ui.radio_value(&mut self.grid_style, GridStyle::Lines, "Lines");
                ui.radio_value(&mut self.grid_style, GridStyle::Dots, "Dots");
            });
            self.grids(ui);
            for (name, presets, min, max) in [
                ("Metric (µm)", &mut self.metric, 50, 10000),
                ("Imperial (mil)", &mut self.imperial, 2, 393),
            ] {
                ui.label(name);
                ui.horizontal_wrapped(|ui| {
                    for v in presets {
                        ui.add(egui::DragValue::new(v).range(min..=max));
                    }
                });
            }
            if ui.button("Reset presets").clicked() {
                self.metric = Self::default().metric;
                self.imperial = Self::default().imperial;
            }
        });
        ui.collapsing("Break Wire", |ui| self.cutter(ui));
    }
    pub fn cutter(&mut self, ui: &mut egui::Ui) {
        for (i, name) in MODES.iter().enumerate() {
            ui.radio_value(&mut self.mode, i as u8, *name);
        }
        ui.add(
            egui::DragValue::new(&mut self.multiple)
                .range(2..=10)
                .suffix(" × grid"),
        );
        let unit = if self.mils { 25.4 } else { 1000. };
        let mut n = f32::from(self.length_um) / unit;
        if ui
            .add(
                egui::DragValue::new(&mut n)
                    .speed(0.01)
                    .range(10. / unit..=65535. / unit)
                    .suffix(if self.mils { " mil" } else { " mm" }),
            )
            .changed()
        {
            self.length_um = (n * unit).round() as u16;
        }
        for (title, field) in [
            ("Cutter Box", &mut self.box_display),
            ("Extremities", &mut self.ends),
        ] {
            ui.label(title);
            ui.horizontal(|ui| {
                for (i, name) in ["Never", "Always", "On Wire"].into_iter().enumerate() {
                    ui.radio_value(field, i as u8, name);
                }
            });
        }
    }
}
impl DesktopApp {
    pub(super) fn save_wiring(&mut self, settings: Settings) {
        let mut next = self.preferences.clone();
        if settings == next.wiring {
            return;
        }
        next.wiring = settings;
        match next.save_checked(&self.preferences) {
            Ok(()) => self.preferences = next,
            Err(e) => self.status = e.to_string(),
        }
    }
    pub(super) fn toggle_electrical(&mut self) {
        let mut settings = self.preferences.wiring.clone();
        settings.electrical = !settings.electrical;
        self.save_wiring(settings)
    }
    pub(super) fn snap_step(&self) -> f32 {
        if self.tab.is_schematic() && (!self.preferences.wiring.snap || self.grid_override) {
            0.
        } else {
            self.grid
        }
    }
    pub(super) fn cutter_canvas(
        &mut self,
        response: &egui::Response,
        painter: &egui::Painter,
        state: &ProjectState,
        view: &View,
        pointer: Option<Pos2>,
    ) {
        let ctx = &response.ctx;
        if response.secondary_clicked() {
            self.reset_editor_interaction();
            return;
        }
        let keyboard = !ctx.egui_wants_keyboard_input() && !egui::Popup::is_any_open(ctx);
        let mut settings = self.preferences.wiring.clone();
        if keyboard && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space)) {
            settings.mode = (settings.mode % 3 + 1) % 3;
            self.save_wiring(settings.clone())
        }
        let length = match settings.mode {
            0 => Some(grid_native_step(self.grid) * i64::from(settings.multiple.clamp(2, 10))),
            1 => Some(grid_native_step(
                f32::from(settings.length_um.max(10)) / 1000.,
            )),
            _ => None,
        };
        self.status = format!(
            "Break Wire · {} · Space cycles · click / Enter cuts · Esc exits",
            MODES[settings.mode.min(2) as usize]
        );
        let Some(cursor) = pointer else { return };
        let span = wire_at(state, view, cursor)
            .filter(|id| self.wire_allowed(*id))
            .and_then(|id| vertices::span_at(state, view, cursor, id));
        let center = view.native(cursor, self.snap_step());
        let color = Color32::from_rgb(220, 55, 32);
        let ends = if let Some(span) = span {
            let (a, b) = match eda_engine::wire_edit::preview_gap(state, span, center, length) {
                Ok(ends) => ends,
                Err(e) => {
                    self.status = e.to_string();
                    connection_hint(painter, view.rect, cursor, &self.status);
                    return;
                }
            };
            let ends = [view.screen(a), view.screen(b)];
            painter.line_segment(ends, Stroke::new(4., color));
            if response.clicked()
                || (keyboard
                    && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)))
            {
                self.execute(Command::CutWire {
                    span,
                    center,
                    length,
                });
            }
            ends
        } else {
            let delta = Vec2::X
                * (length.unwrap_or(2 * grid_native_step(self.grid)) as f32 * view.camera.scale
                    / NATIVE_PER_MM
                    / 2.);
            [view.screen(center) - delta, view.screen(center) + delta]
        };
        let visible = |v| v == 1 || v == 2 && span.is_some();
        if span.is_none() && !visible(settings.box_display) {
            for d in [Vec2::X * 5., Vec2::Y * 5.] {
                painter.line_segment(
                    [view.screen(center) - d, view.screen(center) + d],
                    Stroke::new(1., color),
                );
            }
        }
        if visible(settings.box_display) {
            painter.rect_stroke(
                Rect::from_two_pos(ends[0], ends[1]).expand(6.),
                0.,
                Stroke::new(1., color),
                egui::StrokeKind::Outside,
            );
        }
        if visible(settings.ends) {
            for p in ends {
                painter.circle_stroke(p, 4., Stroke::new(1., color));
            }
        }
    }
}

/// Draw bridges only where orthogonal runs cross without electrical contact.
pub(super) fn crossovers(
    p: &egui::Painter,
    s: &ProjectState,
    v: &View,
    wire: [u8; 3],
    paper: [u8; 3],
) {
    let mut vertical = Vec::new();
    let mut horizontal = Vec::new();
    for w in &s.schematic.wires {
        for pair in w.vertices.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a.x == b.x {
                vertical.push((w.sheet_id, a.x, a.y.min(b.y), a.y.max(b.y)))
            } else if a.y == b.y {
                horizontal.push((w, a.y, a.x.min(b.x), a.x.max(b.x)))
            }
        }
    }
    for (w, y, l, r) in horizontal {
        for &(sheet, x, t, b) in &vertical {
            if sheet != w.sheet_id || x < l || x > r || y < t || y > b {
                continue;
            }
            let point = Point::new(x, y);
            let at = v.screen(point);
            if !p.clip_rect().contains(at)
                || !eda_engine::connectivity::ambiguous_crossing(s, sheet, point)
            {
                continue;
            }
            p.circle_filled(at, 4., rgb(paper));
            p.add(egui::Shape::line(
                (0..=12)
                    .map(|i| {
                        let angle = std::f32::consts::PI * i as f32 / 12.;
                        at + Vec2::new(angle.cos(), -angle.sin()) * 4.
                    })
                    .collect(),
                Stroke::new(2., rgb(w.color.unwrap_or(wire))),
            ));
        }
    }
}
