use super::*;
use std::collections::BTreeMap;

struct Button<'a> {
    label: String,
    items: Vec<&'a Item>,
    width: f32,
    grouped: bool,
}
fn buttons<'a>(
    items: Vec<&'a Item>,
    width: f32,
    opt: Options,
    measure: impl Fn(&str) -> f32,
) -> Vec<Button<'a>> {
    let build = |grouped, groups: Vec<(String, Vec<&'a Item>)>| {
        let mut buttons: Vec<_> = groups
            .into_iter()
            .map(|(label, items)| Button {
                grouped,
                width: (measure(&label) + if grouped { 30. } else { 60. }).min(width),
                label,
                items,
            })
            .collect();
        let largest = buttons.iter().map(|b| b.width).fold(0., f32::max);
        if opt.equal {
            for b in &mut buttons {
                b.width = largest
            }
        }
        buttons
    };
    let single = build(
        false,
        items.iter().map(|&i| (i.label.clone(), vec![i])).collect(),
    );
    if !opt.group || single.iter().map(|b| b.width).sum::<f32>() <= width {
        return single;
    }
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for i in items {
        let group = if opt.project {
            i.project.as_str()
        } else {
            i.kind
        };
        groups.entry(group).or_default().push(i);
    }
    build(
        true,
        groups
            .into_iter()
            .enumerate()
            .map(|(index, (label, mut group))| {
                group.sort_by_key(|i| (i.kind, i.name.to_lowercase()));
                (
                    format!(
                        "{}  {} ({}){}",
                        index + 1,
                        label,
                        group.len(),
                        if group.iter().any(|i| i.label.contains('*')) {
                            " *"
                        } else {
                            ""
                        }
                    ),
                    group,
                )
            })
            .collect(),
    )
}
pub(super) fn dropdown() -> egui::Atom<'static> {
    egui::Atom::paint(vec2(9., 5.), |ui, args| {
        let r = args.rect;
        ui.painter().add(egui::Shape::convex_polygon(
            vec![r.left_top(), r.right_top(), r.center_bottom()],
            args.fallback_text_color,
            Stroke::NONE,
        ));
    })
}

fn glyph(painter: &egui::Painter, center: Pos2, kind: &str, color: Color32) {
    let at = |x, y| center + vec2(x, y);
    let stroke = Stroke::new(1.4, color);
    match kind {
        "Schematic" => {
            // A resistor with leads.
            painter.line(
                vec![
                    at(-8., 0.),
                    at(-5., 0.),
                    at(-3., -4.),
                    at(0., 4.),
                    at(3., -4.),
                    at(5., 0.),
                    at(8., 0.),
                ],
                stroke,
            );
        }
        "PCB" => {
            painter.rect_stroke(
                Rect::from_center_size(center, vec2(15., 15.)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line(
                vec![at(-3., 3.), at(-3., 0.), at(0., -3.), at(3., -3.)],
                stroke,
            );
            painter.circle_filled(at(-3., 3.), 2., color);
            painter.circle_filled(at(3., -3.), 2., color);
        }
        _ => {
            let symbol = match kind {
                "PCB Library" | "Schematic Library" => "L",
                "Constraints" => "C",
                "Output Job" => "J",
                "ActiveBOM" => "B",
                _ => "D",
            };
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                symbol,
                egui::FontId::monospace(13.),
                color,
            );
        }
    }
}
pub(super) struct Bar<'a> {
    pub items: &'a [Item],
    pub opt: Options,
    pub middle: bool,
    pub previews: bool,
    pub paths: bool,
    pub icons: Vec<(ViewKey, egui::Response)>,
    pub action: Option<Action>,
    pub surfaces: Vec<drag::Surface>,
}
impl Bar<'_> {
    fn menu(&mut self, ui: &mut egui::Ui, w: &Windows, i: &Item, id: Id) {
        let v = i.key;
        if matches!(v, Free(_)) {
            if let Some(a) = free::save_menu(ui, i.editable) {
                self.action = Some(Save(v, a))
            }
        } else if ui.button("Save").clicked() {
            self.action = Some(Save(v, free::Action::Save));
            ui.close()
        }
        if ui.button("Save All").clicked() {
            self.action = Some(SaveAll);
            ui.close()
        }
        ui.separator();
        if ui.button(format!("Close {}", i.name)).clicked() {
            self.action = Some(Close(v));
            ui.close()
        }
        if ui.button(format!("Close {} Documents", i.kind)).clicked() {
            self.action = Some(Same(i.kind));
            ui.close()
        }
        if ui.button("Close All Documents").clicked() {
            self.action = Some(All);
            ui.close()
        }
        ui.separator();
        for (label, enabled, a) in [
            ("Split Vertical", w.can_split(v), Divide(v, true)),
            ("Split Horizontal", w.can_split(v), Divide(v, false)),
            ("Tile All", w.peers(id), Tile(id, None)),
            ("Merge All", w.multiple(), Merge),
            ("Open In New Window", true, Detach(v)),
        ] {
            if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                self.action = Some(a);
                ui.close()
            }
        }
    }
    fn label(
        &mut self,
        ui: &mut egui::Ui,
        w: &mut Windows,
        id: Id,
        i: &Item,
        selected: bool,
        size: (f32, bool),
    ) -> Rect {
        let (width, grouped) = size;
        ui.spacing_mut().interact_size.x = 12.;
        ui.spacing_mut().button_padding.x = 3.;
        let v = i.key;
        let (rect, face) =
            ui.allocate_exact_size(vec2((width - 21.).max(20.), 22.), Sense::click_and_drag());
        let icon = Rect::from_min_size(rect.min, vec2(24., rect.height()));
        let visuals = ui.style().interact_selectable(&face, selected);
        ui.painter()
            .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        face.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, &i.label)
        });
        glyph(ui.painter(), icon.center(), i.kind, visuals.text_color());
        let label = egui::WidgetText::from(&i.label).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (rect.width() - 27.).max(1.),
            egui::TextStyle::Button,
        );
        ui.painter().galley(
            icon.right_center() - vec2(0., label.size().y / 2.),
            label,
            visuals.text_color(),
        );
        if face.drag_started_by(egui::PointerButton::Primary) {
            w.drag = Some(drag::Drag::new(v, id));
            if grouped {
                ui.close()
            }
        }
        if w.drag.is_none() {
            let over_icon = face.hover_pos().is_some_and(|p| icon.contains(p));
            if self.previews {
                let mut trigger = face.clone();
                trigger.rect = icon;
                self.icons.push((v, trigger));
            }
            if self.paths && !(over_icon && self.previews) {
                face.clone().on_hover_text(&i.path);
            }
            face.context_menu(|ui| self.menu(ui, w, i, id));
        }
        if face.clicked() {
            self.action = Some(Select(v));
            if grouped {
                ui.close()
            }
        }
        let close = ui
            .add_sized([20., 22.], egui::Button::new("×"))
            .on_hover_text("Close document");
        if close.clicked() || self.middle && face.middle_clicked() {
            self.action = Some(Close(v));
            if grouped {
                ui.close()
            }
        }
        rect.union(close.rect)
    }
    fn group(
        &mut self,
        ui: &mut egui::Ui,
        w: &mut Windows,
        id: Id,
        list: &[&Item],
        selected: ViewKey,
    ) {
        egui::ScrollArea::vertical()
            .max_height(360.)
            .show(ui, |ui| {
                for &i in list {
                    ui.push_id(i.key, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 1.;
                            self.label(ui, w, id, i, i.key == selected, (305., true));
                        })
                    });
                }
            });
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        w: &mut Windows,
        id: Id,
        region: Id,
        views: &[ViewKey],
        selected: ViewKey,
    ) {
        let items: Vec<_> = views
            .iter()
            .filter_map(|v| self.items.iter().find(|i| i.key == *v))
            .collect();
        let zoom = Some(selected) == w.active
            && matches!(selected.local(),Document(t) if t.is_design())
            && ui.available_width() > 215.;
        let width = (ui.available_width() - if zoom { 100. } else { 0. }).max(60.);
        let font = egui::TextStyle::Button.resolve(ui.style());
        let buttons = buttons(items, width, self.opt, |label| {
            ui.painter()
                .layout_no_wrap(label.into(), font.clone(), Color32::WHITE)
                .size()
                .x
        });
        let overflow = buttons.iter().map(|b| b.width).sum::<f32>() > width;
        let wrap = overflow && self.opt.multiline;
        let mut rows = 1;
        let mut x = 0.;
        if wrap {
            for b in &buttons {
                if x > 0. && x + b.width > width - 18. {
                    rows += 1;
                    x = 0.
                }
                x += b.width
            }
        }
        let height = if wrap {
            (rows as f32 * 24.).min((ui.available_height() / 3.).max(24.))
        } else if overflow {
            40.
        } else {
            24.
        };
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        if zoom {
            let mut z = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_size(
                        rect.right_top() - vec2(98., 0.),
                        vec2(98., 24.),
                    ))
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            z.spacing_mut().item_spacing.x = 3.;
            for (label, value, tip) in [
                ("Fit", None, "Fit Document"),
                ("+", Some(1.5), "Zoom In"),
                ("−", Some(1. / 1.5), "Zoom Out"),
            ] {
                if z.button(label).on_hover_text(tip).clicked() {
                    self.action = Some(Zoom(value))
                }
            }
        }
        let mut strip = ui.new_child(
            egui::UiBuilder::new().max_rect(Rect::from_min_size(rect.min, vec2(width, height))),
        );
        strip.set_clip_rect(strip.max_rect().intersect(ui.clip_rect()));
        let key = strip.scope_id().with("reveal");
        let state = (
            selected,
            width as i32,
            buttons
                .iter()
                .map(|b| (b.label.clone(), b.width as i32))
                .collect::<Vec<_>>(),
            wrap,
        );
        let reveal = strip.data_mut(|d| {
            let old = d.get_temp(key);
            d.insert_temp(key, state.clone());
            old != Some(state)
        });
        strip.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        egui::ScrollArea::new([!wrap, wrap])
            .min_scrolled_height(0.)
            .min_scrolled_width(0.)
            .auto_shrink([false, false])
            .show(&mut strip, |ui| {
                let start = ui.cursor().min;
                let mut p = start;
                for b in buttons {
                    let bw = if wrap {
                        b.width.min(width - 18.)
                    } else {
                        b.width
                    };
                    if wrap && p.x > start.x && p.x + bw > start.x + width - 18. {
                        p.x = start.x;
                        p.y += 24.
                    }
                    let rect = Rect::from_min_size(p, vec2(bw, 22.));
                    ui.expand_to_include_rect(rect);
                    let mut row = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt(b.items[0].key)
                            .max_rect(rect)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    row.spacing_mut().item_spacing.x = 1.;
                    let active = b.items.iter().any(|i| i.key == selected);
                    if active && reveal {
                        row.scroll_to_rect(rect, Some(egui::Align::Center))
                    }
                    if !b.grouped {
                        let i = b.items[0];
                        self.label(&mut row, w, id, i, active, (bw, false));
                        w.target(ui, id, region, rect, Some(i.key));
                    } else {
                        let r = row.add_sized(
                            rect.size(),
                            egui::Button::selectable(active, (b.label, dropdown())).truncate(),
                        );
                        egui::Popup::menu(&r).show(|ui| {
                            if self.opt.project {
                                let mut kinds = BTreeMap::<_, Vec<_>>::new();
                                for &i in &b.items {
                                    kinds.entry(i.kind).or_default().push(i)
                                }
                                for (k, list) in kinds {
                                    ui.menu_button(k, |ui| self.group(ui, w, id, &list, selected));
                                }
                            } else {
                                self.group(ui, w, id, &b.items, selected)
                            }
                        });
                    }
                    p.x += bw;
                }
            });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_threshold_and_equal_width_use_region_measurements() {
        let a = super::super::tests::item(Free(Id::new_v4()), "ZZZZZZ");
        let b = super::super::tests::item(Free(Id::new_v4()), "A");
        let mut opt = Options {
            group: true,
            ..Default::default()
        };
        let measure = |s: &str| s.len() as f32 * 10.;
        assert_eq!(buttons(vec![&a, &b], 200., opt, measure).len(), 2);
        opt.equal = true;
        let result = buttons(vec![&a, &b], 200., opt, measure);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].items[0].key, b.key);
        assert_eq!(buttons(vec![&a, &b], 240., opt, measure).len(), 2);
    }
}
