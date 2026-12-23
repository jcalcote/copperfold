mod render;
use super::*;
use eda_format::{cfb, model_codec as codec};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(PartialEq)]
struct Item {
    name: String,
    data: Value,
    pts: Vec<Point>,
}
type Scene = BTreeMap<String, Item>;
fn scene(path: &Path, bytes: &[u8]) -> Result<Option<Scene>> {
    let Some(kind) = attachments::kind(path) else {
        return Ok(None);
    };
    if !matches!(
        kind,
        DocumentKind::Schematic
            | DocumentKind::Pcb
            | DocumentKind::SymbolLibrary
            | DocumentKind::FootprintLibrary
    ) {
        return Ok(None);
    }
    let doc = cfb::read_bytes(bytes)?;
    let value = match kind {
        DocumentKind::Schematic => serde_json::to_value(codec::decode_schematic(&doc)?)?,
        DocumentKind::Pcb => serde_json::to_value(codec::decode_pcb(&doc)?)?,
        DocumentKind::SymbolLibrary => serde_json::to_value(codec::decode_symbols(&doc)?)?,
        _ => serde_json::to_value(codec::decode_footprints(&doc)?)?,
    };
    fn insert(out: &mut Scene, key: String, mut data: Value) -> Result<()> {
        let name = ["designator", "number", "name", "text"]
            .iter()
            .filter_map(|k| data[*k].as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let mut pts = ["vertices", "outline", "points"]
            .iter()
            .find_map(|k| serde_json::from_value::<Vec<Point>>(data[*k].clone()).ok())
            .unwrap_or_default();
        if let Ok(p) = serde_json::from_value(data["position"].clone()) {
            pts.push(p);
        }
        if let Some(obj) = data.as_object_mut() {
            for (field, children) in obj.iter_mut() {
                if let Some(entries) = children.as_array_mut()
                    && entries.iter().all(|e| e["id"].is_string())
                {
                    for child in entries.drain(..) {
                        let id = child["id"].as_str().unwrap();
                        insert(out, format!("{key}/{field}/{id}"), child)?;
                    }
                }
            }
        }
        ensure!(
            out.insert(key, Item { name, data, pts }).is_none(),
            "Duplicate object identity"
        );
        Ok(())
    }
    let mut out = Scene::new();
    for (field, data) in value.as_object().context("Invalid design")? {
        if matches!(field.as_str(), "revision" | "id") {
            continue;
        }
        if let Some(a) = data.as_array()
            && a.iter().all(|e| e["id"].is_string())
        {
            for child in a {
                insert(
                    &mut out,
                    format!("{field}/{}", child["id"].as_str().unwrap()),
                    child.clone(),
                )?;
            }
        } else {
            insert(&mut out, format!("settings/{field}"), data.clone())?;
        }
    }
    Ok(Some(out))
}

#[derive(Default)]
pub(in crate::desktop::ui) struct Options(pub [bool; 3]);
impl Options {
    fn path(project: &Path) -> Result<PathBuf> {
        Ok(recovery::profile()?.join("Comparator").join(format!(
            "{}.json",
            recovery::digest(project.as_os_str().as_encoded_bytes())
        )))
    }
    pub(in crate::desktop::ui) fn load(project: &Path) -> Self {
        Self(
            Self::path(project)
                .ok()
                .and_then(|p| fs::read(p).ok())
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default(),
        )
    }
    fn save(&self, project: &Path) -> Result<()> {
        let p = Self::path(project)?;
        let folder = p.parent().unwrap();
        recovery::folder(folder)?;
        recovery::safe(&p)?;
        let file = tempfile::NamedTempFile::new_in(folder)?;
        serde_json::to_writer(&file, &self.0)?;
        file.as_file().sync_all()?;
        file.persist(p)?;
        Ok(())
    }
    pub(in crate::desktop::ui) fn ui(&mut self, ui: &mut egui::Ui, project: &Path) -> Result<()> {
        let before = self.0;
        ui.heading("Comparator");
        ui.label("Physical Differences · saved immediately for this project on this computer");
        for (value, label) in self
            .0
            .iter_mut()
            .zip(["Additions", "Modifications", "Deletions"])
        {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.radio_value(value, false, "Find");
                ui.radio_value(value, true, "Ignore");
            });
        }
        if self.0 != before
            && let Err(e) = self.save(project)
        {
            self.0 = before;
            return Err(e);
        }
        Ok(())
    }
}
const COLORS: [Color32; 3] = [
    Color32::from_rgb(248, 127, 184),
    Color32::LIGHT_GREEN,
    Color32::LIGHT_BLUE,
];
const MARKS: [&str; 3] = ["+", "Δ", "−"];
struct Line(Option<usize>, [Option<usize>; 2]);
fn align(a: &[String], b: &[String]) -> Result<Vec<Line>> {
    ensure!(
        a.len().saturating_mul(b.len()) <= 8_000_000,
        "Too many lines for text comparison"
    );
    let width = b.len() + 1;
    let mut scores = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            let k = i * width + j;
            scores[k] = if a[i] == b[j] {
                1 + scores[k + 1 + width]
            } else {
                scores[k + 1].max(scores[k + width])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut lines = vec![];
    while i < a.len() || j < b.len() {
        let (l, r) = (i, j);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                break;
            }
            let k = i * width + j;
            if i == a.len() || (j < b.len() && scores[k + 1] > scores[k + width]) {
                j += 1;
            } else {
                i += 1;
            }
        }
        for n in 0..(i - l).max(j - r) {
            lines.push(Line(
                Some(if l + n >= i {
                    0
                } else if r + n >= j {
                    2
                } else {
                    1
                }),
                [(l + n < i).then_some(l + n), (r + n < j).then_some(r + n)],
            ));
        }
        if i < a.len() {
            lines.push(Line(None, [Some(i), Some(j)]));
            i += 1;
            j += 1;
        }
    }
    Ok(lines)
}
pub(super) struct Comparison {
    names: Vec<String>,
    scenes: Vec<Scene>,
    visual: Vec<render::Visual>,
    definition: String,
    items: Vec<(String, usize)>,
    ignored: usize,
    text: Vec<Vec<String>>,
    lines: Vec<Line>,
    selected: Option<String>,
    cursor: usize,
    scroll: bool,
    show: [bool; 2],
    dim: u8,
}
impl Comparison {
    pub fn new(
        files: Vec<(PathBuf, String, Vec<u8>)>,
        options: &Options,
        dim: u8,
        owners: &[Option<&ProjectState>],
    ) -> Result<Self> {
        let mut c = Self {
            names: vec![],
            scenes: vec![],
            visual: vec![],
            definition: String::new(),
            items: vec![],
            ignored: 0,
            text: vec![],
            lines: vec![],
            selected: None,
            cursor: 0,
            scroll: false,
            show: [true; 2],
            dim,
        };
        for (path, title, bytes) in files {
            c.names.push(title);
            if let Some(mut view) = scene(&path, &bytes)? {
                c.visual.push(render::resolve(
                    &path,
                    &bytes,
                    owners.get(c.scenes.len()).copied().flatten(),
                    &mut view,
                    c.names.last_mut().unwrap(),
                )?);
                c.scenes.push(view);
            } else {
                let value =
                    std::str::from_utf8(&bytes).context("Expected text or a native design")?;
                ensure!(!value.contains('\0'), "Unsupported binary content");
                c.text
                    .push(value.split_inclusive('\n').map(String::from).collect());
            }
        }
        ensure!(
            c.text.is_empty() || c.scenes.is_empty(),
            "Choose two versions of the same type"
        );
        if c.text.len() == 2 {
            c.lines = align(&c.text[0], &c.text[1])?;
        }
        if c.scenes.len() == 2 {
            let (a, b) = (&c.scenes[0], &c.scenes[1]);
            for key in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
                if a.get(key) == b.get(key) {
                    continue;
                }
                let kind = if !a.contains_key(key) {
                    0
                } else if !b.contains_key(key) {
                    2
                } else {
                    1
                };
                if options.0[kind] {
                    c.ignored += 1;
                } else {
                    c.items.push((key.clone(), kind));
                }
            }
        }
        Ok(c)
    }
    fn text(&mut self, ui: &mut egui::Ui) {
        if self.text.len() == 1 {
            egui::ScrollArea::both().show(ui, |ui| ui.monospace(self.text[0].concat()));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let mut counts = [0; 3];
            for line in &self.lines {
                if let Some(k) = line.0 {
                    counts[k] += 1;
                }
            }
            for (k, title) in ["+ Added", "Δ Changed", "− Deleted"].iter().enumerate() {
                ui.colored_label(COLORS[k], format!("{title} {}", counts[k]));
            }
            if counts == [0; 3] {
                ui.strong("Identical");
            }
            if ui.button("Previous Difference").clicked()
                && let Some(n) = (0..self.cursor).rev().find(|&i| self.lines[i].0.is_some())
            {
                self.cursor = n;
                self.scroll = true;
            }
            if ui.button("Next Difference").clicked()
                && let Some(n) =
                    (self.cursor + 1..self.lines.len()).find(|&i| self.lines[i].0.is_some())
            {
                self.cursor = n;
                self.scroll = true;
            }
            if ui.button("Top").clicked() {
                self.cursor = 0;
                self.scroll = true;
            }
        });
        let width = ui.available_width() * 0.48;
        egui::ScrollArea::both().show(ui, |ui| {
            for (row, line) in self.lines.iter().enumerate() {
                let r = ui.horizontal(|ui| {
                    for (s, idx) in line.1.iter().enumerate() {
                        let text = idx.map_or_else(String::new, |i| {
                            format!(
                                "{:4} {} {}",
                                i + 1,
                                line.0.map_or(" ", |k| MARKS[k]),
                                self.text[s][i].trim_end_matches(['\r', '\n'])
                            )
                        });
                        let label = egui::RichText::new(text)
                            .monospace()
                            .color(line.0.map_or(ui.visuals().text_color(), |i| COLORS[i]));
                        if ui
                            .add_sized(
                                [width, 18.],
                                egui::Button::selectable(self.cursor == row, label)
                                    .wrap_mode(egui::TextWrapMode::Extend),
                            )
                            .clicked()
                        {
                            self.cursor = row;
                        }
                    }
                });
                if self.scroll && self.cursor == row {
                    r.response.scroll_to_me(Some(egui::Align::Center));
                    self.scroll = false;
                }
            }
        });
    }
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.small("Read only");
        ui.columns(self.names.len(), |cols| {
            for (ui, name) in cols.iter_mut().zip(&self.names) {
                ui.label(name);
            }
        });
        if !self.text.is_empty() {
            self.text(ui);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if self.scenes.len() == 2 {
                if self.items.is_empty() {
                    ui.strong(if self.ignored > 0 {
                        "Only ignored changes"
                    } else {
                        "Identical"
                    });
                }
                ui.label(format!(
                    "{} differences · {} ignored",
                    self.items.len(),
                    self.ignored
                ));
                ui.checkbox(&mut self.show[0], "Left");
                ui.checkbox(&mut self.show[1], "Right");
            }
            ui.add(egui::Slider::new(&mut self.dim, 0..=100).text("Dimming %"));
            if ui.button("Fit All").clicked() {
                self.selected = None;
            }
        });
        let mut select = None;
        if !self.items.is_empty() {
            egui::ScrollArea::vertical()
                .id_salt("objects")
                .max_height(145.)
                .show(ui, |ui| {
                    for key in self
                        .items
                        .iter()
                        .map(|(key, _)| key.split('/').next().unwrap())
                        .collect::<BTreeSet<_>>()
                    {
                        if ui
                            .selectable_label(
                                self.selected.as_deref() == Some(key),
                                format!("− {key}"),
                            )
                            .clicked()
                        {
                            select = Some(key.to_owned());
                        }
                        for (id, k) in self
                            .items
                            .iter()
                            .filter(|(id, _)| id.starts_with(&format!("{key}/")))
                        {
                            let item = self.scenes.iter().find_map(|s| s.get(id)).unwrap();
                            let changed = if *k == 1 {
                                let a = &self.scenes[0][id].data;
                                let b = &self.scenes[1][id].data;
                                a.as_object()
                                    .into_iter()
                                    .chain(b.as_object())
                                    .flat_map(|o| o.keys())
                                    .filter(|k| a[*k] != b[*k])
                                    .map(String::as_str)
                                    .collect::<BTreeSet<_>>()
                                    .into_iter()
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            } else {
                                String::new()
                            };
                            let text =
                                format!("      {} {} · {} · {}", MARKS[*k], item.name, changed, id);
                            if ui
                                .selectable_label(
                                    self.selected.as_ref() == Some(id),
                                    egui::RichText::new(text).color(COLORS[*k]),
                                )
                                .clicked()
                            {
                                select = Some(id.clone());
                            }
                        }
                    }
                });
        }
        if select.is_some() {
            self.selected = select;
            self.show = [true; 2];
        }
        let definitions = self
            .scenes
            .iter()
            .flat_map(|scene| scene.iter())
            .filter(|(k, _)| {
                (k.starts_with("symbols/") || k.starts_with("footprints/"))
                    && k.matches('/').count() == 1
            })
            .map(|(k, v)| (k.clone(), v.name.clone()))
            .collect::<BTreeMap<_, _>>();
        if let Some((first, _)) = definitions.first_key_value() {
            if self.definition.is_empty() {
                self.definition.clone_from(first);
            }
            if let Some(key) = &self.selected
                && let Some(id) = definitions.keys().find(|id| key.starts_with(*id))
            {
                self.definition.clone_from(id);
            }
            egui::ComboBox::from_label("Library definition")
                .selected_text(&definitions[&self.definition])
                .show_ui(ui, |ui| {
                    for (key, name) in &definitions {
                        if ui
                            .selectable_value(&mut self.definition, key.clone(), name)
                            .clicked()
                        {
                            self.selected = None;
                        }
                    }
                });
        }
        ui.columns(self.scenes.len(), |cols| {
            for (i, (ui, scene)) in cols.iter_mut().zip(&self.scenes).enumerate() {
                if !self.show[i] {
                    continue;
                }
                let visible =
                    |key: &str| self.definition.is_empty() || key.starts_with(&self.definition);
                if let Some(key) = self.selected.as_ref().filter(|s| s.contains('/')) {
                    let summary = scene.get(key).map_or_else(
                        || "Object absent".to_string(),
                        |item| {
                            let other = self.scenes.get(1 - i).and_then(|s| s.get(key));
                            let fields = item
                                .data
                                .as_object()
                                .into_iter()
                                .flat_map(|m| m.iter())
                                .filter(|(k, v)| other.is_none_or(|o| o.data[*k] != **v))
                                .map(|(k, v)| format!("{k} = {v}"))
                                .collect::<Vec<_>>()
                                .join(" · ");
                            if fields.is_empty() {
                                item.data.to_string()
                            } else {
                                fields
                            }
                        },
                    );
                    let label = if i == 0 { "Before" } else { "After" };
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("{label}   {summary}"))
                                .color(Color32::GOLD),
                        )
                        .truncate(),
                    )
                    .on_hover_text(summary);
                }
                let selected = |key: &str| {
                    self.selected.as_ref().is_some_and(|s| {
                        key == s
                            || key.starts_with(&format!("{s}/"))
                                && (s.contains('/') || self.items.iter().any(|(k, _)| k == key))
                    })
                };
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(
                        ui.available_width(),
                        ui.available_height().clamp(160., 380.) - 60.,
                    ),
                    Sense::hover(),
                );
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 2., Color32::from_rgb(19, 28, 39));
                let bounds = |focus: bool| {
                    scene
                        .iter()
                        .filter(|(key, _)| visible(key) && (!focus || selected(key)))
                        .flat_map(|(_, v)| &v.pts)
                        .fold(Rect::NOTHING, |mut r, p| {
                            r.extend_with(Pos2::new(p.x as f32, p.y as f32));
                            r
                        })
                };
                let mut fit = bounds(true);
                if !fit.is_finite() {
                    fit = bounds(false);
                }
                if !fit.is_finite() {
                    fit = Rect::from_center_size(Pos2::ZERO, Vec2::ZERO);
                }
                let span = if self.visual[i].symbols.is_empty() {
                    7.
                } else {
                    26.
                } * NATIVE_PER_MM;
                let scale = ((rect.width() - 46.).max(1.) / fit.width().max(span))
                    .min((rect.height() - 46.).max(1.) / fit.height().max(span));
                let view = View {
                    pcb_origin: None,
                    rect,
                    camera: Camera {
                        vertical: 1.,
                        center: fit.center().to_vec2() / NATIVE_PER_MM,
                        scale: scale * NATIVE_PER_MM,
                    },
                };
                let project = |p: &Point| view.screen(*p);
                for focus in [false, true] {
                    for (key, v) in scene.iter().filter(|(k, _)| {
                        visible(k) && selected(k) == focus && !scene[*k].pts.is_empty()
                    }) {
                        let color = if focus {
                            Color32::GOLD
                        } else {
                            Color32::LIGHT_BLUE.gamma_multiply(if self.selected.is_some() {
                                (1. - self.dim as f32 / 100.).max(0.25)
                            } else {
                                1.
                            })
                        };
                        if self.visual[i].paint(key, &painter, &view, color)
                            || (!focus
                                && (key.starts_with("bindings/")
                                    || key.contains("/pins/")
                                    || key.starts_with("symbols/") && key.matches('/').count() > 1))
                        {
                            continue;
                        }
                        let pos = project(&v.pts[0]);
                        if focus && (key.starts_with("bindings/") || key.contains("/pins/")) {
                            painter.circle_stroke(pos, 6., Stroke::new(2., color));
                        }
                        if v.pts.len() == 1 {
                            painter.circle_filled(pos, if focus { 5. } else { 2.5 }, color);
                        } else {
                            painter.add(egui::Shape::line(
                                v.pts.iter().map(project).collect(),
                                Stroke::new(if focus { 3. } else { 1. }, color),
                            ));
                        }
                        if !v.name.is_empty() {
                            painter.text(
                                pos,
                                egui::Align2::LEFT_BOTTOM,
                                &v.name,
                                egui::FontId::monospace(11.),
                                color,
                            );
                        }
                    }
                }
                if let Some(key) = &self.selected
                    && key.contains('/')
                {
                    if let Some(item) = scene.get(key) {
                        egui::ScrollArea::vertical()
                            .id_salt(("props", i))
                            .max_height(90.)
                            .show(ui, |ui| ui.monospace(item.data.to_string()));
                    } else {
                        ui.label("Object absent on this side");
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
    fn aligned_context_preserves_numbers_after_unequal_hunks() -> Result<()> {
        let mut a = vec!["gone".into(), "anchor".into(), "blue".into(), "pink".into()];
        let mut b = vec![
            "anchor".into(),
            "green".into(),
            "yellow".into(),
            "insert".into(),
        ];
        for i in 0..100 {
            a.push(format!("line {i}"));
            b.push(format!("line {i}"));
        }
        let rows = align(&a, &b)?;
        assert_eq!(
            rows.iter().filter_map(|r| r.0).collect::<Vec<_>>(),
            [2, 1, 1, 0]
        );
        assert_eq!(rows.last().unwrap().1, [Some(103), Some(103)]);
        Ok(())
    }
    #[test]
    fn designs_compare_objects_and_honor_ignore() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut state = project_io::load_project(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )?;
        let project = temp.path().join("Design.edaproj");
        project_io::save_all(&project, &state)?;
        let saved = state.clone();
        state.schematic.wires[0].vertices[0].x += 500;
        let binding = &state.schematic.bindings[0];
        state
            .schematic
            .components
            .iter_mut()
            .find(|c| c.id == binding.component_id)
            .unwrap()
            .position
            .x += 500;
        Options([true, false, true]).save(&project)?;
        assert_eq!(Options::load(&project).0, [true, false, true]);
        state.symbols.symbols[0].pins[0].name.push('x');
        state.footprints.footprints[0].pads[0].position.x += 500;
        state.pcb.tracks[0].vertices[0].x += 500;
        state.pcb.pads[0].assembly_accessible = !state.pcb.pads[0].assembly_accessible;
        for d in &saved.manifest.documents {
            let path = project.with_file_name(&d.path);
            let key = match d.kind {
                DocumentKind::Schematic => "wires/",
                DocumentKind::Pcb => "pads/",
                DocumentKind::SymbolLibrary => "/pins/",
                DocumentKind::FootprintLibrary => "/pads/",
                _ => continue,
            };
            let left = (path.clone(), "Before".into(), fs::read(&path)?);
            let right = (
                path.clone(),
                "After".into(),
                project_io::snapshot_bytes(&project, &state, d, &saved.manifest)?,
            );
            let mut diff = Comparison::new(
                vec![left.clone(), right.clone()],
                &Options::default(),
                50,
                &[Some(&saved), Some(&state)],
            )?;
            assert!(
                diff.items
                    .iter()
                    .any(|(k, kind)| *kind == 1 && k.contains(key)),
                "{key} {:?}",
                diff.items
            );
            if d.kind == DocumentKind::Schematic {
                let key = format!("bindings/{}", binding.id);
                assert!(diff.items.iter().any(|(k, _)| k == &key));
                assert_ne!(diff.scenes[0][&key].pts, diff.scenes[1][&key].pts);
                assert_eq!(
                    diff.visual[0].symbols.len(),
                    saved.schematic.components.len()
                );
                assert!(diff.scenes[0][&key].data["connection"].is_object());
            }
            if d.kind == DocumentKind::SymbolLibrary {
                assert_eq!(diff.visual[0].symbols.len(), saved.symbols.symbols.len());
            }
            if d.kind == DocumentKind::FootprintLibrary {
                assert!(!diff.visual[0].pads.is_empty());
            }
            if d.kind == DocumentKind::Pcb {
                assert_eq!(diff.visual[0].pads.len(), saved.pcb.pads.len());
                assert!(diff.items.iter().any(|(key, _)| key.starts_with("pads/")
                    && diff.scenes[0][key].data["land"] != diff.scenes[1][key].data["land"]));
                assert!(diff.items.iter().any(|(k, _)| k.starts_with("tracks/")));
            }
            // Require painted gold geometry on *each* side, excluding text and tree labels.
            let ctx = egui::Context::default();
            for (id, _) in diff.items.clone() {
                diff.selected = Some(id.clone());
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(960., 720.))),
                        ..Default::default()
                    },
                    |ui| diff.ui(ui),
                );
                output.textures_delta.clear();
                let mut found = [false; 2];
                for clipped in output.shapes {
                    if matches!(clipped.shape, egui::Shape::Text(_)) {
                        continue;
                    }
                    let side = usize::from(clipped.clip_rect.center().x > 480.);
                    if ctx.tessellate(vec![clipped],1.).iter().any(|p|matches!(&p.primitive,egui::epaint::Primitive::Mesh(m) if m.vertices.iter().any(|v|v.color==Color32::GOLD))){
                        found[side]=true;
                    }
                }
                assert_eq!(found, [true, true], "{id}");
            }
            let ignore = Comparison::new(
                vec![left.clone(), right],
                &Options([true; 3]),
                50,
                &[Some(&saved), Some(&state)],
            )?;
            assert!(ignore.items.is_empty() && ignore.ignored > 0);
            assert_eq!(fs::read(path)?, left.2);
        }
        Ok(())
    }
}
