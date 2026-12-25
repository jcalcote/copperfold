use super::*;

// A filled area needs both its perimeter (including holes) and its solid
// interior. Testing authored polygon outlines would measure empty space.
struct Piece {
    net_id: Option<Id>,
    layers: u64,
    kind: usize,
    clearance: i64,
    edges: Vec<Shape>,
    contours: Vec<Vec<P>>,
}
impl Piece {
    fn area(
        net_id: Option<Id>,
        layers: u64,
        kind: usize,
        clearance: i64,
        contours: Vec<Vec<P>>,
    ) -> Self {
        let edges = contours
            .iter()
            .flat_map(|ring| {
                ring.iter()
                    .zip(ring.iter().cycle().skip(1))
                    .map(|(&a, &b)| Shape::Capsule(a, b, 0.))
            })
            .collect();
        Self {
            net_id,
            layers,
            kind,
            clearance,
            edges,
            contours,
        }
    }
    fn contains(&self, other: &Self) -> bool {
        !self.contours.is_empty()
            && other
                .edges
                .first()
                .is_some_and(|&edge| crate::pours::touches(edge, &self.contours))
    }
    fn distance(&self, other: &Self) -> f64 {
        if self.contains(other) || other.contains(self) {
            return 0.;
        }
        self.edges
            .iter()
            .flat_map(|&a| other.edges.iter().map(move |&b| separation(a, b)))
            .fold(f64::INFINITY, f64::min)
    }
}

fn pieces(s: &ProjectState, copper: &[Copper], id: Id) -> Vec<Piece> {
    let p = &s.pcb;
    let board = &p.board;
    if let Some(f) = board.fixed_copper.iter().find(|f| f.id == id) {
        return vec![Piece::area(
            f.net_id,
            f.bit(),
            REGION,
            0,
            vec![crate::fixed_copper::outline(f)],
        )];
    }
    if let Some(z) = board.pours.polygons.iter().find(|z| z.id == id) {
        return crate::pours::fill(s)
            .iter()
            .filter(|i| i.polygon == id)
            .map(|i| Piece::area(Some(i.net), i.bit, POLYGON, z.clearance, i.outline()))
            .collect();
    }
    copper
        .iter()
        .filter(|c| c.object_id == id)
        .map(|c| Piece {
            net_id: c.net_id,
            layers: c.layers,
            kind: kind(p, c),
            clearance: c.clearance,
            edges: vec![crate::geometry::measured_copper(p, c)],
            contours: vec![],
        })
        .collect()
}

/// Inspect the closest separation on each shared foil using the same
/// scoped and package-specific floors as batch DRC.
pub struct PairLimit {
    pub gap_mm: f64,
    pub limit: Microns,
    pub layer: eda_model::Layer,
    pub gap: i64,
    pub required: i64,
    pub owner: String,
    /// Priority row and unordered matrix cell when it increased the scalar floor.
    pub matrix: Option<(usize, &'static str)>,
}
pub fn pair_limits(s: &ProjectState, first: Id, second: Id) -> Vec<PairLimit> {
    let p = &s.pcb;
    let joined = crate::checks::line_joints(s).contains(&(first, second));
    let copper = crate::geometry::copper(s);
    let left = pieces(s, &copper, first);
    let right = pieces(s, &copper, second);
    let base = constraints(s).copper_clearance;
    let component = |id| {
        p.pads
            .iter()
            .find(|pad| pad.id == id)
            .map(|pad| pad.component_id)
    };
    let internal = component(first)
        .filter(|&c| Some(c) == component(second))
        .and_then(|id| {
            p.board
                .pours
                .imported_rules
                .as_ref()?
                .internal
                .get(&id)
                .copied()
        });
    let profile = p.board.routing.profile();
    p.board
        .layers()
        .into_iter()
        .filter_map(|layer| {
            let bit = layer.bit();
            let (gap, a, b) = left
                .iter()
                .filter(|a| a.layers & bit != 0)
                .flat_map(|a| {
                    right
                        .iter()
                        .filter(move |b| b.layers & bit != 0)
                        .map(move |b| (a.distance(b), a, b))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))?;
            let gap_mm = gap * 0.00000254;
            let gap = gap.round() as i64;
            if joined || (a.net_id.is_some() && a.net_id == b.net_id) {
                return Some(PairLimit {
                    gap_mm,
                    limit: Microns::default(),
                    layer,
                    gap,
                    required: 0,
                    matrix: None,
                    owner: if joined {
                        "Joined No Net lines · clearance inapplicable"
                    } else {
                        "Same net · different-net clearance inapplicable"
                    }
                    .into(),
                });
            }
            let mut required = internal.unwrap_or(base).max(a.clearance).max(b.clearance);
            let mut owner = if internal.is_some() {
                "Internal package"
            } else if required > base {
                "Object clearance"
            } else {
                "Project"
            }
            .to_string();
            if let Some(f) = profile
                && (f.clearance).native() >= required
            {
                required = (f.clearance).native();
                owner = format!("Profile · {}", f.name);
            }
            let mut exact = internal
                .and_then(|_| board_minima(p)?.internal.get(&component(first)?).copied())
                .filter(|v| v.native() == required)
                .unwrap_or_else(|| base_gap(p, required));
            let mut matrix = None;
            if internal.is_none() {
                let key = eda_model::routing::pair_name(a.kind, b.kind);

                let (limit, row) =
                    exact_gap(p, a.net_id, b.net_id, bit, required, || [a.kind, b.kind]);
                exact = limit;
                let limit = limit.native();
                if let Some(i) = row {
                    let is_matrix = p.board.routing.rules[i]
                        .pair_um
                        .get(key)
                        .is_some_and(|&v| (v).native() == limit);
                    let mut sides = vec![];
                    for (side, id, other) in [
                        ("First", a.net_id, b.net_id),
                        ("Second", b.net_id, a.net_id),
                    ] {
                        let winner = if is_matrix {
                            matrix_floor(p, id, other, bit, key) == Some((limit, i))
                        } else {
                            floor(p, id, bit) == (limit, Some(i))
                        };
                        if winner {
                            sides.push(side);
                        }
                    }
                    let source = if is_matrix {
                        matrix = Some((i, key));
                        format!("Matrix · {key}")
                    } else {
                        "Clearance".into()
                    };
                    owner = format!(
                        "{source} · {} · Rule #{} · {}",
                        sides.join(" + "),
                        i + 1,
                        p.board.routing.rules[i].name
                    );
                    required = limit;
                }
            }
            Some(PairLimit {
                gap_mm,
                limit: exact,
                layer,
                gap,
                required,
                owner,
                matrix,
            })
        })
        .collect()
}
