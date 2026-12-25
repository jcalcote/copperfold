//! Local schematic snippets carry the selected library closure. No external
//! reference is resolved on paste and no destination definition is replaced.
use super::*;
use eda_model::{Footprint, Symbol, schematic::CatalogPart, signals::SwapGroups};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Dependencies {
    version: u16,
    // Optional dependencies (alternate units and swap groups) cannot be
    // inferred from the placed component alone. v1 had no inventory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    counts: Option<[usize; 4]>,
    symbols: Vec<Symbol>,
    footprints: Vec<Footprint>,
    catalog: Vec<CatalogPart>,
    groups: BTreeMap<Id, SwapGroups>,
}

// Same native envelope as Bus::valid and placement. Leave headroom for
// origin shifts, mirrored offsets, bounds padding and intersection products.
fn bounded(n: i64) -> bool {
    n.unsigned_abs() < 1 << 45
}
fn point(p: Point) -> bool {
    bounded(p.x) && bounded(p.y)
}
fn stroke(s: &eda_model::schematic::SymbolStroke) -> bool {
    bounded(s.width) && s.vertices.iter().copied().all(point)
}
fn symbol_geometry(s: &Symbol) -> bool {
    s.pin_name_offset.is_none_or(bounded)
        && s.view.is_none_or(|v| v.validate().is_ok())
        && s.artwork.iter().all(stroke)
        && s.annotations
            .iter()
            .all(|a| point(a.position) && bounded(a.height) && a.valid())
        && s.pins.iter().all(|p| {
            point(p.position)
                && p.valid_lead()
                && p.inversion
                    .as_ref()
                    .is_none_or(|i| point(i.center) && i.radius > 0 && bounded(i.radius))
        })
}
fn footprint_geometry(f: &Footprint) -> bool {
    use eda_model::schematic::Aperture;
    let d = &f.details;
    f.pads.iter().all(|p| {
        point(p.position)
            && [p.width, p.height, p.drill].into_iter().all(bounded)
            && [p.clearance, p.mask_expansion, p.paste_expansion]
                .into_iter()
                .flatten()
                .all(bounded)
            && p.process.is_none_or(|proc| {
                [proc.mask, proc.paste].into_iter().all(|a| match a {
                    Aperture::Window { width, height, .. } => bounded(width) && bounded(height),
                    _ => true,
                })
            })
    }) && f
        .holes
        .iter()
        .all(|h| point(h.position) && bounded(h.diameter) && h.mask_expansion.is_none_or(bounded))
        && f.process_windows
            .iter()
            .all(|w| point(w.position) && bounded(w.width) && bounded(w.height))
        && f.legend
            .iter()
            .all(|l| bounded(l.width) && l.vertices.iter().copied().all(point))
        && d.captions
            .iter()
            .all(|p| p.valid() && p.caption.as_ref().is_some_and(|c| c.owner.is_none()))
        && d.legend_text
            .iter()
            .all(|l| point(l.position) && [l.width, l.height, l.thickness].into_iter().all(bounded))
        && d.drawings
            .iter()
            .all(|p| bounded(p.width) && bounded(p.height) && p.points.iter().copied().all(point))
        && f.keepouts
            .iter()
            .flat_map(|k| &k.polygon)
            .chain(&d.assembly)
            .chain(&d.courtyard)
            .copied()
            .all(point)
        && f.paste_artwork
            .iter()
            .chain(&f.mask_artwork)
            .chain(&d.top_legend)
            .chain(d.copper.iter().map(|r| &r.outline))
            .all(stroke)
}
fn conflict() -> EngineError {
    EngineError::Snippet("A library ID has a different definition. Resolve the library conflict before placing this snippet.".into())
}
fn merge<T: Clone + Eq>(
    dest: &mut Vec<T>,
    from: &[T],
    id: impl Fn(&T) -> Id,
) -> Result<(), EngineError> {
    for incoming in from {
        if let Some(existing) = dest.iter().find(|current| id(current) == id(incoming)) {
            if existing != incoming {
                return Err(conflict());
            }
        } else {
            dest.push(incoming.clone());
        }
    }
    Ok(())
}
impl Dependencies {
    fn collect(s: &ProjectState, block: &Block) -> Result<Self, EngineError> {
        let symbols: HashSet<_> = block.components.iter().map(|c| c.symbol_id).collect();
        let families: HashSet<_> = s
            .symbols
            .symbols
            .iter()
            .filter(|v| symbols.contains(&v.id))
            .filter_map(|v| v.unit.map(|u| u.family))
            .collect();
        let mut parts: Vec<_> = s
            .symbols
            .symbols
            .iter()
            .filter(|v| {
                symbols.contains(&v.id) || v.unit.is_some_and(|u| families.contains(&u.family))
            })
            .cloned()
            .collect();
        parts.sort_by_key(|s| s.id);
        let mut catalog: Vec<_> = s
            .symbols
            .catalog_parts
            .iter()
            .filter(|v| {
                block
                    .components
                    .iter()
                    .any(|c| c.part_options.catalog_part == Some(v.id))
            })
            .cloned()
            .collect();
        catalog.sort_by_key(|c| c.id);
        let mut fps: HashSet<_> = block
            .components
            .iter()
            .filter_map(|c| c.footprint_id)
            .chain(catalog.iter().map(|c| c.footprint_id))
            .collect();
        for origin in parts.iter().filter_map(|v| v.import.as_ref()) {
            fps.insert(origin.footprint_id);
            fps.extend(&origin.alternate_footprint_ids);
        }
        let mut footprints: Vec<_> = s
            .footprints
            .footprints
            .iter()
            .filter(|v| fps.contains(&v.id))
            .cloned()
            .collect();
        footprints.sort_by_key(|f| f.id);
        if block
            .components
            .iter()
            .filter_map(|c| c.part_options.catalog_part)
            .any(|id| !catalog.iter().any(|c| c.id == id))
            || families.iter().any(|id| !parts.iter().any(|v| v.id == *id))
            || footprints.len() != fps.len()
            || symbols.iter().any(|id| !parts.iter().any(|v| v.id == *id))
        {
            return Err(EngineError::MissingLibraryObject);
        }
        let groups: BTreeMap<_, _> = parts
            .iter()
            .filter_map(|v| s.symbols.swap_groups.get(&v.id).map(|g| (v.id, g.clone())))
            .collect();
        Ok(Self {
            version: 2,
            counts: Some([parts.len(), footprints.len(), catalog.len(), groups.len()]),
            symbols: parts,
            footprints,
            catalog,
            groups,
        })
    }
    fn install(&self, dest: &mut ProjectState) -> Result<(), EngineError> {
        if !matches!(self.version, 1 | 2) {
            return Err(EngineError::Snippet("Unsupported snippet version".into()));
        }
        if !self.symbols.iter().all(symbol_geometry)
            || !self.footprints.iter().all(footprint_geometry)
        {
            return Err(EngineError::InvalidGeometry);
        }
        for sym in &self.symbols {
            if dest.symbols.symbols.iter().any(|s| s.id == sym.id)
                && self.groups.get(&sym.id) != dest.symbols.swap_groups.get(&sym.id)
            {
                return Err(conflict());
            }
            if self.groups.get(&sym.id).is_some_and(|g| {
                g.pins
                    .keys()
                    .any(|id| !sym.pins.iter().any(|p| p.id == *id))
            }) {
                return Err(EngineError::MissingLibraryObject);
            }
        }
        merge(&mut dest.symbols.symbols, &self.symbols, |s| s.id)?;
        merge(&mut dest.footprints.footprints, &self.footprints, |f| f.id)?;
        merge(&mut dest.symbols.catalog_parts, &self.catalog, |c| c.id)?;
        for (id, g) in &self.groups {
            if dest
                .symbols
                .swap_groups
                .entry(*id)
                .or_insert_with(|| g.clone())
                != g
            {
                return Err(conflict());
            }
        }
        Ok(())
    }
}
impl Block {
    pub(super) fn check_paste_geometry(&self, t: Transform) -> Result<(), EngineError> {
        if !matches!(t.rotation, 0 | 90 | 180 | 270) {
            return Err(EngineError::InvalidRotation);
        }
        let placed = |p| point(p) && t.point(p).is_ok_and(point);
        if !point(t.anchor)
            || !point(t.destination)
            || self.components.iter().any(|c| {
                !placed(c.position)
                    || !c.part_options.designator_offset.is_none_or(point)
                    || !c.part_options.value_offset.is_none_or(point)
            })
            || self.labels.iter().any(|l| {
                !placed(l.position)
                    || !l.style.valid()
                    || !l.valid_power(true)
                    || l.power
                        .as_ref()
                        .and_then(|p| p.custom.as_ref())
                        .is_some_and(|a| !symbol_geometry(&a.symbol))
                    || l.power
                        .as_ref()
                        .is_some_and(|p| !p.caption_offset.is_none_or(point))
            })
            || self
                .directives
                .iter()
                .any(|d| !d.valid() || !placed(d.origin()))
            || self
                .masks
                .iter()
                .any(|m| !m.valid() || !placed(m.start) || !placed(m.end))
            || self.junctions.iter().any(|j| !placed(j.position))
            || self.wires.iter().any(|w| {
                w.width_um
                    .is_some_and(|width| !(10..=5000).contains(&width))
                    || !w.vertices.iter().copied().all(placed)
            })
            || self
                .buses
                .iter()
                .any(|b| !b.valid() || !b.vertices.iter().copied().all(placed))
        {
            return Err(EngineError::InvalidGeometry);
        }
        Ok(())
    }
    pub fn snippet(s: &ProjectState, ids: &[Id]) -> Result<Self, EngineError> {
        let mut block = Self::capture(s, ids)?;
        block.project_id = None;
        block.dependencies = Some(Box::new(Dependencies::collect(s, &block)?));
        Ok(block)
    }
    pub fn portable(&self) -> bool {
        self.dependencies.is_some()
    }
    pub fn inventory(&self) -> Option<(usize, usize)> {
        self.dependencies
            .as_ref()
            .map(|d| (d.symbols.len(), d.footprints.len()))
    }
    pub(super) fn paste_portable(
        mut self,
        s: &mut ProjectState,
        sheet: Id,
        t: Transform,
        reset: bool,
    ) -> Result<Vec<Id>, EngineError> {
        let deps = self
            .dependencies
            .take()
            .ok_or(EngineError::MissingLibraryObject)?;
        let mut trial = s.clone();
        deps.install(&mut trial)?;
        let mut expected = Dependencies::collect(&trial, &self)?;
        if deps.version == 1 {
            expected.version = 1;
            expected.counts = None;
        }
        if expected != *deps || self.project_id.is_some() {
            return Err(EngineError::Snippet(
                "Snippet dependencies are incomplete or inconsistent".into(),
            ));
        }
        if !reset {
            let mut names: HashSet<_> = s
                .schematic
                .components
                .iter()
                .map(|c| c.designator.trim().to_lowercase())
                .collect();
            let mut packages = HashSet::new();
            for c in &self.components {
                let key = c.designator.trim().to_lowercase();
                if packages.insert(c.physical_id())
                    && !key.is_empty()
                    && !key.ends_with('?')
                    && !names.insert(key)
                {
                    return Err(EngineError::Snippet(format!(
                        "{} already in use. Enable Reset Parts Designators On Paste.",
                        c.designator
                    )));
                }
            }
        }
        self.project_id = Some(trial.manifest.id);
        let ids = self.paste(&mut trial, sheet, t, reset)?;
        *s = trial;
        Ok(ids)
    }
}
