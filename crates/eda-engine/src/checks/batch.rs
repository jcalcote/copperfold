//! Batch-only checks. Interactive guards and online DRC use the ordinary pass.
use super::*;
use eda_model::routing::{Checker, RuleSet};

type Stroke<'a> = (Id, Id, u64, i64, Option<i64>, &'a [eda_model::Point]);
pub(super) fn strokes(state: &ProjectState) -> impl Iterator<Item = Stroke<'_>> {
    let widths = state.pcb.tracks.iter().map(|t| {
        (
            t.id,
            t.net_id,
            t.layer.bit(),
            t.width,
            t.width_nm,
            t.vertices.as_slice(),
        )
    });
    let patterns = state.pcb.board.pours.polygons.iter().filter_map(|z| {
        let eda_model::pcb::Zone::Pour(net) = z.zone else {
            return None;
        };
        (!z.shelved && z.pattern.mode != eda_model::pcb::PourMode::Solid).then_some((
            z.id,
            net,
            z.bit(),
            z.pattern.track_width,
            None,
            z.outline.as_slice(),
        ))
    });
    widths.chain(patterns).chain(
        state
            .pcb
            .board
            .primitives
            .iter()
            .filter(|p| p.stroke() && p.layers() != 0)
            .map(|p| {
                (
                    p.id,
                    p.net_id.unwrap_or_default(),
                    p.layers(),
                    p.width,
                    p.width_nm,
                    p.points.as_slice(),
                )
            }),
    )
}
pub(super) fn identify(
    hit: &mut Finding,
    state: &ProjectState,
    i: usize,
    forced: bool,
    net: Id,
    mask: u64,
    vertices: &[eda_model::Point],
) {
    use sha2::{Digest, Sha256};
    let policy = &state.pcb.board.routing;
    let rule = &policy.rules[i];
    if let Some(row) = rule.id {
        let body = serde_json::to_vec(&(rule, net, mask, vertices)).expect("Width identity");
        hit.width_owner = Some(eda_model::rules::WidthOwner {
            row,
            set: rule.set,
            forced,
            fingerprint: format!("{:x}", Sha256::digest(body)),
        });
        if let Some(set) = policy.group(rule.set)
            && !forced
        {
            hit.explanation
                .push_str(&format!(" · Rule Set {}", set.name));
        }
    }
}
#[derive(Default)]
pub struct Batch {
    pub findings: Vec<Finding>,
    pub notes: Vec<String>,
    pub incomplete: bool,
    pub truncated: usize,
    /// Zero-based priority row and bound actually evaluated, including passes.
    pub forced_rows: std::collections::BTreeMap<usize, std::collections::BTreeSet<&'static str>>,
}
pub fn run(s: &ProjectState) -> Batch {
    finish(s, drc(s), &s.pcb.board.routing.checker, None)
}
pub fn finish(
    s: &ProjectState,
    mut findings: Vec<Finding>,
    config: &Checker,
    scope: Option<&[String]>,
) -> Batch {
    let mut out = Batch::default();
    let scoped = |id: &str| {
        scope.map_or_else(
            || !config.disabled.contains(id),
            |v| v.iter().any(|r| r == id),
        )
    };
    let limits = constraints(s);
    if scope.is_some() {
        out.skip("Scoped DRC".into());
    }
    for id in &config.disabled {
        if crate::reporting::unavailable(s, &limits, id).is_none()
            && (!id.ends_with("_USAGE")
                || s.pcb.applied_constraints.iter().any(|r| r.rule_id == *id))
        {
            out.skip(format!("Batch off · {id}"));
        }
    }
    findings.retain(|f| {
        scoped(
            f.probe_rule
                .as_deref()
                .unwrap_or_else(|| crate::reporting::drc_control(&f.rule_id)),
        )
    });
    if config.cap > 0 {
        out.truncated = findings.len().saturating_sub(config.cap);
        findings.truncate(config.cap);
    }
    out.findings = findings;
    if out.at_limit(config) {
        out.skip("Stop limit reached during ordinary checks".into());
    }
    let mut count = 0;
    for set in s.pcb.board.routing.sets.iter().filter(|set| set.force) {
        count += 1;
        out.force(s, config, set, |id| {
            scoped(id) && !config.disabled.contains(id)
        });
    }
    if count == 0 {
        out.notes.push("No forced rule sets".into());
    }
    out
}
const BOUNDS: [(usize, &str); 2] = [(0, "DRC_TRACK_WIDTH"), (2, "DRC_TRACK_WIDTH_MAX")];
impl Batch {
    /// Describe the settings and actual forced bounds of this whole-board
    /// run without inferring effective rules from violations alone.
    pub fn board_policy(
        &self,
        s: &ProjectState,
        checker: &Checker,
        waivers: &crate::reporting::WaiverReview,
    ) -> serde_json::Value {
        use crate::reporting as rules;
        use serde_json::json;
        use std::collections::BTreeMap;
        let m = &s.manifest;
        let routing = &s.pcb.board.routing;
        let limits = constraints(s);
        let controls: BTreeMap<_, _> = eda_model::routing::CHECKER_CONTROLS
            .iter()
            .map(|&id| {
                let state = if checker.disabled.contains(id) {
                    "Disabled"
                } else if id.ends_with("_USAGE")
                    && !s.pcb.applied_constraints.iter().any(|c| c.rule_id == id)
                {
                    "optional · no minimum"
                } else {
                    rules::unavailable(s, &limits, id).unwrap_or("Enabled")
                };
                (id, state)
            })
            .collect();
        let mut policy = json!({
            "scope":"board","controls":controls,"checker":checker,"limits":limits,
            "rule_sets":routing.sets,"rules":routing.rules,"forced_rows":self.forced_rows,
            "incomplete":self.incomplete,"truncated":self.truncated,
            "waivers":waivers.applied,"ambiguous":waivers.ambiguous,"waiver_metadata":rules::waiver_metadata(m),
            "pcb_health": checker.health.then(||crate::health::report(s))
        });

        if !self.forced_rows.is_empty() {
            let mut bounds = Vec::new();
            for (&i, ids) in &self.forced_rows {
                let rule = &routing.rules[i];
                for (k, id) in BOUNDS {
                    if ids.contains(id)
                        && let Some(value) = rule.width.and_then(|width| width[k])
                    {
                        let group = routing.group(rule.set).map_or("Default", |set| &set.name);
                        let bound = if k == 0 { "minimum" } else { "maximum" };
                        bounds.push(format!(
                            "{group} · Rule #{} · {} · {bound} {} mm",
                            i + 1,
                            rule.name,
                            value.mm()
                        ));
                    }
                }
            }
            policy["effective_bounds"] = json!(bounds);
        }
        policy
    }

    fn skip(&mut self, text: String) {
        self.incomplete = true;
        self.notes.push(format!("Incomplete · {text}"));
    }
    fn at_limit(&self, c: &Checker) -> bool {
        c.cap > 0 && self.findings.len() >= c.cap
    }
    fn force(
        &mut self,
        s: &ProjectState,
        c: &Checker,
        set: &RuleSet,
        enabled: impl Fn(&str) -> bool,
    ) {
        let label = format!("Force Checked {}", set.name);
        let p = &s.pcb;
        let policy = &p.board.routing;
        if self.at_limit(c) {
            self.skip(format!("{label} skipped · stop limit"));
            return;
        }
        if set.disabled {
            self.skip(format!("{label} suspended · set disabled"));
            return;
        }
        if !policy.forced_interval_valid(p, set) {
            self.skip(format!("{label} skipped · minimum exceeds maximum"));
            return;
        }
        let rows: Vec<_> = policy
            .rules
            .iter()
            .enumerate()
            .filter(|(_, r)| r.set == Some(set.id) && policy.enabled(r))
            .collect();
        let mut active = false;
        let mut any = false;
        for (k, id) in BOUNDS {
            if rows
                .iter()
                .any(|(_, r)| r.width.is_some_and(|w| w[k].is_some()))
            {
                any = true;
                if enabled(id) {
                    active = true;
                } else {
                    self.skip(format!("{label} skipped {id} · disabled or outside scope"));
                }
            }
        }
        if !any {
            self.skip(format!("{label} skipped · no eligible enabled bounds"));
            return;
        }
        if !active {
            return;
        }
        let start = self.findings.len();
        let mut matched = 0;
        for (object, net, mask, width, nm, points) in strokes(s) {
            let actual = eda_model::dimension::scalar(width, nm);
            let mut seen = false;
            for (k, id) in BOUNDS {
                if !enabled(id) {
                    continue;
                }
                let Some((i, limit)) = rows.iter().find_map(|&(i, r)| {
                    let value = r.width?[k]?;
                    physical::matches(p, r, Some(net), mask).then_some((i, value))
                }) else {
                    continue;
                };
                self.forced_rows.entry(i).or_default().insert(id);
                if !seen {
                    matched += 1;
                    seen = true;
                }
                if (k == 0 && actual >= limit) || (k == 2 && actual <= limit) {
                    continue;
                }
                let foil = p.board.layers().into_iter().find(|l| l.bit() == mask);
                let layer = foil.map_or_else(|| format!("Layers {mask}"), |l| p.board.title(l));
                let sign = if k == 0 { "<" } else { ">" };
                let mut f = measured_finding(
                    id,
                    p.id,
                    vec![object],
                    width as f64,
                    limit.native(),
                    &format!(
                        "{label} · {layer} · Width {} mm {sign} {} mm",
                        actual.mm(),
                        limit.mm()
                    ),
                );
                f.foil = foil;
                f.dimensions_pm = Some([actual, limit].map(|v| v.nm() as i64 * 1000));
                f.position = points.first().copied();
                identify(&mut f, s, i, true, net, mask, points);
                physical::explain(&mut f, p, Some(i));
                self.findings.push(f);
                if self.at_limit(c) {
                    self.skip(format!("{label} stopped · limit reached"));
                    return;
                }
            }
        }
        self.notes.push(format!(
            "{label} · {matched} matching objects · {} findings",
            self.findings.len() - start
        ));
    }
}
