use super::*;
use crate::desktop::surface;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Layout {
    #[serde(default = "panel_groups::default_groups")]
    groups: [Vec<PanelTab>; 2],
    #[serde(default)]
    split: Option<(bool, f32)>,
    active: [PanelTab; 2],
    pinned: [bool; 2],
    width: [f32; 2],
    floating: Option<PanelTab>,
    #[serde(default)]
    violations: bool,
    #[serde(default)]
    reuse: bool,
    #[serde(default)]
    filters: [bool; 2],
    #[serde(default)]
    lists: [bool; 2],
    panels: [bool; 6],
    messages: bool,
    status: bool,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct LayoutLibrary {
    entries: BTreeMap<String, Layout>,
    current: Option<String>,
    #[serde(skip)]
    pub(super) editing: bool,
    #[serde(skip)]
    name: String,
    #[serde(skip)]
    pub(super) generation: u64,
}
impl LayoutLibrary {
    fn path() -> anyhow::Result<PathBuf> {
        Ok(preferences::Preferences::path()?.with_file_name("desktop-layouts.json"))
    }
    fn read(path: &Path) -> anyhow::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    // Desktop sessions for different projects may save presets concurrently.
    fn update(&mut self, current: Option<&str>, preset: Option<Layout>) -> anyhow::Result<()> {
        self.update_at(&Self::path()?, current, preset)
    }
    fn update_at(
        &mut self,
        path: &Path,
        current: Option<&str>,
        preset: Option<Layout>,
    ) -> anyhow::Result<()> {
        let parent = path.parent().expect("layout directory");
        fs::create_dir_all(parent)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.lock()?;
        let mut latest = Self::read(path)?;
        if let Some(name) = current {
            if let Some(layout) = preset {
                latest.entries.insert(name.into(), layout);
            }
            anyhow::ensure!(latest.entries.contains_key(name), "Layout no longer exists");
        }
        latest.current = current.map(String::from);
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(&serde_json::to_vec_pretty(&latest)?)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        self.entries = latest.entries;
        self.current = latest.current;
        Ok(())
    }
}
impl DesktopApp {
    pub(super) fn load_layouts(&mut self) {
        match LayoutLibrary::path().and_then(|p| LayoutLibrary::read(&p)) {
            Ok(lib) => {
                let layout = lib
                    .current
                    .as_ref()
                    .and_then(|name| lib.entries.get(name))
                    .cloned();
                self.layouts = lib;
                if let Some(l) = layout {
                    self.apply_layout(l);
                }
            }
            Err(e) => self.status = format!("Could not read desktop layouts: {e}"),
        }
    }
    fn layout(&self) -> Layout {
        Layout {
            groups: self.docks.groups.clone(),
            split: self.panes.vertical.map(|v| (v, self.panes.fraction)),
            active: self.docks.active,
            pinned: self.docks.pinned,
            width: self.docks.width,
            floating: self.docks.float,
            reuse: self.docks.reuse,
            violations: self.docks.violations,
            filters: self.docks.filters,
            lists: self.docks.lists,
            panels: [
                self.show_projects,
                self.docks.navigator,
                self.docks.pcb,
                self.show_properties,
                self.show_components,
                self.show_view_configuration,
            ],
            messages: self.show_messages,
            status: self.show_status,
        }
    }
    fn apply_layout(&mut self, l: Layout) {
        self.layouts.generation = self.layouts.generation.wrapping_add(1);
        self.docks = DockState::default();
        self.docks.groups = l.groups;
        if !self
            .docks
            .groups
            .iter()
            .any(|g| g.contains(&PanelTab::Reuse))
        {
            self.docks.groups[1].push(PanelTab::Reuse);
        }
        self.docks.reuse = l.reuse;
        self.panes.vertical = l.split.map(|(v, _)| v);
        if let Some((_, ratio)) = l.split {
            self.panes.fraction = ratio.clamp(0.18, 0.82);
            for tab in [Tab::Schematic, Tab::Pcb] {
                if self.document_id(tab).is_some() && !self.documents.tabs.contains(&tab) {
                    self.documents.tabs.push(tab);
                }
            }
        }
        self.docks.active = l.active;
        self.docks.pinned = l.pinned;
        self.docks.width = l.width;
        self.docks.float = l.floating;
        self.docks.violations = l.violations;
        self.docks.lists = l.lists;
        self.docks.filters = l.filters;
        [
            self.show_projects,
            self.docks.navigator,
            self.docks.pcb,
            self.show_properties,
            self.show_components,
            self.show_view_configuration,
        ] = l.panels;
        self.show_messages = l.messages;
        self.show_status = l.status;
    }
    pub(super) fn layouts_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Save Layout As…").clicked() {
            self.layouts.name = self.layouts.current.clone().unwrap_or_default();
            self.layouts.editing = true;
            ui.close();
        }
        let names: Vec<_> = self.layouts.entries.keys().cloned().collect();
        for name in names {
            if ui
                .selectable_label(
                    self.layouts.current.as_deref() == Some(name.as_str()),
                    &name,
                )
                .clicked()
            {
                match self.layouts.update(Some(&name), None) {
                    Ok(()) => self.apply_layout(self.layouts.entries[&name].clone()),
                    Err(e) => self.status = e.to_string(),
                }
                ui.close();
            }
        }
        if ui.button("Restore Default Layout").clicked() {
            match self.layouts.update(None, None) {
                Ok(()) => {
                    let docks = DockState::default();
                    self.apply_layout(Layout {
                        groups: docks.groups,
                        split: None,
                        active: docks.active,
                        pinned: docks.pinned,
                        width: docks.width,
                        floating: None,
                        reuse: false,
                        violations: false,
                        filters: [false; 2],
                        lists: [false; 2],
                        panels: [true; 6],
                        messages: false,
                        status: true,
                    });
                }
                Err(e) => self.status = e.to_string(),
            }
            ui.close();
        }
    }
    pub(super) fn save_layout_dialog(&mut self, ctx: &egui::Context) {
        if !self.layouts.editing {
            return;
        }
        let modal = surface::dialog(ctx, "save_desktop_layout").show(ctx, |ui| {
            surface::title(ui, "Save Desktop Layout", surface::Size::Form);
            ui.label("Layout name");
            ui.text_edit_singleline(&mut self.layouts.name);
            let name = self.layouts.name.trim().to_owned();
            let exists = self.layouts.entries.contains_key(&name);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !name.is_empty(),
                        egui::Button::new(if exists {
                            "Replace Layout"
                        } else {
                            "Save Layout"
                        }),
                    )
                    .clicked()
                {
                    let layout = self.layout();
                    match self.layouts.update(Some(&name), Some(layout)) {
                        Ok(()) => {
                            self.layouts.editing = false;
                            self.status = format!("Saved desktop layout {name}");
                        }
                        Err(e) => self.status = e.to_string(),
                    }
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if modal.should_close() {
            self.layouts.editing = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saving_from_a_second_desktop_preserves_the_first_named_layout() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop-layouts.json");
        let layout = Layout {
            groups: panel_groups::default_groups(),
            split: None,
            active: [PanelTab::Projects, PanelTab::Properties],
            pinned: [false, true],
            width: [240., 280.],
            floating: None,
            reuse: false,
            violations: false,
            filters: [false; 2],
            lists: [false; 2],
            panels: [true; 6],
            messages: false,
            status: true,
        };
        let mut legacy = serde_json::to_value(&layout).unwrap();
        let fields = legacy.as_object_mut().unwrap();
        fields.remove("groups");
        fields.remove("split");
        let legacy: Layout = serde_json::from_value(legacy).unwrap();
        assert_eq!(legacy.groups, panel_groups::default_groups());
        assert_eq!(legacy.split, None);

        let mut route = layout.clone();
        route.groups[0].reverse();
        route.split = Some((false, 0.625));
        let mut first = LayoutLibrary::default();
        let mut second = LayoutLibrary::default();
        first
            .update_at(&path, Some("Capture"), Some(layout.clone()))
            .unwrap();
        second
            .update_at(&path, Some("Route"), Some(route.clone()))
            .unwrap();
        first.update_at(&path, None, None).unwrap();
        let restored = LayoutLibrary::read(&path).unwrap();
        assert!(restored.current.is_none());
        assert_eq!(restored.entries.len(), 2);
        assert_eq!(restored.entries["Capture"].width, [240., 280.]);
        assert_eq!(restored.entries["Route"].groups, route.groups);
        assert_eq!(restored.entries["Route"].split, Some((false, 0.625)));
        assert_eq!(restored.entries["Route"].pinned, [false, true]);
    }
}
