//! Schematic directives. Coordinates are in sheet axes, except field
//! offsets which are relative to the parameter set's electrical hotspot.
use crate::{Id, Point, schematic::SymbolField};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Marker {
    Large,
    Small,
    Diamond,
    Round,
    Rectangle,
    Dot,
    Label,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exclusions {
    pub bom: bool,
    pub board: bool,
    pub dnp: bool,
    pub simulation: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Blanket {
    pub vertices: Vec<Point>,
    pub style: crate::schematic::GraphicStyle,
    pub width_um: u32,
    pub collapsed: bool,
    pub exclude: Exclusions,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterSet {
    pub position: Point,
    pub rotation: u16,
    pub length: i64,
    pub style: Marker,
    pub caption: String,
    pub caption_offset: Point,
    pub hidden: bool,
    pub fields: Vec<SymbolField>,
    /// Explicit target for a native attachment or the owner of label fields.
    pub target: Option<Id>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Blanket(Blanket),
    Set(ParameterSet),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Directive {
    pub id: Id,
    pub sheet_id: Id,
    pub color: [u8; 3],
    pub locked: bool,
    /// Original KiCad object type. None indicates a native directive.
    pub source: Option<String>,
    pub kind: Kind,
}

fn cross(a: Point, b: Point, c: Point) -> i128 {
    let diff = |x: i64, y: i64| i128::from(x) - i128::from(y);
    diff(b.x, a.x) * diff(c.y, a.y) - diff(b.y, a.y) * diff(c.x, a.x)
}
pub fn on(p: Point, a: Point, b: Point) -> bool {
    (a.x.min(b.x)..=a.x.max(b.x)).contains(&p.x)
        && (a.y.min(b.y)..=a.y.max(b.y)).contains(&p.y)
        && cross(a, b, p) == 0
}
pub fn intersects(a: Point, b: Point, c: Point, d: Point) -> bool {
    on(a, c, d)
        || on(b, c, d)
        || on(c, a, b)
        || on(d, a, b)
        || (cross(a, b, c).signum() * cross(a, b, d).signum() < 0
            && cross(c, d, a).signum() * cross(c, d, b).signum() < 0)
}
pub fn edges(v: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    v.iter().copied().zip(v.iter().copied().cycle().skip(1))
}
impl Blanket {
    pub fn graphic(&self, color: [u8; 3]) -> crate::schematic::SheetGraphic {
        let mut g = crate::schematic::SheetGraphic {
            kind: crate::schematic::DrawingKind::Polygon,
            color,
            width_um: self.width_um,
            style: self.style,
            ..Default::default()
        };
        if self.vertices.len() >= 2 {
            g.set_points(&self.vertices)
        }
        g
    }
    pub fn boundary(&self, p: Point) -> bool {
        edges(&self.vertices).any(|(a, b)| on(p, a, b))
    }
    pub fn contains(&self, p: Point) -> bool {
        let mut inside = false;
        for (a, b) in edges(&self.vertices) {
            if on(p, a, b) {
                return true;
            }
            if (a.y > p.y) != (b.y > p.y) && (cross(a, b, p) > 0) == (b.y > a.y) {
                inside = !inside
            }
        }
        inside
    }
    pub fn rectangle(&self) -> bool {
        self.vertices.len() == 4 && edges(&self.vertices).all(|(a, b)| a.x == b.x || a.y == b.y)
    }
    pub fn valid(&self) -> bool {
        let v = &self.vertices;
        if !(3..=8192).contains(&v.len())
            || !v.iter().copied().all(valid_point)
            || !self.graphic([0; 3]).valid()
        {
            return false;
        }
        for (i, (a, b)) in edges(v).enumerate() {
            let c = v[(i + 2) % v.len()];
            if a == b || on(c, a, b) || on(a, b, c) {
                return false;
            }
            if edges(v)
                .enumerate()
                .skip(i + 2)
                .any(|(j, (c, d))| !(i == 0 && j + 1 == v.len()) && intersects(a, b, c, d))
            {
                return false;
            }
        }
        true
    }
}
fn valid_point(p: Point) -> bool {
    p.x.unsigned_abs() < 1 << 45 && p.y.unsigned_abs() < 1 << 45
}
impl Directive {
    pub fn valid(&self) -> bool {
        !self.id.is_nil()
            && match &self.kind {
                Kind::Blanket(b) => {
                    b.valid() && (self.source.is_some() || b.exclude == Exclusions::default())
                }
                Kind::Set(p) => {
                    valid_point(p.position)
                        && valid_point(p.caption_offset)
                        && matches!(p.rotation, 0 | 90 | 180 | 270)
                        && (0..=i32::MAX as i64).contains(&p.length)
                        && p.fields.iter().all(SymbolField::valid)
                }
            }
    }
    pub fn origin(&self) -> Point {
        match &self.kind {
            Kind::Blanket(b) => b.vertices.first().copied().unwrap_or_default(),
            Kind::Set(p) => p.position,
        }
    }
    pub fn name(&self) -> &'static str {
        match &self.kind {
            Kind::Blanket(_) if self.source.is_some() => "KiCad rule area",
            Kind::Blanket(_) => "Blanket",
            Kind::Set(p) if p.style == Marker::Label => "Label parameters",
            Kind::Set(_) => "Parameter Set",
        }
    }
    pub fn translate(&mut self, d: Point) {
        let shift = |p: &mut Point| {
            p.x = p.x.saturating_add(d.x);
            p.y = p.y.saturating_add(d.y)
        };
        match &mut self.kind {
            Kind::Blanket(b) => b.vertices.iter_mut().for_each(shift),
            Kind::Set(p) => shift(&mut p.position),
        }
    }
}
