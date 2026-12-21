use super::*;
use crate::{
    export::{Item, plot_items},
    geometry::P,
};
#[derive(Debug, Clone, Copy)]
pub(super) struct Board {
    pub origin: XY,
    pub size: XY,
    pub mirror: bool,
}
impl Board {
    pub fn new(s: &ProjectState, mirror: bool) -> Result<Self> {
        let outline = &s.pcb.board.outline;
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for &pt in outline {
            let [x, y] = xy(pt);
            for (i, v) in [x, -y].into_iter().enumerate() {
                low[i] = low[i].min(v);
                high[i] = high[i].max(v);
            }
        }
        let size = [high[0] - low[0], high[1] - low[1]];
        ensure!(size.iter().all(|w| *w > 0.), "A board outline is required");
        Ok(Self {
            origin: low,
            size,
            mirror,
        })
    }
    pub fn point(&self, p: P) -> XY {
        let x = p.x * MM - self.origin[0];
        [
            if self.mirror { self.size[0] - x } else { x },
            -p.y * MM - self.origin[1],
        ]
    }
    pub fn draw(
        &self,
        p: &mut Page,
        s: &ProjectState,
        layers: &[String],
        holes: Option<u64>,
    ) -> Result<()> {
        ensure!(
            eda_model::OutputJob::valid_layers(layers),
            "Invalid print layers"
        );
        let art = crate::artwork::placed(s);
        for layer in layers {
            if let Some(l) = eda_model::Layer::from_plot(layer) {
                ensure!(l.bit() & s.pcb.board.mask() != 0, "Missing layer {layer}");
            }
            let color = match layer.as_str() {
                "top_copper" => "#b02d29",
                "bottom_copper" => "#265891",
                "top_silkscreen" | "bottom_silkscreen" => "#102327",
                "board_outline" | "mechanical_1" => "#111111",
                _ if layer.ends_with("_mask") => "#27816e",
                _ if layer.ends_with("_paste") => "#806497",
                _ => "#9c6e25",
            };
            let paint = p.tint(color);
            for item in plot_items(s, layer, &art)? {
                match item {
                    Item::Region(ref points) | Item::Clear(ref points) => {
                        let fill = if matches!(item, Item::Clear(_)) {
                            "white"
                        } else {
                            color
                        };
                        p.path(
                            &points.iter().map(|&q| self.point(q)).collect::<Vec<_>>(),
                            "none",
                            0.,
                            fill,
                        );
                    }
                    Item::Draw { width, from, to } => {
                        p.line(self.point(from), self.point(to), color, width * MM)
                    }
                    Item::Flash {
                        shape,
                        width,
                        height,
                        at,
                    } => self.flash(
                        p,
                        at,
                        [width, height],
                        if shape == "C" { width / 2. } else { 0. },
                        &paint,
                    ),
                    Item::RoundedFlash {
                        width,
                        height,
                        radius,
                        at,
                    } => self.flash(p, at, [width, height], radius, &paint),
                }
            }
        }
        if let Some(mask) = holes {
            for group in drills::groups(s)?
                .into_iter()
                .filter(|g| g.layers & mask != 0)
            {
                for &(center, slot) in &group.hits {
                    if let Some((a, b)) = slot {
                        // SVG round caps describe the same swept tool as NC G85.
                        p.line(self.point(a), self.point(b), "black", group.width + 0.05);
                        p.line(
                            self.point(a),
                            self.point(b),
                            "white",
                            (group.width - 0.05).max(0.001),
                        );
                    } else {
                        let [cx, cy] = self.point(center);
                        let radius = group.width / 2.;
                        let _ = write!(
                            p.svg,
                            r#"<circle cx="{cx}" cy="{cy}" r="{radius}" fill="white" stroke="black" stroke-width="0.05"/>"#
                        );
                    }
                }
            }
        }
        Ok(())
    }
    fn flash(&self, p: &mut Page, at: P, d: XY, r: f64, paint: &str) {
        let [cx, cy] = self.point(at);
        let [w, h] = d.map(|v| v * MM);
        let _ = write!(
            p.svg,
            r#"<rect x="{}" y="{}" width="{w}" height="{h}" rx="{}" fill="{paint}"/>"#,
            cx - w / 2.,
            cy - h / 2.,
            r * MM
        );
    }
}
pub fn print(s: &ProjectState, settings: &Print) -> Result<Page> {
    s.manifest
        .require(&[eda_model::DocumentKind::Pcb])
        .map_err(anyhow::Error::msg)?;
    let b = Board::new(s, settings.mirror)?;
    let mut f = settings.clone();
    f.paper.get_or_insert([297., 210.]);
    ensure!(!f.layers.is_empty(), "Select one or more layers");
    let (size, origin, scale) = f.layout(b.size.map(|v| v + 0.2))?;
    let mut p = Page::new(format!("{} · PCB", s.manifest.name), size, f.color);
    p.group(origin.map(|v| v + 0.1 * scale), scale);
    let mask = f
        .layers
        .iter()
        .filter_map(|l| {
            eda_model::Layer::from_plot(l).map(|v| v.bit()).or_else(|| {
                if l.starts_with("top_") {
                    Some(1)
                } else if l.starts_with("bottom_") {
                    Some(2)
                } else {
                    None
                }
            })
        })
        .fold(0, |a, b| a | b);
    b.draw(
        &mut p,
        s,
        &f.layers,
        f.holes.then_some(if mask == 0 { u64::MAX } else { mask }),
    )?;
    p.end();
    Ok(p.finish())
}
