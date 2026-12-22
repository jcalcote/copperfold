use super::{id, records};
use anyhow::{Context, Result, bail, ensure};
use eda_model::{
    ElectricalType, Pin, Point,
    schematic::{InversionBubble, SymbolStroke},
};
use kurbo::{BezPath, PathEl};
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) fn field<'a>(fields: &[&'a str], i: usize) -> Result<&'a str> {
    fields
        .get(i)
        .copied()
        .context("incomplete EasyEDA primitive")
}

pub(super) fn length(n: f64) -> Result<i64> {
    ensure!(
        n.is_finite() && n.abs() <= 20000.,
        "coordinate outside supported library range"
    );
    Ok((n * 100_000.).round() as i64)
}
pub(super) fn dim(f: &[&str], i: usize) -> Result<i64> {
    length(field(f, i)?.parse()?)
}

pub(super) struct Coordinates {
    x: f64,
    y: f64,
    pcb: bool,
}
impl Coordinates {
    pub fn new(doc: &Value, pcb: bool) -> Result<Self> {
        let head = &doc["head"];
        Ok(Self {
            x: head["x"].as_f64().context("missing X origin")?,
            y: head["y"].as_f64().context("missing Y origin")?,
            pcb,
        })
    }
    pub fn point(&self, x: f64, y: f64) -> Result<Point> {
        let y = length(y - self.y)?;
        Ok(Point::new(
            length(x - self.x)?,
            if self.pcb { -y } else { y },
        ))
    }
    pub fn xy(&self, f: &[&str], i: usize) -> Result<Point> {
        self.point(field(f, i)?.parse()?, field(f, i + 1)?.parse()?)
    }
    pub fn points(&self, s: &str) -> Result<Vec<Point>> {
        let v: Vec<_> = s
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .collect();
        let (pairs, extra) = v.as_chunks::<2>();
        ensure!(pairs.len() >= 2 && extra.is_empty(), "invalid point list");
        pairs.iter().map(|p| self.xy(p, 0)).collect()
    }
    pub fn path(&self, s: &str) -> Result<Vec<Point>> {
        self.polyline(&BezPath::from_svg(s)?)
    }

    /// Imported legend ink can follow curves. Pin leads and paste windows still
    /// use the exact, straight-path reader above.
    pub fn legend_path(&self, s: &str) -> Result<Vec<Point>> {
        ensure!(s.len() <= 64 * 1024, "legend path too large");
        let path = BezPath::from_svg(s)?;
        ensure!(path.is_finite(), "non-finite legend path");
        let bounds = path.control_box();
        self.point(bounds.x0, bounds.y0)?;
        self.point(bounds.x1, bounds.y1)?;
        const LIMIT: usize = 16_384;
        let mut lines = Vec::new();
        // 0.02 EasyEDA units is about 5 micrometers.
        kurbo::flatten(path, 0.02, |el| {
            if lines.len() <= LIMIT {
                lines.push(el);
            }
        });
        ensure!(lines.len() <= LIMIT, "legend has too many vertices");
        let mut points = self.polyline(&BezPath::from_vec(lines))?;
        points.dedup();
        ensure!(points.len() >= 2, "degenerate legend path");
        Ok(points)
    }

    fn polyline(&self, path: &BezPath) -> Result<Vec<Point>> {
        let mut points = vec![];
        for el in path.elements() {
            match *el {
                PathEl::MoveTo(p) if points.is_empty() => points.push(self.point(p.x, p.y)?),
                PathEl::LineTo(p) => points.push(self.point(p.x, p.y)?),
                PathEl::ClosePath => points.push(*points.first().context("empty path")?),
                _ => bail!("unsupported curved or compound path"),
            }
        }
        ensure!(points.len() >= 2, "empty path");
        Ok(points)
    }
}
pub(super) fn ellipse(c: Point, rx: i64, ry: i64) -> Result<Vec<Point>> {
    ensure!(rx > 0 && ry > 0, "invalid ellipse");
    let mut v: Vec<_> = (0..48)
        .map(|i| {
            let (sin, cos) = (std::f64::consts::TAU * f64::from(i) / 48.).sin_cos();
            Point::new(
                c.x + (rx as f64 * cos).round() as i64,
                c.y + (ry as f64 * sin).round() as i64,
            )
        })
        .collect();
    v.push(v[0]);
    Ok(v)
}
pub(super) fn symbol(
    key: &str,
    doc: &Value,
    notes: &mut BTreeSet<String>,
) -> Result<(Vec<Pin>, Vec<SymbolStroke>)> {
    let coords = Coordinates::new(doc, false)?;
    let mut pins = vec![];
    let mut artwork = vec![];
    for (i, record) in records(doc)?.enumerate() {
        let raw = record?;
        let f: Vec<_> = raw.split('~').collect();
        let mut stroke = |vertices: Vec<Point>, width, filled: bool| {
            artwork.push(SymbolStroke {
                ink: eda_model::schematic::SymbolInk {
                    source_hollow: !filled
                        && vertices.len() >= 4
                        && vertices.first() == vertices.last(),
                    ..Default::default()
                },
                id: id(key, "stroke", &format!("{i}/{}", artwork.len())),
                vertices,
                width,
                filled,
            })
        };
        match f[0] {
            "P" => {
                let groups: Vec<Vec<_>> = raw.split("^^").map(|g| g.split('~').collect()).collect();
                ensure!(groups.len() == 7, "invalid pin groups");
                ensure!(
                    field(&groups[0], 1)? == "show",
                    "hidden EasyEDA pins unsupported"
                );
                let number = field(&groups[4], 4)?;
                let electrical_type = match field(&groups[0], 2)? {
                    "" | "0" => {
                        notes.insert("Unspecified pin roles use passive electrical checks.".into());
                        ElectricalType::Passive
                    }
                    "1" => ElectricalType::Input,
                    "2" => ElectricalType::Output,
                    "3" => ElectricalType::Bidirectional,
                    "4" => ElectricalType::PowerInput,
                    t => bail!("unknown pin type {t}"),
                };
                let mut lead = coords.path(field(&groups[2], 0)?)?;
                ensure!(lead.len() == 2, "unsupported pin lead");
                let position = lead[0];
                ensure!(
                    position == coords.xy(&groups[1], 0)?,
                    "pin {number} path and connection point disagree"
                );
                if groups[3][0] == "0" || groups[4][0] == "0" {
                    notes.insert(
                        "Copperfold shows pin labels that may be hidden in the source.".into(),
                    );
                }
                let inversion = if groups[5][0] == "1" {
                    let center = coords.xy(&groups[5], 1)?;
                    let dx = (center.x - position.x).signum();
                    let dy = (center.y - position.y).signum();
                    ensure!(
                        (dx == 0) != (dy == 0),
                        "unsupported inversion marker alignment"
                    );
                    let radius = 300_000;
                    lead[1] = Point::new(center.x - dx * radius, center.y - dy * radius);
                    Some(InversionBubble { center, radius })
                } else {
                    None
                };
                stroke(lead, 60_000, false);
                if groups[6][0] == "1" {
                    stroke(coords.path(field(&groups[6], 1)?)?, 60_000, false);
                }
                pins.push(Pin {
                    lead: None,
                    additional_pad_numbers: Vec::new(),
                    shared: false,
                    hidden: false,
                    hidden_net: None,
                    inversion,
                    id: id(key, "pin", number),
                    number: number.into(),
                    name: field(&groups[3], 4)?.into(),
                    electrical_type,
                    position,
                    required: true,
                });
            }
            "R" => {
                let a = coords.xy(&f, 1)?;
                let b = Point::new(a.x + dim(&f, 5)?, a.y + dim(&f, 6)?);
                stroke(
                    vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y), a],
                    dim(&f, 8)?,
                    field(&f, 10)? != "none",
                );
                if f[3..5].iter().any(|v| !matches!(*v, "" | "0")) {
                    notes.insert("Rounded symbol body corners are shown square.".into());
                }
            }
            "E" => stroke(
                ellipse(coords.xy(&f, 1)?, dim(&f, 3)?, dim(&f, 4)?)?,
                dim(&f, 6)?,
                field(&f, 8)? != "none",
            ),
            "PL" | "PG" => {
                let mut p = coords.points(field(&f, 1)?)?;
                if f[0] == "PG" {
                    p.push(p[0]);
                }
                stroke(p, dim(&f, 3)?, field(&f, 5)? != "none");
            }
            "T" => {
                notes.insert("Decorative symbol text omitted.".into());
            }
            kind => bail!("unsupported schematic primitive {kind}"),
        }
    }
    Ok((pins, artwork))
}
