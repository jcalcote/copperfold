use eda_format::cfb::{Field, NativeDocument, Record, read, write};
use eda_format::manifest::{parse_project, write_project};
use eda_format::model_codec::{decode_schematic, encode_schematic, preserve_unknown};
use eda_model::{DocumentKind, DocumentRef, Id, Manifest, Schematic, Sheet};
use std::collections::BTreeMap;

#[test]
fn cfb_record_round_trip_and_hash_check() {
    let path = std::env::temp_dir().join(format!("eda-{}.edasch", Id::new_v4()));
    let mut doc = NativeDocument::new(1, Id::new_v4()).expect("new doc");
    doc.streams.get_mut("Main").expect("main").push(Record {
        tag: 1,
        required: true,
        id: Id::new_v4(),
        fields: vec![Field {
            id: 1,
            wire_type: 5,
            required: true,
            bytes: b"Power".to_vec(),
        }],
    });
    write(&path, &doc).expect("write");
    assert_eq!(read(&path).expect("read"), doc);
    {
        use std::io::Write;
        let mut compound = cfb::open_rw(&path).expect("open RW");
        let mut stream = compound.open_stream("/Main").expect("open stream");
        stream.write_all(b"CORRUPT").expect("corrupt");
    }
    assert!(read(&path).is_err());
    std::fs::remove_file(path).expect("cleanup");
}

#[test]
fn manifest_round_trip_and_path_rejection() {
    let id = Id::new_v4();
    let doc = DocumentRef {
        id: Id::new_v4(),
        kind: DocumentKind::Schematic,
        path: "power.edasch".into(),
        format_version: 1,
    };
    let manifest = Manifest {
        attachments: Default::default(),
        display_order: Default::default(),
        addition_order: Default::default(),
        variant_groups: Default::default(),
        variants: Default::default(),
        id,
        name: "Power IO".into(),
        format_version: 1,
        revision: 0,
        documents: vec![doc],
        constraints: vec![],
        extensions: BTreeMap::new(),
    };
    let text = write_project(&manifest).expect("write manifest");
    assert_eq!(parse_project(&text).expect("parse"), manifest);
    assert!(parse_project(&text.replace("power.edasch", "../power.edasch")).is_err());
}

#[test]
fn optional_extensions_survive_model_edit_and_required_extensions_fail() {
    let model = Schematic {
        id: Id::new_v4(),
        revision: 0,
        sheets: vec![Sheet {
            graphics: vec![],
            text_variables: Default::default(),
            notes: vec![],
            buses: vec![],
            directives: vec![],
            masks: vec![],
            pairs: vec![],
            net_colors: Default::default(),
            port_label_links: false,
            auto_net_names: false,
            file: None,
            symbols: vec![],
            ports: vec![],
            id: Id::new_v4(),
            name: "Power".into(),
            width: 100,
            height: 100,
            snap_grid_native: eda_model::schematic::default_snap_grid_native(),
            visible_grid: true,
            page: Default::default(),
        }],
        components: vec![],
        wires: vec![],
        junctions: vec![],
        labels: vec![],
        bindings: vec![],
    };
    let mut old = encode_schematic(&model).expect("encode");
    let field = Field {
        id: 200,
        wire_type: 5,
        required: false,
        bytes: b"future data".to_vec(),
    };
    old.streams.get_mut("Main").expect("main")[0]
        .fields
        .push(field.clone());
    old.streams.get_mut("Main").expect("main").push(Record {
        tag: 900,
        required: false,
        id: Id::new_v4(),
        fields: vec![field.clone()],
    });
    old.extra_streams
        .insert("Future/Data".into(), b"opaque".to_vec());
    let mut next_model = decode_schematic(&old).expect("decode optional extension");
    next_model.sheets[0].name = "Renamed".into();
    let mut new = encode_schematic(&next_model).expect("re-encode");
    preserve_unknown(&old, &mut new).expect("preserve");
    assert_eq!(new.extra_streams, old.extra_streams);
    assert_eq!(new.streams["Main"][0].fields.last(), Some(&field));
    assert_eq!(new.streams["Main"][1], old.streams["Main"][1]);
    assert_eq!(
        decode_schematic(&new).expect("decode").sheets[0].name,
        "Renamed"
    );
    let path = std::env::temp_dir().join(format!("eda-optional-{}.edasch", Id::new_v4()));
    write(&path, &new).expect("write extensions");
    assert_eq!(
        read(&path).expect("read extensions").extra_streams,
        old.extra_streams
    );
    std::fs::remove_file(path).expect("cleanup");
    old.streams.get_mut("Main").expect("main")[0]
        .fields
        .last_mut()
        .expect("field")
        .required = true;
    assert!(decode_schematic(&old).is_err());
}

#[test]
fn cfb_checks_nested_streams_by_full_container_path() {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!("eda-unlisted-{}.edasch", Id::new_v4()));
    let mut doc = NativeDocument::new(1, Id::new_v4()).expect("new doc");
    doc.extra_streams
        .insert("Parts/Pins/Data".into(), b"pins".to_vec());
    doc.extra_streams
        .insert("Parts/Pads/Data".into(), b"pads".to_vec());
    write(&path, &doc).expect("write");
    assert_eq!(read(&path).expect("read nested streams"), doc);
    {
        let mut compound = cfb::open_rw(&path).expect("open RW");
        compound
            .create_storage("/Parts/Other")
            .expect("create storage");
        compound
            .create_stream("/Parts/Other/Data")
            .expect("create stream")
            .write_all(b"hidden")
            .expect("write stream");
    }
    assert!(matches!(
        read(&path),
        Err(eda_format::FormatError::Integrity(message)) if message == "unlisted stream Parts/Other/Data"
    ));
    std::fs::remove_file(path).expect("cleanup");
}

#[test]
fn insight_order_survives_reorder_removal_and_readdition() {
    let [a, job, b, c, other] = [5, 4, 3, 2, 1].map(Id::from_u128);
    let mut m = Manifest {
        id: Id::new_v4(),
        name: "Order".into(),
        format_version: 1,
        revision: 0,
        documents: vec![],
        attachments: BTreeMap::new(),
        display_order: vec![],
        addition_order: vec![],
        variant_groups: Default::default(),
        variants: BTreeMap::new(),
        constraints: vec![],
        extensions: BTreeMap::new(),
    };
    for (id, path, kind) in [
        (a, "A.edasch", DocumentKind::Schematic),
        (job, "J.edaoutjob", DocumentKind::OutputJob),
        (b, "B.edasch", DocumentKind::Schematic),
        (c, "C.edasch", DocumentKind::Schematic),
    ] {
        m.documents.push(DocumentRef {
            id,
            path: path.into(),
            kind,
            format_version: 1,
        });
        m.sync_display_order();
    }
    m.attachments.insert(other, "Other.txt".into());
    m.sync_display_order();
    m.display_order = vec![c, a, job, b, other];
    let round = |m: &Manifest| parse_project(&write_project(m).unwrap()).unwrap();
    let mut m = round(&m);
    assert_eq!(m.project_order(), [a, job, b, c, other]);
    let doc = m
        .documents
        .remove(m.documents.iter().position(|d| d.id == a).unwrap());
    m.sync_display_order();
    m = round(&m);
    m.documents.push(doc);
    m.sync_display_order();
    m = round(&m);
    assert_eq!(m.project_order(), [job, b, c, other, a]);
    m.addition_order.clear();
    m.display_order = vec![a, job];
    m.freeze_order();
    assert_eq!(m.project_order(), [a, job, other, c, b]);
    m.addition_order.push(job);
    assert!(write_project(&m).is_err());
    m.addition_order = vec![Id::new_v4()];
    assert!(write_project(&m).is_err());
}

#[test]
fn j4_plain_pin_display_requires_a_unique_options_field() {
    let mut model = Schematic {
        id: Id::new_v4(),
        ..Default::default()
    };
    model.components.push(eda_model::Component {
        id: Id::new_v4(),
        sheet_id: Id::new_v4(),
        symbol_id: Id::new_v4(),
        package_id: None,
        position: eda_model::Point::new(0, 0),
        rotation: 0,
        mirrored: false,
        designator: "J1".into(),
        value: "IO".into(),
        footprint_id: None,
        part_options: Default::default(),
    });
    model.components[0].part_options.locked = true;
    assert_eq!(
        decode_schematic(&encode_schematic(&model).unwrap()).unwrap(),
        model
    );
    model.components[0]
        .part_options
        .pin_assignments
        .entry("1".into())
        .or_default()
        .show_number = Some(false);
    let doc = encode_schematic(&model).unwrap();
    assert_eq!(decode_schematic(&doc).unwrap(), model);
    for id in 11..=14 {
        let mut bad = doc.clone();
        let fields = &mut bad
            .streams
            .get_mut("Main")
            .unwrap()
            .iter_mut()
            .find(|r| r.tag == 2)
            .unwrap()
            .fields;
        let options = fields.iter().find(|f| f.id == 14).unwrap().clone();
        assert!(options.required && options.wire_type == 5);
        fields.push(Field { id, ..options });
        assert!(decode_schematic(&bad).is_err());
    }
}
