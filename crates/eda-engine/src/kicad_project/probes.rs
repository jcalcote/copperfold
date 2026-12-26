//! Explicit selection by physical reference. A fresh analysis or mapped
//! snapshot is the only input. No filesystem or schematic lookup here.
use super::*;
use crate::{
    probe_rules,
    testpoints::{self, Stage},
};
use eda_model::ProjectState;

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PcbOptions {
    pub names: String,
    pub stage: Stage,
    pub condensed: bool,
}
impl PcbOptions {
    pub fn font(&self) -> &'static str {
        if self.condensed {
            "Condensed"
        } else {
            "Standard"
        }
    }
    pub fn configure(&self, state: &mut ProjectState, report: &mut Conversion) -> Result<()> {
        ensure!(
            report.board_summary.is_some() && report.pcb_effects.is_empty(),
            "Use an analyzed PCB"
        );
        ensure!(
            !self.names.chars().any(char::is_control),
            "Use semicolons between names"
        );
        let names = self
            .names
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        let effects = &mut report.pcb_effects;
        let requested = if names.is_empty() {
            "None".to_owned()
        } else {
            names.join("; ")
        };
        effects.push(format!("Testpoint names · {requested} · {:?} · component face · {} native stroke font replaces proprietary fonts",self.stage,self.font()));
        if names.is_empty() {
            return Ok(());
        }
        let mut seen = BTreeSet::new();
        let mut assigned = false;
        let mut owners = BTreeMap::<_, Vec<_>>::new();
        for (i, c) in state.pcb.components.iter().enumerate() {
            owners.entry(c.designator.clone()).or_default().push(i);
        }
        let sites = testpoints::sites(state)
            .into_iter()
            .map(|site| (site.id, site))
            .collect::<BTreeMap<_, _>>();
        let spacing = probe_rules::style(
            &state.pcb.applied_constraints,
            self.stage,
            state.manifest.id,
        )
        .spacing;
        let mut added = [
            probe_rules::Occupied::new(spacing),
            probe_rules::Occupied::new(spacing),
        ];
        for name in names {
            if !seen.insert(name) {
                effects.push(format!("{name} · duplicate ignored"));
                continue;
            }
            let Some(matches) = owners.get(name) else {
                effects.push(format!("{name} · unknown reference"));
                continue;
            };
            let &[idx] = matches.as_slice() else {
                effects.push(format!("{name} · ambiguous reference"));
                continue;
            };
            let c = &mut state.pcb.components[idx];
            let face = if c.bottom { "Bottom" } else { "Top" };
            let index = self.stage.index(c.bottom);
            let occupied = &mut added[usize::from(c.bottom)];
            let contacts = state
                .pcb
                .pads
                .iter_mut()
                .filter(|p| p.component_id == c.id && p.net_id.is_some());
            let mut eligible = Vec::new();
            let mut blocked = Vec::new();
            for pad in contacts {
                let site = &sites[&pad.id];
                if let Some(reason) = site.reason[index] {
                    blocked.push(format!("{} · {reason}", site.name));
                } else if let Some(pos) = site.position {
                    if occupied.blocked(site.id, pos) {
                        blocked.push(format!("{} · Probe spacing", site.name));
                    } else {
                        eligible.push((pad, pos));
                    }
                }
            }
            effects.extend(
                blocked
                    .iter()
                    .map(|reason| format!("{reason} · {face} · blocked")),
            );
            if eligible.len() != 1 {
                let reason = if eligible.len() > 1 {
                    "ambiguous contacts"
                } else if blocked.is_empty() {
                    "no net-connected contact"
                } else {
                    "no accessible contact"
                };
                effects.push(format!("{name} · {face} · rejected · {reason}"));
                continue;
            }
            let (pad, pos) = eligible.pop().unwrap();
            occupied.add(pad.id, pos);
            pad.testpoints[index] = true;
            assigned = true;
            let font = if c.legend.is_some_and(|s| !s.visible) {
                "hidden designator"
            } else {
                c.condensed = self.condensed;
                self.font()
            };
            effects.push(format!(
                "{} · assigned · {:?} · {face} · {font}",
                sites[&pad.id].name, self.stage
            ));
        }
        if assigned {
            report.notices.retain(|s| !s.starts_with("DRC_"));
            let findings = crate::checks::drc(state);
            layout::summarize_board(state, report, &findings);
        }
        Ok(())
    }
}
