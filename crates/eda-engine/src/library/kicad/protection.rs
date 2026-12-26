//! KiCad process controls. Absence is distinct from an explicit no.
use super::*;
use eda_model::pcb::{ViaProcess, ViaProtection};

fn choice(s: &str) -> Result<Option<bool>> {
    match s {
        "yes" => Ok(Some(true)),
        "no" => Ok(Some(false)),
        "none" => Ok(None),
        _ => bail!("Expected yes, no or none, found {s}"),
    }
}

type Faces = [Option<bool>; 2];

fn sides<'a>(fields: impl Iterator<Item = &'a Node>, legacy: bool) -> Result<Option<Faces>> {
    let mut result = None;
    let mut seen = [false; 2];
    let mut bare = None;
    for field in fields {
        // Each field is a complete optional pair. KiCad resets the other
        // face when a second, disjoint legacy field follows.
        let values = result.insert([None; 2]);
        let single = field.items().len() == 1
            || (legacy && field.items().len() == 2 && field.atom(1).ok() == Some("none"));
        if single {
            ensure!(seen == [false; 2], "Conflicting empty face controls");
            seen = [true; 2];
            continue;
        }
        for entry in field.items().iter().skip(1) {
            let (name, v) = match entry {
                Node::Atom(name) if legacy => (name.as_str(), Some(true)),
                Node::List(list) if list.len() == 2 => (entry.atom(0)?, choice(entry.atom(1)?)?),
                _ => bail!("Expected (front yes/no/none) or (back yes/no/none)"),
            };
            let is_bare = matches!(entry, Node::Atom(_));
            ensure!(
                *bare.get_or_insert(is_bare) == is_bare,
                "Mixed legacy and structured controls"
            );
            let i = match name {
                "front" => 0,
                "back" => 1,
                _ => bail!("Unknown face {name}"),
            };
            ensure!(!seen[i], "Conflicting or duplicate {name} controls");
            seen[i] = true;
            values[i] = v;
        }
    }
    Ok(result)
}

pub(crate) fn split(n: &Node) -> bool {
    ["tenting", "covering", "plugging"]
        .iter()
        .any(|key| n.children(key).count() > 1)
}
pub(crate) const SPLIT_NOTICE: &str = "Split via or pad face settings. KiCad uses the final field and resets the omitted face. Check both sides.";
pub(crate) fn pad(n: &Node) -> Result<Option<Faces>> {
    let mut fields = n.children("tenting").collect::<Vec<_>>();
    if n.children("padstack").next().is_some() {
        let stack = n.one("padstack")?;
        ensure!(
            n.children("tenting").next().is_none(),
            "Conflicting top-level and nested pad tenting. Keep one set of face controls."
        );
        ensure!(
            n.one("drill").is_err() || n.one("drill")?.children("offset").next().is_none(),
            "Cannot combine padstack layer overrides with an offset hole"
        );
        let mut layers = std::collections::BTreeSet::new();
        for child in stack.items().iter().skip(1) {
            if child.atom(0)? == "mode" {
                ensure!(
                    matches!(stack.scalar("mode")?, "front_inner_back" | "custom"),
                    "Unknown padstack mode"
                );
                continue;
            }
            ensure!(
                child.atom(0)? == "layer"
                    && matches!(child.atom(1)?, "F.Cu" | "B.Cu")
                    && layers.insert(child.atom(1)?)
                    && child.items().len() >= 3,
                "Expected unique outer copper layer in mask-only padstack"
            );
            for value in child.items().iter().skip(2) {
                ensure!(
                    value.atom(0)? == "tenting",
                    "Layer-dependent padstack geometry requires review"
                );
                fields.push(value);
            }
        }
        ensure!(
            fields.len() == 1,
            "Keep one nested pad tenting field. Layer-dependent padstacks need review"
        );
    }
    sides(fields.into_iter(), true)
        .context("Check pad tenting and remove conflicting face settings")
}

fn processes(n: &Node, old: bool) -> Result<ViaProcess<Option<bool>>> {
    let absent = old.then_some(false);
    let pair = |key| -> Result<Faces> {
        Ok(sides(n.children(key), false)
            .with_context(|| format!("Check {key}"))?
            .unwrap_or([absent; 2]))
    };
    let single = |key| -> Result<Option<bool>> {
        if n.children(key).next().is_none() {
            return Ok(absent);
        }
        let value = choice(n.scalar(key)?).with_context(|| format!("Check {key}"))?;
        ensure!(
            value.is_some() || n.atom(0)? != "setup",
            "Expected yes or no for setup {key}"
        );
        Ok(value)
    };
    Ok(ViaProcess {
        covering: pair("covering")?,
        plugging: pair("plugging")?,
        filling: single("filling")?,
        capping: single("capping")?,
    })
}

pub(crate) fn setup(n: &Node) -> Result<([bool; 2], ViaProcess<bool>)> {
    let tenting = sides(n.children("tenting"), true)
        .context("Check setup tenting")?
        .map_or([true; 2], |v| v.map(Option::unwrap_or_default));
    let p = processes(n, false).context("Check setup via fabrication settings")?;
    Ok((
        tenting,
        ViaProcess {
            covering: p.covering.map(Option::unwrap_or_default),
            plugging: p.plugging.map(Option::unwrap_or_default),
            filling: p.filling.unwrap_or_default(),
            capping: p.capping.unwrap_or_default(),
        },
    ))
}

pub(crate) fn via(n: &Node, old: bool, defaults: [bool; 2]) -> Result<([bool; 2], ViaProtection)> {
    let flags = sides(n.children("tenting"), true)
        .context("Check via tenting")?
        .unwrap_or_default();
    Ok((
        std::array::from_fn(|i| flags[i].unwrap_or(defaults[i])),
        ViaProtection {
            inherit_tenting: flags.map(|v| v.is_none()),
            process: processes(n, old)?,
        },
    ))
}

/// PCB flags are ordered setters. The pad reader sets both boolean states,
/// while the via reader changes mode only for enabled flags.
pub(crate) fn land_policy(n: &Node) -> Result<Option<eda_model::pcb::LandPolicy>> {
    use eda_model::pcb::{LandMode::*, LandPolicy};
    let via = n.atom(0)? == "via";
    let mut mode = All;
    let mut zones = None;
    let mut seen = std::collections::BTreeSet::new();
    for f in n.items().iter().skip(1) {
        let Ok(
            tag @ ("remove_unused_layers"
            | "keep_end_layers"
            | "start_end_only"
            | "zone_layer_connections"),
        ) = f.atom(0)
        else {
            continue;
        };
        ensure!(seen.insert(tag), "Duplicate {tag}");
        if tag == "zone_layer_connections" {
            let mut mask = 0;
            for i in 1..f.items().len() {
                let raw = f.atom(i)?;
                let l = crate::kicad_project::copper_layer(raw)
                    .context("Expected a copper layer for zone_layer_connections")?;
                if let eda_model::Layer::Inner(k) = l {
                    ensure!(
                        (1..=62).contains(&k) && raw == format!("In{k}.Cu"),
                        "Invalid zone layer {raw}"
                    );
                }
                ensure!(mask & l.bit() == 0, "Duplicate zone layer {raw}");
                mask |= l.bit();
            }
            zones = Some(mask);
            continue;
        }
        ensure!(
            via || tag != "start_end_only",
            "start_end_only requires a via"
        );
        let enabled = match f.items().len() {
            1 => true,
            2 => match f.atom(1)? {
                "yes" | "true" => true,
                "no" | "false" => false,
                _ => bail!("Invalid {tag} setting"),
            },
            _ => bail!("Malformed {tag}"),
        };
        mode = match (tag, enabled) {
            ("remove_unused_layers", true) => Connected,
            ("keep_end_layers", true) => KeepEnds,
            ("start_end_only", true) => EndsOnly,
            (_, false) if via => mode,
            ("keep_end_layers", false) => Connected,
            _ => All,
        };
    }
    if mode == All && zones.is_none() {
        return Ok(None);
    }
    ensure!(
        via || n.atom(2)? == "thru_hole",
        "Conditional lands require a plated through pad or via"
    );
    Ok(Some(LandPolicy {
        mode,
        source_zones: zones,
        repoured: 0,
    }))
}
