//! Instance lettering lives in PCB coordinates like other editable primitives.
//! Carry a child in the owner's local frame exactly once per transaction.
use crate::geometry::rotate;
use eda_model::{
    BoardComponent, Id, Pcb, Point,
    primitive::{Face, Primitive},
};
use std::collections::HashMap;

pub(crate) fn reflect(p: &mut Primitive) {
    p.rotation = (360 - p.rotation) % 360;
    if let Some(c) = p.caption.as_mut() {
        c.rotation_residual = -c.rotation_residual;
    }
    p.mirror_x ^= true;
    p.face = match p.face {
        Face::Top => Face::Bottom,
        Face::Bottom => Face::Top,
        Face::TopOverlay => Face::BottomOverlay,
        Face::BottomOverlay => Face::TopOverlay,
        face => face,
    }
}
fn mount(p: &mut Primitive, c: &BoardComponent) {
    let q = rotate(p.points[0], c.rotation, c.bottom);
    p.points[0] = Point::new(c.position.x + q.x, c.position.y + q.y);
    if c.bottom {
        reflect(p)
    }
    p.set_text_angle(p.text_angle() + c.rotation.degrees());
}
pub(crate) fn instance(mut p: Primitive, c: &BoardComponent) -> Primitive {
    p.id = Id::new_v4();
    p.caption.as_mut().unwrap().owner = Some(c.id);
    mount(&mut p, c);
    p
}

/// Apply the same owner transform to a disposable movement preview.
pub fn preview(before: &Pcb, after: &mut Pcb) {
    reconcile(before, after, &mut Vec::new());
}
pub(crate) fn reconcile(before: &Pcb, after: &mut Pcb, objects: &mut Vec<Id>) {
    if !after
        .board
        .primitives
        .iter()
        .any(|p| p.caption.is_some() || p.caption_owner().is_some() || p.copper_dimension())
    {
        return;
    }
    let old: HashMap<_, _> = before
        .board
        .primitives
        .iter()
        .filter(|p| p.caption.is_some() || p.caption_owner().is_some() || p.copper_dimension())
        .map(|p| (p.id, p))
        .collect();
    if before.components != after.components {
        let prior: HashMap<_, _> = before.components.iter().map(|c| (c.id, c)).collect();
        let current: HashMap<_, _> = after.components.iter().map(|c| (c.id, c)).collect();
        for p in &mut after.board.primitives {
            let Some(id) = p.caption_owner() else {
                continue;
            };
            let (Some(&a), Some(&b), Some(&source)) =
                (prior.get(&id), current.get(&id), old.get(&p.id))
            else {
                continue;
            };
            if (a.position, a.rotation, a.bottom) == (b.position, b.rotation, b.bottom) {
                continue;
            }
            if p.mark.is_some() {
                carry_dimension(source, p, a, b, &after.board.drawings);
                objects.push(p.id);
                continue;
            }
            // A group/whole-board translation may already include the child.
            let q = source.points[0];
            let local = rotate(
                Point::new(q.x - a.position.x, q.y - a.position.y),
                -a.rotation,
                false,
            );
            p.points[0] = Point::new(if a.bottom { -local.x } else { local.x }, local.y);
            p.set_text_angle(source.text_angle() - a.rotation.degrees());
            p.mirror_x = source.mirror_x;
            p.face = source.face;
            if a.bottom {
                reflect(p)
            }
            mount(p, b);
        }
    }
    after.refresh_captions();
    for i in 0..after.board.primitives.len() {
        let p = &after.board.primitives[i];
        if let Some(r) = p.mark.as_ref().and_then(|m| m.review.as_ref())
            && (!p.copper_dimension() || r.digest != digest(after, p, r.disposition))
        {
            after.board.primitives[i].mark.as_mut().unwrap().review = None;
            continue;
        }
        if let Some(r) = p.caption.as_ref().and_then(|c| c.review.as_ref())
            && (!p.migrated_metal() || r.digest != digest(after, p, r.disposition))
        {
            after.board.primitives[i].caption.as_mut().unwrap().review = None;
        }
    }
    for p in &after.board.primitives {
        if p.caption.is_some()
            && old.get(&p.id).is_some_and(|&q| q != p)
            && !objects.contains(&p.id)
        {
            objects.push(p.id);
        }
    }
}

use crate::geometry::{self, Copper, P, Shape};
use eda_model::captions::{Disposition, Review};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proposal {
    Metal,
    Exterior,
    Crossing,
    Cutout,
    Excluded,
    Unresolved,
}
impl Proposal {
    pub fn decision(self) -> Option<Disposition> {
        match self {
            Self::Metal => Some(Disposition::Metal),
            Self::Exterior => Some(Disposition::ExteriorNote),
            Self::Excluded => Some(Disposition::Exclude),
            _ => None,
        }
    }
    pub fn message(self) -> &'static str {
        match self {
            Self::Metal => "Inside board · unassigned copper",
            Self::Exterior => "Outside board · proposed fabrication note without metal",
            Self::Excluded => "Hidden, blank or reassigned · exclude source copper",
            Self::Crossing => "Touches or crosses an edge · move or reassign to a nonmetal layer",
            Self::Cutout => "Inside cutout · move or reassign to a nonmetal layer",
            Self::Unresolved => "No verified strokes · repair text or hide it",
        }
    }
}

fn strokes(p: &Primitive) -> impl Iterator<Item = Shape> {
    crate::legend::marks(p)
        .into_iter()
        .map(|l| Shape::Capsule(l.from, l.to, l.width / 2.))
}

/// Classify each swept circular pen independently. Spaces and the anchor
/// have no physical area. Mixed classifications need manual resolution.
pub fn proposal(pcb: &Pcb, p: &Primitive) -> Proposal {
    if !(p.copper_text() || p.copper_dimension() && p.layers() != 0) || p.hidden_text() {
        return Proposal::Excluded;
    }
    if !p.copper_dimension() && p.lettering().trim().is_empty() {
        return Proposal::Excluded;
    }
    if !p.copper_dimension() && p.caption.as_ref().is_none_or(|c| c.display.is_err()) {
        return Proposal::Unresolved;
    }
    let outer: Vec<P> = pcb.board.outline.iter().copied().map(Into::into).collect();
    if outer.len() < 3 {
        return Proposal::Crossing;
    }
    let cuts: Vec<Vec<P>> = pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.cut())
        .map(|o| o.path().into_iter().map(Into::into).collect())
        .collect();
    let mut result = None;
    for shape in strokes(p) {
        let (inside, d) = geometry::board_distance(shape, &outer);
        if d <= 0. {
            return Proposal::Crossing;
        }
        let mut current = if inside {
            Proposal::Metal
        } else {
            Proposal::Exterior
        };
        for ring in &cuts {
            let (inside, d) = geometry::board_distance(shape, ring);
            if d <= 0. {
                return Proposal::Crossing;
            }
            if inside {
                current = Proposal::Cutout
            }
        }
        if result.is_some_and(|r| r != current) {
            return Proposal::Crossing;
        }
        result = Some(current);
    }
    if p.copper_dimension() && result == Some(Proposal::Exterior) {
        return Proposal::Crossing;
    }
    result.unwrap_or(Proposal::Unresolved)
}

/// Bind review to the displayed substitution and material boundaries. A
/// version change to the stroke font or layout must invalidate old decisions.
fn digest(pcb: &Pcb, p: &Primitive, choice: Disposition) -> String {
    use sha2::{Digest, Sha256};
    let mut clean = p.clone();
    clean.locked = false;
    if let Some(m) = &mut clean.mark {
        m.review = None
    }
    if let Some(c) = &mut clean.caption {
        c.review = None
    }
    let owner = p
        .caption_owner()
        .and_then(|id| pcb.components.iter().find(|c| c.id == id))
        .map(|c| {
            (
                &c.designator,
                c.position,
                c.rotation,
                c.bottom,
                c.footprint_id,
            )
        });
    let cuts = pcb
        .board
        .primitives
        .iter()
        .filter(|o| o.cut())
        .map(|o| (&o.points, &o.corner_radii, o.width))
        .collect::<Vec<_>>();
    let layers = pcb.board.layers();
    let data = serde_json::to_vec(&(
        "Stroke-1",
        choice,
        clean,
        owner,
        &pcb.board.outline,
        cuts,
        layers,
    ))
    .expect("caption data serializes");
    format!("{:x}", Sha256::digest(data))
}
pub fn pending(pcb: &Pcb, p: &Primitive) -> bool {
    p.migrated_metal()
        && p.caption
            .as_ref()
            .and_then(|c| c.review.as_ref())
            .or_else(|| p.mark.as_ref()?.review.as_ref())
            .is_none_or(|r| {
                proposal(pcb, p).decision() != Some(r.disposition)
                    || r.digest != digest(pcb, p, r.disposition)
            })
}
pub(crate) fn review(pcb: &mut Pcb, id: Id, choice: Disposition) -> Result<(), crate::EngineError> {
    let i = pcb
        .board
        .primitives
        .iter()
        .position(|p| p.id == id)
        .ok_or(crate::EngineError::UnknownId)?;
    let p = &pcb.board.primitives[i];
    if !pending(pcb, p) || proposal(pcb, p).decision() != Some(choice) {
        return Err(crate::EngineError::Signal(
            "Review the current copper text and choose its displayed disposition".into(),
        ));
    }
    let digest = digest(pcb, p, choice);
    let review = Some(Review {
        disposition: choice,
        digest,
    });
    let p = &mut pcb.board.primitives[i];
    if let Some(m) = &mut p.mark {
        m.review = review
    } else if let Some(c) = &mut p.caption {
        c.review = review
    }
    Ok(())
}

pub(crate) fn append_copper(pcb: &Pcb, out: &mut Vec<Copper>) {
    for p in pcb
        .board
        .primitives
        .iter()
        .filter(|p| p.copper_text() && !p.hidden_text())
    {
        // Never make a review placeholder into metal. A wholly exterior
        // proposal stays visible on the canvas. Release still needs consent.
        if matches!(proposal(pcb, p), Proposal::Unresolved | Proposal::Exterior) {
            continue;
        }
        out.extend(strokes(p).map(|shape| Copper {
            object_id: p.id,
            net_id: None,
            layers: p.layers(),
            clearance: 0,
            shape,
            drill: None,
        }));
    }
}

/// An item can affect two films after a change of side. Neither can
/// silently lose the original lettering while review is outstanding.
pub(crate) fn check_film(
    pcb: &Pcb,
    layer: eda_model::Layer,
) -> Result<(), crate::export::ExportError> {
    use crate::export::ExportError::Documentation;
    let ctx = eda_model::captions::Context::new(pcb);
    for p in &pcb.board.primitives {
        if p.copper_dimension() {
            let source = p
                .mark
                .as_ref()
                .and_then(|m| crate::kicad_project::copper_layer(&m.source_layer));
            if (p.face.signal_layer() == Some(layer) || source == Some(layer)) && pending(pcb, p) {
                return Err(Documentation(format!(
                    "Copper dimension review required in PCB Properties · {} · {} · {}",
                    eda_model::captions::layer(p.face, false),
                    p.value().unwrap_or_default(),
                    proposal(pcb, p).message()
                )));
            }
            continue;
        }
        let src = p.caption.as_ref().and_then(|c| c.copper_source.as_ref());
        if !(p.copper_text() && p.face.signal_layer() == Some(layer)
            || src.is_some_and(|s| s.face.signal_layer() == Some(layer)))
        {
            continue;
        }
        let action = proposal(pcb, p);
        if pending(pcb, p) {
            return Err(Documentation(format!(
                "Copper text review required in PCB Properties · {} · {} · {:?}",
                eda_model::captions::layer(p.face, false),
                action.message(),
                p.text
            )));
        }
        if action == Proposal::Excluded {
            continue;
        }
        let resolved = ctx
            .resolve(p)
            .map_err(|e| Documentation(ctx.describe(p, &e)))?;
        if p.caption
            .as_ref()
            .is_none_or(|c| c.display.as_ref().ok() != Some(&resolved))
        {
            return Err(Documentation(ctx.describe(p, "Stale copper text")));
        }
        if action != Proposal::Metal && !(action == Proposal::Exterior && p.migrated_metal()) {
            return Err(Documentation(ctx.describe(p, action.message())));
        }
    }
    Ok(())
}

pub(crate) fn notes(pcb: &Pcb, layers: &[String]) -> String {
    use std::fmt::Write;
    let mut output = String::new();
    for p in pcb.board.primitives.iter().filter(|p| {
        p.copper_text()
            && p.migrated_metal()
            && p.face
                .signal_layer()
                .is_some_and(|l| layers.contains(&l.gerber()))
    }) {
        if proposal(pcb, p) != Proposal::Exterior || pending(pcb, p) {
            continue;
        }
        let pos = p.points[0];
        let mm = |n: i64| n as f64 * 0.00000254;
        writeln!(
            output,
            "Fabrication note · {} · {} · PCB X {:.6} Y {:.6} mm · {}° · no metal\n{}\n",
            p.id,
            eda_model::captions::layer(p.face, false),
            mm(pos.x),
            mm(pos.y),
            p.text_angle(),
            p.lettering()
        )
        .unwrap();
    }
    output
}

pub(crate) fn carry_dimension(
    source: &Primitive,
    p: &mut Primitive,
    a: &BoardComponent,
    b: &BoardComponent,
    layers: &eda_model::drawings::Drawings,
) {
    use eda_model::primitive::Axis;
    let flip = a.bottom != b.bottom;
    let map = |q: Point| {
        let local = rotate(
            Point::new(q.x - a.position.x, q.y - a.position.y),
            -a.rotation,
            false,
        );
        let delta = rotate(local, b.rotation, flip);
        Point::new(b.position.x + delta.x, b.position.y + delta.y)
    };
    p.points = source.points.iter().copied().map(map).collect();
    p.text_position = source.text_position.map(map);
    let relative = (source.ink.angle(source.rotation) - a.rotation).reflected(flip);
    p.ink.set_angle(&mut p.rotation, b.rotation + relative);
    if let Some(m) = p.mark.as_mut() {
        m.cached_anchor = source.mark.as_ref().and_then(|s| s.cached_anchor).map(map);
        let angle = b.rotation + (m.projection.unwrap_or_default() - a.rotation).reflected(flip);
        if source.axis != Axis::Aligned {
            p.axis = source.axis;
            if angle.cardinal() {
                if angle.micro() % 180_000_000 != 0 {
                    p.axis = if p.axis == Axis::Vertical {
                        Axis::Horizontal
                    } else {
                        Axis::Vertical
                    }
                }
                m.projection = None;
            } else {
                m.projection = Some(angle)
            }
        }
    }
    if flip {
        p.mirror_x = !source.mirror_x;
        p.face = match source.face {
            Face::Top => Face::Bottom,
            Face::Bottom => Face::Top,
            Face::TopOverlay => Face::BottomOverlay,
            Face::BottomOverlay => Face::TopOverlay,
            Face::Drawing(id) => layers
                .layers
                .iter()
                .find(|m| m.contains(id))
                .and_then(|m| {
                    m.bottom_id
                        .map(|back| Face::Drawing(if id == back { m.id } else { back }))
                })
                .unwrap_or(source.face),
            f => f,
        };
    }
}
