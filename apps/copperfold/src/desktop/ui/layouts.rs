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
#[serde(deny_unknown_fields)]
struct Legacy {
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
use anyhow::{Context as _, Result, ensure};
use panel_groups::tree::{Host, Layout};

impl Legacy {
    fn migrate(mut self) -> Result<Layout> {
        use PanelTab::*;
        let mut layout = Layout {
            split: self.split,
            status: self.status,
            ..Default::default()
        };
        if !self.groups.iter().flatten().any(|&t| t == Reuse) {
            self.groups[1].push(Reuse)
        }
        self.groups[1].push(Manufacturer);
        let mut floating = None;
        for i in 0..2 {
            let tabs = &mut self.groups[i];
            if let Some(t) = self.floating
                && tabs.contains(&t)
            {
                floating = Some(Host::new(vec![t], self.width[i]));
                tabs.retain(|p| *p != t)
            }
            if i == 0 {
                tabs.extend([SchLibrary, PcbLibrary]);
            }
            let mut h = Host::new(tabs.clone(), self.width[i]);
            h.pinned = self.pinned[i];
            if let Some(tree) = &mut h.tree
                && tree.contains(self.active[i])
            {
                tree.activate(self.active[i])
            }
            layout.hosts[i] = h;
        }
        if let Some(h) = floating {
            layout.hosts.push(h)
        } else {
            ensure!(self.floating.is_none(), "Missing floating panel")
        }
        for (t, on) in [Projects, Navigator, Pcb, Properties, Components, View]
            .into_iter()
            .zip(self.panels)
            .chain([
                (Reuse, self.reuse),
                (Messages, self.messages),
                (Violations, self.violations),
                (SchFilter, self.filters[0]),
                (PcbFilter, self.filters[1]),
                (SchList, self.lists[0]),
                (PcbList, self.lists[1]),
            ])
        {
            layout.set_open(t, on)
        }
        layout.validate()?;
        Ok(layout)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Saved {
    Current(Layout),
    Old(Legacy),
}
fn entries<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Layout>, D::Error> {
    struct Presets;
    impl<'de> serde::de::Visitor<'de> for Presets {
        type Value = BTreeMap<String, Layout>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("named layouts")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            use serde::de::Error;
            let mut out = BTreeMap::new();
            while let Some((name, saved)) = map.next_entry::<String, Saved>()? {
                let layout = match saved {
                    Saved::Current(l) => l,
                    Saved::Old(l) => l.migrate().map_err(A::Error::custom)?,
                };
                if name.trim().is_empty() || out.insert(name, layout).is_some() {
                    return Err(A::Error::custom("Empty or duplicate layout name"));
                }
            }
            Ok(out)
        }
    }
    d.deserialize_map(Presets)
}
// Decode the automatic snapshot independently. An unreadable future schema
// must not make a valid explicit choice unavailable or destroy the original.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Automatic {
    Current(Box<Layout>),
    Unrecognized(serde_json::Value),
}
impl Automatic {
    fn validated(&self) -> Result<&Layout> {
        let Self::Current(l) = self else {
            anyhow::bail!("Unsupported or malformed automatic snapshot")
        };
        l.validate()?;
        Ok(l)
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LayoutLibrary {
    #[serde(deserialize_with = "entries")]
    entries: BTreeMap<String, Layout>,
    current: Option<String>,
    #[serde(default)]
    file: Option<Layout>,
    #[serde(default)]
    automatic: Option<Automatic>,
    #[serde(skip)]
    pub(super) editing: bool,
    #[serde(skip)]
    name: String,
    #[serde(skip)]
    pub error: Option<String>,
}

enum Change<'a> {
    Automatic(Layout),
    Name(&'a str, Option<Layout>),
    Explicit(Option<Layout>),
}
fn write(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().context("Missing layout directory")?)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    if replace {
        file.persist(path)?;
    } else {
        file.persist_noclobber(path)?;
    }
    #[cfg(unix)]
    fs::File::open(path.parent().unwrap())?.sync_all()?;
    Ok(())
}

impl LayoutLibrary {
    fn path() -> Result<PathBuf> {
        Ok(preferences::Preferences::path()?.with_file_name("desktop-layouts.json"))
    }
    fn read(path: &Path) -> Result<Self> {
        match fs::read(path) {
            Ok(bytes) => {
                let lib: Self =
                    serde_json::from_slice(&bytes).context("Invalid desktop-layouts.json")?;
                for layout in lib.entries.values().chain(&lib.file) {
                    layout.validate()?
                }
                ensure!(
                    lib.current
                        .as_ref()
                        .is_none_or(|s| lib.entries.contains_key(s) && lib.file.is_none()),
                    "Unknown desktop layout"
                );
                let mut lib = lib;
                if let Some(l) = &lib.automatic
                    && let Err(e) = l.validated()
                {
                    lib.error = Some(format!(
                        "Invalid automatic layout: {e}. Repair desktop-layouts.json to resume saving."
                    ))
                }
                Ok(lib)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    fn selected(&self, autosave: bool) -> Layout {
        self.automatic
            .as_ref()
            .filter(|_| autosave)
            .and_then(|l| l.validated().ok())
            .or(self.file.as_ref())
            .or_else(|| self.entries.get(self.current.as_ref()?))
            .cloned()
            .unwrap_or_default()
    }
    fn update(&mut self, change: Change) -> Result<Layout> {
        self.update_at(&Self::path()?, change)
    }
    fn update_at(&mut self, path: &Path, change: Change) -> Result<Layout> {
        let parent = path.parent().context("Missing layout directory")?;
        fs::create_dir_all(parent)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.lock()?;
        let mut latest = Self::read(path)?;
        if let Some(automatic) = &latest.automatic {
            automatic.validated()?;
        }
        match change {
            Change::Automatic(l) => {
                l.validate()?;
                latest.automatic = Some(Automatic::Current(Box::new(l)))
            }
            Change::Name(name, preset) => {
                if let Some(l) = preset {
                    l.validate()?;
                    ensure!(
                        latest.entries.get(name) == self.entries.get(name),
                        "Layout changed in another desktop. Reopen to replace it."
                    );
                    latest.entries.insert(name.into(), l);
                }
                ensure!(latest.entries.contains_key(name), "Layout no longer exists");
                latest.current = Some(name.into());
                latest.file = None;
                latest.automatic = None;
            }
            Change::Explicit(choice) => {
                if let Some(l) = &choice {
                    l.validate()?
                }
                latest.file = choice;
                latest.current = None;
                latest.automatic = None
            }
        }
        let selected = latest.selected(true);
        write(path, &serde_json::to_vec_pretty(&latest)?, true)?;
        *self = latest;
        Ok(selected)
    }
}
fn portable(path: &Path) -> Result<Layout> {
    ensure!(
        path.extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("cflayout")),
        "Choose a .cflayout file"
    );
    let info = fs::symlink_metadata(path)?;
    ensure!(
        info.is_file() && info.len() < 1024 * 1024,
        "Choose a regular Copperfold layout file"
    );
    let l: Layout =
        serde_json::from_slice(&fs::read(path)?).context("Invalid Copperfold layout")?;
    l.validate()?;
    Ok(l)
}
fn export(path: &Path, layout: &Layout, confirm: impl FnOnce() -> bool) -> Result<()> {
    layout.validate()?;
    ensure!(
        path.extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("cflayout")),
        "Use the .cflayout extension"
    );
    let replace = path.try_exists()?;
    if replace {
        portable(path).context("Cannot replace a non-layout file")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!(
                fs::metadata(path)?.nlink() == 1,
                "Cannot replace a linked file"
            );
        }
        let original = same_file::Handle::from_path(path)?;
        if !confirm() {
            return Ok(());
        }
        ensure!(
            same_file::Handle::from_path(path)? == original,
            "Destination changed"
        );
        portable(path)?;
    }
    write(path, &serde_json::to_vec_pretty(layout)?, replace)
}
#[derive(Default)]
pub(super) struct Choice(Option<Option<Layout>>);
impl Choice {
    pub fn pending(&self) -> bool {
        self.0.is_some()
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, current: &Layout) -> Result<()> {
        ui.horizontal(|ui| -> Result<()> {
            let picker = || rfd::FileDialog::new().add_filter("Copperfold desktop", &["cflayout"]);
            if ui.button("Load…").clicked()
                && let Some(path) = picker().pick_file()
            {
                self.0 = Some(Some(portable(&path)?));
            }
            if ui.button("Save…").clicked()
                && let Some(mut path) = picker().set_file_name("Desktop.cflayout").save_file()
            {
                if path.extension().is_none() {
                    path.set_extension("cflayout");
                }
                export(&path, current, || {
                    rfd::MessageDialog::new()
                        .set_title("Replace desktop layout?")
                        .set_description(path.display().to_string())
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show()
                        == rfd::MessageDialogResult::Yes
                })?;
            }
            if ui.button("Reset").clicked() {
                self.0 = Some(None)
            }
            Ok(())
        })
        .inner?;
        if let Some(choice) = &self.0 {
            ui.label(if choice.is_some() {
                "Apply to load the selected desktop"
            } else {
                "Apply to restore installed desktop"
            });
        }
        Ok(())
    }
    pub fn apply(&mut self, docks: &mut DockState) -> Result<()> {
        if let Some(choice) = &self.0 {
            let l = docks.library.update(Change::Explicit(choice.clone()))?;
            docks.install(l);
            self.0 = None
        }
        Ok(())
    }
}
impl DockState {
    pub(super) fn load_layouts(&mut self, autosave: bool) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        match LayoutLibrary::path().and_then(|p| LayoutLibrary::read(&p)) {
            Ok(lib) => {
                self.install(lib.selected(autosave));
                self.library = lib
            }
            Err(e) => {
                self.library.error = Some(format!(
                    "Could not load desktop. Repair desktop-layouts.json before saving. {e:#}"
                ))
            }
        }
    }
    pub(super) fn autosave(&mut self) -> Result<()> {
        if self.loaded && preferences::Preferences::load()?.panels.autosave {
            self.library
                .update(Change::Automatic(self.layout.clone()))?;
        }
        Ok(())
    }
    pub(super) fn layouts_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Save Layout As…").clicked() {
            self.library.name = self.library.current.clone().unwrap_or_default();
            self.library.editing = true;
            ui.close()
        }
        for name in self.library.entries.keys().cloned().collect::<Vec<_>>() {
            if ui
                .selectable_label(self.library.current.as_ref() == Some(&name), &name)
                .clicked()
            {
                match self.library.update(Change::Name(&name, None)) {
                    Ok(l) => self.install(l),
                    Err(e) => self.library.error = Some(format!("{e:#}")),
                }
                ui.close()
            }
        }
        if ui.button("Restore Default Layout").clicked() {
            match self.library.update(Change::Explicit(None)) {
                Ok(l) => self.install(l),
                Err(e) => self.library.error = Some(format!("{e:#}")),
            }
            ui.close()
        }
    }
    pub(super) fn save_layout_dialog(&mut self, ctx: &egui::Context) {
        if let Some(e) = &self.library.error {
            let modal = surface::dialog(ctx, "desktop_error").show(ctx, |ui| {
                surface::title(ui, "Desktop Layout", surface::Size::Form);
                ui.label(e);
                if ui.button("OK").clicked() {
                    ui.close()
                }
            });
            if modal.should_close() {
                self.library.error = None
            }
            return;
        }
        if !self.library.editing {
            return;
        }
        let modal = surface::dialog(ctx, "save_desktop_layout").show(ctx, |ui| {
            surface::title(ui, "Save Desktop Layout", surface::Size::Form);
            ui.label("Layout name");
            ui.text_edit_singleline(&mut self.library.name);
            let name = self.library.name.trim().to_owned();
            let exists = self.library.entries.contains_key(&name);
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
                    && let Err(e) = self
                        .library
                        .update(Change::Name(&name, Some(self.layout.clone())))
                {
                    self.library.error = Some(format!("{e:#}"))
                }
                if ui.button("Cancel").clicked() {
                    ui.close()
                }
            });
        });
        if modal.should_close() {
            self.library.editing = false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_presets_keep_positions_visibility_and_a_single_float() -> Result<()> {
        let old = serde_json::json!({"active":["Projects","Properties"],"pinned":[true,false],"width":[225,255],"floating":"Projects","panels":[true,false,true,true,true,true],"messages":true,"status":false});
        let legacy: Legacy = serde_json::from_value(old.clone())?;
        let migrated = legacy.migrate()?;
        assert!(
            migrated
                .hosts
                .last()
                .unwrap()
                .tree
                .as_ref()
                .unwrap()
                .contains(PanelTab::Projects)
        );
        assert!(migrated.open.contains(&PanelTab::Messages));
        assert!(!migrated.status);
        assert_eq!(migrated.split, None);
        let mut with_groups = old;
        let mut groups = panel_groups::default_groups();
        groups[1].retain(|&t| t != PanelTab::Reuse);
        with_groups["groups"] = serde_json::to_value(groups)?;
        let layout = serde_json::from_value::<Legacy>(with_groups)?.migrate()?;
        assert!(
            layout.hosts[1]
                .tree
                .as_ref()
                .unwrap()
                .contains(PanelTab::Reuse)
        );
        Ok(())
    }
    #[test]
    fn concurrent_presets_and_automatic_save_preserve_the_explicit_choice() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("desktop-layouts.json");
        let mut a = LayoutLibrary::default();
        let mut b = LayoutLibrary::default();
        let l = Layout::default();
        let route = Layout {
            split: Some((false, 0.625)),
            status: false,
            ..Default::default()
        };
        a.update_at(&path, Change::Name("Bench", Some(l.clone())))?;
        b.update_at(&path, Change::Name("Route", Some(route.clone())))?;
        a.update_at(&path, Change::Automatic(l.clone()))?;
        let stored = LayoutLibrary::read(&path)?;
        assert_eq!(stored.entries.len(), 2);
        assert_eq!(stored.selected(false), route);
        assert_eq!(stored.selected(true), l);
        assert_eq!(a.update_at(&path, Change::Name("Route", None))?, route);
        assert_eq!(a.update_at(&path, Change::Explicit(None))?, l);
        assert_eq!(LayoutLibrary::read(&path)?.entries.len(), 2);
        Ok(())
    }
    #[test]
    fn invalid_automatic_falls_back_to_explicit_without_rewriting_bytes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("desktop-layouts.json");
        let bench = serde_json::json!({"active":["Projects","Properties"],"pinned":[false,true],"width":[262,302],"floating":null,"panels":[true,true,true,true,true,true],"messages":false,"status":false,"split":[true,0.61]});
        for automatic in [
            serde_json::json!({"version":2,"unknown":true}),
            serde_json::json!({"version":1}),
            serde_json::json!({"version":0,"hosts":[],"blocked":[[],[]],"status":false,"toolbar":false,"open":[]}),
        ] {
            let bytes = serde_json::to_vec(
                &serde_json::json!({"entries":{"bench":bench},"current":"bench","automatic":automatic}),
            )?;
            fs::write(&path, &bytes)?;
            let mut lib = LayoutLibrary::read(&path)?;
            assert!(lib.error.is_some());
            for autosave in [true, false] {
                let selected = lib.selected(autosave);
                assert_eq!(selected.split, Some((true, 0.61)));
                assert!(!selected.status);
            }
            lib.error = None;
            assert!(
                lib.update_at(&path, Change::Automatic(Layout::default()))
                    .is_err()
            );
            assert_eq!(fs::read(&path)?, bytes);
        }
        Ok(())
    }
    #[test]
    fn invalid_overwrite_or_corrupt_library_preserves_existing_bytes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("desktop-layouts.json");
        let damaged = b"{\"entries\":";
        fs::write(&path, damaged)?;
        assert!(
            LayoutLibrary::default()
                .update_at(&path, Change::Automatic(Layout::default()))
                .is_err()
        );
        assert_eq!(fs::read(&path)?, damaged);
        let file = dir.path().join("bench.cflayout");
        fs::write(&file, damaged)?;
        assert!(export(&file, &Layout::default(), || true).is_err());
        assert_eq!(fs::read(&file)?, damaged);
        fs::remove_file(&file)?;
        export(&file, &Layout::default(), || false)?;
        let before = fs::read(&file)?;
        let mut l = Layout {
            status: false,
            ..Default::default()
        };
        export(&file, &l, || false)?;
        assert_eq!(fs::read(&file)?, before);
        l.hosts[0].size = -4.;
        assert!(export(&file, &l, || true).is_err());
        assert_eq!(fs::read(&file)?, before);
        assert_eq!(portable(&file)?, Layout::default());
        Ok(())
    }
}
