//! Resolve process requests once for import review, Properties and handoff.
//! Only a physical exterior face can receive an outer treatment.
use super::*;
use eda_model::{Board, Via};
use std::fmt::Write as _;

pub const WARNING: &str = "Confirm via processes and any subassembly treatments with the fabricator. Review via-process.csv alongside the mask films.";

pub struct Choice {
    pub feature: &'static str,
    pub scope: &'static str,
    pub inherited: bool,
    pub enabled: bool,
    pub applicable: bool,
}

impl Choice {
    pub fn source(&self) -> &'static str {
        if self.inherited { "Board" } else { "Explicit" }
    }
    pub fn status(&self) -> &'static str {
        if !self.enabled {
            "Off"
        } else if !self.applicable {
            if self.inherited {
                "Inactive - no exterior contact"
            } else {
                "Review required - no exterior contact"
            }
        } else if self.feature == "Tenting" {
            "Tented on mask film"
        } else {
            "Required"
        }
    }
    fn attention(&self) -> bool {
        self.enabled && (!self.applicable || self.feature != "Tenting")
    }
}

pub fn choices(b: &Board, v: &Via) -> [Choice; 8] {
    let p = v.protection.process;
    let d = b.via_process;
    let face = |feature, i: usize, value: Option<bool>, default: bool| Choice {
        feature,
        scope: ["Top", "Bottom"][i],
        inherited: value.is_none(),
        enabled: value.unwrap_or(default),
        applicable: v.layer_mask & (1u64 << i) != 0,
    };
    let tent = |i: usize| {
        face(
            "Tenting",
            i,
            (!v.protection.inherit_tenting[i]).then_some(v.tented[i]),
            v.tented[i],
        )
    };
    let span = |feature, value: Option<bool>, default| Choice {
        feature,
        scope: "Span",
        inherited: value.is_none(),
        enabled: value.unwrap_or(default),
        applicable: true,
    };
    [
        tent(0),
        tent(1),
        face("Covering", 0, p.covering[0], d.covering[0]),
        face("Covering", 1, p.covering[1], d.covering[1]),
        face("Plugging", 0, p.plugging[0], d.plugging[0]),
        face("Plugging", 1, p.plugging[1], d.plugging[1]),
        span("Capping", p.capping, d.capping),
        span("Filling", p.filling, d.filling),
    ]
}

pub fn span(b: &Board, v: &Via) -> String {
    let mut layers = b
        .layers()
        .into_iter()
        .enumerate()
        .filter(|(_, l)| v.layer_mask & l.bit() != 0)
        .map(|(i, _)| i + 1);
    format!(
        "L{}-L{}",
        layers.next().unwrap_or_default(),
        layers.next_back().unwrap_or_default()
    )
}

// Unassigned primitive vias are ordinary through holes. They use the
// same board processes even though they carry no electrical net.
fn free_vias(b: &Board) -> impl Iterator<Item = Via> + '_ {
    b.primitives
        .iter()
        .filter(|p| p.kind == eda_model::primitive::Kind::Via)
        .map(|p| crate::primitive::via_land(p, None))
}

/// A shared companion to the container, even when several generators need it.
pub fn planned_schedule(s: &ProjectState, generators: &[G]) -> Option<&'static str> {
    (generators
        .iter()
        .any(|g| matches!(g, G::Gerber | G::Drill | G::Fabrication))
        && needs_review(s))
    .then_some("via-process.csv")
}

pub fn needs_review(s: &ProjectState) -> bool {
    if s.pcb.board.via_process != Default::default() && free_vias(&s.pcb.board).next().is_some() {
        return true;
    }
    s.pcb
        .vias
        .iter()
        .any(|v| choices(&s.pcb.board, v).iter().any(Choice::attention))
}

pub(crate) fn review(s: &ProjectState, notes: &mut BTreeSet<String>) {
    let b = &s.pcb.board;
    let mut active = BTreeSet::new();
    for v in &s.pcb.vias {
        for c in choices(b, v).iter().filter(|c| c.attention()) {
            if c.applicable {
                active.insert(format!("{} {}", c.scope, c.feature));
            } else {
                notes.insert(format!(
                    "Via ({:.6}, {:.6}) mm {} · {} {} · {} on · {}",
                    v.position.x as f64 * 0.00000254,
                    v.position.y as f64 * 0.00000254,
                    span(b, v),
                    c.scope,
                    c.feature,
                    c.source(),
                    c.status()
                ));
            }
        }
    }
    if !active.is_empty() {
        notes.insert(format!(
            "Required via processes · {}",
            active.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    if needs_review(s) {
        notes.insert(WARNING.into());
    }
}

pub(super) fn schedule(cam: Cam, s: &ProjectState) -> Result<String, ExportError> {
    let b = &s.pcb.board;
    let mut out = String::from(
        "Via,X (mm from CAM origin),Y (mm from CAM origin),Drill (mm),Span,Technology,Scope,Feature,Source,Choice,Status,Instruction\r\n",
    );
    let drills = exact_drills(s);
    let free = free_vias(b).collect::<Vec<_>>();
    for v in s.pcb.vias.iter().chain(&free) {
        let point = cam.point(v.position.into())?;
        let mm = |ticks: i64| (ticks * cam.nm()) as f64 / 1e6;
        let drill = drills
            .get(&v.id)
            .copied()
            .unwrap_or(cam.size(v.drill as f64)? * cam.nm());
        let tech = if b.laser(v) { "Laser" } else { "Mechanical" };
        let span = span(b, v);
        for c in choices(b, v).iter().filter(|c| c.enabled) {
            let instruction = if !c.applicable {
                "No operation. Confirm subassembly requirements with fabricator"
            } else if c.feature == "Tenting" {
                "See solder mask film"
            } else {
                "Confirm process with fabricator before manufacture"
            };
            write!(
                out,
                "{},{:.6},{:.6},{:.6},{span},{tech},{},{},{},On,{},{}\r\n",
                v.id,
                mm(point.x),
                mm(point.y),
                drill as f64 / 1e6,
                c.scope,
                c.feature,
                c.source(),
                c.status(),
                instruction
            )
            .unwrap();
        }
    }
    Ok(out)
}
