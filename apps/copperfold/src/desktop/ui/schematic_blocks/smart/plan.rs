use super::*;
use eda_engine::bus;
use eda_model::schematic::{PortDirection as Io, PortFacing, SheetSymbol, SymbolText};

pub(super) const LIMIT: usize = 1 << 20;
#[derive(Clone, Debug)]
pub(in super::super) struct Row {
    pub name: String,
    pub point: Option<Point>,
    pub io: Io,
    pub side: Option<usize>,
}
impl Row {
    pub fn plain(name: String) -> Self {
        Self {
            name,
            point: None,
            io: Io::Unspecified,
            side: None,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum Kind {
    Parts,
    Wires,
    Junctions,
    Buses,
    Labels,
    Power,
    Directives,
    Masks,
    Ports,
    Entries,
    Text,
    Frame,
    Graphics,
    Plain,
}
impl Kind {
    pub fn title(self) -> &'static str {
        use Kind::*;
        match self {
            Parts => "Part",
            Wires => "Wire",
            Junctions => "Junction",
            Buses => "Bus / entry",
            Labels => "Net Label",
            Power => "Power Port",
            Directives => "Directive",
            Masks => "Compile Mask",
            Ports => "Port",
            Entries => "Sheet Entry",
            Text => "Text String",
            Frame => "Text Frame",
            Graphics => "Drawing",
            Plain => "Plain Text",
        }
    }
    pub fn item(item: &Item) -> Self {
        match item {
            Item::Text(t) if t.table().is_none() => {
                if t.frame().is_some() {
                    Self::Frame
                } else {
                    Self::Text
                }
            }
            _ => Self::Graphics,
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Output {
    Original,
    Label,
    Port,
    Entry,
    All,
    PortWire,
    LabelWire,
    Text,
    Frame,
}
impl Output {
    pub fn wire(self) -> bool {
        matches!(self, Self::All | Self::PortWire | Self::LabelWire)
    }
    pub fn port(self) -> bool {
        matches!(self, Self::All | Self::PortWire | Self::Port)
    }
    pub fn label(self) -> bool {
        matches!(self, Self::All | Self::LabelWire | Self::Label)
    }
    pub fn text(self) -> bool {
        matches!(self, Self::Text | Self::Frame)
    }
    pub fn title(self) -> &'static str {
        use Output::*;
        match self {
            Original => "Themselves",
            Label => "Net Labels",
            Port => "Ports",
            Entry => "Sheet Entries",
            All => "Ports, Wires and Net Labels",
            PortWire => "Ports and Wires",
            LabelWire => "Net Labels and Wires",
            Text => "Text Strings",
            Frame => "Text Frame",
        }
    }
}
#[derive(Default, Clone)]
pub(super) struct Array {
    pub enabled: bool,
    pub cols: String,
    pub rows: String,
    pub x: String,
    pub y: String,
    pub order: usize,
    pub step: String,
    pub strip: bool,
}
pub(super) struct Options {
    pub output: Output,
    pub alpha: bool,
    pub pitch: String,
    pub signal: usize,
    pub port_size: usize,
    pub io: usize,
    pub length: String,
    pub same: bool,
    pub side: usize,
    pub frame: usize,
    pub ratio: String,
    pub array: Array,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            output: Output::Original,
            alpha: false,
            pitch: "1".into(),
            signal: 0,
            port_size: 0,
            io: 0,
            length: "500mil".into(),
            same: false,
            side: 0,
            frame: 0,
            ratio: "1.5".into(),
            array: Array {
                cols: "1".into(),
                rows: "1".into(),
                x: "100mil".into(),
                y: "100mil".into(),
                step: "1".into(),
                ..Default::default()
            },
        }
    }
}
pub(super) const BIG: &str = "Choose at most 4096 generated objects";
const RANGE: &str = "Position or spacing is out of range";
fn count(n: usize, k: usize) -> Result<usize, String> {
    n.checked_mul(k)
        .filter(|&m| (1..=MAX_OBJECTS).contains(&m))
        .ok_or(BIG.into())
}
fn offset(p: Point, x: i128, y: i128) -> Result<Point, String> {
    let axis = |base: i64, d: i128| {
        i64::try_from(i128::from(base) + d)
            .ok()
            .filter(|v| v.unsigned_abs() < (1 << 40))
            .ok_or(RANGE.to_string())
    };
    Ok(Point::new(axis(p.x, x)?, axis(p.y, y)?))
}
fn suffix(s: &str) -> Result<(&str, u64, usize), String> {
    let base = s.trim_end_matches(|c: char| c.is_ascii_digit());
    let tail = &s[base.len()..];
    Ok((
        base,
        tail.parse()
            .map_err(|_| format!("Expected one final decimal suffix on {}", brief(s)))?,
        tail.len(),
    ))
}
pub(super) fn brief(s: &str) -> String {
    s.chars().take(80).collect()
}
fn increment(s: &str, n: i128, strip: bool) -> Result<String, String> {
    let (base, v, width) = suffix(s)?;
    let value = u64::try_from(i128::from(v) + n)
        .map_err(|_| "Increment produces a negative or oversized suffix")?;
    let width = if strip { 0 } else { width };
    Ok(format!("{base}{value:0width$}"))
}
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let mut a = a.as_bytes();
    let mut b = b.as_bytes();
    while !a.is_empty() && !b.is_empty() {
        if a[0].is_ascii_digit() && b[0].is_ascii_digit() {
            let run = |s: &[u8]| s.iter().take_while(|v| v.is_ascii_digit()).count();
            let (na, nb) = (run(a), run(b));
            let x = &a[..na];
            let y = &b[..nb];
            let x = &x[x.iter().take_while(|&&v| v == b'0').count()..];
            let y = &y[y.iter().take_while(|&&v| v == b'0').count()..];
            let order = (x.len(), x).cmp(&(y.len(), y));
            if !order.is_eq() {
                return order;
            }
            a = &a[na..];
            b = &b[nb..]
        } else {
            let order = a[0].to_ascii_lowercase().cmp(&b[0].to_ascii_lowercase());
            if !order.is_eq() {
                return order;
            }
            a = &a[1..];
            b = &b[1..]
        }
    }
    a.len().cmp(&b.len())
}
fn signals(rows: Vec<Row>, mode: usize) -> Result<Vec<Row>, String> {
    if mode == 0 {
        return Ok(rows);
    }
    if matches!(mode, 2 | 3) {
        let mut values = vec![];
        let first = &rows[0];
        let (base, _, _) = suffix(&first.name)?;
        for r in &rows {
            let (prefix, n, _) = suffix(&r.name)?;
            if prefix != base
                || format!("{n}") != r.name[prefix.len()..]
                || r.io != first.io
                || r.side != first.side
            {
                return Err(
                    "Group one unambiguous series without padding, mixed sides or I/O".into(),
                );
            }
            values.push(n)
        }
        values.sort_unstable();
        if values.len() < 2 || values.windows(2).any(|w| w[0].checked_add(1) != Some(w[1])) {
            return Err("Group needs at least two consecutive, unique indices".into());
        }
        if mode == 3 {
            values.reverse()
        }
        let name = format!("{base}[{}..{}]", values[0], values.last().unwrap());
        bus::parse(&name).ok_or("Invalid bus name or range")?;
        return Ok(vec![Row {
            name,
            ..first.clone()
        }]);
    }
    let mut result = vec![];
    let mut bytes = 0;
    for r in rows {
        let b = bus::parse(&r.name)
            .filter(|b| b.harness.is_none())
            .ok_or_else(|| format!("Expected bus declaration like D[7..0] · {}", brief(&r.name)))?;
        if mode == 4 {
            result.push(Row {
                name: format!("{}[{}..{}]", b.base, b.last, b.first),
                ..r
            });
            continue;
        }
        let n = b.first.abs_diff(b.last) + 1;
        if result.len() + n as usize > MAX_OBJECTS {
            return Err(BIG.into());
        }
        for i in 0..n {
            let v = if b.first > b.last {
                b.first - i
            } else {
                b.first + i
            };
            bytes += b.base.len() + 10;
            if bytes > LIMIT {
                return Err("Expanded names exceed 1 MiB".into());
            }
            result.push(Row {
                name: format!("{}{v}", b.base),
                point: None,
                io: r.io,
                side: r.side,
            })
        }
    }
    Ok(result)
}
pub(in super::super) struct Plan {
    pub set: PasteSet,
    pub art: Vec<Item>,
    pub anchor: Point,
    pub names: Vec<String>,
    pub summary: String,
    pub edge: Option<usize>,
    pitch: Option<i64>,
}
struct Layout {
    cols: usize,
    rows: usize,
    x: i64,
    y: i64,
    step: Option<i64>,
    vertical: bool,
    strip: bool,
}
impl Array {
    fn layout(&self, mils: bool) -> Result<Layout, String> {
        let mut v = Layout {
            cols: 1,
            rows: 1,
            x: 0,
            y: 0,
            step: None,
            vertical: false,
            strip: false,
        };
        if self.enabled {
            let number = |s: &str| {
                s.trim()
                    .parse::<usize>()
                    .map_err(|_| "Enter positive row and column counts")
            };
            v.cols = number(&self.cols)?;
            v.rows = number(&self.rows)?;
            count(v.cols, v.rows)?;
            v.x = schematic_length(&self.x, mils).ok_or("Enter a valid column spacing")?;
            v.y = schematic_length(&self.y, mils).ok_or("Enter a valid row spacing")?;
            if v.x == 0 && v.cols > 1 || v.y == 0 && v.rows > 1 {
                return Err("Repeated axes need nonzero spacing".into());
            }
            if self.order != 0 {
                v.step = Some(
                    self.step
                        .trim()
                        .parse()
                        .map_err(|_| "Enter a signed integer increment")?,
                );
                v.vertical = self.order == 2;
                v.strip = self.strip;
            }
        }
        Ok(v)
    }
}
pub(super) struct Target<'a> {
    pub state: &'a ProjectState,
    pub parent: Option<&'a SheetSymbol>,
    pub grid: i64,
    pub mils: bool,
    pub reset: bool,
}
impl Plan {
    pub fn new(project: Id) -> Self {
        Self {
            set: PasteSet {
                project,
                blocks: vec![],
                parent: None,
                terminals: vec![],
            },
            art: vec![],
            anchor: Point::default(),
            names: vec![],
            summary: String::new(),
            edge: None,
            pitch: None,
        }
    }
    fn count(&self) -> usize {
        self.set.blocks.iter().map(Block::count).sum::<usize>()
            + self.set.terminals.len()
            + self.art.len()
    }
    fn convert(
        &mut self,
        mut rows: Vec<Row>,
        opt: &Options,
        target: &Target<'_>,
    ) -> Result<(), String> {
        let output = opt.output;
        if rows.is_empty() {
            return Err("Select source rows".into());
        }
        let page = &target.state.schematic.sheets[0];
        rows.sort_by_key(|r| r.point.map(|p| (p.y, p.x)));
        if opt.alpha {
            rows.sort_by(|a, b| natural(&a.name, &b.name));
        }
        if output == Output::Frame {
            let value = rows
                .into_iter()
                .map(|r| r.name)
                .collect::<Vec<_>>()
                .join("\n");
            self.art
                .push(Item::Text(annotation(value, Point::default(), opt)?));
            return Ok(());
        }
        if !output.text() {
            rows = signals(rows, opt.signal)?;
            if opt.signal == 1 {
                let mut expanded = HashSet::new();
                if rows
                    .iter()
                    .any(|r| !expanded.insert(target.state.manifest.signal_key(&r.name)))
                {
                    return Err("Bus expansions overlap · choose distinct ranges".into());
                }
            }
        }
        let per = if output.wire() {
            if output == Output::All { 3 } else { 2 }
        } else {
            1
        };
        count(rows.len(), per)?;
        let length = if output.wire() {
            schematic_length(&opt.length, target.mils)
                .filter(|n| *n > 0)
                .ok_or("Wire length must be positive")?
        } else {
            0
        };
        let base = rows[0].point;
        let pitch = if base.is_none() || opt.alpha || output == Output::Entry {
            let multiples = opt
                .pitch
                .trim()
                .parse::<i64>()
                .ok()
                .filter(|&n| n > 0)
                .ok_or("Pitch must be a positive number of grid intervals")?;
            let pitch = target.grid.checked_mul(multiples).ok_or(RANGE)?;
            self.pitch = Some(pitch);
            pitch
        } else {
            target.grid
        };
        let mut block = Block::blank(self.set.project);
        let width =
            |s: &str| ((s.chars().count() as f64 * 1.6 + 3.) * NATIVE_PER_MM as f64).ceil() as i64;
        let widest = rows.iter().map(|r| width(&r.name)).max().unwrap();
        let mut per_side = [0; 4];
        for (i, r) in rows.into_iter().enumerate() {
            let mut point = if !opt.alpha
                && output != Output::Entry
                && let Some((p, b)) = r.point.zip(base)
            {
                offset(p, -i128::from(b.x), -i128::from(b.y))?
            } else {
                offset(Point::default(), 0, i as i128 * i128::from(pitch))?
            };
            if output.text() {
                self.art.push(Item::Text(annotation(r.name, point, opt)?));
                continue;
            }
            let name = r.name;
            let exact = target.state.manifest.exact_names();
            if !eda_model::schematic::valid_signal(&name, exact)
                || name.trim() != name && !exact
                || name.contains('\t')
                || name.starts_with('@')
                || (!exact && name.contains(['[', ']']) && bus::parse(&name).is_none())
            {
                return Err(format!("Invalid or unsupported signal · {}", brief(&name)));
            }
            if output.wire() && !exact && bus::indexed(&name) {
                return Err("Expand the bus before adding scalar wires".into());
            }
            if output == Output::Entry {
                let sym = target
                    .parent
                    .ok_or("Select one destination sheet symbol before Smart Paste")?;
                let dim = sym.dimensions();
                let side = if opt.same {
                    opt.side
                } else {
                    r.side.unwrap_or(0)
                };
                self.edge.get_or_insert(side);
                self.set.parent = Some(sym.id);
                per_side[side] += 1;
                let d = pitch
                    .checked_mul(per_side[side] - 1)
                    .and_then(|n| n.checked_add(target.grid))
                    .ok_or(RANGE)?;
                if d >= if side < 2 { dim.y } else { dim.x } {
                    return Err("Sheet symbol too small for this spacing".into());
                }
                let (x, y) = match side {
                    0 => (0, d),
                    1 => (dim.x, d),
                    2 => (d, 0),
                    _ => (d, dim.y),
                };
                point = offset(sym.position, x.into(), y.into())?;
                if i == 0 {
                    self.anchor = point
                }
            }
            if output.port() || output == Output::Entry {
                let io = match opt.io {
                    1 => Io::Unspecified,
                    2 => Io::Input,
                    3 => Io::Output,
                    4 => Io::Bidirectional,
                    _ => r.io,
                };
                let length = if output.port() {
                    match opt.port_size {
                        1 => Some(widest),
                        2 => Some(width(&name)),
                        _ => None,
                    }
                } else {
                    None
                };
                self.set.terminals.push(SheetTerminal {
                    off_sheet: false,
                    hidden_reference: false,
                    id: Id::new_v4(),
                    name: name.clone(),
                    position: point,
                    io,
                    length,
                    facing: if output.port() {
                        PortFacing::Right
                    } else {
                        PortFacing::Auto
                    },
                });
            }
            let end = offset(point, length.into(), 0)?;
            if output.wire() {
                block.wires.push(eda_model::Wire {
                    id: Id::new_v4(),
                    sheet_id: page.id,
                    vertices: vec![point, end],
                    width_um: None,
                    color: None,
                });
            }
            if output.label() {
                block.labels.push(eda_model::NetLabel {
                    id: Id::new_v4(),
                    name,
                    position: end,
                    sheet_id: page.id,
                    style: Default::default(),
                    global: false,
                    power: None,
                    color: None,
                })
            }
        }
        if block.count() > 0 {
            self.set.blocks.push(block)
        }
        Ok(())
    }
}
fn annotation(value: String, position: Point, opt: &Options) -> Result<SymbolText, String> {
    let frame = opt.output == Output::Frame;
    let mut item = drawing::default_text(frame);
    item.position = position;
    if frame && opt.frame != 0 {
        let lines = value.split('\n').count() as f64;
        let cols = value
            .split('\n')
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(1) as f64;
        let mut w = cols * 850000. + 1_000_000.;
        let mut h = lines * 1_280_000. + 1_000_000.;
        if opt.frame == 2 {
            let ratio = opt
                .ratio
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.)
                .ok_or("Enter a positive aspect ratio")?;
            w = w.max(h * ratio);
            h = w / ratio;
        }
        item.sheet
            .as_mut()
            .unwrap()
            .frame
            .as_mut()
            .unwrap()
            .outline
            .end = Point::new(w.ceil() as i64, h.ceil() as i64);
    }
    item.value = value;
    if !item.valid_note() {
        return Err("Invalid text, frame size or frame text over 65536 bytes".into());
    }
    Ok(item)
}
impl Draft {
    pub(super) fn compatible(&self, output: Output) -> Result<(), &'static str> {
        if self.chosen.is_empty() {
            return Err("Select at least one clipboard type");
        }
        for k in &self.chosen {
            match (k, output) {
                (Kind::Entries | Kind::Ports, Output::Original) => {
                    return Err("Choose a conversion for interface terminals");
                }
                (Kind::Plain, Output::Original) => {
                    return Err("Choose a destination type for plain text");
                }
                (_, Output::Original)
                | (Kind::Plain, _)
                | (Kind::Labels | Kind::Ports | Kind::Entries, _) => (),
                (Kind::Text | Kind::Frame, _) if output.text() => (),
                _ => return Err("Deselect incompatible types or choose Themselves"),
            }
        }
        Ok(())
    }
    pub(super) fn plan(&self, target: &Target<'_>) -> Result<Plan, String> {
        let opt = &self.opt;
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        self.compatible(opt.output)?;
        let mut p = Plan::new(target.state.manifest.id);
        let mut rows = vec![];
        if self.chosen.contains(&Kind::Plain) {
            if self
                .external
                .split_terminator('\n')
                .take(MAX_OBJECTS + 1)
                .count()
                > MAX_OBJECTS
            {
                if opt.output == Output::Frame && !opt.alpha {
                    let value = self
                        .external
                        .strip_suffix('\n')
                        .unwrap_or(&self.external)
                        .to_owned();
                    p.art
                        .push(Item::Text(annotation(value, Point::default(), opt)?));
                    return p.repeat(opt, target);
                }
                return Err(BIG.into());
            }
            rows = self
                .external
                .split_terminator('\n')
                .map(|s| Row::plain(s.into()))
                .collect();
        } else {
            if let Some(mut b) = self.native.block.clone() {
                for k in [
                    Kind::Parts,
                    Kind::Wires,
                    Kind::Junctions,
                    Kind::Buses,
                    Kind::Masks,
                    Kind::Directives,
                ] {
                    if !self.chosen.contains(&k) {
                        match k {
                            Kind::Parts => {
                                b.components.clear();
                                b.bindings.clear()
                            }
                            Kind::Wires => b.wires.clear(),
                            Kind::Buses => b.buses.clear(),
                            Kind::Masks => b.masks.clear(),
                            Kind::Junctions => b.junctions.clear(),
                            Kind::Directives => b.directives.clear(),
                            _ => (),
                        }
                    }
                }
                b.labels.retain(|l| {
                    self.chosen.contains(&if l.power.is_some() {
                        Kind::Power
                    } else {
                        Kind::Labels
                    })
                });
                if opt.output == Output::Original && b.count() > 0 {
                    for d in &b.directives {
                        if let eda_model::directives::Kind::Set(v) = &d.kind
                            && let Some(id) = v.target
                            && !b.wires.iter().any(|w| w.id == id)
                            && !b.labels.iter().any(|l| l.id == id)
                            && !b.buses.iter().any(|l| l.id == id)
                        {
                            return Err("Include the directive target".into());
                        }
                    }
                    p.anchor = self.native.at.or_else(|| b.anchor()).unwrap();
                    p.set.blocks.push(b)
                } else {
                    rows.extend(b.labels.into_iter().map(|l| Row {
                        name: l.name,
                        point: Some(l.position),
                        io: Io::Unspecified,
                        side: None,
                    }))
                }
            }
            for (kind, r) in &self.native.terms {
                if self.chosen.contains(kind) {
                    rows.push(r.clone())
                }
            }
            for item in &self.native.art {
                if self.chosen.contains(&Kind::item(item)) {
                    if opt.output == Output::Original {
                        p.art.push(item.clone());
                        p.anchor = self.native.at.unwrap_or_default()
                    } else if let Item::Text(t) = item {
                        rows.push(Row {
                            name: t.value.clone(),
                            point: Some(t.position),
                            io: Io::Unspecified,
                            side: None,
                        });
                    }
                }
            }
        }
        if opt.output != Output::Original {
            p.convert(rows, opt, target)?
        }
        p.repeat(opt, target)
    }
}
impl Plan {
    fn repeat(self, opt: &Options, target: &Target<'_>) -> Result<Self, String> {
        let a = opt.array.layout(target.mils)?;
        let copies = count(a.rows, a.cols)?;
        let total = count(self.count(), copies)?;
        let bytes = self
            .set
            .blocks
            .iter()
            .map(|b| serde_json::to_vec(b).map_or(LIMIT + 1, |v| v.len()))
            .sum::<usize>()
            + self
                .art
                .iter()
                .map(|item| match item {
                    Item::Text(t) => t.value.len(),
                    Item::Figure(g) => g
                        .image
                        .as_ref()
                        .and_then(|i| i.data.as_ref())
                        .map_or(0, |d| d.len()),
                })
                .sum::<usize>()
            + self
                .set
                .terminals
                .iter()
                .map(|t| t.name.len())
                .sum::<usize>();
        // Keep repeated payloads below the desktop session IPC frame limit.
        if copies > 1 && bytes.saturating_mul(copies) >= 256 * LIMIT {
            return Err("Array exceeds the 256 MiB project session limit".into());
        }
        let mut out = Self::new(self.set.project);
        out.anchor = self.anchor;
        out.edge = self.edge;
        out.set.parent = self.set.parent;
        let mut names = HashSet::new();
        let mut repeated = false;
        let mut points = HashSet::new();
        let page = &target.state.schematic.sheets[0];
        let terminals = if let Some(parent) = self.set.parent {
            &target
                .parent
                .filter(|s| s.id == parent)
                .ok_or("Destination changed")?
                .entries
        } else {
            &page.ports
        };
        let mut interfaces: HashSet<_> = terminals
            .iter()
            .map(|t| target.state.manifest.signal_key(&t.name))
            .collect();
        let mut had_parts = false;
        let mut eligible = false;
        let mut low = Point::default();
        let mut high = low;
        for row in 0..a.rows {
            for col in 0..a.cols {
                let dx = col as i128 * i128::from(a.x);
                let dy = -(row as i128) * i128::from(a.y);
                let delta = offset(Point::default(), dx, dy)?;
                low.x = low.x.min(delta.x);
                high.x = high.x.max(delta.x);
                low.y = low.y.min(delta.y);
                high.y = high.y.max(delta.y);
                let index = if a.vertical {
                    col * a.rows + row
                } else {
                    row * a.cols + col
                };
                let change = |name: &mut String| -> Result<(), String> {
                    if let Some(step) = a.step {
                        *name = increment(name, i128::from(step) * index as i128, a.strip)?
                    }
                    Ok(())
                };
                let mut list = vec![];
                for mut b in self.set.blocks.clone() {
                    for c in &mut b.components {
                        had_parts = true;
                        if target.reset {
                            c.designator = format!(
                                "{}?",
                                c.designator
                                    .trim_end_matches(|v: char| v.is_ascii_digit() || v == '?')
                            )
                        } else {
                            change(&mut c.designator)?
                        }
                        list.push(c.designator.clone());
                    }
                    for l in &mut b.labels {
                        change(&mut l.name)?;
                        eligible = true;
                        if !opt.output.port() {
                            list.push(l.name.clone())
                        }
                    }
                    b.transform(
                        Transform {
                            anchor: Point::default(),
                            destination: delta,
                            rotation: 0,
                        },
                        target.state,
                    )
                    .map_err(|e| e.to_string())?;
                    for l in &b.labels {
                        if !points.insert(l.position) && copies > 1 {
                            return Err("Array places labels at the same position".into());
                        }
                    }
                    out.set.blocks.push(b);
                }
                for mut t in self.set.terminals.clone() {
                    change(&mut t.name)?;
                    eligible = true;
                    if !interfaces.insert(target.state.manifest.signal_key(&t.name)) {
                        return Err(format!("Duplicate terminal name · {}", brief(&t.name)));
                    }
                    t.position = offset(t.position, dx, dy)?;
                    if !points.insert(t.position) {
                        return Err("Coincident terminals or labels".into());
                    }
                    if let Some(sym) = target.parent.filter(|_| out.edge.is_some()) {
                        let d = sym.dimensions();
                        let x = t.position.x - sym.position.x;
                        let y = t.position.y - sym.position.y;
                        if !(0..=d.x).contains(&x)
                            || !(0..=d.y).contains(&y)
                            || !(x == 0 || x == d.x || y == 0 || y == d.y)
                        {
                            return Err("Array does not fit the symbol edges".into());
                        }
                    }
                    list.push(t.name.clone());
                    out.set.terminals.push(t);
                }
                for mut item in self.art.clone() {
                    if let Item::Text(t) = &mut item {
                        if t.frame().is_none() {
                            change(&mut t.value)?;
                            eligible = true;
                        }
                        list.push(t.value.clone())
                    }
                    item.transform(Point::default(), delta, 0, [false; 2])
                        .ok_or(RANGE)?;
                    if !item.valid() {
                        return Err(RANGE.into());
                    }
                    out.art.push(item)
                }
                for name in list {
                    repeated |= !names.insert(target.state.manifest.signal_key(&name));
                    out.names.push(name)
                }
            }
        }
        if a.step.is_some() && !eligible && !had_parts {
            return Err("Use None for objects without incrementable identifiers".into());
        }
        let fmt = |d| selection::width_mm(d);
        let order = if let Some(pitch) = self.pitch {
            format!(
                "{} · {} mm pitch",
                if opt.alpha {
                    "Alpha-Numeric"
                } else {
                    "By Location"
                },
                fmt(pitch)
            )
        } else if opt.output == Output::Frame {
            "Single frame".into()
        } else {
            "Original spacing".into()
        };
        out.summary = format!(
            "{} · {total} object{} · {order}",
            opt.output.title(),
            if total == 1 { "" } else { "s" }
        );
        if copies > 1 {
            out.summary += &format!(
                " · {} × {} · origins X {}…{} Y {}…{} mm",
                a.cols,
                a.rows,
                fmt(low.x),
                fmt(high.x),
                fmt(low.y),
                fmt(high.y)
            );
        }
        if had_parts {
            out.summary += if target.reset {
                " · Reset to ? overrides increment"
            } else {
                " · Retained designators may need annotation"
            }
        }
        if repeated
            || out.set.blocks.iter().any(|b| {
                b.labels.iter().any(|l| {
                    target.state.schematic.labels.iter().any(|m| {
                        m.sheet_id == page.id
                            && target.state.manifest.signal_key(&m.name)
                                == target.state.manifest.signal_key(&l.name)
                    })
                })
            })
        {
            out.summary += " · Repeated names may share nets"
        }
        Ok(out)
    }
}
