//! Domain profiles are shared between each document and library editor. Mutate
//! under the same lock as history updates and compare the actual entry edited.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Favorite {
    name: String,
    expression: String,
    options: Options,
}
#[derive(Default, Clone, Serialize, Deserialize, Debug, PartialEq)]
pub(super) struct Expressions {
    history: Vec<String>,
    favorites: Vec<Favorite>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Saved {
    Legacy(String),
    Named(Favorite),
}
#[derive(Deserialize)]
struct Profile {
    history: Vec<String>,
    favorites: Vec<Saved>,
}
impl Expressions {
    fn next(&self) -> String {
        (1..)
            .map(|n| format!("Favorite_{n}"))
            .find(|name| {
                !self
                    .favorites
                    .iter()
                    .any(|f| f.name.eq_ignore_ascii_case(name))
            })
            .unwrap()
    }
    fn read(path: &Path) -> anyhow::Result<[Self; 2]> {
        let data = match fs::read(path) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
            Err(e) => return Err(e.into()),
        };
        let profiles: [Profile; 2] = serde_json::from_slice(&data)?;
        let mut all: [Self; 2] = Default::default();
        for (i, p) in profiles.into_iter().enumerate() {
            let dest = &mut all[i];
            dest.history = p.history;
            let mut legacy = vec![];
            for f in p.favorites {
                match f {
                    Saved::Legacy(s) => legacy.push(s),
                    Saved::Named(f) => {
                        anyhow::ensure!(
                            !f.name.trim().is_empty()
                                && !dest
                                    .favorites
                                    .iter()
                                    .any(|o| o.name.eq_ignore_ascii_case(&f.name)),
                            "Invalid or duplicate favorite name"
                        );
                        dest.favorites.push(f)
                    }
                }
            }
            for expression in legacy {
                dest.favorites.insert(
                    0,
                    Favorite {
                        name: dest.next(),
                        expression,
                        options: Options::new(i == 1),
                    },
                )
            }
        }
        Ok(all)
    }
    fn path() -> anyhow::Result<std::path::PathBuf> {
        Ok(preferences::Preferences::path()?.with_file_name("filter-expressions.json"))
    }
    fn store(
        path: &Path,
        pcb: bool,
        change: impl FnOnce(&mut Self) -> anyhow::Result<()>,
    ) -> anyhow::Result<Self> {
        let dir = path.parent().expect("configuration directory");
        fs::create_dir_all(dir)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.with_extension("lock"))?;
        lock.lock()?;
        if let Ok(metadata) = path.metadata() {
            anyhow::ensure!(
                !metadata.permissions().readonly(),
                "Expression profile is read-only"
            )
        }
        let mut all = Self::read(path)?;
        change(&mut all[usize::from(pcb)])?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(&serde_json::to_vec_pretty(&all)?)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(all[usize::from(pcb)].clone())
    }
    fn replace(&mut self, prev: Option<&Favorite>, new: Option<Favorite>) -> anyhow::Result<()> {
        let pos = if let Some(prev) = prev {
            self.favorites
                .iter()
                .position(|f| f == prev)
                .ok_or_else(|| {
                    anyhow::anyhow!("Favorite changed in another window. Reopen Favorites.")
                })?
        } else {
            0
        };
        if let Some(f) = new {
            Query::parse(&f.expression, true).map_err(anyhow::Error::msg)?;
            anyhow::ensure!(!f.name.trim().is_empty(), "Enter a name");
            for other in self.favorites.iter().filter(|v| Some(*v) != prev) {
                anyhow::ensure!(
                    !f.name.eq_ignore_ascii_case(&other.name),
                    "Duplicate favorite name"
                );
                anyhow::ensure!(
                    f.expression != other.expression,
                    "Already saved as {}",
                    other.name
                );
            }
            if prev.is_some() {
                self.favorites[pos] = f
            } else {
                self.favorites.insert(0, f)
            }
        } else if prev.is_some() {
            self.favorites.remove(pos);
        }
        Ok(())
    }
}
enum Change {
    Edit(Option<Favorite>, Favorite, bool),
    Remove(Favorite),
    Clear,
}
#[derive(Default)]
pub(super) struct Manager {
    history: bool,
    index: usize,
    change: Option<Change>,
}
impl Editor {
    fn refresh(&mut self, pcb: bool) {
        match Expressions::path().and_then(|p| Expressions::read(&p)) {
            Ok(all) => {
                self.saved = all[usize::from(pcb)].clone();
                self.error.clear()
            }
            Err(e) => self.error = format!("Could not load local expressions · {e}"),
        }
        self.loaded = true
    }
    pub(super) fn ensure(&mut self, pcb: bool) {
        if !self.loaded {
            self.refresh(pcb)
        }
    }
    fn save(
        &mut self,
        pcb: bool,
        change: impl FnOnce(&mut Expressions) -> anyhow::Result<()>,
    ) -> bool {
        match Expressions::path().and_then(|p| Expressions::store(&p, pcb, change)) {
            Ok(saved) => {
                self.saved = saved;
                self.error.clear();
                true
            }
            Err(e) => {
                self.error = format!("Local expressions were not saved · {e}");
                false
            }
        }
    }
    pub(super) fn remember(&mut self, pcb: bool, expr: String) {
        self.result.clear();
        self.save(pcb, |s| {
            s.history.retain(|v| v != &expr);
            s.history.insert(0, expr);
            s.history.truncate(32);
            Ok(())
        });
    }
    pub(super) fn manage(&mut self, pcb: bool, history: bool) {
        self.refresh(pcb);
        self.manager = Some(Manager {
            history,
            ..Default::default()
        })
    }
    fn draft(&self, pcb: bool, expression: String) -> Change {
        Change::Edit(
            None,
            Favorite {
                name: self.saved.next(),
                expression,
                options: self.options.unwrap_or_else(|| Options::new(pcb)),
            },
            false,
        )
    }
    pub(super) fn add(&mut self, pcb: bool) {
        self.manage(pcb, false);
        self.manager = Some(Manager {
            change: Some(self.draft(pcb, self.text.trim().into())),
            ..Default::default()
        });
    }
    fn recall(&mut self, f: Favorite) {
        self.load(f.expression);
        self.options = Some(f.options)
    }
    fn favorites(&mut self, ui: &mut egui::Ui, pcb: bool) -> bool {
        let mut chosen = false;
        for (i, f) in self.saved.favorites.iter().take(10).enumerate() {
            if ui
                .button(format!("{}   {}", i + 1, f.name))
                .on_hover_text(&f.expression)
                .clicked()
            {
                chosen = true;
                self.recall(f.clone());
                ui.close();
                break;
            }
        }
        if ui.button("Organize Favorites…").clicked() {
            self.manage(pcb, false);
            chosen = true;
            ui.close()
        }
        chosen
    }
    pub(super) fn popup(&mut self, ui: &mut egui::Ui, pcb: bool, s: &ProjectState) -> (bool, bool) {
        let chosen = self.favorites(ui, pcb);
        let mut apply = false;
        ui.menu_button("Examples", |ui| apply = self.examples(ui, pcb, s));
        (chosen || apply, apply)
    }
    pub(super) fn context(&mut self, ui: &mut egui::Ui, pcb: bool, s: &ProjectState) {
        if ui.input(|i| i.pointer.any_released()) {
            self.refresh(pcb)
        }
        if ui.button("Query Helper…").clicked() {
            self.helper = Some(Helper::new(&self.text));
            ui.close()
        }
        if pcb && ui.button("Query Builder…").clicked() {
            self.builder = Some(Builder::default());
            ui.close()
        }
        if ui.button("Add To Favorites…").clicked() {
            self.add(pcb);
            ui.close()
        }
        ui.menu_button("Favorites", |ui| self.favorites(ui, pcb));
        ui.menu_button("History", |ui| {
            for expr in self.saved.history.iter().take(9) {
                if ui.button(expr).clicked() {
                    self.load(expr.clone());
                    ui.close();
                    break;
                }
            }
            if ui.button("More…").clicked() {
                self.manage(pcb, true);
                ui.close()
            }
        });
        ui.menu_button("Examples", |ui| {
            self.examples(ui, pcb, s);
        });
        ui.separator();
        ui.checkbox(&mut self.hide_scope, "Hide scope");
        ui.checkbox(&mut self.hide_options, "Hide highlighting");
    }
    pub(super) fn manager_dialog(&mut self, ctx: &egui::Context, pcb: bool) {
        let Some(mut m) = self.manager.take() else {
            return;
        };
        let mut close = false;
        let mut cancel = false;
        let editing = m.change.is_some();
        let dialog = surface::dialog(ctx, "expression manager").show(ctx, |ui| {
            let bounds = surface::title(ui, "Expression Manager", surface::Size::Review);
            if let Some(action) = &mut m.change {
                let mut done = false;
                match action {
                    Change::Clear => {
                        ui.label("Clear this domain’s history? Favorites are kept.");
                        if ui.button("Clear History").clicked() {
                            let shown = self.saved.history.clone();
                            done = self.save(pcb, |s| {
                                anyhow::ensure!(
                                    s.history == shown,
                                    "History changed. Reopen History."
                                );
                                s.history.clear();
                                Ok(())
                            })
                        }
                    }
                    Change::Remove(f) => {
                        ui.label(format!("Remove {}?", f.name));
                        if ui.button("Remove").clicked() {
                            done = self.save(pcb, |s| s.replace(Some(f), None))
                        }
                    }
                    Change::Edit(prev, f, rename) => {
                        ui.strong(if *rename {
                            "Rename Favorite"
                        } else if prev.is_some() {
                            "Edit Favorite"
                        } else {
                            "Add To Favorites"
                        });
                        ui.horizontal(|ui| {
                            ui.label("Name");
                            ui.text_edit_singleline(&mut f.name);
                        });
                        if !*rename {
                            tools::input(ui, &mut f.expression, 3);
                            f.options.controls(ui, pcb)
                        }
                        if ui.button("OK").clicked() {
                            f.name = f.name.trim().to_owned();
                            f.expression = f.expression.trim().to_owned();
                            done = self.save(pcb, |s| s.replace(prev.as_ref(), Some(f.clone())));
                            if done {
                                m.history = false;
                                if prev.is_none() {
                                    m.index = 0
                                }
                            }
                        }
                    }
                }
                cancel = done || ui.button("Cancel").clicked();
            } else {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_value(&mut m.history, false, "Favorites")
                        .changed()
                        || ui
                            .selectable_value(&mut m.history, true, "History")
                            .changed()
                    {
                        m.index = 0
                    }
                });
                let count = if m.history {
                    self.saved.history.len()
                } else {
                    self.saved.favorites.len()
                };
                m.index = m.index.min(count.saturating_sub(1));
                let mut use_it = false;
                egui::ScrollArea::both()
                    .max_height((bounds.y - 210.).clamp(80., 300.))
                    .show(ui, |ui| {
                        if count == 0 {
                            ui.weak("No expressions");
                        }
                        egui::Grid::new("expressions").striped(true).show(ui, |ui| {
                            if !m.history {
                                ui.strong("Name");
                            }
                            ui.strong("Expression");
                            ui.end_row();
                            for i in 0..count {
                                let expr = if m.history {
                                    &self.saved.history[i]
                                } else {
                                    let f = &self.saved.favorites[i];
                                    let r = ui.selectable_label(i == m.index, &f.name);
                                    if r.clicked() {
                                        m.index = i
                                    }
                                    use_it |= r.double_clicked();
                                    &f.expression
                                };
                                let r = ui.selectable_label(
                                    i == m.index,
                                    egui::RichText::new(expr).monospace(),
                                );
                                if r.clicked() {
                                    m.index = i
                                }
                                use_it |= r.double_clicked();
                                if !m.history {
                                    r.context_menu(|ui| {
                                        if ui.button("Edit…").clicked() {
                                            m.index = i;
                                            let f = self.saved.favorites[i].clone();
                                            m.change =
                                                Some(Change::Edit(Some(f.clone()), f, false));
                                            ui.close()
                                        }
                                    });
                                }
                                ui.end_row()
                            }
                        });
                    });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if count > 0 {
                        if m.history {
                            if ui.button("Add To Favorites").clicked() {
                                m.change =
                                    Some(self.draft(pcb, self.saved.history[m.index].clone()))
                            }
                            if ui.button("Clear History").clicked() {
                                m.change = Some(Change::Clear)
                            }
                        } else {
                            let f = &self.saved.favorites[m.index];
                            for (label, rename) in [("Rename", true), ("Edit", false)] {
                                if ui.button(label).clicked() {
                                    m.change =
                                        Some(Change::Edit(Some(f.clone()), f.clone(), rename))
                                }
                            }
                            if ui.button("Remove").clicked() {
                                m.change = Some(Change::Remove(f.clone()))
                            }
                        }
                        if ui.button("Apply Expression").clicked() || use_it {
                            if m.history {
                                self.load(self.saved.history[m.index].clone())
                            } else {
                                self.recall(self.saved.favorites[m.index].clone())
                            }
                            close = true
                        }
                    }
                    close |= ui.button("Close").clicked();
                });
            }
            if !self.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &self.error);
            }
        });
        if dialog.should_close() {
            if editing { cancel = true } else { close = true }
        }
        if cancel {
            m.change = None
        }
        if !close {
            self.manager = Some(m)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn favorite(name: &str, expression: &str) -> Favorite {
        Favorite {
            name: name.into(),
            expression: expression.into(),
            options: Options {
                zoom: true,
                select: false,
                clear: false,
                display: Display::Dim,
                ..Default::default()
            },
        }
    }
    #[test]
    fn legacy_profiles_merge_edits_and_detect_conflicts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("expressions.json");
        fs::write(&path,r#"[{"history":["IsPart"],"favorites":["IsWire","IsPart"]},{"history":["IsPad"],"favorites":["IsVia"]}]"#).unwrap();
        let before = Expressions::read(&path).unwrap();
        assert_eq!(before[0].favorites[0].expression, "IsPart");
        assert_eq!(before[0].favorites[0].options, Options::new(false));
        assert_eq!(before[0].next(), "Favorite_3");
        assert_eq!(before[1].favorites[0].options, Options::new(true));
        let original = before[1].favorites[0].clone();
        let edited = favorite("Power", "InNet('GND')");
        std::thread::scope(|scope| {
            for f in [
                favorite("Tracks", "IsTrack"),
                favorite("Drills", "AsMM(HoleDiameter) > 0"),
            ] {
                let path = &path;
                scope.spawn(move || {
                    Expressions::store(path, true, |s| s.replace(None, Some(f))).unwrap()
                });
            }
        });
        let store = |prev, new| Expressions::store(&path, true, |s| s.replace(prev, new));
        store(Some(&original), Some(edited.clone())).unwrap();
        let saved = Expressions::read(&path).unwrap();
        assert_eq!(saved[0], before[0]);
        assert_eq!(saved[1].history, before[1].history);
        assert_eq!(saved[1].favorites.len(), 3);
        assert!(saved[1].favorites.contains(&edited));
        assert!(store(Some(&original), None).is_err());
        for bad in [
            favorite("Power", "IsComponent"),
            favorite("Other", "IsTrack"),
            favorite(" ", "True"),
            favorite("Invalid", "Broken"),
        ] {
            assert!(store(None, Some(bad)).is_err())
        }
        assert_eq!(Expressions::read(&path).unwrap(), saved);
        store(Some(&edited), None).unwrap();
        let mut e = Editor::default();
        e.recall(edited.clone());
        assert_eq!(e.options, Some(edited.options));
        assert_eq!(e.text, edited.expression);
    }
    #[test]
    fn corrupt_and_unwritable_profiles_do_not_replace_existing_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("expressions.json");
        fs::write(&path, "not JSON").unwrap();
        assert!(Expressions::store(&path, false, |_| Ok(())).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "not JSON");
        assert!(Expressions::store(&path.join("no-directory"), true, |_| Ok(())).is_err());
        fs::write(
            &path,
            r#"[{"history":[],"favorites":[]},{"history":[],"favorites":[]}]"#,
        )
        .unwrap();
        let state = Expressions::store(&path, false, |s| {
            s.history.push("IsPart".into());
            Ok(())
        })
        .unwrap();
        assert_eq!(state.history, ["IsPart"]);
        let writable = path.metadata().unwrap().permissions();
        let mut permissions = writable.clone();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();
        assert!(
            Expressions::store(&path, false, |s| {
                s.history.clear();
                Ok(())
            })
            .is_err()
        );
        fs::set_permissions(&path, writable).unwrap();
        assert_eq!(Expressions::read(&path).unwrap()[0].history, ["IsPart"]);
    }
}
