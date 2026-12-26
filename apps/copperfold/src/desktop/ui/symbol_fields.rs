use super::*;
use captions::CaptionField;
use eda_engine::parameters as layout;
use eda_model::schematic::{PartOptions, SymbolField};

pub(super) fn paint(
    p: &egui::Painter,
    at: Pos2,
    scale: f32,
    l: &layout::Label,
    color: Color32,
) -> Rect {
    let color = color.gamma_multiply(f32::from(l.font.alpha.unwrap_or(255)) / 255.);
    let (x, y, w, h) = l.metrics();
    let [x, y, w, h] = [x, y, w, h].map(|v| v as f32 * scale);
    let r = (l.angle as f32).to_radians();
    let rot = egui::emath::Rot2::from_angle(r);
    let origin = at + rot * Vec2::new(x, y);
    let mut text = SheetText::signal(p, &l.text, 1.44 * h, color, true);
    let mut rect = Rect::from_two_pos(origin, origin + rot * Vec2::new(w, h));
    let mut shape = (*text.shape.galley).clone();
    let factor = w / shape.size().x.max(0.001);
    // Transform local glyph meshes before rotation so both vertical and
    // horizontal baselines keep the same physical advance at every zoom.
    for row in &mut shape.rows {
        let row = std::sync::Arc::make_mut(&mut row.row);
        for v in &mut row.visuals.mesh.vertices {
            v.pos.x = v.pos.x * factor
                + if l.font.italic {
                    (h * 1.18 - v.pos.y) * 0.18
                } else {
                    0.
                };
        }
    }
    text.shape.galley = std::sync::Arc::new(shape);
    let top = origin - rot * Vec2::Y * (text.size.y - h) * 0.5;
    text.size = text.shape.galley.size();
    for [a, b] in std::mem::take(&mut text.bars) {
        let line = [a, b].map(|u| {
            origin
                + rot
                    * Vec2::new(
                        u * l.font.width as f32 / l.font.height as f32 * 1.56 / 1.44,
                        -h * 0.2,
                    )
        });
        p.line_segment(line, Stroke::new((h * 0.085).max(0.6), color));
        rect = rect.union(Rect::from_two_pos(line[0], line[1]));
    }
    if l.font.bold {
        let mut extra = text.shape.clone();
        extra.pos = top + rot * Vec2::X * h * 0.06;
        p.add(extra.with_angle(r));
    }
    text.paint(p, top, r);
    rect.expand(h * 0.12)
}

pub(super) fn draw_fields(
    p: &egui::Painter,
    view: &View,
    sym: &eda_model::Symbol,
    position: Point,
    orientation: (u16, bool),
    labels: (&str, &str, Option<&PartOptions>),
    ink: &palette::Ink,
) -> ([bool; 2], Vec<captions::Hit>) {
    let mut styled = [false; 2];
    let mut hits = Vec::new();
    let default = PartOptions::default();
    let o = labels.2.unwrap_or(&default);
    for f in layout::fields(sym, o) {
        let field = layout::role(f);
        let color = match field {
            CaptionField::Designator => {
                styled[0] = true;
                ink.palette.designator
            }
            CaptionField::Value => {
                styled[1] = true;
                ink.palette.value
            }
            _ => ink.palette.value,
        };
        if f.hidden {
            continue;
        }
        let label = layout::field_label(sym, f, o, orientation, labels.0, labels.1);
        if label.text.is_empty() {
            continue;
        }
        let center = Point::new(position.x + label.offset.x, position.y + label.offset.y);
        let rect = paint(
            p,
            view.screen(center),
            view.camera.scale,
            &label,
            ink.color(f.font.color.unwrap_or(color)),
        );
        let (a, b) = f.auto_orientation.unwrap_or(orientation);
        hits.push(captions::Hit {
            id: Id::nil(),
            field,
            center,
            rect,
            angle: eda_engine::commands::caption_rotation(Some(f.rotation), a, b),
            manual: !f.automatic,
        });
    }
    (styled, hits)
}

fn mm(ui: &mut egui::Ui, label: &str, n: &mut i64, min: f64) -> bool {
    metric(ui, label, n, min, false)
}
fn metric(ui: &mut egui::Ui, label: &str, n: &mut i64, min: f64, staged: bool) -> bool {
    let mut v = symbol_library::display(*n, true);
    let changed = ui
        .horizontal_wrapped(|ui| {
            ui.label(label);
            let response = ui.add(
                egui::DragValue::new(&mut v)
                    .update_while_editing(!staged)
                    .speed(0.0254)
                    .range(min..=5000.)
                    .max_decimals(8)
                    .suffix(" mm"),
            );
            if staged {
                // egui reports lost focus for two frames. DragValue skips its
                // pending text on Escape but offers it again the next frame.
                let key = response.id.with("discard-on-blur");
                let discarded = ui.data_mut(|d| d.remove_temp::<bool>(key)).is_some();
                if response.lost_focus() {
                    if net_labels::finish_numeric(ui) == Some(egui::Key::Escape) {
                        ui.data_mut(|d| d.insert_temp(key, true));
                        return false;
                    }
                    if discarded {
                        return false;
                    }
                }
            }
            response.changed()
        })
        .inner;
    if changed {
        *n = symbol_library::native(v, true);
    }
    changed
}
fn font(ui: &mut egui::Ui, f: &mut eda_model::schematic::Lettering, staged: bool) {
    let old = f.height;
    if metric(ui, "Height", &mut f.height, 0.001, staged) && f.width == old {
        f.width = f.height;
    }
    metric(ui, "Width", &mut f.width, 0.001, staged);
    ui.horizontal_wrapped(|ui| {
        ui.toggle_value(&mut f.bold, egui::RichText::new("B").strong())
            .on_hover_text("Bold");
        ui.toggle_value(&mut f.italic, egui::RichText::new("I").italics())
            .on_hover_text("Italic");
        let mut color = f.color.unwrap_or([0, 0, 128]);
        if ui.color_edit_button_srgb(&mut color).changed() {
            f.color = Some(color);
        }
        if ui.small_button("Default color").clicked() {
            f.color = None;
        }
    });
}
fn location(ui: &mut egui::Ui, f: &mut SymbolField, origin: Point, orientation: (u16, bool)) {
    field_location(ui, f, origin, orientation, true)
}
pub(super) fn field_location(
    ui: &mut egui::Ui,
    f: &mut SymbolField,
    origin: Point,
    orientation: (u16, bool),
    allow_auto: bool,
) {
    let (r, m) = orientation;
    let (a, b) = f.auto_orientation.unwrap_or(orientation);
    let delta = eda_engine::geometry::rotate(f.offset, a, b);
    let mut point = Point::new(origin.x + delta.x, origin.y + delta.y);
    let mut angle = eda_engine::commands::caption_rotation(Some(f.rotation), a, b);
    ui.strong("Location");
    let moved = metric(ui, "X", &mut point.x, -5000., !allow_auto)
        | metric(ui, "Y", &mut point.y, -5000., !allow_auto);
    let old = angle;
    ui.horizontal_wrapped(|ui| {
        ui.label("Rotation");
        for i in [0, 90, 180, 270] {
            ui.selectable_value(&mut angle, (360 - i) % 360, format!("{i}°"));
        }
    });
    if moved || old != angle {
        f.automatic = false;
    }
    let toggle = allow_auto && ui.checkbox(&mut f.automatic, "Autoposition").changed();
    if moved || old != angle || toggle {
        f.auto_orientation = f.automatic.then_some(orientation);
        f.offset = layout::inverse(Point::new(point.x - origin.x, point.y - origin.y), r, m);
        f.rotation =
            eda_engine::commands::caption_rotation(Some((360 + angle - r % 360) % 360), 0, m);
    }
}
fn appearance(ui: &mut egui::Ui, f: &mut SymbolField) {
    field_appearance(ui, f, false)
}
pub(super) fn field_appearance(ui: &mut egui::Ui, f: &mut SymbolField, staged: bool) {
    use eda_model::schematic::TextAnchor::*;
    ui.strong("Font");
    font(ui, &mut f.font, staged);
    ui.label("Justification");
    let grid = [Start, Center, End];
    let index = |v| grid.iter().position(|&a| a == v).unwrap() as u8;
    if let Some([x, y]) =
        net_labels::justification_pad(ui, Some([index(f.horizontal), index(f.vertical)]))
    {
        f.horizontal = grid[usize::from(x)];
        f.vertical = grid[usize::from(y)];
    }
}
fn text_edit(ui: &mut egui::Ui, key: &str, text: &mut String) -> bool {
    let id = ui.make_persistent_id(key);
    let mut s = ui
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| text.clone());
    let response = ui.add(egui::TextEdit::singleline(&mut s).desired_width(ui.available_width()));
    if response.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.data_mut(|d| d.remove::<String>(id));
        if !ui.input(|i| i.key_pressed(egui::Key::Escape)) && s != *text {
            if s.trim() != s || s.contains(char::is_control) || s.is_empty() {
                response.request_focus();
                ui.data_mut(|d| d.insert_temp(id, s));
                return false;
            }
            *text = s;
            return true;
        }
    } else if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, s));
    }
    false
}

impl DesktopApp {
    pub(super) fn field_panel(
        &mut self,
        ui: &mut egui::Ui,
        c: &eda_model::Component,
        sym: &eda_model::Symbol,
        source: &SymbolField,
    ) {
        let o = &c.part_options;
        let mut f = source.clone();
        f.value = o.field_values.get(&f.id).unwrap_or(&f.value).clone();
        let before = f.clone();
        let role = layout::role(&f);
        let custom = matches!(role, CaptionField::Parameter(_));
        let mut locked = match role {
            CaptionField::Designator => o.lock_designator,
            CaptionField::Value => o.lock_value,
            _ => f.locked,
        };
        let previous = locked;
        let mut reset = false;
        let mut change = None;
        ui.push_id((c.id, f.id), |ui| {
            ui.add_enabled_ui(!o.locked, |ui| {
                location(ui, &mut f, c.position, (c.rotation, c.mirrored));
                ui.strong("Properties");
                ui.horizontal_wrapped(|ui| {
                    ui.label("Name");
                    component_lock(ui, &mut locked, "parameter name and value");
                    ui.checkbox(&mut f.show_name, "Show Name");
                });
                ui.add_enabled_ui(!locked && custom, |ui| {
                    text_edit(ui, "name", &mut f.name);
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Value");
                    let mut visible = !f.hidden;
                    footprint_layers::visibility_eye(ui, &mut visible, "parameter");
                    f.hidden = !visible;
                });
                ui.add_enabled_ui(!locked, |ui| {
                    if custom {
                        text_edit(ui, "value", &mut f.value);
                    } else {
                        let mut value = if role == CaptionField::Designator {
                            c.designator.clone()
                        } else {
                            c.value.clone()
                        };
                        if text_edit(ui, "value", &mut value) {
                            change = Some(value);
                        }
                    }
                });
                appearance(ui, &mut f);
                if sym.display.fields.iter().any(|v| v.id == f.id) {
                    reset = ui
                        .add_enabled(!locked, egui::Button::new("Reset to library"))
                        .clicked();
                }
            });
        });
        let cmd = if let Some(value) = change {
            Command::SetComponent {
                component_id: c.id,
                designator: (role == CaptionField::Designator).then(|| value.clone()),
                value: (role == CaptionField::Value).then_some(value),
                footprint_id: None,
            }
        } else if previous != locked && !custom {
            let mut options = o.clone();
            layout::primary_visibility(sym, &mut options);
            if role == CaptionField::Designator {
                options.lock_designator = locked;
            } else {
                options.lock_value = locked;
            }
            Command::SetPartOptions {
                component_id: c.id,
                options,
            }
        } else {
            if custom {
                f.locked = locked;
            }
            if !reset && before == f {
                return;
            }
            Command::EditParameter {
                component_id: c.id,
                field: Box::new(f),
                reset,
            }
        };
        let selected = self.selection.captions.clone();
        if self.execute_result(cmd) {
            self.selection.captions = selected;
        }
    }
    pub(super) fn component_parameters(
        &mut self,
        ui: &mut egui::Ui,
        c: &eda_model::Component,
        sym: &eda_model::Symbol,
    ) {
        ui.collapsing("Parameters", |ui| {
            let (show, feedback) = references::parameters(ui, sym, c.id);
            if let Some(message) = feedback {
                self.status = format!("{} · {message}", c.designator);
            }
            if show {
                return;
            }
            for f in layout::fields(sym, &c.part_options) {
                ui.push_id(f.id, |ui| {
                    let title = match f.key.as_str() {
                        "Reference" => "Designator",
                        "Value" => "Comment",
                        _ => &f.name,
                    };
                    ui.collapsing(format!("{title} · Other"), |ui| {
                        self.field_panel(ui, c, sym, f)
                    });
                });
            }
        });
    }
}

pub(super) fn library(ui: &mut egui::Ui, s: &mut eda_model::Symbol, selected: Option<usize>) {
    use eda_model::schematic::PinText;
    pin_functions::library(ui, s, selected);
    if !s.display.fields.is_empty() {
        ui.collapsing("Parameters", |ui| {
            if references::parameters(ui, s, s.id).0 {
                return;
            }
            for f in &mut s.display.fields {
                ui.push_id(f.id, |ui| {
                    ui.collapsing(f.name.clone(), |ui| {
                        ui.checkbox(&mut f.hidden, "Hidden");
                        ui.checkbox(&mut f.show_name, "Show Name");
                        location(ui, f, Point::default(), (0, false));
                        appearance(ui, f);
                    });
                });
            }
        });
    }
    ui.collapsing("Pin Font Settings", |ui| {
        for (i, pin) in s.pins.iter().enumerate() {
            if selected.is_some_and(|n| n != i) {
                continue;
            }
            let old = s.display.pin_text.get(&pin.id);
            let mut style = if let Some(text) = old {
                text.clone()
            } else {
                let Some(v) = pin.lead else { continue };
                PinText {
                    lead_stroke: None,
                    direction: Point::new(v.x.signum(), v.y.signum()),
                    length: v.x.abs() + v.y.abs(),
                    inset: 200_000,
                    name: Default::default(),
                    number: Default::default(),
                }
            };
            let initial = style.clone();
            ui.push_id(pin.id, |ui| {
                ui.collapsing(format!("Pin {} · {}", pin.number, pin.name), |ui| {
                    for (title, label) in
                        [("Designator", &mut style.number), ("Name", &mut style.name)]
                    {
                        ui.push_id(title, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(title);
                                let mut visible = !label.hidden;
                                footprint_layers::visibility_eye(ui, &mut visible, title);
                                label.hidden = !visible;
                            });
                            let mut custom = label.custom_font.is_some();
                            if ui.checkbox(&mut custom, "Custom Settings").changed() {
                                label.custom_font = custom.then(|| label.font.clone());
                            }
                            ui.add_enabled_ui(custom, |ui| {
                                let mut inherited = label.font.clone();
                                font(
                                    ui,
                                    label.custom_font.as_mut().unwrap_or(&mut inherited),
                                    false,
                                );
                            });
                            let mut custom = label.custom_position.is_some();
                            if ui.checkbox(&mut custom, "Custom Position").changed() {
                                label.custom_position = custom.then(Default::default);
                            }
                            ui.add_enabled_ui(custom, |ui| {
                                let mut default = Default::default();
                                let pos = label.custom_position.as_mut().unwrap_or(&mut default);
                                mm(ui, "Margin X", &mut pos.margin, -5000.);
                                mm(ui, "Margin Y", &mut pos.distance, -5000.);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("Orientation");
                                    ui.selectable_value(&mut pos.perpendicular, false, "Parallel");
                                    ui.selectable_value(
                                        &mut pos.perpendicular,
                                        true,
                                        "Perpendicular",
                                    );
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("To");
                                    ui.selectable_value(&mut pos.to_shoulder, false, "Hotspot");
                                    ui.selectable_value(&mut pos.to_shoulder, true, "Body");
                                });
                            });
                            if ui.small_button("Reset").clicked() {
                                label.custom_font = None;
                                label.custom_position = None;
                            }
                        });
                    }
                });
            });
            if style != initial {
                s.display.pin_text.insert(pin.id, style);
            }
        }
    });
}

pub(super) fn draw_preview(p: &egui::Painter, view: &View, s: &eda_model::Symbol) {
    // Only display authored fields here. Legacy automatic captions are
    // placement annotations without a library position.
    let opts = PartOptions {
        hide_designator: true,
        hide_value: true,
        ..Default::default()
    };
    let reference = format!("{}?", s.import.as_ref().map_or("U", |o| &o.prefix));
    draw_symbol(
        p,
        view,
        s,
        Point::default(),
        (0, false),
        (
            &reference,
            eda_engine::library::datasheets::placement_value(s),
            Some(&opts),
        ),
        None,
    );
}

pub(in crate::desktop) fn library_bounds(s: &eda_model::Symbol) -> Vec<Point> {
    let o = PartOptions::default();
    let reference = format!("{}?", s.import.as_ref().map_or("U", |o| &o.prefix));
    let value = eda_engine::library::datasheets::placement_value(s);
    let fields = s
        .display
        .fields
        .iter()
        .filter(|f| !f.hidden)
        .map(|f| layout::field_label(s, f, &o, (0, false), &reference, value));
    let pins = s
        .pins
        .iter()
        .filter(|p| !p.hidden)
        .filter_map(|p| layout::pin_labels(s, p, (0, false)))
        .flatten()
        .map(|(_, l)| l);
    fields
        .chain(pins)
        .filter(|l| !l.text.is_empty())
        .flat_map(|l| l.native_bounds())
        .collect()
}

pub(in crate::desktop) fn library_text(
    p: &egui::Painter,
    s: &eda_model::Symbol,
    scale: f32,
    pos: impl Fn(Point) -> Pos2,
    options: eda_model::symbol_view::Options,
) {
    let palette = Palette::get(p);
    let o = PartOptions::default();
    let reference = format!("{}?", s.import.as_ref().map_or("U", |o| &o.prefix));
    let value = eda_engine::library::datasheets::placement_value(s);
    for f in &s.display.fields {
        if f.hidden
            || f.key == "Reference" && !options.designator
            || f.key == "Value" && !options.comment
        {
            continue;
        }
        let label = layout::field_label(s, f, &o, (0, false), &reference, value);
        if !label.text.is_empty() {
            paint(
                p,
                pos(label.offset),
                scale,
                &label,
                rgb(f.font.color.unwrap_or(if f.key == "Reference" {
                    palette.designator
                } else {
                    palette.value
                })),
            );
        }
    }
    for pin in s.pins.iter().filter(|p| !p.hidden) {
        if let Some(labels) = layout::pin_labels(s, pin, (0, false)) {
            for (name, label) in labels {
                paint(
                    p,
                    pos(label.offset),
                    scale,
                    &label,
                    rgb(label.font.color.unwrap_or(if name {
                        palette.name
                    } else {
                        palette.number
                    })),
                );
            }
        }
    }
}

pub(super) fn placement(
    ui: &mut egui::Ui,
    sym: &eda_model::Symbol,
    o: &mut PartOptions,
    origin: Point,
    orientation: (u16, bool),
) {
    if sym.display.fields.is_empty() {
        return;
    }
    ui.collapsing("Parameters", |ui| {
        for default in &sym.display.fields {
            let mut f = o
                .fields
                .iter()
                .find(|v| v.id == default.id)
                .unwrap_or(default)
                .clone();
            let old = f.clone();
            ui.push_id(f.id, |ui| {
                ui.collapsing(format!("{} · Other", f.name), |ui| {
                    ui.checkbox(&mut f.hidden, "Hidden");
                    ui.checkbox(&mut f.show_name, "Show Name");
                    if !f.locked && matches!(layout::role(&f), CaptionField::Parameter(_)) {
                        ui.text_edit_singleline(&mut f.value);
                    }
                    location(ui, &mut f, origin, orientation);
                    appearance(ui, &mut f);
                    if ui.button("Reset to library").clicked() {
                        f = default.clone();
                    }
                });
            });
            if old != f {
                o.fields.retain(|v| v.id != f.id);
                if f != *default {
                    o.fields.push(f);
                }
                layout::primary_visibility(sym, o);
            }
        }
    });
}

#[test]
fn power_metric_stages_typing_and_consumes_the_terminating_key() {
    for key in [egui::Key::Enter, egui::Key::Escape] {
        let ctx = egui::Context::default();
        let original = symbol_library::native(55., true);
        let mut value = original;
        let mut updates = vec![];
        let mut frame = |events| {
            let mut result = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(172., 230.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    if metric(ui, "Y", &mut value, -5000., true) {
                        updates.push(value);
                    }
                    assert!(!ui.input(|i| i.key_pressed(key)), "key leaked to schematic");
                },
            );
            result.textures_delta.clear();
            result
        };
        let pos = frame(vec![])
            .shapes
            .into_iter()
            .find_map(|s| match s.shape {
                egui::Shape::Text(t) if t.galley.text().contains("55") => {
                    Some(t.pos + t.galley.size() / 2.)
                }
                _ => None,
            })
            .unwrap();
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        frame(vec![]);
        for digit in ["5", "8"] {
            frame(vec![egui::Event::Text(digit.into())]);
        }
        for pressed in [true, false] {
            frame(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        frame(vec![]);
        if key == egui::Key::Enter {
            assert_eq!(updates, [symbol_library::native(58., true)]);
        } else {
            assert!(updates.is_empty());
            assert_eq!(value, original);
        }
    }
}
