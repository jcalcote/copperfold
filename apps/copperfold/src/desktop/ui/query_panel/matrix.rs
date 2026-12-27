use super::*;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Matrix {
    cells: BTreeSet<(&'static str, usize)>,
    layers: BTreeSet<String>,
}

pub(super) fn layers(s: &ProjectState, active: eda_model::Layer) -> Vec<(String, String)> {
    let b = &s.pcb.board;
    let mut rows = vec![
        (
            format!("Active · {}", b.title(active)),
            format!("LayerId = '{}'", active.bit()),
        ),
        ("Multi-Layer".into(), "Layer = 'Multi-Layer'".into()),
    ];
    for l in b.layers() {
        rows.push((
            b.title(l),
            format!("ExistsOnLayer({})", filter::quoted(&b.title(l))),
        ));
    }
    rows
}
const BOARD: &[(&str, &[usize])] = &[
    ("Track", &[0, 2]),
    ("Arc", &[0, 2]),
    ("Via", &[0, 2]),
    ("Pad", &[0, 1, 2]),
    ("Fill", &[0, 2]),
    ("Region", &[0, 2]),
    ("String", &[2]),
    ("Component", &[2]),
    ("Polygon", &[2]),
    ("Mounting Hole", &[2]),
    ("Teardrop", &[0, 2]),
    ("Keepout", &[2]),
    ("Cutout", &[2]),
    ("Slot", &[2]),
    ("Mask", &[2]),
    ("Paste", &[2]),
    ("Dimension", &[2]),
];
const LIBRARY: &[&str] = &[
    "Pad",
    "Hole",
    "String",
    "Line",
    "Window",
    "Keepout",
    "Mask",
    "Paste",
    "Overlay",
    "Copper",
    "Drawing",
    "Assembly",
    "Courtyard",
];

impl Matrix {
    pub(super) fn controls(
        &mut self,
        ui: &mut egui::Ui,
        lib: bool,
        layers: Vec<(String, String)>,
    ) -> Option<String> {
        let mut changed = false;
        let rows = if lib {
            LIBRARY.iter().map(|k| (*k, &[2][..])).collect::<Vec<_>>()
        } else {
            BOARD.to_vec()
        };
        ui.horizontal(|ui| {
            ui.strong("Objects");
            if ui.small_button("All").clicked() {
                self.cells = rows
                    .iter()
                    .flat_map(|(k, cols)| cols.iter().map(|&c| (*k, c)))
                    .collect();
                changed = true
            }
            if ui.small_button("None").clicked() {
                self.cells.clear();
                changed = true
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("objects")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .max_height(112.)
            .show(ui, |ui| {
                egui::Grid::new("matrix")
                    .min_col_width(16.)
                    .spacing([4., 1.])
                    .show(ui, |ui| {
                        ui.weak("Type");
                        for (i, c) in ["Net", "Comp", "Free"].iter().enumerate() {
                            if !lib || i == 2 {
                                ui.weak(*c);
                            }
                        }
                        ui.end_row();
                        for (k, cols) in rows {
                            if ui
                                .selectable_label(
                                    cols.iter().all(|c| self.cells.contains(&(k, *c))),
                                    k,
                                )
                                .clicked()
                            {
                                let remove = cols.iter().all(|c| self.cells.contains(&(k, *c)));
                                for &c in cols {
                                    if remove {
                                        self.cells.remove(&(k, c));
                                    } else {
                                        self.cells.insert((k, c));
                                    }
                                }
                                changed = true
                            }
                            for i in if lib { 2..3 } else { 0..3 } {
                                if cols.contains(&i) {
                                    let mut on = self.cells.contains(&(k, i));
                                    if ui.checkbox(&mut on, "").changed() {
                                        if on {
                                            self.cells.insert((k, i));
                                        } else {
                                            self.cells.remove(&(k, i));
                                        }
                                        changed = true
                                    }
                                } else {
                                    ui.weak("–");
                                }
                            }
                            ui.end_row()
                        }
                    });
            });
        ui.horizontal(|ui| {
            ui.strong("Layers");
            if ui.small_button("All").clicked() {
                self.layers = layers.iter().map(|(_, e)| e.clone()).collect();
                changed = true
            }
            if ui.small_button("None").clicked() {
                self.layers.clear();
                changed = true
            }
        });
        self.layers.retain(|e| layers.iter().any(|(_, x)| x == e));
        egui::ScrollArea::vertical()
            .id_salt("layers")
            .max_height(90.)
            .show(ui, |ui| {
                for (name, expr) in layers {
                    let mut on = self.layers.contains(&expr);
                    if ui.checkbox(&mut on, name).changed() {
                        if on {
                            self.layers.insert(expr);
                        } else {
                            self.layers.remove(&expr);
                        }
                        changed = true
                    }
                }
            });
        changed.then(|| self.expression(lib))
    }
    fn expression(&self, lib: bool) -> String {
        let mut parts = vec![];
        for i in 0..3 {
            let kinds = self
                .cells
                .iter()
                .filter(|(_, n)| *n == i)
                .map(|(kind, _)| format!("ObjectKind = '{}'", kind))
                .collect::<Vec<_>>();
            if !kinds.is_empty() {
                let names = kinds.join(" Or ");
                parts.push(if lib {
                    names
                } else {
                    format!(
                        "(({names}) And {})",
                        ["InAnyNet", "InAnyComponent", "Not InAnyComponent"][i]
                    )
                })
            }
        }
        let mut draft = vec![];
        if !parts.is_empty() {
            draft.push(format!("({})", parts.join(" Or ")))
        }
        if !self.layers.is_empty() {
            draft.push(format!(
                "({})",
                self.layers.iter().cloned().collect::<Vec<_>>().join(" Or ")
            ))
        }
        draft.join(" And ")
    }
}

#[test]
fn board_shortcuts_keep_net_and_component_independent() {
    let mut matrix = Matrix::default();
    let mut pad = filter::Row::new("Pad", None);
    pad.text("Owner", "J3");
    pad.text("Net", "GND");
    pad.text("Layer", "Multi-Layer");
    pad.spans.push("Bottom Layer".into());
    let matches = |m: &Matrix| {
        Query::parse(&m.expression(false), true)
            .unwrap()
            .matches(&pad, false)
    };
    matrix.cells.insert(("Pad", 0));
    assert!(matches(&matrix));
    matrix.cells = BTreeSet::from([("Pad", 1)]);
    assert!(matches(&matrix));
    matrix.cells = BTreeSet::from([("Pad", 2)]);
    assert!(!matches(&matrix));
    matrix.cells.insert(("Pad", 1));
    matrix.layers.insert("ExistsOnLayer('Inner')".into());
    assert!(!matches(&matrix));
    matrix.layers.insert("ExistsOnLayer('Bottom Layer')".into());
    assert!(matches(&matrix));
}
