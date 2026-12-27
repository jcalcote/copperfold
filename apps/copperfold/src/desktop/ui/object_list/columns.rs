use super::*;
use serde::{Deserialize, Serialize};

pub(super) const WIDTH: &str = "Width (mm)";
pub(super) type Col = &'static str;
pub(super) const KEYS: &[Col] = &[
    "Object",
    "Type",
    "Designator",
    "Value",
    "Name",
    WIDTH,
    "Layer",
    "Net",
    "Symbol",
    "Footprint",
    "Document",
    "Sheet",
    "X (mm)",
    "Y (mm)",
    "Rotation",
    "Hole (mm)",
    "Diameter (mm)",
    "Plating",
    "Length (mm)",
    "Vertices",
    "Width (µm)",
    "Locked",
    "Source",
    "Border (µm)",
    "ID",
];
impl Row {
    pub(super) fn field(&self, k: &str) -> Option<Field> {
        match (self.tab, self.kind, k) {
            (Tab::Pcb, "Track", WIDTH) => Some(Field::Width),
            (Tab::Schematic | Tab::Child(_), "Component", "Designator") => Some(Field::Designator),
            (Tab::Schematic | Tab::Child(_), "Component", "Value") => Some(Field::Value),
            (Tab::Schematic | Tab::Child(_), "Net Label", "Name") => Some(Field::Name),
            _ => None,
        }
    }
    pub(super) fn has(&self, k: &str) -> bool {
        matches!(
            k,
            "Object" | "Type" | "Document" | "X (mm)" | "Y (mm)" | "ID"
        ) || (self.designator.is_some() && k == "Designator")
            || self.fields.contains(&k)
    }
    pub(super) fn text(&self, k: &str) -> String {
        match k {
            "Object" => self.name.clone(),
            "Type" => self.kind.into(),
            "Document" => self.file.clone(),
            "Designator" => self.designator.clone().unwrap_or_default(),
            "X (mm)" => selection::width_mm(self.at.x),
            "Y (mm)" => selection::width_mm(self.at.y),
            "ID" => self.id.to_string(),
            _ => self
                .fields
                .iter()
                .position(|&f| f == k)
                .map(|i| self.values[i].clone())
                .unwrap_or_default(),
        }
    }
    pub(super) fn identity(&self) -> String {
        format!("{} · {} · {}", self.file, self.name, self.id)
    }
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
enum Mode {
    Automatic,
    Show,
    Hide,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Layout {
    order: Vec<(String, Mode)>,
    pub history: Vec<String>,
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            history: vec![],
            order: KEYS
                .iter()
                .map(|&key| {
                    (
                        key.into(),
                        match key {
                            "ID" => Mode::Hide,
                            _ => Mode::Automatic,
                        },
                    )
                })
                .collect(),
        }
    }
}
#[derive(Default)]
pub(super) struct Attributes {
    all: BTreeSet<Col>,
    common: BTreeSet<Col>,
    mixed: bool,
    multi: bool,
}
impl Attributes {
    pub fn new(rows: &[&Row], multi: bool) -> Self {
        let mut seen = HashSet::new();
        let kinds: Vec<_> = rows
            .iter()
            .filter(|r| seen.insert((r.kind, r.fields)))
            .collect();
        let mixed = kinds.len() > 1;
        let all = KEYS
            .iter()
            .copied()
            .filter(|k| kinds.iter().any(|r| r.has(k)))
            .collect();
        let common = KEYS
            .iter()
            .copied()
            .filter(|k| kinds.iter().all(|r| r.has(k)))
            .collect();
        Self {
            all,
            common,
            mixed,
            multi,
        }
    }
}
impl Layout {
    fn path(pcb: bool) -> anyhow::Result<std::path::PathBuf> {
        Ok(preferences::Preferences::path()?.with_file_name(if pcb {
            "pcb-list.json"
        } else {
            "sch-list.json"
        }))
    }
    fn valid(&self) -> bool {
        self.order.len() == KEYS.len()
            && self.history.len() <= 20
            && self.history.iter().all(|f| f.len() <= 4096)
            && KEYS.iter().all(|k| self.order.iter().any(|(n, _)| n == k))
    }
    pub fn load(pcb: bool) -> Self {
        Self::path(pcb)
            .ok()
            .filter(|p| p.metadata().is_ok_and(|m| m.len() < 600_000))
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .filter(Self::valid)
            .unwrap_or_default()
    }
    pub fn save(&self, pcb: bool) -> anyhow::Result<()> {
        let path = Self::path(pcb)?;
        let parent = path.parent().unwrap();
        std::fs::create_dir_all(parent)?;
        let mut f = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(&mut f, self)?;
        f.persist(path)?;
        Ok(())
    }
    fn move_to(&mut self, src: &str, dest: &str) {
        if let (Some(a), Some(b)) = (self.position(src), self.position(dest)) {
            let item = self.order.remove(a);
            self.order.insert(b, item);
        }
    }
    fn position(&self, k: &str) -> Option<usize> {
        self.order.iter().position(|(n, _)| n == k)
    }
    pub fn reorder(&mut self, src: Col, dest: Col) {
        self.move_to(src, dest);
    }
    pub fn visible(&self, attrs: &Attributes) -> Vec<Col> {
        let mut cols = Vec::new();
        for (key, mode) in &self.order {
            let Some(&k) = KEYS.iter().find(|&&k| k == key) else {
                continue;
            };
            if match mode {
                Mode::Show => true,
                Mode::Hide => false,
                Mode::Automatic => attrs.common.contains(k) && (k != "Document" || attrs.multi),
            } {
                cols.push(k);
            }
        }
        if !cols.iter().any(|k| matches!(*k, "Object" | "ID")) {
            cols.insert(0, "Object");
        }
        if attrs.multi && !cols.contains(&"Document") {
            cols.insert(1, "Document");
        }
        cols
    }
}
pub(super) struct Setup {
    pub layout: Layout,
    all: bool,
    selected: Col,
    visible: Col,
}
impl Setup {
    pub fn new(layout: Layout) -> Self {
        Self {
            layout,
            all: false,
            selected: "Object",
            visible: "Object",
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, attrs: &Attributes) {
        ui.heading("Columns Setup");
        ui.checkbox(&mut self.all, "Show All Attributes");
        let cols = self.layout.visible(attrs);
        let h = ui.ctx().content_rect().height().min(680.) * 0.5;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(235.);
                ui.strong("Available Columns");
                ui.label("Attribute                     Display Mode");
                egui::ScrollArea::vertical()
                    .id_salt("available")
                    .max_height(h)
                    .show(ui, |ui| {
                        for (key, mode) in &mut self.layout.order {
                            let k = *KEYS.iter().find(|&&k| k == key).unwrap();
                            if !self.all && !attrs.all.contains(k) {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                if ui
                                    .add_sized(
                                        [109., 18.],
                                        egui::Button::selectable(self.selected == k, k),
                                    )
                                    .clicked()
                                {
                                    self.selected = k;
                                }
                                egui::ComboBox::from_id_salt(k)
                                    .selected_text(format!("{mode:?}"))
                                    .width(105.)
                                    .show_ui(ui, |ui| {
                                        for v in [Mode::Automatic, Mode::Show, Mode::Hide] {
                                            ui.selectable_value(mode, v, format!("{v:?}"));
                                        }
                                    });
                            });
                        }
                    });
            });
            ui.vertical(|ui| {
                ui.set_width(160.);
                ui.strong("Visible Columns");
                egui::ScrollArea::vertical()
                    .id_salt("visible")
                    .max_height(h - 14.)
                    .show(ui, |ui| {
                        for &k in &cols {
                            ui.selectable_value(&mut self.visible, k, k);
                        }
                    });
                ui.horizontal(|ui| {
                    let i = cols.iter().position(|&k| k == self.visible);
                    for (label, to) in [
                        ("Up", i.and_then(|n| n.checked_sub(1))),
                        ("Down", i.map(|n| n + 1)),
                    ] {
                        let dest = to.and_then(|n| cols.get(n));
                        if ui
                            .add_enabled(dest.is_some(), egui::Button::new(label))
                            .clicked()
                        {
                            self.layout.move_to(self.visible, dest.unwrap());
                        }
                    }
                });
            });
        });
        if attrs.mixed {
            ui.label("Automatic shows attributes common to all displayed types.");
        }
        ui.label("Object or ID stays visible. Document is required across sheets.");
    }
    pub fn buttons(&mut self, ui: &mut egui::Ui) -> Option<bool> {
        let mut answer = None;
        ui.horizontal(|ui| {
            if ui.button("Default").clicked() {
                self.layout.order = Layout::default().order;
                self.all = false;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
                if ui.button("OK").clicked() {
                    answer = Some(true);
                }
            });
        });
        answer
    }
}
