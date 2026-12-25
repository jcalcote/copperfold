//! Source values are authoritative. Never persist expanded expressions.
use super::{DrawingKind, Point, Rgb, SheetGraphic, SymbolText};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type TextVariables = BTreeMap<String, String>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SheetText {
    pub source_id: Option<String>,
    pub kicad: bool,
    pub excluded_from_sim: bool,
    pub locked: bool,
    pub hidden: bool,
    pub face: Option<String>,
    pub hyperlink: Option<String>,
    pub width: Option<i64>,
    pub thickness: i64,
    pub color: Option<Rgb>,
    pub alpha: u8,
    pub frame: Option<TextFrame>,
    pub table: Option<TextTable>,
}
impl Default for SheetText {
    fn default() -> Self {
        Self {
            source_id: None,
            kicad: false,
            excluded_from_sim: false,
            locked: false,
            hidden: false,
            face: None,
            hyperlink: None,
            width: None,
            thickness: 0,
            color: None,
            alpha: 255,
            frame: None,
            table: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextFrame {
    /// Rectangle in local coordinates. The parent text owns the sheet origin.
    pub outline: SheetGraphic,
    pub margins: [i64; 4],
    pub wrap: bool,
    pub clip: bool,
    pub spill_vertical: bool,
    /// Container transform, independent of glyph orientation.
    pub turn: u16,
    pub reflected: bool,
}
impl TextFrame {
    pub fn size(&self) -> Point {
        let p = self.outline.end;
        if self.turn.is_multiple_of(180) {
            p
        } else {
            Point::new(p.y, p.x)
        }
    }
    pub fn map(&self, mut p: Point) -> Point {
        let Point { x: w, y: h } = self.outline.end;
        if self.reflected {
            p.x = w - p.x;
        }
        match self.turn {
            90 => Point::new(h - p.y, p.x),
            180 => Point::new(w - p.x, h - p.y),
            270 => Point::new(p.y, w - p.x),
            _ => p,
        }
    }
    pub fn valid(&self) -> bool {
        let g = &self.outline;
        g.kind == DrawingKind::Rectangle
            && g.start == Point::default()
            && !g.collapsed
            && [g.end.x, g.end.y]
                .into_iter()
                .all(|n| (1..=4_000_000_000).contains(&n))
            && self
                .margins
                .iter()
                .all(|m| m.unsigned_abs() <= 4_000_000_000)
            && matches!(self.turn, 0 | 90 | 180 | 270)
            && g.valid()
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextTable {
    pub columns: Vec<i64>,
    pub rows: Vec<i64>,
    pub cells: Vec<TableCell>,
    pub header: bool,
    pub horizontal: bool,
    pub vertical: bool,
    pub external: bool,
    pub separators: SheetGraphic,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableCell {
    pub span: [usize; 2],
    /// Position relative to the table before its container transform.
    pub text: SymbolText,
}

impl TextTable {
    pub const LIMIT: usize = 16384;
    pub fn address(&self, i: usize) -> String {
        let width = self.columns.len().max(1);
        let mut col = i % width + 1;
        let mut s = String::new();
        while col > 0 {
            col -= 1;
            s.insert(0, (b'A' + (col % 26) as u8) as char);
            col /= 26;
        }
        format!("{s}{}", i / width)
    }
    /// One linear pass validates every covered slot, including empty ones.
    pub fn owners(&self) -> Option<Vec<usize>> {
        let (w, h) = (self.columns.len(), self.rows.len());
        let n = w.checked_mul(h)?;
        if !(1..=Self::LIMIT).contains(&n) || self.cells.len() != n {
            return None;
        }
        let mut owners = vec![usize::MAX; n];
        for (i, c) in self.cells.iter().enumerate() {
            let [dx, dy] = c.span;
            if owners[i] != usize::MAX {
                if c.span != [0, 0] {
                    return None;
                }
                continue;
            }
            let (x, y) = (i % w, i / w);
            if dx == 0 || dy == 0 || dx > w - x || dy > h - y {
                return None;
            }
            for row in y..y + dy {
                for owner in &mut owners[row * w + x..row * w + x + dx] {
                    if *owner != usize::MAX {
                        return None;
                    }
                    *owner = i;
                }
            }
        }
        Some(owners)
    }
    pub fn offsets(axis: &[i64]) -> Vec<i64> {
        let mut offsets = vec![0i64];
        for &n in axis {
            offsets.push(offsets.last().unwrap().saturating_add(n))
        }
        offsets
    }
    fn valid(&self, frame: &TextFrame) -> bool {
        if self
            .cells
            .iter()
            .try_fold(0usize, |n, c| n.checked_add(c.text.value.len()))
            .is_none_or(|n| n > 1_048_576)
        {
            return false;
        }
        let Some(owners) = self.owners() else {
            return false;
        };
        let g = &self.separators;
        if !g.valid()
            || g.kind != DrawingKind::Rectangle
            || g.start != Point::default()
            || g.end != frame.outline.end
            || self.columns.iter().chain(&self.rows).any(|&n| n <= 0)
        {
            return false;
        }
        let x = Self::offsets(&self.columns);
        let y = Self::offsets(&self.rows);
        let w = self.columns.len();
        if frame.outline.end != Point::new(x[w], y[self.rows.len()]) {
            return false;
        }
        // Bound aggregate dashed separator work as well as each outer pen.
        let lengths = (self.columns.len() as f64 * g.end.y as f64
            + self.rows.len() as f64 * g.end.x as f64)
            * 0.00000254;
        if g.style.border
            && g.style.pen != super::PenStyle::Solid
            && lengths > 200_000. * g.width_mm() * g.style.dash[1] as f64 / 1000.
        {
            return false;
        }
        self.cells.iter().enumerate().all(|(i, c)| {
            let Some(data) = c.text.sheet.as_deref() else {
                return false;
            };
            let Some(f) = &data.frame else { return false };
            let (a, b) = (i % w, i / w);
            let [dx, dy] = c.span;
            data.table.is_none()
                && c.text.valid_note()
                && f.turn == 0
                && !f.reflected
                && (owners[i] != i
                    || c.text.position == Point::new(x[a], y[b])
                        && f.outline.end == Point::new(x[a + dx] - x[a], y[b + dy] - y[b]))
        })
    }
}

impl SymbolText {
    pub fn frame(&self) -> Option<&TextFrame> {
        self.sheet.as_ref()?.frame.as_ref()
    }
    pub fn table(&self) -> Option<&TextTable> {
        self.sheet.as_ref()?.table.as_ref()
    }
    pub fn locked(&self) -> bool {
        self.sheet.as_ref().is_some_and(|d| d.locked)
    }
    pub fn valid_note(&self) -> bool {
        self.valid()
            && (self.frame().is_some()
                || !self.value.trim().is_empty()
                || self.sheet.as_ref().is_some_and(|d| d.kicad))
            && self.value.chars().all(|c| {
                matches!(c, '\n' | '\t' | '\r')
                    || !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}')
            })
    }
    pub(super) fn valid_sheet_text(&self, d: &SheetText) -> bool {
        self.value.len() <= 65536
            && self.height <= 40_000_000
            && [self.position.x, self.position.y]
                .iter()
                .all(|n| n.unsigned_abs() < 1 << 40)
            && d.width.is_none_or(|n| (1..=40_000_000).contains(&n))
            && (0..=40_000_000).contains(&d.thickness)
            && d.frame.as_ref().is_none_or(TextFrame::valid)
            && d.table.as_ref().is_none_or(|t| {
                self.value.is_empty() && d.frame.as_ref().is_some_and(|f| t.valid(f))
            })
    }
}
