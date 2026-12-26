//! Recover a generator only from explicit source declarations. Walk each
//! lane in integer nanometres before considering any native grid collapses.
use super::*;
use eda_model::tuning::{
    Goal, Lane, Pattern, Profile, Source, SourceMember, Style, chain, reconcile,
};
use subgrid::{nm, source};

fn line(g: &Node, tag: &str) -> Result<Vec<[i64; 2]>> {
    if g.children(tag).next().is_none() {
        return Ok(vec![]);
    }
    let row = g.one(tag)?;
    ensure!(row.items().len() == 2, "Unexpected {tag} fields");
    row.one("pts")?
        .items()
        .iter()
        .skip(1)
        .map(|n| {
            ensure!(
                n.atom(0)? == "xy" && n.items().len() == 3,
                "Invalid tuning baseline"
            );
            xy(n)?;
            Ok([nm(n.atom(1)?)?, nm(n.atom(2)?)?])
        })
        .collect()
}
fn metadata(g: &Node, translation: Point) -> Result<Source> {
    let mut fields = BTreeMap::new();
    let mut unsupported = vec![];
    for n in &g.items()[1..] {
        let tag = n.atom(0)?;
        g.one(tag)?;
        match tag {
            "members" | "base_line" | "base_line_coupled" => continue,
            "origin" | "end" => {
                let p = source(n, "xy")?;
                fields.insert(tag.into(), format!("{},{} nm", p[0], p[1]));
                continue;
            }
            "type" | "name" | "uuid" | "layer" | "last_status" | "last_tuning" | "last_netname"
            | "tuning_mode" => (),
            "initial_side" => ensure!(
                matches!(g.scalar(tag)?, "right" | "left"),
                "Invalid tuning side"
            ),
            "rounded" | "single_sided" | "is_time_domain" | "override_custom_rules" | "locked" => {
                ensure!(
                    matches!(g.scalar(tag)?, "yes" | "no"),
                    "Invalid generator flag {tag}"
                )
            }
            "corner_radius_percent" => ensure!(
                g.scalar(tag)?.parse::<u32>()? <= 100,
                "Invalid radius percentage"
            ),
            "last_track_width" | "last_diff_pair_gap" | "max_amplitude" | "min_amplitude"
            | "min_spacing" | "target_length" | "target_length_min" | "target_length_max"
            | "target_delay" | "target_delay_min" | "target_delay_max" | "target_skew"
            | "target_skew_min" | "target_skew_max" => {
                nm(g.scalar(tag)?)?;
            }
            _ => {
                unsupported.push(tag.into());
                fields.insert(tag.into(), serde_json::to_string(n)?);
                continue;
            }
        }
        fields.insert(tag.into(), g.scalar(tag)?.to_owned());
    }
    let baseline_nm = line(g, "base_line")?;
    if let [first, .., last] = &baseline_nm[..] {
        for (tag, point) in [("origin", first), ("end", last)] {
            if let Ok(row) = g.one(tag) {
                ensure!(
                    row.items().len() == 2
                        && row.one("xy")?.items().len() == 3
                        && source(row, "xy")? == *point,
                    "Inconsistent tuning {tag}"
                );
            }
        }
    }
    if baseline_nm.len() < 2 {
        unsupported.push("missing baseline".into());
    }
    let coupled_nm = line(g, "base_line_coupled")?;
    Ok(Source {
        released: false,
        translation,
        fields,
        baseline_nm,
        coupled_nm,
        reconciled: false,
        unsupported,
    })
}
pub(super) fn capture(
    doc: &Node,
    pcb: &mut eda_model::Pcb,
    objects: &BTreeMap<String, Vec<Id>>,
    joins: &subgrid::Joins,
    net: impl Fn(&Node) -> Result<Id>,
    world: impl Fn(&Node) -> Result<Point>,
    report: &mut Conversion,
) -> Result<BTreeSet<Id>> {
    let mut normalized = BTreeSet::new();
    if doc.children("generated").next().is_none() {
        return Ok(normalized);
    }
    let mut definitions = BTreeMap::new();
    let mut pending = vec![doc];
    while let Some(node) = pending.pop() {
        if node.atom(0).ok() == Some("uuid")
            && let Ok(id) = node.atom(1)?.parse::<Id>()
        {
            *definitions.entry(id).or_insert(0usize) += 1;
        }
        pending.extend(node.items().iter().filter(|n| matches!(n, Node::List(_))));
    }
    let mut routes = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for n in doc.children("arc").chain(doc.children("segment")) {
        if let Ok(s) = n.scalar("uuid") {
            ensure!(routes.insert(s, n).is_none(), "Duplicate tuning route");
        }
    }
    for g in doc.children("generated") {
        let translation = world(&Node::List(vec![
            Node::Atom("xy".into()),
            Node::Atom("0".into()),
            Node::Atom("0".into()),
        ]))?;
        let mut src = metadata(g, translation)?;
        let mode = g.scalar("tuning_mode").unwrap_or("");
        if !matches!(
            mode,
            "single" | "single_ended" | "diff_pair" | "diff_pair_skew"
        ) {
            src.unsupported.push(format!("mode {mode:?}"));
        }
        let layer = copper_layer(g.scalar("layer")?).context("Invalid tuning layer")?;
        let key = g.scalar("uuid")?;
        ensure!(
            seen.insert(key) && !objects.contains_key(key),
            "Ambiguous tuning pattern {key}"
        );
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for i in 1..g.one("members")?.items().len() {
            let uuid = g.one("members")?.atom(i)?;
            ensure!(seen.insert(uuid), "Ambiguous tuning member {uuid}");
            let n = *routes.get(uuid).context("Missing tuning track or arc")?;
            ensure!(
                n.scalar("layer")? == g.scalar("layer")?,
                "Mixed tuning layers"
            );
            groups.entry(net(n)?).or_default().push(n);
        }
        ensure!(
            !groups.is_empty() && groups.len() <= 2,
            "Invalid tuning lane count"
        );
        if !mode.is_empty() && src.unsupported.iter().all(|s| !s.starts_with("mode ")) {
            ensure!(
                groups.len() == if mode == "diff_pair" { 2 } else { 1 },
                "Tuning members do not match mode {mode}"
            );
        }
        // Legacy opaque object labels do not identify editable unions.
        if mode.is_empty() && src.baseline_nm.is_empty() && key.parse::<Id>().is_err() {
            report.notices.insert(format!(
                "Tuning pattern {key} has no UUID, mode or baseline. Retained free copper only."
            ));
            continue;
        }
        let id = key.parse::<Id>()?;
        ensure!(
            definitions.get(&id) == Some(&1),
            "Duplicate generator identity"
        );
        let mut lanes = vec![];
        for (net_id, nodes) in groups {
            let mut original = vec![];
            let mut tracks = vec![];
            let mut arcs = vec![];
            let size = scalar(nodes[0], "width")?;
            let net_label = nodes[0].scalar("net")?;
            let source_name = doc
                .children("net")
                .find(|n| n.atom(1).ok() == Some(net_label))
                .and_then(|n| n.atom(2).ok())
                .unwrap_or(net_label);
            if let Ok(width) = g.scalar("last_track_width") {
                ensure!(
                    nm(width)? == size.nm() as i64,
                    "Member width differs from generator"
                );
            }
            let mut members = vec![];
            for n in nodes {
                standalone::validate_route(n, n.atom(0)?)?;
                let key = n.scalar("uuid")?;
                let uuid = key.parse::<Id>()?;
                ensure!(
                    definitions.get(&uuid) == Some(&1),
                    "Duplicate tuning route identity"
                );
                let width_nm = nm(n.scalar("width")?)?;
                ensure!(width_nm == size.nm() as i64, "Mixed tuning member widths");
                let mut points_nm = vec![source(n, "start")?];
                if n.atom(0)? == "arc" {
                    points_nm.push(source(n, "mid")?);
                }
                points_nm.push(source(n, "end")?);
                let native = objects.get(key).and_then(|v| v.first().copied());
                let mut junction = None;
                if let Some(id) = native {
                    members.push(id);
                    if let Some(t) = pcb.tracks.iter().find(|t| t.id == id) {
                        tracks.push(t.clone());
                    } else {
                        arcs.push(
                            pcb.board
                                .primitives
                                .iter()
                                .find(|a| a.id == id)
                                .context("Missing routed arc")?
                                .clone(),
                        );
                    }
                } else {
                    let at = world(n.one("start")?)?;
                    ensure!(
                        at == world(n.one("end")?)? && points_nm.len() == 2,
                        "Missing routed member"
                    );
                    junction = Some(at);
                    normalized.insert(uuid);
                }
                original.push(SourceMember {
                    uuid,
                    points_nm,
                    width_nm,
                    native,
                    junction,
                    witnesses: if native.is_none() {
                        joins.witnesses(uuid)?
                    } else {
                        vec![]
                    },
                    locked: copper_locked(n)?,
                });
            }
            let ends = chain(&original).map_err(anyhow::Error::msg)?;
            let primary = reconcile(&src.baseline_nm, ends);
            let secondary = (mode == "diff_pair")
                .then(|| reconcile(&src.coupled_nm, ends))
                .flatten();
            ensure!(
                primary.is_none() || secondary.is_none(),
                "Ambiguous tuning baseline"
            );
            let first = primary.is_some();
            if first && let Ok(name) = g.scalar("last_netname") {
                ensure!(
                    name == source_name,
                    "Tuning member net differs from generator"
                );
            }
            if primary.is_none()
                && secondary.is_none()
                && src.baseline_nm.len() >= 2
                && (mode != "diff_pair" || src.coupled_nm.len() >= 2)
            {
                ensure!(
                    ends.iter().any(|p| src.baseline_nm.contains(p)
                        || mode == "diff_pair" && src.coupled_nm.contains(p)),
                    "Tuning members are unrelated to the declared baseline"
                );
            }
            let guide = primary.or(secondary).unwrap_or_else(|| {
                src.unsupported
                    .push(format!("unmatched baseline on {net_id}"));
                vec![]
            });
            if first && src.baseline_nm != guide {
                src.reconciled = true;
                report.notices.insert(format!("Tuning pattern {id} · adjusted collinear baseline {:?} to actual attachments {guide:?} nm",src.baseline_nm));
            }
            let baseline = src
                .native_guide(&guide)
                .context("Invalid native tuning guide")?;
            let segment = baseline
                .windows(2)
                .enumerate()
                .max_by_key(|(_, p)| {
                    ((p[1].x - p[0].x) as f64).hypot((p[1].y - p[0].y) as f64) as i64
                })
                .map_or(0, |(i, _)| i);
            lanes.push((
                first,
                Lane {
                    net_id,
                    baseline,
                    segment,
                    width: size.native(),
                    width_nm: Some(size.nm() as i64),
                    members,
                    tracks,
                    arcs,
                    original,
                },
            ));
        }
        lanes.sort_by_key(|(first, _)| !*first);
        if lanes.len() == 2 && src.unsupported.is_empty() {
            ensure!(
                lanes[0].0 && !lanes[1].0,
                "Both members claim the same baseline"
            );
        }
        let lanes: Vec<_> = lanes.into_iter().map(|(_, l)| l).collect();
        let um = |tag: &str, d| -> Result<u32> {
            Ok(if g.children(tag).next().is_some() {
                microns(g, tag)?
            } else {
                d
            })
        };
        let min = um("min_amplitude", 100)?;
        let max = um("max_amplitude", 1000)?;
        ensure!(min <= max, "Invalid tuning amplitude range");
        let profile = Profile {
            goal: Goal::Height,
            height_um: min,
            min_height_um: min,
            flat_um: um("min_spacing", 500)?,
            lobes: 1,
            single_side: g.scalar("single_sided").ok() == Some("yes"),
            reverse: g.scalar("initial_side").ok() == Some("right"),
            style: if g.scalar("rounded").ok() == Some("yes") {
                Style::Rounded
            } else {
                Style::MiteredLines
            },
            radius_percent: g.scalar("corner_radius_percent").unwrap_or("100").parse()?,
            ..Profile::default()
        };
        if !src.unsupported.is_empty() {
            report.notices.insert(format!("Tuning pattern {id} · review {} before regeneration. Explode for individual edits.",src.unsupported.join(", ")));
        }
        pcb.board.patterns.push(Pattern {
            id,
            layer,
            lanes,
            source: Some(src),
            profile,
        });
    }
    ensure!(
        pcb.valid_patterns(),
        "Invalid tuning pattern membership or geometry"
    );
    Ok(normalized)
}
