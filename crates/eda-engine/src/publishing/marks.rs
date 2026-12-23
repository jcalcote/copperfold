//! Presentation annotations. No inferred manufacturing requirements.
use super::*;
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Control {
    pub characteristic: Characteristic,
    pub tolerance: String,
    pub diameter: bool,
    pub references: String,
    pub datums: Vec<Id>,
    pub edge_fraction: Option<f64>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Characteristic {
    #[default]
    Position,
    Flatness,
    Parallelism,
    Perpendicularity,
    Circularity,
    Straightness,
}
impl Control {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}
fn datum(text: &str) -> bool {
    (1..=2).contains(&text.len()) && text.bytes().all(|v| v.is_ascii_uppercase())
}
pub(super) fn draw(
    p: &mut Page,
    sh: &DrawingSheet,
    o: &Object,
    a: XY,
    edge: Option<[XY; 2]>,
) -> Result<()> {
    let [x, y] = o.at;
    let ink = "#1c5571";
    let label_start;
    let mut end = o.at;
    let mut start = a;
    match o.kind {
        Kind::Datum => {
            ensure!(datum(&o.text), "Enter a datum letter");
            ensure!(
                sh.items
                    .iter()
                    .filter(|i| i.kind == Kind::Datum && i.text == o.text)
                    .count()
                    == 1,
                "Duplicate datum letter"
            );
            let dx = x - a[0];
            let dy = y - a[1];
            let len = dx.hypot(dy);
            ensure!(len > 7., "Move datum away from its source");
            let [b, c] = edge.context("Pick a board edge")?;
            let norm = (c[0] - b[0]).hypot(c[1] - b[1]);
            ensure!(norm > 0., "Degenerate edge");
            let (mut u, mut v) = ((b[1] - c[1]) / norm, (c[0] - b[0]) / norm);
            if u * dx + v * dy < 0. {
                u = -u;
                v = -v;
            }

            start = [a[0] + u * 3., a[1] + v * 3.];
            p.path(
                &[
                    [a[0] - v * 1.6, a[1] + u * 1.6],
                    [a[0] + v * 1.6, a[1] - u * 1.6],
                    start,
                ],
                ink,
                0.2,
                ink,
            );
            let (u, v) = (x - start[0], y - start[1]);
            end = [
                x - u * 4. / u.abs().max(v.abs()),
                y - v * 4. / u.abs().max(v.abs()),
            ];
            label_start = p.svg.len();
            p.group([0., 0.], 1.);
            p.rect([x - 4., y - 4.], [8., 8.], ink, "white");
            p.text([x - 1.1 * o.text.len() as f64, y + 1.1], &o.text, 3.2, ink);
        }
        Kind::SurfaceFinish => {
            ensure!(
                !o.text.trim().is_empty() && o.text.lines().count() == 1,
                "Enter the surface finish"
            );
            label_start = p.svg.len();
            p.group([0., 0.], 1.);
            p.path(
                &[
                    [x - 2., y - 3.5],
                    [x, y],
                    [x + 4., y - 7.],
                    [x + 13., y - 7.],
                ],
                ink,
                0.3,
                "none",
            );
            p.text([x + 4., y - 8.], &o.text, 3., ink);
        }
        Kind::FeatureControl => {
            use Characteristic::*;
            let c = &o.control;
            ensure!(
                c.tolerance.len() <= 12
                    && c.tolerance.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                    && c.tolerance.parse::<f64>().is_ok_and(|v| v > 0.),
                "Enter a positive tolerance in mm"
            );
            let refs = c.references.split_whitespace().collect::<Vec<_>>();
            ensure!(refs.len() <= 3, "Use up to three datum letters");
            ensure!(
                c.datums.len() == refs.len(),
                "Reattach the datum references"
            );
            if matches!(c.characteristic, Parallelism | Perpendicularity) {
                ensure!(!refs.is_empty(), "Orientation requires a datum");
            }
            if matches!(c.characteristic, Flatness | Circularity | Straightness) {
                ensure!(refs.is_empty(), "Form controls cannot reference datums");
            }
            for (i, k) in refs.iter().enumerate() {
                ensure!(
                    datum(k)
                        && !refs[..i].contains(k)
                        && sh
                            .items
                            .iter()
                            .filter(|t| t.kind == Kind::Datum && t.text == *k)
                            .count()
                            == 1
                        && sh
                            .items
                            .iter()
                            .any(|t| t.id == c.datums[i] && t.kind == Kind::Datum && t.text == *k),
                    "Missing or repeated datum {k}"
                );
            }
            let value = format!("{}{}", if c.diameter { "Ø" } else { "" }, c.tolerance);
            let size = 8. + (4. + 2.25 * value.len() as f64).max(12.);
            let w = size + 8. * refs.len() as f64;
            let left = if a[0] > x { x - w } else { x };
            p.circle(a, 0.4, ink, ink);
            label_start = p.svg.len();
            p.group([0., 0.], 1.);
            p.rect([left, y - 4.], [w, 8.], ink, "white");
            let mut stroke = |u: f64, v: f64, j: f64, k: f64| {
                p.line([left + 4. + u, y + v], [left + 4. + j, y + k], ink, 0.25)
            };
            stroke(4., -4., 4., 4.);
            match c.characteristic {
                Position => {
                    stroke(-3., 0., 3., 0.);
                    stroke(0., -3., 0., 3.);
                    p.circle([left + 4., y], 2., ink, "none");
                }
                Circularity => p.circle([left + 4., y], 2.2, ink, "none"),
                Flatness => p.path(
                    &[
                        [left + 1., y + 1.4],
                        [left + 3., y - 1.4],
                        [left + 7., y - 1.4],
                        [left + 5., y + 1.4],
                        [left + 1., y + 1.4],
                    ],
                    ink,
                    0.25,
                    "none",
                ),
                Straightness => stroke(-2.6, 0., 2.6, 0.),
                Parallelism => {
                    stroke(-2.4, 2., 0.4, -2.);
                    stroke(-0.4, 2., 2.4, -2.);
                }
                Perpendicularity => {
                    stroke(-2.5, 2., 2.5, 2.);
                    stroke(0., 2., 0., -2.4);
                }
            }
            p.text([left + 10., y + 1.1], &value, 3., ink);
            for (i, key) in refs.iter().enumerate() {
                let col = left + size + i as f64 * 8.;
                p.line([col, y - 4.], [col, y + 4.], ink, 0.2);
                p.text([col + 2., y + 1.1], key, 3., ink);
            }
        }
        _ => unreachable!(),
    }
    p.end();
    p.annotations
        .entry(o.id)
        .or_default()
        .lines
        .push([start, end]);
    let label = p.svg.split_off(label_start);
    p.line(start, end, ink, 0.18);
    p.svg.push_str(&label);
    Ok(())
}
