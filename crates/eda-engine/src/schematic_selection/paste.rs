//! A Smart Paste keeps the ID maps of each independent copy separate.
//! Preview and commit both validate the entire set against the destination.
use super::*;
use eda_model::schematic::SheetTerminal;

pub const MAX_OBJECTS: usize = 4096;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasteSet {
    pub project: Id,
    pub blocks: Vec<Block>,
    pub parent: Option<Id>,
    pub terminals: Vec<SheetTerminal>,
}
impl Block {
    pub fn blank(project: Id) -> Self {
        Self {
            project_id: Some(project),
            dependencies: None,
            components: vec![],
            directives: vec![],
            masks: vec![],
            buses: vec![],
            wires: vec![],
            junctions: vec![],
            labels: vec![],
            bindings: vec![],
        }
    }
    pub fn count(&self) -> usize {
        self.components.len()
            + self.directives.len()
            + self.masks.len()
            + self.buses.len()
            + self.wires.len()
            + self.junctions.len()
            + self.labels.len()
    }
}
fn invalid(reason: &str) -> EngineError {
    EngineError::InvalidParameters(reason.into())
}
impl PasteSet {
    pub fn paste(
        self,
        s: &mut ProjectState,
        sheet: Id,
        t: Transform,
    ) -> Result<Vec<Id>, EngineError> {
        self.paste_with_reset(s, sheet, t, false)
    }
    pub(super) fn paste_with_reset(
        self,
        s: &mut ProjectState,
        sheet: Id,
        t: Transform,
        reset_designators: bool,
    ) -> Result<Vec<Id>, EngineError> {
        if self.project != s.manifest.id
            || self.blocks.iter().any(|b| b.portable() || b.count() == 0)
        {
            return Err(EngineError::UnknownId);
        }
        let count = self.blocks.iter().map(Block::count).sum::<usize>() + self.terminals.len();
        if !(1..=MAX_OBJECTS).contains(&count) {
            return Err(invalid("Choose 1–4096 objects"));
        }
        let old = s.schematic.clone();
        let result = self.insert(s, sheet, t, reset_designators);
        if result.is_err() {
            s.schematic = old
        }
        result
    }
    fn insert(
        mut self,
        s: &mut ProjectState,
        sheet: Id,
        t: Transform,
        reset_designators: bool,
    ) -> Result<Vec<Id>, EngineError> {
        // A single contact (e.g. a label dropped on a wire) is intentional.
        // Do not let a long generated lead bridge two existing nets, even
        // when neither has an explicit net label.
        let mut existing = HashMap::new();
        for (index, net) in compile_islands(s, true).into_iter().enumerate() {
            for id in net.drawing_ids {
                existing.insert((id, None), index);
            }
            for pin in net.pins {
                existing.insert((pin.component_id, Some(pin.symbol_pin_id)), index);
            }
        }
        let mut ids = Vec::new();
        let mut stamps = HashMap::new();
        for (stamp, b) in self.blocks.drain(..).enumerate() {
            b.check_paste_geometry(t)?;
            let added = b.insert_copy(s, sheet, t, reset_designators)?;
            stamps.extend(added.iter().map(|&id| (id, stamp)));
            ids.extend(added);
        }
        let page = s
            .schematic
            .sheets
            .iter_mut()
            .find(|p| p.id == sheet)
            .ok_or(EngineError::UnknownId)?;
        let owner = self
            .parent
            .map(|id| {
                page.symbols
                    .iter_mut()
                    .find(|sym| sym.id == id)
                    .ok_or(EngineError::UnknownId)
            })
            .transpose()?;
        let group = if let Some(sym) = owner {
            let dim = sym.dimensions();
            sym.size = Some(dim);
            for term in &self.terminals {
                let q = t.point(term.position)?;
                let x =
                    q.x.checked_sub(sym.position.x)
                        .ok_or(EngineError::InvalidGeometry)?;
                let y =
                    q.y.checked_sub(sym.position.y)
                        .ok_or(EngineError::InvalidGeometry)?;
                if !(0..=dim.x).contains(&x)
                    || !(0..=dim.y).contains(&y)
                    || !(x == 0 || x == dim.x || y == 0 || y == dim.y)
                {
                    return Err(invalid(
                        "Entries must fit on the selected sheet symbol edge",
                    ));
                }
            }
            &mut sym.entries
        } else {
            &mut page.ports
        };
        let mut occupied: HashSet<_> = group.iter().map(|t| t.position).collect();
        let mut names: HashSet<_> = group
            .iter()
            .map(|t| s.manifest.signal_key(&t.name))
            .collect();
        for mut term in self.terminals.drain(..) {
            term.id = Id::new_v4();
            term.position = t.point(term.position)?;
            term.facing = term.facing.rotated(t.rotation);
            if term.position.x.unsigned_abs() >= 1 << 45
                || term.position.y.unsigned_abs() >= 1 << 45
                || term
                    .length
                    .is_some_and(|n| n <= 0 || n >= 1 << 45 || self.parent.is_some())
            {
                return Err(EngineError::InvalidGeometry);
            }
            let key = s.manifest.signal_key(&term.name);
            if !occupied.insert(term.position) || !names.insert(key) {
                return Err(invalid(
                    "Duplicate interface name or occupied terminal position",
                ));
            }
            crate::bus::check_declaration(&term.name, s.manifest.exact_names())?;
            ids.push(term.id);
            group.push(term);
        }
        // Physical compilation normally prefers an explicit label to a
        // terminal name. Retain both spellings for this safety check, whether
        // the terminal or the label was placed first and even across a lead.
        let signals: HashMap<_, _> = page
            .ports
            .iter()
            .chain(page.symbols.iter().flat_map(|symbol| &symbol.entries))
            .map(|term| (term.id, s.manifest.signal_key(&term.name)))
            .chain(
                s.schematic
                    .labels
                    .iter()
                    .filter(|label| label.sheet_id == sheet)
                    .map(|label| (label.id, s.manifest.signal_key(&label.name))),
            )
            .collect();
        crate::directives::reattach(s, sheet, &ids)?;
        eda_format::project_io::validate_project(s).map_err(|e| invalid(&e.to_string()))?;
        let new: HashSet<_> = ids.iter().copied().collect();
        for island in compile_islands(s, false) {
            let members = island
                .drawing_ids
                .iter()
                .copied()
                .chain(island.pins.iter().map(|p| p.component_id));
            if !members.clone().any(|id| new.contains(&id)) {
                continue;
            }
            let copies: HashSet<_> = members.filter_map(|id| stamps.get(&id)).collect();
            let prior: HashSet<_> = island
                .drawing_ids
                .iter()
                .map(|&id| (id, None))
                .chain(
                    island
                        .pins
                        .iter()
                        .map(|p| (p.component_id, Some(p.symbol_pin_id))),
                )
                .filter_map(|key| existing.get(&key))
                .collect();
            let names: HashSet<_> = island
                .names
                .iter()
                .map(|n| s.manifest.signal_key(n))
                .chain(
                    island
                        .drawing_ids
                        .iter()
                        .filter_map(|id| signals.get(id).cloned()),
                )
                .collect();
            if copies.len() > 1 || names.len() > 1 || prior.len() > 1 {
                return Err(invalid(
                    "Contact would short different signals or independent copies",
                ));
            }
        }
        Ok(ids)
    }
}
