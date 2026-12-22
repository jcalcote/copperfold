//! Local schematic snippets carry the selected library closure. No external
//! reference is resolved on paste and no destination definition is replaced.
use super::*;
use eda_model::{Footprint, Symbol, schematic::CatalogPart, signals::SwapGroups};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Dependencies {
    version: u16,
    symbols: Vec<Symbol>,
    footprints: Vec<Footprint>,
    catalog: Vec<CatalogPart>,
    groups: BTreeMap<Id, SwapGroups>,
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
        if footprints.len() != fps.len()
            || symbols.iter().any(|id| !parts.iter().any(|v| v.id == *id))
        {
            return Err(EngineError::MissingLibraryObject);
        }
        let groups = parts
            .iter()
            .filter_map(|v| s.symbols.swap_groups.get(&v.id).map(|g| (v.id, g.clone())))
            .collect();
        Ok(Self {
            version: 1,
            symbols: parts,
            footprints,
            catalog,
            groups,
        })
    }
    fn install(&self, dest: &mut ProjectState) -> Result<(), EngineError> {
        if self.version != 1 {
            return Err(EngineError::Snippet("Unsupported snippet version".into()));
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
        if Dependencies::collect(&trial, &self)? != *deps {
            return Err(EngineError::Snippet(
                "Snippet dependencies are incomplete or inconsistent".into(),
            ));
        }
        self.project_id = Some(trial.manifest.id);
        let ids = self.paste(&mut trial, sheet, t, reset)?;
        *s = trial;
        Ok(ids)
    }
}
