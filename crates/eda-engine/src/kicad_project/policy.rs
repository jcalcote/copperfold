//! Compile KiCad assignments against the board net table. Never widen an
//! unsupported condition to all nets.
use super::*;
use eda_model::{
    Pcb,
    routing::{Build, NetClass, Policy, Profile, Rule},
};
use serde_json::Value;

use eda_model::Microns;
type Size = [Option<Microns>; 3];

pub(super) fn json_dimension(v: &Value) -> Result<Microns> {
    ensure!(v.is_number(), "Invalid KiCad rule dimension {v}");
    // JSON may render small values using exponents. Expand the
    // decimal form before applying the source unit and half-up rounding.
    Microns::parse(
        &v.as_f64().context("Invalid rule dimension")?.to_string(),
        "mm",
    )
    .filter(|n| *n <= Microns::MAX)
    .with_context(|| format!("Rule dimension {v} mm outside native range"))
}
fn value(src: &Value, key: &str) -> Result<Option<Microns>> {
    if src[key].is_null() {
        return Ok(None);
    }
    let n = json_dimension(&src[key]).with_context(|| format!("Invalid rule parameter {key}"))?;
    Ok((n.valid() || key == "clearance").then_some(n))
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
        let pattern = names::decode(pattern);
        let pattern = pattern.as_str();
        let mut found = false;
        for (key, id) in names {
            let matched = if wild {
                crate::filter::like_exact(key, pattern)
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

/// In KiCad 10 Default is a constituent when the other assigned classes
/// together leave a setting inherited. Freeze it like all source classes.
fn default_class(settings: &Value, names: &BTreeMap<String, Id>, p: &Policy) -> NetClass {
    let fields = [
        "clearance",
        "track_width",
        "via_diameter",
        "via_drill",
        "microvia_diameter",
        "microvia_drill",
        "diff_pair_gap",
        "diff_pair_width",
        "bus_width",
        "wire_width",
    ];
    let mut inherited = names
        .values()
        .map(|&id| (id, 0u16))
        .collect::<BTreeMap<_, _>>();
    for class in &p.classes {
        if let Some(source) = settings["classes"]
            .as_array()
            .and_then(|cs| cs.iter().find(|c| c["name"] == class.name))
        {
            let supplied = fields.iter().enumerate().fold(0u16, |mask, (i, &key)| {
                mask | (u16::from(source[key].is_number()) << i)
            });
            for net in &class.nets {
                if let Some(bits) = inherited.get_mut(net) {
                    *bits |= supplied;
                }
            }
        }
    }
    NetClass {
        name: "Default".into(),
        nets: inherited
            .into_iter()
            .filter_map(|(net, bits)| (bits.count_ones() as usize != fields.len()).then_some(net))
            .collect(),
    }
}

fn exact(raw: &str, zero: bool) -> Result<Microns> {
    ensure!(
        raw.ends_with("mm") || raw.ends_with("mil"),
        "unsupported dimension {raw}"
    );
    Microns::parse(raw, "")
        .filter(|v| *v <= Microns::MAX && (zero || v.valid()))
        .with_context(|| format!("Invalid dimension {raw}"))
}
fn limits(c: &Node) -> Result<Size> {
    let mut result = [None; 3];
    for bound in c.items().iter().skip(2) {
        let key = bound.atom(0)?;
        let slot = ["min", "opt", "max"]
            .iter()
            .position(|&k| k == key)
            .context("unknown size bound")?;
        result[slot] = Some(exact(c.scalar(key)?, c.atom(1)? == "length")?);
    }
    ensure!(result.iter().any(Option::is_some), "missing size bounds");
    ensure!(
        result.into_iter().flatten().is_sorted(),
        "contradictory size bounds"
    );
    Ok(result)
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
    let name = names::decode(quoted(value)?);
    let net = *names.get(&name).context("unknown timing net")?;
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
        path.length_rule = Some(n.atom(1)?.into());
        path.min_um = lo;
        path.max_um = hi
    }
    path.max_vias = path.max_vias.or(vias);
    Ok(())
}
fn selected_layers(n: &Node, layers: &[Layer]) -> Result<Option<Vec<Layer>>> {
    if n.children("layer").next().is_none() {
        return Ok(None);
    }
    let key = n.scalar("layer")?;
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
    Ok(Some(selected))
}

fn header(n: &Node) -> Result<()> {
    let name = n.atom(1)?;
    ensure!(
        !name.is_empty()
            && name.trim() == name
            && !name.chars().any(char::is_control)
            && name.len() <= 110,
        "invalid or long name"
    );
    let mut seen = BTreeSet::new();
    for field in n.items().iter().skip(2) {
        let key = field.atom(0)?;
        match key {
            "condition" | "layer" => {
                n.scalar(key)?;
            }
            "severity" => ensure!(n.scalar(key)? == "error", "unsupported severity"),
            "constraint" => {
                let kind = field.atom(1)?;
                ensure!(seen.insert(kind), "repeated {kind} constraint");
                if matches!(
                    kind,
                    "length" | "track_width" | "via_diameter" | "hole_size"
                ) {
                    limits(field)?;
                }
                if kind == "clearance" {
                    ensure!(field.items().len() == 3, "expected one clearance minimum");
                    exact(field.scalar("min")?, true)?;
                }
            }
            _ => bail!("unsupported rule property {key}"),
        }
    }
    ensure!(
        n.children("constraint").next().is_some(),
        "missing constraint"
    );
    Ok(())
}

fn exact_net_pair(n: &Node, names: &BTreeMap<String, Id>) -> Result<Option<[Id; 2]>> {
    let Some(cond) = n.children("condition").next() else {
        return Ok(None);
    };
    let expr = cond.atom(1)?;
    if !expr.contains("B.NetName") {
        return Ok(None);
    }
    let mut ids = [None; 2];
    for term in expr.split("&&") {
        let (attr, value) = term
            .split_once("==")
            .context("need exact net conjunction")?;
        let side = match attr.trim() {
            "A.NetName" => 0,
            "B.NetName" => 1,
            _ => bail!("mixed binary scope"),
        };
        ensure!(ids[side].is_none(), "repeated net operand");
        let name = quoted(value)?;
        ensure!(!name.is_empty(), "empty net");
        ensure!(!name.contains(['*', '?']), "wildcard net");
        ids[side] = Some(
            *names
                .get(&names::decode(name))
                .with_context(|| format!("unmatched net {name}"))?,
        );
    }
    let [Some(a), Some(b)] = ids else {
        bail!("need both net operands")
    };
    ensure!(a != b, "need distinct nets");
    Ok(Some([a, b]))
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
    let binary = exact_net_pair(n, names)?;
    if let Some([a, b]) = binary {
        row.net = Some(a);
        row.opposing_net = Some(b);
    }
    let mut via_only = false;
    if binary.is_none() && pair.is_none() && n.children("condition").next().is_some() {
        for term in n.value("condition")?.split("&&").map(str::trim) {
            if let Some((attr, rhs)) = term.split_once("!=")
                && attr.trim() == "A.NetName"
            {
                let excluded = *names
                    .get(&names::decode(quoted(rhs)?))
                    .context("unmatched excluded net")?;
                ensure!(!row.exclude_nets.contains(&excluded), "duplicate exclusion");
                row.exclude_nets.push(excluded);
                continue;
            }
            let class = if let Some(v) = term
                .strip_prefix("A.inNetClass(")
                .or_else(|| term.strip_prefix("A.hasNetclass("))
                .and_then(|s| s.strip_suffix(')'))
            {
                quoted(v)?
            } else {
                let (attr, rhs) = term.split_once("==").context("unsupported scope")?;
                let v = quoted(rhs)?;
                match attr.trim() {
                    "A.NetName" => {
                        ensure!(row.net.is_none(), "repeated net");
                        row.net = Some(*names.get(&names::decode(v)).context("unmatched net")?);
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
        if kind == "clearance" {
            ensure!(
                c.items().len() == 3 && row.clearance.is_none(),
                "expected one clearance minimum"
            );
            c.scalar("min")?;
            row.ordered_clearance = true;
        }
        if pair.is_some() || binary.is_some() {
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
            let floor = exact(raw, true)?;
            if let Some(key) = pair {
                row.pair_um.insert(key.into(), floor);
            } else {
                row.pair_um
                    .extend(eda_model::routing::PAIRS.map(|k| (k.to_owned(), floor)));
            }
            continue;
        }
        match kind {
            "track_angle" if p.planning.min_angle_deg.is_some() => {}
            "length" | "via_count" => {}
            "track_width" if !via_only => row.width = Some(limits(c)?),
            "via_diameter" => row.diameter = Some(limits(c)?),
            "hole_size" if via_only => row.drill = Some(limits(c)?),
            "clearance" if !via_only => {
                let raw = c.scalar("min")?;
                row.clearance = Some(exact(raw, true)?);
            }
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
    let Some(selected) = selected_layers(n, layers)? else {
        return Ok(vec![row]);
    };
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
    for element in doc.items().iter().skip(1) {
        if !matches!(element.atom(0), Ok("rule" | "version")) {
            rule_notes.insert(format!(
                "Review unsupported rule file entry {} · expected rule or version.",
                element.atom(0).unwrap_or("(unnamed)")
            ));
        }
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
            class_default: true,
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
    if doc
        .children("rule")
        .any(|r| r.value("condition").is_ok_and(|s| s.contains("'Default'")))
        && !p
            .classes
            .iter()
            .any(|c| c.name.eq_ignore_ascii_case("Default"))
    {
        p.classes.push(default_class(settings, names, &p));
    }
    let defaults_pair = std::mem::take(&mut pcb.board.signals.rules);
    {
        let notes = &mut *rule_notes;
        for n in doc.children("rule").collect::<Vec<_>>().into_iter().rev() {
            let differential = n
                .children("constraint")
                .any(|c| matches!(c.atom(1), Ok("diff_pair_gap" | "diff_pair_uncoupled")));
            let checked = header(n).and_then(|()| {
                if differential {
                    differential_rule(n, pcb, names)
                } else {
                    Ok(())
                }
            });
            if let Err(e) = checked {
                notes.insert(format!(
                    "Review custom rule {} · {e}. No broader override applied.",
                    n.atom(1).unwrap_or("(unnamed)")
                ));
                continue;
            }
            if differential {
                continue;
            }
            if let Some((name, gap)) = super::internal_gap(n)
                && pcb.components.iter().any(|c| c.designator == name)
            {
                for later in p.rules.iter().filter(|r| r.opposing_net.is_some()) {
                    notes.insert(format!("Review custom rule {} · internal pad clearance {} takes precedence inside {name}. Verify any shared pad pairs manually.",later.name,n.atom(1)?));
                }
                notes.insert(format!(
                    "{}: internal pad clearance {gap} µm on {name} only.",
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
    pcb.board.signals.rules.extend(defaults_pair);
    let mut used_signal = BTreeSet::new();
    for row in &mut pcb.board.signals.rules {
        let base = row.name.clone();
        let mut i = 1;
        while !used_signal.insert(row.name.to_lowercase()) {
            i += 1;
            row.name = format!("{base} ({i})");
        }
    }
    if !p
        .rules
        .iter()
        .any(|r| r.class.as_deref() == Some("Default"))
    {
        p.classes.retain(|c| c.name != "Default");
    }
    p.rules.extend(defaults);
    let width = value(minima, "min_track_width")?;
    let clearance = value(minima, "min_clearance")?;
    let drill = value(minima, "min_through_hole_diameter")?;
    let ring = value(minima, "min_via_annular_width")?;
    if width.is_some() || clearance.is_some() {
        notes.insert("Board width and clearance minima remain independent manufacturing guards. Copperfold can flag violations KiCad accepts under a weaker custom rule or clearance tolerance. Coordinates use a 2.54 nm grid.".into());
    }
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
            manufacturing: true,
            laser: Some(false),
            diameter: Some([Some(diameter), None, None]),
            ..Default::default()
        });
    }
    if let Some(drill) = drill {
        p.rules.push(Rule {
            name: "KiCad minimum through drill".into(),
            manufacturing: true,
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
                manufacturing: true,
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

/// Resolve source spellings before using native physical IDs. Never discover
/// extra pairs from the rest of the board, or infer a wildcard's intent.
fn differential_rule(n: &Node, pcb: &mut Pcb, names: &BTreeMap<String, Id>) -> Result<()> {
    use eda_model::signals::{Pair, Rule};
    let scope = n
        .scalar("condition")?
        .trim()
        .strip_prefix("A.inDiffPair(")
        .and_then(|s| s.strip_suffix(')'))
        .context("need literal A.inDiffPair scope")?;
    let decoded = names::decode(quoted(scope)?);
    let name = decoded.as_str();
    ensure!(
        !name.is_empty()
            && !name.contains(['*', '?'])
            && name.trim() == name
            && name.len() <= 160
            && !name.chars().any(char::is_control),
        "unsupported pair name or wildcard"
    );
    // KiCad accepts an optional separator before the polarity and
    // optional trailing index. More than one matched index is ambiguous.
    let mut candidates = Vec::new();
    for (net, &id) in names {
        let Some(suffix) = net.strip_prefix(name) else {
            continue;
        };
        let polarity = suffix.strip_prefix('_').unwrap_or(suffix);
        let Some((positive, negative)) = [('P', 'N'), ('+', '-')]
            .into_iter()
            .find(|(pos, _)| polarity.starts_with(*pos))
        else {
            continue;
        };
        let index = &polarity[positive.len_utf8()..];
        let digits = index.strip_prefix('_').unwrap_or(index);
        if (!index.is_empty() && digits.is_empty()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let root = &net[..net.len() - polarity.len()];
        if let Some(&other) = names.get(&format!("{root}{negative}{index}")) {
            candidates.push((id, other));
        }
    }
    let &[(positive, negative)] = candidates.as_slice() else {
        bail!("missing or ambiguous complementary nets for {name}")
    };
    ensure!(positive != negative, "pair members resolve to one net");
    let name = pcb
        .board
        .signals
        .pairs
        .iter()
        .find(|p| p.nets() == [positive, negative])
        .map_or(name, |p| p.name.as_str());
    let pair = Pair {
        name: name.into(),
        positive,
        negative,
        class: String::new(),
        schematic: false,
    };
    let mut row = Rule {
        name: n.atom(1)?.into(),
        pair: name.into(),
        kicad_window: true,
        ..Default::default()
    };
    for c in n.children("constraint") {
        match c.atom(1)? {
            "diff_pair_gap" if [row.min_gap_um, row.gap_um, row.max_gap_um] == [None; 3] => {
                for bound in c.items().iter().skip(2) {
                    let key = bound.atom(0)?;
                    ensure!(matches!(key, "min" | "opt" | "max"), "unknown gap bound");
                    c.scalar(key)?;
                }
                let mut gap = [None; 3];
                for (i, key) in ["min", "opt", "max"].iter().enumerate() {
                    if c.children(key).next().is_some() {
                        gap[i] = Some(exact(c.scalar(key)?, false)?);
                    }
                }
                ensure!(gap.iter().any(Option::is_some), "missing gap bounds");
                ensure!(
                    gap.into_iter().flatten().is_sorted(),
                    "contradictory gap bounds"
                );
                [row.min_gap_um, row.gap_um, row.max_gap_um] = gap;
            }
            "diff_pair_uncoupled" if row.uncoupled_um.is_none() && c.items().len() == 3 => {
                let max = c.scalar("max")?;
                row.uncoupled_um = Some(exact(max, true)?);
            }
            kind => bail!("unsupported or repeated {kind} constraint"),
        }
    }
    let layers = selected_layers(n, &pcb.board.layers())?;
    if let Some(ls) = &layers {
        ensure!(
            ls.iter().all(|&l| pcb.board.signal(l)),
            "non-signal pair layer"
        );
    }
    let plan = &mut pcb.board.signals;
    if !plan.pairs.contains(&pair) {
        ensure!(
            !plan
                .pairs
                .iter()
                .any(|p| p.name.to_lowercase() == pair.name.to_lowercase()
                    || p.nets().iter().any(|id| pair.nets().contains(id))),
            "ambiguous pair identity"
        );
        plan.pairs.push(pair);
    }
    if let Some(layers) = layers {
        plan.rules.extend(layers.into_iter().map(|layer| Rule {
            layer: Some(layer),
            name: format!("{} · {}", row.name, layer.key()),
            ..row.clone()
        }));
    } else {
        plan.rules.push(row);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ambiguous_indexed_pair_does_not_assign_any_rule() {
        let n=Node::parse(r#"(rule "clock" (condition "A.inDiffPair('CLK')") (constraint diff_pair_gap (max 2mm)))"#).unwrap();
        let mut s = crate::fixture::empty_project("Groups");
        let mut nets = BTreeMap::new();
        for key in ["CLK_P", "CLK_N", "CLK+1", "CLK-1"] {
            nets.insert(key.to_string(), Id::new_v4());
        }
        assert!(differential_rule(&n, &mut s.pcb, &nets).is_err());
        assert!(s.pcb.board.signals.empty());
        nets.remove("CLK_P");
        nets.remove("CLK_N");
        differential_rule(&n, &mut s.pcb, &nets).unwrap();
        assert_eq!(
            s.pcb.board.signals.pairs[0].nets(),
            [nets["CLK+1"], nets["CLK-1"]]
        );
    }
}
