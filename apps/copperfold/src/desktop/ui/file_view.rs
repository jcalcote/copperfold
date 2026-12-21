use super::*;
use navigation::{EditorView::*, Member};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Options {
    position: bool,
    pub paths: bool,
    pub vcs: bool,
    pub hierarchy: bool,
    folders: bool,
    group: u8,
    pub sort: u8,
    expansion: u8,
    pub components: bool,
    pub nets: bool,
    pub grouping: u8,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            position: false,
            paths: true,
            vcs: true,
            hierarchy: true,
            folders: false,
            group: 3,
            sort: 0,
            expansion: 3,
            components: false,
            nets: false,
            grouping: 1,
        }
    }
}
pub(super) fn grouping(ui: &mut egui::Ui, value: &mut u8) {
    choose(
        ui,
        "Component Grouping",
        value,
        &["Ungrouped", "Initial", "Comment", "Owner sheet"],
    );
}
fn choose(ui: &mut egui::Ui, name: &str, value: &mut u8, values: &[&str]) {
    egui::ComboBox::from_label(name)
        .selected_text(*values.get(*value as usize).unwrap_or(&"Choose"))
        .show_ui(ui, |ui| {
            for (i, label) in values.iter().enumerate() {
                ui.selectable_value(value, i as u8, *label);
            }
        });
}
impl Options {
    pub fn controls(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.position, "Show project position");
        ui.checkbox(&mut self.paths, "Show full path hints");
        ui.checkbox(&mut self.vcs, "Show VCS status");
        ui.add_enabled(
            false,
            egui::Checkbox::new(&mut false, "Automatic sheet numbers"),
        );
        ui.small("Project sheet numbering is not available yet.");
        ui.checkbox(&mut self.hierarchy, "Show Project Structure");
        ui.checkbox(&mut self.folders, "Show Document Structure");
        choose(
            ui,
            "Document grouping",
            &mut self.group,
            &["None", "Class", "Type", "Classic"],
        );
        choose(
            ui,
            "Sort",
            &mut self.sort,
            &[
                "Project order (ascending)",
                "Project order (descending)",
                "Alphabetical (A to Z)",
                "Alphabetical (Z to A)",
                "Open first",
                "Modified first",
                "VCS status (A to Z)",
                "Closed first",
                "Unmodified first",
                "VCS status (Z to A)",
                "Open / modified first",
                "Open / modified last",
            ],
        );
        choose(
            ui,
            "On startup",
            &mut self.expansion,
            &[
                "Contracted",
                "Projects only",
                "Source only",
                "Fully expanded",
            ],
        );
        ui.checkbox(&mut self.components, "Show Components");
        ui.checkbox(&mut self.nets, "Show Nets");
        grouping(ui, &mut self.grouping);
    }
}
impl DesktopApp {
    pub(super) fn project_header(&mut self, ui: &mut egui::Ui) -> bool {
        let id = ui.make_persistent_id(("expanded", self.session()));
        let mut expanded = ui
            .data(|d| d.get_temp(id))
            .unwrap_or(self.preferences.files.expansion != 0);
        ui.horizontal(|ui| {
            if ui.small_button(if expanded { "−" } else { "+" }).clicked() {
                expanded = !expanded
            }
            let (area, icon) = ui.allocate_exact_size(egui::vec2(21., 18.), egui::Sense::hover());
            let folder = area.shrink(2.);
            let color = if icon.hovered() {
                Color32::GOLD
            } else {
                Color32::from_rgb(224, 166, 69)
            };
            ui.painter().rect_filled(
                Rect::from_min_size(folder.min, egui::vec2(8., 5.)),
                1.,
                color,
            );
            ui.painter().rect_filled(
                Rect::from_min_max(folder.min + egui::vec2(0., 3.), folder.max),
                1.,
                color,
            );
            if self.preferences.previews[0]
                && let Some(v) = self.insight(&icon, icon.rect, None)
            {
                self.activate_row(v);
            } else if !self.preferences.previews[0] {
                icon.on_hover_text("Project");
            }
            ui.strong("File View");
        });
        ui.data_mut(|d| d.insert_temp(id, expanded));
        expanded || !self.documents.nav.search.is_empty()
    }
    pub(super) fn decorate(&self, id: Id, path: &str, label: &mut String) {
        let f = self.preferences.files;
        if f.position
            && let Some(i) = self.documents.nav.insight.positions.get(&id)
        {
            label.insert_str(0, &format!("{i}  "));
        }
        if f.vcs {
            label.push_str(&format!("  [{}]", self.git.badge(path)))
        }
    }
    pub(super) fn parent_name(&self, id: Id) -> Option<&str> {
        let s = self.state.as_ref()?;
        let index = &self.documents.nav.insight;
        let parent = *index.parents.get(&id)?;
        let tab = if self.document_id(Tab::Schematic) == Some(parent) {
            Tab::Schematic
        } else {
            Tab::Child(parent)
        };
        Some(&index.member(s, Document(tab))?.path)
    }
    fn folders(&self, m: &Member) -> Vec<String> {
        let f = self.preferences.files;
        let (class, kind) = match m.view {
            Document(Tab::Symbols) => ("Libraries", "Schematic Libraries"),
            Document(Tab::Footprints) => ("Libraries", "PCB Libraries"),
            Document(Tab::OutputJob) => ("Settings", "Output Job Files"),
            Constraint(_) => ("Settings", "Constraints"),
            Document(Tab::Drawing(_)) if f.group != 3 => ("Documentation", "Draftsman Documents"),
            Free(_) => {
                let ext = m
                    .name
                    .rsplit_once('.')
                    .map_or("", |(_, e)| e)
                    .to_lowercase();
                let class = if f.group == 3 {
                    "Attachments"
                } else if matches!(ext.as_str(), "pdf" | "md" | "txt" | "doc" | "docx" | "html") {
                    "Documentation"
                } else {
                    "Other"
                };
                let mut out = if f.group == 0 {
                    vec![]
                } else {
                    vec![class.to_owned()]
                };
                if f.group == 2 {
                    out.push(format!("{} Files", ext.to_uppercase()))
                }
                self.path_folders(m, &mut out);
                return out;
            }
            _ => ("Source Documents", m.view.kind()),
        };
        let mut out = if f.group == 0 {
            vec![]
        } else {
            vec![class.to_owned()]
        };
        if f.group == 2 || f.group == 3 && (class == "Libraries" || kind == "Output Job Files") {
            out.push(kind.to_owned())
        }
        if f.hierarchy && f.group != 3 && matches!(m.view,Document(t) if t.is_schematic()) {
            let mut parent = m.id;
            let mut ancestors = vec![];
            while let Some(name) = self.parent_name(parent) {
                if ancestors.len() >= 64 {
                    break;
                }
                ancestors.push(format!("From {name}"));
                parent = self.documents.nav.insight.parents[&parent];
            }
            out.extend(ancestors.into_iter().rev());
        }
        self.path_folders(m, &mut out);
        out
    }
    fn path_folders(&self, m: &Member, out: &mut Vec<String>) {
        if self.preferences.files.folders
            && let Some((folder, _)) = m.name.rsplit_once('/')
        {
            out.extend(folder.splitn(32, '/').map(|s| format!("{s}/")));
        }
    }
    pub(super) fn member_tree(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.state else { return };
        let mut items = self.members();
        items.extend(s.manifest.attachments.iter().map(|(&id, n)| Member {
            id,
            view: Free(id),
            name: n.clone(),
        }));
        items.sort_by_key(|m| {
            self.documents
                .nav
                .insight
                .display
                .get(&m.id)
                .copied()
                .unwrap_or(usize::MAX)
        });
        let f = self.preferences.files;
        let open = self
            .documents
            .nav
            .order
            .iter()
            .copied()
            .collect::<HashSet<_>>();
        match f.sort {
            1 => items.reverse(),
            2 => items.sort_by_cached_key(|m| m.name.to_lowercase()),
            3 => items.sort_by_cached_key(|m| std::cmp::Reverse(m.name.to_lowercase())),
            4..=11 => items.sort_by_cached_key(|m| {
                status_key(
                    f.sort,
                    open.contains(&m.view),
                    self.documents.dirty.contains(&m.id),
                    self.git.badge(&m.name),
                )
            }),
            _ => {}
        }
        let search = self.documents.nav.search.trim().to_lowercase();
        let mut root = Folder::default();
        if f.group == 3 {
            root.child("Source Documents");
            root.child("Settings");
        }
        for m in items {
            let mut folder = &mut root;
            for name in self.folders(&m) {
                folder = folder.child(&name)
            }
            folder.rows.push(m);
        }
        self.folder(ui, &root, &search, true);
        let generated = self
            .documents
            .nav
            .generated
            .iter()
            .filter(|p| p.to_string_lossy().to_lowercase().contains(&search))
            .collect::<Vec<_>>();
        if !generated.is_empty() {
            navigation::header("Generated", &search)
                .default_open(f.expansion == 3)
                .show(ui, |ui| {
                    for path in generated {
                        let label = path.file_name().unwrap_or_default().to_string_lossy();
                        let r = ui
                            .horizontal(|ui| {
                                let (area, _) = ui.allocate_exact_size(
                                    egui::vec2(12., 12.),
                                    egui::Sense::hover(),
                                );
                                ui.painter().arrow(
                                    area.left_bottom(),
                                    egui::vec2(10., -10.),
                                    (1., ui.visuals().text_color()),
                                );
                                ui.weak(label);
                            })
                            .response;
                        if f.paths {
                            r.on_hover_text(path.display().to_string());
                        }
                    }
                });
        }
        if self.free.active.is_none()
            && search.is_empty()
            && self.state.as_ref().is_some_and(|s| {
                s.active_bom.is_none()
                    && !self
                        .documents
                        .full_schematic
                        .as_ref()
                        .unwrap_or(&s.schematic)
                        .components
                        .is_empty()
            })
        {
            ui.horizontal(|ui| {
                ui.label("ActiveBOM");
                if ui.button("+ Create").clicked() {
                    self.new_bom();
                    self.show_owner();
                }
            });
        }
    }
    fn folder(&mut self, ui: &mut egui::Ui, folder: &Folder, search: &str, source: bool) {
        for (title, child) in &folder.children {
            let mut items = vec![];
            child.collect(&mut items);
            if !search.is_empty() && !items.iter().any(|m| visible(m, search)) {
                continue;
            }
            let parent = self.begin_group(ui, title, search);
            let expansion = self.preferences.files.expansion;
            let source = source
                && !matches!(
                    title.as_str(),
                    "Settings" | "Libraries" | "Other" | "Documentation" | "Attachments"
                );
            let row = navigation::header(title, search)
                .default_open(expansion == 3 || source && expansion == 2)
                .show(ui, |ui| self.folder(ui, child, search, source))
                .header_response;
            self.end_group(&row, parent);
            if !items.is_empty() {
                self.folder_menu(&row, &items);
            }
        }
        for m in folder.rows.iter().filter(|m| visible(m, search)) {
            match m.view {
                Document(t) => self.document_entry(ui, t, m),
                Free(id) => self.attachment_entry(ui, id, &m.name),
                _ => {
                    let response = self.member_row(
                        ui,
                        m.view,
                        if self.flow.dirty(0) {
                            "Constraints *"
                        } else {
                            "Constraints"
                        }
                        .into(),
                    );
                    membership::context(&response, |ui| {
                        self.member_actions(ui, m.view);
                        rename::buttons(ui, Some("Constraints are part of the project file."));
                    });
                }
            }
        }
    }
}
fn visible(m: &Member, search: &str) -> bool {
    format!(
        "{} {}",
        m.name,
        if matches!(m.view, Free(_)) {
            "attachment"
        } else {
            m.view.kind()
        }
    )
    .to_lowercase()
    .contains(search)
}
#[derive(Default)]
struct Folder {
    children: Vec<(String, Folder)>,
    rows: Vec<Member>,
}
impl Folder {
    fn child(&mut self, name: &str) -> &mut Self {
        let i = self
            .children
            .iter()
            .position(|(n, _)| n == name)
            .unwrap_or_else(|| {
                self.children.push((name.into(), Self::default()));
                self.children.len() - 1
            });
        &mut self.children[i].1
    }
    fn collect(&self, out: &mut Vec<Member>) {
        out.extend(self.rows.iter().cloned());
        for (_, child) in &self.children {
            child.collect(out)
        }
    }
}

// The secondary key is constant except for the combined sort. Stable
// sorting keeps equal states in manual project order in either direction.
fn status_key(
    sort: u8,
    open: bool,
    modified: bool,
    vcs: &'static str,
) -> (bool, bool, &'static str, std::cmp::Reverse<&'static str>) {
    use std::cmp::Reverse;
    let (a, b) = match sort {
        4 => (!open, false),
        7 => (open, false),
        5 => (!modified, false),
        8 => (modified, false),
        10 => (!open, !modified),
        11 => (open, modified),
        _ => (false, false),
    };
    (
        a,
        b,
        if sort == 6 { vcs } else { "" },
        Reverse(if sort == 9 { vcs } else { "" }),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn insight_status_direction_and_stable_ties() {
        for (asc, desc) in [(4, 7), (5, 8), (6, 9), (10, 11)] {
            let a = |mode| status_key(mode, true, true, "Conflict");
            let b = |mode| status_key(mode, false, false, "Modified");
            assert!(a(asc) < b(asc));
            assert!(a(desc) > b(desc));
            let mut rows = [(a(desc), 1), (b(desc), 2), (a(desc), 3)];
            rows.sort_by_key(|r| r.0);
            assert_eq!(rows.map(|r| r.1), [2, 1, 3]);
        }
        assert!(status_key(10, true, true, "Clean") < status_key(10, true, false, "Clean"));
    }
}
