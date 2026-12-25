//! Offline family templates. Only the generated definitions and instance
//! requirements are persisted. Search and preview never touch project state.
mod arrays;
pub mod batch;
pub mod evidence;
mod guides;
pub use eda_model::schematic::PackageGuide;
pub use guides::{follow_pitch, guide_examples, guide_name, guides};
mod artwork;
pub use arrays::{MAX_ARRAYS, MAX_PADS, array_mark_warning, array_pattern};
pub use eda_model::schematic::{ArrayMount, ArrayOrder, PadArray};
pub use eda_model::schematic::{PackageBody, PackageMark};
mod catalog;
mod packages;
pub mod physical;
mod symbols;
use crate::{
    commands::{ApplyEffects, Command, Coordinate, EngineError, apply},
    library::LibraryPart,
};
use anyhow::{Context, Result, ensure};
pub use catalog::*;
pub use eda_model::schematic::SymbolMode;
use eda_model::{Id, Point, ProjectState, Symbol, schematic::GenericRatings};
pub use packages::{array_preset, pattern};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
pub use symbols::{display_symbol, has_modes, supports_modes};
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical: Option<Box<eda_model::physical::Recipe>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arrays: Vec<PadArray>,
    pub value: String,
    #[serde(default)]
    pub ratings: GenericRatings,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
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
    /// All families with alternate representations use a fixed pin set.
    pub fn mode_available(&self, state: &ProjectState) -> bool {
        self.mode_available_for(state, None)
    }

    pub fn mode_available_for(&self, state: &ProjectState, editing: Option<Id>) -> bool {
        if !has_modes(self) {
            return false;
        }
        let symbol_id = if self.separate_terminals(state, editing) {
            id("symbol", &symbols::current_key(self), 0)
        } else {
            id("symbol", self.key, 0)
        };

        state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == symbol_id)
            .is_none_or(supports_modes)
    }

    fn separate_terminals(&self, state: &ProjectState, editing: Option<Id>) -> bool {
        if !matches!(self.key, "triac" | "opto" | "tri") {
            return false;
        }
        let current = id("symbol", &symbols::current_key(self), 0);
        if let Some(component_id) = editing {
            state
                .schematic
                .components
                .iter()
                .any(|c| c.id == component_id && c.symbol_id == current)
        } else {
            state
                .symbols
                .symbols
                .iter()
                .any(|s| s.id == current || symbols::prior_stock(s, self))
        }
    }

    pub fn draft(&self) -> Spec {
        Spec {
            family: self.key.into(),
            mode: SymbolMode::Inherit,
            physical: None,
            arrays: vec![],
            package: self.packages.split_whitespace().next().unwrap().into(),
            value: self.default.into(),
            ratings: Default::default(),
        }
    }
    pub fn custom_copy(&self, package: &str, iec: bool) -> Result<LibraryPart> {
        self.custom_part(self.part(package)?, pattern(package)?, iec)
    }
    fn custom_part(
        &self,
        mut part: LibraryPart,
        fp: eda_model::Footprint,
        iec: bool,
    ) -> Result<LibraryPart> {
        ensure!(
            family_of(&part.symbol).is_some_and(|f| f.key == self.key),
            "Missing or incompatible generic symbol origin"
        );
        if let std::borrow::Cow::Owned(s) = display_symbol(&part.symbol, iec) {
            part.symbol = s;
        }
        part.footprint = fp;
        part.footprint.details.pad_arrays.clear();
        if let Some(p) = part.footprint.details.physical.take() {
            if p.recipe.body.is_some() && part.footprint.details.step.is_none() {
                part.footprint.details.step = Some(eda_model::schematic::StepModel {
                    bindings: vec![],
                    assets: vec![],
                    missing: false,
                    additional_placements: vec![],
                    name: "generated.step".into(),
                    placement: String::new(),
                    contents: crate::mechanical::package_model(&p)?
                        .package_step(&part.footprint.name)?,
                });
            }
            part.symbol
                .import
                .as_mut()
                .context("Missing symbol origin")?
                .bodies = vec![p.envelope];
        }
        part.alternates.clear();
        let origin = part
            .symbol
            .import
            .as_mut()
            .context("Missing symbol origin")?;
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
        let mut fps = self
            .packages
            .split_whitespace()
            .filter(|p| self.pins != "*" || *p == package)
            .map(pattern);
        self.build(fps.next().unwrap()?, fps.collect::<Result<_>>()?)
    }
    fn build(
        &self,
        fp: eda_model::Footprint,
        alternates: Vec<eda_model::Footprint>,
    ) -> Result<LibraryPart> {
        let mut part = crate::library::authoring::blank();
        let dynamic = self.pins == "*";
        part.footprint = fp;
        part.alternates = alternates;
        let n = part.footprint.pads.len();
        let mut key = if dynamic {
            format!("{}:{n}", self.key)
        } else {
            self.key.to_string()
        };
        let custom_numbers = dynamic
            && part
                .footprint
                .pads
                .iter()
                .enumerate()
                .any(|(i, p)| p.number != (i + 1).to_string());
        if custom_numbers {
            let labels = part
                .footprint
                .pads
                .iter()
                .map(|p| p.number.as_str())
                .collect::<Vec<_>>()
                .join(",");
            key.push_str(&format!(":{:x}", Sha256::digest(labels)));
        }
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
        if custom_numbers {
            for (pin, pad) in s.pins.iter_mut().zip(&part.footprint.pads) {
                pin.number.clone_from(&pad.number);
                pin.name.clone_from(&pad.number);
            }
        }
        part.validate()?;
        Ok(part)
    }
}
fn reuse_step(fp: &mut eda_model::Footprint, saved: &eda_model::Footprint) {
    // A shared STEP override is independent of generated land geometry.
    fp.details.step.clone_from(&saved.details.step);
    fp.details.jumpers.clone_from(&saved.details.jumpers);
    fp.details
        .jumper_pad_groups
        .clone_from(&saved.details.jumper_pad_groups);
    fp.details.duplicate_pad_numbers_are_jumpers = saved.details.duplicate_pad_numbers_are_jumpers;
    fp.details
        .step_before_override
        .clone_from(&saved.details.step_before_override);
}

fn matches_origin(saved: &Symbol, stock: &Symbol) -> bool {
    matches!((&saved.import,&stock.import),(Some(o),Some(expected)) if o.provider == PROVIDER && o.device_key==expected.device_key)
}

impl Spec {
    pub fn from_component(state: &ProjectState, c: &eda_model::Component) -> Option<Self> {
        let symbol = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id)?;
        let f = family_of(symbol)?;
        let footprint = c
            .footprint_id
            .unwrap_or(symbol.import.as_ref()?.footprint_id);
        let mut spec = Self::for_footprint(state, f, footprint)?;
        spec.value = c.value.clone();
        spec.mode = c.part_options.symbol_mode;
        spec.ratings = c.part_options.generic.clone()?;
        // Old development patterns are retained on disk. Editing to the
        // corrected top view requires a fresh review and supplier selection.
        let unchanged = if spec.physical.is_some() {
            // A stored recipe can outlive its original generator. Keep the
            // saved definition intact, but never attest to a different preview.
            spec.footprint().is_ok_and(|mut generated| {
                state
                    .footprints
                    .footprints
                    .iter()
                    .find(|fp| fp.id == footprint)
                    .is_some_and(|saved| {
                        reuse_step(&mut generated, saved);
                        generated == *saved
                    })
            })
        } else if spec.arrays.is_empty() {
            packages::pattern_id(&spec.package) == footprint
        } else {
            spec.footprint().is_ok_and(|fp| fp.id == footprint)
        };
        if !unchanged {
            spec.ratings.invalidate();
        }
        Some(spec)
    }
    pub fn for_footprint(state: &ProjectState, f: &Family, footprint: Id) -> Option<Self> {
        let mut spec = f.draft();
        let fp = state
            .footprints
            .footprints
            .iter()
            .find(|fp| fp.id == footprint)?;
        if let Some(p) = &fp.details.physical {
            spec.physical = Some(Box::new(p.recipe.clone()));
        } else if fp.details.pad_arrays.is_empty() {
            spec.package = f
                .packages
                .split_whitespace()
                .find(|p| packages::pattern_id(p) == footprint || id("fp", p, 0) == footprint)?
                .into();
        } else {
            spec.arrays = fp.details.pad_arrays.clone();
        }
        Some(spec)
    }
    pub fn part(&self) -> Result<LibraryPart> {
        let f = family(&self.family).context("Unknown family")?;
        if self.physical.is_some() {
            return f.build(self.footprint()?, vec![]);
        }
        if self.arrays.is_empty() {
            return f.part(&self.package);
        }
        let fp = array_pattern(&self.arrays)?;
        if let Some(guide) = self.arrays[0].guide {
            ensure!(
                guides::eligible(f, guide),
                "{} is unavailable for {}. Edit as arrays or select another pattern.",
                guide_name(guide),
                f.name
            );
        }
        if f.pins != "*" {
            let count = f.pins.split_whitespace().count();
            ensure!(
                fp.pads.len() == count
                    && (1..=count).all(|i| fp.pads.iter().any(|p| p.number == i.to_string())),
                "This family needs pads numbered 1 through {count}"
            );
        }
        let part = f.build(fp, vec![])?;
        self.check_mark(&part)?;
        Ok(part)
    }
    fn check_mark(&self, part: &LibraryPart) -> Result<()> {
        if let Some(body) = self.arrays.first().and_then(|a| a.body.as_ref())
            && matches!(body.mark, PackageMark::Positive | PackageMark::Negative)
            && let Some(first) = part.footprint.pads.first()
            && let Some(pin) = part.symbol.pins.iter().find(|p| p.number == first.number)
        {
            ensure!(
                !matches!(
                    (body.mark, pin.name.as_str()),
                    (PackageMark::Positive, "-") | (PackageMark::Negative, "+")
                ),
                "Polarity mark conflicts with pad {} ({}). Change the mark or pad order.",
                pin.number,
                pin.name
            );
        }
        Ok(())
    }
    pub fn footprint(&self) -> Result<eda_model::Footprint> {
        if let Some(p) = &self.physical {
            ensure!(
                self.arrays.is_empty()
                    && family(&self.family).is_some_and(|f| f.accepts(&p.housing)),
                "Incompatible physical package, pin count or raw pad arrays"
            );
            return physical::generate(p);
        }
        if self.arrays.is_empty() {
            pattern(&self.package)
        } else {
            Ok(self.part()?.footprint)
        }
    }
    pub fn custom_copy(&self, iec: bool) -> Result<LibraryPart> {
        family(&self.family).context("Unknown family")?.custom_part(
            self.part()?,
            self.footprint()?,
            iec,
        )
    }
    // A fresh placement beside a former template needs its own symbol, pin
    // and stroke IDs. Configuring an occurrence keeps its original binding.
    fn stock_part(&self, state: &ProjectState, editing: Option<Id>) -> Result<LibraryPart> {
        let mut part = self.part()?;
        for fp in std::iter::once(&mut part.footprint).chain(&mut part.alternates) {
            if let Some(saved) = state.footprints.footprints.iter().find(|f| f.id == fp.id) {
                reuse_step(fp, saved);
            }
        }
        let f = family(&self.family).context("Unknown family")?;
        if f.separate_terminals(state, editing) {
            symbols::use_current_key(&mut part.symbol, f);
        }
        Ok(part)
    }

    /// Resolve the same numbered project definition for all interactive
    /// previews and copies. A matching ID alone does not establish provenance.
    pub fn project_part(&self, state: &ProjectState) -> Result<LibraryPart> {
        self.project_part_for(state, None)
    }
    pub fn project_part_for(
        &self,
        state: &ProjectState,
        editing: Option<Id>,
    ) -> Result<LibraryPart> {
        let mut part = self.stock_part(state, editing)?;
        if let Some(symbol) = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == part.symbol.id)
        {
            ensure!(
                matches_origin(symbol, &part.symbol),
                "Missing or incompatible project symbol origin"
            );
            part.symbol.clone_from(symbol);
            self.check_mark(&part)?;
        }
        Ok(part)
    }

    /// Freeze the project artwork (including local appearance edits) in an
    /// independently editable definition.
    pub fn project_copy(&self, state: &ProjectState, default_iec: bool) -> Result<LibraryPart> {
        self.project_copy_for(state, default_iec, None)
    }
    pub fn project_copy_for(
        &self,
        state: &ProjectState,
        default_iec: bool,
        editing: Option<Id>,
    ) -> Result<LibraryPart> {
        family(&self.family).context("Unknown family")?.custom_part(
            self.project_part_for(state, editing)?,
            {
                let mut fp = self.footprint()?;
                if let Some(saved) = state.footprints.footprints.iter().find(|f| f.id == fp.id) {
                    reuse_step(&mut fp, saved);
                }
                fp
            },
            self.mode.iec(default_iec),
        )
    }
    pub fn requirements_changed(&self, c: &eda_model::Component, footprint: Id) -> bool {
        let mut incoming = self.ratings.clone();
        incoming.invalidate();
        let mut previous = c.part_options.generic.clone().unwrap_or_default();
        previous.invalidate();
        previous != incoming || c.value != self.value || c.footprint_id != Some(footprint)
    }

    pub fn check_geometry(&self, state: &ProjectState) -> Result<()> {
        self.check_geometry_for(state, None)
    }
    pub fn check_geometry_for(&self, state: &ProjectState, editing: Option<Id>) -> Result<()> {
        let mut fp = self.footprint()?;
        if let Some(saved) = state.footprints.footprints.iter().find(|f| f.id == fp.id) {
            reuse_step(&mut fp, saved);
            ensure!(
                saved == &fp,
                "Stored footprint has local changes. Choose a new package revision to regenerate separately."
            );
        }
        let symbol = self.stock_part(state, editing)?.symbol;
        if let Some(saved) = state.symbols.symbols.iter().find(|s| s.id == symbol.id) {
            ensure!(
                matches_origin(saved, &symbol)
                    && (supports_modes(saved)
                        || symbols::same_geometry(saved, &symbol)
                        || family_of(saved).is_some_and(|f| symbols::prior_stock(saved, f))),
                "Stored symbol has local changes. Use a separate custom copy."
            );
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<&'static Family> {
        let f = family(&self.family).context("Unknown family")?;
        ensure!(
            f.packages.split_whitespace().any(|p| p == self.package),
            "Incompatible package"
        );
        if self.physical.is_some() || !self.arrays.is_empty() {
            self.part()?;
            evidence::check_rows(self)?;
        }
        ensure!(
            self.mode.is_default() || has_modes(f),
            "No alternate display mode for this symbol"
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
            let v = v
                .rsplit_once(' ')
                .filter(|(_, rating)| rating.ends_with('V'))
                .map_or(v, |(value, _)| value.trim());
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
            crate::simulation::passive(&self.value)?;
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
/// Plain fragments match anywhere. A wildcard pattern anchors both ends.
pub fn component_match(name: &str, pattern: &str) -> bool {
    let name = name.to_lowercase();
    let pattern = pattern.trim().to_lowercase();
    let Some((prefix, rest)) = pattern.split_once('*') else {
        return name.contains(&pattern);
    };
    let Some(mut remaining) = name.strip_prefix(prefix) else {
        return false;
    };
    let mut fragments = rest.split('*');
    let suffix = fragments.next_back().unwrap_or_default();
    for fragment in fragments {
        let Some((_, tail)) = remaining.split_once(fragment) else {
            return false;
        };
        remaining = tail;
    }
    remaining.ends_with(suffix)
}

#[test]
fn project_search_wildcards() {
    assert!(component_match("Quad NOR", "q*a* nor"));
    assert!(component_match("Quad NOR", "no"));
    assert!(!component_match("Quad NOR", "n*"));
    assert!(!component_match("abc", "ab*bc"));
    assert!(!search("Resis*").is_empty());
}

pub fn search(query: &str) -> Vec<Spec> {
    let q = query.trim().to_lowercase();
    let mut mount = None;
    let mut package = None;
    let mut terms = Vec::new();
    // Preserve multiplier case. A separated unit belongs to the number,
    // never an independent substring filter on the default part value.
    let package_named = |token: &str| {
        ALL.iter()
            .flat_map(|f| f.packages.split_whitespace())
            .find(|p| p.eq_ignore_ascii_case(token))
    };
    let mut words = query.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let mut token = word.to_owned();
        if word.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            while let Some(unit) = words.peek() {
                if unit.starts_with(|c: char| c.is_ascii_digit())
                    || (unit.eq_ignore_ascii_case("r") && package_named(&token).is_some())
                    || passive_query(&format!("{token}{unit}")).is_none()
                {
                    break;
                }
                token.push_str(unit);
                words.next();
            }
        }
        let token = token.as_str();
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
        } else if let Some(pkg) = package_named(token) {
            if package.replace(pkg).is_some_and(|v| v != pkg) {
                return vec![];
            }
        } else {
            terms.push((
                lower,
                passive_query(token),
                token.starts_with(|c: char| c.is_ascii_digit() || c == '.'),
            ))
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
            let mut inferred = false;
            for (term, passive, numeric) in &terms {
                if let Some((kind, value)) = passive
                    && matches!(f.key, "r" | "c" | "l")
                {
                    if inferred || *kind != f.key {
                        return None;
                    }
                    inferred = true;
                    spec.value = value.clone();
                } else if *numeric && !term.contains('*') {
                    // Numeric fragments must not turn 0Ω into a 600Ω bead,
                    // or 1uF into a 100uF electrolytic. Keep exact IC names.
                    if f.key != term && !f.default.eq_ignore_ascii_case(term) {
                        return None;
                    }
                } else if !(text.contains(term)
                    || (term.contains('*')
                        && [f.name, f.key, f.prefix, f.default, f.group, pkg]
                            .iter()
                            .any(|name| component_match(name, term)))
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
pub(crate) fn validate_value(symbol: &Symbol, value: &str) -> Result<(), EngineError> {
    if let Some(f) = family_of(symbol) {
        let mut spec = f.draft();
        spec.value = value.into();
        spec.validate()
            .map_err(|e| EngineError::LibraryImport(e.to_string()))?;
    }
    Ok(())
}

pub(crate) fn put(
    state: &mut ProjectState,
    spec: Spec,
    target: Target,
) -> Result<ApplyEffects, EngineError> {
    let err = |e: anyhow::Error| EngineError::LibraryImport(e.to_string());
    spec.validate().map_err(err)?;
    let editing = match &target {
        Target::Edit { component_id, .. } => Some(*component_id),
        Target::Place { .. } => None,
    };
    spec.check_geometry_for(state, editing).map_err(err)?;
    let part = spec.stock_part(state, editing).map_err(err)?;
    let symbol_id = part.symbol.id;
    let selected = spec.footprint().map_err(err)?;
    let fp = selected.id;
    if let Some(recipe) = &spec.physical
        && let Target::Edit { component_id, .. } = &target
        && !spec.ratings.reviewed
        && let Some(old) = state
            .schematic
            .components
            .iter()
            .find(|c| c.id == *component_id)
            .and_then(|c| Spec::from_component(state, c))
            .and_then(|s| s.physical)
        && let eda_model::physical::Housing::RadialCan(a) = &old.housing
        && let eda_model::physical::Housing::RadialCan(b) = &recipe.housing
        && a.positive_right != b.positive_right
    {
        return Err(EngineError::LibraryImport(
            "Review reversed polarity and pin mapping before applying".into(),
        ));
    }
    let mut extra = ApplyEffects::default();
    if let Some(symbol) = state.symbols.symbols.iter_mut().find(|s| s.id == symbol_id) {
        // Bind another immutable variant without replacing project artwork or
        // changing other instances of the same numbered symbol.
        if !symbol
            .pins
            .iter()
            .map(|p| &p.number)
            .eq(part.symbol.pins.iter().map(|p| &p.number))
        {
            return Err(EngineError::LibraryImport(
                "Project pin mapping differs".into(),
            ));
        }
        let origin = symbol
            .import
            .as_mut()
            .ok_or(EngineError::MissingLibraryObject)?;
        if origin.footprint_id != fp && !origin.alternate_footprint_ids.contains(&fp) {
            if let Some(old) = state.footprints.footprints.iter().find(|p| p.id == fp) {
                if old.pads != selected.pads
                    || old.details.pad_arrays != selected.details.pad_arrays
                {
                    return Err(EngineError::LibraryImport(
                        "Project footprint differs".into(),
                    ));
                }
            } else {
                extra.0.push(fp);
                extra.0.extend(selected.pads.iter().map(|p| p.id));
                extra.0.extend(selected.legend.iter().map(|l| l.id));
                extra.1.push(state.footprints.id);
                state.footprints.footprints.push(selected);
            }
            origin.alternate_footprint_ids.push(fp);
            extra.0.push(symbol_id);
            extra.1.push(state.symbols.id);
        }
    } else if matches!(target, Target::Place { .. }) {
        extra = apply(
            state,
            Command::ImportLibraryPart {
                part: Box::new(part),
            },
        )?;
    }
    let (component_id, command) = match target {
        Target::Place {
            sheet_id,
            designator,
            position,
            rotation,
            mirrored,
            cut_wire,
        } => (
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
        ),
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
                if !reselected_order
                    && has_order
                    && (!incoming.order_code.is_empty() || !incoming.mpn.is_empty())
                    && spec.requirements_changed(c, fp)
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
            self.arrays.is_empty() && self.physical.is_none(),
            "Verify custom land patterns manually"
        );
        ensure!(
            self.family == "r"
                && crate::sourcing::resistance(&self.value) == Some(r.resistance_milliohms),
            "Resistance differs"
        );
        ensure!(
            match r.mount {
                ResistorMount::Surface =>
                    crate::sourcing::chip_case(&r.package) == Some(self.package.as_str()),
                ResistorMount::Axial =>
                    self.package.starts_with("Axial") && r.package.eq_ignore_ascii_case("Axial"),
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
            ("7805", "reg", "7805"),
            ("1G08", "and", "1G08"),
            ("20 k 0603", "r", "20k"),
            ("2.2 k", "r", "2.2k"),
            ("1 uF", "c", "1uF"),
            ("1 M", "r", "1M"),
            ("1 m", "r", "1m"),
            ("1206 Ω", "r", "1206Ω"),
            ("4k7", "r", "4k7"),
            ("20k", "r", "20k"),
            ("47nf", "c", "47nF"),
            ("10uH", "l", "10uH"),
        ] {
            let s = &search(q)[0];
            assert_eq!((&*s.family, &*s.value), (key, v));
            s.validate().unwrap();
        }
        for query in ["10k 20k", "0 0603", "0Ω", "0 Ω", "1..5k", "0.0"] {
            assert!(search(query).is_empty(), "{query}");
        }
        assert!(search("1 uF").iter().all(|s| s.value == "1uF"));
        assert_eq!(search("1206Ω")[0].value, "1206Ω");
        assert_eq!(search("1206")[0].package, "1206");
        assert_eq!(search("1206 r")[0].package, "1206");
        assert!(search("20k tht")[0].package.starts_with("Axial"));
        assert!(search("20k 0805 tht").is_empty());
    }
    #[test]
    fn all_land_patterns_are_stable_and_complete() {
        let mut keys = std::collections::HashSet::new();
        let mut patterns = std::collections::HashSet::new();
        let mut count = 0;
        for f in ALL {
            assert!(keys.insert(f.key));
            f.draft()
                .validate()
                .unwrap_or_else(|e| panic!("{} {e}", f.key));
            for pkg in f.packages.split_whitespace() {
                patterns.insert(pkg);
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
                let fp = pattern(pkg).unwrap();
                for pin in &part.symbol.pins {
                    assert_eq!(
                        fp.pads
                            .iter()
                            .filter(|pad| pad.number == pin.number)
                            .count(),
                        1
                    );
                    assert!(copy.symbol.pins.iter().all(|p| p.id != pin.id));
                }
                for pad in &fp.pads {
                    assert!(pad.width > 0 && pad.height > 0 && pad.drill >= 0);
                    assert!(copy.footprint.pads.iter().all(|p| p.id != pad.id));
                }
                assert_ne!(copy.symbol.id, part.symbol.id);
                assert_ne!(copy.footprint.id, pattern(pkg).unwrap().id);
                count += 1;
            }
        }
        assert_eq!((keys.len(), patterns.len(), count), (98, 62, 216));
        let jumper = family("jumper").unwrap();
        assert_eq!(jumper.packages, "Row2 Radial5 Radial7.5");
        assert_eq!(jumper.draft().package, "Row2");
    }
}
