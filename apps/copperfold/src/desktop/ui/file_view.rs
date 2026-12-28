use super::*;
use navigation::{EditorView::*, Member};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Options {
    position: bool,
    numbers: bool,
    pub paths: bool,
    pub vcs: bool,
    pub hierarchy: bool,
    folders: bool,
    group: u8,
    pub sort: u8,
    pub expansion: u8,
    pub components: bool,
    pub nets: bool,
    pub grouping: u8,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            position: false,
            numbers: true,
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
    pub(super) fn valid(&self) -> bool {
        self.group <= 3 && self.sort <= 11 && self.expansion <= 3 && self.grouping <= 3
    }
    pub fn controls(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.position, "Show project position");
        ui.checkbox(&mut self.paths, "Show full path hints");
        ui.checkbox(&mut self.vcs, "Show VCS status");
        ui.checkbox(&mut self.numbers, "Automatic sheet numbers");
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
    pub(super) fn decorate(&self, id: Id, label: &mut String) {
        let f = self.preferences.files;
        if f.numbers
            && let Some(number) = self.documents.nav.insight.numbers.get(&id)
        {
            label.insert_str(0, &format!("[{number}] "));
        }
        if f.position
            && let Some(i) = self.documents.nav.insight.positions.get(&id)
        {
            label.insert_str(0, &format!("{i}  "));
        }
    }
    fn folders(&self, m: &Member) -> Vec<String> {
        let f = self.preferences.files;
        let (class, kind) = match m.view {
            Document(Tab::Symbols) => ("Libraries", "Schematic Library Documents"),
            Document(Tab::Footprints) => ("Libraries", "PCB Library Documents"),
            Document(Tab::OutputJob(_)) => ("Settings", "Output Job Files"),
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
        let numbers = &self.documents.nav.insight.numbers;
        if !numbers.is_empty() {
            let mut numbered: Vec<_> = items
                .iter()
                .filter(|m| numbers.contains_key(&m.id))
                .cloned()
                .collect();
            numbered.sort_by_key(|m| numbers[&m.id]);
            for (slot, row) in items
                .iter_mut()
                .filter(|m| numbers.contains_key(&m.id))
                .zip(numbered)
            {
                *slot = row;
            }
        }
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
        let empty = items.is_empty() && self.documents.nav.generated.is_empty();
        let create = self.free.active.is_none()
            && search.is_empty()
            && s.active_bom.is_none()
            && !self
                .documents
                .full_schematic
                .as_ref()
                .unwrap_or(&s.schematic)
                .components
                .is_empty();
        if f.group == 3 {
            for title in ["Source Documents", "Settings", "Libraries"] {
                root.child(title);
            }
        }
        for branch in hierarchy(
            items,
            &self.documents.nav.insight.parents,
            f.hierarchy,
            &search,
        ) {
            let mut folder = &mut root;
            for name in self.folders(&branch.member) {
                folder = folder.child(&name)
            }
            folder.rows.push(branch);
        }
        if f.group == 3 {
            root.child("Libraries")
                .children
                .sort_by(|a, b| a.0.cmp(&b.0));
        }
        if create {
            if f.group == 0 {
                root.create = true;
            } else {
                root.child("Source Documents").create = true;
            }
        }
        let matched = !root.rows.is_empty()
            || root
                .children
                .iter()
                .any(|(_, f)| !f.rows.is_empty() || !f.children.is_empty());
        self.folder(ui, &root, &search, true);
        let generated = self
            .documents
            .nav
            .generated
            .iter()
            .filter(|p| p.to_string_lossy().to_lowercase().contains(&search))
            .collect::<Vec<_>>();
        if !generated.is_empty() {
            project_row::folder(ui, "Generated", &search, f.expansion == 3, |ui| {
                for path in generated {
                    let label = path.file_name().unwrap_or_default().to_string_lossy();
                    let r = ui
                        .horizontal(|ui| {
                            let (area, _) =
                                ui.allocate_exact_size(egui::vec2(12., 12.), egui::Sense::hover());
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
        } else if !matched && !create {
            if empty {
                empty_project_row(ui);
            } else {
                ui.weak("No matching documents");
            }
        }
    }
    fn folder(&mut self, ui: &mut egui::Ui, folder: &Folder, search: &str, source: bool) {
        for (title, child) in &folder.children {
            let mut items = vec![];
            child.collect(&mut items);
            if items.is_empty() && !child.create {
                continue;
            }
            let parent = self.begin_group(ui, title, search);
            let expansion = self.preferences.files.expansion;
            let source = source
                && !matches!(
                    title.as_str(),
                    "Settings" | "Libraries" | "Other" | "Documentation" | "Attachments"
                );
            let row = project_row::folder(
                ui,
                title,
                search,
                expansion == 3 || source && expansion == 2,
                |ui| self.folder(ui, child, search, source),
            );
            self.end_group(&row, parent);
            if !items.is_empty() {
                self.folder_menu(&row, &items);
            }
        }
        for branch in &folder.rows {
            self.branch(ui, branch, search);
        }
        if folder.create {
            project_row::indent(ui, "create", |ui| {
                if ui
                    .button((surface::gutter("ActiveBOM"), "ActiveBOM + Create"))
                    .clicked()
                {
                    self.new_bom();
                    self.show_owner();
                }
            });
        }
    }
    fn branch(&mut self, ui: &mut egui::Ui, branch: &Branch, search: &str) {
        let m = &branch.member;
        if let Document(t) = m.view
            && !branch.children.is_empty()
        {
            let id = ui.make_persistent_id(("children", m.id));
            let (row, expanded) = project_row::disclosure(
                ui,
                id,
                self.preferences.files.expansion >= 2,
                !search.is_empty(),
                |ui| self.document_entry(ui, t, m),
            );
            self.documents.nav.panel.sheet_disclosure(id);
            if expanded {
                let previous = self.documents.nav.panel.sheet_parent.replace(row.id);
                project_row::indent(ui, m.id, |ui| {
                    for child in &branch.children {
                        self.branch(ui, child, search);
                    }
                });
                self.documents.nav.panel.sheet_parent = previous;
            }
            return;
        }
        project_row::indent(ui, m.id, |ui| match m.view {
            Document(t) => {
                self.document_entry(ui, t, m);
            }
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
        });
    }
}
fn empty_project_row(ui: &mut egui::Ui) {
    let label = "No Documents Added";
    ui.horizontal_top(|ui| {
        ui.add_space(ui.spacing().indent);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(16., 16.), egui::Sense::hover());
        surface::document_icon(
            ui.painter(),
            rect.center(),
            "Empty folder",
            ui.visuals().text_color(),
        );
        let width = (ui.clip_rect().right() - ui.next_widget_position().x - 4.).max(1.);
        ui.allocate_ui_with_layout(
            egui::vec2(width, 16.),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.add(egui::Label::new(label).wrap());
            },
        );
    })
    .response
    .on_hover_text(label);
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
struct Branch {
    member: Member,
    children: Vec<Branch>,
}
impl Branch {
    fn collect(&self, out: &mut Vec<Member>) {
        out.push(self.member.clone());
        for child in &self.children {
            child.collect(out);
        }
    }
}

// Attach after sorting so a child is independent of the parent's display
// position. The insight index already coalesces repeated instances by file.
fn hierarchy(
    items: Vec<Member>,
    parents: &HashMap<Id, Id>,
    enabled: bool,
    search: &str,
) -> Vec<Branch> {
    let sheets = items
        .iter()
        .filter(|m| matches!(m.view,Document(t) if t.is_schematic()))
        .map(|m| m.id)
        .collect::<HashSet<_>>();
    let mut children = HashMap::<Id, Vec<Member>>::new();
    let mut roots = vec![];
    for m in items {
        let mut current = m.id;
        let mut depth = 0;
        while enabled
            && sheets.contains(&current)
            && let Some(&parent) = parents.get(&current)
            && sheets.contains(&parent)
        {
            current = parent;
            depth += 1;
            if depth > 64 {
                break;
            }
        }
        if (1..=64).contains(&depth) {
            children.entry(parents[&m.id]).or_default().push(m);
        } else {
            roots.push(m);
        }
    }
    fn build(
        items: Vec<Member>,
        children: &mut HashMap<Id, Vec<Member>>,
        search: &str,
    ) -> Vec<Branch> {
        items
            .into_iter()
            .filter_map(|member| {
                let nested = children
                    .remove(&member.id)
                    .map(|items| build(items, children, search))
                    .unwrap_or_default();
                (!nested.is_empty() || visible(&member, search)).then_some(Branch {
                    member,
                    children: nested,
                })
            })
            .collect()
    }
    build(roots, &mut children, search)
}
#[derive(Default)]
struct Folder {
    children: Vec<(String, Folder)>,
    rows: Vec<Branch>,
    create: bool,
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
        for row in &self.rows {
            row.collect(out);
        }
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
    fn narrow_empty_project_label_wraps_inside_dock() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            ui.set_clip_rect(egui::Rect::from_min_size(
                ui.next_widget_position(),
                egui::vec2(125., 120.),
            ));
            empty_project_row(ui);
        });
        out.textures_delta.clear();
        let text = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "No Documents Added" => Some(t),
                _ => None,
            })
            .unwrap();
        assert!(text.galley.rows.len() > 1);
        assert!(text.galley.rows[0].size.x < 35.);
        assert!(text.pos.x + text.galley.size().x <= 125.);
    }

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

#[test]
fn project_tree_search_keeps_matching_chain_in_manual_reverse_order() {
    let sheet = |i| Member {
        id: Id::from_u128(i),
        name: format!("folder/{i}.edasch"),
        view: Document(Tab::Child(Id::from_u128(i))),
    };
    let files = vec![sheet(3), sheet(2), sheet(1), sheet(4)];
    let parents = HashMap::from([(sheet(3).id, sheet(2).id), (sheet(2).id, sheet(1).id)]);
    let nested = hierarchy(files.clone(), &parents, true, "3.eda");
    assert_eq!(nested.len(), 1);
    assert_eq!(nested[0].member.id, sheet(1).id);
    assert_eq!(nested[0].children[0].children[0].member.id, sheet(3).id);
    let flat = hierarchy(files.clone(), &parents, false, "3.eda");
    assert_eq!(flat[0].member.id, sheet(3).id);
    assert_eq!(hierarchy(files.clone(), &parents, false, "").len(), 4);
    assert!(hierarchy(files, &parents, true, "absent").is_empty());
}
