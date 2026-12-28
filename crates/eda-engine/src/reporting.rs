use eda_model::{Manifest, Severity};
use serde::{Deserialize, Serialize};

pub const MATRIX_FINDING: &str = "ERC_PIN_CONFLICT";
/// Fixed Validate Project diagnostics, independent of reporting preferences.
// Instrument structural diagnostics separately from user-configurable rules.
#[cfg(feature = "rule-audit")]
pub(crate) const PIN_CHECK: &str = "ERC_PIN_CONNECTIONS";
#[cfg(feature = "rule-audit")]
pub(crate) const BOARD_CHECKS: &[&str] = &["DRC_PAD_CONNECTIONS", "DRC_TEARDROP_HOST"];
#[cfg(feature = "rule-audit")]
pub(crate) const DIRECTIVE_CHECK: &str = "ERC_DIRECTIVE";
pub const VALIDATION_RULES: &[&str] = &["ERC_COMPILE_MASK", "ERC_MASK_SCOPE"];
pub const ERC_RULES: &[(&str, &str)] = &[
    ("ERC_SHEET_REFERENCE", "Missing or recursive child sheet"),
    (
        "ERC_PACKAGE_CONFLICT",
        "Duplicated or inconsistent multipart units",
    ),
    (
        "ERC_BUS_SCALAR",
        "Scalar terminal connected directly to a bus",
    ),
    ("ERC_PAIR_MEMBER", "Invalid or reused differential member"),
    ("ERC_HIDDEN_NET", "Conflicting hidden supply assignments"),
    (
        "ERC_PIN_VISIBILITY",
        "Inconsistent visibility across package units",
    ),
    (
        "ERC_MULTIPLE_ROOTS",
        "Multiple roots in a hierarchical project",
    ),
    ("ERC_SHEET_NAME", "Blank or duplicate source sheet names"),
    (
        "ERC_DUPLICATE_NET",
        "Separate compiled nets with identical names",
    ),
    (
        "ERC_POWER_PORT_SCOPE",
        "Power rails connected to sheet interfaces",
    ),
    ("ERC_OUTSIDE_SHEET", "Objects outside the drawing page"),
    ("ERC_OFF_GRID", "Off-grid drawing anchors"),
    ("ERC_BUS", "Bus ranges, entries and member labels"),
    ("ERC_BUS_ORDER", "Mismatched bus label ordering"),
    ("ERC_FLOATING_WIRE", "Wires without a pin or terminal"),
    ("ERC_SINGLE_PIN_NET", "Wired nets with only one pin"),
    ("ERC_FLOATING_INPUT", "Floating input pins"),
    ("ERC_UNDRIVEN_NET", "Nets without a driving source"),
    ("ERC_GENERIC_COMPONENT", "Unreviewed generic components"),
    ("ERC_UNANNOTATED", "Components requiring annotation"),
    ("ERC_DUPLICATE_TERMINAL", "Duplicate ports or sheet entries"),
    ("ERC_NO_CONNECT_WIRED", "Connected no-connect pins"),
    ("ERC_UNUSED_SUBPART", "Unused sub-part in component"),
    ("ERC_SHEET_INTERFACE", "Unmatched sheet entries and ports"),
    ("ERC_DUPLICATE_DESIGNATOR", "Duplicate designators"),
    ("ERC_FLOATING_NET_LABEL", "Floating net labels"),
    ("ERC_VIRTUAL_COMPONENT", "Virtual simulation components"),
    ("ERC_MISSING_FOOTPRINT", "Missing footprints"),
    ("ERC_MULTIPLE_NET_NAMES", "Nets with multiple names"),
    ("ERC_OUTPUT_CONFLICT", "Conflicting outputs"),
    ("ERC_REQUIRED_PIN_UNCONNECTED", "Unconnected required pins"),
    ("ERC_UNMAPPED_PIN", "Unmapped pins"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportMode {
    Inherit,
    NoReport,
    Warning,
    Error,
    Fatal,
}
impl ReportMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Inherit => "Inherit",
            Self::NoReport => "No Report",
            Self::Warning => "Warning",
            Self::Error => "Error",
            Self::Fatal => "Fatal Error",
        }
    }
    pub(crate) fn severity(self) -> Option<Severity> {
        match self {
            Self::Inherit | Self::NoReport => None,
            Self::Warning => Some(Severity::Warning),
            Self::Error => Some(Severity::Error),
            Self::Fatal => Some(Severity::Fatal),
        }
    }
}
fn default_mode(rule: &str) -> ReportMode {
    match rule {
        "ERC_OFF_GRID" | "ERC_POWER_PORT_SCOPE" | "ERC_UNUSED_SUBPART" | "ERC_UNDRIVEN_NET" => {
            ReportMode::NoReport
        }
        "ERC_OUTSIDE_SHEET" | "ERC_PIN_VISIBILITY" | "ERC_BUS_ORDER" | "ERC_FLOATING_INPUT"
        | "ERC_SINGLE_PIN_NET" | "ERC_FLOATING_WIRE" => ReportMode::Warning,
        _ => ReportMode::Error,
    }
}
pub fn mode(manifest: &Manifest, rule: &str) -> ReportMode {
    manifest
        .extensions
        .get("extension.erc")
        .and_then(|s| s.get(rule))
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_else(|| default_mode(rule))
}
pub fn set(
    manifest: &mut Manifest,
    rule: &str,
    mode: ReportMode,
) -> Result<(), crate::EngineError> {
    let pair = PIN_TYPES.iter().any(|a| unconnected_key(*a) == rule)
        || rule.starts_with("pair_")
            && PIN_TYPES
                .iter()
                .enumerate()
                .any(|(i, &a)| PIN_TYPES[i..].iter().any(|&b| pair_key(a, b) == rule));
    if !pair && !ERC_RULES.iter().any(|(key, _)| *key == rule) {
        return Err(crate::EngineError::UnknownId);
    }
    let section = manifest
        .extensions
        .entry("extension.erc".into())
        .or_default();
    match mode {
        value if value == ReportMode::Inherit || (!pair && value == default_mode(rule)) => {
            section.remove(rule);
        }
        other => {
            section.insert(
                rule.into(),
                serde_json::to_string(&other).expect("report mode serializes"),
            );
        }
    }
    if section.is_empty() {
        manifest.extensions.remove("extension.erc");
    }
    Ok(())
}

/// Raw diagnostic identifiers for audit and reporting. Several diagnostics
/// may share a Rules to Check control.
pub const DRC_RULES: &[&str] = &[
    "DRC_UNCONNECTED_PIN",
    "DRC_PROCESS_OPENING",
    "DRC_MASK_BRIDGE",
    "DRC_PASTE_BRIDGE",
    "DRC_THERMAL_SPOKES",
    "DRC_HATCH_CONNECTION",
    "DRC_HATCH_RELIEF",
    "DRC_DAISY_STUB",
    "DRC_ACUTE_ANGLE",
    "DRC_SMD_TO_PLANE",
    "DRC_HIGH_SPEED",
    "DRC_ROUTING_PLAN",
    "DRC_DIFFERENTIAL_PAIR",
    "DRC_PLACEMENT",
    "DRC_CLEARANCE",
    "DRC_POLYGON_CLEARANCE",
    "DRC_BOARD_KEEPOUT",
    "DRC_FOOTPRINT_KEEPOUT",
    "DRC_TRACK_WIDTH",
    "DRC_TRACK_WIDTH_MAX",
    "DRC_ROUTING_VIA_STYLE",
    "DRC_VIA_LAMINATION",
    "DRC_FABRICATION_SPAN",
    "DRC_DRILL_COPPER",
    "DRC_BOARD_EDGE",
    "DRC_OUTSIDE_BOARD",
    "DRC_UNROUTED",
    "DRC_INCOMPLETE_CONNECTION",
    "DRC_NET_ANTENNAE",
    "DRC_ANNULAR_RING",
    "DRC_MIN_HOLE_SIZE",
    "DRC_MAX_HOLE_SIZE",
    "DRC_HOLE_CLEARANCE",
    "DRC_SILK_MASK",
    "DRC_SILK_CLEARANCE",
    "DRC_SILK_TEXT_WIDTH",
    "DRC_MASK_SLIVER",
    "DRC_TESTPOINT_ACCESS",
    "DRC_TESTPOINT_USAGE",
];

/// Preserve raw finding identities in reports and waivers. The optional
/// contact test follows the same batch selection as disconnected copper.
pub fn drc_control(id: &str) -> &str {
    match id {
        "DRC_INCOMPLETE_CONNECTION" => "DRC_UNROUTED",
        _ => id,
    }
}

/// Optional numeric checks need an applied PCB constraint, even when selected in the dialog.
pub fn has_limit(s: &eda_model::RuleSettings, rule: &str) -> bool {
    match rule {
        "DRC_DAISY_STUB"
        | "DRC_PROCESS_OPENING"
        | "DRC_PASTE_BRIDGE"
        | "DRC_THERMAL_SPOKES"
        | "DRC_UNCONNECTED_PIN"
        | "DRC_ACUTE_ANGLE"
        | "DRC_SMD_TO_PLANE" => false,
        "DRC_ROUTING_VIA_STYLE" => [s.via_diameter, s.via_drill]
            .iter()
            .any(|v| v[0].is_some() || v[2].is_some()),
        "DRC_ANNULAR_RING" => s.annular_ring.is_some(),
        "DRC_TRACK_WIDTH_MAX" => s.maximum_track_width.is_some(),
        "DRC_HOLE_CLEARANCE" => s.hole_clearance.is_some(),
        "DRC_MIN_HOLE_SIZE" => s.minimum_hole.is_some(),
        "DRC_MAX_HOLE_SIZE" => s.maximum_hole.is_some(),
        "DRC_SILK_MASK" => s.silk_mask_clearance.is_some(),
        "DRC_SILK_CLEARANCE" => s.silk_clearance.is_some(),
        "DRC_SILK_TEXT_WIDTH" => s.silk_text_width.is_some(),
        "DRC_MASK_SLIVER" => s.mask_sliver.is_some(),
        _ => true,
    }
}

use eda_model::ElectricalType as PinType;
pub const PIN_TYPES: &[PinType] = &[
    PinType::Bidirectional,
    PinType::Input,
    PinType::Output,
    PinType::Passive,
    PinType::PowerInput,
    PinType::PowerOutput,
    PinType::OpenCollector,
    PinType::OpenEmitter,
    PinType::TriState,
    PinType::Free,
    PinType::Unspecified,
];
pub fn unconnected_key(a: PinType) -> String {
    format!("pair_{a:?}_Unconnected")
}
pub fn unconnected(m: &Manifest, a: PinType) -> (ReportMode, bool) {
    m.extensions
        .get("extension.erc")
        .and_then(|s| s.get(&unconnected_key(a)))
        .and_then(|raw| serde_json::from_str(raw).ok())
        .map_or((ReportMode::NoReport, false), |mode| (mode, true))
}
pub fn pair_key(a: PinType, b: PinType) -> String {
    let mut names = [format!("{a:?}"), format!("{b:?}")];
    names.sort();
    format!("pair_{}_{}", names[0], names[1])
}
pub fn pair_mode(m: &Manifest, a: PinType, b: PinType) -> (ReportMode, bool) {
    if let Some(mode) = m
        .extensions
        .get("extension.erc")
        .and_then(|s| s.get(&pair_key(a, b)))
        .and_then(|raw| serde_json::from_str(raw).ok())
    {
        return (mode, true);
    }
    let strong = |t| matches!(t, PinType::Output | PinType::PowerOutput);
    (
        if strong(a) && strong(b) {
            mode(m, "ERC_OUTPUT_CONFLICT")
        } else {
            ReportMode::NoReport
        },
        false,
    )
}

const WAIVERS: &str = "extension.drc_waivers";

/// Stable across reopen, conservative on changed geometry, measurements or rule attribution.
pub fn finding_key(f: &eda_model::Finding) -> String {
    use sha2::{Digest, Sha256};
    let mut f = f.clone();
    // Preserve saved waiver keys. Existing probe explanations already include
    // stage and face. The new structured discriminator is redundant for hashing.
    f.probe_rule = None;
    // Priority numbers and labels are display data. The structured Width
    // owner includes the actual row and measured shape, independent of rank.
    if f.width_owner.is_some() {
        f.explanation.clear();
    }
    f.object_ids.sort_unstable();
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&f).expect("serializable finding"))
    )
}
pub fn waivers(m: &Manifest) -> std::collections::BTreeMap<String, String> {
    m.extensions
        .get(WAIVERS)
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), serde_json::from_str::<String>(v).ok()?)))
        .collect()
}

const METADATA: &str = "extension.drc_waiver_metadata";
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaiverMetadata {
    pub created_unix_ns: u64,
    pub author: String,
}

fn single_line(value: &str) -> bool {
    value.trim().len() <= 512
        && !value
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

pub fn valid_waiver(reason: &str, author: &str) -> bool {
    !reason.trim().is_empty() && single_line(reason) && single_line(author)
}

// Values in native manifest extensions must themselves be quoted strings or integers.
// Bind metadata to the reason as well as the key so older clients editing a reason
// do not accidentally attribute it to someone else.
pub fn waiver_metadata(m: &Manifest) -> std::collections::BTreeMap<String, WaiverMetadata> {
    let saved = waivers(m);
    m.extensions
        .get(METADATA)
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| {
            let data = serde_json::from_str::<String>(v).ok()?;
            let (reason, meta): (String, WaiverMetadata) = serde_json::from_str(&data).ok()?;
            (saved.get(k) == Some(&reason) && valid_waiver(&reason, &meta.author))
                .then(|| (k.clone(), meta))
        })
        .collect()
}

/// Snapshot before scoping or truncation. A duplicate outside the visible set
/// must still prevent the other occurrence from being waived.
#[derive(Clone, Default)]
pub struct WaiverReview {
    pub applied: std::collections::BTreeMap<String, String>,
    pub ambiguous: std::collections::BTreeSet<String>,
}
impl WaiverReview {
    pub fn new(m: &Manifest, raw: &[eda_model::Finding]) -> Self {
        let mut seen = std::collections::HashSet::new();
        let mut ambiguous = std::collections::BTreeSet::new();
        for f in raw {
            let k = finding_key(f);
            if !seen.insert(k.clone()) {
                ambiguous.insert(k);
            }
        }
        let mut applied = waivers(m);
        applied.retain(|k, v| seen.contains(k) && !ambiguous.contains(k) && valid_waiver(v, ""));
        Self { applied, ambiguous }
    }
}
pub(crate) fn set_waiver(
    s: &mut eda_model::ProjectState,
    key: String,
    reason: String,
    enabled: bool,
    author: String,
) -> Result<(), crate::EngineError> {
    use crate::EngineError;
    if enabled {
        if !valid_waiver(&reason, &author) {
            return Err(EngineError::SlideBlocked(
                "Give a reason and optional author, each one line up to 512 bytes",
            ));
        }
        let raw = crate::checks::drc(s);
        let count = raw.iter().filter(|f| finding_key(f) == key).count();
        if count != 1
            && (count > 0
                || crate::checks::batch::finish(s, raw, &s.pcb.board.routing.checker, None)
                    .findings
                    .iter()
                    .filter(|f| finding_key(f) == key)
                    .count()
                    != 1)
        {
            return Err(EngineError::SlideBlocked(
                "Select a unique current violation. Run DRC again.",
            ));
        }
        let reason = reason.trim();
        let meta = WaiverMetadata {
            created_unix_ns: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .and_then(|d| d.as_nanos().try_into().ok())
                .ok_or(EngineError::SlideBlocked("Invalid system time"))?,
            author: author.trim().to_owned(),
        };
        let data = serde_json::to_string(&(reason, meta)).expect("serializable metadata");
        for (section, value) in [(WAIVERS, reason), (METADATA, &data)] {
            s.manifest
                .extensions
                .entry(section.into())
                .or_default()
                .insert(
                    key.clone(),
                    serde_json::to_string(value).expect("serializable string"),
                );
        }
    } else {
        if !reason.is_empty() || !author.is_empty() || !waivers(&s.manifest).contains_key(&key) {
            return Err(EngineError::SlideBlocked(
                "Revoke a saved waiver with an empty reason and author",
            ));
        }
        for name in [WAIVERS, METADATA] {
            if let Some(section) = s.manifest.extensions.get_mut(name) {
                section.remove(&key);
                if section.is_empty() {
                    s.manifest.extensions.remove(name);
                }
            }
        }
    }
    Ok(())
}

pub fn unavailable(
    s: &eda_model::ProjectState,
    base: &eda_model::RuleSettings,
    id: &str,
) -> Option<&'static str> {
    let b = &s.pcb.board;
    if id == "DRC_INCOMPLETE_CONNECTION" && !b.routing.planning.check_incomplete {
        return Some("Check for incomplete connections is off");
    }
    if id == "DRC_TRACK_WIDTH_MAX"
        && s.pcb.applied_constraints.iter().any(|c| {
            (c.scope_kind == "net" && c.rule_id == id)
                || crate::requirements::group(c).is_some_and(|g| {
                    g.width[2].is_some() || g.layers.iter().any(|(_, w)| w[2].is_some())
                })
        })
    {
        return None;
    }
    if !has_limit(base, id) && !b.routing.has_limit(id) {
        return Some("no limit set");
    }
    match id {
        "DRC_SMD_TO_PLANE" if !b.stack.iter().any(|l| l.plane.is_some()) => {
            Some("no assigned stack plane")
        }
        "DRC_HIGH_SPEED" if b.timing.paths.is_empty() => Some("no timing paths"),
        "DRC_FABRICATION_SPAN"
            if b.routing
                .profile()
                .is_some_and(|p| p.build == eda_model::routing::Build::Review) =>
        {
            Some("advisory build profile")
        }
        "DRC_DIFFERENTIAL_PAIR" if b.signals.pairs.is_empty() => Some("no pairs"),
        "DRC_FABRICATION_SPAN" if b.routing.profile().is_none() => Some("no fabrication profile"),
        _ => None,
    }
}
