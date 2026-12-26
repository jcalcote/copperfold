//! Standalone files supply one design domain. Never resolve a sibling by stem.
use super::*;
use eda_model::{DocumentKind, ProjectState};

#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Input {
    #[default]
    Project,
    Schematic,
    Board,
    Libraries,
}

impl Input {
    pub fn detect(path: &Path) -> Result<Self> {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("pro" | "sch") if path.is_file() => Ok(if legacy::ext(path, "pro") {
                Self::Project
            } else {
                Self::Schematic
            }),
            Some("kicad_pro") => Ok(Self::Project),
            Some("kicad_sch") => Ok(Self::Schematic),
            Some("kicad_pcb") => Ok(Self::Board),
            Some("sch" | "pro") => bail!(
                "Missing {}. Select a readable file or save in modern KiCad first.",
                path.display()
            ),
            Some("lib" | "brd") => bail!(
                "Select .lib on KiCad Library Files. For .brd, open and save in modern KiCad first."
            ),
            _ => bail!(
                "Choose a .kicad_pro or .pro project, .kicad_sch or .sch schematic or .kicad_pcb board."
            ),
        }
    }
    pub fn limitation(self) -> Option<&'static str> {
        match self {
            Self::Project => None,
            Self::Libraries => Some(
                "Libraries only · Open Libraries in the Projects panel. Focus the destination schematic before Place. With no sheet open, Place creates a free schematic.",
            ),
            Self::Schematic => {
                Some("Standalone schematic · No PCB. Connectivity comparison and ECO unavailable.")
            }
            Self::Board => {
                Some("Standalone PCB · No schematic. Connectivity comparison and ECO unavailable.")
            }
        }
    }
}

pub(super) fn prepare(state: &mut ProjectState, kind: Input) {
    use DocumentKind::*;
    // Copperfold stores project libraries as a pair, even for one document.
    state.symbols = eda_model::SymbolLibrary {
        id: state.symbols.id,
        ..Default::default()
    };
    state.footprints = eda_model::FootprintLibrary {
        id: state.footprints.id,
        ..Default::default()
    };
    if kind == Input::Schematic {
        state.pcb = Default::default();
        state.output_job = Default::default();
        state.manifest.constraints.clear();
        state
            .manifest
            .documents
            .retain(|d| !matches!(d.kind, Pcb | OutputJob));
    } else {
        state.schematic = Default::default();
        state.manifest.documents.retain(|d| d.kind != Schematic);
    }
    state.manifest.update_membership();
}

// Match the complete fields, including bare legacy flags. Reading only the
// first coordinates or skipping non-list tokens could fabricate a new route.
pub(super) fn validate_route(item: &Node, tag: &str) -> Result<()> {
    let mut seen = BTreeSet::new();
    for field in item.items().iter().skip(1) {
        let key = match field {
            Node::Atom(value) if value == "locked" => "locked",
            Node::Atom(value) if tag == "via" && matches!(value.as_str(), "micro" | "blind") => {
                "type"
            }
            Node::Atom(value) | Node::QuotedNet(value) => bail!("Unexpected {tag} token {value}"),
            Node::List(_) => {
                let key = field.atom(0)?;
                if tag == "via" && key == "teardrops" {
                    kicad::drop_settings(item)?;
                    continue;
                }
                if tag == "via"
                    && matches!(
                        key,
                        "tenting" | "covering" | "plugging" | "capping" | "filling"
                    )
                {
                    continue;
                }
                let arity = match key {
                    "uuid" | "tstamp" | "net" | "locked" => 2,
                    "free" | "size" | "drill" if tag == "via" => 2,
                    "remove_unused_layers"
                    | "keep_end_layers"
                    | "start_end_only"
                    | "zone_layer_connections"
                        if tag == "via" =>
                    {
                        kicad::protection::land_policy(item)?;
                        field.items().len()
                    }
                    "at" | "layers" if tag == "via" => 3,
                    "layer" | "width" if tag != "via" => 2,
                    "start" | "end" if tag != "via" => 3,
                    "mid" if tag == "arc" => 3,
                    _ => bail!("Unsupported {tag} field {key}"),
                };
                ensure!(
                    field.items().len() == arity
                        && field
                            .items()
                            .iter()
                            .all(|n| matches!(n, Node::Atom(_) | Node::QuotedNet(_))),
                    "Malformed {tag} {key}"
                );
                key
            }
        };
        ensure!(seen.insert(key), "Duplicate {tag} {key}");
    }
    if tag == "via" {
        ensure!(
            layout::mm(item.scalar("drill")?.parse()?)?
                < layout::mm(item.scalar("size")?.parse()?)?,
            "Via drill must be smaller than its land"
        );
    }
    Ok(())
}

fn validate_zone(zone: &Node) -> Result<()> {
    ensure!(
        zone.children("layer").count() + zone.children("layers").count() == 1,
        "Ambiguous zone layers"
    );
    for field in zone.items().iter().skip(1) {
        if matches!(field,Node::Atom(value) if value=="locked") {
            continue;
        }
        let key = field.atom(0).context("Unexpected token on zone")?;
        match key {
            "net" | "net_name" | "layer" | "name" | "priority" | "min_thickness" | "locked" => {
                zone.scalar(key)?;
            }
            "polygon" | "filled_polygon" => {
                for point in field.one("pts")?.items().iter().skip(1) {
                    ensure!(
                        point.atom(0)? == "xy" && point.items().len() == 3,
                        "Malformed {key} point"
                    );
                    layout::xy(point)?;
                }
            }
            "keepout" => {
                ensure!(
                    zone.children("net").next().is_none()
                        || matches!(zone.scalar("net")?, "" | "0"),
                    "Unexpected net on keepout"
                );
                ensure!(
                    zone.children("net_name").next().is_none()
                        || zone.scalar("net_name")?.is_empty(),
                    "Unexpected net name on keepout"
                );
                let flags = zone.one("keepout")?;
                for flag in flags.items().iter().skip(1) {
                    let kind = flag.atom(0)?;
                    ensure!(
                        matches!(
                            kind,
                            "tracks" | "vias" | "pads" | "copperpour" | "footprints"
                        ) && matches!(flags.scalar(kind)?, "allowed" | "not_allowed"),
                        "Unsupported keepout setting {kind}"
                    );
                }
            }
            _ => (),
        }
    }
    Ok(())
}

fn validate_placement(fp: &Node) -> Result<()> {
    if fp.children("path").next().is_some() {
        fp.scalar("path")?;
    }
    let at = fp.one("at")?;
    ensure!(
        matches!(at.items().len(), 3 | 4) && (at.items().len() == 3 || at.atom(3).is_ok()),
        "Malformed footprint position"
    );
    for pad in fp.children("pad") {
        let size = pad.one("size")?;
        ensure!(
            size.items().len() == 3,
            "Malformed pad size at {}.{}",
            property(fp, "Reference")?,
            pad.atom(1)?
        );
        let layers = pad.one("layers")?;
        let mut seen = BTreeSet::new();
        ensure!(
            layers.items().len() > 1
                && layers
                    .items()
                    .iter()
                    .skip(1)
                    .all(|l| matches!(l,Node::Atom(name) if seen.insert(name))),
            "Missing or ambiguous pad layers"
        );
        for key in [
            "roundrect_rratio",
            "zone_connect",
            "clearance",
            "thermal_bridge_angle",
        ] {
            if pad.children(key).next().is_some() {
                pad.scalar(key)?;
            }
        }
    }
    Ok(())
}

fn validate_copper(doc: &Node) -> Result<()> {
    for item in doc.items().iter().skip(1) {
        let tag = item.atom(0)?;
        match tag {
            "segment" | "arc" | "via" => validate_route(item, tag)?,
            "zone" => validate_zone(item)?,
            "footprint" => validate_placement(item)?,
            "host" | "page" | "net_class" if legacy::pcb_rules(doc) => (),
            "version" | "generator" | "generator_version" | "general" | "paper" | "title_block"
            | "layers" | "setup" | "property" | "net" | "group" | "generated" | "target"
            | "dimension" | "image" | "embedded_fonts" | "embedded_files" => (),
            _ if tag.starts_with("gr_") => (),
            _ => bail!("Unsupported PCB object {tag}. Review source copper before importing."),
        }
    }
    Ok(())
}

/// Establish native identities for each declared source net before assigning
/// copper. Name-only files have no table. A numeric reference with no table
/// cannot be resolved by proximity, spelling or a neighboring project.
pub(super) fn board<'a>(
    path: &Path,
    doc: &'a Node,
    state: &mut ProjectState,
    report: &mut Conversion,
) -> Result<BTreeMap<&'a str, Id>> {
    use eda_model::{Net, PcbPad};
    validate_copper(doc)?;
    let source = super::board(doc)?;
    let filename = Path::new(path.file_name().context("Missing PCB name")?);
    report.inputs.insert(
        filename.to_owned(),
        format!(
            "{} footprints · {} segments · {} arcs · {} vias · {} copper zones · {} rule areas",
            source.footprints.len(),
            source.segments,
            source.arcs,
            source.vias,
            source.copper_zones,
            source.rule_areas
        ),
    );
    report
        .notices
        .insert(Input::Board.limitation().unwrap().to_owned());
    if legacy::pcb_rules(doc) {
        report.notices.insert("PCB setup and inline classes only. Review unavailable project settings and external rules.".into());
    } else {
        report.notices.insert("No project settings, net classes or custom rules imported. Review native DRC defaults, layer stack, routing and regenerated pours before fabrication. symbols.cfschlib is required empty project support.".into());
    }
    if doc.children("embedded_files").next().is_some()
        || doc.children("embedded_fonts").next().is_some()
    {
        report.notices.insert("Only referenced embedded STEP and VRML models transfer. Other files and fonts are omitted. Review mechanical dependencies and text appearance.".into());
    }
    let mut table = BTreeMap::new();
    let mut names = BTreeSet::new();
    for net in doc.children("net") {
        let (key, name) = (net.atom(1)?, net.atom(2)?);
        let number = key.parse::<u32>().context("Invalid KiCad net ID")?;
        ensure!(
            net.items().len() == 3
                && number.to_string() == key
                && table.insert(key, name).is_none(),
            "Malformed or duplicate PCB net ID {key}"
        );
        if number == 0 {
            ensure!(name.is_empty(), "Net 0 must have an empty name");
        } else {
            ensure!(
                eda_model::schematic::valid_signal(name, true) && names.insert(name),
                "Empty or duplicate PCB net name {name}"
            );
        }
    }
    let numeric = !table.is_empty();
    if !numeric {
        for item in doc
            .children("footprint")
            .flat_map(|f| f.children("pad"))
            .chain(doc.children("segment"))
            .chain(doc.children("via"))
            .chain(doc.children("arc"))
            .chain(doc.children("zone"))
        {
            if item.children("keepout").next().is_some() {
                continue;
            }
            let key = if item.children("net").next().is_some() {
                let net = item.one("net")?;
                if item.atom(0)? == "via" && matches!(net.items(),[_,Node::Atom(key)] if key=="0") {
                    continue;
                }
                if net.items().len() == 3 && net.atom(1)? == "0" && net.atom(2)?.is_empty() {
                    continue;
                }
                item.scalar("net")?
            } else if item.children("net_name").next().is_some() {
                item.scalar("net_name")?
            } else {
                continue;
            };
            if key.is_empty() {
                continue;
            }
            ensure!(
                eda_model::schematic::valid_signal(key, true),
                "Unknown PCB net ID {key} without a net table"
            );
            table.insert(key, key);
        }
    }
    let mut ids = BTreeMap::new();
    let mut by_name = BTreeMap::new();
    for (&key, &name) in &table {
        if numeric && key == "0" {
            continue;
        }
        let id = Id::new_v4();
        ids.insert(key, id);
        by_name.insert(name, state.pcb.nets.len());
        state.pcb.nets.push(Net {
            id,
            name: name.into(),
            color: None,
            preserve_loops: false,
            member_pad_ids: vec![],
        });
    }
    let mut references = BTreeSet::new();
    let mut uuids = BTreeSet::new();
    for (fp, info) in doc.children("footprint").zip(source.footprints) {
        let name = &info.reference;
        ensure!(
            !info.uuid.is_nil() && uuids.insert(info.uuid),
            "Missing or duplicate footprint UUID on {name}"
        );
        if info.pads.is_empty() && !layout::graphic_owner(fp) {
            continue;
        }
        ensure!(
            !name.trim().is_empty() && references.insert(name.to_lowercase()),
            "Empty or duplicate footprint reference {name}"
        );
        let mut assignments = BTreeMap::new();
        for (node, pad) in fp.children("pad").zip(&info.pads) {
            if let Some(net) = node.children("net").next() {
                ensure!(
                    !numeric || net.items().len() == 3 || net.atom(1)? == "0",
                    "Expected PCB net ID and name at {name}.{}",
                    pad.number
                );
            }
            let assigned = pad.net.as_deref();
            ensure!(
                !pad.number.is_empty() || assigned.is_none(),
                "Assigned unnumbered pad on {name}"
            );
            assignments
                .entry(pad.number.as_str())
                .or_insert_with(std::collections::VecDeque::new)
                .push_back(assigned);
        }
        let (id, library) = owner(path, doc, fp, state, report)?;
        if let Some(link) = info.schematic_path {
            let link = if link
                .trim_start_matches('/')
                .split('/')
                .all(|part| part.parse::<Id>().is_ok())
            {
                link
            } else {
                "unrecognized source path".into()
            };
            state
                .manifest
                .extensions
                .entry("extension.kicad_schematic_paths".into())
                .or_default()
                .insert(id.to_string(), serde_json::to_string(&link)?);
            report.notices.insert(format!("{name} · Unresolved schematic path {link}. Review Component Links before synchronization."));
        }
        for land in &library.pads {
            let pad_id = Id::new_v4();
            let net_id = if let Some(net) = assignments
                .get_mut(land.number.as_str())
                .and_then(|nets| nets.pop_front())
                .context("Missing source pad")?
            {
                let index = by_name.get(net).context("Undeclared pad net")?;
                let row = &mut state.pcb.nets[*index];
                row.member_pad_ids.push(pad_id);
                Some(row.id)
            } else {
                None
            };
            state.pcb.pads.push(PcbPad {
                source_nc: false,
                source_tenting: None,
                id: pad_id,
                component_id: id,
                footprint_pad_id: land.id,
                number: land.number.clone(),
                net_id,
                faces: None,
                assembly_accessible: false,
                mask_expansion: land.mask_expansion,
                paste_expansion: land.paste_expansion,
                testpoints: [false; 4],
            });
        }
        state.footprints.footprints.push(library);
    }
    if doc.children("setup").any(|setup| {
        setup.items().iter().skip(1).any(|entry| {
            !matches!(
                entry.atom(0),
                Ok("stackup"
                    | "tenting"
                    | "covering"
                    | "plugging"
                    | "capping"
                    | "filling"
                    | "pad_to_mask_clearance")
            )
        })
    }) {
        report.notices.insert("Additional board preferences require review. Inspect source setup, mask, paste, origins and plot options in Layer Stack Manager.".into());
    }
    report.components = state.pcb.components.len();
    report.board_components = report.components;
    report.pcb_groups = state.pcb.nets.len();
    Ok(ids)
}

/// A board-only owner points to itself, just like a manually unlinked
/// component. Keep the footprint UUID as the source geometry identity.
pub(super) fn owner(
    path: &Path,
    doc: &Node,
    fp: &Node,
    state: &mut ProjectState,
    report: &mut Conversion,
) -> Result<(Id, eda_model::Footprint)> {
    let name = property(fp, "Reference")?;
    let uuid: Id = fp.scalar("uuid")?.parse()?;
    ensure!(!uuid.is_nil(), "Missing footprint UUID on {name}");
    let mut placed = fp.clone();
    if let Node::List(fields) = &mut placed {
        fields.retain(|f| f.atom(0).ok() != Some("version"));
        fields.push(doc.one("version")?.clone());
    }
    let model = kicad::local_models(fp, Some(doc), path.parent().context("No board directory")?)?;
    if let Some(m) = &model.0 {
        crate::mechanical::collection_bytes(state, [crate::mechanical::attachment_bytes(m)])?;
    }
    let mut notes = vec![];
    let library = kicad::board_footprint(&placed, &uuid.to_string(), model, &mut notes)
        .with_context(|| format!("Reading footprint {name}"))?;
    report
        .notices
        .extend(notes.into_iter().map(|n| format!("{name} · {n}")));
    let id = Id::new_v4();
    let graphic = layout::graphic_owner(fp);
    let standalone = if graphic {
        report.notices.insert(format!("{name} · Board-only graphical footprint with measurements. Excluded from BOM and placement files."));
        Some(eda_model::pcb::Hardware {
            exclude_from_bom: true,
            exclude_from_pos_files: true,
            dnp: false,
        })
    } else {
        (!library.details.mounting_hole)
            .then(|| super::hardware(fp))
            .transpose()?
    };
    state.pcb.components.push(eda_model::BoardComponent {
        placement: None,
        standalone,
        hardware: None,
        kicad_id: library.details.kicad_id.clone(),
        fab_references: None,
        connections: Default::default(),
        condensed: false,
        id,
        source_component_id: if graphic || kicad::footprint_attrs(fp)?.contains("board_only") {
            id
        } else {
            uuid
        },
        footprint_id: library.id,
        designator: name.into(),
        position: Default::default(),
        rotation: 0.into(),
        bottom: false,
        legend: None,
        swap_enabled: None,
        pending_gate_swap: None,
    });

    Ok((id, library))
}
