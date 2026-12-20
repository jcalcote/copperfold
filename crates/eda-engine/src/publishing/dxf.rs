//! Explicitly bounded, planar DXF geometry exchange. Paper origin is lower left.
use super::*;
type Pair<'a> = (i32, &'a str);
fn field<'a>(r: &[Pair<'a>], code: i32) -> Result<&'a str> {
    r.iter()
        .find(|p| p.0 == code)
        .map(|p| p.1)
        .with_context(|| format!("DXF field {code} required"))
}
fn num(v: &str) -> Result<f64> {
    let n = v.parse::<f64>()?;
    ensure!(n.is_finite(), "Invalid DXF number");
    Ok(n)
}
impl DrawingSheet {
    pub fn import_dxf(&mut self, data: &str, scale: f64, offset: XY) -> Result<usize> {
        ensure!(
            data.len() <= 8_000_000 && data.is_ascii() && (0.001..=1000.).contains(&scale),
            "Use ASCII DXF up to 8 MB and a positive scale"
        );
        let mut lines = data.lines();
        let mut pairs = vec![];
        while let Some(code) = lines.next() {
            ensure!(pairs.len() < 250000, "Too many DXF records");
            pairs.push((
                code.trim().parse::<i32>()?,
                lines.next().context("Incomplete DXF pair")?.trim(),
            ));
        }
        let units = match pairs
            .windows(2)
            .find(|p| p[0] == (9, "$INSUNITS"))
            .map(|p| p[1].1)
        {
            Some("1") => 25.4,
            Some("4" | "0") | None => 1.,
            Some("5") => 10.,
            Some("6") => 1000.,
            _ => anyhow::bail!("Unsupported DXF units"),
        };
        let z = scale * units;
        let xy = |x: f64, y: f64| [x * z + offset[0], self.size[1] - y * z - offset[1]];
        let first = pairs
            .windows(2)
            .position(|p| p == [(0, "SECTION"), (2, "ENTITIES")])
            .context("No ENTITIES section")?
            + 2;
        let end = pairs[first..]
            .iter()
            .position(|p| *p == (0, "ENDSEC"))
            .context("Missing ENDSEC")?
            + first;
        let mut items = vec![];
        for r in pairs[first..end].chunk_by(|_, next| next.0 != 0) {
            let n = |code| num(field(r, code)?);
            let pt = |i| -> Result<XY> { Ok(xy(n(10 + i)?, n(20 + i)?)) };
            for &(code, v) in r {
                match code {
                    30 | 31 | 38 | 39 | 42 | 67 | 210 | 220 => ensure!(
                        num(v)? == 0.,
                        "Only flat model-space geometry without bulges is supported"
                    ),
                    230 => ensure!(num(v)? == 1., "Unsupported extrusion"),
                    _ => (),
                }
            }
            let shape = |kind, points: &[XY]| {
                Object::graphic_from(kind, points).context("Degenerate or too small DXF geometry")
            };
            match r[0].1 {
                "LINE" => items.push(shape(Kind::Line, &[pt(0)?, pt(1)?])?),
                "CIRCLE" | "ARC" => {
                    let [x, y] = pt(0)?;
                    let radius = n(40)? * z;
                    ensure!(radius >= 0.5, "Minimum radius is 0.5 mm");
                    let mut o = shape(Kind::Circle, &[[x, y], [x + radius, y]])?;
                    if r[0].1 == "ARC" {
                        o.kind = Kind::Arc;
                        o.graphic.start = n(50)?.rem_euclid(360.);
                        o.graphic.sweep = (n(51)? - n(50)?).rem_euclid(360.);
                        ensure!(o.graphic.sweep > 0., "Zero arc sweep");
                    }
                    items.push(o);
                }
                "LWPOLYLINE" => {
                    for &(code, v) in r {
                        if matches!(code, 40 | 41 | 43) {
                            ensure!(num(v)? == 0., "Wide polylines are unsupported");
                        }
                    }

                    let mut pts = vec![];
                    let mut x = None;
                    for &(k, v) in r {
                        if k == 10 {
                            ensure!(x.is_none(), "Missing vertex Y");
                            x = Some(num(v)?);
                        }
                        if k == 20 {
                            pts.push(xy(x.take().context("Missing vertex X")?, num(v)?));
                        }
                    }
                    ensure!(
                        x.is_none()
                            && (2..=4096).contains(&pts.len())
                            && n(90)? == pts.len() as f64,
                        "Invalid vertex count"
                    );
                    if field(r, 70).unwrap_or("0").parse::<u16>()? & 1 == 1 {
                        if pts.first() == pts.last() {
                            pts.pop();
                        }
                        let rectangular = pts.len() == 4
                            && pts[0] != pts[2]
                            && pts[1] != pts[3]
                            && (0..4).all(|i| {
                                let a = pts[i];
                                let b = pts[(i + 1) % 4];
                                let c = pts[(i + 2) % 4];
                                a != b
                                    && (a[0] == b[0] && b[1] == c[1]
                                        || a[1] == b[1] && b[0] == c[0])
                            })
                            && (pts[0][0] - pts[2][0]).abs() >= 1.
                            && (pts[0][1] - pts[2][1]).abs() >= 1.;
                        let mut o = if rectangular {
                            shape(Kind::Rectangle, &[pts[0], pts[2]])?
                        } else {
                            shape(Kind::Region, &pts)?
                        };
                        o.graphic.filled = false;
                        items.push(o);
                    } else {
                        for segment in pts.windows(2) {
                            items.push(shape(Kind::Line, segment)?);
                        }
                    }
                }
                "TEXT" => {
                    for code in [50, 51, 71, 72, 73] {
                        ensure!(
                            num(field(r, code).unwrap_or("0"))? == 0.,
                            "Only horizontal baseline text supported"
                        );
                    }
                    let text = field(r, 1)?;
                    ensure!(
                        !text.is_empty() && !text.contains(['{', '}']) && text.len() <= 4096,
                        "Invalid literal text"
                    );
                    let mm = n(40)? * z;
                    ensure!((0.5..=30.).contains(&mm), "Unsupported text height");
                    let [x, y] = pt(0)?;
                    let mut o = Object::new(Kind::Note, [x, y - mm]);
                    o.text = text.into();
                    o.title.font = Some(TitleFont {
                        mm,
                        ..Default::default()
                    });
                    o.size = [
                        (mm * (text.len() + 1) as f64).min(self.size[0] - x),
                        (mm * 1.5).max(1.),
                    ];
                    items.push(o);
                }
                k => anyhow::bail!("Unsupported DXF entity {k}. No objects imported."),
            }
            ensure!(
                items.len() + self.items.len() <= 2048,
                "Too many objects on sheet"
            );
        }
        ensure!(!items.is_empty(), "No DXF geometry");
        for o in &items {
            ensure!(
                o.graphic.valid()
                    && (0..2).all(|i| o.at[i] >= -0.000001
                        && o.size[i] >= 1.
                        && o.at[i] + o.size[i] <= self.size[i] + 0.000001),
                "Geometry outside sheet. Adjust scale or offset."
            );
        }
        let count = items.len();
        self.items.extend(items);
        Ok(count)
    }
    pub fn graphics_dxf(&self) -> Result<String> {
        let mut out = String::from(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n",
        );
        let mut count = 0;
        for o in self.items.iter().filter(|o| o.kind.graphical()) {
            let [x, y] = o.at;
            let h = self.size[1];
            let (name, class) = match o.kind {
                Kind::Line => ("LINE", "AcDbLine"),
                Kind::Arc if o.graphic.sweep.abs() < 360. => ("ARC", "AcDbCircle"),
                Kind::Circle | Kind::Arc => ("CIRCLE", "AcDbCircle"),
                Kind::Region | Kind::Rectangle => ("LWPOLYLINE", "AcDbPolyline"),
                _ => anyhow::bail!("Pictures cannot be exported as DXF graphics"),
            };
            count += 1;
            writeln!(
                out,
                "0\n{name}\n5\n{:X}\n100\nAcDbEntity\n8\n0\n100\n{class}",
                count + 256
            )?;
            if name == "LINE" {
                let pts = o.graphic_points();
                ensure!(pts.len() == 2, "Invalid line");
                writeln!(
                    out,
                    "10\n{}\n20\n{}\n11\n{}\n21\n{}",
                    pts[0][0],
                    h - pts[0][1],
                    pts[1][0],
                    h - pts[1][1]
                )?;
            } else if name == "LWPOLYLINE" {
                let mut pts = o.graphic_points();
                if pts.first() == pts.last() {
                    pts.pop();
                }
                writeln!(out, "90\n{}\n70\n1", pts.len())?;
                for [x, y] in pts {
                    writeln!(out, "10\n{x}\n20\n{}", h - y)?;
                }
            } else {
                let r = o.size[0] / 2.;
                writeln!(out, "10\n{}\n20\n{}\n40\n{r}", x + r, h - y - r)?;
                if name == "ARC" {
                    let start = o.graphic.start + o.graphic.sweep.min(0.);
                    writeln!(
                        out,
                        "100\nAcDbArc\n50\n{}\n51\n{}",
                        start.rem_euclid(360.),
                        (start + o.graphic.sweep.abs()).rem_euclid(360.)
                    )?;
                }
            }
        }
        ensure!(
            count > 0,
            "No line, circle, arc, rectangle or region on this sheet"
        );
        out.push_str("0\nENDSEC\n0\nEOF\n");
        Ok(out)
    }
}
