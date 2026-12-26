use super::*;
use serde_json::{Value, json};

pub(in crate::kicad_project) fn pcb_rules(doc: &Node) -> bool {
    doc.value("version")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .is_some_and(|v| v <= 20201231)
        || doc.children("module").next().is_some()
        || doc.children("net_class").next().is_some()
}
fn rename_layers(node: &mut Node, map: &BTreeMap<String, String>) -> Result<()> {
    let Node::List(fields) = node else {
        return Ok(());
    };
    let Some(Node::Atom(tag)) = fields.first() else {
        return Ok(());
    };
    if matches!(tag.as_str(), "layer" | "layers") {
        for field in &mut fields[1..] {
            if let Node::Atom(name) = field
                && let Some(target) = map.get(name)
            {
                name.clone_from(target)
            }
        }
    } else {
        for child in fields.iter_mut().skip(1) {
            rename_layers(child, map)?
        }
    }
    Ok(())
}
fn graphic(n: &mut Node) -> Result<()> {
    if n.children("width").next().is_some() {
        let width = n.scalar("width")?.to_owned();
        ensure!(
            n.children("stroke").next().is_none(),
            "Conflicting legacy stroke"
        );
        if let Node::List(fields) = n {
            fields.retain(|f| f.atom(0).ok() != Some("width"));
            fields.push(list(
                "stroke",
                [field("width", width), field("type", "solid")],
            ));
        }
    }
    Ok(())
}
// Historical arcs specify a centre, the initial rim point and a signed
// sweep. Work in KiCad's downward Y coordinates before the native reflection.
// Keep the controls on KiCad's nm grid so joins with straight cuts stay exact.
fn board_arc(n: &mut Node) -> Result<()> {
    ensure!(
        n.children("mid").next().is_none(),
        "Ambiguous board arc with both angle and midpoint"
    );
    let angle = n.scalar("angle")?.parse::<f64>()?;
    ensure!(
        angle != 0. && angle.abs() <= 360.,
        "Invalid board arc sweep"
    );
    let pair = |tag| -> Result<(f64, f64)> {
        let p = n.one(tag)?;
        ensure!(p.items().len() == 3, "Invalid {tag} on board arc");
        layout::xy(p)?;
        Ok((p.atom(1)?.parse()?, p.atom(2)?.parse()?))
    };
    let (x, y) = pair("start")?;
    let (a, b) = pair("end")?;
    ensure!((x, y) != (a, b), "Zero radius on board arc");
    let rim = |tag, degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let u = x + (a - x) * cos - (b - y) * sin;
        let v = y + (a - x) * sin + (b - y) * cos;
        list(tag, [atom(format!("{u:.6}")), atom(format!("{v:.6}"))])
    };
    if let Node::List(fields) = n {
        fields.retain(|v| !matches!(v.atom(0), Ok("start" | "end" | "angle")));
        if angle.abs() == 360. {
            fields[0] = atom("gr_circle");
            fields.push(list("center", [atom(x), atom(y)]));
        } else {
            fields.extend([rim("start", 0.), rim("mid", angle / 2.)]);
        }
        fields.push(rim("end", angle));
    }
    Ok(())
}

fn legacy_path(child: &mut Node) -> Result<()> {
    let path = child.atom(1)?;
    ensure!(child.items().len() == 2, "Invalid footprint path {path}");
    if let Some(s) = path.strip_prefix('/')
        && s.split('/').all(|p| p.len() == 8)
    {
        let mut key = String::new();
        for p in s.split('/') {
            key.push('/');
            key.push_str(&timestamp(p)?.to_string());
        }
        *child = field("path", key);
    }
    Ok(())
}
fn footprint(n: &mut Node, notes: &mut BTreeSet<String>) -> Result<()> {
    let name = n.atom(1)?.to_owned();
    for key in ["autoplace_cost90", "autoplace_cost180"] {
        if n.children(key).next().is_some() {
            notes.insert(format!(
                "{name} · legacy placement preference {key} {} omitted.",
                n.scalar(key)?
            ));
        }
    }
    let id = if n.children("uuid").next().is_none() {
        Some(if n.children("tstamp").next().is_some() {
            timestamp(n.scalar("tstamp")?)?
        } else {
            identity(&serde_json::to_string(n)?)
        })
    } else {
        None
    };
    let Node::List(fields) = n else {
        unreachable!()
    };
    fields[0] = atom("footprint");
    fields.retain(|v| {
        !matches!(
            v.atom(0),
            Ok("tstamp" | "autoplace_cost180" | "autoplace_cost90")
        )
    });
    if let Some(id) = id {
        fields.push(field("uuid", id))
    }
    for child in fields.iter_mut().skip(2) {
        if child.atom(0).ok() == Some("fp_text")
            && let Node::List(v) = child
        {
            for f in v.iter_mut().skip(3) {
                if *f == atom("hide") {
                    *f = field("hide", "yes")
                }
            }
            if v.get(2) == Some(&atom("%R")) {
                v[2] = atom("${REFERENCE}")
            }
        }
        match child.atom(0).ok() {
            Some("fp_line" | "fp_circle" | "fp_arc" | "fp_poly" | "fp_rect") => graphic(child)?,
            Some("fp_text") if child.atom(1)? == "reference" => {
                child.atom(2)?;
                if let Node::List(v) = child {
                    v[0] = atom("property");
                    v[1] = atom("Reference")
                }
            }
            Some("pad") if child.atom(2)? == "thru_hole" => {
                let pad = child.atom(1)?.to_owned();
                if let Node::List(fields) = child {
                    for layer in fields
                        .iter_mut()
                        .filter(|f| f.atom(0).ok() == Some("layers"))
                    {
                        if let Node::List(parts) = layer {
                            parts.retain(|p| {
                                if let Node::Atom(layer) = p
                                    && matches!(layer.as_str(), "F.SilkS" | "B.SilkS")
                                {
                                    notes.insert(format!(
                                        "{name} · through-pad {pad} silk flag {layer} omitted. Check the legend before fabrication."
                                    ));
                                    return false;
                                }
                                true
                            })
                        }
                    }
                }
            }
            Some("path") => legacy_path(child)?,
            _ => (),
        }
    }
    Ok(())
}
pub(in crate::kicad_project) fn normalize(
    doc: &mut Node,
    notes: &mut BTreeSet<String>,
) -> Result<()> {
    let old = pcb_rules(doc);
    let mut aliases = BTreeMap::new();
    if old && doc.children("layers").next().is_some() {
        let mut names = BTreeSet::new();
        for n in &doc.one("layers")?.items()[1..] {
            let key = n.atom(0)?.parse::<u16>()?;
            let name = n.atom(1)?;
            ensure!(
                !name.is_empty() && names.insert(name),
                "Duplicate or empty layer name {name}"
            );
            if !matches!(n.atom(2)?, "signal" | "power" | "mixed" | "jumper") {
                continue;
            }
            let canonical = match key {
                0 => "F.Cu".into(),
                31 => "B.Cu".into(),
                1..=30 => format!("In{key}.Cu"),
                _ => bail!("Unknown legacy copper key {key}"),
            };
            if canonical != name {
                ensure!(
                    !name.ends_with(".Cu")
                        && !name.contains('*')
                        && !name.starts_with("F.")
                        && !name.starts_with("B.")
                        && name != "Edge.Cuts",
                    "Conflicting legacy copper layer {name}"
                );
                aliases.insert(name.to_owned(), canonical);
            }
        }
    }
    let Node::List(fields) = doc else {
        unreachable!()
    };
    for n in fields.iter_mut().skip(1) {
        if n.atom(0).ok() == Some("footprint")
            && let Node::List(fields) = n
        {
            for path in fields.iter_mut().filter(|n| n.atom(0).ok() == Some("path")) {
                legacy_path(path)?;
            }
        }
        if matches!(n.atom(0)?, "gr_line" | "gr_arc" | "gr_circle")
            && matches!(n.value("layer"), Ok("F.SilkS" | "B.SilkS" | "Edge.Cuts"))
        {
            graphic(n)?;
            if n.atom(0)? == "gr_arc" && n.children("angle").next().is_some() {
                board_arc(n)?;
            }
        }
        if !old {
            continue;
        }
        if n.atom(0)? == "layers" {
            if let Node::List(v) = n {
                for declaration in &mut v[1..] {
                    if let Some(target) = aliases.get(declaration.atom(1)?)
                        && let Node::List(parts) = declaration
                    {
                        ensure!(
                            parts.len() == 3 || parts.len() == 4 && parts[3] == atom("hide"),
                            "Ambiguous copper alias"
                        );
                        let name = std::mem::replace(&mut parts[1], atom(target));
                        parts.push(name);
                    }
                }
            }
            continue;
        }
        rename_layers(n, &aliases)?;
        match n.atom(0)? {
            "module" => footprint(n, notes)?,
            "segment" | "via" => {
                if n.children("status").next().is_some() {
                    u32::from_str_radix(n.scalar("status")?, 16)?;
                    notes.insert(format!(
                        "Legacy {} status flags omitted. Review routing and locks.",
                        n.atom(0)?
                    ));
                    if let Node::List(v) = n {
                        v.retain(|c| c.atom(0).ok() != Some("status"))
                    }
                }
            }
            "zone" if n.children("layer").next().is_some() => {
                let layer = n.scalar("layer")?.to_owned();
                if let Node::List(v) = n {
                    for cache in v
                        .iter_mut()
                        .filter(|c| c.atom(0).ok() == Some("filled_polygon"))
                    {
                        if cache.children("layer").next().is_none()
                            && let Node::List(parts) = cache
                        {
                            parts.push(field("layer", &layer))
                        }
                    }
                }
            }
            _ => (),
        }
    }
    Ok(())
}

pub(in crate::kicad_project) fn review(doc: &Node, notes: &mut BTreeSet<String>) -> Result<()> {
    if doc.children("zone").next().is_some() {
        notes.insert("Legacy zone strategy converts on a best-effort basis. Compare regenerated pours and contacts against a fresh KiCad refill separately from the saved cache.".into());
    }
    for tag in [
        "zone_clearance",
        "zone_45_only",
        "uvia_size",
        "uvia_drill",
        "uvias_allowed",
        "user_trace_width",
        "user_via",
    ] {
        if doc.one("setup")?.children(tag).next().is_some() {
            notes.insert(format!("Legacy {tag} preset retained for review only. Check routing settings before editing."));
        }
    }
    Ok(())
}
fn dimension(node: &Node, key: &str) -> Result<Value> {
    let value = node.scalar(key)?.parse::<f64>()?;
    ensure!(
        value.is_finite() && (value > 0. || value == 0. && key.contains("clearance")),
        "Invalid legacy {key}"
    );
    let result = json!(value);
    let size = super::super::policy::json_dimension(&result)?;
    ensure!(
        size.valid() || value == 0.,
        "Invalid legacy dimension {key}"
    );
    Ok(result)
}
pub(in crate::kicad_project) fn policy(doc: &Node, notes: &mut BTreeSet<String>) -> Result<Value> {
    let setup = doc.one("setup")?;
    let mut minima = json!({});
    let mut defaults = json!({"name":"Default"});
    for (k, to) in [
        ("trace_min", "min_track_width"),
        ("via_min_size", "min_via_diameter"),
        ("via_min_drill", "min_through_hole_diameter"),
        ("uvia_min_size", "min_microvia_diameter"),
        ("uvia_min_drill", "min_microvia_drill"),
    ] {
        if setup.children(k).next().is_some() {
            minima[to] = dimension(setup, k)?
        }
    }
    for (k, to) in [
        ("trace_clearance", "clearance"),
        ("via_size", "via_diameter"),
        ("via_drill", "via_drill"),
        ("last_trace_width", "track_width"),
    ] {
        if setup.children(k).next().is_some() {
            defaults[to] = dimension(setup, k)?
        }
    }
    let mut classes = vec![];
    let mut names = BTreeSet::new();
    let mut members = BTreeSet::new();
    for class in doc.children("net_class") {
        let name = class.atom(1)?;
        class.atom(2)?;
        ensure!(
            !name.trim().is_empty() && names.insert(name),
            "Duplicate or unnamed legacy net_class {name}"
        );
        let mut row = json!({"name":name});
        let mut nets = vec![];
        for item in &class.items()[3..] {
            let k = item.atom(0)?;
            let to = match k {
                "add_net" => {
                    let net = item.atom(1)?;
                    ensure!(
                        item.items().len() == 2 && !net.is_empty() && members.insert(net),
                        "Ambiguous membership for net {net}. Assign once and retry."
                    );
                    ensure!(
                        doc.children("net").any(|n| n.atom(2).ok() == Some(net)),
                        "Unknown net {net} in {name}"
                    );
                    nets.push(net);
                    continue;
                }
                "clearance" | "via_drill" | "diff_pair_width" | "diff_pair_gap" => k,
                "via_dia" => "via_diameter",
                "trace_width" => "track_width",
                _ => {
                    notes.insert(format!(
                        "Review legacy net_class {name} · unsupported {k} {}.",
                        item.atom(1).unwrap_or("")
                    ));
                    continue;
                }
            };
            row[to] = dimension(class, k)?;
        }
        row["nets"] = json!(nets);
        if name == "Default" {
            for (key, value) in defaults.as_object().unwrap() {
                if row[key].is_null() {
                    row[key] = value.clone()
                } else if row[key] != *value {
                    ensure!(
                        key == "track_width",
                        "Contradictory setup and Default {key}. Resolve and retry."
                    );
                    notes.insert(format!("Last trace width {value} differs from Default. Class preference {} applies.",row[key]));
                }
            }
        }
        classes.push(row);
    }
    if !names.contains("Default") {
        notes.insert(
            "No inline Default class. Review available setup preferences and native defaults."
                .into(),
        );
        classes.push(defaults);
    }
    let default = classes
        .iter()
        .find(|c| c["name"] == "Default")
        .context("Missing legacy class")?;
    for c in &classes {
        let effective = |k: &str| c[k].as_f64().or_else(|| default[k].as_f64());
        for (key, limit) in [
            ("track_width", "min_track_width"),
            ("via_diameter", "min_via_diameter"),
            ("via_drill", "min_through_hole_diameter"),
        ] {
            if let Some((value, floor)) = effective(key).zip(minima[limit].as_f64()) {
                ensure!(
                    value >= floor,
                    "Legacy class {} · {key} below {limit}. Reconcile and retry.",
                    c["name"]
                );
            }
        }
        if let Some((d, h)) = effective("via_diameter").zip(effective("via_drill")) {
            ensure!(
                d > h,
                "Legacy class {} · drill must fit inside via diameter",
                c["name"]
            );
        }
        let show = |k: &str| effective(k).map_or_else(|| "unset".to_owned(), |v| v.to_string());
        notes.insert(format!(
            "Legacy class {} · preferred track {}, via {}/{} mm · clearance {} mm. Check unassigned preferences in Routing.",
            c["name"], show("track_width"), show("via_diameter"), show("via_drill"), show("clearance")
        ));
    }
    Ok(json!({"board":{"design_settings":{"rules":minima}},"net_settings":{"classes":classes}}))
}
