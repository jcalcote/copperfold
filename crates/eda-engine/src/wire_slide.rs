use crate::commands::{EngineError, simplify_collinear_wire};
use crate::connectivity::{CompiledNet, compile_islands, on_segment, valid_wire};
use eda_model::{Id, Point, ProjectState, Wire};

struct Segment {
    a: Point,
    b: Point,
    target: Point,
}

impl Segment {
    fn project(&self, point: Point) -> Point {
        if self.a.x == self.b.x {
            Point::new(self.target.x, point.y)
        } else if self.a.y != self.b.y {
            Point::new(
                point.x,
                self.target
                    .y
                    .saturating_add(point.y.saturating_sub(self.a.y)),
            )
        } else {
            Point::new(point.x, self.target.y)
        }
    }

    fn carries(&self, point: Point, new_rail: &[Point]) -> bool {
        on_segment(point, self.a, self.b)
            && ((point != self.a && point != self.b) || !touches(new_rail, point))
    }

    // Keep the far end of each perpendicular arm fixed. A tip cannot slide
    // through its first bend or the pin terminating a two-point branch.
    fn stretch_branch(&self, wire: &mut Wire, rail: &[Point]) -> Result<bool, EngineError> {
        let n = wire.vertices.len();
        if n < 2 {
            return Ok(false);
        }
        let mut changed = false;
        for (tip, next) in [(0, 1), (n - 1, n - 2)] {
            let from = wire.vertices[tip];
            let adjacent = wire.vertices[next];
            if !self.carries(from, rail) {
                continue;
            }
            let to = self.project(from);
            let perpendicular = if self.a.x == self.b.x {
                adjacent.y == from.y
            } else {
                adjacent.x == from.x
            };
            if !perpendicular || on_segment(adjacent, from, to) {
                return Err(EngineError::ConnectivityChanged);
            }
            wire.vertices[tip] = to;
            changed = true;
        }
        Ok(changed)
    }
}

fn touches(path: &[Point], at: Point) -> bool {
    path.windows(2).any(|p| on_segment(at, p[0], p[1]))
}

fn physical_islands(state: &ProjectState) -> Vec<CompiledNet> {
    let mut result = compile_islands(state, false);
    // The compiler orders isolated pin-less runs independently of their IDs.
    result.sort_by_key(|net| {
        (
            net.drawing_ids.first().copied(),
            net.pins.first().map(|p| (p.component_id, p.symbol_pin_id)),
        )
    });
    result
}

fn pin_conflict(
    state: &ProjectState,
    before: &[CompiledNet],
    rail_id: Id,
    wires: &[usize],
) -> EngineError {
    for net in before {
        if net.drawing_ids.contains(&rail_id) {
            continue;
        }
        for pin in &net.pins {
            let Some(part) = state
                .schematic
                .components
                .iter()
                .find(|c| c.id == pin.component_id)
            else {
                continue;
            };
            if wires.iter().any(|&i| {
                let w = &state.schematic.wires[i];
                w.sheet_id == part.sheet_id && touches(&w.vertices, pin.position)
            }) {
                return EngineError::SchematicPinConflict {
                    pin: format!("{}-{}", part.designator, pin.number),
                    position: pin.position,
                };
            }
        }
    }
    EngineError::ConnectivityChanged
}

pub(crate) fn apply(
    state: &mut ProjectState,
    wire_id: Id,
    index: usize,
    target: Point,
) -> Result<Vec<Id>, EngineError> {
    let rail_index = state
        .schematic
        .wires
        .iter()
        .position(|w| w.id == wire_id)
        .ok_or(EngineError::UnknownId)?;
    let rail = &state.schematic.wires[rail_index];
    let pair = rail
        .vertices
        .windows(2)
        .nth(index)
        .ok_or(EngineError::InvalidGeometry)?;
    let (a, b) = (pair[0], pair[1]);
    if !valid_wire(pair) {
        return Err(EngineError::InvalidGeometry);
    }
    let segment = Segment { a, b, target };
    if segment.project(a) == a {
        return Ok(Vec::new());
    }
    let sheet = rail.sheet_id;
    let mut path = rail.vertices.clone();
    path.splice(
        index..index + 2,
        [a, segment.project(a), segment.project(b), b],
    );
    // Collapse only the new elbows against their immediate neighbours.
    // Other inline handles must survive when optimization is disabled.
    let start = index.saturating_sub(1);
    let end = (index + 5).min(path.len());
    let local = simplify_collinear_wire(&path[start..end]);
    path.splice(start..end, local);
    path.dedup();
    if !valid_wire(&path) {
        return Err(EngineError::InvalidGeometry);
    }
    let mut candidate = state.schematic.clone();
    let mut ids = vec![wire_id];
    let mut changed_wires = vec![rail_index];
    let mut blocked_branch = false;
    for (i, wire) in candidate.wires.iter_mut().enumerate() {
        if i == rail_index || wire.sheet_id != sheet {
            continue;
        }
        match segment.stretch_branch(wire, &path) {
            Ok(true) => {
                ids.push(wire.id);
                changed_wires.push(i);
            }
            Ok(false) => {}
            Err(_) => {
                // Still inspect the proposed rail for a conflicting pin so
                // a large mouse movement gives the same feedback as a small one.
                blocked_branch = true;
                break;
            }
        }
    }
    // A free label at an interior elbow follows either adjoining leg,
    // including extension where the previous elbow is still on the path.
    for label in &mut candidate.labels {
        let p = label.position;
        if label.sheet_id == sheet
            && label.power.is_none()
            && !crate::bus::indexed(&label.name)
            && ((p == a && index > 0) || (p == b && index + 2 < rail.vertices.len()))
            && touches(&path, p)
            && !candidate
                .junctions
                .iter()
                .any(|j| j.sheet_id == sheet && j.position == p)
            && !state
                .schematic
                .wires
                .iter()
                .any(|w| w.sheet_id == sheet && w.id != wire_id && touches(&w.vertices, p))
        {
            label.position = segment.project(p);
            ids.push(label.id);
        }
    }
    for (id, sheet_id, position) in candidate
        .labels
        .iter_mut()
        .map(|l| (l.id, l.sheet_id, &mut l.position))
        .chain(
            candidate
                .junctions
                .iter_mut()
                .map(|j| (j.id, j.sheet_id, &mut j.position)),
        )
    {
        if sheet_id == sheet && segment.carries(*position, &path) {
            *position = segment.project(*position);
            ids.push(id);
        }
    }
    candidate.wires[rail_index].vertices = path;
    let original_islands = physical_islands(state);
    // Passive ERC flags are deliberately absent from the compiled nets.
    // Even a crossing within one island can make a flag ambiguous.
    let flags = state
        .schematic
        .labels
        .iter()
        .any(|l| l.is_power_flag())
        .then(|| crate::schematic_selection::islands(state, &Default::default()));
    // Physical islands omit indirect bus joins. Guard both lost and
    // acquired taps, including invalid entries becoming valid by accident.
    let bus = crate::bus::analyze(state);
    let original = std::mem::replace(&mut state.schematic, candidate);
    if blocked_branch
        || physical_islands(state) != original_islands
        || flags.is_some_and(|before| {
            before != crate::schematic_selection::islands(state, &Default::default())
        })
    {
        let error = pin_conflict(state, &original_islands, wire_id, &changed_wires);
        state.schematic = original;
        return Err(error);
    }
    let after = crate::bus::analyze(state);
    if bus.taps != after.taps || bus.errors != after.errors {
        state.schematic = original;
        return Err(EngineError::WireEdit(
            "Slide would change a bus attachment.",
        ));
    }
    Ok(ids)
}
