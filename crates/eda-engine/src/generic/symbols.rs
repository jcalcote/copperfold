use super::*;
use eda_model::schematic::{SymbolText, TextAnchor};
use std::borrow::Cow;

pub fn has_modes(f: &Family) -> bool {
    matches!(
        f.glyph,
        "r" | "ntc"
            | "ptc"
            | "ldr"
            | "pot"
            | "mov"
            | "polar"
            | "fuse"
            | "switch"
            | "button"
            | "dpdt"
            | "dip4"
            | "relay8"
            | "spdt"
            | "relay"
            | "and"
            | "nand"
            | "or"
            | "nor"
            | "xor"
            | "xnor"
            | "not"
            | "buffer"
            | "tri"
            | "schmitt"
    )
}

// The original three library keys predate the corrected terminal drawings.
// Recognize only the exact former templates. A similarly shaped local symbol
// must still go through the normal geometry guard.
pub(super) fn prior_stock(symbol: &Symbol, f: &Family) -> bool {
    static FORMER: std::sync::OnceLock<std::collections::HashMap<&str, Symbol>> =
        std::sync::OnceLock::new();
    if !matches!(f.key, "triac" | "opto" | "tri") {
        return false;
    }
    let stock = FORMER.get_or_init(|| {
        ["triac", "opto", "tri"]
            .into_iter()
            .map(|key| {
                let f = family(key).unwrap();
                let boxed = Family { glyph: "box", ..*f };
                let mut former = if key == "tri" { f } else { &boxed }
                    .part(f.packages)
                    .unwrap()
                    .symbol;
                if key == "tri" {
                    // Before 92d36bb the ANSI ring and end of the OE lead were two
                    // drawing steps lower. Its electrical endpoint did not change.
                    for p in &mut former.artwork[1].vertices {
                        p.y += 200_000;
                    }
                    former.artwork[2].vertices[1].y += 200_000;
                }
                (key, former)
            })
            .collect()
    });
    stock.get(f.key).is_some_and(|former| {
        symbol.id == former.id
            && matches_origin(symbol, former)
            && if has_modes(f) {
                same_mode_geometry(symbol, former)
            } else {
                same_geometry(symbol, former)
            }
    })
}

fn same_mode_geometry(symbol: &Symbol, s: &Symbol) -> bool {
    symbol.unit == s.unit
        && symbol.pins == s.pins
        && symbol.annotations == s.annotations
        && symbol.pin_name_offset == s.pin_name_offset
        && symbol
            .artwork
            .iter()
            .map(|g| (&g.vertices, g.width))
            .eq(s.artwork.iter().map(|g| (&g.vertices, g.width)))
}

pub(super) fn same_geometry(a: &Symbol, b: &Symbol) -> bool {
    a.pins == b.pins
        && a.artwork == b.artwork
        && a.annotations == b.annotations
        && a.unit == b.unit
        && a.pin_name_offset == b.pin_name_offset
}

pub(super) fn current_key(f: &Family) -> String {
    format!("{}:terminals", f.key)
}

pub(super) fn use_current_key(symbol: &mut Symbol, f: &Family) {
    let key = current_key(f);
    symbol.id = id("symbol", &key, 0);
    symbol.import.as_mut().unwrap().device_key.clone_from(&key);
    draw(symbol, f, &key, f.pins.split_whitespace().count());
}

/// Compare to the generated source, independent of the active display mode.
/// Appearance edits may recolor or fill a stroke without moving its vertices.
pub fn supports_modes(symbol: &Symbol) -> bool {
    let Some(f) = family_of(symbol).filter(|f| has_modes(f)) else {
        return false;
    };
    static STOCK: std::sync::OnceLock<std::collections::HashMap<Id, Symbol>> =
        std::sync::OnceLock::new();
    let stock = STOCK.get_or_init(|| {
        let mut stock = std::collections::HashMap::new();
        for f in ALL.iter().filter(|f| has_modes(f)) {
            let mut s = f.draft().part().unwrap().symbol;
            if f.key == "tri" {
                stock.insert(s.id, s.clone());
                use_current_key(&mut s, f);
            }
            stock.insert(s.id, s);
        }
        stock
    });
    prior_stock(symbol, f)
        || stock
            .get(&symbol.id)
            .is_some_and(|s| matches_origin(symbol, s) && same_mode_geometry(symbol, s))
}

/// Only replace display primitives. A library definition with different pin
/// anchors cannot use this template, even if it advertises the same family.
pub fn display_symbol(symbol: &Symbol, iec: bool) -> Cow<'_, Symbol> {
    let Some(f) = family_of(symbol).filter(|f| has_modes(f)) else {
        return Cow::Borrowed(symbol);
    };
    // Standard project artwork is already the ANSI representation for these.
    if !iec
        && !matches!(
            f.glyph,
            "polar" | "fuse" | "relay" | "dpdt" | "dip4" | "relay8"
        )
    {
        return Cow::Borrowed(symbol);
    }
    if !supports_modes(symbol) {
        return Cow::Borrowed(symbol);
    }
    let key = format!("{}.{}", f.key, if iec { "iec" } else { "ansi" });
    let mut d = Drawing {
        key: &key,
        iec,
        lines: vec![],
        ends: vec![],
        text: vec![],
    };
    let mut offset = None;
    if d.device(f, symbol.pins.len(), &[]) {
        offset = Some(180_000)
    }
    if !d
        .ends
        .iter()
        .map(|(p, _)| point(*p))
        .eq(symbol.pins.iter().map(|p| p.position))
    {
        return Cow::Borrowed(symbol);
    }
    for (a, b) in std::mem::take(&mut d.ends) {
        d.line(&[a, b]);
    }
    // Both generators append one lead per pin, in numbered order. The
    // bodies may differ in stroke count (e.g. relay winding vs rectangle).
    let pins = symbol.pins.len();
    let (source, leads) = symbol.artwork.split_at(symbol.artwork.len() - pins);
    let body_len = d.lines.len() - pins;
    let (body, new_leads) = d.lines.split_at_mut(body_len);
    for (old, new) in leads.iter().zip(new_leads) {
        new.ink = old.ink;
    }
    let uniform = source.first().filter(|g| {
        g.ink.local
            && source
                .iter()
                .all(|s| s.ink.local && s.ink.line == g.ink.line)
    });
    let same_count = body.len() == source.len();
    for (i, new) in body.iter_mut().enumerate() {
        // Match unchanged marks first, then the corresponding contour.
        let matching = source
            .iter()
            .find(|old| old.vertices == new.vertices)
            .or_else(|| {
                if new.ink.background {
                    source.first()
                } else if same_count {
                    source.get(i)
                } else {
                    None
                }
            });
        if let Some(old) = matching.filter(|old| old.ink.local)
            && (!old.filled || old.vertices == new.vertices || new.ink.background)
        {
            new.ink = old.ink;
            new.filled = old.filled;
            continue;
        }
        // Never turn a replacement open stroke into a filled polygon.
        if let Some(style) = matching.filter(|g| g.ink.local).or(uniform) {
            new.ink.local = true;
            new.ink.line = style.ink.line;
        }
    }
    Cow::Owned(Symbol {
        display: Default::default(),
        view: None,
        artwork: d.lines,
        annotations: d.text,
        pin_name_offset: offset,
        ..symbol.clone()
    })
}
use eda_model::schematic::{ElectricalType as E, SymbolStroke};
type XY = (i64, i64);
fn point((x, y): XY) -> Point {
    Point::new(x * 100_000, y * 100_000)
}
struct Drawing<'a> {
    key: &'a str,
    iec: bool,
    text: Vec<SymbolText>,
    lines: Vec<SymbolStroke>,
    ends: Vec<(XY, XY)>,
}
impl Drawing<'_> {
    fn label(&mut self, value: &str, pos: XY, height: i64) {
        self.text.push(SymbolText {
            sheet: None,
            value: value.into(),
            position: point(pos),
            height: height * 100_000,
            rotation: 0,
            horizontal: TextAnchor::Center,
            vertical: TextAnchor::Center,
            bold: false,
            italic: false,
            spans: vec![],
        });
    }
    fn line(&mut self, pts: &[XY]) {
        self.stroke(pts.iter().copied().map(point).collect());
    }
    fn stroke(&mut self, vertices: Vec<Point>) {
        self.lines.push(SymbolStroke {
            id: id("stroke", self.key, self.lines.len()),
            ink: Default::default(),
            vertices,
            width: 80_000,
            filled: false,
        })
    }
    fn body(&mut self, pts: &[XY]) {
        self.filled_path(pts.iter().copied().map(point).collect());
    }
    fn filled_path(&mut self, vertices: Vec<Point>) {
        self.stroke(vertices);
        let l = self.lines.last_mut().unwrap();
        l.filled = true;
        l.ink.background = true;
    }
    fn pair(&mut self, x: i64) {
        self.ends = vec![((-20, 0), (-x, 0)), ((20, 0), (x, 0))];
    }
    fn ring(&mut self, x: i64, y: i64, r: i64) {
        // Fixed-point unit circle keeps sub-grid bubbles round on every platform.
        let vertices = (0..32)
            .chain([0])
            .map(|i| {
                let angle = std::f64::consts::TAU * f64::from(i) / 32.;
                let radius = (r * 100_000) as f64;
                Point::new(
                    x * 100_000 + (radius * angle.cos()).round() as i64,
                    y * 100_000 + (radius * angle.sin()).round() as i64,
                )
            })
            .collect();
        self.stroke(vertices);
    }
    fn resistor(&mut self) {
        if self.iec {
            self.line(&[(-10, -3), (10, -3), (10, 3), (-10, 3), (-10, -3)]);
            return;
        }
        self.line(&[
            (-10, 0),
            (-8, -3),
            (-4, 3),
            (0, -3),
            (4, 3),
            (8, -3),
            (10, 0),
        ])
    }
    fn plus(&mut self, x: i64, y: i64) {
        self.line(&[(x - 2, y), (x + 2, y)]);
        self.line(&[(x, y - 2), (x, y + 2)]);
    }
    fn semicircle(center: i64, radius: i64) -> impl Iterator<Item = XY> {
        const STEPS: i32 = 32;
        (0..=STEPS).map(move |i| {
            let angle = std::f64::consts::PI * f64::from(i) / f64::from(STEPS);
            let along = center - (radius as f64 * angle.cos()).round() as i64;
            let rise = (radius as f64 * angle.sin()).round() as i64;
            (along, rise)
        })
    }
    fn wave(&mut self, radius: i64) {
        let upper = Self::semicircle(-radius, radius).map(|(x, y)| Point::new(x, -y));
        let lower = Self::semicircle(radius, radius)
            .skip(1)
            .map(|(x, y)| Point::new(x, y));
        self.stroke(upper.chain(lower).collect());
    }
    // Keep each turn separate so the cusp does not acquire a long miter join.
    fn winding(&mut self, radius: i64, orient: impl Fn(i64, i64) -> Point) {
        for center in [-3 * radius, -radius, radius, 3 * radius] {
            self.stroke(
                Self::semicircle(center, radius)
                    .map(|(x, y)| orient(x, y))
                    .collect(),
            );
        }
    }
    fn relay_coil(&mut self, left: i64, top: i64, right: i64) {
        let bottom = top + 10;
        if self.iec {
            self.line(&[
                (left, top),
                (right, top),
                (right, bottom),
                (left, bottom),
                (left, top),
            ]);
        } else {
            let x = left + 9;
            for y in [top, bottom] {
                self.line(&[(left, y), (x, y)]);
            }
            let center = point((x, top + 5));
            self.winding(125_000, |y, rise| Point::new(center.x + rise, center.y + y));
        }
    }
    // The straight edges run from x = -15 to 0 on a 30-unit high body.
    // Two mirrored circular arcs leave those edges horizontally. For AND,
    // the tip is one radius away, so both halves share a center.
    fn gate_body(&mut self, tip: i64, exclusive: bool) {
        let reach = tip as f64;
        let radius = (reach * reach + 15. * 15.) / 30.;
        let sweep = reach.atan2(radius - 15.);
        let mut outline = vec![point((-15, -15))];
        for i in 0..=32 {
            let angle = sweep * f64::from(i) / 32.;
            outline.push(Point::new(
                (radius * angle.sin() * 100_000.).round() as i64,
                ((radius * (1. - angle.cos()) - 15.) * 100_000.).round() as i64,
            ));
        }
        for i in (0..outline.len() - 1).rev() {
            let p = outline[i];
            outline.push(Point::new(p.x, -p.y));
        }
        if tip == 15 {
            outline.push(outline[0]);
        } else {
            outline.extend(Self::gate_back(0).skip(1));
        }
        self.filled_path(outline);
        if exclusive {
            self.stroke(Self::gate_back(-3).collect());
        }
    }

    fn gate_back(offset: i64) -> impl Iterator<Item = Point> {
        // Circle through (-15, ±15) and the input contacts (-12, ±10).
        // Half-unit steps put a vertex exactly at each contact.
        let cx = -103. / 3.;
        let r2 = (cx + 15.) * (cx + 15.) + 225.;
        (-30..=30).rev().map(move |i| {
            let y = f64::from(i) / 2.;
            let x = cx + (r2 - y * y).sqrt();
            Point::new(
                (x * 100_000.).round() as i64 + offset * 100_000,
                i64::from(i) * 50_000,
            )
        })
    }
    fn device(&mut self, f: &Family, n: usize, names: &[String]) -> bool {
        let g = f.glyph;
        self.pair(10);
        match g {
            "r" | "ntc" | "ptc" | "ldr" | "pot" | "mov" => {
                self.resistor();
                match g {
                    "pot" => {
                        self.ends.insert(1, ((0, -20), (0, -5)));
                        self.line(&[(-2, -8), (0, -5), (2, -8)]);
                    }
                    "ntc" | "ptc" | "mov" => {
                        self.line(&[(-9, 6), (-6, 6), (7, -6)]);
                        if g == "ptc" {
                            self.plus(-6, -7)
                        } else if g == "ntc" {
                            self.line(&[(-8, -7), (-4, -7)])
                        }
                    }
                    "ldr" => {
                        self.ring(0, 0, 11);
                        for x in [-7, -2] {
                            self.line(&[(x - 6, -16), (x, -10)]);
                            self.line(&[(x - 3, -10), (x, -10), (x, -13)])
                        }
                    }
                    _ => {}
                }
            }
            "cap" | "polar" | "cell" | "xtal" => {
                self.pair(2);
                self.line(&[(-2, -7), (-2, 7)]);
                let h = if matches!(g, "cell" | "battery") {
                    4
                } else {
                    7
                };
                if g == "polar" && !self.iec {
                    self.line(&[(4, -7), (3, -5), (2, -2), (2, 0), (2, 2), (3, 5), (4, 7)]);
                } else {
                    self.line(&[(2, -h), (2, h)]);
                }
                if g == "xtal" {
                    self.line(&[(-1, -5), (1, -5), (1, 5), (-1, 5), (-1, -5)])
                }
                if matches!(g, "polar" | "battery" | "cell") {
                    self.plus(-6, -6)
                }
            }
            "coil" | "core" => {
                self.winding(250_000, |x, rise| Point::new(x, -rise));
                if g == "core" {
                    self.line(&[(-10, -6), (10, -6)])
                }
            }
            "fuse" | "bead" | "jumper" => {
                if g == "fuse" && !self.iec {
                    self.wave(500_000);
                } else {
                    self.line(&[(-10, 0), (10, 0)]);
                    self.line(&[(-8, -3), (8, -3), (8, 3), (-8, 3), (-8, -3)]);
                }
                if f.key == "poly" {
                    self.line(&[(-10, 7), (-7, 7), (7, -7), (10, -7)]);
                }
            }
            "photo" if f.key == "phototransistor" => {
                // The physical contacts remain emitter 1 at right, collector 2 at left.
                self.pair(9);
                self.ends.reverse();
                self.line(&[(-9, 0), (-3, 7)]);
                self.line(&[(3, 7), (9, 0)]);
                self.line(&[(-7, 7), (7, 7)]);
                self.line(&[(4, 1), (9, 0), (8, 5)]);
                for x in [-4, 1] {
                    self.line(&[(x - 5, 17), (x, 10)]);
                    self.line(&[(x - 3, 11), (x, 10), (x, 13)])
                }
            }
            "opto" => {
                // Keep the original DIP4 anchors. The internal drawing identifies
                // the terminals, so leave name text off the routed leads.
                self.ends = vec![
                    ((-30, -10), (-14, -10)),
                    ((-30, 0), (-14, 0)),
                    ((30, 0), (14, 0)),
                    ((30, -10), (14, -10)),
                ];
                self.body(&[(-14, -14), (14, -14), (14, 4), (-14, 4), (-14, -14)]);
                self.line(&[(-14, -10), (-8, -10), (-8, -8)]);
                self.line(&[(-11, -8), (-5, -8), (-8, -2), (-11, -8)]);
                self.line(&[(-11, -2), (-5, -2)]);
                self.line(&[(-8, -2), (-8, 0), (-14, 0)]);
                for y in [-9, -5] {
                    self.line(&[(-3, y), (1, y + 3)]);
                    self.line(&[(-1, y + 3), (1, y + 3), (0, y + 1)]);
                }
                self.line(&[(4, -9), (4, -1)]);
                self.line(&[(4, -6), (10, -10), (14, -10)]);
                self.line(&[(4, -4), (10, 0), (14, 0)]);
                self.line(&[(6, -1), (10, 0), (8, -3), (6, -1)]);
                self.lines.last_mut().unwrap().filled = true;
            }
            "triac" => {
                // Pin order MT1, MT2, G. The gate branches from the MT1 bar.
                self.pair(5);
                self.ends.reverse();
                self.ends.push(((10, 20), (10, 10)));
                for sign in [-1, 1] {
                    let x = sign * 5;
                    self.line(&[(x, -10), (x, 10)]);
                    self.line(&[(x, 0), (x, sign * 10), (-x, sign * 5), (x, 0)]);
                    self.lines.last_mut().unwrap().filled = true;
                }
                self.line(&[(5, 5), (10, 10)]);
            }
            "diode" | "led" | "photo" | "schottky" | "tunnel" | "zener" | "varactor" => {
                self.pair(5);
                self.ends.reverse();
                self.line(&[(-5, -6), (5, 0), (-5, 6), (-5, -6)]);
                self.line(&[(5, -6), (5, 6)]);
                if g == "schottky" {
                    self.line(&[(2, -4), (2, -6), (5, -6)]);
                    self.line(&[(5, 6), (8, 6), (8, 4)]);
                } else if g == "tunnel" {
                    self.line(&[(2, -6), (5, -6)]);
                    self.line(&[(5, 6), (2, 6)]);
                } else if g == "zener" {
                    self.line(&[(2, -7), (5, -6)]);
                    self.line(&[(5, 6), (8, 7)]);
                }
                if g == "varactor" {
                    self.line(&[(7, -6), (7, 6)])
                }
                if matches!(g, "led" | "photo") {
                    for x in [0, 5] {
                        self.line(&[(x, -6), (x + 5, -11)]);
                        if g == "led" {
                            self.line(&[(x + 2, -11), (x + 5, -11), (x + 5, -8)])
                        } else {
                            self.line(&[(x, -9), (x, -6), (x + 3, -6)])
                        }
                    }
                }
            }
            "tvs" if f.key == "tvsbi" => {
                self.pair(10);
                self.line(&[
                    (-10, 0),
                    (-9, 0),
                    (-9, -6),
                    (0, 0),
                    (9, -6),
                    (9, 6),
                    (0, 0),
                    (-9, 6),
                    (-9, 0),
                ]);
                self.line(&[(9, 0), (10, 0)]);
                self.line(&[(-3, -7), (0, -6), (0, 6), (3, 7)]);
            }
            "tvs" => {
                self.pair(6);
                self.line(&[(-6, -6), (6, 6), (6, -6), (-6, 6), (-6, -6)]);
            }
            "npn" | "pnp" | "nmos" | "pmos" | "njfet" | "pjfet" => {
                self.ends = names
                    .iter()
                    .map(|p| match p.as_str() {
                        "B" | "G" => ((-20, 0), (-4, 0)),
                        "S" | "E" => ((10, 20), (10, 10)),
                        _ => ((10, -20), (10, -10)),
                    })
                    .collect();
                self.line(&[(-4, -8), (-4, 8)]);
                if matches!(g, "npn" | "pnp") {
                    self.line(&[(10, -10), (-4, -3)]);
                    self.line(&[(-4, 3), (10, 10)]);
                    if g == "npn" {
                        self.line(&[(4, 10), (9, 10), (6, 5)])
                    } else {
                        self.line(&[(3, 3), (-2, 4), (1, 8)])
                    }
                } else {
                    if g.ends_with("mos") {
                        for y in [-7, 0, 7] {
                            self.line(&[(-1, y - 2), (-1, y + 2)])
                        }
                        self.line(&[(-1, -7), (10, -7), (10, -10)]);
                        self.line(&[(-1, 7), (10, 7), (10, 10)]);
                        self.line(&[(-1, 0), (7, 0), (7, 7)]);
                        if g == "nmos" {
                            self.line(&[(4, -2), (0, 0), (4, 2)])
                        } else {
                            self.line(&[(2, -2), (6, 0), (2, 2)])
                        }
                    } else {
                        let x = -4;
                        self.line(&[(10, -10), (10, -7), (x, -7), (x, 7), (10, 7), (10, 10)]);
                        if g.starts_with('n') {
                            self.line(&[(-9, -2), (-5, 0), (-9, 2)])
                        } else {
                            self.line(&[(-5, -2), (-9, 0), (-5, 2)])
                        }
                    }
                }
            }
            "switch" | "button" => {
                self.pair(6);
                if !self.iec {
                    self.ring(-6, 0, 1);
                    self.ring(6, 0, 1);
                }
                if g == "button" {
                    self.line(&[(-7, -3), (7, -3)]);
                    if self.iec {
                        self.line(&[(0, -3), (0, -5)]);
                        self.line(&[(0, -7), (0, -9)]);
                        self.line(&[(-4, -9), (4, -9)]);
                    } else {
                        self.line(&[(0, -3), (0, -7)])
                    }
                } else {
                    self.line(&[(-6, 0), (6, -6)])
                }
            }
            "and" | "nand" | "or" | "nor" | "xor" | "xnor" | "not" | "buffer" | "tri"
            | "schmitt" => {
                let inverted = matches!(g, "not" | "schmitt" | "nand" | "nor" | "xnor");
                let single = matches!(g, "not" | "buffer" | "tri" | "schmitt");
                let and_gate = matches!(g, "and" | "nand");
                let end = if self.iec {
                    14
                } else if single {
                    12
                } else if and_gate {
                    15
                } else {
                    22
                };
                if self.iec {
                    self.body(&[(-14, -15), (14, -15), (14, 15), (-14, 15), (-14, -15)]);
                    self.label(
                        match g {
                            "and" | "nand" => "&",
                            "or" | "nor" => "≥1",
                            "xor" | "xnor" => "=1",
                            _ => "1",
                        },
                        (0, -6),
                        9,
                    );
                    if g == "schmitt" {
                        self.line(&[(-6, 7), (-2, 7), (-2, 1), (6, 1)]);
                        self.line(&[(-6, 7), (2, 7), (2, 1)]);
                    }
                    if g == "tri" {
                        self.line(&[(4, 6), (8, 2), (12, 6), (8, 10), (4, 6)]);
                    }
                } else if single {
                    self.body(&[(-12, -14), (12, 0), (-12, 14), (-12, -14)]);
                    if g == "schmitt" {
                        self.line(&[(-10, 3), (-6, 3), (-6, -3), (-2, -3)]);
                        self.line(&[(-8, 3), (-8, -3), (-6, -3)])
                    }
                } else {
                    self.gate_body(end, matches!(g, "xor" | "xnor"));
                }
                let shoulder = if self.iec {
                    -14
                } else if single {
                    -12
                } else if matches!(g, "xor" | "xnor") {
                    -18
                } else {
                    -15
                };
                // End the numbered lead at the outer edge of the graphic.
                // Continue through the concavity to the actual body contact.
                if !self.iec && !single && !and_gate {
                    for y in [-10, 10] {
                        self.line(&[(shoulder, y), (-12, y)]);
                    }
                }
                let v = if single && !self.iec { 7 } else { 15 };
                self.ends = vec![
                    ((-30, -10), (shoulder, -10)),
                    ((-30, 10), (shoulder, 10)),
                    ((0, 30), (0, v)),
                    ((30, 0), (end + if inverted { 4 } else { 0 }, 0)),
                    ((0, -30), (0, -v)),
                ];
                if single {
                    self.ends[1] = ((-30, 0), (if self.iec { -14 } else { -12 }, 0));
                    if g == "tri" {
                        // At x = -10 the ANSI slope is at y = -12.83. Offset
                        // by the radius along the normal, rounded to the drawing grid.
                        let center = if self.iec { -17 } else { -15 };
                        let radius = 2;
                        self.ends[0] = ((-10, -30), (-10, center - radius));
                        self.ring(-10, center, radius);
                    } else {
                        self.ends[0] = ((-30, -20), (-20, -20));
                    }
                }
                if inverted {
                    self.ring(end + 2, 0, 2)
                }
            }
            "amp" => {
                self.body(&[(-20, -20), (20, 0), (-20, 20), (-20, -20)]);
                self.plus(-16, 10);
                self.line(&[(-18, -10), (-14, -10)]);
                self.ends = vec![
                    ((-30, -30), (-20, -30)),
                    ((-30, -10), (-20, -10)),
                    ((-30, 10), (-20, 10)),
                    ((0, 30), (0, 10)),
                    ((-30, 30), (-20, 30)),
                    ((30, 0), (20, 0)),
                    ((0, -30), (0, -10)),
                    ((30, -30), (20, -30)),
                ];
            }
            "spdt" => {
                self.ends = vec![
                    ((20, -10), (7, -10)),
                    ((-20, 0), (-7, 0)),
                    ((20, 10), (7, 10)),
                ];
                self.line(&[(-7, 0), (7, -10)]);
                if !self.iec {
                    for p in [(7, -10), (-7, 0), (7, 10)] {
                        self.ring(p.0, p.1, 1);
                    }
                }
            }
            "dip4" => {
                self.ends.clear();
                for y in [-20, -10, 0, 10] {
                    self.ends.push(((-30, y), (-7, y)));
                    self.line(&[(-7, y), (6, y - 6)]);
                    if !self.iec {
                        self.ring(-7, y, 1);
                        self.ring(7, y, 1);
                    }
                }
                for y in [10, 0, -10, -20] {
                    self.ends.push(((30, y), (7, y)))
                }
            }
            "dpdt" => {
                self.ends.clear();
                for sign in [-1, 1] {
                    for y in [10 * sign, 0, -10 * sign] {
                        let x = if y == 0 { 6 } else { 16 };
                        self.ends.push(((30 * sign, y), (x * sign, y)));
                        if !self.iec {
                            self.ring(x * sign, y, 1)
                        }
                    }
                    self.line(&[(6 * sign, 0), (16 * sign, 10 * sign)]);
                }
                for x in [-5, 0, 5] {
                    self.line(&[(x, 0), (x + 2, 0)])
                }
            }
            "relay8" => {
                self.ends = vec![
                    ((-30, -20), (-19, -20)),
                    ((-30, -10), (-19, -10)),
                    ((-30, 0), (-17, 0)),
                    ((-30, 10), (-8, 10)),
                    ((30, 10), (0, 10)),
                    ((30, 0), (17, 0)),
                    ((30, -10), (8, -10)),
                    ((30, -20), (17, -20)),
                ];
                self.relay_coil(-19, -20, -8);
                self.line(&[(-8, 10), (-17, 0)]);
                self.line(&[(8, -10), (17, 0)]);
                for x in [-6, -1, 4] {
                    self.line(&[(x, -15), (x + 2, -15)])
                }
                for y in [-7, -2, 3] {
                    self.line(&[(-13, y), (-13, y + 2)])
                }
                if !self.iec {
                    for (x, y) in [(-17, 0), (-8, 10), (0, 10), (17, 0), (8, -10), (17, -20)] {
                        self.ring(x, y, 1)
                    }
                }
                self.plus(-24, -24);
            }
            "relay" => {
                // The four and five pin packages have different physical lead orders.
                // Preserve the left COM on the changeover package.
                let changeover = n == 5;
                self.ends = vec![((-40, -10), (-22, -10)), ((-40, 0), (-22, 0))];
                self.relay_coil(-22, -10, -10);
                for x in [-8, -3, 2, 7] {
                    self.line(&[(x, -5), (x + 2, -5)])
                }
                if changeover {
                    self.ends.extend([
                        ((-40, 10), (10, 10)),
                        ((40, 0), (18, 0)),
                        ((40, -10), (18, -10)),
                    ]);
                    self.line(&[(10, 10), (10, -10), (18, -10)]);
                    self.label("NC", (25, -14), 5);
                    self.label("NO", (25, 4), 5);
                } else {
                    self.ends
                        .extend([((40, 0), (10, 0)), ((40, -10), (18, -10))]);
                    self.line(&[(10, 0), (14, -10)]);
                }
                if !self.iec {
                    self.ring(18, -10, 1);
                    if changeover {
                        self.ring(18, 0, 1)
                    }
                }
                self.plus(-27, -14);
            }
            "xfmr" => {
                self.ends = vec![
                    ((-20, -10), (-6, -10)),
                    ((-20, 10), (-6, 10)),
                    ((20, 10), (6, 10)),
                    ((20, -10), (6, -10)),
                ];
                for side in [-1, 1] {
                    self.line(&[(side, -10), (side, 10)]);
                    self.winding(250_000, |y, rise| Point::new(side * (600_000 - rise), y));
                }
            }
            "test" => {
                self.ends = vec![((0, 10), (0, 3))];
                self.ring(0, 0, 3)
            }
            "battery" => {
                self.pair(6);
                for x in [-6, 2] {
                    self.line(&[(x, -7), (x, 7)]);
                    self.line(&[(x + 4, -4), (x + 4, 4)])
                }
                self.plus(-10, -6);
            }
            "voltage" | "current" | "ac" | "motor" => {
                self.ring(0, 0, 10);
                match g {
                    "voltage" => {
                        self.plus(-5, 0);
                        self.line(&[(3, 0), (7, 0)])
                    }
                    "current" => {
                        self.line(&[(-6, 0), (6, 0)]);
                        self.line(&[(2, -3), (6, 0), (2, 3)])
                    }
                    "motor" => self.line(&[(-5, 5), (-5, -5), (0, 1), (5, -5), (5, 5)]),
                    _ => self.wave(350_000),
                }
            }
            "speaker" => {
                self.ends = vec![((-20, 0), (-8, 0)), ((20, 0), (8, 0))];
                self.line(&[(-8, 0), (-8, 4), (8, 4), (8, 0), (-8, 0)]);
                self.line(&[(-5, 0), (-11, -8), (11, -8), (5, 0)]);
                self.plus(-13, -5);
            }
            "mic" => {
                self.pair(9);
                self.ring(0, 0, 9);
                self.line(&[(-6, -11), (6, -11)]);
                self.plus(-13, -5)
            }
            "header" | "socket" => {
                let top = -((n as i64 - 1) / 2) * 10;
                let b = top + (n as i64 - 1) * 10;
                self.body(&[
                    (-5, top - 5),
                    (5, top - 5),
                    (5, b + 5),
                    (-5, b + 5),
                    (-5, top - 5),
                ]);
                self.ends.clear();
                for i in 0..n {
                    let y = top + i as i64 * 10;
                    self.ends.push(((-20, y), (-5, y)));
                    self.ring(0, y, 2);
                }
            }
            _ => {
                let rows = (n as i64 + 1) / 2;
                let top = -(rows / 2) * 10;
                let bottom = top + (rows - 1) * 10;
                let w = if g == "relay" { 30 } else { 20 };
                self.body(&[
                    (-w, top - 6),
                    (w, top - 6),
                    (w, bottom + 6),
                    (-w, bottom + 6),
                    (-w, top - 6),
                ]);
                self.ends = (0..n as i64)
                    .map(|i| {
                        let (sign, row) = if i < rows {
                            (-1, i)
                        } else {
                            (1, n as i64 - i - 1)
                        };
                        let y = top + row * 10;
                        ((sign * (w + 10), y), (sign * w, y))
                    })
                    .collect();
                return true;
            }
        }
        false
    }
}
pub fn draw(s: &mut Symbol, f: &Family, key: &str, n: usize) {
    let names: Vec<_> = if f.pins == "*" {
        (1..=n).map(|i| i.to_string()).collect()
    } else {
        f.pins.split_whitespace().map(String::from).collect()
    };
    let mut d = Drawing {
        key,
        iec: false,
        text: vec![],
        lines: vec![],
        ends: vec![],
    };
    if d.device(f, n, &names) {
        s.pin_name_offset = Some(180_000)
    }
    s.pins.clear();
    for (i, ((a, b), name)) in std::mem::take(&mut d.ends)
        .into_iter()
        .zip(names)
        .enumerate()
    {
        d.line(&[a, b]);
        let mut pin = crate::library::authoring::pin(&(i + 1).to_string(), point(a));
        pin.id = id("pin", key, i);
        pin.electrical_type = match name.as_str() {
            "NC" => E::NoConnect,
            "CTRL" if f.key == "555" => E::Passive,
            "C" if f.key == "opto" => E::OpenCollector,
            "E" if f.key == "opto" => E::OpenEmitter,
            _ if matches!(f.key, "opto" | "optotriac") => E::Passive,
            "GND" | "VCC" | "V+" | "V-" => E::PowerInput,
            "OUT" if f.glyph == "reg" => E::PowerOutput,
            "Y" if f.key == "tri" => E::TriState,
            "OUT" | "OUT1" | "OUT2" if f.key == "comparator" => E::OpenCollector,
            "OUT" | "OUT1" | "OUT2" | "OUT3" | "OUT4" | "Y" | "1Y" | "2Y" | "3Y" | "4Y" | "Q1"
            | "Q2" | "/Q1" | "/Q2" => E::Output,
            "DIS" => E::OpenCollector,
            _ if f.key == "qfn" => E::Passive,
            _ if f.prefix == "U" || f.key == "osc" => E::Input,
            _ => E::Passive,
        };
        pin.required = pin.electrical_type != E::NoConnect;
        pin.name = if f.key == "555" && name == "RESET"
            || f.key == "tri" && name == "OE"
            || f.key == "hc74" && (name.starts_with("CLR") || name.starts_with("PRE"))
        {
            format!("~{{{name}}}")
        } else {
            name
        };
        s.pins.push(pin);
    }
    s.artwork = d.lines;
    s.annotations = d.text;
}
