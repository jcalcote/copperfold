use super::*;
use anyhow::{Context, Result, bail, ensure};

const MACRO: &str = "%AMRoundedPad*
$4=$1/2-$3*
$5=$2/2-$3*
21,1,$1,$5x2,0,0,0*
21,1,$4x2,$2,0,0,0*
1,1,$3x2,$4,$5*
1,1,$3x2,0-$4,$5*
1,1,$3x2,$4,0-$5*
1,1,$3x2,0-$4,0-$5*%";

fn number(s: &str) -> Result<u32> {
    ensure!(
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()),
        "expected digits"
    );
    Ok(s.parse()?)
}
fn tool(s: &str, min: u32) -> Result<u32> {
    let n = number(s)?;
    ensure!((min..=99999).contains(&n), "invalid tool number");
    Ok(n)
}
impl Format {
    fn new(inch: bool, a: &str, b: &str, suppression: &'static str) -> Result<Self> {
        let (whole, decimal) = (number(a)?, number(b)?);
        ensure!(
            (1..=4).contains(&whole) && (1..=6).contains(&decimal),
            "unsupported coordinate format"
        );
        let unit_pm = if inch { INCH } else { MM };
        Ok(Self {
            whole,
            decimal,
            unit_pm,
            tick_pm: unit_pm / 10i64.pow(decimal),
            suppression,
        })
    }
    fn field(self, s: &str) -> Result<i64> {
        let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
        let width = (self.whole + self.decimal) as usize;
        ensure!(
            digits.len() <= width && (self.suppression != "keep" || digits.len() == width),
            "incorrect coordinate width"
        );
        ensure!(
            !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()),
            "invalid coordinate"
        );
        let pad = if self.suppression == "trailing" {
            width - digits.len()
        } else {
            0
        };
        Ok(s.parse::<i64>()? * 10i64.pow(pad as u32) * self.tick_pm)
    }
    fn point(self, s: &str) -> Result<Point> {
        let (x, y) = s
            .strip_prefix('X')
            .and_then(|v| v.split_once('Y'))
            .context("expected X and Y")?;
        Ok(Point(self.field(x)?, self.field(y)?))
    }
    // Tool precision is explicit and independent of X2 coordinate padding.
    // Cap it at the coarsest grid exported in these units.
    fn dimension_tick(self, validated: &str) -> i64 {
        let places = validated
            .split_once('.')
            .map_or(0, |(_, digits)| digits.len());
        self.unit_pm / 10i64.pow((places as u32).max(if self.unit_pm == MM { 2 } else { 3 }))
    }
    fn size(self, s: &str) -> Result<i64> {
        let (a, b) = match s.split_once('.') {
            Some((a, b)) => {
                ensure!(!b.is_empty(), "incomplete dimension");
                (a, b)
            }
            None => (s, ""),
        };
        ensure!(
            b.len() <= if self.unit_pm == MM { 6 } else { 8 },
            "excess dimension precision"
        );
        let n = i64::from(number(a)?);
        ensure!(n < 1000, "dimension out of range");
        let size = n * self.unit_pm
            + if b.is_empty() {
                0
            } else {
                i64::from(number(b)?) * (self.unit_pm / 10i64.pow(b.len() as u32))
            };
        ensure!(size > 0, "zero dimension");
        Ok(size)
    }
}
fn aperture(s: &str, fmt: Format, rounded: bool, turned: bool) -> Result<(u32, Aperture)> {
    let (spec, args) = s.split_once(',').context("missing dimensions")?;
    let i = spec
        .find(|c: char| !c.is_ascii_digit())
        .context("missing shape")?;
    let n = tool(&spec[..i], 10)?;
    let (args, angle) = if turned && spec[i..].starts_with("Turn") {
        let (dims, angle) = args.rsplit_once('X').context("missing rotation")?;
        ensure!(
            angle.bytes().all(|c| c.is_ascii_digit() || c == b'.'),
            "invalid rotation"
        );
        let a = angle.parse::<f64>()?;
        ensure!((0.0..360.).contains(&a), "invalid rotation");
        (dims, a)
    } else {
        (args, 0.)
    };
    let dims = args
        .split('X')
        .take(4)
        .map(|v| fmt.size(v))
        .collect::<Result<Vec<_>>>()?;
    let (shape, width, height, radius) = match (&spec[i..], dims.as_slice()) {
        ("TurnRect", [w, h]) if turned => ("Rectangle", *w, *h, 0),
        ("TurnOval", [w, h]) if turned && w > h => ("Obround", *w, *h, *h / 2),
        ("TurnRound", [w, h, r]) if turned && 2 * r < *w.min(h) => ("RoundedPad", *w, *h, *r),
        ("C", [d]) => ("Circle", *d, *d, *d / 2),
        ("R", [w, h]) => ("Rectangle", *w, *h, 0),
        ("O", [w, h]) => ("Obround", *w, *h, w.min(h) / 2),
        ("RoundedPad", [w, h, r]) if rounded && 2 * r <= *w.min(h) => ("RoundedPad", *w, *h, *r),
        _ => bail!("unsupported aperture or invalid dimensions"),
    };
    let mut fields = args.split('X');
    let w = fields.next().unwrap();
    let h = fields.next().unwrap_or(w);
    Ok((
        n,
        Aperture {
            angle,
            dimension_ticks_pm: [fmt.dimension_tick(w), fmt.dimension_tick(h)],
            shape,
            width,
            height,
            radius,
        },
    ))
}
fn drill(l: &mut Layer, lines: &[&str]) -> Result<()> {
    ensure!(
        lines.first() == Some(&"M48") && lines.last() == Some(&"M30"),
        "expected M48 … M30"
    );
    let mut it = lines[1..lines.len() - 1].iter().copied();
    let a = it.next().context("missing header")?;
    let b = it.next().context("missing format")?;
    let (units, format) = if a.starts_with(';') { (b, a) } else { (a, b) };
    let (whole, decimal) = format
        .strip_prefix(";FILE_FORMAT=")
        .and_then(|s| s.split_once(':'))
        .context("missing FILE_FORMAT")?;
    let (unit, zeroes) = units.split_once(',').unwrap_or((units, ""));
    ensure!(
        matches!(unit, "METRIC" | "INCH") && !units.ends_with(','),
        "invalid units"
    );
    l.format = Format::new(
        unit == "INCH",
        whole,
        decimal,
        match zeroes {
            "" => "keep",
            "TZ" => "leading",
            "LZ" => "trailing",
            _ => bail!("invalid suppression"),
        },
    )?;
    ensure!(
        it.next() == Some("FMAT,2") && it.next() == Some("G90"),
        "expected FMAT,2 and G90"
    );
    loop {
        let s = it.next().context("unterminated tool table")?;
        if s == "%" {
            break;
        }
        let (n, d) = s
            .strip_prefix('T')
            .and_then(|s| s.split_once('C'))
            .context("invalid tool definition")?;
        let literal = d;
        let d = l.format.size(d)?;
        ensure!(
            l.tools
                .insert(
                    tool(n, 1)?,
                    Aperture {
                        angle: 0.,
                        shape: "Drill",
                        dimension_ticks_pm: [l.format.dimension_tick(literal); 2],
                        width: d,
                        height: d,
                        radius: d / 2
                    }
                )
                .is_none(),
            "duplicate tool"
        );
    }
    let mut selected = None;
    for line in it {
        if let Some(n) = line.strip_prefix('T') {
            let n = tool(n, 1)?;
            ensure!(l.tools.contains_key(&n), "undefined tool T{n}");
            selected = Some(n);
            continue;
        }
        let (start, end) = line
            .split_once("G85")
            .map_or((line, None), |(a, b)| (a, Some(b)));
        let a = l.format.point(start)?;
        let kind = if let Some(b) = end {
            let b = l.format.point(b)?;
            ensure!(a != b, "collapsed slot");
            Kind::Slot(a, b)
        } else {
            Kind::Hit(a)
        };
        l.features.push(Feature {
            kind,
            tool: selected.context("no selected tool")?,
            clear: false,
        });
    }
    Ok(())
}
fn function(s: &str) -> Result<(Role, usize)> {
    use Role::*;
    Ok(match s.split(',').take(4).collect::<Vec<_>>().as_slice() {
        ["Copper", n, side] => {
            let n = number(n.strip_prefix('L').context("missing layer index")?)? as usize;
            ensure!((1..=64).contains(&n), "layer out of range");
            (
                match *side {
                    "Top" => Top,
                    "Bot" => Bottom,
                    "Inr" => Inner,
                    _ => bail!("invalid copper side"),
                },
                n,
            )
        }
        ["Profile", "NP"] => (Profile, 0),
        ["Other", "Mechanical"] => (Mechanical, 0),
        ["Soldermask", "Top"] => (TopMask, 0),
        ["Soldermask", "Bot"] => (BottomMask, 0),
        ["Legend", "Top"] => (TopLegend, 0),
        ["Legend", "Bot"] => (BottomLegend, 0),
        ["Paste", "Top"] => (TopPaste, 0),
        ["Paste", "Bot"] => (BottomPaste, 0),
        _ => bail!("unsupported file function"),
    })
}
// Exact segment tests after sorting by left endpoint. Cap total candidates
// across all contours in a file, including adversarial vertical edge runs.
pub(super) fn check_contour(points: &[Point], budget: &mut usize) -> Result<()> {
    let n = points.len();
    let edge = |i: usize| (points[i], points[(i + 1) % n]);
    let orient = |a: Point, b: Point, c: Point| {
        Point(b.0 - a.0, b.1 - a.1)
            .cross(Point(c.0 - a.0, c.1 - a.1))
            .signum()
    };
    let mut ids = (0..n).collect::<Vec<_>>();
    ids.sort_unstable_by_key(|&i| {
        let (a, b) = edge(i);
        a.0.min(b.0)
    });
    for (k, &i) in ids.iter().enumerate() {
        let (a, b) = edge(i);
        let next = points[(i + 2) % n];
        if orient(a, b, next) == 0 {
            ensure!(
                (b.0 - a.0) as i128 * (next.0 - b.0) as i128
                    + (b.1 - a.1) as i128 * (next.1 - b.1) as i128
                    > 0,
                "folded region edge"
            );
        }
        for &j in &ids[k + 1..] {
            let (c, d) = edge(j);
            if c.0.min(d.0) > a.0.max(b.0) {
                break;
            }
            *budget = budget
                .checked_sub(1)
                .context("region intersection check limit exceeded")?;
            if (i + 1) % n == j
                || (j + 1) % n == i
                || c.1.min(d.1) > a.1.max(b.1)
                || a.1.min(b.1) > c.1.max(d.1)
            {
                continue;
            }
            ensure!(
                orient(a, b, c) * orient(a, b, d) > 0 || orient(c, d, a) * orient(c, d, b) > 0,
                "self-intersecting region"
            );
        }
    }
    Ok(())
}
fn gerber(l: &mut Layer, lines: &[&str]) -> Result<()> {
    ensure!(lines.last() == Some(&"M02*"), "missing M02 terminator");
    let mut lines = lines[..lines.len() - 1].iter().copied().peekable();
    if let Some(title) = lines.peek().and_then(|s| s.strip_prefix("G04 ")) {
        ensure!(
            title.ends_with('*') && title.matches('*').count() == 1,
            "bad comment"
        );
        l.title = title.trim_end_matches('*').to_owned();
        lines.next();
    }
    let fs = lines
        .next()
        .and_then(|s| s.strip_prefix("%FS"))
        .and_then(|s| s.strip_suffix("*%"))
        .context("missing FS")?;
    let suppression = match fs.as_bytes().first() {
        Some(b'L') => "leading",
        Some(b'T') => "trailing",
        Some(b'D') => "keep",
        _ => bail!("invalid suppression"),
    };
    let (x, y) = fs[1..]
        .strip_prefix("AX")
        .and_then(|s| s.split_once('Y'))
        .context("expected absolute X/Y format")?;
    ensure!(x == y && x.len() == 2, "bad X/Y format");
    let inch = match lines.next() {
        Some("%MOMM*%") => false,
        Some("%MOIN*%") => true,
        _ => bail!("missing units"),
    };
    l.format = Format::new(inch, &x[..1], &x[1..], suppression)?;
    let mut part = false;
    let mut polarity = None;
    while lines.peek().is_some_and(|s| s.starts_with("%TF.")) {
        let s = lines
            .next()
            .unwrap()
            .strip_suffix("*%")
            .context("bad attribute")?;
        match s {
            "%TF.Part,Single" if !part => part = true,
            "%TF.FilePolarity,Positive" if polarity.is_none() => polarity = Some(false),
            "%TF.FilePolarity,Negative" if polarity.is_none() => polarity = Some(true),
            _ => {
                let name = s
                    .strip_prefix("%TF.FileFunction,")
                    .context("unsupported or duplicate attribute")?;
                ensure!(l.x2.is_none(), "duplicate file function");
                l.x2 = Some(function(name)?);
            }
        }
    }
    if part || polarity.is_some() {
        ensure!(l.x2.is_some(), "missing file function");
    }
    l.negative = polarity.unwrap_or(false);
    ensure!(
        !l.negative || matches!(l.x2, Some((Role::TopMask | Role::BottomMask, _))),
        "unsupported negative film"
    );
    ensure!(
        lines.next() == Some("%LPD*%"),
        "expected initial dark polarity"
    );
    let rounded = lines.peek() == Some(&"%AMRoundedPad*");
    if rounded {
        for s in MACRO.lines() {
            ensure!(lines.next() == Some(s), "unsupported RoundedPad macro")
        }
    }
    let turned = lines.peek() == Some(&"%AMTurnRect*");
    if turned {
        for s in TURN_MACROS.lines() {
            ensure!(
                lines.next() == Some(s),
                "unsupported rotated aperture macro"
            )
        }
    }
    loop {
        let attr = lines
            .peek()
            .is_some_and(|s| s.starts_with("%TA.AperFunction,"));
        if attr {
            let value = lines
                .next()
                .unwrap()
                .trim_start_matches("%TA.AperFunction,");
            ensure!(
                l.x2.is_some()
                    && matches!(
                        value,
                        "HeatsinkPad*%"
                            | "ComponentPad*%"
                            | "BGAPad,CuDef*%"
                            | "BGAPad,SMDef*%"
                            | "SMDPad,CuDef*%"
                            | "SMDPad,SMDef*%"
                    ),
                "unsupported aperture function"
            );
        }
        let Some(s) = lines.peek().and_then(|s| s.strip_prefix("%ADD")) else {
            ensure!(!attr, "missing classified aperture");
            break;
        };
        let (n, a) = aperture(
            s.strip_suffix("*%").context("bad aperture")?,
            l.format,
            rounded,
            turned,
        )?;
        ensure!(l.tools.insert(n, a).is_none(), "duplicate aperture");
        lines.next();
        if attr {
            ensure!(
                lines.next() == Some("%TD*%"),
                "missing aperture attribute reset"
            );
        }
    }
    ensure!(lines.next() == Some("G01*"), "expected G01");
    let mut selected = None;
    let mut clear = false;
    let mut start = None;
    let mut region = None::<Vec<Point>>;
    let mut budget = 4_000_000;
    for s in lines {
        if region.is_none() && start.is_none() {
            match s {
                "%LPC*%" => {
                    clear = true;
                    continue;
                }
                "%LPD*%" => {
                    clear = false;
                    continue;
                }
                "G36*" => {
                    region = Some(vec![]);
                    continue;
                }
                s if s.starts_with("%TO.N,") => {
                    // Ucamco X2 net object attribute: skip without adding features.
                    let value = s
                        .strip_prefix("%TO.N,")
                        .and_then(|rest| rest.strip_suffix("*%"))
                        .context("bad TO.N attribute")?;
                    ensure!(
                        value
                            .bytes()
                            .all(|b| (0x20..=0x7e).contains(&b) && b != b'%' && b != b'*'),
                        "invalid TO.N attribute value"
                    );
                    continue;
                }
                _ => {
                    if let Some(n) = s.strip_prefix('D').and_then(|s| s.strip_suffix('*')) {
                        let n = tool(n, 10)?;
                        ensure!(l.tools.contains_key(&n), "undefined aperture D{n}");
                        selected = Some(n);
                        continue;
                    }
                }
            }
        }
        let kind = if s == "G37*" {
            let mut pts = region.take().context("G37 outside region")?;
            pts.dedup();
            ensure!(
                pts.len() >= 4 && pts.first() == pts.last(),
                "open or incomplete region"
            );
            pts.pop();
            ensure!(
                pts.windows(2).map(|w| w[0].cross(w[1])).sum::<i128>()
                    + pts.last().unwrap().cross(pts[0])
                    != 0,
                "collapsed region"
            );
            check_contour(&pts, &mut budget)?;
            Kind::Region(pts)
        } else {
            let (xy, op) = s
                .split_once('D')
                .context("expected linear coordinate operation")?;
            let p = l.format.point(xy)?;
            if let Some(v) = &mut region {
                ensure!(
                    op == if v.is_empty() { "02*" } else { "01*" },
                    "bad region contour"
                );
                v.push(p);
                continue;
            }
            match op {
                "02*" if start.is_none() => {
                    start = Some(p);
                    continue;
                }
                "01*" => {
                    ensure!(
                        l.tools
                            .get(&selected.context("no aperture")?)
                            .is_some_and(|a| a.shape == "Circle"),
                        "unsupported stroke aperture"
                    );
                    Kind::Stroke(start.take().context("missing move")?, p)
                }
                "03*" if start.is_none() => Kind::Flash(p),
                _ => bail!("invalid or unsupported operation"),
            }
        };
        let tool = if matches!(kind, Kind::Region(_)) {
            0
        } else {
            selected.context("missing aperture selection")?
        };
        l.features.push(Feature { tool, kind, clear });
    }
    ensure!(region.is_none() && start.is_none(), "unfinished shape");
    Ok(())
}
pub(super) fn read(l: &mut Layer, s: &str) -> Result<()> {
    ensure!(s.is_ascii(), "non-ASCII record");
    let lines = s.lines().take(250001).collect::<Vec<_>>();
    ensure!(
        lines.len() <= 250000 && lines.iter().all(|s| s.len() < 1024),
        "record limit exceeded"
    );
    if l.drill {
        drill(l, &lines)
    } else {
        gerber(l, &lines)
    }
}
