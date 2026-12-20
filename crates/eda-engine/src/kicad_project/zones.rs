//! Refill editable zones. Generated teardrops alone use the final clipped contour.
use super::*;
use eda_model::{
    Point,
    pcb::{Connect, Hatch, Polygon, PourMode, PourPlan, Zone},
    primitive::{Face, Kind, Primitive},
};

pub(super) fn face(l: Layer) -> Face {
    match l {
        Layer::TopCopper => Face::Top,
        Layer::BottomCopper => Face::Bottom,
        Layer::Inner(n) => Face::Inner(n),
        _ => unreachable!("copper layers only"),
    }
}

fn layers(z: &Node, b: &eda_model::Board) -> Result<Vec<Layer>> {
    let mut out = Vec::new();
    let mut add = |key: &str| -> Result<()> {
        let ls = match key {
            "*.Cu" => b.layers(),
            "F&B.Cu" => vec![Layer::TopCopper, Layer::BottomCopper],
            _ => vec![copper_layer(key).with_context(|| format!("Unsupported zone layer {key}"))?],
        };
        for l in ls {
            ensure!(b.layers().contains(&l), "Zone outside layer stack");
            if !out.contains(&l) {
                out.push(l)
            }
        }
        Ok(())
    };
    if let Ok(ls) = z.one("layers") {
        for i in 1..ls.items().len() {
            add(ls.atom(i)?)?
        }
    } else {
        add(z.value("layer")?)?
    }
    ensure!(!out.is_empty(), "Empty zone layer list");
    Ok(out)
}
fn mm(v: f64) -> Result<i64> {
    ensure!(
        v.is_finite() && v.abs() < 100000.,
        "Invalid zone coordinate or dimension"
    );
    Ok((v / 0.00000254).round() as i64)
}
fn dim(n: &Node, key: &str) -> Result<i64> {
    mm(n.value(key)?.parse()?)
}
fn hatch(fill: &Node, p: &mut Polygon, notices: &mut BTreeSet<String>) -> Result<()> {
    if fill.children("mode").next().is_none() {
        return Ok(());
    }
    match fill.value("mode")? {
        "solid" => return Ok(()),
        "hatch" => (),
        s => bail!("Unsupported zone fill {s}"),
    }
    let angle = fill
        .value("hatch_orientation")
        .unwrap_or("0")
        .parse::<f64>()?
        .rem_euclid(90.);
    let pattern = &mut p.pattern;
    pattern.mode = PourMode::Hatched;
    pattern.hatch = if angle == 0. {
        Hatch::Grid90
    } else if angle == 45. {
        Hatch::Grid45
    } else {
        bail!("Hatch angle {angle}° requires review. Supported grids use multiples of 45°")
    };
    let gap = dim(fill, "hatch_gap")?;
    pattern.track_width = dim(fill, "hatch_thickness")?;
    ensure!(
        gap > 0 && pattern.track_width > 0,
        "Hatch gap and thickness must be positive"
    );
    pattern.grid_size = gap + pattern.track_width;
    if let Some(e) = p.pattern_error() {
        bail!("{e}")
    }
    notices.insert("Hatched copper regenerated from line width, gap and orientation. Review grid origin, borders, thermal connections and corner smoothing.".into());
    Ok(())
}
pub(super) fn read(
    z: &Node,
    (left, bottom): (f64, f64),
    board: &eda_model::Board,
    (names, table): (&BTreeMap<String, Id>, &BTreeMap<&str, &str>),
    plan: &mut PourPlan,
    (keepouts, drops): (&mut Vec<Primitive>, &mut Vec<eda_model::pcb::FixedCopper>),
    notices: &mut BTreeSet<String>,
) -> Result<()> {
    let layers = layers(z, board)?;
    let mut contours = z.children("polygon");
    let boundary = contours.next().context("Missing zone boundary")?;
    for inner in contours {
        let pts = inner.one("pts")?;
        ensure!(
            pts.items().len() == 2,
            "Zone with multiple contours requires review"
        );
        let p = pts.one("xy")?;
        layout::xy(p)?;
        notices.insert(format!("Zone {}: ignored zero-area single-point contour at ({}, {}) mm. Check missing cutouts before release.",z.value("uuid")?,p.atom(1)?,p.atom(2)?));
    }
    let drop = z
        .children("attr")
        .any(|attr| attr.children("teardrop").next().is_some());
    let contour = if drop {
        ensure!(
            layers.len() == 1
                && z.children("filled_polygon").count() == 1
                && z.children("keepout").next().is_none(),
            "Teardrop requires one saved copper contour. Refill the source PCB first"
        );
        let fill = z.one("filled_polygon")?;
        ensure!(
            copper_layer(fill.value("layer")?) == Some(layers[0]),
            "Teardrop layer mismatch"
        );
        fill
    } else {
        boundary
    };
    let pts = contour.one("pts")?;
    let mut vertices = vec![];
    for xy in &pts.items()[1..] {
        ensure!(xy.atom(0)? == "xy", "Curved zone boundary requires review");
        vertices.push(Point::new(
            mm(xy.atom(1)?.parse::<f64>()? - left)?,
            mm(bottom - xy.atom(2)?.parse::<f64>()?)?,
        ));
    }
    if vertices.len() > 1 && vertices.first() == vertices.last() {
        vertices.pop();
    }
    ensure!(
        crate::board_shape::valid_outline(&vertices),
        "Invalid zone outline"
    );
    if let Some(k) = z.children("keepout").next() {
        let blocked = |key: &str| -> Result<bool> {
            if k.children(key).next().is_none() {
                return Ok(false);
            }
            match k.value(key)? {
                "allowed" => Ok(false),
                "not_allowed" => Ok(true),
                _ => bail!("Invalid keepout setting {key}"),
            }
        };
        let pads = blocked("pads")?;
        let restrictions = [
            blocked("tracks")?,
            blocked("vias")?,
            pads,
            pads,
            blocked("copperpour")?,
        ];
        if blocked("footprints")? {
            notices.insert(format!("Rule area {} prohibits footprint placement. Review manually, only its copper restrictions transfer.",z.value("name").unwrap_or("(unnamed)")));
        }
        if !restrictions.contains(&true) {
            if !z
                .children("placement")
                .any(|p| p.value("enabled").ok() == Some("yes"))
            {
                notices.insert("Skipped a rule area without native copper restrictions.".into());
            }
            return Ok(());
        }
        for l in layers {
            let k = Primitive {
                id: Id::new_v4(),
                kind: Kind::KeepoutRegion,
                face: face(l),
                locked: layout::copper_locked(z)?,
                points: vertices.clone(),
                width: 1,
                restrictions,
                ..Default::default()
            };
            ensure!(k.valid(), "Invalid board keepout");
            keepouts.push(k);
        }
        return Ok(());
    }
    let key = if z.children("net").next().is_some() {
        let key = z.scalar("net")?;
        ensure!(
            table.is_empty() || table.contains_key(key),
            "Unknown zone net ID {key}"
        );
        key
    } else {
        z.scalar("net_name")?
    };
    let name = table.get(key).copied().unwrap_or(key);
    if z.children("net_name").next().is_some() {
        let declared = z.scalar("net_name")?;
        ensure!(declared == name, "Zone name and net ID disagree");
    }
    let net = *names
        .get(name)
        .with_context(|| format!("Unknown zone net {name}"))?;
    if drop {
        let item = eda_model::pcb::FixedCopper {
            id: Id::new_v4(),
            net_id: Some(net),
            layer: layers[0],
            kind: eda_model::pcb::CopperKind::Teardrop,
            locked: layout::copper_locked(z)?,
            vertices,
        };
        ensure!(item.valid_geometry(), "Invalid teardrop contour");
        drops.push(item);
        notices.insert("Saved KiCad teardrops imported as fixed copper. Verify and adjust after routing edits.".into());
        return Ok(());
    }
    let cp = z.one("connect_pads")?;
    let fill = z.one("fill")?;
    if layout::copper_locked(z)? {
        notices.insert("Polygon edit locks require manual review.".into());
    }
    for layer in layers {
        let mut p = Polygon::new(layer, Zone::Pour(net), vertices.clone());
        p.name = z.value("name").unwrap_or(name).into();
        p.priority = z.value("priority").unwrap_or("0").parse()?;
        p.pads = match cp.atom(1).ok() {
            Some("thru_hole_only") => {
                p.surface = Some(Connect::Direct);
                Connect::Thermal
            }
            Some("yes") => Connect::Direct,
            Some("no") => Connect::None,
            None => Connect::Thermal,
            _ => bail!("Unsupported pad connection"),
        };
        p.clearance = dim(cp, "clearance")?;
        p.neck = dim(z, "min_thickness")?;
        hatch(fill, &mut p, notices)?;
        if p.pattern.mode == PourMode::Solid {
            p.kicad_thermals = true;
            notices.insert("Solid zones cap orthogonal rectangular SMT spokes to each pad edge and omit arms ending inside neighboring reliefs. Other shapes, angles and explicit component overrides use native widths. Review regenerated thermals and side connections.".into());
        }
        p.gap = dim(fill, "thermal_gap")?;
        p.width = dim(fill, "thermal_bridge_width")?;
        match fill.value("island_removal_mode").unwrap_or("0") {
            "0" => (),
            "1" => p.remove_dead = false,
            "2" => {
                p.remove_dead = false;
                p.min_area = (fill.value("island_area_min")?.parse::<f64>()?
                    / 0.00000254f64.powi(2))
                .round() as i64;
            }
            _ => bail!("Unsupported island setting"),
        }
        plan.polygons.push(p);
    }
    Ok(())
}
