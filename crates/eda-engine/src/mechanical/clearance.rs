use super::*;
use eda_model::mechanical::{Clearance, Scope};
mod solid;
use solid::{Cell, Gap};
pub const NOTE: &str = "Board penetration not checked. Unmatched pairs use global bounding boxes only. Scoped checks use closed tessellated solids or labeled axis-aligned bounds. 0.000005 mm tolerance. H is minimum XY within the Z limit, V at that witness. Outside Z, nearest vertical pair. Hidden, missing and preview models do not establish clearance.";
#[derive(Serialize, Debug)]
pub struct Check {
    pub rule: String,
    pub ids: [Id; 2],
    pub names: [String; 2],
    pub mode: &'static str,
    pub result: &'static str,
    pub coverage: String,
    pub required_h_mm: f64,
    pub required_v_mm: Option<f64>,
    pub measured_h_mm: Option<f64>,
    pub measured_v_mm: Option<f64>,
    pub witness: Option<[V; 2]>,
    pub show_distances: bool,
}
impl Check {
    /// Keep the geometry basis visible even when the Checks panel is closed.
    pub fn annotation(&self) -> String {
        let mut text = self.mode.to_owned();
        if !self.coverage.is_empty() {
            text.push_str(" · ");
            text.push_str(self.coverage.trim());
        }
        text.push_str(&format!("\n{} · {}", self.rule, self.result));
        if let (Some(h), Some(v)) = (self.measured_h_mm, self.measured_v_mm) {
            text.push_str(&format!(" · H {h:.4} V {v:.4} mm"));
        }
        text
    }
    pub fn label(&self) -> String {
        let fmt = |x: Option<f64>| x.map_or_else(|| "—".to_string(), |v| format!("{v:.5}"));
        format!(
            "{} · {} / {} · {} · {} · H {} / {} · V {} / {} mm · {}",
            self.rule,
            self.names[0],
            self.names[1],
            self.result,
            self.mode,
            fmt(self.measured_h_mm),
            fmt(Some(self.required_h_mm)),
            fmt(self.measured_v_mm),
            self.required_v_mm
                .map_or_else(|| "Infinite".to_string(), |v| fmt(Some(v))),
            self.coverage
        )
    }
}
#[derive(Default)]
struct Geometry {
    actual: Vec<Cell>,
    boundary: Vec<Cell>,
    fallback: Vec<Cell>,
    unknown: bool,
    missing: bool,
}
impl Geometry {
    fn new(s: &ProjectState, p: &Part, t: f64, surfaces: &[Surface]) -> Self {
        let mut g = Self {
            missing: p.bodies.is_empty(),
            ..Default::default()
        };
        let component = s.pcb.components.iter().find(|c| c.id == p.id);
        let boundary = component.and_then(|c| crate::placement::bounds(s, c));
        let box_at = |lo: f64, hi: f64| {
            let [a, b] = boundary?;
            (a.x < b.x && a.y < b.y && lo < hi).then_some([
                [length(a.x), length(a.y), lo],
                [length(b.x), length(b.y), hi],
            ])
        };
        for b in p.bodies.iter().filter(|b| !b.hidden) {
            if !b.solid()
                || b.preview_only
                || b.model.as_ref().is_some_and(|m| m.approximate_faces > 0)
            {
                g.missing = true;
                continue;
            }
            if let Some(bb) = b.bounds {
                g.boundary
                    .push(solid::bounding(box_at(bb[0][2], bb[1][2]).unwrap_or(bb)));
            }
            for mesh in surfaces
                .iter()
                .filter(|f| f.owner == Some(p.id) && f.occurrence + 1 == b.number)
            {
                if let Some(cells) = solid::cells(&mesh.triangles) {
                    g.actual.extend(cells)
                } else {
                    g.unknown = true
                }
            }
        }
        if g.missing
            && let Some(c) = component
            && !p.model.starts_with("Alternate ")
            && let Some(&h) = s.pcb.board.placement.heights_um.get(&p.id)
        {
            let h = f64::from(h) / 1000.;
            if let Some(bb) = if c.bottom {
                box_at(-t - h, -t)
            } else {
                box_at(0., h)
            } {
                g.fallback.push(solid::bounding(bb))
            }
        }
        g
    }
    fn shapes(&self, r: &Clearance) -> impl Iterator<Item = &Cell> {
        let base = if r.boundary {
            &self.boundary
        } else {
            &self.actual
        };
        base.iter()
            .chain(self.fallback.iter().filter(|_| !r.exclude_missing))
    }
}
fn compare(pair: [&Part; 2], data: [&Geometry; 2], r: &Clearance, budget: &mut usize) -> Check {
    let h = f64::from(r.horizontal_um) / 1000.;
    let v = if r.infinite {
        f64::INFINITY
    } else {
        f64::from(r.vertical_um) / 1000.
    };
    let mut check = Check {
        rule: r.name.clone(),
        ids: pair.map(|p| p.id),
        names: pair.map(Part::occurrence_label),
        mode: if r.boundary {
            "Boundary · footprint/free model boxes"
        } else {
            "Actual · mesh"
        },
        result: "Disabled",
        coverage: String::new(),
        required_h_mm: h,
        required_v_mm: (!r.infinite).then_some(v),
        measured_h_mm: None,
        measured_v_mm: None,
        witness: None,
        show_distances: r.show_distances,
    };
    if r.disabled() {
        return check;
    }
    let mut uncertain = false;
    let mut excluded = false;
    let mut fallback = false;
    for (p, g) in pair.into_iter().zip(data) {
        let mut add = |reason: &str| {
            check
                .coverage
                .push_str(&format!("{} {reason} ", p.occurrence_label()))
        };
        if p.hidden() > 0 {
            excluded = true;
            add("hidden excluded")
        }
        if !r.boundary && g.unknown {
            uncertain = true;
            add("unsupported mesh")
        }
        if g.missing {
            if r.exclude_missing {
                excluded = true;
                add("unavailable excluded")
            } else if !g.fallback.is_empty() {
                fallback = true;
                add("footprint + height fallback")
            } else {
                uncertain = true;
                add("missing geometry or height")
            }
        }
    }
    let mut best = None::<Gap>;
    let mut overlap = false;
    'pairs: for a in data[0].shapes(r) {
        for b in data[1].shapes(r) {
            let Some(g) = solid::gap(a, b, v, budget) else {
                uncertain = true;
                if !check.coverage.contains("mesh or work limit") {
                    check.coverage.push_str("mesh or work limit ")
                }
                if *budget < 1 {
                    break 'pairs;
                }
                continue;
            };
            if g.interior
                && g.within_z
                && let Some(volume) = if v == 0. {
                    Some(g)
                } else {
                    solid::gap(a, b, 0., budget)
                }
                && volume.interior
                && volume.within_z
            {
                best = Some(volume);
                overlap = true;
                break 'pairs;
            }
            let rank = |g: Gap| {
                (
                    !g.fails(h),
                    !g.within_z,
                    if g.within_z {
                        g.distance
                    } else {
                        (g.witness[0][2] - g.witness[1][2]).abs()
                    },
                )
            };
            if best.is_none_or(|x| rank(g) < rank(x)) {
                best = Some(g)
            }
        }
    }
    let fails = best.is_some_and(|g| g.fails(h));
    check.result = if overlap {
        "Violation · overlap"
    } else if fails {
        "Violation"
    } else if uncertain {
        "Unverified"
    } else if best.is_none() {
        "Excluded"
    } else if excluded || fallback {
        "Partial · no detected violation"
    } else {
        "Clear"
    };
    if let Some(g) = best {
        check.witness = Some(g.witness);
        check.measured_h_mm = Some(g.distance);
        check.measured_v_mm = Some((g.witness[0][2] - g.witness[1][2]).abs());
    }
    check
}
pub(super) fn run(
    s: &ProjectState,
    parts: &[Part],
    surfaces: &[Surface],
    t: f64,
    gap: f64,
    issues: &mut Vec<String>,
) -> Vec<Check> {
    let rules = &s.pcb.board.assembly.rules;
    let mut checks = vec![];
    let mut cache = HashMap::new();
    let mut budget = 10_000_000;
    for rule in rules {
        for scope in rule.scopes {
            if let Scope::Occurrence(id) = scope
                && !parts.iter().any(|p| p.id == id)
            {
                issues.push(format!("{} · unresolved occurrence {id}", rule.name))
            }
        }
    }
    for (i, b) in parts.iter().enumerate().filter(|(_, b)| b.fitted) {
        for a in parts[..i].iter().filter(|a| a.fitted) {
            if let Some(rule) = rules.iter().find(|r| r.matches(a.id, b.id)) {
                if checks.len() >= 50_000 {
                    issues.push(
                        "Unverified · scoped pair limit (50000), remaining pairs unchecked".into(),
                    );
                    return checks;
                }
                if rule.disabled() {
                    let empty = Geometry::default();
                    checks.push(compare([a, b], [&empty, &empty], rule, &mut budget));
                    continue;
                }
                for p in [a, b] {
                    cache
                        .entry(p.id)
                        .or_insert_with(|| Geometry::new(s, p, t, surfaces));
                }
                let check = compare([a, b], [&cache[&a.id], &cache[&b.id]], rule, &mut budget);
                if check.result.starts_with("Violation") || check.result == "Unverified" {
                    issues.push(check.label())
                }
                checks.push(check)
            } else if a
                .occurrences
                .iter()
                .any(|&x| b.occurrences.iter().any(|&y| possible_conflict(x, y, gap)))
            {
                issues.push(format!(
                    "{} / {} possible clearance conflict (global bounds)",
                    a.occurrence_label(),
                    b.occurrence_label()
                ))
            }
        }
    }
    checks
}
