use super::{
    geometry::{Coordinates, dim, ellipse, field},
    id, records,
};
use anyhow::{Context, Result, bail, ensure};
use eda_model::{
    Footprint, FootprintPad, PadShape, Point,
    schematic::{Aperture, LegendLine, PadProcess},
};
use serde_json::Value;
use std::collections::BTreeSet;

fn optional_dim(f: &[&str], i: usize) -> Result<Option<i64>> {
    f.get(i)
        .filter(|s| !s.is_empty())
        .map(|n| super::geometry::length(n.parse()?))
        .transpose()
}
fn pad(key: &str, c: &Coordinates, f: &[&str]) -> Result<FootprintPad> {
    let number = field(f, 8)?;
    let mut width = dim(f, 4)?;
    let mut height = dim(f, 5)?;
    let rotation = field(f, 11)?.parse::<f64>()?;
    ensure!(
        rotation % 90. == 0.,
        "pad {number} has unsupported rotation"
    );
    if rotation.rem_euclid(180.) == 90. {
        std::mem::swap(&mut width, &mut height);
    }
    let shape = match f[1] {
        "RECT" => PadShape::Rectangle,
        "ELLIPSE" if width == height => PadShape::Circle,
        "OVAL" => PadShape::Obround,
        s => bail!("pad {number} has unsupported shape {s}"),
    };
    let layer_mask = match f[6] {
        "1" => 1,
        "2" => 2,
        "11" => 3,
        t => bail!("unsupported pad layer {t}"),
    };
    let drill = 2 * dim(f, 9)?;
    ensure!(
        (drill > 0) == (layer_mask == 3) && drill >= 0,
        "unsupported drill on pad {number}"
    );
    ensure!(
        optional_dim(f, 13)?.unwrap_or(0) == 0 && f.get(14).is_none_or(|v| v.is_empty()),
        "slotted pad {number} unsupported"
    );
    let position = c.xy(f, 2)?;
    if drill > 0 {
        ensure!(f.get(15) != Some(&"N"), "unplated drill unsupported");
        if let Some((x, y)) = f.get(19).and_then(|s| s.split_once(',')) {
            let hole = c.point(x.parse()?, y.parse()?)?;
            ensure!(
                (hole.x - position.x).abs() <= 100 && (hole.y - position.y).abs() <= 100,
                "offset drill unsupported"
            );
        }
    }
    let process = if let Some(expansion) = optional_dim(f, 17)?.filter(|_| drill == 0) {
        let w = width + 2 * expansion;
        let h = height + 2 * expansion;
        let paste = if w <= 0 || h <= 0 {
            Aperture::Closed
        } else {
            Aperture::Window {
                width: w,
                height: h,
                radius: if shape == PadShape::Rectangle {
                    0
                } else {
                    w.min(h) / 2
                },
            }
        };
        Some(PadProcess {
            mask: Aperture::Land,
            paste,
        })
    } else {
        None
    };
    Ok(FootprintPad {
        source_tenting: None,
        mask_side: None,
        frame: Default::default(),
        package_um: None,
        clearance: None,
        paste_expansion: None,
        custom: None,
        zone_connect: None,
        zone_rules: Default::default(),
        thermal_angle: None,
        id: id(key, "pad", number),
        number: number.into(),
        position,
        width,
        height,
        layer_mask,
        drill,
        shape,
        process,
        mask_expansion: optional_dim(f, 18)?,
        footprint_only: false,
        corner_radius: None,
    })
}

// Independent paste regions must be single rectangles centered on closed pads.
// EasyEDA rounds absolute land and polygon coordinates independently.
fn stencil(points: &[Point], pads: &mut [FootprintPad]) -> Result<()> {
    ensure!(
        points.len() == 5 && points[0] == points[4],
        "unsupported stencil contour"
    );
    let (l, r, b, t) = points.iter().fold(
        (i64::MAX, i64::MIN, i64::MAX, i64::MIN),
        |(l, r, b, t), p| (l.min(p.x), r.max(p.x), b.min(p.y), t.max(p.y)),
    );
    let corners: BTreeSet<_> = points[..4].iter().map(|p| (p.x, p.y)).collect();
    ensure!(
        corners == BTreeSet::from([(l, b), (l, t), (r, b), (r, t)])
            && points
                .windows(2)
                .all(|p| p[0].x == p[1].x || p[0].y == p[1].y),
        "unsupported stencil shape"
    );
    let mut matching = pads.iter_mut().filter(|p| {
        p.layer_mask == 1
            && (p.position.x - (l + r) / 2).abs() <= 100
            && (p.position.y - (b + t) / 2).abs() <= 100
    });
    let pad = matching
        .next()
        .context("stencil opening outside supported pad center")?;
    ensure!(matching.next().is_none(), "ambiguous stencil opening");
    let proc = pad
        .process
        .as_mut()
        .context("overlapping stencil apertures")?;
    ensure!(
        proc.paste == Aperture::Closed,
        "multiple stencil apertures on pad {}",
        pad.number
    );
    proc.paste = Aperture::Window {
        width: r - l,
        height: t - b,
        radius: 0,
    };
    Ok(())
}
pub(super) fn footprint(key: &str, doc: &Value, notes: &mut BTreeSet<String>) -> Result<Footprint> {
    let c = Coordinates::new(doc, true)?;
    let mut pads = vec![];
    let mut legend = vec![];
    let mut windows = vec![];
    for (i, record) in records(doc)?.enumerate() {
        let f: Vec<_> = record?.split('~').collect();
        let graphic = match f[0] {
            "PAD" => {
                pads.push(pad(key, &c, &f)?);
                continue;
            }
            "TRACK" if field(&f, 2)? == "3" => (c.points(field(&f, 4)?)?, dim(&f, 1)?),
            "CIRCLE" if field(&f, 5)? == "3" => (
                ellipse(c.xy(&f, 1)?, dim(&f, 3)?, dim(&f, 3)?)?,
                dim(&f, 4)?,
            ),
            "SOLIDREGION" if field(&f, 1)? == "3" => {
                notes.insert("Filled silkscreen regions are shown as outlines.".into());
                (c.legend_path(field(&f, 3)?)?, 40_000)
            }
            "SOLIDREGION" if field(&f, 1)? == "5" && field(&f, 4)? == "solid" => {
                windows.push(c.path(field(&f, 3)?)?);
                continue;
            }
            "SOLIDREGION" if matches!(field(&f, 1)?, "99" | "100" | "101" | "12" | "13" | "14") => {
                continue;
            }
            "SVGNODE" => continue,
            "TRACK" | "ARC"
                if matches!(field(&f, 2)?, "12" | "13" | "14" | "99" | "100" | "101") =>
            {
                continue;
            }
            "CIRCLE" if matches!(field(&f, 5)?, "12" | "13" | "14" | "99" | "100" | "101") => {
                continue;
            }
            kind => bail!(
                "unsupported footprint primitive {kind} ({})",
                f.get(1..3).unwrap_or_default().join(", ")
            ),
        };
        legend.push(LegendLine {
            bottom: false,
            id: id(key, "legend", &i.to_string()),
            vertices: graphic.0,
            width: graphic.1,
        });
    }
    for w in windows {
        stencil(&w, &mut pads)?;
    }
    Ok(Footprint {
        details: Default::default(),
        mask_artwork: Vec::new(),
        paste_artwork: Vec::new(),
        keepouts: Vec::new(),
        holes: Vec::new(),
        process_windows: Vec::new(),
        id: id(key, "footprint", ""),
        name: doc["head"]["c_para"]["package"]
            .as_str()
            .context("missing package name")?
            .into(),
        pads,
        legend,
    })
}
