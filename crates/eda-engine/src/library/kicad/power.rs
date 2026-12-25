//! Resolve a virtual marker once. Everything needed to draw it travels with
//! the label, independently of the component library and the source files.
use super::*;
use eda_model::{
    Point,
    schematic::{PowerArt, SymbolField, TextAnchor},
};
pub(crate) fn artwork(
    def: &Node,
    node: &Node,
    owner: &str,
    unit: u16,
    style: u16,
    orientation: (u16, bool),
    mut figure: impl FnMut(&Node) -> Result<eda_model::schematic::PowerFigure>,
) -> Result<PowerArt> {
    let mut normalized = def.clone();
    let mut figures = vec![];
    let mut pin_alpha = None;
    // Some old exports omit a zero length or omit pin lettering entirely.
    // Supply no visible text in those slots.
    let Node::List(items) = &mut normalized else {
        unreachable!()
    };
    for block in items
        .iter_mut()
        .filter(|b| b.atom(0).ok() == Some("symbol"))
    {
        let (n, m) = unit_style(block)?;
        if (n != 0 && n != unit) || (m != 0 && m != style) {
            continue;
        }
        let Node::List(parts) = block else {
            unreachable!()
        };
        let mut retained = vec![];
        for item in parts.drain(2..) {
            if matches!(
                item.atom(0)?,
                "arc" | "rectangle" | "polyline" | "circle" | "bezier"
            ) && item.atom(1).ok() != Some("private")
            {
                figures.push(figure(&item)?);
            } else if item.atom(0)? == "text_box"
                && !(item.atom(1)? == "private" && item.atom(2).is_ok())
            {
                let (frame, lines) = text_box(&item, &mut figure)?;
                figures.push(frame);
                retained.extend(lines);
            } else {
                retained.push(item);
            }
        }
        parts.extend(retained);
        for pin in parts.iter_mut().filter(|p| p.atom(0).ok() == Some("pin")) {
            for (k, v) in [("length", "0"), ("name", ""), ("number", "")] {
                if pin.children(k).next().is_none() {
                    let Node::List(fields) = pin else {
                        unreachable!()
                    };
                    fields.push(Node::List(vec![Node::Atom(k.into()), Node::Atom(v.into())]));
                }
            }
            let alpha = [
                geometry::text_alpha(pin.one("name")?)?.unwrap_or(255),
                geometry::text_alpha(pin.one("number")?)?.unwrap_or(255),
            ];
            pin_alpha = (alpha != [255; 2]).then_some(alpha);
        }
    }
    let geometry::SymbolDrawing {
        mut display,
        pins,
        artwork,
        annotations,
        annotation_colors,
        annotation_alpha,
    } = geometry::symbol(&normalized, owner, unit, style)?;
    ensure!(pins.len() == 1, "Expected one power contact");
    display.physical_supply_global = None;
    let mut opts = Default::default();
    let fields = fields::read(
        node,
        &display.fields,
        Some((
            geometry::coord(node.one("at")?).map(|p| Point::new(p.x, -p.y))?,
            orientation.0,
            orientation.1,
            &mut opts,
        )),
    )?;
    display
        .fields
        .retain(|f| !fields.iter().any(|g| g.id == f.id));
    display.fields.extend(fields);
    if !display.fields.iter().any(|f| f.key == "Value") {
        display.fields.push(SymbolField {
            id: id("parameter", "field", "Value"),
            key: "Value".into(),
            name: "Value".into(),
            value: String::new(),
            font: Default::default(),
            hidden: false,
            show_name: false,
            locked: false,
            offset: Point::new(0, -1_500_000),
            rotation: 0,
            horizontal: TextAnchor::Center,
            vertical: TextAnchor::Center,
            automatic: false,
            auto_orientation: None,
        });
    }
    let mut field_alpha = BTreeMap::new();
    for f in &mut display.fields {
        for prop in def.children("property").chain(node.children("property")) {
            let key = prop.atom(1)?;
            if (key == f.key
                || matches!(f.key.as_str(), "Value" | "Reference")
                    && key.eq_ignore_ascii_case(&f.key))
                && let Some(alpha) = geometry::text_alpha(prop)?
            {
                field_alpha.insert(f.id, alpha);
            }
        }
        if let Some(v) = opts.field_values.get(&f.id) {
            f.value.clone_from(v);
        }
        f.offset.x -= pins[0].position.x;
        f.offset.y -= pins[0].position.y;
        f.automatic = false;
        f.auto_orientation = None;
    }
    Ok(PowerArt {
        locked: false,
        driver: pins[0].electrical_type == eda_model::ElectricalType::PowerOutput,
        local: def
            .children("power")
            .any(|n| n.atom(1).ok() == Some("local")),
        symbol: Symbol {
            display,
            pins,
            artwork,
            annotations,
            id: id(owner, "symbol", ""),
            view: None,
            unit: None,
            name: owner.into(),
            import: None,
            pin_name_offset: None,
        },
        reference: String::new(),
        value: String::new(),
        figures,
        annotation_colors,
        annotation_alpha,
        field_alpha,
        pin_alpha,
    })
}

// Box dimensions are signed in symbol axes. Resolve explicit line breaks
// into attached text runs so both the canvas and the PDF draw the same lines.
fn text_box(
    item: &Node,
    figure: &mut impl FnMut(&Node) -> Result<eda_model::schematic::PowerFigure>,
) -> Result<(eda_model::schematic::PowerFigure, Vec<Node>)> {
    let at = item.one("at")?;
    let size = item.one("size")?;
    let number = |n: &Node, i| -> Result<f64> {
        let x = n.atom(i)?.parse::<f64>()?;
        ensure!(x.is_finite() && x.abs() < 5000., "Invalid power text box");
        Ok(x)
    };
    let (x, y) = (number(at, 1)?, number(at, 2)?);
    let (u, v) = (x + number(size, 1)?, y + number(size, 2)?);
    let mut frame = vec![
        Node::Atom("rectangle".into()),
        Node::parse(&format!("(start {x:.6} {y:.6})"))?,
        Node::parse(&format!("(end {u:.6} {v:.6})"))?,
    ];
    frame.extend(
        item.children("stroke")
            .chain(item.children("fill"))
            .cloned(),
    );
    let shape = figure(&Node::List(frame))?;
    let mut margin = [0.; 4];
    if let Some(m) = item.children("margins").next() {
        for (i, value) in margin.iter_mut().enumerate() {
            *value = number(m, i + 1)?;
        }
    }
    let e = item.one("effects")?;
    let h = number(e.one("font")?.one("size")?, 2)?;
    let just = |key: &str| {
        e.children("justify").any(|j| {
            j.items()
                .iter()
                .any(|v| matches!(v,Node::Atom(a) if a==key))
        })
    };
    let (left, right) = (x.min(u) + margin[0], x.max(u) - margin[2]);
    let (top, bottom) = (y.max(v) - margin[1], y.min(v) + margin[3]);
    let a = if just("left") {
        left
    } else if just("right") {
        right
    } else {
        (left + right) / 2.
    };
    let count = item.atom(1)?.split('\n').count();
    let advance = h * 1.5;
    let start = if just("top") {
        top
    } else if just("bottom") {
        bottom + advance * (count - 1) as f64
    } else {
        (top + bottom + advance * (count - 1) as f64) / 2.
    };
    let mut lines = vec![];
    for (i, text) in item.atom(1)?.split('\n').enumerate() {
        let b = start - i as f64 * advance;
        if !text.is_empty() {
            lines.push(Node::List(vec![
                Node::Atom("text".into()),
                Node::Atom(text.into()),
                Node::parse(&format!(
                    "(at {a:.6} {b:.6} {})",
                    at.atom(3)?.parse::<i32>()?
                ))?,
                e.clone(),
            ]));
        }
    }
    Ok((shape, lines))
}
