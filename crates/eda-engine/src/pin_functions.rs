//! Render a placement without mutating the reusable symbol or its pin identities.
use eda_model::{
    Id, Point, Symbol,
    schematic::{InversionBubble, PartOptions, PinGraphic, PinText, SymbolStroke},
};
use std::borrow::Cow;

pub(crate) fn decoration(
    tip: Point,
    text: &PinText,
    graphic: PinGraphic,
) -> (Point, Option<InversionBubble>, Vec<Vec<Point>>) {
    use PinGraphic::*;
    let axis = text.direction;
    // KiCad uses the pin's text dimensions, independently of the available
    // lead length. A short or zero-length pin can have a reversed pen path.
    let outside = (text.number.font.height / 2).max(1);
    let inside = match text.name.font.height / 2 {
        0 => outside,
        n => n,
    };
    let mut strokes = Vec::new();
    let at = |x: i64, y: i64| {
        Point::new(
            tip.x + axis.x * x + axis.y * y,
            tip.y + axis.y * x - axis.x * y,
        )
    };
    let mut end = tip;
    let mut bubble = None;
    if matches!(graphic, Inverted | InvertedClock) {
        bubble = Some(InversionBubble {
            center: at(-outside, 0),
            radius: outside,
        });
        end = at(-2 * outside, 0);
    }
    if matches!(graphic, Clock | InvertedClock | ClockLow | EdgeClockHigh) {
        let peak = if graphic == EdgeClockHigh {
            end = at(-2 * inside, 0);
            end
        } else {
            at(2 * inside, 0)
        };
        strokes.push(vec![at(0, inside), peak, at(0, -inside)]);
    }
    if matches!(graphic, InputLow | OutputLow | ClockLow) {
        let d = 2 * outside;
        let y = if axis.x + axis.y > 0 { d } else { -d };
        strokes.push(if graphic == OutputLow {
            vec![at(0, y), at(-d, 0)]
        } else {
            vec![at(-d, 0), at(-d, y), tip]
        });
    }
    if graphic == NonLogic {
        let d = outside;
        strokes.push(vec![at(-d, -d), at(d, d)]);
        strokes.push(vec![at(-d, d), at(d, -d)]);
    }
    (end, bubble, strokes)
}

pub fn placed<'a>(symbol: &'a Symbol, options: Option<&PartOptions>) -> Cow<'a, Symbol> {
    let needs_text = |p: &eda_model::Pin| {
        !symbol.display.pin_text.contains_key(&p.id) && !symbol.functions(p).is_empty()
    };
    if options.is_none_or(|o| o.pin_assignments.is_empty()) && !symbol.pins.iter().any(needs_text) {
        return Cow::Borrowed(symbol);
    }
    let corners = crate::alignment::symbol_body_corners(symbol);
    let default = eda_model::schematic::PinAssignment::default();
    let mut s = symbol.clone();
    for p in &mut s.pins {
        let Some(a) = options
            .and_then(|o| o.pin_assignments.get(&p.number))
            .or_else(|| needs_text(p).then_some(&default))
        else {
            continue;
        };
        p.name = a.shown(p, symbol.functions(p));
        let active = options.and_then(|o| symbol.active_function(p, o));
        if let Some(f) = active {
            p.electrical_type = f.electrical_type;
        }
        if p.hidden {
            continue;
        }
        if let std::collections::btree_map::Entry::Vacant(entry) = s.display.pin_text.entry(p.id) {
            let v = p.lead.unwrap_or_else(|| {
                Point::new(
                    p.position.x.clamp(corners[0].x, corners[2].x) - p.position.x,
                    p.position.y.clamp(corners[0].y, corners[2].y) - p.position.y,
                )
            });
            let (direction, length) = if v.y.abs() > v.x.abs() {
                (Point::new(0, v.y.signum()), v.y.abs())
            } else {
                let sign = if v.x != 0 {
                    v.x.signum()
                } else if p.position.x <= 0 {
                    1
                } else {
                    -1
                };
                (Point::new(sign, 0), v.x.abs())
            };
            entry.insert(PinText {
                lead_stroke: None,
                direction,
                length,
                inset: s.pin_name_offset.unwrap_or(200_000),
                name: eda_model::schematic::PinLabel {
                    hidden: a.display.is_none()
                        && !needs_text(p)
                        && symbol.pin_name_offset.is_none()
                        && p.lead.is_none(),
                    ..Default::default()
                },
                number: Default::default(),
            });
        }
        let style = s.display.pin_text.get_mut(&p.id).unwrap();
        if let Some(show) = a.show_number {
            style.number.hidden = !show
        }
        if let Some(show) = a.show_name {
            style.name.hidden = !show
        }
        let Some(f) = active else { continue };
        let d = &symbol.display.pin_functions[&p.id];
        if f.graphic == d.graphic {
            continue;
        }
        s.artwork.retain(|g| !d.decorations.contains(&g.id));
        let (axis, length) = crate::parameters::pin_axis(symbol, p, style);
        style.direction = axis;
        style.length = length;
        let tip = Point::new(
            p.position.x + axis.x * length,
            p.position.y + axis.y * length,
        );
        let (end, bubble, strokes) = decoration(tip, style, f.graphic);
        // Automatic native pin text starts beyond any inward-facing
        // decoration. Imported symbols keep their authored inset.
        if !symbol.display.pin_text.contains_key(&p.id) && symbol.pin_name_offset.is_none() {
            let depth = strokes
                .iter()
                .flatten()
                .map(|q| (q.x - tip.x) * axis.x + (q.y - tip.y) * axis.y)
                .max()
                .unwrap_or(0);
            style.inset += depth.max(0);
        }
        p.inversion = bubble;
        if let Some(g) = s
            .artwork
            .iter_mut()
            .find(|g| Some(g.id) == style.lead_stroke)
        {
            g.vertices = vec![p.position, end];
        } else if end != tip {
            p.lead = None;
            s.artwork.push(SymbolStroke {
                id: p.id,
                ink: Default::default(),
                width: 59055,
                filled: false,
                vertices: vec![p.position, end],
            });
        }
        // This ephemeral pen path is never an authored lead. The text
        // anchor must follow the full length, even if the path reverses.
        style.lead_stroke = None;
        for vertices in strokes {
            s.artwork.push(SymbolStroke {
                id: Id::nil(),
                ink: Default::default(),
                width: 59055,
                filled: false,
                vertices,
            });
        }
    }
    if symbol.artwork.is_empty()
        && symbol.annotations.is_empty()
        && symbol.pin_name_offset.is_none()
    {
        fit_generated_names(symbol, &mut s, corners);
    }
    Cow::Owned(s)
}

// Keep the nominal font for short names. Only synthesized inside labels
// may shrink to fit the far body edge, down to 70% for legibility.
fn fit_generated_names(source: &Symbol, display: &mut Symbol, corners: [Point; 4]) {
    for pin in &display.pins {
        if source.display.pin_text.contains_key(&pin.id) {
            continue;
        }
        let Some(labels) = crate::parameters::pin_labels(display, pin, (0, false)) else {
            continue;
        };
        let Some((_, label)) = labels.into_iter().find(|(name, _)| *name) else {
            continue;
        };
        let style = display.display.pin_text.get_mut(&pin.id).unwrap();
        let axis = style.direction;
        let along = |p: Point| (p.x - label.offset.x) * axis.x + (p.y - label.offset.y) * axis.y;
        let available = along(corners[0]).max(along(corners[2]));
        let [a, b] = label.native_bounds().map(along);
        let needed = a.max(b);
        if needed > available && needed > 0 {
            let scale = (available as f64 / needed as f64).max(0.7);
            let font = &mut style.name.font;
            font.width = (font.width as f64 * scale).floor() as i64;
            font.height = (font.height as f64 * scale).floor() as i64;
        }
    }
}

pub fn check_update(s: &eda_model::ProjectState, new: &Symbol) -> Result<(), String> {
    new.validate_functions()?;
    let Some(old) = s.symbols.symbols.iter().find(|x| x.id == new.id) else {
        return Ok(());
    };
    if old.display.pin_functions == new.display.pin_functions {
        return Ok(());
    }
    for c in s
        .schematic
        .components
        .iter()
        .filter(|c| c.symbol_id == new.id)
    {
        for (n, a) in &c.part_options.pin_assignments {
            new.validate_assignment(n, a)
                .map_err(|e| format!("{} {e}", c.designator))?;
        }
        if c.part_options.locked {
            return Err(format!(
                "Unlock {} before updating pin functions.",
                c.designator
            ));
        }
    }
    Ok(())
}
