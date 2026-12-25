//! Classify source-only board objects before accepting a full conversion.
use super::*;

pub(super) fn inspect(doc: &Node, notes: &mut BTreeSet<String>) -> Result<()> {
    let mut omitted = BTreeMap::new();
    let mut routes = BTreeSet::new();
    for n in doc.items().iter().skip(1) {
        let tag = n.atom(0)?;
        if matches!(tag, "segment" | "arc" | "via")
            && let Ok(id) = n.value("uuid")
        {
            ensure!(routes.insert(id), "Duplicate routed object {id}");
        }
        if tag == "footprint" {
            for g in n.items().iter().skip(2).filter(|g| {
                g.atom(0)
                    .is_ok_and(|t| t.starts_with("fp_") || t == "property")
            }) {
                if g.children("layer").next().is_none() && g.atom(0)? == "property" {
                    continue;
                }
                let layer = g.one("layer")?.atom(1)?;
                if n.children("path").next().is_none() {
                    ensure!(
                        layer != "Edge.Cuts"
                            && !layer.ends_with(".Paste")
                            && (!layer.ends_with(".Mask") || g.atom(0)? == "fp_poly"),
                        "Unsupported unlinked footprint graphic on {layer}"
                    );
                }
                if layer.ends_with(".Cu") {
                    ensure!(
                        g.atom(0)? == "fp_poly" && matches!(layer, "F.Cu" | "B.Cu")
                            || matches!(g.atom(0)?, "fp_text" | "property"),
                        "Unsupported footprint copper graphic on {layer}"
                    );
                }
            }
        }
        if !tag.starts_with("gr_") && !matches!(tag, "target" | "dimension" | "image") {
            continue;
        }
        let layer = n.scalar("layer")?;
        let copper = layer.ends_with(".Cu");
        match tag {
            "target" if !copper => {
                let at = n.one("at")?;
                layout::xy(at)?;
                notes.insert(format!("Alignment target {} at ({}, {}) mm on {layer}, size {} mm omitted. Check registration separately, no cut or mark fabricated.",n.atom(1)?,at.atom(1)?,at.atom(2)?,n.scalar("size")?));
            }
            "gr_text" if copper => (),
            "gr_rect" if matches!(layer, "F.Mask" | "B.Mask" | "F.Paste" | "B.Paste") => (),
            "gr_poly" if matches!(layer, "F.Cu" | "B.Cu" | "F.Mask" | "B.Mask") => (),
            _ if copper || matches!(layer, "F.Mask" | "B.Mask" | "F.Paste" | "B.Paste") => {
                bail!("Unsupported {tag} on {layer}")
            }
            _ if layer == "Edge.Cuts"
                || tag.starts_with("gr_") && crate::drawings::supported(layer) => {}
            "gr_rect" | "gr_text" | "gr_line" | "gr_poly" | "gr_text_box"
                if matches!(layer, "F.SilkS" | "B.SilkS") => {}
            _ => *omitted.entry((tag, layer)).or_insert(0) += 1,
        }
    }
    for ((tag, layer), count) in omitted {
        notes.insert(format!("Omitted {count} × {tag} on {layer}. Recreate required dimensions or artwork before release."));
    }
    for g in doc.children("generated") {
        let members = g.one("members")?;
        ensure!(
            g.scalar("type")? == "tuning_pattern"
                && members.items().len() > 1
                && members
                    .items()
                    .iter()
                    .skip(1)
                    .all(|n| matches!(n,Node::Atom(s) if routes.contains(s.as_str()))),
            "Unsupported generator or unresolved tuning copper"
        );
        notes.insert(format!("Tuning pattern {} on {} retained as {} routed members. Handles and tuning parameters lost. Recheck length and skew.",g.scalar("uuid")?,g.scalar("layer")?,members.items().len()-1));
    }
    let arcs = doc
        .children("gr_arc")
        .filter(|n| n.value("layer").ok() == Some("Edge.Cuts"))
        .count();
    if arcs > 0 {
        notes.insert(format!("{arcs} board arcs. Exact internal semicircular slots retain native endpoints and width. Other supported arcs become straight chords, maximum deviation 0.001 mm. Review machined outline."));
    }
    if doc.one("setup")?.children("stackup").next().is_some() {
        notes.insert("Review core/prepreg roles, loss tangent, mask color (mask thickness is metadata only, rounded to µm), copper finish and impedance constraints separately. Inner power layers use positive copper.".into());
    }
    notes.insert("Check source grid origin, via process, solder mask bridges, class priorities and drill sizes. Recheck board constraints and pin conflict matrix in native DRC and ERC. Review same-net connections after repour, including priority and minimum thickness, before fabrication.".into());
    Ok(())
}
