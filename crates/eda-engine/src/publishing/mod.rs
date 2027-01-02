//! Millimetre vector pages shared by the job, preview and direct printing.
mod containers;
use crate::variants::escape_markup as escape;
use anyhow::{Context, Result, ensure};
pub use containers::*;
use eda_model::{Id, Point, ProjectState};
use serde::{Deserialize, Serialize};
use std::fmt::Write;
mod output;
pub use output::*;
mod marks;
pub use marks::{Characteristic, Control};
mod style;
pub use style::{DimensionStyle, Tolerance};
mod dxf;
mod graphics;
pub use graphics::Graphic;
mod derived;
pub use derived::Projection;
mod drawings;
mod fabrication;
pub use fabrication::Film;
mod pdf;
pub use drawings::*;
mod dimensions;
mod drills;
mod tables;
pub use dimensions::{
    Callout, Endpoint, Feature, Linear, Reference, angle_sector, features, linear_kind, measure,
};
mod captions;
pub use captions::*;
mod titles;
pub use titles::*;
mod isometric;
mod views;
pub use pdf::{pdf, preview};
const MM: f64 = 0.00000254;
type XY = [f64; 2];
fn xy(p: Point) -> XY {
    [p.x as f64 * MM, p.y as f64 * MM]
}
const INK: &str = "#19334f";
const RED: &str = "#a23326";
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Color {
    #[default]
    Color,
    Gray,
    Mono,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Print {
    /// Absent for legacy logical jobs. A physical selection stores M2 path keys.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub physical: Option<Expansions>,
    pub paper: Option<XY>,
    pub margin: f64,
    pub scale: Option<f64>,
    pub color: Color,
    pub sheets: Vec<Id>,
    pub layers: Vec<String>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub layer_colors: std::collections::BTreeMap<String, [u8; 3]>,
    pub mirror: bool,
    pub holes: bool,
}
impl Default for Print {
    fn default() -> Self {
        Self {
            physical: None,
            paper: None,
            margin: 0.,
            scale: None,
            color: Color::Color,
            sheets: vec![],
            layers: vec![
                "top_copper".into(),
                "top_silkscreen".into(),
                "board_outline".into(),
            ],
            layer_colors: Default::default(),
            mirror: false,
            holes: true,
        }
    }
}
fn paper(size: XY) -> bool {
    size.iter().all(|v| (10.0..=3000.).contains(v))
}
impl Print {
    pub(crate) fn check(&self) -> Result<()> {
        ensure!(
            self.paper.is_none_or(paper)
                && self.scale.is_none_or(|s| (0.001..=100.).contains(&s))
                && (0.0..=500.).contains(&self.margin),
            "Invalid scale, paper size or margins"
        );
        Ok(())
    }
    fn layout(&self, source: XY) -> Result<(XY, XY, f64)> {
        self.check()?;
        let size = self.paper.unwrap_or(source);
        ensure!(
            paper(size) && source.iter().all(|v| *v > 0.),
            "Invalid page geometry"
        );
        let space = size.map(|v| v - 2. * self.margin);
        let ratio = self
            .scale
            .unwrap_or_else(|| (space[0] / source[0]).min(space[1] / source[1]));
        ensure!(
            ratio > 0. && (0..2).all(|i| source[i] * ratio <= space[i] + 0.001),
            "Content outside printable area. Choose Fit or larger paper."
        );
        Ok((
            size,
            [
                (size[0] - source[0] * ratio) / 2.,
                (size[1] - source[1] * ratio) / 2.,
            ],
            ratio,
        ))
    }
}
/// Page-space interaction geometry derived from this exact render, never serialized.
#[derive(Default, Clone)]
pub struct Annotation {
    pub unresolved: bool,
    pub handles: Vec<Option<XY>>,
    pub measurement: bool,
    pub value: String,
    pub rotation: f64,
    pub right_align: bool,
    pub clearance: f64,
    pub linear: Option<Linear>,
    pub bounds: [XY; 2],
    pub lines: Vec<[XY; 2]>,
}
/// Axis scale and the fixed paper height reserved for a model warning.
/// Neither the warning nor the title participates in handle scaling.
#[derive(Clone, Copy)]
pub struct ViewScale {
    pub factor: f64,
    pub warning_height: f64,
}
pub struct Page {
    pub captions: Vec<CaptionGeometry>,
    pub titles: std::collections::HashMap<Id, TitleGeometry>,
    pub view_scales: std::collections::HashMap<Id, ViewScale>,
    /// Printed board extent relative to the layout frame, in millimetres.
    pub board_extents: std::collections::HashMap<Id, [XY; 2]>,
    pub annotations: std::collections::HashMap<Id, Annotation>,
    pub title: String,
    pub size: XY,
    pub svg: String,
    pub warnings: Vec<String>,
    id: Option<Id>,
    links: Vec<(Id, [f64; 4])>,
    destinations: std::collections::HashMap<Id, XY>,
    color: Color,
}
impl Page {
    fn new(title: String, size: XY, color: Color) -> Self {
        let [w, h] = size;
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}" viewBox="0 0 {w} {h}" font-family="Ubuntu" stroke-linejoin="round" stroke-linecap="round"><rect width="100%" height="100%" fill="white"/>"#
        );
        Self {
            title,
            size,
            svg,
            captions: vec![],
            titles: Default::default(),
            view_scales: Default::default(),
            board_extents: Default::default(),
            annotations: Default::default(),
            warnings: vec![],
            links: vec![],
            destinations: Default::default(),
            id: None,
            color,
        }
    }
    fn finish(mut self) -> Self {
        self.svg.push_str("</svg>");
        self
    }
    fn tint(&self, c: &str) -> String {
        if self.color == Color::Color || !c.starts_with('#') || c.len() != 7 {
            return c.into();
        }
        let v = u32::from_str_radix(&c[1..], 16).unwrap_or(0);
        let g = (299 * (v >> 16) + 587 * ((v >> 8) & 255) + 114 * (v & 255)) / 1000;
        if self.color == Color::Mono {
            return if g > 204 { "white" } else { "black" }.into();
        }
        format!("#{g:02x}{g:02x}{g:02x}")
    }
    fn path(&mut self, pts: &[XY], ink: &str, width: f64, fill: &str) {
        let (ink, fill) = (self.tint(ink), self.tint(fill));
        let _ = write!(
            self.svg,
            r#"<polyline stroke="{ink}" stroke-width="{width}" fill="{fill}" points=""#
        );
        for [x, y] in pts {
            let _ = write!(self.svg, "{x:.5},{y:.5} ");
        }
        self.svg.push_str("\"/>");
    }
    fn line(&mut self, a: XY, b: XY, c: &str, w: f64) {
        self.path(&[a, b], c, w, "none")
    }
    fn rect(&mut self, [x, y]: XY, [w, h]: XY, c: &str, fill: &str) {
        self.path(
            &[[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]],
            c,
            0.2,
            fill,
        )
    }
    fn circle(&mut self, [x, y]: XY, r: f64, c: &str, fill: &str) {
        let (c, fill) = (self.tint(c), self.tint(fill));
        let _ = write!(
            self.svg,
            r#"<circle cx="{x}" cy="{y}" r="{r}" stroke="{c}" stroke-width="0.16" fill="{fill}"/>"#
        );
    }
    fn text(&mut self, [x, y]: XY, t: &str, h: f64, c: &str) {
        let c = self.tint(c);
        let _ = write!(
            self.svg,
            r#"<text x="{x}" y="{y}" font-size="{h}" fill="{c}">{}</text>"#,
            escape(t)
        );
    }
    fn group(&mut self, [x, y]: XY, s: f64) {
        let _ = write!(self.svg, r#"<g transform="translate({x} {y}) scale({s})">"#);
    }
    fn end(&mut self) {
        self.svg.push_str("</g>")
    }
}
mod label_layout;
pub use label_layout::{LabelCaption, LabelLayout, LabelPlacement};
mod schematic;
pub(crate) use schematic::advance;
pub use schematic::{
    Expansions, SchematicPreview, schematic_choices, schematic_page, schematics, title_lines,
};
fn rgb([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}
mod board;
pub use board::{default_board_print, layer_color};
pub fn pages(s: &ProjectState, source: &str, print: &Print) -> Result<Vec<Page>> {
    match source {
        "schematics" => schematics(s, print),
        "pcb" => Ok(vec![board::print(s, print)?]),
        "drawings" => Book::read(s)?.render(s),
        _ => anyhow::bail!("Unknown print source {source}"),
    }
}
pub fn save_pdf(pages: &[Page], file: &std::path::Path) -> Result<()> {
    save_pdf_checked(pages, file, || Ok(()))
}
/// A live caller can reject an obsolete snapshot after vector conversion,
/// immediately before the completed file becomes visible at its destination.
pub fn save_pdf_checked(
    pages: &[Page],
    file: &std::path::Path,
    check: impl FnOnce() -> Result<()>,
) -> Result<()> {
    use std::io::Write;
    let bytes = pdf(pages)?;
    let mut temp = tempfile::NamedTempFile::new_in(
        file.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new(".")),
    )?;
    temp.write_all(&bytes)?;
    temp.as_file().sync_all()?;
    check()?;
    temp.persist_noclobber(file)?;
    Ok(())
}
