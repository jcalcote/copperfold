//! Face-local manufacturing checks on positive plotted objects. Filled areas
//! need containment tests too: an aperture can sit entirely inside a logo.
mod contact;
use super::*;
use eda_model::Point;

struct Mark {
    owner: Id,
    silk: bool,
    edges: Vec<Shape>,
    fill: Vec<P>,
    bounds: [f64; 4],
}

impl Mark {
    fn new(owner: Id, silk: bool, edges: Vec<Shape>, fill: Vec<P>) -> Self {
        let mut bounds = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for &edge in &edges {
            let (a, b) = edge.bounds();
            bounds[0] = bounds[0].min(a.x);
            bounds[1] = bounds[1].min(a.y);
            bounds[2] = bounds[2].max(b.x);
            bounds[3] = bounds[3].max(b.y);
        }
        Self {
            owner,
            silk,
            edges,
            fill,
            bounds,
        }
    }
    fn path(owner: Id, silk: bool, points: &[Point], width: i64, filled: bool) -> Self {
        let mut fill: Vec<P> = points.iter().copied().map(Into::into).collect();
        let edges = fill
            .iter()
            .zip(fill.iter().cycle().skip(1))
            .take(if filled {
                fill.len()
            } else {
                fill.len().saturating_sub(1)
            })
            .map(|(&a, &b)| Shape::Capsule(a, b, width as f64 / 2.))
            .collect();
        if !filled {
            fill.clear();
        }
        Self::new(owner, silk, edges, fill)
    }
    // Keep the witness on the mark. An integer midpoint can fall off a
    // diagonal outline by half a plot tick and produce false containment.
    fn contacts(&self, other: &Self) -> bool {
        for (a, b) in [(self, other), (other, self)] {
            if !a.fill.is_empty()
                && let Some(&edge) = b.edges.first()
            {
                let witness = match edge {
                    Shape::Capsule(p, ..) | Shape::Circle(p, _) => p,
                    Shape::Rect(lo, hi)
                    | Shape::Oriented(lo, hi, ..)
                    | Shape::RoundedRect(lo, hi, _) => P {
                        x: (lo.x + hi.x) / 2.,
                        y: (lo.y + hi.y) / 2.,
                    },
                };
                if contact::inside(witness, &a.fill) {
                    return true;
                }
            }
        }
        self.edges
            .iter()
            .any(|&a| other.edges.iter().any(|&b| contact::touches(a, b)))
    }

    fn gap(&self, other: &Self) -> (f64, Point) {
        for (a, b) in [(self, other), (other, self)] {
            if !a.fill.is_empty()
                && let Some(edge) = b.edges.first()
            {
                let center = edge.center();
                if crate::geometry::inside_polygon(center.into(), &a.fill) {
                    return (0., center);
                }
            }
        }
        let mut best = (f64::INFINITY, Point::default());
        for &a in &self.edges {
            for &b in &other.edges {
                let d = separation(a, b);
                if d < best.0 {
                    best = (d, gap_position(a, b));
                }
                if d == 0. {
                    return best;
                }
            }
        }
        best
    }
}
pub(super) fn findings(
    state: &ProjectState,
    rules: &RuleSettings,
    shapes: &[crate::geometry::Copper],
) -> Vec<Finding> {
    let mut result = Vec::new();
    for (bit, expansion) in [
        (1, rules.top_mask_expansion),
        (2, rules.bottom_mask_expansion),
    ] {
        bridges(
            state,
            shapes,
            bit,
            expansion.unwrap_or_default(),
            &mut result,
        );
    }
    if rules.mask_sliver.is_none()
        && rules.silk_clearance.is_none()
        && rules.silk_mask_clearance.is_none()
        && rules.silk_text_width.is_none()
    {
        return result;
    }
    let art = crate::artwork::placed(state);
    for bottom in [false, true] {
        let strokes = crate::legend::strokes(state, bottom);
        let layer = if bottom { 2 } else { 1 };
        let expansion = if bottom {
            rules.bottom_mask_expansion
        } else {
            rules.top_mask_expansion
        };
        let apertures = if rules.silk_mask_clearance.is_some() || rules.mask_sliver.is_some() {
            crate::solder_mask::openings(state, shapes, layer, expansion.unwrap_or_default())
        } else {
            Vec::new()
        };
        // Keep the closest witness for each pair of editable objects on this side.
        let mut closest = std::collections::BTreeMap::new();
        let mut record = |rule, ids: Vec<Id>, distance: f64, limit: i64, pos, message| {
            let key = (rule, ids);
            if distance < limit as f64
                && closest
                    .get(&key)
                    .is_none_or(|&(old, _, _, _)| distance < old)
            {
                closest.insert(key, (distance, limit, pos, message));
            }
        };
        let mut marks = Vec::new();
        for stroke in &strokes {
            let a = Shape::Capsule(stroke.from, stroke.to, stroke.width / 2.);
            if stroke.text
                && let Some(min) = rules.silk_text_width
            {
                record(
                    "DRC_SILK_TEXT_WIDTH",
                    vec![stroke.owner],
                    stroke.width.round(),
                    min,
                    a.center(),
                    "designator stroke is narrower than the minimum silk text width",
                );
            }

            if rules.silk_clearance.is_some() || rules.silk_mask_clearance.is_some() {
                marks.push(Mark::new(stroke.owner, true, vec![a], vec![]));
            }
        }
        if rules.silk_clearance.is_some() || rules.silk_mask_clearance.is_some() {
            for g in &state.pcb.board.graphics {
                if g.bottom == bottom && g.material == eda_model::pcb::GraphicMaterial::Overlay {
                    marks.extend(
                        g.triangles
                            .iter()
                            .map(|t| Mark::path(g.id, true, t, 0, true)),
                    );
                }
            }
            for r in art.regions.iter().filter(|r| r.legend && r.bit == layer) {
                marks.push(Mark::path(r.id, true, &r.points, r.width, r.filled));
            }
        }
        if rules.mask_sliver.is_some() || rules.silk_mask_clearance.is_some() {
            for opening in apertures {
                marks.push(Mark::new(
                    opening.object_id,
                    false,
                    vec![opening.shape],
                    vec![],
                ));
            }
            for path in crate::solder_mask::process_artwork(state, layer, false, None) {
                marks.push(Mark::path(
                    path.id,
                    false,
                    &path.vertices,
                    path.width,
                    path.filled,
                ));
            }
        }
        let reach = [
            rules.silk_clearance,
            rules.silk_mask_clearance,
            rules.mask_sliver,
        ]
        .into_iter()
        .flatten()
        .max()
        .unwrap_or(0) as f64;
        marks.sort_by(|a, b| a.bounds[0].total_cmp(&b.bounds[0]));
        for (i, a) in marks.iter().enumerate() {
            for b in &marks[i + 1..] {
                if b.bounds[0] > a.bounds[2] + reach {
                    break;
                }
                if b.bounds[1] > a.bounds[3] + reach || a.bounds[1] > b.bounds[3] + reach {
                    continue;
                }
                let (rule, limit, msg) = match (a.silk, b.silk) {
                    (true, true) => (
                        "DRC_SILK_CLEARANCE",
                        rules.silk_clearance,
                        "legends are too close",
                    ),
                    (false, false) => (
                        "DRC_MASK_SLIVER",
                        rules.mask_sliver,
                        "solder mask openings are too close",
                    ),
                    _ => (
                        "DRC_SILK_MASK",
                        rules.silk_mask_clearance,
                        "legend is too close to a solder mask opening",
                    ),
                };
                let Some(min) = limit else { continue };
                // One union is not a collection of competing triangles.
                if a.silk == b.silk
                    && a.owner == b.owner
                    && (a.silk || !a.fill.is_empty() || !b.fill.is_empty())
                {
                    continue;
                }
                let (d, pos) = a.gap(b);
                if d < min as f64 {
                    let mut ids = vec![a.owner, b.owner];
                    if a.silk == b.silk {
                        ids.sort_unstable();
                    } else if b.silk {
                        ids.reverse();
                    }
                    record(rule, ids, d, min, pos, msg);
                }
            }
        }
        for ((rule, ids), (distance, min, pos, message)) in closest {
            let side = if bottom { "bottom" } else { "top" };
            result.push(located(
                measured_finding(
                    rule,
                    state.pcb.id,
                    ids,
                    distance,
                    min,
                    &format!("{side} {message}"),
                ),
                pos,
            ));
        }
    }
    result
}

pub(super) fn process(
    s: &ProjectState,
    shapes: &[crate::geometry::Copper],
    out: &mut Vec<Finding>,
) {
    use crate::solder_mask::{offset, paste_openings, process_windows};
    let rules = constraints(s);
    for paste in [false, true] {
        let process = process_windows(s, paste);
        for (bit, side, amount) in [
            (
                1,
                "top",
                if paste {
                    rules.top_paste_expansion
                } else {
                    rules.top_mask_expansion
                },
            ),
            (
                2,
                "bottom",
                if paste {
                    rules.bottom_paste_expansion
                } else {
                    rules.bottom_mask_expansion
                },
            ),
        ] {
            let pads = crate::solder_mask::margins(s, bit, paste);
            let custom = crate::solder_mask::custom_ids(s);
            let windows = crate::solder_mask::custom_windows(s, bit, paste, None);
            let default = amount.unwrap_or_default();

            // A via can contribute overlapping discs of different diameters
            // on one foil. Only flag an owner if its whole aperture vanishes.
            let mut surviving = HashSet::new();
            let mut collapsed = Vec::new();
            for shape in shapes.iter().filter(|c| {
                c.physical_layers(s) & bit != 0
                    && (!paste || crate::solder_mask::allows_paste(c, bit, &process))
            }) {
                let Some(local) = pads.get(&shape.object_id) else {
                    continue;
                };
                if process
                    .get(&shape.object_id)
                    .is_some_and(|w| !matches!(w.aperture, eda_model::schematic::Aperture::Land))
                {
                    continue;
                }
                let delta = local.unwrap_or(default);
                if delta < 0 {
                    if if custom.contains(&shape.object_id) {
                        windows
                            .iter()
                            .any(|w| w.id == shape.object_id && !w.vertices.is_empty())
                    } else {
                        offset(shape.shape, delta as f64).is_some()
                    } {
                        surviving.insert(shape.object_id);
                    } else {
                        collapsed.push(shape);
                    }
                }
            }
            for shape in collapsed {
                if surviving.insert(shape.object_id) {
                    let film = if paste { "paste" } else { "solder mask" };
                    out.push(located(
                        finding(
                            "DRC_PROCESS_OPENING",
                            s.pcb.id,
                            vec![shape.object_id],
                            format!("{side} {film} expansion closes the entire land aperture"),
                        ),
                        shape.shape.center(),
                    ));
                }
            }
            if !paste {
                continue;
            }
            let mut marks: Vec<_> = paste_openings(s, shapes, bit, default)
                .into_iter()
                .map(|a| Mark::new(a.object_id, false, vec![a.shape], vec![]))
                .collect();
            marks.extend(
                crate::solder_mask::process_artwork(s, bit, true, None)
                    .into_iter()
                    .map(|p| Mark::path(p.id, false, &p.vertices, p.width, p.filled)),
            );
            marks.sort_by(|a, b| a.bounds[0].total_cmp(&b.bounds[0]));
            let mut seen = HashSet::new();
            for (i, a) in marks.iter().enumerate() {
                for b in &marks[i + 1..] {
                    if b.bounds[0] > a.bounds[2] {
                        break;
                    }
                    if a.owner == b.owner || b.bounds[1] > a.bounds[3] || b.bounds[3] < a.bounds[1]
                    {
                        continue;
                    }
                    let (distance, pos) = a.gap(b);
                    let ids = [a.owner.min(b.owner), a.owner.max(b.owner)];
                    if distance <= 0. && seen.insert(ids) {
                        out.push(located(
                            finding(
                                "DRC_PASTE_BRIDGE",
                                s.pcb.id,
                                ids.to_vec(),
                                format!("Touching {side} paste apertures"),
                            ),
                            pos,
                        ));
                    }
                }
            }
        }
    }
}

/// Compare whole apertures, including a filled path and its outline as a
/// single object. Distinct windows can belong to the same footprint.
pub(crate) fn check_plotted_paste(
    cam: crate::export::Cam,
    layer: &str,
    bit: u64,
    openings: &[crate::geometry::Copper],
    paths: &[eda_model::schematic::SymbolStroke],
) -> Result<(), crate::export::ExportError> {
    use crate::export::ExportError;
    let mut marks = Vec::with_capacity(openings.len() + paths.len());
    for a in openings.iter().filter(|a| a.layers & bit != 0) {
        let mark = |shape| Mark::new(a.object_id, false, vec![shape], vec![]);
        marks.push((mark(a.shape), mark(cam.paste_shape(a.shape)?)));
    }
    for p in paths {
        let points = p
            .vertices
            .iter()
            .map(|&v| cam.point(v.into()))
            .collect::<Result<Vec<_>, _>>()?;
        let width = if p.width > 0 {
            cam.size(p.width as f64)?
        } else {
            0
        };
        marks.push((
            Mark::path(p.id, false, &p.vertices, p.width, p.filled),
            Mark::path(p.id, false, &points, width, p.filled),
        ));
    }
    marks.sort_by(|a, b| a.1.bounds[0].total_cmp(&b.1.bounds[0]));
    for (i, (native, plot)) in marks.iter().enumerate() {
        for (other, next) in &marks[i + 1..] {
            if next.bounds[0] > plot.bounds[2] {
                break;
            }
            if next.bounds[1] > plot.bounds[3] || next.bounds[3] < plot.bounds[1] {
                continue;
            }
            if plot.contacts(next) && !native.contacts(other) {
                let side = if layer == "top_paste" {
                    "Top"
                } else {
                    "Bottom"
                };
                return Err(ExportError::Input(format!(
                    "{side} paste apertures touch after Gerber rounding. Increase precision or spacing."
                )));
            }
        }
    }
    Ok(())
}

/// Mask bridges are a manufacturing hazard, independent of copper shorts,
/// minimum printable web and paste. A shared window cannot connect nets.
fn bridges(
    s: &ProjectState,
    shapes: &[crate::geometry::Copper],
    bit: u64,
    expansion: i64,
    out: &mut Vec<Finding>,
) {
    if !s
        .footprints
        .footprints
        .iter()
        .any(|f| !f.mask_artwork.is_empty() || f.pads.iter().any(|p| p.custom.is_some()))
    {
        return;
    }
    let pads: HashMap<_, _> = s.pcb.pads.iter().map(|p| (p.id, p.component_id)).collect();
    let permitted: HashSet<_> = s
        .pcb
        .components
        .iter()
        .filter(|c| {
            s.pcb.board.allow_soldermask_bridges_in_footprints
                || s.footprints
                    .footprints
                    .iter()
                    .any(|f| f.id == c.footprint_id && f.details.allow_soldermask_bridges)
        })
        .map(|c| c.id)
        .collect();
    let mut metal = vec![];
    let mut nets = HashMap::new();
    for c in shapes.iter().filter(|c| c.layers & bit != 0) {
        nets.insert(c.object_id, c.net_id);
        metal.push(Mark::new(c.object_id, false, vec![c.shape], vec![]));
    }
    for r in crate::artwork::placed(s)
        .regions
        .into_iter()
        .filter(|r| r.bit == bit && !r.legend)
    {
        nets.insert(r.id, r.net);
        metal.push(Mark::path(r.id, false, &r.points, r.width, r.filled));
    }
    let mut windows: Vec<_> = crate::solder_mask::openings(s, shapes, bit, expansion)
        .into_iter()
        .map(|a| Mark::new(a.object_id, false, vec![a.shape], vec![]))
        .collect();
    windows.extend(
        crate::solder_mask::process_artwork(s, bit, false, None)
            .into_iter()
            .map(|p| Mark::path(p.id, false, &p.vertices, p.width, p.filled)),
    );
    let mut seen = HashSet::new();
    let mut report = |a, b, at| {
        if a == b || nets.get(&a) == nets.get(&b) {
            return;
        }
        if let Some(owner) = pads.get(&a)
            && pads.get(&b) == Some(owner)
            && permitted.contains(owner)
        {
            return;
        }
        let ids = [a.min(b), a.max(b)];
        if seen.insert(ids) {
            let side = if bit == 1 { "Top" } else { "Bottom" };
            out.push(located(
                finding(
                    "DRC_MASK_BRIDGE",
                    s.pcb.id,
                    ids.to_vec(),
                    format!("{side} solder mask aperture exposes copper on different nets"),
                ),
                at,
            ));
        }
    };
    let overlaps = |a: &Mark, b: &Mark| {
        a.bounds[2] >= b.bounds[0]
            && b.bounds[2] >= a.bounds[0]
            && a.bounds[3] >= b.bounds[1]
            && b.bounds[3] >= a.bounds[1]
            && a.contacts(b)
    };
    windows.sort_by(|a, b| a.bounds[0].total_cmp(&b.bounds[0]));
    metal.sort_by(|a, b| a.bounds[0].total_cmp(&b.bounds[0]));
    // Exposure belongs to the complete opening on this face. A drawing
    // between pad windows can bridge a gap without touching copper itself.
    let mut groups = crate::connectivity::DisjointSet::new(windows.len());
    for (i, w) in windows.iter().enumerate() {
        for (j, b) in windows
            .iter()
            .enumerate()
            .skip(i + 1)
            .take_while(|(_, b)| b.bounds[0] <= w.bounds[2])
        {
            if overlaps(w, b) {
                groups.join(i, j);
                // Direct pad-window contact still counts a floating pad.
                if pads.contains_key(&w.owner) && pads.contains_key(&b.owner) {
                    report(w.owner, b.owner, w.edges[0].center());
                }
            }
        }
    }
    let mut exposed = vec![Vec::new(); windows.len()];
    let mut active = Vec::<&Mark>::new();
    let mut next = 0;
    for (i, w) in windows.iter().enumerate() {
        while next < metal.len() && metal[next].bounds[0] <= w.bounds[2] {
            active.push(&metal[next]);
            next += 1;
        }
        active.retain(|m| m.bounds[2] >= w.bounds[0]);
        let Some(edge) = w.edges.first() else {
            continue;
        };
        let at = edge.center();
        let group = &mut exposed[groups.root(i)];
        for m in active.iter().filter(|m| overlaps(w, m)) {
            if pads.contains_key(&w.owner) {
                report(w.owner, m.owner, at);
            }
            // A floating pad seen through independent artwork has no net
            // to compare. Track assigned copper across any number of windows.
            if nets[&m.owner].is_some() && !group.contains(&m.owner) {
                for &other in group.iter() {
                    report(other, m.owner, at);
                }
                group.push(m.owner);
            }
        }
    }
}
