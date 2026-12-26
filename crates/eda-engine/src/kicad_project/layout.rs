//! Materialize the schematic ECO before associating source artwork with native nets.
pub(crate) mod evidence;
mod subgrid;
mod tuning;
use super::*;
use crate::{eco, geometry::rotate};
use eda_model::{Layer, Point, ProjectState, Track, Via, pcb::MountingHole};

// Syntax and declaration consistency are checked before materialization.
// A quoted scalar "0" is a name. Legacy (net 0 "") is unassigned.
pub(super) fn pad_key(pad: &Node) -> Option<&str> {
    let net = pad.one("net").ok()?;
    net.atom(1)
        .ok()
        .filter(|k| !k.is_empty() && (*k != "0" || matches!(net.items(), [_, Node::QuotedNet(_)])))
}

/// Equal numbers normally require a single logical assignment. Only keep
/// distinct nets when each source occurrence is explicitly NC and isolated.
fn separate_nc<'a>(
    doc: &'a Node,
    table: &BTreeMap<&'a str, &'a str>,
) -> Result<BTreeSet<(&'a str, &'a str)>> {
    let by_name: BTreeMap<_, _> = table.iter().map(|(&k, &name)| (name, k)).collect();
    let mut uses = BTreeMap::new();
    let mut split = BTreeSet::new();
    for f in doc.children("footprint") {
        let mut groups = BTreeMap::new();
        for p in f.children("pad") {
            let key = pad_key(p);
            if let Some(k) = key {
                *uses.entry(k).or_insert(0usize) += 1;
            }
            let number = p.atom(1)?;
            if !number.is_empty() {
                groups.entry(number).or_insert_with(Vec::new).push((key, p));
            }
        }
        for (number, group) in groups {
            let keys = group.iter().map(|(key, _)| *key).collect::<BTreeSet<_>>();
            if keys.len() <= 1 {
                continue;
            }
            let name = property(f, "Reference")?;
            ensure!(
                keys.len() == group.len()
                    && group.iter().all(|(key, p)| key.is_some()
                        && p.scalar("pintype")
                            .is_ok_and(|kind| matches!(kind, "passive+no_connect" | "no_connect"))),
                "Inconsistent repeated pad assignment at {name}.{number}"
            );
            let connections = kicad::connections(f, "pad")?;
            ensure!(
                connections.duplicates != Some(true)
                    && !connections
                        .groups
                        .iter()
                        .flatten()
                        .flatten()
                        .any(|n| n == number),
                "Conflicting internal bridge at {name}.{number}"
            );
            for key in keys.into_iter().flatten() {
                split.insert((key, number));
            }
        }
    }
    for tag in ["segment", "arc", "via", "zone"] {
        for n in doc.children(tag) {
            if n.children("keepout").next().is_some() {
                continue;
            }
            if let Ok(k) = n.value("net") {
                *uses.entry(k).or_insert(0) += 1;
            }
            if let Ok(name) = n.value("net_name") {
                *uses
                    .entry(by_name.get(name).copied().unwrap_or(name))
                    .or_insert(0) += 1;
            }
        }
    }
    for (key, number) in &split {
        ensure!(
            uses.get(key) == Some(&1),
            "Repeated NC pad {number} has another connection on net {key}. Reconcile source assignments."
        );
    }
    Ok(split)
}

pub(super) fn graphic_owner(fp: &Node) -> bool {
    fp.children("pad").next().is_none()
        && fp.children("dimension").next().is_some()
        && property(fp, "Reference")
            .is_ok_and(|r| !r.trim().is_empty() && !r.contains('?') && !r.starts_with('#'))
}
fn board_only_hardware(fp: &Node) -> Result<bool> {
    if graphic_owner(fp) && fp.children("path").next().is_none() {
        return Ok(true);
    }
    Ok(kicad::footprint_attrs(fp)?.contains("board_only")
        && fp.children("pad").next().is_some()
        && fp
            .children("pad")
            .all(|p| p.atom(2).ok() == Some("np_thru_hole")))
}

pub(super) fn copper_locked(n: &Node) -> Result<bool> {
    if n.items()
        .iter()
        .any(|item| matches!(item,Node::Atom(v) if v=="locked"))
    {
        return Ok(true);
    }
    if n.children("locked").next().is_none() {
        return Ok(false);
    }
    match n.value("locked")? {
        "yes" | "true" | "1" => Ok(true),
        "no" | "false" | "0" => Ok(false),
        _ => bail!("Unsupported copper lock state"),
    }
}

pub(super) fn mm(v: f64) -> Result<i64> {
    ensure!(
        v.is_finite() && v.abs() < 100_000.,
        "Out of range PCB coordinate"
    );
    Ok((v / 0.00000254).round() as i64)
}
fn residual(n: &Node) -> Result<Point> {
    let native = xy(n)?;
    let nm = |i| -> Result<i64> { Ok((n.atom(i)?.parse::<f64>()? * 1e6).round() as i64) };
    Ok(Point::new(
        50 * nm(1)? - 127 * native.x,
        -50 * nm(2)? - 127 * native.y,
    ))
}
fn scalar(n: &Node, tag: &str) -> Result<eda_model::Microns> {
    let raw = n.scalar(tag)?;
    ensure!(
        raw.bytes().all(|c| c.is_ascii_digit() || c == b'.'),
        "Invalid {tag} {raw}"
    );
    let v = eda_model::Microns::parse(raw, "mm")
        .filter(|v| v.valid())
        .with_context(|| format!("Invalid {tag} {raw}"))?;
    ensure!(v.native() > 0, "Invalid {tag}");
    Ok(v)
}
fn length(n: &Node, tag: &str) -> Result<i64> {
    let v = mm(n.value(tag)?.parse()?)?;
    ensure!(v > 0, "Invalid {tag}");
    Ok(v)
}
pub(super) fn xy(n: &Node) -> Result<Point> {
    Ok(Point::new(
        mm(n.atom(1)?.parse()?)?,
        -mm(n.atom(2)?.parse()?)?,
    ))
}
/// Only axis-aligned rectangles with two unambiguous corners can become
/// board profiles or positive process apertures. Validate before discarding
/// source fields, including legacy width and lock representations.
pub(super) fn validate_rectangle(n: &Node) -> Result<()> {
    let layer = n.scalar("layer")?;
    let edge = layer == "Edge.Cuts";
    ensure!(
        edge || matches!(layer, "F.Mask" | "B.Mask" | "F.Paste" | "B.Paste"),
        "Unsupported rectangle layer {layer}"
    );
    let mut tags = BTreeSet::new();
    for field in n.items().iter().skip(1) {
        let tag = match field {
            Node::Atom(value) if value == "locked" => "locked",
            _ => field.atom(0)?,
        };
        ensure!(tags.insert(tag), "Duplicate {tag} in {layer} rectangle");
        match tag {
            "start" | "end" => ensure!(
                field.items().len() == 3,
                "Invalid {layer} rectangle coordinates"
            ),
            "stroke" => {
                ensure!(
                    field.items().len() == 3
                        && matches!(field.scalar("type")?, "solid" | "default"),
                    "Unsupported {layer} rectangle stroke"
                );
                let width = field.scalar("width")?.parse::<f64>()?;
                ensure!(
                    width.is_finite() && width >= 0. && (edge || width == 0.),
                    "Unsupported rectangle width on {layer}"
                );
            }
            "width" if edge => {
                let width = n.scalar(tag)?.parse::<f64>()?;
                ensure!(
                    width.is_finite() && width >= 0.,
                    "Invalid Edge.Cuts rectangle width"
                );
            }
            "fill" => {
                let fill = n.scalar(tag)?;
                ensure!(
                    if edge {
                        matches!(fill, "no" | "none")
                    } else {
                        matches!(fill, "yes" | "solid")
                    },
                    "Unsupported rectangle fill on {layer}"
                );
            }
            "locked" if matches!(field, Node::Atom(_)) => (),
            "layer" | "uuid" | "tstamp" | "locked" => {
                n.scalar(tag)?;
            }
            _ => bail!("Unsupported {layer} rectangle field {tag}"),
        }
    }
    ensure!(
        !(tags.contains("width") && tags.contains("stroke")),
        "Conflicting rectangle stroke declarations on {layer}"
    );
    ensure!(
        edge || (tags.contains("stroke") && tags.contains("fill")),
        "Require solid fill and zero stroke on {layer}"
    );
    let (a, b) = (xy(n.one("start")?)?, xy(n.one("end")?)?);
    ensure!(a.x != b.x && a.y != b.y, "Collapsed rectangle on {layer}");
    Ok(())
}

fn placement_angle(raw: &str) -> Result<eda_model::Angle> {
    eda_model::Angle::import(raw.parse()?).map_err(anyhow::Error::msg)
}
pub(super) fn angle(raw: &str) -> Result<u16> {
    let a = raw.parse::<f64>()?.rem_euclid(360.);
    ensure!(a % 90. == 0., "Unsupported rotation {raw}°");
    Ok(a as u16)
}
pub(super) fn microns(l: &Node, key: &str) -> Result<u32> {
    let x = l.scalar(key)?.parse::<f64>()? * 1000.;
    ensure!((1.0..=100000.).contains(&x), "Invalid stack parameter");
    Ok(x.round() as u32)
}
pub fn convert_project(path: &Path) -> Result<(ProjectState, Conversion)> {
    convert_project_with_prior(path, Prior::Automatic)
}
pub fn convert_project_with_prior(
    path: &Path,
    prior: Prior<'_>,
) -> Result<(ProjectState, Conversion)> {
    convert_design_selection(path, prior, &[], None)
}
pub(crate) fn convert_design_selection(
    path: &Path,
    prior: Prior<'_>,
    libraries: &[PathBuf],
    pair: Option<&Path>,
) -> Result<(ProjectState, Conversion)> {
    let input = Input::detect(path)?;
    if input == Input::Schematic && pair.is_none() {
        return schematic::convert_sheet_selection(path, prior, libraries, pair);
    }
    let loose = input == Input::Board;
    ensure!(
        !loose || !matches!(prior, Prior::Named(_)),
        "No prior project candidates for a standalone PCB"
    );
    ensure!(
        !legacy::old(path) || !path.symlink_metadata()?.is_symlink(),
        "Choose a regular legacy source instead of a link"
    );
    let project = path
        .canonicalize()
        .with_context(|| format!("Check {}", path.display()))?;
    let path = project.as_path();
    ensure!(
        Input::detect(path)? == input,
        "Source link changes KiCad format"
    );
    let (mut state, mut report) = if loose {
        let mut state = crate::fixture::empty_project(
            path.file_stem()
                .and_then(|n| n.to_str())
                .context("Invalid board name")?,
        );
        standalone::prepare(&mut state, input);
        let generated = state
            .manifest
            .documents
            .iter()
            .map(|d| d.path.clone())
            .collect();
        (
            state,
            Conversion {
                input,
                generated,
                ..Default::default()
            },
        )
    } else {
        schematic::convert_sheet_selection(path, prior, libraries, pair)?
    };
    if loose {
        names::enable(&mut state, &mut report.notices);
    }
    if pair.is_some() {
        report.notices.insert("Paired root schematic and board. No project or custom rules selected. Project settings, variables and external rule limits unavailable. Review PCB constraints before manufacture.".into());
    }
    let schematic_notes = report.notices.clone();
    let filename = Path::new(path.file_name().context("Missing project name")?);
    let rules = filename.with_extension("kicad_dru");
    if pair.is_none()
        && !loose
        && !legacy::old(path)
        && path.with_extension("kicad_dru").try_exists()?
    {
        report.inputs.insert(rules.clone(), "Custom rules".into());
    }
    let board_path = report
        .board_path
        .clone()
        .unwrap_or_else(|| filename.to_owned());
    let root = path.parent().context("Missing board directory")?;
    let doc = document_with_notices(&root.join(&board_path), "kicad_pcb", &mut report.notices)?;
    if legacy::pcb_rules(&doc) {
        if loose {
            report.snapshot.capture(path)?;
            report.snapshot.capture_models(&doc, root)?;
        }
        legacy::review(&doc, &mut report.notices)?;
    }
    if loose {
        report.membership.board(&super::board(&doc)?);
    }
    layers::analyze(&doc, &mut state.pcb.board, &mut report)
        .with_context(|| format!("Check layer mapping in {}", board_path.display()))?;
    let (origin, outline, profiles, spans) = edges::outline(&doc)?;
    review::inspect(&doc, &mut report.notices)?;
    ensure!(
        report.matching_groups == report.schematic_groups
            && report.matching_groups == report.pcb_groups,
        "{} · PCB and schematic pad groups differ. {} exact matches, {} schematic and {} PCB groups unmatched. {} Resolve split, merged or disconnected nets in the source and retry",
        board_path.display(),
        report.matching_groups,
        report.schematic_groups - report.matching_groups,
        report.pcb_groups - report.matching_groups,
        report.disagreements
    );
    let table = doc
        .children("net")
        .map(|n| Ok((n.atom(1)?, n.atom(2)?)))
        .collect::<Result<BTreeMap<_, _>>>()?;
    ensure!(
        table.values().collect::<BTreeSet<_>>().len() == table.len(),
        "Ambiguous PCB net names"
    );
    let mut residuals = BTreeMap::new();
    let separate = separate_nc(&doc, &table)?;
    // A declared singleton NC can still carry a routed stub. Keep the
    // physical net without projecting a new schematic assignment.
    let routed: BTreeSet<_> = ["segment", "via", "arc", "zone"]
        .into_iter()
        .flat_map(|tag| doc.children(tag))
        .filter_map(|n| n.scalar("net").ok())
        .collect();
    let mut uses = BTreeMap::new();
    for k in doc
        .children("footprint")
        .flat_map(|f| f.children("pad"))
        .filter_map(pad_key)
    {
        *uses.entry(k).or_insert(0usize) += 1;
    }
    let mut isolated = BTreeSet::new();
    let world = |n: &Node| -> Result<Point> {
        let p = xy(n)?;
        Ok(Point::new(p.x - origin.x, p.y - origin.y))
    };
    let rev = eda_model::ProjectRevision::new_session();
    let mut nets = if loose {
        standalone::board(path, &doc, &mut state, &mut report)?
    } else {
        let original = state.manifest.clone();
        let mut options = original.bus_options();
        options.user_nets = false;
        options.user_components = false;
        state.manifest.set_bus_options(&options);
        let proposal = eco::propose(&state, rev);
        proposal.pending_count()?;
        let ids = proposal.rows.iter().map(|r| r.id).collect::<Vec<_>>();
        let (trial, result) = eco::preview(&state, &proposal, &ids)
            .map_err(anyhow::Error::msg)
            .context("Cannot apply schematic ECO")?;
        if !result.pending.is_empty() {
            use eco::EcoOperation as Op;
            let blockers = proposal
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| result.pending.contains(&r.id))
                .map(|(i, r)| {
                    let kind = match &r.operation {
                        Op::AddComponent { component, .. } => {
                            format!("Add {}", component.designator)
                        }
                        Op::UpsertNet { net } => format!("Net {}", net.name),
                        Op::ReviewNets { change } => format!(
                            "Review nets {}",
                            change
                                .after
                                .iter()
                                .map(|n| n.name.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        Op::UpsertConstraint { constraint } => {
                            format!("Rule {}", constraint.rule_id)
                        }
                        _ => "Schematic transfer".to_string(),
                    };
                    format!(
                        "Row {} · {kind} · {}",
                        i + 1,
                        r.reason.as_deref().unwrap_or("Check dependencies")
                    )
                })
                .collect::<Vec<_>>();
            bail!("Unresolved schematic ECO · {}", blockers.join(" / "));
        }
        state = trial;
        state.manifest = original;
        for fp in doc.children("footprint") {
            if !board_only_hardware(fp)? {
                continue;
            }
            let name = property(fp, "Reference")?;
            ensure!(
                !name.trim().is_empty()
                    && !state
                        .pcb
                        .components
                        .iter()
                        .any(|c| c.designator.eq_ignore_ascii_case(name)),
                "Empty or conflicting board_only designator {name}"
            );
            let (_, library) = standalone::owner(path, &doc, fp, &mut state, &mut report)?;
            state.footprints.footprints.push(library);
            report.board_components += 1;
        }
        BTreeMap::new()
    };
    let board = &mut state.pcb;
    // Discard ECO defaults here. Every occurrence has its own placement data,
    // even when the footprint is shared by several compiled channels.
    board
        .board
        .primitives
        .retain(|p| p.caption_owner().is_none());
    board.board.outline = outline;
    for span in spans
        .iter()
        .chain(profiles.iter().flat_map(|p| &p.profile))
        .filter(|s| s.join)
    {
        let a = span.source_nm[0];
        let b = span.source_nm[1];
        let method = if span.start == span.end {
            "coincident native join or trimmed collinear overlap"
        } else {
            "straight interval"
        };
        report.notices.insert(format!("Edge.Cuts join ({}, {}) to ({}, {}) nm · separation {:.3} nm · {method} · retained source endpoints",a.x,-a.y,b.x,-b.y,((a.x-b.x) as f64).hypot((a.y-b.y) as f64)));
    }
    board.board.drawings.outline = spans;
    if let Some(title) = doc.children("title_block").next() {
        for (tag, key) in [
            ("title", "TITLE"),
            ("rev", "REVISION"),
            ("date", "ISSUE_DATE"),
            ("company", "COMPANY"),
        ] {
            if title.children(tag).next().is_some() {
                board
                    .board
                    .parameters
                    .board
                    .insert(key.into(), title.scalar(tag)?.into());
            }
        }
        for comment in title.children("comment") {
            board.board.parameters.board.insert(
                format!("COMMENT{}", comment.atom(1)?),
                comment.atom(2)?.into(),
            );
        }
    }
    if !loose
        && let Some(vars) = settings::read(path)?
            .get("text_variables")
            .and_then(|m| m.as_object())
    {
        for (key, value) in vars {
            if let Some(text) = value.as_str() {
                board
                    .board
                    .parameters
                    .project
                    .insert(key.clone(), text.into());
            }
        }
    }
    if !profiles.is_empty() {
        report.notices.insert(format!("Retained {} internal Edge.Cuts profiles as non-plated cutouts or slots. Review contour locks.",profiles.len()));
    }
    board.board.primitives.extend(profiles);
    drawings::free(
        &mut board.board,
        &doc,
        Point::new(-origin.x, -origin.y),
        0,
        false,
        &mut report.layers,
    )?;
    if !board.board.drawings.layers.is_empty() {
        report.notices.insert("Mechanical artwork retained separately. Curve controls are editable. Text uses native glyphs. Check font spacing and layer print choices.".into());
    }
    for n in doc.children("gr_rect") {
        use eda_model::primitive::{Face, Kind, Primitive};
        let layer = n.scalar("layer")?;
        if !matches!(layer, "F.Mask" | "B.Mask" | "F.Paste" | "B.Paste") {
            continue;
        }
        validate_rectangle(n)?;
        let (a, b) = (world(n.one("start")?)?, world(n.one("end")?)?);
        let item = Primitive {
            id: Id::new_v4(),
            kind: if layer.ends_with("Mask") {
                Kind::Mask
            } else {
                Kind::Paste
            },
            face: if layer.starts_with('F') {
                Face::Top
            } else {
                Face::Bottom
            },
            rectangular: true,
            locked: copper_locked(n)?,
            points: vec![Point::new((a.x + b.x) / 2, (a.y + b.y) / 2)],
            width: (a.x - b.x).abs(),
            height: (a.y - b.y).abs(),
            ..Default::default()
        };
        ensure!(item.valid(), "Invalid aperture on {layer}");
        board.board.primitives.push(item);
    }
    let mut objects = BTreeMap::<String, Vec<Id>>::new();
    marks::import(
        &mut board.board,
        &doc,
        origin,
        None,
        &mut report,
        &mut objects,
    )?;
    for n in doc
        .children("gr_text")
        .filter(|n| kicad::silk::caption_layer(n))
    {
        let mut p = kicad::silk::read(n, "", true)?;
        p.points[0] = world(n.one("at")?)?;
        p.id = Id::new_v4();
        if let Ok(uuid) = n.value("uuid") {
            objects.insert(uuid.into(), vec![p.id]);
        }
        board.board.primitives.push(p);
    }
    board.board.legend = artwork(
        &doc,
        &mut board.board.graphics,
        origin,
        &mut report.notices,
        &mut objects,
    )?;
    let mut sheets = BTreeMap::<String, Vec<Id>>::new();
    graphic_polygons(
        &mut board.board,
        &doc,
        "gr_poly",
        Point::new(-origin.x, -origin.y),
        0,
        &mut report.notices,
    )?;

    let mut placed = BTreeSet::new();
    let mut mapped = BTreeSet::new();
    for fp in doc.children("footprint") {
        let name = property(fp, "Reference")?;
        let at = fp.one("at")?;
        let position = world(at)?;
        if (loose && fp.children("pad").next().is_none() && !graphic_owner(fp))
            || (!loose && !board_only_hardware(fp)? && fp.children("path").next().is_none())
        {
            marks::import(
                &mut board.board,
                fp,
                origin,
                None,
                &mut report,
                &mut objects,
            )?;
            ensure!(
                !fp.children("fp_text")
                    .chain(fp.children("property"))
                    .any(|n| n.value("layer").is_ok_and(|l| l.ends_with(".Cu"))),
                "Unlinked copper lettering on {name} needs an owner"
            );
            drawings::free(
                &mut board.board,
                fp,
                position,
                placement_angle(at.atom(3).unwrap_or("0"))?,
                true,
                &mut report.layers,
            )?;
            if let Ok(pad) = fp.one("pad")
                && pad.atom(2)? == "np_thru_hole"
                && pad.atom(3)? == "circle"
                && xy(pad.one("at")?)? == Point::default()
            {
                ensure!(
                    fp.children("fp_poly")
                        .all(|p| p.value("layer").is_ok_and(crate::drawings::supported)),
                    "Unsupported polygon on standalone mounting hole {name}. Separate the artwork before conversion"
                );
                ensure!(
                    pad.children("net").next().is_none(),
                    "Net assigned to standalone nonplated hole {name}"
                );
                ensure!(
                    [pad, fp]
                        .iter()
                        .all(|n| n.children("clearance").next().is_none()),
                    "Standalone mounting hole {name} has unsupported local clearance"
                );
                ensure!(
                    pad.one("drill")?.items().len() == 2,
                    "Mounting hole requires a single round drill diameter"
                );
                board.board.mounting_holes.push(MountingHole {
                    id: Id::new_v4(),
                    position,
                    diameter: length(pad, "drill")?,
                    mask_open: [false; 2],
                });
            } else {
                ensure!(
                    fp.children("pad").next().is_none(),
                    "Unlinked electrical footprint {name}"
                );
                let start = board.board.graphics.len();
                let count = if fp.children("fp_poly").next().is_some() {
                    graphic_polygons(
                        &mut board.board,
                        fp,
                        "fp_poly",
                        position,
                        placement_angle(at.atom(3).unwrap_or("0"))?,
                        &mut report.notices,
                    )?
                } else {
                    0
                };
                // Independent islands in a padless logo move as one per face.
                let mut grouped: Vec<eda_model::pcb::BoardGraphic> = vec![];
                for g in board.board.graphics.drain(start..) {
                    if let Some(existing) = grouped
                        .iter_mut()
                        .find(|q| q.bottom == g.bottom && q.material == g.material)
                    {
                        existing.triangles.extend(g.triangles);
                    } else {
                        grouped.push(g);
                    }
                }
                board.board.graphics.extend(grouped);
                report.notices.insert(format!("Review unlinked graphic footprint {} ({count} graphic polygons retained, mechanical drawings retained separately)",fp.atom(1)?));
            }
            continue;
        }
        let c = board
            .components
            .iter_mut()
            .find(|c| c.designator == name)
            .with_context(|| format!("Missing PCB component {name}"))?;
        if let Ok(uuid) = fp.value("uuid") {
            objects.insert(uuid.to_owned(), vec![c.id]);
        }
        if let Ok(sheet) = fp.value("sheetname") {
            sheets.entry(sheet.to_owned()).or_default().push(c.id);
        }
        ensure!(placed.insert(c.id), "Duplicate placement {name}");
        if copper_locked(fp)? {
            board.board.placement.locked.push(c.id);
        }
        c.connections.local = kicad::connections(fp, "pad")?;
        c.connections.source_board =
            !c.connections.local.absent() || !c.connections.from_symbol.absent();
        if !c.connections.from_symbol.absent() && c.connections.local != c.connections.from_symbol {
            report.notices.insert(format!("{name} · Pin Connections {:?} differ from PCB Pad Connections {:?}. Kept board settings. Reset Pad Connections to inherit.",c.connections.from_symbol,c.connections.local));
        }
        if !c.connections.local.absent() {
            report.notices.insert(format!(
                "{name} · explicit PCB Pad Connections {:?} retained. Check internal contacts.",
                c.connections.local
            ));
        }
        c.position = position;
        c.rotation = placement_angle(at.atom(3).unwrap_or("0"))?;
        c.bottom = fp.value("layer")? == "B.Cu";
        let lib = state
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)
            .context("Unknown footprint")?;
        if let Some(policy) = &mut c.placement {
            let flags = super::hardware(fp)?;
            policy.source_uuid = Some(fp.scalar("uuid")?.parse()?);
            if flags != policy.schematic {
                report.notices.insert(format!("{name} · Schematic BOM {}, positions {}, fitted {}. PCB BOM {}, positions {}, fitted {}. Purchasing follows schematic, placement follows PCB. Reconcile in Properties and review Update PCB.",!policy.schematic.exclude_from_bom,!policy.schematic.exclude_from_pos_files,!policy.schematic.dnp,!flags.exclude_from_bom,!flags.exclude_from_pos_files,!flags.dnp));
            }
            if !lib.details.mounting_hole {
                policy.electrical = Some(flags);
            }
        }
        if lib.details.mounting_hole {
            let h = super::hardware(fp)?;
            if loose || c.source_component_id == c.id {
                report.notices.insert(format!("{name} · Board-only hardware. PCB BOM {}, Not Fitted {}, positions {}. No linked purchase.",!h.exclude_from_bom,h.dnp,!h.exclude_from_pos_files));
            }
            c.hardware = Some(h);
        }
        for pad in fp.children("pad") {
            let number = pad.atom(1)?;
            let key = pad_key(pad);
            if let Some(k) = key
                && !table.is_empty()
            {
                ensure!(
                    table.contains_key(k) && pad.one("net")?.items().len() == 3,
                    "Unresolved pad net at {name}.{number}"
                );
            }
            if number.is_empty() {
                ensure!(key.is_none(), "Assigned unnumbered pad on {name}");
                if pad.atom(2)? == "smd"
                    && pad.one("layers")?.items().iter().skip(1).all(|n| {
                        matches!(n, Node::Atom(layer) if matches!(
                            layer.as_str(), "F.Paste" | "B.Paste" | "F.Mask" | "B.Mask"
                        ))
                    })
                {
                    report.notices.insert(format!(
                        "{name} · independent process windows retained without copper or net."
                    ));
                    continue;
                }
                if pad.atom(2)? != "np_thru_hole" {
                    report.notices.insert(format!("{name}: unnumbered {} land retained without a net. Check mechanical and shield connections.",pad.atom(2)?));
                }
                if pad.atom(2)? == "np_thru_hole"
                    || kicad::protection::pad(pad)?.is_none()
                        && kicad::protection::land_policy(pad)?.is_none()
                {
                    continue;
                }
            }
            let local = xy(pad.one("at")?)?;
            let p = board
                .pads
                .iter_mut()
                .find(|p| {
                    p.component_id == c.id
                        && p.number == number
                        && !mapped.contains(&p.id)
                        && lib.pads.iter().any(|land| {
                            land.id == p.footprint_pad_id && {
                                let offset = rotate(land.position, 0, c.bottom);
                                offset.x.abs_diff(local.x) <= 2 && offset.y.abs_diff(local.y) <= 2
                            }
                        })
                })
                .with_context(|| format!("Pad geometry mismatch {name}.{number}"))?;
            mapped.insert(p.id);
            if let Some(policy) = kicad::protection::land_policy(pad)? {
                ensure!(
                    policy.source_zones.unwrap_or(0) & !board.board.mask() == 0,
                    "Pad {name}.{number} zone connection outside stack"
                );
                board.board.land_policies.insert(p.id, policy);
            }
            p.source_tenting = kicad::protection::pad(pad)?.map(|mut flags| {
                if c.bottom {
                    flags.reverse();
                }
                flags
            });
            if p.source_tenting.is_some() {
                report.notices.insert("KiCad pad tenting is retained for inspection only. Mask layers and native overrides control openings.".into());
            }
            if number.is_empty() {
                continue;
            }
            let local = rotate(residual(pad.one("at")?)?, c.rotation, false);
            let part = residual(at)?;
            let delta = Point::new(part.x + local.x, part.y + local.y);
            residuals.insert(p.id, [delta; 2]);
            if let Some(key) = key.filter(|k| {
                separate.contains(&(*k, number))
                    || !loose
                        && routed.contains(k)
                        && uses.get(k) == Some(&1)
                        && report
                            .explicit_nc
                            .contains(&(name.to_owned(), number.to_owned()))
                        && pad
                            .scalar("pintype")
                            .is_ok_and(|t| t.split('+').any(|v| v == "no_connect"))
            }) {
                let source = table.get(key).copied().unwrap_or(key);
                p.source_nc = true;
                if !loose {
                    ensure!(
                        p.net_id.is_none() && board.nets.iter().all(|n| n.name != source),
                        "{name}.{number}: schematic assignment conflicts with independent PCB no-connect {source}"
                    );
                    let id = Id::new_v4();
                    p.net_id = Some(id);
                    board.nets.push(eda_model::Net {
                        id,
                        name: source.into(),
                        member_pad_ids: vec![p.id],
                        color: None,
                        preserve_loops: false,
                    });
                }
                report.notices.insert(format!(
                    "{name}.{number} · independent PCB no-connect {source}. No internal bridge. Review any associated source routing."
                ));
            }
            if let Some(id) = p.net_id {
                // ECO names a single isolated terminal even when the source
                // board has no assignment. Never bind any source copper to it.
                if !loose
                    && key.is_none()
                    && let Some(net) = report.singletons.get(&(name.to_owned(), number.to_owned()))
                    && board
                        .nets
                        .iter()
                        .any(|n| n.id == id && &n.name == net && n.member_pad_ids == [p.id])
                {
                    isolated.insert(p.id);
                    report.notices.insert(format!("{name}.{number}: unassigned source pad becomes isolated single-pad net {net} from the schematic. No routing assigned."));
                    continue;
                }
                let key = key.with_context(|| format!("Missing PCB net at {name}.{number}"))?;
                ensure!(
                    nets.insert(key, id).is_none_or(|old| old == id),
                    "PCB net {key} maps to multiple schematic nets at {name}.{number}"
                );
            } else if let Some(key) = key {
                let source = table.get(key).copied().unwrap_or(key);
                report.notices.insert(format!("{name}.{number}: PCB singleton {source} (source key {key}) retained without a native net. Check schematic no-connect or mechanical intent."));
            } else {
                report.notices.insert(format!("{name}.{number}: retained without a net. Check mechanical, shield or no-connect intent."));
            }
        }
        drawings::link(&mut board.board, fp, c, lib, &mut report.layers)?;
        marks::import(
            &mut board.board,
            fp,
            origin,
            Some(c.id),
            &mut report,
            &mut objects,
        )?;
        c.fab_references = Some(fab_references(fp, c, &mut report.notices)?);
        c.legend = reference_style(fp, c, &mut report.notices)?;
        let mut labels = vec![];
        for n in fp.children("property").chain(fp.children("fp_text")) {
            if kicad::silk::caption_layer(n)
                && let Some(t) = kicad::silk::template(n, Some((c.rotation.into(), c.bottom)))?
            {
                labels.push(t);
            }
        }
        kicad::silk::sources(fp, &mut labels)?;
        board
            .board
            .primitives
            .extend(labels.into_iter().map(|p| crate::captions::instance(p, c)));
        if c.legend.as_ref().is_some_and(|style| style.visible)
            && let Some(field) = fp
                .children("property")
                .find(|v| v.atom(1).ok() == Some("Reference"))
        {
            let justify = field.one("effects").and_then(|e| e.one("justify")).ok();
            let mirrored = justify.is_some_and(|n| n.atom(1).ok() == Some("mirror"));
            if mirrored != c.bottom
                || field.scalar("layer")? != if c.bottom { "B.SilkS" } else { "F.SilkS" }
                || justify.is_some_and(|n| n.items().len() != 1 + usize::from(mirrored))
            {
                report.notices.insert(format!("{name}: reference converted to centered text on component side, mirrored on bottom. Check source layer, mirroring and justification."));
            }
        }
    }
    ensure!(
        board.board.graphics.iter().all(|g| g.valid_geometry()),
        "Artwork exceeds editable geometry limits or has degenerate triangles"
    );
    ensure!(
        placed.len() == board.components.len(),
        "Incomplete placement"
    );
    ensure!(
        nets.values().collect::<BTreeSet<_>>().len() == nets.len(),
        "Multiple PCB nets would merge. Check wiring first."
    );
    let net = |n: &Node| -> Result<Id> {
        let key = n.scalar("net")?;
        nets.get(key).copied().with_context(|| {
            if loose {
                format!("Unknown PCB copper net {key}")
            } else {
                format!("Copper net {key} has no assigned schematic pad")
            }
        })
    };
    let mut joins = subgrid::Joins::default();
    let mut retained = Vec::new();
    for n in doc.children("segment") {
        let layer = copper_layer(n.scalar("layer")?).context("Unsupported track layer")?;
        ensure!(
            board.board.layers().contains(&layer),
            "Track outside layer stack"
        );
        let ends = [world(n.one("start")?)?, world(n.one("end")?)?];
        let net_id = net(n)?;
        let size = scalar(n, "width")?;
        let width_nm = Some(size.nm() as i64);
        let width = size.native();
        if ends[0] == ends[1] {
            if legacy::pcb_rules(&doc) && subgrid::covered_dot(n, &doc, &mut report)? {
                continue;
            }
            joins.add(n, ends[0], net_id, layer, width)?;
            continue;
        }
        let id = Id::new_v4();
        retained.push((n, layer, ends, id));
        if let Ok(uuid) = n.value("uuid") {
            objects.insert(uuid.to_owned(), vec![id]);
        }
        residuals.insert(id, [residual(n.one("start")?)?, residual(n.one("end")?)?]);
        board.tracks.push(Track {
            width_nm,
            locked: copper_locked(n)?,
            id,
            layer,
            net_id,
            width,
            vertices: ends.to_vec(),
        });
    }
    for (n, layer, ends, id) in retained {
        joins.witness(n, layer, ends, ends, id)?;
    }
    for n in doc.children("arc") {
        let layer = copper_layer(n.scalar("layer")?).context("Unsupported arc layer")?;
        ensure!(
            board.board.layers().contains(&layer),
            "Arc outside layer stack"
        );
        let [start, mid, end] = [
            world(n.one("start")?)?,
            world(n.one("mid")?)?,
            world(n.one("end")?)?,
        ];
        let u = (mid.x - start.x, mid.y - start.y);
        let v = (end.x - start.x, end.y - start.y);
        let cross = i128::from(u.0) * i128::from(v.1) - i128::from(u.1) * i128::from(v.0);
        ensure!(cross != 0, "Degenerate curved copper track");
        let (x, y) = (u.0 as f64, u.1 as f64);
        let (a, b) = (v.0 as f64, v.1 as f64);
        let d = 2. * cross as f64;
        let cx = start.x as f64 + ((x * x + y * y) * b - (a * a + b * b) * y) / d;
        let cy = start.y as f64 + ((a * a + b * b) * x - (x * x + y * y) * a) / d;
        let center = Point::new(cx.round() as i64, cy.round() as i64);
        let size = scalar(n, "width")?;
        let arc = eda_model::primitive::Primitive {
            id: Id::new_v4(),
            kind: eda_model::primitive::Kind::Arc,
            routed: true,
            face: zones::face(layer),
            points: vec![center, start, start, end],
            width_nm: Some(size.nm() as i64),
            width: size.native(),
            clockwise: cross < 0,
            net_id: Some(net(n)?),
            locked: copper_locked(n)?,
            ..Default::default()
        };
        ensure!(arc.valid(), "Cannot preserve copper arc endpoints");
        let path = arc.path();
        ensure!(
            path.last()
                .is_some_and(|p| p.x.abs_diff(end.x) <= 2 && p.y.abs_diff(end.y) <= 2),
            "Cannot preserve copper arc endpoints"
        );
        joins.witness(
            n,
            layer,
            [start, end],
            [path[0], *path.last().unwrap()],
            arc.id,
        )?;
        if let Ok(uuid) = n.scalar("uuid") {
            objects.insert(uuid.to_owned(), vec![arc.id]);
        }
        board.board.primitives.push(arc);
    }
    let normalized = tuning::capture(&doc, board, &objects, &joins, net, world, &mut report)?;
    joins.review(&doc, &mut report, &normalized)?;
    for n in doc.children("gr_text") {
        let layer = n.value("layer")?;
        if !layer.ends_with(".Cu") && !matches!(layer, "F.SilkS" | "B.SilkS") {
            report.notices.insert(format!(
                "Review board text on {layer}: {} (not plotted)",
                n.atom(1)?
            ));
        }
    }
    let mut rooms = BTreeMap::new();
    for z in doc.children("zone") {
        let Some(placement) = z
            .children("placement")
            .find(|p| p.value("enabled").ok() == Some("yes"))
        else {
            continue;
        };
        let Ok(sheet) = placement.value("sheetname") else {
            report
                .notices
                .insert("Review unsupported placement scope".into());
            continue;
        };
        let Some(members) = sheets.get(sheet) else {
            report
                .notices
                .insert(format!("Unresolved placement sheet {sheet}"));
            continue;
        };
        let name = z.value("name").unwrap_or(sheet).to_owned();
        let mut outline = z
            .one("polygon")?
            .one("pts")?
            .children("xy")
            .map(world)
            .collect::<Result<Vec<_>>>()?;
        if outline.first() == outline.last() {
            outline.pop();
        }
        ensure!(
            !name.trim().is_empty()
                && !rooms.values().any(|v| v == &name)
                && outline.len() <= 512
                && crate::board_shape::valid_outline(&outline),
            "Invalid placement room {name}"
        );
        rooms.insert(z.value("uuid")?.to_owned(), name.clone());
        board
            .board
            .placement
            .rooms
            .push(eda_model::placement::Room {
                locked: false,
                members_locked: false,
                placement_only: true,
                name,
                outline,
                members: members.clone(),
                exclude_others: false,
                max_height_um: 0,
            });
    }
    let version = if doc.children("version").next().is_some() {
        let value = doc.scalar("version")?;
        ensure!(
            value.len() == 8 && value.bytes().all(|b| b.is_ascii_digit()),
            "Check PCB version before applying fabrication defaults"
        );
        value.parse::<u32>()?
    } else {
        0
    };
    if doc
        .children("setup")
        .chain(doc.children("via"))
        .chain(doc.children("footprint").flat_map(|f| f.children("pad")))
        .any(kicad::protection::split)
    {
        report
            .notices
            .insert(kicad::protection::SPLIT_NOTICE.into());
    }
    (board.board.via_tenting, board.board.via_process) =
        kicad::protection::setup(doc.one("setup")?)?;
    let mut spans = std::collections::BTreeMap::new();
    let mut via_ids = Vec::new();
    let mut pending = BTreeSet::new();
    for n in doc.children("via") {
        let at = n.one("at")?;
        let (tented, protection) =
            kicad::protection::via(n, version < 20250228, board.board.via_tenting).with_context(
                || {
                    format!(
                        "Check via at {}, {} mm and correct fabrication choices",
                        at.atom(1).unwrap_or("?"),
                        at.atom(2).unwrap_or("?")
                    )
                },
            )?;
        if n.children("free").next().is_some() {
            match n.scalar("free")? {
                "yes" => {
                    report.notices.insert(
                        "Free vias retain their assigned net. Check connections after rerouting."
                            .into(),
                    );
                }
                "no" => (),
                _ => bail!("Check via free flag. Expected yes or no"),
            }
        }
        let mut micro = false;
        let span = n.one("layers")?;
        ensure!(
            span.items().len() == 3,
            "Via requires exactly two copper layer endpoints"
        );
        ensure!(
            n.one("drill")?.items().len() == 2,
            "Via requires a single round drill diameter"
        );
        ensure!(
            n.one("size")?.items().len() == 2,
            "Via requires a single land diameter"
        );
        let mut blind = false;
        let layer_mask = board
            .board
            .span(
                copper_layer(span.atom(1)?).context("Invalid via start")?,
                copper_layer(span.atom(2)?).context("Invalid via end")?,
            )
            .context("Unsupported via span")?;
        for item in n.items().iter().skip(1) {
            if let Node::Atom(token) = item {
                match token.as_str() {
                    "micro" => {
                        report.microvias += 1;
                        micro = true
                    }
                    "locked" => (),
                    "blind" => blind = true,
                    _ => bail!("Unsupported via type"),
                }
            }
        }
        ensure!(
            !blind || !micro && layer_mask != 3,
            "Blind via conflicts with through span or microvia technology"
        );
        spans.entry(layer_mask).or_insert([false; 2])[usize::from(micro)] = true;
        if micro {
            ensure!(
                board.board.expand(layer_mask).count_ones() == 2,
                "Microvia spans more than two layers"
            );
        }
        let id = Id::new_v4();
        if let Ok(uuid) = n.value("uuid") {
            objects.insert(uuid.to_owned(), vec![id]);
        }
        residuals.insert(id, [residual(n.one("at")?)?; 2]);
        let size = scalar(n, "size")?;
        let drill = scalar(n, "drill")?;
        let settings = kicad::drop_settings(n)?;
        if !settings.is_empty() {
            board.board.drops.via_settings.insert(id, settings);
            report.notices.insert(
                "Via teardrop settings retained for review. Add uses native taper settings.".into(),
            );
        }
        if let Some(policy) = kicad::protection::land_policy(n)? {
            ensure!(
                policy.source_zones.unwrap_or(0) & !board.board.expand(layer_mask) == 0,
                "Via zone connection outside drill span"
            );
            board.board.land_policies.insert(id, policy);
        }
        via_ids.push(id);
        if n.children("net").next().is_some() {
            n.scalar("net")?;
        }
        if pad_key(n).is_none() {
            use eda_model::primitive::{Face, Kind, Primitive};

            ensure!(
                !board.board.drops.via_settings.contains_key(&id),
                "Unassigned via teardrop settings require review"
            );
            let p = Primitive {
                id,
                kind: Kind::Via,
                via_protection: Some(protection),
                via_micro: micro,
                span: (layer_mask != 3)
                    .then(|| board.board.terminals(layer_mask))
                    .flatten(),
                face: Face::Multi,
                points: vec![world(at)?],
                locked: copper_locked(n)?,
                width: size.native(),
                width_nm: Some(size.nm() as i64),
                drill: drill.native(),
                drill_nm: Some(drill.nm() as i64),
                tented,
                ..Default::default()
            };
            ensure!(p.valid(), "Invalid unassigned via");
            board.board.primitives.push(p);
            if n.value("free").ok() != Some("yes") {
                pending.insert(id);
            }
            continue;
        }
        board.vias.push(Via {
            protection,
            diameter_nm: Some(size.nm() as i64),
            drill_nm: Some(drill.nm() as i64),
            micro: Some(micro),
            locked: copper_locked(n)?,
            id,
            net_id: net(n)?,
            position: world(n.one("at")?)?,
            diameter: size.native(),
            drill: drill.native(),
            layer_mask,
            tented,
            testpoints: [false; 4],
        });
    }

    if !board.board.land_policies.is_empty() {
        use eda_model::pcb::LandMode::*;
        for (mode, description) in [
            (All, "All lands"),
            (Connected, "Connected layers only"),
            (KeepEnds, "Start, end and connected layers"),
            (EndsOnly, "Start and end only, no internal contacts"),
        ] {
            let count = board
                .board
                .land_policies
                .values()
                .filter(|p| p.mode == mode)
                .count();
            if count > 0 {
                report.notices.insert(format!(
                    "Layer-specific pad and via lands · {description} · {count}"
                ));
            }
        }
        report.notices.insert("Drill spans, plating and mask openings remain independent of land removal. Saved zone connections control conditional flashes until repour or a relevant edit. Check both saved and repoured films.".into());
    }
    if !rooms.is_empty() {
        report.notices.insert(format!("{} placement areas retained as rooms without a containment rule. Check room members before replication.",rooms.len()));
    }
    for g in doc.children("group") {
        let mut group = eda_model::placement::Group {
            name: g.atom(1)?.to_owned(),
            members: vec![],
            rooms: vec![],
        };
        for member in g.one("members")?.items().iter().skip(1) {
            let Node::Atom(uuid) = member else {
                bail!("Invalid group member")
            };
            if let Some(ids) = objects
                .get(uuid)
                .or_else(|| objects.get(&board_identity(uuid).ok()?.to_string()))
            {
                group.members.extend(ids);
            } else if let Some(room) = rooms.get(uuid) {
                group.rooms.push(room.clone());
            } else {
                report
                    .notices
                    .insert(format!("Unmapped group member {uuid}"));
            }
        }
        board
            .board
            .placement
            .groups
            .insert(g.value("uuid")?.parse()?, group);
    }
    for via in &mut board.vias {
        if spans[&via.layer_mask] != [true, true] {
            via.micro = None;
        }
    }
    for (mask, [mechanical, laser]) in spans {
        let micro = laser && !mechanical;
        if mask == 3 && !laser {
            continue;
        }
        if board.board.stack.is_empty() {
            board.board.stack = eda_model::stack::preset(2);
        }
        if mask == 3 && mechanical {
            continue;
        }
        let mut indices = board
            .board
            .stack
            .iter()
            .enumerate()
            .filter(|(_, r)| r.layer.bit() & mask != 0)
            .map(|(i, _)| i);
        let first = indices.next().context("Missing start")?;
        let end = board.board.stack[indices.next_back().context("Missing end")?].layer;
        board.board.stack[first]
            .via_types
            .push(eda_model::stack::ViaType {
                end,
                micro,
                lands_um: vec![],
            });
    }
    if report.microvias > 0 {
        report.notices.insert(format!("{} microvias use a separate drill program. Review drill process and stack dimensions before fabrication.",report.microvias));
    }
    ensure!(state.pcb.valid_stack(), "Invalid layer stack");
    let mut names = BTreeMap::new();
    for (&key, &id) in &nets {
        let name = table.get(key).copied().unwrap_or(key);
        let native = &state
            .pcb
            .nets
            .iter()
            .find(|n| n.id == id)
            .context("Missing native net")?
            .name;
        if name != native {
            report.notices.insert(format!(
                "Review PCB net {name} → schematic {native}. Matched by pad membership."
            ));
        }
        ensure!(
            names.insert(name.to_owned(), id).is_none(),
            "Ambiguous KiCad net {name}"
        );
    }
    state.pcb.refresh_captions();
    for p in &mut state.pcb.board.primitives {
        if let Some(c) = &mut p.caption
            && let Some(src) = &mut c.copper_source
        {
            src.resolved.clone_from(&c.display);
        }
    }
    let ctx = eda_model::captions::Context::new(&state.pcb);
    for p in &state.pcb.board.primitives {
        let Some(c) = &p.caption else { continue };
        if let Some(layer) = p.face.signal_layer() {
            ensure!(
                state.pcb.board.signal(layer),
                "Missing or plane layer for copper lettering"
            );
            report.notices.insert(kicad::silk::COPPER.into());
            report.notices.insert(format!(
                "{} · {} · {}",
                eda_model::captions::layer(p.face, false),
                crate::captions::proposal(&state.pcb, p).message(),
                p.text
            ));
        } else {
            report.notices.insert(kicad::silk::FONT.into());
        }
        if loose && p.text.contains("${") {
            report.notices.insert("Standalone PCB · Only board and footprint text values are available. Import the project for project variables.".into());
        }
        if let Err(reason) = &c.display {
            report.notices.insert(ctx.describe(p, reason));
        } else if !p.copper_text() && !c.hidden && crate::legend::clipped(&state.pcb, p) {
            report
                .notices
                .insert(ctx.describe(p, "Overlay crosses board edge and will be clipped"));
        }
    }
    crate::export::protection::review(&state, &mut report.notices);
    for note in report.notices.difference(&schematic_notes) {
        report
            .notice_sources
            .entry(note.clone())
            .or_default()
            .insert(board_path.clone());
    }
    let (_, saved) =
        read_pours(&mut state, path, &doc, Some((&names, &mut report))).map_err(|e| {
            anyhow::anyhow!(
                "{} · {e:#}. Review source board settings and retry.",
                board_path.display()
            )
        })?;
    if let Some(source) = state
        .pcb
        .board
        .pours
        .imported_rules
        .as_mut()
        .and_then(|r| r.minima.as_mut())
    {
        source.residuals = residuals;
    }
    let mut propagated = BTreeMap::new();
    for (id, nets) in crate::land_policy::propagated(&state, pending) {
        if nets.len() == 1 {
            let net = *nets.first().unwrap();
            let pcb = &mut state.pcb;
            let i = pcb
                .board
                .primitives
                .iter()
                .position(|p| p.id == id)
                .context("Missing unassigned via")?;
            let p = pcb.board.primitives.remove(i);
            let mut v = crate::primitive::via_land(&p, Some(p.via_mask(&pcb.board)));
            v.net_id = net;
            propagated.insert(id, net);
            report.notices.insert(format!("Via at {:.6}, {:.6} mm takes net {} from touching copper under KiCad net propagation. Review the connection.",v.position.x as f64*0.00000254,v.position.y as f64*0.00000254,pcb.nets.iter().find(|n|n.id==net).context("Missing propagated net")?.name));
            pcb.vias.push(v);
        } else if nets.len() > 1 {
            report.notices.insert("Multiple nets touch an unassigned via. Retained No Net. Check drill and copper clearance in DRC.".into());
        }
    }
    if crate::primitive::free_vias(&state.pcb.board)
        .next()
        .is_some()
    {
        report.notices.insert(
            "Unassigned vias remain No Net. Assign a net in Via Properties before routing.".into(),
        );
    }
    read_masks(&mut state, &doc, false)?;
    for bit in [1, 2] {
        for paste in [false, true] {
            for w in crate::solder_mask::custom_windows(&state, bit, paste, None) {
                if w.vertices.is_empty() {
                    let p = state
                        .pcb
                        .pads
                        .iter()
                        .find(|p| p.id == w.id)
                        .context("Missing custom pad")?;
                    let c = state
                        .pcb
                        .components
                        .iter()
                        .find(|c| c.id == p.component_id)
                        .context("Missing custom pad owner")?;
                    bail!(
                        "{} pad {} · Reduce negative {} expansion to leave a nonempty opening",
                        c.designator,
                        p.number,
                        if paste { "paste" } else { "mask" }
                    );
                }
            }
        }
    }
    joins.check_contacts(&state)?;
    state.output_job.registration = crate::export::effective_registration(&state);
    process::import(&mut state, &doc, origin, &mut report)?;
    state.output_job.gerber_layers = [
        "top_copper",
        "bottom_copper",
        "top_mask",
        "bottom_mask",
        "top_silkscreen",
        "bottom_silkscreen",
        "top_paste",
        "bottom_paste",
        "board_outline",
    ]
    .map(String::from)
    .to_vec();
    state.output_job.gerber_layers.extend(
        state
            .pcb
            .board
            .layers()
            .into_iter()
            .filter(|l| l.bit() > 2)
            .map(Layer::gerber),
    );
    report.notices.retain(|s| !s.starts_with("Schematic only."));
    report.notices.insert("Review custom rules, net classes, keepouts and regenerated thermal reliefs. Review the imported job before production.".into());
    eda_format::project_io::validate_project(&state)?;
    if !loose {
        let pending = eco::propose(&state, rev);
        pending.pending_count()?;
        for row in pending.rows {
            if let eco::EcoOperation::DirectiveClass {
                name,
                members,
                packages,
            } = row.operation
            {
                report.notices.insert(format!(
                    "Pending {} class {name} · {}. Review in Update PCB before relying on rules.",
                    if packages.is_some() {
                        "component"
                    } else {
                        "net"
                    },
                    members.join(", ")
                ));
            } else if let eco::EcoOperation::Connections {
                pcb_component_id,
                settings,
            } = row.operation
                && row.valid
                && let Some(c) = state
                    .pcb
                    .components
                    .iter()
                    .find(|c| c.id == pcb_component_id)
                && c.connections.source_board
                && !settings.source_board
                && settings.local == c.connections.local
            {
                report.notices.insert(format!("{} · Update PCB Document can inherit omitted Pad Connections. Review the Connections row.",c.designator));
            } else {
                bail!("Imported board still requires synchronization")
            }
        }
    }
    layers::describe(&state, &mut report);
    let findings = crate::checks::drc(&state);
    ensure!(
        !findings.iter().any(|f| f.rule_id == "DRC_CLEARANCE"
            && f.measured.is_some_and(|m| m <= 0)
            && f.object_ids.iter().any(|id| isolated.contains(id))),
        "Unassigned singleton pad touches other copper"
    );
    // Compare the same geometry as DRC after installing residuals,
    // mask rules and process settings. Reuse the final fill cache.
    report.board_path = Some(board_path);
    report.physical = Some(std::sync::Arc::new(evidence::SourceGeometry::new(
        doc, origin, &state, saved, via_ids, propagated,
    )));
    report.refresh_geometry(&state, None)?;
    summarize_board(&state, &mut report, &findings);
    crate::mechanical::check_placements(&state)?;
    state.manifest.set_workflow(false);
    Ok((state, report))
}

pub(super) fn summarize_board(
    state: &ProjectState,
    report: &mut Conversion,
    findings: &[eda_model::rules::Finding],
) {
    let b = &state.pcb;
    for old in std::mem::take(&mut report.validation_rows).into_keys() {
        report.notices.remove(&old);
        report.notice_sources.remove(&old);
    }
    report.validation = findings.to_vec();
    report.drc_count = findings.len();
    for (i, f) in findings.iter().enumerate() {
        if f.rule_id == "DRC_CLEARANCE" && f.measured.is_some_and(|m| m <= 0) {
            report.notices.insert("DRC_CLEARANCE · different-net copper overlaps or touches. Check for a possible short before fabrication.".into());
        }
        let position = f
            .position
            .map(|p| format!("({}, {}) native units", p.x, p.y))
            .unwrap_or_else(|| "location unavailable".into());
        let objects = f
            .object_ids
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let line = format!(
            "{} · {} · finding {} of {} · {} · objects [{}] · Review in DRC.",
            f.rule_id,
            f.explanation,
            i + 1,
            findings.len(),
            position,
            objects
        );
        report.validation_rows.insert(line.clone(), i);
        if let Some(board) = &report.board_path {
            report
                .notice_sources
                .entry(line.clone())
                .or_default()
                .insert(board.clone());
        }
        report.notices.insert(line);
    }
    report.board_summary = Some(format!(
        "Tracks {} · Vias {} · Polygons {} · Holes {} · Arcs {} · Keepouts {}\nClasses {} · Rules {} · Profiles {} · DRC findings {}",
        b.tracks.len(),
        b.via_ids().count(),
        b.board.pours.polygons.len(),
        crate::geometry::nonplated_holes(state).len(),
        b.board.primitives.iter().filter(|p| p.arc()).count(),
        b.board.primitives.iter().filter(|p| p.keepout()).count(),
        b.board.routing.classes.len(),
        b.board.routing.rules.len(),
        b.board.routing.profiles.len(),
        findings.len()
    ));
}

use eda_model::{BoardComponent, pcb::DesignatorStyle, schematic::LegendLine};
fn font(n: &Node, label: &str, notes: &mut BTreeSet<String>) -> Result<(i64, i64)> {
    let (h, width, w) = kicad::silk::dimensions(n, false, &mut vec![])?;
    if width != h {
        notes.insert(format!("{label}: non-square KiCad text size. Retained source height with native glyph proportions. Check width and clearances."));
    }
    Ok((h, w))
}
fn hidden(n: &Node) -> bool {
    matches!(n.value("hide"), Ok("yes" | "true" | "1"))
        || n.items()
            .iter()
            .any(|x| matches!(x,Node::Atom(v) if v=="hide"))
}
fn fab_references(
    fp: &Node,
    c: &BoardComponent,
    notes: &mut BTreeSet<String>,
) -> Result<Vec<eda_model::pcb::FabReference>> {
    let mut refs = Vec::new();
    for n in fp.children("fp_text").chain(fp.children("property")) {
        if !matches!(n.value("layer"), Ok("F.Fab" | "B.Fab"))
            || !(matches!(n.atom(1), Ok("Reference" | "reference"))
                || matches!(
                    n.atom(2),
                    Ok("${REFERENCE}" | "%R" | "REF**" | ".Designator")
                ))
        {
            continue;
        }
        let read = || -> Result<eda_model::pcb::FabReference> {
            let at = n.one("at")?;
            let mut offset = xy(at)?;
            if c.bottom {
                offset.x = -offset.x;
            }
            let absolute = placement_angle(at.atom(3).unwrap_or("0"))?;
            let rotation = if c.bottom {
                c.rotation - absolute
            } else {
                absolute - c.rotation
            };
            let size = n.one("effects")?.one("font")?.one("size")?;
            let height = mm(size.atom(1)?.parse()?)?;
            let width = mm(size.atom(2)?.parse()?)?;
            ensure!(width > 0 && height > 0, "invalid Fab reference size");
            Ok(eda_model::pcb::FabReference {
                offset,
                rotation,
                height,
                width,
                opposite: (n.value("layer")? == "B.Fab") != c.bottom,
                visible: !hidden(n),
            })
        };
        match read() {
            Ok(r) => {
                if r.opposite || r.width != r.height {
                    notes.insert(format!(
                        "{}: assembly captions use component-side Fab text and native proportions.",
                        c.designator
                    ));
                }
                refs.push(r);
            }
            Err(err) => {
                notes.insert(format!("{}: omitted Fab reference ({err}).", c.designator));
            }
        }
    }
    if refs.iter().filter(|r| !r.opposite).count() > 1 {
        notes.insert(format!(
            "{}: multiple Fab references retained. Assembly uses the first on the component side.",
            c.designator
        ));
    }
    Ok(refs)
}
fn reference_style(
    fp: &Node,
    c: &BoardComponent,
    notes: &mut BTreeSet<String>,
) -> Result<Option<DesignatorStyle>> {
    let Some(n) = fp
        .children("property")
        .find(|v| v.atom(1).ok() == Some("Reference"))
        .or_else(|| {
            fp.children("fp_text")
                .find(|v| v.atom(1).ok() == Some("reference"))
        })
    else {
        return Ok(None);
    };
    if hidden(n)
        || !matches!(n.value("layer"), Ok("F.SilkS" | "B.SilkS"))
        || kicad::silk::reference_caption(n)?
    {
        return Ok(Some(DesignatorStyle {
            visible: false,
            ..Default::default()
        }));
    }
    let at = n.children("at").next().map(|_| n.one("at")).transpose()?;
    let (height, stroke) = font(n, &c.designator, notes)?;
    let mut offset = at.map(xy).transpose()?.unwrap_or_default();
    if c.bottom {
        offset.x = -offset.x;
    }
    // KiCad's stored angle can differ from the angle it actually plots.
    // "unlocked" opts out of Keep Upright, including the legacy inline form.
    let raw = at.and_then(|a| a.atom(3).ok()).unwrap_or("0");
    let stored = placement_angle(if raw == "unlocked" { "0" } else { raw })?;
    let unlocked = matches!(n.value("unlocked"), Ok("yes" | "true" | "1"))
        || raw == "unlocked"
        || at.and_then(|a| a.atom(4).ok()) == Some("unlocked");
    // Resolve in board coordinates before calculating the local baseline and
    // anchor so a half-turn leaves the reference centered at the source point.
    let absolute = if unlocked {
        stored
    } else {
        eda_model::Angle::from_micro(stored.micro() % 180_000_000)
    };
    let rotation = if c.bottom {
        c.rotation - absolute
    } else {
        absolute - c.rotation
    };
    let delta = rotate(
        Point::new(
            -((c.designator.len() * 6 - 1) as i64) * (height - stroke) / 12,
            -(height - stroke) / 2,
        ),
        rotation,
        false,
    );
    offset.x += delta.x;
    offset.y += delta.y;
    Ok(Some(DesignatorStyle {
        offset,
        rotation,
        stroke,
        height,
        visible: true,
    }))
}
// KiCad bitmap-derived polygons join holes to the exterior by walking
// the same edge twice. Resolve these bridges before plotting positive ink.
fn triangulate(points: &[Point]) -> Result<Vec<[Point; 3]>> {
    use i_overlay::{
        core::{fill_rule::FillRule, overlay_rule::OverlayRule},
        float::single::SingleFloatOverlay,
    };
    let ring: Vec<_> = points.iter().map(|p| [p.x as f64, p.y as f64]).collect();
    let mut triangles = vec![];
    for shape in ring.overlay(&ring, OverlayRule::Union, FillRule::EvenOdd) {
        let mut xy = vec![];
        let mut holes = vec![];
        for contour in shape {
            if !xy.is_empty() {
                holes.push(xy.len() / 2);
            }
            xy.extend(contour.into_iter().flatten());
        }
        let indices = earcutr::earcut(&xy, &holes, 2).context("triangulating graphic polygon")?;
        ensure!(
            earcutr::deviation(&xy, &holes, 2, &indices) < 1e-8,
            "incomplete graphic polygon"
        );
        let point = |i: usize| Point::new(xy[2 * i].round() as i64, xy[2 * i + 1].round() as i64);
        for t in indices.as_chunks::<3>().0 {
            triangles.push([point(t[0]), point(t[1]), point(t[2])]);
        }
    }
    ensure!(!triangles.is_empty(), "empty graphic polygon");
    Ok(triangles)
}

fn graphic_polygons(
    board: &mut eda_model::pcb::Board,
    parent: &Node,
    tag: &str,
    offset: Point,
    rotation: impl Into<eda_model::Angle> + Copy,
    notes: &mut BTreeSet<String>,
) -> Result<usize> {
    let mut count = 0;
    for poly in parent.children(tag) {
        use eda_model::pcb::GraphicMaterial::*;
        let layer = poly.scalar("layer")?;
        if layer == "Edge.Cuts"
            && let Some(stroke) = poly.children("stroke").next()
        {
            ensure!(
                stroke.scalar("width")?.parse::<f64>()? >= 0.,
                "Negative Edge.Cuts stroke"
            );
        }
        let (bottom, material) = match layer {
            "F.SilkS" => (false, Overlay),
            "B.SilkS" => (true, Overlay),
            "F.Cu" => (false, Copper),
            "B.Cu" => (true, Copper),
            "F.Mask" => (false, SolderMask),
            "B.Mask" => (true, SolderMask),
            _ => continue,
        };
        ensure!(
            material != Copper
                || (poly.children("net").next().is_none() || poly.scalar("net")? == "0"),
            "Review net-assigned graphic copper"
        );
        let mut vertices = vec![];
        for p in poly.one("pts")?.items().iter().skip(1) {
            ensure!(
                p.atom(0)? == "xy" && p.items().len() == 3,
                "unsupported graphic polygon vertex"
            );
            let d = rotate(xy(p)?, rotation, false);
            vertices.push(Point::new(offset.x + d.x, offset.y + d.y));
        }
        ensure!(vertices.len() >= 3, "invalid graphic polygon");
        let stroke = poly.one("stroke")?;
        let text = stroke.scalar("width")?;
        // KiCad 10 plots this specific filled silk polygon as a region
        // with no stroke. Keep the exception independent of native rounding.
        let raw_width = if tag == "gr_poly"
            && material == Overlay
            && text.trim_end_matches('0') == "-0.000001"
            && matches!(poly.scalar("fill")?, "yes" | "solid")
            && stroke.scalar("type")? == "solid"
        {
            notes.insert(format!("{layer} · Normalized −1 nm solid stroke on filled board polygons to no outline. Filled region retained."));
            0.
        } else {
            text.parse::<f64>()?
        };
        let width = mm(raw_width)?;
        ensure!(
            raw_width == 0. || width > 0,
            "Unsupported graphic stroke width"
        );
        if width > 0 && stroke.children("type").next().is_some() {
            ensure!(
                matches!(stroke.scalar("type")?, "solid" | "default"),
                "Unsupported graphic stroke pattern"
            );
        }
        let filled = match poly.scalar("fill")? {
            "yes" | "solid" => true,
            "no" | "none" => false,
            v => bail!("unsupported silk fill {v}"),
        };
        ensure!(
            width >= 0 && (filled || width > 0),
            "invalid graphic polygon stroke"
        );
        ensure!(
            material == Overlay || width == 0,
            "Review stroked copper or mask graphic polygon"
        );
        if filled {
            board.graphics.push(eda_model::pcb::BoardGraphic {
                locked: false,
                material,
                id: Id::new_v4(),
                bottom,
                triangles: triangulate(&vertices)?,
            });
        }
        if width > 0 {
            if vertices.last() != vertices.first() {
                vertices.push(vertices[0]);
            }
            board.legend.push(LegendLine {
                id: Id::new_v4(),
                bottom,
                width,
                vertices,
            });
        }
        count += 1;
    }
    Ok(count)
}

fn silk_width(n: &Node) -> Result<i64> {
    let stroke = n.one("stroke")?;
    if stroke.children("type").next().is_some() {
        ensure!(
            matches!(stroke.scalar("type")?, "solid" | "default"),
            "Unsupported silkscreen stroke pattern"
        );
    }
    stroke.scalar("width")?;
    length(stroke, "width")
}

// Reject underflow before conversion to the native grid. In particular,
// "-1e-999" parses as -0.0, which otherwise passes a nonnegative check.
fn disk_number(raw: &str) -> Result<f64> {
    let value = raw.parse::<f64>()?;
    let mantissa = raw.split(['e', 'E']).next().unwrap_or_default();
    ensure!(
        value.is_finite() && (value != 0. || !mantissa.bytes().any(|c| matches!(c, b'1'..=b'9'))),
        "Invalid silkscreen circle number {raw}"
    );
    Ok(value)
}

fn board_identity(raw: &str) -> Result<Id> {
    if raw.len() == 8 && raw.bytes().all(|c| c.is_ascii_hexdigit()) {
        Ok(Id::from_u128(u32::from_str_radix(raw, 16)?.into()))
    } else {
        Ok(raw.parse()?)
    }
}

// Group members are references, not declarations. Check the whole board
// before another owner's import can overwrite a disk's source mapping.
fn check_disk_owners(doc: &Node, disks: &BTreeSet<Id>) -> Result<()> {
    if disks.is_empty() {
        return Ok(());
    }
    let mut owners = BTreeSet::new();
    let mut todo = vec![doc];
    while let Some(n) = todo.pop() {
        for field in n.items().iter().filter(|f| matches!(f, Node::List(_))) {
            match field.atom(0) {
                Ok("uuid" | "tstamp") => {
                    if let Ok(raw) = field.atom(1)
                        && let Ok(id) = board_identity(raw)
                        && disks.contains(&id)
                    {
                        ensure!(
                            owners.insert(id),
                            "Duplicate silkscreen circle identity {id}"
                        );
                    }
                }
                _ => todo.push(field),
            }
        }
    }
    Ok(())
}

fn disk_identity(n: &Node) -> Result<Option<(&str, Id)>> {
    let mut key = None;
    for field in ["uuid", "tstamp"] {
        if n.children(field).next().is_some() {
            ensure!(key.is_none(), "Conflicting silkscreen circle identities");
            let raw = n.scalar(field)?;
            let id = if field == "tstamp" {
                board_identity(raw)?
            } else {
                raw.parse::<Id>()?
            };
            ensure!(!id.is_nil(), "Empty silkscreen circle identity");
            key = Some((raw, id));
        }
    }
    Ok(key)
}

fn disk_locked(n: &Node) -> Result<bool> {
    let count = n
        .items()
        .iter()
        .filter(|f| matches!(f, Node::Atom(s) if s=="locked"))
        .count();
    ensure!(
        count <= 1 && (count == 0 || n.children("locked").next().is_none()),
        "Conflicting silkscreen circle locks"
    );
    if n.children("locked").next().is_none() {
        return Ok(count == 1);
    }
    if n.one("locked")?.items().len() == 1 {
        return Ok(true);
    }
    match n.scalar("locked")? {
        "yes" | "true" | "1" => Ok(true),
        "no" | "false" | "0" => Ok(false),
        _ => bail!("Invalid silkscreen circle lock"),
    }
}

fn disk_width(n: &Node, notes: &mut BTreeSet<String>) -> Result<f64> {
    // KiCad 10 plots an omitted width as zero on a filled circle.
    // Distinguish it from an ambiguous or malformed width.
    let source = if n.children("stroke").next().is_some() {
        ensure!(
            n.children("width").next().is_none(),
            "Conflicting circle strokes"
        );
        let stroke = n.one("stroke")?;
        ensure!(
            stroke
                .items()
                .iter()
                .skip(1)
                .all(|f| matches!(f.atom(0), Ok("width" | "type" | "color")))
                && (stroke.children("type").next().is_none()
                    || matches!(stroke.scalar("type")?, "solid" | "default")),
            "Unsupported filled silkscreen circle stroke"
        );
        if stroke.children("color").next().is_some() {
            let color = stroke.one("color")?;
            ensure!(color.items().len() == 5, "Invalid silkscreen circle color");
            for i in 1..=3 {
                color.atom(i)?.parse::<u8>()?;
            }
            ensure!(
                (0.0..=1.).contains(&disk_number(color.atom(4)?)?),
                "Invalid silkscreen circle opacity"
            );
            notes.insert(format!(
                "{} · Filled circle stroke colors use the native Overlay display color.",
                n.scalar("layer")?
            ));
        }
        stroke
    } else {
        n
    };
    if source.children("width").next().is_none() {
        notes.insert(format!(
            "{} · Filled circles without a stroke width use zero outline width.",
            n.scalar("layer")?
        ));
        return Ok(0.);
    }
    let width = disk_number(source.scalar("width")?)?;
    ensure!(width >= 0., "Invalid filled silkscreen circle width");
    Ok(width)
}

// A solid stroke is centered on the circle. Fold its outer half into a
// single radial mesh so dragging the fill cannot leave a detached outline.
fn silk_disk(
    n: &Node,
    origin: Point,
    bottom: bool,
    notes: &mut BTreeSet<String>,
) -> Result<eda_model::pcb::BoardGraphic> {
    for field in n.items().iter().skip(1) {
        if matches!(field, Node::Atom(s) if s=="locked") {
            continue;
        }
        match field.atom(0)? {
            "center" | "end" | "layer" | "fill" | "stroke" | "width" | "uuid" | "tstamp"
            | "locked" => {}
            key @ ("status" | "net" | "solder_mask_margin") => {
                let raw = n.scalar(key)?;
                // A quoted "0" is an assigned net name, not a net code.
                ensure!(
                    match key {
                        "net" => matches!(field.items(),[_, Node::Atom(s)] if s=="0"),
                        "status" => raw == "0",
                        _ => disk_number(raw)? == 0.,
                    },
                    "Unsupported filled silkscreen circle {key}"
                );
                notes.insert(format!(
                    "{} · Zero {key} on filled circles has no effect on native Overlay graphics.",
                    n.scalar("layer")?
                ));
            }
            key => bail!("Unsupported filled silkscreen circle field {key}"),
        }
    }
    let width = disk_width(n, notes)?;
    let center = n.one("center")?;
    let end = n.one("end")?;
    ensure!(
        center.items().len() == 3 && end.items().len() == 3,
        "Invalid silkscreen circle controls"
    );
    let point = |node: &Node| -> Result<Point> {
        Ok(Point::new(
            mm(disk_number(node.atom(1)?)?)?,
            -mm(disk_number(node.atom(2)?)?)?,
        ))
    };
    let c = point(center)?;
    let e = point(end)?;
    ensure!(c != e, "Degenerate filled silkscreen circle");
    let radius =
        (((e.x - c.x) as f64).hypot((e.y - c.y) as f64) + mm(width)? as f64 / 2.).round() as i64;
    let center = Point::new(c.x - origin.x, c.y - origin.y);
    // Start on +X. The native quarter-symmetric path includes each extremum.
    let mut rim =
        eda_model::marks::Curve::Circle.path(&[center, Point::new(center.x + radius, center.y)]);
    rim.dedup();
    let disk = eda_model::pcb::BoardGraphic {
        locked: disk_locked(n)?,
        id: Id::new_v4(),
        bottom,
        material: eda_model::pcb::GraphicMaterial::Overlay,
        triangles: rim.windows(2).map(|p| [center, p[0], p[1]]).collect(),
    };
    ensure!(
        disk.valid_geometry(),
        "Degenerate or oversized filled silkscreen circle"
    );
    Ok(disk)
}

fn artwork(
    doc: &Node,
    graphics: &mut Vec<eda_model::pcb::BoardGraphic>,
    origin: Point,
    notes: &mut BTreeSet<String>,
    objects: &mut BTreeMap<String, Vec<Id>>,
) -> Result<Vec<LegendLine>> {
    let mut out = vec![];
    let mut disk_ids = BTreeSet::new();
    let mut curve_vertices = 0;
    for n in doc.items() {
        let bottom = match n.value("layer") {
            Ok("B.SilkS") => true,
            Ok("F.SilkS") => false,
            _ => continue,
        };
        let start = out.len();
        let mut line = |a: Point, b: Point, width| {
            out.push(LegendLine {
                bottom,
                id: Id::new_v4(),
                width,
                vertices: vec![a, b]
                    .into_iter()
                    .map(|p| Point::new(p.x - origin.x, p.y - origin.y))
                    .collect(),
            })
        };
        match n.atom(0)? {
            "gr_poly" => continue,
            "gr_line" => line(xy(n.one("start")?)?, xy(n.one("end")?)?, silk_width(n)?),
            tag @ ("gr_arc" | "gr_circle") => {
                use eda_model::marks::Curve;
                if n.children("fill").next().is_some()
                    && !matches!(n.scalar("fill")?, "no" | "none")
                {
                    if tag == "gr_circle" {
                        ensure!(
                            matches!(n.scalar("fill")?, "yes" | "solid"),
                            "Unsupported silkscreen circle fill"
                        );
                        let disk = silk_disk(n, origin, bottom, notes)?;
                        curve_vertices += disk.triangles.len();
                        ensure!(curve_vertices <= 500_000, "Oversized silkscreen artwork");
                        let layer = n.scalar("layer")?;
                        notes.insert(format!("{layer} · Filled circles including solid strokes retained as editable overlay graphics. No circular radius editing. Review faceted outlines before fabrication."));
                        if disk.locked {
                            notes.insert(format!("{layer} · Source lock retained on filled circles. Clear Locked in PCB Graphic and apply before editing."));
                        }
                        if let Some((uuid, id)) = disk_identity(n)? {
                            ensure!(
                                disk_ids.insert(id) && !objects.contains_key(uuid),
                                "Duplicate silkscreen circle identity"
                            );
                            objects.insert(id.to_string(), vec![disk.id]);
                        }
                        graphics.push(disk);
                        continue;
                    }
                    notes.insert(format!("Unsupported filled {tag} on {} omitted. Recreate this artwork before release.", n.scalar("layer")?));
                    continue;
                }
                let width = silk_width(n)?;
                let point = |tag| -> Result<Point> {
                    let p = n.one(tag)?;
                    ensure!(p.items().len() == 3, "Invalid silkscreen {tag}");
                    xy(p)
                };
                let mut vertices = if tag == "gr_arc" {
                    Curve::Arc.path(&[point("start")?, point("mid")?, point("end")?])
                } else {
                    Curve::Circle.path(&[point("center")?, point("end")?])
                };
                vertices.dedup();
                curve_vertices += vertices.len();
                ensure!(
                    vertices.len() >= 3 && curve_vertices <= 500_000,
                    "Degenerate or oversized silkscreen {tag}. Check geometry and simplify board artwork."
                );
                for v in &mut vertices {
                    v.x -= origin.x;
                    v.y -= origin.y;
                }
                out.push(LegendLine {
                    id: Id::new_v4(),
                    bottom,
                    width,
                    vertices,
                });
                notes.insert("Silkscreen arcs and circles retained as legend polylines with up to 0.001 mm chord deviation. Review curves before fabrication.".into());
            }
            "gr_rect"
                if n.scalar("fill").ok() == Some("no")
                    && matches!(n.one("stroke")?.scalar("type"), Ok("solid" | "default")) =>
            {
                let a = xy(n.one("start")?)?;
                let b = xy(n.one("end")?)?;
                let width = length(n.one("stroke")?, "width")?;
                ensure!(a != b, "Collapsed silk rectangle");
                if a.x == b.x || a.y == b.y {
                    line(a, b, width);
                } else {
                    let c = Point::new(a.x, b.y);
                    let d = Point::new(b.x, a.y);
                    for (from, to) in [(a, c), (c, b), (b, d), (d, a)] {
                        line(from, to, width);
                    }
                }
                notes.insert("Unfilled silk rectangles retained as legend lines, without individual rectangle editing.".into());
            }
            "gr_text" | "target" | "dimension" => continue,
            "gr_text_box" => {
                let boxed = n.atom(0)? == "gr_text_box";
                let at = n.one(if boxed { "start" } else { "at" })?;
                let base = xy(at)?;
                let text = n.atom(1)?;
                let (h, w) = font(n, "Board legend", notes)?;
                let step = (h - w) as f64 / 6.;
                let rot = angle(at.atom(3).unwrap_or("0"))?;
                let justify = n
                    .children("effects")
                    .next()
                    .and_then(|e| e.children("justify").next());
                let has = |key: &str| {
                    justify.is_some_and(|j| {
                        j.items()
                            .iter()
                            .any(|v| matches!(v,Node::Atom(s) if s==key))
                    })
                };
                let rows = text.lines().count() as f64;
                let y = if boxed || has("top") {
                    -6.
                } else if has("bottom") {
                    (rows - 1.) * 9.
                } else {
                    (rows - 1.) * 4.5 - 3.
                };
                for (row, s) in text.lines().enumerate() {
                    let len = s.chars().count() as f64 * 6.;
                    let x = if boxed || has("left") {
                        0.
                    } else if has("right") {
                        -len
                    } else {
                        -len / 2.
                    };
                    let pos = |dx: f64, dy: f64| {
                        let p = rotate(
                            Point::new(
                                ((x + dx) * step).round() as i64,
                                ((y + dy - row as f64 * 9.) * step).round() as i64,
                            ),
                            rot,
                            has("mirror"),
                        );
                        Point::new(base.x + p.x, base.y + p.y)
                    };
                    for (i, ch) in s.chars().enumerate().filter(|(_, c)| *c != ' ') {
                        for (j, bits) in crate::legend::glyph(ch).iter().enumerate() {
                            for k in 0..5 {
                                if bits & (16 >> k) != 0 {
                                    let u = (i * 6 + k) as f64;
                                    let v = (6 - j) as f64;
                                    line(pos(u, v), pos(u + 0.75, v), w);
                                }
                            }
                        }
                    }
                }
                notes.insert("Silk text uses Copperfold uppercase glyphs and approximate spacing. Check substitutions, justification and text box borders.".into());
            }
            kind => {
                notes.insert(format!("Unsupported board silk {kind} omitted"));
            }
        }
        if let Ok(uuid) = n.value("uuid")
            && out.len() > start
        {
            objects.insert(uuid.to_owned(), out[start..].iter().map(|l| l.id).collect());
        }
    }
    check_disk_owners(doc, &disk_ids)?;
    Ok(out)
}

/// Offer only a short link between two pads of a single part, and only if
/// the resulting board passes a full repour and all DRC rules.
pub fn suggested_link(s: &ProjectState) -> Option<(String, Track)> {
    let findings = crate::checks::drc(s);
    let [f] = findings.as_slice() else {
        return None;
    };
    if f.rule_id != "DRC_UNROUTED" || f.measured? > mm(0.5).ok()? {
        return None;
    }
    let copper = crate::geometry::copper(s);
    let pad = |id| s.pcb.pads.iter().find(|p| p.id == id);
    let land = |id| copper.iter().find(|p| p.object_id == id);
    let [a, b] = f.object_ids.as_slice() else {
        return None;
    };
    let (pa, pb) = (pad(*a)?, pad(*b)?);
    if pa.component_id != pb.component_id || pa.net_id != pb.net_id {
        return None;
    }
    let net_id = pa.net_id?;
    let part = s.pcb.components.iter().find(|c| c.id == pa.component_id)?;
    let (a, b) = (land(*a)?, land(*b)?);
    let (start, end) = (a.anchor(), b.anchor());
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    if dx.abs().max(dy.abs()) > mm(3.).ok()? {
        return None;
    }
    let m = dx.abs().min(dy.abs());
    let layer = match a.layers & b.layers & 3 {
        1 | 3 => Layer::TopCopper,
        2 => Layer::BottomCopper,
        _ => return None,
    };
    let width =
        crate::checks::route_width(s, net_id, &crate::checks::constraints(s)).max(mm(0.2).ok()?);
    for mid in [
        Point::new(start.x + dx.signum() * m, start.y + dy.signum() * m),
        Point::new(end.x - dx.signum() * m, end.y - dy.signum() * m),
    ] {
        let mut vertices = vec![start, mid, end];
        vertices.dedup();
        let t = Track {
            width_nm: None,
            locked: false,
            id: Id::new_v4(),
            net_id,
            layer,
            width,
            vertices,
        };
        let mut trial = s.clone();
        trial.pcb.tracks.push(t.clone());
        if crate::checks::drc(&trial).is_empty() {
            return Some((
                format!(
                    "Add {:.3} mm {} link on {} between pads {} and {} (rechecked DRC clean)",
                    width as f64 * 0.00000254,
                    if layer == Layer::TopCopper {
                        "Top Layer"
                    } else {
                        "Bottom Layer"
                    },
                    part.designator,
                    pa.number,
                    pb.number
                ),
                t,
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    const SILK_DISK: &str = "(gr_circle(center 51 44)(end 52.2 45.6)(stroke(width 0.2)(type solid))(fill yes)(layer F.SilkS)(locked yes))";

    #[test]
    fn silk_disk_retains_stroke_and_fill_as_one_selection() -> Result<()> {
        let back = SILK_DISK
            .replace("F.SilkS", "B.SilkS")
            .replace("width 0.2", "width 0");
        let hollow = SILK_DISK
            .replace("fill yes", "fill no")
            .replace("(locked yes)", "");
        let doc = Node::parse(&format!("(board {SILK_DISK}{SILK_DISK}{back}{hollow})"))?;
        let origin = Point::new(mm(39.)?, -mm(61.)?);
        let mut graphics = vec![];
        let mut notes = BTreeSet::new();
        let lines = artwork(
            &doc,
            &mut graphics,
            origin,
            &mut notes,
            &mut BTreeMap::new(),
        )?;
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].vertices.first(), lines[0].vertices.last());
        assert!(notes.iter().any(|s| s.contains("Source lock retained")));
        assert!(notes.iter().any(|s| s.contains("editable overlay")));
        assert_eq!(graphics.len(), 3);
        assert!(graphics.iter().all(|g| g.locked));
        assert_ne!(graphics[0].id, graphics[1].id);
        assert_eq!(graphics[0].triangles, graphics[1].triangles);
        for (g, bottom, r) in [(&graphics[0], false, 2.1), (&graphics[2], true, 2.)] {
            assert_eq!(g.bottom, bottom);
            assert_eq!(g.material, eda_model::pcb::GraphicMaterial::Overlay);
            let ink = |x| -> Result<bool> {
                let q = Point::new(mm(12. + x)?, mm(17.)?).into();
                Ok(g.triangles
                    .iter()
                    .any(|t| crate::geometry::inside_polygon(q, &t.map(Into::into))))
            };
            assert!(ink(0.)? && ink(r - 0.003)? && !ink(r + 0.003)?);
            let mut area = 0.;
            let mut last = g.triangles.last().unwrap()[2];
            for &[center, a, b] in &g.triangles {
                assert_eq!(last, a);
                last = b;
                let xy = |p: Point| (p.x as f64 * 0.00000254 - 12., p.y as f64 * 0.00000254 - 17.);
                let (x, y) = xy(a);
                let (u, v) = xy(b);
                assert!(xy(center).0.hypot(xy(center).1) < 0.00001);
                let cross = x * v - y * u;
                assert!(cross > 0.);
                assert!(x.hypot(y) <= r + 0.002 && cross / (x - u).hypot(y - v) >= r - 0.002);
                area += cross / 2.;
            }
            assert!(
                (area - std::f64::consts::PI * r * r).abs() < std::f64::consts::TAU * r * 0.002
            );
        }
        Ok(())
    }

    #[test]
    fn silk_disk_lock_requires_separate_unlock_after_native_reopen() -> Result<()> {
        use crate::{Command, Coordinate, Engine};
        use eda_format::project_io::{load_project, save_all};
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj");
        let mut state = load_project(&source)?;
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("power_io.edaproj");
        let disk = silk_disk(
            &Node::parse(SILK_DISK)?,
            Point::new(mm(39.)?, -mm(61.)?),
            false,
            &mut BTreeSet::new(),
        )?;
        state.pcb.board.graphics.push(disk.clone());
        save_all(&path, &state)?;
        let mut engine = Engine::new(load_project(&path)?);
        let edit = |graphic| Command::SetBoardGraphic {
            previous: Some(disk.clone()),
            graphic,
        };
        let mut unlocked = disk.clone();
        unlocked.locked = false;
        let mut changed = unlocked.clone();
        changed.bottom = true;
        let mut moved = disk.clone();
        for p in moved.triangles.iter_mut().flatten() {
            p.x += 100;
        }
        for command in [
            edit(None),
            edit(Some(changed.clone())),
            edit(Some(moved)),
            Command::MoveBoard {
                offset: Coordinate {
                    x: "1".into(),
                    y: "0".into(),
                    unit: eda_model::Unit::Millimeter,
                },
            },
        ] {
            let revision = engine.revision();
            let error = engine.execute(revision, command).unwrap_err();
            assert!(error.to_string().contains("Locked graphic"), "{error}");
            assert_eq!(engine.revision(), revision);
            assert_eq!(engine.snapshot().pcb.board.graphics.last(), Some(&disk));
        }
        engine.execute(engine.revision(), edit(Some(unlocked.clone())))?;
        let transaction_id = engine.undo_tip().unwrap();
        engine.execute(engine.revision(), Command::Undo { transaction_id })?;
        assert_eq!(engine.snapshot().pcb.board.graphics.last(), Some(&disk));
        engine.execute(engine.revision(), Command::Redo { transaction_id })?;
        engine.execute(
            engine.revision(),
            Command::SetBoardGraphic {
                previous: Some(unlocked),
                graphic: Some(changed.clone()),
            },
        )?;
        save_all(&path, engine.snapshot())?;
        assert_eq!(
            load_project(&path)?.pcb.board.graphics.last(),
            Some(&changed)
        );
        Ok(())
    }

    #[test]
    fn silk_disk_omitted_width_matches_zero_and_reports_lock() -> Result<()> {
        let mut notes = BTreeSet::new();
        let mut graphics = vec![];
        let doc = Node::parse(&format!(
            "(board {})",
            [
                "",
                "(stroke)",
                "(stroke(type default))",
                "(width 0)",
                "(stroke(width 0)(type solid))",
                "(stroke(width 0)(type solid))(status 0)(net 0)(solder_mask_margin 0)"
            ]
            .map(|s| SILK_DISK
                .replace("(stroke(width 0.2)(type solid))", s)
                .replace("(locked yes)", "(locked)"))
            .join("")
        ))?;
        assert!(
            artwork(
                &doc,
                &mut graphics,
                Point::default(),
                &mut notes,
                &mut BTreeMap::new()
            )?
            .is_empty()
        );
        assert_eq!(graphics.len(), 6);
        assert!(graphics.iter().all(|g| g.locked));
        assert!(
            graphics
                .iter()
                .all(|g| g.triangles == graphics[0].triangles)
        );
        assert!(notes.iter().any(|s| s.contains("zero outline width")));
        assert!(notes.iter().any(|s| s.contains("Source lock retained")));
        Ok(())
    }

    #[test]
    fn silk_disk_color_and_identity_preserve_geometry() -> Result<()> {
        let id = Id::new_v4();
        let tagged = SILK_DISK.replace("locked yes", &format!("uuid {id}"));
        for color in ["0 0 0 0", "225 35 12 1"] {
            let colored = tagged.replace("type solid", &format!("type solid)(color {color}"));
            let mut notes = BTreeSet::new();
            let mut graphics = vec![];
            let mut objects = BTreeMap::new();
            let doc = Node::parse(&format!("(board {colored}{SILK_DISK})"))?;
            assert!(
                artwork(
                    &doc,
                    &mut graphics,
                    Point::default(),
                    &mut notes,
                    &mut objects
                )?
                .is_empty()
            );
            assert_eq!(graphics[0].triangles, graphics[1].triangles);
            assert!(!graphics[0].locked && graphics[1].locked);
            assert_eq!(objects[&id.to_string()], [graphics[0].id]);
            assert!(notes.iter().any(|s| s.contains("Overlay display color")));
        }
        let repeated = Node::parse(&format!("(board {tagged}{tagged})"))?;
        assert!(
            artwork(
                &repeated,
                &mut vec![],
                Point::default(),
                &mut BTreeSet::new(),
                &mut BTreeMap::new()
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn silk_disk_rejects_ambiguous_or_degenerate_ink() -> Result<()> {
        for broken in [
            SILK_DISK.replace("width 0.2", "width -0.000001"),
            SILK_DISK.replace("width 0.2", "width NaN"),
            SILK_DISK.replace("width 0.2", "width -1e-999"),
            SILK_DISK.replace("width 0.2", "width 1e-999"),
            SILK_DISK.replace("type solid", "type solid)(color 0 0 0"),
            SILK_DISK.replace("type solid", "type solid)(color 256 0 0 1"),
            SILK_DISK.replace("type solid", "type solid)(color 0 0 0 2"),
            SILK_DISK.replace("type solid", "type solid)(color 0 0 0 1)(color 0 0 0 0"),
            SILK_DISK.replace("locked yes", "locked no yes"),
            SILK_DISK.replace("locked yes", "locked yes)(locked no"),
            SILK_DISK.replace("(locked yes)", "locked (locked no)"),
            SILK_DISK.replace("locked yes", "uuid wrong)(uuid whut"),
            SILK_DISK.replace("locked yes", "uuid wrong"),
            SILK_DISK.replace("locked yes", "tstamp 1234ABCD)(tstamp 1234ABCD"),
            SILK_DISK.replace("width 0.2", "width 0.2 1"),
            SILK_DISK.replace("width 0.2", "width"),
            SILK_DISK.replace("(fill yes)", "(width 0.1)(fill yes)"),
            SILK_DISK.replace("width 0.2", "width 0.2)(width 0.1"),
            SILK_DISK.replace("type solid", "type dash"),
            SILK_DISK.replace("type solid", "type solid)(unknown 1"),
            SILK_DISK.replace("fill yes", "fill hatch"),
            SILK_DISK.replace("locked yes", "net 1"),
            SILK_DISK.replace("locked yes", r#"net "0""#),
            SILK_DISK.replace("locked yes", "status 1"),
            SILK_DISK.replace("locked yes", "solder_mask_margin 0.1"),
            SILK_DISK.replace("52.2 45.6", "51 44"),
            SILK_DISK.replace("52.2 45.6", "99999 44"),
        ] {
            let doc = Node::parse(&format!("(kicad_pcb {broken})"))?;
            let mut graphics = vec![];
            assert!(
                artwork(
                    &doc,
                    &mut graphics,
                    Point::default(),
                    &mut BTreeSet::new(),
                    &mut BTreeMap::new()
                )
                .is_err(),
                "{broken}"
            );
            assert!(graphics.is_empty());
        }
        Ok(())
    }

    use super::*;
    #[test]
    fn separate_mount_contacts_distinguish_numeric_names_and_legacy_aliases() {
        let board = |a: &str, b: &str, extra: &str| {
            Node::parse(&format!("(kicad_pcb(footprint X(property Reference H1)(pad MP(net {a})(pintype passive+no_connect))(pad MP(net {b})(pintype passive+no_connect))){extra})")).unwrap()
        };
        let names = board(r#""0""#, r#""1""#, "");
        assert_eq!(separate_nc(&names, &BTreeMap::new()).unwrap().len(), 2);
        let numeric = BTreeMap::from([("1", "A"), ("2", "B")]);
        for zone in [
            "(zone(net_name A))",
            "(zone(net 0)(net_name B))",
            "(zone(net 1))",
        ] {
            assert!(separate_nc(&board("1 A", "2 B", zone), &numeric).is_err());
        }
        assert!(separate_nc(&board(r#"0 """#, "2 B", ""), &numeric).is_err());
    }
    #[test]
    fn malformed_or_unrepresentable_artwork_stops_import() {
        let polygon = "(gr_poly(pts(xy 0 0)(xy 5 0)(xy 5 4))(stroke(width 0)(type solid))(fill yes)(layer F.Cu))";
        for broken in [
            polygon.replace("F.Cu)", "F.Cu)(net 1)"),
            polygon.replace("width 0", "width 0.1"),
            polygon.replace("width 0", "width 0.000001"),
            polygon
                .replace("width 0", "width 0.2")
                .replace("F.Cu", "B.Mask"),
            polygon.replace("xy 5 0", "xy 5 0 4"),
            polygon.replace("xy 5 0", "xy 0 0"),
            polygon.replace("fill yes", "fill yes no"),
            polygon.replace("width 0", "width 0 1"),
        ] {
            let doc = Node::parse(&format!("(board {broken})")).unwrap();
            let mut board = eda_model::pcb::Board::default();
            assert!(
                graphic_polygons(
                    &mut board,
                    &doc,
                    "gr_poly",
                    Point::default(),
                    0,
                    &mut BTreeSet::new()
                )
                .is_err(),
                "{broken}"
            );
            assert!(board.graphics.is_empty());
        }
    }
    #[test]
    fn reference_uses_plotted_angle_and_preserves_center_on_both_sides() {
        let mut component = BoardComponent {
            placement: None,
            standalone: None,
            hardware: None,
            kicad_id: None,
            fab_references: None,
            connections: Default::default(),
            condensed: false,
            swap_enabled: None,
            pending_gate_swap: None,
            id: Id::new_v4(),
            legend: None,
            source_component_id: Id::new_v4(),
            footprint_id: Id::new_v4(),
            position: Point::default(),
            rotation: 0.into(),
            bottom: false,
            designator: "R50".into(),
        };
        let fp=Node::parse(r#"(footprint "test" (property "Reference" "R50" (at 0 0) (layer "F.SilkS") (effects (font (size 2 1) (thickness 0.15)))))"#).unwrap();
        let mut notes = BTreeSet::new();
        let style = reference_style(&fp, &component, &mut notes)
            .unwrap()
            .unwrap();
        assert_eq!(style.height, mm(2.).unwrap());
        assert!(
            notes
                .iter()
                .any(|s| s.contains("R50") && s.contains("non-square"))
        );
        for bottom in [false, true] {
            component.bottom = bottom;
            let layer = if bottom { "B.SilkS" } else { "F.SilkS" };
            for rotation in [0, 90, 180, 270] {
                component.rotation = rotation.into();
                let centered = |at: &str| {
                    let fp = Node::parse(&format!(
                        r#"(footprint test(property Reference R50 {at}(layer {layer})))"#
                    ))
                    .unwrap();
                    reference_style(&fp, &component, &mut BTreeSet::new())
                        .unwrap()
                        .unwrap()
                };
                assert_eq!(centered(""), centered("(at 0 0 0)"));
                assert_eq!(centered("").height, mm(1.27).unwrap());
                assert_eq!(centered("").stroke, mm(0.15875).unwrap());
                assert_eq!(centered("(effects)").height, mm(1.524).unwrap());
                assert_eq!(centered("(effects)").stroke, mm(0.1905).unwrap());
                let style = |angle: &str, extra: &str| {
                    let fp=Node::parse(&format!(r#"(footprint "test" (property "Reference" "R50" (at -2.5 0.1 {angle}) {extra} (layer "{layer}") (effects (font (size 1 1) (thickness 0.15)))))"#)).unwrap();
                    reference_style(&fp, &component, &mut BTreeSet::new())
                        .unwrap()
                        .unwrap()
                };
                for (stored, visible) in [("180", "0"), ("270", "90"), ("-90", "90")] {
                    let upright = style(visible, "(unlocked yes)");
                    assert_eq!(style(stored, ""), upright);
                    assert_eq!(style(stored, "(unlocked no)"), upright);
                    let literal = style(stored, "(unlocked yes)");
                    assert_eq!(literal, style(&format!("{stored} unlocked"), ""));
                    assert_eq!(literal.rotation + 180.into(), upright.rotation);
                    assert_eq!(
                        literal.offset.x + upright.offset.x,
                        2 * mm(if bottom { 2.5 } else { -2.5 }).unwrap()
                    );
                    assert_eq!(literal.offset.y + upright.offset.y, -2 * mm(0.1).unwrap());
                }
            }
        }
    }
}
