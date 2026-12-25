//! Assembly-side drawings use millimetres and keep lettering legible from the viewing side.
use crate::{
    assembly::{placements, population},
    variants::{escape_markup, population as effective},
};
use eda_model::{PadShape, Point, ProjectState};
use std::{collections::HashMap, fmt::Write};

const MM: f64 = 0.00000254;

pub fn drawing(state: &ProjectState, bottom: bool) -> String {
    render(state, bottom, None)
}
pub(crate) type Bodies = HashMap<eda_model::Id, [[f64; 2]; 2]>;
pub(crate) fn fragment(state: &ProjectState, bottom: bool, bodies: &mut Bodies) -> String {
    render(state, bottom, Some(bodies))
}
fn render(state: &ProjectState, bottom: bool, mut bodies: Option<&mut Bodies>) -> String {
    let fragment = bodies.is_some();
    let outline = &state.pcb.board.outline;
    let xs = outline.iter().map(|p| p.x);
    let ys = outline.iter().map(|p| p.y);
    let min_x = xs.clone().min().unwrap_or(0) as f64 * MM;
    let max_x = xs.max().unwrap_or(0) as f64 * MM;
    let min_y = ys.clone().min().unwrap_or(0) as f64 * MM;
    let max_y = ys.max().unwrap_or(0) as f64 * MM;
    let project = |p: Point| {
        let x = p.x as f64 * MM;
        (
            if bottom { max_x + min_x - x } else { x },
            -(p.y as f64) * MM,
        )
    };
    let variant = population(state, eda_model::outputs::Generator::Drawings);
    let side = if bottom { "Bottom" } else { "Top" };
    let title = format!(
        "{side} assembly · {}",
        escape_markup(variant.map_or("Base design", |v| &v.name))
    );
    let (left, top) = (min_x - 4., -max_y - 4.);
    let width = (max_x - min_x + 8.).max(36.);
    let height = max_y - min_y + 13.;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.6}mm\" height=\"{height:.6}mm\" viewBox=\"{left:.6} {top:.6} {width:.6} {height:.6}\"><title>{title}</title>\n"
    );
    if fragment {
        svg.clear();
    }
    let points = outline
        .iter()
        .map(|&at| {
            let (x, y) = project(at);
            format!("{x:.6},{y:.6}")
        })
        .collect::<Vec<_>>()
        .join(" ");
    writeln!(
        svg,
        "<polygon points=\"{points}\" fill=\"white\" stroke=\"#333\" stroke-width=\"0.16\"/>"
    )
    .unwrap();
    for cutout in state.pcb.board.primitives.iter().filter(|p| p.cut()) {
        let points = cutout
            .path()
            .into_iter()
            .map(|p| {
                let (x, y) = project(p);
                format!("{x:.6},{y:.6}")
            })
            .collect::<Vec<_>>()
            .join(" ");
        writeln!(svg,r##"<polygon class="cutout" points="{points}" fill="white" stroke="#333" stroke-width="0.16"/>"##).unwrap();
    }
    for hole in crate::geometry::nonplated_holes(state) {
        let (x, y) = project(hole.position);
        let radius = hole.diameter as f64 * MM / 2.;
        writeln!(svg,r##"<circle class="mounting-hole" cx="{x:.6}" cy="{y:.6}" r="{radius:.6}" fill="white" stroke="#555" stroke-width="0.1"/>"##).unwrap();
    }
    let footprints: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .map(|f| (f.id, f))
        .collect();
    for p in placements(state).into_iter().filter(|p| p.bottom == bottom) {
        let Some(fp) = footprints.get(&p.footprint_id) else {
            continue;
        };
        if fp.details.mounting_hole && p.hardware.as_ref().is_none_or(|h| h.exclude_from_bom) {
            continue; // Already shown with the nonplated bores.
        }
        let (fitted, comment) = effective(variant, p.source_id, p.value, p.dnp);
        let world = |at| {
            let d = crate::geometry::rotate(at, p.rotation, p.bottom);
            project(Point::new(p.position.x + d.x, p.position.y + d.y))
        };
        let (cx, cy) = project(p.position);
        let designator = escape_markup(p.designator);
        let status = if fitted { "Fitted" } else { "Not Fitted" };
        writeln!(
            svg,
            "<g id=\"p-{}\" data-fitted=\"{fitted}\"><title>{designator} · {} · {status}</title>",
            p.id,
            escape_markup(comment)
        )
        .unwrap();
        let mut bounds = (cx, cy, cx, cy);
        for pad in &fp.pads {
            let (anchor_x, anchor_y) = world(pad.position);
            if pad.custom.is_some() {
                for ring in crate::custom_land::contours(fp, pad, 0) {
                    let mut left = anchor_x;
                    let points = ring
                        .into_iter()
                        .map(|v| {
                            let (x, y) = world(v);
                            left = left.min(x);
                            bounds = (
                                bounds.0.min(x),
                                bounds.1.min(y),
                                bounds.2.max(x),
                                bounds.3.max(y),
                            );
                            format!("{x:.6},{y:.6}")
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    writeln!(svg,r##"<polygon data-pad="{}" points="{points}" fill="#dddddd" stroke="#555" stroke-width="0.09"/>"##,escape_markup(&pad.number)).unwrap();
                    if pad.number == "1" {
                        let x = left - 0.16;
                        writeln!(svg,r##"<circle class="pin-one" cx="{x:.6}" cy="{anchor_y:.6}" r="0.10" fill="#222"><title>Pad 1</title></circle>"##).unwrap();
                    }
                }
                continue;
            }
            let local =
                crate::geometry::placed_land(pad, Point::default().into(), p.rotation, p.bottom);
            let (lo, hi) = local.bounds();
            let center = local.midpoint();
            let sign = if bottom { -1. } else { 1. };
            let (x, y) = (anchor_x + sign * center.x * MM, anchor_y - center.y * MM);
            let (dx, dy) = ((hi.x - lo.x) * MM / 2., (hi.y - lo.y) * MM / 2.);
            bounds = (
                bounds.0.min(x - dx),
                bounds.1.min(y - dy),
                bounds.2.max(x + dx),
                bounds.3.max(y + dy),
            );
            let (w, h) = (pad.width as f64 * MM, pad.height as f64 * MM);
            let (x0, y0) = (x - w / 2., y - h / 2.);
            let angle = -sign * pad.frame.angle(p.rotation, p.bottom);
            if angle != 0. {
                writeln!(svg, r#"<g transform="rotate({angle} {x} {y})">"#).unwrap();
            }
            let r = match pad.shape {
                PadShape::Rectangle => 0.,
                PadShape::RoundedRectangle => {
                    pad.corner_radius.map_or(w.min(h) / 4., |r| r as f64 * MM)
                }
                PadShape::Obround | PadShape::Circle => w.min(h) / 2.,
            };
            writeln!(svg,"<rect data-pad=\"{}\" x=\"{x0:.6}\" y=\"{y0:.6}\" width=\"{w:.6}\" height=\"{h:.6}\" rx=\"{r:.6}\" fill=\"#dddddd\" stroke=\"#555\" stroke-width=\"0.09\"/>",escape_markup(&pad.number)).unwrap();
            if angle != 0. {
                svg.push_str("</g>");
            }
            let (x, y) = (anchor_x, anchor_y);
            if let Some(slot) = fp.details.slots.iter().find(|s| s.pad == pad.id)
                && let crate::geometry::Shape::Capsule(a, b, _) = crate::geometry::placed_bore(
                    pad,
                    Some(slot),
                    Point::default().into(),
                    p.rotation,
                    p.bottom,
                )
            {
                let [(ax, ay), (bx, by)] = [a, b].map(|q| (x + sign * q.x * MM, y - q.y * MM));
                let width = pad.drill as f64 * MM;
                for (color, w) in [("#777", width + 0.06), ("white", (width - 0.06).max(0.001))] {
                    writeln!(svg,r#"<line class="slot" x1="{ax}" y1="{ay}" x2="{bx}" y2="{by}" stroke="{color}" stroke-width="{w}" stroke-linecap="round"/>"#).unwrap();
                }
            } else if pad.drill > 0 {
                let radius = pad.drill as f64 * MM / 2.;
                writeln!(svg,r##"<circle class="bore" cx="{x:.6}" cy="{y:.6}" r="{radius:.6}" fill="white" stroke="#777" stroke-width="0.06"/>"##).unwrap();
            }
            if pad.number == "1" {
                let x = anchor_x + sign * center.x * MM - dx - 0.16;
                writeln!(svg,r##"<circle class="pin-one" cx="{x:.6}" cy="{y:.6}" r="0.10" fill="#222"><title>Pad 1</title></circle>"##).unwrap();
            }
        }
        if !fp.details.assembly.is_empty() {
            let outline = fp
                .details
                .assembly
                .iter()
                .map(|&at| {
                    let (x, y) = world(at);
                    bounds = (
                        bounds.0.min(x),
                        bounds.1.min(y),
                        bounds.2.max(x),
                        bounds.3.max(y),
                    );
                    format!("{x:.6},{y:.6}")
                })
                .collect::<Vec<_>>()
                .join(" ");
            writeln!(svg,r##"<polyline class="assembly-body" points="{outline}" fill="none" stroke="#333" stroke-width="0.10"/>"##).unwrap();
        }
        let mut has_fab = false;
        for d in state
            .pcb
            .board
            .drawings
            .overrides
            .get(&p.id)
            .unwrap_or(&fp.details.drawings)
            .iter()
            .filter(|d| d.layer == "F.Fab" && d.text.is_none())
        {
            has_fab = true;
            let points = d
                .path()
                .iter()
                .map(|&at| {
                    let (x, y) = world(at);
                    bounds = (
                        bounds.0.min(x),
                        bounds.1.min(y),
                        bounds.2.max(x),
                        bounds.3.max(y),
                    );
                    format!("{x:.6},{y:.6}")
                })
                .collect::<Vec<_>>()
                .join(" ");
            let fill = if d.filled { "#333" } else { "none" };
            writeln!(svg,r##"<polyline class="assembly-body" points="{points}" fill="{fill}" stroke="#333" stroke-width="{:.6}"/>"##,d.width as f64*MM).unwrap();
        }
        for line in fp
            .legend
            .iter()
            .filter(|l| !l.bottom && !has_fab && fp.details.assembly.is_empty())
        {
            let points = line
                .vertices
                .iter()
                .map(|&at| {
                    let (x, y) = world(at);
                    bounds = (
                        bounds.0.min(x),
                        bounds.1.min(y),
                        bounds.2.max(x),
                        bounds.3.max(y),
                    );
                    format!("{x:.6},{y:.6}")
                })
                .collect::<Vec<_>>()
                .join(" ");
            writeln!(svg,"<polyline points=\"{points}\" fill=\"none\" stroke=\"#333\" stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-width=\"{:.6}\"/>",line.width as f64*MM).unwrap();
        }
        let (x0, y0, x1, y1) = (
            bounds.0 - 0.2,
            bounds.1 - 0.2,
            bounds.2 + 0.2,
            bounds.3 + 0.2,
        );
        if !fitted {
            writeln!(svg,"<path d=\"M{x0:.6} {y0:.6}L{x1:.6} {y1:.6}M{x0:.6} {y1:.6}L{x1:.6} {y0:.6}\" stroke=\"#b52231\" stroke-width=\"0.25\"/>").unwrap();
        }
        if let Some(map) = bodies.as_deref_mut() {
            map.insert(p.id, [[x0, y0], [x1, y1]]);
            svg.push_str("</g>");
            continue;
        }
        writeln!(svg,"<text x=\"{x0:.6}\" y=\"{:.6}\" font-family=\"sans-serif\" font-size=\"1.1\">{designator}</text></g>",y0-0.25).unwrap();
    }
    if fragment {
        return svg;
    }
    // Fit even a long variant name into the margin without changing the artwork scale.
    let caption = format!("{side} assembly");
    writeln!(svg,"<text x=\"{min_x:.6}\" y=\"{:.6}\" font-family=\"sans-serif\" font-size=\"1.5\">{caption}</text>",-min_y+3.).unwrap();
    let label = variant.map_or("Base design", |v| v.name.as_str());
    let font_size = 1.4_f64.min((width - 8.) / (label.chars().count().max(1) as f64));
    writeln!(svg,"<text x=\"{min_x:.6}\" y=\"{:.6}\" font-family=\"sans-serif\" font-size=\"{font_size:.4}\">{}</text></svg>",-min_y+5.,escape_markup(label)).unwrap();
    svg
}
