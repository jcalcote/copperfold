//! Self-contained free schematic model validation shared by inspection and adoption.
use anyhow::{Context, Result, ensure};
use eda_format::cfb;
use eda_model::{Id, Point, ProjectState, Symbol};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
pub const STREAM: &str = "Copperfold/FreeSymbols";
const LIMIT: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub library: Id,
    pub basename: String,
    pub symbol: Symbol,
}
pub type Registry = HashMap<Id, Definition>;

fn bounded(p: Point) -> bool {
    p.x.unsigned_abs() < 1 << 50 && p.y.unsigned_abs() < 1 << 50
}
impl Definition {
    pub fn new(lib: Id, name: &str, s: &Symbol) -> Self {
        let mut symbol = s.clone();
        if let Some(o) = &mut symbol.import {
            o.bodies.clear();
            o.step_model = None;
            if o.references.links.is_empty() {
                o.spice_models.clear();
                o.datasheet_pdf.clear();
            }
            o.alternate_footprint_ids.clear();
            o.footprint_id = Id::nil();
        }
        Self {
            library: lib,
            basename: name.to_owned(),
            symbol,
        }
    }
    pub fn validate(&self) -> Result<()> {
        let s = &self.symbol;
        s.validate_functions().map_err(anyhow::Error::msg)?;
        ensure!(
            !self.library.is_nil()
                && !s.id.is_nil()
                && s.id != self.library
                && !s.name.trim().is_empty()
                && !self.basename.is_empty()
                && !self.basename.contains(['/', '\\'])
                && self.basename.len() <= 1024,
            "Invalid embedded library identity"
        );
        ensure!(
            Self::new(self.library, &self.basename, s) == *self,
            "Embedded physical assets unsupported"
        );
        ensure!(
            !s.pins.is_empty()
                || (s.display.hardware.is_some() && s.unit.is_none() && !s.artwork.is_empty()),
            "Empty symbol or part slot · add pins first"
        );
        if let Some(u) = s.unit {
            ensure!(
                u.number > 0 && u.style > 0 && !u.family.is_nil(),
                "Invalid part slot"
            )
        }
        ensure!(
            !s.pins.iter().any(|pin| pin.hidden_net.is_some()
                && pin.electrical_type == eda_model::ElectricalType::NoConnect),
            "No Connect pin cannot have a hidden net"
        );
        let mut numbers = HashSet::new();
        ensure!(
            s.pins.iter().all(|p| !p.number.trim().is_empty()
                && (numbers.insert(p.number.trim())
                    || s.display.pin_connections.duplicates.is_some())
                && bounded(p.position)
                && p.hidden_net
                    .as_ref()
                    .is_none_or(|n| p.hidden && !n.trim().is_empty())
                && (!p.shared || s.unit.is_some())
                && p.inversion
                    .as_ref()
                    .is_none_or(|b| bounded(b.center) && b.radius > 0 && b.radius < 1 << 50)),
            "Invalid pin, hidden net or duplicate terminal"
        );
        ensure!(
            s.artwork.iter().all(
                |a| a.vertices.iter().copied().all(bounded) && a.width.unsigned_abs() < 1 << 50
            ) && s
                .annotations
                .iter()
                .all(|a| a.valid() && bounded(a.position)),
            "Invalid symbol geometry"
        );
        Ok(())
    }
}

fn validate(s: &ProjectState) -> Result<()> {
    eda_format::project_io::validate_pin_functions(s)?;
    let mut ids = HashSet::from([s.schematic.id]);
    ensure!(
        !s.schematic.id.is_nil()
            && s.schematic
                .sheets
                .iter()
                .all(|sheet| !sheet.id.is_nil() && ids.insert(sheet.id)),
        "Invalid schematic identity"
    );
    let mut names = HashMap::new();
    let mut slots = HashSet::new();
    let mut packages = HashMap::new();
    let mut terminals = HashMap::new();
    let mut used = HashSet::new();
    let syms = &s.symbols.symbols;
    for sym in syms {
        ensure!(
            ids.insert(sym.id) && sym.pins.iter().all(|p| !p.id.is_nil() && ids.insert(p.id)),
            "Conflicting symbol or pin identity"
        );
    }
    for c in &s.schematic.components {
        let sym = syms
            .iter()
            .find(|x| x.id == c.symbol_id)
            .context("Missing embedded symbol definition")?;
        used.insert(sym.id);
        ensure!(
            !c.id.is_nil()
                && ids.insert(c.id)
                && bounded(c.position)
                && matches!(c.rotation, 0 | 90 | 180 | 270)
                && s.schematic.sheets.iter().any(|p| p.id == c.sheet_id)
                && c.footprint_id.is_none()
                && c.package_id.is_some() == sym.unit.is_some(),
            "Invalid component identity, geometry or binding"
        );
        ensure!(
            !c.designator.trim().is_empty()
                && names
                    .insert(c.designator.trim().to_ascii_lowercase(), c.physical_id())
                    .is_none_or(|old| old == c.physical_id()),
            "Duplicate or empty designator · press Tab to repair"
        );
        if let (Some(unit), Some(package)) = (sym.unit, c.package_id) {
            let data = (unit.family, &c.designator, &c.value);
            ensure!(
                !package.is_nil()
                    && packages.insert(package, data).is_none_or(|old| old == data)
                    && slots.insert((package, unit.number)),
                "Conflicting package or part slot"
            );
            for p in &sym.pins {
                if let Some(prev) = terminals.insert((package, &p.number), p) {
                    ensure!(
                        sym.display.pin_connections.duplicates.is_some()
                            || prev.shared
                                && p.shared
                                && prev.hidden_net == p.hidden_net
                                && prev.electrical_type == p.electrical_type,
                        "Conflicting shared terminal {}",
                        p.number
                    );
                }
            }
        }
    }
    ensure!(
        packages.keys().all(|p| !ids.contains(p)),
        "Conflicting package identity"
    );
    ensure!(used.len() == syms.len(), "Orphan symbol definition");
    Ok(())
}
pub fn payload(s: &ProjectState, registry: &Registry) -> Result<Vec<u8>> {
    validate(s)?;
    let mut definitions = vec![];
    let mut families = HashMap::new();
    for sym in &s.symbols.symbols {
        let d = registry.get(&sym.id).context("Missing source identity")?;
        ensure!(d.symbol == *sym, "Conflicting definition");
        d.validate()?;
        if let Some(unit) = sym.unit {
            ensure!(
                families
                    .insert(unit.family, d.library)
                    .is_none_or(|lib| lib == d.library),
                "Conflicting multipart source libraries"
            );
        }
        definitions.push(d);
    }
    let data = serde_json::to_vec(&(s.schematic.id, definitions))?;
    ensure!(data.len() <= LIMIT, "Embedded symbols exceed 16 MiB");
    let mut out = b"CFSY\x01".to_vec();
    out.extend(Sha256::digest(&data));
    out.extend(data);
    Ok(out)
}
pub fn decode(state: &ProjectState, doc: &cfb::NativeDocument) -> Result<(ProjectState, Registry)> {
    let mut s = state.clone();
    let mut registry = Registry::new();
    if let Some(bytes) = doc.extra_streams.get(STREAM) {
        ensure!(
            bytes.starts_with(b"CFSY\x01"),
            "Unsupported embedded symbol version"
        );
        ensure!(
            (37..=LIMIT + 37).contains(&bytes.len())
                && Sha256::digest(&bytes[37..])[..] == bytes[5..37],
            "Damaged embedded symbols"
        );
        let (id, list): (Id, Vec<Definition>) =
            serde_json::from_slice(&bytes[37..]).context("Invalid embedded symbols")?;
        ensure!(
            id == doc.id && !list.is_empty(),
            "Missing or foreign symbol payload"
        );
        for d in list {
            s.symbols.symbols.push(d.symbol.clone());
            ensure!(
                registry.insert(d.symbol.id, d).is_none(),
                "Duplicate embedded definition"
            );
        }
        ensure!(payload(&s, &registry)? == *bytes, "Unknown embedded fields");
    }
    Ok((s, registry))
}

impl Definition {
    /// Acquire a logical symbol only. A matching local symbol keeps its own
    /// assets and provenance, but this placement remains physically unbound.
    pub fn acquire(&self, state: &mut ProjectState) -> Result<bool> {
        self.validate()?;
        let id = self.symbol.id;
        if let Some(peer) = state.symbols.symbols.iter().find(|x| x.id == id) {
            ensure!(
                Self::new(self.library, &self.basename, peer) == *self,
                "Divergent definition for {} · {id}",
                self.symbol.name
            );
            return Ok(false);
        }
        state
            .manifest
            .extensions
            .entry("extension.free_source".into())
            .or_default()
            .insert(
                id.to_string(),
                serde_json::to_string(&format!("{} · {}", self.library, self.basename))?,
            );
        state.symbols.symbols.push(self.symbol.clone());
        Ok(true)
    }
}
