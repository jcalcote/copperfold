use super::*;
use crate::{
    checks::{self, physical, via},
    geometry,
};
use eda_model::{Point, Track, Via, stack::native_um};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lane {
    pub start: Id,
    pub end: Id,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Stop,
    Walk,
    Push,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bundle {
    pub lanes: Vec<Lane>,
    pub pair: Option<String>,
    pub layer: Layer,
    pub exit: Option<Layer>,
    pub width_um: Option<eda_model::Microns>,
    pub gap_um: Option<eda_model::Microns>,
    pub offset_um: i32,
    pub via_offset_um: i32,
    pub via_size: via::SizeMode,
    pub mode: Mode,
    pub replace: bool,
}
impl Default for Bundle {
    fn default() -> Self {
        Self {
            lanes: vec![],
            pair: None,
            layer: Layer::TopCopper,
            exit: None,
            width_um: None,
            gap_um: None,
            offset_um: 0,
            via_offset_um: 0,
            via_size: via::SizeMode::Preferred,
            mode: Mode::Stop,
            replace: false,
        }
    }
}
struct Path {
    net: Id,
    a: Point,
    b: Point,
}
fn endpoints(s: &ProjectState, b: &Bundle) -> Result<Vec<Path>> {
    if !(2..=32).contains(&b.lanes.len()) {
        return Err(invalid("Select two to 32 pad connections"));
    }
    let lands = geometry::lands(s);
    let pad = |id: Id, l: Layer| -> Result<(Id, Point)> {
        let n = s
            .pcb
            .pads
            .iter()
            .find(|p| p.id == id)
            .and_then(|p| p.net_id)
            .ok_or(invalid("Choose assigned component pads"))?;
        let at = lands
            .iter()
            .find(|x| x.object_id == id && x.layers & l.bit() != 0)
            .ok_or(invalid("Endpoint pad is unavailable on the selected layer"))?;
        Ok((n, at.anchor()))
    };
    let mut used = HashSet::new();
    let mut paths = vec![];
    for line in &b.lanes {
        let (net, a) = pad(line.start, b.layer)?;
        let (other, z) = pad(line.end, b.exit.unwrap_or(b.layer))?;
        if net != other || a == z || !used.insert(net) {
            return Err(invalid(
                "Choose distinct nets with matching source and destination pads",
            ));
        }
        paths.push(Path { net, a, b: z });
    }
    Ok(paths)
}
/// For point-to-point connections, a picked terminal or either member determines
/// the bank. A branching connection always needs explicit endpoints.
pub fn terminals(s: &ProjectState, n: Id, first: Option<Id>) -> Option<Lane> {
    let pads: Vec<_> = s.pcb.pads.iter().filter(|p| p.net_id == Some(n)).collect();
    let [a, b] = pads.as_slice() else { return None };
    let (a, b) = if first == Some(b.id) { (b, a) } else { (a, b) };
    Some(Lane {
        start: a.id,
        end: b.id,
    })
}
pub fn pair_lanes(s: &ProjectState, pair: &Pair, start: Option<Id>) -> Option<Vec<Lane>> {
    let mut lanes: Vec<_> = pair
        .nets()
        .iter()
        .map(|&n| terminals(s, n, start))
        .collect::<Option<_>>()?;
    let fixed = usize::from(start == Some(lanes[1].start));
    let lands = geometry::lands(s);
    let at = |id| lands.iter().find(|l| l.object_id == id).map(|l| l.anchor());
    let a = at(lanes[fixed].start)?;
    let distance = |p: Point| (a.x.abs_diff(p.x) as f64).hypot(a.y.abs_diff(p.y) as f64);
    let other = &mut lanes[1 - fixed];
    if distance(at(other.end)?) < distance(at(other.start)?) {
        std::mem::swap(&mut other.start, &mut other.end)
    }
    Some(lanes)
}
pub struct Section {
    pub width_nm: Option<i64>,
    pub width: i64,
    pub pitch: i64,
    pub minimum: i64,
}
fn section(
    s: &ProjectState,
    b: &Bundle,
    paths: &[Path],
    l: Layer,
    pair: Option<&Pair>,
) -> Result<Section> {
    if !s.pcb.board.signal(l) {
        return Err(invalid("Select a signal layer"));
    }
    let r = pair
        .map(|pair| effective(&s.pcb, &s.pcb.board.signals, pair, l))
        .unwrap_or_default();
    let mut width = 0;
    let rules = checks::constraints(s);
    let mut inherited = None;
    let mut gap = rules.copper_clearance;
    for path in paths {
        let base = physical::resolve(s, path.net, l.bit(), &rules);
        let target = crate::planning::route_width(&base.settings);
        if target >= width {
            if target > width {
                inherited = None;
            }
            width = target;
            let cells = base.sizes[0];
            inherited = inherited.max(cells[1].or(cells[0]).filter(|v| v.native() == target));
        }
        for other in paths.iter().filter(|p| p.net != path.net) {
            gap = physical::object_gap(
                &s.pcb,
                Some(path.net),
                Some(other.net),
                l.bit(),
                gap,
                || [physical::TRACK; 2],
            )
            .0;
        }
    }
    if let Some(v) = b.width_um.or(r.width_um) {
        width = v.native()
    } else {
        width = width
            .max(
                r.min_width_um
                    .unwrap_or(eda_model::Microns::whole(0))
                    .native(),
            )
            .min(
                r.max_width_um
                    .unwrap_or(eda_model::Microns::whole(100000))
                    .native(),
            )
    }
    let minimum = gap.max(
        r.min_gap_um
            .unwrap_or(eda_model::Microns::whole(0))
            .native(),
    );
    // Give diagonal breakouts room for roundoff and denser multi-lane banks.
    if paths.len() > 2 {
        gap = gap.max(native_um(350));
    }
    let space = b
        .gap_um
        .or(r.gap_um)
        .map(eda_model::Microns::native)
        .unwrap_or(
            (gap + 4)
                .max(
                    r.min_gap_um
                        .unwrap_or(eda_model::Microns::whole(0))
                        .native(),
                )
                .min(
                    r.max_gap_um
                        .unwrap_or(eda_model::Microns::whole(100000))
                        .native(),
                ),
        );
    let selected_width = b.width_um.or(r.width_um);
    let selected_gap = b.gap_um.or(r.gap_um);
    let outside = |actual: Option<eda_model::Microns>,
                   min: Option<eda_model::Microns>,
                   max: Option<eda_model::Microns>| {
        actual.is_some_and(|v| Some(v) < min || max.is_some_and(|m| v > m))
    };
    if width <= 0
        || outside(selected_width, r.min_width_um, r.max_width_um)
        || outside(selected_gap, r.min_gap_um, r.max_gap_um)
        || space <= 0
        || space < minimum
        || r.min_width_um.is_some_and(|w| w.native() > width)
        || r.max_width_um.is_some_and(|w| w.native() < width)
        || r.min_gap_um.is_some_and(|x| x.native() > space)
        || r.max_gap_um.is_some_and(|x| x.native() < space)
    {
        return Err(invalid(
            "Requested width or gap conflicts with pair rules or clearance",
        ));
    }
    Ok(Section {
        width_nm: b
            .width_um
            .or(r.width_um)
            .or(r.min_width_um.filter(|n| n.native() == width))
            .or(r.max_width_um.filter(|n| n.native() == width))
            .or(inherited.filter(|n| n.native() == width))
            .map(|v| v.nm() as i64),
        width,
        pitch: width
            + space
            + if pair.is_none() && space == minimum {
                4
            } else {
                0
            },
        minimum,
    })
}
/// Resolved dimensions in native units for a bank preview.
pub fn dimensions(s: &ProjectState, b: &Bundle) -> Result<Section> {
    let paths = endpoints(s, b)?;
    let pair = s
        .pcb
        .board
        .signals
        .pairs
        .iter()
        .find(|p| Some(&p.name) == b.pair.as_ref());
    section(s, b, &paths, b.layer, pair)
}
fn replace(s: &mut ProjectState, paths: &[Path], enabled: bool) -> Result<()> {
    for p in paths {
        let count = s.pcb.tracks.iter().filter(|t| t.net_id == p.net).count();
        let holes = s.pcb.vias.iter().filter(|v| v.net_id == p.net).count();
        if count == 0 && holes == 0 {
            continue;
        }
        if !enabled {
            return Err(invalid(
                "Existing routing on a lane. Review replacement or unroute it first",
            ));
        }
        if count != holes + 1
            || holes > 1
            || terminals(s, p.net, None).is_none()
            || s.pcb.tracks.iter().any(|t| t.net_id == p.net && t.locked)
            || s.pcb.vias.iter().any(|v| v.net_id == p.net && v.locked)
            || s.pcb
                .board
                .primitives
                .iter()
                .any(|o| o.net_id == Some(p.net))
            || s.pcb
                .board
                .fixed_copper
                .iter()
                .any(|o| o.net_id == Some(p.net))
        {
            return Err(invalid(
                "Replace only unlocked point-to-point lanes without branches or fixed copper",
            ));
        }
        let mut ends = vec![p.a, p.b];
        for v in s.pcb.vias.iter().filter(|v| v.net_id == p.net) {
            ends.extend([v.position; 2]);
        }
        for t in s.pcb.tracks.iter().filter(|t| t.net_id == p.net) {
            if let Some(v) = s.pcb.vias.iter().find(|v| v.net_id == p.net)
                && (t.vertices.first() == Some(&v.position))
                    == (t.vertices.last() == Some(&v.position))
            {
                return Err(invalid("Each leg must terminate at the shared via"));
            }
            for end in [t.vertices.first(), t.vertices.last()] {
                let index = ends
                    .iter()
                    .position(|x| Some(x) == end)
                    .ok_or(invalid("An existing route has unrelated endpoints"))?;
                ends.swap_remove(index);
            }
        }
        if !ends.is_empty()
            || s.pcb
                .vias
                .iter()
                .any(|v| v.net_id == p.net && v.testpoints.contains(&true))
        {
            return Err(invalid(
                "Only complete lanes without via testpoints can be replaced",
            ));
        }
        s.pcb.tracks.retain(|t| t.net_id != p.net);
        s.pcb.vias.retain(|v| v.net_id != p.net);
    }
    Ok(())
}
fn point(x: i64, y: i64) -> Point {
    Point::new(x, y)
}
// For a bank of parallel 45° corners the longitudinal miter correction is
// tan(22.5°) times the lane offset. Keep normal separation around both elbows.
fn spine(
    a: Point,
    b: Point,
    y: i64,
    offset: i64,
    margin: i64,
    levels: [i64; 2],
    bounds: [i64; 2],
) -> Result<Vec<Point>> {
    let [left, right] = levels;
    let miter = |d: i64| {
        ((std::f64::consts::SQRT_2 - 1.) * offset as f64 * d.signum() as f64).round() as i64
    };
    let x = bounds[0] - miter(y - left);
    let z = bounds[1] - miter(right - y);
    let mut v = vec![a];
    if left != a.y {
        v.extend([
            point(a.x + margin, a.y),
            point(a.x + margin + (left - a.y).abs(), left),
        ])
    }
    if left != y {
        v.extend([point(x, left), point(x + (y - left).abs(), y)])
    }
    if right != y {
        v.extend([point(z - (right - y).abs(), y), point(z, right)])
    }
    if right != b.y {
        v.extend([
            point(b.x - margin - (right - b.y).abs(), right),
            point(b.x - margin, b.y),
        ])
    }
    v.push(b);
    if v.windows(2).any(|w| w[0].x >= w[1].x) {
        return Err(invalid(
            "Insufficient length for the requested breakout or offset",
        ));
    }
    Ok(v)
}
fn attempt(s: &mut ProjectState, b: &Bundle, shift: i64) -> Result<Vec<Id>> {
    let mut paths = endpoints(s, b)?;
    let pair = if let Some(name) = &b.pair {
        let p = s
            .pcb
            .board
            .signals
            .pairs
            .iter()
            .find(|p| &p.name == name)
            .ok_or(invalid("Unknown differential pair"))?;
        if paths.len() != 2 || paths.iter().any(|x| !p.nets().contains(&x.net)) {
            return Err(invalid("Both polarities must belong to the selected pair"));
        }
        Some(p)
    } else {
        None
    };
    let initial = section(s, b, &paths, b.layer, pair)?;
    let exit = b.exit.filter(|&l| l != b.layer);
    let last = section(s, b, &paths, exit.unwrap_or(b.layer), pair)?;
    let before = s.clone();
    replace(s, &paths, b.replace)?;
    let clean = s.clone();
    let x = paths[0].b.x - paths[0].a.x;
    let y = paths[0].b.y - paths[0].a.y;
    let vertical = y.abs() > x.abs();
    let sign = if vertical { y.signum() } else { x.signum() };
    let local = |p: Point| {
        if vertical {
            point(sign * p.y, p.x)
        } else {
            point(sign * p.x, p.y)
        }
    };
    let world = |p: Point| {
        if vertical {
            point(p.y, sign * p.x)
        } else {
            point(sign * p.x, p.y)
        }
    };
    for p in &mut paths {
        p.a = local(p.a);
        p.b = local(p.b)
    }
    paths.sort_by_key(|p| p.a.y);
    if paths
        .windows(2)
        .any(|w| w[0].a.y >= w[1].a.y || w[0].b.y >= w[1].b.y)
    {
        return Err(invalid(
            "Crossed lane order or polarity. Choose matching parallel pad banks",
        ));
    }
    let n = paths.len() as i64;
    let offset = |i: usize, pitch: i64| (2 * i as i64 + 1 - n) * pitch / 2;
    let center =
        (paths[0].a.y + paths.last().unwrap().a.y + paths[0].b.y + paths.last().unwrap().b.y) / 4
            + shift;
    let min = paths.iter().map(|p| p.a.x).max().unwrap();
    let max = paths.iter().map(|p| p.b.x).min().unwrap();
    let middle = (min + max) / 2
        + native_um(b.via_offset_um.unsigned_abs()) * i64::from(b.via_offset_um.signum());
    if exit.is_some() && !(min..max).contains(&middle) {
        return Err(invalid("Place the via bank between pad banks"));
    }
    let mut holes = vec![];
    let mut via_pitch = initial.pitch.max(last.pitch);
    if let Some(l) = exit {
        let mask = s.pcb.board.transition(b.layer, l);
        for p in &paths {
            let source = physical::via_effective(s, p.net, mask);
            let (d, h) = via::precise_size(&source, initial.width.max(last.width), b.via_size)?;
            let (diameter, drill) = (d.native(), h.native());
            let r = source.settings;
            via_pitch = via_pitch
                .max(diameter + r.copper_clearance + 2)
                .max(drill + r.hole_clearance.unwrap_or(0) + 2);
            holes.push(Via {
                protection: eda_model::pcb::ViaProtection::inherited(),
                diameter_nm: Some(d.nm() as i64),
                drill_nm: Some(h.nm() as i64),
                micro: None,
                id: Id::new_v4(),
                net_id: p.net,
                layer_mask: mask,
                position: Point::default(),
                diameter,
                drill,
                locked: false,
                tented: s.pcb.board.via_tenting,
                testpoints: [false; 4],
            });
        }
    }
    let mut ids = vec![];
    let margin = native_um(400) + offset(paths.len() - 1, via_pitch) / 2;
    let left = (paths[0].a.y + paths.last().unwrap().a.y) / 2;
    let right = (paths[0].b.y + paths.last().unwrap().b.y) / 2;
    let bounds = [
        min + 2 * margin
            + paths
                .iter()
                .enumerate()
                .map(|(i, p)| (left + offset(i, initial.pitch) - p.a.y).abs())
                .max()
                .unwrap(),
        max - 2 * margin
            - paths
                .iter()
                .enumerate()
                .map(|(i, p)| (right + offset(i, last.pitch) - p.b.y).abs())
                .max()
                .unwrap(),
    ];
    for (i, p) in paths.iter().enumerate() {
        let mut leg = |a: Point, z: Point, sec: &Section, layer: Layer| -> Result<()> {
            let o = offset(i, sec.pitch);
            let vertices = spine(
                a,
                z,
                center + o,
                o,
                margin,
                [
                    if a == p.a { left + o } else { center + o },
                    if z == p.b { right + o } else { center + o },
                ],
                bounds,
            )?
            .into_iter()
            .map(world)
            .collect();
            let id = Id::new_v4();
            ids.push(id);
            s.pcb.tracks.push(Track {
                width_nm: sec.width_nm,
                id,
                layer,
                width: sec.width,
                vertices,
                net_id: p.net,
                locked: false,
            });
            Ok(())
        };
        if let Some(l) = exit {
            let mid = point(middle, center + offset(i, via_pitch));
            leg(p.a, mid, &initial, b.layer)?;
            leg(mid, p.b, &last, l)?;
            holes[i].position = world(mid);
        } else {
            leg(p.a, p.b, &initial, b.layer)?
        }
    }
    ids.extend(holes.iter().map(|v| v.id));
    s.pcb.vias.extend(holes);
    if b.mode == Mode::Push {
        let pushed = crate::shove::settle_route(s, &ids, true)?;
        ids.extend(pushed)
    }
    crate::route_nodes::validate(&clean, s, &ids)?;
    physical::guard(s, &ids)?;
    if !s.pcb.valid_stack() {
        return Err(invalid("Invalid layer transition"));
    }
    if let Some(f) = checks::drc(s).iter().find(|f| {
        f.object_ids.iter().any(|id| ids.contains(id))
            && matches!(
                f.rule_id.as_str(),
                "DRC_TRACK_WIDTH"
                    | "DRC_TRACK_WIDTH_MAX"
                    | "DRC_DIFFERENTIAL_PAIR"
                    | "DRC_OUTSIDE_BOARD"
                    | "DRC_BOARD_EDGE"
                    | "DRC_MIN_HOLE_SIZE"
                    | "DRC_MAX_HOLE_SIZE"
                    | "DRC_DRILL_COPPER"
                    | "DRC_CLEARANCE"
                    | "DRC_BOARD_KEEPOUT"
                    | "DRC_FOOTPRINT_KEEPOUT"
                    | "DRC_POLYGON_CLEARANCE"
                    | "DRC_VIA_LAMINATION"
                    | "DRC_ROUTING_VIA_STYLE"
                    | "DRC_HOLE_CLEARANCE"
                    | "DRC_ANNULAR_RING"
            )
    }) {
        return Err(invalid(&f.explanation));
    }
    ids.extend(
        before
            .pcb
            .tracks
            .iter()
            .filter(|t| paths.iter().any(|p| p.net == t.net_id))
            .map(|t| t.id),
    );
    ids.extend(
        before
            .pcb
            .vias
            .iter()
            .filter(|v| paths.iter().any(|p| p.net == v.net_id))
            .map(|v| v.id),
    );
    Ok(ids)
}
pub(super) fn install(s: &mut ProjectState, b: &Bundle) -> Result<Vec<Id>> {
    let shift = native_um(b.offset_um.unsigned_abs()) * i64::from(b.offset_um.signum());
    if b.mode != Mode::Walk {
        return attempt(s, b, shift);
    }
    let mut last = EngineError::InvalidGeometry;
    for step in 0u32..=24 {
        let delta = native_um(step.div_ceil(2) * 500) * if step % 2 == 0 { 1 } else { -1 };
        let mut trial = s.clone();
        match attempt(&mut trial, b, shift + delta) {
            Ok(ids) => {
                *s = trial;
                return Ok(ids);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}
