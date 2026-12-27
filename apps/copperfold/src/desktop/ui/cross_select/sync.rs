use super::links::Links;
use super::*;

type Pin = (Id, Id);

#[derive(Default, Clone)]
pub(in crate::desktop::ui) struct State {
    pub pins: HashMap<Tab, Vec<Pin>>,
    pub channels: HashMap<Tab, Id>,
    pub zoom: HashMap<Tab, (Point, Point)>,
    // Only a confirmed component pick may initiate placement. Other explicit
    // requests (including remote rows) can still need a selection refresh.
    pub deliberate: bool,
    pub requested: bool,
    pub suppress: bool,
    pub context_single: Option<Id>,
    pub highlights: HashMap<Tab, Vec<Id>>,
    pub related: HashMap<Tab, Vec<Pin>>,
    pub dim: HashMap<Tab, u8>,
    pub masked: HashMap<Tab, HashSet<Id>>,
    // Select-off retains prior membership for inspection only. This set
    // never grants permission to pick or write a masked object.
    pub retained: HashMap<Tab, HashSet<Id>>,
    pub order: Vec<Id>,
    pub mirrored: HashSet<Tab>,
}
impl State {
    pub fn close(&mut self, tab: Tab) {
        self.channels.remove(&tab);
        self.mirrored.remove(&tab);
        self.pins.remove(&tab);
        self.zoom.remove(&tab);
        self.dim.remove(&tab);
        self.highlights.remove(&tab);
        self.related.remove(&tab);
        self.masked.remove(&tab);
        self.retained.remove(&tab);
    }
    pub fn allows(&self, tab: Tab, id: Id) -> bool {
        self.masked.get(&tab).is_none_or(|m| m.contains(&id))
    }
    pub(in crate::desktop::ui) fn clear_linked(&mut self) {
        self.zoom.clear();
        self.dim.retain(|t, _| self.masked.contains_key(t));
        self.highlights.retain(|t, _| self.masked.contains_key(t));
        self.related.retain(|t, _| self.masked.contains_key(t));
    }
    pub fn clear(&mut self) {
        self.retained.clear();
        self.dim.clear();
        self.highlights.clear();
        self.related.clear();
        self.masked.clear();
        self.zoom.clear();
    }
}

#[derive(Default, Clone)]
struct Members {
    ids: Vec<Id>,
    pins: Vec<Pin>,
    channels: HashSet<Id>,
    context: Vec<Id>,
    context_pins: Vec<Pin>,
}
impl Members {
    fn add(&mut self, id: Id, channel: Option<Id>) {
        if !self.ids.contains(&id) {
            self.ids.push(id);
        }
        self.channels.extend(channel);
    }
    fn pin(&mut self, key: Pin, channel: Option<Id>) {
        if !self.pins.contains(&key) {
            self.pins.push(key);
        }
        self.channels.extend(channel);
    }
    fn count(&self) -> usize {
        self.ids.len() + self.pins.len()
    }
}
type Groups = HashMap<Tab, Members>;

fn pcb_members(s: &ProjectState, n: Id) -> impl Iterator<Item = Id> + '_ {
    s.pcb
        .tracks
        .iter()
        .filter(move |p| p.net_id == n)
        .map(|p| p.id)
        .chain(
            s.pcb
                .vias
                .iter()
                .filter(move |p| p.net_id == n)
                .map(|p| p.id),
        )
        .chain(
            s.pcb
                .pads
                .iter()
                .filter(move |p| p.net_id == Some(n))
                .map(|p| p.id),
        )
}

pub(in crate::desktop::ui) fn pin_info(
    s: &ProjectState,
    (part, pin): Pin,
) -> Option<(Point, String)> {
    let c = s.schematic.components.iter().find(|c| c.id == part)?;
    let p = s
        .symbols
        .symbols
        .iter()
        .find(|sym| sym.id == c.symbol_id)?
        .pins
        .iter()
        .find(|p| p.id == pin && !p.hidden)?;
    Some((
        eda_engine::connectivity::pin_position(c, p.position),
        format!("{}-{} · {}", c.designator, p.number, p.name),
    ))
}

impl DesktopApp {
    pub(super) fn full_state(&self) -> ProjectState {
        let mut s = self.state.clone().unwrap();
        if let Some(full) = &self.documents.full_schematic {
            s.schematic = full.clone();
        }
        s
    }
    pub(in crate::desktop::ui) fn cross_allowed(&self, tab: Tab, s: &ProjectState) -> HashSet<Id> {
        if tab.is_schematic() && self.sch_filter.text.active() {
            return Default::default();
        }
        let pcb = tab == Tab::Pcb;
        let rows = if pcb {
            object_list::pcb_rows(s)
        } else {
            object_list::sheet_objects(s, &s.schematic)
        };
        let pref = if pcb {
            &self.preferences.pcb_mouse
        } else {
            &self.preferences.sheet_mouse
        };
        let visible = self.pick_mask();
        let mut locked = HashSet::new();
        if pcb {
            locked.extend(
                s.pcb
                    .components
                    .iter()
                    .filter(|c| board_move::locked(s, c.id))
                    .map(|c| c.id),
            );
            locked.extend(s.pcb.tracks.iter().filter(|t| t.locked).map(|t| t.id));
            locked.extend(s.pcb.vias.iter().filter(|v| v.locked).map(|v| v.id));
        }
        rows.into_iter()
            .filter(|r| {
                r.pickable(tab, self.pcb_ui.filter, self.sch_filter, visible)
                    && (!pref.shift
                        || self.navigation.primary.shift
                        || !pref.guarded.contains(r.kind))
                    && self
                        .documents
                        .filters
                        .get(&tab)
                        .is_none_or(|f| f.allows(r.id))
                    && self
                        .documents
                        .cross
                        .masked
                        .get(&tab)
                        .is_none_or(|ids| ids.contains(&r.id))
                    && !locked.contains(&r.id)
            })
            .map(|r| r.id)
            .collect()
    }

    fn source(&mut self, only: Option<Id>) -> Vec<(Id, Option<Id>)> {
        let mut picked = vec![];
        for &tab in &self.documents.tabs {
            if !tab.is_design() || tab.is_schematic() != self.tab.is_schematic() {
                continue;
            }
            if tab == self.tab {
                picked.extend(
                    self.selected_members()
                        .into_iter()
                        .map(|id| (id, self.documents.hierarchy.compiled)),
                );
            } else if let Some(ids) = self.documents.selections.get(&tab) {
                picked.extend(
                    ids.iter()
                        .map(|id| (*id, self.documents.cross.channels.get(&tab).copied())),
                );
            }
        }
        if let Some(id) = only {
            return vec![(id, self.documents.hierarchy.compiled)];
        }
        if self.tab.is_schematic() {
            let positions = self
                .documents
                .cross
                .order
                .iter()
                .enumerate()
                .map(|(i, id)| (*id, i))
                .collect::<HashMap<_, _>>();
            picked.sort_by_key(|(id, _)| positions.get(id).copied().unwrap_or(usize::MAX));
            self.documents.cross.order = picked.iter().map(|p| p.0).collect();
        }
        picked
    }

    fn add_network(
        &self,
        s: &ProjectState,
        links: &Links,
        groups: &mut Groups,
        rows: &HashSet<Id>,
        nets: &HashSet<Id>,
    ) {
        for net in &links.nets {
            if !rows.contains(&net.row) {
                continue;
            }
            for &(id, pin, _) in &net.pins {
                groups
                    .entry(self.tab_for_object(id))
                    .or_default()
                    .context_pins
                    .push((id, pin));
            }
            for &(id, channel) in &net.drawings {
                groups
                    .entry(self.tab_for_object(id))
                    .or_default()
                    .add(id, channel);
            }
        }
        for &n in nets {
            for id in pcb_members(s, n) {
                groups.entry(Tab::Pcb).or_default().add(id, None);
            }
        }
    }

    fn install(
        &mut self,
        s: &ProjectState,
        tab: Tab,
        mut m: Members,
        select: bool,
        zoom: bool,
        shade: u8,
    ) -> usize {
        let allowed = self.cross_allowed(tab, s);
        let count = m.count();
        m.ids.retain(|id| allowed.contains(id));
        m.pins.retain(|(id, _)| allowed.contains(id));
        m.context.retain(|id| allowed.contains(id));
        let skip = count - m.count();
        m.context_pins.retain(|(id, _)| allowed.contains(id));
        if !m.context_pins.is_empty() {
            self.documents
                .cross
                .related
                .insert(tab, m.context_pins.clone());
        }
        let mut ink = m.ids.clone();
        ink.extend(&m.context);
        if zoom && m.count() > 0 {
            let points = m
                .ids
                .iter()
                .flat_map(|&id| object_points(s, tab, id))
                .chain(
                    m.pins
                        .iter()
                        .filter_map(|&key| pin_info(s, key).map(|p| p.0)),
                );
            let mut points = points.collect::<Vec<_>>();
            if tab.is_schematic() {
                // Include the parent symbol, but keep only the pin selected.
                for part in s
                    .schematic
                    .components
                    .iter()
                    .filter(|c| m.pins.iter().any(|p| p.0 == c.id) || m.ids.contains(&c.id))
                {
                    if let Some(sym) = s
                        .symbols
                        .symbols
                        .iter()
                        .find(|sym| sym.id == part.symbol_id)
                    {
                        points.extend(
                            symbol_body_corners(sym)
                                .into_iter()
                                .chain(sym.pins.iter().map(|p| p.position))
                                .map(|p| {
                                    symbol_world(part.position, p, (part.rotation, part.mirrored))
                                }),
                        );
                    }
                }
            }
            // Pad and via anchors alone can be inside the visible area while
            // most of their actual lands and the surrounding context are not.
            if tab == Tab::Pcb {
                let selected: HashSet<_> = m.ids.iter().copied().collect();
                for shape in eda_engine::geometry::copper(s) {
                    if selected.contains(&shape.object_id) {
                        let (a, b) = shape.shape.bounds();
                        points.push(Point::new(a.x.floor() as i64, a.y.floor() as i64));
                        points.push(Point::new(b.x.ceil() as i64, b.y.ceil() as i64));
                    }
                }
            }
            if let Some((lo, hi)) = zoom::outline_bounds(&points) {
                let margin =
                    eda_model::stack::native_um(if tab == Tab::Pcb { 1500 } else { 10000 });
                self.documents.cross.zoom.insert(
                    tab,
                    (
                        Point::new(lo.x - margin, lo.y - margin),
                        Point::new(hi.x + margin, hi.y + margin),
                    ),
                );
            }
        }
        if !ink.is_empty() || !m.pins.is_empty() {
            if shade != 0 {
                self.documents.cross.dim.insert(tab, shade);
            }
            if shade == 2 {
                if !select {
                    let mut prior = HashSet::new();
                    if tab == self.tab {
                        prior.extend(&self.selection.ids);
                        prior.extend(self.selection.pins.iter().map(|p| p.0));
                    } else {
                        if let Some(ids) = self.documents.selections.get(&tab) {
                            prior.extend(ids);
                        }
                        if let Some(pins) = self.documents.cross.pins.get(&tab) {
                            prior.extend(pins.iter().map(|p| p.0));
                        }
                    }
                    self.documents.cross.retained.insert(tab, prior);
                }
                self.documents
                    .cross
                    .masked
                    .insert(tab, ink.iter().copied().collect());
            }
            self.documents.cross.highlights.insert(tab, ink);
        }
        if select {
            self.documents.cross.mirrored.insert(tab);
            let channel = (m.channels.len() == 1).then(|| *m.channels.iter().next().unwrap());
            if tab == self.tab {
                self.selection.replace(None);
                self.selection.restore_ids(m.ids);
                self.selection.pins = m.pins;
                self.documents.hierarchy.compiled = channel;
            } else {
                self.documents.selections.insert(tab, m.ids);
                self.documents.cross.pins.insert(tab, m.pins);
                self.documents.cross.channels.remove(&tab);
                if let Some(ch) = channel {
                    self.documents.cross.channels.insert(tab, ch);
                }
            }
        }
        skip
    }

    pub(in crate::desktop::ui) fn transfer(&mut self, explicit: bool, only: Option<Id>) {
        if self.state.is_none()
            || !self.tab.is_design()
            || self.dragging
            || self.pcb_ui.pickup.sequence.is_some()
        {
            return;
        }
        let sheet = self.tab.is_schematic();
        self.documents.cross.mirrored.remove(&self.tab);
        let o = self.preferences.cross;
        let s = self.full_state();
        let links = Links::new(&s);
        let picked = self.source(only);
        let mut groups = Groups::new();
        let mut rows = HashSet::new();
        let mut nets = HashSet::new();
        let mut missing = 0;
        let mut repeated = false;
        let mut components = false;
        let mut context = HashSet::new();
        let mut pins = self.selection.pins.clone();
        for &tab in &self.documents.tabs {
            if tab != self.tab
                && tab.is_schematic()
                && sheet
                && let Some(more) = self.documents.cross.pins.get(&tab)
            {
                pins.extend(more);
            }
        }
        for (id, channel) in picked {
            if explicit || o.components || o.reposition {
                if sheet && s.schematic.components.iter().any(|c| c.id == id) {
                    components = true;
                    let parts: Vec<_> = links
                        .parts
                        .iter()
                        .filter(|p| p.source == id && channel.is_none_or(|c| p.channel == Some(c)))
                        .collect();
                    repeated |= channel.is_none()
                        && s.schematic
                            .components
                            .iter()
                            .any(|c| c.id == id && s.schematic.repeated(c.sheet_id));
                    if parts.is_empty() {
                        missing += 1;
                    }
                    for p in parts {
                        groups.entry(Tab::Pcb).or_default().add(p.board, None);
                    }
                    continue;
                }
                if !sheet && s.pcb.components.iter().any(|p| p.id == id) {
                    let mut found = false;
                    for p in links.parts.iter().filter(|p| p.board == id) {
                        found = true;
                        groups
                            .entry(self.tab_for_object(p.source))
                            .or_default()
                            .add(p.source, p.channel);
                    }
                    if !found {
                        missing += 1
                    }
                    continue;
                }
            }
            if explicit || o.reposition {
                continue;
            }
            if !sheet && let Some(pad) = s.pcb.pads.iter().find(|p| p.id == id) {
                if o.pins {
                    let mut found = false;
                    for p in links.pins.iter().filter(|p| p.pad == id) {
                        found = true;
                        groups
                            .entry(self.tab_for_object(p.part.source))
                            .or_default()
                            .pin((p.part.source, p.pin), p.part.channel);
                    }
                    if !found {
                        missing += 1;
                    }
                    context.extend(pad.net_id);
                }
                continue;
            }
            if !o.nets {
                continue;
            }
            if sheet {
                for net in &links.nets {
                    if net
                        .drawings
                        .iter()
                        .any(|&(d, ch)| d == id && (channel.is_none() || ch == channel))
                    {
                        rows.insert(net.row);
                        nets.extend(net.board);
                        if net.board.is_none() {
                            missing += 1
                        }
                    }
                }
            } else if let Some(net) = s
                .pcb
                .tracks
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.net_id)
                .or_else(|| s.pcb.vias.iter().find(|p| p.id == id).map(|p| p.net_id))
            {
                nets.insert(net);
                if let Some(n) = links.nets.iter().find(|n| n.board == Some(net)) {
                    rows.insert(n.row);
                } else {
                    missing += 1;
                }
            }
        }
        if sheet && !explicit && o.pins && !o.reposition {
            for (id, pin) in pins {
                let tab = self.tab_for_object(id);
                let channel = if tab == self.tab {
                    self.documents.hierarchy.compiled
                } else {
                    self.documents.cross.channels.get(&tab).copied()
                };
                let mut found = false;
                for p in links.pins.iter().filter(|p| {
                    p.part.source == id
                        && p.pin == pin
                        && (channel.is_none() || p.part.channel == channel)
                }) {
                    repeated |= channel.is_none() && p.part.channel.is_some();
                    found = true;
                    groups.entry(Tab::Pcb).or_default().add(p.pad, None);
                    context.extend(
                        s.pcb
                            .pads
                            .iter()
                            .find(|v| v.id == p.pad)
                            .and_then(|v| v.net_id),
                    );
                }
                if !found {
                    missing += 1;
                }
            }
        }
        self.add_network(&s, &links, &mut groups, &rows, &nets);
        for n in context {
            groups
                .entry(Tab::Pcb)
                .or_default()
                .context
                .extend(pcb_members(&s, n));
            for net in links.nets.iter().filter(|net| net.board == Some(n)) {
                for &(id, _) in &net.drawings {
                    groups
                        .entry(self.tab_for_object(id))
                        .or_default()
                        .context
                        .push(id);
                }
            }
        }
        if !explicit {
            self.set_constraint_rows(rows, nets);
        }
        let auto =
            !explicit && sheet && o.reposition && components && self.documents.cross.deliberate;
        let open = self.documents.tabs.contains(&Tab::Pcb);
        if auto && (!open || repeated || missing > 0) {
            self.status = if !open {
                "Open the PCB before automatic placement"
            } else if repeated {
                "Select a compiled channel before repositioning"
            } else {
                "Resolve excluded, unplaced or pending ECO parts first"
            }
            .into();
            return;
        }
        // Do not overwrite the independent object filters when replacing a highlight.
        self.documents.cross.clear_linked();
        if explicit {
            self.panes.probe = None;
            self.jump_marker = None;
            self.focused = None;
        }
        let mut target = None;
        let mut skipped = 0;
        let mut count = 0;
        let mut tabs = self.documents.tabs.clone();
        if explicit {
            for &tab in groups.keys() {
                if !tabs.contains(&tab) {
                    tabs.push(tab)
                }
            }
        }
        for tab in tabs {
            if !tab.is_design() || tab.is_schematic() == sheet {
                continue;
            }
            let m = groups.remove(&tab).unwrap_or_default();
            let before = m.count();
            let n = self.install(
                &s,
                tab,
                m,
                true,
                explicit || o.zoom && !auto,
                u8::from(!explicit && o.dim),
            );
            skipped += n;
            count += before - n;
            if (before > n || explicit && before > 0)
                && target.is_none()
                && (auto || explicit || o.focus && self.panes.live.contains(&tab))
            {
                target = Some(tab);
            }
        }
        let closed: usize = groups
            .iter()
            .filter(|(t, _)| t.is_schematic() != sheet)
            .map(|(_, m)| m.count())
            .sum();
        let failed = skipped + missing + closed;
        if let Some(tab) = target
            && (!auto || failed == 0)
        {
            self.select_tab(tab);
            if self.tab != tab {
                return;
            }
            self.refresh_selection();
            if explicit {
                self.focused = self
                    .selection
                    .ids
                    .first()
                    .and_then(|id| object_position(&s, tab, *id))
                    .map(|pt| (tab, pt));
            }
            if auto {
                if self.selection.ids.len() != count {
                    self.status = "Placement canceled · target eligibility changed".into();
                    return;
                }
                self.reposition_selected();
                return;
            }
        }
        self.status = if failed > 0 {
            format!(
                "{count} selected · {skipped} locked/filtered · {closed} closed · {missing} unplaced, excluded, ambiguous or pending ECO"
            )
        } else if explicit && count == 0 {
            "Select a transferred component".into()
        } else {
            format!(
                "{count} corresponding object(s) selected{}",
                if repeated {
                    " · all channel occurrences"
                } else {
                    ""
                }
            )
        };
    }
}

fn object_points(s: &ProjectState, tab: Tab, id: Id) -> Vec<Point> {
    if tab == Tab::Pcb {
        if let Some(t) = s.pcb.tracks.iter().find(|t| t.id == id) {
            return t.vertices.clone();
        }
        if let Some(c) = s.pcb.components.iter().find(|c| c.id == id)
            && let Some(fp) = s
                .footprints
                .footprints
                .iter()
                .find(|fp| fp.id == c.footprint_id)
        {
            return eda_engine::geometry::placed_footprint_corners(
                c,
                eda_engine::geometry::footprint_bounds(fp),
            )
            .to_vec();
        }
    } else if let Some(w) = s.schematic.wires.iter().find(|w| w.id == id) {
        return w.vertices.clone();
    }
    object_position(s, tab, id).into_iter().collect()
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn pin_pick(
        &mut self,
        s: &ProjectState,
        v: &View,
        pos: Pos2,
        shift: bool,
    ) -> bool {
        if !self.preferences.cross_select
            || !self.sch_filter.components
            || self.sch_filter.text.active()
        {
            return false;
        }
        let mut hits = vec![];
        for c in &s.schematic.components {
            if self.allows(c.id)
                && self.admit_id(s, c.id, false)
                && let Some(sym) = s.symbols.symbols.iter().find(|sym| sym.id == c.symbol_id)
            {
                for pin in sym.pins.iter().filter(|p| !p.hidden) {
                    let d = v
                        .screen(eda_engine::connectivity::pin_position(c, pin.position))
                        .distance(pos);
                    if d < 6. {
                        hits.push((d, (c.id, pin.id)));
                    }
                }
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some(&(d, key)) = hits.first() else {
            return false;
        };
        if hits.get(1).is_some_and(|h| h.0 == d) {
            self.status = "Ambiguous pins · select a pin in Navigator".into();
            return true;
        }
        self.select_pin(key, shift);
        self.reveal(PanelTab::Properties);
        true
    }
    pub(in crate::desktop::ui) fn select_pin(&mut self, key: Pin, shift: bool) {
        if !shift {
            self.selection.replace(None);
        }
        if self.selection.pins.contains(&key) {
            self.selection.pins.retain(|p| *p != key);
        } else {
            self.selection.pins.push(key);
        }
        self.documents.cross.deliberate = false;
    }
    pub(in crate::desktop::ui) fn cross_overlay(
        &self,
        p: &egui::Painter,
        s: &ProjectState,
        v: &View,
        tab: Tab,
        sel: &Selection,
    ) {
        let x = &self.documents.cross;
        if let Some(&dim) = x.dim.get(&tab) {
            p.rect_filled(
                v.rect,
                0.,
                Color32::from_black_alpha(if dim == 2 { 182 } else { 103 }),
            );
        }
        let accent = Color32::from_rgb(45, 218, 225);
        if let Some(ids) = x.highlights.get(&tab) {
            for &id in ids {
                let color = if sel.contains(id) {
                    Color32::from_rgb(255, 168, 47)
                } else {
                    accent
                };
                let pts: Vec<_> = object_points(s, tab, id)
                    .into_iter()
                    .map(|pt| v.screen(pt))
                    .collect();
                if pts.len() == 1 {
                    p.circle_stroke(pts[0], 7., (2., color));
                } else if !pts.is_empty() {
                    if s.pcb.components.iter().any(|c| c.id == id) {
                        p.rect_stroke(
                            Rect::from_points(&pts),
                            0.,
                            (2., color),
                            egui::StrokeKind::Outside,
                        );
                    } else {
                        p.add(egui::Shape::line(pts, (2., color)));
                    }
                }
            }
        }
        if let Some(related) = x.related.get(&tab) {
            for &key in related {
                if let Some((at, _)) = pin_info(s, key) {
                    p.circle_stroke(v.screen(at), 5., (1.5, accent));
                }
            }
        }
        for &key in &sel.pins {
            if let Some((at, _)) = pin_info(s, key) {
                p.circle_stroke(v.screen(at), 8., (2., Color32::from_rgb(240, 117, 14)));
            }
        }
        if let Some((target, _, at)) = self.panes.probe
            && target == tab
        {
            if self.preferences.probe_dim {
                p.rect_filled(v.rect, 0., Color32::from_black_alpha(130));
            }
            p.circle_stroke(v.screen(at), 10., (2., accent));
            p.circle_stroke(v.screen(at), 14., (1., accent));
        }
    }
}
impl DesktopApp {
    /// Constraint rows and net browsers are explicit net selections. Never
    /// re-interpret their pad members as separately picked pins.
    pub(in crate::desktop::ui) fn select_networks(
        &mut self,
        board: bool,
        ids: HashSet<Id>,
        probe: Option<(Tab, bool, bool, u8)>,
    ) {
        let o = self.preferences.cross;
        if probe.is_none() && !(self.preferences.cross_select && o.nets && !o.reposition) {
            return;
        }
        self.documents.cross.suppress = true;
        let s = self.full_state();
        let links = Links::new(&s);
        let (rows, nets) = if board {
            (
                links
                    .nets
                    .iter()
                    .filter(|n| n.board.is_some_and(|id| ids.contains(&id)))
                    .map(|n| n.row)
                    .collect(),
                ids,
            )
        } else {
            let nets = links
                .nets
                .iter()
                .filter(|n| ids.contains(&n.row))
                .filter_map(|n| n.board)
                .collect();
            (ids, nets)
        };
        let mut groups = Groups::new();
        self.add_network(&s, &links, &mut groups, &rows, &nets);
        let pending = rows.len().abs_diff(nets.len());
        if probe.is_none() {
            self.set_constraint_rows(rows, nets);
        }
        if probe.is_some() {
            self.documents.cross.clear();
        } else {
            self.documents.cross.clear_linked();
        }
        let mut count = 0;
        let mut skip = 0;
        let mut focus = None;
        for tab in self.documents.tabs.clone() {
            if !tab.is_design() || probe.is_some_and(|(target, ..)| tab != target) {
                continue;
            }
            let m = groups.remove(&tab).unwrap_or_default();
            let (_, select, zoom, shade) = probe.unwrap_or((tab, true, o.zoom, u8::from(o.dim)));
            let before = m.count();
            let n = self.install(&s, tab, m, select, zoom, shade);
            skip += n;
            count += before - n;
            if before > n
                && (probe.is_some() || o.focus && self.panes.live.contains(&tab) && tab != self.tab)
            {
                focus = Some(tab);
            }
        }
        if let Some(tab) = focus {
            self.select_tab(tab);
        }
        self.status = if probe.is_some() && count == 0 {
            "Cross Probe · open the originating document or check filters and ECO".into()
        } else {
            format!(
                "{} · {count} members · {skip} locked or filtered · {pending} unmatched nets",
                if probe.is_some() {
                    "Cross Probe · Shift+C clears"
                } else {
                    "Cross Selection"
                }
            )
        };
    }
    pub(in crate::desktop::ui) fn navigator_network(&mut self, pins: Vec<(Id, Id)>, append: bool) {
        let s = self.full_state();
        let ids: HashSet<_> = pins.into_iter().collect();
        let rows = eda_engine::requirements::net_members(&s)
            .filter(|(_, n)| {
                n.pins
                    .iter()
                    .any(|p| ids.contains(&(p.component_id, p.symbol_pin_id)))
            })
            .map(|(row, _)| row)
            .collect::<HashSet<_>>();
        self.cross_net_pick(false, rows, append);
    }
}
