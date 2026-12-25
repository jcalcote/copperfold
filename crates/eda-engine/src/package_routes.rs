//! Explicit dogbones, thermal arrays and parallel shields. Never silently skip a pad.
use crate::{
    EngineError,
    checks::{physical, via},
    geometry::{self, Shape},
    placement::Action,
};
use eda_model::{Id, Layer, Point, ProjectState, Track, Via, stack::native_um};
type Result<T> = std::result::Result<T, EngineError>;
fn fail(t: &'static str) -> EngineError {
    EngineError::SlideBlocked(t)
}
fn width(s: &ProjectState, n: Id, l: Layer) -> i64 {
    let r = physical::settings(s, n, l.bit());
    crate::planning::route_width(&r)
}
fn track(s: &mut ProjectState, n: Id, l: Layer, a: Point, b: Point) -> Result<Id> {
    let w = width(s, n, l);
    if a == b
        || s.pcb
            .tracks
            .iter()
            .any(|t| t.layer == l && (t.vertices == [a, b] || t.vertices == [b, a]))
    {
        return Err(fail("Empty or duplicate route"));
    }
    let id = Id::new_v4();
    s.pcb.tracks.push(Track {
        width_nm: None,
        locked: false,
        id,
        net_id: n,
        layer: l,
        width: w,
        vertices: vec![a, b],
    });
    Ok(id)
}
fn hole(s: &mut ProjectState, n: Id, p: Point, l: Layer, dest: Layer) -> Result<Id> {
    let b = &s.pcb.board;
    let layer_mask = b.transition(l, dest);
    let source = physical::via_effective(s, n, layer_mask);
    let (d, h) = via::precise_size(&source, width(s, n, l), via::SizeMode::Preferred)?;
    let (diameter, drill) = (d.native(), h.native());
    let r = source.settings;
    via::validate_span(s, layer_mask, &r, diameter, drill)?;
    if s.pcb.vias.iter().any(|v| v.position == p) {
        return Err(fail("Via already present"));
    }
    let id = Id::new_v4();
    s.pcb.vias.push(Via {
        protection: eda_model::pcb::ViaProtection::inherited(),
        diameter_nm: Some(d.nm() as i64),
        drill_nm: Some(h.nm() as i64),
        micro: None,
        locked: false,
        id,
        net_id: n,
        testpoints: [false; 4],
        tented: b.via_tenting,
        position: p,
        diameter,
        drill,
        layer_mask,
    });
    Ok(id)
}
fn land(s: &ProjectState, id: Id) -> Result<(Id, Point, Layer, Shape)> {
    let pad = s
        .pcb
        .pads
        .iter()
        .find(|p| p.id == id)
        .ok_or(fail("Choose a component pad"))?;
    let def = s
        .footprints
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .find(|d| d.id == pad.footprint_pad_id)
        .ok_or(fail("Missing library pad"))?;
    if def.drill != 0 || !matches!(def.layer_mask, 1 | 2) {
        return Err(fail("Choose a surface pad"));
    }
    let x = geometry::lands(s)
        .into_iter()
        .find(|x| x.object_id == id)
        .ok_or(fail("Choose a component pad"))?;
    let layer = match x.layers {
        1 => Layer::TopCopper,
        2 => Layer::BottomCopper,
        _ => return Err(fail("Choose a surface pad")),
    };
    Ok((
        x.net_id.ok_or(fail("Assign a pad net first"))?,
        x.anchor(),
        layer,
        x.shape,
    ))
}
pub(crate) fn generate(s: &mut ProjectState, action: &Action) -> Result<Vec<Id>> {
    let mut ids = vec![];
    match action {
        Action::Fanout {
            pads,
            dx_um,
            dy_um,
            layer,
            run_um,
            horizontal,
            exact_span,
        } => {
            let x = native_um(dx_um.unsigned_abs()) * i64::from(dx_um.signum());
            let y = native_um(dy_um.unsigned_abs()) * i64::from(dy_um.signum());
            if pads.is_empty()
                || pads.len() > 512
                || !s.pcb.board.signal(*layer)
                || (x == 0 && y == 0)
                || (x != 0 && y != 0 && x.abs() != y.abs())
            {
                return Err(fail(
                    "Select surface pads, a signal layer and a 45° or axial offset",
                ));
            }
            let mut package = None;
            for &pad in pads {
                let part = s
                    .pcb
                    .pads
                    .iter()
                    .find(|p| p.id == pad)
                    .ok_or(fail("Choose a component pad"))?
                    .component_id;
                if package.replace(part).is_some_and(|id| id != part) {
                    return Err(fail("Fan out one component at a time"));
                }
                if *run_um > 0 && (if *horizontal { x } else { y }) == 0 {
                    return Err(fail("Set an offset along the selected escape axis"));
                }

                let (n, a, l, _) = land(s, pad)?;
                if l == *layer {
                    return Err(fail("Choose another signal layer"));
                }
                if *exact_span
                    && s.pcb.board.span(l, *layer) != Some(s.pcb.board.transition(l, *layer))
                {
                    return Err(fail("Define this via span in Layer Stack Manager first"));
                }
                let p = Point::new(a.x + x, a.y + y);
                ids.push(track(s, n, l, a, p)?);
                ids.push(hole(s, n, p, l, *layer)?);
                if *run_um > 0 {
                    let d = native_um(*run_um);
                    let q = if *horizontal {
                        Point::new(p.x + x.signum() * d, p.y)
                    } else {
                        Point::new(p.x, p.y + y.signum() * d)
                    };
                    ids.push(track(s, n, *layer, p, q)?);
                }
            }
        }
        Action::Thermal {
            pad,
            rows,
            columns,
            pitch_um,
        } => {
            let (n, p, l, shape) = land(s, *pad)?;
            let Shape::Rect(a, b) = shape else {
                return Err(fail("Choose a rectangular exposed pad"));
            };
            if *rows == 0 || *columns == 0 || *rows > 32 || *columns > 32 || *pitch_um == 0 {
                return Err(fail("Choose 1–32 rows and columns and a positive pitch"));
            }
            let pitch = native_um(*pitch_um);
            let offset = |i: u8, count: u8| (2 * i64::from(i) + 1 - i64::from(count)) * pitch / 2;
            for i in 0..*rows {
                for j in 0..*columns {
                    let q = Point::new(p.x + offset(j, *columns), p.y + offset(i, *rows));
                    ids.push(hole(
                        s,
                        n,
                        q,
                        l,
                        if l == Layer::TopCopper {
                            Layer::BottomCopper
                        } else {
                            Layer::TopCopper
                        },
                    )?);
                    let r = geometry::via_land_diameter(&s.pcb.board, s.pcb.vias.last().unwrap(), l)
                        as f64
                        / 2.;
                    if (q.x as f64) - r < a.x
                        || (q.y as f64) - r < a.y
                        || q.x as f64 + r > b.x
                        || q.y as f64 + r > b.y
                    {
                        return Err(fail("Thermal array extends beyond exposed pad"));
                    }
                }
            }
        }
        Action::Shield {
            track_id,
            segment,
            net,
            offset_um,
            pitch_um,
            both,
        } => {
            let t = s
                .pcb
                .tracks
                .iter()
                .find(|t| t.id == *track_id)
                .ok_or(fail("Choose a track"))?;
            let edge = t
                .vertices
                .windows(2)
                .nth(*segment)
                .ok_or(fail("Choose a valid segment"))?;
            let (a, b, l) = (edge[0], edge[1], t.layer);
            let (x, y) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
            let len = x.hypot(y);
            let count = if *pitch_um == 0 {
                1
            } else {
                (len / native_um(*pitch_um) as f64).ceil() as usize
            };
            if len == 0.
                || count == 0
                || count > 512
                || *offset_um == 0
                || *net == t.net_id
                || !s.pcb.nets.iter().any(|n| n.id == *net)
            {
                return Err(fail(
                    "Choose a separate shield net, offset and pitch for 1–512 intervals",
                ));
            }
            for side in [1., -1.].into_iter().take(if *both { 2 } else { 1 }) {
                let d = side * native_um(*offset_um) as f64 / len;
                let shift = |p: Point| {
                    Point::new(p.x - (y * d).round() as i64, p.y + (x * d).round() as i64)
                };
                let start = shift(a);
                ids.push(track(s, *net, l, start, shift(b))?);
                if *pitch_um == 0 {
                    continue;
                }
                for i in 0..=count {
                    let f = i as f64 / count as f64;
                    let p = Point::new(
                        start.x + (x * f).round() as i64,
                        start.y + (y * f).round() as i64,
                    );
                    ids.push(hole(s, *net, p, Layer::TopCopper, Layer::BottomCopper)?);
                }
            }
        }
        _ => return Err(EngineError::InvalidGeometry),
    }
    Ok(ids)
}
