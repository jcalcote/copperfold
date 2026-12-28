//! Direct IPC-2581 revision A electrical review. See docs/specs/intelligent-exchange.md.
use anyhow::{Context, Result, bail, ensure};
use eda_model::{FootprintPad, Id, PadShape, Point, ProjectRevision, ProjectState};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    io::Write as _,
    path::Path,
};

pub const SCOPE: &str = "Design review only · absolute coordinates · base design · two copper layers, stack, profile, component placement, nets, lands, straight tracks and plated through drills. No DRC or release validation. Omits mask, paste, legend, mechanical and auxiliary documentation, BOM and AVL. No revision B, variants, OEM parameter selection or net tie merging. Distinct footprint IDs always retained.";
pub const CONVENTIONS: &str = "Nominal dimensions. Zero tolerances mean unspecified. Package outlines are local land envelopes. Component.part is the source_component_id UUID. Mirror local X before rotation. History epoch is a placeholder. Identifiers use a letter prefix followed by UTF-8 hex. F uses footprint UUID then underscore then name hex. H uses the drill owner UUID.";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    Mm,
    Inch,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub units: Units,
    pub precision: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            units: Units::Mm,
            precision: 6,
        }
    }
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub path: std::path::PathBuf,
    pub project_revision: ProjectRevision,
    pub settings: Settings,
    pub scope: String,
    pub conventions: String,
    pub resolution: String,
    pub coincident_drills: usize,
}
pub fn export(
    state: &ProjectState,
    project_revision: ProjectRevision,
    path: &Path,
    settings: Settings,
) -> Result<Report> {
    if let Some(reason) = crate::health::blocker(state) {
        anyhow::bail!(reason);
    }
    state
        .manifest
        .require(&[eda_model::DocumentKind::Pcb])
        .map_err(anyhow::Error::msg)?;
    ensure!(
        path.file_name().is_some() && path.to_str().is_some_and(|p| !p.trim().is_empty()),
        "Choose a new output file"
    );
    let (xml, coincident_drills) = encode(state, settings)?;
    let path = std::path::absolute(path)?;
    let mut file = tempfile::NamedTempFile::new_in(path.parent().context("Choose a file")?)
        .map_err(|e| anyhow::anyhow!("Choose an existing writable folder: {e}"))?;
    file.write_all(xml.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist_noclobber(&path)
        .map_err(|e| anyhow::anyhow!("Choose a new file in a writable directory: {e}"))?;
    Ok(Report {
        path,
        project_revision,
        settings,
        scope: SCOPE.into(),
        conventions: CONVENTIONS.into(),
        resolution: format!(
            "{} {}",
            settings.num(1),
            match settings.units {
                Units::Mm => "mm",
                Units::Inch => "inch",
            }
        ),
        coincident_drills,
    })
}
fn name(prefix: char, value: &str) -> String {
    let mut out = prefix.to_string();
    for byte in value.bytes() {
        write!(out, "{byte:02x}").unwrap();
    }
    out
}
fn escape(s: &str) -> Result<String> {
    ensure!(s.chars().all(|c|matches!(c,'\t'|'\n'|'\r'|' '..='\u{d7ff}'|'\u{e000}'..='\u{fffd}'|'\u{10000}'..='\u{10ffff}')),"Illegal XML character");
    Ok(s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\t', "&#9;")
        .replace('\r', "&#13;")
        .replace('\n', "&#10;"))
}
impl Settings {
    fn scale(self) -> i64 {
        10_i64.pow(self.precision.into())
    }
    // Picometres, signed nearest with exact half ticks rounded away from zero.
    fn ticks(self, pm: i128) -> Result<i64> {
        let unit = match self.units {
            Units::Mm => 1_000_000_000,
            Units::Inch => 25_400_000_000,
        };
        i64::try_from((pm * i128::from(self.scale()) + pm.signum() * unit / 2) / unit)
            .context("Dimension outside review range")
    }
    fn native(self, x: i64) -> Result<i64> {
        self.ticks(i128::from(x) * 2540)
    }
    fn num(self, n: i64) -> String {
        let sign = if n < 0 { "-" } else { "" };
        let x = n.abs();
        let scale = self.scale();
        format!(
            "{sign}{}.{:0width$}",
            x / scale,
            x % scale,
            width = self.precision.into()
        )
    }
    fn size(self, x: i64) -> Result<i64> {
        ensure!(
            (1..=10_000_000_000).contains(&x),
            "Dimension outside review range"
        );
        let q = self.native(x)?;
        ensure!(q > 0, "Invalid or collapsed dimension. Increase precision");
        Ok(q)
    }
    fn xy(self, p: Point) -> String {
        format!(r#"x="{}" y="{}""#, self.num(p.x), self.num(p.y))
    }
    fn polygon(self, points: &[Point]) -> String {
        let mut s = format!("<Polygon><PolyBegin {}/>", self.xy(points[0]));
        for p in points[1..].iter().chain(&points[..1]) {
            write!(s, "<PolyStepSegment {}/>", self.xy(*p)).unwrap();
        }
        s + "</Polygon>"
    }
    fn shape(self, p: &FootprintPad, swap: bool) -> Result<(String, i64, i64)> {
        ensure!(
            p.valid_apertures() && matches!((p.layer_mask, p.drill), (1 | 2, 0) | (3, 1..)),
            "Invalid land span, aperture or drill on pin {}",
            p.number
        );
        let (mut w, mut h) = (self.size(p.width)?, self.size(p.height)?);
        ensure!(
            p.frame.offset == Point::default()
                && (p.shape == PadShape::Circle || p.frame.rotation.is_multiple_of(90_000_000)),
            "Unsupported eccentric or oblique pin {}",
            p.number
        );
        if swap ^ (p.frame.rotation % 180_000_000 == 90_000_000) {
            std::mem::swap(&mut w, &mut h)
        }
        let (width, height) = (self.num(w), self.num(h));
        let xml = match p.shape {
            PadShape::Circle => {
                ensure!(p.width == p.height, "Noncircular round pad");
                format!(r#"<Circle diameter="{width}"/>"#)
            }
            PadShape::Rectangle => format!(r#"<RectCenter width="{width}" height="{height}"/>"#),
            PadShape::RoundedRectangle => {
                let radius = p.corner_radius.map_or_else(
                    || self.ticks(i128::from(p.width.min(p.height)) * 635),
                    |r| self.size(r),
                )?;
                ensure!(
                    radius > 0 && 2 * radius <= w.min(h),
                    "Collapsed or oversized rounded corner. Increase precision"
                );
                format!(
                    r#"<RectRound width="{width}" height="{height}" radius="{}" upperRight="true" lowerRight="true" lowerLeft="true" upperLeft="true"/>"#,
                    self.num(radius)
                )
            }
            PadShape::Obround => bail!("Unsupported obround pin {}", p.number),
        };
        Ok((xml, w, h))
    }
}
#[derive(Default)]
struct Grid {
    points: HashMap<Point, Point>,
    drills: HashSet<Point>,
    coincident: usize,
}
impl Grid {
    fn point(&mut self, g: Settings, p: Point) -> Result<Point> {
        ensure!(
            p.x.unsigned_abs() <= 10_000_000_000 && p.y.unsigned_abs() <= 10_000_000_000,
            "Coordinate outside review range"
        );
        let q = Point::new(g.native(p.x)?, g.native(p.y)?);
        ensure!(
            self.points.insert(q, p).is_none_or(|old| old == p),
            "Distinct locations would coincide. Increase precision"
        );
        Ok(q)
    }
}
const TOL: &str = r#"tolPlus="0" tolMinus="0""#;
fn header(s: &ProjectState, g: Settings, layers: &[String; 2]) -> Result<String> {
    let stack = s.pcb.board.stackup();
    let units = match g.units {
        Units::Mm => "MILLIMETER",
        Units::Inch => "INCH",
    };
    let [top, bottom] = layers;
    let step = name('B', &s.pcb.id.to_string());
    let rev = s.pcb.revision;
    let version = env!("CARGO_PKG_VERSION");
    let mut xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<IPC-2581 xmlns="http://webstds.ipc.org/2581" revision="A">
<Content roleRef="Sender"><FunctionMode mode="DESIGN" level="1" comment="{SCOPE} {CONVENTIONS}"/>
<StepRef name="{step}"/><LayerRef name="{top}"/><LayerRef name="Core"/><LayerRef name="{bottom}"/><LayerRef name="Drills"/></Content>
<LogisticHeader><Role id="Sender" roleFunction="SENDER"/><Enterprise id="Unknown" code="UNKNOWN"/><Person name="Unspecified" enterpriseRef="Unknown" roleRef="Sender"/></LogisticHeader>
<HistoryRecord number="1" origination="1970-01-01T00:00:00Z" lastChange="1970-01-01T00:00:00Z" software="copperfold">
<FileRevision fileRevisionId="{rev}" comment="PCB document revision"><SoftwarePackage name="copperfold" vendor="Copperfold" revision="{version}"><Certification certificationStatus="ALPHA"/></SoftwarePackage></FileRevision></HistoryRecord>
<Ecad name="{step}"><CadHeader units="{units}"/><CadData>
<Layer name="{top}" layerFunction="SIGNAL" side="TOP" polarity="POSITIVE"/>
<Layer name="Core" layerFunction="DIELBASE" side="INTERNAL" polarity="POSITIVE"/>
<Layer name="{bottom}" layerFunction="SIGNAL" side="BOTTOM" polarity="POSITIVE"/>
<Layer name="Drills" layerFunction="DRILL" side="ALL" polarity="POSITIVE"><Span fromLayer="{top}" toLayer="{bottom}"/></Layer>
"#
    );
    let mut total = 0;
    let mut rows = String::new();
    for (layer, mat, um) in [
        (top.as_str(), "Copper", stack[0].copper_um),
        ("Core", stack[0].material.as_str(), stack[0].dielectric_um),
        (bottom.as_str(), "Copper", stack[1].copper_um),
    ] {
        let size = g.ticks(i128::from(um.nm()) * 1_000)?;
        ensure!(size > 0, "Collapsed layer thickness. Increase precision");
        total += size;
        writeln!(
            rows,
            r#"<StackupLayer layerOrGroupRef="{layer}" materialType="{}" thickness="{}"/>"#,
            escape(mat)?,
            g.num(size)
        )?;
    }
    let thickness = g.num(total);
    writeln!(
        xml,
        r#"<Stackup overallThickness="{thickness}" {TOL} whereMeasured="OTHER"><StackupGroup name="Board" thickness="{thickness}" {TOL}>{rows}</StackupGroup></Stackup>
<Step name="{step}"><Datum x="0" y="0"/>"#
    )?;
    Ok(xml)
}
fn package(g: Settings, fp: &eda_model::Footprint, key: &str) -> Result<String> {
    ensure!(
        !fp.pads.is_empty()
            && fp.holes.is_empty()
            && !fp.details.mounting_hole
            && fp.details.slots.is_empty()
            && fp.details.copper.is_empty(),
        "Unsupported hole, slot, copper or empty package {}",
        fp.name
    );
    let mut numbers = HashSet::new();
    let mut ids = HashSet::from([Id::nil()]);
    let mut grid = Grid::default();
    let mut pins = String::new();
    let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    for p in &fp.pads {
        ensure!(
            !p.number.trim().is_empty() && numbers.insert(&p.number) && ids.insert(p.id),
            "Ambiguous pin in {}",
            fp.name
        );
        let q = grid.point(g, p.position)?;
        let (shape, w, h) = g.shape(p, false)?;
        x0 = x0.min(q.x - (w + 1) / 2);
        y0 = y0.min(q.y - (h + 1) / 2);
        x1 = x1.max(q.x + (w + 1) / 2);
        y1 = y1.max(q.y + (h + 1) / 2);
        let kind = if p.drill > 0 { "THRU" } else { "SURFACE" };
        writeln!(
            pins,
            r#"<Pin number="{}" type="{kind}"><Location {}/>{shape}</Pin>"#,
            name('P', &p.number),
            g.xy(q)
        )?;
    }
    let outline = g.polygon(&[
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ]);
    Ok(format!(
        r#"<Package name="{key}" type="OTHER"><Outline>{outline}<LineDesc lineEnd="ROUND" lineWidth="0"/></Outline>{pins}</Package>"#
    ))
}
#[derive(Default)]
struct Features {
    grid: Grid,
    foils: [String; 2],
    holes: String,
}
impl Features {
    fn land(&mut self, mask: u64, via: bool, net: &str, body: &str) -> Result<()> {
        let usage = if via { "VIA" } else { "TERMINATION" };
        for (i, xml) in self.foils.iter_mut().enumerate() {
            if mask & (1 << i) != 0 {
                writeln!(
                    xml,
                    r#"<Set{net} padUsage="{usage}"><Pad>{body}</Pad></Set>"#
                )?;
            }
        }
        Ok(())
    }
    fn drill(
        &mut self,
        g: Settings,
        net: &str,
        id: Id,
        q: Point,
        diameter: i64,
        land: i64,
    ) -> Result<()> {
        let d = g.size(diameter)?;
        ensure!(d < land, "Collapsed annular ring at {id}");
        if !self.grid.drills.insert(q) {
            self.grid.coincident += 1
        }
        writeln!(
            self.holes,
            r#"<Set{net}><Hole name="H{}" diameter="{}" platingStatus="PLATED" plusTol="0" minusTol="0" {}/></Set>"#,
            id.simple(),
            g.num(d),
            g.xy(q)
        )?;
        Ok(())
    }
}
fn pin_ref(designator: &str, pin: &str) -> String {
    format!(
        r#"<PinRef componentRef="{}" pin="{}"/>"#,
        name('C', designator),
        name('P', pin)
    )
}
fn encode(s: &ProjectState, g: Settings) -> Result<(String, usize)> {
    ensure!((3..=6).contains(&g.precision), "Choose 3–6 decimal places");
    let p = &s.pcb;
    let b = &p.board;
    ensure!(
        s.output_job.variant_id.is_none(),
        "Select the base design in the output job"
    );
    ensure!(
        b.copper_layers == 2 && p.valid_stack(),
        "Requires a valid two-layer stack and through spans"
    );
    ensure!(
        b.mounting_holes.is_empty(),
        "Board mounting holes unsupported"
    );
    ensure!(
        b.pours.polygons.is_empty()
            && b.fixed_copper.is_empty()
            && b.placement.inner.is_empty()
            && !b
                .graphics
                .iter()
                .any(|o| o.material == eda_model::pcb::GraphicMaterial::Copper),
        "Unsupported pours, fixed copper, custom lands or copper graphics"
    );
    for o in &b.primitives {
        ensure!(
            o.aperture() || o.keepout() || (o.annotation() && o.layers() == 0),
            "Unsupported primitive {:?} {}",
            o.kind,
            o.id
        )
    }
    let stack = b.stackup();
    ensure!(
        stack.iter().all(|r| r.plane.is_none()
            && r.via_types
                .iter()
                .all(|v| v.lands_um.is_empty() && !v.micro)),
        "Planes, laser processes and custom via lands unsupported"
    );
    let layers = [name('L', &stack[0].name), name('L', &stack[1].name)];
    let mut xml = header(s, g, &layers)?;
    let mut features = Features::default();
    let outline = b
        .outline
        .iter()
        .map(|&v| features.grid.point(g, v))
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        crate::board_shape::valid_outline(&b.outline)
            && crate::board_shape::valid_outline(&outline),
        "Invalid or collapsed board outline"
    );
    writeln!(xml, "<Profile>{}</Profile>", g.polygon(&outline))?;
    let mut ids = HashSet::from([Id::nil()]);
    let mut net_names = HashSet::new();
    let mut nets = HashMap::new();
    let mut membership = HashMap::new();
    for n in &p.nets {
        ensure!(
            ids.insert(n.id)
                && !n.name.trim().is_empty()
                && net_names.insert(&n.name)
                && !n.member_pad_ids.is_empty(),
            "Duplicate, empty or pinless net {}",
            n.name
        );
        nets.insert(n.id, format!(r#" net="{}""#, name('N', &n.name)));
        for &id in &n.member_pad_ids {
            ensure!(
                membership.insert(id, n.id).is_none(),
                "Repeated pad membership {id}"
            )
        }
    }
    let net_attr = |id: &Id| nets.get(id).context("Missing net reference");
    let mut pads = HashMap::new();
    for a in &p.pads {
        ensure!(
            ids.insert(a.id)
                && pads
                    .insert((a.component_id, a.footprint_pad_id), a)
                    .is_none()
                && membership.remove(&a.id) == a.net_id,
            "Inconsistent membership or duplicate pad {}",
            a.id
        );
    }
    ensure!(membership.is_empty(), "Net references missing pad");
    let mut packages = HashMap::new();
    for f in &s.footprints.footprints {
        ensure!(
            !f.id.is_nil() && packages.insert(f.id, f).is_none(),
            "Ambiguous footprint {}",
            f.id
        )
    }
    let mut used = HashSet::new();
    let mut refs = HashSet::new();
    let mut sources = HashSet::new();
    let mut pins = HashMap::new();
    let mut components = String::new();
    let mut origins = Grid::default();
    for c in &p.components {
        ensure!(
            ids.insert(c.id)
                && !c.designator.trim().is_empty()
                && refs.insert(c.designator.to_lowercase())
                && !c.source_component_id.is_nil()
                && sources.insert(c.source_component_id)
                && c.rotation.cardinal(),
            "Invalid component, rotation or duplicate reference {}",
            c.designator
        );
        let f = packages.get(&c.footprint_id).context("Missing footprint")?;
        let key = format!("F{}_{}", f.id.simple(), &name('F', &f.name)[1..]);
        if used.insert(f.id) {
            writeln!(xml, "{}", package(g, f, &key)?)?;
        }
        let pos = origins.point(g, c.position)?;
        let mount = if f.pads.iter().all(|l| l.drill > 0) {
            "THMT"
        } else if f.pads.iter().all(|l| l.drill == 0) {
            "SMT"
        } else {
            "OTHER"
        };
        writeln!(
            components,
            r#"<Component refDes="{}" packageRef="{key}" part="{}" layerRef="{}" mountType="{mount}"><Xform rotation="{}" mirror="{}"/><Location {}/></Component>"#,
            name('C', &c.designator),
            c.source_component_id,
            layers[usize::from(c.bottom)],
            c.rotation,
            c.bottom,
            g.xy(pos)
        )?;
        for l in &f.pads {
            let a = pads
                .remove(&(c.id, l.id))
                .context("Missing component pad")?;
            ensure!(a.number == l.number, "Conflicting pin on {}", c.designator);
            let net = a
                .net_id
                .as_ref()
                .map(net_attr)
                .transpose()?
                .map_or("", String::as_str);
            let local = crate::geometry::rotate(l.position, c.rotation, c.bottom);
            let q = features.grid.point(
                g,
                Point::new(c.position.x + local.x, c.position.y + local.y),
            )?;
            let (shape, w, h) =
                g.shape(l, matches!(c.rotation.micro(), 90_000_000 | 270_000_000))?;
            let mask = if c.bottom && l.layer_mask != 3 {
                3 - l.layer_mask
            } else {
                l.layer_mask
            };
            let pin = pin_ref(&c.designator, &l.number);
            features.land(
                mask,
                false,
                net,
                &format!("<Location {}/>{shape}{pin}", g.xy(q)),
            )?;
            pins.insert(a.id, pin);
            if l.drill > 0 {
                features.drill(g, net, a.id, q, l.drill, w.min(h))?
            }
        }
    }
    ensure!(pads.is_empty(), "Dangling board pad");
    xml += &components;
    for n in &p.nets {
        write!(xml, r#"<LogicalNet name="{}">"#, name('N', &n.name))?;
        for id in &n.member_pad_ids {
            xml += &pins[id];
        }
        writeln!(xml, "</LogicalNet>")?;
    }
    for v in &p.vias {
        ensure!(
            ids.insert(v.id) && v.layer_mask == 3 && !b.laser(v),
            "Invalid or unsupported via {}",
            v.id
        );
        let net = net_attr(&v.net_id)?;
        let q = features.grid.point(g, v.position)?;
        let d = g.size(v.diameter)?;
        features.drill(g, net, v.id, q, v.drill, d)?;
        features.land(
            3,
            true,
            net,
            &format!(
                r#"<Location {}/><Circle diameter="{}"/>"#,
                g.xy(q),
                g.num(d)
            ),
        )?;
    }
    // Route endpoints can already terminate inside a land slightly off-center.
    // Check distinct route vertices separately from distinct lands and drills.
    let mut vertices = Grid::default();
    for t in &p.tracks {
        ensure!(
            ids.insert(t.id) && t.vertices.len() >= 2,
            "Invalid track {}",
            t.id
        );
        let net = net_attr(&t.net_id)?;
        let width = g.num(g.size(t.width)?);
        let mut a = vertices.point(g, t.vertices[0])?;
        for &pt in &t.vertices[1..] {
            let end = vertices.point(g, pt).with_context(|| {
                format!(
                    "Track {} has indistinguishable vertices. Choose metric 6 or revise geometry",
                    t.id
                )
            })?;
            ensure!(a != end, "Collapsed track {}", t.id);
            writeln!(
                features.foils[usize::from(t.layer.bit() == 2)],
                r#"<Set{net}><Features><Line startX="{}" startY="{}" endX="{}" endY="{}"><LineDesc lineEnd="ROUND" lineWidth="{width}"/></Line></Features></Set>"#,
                g.num(a.x),
                g.num(a.y),
                g.num(end.x),
                g.num(end.y)
            )?;
            a = end;
        }
    }
    for (layer, body) in layers
        .iter()
        .map(String::as_str)
        .chain(["Drills"])
        .zip(features.foils.into_iter().chain([features.holes]))
    {
        if !body.is_empty() {
            writeln!(
                xml,
                r#"<LayerFeature layerRef="{layer}">{body}</LayerFeature>"#
            )?
        }
    }
    Ok((
        xml + "</Step></CadData></Ecad></IPC-2581>\n",
        features.grid.coincident,
    ))
}
