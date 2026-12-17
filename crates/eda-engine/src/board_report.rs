use eda_model::{Point, ProjectState, pcb::Track};
use std::fmt::Write;

const MM_PER_NATIVE: f64 = 0.00000254;

fn dimensions(outline: &[Point]) -> (f64, f64, f64) {
    let Some(origin) = outline.first() else {
        return (0., 0., 0.);
    };
    let (mut width, mut height) = ((origin.x, origin.x), (origin.y, origin.y));
    let mut twice_area = 0.;
    for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        width = (width.0.min(a.x), width.1.max(a.x));
        height = (height.0.min(a.y), height.1.max(a.y));
        let relative =
            |v: i64, base: i64| (i128::from(v) - i128::from(base)) as f64 * MM_PER_NATIVE;
        twice_area += relative(a.x, origin.x) * relative(b.y, origin.y)
            - relative(a.y, origin.y) * relative(b.x, origin.x);
    }
    (
        width.1.abs_diff(width.0) as f64 * MM_PER_NATIVE,
        height.1.abs_diff(height.0) as f64 * MM_PER_NATIVE,
        twice_area.abs() / 2.,
    )
}
pub fn track_length_mm(track: &Track) -> f64 {
    track
        .vertices
        .windows(2)
        .map(|p| {
            (p[0].x.abs_diff(p[1].x) as f64).hypot(p[0].y.abs_diff(p[1].y) as f64) * MM_PER_NATIVE
        })
        .sum()
}
pub fn board_information(state: &ProjectState) -> String {
    let pcb = &state.pcb;
    let (w, h, area) = dimensions(&pcb.board.outline);
    let mut text = format!(
        "{}\nBoard extents    {w:.3} × {h:.3} mm\nBoard area       {area:.3} mm²\nCopper layers    {}\nComponents       {}\nNets             {}\nPads             {}\nVias             {}\nNonplated holes  {}\n",
        state.manifest.name,
        pcb.board.copper_layers,
        pcb.components.len(),
        pcb.nets.len(),
        pcb.pads.len(),
        pcb.vias.len(),
        crate::geometry::nonplated_holes(state).len()
    );
    for layer in pcb.board.layers() {
        let name = pcb.board.title(layer);
        let name = name.strip_suffix(" Layer").unwrap_or(&name);
        let mut count = 0;
        let mut length = 0.;
        for t in pcb.tracks.iter().filter(|t| t.layer == layer) {
            count += 1;
            length += track_length_mm(t);
        }
        for arc in pcb
            .board
            .primitives
            .iter()
            .filter(|o| o.routed && o.layers() == layer.bit())
        {
            let [c, edge, start, end] = arc.points[..] else {
                continue;
            };
            let vector = |p: Point| (p.x as f64 - c.x as f64, p.y as f64 - c.y as f64);
            let angle = |p| {
                let (x, y) = vector(p);
                y.atan2(x)
            };
            let (x, y) = vector(edge);
            let direction = if arc.clockwise { -1. } else { 1. };
            let sweep = ((angle(end) - angle(start)) * direction).rem_euclid(std::f64::consts::TAU);
            length += x.hypot(y)
                * MM_PER_NATIVE
                * if sweep < 1e-12 {
                    std::f64::consts::TAU
                } else {
                    sweep
                };
            count += 1;
        }
        writeln!(text, "{name:<6} copper    {count} tracks, {length:.3} mm").unwrap();
    }
    text
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concave_area_is_translation_and_winding_invariant() {
        let mut points = [(0, 0), (3, 0), (3, 1), (1, 1), (1, 2), (0, 2)]
            .map(|(x, y)| Point::new(10000000 + x * 1000000, -3000000 + y * 1000000));
        for _ in 0..2 {
            let (w, h, a) = dimensions(&points);
            assert!(
                (w - 7.62).abs() < 1e-9
                    && (h - 5.08).abs() < 1e-9
                    && (a - 4. * 2.54 * 2.54).abs() < 1e-9
            );
            points.reverse();
        }
    }
}
