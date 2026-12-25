//! Shared, sheet-local caption geometry in millimetres, before camera/page transforms.
use super::*;
use eda_model::NetLabel;
use std::collections::HashMap;

type Bounds = [XY; 2];
fn bounds(a: XY, b: XY) -> Bounds {
    [
        [a[0].min(b[0]), a[1].min(b[1])],
        [a[0].max(b[0]), a[1].max(b[1])],
    ]
}
fn expand([a, b]: Bounds, m: f64) -> Bounds {
    [a.map(|v| v - m), b.map(|v| v + m)]
}
fn overlaps(a: Bounds, b: Bounds) -> bool {
    (0..2).all(|i| a[0][i] < b[1][i] && a[1][i] > b[0][i])
}
fn width(text: &str, h: f64) -> f64 {
    text.chars().map(schematic::advance).sum::<f64>() * h
}

// Bound both bucket fanout on huge lines and the search radius on packed sheets.
fn cells(b: Bounds) -> Option<impl Iterator<Item = (i64, i64)>> {
    let [[x, y], [u, v]] = b.map(|p| p.map(|n| (n / 16.).floor() as i64));
    ((u - x + 1).saturating_mul(v - y + 1) <= 64)
        .then(|| (x..=u).flat_map(move |i| (y..=v).map(move |j| (i, j))))
}
#[derive(Default)]
struct Ink {
    buckets: HashMap<(i64, i64), Vec<usize>>,
    all: Vec<(Bounds, u8)>,
    large: Vec<usize>,
}
impl Ink {
    fn reserve(&mut self, rect: Bounds, weight: u8) {
        let i = self.all.len();
        self.all.push((rect, weight));
        if let Some(keys) = cells(rect) {
            for key in keys {
                self.buckets.entry(key).or_default().push(i);
            }
        } else {
            self.large.push(i);
        }
    }
    fn cost(&self, b: Bounds) -> u8 {
        let mut cost = 0;
        let mut check = |i: usize| {
            let (r, w) = self.all[i];
            if overlaps(b, r) {
                cost = cost.max(w);
            }
            cost == 4
        };
        if let Some(keys) = cells(b) {
            for i in self
                .large
                .iter()
                .chain(keys.filter_map(|k| self.buckets.get(&k)).flatten())
            {
                if check(*i) {
                    break;
                }
            }
        } else {
            (0..self.all.len()).any(check);
        }
        cost
    }
    fn sheet(state: &ProjectState, id: Id, preview: Option<&NetLabel>) -> Self {
        let mut ink = Self::default();
        let sch = &state.schematic;
        let mut line = |points: &[Point], radius: f64| {
            for pair in points.windows(2) {
                ink.reserve(expand(bounds(xy(pair[0]), xy(pair[1])), radius), 1);
            }
        };
        for w in sch.wires.iter().filter(|w| w.sheet_id == id) {
            line(&w.vertices, f64::from(w.width_um.unwrap_or(250)) / 2000.);
        }
        for b in sch
            .sheets
            .iter()
            .filter(|s| s.id == id)
            .flat_map(|s| &s.buses)
        {
            line(&b.vertices, f64::from(b.width_um) / 2000.);
        }
        if state.manifest.exact_names() {
            // An electrical anchor may be a sheet entry. Keep its automatic
            // caption outside the opaque sheet, including after rotation.
            for sym in sch
                .sheets
                .iter()
                .filter(|s| s.id == id)
                .flat_map(|s| &s.symbols)
            {
                let [x, y] = xy(sym.position);
                let [w, h] = xy(sym.dimensions());
                ink.reserve([[x, y], [x + w, y + h]], 4);
            }
        }
        let leads = crate::alignment::PinLeads::new(sch);
        let symbols: HashMap<_, _> = state.symbols.symbols.iter().map(|s| (s.id, s)).collect();
        for c in sch.components.iter().filter(|c| c.sheet_id == id) {
            let Some(sym) = symbols.get(&c.symbol_id) else {
                continue;
            };
            let corners = crate::alignment::symbol_body_corners(sym);
            let placed = crate::pin_functions::placed(sym, Some(&c.part_options));
            let sym = placed.as_ref();
            let at = |p| xy(crate::connectivity::pin_position(c, p));
            let body = bounds(at(corners[0]), at(corners[2]));
            ink.reserve(body, 2);
            let mut obstacles = Vec::new();
            for pin in sym.pins.iter().filter(|p| !p.hidden) {
                let [x, y] = at(pin.position);
                obstacles.push([x - 0.2, y - 0.2, x + 0.2, y + 0.2]);
                for (end, r) in leads.at(id, crate::connectivity::pin_position(c, pin.position)) {
                    let [[a, b], [u, v]] = expand(bounds([x, y], xy(end)), r);
                    obstacles.push([a, b, u, v]);
                }
                if let Some(labels) =
                    crate::parameters::pin_labels(sym, pin, (c.rotation, c.mirrored))
                {
                    for (_, label) in labels {
                        let b = label.bounds(xy(c.position));
                        ink.reserve(b, 2);
                        obstacles.push([b[0][0], b[0][1], b[1][0], b[1][1]]);
                    }
                    continue;
                }
                let lead = pin.shoulder().map(at).or_else(|| {
                    sym.artwork
                        .iter()
                        .rev()
                        .find_map(|g| match g.vertices.as_slice() {
                            [p, q] if !g.filled && *p == pin.position => Some(at(*q)),
                            _ => None,
                        })
                });
                let [u, v] = lead.unwrap_or([
                    x.clamp(body[0][0], body[1][0]),
                    y.clamp(body[0][1], body[1][1]),
                ]);
                // Union of on-screen and printed lead captions, in local axes
                // running from shoulder to pin. Numbers can overhang short leads.
                let vertical = (x - u).abs() < (y - v).abs();
                let delta = if vertical { y - v } else { x - u };
                let local = |along: f64, across: f64| {
                    let d = along * delta.signum();
                    if vertical {
                        [u + across, v + d]
                    } else {
                        [u + d, v + across]
                    }
                };
                if !pin.number.is_empty() {
                    let end = (delta.abs() - 0.35).max(0.22 + width(&pin.number, 1.9));
                    let [[a, b], [u, v]] = bounds(local(0.2, -2.45), local(end, 0.));
                    ink.reserve([[a, b], [u, v]], 2);
                    obstacles.push([a, b, u, v]);
                }
                if lead.is_some()
                    && (pin.lead.is_some() || sym.pin_name_offset.is_some())
                    && !pin.name.is_empty()
                    && pin.name != "~"
                {
                    let d = sym.pin_name_offset.unwrap_or(200_000) as f64 * MM;
                    let n = pin.name.chars().count() as f64 * 1.05;
                    let w = width(&pin.name, 1.85);
                    ink.reserve(
                        bounds(
                            local(-d - n.max(w), -1.25),
                            local(-d + (w - n).max(0.), 1.25),
                        ),
                        2,
                    );
                }
            }
            // Automatic reference and value captions can shift sideways at a pin.
            let o = &c.part_options;
            let reference = state.symbols.displayed_reference(sym, &c.designator, false);
            let mut styled = [false; 2];
            for f in crate::parameters::fields(sym, o) {
                match crate::parameters::role(f) {
                    crate::commands::CaptionField::Designator => styled[0] = true,
                    crate::commands::CaptionField::Value => styled[1] = true,
                    _ => {}
                }
                if !f.hidden {
                    let label = crate::parameters::field_label(
                        sym,
                        f,
                        o,
                        (c.rotation, c.mirrored),
                        &reference,
                        &c.value,
                    );
                    ink.reserve(label.bounds(xy(c.position)), 2);
                }
            }
            let [[x, y], [_, bottom]] = body;
            for (hidden, name, offset, top, h) in [
                (
                    o.hide_designator || styled[0],
                    reference.as_str(),
                    o.designator_offset,
                    y - 3.1,
                    2.25,
                ),
                (
                    o.hide_value || styled[1],
                    c.value.as_str(),
                    o.value_offset,
                    bottom + 0.4,
                    2.,
                ),
            ] {
                if hidden || name.is_empty() {
                    continue;
                }
                let w = width(name, h) * 1.06;
                if let Some(d) = offset {
                    let mid = at(d);
                    ink.reserve(expand([mid, mid], (w / 2.).max(h)), 2);
                } else {
                    let end = top + 1.3 * h;
                    let left =
                        crate::alignment::caption_left([x, top, x + w, end], &obstacles, 0.45);
                    ink.reserve([[left, top], [left + w, end]], 2);
                    obstacles.push([left, top, left + w, end]);
                }
            }
        }
        for l in sch
            .labels
            .iter()
            .filter(|l| preview.is_none_or(|p| p.id != l.id))
            .chain(preview)
            .filter(|l| l.sheet_id == id)
        {
            if let Some(p) = &l.power {
                let a = xy(l.position);
                ink.reserve(expand([a, a], 3.), 2);
                if !p.hide_name {
                    let r = (360 - p.rotation % 360) % 360;
                    let [dx, dy] = p
                        .caption_offset
                        .map(|q| xy(crate::geometry::rotate(q, r, p.mirrored)))
                        .unwrap_or_else(|| {
                            use eda_model::schematic::PowerStyle::*;
                            let v: f64 = if matches!(p.style, Positive | Negative | Bar | Flag) {
                                -4.
                            } else {
                                4.
                            };
                            let t = f64::from(r).to_radians();
                            [-v * t.sin(), v * t.cos()]
                        });
                    let mid = [a[0] + dx, a[1] + dy];
                    ink.reserve(expand([mid, mid], width(&l.name, 2.2).max(2.)), 2);
                }
            } else if let Some(fixed) = l.style.fixed() {
                let caption = LabelCaption::new(state, l);
                let p = LabelPlacement::new(state, l, &caption.text, fixed, 0.);
                ink.reserve(p.bounds(l), 3);
            }
        }
        ink
    }
}

/// Visit automatic captions in document order. Manual captions are indexed first.
#[derive(Default)]
pub struct LabelLayout {
    sheets: HashMap<Id, Ink>,
}
#[derive(Clone, Copy, Debug)]
pub struct LabelPlacement {
    pub right: bool,
    pub gap: f64,
    pub width: f64,
    pub height: f64,
    pub origin: XY,
    pub anchor: [u8; 2],
}
impl LabelPlacement {
    fn new(state: &ProjectState, l: &NetLabel, text: &str, anchor: [u8; 2], offset: f64) -> Self {
        let height = f64::from(l.style.height_um.unwrap_or(2000)) / 1000.;
        let width = width(text, height);
        let gap = if crate::bus::label(state, l) {
            state
                .schematic
                .sheets
                .iter()
                .filter(|s| s.id == l.sheet_id)
                .flat_map(|s| &s.buses)
                .filter(|b| !b.entry && crate::bus::hit(b, l.position))
                .map(|b| f64::from(b.width_um) / 2000. + 0.15)
                .fold(0., f64::max)
        } else {
            0.
        };
        Self {
            right: false,
            gap,
            width,
            height,
            origin: [0.; 2],
            anchor,
        }
        .aligned(anchor, offset)
    }
    fn aligned(mut self, anchor: [u8; 2], offset: f64) -> Self {
        self.anchor = anchor;
        self.right = anchor[0] == 2;
        self.origin = [
            -f64::from(anchor[0]) * self.width / 2.
                + (1. - f64::from(anchor[0])) * offset.min(self.height * 0.14 + 0.18),
            -f64::from(anchor[1]) * self.height / 2.
                + (1. - f64::from(anchor[1])) * (self.gap + offset),
        ];
        self
    }
    fn bounds(self, l: &NetLabel) -> Bounds {
        let [x, y] = xy(l.position);
        let world = |u: f64, v: f64| match l.style.rotation {
            90 => [x - v, y + u],
            180 => [x - u, y - v],
            270 => [x + v, y - u],
            _ => [x + u, y + v],
        };
        let [a, b] = self.origin;
        let margin = self.height * 0.12 + 0.055;
        expand(
            bounds(world(a, b), world(a + self.width, b + self.height)),
            margin,
        )
    }
}

impl LabelLayout {
    pub fn preview(state: &ProjectState, label: &NetLabel) -> LabelPlacement {
        let mut layout = Self::default();
        layout.sheets.insert(
            label.sheet_id,
            Ink::sheet(state, label.sheet_id, Some(label)),
        );
        for l in state
            .schematic
            .labels
            .iter()
            .take_while(|l| l.id != label.id)
            .filter(|l| {
                l.sheet_id == label.sheet_id && l.power.is_none() && l.style.fixed().is_none()
            })
        {
            let caption = LabelCaption::new(state, l);
            layout.place(state, l, &caption.text);
        }
        layout.place(state, label, &LabelCaption::new(state, label).text)
    }
    pub fn place(&mut self, state: &ProjectState, l: &NetLabel, text: &str) -> LabelPlacement {
        if let Some(a) = l.style.fixed() {
            return LabelPlacement::new(state, l, text, a, 0.);
        }
        let ink = self
            .sheets
            .entry(l.sheet_id)
            .or_insert_with(|| Ink::sheet(state, l.sheet_id, None));
        let [x, y] = l.style.preferred();
        let base = LabelPlacement::new(state, l, text, [x, y], 0.);
        let mut best = (u8::MAX, base);
        let left = if x == 2 { 2 } else { 0 };
        let bottom = if y == 0 { 0 } else { 2 };
        let corners = [
            [left, bottom],
            [2 - left, bottom],
            [left, 2 - bottom],
            [2 - left, 2 - bottom],
        ];
        let gap = 0.18 + base.height * 0.14;
        // Keep the original location if clear. Allow a small inset on a wire,
        // then use adjacent quadrants before adding rows to a compact stack.
        // A three-quarter-height inset clears pin lettering before skipping a full row.
        let insets = [gap, gap + base.height * 0.75]
            .into_iter()
            .chain((1..=8).map(|row| gap + f64::from(row) * (base.height + 2. * gap)));
        let candidates = std::iter::once(base)
            .chain(insets.flat_map(|inset| corners.map(|a| base.aligned(a, inset))));
        for candidate in candidates {
            let cost = ink.cost(candidate.bounds(l));
            if cost < best.0 {
                best = (cost, candidate)
            }
            if cost == 0 {
                break;
            }
        }
        ink.reserve(best.1.bounds(l), 3);
        best.1
    }
}

/// Bar positions are in ems of the shared print/canvas font. The editable
/// string remains untouched, including literal backslashes and spaces.
#[derive(Default, Debug, PartialEq)]
pub struct LabelCaption {
    pub text: String,
    pub bars: Vec<[f64; 2]>,
}
impl LabelCaption {
    pub fn new(state: &ProjectState, label: &NetLabel) -> Self {
        if let Some(h) = crate::bus::Harness::fields(&label.name)
            && crate::bus::label(state, label)
        {
            return Self {
                text: h.caption(),
                ..Self::default()
            };
        }
        if !state.manifest.exact_names() {
            return Self {
                text: label.caption().into(),
                ..Self::default()
            };
        }
        Self::signal(&label.name)
    }
    pub fn signal(name: &str) -> Self {
        let visible;
        let mut name = if name.contains('\t') || name.trim().is_empty() {
            visible = if name.trim().is_empty() {
                name.replace(' ', "·").replace('\t', "→")
            } else {
                name.replace('\t', "→")
            };
            &visible[..]
        } else {
            name
        };
        let mut result = Self::default();
        let mut x = 0.;
        while let Some((prefix, tail)) = name.split_once("~{") {
            let mut depth = 1;
            let end = tail.char_indices().find_map(|(i, c)| {
                match c {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                (depth == 0).then_some(i)
            });
            let Some(end) = end else {
                break;
            };
            result.text.push_str(prefix);
            x += width(prefix, 1.);
            let body = &tail[..end];
            if body.is_empty() {
                result.text.push_str("~{}");
                x += width("~{}", 1.);
            } else {
                result.text.push_str(body);
                let next = x + width(body, 1.);
                result.bars.push([x, next]);
                x = next;
            }
            name = &tail[end + 1..];
        }
        result.text.push_str(name);
        result
    }
}

impl crate::parameters::Label {
    /// KiCad nominal stroke height corresponds to cap height. Ubuntu Light
    /// has a 0.693 em cap and narrower advances than the stroke face.
    pub fn metrics(&self) -> (f64, f64, f64, f64) {
        use eda_model::schematic::TextAnchor::*;
        let h = self.font.height as f64 * MM;
        let w = width(
            &LabelCaption::signal(&self.text).text,
            self.font.width as f64 * MM * 1.56,
        );
        let x = match self.horizontal {
            Start => 0.,
            Center => -w / 2.,
            End => -w,
        };
        let y = match self.vertical {
            Start => 0.25 * h,
            Center => -h / 2.,
            End => -1.25 * h,
        };
        (x, y, w, h)
    }
    /// Include overbars, descenders and a small allowance for slanted glyphs.
    pub fn native_bounds(&self) -> [Point; 2] {
        expand(self.bounds([0., 0.]), self.font.height as f64 * MM * 0.24)
            .map(|[x, y]| Point::new((x / MM).round() as i64, (y / MM).round() as i64))
    }
    fn bounds(&self, origin: XY) -> Bounds {
        let (x, y, w, h) = self.metrics();
        let [a, b] = xy(self.offset);
        let corner = |u: f64, v: f64| {
            let (u, v) = if self.angle == 270 { (v, -u) } else { (u, v) };
            [a + u + origin[0], b + v + origin[1]]
        };
        bounds(corner(x, y - 0.28 * h), corner(x + w, y + 1.3 * h))
    }
}
