//! Transform sheet objects as one edit. Clipboard geometry is captured at copy time.
mod paste;
mod routing;
pub use paste::{MAX_OBJECTS, PasteSet};
mod snippets;
use crate::EngineError;
use crate::commands::DragOptions;
use crate::connectivity::{compile_islands, on_segment, valid_wire};
use eda_model::{Component, Id, Junction, NetLabel, PinBinding, Point, ProjectState, Wire};
pub(crate) use routing::refit_bus;
pub use routing::{auto_wire, reshape_wire};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dependencies: Option<Box<snippets::Dependencies>>,
    pub components: Vec<Component>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub directives: Vec<eda_model::directives::Directive>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub masks: Vec<eda_model::schematic::CompileMask>,
    #[serde(default)]
    pub buses: Vec<eda_model::schematic::Bus>,
    pub wires: Vec<Wire>,
    pub junctions: Vec<Junction>,
    pub labels: Vec<NetLabel>,
    pub bindings: Vec<PinBinding>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transform {
    pub anchor: Point,
    pub destination: Point,
    pub rotation: u16,
}
/// Identifies the inverse of one committed rigid drag, regardless of which
/// selected object is used to pick it up again. Only valid at that history tip.
#[derive(Clone, Debug)]
pub struct Translation {
    ids: Vec<Id>,
    dx: i128,
    dy: i128,
}
impl Translation {
    pub fn new(ids: &[Id], t: Transform) -> Option<Self> {
        if t.rotation != 0 || t.destination == t.anchor {
            return None;
        }
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        Some(Self {
            ids,
            dx: i128::from(t.destination.x) - i128::from(t.anchor.x),
            dy: i128::from(t.destination.y) - i128::from(t.anchor.y),
        })
    }
    /// Record the selection still available after automatic wire cleanup.
    /// Only retire prior wire IDs. Never filter the new command's targets.
    pub fn after_cleanup(
        mut self,
        before: &eda_model::Schematic,
        after: &eda_model::Schematic,
    ) -> Self {
        let remaining: HashSet<_> = after.wires.iter().map(|w| w.id).collect();
        let retired: HashSet<_> = before
            .wires
            .iter()
            .map(|w| w.id)
            .filter(|id| !remaining.contains(id))
            .collect();
        self.ids.retain(|id| !retired.contains(id));
        self
    }
    pub fn reverses(&self, other: &Self) -> bool {
        !self.ids.is_empty()
            && self.dx == -other.dx
            && self.dy == -other.dy
            && self.ids == other.ids
    }
}

/// Additional interactive choices. Preserve the plain transform used by
/// existing clients and by the exact inverse translation cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrientedTransform {
    pub transform: Transform,
    pub mirrored: bool,
    pub alternate_bend: bool,
}
impl From<Transform> for OrientedTransform {
    fn from(transform: Transform) -> Self {
        Self {
            transform,
            mirrored: false,
            alternate_bend: false,
        }
    }
}
impl OrientedTransform {
    pub fn point(self, mut p: Point) -> Result<Point, EngineError> {
        if self.mirrored {
            reflect(&mut p, self.transform.anchor)?;
        }
        self.transform.point(p)
    }
}
fn reflect(p: &mut Point, anchor: Point) -> Result<(), EngineError> {
    p.x = (i128::from(anchor.x) * 2 - i128::from(p.x))
        .try_into()
        .map_err(|_| EngineError::InvalidGeometry)?;
    Ok(())
}

impl Transform {
    fn point(self, p: Point) -> Result<Point, EngineError> {
        let x = i128::from(p.x) - i128::from(self.anchor.x);
        let y = i128::from(p.y) - i128::from(self.anchor.y);
        let (x, y) = match self.rotation {
            0 => (x, y),
            90 => (-y, x),
            180 => (-x, -y),
            270 => (y, -x),
            _ => return Err(EngineError::InvalidRotation),
        };
        Ok(Point::new(
            (x + i128::from(self.destination.x))
                .try_into()
                .map_err(|_| EngineError::InvalidGeometry)?,
            (y + i128::from(self.destination.y))
                .try_into()
                .map_err(|_| EngineError::InvalidGeometry)?,
        ))
    }
}

impl Block {
    pub fn capture(s: &ProjectState, ids: &[Id]) -> Result<Self, EngineError> {
        Self::capture_on_sheet(s, ids, false).map(|(block, _, _)| block)
    }

    // Sheet interfaces retain their own identities. Include them for movement
    // without making them available for clipboard duplication or bulk deletion.
    fn capture_on_sheet(
        s: &ProjectState,
        ids: &[Id],
        moving: bool,
    ) -> Result<(Self, Id, Option<Point>), EngineError> {
        let mut selected: HashSet<_> = ids.iter().copied().collect();
        let sch = &s.schematic;
        // A box or API request may also name the handles of a selected
        // sheet symbol. The owner translates these exactly once.
        if moving {
            for sym in sch.sheets.iter().flat_map(|p| &p.symbols) {
                if selected.contains(&sym.id) {
                    for entry in &sym.entries {
                        selected.remove(&entry.id);
                    }
                }
            }
        }
        for page in &sch.sheets {
            crate::directives::carry(page, &mut selected);
        }
        let interfaces: Vec<_> = sch
            .sheets
            .iter()
            .filter(|_| moving)
            .flat_map(|page| {
                page.ports
                    .iter()
                    .map(|p| (p.id, p.position))
                    .chain(page.symbols.iter().map(|sym| (sym.id, sym.position)))
                    .filter(|(id, _)| selected.contains(id))
                    .map(move |(_, at)| (page.id, at))
            })
            .collect();
        let b = Self {
            project_id: Some(s.manifest.id),
            dependencies: None,
            components: sch
                .components
                .iter()
                .filter(|x| selected.contains(&x.id))
                .cloned()
                .collect(),
            directives: sch
                .sheets
                .iter()
                .flat_map(|p| &p.directives)
                .filter(|d| selected.contains(&d.id))
                .cloned()
                .collect(),
            masks: sch
                .sheets
                .iter()
                .flat_map(|p| &p.masks)
                .filter(|m| selected.contains(&m.id))
                .copied()
                .collect(),
            buses: sch
                .sheets
                .iter()
                .flat_map(|p| &p.buses)
                .filter(|b| selected.contains(&b.id))
                .cloned()
                .collect(),
            wires: sch
                .wires
                .iter()
                .filter(|x| selected.contains(&x.id))
                .cloned()
                .collect(),
            junctions: sch
                .junctions
                .iter()
                .filter(|x| selected.contains(&x.id))
                .cloned()
                .collect(),
            labels: sch
                .labels
                .iter()
                .filter(|x| selected.contains(&x.id))
                .cloned()
                .collect(),
            bindings: sch
                .bindings
                .iter()
                .filter(|x| selected.contains(&x.component_id))
                .cloned()
                .collect(),
        };
        if selected.len()
            != b.components.len()
                + b.directives.len()
                + b.masks.len()
                + b.buses.len()
                + b.wires.len()
                + b.labels.len()
                + b.junctions.len()
                + interfaces.len()
            || selected.is_empty()
        {
            return Err(EngineError::UnknownId);
        }
        let mut sheets = b
            .components
            .iter()
            .map(|x| x.sheet_id)
            .chain(b.directives.iter().map(|d| d.sheet_id))
            .chain(b.masks.iter().map(|m| m.sheet_id))
            .chain(b.buses.iter().map(|b| b.sheet_id))
            .chain(b.wires.iter().map(|x| x.sheet_id))
            .chain(b.junctions.iter().map(|x| x.sheet_id))
            .chain(b.labels.iter().map(|x| x.sheet_id))
            .chain(interfaces.iter().map(|(sheet, _)| *sheet));
        let sheet = sheets.next().ok_or(EngineError::UnknownId)?;
        if sheets.any(|s| s != sheet) {
            return Err(EngineError::InvalidGeometry);
        }
        let interface_anchor = interfaces
            .iter()
            .map(|(_, p)| *p)
            .min_by_key(|p| (p.x, p.y));
        Ok((b, sheet, interface_anchor))
    }

    pub fn move_anchor(s: &ProjectState, ids: &[Id]) -> Result<Point, EngineError> {
        let (block, _, other) = Self::capture_on_sheet(s, ids, true)?;
        block
            .anchor()
            .into_iter()
            .chain(other)
            .min_by_key(|p| (p.x, p.y))
            .ok_or(EngineError::UnknownId)
    }

    pub fn anchor(&self) -> Option<Point> {
        self.components
            .iter()
            .map(|c| c.position)
            .chain(self.directives.iter().map(|d| d.origin()))
            .chain(self.masks.iter().map(|m| m.start))
            .chain(self.buses.iter().flat_map(|w| w.vertices.iter().copied()))
            .chain(self.wires.iter().flat_map(|w| w.vertices.iter().copied()))
            .chain(self.labels.iter().map(|l| l.position))
            .chain(self.junctions.iter().map(|j| j.position))
            .min_by_key(|p| (p.x, p.y))
    }
    /// Reflect the whole captured drawing before rotation and translation.
    pub fn mirror(&mut self, anchor: Point) -> Result<(), EngineError> {
        for d in &mut self.directives {
            match &mut d.kind {
                eda_model::directives::Kind::Set(p) => {
                    reflect(&mut p.position, anchor)?;
                    crate::directives::orient(p, 0, true)
                }
                eda_model::directives::Kind::Blanket(b) => {
                    for p in &mut b.vertices {
                        reflect(p, anchor)?
                    }
                }
            }
        }
        for m in &mut self.masks {
            reflect(&mut m.start, anchor)?;
            reflect(&mut m.end, anchor)?;
            m.corners(m.start, m.end);
        }
        for c in &mut self.components {
            reflect(&mut c.position, anchor)?;
            c.rotation = (360 - c.rotation % 360) % 360;
            c.mirrored = !c.mirrored;
        }
        for label in &mut self.labels {
            if let Some(power) = &mut label.power {
                power.rotation = (360 - power.rotation % 360) % 360;
                power.mirrored = !power.mirrored;
            } else {
                label.style.reflect(true);
            }
        }
        for p in self
            .wires
            .iter_mut()
            .flat_map(|w| &mut w.vertices)
            .chain(self.buses.iter_mut().flat_map(|w| &mut w.vertices))
            .chain(self.labels.iter_mut().map(|l| &mut l.position))
            .chain(self.junctions.iter_mut().map(|j| &mut j.position))
        {
            reflect(p, anchor)?;
        }
        Ok(())
    }
    pub fn transform(&mut self, t: Transform, state: &ProjectState) -> Result<(), EngineError> {
        for d in &mut self.directives {
            match &mut d.kind {
                eda_model::directives::Kind::Set(p) => {
                    p.position = t.point(p.position)?;
                    crate::directives::orient(p, t.rotation, false)
                }
                eda_model::directives::Kind::Blanket(b) => {
                    for p in &mut b.vertices {
                        *p = t.point(*p)?
                    }
                }
            }
            if !d.valid() {
                return Err(EngineError::InvalidGeometry);
            }
        }
        for m in &mut self.masks {
            m.corners(t.point(m.start)?, t.point(m.end)?);
            if !m.valid() {
                return Err(EngineError::InvalidGeometry);
            }
        }
        for c in &mut self.components {
            c.position = t.point(c.position)?;
            c.rotation = (c.rotation + t.rotation) % 360;
            let symbol = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == c.symbol_id)
                .ok_or(EngineError::MissingLibraryObject)?;
            for pin in &symbol.pins {
                crate::commands::translated_pin(c.position, pin.position, c.rotation, c.mirrored)?;
            }
        }
        for label in &mut self.labels {
            if let Some(power) = &mut label.power {
                // Power orientations count counterclockwise, unlike sheet transforms.
                if !matches!(power.rotation, 0 | 90 | 180 | 270)
                    || !matches!(t.rotation, 0 | 90 | 180 | 270)
                {
                    return Err(EngineError::InvalidRotation);
                }
                power.rotation = (power.rotation + 360 - t.rotation) % 360;
            } else {
                label.style.rotation = (label.style.rotation + t.rotation % 360) % 360;
            }
        }
        for p in self
            .wires
            .iter_mut()
            .flat_map(|w| &mut w.vertices)
            .chain(self.buses.iter_mut().flat_map(|w| &mut w.vertices))
            .chain(self.labels.iter_mut().map(|x| &mut x.position))
            .chain(self.junctions.iter_mut().map(|x| &mut x.position))
        {
            *p = t.point(*p)?;
        }
        Ok(())
    }
    pub fn paste(
        self,
        s: &mut ProjectState,
        sheet: Id,
        t: Transform,
        reset_designators: bool,
    ) -> Result<Vec<Id>, EngineError> {
        if self.portable() {
            self.check_paste_geometry(t)?;
            return self.paste_portable(s, sheet, t, reset_designators);
        }
        // Ordinary Paste and Duplicate use the same tentative insertion and
        // physical contact checks as one Smart Paste stamp.
        PasteSet {
            project: s.manifest.id,
            blocks: vec![self],
            parent: None,
            terminals: vec![],
        }
        .paste_with_reset(s, sheet, t, reset_designators)
    }
    fn insert_copy(
        mut self,
        s: &mut ProjectState,
        sheet: Id,
        t: Transform,
        reset_designators: bool,
    ) -> Result<Vec<Id>, EngineError> {
        if self.project_id != Some(s.manifest.id)
            || self.anchor().is_none()
            || !s.schematic.sheets.iter().any(|x| x.id == sheet)
        {
            return Err(EngineError::UnknownId);
        }
        if self
            .components
            .iter()
            .any(|c| !matches!(c.rotation, 0 | 90 | 180 | 270))
            || self.wires.iter().any(|w| !valid_wire(&w.vertices))
        {
            return Err(EngineError::InvalidGeometry);
        }
        for c in &self.components {
            let Some(footprint) = c.footprint_id else {
                continue;
            };
            let sym = s
                .symbols
                .symbols
                .iter()
                .find(|v| v.id == c.symbol_id)
                .ok_or(EngineError::MissingLibraryObject)?;
            let fp = s
                .footprints
                .footprints
                .iter()
                .find(|v| v.id == footprint)
                .ok_or(EngineError::MissingLibraryObject)?;
            let bindings: Vec<_> = self
                .bindings
                .iter()
                .filter(|b| b.component_id == c.id)
                .collect();
            if sym
                .pins
                .iter()
                .any(|pin| !bindings.iter().any(|b| b.symbol_pin_id == pin.id))
                || bindings.iter().any(|b| {
                    !sym.pins.iter().any(|p| p.id == b.symbol_pin_id)
                        || !fp.pads.iter().any(|p| p.id == b.footprint_pad_id)
                })
            {
                return Err(EngineError::LibraryImport(
                    "Clipboard pin mapping is incomplete or no longer available".into(),
                ));
            }
        }
        self.transform(t, s)?;
        let mut ids = vec![];
        let mut parts = HashMap::new();
        let mut packages = std::collections::HashMap::new();
        for c in &mut self.components {
            c.package_id = c
                .package_id
                .map(|old| *packages.entry(old).or_insert_with(Id::new_v4));
            let new = Id::new_v4();
            if parts.insert(c.id, new).is_some() {
                return Err(EngineError::InvalidGeometry);
            }
            c.id = new;
            c.sheet_id = sheet;
            if reset_designators {
                c.designator = format!(
                    "{}?",
                    c.designator
                        .trim_end_matches(|v: char| v.is_ascii_digit() || v == '?')
                );
            }
            ids.push(new);
        }
        for b in &mut self.bindings {
            b.component_id = *parts.get(&b.component_id).ok_or(EngineError::UnknownId)?;
            b.id = Id::new_v4();
            ids.push(b.id);
        }
        for (id, sheet_id) in self
            .wires
            .iter_mut()
            .map(|x| (&mut x.id, &mut x.sheet_id))
            .chain(
                self.directives
                    .iter_mut()
                    .map(|d| (&mut d.id, &mut d.sheet_id)),
            )
            .chain(self.masks.iter_mut().map(|m| (&mut m.id, &mut m.sheet_id)))
            .chain(self.buses.iter_mut().map(|x| (&mut x.id, &mut x.sheet_id)))
            .chain(self.labels.iter_mut().map(|x| (&mut x.id, &mut x.sheet_id)))
            .chain(
                self.junctions
                    .iter_mut()
                    .map(|x| (&mut x.id, &mut x.sheet_id)),
            )
        {
            let new = Id::new_v4();
            parts.insert(*id, new);
            *id = new;
            *sheet_id = sheet;
            ids.push(*id);
        }
        for d in &mut self.directives {
            if let eda_model::directives::Kind::Set(p) = &mut d.kind {
                p.target = p.target.and_then(|id| parts.get(&id).copied());
            }
        }
        s.schematic
            .sheets
            .iter_mut()
            .find(|p| p.id == sheet)
            .ok_or(EngineError::UnknownId)?
            .directives
            .extend(self.directives);
        s.schematic.components.extend(self.components);
        s.schematic
            .sheets
            .iter_mut()
            .find(|p| p.id == sheet)
            .ok_or(EngineError::UnknownId)?
            .masks
            .extend(self.masks);
        s.schematic
            .sheets
            .iter_mut()
            .find(|x| x.id == sheet)
            .ok_or(EngineError::UnknownId)?
            .buses
            .extend(self.buses);
        s.schematic.wires.extend(self.wires);
        s.schematic.labels.extend(self.labels);
        s.schematic.junctions.extend(self.junctions);
        s.schematic.bindings.extend(self.bindings);
        Ok(ids)
    }
}

// Each island signature includes pre-existing drawing IDs, so equal net names
// elsewhere on the sheet cannot conceal a severed physical connection.
pub(crate) type IslandMembers = (Vec<Id>, Vec<(Id, Id)>);
#[derive(PartialEq, Eq)]
pub(crate) struct PhysicalIslands {
    pub(crate) nets: Vec<IslandMembers>,
    ambiguous_flags: HashSet<Id>,
}
pub(crate) fn islands(s: &ProjectState, bridges: &HashSet<Id>) -> PhysicalIslands {
    let mut ambiguous_flags = HashSet::new();
    let mut nets = compile_islands(s, false);
    // A flag is a passive ERC annotation. Account for its attachment only
    // after compiling, without making a junction where two wires cross.
    for flag in s.schematic.labels.iter().filter(|l| l.is_power_flag()) {
        // Even if two through-wires join elsewhere, ERC cannot assign a
        // flag to either at a bare crossing. Keep this separate from which
        // physical islands touch the annotation.
        if crate::connectivity::ambiguous_crossing(s, flag.sheet_id, flag.position) {
            ambiguous_flags.insert(flag.id);
        }
        let wires: HashSet<_> = s
            .schematic
            .wires
            .iter()
            .filter(|w| {
                w.sheet_id == flag.sheet_id
                    && w.vertices
                        .windows(2)
                        .any(|e| on_segment(flag.position, e[0], e[1]))
            })
            .map(|w| w.id)
            .collect();
        for net in &mut nets {
            if net.drawing_ids.iter().any(|id| wires.contains(id))
                || net.pins.iter().any(|p| {
                    !p.hidden
                        && p.position == flag.position
                        && s.schematic
                            .components
                            .iter()
                            .any(|c| c.id == p.component_id && c.sheet_id == flag.sheet_id)
                })
            {
                net.drawing_ids.push(flag.id);
            }
        }
    }
    let mut sig: Vec<_> = nets
        .into_iter()
        .map(|net| {
            let mut objects = net.drawing_ids;
            objects.retain(|id| !bridges.contains(id));
            objects.sort();
            let mut pins: Vec<_> = net
                .pins
                .into_iter()
                .map(|p| (p.component_id, p.symbol_pin_id))
                .collect();
            pins.sort();
            (objects, pins)
        })
        .collect();
    sig.sort();
    PhysicalIslands {
        nets: sig,
        ambiguous_flags,
    }
}

fn anchors(state: &ProjectState, sch: &eda_model::Schematic, sheet: Id) -> Vec<(Point, Id)> {
    let mut points = Vec::new();
    let mut supplies = Vec::new();
    for c in sch.components.iter().filter(|c| c.sheet_id == sheet) {
        if let Some(sym) = state
            .symbols
            .symbols
            .iter()
            .find(|sym| sym.id == c.symbol_id)
        {
            for pin in &sym.pins {
                if pin.hidden
                    && sym.effective_type(pin, &c.part_options)
                        == eda_model::ElectricalType::NoConnect
                {
                    continue;
                }
                let anchor = (crate::connectivity::pin_position(c, pin.position), c.id);
                if sym.implicit_supply(pin, &c.part_options).is_some() {
                    if state.manifest.exact_names() {
                        supplies.push(anchor);
                    }
                } else {
                    points.push(anchor);
                }
            }
        }
    }
    for page in sch.sheets.iter().filter(|p| p.id == sheet) {
        for b in &page.buses {
            if b.entry {
                points.push((b.vertices[1], b.id));
            } else {
                for w in sch.wires.iter().filter(|w| w.sheet_id == sheet) {
                    for &p in w.vertices.first().into_iter().chain(w.vertices.last()) {
                        if crate::bus::hit(b, p) {
                            points.push((p, b.id))
                        }
                    }
                }
            }
        }
        points.extend(
            page.ports
                .iter()
                .filter(|p| !crate::bus::declaration(state, sheet, p.position, &p.name))
                .map(|p| (p.position, p.id)),
        );
        for sym in &page.symbols {
            points.extend(
                sym.entries
                    .iter()
                    .filter(|p| !crate::bus::declaration(state, sheet, p.position, &p.name))
                    .map(|e| (e.position, sym.id)),
            );
        }
    }
    points.extend(
        sch.labels
            .iter()
            .filter(|l| l.sheet_id == sheet && !l.is_power_flag() && !crate::bus::label(state, l))
            .map(|l| (l.position, l.id)),
    );
    points.extend(
        sch.junctions
            .iter()
            .filter(|j| j.sheet_id == sheet)
            .map(|j| (j.position, j.id)),
    );
    if !supplies.is_empty() {
        // Hidden supplies move with explicit contacts only. A crossing
        // without a node stays undisturbed, as in the net compiler.
        let local = crate::connectivity::local_labels(state);
        let mut contacts = points.iter().map(|&(p, _)| p).collect::<HashSet<_>>();
        contacts.extend(
            sch.wires
                .iter()
                .filter(|w| w.sheet_id == sheet)
                .flat_map(|w| crate::connectivity::contacts(w, local)),
        );
        points.extend(supplies.into_iter().filter(|(p, _)| contacts.contains(p)));
    }
    points
}

/// Aliases directly on a moving pin travel together. A wire, junction,
/// terminal or stationary pin makes the node part of the fixed drawing.
pub(crate) fn pin_labels(
    state: &ProjectState,
    sheet: Id,
    moving: &HashSet<Id>,
) -> Vec<eda_model::NetLabel> {
    let sch = &state.schematic;
    let mut owners = HashSet::new();
    let mut fixed = HashSet::new();
    let labels: HashSet<_> = sch.labels.iter().map(|l| l.id).collect();
    for (point, id) in anchors(state, sch, sheet) {
        if moving.contains(&id) {
            owners.insert(point);
        } else if !labels.contains(&id) {
            fixed.insert(point);
        }
    }
    sch.labels
        .iter()
        .filter(|l| {
            l.sheet_id == sheet
                && !crate::bus::label(state, l)
                && owners.contains(&l.position)
                && !fixed.contains(&l.position)
                && !sch.wires.iter().any(|w| {
                    w.sheet_id == sheet
                        && w.vertices
                            .windows(2)
                            .any(|pair| on_segment(l.position, pair[0], pair[1]))
                })
        })
        .cloned()
        .collect()
}

struct Contact {
    site: Point,
    free_tip: Option<(Id, bool)>,
}

fn contacts(s: &ProjectState, selected: &HashSet<Id>, sheet: Id) -> Vec<Contact> {
    let wires: Vec<_> = s
        .schematic
        .wires
        .iter()
        .filter(|w| w.sheet_id == sheet)
        .collect();
    // At each actual electrical node, classify both sides independently.
    // A segment crossing with no vertex or terminal is never a contact.
    let mut sites = BTreeMap::<(i64, i64), [bool; 2]>::new();
    for (p, id) in anchors(s, &s.schematic, sheet) {
        sites.entry((p.x, p.y)).or_default()[usize::from(selected.contains(&id))] = true;
    }
    // With no selected wires the only possible contacts are selected terminals.
    if !wires.iter().any(|w| selected.contains(&w.id)) {
        sites.retain(|_, fixed| fixed[1]);
    } else {
        for w in &wires {
            for p in &w.vertices {
                sites.entry((p.x, p.y)).or_default();
            }
        }
    }
    sites
        .into_iter()
        .filter_map(|((x, y), fixed)| {
            let site = Point::new(x, y);
            let mut count = [0, 0];
            let mut tip = None;
            for w in &wires {
                if w.vertices.windows(2).any(|e| on_segment(site, e[0], e[1])) {
                    let side = usize::from(selected.contains(&w.id));
                    count[side] += 1;
                    let first = w.vertices.first() == Some(&site);
                    if side == 0 && (first || w.vertices.last() == Some(&site)) {
                        tip = Some((w.id, first));
                    }
                }
            }
            if (0..2).any(|i| count[i] == 0 && !fixed[i]) {
                return None;
            }
            // The selected drawing stays rigid, including a selected wire
            // with both ends pinned. Only stretch unselected wire tips.
            let free_tip = if count[0] == 1 && !fixed[0] {
                tip
            } else {
                None
            };
            Some(Contact { site, free_tip })
        })
        .collect()
}

pub fn reposition(
    s: &mut ProjectState,
    ids: &[Id],
    t: Transform,
    keep: bool,
) -> Result<Vec<Id>, EngineError> {
    reposition_with_options(s, ids, t, keep, DragOptions::on_sheet(true))
}

pub(crate) fn reposition_with_options(
    s: &mut ProjectState,
    ids: &[Id],
    t: Transform,
    keep: bool,
    options: DragOptions,
) -> Result<Vec<Id>, EngineError> {
    plan(s, ids, t.into(), keep, options, None)
}

/// Draw a trial on a disposable projected sheet. A rejected trial may
/// retain proposed geometry for highlighting, never for committing.
pub fn preview(
    s: &mut ProjectState,
    ids: &[Id],
    t: Transform,
    keep: bool,
    conflicts: &mut HashSet<Id>,
) -> Result<(), EngineError> {
    preview_with_options(s, ids, t, keep, true, conflicts)
}

pub fn preview_with_options(
    s: &mut ProjectState,
    ids: &[Id],
    t: impl Into<OrientedTransform>,
    keep: bool,
    optimize: bool,
    conflicts: &mut HashSet<Id>,
) -> Result<(), EngineError> {
    conflicts.clear();
    plan(
        s,
        ids,
        t.into(),
        keep,
        DragOptions::on_sheet(optimize),
        Some(conflicts),
    )
    .map(|_| ())
}

pub(crate) fn plan(
    s: &mut ProjectState,
    ids: &[Id],
    t: OrientedTransform,
    keep: bool,
    options: DragOptions,
    feedback: Option<&mut HashSet<Id>>,
) -> Result<Vec<Id>, EngineError> {
    let expanded;
    let ids = if keep {
        expanded = crate::bus::drag_group(s, ids);
        expanded.as_slice()
    } else {
        ids
    };
    let (mut block, sheet, _) = Block::capture_on_sheet(s, ids, true)?;
    if block.labels.iter().any(|l| l.power_locked()) {
        return Err(EngineError::Signal("Unlock the power port first".into()));
    }
    if block.directives.iter().any(|d| d.locked) {
        return Err(EngineError::Signal("Unlock this directive first".into()));
    }
    if block.masks.iter().any(|m| m.locked) {
        return Err(EngineError::LibraryImport(
            "Unlock the compile mask first".into(),
        ));
    }
    if block.components.iter().any(|c| c.part_options.locked) {
        return Err(EngineError::LibraryImport(
            "Unlock all selected components first".into(),
        ));
    }
    if !matches!(t.transform.rotation, 0 | 90 | 180 | 270) {
        return Err(EngineError::InvalidRotation);
    }
    if !t.mirrored && t.transform.rotation == 0 && t.transform.anchor == t.transform.destination {
        return Ok(Vec::new());
    }
    let mut selected: HashSet<_> = ids.iter().copied().collect();
    let mut changed = ids.to_vec();
    if keep && !block.components.is_empty() {
        let moving = block.components.iter().map(|c| c.id).collect();
        for label in pin_labels(s, sheet, &moving) {
            if selected.insert(label.id) {
                changed.push(label.id);
                block.labels.push(label);
            }
        }
    }
    if keep && !block.wires.is_empty() {
        for label in routing::carried_labels(s, sheet, &selected, ids) {
            selected.insert(label.id);
            changed.push(label.id);
            block.labels.push(label);
        }
    }
    if t.mirrored {
        block.mirror(t.transform.anchor)?;
    }
    block.transform(t.transform, s)?;
    changed.extend(
        block
            .directives
            .iter()
            .filter(|d| !ids.contains(&d.id))
            .map(|d| d.id),
    );
    if ids.iter().all(|id| {
        block.masks.iter().any(|m| m.id == *id) || block.directives.iter().any(|d| d.id == *id)
    }) {
        let old = s.schematic.clone();
        let page = s
            .schematic
            .sheets
            .iter_mut()
            .find(|p| p.id == sheet)
            .ok_or(EngineError::UnknownId)?;
        for d in block.directives {
            let id = d.id;
            *page
                .directives
                .iter_mut()
                .find(|v| v.id == id)
                .ok_or(EngineError::UnknownId)? = d;
        }
        for mask in block.masks {
            *page
                .masks
                .iter_mut()
                .find(|m| m.id == mask.id)
                .ok_or(EngineError::UnknownId)? = mask;
        }
        if let Err(err) = crate::directives::reattach(s, sheet, &changed) {
            s.schematic = old;
            return Err(err);
        }
        return Ok(changed);
    }
    let boundary = if keep {
        contacts(s, &selected, sheet)
    } else {
        vec![]
    };
    let mut target = s.schematic.clone();
    macro_rules! replace_objects {
        ($field:ident) => {
            for x in block.$field {
                let slot = target
                    .$field
                    .iter_mut()
                    .find(|v| v.id == x.id)
                    .ok_or(EngineError::UnknownId)?;
                *slot = x;
            }
        };
    }
    replace_objects!(components);
    replace_objects!(wires);
    replace_objects!(labels);
    replace_objects!(junctions);

    let page = target
        .sheets
        .iter_mut()
        .find(|p| p.id == sheet)
        .ok_or(EngineError::UnknownId)?;
    for d in block.directives {
        let id = d.id;
        *page
            .directives
            .iter_mut()
            .find(|v| v.id == id)
            .ok_or(EngineError::UnknownId)? = d;
    }
    for m in block.masks {
        *page
            .masks
            .iter_mut()
            .find(|b| b.id == m.id)
            .ok_or(EngineError::UnknownId)? = m;
    }
    for bus in block.buses {
        let id = bus.id;
        *page
            .buses
            .iter_mut()
            .find(|b| b.id == id)
            .ok_or(EngineError::UnknownId)? = bus;
    }
    for port in page.ports.iter_mut().filter(|p| selected.contains(&p.id)) {
        port.position = t.point(port.position)?;
        use eda_model::schematic::PortFacing;
        if t.mirrored && matches!(port.facing, PortFacing::Left | PortFacing::Right) {
            port.facing = port.facing.rotated(180);
        }
        port.facing = port.facing.rotated(t.transform.rotation);
    }
    for symbol in page
        .symbols
        .iter_mut()
        .filter(|sym| selected.contains(&sym.id))
    {
        if t.transform.rotation != 0 || t.mirrored {
            return Err(EngineError::InvalidRotation);
        }
        symbol.position = t.point(symbol.position)?;
        for entry in &mut symbol.entries {
            entry.position = t.point(entry.position)?;
            if !selected.contains(&entry.id) {
                changed.push(entry.id);
            }
        }
    }
    let (bridges, retired) =
        routing::reflow(s, &mut target, sheet, &boundary, t, &mut changed, options)?;
    if keep {
        changed.extend(crate::bus::extend_interfaces(
            &s.schematic,
            s.manifest.exact_names(),
            &mut target,
            sheet,
            options.optimize_wires,
        )?);
    }
    let before = keep.then(|| islands(s, &retired));
    let taps = keep.then(|| crate::bus::analyze(s));
    let old = std::mem::replace(&mut s.schematic, target);
    if let Err(err) = crate::directives::reattach(s, sheet, &changed) {
        s.schematic = old;
        return Err(err);
    }
    if let Some(before) = before {
        let after = islands(s, &bridges);
        if before != after || taps.is_some_and(|old| !old.same_connections(&crate::bus::analyze(s)))
        {
            if let Some(conflicts) = feedback {
                let changed_flags: HashSet<_> = before
                    .ambiguous_flags
                    .symmetric_difference(&after.ambiguous_flags)
                    .copied()
                    .collect();
                conflicts.extend(&changed_flags);
                for (objects, pins) in after.nets.iter().filter(|net| {
                    before.nets.binary_search(net).is_err()
                        || net.0.iter().any(|id| changed_flags.contains(id))
                }) {
                    conflicts.extend(objects);
                    conflicts.extend(pins.iter().map(|(part, _)| *part));
                }
                conflicts.extend(bridges);
            } else {
                s.schematic = old;
            }
            return Err(EngineError::ConnectivityChanged);
        }
    }
    changed.extend(retired);
    changed.extend(bridges);
    Ok(changed)
}
