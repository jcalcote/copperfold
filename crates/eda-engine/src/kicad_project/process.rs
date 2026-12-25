//! KiCad setup is evidence, never a destination or executable instruction.
//! Only a validated shared registration is applied to the initial job.
use super::*;
use eda_model::{Point, ProjectState, outputs::Grid};

fn origin(setup: &Node, key: &str, notes: &mut BTreeSet<String>) -> Option<[i64; 2]> {
    setup.children(key).next()?;
    let read = || -> Result<[i64; 2]> {
        let n = setup.one(key)?;
        ensure!(n.items().len() == 3, "Expected X and Y");
        layout::xy(n)?;
        let nm = |i| -> Result<i64> {
            let value = n.atom(i)?.parse::<f64>()? * 1e6;
            ensure!(
                (value - value.round()).abs() < 0.0001,
                "Expected whole nanometres"
            );
            Ok(value.round() as i64)
        };
        Ok([nm(1)?, nm(2)?])
    };
    read()
        .map_err(|_| {
            notes.insert(format!(
                "Invalid {key}. Repair source X/Y before using this reference."
            ))
        })
        .ok()
}
fn safe_key(s: &str) -> &str {
    if s.len() <= 80 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        s
    } else {
        "nonportable option"
    }
}
fn preference(n: &Node) -> String {
    if n.items().len() != 2 {
        return "nonportable or composite (ignored)".into();
    }
    if let Ok(v) = n.atom(1)
        && v.len() <= 100
        && (matches!(
            v,
            "yes" | "no" | "true" | "false" | "front" | "back" | "both" | "none"
        ) || v.parse::<f64>().is_ok_and(f64::is_finite)
            || bits(v).is_some())
    {
        return v.into();
    }
    "nonportable (ignored)".into()
}
fn bits(v: &str) -> Option<u128> {
    u128::from_str_radix(&v.strip_prefix("0x")?.replace('_', ""), 16).ok()
}
pub(super) fn import(
    s: &mut ProjectState,
    doc: &Node,
    offset: Point,
    report: &mut Conversion,
) -> Result<()> {
    let setup = doc.one("setup")?;
    let source = s.pcb.board.stack_details.source.get_or_insert_default();
    source.page_nm = [offset.x, offset.y].map(|v| (-v as f64 * 2.54).round() as i64);
    source.auxiliary_nm = origin(setup, "aux_axis_origin", &mut report.notices);
    source.grid_nm = origin(setup, "grid_origin", &mut report.notices);
    for n in setup.items().iter().skip(1) {
        let Ok(tag) = n.atom(0) else { continue };
        match tag {
            "aux_axis_origin" | "grid_origin" | "stackup" => (),
            "pcbplotparams" | "plot_params" => {
                for param in n.items().iter().skip(1) {
                    let key = safe_key(param.atom(0)?);
                    let value = if key.contains("directory")
                        || key.contains("path")
                        || key.contains("callback")
                    {
                        "private (ignored)".into()
                    } else {
                        preference(param)
                    };
                    if source.plot.insert(key.into(), value).is_some() {
                        source.plot.insert(key.into(), "ambiguous".into());
                    }
                }
            }
            "tenting" | "covering" | "plugging" | "capping" | "filling" => {
                source.setup.push(format!(
                    "{tag} · {}",
                    n.items()
                        .iter()
                        .skip(1)
                        .map(|v| match v {
                            Node::Atom(s)
                                if matches!(
                                    s.as_str(),
                                    "yes" | "no" | "front" | "back" | "none"
                                ) =>
                                s.clone(),
                            _ => format!("{} {}", safe_key(v.atom(0).unwrap_or("")), preference(v)),
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                ))
            }
            _ => source
                .setup
                .push(format!("{} · {}", safe_key(tag), preference(n))),
        }
    }
    let plot = &source.plot;
    let get = |k: &str| plot.get(k).map(String::as_str);
    let mut r = s.output_job.registration.unwrap_or_default();
    let mut registration_issue = false;
    if let Some(v) = get("useauxorigin") {
        let aux = matches!(v, "yes" | "true");
        if let Some(pair) = source
            .reference(aux)
            .filter(|_| aux || matches!(v, "no" | "false"))
        {
            r.absolute = false;
            r.origin_nm = pair;
            s.output_job.registration = Some(r);
            report.notices.insert(format!("Gerber and NC drill origin · source {}. Grid and Pick and Place remain independent.",if aux{"drill/place"}else{"page"}));
        } else {
            registration_issue = true;
            source.review.push(format!("Gerber and NC · useauxorigin {v} has no valid reference. Choose a replacement origin in Setup."));
        }
    } else if source.auxiliary_nm.is_some() {
        report.notices.insert(
            "Source drill origin available but not selected. Using native registration.".into(),
        );
    }
    let gerber = match get("outputformat") {
        None | Some("1") => true,
        Some("0" | "2" | "3" | "4" | "5") => false,
        Some(v) => {
            source.review.push(format!(
                "Gerber · unknown outputformat {v}. Review native films."
            ));
            false
        }
    };
    if gerber && !plot.is_empty() {
        if let Some(value) = get("usegerberattributes") {
            r.x2 = matches!(value, "yes" | "true");
            s.output_job.registration = Some(r);
        }
        if let Some(v) = get("gerberprecision") {
            if v != "6" {
                report.notices.insert(format!(
                    "gerberprecision {v} replaced by matched 4:6 mm Gerber and NC grid."
                ));
            }
            r.format = Grid::Mm46;
            s.output_job.registration = Some(r);
        }
        if let Some(v) = get("layerselection") {
            let mask = bits(v);
            let missing = report
                .layers
                .rows
                .iter()
                .filter(|row| {
                    row.copper.is_some()
                        && !row
                            .key
                            .zip(mask)
                            .is_some_and(|(key, b)| key < 128 && b & (1u128 << key) != 0)
                })
                .map(|r| r.name.clone())
                .collect::<Vec<_>>();
            if !missing.is_empty() {
                source.review.push(format!(
                    "Gerber · layerselection lacks {}. Review complete native copper and outline.",
                    missing.join(", ")
                ));
            }
        }
        for (k, safe, reason) in [
            ("mirror", "no", "unmirrored films"),
            ("negative", "no", "positive copper and native mask polarity"),
            ("mode", "1", "filled artwork"),
            ("scaleselection", "1", "1:1 artwork"),
            ("plotframeref", "no", "no page frame"),
            (
                "subtractmaskfromsilk",
                "no",
                "legend clipped to board and cutouts only",
            ),
            ("plotinvisibletext", "no", "visible text only"),
            ("excludeedgelayer", "yes", "separate outline"),
            ("plotpadnumbers", "no", "no extra pad numbers"),
        ] {
            if let Some(v) = get(k)
                && v != safe
            {
                source
                    .review
                    .push(format!("Gerber · {k} {v} replaced by {reason}."));
            }
        }
        if let Some(v) = get("plot_on_all_layers_selection")
            && bits(v) != Some(0)
        {
            source
                .review
                .push("Gerber · plot_on_all_layers_selection replaced by separate films.".into());
        }
    }
    if !plot.is_empty() {
        let text = format!(
            "{} · Native job uses all copper, separate .gbr films and outline, board-clipped silk, matched NC by plating and span. No source folders, callbacks, X2 net attributes or Gerber job file. Inspect original options in Setup.",
            if gerber {
                "Gerber preset"
            } else {
                "Non-Gerber preset · film settings inactive"
            }
        );
        report.notices.insert(text.clone());
        source.setup.push(text);
    }
    if !source.review.is_empty() {
        for msg in &source.review {
            report.notices.insert(format!(
                "{msg} Review and accept the native replacement in job Setup before publication."
            ));
        }
        s.output_job.extensions.insert(
            crate::outputs::SOURCE_REVIEW.into(),
            BTreeMap::from([
                ("pending".into(), "1".into()),
                (
                    "registration".into(),
                    u8::from(registration_issue).to_string(),
                ),
            ]),
        );
    }
    Ok(())
}
