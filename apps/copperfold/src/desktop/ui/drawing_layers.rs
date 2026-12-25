use super::*;
use eda_engine::drawings::{fresh, occupied};
use eda_model::{
    drawings::DrawingLayer,
    footprint_view::{Mechanical, PAIR, SINGLE},
};

#[derive(Default)]
pub(super) struct Panel {
    pub active: Option<Id>,
    collapsed: [bool; 2],
    hidden: [Vec<(Id, bool)>; 2],
    edit: Option<(Option<Id>, Mechanical)>,
    remove: Option<(Id, usize)>,
    error: String,
    board: Option<Id>,
    focus: Option<Id>,
}
enum Action {
    New(bool),
    Edit(Id),
    Delete(Id),
    Apply(Box<Command>),
}

fn apply(command: Command) -> Action {
    Action::Apply(Box::new(command))
}
fn menu(ui: &mut egui::Ui, id: Option<Id>, action: &mut Option<Action>) {
    for (pair, name) in [
        (true, "Add Component Layer Pair"),
        (false, "Add Mechanical Layer"),
    ] {
        if ui.button(name).clicked() {
            *action = Some(Action::New(pair));
            ui.close()
        }
    }
    if let Some(id) = id {
        ui.separator();
        if ui.button("Edit Layer").clicked() {
            *action = Some(Action::Edit(id));
            ui.close()
        }
        if ui.button("Delete Layer").clicked() {
            *action = Some(Action::Delete(id));
            ui.close()
        }
    }
}
fn group(
    panel: &mut Panel,
    ui: &mut egui::Ui,
    s: &ProjectState,
    pair: bool,
    action: &mut Option<Action>,
) {
    let group = usize::from(!pair);
    let layers = || {
        s.pcb
            .board
            .drawings
            .layers
            .iter()
            .filter(|m| m.bottom_id.is_some() == pair)
    };
    let name = if pair {
        "Component Layer Pairs"
    } else {
        "Mechanical Layers"
    };
    ui.push_id(name, |ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        ui.horizontal(|ui| {
            let closed = &mut panel.collapsed[group];
            let all = layers()
                .flat_map(DrawingLayer::sides)
                .map(|(id, l)| (id, l.style.visible))
                .collect::<Vec<_>>();
            let visible = all.iter().any(|(_, v)| *v);
            let mut on = visible;
            footprint_layers::eye(ui, &mut on);
            if on != visible && !all.is_empty() {
                let saved = &mut panel.hidden[group];
                if visible {
                    saved.clone_from(&all)
                }
                let layers = all
                    .into_iter()
                    .map(|(id, _)| {
                        (
                            id,
                            on && saved.iter().find(|(i, _)| *i == id).is_none_or(|(_, v)| *v),
                        )
                    })
                    .collect();
                *action = Some(apply(Command::DrawingVisibility { layers }));
            }
            let (rect, arrow) = ui.allocate_exact_size(egui::vec2(12., 20.), egui::Sense::click());
            let offsets = if *closed {
                [(-2., -4.), (3., 0.), (-2., 4.)]
            } else {
                [(-4., -2.), (4., -2.), (0., 3.)]
            };
            let vertices = offsets
                .into_iter()
                .map(|(x, y)| rect.center() + egui::vec2(x, y))
                .collect();
            ui.painter().add(egui::Shape::convex_polygon(
                vertices,
                ui.visuals().strong_text_color(),
                egui::Stroke::NONE,
            ));
            let r = ui.add(
                egui::Button::new(egui::RichText::new(name).strong())
                    .frame(false)
                    .truncate(),
            );
            if r.clicked() || arrow.clicked() {
                *closed = !*closed
            }
            r.context_menu(|ui| menu(ui, None, action));
        });
        if panel.collapsed[group] {
            return;
        }
        if pair && layers().next().is_some() {
            ui.horizontal(|ui| {
                let width = ui.available_width();
                for (label, w) in [
                    ("Top", 72.),
                    ("Layer", (width - 152.).max(32.)),
                    ("Bottom", 74.),
                ] {
                    ui.add_sized(
                        [w, 17.],
                        egui::Label::new(egui::RichText::new(label).small().strong()).truncate(),
                    );
                }
            });
        }
        for m in layers() {
            ui.push_id(m.id, |ui| {
                let mut def = m.definition.clone();
                let label = if let Some(bottom) = &def.bottom
                    && bottom.name != def.first.name
                {
                    format!("{} / {}", def.first.name, bottom.name)
                } else {
                    def.first.name.clone()
                };
                let row = ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.x = 18.;
                    footprint_layers::style(ui, &mut def.first.style);
                    let num = |ui: &mut egui::Ui, n: u16| {
                        ui.add_sized(
                            [23., 20.],
                            egui::Label::new(egui::RichText::new(format!("M{n}")).small())
                                .truncate(),
                        )
                    };
                    if pair {
                        num(ui, def.first.number);
                    }
                    let w = (ui.available_width() - if pair { 77. } else { 28. }).max(32.);
                    let id = m.id;
                    let r = ui
                        .add_sized(
                            [w, 20.],
                            egui::Button::selectable(
                                panel.active.is_some_and(|i| m.contains(i)),
                                &label,
                            )
                            .truncate(),
                        )
                        .on_hover_text(format!("{label} · {}", def.role));
                    if panel.focus == Some(id) {
                        panel.focus = None;
                        r.request_focus();
                        r.scroll_to_me(None);
                    }
                    if r.clicked() {
                        r.request_focus();
                    }
                    if r.double_clicked() {
                        *action = Some(Action::Edit(id));
                    } else if r.clicked() {
                        panel.active = Some(id);
                    }
                    if r.has_focus() {
                        ui.memory_mut(|mem| {
                            mem.set_focus_lock_filter(
                                r.id,
                                egui::EventFilter {
                                    horizontal_arrows: true,
                                    vertical_arrows: true,
                                    ..Default::default()
                                },
                            )
                        });
                        let key = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
                        let up = key(egui::Key::ArrowUp);
                        if up || key(egui::Key::ArrowDown) {
                            let rows = [true, false]
                                .into_iter()
                                .flat_map(|pair| {
                                    s.pcb
                                        .board
                                        .drawings
                                        .layers
                                        .iter()
                                        .filter(move |m| m.bottom_id.is_some() == pair)
                                })
                                .filter(|m| !panel.collapsed[usize::from(m.bottom_id.is_none())])
                                .map(|m| m.id)
                                .collect::<Vec<_>>();
                            if let Some(i) = rows.iter().position(|key| *key == id) {
                                let index = if up {
                                    i.saturating_sub(1)
                                } else {
                                    (i + 1).min(rows.len() - 1)
                                };
                                panel.focus = Some(rows[index]);
                                panel.active = panel.focus;
                                ui.ctx().request_repaint();
                            }
                        }
                        if key(egui::Key::ArrowLeft) {
                            panel.active = Some(id);
                        }
                        if key(egui::Key::ArrowRight) {
                            panel.active = m.bottom_id.or(Some(id));
                        }
                        if key(egui::Key::Space) {
                            let show = !(def.first.style.visible
                                || def.bottom.as_ref().is_some_and(|b| b.style.visible));
                            def.first.style.visible = show;
                            if let Some(l) = &mut def.bottom {
                                l.style.visible = show;
                            }
                        }
                    }
                    if let Some(l) = &mut def.bottom {
                        footprint_layers::style(ui, &mut l.style);
                        num(ui, l.number);
                    } else {
                        num(ui, def.first.number);
                    }
                    r
                });
                row.inner.context_menu(|ui| menu(ui, Some(m.id), action));
                if def != m.definition {
                    *action = Some(apply(Command::DrawingLayer {
                        id: Some(m.id),
                        value: Some(def),
                        confirm: false,
                    }))
                }
            });
        }
    });
}

impl DesktopApp {
    pub(super) fn mechanical_layers(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.state.clone() else { return };
        let d = &s.pcb.board.drawings;
        let p = &mut self.drawing_layers;
        if p.board != Some(s.pcb.id) {
            *p = Panel {
                board: Some(s.pcb.id),
                ..Default::default()
            };
        }
        let mut action = None;
        ui.separator();
        ui.horizontal(|ui| {
            ui.add(
                egui::Label::new(egui::RichText::new("Layers").strong())
                    .sense(egui::Sense::click()),
            )
            .context_menu(|ui| menu(ui, None, &mut action));
            ui.menu_button("Add…", |ui| menu(ui, None, &mut action));
        });
        for pair in [true, false] {
            group(p, ui, &s, pair, &mut action);
        }
        if !p.error.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, &p.error);
        }
        if let Some((id, v)) = &mut p.edit {
            let pair = v.bottom.is_some();
            let mut save = false;
            let ctx = ui.ctx();
            let modal = surface::dialog(ctx, "mechanical drawing layer").show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 40.).clamp(210., 330.));
                ui.heading(if pair {
                    "Component Layer Pair"
                } else {
                    "Mechanical Layer"
                });
                ui.separator();
                let old = v.clone();
                let linked = id
                    .is_some_and(|id| d.layers.iter().any(|m| m.id == id && !m.sources.is_empty()));
                ui.add_enabled_ui(!linked, |ui| {
                    egui::ComboBox::from_label("Layer Type")
                        .selected_text(&v.role)
                        .show_ui(ui, |ui| {
                            for role in if pair { PAIR } else { SINGLE } {
                                ui.selectable_value(&mut v.role, role.to_string(), *role);
                            }
                        });
                });
                for (i, l) in std::iter::once(&mut v.first)
                    .chain(&mut v.bottom)
                    .enumerate()
                {
                    if v.role != old.role
                        && v.role != "Unassigned"
                        && (l.name.starts_with("Mechanical ") || l.name == old.role)
                    {
                        l.name.clone_from(&v.role)
                    }
                    ui.horizontal(|ui| {
                        ui.label(if !pair {
                            "Name"
                        } else if i == 0 {
                            "Top"
                        } else {
                            "Bottom"
                        });
                        ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(140.));
                        ui.add(egui::DragValue::new(&mut l.number).prefix("#"));
                    });
                }
                let mut next = d.clone();
                if let Some(m) = next.layers.iter_mut().find(|m| Some(m.id) == *id) {
                    m.definition = v.clone()
                } else {
                    let mut m = fresh(d, pair);
                    m.definition = v.clone();
                    next.layers.push(m)
                }
                let result = next.validate();
                if let Err(e) = &result {
                    ui.colored_label(ui.visuals().warn_fg_color, e);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    save = ui
                        .add_enabled(result.is_ok(), egui::Button::new("OK"))
                        .clicked();
                    if ui.button("Cancel").clicked() {
                        ui.close()
                    }
                });
            });
            if save {
                action = Some(apply(Command::DrawingLayer {
                    id: *id,
                    value: Some(v.clone()),
                    confirm: false,
                }))
            }
            if save || modal.should_close() {
                p.edit = None;
            }
        }
        if let Some((id, count)) = p.remove {
            let ctx = ui.ctx();
            let modal = surface::dialog(ctx, "delete drawing layer").show(ctx, |ui| {
                ui.heading("Delete Layer");
                ui.label(format!("Delete this layer and {count} drawing objects?"));
                ui.horizontal(|ui| {
                    if ui.button("Delete").clicked() {
                        action = Some(apply(Command::DrawingLayer {
                            id: Some(id),
                            value: None,
                            confirm: true,
                        }));
                        ui.close()
                    }
                    if ui.button("Cancel").clicked() {
                        ui.close()
                    }
                });
            });
            if modal.should_close() {
                p.remove = None;
            }
        }
        if let Some(a) = action {
            p.error.clear();
            match a {
                Action::New(pair) => p.edit = Some((None, fresh(d, pair).definition)),
                Action::Edit(id) => {
                    if let Some(m) = d.layers.iter().find(|m| m.id == id) {
                        p.edit = Some((Some(id), m.definition.clone()))
                    }
                }
                Action::Delete(id) => {
                    if let Some(m) = d.layers.iter().find(|m| m.id == id) {
                        match occupied(&s, m) {
                            Ok(0) => self.execute(Command::DrawingLayer {
                                id: Some(id),
                                value: None,
                                confirm: false,
                            }),
                            Ok(n) => p.remove = Some((id, n)),
                            Err(e) => p.error = e,
                        }
                    }
                }
                Action::Apply(cmd) => self.execute(*cmd),
            }
        }
    }
    pub(super) fn drawing_tabs(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.state.clone() else { return };
        let d = &s.pcb.board.drawings;
        if self
            .drawing_layers
            .active
            .is_some_and(|id| d.get(id).is_none_or(|l| !l.style.visible))
        {
            self.drawing_layers.active = None;
        }
        for m in &d.layers {
            for (id, l) in m.sides() {
                if let Some(color) = footprint_layers::paint(l.style) {
                    let label = format!("{} {}", l.number, m.label(id));
                    let r = ui.selectable_label(
                        self.drawing_layers.active == Some(id),
                        egui::RichText::new(label).color(color),
                    );
                    if r.clicked() {
                        self.artwork = None;
                        self.drawing_layers.active = Some(id);
                        self.primitive.drawing(id);
                    }
                    if r.double_clicked() {
                        self.reveal(PanelTab::View);
                        self.pcb_ui.view_options = false;
                    }
                }
            }
        }
    }
}
