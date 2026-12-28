//! Compound hierarchy gestures apply to one candidate and one undo record.
use super::*;
use eda_model::schematic::{PortFacing, SheetDefaults};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Edit {
    Draw {
        parent: Id,
        designator: String,
        filename: String,
        at: Point,
        size: Point,
        page: Box<SheetDefaults>,
    },
    Link {
        parent: Id,
        child: Id,
        at: Point,
    },
    Populate {
        symbol: Id,
    },
    Symbol {
        symbol: Id,
        designator: String,
        at: Point,
        size: Point,
    },
    ReferenceVisibility {
        id: Id,
        visible: bool,
    },
    Port {
        #[serde(default)]
        off_sheet: bool,
        owner: Id,
        at: Point,
        name: String,
        io: PortDirection,
        facing: PortFacing,
        length: Option<i64>,
    },
    Terminal {
        id: Id,
        name: String,
        io: PortDirection,
        facing: Option<PortFacing>,
        length: Option<i64>,
        at: Point,
    },
    Transform {
        symbol: Id,
        at: Point,
        turns: u16,
        flip: [bool; 2],
        toggle: bool,
        size: Option<Point>,
    },
    Entries {
        ids: Vec<Id>,
        owner: Id,
        offset: Point,
        opposite: bool,
        reverse: bool,
        toggle: bool,
    },
    Pair {
        pairs: Vec<(Id, Id)>,
    },
}

pub fn can_link(s: &eda_model::Schematic, parent: Id, child: Id) -> bool {
    if s.instances(child).next().is_some()
        || !s
            .sheets
            .iter()
            .any(|c| c.id == child && c.file.is_some() && !c.ports.is_empty())
    {
        return false;
    }
    let mut cursor = parent;
    for _ in 0..s.sheets.len() {
        if cursor == child {
            return false;
        }
        let Some(p) = s
            .sheets
            .iter()
            .find(|p| p.symbols.iter().any(|sym| sym.child == cursor))
        else {
            return s.sheets.iter().any(|p| p.id == parent);
        };
        cursor = p.id;
    }
    false
}
pub fn relocate_symbol(sym: &SheetSymbol, at: Point) -> Result<SheetSymbol, EngineError> {
    let mut moved = sym.clone();
    add(at, sym.dimensions())?;
    moved.position = at;
    for t in &mut moved.entries {
        let delta = Point::new(
            t.position
                .x
                .checked_sub(sym.position.x)
                .ok_or(EngineError::InvalidGeometry)?,
            t.position
                .y
                .checked_sub(sym.position.y)
                .ok_or(EngineError::InvalidGeometry)?,
        );
        t.position = add(at, delta)?;
    }
    Ok(moved)
}
fn set_length(s: &mut ProjectState, id: Id, length: Option<i64>) -> Result<(), EngineError> {
    if length.is_some_and(|x| x <= 0) {
        return Err(EngineError::InvalidGeometry);
    }
    if let Some(port) = s
        .schematic
        .sheets
        .iter_mut()
        .flat_map(|p| &mut p.ports)
        .find(|p| p.id == id)
    {
        port.length = length;
    } else if length.is_some() {
        return Err(invalid("Only ports have length"));
    }
    Ok(())
}
impl Edit {
    pub fn apply(self, s: &mut ProjectState, optimize: bool) -> Result<Vec<Id>, EngineError> {
        match self {
            Self::Draw {
                parent,
                designator,
                filename,
                at,
                size,
                page,
            } => {
                let filename = filename.trim();
                let stem = eda_format::native::SHEET.stem(filename);
                if eda_format::native::suffix(filename)
                    .is_some_and(|s| s != eda_format::native::SHEET)
                    || !crate::commands::rename::valid_stem(stem)
                    || !stem
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || " _-(),.".contains(c))
                {
                    return Err(invalid("Use a native .cfsch filename"));
                }
                let id = add_child_document(
                    s,
                    parent,
                    &designator,
                    at,
                    eda_format::native::SHEET.filename(filename),
                )?;
                let child = s.schematic.sheets.iter_mut().find(|c| c.id == id).unwrap();
                page.install(child).map_err(invalid)?;
                let sym = s.schematic.instances(id).next().unwrap().id;
                set_geometry(s, sym, at, Some(size))?;
                Ok(vec![id, sym])
            }
            Self::Link { parent, child, at } => {
                if s.manifest.automatic_root().is_none() || !can_link(&s.schematic, parent, child) {
                    return Err(invalid(
                        "Choose an independent schematic with ports outside this branch",
                    ));
                }
                let page = s.schematic.sheets.iter().find(|p| p.id == child).unwrap();
                let entries = page
                    .ports
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        Ok(SheetTerminal {
                            off_sheet: false,
                            hidden_reference: false,
                            length: None,
                            facing: PortFacing::Auto,
                            id: Id::new_v4(),
                            position: add(at, Point::new(0, (i as i64 + 1) * ENTRY_PITCH))?,
                            ..t.clone()
                        })
                    })
                    .collect::<Result<Vec<_>, EngineError>>()?;
                let id = Id::new_v4();
                let sym = SheetSymbol {
                    id,
                    child,
                    entries,
                    position: at,
                    size: None,
                    channel: None,
                    annotations: Default::default(),
                };
                add(at, sym.dimensions())?;
                s.schematic
                    .sheets
                    .iter_mut()
                    .find(|p| p.id == parent)
                    .unwrap()
                    .symbols
                    .push(sym);
                Ok(vec![id])
            }
            Self::Populate { symbol } => {
                let sym = s
                    .schematic
                    .sheets
                    .iter()
                    .flat_map(|p| &p.symbols)
                    .find(|o| o.id == symbol)
                    .ok_or(EngineError::UnknownId)?
                    .clone();
                let mut ids = vec![];
                let mut y = s
                    .schematic
                    .sheets
                    .iter()
                    .find(|p| p.id == sym.child)
                    .ok_or(EngineError::UnknownId)?
                    .height
                    - 2 * ENTRY_PITCH;
                let physical = compile_islands(s, false);
                for t in sym.entries {
                    let page = s
                        .schematic
                        .sheets
                        .iter()
                        .find(|p| p.id == sym.child)
                        .unwrap();
                    if page
                        .ports
                        .iter()
                        .any(|p| p.matches_name(&t.name, s.manifest.exact_names()))
                    {
                        continue;
                    }
                    let point = loop {
                        if y <= 0 {
                            return Err(invalid("No space for generated ports"));
                        }
                        let at = Point::new(4 * ENTRY_PITCH, y);
                        y -= ENTRY_PITCH;
                        if !page.ports.iter().any(|p| p.position == at)
                            && !s.schematic.wires.iter().any(|w| {
                                w.sheet_id == page.id
                                    && w.vertices
                                        .windows(2)
                                        .any(|v| crate::connectivity::on_segment(at, v[0], v[1]))
                            })
                            && !s
                                .schematic
                                .labels
                                .iter()
                                .any(|l| l.sheet_id == page.id && l.position == at)
                            && !physical
                                .iter()
                                .flat_map(|n| &n.pins)
                                .any(|p| p.position == at)
                        {
                            break at;
                        }
                    };
                    ids.push(place_terminal(s, sym.child, point, &t.name, t.io)?);
                }
                if ids.is_empty() {
                    return Err(invalid(
                        "Child already contains all ports. Synchronize to review differences.",
                    ));
                }
                Ok(ids)
            }
            Self::Symbol {
                symbol,
                designator,
                at,
                size,
            } => {
                let sym = s
                    .schematic
                    .sheets
                    .iter()
                    .flat_map(|p| &p.symbols)
                    .find(|o| o.id == symbol)
                    .ok_or(EngineError::UnknownId)?;
                let child = sym.child;
                let channel = sym.channel.is_some();
                let current = sym
                    .channel
                    .as_ref()
                    .or_else(|| {
                        s.schematic
                            .sheets
                            .iter()
                            .find(|p| p.id == child)
                            .map(|p| &p.name)
                    })
                    .ok_or(EngineError::UnknownId)?;
                if designator.trim() != current {
                    if let Some(error) = s.schematic.channel_designator_error(&designator) {
                        return Err(invalid(error));
                    }
                    if channel {
                        s.schematic
                            .sheets
                            .iter_mut()
                            .flat_map(|p| &mut p.symbols)
                            .find(|o| o.id == symbol)
                            .unwrap()
                            .channel = Some(designator.trim().into())
                    } else {
                        s.schematic
                            .sheets
                            .iter_mut()
                            .find(|p| p.id == child)
                            .unwrap()
                            .name = designator.trim().into()
                    }
                }
                set_geometry_with_options(s, symbol, at, None, optimize)?;
                set_geometry_with_options(s, symbol, at, Some(size), optimize)
            }
            Self::ReferenceVisibility { id, visible } => {
                terminal_groups(s)
                    .flatten()
                    .find(|t| t.id == id)
                    .ok_or(EngineError::UnknownId)?
                    .hidden_reference = !visible;
                Ok(vec![id])
            }
            Self::Port {
                off_sheet,
                owner,
                at,
                name,
                io,
                facing,
                length,
            } => {
                let id = place_terminal(s, owner, at, &name, io)?;
                if off_sheet {
                    s.schematic
                        .sheets
                        .iter_mut()
                        .flat_map(|p| &mut p.ports)
                        .find(|t| t.id == id)
                        .ok_or(EngineError::UnknownId)?
                        .off_sheet = true;
                }
                face_port(s, id, Some(facing))?;
                set_length(s, id, length)?;
                Ok(vec![id])
            }
            Self::Terminal {
                id,
                name,
                io,
                facing,
                length,
                at,
            } => {
                let old = terminal_groups(s)
                    .flatten()
                    .find(|t| t.id == id)
                    .ok_or(EngineError::UnknownId)?
                    .position;
                face_port(s, id, facing)?;
                set_length(s, id, length)?;
                edit_terminal(s, id, &name, io)?;
                if old != at {
                    set_geometry_with_options(s, id, at, None, optimize)
                } else {
                    Ok(vec![id])
                }
            }
            Self::Transform {
                symbol,
                at,
                turns,
                flip,
                toggle,
                size,
            } => {
                let origin = if size.is_some() {
                    s.schematic
                        .sheets
                        .iter()
                        .flat_map(|p| &p.symbols)
                        .find(|sym| sym.id == symbol)
                        .ok_or(EngineError::UnknownId)?
                        .position
                } else {
                    at
                };
                let mut ids = geometry::orient(s, symbol, origin, turns, flip, toggle, optimize)?;
                if let Some(size) = size {
                    ids.extend(set_geometry_with_options(
                        s,
                        symbol,
                        at,
                        Some(size),
                        optimize,
                    )?);
                }
                Ok(ids)
            }
            Self::Entries {
                ids,
                owner,
                offset,
                opposite,
                reverse,
                toggle,
            } => geometry::group(s, ids, owner, offset, [opposite, reverse, toggle], optimize),
            Self::Pair { pairs } => {
                let mut changed = Vec::new();
                let mut seen = HashSet::new();
                for (source, target) in pairs {
                    if !seen.insert(source) || !seen.insert(target) {
                        return Err(invalid("Choose distinct pairs"));
                    }
                    synchronize(s, source, target)?;
                    changed.push(target);
                }
                if changed.is_empty() {
                    return Err(invalid("Select a pair"));
                }
                Ok(changed)
            }
        }
    }
}
