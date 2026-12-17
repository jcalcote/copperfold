use super::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::Write, path::Path};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Layers {
    #[serde(default)]
    hidden: u64,
    #[serde(default)]
    inner: Option<u8>,
    top: bool,
    bottom: bool,
    active_bottom: bool,
    mask: [bool; 2],
    paste: [bool; 2],
}
const SIGNAL: Layers = Layers {
    hidden: 0,
    inner: None,
    top: true,
    bottom: true,
    active_bottom: false,
    mask: [false; 2],
    paste: [false; 2],
};
const PRESETS: [(&str, Layers); 4] = [
    (
        "All Layers",
        Layers {
            mask: [true; 2],
            paste: [true; 2],
            ..SIGNAL
        },
    ),
    ("Signal Layers", SIGNAL),
    (
        "Top Copper",
        Layers {
            bottom: false,
            hidden: !3,
            ..SIGNAL
        },
    ),
    (
        "Bottom Copper",
        Layers {
            top: false,
            hidden: !3,
            active_bottom: true,
            ..SIGNAL
        },
    ),
];
type Saved = BTreeMap<String, Layers>;
#[derive(Default)]
pub(super) struct LayerSets {
    entries: Saved,
    name: String,
    previous: Option<(Layers, LayerMode, Option<Id>)>,
    pub(super) dim: u8,
}
fn read(path: &Path) -> anyhow::Result<Saved> {
    match std::fs::read(path) {
        Ok(b) => Ok(serde_json::from_slice(&b)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Saved::new()),
        Err(e) => Err(e.into()),
    }
}
impl LayerSets {
    pub(super) fn load() -> anyhow::Result<Self> {
        let path = preferences::Preferences::path()?.with_file_name("pcb-layer-sets.json");
        Ok(Self {
            entries: read(&path)?,
            dim: 72,
            ..Default::default()
        })
    }
    fn store(&mut self, layer: Layers) -> anyhow::Result<()> {
        let path = preferences::Preferences::path()?.with_file_name("pcb-layer-sets.json");
        self.store_at(&path, layer)
    }
    fn store_at(&mut self, path: &Path, layer: Layers) -> anyhow::Result<()> {
        let name = self.name.trim();
        anyhow::ensure!(
            !name.is_empty() && !PRESETS.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)),
            "Choose a name other than the built-in layer sets"
        );
        let parent = path.parent().unwrap();
        std::fs::create_dir_all(parent)?;
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.lock()?;
        let mut saved = read(path)?;
        saved.insert(name.into(), layer);
        let mut f = tempfile::NamedTempFile::new_in(parent)?;
        f.write_all(&serde_json::to_vec_pretty(&saved)?)?;
        f.as_file().sync_all()?;
        f.persist(path)?;
        self.entries = saved;
        Ok(())
    }
    pub(super) fn clear_project(&mut self) {
        self.previous = None;
    }
}
impl DesktopApp {
    fn layer_snapshot(&self) -> Layers {
        Layers {
            hidden: self.stack_ui.hidden,
            inner: if let Layer::Inner(n) = self.layer {
                Some(n)
            } else {
                None
            },
            top: self.view_top_copper,
            bottom: self.view_bottom_copper,
            active_bottom: self.layer == Layer::BottomCopper,
            mask: self.mask_visible,
            paste: self.paste_visible,
        }
    }
    fn apply_layers(&mut self, l: Layers) {
        self.view_top_copper = l.top;
        self.view_bottom_copper = l.bottom;
        self.mask_visible = l.mask;
        self.paste_visible = l.paste;
        self.stack_ui.hidden = l.hidden;
        self.layer = if let Some(n) = l.inner
            && self.board_layers().contains(&Layer::Inner(n))
        {
            Layer::Inner(n)
        } else if l.active_bottom {
            Layer::BottomCopper
        } else {
            Layer::TopCopper
        };
        self.pcb_ui.mode = LayerMode::Normal;
        self.pcb_ui.picker = None;
    }
    pub(super) fn layer_set_choices(&mut self, ui: &mut egui::Ui) {
        let current = self.layer_snapshot();
        let choices: Vec<_> = PRESETS
            .iter()
            .map(|(n, l)| (n.to_string(), *l))
            .chain(self.views.entries.clone())
            .collect();
        ui.add_enabled_ui(self.path.is_empty() && !self.dragging, |ui| {
            for (name, l) in choices {
                if ui.selectable_label(l == current, &name).clicked() {
                    self.views.previous.get_or_insert((
                        current,
                        self.pcb_ui.mode,
                        self.highlight_net,
                    ));
                    self.apply_layers(l);
                    ui.close();
                }
            }
            ui.separator();
            if ui
                .add_enabled(
                    self.views.previous.is_some(),
                    egui::Button::new("Restore Previous View"),
                )
                .clicked()
                && let Some((layers, mode, net)) = self.views.previous.take()
            {
                self.apply_layers(layers);
                self.pcb_ui.mode = mode;
                self.highlight_net = net;
                ui.close();
            }
        });
    }
    pub(super) fn layer_set_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Layer Set");
            let current = self.layer_snapshot();
            let name = self
                .views
                .entries
                .iter()
                .find(|(_, v)| **v == current)
                .map(|(n, _)| n.as_str())
                .or_else(|| PRESETS.iter().find(|(_, l)| *l == current).map(|(n, _)| *n))
                .unwrap_or("Custom")
                .to_string();
            ui.menu_button(name, |ui| self.layer_set_choices(ui));
        });
        ui.collapsing("Save Layer Set", |ui| {
            ui.text_edit_singleline(&mut self.views.name);
            if ui
                .add_enabled(
                    !self.views.name.trim().is_empty(),
                    egui::Button::new("Save Set"),
                )
                .clicked()
            {
                match self.views.store(self.layer_snapshot()) {
                    Ok(()) => self.status = format!("Saved layer set {}", self.views.name.trim()),
                    Err(e) => self.status = e.to_string(),
                }
            }
        });
        ui.add(egui::Slider::new(&mut self.views.dim, 0..=100).text("Net dimming %"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_layer_sets_merge_across_sessions_and_protect_builtins() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("pcb-layer-sets.json");
        let mut first = LayerSets {
            name: "Inspect".into(),
            ..Default::default()
        };
        let mut other = LayerSets {
            name: "Stencil".into(),
            ..Default::default()
        };
        first.store_at(&path, SIGNAL).unwrap();
        other.store_at(&path, PRESETS[0].1).unwrap();
        first.store_at(&path, PRESETS[3].1).unwrap();
        first.name = " all layers ".into();
        assert!(first.store_at(&path, SIGNAL).is_err());
        let result = read(&path).unwrap();
        assert_eq!(result.len(), 2);
        assert!(result["Inspect"] == PRESETS[3].1);
        assert!(result["Stencil"] == PRESETS[0].1);
    }
}
