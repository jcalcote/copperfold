//! Inline footprint wizard for generic components.
use eda_engine::generic::{self, ArrayMount, ArrayOrder, PadArray};
use eda_model::PadShape;
use eframe::egui;
use egui::{DragValue, Ui};

fn mm(ui: &mut Ui, label: &str, n: &mut u32) {
    ui.label(label);
    let mut v = f64::from(*n) / 1000.;
    if ui
        .add(
            DragValue::new(&mut v)
                .speed(0.01)
                .range(0.0..=500.)
                .fixed_decimals(3),
        )
        .changed()
    {
        *n = (v * 1000.).round() as u32;
    }
}
fn offset(ui: &mut Ui, label: &str, n: &mut i32) {
    ui.label(label);
    let mut v = f64::from(*n) / 1000.;
    if ui
        .add(
            DragValue::new(&mut v)
                .speed(0.05)
                .range(-500.0..=500.)
                .fixed_decimals(3),
        )
        .changed()
    {
        *n = (v * 1000.).round() as i32;
    }
}
fn choices<T: Copy + PartialEq>(ui: &mut Ui, key: &str, value: &mut T, options: &[(T, &str)]) {
    let current = options
        .iter()
        .find(|(k, _)| k == value)
        .map_or("Invalid", |v| v.1);
    egui::ComboBox::from_id_salt(key)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for &(v, name) in options {
                ui.selectable_value(value, v, name);
            }
        });
}
pub(super) fn editor(ui: &mut Ui, arrays: &mut Vec<PadArray>, active: &mut usize) {
    use ArrayMount::*;
    use ArrayOrder::*;
    *active = (*active).min(arrays.len() - 1);
    ui.horizontal_wrapped(|ui| {
        ui.strong("Pad arrays · mm");
        for i in 0..arrays.len() {
            ui.selectable_value(active, i, format!("{}", i + 1));
        }
        if ui
            .add_enabled(
                arrays.len() < generic::MAX_ARRAYS,
                egui::Button::new("+ Array"),
            )
            .clicked()
        {
            let mut a = arrays[*active].clone();
            let next = arrays
                .iter()
                .filter(|p| p.mount != NonPlated)
                .map(|p| u32::from(p.rows) * u32::from(p.columns))
                .sum::<u32>()
                + 1;
            a.body = None;
            a.first = next.to_string();
            a.names.clear();
            a.bga = false;
            a.y_um = a.y_um.saturating_sub(
                (a.pitch_y_um.max(a.height_um).saturating_mul(a.rows.into())).min(500000) as i32,
            );
            a.square_first = false;
            *active = arrays.len();
            arrays.push(a);
        }
        if arrays.len() > 1 && ui.button("Remove").clicked() {
            let removed = arrays.remove(*active);
            if *active == 0 {
                arrays[0].body = removed.body;
            }
            *active = (*active).min(arrays.len() - 1);
        }
    });
    let a = &mut arrays[*active];
    ui.push_id(*active, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(a.ring_um == 0, "Grid").clicked() {
                a.ring_um = 0;
            }
            if ui.selectable_label(a.ring_um != 0, "Circular").clicked() && a.ring_um == 0 {
                a.ring_um = 5000;
                a.columns = a.columns.saturating_mul(a.rows);
                a.rows = 1;
                a.numbering = Rows;
                a.bga = false;
                a.stagger_x_um = 0;
                a.stagger_y_um = 0;
            }
            ui.label(if a.ring_um > 0 { "Count" } else { "Columns" });
            ui.add(DragValue::new(&mut a.columns).range(1..=1024));
            if a.ring_um > 0 {
                mm(ui, "Radius", &mut a.ring_um);
                a.ring_um = a.ring_um.max(1);
                return;
            }
            ui.label("Rows");
            ui.add(DragValue::new(&mut a.rows).range(1..=1024));
            mm(ui, "Pitch X", &mut a.pitch_x_um);
            mm(ui, "Y", &mut a.pitch_y_um);
        });
        ui.horizontal_wrapped(|ui| {
            if a.ring_um > 0 {
                offset(ui, "Start °", &mut a.start_mdeg);
                offset(ui, "Step °", &mut a.spacing_mdeg);
                ui.checkbox(&mut a.rotate_items, "Rotate items");
                ui.weak("0 auto · − clockwise");
                return;
            }
            ui.label("Pitch");
            for n in [1270, 2000, 2540, 3500, 3810, 5000, 5080, 7500, 7620] {
                if ui
                    .small_button(format!("{:.2}", f64::from(n) / 1000.))
                    .on_hover_text("Set X and Y pitch only")
                    .clicked()
                {
                    a.pitch_x_um = n;
                    a.pitch_y_um = n;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            let old = a.mount;
            choices(
                ui,
                "mount",
                &mut a.mount,
                &[
                    (ThroughHole, "Plated"),
                    (Smd, "SMD"),
                    (NonPlated, "Non-plated hole"),
                ],
            );
            if old != a.mount {
                if a.mount == NonPlated {
                    a.names.clear();
                    a.bga = false;
                }
                a.drill_um = if a.mount == Smd { 0 } else { 1000 };
                a.slot_um = 0;
            }
            if a.mount != NonPlated {
                choices(
                    ui,
                    "shape",
                    &mut a.shape,
                    &[
                        (PadShape::Circle, "Round"),
                        (PadShape::Rectangle, "Rectangle"),
                        (PadShape::RoundedRectangle, "Rounded"),
                        (PadShape::Obround, "Oval"),
                    ],
                );
                mm(ui, "Width", &mut a.width_um);
                if a.shape == PadShape::Circle {
                    a.height_um = a.width_um;
                } else {
                    mm(ui, "Height", &mut a.height_um);
                }
                if a.shape == PadShape::RoundedRectangle {
                    mm(ui, "Radius (0 auto)", &mut a.radius_um);
                }
            }
        });
        if a.mount != Smd {
            ui.horizontal_wrapped(|ui| {
                mm(ui, "Drill", &mut a.drill_um);
                if a.mount == ThroughHole {
                    mm(ui, "Slot length (0 off)", &mut a.slot_um);
                    if a.slot_um > 0 {
                        ui.checkbox(&mut a.horizontal_slot, "Along X");
                    }
                }
            });
        }
        ui.collapsing("Stagger, omitted sites and pad names", |ui| {
            if a.ring_um == 0 {
                ui.horizontal_wrapped(|ui| {
                    offset(ui, "Alternate rows ΔX", &mut a.stagger_x_um);
                    offset(ui, "Columns ΔY", &mut a.stagger_y_um);
                    if a.mount != NonPlated && ui.checkbox(&mut a.bga, "BGA names").changed() {
                        a.names.clear();
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Omit sites");
                ui.add(
                    egui::TextEdit::singleline(&mut a.omit)
                        .desired_width(95.)
                        .hint_text("1, 6, …")
                        .char_limit(8192),
                );
                ui.weak("1-based, left to right by row");
            });
            if a.mount != NonPlated && !a.bga {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Pad names");
                    ui.add(
                        egui::TextEdit::singleline(&mut a.names)
                            .hint_text("A, K, … or blank for automatic")
                            .char_limit(20480),
                    );
                });
            }
        });
        if a.mount != NonPlated {
            ui.horizontal_wrapped(|ui| {
                if !a.bga && a.names.trim().is_empty() {
                    ui.label("First");
                    ui.add(
                        egui::TextEdit::singleline(&mut a.first)
                            .desired_width(43.)
                            .char_limit(18),
                    );
                    ui.label("Step");
                    ui.add(DragValue::new(&mut a.step).range(1..=65535));
                }
                if a.ring_um == 0 {
                    choices(
                        ui,
                        "order",
                        &mut a.numbering,
                        &[
                            (Rows, "By row"),
                            (Columns, "By column"),
                            (SnakeRows, "Snake rows"),
                            (SnakeColumns, "Snake columns"),
                            (Counterclockwise, "Counterclockwise"),
                        ],
                    );
                }
                ui.checkbox(&mut a.square_first, "Rectangular first pad");
            });
        }
        ui.horizontal_wrapped(|ui| {
            offset(ui, "Center X", &mut a.x_um);
            offset(ui, "Y", &mut a.y_um);
            choices(
                ui,
                "rotation",
                &mut a.rotation,
                &[(0, "0°"), (90, "90°"), (180, "180°"), (270, "270°")],
            );
            ui.checkbox(&mut a.mirror, "Mirror X");
        });
    });

    artwork(ui, &mut arrays[0].body);
}

fn artwork(ui: &mut Ui, body: &mut Option<generic::PackageBody>) {
    use generic::PackageMark;
    let mut enabled = body.is_some();
    ui.horizontal_wrapped(|ui| {
        if ui.checkbox(&mut enabled, "Package body").changed() {
            *body = enabled.then(generic::PackageBody::default);
        }
        if enabled {
            ui.colored_label(egui::Color32::LIGHT_BLUE, "Assembly");
            ui.colored_label(egui::Color32::LIGHT_GREEN, "Courtyard");
            ui.label("Silkscreen");
        }
    });
    let Some(b) = body else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut b.round, "Round");
        mm(
            ui,
            if b.round { "Diameter" } else { "Width" },
            &mut b.width_um,
        );
        if b.round {
            b.height_um = b.width_um;
        } else {
            mm(ui, "Height", &mut b.height_um);
        }
        choices(
            ui,
            "mark",
            &mut b.mark,
            &[
                (PackageMark::None, "No mark"),
                (PackageMark::PinOne, "Pin 1"),
                (PackageMark::Positive, "+ first pad"),
                (PackageMark::Negative, "− first pad"),
            ],
        );
    });
    ui.horizontal_wrapped(|ui| {
        offset(ui, "Body X", &mut b.x_um);
        offset(ui, "Y", &mut b.y_um);
        mm(ui, "Courtyard", &mut b.courtyard_um);
        mm(ui, "Silk gap", &mut b.clearance_um);
    });
}
