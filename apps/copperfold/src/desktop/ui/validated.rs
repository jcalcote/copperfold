//! Session-local results of a successful validation. Every occurrence is
//! addressed by editable file plus optional compiled channel, never by name.
use super::*;
use eda_engine::{channels, connectivity};
use std::collections::BTreeMap;

#[derive(Clone, PartialEq)]
struct Hit {
    tab: Tab,
    channel: Option<Id>,
    sheet: String,
    object: Id,
    position: Point,
}
struct Entry {
    name: String,
    comment: String,
    hits: Vec<Hit>,
}
#[derive(Default)]
pub(super) struct Index {
    revision: Option<ProjectRevision>,
    parts: Vec<Entry>,
    nets: Vec<Entry>,
    filter: Vec<Hit>,
    grouping: Option<u8>,
    preference: u8,
}
impl Index {
    fn build(state: &ProjectState, revision: ProjectRevision) -> Self {
        let view = eda_engine::checks::validation_view(state);
        let visible = view.as_ref().map(|v| {
            v.schematic
                .components
                .iter()
                .map(|p| p.id)
                .collect::<HashSet<_>>()
        });
        let s = &state.schematic;
        let mut objects = HashMap::new();
        let mut parts = BTreeMap::<Id, Entry>::new();
        for sheet in &s.sheets {
            let tab = sheet.file.map_or(Tab::Schematic, |f| Tab::Child(f.0));
            let path = state
                .manifest
                .documents
                .iter()
                .find(|d| d.id == s.file_id(sheet))
                .map_or(&sheet.name, |d| &d.path);
            let views = channels::views(s, sheet.id);
            let base = s
                .instances(sheet.id)
                .find(|sym| sym.channel.is_none())
                .map(|sym| sym.id);
            let mut occurrences = vec![(None, path.clone())];
            for (channel, name) in views {
                if Some(channel) != base {
                    occurrences.push((Some(channel), format!("{path} · {name}")))
                }
            }
            for (channel, name) in occurrences {
                let physical = |id| channel.map_or(id, |ch| channels::scoped(ch, id));
                let mut record = |object, position| {
                    let hit = Hit {
                        tab,
                        channel,
                        sheet: name.clone(),
                        object,
                        position,
                    };
                    objects.insert(physical(object), hit.clone());
                    hit
                };
                for c in s.components.iter().filter(|c| c.sheet_id == sheet.id) {
                    if visible
                        .as_ref()
                        .is_some_and(|ids| !ids.contains(&physical(c.id)))
                    {
                        continue;
                    }
                    let hit = record(c.id, c.position);
                    let entry = parts.entry(c.physical_id()).or_insert_with(|| Entry {
                        name: c.designator.clone(),
                        comment: c.value.clone(),
                        hits: vec![],
                    });
                    entry.hits.push(hit);
                }
                for w in s.wires.iter().filter(|w| w.sheet_id == sheet.id) {
                    if let Some(&p) = w.vertices.first() {
                        record(w.id, p);
                    }
                }
                for l in s.labels.iter().filter(|l| l.sheet_id == sheet.id) {
                    record(l.id, l.position);
                }
                for j in s.junctions.iter().filter(|j| j.sheet_id == sheet.id) {
                    record(j.id, j.position);
                }
                for t in sheet
                    .ports
                    .iter()
                    .chain(sheet.symbols.iter().flat_map(|b| &b.entries))
                {
                    record(t.id, t.position);
                }
            }
        }
        let mut nets = vec![];
        for net in connectivity::compile(view.as_ref().unwrap_or(state)) {
            if net.names.is_empty() && !net.wired && net.pins.len() < 2 {
                continue;
            }
            let mut hits = net
                .drawing_ids
                .iter()
                .filter_map(|id| objects.get(id))
                .cloned()
                .collect::<Vec<_>>();
            for p in net.pins {
                if let Some(mut hit) = objects.get(&p.component_id).cloned() {
                    hit.position = p.position;
                    hits.push(hit)
                }
            }
            if hits.is_empty() {
                continue;
            }
            let name = if net.names.is_empty() {
                format!(
                    "Unnamed · {}",
                    hits[0].object.simple().to_string().get(..8).unwrap()
                )
            } else {
                net.names.join(" / ")
            };
            nets.push(Entry {
                name,
                comment: String::new(),
                hits,
            });
        }
        let mut parts: Vec<_> = parts.into_values().collect();
        parts.sort_by_cached_key(|e| e.name.to_lowercase());
        nets.sort_by_cached_key(|e| e.name.to_lowercase());
        Self {
            revision: Some(revision),
            parts,
            nets,
            ..Default::default()
        }
    }
}
fn menu(r: &egui::Response, group: &mut u8) {
    r.context_menu(|ui| {
        ui.menu_button("Component Grouping", |ui| {
            for (i, label) in ["Ungrouped", "Initial", "Comment", "Owner sheet"]
                .iter()
                .enumerate()
            {
                if ui.radio_value(group, i as u8, *label).clicked() {
                    ui.close();
                }
            }
        });
    });
}
fn entry(
    ui: &mut egui::Ui,
    e: &Entry,
    group: Option<&mut u8>,
    selected: &mut Option<(Vec<Hit>, usize)>,
) {
    let mut owners = vec![];
    for (i, h) in e.hits.iter().enumerate() {
        if !owners.iter().any(|&j: &usize| e.hits[j].sheet == h.sheet) {
            owners.push(i)
        }
    }
    let r = ui.selectable_label(
        false,
        format!(
            "{}  · {}",
            e.name,
            owners
                .iter()
                .map(|i| e.hits[*i].sheet.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    if r.double_clicked() {
        *selected = Some((e.hits.clone(), 0))
    }
    if let Some(g) = group {
        menu(&r, g)
    }
    if e.hits.len() > 1 {
        egui::CollapsingHeader::new(format!("{} matches", e.hits.len()))
            .default_open(false)
            .show(ui, |ui| {
                for (i, h) in e.hits.iter().enumerate() {
                    if ui
                        .small_button(format!(
                            "{}  · {}  ({}, {})",
                            i + 1,
                            h.sheet,
                            h.position.x,
                            h.position.y
                        ))
                        .clicked()
                    {
                        *selected = Some((e.hits.clone(), i))
                    }
                }
            });
    }
}
impl DesktopApp {
    pub(super) fn index_validation(&mut self, rev: ProjectRevision) {
        let Some(mut state) = self.state.clone() else {
            return;
        };
        if let Some(s) = &self.documents.full_schematic {
            state.schematic = s.clone();
        }
        self.documents.nav.validated = Index::build(&state, rev);
    }
    pub(super) fn validated_tree(&mut self, ui: &mut egui::Ui) {
        let f = self.preferences.files;
        if !f.components && !f.nets {
            return;
        }
        let index = &mut self.documents.nav.validated;
        if self.revision.is_none() || self.revision != index.revision {
            *index = Index::default();
            ui.weak("Validate Project to list components and nets");
            return;
        }
        if index.preference != f.grouping {
            index.grouping = None;
            index.preference = f.grouping;
        }
        let mut group = index.grouping.unwrap_or(f.grouping);
        let mut selected = None;
        if f.components {
            let mut groups = BTreeMap::<String, Vec<&Entry>>::new();
            for e in &index.parts {
                let key = match group {
                    1 => e
                        .name
                        .chars()
                        .next()
                        .unwrap_or('?')
                        .to_uppercase()
                        .to_string(),
                    2 => e.comment.clone(),
                    3 => e.hits[0].sheet.clone(),
                    _ => String::new(),
                };
                groups.entry(key).or_default().push(e);
            }
            let r = egui::CollapsingHeader::new(format!("Components ({})", index.parts.len()))
                .show(ui, |ui| {
                    for (name, list) in groups {
                        let mut rows = |ui: &mut egui::Ui| {
                            for e in &list {
                                ui.push_id(e.hits[0].object, |ui| {
                                    entry(ui, e, Some(&mut group), &mut selected)
                                });
                            }
                        };
                        if name.is_empty() {
                            rows(ui)
                        } else {
                            let r = egui::CollapsingHeader::new(format!("{name} ({})", list.len()))
                                .show(ui, rows);
                            menu(&r.header_response, &mut group);
                        }
                    }
                });
            menu(&r.header_response, &mut group);
            index.grouping = (group != f.grouping).then_some(group);
        }
        if f.nets {
            egui::CollapsingHeader::new(format!("Nets ({})", index.nets.len())).show(ui, |ui| {
                for (i, e) in index.nets.iter().enumerate() {
                    ui.push_id(i, |ui| entry(ui, e, None, &mut selected));
                }
            });
        }
        if let Some((hits, i)) = selected {
            let h = hits[i].clone();
            if self.activate(EditorView::Document(h.tab)) {
                self.show_owner();
                self.documents.hierarchy.compiled = h.channel;
                self.focused = Some((h.tab, h.position));
                self.documents.nav.validated.filter = hits;
            }
        }
    }
    pub(super) fn clear_validated(&mut self, ui: &mut egui::Ui) {
        let index = &mut self.documents.nav.validated;
        if !index.filter.is_empty()
            && self.revision == index.revision
            && ui.button("Clear Filter").clicked()
        {
            index.filter.clear();
            ui.close();
        }
    }
    pub(super) fn highlight_validated(
        &self,
        painter: &egui::Painter,
        view: &View,
        state: &ProjectState,
    ) {
        let index = &self.documents.nav.validated;
        if self.revision != index.revision || index.filter.is_empty() {
            return;
        }
        let Some(page) = state.schematic.sheets.first() else {
            return;
        };
        let tab = page.file.map_or(Tab::Schematic, |f| Tab::Child(f.0));
        let mut ids = HashSet::new();
        let base = self.documents.full_schematic.as_ref().and_then(|s| {
            s.instances(page.id)
                .find(|sym| sym.channel.is_none())
                .map(|sym| sym.id)
        });
        for h in &index.filter {
            if h.tab == tab
                && self
                    .documents
                    .hierarchy
                    .compiled
                    .is_none_or(|c| h.channel.or(base) == Some(c))
            {
                ids.insert(h.object);
                painter.circle_stroke(view.screen(h.position), 10., (4., Color32::GOLD));
            }
        }
        for w in &state.schematic.wires {
            if ids.contains(&w.id) {
                painter.add(egui::Shape::line(
                    w.vertices.iter().map(|p| view.screen(*p)).collect(),
                    (6., Color32::GOLD),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn insight_validation_matches_routed_sources() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj");
        let s = eda_format::project_io::load_project(&path).unwrap();
        let rev = ProjectRevision::new_session();
        let index = Index::build(&s, rev);
        assert_eq!(index.revision, Some(rev));
        assert_eq!(index.parts.len(), s.schematic.components.len());
        assert!(
            s.pcb
                .nets
                .iter()
                .all(|n| index.nets.iter().any(|e| e.name == n.name))
        );
        assert!(index.nets.iter().any(|e| e.hits.len() > 1));
    }
}
