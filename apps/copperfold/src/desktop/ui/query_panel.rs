use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

#[derive(Default, Serialize, Deserialize, Clone)]
struct Expressions {
    history: Vec<String>,
    favorites: Vec<String>,
}
#[derive(Default)]
pub(super) struct Editor {
    text: String,
    saved: Expressions,
    loaded: bool,
    result: String,
    zoom: bool,
}
impl Expressions {
    fn read(path: &Path) -> anyhow::Result<[Self; 2]> {
        match fs::read(path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
            Err(e) => Err(e.into()),
        }
    }
    fn store(domain: usize, change: impl FnOnce(&mut Self)) -> anyhow::Result<Self> {
        let path = preferences::Preferences::path()?.with_file_name("filter-expressions.json");
        let dir = path.parent().expect("configuration directory");
        fs::create_dir_all(dir)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.with_extension("lock"))?;
        lock.lock()?;
        let mut all = Self::read(&path)?;
        change(&mut all[domain]);
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(&serde_json::to_vec_pretty(&all)?)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(all[domain].clone())
    }
}
impl DesktopApp {
    pub(super) fn filter_panel(&mut self, ui: &mut egui::Ui) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let pcb = self.tab == Tab::Pcb;
        let domain = usize::from(pcb);
        let editor = &mut self.queries[domain];
        if !editor.loaded {
            match preferences::Preferences::path()
                .and_then(|p| Expressions::read(&p.with_file_name("filter-expressions.json")))
            {
                Ok(all) => editor.saved = all[domain].clone(),
                Err(e) => editor.result = e.to_string(),
            }
            editor.loaded = true;
        }
        let document = if pcb {
            state.pcb.id
        } else {
            state.schematic.id
        };
        ui.label("Query expression");
        ui.add(
            egui::TextEdit::multiline(&mut editor.text)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        ui.menu_button("Query Helper", |ui| {
            let samples: &[(&str, &str)] = if pcb {
                &[
                    ("Ground routing", "IsTrack And InNet('GND')"),
                    ("Top tracks", "IsTrack And OnLayer('Top Layer')"),
                    ("Through-hole pads", "IsThruPin"),
                    (
                        "Small drills",
                        "AsMM(HoleDiameter) > 0 And AsMM(HoleDiameter) < 0.5",
                    ),
                    ("Fabrication points", "IsFabTestpoint"),
                    ("Assembly points", "IsAssyTestpoint"),
                ]
            } else {
                &[
                    ("Parts", "ObjectKind = 'Part'"),
                    ("Connectors", "IsPart And Designator Like 'J*'"),
                    ("Wiring", "IsWire Or IsJunction"),
                    ("Named nets", "ObjectKind = 'Net Label'"),
                ]
            };
            for &(label, expr) in samples {
                if ui.button(label).on_hover_text(expr).clicked() {
                    editor.text = expr.into();
                    ui.close();
                }
            }
            if pcb {
                ui.menu_button("On net", |ui| {
                    for n in &state.pcb.nets {
                        if ui.button(&n.name).clicked() {
                            editor.text = format!("InNet('{}')", n.name.replace('\'', "''"));
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Component pads", |ui| {
                    for c in &state.pcb.components {
                        if ui.button(&c.designator).clicked() {
                            editor.text = format!(
                                "IsPad And InComponent('{}')",
                                c.designator.replace('\'', "''")
                            );
                            ui.close();
                        }
                    }
                });
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (label, list) in [
                ("History", &editor.saved.history),
                ("Favorites", &editor.saved.favorites),
            ] {
                ui.menu_button(label, |ui| {
                    if list.is_empty() {
                        ui.label("No expressions");
                    }
                    for expr in list {
                        if ui.button(expr).clicked() {
                            editor.text = expr.clone();
                            ui.close();
                        }
                    }
                });
            }
        });
        ui.checkbox(&mut editor.zoom, "Zoom to matches");
        let mut show_list = false;
        let mut apply = false;
        ui.horizontal_wrapped(|ui| {
            apply = ui.button("Apply").clicked();
            show_list = ui.button("List Matches").clicked();
            if ui.button("Clear").clicked() {
                editor.text.clear();
                editor.result.clear();
                self.selection.replace(None);
            }
        });
        let expr = editor.text.trim().to_owned();
        let favorite = editor.saved.favorites.contains(&expr);
        let save = ui
            .add_enabled(
                !expr.is_empty(),
                egui::Button::new(if favorite {
                    "Remove Favorite"
                } else {
                    "Add Favorite"
                }),
            )
            .clicked();
        if apply || show_list || save {
            match eda_engine::filter::matching(state, document, &expr) {
                Err(error) => editor.result = error,
                Ok(ids) => {
                    if apply || show_list {
                        editor.result = format!("{} matching objects", ids.len());
                        self.selection.replace(None);
                        self.selection.ids = ids;
                        if editor.zoom && !self.selection.ids.is_empty() {
                            self.fit_view = Some(FitTarget::Selected);
                        }
                    }
                    match Expressions::store(domain, |saved| {
                        if save {
                            saved.favorites.retain(|s| s != &expr);
                            if !favorite {
                                saved.favorites.push(expr.clone());
                            }
                        } else {
                            saved.history.retain(|s| s != &expr);
                            saved.history.insert(0, expr.clone());
                            saved.history.truncate(32);
                        }
                    }) {
                        Ok(saved) => editor.saved = saved,
                        Err(e) => editor.result = format!("Could not store expression: {e}"),
                    }
                    if show_list {
                        if let Some(rev) = self.revision {
                            self.object_list.update(state, rev, self.tab);
                        }
                        self.object_list.show_selection();
                        self.reveal(if pcb {
                            PanelTab::PcbList
                        } else {
                            PanelTab::SchList
                        });
                        return;
                    }
                }
            }
        }
        ui.label(&editor.result);
    }
}
