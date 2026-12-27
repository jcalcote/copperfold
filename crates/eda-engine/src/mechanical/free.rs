use super::*;
use eda_model::Point;
use eda_model::mechanical::FreeBody;

pub fn free_body(path: &Path, position: Point) -> Result<FreeBody> {
    let model = read(path)?;
    let body = FreeBody {
        id: Id::new_v4(),
        name: path
            .file_stem()
            .context("Missing filename")?
            .to_string_lossy()
            .into_owned(),
        filename: model.name,
        contents: model.contents,
        linked: false,
        position,
        bottom: false,
        rotation_mdeg: [0; 3],
        mirror: [false; 2],
        standoff_um: 0,
        opacity: 100,
        hidden: false,
        locked: false,
    };
    free_model(&body)?;
    Ok(body)
}
pub fn free_model(b: &FreeBody) -> Result<Arc<Model>> {
    use sha2::{Digest, Sha256};
    let raw = step_bytes(&b.contents)?;
    ensure!(raw.len() <= STEP_BYTES, "STEP exceeds 32 MiB");
    let model = decode_asset(&raw, (Sha256::digest(&raw).into(), false))?;
    ensure!(
        !model.preview_only() && !model.solids.is_empty() && model.approximate_faces == 0,
        "Choose a closed STEP solid"
    );
    Ok(model)
}
pub fn free_transform(b: &FreeBody, m: &Model, thick: f64) -> impl Fn(V) -> V + use<> {
    let p = Placement {
        rotation: b.rotation_mdeg.map(|x| f64::from(x) / 1000.),
        ..Default::default()
    };
    let min_z = m
        .solids
        .iter()
        .flatten()
        .flatten()
        .map(|v| p.apply(*v)[2])
        .fold(f64::INFINITY, f64::min);
    let [mx, my] = b.mirror;
    let bottom = b.bottom;
    let pos = b.position;
    let dz = f64::from(b.standoff_um) / 1000. - min_z;
    move |v| {
        let [x, y, z] = p.apply(v);
        [
            length(pos.x) + if my ^ bottom { -x } else { x },
            length(pos.y) + if mx { -y } else { y },
            if bottom { -thick - (z + dz) } else { z + dz },
        ]
    }
}

pub(crate) fn edit(state: &mut ProjectState, id: Id, value: Option<FreeBody>) -> Result<Id> {
    let a = &mut state.pcb.board.assembly;
    let changed = if id.is_nil() {
        let mut b = value.context("Choose a 3D body")?;
        b.id = Id::new_v4();
        let id = b.id;
        a.bodies.push(b);
        id
    } else {
        let i = a
            .bodies
            .iter()
            .position(|b| b.id == id)
            .context("3D body removed")?;
        let old = &a.bodies[i];
        if let Some(b) = value {
            ensure!(b.id == id, "3D body identity changed");
            ensure!(
                !old.locked
                    || (old.position == b.position
                        && old.rotation_mdeg == b.rotation_mdeg
                        && old.standoff_um == b.standoff_um
                        && old.bottom == b.bottom
                        && old.mirror == b.mirror),
                "Unlock before moving"
            );
            a.bodies[i] = b;
        } else {
            ensure!(!old.locked, "Unlock before deleting");
            a.bodies.remove(i);
        }
        id
    };
    a.validate().map_err(anyhow::Error::msg)?;
    collection_bytes(state, [])?;
    check_placements(state)?;
    Ok(changed)
}

pub(super) fn add(
    b: &FreeBody,
    thick: f64,
    total: &mut usize,
    surfaces: &mut Vec<Surface>,
) -> Result<Part> {
    use sha2::{Digest, Sha256};
    let model = free_model(b)?;
    let at = free_transform(b, &model, thick);
    let bb = check_geometry(&model, &b.name, &at)?;
    let body = Body {
        number: 1,
        asset: 0,
        name: b.filename.clone(),
        placement: Placement {
            rotation: b.rotation_mdeg.map(|a| f64::from(a) / 1000.),
            offset: at([0.; 3]),
            ..Default::default()
        },
        hidden: b.hidden,
        opacity: f64::from(b.opacity) / 100.,
        missing: false,
        error: None,
        sha256: Some(format!("{:x}", Sha256::digest(step_bytes(&b.contents)?))),
        note: None,
        preview_only: false,
        surface_faces: 0,
        bounds: Some(bb),
        disposition: if b.hidden { "hidden" } else { "solid" },
        source_status: if b.linked {
            "linked snapshot"
        } else {
            "embedded"
        },
        open_shell: false,
        model: Some(model.clone()),
    };
    charge(total, std::slice::from_ref(&body), 1)?;
    if !b.hidden {
        for solid in &model.solids {
            surfaces.push(Surface {
                layer: Layer::Body,
                owner: Some(b.id),
                occurrence: 0,
                color: None,
                opacity: body.opacity,
                triangles: solid.iter().map(|t| t.map(&at)).collect(),
            });
        }
    }
    Ok(Part {
        mount: Some(Mount {
            bottom: b.bottom,
            mirror: b.mirror,
            standoff_mm: f64::from(b.standoff_um) / 1000.,
            locked: b.locked,
            origin_mm: [length(b.position.x), length(b.position.y)],
        }),
        free: true,
        id: b.id,
        footprint: b.id,
        name: b.name.clone(),
        package: format!("Free · {}", &b.id.to_string()[..8]),
        model: format!("{} · {}", b.filename, body.source_status),
        bodies: vec![body],
        attachments: 1,
        fitted: true,
        bounds: (!b.hidden).then_some(bb),
        occurrences: if b.hidden { vec![] } else { vec![bb] },
        preview_only: false,
        surface_faces: 0,
    })
}
