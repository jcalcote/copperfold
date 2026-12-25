//! Library modes and placement defaults are independent of ANSI / IEC styling.
use super::*;
use eda_model::Symbol;

pub(super) fn library_view(symbol: &Symbol) -> std::borrow::Cow<'_, Symbol> {
    let d = &symbol.display;
    if d.private_artwork.is_empty() && d.private_text.is_empty() {
        return std::borrow::Cow::Borrowed(symbol);
    }
    let mut view = symbol.clone();
    view.artwork.extend_from_slice(&d.private_artwork);
    view.annotations.extend_from_slice(&d.private_text);
    std::borrow::Cow::Owned(view)
}

pub(super) fn preferred<'a>(symbols: &'a [Symbol], symbol: &'a Symbol) -> &'a Symbol {
    let Some(unit) = symbol.unit else {
        return symbol;
    };
    let style = default_style(symbols, symbol);
    symbols
        .iter()
        .filter(|s| s.unit.is_some_and(|u| u.same_slot(unit)) && !s.pins.is_empty())
        .min_by_key(|s| {
            let m = s.unit.unwrap().style;
            (m != style, m)
        })
        .unwrap_or(symbol)
}
fn default_style(symbols: &[Symbol], symbol: &Symbol) -> u16 {
    symbol
        .unit
        .and_then(|unit| symbols.iter().find(|s| s.id == unit.family))
        .and_then(|s| s.display.placement_style)
        .unwrap_or(1)
}
fn choices<'a>(symbols: &'a [Symbol], symbol: &'a Symbol) -> Vec<&'a Symbol> {
    let Some(unit) = symbol.unit else {
        return vec![symbol];
    };
    let mut modes: Vec<_> = symbols
        .iter()
        .filter(|s| s.unit.is_some_and(|u| u.same_slot(unit)))
        .collect();
    modes.sort_by_key(|s| s.unit.unwrap().style);
    modes
}

pub(super) fn placement(
    ui: &mut egui::Ui,
    symbols: &[Symbol],
    symbol: &Symbol,
    selected: &mut Option<Id>,
) {
    let modes = choices(symbols, symbol);
    let preferred = default_style(symbols, symbol);
    if symbol.unit.is_some() && !modes.iter().any(|s| s.unit.unwrap().style == preferred) {
        ui.weak(format!(
            "Saved mode unavailable for this part · using {}",
            symbol.mode_label()
        ));
    }
    ui.strong("Graphical");
    ui.add_enabled_ui(modes.len() > 1, |ui| {
        egui::ComboBox::from_label("Mode")
            .selected_text(symbol.mode_label())
            .show_ui(ui, |ui| {
                for s in modes {
                    ui.add_enabled_ui(!s.pins.is_empty(), |ui| {
                        ui.selectable_value(selected, Some(s.id), s.mode_label());
                    });
                }
            });
    });
}

impl DesktopApp {
    pub(super) fn placed_modes(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        parts: &[&eda_model::Component],
    ) {
        let all = &state.symbols.symbols;
        let selected: Vec<_> = parts
            .iter()
            .filter_map(|c| all.iter().find(|s| s.id == c.symbol_id))
            .collect();
        let Some(&first) = selected.first() else {
            return;
        };
        let mut modes = choices(all, first);
        modes.retain(|m| {
            selected.iter().all(|s| {
                choices(all, s).iter().any(|q| {
                    q.mode_label() == m.mode_label()
                        && q.unit.map(|u| u.style) == m.unit.map(|u| u.style)
                })
            })
        });
        let mixed = selected
            .iter()
            .any(|s| s.mode_label() != first.mode_label());
        ui.strong("Graphical");
        let enabled = parts
            .iter()
            .all(|c| !c.part_options.locked && self.allows(c.id))
            && self.sch_filter.components;
        ui.add_enabled_ui(
            enabled && (modes.len() > 1 || mixed && !modes.is_empty()),
            |ui| {
                egui::ComboBox::from_label("Mode")
                    .selected_text(if mixed {
                        "Mixed".into()
                    } else {
                        first.mode_label()
                    })
                    .show_ui(ui, |ui| {
                        for s in modes {
                            let Some(unit) = s.unit else { continue };
                            if ui
                                .selectable_label(
                                    !mixed && first.mode_label() == s.mode_label(),
                                    s.mode_label(),
                                )
                                .clicked()
                            {
                                self.execute(Command::SetGraphicalMode {
                                    component_ids: parts.iter().map(|c| c.id).collect(),
                                    style: unit.style,
                                });
                            }
                        }
                    });
            },
        );
    }
}

#[derive(Default)]
pub(super) struct Toolbar {
    visible: bool,
}

impl Toolbar {
    /// Return a different view and/or an explicit request to store the default.
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        symbols: &[Symbol],
        current: &Symbol,
        editable: bool,
    ) -> (Id, bool) {
        let mut next = current.id;
        let mut save = false;
        let modes = choices(symbols, current);
        let index = modes.iter().position(|s| s.id == current.id).unwrap_or(0);
        let prev = modes[(index + modes.len() - 1) % modes.len()].id;
        let following = modes[(index + 1) % modes.len()].id;
        let many = modes.len() > 1;
        if many && ui.is_enabled() && !ui.ctx().text_edit_focused() {
            for (key, id) in [
                (egui::Key::ArrowLeft, prev),
                (egui::Key::ArrowRight, following),
            ] {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, key)) {
                    next = id;
                }
            }
        }
        let list = |ui: &mut egui::Ui, next: &mut Id| {
            for s in modes
                .iter()
                .filter(|s| s.unit.is_none_or(|u| u.style == 1))
                .chain(
                    modes
                        .iter()
                        .filter(|s| s.unit.is_some_and(|u| u.style != 1))
                        .take(20),
                )
            {
                let active = current.id == s.id;
                let response = ui.selectable_label(active, format!("     {}", s.mode_label()));
                if active {
                    let start = response.rect.left_center() + egui::vec2(6., 0.);
                    let color = ui.visuals().selection.stroke.color;
                    ui.painter().add(egui::Shape::line(
                        vec![
                            start,
                            start + egui::vec2(3., 3.),
                            start + egui::vec2(9., -4.),
                        ],
                        egui::Stroke::new(1.8, color),
                    ));
                }
                if response.clicked() {
                    *next = s.id;
                    ui.close();
                }
            }
        };
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("Tools", |ui| {
                ui.menu_button("Mode", |ui| {
                    for (label, id) in [
                        ("Previous    Alt+Left", prev),
                        ("Next    Alt+Right", following),
                    ] {
                        if ui.add_enabled(many, egui::Button::new(label)).clicked() {
                            next = id;
                            ui.close();
                        }
                    }
                    ui.separator();
                    list(ui, &mut next);
                });
            });
            ui.menu_button("View", |ui| {
                ui.menu_button("Toolbars", |ui| {
                    ui.checkbox(&mut self.visible, "Mode");
                });
            });
            ui.label(format!("Mode · {}", current.mode_label()));
        });
        if self.visible {
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(many, |ui| {
                    egui::ComboBox::from_id_salt("mode-toolbar")
                        .selected_text(current.mode_label())
                        .show_ui(ui, |ui| list(ui, &mut next));
                    if ui
                        .button("Previous")
                        .on_hover_text("Previous mode")
                        .clicked()
                    {
                        next = prev;
                    }
                    if ui.button("Next").on_hover_text("Next mode").clicked() {
                        next = following;
                    }
                });
            });
        }
        if let Some(u) = current.unit {
            let style = default_style(symbols, current);
            let label = symbols
                .iter()
                .find(|s| {
                    s.unit
                        .is_some_and(|v| v.family == u.family && v.style == style)
                })
                .map_or_else(|| "Normal".into(), Symbol::mode_label);
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Placement default · {label}"));
                if ui
                    .add_enabled(
                        editable && style != u.style && !current.pins.is_empty(),
                        egui::Button::new("Set as placement default"),
                    )
                    .clicked()
                {
                    save = true;
                }
            });
        }
        (next, save)
    }
}

pub(super) fn preview(ui: &mut egui::Ui, s: &Symbol) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 145.), egui::Sense::hover());
    let p = ui.painter_at(rect);
    let mut min = Point::new(i64::MAX, i64::MAX);
    let mut max = Point::new(i64::MIN, i64::MIN);
    for a in symbol_body_corners(s)
        .into_iter()
        .chain(s.pins.iter().map(|p| p.position))
        .chain(s.annotations.iter().map(|t| t.position))
    {
        min.x = min.x.min(a.x);
        min.y = min.y.min(a.y);
        max.x = max.x.max(a.x);
        max.y = max.y.max(a.y);
    }
    let view = View {
        pcb_origin: None,
        rect,
        camera: Camera::fit(rect, (min, max)),
    };
    p.rect_filled(rect, 2., palette::rgb(Palette::get(&p).paper));
    draw_symbol(
        &p,
        &view,
        s,
        Point::default(),
        (0, false),
        ("", "", None),
        None,
    );
}
