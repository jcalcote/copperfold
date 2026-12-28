//! Convert the source drawings, never using PCB net assignments to infer wiring.
use super::*;
use crate::{Command, Coordinate, commands::apply, connectivity, fixture, hierarchy};
use eda_model::{
    Junction, NetLabel, Point, ProjectState, Unit, Wire,
    schematic::{PortDirection, SheetTerminal},
    units::parse_length,
};

#[derive(Clone, Default, Serialize)]
pub struct Conversion {
    #[serde(skip)]
    pub(crate) dependencies: batch::Dependencies,
    #[serde(skip)]
    pub(crate) snapshot: legacy::Snapshot,
    #[serde(skip)]
    pub(crate) packages: legacy::Snapshot,
    #[serde(skip)]
    pub(crate) board_path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pcb_effects: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schematic: Option<SchematicReview>,
    #[serde(skip_serializing_if = "LayerMapping::empty")]
    pub layers: LayerMapping,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library_summary: Option<String>,
    pub input: Input,
    pub generated: Vec<String>,
    pub comparison_available: bool,
    pub inputs: BTreeMap<PathBuf, String>,
    pub notice_sources: BTreeMap<String, BTreeSet<PathBuf>>,
    pub copper_mapping: Vec<String>,
    pub drc_count: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub validation: Vec<eda_model::Finding>,
    #[serde(skip)]
    pub validation_rows: BTreeMap<String, usize>,
    pub microvias: usize,
    pub board_summary: Option<String>,
    pub disagreements: String,
    pub membership: Membership,
    pub geometry: Vec<String>,
    #[serde(skip)]
    pub(crate) physical: Option<std::sync::Arc<layout::evidence::SourceGeometry>>,
    #[serde(skip)]
    pub(crate) fill_notes: BTreeSet<String>,
    pub matching_groups: usize,
    pub schematic_groups: usize,
    pub pcb_groups: usize,
    pub documents: usize,
    pub occurrences: usize,
    pub components: usize,
    pub board_components: usize,
    pub nets: Vec<Vec<(String, String)>>,
    #[serde(skip)]
    pub(crate) explicit_nc: BTreeSet<(String, String)>,
    #[serde(skip)]
    pub(crate) singletons: BTreeMap<(String, String), String>,
    pub notices: BTreeSet<String>,
}

impl Conversion {
    pub fn verify_sources(&self) -> Result<()> {
        self.dependencies.check()?;
        self.packages.check()?;
        self.snapshot.check()
    }
}
fn valid_pin_number(number: &str) -> bool {
    !number.is_empty() && number.trim() == number && !number.contains(char::is_control)
}

// KiCad also embeds global power symbols under project-specific library
// names. An ordinary part named GND is insufficient evidence of a power port.
enum PowerSource<'a> {
    Stock(&'a str),
    Embedded(&'a Node, Point),
}
fn power_source<'a>(
    part: &'a PlacedSymbol,
    doc: &'a Node,
    placed: &Node,
    notices: &mut BTreeSet<String>,
) -> Result<Option<PowerSource<'a>>> {
    let stock = part.lib_id.strip_prefix("power:");
    if !part.reference.starts_with('#') {
        return Ok(None);
    }
    ensure!(
        part.footprint.is_empty(),
        "{} {}: a reserved power symbol carries a footprint. Remove the assignment or give the component an ordinary designator and rescan.",
        part.sheet_file.display(),
        part.reference
    );
    ensure!(
        !placed
            .children("pin")
            .any(|p| p.children("alternate").next().is_some()),
        "{} · power ports cannot select an alternate function. Use a component and rescan.",
        part.reference
    );
    let mut declared = placed.children("pin");
    let placed_pin = declared.next().map(|pin| pin.atom(1)).transpose()?;
    ensure!(
        placed_pin.is_none_or(valid_pin_number),
        "Invalid placed power pin number"
    );
    ensure!(
        declared.next().is_none(),
        "Power symbol {} declares multiple pins",
        part.lib_id
    );
    let mut definitions = doc
        .children("lib_symbols")
        .flat_map(|l| l.children("symbol"))
        .filter(|n| n.atom(1).ok() == Some(part.embedded_symbol.as_str()));
    let Some(def) = definitions.next() else {
        ensure!(
            part.embedded_symbol == part.lib_id,
            "Missing embedded symbol {}",
            part.embedded_symbol
        );
        ensure!(
            part.style == 1,
            "No embedded power body style {} for {}",
            part.style,
            part.lib_id
        );
        if stock.is_some() {
            notices.insert(format!(
                "{} has no embedded power definition. Using a stock glyph and origin contact.",
                part.lib_id
            ));
        }
        return Ok(stock.map(PowerSource::Stock));
    };
    ensure!(
        definitions.next().is_none(),
        "Ambiguous embedded symbol {}",
        part.embedded_symbol
    );
    let legacy = def.children("power").next().is_none();
    if legacy && !part.reference.starts_with("#PWR") {
        return Ok(None);
    }
    if !legacy {
        power_scope(def)?;
    }
    let mut pins = vec![];
    let mut active_unit = part.unit == 1;
    let mut active_style = part.style == 1;
    for body in def.children("symbol") {
        let (unit, style) = kicad::unit_style(body)?;
        if (unit == 0 || u32::from(unit) == part.unit) && (style == 0 || style == part.style) {
            active_unit |= unit != 0;
            active_style |= style != 0;
            pins.extend(body.children("pin"));
        }
    }
    ensure!(
        active_unit && active_style && def.children("pin").next().is_none() && pins.len() == 1,
        "Expected one active power contact for {}",
        part.lib_id
    );
    let pin = pins[0];
    ensure!(
        matches!(pin.atom(1)?, "power_in" | "power_out"),
        "Invalid power pin type"
    );
    ensure!(pin.one("at")?.items().len() == 4, "Invalid power contact");
    if pin.children("length").next().is_some() {
        ensure!(
            pin.scalar("length")?.parse::<f64>()? >= 0.,
            "Invalid power pin length"
        );
    }
    ensure!(
        pin.children("alternate").next().is_none(),
        "{} · power ports cannot retain alternate functions. Use a component and rescan.",
        part.reference
    );
    if placed_pin.is_some() || pin.children("number").next().is_some() {
        let field = pin.one("number")?;
        let number = field.atom(1)?;
        ensure!(
            valid_pin_number(number)
                && field
                    .items()
                    .iter()
                    .skip(2)
                    .all(|n| n.atom(0).ok() == Some("effects")),
            "Invalid embedded power pin number"
        );
        ensure!(
            placed_pin.is_none_or(|v| v == number),
            "Power pin disagrees with embedded definition"
        );
    }
    let name = part.lib_id.rsplit(':').next().unwrap_or_default();
    if legacy {
        // Some migrated libraries predate the explicit power marker. An
        // invisible power input on a real component is NOT a power port.
        let number = part.reference.strip_prefix("#PWR").unwrap_or_default();
        let value = names::schematic_name(&part.value);
        ensure!(
            part.unit == 1
                && part.style == 1
                && source_nm(pin)? == Point::default()
                && def
                    .children("symbol")
                    .flat_map(|s| s.children("pin"))
                    .count()
                    == 1
                && !number.is_empty()
                && number.bytes().all(|b| b.is_ascii_digit())
                && property(placed, "Reference")? == part.reference
                && property(placed, "Footprint")?.is_empty()
                && property(def, "Reference")? == "#PWR"
                && property(def, "Footprint")?.is_empty()
                && names::schematic_name(property(def, "Value")?) == value
                && names::schematic_name(name) == value
                && pin.atom(1)? == "power_in"
                && pin.scalar("hide")? == "yes"
                && pin.scalar("length")?.parse::<f64>()? == 0.
                && names::schematic_name(pin.value("name")?) == value
                && placed_pin.is_some()
                && !placed.one("pin")?.scalar("uuid")?.parse::<Id>()?.is_nil(),
            "Ambiguous legacy power symbol {}. Check its hidden pin, name, footprint and library definition before importing.",
            part.reference
        );
        notices.insert(format!("Legacy hidden supply {} converted to a global power port from its single hidden origin pin. Review the supply and glyph.",part.reference));
    }
    Ok(Some(PowerSource::Embedded(def, source_nm(pin)?)))
}

fn power_scope(def: &Node) -> Result<bool> {
    let p = def.one("power")?;
    match p.items().len() {
        1 => Ok(true),
        2 if p.atom(1)? == "global" => Ok(true),
        2 if p.atom(1)? == "local" => Ok(false),
        _ => bail!("Invalid power scope for {}", def.atom(1)?),
    }
}
fn power_style(stock: &str, notices: &mut BTreeSet<String>) -> eda_model::schematic::PowerStyle {
    use eda_model::schematic::PowerStyle::*;
    let upper = stock.to_ascii_uppercase();
    match upper.as_str() {
        "PWR_FLAG" => Flag,
        "CHASSIS" => Chassis,
        "EARTH" | "EARTH_CLEAN" | "EARTH_PROTECTIVE" | "PE" => Earth,
        "GNDA" | "AGND" | "GNDS" | "GNDREF" => AnalogGround,
        "GND" | "GNDD" | "GNDPWR" | "GNDSHIELD" | "VSS" => Ground,
        "VEE" => Negative,
        "VCC" | "VDD" | "VBUS" | "VAA" | "VBAT" => Positive,
        s if s.starts_with(['+', '-'])
            && s.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
            && s[1..]
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, 'V' | '.')) =>
        {
            if s.starts_with('-') {
                Negative
            } else {
                Positive
            }
        }
        _ => {
            notices.insert(format!("Unknown power glyph {stock} shown as Positive Rail. Review orientation and appearance."));
            Positive
        }
    }
}
fn xy(node: &Node) -> Result<Point> {
    let mm = |i| parse_length(node.atom(i)?, Unit::Millimeter).map_err(|e| anyhow::anyhow!("{e}"));
    Ok(Point::new(mm(1)?, mm(2)?))
}
fn at(node: &Node) -> Result<Point> {
    xy(node.one("at")?)
}
fn direction(name: &str) -> Result<PortDirection> {
    Ok(match name {
        "input" => PortDirection::Input,
        "output" => PortDirection::Output,
        "bidirectional" => PortDirection::Bidirectional,
        "passive" | "tri_state" | "unspecified" => PortDirection::Unspecified,
        _ => bail!("Unsupported port direction {name}"),
    })
}
fn terminal(node: &Node, kind: &str, notices: &mut BTreeSet<String>) -> Result<SheetTerminal> {
    Ok(SheetTerminal {
        off_sheet: false,
        hidden_reference: false,
        length: None,
        facing: Default::default(),
        id: Id::new_v4(),
        name: names::signal(node.atom(1)?, notices)?,
        position: at(node)?,
        io: direction(kind)?,
    })
}

fn paper_size(paper: &Node) -> Result<Option<(i64, i64)>> {
    let name = match paper.atom(1)? {
        // KiCad writes custom dimensions in final orientation.
        "User" => {
            ensure!(
                paper.items().len() == 4,
                "Expected custom paper width and height"
            );
            let mm = |i| {
                parse_length(paper.atom(i)?, Unit::Millimeter).map_err(|e| anyhow::anyhow!("{e}"))
            };
            return Ok(Some((mm(2)?, mm(3)?)));
        }
        "A" | "USLetter" => "Letter",
        "B" | "USLedger" => "Tabloid",
        "USLegal" => "Legal",
        "C" => "ANSI C",
        "D" => "ANSI D",
        "E" => "ANSI E",
        name => name,
    };
    ensure!(
        paper.items().len() == 2 || (paper.items().len() == 3 && paper.atom(2)? == "portrait"),
        "Invalid paper orientation for {name}"
    );
    let Some(&(_, w, h)) = eda_model::schematic::STANDARD_PAPER
        .iter()
        .find(|p| p.0 == name)
    else {
        return Ok(None);
    };
    Ok(Some(if paper.items().len() == 3 {
        (h, w)
    } else {
        (w, h)
    }))
}

fn rgb(source: &Node, notices: &mut BTreeSet<String>) -> Result<Option<[u8; 3]>> {
    if source.children("color").next().is_none() {
        return Ok(None);
    }
    let c = source.one("color")?;
    ensure!(c.items().len() == 5, "Expected RGB and opacity");
    let alpha = c.atom(4)?.parse::<f64>()?;
    ensure!((0.0..=1.0).contains(&alpha), "Invalid schematic opacity");
    let rgb = [
        c.atom(1)?.parse()?,
        c.atom(2)?.parse()?,
        c.atom(3)?.parse()?,
    ];
    if alpha == 0. && rgb == [0; 3] {
        return Ok(None);
    }
    if alpha != 1. {
        notices
            .insert("Replaced transparent or translucent schematic color with opaque RGB".into());
    }
    Ok(Some(rgb))
}

fn text_color(node: &Node, notices: &mut BTreeSet<String>) -> Result<Option<[u8; 3]>> {
    let mut color = None;
    for source in std::iter::once(node)
        .chain(node.children("effects"))
        .chain(node.children("effects").flat_map(|e| e.children("font")))
    {
        if let Some(value) = rgb(source, notices)? {
            ensure!(
                color.is_none() || color == Some(value),
                "Conflicting text colors"
            );
            color = Some(value);
        }
    }
    Ok(color)
}

fn line_style(
    w: &Node,
    default: u32,
    notices: &mut BTreeSet<String>,
) -> Result<(u32, Option<[u8; 3]>)> {
    if w.children("stroke").next().is_none() {
        return Ok((default, None));
    };
    let stroke = w.one("stroke")?;
    let kind = if default == 0 { "wire" } else { "bus" };
    let mut width = default;
    if let Ok(value) = stroke.value("width") {
        let um = value.parse::<f64>()? * 1000.;
        if (10.0..=5000.).contains(&um) && (um - um.round()).abs() < 1e-7 {
            width = um.round() as u32;
        } else if um != 0. {
            notices.insert(format!(
                "Unsupported {kind} width {value} mm replaced by the native default"
            ));
        }
    }
    if let Ok(pattern) = stroke.value("type")
        && !matches!(pattern, "solid" | "default")
    {
        notices.insert(format!("Replaced {kind} stroke {pattern} with solid"));
    }
    Ok((width, rgb(stroke, notices)?))
}
fn net_labels(doc: &Node) -> impl Iterator<Item = &Node> {
    doc.items()
        .iter()
        .filter(|n| matches!(n.atom(0), Ok("label" | "global_label")))
}

// KiCad plots upright horizontal or bottom-to-top vertical glyphs. Handedness
// comes from justification, even for angles 180 and 270 (CLI SVG, M8C).
fn label_style(
    label: &Node,
    global: bool,
    notices: &mut BTreeSet<String>,
) -> Result<eda_model::schematic::LabelStyle> {
    let location = label.one("at")?;
    ensure!(
        matches!(location.items().len(), 3 | 4),
        "Invalid label location"
    );
    let angle = if location.items().len() == 4 {
        location.atom(3)?.parse::<f64>()?.rem_euclid(360.)
    } else {
        0.
    };
    ensure!(angle % 90. == 0., "Invalid label rotation");
    let mut anchor = if global { [0, 1] } else { [0, 2] };
    let mut height = 1270;
    if label.children("effects").next().is_some() {
        let effects = label.one("effects")?;
        anchor = [1, 1];
        if effects.children("justify").next().is_some() {
            let j = effects.one("justify")?;
            for i in 1..j.items().len() {
                let (axis, value) = match j.atom(i)? {
                    "left" => (0, 0),
                    "right" => (0, 2),
                    "top" => (1, 0),
                    "bottom" => (1, 2),
                    _ => bail!("Unsupported net label justification"),
                };
                ensure!(anchor[axis] == 1, "Conflicting net label justification");
                anchor[axis] = value;
            }
        }
        if effects.children("font").next().is_some() {
            let font = effects.one("font")?;
            if font.children("size").next().is_some() {
                let size = font.one("size")?;
                let h = size.atom(1)?.parse::<f64>()?;
                let w = size.atom(2)?.parse::<f64>()?;
                ensure!(
                    size.items().len() == 3 && (0.5..=10.).contains(&h) && w.is_finite() && w > 0.,
                    "Invalid or unsupported label font size"
                );
                if h != w {
                    notices.insert(
                        "Net label text uses proportional width at the source height.".into(),
                    );
                }
                height = (h * 1000.).round() as u16;
            }
        }
    }
    Ok(eda_model::schematic::LabelStyle {
        rotation: if angle % 180. == 0. { 0 } else { 270 },
        preference: Some(anchor),
        height_um: Some(height),
        ..Default::default()
    })
}

mod annotations;
mod art;
mod directives;
fn drawing(
    defaults: art::Defaults,
    state: &mut ProjectState,
    id: Id,
    doc: &Node,
    notices: &mut BTreeSet<String>,
) -> Result<()> {
    let s = &mut state.schematic;
    let page = s
        .sheets
        .iter_mut()
        .find(|p| p.id == id)
        .context("missing native sheet")?;
    directives::read(page, doc, defaults, notices)?;
    page.auto_net_names = true;
    page.port_label_links = true;
    page.graphics = art::read(doc, defaults, notices)?;
    page.notes = annotations::read(doc, defaults, notices)?;
    if doc.children("title_block").next().is_some() {
        let block = doc.one("title_block")?;
        for (key, field) in [
            ("title", &mut page.page.title),
            ("rev", &mut page.page.revision),
        ] {
            if let Ok(value) = block.scalar(key)
                && !value.trim().is_empty()
            {
                if value.contains("${") || value.trim_start().starts_with('=') {
                    notices.insert(format!(
                        "{} · Page {key} uses the native default. Check source expression {value:?}.",
                        page.name
                    ));
                } else {
                    *field = value.into();
                }
            }
        }
    }
    if doc.children("paper").next().is_some() {
        let paper = doc.one("paper")?;
        if let Some((width, height)) =
            paper_size(paper).with_context(|| format!("Invalid paper on {}", page.name))?
        {
            ensure!(
                page.page.fits(width, height),
                "Paper on {} must accommodate the sheet margins",
                page.name
            );
            (page.width, page.height) = (width, height);
        } else {
            notices.insert(format!(
                "{}: unknown paper '{}', using A4 landscape",
                page.name,
                paper.atom(1)?
            ));
            let (_, w, h) = eda_model::schematic::A4_PAPER;
            (page.width, page.height) = (w, h);
        }
    }
    for node in doc.children("hierarchical_label") {
        use eda_model::schematic::PortFacing;
        let mut port = terminal(node, node.value("shape")?, notices)?;
        // KiCad describes the text extending from the anchor, CCW.
        // Native facing describes the opposite vector (the tip), clockwise.
        let at = node.one("at")?;
        if at.items().len() > 3 {
            let angle = at.atom(3)?.parse::<f64>()?.rem_euclid(360.);
            if angle % 90. == 0. {
                port.facing = PortFacing::Left.rotated(360 - angle as u16);
            } else {
                notices.insert(format!(
                    "{}: port {} uses Auto facing for unsupported angle {angle}",
                    page.name, port.name
                ));
            }
        }
        directives::set(page, node, Some(port.id), notices)?;
        page.ports.push(port);
    }
    for w in doc.children("wire") {
        let vertices = w
            .one("pts")?
            .children("xy")
            .map(xy)
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            connectivity::valid_wire(&vertices),
            "Unsupported wire geometry {vertices:?}"
        );
        let (width, color) = line_style(w, 0, notices)?;
        s.wires.push(Wire {
            width_um: (width != 0).then_some(width as u16),
            color,
            id: Id::new_v4(),
            sheet_id: id,
            vertices,
        });
    }
    use eda_model::schematic::Bus;
    for w in doc.children("bus") {
        let vertices = w
            .one("pts")?
            .children("xy")
            .map(xy)
            .collect::<Result<Vec<_>>>()?;
        let (width_um, color) = line_style(w, 400, notices)?;
        let line = Bus {
            id: Id::new_v4(),
            sheet_id: id,
            vertices,
            width_um,
            color,
            entry: false,
        };
        ensure!(line.valid(), "Invalid bus geometry");
        page.buses.push(line);
    }
    for j in doc.children("junction") {
        let p = at(j)?;
        let mut on_bus = false;
        for line in &mut page.buses {
            if let Some(i) = line
                .vertices
                .windows(2)
                .position(|v| connectivity::on_segment(p, v[0], v[1]))
            {
                on_bus = true;
                if !line.vertices.contains(&p) {
                    line.vertices.insert(i + 1, p);
                }
            }
        }
        if on_bus {
            continue;
        }
        s.junctions.push(Junction {
            id: Id::new_v4(),
            sheet_id: id,
            position: at(j)?,
        });
    }
    for w in doc.children("bus_entry") {
        let a = at(w)?;
        // Sum KiCad coordinates before rounding to the native lattice.
        let end = |i| -> Result<i64> {
            let value =
                w.one("at")?.atom(i)?.parse::<f64>()? + w.one("size")?.atom(i)?.parse::<f64>()?;
            parse_length(&format!("{value:.6}"), Unit::Millimeter)
                .map_err(|e| anyhow::anyhow!("{e}"))
        };
        let b = Point::new(end(1)?, end(2)?);
        let mut vertices = vec![a, b];
        if !page
            .buses
            .iter()
            .any(|line| !line.entry && crate::bus::hit(line, a))
        {
            vertices.reverse()
        }
        let (width_um, color) = line_style(w, 200, notices)?;
        let line = Bus {
            id: Id::new_v4(),
            sheet_id: id,
            vertices,
            width_um,
            color,
            entry: true,
        };
        ensure!(line.valid(), "Invalid bus entry geometry");
        page.buses.push(line);
    }
    for label in net_labels(doc) {
        let global = label.atom(0)? == "global_label";
        let owner = Id::new_v4();
        directives::set(page, label, Some(owner), notices)?;
        s.labels.push(NetLabel {
            style: label_style(label, global, notices)?,
            color: text_color(label, notices)?,
            id: owner,
            sheet_id: id,
            position: at(label)?,
            name: names::signal(label.atom(1)?, notices)?,
            power: None,
            global,
        });
    }
    Ok(())
}

pub(super) fn symbol_transform(instance: &Node) -> Result<(i32, Option<&str>)> {
    let location = instance.one("at")?;
    ensure!(
        matches!(location.items().len(), 3 | 4),
        "invalid symbol location"
    );
    at(instance)?;
    source_nm(instance)?;
    let angle = if location.items().len() == 4 {
        location.atom(3)?.parse::<i32>()?.rem_euclid(360)
    } else {
        0
    };
    ensure!(angle % 90 == 0, "invalid symbol rotation");
    let mirror = if instance.children("mirror").next().is_some() {
        let axis = instance.scalar("mirror")?;
        ensure!(matches!(axis, "x" | "y"), "invalid mirror axis");
        Some(axis)
    } else {
        None
    };
    Ok((angle, mirror))
}

// The sum of two rounded native positions can differ from the rounded
// absolute position by one grid unit. Match source coordinates before
// rounding, never the nearest native pin or the PCB's net assignment.
fn source_nm(node: &Node) -> Result<Point> {
    let at = if node.atom(0)? == "xy" {
        node
    } else {
        node.one("at")?
    };
    let nm = |i| -> Result<i64> {
        let v = at.atom(i)?.parse::<f64>()? * 1e6;
        ensure!(v.is_finite() && v.abs() < 1e12, "Invalid KiCad coordinate");
        Ok(v.round() as i64)
    };
    Ok(Point::new(nm(1)?, nm(2)?))
}
#[derive(Default)]
struct PinAnchors(std::collections::HashMap<Point, Option<Point>>);
impl PinAnchors {
    fn record(
        &mut self,
        doc: &Node,
        part: &PlacedSymbol,
        node: &Node,
        c: &eda_model::schematic::Component,
        symbol: &eda_model::Symbol,
    ) -> Result<()> {
        let Some(def) = doc
            .children("lib_symbols")
            .flat_map(|l| l.children("symbol"))
            .find(|n| n.atom(1).ok() == Some(part.embedded_symbol.as_str()))
        else {
            return Ok(());
        };
        let origin = source_nm(node)?;
        let mut occurrences = std::collections::HashMap::new();
        for pin in def
            .children("symbol")
            .filter(|block| {
                kicad::unit_style(block).is_ok_and(|(u, m)| {
                    (u == 0 || u32::from(u) == part.unit) && (m == 0 || m == part.style)
                })
            })
            .flat_map(|s| s.children("pin"))
        {
            let num = pin.value("number")?;
            let count = occurrences.entry(num).or_insert(0);
            *count += 1;
            let Some(native) = symbol
                .pins
                .iter()
                .filter(|p| p.number == num)
                .nth(*count - 1)
            else {
                continue;
            };
            let local = source_nm(pin)?;
            let d = crate::geometry::rotate(Point::new(local.x, -local.y), c.rotation, c.mirrored);
            let key = Point::new(origin.x + d.x, origin.y + d.y);
            let position = connectivity::pin_position(c, native.position);
            let entry = self.0.entry(key).or_insert(Some(position));
            if *entry != Some(position) {
                *entry = None
            }
        }
        Ok(())
    }
    fn marker(&self, node: &Node) -> Result<Point> {
        let pt = if node.atom(0)? == "xy" {
            xy(node)?
        } else {
            at(node)?
        };
        Ok(self.matched(source_nm(node)?, pt))
    }
    fn resolve(&self, key: Point) -> Point {
        // One native tick is exactly 127/50 nm. Round once after transforming.
        let native = |n: i64| (n * 50 + n.signum() * 63) / 127;
        self.matched(key, Point::new(native(key.x), native(key.y)))
    }
    fn matched(&self, key: Point, pt: Point) -> Point {
        self.0
            .get(&key)
            .copied()
            .flatten()
            .filter(|q| q.x.abs_diff(pt.x) <= 1 && q.y.abs_diff(pt.y) <= 1)
            .unwrap_or(pt)
    }
}

fn document_name(sheet: &SheetInstance) -> Result<String> {
    let stem = sheet
        .file
        .file_stem()
        .and_then(|n| n.to_str())
        .context("Invalid sheet filename")?;
    ensure!(
        !stem.contains(['/', char::from(92), ':']),
        "Invalid sheet name"
    );
    Ok(format!("{stem}.cfsch"))
}

pub(super) fn flag(node: &Node, key: &str, default: bool) -> Result<bool> {
    if node.children(key).next().is_none() {
        return Ok(default);
    }
    match node.scalar(key)? {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => bail!("Invalid {key}"),
    }
}

fn placed_unit<'a>(
    node: &Node,
    part: &PlacedSymbol,
    symbols: impl Iterator<Item = &'a eda_model::Symbol> + Clone,
) -> Result<Id> {
    let symbol = symbols
        .clone()
        .find(|s| {
            s.unit.map_or(part.unit == 1 && part.style == 1, |u| {
                u32::from(u.number) == part.unit && u.style == part.style
            })
        })
        .with_context(||format!("Unknown placed unit {} or empty body style {} for {}. Correct the selection and rescan.",part.unit,part.style,part.reference))?;
    // Lists can include all package pins, only this unit or just overrides.
    // Never use list order, UUID or an alternate name as a pad identity.
    let mut declared = BTreeMap::new();
    for pin in node.children("pin") {
        let n = pin.atom(1)?;
        ensure!(
            {
                let count = declared.entry(n).or_insert(0);
                *count += 1;
                *count <= symbol.pins.iter().filter(|p| p.number == n).count().max(1)
            },
            "{} duplicate placed pin {n}. Remove the ambiguous record and rescan.",
            part.reference
        );
        ensure!(
            symbol.pins.iter().any(|p| p.number == n)
                || symbols.clone().any(|s| s
                    .unit
                    .is_some_and(|u| u32::from(u.number) != part.unit
                        && (u.style == part.style || u.style == 1))
                    && s.pins.iter().any(|p| p.number == n)),
            "{} unit {} style {} · unknown pin {n}. Correct the placed number and rescan.",
            part.reference,
            part.unit,
            part.style
        );
    }
    Ok(symbol.id)
}

impl Source {
    fn definition(&self, part: &PlacedSymbol) -> Result<&Node> {
        let mut defs = self.sheets[&part.sheet_file]
            .one("lib_symbols")?
            .children("symbol")
            .filter(|s| s.atom(1).ok() == Some(&part.embedded_symbol));
        let def = defs.next().context("Missing embedded symbol")?;
        ensure!(defs.next().is_none(), "Ambiguous embedded symbol");
        Ok(def)
    }

    fn placement(
        &self,
        state: &mut ProjectState,
        node: &Node,
        part: &PlacedSymbol,
        notices: &mut BTreeSet<String>,
    ) -> Result<(Id, Option<Id>, Option<Id>)> {
        if node.children("unit").next().is_some() {
            ensure!(
                node.scalar("unit")?.parse::<u32>()? == part.unit,
                "Conflicting placed unit"
            );
        }
        let def = self.definition(part)?;
        let mut candidates = self
            .report
            .board
            .iter()
            .flat_map(|b| &b.footprints)
            .filter(|f| f.reference == part.reference);
        let fp = candidates.next();
        ensure!(candidates.next().is_none(), "Ambiguous footprint claim");
        if !part.on_board {
            ensure!(
                fp.is_none(),
                "{} {}: excluded from PCB but a matching board footprint remains. Reconcile on_board and the PCB link before importing.",
                part.sheet_file.display(),
                part.reference
            );
            if def.children("pin").next().is_none()
                && def
                    .children("symbol")
                    .all(|s| s.children("pin").next().is_none())
            {
                ensure!(
                    part.unit == 1 && part.style == 1 && node.children("pin").next().is_none(),
                    "Check the pinless symbol's unit and pin declarations"
                );
                for source in [node, def] {
                    ensure!(
                        !parameters(source).keys().any(|k| {
                            let name = k.to_ascii_lowercase();
                            name.starts_with("sim.") || name.starts_with("spice")
                        }) && source.children("model").next().is_none(),
                        "Pinless component cannot map an electrical model. Correct the model or restore its pins."
                    );
                }
                notices.insert(format!(
                    "{} · Simulation suppressed for pinless component.",
                    part.reference
                ));
                let mut symbol = kicad::mechanical_symbol(def)?;
                let mut fields = parameters(def);
                references::overlay(&mut fields, part.parameters.clone());
                notices.extend(self.scope(part, def).attach(
                    std::slice::from_mut(&mut symbol),
                    fields,
                    &mut Default::default(),
                )?);
                let id = symbol.id;
                state.symbols.symbols.push(symbol);
                return Ok((id, None, None));
            }
        }
        if self.kind == Input::Schematic || !part.on_board {
            let owner = format!("standalone-kicad/{}", part.reference);
            let (mut symbols, notes) =
                kicad::embedded_symbols(def, &part.embedded_symbol, &owner, true)?;
            notices.extend(notes);
            let mut fields = parameters(def);
            references::overlay(&mut fields, part.parameters.clone());
            notices.extend(self.scope(part, def).attach(
                &mut symbols,
                fields,
                &mut Default::default(),
            )?);
            let symbol_id = placed_unit(node, part, symbols.iter())?;
            let existing = state
                .schematic
                .components
                .iter()
                .find(|c| c.designator == part.reference);
            let package = existing.map(|c| c.physical_id());
            if package.is_some() {
                ensure!(
                    symbols.iter().all(|s| state.symbols.symbols.contains(s))
                        && self
                            .report
                            .symbols
                            .values()
                            .filter(|s| s.reference == part.reference)
                            .all(|s| s.lib_id == part.lib_id
                                && s.on_board == part.on_board
                                && s.footprint == part.footprint
                                && s.parameters == part.parameters),
                    "Conflicting package definitions"
                );
            } else {
                for symbol in &symbols {
                    state
                        .manifest
                        .extensions
                        .entry("extension.kicad_footprint_hints".into())
                        .or_default()
                        .insert(
                            symbol.id.to_string(),
                            serde_json::to_string(&part.footprint)?,
                        );
                }
                state.symbols.symbols.extend(symbols);
            }
            let hint = if part.footprint.is_empty() {
                "none"
            } else {
                &part.footprint
            };
            if part.on_board {
                notices.insert(format!("{} · Unbound footprint (source hint: {hint}). Assign and check a footprint before PCB update.",part.reference));
            }
            return Ok((symbol_id, None, package));
        }
        let fp = fp.context("Missing footprint")?;
        let linked = fp
            .schematic_path
            .as_ref()
            .and_then(|p| self.report.symbols.get(p))
            .context("Missing linked symbol")?;
        ensure!(
            linked.on_board
                && linked.lib_id == part.lib_id
                && linked.footprint == part.footprint
                && linked.value == part.value
                && linked.parameters == part.parameters
                && linked.embedded_symbol == part.embedded_symbol
                && self.definition(linked)? == def,
            "Conflicting package definitions"
        );
        let library = self.resolve(&fp.uuid.to_string())?;
        let symbol_id = placed_unit(
            node,
            part,
            std::iter::once(&library.symbol).chain(&library.other_units),
        )?;
        let footprint_id = Some(library.footprint.id);
        let package_id = state
            .schematic
            .components
            .iter()
            .find(|c| c.footprint_id == footprint_id)
            .map(|c| c.physical_id());
        if package_id.is_none() {
            if let Some(m) = library
                .symbol
                .import
                .as_ref()
                .and_then(|o| o.step_model.as_ref())
            {
                crate::mechanical::collection_bytes(
                    state,
                    [crate::mechanical::attachment_bytes(m)],
                )?;
            }
            notices.extend(library.notices.iter().cloned());
            apply(
                state,
                Command::ImportLibraryPart {
                    part: Box::new(library),
                },
            )?;
        }
        Ok((symbol_id, footprint_id, package_id))
    }

    fn populate(
        &self,
        defaults: art::Defaults,
        state: &mut ProjectState,
        sheet: &SheetInstance,
        id: Id,
        notices: &mut BTreeSet<String>,
        source_ids: &mut BTreeMap<Id, Id>,
    ) -> Result<BTreeMap<Id, Id>> {
        let doc = &self.sheets[&sheet.file];
        let label_start = state.schematic.labels.len();
        let mut markers = net_labels(doc).map(source_nm).collect::<Result<Vec<_>>>()?;
        let mut anchors = PinAnchors::default();
        drawing(defaults, state, id, doc, notices)?;
        let mut packages = BTreeMap::new();
        for node in doc.children("symbol") {
            let uuid = node.value("uuid")?.parse::<Id>()?;
            let path = path_for(sheet, uuid);
            let part = self
                .report
                .symbols
                .get(&path)
                .context("missing symbol instance")?;
            let position = at(node)?;
            let (angle, mirror) = symbol_transform(node)
                .with_context(|| format!("Invalid symbol transform on {}", part.reference))?;
            let rotation = match mirror {
                None => -angle,
                Some("x") => 180 + angle,
                Some("y") => angle,
                _ => bail!("Unknown mirror axis"),
            }
            .rem_euclid(360) as u16;
            if let Some(definition) = power_source(part, doc, node, notices)? {
                use eda_model::schematic::{PowerPort, PowerStyle};
                ensure!(
                    node.children("unit").next().is_none()
                        || node.scalar("unit")?.parse::<u32>()? == part.unit,
                    "Conflicting power unit"
                );
                let mut key = source_nm(node)?;
                let mut color = None;
                let mut hide_name = false;
                let mut custom = None;
                let (style, driver, local) = match definition {
                    PowerSource::Embedded(def, offset) => {
                        let mut art = kicad::power::artwork(
                            def,
                            node,
                            &part.embedded_symbol,
                            part.unit.try_into()?,
                            part.style,
                            (rotation, mirror.is_some()),
                            |n| art::power(n, defaults),
                        )
                        .with_context(|| format!("Power symbol {}", part.lib_id))?;
                        art.locked = flag(node, "locked", false)?;
                        art.reference.clone_from(&part.reference);
                        art.value.clone_from(&part.value);
                        for field in &mut art.symbol.display.fields {
                            if field.key == "Value" {
                                hide_name = field.hidden;
                                field.value.clone_from(&part.value);
                            }
                            if field.key == "Reference" {
                                field.value.clone_from(&part.reference);
                            }
                        }
                        let delta = crate::geometry::rotate(
                            Point::new(offset.x, -offset.y),
                            rotation,
                            mirror.is_some(),
                        );
                        key.x += delta.x;
                        key.y += delta.y;
                        let role = (PowerStyle::Custom, art.driver, art.local);
                        custom = Some(Box::new(art));
                        role
                    }
                    PowerSource::Stock(stock) => {
                        ensure!(part.unit == 1, "Expected a single power unit");
                        for p in node
                            .children("property")
                            .filter(|p| p.atom(1).is_ok_and(|k| k.eq_ignore_ascii_case("Value")))
                        {
                            color = text_color(p, notices)?;
                            hide_name = kicad::fields::hidden(p);
                        }
                        let style = power_style(stock, notices);
                        (style, style == PowerStyle::Flag, false)
                    }
                };
                let position = anchors.resolve(key);
                ensure!(
                    driver || !crate::bus::declaration(state, id, position, &part.value),
                    "Expected a scalar power name for {}",
                    part.lib_id
                );
                markers.push(key);
                state.schematic.labels.push(NetLabel {
                    style: Default::default(),
                    color,
                    id: Id::new_v4(),
                    sheet_id: id,
                    position,
                    name: if driver {
                        PowerStyle::Flag.default_name().into()
                    } else {
                        names::signal(&part.value, notices)?
                    },
                    global: !driver && !local,
                    power: Some(PowerPort {
                        custom,
                        mirrored: mirror.is_some(),
                        hide_name,
                        caption_rotation: None,
                        caption_offset: None,
                        style,
                        rotation: (360 - rotation) % 360,
                    }),
                });
                continue;
            }
            if let Ok(def) = self.definition(part)
                && def.children("power").next().is_some()
            {
                power_scope(def)?;
            }
            let (symbol_id, footprint_id, package_id) = self
                .placement(state, node, part, notices)
                .with_context(|| format!("Reading {} in {}. Check package units, parameters and role assignments and retry.", part.reference,part.sheet_file.display()))?;
            if package_id.is_none() {
                references::check_collection(&state.symbols.symbols)?;
            }
            let add = Command::AddComponent {
                symbol_id,
                footprint_id,
                sheet_id: id,
                designator: part.reference.clone(),
                value: part.value.clone(),
                position: Coordinate {
                    x: position.x.to_string(),
                    y: position.y.to_string(),
                    unit: Unit::Native,
                },
                rotation,
                mirrored: mirror.is_some(),
                package_id,
                catalog_part: None,
                cut_wire: None,
            };
            if self.kind == Input::Schematic {
                crate::commands::place_unbound(state, add)
            } else {
                apply(state, add).map(drop)
            }
            .with_context(|| format!("Placing {}", part.reference))?;
            let c = state
                .schematic
                .components
                .last_mut()
                .context("missing placed component")?;
            let dnp = part.dnp;
            let exclude = !part.in_bom;
            let opts = &mut c.part_options;
            ensure!(
                package_id.is_none()
                    || (opts.dnp == dnp
                        && opts.exclude_from_bom == exclude
                        && opts.exclude_from_pos_files != part.in_pos_files
                        && opts.on_board() == part.on_board),
                "{} {} unit {}: conflicting package roles. Match on_board, dnp, in_pos_files and in_bom for all units and retry.",
                part.sheet_file.display(),
                part.reference,
                part.unit
            );
            source_ids.insert(uuid, c.id);
            opts.source_classes = node
                .children("property")
                .filter(|p| p.atom(1).ok() == Some("Component Class"))
                .map(|p| p.atom(2).map(str::to_owned))
                .collect::<Result<_>>()?;
            opts.dnp = dnp;
            opts.exclude_from_bom = exclude;
            opts.exclude_from_pos_files = !part.in_pos_files;
            opts.source_in_pos_files = node
                .children("in_pos_files")
                .next()
                .map(|_| part.in_pos_files);
            opts.exclude_from_sim = part.exclude_from_sim;
            opts.source_footprint = node
                .children("property")
                .any(|p| p.atom(1).is_ok_and(|k| k.eq_ignore_ascii_case("Footprint")))
                .then(|| part.footprint.clone());
            let symbol = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == c.symbol_id)
                .context("missing symbol")?;
            let old_ids = doc.children("version").next().is_some()
                && doc.scalar("version")?.parse::<u32>()? < 20210126;
            let mut ids = BTreeSet::new();
            for record in node.children("pin") {
                let number = record.atom(1)?;
                let context = || {
                    format!(
                        "{} unit {} pin {number}. Correct the declaration and rescan.",
                        part.reference, part.unit
                    )
                };
                if record.children("uuid").next().is_some() {
                    let id = record
                        .scalar("uuid")
                        .with_context(context)?
                        .parse::<Id>()
                        .with_context(context)?;
                    ensure!(
                        old_ids || !id.is_nil() && ids.insert(id),
                        "Invalid or duplicate placed pin UUID · {}",
                        context()
                    );
                }
                if record.children("alternate").next().is_none() {
                    continue;
                }
                let name = record.scalar("alternate").with_context(context)?;
                if name.is_empty() {
                    continue;
                }
                let Some(p) = symbol.pins.iter().find(|p| p.number == number) else {
                    notices.insert(format!("{} unit {} pin {number} · {name:?} belongs to an inactive unit. Check the assignment on its own placement.",part.reference,part.unit));
                    continue;
                };
                let a = opts.pin_assignments.entry(number.into()).or_default();
                if symbol.functions(p).iter().any(|f| f.name == name) {
                    a.active = Some(name.into());
                } else {
                    a.unresolved = Some(name.into());
                    notices.insert(format!("{} unit {} pin {number} · unknown function {name:?}. Using default {} ({:?}). Restore the definition and rescan or select a valid function in Properties.",part.reference,part.unit,p.name,p.electrical_type));
                }
                symbol
                    .validate_assignment(number, a)
                    .map_err(anyhow::Error::msg)
                    .with_context(context)?;
            }
            opts.fields = crate::library::kicad::fields::read(
                node,
                &symbol.display.fields,
                Some((position, rotation, c.mirrored, opts)),
            )?;
            crate::parameters::primary_visibility(symbol, opts);
            if symbol.pins.is_empty() && symbol.unit.is_none() {
                opts.schematic_only = false;
                opts.linked_hardware = part.on_board;
                if part.on_board
                    && footprint_id.is_none()
                    && [node, self.definition(part)?].iter().any(|source| {
                        parameters(source).keys().any(|k| {
                            k.to_lowercase().starts_with("sim.")
                                || k.to_lowercase().starts_with("spice")
                        }) || source.children("model").next().is_some()
                    })
                {
                    notices.insert(format!("{} · Electrical model cannot run without terminals. Restore pins or remove the model.",part.reference));
                }
            }
            if footprint_id.is_none() {
                let mut fields = parameters(self.definition(part)?);
                references::overlay(&mut fields, part.parameters.clone());
                fields.retain(|_, v| !matches!(v.trim(), "" | "~"));
                if !part.on_board && symbol.pins.is_empty() && symbol.unit.is_none() {
                    opts.mechanical = Some(fields);
                } else {
                    opts.schematic_only = !part.on_board;
                    opts.source_parameters = fields;
                }
            }
            if !part.on_board || opts.exclude_from_sim || opts.exclude_from_bom || opts.dnp {
                notices.insert(format!(
                    "{} unit {} · {} · {} · {} · {} · exclude_from_sim {}",
                    part.reference,
                    part.unit,
                    opts.component_type(),
                    if opts.on_board() { "PCB" } else { "No PCB" },
                    if exclude { "No BOM" } else { "In BOM" },
                    if dnp { "Not Fitted" } else { "Fitted" },
                    if opts.exclude_from_sim { "yes" } else { "no" }
                ));
            }
            anchors.record(doc, part, node, c, symbol)?;
            packages.insert(uuid, c.physical_id());
        }
        let schematic = &mut state.schematic;
        // A source contact can round differently as an absolute coordinate
        // and as symbol origin plus pin offset. Use the *same source point*
        // to resolve every vertex, including ends on the repeated drawing.
        for (wire, node) in schematic
            .wires
            .iter_mut()
            .filter(|w| w.sheet_id == id)
            .zip(doc.children("wire"))
        {
            for (vertex, point) in wire
                .vertices
                .iter_mut()
                .zip(node.one("pts")?.children("xy"))
            {
                *vertex = anchors.marker(point)?;
            }
            ensure!(
                connectivity::valid_wire(&wire.vertices),
                "Wire collapses at native resolution"
            );
        }
        for (label, node) in schematic.labels[label_start..].iter_mut().zip(markers) {
            label.position = anchors.resolve(node);
        }
        for node in doc.children("junction") {
            let old = at(node)?;
            for junction in schematic
                .junctions
                .iter_mut()
                .filter(|j| j.sheet_id == id && j.position == old)
            {
                junction.position = anchors.marker(node)?;
            }
        }
        for label in &state.schematic.labels[label_start..] {
            ensure!(
                !connectivity::ambiguous_crossing(state, id, label.position),
                "Label or power symbol {} at an unjoined wire crossing requires an explicit junction",
                label.name
            );
        }
        for marker in doc.children("no_connect") {
            let point = anchors.marker(marker)?;
            let matches: Vec<_> = state
                .schematic
                .components
                .iter()
                .enumerate()
                .filter(|(_, c)| c.sheet_id == id)
                .flat_map(|(index, c)| {
                    state
                        .symbols
                        .symbols
                        .iter()
                        .filter(move |s| s.id == c.symbol_id)
                        .flat_map(|s| &s.pins)
                        .filter(move |pin| {
                            !pin.hidden && connectivity::pin_position(c, pin.position) == point
                        })
                        .map(move |pin| (index, pin.number.clone()))
                })
                .collect();
            if let [(index, number)] = matches.as_slice() {
                state.schematic.components[*index]
                    .part_options
                    .no_connect
                    .push(number.clone());
            } else {
                notices.insert(format!(
                    "{}: no unique visible pin at no-connect {point:?}",
                    sheet.name
                ));
            }
        }
        Ok(packages)
    }
}

fn path_for(sheet: &SheetInstance, uuid: Id) -> String {
    let prefix = sheet.instance_path[1..]
        .split_once('/')
        .map_or("", |(_, rest)| rest);
    if prefix.is_empty() {
        format!("/{uuid}")
    } else {
        format!("/{prefix}/{uuid}")
    }
}

// Placement matching checks pad positions and nets, but cannot establish
// that one library definition is safe to use for all occurrences.
fn local_geometry(mut fp: eda_model::Footprint) -> Result<eda_model::Footprint> {
    // Acquisition gives each occurrence its own IDs. Retain the association
    // between copper, slots and individual pads even for duplicate numbers.
    fp.id = Id::nil();
    fp.name.clear();
    fp.pads.sort_by(|a, b| {
        (&a.number, a.position.x, a.position.y).cmp(&(&b.number, b.position.x, b.position.y))
    });
    let mut pads = BTreeMap::new();
    for (index, pad) in fp.pads.iter_mut().enumerate() {
        let key = Id::from_u128(index as u128);
        pads.insert(pad.id, key);
        pad.id = key;
    }
    for slot in &mut fp.details.slots {
        slot.pad = *pads.get(&slot.pad).context("Missing slot pad")?;
    }
    fp.details.slots.sort_by_key(|s| s.pad);
    for region in &mut fp.details.copper {
        if let Some(id) = &mut region.pad {
            *id = *pads.get(id).context("Missing copper pad")?;
        }
        region.outline.id = Id::nil();
    }
    fp.details.copper.sort_by_key(|region| region.pad);
    for path in fp
        .mask_artwork
        .iter_mut()
        .chain(&mut fp.paste_artwork)
        .chain(&mut fp.details.top_legend)
    {
        path.id = Id::nil();
    }
    // Fixed text is checked separately as a multiset. Its generated strokes
    // can also appear in a different order.
    fp.details.captions.clear();
    fp.details.legend_text.clear();
    for line in &mut fp.legend {
        line.id = Id::nil();
    }
    fp.legend.sort_unstable_by(|a, b| {
        (a.bottom, a.width).cmp(&(b.bottom, b.width)).then_with(|| {
            a.vertices
                .iter()
                .map(|p| (p.x, p.y))
                .cmp(b.vertices.iter().map(|p| (p.x, p.y)))
        })
    });
    Ok(fp)
}

fn check_repeated_footprint(
    source: &Source,
    state: &mut ProjectState,
    package: Id,
    scope: Id,
    path: &str,
    notices: &mut BTreeSet<String>,
) -> Result<()> {
    let Some(fp) = source.report.board.as_ref().and_then(|board| {
        board
            .footprints
            .iter()
            .find(|fp| fp.schematic_path.as_deref() == Some(path))
    }) else {
        return Ok(());
    };
    let id = state
        .schematic
        .components
        .iter()
        .find(|c| c.physical_id() == package)
        .and_then(|c| c.footprint_id)
        .context("missing repeated footprint")?;
    let shared = state
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == id)
        .context("missing shared footprint")?;
    let original = state
        .symbols
        .symbols
        .iter()
        .filter_map(|s| s.import.as_ref())
        .find(|o| o.footprint_id == id)
        .context("missing shared part origin")?;
    let key = original.device_key.parse::<Id>()?;
    let first = source
        .footprints
        .get(&key)
        .context("missing shared part source")?;
    let first_ref = property(first, "Reference")?;
    let part = source
        .resolve(&fp.uuid.to_string())
        .with_context(|| format!("Check repeated channels {first_ref} and {}", fp.reference))?;
    let current = part
        .symbol
        .import
        .as_ref()
        .context("missing repeated part origin")?;
    // Compare after schematic overrides and embedding, before the secondary
    // occurrence is reduced to an annotation on the shared definition.
    let mut differences = BTreeSet::new();
    for name in original.parameters.keys().chain(current.parameters.keys()) {
        if original.parameters.get(name) != current.parameters.get(name) {
            differences.insert(name.as_str());
        }
    }
    if original.datasheet_pdf != current.datasheet_pdf {
        differences.insert("Datasheet PDF contents");
    }
    if original.references != current.references {
        differences.insert("source references or simulation settings");
    }
    if original.spice_models != current.spice_models {
        differences.insert("simulation definitions (Sim.Library / Spice_Lib_File)");
    }
    // Preserve sharing only for matching definitions. Compare both the
    // declarations (including unavailable paths) and the resolved models.
    let declared = |n: &Node| serde_json::to_string(&n.children("model").collect::<Vec<_>>());
    let local_body = original.step_model != current.step_model
        || declared(first)? != declared(&source.footprints[&fp.uuid])?;
    let bodies_present = original.step_model.is_some() || current.step_model.is_some();
    ensure!(
        differences.is_empty(),
        "Repeated channels {first_ref} and {} differ in {}. Match these fields and attachments in the source or use separate sheet definitions, then import again.",
        fp.reference,
        differences.into_iter().collect::<Vec<_>>().join(", ")
    );
    fn labels(
        fp: &eda_model::Footprint,
    ) -> std::collections::HashMap<&eda_model::schematic::FixedLegendText, usize> {
        let mut counts = std::collections::HashMap::new();
        for label in &fp.details.legend_text {
            *counts.entry(label).or_default() += 1;
        }
        counts
    }
    let different_text = labels(shared) != labels(&part.footprint);
    notices.extend(part.notices);
    let mut shared = local_geometry(shared.clone())?;
    let mut current = local_geometry(part.footprint.clone())?;
    if shared.details.drawings != current.details.drawings {
        notices.insert(format!("{} has different assembly reference or drawing artwork. Individual placements retain their own paths.",fp.reference));
    }
    // Local artwork is independently associated with each placement in layout.
    for candidate in [&mut shared, &mut current] {
        candidate.details.drawings.clear();
        candidate.details.dimensions.clear();
        candidate.details.courtyard.clear();
    }
    let lengths = |f: &eda_model::Footprint| {
        f.pads
            .iter()
            .filter_map(|p| Some((p.number.clone(), p.position, p.package_um?)))
            .collect::<Vec<_>>()
    };
    ensure!(
        lengths(&shared) == lengths(&current),
        "Repeated channels must share package pin lengths"
    );
    if local_body || different_text || shared != current {
        let mut footprint = part.footprint;
        // The override is not linked to the shared symbol's import origin,
        // so even matching models must follow a separate physical footprint.
        if local_body || bodies_present {
            let body = part.symbol.import.and_then(|o| o.step_model);
            if let Some(m) = &body {
                crate::mechanical::collection_bytes(
                    state,
                    [crate::mechanical::attachment_bytes(m)],
                )?;
            }
            notices.insert(format!("{} retains its own 3D body selection ({} occurrences). Review visibility, alignment and missing files in 3D.",fp.reference,body.as_ref().map_or(0,|m|m.count())));
            footprint.details.step = body;
        }
        let physical = crate::channels::scoped(scope, package);
        notices.insert(format!("{} retains its own PCB footprint geometry at {path}. Review the physical placement before production.",fp.reference));
        state
            .manifest
            .extensions
            .entry(crate::channels::FOOTPRINT_OVERRIDES.into())
            .or_default()
            .insert(physical.to_string(), serde_json::to_string(&footprint.id)?);
        state.footprints.footprints.push(footprint);
    }
    Ok(())
}

pub fn convert_schematic(project: &Path) -> Result<(ProjectState, Conversion)> {
    convert_schematic_with_prior(project, Prior::Automatic)
}
pub fn convert_schematic_with_prior(
    project: &Path,
    prior: Prior<'_>,
) -> Result<(ProjectState, Conversion)> {
    convert_sheet_selection(project, prior, &[], None)
}
pub(crate) fn convert_sheet_selection(
    project: &Path,
    prior: Prior<'_>,
    libraries: &[PathBuf],
    pair: Option<&Path>,
) -> Result<(ProjectState, Conversion)> {
    ensure!(
        Input::detect(project)? != Input::Board,
        "Select a schematic or project. Use import-kicad for a standalone PCB."
    );
    let source = Source::open_selection(project, prior, libraries, pair)
        .with_context(|| format!("Check {}", project.display()))?;
    let project = project.canonicalize()?;
    let filename = Path::new(project.file_name().context("Missing project name")?);
    let mut inputs = BTreeMap::from([(filename.to_owned(), "Project settings".to_owned())]);
    let loose = source.kind == Input::Schematic;
    let board_path = source.files.board.strip_prefix(&source.root)?.to_owned();
    if loose {
        inputs.clear();
    } else if let Some(b) = &source.report.board {
        inputs.insert(
            board_path.clone(),
            format!(
                "{} footprints · {} segments · {} arcs · {} vias · {} copper zones · {} rule areas",
                b.footprints.len(),
                b.segments,
                b.arcs,
                b.vias,
                b.copper_zones,
                b.rule_areas
            ),
        );
    } else {
        ensure!(
            !source.report.symbols.values().any(|s| s.on_board),
            "Missing {}. Placed parts need linked footprints in both modes.",
            project.with_extension("kicad_pcb").display()
        );
    }
    for cache in &source.files.caches {
        inputs.insert(cache.clone(), "Legacy symbol cache".into());
    }
    for file in source.sheets.keys() {
        let instances = source
            .report
            .sheets
            .iter()
            .filter(|s| s.file == *file)
            .count();
        let symbols = source
            .report
            .symbols
            .values()
            .filter(|s| s.sheet_file == *file)
            .count();
        inputs.insert(
            file.clone(),
            format!("{instances} sheet instances · {symbols} symbol occurrences"),
        );
    }
    let mut notice_sources = BTreeMap::<String, BTreeSet<PathBuf>>::new();
    let report = &source.report;
    ensure!(
        report.diagnostics.is_empty(),
        "Resolve source diagnostics first: {:?}",
        report.diagnostics
    );
    let root = &report.sheets[0];

    let mut state = fixture::empty_project(
        project
            .file_stem()
            .and_then(|s| s.to_str())
            .context("invalid name")?,
    );
    state.schematic.sheets[0]
        .name
        .clone_from(&state.manifest.name);
    state.schematic.sheets[0]
        .page
        .title
        .clone_from(&state.manifest.name);
    let parent = state.schematic.sheets[0].id;
    let mut notices = BTreeSet::from([
        "Schematic only. PCB placement, copper and design rules have not been imported.".to_owned(),
    ]);
    if loose {
        standalone::prepare(&mut state, source.kind);
        notices = BTreeSet::from([
            source.kind.limitation().unwrap().to_owned(),
            "Embedded symbols only. footprints.cfpcblib is required empty project support.".into(),
        ]);
    }
    state
        .manifest
        .documents
        .iter_mut()
        .find(|d| d.id == state.schematic.id)
        .context("Missing root document")?
        .path = document_name(root)?;
    names::enable(&mut state, &mut notices);
    let mut options = eda_model::project::BusOptions::default();
    for (file, doc) in &source.sheets {
        for alias in doc.children("bus_alias") {
            let owner = file.display().to_string();
            let name = alias
                .atom(1)
                .with_context(|| format!("{owner} · missing bus alias name"))?
                .to_owned();
            let list = alias
                .one("members")
                .with_context(|| format!("{owner} · bus alias {name} needs members"))?;
            let members = (1..list.items().len())
                .map(|i| list.atom(i).map(str::to_owned))
                .collect::<Result<Vec<_>>>()
                .with_context(|| format!("{owner} · invalid bus alias {name}"))?;
            options.aliases.push(eda_model::project::BusAlias {
                owner,
                name,
                members,
            });
        }
    }
    if !options.aliases.is_empty()
        || source
            .sheets
            .values()
            .any(|d| d.children("bus").next().is_some())
    {
        state
            .manifest
            .extensions
            .get_mut("extension.schematic_connectivity")
            .unwrap()
            .insert("mode".into(), "3".into());
        if !options.aliases.is_empty() {
            notices.insert(format!("Bus aliases · {} declarations. Review shared members in Project Options > Bus Aliases.", options.aliases.len()));
            state.manifest.set_bus_options(&options);
        }
    }
    for (note, files) in &report.annotation_notices {
        notices.insert(note.clone());
        notice_sources.insert(note.clone(), files.clone());
    }
    let defaults = if loose {
        art::Defaults::default()
    } else {
        art::Defaults::project(&project)
            .with_context(|| format!("Reading {}", project.display()))?
    };
    let mut source_ids = BTreeMap::<Id, BTreeMap<Id, Id>>::new();
    let mut populate =
        |state: &mut ProjectState,
         sheet: &SheetInstance,
         id,
         notices: &mut BTreeSet<String>,
         notice_sources: &mut BTreeMap<String, BTreeSet<PathBuf>>| {
            let mut local = BTreeSet::new();
            let parts = source
                .populate(
                    defaults,
                    state,
                    sheet,
                    id,
                    &mut local,
                    source_ids.entry(id).or_default(),
                )
                .with_context(|| format!("Reading {}", sheet.file.display()))?;
            for note in local {
                notice_sources
                    .entry(note.clone())
                    .or_default()
                    .insert(sheet.file.clone());
                notices.insert(note);
            }
            Ok::<_, anyhow::Error>(parts)
        };
    populate(&mut state, root, parent, &mut notices, &mut notice_sources)?;
    let mut sources = BTreeMap::<PathBuf, (Id, BTreeMap<Id, Id>)>::new();
    // Reader produces deterministic parent-first order. A link is drawn
    // once in its logical parent. Further visits below a repeated parent
    // only supply physical annotations and footprint overrides.
    let mut visits = BTreeMap::from([(root.instance_path.as_str(), (root, parent, None))]);
    let mut links = BTreeMap::new();
    let mut page_numbers = BTreeMap::new();
    let root_doc = &source.sheets[&root.file];
    if let Some(number) = annotations::legacy_page(root_doc, "/") {
        page_numbers.insert(root.instance_path.as_str(), number);
    }
    for sheet in report.sheets.iter().skip(1) {
        let (prefix, raw) = sheet
            .instance_path
            .rsplit_once('/')
            .context("Missing parent")?;
        let uuid = raw.parse::<Id>()?;
        let (owner, parent, parent_scope) = visits[prefix];
        let node = source.sheets[&owner.file]
            .children("sheet")
            .find(|n| n.value("uuid").ok().and_then(|s| s.parse::<Id>().ok()) == Some(uuid))
            .context("Missing sheet link")?;
        if let Some(number) = annotations::page_number(node, &state.manifest.name, prefix, prior)
            .or_else(|| {
                let path = sheet.instance_path.strip_prefix(&root.instance_path)?;
                annotations::legacy_page(root_doc, path)
            })
        {
            page_numbers.insert(sheet.instance_path.as_str(), number);
        }
        let name = property(node, "Sheetname")?;
        let position = at(node)?;
        let repeated = sources.contains_key(&sheet.file);
        let link = if let Some(&link) = links.get(&(parent, uuid)) {
            link
        } else {
            let mut designator = name.to_owned();
            if state.schematic.channel_designator_error(name).is_some() {
                let mut base = sheet.name.trim_matches('/').replace('/', "_");
                base.retain(|c| {
                    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' ' | '(' | ')' | ',')
                });
                base.truncate(60);
                designator = (1..)
                    .map(|i| {
                        if i == 1 {
                            base.clone()
                        } else {
                            format!("{base}_{i}")
                        }
                    })
                    .find(|s| state.schematic.channel_designator_error(s).is_none())
                    .unwrap();
                notices.insert(format!(
                    "{} {} uses unique sheet designator {designator} for {name}.",
                    sheet.file.display(),
                    sheet.instance_path
                ));
            }
            if let Some((id, _)) = sources.get(&sheet.file) {
                hierarchy::link_instance(&mut state, parent, *id, &designator, position)?;
            } else {
                let mut filename = document_name(sheet)?;
                if state
                    .manifest
                    .documents
                    .iter()
                    .any(|d| d.path.eq_ignore_ascii_case(&filename))
                {
                    let stem = filename.trim_end_matches(".cfsch");
                    filename = (2..)
                        .map(|i| format!("{stem}_{i}.cfsch"))
                        .find(|p| {
                            !state
                                .manifest
                                .documents
                                .iter()
                                .any(|d| d.path.eq_ignore_ascii_case(p))
                        })
                        .unwrap();
                    notices.insert(format!(
                        "{} imported as {filename} to distinguish matching filenames.",
                        sheet.file.display()
                    ));
                }
                let id = hierarchy::add_child_document(
                    &mut state,
                    parent,
                    &designator,
                    position,
                    filename,
                )?;
                let packages = populate(&mut state, sheet, id, &mut notices, &mut notice_sources)?;
                sources.insert(sheet.file.clone(), (id, packages));
            }
            let symbol = state
                .schematic
                .sheets
                .iter_mut()
                .find(|p| p.id == parent)
                .and_then(|p| p.symbols.last_mut())
                .context("Missing sheet symbol")?;
            symbol.size = Some(xy(node.one("size")?)?);
            symbol.entries = node
                .children("pin")
                .map(|pin| {
                    terminal(pin, pin.atom(2)?, &mut notices).with_context(|| {
                        format!(
                            "Sheet entry for {}. Check the pin name and rescan",
                            sheet.file.display()
                        )
                    })
                })
                .collect::<Result<_>>()?;
            links.insert((parent, uuid), symbol.id);
            symbol.id
        };
        let (child, parts) = &sources[&sheet.file];
        let scope = parent_scope
            .map(|p| crate::channels::scoped(p, link))
            .or(repeated.then_some(link));
        if let Some(scope) = scope {
            let mut annotations = BTreeMap::new();
            for (&uuid, &package) in parts {
                let key = path_for(sheet, uuid);
                let occurrence = &report.symbols[&key];
                let original = &report.symbols[&path_for(
                    report.sheets.iter().find(|s| s.file == sheet.file).unwrap(),
                    uuid,
                )];
                ensure!(
                    occurrence.unit == original.unit
                        && occurrence.style == original.style
                        && occurrence.on_board == original.on_board,
                    "{} {}: inconsistent unit or board participation at {key}",
                    sheet.file.display(),
                    occurrence.reference
                );
                let mut local = BTreeSet::new();
                check_repeated_footprint(&source, &mut state, package, scope, &key, &mut local)
                    .with_context(|| {
                        format!("Reading repeated {} at {key}", occurrence.reference)
                    })?;
                for note in local {
                    notice_sources
                        .entry(note.clone())
                        .or_default()
                        .insert(sheet.file.clone());
                    notices.insert(note);
                }
                let id = if parent_scope.is_some() {
                    crate::channels::scoped(scope, package)
                } else {
                    package
                };
                ensure!(
                    annotations
                        .insert(id, occurrence.reference.clone())
                        .is_none_or(|r| r == occurrence.reference),
                    "Conflicting package annotations at {key}"
                );
            }
            state
                .schematic
                .sheets
                .iter_mut()
                .flat_map(|p| &mut p.symbols)
                .find(|s| s.id == link)
                .context("Missing repeated link")?
                .annotations
                .extend(annotations);
        }
        visits.insert(sheet.instance_path.as_str(), (sheet, *child, scope));
    }

    sources.insert(root.file.clone(), (parent, Default::default()));
    for alias in &options.aliases {
        for member in &alias.members {
            if options.aliases.iter().any(|a| a.name == *member) {
                notices.insert(format!("{} · alias {} contains {member} as a literal member. Alias names in member rows never expand recursively.",alias.owner,alias.name));
            }
        }
    }
    if let Err((i, j, error)) = crate::bus::validate_aliases(&options.aliases) {
        let alias = &options.aliases[i];
        notices.insert(format!(
            "{} · alias {} member {} · {error}. Repair in Project Options > Bus Aliases.",
            alias.owner,
            alias.name,
            j + 1
        ));
    }
    for (sheet, _, at, _, message) in crate::bus::analyze(&state).errors {
        if let Some((file, _)) = sources.iter().find(|(_, (id, _))| *id == sheet) {
            let note = format!(
                "{} · bus at {:.3}, {:.3} mm · {message}",
                file.display(),
                at.x as f64 * 0.00000254,
                at.y as f64 * 0.00000254
            );
            notice_sources
                .entry(note.clone())
                .or_default()
                .insert(file.clone());
            notices.insert(note);
        }
    }
    let mut vars = BTreeMap::new();
    if !loose
        && let Some(map) = settings::read(&project)?
            .get("text_variables")
            .and_then(|m| m.as_object())
    {
        vars = map
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.into())))
            .collect();
    }
    for (index, sheet) in report.sheets.iter().enumerate() {
        let (_, id, scope) = visits[sheet.instance_path.as_str()];
        let doc = &source.sheets[&sheet.file];
        let declared = doc.children("legacy_sheet").next();
        let Some(page) = state
            .schematic
            .sheets
            .iter_mut()
            .find(|p| p.id == id && (!p.notes.is_empty() || declared.is_some()))
        else {
            continue;
        };
        let mut values = annotations::variables(
            doc,
            sheet,
            &state.manifest.name,
            vars.clone(),
            page_numbers
                .get(sheet.instance_path.as_str())
                .map_or_else(|| (index + 1).to_string(), |n| (*n).to_owned()),
            report.sheets.len(),
        )?;
        if let Some(record) = declared {
            let (number, count) = (record.atom(1)?, record.atom(2)?);
            if count != values["##"] || number != values["#"] {
                notices.insert(format!(
                    "{} · Sheet {number} of {count} retained in text variables. Native hierarchy visit {} of {}. Check sheet numbering.",
                    sheet.file.display(), values["#"], values["##"]
                ));
            }
            values.insert("#".into(), number.into());
            values.insert("##".into(), count.into());
        }
        for t in &page.notes {
            for warning in crate::sheet_text::evaluate(t, &values).warnings {
                let note = format!("{} · {warning}", sheet.name);
                notice_sources
                    .entry(note.clone())
                    .or_default()
                    .insert(sheet.file.clone());
                notices.insert(note);
            }
        }
        page.text_variables
            .entry(id)
            .or_insert_with(|| values.clone());
        if let Some(instance) = scope {
            notices.insert(format!("{} · logical sheet and logical PDF use {}. Select a compiled channel or print [Project Physical Documents] for occurrence-specific text.",sheet.file.display(),page.text_variables[&id]["SHEETPATH"]));
            page.text_variables
                .insert(crate::channels::scoped(instance, id), values);
        }
    }
    directives::settings(&mut state, &mut notices);
    if state
        .schematic
        .sheets
        .iter()
        .any(|p| !p.directives.is_empty())
        || state
            .schematic
            .components
            .iter()
            .any(|c| !c.part_options.source_classes.is_empty())
    {
        use crate::directives::variables::{Context, SourceSheet};
        let mut context = Context::default();
        if !loose {
            context.project = state.manifest.name.clone();
            let settings = settings::read(&project)?;
            if let Some(values) = settings.get("text_variables").and_then(|v| v.as_object()) {
                context.variables = values
                    .iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                    .collect();
            }
        }
        for (sheet, id, scope) in visits.values() {
            let physical = |id| scope.map_or(id, |instance| crate::channels::scoped(instance, id));
            context.sheets.insert(
                physical(*id),
                SourceSheet {
                    file: sheet
                        .file
                        .file_name()
                        .context("Missing source sheet name")?
                        .to_string_lossy()
                        .into_owned(),
                    path: sheet.name.clone(),
                    parts: source_ids[id]
                        .iter()
                        .map(|(src, id)| (*src, physical(*id)))
                        .collect(),
                },
            );
        }
        context.store(&mut state)?;
        notices.extend(crate::directives::analyze(&state).warnings);
    }
    for finding in hierarchy::interface_findings(&state) {
        notices.insert(finding.explanation);
    }
    eda_format::project_io::validate_project(&state)?;
    crate::channels::check_references(Some(&Default::default()), &state.schematic)?;
    let physical = crate::channels::expanded(&state);
    let refs: BTreeMap<_, _> = physical
        .schematic
        .components
        .iter()
        .map(|c| (c.id, c.designator.clone()))
        .collect();
    let identities: BTreeMap<_, _> = physical
        .schematic
        .components
        .iter()
        .map(|c| (c.physical_id(), c.designator.to_lowercase()))
        .collect();
    ensure!(
        identities.values().collect::<BTreeSet<_>>().len() == identities.len(),
        "Duplicate physical references"
    );
    let mut nets = vec![];
    let mut singletons = BTreeMap::new();
    let marked: BTreeSet<_> = physical
        .schematic
        .components
        .iter()
        .flat_map(|c| c.part_options.no_connect.iter().map(move |p| (c.id, p)))
        .collect();
    let board_ids: BTreeSet<_> = physical
        .schematic
        .components
        .iter()
        .filter(|c| c.part_options.on_board())
        .map(|c| c.id)
        .collect();
    let mut groups = BTreeSet::new();
    let mut omitted = BTreeSet::new();
    // Only project extra footprint lands reached by a real symbol pin.
    // No new logical pin, no fabricated wire and no repair of two
    // independently mapped schematic contacts.
    let mut extra = BTreeMap::new();
    for c in &physical.schematic.components {
        let Some(f) = physical
            .footprints
            .footprints
            .iter()
            .find(|f| Some(f.id) == c.footprint_id)
        else {
            continue;
        };
        for number in &f.details.unplaced_terminals {
            omitted.insert((c.id, number.clone()));
        }
        for group in f
            .details
            .connections()
            .resolve(f.pads.iter().map(|p| (p.number.as_str(), p)))
            .0
        {
            let others: Vec<_> = group
                .iter()
                .filter(|p| p.footprint_only)
                .map(|p| p.number.clone())
                .collect();
            for pin in group.iter().filter(|p| !p.footprint_only) {
                extra.insert((c.id, pin.number.clone()), others.clone());
            }
        }
    }
    for net in connectivity::compile(&physical) {
        if net.implicit_supplies.len() > 1 {
            notices.insert(format!(
                "Review hidden supplies connected on {} ({}).",
                net.names.join(", "),
                net.implicit_supplies.join(", ")
            ));
        }
        let contacts: Vec<_> = net
            .pins
            .iter()
            .filter(|p| {
                board_ids.contains(&p.component_id)
                    && !omitted.contains(&(p.component_id, p.number.clone()))
            })
            .collect();
        let mut projected: BTreeSet<_> = contacts
            .iter()
            .map(|p| (refs[&p.component_id].clone(), p.number.clone()))
            .collect();
        if !net.names.is_empty() || net.wired {
            for pin in &contacts {
                if let Some(lands) = extra.get(&(pin.component_id, pin.number.clone())) {
                    projected.extend(
                        lands
                            .iter()
                            .map(|n| (refs[&pin.component_id].clone(), n.clone())),
                    );
                }
            }
        }
        if projected.len() > 1 {
            groups.insert(projected.into_iter().collect::<Vec<_>>());
        }
        if let ([pin], [name]) = (contacts.as_slice(), net.names.as_slice())
            && !pin.hidden
            && pin.electrical_type != eda_model::ElectricalType::NoConnect
            && !marked.contains(&(pin.component_id, &pin.number))
        {
            singletons.insert(
                (refs[&pin.component_id].clone(), pin.number.clone()),
                name.clone(),
            );
        }
        let mut pins: Vec<_> = net
            .pins
            .iter()
            .map(|p| (refs[&p.component_id].clone(), p.number.clone()))
            .collect();
        pins.sort();
        // Common package pins appear on multiple units but occupy a single land.
        pins.dedup();
        if !pins.is_empty() {
            nets.push(pins);
        }
    }
    // Active hidden NC pins have no hotspot in the compiler. Account for
    // each physical terminal once, including common pins on multiple units.
    let mut hidden_nc = BTreeSet::new();
    let mut explicit_nc = BTreeSet::new();
    for c in &physical.schematic.components {
        if let Some(symbol) = physical
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == c.symbol_id)
        {
            for pin in &symbol.pins {
                if symbol.effective_type(pin, &c.part_options)
                    == eda_model::ElectricalType::NoConnect
                    || marked.contains(&(c.id, &pin.number))
                {
                    explicit_nc.insert((c.designator.clone(), pin.number.clone()));
                }
            }
            for pin in symbol.pins.iter().filter(|p| {
                p.hidden
                    && symbol.effective_type(p, &c.part_options)
                        == eda_model::ElectricalType::NoConnect
            }) {
                if hidden_nc.insert((c.physical_id(), &pin.number)) {
                    nets.push(vec![(c.designator.clone(), pin.number.clone())]);
                }
            }
        }
    }
    nets.sort();
    // An independent check only. Do not repair or create wiring from the board.
    let mut pads = BTreeMap::new();
    for fp in report
        .board
        .iter()
        .flat_map(|b| &b.footprints)
        .filter(|f| f.schematic_path.is_some())
    {
        for pad in &fp.pads {
            if let Some(name) = &pad.net
                && !name.is_empty()
                && !pad.number.is_empty()
            {
                pads.entry(name)
                    .or_insert_with(BTreeSet::new)
                    .insert((fp.reference.clone(), pad.number.clone()));
            }
        }
    }

    let pcb: BTreeSet<Vec<_>> = pads
        .into_values()
        .filter(|g| g.len() > 1)
        .map(|g| g.into_iter().collect())
        .collect();
    let matching_groups = groups.intersection(&pcb).count();
    if !loose && groups != pcb {
        notices.insert(format!("Review connectivity before PCB update. {} schematic groups and {} PCB groups have no exact match.",groups.len()-matching_groups,pcb.len()-matching_groups));
    }
    let describe = |groups: Vec<&Vec<(String, String)>>| {
        groups
            .iter()
            .map(|g| {
                g.iter()
                    .map(|(r, n)| format!("{r}.{n}"))
                    .collect::<Vec<_>>()
                    .join(" + ")
            })
            .collect::<Vec<_>>()
            .join(" / ")
    };
    let disagreements = if groups == pcb || loose {
        String::new()
    } else {
        format!(
            "Schematic [{}] versus PCB [{}].",
            describe(groups.difference(&pcb).collect()),
            describe(pcb.difference(&groups).collect())
        )
    };
    let mut membership = Membership::default();
    membership.terminals(&physical);
    if let Some(board) = &report.board {
        membership.board(board);
        membership.schematic_only = groups.difference(&pcb).cloned().collect();
        membership.pcb_only = pcb.difference(&groups).cloned().collect();
    }
    for path in source.packages.borrow().paths() {
        inputs.insert(
            path.strip_prefix(&source.root)?.to_owned(),
            "Local package corroboration".into(),
        );
    }
    let result = Conversion {
        dependencies: Default::default(),
        membership,
        geometry: vec![],
        physical: None,
        fill_notes: Default::default(),
        snapshot: source.files.snapshot,
        packages: source.packages.into_inner(),
        board_path: Some(board_path),
        disagreements,
        pcb_effects: vec![],
        schematic: Some(SchematicReview::analyze(&state)),
        library_summary: None,
        input: source.kind,
        generated: state
            .manifest
            .documents
            .iter()
            .map(|d| d.path.clone())
            .collect(),
        comparison_available: report.board.is_some(),
        inputs,
        notice_sources,
        layers: Default::default(),
        copper_mapping: vec![],
        microvias: 0,
        board_summary: None,
        drc_count: 0,
        validation: vec![],
        validation_rows: BTreeMap::new(),
        matching_groups,
        schematic_groups: groups.len(),
        pcb_groups: pcb.len(),
        documents: state.schematic.sheets.len(),
        occurrences: report.sheets.len(),
        components: identities.len(),
        board_components: physical
            .schematic
            .components
            .iter()
            .filter(|c| c.part_options.on_board())
            .map(|c| c.physical_id())
            .collect::<BTreeSet<_>>()
            .len(),
        nets,
        singletons,
        explicit_nc,
        notices,
    };
    crate::connections::check_pin_conflict(&state)?;
    state.manifest.set_workflow(false);
    Ok((state, result))
}

#[cfg(test)]
mod paper_tests {
    use super::*;

    #[test]
    fn standard_aliases_and_custom_orientation() {
        for (spec, w, h) in [
            ("A4", "297", "210"),
            ("A5 portrait", "148", "210"),
            ("USLetter", "279.4", "215.9"),
            ("USLegal portrait", "215.9", "355.6"),
            ("USLedger", "431.8", "279.4"),
            ("E", "1117.6", "863.6"),
            ("User 172.5 301", "172.5", "301"),
        ] {
            let paper = Node::parse(&format!("(paper {spec})")).unwrap();
            let mm = |s| parse_length(s, Unit::Millimeter).unwrap();
            assert_eq!(paper_size(&paper).unwrap(), Some((mm(w), mm(h))), "{spec}");
        }
    }

    #[test]
    fn vector_bus_with_reversed_entry_and_junction() {
        let mut s = fixture::empty_project("Bus");
        let id = s.schematic.sheets[0].id;
        let doc = Node::parse(
            r#"(kicad_sch
 (bus (pts (xy 5 2)(xy 5 12))(stroke(width 0.32)(color 22 33 44 1)))
 (bus (pts (xy 5 3)(xy 7 3)))
 (junction (at 5 3))
 (label "D[0..7]" (at 5 2))
 (bus_entry (at 4 5)(size 1 -1))
 (wire (pts (xy 2 5)(xy 4 5)))
 (label "D1" (at 2 5)))"#,
        )
        .unwrap();
        drawing(Default::default(), &mut s, id, &doc, &mut BTreeSet::new()).unwrap();
        let buses = &s.schematic.sheets[0].buses;
        assert_eq!(buses.len(), 3);
        assert_eq!(
            (buses[0].width_um, buses[0].color),
            (320, Some([22, 33, 44]))
        );
        assert_eq!(buses[0].vertices.len(), 3);
        assert!(s.schematic.junctions.is_empty());
        assert_eq!(buses[2].vertices[1], s.schematic.wires[0].vertices[1]);
        assert!(crate::bus::analyze(&s).errors.is_empty());
        for obj in [
            r#"(pin "DATA{D1 D2}" input (at 60 32 0))"#,
            r#"(hierarchical_label "DATA{D1 D2}" (shape input) (at 5 5 0))"#,
        ] {
            let node = Node::parse(obj).unwrap();
            assert_eq!(
                terminal(&node, "input", &mut BTreeSet::new()).unwrap().name,
                "DATA{D1 D2}"
            );
        }
    }
    #[test]
    fn unknown_size_warns_and_invalid_dimensions_fail() {
        let mut state = fixture::empty_project("Paper");
        let id = state.schematic.sheets[0].id;
        let mut notices = BTreeSet::new();
        let mut read = |spec| {
            drawing(
                Default::default(),
                &mut state,
                id,
                &Node::parse(&format!("(kicad_sch (paper {spec}))")).unwrap(),
                &mut notices,
            )
        };
        for bad in [
            "User 300",
            "User -1 300",
            "User 0 0",
            "A3 sideways",
            "Unknown sideways",
        ] {
            assert!(read(bad).is_err());
        }
        read("Unknown").unwrap();
        assert!(
            notices
                .iter()
                .any(|n| n.contains("Unknown") && n.contains("A4"))
        );
    }
}
