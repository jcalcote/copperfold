//! Providers resolve external catalog keys into self-contained native definitions.
//! Search and preview never modify the project.
pub mod authoring;
pub mod datasheets;
mod easyeda;
pub(crate) mod kicad;

/// KiCad's unpaired engineering drawing layers, including display aliases.
/// Keep the original spelling on each DrawingPath for round trips.
pub fn kicad_eco_layer(layer: &str) -> Option<u8> {
    match layer {
        "Eco1.User" | "User.Eco1" => Some(1),
        "Eco2.User" | "User.Eco2" => Some(2),
        _ => None,
    }
}
mod librepcb;
mod official;
pub mod packages;
mod registry;
pub(crate) mod sexpr;

use anyhow::{Context, Result, ensure};
use eda_model::{Footprint, PadShape, Symbol};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize)]
pub struct LibraryEntry {
    pub key: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryPart {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_units: Vec<Symbol>,
    pub symbol: Symbol,
    pub footprint: Footprint,
    #[serde(default)]
    pub alternates: Vec<Footprint>,
    pub notices: Vec<String>,
}

impl LibraryPart {
    pub fn simulation_models(&self) -> &[eda_model::schematic::SpiceAsset] {
        self.symbol.import.as_ref().map_or(&[], |o| &o.spice_models)
    }

    pub fn validate(&self) -> Result<()> {
        for s in std::iter::once(&self.symbol).chain(&self.other_units) {
            s.validate_functions().map_err(anyhow::Error::msg)?;
            if let Some(v) = s.view {
                v.validate().map_err(anyhow::Error::msg)?;
            }
        }
        for model in self.simulation_models() {
            crate::simulation::spice::definition(model)?;
        }
        let origin = self
            .symbol
            .import
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("missing source identity"))?;
        ensure!(
            !origin.provider.is_empty()
                && !origin.device_key.is_empty()
                && !origin.revision.is_empty(),
            "missing source identity"
        );
        ensure!(
            origin.footprint_id == self.footprint.id,
            "default footprint does not match"
        );
        ensure!(
            !self.symbol.name.trim().is_empty() && !self.footprint.name.trim().is_empty(),
            "missing definition name"
        );
        ensure!(
            origin
                .alternate_footprint_ids
                .iter()
                .copied()
                .eq(self.alternates.iter().map(|f| f.id)),
            "alternative identities do not match definitions"
        );
        let mut definitions = HashSet::new();
        let mut used_pins = std::collections::HashMap::new();
        for symbol in std::iter::once(&self.symbol).chain(&self.other_units) {
            ensure!(
                symbol.annotations.iter().all(|t| t.valid()),
                "invalid symbol annotation"
            );
            if let Some(unit) = symbol.unit {
                ensure!(
                    unit.family == self.symbol.id
                        && unit.number > 0
                        && unit.style > 0
                        && definitions.insert((unit.number, unit.style)),
                    "invalid or duplicate package unit"
                );
                for pin in &symbol.pins {
                    for number in pin.pad_numbers() {
                        if let Some(shared) = used_pins.insert((unit.style, number), pin.shared) {
                            ensure!(
                                shared && pin.shared
                                    || symbol.display.pin_connections.duplicates.is_some(),
                                "pin {} appears on two units in the same style",
                                number
                            );
                        }
                    }
                }
            } else {
                ensure!(self.other_units.is_empty(), "missing unit identity");
            }
        }
        let mut ids = HashSet::new();
        for fp in std::iter::once(&self.footprint).chain(&self.alternates) {
            crate::custom_land::validate(fp)?;
            ensure!(ids.insert(fp.id), "duplicate footprint variant");
            ensure!(
                fp.valid_process_geometry()
                    && fp
                        .keepouts
                        .iter()
                        .all(|k| crate::board_shape::valid_outline(&k.polygon)),
                "invalid footprint process geometry"
            );
            let mut numbers = HashSet::new();
            let mut pad_ids = HashSet::new();
            for pad in &fp.pads {
                numbers.insert(&pad.number);
                ensure!(
                    (pad.footprint_only || !pad.number.is_empty()) && pad_ids.insert(pad.id),
                    "empty electrical pad number or duplicate pad identity"
                );
                ensure!(
                    pad.width > 0
                        && pad.height > 0
                        && (0..=pad.width.min(pad.height)).contains(&pad.drill)
                        && matches!(pad.layer_mask, 1..=3)
                        && pad.valid_apertures(),
                    "invalid geometry for pad {}",
                    pad.number
                );
                ensure!(
                    pad.shape != PadShape::Circle || pad.width == pad.height,
                    "non-circular pad {}",
                    pad.number
                );
            }
            for pad in fp.pads.iter().filter(|p| p.footprint_only) {
                numbers.remove(&pad.number);
            }
            if fp.details.mounting_hole {
                ensure!(
                    fp.valid_mounting_hole(&self.symbol)
                        && self.other_units.is_empty()
                        && self.alternates.is_empty(),
                    "pinless artwork requires nonplated holes or one isolated round plated hole"
                );
            } else {
                ensure!(!numbers.is_empty(), "part has no electrical pads");
            }
            let mut physical = HashSet::new();
            for unit in std::iter::once(&self.symbol).chain(&self.other_units) {
                let mut local = HashSet::new();
                for pin in &unit.pins {
                    for number in pin.pad_numbers() {
                        ensure!(!number.is_empty(), "symbol pin has no pad number");
                        if !numbers.contains(number)
                            && fp.details.unplaced_terminals.iter().any(|n| n == number)
                        {
                            continue;
                        }
                        ensure!(
                            numbers.contains(number),
                            "unmatched symbol pin {number}: no electrical pad with that number in {}. Check the source symbol and pad numbers, correct the mapping and retry.",
                            fp.name
                        );
                        ensure!(
                            local.insert(number)
                                || unit.display.pin_connections.duplicates.is_some(),
                            "duplicate symbol pin mapping to pad {number}. Correct the source mapping and retry."
                        );
                        if unit.unit.is_none_or(|u| u.style == 1) {
                            physical.insert(number);
                        }
                    }
                }
            }
            ensure!(physical == numbers, "footprint contains unmapped pads");
        }
        Ok(())
    }
}

/// Triangulate a single simple concave contour using local coordinates. The
/// original vertices remain authoritative for editing and drawing its perimeter.
pub fn concave_fill_indices(points: &[eda_model::Point]) -> Result<Vec<usize>> {
    ensure!(
        points.len() <= 2048,
        "concave symbol fill exceeds 2048 vertices"
    );
    ensure!(
        crate::board_shape::valid_outline(points),
        "invalid or intersecting symbol fill"
    );
    let xy: Vec<_> = points
        .iter()
        .flat_map(|p| [p.x as f64, p.y as f64])
        .collect();
    let indices = earcutr::earcut(&xy, &[], 2).context("triangulating symbol fill")?;
    ensure!(
        !indices.is_empty() && earcutr::deviation(&xy, &[], 2, &indices) < 1e-8,
        "incomplete symbol fill"
    );
    Ok(indices)
}

pub trait LibrarySource {
    /// Providers with independent electrical models can return them without a CAD pair.
    fn simulation_models(&self, _key: &str) -> Result<Vec<eda_model::schematic::SpiceAsset>> {
        Ok(vec![])
    }
    fn search(&self, query: &str) -> Result<Vec<LibraryEntry>>;
    fn search_page(&self, query: &str, offset: usize) -> Result<Vec<LibraryEntry>> {
        Ok(self
            .search(query)?
            .into_iter()
            .skip(offset)
            .take(SEARCH_LIMIT)
            .collect())
    }
    fn resolve(&self, key: &str) -> Result<LibraryPart>;
    fn resolve_with_review(
        &self,
        key: &str,
        _review: &mut crate::simulation::spice::SourceReview,
    ) -> Result<LibraryPart> {
        self.resolve(key)
    }
}

pub const SEARCH_LIMIT: usize = 100;

pub struct Provider {
    pub key: &'static str,
    pub name: &'static str,
    pub locator_label: &'static str,
    pub folder_picker: bool,
    pub default_locator: &'static str,
    connect: fn(&str) -> Result<Box<dyn LibrarySource>>,
}

pub const PROVIDERS: &[Provider] = &[
    Provider {
        key: "librepcb",
        name: "LibrePCB",
        locator_label: "Official LibrePCB catalog (downloads once) or a local library folder",
        default_locator: "official:all",
        folder_picker: true,
        connect: |locator| Ok(Box::new(librepcb::LibrePcb::open(locator)?)),
    },
    Provider {
        key: "kicad",
        name: "Import from File",
        locator_label: "KiCad package (ZIP or folder), or parts from a saved KiCad project",
        folder_picker: true,
        default_locator: "",
        connect: |locator| {
            let path = std::path::Path::new(locator);
            if path.extension().is_some_and(|e| {
                e.eq_ignore_ascii_case("kicad_pro") || e.eq_ignore_ascii_case("pro")
            }) {
                Ok(Box::new(crate::kicad_project::Source::open(path)?))
            } else {
                Ok(Box::new(kicad::Package::open(locator)?))
            }
        },
    },
    Provider {
        key: "datasheets",
        name: "Datasheets.md",
        locator_label: "Public manufacturer catalog",
        folder_picker: false,
        default_locator: "online",
        connect: |locator| {
            ensure!(
                locator == "online",
                "use online for the Datasheets.md catalog"
            );
            Ok(Box::new(datasheets::Catalog::default()))
        },
    },
    Provider {
        key: "easyeda",
        name: "EasyEDA / LCSC",
        locator_label: "Search parts via tscircuit, or enter an LCSC number (e.g. C2838500).",
        default_locator: "online",
        folder_picker: false,
        connect: |locator| {
            ensure!(locator == "online", "use online for the EasyEDA catalog");
            Ok(Box::new(easyeda::Catalog::new()))
        },
    },
];

pub(crate) fn canonical_provider(key: &str) -> &str {
    match key {
        "snapmagic" => "kicad",
        key => key,
    }
}

/// The adapter interprets its locator. Search results carry opaque device keys.
pub fn open_source(provider: &str, locator: &str) -> Result<Box<dyn LibrarySource>> {
    let provider = PROVIDERS
        .iter()
        .find(|p| p.key == canonical_provider(provider))
        .with_context(|| format!("unknown library provider {provider}"))?;
    (provider.connect)(locator)
}

/// Check LibrePCB for updated libraries, publishing only a complete verified catalog.
pub fn refresh_official_catalog() -> Result<usize> {
    Ok(registry::roots(true)?.len())
}

pub(crate) fn check_fill(vertices: &[eda_model::Point]) -> Result<(), crate::EngineError> {
    librepcb::validate_symbol_fill(&mut vertices.to_vec())
        .map_err(|_| crate::EngineError::InvalidGeometry)
}
