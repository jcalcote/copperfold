use eda_model::{Manifest, Severity};
use serde::{Deserialize, Serialize};

pub const ERC_RULES: &[(&str, &str)] = &[
    ("ERC_NO_CONNECT_WIRED", "Connected no-connect pins"),
    ("ERC_UNUSED_SUBPART", "Unused sub-part in component"),
    ("ERC_SHEET_INTERFACE", "Unmatched sheet entries and ports"),
    ("ERC_DUPLICATE_DESIGNATOR", "Duplicate designators"),
    ("ERC_FLOATING_NET_LABEL", "Floating net labels"),
    ("ERC_MISSING_FOOTPRINT", "Missing footprints"),
    ("ERC_MULTIPLE_NET_NAMES", "Nets with multiple names"),
    ("ERC_OUTPUT_CONFLICT", "Conflicting outputs"),
    ("ERC_REQUIRED_PIN_UNCONNECTED", "Unconnected required pins"),
    ("ERC_UNMAPPED_PIN", "Unmapped pins"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportMode {
    NoReport,
    Warning,
    Error,
    Fatal,
}
impl ReportMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::NoReport => "No Report",
            Self::Warning => "Warning",
            Self::Error => "Error",
            Self::Fatal => "Fatal Error",
        }
    }
    pub(crate) fn severity(self) -> Option<Severity> {
        match self {
            Self::NoReport => None,
            Self::Warning => Some(Severity::Warning),
            Self::Error => Some(Severity::Error),
            Self::Fatal => Some(Severity::Fatal),
        }
    }
}
pub fn mode(manifest: &Manifest, rule: &str) -> ReportMode {
    manifest
        .extensions
        .get("extension.erc")
        .and_then(|s| s.get(rule))
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(if rule == "ERC_UNUSED_SUBPART" {
            ReportMode::NoReport
        } else {
            ReportMode::Error
        })
}
pub(crate) fn set(
    manifest: &mut Manifest,
    rule: &str,
    mode: ReportMode,
) -> Result<(), crate::EngineError> {
    if !ERC_RULES.iter().any(|(key, _)| *key == rule) {
        return Err(crate::EngineError::UnknownId);
    }
    let section = manifest
        .extensions
        .entry("extension.erc".into())
        .or_default();
    match mode {
        value
            if value
                == if rule == "ERC_UNUSED_SUBPART" {
                    ReportMode::NoReport
                } else {
                    ReportMode::Error
                } =>
        {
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
