//! Layout membership is independent of visibility. Closing or switching editors
//! never removes a leaf. Only a committed move can change the topology.
use super::*;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(in crate::desktop::ui) enum Tree {
    Tabs {
        tabs: Vec<PanelTab>,
        active: PanelTab,
    },
    Split {
        across: bool,
        ratio: f32,
        children: Box<[Tree; 2]>,
    },
}
impl Tree {
    pub(super) fn stack(tabs: Vec<PanelTab>) -> Self {
        Self::Tabs {
            active: tabs[0],
            tabs,
        }
    }
    fn collect(&self, out: &mut Vec<PanelTab>) {
        match self {
            Self::Tabs { tabs, .. } => out.extend(tabs),
            Self::Split { children, .. } => {
                for child in children.iter() {
                    child.collect(out)
                }
            }
        }
    }
    pub(super) fn tabs(&self) -> Vec<PanelTab> {
        let mut out = vec![];
        self.collect(&mut out);
        out
    }
    pub(in crate::desktop::ui) fn contains(&self, t: PanelTab) -> bool {
        match self {
            Self::Tabs { tabs, .. } => tabs.contains(&t),
            Self::Split { children, .. } => children.iter().any(|c| c.contains(t)),
        }
    }
    fn valid(&self) -> bool {
        match self {
            Self::Tabs { tabs, active } => tabs.contains(active),
            Self::Split {
                ratio, children, ..
            } => (0.1..=0.9).contains(ratio) && children.iter().all(Self::valid),
        }
    }
    pub(super) fn stack_mut(&mut self, t: PanelTab) -> &mut Self {
        match self {
            Self::Tabs { .. } => self,
            Self::Split { children, .. } => {
                let i = usize::from(children[1].contains(t));
                children[i].stack_mut(t)
            }
        }
    }
    // Only a frame can receive a drop. Tabs contain PanelTab values, never
    // another tree. A side drop preserves the entire original stack.
    fn split_frame(&mut self, moving: Self, side: usize) {
        debug_assert!(matches!(self, Self::Tabs { .. }));
        let mut children = Box::new([self.clone(), moving]);
        if side.is_multiple_of(2) {
            children.swap(0, 1)
        }
        *self = Self::Split {
            across: side < 2,
            ratio: 0.5,
            children,
        };
    }
    fn merge_tabs(&mut self, moving: Self, placement: Option<(PanelTab, bool)>) {
        let Self::Tabs { tabs, active } = self else {
            unreachable!("expected a tab frame")
        };
        let at = placement.map_or(tabs.len(), |(anchor, after)| {
            tabs.iter()
                .position(|p| *p == anchor)
                .expect("anchor belongs to frame")
                + usize::from(after)
        });
        let incoming = moving.tabs();
        *active = if let Self::Tabs { active, .. } = moving {
            active
        } else {
            incoming[0]
        };
        tabs.splice(at..at, incoming);
    }
    pub(in crate::desktop::ui) fn activate(&mut self, t: PanelTab) {
        if let Self::Tabs { active, .. } = self.stack_mut(t) {
            *active = t
        }
    }
    pub(super) fn active(&self) -> PanelTab {
        match self {
            Self::Tabs { active, .. } => *active,
            Self::Split { children, .. } => children[0].active(),
        }
    }
    pub(super) fn subtree(&self, a: PanelTab, b: PanelTab) -> &Self {
        if let Self::Split { children, .. } = self {
            for n in children.iter() {
                if n.contains(a) && n.contains(b) {
                    return n.subtree(a, b);
                }
            }
        }
        self
    }
    pub(super) fn visible(&self, allowed: &[PanelTab]) -> Option<Self> {
        match self {
            Self::Tabs { tabs, active } => {
                let tabs: Vec<_> = tabs
                    .iter()
                    .copied()
                    .filter(|t| allowed.contains(t))
                    .collect();
                let first = *tabs.first()?;
                Some(Self::Tabs {
                    active: if tabs.contains(active) {
                        *active
                    } else {
                        first
                    },
                    tabs,
                })
            }
            Self::Split {
                across,
                ratio,
                children,
            } => match (children[0].visible(allowed), children[1].visible(allowed)) {
                (Some(a), Some(b)) => Some(Self::Split {
                    across: *across,
                    ratio: *ratio,
                    children: Box::new([a, b]),
                }),
                (a, b) => a.or(b),
            },
        }
    }
    pub(super) fn resize(&mut self, a: PanelTab, b: PanelTab, r: f32) {
        if let Self::Split {
            children, ratio, ..
        } = self
        {
            if children[0].contains(a) && children[1].contains(b) {
                *ratio = r
            } else {
                for c in children.iter_mut() {
                    c.resize(a, b, r)
                }
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(in crate::desktop::ui) struct Host {
    pub tree: Option<Tree>,
    pub pinned: bool,
    pub size: f32,
    pub bounds: [f32; 4],
    pub maximized: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub separate: bool,
    #[serde(skip)]
    pub local: Option<Rect>,
    #[serde(skip)]
    pub passthrough: bool,
    #[serde(skip)]
    pub hidden: bool,
    #[serde(skip)]
    pub id: u64,
    // Never use a WM observation as the next frame's geometry request.
    // Configure events can trail the application by several frames.
    #[serde(skip)]
    pub launch: Option<[f32; 4]>,
}
impl Host {
    pub(in crate::desktop::ui) fn new(tabs: Vec<PanelTab>, size: f32) -> Self {
        Self {
            tree: (!tabs.is_empty()).then(|| Tree::stack(tabs)),
            pinned: true,
            size,
            bounds: [80., 80., 360., 500.],
            maximized: false,
            separate: false,
            local: None,
            passthrough: false,
            hidden: false,
            id: 0,
            launch: None,
        }
    }
    pub(super) fn tabs(&self) -> Vec<PanelTab> {
        self.tree.as_ref().map(Tree::tabs).unwrap_or_default()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(in crate::desktop::ui) struct Layout {
    pub version: u8,
    #[serde(deserialize_with = "load_hosts")]
    pub hosts: Vec<Host>,
    pub open: Vec<PanelTab>,
    pub blocked: [Vec<PanelTab>; 2],
    pub split: Option<(bool, f32)>,
    #[serde(default)]
    pub design: windows::Saved,
    pub status: bool,
    pub toolbar: bool,
    pub window: Option<([f32; 4], bool)>,
}
impl Default for Layout {
    fn default() -> Self {
        use PanelTab::*;
        let mut hosts = vec![
            Host::new(
                vec![
                    Projects, Navigator, SchFilter, PcbFilter, SchList, PcbList, Pcb, Violations,
                    SchLibrary, PcbLibrary,
                ],
                230.,
            ),
            Host::new(
                vec![Properties, Components, Manufacturer, Reuse, View],
                280.,
            ),
            Host::new(vec![], 180.),
            Host::new(vec![Messages], 170.),
        ];
        hosts[1].pinned = false;
        for (t, b) in [
            (Storage, [160., 120., 680., 530.]),
            (Differences, [230., 160., 850., 580.]),
            (Simulation, [120., 100., 780., 685.]),
        ] {
            let mut h = Host::new(vec![t], 280.);
            h.bounds = b;
            hosts.push(h)
        }
        Self {
            version: 1,
            hosts,
            open: vec![
                Projects, Navigator, Pcb, Properties, Components, View, SchLibrary, PcbLibrary,
            ],
            blocked: Default::default(),
            split: None,
            design: Default::default(),
            status: true,
            toolbar: true,
            window: None,
        }
    }
}
fn unique(tabs: &[PanelTab]) -> bool {
    tabs.iter().enumerate().all(|(i, t)| !tabs[..i].contains(t))
}
impl Layout {
    pub(in crate::desktop::ui) fn validate(&self) -> Result<()> {
        let bounds = |[x, y, w, h]: [f32; 4]| {
            x.is_finite()
                && y.is_finite()
                && (100.0..=65536.).contains(&w)
                && (80.0..=65536.).contains(&h)
        };
        ensure!(
            self.version == 1,
            "Unsupported desktop layout version {}",
            self.version
        );
        ensure!(
            self.design.valid()
                && self.hosts.len() >= 4
                && self.window.is_none_or(|(b, _)| bounds(b))
                && self.split.is_none_or(|(_, r)| (0.18..=0.82).contains(&r)),
            "Invalid desktop edges, geometry or editor split"
        );
        let tabs: Vec<_> = self.hosts.iter().flat_map(Host::tabs).collect();
        ensure!(
            tabs.len() == ALL.len()
                && unique(&tabs)
                && unique(&self.open)
                && self.blocked.iter().all(|b| unique(b)),
            "Missing or duplicate panel"
        );
        for (i, h) in self.hosts.iter().enumerate() {
            ensure!(
                bounds(h.bounds)
                    && (20.0..=65536.).contains(&h.size)
                    && h.tree.as_ref().map_or(i < 4, Tree::valid),
                "Invalid size, selection or split in panel group {}",
                i + 1
            );
            ensure!(
                i >= 4 || self.allows(i, &h.tabs()),
                "Panel disallows its current dock"
            );
        }
        Ok(())
    }
    pub(super) fn index(&self, t: PanelTab) -> usize {
        self.hosts
            .iter()
            .position(|h| h.tree.as_ref().is_some_and(|n| n.contains(t)))
            .expect("validated membership")
    }
    // The four edge hosts are frames even with a single panel. A detached
    // group retains its frame across editor changes and temporarily closed tabs.
    pub(super) fn standalone(&self, index: usize) -> bool {
        index >= 4
            && matches!(&self.hosts[index].tree, Some(Tree::Tabs { tabs, .. }) if tabs.len() == 1)
    }
    pub(super) fn allows(&self, index: usize, tabs: &[PanelTab]) -> bool {
        index >= 4 || tabs.iter().all(|t| !self.blocked[index / 2].contains(t))
    }
    pub(in crate::desktop::ui) fn set_open(&mut self, t: PanelTab, on: bool) {
        if on {
            if !self.open.contains(&t) {
                self.open.push(t)
            }
        } else {
            self.open.retain(|p| *p != t)
        }
    }
    pub(super) fn relocate(&mut self, moving: Tree, goal: Goal) -> bool {
        let members = moving.tabs();
        let src = self.index(members[0]);
        let mut dest = match goal {
            Goal::Edge(i) => i,
            Goal::Join(t, _) | Goal::Split(t, _) => self.index(t),
            Goal::Float(_) => self.hosts.len(),
        };
        if (!matches!(goal, Goal::Float(_)) && self.standalone(dest))
            || !self.allows(dest, &members)
            || matches!(goal,Goal::Join(t,_)|Goal::Split(t,_) if members.contains(&t))
        {
            return false;
        }
        if let Goal::Float(pos) = goal {
            if src >= 4 && self.hosts[src].tabs() == members {
                self.hosts[src].bounds[..2].copy_from_slice(&pos);
                self.hosts[src].maximized = false;
                return true;
            }
            let mut h = Host::new(vec![], 280.);
            h.bounds[..2].copy_from_slice(&pos);
            self.hosts.push(h);
        }
        let keep: Vec<_> = self.hosts[src]
            .tabs()
            .into_iter()
            .filter(|p| !members.contains(p))
            .collect();
        self.hosts[src].tree = self.hosts[src].tree.as_ref().and_then(|n| n.visible(&keep));
        if self.hosts[src].tree.is_none() && src >= 4 {
            self.hosts.remove(src);
            if src < dest {
                dest -= 1
            }
        }
        let target = &mut self.hosts[dest];
        target.hidden = false;
        let Some(root) = target.tree.as_mut() else {
            target.tree = Some(moving);
            return true;
        };
        // Resolve the receiving frame only after removing the source. A
        // panel ID locates a stack even when its siblings have collapsed.
        match goal {
            Goal::Split(anchor, side) => root.stack_mut(anchor).split_frame(moving, side),
            Goal::Join(anchor, after) => root
                .stack_mut(anchor)
                .merge_tabs(moving, Some((anchor, after))),
            Goal::Edge(_) => root.stack_mut(root.active()).merge_tabs(moving, None),
            Goal::Float(_) => unreachable!("a new floating host starts empty"),
        }
        true
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) enum Goal {
    Edge(usize),
    Join(PanelTab, bool),
    Split(PanelTab, usize),
    Float([f32; 2]),
}

// Earlier version-one layouts have no manufacturer panel. Keep their
// active tabs and open set, adding a closed sibling beside Components.
fn load_hosts<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Host>, D::Error> {
    let mut hosts = Vec::<Host>::deserialize(d)?;
    if !hosts.iter().flat_map(Host::tabs).any(|t| t == Manufacturer)
        && let Some(i) = hosts.iter().position(|h| h.tabs().contains(&Components))
    {
        // Adding a hidden sibling to a detached Components panel would
        // silently convert it to a floating group on upgrade.
        let standalone = i >= 4 && hosts[i].tabs().len() == 1;
        let dest = if standalone { 1 } else { i };
        let tree = hosts[dest]
            .tree
            .get_or_insert_with(|| Tree::stack(vec![Manufacturer]));
        if !tree.contains(Manufacturer) {
            let anchor = if standalone {
                tree.active()
            } else {
                Components
            };
            if let Tree::Tabs { tabs, .. } = tree.stack_mut(anchor) {
                tabs.push(Manufacturer);
            }
        }
    }
    Ok(hosts)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_standalone_components_stays_standalone() {
        let mut layout = Layout::default();
        assert!(layout.relocate(Tree::stack(vec![Components]), Goal::Float([20., 30.])));
        if let Some(Tree::Tabs { tabs, .. }) = &mut layout.hosts[1].tree {
            tabs.retain(|&t| t != Manufacturer);
        }
        let restored: Layout =
            serde_json::from_slice(&serde_json::to_vec(&layout).unwrap()).unwrap();
        restored.validate().unwrap();
        assert!(restored.standalone(restored.index(Components)));
        assert_eq!(restored.index(Manufacturer), 1);
    }
}
