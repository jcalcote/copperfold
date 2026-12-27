//! Flat addressable objects. A missing field has no value, including for <>.
use super::*;
use eda_model::{
    Point, Schematic,
    pcb::{CopperKind, Zone},
    primitive::Kind,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Length(i64),
    /// Millionths, e.g. microdegrees.
    Number(i64),
    Bool(bool),
}
impl Value {
    pub fn edit_text(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Bool(b) => b.to_string(),
            Self::Length(n) => decimal(i128::from(*n) * 254, 8),
            Self::Number(n) => decimal(i128::from(*n), 6),
        }
    }
}
fn decimal(n: i128, digits: usize) -> String {
    let scale = 10i128.pow(digits as u32);
    format!(
        "{}{}.{:0digits$}",
        if n < 0 { "-" } else { "" },
        n.abs() / scale,
        n.abs() % scale
    )
    .trim_end_matches('0')
    .trim_end_matches('.')
    .to_string()
}

#[derive(Clone, Debug)]
pub struct Row {
    pub kind: &'static str,
    pub fields: Vec<(&'static str, Value)>,
    pub spans: Vec<String>,
    pub test: [bool; 4],
}
impl Row {
    pub fn new(kind: &'static str, at: Option<Point>) -> Self {
        let mut r = Self {
            kind,
            fields: Vec::with_capacity(14),
            spans: vec![],
            test: [false; 4],
        };
        r.text("ObjectKind", kind);
        if let Some(p) = at {
            r.length("X", p.x);
            r.length("Y", p.y)
        }
        r
    }
    pub fn get(&self, k: &str) -> Option<&Value> {
        self.fields
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(k))
            .map(|(_, v)| v)
    }
    pub fn text(&mut self, k: &'static str, v: impl Into<String>) {
        self.fields.push((k, Value::Text(v.into())))
    }
    pub fn length(&mut self, k: &'static str, n: i64) {
        self.fields.push((k, Value::Length(n)))
    }
    pub fn flag(&mut self, k: &'static str, b: bool) {
        self.fields.push((k, Value::Bool(b)))
    }
    pub fn number(&mut self, k: &'static str, n: f64) {
        self.fields
            .push((k, Value::Number((n * 1e6).round() as i64)))
    }
    pub fn land(&mut self, p: &eda_model::FootprintPad, rotation: f64) {
        self.length("Width", p.width);
        self.length("Height", p.height);
        self.length("HoleDiameter", p.drill);
        self.number("Rotation", rotation);
        self.text("Shape", format!("{:?}", p.shape));
        self.flag("Custom", p.custom.is_some());
    }
    fn path(kind: &'static str, points: &[Point]) -> Self {
        let mut r = Self::new(kind, points.first().copied());
        r.number("Vertices", points.len() as f64);
        let length: f64 = points
            .windows(2)
            .map(|p| (p[0].x.abs_diff(p[1].x) as f64).hypot(p[0].y.abs_diff(p[1].y) as f64))
            .sum();
        r.length("Length", length.round() as i64);
        r
    }
}

pub fn visit(
    s: &ProjectState,
    sch: &Schematic,
    doc: Id,
    selected: Option<&HashSet<Id>>,
    mut emit: impl FnMut(Id, Row),
) -> Result<(), String> {
    let mut add = |id, mut r: Row| {
        if let Some(set) = selected {
            r.flag("Selected", set.contains(&id))
        }
        emit(id, r)
    };
    let footprints: HashMap<_, _> = s
        .footprints
        .footprints
        .iter()
        .map(|f| (f.id, &f.name))
        .collect();
    let footprint = |r: &mut Row, id| {
        if let Some(&f) = footprints.get(&id) {
            r.text("Footprint", f);
            r.text("FootprintId", id.to_string())
        }
    };
    if doc != s.pcb.id {
        let pages: HashMap<_, _> = sch
            .sheets
            .iter()
            .filter(|p| sch.file_id(p) == doc)
            .map(|p| (p.id, p))
            .collect();
        if pages.is_empty() && doc != sch.id {
            return Err("Choose a schematic or PCB document".into());
        }
        let mut sheet = |page, id, mut r: Row| {
            if let Some(p) = pages.get(&page) {
                r.text("Sheet", &p.name);
                r.text("SheetId", p.id.to_string());
                add(id, r)
            }
        };
        let symbols: HashMap<_, _> = s.symbols.symbols.iter().map(|f| (f.id, f)).collect();
        for c in &sch.components {
            let mut r = Row::new("Part", Some(c.position));
            let mut name = c.designator.clone();
            if let Some(sym) = symbols.get(&c.symbol_id) {
                r.text("Symbol", &sym.name);
                r.text("SymbolId", sym.id.to_string());
                name = sym.part_designator(&name);
            }
            r.text("Name", &name);
            r.text("Designator", name);
            r.text("Owner", &c.designator);
            r.text("OwnerId", c.physical_id().to_string());
            r.text("Value", &c.value);
            r.text(
                "Comment",
                c.part_options.comment.as_deref().unwrap_or(&c.value),
            );
            r.flag("Locked", c.part_options.locked);
            r.flag("Jumper", c.part_options.jumper);
            if let Some(id) = c.footprint_id {
                footprint(&mut r, id)
            }
            r.number("Rotation", c.rotation.into());
            r.flag("Mirrored", c.mirrored);
            sheet(c.sheet_id, c.id, r)
        }
        for page in pages.values() {
            for p in &page.ports {
                let mut r = Row::new("Port", Some(p.position));
                r.text("Name", &p.name);
                r.text("IO", format!("{:?}", p.io));
                sheet(page.id, p.id, r)
            }
            for sym in &page.symbols {
                let mut r = Row::new("Sheet Symbol", Some(sym.position));
                if let Some(child) = sch.sheets.iter().find(|p| p.id == sym.child) {
                    r.text("Name", &child.name)
                }
                let size = sym.dimensions();
                r.length("Width", size.x);
                r.length("Height", size.y);
                sheet(page.id, sym.id, r);
                for e in &sym.entries {
                    let mut r = Row::new("Sheet Entry", Some(e.position));
                    r.text("Name", &e.name);
                    r.text("IO", format!("{:?}", e.io));
                    sheet(page.id, e.id, r)
                }
            }
            for d in &page.directives {
                let mut r = Row::new(d.name(), Some(d.origin()));
                r.flag("Locked", d.locked);
                if let Some(src) = &d.source {
                    r.text("Source", src)
                }
                match &d.kind {
                    eda_model::directives::Kind::Set(p) => r.text("Name", &p.caption),
                    eda_model::directives::Kind::Blanket(b) => r.flag("Collapsed", b.collapsed),
                }
                sheet(page.id, d.id, r)
            }
            for m in &page.masks {
                let mut r = Row::new("Compile Mask", Some(m.start));
                r.flag("Locked", m.locked);
                r.flag("Collapsed", m.collapsed);
                r.length("Width", um(m.width_um));
                sheet(page.id, m.id, r)
            }
            for b in &page.buses {
                let mut r = Row::path(if b.entry { "Bus Entry" } else { "Bus" }, &b.vertices);
                r.length("Width", um(b.width_um));
                sheet(page.id, b.id, r)
            }
        }
        for w in &sch.wires {
            let mut r = Row::path("Wire", &w.vertices);
            if let Some(n) = w.width_um {
                r.length("Width", um(n.into()))
            }
            sheet(w.sheet_id, w.id, r)
        }
        for j in &sch.junctions {
            sheet(j.sheet_id, j.id, Row::new("Junction", Some(j.position)))
        }
        for l in &sch.labels {
            let mut r = Row::new(l.kind(), Some(l.position));
            r.text("Name", &l.name);
            sheet(l.sheet_id, l.id, r)
        }
        return Ok(());
    }
    let pcb = &s.pcb;
    let b = &pcb.board;
    let nets: HashMap<_, _> = pcb.nets.iter().map(|n| (n.id, &n.name)).collect();
    let comps: HashMap<_, _> = pcb.components.iter().map(|c| (c.id, c)).collect();
    let lands: HashMap<_, _> = s
        .footprints
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .map(|p| (p.id, p))
        .collect();
    let values: HashMap<_, _> = sch
        .components
        .iter()
        .map(|c| (c.physical_id(), &c.value))
        .collect();
    let layers: Vec<_> = b
        .layers()
        .into_iter()
        .map(|l| (l.bit(), b.title(l)))
        .collect();
    let mut board = |id, mut r: Row, net: Option<Id>, mask| {
        if let Some(net) = net
            && let Some(&name) = nets.get(&net)
        {
            r.text("Net", name);
            r.text("NetId", net.to_string())
        }
        let expanded = b.expand(mask);
        if expanded != 0 {
            for (bit, name) in &layers {
                if bit & expanded != 0 {
                    r.spans.push(name.clone())
                }
            }
            let name = if let [single] = r.spans.as_slice() {
                single.as_str()
            } else {
                "Multi-Layer"
            };
            r.text("Layer", name.to_owned());
            r.text("LayerId", mask.to_string())
        }
        add(id, r)
    };
    for c in &pcb.components {
        let mut r = Row::new("Component", Some(c.position));
        r.text("Name", &c.designator);
        r.text("Designator", &c.designator);
        r.flag("Jumper", c.connections.discrete);
        r.flag("Locked", b.placement.locked.contains(&c.id));
        footprint(&mut r, c.footprint_id);
        let value = values.get(&c.source_component_id).copied();
        if let Some(v) = c.connections.comment.as_ref().or(value) {
            r.text("Comment", v)
        }
        if let Some(v) = value.or(c.connections.comment.as_ref()) {
            r.text("Value", v)
        }
        r.number("Rotation", c.rotation.degrees());
        board(c.id, r, None, if c.bottom { 2 } else { 1 })
    }
    for p in &pcb.pads {
        let (Some(c), Some(l)) = (comps.get(&p.component_id), lands.get(&p.footprint_pad_id))
        else {
            continue;
        };
        let delta = crate::geometry::rotate(l.position, c.rotation, c.bottom);
        let mut r = Row::new(
            "Pad",
            Some(Point::new(c.position.x + delta.x, c.position.y + delta.y)),
        );
        r.text("Owner", &c.designator);
        r.text("OwnerId", c.id.to_string());
        r.text("Name", &p.number);
        r.land(l, l.frame.angle(c.rotation, c.bottom));
        r.test = p.testpoints;
        let m = l.layer_mask;
        board(
            p.id,
            r,
            p.net_id,
            if c.bottom {
                ((m & 1) << 1) | ((m & 2) >> 1)
            } else {
                m
            },
        )
    }
    for v in &pcb.vias {
        let mut r = Row::new("Via", Some(v.position));
        r.length("HoleDiameter", v.drill);
        r.length("Diameter", v.diameter);
        r.flag("Locked", v.locked);
        r.test = v.testpoints;
        r.flag("TentedTop", v.tented[0]);
        r.flag("TentedBottom", v.tented[1]);
        board(v.id, r, Some(v.net_id), v.layer_mask)
    }
    for t in &pcb.tracks {
        let mut r = Row::path("Track", &t.vertices);
        r.length("Width", t.width);
        r.flag("Locked", t.locked);
        board(t.id, r, Some(t.net_id), t.layer.bit())
    }
    for h in &b.mounting_holes {
        let mut r = Row::new("Mounting Hole", Some(h.position));
        r.length("HoleDiameter", h.diameter);
        board(h.id, r, None, 3)
    }
    for f in &b.fixed_copper {
        let kind = match f.kind {
            CopperKind::Fill => "Fill",
            CopperKind::Region => "Region",
            CopperKind::Teardrop => "Teardrop",
        };
        let mut r = Row::new(kind, f.vertices.first().copied());
        r.flag("Locked", f.locked);
        board(f.id, r, f.net_id, f.layer.bit())
    }
    for z in &b.pours.polygons {
        if z.shelved {
            continue;
        }
        let mut r = Row::new("Polygon", z.outline.first().copied());
        r.flag("Locked", z.locked);
        r.text("Name", &z.name);
        r.length("Width", z.width);
        r.length("Clearance", z.clearance);
        r.length("Gap", z.gap);
        r.number("Priority", z.priority.into());
        let (title, net) = match z.zone {
            Zone::Pour(id) => ("Pour", Some(id)),
            Zone::Cutout => ("Cutout", None),
            Zone::Keepout => ("Keepout", None),
        };
        r.text("Pour", title);
        board(z.id, r, net, z.layer.bit())
    }
    for p in &b.primitives {
        let kind = match p.kind {
            Kind::Pad => "Pad",
            Kind::Via => "Via",
            Kind::Line => "Track",
            Kind::Arc => "Arc",
            Kind::Cutout => "Cutout",
            Kind::Slot => "Slot",
            Kind::Mask => "Mask",
            Kind::Paste => "Paste",
            Kind::Text => "String",
            Kind::Dimension => "Dimension",
            _ => "Keepout",
        };
        let mut r = Row::new(kind, p.points.first().copied());
        r.flag("Locked", p.locked);
        if matches!(p.kind, Kind::Pad | Kind::Via) {
            r.length("HoleDiameter", p.drill)
        }
        if p.kind == Kind::Text {
            r.text("Name", p.lettering())
        }
        if p.width > 0 {
            r.length(
                if p.kind == Kind::Via {
                    "Diameter"
                } else {
                    "Width"
                },
                p.width,
            )
        }
        if p.height > 0 {
            r.length("Height", p.height)
        }
        if matches!(p.kind, Kind::Pad | Kind::Text) {
            r.number("Rotation", p.rotation.into())
        }
        if p.layers() == 0 {
            r.text("Layer", eda_model::captions::layer(p.face, false))
        }
        board(p.id, r, p.net_id, p.layers())
    }
    Ok(())
}

fn um(n: u32) -> i64 {
    (i64::from(n) * 50_000 + 63) / 127
}
