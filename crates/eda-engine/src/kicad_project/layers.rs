//! Keep source declarations separate from physical foil order. A mapping
//! permutes authored positive artwork, never the laminate or drill program.
use super::*;
use eda_model::{ProjectState, pcb::Board, primitive::Face, stack::preset};
use layout::microns;

#[derive(Clone, Default, Serialize)]
pub struct LayerMapping {
    pub rows: Vec<MappingRow>,
    pub locks: BTreeSet<String>,
    pub stack: Vec<String>,
    pub changed: bool,
}

impl LayerMapping {
    pub(super) fn empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[derive(Clone, Serialize)]
pub struct MappingRow {
    pub key: Option<u16>,
    pub name: String,
    pub kind: String,
    pub alias: Option<String>,
    pub copper: Option<Layer>,
    pub target: Option<Layer>,
    pub destination: String,
    pub artwork: String,
    #[serde(skip)]
    pub(super) drawing_count: usize,
    pub warning: Option<String>,
}

impl MappingRow {
    fn new(name: &str, key: Option<u16>, kind: &str, alias: Option<&str>) -> Self {
        let copper = copper_layer(name);
        let destination = match name {
            "F.SilkS" => "Top Overlay",
            "B.SilkS" => "Bottom Overlay",
            "F.Mask" => "Top Solder Mask",
            "B.Mask" => "Bottom Solder Mask",
            "F.Paste" => "Top Paste",
            "B.Paste" => "Bottom Paste",
            "Edge.Cuts" => "Board Outline",
            _ => "",
        };
        let warning = if copper.is_none() && destination.is_empty() {
            Some(format!(
                "{name} has no native plot layer. Recreate required artwork before release."
            ))
        } else if kind == "power" {
            Some(format!(
                "{name} is marked power. Check plane intent. Only positive copper is imported."
            ))
        } else {
            None
        };
        Self {
            key,
            name: name.into(),
            kind: kind.into(),
            alias: alias.map(String::from),
            copper,
            target: copper,
            destination: destination.into(),
            artwork: String::new(),
            drawing_count: 0,
            warning,
        }
    }

    pub fn label(&self) -> String {
        let class = if self.copper.is_some() {
            "Conductive"
        } else {
            "Nonconductive"
        };
        let alias = self
            .alias
            .as_ref()
            .map(|a| format!(" · {a}"))
            .unwrap_or_default();
        let inferred = if self.key.is_none() {
            " · inferred"
        } else {
            ""
        };
        format!("{class} '{}' ({}){alias}{inferred}", self.name, self.kind)
    }
}

fn canonical(layer: Layer) -> String {
    match layer {
        Layer::TopCopper => "F.Cu".into(),
        Layer::BottomCopper => "B.Cu".into(),
        Layer::Inner(i) => format!("In{i}.Cu"),
        _ => unreachable!("only copper has a stack position"),
    }
}

fn declarations(doc: &Node) -> Result<Vec<MappingRow>> {
    let mut rows = Vec::new();
    let mut names = BTreeSet::new();
    let mut keys = BTreeSet::new();
    if doc.children("layers").next().is_some() {
        for entry in doc.one("layers")?.items().iter().skip(1) {
            let key = entry.atom(0)?.parse::<u16>().context("Invalid layer key")?;
            let name = entry.atom(1)?;
            let kind = entry.atom(2)?;
            ensure!(keys.insert(key), "Duplicate layer key {key} at {name}");
            ensure!(
                !name.trim().is_empty() && names.insert(name),
                "Missing or duplicate layer name '{name}'"
            );
            let alias = match entry.items().len() {
                3 => None,
                4 => Some(entry.atom(3)?),
                5 if entry.atom(3)? == "hide" => Some(entry.atom(4)?),
                _ => bail!("Ambiguous layer declaration for {name}"),
            }
            .filter(|a| !matches!(*a, "" | "hide"));
            if name.ends_with(".Cu") || matches!(kind, "signal" | "power" | "mixed" | "jumper") {
                let foil =
                    copper_layer(name).with_context(|| format!("Unknown copper layer {name}"))?;
                ensure!(
                    foil.bit() != 0
                        && canonical(foil) == name
                        && matches!(kind, "signal" | "power" | "mixed" | "jumper"),
                    "Ambiguous copper layer {name} ({kind})"
                );
            } else {
                ensure!(
                    kind == "user"
                        || matches!(kind, "front" | "back")
                            && name.starts_with("User.")
                            && crate::drawings::supported(name),
                    "Unsupported layer class {kind} on {name}"
                );
            }
            rows.push(MappingRow::new(name, Some(key), kind, alias));
        }
    }
    let copper: Vec<_> = rows.iter().filter(|r| r.copper.is_some()).collect();
    if copper.is_empty() {
        ensure!(
            !keys.contains(&0) && !keys.contains(&31) && !keys.contains(&2),
            "Ambiguous default outer layer keys"
        );
        rows.splice(
            0..0,
            ["F.Cu", "B.Cu"].map(|n| MappingRow::new(n, None, "signal", None)),
        );
    } else {
        ensure!(
            (2..=64).contains(&copper.len()),
            "Invalid copper layer count {}",
            copper.len()
        );
        // KiCad uses both the legacy 0/1…/31 and newer even 0/4…/2 keys.
        let modern = copper.last().is_some_and(|r| r.key == Some(2));
        for (i, (r, foil)) in copper.iter().zip(preset(copper.len() as u8)).enumerate() {
            let key = match foil.layer {
                Layer::TopCopper => 0,
                Layer::BottomCopper if modern => 2,
                Layer::BottomCopper => 31,
                _ if modern => 2 * i + 2,
                _ => i,
            };
            ensure!(
                r.copper == Some(foil.layer) && r.key == Some(key as u16),
                "Ambiguous copper order or key for {}. Expected {} at {key}",
                r.name,
                canonical(foil.layer)
            );
        }
    }
    for r in &rows {
        if let Some(alias) = &r.alias {
            ensure!(
                !rows.iter().any(|other| other.name != r.name
                    && &other.name == alias
                    && (r.copper.is_some() || other.copper.is_some())),
                "Ambiguous copper alias {alias} on {}",
                r.name
            );
        }
    }
    Ok(rows)
}

// Validate the whole scope before any object-specific reader can select
// one spelling and silently ignore another. Applies to embedded zones too.
fn validate_scope(n: &Node, tag: &str) -> Result<()> {
    let single = n.children("layer").count();
    let multi = n.children("layers").count();
    ensure!(single + multi <= 1, "Ambiguous {tag} layers");
    match tag {
        "zone" => ensure!(single + multi == 1, "Missing zone layers"),
        "via" | "pad" => {
            ensure!(multi == 1, "Expected {tag} layer list");
            kicad::protection::land_policy(n)?;
            if tag == "via" {
                for field in n.items().iter().skip(1).filter_map(|f| f.atom(0).ok()) {
                    ensure!(
                        matches!(
                            field,
                            "at" | "size"
                                | "drill"
                                | "layers"
                                | "net"
                                | "uuid"
                                | "tstamp"
                                | "locked"
                                | "free"
                                | "remove_unused_layers"
                                | "keep_end_layers"
                                | "zone_layer_connections"
                                | "start_end_only"
                                | "tenting"
                                | "covering"
                                | "plugging"
                                | "capping"
                                | "filling"
                                | "teardrops"
                        ),
                        "Unsupported via field {field}. Check via lands and drill span."
                    );
                }
            }
        }
        "segment" | "arc" | "filled_polygon" | "footprint" => {
            ensure!(multi == 0, "Unexpected {tag} layer list")
        }
        _ => (),
    }
    if single == 1
        && matches!(
            tag,
            "segment" | "arc" | "zone" | "filled_polygon" | "footprint"
        )
    {
        n.scalar("layer")?;
    }
    Ok(())
}

fn references(n: &Node, map: &mut LayerMapping) -> Result<()> {
    let Ok(tag) = n.atom(0) else { return Ok(()) };
    validate_scope(n, tag)?;
    match tag {
        "layers" | "layer" => {
            let end = if tag == "layer" { 2 } else { n.items().len() };
            for i in 1..end {
                let name = n.atom(i)?;
                if name == "*.Cu" || name == "F&B.Cu" {
                    continue;
                }
                let pair = ["F.Mask", "B.Mask"];
                let names = if name == "*.Mask" {
                    &pair[..]
                } else {
                    std::slice::from_ref(&name)
                };
                for &s in names {
                    if !map.rows.iter().any(|r| r.name == s) {
                        ensure!(
                            !s.ends_with(".Cu"),
                            "Unknown copper {s} outside layer stack"
                        );
                        map.rows.push(MappingRow::new(s, None, "user", None));
                    }
                }
            }
            return Ok(());
        }
        "padstack"
        | "zone_layer_connections"
        | "secondary_drill"
        | "tertiary_drill"
        | "front_post_machining"
        | "back_post_machining" => bail!("Layer-dependent {tag} cannot be represented safely"),
        "layer_properties" | "rule" => {
            map.locks.insert(format!(
                "Layer-dependent {tag} requires the original stack."
            ));
        }
        "negative" | "plane" | "polarity" => bail!("Unsupported plane or polarity field {tag}"),
        _ => (),
    }
    for child in n.items().iter().skip(1) {
        if matches!(tag, "via" | "pad") && child.atom(0).ok() == Some("zone_layer_connections") {
            continue;
        }
        if tag == "pad" && child.atom(0).ok() == Some("padstack") {
            kicad::protection::pad(n)
                .with_context(|| format!("Check pad {} padstack", n.atom(1).unwrap_or("?")))?;
            continue;
        }
        references(child, map)?;
    }
    Ok(())
}

fn thickness(node: &Node) -> Result<Option<eda_model::Microns>> {
    if node.children("thickness").next().is_none() {
        return Ok(None);
    }
    let n = node.one("thickness")?;
    ensure!(
        n.items().len() == 2 || n.items().len() == 3 && n.atom(2)? == "locked",
        "Invalid thickness"
    );
    let raw = n.atom(1)?;
    let value = eda_model::Microns::parse(raw, "mm")
        .filter(|v| *v <= eda_model::Microns::MAX)
        .with_context(|| format!("Invalid thickness {raw}"))?;
    ensure!(
        (raw.parse::<f64>()? * 1e6 - value.nm() as f64).abs() < 0.00001,
        "Use nm precision in stack thickness"
    );
    Ok(Some(value))
}
fn sublayers(layer: &Node) -> Result<Vec<Node>> {
    let mut out = vec![];
    let name = layer.atom(1)?;
    for fields in layer.items()[2..].split(|v| matches!(v,Node::Atom(s) if s=="addsublayer")) {
        ensure!(
            !fields.is_empty() && (out.is_empty() || name.starts_with("dielectric ")),
            "Invalid sublayer on {name}"
        );
        let mut items = layer.items()[..2].to_vec();
        items.extend_from_slice(fields);
        out.push(Node::List(items));
    }
    Ok(out)
}
pub(super) fn analyze(doc: &Node, board: &mut Board, report: &mut Conversion) -> Result<()> {
    let map = &mut report.layers;
    map.rows = declarations(doc)?;
    ensure!(
        doc.children("stackup").next().is_none(),
        "Expected stackup inside setup"
    );
    for item in doc.items().iter().skip(1) {
        if !matches!(item.atom(0), Ok("layers" | "setup")) {
            references(item, map)?;
        }
    }
    let count = map.rows.iter().filter(|r| r.copper.is_some()).count();
    let setup = doc.one("setup")?;
    let source = board.stack_details.source.get_or_insert_default();
    let total = if doc.children("general").next().is_some() {
        let general = doc.one("general")?;
        let total = thickness(general)?;
        if total.is_some() {
            source.board_mm = Some(general.value("thickness")?.into());
        }
        total
    } else {
        None
    };
    for field in setup.items().iter().skip(1) {
        if matches!(
            field.atom(0),
            Ok("plane" | "polarity" | "negative" | "rule" | "padstack")
        ) {
            references(field, map)?;
        }
    }
    if setup.children("stackup").next().is_some() {
        let stack = setup.one("stackup")?;
        for field in stack.items().iter().skip(1) {
            ensure!(
                matches!(
                    field.atom(0)?,
                    "layer"
                        | "copper_finish"
                        | "dielectric_constraints"
                        | "edge_connector"
                        | "castellated_pads"
                        | "edge_plating"
                ),
                "Unknown stack entry {}",
                field.atom(0)?
            );
        }
        let mut rows = preset(count as u8);
        for field in stack.items().iter().skip(1) {
            let key = field.atom(0)?;
            if key != "layer" {
                let v = stack.scalar(key)?;
                ensure!(!v.chars().any(char::is_control), "Invalid process value");
                source.stack.push(format!("{key} · {v}"));
                if key == "copper_finish" {
                    board.stack_details.finish = v.to_owned();
                }
            }
        }
        let mut i = 0;
        let mut seen = BTreeSet::new();
        for l in stack.children("layer") {
            let name = l.atom(1)?;
            ensure!(seen.insert(name), "Duplicate stack layer {name}");
            let pieces = sublayers(l)?;
            for (sub, l) in pieces.iter().enumerate() {
                let mut facts = vec![];
                for field in l.items().iter().skip(2) {
                    ensure!(
                        matches!(
                            field.atom(0)?,
                            "type"
                                | "thickness"
                                | "material"
                                | "epsilon_r"
                                | "loss_tangent"
                                | "color"
                        ),
                        "Unsupported field {} on stack layer {name}",
                        field.atom(0)?
                    );
                    let key = field.atom(0)?;
                    let value = field.atom(1)?;
                    ensure!(
                        !value.chars().any(char::is_control),
                        "Invalid stack field on {name}"
                    );
                    facts.push(format!(
                        "{key} {value}{}",
                        if field.atom(2).ok() == Some("locked") {
                            " locked"
                        } else {
                            ""
                        }
                    ));
                }
                let optional = |key: &str| -> Result<Option<&str>> {
                    l.children(key).next().map(|_| l.scalar(key)).transpose()
                };
                for key in ["loss_tangent", "epsilon_r"] {
                    if let Some(raw) = optional(key)? {
                        let value = raw.parse::<f64>()?;
                        ensure!(
                            value.is_finite()
                                && (value > 0. || (key == "loss_tangent" && value == 0.)),
                            "Invalid {key} on {name}"
                        );
                    }
                }
                optional("color")?;
                let material = optional("material")?.filter(|s| !s.trim().is_empty());
                let kind = optional("type")?;
                let depth = thickness(l)?;
                if depth.is_none() {
                    facts.push("thickness unspecified".into());
                }
                source.stack.push(format!(
                    "{name}{} · {}",
                    if pieces.len() > 1 {
                        format!(" sublayer {}", sub + 1)
                    } else {
                        String::new()
                    },
                    facts.join(" · ")
                ));
                if let Some(layer) = copper_layer(name) {
                    ensure!(
                        rows.get(i).is_some_and(|r| r.layer == layer)
                            && canonical(layer) == name
                            && kind.is_none_or(|k| k == "copper"),
                        "Unexpected copper stack order or type at {name}"
                    );
                    if let Some(m) = material {
                        board.stack_details.foils.insert(layer.key(), m.into());
                    }
                    if let Some(d) = depth {
                        ensure!(d.valid(), "Zero copper thickness on {name}");
                        rows[i].copper_um = d;
                    } else {
                        report
                            .notices
                            .insert(format!("{name} thickness absent. Review estimated copper."));
                    }
                    rows[i].dielectric_um = Default::default();
                    i += 1;
                } else if matches!(
                    name,
                    "F.Mask" | "B.Mask" | "F.Paste" | "B.Paste" | "F.SilkS" | "B.SilkS"
                ) {
                    let expected = match name {
                        "F.SilkS" => "Top Silk Screen",
                        "B.SilkS" => "Bottom Silk Screen",
                        "F.Mask" => "Top Solder Mask",
                        "B.Mask" => "Bottom Solder Mask",
                        "F.Paste" => "Top Solder Paste",
                        "B.Paste" => "Bottom Solder Paste",
                        _ => unreachable!(),
                    };
                    ensure!(
                        i == if name.starts_with('F') { 0 } else { count }
                            && kind.is_none_or(|k| k == expected),
                        "Unexpected stack surface {name}. Expected {expected} on its own side"
                    );
                    if !map.rows.iter().any(|r| r.name == name) {
                        map.rows.push(MappingRow::new(name, None, "user", None));
                    }
                    if name.ends_with(".Mask") {
                        let mask = &mut board.stack_details.masks[usize::from(name == "B.Mask")];
                        if let Some(m) = material {
                            mask.material = m.into()
                        }
                        mask.thickness_um = depth;
                    } else {
                        report.notices.insert(format!("{name} retained as a source process row. No effect on board thickness or openings."));
                    }
                } else {
                    ensure!(
                        (1..count).contains(&i)
                            && name
                                .strip_prefix("dielectric ")
                                .is_some_and(|s| s.parse::<u16>().is_ok())
                            && kind.is_none_or(|k| matches!(k, "core" | "prepreg" | "dielectric")),
                        "Unknown foil or dielectric {name}"
                    );
                    let row = &mut rows[i - 1];
                    if row.dielectric_um.valid() {
                        report.notices.insert("Multiple dielectrics combined into one gap. Review effective material and permittivity.".into());
                    }
                    let value = depth.unwrap_or_else(|| {
                        report.notices.insert(format!(
                            "{name} thickness absent. Review estimated dielectric."
                        ));
                        preset(count as u8)[i - 1].dielectric_um
                    });
                    ensure!(value.valid(), "Zero dielectric thickness on {name}");
                    row.dielectric_um =
                        eda_model::Microns::from_nm(row.dielectric_um.nm() + value.nm())
                            .context("Invalid dielectric")?;
                    if let Some(m) = material {
                        row.material = m.into()
                    }
                    if optional("epsilon_r")?.is_some() {
                        row.dk_milli = microns(l, "epsilon_r")?;
                    }
                }
            }
        }
        ensure!(
            i == count && rows[..count - 1].iter().all(|r| r.dielectric_um.valid()),
            "Incomplete copper stack or missing dielectric"
        );
        let rigid = rows
            .iter()
            .map(|r| r.copper_um.nm() + r.dielectric_um.nm())
            .sum::<u64>();
        if let Some(mm) = &source.board_mm
            && eda_model::Microns::parse(mm, "mm").is_some_and(|v| v.nm() != rigid)
        {
            let text = format!(
                "Source board {mm} mm differs from {:.6} mm copper and dielectric total. Masks, paste and inks excluded. Review with fabricator.",
                rigid as f64 / 1e6
            );
            report.notices.insert(text.clone());
            source.stack.push(text);
        }
        board.stack = rows;
        board.copper_layers = count as u8;
    } else {
        if count > 2 || total.is_some() {
            board.stack = preset(count as u8);
            board.copper_layers = count as u8;
        }
        if let Some(total) = total {
            // With no explicit stack, retain the nominal foils and distribute
            // the remaining nanometres evenly. Never round away the total.
            let foils = board.stack.iter().map(|r| r.copper_um.nm()).sum::<u64>();
            let gaps = (count - 1) as u64;
            ensure!(
                (foils + gaps..=50_000_000).contains(&total.nm()),
                "Board thickness {total} µm cannot accommodate {count} estimated 35 µm foils and positive dielectric gaps within the 50 mm limit. Supply a valid stackup and rescan."
            );
            let gap_total = total.nm() - foils;
            for (i, row) in board.stack[..count - 1].iter_mut().enumerate() {
                row.dielectric_um = eda_model::Microns::from_nm(
                    gap_total / gaps + u64::from((i as u64) < gap_total % gaps),
                )
                .context("Unsupported estimated dielectric thickness")?;
            }
            let note = format!(
                "Estimated stack uses source thickness {} mm, {count} nominal 35 µm copper foils and FR-4 in each dielectric gap. Verify foil and dielectric thicknesses with the fabricator.",
                source.board_mm.as_deref().unwrap_or_default()
            );
            source.stack.push(note.clone());
            report.notices.insert(note);
        }
        report
            .notices
            .insert("Missing stackup. Review estimated dielectric and copper thicknesses.".into());
    }
    drawings::map(board, map)?;
    for row in &map.rows {
        if let Some(warning) = &row.warning {
            report.notices.insert(warning.clone());
        }
    }
    Ok(())
}

pub(super) fn inspect_rules(doc: &Node, map: &mut LayerMapping) {
    for rule in doc.children("rule") {
        if rule.children("layer").next().is_some()
            || rule.children("condition").any(|c| {
                c.atom(1)
                    .is_ok_and(|v| v.to_ascii_lowercase().contains("layer") || v.contains(".Cu"))
            })
        {
            map.locks.insert(format!(
                "Layer-scoped rule '{}' requires the original mapping.",
                rule.atom(1).unwrap_or("?")
            ));
        }
    }
}

pub(super) fn describe(state: &ProjectState, report: &mut Conversion) {
    let pcb = &state.pcb;
    let board = &pcb.board;
    let map = &mut report.layers;
    for via in pcb
        .vias
        .iter()
        .cloned()
        .chain(crate::primitive::free_vias(board))
    {
        if via.layer_mask != 3 || via.micro == Some(true) {
            let span = board
                .layers()
                .into_iter()
                .filter(|l| board.expand(via.layer_mask) & l.bit() != 0)
                .map(canonical)
                .collect::<Vec<_>>();
            map.locks.insert(format!(
                "Partial or microvia span {} requires fixed contacts.",
                span.join(" – ")
            ));
        }
    }
    let stack = board.stackup();
    if stack.iter().any(|r| {
        r.plane.is_some()
            || r.via_types
                .iter()
                .any(|v| v.micro || !v.lands_um.is_empty())
    }) {
        map.locks
            .insert("Plane or via construction depends on physical foil order.".into());
    }
    if board.routing.rules.iter().any(|r| r.layer.is_some())
        || board.signals.rules.iter().any(|r| r.layer.is_some())
    {
        map.locks
            .insert("Layer-scoped routing rules require the original mapping.".into());
    }
    map.stack = stack
        .iter()
        .map(|r| {
            let foil = board
                .stack_details
                .foils
                .get(&r.layer.key())
                .map(String::as_str)
                .unwrap_or("copper");
            let gap = if !r.dielectric_um.valid() {
                String::new()
            } else {
                format!(" · {} µm {} below", r.dielectric_um, r.material)
            };
            format!("{} · {} µm {foil}{gap}", r.name, r.copper_um)
        })
        .collect();
    report.copper_mapping.clear();
    for row in &mut map.rows {
        let Some(layer) = row.target else { continue };
        let dest = stack.iter().find(|s| Some(s.layer) == row.target).unwrap();
        row.destination = dest.name.clone();
        report
            .copper_mapping
            .push(format!("{} to {}", row.name, dest.name));
        let face = zones::face(layer);
        row.artwork = format!(
            "{} tracks · {} arcs · {} polygons · {} fixed regions · {} keepouts",
            pcb.tracks.iter().filter(|t| t.layer == layer).count(),
            board
                .primitives
                .iter()
                .filter(|p| p.face == face && p.arc())
                .count(),
            board
                .pours
                .polygons
                .iter()
                .filter(|p| p.layer == layer)
                .count(),
            board
                .fixed_copper
                .iter()
                .filter(|p| p.layer == layer)
                .count(),
            board
                .primitives
                .iter()
                .filter(|p| p.face == face && p.keepout())
                .count()
        );
    }
}

// Compare the actual memberships of electrical islands, including regenerated
// pours and fixed copper. Equal counts alone can hide a changed pad contact.
fn islands(s: &ProjectState) -> Vec<Vec<Id>> {
    let strings: BTreeSet<_> = s
        .pcb
        .board
        .primitives
        .iter()
        .filter(|p| p.copper_text())
        .map(|p| p.id)
        .collect();
    let mut shapes = crate::geometry::copper(s);
    shapes.extend(crate::geometry::fixed_terminals(s));
    let mut by_net = BTreeMap::<_, Vec<_>>::new();
    for shape in &shapes {
        by_net.entry(shape.net_id).or_default().push(shape);
    }
    let mut result = Vec::new();
    for members in by_net.values() {
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (member, group) in members.iter().zip(crate::pours::groups(s, members)) {
            groups.entry(group).or_default().push(member.object_id);
        }
        for mut ids in groups.into_values() {
            ids.sort_unstable();
            // A live layer name can change the number of pen strokes and
            // disjoint glyphs. Compare which objects touch each other, while
            // retaining each distinct contact group and the full DRC below.
            ids.dedup_by(|a, b| a == b && strings.contains(a));
            if ids.len() == 1 && strings.contains(&ids[0]) {
                continue;
            }
            result.push(ids);
        }
    }
    result.sort_unstable();
    result
}

/// Apply destinations in source copper order to an unmodified analysis.
/// Surface layers, all-layer through holes and the physical stack stay fixed.
pub fn remap_layers(
    state: &ProjectState,
    original: &Conversion,
    targets: &[Layer],
) -> Result<(ProjectState, Conversion)> {
    let layers = state.pcb.board.layers();
    ensure!(
        !original.layers.changed
            && original
                .layers
                .rows
                .iter()
                .filter_map(|r| r.copper)
                .eq(layers.iter().copied()),
        "Use the original analyzed board"
    );
    ensure!(
        targets.len() == layers.len(),
        "Missing or extra copper destinations"
    );
    let mut seen = BTreeSet::new();
    for (&from, &to) in layers.iter().zip(targets) {
        ensure!(
            layers.contains(&to) && seen.insert(to.bit()),
            "Absent or duplicate destination {}",
            to.key()
        );
        ensure!(
            from == to || matches!((from, to), (Layer::Inner(_), Layer::Inner(_))),
            "Surface sides cannot move"
        );
    }
    if layers == targets {
        return Ok((state.clone(), original.clone()));
    }
    ensure!(
        original.layers.locks.is_empty(),
        "Cannot swap artwork. {}",
        original
            .layers
            .locks
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(" ")
    );
    let mut mapped = state.clone();
    let mut report = original.clone();
    let pcb = &mut mapped.pcb;
    let translate = |layer: Layer| -> Result<Layer> {
        let i = layers
            .iter()
            .position(|l| *l == layer)
            .context("Copper outside layer stack")?;
        Ok(targets[i])
    };
    for t in &mut pcb.tracks {
        t.layer = translate(t.layer)?;
    }
    for p in &mut pcb.board.primitives {
        if let Face::Inner(i) = p.face {
            ensure!(
                p.arc() || p.keepout() || p.copper_text() || p.mark.is_some(),
                "Unsupported inner primitive"
            );
            p.face = zones::face(translate(Layer::Inner(i))?);
        }
    }
    for group in &mut pcb.board.patterns {
        group.layer = translate(group.layer)?;
        for lane in &mut group.lanes {
            for t in &mut lane.tracks {
                t.layer = group.layer;
            }
            for a in &mut lane.arcs {
                a.face = zones::face(group.layer);
            }
        }
    }
    for policy in pcb.board.land_policies.values_mut() {
        let remap = |mask: u64| {
            layers
                .iter()
                .zip(targets)
                .filter(|(a, _)| a.bit() & mask != 0)
                .fold(0, |m, (_, b)| m | b.bit())
        };
        policy.source_zones = policy.source_zones.map(remap);
        policy.repoured = remap(policy.repoured);
    }
    for p in &mut pcb.board.pours.polygons {
        p.layer = translate(p.layer)?;
    }
    for p in &mut pcb.board.fixed_copper {
        p.layer = translate(p.layer)?;
    }
    for row in &mut report.layers.rows {
        row.target = row.copper.map(translate).transpose()?;
    }
    report.layers.changed = true;
    pcb.refresh_captions();
    eda_format::project_io::validate_project(&mapped)?;
    ensure!(
        original.input != Input::Project
            || crate::eco::propose(&mapped, eda_model::ProjectRevision::new_session())
                .pending_count()?
                == 0,
        "Layer swap requires an unexpected ECO"
    );
    let groups = islands(state);
    ensure!(
        islands(&mapped) == groups,
        "Layer swap changes copper connectivity. Restore source order."
    );
    let mut baseline = crate::checks::drc(state);
    for finding in &mut baseline {
        finding.foil = finding.foil.map(translate).transpose()?;
    }
    let findings = crate::checks::drc(&mapped);
    for f in &findings {
        let i = baseline.iter().position(|b| b == f).with_context(|| {
            format!("Layer swap changes DRC · {} · {}", f.rule_id, f.explanation)
        })?;
        baseline.swap_remove(i);
    }
    ensure!(
        baseline.is_empty(),
        "Layer swap changes existing DRC findings"
    );
    describe(&mapped, &mut report);
    layout::summarize_board(&mapped, &mut report, &findings);
    report.notices.insert(format!("Inner artwork exchanged. Physical foils and drill spans unchanged. {} copper groups unchanged · {} preexisting DRC findings · no new findings. Review impedance, current capacity and return paths.",groups.len(),findings.len()));
    report.refresh_geometry(&mapped, None)?;
    Ok((mapped, report))
}
