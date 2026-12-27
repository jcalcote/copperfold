use eda_model::Id;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::path::Path;

use crate::FormatError;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Field {
    pub id: u16,
    pub wire_type: u8,
    pub required: bool,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Record {
    pub tag: u16,
    pub required: bool,
    pub id: Id,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeDocument {
    pub kind: u8,
    pub id: Id,
    pub revision: u64,
    pub streams: BTreeMap<String, Vec<Record>>,
    pub extra_streams: BTreeMap<String, Vec<u8>>,
}

impl NativeDocument {
    pub fn new(kind: u8, id: Id) -> Result<Self, FormatError> {
        if !(1..=4).contains(&kind) {
            return Err(FormatError::Invalid("document kind".into()));
        }
        let streams = expected_streams(kind)
            .into_iter()
            .map(|s| (s.to_owned(), Vec::new()))
            .collect();
        Ok(Self {
            kind,
            id,
            revision: 0,
            streams,
            extra_streams: BTreeMap::new(),
        })
    }
}

fn expected_streams(kind: u8) -> Vec<&'static str> {
    match kind {
        1 => vec!["Main"],
        2 => vec![
            "Board/Data",
            "Components/Data",
            "Pads/Data",
            "Nets/Data",
            "Tracks/Data",
            "Vias/Data",
            "Rules/Data",
            "Graphics/Data",
        ],
        3 => vec!["Symbols/Data", "Pins/Data", "Graphics/Data"],
        4 => vec!["Footprints/Data", "Pads/Data", "Graphics/Data"],
        _ => Vec::new(),
    }
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

// Native fields usually fit in the low word. Sparse extension IDs use
// a set so duplicate checks stay linear even for a full u16 namespace.
#[derive(Default)]
struct FieldIds {
    low: u128,
    high: HashSet<u16>,
}

impl FieldIds {
    fn insert(&mut self, id: u16) -> bool {
        if id >= 128 {
            return self.high.insert(id);
        }
        let bit = 1u128 << id;
        let fresh = self.low & bit == 0;
        self.low |= bit;
        fresh
    }
}

fn encode_records(records: &[Record]) -> Result<Vec<u8>, FormatError> {
    let mut out = Vec::new();
    for record in records {
        put_u16(&mut out, record.tag);
        put_u16(&mut out, u16::from(record.required));
        out.extend_from_slice(record.id.as_bytes());
        let length_at = out.len();
        put_u32(&mut out, 0);
        let start = out.len();
        let mut seen = FieldIds::default();
        for field in &record.fields {
            if !seen.insert(field.id) {
                return Err(FormatError::Invalid("duplicate field ID".into()));
            }
            if !(1..=9).contains(&field.wire_type) {
                return Err(FormatError::Invalid("unknown wire type".into()));
            }
            put_u16(&mut out, field.id);
            out.push(field.wire_type);
            out.push(u8::from(field.required));
            put_u32(
                &mut out,
                field
                    .bytes
                    .len()
                    .try_into()
                    .map_err(|_| FormatError::TooLarge)?,
            );
            out.extend_from_slice(&field.bytes);
        }
        let len = u32::try_from(out.len() - start).map_err(|_| FormatError::TooLarge)?;
        out[length_at..start].copy_from_slice(&len.to_le_bytes());
    }
    Ok(out)
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], FormatError> {
        let end = self.pos.checked_add(n).ok_or(FormatError::TooLarge)?;
        let bytes = self.data.get(self.pos..end).ok_or(FormatError::Truncated)?;
        self.pos = end;
        Ok(bytes)
    }
    fn u8(&mut self) -> Result<u8, FormatError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, FormatError> {
        Ok(u16::from_le_bytes(
            self.take(2)?.try_into().expect("length"),
        ))
    }
    fn u32(&mut self) -> Result<u32, FormatError> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("length"),
        ))
    }
    fn u64(&mut self) -> Result<u64, FormatError> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().expect("length"),
        ))
    }
    fn done(&self) -> bool {
        self.pos == self.data.len()
    }
}

fn decode_records(data: &[u8]) -> Result<Vec<Record>, FormatError> {
    let mut cursor = Cursor::new(data);
    let mut records = Vec::new();
    while !cursor.done() {
        let tag = cursor.u16()?;
        let flags = cursor.u16()?;
        if flags & !1 != 0 {
            return Err(FormatError::Invalid("record flags".into()));
        }
        let id = Id::from_bytes(cursor.take(16)?.try_into().expect("length"));
        let len: usize = cursor
            .u32()?
            .try_into()
            .map_err(|_| FormatError::TooLarge)?;
        let mut fields_cursor = Cursor::new(cursor.take(len)?);
        let mut fields = Vec::new();
        let mut seen = FieldIds::default();
        while !fields_cursor.done() {
            let field_id = fields_cursor.u16()?;
            let wire_type = fields_cursor.u8()?;
            let field_flags = fields_cursor.u8()?;
            if field_flags & !1 != 0 || !(1..=9).contains(&wire_type) || !seen.insert(field_id) {
                return Err(FormatError::Invalid("field header".into()));
            }
            let field_len: usize = fields_cursor
                .u32()?
                .try_into()
                .map_err(|_| FormatError::TooLarge)?;
            let bytes = fields_cursor.take(field_len)?.to_vec();
            validate_wire(wire_type, &bytes)?;
            fields.push(Field {
                id: field_id,
                wire_type,
                required: field_flags == 1,
                bytes,
            });
        }
        records.push(Record {
            tag,
            required: flags == 1,
            id,
            fields,
        });
    }
    Ok(records)
}

fn validate_wire(wire_type: u8, bytes: &[u8]) -> Result<(), FormatError> {
    let valid = match wire_type {
        1 => bytes.len() == 1 && bytes[0] <= 1,
        2 | 3 => bytes.len() == 8,
        4 | 6 => bytes.len() == if wire_type == 4 { 16 } else { 2 },
        5 => std::str::from_utf8(bytes).is_ok(),
        7 | 8 => {
            if bytes.len() < 4 {
                false
            } else {
                let count = u32::from_le_bytes(bytes[0..4].try_into().expect("length")) as usize;
                count.checked_mul(16).and_then(|n| n.checked_add(4)) == Some(bytes.len())
            }
        }
        9 => true,
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(FormatError::Invalid("field wire value".into()))
    }
}

fn hash(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

pub fn write(path: &Path, document: &NativeDocument) -> Result<(), FormatError> {
    if !(1..=4).contains(&document.kind) {
        return Err(FormatError::Invalid("document kind".into()));
    }
    let mut streams = BTreeMap::<String, Vec<u8>>::new();
    let mut digests = BTreeMap::new();
    let mut record_count = 0_u32;
    for name in expected_streams(document.kind) {
        let records = document
            .streams
            .get(name)
            .ok_or_else(|| FormatError::MissingStream(name.into()))?;
        record_count = record_count
            .checked_add(
                records
                    .len()
                    .try_into()
                    .map_err(|_| FormatError::TooLarge)?,
            )
            .ok_or(FormatError::TooLarge)?;
        let data = encode_records(records)?;
        if let Some(prefix) = name.strip_suffix("/Data") {
            let mut header = Vec::with_capacity(44);
            put_u32(
                &mut header,
                records
                    .len()
                    .try_into()
                    .map_err(|_| FormatError::TooLarge)?,
            );
            put_u64(
                &mut header,
                data.len().try_into().map_err(|_| FormatError::TooLarge)?,
            );
            let digest = hash(&data);
            header.extend_from_slice(&digest);
            digests.insert(name, digest);
            streams.insert(format!("{prefix}/Header"), header);
        }
        streams.insert(name.to_owned(), data);
    }
    for (name, data) in &document.extra_streams {
        if name.is_empty()
            || name.starts_with('/')
            || name
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
            || matches!(name.as_str(), "Integrity" | "FileHeader")
        {
            return Err(FormatError::Invalid("extension stream name".into()));
        }
        if streams.insert(name.clone(), data.clone()).is_some() {
            return Err(FormatError::Invalid("extension stream collision".into()));
        }
    }
    let mut header = Vec::with_capacity(40);
    header.extend_from_slice(b"E2D1");
    header.push(document.kind);
    put_u16(&mut header, 1);
    put_u16(&mut header, 0);
    header.extend_from_slice(document.id.as_bytes());
    put_u64(&mut header, document.revision);
    put_u32(&mut header, record_count);
    header.extend_from_slice(&[0; 3]);
    streams.insert("FileHeader".into(), header);
    let mut integrity = Vec::new();
    for (name, data) in &streams {
        put_u16(
            &mut integrity,
            name.len().try_into().map_err(|_| FormatError::TooLarge)?,
        );
        integrity.extend_from_slice(name.as_bytes());
        put_u64(
            &mut integrity,
            data.len().try_into().map_err(|_| FormatError::TooLarge)?,
        );
        integrity.extend_from_slice(
            &digests
                .get(name.as_str())
                .copied()
                .unwrap_or_else(|| hash(data)),
        );
    }
    streams.insert("Integrity".into(), integrity);
    let mut file = cfb::create(path)?;
    for (name, data) in streams {
        let full = format!("/{name}");
        if let Some((parent, _)) = full.rsplit_once('/')
            && !parent.is_empty()
        {
            file.create_storage_all(parent)?;
        }
        file.create_stream(full)?.write_all(&data)?;
    }
    Ok(())
}

pub fn read(path: &Path) -> Result<NativeDocument, FormatError> {
    read_compound(cfb::open(path)?)
}

/// Decode exactly the bytes reviewed by a local template picker.
pub fn read_bytes(bytes: &[u8]) -> Result<NativeDocument, FormatError> {
    read_compound(cfb::CompoundFile::open(std::io::Cursor::new(bytes))?)
}

fn read_compound<T: Read + std::io::Seek>(
    mut file: cfb::CompoundFile<T>,
) -> Result<NativeDocument, FormatError> {
    let mut integrity = Vec::new();
    file.open_stream("/Integrity")?
        .read_to_end(&mut integrity)?;
    let mut cursor = Cursor::new(&integrity);
    let mut streams = BTreeMap::<String, Vec<u8>>::new();
    let mut digests = BTreeMap::new();
    while !cursor.done() {
        let len = cursor.u16()? as usize;
        let name = std::str::from_utf8(cursor.take(len)?)
            .map_err(|_| FormatError::Invalid("stream name".into()))?
            .to_owned();
        let size: usize = cursor
            .u64()?
            .try_into()
            .map_err(|_| FormatError::TooLarge)?;
        let digest = cursor.take(32)?;
        let mut data = Vec::new();
        file.open_stream(format!("/{name}"))?
            .read_to_end(&mut data)?;
        if data.len() != size || hash(&data).as_slice() != digest {
            return Err(FormatError::Integrity(name));
        }
        digests.insert(name.clone(), digest);
        if streams.insert(name.clone(), data).is_some() {
            return Err(FormatError::Invalid("duplicate stream".into()));
        }
    }
    for entry in file.walk().filter(|entry| entry.is_stream()) {
        let name = entry
            .path()
            .strip_prefix("/")
            .map_err(|_| FormatError::Invalid("stream path".into()))?
            .iter()
            .map(|part| part.to_str())
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| FormatError::Invalid("stream path".into()))?
            .join("/");
        if name != "Integrity" && !streams.contains_key(&name) {
            return Err(FormatError::Integrity(format!("unlisted stream {name}")));
        }
    }
    let header = streams
        .get("FileHeader")
        .ok_or_else(|| FormatError::MissingStream("FileHeader".into()))?;
    let mut h = Cursor::new(header);
    if h.take(4)? != b"E2D1" {
        return Err(FormatError::Invalid("magic".into()));
    }
    let kind = h.u8()?;
    if h.u16()? != 1 || h.u16()? != 0 {
        return Err(FormatError::UnsupportedVersion);
    }
    let id = Id::from_bytes(h.take(16)?.try_into().expect("length"));
    let revision = h.u64()?;
    let count = h.u32()?;
    if h.take(3)? != [0, 0, 0] || !h.done() {
        return Err(FormatError::Invalid("header".into()));
    }
    let mut record_count = 0_u32;
    let mut records = BTreeMap::new();
    for name in expected_streams(kind) {
        let Some(data) = streams.get(name) else {
            if kind == 2 && name == "Rules/Data" {
                records.insert(name.to_owned(), Vec::new());
                continue;
            }
            return Err(FormatError::MissingStream(name.into()));
        };
        let decoded = decode_records(data)?;
        if let Some(prefix) = name.strip_suffix("/Data") {
            let header_name = format!("{prefix}/Header");
            let stream_header = streams
                .get(&header_name)
                .ok_or_else(|| FormatError::MissingStream(header_name.clone()))?;
            let mut sh = Cursor::new(stream_header);
            if sh.u32()? != decoded.len() as u32
                || sh.u64()? != data.len() as u64
                || sh.take(32)? != digests[name]
                || !sh.done()
            {
                return Err(FormatError::Integrity(header_name));
            }
        }
        record_count = record_count
            .checked_add(
                decoded
                    .len()
                    .try_into()
                    .map_err(|_| FormatError::TooLarge)?,
            )
            .ok_or(FormatError::TooLarge)?;
        records.insert(name.to_owned(), decoded);
    }
    if count != record_count {
        return Err(FormatError::Invalid("record count".into()));
    }
    streams.remove("FileHeader");
    for name in expected_streams(kind) {
        streams.remove(name);
        if let Some(prefix) = name.strip_suffix("/Data") {
            streams.remove(&format!("{prefix}/Header"));
        }
    }
    Ok(NativeDocument {
        kind,
        id,
        revision,
        streams: records,
        extra_streams: streams,
    })
}

#[cfg(test)]
#[path = "cfb_tests.rs"]
mod tests;
