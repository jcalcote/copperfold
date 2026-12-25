//! Native physical configuration. Only the reviewed subset crosses IPC.
use crate::board_shape::{valid_cuts, valid_outline};
use anyhow::{Result, ensure};
use eda_model::{Board, Id, Pcb, Point, pcb::Zone};

pub fn configuration(source: &Board) -> Result<Board> {
    ensure!(
        source.stack.iter().all(|l| l.plane.is_none()),
        "Remove net assignments from planes in a copy first, or use a project template"
    );
    let mut b = Board {
        id: source.id,
        outline: source.outline.clone(),
        stack: source.stack.clone(),
        stack_details: eda_model::stack::StackDetails {
            source: None,
            ..source.stack_details.clone()
        },
        copper_layers: source.copper_layers,
        via_tenting: source.via_tenting,
        via_process: source.via_process,
        mounting_holes: source.mounting_holes.clone(),
        primitives: source
            .primitives
            .iter()
            .filter(|o| o.keepout() || o.cut())
            .cloned()
            .collect(),
        ..Default::default()
    };
    for z in &source.pours.polygons {
        if !matches!(z.zone, Zone::Pour(_)) {
            ensure!(
                z.relief.is_empty(),
                "Remove pad-specific reliefs from restriction '{}' first",
                z.name
            );
            ensure!(
                valid_outline(&z.outline) && z.voids.iter().all(|r| valid_outline(r)),
                "Repair restriction '{}' geometry first",
                z.name
            );
            b.pours.polygons.push(z.clone());
        }
    }
    let bounded =
        |p: &Point| p.x.unsigned_abs() <= 40_000_000_000 && p.y.unsigned_abs() <= 40_000_000_000;
    ensure!(
        b.outline.iter().all(bounded) && valid_outline(&b.outline),
        "Repair the PCB outline first"
    );
    ensure!(
        b.mounting_holes
            .iter()
            .all(|h| bounded(&h.position) && (1..=400_000_000).contains(&h.diameter)),
        "Invalid mounting hole size or location"
    );
    let mut ids = std::collections::HashSet::new();
    ensure!(
        std::iter::once(b.id)
            .chain(b.mounting_holes.iter().map(|h| h.id))
            .chain(b.primitives.iter().map(|p| p.id))
            .chain(b.pours.polygons.iter().map(|z| z.id))
            .all(|id| !id.is_nil() && ids.insert(id)),
        "Repair missing or duplicate board object identities first"
    );
    let pcb = Pcb {
        board: b,
        ..Default::default()
    };
    ensure!(
        pcb.valid_stack()
            && pcb.valid_primitives()
            && pcb.board.pours.valid(&[])
            && valid_cuts(&pcb.board),
        "Repair the stack, cutouts or keepouts and remove dependencies on electrical objects first"
    );
    Ok(pcb.board)
}

pub(crate) fn instantiate(source: &Board, id: Id) -> Result<Board> {
    let mut b = configuration(source)?;
    ensure!(
        &b == source,
        "Only reviewed PCB configuration can be installed"
    );
    b.id = id;
    for h in &mut b.mounting_holes {
        h.id = Id::new_v4();
    }
    for o in &mut b.primitives {
        o.id = Id::new_v4();
    }
    for z in &mut b.pours.polygons {
        z.id = Id::new_v4();
    }
    Ok(b)
}
