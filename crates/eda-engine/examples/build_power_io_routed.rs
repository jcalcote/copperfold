//! Builds the checked-in, routed acceptance fixture from the empty ECO fixture.
use eda_engine::checks::{drc, erc};
use eda_engine::commands::{Command, Coordinate, Engine, RouteLeg};
use eda_engine::eco;
use eda_engine::geometry::{Copper, P, Shape, copper, separation};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Layer, Unit};
use serde_json::json;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

fn mm(x: f64) -> f64 {
    x / 393_700.787_401_574_8
}

fn rounded_mm(x: i64) -> f64 {
    (mm(x as f64) * 10_000.0).round() / 10_000.0
}

fn readable(
    project: &Path,
    state: &eda_model::ProjectState,
) -> Result<(), Box<dyn std::error::Error>> {
    let root = project.parent().unwrap();
    let footprints: Vec<_> = state
        .footprints
        .footprints
        .iter()
        .map(|footprint| {
            json!({
                "name":footprint.name,"id":footprint.id,
                "pads":footprint.pads.iter().map(|pad|json!({
                    "id":pad.id,"number":pad.number,"x_mm":rounded_mm(pad.position.x),
                    "y_mm":rounded_mm(pad.position.y),"width_mm":rounded_mm(pad.width),
                    "height_mm":rounded_mm(pad.height),"drill_mm":rounded_mm(pad.drill),
                    "shape":pad.shape,"layer_mask":pad.layer_mask
                })).collect::<Vec<_>>()
            })
        })
        .collect();
    fs::write(
        root.join("footprint_geometry.json"),
        serde_json::to_vec_pretty(&footprints)?,
    )?;
    let by_component: HashMap<_, _> = state
        .pcb
        .components
        .iter()
        .map(|component| (component.id, component.designator.as_str()))
        .collect();
    let by_pad: HashMap<_, _> = state.pcb.pads.iter().map(|pad| (pad.id, pad)).collect();
    let layout = json!({
        "board_mm":[50,30],"project_id":state.manifest.id,
        "components":state.pcb.components.iter().map(|component|json!({
            "id":component.id,"designator":component.designator,"footprint_id":component.footprint_id,
            "x_mm":rounded_mm(component.position.x),"y_mm":rounded_mm(component.position.y),
            "rotation_degrees":component.rotation,"bottom":component.bottom
        })).collect::<Vec<_>>(),
        "nets":state.pcb.nets.iter().map(|net|json!({
            "id":net.id,"name":net.name,
            "pads":net.member_pad_ids.iter().map(|id|{
                let pad=by_pad[id];json!({"id":id,"component":by_component[&pad.component_id],"number":pad.number})
            }).collect::<Vec<_>>()
        })).collect::<Vec<_>>(),
        "tracks":state.pcb.tracks.iter().map(|track|json!({
            "id":track.id,"net_id":track.net_id,"layer":track.layer,"width_mm":rounded_mm(track.width),
            "vertices_mm":track.vertices.iter().map(|p|[rounded_mm(p.x),rounded_mm(p.y)]).collect::<Vec<_>>()
        })).collect::<Vec<_>>(),
        "vias":state.pcb.vias.iter().map(|via|json!({
            "id":via.id,"net_id":via.net_id,"x_mm":rounded_mm(via.position.x),
            "y_mm":rounded_mm(via.position.y),"diameter_mm":rounded_mm(via.diameter),
            "drill_mm":rounded_mm(via.drill)
        })).collect::<Vec<_>>()
    });
    fs::write(
        root.join("board_layout.json"),
        serde_json::to_vec_pretty(&layout)?,
    )?;
    Ok(())
}

fn position(x: f64, y: f64) -> Coordinate {
    Coordinate {
        x: format!("{x:.4}"),
        y: format!("{y:.4}"),
        unit: Unit::Millimeter,
    }
}

const NX: usize = 101;
const NY: usize = 61;
const GRID: usize = NX * NY;
const START: usize = GRID * 2;
const END: usize = START + 1;

#[derive(Clone, Copy)]
struct Terminal {
    id: Id,
    center: P,
    layers: u64,
}

fn grid_point(index: usize) -> P {
    let cell = index % GRID;
    P {
        x: (cell % NX) as f64 * 196_850.393_700_787_4,
        y: (cell / NX) as f64 * 196_850.393_700_787_4,
    }
}

fn layer(index: usize) -> u64 {
    if index < GRID { 1 } else { 2 }
}

fn near_grid(p: P) -> Vec<usize> {
    let x = (mm(p.x) * 2.0).round() as i32;
    let y = (mm(p.y) * 2.0).round() as i32;
    let mut result = Vec::new();
    for dy in -2..=2 {
        for dx in -2..=2 {
            let xx = x + dx;
            let yy = y + dy;
            if (0..NX as i32).contains(&xx) && (0..NY as i32).contains(&yy) {
                result.push(yy as usize * NX + xx as usize);
            }
        }
    }
    result
}

fn clear(shape: Shape, layers: u64, net_id: Id, shapes: &[Copper]) -> bool {
    let radius = match shape {
        Shape::Circle(_, r) | Shape::Capsule(_, _, r) => r,
        Shape::Rect(_, _) | Shape::RoundedRect(..) => 0.0,
    };
    let points: Vec<P> = match shape {
        Shape::Circle(p, _) => vec![p],
        Shape::Capsule(a, b, _) => vec![a, b],
        Shape::Rect(a, b) | Shape::RoundedRect(a, b, _) => vec![a, b],
    };
    if points.iter().any(|p| {
        mm(p.x) < mm(radius) + 0.26
            || mm(p.x) > 49.74 - mm(radius)
            || mm(p.y) < mm(radius) + 0.26
            || mm(p.y) > 29.74 - mm(radius)
    }) {
        return false;
    }
    let clearance = 0.201 * 393_700.787_401_574_8;
    shapes.iter().all(|other| {
        other.net_id == Some(net_id)
            || other.layers & layers == 0
            || separation(shape, other.shape) >= clearance
    })
}

fn edge_clear(a: P, b: P, layer: u64, width_mm: f64, net_id: Id, shapes: &[Copper]) -> bool {
    clear(
        Shape::Capsule(a, b, width_mm * 393_700.787_401_574_8 / 2.0),
        layer,
        net_id,
        shapes,
    )
}

fn track_45_link(
    a: P,
    b: P,
    layer: u64,
    width_mm: f64,
    net_id: Id,
    shapes: &[Copper],
) -> Option<Vec<P>> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    if dx.abs() < 1.0 || dy.abs() < 1.0 || (dx.abs() - dy.abs()).abs() < 1.0 {
        return edge_clear(a, b, layer, width_mm, net_id, shapes).then(|| vec![a, b]);
    }
    let diagonal = dx.abs().min(dy.abs());
    let sx = dx.signum();
    let sy = dy.signum();
    let bends = [
        P {
            x: a.x + sx * diagonal,
            y: a.y + sy * diagonal,
        },
        P {
            x: b.x - sx * diagonal,
            y: b.y - sy * diagonal,
        },
    ];
    for bend in bends {
        if edge_clear(a, bend, layer, width_mm, net_id, shapes)
            && edge_clear(bend, b, layer, width_mm, net_id, shapes)
        {
            return Some(vec![a, bend, b]);
        }
    }
    None
}

fn via_clear(p: P, width_mm: f64, net_id: Id, shapes: &[Copper]) -> bool {
    let radius = width_mm.max(0.30) * 393_700.787_401_574_8;
    clear(Shape::Circle(p, radius), 3, net_id, shapes)
}

fn search(
    source: Terminal,
    target: Terminal,
    width_mm: f64,
    net_id: Id,
    shapes: &[Copper],
) -> Option<Vec<(P, u64)>> {
    let mut distances = vec![i64::MAX; END + 1];
    let mut previous = vec![usize::MAX; END + 1];
    let mut heap = BinaryHeap::new();
    distances[START] = 0;
    heap.push(Reverse((0_i64, START)));
    let source_grid = near_grid(source.center);
    let target_grid = near_grid(target.center);
    while let Some(Reverse((_, current))) = heap.pop() {
        if current == END {
            break;
        }
        let current_cost = distances[current];
        let mut neighbors = Vec::new();
        if current == START {
            for cell in &source_grid {
                for layer_index in 0..2 {
                    let next = cell + layer_index * GRID;
                    if source.layers & layer(next) != 0 {
                        neighbors.push(next);
                    }
                }
            }
            if source.layers & target.layers != 0 {
                neighbors.push(END);
            }
        } else {
            let cell = current % GRID;
            let x = cell % NX;
            let y = cell / NX;
            let level = current / GRID;
            for (dx, dy) in [
                (-1, -1),
                (-1, 0),
                (-1, 1),
                (0, -1),
                (0, 1),
                (1, -1),
                (1, 0),
                (1, 1),
            ] {
                let xx = x as i32 + dx;
                let yy = y as i32 + dy;
                if (0..NX as i32).contains(&xx) && (0..NY as i32).contains(&yy) {
                    neighbors.push(level * GRID + yy as usize * NX + xx as usize);
                }
            }
            let at = grid_point(current);
            if (at.x - source.center.x).hypot(at.y - source.center.y) > 1.0
                && (at.x - target.center.x).hypot(at.y - target.center.y) > 1.0
            {
                neighbors.push((1 - level) * GRID + cell);
            }
            if target.layers & layer(current) != 0 && target_grid.contains(&cell) {
                neighbors.push(END);
            }
        }
        for next in neighbors {
            let (allowed, cost) = if next == END {
                let from = if current == START {
                    source.center
                } else {
                    grid_point(current)
                };
                let common_layer = if current == START {
                    source.layers & target.layers
                } else {
                    layer(current)
                };
                let level = if common_layer & 1 != 0 { 1 } else { 2 };
                (
                    track_45_link(from, target.center, level, width_mm, net_id, shapes).is_some(),
                    ((from.x - target.center.x).abs() + (from.y - target.center.y).abs()) as i64
                        / 393,
                )
            } else if current == START {
                let to = grid_point(next);
                (
                    track_45_link(source.center, to, layer(next), width_mm, net_id, shapes)
                        .is_some(),
                    ((source.center.x - to.x).abs() + (source.center.y - to.y).abs()) as i64 / 393,
                )
            } else if layer(current) != layer(next) {
                (
                    via_clear(grid_point(current), width_mm, net_id, shapes),
                    5000,
                )
            } else {
                let from = grid_point(current);
                let to = grid_point(next);
                (
                    edge_clear(from, to, layer(current), width_mm, net_id, shapes),
                    ((from.x - to.x).abs() + (from.y - to.y).abs()) as i64 / 393,
                )
            };
            if !allowed || current_cost.saturating_add(cost) >= distances[next] {
                continue;
            }
            distances[next] = current_cost + cost;
            previous[next] = current;
            let p = if next == END {
                target.center
            } else {
                grid_point(next)
            };
            let heuristic =
                ((p.x - target.center.x).abs() + (p.y - target.center.y).abs()) as i64 / 393;
            heap.push(Reverse((distances[next] + heuristic, next)));
        }
    }
    if distances[END] == i64::MAX {
        return None;
    }
    let mut ids = vec![END];
    while *ids.last().unwrap() != START {
        ids.push(previous[*ids.last().unwrap()]);
    }
    ids.reverse();
    let mut result = Vec::new();
    let first_layer = if ids[1] == END {
        if source.layers & target.layers & 1 != 0 {
            1
        } else {
            2
        }
    } else {
        layer(ids[1])
    };
    result.push((source.center, first_layer));
    for pair in ids.windows(2) {
        let current = pair[0];
        let next = pair[1];
        let from = if current == START {
            source.center
        } else {
            grid_point(current)
        };
        let to = if next == END {
            target.center
        } else {
            grid_point(next)
        };
        if current != START && next != END && layer(current) != layer(next) {
            result.push((to, layer(next)));
            continue;
        }
        let level = result.last().unwrap().1;
        let link = track_45_link(from, to, level, width_mm, net_id, shapes)?;
        result.extend(link.into_iter().skip(1).map(|p| (p, level)));
    }
    let mut compact: Vec<(P, u64)> = Vec::new();
    for current in result {
        if let Some(&(previous, level)) = compact.last()
            && level == current.1
            && (previous.x - current.0.x).abs() < 1.0
            && (previous.y - current.0.y).abs() < 1.0
        {
            continue;
        }
        if compact.len() >= 2 {
            let (a, al) = compact[compact.len() - 2];
            let (b, bl) = compact[compact.len() - 1];
            if al == bl && bl == current.1 {
                let ab = (b.x - a.x, b.y - a.y);
                let bc = (current.0.x - b.x, current.0.y - b.y);
                let cross = ab.0 * bc.1 - ab.1 * bc.0;
                let scale = ab.0.abs().max(ab.1.abs()).max(bc.0.abs()).max(bc.1.abs());
                let forward = ab.0 * bc.0 + ab.1 * bc.1 > 0.0;
                if forward && cross.abs() <= scale {
                    compact.pop();
                }
            }
        }
        compact.push(current);
    }
    Some(compact)
}

fn commit(
    engine: &mut Engine,
    net_id: Id,
    width_mm: f64,
    route: &[(P, u64)],
) -> Result<(), Box<dyn std::error::Error>> {
    if route.windows(2).any(|pair| {
        if pair[0].1 != pair[1].1 {
            return false;
        }
        let dx = (pair[0].0.x - pair[1].0.x).abs();
        let dy = (pair[0].0.y - pair[1].0.y).abs();
        dx > 1.0 && dy > 1.0 && (dx - dy).abs() > 2.0
    }) {
        return Err("golden route contains a non-45-degree segment".into());
    }
    let mut legs: Vec<(u64, Vec<Coordinate>)> = Vec::new();
    for (point, level) in route {
        let vertex = position(mm(point.x), mm(point.y));
        if let Some((last_level, vertices)) = legs.last_mut() {
            if *last_level == *level {
                if vertices.last() != Some(&vertex) {
                    vertices.push(vertex);
                }
                continue;
            }
            // A via appears at the shared point in both legs.
            if vertices.last() != Some(&vertex) {
                vertices.push(vertex.clone());
            }
        }
        legs.push((*level, vec![vertex]));
    }
    let command = if legs.len() == 1 {
        Command::CommitRoute {
            radius_um: None,
            auto_neck: false,
            remove_antennas: false,
            loop_removal: Default::default(),
            walkaround: false,
            push_vias: false,
            push_obstacles: false,
            net_id,
            layer: if legs[0].0 == 1 {
                Layer::TopCopper
            } else {
                Layer::BottomCopper
            },
            width: format!("{width_mm:.2}"),
            width_unit: Unit::Millimeter,
            vertices: legs.remove(0).1,
        }
    } else {
        Command::CommitRouteWithVias {
            radius_um: None,
            auto_neck: false,
            remove_antennas: false,
            loop_removal: Default::default(),
            walkaround: false,
            push_vias: false,
            push_obstacles: false,
            net_id,
            width: format!("{width_mm:.2}"),
            width_unit: Unit::Millimeter,
            legs: legs
                .into_iter()
                .map(|(level, vertices)| RouteLeg {
                    width: None,
                    via: None,
                    layer: if level == 1 {
                        Layer::TopCopper
                    } else {
                        Layer::BottomCopper
                    },
                    vertices,
                })
                .collect(),
        }
    };
    if let Err(error) = engine.execute(engine.revision(), command.clone()) {
        eprintln!("failed command: {command:#?}");
        return Err(error.into());
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let project_path = args
        .windows(2)
        .find(|pair| pair[0] == "--project")
        .map(|pair| PathBuf::from(&pair[1]))
        .unwrap_or_else(|| PathBuf::from("fixtures/power_io_routed/power_io.edaproj"));
    let project = project_path.as_path();
    let state = load_project(project)?;
    if std::env::args().any(|arg| arg == "--dump") {
        readable(project, &state)?;
        return Ok(());
    }
    if !state.pcb.components.is_empty() || !state.pcb.tracks.is_empty() {
        return Err("expected an empty PCB copied from fixtures/power_io".into());
    }
    let mut engine = Engine::new(state);
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let enabled_row_ids = proposal.rows.iter().map(|row| row.id).collect();
    engine.execute(
        engine.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )?;
    let placements = [
        ("J1", 3.0, 12.0, 90),
        ("F1", 8.0, 12.0, 0),
        ("D1", 11.0, 7.0, 0),
        ("U1", 17.0, 18.0, 0),
        ("C1", 15.0, 11.0, 0),
        ("C2", 23.0, 20.0, 0),
        ("C3", 31.0, 23.0, 0),
        ("R1", 29.0, 12.0, 0),
        ("D2", 34.0, 12.0, 0),
        ("U2", 39.0, 15.0, 0),
        ("J2", 46.0, 23.0, 90),
        ("J3", 46.0, 8.0, 90),
        ("TP1", 13.0, 14.0, 0),
        ("TP2", 27.0, 24.0, 0),
        ("TP3", 25.0, 7.0, 0),
        ("TP4", 42.0, 8.0, 0),
        ("TP5", 44.0, 19.0, 0),
    ];
    let ids: HashMap<_, _> = engine
        .snapshot()
        .pcb
        .components
        .iter()
        .map(|c| (c.designator.clone(), c.id))
        .collect();
    for (name, x, y, rotation) in placements {
        engine.execute(
            engine.revision(),
            Command::MovePcbComponent {
                component_id: ids[name],
                position: position(x, y),
                rotation,
                bottom: false,
            },
        )?;
    }
    let order = [
        "VIN12",
        "VIN_FUSED",
        "LED_A",
        "IO_IN",
        "IO_OUT",
        "+5V",
        "GND",
    ];
    for name in order {
        let state = engine.snapshot();
        let net = state.pcb.nets.iter().find(|n| n.name == name).unwrap();
        let net_id = net.id;
        let shapes = copper(state);
        let by_id: HashMap<_, _> = shapes.iter().map(|s| (s.object_id, s)).collect();
        let mut terminals: Vec<_> = net
            .member_pad_ids
            .iter()
            .map(|id| {
                let shape = by_id[id];
                let center = match shape.shape {
                    Shape::Circle(p, _) => p,
                    Shape::Rect(a, b) | Shape::RoundedRect(a, b, _) => P {
                        x: (a.x + b.x) / 2.0,
                        y: (a.y + b.y) / 2.0,
                    },
                    Shape::Capsule(_, _, _) => unreachable!(),
                };
                Terminal {
                    id: *id,
                    center,
                    layers: shape.layers,
                }
            })
            .collect();
        let mut connected = vec![terminals.remove(0)];
        while !terminals.is_empty() {
            let (source_index, target_index, _) = connected
                .iter()
                .enumerate()
                .flat_map(|(i, s)| {
                    terminals.iter().enumerate().map(move |(j, t)| {
                        (
                            i,
                            j,
                            (s.center.x - t.center.x).hypot(s.center.y - t.center.y),
                        )
                    })
                })
                .min_by(|a, b| a.2.total_cmp(&b.2))
                .unwrap();
            let source = connected[source_index];
            let target = terminals[target_index];
            let width = if matches!(name, "VIN12" | "VIN_FUSED" | "+5V") {
                0.5
            } else {
                0.25
            };
            let shapes = copper(engine.snapshot());
            let route = search(source, target, width, net_id, &shapes)
                .ok_or_else(|| format!("no route for {name} {} to {}", source.id, target.id))?;
            println!(
                "{name}: ({:.2},{:.2}) -> ({:.2},{:.2}) {} points",
                mm(source.center.x),
                mm(source.center.y),
                mm(target.center.x),
                mm(target.center.y),
                route.len()
            );
            commit(&mut engine, net_id, width, &route)?;
            connected.push(terminals.remove(target_index));
        }
    }
    engine.execute(engine.revision(), Command::GlossTracks)?;
    let state = engine.snapshot();
    println!("ERC {} DRC {}", erc(state).len(), drc(state).len());
    for finding in drc(state) {
        println!("{} {}", finding.rule_id, finding.explanation);
    }
    if !erc(state).is_empty() || !drc(state).is_empty() {
        return Err("routed fixture failed checks".into());
    }
    if std::env::args().any(|arg| arg == "--save") {
        save_all(project, state)?;
        readable(project, state)?;
    }
    Ok(())
}
