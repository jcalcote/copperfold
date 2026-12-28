//! A layout is a projection of the open views. Only navigation owns opening
//! order. Live document references are always qualified by owner session.
use super::*;
use egui::{ViewportCommand as Cmd, ViewportId, vec2};
use navigation::{EditorView as ViewKey, EditorView::*, Navigation};
use preferences::Preferences;
use serde::{Deserialize, Serialize};
mod bar;
pub(super) use bar::dropdown;
mod drag;
#[cfg(target_os = "linux")]
pub(super) use drag::release_position;
mod render;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Options {
    equal: bool,
    multiline: bool,
    group: bool,
    project: bool,
    remember: bool,
}
impl Options {
    pub fn controls(&mut self, ui: &mut egui::Ui) {
        ui.strong("Documents Bar");
        ui.checkbox(&mut self.equal, "Use equal widths for buttons");
        ui.checkbox(&mut self.group, "Group documents if necessary");
        ui.add_enabled_ui(self.group, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.project, false, "By document kind");
                ui.radio_value(&mut self.project, true, "By project");
            })
        });
        ui.checkbox(&mut self.multiline, "Multiline documents bar");
        ui.checkbox(&mut self.remember, "Remember window for each document kind");
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Tree<T> {
    Tabs {
        region: Id,
        views: Vec<T>,
        selected: T,
    },
    Split {
        vertical: bool,
        fraction: f32,
        children: Box<[Tree<T>; 2]>,
    },
}
use Tree::*;
impl<T: Clone + PartialEq> Tree<T> {
    fn map<U: Clone>(&self, convert: &mut impl FnMut(&T) -> Option<U>) -> Option<Tree<U>> {
        match self {
            Tabs {
                region,
                views,
                selected,
            } => {
                let mut items = Vec::new();
                let mut active = None;
                for v in views {
                    if let Some(u) = convert(v) {
                        if v == selected {
                            active = Some(u.clone())
                        }
                        items.push(u)
                    }
                }
                Some(Tabs {
                    region: *region,
                    selected: active.or_else(|| items.first().cloned())?,
                    views: items,
                })
            }
            Split {
                vertical,
                fraction,
                children,
            } => match (children[0].map(convert), children[1].map(convert)) {
                (Some(a), Some(b)) => Some(Split {
                    vertical: *vertical,
                    fraction: fraction.clamp(0.01, 0.99),
                    children: Box::new([a, b]),
                }),
                (a, b) => a.or(b),
            },
        }
    }
}
impl Tree<ViewKey> {
    fn tabs(v: ViewKey) -> Self {
        Tabs {
            region: Id::new_v4(),
            views: vec![v],
            selected: v,
        }
    }
    fn leaves(&self) -> Vec<(Id, &[ViewKey], ViewKey)> {
        match self {
            Tabs {
                region,
                views,
                selected,
            } => vec![(*region, views, *selected)],
            Split { children, .. } => children.iter().flat_map(Self::leaves).collect(),
        }
    }
    fn leaf(&mut self, id: Id) -> Option<&mut Self> {
        match self {
            Tabs { region, .. } if *region == id => Some(self),
            Split { children, .. } => children.iter_mut().find_map(|t| t.leaf(id)),
            _ => None,
        }
    }
    fn tile(views: &[ViewKey], columns: usize) -> Self {
        if views.len() == 1 {
            return Self::tabs(views[0]);
        }
        let rows = views.len().div_ceil(columns);
        let vertical = rows == 1;
        let n = if vertical { views.len() } else { rows };
        let cut = if vertical { n / 2 } else { n / 2 * columns };
        Split {
            vertical,
            fraction: (n / 2) as f32 / n as f32,
            children: Box::new([
                Self::tile(&views[..cut], columns),
                Self::tile(&views[cut..], columns),
            ]),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Host<T> {
    id: Id,
    tree: Tree<T>,
    current: Id,
    bounds: [f32; 4],
}
impl<T: Clone + PartialEq> Host<T> {
    fn map<U: Clone>(&self, convert: &mut impl FnMut(&T) -> Option<U>) -> Option<Host<U>> {
        Some(Host {
            id: self.id,
            tree: self.tree.map(convert)?,
            current: self.current,
            bounds: self.bounds,
        })
    }
}
fn detached_bounds(point: Option<Pos2>) -> [f32; 4] {
    let Some(p) = point else {
        return [120., 110., 960., 680.];
    };
    [p.x - 80., p.y - 25., 960., 680.]
}
impl Host<ViewKey> {
    fn new(id: Id, v: ViewKey) -> Self {
        let tree = Tree::tabs(v);
        Self {
            id,
            current: tree.leaves()[0].0,
            tree,
            bounds: detached_bounds(None),
        }
    }
    fn active(&self) -> ViewKey {
        let leaves = self.tree.leaves();
        leaves
            .iter()
            .find(|l| l.0 == self.current)
            .unwrap_or(&leaves[0])
            .2
    }
    fn views(&self) -> Vec<ViewKey> {
        self.tree
            .leaves()
            .into_iter()
            .flat_map(|l| l.1.iter().copied())
            .collect()
    }
    fn insert(&mut self, r: Id, v: ViewKey, before: Option<ViewKey>) {
        let Some(Tabs {
            views, selected, ..
        }) = self.tree.leaf(r)
        else {
            return;
        };
        if !views.contains(&v) {
            let i = views
                .iter()
                .position(|&a| Some(a) == before)
                .unwrap_or(views.len());
            views.insert(i, v)
        }
        *selected = v;
        self.current = r
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(in crate::desktop::ui) struct Saved {
    hosts: Vec<Host<String>>,
    remember: HashMap<String, Id>,
}
#[derive(Default)]
pub(super) struct Windows {
    hosts: Vec<Host<ViewKey>>,
    active: Option<ViewKey>,
    remember: HashMap<String, Id>,
    fullscreen: HashSet<Id>,
    normal: HashMap<Id, (Pos2, Rect)>,
    drag: Option<drag::Drag>,
    targets: Vec<Target>,
    chrome: Vec<(Id, Rect)>,
    covered: Vec<Rect>,
    focus: Option<Id>,
    arrange: HashMap<Id, Rect>,
    relocate: HashMap<Id, (Rect, u8)>,
    launched: HashMap<Id, [f32; 4]>,
    pub drawn: bool,
    legacy: Option<(bool, f32)>,
}
struct Target {
    region: Id,
    host: Id,
    rect: Rect,
    before: Option<ViewKey>,
}
struct Item {
    key: ViewKey,
    label: String,
    name: String,
    path: String,
    project: String,
    kind: &'static str,
    persistent: String,
    editable: bool,
}
const MAIN: Id = Id::nil();
fn viewport(id: Id) -> ViewportId {
    if id == MAIN {
        ViewportId::ROOT
    } else {
        ViewportId::from_hash_of(("design", id))
    }
}
impl Windows {
    pub fn rebase(&mut self, transform: impl Fn(ViewKey) -> ViewKey) {
        self.hosts = self
            .hosts
            .iter()
            .filter_map(|h| h.map(&mut |&v| Some(transform(v))))
            .collect();
        self.active = self.active.map(transform);
        self.drag = None;
    }
    pub fn keep_open(&self, ctx: &egui::Context) {
        if self.drawn {
            return;
        }
        for (&id, &bounds) in &self.launched {
            surface::design(ctx, viewport(id), "Copperfold", bounds, |ui, _| {
                ui.centered_and_justified(|ui| {
                    ui.label("Complete the current task in the main window.")
                });
            });
        }
    }

    fn find(&self, v: ViewKey) -> Option<(Id, Id)> {
        self.hosts.iter().find_map(|h| {
            h.tree
                .leaves()
                .iter()
                .find(|l| l.1.contains(&v))
                .map(|l| (h.id, l.0))
        })
    }
    fn focused(&self) -> Id {
        self.active.and_then(|v| self.find(v)).map_or(MAIN, |x| x.0)
    }
    pub fn reveal(&mut self, v: ViewKey) {
        if let Some((id, _)) = self.find(v) {
            self.focus = Some(id)
        }
    }
    // A native title-bar click focuses the shell, not the selected view in
    // another OS window. Menus, panels and navigation remain workspace-wide.
    pub fn main_editor_input(&self, ui: &egui::Ui) -> bool {
        self.destination() == ViewportId::ROOT && ui.input(|i| i.focused)
    }
    pub fn destination(&self) -> ViewportId {
        viewport(self.focused())
    }
    // Inactive tabs are open documents. A full-screen pane can explicitly
    // hide sibling panes without closing their tabs.
    pub(super) fn hidden_by_fullscreen(&self, view: ViewKey) -> bool {
        self.hosts.iter().any(|host| {
            self.fullscreen.contains(&host.id)
                && host
                    .tree
                    .leaves()
                    .iter()
                    .any(|(region, tabs, _)| *region != host.current && tabs.contains(&view))
        })
    }
    pub fn visible(&self, v: ViewKey) -> bool {
        self.hosts.iter().any(|h| {
            h.tree
                .leaves()
                .iter()
                .any(|l| l.2 == v && (!self.fullscreen.contains(&h.id) || h.current == l.0))
        })
    }
    fn prune(&mut self, mut keep: impl FnMut(ViewKey) -> bool) {
        self.hosts = self
            .hosts
            .iter()
            .filter_map(|h| h.map(&mut |&v| keep(v).then_some(v)))
            .collect();
        for h in &mut self.hosts {
            if h.tree.leaf(h.current).is_none() {
                h.current = h.tree.leaves()[0].0
            }
        }
    }
    fn sync(&mut self, items: &[Item], active: Option<ViewKey>, remember: bool) {
        let old = self.focused();
        self.prune(|v| items.iter().any(|i| i.key == v));
        self.remember
            .retain(|_, id| *id == MAIN || self.hosts.iter().any(|h| h.id == *id));
        for i in items {
            if self.find(i.key).is_some() {
                continue;
            }
            let id = if remember {
                self.remember.get(i.kind).copied().unwrap_or(old)
            } else {
                old
            };
            if let Some(h) = self.hosts.iter_mut().find(|h| h.id == id) {
                h.insert(h.current, i.key, None)
            } else if let Some(h) = self.hosts.iter_mut().find(|h| h.id == MAIN) {
                h.insert(h.current, i.key, None)
            } else {
                self.hosts.push(Host::new(MAIN, i.key))
            }
        }
        if let Some(v) = active
            && let Some((id, r)) = self.find(v)
        {
            if old != id || self.active != active {
                self.focus = Some(id)
            }
            self.hosts
                .iter_mut()
                .find(|h| h.id == id)
                .unwrap()
                .insert(r, v, None);
        }
        self.active = active;
        self.focus = self
            .focus
            .filter(|id| *id == MAIN || self.hosts.iter().any(|h| h.id == *id));
        self.relocate
            .retain(|id, _| *id == MAIN || self.hosts.iter().any(|h| h.id == *id));
        self.arrange
            .retain(|id, _| *id == MAIN || self.hosts.iter().any(|h| h.id == *id));
        // Main survives the loss of its last tab. Keep its native state until
        // the renderer issues the matching Fullscreen(false) command.
        self.fullscreen
            .retain(|id| *id == MAIN || self.hosts.iter().any(|h| h.id == *id));
        self.normal
            .retain(|id, _| *id == MAIN || self.hosts.iter().any(|h| h.id == *id));
        self.launched
            .retain(|id, _| self.hosts.iter().any(|h| h.id == *id));
        self.drag = self
            .drag
            .filter(|d| self.find(d.view).is_some_and(|(id, _)| id == d.source));
    }
    fn save(&self, items: &[Item]) -> Saved {
        Saved {
            hosts: self
                .hosts
                .iter()
                .filter_map(|h| {
                    h.map(&mut |&v| {
                        items
                            .iter()
                            .find(|i| i.key == v)
                            .map(|i| i.persistent.clone())
                    })
                })
                .collect(),
            remember: self.remember.clone(),
        }
    }
    fn restore(&mut self, s: &Saved, items: &[Item]) {
        let mut seen = HashSet::new();
        let mut ids = HashSet::new();
        let mut regions = HashSet::new();
        let mut hosts = vec![];
        for h in &s.hosts {
            let Some(h) = h.map(&mut |path| {
                items
                    .iter()
                    .find(|i| i.persistent == *path && seen.insert(i.key))
                    .map(|i| i.key)
            }) else {
                continue;
            };
            if !ids.insert(h.id) || h.tree.leaves().iter().any(|l| !regions.insert(l.0)) {
                return;
            }
            hosts.push(h)
        }
        *self = Self {
            hosts,
            remember: s.remember.clone(),
            ..Default::default()
        };
    }
    fn can_split(&self, v: ViewKey) -> bool {
        self.hosts.iter().any(|h| {
            let leaves = h.tree.leaves();
            leaves
                .iter()
                .any(|l| l.1.contains(&v) && (l.1.len() > 1 || leaves.len() == 2))
        })
    }
    fn split(&mut self, v: ViewKey, vertical: bool) {
        let Some((id, r)) = self.find(v) else { return };
        let h = self.hosts.iter_mut().find(|h| h.id == id).unwrap();
        let t = h.tree.leaf(r).unwrap();
        if let Tabs { views, .. } = t
            && views.len() > 1
        {
            *t = Split {
                vertical,
                fraction: 0.5,
                children: Box::new([
                    t.map(&mut |&k| (k != v).then_some(k)).unwrap(),
                    Tree::tabs(v),
                ]),
            };
        } else if h.tree.leaves().len() == 2
            && let Split { vertical: dir, .. } = &mut h.tree
        {
            *dir = vertical
        }
    }
    fn move_tab(
        &mut self,
        v: ViewKey,
        target: Option<(Id, Id, Option<ViewKey>)>,
        kind: &str,
        position: Option<Pos2>,
    ) {
        let Some((source, region)) = self.find(v) else {
            return;
        };
        if let Some((id, r, before)) = target {
            if before == Some(v)
                || !self
                    .hosts
                    .iter()
                    .any(|h| h.id == id && h.tree.leaves().iter().any(|l| l.0 == r))
            {
                return;
            }
            if source == id && region == r {
                let h = self.hosts.iter_mut().find(|h| h.id == id).unwrap();
                if let Some(Tabs { views, .. }) = h.tree.leaf(r) {
                    views.retain(|&k| k != v)
                }
            } else {
                self.prune(|k| k != v)
            }
            self.hosts
                .iter_mut()
                .find(|h| h.id == id)
                .unwrap()
                .insert(r, v, before);
            self.remember.insert(kind.into(), id);
            self.focus = Some(id);
        } else {
            self.prune(|k| k != v);
            let id = Id::new_v4();
            let mut h = Host::new(id, v);
            h.bounds = detached_bounds(position);
            self.hosts.push(h);
            self.remember.insert(kind.into(), id);
            self.focus = Some(id);
        }
    }
    fn merge(&mut self) {
        let views: Vec<_> = self.hosts.iter().flat_map(Host::views).collect();
        if let Some(&first) = views.first() {
            let mut h = Host::new(MAIN, first);
            for v in views {
                h.insert(h.current, v, None)
            }
            if let Some(v) = self.active {
                h.insert(h.current, v, None)
            }
            self.hosts = vec![h];
            self.focus = Some(MAIN);
            for dest in self.remember.values_mut() {
                *dest = MAIN
            }
        }
    }
}

enum Action {
    Select(ViewKey),
    Close(ViewKey),
    Same(&'static str),
    All,
    Save(ViewKey, free::Action),
    SaveAll,
    Divide(ViewKey, bool),
    Tile(Id, Option<bool>),
    Merge,
    Detach(ViewKey),
    CloseWindow(Id),
    Full(Id),
    Arrange(bool),
    Zoom(Option<f32>),
}
use Action::*;

impl Windows {
    fn tile(&mut self, id: Id, direction: Option<bool>) {
        if let Some(h) = self.hosts.iter_mut().find(|h| h.id == id) {
            let views = h.views();
            if views.len() < 2 {
                return;
            }
            let n = views.len();
            let columns = direction.map_or_else(
                || (n as f32).sqrt().ceil() as usize,
                |vertical| if vertical { n } else { 1 },
            );
            let v = h.active();
            h.tree = Tree::tile(&views, columns);
            h.current = h.tree.leaves().iter().find(|l| l.2 == v).unwrap().0;
        }
    }
    fn peers(&self, id: Id) -> bool {
        self.hosts.iter().any(|h| h.id == id && h.views().len() > 1)
    }
    fn multiple(&self) -> bool {
        self.hosts
            .iter()
            .any(|h| h.id != MAIN || matches!(h.tree, Tree::Split { .. }))
    }
    fn window_menu(&self, ui: &mut egui::Ui, id: Id) -> Option<Action> {
        for (label, enabled, a) in [
            ("Tile All    Shift+F4", self.peers(id), Tile(id, None)),
            ("Tile Horizontally", self.peers(id), Tile(id, Some(false))),
            ("Tile Vertically", self.peers(id), Tile(id, Some(true))),
            ("Merge All", self.multiple(), Merge),
            (
                "Arrange All Windows Horizontally",
                self.hosts.iter().any(|h| h.id != MAIN),
                Arrange(false),
            ),
            (
                "Arrange All Windows Vertically",
                self.hosts.iter().any(|h| h.id != MAIN),
                Arrange(true),
            ),
        ] {
            if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                ui.close();
                return Some(a);
            }
        }
        ui.separator();
        None
    }
}

// A standalone file collection has no project client. Both paths share the
// layout, bar and window host, and dispatch to their existing review owners.
enum Session<'a> {
    Project(&'a mut DesktopApp),
    Loose(
        &'a mut free::Files,
        &'a mut Navigation,
        &'a Preferences,
        &'a mut bool,
    ),
}
impl Session<'_> {
    fn prefs(&self) -> &Preferences {
        match self {
            Self::Project(a) => &a.preferences,
            Self::Loose(_, _, p, _) => p,
        }
    }
    fn files(&mut self) -> &mut free::Files {
        match self {
            Self::Project(a) => &mut a.free,
            Self::Loose(f, ..) => f,
        }
    }
    fn active(&self) -> Option<ViewKey> {
        match self {
            Self::Project(a) => a.active_view().map(|v| v.owned(a.session())),
            Self::Loose(f, ..) => f.active.map(Free),
        }
    }
    fn items(&self) -> Vec<Item> {
        let (nav, files, project) = match self {
            Self::Project(a) => (&a.documents.nav, &a.free, Some(&**a)),
            Self::Loose(f, n, ..) => (&**n, &**f, None),
        };
        nav.order
            .iter()
            .filter_map(|&v| {
                if let Free(id) = v {
                    let path = files.file_path(id)?;
                    return Some(Item {
                        key: v,
                        label: files.short_label(id),
                        name: path.file_name()?.to_string_lossy().into(),
                        path: path.display().to_string(),
                        kind: files.kind(id),
                        project: "Free Documents".into(),
                        persistent: format!("free:{}", path.display()),
                        editable: files.design(id),
                    });
                }
                let a = project?;
                let key = v.owned(a.session());
                let Other(id, _) = key else { return None };
                let owner = a.editors().find(|o| o.session() == id)?;
                let manifest = &owner.client.record.manifest_path;
                let mut path = manifest.clone();
                let name = if let Document(t) = v.local() {
                    if let Some(d) = owner
                        .state
                        .as_ref()?
                        .manifest
                        .documents
                        .iter()
                        .find(|d| Some(d.id) == owner.document_id(t))
                    {
                        path = manifest.parent()?.join(&d.path);
                    }
                    owner.document_name(t)
                } else {
                    owner.view_label(v.local())
                };
                let project = format!(
                    "{} · {}",
                    manifest.file_stem()?.to_string_lossy(),
                    a.owner_suffix(owner)
                );
                Some(Item {
                    key,
                    label: a.short_group_label(v),
                    name,
                    path: path.display().to_string(),
                    project,
                    kind: v.kind(),
                    persistent: format!(
                        "{}:{:?}:{}",
                        manifest.display(),
                        v.local(),
                        match v.local() {
                            Document(t) => owner.document_id(t).unwrap_or_default(),
                            _ => owner.state.as_ref()?.manifest.id,
                        }
                    ),
                    editable: true,
                })
            })
            .collect()
    }
    fn select(&mut self, v: ViewKey) -> bool {
        match self {
            Self::Project(a) => {
                let local = if matches!(v,Other(id,_) if id==a.session()) {
                    v.local()
                } else {
                    v
                };
                if a.active_view() == Some(local) {
                    return true;
                }
                a.cancel_sequence();
                if a.dragging || a.placement_paused || a.free.gesture() {
                    a.open_feedback(
                        "Finish or cancel the current gesture to switch documents.".into(),
                    );
                    return false;
                }
                if !a.documents.nav.order.contains(&local) {
                    return false;
                }
                a.activate(local)
            }
            Self::Loose(f, n, ..) => {
                if let Free(id) = v {
                    f.select(n, id)
                }
                f.active.map(Free) == Some(v)
            }
        }
    }
    fn command(&mut self, ctx: &egui::Context, a: Action, w: &mut Windows, items: &[Item]) {
        use group::Scope;
        match a {
            Select(v) => {
                if self.select(v) {
                    w.focus = w.find(v).map(|t| t.0)
                }
            }
            Divide(v, vertical) => {
                if self.select(v) {
                    w.split(v, vertical)
                }
            }
            Tile(id, direction) => w.tile(id, direction),
            Merge => w.merge(),
            Full(id) => w.toggle_full(ctx, id),
            Arrange(vertical) => w.arrange(ctx, vertical),
            Detach(v) => {
                if let Some(i) = items.iter().find(|i| i.key == v)
                    && self.select(v)
                {
                    w.move_tab(v, None, i.kind, None)
                }
            }
            Zoom(value) => {
                if let Self::Project(app) = self {
                    if value.is_some() {
                        app.zoom_request = value
                    } else {
                        app.fit_view = Some(FitTarget::Document)
                    }
                }
            }
            Save(v, action) => match (self, v) {
                (Self::Project(app), Free(id)) => app.free_action(id, action),
                (Self::Project(app), Other(id, _)) => {
                    if let Some(owner) = app.owner_mut(id) {
                        match v.local() {
                            Document(t) => owner.save_tab(t),
                            Constraint(i) => {
                                owner.save_requirement(i);
                            }
                            _ => {}
                        }
                    }
                }
                (Self::Loose(f, n, ..), Free(id)) => {
                    if f.execute(id, action) && action == free::Action::As {
                        f.select(n, id)
                    }
                }
                _ => {}
            },
            SaveAll => match self {
                Self::Project(app) => app.group.close = Some(Scope::Save),
                Self::Loose(f, ..) => f.save_all(),
            },
            Close(v) => match self {
                Self::Project(app) => app.close_view(
                    ctx,
                    if matches!(v,Other(id,_) if id==app.session()) {
                        v.local()
                    } else {
                        v
                    },
                ),
                Self::Loose(f, n, p, _) => {
                    if let Free(id) = v {
                        f.close(n, p, id)
                    }
                }
            },
            All | Same(_) | CloseWindow(_) => {
                let targets: Vec<_> = items
                    .iter()
                    .filter(|i| match a {
                        Same(k) => i.kind == k,
                        CloseWindow(id) => w.find(i.key).is_some_and(|x| x.0 == id),
                        _ => true,
                    })
                    .map(|i| i.key)
                    .collect();
                if targets.is_empty() {
                    return;
                }
                match self {
                    Self::Project(app) => {
                        app.group.close = Some(match a {
                            All => Scope::Documents(None),
                            Same(k) => Scope::Same(k),
                            _ => {
                                for child in app.group.parked.values_mut() {
                                    child.group.window_targets = targets.clone()
                                }
                                app.group.window_targets = targets;
                                Scope::Window
                            }
                        });
                    }
                    Self::Loose(f, n, p, _) => {
                        let ids: Vec<_> = targets
                            .iter()
                            .filter_map(|v| if let Free(id) = v { Some(*id) } else { None })
                            .collect();
                        if !f.close_selection(ids.clone(), false) {
                            f.finish_tabs(n, p, ids)
                        }
                    }
                }
            }
        }
    }
    fn content(&mut self, ui: &mut egui::Ui, v: ViewKey) {
        let active = self.active() == Some(v);
        if let Free(id) = v {
            if active {
                if let Self::Project(a) = self {
                    if a.drc_report_tab(ui, id) {
                        return;
                    }
                    a.check_placement(ui)
                }
                if self.files().content(ui) {
                    match self {
                        Self::Project(a) => {
                            a.picker = Some(project_picker::Picker::recent(Some(
                                &a.client.record.manifest_path,
                            )))
                        }
                        Self::Loose(_, _, _, open) => **open = true,
                    }
                }
            } else {
                self.files().passive(ui, id)
            }
            return;
        }
        let (Self::Project(a), Other(id, _)) = (self, v) else {
            return;
        };
        let Some(owner) = a.owner_mut(id) else { return };
        match v.local() {
            Document(t) if active || t.is_design() => owner.pane_content(ui, t, active),
            Document(t) if t.library().is_some() => {
                ui.disable();
                owner.project_library(ui, t.library().unwrap())
            }
            Constraint(i) if active => owner.requirements_view(ui, i),
            _ => {
                ui.disable();
                owner.passive_view(ui, v.local())
            }
        }
    }
}
impl DesktopApp {
    pub(super) fn design_space(&mut self, ui: &mut egui::Ui) {
        self.sync_navigation();
        Session::Project(self).show(ui);
        // Rules dialog mode intentionally has no document tab. Render the
        // floating editor independently of the window tree's tab dispatch.
        if self.flow.dialog && self.flow.open[1] && self.flow.active == Some(1) {
            self.requirements_view(ui, 1);
        }
    }
    pub(super) fn full_button(&mut self, ui: &mut egui::Ui) {
        let w = &mut self.free.windows;
        let id = w.focused();
        if ui
            .add_enabled(
                w.fullscreen.contains(&id)
                    || self.free.active.is_some()
                    || self.tab.is_design()
                    || self.tab.library().is_some(),
                egui::Button::new("Full Screen    Alt+F5"),
            )
            .clicked()
        {
            w.toggle_full(ui.ctx(), id);
            ui.close()
        }
    }
    pub(super) fn window_arrangement(&mut self, ui: &mut egui::Ui) {
        self.free.windows.menu(ui)
    }
    pub(super) fn window_keys(&mut self, ui: &mut egui::Ui) {
        self.free.windows.keys(ui, MAIN);
        if ui.is_enabled()
            && ui.memory(|m| m.top_modal_layer().is_none())
            && free::exact_key(ui, egui::Key::F4, |m| m.alt && !m.ctrl && !m.shift)
        {
            self.group.close = Some(group::Scope::Exit)
        }
        if ui.is_enabled()
            && !ui.ctx().text_edit_focused()
            && ui.memory(|m| m.top_modal_layer().is_none())
            && let Some(step) = diagnostics::message_key(ui)
        {
            self.step_message(step)
        }
    }
}
impl free::Files {
    pub(super) fn design_space(
        &mut self,
        ui: &mut egui::Ui,
        nav: &mut Navigation,
        prefs: &Preferences,
        open: &mut bool,
    ) {
        nav.sync(self.views().collect(), self.active.map(Free));
        Session::Loose(self, nav, prefs, open).show(ui)
    }
}
impl DesktopApp {
    fn passive_view(&mut self, ui: &mut egui::Ui, v: ViewKey) {
        match v {
            Constraint(i) => self.requirements_view(ui, i),
            Document(Tab::Stackup) => self.stack_editor(ui, false),
            Document(Tab::Bom) => self.bom_editor(ui),
            Document(Tab::OutputJob(id)) => {
                if let Some(s) = self.state.as_ref().and_then(|s| s.job_view(id).ok()) {
                    if self.tab == Tab::OutputJob(id) {
                        self.output_job_editor(ui, &s)
                    } else if ui
                        .button(format!(
                            "Activate {} · {}",
                            self.document_name(Tab::OutputJob(id)),
                            s.output_job.name
                        ))
                        .clicked()
                    {
                        self.select_tab(Tab::OutputJob(id));
                    }
                }
            }
            Document(Tab::Drawing(id)) => self.drawing_peer(ui, id),
            _ => {}
        }
    }
}

impl Saved {
    pub(in crate::desktop::ui) fn valid(&self) -> bool {
        fn valid_tree(
            t: &Tree<String>,
            regions: &mut HashSet<Id>,
            views: &mut HashSet<String>,
        ) -> bool {
            match t {
                Tabs {
                    region,
                    selected,
                    views: list,
                } => {
                    !region.is_nil()
                        && regions.insert(*region)
                        && list.contains(selected)
                        && list
                            .iter()
                            .all(|v| !v.is_empty() && views.insert(v.clone()))
                }
                Split {
                    fraction, children, ..
                } => {
                    *fraction > 0.
                        && *fraction < 1.
                        && children.iter().all(|t| valid_tree(t, regions, views))
                }
            }
        }
        let mut ids = HashSet::new();
        let mut regions = HashSet::new();
        let mut views = HashSet::new();
        self.hosts.iter().all(|h| {
            ids.insert(h.id)
                && h.bounds.iter().all(|v| v.is_finite())
                && h.bounds[2..].iter().all(|d| *d > 0. && *d <= 65536.)
                && valid_tree(&h.tree, &mut regions, &mut views)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn item(key: ViewKey, name: &str) -> Item {
        Item {
            key,
            label: name.into(),
            name: name.into(),
            path: name.into(),
            project: "Free Documents".into(),
            kind: "Schematic",
            persistent: name.into(),
            editable: true,
        }
    }
    #[test]
    fn windows_split_move_tile_remember_restore_and_replace() {
        let doc = Document(Tab::Schematic);
        let a = doc.owned(Id::new_v4());
        let b = doc.owned(Id::new_v4());
        let c = Free(Id::new_v4());
        let mut w = Windows::default();
        let items = [item(a, "A"), item(b, "B"), item(c, "C")];
        w.sync(&items[..1], Some(a), false);
        assert!(!w.can_split(a));
        w.sync(&items[..2], Some(a), false);
        w.split(b, true);
        w.sync(&items[..2], Some(b), false);
        assert_ne!(w.find(a), w.find(b));
        w.split(b, false);
        assert!(matches!(
            w.hosts[0].tree,
            Split {
                vertical: false,
                ..
            }
        ));
        w.move_tab(b, None, "Schematic", None);
        w.sync(&items[..2], Some(a), true);
        w.sync(&items, Some(c), true);
        assert_eq!(w.find(b), w.find(c));
        assert_ne!(w.focused(), MAIN);
        let id = w.focused();
        w.tile(id, None);
        w.sync(&items, Some(c), true);
        assert_ne!(w.find(b), w.find(c));
        let saved = w.save(&items);
        assert!(saved.valid());
        let saved = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        let mut restored = Windows::default();
        restored.restore(&saved, &items[..2]);
        restored.sync(&items[..2], Some(b), false);
        assert_eq!(restored.find(b), w.find(b));
        assert!(restored.find(c).is_none());
        restored.merge();
        assert_eq!(restored.find(a), restored.find(b));
        let (host, region) = restored.find(a).unwrap();
        restored.move_tab(b, Some((host, region, Some(a))), "Schematic", None);
        assert_eq!(restored.hosts[0].views(), vec![b, a]);
        let replacement = doc.owned(Id::new_v4());
        w.sync(
            &[item(a, "A"), item(replacement, "B")],
            Some(replacement),
            true,
        );
        assert_eq!(w.focused(), MAIN);
        assert!(w.find(b).is_none() && w.find(c).is_none())
    }
    #[test]
    fn windows_balanced_tiling_never_duplicates_or_omits() {
        for count in 1..=22 {
            let views: Vec<_> = (0..count).map(|_| Free(Id::new_v4())).collect();
            for columns in [1, count, (count as f32).sqrt().ceil() as usize] {
                let tree = Tree::tile(&views, columns);
                assert_eq!(tree.leaves().iter().map(|l| l.2).collect::<Vec<_>>(), views);
            }
        }
    }
}
