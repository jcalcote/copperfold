use super::{LibraryEntry, LibraryPart, LibrarySource, sexpr::Node};
use anyhow::{Context, Result, bail, ensure};
use eda_model::{
    ElectricalType, Footprint, FootprintPad, Id, PadShape, Pin, Point, Symbol, Unit,
    schematic::ImportOrigin, units::parse_length,
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub(super) struct LibrePcb {
    roots: Vec<PathBuf>,
}

impl LibrePcb {
    pub fn open(locator: &str) -> Result<Self> {
        if locator == "official:all" {
            return Ok(Self {
                roots: super::registry::roots(false)?,
            });
        }
        let root = if locator == "official:base" {
            super::official::base()?
        } else {
            PathBuf::from(locator)
        };
        let mut roots = Vec::new();
        if root.join(".librepcb-lib").is_file() {
            roots.push(root);
        } else {
            for child in fs::read_dir(&root)
                .with_context(|| format!("reading library folder {}", root.display()))?
            {
                let path = child?.path();
                if path.join(".librepcb-lib").is_file() {
                    roots.push(path);
                }
            }
        }
        ensure!(
            !roots.is_empty(),
            "choose a LibrePCB library or a folder containing libraries"
        );
        roots.sort();
        for root in &roots {
            version(root, "lib")?;
        }
        Ok(Self { roots })
    }

    fn step(&self, package: Id, fp: &Node) -> Result<eda_model::schematic::StepModel> {
        let mut models = fp.children("3d_model");
        let id = object_id(models.next().context("No mechanical model")?)?;
        ensure!(
            models.next().is_none(),
            "Multiple 3D models require manual selection"
        );
        let path = self
            .roots
            .iter()
            .map(|r| {
                r.join("pkg")
                    .join(package.to_string())
                    .join(format!("{id}.step"))
            })
            .find(|p| p.is_file())
            .context("STEP absent from package")?;
        let mut model = crate::mechanical::read(&path)?;
        let xyz = |key| -> Result<[f64; 3]> {
            let node = fp.one(key)?;
            Ok([
                node.atom(1)?.parse()?,
                node.atom(2)?.parse()?,
                node.atom(3)?.parse()?,
            ])
        };
        let placement = crate::mechanical::Placement {
            offset: xyz("3d_position")?,
            rotation: xyz("3d_rotation")?,
            ..Default::default()
        };
        model.placement = serde_json::to_string(&placement)?;
        crate::mechanical::Placement::parse(&model.placement)?;
        Ok(model)
    }
    fn record(&self, kind: &str, tag: &str, id: Id, digest: &mut Sha256) -> Result<Node> {
        let relative = Path::new(kind).join(id.to_string());
        let mut matches = self
            .roots
            .iter()
            .map(|r| r.join(&relative))
            .filter(|p| p.is_dir());
        let dir = matches.next().with_context(|| {
            format!("missing {tag} {id}; select the folder containing its dependency libraries")
        })?;
        ensure!(
            matches.next().is_none(),
            "ambiguous {tag} {id} in multiple libraries"
        );
        read_record(&dir, kind, tag, id, digest)
    }
}

fn read_record(dir: &Path, kind: &str, tag: &str, id: Id, digest: &mut Sha256) -> Result<Node> {
    version(dir, kind)?;
    let path = dir.join(format!("{tag}.lp"));
    let mut data = String::new();
    fs::File::open(&path)
        .with_context(|| format!("missing {}", path.display()))?
        .take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut data)?;
    ensure!(
        data.len() <= 8 * 1024 * 1024,
        "library record exceeds 8 MiB"
    );
    digest.update((data.len() as u64).to_le_bytes());
    digest.update(data.as_bytes());
    let node = Node::parse(&data).with_context(|| format!("reading {}", path.display()))?;
    ensure!(
        node.atom(0)? == format!("librepcb_{tag}") && object_id(&node)? == id,
        "wrong {tag} identity in {}",
        path.display()
    );
    Ok(node)
}

fn version(dir: &Path, kind: &str) -> Result<()> {
    let path = dir.join(format!(".librepcb-{kind}"));
    ensure!(
        fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?
            .trim()
            == "2",
        "unsupported format in {}",
        path.display()
    );
    Ok(())
}

fn object_id(node: &Node) -> Result<Id> {
    Ok(node.atom(1)?.parse()?)
}

fn native_id(kind: &str, owner: Id, source: Id) -> Id {
    let digest = Sha256::digest(format!("eda2/librepcb/{kind}/{owner}/{source}").as_bytes());
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&digest[..16]);
    uuid::Builder::from_custom_bytes(bytes).into_uuid()
}

pub(super) fn mm(text: &str) -> Result<i64> {
    let n = parse_length(text, Unit::Millimeter)?;
    ensure!(
        n.unsigned_abs() <= i32::MAX as u64,
        "library-local dimension exceeds 5.45 m"
    );
    Ok(n)
}
fn point(node: &Node, tag: &str) -> Result<Point> {
    let pair = node.one(tag)?;
    Ok(Point::new(mm(pair.atom(1)?)?, mm(pair.atom(2)?)?))
}

fn select<'a>(node: &'a Node, kind: &'a str, preferred: &str) -> Result<&'a Node> {
    let options: Vec<_> = node.children(kind).collect();
    for name in ["default", preferred] {
        let matches: Vec<_> = options
            .iter()
            .copied()
            .filter(|n| n.value("name").ok() == Some(name))
            .collect();
        if let [selected] = matches.as_slice() {
            return Ok(selected);
        }
        ensure!(matches.is_empty(), "multiple {kind} choices named {name}");
    }
    if let [selected] = options.as_slice() {
        return Ok(selected);
    }
    bail!("no unambiguous supported {kind} choice")
}

fn by_id<'a>(nodes: impl Iterator<Item = &'a Node>) -> Result<HashMap<Id, &'a Node>> {
    let mut result = HashMap::new();
    for n in nodes {
        ensure!(
            result.insert(object_id(n)?, n).is_none(),
            "duplicate source ID"
        );
    }
    Ok(result)
}

fn footprint_pad(n: &Node, fp_id: Id, logical: &Node) -> Result<FootprintPad> {
    ensure!(
        n.value("side")? == "top" && n.value("shape")? == "roundrect",
        "unsupported pad side or outline"
    );
    let drill = if n.children("hole").next().is_some() {
        let hole = n.one("hole")?;
        let vertex = hole
            .one("vertex")
            .context("slotted drills are unsupported")?;
        ensure!(
            point(vertex, "position")? == Point::default(),
            "offset drill is unsupported"
        );
        let diameter = mm(hole.value("diameter")?)?;
        ensure!(diameter > 0, "invalid drill diameter");
        diameter
    } else {
        0
    };
    ensure!(
        n.value("stop_mask")? == "auto"
            && n.value("solder_paste")? == if drill > 0 { "off" } else { "auto" }
            && mm(n.value("clearance")?)? == 0
            && n.value("function")? == "standard",
        "unsupported pad process settings"
    );
    let Point {
        x: mut width,
        y: mut height,
    } = point(n, "size")?;
    match n.value("rotation")?.parse::<f64>()?.rem_euclid(360.) {
        0.0 | 180.0 => {}
        90.0 | 270.0 => std::mem::swap(&mut width, &mut height),
        _ => bail!("unsupported pad rotation"),
    }
    let shape = match n.value("radius")?.parse::<f64>()? {
        0.0 => PadShape::Rectangle,
        0.5 => PadShape::RoundedRectangle,
        1.0 if width == height => PadShape::Circle,
        1.0 => PadShape::Obround,
        _ => bail!("unsupported corner radius"),
    };
    Ok(FootprintPad {
        source_tenting: None,
        mask_side: None,
        frame: Default::default(),
        package_um: None,
        clearance: None,
        paste_expansion: None,
        custom: None,
        zone_connect: None,
        zone_rules: Default::default(),
        thermal_angle: None,
        footprint_only: false,
        corner_radius: None,
        process: None,
        mask_expansion: None,
        id: native_id("pad", fp_id, object_id(n)?),
        number: logical.value("name")?.into(),
        position: point(n, "position")?,
        width,
        height,
        shape,
        drill,
        layer_mask: if drill > 0 { 3 } else { 1 },
    })
}

// LibrePCB attaches the signed arc sweep to the starting vertex. Bound the
// sagitta to 0.005 mm before passing the polyline to the native legend and CAM.
pub(super) fn append_arc(
    vertices: &mut Vec<Point>,
    a: Point,
    b: Point,
    degrees: f64,
) -> Result<()> {
    if degrees == 0.0 {
        return Ok(());
    }
    ensure!(
        degrees.is_finite() && degrees.abs() < 360. && a != b,
        "invalid legend arc"
    );
    let angle = degrees.to_radians();
    let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
    let k = 0.5 / (angle / 2.).tan();
    let cx = (a.x + b.x) as f64 / 2. - dy * k;
    let cy = (a.y + b.y) as f64 / 2. + dx * k;
    append_arc_interior(vertices, a, (cx, cy), angle)
}

// Both footprint formats eventually emit the same native legend polylines.
pub(super) fn append_arc_interior(
    vertices: &mut Vec<Point>,
    start: Point,
    center: (f64, f64),
    angle: f64,
) -> Result<()> {
    let (cx, cy) = center;
    let dx = start.x as f64 - cx;
    let dy = start.y as f64 - cy;
    let r = dx.hypot(dy);
    ensure!(r > 0., "zero-radius legend arc");
    let step = 2. * (1. - mm("0.005")? as f64 / r).clamp(-1., 1.).acos();
    let count = (angle.abs() / step).ceil() as usize;
    ensure!(count <= 8192, "legend arc exceeds resolution limit");
    let initial = dy.atan2(dx);
    for i in 1..count {
        let t = initial + angle * i as f64 / count as f64;
        vertices.push(Point::new(
            (cx + r * t.cos()).round() as i64,
            (cy + r * t.sin()).round() as i64,
        ));
    }
    Ok(())
}

fn read_footprint(
    package: &Node,
    device: &Node,
    footprint: &Node,
    notices: &mut Vec<String>,
) -> Result<(Footprint, HashMap<Id, Vec<String>>)> {
    for tag in ["hole", "zone"] {
        ensure!(
            footprint.children(tag).next().is_none(),
            "unsupported footprint {tag}"
        );
    }
    for tag in ["polygon", "circle", "stroke_text"] {
        for graphic in footprint.children(tag) {
            let layer = graphic.value("layer")?;
            ensure!(
                matches!(
                    layer,
                    "top_legend"
                        | "bot_legend"
                        | "top_documentation"
                        | "bot_documentation"
                        | "top_hidden_grab_areas"
                        | "bot_hidden_grab_areas"
                        | "top_package_outlines"
                        | "bot_package_outlines"
                        | "top_courtyard"
                        | "bot_courtyard"
                        | "top_names"
                        | "top_values"
                        | "bot_names"
                        | "bot_values"
                        | "sym_outlines"
                ),
                "unsupported footprint graphics on {layer}"
            );
        }
    }

    let fp_id = native_id("footprint", object_id(package)?, object_id(footprint)?);
    let mut logical_pads = by_id(package.children("pad"))?;
    let mut mappings = by_id(device.children("pad"))?;

    let mut signal_numbers = HashMap::new();
    let mut pads = Vec::new();
    for n in footprint.children("pad") {
        let pkg_id = n.value("package_pad")?.parse()?;
        let logical = logical_pads
            .remove(&pkg_id)
            .context("missing or repeated package pad")?;
        let mapping = mappings
            .remove(&pkg_id)
            .context("missing device pad mapping")?;
        let signal: Id = mapping
            .value("signal")?
            .parse()
            .context("unconnected device pad")?;
        let pad = footprint_pad(n, fp_id, logical)?;
        signal_numbers
            .entry(signal)
            .or_insert_with(Vec::new)
            .push(pad.number.clone());
        pads.push(pad);
    }
    ensure!(
        logical_pads.is_empty() && mappings.is_empty(),
        "incomplete device pin-to-pad mapping"
    );
    for numbers in signal_numbers.values_mut() {
        numbers.sort();
    }
    pads.sort_by_key(|p| p.id);
    let mut legend = Vec::new();
    for polygon in footprint
        .children("polygon")
        .filter(|p| p.value("layer").ok() == Some("top_legend"))
    {
        if polygon.value("fill")? == "true" {
            notices.push(format!(
                "{}: filled top legend polygon omitted",
                footprint.value("name")?
            ));
            continue;
        }
        let width = mm(polygon.value("width")?)?;
        ensure!(width > 0, "empty legend stroke");
        let mut vertices = Vec::new();
        let mut sweep = 0.0;
        for v in polygon.children("vertex") {
            let end = point(v, "position")?;
            if let Some(&start) = vertices.last() {
                append_arc(&mut vertices, start, end, sweep)?;
            }
            vertices.push(end);
            sweep = v.value("angle")?.parse()?;
        }
        ensure!(vertices.len() >= 2, "degenerate footprint legend");
        legend.push(eda_model::schematic::LegendLine {
            bottom: false,
            id: native_id("legend", fp_id, object_id(polygon)?),
            width,
            vertices,
        });
    }
    for tag in ["circle", "stroke_text"] {
        if footprint
            .children(tag)
            .any(|n| n.value("layer").ok() == Some("top_legend"))
        {
            notices.push(format!(
                "{}: top legend {tag} omitted",
                footprint.value("name")?
            ));
        }
    }
    Ok((
        Footprint {
            details: Default::default(),
            mask_artwork: Vec::new(),
            paste_artwork: Vec::new(),
            keepouts: Vec::new(),
            holes: Vec::new(),
            process_windows: Vec::new(),
            id: fp_id,
            name: format!("{} ({})", package.value("name")?, footprint.value("name")?),
            pads,
            legend,
        },
        signal_numbers,
    ))
}
fn schematic_point(node: &Node) -> Result<Point> {
    let p = point(node, "position")?;
    Ok(Point::new(p.x, -p.y))
}

pub(super) fn validate_symbol_fill(vertices: &mut Vec<Point>) -> Result<()> {
    if vertices.first() == vertices.last() {
        vertices.pop();
    }
    vertices.dedup();
    ensure!(vertices.len() >= 3, "degenerate filled symbol outline");
    if eda_model::schematic::has_reflex_vertex(vertices) {
        super::concave_fill_indices(vertices)?;
        return Ok(());
    }
    let mut turn = 0.;
    for i in 0..vertices.len() {
        let [a, b, c] = [i, i + 1, i + 2].map(|j| vertices[j % vertices.len()]);
        let cross = i128::from(b.x - a.x) * i128::from(c.y - b.y)
            - i128::from(b.y - a.y) * i128::from(c.x - b.x);
        let dot = i128::from(b.x - a.x) * i128::from(c.x - b.x)
            + i128::from(b.y - a.y) * i128::from(c.y - b.y);
        ensure!(cross != 0 || dot > 0, "backtracking filled symbol outline");
        turn += (cross as f64).atan2(dot as f64);
    }
    ensure!(
        (turn.abs() - std::f64::consts::TAU).abs() < 1e-6,
        "self-intersecting filled symbol outline"
    );
    Ok(())
}

fn symbol_artwork(symbol: &Node, device: Id) -> Result<Vec<eda_model::schematic::SymbolStroke>> {
    use eda_model::schematic::SymbolStroke;
    let mut strokes = Vec::new();
    // Generated connectors can repeat a decorative UUID for each pin.
    let mut occurrences = HashMap::<(&str, Id), usize>::new();
    let mut artwork_id = |kind: &'static str, source: Id| {
        let count = occurrences.entry((kind, source)).or_default();
        let id = if *count == 0 {
            native_id(kind, device, source)
        } else {
            native_id(&format!("{kind}/{count}"), device, source)
        };
        *count += 1;
        id
    };
    for circle in symbol.children("circle") {
        if circle.value("layer")? != "sym_outlines" {
            continue;
        }
        let center = schematic_point(circle)?;
        let diameter = mm(circle.value("diameter")?)?;
        ensure!(diameter >= 2, "invalid symbol circle");
        let r = diameter / 2;
        let left = Point::new(center.x - r, center.y);
        let right = Point::new(left.x + diameter, center.y);
        let top = Point::new(center.x, center.y - r);
        let bottom = Point::new(center.x, top.y + diameter);
        let mut vertices = Vec::new();
        for (a, b) in [(left, top), (top, right), (right, bottom), (bottom, left)] {
            vertices.push(a);
            append_arc(&mut vertices, a, b, 90.)?;
        }
        let filled: bool = circle.value("fill")?.parse()?;
        if !filled {
            vertices.push(left);
        }
        strokes.push(SymbolStroke {
            ink: Default::default(),
            id: artwork_id("circle", object_id(circle)?),
            width: mm(circle.value("width")?)?,
            vertices,
            filled,
        });
    }
    for polygon in symbol.children("polygon") {
        if polygon.value("layer")? != "sym_outlines" {
            continue;
        }
        let mut vertices = Vec::new();
        let mut previous = None;
        for vertex in polygon.children("vertex") {
            let at = schematic_point(vertex)?;
            if let Some((start, angle)) = previous {
                append_arc(&mut vertices, start, at, angle)?;
            }
            vertices.push(at);
            // Native schematic Y points down, reversing the signed sweep.
            previous = Some((at, -vertex.value("angle")?.parse::<f64>()?));
        }
        ensure!(vertices.len() >= 2, "empty symbol outline");
        let filled: bool = polygon.value("fill")?.parse()?;
        if filled {
            validate_symbol_fill(&mut vertices)?;
        }
        strokes.push(SymbolStroke {
            ink: eda_model::schematic::SymbolInk {
                source_hollow: !filled
                    && vertices.len() >= 4
                    && vertices.first() == vertices.last(),
                ..Default::default()
            },
            id: artwork_id("outline", object_id(polygon)?),
            width: mm(polygon.value("width")?)?,
            vertices,
            filled,
        });
    }
    for pin in symbol.children("pin") {
        let length = mm(pin.value("length")?)?;
        let root = schematic_point(pin)?;
        let (dx, dy) = match pin.value("rotation")?.parse::<f64>()?.rem_euclid(360.) {
            0. => (length, 0),
            90. => (0, -length),
            180. => (-length, 0),
            270. => (0, length),
            _ => bail!("unsupported pin rotation"),
        };
        strokes.push(SymbolStroke {
            ink: Default::default(),
            id: native_id("lead", device, object_id(pin)?),
            vertices: vec![root, Point::new(root.x + dx, root.y + dy)],
            width: mm("0.15")?,
            filled: false,
        });
    }
    Ok(strokes)
}

impl LibrarySource for LibrePcb {
    fn search(&self, query: &str) -> Result<Vec<LibraryEntry>> {
        self.search_page(query, 0)
    }
    fn search_page(&self, query: &str, offset: usize) -> Result<Vec<LibraryEntry>> {
        let query = query.to_lowercase();
        let mut entries = Vec::new();
        for root in &self.roots {
            let devices = root.join("dev");
            if !devices.try_exists()? {
                continue;
            }
            for entry in fs::read_dir(devices)? {
                let entry = entry?;
                let Ok(id) = entry.file_name().to_string_lossy().parse::<Id>() else {
                    continue;
                };
                let node = read_record(&entry.path(), "dev", "device", id, &mut Sha256::new())?;
                let name = node.value("name")?;
                if name.to_lowercase().contains(&query)
                    || id.to_string() == query
                    || node
                        .children("part")
                        .any(|p| p.atom(1).is_ok_and(|v| v.to_lowercase().contains(&query)))
                {
                    entries.push(LibraryEntry {
                        key: id.to_string(),
                        name: name.into(),
                    });
                }
            }
        }
        entries.sort_by(|a, b| (&a.name, &a.key).cmp(&(&b.name, &b.key)));
        Ok(entries
            .into_iter()
            .skip(offset)
            .take(super::SEARCH_LIMIT)
            .collect())
    }

    fn resolve(&self, key: &str) -> Result<LibraryPart> {
        let id: Id = key.parse().context("expected LibrePCB device UUID")?;
        let mut digest = Sha256::new();
        let device = self.record("dev", "device", id, &mut digest)?;
        let component = self.record(
            "cmp",
            "component",
            device.value("component")?.parse()?,
            &mut digest,
        )?;
        let variant = select(&component, "variant", "European")?;
        let gate = variant
            .one("gate")
            .context("requires a single-gate component")?;
        ensure!(
            point(gate, "position")? == Point::default()
                && gate.value("rotation")?.parse::<f64>()? == 0.,
            "unsupported transformed gate"
        );
        let symbol = self.record("sym", "symbol", gate.value("symbol")?.parse()?, &mut digest)?;
        let package = self.record(
            "pkg",
            "package",
            device.value("package")?.parse()?,
            &mut digest,
        )?;
        let mut models = package.children("footprint");
        let first = models.next().context("package has no footprint")?;
        let mut notices = Vec::new();
        let (mut footprint, mut signal_numbers) =
            read_footprint(&package, &device, first, &mut notices)?;
        let mut attach =
            |fp: &mut Footprint, node: &Node, notices: &mut Vec<String>| -> Result<()> {
                if node.children("3d_model").next().is_some() {
                    match self.step(object_id(&package)?, node) {
                        Ok(m) => {
                            digest.update(m.contents.as_bytes());
                            notices.push(format!("{} · STEP {}", fp.name, m.name));
                            fp.details.step = Some(m);
                        }
                        Err(e) => notices.push(format!("{} · {e}", fp.name)),
                    }
                }
                Ok(())
            };
        attach(&mut footprint, first, &mut notices)?;
        let mut alternates = Vec::new();
        for model in models {
            match read_footprint(&package, &device, model, &mut notices) {
                Ok((mut fp, map)) if map == signal_numbers => {
                    attach(&mut fp, model, &mut notices)?;
                    alternates.push(fp)
                }
                Ok(_) => bail!("inconsistent alternative pad mapping"),
                Err(e) => notices.push(format!("Unavailable {}: {e:#}", model.value("name")?)),
            }
        }
        let fp_id = footprint.id;
        let symbol_id = native_id("device", id, id);
        let mut signals = by_id(component.children("signal"))?;
        let mut gate_pins = by_id(gate.children("pin"))?;
        let mut pins = Vec::new();
        for n in symbol.children("pin") {
            let pin_id = object_id(n)?;
            let mapping = gate_pins
                .remove(&pin_id)
                .context("missing or repeated gate pin")?;
            let signal_id = mapping.value("signal")?.parse()?;
            let signal = signals
                .remove(&signal_id)
                .context("missing or repeated component signal")?;
            ensure!(
                signal.value("forced_net")?.is_empty(),
                "forced-net signal is unsupported"
            );
            let electrical_type = match signal.value("role")? {
                "passive" => ElectricalType::Passive,
                "input" => ElectricalType::Input,
                "output" => ElectricalType::Output,
                role => bail!("unsupported electrical role {role}"),
            };
            let numbers = signal_numbers
                .remove(&signal_id)
                .context("signal has no device pad")?;
            let position = schematic_point(n)?;
            let mut numbers = numbers.into_iter();
            let number = numbers.next().context("empty signal pad mapping")?;
            pins.push(Pin {
                lead: None,
                additional_pad_numbers: numbers.collect(),
                shared: false,
                hidden_net: None,
                inversion: None,
                hidden: false,
                id: native_id("pin", id, pin_id),
                name: signal.value("name")?.into(),
                number,
                position,
                electrical_type,
                required: signal.value("required")?.parse()?,
            });
        }
        ensure!(
            signals.is_empty() && gate_pins.is_empty() && signal_numbers.is_empty(),
            "incomplete device pin-to-pad mapping"
        );
        pins.sort_by_key(|pin| pin.id);
        notices.sort();
        notices.dedup();
        notices.push(format!(
            "Symbol: {}. Source text, bottom legend and assembly data omitted.",
            variant.value("name")?
        ));
        let part = LibraryPart {
            other_units: vec![],
            symbol: Symbol {
                display: Default::default(),
                view: None,
                unit: None,
                pin_name_offset: None,
                annotations: vec![],
                artwork: symbol_artwork(&symbol, id)?,
                id: symbol_id,
                name: device.value("name")?.into(),
                pins,
                import: Some(ImportOrigin {
                    parameters: Default::default(),
                    references: Default::default(),
                    datasheet_pdf: vec![],
                    bodies: vec![],
                    spice_models: vec![],
                    source_notice: None,
                    step_model: None,
                    provider: "librepcb".into(),
                    device_key: id.to_string(),
                    revision: format!("{:x}", digest.finalize()),
                    alternate_footprint_ids: alternates.iter().map(|f| f.id).collect(),
                    footprint_id: fp_id,
                    prefix: component.value("prefix")?.into(),
                }),
            },
            footprint,
            alternates,
            notices,
        };
        part.validate()?;
        Ok(part)
    }
}
