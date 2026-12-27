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
            ensure!(!out.contains(&l), "Duplicate zone layer {key}");
            out.push(l);
        }
        Ok(())
    };
    ensure!(
        z.children("layer").count() + z.children("layers").count() == 1,
        "Ambiguous zone layers"
    );
    if z.children("layers").next().is_some() {
        let ls = z.one("layers")?;
        for i in 1..ls.items().len() {
            add(ls.atom(i)?)?
        }
    } else {
        add(z.scalar("layer")?)?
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
    let v = n.scalar(key)?.parse::<f64>()?;
    let native = mm(v)?;
    ensure!(
        v >= 0. && (v == 0. || native > 0),
        "Negative or unrepresentable {key}"
    );
    Ok(native)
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
    let angle = optional(fill, "hatch_orientation", "0")?
        .parse::<f64>()?
        .rem_euclid(if p.kicad.is_some() { 360. } else { 90. });
    ensure!(angle.is_finite(), "Hatch angle must be finite");
    let pattern = &mut p.pattern;
    pattern.automatic_links = false;
    pattern.mode = PourMode::Hatched;
    pattern.hatch = if angle == 0. {
        Hatch::Grid90
    } else if angle == 45. {
        Hatch::Grid45
    } else if p.kicad.is_some() {
        Hatch::Angled((angle * 1e6).round() as i32)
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
    notices.insert("Hatched copper regenerated from line width, gap and orientation. Review the inside border, corner smoothing and pad connections. Source hole filtering is inactive.".into());
    Ok(())
}
fn optional<'a>(node: &'a Node, key: &str, default: &'a str) -> Result<&'a str> {
    if node.children(key).next().is_some() {
        node.scalar(key)
    } else {
        Ok(default)
    }
}
fn points(node: &Node, left: f64, bottom: f64) -> Result<Vec<Point>> {
    let pts = node.one("pts")?;
    let mut vertices = Vec::new();
    for xy in &pts.items()[1..] {
        ensure!(
            xy.atom(0)? == "xy" && xy.items().len() == 3,
            "Malformed or curved zone boundary"
        );
        vertices.push(Point::new(
            mm(xy.atom(1)?.parse::<f64>()? - left)?,
            mm(bottom - xy.atom(2)?.parse::<f64>()?)?,
        ));
    }
    if vertices.len() > 1 && vertices.first() == vertices.last() {
        vertices.pop();
    }
    Ok(vertices)
}
pub(super) type Saved = Vec<(Id, Vec<Vec<Point>>)>;
#[derive(Default)]
pub(super) struct Objects {
    pub keepouts: Vec<Primitive>,
    pub drops: Vec<eda_model::pcb::FixedCopper>,
    pub cache: Saved,
    pub overlay: bool,
    pub implicit_no_net: bool,
    pub max_error_nm: Option<u32>,
}
/// Compare metal, not vertex counts. Saved paths can contain doubled-back
/// bridges encoding holes, so normalize winding and union them first.
pub(super) fn compare(s: &eda_model::ProjectState, cache: &Saved, notes: &mut BTreeSet<String>) {
    use i_overlay::{
        core::{fill_rule::FillRule, overlay_rule::OverlayRule},
        float::single::SingleFloatOverlay,
    };
    if cache.is_empty() {
        return;
    }
    let filled = crate::pours::fill(s);
    for (id, paths) in cache {
        let z = s
            .pcb
            .board
            .pours
            .polygons
            .iter()
            .find(|p| p.id == *id)
            .unwrap();
        let label = format!("{} · {:?} · priority {}", z.name, z.layer, z.priority);
        let live: Vec<_> = filled
            .iter()
            .filter(|i| i.polygon == *id)
            .map(|i| i.contours.clone())
            .collect();
        if paths.is_empty() {
            notes.insert(format!(
                "{label} · No cached copper. {}",
                if z.shelved {
                    "Unfilled zone imported shelved."
                } else if live.is_empty() {
                    "Repour also empty."
                } else {
                    "Review regenerated fill."
                }
            ));
            continue;
        }
        let saved: Vec<_> = paths
            .iter()
            .map(|path| {
                let mut p: Vec<_> = path.iter().map(|v| [v.x as f64, v.y as f64]).collect();
                if crate::pours::area(&p) < 0. {
                    p.reverse();
                }
                p
            })
            .collect();
        let changes = saved.overlay(&live, OverlayRule::Xor, FillRule::NonZero);
        let diff = changes
            .iter()
            .map(|area| area.iter().map(crate::pours::area).sum::<f64>().abs())
            .sum::<f64>()
            * 0.00000254f64.powi(2);
        if diff > 0. {
            notes.insert(format!("{label} · Saved vs regenerated copper differs by {diff:.6} mm² (symmetric difference). Check contacts, clearance and island policy against a fresh source refill. Saved copper may be stale."));
        }
    }
}
pub(super) fn read(
    z: &Node,
    (left, bottom): (f64, f64),
    board: &eda_model::Board,
    (names, table): (&BTreeMap<String, Id>, &BTreeMap<&str, &str>),
    plan: &mut PourPlan,
    objects: &mut Objects,
    notices: &mut BTreeSet<String>,
) -> Result<()> {
    let layers = layers(z, board)?;
    // The outline display hatch is independent of the copper fill pattern.
    // Validate both even on a solid zone, shelved polygon or rule area.
    let mut controls = BTreeMap::new();
    if z.children("hatch").next().is_some() {
        let h = z.one("hatch")?;
        ensure!(
            h.items().len() == 3 && matches!(h.atom(1)?, "none" | "edge" | "full"),
            "Invalid outline hatch"
        );
        let pitch = h.atom(2)?.parse::<f64>()?;
        ensure!(
            (0.0..100000.).contains(&pitch),
            "Invalid outline hatch pitch"
        );
        controls.insert(
            "outline hatch (display only)".into(),
            format!("{} {} mm", h.atom(1)?, h.atom(2)?),
        );
    }
    if z.children("fill").next().is_some() {
        let fill = z.one("fill")?;
        ensure!(
            optional(fill, "hatch_orientation", "0")?
                .parse::<f64>()?
                .is_finite(),
            "Hatch angle must be finite"
        );
    }
    let mut contours = z.children("polygon");
    let boundary = contours.next().context("Missing zone boundary")?;
    let outline = points(boundary, left, bottom)?;
    ensure!(
        crate::board_shape::valid_outline(&outline),
        "Invalid zone outline"
    );
    let mut voids = Vec::new();
    for inner in contours {
        let verts = points(inner, left, bottom)?;
        if verts.len() == 1 {
            let p = inner.one("pts")?.one("xy")?;
            notices.insert(format!("Zone {}: ignored zero-area single-point contour at ({}, {}) mm. Check missing cutouts before release.",z.value("uuid")?,p.atom(1)?,p.atom(2)?));
            continue;
        }
        ensure!(
            crate::board_shape::valid_outline(&verts),
            "Invalid zone hole"
        );
        voids.push(verts);
    }
    let drop = z
        .children("attr")
        .any(|attr| attr.children("teardrop").next().is_some());
    if drop {
        ensure!(
            z.one("attr")?.one("teardrop")?.scalar("type")? == "padvia" && voids.is_empty(),
            "Unsupported teardrop type or holes"
        );
    }
    ensure!(
        z.children("keepout").count() <= 1
            && z.children("locked").count()
                + z.items()
                    .iter()
                    .filter(|n| matches!(n,Node::Atom(s) if s=="locked"))
                    .count()
                <= 1,
        "Ambiguous zone flags"
    );
    let priority = optional(z, "priority", "0")?.parse::<i32>()?;
    ensure!(priority >= 0, "Invalid zone priority");
    if z.children("locked").next().is_some() {
        z.scalar("locked")?;
    }
    let locked = layout::copper_locked(z)?;
    let name = optional(z, "name", "")?;
    if z.children("layer").next().is_some() {
        z.scalar("layer")?;
    }
    let contour = if drop {
        ensure!(
            layers.len() == 1
                && z.children("filled_polygon").count() == 1
                && z.children("keepout").next().is_none(),
            "Teardrop requires one saved copper contour. Refill the source PCB first"
        );
        let fill = z.one("filled_polygon")?;
        ensure!(
            copper_layer(fill.scalar("layer")?) == Some(layers[0]),
            "Teardrop layer mismatch"
        );
        fill
    } else {
        boundary
    };
    let vertices = points(contour, left, bottom)?;
    ensure!(
        crate::board_shape::valid_outline(&vertices),
        "Invalid saved teardrop contour. Refill the source PCB."
    );
    if let Some(k) = z.children("keepout").next() {
        ensure!(voids.is_empty(), "Rule area holes require review");
        ensure!(
            matches!(optional(z, "net", "")?, "" | "0") && optional(z, "net_name", "")?.is_empty(),
            "Unexpected net on keepout"
        );
        for field in k.items().iter().skip(1) {
            let key = field.atom(0)?;
            ensure!(
                matches!(
                    key,
                    "tracks" | "vias" | "pads" | "footprints" | "copperpour"
                ),
                "Unknown keepout setting {key}"
            );
            k.scalar(key)?;
        }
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
                locked,
                source_keepout: !objects.overlay,
                text: name.into(),
                points: vertices.clone(),
                width: 1,
                restrictions,
                ..Default::default()
            };
            ensure!(k.valid(), "Invalid board keepout");
            objects.keepouts.push(k);
        }
        return Ok(());
    }
    let net_name = if z.children("net").next().is_some() {
        let key = z.scalar("net")?;
        if table.is_empty() {
            key
        } else if key == "0" && !table.contains_key(key) {
            ""
        } else {
            *table
                .get(key)
                .with_context(|| format!("Unknown zone net ID {key}"))?
        }
    } else if objects.implicit_no_net && table.is_empty() && !drop {
        optional(z, "net_name", "")?
    } else {
        z.scalar("net_name")?
    };
    if z.children("net_name").next().is_some() {
        let declared = z.scalar("net_name")?;
        ensure!(declared == net_name, "Zone name and net ID disagree");
    }
    let net = if net_name.is_empty() && !objects.overlay && !drop {
        notices.insert(
            "Unassigned positive copper retained as No Net. Inspect isolation before fabrication."
                .into(),
        );
        Id::nil()
    } else {
        *names
            .get(net_name)
            .with_context(|| format!("Unknown zone net {net_name}"))?
    };
    let cp = z.one("connect_pads")?;
    ensure!(
        cp.items().len() == 2 + usize::from(cp.atom(1).is_ok()),
        "Ambiguous pad connection"
    );
    let fill = z.one("fill")?;
    let shelved = match fill.atom(1).ok() {
        Some("yes") => false,
        None | Some("no") => true,
        _ => bail!("Invalid zone fill state"),
    };
    for item in fill
        .items()
        .iter()
        .skip(1 + usize::from(fill.atom(1).is_ok()))
    {
        let key = item.atom(0)?;
        let value = fill.scalar(key)?;
        if matches!(
            key,
            "hatch_thickness"
                | "hatch_gap"
                | "hatch_min_hole_area"
                | "hatch_smoothing_level"
                | "hatch_smoothing_value"
                | "radius"
        ) {
            ensure!(
                (0.0..100000.).contains(&value.parse::<f64>()?),
                "Invalid zone {key}"
            );
        }
        if !matches!(
            key,
            "mode"
                | "thermal_gap"
                | "thermal_bridge_width"
                | "island_removal_mode"
                | "island_area_min"
                | "hatch_thickness"
                | "hatch_gap"
                | "hatch_orientation"
        ) {
            notices.insert(format!("Zone {name} · source only {key} {value}. Review regenerated contours and clearances."));
        }
        controls.insert(key.into(), value.into());
    }
    let clearance = dim(cp, "clearance")?;
    let neck = dim(z, "min_thickness")?;
    let gap = dim(fill, "thermal_gap")?;
    let width = dim(fill, "thermal_bridge_width")?;
    ensure!(
        neck > 0 && gap > 0 && width > 0,
        "Invalid zone thickness or thermal dimensions"
    );
    let mode = optional(fill, "island_removal_mode", "0")?;
    let area = optional(fill, "island_area_min", if mode == "2" { "" } else { "0" })?
        .parse::<f64>()?
        / 0.00000254f64.powi(2);
    ensure!(
        area >= 0. && area < i64::MAX as f64 && matches!(mode, "0" | "1" | "2"),
        "Invalid island policy"
    );
    if drop {
        let item = eda_model::pcb::FixedCopper {
            id: Id::new_v4(),
            net_id: Some(net),
            layer: layers[0],
            kind: eda_model::pcb::CopperKind::Teardrop,
            locked,
            vertices,
        };
        ensure!(item.valid_geometry(), "Invalid teardrop contour");
        ensure!(!shelved, "Unfilled teardrop. Refill the source PCB.");
        ensure!(
            crate::pours::inside_source(&outline, &item.vertices),
            "Stale teardrop contour outside the authored boundary. Refill and save the source PCB."
        );
        objects.drops.push(item);
        notices.insert("Saved KiCad teardrops retain their clipped contours. Host changes retire attached copper. Regenerate in Tools > Teardrops with native sizing after edits.".into());
        return Ok(());
    }
    if !objects.overlay {
        notices.insert("KiCad island policy applies to floating fragments only. Wholly isolated zones retain all fragments. Check Islands and Pour Order for pad reachability.".into());
    }
    for cache in z.children("filled_polygon") {
        ensure!(
            layers.contains(&copper_layer(cache.scalar("layer")?).context("Unknown fill layer")?),
            "Cached fill layer mismatch"
        );
    }
    for layer in layers {
        let mut p = Polygon::new(layer, Zone::Pour(net), vertices.clone());
        p.same_net = Some(eda_model::pcb::SameNet::All);
        notices.insert(
            "Signal zones pour over all same-net objects. At equal priority larger source UUIDs pour first, followed by polygons without UUIDs in document order. Review overlap and priority."
                .into(),
        );
        p.name = if name.is_empty() {
            if net.is_nil() { "No Net" } else { net_name }
        } else {
            name
        }
        .into();
        p.priority = priority;
        p.locked = locked;
        p.voids.clone_from(&voids);
        p.shelved = shelved;
        if !objects.overlay {
            p.kicad = Some(eda_model::pcb::ZoneSource {
                uuid: optional(z, "uuid", "")?.parse().ok(),
                max_error_nm: objects.max_error_nm,
                origin: Point::new(mm(left)?, mm(-bottom)?),
                controls: controls.clone(),
            });
            let mut cache = vec![];
            for saved in z
                .children("filled_polygon")
                .filter(|n| n.value("layer").ok().and_then(copper_layer) == Some(layer))
            {
                let pts = points(saved, left, bottom)?;
                if pts.len() >= 3 {
                    cache.push(pts);
                } else {
                    notices.insert(format!("{} · degenerate saved fill omitted from comparison. Refill source and inspect.",p.name));
                }
            }
            objects.cache.push((p.id, cache));
        }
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
        p.clearance = clearance;
        p.neck = neck;
        hatch(fill, &mut p, notices)?;
        if p.pattern.mode == PourMode::Solid {
            p.kicad_thermals = true;
            notices.insert("Solid zones cap orthogonal rectangular SMT spokes to each pad edge and omit arms ending inside neighboring reliefs. Other shapes, angles and explicit component overrides use native widths. Review regenerated thermals and side connections.".into());
        }
        p.gap = gap;
        p.width = width;
        p.remove_dead = mode == "0";
        if mode == "2" {
            p.min_area = area.round() as i64;
        }
        plan.polygons.push(p);
    }
    Ok(())
}

// The overlay keeps the native routing policy. Fail closed when a source
// condition cannot be expressed by its single Default and footprint gaps.
pub(super) fn validate_policy(settings: &serde_json::Value, doc: &Node) -> Result<()> {
    let classes = settings["classes"].as_array().context("Missing classes")?;
    ensure!(
        classes.iter().filter(|c| c["name"] == "Default").count() == 1,
        "Ambiguous Default class"
    );
    for c in classes {
        ensure!(
            c["name"] == "Default"
                || c["nets"].is_null()
                || c["nets"].as_array().is_some_and(Vec::is_empty),
            "Assigned non-Default net class requires full import"
        );
    }
    let assignments = &settings["netclass_assignments"];
    ensure!(
        assignments.is_null()
            || assignments
                .as_object()
                .is_some_and(|a| a.values().all(|v| v == "Default"
                    || v.as_array()
                        .is_some_and(|l| l.iter().all(|x| x == "Default")))),
        "Unsupported net class assignments"
    );
    let patterns = &settings["netclass_patterns"];
    ensure!(
        patterns.is_null()
            || patterns
                .as_array()
                .is_some_and(|a| a.iter().all(|v| v["netclass"] == "Default")),
        "Unsupported net class patterns"
    );
    for entry in doc.items().iter().skip(1) {
        match entry.atom(0)? {
            "version" if entry.atom(1)? == "1" => (),
            "rule" => {
                let c = entry.one("constraint")?;
                ensure!(
                    entry.items().len() == 4
                        && c.items().len() == 3
                        && !entry.scalar("condition")?.is_empty()
                        && !c.scalar("min")?.is_empty(),
                    "Unsupported custom clearance rule"
                );
            }
            _ => bail!("Unsupported KiCad rule file entry"),
        }
    }
    Ok(())
}

/// Standalone transfers don't import footprints or routed objects. Local
/// copper rules on those records cannot safely be assumed to match the target.
pub(super) fn validate_inline_rules(pcb: &Node) -> Result<()> {
    for node in pcb.items().iter().skip(1) {
        if node.atom(0).ok() == Some("zone") {
            continue;
        }
        reject_local_rule(node)?;
    }
    Ok(())
}

fn reject_local_rule(node: &Node) -> Result<()> {
    if let Ok(
        tag @ ("net_class"
        | "netclass"
        | "add_net"
        | "rule"
        | "zone"
        | "keepout"
        | "zone_connect"
        | "clearance"
        | "zone_clearance"
        | "trace_clearance"
        | "trace_min"
        | "copper_edge_clearance"
        | "hole_clearance"
        | "thermal_gap"
        | "thermal_width"
        | "thermal_bridge_width"
        | "thermal_bridge_angle"
        | "zone_layer_connections"),
    ) = node.atom(0)
    {
        bail!(
            "Unsupported inline {tag} in standalone zone transfer. Use full project import and review the local rules"
        );
    }
    for field in node.items().iter().skip(1) {
        if matches!(field, Node::List(_)) {
            reject_local_rule(field)?;
        }
    }
    Ok(())
}

pub(super) fn validate_overlay(z: &Node) -> Result<()> {
    ensure!(
        z.children("layer").count() + z.children("layers").count() == 1
            && z.children("polygon").count() == 1
            && z.children("keepout").count() <= 1,
        "Ambiguous zone geometry"
    );
    if z.children("layer").next().is_some() {
        z.scalar("layer")?;
    }
    if z.children("keepout").next().is_some() {
        return Ok(());
    }
    ensure!(
        !layout::copper_locked(z)?,
        "Locked zone cannot transfer as editable copper"
    );
    if z.children("priority").next().is_some() {
        z.scalar("priority")?.parse::<i32>()?;
    }
    let fill = z.one("fill")?;
    ensure!(
        fill.children("smoothing").next().is_none() || fill.scalar("smoothing")? == "none",
        "Zone corner smoothing requires review"
    );
    for key in ["mode", "island_removal_mode"] {
        if fill.children(key).next().is_some() {
            fill.scalar(key)?;
        }
    }
    if fill.children("island_area_min").next().is_some() {
        let area = fill.scalar("island_area_min")?.parse::<f64>()? / 0.00000254f64.powi(2);
        ensure!(area >= 0. && area < i64::MAX as f64, "Invalid island area");
    }
    let cp = z.one("connect_pads")?;
    ensure!(
        cp.items().len() == 2 + usize::from(cp.atom(1).is_ok()),
        "Ambiguous pad connection"
    );
    for (node, key) in [
        (cp, "clearance"),
        (z, "min_thickness"),
        (fill, "thermal_gap"),
        (fill, "thermal_bridge_width"),
    ] {
        ensure!(
            node.scalar(key)?.parse::<f64>()? >= 0.,
            "Invalid zone {key}"
        );
    }
    Ok(())
}
