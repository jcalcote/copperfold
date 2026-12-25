//! Mechanical artwork has no copper, mask or NC interpretation.
use eda_model::{
    Id, Point, ProjectState,
    drawings::{DrawingLayer, Drawings},
    footprint_view::{Layer, Mechanical, Style},
    primitive::{Face, Kind, Primitive},
    schematic::DrawingPath,
};

pub fn supported(s: &str) -> bool {
    matches!(
        s,
        "F.Fab"
            | "B.Fab"
            | "F.CrtYd"
            | "B.CrtYd"
            | "F.Adhes"
            | "B.Adhes"
            | "Dwgs.User"
            | "Cmts.User"
            | "User.Drawings"
            | "User.Comments"
    ) || crate::library::kicad_eco_layer(s).is_some()
        || s.strip_prefix("User.")
            .is_some_and(|n| !n.is_empty() && !n.ends_with(".Cu"))
}
pub fn pair(s: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match s {
        "F.Fab" | "B.Fab" => Some(("Assembly", "F.Fab", "B.Fab")),
        "F.CrtYd" | "B.CrtYd" => Some(("Courtyard", "F.CrtYd", "B.CrtYd")),
        "F.Adhes" | "B.Adhes" => Some(("Glue Points", "F.Adhes", "B.Adhes")),
        _ => None,
    }
}
pub fn fresh(draw: &Drawings, pair: bool) -> DrawingLayer {
    let mut numbers = (2..=u16::MAX).filter(|n| {
        !draw
            .layers
            .iter()
            .flat_map(DrawingLayer::sides)
            .any(|(_, l)| l.number == *n)
    });
    let mut layer = || {
        let number = numbers.next().unwrap_or_default();
        Layer {
            number,
            name: format!("Mechanical {number}"),
            style: Style::new(
                [
                    [89, 192, 233],
                    [237, 136, 217],
                    [142, 211, 100],
                    [255, 178, 88],
                ][number as usize % 4],
            ),
        }
    };
    DrawingLayer {
        id: Id::new_v4(),
        bottom_id: pair.then(Id::new_v4),
        definition: Mechanical {
            role: "Unassigned".into(),
            first: layer(),
            bottom: pair.then(layer),
        },
        sources: vec![],
    }
}

pub(crate) fn ensure_layer(draw: &mut Drawings, key: &str, other: Option<&str>) {
    if draw.source(key).is_some() {
        return;
    }
    let (role, first, bottom) =
        pair(key).map_or(("Unassigned", key, other), |(r, f, b)| (r, f, Some(b)));
    let sources = std::iter::once(first)
        .chain(bottom)
        .map(str::to_owned)
        .collect();
    if role != "Unassigned"
        && let Some(m) = draw
            .layers
            .iter_mut()
            .find(|m| m.definition.role == role && m.bottom_id.is_some())
    {
        m.sources = sources;
        return;
    }
    let mut m = fresh(draw, bottom.is_some());
    m.sources = sources;
    m.definition.role = role.into();
    m.definition.first.name = if m.definition.typed() { role } else { first }.into();
    if let Some(b) = &mut m.definition.bottom {
        b.name = if role == "Unassigned" {
            bottom.unwrap()
        } else {
            role
        }
        .into();
    }
    draw.layers.push(m);
}

pub(crate) fn reconcile(s: &mut ProjectState) {
    let d = &mut s.pcb.board.drawings;
    d.overrides
        .retain(|id, _| s.pcb.components.iter().any(|c| c.id == *id));
    for c in &s.pcb.components {
        if let Some(f) = s
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)
        {
            for p in d
                .overrides
                .get(&c.id)
                .unwrap_or(&f.details.drawings)
                .iter()
                .map(|p| p.layer.clone())
                .collect::<Vec<_>>()
            {
                ensure_layer(d, &p, None)
            }
        }
    }
}

/// Resolve only the original tokens, without interpreting a substituted
/// value as another template. Keep the source text intact on the path.
pub fn lettering(d: &DrawingPath, local: &[DrawingPath]) -> String {
    let Some(mut text) = d.text.as_deref() else {
        return String::new();
    };
    let lookup = |name: &str| {
        local
            .iter()
            .find(|p| !p.ink.field.is_empty() && p.ink.field.eq_ignore_ascii_case(name))
            .and_then(|p| p.text.as_deref())
            .or_else(|| {
                d.variables
                    .get(&name.to_ascii_uppercase())
                    .map(String::as_str)
            })
    };
    let mut out = String::new();
    while let Some((before, tail)) = text.split_once("${") {
        let Some((key, rest)) = tail.split_once('}') else {
            break;
        };
        out.push_str(before);
        if let Some(value) = lookup(key) {
            out.push_str(value)
        } else {
            out.push_str("${");
            out.push_str(key);
            out.push('}');
        }
        text = rest;
    }
    if text.contains("%V")
        && let Some(value) = lookup("VALUE")
    {
        out.push_str(&text.replace("%V", value));
    } else {
        out.push_str(text);
    }
    out
}
pub fn primitive(d: &DrawingPath, id: Id, owner: Id) -> Primitive {
    let mut ink = d.ink.clone();
    ink.fill = d.filled;
    Primitive {
        id: owner,
        kind: if d.text.is_some() {
            Kind::Text
        } else {
            Kind::Line
        },
        face: Face::Drawing(id),
        points: d.points.clone(),
        text: lettering(d, &[]),
        rotation: d.rotation,
        mirror_x: ink.mirror,
        locked: ink.locked,
        height: d.height,
        width: d.width,
        ink,
        ..Default::default()
    }
}
pub fn placed(s: &ProjectState) -> Vec<Primitive> {
    let draw = &s.pcb.board.drawings;
    let mut out = vec![];
    if draw.layers.is_empty() {
        return out;
    }
    for c in &s.pcb.components {
        let Some(f) = s
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)
        else {
            continue;
        };
        let local = draw.overrides.get(&c.id).unwrap_or(&f.details.drawings);
        for d in local {
            let Some(layer) = draw.source(&d.layer) else {
                continue;
            };
            let mut p = primitive(d, layer.side(&d.layer, c.bottom), c.id);
            for q in &mut p.points {
                let delta = crate::geometry::rotate(*q, c.rotation, c.bottom);
                *q = Point::new(c.position.x + delta.x, c.position.y + delta.y);
            }
            let angle = c.rotation + p.ink.angle(p.rotation).reflected(c.bottom);
            p.ink.set_angle(&mut p.rotation, angle);
            p.mirror_x ^= c.bottom;
            if p.annotation() {
                p.text = lettering(d, local)
                    .replace("${REFERENCE}", &c.designator)
                    .replace("%R", &c.designator);
            }
            if p.ink.field.eq_ignore_ascii_case("reference")
                || matches!(
                    p.text.as_str(),
                    "${REFERENCE}" | "%R" | "REF**" | ".Designator"
                )
            {
                p.text.clone_from(&c.designator)
            }
            out.push(p)
        }
    }
    out
}

pub fn occupied(s: &ProjectState, m: &DrawingLayer) -> Result<usize, String> {
    if s.footprints
        .footprints
        .iter()
        .flat_map(|f| &f.details.drawings)
        .chain(s.pcb.board.drawings.overrides.values().flatten())
        .any(|d| m.sources.contains(&d.layer))
    {
        return Err("Layer in use by linked footprint artwork. Edit the library first.".into());
    }
    let mut count = 0;
    for p in &s.pcb.board.primitives {
        if matches!(p.face,Face::Drawing(id) if m.contains(id)) {
            if p.caption_owner().is_some() {
                return Err("Layer in use by a footprint dimension. Edit the owner first.".into());
            }
            if p.locked {
                return Err("Layer contains locked artwork. Unlock it first.".into());
            }
            count += 1;
        }
    }
    Ok(count)
}

pub(crate) fn edit(
    s: &mut ProjectState,
    id: Option<Id>,
    value: Option<Mechanical>,
    confirm: bool,
) -> Result<Vec<Id>, String> {
    let mut d = s.pcb.board.drawings.clone();
    let mut ids = vec![];
    if let Some(id) = id {
        let idx = d
            .layers
            .iter()
            .position(|m| m.id == id)
            .ok_or("Layer no longer exists")?;
        let m = &mut d.layers[idx];
        ids.push(id);
        if let Some(v) = value {
            if v.bottom.is_some() != m.bottom_id.is_some()
                || !m.sources.is_empty() && m.definition.role != v.role
            {
                return Err("Preserve the assigned source layer type".into());
            }
            m.definition = v;
        } else {
            let count = occupied(s, m)?;
            if count > 0 && !confirm {
                return Err(format!("Confirm deletion of {count} objects"));
            }
            s.pcb.board.primitives.retain(|p| {
                if matches!(p.face,Face::Drawing(i) if m.contains(i)) {
                    ids.push(p.id);
                    false
                } else {
                    true
                }
            });
            d.layers.remove(idx);
        }
    } else {
        let definition = value.ok_or("Missing layer definition")?;
        let mut m = fresh(&d, definition.bottom.is_some());
        m.definition = definition;
        ids.push(m.id);
        d.layers.push(m);
    }
    d.validate()?;
    s.pcb.board.drawings = d;
    Ok(ids)
}

/// The editor, hit testing and print pages share these physical strokes.
fn drawing_glyph(ch: char) -> [u8; 7] {
    match ch {
        'Ø' | 'ø' | '⌀' | '∅' => [1, 15, 19, 21, 25, 30, 16],
        '°' => [12, 18, 12, 0, 0, 0, 0],
        '±' => [4, 4, 31, 4, 4, 0, 31],
        'µ' | 'μ' => [0, 0, 17, 17, 17, 30, 16],
        'Ω' | 'Ω' => [14, 17, 17, 17, 10, 10, 27],
        '×' => [0, 17, 10, 4, 10, 17, 0],
        '÷' => [0, 4, 0, 31, 0, 4, 0],
        '≤' => [1, 6, 24, 6, 1, 0, 31],
        '≥' => [16, 12, 3, 12, 16, 0, 31],
        '−' | '–' | '—' => [0, 0, 0, 31, 0, 0, 0],
        '·' => [0, 0, 0, 4, 0, 0, 0],
        '²' => [14, 2, 14, 8, 14, 0, 0],
        '³' => [14, 2, 14, 2, 14, 0, 0],
        'Δ' => [4, 4, 10, 10, 17, 17, 31],
        '%' => [25, 25, 2, 4, 8, 19, 19],
        '=' => [0, 0, 31, 0, 31, 0, 0],
        '<' => [1, 2, 4, 8, 4, 2, 1],
        '>' => [16, 8, 4, 2, 4, 8, 16],
        '(' => [2, 4, 8, 8, 8, 4, 2],
        ')' => [8, 4, 2, 2, 2, 4, 8],
        '[' => [14, 8, 8, 8, 8, 8, 14],
        ']' => [14, 2, 2, 2, 2, 2, 14],
        '{' => [6, 4, 4, 8, 4, 4, 6],
        '}' => [12, 4, 4, 2, 4, 4, 12],
        '$' => [4, 15, 20, 14, 5, 30, 4],
        '#' => [10, 10, 31, 10, 31, 10, 10],
        ':' => [0, 4, 4, 0, 4, 4, 0],
        ',' => [0, 0, 0, 0, 0, 4, 8],
        '"' => [10, 10, 0, 0, 0, 0, 0],
        _ => crate::legend::fixed_glyph(ch),
    }
}
pub fn marks(o: &Primitive) -> Vec<crate::legend::LegendStroke> {
    if o.mark.is_some() {
        return crate::legend::marks::ink(o);
    }
    use crate::{geometry::P, legend::LegendStroke};
    let mut out = Vec::new();
    if o.ink.hidden || o.width <= 0 {
        return out;
    }
    let mut line = |from, to| {
        out.push(LegendStroke {
            from,
            to,
            owner: o.id,
            width: o.width as f64,
            text: o.annotation(),
        })
    };
    if o.annotation() {
        let Some(&origin) = o.points.first() else {
            return out;
        };
        let (sin, cos) = o.ink.angle(o.rotation).degrees().to_radians().sin_cos();
        let height = o.height as f64;
        let width = if o.ink.font_width > 0 {
            o.ink.font_width as f64
        } else {
            height
        };
        let rows = o.text.lines().count() as f64;
        for (r, row) in o.text.lines().enumerate() {
            let w = row.chars().count() as f64;
            let x0 = -w * (1. + o.ink.horizontal as f64) * 0.5;
            let y0 = ((rows - 1.) * 1.5 - 1. - o.ink.vertical as f64 * ((rows - 1.) * 1.5 + 1.))
                * 0.5
                - r as f64 * 1.5;
            let point = |x: f64, y: f64| {
                let x = (x + x0) * width * if o.mirror_x { -1. } else { 1. };
                let y = (y + y0) * height * if o.mirror_y { -1. } else { 1. };
                P {
                    x: origin.x as f64 + x * cos - y * sin,
                    y: origin.y as f64 + x * sin + y * cos,
                }
            };
            for (i, ch) in row.chars().enumerate() {
                for (j, bits) in drawing_glyph(ch).into_iter().enumerate() {
                    for k in 0..5 {
                        if bits & (16 >> k) != 0 {
                            let x = i as f64 + k as f64 / 6.;
                            let y = (6 - j) as f64 / 6.;
                            line(point(x, y), point(x + 0.125, y))
                        }
                    }
                }
            }
        }
    } else {
        let pattern: &[f64] = match o.ink.pattern.as_str() {
            "dash" => &[10., 4.],
            "dot" => &[1., 4.],
            "dash_dot" => &[10., 4., 1., 4.],
            "dash_dot_dot" => &[10., 4., 1., 4., 1., 4.],
            _ => &[],
        };
        let mut index = 0;
        let mut offset = 0.;
        for w in o.path().windows(2) {
            if pattern.is_empty() {
                line(w[0].into(), w[1].into());
                continue;
            }
            let a = P::from(w[0]);
            let b = P::from(w[1]);
            let length = (a.x - b.x).hypot(a.y - b.y);
            let point = |t: f64| P {
                x: a.x + (b.x - a.x) * t / length,
                y: a.y + (b.y - a.y) * t / length,
            };
            let mut pos: f64 = 0.;
            while pos < length {
                let rest = pattern[index] * o.width.max(1) as f64 - offset;
                let end = (pos + rest).min(length);
                if end <= pos {
                    return out;
                }
                if index.is_multiple_of(2) {
                    line(point(pos), point(end))
                }
                if pos + rest <= length {
                    index = (index + 1) % pattern.len();
                    offset = 0.;
                } else {
                    offset += length - pos;
                }
                pos = end;
            }
        }
    }
    out
}
pub fn key(id: Id) -> String {
    format!("drawing_{id}")
}
pub fn layer_id(key: &str) -> Option<Id> {
    key.strip_prefix("drawing_")?.parse().ok()
}
pub(crate) fn plot(s: &ProjectState, id: Id) -> Vec<crate::export::Item> {
    use crate::export::Item;
    let mut items = vec![];
    for o in s
        .pcb
        .board
        .primitives
        .iter()
        .chain(&placed(s))
        .filter(|p| p.face == Face::Drawing(id) && !p.ink.hidden)
    {
        if o.ink.fill {
            items.push(Item::Region(o.path().into_iter().map(Into::into).collect()));
        }
        items.extend(marks(o).into_iter().map(|l| Item::Draw {
            exact: false,
            from: l.from,
            to: l.to,
            width: l.width,
        }));
    }
    items
}
