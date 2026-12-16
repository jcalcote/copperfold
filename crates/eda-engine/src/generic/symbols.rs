use super::*;
use eda_model::schematic::{ElectricalType as E, SymbolStroke};
type XY = (i64, i64);
fn point((x, y): XY) -> Point {
    Point::new(x * 100_000, y * 100_000)
}
struct Drawing<'a> {
    key: &'a str,
    lines: Vec<SymbolStroke>,
    ends: Vec<(XY, XY)>,
}
impl Drawing<'_> {
    fn line(&mut self, pts: &[XY]) {
        self.lines.push(SymbolStroke {
            id: id("stroke", self.key, self.lines.len()),
            ink: Default::default(),
            vertices: pts.iter().copied().map(point).collect(),
            width: 80_000,
            filled: false,
        })
    }
    fn body(&mut self, pts: &[XY]) {
        self.line(pts);
        let l = self.lines.last_mut().unwrap();
        l.filled = true;
        l.ink.background = true;
    }
    fn pair(&mut self, x: i64) {
        self.ends = vec![((-20, 0), (-x, 0)), ((20, 0), (x, 0))];
    }
    fn ring(&mut self, x: i64, y: i64, r: i64) {
        self.line(
            &[
                (-r, 0),
                (-r * 2 / 3, -r * 2 / 3),
                (0, -r),
                (r * 2 / 3, -r * 2 / 3),
                (r, 0),
                (r * 2 / 3, r * 2 / 3),
                (0, r),
                (-r * 2 / 3, r * 2 / 3),
                (-r, 0),
            ]
            .map(|(a, b)| (a + x, b + y)),
        );
    }
    fn resistor(&mut self) {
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
    fn coil(&mut self) {
        self.line(&[
            (-10, 0),
            (-9, -3),
            (-7, -4),
            (-5, -3),
            (-5, 0),
            (-4, -3),
            (-2, -4),
            (0, -3),
            (0, 0),
            (1, -3),
            (3, -4),
            (5, -3),
            (5, 0),
            (6, -3),
            (8, -4),
            (10, -3),
            (10, 0),
        ])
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
                    "ldr" => self.ring(0, 0, 10),
                    _ => {}
                }
            }
            "cap" | "polar" | "battery" | "cell" | "xtal" => {
                self.pair(2);
                self.line(&[(-2, -7), (-2, 7)]);
                let h = if matches!(g, "cell" | "battery") {
                    4
                } else {
                    7
                };
                self.line(&[(2, -h), (2, h)]);
                if g == "xtal" {
                    self.line(&[(-1, -5), (1, -5), (1, 5), (-1, 5), (-1, -5)])
                }
                if matches!(g, "polar" | "battery" | "cell") {
                    self.plus(-6, -6)
                }
            }
            "coil" | "core" => {
                self.coil();
                if g == "core" {
                    self.line(&[(-10, -6), (10, -6)])
                }
            }
            "fuse" | "bead" | "jumper" => {
                self.line(&[(-10, 0), (10, 0)]);
                self.line(&[(-8, -3), (8, -3), (8, 3), (-8, 3), (-8, -3)]);
            }
            "diode" | "led" | "photo" | "schottky" | "tunnel" | "zener" | "varactor" => {
                self.pair(5);
                self.ends.reverse();
                self.line(&[(-5, -6), (5, 0), (-5, 6), (-5, -6)]);
                self.line(&[(5, -6), (5, 6)]);
                if matches!(g, "schottky" | "zener" | "tunnel") {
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
                    let x = if g.ends_with("mos") { -1 } else { -4 };
                    self.line(&[(10, -10), (10, -7), (x, -7), (x, 7), (10, 7), (10, 10)]);
                    if g.starts_with('n') {
                        self.line(&[(-9, -2), (-5, 0), (-9, 2)])
                    } else {
                        self.line(&[(-5, -2), (-9, 0), (-5, 2)])
                    }
                }
            }
            "switch" | "button" => {
                self.pair(6);
                self.ring(-6, 0, 1);
                self.ring(6, 0, 1);
                if g == "button" {
                    self.line(&[(-7, -3), (7, -3)]);
                    self.line(&[(0, -3), (0, -7)])
                } else {
                    self.line(&[(-6, 0), (6, -6)])
                }
            }
            "and" | "nand" | "or" | "nor" | "xor" | "xnor" | "not" | "buffer" | "tri"
            | "schmitt" => {
                let inverted = matches!(g, "not" | "schmitt" | "nand" | "nor" | "xnor");
                let single = matches!(g, "not" | "buffer" | "tri" | "schmitt");
                if single {
                    self.body(&[(-12, -14), (12, 0), (-12, 14), (-12, -14)]);
                    if g == "schmitt" {
                        self.line(&[(-10, 3), (-6, 3), (-6, -3), (-2, -3)]);
                        self.line(&[(-8, 3), (-8, -3), (-6, -3)])
                    }
                } else if matches!(g, "and" | "nand") {
                    self.body(&[
                        (-12, -15),
                        (0, -15),
                        (7, -13),
                        (12, -7),
                        (14, 0),
                        (12, 7),
                        (7, 13),
                        (0, 15),
                        (-12, 15),
                        (-12, -15),
                    ]);
                } else {
                    self.body(&[
                        (-12, -15),
                        (0, -14),
                        (8, -10),
                        (14, 0),
                        (8, 10),
                        (0, 14),
                        (-12, 15),
                        (-8, 7),
                        (-7, 0),
                        (-8, -7),
                        (-12, -15),
                    ]);
                    if matches!(g, "xor" | "xnor") {
                        self.line(&[(-15, -15), (-11, -7), (-10, 0), (-11, 7), (-15, 15)])
                    }
                }
                let end = if single { 12 } else { 14 };
                let shoulder = if matches!(g, "and" | "nand") {
                    -12
                } else {
                    -10
                };
                let v = if single { 7 } else { 15 };
                self.ends = vec![
                    ((-30, -10), (shoulder, -10)),
                    ((-30, 10), (shoulder, 10)),
                    ((0, 30), (0, v)),
                    ((30, 0), (end + if inverted { 4 } else { 0 }, 0)),
                    ((0, -30), (0, -v)),
                ];
                if single {
                    self.ends[1] = ((-30, 0), (-12, 0));
                    self.ends[0] = if g == "tri" {
                        ((-10, -30), (-10, -15))
                    } else {
                        ((-30, -20), (-20, -20))
                    };
                    if g == "tri" {
                        self.ring(-10, -13, 2)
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
                for p in [(7, -10), (-7, 0), (7, 10)] {
                    self.ring(p.0, p.1, 1);
                }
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
                    for y in [-10, -5, 0, 5] {
                        self.line(&[
                            (6 * side, y),
                            (3 * side, y + 2),
                            (3 * side, y + 3),
                            (6 * side, y + 5),
                        ])
                    }
                }
            }
            "test" => {
                self.ends = vec![((0, 10), (0, 3))];
                self.ring(0, 0, 3)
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
                    _ => self.line(&[(-7, 0), (-4, -3), (4, 3), (7, 0)]),
                }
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
}
