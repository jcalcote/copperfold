//! Project-declared probe constraints follow the ordinary reviewed constraint ECO.
use crate::{EngineError, testpoints::Stage};
use eda_model::{Constraint, Id, Point, ProjectState};
use std::collections::HashMap;

pub use eda_model::rules::{ProbeStyle as Style, SearchOrder};
impl Stage {
    pub fn style_key(self) -> &'static str {
        match self {
            Self::Fabrication => "TESTPOINT_FAB_STYLE",
            Self::Assembly => "TESTPOINT_ASSY_STYLE",
        }
    }
    pub fn usage_key(self) -> &'static str {
        match self {
            Self::Fabrication => "TESTPOINT_FAB_USAGE",
            Self::Assembly => "TESTPOINT_ASSY_USAGE",
        }
    }
}
fn key<'a>(group: &'a [Constraint], key: &str, scope: Id) -> Option<&'a str> {
    group
        .iter()
        .find(|c| c.rule_id == key && c.scope_id == scope)
        .map(|c| c.value.as_str())
}
pub fn specified(group: &[Constraint], stage: Stage, scope: Id) -> Option<u16> {
    key(group, stage.usage_key(), scope)?.parse().ok()
}
pub fn usage(s: &ProjectState, stage: Stage, net: Id) -> Option<u16> {
    specified(&s.pcb.applied_constraints, stage, net)
        .or_else(|| specified(&s.pcb.applied_constraints, stage, s.manifest.id))
}
pub fn style(group: &[Constraint], stage: Stage, project: Id) -> Style {
    key(group, stage.style_key(), project)
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default()
}
fn write(s: &mut ProjectState, key: &str, scope: Id, value: Option<String>, unit: &str) -> Vec<Id> {
    let rules = &mut s.manifest.constraints;
    if let Some(i) = rules
        .iter()
        .position(|c| c.rule_id == key && c.scope_id == scope)
    {
        let id = rules[i].id;
        match value {
            Some(v) => rules[i].value = v,
            None => {
                rules.remove(i);
            }
        }
        vec![id]
    } else if let Some(value) = value {
        let id = Id::new_v4();
        rules.push(Constraint {
            id,
            rule_id: key.into(),
            scope_id: scope,
            scope_kind: if scope == s.manifest.id {
                "project"
            } else {
                "net"
            }
            .into(),
            unit: unit.into(),
            value,
        });
        vec![id]
    } else {
        Vec::new()
    }
}
pub fn set_style(s: &mut ProjectState, stage: Stage, style: Style) -> Result<Vec<Id>, EngineError> {
    if !style.valid() {
        return Err(EngineError::InvalidGeometry);
    }
    let value = (style != Style::default())
        .then(|| serde_json::to_string(&style).expect("serializable style"));
    Ok(write(s, stage.style_key(), s.manifest.id, value, "native"))
}
pub fn set_usage(
    s: &mut ProjectState,
    stage: Stage,
    net: Option<Id>,
    count: Option<u16>,
) -> Result<Vec<Id>, EngineError> {
    if net.is_some_and(|id| !s.pcb.nets.iter().any(|n| n.id == id)) {
        return Err(EngineError::UnknownId);
    }
    Ok(write(
        s,
        stage.usage_key(),
        net.unwrap_or(s.manifest.id),
        count.map(|n| n.to_string()),
        "sites",
    ))
}
/// Search adjacent cells only. Equality meets the minimum pitch.
pub(crate) struct Occupied {
    pitch: i64,
    cells: HashMap<(i64, i64), Vec<(Id, Point)>>,
}
impl Occupied {
    pub fn new(pitch: i64) -> Self {
        Self {
            pitch,
            cells: HashMap::new(),
        }
    }
    fn cell(&self, p: Point) -> (i64, i64) {
        (p.x.div_euclid(self.pitch), p.y.div_euclid(self.pitch))
    }
    pub fn add(&mut self, id: Id, p: Point) {
        if self.pitch > 0 {
            self.cells.entry(self.cell(p)).or_default().push((id, p));
        }
    }
    pub fn blocked(&self, id: Id, p: Point) -> bool {
        if self.pitch <= 0 {
            return false;
        }
        let (x, y) = self.cell(p);
        (x.saturating_sub(1)..=x.saturating_add(1)).any(|a| {
            (y.saturating_sub(1)..=y.saturating_add(1)).any(|b| {
                self.cells.get(&(a, b)).is_some_and(|v| {
                    v.iter().any(|(other, q)| {
                        *other != id
                            && (p.x.abs_diff(q.x) as f64).hypot(p.y.abs_diff(q.y) as f64)
                                < self.pitch as f64
                    })
                })
            })
        })
    }
}
