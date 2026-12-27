use super::*;

// Frozen ff2a313b encoder for byte comparisons.
fn baseline_records(records: &[Record]) -> Result<Vec<u8>, FormatError> {
    let mut out = Vec::new();
    for record in records {
        let mut payload = Vec::new();
        let mut seen = HashSet::new();
        for field in &record.fields {
            if !seen.insert(field.id) {
                return Err(FormatError::Invalid("duplicate field ID".into()));
            }
            if !(1..=9).contains(&field.wire_type) {
                return Err(FormatError::Invalid("unknown wire type".into()));
            }
            put_u16(&mut payload, field.id);
            payload.push(field.wire_type);
            payload.push(u8::from(field.required));
            put_u32(
                &mut payload,
                field
                    .bytes
                    .len()
                    .try_into()
                    .map_err(|_| FormatError::TooLarge)?,
            );
            payload.extend_from_slice(&field.bytes);
        }
        put_u16(&mut out, record.tag);
        put_u16(&mut out, u16::from(record.required));
        out.extend_from_slice(record.id.as_bytes());
        put_u32(
            &mut out,
            payload
                .len()
                .try_into()
                .map_err(|_| FormatError::TooLarge)?,
        );
        out.extend_from_slice(&payload);
    }
    Ok(out)
}

fn record(ids: impl IntoIterator<Item = u16>) -> Record {
    Record {
        tag: 65534,
        required: false,
        id: Id::new_v4(),
        fields: ids
            .into_iter()
            .map(|id| Field {
                id,
                wire_type: 9,
                required: id % 2 == 1,
                bytes: id.to_le_bytes().to_vec(),
            })
            .collect(),
    }
}

#[test]
fn record_bytes_match_old_writer_and_reject_duplicate_or_truncated_fields() {
    let records = [
        record([]),
        record([128, 0, 65535, 127, 3]),
        record((0..=u16::MAX).rev()),
    ];
    let bytes = baseline_records(&records).unwrap();
    assert_eq!(encode_records(&records).unwrap(), bytes);
    assert_eq!(decode_records(&bytes).unwrap(), records);
    for id in [0, 127, 128, u16::MAX] {
        let mut invalid = record([id, 42, id]);
        assert!(encode_records(&[invalid.clone()]).is_err());
        invalid.fields[0].id = 1;
        let mut bad = baseline_records(&[invalid]).unwrap();
        bad[24..26].copy_from_slice(&id.to_le_bytes());
        assert!(decode_records(&bad).is_err());
    }
    let mut short = baseline_records(&[record([0])]).unwrap();
    for end in 1..short.len() {
        assert!(decode_records(&short[..end]).is_err());
    }
    short[28..32].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        decode_records(&short),
        Err(FormatError::Truncated)
    ));
}

#[test]
fn native_streams_match_old_writer_and_check_both_digests() {
    let path = std::env::temp_dir().join(format!("{}.cfpcb", Id::new_v4()));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edapcb");
    let mut doc = read(&fixture).unwrap();
    doc.streams
        .get_mut("Tracks/Data")
        .unwrap()
        .push(record([65535, 0]));
    doc.extra_streams.insert("Unknown/Data".into(), vec![1, 2]);
    write(&path, &doc).unwrap();
    assert_eq!(read(&path).unwrap(), doc);
    let mut file = cfb::open_rw(&path).unwrap();
    for (name, records) in &doc.streams {
        let mut bytes = Vec::new();
        file.open_stream(name)
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes, baseline_records(records).unwrap());
    }
    let name = "Tracks/Header";
    let mut header = vec![];
    file.open_stream(name)
        .unwrap()
        .read_to_end(&mut header)
        .unwrap();
    let old = hash(&header);
    header[12] ^= 1;
    file.open_stream(name).unwrap().write_all(&header).unwrap();
    file.flush().unwrap();
    drop(file);
    assert!(matches!(read(&path), Err(FormatError::Integrity(n)) if n == name));
    // Repair Integrity so only the independent data hash in Header is wrong.
    let mut file = cfb::open_rw(&path).unwrap();
    let mut integrity = vec![];
    file.open_stream("Integrity")
        .unwrap()
        .read_to_end(&mut integrity)
        .unwrap();
    let start = integrity.windows(32).position(|v| v == old).unwrap();
    integrity[start..start + 32].copy_from_slice(&hash(&header));
    file.open_stream("Integrity")
        .unwrap()
        .write_all(&integrity)
        .unwrap();
    file.flush().unwrap();
    drop(file);
    assert!(matches!(read(&path), Err(FormatError::Integrity(n)) if n == name));
    std::fs::remove_file(path).unwrap();
}
