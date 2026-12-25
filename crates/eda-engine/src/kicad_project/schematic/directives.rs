use super::*;
use eda_model::{
    directives::*,
    schematic::{PartOptions, Sheet},
};
pub(super) fn read(
    page: &mut Sheet,
    doc: &Node,
    defaults: art::Defaults,
    notes: &mut BTreeSet<String>,
) -> Result<()> {
    for node in doc.children("rule_area") {
        let g = art::figure(node.one("polyline")?, defaults, false)?;
        let b = Blanket {
            vertices: g.points().collect(),
            width_um: g.width_um,
            style: g.style,
            collapsed: false,
            exclude: Exclusions {
                bom: !flag(node, "in_bom", true)?,
                board: !flag(node, "on_board", true)?,
                dnp: flag(node, "dnp", false)?,
                simulation: flag(node, "exclude_from_sim", false)?,
            },
        };
        ensure!(
            b.valid(),
            "{} · invalid or self-intersecting rule area",
            page.name
        );
        page.directives.push(Directive {
            id: Id::new_v4(),
            sheet_id: page.id,
            color: if node
                .one("polyline")?
                .children("stroke")
                .any(|stroke| stroke.children("color").next().is_some())
            {
                g.color
            } else {
                [197, 32, 45]
            },
            locked: false,
            source: Some("rule_area".into()),
            kind: Kind::Blanket(b),
        });
    }
    for node in doc
        .children("directive_label")
        .chain(doc.children("netclass_flag"))
    {
        set(page, node, None, notes)?;
    }
    Ok(())
}
pub(super) fn set(
    page: &mut Sheet,
    node: &Node,
    owner: Option<Id>,
    notes: &mut BTreeSet<String>,
) -> Result<()> {
    if owner.is_some() && node.children("property").next().is_none() {
        return Ok(());
    }
    let position = at(node)?;
    let mut fields = crate::library::kicad::fields::read(
        node,
        &[],
        Some((position, 0, false, &mut PartOptions::default())),
    )?;
    for f in &mut fields {
        f.id = Id::new_v4();
        if !matches!(f.key.as_str(), "Net Class" | "Netclass" | "Component Class") {
            notes.insert(format!(
                "{} · retained {} = {} as display data only",
                page.name, f.key, f.value
            ));
        }
    }
    let style = if owner.is_some() {
        Marker::Label
    } else {
        match node.value("shape").unwrap_or("round") {
            "round" => Marker::Round,
            "diamond" => Marker::Diamond,
            "rectangle" => Marker::Rectangle,
            "dot" => Marker::Dot,
            other => bail!("Unsupported directive shape {other}"),
        }
    };
    let angle = node.one("at")?.atom(3).unwrap_or("0").parse::<f64>()?;
    ensure!(angle % 90. == 0., "Invalid directive orientation");
    let length = parse_length(node.value("length").unwrap_or("2.54"), Unit::Millimeter)
        .map_err(anyhow::Error::msg)?;
    let d = Directive {
        id: Id::new_v4(),
        sheet_id: page.id,
        color: text_color(node, notes)?.unwrap_or([130, 0, 132]),
        locked: false,
        source: Some(node.atom(0)?.into()),
        kind: Kind::Set(ParameterSet {
            position,
            style,
            rotation: (-angle).rem_euclid(360.) as u16,
            length,
            caption: if owner.is_some() {
                String::new()
            } else {
                node.atom(1)?.into()
            },
            caption_offset: Point::new(300000, -900000),
            hidden: crate::library::kicad::fields::hidden(node),
            fields,
            target: owner,
        }),
    };
    ensure!(d.valid(), "Invalid directive in {}", page.name);
    page.directives.push(d);
    Ok(())
}
pub(super) fn settings(state: &mut ProjectState, notes: &mut BTreeSet<String>) {
    let mut o = state.manifest.bus_options();
    for d in state.schematic.sheets.iter().flat_map(|p| &p.directives) {
        if let Kind::Set(p) = &d.kind {
            for f in &p.fields {
                o.user_nets |= matches!(f.key.as_str(), "Net Class" | "Netclass");
                o.user_components |= f.key == "Component Class";
            }
        }
    }
    o.user_components |= state
        .schematic
        .components
        .iter()
        .any(|c| !c.part_options.source_classes.is_empty());
    if o.user_nets || o.user_components {
        state.manifest.set_bus_options(&o);
        notes.insert(format!("User-Defined Classes · Generate Net Classes {} · Generate Component Classes {}. Review membership in Update PCB.",o.user_nets,o.user_components));
    }
}
