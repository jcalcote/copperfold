//! Layer identities and color overrides belong to a print profile. Search,
//! mode and the highlighted row live only for the duration of the dialog.
use super::*;
use pubdoc::Print;

#[derive(Default)]
pub(in crate::desktop::ui) struct Composite {
    pub(super) pages: bool,
    order: bool,
    query: String,
    selected: String,
}

struct Layer {
    key: String,
    label: String,
    group: &'static str,
}
const GROUPS: [&str; 3] = [
    "Signal and Plane Layers",
    "Component Layer Pairs",
    "Mechanical Layers",
];

fn layers(s: &ProjectState) -> Vec<Layer> {
    let mut rows: Vec<_> = s
        .pcb
        .board
        .stackup()
        .into_iter()
        .map(|row| {
            let key = row.layer.gerber();
            let label = format!("{} · {}", row.name, key.replace('_', " "));
            Layer {
                key,
                label,
                group: GROUPS[0],
            }
        })
        .collect();
    for (key, label) in [
        ("top_silkscreen", "Top Overlay · silkscreen"),
        ("bottom_silkscreen", "Bottom Overlay · silkscreen"),
        ("top_mask", "Top Solder Mask"),
        ("bottom_mask", "Bottom Solder Mask"),
        ("top_paste", "Top Paste"),
        ("bottom_paste", "Bottom Paste"),
        ("mechanical_1", "Mechanical 1"),
        ("board_outline", "Board Outline"),
    ] {
        rows.push(Layer {
            key: key.into(),
            label: label.into(),
            group: GROUPS[if key.starts_with("top_") || key.starts_with("bottom_") {
                1
            } else {
                2
            }],
        });
    }
    for m in &s.pcb.board.drawings.layers {
        for (id, l) in m.sides() {
            rows.push(Layer {
                key: eda_engine::drawings::key(id),
                label: format!("{} · Mechanical {}", m.label(id), l.number),
                group: GROUPS[if m.bottom_id.is_some() { 1 } else { 2 }],
            });
        }
    }
    rows
}
fn toggle(p: &mut Print, rows: &[&Layer]) {
    if rows.iter().all(|l| p.layers.contains(&l.key)) {
        p.layers.retain(|key| !rows.iter().any(|l| &l.key == key));
    } else {
        for l in rows {
            if !p.layers.contains(&l.key) {
                p.layers.push(l.key.clone());
            }
        }
    }
}
fn batch(ui: &mut Ui, p: &mut Print, name: &str, rows: &[&Layer]) {
    let count = rows.iter().filter(|l| p.layers.contains(&l.key)).count();
    let mut all = count == rows.len();
    if ui
        .add(
            egui::Checkbox::new(&mut all, format!("{name} ({count}/{})", rows.len()))
                .indeterminate(count != 0 && count != rows.len()),
        )
        .clicked()
    {
        toggle(p, rows);
    }
}
impl Composite {
    fn row(&mut self, ui: &mut Ui, p: &mut Print, l: &Layer) {
        ui.push_id(&l.key, |ui| {
            ui.horizontal(|ui| {
                let mut visible = p.layers.contains(&l.key);
                if !self.order && ui.checkbox(&mut visible, "").changed() {
                    toggle(p, &[l]);
                }
                let mut color = p
                    .layer_colors
                    .get(&l.key)
                    .copied()
                    .unwrap_or_else(|| pubdoc::layer_color(&l.key));
                if ui
                    .color_edit_button_srgb(&mut color)
                    .on_hover_text("Print color")
                    .changed()
                {
                    p.layer_colors.insert(l.key.clone(), color);
                }
                if p.layer_colors.contains_key(&l.key) && ui.small_button("Reset").clicked() {
                    p.layer_colors.remove(&l.key);
                }
                let text = egui::RichText::new(&l.label);
                if ui
                    .add(
                        egui::Button::selectable(
                            self.selected == l.key,
                            if visible { text } else { text.weak() },
                        )
                        .truncate(),
                    )
                    .on_hover_text(&l.label)
                    .clicked()
                {
                    self.selected.clone_from(&l.key);
                }
            })
        });
    }
    pub(in crate::desktop::ui) fn card(
        &mut self,
        ui: &mut Ui,
        s: &ProjectState,
        p: &mut Print,
        number: usize,
    ) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.strong(format!("{number}. Multilayer Composite Print"));
            ui.separator();
            ui.strong("Printout Properties");
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut p.holes, "Show Holes");
                ui.checkbox(&mut p.mirror, "Mirror Layers");
            });
            ui.separator();
            let rows = layers(s);
            let count = rows.iter().filter(|l| p.layers.contains(&l.key)).count();
            ui.strong(format!("Displayed Layers   {count} of {}", rows.len()));
            let stale = p
                .layers
                .iter()
                .chain(p.layer_colors.keys())
                .filter(|k| !rows.iter().any(|l| &l.key == *k))
                .cloned()
                .collect::<std::collections::BTreeSet<_>>();
            for key in stale {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(Color32::LIGHT_RED, format!("Missing {key}"));
                    if ui.button("Remove").clicked() {
                        p.layers.retain(|k| k != &key);
                        p.layer_colors.remove(&key);
                    }
                });
            }
            if p.layers
                .iter()
                .enumerate()
                .any(|(i, key)| p.layers[..i].contains(key))
                && ui.button("Remove duplicate entries").clicked()
            {
                let mut seen = std::collections::HashSet::new();
                p.layers.retain(|k| seen.insert(k.clone()));
            }
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.order, false, "Visibility");
                ui.selectable_value(&mut self.order, true, "Layer Order");
            });
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Search layers")
                        .desired_width(ui.available_width() - 55.),
                );
                if ui.button("Clear").clicked() {
                    self.query.clear();
                }
            });
            let q = self.query.to_lowercase();
            let matches = rows
                .iter()
                .filter(|l| l.label.to_lowercase().contains(&q) || l.key.contains(&q))
                .collect::<Vec<_>>();
            if let Some(front) = p
                .layers
                .last()
                .and_then(|k| rows.iter().find(|l| &l.key == k))
            {
                ui.small(format!("Frontmost · {}", front.label));
            } else if p.layers.is_empty() {
                ui.colored_label(Color32::LIGHT_RED, "Select one or more layers.");
            }
            if self.order {
                ui.small("Back to front · last row prints on top");
                if !q.is_empty() {
                    ui.label("Clear search to reorder.");
                }
                ui.horizontal(|ui| {
                    let pos = p.layers.iter().position(|k| k == &self.selected);
                    for (name, step) in [("Up", -1), ("Down", 1)] {
                        let neighbor = pos
                            .and_then(|i| i.checked_add_signed(step))
                            .filter(|&j| j < p.layers.len() && q.is_empty());
                        if ui
                            .add_enabled(neighbor.is_some(), egui::Button::new(name))
                            .clicked()
                            && let (Some(i), Some(j)) = (pos, neighbor)
                        {
                            p.layers.swap(i, j);
                        }
                    }
                });
                let mut shown = false;
                for key in p.layers.clone() {
                    if let Some(l) = matches.iter().find(|l| l.key == key) {
                        self.row(ui, p, l);
                        shown = true;
                    }
                }
                if !shown {
                    ui.label("No matching enabled layers.");
                }
            } else if matches.is_empty() {
                ui.label("No matching layers. Clear search to see all.");
            } else {
                batch(
                    ui,
                    p,
                    if q.is_empty() {
                        "All Layers"
                    } else {
                        "All Matches"
                    },
                    &matches,
                );
                for group in GROUPS {
                    let subset = matches
                        .iter()
                        .copied()
                        .filter(|l| l.group == group)
                        .collect::<Vec<_>>();
                    if !subset.is_empty() {
                        batch(ui, p, group, &subset);
                        ui.indent(group, |ui| {
                            for l in subset {
                                self.row(ui, p, l);
                            }
                        });
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filtered_groups_append_in_physical_order_and_preserve_other_choices() {
        let mut s = eda_engine::fixture::empty_project("Layers");
        s.pcb.board.stack = eda_model::stack::preset(4);
        s.pcb.board.stack.swap(1, 2);
        let rows = layers(&s);
        let mut p = Print::default();
        let signals = rows
            .iter()
            .filter(|r| r.group == GROUPS[0])
            .collect::<Vec<_>>();
        toggle(&mut p, &signals);
        assert_eq!(
            p.layers,
            [
                "top_copper",
                "top_silkscreen",
                "board_outline",
                "inner_2_copper",
                "inner_1_copper",
                "bottom_copper"
            ]
        );
        let inner = rows
            .iter()
            .filter(|r| r.label.contains("Mid-Layer"))
            .collect::<Vec<_>>();
        toggle(&mut p, &inner);
        assert_eq!(
            p.layers,
            [
                "top_copper",
                "top_silkscreen",
                "board_outline",
                "bottom_copper"
            ]
        );
        toggle(&mut p, &[]);
        toggle(&mut p, &inner);
        assert_eq!(p.layers[4..], ["inner_2_copper", "inner_1_copper"]);
        toggle(&mut p, &signals);
        assert_eq!(p.layers, ["top_silkscreen", "board_outline"]);
    }
}
