use crate::checks::drc;
use crate::geometry::{P, Shape, copper};
use eda_model::{Id, ProjectRevision, ProjectState};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("coordinate is outside Gerber/NC Drill 4:3 range")]
    CoordinateRange,
    #[error("drill diameter is below the NC Drill output resolution")]
    DrillDiameter,
    #[error("destination already exists and is not empty")]
    DestinationExists,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeneratedFile {
    pub path: String,
    pub size: usize,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OutputManifest {
    pub project_id: Id,
    pub project_revision: ProjectRevision,
    pub document_revisions: BTreeMap<String, u64>,
    pub job_id: Id,
    pub job_settings_sha256: String,
    pub validation_status: String,
    pub files: Vec<GeneratedFile>,
}

pub struct OutputInspection {
    pub matches_manifest: bool,
    pub size: u64,
    pub preview: String,
    pub truncated: bool,
}

impl GeneratedFile {
    pub fn inspect(&self, directory: &Path) -> std::io::Result<OutputInspection> {
        let name = Path::new(&self.path);
        if name.file_name().is_none_or(|n| n != name.as_os_str()) {
            return Err(std::io::Error::other("Invalid output file name"));
        }
        let path = directory.join(name);
        if !fs::symlink_metadata(&path)?.is_file() {
            return Err(std::io::Error::other("Expected a regular output file"));
        }
        let mut file = fs::File::open(path)?;
        let mut digest = Sha256::new();
        let mut size = 0_u64;
        let mut preview = Vec::new();
        let mut buf = [0; 8192];
        const LIMIT: usize = 16 * 1024;
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            size += n as u64;
            digest.update(&buf[..n]);
            preview.extend_from_slice(&buf[..n.min(LIMIT - preview.len())]);
        }
        Ok(OutputInspection {
            matches_manifest: size == self.size as u64 && hex(&digest.finalize()) == self.sha256,
            size,
            preview: String::from_utf8_lossy(&preview).into_owned(),
            truncated: size > LIMIT as u64,
        })
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
fn hash(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}
fn to_um(native: f64) -> Result<i64, ExportError> {
    let um = (native * 127.0 / 50_000.0).round();
    if !um.is_finite() || um.abs() > 9_999_999.0 {
        return Err(ExportError::CoordinateRange);
    }
    Ok(um as i64)
}
fn coord(point: P) -> Result<String, ExportError> {
    Ok(format!("X{:07}Y{:07}", to_um(point.x)?, to_um(point.y)?))
}
fn size_mm(native: f64) -> Result<String, ExportError> {
    Ok(format!("{:.3}", to_um(native)? as f64 / 1_000.0))
}

#[derive(Clone)]
enum Item {
    Flash {
        shape: &'static str,
        width: f64,
        height: f64,
        at: P,
    },
    RoundedFlash {
        width: f64,
        height: f64,
        radius: f64,
        at: P,
    },
    Draw {
        width: f64,
        from: P,
        to: P,
    },
}

impl Item {
    fn aperture(&self) -> Result<String, ExportError> {
        match self {
            Self::RoundedFlash {
                width,
                height,
                radius,
                ..
            } if (2.0 * radius - width.min(*height)).abs() < 0.01 => {
                Ok(format!("O,{}X{}", size_mm(*width)?, size_mm(*height)?))
            }
            Self::RoundedFlash {
                width,
                height,
                radius,
                ..
            } => Ok(format!(
                "RoundedPad,{}X{}X{}",
                size_mm(*width)?,
                size_mm(*height)?,
                size_mm(*radius)?
            )),
            Self::Flash {
                shape: "R",
                width,
                height,
                ..
            } => Ok(format!("R,{}X{}", size_mm(*width)?, size_mm(*height)?)),
            Self::Flash { width, .. } | Self::Draw { width, .. } => {
                Ok(format!("C,{}", size_mm(*width)?))
            }
        }
    }
}

fn items_for_layer(state: &ProjectState, layer: &str) -> Vec<Item> {
    let shapes = copper(state);
    let bit = if layer.starts_with("top") { 1 } else { 2 };
    let shapes = if layer.ends_with("mask") {
        let rules = crate::checks::constraints(state);
        let expansion = if bit == 1 {
            rules.top_mask_expansion
        } else {
            rules.bottom_mask_expansion
        };
        crate::solder_mask::openings(state, &shapes, bit, expansion.unwrap_or_default())
    } else {
        shapes
    };
    shapes
        .into_iter()
        .filter(|s| s.layers & bit != 0)
        .map(|shape| match shape.shape {
            Shape::Circle(at, radius) => Item::Flash {
                shape: "C",
                width: 2.0 * radius,
                height: 2.0 * radius,
                at,
            },
            Shape::RoundedRect(min, max, radius) => Item::RoundedFlash {
                width: max.x - min.x,
                height: max.y - min.y,
                radius,
                at: P {
                    x: (min.x + max.x) / 2.0,
                    y: (min.y + max.y) / 2.0,
                },
            },
            Shape::Rect(min, max) => Item::Flash {
                shape: "R",
                width: max.x - min.x,
                height: max.y - min.y,
                at: P {
                    x: (min.x + max.x) / 2.0,
                    y: (min.y + max.y) / 2.0,
                },
            },
            Shape::Capsule(from, to, radius) => Item::Draw {
                width: 2.0 * radius,
                from,
                to,
            },
        })
        .collect()
}

fn outline_items(state: &ProjectState) -> Vec<Item> {
    let outline: Vec<P> = state
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(P::from)
        .collect();
    if outline.len() < 2 {
        return Vec::new();
    }
    (0..outline.len())
        .map(|i| Item::Draw {
            width: 39_370.0,
            from: outline[i],
            to: outline[(i + 1) % outline.len()],
        })
        .collect()
}

fn glyph(character: char) -> [u8; 7] {
    match character.to_ascii_uppercase() {
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 14],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 18, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 31],
        _ => [14, 17, 1, 2, 4, 0, 4],
    }
}

fn silkscreen_items(state: &ProjectState) -> Vec<Item> {
    let unit = 50_000_000.0 / 127.0;
    let pixel = unit * 0.28;
    let width = unit * 0.12;
    let mut items = Vec::new();
    for component in &state.pcb.components {
        if component.bottom {
            continue;
        }
        if let Some(fp) = state
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == component.footprint_id)
        {
            for line in &fp.legend {
                for edge in line.vertices.windows(2) {
                    let world = |p| {
                        let q = crate::geometry::rotate(p, component.rotation, component.bottom);
                        P {
                            x: (component.position.x + q.x) as f64,
                            y: (component.position.y + q.y) as f64,
                        }
                    };
                    items.push(Item::Draw {
                        width: line.width as f64,
                        from: world(edge[0]),
                        to: world(edge[1]),
                    });
                }
            }
        }
        for (index, character) in component.designator.chars().enumerate() {
            for (row, bits) in glyph(character).into_iter().enumerate() {
                for column in 0..5 {
                    if bits & (1 << (4 - column)) == 0 {
                        continue;
                    }
                    let x = component.position.x as f64
                        + unit * 2.0
                        + (index * 6 + column) as f64 * pixel;
                    let y = component.position.y as f64 + unit * 2.0 + row as f64 * pixel;
                    items.push(Item::Draw {
                        width,
                        from: P { x, y },
                        to: P {
                            x: x + pixel * 0.75,
                            y,
                        },
                    });
                }
            }
        }
    }
    items
}

fn gerber(items: &[Item], title: &str) -> Result<Vec<u8>, ExportError> {
    let mut keys = BTreeSet::new();
    for item in items {
        keys.insert(item.aperture()?);
    }
    let aperture_ids: BTreeMap<_, _> = keys
        .into_iter()
        .enumerate()
        .map(|(i, key)| (key, i + 10))
        .collect();
    let mut output = format!("G04 {title}*\n%FSLAX43Y43*%\n%MOMM*%\n%LPD*%\n");
    if items
        .iter()
        .any(|item| matches!(item, Item::RoundedFlash {width,height,radius,..} if (2.0*radius-width.min(*height)).abs()>=0.01))
    {
        // $1/$2 are the full extents, $3 the corner radius. Gerber macro dimensions are mm.
        output.push_str(concat!(
            "%AMRoundedPad*\n",
            "$4=$1/2-$3*\n$5=$2/2-$3*\n",
            "21,1,$1,$5x2,0,0,0*\n21,1,$4x2,$2,0,0,0*\n",
            "1,1,$3x2,$4,$5*\n1,1,$3x2,0-$4,$5*\n",
            "1,1,$3x2,$4,0-$5*\n1,1,$3x2,0-$4,0-$5*%\n"
        ));
    }
    for (key, id) in &aperture_ids {
        output.push_str(&format!("%ADD{id}{key}*%\n"));
    }
    output.push_str("G01*\n");
    for item in items {
        let id = aperture_ids[&item.aperture()?];
        output.push_str(&format!("D{id}*\n"));
        match item {
            Item::Flash { at, .. } | Item::RoundedFlash { at, .. } => {
                output.push_str(&format!("{}D03*\n", coord(*at)?))
            }
            Item::Draw { from, to, .. } => {
                output.push_str(&format!("{}D02*\n{}D01*\n", coord(*from)?, coord(*to)?))
            }
        }
    }
    output.push_str("M02*\n");
    Ok(output.into_bytes())
}

fn drill(bores: impl Iterator<Item = (P, f64)>) -> Result<Option<Vec<u8>>, ExportError> {
    let mut holes = BTreeMap::<i64, Vec<P>>::new();
    for (center, diameter) in bores {
        let microns = to_um(diameter)?;
        if microns <= 0 {
            return Err(ExportError::DrillDiameter);
        }
        holes.entry(microns).or_default().push(center);
    }
    if holes.is_empty() {
        return Ok(None);
    }
    let mut output = String::from("M48\nMETRIC,TZ\n;FILE_FORMAT=4:3\nFMAT,2\nG90\n");
    for (index, diameter) in holes.keys().enumerate() {
        output.push_str(&format!(
            "T{:02}C{:.3}\n",
            index + 1,
            *diameter as f64 / 1_000.0
        ));
    }
    output.push_str("%\n");
    for (index, points) in holes.values().enumerate() {
        output.push_str(&format!("T{:02}\n", index + 1));
        for point in points {
            output.push_str(&format!("{}\n", coord(*point)?));
        }
    }
    output.push_str("M30\n");
    Ok(Some(output.into_bytes()))
}

pub fn generate(
    state: &ProjectState,
    revision: ProjectRevision,
    destination: &Path,
) -> Result<OutputManifest, ExportError> {
    if destination.exists() && fs::read_dir(destination)?.next().is_some() {
        return Err(ExportError::DestinationExists);
    }
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(".eda-output-{}", Id::new_v4()));
    fs::create_dir(&temp)?;
    let operation = (|| {
        let mut files = Vec::new();
        let mut add = |name: &str, bytes: &[u8]| -> Result<(), ExportError> {
            let path = temp.join(name);
            let mut file = fs::File::create(&path)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            files.push(GeneratedFile {
                path: name.into(),
                size: bytes.len(),
                sha256: hash(bytes),
            });
            Ok(())
        };
        for layer in &state.output_job.gerber_layers {
            let items = if layer == "board_outline" {
                outline_items(state)
            } else if layer == "top_silkscreen" {
                silkscreen_items(state)
            } else {
                items_for_layer(state, layer)
            };
            add(&format!("{layer}.gbr"), &gerber(&items, layer)?)?;
        }
        if state
            .output_job
            .assembly_enabled(eda_model::project::AssemblyOutput::PickPlace)
        {
            add(
                "pick-place.csv",
                crate::assembly::pick_place(state).as_bytes(),
            )?;
        }
        if state
            .output_job
            .assembly_enabled(eda_model::project::AssemblyOutput::BillOfMaterials)
        {
            add(
                "bill-of-materials.csv",
                crate::assembly::bom_csv(state).as_bytes(),
            )?;
        }
        if state.output_job.drill_enabled {
            let plated = copper(state)
                .into_iter()
                .filter_map(|shape| shape.drill)
                .map(|(center, radius)| (center, radius * 2.0));
            if let Some(bytes) = drill(plated)? {
                add("plated.drl", &bytes)?;
            }
            let mechanical = state
                .pcb
                .board
                .mounting_holes
                .iter()
                .map(|hole| (P::from(hole.position), hole.diameter as f64));
            if let Some(bytes) = drill(mechanical)? {
                add("nonplated.drl", &bytes)?;
            }
        }
        let findings = if state.output_job.drc_enabled {
            drc(state)
        } else {
            Vec::new()
        };
        let document_revisions = BTreeMap::from([
            (state.schematic.id.to_string(), state.schematic.revision),
            (state.pcb.id.to_string(), state.pcb.revision),
            (state.symbols.id.to_string(), state.symbols.revision),
            (state.footprints.id.to_string(), state.footprints.revision),
            (state.output_job.id.to_string(), state.output_job.revision),
        ]);
        if state.output_job.drc_enabled {
            let report = serde_json::json!({ "project_revision": revision, "document_revisions": document_revisions, "findings": findings });
            add("drc.json", &serde_json::to_vec_pretty(&report)?)?;
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        let validation_status = if !state.output_job.drc_enabled {
            "not_checked"
        } else if findings.is_empty() {
            "passed"
        } else {
            "validation_failed"
        };
        let manifest = OutputManifest {
            project_id: state.manifest.id,
            project_revision: revision,
            document_revisions,
            job_id: state.output_job.id,
            job_settings_sha256: hash(&serde_json::to_vec(&state.output_job)?),
            validation_status: validation_status.into(),
            files,
        };
        add_manifest(&temp, &manifest)?;
        Ok(manifest)
    })();
    match operation {
        Ok(manifest) => {
            if destination.exists() {
                fs::remove_dir(destination)?;
            }
            fs::rename(&temp, destination)?;
            Ok(manifest)
        }
        Err(error) => {
            let _ = fs::remove_dir_all(&temp);
            Err(error)
        }
    }
}

fn add_manifest(directory: &Path, manifest: &OutputManifest) -> Result<(), ExportError> {
    let bytes = serde_json::to_vec_pretty(manifest)?;
    let mut file = fs::File::create(directory.join("output_manifest.json"))?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    Ok(())
}
