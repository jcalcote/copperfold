//! Offline family templates. Only the generated definitions and instance
//! requirements are persisted. Search and preview never touch project state.
mod catalog;
mod packages;
mod symbols;
use crate::{
    commands::{ApplyEffects, Command, Coordinate, EngineError, apply},
    library::LibraryPart,
};
use anyhow::{Context, Result, ensure};
pub use catalog::*;
pub use eda_model::schematic::SymbolMode;
use eda_model::{Id, Point, ProjectState, Symbol, schematic::GenericRatings};
pub use packages::pattern;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
pub use symbols::{display_symbol, has_modes};
const PROVIDER: &str = "copperfold.generic";
fn id(domain: &str, key: &str, index: usize) -> Id {
    let hash = Sha256::digest(format!("{PROVIDER}/1/{domain}/{key}/{index}"));
    Id::from_slice(&hash[..16]).unwrap()
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spec {
    #[serde(default)]
    pub mode: SymbolMode,
    pub family: String,
    pub package: String,
    pub value: String,
    #[serde(default)]
    pub ratings: GenericRatings,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Target {
    Place {
        sheet_id: Id,
        designator: String,
        position: Coordinate,
        #[serde(default)]
        rotation: u16,
        #[serde(default)]
        mirrored: bool,
        #[serde(default)]
        cut_wire: Option<Id>,
    },
    Edit {
        component_id: Id,
        #[serde(default)]
        reselected_order: bool,
    },
}
pub fn family(key: &str) -> Option<&'static Family> {
    ALL.iter().find(|f| f.key == key)
}
pub fn family_of(symbol: &Symbol) -> Option<&'static Family> {
    let origin = symbol.import.as_ref()?;
    if origin.provider != PROVIDER {
        return None;
    }
    family(origin.device_key.split(':').next()?)
}
impl Family {
    pub fn draft(&self) -> Spec {
        Spec {
            family: self.key.into(),
            mode: SymbolMode::Inherit,
            package: self.packages.split_whitespace().next().unwrap().into(),
            value: self.default.into(),
            ratings: Default::default(),
        }
    }
    pub fn custom_copy(&self, package: &str, iec: bool) -> Result<LibraryPart> {
        let mut part = self.part(package)?;
        if let std::borrow::Cow::Owned(s) = display_symbol(&part.symbol, iec) {
            part.symbol = s;
        }
        part.footprint = pattern(package)?;
        part.alternates.clear();
        let origin = part.symbol.import.as_mut().unwrap();
        origin.provider = crate::library::authoring::PROVIDER.into();
        origin.alternate_footprint_ids.clear();
        crate::library::authoring::duplicate(&mut part);
        crate::library::authoring::validate(&part)?;
        Ok(part)
    }
    pub fn part(&self, package: &str) -> Result<LibraryPart> {
        ensure!(
            self.packages.split_whitespace().any(|p| p == package),
            "Choose a compatible package"
        );
        let mut part = crate::library::authoring::blank();
        let dynamic = self.pins == "*";
        let mut fps = self
            .packages
            .split_whitespace()
            .filter(|p| !dynamic || *p == package)
            .map(pattern);
        part.footprint = fps.next().unwrap()?;
        part.alternates = fps.collect::<Result<_>>()?;
        let n = part.footprint.pads.len();
        let key = if dynamic {
            format!("{}:{n}", self.key)
        } else {
            self.key.to_string()
        };
        let s = &mut part.symbol;
        s.id = id("symbol", &key, 0);
        s.name = if dynamic {
            format!("{} {n} pin", self.name)
        } else {
            self.name.into()
        };
        let o = s.import.as_mut().unwrap();
        o.device_key = key.clone();
        o.provider = PROVIDER.into();
        o.revision = "1".into();
        o.prefix = self.prefix.into();
        o.footprint_id = part.footprint.id;
        o.alternate_footprint_ids = part.alternates.iter().map(|p| p.id).collect();
        o.spice_models = model(self)?.into_iter().collect();
        symbols::draw(s, self, &key, n);
        part.validate()?;
        Ok(part)
    }
}
impl Spec {
    pub fn from_component(state: &ProjectState, c: &eda_model::Component) -> Option<Self> {
        let symbol = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id)?;
        let f = family_of(symbol)?;
        let footprint = c
            .footprint_id
            .unwrap_or(symbol.import.as_ref()?.footprint_id);
        let package = f
            .packages
            .split_whitespace()
            .find(|p| id("fp", p, 0) == footprint)?;
        Some(Self {
            family: f.key.into(),
            mode: c.part_options.symbol_mode,
            package: package.into(),
            value: c.value.clone(),
            ratings: c.part_options.generic.clone()?,
        })
    }
    pub fn validate(&self) -> Result<&'static Family> {
        let f = family(&self.family).context("Unknown family")?;
        ensure!(
            f.packages.split_whitespace().any(|p| p == self.package),
            "Incompatible package"
        );
        let r = &self.ratings;
        ensure!(
            !self.value.trim().is_empty()
                && [
                    &self.value,
                    &r.construction,
                    &r.manufacturer,
                    &r.mpn,
                    &r.supplier,
                    &r.order_code
                ]
                .iter()
                .all(|s| s.len() <= 256 && !s.contains(char::is_control)),
            "Enter a value and single-line fields up to 256 bytes"
        );
        ensure!(r.tolerance_ppm <= 1_000_000, "Tolerance exceeds 100%");
        ensure!(
            r.manufacturer.trim().is_empty() == r.mpn.trim().is_empty()
                && r.supplier.trim().is_empty() == r.order_code.trim().is_empty(),
            "Complete manufacturer/MPN and supplier/order code pairs"
        );
        if matches!(
            f.glyph,
            "r" | "cap" | "polar" | "core" | "coil" | "pot" | "ntc" | "ptc" | "ldr"
        ) {
            let v = self.value.trim();
            let unit = if v.ends_with('F') {
                "C"
            } else if v.ends_with('H') {
                "L"
            } else if v.ends_with('Ω') || v.to_lowercase().ends_with("ohm") {
                "R"
            } else {
                ""
            };
            ensure!(
                unit.is_empty() || f.prefix.starts_with(unit),
                "Wrong unit for this component"
            );
            crate::simulation::passive(v)?;
        }
        Ok(f)
    }
}
// Keep case in engineering values (m and M are different). A package
// token such as 0805 must never also become an 805 ohm resistance.
fn passive_query(token: &str) -> Option<(&'static str, String)> {
    let mut v = token.to_owned();
    if v.ends_with(['f', 'h']) {
        let unit = v.pop()?.to_ascii_uppercase();
        v.push(unit);
    }
    crate::simulation::passive(&v).ok()?;
    let key = if v.ends_with(['F', 'p', 'n']) {
        "c"
    } else if v.ends_with('H') {
        "l"
    } else {
        "r"
    };
    Some((key, v))
}
pub fn search(query: &str) -> Vec<Spec> {
    let q = query.trim().to_lowercase();
    let mut mount = None;
    let mut package = None;
    let mut terms = Vec::new();
    for token in query.split_whitespace() {
        let lower = token.to_lowercase();
        let through = match lower.as_str() {
            "tht" | "through-hole" => Some(true),
            "smt" | "smd" => Some(false),
            _ => None,
        };
        if let Some(hole) = through {
            if mount.replace(hole).is_some_and(|v| v != hole) {
                return vec![];
            }
        } else if let Some(pkg) = ALL
            .iter()
            .flat_map(|f| f.packages.split_whitespace())
            .find(|p| p.eq_ignore_ascii_case(token))
        {
            if package.replace(pkg).is_some_and(|v| v != pkg) {
                return vec![];
            }
        } else {
            terms.push((lower, passive_query(token)))
        }
    }
    let mut matches: Vec<_> = ALL
        .iter()
        .filter_map(|f| {
            let mut spec = f.draft();
            let pkg = f.packages.split_whitespace().find(|p| {
                package.is_none_or(|v| v == *p)
                    && mount.is_none_or(|hole| {
                        pattern(p).is_ok_and(|fp| (fp.pads[0].drill > 0) == hole)
                    })
            })?;
            spec.package = pkg.into();
            let text = format!(
                "{} {} {} {} {}",
                f.name, f.key, f.prefix, f.default, f.group
            )
            .to_lowercase();
            for (term, passive) in &terms {
                if let Some((kind, value)) = passive
                    && matches!(f.key, "r" | "c" | "l")
                {
                    if *kind != f.key {
                        return None;
                    }
                    spec.value = value.clone();
                } else if !(text.contains(term)
                    || term == "op-amp" && f.glyph == "amp"
                    || term == "bjt" && matches!(f.glyph, "npn" | "pnp"))
                {
                    return None;
                }
            }
            Some(spec)
        })
        .collect();
    matches.sort_by_key(|spec| {
        let f = family(&spec.family).unwrap();
        if f.key == q || f.name.eq_ignore_ascii_case(&q) || f.default.eq_ignore_ascii_case(&q) {
            0
        } else if f.name.to_lowercase().starts_with(&q) {
            1
        } else {
            2
        }
    });
    matches
}
pub(crate) fn put(
    state: &mut ProjectState,
    spec: Spec,
    target: Target,
) -> Result<ApplyEffects, EngineError> {
    let err = |e: anyhow::Error| EngineError::LibraryImport(e.to_string());
    let family = spec.validate().map_err(err)?;
    if !spec.mode.is_default() && !has_modes(family) {
        return Err(EngineError::LibraryImport(
            "No alternate display mode for this symbol".into(),
        ));
    }
    let part = family.part(&spec.package).map_err(err)?;
    let symbol_id = part.symbol.id;
    let fp = id("fp", &spec.package, 0);
    let mut extra = ApplyEffects::default();
    let (component_id, command) = match target {
        Target::Place {
            sheet_id,
            designator,
            position,
            rotation,
            mirrored,
            cut_wire,
        } => {
            if !state.symbols.symbols.iter().any(|s| s.id == symbol_id) {
                extra = apply(
                    state,
                    Command::ImportLibraryPart {
                        part: Box::new(part),
                    },
                )?;
            }
            (
                None,
                Command::AddComponent {
                    sheet_id,
                    symbol_id,
                    footprint_id: Some(fp),
                    catalog_part: None,
                    package_id: None,
                    position,
                    rotation,
                    mirrored,
                    cut_wire,
                    designator,
                    value: spec.value,
                },
            )
        }
        Target::Edit {
            component_id,
            reselected_order,
        } => {
            let c = state
                .schematic
                .components
                .iter()
                .find(|c| c.id == component_id)
                .ok_or(EngineError::UnknownId)?;
            if let Some(old) = c.part_options.generic.as_ref() {
                let has_order = !old.order_code.is_empty() || !old.mpn.is_empty();
                let incoming = &spec.ratings;
                let same_order = (&old.manufacturer, &old.mpn, &old.supplier, &old.order_code)
                    == (
                        &incoming.manufacturer,
                        &incoming.mpn,
                        &incoming.supplier,
                        &incoming.order_code,
                    );
                let mut previous = old.clone();
                previous.reviewed = incoming.reviewed;
                if !reselected_order
                    && has_order
                    && same_order
                    && (previous != *incoming
                        || c.value != spec.value
                        || c.footprint_id != Some(fp))
                {
                    return Err(EngineError::LibraryImport("Requirements changed. Clear the previous ordering details or explicitly reselect the part.".into()));
                }
            }
            if c.symbol_id != symbol_id || c.part_options.generic.is_none() {
                return Err(EngineError::LibraryImport(
                    "Changing topology requires replacement".into(),
                ));
            }
            (
                Some(component_id),
                Command::SetComponent {
                    component_id,
                    designator: None,
                    value: Some(spec.value),
                    footprint_id: Some(Some(fp)),
                },
            )
        }
    };
    let mut result = apply(state, command)?;
    let cid = component_id.unwrap_or_else(|| result.0[0]);
    let c = state
        .schematic
        .components
        .iter_mut()
        .find(|c| c.id == cid)
        .ok_or(EngineError::UnknownId)?;
    c.part_options.generic = Some(spec.ratings);
    c.part_options.symbol_mode = spec.mode;
    result.0.extend(extra.0);
    result.1.extend(extra.1);
    result.2.extend(extra.2);
    Ok(result)
}
fn model(f: &Family) -> Result<Option<eda_model::schematic::SpiceAsset>> {
    use crate::simulation::{generic::LIBRARY, spice};
    let (name, order) = match f.key {
        "555" => {
            // Comparator-controlled latch with finite transition time. The resistive
            // divider also allows an external bypass on the control pin.
            let text =
                "* Generic 555. Ideal comparators, no supply limits or propagation specification.
.subckt TIMER REF TRIG OUT RESET CTRL THR DIS VS
R1 VS CTRL 5k
R2 CTRL LOW 5k
R3 LOW REF 5k
B1 SET REF V=min(V(LOW,TRIG),V(RESET,REF)-0.7)
B2 CLR REF V=max(V(THR,CTRL),0.7-V(RESET,REF))
S1 VS Q SET REF LATCH
S2 Q REF CLR REF LATCH
C1 Q REF 1n
R4 Q REF 1G
B3 DRIVE REF V=0.5*V(VS,REF)*(1+tanh(10*(V(Q,REF)-0.5*V(VS,REF))))
R5 DRIVE OUT 15
S3 DIS REF VS DRIVE DRAIN
.model LATCH SW(Ron=10 Roff=1T VT=0 VH=0.001)
.model DRAIN SW(Ron=10 Roff=1T VT=1 VH=0.1)
.ends";
            return Ok(Some(crate::library::authoring::model(
                text,
                &(1..=8).map(|n| n.to_string()).collect::<Vec<_>>(),
            )?));
        }
        "relay" => ("Relay NO", "1234"),
        "transformer" => ("Transformer", "1243"),
        "opto" => ("Optocoupler", "1243"),
        "optotriac" => ("Optotriac approximation", "1256"),
        "reg" => ("Linear regulator", "132"),
        "opamp" => ("Op amp", "3264"),
        "nmos" => ("NMOS", "312"),
        "pmos" => ("PMOS", "312"),
        "nmos-power" => ("NMOS", "213"),
        "pmos-power" => ("PMOS", "213"),
        "buffer" => ("Buffer", "2453"),
        "not" => ("Inverter", "2453"),
        "and" => ("AND", "12453"),
        "nand" => ("NAND", "12453"),
        "or" => ("OR", "12453"),
        "nor" => ("NOR", "12453"),
        "xor" => ("XOR", "12453"),
        "xnor" => ("XNOR", "12453"),
        "npn" | "npne" | "pnp" | "pnpe" => {
            let kind = f.glyph.to_uppercase();
            let order = if f.key.ends_with('e') {
                ["3", "2", "1"]
            } else {
                ["3", "1", "2"]
            };
            return Ok(Some(crate::library::authoring::model(
                &format!(
                    "* Illustrative generic transistor\n.model CF{kind} {kind}(BF=100 IS=1e-14)\n"
                ),
                &order.map(str::to_owned),
            )?));
        }
        _ => return Ok(None),
    };
    let t = LIBRARY
        .iter()
        .find(|t| t.name == name)
        .context("Missing simulation template")?;
    let mut values: Vec<_> = t.defaults.iter().map(|p| p.1).collect();
    if f.key == "reg" {
        values[0] = 5.;
        values[1] = 2.;
    }
    let mut asset = t.asset(&values)?;
    let def = spice::definition(&asset)?;
    let pins: Vec<_> = order.chars().map(|c| c.to_string()).collect();
    ensure!(
        def.valid_mapping(&pins),
        "Invalid simulation map for {name}"
    );
    asset.pin_hints = def.terminals.into_iter().zip(pins).collect();
    Ok(Some(asset))
}
impl Spec {
    pub fn match_resistor(
        &mut self,
        r: &eda_model::schematic::FixedResistor,
        supplier: &str,
        sku: &str,
    ) -> Result<()> {
        use eda_model::schematic::ResistorMount;
        ensure!(
            self.family == "r"
                && crate::sourcing::resistance(&self.value) == Some(r.resistance_milliohms),
            "Resistance differs"
        );
        ensure!(
            match r.mount {
                ResistorMount::Surface => r
                    .package
                    .split(|c: char| !c.is_ascii_digit())
                    .any(|p| p == self.package),
                ResistorMount::Axial => self.package.starts_with("Axial"),
            },
            "Package differs"
        );
        let req = &mut self.ratings;
        ensure!(
            req.tolerance_ppm == 0 || r.tolerance_ppm > 0 && r.tolerance_ppm <= req.tolerance_ppm,
            "Tolerance requirement not met"
        );
        ensure!(
            r.power_milliwatts >= req.power_mw,
            "Power requirement not met"
        );
        req.reviewed = false;
        req.manufacturer = r.manufacturer.clone();
        req.mpn = r.mpn.clone();
        req.supplier = supplier.into();
        req.order_code = sku.into();
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn searches() {
        for (q, key, v) in [
            ("555", "555", "NE555"),
            ("4k7", "r", "4k7"),
            ("20k", "r", "20k"),
            ("47nf", "c", "47nF"),
            ("10uH", "l", "10uH"),
        ] {
            let s = &search(q)[0];
            assert_eq!((&*s.family, &*s.value), (key, v));
            s.validate().unwrap();
        }
        assert!(search("20k tht")[0].package.starts_with("Axial"));
        assert!(search("20k 0805 tht").is_empty());
    }
    #[test]
    fn all_land_patterns_are_stable_and_complete() {
        let mut keys = std::collections::HashSet::new();
        let mut count = 0;
        for f in ALL {
            assert!(keys.insert(f.key));
            f.draft()
                .validate()
                .unwrap_or_else(|e| panic!("{} {e}", f.key));
            for pkg in f.packages.split_whitespace() {
                let part = f
                    .part(pkg)
                    .unwrap_or_else(|e| panic!("{} {pkg} {e}", f.key));
                assert_eq!(part.symbol, f.part(pkg).unwrap().symbol);
                assert_eq!(part.symbol.pins.len(), pattern(pkg).unwrap().pads.len());
                assert!(!part.symbol.artwork.is_empty());
                assert!(part.symbol.pins.iter().all(|p| {
                    part.symbol
                        .artwork
                        .iter()
                        .any(|s| s.vertices.first() == Some(&p.position))
                }));
                let copy = f
                    .custom_copy(pkg, false)
                    .unwrap_or_else(|err| panic!("{} {pkg} {err}", f.key));
                assert_ne!(copy.symbol.id, part.symbol.id);
                assert_ne!(copy.footprint.id, pattern(pkg).unwrap().id);
                count += 1;
            }
        }
        eprintln!("{} families, {count} combinations", keys.len());
    }
}
