//! Resolve declarations in their source scope. Package and downloaded content
//! must never gain the host lookup privileges of a user-selected local board.
use super::*;
use crate::{
    kicad_project::models::{ModelData, lookup},
    mechanical,
};
use base64::Engine;
use eda_model::schematic::{StepAsset, StepBinding};

fn entry<'a>(scope: &'a Node, name: &str) -> Result<Option<&'a Node>> {
    let mut found = None;
    for file in scope
        .children("embedded_files")
        .flat_map(|n| n.children("file"))
    {
        if file.children("name").any(|n| n.atom(1).ok() == Some(name)) {
            file.scalar("name")?;
            ensure!(
                found.replace(file).is_none(),
                "Ambiguous embedded model file"
            );
            ensure!(
                matches!(file.scalar("type")?, "model" | "other"),
                "Invalid embedded model file type"
            );
        }
    }
    Ok(found)
}

fn embedded(fp: &Node, board: Option<&Node>, name: &str) -> Result<Option<String>> {
    let local = entry(fp, name)?;
    // KiCad can put only the checksum on a footprint, with data at board scope.
    let file = if let Some(file) = local.filter(|f| f.children("data").next().is_some()) {
        file
    } else {
        let Some(file) = board.map(|b| entry(b, name)).transpose()?.flatten() else {
            return Ok(None);
        };
        if let Some(stub) = local
            && stub.children("checksum").next().is_some()
        {
            ensure!(
                stub.scalar("checksum")?
                    .eq_ignore_ascii_case(file.scalar("checksum")?),
                "Embedded STEP checksum mismatch"
            );
        }
        file
    };
    let data = file.one("data")?;
    let mut text = String::new();
    for i in 1..data.items().len() {
        text.push_str(data.atom(i)?);
        ensure!(
            text.len() <= 44 * 1024 * 1024,
            "Embedded model data too large"
        );
    }
    let encoded = text
        .strip_prefix('|')
        .and_then(|v| v.strip_suffix('|'))
        .context("Malformed embedded model data")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(encoded)?;
    let mut reader = zstd::stream::read::Decoder::new(bytes.as_slice())?;
    reader.window_log_max(25)?;
    let mut output = Vec::new();
    reader
        .take(mechanical::STEP_BYTES as u64 + 1)
        .read_to_end(&mut output)?;
    ensure!(
        !output.is_empty() && output.len() <= mechanical::STEP_BYTES,
        "Empty or excessive embedded model"
    );
    Ok(Some(mechanical::step_text(output)?))
}

pub(crate) fn supported(path: &str) -> bool {
    is_step(path) || path.to_ascii_lowercase().ends_with(".wrl")
}

pub(super) fn is_step(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("step") || ext.eq_ignore_ascii_case("stp"))
}

pub(crate) fn local_models(
    fp: &Node,
    board: Option<&Node>,
    root: &Path,
) -> Result<(Option<StepModel>, Vec<String>)> {
    let mut notices = vec![];
    let model = read_models(
        fp,
        board,
        board.is_some() && fp.scalar("layer")? == "B.Cu",
        &mut notices,
        |reference| lookup(root, reference),
    )?;
    Ok((model, notices))
}

impl Package {
    pub(super) fn model(
        &self,
        fp: &Node,
        part: &str,
        notices: &mut Vec<String>,
    ) -> Result<Option<StepModel>> {
        if let Some((model, notes)) = &self.local_models {
            notices.extend(notes.iter().cloned());
            return Ok(model.clone());
        }
        if fp.children("model").next().is_none() {
            let mut matches = self.files.iter().filter(|(file, _)| {
                is_step(file) && Path::new(file).file_stem().and_then(|x| x.to_str()) == Some(part)
            });
            let Some((name, contents)) = matches.next() else {
                return Ok(None);
            };
            ensure!(matches.next().is_none(), "ambiguous STEP file");
            notices.push(format!("Retains STEP model {name}"));
            return Ok(Some(StepModel {
                name: name.clone(),
                contents: contents.clone(),
                ..Default::default()
            }));
        }
        read_models(fp, None, false, notices, |reference| {
            let relative = reference
                .strip_prefix("${KIPRJMOD}/")
                .unwrap_or(reference)
                .trim_start_matches("./");
            if !reference.contains(':')
                && !reference.starts_with('/')
                && !reference.split('/').any(|v| v == "..")
                && let Some(contents) = self.files.get(relative)
            {
                return Ok(ModelData::Present(contents.clone()));
            }
            if let Some(root) = &self.local_root {
                lookup(root, reference)
            } else if reference.contains(':')
                || reference.starts_with('/')
                || reference.split('/').any(|v| v == "..")
            {
                Ok(ModelData::Denied)
            } else {
                Ok(ModelData::Missing)
            }
        })
    }
}

fn read_models(
    fp: &Node,
    board: Option<&Node>,
    bottom: bool,
    notices: &mut Vec<String>,
    lookup: impl Fn(&str) -> Result<ModelData>,
) -> Result<Option<StepModel>> {
    let count = fp.children("model").count();
    if count == 0 {
        return Ok(None);
    }
    ensure!(
        count <= mechanical::MAX_PLACEMENTS,
        "Too many STEP placements"
    );
    let mut model = StepModel::default();
    let mut keys = Vec::new();
    let mut denied = Vec::new();
    let mut bytes = 0;
    for (index, node) in fp.children("model").enumerate() {
        ensure!(node.atom(1)?.len() <= 4096, "Model reference too long");
        let reference = node.atom(1)?.replace('\\', "/");
        let filename = reference
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .context("Empty model filename")?;
        let mut hidden = None;
        for n in node.items().iter().skip(2) {
            let flag = match n {
                Node::Atom(a) if a == "hide" => true,
                _ => match n.atom(0)? {
                    "hide" => match node.scalar("hide")? {
                        "yes" => true,
                        "no" => false,
                        _ => bail!("Invalid model visibility"),
                    },
                    "opacity" | "offset" | "at" | "rotate" | "scale" => continue,
                    _ => bail!("Unsupported model field for {filename}"),
                },
            };
            ensure!(hidden.replace(flag).is_none(), "Duplicate model visibility");
        }
        let opacity = if node.children("opacity").next().is_some() {
            node.scalar("opacity")?.parse::<f64>()?
        } else {
            1.
        };
        ensure!((0.0..=1.0).contains(&opacity), "Invalid model opacity");
        let transform = model_transform(node, bottom)?;
        if index == 0 {
            model.placement = transform
        } else {
            model.additional_placements.push(transform)
        }
        let asset = if let Some(id) = keys.iter().position(|key| key == &reference) {
            id
        } else {
            let data = if !supported(&reference) {
                ModelData::Missing
            } else if let Some(name) = reference.strip_prefix("kicad-embed://") {
                embedded(fp, board, name)?.map_or(ModelData::Missing, ModelData::Present)
            } else {
                lookup(&reference)?
            };
            denied.push(data == ModelData::Denied);
            let data = match data {
                ModelData::Present(s) => Some(s),
                _ => None,
            };
            bytes += data
                .as_deref()
                .map(mechanical::step_bytes)
                .transpose()?
                .as_deref()
                .map_or(0, <[u8]>::len);
            ensure!(
                bytes <= mechanical::STEP_BYTES,
                "STEP collection exceeds 32 MiB"
            );
            let relative = reference.strip_prefix("${KIPRJMOD}/").unwrap_or(&reference);
            let name =
                if relative.starts_with('/') || relative.contains(':') || relative.contains("..") {
                    filename
                } else {
                    relative
                }
                .to_owned();
            let id = keys.len();
            if id == 0 {
                model.name = name;
                model.missing = data.is_none();
                model.contents = data.unwrap_or_default();
            } else {
                model.assets.push(StepAsset {
                    name,
                    contents: data,
                });
            }
            keys.push(reference);
            id
        };
        model.bindings.push(StepBinding {
            asset,
            denied: denied[asset],
            hidden: hidden.unwrap_or(false),
            opacity: opacity.to_string(),
        });
    }
    if model.bindings.iter().all(|b| *b == StepBinding::default()) {
        model.bindings.clear();
    }
    let bodies = mechanical::step_bodies(&model)?;
    for (i, body) in bodies.iter().enumerate() {
        let n = bodies.iter().filter(|b| b.asset == body.asset).count();
        let name = &body.name;
        let wrl = name.to_ascii_lowercase().ends_with(".wrl");
        let status = if denied[body.asset] {
            format!("3D model location denied · {name} · use Load STEP for repair")
        } else if !supported(name) {
            format!("Unsupported 3D model format · {name}")
        } else if body.missing {
            format!("3D model unavailable · {name} ({n} occurrences) · use Load STEP for repair")
        } else if wrl {
            if let Some(error) = &body.error {
                format!(
                    "VRML {name} retained, cannot be rendered · {error} · no checks or STEP export"
                )
            } else {
                format!(
                    "VRML {name} ({n} placements) · Display mesh only. No solid clearance or STEP export. Use Load STEP for explicit replacement."
                )
            }
        } else if let Some(error) = &body.error {
            if n > 1 && !(board.is_some() && body.open_shell) && body.source_status != "unsupported"
            {
                bail!("Invalid repeated STEP model {name}: {error}")
            }
            format!(
                "Embedded STEP {name} ({n} placements) cannot be rendered: {error}. No solid for 3D clearance or STEP export."
            )
        } else if body.model.as_ref().is_some_and(|m| m.preview_only()) {
            format!(
                "STEP {name} ({n} placements) · Surface preview only. Bounding box screening, no solid clearance or STEP export."
            )
        } else if n > 1 {
            format!("Retains {n} placements of STEP model {name}")
        } else {
            format!("Retains STEP model {name}")
        };
        if let Some(note) = &body.note {
            notices.push(format!("Body #{} · {name} · {note}", i + 1));
        }
        if !wrl
            && model
                .asset(body.asset)
                .and_then(|(_, data)| data)
                .is_some_and(|text| text.starts_with('\0'))
        {
            notices.push(format!(
                "Body #{} · {name} · Original non-UTF-8 STEP retained. Solid exchange uses facets.",
                i + 1
            ));
        }
        let hidden = if body.hidden {
            " · Hidden, omitted from checks and export"
        } else {
            ""
        };
        notices.push(format!(
            "Body #{} · {status}{hidden} · opacity {}",
            i + 1,
            body.opacity
        ));
    }
    Ok(Some(model))
}
