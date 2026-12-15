//! Transform sheet objects as one edit. Clipboard geometry is captured at copy time.
use crate::EngineError;
use crate::connectivity::{compile_islands, on_segment, valid_wire};
use eda_model::{Component, Id, Junction, NetLabel, PinBinding, Point, ProjectState, Wire};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub components: Vec<Component>,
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
        let selected: HashSet<_> = ids.iter().copied().collect();
        let sch = &s.schematic;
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
            components: sch
                .components
                .iter()
                .filter(|x| selected.contains(&x.id))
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
            .chain(self.wires.iter().flat_map(|w| w.vertices.iter().copied()))
            .chain(self.labels.iter().map(|l| l.position))
            .chain(self.junctions.iter().map(|j| j.position))
            .min_by_key(|p| (p.x, p.y))
    }
    pub fn transform(&mut self, t: Transform, state: &ProjectState) -> Result<(), EngineError> {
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
                power.rotation = (power.rotation + t.rotation) % 360;
            }
        }
        for p in self
            .wires
            .iter_mut()
            .flat_map(|w| &mut w.vertices)
            .chain(self.labels.iter_mut().map(|x| &mut x.position))
            .chain(self.junctions.iter_mut().map(|x| &mut x.position))
        {
            *p = t.point(*p)?;
        }
        Ok(())
    }
    pub fn paste(
        mut self,
        s: &mut ProjectState,
        sheet: Id,
        t: Transform,
        reset_designators: bool,
    ) -> Result<Vec<Id>, EngineError> {
        if self.anchor().is_none() || !s.schematic.sheets.iter().any(|x| x.id == sheet) {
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
            .chain(self.labels.iter_mut().map(|x| (&mut x.id, &mut x.sheet_id)))
            .chain(
                self.junctions
                    .iter_mut()
                    .map(|x| (&mut x.id, &mut x.sheet_id)),
            )
        {
            *id = Id::new_v4();
            *sheet_id = sheet;
            ids.push(*id);
        }
        let old = s.schematic.clone();
        s.schematic.components.extend(self.components);
        s.schematic.wires.extend(self.wires);
        s.schematic.labels.extend(self.labels);
        s.schematic.junctions.extend(self.junctions);
        s.schematic.bindings.extend(self.bindings);
        if eda_format::project_io::validate_project(s).is_err() {
            s.schematic = old;
            return Err(EngineError::InvalidGeometry);
        }
        Ok(ids)
    }
}

// Each island signature includes pre-existing drawing IDs, so equal net names
// elsewhere on the sheet cannot conceal a severed physical connection.
pub(crate) type IslandMembers = (Vec<Id>, Vec<(Id, Id)>);
pub(crate) fn islands(s: &ProjectState, bridges: &HashSet<Id>) -> Vec<IslandMembers> {
    let mut sig: Vec<_> = compile_islands(s, false)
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
    sig
}

struct Contact {
    site: Point,
    // A lone stationary wire tip may stretch. A stationary junction, label,
    // pin or interior vertex fixes the old contact on the sheet.
    free_tip: Option<(Id, bool)>,
}
fn contacts(s: &ProjectState, selected: &HashSet<Id>, sheet: Id) -> Vec<Contact> {
    let mut sites = BTreeMap::<(i64, i64), u8>::new();
    let side = |id: &Id| if selected.contains(id) { 1 } else { 2 };
    let mut fixed_points = HashSet::new();
    let mut mark = |p: Point, id: Id, wire: bool| {
        if !wire && !selected.contains(&id) {
            fixed_points.insert(p);
        }
        *sites.entry((p.x, p.y)).or_default() |= side(&id);
    };
    for c in s
        .schematic
        .components
        .iter()
        .filter(|c| c.sheet_id == sheet)
    {
        if let Some(sym) = s.symbols.symbols.iter().find(|v| v.id == c.symbol_id) {
            for pin in &sym.pins {
                let q = crate::geometry::rotate(pin.position, c.rotation, c.mirrored);
                mark(
                    Point::new(c.position.x + q.x, c.position.y + q.y),
                    c.id,
                    false,
                );
            }
        }
    }
    for page in s.schematic.sheets.iter().filter(|p| p.id == sheet) {
        for port in &page.ports {
            mark(port.position, port.id, false);
        }
        for symbol in &page.symbols {
            for entry in &symbol.entries {
                mark(entry.position, symbol.id, false);
            }
        }
    }
    let wires: Vec<_> = s
        .schematic
        .wires
        .iter()
        .filter(|w| w.sheet_id == sheet)
        .collect();
    for w in &wires {
        for &p in &w.vertices {
            mark(p, w.id, true);
        }
    }
    for (id, p) in s
        .schematic
        .labels
        .iter()
        .filter(|x| x.sheet_id == sheet)
        .map(|x| (x.id, x.position))
        .chain(
            s.schematic
                .junctions
                .iter()
                .filter(|x| x.sheet_id == sheet)
                .map(|x| (x.id, x.position)),
        )
    {
        mark(p, id, false);
    }
    sites
        .into_iter()
        .filter_map(|((x, y), mut mask)| {
            let p = Point::new(x, y);
            let mut stationary = None;
            let mut fixed_count = 0;
            for w in &wires {
                if w.vertices
                    .windows(2)
                    .any(|edge| on_segment(p, edge[0], edge[1]))
                {
                    mask |= side(&w.id);
                    if !selected.contains(&w.id) {
                        fixed_count += 1;
                        stationary = Some(*w);
                    }
                }
            }
            if mask != 3 {
                return None;
            }
            let free_tip = stationary
                .filter(|_| fixed_count == 1 && !fixed_points.contains(&p))
                .and_then(|w| {
                    if w.vertices.first() == Some(&p) {
                        Some((w.id, true))
                    } else if w.vertices.last() == Some(&p) {
                        Some((w.id, false))
                    } else {
                        None
                    }
                });
            Some(Contact { site: p, free_tip })
        })
        .collect()
}

pub fn reposition(
    s: &mut ProjectState,
    ids: &[Id],
    t: Transform,
    keep: bool,
) -> Result<Vec<Id>, EngineError> {
    let (mut block, sheet, _) = Block::capture_on_sheet(s, ids, true)?;
    let selected: HashSet<_> = ids.iter().copied().collect();
    block.transform(t, s)?;
    let boundary = if keep {
        contacts(s, &selected, sheet)
    } else {
        vec![]
    };
    let before = keep.then(|| islands(s, &HashSet::new()));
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
    let mut bridges = HashSet::new();
    let mut changed = ids.to_vec();
    let page = target
        .sheets
        .iter_mut()
        .find(|p| p.id == sheet)
        .ok_or(EngineError::UnknownId)?;
    for port in page.ports.iter_mut().filter(|p| selected.contains(&p.id)) {
        port.position = t.point(port.position)?;
    }
    for symbol in page
        .symbols
        .iter_mut()
        .filter(|sym| selected.contains(&sym.id))
    {
        if t.rotation != 0 {
            return Err(EngineError::InvalidRotation);
        }
        symbol.position = t.point(symbol.position)?;
        for entry in &mut symbol.entries {
            entry.position = t.point(entry.position)?;
            changed.push(entry.id);
        }
    }
    for contact in boundary {
        let a = contact.site;
        let b = t.point(a)?;
        if a == b {
            continue;
        }
        if let Some((id, at_start)) = contact.free_tip {
            let wire = target
                .wires
                .iter_mut()
                .find(|w| w.id == id)
                .ok_or(EngineError::UnknownId)?;
            let tip = if at_start { 0 } else { wire.vertices.len() - 1 };
            wire.vertices = crate::commands::orthogonal_wire_vertex_path(&wire.vertices, tip, b)?;
            if !changed.contains(&id) {
                changed.push(id);
            }
            continue;
        }
        let mut vertices = vec![a, Point::new(a.x, b.y), b];
        vertices.dedup();
        let id = Id::new_v4();
        target.wires.push(Wire {
            id,
            sheet_id: sheet,
            vertices,
        });
        bridges.insert(id);
    }
    let old = std::mem::replace(&mut s.schematic, target);
    if before.is_some_and(|v| v != islands(s, &bridges)) {
        s.schematic = old;
        return Err(EngineError::ConnectivityChanged);
    }
    changed.extend(bridges);
    Ok(changed)
}
