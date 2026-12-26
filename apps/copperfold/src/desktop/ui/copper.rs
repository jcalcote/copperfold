use super::signal_tools::choice;
use super::*;
use crate::desktop::surface;
use Mode::*;
use eda_engine::pours::{self, Action, Status, Summary};
use eda_model::pcb::Zone;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Inspect,
    Stitch,
    Shield,
    Order,
    Combine,
    Subtract,
}
struct Preview {
    state: ProjectState,
    summary: Summary,
    rows: Vec<Status>,
}
#[derive(Default)]
struct Boundary {
    area: Vec<Point>,
    drawing: bool,
}
pub(super) struct Editor {
    revision: Option<eda_model::ProjectRevision>,
    mode: Mode,
    base: Id,
    other: Id,
    signal: Id,
    net: Id,
    pitch: u32,
    grid: u32,
    x: u32,
    y: u32,
    margin: u32,
    locked: bool,
    selected: Vec<Id>,
    use_selected: bool,
    offset: u32,
    paired: bool,
    stagger: bool,
    raise: bool,
    island: Option<usize>,
    boundary: Boundary,
    remove: bool,
    rows: Vec<Status>,
    trial: Option<(Action, Result<Preview, String>)>,
}
fn diagram(
    ui: &mut egui::Ui,
    s: &ProjectState,
    base: Id,
    index: Option<usize>,
    signal: Option<Id>,
    old: usize,
    editor: Option<&mut Boundary>,
) {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 225.), egui::Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4., Color32::from_rgb(17, 26, 36));
    let mut bounds = egui::Rect::NOTHING;
    let point = |q: Point| egui::pos2(q.x as f32, q.y as f32);
    for &q in &s.pcb.board.outline {
        bounds.extend_with(point(q))
    }
    if !bounds.is_positive() {
        return;
    }
    let k = ((rect.width() - 16.) / bounds.width()).min((rect.height() - 16.) / bounds.height());
    let at = |v: Pos2| {
        let d = (v - bounds.center()) * k;
        rect.center() + egui::vec2(d.x, -d.y)
    };
    let screen = |q: Point| at(point(q));
    p.add(egui::Shape::closed_line(
        s.pcb.board.outline.iter().copied().map(screen).collect(),
        Stroke::new(1., Color32::WHITE),
    ));
    let islands = pours::fill(s);
    let bit = islands.iter().find(|i| i.polygon == base).map(|i| i.bit);
    for (j, i) in islands
        .iter()
        .enumerate()
        .filter(|(_, i)| Some(i.bit) == bit)
    {
        let mut mesh = egui::Mesh::default();
        let color = if i.polygon != base {
            Color32::from_rgb(63, 85, 107)
        } else if index == Some(j) {
            Color32::GOLD
        } else {
            Color32::from_rgb(36, 143, 122)
        };
        for &[x, y] in i.contours.iter().flatten() {
            mesh.colored_vertex(at(egui::pos2(x as f32, y as f32)), color)
        }
        mesh.indices.extend(i.triangles.iter().map(|&n| n as u32));
        p.add(egui::Shape::mesh(mesh));
        if index == Some(j) {
            p.circle_stroke(
                at(egui::pos2(
                    i.contours[0][0][0] as f32,
                    i.contours[0][0][1] as f32,
                )),
                6.,
                Stroke::new(1., Color32::GOLD),
            );
        }
    }
    if let Some(n) = signal {
        for t in &s.pcb.tracks {
            p.add(egui::Shape::line(
                t.vertices.iter().copied().map(screen).collect(),
                Stroke::new(
                    1.5,
                    if t.net_id == n {
                        Color32::GOLD
                    } else {
                        Color32::LIGHT_BLUE
                    },
                ),
            ));
        }
    }
    for (j, v) in s.pcb.vias.iter().enumerate() {
        p.circle_filled(
            screen(v.position),
            2.4,
            if j >= old {
                Color32::LIGHT_GREEN
            } else {
                Color32::BLACK
            },
        );
    }
    if let Some(editor) = editor {
        let mut path: Vec<_> = editor.area.iter().copied().map(screen).collect();
        if editor.drawing {
            if ui.input(|i| i.key_pressed(egui::Key::Backspace)) {
                editor.area.pop();
                path.pop();
            }
            if (response.secondary_clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)))
                && path.len() >= 3
            {
                editor.drawing = false
            }
            if let Some(pos) = response.hover_pos() {
                if response.clicked() && editor.area.len() < 512 {
                    let d = (pos - rect.center()) / k;
                    editor.area.push(Point::new(
                        (bounds.center().x + d.x).round() as i64,
                        (bounds.center().y - d.y).round() as i64,
                    ));
                }
                path.push(pos);
            }
        }
        for q in &path {
            p.circle_filled(*q, 3., Color32::GOLD);
        }
        if path.len() > 1 {
            p.add(egui::Shape::closed_line(
                path,
                Stroke::new(1.5, Color32::GOLD),
            ));
        }
    }
}
impl Editor {
    fn controls(&mut self, ui: &mut egui::Ui, s: &ProjectState) -> Option<Action> {
        let mut list: Vec<_> = s
            .pcb
            .board
            .pours
            .polygons
            .iter()
            .filter(|z| matches!(z.zone, Zone::Pour(_)))
            .collect();
        list.sort_by_key(|z| z.pour_order());
        let mut items: Vec<_> = list
            .iter()
            .map(|z| {
                (
                    z.id,
                    format!(
                        "{} · {} · {} {}",
                        z.priority,
                        s.pcb.board.title(z.layer),
                        z.name,
                        if z.shelved { "(shelved)" } else { "" }
                    ),
                )
            })
            .collect();
        let nets: Vec<_> = s.pcb.nets.iter().map(|n| (n.id, n.name.clone())).collect();
        if self.mode == Shield {
            ui.horizontal(|ui| {
                let old = self.signal;
                choice(ui, "Route", &mut self.signal, &nets);
                if old != self.signal {
                    self.paired = paired(s, self.signal);
                    self.use_selected = false;
                }
                choice(ui, "Shield net", &mut self.net, &nets);
                ui.checkbox(&mut self.paired, "Differential pair");
            });
            ui.add_enabled(
                !self.selected.is_empty(),
                egui::Checkbox::new(
                    &mut self.use_selected,
                    format!("Selected Objects ({} tracks)", self.selected.len()),
                ),
            );
            self.base = self
                .rows
                .iter()
                .find(|r| r.net == self.net)
                .map_or(Id::nil(), |r| r.polygon);
        } else {
            if matches!(self.mode, Inspect | Stitch) {
                for r in self.rows.iter().filter(|r| r.plane) {
                    if !items.iter().any(|i| i.0 == r.polygon) {
                        items.push((r.polygon, format!("Plane · {}", r.layer)))
                    }
                }
            }
            let before = self.base;
            ui.horizontal(|ui| {
                choice(ui, "Polygon", &mut self.base, &items);
                if matches!(self.mode, Combine | Subtract) {
                    items.retain(|i| i.0 != self.base);
                    choice(ui, "Other", &mut self.other, &items);
                }
                if self.mode == Order {
                    ui.selectable_value(&mut self.raise, true, "Move up");
                    ui.selectable_value(&mut self.raise, false, "Move down");
                }
            });
            if before != self.base {
                self.island = None;
                self.remove = false;
            }
            if matches!(self.mode, Inspect | Stitch) {
                egui::ScrollArea::vertical()
                    .max_height(108.)
                    .show(ui, |ui| {
                        ui.selectable_value(&mut self.island, None, "All retained islands");
                        for r in self.rows.iter().filter(|r| r.polygon == self.base) {
                            let name = nets
                                .iter()
                                .find(|n| n.0 == r.net)
                                .map_or(if r.net.is_nil() { "No Net" } else { "?" }, |n| {
                                    n.1.as_str()
                                });
                            ui.selectable_value(
                                &mut self.island,
                                Some(r.index),
                                format!(
                                    "#{}   {}   {}   {:.3} mm²   {} contacts   {}",
                                    r.index,
                                    name,
                                    r.layer,
                                    r.area_mm2,
                                    r.contacts,
                                    if r.pad_connected {
                                        "Connected to pad"
                                    } else {
                                        "No path to pad"
                                    }
                                ),
                            );
                        }
                    });
            }
        }
        if matches!(self.mode, Stitch | Shield) {
            ui.horizontal(|ui| {
                ui.label(if self.mode == Shield {
                    "Grid (edge)"
                } else {
                    "Grid (center)"
                });
                ui.add(
                    egui::DragValue::new(if self.mode == Shield {
                        &mut self.pitch
                    } else {
                        &mut self.grid
                    })
                    .range(1..=1000000)
                    .speed(50.)
                    .suffix(" µm"),
                );
                if self.mode == Shield {
                    ui.label("Distance (edge)");
                    ui.add(
                        egui::DragValue::new(&mut self.offset)
                            .range(1..=1000000)
                            .speed(25.)
                            .suffix(" µm"),
                    );
                } else {
                    ui.checkbox(&mut self.stagger, "Stagger alternate rows");
                    if self.boundary.drawing {
                        if ui.button("Back").clicked() {
                            self.boundary.area.pop();
                        }
                        if ui
                            .add_enabled(self.boundary.area.len() >= 3, egui::Button::new("Finish"))
                            .clicked()
                        {
                            self.boundary.drawing = false
                        }
                    } else if ui.button("Constrain Area").clicked() {
                        self.boundary.area.clear();
                        self.boundary.drawing = true;
                    }
                    if (self.boundary.drawing || !self.boundary.area.is_empty())
                        && ui.button("Clear").clicked()
                    {
                        self.boundary.area.clear();
                        self.boundary.drawing = false;
                    }
                }
            });
        }
        if matches!(self.mode, Stitch | Shield) {
            ui.horizontal(|ui| {
                for (name, value) in [
                    ("X", &mut self.x),
                    ("Y", &mut self.y),
                    ("Same-net gap", &mut self.margin),
                ] {
                    if name != "Same-net gap" && self.mode != Stitch {
                        continue;
                    }
                    ui.label(name);
                    ui.add(
                        egui::DragValue::new(value)
                            .range(0..=1000000)
                            .speed(25.)
                            .suffix(" µm"),
                    );
                }
                ui.checkbox(&mut self.locked, "Locked");
            });
            if self.mode == Stitch {
                ui.small("X and Y offsets from the board or constrained area lower left");
            }
        }
        if self.mode == Stitch && self.boundary.drawing {
            ui.label("Click corners on the preview · right-click finishes · Back removes the last corner");
            return None;
        }
        let polygon = self.base;
        let other = self.other;
        Some(match self.mode {
            Inspect => {
                ui.small("Local copper diagnostic · check pad connectivity after repour");
                let index = self.island?;
                ui.checkbox(
                    &mut self.remove,
                    "Remove isolated copper with a layer cutout",
                );
                if !self.remove {
                    return None;
                }
                Action::RemoveIsland { polygon, index }
            }
            Combine | Subtract => {
                ui.small(if self.mode==Combine{"Combine same-net outlines using the first polygon’s settings. The second is consumed."}else{"Subtract the other outline from the first. The second pour is retained."});
                if self.mode == Combine {
                    Action::Combine {
                        base: polygon,
                        other,
                    }
                } else {
                    Action::Subtract {
                        base: polygon,
                        other,
                    }
                }
            }
            Order => Action::Order {
                polygon,
                raise: self.raise,
            },
            Stitch => Action::StitchGrid {
                x_um: self.x,
                y_um: self.y,
                clearance_um: self.margin,
                locked: self.locked,
                polygon,
                island: self.island,
                area: self.boundary.area.clone(),
                pitch_um: self.grid,
                stagger: self.stagger,
            },
            Shield => Action::ShieldEdges {
                selected: if self.use_selected {
                    self.selected.clone()
                } else {
                    vec![]
                },
                clearance_um: self.margin,
                locked: self.locked,
                signal: self.signal,
                net: self.net,
                pitch_um: self.pitch,
                offset_um: self.offset,
                paired: self.paired,
            },
        })
    }
}
fn paired(s: &ProjectState, n: Id) -> bool {
    s.pcb
        .board
        .signals
        .pairs
        .iter()
        .any(|p| p.nets().contains(&n))
}
impl DesktopApp {
    pub(super) fn copper_button(
        &mut self,
        ui: &mut egui::Ui,
        mode: Mode,
        label: &str,
        id: Option<Id>,
    ) {
        if ui.button(label).clicked() {
            ui.close();
            self.open_copper(mode, id)
        }
    }
    pub(super) fn open_copper(&mut self, mode: Mode, id: Option<Id>) {
        let preselected = self.selection.ids.clone();
        self.reset_editor_interaction();
        let Some(s) = &self.state else { return };
        let rows = pours::report(s);
        let mut pair = preselected
            .iter()
            .copied()
            .filter(|id| s.pcb.board.pours.polygons.iter().any(|z| z.id == *id));
        let first = pair.next();
        let second = pair.next();
        let use_pair = matches!(mode, Combine | Subtract)
            && second.is_some()
            && pair.next().is_none()
            && (id == first || id == second);
        let base = if use_pair { first } else { id }
            .or_else(|| {
                rows.iter()
                    .find(|r| s.pcb.nets.iter().any(|n| n.id == r.net && n.name == "GND"))
                    .or(rows.first())
                    .map(|r| r.polygon)
            })
            .unwrap_or_default();
        let net = s
            .pcb
            .nets
            .iter()
            .min_by_key(|n| n.name != "GND")
            .map(|n| n.id)
            .unwrap_or_default();
        let selected: Vec<_> = s
            .pcb
            .tracks
            .iter()
            .filter(|t| preselected.contains(&t.id))
            .map(|t| t.id)
            .collect();
        let signal = s
            .pcb
            .tracks
            .iter()
            .min_by_key(|t| (!selected.contains(&t.id), t.net_id == net))
            .map(|t| t.net_id)
            .unwrap_or_default();
        use eda_engine::checks::{physical, via};
        let rules = physical::settings(s, net, s.pcb.board.mask());
        let diameter_um = via::size(&rules, rules.default_track_width, via::SizeMode::Preferred)
            .map_or(600, |(diameter, _)| {
                (diameter as f64 * 0.00254).round() as u32
            });
        self.copper_edit = Some(Editor {
            mode,
            revision: self.revision,
            base,
            other: if use_pair { second.unwrap() } else { Id::nil() },
            island: None,
            net,
            signal,
            use_selected: !selected.is_empty(),
            selected,
            grid: 6000,
            x: 3000,
            y: 3000,
            margin: 0,
            locked: false,
            pitch: 3500u32.saturating_sub(diameter_um).max(1),
            offset: 1200u32
                .saturating_sub(diameter_um / 2)
                .saturating_sub(
                    s.pcb
                        .tracks
                        .iter()
                        .find(|t| t.net_id == signal)
                        .map_or(0, |t| (t.width as f64 * 0.00254 / 2.).round() as u32),
                )
                .max(1),
            paired: paired(s, signal),
            stagger: true,
            raise: true,
            boundary: Boundary::default(),
            remove: false,
            rows,
            trial: None,
        });
    }
    pub(super) fn copper_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.copper_edit.take() else {
            return;
        };
        if e.revision != self.revision {
            self.status = "Copper preview closed after project change".into();
            return;
        }
        let Some(s) = &self.state else { return };
        let mut commit = None;
        let mut close = false;
        let modal = surface::dialog(ctx, "copper-review").show(ctx, |ui| {
            ui.set_width(665.);
            ui.heading("Polygon Pours and Via Fields");
            ui.horizontal(|ui| {
                for (mode, label) in [
                    (Inspect, "Islands"),
                    (Stitch, "Stitching"),
                    (Shield, "Shielding"),
                    (Order, "Pour Order"),
                    (Combine, "Combine"),
                    (Subtract, "Subtract"),
                ] {
                    if ui.selectable_value(&mut e.mode, mode, label).changed() {
                        e.remove = false;
                        if !matches!(mode, Inspect | Stitch) {
                            e.island = None;
                        }
                    }
                }
            });
            ui.separator();
            let spec = e.controls(ui, s);
            let mut view = s;
            let mut valid = false;
            if let Some(action) = &spec {
                if e.trial.as_ref().is_none_or(|t| t.0 != *action) {
                    let result = pours::preview(s, action)
                        .map(|(state, summary)| Preview {
                            rows: pours::report(&state),
                            state,
                            summary,
                        })
                        .map_err(|err| err.to_string());
                    e.trial = Some((action.clone(), result));
                }
                match &e.trial.as_ref().unwrap().1 {
                    Ok(next) => {
                        view = &next.state;
                        valid = true;
                        let stats = &next.summary;
                        if let Some((_, p)) = stats.clearance_conflicts.first() {
                            ui.colored_label(
                                Color32::YELLOW,
                                format!(
                                    "{} polygon clearance conflicts · first at {:.3}, {:.3} mm",
                                    stats.clearance_conflicts.len(),
                                    p.x as f64 / NATIVE_PER_MM as f64,
                                    p.y as f64 / NATIVE_PER_MM as f64
                                ),
                            );
                        }
                        if e.mode == Order
                            && let Some(z) = view
                                .pcb
                                .board
                                .pours
                                .polygons
                                .iter()
                                .find(|z| z.id == e.base)
                        {
                            ui.label(format!("New priority for {} · {}", z.name, z.priority));
                        }
                        let floating = next.rows.iter().filter(|r| !r.pad_connected).count();
                        if stats.candidates > 0 {
                            ui.label(format!(
                                "{} new vias in green · {} skipped · {} sites",
                                stats.ids.len(),
                                stats.skipped,
                                stats.candidates
                            ));
                        }
                        ui.label(format!(
                            "After repour   {} islands · {} without a path to a pad",
                            next.rows.len(),
                            floating
                        ));
                    }
                    Err(msg) => {
                        ui.colored_label(Color32::YELLOW, msg);
                    }
                }
            }
            diagram(
                ui,
                view,
                e.base,
                if valid { None } else { e.island },
                (e.mode == Shield).then_some(e.signal),
                s.pcb.vias.len(),
                (e.mode == Stitch).then_some(&mut e.boundary),
            );
            ui.horizontal(|ui| {
                if ui.add_enabled(valid, egui::Button::new("Apply")).clicked() {
                    commit = spec;
                }
                close = ui
                    .button(if e.mode == Inspect && !e.remove {
                        "Close"
                    } else {
                        "Cancel"
                    })
                    .clicked();
                ui.small("Selected pour in teal · other pours on this layer in gray");
            });
        });
        if let Some(spec) = commit {
            if self.execute_result(Command::CopperTools { spec }) {
                self.status = "Copper updated · Ctrl+Z to undo".into()
            }
        } else if !close && !modal.should_close() {
            self.copper_edit = Some(e)
        }
    }
}
