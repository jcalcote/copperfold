//! Compile KiCad assignments against the board net table. Never widen an
//! unsupported condition to all nets.
use super::*;
use eda_model::{
    Pcb,
    routing::{Build, NetClass, Policy, Profile, Rule},
};
use serde_json::Value;

type Size = [Option<u32>; 3];

fn um(v: f64) -> Result<u32> {
    let n = (v * 1000.).round();
    ensure!(
        (1.0..=100000.).contains(&n),
        "Rule dimension {v} mm outside native range"
    );
    Ok(n as u32)
}
fn value(src: &Value, key: &str) -> Result<Option<u32>> {
    if src[key].is_null() {
        return Ok(None);
    }
    let n = src[key]
        .as_f64()
        .with_context(|| format!("Invalid rule parameter {key}"))?;
    if n == 0. { Ok(None) } else { um(n).map(Some) }
}
fn assign(
    settings: &Value,
    names: &BTreeMap<String, Id>,
    p: &mut Policy,
    notes: &mut BTreeSet<String>,
) -> Result<()> {
    let mut add = |name: &str, pattern: &str, wild: bool| -> Result<()> {
        if name == "Default" {
            return Ok(());
        }
        let class = p
            .classes
            .iter_mut()
            .find(|c| c.name == name)
            .with_context(|| format!("Unknown KiCad class {name}"))?;
        if wild && (pattern.starts_with("regex:") || pattern.starts_with("^")) {
            notes.insert(format!(
                "Review unsupported class pattern {pattern} for {name}."
            ));
            return Ok(());
        }
        let mut found = false;
        for (key, id) in names {
            let matched = if wild {
                crate::filter::like(key, pattern)
            } else {
                key == pattern
            };
            if matched {
                found = true;
                if !class.nets.contains(id) {
                    class.nets.push(*id)
                }
            }
        }
        if !found {
            notes.insert(format!(
                "Class {name} · no connected PCB net matches {pattern}."
            ));
        }
        Ok(())
    };
    for c in settings["classes"]
        .as_array()
        .context("Missing KiCad classes")?
    {
        for n in c["nets"].as_array().into_iter().flatten() {
            add(
                c["name"].as_str().context("Missing class")?,
                n.as_str().context("Invalid class net")?,
                false,
            )?;
        }
    }
    for (key, v) in settings["netclass_assignments"]
        .as_object()
        .into_iter()
        .flatten()
    {
        if let Some(name) = v.as_str() {
            add(name, key, false)?
        } else {
            for n in v.as_array().context("Invalid netclass assignment")? {
                add(n.as_str().context("Invalid class name")?, key, false)?
            }
        }
    }
    for entry in settings["netclass_patterns"]
        .as_array()
        .into_iter()
        .flatten()
    {
        add(
            entry["netclass"].as_str().context("Missing netclass")?,
            entry["pattern"]
                .as_str()
                .context("Missing netclass pattern")?,
            true,
        )?;
    }
    Ok(())
}

fn dimension(raw: &str) -> Result<u32> {
    if let Some(s) = raw.strip_suffix("mm") {
        um(s.trim().parse()?)
    } else if let Some(s) = raw.strip_suffix("mil") {
        um(s.trim().parse::<f64>()? * 0.0254)
    } else {
        bail!("unsupported dimension {raw}")
    }
}
fn limits(c: &Node) -> Result<Size> {
    let mut limits = [None; 3];
    for (i, k) in ["min", "opt", "max"].into_iter().enumerate() {
        if c.children(k).next().is_some() {
            limits[i] = Some(dimension(c.value(k)?)?)
        }
    }
    ensure!(limits.iter().any(Option::is_some), "missing size bounds");
    Ok(limits)
}
fn quoted(s: &str) -> Result<&str> {
    let text = s
        .trim()
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .context("expected quoted name")?;
    ensure!(!text.contains('\''), "compound expression");
    Ok(text)
}
// Whole-net bounds transfer only to simple paths. Never infer a group from a
// KiCad skew rule, whose reference and membership may differ.
fn timing(n: &Node, pcb: &mut Pcb, names: &BTreeMap<String, Id>) -> Result<()> {
    ensure!(
        n.children("layer").next().is_none(),
        "layer-specific timing"
    );
    ensure!(
        n.children("severity").next().is_none() || n.value("severity")? == "error",
        "non-error timing"
    );
    let (attr, value) = n
        .value("condition")?
        .split_once("==")
        .context("need exact net")?;
    ensure!(attr.trim() == "A.NetName", "need exact net");
    let name = quoted(value)?;
    let net = *names.get(name).context("unknown timing net")?;
    let pads: Vec<_> = pcb.pads.iter().filter(|p| p.net_id == Some(net)).collect();
    let [a, b] = pads.as_slice() else {
        bail!("need two assigned pads")
    };
    let mut length = None;
    let mut vias = None;
    for c in n.children("constraint") {
        match c.atom(1)? {
            "length" => length = Some(limits(c)?),
            "via_count" => vias = Some(c.value("max")?.parse::<u32>()?),
            _ => {}
        }
    }
    let paths = &mut pcb.board.timing.paths;
    let id = format!("KiCad · {name}");
    if !paths.iter().any(|p| p.name == id) {
        paths.push(eda_model::timing::Path {
            name: id.clone(),
            legs: vec![eda_model::timing::Leg {
                start: a.id,
                end: b.id,
            }],
            point_to_point: true,
            ..Default::default()
        });
    }
    let path = paths.iter_mut().find(|p| p.name == id).unwrap();
    if let Some([lo, _, hi]) = length
        && path.min_um.is_none()
        && path.max_um.is_none()
    {
        path.min_um = lo;
        path.max_um = hi
    }
    path.max_vias = path.max_vias.or(vias);
    Ok(())
}
fn custom(
    n: &Node,
    p: &Policy,
    names: &BTreeMap<String, Id>,
    layers: &[Layer],
    notes: &mut BTreeSet<String>,
) -> Result<Vec<Rule>> {
    let mut row = Rule {
        name: n.atom(1)?.into(),
        ..Default::default()
    };
    if n.children("severity").next().is_some() {
        ensure!(n.value("severity")? == "error", "unsupported severity")
    }
    // Translate exact symmetric object pairs only. A net qualified on one
    // side of a mixed pair cannot be represented by an unordered cell.
    let mut pair = None;
    if let Some(cond) = n.children("condition").next() {
        let mut sides = [None; 2];
        let mut exact = true;
        for term in cond.atom(1)?.split("&&") {
            let Some((attr, val)) = term.split_once("==") else {
                exact = false;
                break;
            };
            let idx = match attr.trim() {
                "A.Type" => 0,
                "B.Type" => 1,
                _ => {
                    exact = false;
                    break;
                }
            };
            ensure!(sides[idx].is_none(), "repeated object type");
            sides[idx] = match quoted(val)? {
                "Pad" => Some(1),
                "Via" => Some(2),
                _ => {
                    exact = false;
                    break;
                }
            };
        }
        if exact && let [Some(a), Some(b)] = sides {
            pair = Some(eda_model::routing::pair_name(a, b));
        }
    }
    let mut via_only = false;
    if pair.is_none() && n.children("condition").next().is_some() {
        for term in n.value("condition")?.split("&&").map(str::trim) {
            if let Some((attr, rhs)) = term.split_once("!=")
                && attr.trim() == "A.NetName"
            {
                let excluded = *names.get(quoted(rhs)?).context("unmatched excluded net")?;
                ensure!(!row.exclude_nets.contains(&excluded), "duplicate exclusion");
                row.exclude_nets.push(excluded);
                continue;
            }
            let class = if let Some(v) = term
                .strip_prefix("A.inNetClass(")
                .and_then(|s| s.strip_suffix(')'))
            {
                quoted(v)?
            } else {
                let (attr, rhs) = term.split_once("==").context("unsupported scope")?;
                let v = quoted(rhs)?;
                match attr.trim() {
                    "A.NetName" => {
                        ensure!(row.net.is_none(), "repeated net");
                        row.net = Some(*names.get(v).context("unmatched net")?);
                        continue;
                    }
                    "A.Type" if v == "Via" => {
                        via_only = true;
                        continue;
                    }
                    "A.NetClass" => v,
                    _ => bail!("unsupported scope"),
                }
            };
            ensure!(
                row.class.is_none() && p.classes.iter().any(|c| c.name == class),
                "unresolved class"
            );
            row.class = Some(class.into());
        }
    }
    ensure!(
        row.net.is_none_or(|n| !row.exclude_nets.contains(&n)),
        "contradictory net scope"
    );
    for c in n.children("constraint") {
        let kind = c.atom(1)?;
        if let Some(key) = pair {
            ensure!(
                kind == "clearance"
                    && row.pair_um.is_empty()
                    && n.children("condition").count() == 1
                    && n.children("layer").count() <= 1
                    && c.children("min").count() == 1
                    && c.children("max").next().is_none()
                    && c.children("opt").next().is_none(),
                "unsupported object pair constraint"
            );
            let raw = c.value("min")?;
            ensure!(
                raw.ends_with("mm") || raw.ends_with("mil"),
                "unsupported dimension {raw}"
            );
            let floor = eda_model::routing::pair_microns(raw, "")
                .with_context(|| format!("pair minimum {raw} requires whole µm in 1–100000"))?;
            row.pair_um.insert(key.into(), floor);
            continue;
        }
        match kind {
            "track_angle" if p.planning.min_angle_deg.is_some() => {}
            "length" | "via_count" => {}
            "track_width" if !via_only => row.width = Some(limits(c)?),
            "via_diameter" => row.diameter = Some(limits(c)?),
            "hole_size" if via_only => row.drill = Some(limits(c)?),
            "clearance" if !via_only => row.clearance = Some(dimension(c.value("min")?)?),
            _ => {
                notes.insert(format!(
                    "Review custom rule {} · unsupported {kind} constraint.",
                    row.name
                ));
            }
        }
    }
    if row.pair_um.is_empty()
        && row.width.is_none()
        && row.clearance.is_none()
        && row.diameter.is_none()
        && row.drill.is_none()
    {
        return Ok(vec![]);
    }
    if n.children("layer").next().is_none() {
        return Ok(vec![row]);
    }
    let key = n.value("layer")?;
    let selected: Vec<_> = layers
        .iter()
        .copied()
        .filter(|l| match key {
            "inner" => l.bit() > 2,
            "outer" => l.bit() <= 2,
            _ => copper_layer(key) == Some(*l),
        })
        .collect();
    ensure!(!selected.is_empty(), "unmatched layer {key}");
    Ok(selected
        .into_iter()
        .map(|layer| Rule {
            layer: Some(layer),
            name: format!("{} · {}", row.name, layer.key()),
            ..row.clone()
        })
        .collect())
}
pub(super) fn read(
    pcb: &mut Pcb,
    project: &Value,
    doc: &Node,
    names: &BTreeMap<String, Id>,
    notes: &mut BTreeSet<String>,
    rule_notes: &mut BTreeSet<String>,
) -> Result<()> {
    let settings = &project["net_settings"];
    let minima = &project["board"]["design_settings"]["rules"];
    let previous = notes.clone();
    for exclusion in project["board"]["design_settings"]["drc_exclusions"]
        .as_array()
        .into_iter()
        .flatten()
    {
        notes.insert(format!(
            "KiCad DRC exclusion retained for review only (no native suppression): {exclusion}"
        ));
    }
    let mut p = Policy::default();
    // A partial translation of overlapping scopes would silently change priority.
    let angle_rules: Vec<_> = doc
        .children("rule")
        .filter(|r| {
            r.children("constraint")
                .any(|c| c.atom(1).ok() == Some("track_angle"))
        })
        .collect();
    if let [rule] = angle_rules.as_slice()
        && rule.items().len() == 3
        && rule.atom(1).is_ok_and(|name| !name.trim().is_empty())
        && let Ok(c) = rule.one("constraint")
        && c.items().len() == 3
        && let Ok(min) = c.one("min")
        && min.items().len() == 2
        && let Ok(value) = min.atom(1)
        && let Ok(angle) = value.strip_suffix("deg").unwrap_or(value).parse::<u16>()
        && (1..=180).contains(&angle)
    {
        p.planning.min_angle_deg = Some(angle);
        rule_notes.insert(format!("Track angle {angle}° transferred for straight track junctions. Review arcs and off-center contacts."));
    } else if !angle_rules.is_empty() {
        rule_notes.insert("Review track_angle rules. Only one unconditional integer minimum from 1 to 180 degrees can transfer.".into());
    }
    let mut classes: Vec<_> = settings["classes"]
        .as_array()
        .context("No KiCad classes")?
        .iter()
        .collect();
    classes.sort_by_key(|c| {
        (
            c["name"] == "Default",
            c["priority"].as_i64().unwrap_or(i64::MAX),
        )
    });
    let mut defaults = vec![];
    for c in classes {
        let name = c["name"].as_str().context("Unnamed class")?;
        let mut row = Rule {
            name: format!("KiCad · {name}"),
            ..Default::default()
        };
        if name != "Default" {
            p.classes.push(NetClass {
                name: name.into(),
                nets: vec![],
            });
            row.class = Some(name.into());
        }
        let preferred = |v| [None, Some(v), None];
        let width_um = value(c, "diff_pair_width")?;
        let gap_um = value(c, "diff_pair_gap")?;
        if width_um.is_some() || gap_um.is_some() {
            pcb.board.signals.rules.push(eda_model::signals::Rule {
                name: format!("KiCad · {name}"),
                net_class: row.class.clone().unwrap_or_default(),
                width_um,
                gap_um,
                ..Default::default()
            });
        }
        row.width = value(c, "track_width")?.map(preferred);
        row.diameter = value(c, "via_diameter")?.map(preferred);
        row.drill = value(c, "via_drill")?.map(preferred);
        row.clearance = value(c, "clearance")?;
        if row.width.is_some()
            || row.diameter.is_some()
            || row.drill.is_some()
            || row.clearance.is_some()
        {
            defaults.push(row)
        }
    }
    assign(settings, names, &mut p, notes)?;
    {
        let notes = &mut *rule_notes;
        for n in doc.children("rule").collect::<Vec<_>>().into_iter().rev() {
            if let Some((name, gap)) = super::internal_gap(n)
                && pcb.components.iter().any(|c| c.designator == name)
            {
                notes.insert(format!(
                    "{}: internal pad clearance {gap} mm on {name} only.",
                    n.atom(1)?
                ));
                continue;
            }
            if n.children("constraint")
                .any(|c| matches!(c.atom(1), Ok("length" | "via_count")))
            {
                let note = match timing(n, pcb, names) {
                    Ok(()) => "check the xSignal path, via travel and package lengths".to_string(),
                    Err(e) => format!("timing requires manual transfer ({e})"),
                };
                notes.insert(format!(
                    "Review {} · {note}.",
                    n.atom(1).unwrap_or("timing")
                ));
            }
            match custom(n, &p, names, &pcb.board.layers(), notes) {
                Ok(rows) => p.rules.extend(rows),
                Err(e) => {
                    notes.insert(format!(
                        "Review custom rule {} · {e}. No broader routing override applied.",
                        n.atom(1).unwrap_or("(unnamed)")
                    ));
                }
            }
        }
    }
    p.rules.extend(defaults);
    let width = value(minima, "min_track_width")?;
    let clearance = value(minima, "min_clearance")?;
    let drill = value(minima, "min_through_hole_diameter")?;
    let ring = value(minima, "min_via_annular_width")?;
    p.via_ring_um = ring;
    if let Some(ring) = ring {
        notes.insert(format!("Minimum via annular ring: {ring} µm."));
    }
    if let [Some(width), Some(clearance), Some(drill), Some(ring)] = [width, clearance, drill, ring]
    {
        let name = "KiCad board limits".to_owned();
        p.active = Some(name.clone());
        let build = match (
            minima["allow_blind_buried_vias"].as_bool(),
            minima["allow_microvias"].as_bool(),
        ) {
            (Some(false), Some(false)) => Build::ThroughOnly,
            (Some(false), _) | (_, Some(false)) => {
                notes.insert("Review individual blind or laser drill restrictions. The profile supports combined through-only limits.".into());
                Build::Review
            }
            _ => Build::Review,
        };
        p.profiles.push(Profile {
            mechanical_drill_only: true,
            name,
            width,
            clearance,
            drill,
            ring,
            build,
        });
        notes.insert("KiCad board limits active. Through drill floor excludes laser vias. Check annular limits, pads and mounting holes. Confirm lamination separately.".into());
    } else if drill.is_some() || ring.is_some() {
        notes.insert("Incomplete fabrication minima. Review drill and annular limits in Fabrication before manufacture.".into());
    }
    let diameter = value(minima, "min_via_diameter")?;
    // These board-wide floors are independent. Equal minima do not
    // describe a zero-ring via. Validate actual geometry separately.
    if let Some(diameter) = diameter {
        p.rules.push(Rule {
            name: "KiCad minimum via diameter".into(),
            laser: Some(false),
            diameter: Some([Some(diameter), None, None]),
            ..Default::default()
        });
    }
    if let Some(drill) = drill {
        p.rules.push(Rule {
            name: "KiCad minimum through drill".into(),
            laser: Some(false),
            drill: Some([Some(drill), None, None]),
            ..Default::default()
        });
    }
    for (key, drill) in [
        ("min_microvia_diameter", false),
        ("min_microvia_drill", true),
    ] {
        if let Some(limit) = value(minima, key)? {
            let range = [Some(limit), None, None];
            p.rules.push(Rule {
                name: format!("KiCad {}", key.replace('_', " ")),
                laser: Some(true),
                diameter: (!drill).then_some(range),
                drill: drill.then_some(range),
                ..Default::default()
            });
        }
    }
    if !p.classes.is_empty() {
        notes.insert("KiCad class membership resolved for existing PCB nets. Check unmatched nets and assign future nets manually.".into());
    }
    if classes_have_special_sizes(settings) {
        notes.insert("Review imported differential pair sizes, confirm pair identities and check laser-specific dimensions.".into());
    }
    let mut used = BTreeSet::new();
    for r in &mut p.rules {
        let base = r.name.clone();
        let mut i = 1;
        while !used.insert(r.name.to_lowercase()) {
            i += 1;
            r.name = format!("{base} ({i})")
        }
    }
    p.import_notes = notes
        .union(rule_notes)
        .filter(|n| !previous.contains(*n))
        .cloned()
        .collect();
    p.validate(pcb).map_err(anyhow::Error::msg)?;
    pcb.board.routing = p;
    Ok(())
}
fn classes_have_special_sizes(settings: &Value) -> bool {
    settings["classes"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|c| {
            [
                "diff_pair_width",
                "diff_pair_gap",
                "microvia_diameter",
                "microvia_drill",
            ]
            .iter()
            .any(|k| c[*k].is_number())
        })
}
