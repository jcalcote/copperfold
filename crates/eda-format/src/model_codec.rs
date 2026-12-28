use crate::FormatError;
use crate::cfb::{Field, NativeDocument, Record};
use eda_model::pcb::{CopperKind, FixedCopper};
use eda_model::schematic::{
    PadShape, PageStyle, PortDirection, SheetSymbol, SheetTerminal, ZoneOrigin,
    default_snap_grid_native, default_visible_grid,
};
use eda_model::{
    Board, BoardComponent, Component, Constraint, ElectricalType, Footprint, FootprintLibrary,
    FootprintPad, Id, Junction, Layer, Net, NetLabel, Pcb, PcbPad, Pin, PinBinding, Point,
    Schematic, Sheet, Symbol, SymbolLibrary, Track, Via, Wire,
};
use std::collections::HashMap;

fn process_field(id: u16, value: &impl serde::Serialize) -> Result<Field, FormatError> {
    Ok(field(
        id,
        5,
        serde_json::to_vec(value).map_err(|e| FormatError::Invalid(e.to_string()))?,
    ))
}
fn process_value<T: serde::de::DeserializeOwned + serde::Serialize>(
    row: &Record,
    id: u16,
) -> Result<Option<T>, FormatError> {
    if row.fields.iter().any(|f| f.id == id && !f.required) {
        return Err(FormatError::Invalid(
            "Fabrication attributes must be required".into(),
        ));
    }
    optional(row, id, 5)?.map(library_json).transpose()
}
fn field(id: u16, wire_type: u8, bytes: Vec<u8>) -> Field {
    Field {
        id,
        wire_type,
        required: true,
        bytes,
    }
}
fn text(id: u16, value: &str) -> Field {
    field(id, 5, value.as_bytes().to_vec())
}
fn number(id: u16, value: i64) -> Field {
    field(id, 3, value.to_le_bytes().to_vec())
}
fn unsigned(id: u16, value: u64) -> Field {
    field(id, 2, value.to_le_bytes().to_vec())
}
fn write_angle(legacy: u16, precise: u16, angle: eda_model::Angle) -> Field {
    if angle.micro() % 1_000_000 == 0 {
        small(legacy, (angle.micro() / 1_000_000) as u16)
    } else {
        number(precise, i64::from(angle.micro()))
    }
}
fn read_angle(r: &Record, legacy: u16, precise: u16) -> Result<eda_model::Angle, FormatError> {
    if let Some(a) = read_optional_number(r, precise)? {
        if !(0..360_000_000).contains(&a) || r.fields.iter().any(|f| f.id == legacy) {
            return Err(FormatError::Invalid(
                "conflicting or invalid rotation".into(),
            ));
        }
        Ok(eda_model::Angle::from_micro(a as i32))
    } else {
        let a = read_small(r, legacy)?;
        if a >= 360 {
            return Err(FormatError::Invalid("invalid rotation".into()));
        }
        Ok(a.into())
    }
}
fn small(id: u16, value: u16) -> Field {
    field(id, 6, value.to_le_bytes().to_vec())
}
fn boolean(id: u16, value: bool) -> Field {
    field(id, 1, vec![u8::from(value)])
}
fn uuid(id: u16, value: Id) -> Field {
    field(id, 4, value.as_bytes().to_vec())
}
fn points(id: u16, value: &[Point]) -> Result<Field, FormatError> {
    let mut bytes = Vec::with_capacity(4 + value.len() * 16);
    bytes.extend_from_slice(
        &u32::try_from(value.len())
            .map_err(|_| FormatError::TooLarge)?
            .to_le_bytes(),
    );
    for point in value {
        bytes.extend_from_slice(&point.x.to_le_bytes());
        bytes.extend_from_slice(&point.y.to_le_bytes());
    }
    Ok(field(id, 8, bytes))
}
fn uuids(id: u16, value: &[Id]) -> Result<Field, FormatError> {
    let mut bytes = Vec::with_capacity(4 + value.len() * 16);
    bytes.extend_from_slice(
        &u32::try_from(value.len())
            .map_err(|_| FormatError::TooLarge)?
            .to_le_bytes(),
    );
    for entry in value {
        bytes.extend_from_slice(entry.as_bytes());
    }
    Ok(field(id, 7, bytes))
}
fn record(tag: u16, id: Id, fields: Vec<Field>) -> Record {
    Record {
        tag,
        required: true,
        id,
        fields,
    }
}
fn missing(tag: u16, id: u16) -> FormatError {
    FormatError::Invalid(format!("missing field {id} in record {tag}"))
}
fn get(record: &Record, id: u16, wire_type: u8) -> Result<&[u8], FormatError> {
    let field = record
        .fields
        .iter()
        .find(|field| field.id == id)
        .ok_or_else(|| missing(record.tag, id))?;
    if field.wire_type != wire_type {
        return Err(FormatError::Invalid(format!(
            "field type {id} in record {}",
            record.tag
        )));
    }
    Ok(&field.bytes)
}
fn optional(record: &Record, id: u16, wire_type: u8) -> Result<Option<&[u8]>, FormatError> {
    record
        .fields
        .iter()
        .find(|field| field.id == id)
        .map(|field| {
            if field.wire_type != wire_type {
                Err(FormatError::Invalid(format!(
                    "field type {id} in record {}",
                    record.tag
                )))
            } else {
                Ok(field.bytes.as_slice())
            }
        })
        .transpose()
}
fn read_text(record: &Record, id: u16) -> Result<String, FormatError> {
    String::from_utf8(get(record, id, 5)?.to_vec()).map_err(|_| FormatError::Invalid("text".into()))
}
fn read_number(record: &Record, id: u16) -> Result<i64, FormatError> {
    Ok(i64::from_le_bytes(
        get(record, id, 3)?
            .try_into()
            .map_err(|_| FormatError::Truncated)?,
    ))
}
fn read_unsigned(record: &Record, id: u16) -> Result<u64, FormatError> {
    Ok(u64::from_le_bytes(
        get(record, id, 2)?
            .try_into()
            .map_err(|_| FormatError::Truncated)?,
    ))
}
fn read_small(record: &Record, id: u16) -> Result<u16, FormatError> {
    Ok(u16::from_le_bytes(
        get(record, id, 6)?
            .try_into()
            .map_err(|_| FormatError::Truncated)?,
    ))
}
fn read_bool(record: &Record, id: u16) -> Result<bool, FormatError> {
    Ok(get(record, id, 1)? == [1])
}
fn read_uuid(record: &Record, id: u16) -> Result<Id, FormatError> {
    Ok(Id::from_bytes(
        get(record, id, 4)?
            .try_into()
            .map_err(|_| FormatError::Truncated)?,
    ))
}
fn read_optional_uuid(record: &Record, id: u16) -> Result<Option<Id>, FormatError> {
    optional(record, id, 4)?
        .map(|bytes| {
            Ok(Id::from_bytes(
                bytes.try_into().map_err(|_| FormatError::Truncated)?,
            ))
        })
        .transpose()
}
fn read_optional_number(record: &Record, id: u16) -> Result<Option<i64>, FormatError> {
    optional(record, id, 3)?
        .map(|bytes| {
            Ok(i64::from_le_bytes(
                bytes.try_into().map_err(|_| FormatError::Truncated)?,
            ))
        })
        .transpose()
}
fn read_optional_bool(record: &Record, id: u16) -> Result<Option<bool>, FormatError> {
    optional(record, id, 1)?
        .map(|bytes| match bytes {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(FormatError::Invalid(format!("invalid bool field {id}"))),
        })
        .transpose()
}
fn read_points(record: &Record, id: u16) -> Result<Vec<Point>, FormatError> {
    let bytes = get(record, id, 8)?;
    let count = u32::from_le_bytes(
        bytes
            .get(..4)
            .ok_or(FormatError::Truncated)?
            .try_into()
            .expect("length"),
    ) as usize;
    if bytes.len() != 4 + count.checked_mul(16).ok_or(FormatError::TooLarge)? {
        return Err(FormatError::Invalid("point list length".into()));
    }
    Ok(bytes[4..]
        .as_chunks::<16>()
        .0
        .iter()
        .map(|chunk| {
            Point::new(
                i64::from_le_bytes(chunk[..8].try_into().expect("length")),
                i64::from_le_bytes(chunk[8..].try_into().expect("length")),
            )
        })
        .collect())
}
fn read_uuids(record: &Record, id: u16) -> Result<Vec<Id>, FormatError> {
    let bytes = get(record, id, 7)?;
    let count = u32::from_le_bytes(
        bytes
            .get(..4)
            .ok_or(FormatError::Truncated)?
            .try_into()
            .expect("length"),
    ) as usize;
    if bytes.len() != 4 + count.checked_mul(16).ok_or(FormatError::TooLarge)? {
        return Err(FormatError::Invalid("UUID list length".into()));
    }
    Ok(bytes[4..]
        .as_chunks::<16>()
        .0
        .iter()
        .map(|chunk| Id::from_bytes(*chunk))
        .collect())
}
fn stream<'a>(doc: &'a NativeDocument, name: &str) -> Result<&'a [Record], FormatError> {
    doc.streams
        .get(name)
        .map(Vec::as_slice)
        .ok_or_else(|| FormatError::MissingStream(name.into()))
}
fn stream_mut<'a>(doc: &'a mut NativeDocument, name: &str) -> &'a mut Vec<Record> {
    doc.streams.get_mut(name).expect("required stream")
}
fn point(record: &Record, x: u16, y: u16) -> Result<Point, FormatError> {
    Ok(Point::new(read_number(record, x)?, read_number(record, y)?))
}

fn known_fields(kind: u8, stream: &str, tag: u16) -> Option<&'static [u16]> {
    match (kind, stream, tag) {
        (1, "Main", 1) => Some(&[
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
            25, 26, 27, 28, 29, 30, 31, 32, 33, 34,
        ]),
        (1, "Main", 7) => Some(&[1, 2, 3, 4, 5, 6, 7, 8]),
        (1, "Main", 8 | 9) => Some(&[1, 2, 3, 4, 5, 6, 7, 8]),
        (1, "Main", 2) => Some(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]),
        (1, "Main", 3) => Some(&[1, 2, 3, 4]),
        (1, "Main", 4) => Some(&[1, 2, 3]),
        (1, "Main", 5) => Some(&[1, 2, 3, 4, 5, 6, 7, 8]),
        (1, "Main", 6) => Some(&[1, 2, 3]),
        (2, "Board/Data", 40) => Some(&[
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
            25, 26, 27, 28, 29, 30, 31,
        ]),
        (2, "Board/Data", 49) => Some(&[1, 2, 3, 4, 5]),
        (2, "Board/Data", 48) => Some(&[1, 2, 3, 4, 5]),
        (2, "Components/Data", 41) => Some(&[
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        ]),
        (2, "Pads/Data", 42) => Some(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]),
        (2, "Nets/Data", 43) => Some(&[1, 2, 3, 4]),
        (2, "Tracks/Data", 44) => Some(&[1, 2, 3, 4, 5, 6]),
        (2, "Vias/Data", 45) => Some(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17]),
        (2, "Rules/Data", 47) => Some(&[1, 2, 3, 4, 5]),
        (3, "Symbols/Data", 23..=25) => Some(&[1]),
        (3, "Symbols/Data", 20) => Some(&[
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        ]),
        (3, "Graphics/Data", 22) => Some(&[1, 2, 3, 4, 5]),
        (3, "Pins/Data", 21) => Some(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]),
        (4, "Graphics/Data", 32) => Some(&[1, 2, 3, 4]),
        (4, "Footprints/Data", 33) => Some(&[1]),
        (4, "Footprints/Data", 30) => Some(&[1, 2, 3, 4, 5, 6, 7, 8]),
        (4, "Pads/Data", 31) => Some(&[
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
        ]),
        _ => None,
    }
}

pub fn validate_supported(doc: &NativeDocument) -> Result<(), FormatError> {
    for (stream, records) in &doc.streams {
        for row in records {
            if let Some(fields) = known_fields(doc.kind, stream, row.tag) {
                for field in &row.fields {
                    if field.required && !fields.contains(&field.id) {
                        return Err(FormatError::Invalid(format!(
                            "unsupported required field {} in {stream} record {}",
                            field.id, row.tag
                        )));
                    }
                }
            } else if row.required {
                return Err(FormatError::Invalid(format!(
                    "unsupported required record {} in {stream}",
                    row.tag
                )));
            }
        }
    }
    Ok(())
}

/// Keep optional fields and records that the current model does not understand.
/// Required extensions are rejected on load, so save never silently drops them.
pub fn preserve_unknown(
    existing: &NativeDocument,
    generated: &mut NativeDocument,
) -> Result<(), FormatError> {
    if existing.kind != generated.kind || existing.id != generated.id {
        return Err(FormatError::Invalid("document identity changed".into()));
    }
    validate_supported(existing)?;
    generated.extra_streams = existing.extra_streams.clone();
    for (name, old_rows) in &existing.streams {
        let new_rows = generated
            .streams
            .get_mut(name)
            .ok_or_else(|| FormatError::MissingStream(name.clone()))?;
        let new_indexes: HashMap<_, _> = new_rows
            .iter()
            .enumerate()
            .map(|(index, row)| ((row.id, row.tag), index))
            .collect();
        for old in old_rows {
            if let Some(known) = known_fields(existing.kind, name, old.tag) {
                if let Some(new) = new_indexes
                    .get(&(old.id, old.tag))
                    .and_then(|index| new_rows.get_mut(*index))
                {
                    for field in &old.fields {
                        if !known.contains(&field.id) {
                            new.fields.push(field.clone());
                        }
                    }
                }
            } else {
                new_rows.push(old.clone());
            }
        }
    }
    Ok(())
}

pub(crate) fn preserve_transferred_fields(
    source: &NativeDocument,
    target: &mut NativeDocument,
) -> Result<(), FormatError> {
    validate_supported(source)?;
    let rows = stream_mut(target, "Main");
    let mut by_id: HashMap<_, _> = rows.iter_mut().map(|r| ((r.tag, r.id), r)).collect();
    for r in stream(source, "Main")? {
        if let Some(known) = known_fields(source.kind, "Main", r.tag)
            && let Some(dest) = by_id.get_mut(&(r.tag, r.id))
        {
            dest.fields
                .extend(r.fields.iter().filter(|f| !known.contains(&f.id)).cloned());
        }
    }
    Ok(())
}

fn terminal_record(tag: u16, owner: Id, t: &SheetTerminal) -> Record {
    let io = match t.io {
        PortDirection::Unspecified => 0,
        PortDirection::Input => 1,
        PortDirection::Output => 2,
        PortDirection::Bidirectional => 3,
    };
    let mut result = record(
        tag,
        t.id,
        vec![
            uuid(1, owner),
            number(2, t.position.x),
            number(3, t.position.y),
            text(4, &t.name),
            // The required type rejects a connector in older readers instead
            // of silently changing it into a port.
            small(5, io | if t.off_sheet { 4 } else { 0 }),
        ],
    );
    if t.hidden_reference {
        let mut field = small(8, 1);
        field.required = false;
        result.fields.push(field);
    }
    if let Some(length) = t.length {
        let mut field = number(7, length);
        field.required = false;
        result.fields.push(field);
    }
    if t.facing != Default::default() {
        let mut field = small(6, t.facing as u16);
        field.required = false;
        result.fields.push(field);
    }
    result
}

fn appearance<T: serde::Serialize>(
    fields: &mut Vec<Field>,
    tag: u16,
    value: &T,
) -> Result<(), FormatError> {
    let mut field = text(
        tag,
        &serde_json::to_string(value).map_err(|e| FormatError::Invalid(e.to_string()))?,
    );
    field.required = false;
    fields.push(field);
    Ok(())
}
fn read_appearance<T: serde::de::DeserializeOwned + Default>(
    row: &Record,
    tag: u16,
) -> Result<T, FormatError> {
    optional(row, tag, 5)?
        .map(serde_json::from_slice)
        .transpose()
        .map(|v| v.unwrap_or_default())
        .map_err(|e| FormatError::Invalid(e.to_string()))
}

pub fn encode_schematic(model: &Schematic) -> Result<NativeDocument, FormatError> {
    eda_model::schematic::validate_images(model.sheets.iter().flat_map(|s| &s.graphics))
        .map_err(|e| FormatError::Invalid(format!("{e:#}")))?;
    let mut doc = NativeDocument::new(1, model.id)?;
    doc.revision = model.revision;
    let main = stream_mut(&mut doc, "Main");
    for sheet in &model.sheets {
        let mut fields = vec![
            text(1, &sheet.name),
            number(2, sheet.width),
            number(3, sheet.height),
        ];
        if sheet.snap_grid_native != default_snap_grid_native() {
            let mut snap = number(4, sheet.snap_grid_native);
            snap.required = false;
            fields.push(snap);
        }
        if sheet.visible_grid != default_visible_grid() {
            let mut visible = boolean(5, sheet.visible_grid);
            visible.required = false;
            fields.push(visible);
        }
        if !sheet.graphics.is_empty() {
            if sheet.graphics.iter().all(|g| g.legacy()) {
                appearance(&mut fields, 25, &sheet.graphics)?;
            } else {
                fields.push(text(
                    if sheet.graphics.iter().any(|g| g.image.is_some()) {
                        33
                    } else {
                        29
                    },
                    &serde_json::to_string(&sheet.graphics)
                        .map_err(|e| FormatError::Invalid(e.to_string()))?,
                ));
            }
        }
        if !sheet.text_variables.is_empty() {
            fields.push(text(
                32,
                &serde_json::to_string(&sheet.text_variables)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if sheet.notes.iter().any(|n| n.sheet.is_some()) {
            fields.push(text(
                31,
                &serde_json::to_string(&sheet.notes)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        } else if !sheet.notes.is_empty() {
            appearance(&mut fields, 24, &sheet.notes)?;
        }
        if !sheet.directives.is_empty() {
            fields.push(text(
                30,
                &serde_json::to_string(&sheet.directives)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !sheet.masks.is_empty() {
            fields.push(text(
                28,
                &serde_json::to_string(&sheet.masks)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !sheet.buses.is_empty() {
            fields.push(text(
                23,
                &serde_json::to_string(&sheet.buses)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !sheet.pairs.is_empty() {
            appearance(&mut fields, 22, &sheet.pairs)?;
        }
        if !sheet.net_colors.is_empty() {
            appearance(&mut fields, 21, &sheet.net_colors)?;
        }
        let page = &sheet.page;
        if page.document_blank {
            fields.push(Field {
                required: false,
                ..boolean(34, true)
            });
        }
        if !page.appearance.plain() {
            appearance(&mut fields, 27, &page.appearance)?;
        }
        if *page != PageStyle::default() {
            let origin = match page.origin {
                ZoneOrigin::TopLeft => 0,
                ZoneOrigin::TopRight => 1,
                ZoneOrigin::BottomLeft => 2,
                ZoneOrigin::BottomRight => 3,
            };
            let [l, t, r, b] = page.margins;
            fields.extend(
                [
                    small(6, page.columns),
                    small(7, page.rows),
                    small(8, origin),
                    number(9, l),
                    number(10, t),
                    number(11, r),
                    number(12, b),
                    boolean(13, page.show_zones),
                    boolean(14, page.title_block),
                    text(15, &page.title),
                    text(16, &page.document_number),
                    text(17, &page.revision),
                    text(18, &page.drawn_by),
                ]
                .into_iter()
                .map(|mut field| {
                    field.required = false;
                    field
                }),
            );
        }
        if let Some((id, _)) = sheet.file {
            fields.push(uuid(19, id));
        }
        if sheet.port_label_links {
            fields.push(boolean(26, true));
        }
        if sheet.auto_net_names {
            fields.push(boolean(20, true));
        }
        main.push(record(1, sheet.id, fields));
        for symbol in &sheet.symbols {
            let mut fields = vec![
                uuid(1, sheet.id),
                uuid(2, symbol.child),
                number(3, symbol.position.x),
                number(4, symbol.position.y),
            ];
            if let Some(size) = symbol.size {
                fields.extend([number(5, size.x), number(6, size.y)]);
            }
            if let Some(name) = &symbol.channel {
                fields.push(text(7, name));
            }
            if !symbol.annotations.is_empty() {
                fields.push(field(
                    8,
                    5,
                    serde_json::to_vec(&symbol.annotations)
                        .map_err(|e| FormatError::Invalid(e.to_string()))?,
                ));
            }
            main.push(record(7, symbol.id, fields));
            main.extend(
                symbol
                    .entries
                    .iter()
                    .map(|t| terminal_record(8, symbol.id, t)),
            );
        }
        main.extend(sheet.ports.iter().map(|t| terminal_record(9, sheet.id, t)));
    }
    for component in &model.components {
        let mut fields = vec![
            uuid(1, component.symbol_id),
            number(2, component.position.x),
            number(3, component.position.y),
            small(4, component.rotation),
            text(5, &component.designator),
            text(6, &component.value),
            uuid(8, component.sheet_id),
        ];
        if !component.part_options.is_default() {
            // Older readers must not silently erase an electrical exclusion.
            let opts = &component.part_options;
            let extended = opts.schematic_only
                || opts.exclude_from_sim
                || opts.source_footprint.is_some()
                || !opts.source_parameters.is_empty();
            fields.push(text(
                if opts.jumper || !opts.pin_connections.absent() {
                    15
                } else if !opts.pin_assignments.is_empty() {
                    14
                } else if opts.lock_value
                    || !opts.fields.is_empty()
                    || !opts.field_values.is_empty()
                {
                    13
                } else if extended {
                    12
                } else {
                    11
                },
                &serde_json::to_string(&component.part_options)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if let Some(id) = component.package_id {
            fields.push(uuid(10, id));
        }
        if component.mirrored {
            fields.push(boolean(9, true));
        }
        if let Some(footprint) = component.footprint_id {
            fields.push(uuid(7, footprint));
        }
        main.push(record(2, component.id, fields));
    }
    for wire in &model.wires {
        main.push(record(3, wire.id, {
            let mut fields = vec![points(1, &wire.vertices)?, uuid(2, wire.sheet_id)];
            if let Some(w) = wire.width_um {
                appearance(&mut fields, 4, &w)?;
            }
            if let Some(c) = wire.color {
                appearance(&mut fields, 3, &c)?;
            }
            fields
        }));
    }
    for junction in &model.junctions {
        main.push(record(
            4,
            junction.id,
            vec![
                number(1, junction.position.x),
                number(2, junction.position.y),
                uuid(3, junction.sheet_id),
            ],
        ));
    }
    for label in &model.labels {
        let mut fields = vec![
            text(1, &label.name),
            number(2, label.position.x),
            number(3, label.position.y),
            uuid(4, label.sheet_id),
        ];
        if !label.style.plain() {
            appearance(&mut fields, 8, &label.style)?;
        }
        if let Some(c) = label.color {
            appearance(&mut fields, 7, &c)?;
        }
        if label.global {
            fields.push(boolean(5, true));
        }
        if let Some(power) = &label.power {
            fields.push(text(
                6,
                &if power.custom.is_some() {
                    // Older readers require a top-level style. Keep the envelope
                    // even when the current display is a stock replacement.
                    serde_json::to_string(&[power])
                } else {
                    serde_json::to_string(power)
                }
                .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        main.push(record(5, label.id, fields));
    }
    for binding in &model.bindings {
        main.push(record(
            6,
            binding.id,
            vec![
                uuid(1, binding.component_id),
                uuid(2, binding.symbol_pin_id),
                uuid(3, binding.footprint_pad_id),
            ],
        ));
    }
    Ok(doc)
}

/// A new design cannot preserve opaque template extensions in their source
/// context. Refuse them here even if an in-place editor can round-trip them.
pub fn decode_sheet_template(doc: &NativeDocument) -> Result<Sheet, FormatError> {
    if !doc.extra_streams.is_empty()
        || doc.streams.iter().any(|(name, records)| {
            records.iter().any(|r| {
                known_fields(doc.kind, name, r.tag)
                    .is_none_or(|known| r.fields.iter().any(|f| !known.contains(&f.id)))
            })
        })
    {
        return Err(FormatError::Invalid(
            "Unsupported schematic template extension".into(),
        ));
    }
    let mut schematic = decode_schematic(doc)?;
    if schematic.sheets.len() != 1 {
        return Err(FormatError::Invalid(
            "Choose a single-sheet document or save a page template".into(),
        ));
    }
    let sheet = schematic.sheets.remove(0);
    for row in stream(doc, "Main")?.iter().filter(|r| r.tag == 1) {
        for field in &row.fields {
            let expected = match field.id {
                24 | 31 => serde_json::to_value(&sheet.notes),
                25 | 29 | 33 => serde_json::to_value(&sheet.graphics),
                _ => continue,
            };
            if serde_json::from_slice::<serde_json::Value>(&field.bytes).ok() != expected.ok() {
                return Err(FormatError::Invalid("Unsupported sheet artwork".into()));
            }
        }
    }
    Ok(sheet)
}

pub fn decode_schematic(doc: &NativeDocument) -> Result<Schematic, FormatError> {
    validate_supported(doc)?;
    if doc.kind != 1 {
        return Err(FormatError::Invalid("schematic kind".into()));
    }
    let mut model = Schematic {
        id: doc.id,
        revision: doc.revision,
        sheets: vec![],
        components: vec![],
        wires: vec![],
        junctions: vec![],
        labels: vec![],
        bindings: vec![],
    };
    for row in stream(doc, "Main")? {
        match row.tag {
            1 => {
                let snap_grid_native =
                    read_optional_number(row, 4)?.unwrap_or_else(default_snap_grid_native);
                if !(19_685..=3_937_008).contains(&snap_grid_native) {
                    return Err(FormatError::Invalid("sheet snap grid".into()));
                }
                let mut page = PageStyle {
                    appearance: read_appearance(row, 27)?,
                    document_blank: read_optional_bool(row, 34)?.unwrap_or(false),
                    ..Default::default()
                };
                for field in row.fields.iter().filter(|f| (6..=18).contains(&f.id)) {
                    match field.id {
                        6 => page.columns = read_small(row, 6)?,
                        7 => page.rows = read_small(row, 7)?,
                        8 => {
                            page.origin = match read_small(row, 8)? {
                                0 => ZoneOrigin::TopLeft,
                                1 => ZoneOrigin::TopRight,
                                2 => ZoneOrigin::BottomLeft,
                                3 => ZoneOrigin::BottomRight,
                                _ => return Err(FormatError::Invalid("sheet zone origin".into())),
                            }
                        }
                        9..=12 => {
                            page.margins[usize::from(field.id - 9)] = read_number(row, field.id)?
                        }
                        13 => page.show_zones = read_optional_bool(row, 13)?.unwrap_or(true),
                        14 => page.title_block = read_optional_bool(row, 14)?.unwrap_or(true),
                        15 => page.title = read_text(row, 15)?,
                        16 => page.document_number = read_text(row, 16)?,
                        17 => page.revision = read_text(row, 17)?,
                        18 => page.drawn_by = read_text(row, 18)?,
                        _ => unreachable!(),
                    }
                }
                let width = read_number(row, 2)?;
                let height = read_number(row, 3)?;
                if page.document_blank && !page.document_number.is_empty()
                    || page != PageStyle::default() && !page.fits(width, height)
                {
                    return Err(FormatError::Invalid("sheet page options".into()));
                }
                model.sheets.push(Sheet {
                    graphics: {
                        let extended = row.fields.iter().find(|f| matches!(f.id, 29 | 33));
                        if extended.is_some_and(|f| {
                            !f.required
                                || row.fields.iter().any(|other| {
                                    matches!(other.id, 25 | 29 | 33) && other.id != f.id
                                })
                        }) {
                            return Err(FormatError::Invalid(
                                "Extended sheet artwork must be required and unique".into(),
                            ));
                        }
                        let drawings: Vec<eda_model::schematic::SheetGraphic> =
                            read_appearance(row, extended.map_or(25, |f| f.id))?;
                        if drawings.iter().any(|g| g.image.is_some())
                            != extended.is_some_and(|f| f.id == 33)
                            || drawings
                                .iter()
                                .any(|g| !g.valid() || extended.is_none() && !g.legacy())
                        {
                            return Err(FormatError::Invalid("Invalid sheet artwork".into()));
                        }
                        drawings
                    },
                    text_variables: read_appearance(row, 32)?,
                    notes: {
                        let ext = row.fields.iter().find(|f| f.id == 31);
                        if ext.is_some_and(|f| !f.required || row.fields.iter().any(|x| x.id == 24))
                            || row.fields.iter().any(|x| x.id == 32 && !x.required)
                        {
                            return Err(FormatError::Invalid(
                                "Extended sheet text must be required and unique".into(),
                            ));
                        }
                        let notes: Vec<eda_model::schematic::SymbolText> =
                            read_appearance(row, if ext.is_some() { 31 } else { 24 })?;
                        if notes
                            .iter()
                            .any(|t| !t.valid() || ext.is_none() && t.sheet.is_some())
                        {
                            return Err(FormatError::Invalid("Invalid sheet text".into()));
                        }
                        notes
                    },
                    buses: read_appearance(row, 23)?,
                    directives: read_appearance(row, 30)?,
                    masks: read_appearance(row, 28)?,
                    pairs: read_appearance(row, 22)?,
                    net_colors: read_appearance(row, 21)?,
                    port_label_links: read_optional_bool(row, 26)?.unwrap_or(false),
                    auto_net_names: read_optional_bool(row, 20)?.unwrap_or(false),
                    file: read_optional_uuid(row, 19)?.map(|id| (id, doc.revision)),
                    symbols: vec![],
                    ports: vec![],
                    page,
                    id: row.id,
                    name: read_text(row, 1)?,
                    width,
                    height,
                    snap_grid_native,
                    visible_grid: read_optional_bool(row, 5)?.unwrap_or_else(default_visible_grid),
                });
            }
            2 => model.components.push(Component {
                part_options: {
                    let mut options = row.fields.iter().filter(|f| (11..=15).contains(&f.id));
                    let first = options.next();
                    if options.next().is_some() {
                        return Err(FormatError::Invalid("duplicate component options".into()));
                    }
                    let opts: eda_model::schematic::PartOptions = first
                        .map(|f| get(row, f.id, 5))
                        .transpose()?
                        .map(serde_json::from_slice)
                        .transpose()
                        .map_err(|e| FormatError::Invalid(e.to_string()))?
                        .unwrap_or_default();
                    if opts.jumper || !opts.pin_connections.absent() {
                        if !first.is_some_and(|f| f.required && f.id == 15) {
                            return Err(FormatError::Invalid(
                                "connection options require field 15".into(),
                            ));
                        }
                    } else if !opts.pin_assignments.is_empty()
                        && !first.is_some_and(|f| f.required && f.id == 14)
                    {
                        return Err(FormatError::Invalid(
                            "pin assignments require component field 14".into(),
                        ));
                    }
                    opts
                },
                package_id: read_optional_uuid(row, 10)?,
                id: row.id,
                symbol_id: read_uuid(row, 1)?,
                position: point(row, 2, 3)?,
                rotation: read_small(row, 4)?,
                mirrored: read_optional_bool(row, 9)?.unwrap_or(false),
                designator: read_text(row, 5)?,
                value: read_text(row, 6)?,
                footprint_id: read_optional_uuid(row, 7)?,
                sheet_id: read_uuid(row, 8)?,
            }),
            3 => model.wires.push(Wire {
                width_um: {
                    let w: Option<u16> = read_appearance(row, 4)?;
                    if w.is_some_and(|x| !(10..=5000).contains(&x)) {
                        return Err(FormatError::Invalid("wire width".into()));
                    }
                    w
                },
                color: read_appearance(row, 3)?,
                id: row.id,
                vertices: read_points(row, 1)?,
                sheet_id: read_uuid(row, 2)?,
            }),
            4 => model.junctions.push(Junction {
                id: row.id,
                position: point(row, 1, 2)?,
                sheet_id: read_uuid(row, 3)?,
            }),
            5 => model.labels.push(NetLabel {
                style: {
                    let style: eda_model::schematic::LabelStyle = read_appearance(row, 8)?;
                    if !style.valid() {
                        return Err(FormatError::Invalid("label appearance".into()));
                    }
                    style
                },
                color: read_appearance(row, 7)?,
                power: optional(row, 6, 5)?
                    .map(|b| {
                        if b.first() == Some(&b'[') {
                            serde_json::from_slice::<[eda_model::schematic::PowerPort; 1]>(b)
                                .map(|[p]| p)
                        } else {
                            serde_json::from_slice(b)
                        }
                    })
                    .transpose()
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
                global: read_optional_bool(row, 5)?.unwrap_or(false),
                id: row.id,
                name: read_text(row, 1)?,
                position: point(row, 2, 3)?,
                sheet_id: read_uuid(row, 4)?,
            }),
            6 => model.bindings.push(PinBinding {
                id: row.id,
                component_id: read_uuid(row, 1)?,
                symbol_pin_id: read_uuid(row, 2)?,
                footprint_pad_id: read_uuid(row, 3)?,
            }),
            7..=9 => {} // Resolve owners after all sheets have been read.
            _ if row.required => {
                return Err(FormatError::Invalid(format!(
                    "unsupported schematic record {}",
                    row.tag
                )));
            }
            _ => {}
        }
    }
    for row in stream(doc, "Main")?.iter().filter(|r| r.tag == 7) {
        let parent = read_uuid(row, 1)?;
        let sheet = model
            .sheets
            .iter_mut()
            .find(|s| s.id == parent)
            .ok_or_else(|| FormatError::Invalid("sheet symbol owner".into()))?;
        sheet.symbols.push(SheetSymbol {
            annotations: optional(row, 8, 5)?
                .map(serde_json::from_slice)
                .transpose()
                .map_err(|e| FormatError::Invalid(e.to_string()))?
                .unwrap_or_default(),
            channel: optional(row, 7, 5)?
                .map(|_| read_text(row, 7))
                .transpose()?,
            id: row.id,
            child: read_uuid(row, 2)?,
            size: match (read_optional_number(row, 5)?, read_optional_number(row, 6)?) {
                (None, None) => None,
                (Some(x), Some(y)) if x > 0 && y > 0 => Some(Point::new(x, y)),
                _ => return Err(FormatError::Invalid("sheet symbol dimensions".into())),
            },
            position: point(row, 3, 4)?,
            entries: vec![],
        });
    }
    for row in stream(doc, "Main")?
        .iter()
        .filter(|r| matches!(r.tag, 8 | 9))
    {
        let owner = read_uuid(row, 1)?;
        let terms = if row.tag == 8 {
            model
                .sheets
                .iter_mut()
                .flat_map(|p| &mut p.symbols)
                .find(|sym| sym.id == owner)
                .map(|s| &mut s.entries)
        } else {
            model
                .sheets
                .iter_mut()
                .find(|s| s.id == owner)
                .map(|s| &mut s.ports)
        }
        .ok_or_else(|| FormatError::Invalid("terminal owner".into()))?;
        let kind = read_small(row, 5)?;
        let off_sheet = row.tag == 9 && kind & 4 != 0;
        let io = match if off_sheet { kind ^ 4 } else { kind } {
            0 => PortDirection::Unspecified,
            1 => PortDirection::Input,
            2 => PortDirection::Output,
            3 => PortDirection::Bidirectional,
            _ => return Err(FormatError::Invalid("terminal I/O type".into())),
        };
        terms.push(SheetTerminal {
            off_sheet,
            hidden_reference: row.fields.iter().any(|f| f.id == 8) && read_small(row, 8)? == 1,
            length: match read_optional_number(row, 7)? {
                Some(n) if row.tag != 9 || n <= 0 => {
                    return Err(FormatError::Invalid("port length".into()));
                }
                value => value,
            },
            facing: if row.fields.iter().any(|f| f.id == 6) {
                use eda_model::schematic::PortFacing::*;
                match read_small(row, 6)? {
                    0 => Auto,
                    1 => Right,
                    2 => Down,
                    3 => Left,
                    4 => Up,
                    _ => return Err(FormatError::Invalid("port facing".into())),
                }
            } else {
                Default::default()
            },
            id: row.id,
            position: point(row, 2, 3)?,
            name: read_text(row, 4)?,
            io,
        });
    }
    eda_model::schematic::validate_images(model.sheets.iter().flat_map(|s| &s.graphics))
        .map_err(|e| FormatError::Invalid(format!("{e:#}")))?;
    Ok(model)
}

fn electrical_code(value: ElectricalType) -> u16 {
    match value {
        ElectricalType::Bidirectional => 7,
        ElectricalType::Input => 1,
        ElectricalType::Output => 2,
        ElectricalType::Passive => 3,
        ElectricalType::PowerInput => 4,
        ElectricalType::PowerOutput => 5,
        ElectricalType::NoConnect => 6,
        ElectricalType::OpenCollector => 8,
        ElectricalType::OpenEmitter => 9,
        ElectricalType::TriState => 10,
        ElectricalType::Free => 11,
        ElectricalType::Unspecified => 12,
    }
}
fn electrical_from_code(value: u16) -> Result<ElectricalType, FormatError> {
    match value {
        7 => Ok(ElectricalType::Bidirectional),
        1 => Ok(ElectricalType::Input),
        2 => Ok(ElectricalType::Output),
        3 => Ok(ElectricalType::Passive),
        4 => Ok(ElectricalType::PowerInput),
        5 => Ok(ElectricalType::PowerOutput),
        6 => Ok(ElectricalType::NoConnect),
        8 => Ok(ElectricalType::OpenCollector),
        9 => Ok(ElectricalType::OpenEmitter),
        10 => Ok(ElectricalType::TriState),
        11 => Ok(ElectricalType::Free),
        12 => Ok(ElectricalType::Unspecified),
        _ => Err(FormatError::Invalid("pin electrical type".into())),
    }
}

use eda_model::symbol_view::Options as SymbolOptions;
fn symbol_field(id: u16, options: SymbolOptions) -> Result<Field, FormatError> {
    options.validate().map_err(FormatError::Invalid)?;
    Ok(text(
        id,
        &serde_json::to_string(&options).map_err(|e| FormatError::Invalid(e.to_string()))?,
    ))
}
fn symbol_options(row: &Record, id: u16) -> Result<SymbolOptions, FormatError> {
    let options: SymbolOptions = serde_json::from_str(&read_text(row, id)?)
        .map_err(|e| FormatError::Invalid(e.to_string()))?;
    options.validate().map_err(FormatError::Invalid)?;
    Ok(options)
}

/// A local authoring session cannot update opaque data safely (including
/// unknown properties inside otherwise supported embedded JSON).
pub fn editable_symbols(doc: &NativeDocument) -> Result<SymbolLibrary, FormatError> {
    let lib = decode_symbols(doc)?;
    let mut ids = std::collections::HashSet::from([doc.id]);
    if doc.id.is_nil()
        || lib.symbols.is_empty()
        || doc
            .streams
            .values()
            .flatten()
            .any(|r| r.tag != 25 && (r.id.is_nil() || !ids.insert(r.id)))
        || encode_symbols(&lib)? != *doc
    {
        return Err(FormatError::Invalid(
            "Empty, invalid or unsupported symbol library. Use an unmodified native library."
                .into(),
        ));
    }
    Ok(lib)
}
fn validate_references(origin: &eda_model::schematic::ImportOrigin) -> Result<(), FormatError> {
    let mut total = 0;
    for link in &origin.references.links {
        total += link.source.len();
        if total > 2 << 20 || link.name.is_empty() {
            return Err(FormatError::Invalid(
                "Invalid or excessive source attachments".into(),
            ));
        }
        if !link.source.is_empty() {
            crate::spice::decode(&link.source)?;
        }
    }
    Ok(())
}

fn validate_spice(models: &[eda_model::schematic::SpiceAsset]) -> Result<(), FormatError> {
    if models.len() > 64 || models.iter().map(|m| m.contents.len()).sum::<usize>() > 2 * 1024 * 1024
    {
        return Err(FormatError::Invalid(
            "SPICE library exceeds 64 definitions or 2 MiB per part".into(),
        ));
    }
    for model in models {
        crate::spice::original_bytes(model)?;
    }
    Ok(())
}

pub fn encode_symbols(model: &SymbolLibrary) -> Result<NativeDocument, FormatError> {
    let mut doc = NativeDocument::new(3, model.id)?;
    doc.revision = model.revision;
    if let Some(view) = model.view {
        stream_mut(&mut doc, "Symbols/Data").push(record(
            25,
            model.id,
            vec![symbol_field(1, view)?],
        ));
    }
    for group in &model.solutions {
        let json = serde_json::to_string(group).map_err(|e| FormatError::Invalid(e.to_string()))?;
        stream_mut(&mut doc, "Symbols/Data").push(record(24, group.id, vec![text(1, &json)]));
    }
    for part in &model.catalog_parts {
        let json = serde_json::to_string(part).map_err(|e| FormatError::Invalid(e.to_string()))?;
        stream_mut(&mut doc, "Symbols/Data").push(record(23, part.id, vec![text(1, &json)]));
    }
    for symbol in &model.symbols {
        let mut fields = vec![text(1, &symbol.name)];
        if !symbol.display.is_default() {
            fields.push(text(
                23,
                &serde_json::to_string(&symbol.display)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if let Some(view) = symbol.view {
            fields.push(symbol_field(22, view)?);
        }
        if let Some(groups) = model.swap_groups.get(&symbol.id) {
            fields.push(text(
                19,
                &serde_json::to_string(groups).map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if let Some(unit) = symbol.unit {
            fields.extend([
                uuid(10, unit.family),
                small(11, unit.number),
                small(12, unit.style),
            ]);
            if unit.locked_by_default {
                fields.push(boolean(13, true));
            }
        }
        if let Some(offset) = symbol.pin_name_offset {
            fields.push(number(9, offset));
        }
        if !symbol.annotations.is_empty() {
            let annotations = serde_json::to_string(&symbol.annotations)
                .map_err(|e| FormatError::Invalid(e.to_string()))?;
            let field = if symbol.annotations.iter().any(|t| t.styled()) {
                16
            } else {
                15
            };
            fields.push(text(field, &annotations));
        }
        for graphic in &symbol.artwork {
            stream_mut(&mut doc, "Graphics/Data").push(record(22, graphic.id, {
                let mut fields = vec![
                    uuid(1, symbol.id),
                    small(
                        2,
                        if !graphic.filled {
                            1
                        } else if eda_model::schematic::has_reflex_vertex(&graphic.vertices) {
                            3
                        } else {
                            2
                        },
                    ),
                    points(3, &graphic.vertices)?,
                    number(4, graphic.width),
                ];
                if !graphic.ink.is_default() {
                    appearance(&mut fields, 5, &graphic.ink)?;
                }
                fields
            }));
        }
        if let Some(origin) = &symbol.import {
            if !origin.bodies.is_empty() {
                let mut field = text(
                    18,
                    &serde_json::to_string(&origin.bodies)
                        .map_err(|e| FormatError::Invalid(e.to_string()))?,
                );
                field.required = false;
                fields.push(field);
            }
            validate_references(origin)?;
            validate_spice(&origin.spice_models)?;
            if !origin.spice_models.is_empty() {
                let mut field = text(
                    17,
                    &serde_json::to_string(&origin.spice_models)
                        .map_err(|e| FormatError::Invalid(e.to_string()))?,
                );
                field.required = false;
                fields.push(field);
            }
            if !origin.references.is_empty() {
                appearance(&mut fields, 24, &origin.references)?;
            }
            if !origin.parameters.is_empty() {
                appearance(&mut fields, 20, &origin.parameters)?;
            }
            if !origin.datasheet_pdf.is_empty() {
                fields.push(field(21, 9, origin.datasheet_pdf.clone()));
            }
            if let Some(notice) = &origin.source_notice {
                let mut field = text(14, notice);
                field.required = false;
                fields.push(field);
            }
            if let Some(model) = &origin.step_model {
                fields.push(text(
                    8,
                    &serde_json::to_string(model)
                        .map_err(|e| FormatError::Invalid(e.to_string()))?,
                ));
            }
            if !origin.alternate_footprint_ids.is_empty() {
                fields.push(uuids(7, &origin.alternate_footprint_ids)?);
            }
            fields.extend([
                text(2, &origin.provider),
                text(3, &origin.device_key),
                text(4, &origin.revision),
                text(5, &origin.prefix),
                uuid(6, origin.footprint_id),
            ]);
        }
        stream_mut(&mut doc, "Symbols/Data").push(record(20, symbol.id, fields));
        for pin in &symbol.pins {
            let mut fields = vec![
                uuid(1, symbol.id),
                text(2, &pin.number),
                text(3, &pin.name),
                small(4, electrical_code(pin.electrical_type)),
                number(5, pin.position.x),
                number(6, pin.position.y),
                boolean(7, pin.required),
            ];
            if !pin.valid_lead() {
                return Err(FormatError::Invalid("invalid pin lead".into()));
            }
            if let Some(v) = pin.lead {
                let mut lead = text(
                    13,
                    &serde_json::to_string(&v).map_err(|e| FormatError::Invalid(e.to_string()))?,
                );
                lead.required = false;
                fields.push(lead);
            }
            if !pin.additional_pad_numbers.is_empty() {
                fields.push(text(
                    12,
                    &serde_json::to_string(&pin.additional_pad_numbers)
                        .map_err(|e| FormatError::Invalid(e.to_string()))?,
                ));
            }
            if pin.shared {
                fields.push(boolean(11, true));
            }
            if let Some(net) = &pin.hidden_net {
                fields.push(text(10, net));
            }
            if let Some(bubble) = &pin.inversion {
                fields.push(text(
                    9,
                    &serde_json::to_string(bubble)
                        .map_err(|e| FormatError::Invalid(e.to_string()))?,
                ));
            }
            if pin.hidden {
                fields.push(boolean(8, true));
            }
            stream_mut(&mut doc, "Pins/Data").push(record(21, pin.id, fields));
        }
    }
    Ok(doc)
}

pub fn decode_symbols(doc: &NativeDocument) -> Result<SymbolLibrary, FormatError> {
    validate_supported(doc)?;
    if doc.kind != 3 {
        return Err(FormatError::Invalid("symbol library kind".into()));
    }
    let mut swap_groups = std::collections::BTreeMap::new();
    let mut symbols: Vec<Symbol> = stream(doc, "Symbols/Data")?
        .iter()
        .filter(|row| row.tag == 20)
        .map(|row| {
            if let Some(bytes) = optional(row, 19, 5)? {
                swap_groups.insert(row.id, library_json(bytes)?);
            }
            let annotations = match (optional(row, 15, 5)?, optional(row, 16, 5)?) {
                (Some(_), Some(_)) => {
                    return Err(FormatError::Invalid(
                        "duplicate symbol annotation fields".into(),
                    ));
                }
                (plain, styled) => plain.or(styled),
            };
            Ok(Symbol {
                display: optional(row, 23, 5)?
                    .map(library_json)
                    .transpose()?
                    .unwrap_or_default(),
                view: optional(row, 22, 5)?
                    .map(|_| symbol_options(row, 22))
                    .transpose()?,
                unit: read_optional_uuid(row, 10)?
                    .map(|family| {
                        Ok::<_, FormatError>(eda_model::schematic::SymbolUnit {
                            family,
                            number: read_small(row, 11)?,
                            style: read_small(row, 12)?,
                            locked_by_default: optional(row, 13, 1)?.is_some_and(|b| b == [1]),
                        })
                    })
                    .transpose()?,
                pin_name_offset: read_optional_number(row, 9)?,
                artwork: vec![],
                annotations: annotations
                    .map(library_json)
                    .transpose()?
                    .unwrap_or_default(),
                import: if row.fields.iter().any(|f| (2..=6).contains(&f.id)) {
                    Some(eda_model::schematic::ImportOrigin {
                        references: optional(row, 24, 5)?
                            .map(library_json)
                            .transpose()?
                            .unwrap_or_default(),
                        parameters: optional(row, 20, 5)?
                            .map(library_json)
                            .transpose()?
                            .unwrap_or_default(),
                        datasheet_pdf: optional(row, 21, 9)?.unwrap_or_default().to_vec(),
                        bodies: optional(row, 18, 5)?
                            .map(library_json)
                            .transpose()?
                            .unwrap_or_default(),
                        spice_models: optional(row, 17, 5)?
                            .map(library_json)
                            .transpose()?
                            .unwrap_or_default(),
                        source_notice: row
                            .fields
                            .iter()
                            .any(|f| f.id == 14)
                            .then(|| read_text(row, 14))
                            .transpose()?,
                        step_model: optional(row, 8, 5)?.map(library_json).transpose()?,
                        alternate_footprint_ids: if row.fields.iter().any(|f| f.id == 7) {
                            read_uuids(row, 7)?
                        } else {
                            vec![]
                        },
                        provider: read_text(row, 2)?,
                        device_key: read_text(row, 3)?,
                        revision: read_text(row, 4)?,
                        prefix: read_text(row, 5)?,
                        footprint_id: read_uuid(row, 6)?,
                    })
                } else {
                    None
                },
                id: row.id,
                name: read_text(row, 1)?,
                pins: vec![],
            })
        })
        .collect::<Result<_, FormatError>>()?;
    for symbol in &symbols {
        if let Some(origin) = &symbol.import {
            validate_references(origin)?;
            validate_spice(&origin.spice_models)?;
        }
    }
    let by_id: HashMap<Id, usize> = symbols
        .iter()
        .enumerate()
        .map(|(index, symbol)| (symbol.id, index))
        .collect();
    for row in stream(doc, "Graphics/Data")?.iter().filter(|r| r.tag == 22) {
        let owner = read_uuid(row, 1)?;
        let index = by_id
            .get(&owner)
            .ok_or_else(|| FormatError::Invalid("orphan symbol graphic".into()))?;
        let filled = match read_small(row, 2)? {
            1 => false,
            2 | 3 => true,
            _ => return Err(FormatError::Invalid("symbol graphic kind".into())),
        };
        symbols[*index]
            .artwork
            .push(eda_model::schematic::SymbolStroke {
                ink: optional(row, 5, 5)?
                    .map(library_json)
                    .transpose()?
                    .unwrap_or_default(),
                id: row.id,
                vertices: read_points(row, 3)?,
                width: read_number(row, 4)?,
                filled,
            });
    }
    for row in stream(doc, "Pins/Data")? {
        if row.tag != 21 {
            continue;
        }
        let owner = read_uuid(row, 1)?;
        let index = by_id
            .get(&owner)
            .ok_or_else(|| FormatError::Invalid("orphan symbol pin".into()))?;
        symbols[*index].pins.push(Pin {
            lead: optional(row, 13, 5)?.map(library_json).transpose()?,
            additional_pad_numbers: optional(row, 12, 5)?
                .map(library_json)
                .transpose()?
                .unwrap_or_default(),
            shared: optional(row, 11, 1)?.is_some_and(|b| b == [1]),
            hidden_net: optional(row, 10, 5)?
                .map(|_| read_text(row, 10))
                .transpose()?,
            inversion: optional(row, 9, 5)?.map(library_json).transpose()?,
            hidden: optional(row, 8, 1)?.is_some_and(|b| b == [1]),
            id: row.id,
            number: read_text(row, 2)?,
            name: read_text(row, 3)?,
            electrical_type: electrical_from_code(read_small(row, 4)?)?,
            position: point(row, 5, 6)?,
            required: read_bool(row, 7)?,
        });
    }
    if symbols
        .iter()
        .flat_map(|s| &s.pins)
        .any(|pin| !pin.valid_lead())
    {
        return Err(FormatError::Invalid("invalid pin lead".into()));
    }
    let mut catalog_parts = Vec::new();
    for row in stream(doc, "Symbols/Data")?.iter().filter(|r| r.tag == 23) {
        let part: eda_model::schematic::CatalogPart = library_json(read_text(row, 1)?.as_bytes())?;
        if part.id != row.id {
            return Err(FormatError::Invalid(
                "catalog part identity mismatch".into(),
            ));
        }
        catalog_parts.push(part);
    }
    let mut solutions = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for row in stream(doc, "Symbols/Data")?.iter().filter(|r| r.tag == 24) {
        let group: eda_model::sourcing::Solutions = library_json(read_text(row, 1)?.as_bytes())?;
        if group.id != row.id || !seen.insert(group.id) {
            return Err(FormatError::Invalid("Invalid solution identity".into()));
        }
        solutions.push(group);
    }
    let mut options = stream(doc, "Symbols/Data")?.iter().filter(|r| r.tag == 25);
    let view = if let Some(r) = options.next() {
        if r.id != doc.id || options.next().is_some() {
            return Err(FormatError::Invalid("Invalid library options owner".into()));
        }
        Some(symbol_options(r, 1)?)
    } else {
        None
    };
    Ok(SymbolLibrary {
        view,
        solutions,
        swap_groups,
        catalog_parts,
        id: doc.id,
        revision: doc.revision,
        symbols,
    })
}

fn validate_library(lib: &FootprintLibrary) -> Result<(), FormatError> {
    lib.validate_views().map_err(FormatError::Invalid)?;
    if lib
        .footprints
        .iter()
        .flat_map(|f| &f.details.dimensions)
        .any(|p| {
            !p.valid()
                || p.mark
                    .as_ref()
                    .is_none_or(|m| m.owner.is_some() || m.source_layer.is_empty())
                || p.references != [None; 2]
        })
    {
        return Err(FormatError::Invalid("Invalid footprint dimension".into()));
    }

    if lib.footprints.iter().any(|f| {
        f.details
            .jumpers
            .iter()
            .any(|(id, n)| *n > 1000 || !f.pads.iter().any(|p| p.id == *id))
    }) {
        return Err(FormatError::Invalid(
            "Invalid footprint jumper ID or land reference".into(),
        ));
    }
    if lib
        .footprints
        .iter()
        .flat_map(|f| &f.details.captions)
        .any(|p| !p.valid() || p.caption.as_ref().is_none_or(|c| c.owner.is_some()))
    {
        return Err(FormatError::Invalid("Invalid footprint text".into()));
    }
    if let Some(f) = lib.footprints.iter().find(|f| !f.valid_process_geometry()) {
        return Err(FormatError::Invalid(format!(
            "Check slots, copper references and process geometry in {}",
            f.name
        )));
    }
    Ok(())
}

// Nested JSON is rewritten as a unit. Outer optional-field preservation cannot
// rescue keys ignored by serde. Allow older records to omit newer defaults.
fn library_json<T: serde::de::DeserializeOwned + serde::Serialize>(
    bytes: &[u8],
) -> Result<T, FormatError> {
    fn retained(source: &serde_json::Value, encoded: &serde_json::Value) -> bool {
        use serde_json::Value;
        match (source, encoded) {
            (Value::Object(a), Value::Object(b)) => a
                .iter()
                .all(|(k, v)| b.get(k).is_some_and(|w| retained(v, w))),
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| retained(x, y))
            }
            _ => source == encoded,
        }
    }
    let invalid = |e: serde_json::Error| FormatError::Invalid(e.to_string());
    let value: T = serde_json::from_slice(bytes).map_err(invalid)?;
    let encoded = serde_json::to_vec(&value).map_err(invalid)?;
    if bytes != encoded
        && !retained(
            &serde_json::from_slice(bytes).map_err(invalid)?,
            &serde_json::from_slice(&encoded).map_err(invalid)?,
        )
    {
        return Err(FormatError::Invalid(
            "Unsupported nested library data. Open with a compatible version.".into(),
        ));
    }
    Ok(value)
}

pub fn encode_footprints(model: &FootprintLibrary) -> Result<NativeDocument, FormatError> {
    let mut doc = NativeDocument::new(4, model.id)?;
    doc.revision = model.revision;
    validate_library(model)?;
    if let Some(v) = &model.profile {
        stream_mut(&mut doc, "Footprints/Data").push(record(
            33,
            model.id,
            vec![text(
                1,
                &serde_json::to_string(v).map_err(|e| FormatError::Invalid(e.to_string()))?,
            )],
        ));
    }
    for footprint in &model.footprints {
        let mut fields = vec![text(1, &footprint.name)];
        if footprint.details.allow_soldermask_bridges
            || footprint.details.exclude_from_bom
            || footprint.details.zone_connect.is_some()
        {
            fields.push(process_field(8, &footprint.details)?);
        } else if !footprint.details.is_empty() {
            fields.push(text(
                7,
                &serde_json::to_string(&footprint.details)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !footprint.mask_artwork.is_empty() {
            fields.push(text(
                6,
                &serde_json::to_string(&footprint.mask_artwork)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !footprint.paste_artwork.is_empty() {
            fields.push(text(
                5,
                &serde_json::to_string(&footprint.paste_artwork)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !footprint.keepouts.is_empty() {
            fields.push(text(
                4,
                &serde_json::to_string(&footprint.keepouts)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !footprint.holes.is_empty() {
            fields.push(text(
                3,
                &serde_json::to_string(&footprint.holes)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !footprint.process_windows.is_empty() {
            fields.push(text(
                2,
                &serde_json::to_string(&footprint.process_windows)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        stream_mut(&mut doc, "Footprints/Data").push(record(30, footprint.id, fields));
        for line in &footprint.legend {
            let mut fields = vec![
                uuid(1, footprint.id),
                number(2, line.width),
                points(3, &line.vertices)?,
            ];
            if line.bottom {
                fields.push(boolean(4, true));
            }
            stream_mut(&mut doc, "Graphics/Data").push(record(32, line.id, fields));
        }
        for pad in &footprint.pads {
            let mut fields = vec![
                uuid(1, footprint.id),
                text(2, &pad.number),
                number(3, pad.position.x),
                number(4, pad.position.y),
                number(5, pad.width),
                number(6, pad.height),
                number(7, pad.drill),
                unsigned(8, pad.layer_mask),
                small(
                    9,
                    match pad.shape {
                        PadShape::Rectangle => 1,
                        PadShape::Circle => 2,
                        PadShape::RoundedRectangle => 3,
                        PadShape::Obround => 4,
                    },
                ),
            ];
            if let Some(v) = &pad.custom {
                fields.push(process_field(22, v)?);
            }
            if pad.source_tenting != Default::default() {
                fields.push(process_field(20, &pad.source_tenting)?);
            }
            if pad.mask_side != Default::default() {
                fields.push(process_field(21, &pad.mask_side)?);
            }
            if !pad.frame.is_default() {
                fields.push(text(
                    19,
                    &serde_json::to_string(&pad.frame)
                        .map_err(|e| FormatError::Invalid(e.to_string()))?,
                ));
            }
            if let Some(value) = pad.package_um {
                fields.push(number(18, i64::from(value)));
            }
            if let Some(value) = pad.clearance {
                fields.push(number(17, value));
            }
            if let Some(x) = pad.paste_expansion {
                fields.push(number(14, x));
            }
            if !pad.zone_rules.empty() {
                fields.push(process_field(23, &pad.zone_rules)?);
            }
            if let Some(z) = pad.zone_connect {
                fields.push(small(15, z));
            }
            if let Some(a) = &pad.thermal_angle {
                fields.push(text(16, a));
            }
            if let Some(r) = pad.corner_radius {
                fields.push(number(11, r));
            }
            if pad.footprint_only {
                fields.push(boolean(13, true));
            }
            if let Some(process) = pad.process {
                fields.push(text(
                    12,
                    &serde_json::to_string(&process)
                        .map_err(|e| FormatError::Invalid(e.to_string()))?,
                ));
            }
            if let Some(margin) = pad.mask_expansion {
                fields.push(number(10, margin));
            }
            stream_mut(&mut doc, "Pads/Data").push(record(31, pad.id, fields));
        }
    }
    Ok(doc)
}

/// A local default must be fully understood. It cannot preserve opaque
/// extensions in the unrelated destination library.
pub fn decode_footprint_template(
    doc: &NativeDocument,
) -> Result<eda_model::footprint_view::Profile, FormatError> {
    let lib = decode_footprints(doc)?;
    let unsupported =
        || FormatError::Invalid("Invalid or unsupported footprint template extension".into());
    if doc.id.is_nil() || !doc.extra_streams.is_empty() {
        return Err(unsupported());
    }
    let mut ids = std::collections::HashSet::from([doc.id]);
    for (name, records) in &doc.streams {
        for r in records {
            let known = known_fields(doc.kind, name, r.tag).ok_or_else(unsupported)?;
            if (r.tag != 33 && (r.id.is_nil() || !ids.insert(r.id)))
                || r.fields.iter().any(|f| !known.contains(&f.id))
            {
                return Err(unsupported());
            }
        }
    }
    lib.profile.ok_or_else(|| {
        FormatError::Invalid(
            "No library default. Open the library and use current settings as library default."
                .into(),
        )
    })
}

pub fn decode_footprints(doc: &NativeDocument) -> Result<FootprintLibrary, FormatError> {
    validate_supported(doc)?;
    if doc.kind != 4 {
        return Err(FormatError::Invalid("footprint library kind".into()));
    }
    let mut footprints: Vec<Footprint> = stream(doc, "Footprints/Data")?
        .iter()
        .filter(|row| row.tag == 30)
        .map(|row| {
            let process_windows: Vec<eda_model::schematic::ProcessWindow> = optional(row, 2, 5)?
                .map(library_json)
                .transpose()?
                .unwrap_or_default();
            if process_windows.iter().any(|w| !w.valid()) {
                return Err(FormatError::Invalid(
                    "invalid footprint stencil window".into(),
                ));
            }
            Ok(Footprint {
                details: match (process_value(row, 8)?, optional(row, 7, 5)?) {
                    (Some(_), Some(_)) => {
                        return Err(FormatError::Invalid(
                            "duplicate footprint detail records".into(),
                        ));
                    }
                    (Some(d), None) => d,
                    (None, old) => old.map(library_json).transpose()?.unwrap_or_default(),
                },
                mask_artwork: optional(row, 6, 5)?
                    .map(library_json)
                    .transpose()?
                    .unwrap_or_default(),
                paste_artwork: optional(row, 5, 5)?
                    .map(library_json)
                    .transpose()?
                    .unwrap_or_default(),
                keepouts: optional(row, 4, 5)?
                    .map(library_json)
                    .transpose()?
                    .unwrap_or_default(),
                holes: optional(row, 3, 5)?
                    .map(library_json)
                    .transpose()?
                    .unwrap_or_default(),
                process_windows,
                legend: vec![],
                id: row.id,
                name: read_text(row, 1)?,
                pads: vec![],
            })
        })
        .collect::<Result<_, FormatError>>()?;
    let by_id: HashMap<Id, usize> = footprints
        .iter()
        .enumerate()
        .map(|(index, footprint)| (footprint.id, index))
        .collect();
    for row in stream(doc, "Graphics/Data")?.iter().filter(|r| r.tag == 32) {
        let owner = read_uuid(row, 1)?;
        let index = by_id
            .get(&owner)
            .ok_or_else(|| FormatError::Invalid("orphan footprint legend".into()))?;
        footprints[*index]
            .legend
            .push(eda_model::schematic::LegendLine {
                bottom: optional(row, 4, 1)?.is_some_and(|b| b == [1]),
                id: row.id,
                width: read_number(row, 2)?,
                vertices: read_points(row, 3)?,
            });
    }
    for row in stream(doc, "Pads/Data")? {
        if row.tag != 31 {
            continue;
        }
        let owner = read_uuid(row, 1)?;
        let index = by_id
            .get(&owner)
            .ok_or_else(|| FormatError::Invalid("orphan footprint pad".into()))?;
        let shape = match read_small(row, 9)? {
            1 => PadShape::Rectangle,
            2 => PadShape::Circle,
            3 => PadShape::RoundedRectangle,
            4 => PadShape::Obround,
            _ => return Err(FormatError::Invalid("pad shape".into())),
        };
        footprints[*index].pads.push(FootprintPad {
            custom: process_value(row, 22)?,
            mask_side: process_value(row, 21)?,
            source_tenting: process_value(row, 20)?,
            frame: optional(row, 19, 5)?
                .map(library_json)
                .transpose()?
                .unwrap_or_default(),
            package_um: read_optional_number(row, 18)?
                .map(u32::try_from)
                .transpose()
                .map_err(|_| FormatError::Invalid("pad package length".into()))?,
            clearance: read_optional_number(row, 17)?,
            paste_expansion: read_optional_number(row, 14)?,
            zone_rules: process_value(row, 23)?.unwrap_or_default(),
            zone_connect: optional(row, 15, 6)?
                .map(|_| read_small(row, 15))
                .transpose()?,
            thermal_angle: optional(row, 16, 5)?
                .map(|_| read_text(row, 16))
                .transpose()?,
            footprint_only: optional(row, 13, 1)?.is_some_and(|b| b == [1]),
            corner_radius: read_optional_number(row, 11)?,
            process: optional(row, 12, 5)?.map(library_json).transpose()?,
            mask_expansion: read_optional_number(row, 10)?,
            id: row.id,
            number: read_text(row, 2)?,
            position: point(row, 3, 4)?,
            width: read_number(row, 5)?,
            height: read_number(row, 6)?,
            drill: read_number(row, 7)?,
            layer_mask: read_unsigned(row, 8)?,
            shape,
        });
    }
    let mut headers = stream(doc, "Footprints/Data")?
        .iter()
        .filter(|r| r.tag == 33);
    let profile = if let Some(r) = headers.next() {
        if r.id != doc.id || headers.next().is_some() || r.fields.len() != 1 {
            return Err(FormatError::Invalid(
                "Invalid library layer settings".into(),
            ));
        }
        Some(
            serde_json::from_str(&read_text(r, 1)?)
                .map_err(|e| FormatError::Invalid(e.to_string()))?,
        )
    } else {
        None
    };
    let lib = FootprintLibrary {
        profile,
        id: doc.id,
        revision: doc.revision,
        footprints,
    };
    validate_library(&lib)?;
    Ok(lib)
}

fn layer_code(value: Layer) -> u16 {
    match value {
        Layer::TopCopper => 1,
        Layer::BottomCopper => 2,
        Layer::TopSilkscreen => 3,
        Layer::BottomSilkscreen => 4,
        Layer::Outline => 5,
        Layer::Inner(n) => 100 + n as u16,
    }
}
fn layer_from_code(value: u16) -> Result<Layer, FormatError> {
    match value {
        1 => Ok(Layer::TopCopper),
        2 => Ok(Layer::BottomCopper),
        3 => Ok(Layer::TopSilkscreen),
        4 => Ok(Layer::BottomSilkscreen),
        5 => Ok(Layer::Outline),
        101..=162 => Ok(Layer::Inner((value - 100) as u8)),
        _ => Err(FormatError::Invalid("layer".into())),
    }
}

fn encode_faces(fields: &mut Vec<Field>, faces: [bool; 2]) {
    for (field, enabled) in [4, 5].into_iter().zip(faces) {
        if enabled {
            fields.push(boolean(field, true));
        }
    }
}
fn decode_faces(row: &Record) -> Result<[bool; 2], FormatError> {
    Ok([
        read_optional_bool(row, 4)?.unwrap_or_default(),
        read_optional_bool(row, 5)?.unwrap_or_default(),
    ])
}
fn validate_synced(p: &Pcb) -> Result<(), FormatError> {
    if !p.valid_patterns() {
        return Err(FormatError::Invalid(
            "Stale tuning pattern ownership".into(),
        ));
    }
    if p.vias.iter().any(|v| {
        (0..2).any(|i| v.protection.inherit_tenting[i] && v.tented[i] != p.board.via_tenting[i])
    }) {
        return Err(FormatError::Invalid(
            "Inherited via tenting disagrees with board".into(),
        ));
    }
    if p.applied_constraints.iter().any(|c| {
        c.rule_id == eda_model::requirements::GROUP
            || matches!(c.scope_kind.as_str(), "class" | "source_net")
    }) {
        eda_model::requirements::validate(&p.applied_constraints, Some(true), Some(p), None)
            .map_err(FormatError::Invalid)?;
    }
    Ok(())
}
fn extended_primitive(p: &eda_model::primitive::Primitive) -> bool {
    p.source_keepout
        || !p.profile.is_empty()
        || p.mark.is_some()
        || p.ink.curve.is_some()
        || p.caption.is_some()
        || (p.aperture() && p.rotation != 0)
        || !p.corner_radii.is_empty()
        || p.text_width != 0
        || p.references != [None; 2]
        || p.precision.is_some()
        || p.text_position.is_some()
        || p.units != Default::default()
        || p.axis != Default::default()
}

pub fn encode_pcb(model: &Pcb) -> Result<NativeDocument, FormatError> {
    model
        .validate_hatch_work()
        .map_err(|msg| FormatError::Invalid(msg.into()))?;
    validate_synced(model)?;
    let mut doc = NativeDocument::new(2, model.id)?;
    doc.revision = model.revision;
    if !model.valid_stack() {
        return Err(FormatError::Invalid("copper layer count".into()));
    }
    stream_mut(&mut doc, "Board/Data").push(record(40, model.board.id, {
        let mut fields = vec![points(1, &model.board.outline)?, small(2, 1)];
        model
            .board
            .routing
            .validate(model)
            .map_err(|e| FormatError::Invalid(e.into()))?;
        if !model.board.assembly.empty() {
            model
                .board
                .assembly
                .validate()
                .map_err(FormatError::Invalid)?;
            fields.push(process_field(31, &model.board.assembly)?);
        }
        if let Some(marks) = &model.board.location_marks {
            fields.push(process_field(29, marks)?);
        }
        if !model.board.land_policies.is_empty() {
            fields.push(process_field(28, &model.board.land_policies)?);
        }
        if !model.board.parameters.empty() {
            fields.push(process_field(23, &model.board.parameters)?);
        }
        if !model.board.drawings.empty() {
            fields.push(field(
                21,
                5,
                serde_json::to_vec(&model.board.drawings)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !model.board.drops.empty() {
            fields.push(field(
                if !model.board.drops.unresolved.is_empty()
                    || !model.board.drops.via_settings.is_empty()
                    || model
                        .board
                        .drops
                        .owners
                        .values()
                        .any(|o| o.imported.is_some() || o.shape.locked)
                {
                    26
                } else {
                    19
                },
                5,
                serde_json::to_vec(&model.board.drops)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !model.board.patterns.is_empty() {
            fields.push(process_field(27, &model.board.patterns)?);
        }
        if !model.board.timing.empty() {
            appearance(&mut fields, 14, &model.board.timing)?;
        }
        if !model.board.signals.empty() {
            appearance(&mut fields, 13, &model.board.signals)?;
        }
        if !model.board.placement.empty() {
            fields.push(field(
                12,
                5,
                serde_json::to_vec(&model.board.placement)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !model.board.routing.empty() {
            fields.push(field(
                11,
                5,
                serde_json::to_vec(&model.board.routing)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !model.board.stack_details.empty() {
            fields.push(field(
                17,
                5,
                serde_json::to_vec(&model.board.stack_details)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !model.board.stack.is_empty() {
            fields.push(field(
                10,
                5,
                serde_json::to_vec(&model.board.stack)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !model.valid_primitives() || !model.board.valid_profiles() {
            return Err(FormatError::Invalid("Invalid PCB primitive".into()));
        }
        if !model.board.primitives.is_empty() {
            // Legacy clients ignore aperture rotation and use inscribed slot
            // chords. Require a geometry-aware reader for these profiles.
            let extended = model
                .board
                .primitives
                .iter()
                .any(|p| p.kind == eda_model::primitive::Kind::Slot || extended_primitive(p));
            fields.push(field(
                if extended { 18 } else { 9 },
                5,
                serde_json::to_vec(&model.board.primitives)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if model.board.pours != Default::default() {
            // Older readers ignore extra JSON keys and would fabricate solid copper.
            let patterned = model
                .board
                .pours
                .polygons
                .iter()
                .any(|z| z.pattern.mode != eda_model::pcb::PourMode::Solid);
            fields.push(field(
                if model
                    .board
                    .pours
                    .polygons
                    .iter()
                    .any(|p| p.pattern.requires_links_field())
                {
                    30
                } else if model
                    .board
                    .pours
                    .polygons
                    .iter()
                    .any(|p| p.kicad.is_some() || p.locked)
                {
                    25
                } else if model
                    .board
                    .pours
                    .polygons
                    .iter()
                    .any(|z| z.same_net.is_some())
                {
                    20
                } else if model.board.pours.polygons.iter().any(|z| z.kicad_thermals) {
                    16
                } else if model.board.pours.polygons.iter().any(|z| {
                    !z.voids.is_empty()
                        || z.thermal_angle.is_some()
                        || z.surface.is_some()
                        || !z.relief.is_empty()
                }) {
                    15
                } else if patterned {
                    8
                } else {
                    3
                },
                5,
                serde_json::to_vec(&model.board.pours)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if model.board.allow_soldermask_bridges_in_footprints {
            fields.push(process_field(24, &true)?);
        }
        if model.board.via_process != Default::default() {
            fields.push(process_field(22, &model.board.via_process)?);
        }
        encode_faces(&mut fields, model.board.via_tenting);
        if !model.board.graphics.is_empty() {
            fields.push(field(
                7,
                5,
                serde_json::to_vec(&model.board.graphics)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if !model.board.legend.is_empty() {
            fields.push(field(
                6,
                5,
                serde_json::to_vec(&model.board.legend)
                    .map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        fields
    }));
    if !model.valid_fixed_copper() {
        return Err(FormatError::Invalid("invalid fixed copper".into()));
    }
    for item in &model.board.fixed_copper {
        let mut fields = vec![
            small(
                1,
                match item.kind {
                    CopperKind::Fill => 1,
                    CopperKind::Region => 2,
                    CopperKind::Teardrop => 3,
                },
            ),
            small(2, layer_code(item.layer)),
            points(3, &item.vertices)?,
            boolean(4, item.locked),
        ];
        if let Some(net) = item.net_id {
            fields.push(uuid(5, net));
        }
        stream_mut(&mut doc, "Board/Data").push(record(49, item.id, fields));
    }
    for hole in &model.board.mounting_holes {
        if hole.diameter <= 0 {
            return Err(FormatError::Invalid("mounting hole diameter".into()));
        }
        stream_mut(&mut doc, "Board/Data").push(record(48, hole.id, {
            let mut fields = vec![
                number(1, hole.position.x),
                number(2, hole.position.y),
                number(3, hole.diameter),
            ];
            encode_faces(&mut fields, hole.mask_open);
            fields
        }));
    }
    for component in &model.components {
        let mut fields = vec![
            uuid(1, component.source_component_id),
            uuid(2, component.footprint_id),
            number(3, component.position.x),
            number(4, component.position.y),
            write_angle(5, 21, component.rotation),
            small(6, u16::from(component.bottom)),
            text(7, &component.designator),
        ];
        if let Some(id) = &component.kicad_id {
            fields.push(text(18, id));
        }
        if let Some(refs) = &component.fab_references {
            fields.push(field(
                16,
                5,
                serde_json::to_vec(refs).map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if let Some(policy) = &component.placement {
            fields.push(process_field(24, policy)?);
        }
        if let Some(flags) = &component.standalone {
            fields.push(process_field(23, flags)?);
        }
        if let Some(hardware) = &component.hardware {
            fields.push(process_field(20, hardware)?);
        }
        if !component.connections.is_default() {
            fields.push(process_field(19, &component.connections)?);
        }
        if component.condensed {
            fields.push(boolean(17, true));
        }
        if let Some(enabled) = component.swap_enabled {
            fields.push(boolean(15, enabled));
        }
        if let Some(swap) = component.pending_gate_swap {
            fields.push(uuids(
                14,
                &[
                    swap.first,
                    swap.second,
                    swap.first_symbol,
                    swap.second_symbol,
                ],
            )?);
        }
        if let Some(style) = component.legend {
            if !style.valid() {
                return Err(FormatError::Invalid("designator style".into()));
            }
            fields.extend([
                number(8, style.offset.x),
                number(9, style.offset.y),
                write_angle(10, 22, style.rotation),
                number(11, style.height),
                number(12, style.stroke),
                boolean(13, style.visible),
            ]);
        }
        stream_mut(&mut doc, "Components/Data").push(record(41, component.id, fields));
    }
    for pad in &model.pads {
        let mut fields = vec![
            uuid(1, pad.component_id),
            uuid(2, pad.footprint_pad_id),
            text(3, &pad.number),
        ];
        if let Some(net) = pad.net_id {
            fields.push(uuid(4, net));
        }
        if pad.source_nc {
            fields.push(boolean(14, true));
        }
        for (field, value) in [(5, pad.mask_expansion), (6, pad.paste_expansion)] {
            if let Some(length) = value {
                fields.push(number(field, length));
            }
        }
        if pad.source_tenting != Default::default() {
            fields.push(process_field(13, &pad.source_tenting)?);
        }
        if let Some(faces) = &pad.faces {
            fields.push(text(
                12,
                &serde_json::to_string(faces).map_err(|e| FormatError::Invalid(e.to_string()))?,
            ));
        }
        if pad.assembly_accessible {
            fields.push(boolean(11, true));
        }
        for (i, assigned) in pad.testpoints.iter().enumerate() {
            if *assigned {
                fields.push(boolean(7 + i as u16, true));
            }
        }
        stream_mut(&mut doc, "Pads/Data").push(record(42, pad.id, fields));
    }
    for net in &model.nets {
        stream_mut(&mut doc, "Nets/Data").push(record(43, net.id, {
            let mut fields = vec![text(1, &net.name), uuids(2, &net.member_pad_ids)?];
            if let Some(c) = net.color {
                appearance(&mut fields, 3, &c)?;
            }
            if net.preserve_loops {
                fields.push(boolean(4, true));
            }
            fields
        }));
    }
    for track in &model.tracks {
        let mut fields = vec![
            uuid(1, track.net_id),
            small(2, layer_code(track.layer)),
            number(3, track.width),
            points(4, &track.vertices)?,
        ];
        if let Some(n) = track.width_nm {
            fields.push(number(6, n));
        }
        if track.locked {
            fields.push(boolean(5, true));
        }
        stream_mut(&mut doc, "Tracks/Data").push(record(44, track.id, fields));
    }
    for via in &model.vias {
        let mut fields = vec![
            uuid(1, via.net_id),
            number(2, via.position.x),
            number(3, via.position.y),
            number(4, via.diameter),
            number(5, via.drill),
            unsigned(6, via.layer_mask),
        ];
        if via.protection != Default::default() {
            fields.push(process_field(17, &via.protection)?);
        }
        for (field, tented) in [(7, via.tented[0]), (8, via.tented[1])] {
            if tented {
                fields.push(boolean(field, true));
            }
        }
        for (i, assigned) in via.testpoints.iter().enumerate() {
            if *assigned {
                fields.push(boolean(9 + i as u16, true));
            }
        }
        if let Some(micro) = via.micro {
            fields.push(boolean(14, micro));
        }
        if let Some(n) = via.diameter_nm {
            fields.push(number(15, n));
        }
        if let Some(n) = via.drill_nm {
            fields.push(number(16, n));
        }
        if via.locked {
            fields.push(boolean(13, true));
        }
        stream_mut(&mut doc, "Vias/Data").push(record(45, via.id, fields));
    }
    for rule in &model.applied_constraints {
        stream_mut(&mut doc, "Rules/Data").push(record(
            47,
            rule.id,
            vec![
                text(1, &rule.rule_id),
                text(2, &rule.scope_kind),
                uuid(3, rule.scope_id),
                text(4, &rule.value),
                text(5, &rule.unit),
            ],
        ));
    }
    Ok(doc)
}

/// Template application creates unrelated objects and cannot preserve
/// opaque native fields or unknown keys nested in JSON records.
pub fn decode_pcb_template(doc: &NativeDocument) -> Result<Pcb, FormatError> {
    let pcb = decode_pcb(doc)?;
    let unsupported = || {
        FormatError::Invalid(
            "Unsupported PCB template extension. Save a compatible copy first".into(),
        )
    };
    if pcb.id.is_nil() || !doc.extra_streams.is_empty() {
        return Err(unsupported());
    }
    let encoded = encode_pcb(&pcb)?;
    let mut ids = std::collections::HashSet::from([pcb.id]);
    for (name, records) in &doc.streams {
        let canonical = encoded.streams.get(name).ok_or_else(unsupported)?;
        for r in records {
            let known = known_fields(doc.kind, name, r.tag).ok_or_else(unsupported)?;
            if r.id.is_nil() || !ids.insert(r.id) || r.fields.iter().any(|f| !known.contains(&f.id))
            {
                return Err(unsupported());
            }
            if r.tag == 40 {
                for f in r.fields.iter().filter(|f| f.wire_type == 5) {
                    let expected = canonical
                        .iter()
                        .find(|row| row.tag == 40)
                        .and_then(|row| {
                            row.fields.iter().find(|g| {
                                g.id == f.id
                                    || ([3, 8, 15, 16, 20, 25, 30].contains(&f.id)
                                        && [3, 8, 15, 16, 20, 25, 30].contains(&g.id))
                            })
                        })
                        .ok_or_else(unsupported)?;
                    let value = |bytes: &[u8]| {
                        serde_json::from_slice::<serde_json::Value>(bytes)
                            .map_err(|_| unsupported())
                    };
                    if value(&expected.bytes)? != value(&f.bytes)? {
                        return Err(unsupported());
                    }
                }
            }
        }
    }
    Ok(pcb)
}

pub fn decode_pcb(doc: &NativeDocument) -> Result<Pcb, FormatError> {
    validate_supported(doc)?;
    if doc.kind != 2 {
        return Err(FormatError::Invalid("PCB kind".into()));
    }
    let boards = stream(doc, "Board/Data")?;
    let board_rows: Vec<_> = boards.iter().filter(|row| row.tag == 40).collect();
    if board_rows.len() != 1
        || read_small(board_rows[0], 2)? != 1
        || board_rows[0]
            .fields
            .iter()
            .any(|f| f.id == 19 && !f.required)
    {
        return Err(FormatError::Invalid("board record".into()));
    }
    let mut mounting_holes = Vec::new();
    for row in boards.iter().filter(|row| row.tag == 48) {
        let diameter = read_number(row, 3)?;
        if diameter <= 0 {
            return Err(FormatError::Invalid("mounting hole diameter".into()));
        }
        mounting_holes.push(eda_model::pcb::MountingHole {
            mask_open: decode_faces(row)?,
            id: row.id,
            position: point(row, 1, 2)?,
            diameter,
        });
    }
    let mut fixed_copper = Vec::new();
    for row in boards.iter().filter(|row| row.tag == 49) {
        fixed_copper.push(FixedCopper {
            id: row.id,
            kind: match read_small(row, 1)? {
                1 => CopperKind::Fill,
                2 => CopperKind::Region,
                3 => CopperKind::Teardrop,
                _ => return Err(FormatError::Invalid("fixed copper kind".into())),
            },
            layer: layer_from_code(read_small(row, 2)?)?,
            vertices: read_points(row, 3)?,
            locked: read_bool(row, 4)?,
            net_id: if row.fields.iter().any(|f| f.id == 5) {
                Some(read_uuid(row, 5)?)
            } else {
                None
            },
        });
    }
    if board_rows[0]
        .fields
        .iter()
        .any(|f| f.id == 10 && !f.required)
    {
        return Err(FormatError::Invalid(
            "Explicit PCB layer stack must be required".into(),
        ));
    }
    let stack: Vec<eda_model::stack::StackLayer> = optional(board_rows[0], 10, 5)?
        .map(serde_json::from_slice)
        .transpose()
        .map_err(|e| FormatError::Invalid(e.to_string()))?
        .unwrap_or_default();
    let extended = board_rows[0].fields.iter().find(|f| f.id == 18);
    if extended.is_some_and(|f| !f.required) {
        return Err(FormatError::Invalid(
            "Extended PCB primitives must be required".into(),
        ));
    }
    let primitives = match (
        optional(board_rows[0], 9, 5)?,
        optional(board_rows[0], 18, 5)?,
    ) {
        (Some(_), Some(_)) => {
            return Err(FormatError::Invalid("Conflicting primitive records".into()));
        }
        (v, w) => v.or(w),
    };
    let primitives: Vec<eda_model::primitive::Primitive> = primitives
        .map(serde_json::from_slice)
        .transpose()
        .map_err(|e| FormatError::Invalid(e.to_string()))?
        .unwrap_or_default();
    if extended.is_none() && primitives.iter().any(extended_primitive) {
        return Err(FormatError::Invalid(
            "Extended PCB geometry in legacy primitive field".into(),
        ));
    }
    let board = Board {
        parameters: process_value(board_rows[0], 23)?.unwrap_or_default(),
        drawings: read_appearance(board_rows[0], 21)?,
        stack_details: optional(board_rows[0], 17, 5)?
            .map(serde_json::from_slice)
            .transpose()
            .map_err(|e| FormatError::Invalid(e.to_string()))?
            .unwrap_or_default(),
        drops: if let Some(source) = process_value(board_rows[0], 26)? {
            if optional(board_rows[0], 19, 5)?.is_some() {
                return Err(FormatError::Invalid("Duplicate teardrop owners".into()));
            }
            source
        } else {
            read_appearance(board_rows[0], 19)?
        },
        assembly: {
            let assembly: eda_model::mechanical::Assembly =
                process_value(board_rows[0], 31)?.unwrap_or_default();
            assembly.validate().map_err(FormatError::Invalid)?;
            assembly
        },
        location_marks: process_value(board_rows[0], 29)?,
        land_policies: process_value(board_rows[0], 28)?.unwrap_or_default(),
        patterns: process_value(board_rows[0], 27)?.unwrap_or_default(),
        timing: read_appearance(board_rows[0], 14)?,
        signals: read_appearance(board_rows[0], 13)?,
        placement: optional(board_rows[0], 12, 5)?
            .map(serde_json::from_slice)
            .transpose()
            .map_err(|e| FormatError::Invalid(e.to_string()))?
            .unwrap_or_default(),
        routing: optional(board_rows[0], 11, 5)?
            .map(serde_json::from_slice)
            .transpose()
            .map_err(|e| FormatError::Invalid(e.to_string()))?
            .unwrap_or_default(),
        primitives,
        fixed_copper,
        via_tenting: decode_faces(board_rows[0])?,
        allow_soldermask_bridges_in_footprints: process_value(board_rows[0], 24)?
            .unwrap_or_default(),
        via_process: process_value(board_rows[0], 22)?.unwrap_or_default(),
        graphics: optional(board_rows[0], 7, 5)?
            .map(serde_json::from_slice)
            .transpose()
            .map_err(|e| FormatError::Invalid(e.to_string()))?
            .unwrap_or_default(),
        legend: optional(board_rows[0], 6, 5)?
            .map(serde_json::from_slice)
            .transpose()
            .map_err(|e| FormatError::Invalid(e.to_string()))?
            .unwrap_or_default(),
        pours: {
            let mut plan = None;
            for field in [3, 8, 15, 16, 20, 25, 30] {
                if let Some(bytes) = optional(board_rows[0], field, 5)?
                    && plan.replace(bytes).is_some()
                {
                    return Err(FormatError::Invalid("Duplicate polygon plans".into()));
                }
            }
            plan
        }
        .map(serde_json::from_slice)
        .transpose()
        .map_err(|e| FormatError::Invalid(e.to_string()))?
        .unwrap_or_default(),
        mounting_holes,
        id: board_rows[0].id,
        outline: read_points(board_rows[0], 1)?,
        copper_layers: if stack.is_empty() {
            2
        } else {
            stack.len() as u8
        },
        stack,
    };
    let mut components = Vec::new();
    for row in stream(doc, "Components/Data")? {
        if row.tag != 41 {
            continue;
        }
        let side = read_small(row, 6)?;
        if side > 1 {
            return Err(FormatError::Invalid("component side".into()));
        }
        let legend = if row
            .fields
            .iter()
            .any(|f| (8..=13).contains(&f.id) || f.id == 22)
        {
            let style = eda_model::pcb::DesignatorStyle {
                offset: point(row, 8, 9)?,
                rotation: read_angle(row, 10, 22)?,
                height: read_number(row, 11)?,
                stroke: read_number(row, 12)?,
                visible: read_bool(row, 13)?,
            };
            if !style.valid() {
                return Err(FormatError::Invalid("designator style".into()));
            }
            Some(style)
        } else {
            None
        };
        components.push(BoardComponent {
            placement: process_value(row, 24)?,
            standalone: process_value(row, 23)?,
            hardware: process_value(row, 20)?,
            connections: process_value(row, 19)?.unwrap_or_default(),
            kicad_id: optional(row, 18, 5)?
                .map(|_| read_text(row, 18))
                .transpose()?,
            fab_references: optional(row, 16, 5)?
                .map(serde_json::from_slice)
                .transpose()
                .map_err(|e| FormatError::Invalid(e.to_string()))?,
            condensed: optional(row, 17, 1)?
                .map(|_| read_bool(row, 17))
                .transpose()?
                .unwrap_or_default(),
            swap_enabled: optional(row, 15, 1)?
                .map(|_| read_bool(row, 15))
                .transpose()?,
            pending_gate_swap: if row.fields.iter().any(|f| f.id == 14) {
                let [first, second, first_symbol, second_symbol] = read_uuids(row, 14)?
                    .try_into()
                    .map_err(|_| FormatError::Invalid("part swap identities".into()))?;
                Some(eda_model::pcb::GateSwap {
                    first,
                    second,
                    first_symbol,
                    second_symbol,
                })
            } else {
                None
            },
            legend,
            id: row.id,
            source_component_id: read_uuid(row, 1)?,
            footprint_id: read_uuid(row, 2)?,
            position: point(row, 3, 4)?,
            rotation: read_angle(row, 5, 21)?,
            bottom: side == 1,
            designator: read_text(row, 7)?,
        });
    }
    let mut pads = Vec::new();
    for row in stream(doc, "Pads/Data")? {
        if row.tag != 42 {
            continue;
        }
        pads.push(PcbPad {
            source_nc: read_optional_bool(row, 14)?.unwrap_or(false),
            source_tenting: process_value(row, 13)?,
            faces: read_appearance(row, 12)?,
            assembly_accessible: read_optional_bool(row, 11)?.unwrap_or(false),
            testpoints: [
                read_optional_bool(row, 7)?.unwrap_or(false),
                read_optional_bool(row, 8)?.unwrap_or(false),
                read_optional_bool(row, 9)?.unwrap_or(false),
                read_optional_bool(row, 10)?.unwrap_or(false),
            ],
            mask_expansion: read_optional_number(row, 5)?,
            paste_expansion: read_optional_number(row, 6)?,
            id: row.id,
            component_id: read_uuid(row, 1)?,
            footprint_pad_id: read_uuid(row, 2)?,
            number: read_text(row, 3)?,
            net_id: read_optional_uuid(row, 4)?,
        });
    }
    let mut nets = Vec::new();
    for row in stream(doc, "Nets/Data")? {
        if row.tag != 43 {
            continue;
        }
        nets.push(Net {
            preserve_loops: read_optional_bool(row, 4)?.unwrap_or(false),
            color: read_appearance(row, 3)?,
            id: row.id,
            name: read_text(row, 1)?,
            member_pad_ids: read_uuids(row, 2)?,
        });
    }
    let mut tracks = Vec::new();
    for row in stream(doc, "Tracks/Data")? {
        if row.tag != 44 {
            continue;
        }
        tracks.push(Track {
            width_nm: read_optional_number(row, 6)?,
            locked: read_optional_bool(row, 5)?.unwrap_or(false),
            id: row.id,
            net_id: read_uuid(row, 1)?,
            layer: layer_from_code(read_small(row, 2)?)?,
            width: read_number(row, 3)?,
            vertices: read_points(row, 4)?,
        });
    }
    let mut vias = Vec::new();
    for row in stream(doc, "Vias/Data")? {
        if row.tag != 45 {
            continue;
        }
        if row
            .fields
            .iter()
            .any(|f| matches!(f.id, 6 | 14) && !f.required)
        {
            return Err(FormatError::Invalid(
                "Via span and explicit drill process must be required".into(),
            ));
        }
        vias.push(Via {
            protection: process_value(row, 17)?.unwrap_or_default(),
            diameter_nm: read_optional_number(row, 15)?,
            drill_nm: read_optional_number(row, 16)?,
            micro: read_optional_bool(row, 14)?,
            locked: read_optional_bool(row, 13)?.unwrap_or(false),
            testpoints: [
                read_optional_bool(row, 9)?.unwrap_or(false),
                read_optional_bool(row, 10)?.unwrap_or(false),
                read_optional_bool(row, 11)?.unwrap_or(false),
                read_optional_bool(row, 12)?.unwrap_or(false),
            ],
            tented: [
                read_optional_bool(row, 7)?.unwrap_or(false),
                read_optional_bool(row, 8)?.unwrap_or(false),
            ],
            id: row.id,
            net_id: read_uuid(row, 1)?,
            position: point(row, 2, 3)?,
            diameter: read_number(row, 4)?,
            drill: read_number(row, 5)?,
            layer_mask: read_unsigned(row, 6)?,
        });
    }
    let mut applied_constraints = Vec::new();
    for row in stream(doc, "Rules/Data")? {
        if row.tag == 47 {
            applied_constraints.push(Constraint {
                id: row.id,
                rule_id: read_text(row, 1)?,
                scope_kind: read_text(row, 2)?,
                scope_id: read_uuid(row, 3)?,
                value: read_text(row, 4)?,
                unit: read_text(row, 5)?,
            });
        }
    }
    if board
        .pours
        .polygons
        .iter()
        .any(|z| z.pattern.mode != eda_model::pcb::PourMode::Solid)
        && !board_rows[0]
            .fields
            .iter()
            .any(|f| matches!(f.id, 8 | 15 | 16 | 20 | 25 | 30) && f.required)
    {
        return Err(FormatError::Invalid(
            "Patterned copper requires a mandatory polygon plan".into(),
        ));
    }
    if board.pours.polygons.iter().any(|z| z.same_net.is_some())
        && !board_rows[0]
            .fields
            .iter()
            .any(|f| matches!(f.id, 20 | 25 | 30) && f.required)
    {
        return Err(FormatError::Invalid(
            "Same-net policy requires a mandatory polygon plan".into(),
        ));
    }
    if board
        .pours
        .polygons
        .iter()
        .any(|z| z.kicad.is_some() || z.locked)
        && !board_rows[0]
            .fields
            .iter()
            .any(|f| matches!(f.id, 25 | 30) && f.required)
    {
        return Err(FormatError::Invalid(
            "Source island policy or locks require a mandatory polygon plan".into(),
        ));
    }
    if board
        .pours
        .polygons
        .iter()
        .any(|p| p.pattern.requires_links_field())
        && !board_rows[0]
            .fields
            .iter()
            .any(|f| f.id == 30 && f.required)
    {
        return Err(FormatError::Invalid(
            "Automatic hatch links require a mandatory polygon plan".into(),
        ));
    }
    if !board.pours.valid(&nets) {
        return Err(FormatError::Invalid("invalid polygon settings".into()));
    }
    let pcb = Pcb {
        id: doc.id,
        revision: doc.revision,
        board,
        components,
        pads,
        nets,
        tracks,
        vias,
        applied_constraints,
    };
    pcb.validate_hatch_work()
        .map_err(|msg| FormatError::Invalid(msg.into()))?;
    validate_synced(&pcb)?;
    pcb.board
        .routing
        .validate(&pcb)
        .map_err(|e| FormatError::Invalid(e.into()))?;
    if !pcb.valid_stack() {
        return Err(FormatError::Invalid("Invalid layer stack".into()));
    }
    if !pcb.valid_primitives() || !pcb.board.valid_profiles() {
        return Err(FormatError::Invalid("Invalid PCB primitive".into()));
    }
    if !pcb.valid_fixed_copper() {
        return Err(FormatError::Invalid("invalid fixed copper".into()));
    }
    Ok(pcb)
}
