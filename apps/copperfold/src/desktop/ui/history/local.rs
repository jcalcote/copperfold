use super::*;
use eda_engine::commands::rename;
use eda_session::lease::Lease;
use same_file::Handle;
use std::{io::Write, sync::Arc};
#[derive(Default)]
pub(super) struct Tree {
    pub selected: Vec<PathBuf>,
    focus: Option<PathBuf>,
    expanded: HashSet<PathBuf>,
    anchor: Option<usize>,
    pub(super) keyboard: bool,
    edit: Option<(bool, String, bool)>,
    rows: Vec<PathBuf>,
    clip: Option<Vec<Node>>,
    plan: Option<Plan>,
    notice: String,
}
#[derive(Clone, PartialEq)]
struct Node {
    private: bool,
    path: PathBuf,
    doc: Option<Doc>,
    parent: Arc<Handle>,
    file: Arc<Handle>,
    hash: Option<String>,
    children: Vec<Node>,
}
fn leaf(p: &Path) -> Result<&str> {
    p.file_name()
        .and_then(|s| s.to_str())
        .context("Invalid name")
}
fn allowed(p: &Path) -> Result<()> {
    recovery::safe(p)?;
    let name = leaf(p)?;
    ensure!(
        rename::valid_stem(name)
            && !attachments::reserved(name)
            && !p.extension().is_some_and(|e| [
                "cfgroup", "edagroup", "cfproj", "edaproj", "zip", "retry", "bak", "intent"
            ]
            .iter()
            .any(|s| e.eq_ignore_ascii_case(s)))
            && !name.contains(".~("),
        "Protected or invalid path · {}",
        p.display()
    );
    let policy = recovery::Policy::load()?;
    for base in [
        recovery::profile()?,
        policy.recovery()?,
        policy.repository()?,
    ] {
        ensure!(
            !p.starts_with(&base),
            "Protected folder · {}",
            base.display()
        );
    }
    Ok(())
}
fn listing(dir: &Path) -> Result<Vec<PathBuf>> {
    recovery::safe(dir)?;
    let mut entries = fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    entries.sort();
    Ok(entries)
}
pub(super) fn collect_paths(
    path: &Path,
    out: &mut std::collections::BTreeSet<PathBuf>,
) -> Result<()> {
    recovery::safe(path)?;
    if path.is_dir() {
        for item in listing(path)? {
            if !item.is_symlink() && !attachments::reserved(leaf(&item)?) {
                collect_paths(&item, out)?;
            }
        }
    } else if path.is_file() {
        out.insert(path.into());
    }
    Ok(())
}
impl Node {
    fn read(path: &Path, docs: &[Doc]) -> Result<Self> {
        Self::read_tree(path, docs, false)
    }
    fn read_tree(path: &Path, docs: &[Doc], private: bool) -> Result<Self> {
        if private {
            recovery::safe(path)?;
        } else {
            allowed(path)?;
        }
        let mut matches = docs.iter().filter(|d| d.path == path);
        let doc = matches.next().cloned();
        ensure!(matches.next().is_none(), "Ambiguous owner");
        let file = Handle::from_path(path)?.into();
        let parent = Handle::from_path(path.parent().context("Root")?)?.into();
        let mut children = vec![];
        let hash = if path.is_dir() {
            for child in listing(path)? {
                children.push(Node::read_tree(
                    &child,
                    docs,
                    private || leaf(&child)? == ".eda",
                )?);
            }
            None
        } else {
            let m = attachments::ordinary(path)?;
            ensure!(m.len() <= 256 * 1024 * 1024, "File exceeds review limit");
            Some(recovery::digest(&fs::read(path)?))
        };
        Ok(Self {
            path: path.into(),
            private,
            doc,
            parent,
            file,
            hash,
            children,
        })
    }
    fn flatten<'a>(&'a self, out: &mut Vec<&'a Node>) {
        out.push(self);
        for c in &self.children {
            c.flatten(out);
        }
    }
    fn matches_copy(&self, copy: &Self) -> bool {
        self.hash == copy.hash
            && self.children.len() == copy.children.len()
            && self.children.iter().zip(&copy.children).all(|(old, new)| {
                old.path.file_name() == new.path.file_name() && old.matches_copy(new)
            })
    }
    fn check(&self) -> Result<()> {
        let p = &self.path;
        if self.private {
            recovery::safe(p)?;
        } else {
            allowed(p)?;
        }
        ensure!(
            Handle::from_path(p)? == *self.file
                && Handle::from_path(p.parent().unwrap())? == *self.parent,
            "Replaced {}",
            p.display()
        );
        if let Some(hash) = &self.hash {
            attachments::ordinary(p)?;
            ensure!(
                recovery::digest(&fs::read(p)?) == *hash,
                "Changed {}",
                p.display()
            );
        }
        Ok(())
    }
    fn delete(&self, project: Option<&Path>, progress: &mut Vec<PathBuf>) -> Result<()> {
        for c in &self.children {
            c.delete(
                project.or_else(|| c.doc.as_ref().and_then(|d| d.project.as_deref())),
                progress,
            )
            .with_context(|| format!("Check remaining source {}", c.path.display()))?;
        }
        self.check()?;
        for root in self.path.ancestors().skip(1) {
            if project.and_then(Path::parent) != Some(root) {
                rename::check_folder(root)?;
            }
            for marker in ["membership", "save-all.intent", "group-rename.intent"] {
                ensure!(
                    !root.join(".eda").join(marker).try_exists()?,
                    "Resolve interrupted operation at {}",
                    root.display()
                );
            }
        }
        if !self.private {
            attachments::check_claims(&self.path, if self.doc.is_some() { project } else { None })?;
            attachments::check_storage_dependencies(&self.path)?;
        }
        self.check()?;
        if self.hash.is_some() {
            fs::remove_file(&self.path)?;
        } else {
            fs::remove_dir(&self.path)?;
        }
        progress.push(self.path.clone());
        rename::sync(&self.path)
    }
    fn publish(&self, dest: &Path, parent: &Handle, progress: &mut Vec<PathBuf>) -> Result<()> {
        self.check()?;
        if self.private {
            recovery::safe(dest)?;
            ensure!(!dest.try_exists()?, "Private archive collision");
        } else {
            allowed(dest)?;
            attachments::check_claims(
                &self.path,
                self.doc.as_ref().and_then(|d| d.project.as_deref()),
            )?;
            attachments::check_destination(dest, true)?;
            attachments::check_storage_dependencies(dest)?;
        }
        ensure!(
            Handle::from_path(dest.parent().unwrap())? == *parent,
            "Destination folder changed"
        );
        if let Some(hash) = &self.hash {
            let bytes = fs::read(&self.path)?;
            ensure!(&recovery::digest(&bytes) == hash, "Source changed");
            let mut file = fs::File::create_new(dest)?;
            progress.push(dest.into());
            file.write_all(&bytes)?;
            file.sync_all()?;
            ensure!(
                Handle::from_file(file)? == Handle::from_path(dest)? && fs::read(dest)? == bytes,
                "Published file changed"
            );
        } else {
            fs::create_dir(dest)?;
            progress.push(dest.into());
            let handle = Handle::from_path(dest)?;
            for c in &self.children {
                c.publish(&dest.join(leaf(&c.path)?), &handle, progress)
                    .with_context(|| format!("While copying {}", c.path.display()))?;
            }
        }
        rename::sync(dest)
    }
}
#[derive(PartialEq, Clone, Copy)]
enum Action {
    Paste,
    Delete,
    Rename,
    New,
}
struct Plan {
    action: Action,
    nodes: Vec<Node>,
    targets: Vec<PathBuf>,
    parent: Option<Handle>,
    owners: Vec<Doc>,
    histories: Vec<Review>,
}
impl Plan {
    fn all(&self) -> Vec<&Node> {
        let mut all = vec![];
        for n in &self.nodes {
            n.flatten(&mut all);
        }
        all
    }
    fn review(&self, desk: &Desk, manage_missing: bool) -> Result<()> {
        let docs = desk.docs();
        for d in &self.owners {
            desk.check(d)?;
        }
        for n in &self.nodes {
            ensure!(
                *n == Node::read(&n.path, &docs)?,
                "Selection changed · {}",
                n.path.display()
            );
        }
        for p in &self.targets {
            allowed(p)?;
            attachments::check_destination(p, true)?;
            ensure!(
                self.parent.as_ref() == Some(&Handle::from_path(p.parent().unwrap())?),
                "Destination folder changed"
            );
            ensure!(
                !self.nodes.iter().any(|n| p.starts_with(&n.path)),
                "Cannot paste inside source"
            );
            ensure!(
                self.targets
                    .iter()
                    .filter(|t| attachments::key(&t.to_string_lossy())
                        == attachments::key(&p.to_string_lossy()))
                    .count()
                    == 1,
                "Duplicate destination"
            );
        }
        for r in &self.histories {
            r.check()?;
            r.exclusive()?;
        }
        let mut owner = None;
        for n in self.all() {
            if n.private {
                ensure!(
                    self.action == Action::Rename
                        && self.histories.iter().any(|r| r
                            .private_paths()
                            .any(|p| p == n.path || n.hash.is_none() && p.starts_with(&n.path))),
                    "Unverified private history · {}",
                    n.path.display()
                );
                continue;
            }
            if self.action != Action::Paste {
                attachments::check_storage_dependencies(&n.path)?;
                for owner in &self.owners {
                    let project = &owner.path;
                    if let Ok(relative) = n.path.strip_prefix(project.parent().unwrap()) {
                        let old = relative.to_string_lossy().replace('\\', "/");
                        let new = if self.action == Action::Rename {
                            self.targets[0]
                                .join(n.path.strip_prefix(&self.nodes[0].path)?)
                                .strip_prefix(project.parent().unwrap())?
                                .to_string_lossy()
                                .replace('\\', "/")
                        } else {
                            old.clone()
                        };
                        desk.owner(owner.owner)?
                            ._host
                            .as_ref()
                            .context("Use owning desktop")?
                            .storage_review(owner.revision.context("Missing revision")?, |e| {
                                e.check_rename_dependencies(&old, &new)
                            })?;
                    }
                }
            }
            if let Some(d) = &n.doc {
                desk.check(d)?;
                ensure!(
                    !d.dirty && (self.action == Action::Paste || !d.open),
                    "Close or save affected documents first · {}",
                    n.path.display()
                );
                if self.action == Action::Delete {
                    ensure!(
                        manage_missing && d.project.is_some() && d.id.is_some(),
                        "Remove members from the project first or enable WSM.ManageMissingFiles and restart."
                    );
                    ensure!(
                        owner.is_none_or(|prev| prev == d.owner),
                        "Multiple project owners"
                    );
                    owner = Some(d.owner);
                }
                if self.action == Action::Rename {
                    ensure!(
                        owner.is_none_or(|prev| prev == d.owner),
                        "Multiple project owners"
                    );
                    owner = Some(d.owner);
                    ensure!(
                        d.project.is_some() && d.id.is_some(),
                        "Resolve attachment before renaming"
                    );
                }
            }
            if self.action != Action::Paste {
                attachments::check_claims(
                    &n.path,
                    n.doc.as_ref().and_then(|d| d.project.as_deref()),
                )?;
                ensure!(
                    !n.path.metadata()?.permissions().readonly(),
                    "Read-only path"
                );
            }
        }
        Ok(())
    }
    // Keep the reviewed revisions fixed throughout recursive retirement.
    // Disk claims and retained jobs are checked again by each individual node.
    fn retire(
        owners: &[Doc],
        desk: &Desk,
        nodes: &[Node],
        progress: &mut Vec<PathBuf>,
    ) -> Result<()> {
        if let Some((owner, rest)) = owners.split_first() {
            return desk
                .owner(owner.owner)?
                ._host
                .as_ref()
                .context("Use owning desktop")?
                .storage_review(owner.revision.context("Project unavailable")?, |_| {
                    Self::retire(rest, desk, nodes, progress)
                });
        }
        for node in nodes {
            node.delete(
                node.doc.as_ref().and_then(|d| d.project.as_deref()),
                progress,
            )
            .with_context(|| format!("Check remaining selection at {}", node.path.display()))?;
        }
        Ok(())
    }
    fn apply(&self, desk: &mut Desk, progress: &mut Vec<PathBuf>) -> Result<()> {
        self.review(desk, manage_missing())?;
        if self.action == Action::New {
            let path = &self.targets[0];
            fs::create_dir(path)?;
            return rename::sync(path);
        }
        let all = self.all();
        let member = all.iter().find_map(|n| n.doc.as_ref());
        if self.action == Action::Rename
            && let Some(d) = member
            && self.nodes[0].hash.is_some()
        {
            let a = desk.owner_mut(d.owner)?;
            let response = a.client.request(Operation::RenameDocument {
                document_id: d.id.unwrap(),
                expected_revision: d.revision.unwrap(),
                stem: self.targets[0]
                    .file_stem()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
            })?;
            if let Some(e) = response.error_message {
                bail!("{e}");
            }
            a.refresh();
            a.reserve_members()?;
            if let Some(msg) = response.result.as_ref().and_then(|r| r["warning"].as_str()) {
                bail!("{msg}");
            }
            return Ok(());
        }
        let mut leases = vec![];
        if self.action != Action::Paste {
            for n in &all {
                if n.hash.is_some() && n.doc.is_none() {
                    leases.push(Lease::acquire(&n.path, true)?);
                }
            }
        }
        if self.action == Action::Delete {
            return Self::retire(&self.owners, desk, &self.nodes, progress);
        }
        for (node, p) in self.nodes.iter().zip(&self.targets) {
            node.publish(p, self.parent.as_ref().unwrap(), progress)
                .with_context(|| format!("Check remaining destination {}", p.display()))?;
        }
        if self.action == Action::Rename {
            let original = &self.nodes[0];
            let dest = &self.targets[0];
            let docs = desk.docs();
            let staged = Node::read(dest, &docs)?;
            ensure!(original.matches_copy(&staged), "Staged tree changed");
            let verify = || -> Result<()> {
                ensure!(
                    Node::read(&original.path, &docs)? == *original
                        && Node::read(dest, &docs)? == staged,
                    "Folder changed during rename"
                );
                Ok(())
            };
            verify()?;
            if let Some(d) = member {
                let a = desk.owner_mut(d.owner)?;
                let host = a._host.as_ref().context("Open in owning desktop")?;
                host.relink_folder(d.revision.unwrap(), &original.path, dest, verify, || {
                    for r in &self.histories {
                        r.relink(&original.path, dest)?;
                    }
                    original.delete(d.project.as_deref(), progress)
                })?;
                a.refresh();
                a.reserve_members()?;
            } else {
                Self::retire(&self.owners, desk, &self.nodes, progress)?;
            }
        }
        Ok(())
    }
}
fn commands(
    ui: &mut egui::Ui,
    root: bool,
    clip: bool,
    folder: bool,
    can_delete: bool,
) -> Option<usize> {
    for (i, (name, enabled)) in [
        ("Open", !root),
        ("Refresh  F5", true),
        ("New Subfolder", folder),
        ("Copy", true),
        ("Paste", clip && folder),
        ("Rename  F2", !root),
        ("Delete", !root && can_delete),
    ]
    .into_iter()
    .enumerate()
    {
        if ui.add_enabled(enabled, egui::Button::new(name)).clicked() {
            return Some(i);
        }
    }
    None
}
impl Tree {
    pub fn focus(&mut self, p: PathBuf) {
        self.expanded
            .extend(p.ancestors().skip(1).map(PathBuf::from));
        self.selected = vec![p.clone()];
        self.focus = Some(p);
        self.rows.clear();
    }
    fn scan(&mut self, dir: &Path, docs: &[Doc], only: bool) -> Result<()> {
        self.rows.push(dir.into());
        if !self.expanded.contains(dir) {
            return Ok(());
        }
        let mut entries = listing(dir)?;
        for d in docs {
            if let Ok(relative) = d.path.strip_prefix(dir)
                && let Some(c) = relative.components().next()
            {
                let p = dir.join(c);
                if !entries.contains(&p) {
                    entries.push(p);
                }
            }
        }
        entries.sort_by_key(|p| (!p.is_dir(), p.clone()));
        for path in entries {
            if path.is_symlink()
                || leaf(&path)?.starts_with('.')
                || attachments::reserved(leaf(&path)?)
                || only && !docs.iter().any(|d| d.path.starts_with(&path))
            {
                continue;
            }
            if path.is_dir() {
                self.scan(&path, docs, only)?;
            } else {
                self.rows.push(path);
            }
        }

        Ok(())
    }
    fn plan(
        &mut self,
        action: Action,
        nodes: Vec<Node>,
        targets: Vec<PathBuf>,
        desk: &Desk,
    ) -> Result<()> {
        let docs = desk.docs();
        let mut histories = vec![];
        if action == Action::Rename && nodes[0].hash.is_none() {
            for d in docs.iter().filter(|d| {
                d.project.is_some()
                    && d.id.is_some()
                    && d.path.starts_with(&nodes[0].path)
                    && attachments::kind(&d.path).is_some()
            }) {
                let r = desk.review(d)?;
                if r.private_paths().any(|p| p.starts_with(&nodes[0].path)) {
                    histories.push(r);
                }
            }
        }
        let owners = docs
            .into_iter()
            .filter(|d| {
                d.project.as_ref() == Some(&d.path)
                    && targets
                        .iter()
                        .chain(nodes.iter().map(|n| &n.path))
                        .any(|p| p.starts_with(d.path.parent().unwrap()))
            })
            .collect();
        let parent = targets
            .first()
            .map(|p| Handle::from_path(p.parent().unwrap()))
            .transpose()?;
        let plan = Plan {
            action,
            nodes,
            targets,
            parent,
            owners,
            histories,
        };
        plan.review(desk, manage_missing())?;
        self.plan = Some(plan);
        Ok(())
    }
    fn picked(&self, docs: &[Doc]) -> Result<Vec<Node>> {
        self.selected
            .iter()
            .filter(|p| !self.selected.iter().any(|q| q != *p && p.starts_with(q)))
            .map(|p| Node::read(p, docs))
            .collect()
    }
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        desk: &mut Desk,
        only: bool,
        reload: bool,
    ) -> Result<bool> {
        let docs = desk.docs();
        let mut roots: Vec<_> = docs
            .iter()
            .filter_map(|d| {
                d.project
                    .as_ref()
                    .unwrap_or(&d.path)
                    .parent()
                    .map(PathBuf::from)
            })
            .collect();
        roots.sort();
        roots.dedup();
        if self.rows.is_empty()
            || reload
            || self.rows.iter().filter(|p| roots.contains(p)).count() != roots.len()
            || self
                .rows
                .iter()
                .any(|p| !roots.iter().any(|r| p.starts_with(r)))
        {
            self.selected
                .retain(|p| roots.iter().any(|r| p.starts_with(r)));
            if self
                .focus
                .as_ref()
                .is_some_and(|p| !roots.iter().any(|r| p.starts_with(r)))
            {
                self.focus = None;
                self.edit = None;
            }
            self.rows.clear();
            for root in &roots {
                self.scan(root, &docs, only)?;
            }
        }
        let mut changed = false;
        let mut command = None;
        let mut apply = false;
        let mut cancel = false;
        let mut refresh = false;
        let mut scroll = false;
        if ui.input(|i| i.pointer.any_pressed()) && !ui.ui_contains_pointer() {
            self.keyboard = false;
        }
        if self.keyboard
            && self.edit.is_none()
            && !ui.ctx().text_edit_focused()
            && ui.memory(|m| m.top_modal_layer().is_none())
            && let Some(pos) = self
                .rows
                .iter()
                .position(|p| Some(p) == self.focus.as_ref())
        {
            let key = |k| ui.input(|i| i.key_pressed(k));
            let p = &self.rows[pos];
            if key(egui::Key::F2) && !roots.contains(p) {
                command = Some(5);
            }
            if key(egui::Key::ArrowRight) && p.is_dir() {
                refresh = self.expanded.insert(p.clone());
            }
            if key(egui::Key::ArrowLeft) {
                refresh = self.expanded.remove(p);
            }
            if key(egui::Key::ArrowUp) || key(egui::Key::ArrowDown) {
                let i = if key(egui::Key::ArrowUp) {
                    pos.saturating_sub(1)
                } else {
                    (pos + 1).min(self.rows.len() - 1)
                };
                self.focus = Some(self.rows[i].clone());
                scroll = true;
                if !ui.input(|i| i.modifiers.ctrl) {
                    select(
                        &mut self.selected,
                        &self.rows,
                        &mut self.anchor,
                        i,
                        ui.input(|i| i.modifiers),
                        false,
                    );
                    changed = true;
                }
            }
        }
        egui::ScrollArea::both()
            .id_salt("storage files")
            .max_height((ui.available_height() * 0.37).clamp(84., 190.))
            .show(ui, |ui| {
                for (i, p) in self.rows.iter().enumerate() {
                    let folder = p.is_dir();
                    let root = roots.contains(p);
                    let doc = docs.iter().find(|d| d.path == *p);
                    let depth = roots
                        .iter()
                        .filter_map(|r| p.strip_prefix(r).ok())
                        .map(|p| p.components().count())
                        .min()
                        .unwrap_or(0);
                    let indent = "    ".repeat(depth);
                    let status = if !p.exists() {
                        "Missing"
                    } else if doc.is_some_and(|d| d.active) {
                        "Active"
                    } else if doc.is_some_and(|d| d.open) {
                        "Open"
                    } else if doc.is_some() {
                        "Member"
                    } else if folder {
                        ""
                    } else {
                        "Nonmember"
                    };
                    let icon = if folder {
                        if self.expanded.contains(p) {
                            "−"
                        } else {
                            "+"
                        }
                    } else {
                        ""
                    };
                    let name = if root {
                        p.display().to_string()
                    } else {
                        p.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    };
                    let focused = self.focus.as_ref() == Some(p);
                    if focused && let Some((new, text, first)) = &mut self.edit {
                        ui.horizontal(|ui| {
                            ui.label(if *new { "New subfolder" } else { "Rename" });
                            let r = ui.text_edit_singleline(text);
                            if *first {
                                r.request_focus();
                                if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), r.id)
                                {
                                    state.cursor.set_char_range(Some(
                                        egui::text::CCursorRange::two(
                                            egui::text::CCursor::new(0),
                                            egui::text::CCursor::new(text.chars().count()),
                                        ),
                                    ));
                                    state.store(ui.ctx(), r.id);
                                }
                                *first = false;
                            }
                            apply = ui.button("OK").clicked()
                                || ui.input(|i| i.key_pressed(egui::Key::Enter));
                            cancel = ui.button("Cancel").clicked()
                                || ui.input(|i| i.key_pressed(egui::Key::Escape));
                        });
                        continue;
                    }
                    let kind = if folder {
                        "Folder"
                    } else {
                        p.extension().and_then(|e| e.to_str()).unwrap_or("File")
                    };
                    let label = format!(
                        "{indent}{icon} {name}{}   {kind}   {status}   {} B   {}",
                        if doc.is_some_and(|d| d.dirty) {
                            " *"
                        } else {
                            ""
                        },
                        p.metadata().map_or(0, |m| m.len()),
                        date(modified(p))
                    );
                    let r = ui
                        .selectable_label(self.selected.contains(p), label)
                        .on_hover_text(p.display().to_string());
                    if focused {
                        ui.painter().rect_stroke(
                            r.rect,
                            2.,
                            (1., Color32::LIGHT_BLUE),
                            egui::StrokeKind::Inside,
                        );
                        if scroll {
                            r.scroll_to_me(None);
                        }
                    }
                    if r.contains_pointer() && ui.input(|i| i.pointer.primary_pressed()) {
                        self.keyboard = true;
                        if !ui.input(|i| i.modifiers.shift) {
                            self.anchor = Some(i);
                        }
                    }
                    let drag = r.contains_pointer()
                        && self.keyboard
                        && ui.input(|i| {
                            i.pointer.primary_down() && i.pointer.is_decidedly_dragging()
                        });
                    if r.clicked() || r.secondary_clicked() || drag {
                        self.keyboard = true;
                        self.focus = Some(p.clone());
                        if !r.secondary_clicked() || !self.selected.contains(p) {
                            select(
                                &mut self.selected,
                                &self.rows,
                                &mut self.anchor,
                                i,
                                ui.input(|i| i.modifiers),
                                drag,
                            );
                            changed = true;
                        }
                        if folder
                            && (r.double_clicked()
                                || r.clicked()
                                    && r.interact_pointer_pos().is_some_and(|pos| {
                                        pos.x < r.rect.left() + 22. + depth as f32 * 12.
                                    }))
                        {
                            if !self.expanded.remove(p) {
                                self.expanded.insert(p.clone());
                            }
                            refresh = true;
                        }
                        if !folder && r.double_clicked() {
                            command = Some(0);
                        }
                    }
                    r.context_menu(|ui| {
                        if let Some(n) = commands(
                            ui,
                            root,
                            self.clip.is_some(),
                            folder,
                            manage_missing()
                                || !docs
                                    .iter()
                                    .any(|d| d.project.is_some() && d.path.starts_with(p)),
                        ) {
                            command = Some(n);
                            ui.close();
                        }
                    });
                }
            });
        if cancel {
            self.edit = None;
        }
        if let Some(p) = self.focus.clone() {
            if apply && let Some((new, text, _)) = &self.edit {
                ensure!(rename::valid_stem(text), "Enter a portable name");
                let (action, nodes, target) = if *new {
                    (Action::New, vec![], p.join(text))
                } else {
                    let mut name = text.clone();
                    if p.is_file()
                        && let Some(ext) = p.extension()
                    {
                        let suffix = format!(".{}", ext.to_string_lossy());
                        ensure!(
                            !name.to_lowercase().ends_with(&suffix.to_lowercase()),
                            "Enter only the stem"
                        );
                        name.push_str(&suffix);
                    }
                    (
                        Action::Rename,
                        vec![Node::read(&p, &docs)?],
                        p.with_file_name(name),
                    )
                };
                self.plan(action, nodes, vec![target], desk)?;
                self.edit = None;
            }
            match command {
                Some(0) => desk.open(
                    &self
                        .selected
                        .iter()
                        .filter(|p| p.is_file())
                        .cloned()
                        .collect::<Vec<_>>(),
                ),
                Some(1) => {
                    refresh = true;
                    changed = true;
                }
                Some(2) => self.edit = Some((true, String::new(), true)),
                Some(3) => {
                    if roots.contains(&p)
                        || p.extension()
                            .is_some_and(|x| eda_format::native::PROJECT.matches(x))
                    {
                        let d = docs
                            .iter()
                            .find(|d| {
                                d.project.as_ref() == Some(&d.path)
                                    && (d.path.parent() == Some(&p) || d.path == p)
                            })
                            .context("Select the project root to copy the whole project")?;
                        desk.owner_mut(d.owner)?.group.copy_requested = true;
                    } else {
                        self.clip = Some(self.picked(&docs)?);
                        self.notice =
                            "Copied selection. Paste once into a folder to create nonmembers."
                                .into();
                    }
                }
                Some(4) => {
                    let nodes = self.clip.clone().context("Copy files first")?;
                    let targets = nodes
                        .iter()
                        .map(|n| Ok(p.join(leaf(&n.path)?)))
                        .collect::<Result<Vec<_>>>()?;
                    self.plan(Action::Paste, nodes, targets, desk)?;
                }
                Some(5) if !roots.contains(&p) => {
                    self.edit = Some((
                        false,
                        if p.is_dir() {
                            leaf(&p)?.into()
                        } else {
                            p.file_stem().unwrap().to_string_lossy().into_owned()
                        },
                        true,
                    ))
                }
                Some(6) => {
                    ensure!(
                        !self.selected.iter().any(|p| roots.contains(p)),
                        "Protected root"
                    );
                    self.plan(Action::Delete, self.picked(&docs)?, vec![], desk)?;
                }
                _ => {}
            }
        }
        if let Some(plan) = &self.plan {
            let mut ok = false;
            let dialog = surface::dialog(ui.ctx(), "local files").show(ui.ctx(), |ui| {
                ui.heading(match plan.action {
                    Action::Paste => "Paste as nonmembers",
                    Action::Delete => "Delete local files permanently",
                    Action::New => "Create subfolder",
                    Action::Rename => "Rename locally",
                });
                for d in &plan.owners {
                    ui.label(format!("Owner · {}", d.path.display()));
                }
                let nodes = plan.all();
                let members = nodes.iter().filter(|n| n.doc.is_some()).count();
                if plan.action==Action::Delete && members>0{
                    ui.strong("Local only · Members stay registered as missing. Restore them or repair project links before editing. Git staging is unchanged.");
                }
                ui.label(format!(
                    "{} paths · {members} members · {} other paths",
                    nodes.len(),
                    nodes.len() - members
                ));
                egui::ScrollArea::vertical()
                    .max_height(220.)
                    .show(ui, |ui| {
                        for n in nodes {
                            ui.label(format!(
                                "{} {}",
                                if n.private {
                                    "History"
                                } else if n.doc.is_some() {
                                    "Member"
                                } else {
                                    "Local"
                                },
                                n.path.display()
                            ));
                        }
                        for p in &plan.targets {
                            ui.strong(format!("To  {}", p.display()));
                        }
                    });
                ui.horizontal(|ui| {
                    ok = ui.button("Confirm").clicked();
                    if ui.button("Cancel").clicked() {
                        ui.close();
                    }
                });
            });
            if ok {
                let plan = self.plan.take().unwrap();
                let mut progress = vec![];
                let result = plan.apply(desk, &mut progress);
                self.rows.clear();
                if let Err(e) = result {
                    self.notice = format!(
                        "Check partial results · {}",
                        progress
                            .iter()
                            .map(|p| format!(
                                "{} {}",
                                if p.exists() {
                                    "Created, verify"
                                } else {
                                    "Removed"
                                },
                                p.display()
                            ))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    return Err(e);
                }
                if plan.action == Action::Paste {
                    self.clip = None;
                }
                self.notice = "Local changes complete · Git staging unchanged".into();
                if let Some(path) = plan.targets.first() {
                    self.focus(path.clone());
                } else {
                    self.focus = None;
                    self.selected.clear();
                }
                changed = true;
            } else if dialog.should_close() {
                self.plan = None;
            }
        }
        if !self.notice.is_empty() {
            ui.small(&self.notice);
        }
        if refresh {
            self.rows.clear();
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn storage_rechecks_active_inactive_and_retained_output_jobs() -> Result<()> {
        use eda_model::outputs::{Layout, Profile};
        let folder = tempfile::tempdir()?;
        let root = folder.path().canonicalize()?;
        let path = root.join("Details.txt");
        fs::write(&path, "needed")?;
        let node = Node::read(&path, &[])?;
        let project = root.join("Outputs.edaproj");
        let mut state = eda_engine::fixture::power_io();
        state.output_job.drill_enabled = false;
        state.output_job.drc_enabled = false;
        let mut active = Profile::new(Id::new_v4(), Id::new_v4());
        active.copies.push("Details.txt".into());
        active.folders[0].child = "Generated".into();
        let mut inactive = Profile::new(Id::new_v4(), Id::new_v4());
        inactive.copies.push("Other.txt".into());
        let mut job = state.output_job.clone();
        job.name = "Alternate".into();
        state.output_job.layout = Some(Layout {
            active,
            inactive: vec![(inactive, job)],
        });
        project_io::save_all(&project, &state)?;
        assert!(node.delete(None, &mut vec![]).is_err());
        assert!(attachments::check_storage_dependencies(&root.join("Other.txt")).is_err());
        assert!(
            attachments::check_storage_dependencies(&root.join("Generated/report.txt")).is_err()
        );
        state.output_job.layout = None;
        state.output_job.revision += 1;
        project_io::save_one(&project, &state, state.output_job.id)?;
        assert!(node.delete(None, &mut vec![]).is_err());
        assert_eq!(fs::read_to_string(path)?, "needed");
        Ok(())
    }
    #[test]
    fn copy_refuses_replacement_and_changed_folder() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let from = root.join("Source");
        fs::create_dir(&from)?;
        let file = from.join("Details.txt");
        fs::write(&file, b"before")?;
        let to = root.join("Destination");
        let mut f = free::Files::default();
        let mut desk = Desk::Free(&mut f);
        let mut tree = Tree::default();
        tree.plan(
            Action::Paste,
            vec![Node::read(&from, &[])?],
            vec![to.clone()],
            &desk,
        )?;
        let plan = tree.plan.take().unwrap();
        fs::write(&file, b"other")?;
        assert!(plan.apply(&mut desk, &mut vec![]).is_err());
        assert!(!to.exists());
        fs::write(&file, b"before")?;
        plan.apply(&mut desk, &mut vec![])?;
        assert_eq!(fs::read(to.join("Details.txt"))?, b"before");
        assert!(plan.apply(&mut desk, &mut vec![]).is_err());
        tree.plan(Action::Delete, vec![Node::read(&from, &[])?], vec![], &desk)?;
        fs::write(from.join("late.txt"), b"keep")?;
        assert!(
            tree.plan
                .take()
                .unwrap()
                .apply(&mut desk, &mut vec![])
                .is_err()
        );
        assert!(file.exists());
        Ok(())
    }
    #[test]
    fn partial_storage_delete_reports_progress_and_fences_missing_member() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let project = root.join("Owner.edaproj");
        let state = eda_engine::fixture::power_io();
        project_io::save_all(&project, &state)?;
        let manifest = fs::read(&project)?;
        let first = root.join("footprints.cfpcblib");
        let second = root.join("Notes.txt");
        let last = root.join("Other.txt");
        fs::write(&second, "original")?;
        fs::write(&last, "untouched")?;
        let host = Host::start(&project, SessionMode::Visible)?;
        let mut app = Box::new(DesktopApp::new(
            Client::attach_as(&project, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        ));
        app.reserve_members()?;
        let desk = Desk::Project(&mut app);
        let mut tree = Tree {
            selected: vec![first.clone(), second.clone(), last.clone()],
            ..Tree::default()
        };
        tree.plan(Action::Delete, tree.picked(&desk.docs())?, vec![], &desk)?;
        let plan = tree.plan.take().unwrap();
        let refusal = plan.review(&desk, false).unwrap_err();
        assert!(refusal.to_string().contains("WSM.ManageMissingFiles"));
        assert!(first.exists());
        plan.review(&desk, true)?;
        // Race the second removal after the final review.
        fs::write(&second, "modified")?;
        let mut progress = vec![];
        let error = Plan::retire(&plan.owners, &desk, &plan.nodes, &mut progress).unwrap_err();
        assert_eq!(progress, std::slice::from_ref(&first));
        assert!(error.to_string().contains(&format!(
            "Check remaining selection at {}",
            second.display()
        )));
        assert!(!first.exists());
        assert_eq!(fs::read(&second)?, b"modified");
        assert_eq!(fs::read(&last)?, b"untouched");
        assert_eq!(fs::read(&project)?, manifest);
        assert!(
            app.client
                .request(Operation::DrcRun)?
                .error_message
                .is_some()
        );
        Ok(())
    }

    #[test]
    fn missing_storage_member_and_folder_restore() -> Result<()> {
        for folder in [false, true] {
            let tmp = tempfile::tempdir()?;
            let root = tmp.path().canonicalize()?;
            let project = root.join("Owner.edaproj");
            let mut state = eda_engine::fixture::power_io();
            let d = state
                .manifest
                .documents
                .iter_mut()
                .find(|d| d.kind == DocumentKind::FootprintLibrary)
                .unwrap();
            d.path = "Sheets/Parts.edapcblib".into();
            let name = d.path.clone();
            fs::create_dir(root.join("Sheets"))?;
            project_io::save_all(&project, &state)?;
            let before = project_io::load_project(&project)?;
            let copy = root.join("Spare.edapcblib");
            fs::copy(root.join(&name), &copy)?;
            let host = Host::start(&project, SessionMode::Visible)?;
            let mut app = Box::new(DesktopApp::new(
                Client::attach_as(&project, eda_engine::undo::Origin::Desktop)?,
                Some(host),
            ));
            app.reserve_members()?;
            let mut desk = Desk::Project(&mut app);
            let mut tree = Tree::default();
            let selected = root.join(if folder { "Sheets" } else { &name });
            tree.plan(
                Action::Delete,
                vec![Node::read(&selected, &desk.docs())?],
                vec![],
                &desk,
            )?;
            tree.plan.take().unwrap().apply(&mut desk, &mut vec![])?;
            assert!(!selected.exists());
            assert!(
                app.client
                    .request(Operation::DrcRun)?
                    .error_message
                    .is_some()
            );
            drop(app);
            let h = Host::prepare_repairable(&project)?;
            h.activate();
            let rev = h.engine.lock().unwrap().revision();
            let c = eda_session::host::missing::Choice::file(&project, &name, &copy)?;
            h.apply_missing(&h.review_missing(rev, vec![c])?)?;
            assert_eq!(before, project_io::load_project(&project)?);
        }
        Ok(())
    }
    #[test]
    fn nested_folder_relinks_closed_member_and_keeps_nonmember() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let project = root.join("Owner.edaproj");
        let from = root.join("Sheets");
        fs::create_dir_all(from.join("Nested"))?;
        let mut state = eda_engine::fixture::power_io();
        let d = state
            .manifest
            .documents
            .iter_mut()
            .find(|d| d.kind == DocumentKind::FootprintLibrary)
            .unwrap();
        d.path = "Sheets/Nested/Layout.edapcblib".into();
        project_io::save_all(&project, &state)?;
        state.footprints.footprints[0].name.push('x');
        state.footprints.revision += 1;
        project_io::save_one(&project, &state, state.footprints.id)?;
        let versions =
            eda_session::local_history::versions(&project, &state.manifest, state.footprints.id)?;
        assert_eq!(versions.len(), 1);
        fs::write(from.join("Readme.txt"), b"keep")?;
        let to = root.join("New");
        let host = Host::start(&project, SessionMode::Visible)?;
        let mut app = Box::new(DesktopApp::new(
            Client::attach_as(&project, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        ));
        app.reserve_members()?;
        let mut desk = Desk::Project(&mut app);
        let mut tree = Tree::default();
        let node = Node::read(&from, &desk.docs())?;
        assert!(
            tree.plan(Action::Delete, vec![node.clone()], vec![], &desk)
                .is_err()
        );
        tree.plan(Action::Rename, vec![node], vec![to.clone()], &desk)?;
        tree.plan.take().unwrap().apply(&mut desk, &mut vec![])?;
        assert!(!from.exists());
        drop(app);
        let mut next = project_io::load_project(&project)?;
        next.footprints.footprints[0].name.push('z');
        next.footprints.revision += 1;
        project_io::save_one(&project, &next, next.footprints.id)?;
        let after =
            eda_session::local_history::versions(&project, &next.manifest, next.footprints.id)?;
        assert_eq!(after.len(), 2);
        assert_eq!(versions[0].key, after[1].key);
        assert_eq!(fs::read(to.join("Readme.txt"))?, b"keep");
        assert!(
            project_io::load_project(&project)?
                .manifest
                .documents
                .iter()
                .any(|d| d.path == "New/Nested/Layout.edapcblib")
        );
        Ok(())
    }
}
