//! Preserve symbol lettering independently of device and board attributes.
use super::{
    Node,
    geometry::{color, coord, mm, quarter},
    id,
};
use anyhow::{Result, ensure};
use eda_model::{
    Point,
    schematic::{Lettering, PartOptions, PinLabel, PinText, SymbolField, TextAnchor},
};

fn flag(n: &Node, key: &str) -> bool {
    n.children(key).any(|v| v.atom(1).ok() != Some("no"))
        || n.items()
            .iter()
            .skip(1)
            .any(|v| matches!(v,Node::Atom(a) if a==key))
}

pub(crate) fn hidden(p: &Node) -> bool {
    if p.children("hide").next().is_some() {
        flag(p, "hide")
    } else {
        p.children("effects").any(|e| flag(e, "hide"))
    }
}
fn font(n: &Node, mut style: Lettering) -> Result<Lettering> {
    if let Some(alpha) = super::geometry::text_alpha(n)? {
        style.alpha = (alpha != 255).then_some(alpha);
    }
    style.color = color(n)?.or(style.color);
    if let Some(e) = n.children("effects").next() {
        style.color = color(e)?.or(style.color);
        if let Some(f) = e.children("font").next() {
            if let Some(size) = f.children("size").next() {
                style.width = mm(size.atom(1)?)?;
                style.height = mm(size.atom(2)?)?;
                ensure!(
                    style.height > 0 && style.width > 0,
                    "Invalid field font size"
                );
            }
            style.color = color(f)?.or(style.color);
            style.bold = flag(f, "bold");
            style.italic = flag(f, "italic");
        }
    }
    Ok(style)
}

pub(super) fn pin(sym: &Node, item: &Node, direction: Point, length: i64) -> Result<PinText> {
    let label = |key: &str, option: &str| -> Result<_> {
        let n = item.one(key)?;
        Ok(PinLabel {
            hidden: sym.children(option).any(|o| flag(o, "hide"))
                || n.children("effects").any(|e| flag(e, "hide")),
            font: font(n, Lettering::default())?,
            ..Default::default()
        })
    };
    let inset = sym
        .children("pin_names")
        .flat_map(|o| o.children("offset"))
        .next()
        .map(|n| mm(n.atom(1)?))
        .transpose()?
        .unwrap_or(200_000);
    Ok(PinText {
        lead_stroke: None,
        name: label("name", "pin_names")?,
        number: label("number", "pin_numbers")?,
        direction,
        length,
        inset,
    })
}

pub(crate) fn read(
    node: &Node,
    defaults: &[SymbolField],
    placed: Option<(Point, u16, bool, &mut PartOptions)>,
) -> Result<Vec<SymbolField>> {
    let mut out = Vec::new();
    let mut placed = placed;
    for p in node.children("property") {
        let key = match p.atom(1)? {
            k if k.eq_ignore_ascii_case("Reference") => "Reference",
            k if k.eq_ignore_ascii_case("Value") => "Value",
            other => other,
        };
        let identity = id("parameter", "field", key);
        let inherited = defaults.iter().find(|f| f.id == identity);
        let location = p.children("at").next();
        let value = p.atom(2)?.to_string();
        if let Some((_, _, _, opts)) = &mut placed
            && !matches!(key, "Reference" | "Value")
        {
            opts.field_values.insert(identity, value.clone());
        }
        if location.is_none()
            && inherited.is_none()
            && !hidden(p)
            && matches!(key, "Reference" | "Value")
            && p.children("effects").next().is_none()
        {
            // Minimal exports without placement retain native automatic captions.
            continue;
        }
        let mut f = inherited.cloned().unwrap_or_else(|| SymbolField {
            id: identity,
            key: key.into(),
            name: key.into(),
            value: String::new(),
            hidden: location.is_none(),
            locked: false,
            show_name: false,
            automatic: false,
            auto_orientation: None,
            offset: Point::default(),
            rotation: 0,
            horizontal: TextAnchor::Center,
            vertical: TextAnchor::Center,
            font: Lettering::default(),
        });
        if placed.is_some()
            && inherited.is_some()
            && location.is_none()
            && p.children("effects").next().is_none()
            && p.children("hide").next().is_none()
            && p.children("show_name").next().is_none()
        {
            continue;
        }
        f.value = value;
        if placed.is_some() && (location.is_some() || p.children("effects").next().is_some()) {
            // Explicit instances carry their own display flags. Omitted flags
            // use the KiCad defaults even when a library field shows its name.
            f.show_name = false;
            f.hidden = false;
        }
        if let Some(at) = location {
            f.offset = coord(at)?;
            f.rotation = ((4 - quarter(at.atom(3).unwrap_or("0"))?) % 4 * 90) as u16;
            if let Some((origin, r, m, _)) = &placed {
                let delta = Point::new(f.offset.x - origin.x, -f.offset.y - origin.y);
                f.offset = crate::parameters::inverse(delta, *r, *m);
                f.automatic = !flag(p, "do_not_autoplace")
                    && (flag(node, "fields_autoplaced") || flag(p, "autoplace"));
                f.auto_orientation = f.automatic.then_some((*r, *m));
            }
        }
        if let Some(e) = p.children("effects").next() {
            f.hidden = flag(e, "hide");
            f.horizontal = TextAnchor::Center;
            f.vertical = TextAnchor::Center;
            for j in e.children("justify") {
                if flag(j, "left") {
                    f.horizontal = TextAnchor::Start
                }
                if flag(j, "right") {
                    f.horizontal = TextAnchor::End
                }
                if flag(j, "top") {
                    f.vertical = TextAnchor::Start
                }
                if flag(j, "bottom") {
                    f.vertical = TextAnchor::End
                }
            }
        }
        if p.children("hide").next().is_some() {
            f.hidden = flag(p, "hide")
        }
        if p.children("show_name").next().is_some() {
            f.show_name = flag(p, "show_name")
        }
        f.font = font(p, f.font)?;
        out.push(f);
    }
    Ok(out)
}

pub(super) fn derived(units: &mut [eda_model::Symbol], chain: &[(&str, &Node)]) -> Result<()> {
    // KiCad flattens the root geometry and DNP with the immediate parent's
    // four exclusions. Check the other explicit values even when overridden.
    for (level, (_, n)) in chain.iter().enumerate().rev().skip(1) {
        for sym in &mut *units {
            if let Some(root) = &mut sym.display.hardware {
                let mut flags = super::hardware_defaults(n, n.atom(1)?)?;
                if level == 1 {
                    flags.dnp = root.dnp;
                    *root = flags;
                }
            }
            let fields = &mut sym.display.fields;
            for f in read(n, fields, None)? {
                fields.retain(|v| v.id != f.id);
                fields.push(f);
            }
        }
    }
    Ok(())
}
