//! A linked report and the corresponding release check describe the same
//! saved design. Population selection never narrows electrical coverage.
use super::*;
use crate::reporting as rules;

pub(crate) struct Validation {
    pub findings: Vec<Finding>,
    pub coverage: Vec<String>,
    pub policy: Value,
    pub incomplete: bool,
}
impl Validation {
    pub fn status(&self) -> &'static str {
        if self.incomplete {
            "failed"
        } else {
            status(&self.findings)
        }
    }
}

pub(crate) fn validate(s: &ProjectState, g: G) -> Validation {
    let m = &s.manifest;
    if g == G::Erc {
        let mut modes = BTreeMap::new();
        for &(key, _) in rules::ERC_RULES {
            modes.insert(key.to_string(), rules::mode(m, key));
        }
        for (i, &a) in rules::PIN_TYPES.iter().enumerate() {
            modes.insert(rules::unconnected_key(a), rules::unconnected(m, a).0);
            for &b in &rules::PIN_TYPES[i..] {
                modes.insert(rules::pair_key(a, b), rules::pair_mode(m, a, b).0);
            }
        }
        return Validation {
            findings: checks::erc(s),
            coverage: vec![
                "Saved project ERC · No Report rules omitted · errors and fatal errors block"
                    .into(),
            ],
            policy: json!({"scope":"project","modes":modes}),
            incomplete: false,
        };
    }
    assert_eq!(g, G::Drc);
    let batch = checks::batch::run(s);
    let waivers = rules::WaiverReview::new(m, &batch.findings);
    let policy = batch.board_policy(s, &s.pcb.board.routing.checker, &waivers);
    let mut coverage = batch.notes;
    coverage.push(format!(
        "Saved board DRC · {} matched waivers · release retains all severities",
        waivers.applied.len()
    ));
    coverage.push(match policy.get("pcb_health").filter(|v| !v.is_null()) {
        Some(h) => format!(
            "PCB Health · shelved polygons · {} advisory issues",
            h["count"]
        ),
        None => "PCB Health · unchecked".into(),
    });
    Validation {
        findings: batch.findings,
        coverage,
        policy,
        incomplete: batch.incomplete,
    }
}
