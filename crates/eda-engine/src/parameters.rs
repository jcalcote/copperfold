//! Layout in sheet axes, relative to the owner origin. Both renderers and
//! the selection tools use the same alignment point and upright baseline.
use crate::{
    commands::{CaptionField, caption_rotation},
    geometry::rotate,
};
use eda_model::{
    Pin, Point, Symbol,
    schematic::{Lettering, PartOptions, SymbolField, TextAnchor},
};

pub fn inverse(delta: Point, r: u16, m: bool) -> Point {
    rotate(rotate(delta, (360 - r % 360) % 360, false), 0, m)
}
pub fn role(f: &SymbolField) -> CaptionField {
    match f.key.as_str() {
        "Reference" => CaptionField::Designator,
        "Value" => CaptionField::Value,
        _ => CaptionField::Parameter(f.id),
    }
}

pub fn fields<'a>(sym: &'a Symbol, o: &'a PartOptions) -> impl Iterator<Item = &'a SymbolField> {
    sym.display
        .fields
        .iter()
        .filter(|f| !o.fields.iter().any(|v| v.id == f.id))
        .chain(&o.fields)
}
/// Project current library appearance into the legacy General controls.
pub fn options(state: &eda_model::ProjectState, c: &eda_model::Component) -> PartOptions {
    let mut o = c.part_options.clone();
    if let Some(sym) = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id) {
        primary_visibility(sym, &mut o);
    }
    o
}

/// Only a deliberate change of an eye creates a placed field override.
pub fn apply_visibility(sym: &Symbol, o: &mut PartOptions) -> bool {
    let mut changed = false;
    for (key, hidden) in [("Reference", o.hide_designator), ("Value", o.hide_value)] {
        let source = fields(sym, o)
            .find(|f| f.key == key && f.hidden != hidden)
            .cloned();
        if let Some(mut f) = source {
            f.hidden = hidden;
            o.fields.retain(|v| v.id != f.id);
            o.fields.push(f);
            changed = true;
        }
    }
    changed
}

pub(crate) fn project_position(o: &mut PartOptions, f: &SymbolField, manual: bool) {
    let (offset, rotation) = match role(f) {
        CaptionField::Designator => (&mut o.designator_offset, &mut o.designator_rotation),
        CaptionField::Value => (&mut o.value_offset, &mut o.value_rotation),
        _ => return,
    };
    *offset = manual.then_some(f.offset);
    *rotation = manual.then_some(f.rotation);
}

pub fn primary_visibility(sym: &Symbol, o: &mut PartOptions) {
    let mut reference = o.hide_designator;
    let mut value = o.hide_value;
    for f in fields(sym, o) {
        match role(f) {
            CaptionField::Designator => reference = f.hidden,
            CaptionField::Value => value = f.hidden,
            _ => (),
        }
    }
    o.hide_designator = reference;
    o.hide_value = value;
}
pub fn raw<'a>(
    f: &'a SymbolField,
    o: &'a PartOptions,
    reference: &'a str,
    value: &'a str,
) -> &'a str {
    match role(f) {
        CaptionField::Designator => reference,
        CaptionField::Value => value,
        _ => o.field_values.get(&f.id).unwrap_or(&f.value),
    }
}
pub(crate) fn resolve(
    sym: &Symbol,
    o: &PartOptions,
    reference: &str,
    value: &str,
    s: &str,
) -> String {
    let lookup = |key: &str| {
        Some(
            if key.eq_ignore_ascii_case("REFERENCE") {
                reference
            } else if key.eq_ignore_ascii_case("VALUE") {
                value
            } else {
                raw(
                    fields(sym, o).find(|f| f.name.eq_ignore_ascii_case(key))?,
                    o,
                    reference,
                    value,
                )
            }
            .to_owned(),
        )
    };
    expand_text(s, lookup)
}
pub(crate) fn expand_text(s: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    fn expand(
        mut s: &str,
        lookup: &impl Fn(&str) -> Option<String>,
        stack: &mut Vec<String>,
        budget: &mut usize,
        out: &mut String,
    ) -> Option<()> {
        while let Some((prefix, tail)) = s.split_once("${") {
            let Some((key, rest)) = tail.split_once('}') else {
                break;
            };
            *budget = budget.checked_sub(1)?;
            if stack.len() >= 12 || out.len() + prefix.len() + key.len() > 65536 {
                return None;
            }
            out.push_str(prefix);
            if !stack.iter().any(|k| k.eq_ignore_ascii_case(key))
                && let Some(next) = lookup(key)
            {
                stack.push(key.into());
                expand(&next, lookup, stack, budget, out)?;
                stack.pop();
            } else {
                out.push_str("${");
                out.push_str(key);
                out.push('}');
            }
            s = rest;
        }
        if out.len() + s.len() > 65536 {
            return None;
        }
        out.push_str(s);
        Some(())
    }
    if !s.contains("${") {
        return s.into();
    }
    let mut out = String::new();
    if expand(s, &lookup, &mut vec![], &mut 256, &mut out).is_none() {
        return s.into();
    }
    out
}
#[derive(Clone, Debug)]
pub struct Label {
    pub text: String,
    pub offset: Point,
    pub angle: u16,
    pub horizontal: TextAnchor,
    pub vertical: TextAnchor,
    pub font: Lettering,
}

fn reverse(a: TextAnchor, flip: bool) -> TextAnchor {
    if !flip {
        return a;
    }
    match a {
        TextAnchor::Start => TextAnchor::End,
        TextAnchor::Center => a,
        TextAnchor::End => TextAnchor::Start,
    }
}
pub fn field_label(
    sym: &Symbol,
    f: &SymbolField,
    o: &PartOptions,
    (r, m): (u16, bool),
    reference: &str,
    value: &str,
) -> Label {
    let mut text = resolve(sym, o, reference, value, raw(f, o, reference, value));
    if f.show_name && !text.is_empty() {
        text = format!("{}: {text}", f.name);
    }
    let mut offset = rotate(f.offset, r, m);
    let mut angle = caption_rotation(Some(f.rotation), r, m);
    let mut flip = matches!(angle, 90 | 180);
    let mut vertical_flip = flip ^ m;
    if f.automatic
        && let Some((a, b)) = f.auto_orientation
    {
        // Preserve the authored automatic layout in sheet axes as the part turns.
        offset = rotate(f.offset, a, b);
        angle = caption_rotation(Some(f.rotation), a, b);
        flip = matches!(angle, 90 | 180);
        vertical_flip = flip ^ b;
    }
    Label {
        text,
        offset,
        angle: if angle.is_multiple_of(180) { 0 } else { 270 },
        horizontal: reverse(f.horizontal, flip),
        vertical: reverse(f.vertical, vertical_flip),
        font: f.font.clone(),
    }
}
pub(crate) fn pin_axis(
    sym: &Symbol,
    p: &Pin,
    style: &eda_model::schematic::PinText,
) -> (Point, i64) {
    // Follow edited native leads and imported lead strokes. An absent or
    // zero-length lead still has an authored axis.
    let lead = p.lead.filter(|_| p.valid_lead()).or_else(|| {
        if p.inversion.is_some()
            || sym
                .display
                .pin_functions
                .get(&p.id)
                .is_some_and(|d| d.graphic == eda_model::schematic::PinGraphic::EdgeClockHigh)
        {
            // The decoration may extend beyond the electrical endpoint.
            // The shortened artwork can even point in the opposite direction.
            return None;
        }
        let id = style.lead_stroke?;
        let [a, b] = sym.artwork.iter().find(|s| s.id == id)?.vertices.as_slice() else {
            return None;
        };
        Some(Point::new(b.x.checked_sub(a.x)?, b.y.checked_sub(a.y)?))
    });
    match lead {
        Some(v)
            if (v.x == 0) != (v.y == 0)
                && v.x.unsigned_abs().max(v.y.unsigned_abs()) <= i32::MAX as u64 =>
        {
            (
                Point::new(v.x.signum(), v.y.signum()),
                v.x.abs() + v.y.abs(),
            )
        }
        Some(Point { x: 0, y: 0 }) => (style.direction, 0),
        _ => (style.direction, style.length),
    }
}
pub fn pin_labels(sym: &Symbol, p: &Pin, (r, m): (u16, bool)) -> Option<Vec<(bool, Label)>> {
    let style = sym.display.pin_text.get(&p.id)?;
    let (axis, length) = pin_axis(sym, p, style);
    let d = rotate(axis, r, m);
    let mut list = vec![];
    let vert = d.y != 0;
    let at = rotate(p.position, r, m);
    for (name, settings, text) in [
        (true, &style.name, &p.name),
        (false, &style.number, &p.number),
    ] {
        if settings.hidden || text.is_empty() || text == "~" {
            continue;
        }
        let font = settings
            .custom_font
            .as_ref()
            .unwrap_or(&settings.font)
            .clone();
        let mut inside = name && style.inset > 0;
        let mut along = if inside {
            length + style.inset
        } else {
            length / 2
        };
        let mut across = if inside {
            0
        } else {
            let below = !name
                && style.inset == 0
                && !style.name.hidden
                && !p.name.is_empty()
                && p.name != "~";
            (140_000 + font.height / 2) * if below { 1 } else { -1 }
        };
        let mut vertical = vert;
        if let Some(pos) = settings.custom_position {
            along = if pos.to_shoulder { length } else { 0 } + pos.margin;
            across = pos.distance;
            vertical ^= pos.perpendicular;
            inside = false;
        }
        let offset = Point::new(
            at.x + d.x * along + if vert { across } else { 0 },
            at.y + d.y * along + if vert { 0 } else { across },
        );
        list.push((
            name,
            Label {
                text: text.clone(),
                offset,
                angle: if vertical { 270 } else { 0 },
                horizontal: if inside {
                    reverse(TextAnchor::Start, d.x - d.y < 0)
                } else {
                    TextAnchor::Center
                },
                vertical: TextAnchor::Center,
                font,
            },
        ));
    }
    Some(list)
}
