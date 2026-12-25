use super::*;
use eda_engine::{connectivity, geometry};
use eda_model::{Symbol, schematic::Component};
use serde_json::json;

#[derive(Default)]
pub(super) struct Visual {
    pub symbols: BTreeMap<String, (Symbol, Option<Component>)>,
    pub pads: BTreeMap<String, (geometry::Shape, Option<geometry::Shape>)>,
}

fn lead(symbol: &Symbol, at: Point) -> Point {
    let bounds = symbol_body_corners(symbol);
    if symbol.artwork.is_empty() {
        return Point::new(
            at.x.clamp(bounds[0].x, bounds[2].x),
            at.y.clamp(bounds[0].y, bounds[2].y),
        );
    }
    symbol
        .artwork
        .iter()
        .rev()
        .find_map(|stroke| match stroke.vertices.as_slice() {
            [start, end] if !stroke.filled && *start == at => Some(*end),
            _ => None,
        })
        .unwrap_or(at)
}

pub(super) fn resolve(
    path: &Path,
    bytes: &[u8],
    owner: Option<&ProjectState>,
    scene: &mut Scene,
    title: &mut String,
) -> Result<Visual> {
    let doc = cfb::read_bytes(bytes)?;
    let mut result = Visual::default();
    let mut state = eda_engine::fixture::project_only("");
    let mut missing = 0;
    match attachments::kind(path).unwrap() {
        DocumentKind::Schematic => {
            state.schematic = codec::decode_schematic(&doc)?;
            if let Some(owner) = owner {
                state.symbols = owner.symbols.clone();
                state.footprints = owner.footprints.clone();
            } else {
                state = eda_engine::free_symbols::decode(&state, &doc)?.0;
            }
            let mut nets = BTreeMap::new();
            for net in connectivity::compile(&state) {
                let peers = net
                    .pins
                    .iter()
                    .map(|p| (p.component_id, p.symbol_pin_id))
                    .collect::<BTreeSet<_>>();
                for pin in &net.pins {
                    nets.insert(
                        (pin.component_id, pin.symbol_pin_id),
                        json!({"names":net.names,"wired":net.wired,"pins":peers}),
                    );
                }
            }
            for c in &state.schematic.components {
                let key = format!("components/{}", c.id);
                let item = scene.get_mut(&key).context("Missing component")?;
                let Some(symbol) = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id)
                else {
                    missing += 1;
                    item.name.push_str(" (symbol unavailable)");
                    continue;
                };
                item.pts
                    .extend(symbol_body_corners(symbol).map(|p| connectivity::pin_position(c, p)));
                item.pts.extend(
                    symbol
                        .pins
                        .iter()
                        .map(|p| connectivity::pin_position(c, p.position)),
                );
                result
                    .symbols
                    .insert(key, (symbol.clone(), Some(c.clone())));
            }
            for b in &state.schematic.bindings {
                let item = scene
                    .get_mut(&format!("bindings/{}", b.id))
                    .context("Missing binding")?;
                let Some((symbol, Some(c))) = result
                    .symbols
                    .get(&format!("components/{}", b.component_id))
                else {
                    missing += 1;
                    continue;
                };
                let Some(pin) = symbol.pins.iter().find(|p| p.id == b.symbol_pin_id) else {
                    missing += 1;
                    continue;
                };
                let at = connectivity::pin_position(c, pin.position);
                item.pts = vec![
                    at,
                    connectivity::pin_position(
                        c,
                        pin.shoulder().unwrap_or_else(|| lead(symbol, pin.position)),
                    ),
                ];
                item.name = format!("{} pin {}", c.designator, pin.number);
                item.data["pin position"] = json!(at);
                item.data["connection"] = json!(nets.get(&(c.id, pin.id)));
                if let Some(pad) = state
                    .footprints
                    .footprints
                    .iter()
                    .find(|f| Some(f.id) == c.footprint_id)
                    .and_then(|f| f.pads.iter().find(|p| p.id == b.footprint_pad_id))
                {
                    item.name.push_str(&format!(" to pad {}", pad.number));
                    item.data["pad number"] = json!(pad.number);
                } else {
                    missing += 1;
                    item.name.push_str(" (pad unavailable)");
                }
            }
        }
        DocumentKind::Pcb => {
            if let Some(owner) = owner {
                state.footprints = owner.footprints.clone();
            }
            state.pcb = codec::decode_pcb(&doc)?;
            for c in &state.pcb.components {
                let item = scene
                    .get_mut(&format!("components/{}", c.id))
                    .context("Missing component")?;
                let Some(fp) = state
                    .footprints
                    .footprints
                    .iter()
                    .find(|fp| fp.id == c.footprint_id)
                else {
                    missing += 1;
                    item.name.push_str(" (footprint unavailable)");
                    continue;
                };
                let [a, b] = geometry::placed_footprint_corners(c, geometry::footprint_bounds(fp));
                item.pts = vec![a, Point::new(a.x, b.y), b, Point::new(b.x, a.y), a];
            }
            let slots = geometry::placed_slots(&state);
            for land in geometry::lands(&state) {
                let key = format!("pads/{}", land.object_id);
                if let Some(item) = scene.get_mut(&key) {
                    item.pts = vec![land.shape.center()];
                    let drill = land.drill.map_or(0., |(_, r)| r);
                    item.data["land"] = json!(format!("{:?}", land.shape));
                    item.data["drill radius"] = json!(drill);
                    item.data["layers"] = json!(land.layers);
                    let bore = land.drill.map(|(p, r)| {
                        slots
                            .get(&land.object_id)
                            .copied()
                            .unwrap_or(geometry::Shape::Circle(p, r))
                    });
                    item.data["bore"] = json!(format!("{bore:?}"));
                    result.pads.insert(key, (land.shape, bore));
                }
            }
            missing += state.pcb.pads.len().saturating_sub(result.pads.len());
        }
        DocumentKind::SymbolLibrary => {
            for symbol in codec::decode_symbols(&doc)?.symbols {
                let key = format!("symbols/{}", symbol.id);
                let item = scene.get_mut(&key).context("Missing symbol")?;
                item.pts.extend(symbol_body_corners(&symbol));
                item.pts.extend(symbol.pins.iter().map(|p| p.position));
                for pin in &symbol.pins {
                    let point = scene
                        .get_mut(&format!("{key}/pins/{}", pin.id))
                        .context("Missing pin")?;
                    point.pts = vec![
                        pin.position,
                        pin.shoulder()
                            .unwrap_or_else(|| lead(&symbol, pin.position)),
                    ];
                }
                result.symbols.insert(key, (symbol, None));
            }
        }
        DocumentKind::FootprintLibrary => {
            for fp in codec::decode_footprints(&doc)?.footprints {
                for pad in &fp.pads {
                    let shape = geometry::placed_land(pad, pad.position.into(), 0, false);
                    result.pads.insert(
                        format!("footprints/{}/pads/{}", fp.id, pad.id),
                        (
                            shape,
                            (pad.drill > 0).then(|| {
                                geometry::placed_bore(
                                    pad,
                                    fp.details.slots.iter().find(|s| s.pad == pad.id),
                                    pad.position.into(),
                                    0,
                                    false,
                                )
                            }),
                        ),
                    );
                }
            }
        }
        _ => unreachable!(),
    }
    if missing > 0 {
        title.push_str(&format!(
            " · {missing} unresolved references. Missing geometry shown as properties only."
        ));
    }
    Ok(result)
}

impl Visual {
    pub fn paint(&self, key: &str, painter: &egui::Painter, view: &View, color: Color32) -> bool {
        if let Some((symbol, c)) = self.symbols.get(key) {
            if let Some(c) = c {
                draw_symbol(
                    painter,
                    view,
                    symbol,
                    c.position,
                    (c.rotation, c.mirrored),
                    (&c.designator, &c.value, Some(&c.part_options)),
                    Some(color),
                );
            } else {
                draw_symbol(
                    painter,
                    view,
                    symbol,
                    Point::default(),
                    (0, false),
                    (&symbol.name, "", None),
                    Some(color),
                );
            }
            return true;
        }
        if let Some(&(shape, drill)) = self.pads.get(key) {
            draw_land(painter, view, shape, color, Stroke::NONE, 2.);
            if let Some(hole) = drill {
                pad_stack::paint(
                    painter,
                    hole,
                    |p| view.screen(Point::new(p.x.round() as i64, p.y.round() as i64)),
                    Color32::BLACK,
                    Stroke::NONE,
                );
            }
            return true;
        }
        false
    }
}
