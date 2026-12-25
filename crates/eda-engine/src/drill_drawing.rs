//! Inspection and drawing data share the NC program's rounded diameters and hole order.
use crate::export::{Cam, ExportError, hits};
use eda_model::{ProjectState, project::FabricationOutput as F};
use std::fmt::Write;

pub struct Tool {
    pub symbol: String,
    pub program: String,
    pub number: usize,
    pub diameter: i64,
    pub hits: Vec<(i64, i64)>,
}
pub struct Plot {
    configured: bool,
    pub outline: Vec<(i64, i64)>,
    pub tools: Vec<Tool>,
    pub bounds: [i64; 4],
    pub mils: bool,
    pub true_size: bool,
}
fn symbol(mut n: usize) -> String {
    let mut chars = Vec::new();
    loop {
        chars.push((b'A' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    chars.into_iter().rev().collect()
}
impl Plot {
    pub fn new(state: &ProjectState) -> Result<Self, ExportError> {
        let cam = Cam(crate::export::effective_registration(state));
        let enabled = |f| state.output_job.fabrication_enabled(f);
        let mut tools = Vec::new();
        let outline: Vec<_> = state
            .pcb
            .board
            .outline
            .iter()
            .map(|p| cam.point((*p).into()).map(|q| cam.physical(q)))
            .collect::<Result<_, ExportError>>()?;
        let mut index = 0;
        for (program, sizes) in hits(state)? {
            for (i, (diameter, coords)) in sizes.into_iter().enumerate() {
                let letter = symbol(index);
                index += 1;
                if enabled(if program != "nonplated" {
                    F::HidePlated
                } else {
                    F::HideNonplated
                }) {
                    continue;
                }
                tools.push(Tool {
                    symbol: letter,
                    program: program.clone(),
                    number: i + 1,
                    diameter,
                    hits: coords,
                });
            }
        }
        let mut positions = outline
            .iter()
            .copied()
            .chain(tools.iter().flat_map(|t| t.hits.iter().copied()));
        let (x, y) = positions.next().unwrap_or_default();
        let mut bounds = [x, y, x, y];
        for (a, b) in positions {
            bounds = [
                bounds[0].min(a),
                bounds[1].min(b),
                bounds[2].max(a),
                bounds[3].max(b),
            ];
        }
        Ok(Self {
            configured: cam.0.is_some(),
            outline,
            tools,
            bounds,
            mils: enabled(F::DrillImperial),
            true_size: enabled(F::DrillTrueSize),
        })
    }
    pub fn unit(&self) -> &'static str {
        if self.mils { "mil" } else { "mm" }
    }
    pub fn length(&self, v: i64) -> String {
        let d = if self.configured { 7 } else { 4 };
        format!("{:.d$}", v as f64 / if self.mils { 25400. } else { 1e6 })
    }
    pub fn coordinates(&self) -> String {
        let unit = self.unit();
        let mut csv =
            format!("Program,Tool,Symbol,Hit,Diameter ({unit}),X ({unit}),Y ({unit})\r\n");
        for t in &self.tools {
            for (i, &(x, y)) in t.hits.iter().enumerate() {
                write!(
                    csv,
                    "{},T{:02},{},{},{},{},{}\r\n",
                    t.program,
                    t.number,
                    t.symbol,
                    i + 1,
                    self.length(t.diameter),
                    self.length(x),
                    self.length(y)
                )
                .unwrap();
            }
        }
        csv
    }
    pub fn svg(&self, bottom: bool, guide: bool) -> String {
        let d = if self.configured { 6 } else { 3 };
        let [x0, y0, x1, y1] = self.bounds;
        let project = |(x, y): (i64, i64)| {
            (
                (if bottom { x1 - x } else { x - x0 }) as f64 / 1e6 + 4.,
                (y1 - y) as f64 / 1e6 + 8.,
            )
        };
        let side = if bottom { "Bottom" } else { "Top" };
        let kind = if guide {
            "drill guide"
        } else {
            "drill drawing"
        };
        let board_h = (y1 - y0) as f64 / 1e6;
        let w = ((x1 - x0) as f64 / 1e6 + 8.).max(88.);
        let h = board_h + 17. + self.tools.len() as f64 * 3.;
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}" font-family="sans-serif"><title>{side} {kind}</title><rect width="100%" height="100%" fill="white"/><text x="3" y="4" font-size="2.6">{side} {kind}</text>"#
        );
        let points = self
            .outline
            .iter()
            .map(|&p| {
                let (x, y) = project(p);
                format!("{x:.d$},{y:.d$}")
            })
            .collect::<Vec<_>>()
            .join(" ");
        writeln!(
            svg,
            r#"<polygon points="{points}" fill="none" stroke="black" stroke-width="0.16"/>"#
        )
        .unwrap();
        for (index, t) in self.tools.iter().enumerate() {
            for &(a, b) in &t.hits {
                let (x, y) = project((a, b));
                let r = if self.true_size {
                    t.diameter as f64 / 2e6
                } else {
                    0.65
                };
                let (a, b) = (a as f64 / 1000., b as f64 / 1000.);
                writeln!(svg,r#"<g class="hit" data-program="{}" data-tool="{}" data-x-um="{a}" data-y-um="{b}" transform="translate({x:.d$} {y:.d$})"><title>{} T{:02} · {} {}</title>"#,t.program,t.number,t.program,t.number,self.length(t.diameter),self.unit()).unwrap();
                if guide {
                    writeln!(svg,r#"<path d="M -{r} 0 H {r} M 0 -{r} V {r}" stroke="black" stroke-width="0.13"/>"#).unwrap();
                } else {
                    writeln!(svg,r#"<circle r="{r}" stroke="black" fill="white" stroke-width="0.1"/><text text-anchor="middle" dominant-baseline="central" font-size="{}">{}</text>"#,r*1.45,t.symbol).unwrap();
                }
                svg.push_str("</g>\n");
            }
            writeln!(
                svg,
                r#"<text x="3" y="{}" font-size="2">{} · {} T{:02} · Ø {} {} · {} hits</text>"#,
                board_h + 15. + index as f64 * 3.,
                t.symbol,
                t.program,
                t.number,
                self.length(t.diameter),
                self.unit(),
                t.hits.len()
            )
            .unwrap();
        }
        svg.push_str("</svg>\n");
        svg
    }
}
