use super::*;
use eda_model::{Net, Track, Wire};
use eda_session::owner::{ProjectOwner, SessionMode};

fn mil(x: i64, y: i64) -> Point {
    Point::new(x * 10000, y * 10000)
}
fn fixture() -> ProjectState {
    let mut s = eda_engine::fixture::empty_project("Standalone");
    s.schematic.sheets[0].snap_grid_native = 100_000;
    s.schematic.wires.push(Wire {
        width_um: None,
        color: None,
        id: Id::new_v4(),
        sheet_id: s.schematic.sheets[0].id,
        vertices: vec![
            mil(1000, 1100),
            mil(1500, 1100),
            mil(1500, 1600),
            mil(2100, 1600),
        ],
    });
    let net = Id::new_v4();
    s.pcb.nets.push(Net {
        preserve_loops: false,
        color: None,
        id: net,
        name: "LONE".into(),
        member_pad_ids: vec![],
    });
    s.pcb.tracks.push(Track {
        width_nm: None,
        locked: false,
        id: Id::new_v4(),
        net_id: net,
        layer: Layer::TopCopper,
        width: 150000,
        vertices: vec![mil(300, 400), mil(550, 650), mil(1200, 650), mil(1450, 400)],
    });
    s
}
fn wire(d: &mut Draft, lease: &mut Lease, x: i64) -> Result<()> {
    let pick = Pickup {
        id: d.current().schematic.wires[0].id,
        segment: 1,
        origin: mil(1500, 1100),
        press: egui::Pos2::ZERO,
    };
    d.commit(d.trial(pick, mil(x, 1300))?, lease)
}

#[test]
fn publication_roundtrip_and_local_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("A.edasch");
    let mut doc = codec::encode_schematic(&fixture().schematic)?;
    doc.extra_streams
        .insert("Archive/Note".into(), b"untouched".to_vec());
    let main = doc.streams.get_mut("Main").unwrap();
    let field = cfb::Field {
        id: 991,
        wire_type: 9,
        required: false,
        bytes: vec![12, 13],
    };
    main[1].fields.push(field.clone());
    let row = cfb::Record {
        id: Id::new_v4(),
        tag: 900,
        required: false,
        fields: vec![field.clone()],
    };
    main.push(row.clone());
    cfb::write(&path, &doc)?;
    let mut t = Snapshot::read(&path)?;
    let original = fs::read(&path)?;
    let d = t.draft.as_mut().unwrap();
    let lease = &mut t.lease;
    d.publish(lease, None, false)?;
    assert_eq!(fs::read(&path)?, original);
    wire(d, lease, 1600)?;
    assert_eq!(
        d.current().schematic.wires[0].vertices,
        [
            mil(1000, 1100),
            mil(1600, 1100),
            mil(1600, 1600),
            mil(2100, 1600)
        ]
    );
    let copy = dir.path().join("B.edasch");
    d.publish(lease, Some(&copy), true)?;
    assert!(d.dirty());
    assert_eq!(lease.path, path.canonicalize()?);
    assert_eq!(fs::read(&path)?, original);
    assert!(d.publish(lease, Some(&copy), false).is_err());
    d.publish(lease, None, false)?;
    let saved = cfb::read(&path)?;
    assert_eq!(saved, cfb::read(&copy)?);
    assert_eq!(saved.revision, doc.revision + 1);
    assert_eq!(saved.extra_streams, doc.extra_streams);
    assert!(saved.streams["Main"].contains(&row));
    assert!(saved.streams["Main"][1].fields.contains(&field));
    assert!(Lease::acquire(&path, false).is_err());
    d.travel(false, lease)?;
    assert!(d.dirty());
    d.travel(true, lease)?;
    assert!(!d.dirty());
    let mut b = Snapshot::read(&copy)?;
    let peer = b.draft.as_mut().unwrap();
    wire(peer, &mut b.lease, 1700)?;
    peer.publish(&mut b.lease, None, false)?;
    let mut predecessors = vec![original];
    for x in 1601..1614 {
        predecessors.push(fs::read(&path)?);
        wire(d, lease, x)?;
        d.publish(lease, None, false)?;
    }
    let (busy, messages) = Files::service_history(true);
    assert!(!busy && messages.is_empty(), "{messages:?}");
    let mut counts = fs::read_dir(dir.path().join(".eda/free-history"))?
        .map(|entry| {
            entry
                .unwrap()
                .path()
                .join(doc.id.to_string())
                .read_dir()
                .unwrap()
                .count()
        })
        .collect::<Vec<_>>();
    counts.sort();
    assert_eq!(counts, [1, 14]);
    let current = cfb::read(&path)?;
    let review = eda_format::recovery::timeline::Review::read(
        eda_format::recovery::Source {
            project: None,
            path: lease.path.clone(),
            id: current.id,
            revision: current.revision,
        },
        None,
    )?;
    assert_eq!(review.events.len(), predecessors.len());
    for (i, (event, bytes)) in review.events.iter().rev().zip(predecessors).enumerate() {
        assert_eq!(event.sequence, Some(i as u64 + 1));
        assert_eq!(event.bytes()?, bytes);
        assert_eq!(fs::read(event.native.as_ref().unwrap())?, bytes);
    }
    let old = fs::read(&path)?;
    let destination = dir.path().join("C.edasch");
    d.publish(lease, Some(&destination), false)?;
    wire(d, lease, 1720)?;
    d.publish(lease, None, false)?;
    assert_eq!(Files::service_history(true), (false, vec![]));
    assert_eq!(fs::read(path)?, old);
    assert_ne!(fs::read(destination)?, old);
    Ok(())
}

#[test]
fn track_snap_obstacle_and_lock() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Trace.edapcb");
    let mut fixture = fixture();
    let board = &mut fixture.pcb;
    let mut t = board.tracks[0].clone();
    cfb::write(&path, &codec::encode_pcb(board)?)?;
    let mut s = Snapshot::read(&path)?;
    let d = s.draft.as_mut().unwrap();
    let view = View {
        pcb_origin: None,
        rect: Rect::from_center_size(egui::Pos2::ZERO, egui::vec2(1000., 600.)),
        camera: Camera {
            center: egui::Vec2::ZERO,
            vertical: -1.,
            scale: 10.,
        },
    };
    let design = Design::board(board)?;
    assert!(d.pick(&design, &view, view.screen(mil(900, 649)), false));
    let pick = d.pickup.unwrap();
    assert!(d.trial(pick, mil(900, 650)).is_err());
    let result = d.trial(pick, mil(900, 750))?;
    t.vertices = vec![mil(300, 400), mil(650, 750), mil(1100, 750), mil(1450, 400)];
    assert_eq!(result.pcb.tracks, [t.clone()]);
    d.commit(result, &mut s.lease)?;
    d.publish(&mut s.lease, None, false)?;
    assert_eq!(codec::decode_pcb(&cfb::read(&path)?)?.tracks, [t.clone()]);
    drop(s);
    board.tracks[0].locked = true;
    cfb::write(&path, &codec::encode_pcb(board)?)?;
    assert!(
        Snapshot::read(&path)?
            .draft
            .unwrap()
            .trial(pick, mil(900, 750))
            .is_err()
    );
    board.tracks[0].locked = false;
    t.net_id = Id::new_v4();
    t.id = Id::new_v4();
    t.vertices = vec![mil(810, 750), mil(950, 750)];
    board.nets.push(Net {
        id: t.net_id,
        name: "OTHER".into(),
        ..board.nets[0].clone()
    });
    board.tracks.push(t);
    cfb::write(&path, &codec::encode_pcb(board)?)?;
    assert!(
        Snapshot::read(&path)?
            .draft
            .unwrap()
            .trial(pick, mil(900, 750))
            .is_err()
    );
    Ok(())
}

#[test]
fn owner_order_and_external_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Sheet1.cfsch");
    let manifest = dir.path().join("Owner.edaproj");
    eda_format::project_io::save_all(&manifest, &fixture())?;
    let owner = ProjectOwner::acquire(&manifest, SessionMode::Background)?;
    let text = fs::read(&manifest)?;
    fs::remove_file(&manifest)?;
    let mut t = Snapshot::read(&path)?;
    let d = t.draft.as_mut().unwrap();
    assert!(wire(d, &mut t.lease, 1600).is_err());
    drop(owner);
    let reader = Snapshot::read(&path)?;
    assert!(wire(d, &mut t.lease, 1600).is_err());
    drop(reader);
    wire(d, &mut t.lease, 1600)?;
    fs::write(&manifest, text)?;
    assert!(ProjectOwner::acquire(&manifest, SessionMode::Visible).is_err());
    assert!(d.publish(&mut t.lease, None, false).is_err());
    fs::remove_file(&manifest)?;
    let link = dir.path().join("Link.edasch");
    fs::hard_link(&path, &link)?;
    assert!(d.publish(&mut t.lease, None, false).is_err());
    fs::remove_file(&link)?;
    fs::write(&path, b"foreign")?;
    assert!(d.publish(&mut t.lease, None, false).is_err());
    assert_eq!(fs::read(&path)?, b"foreign");
    assert!(d.dirty());
    d.publish(&mut t.lease, Some(&link), false)?;
    assert_eq!(t.lease.path, link.canonicalize()?);
    assert!(!d.dirty());
    Ok(())
}

#[test]
fn cross_sheet_history_keeps_selection_and_properties() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Multi.edasch");
    let mut sch = fixture().schematic;
    let mut other = sch.sheets[0].clone();
    other.name = "Other circuit".into();
    other.id = Id::new_v4();
    sch.sheets.push(other);
    cfb::write(&path, &codec::encode_schematic(&sch)?)?;
    let mut tab = Snapshot::read(&path)?;
    wire(tab.draft.as_mut().unwrap(), &mut tab.lease, 1600)?;
    let Content::Design(pages, index) = &mut tab.data else {
        unreachable!()
    };
    *index = 1;
    pages[0].1.selected = Some(0);
    tab.draft.as_ref().unwrap().refresh(&mut pages[0].1, 0)?;
    for (a, x) in [(Undo, 1500), (Redo, 1600)] {
        tab.execute(a)?;
        let Content::Design(pages, index) = &tab.data else {
            unreachable!()
        };
        assert_eq!(*index, 1);
        assert_eq!(pages[0].1.selected, Some(0));
        let shape = &pages[0].1.objects[0];
        assert_eq!(shape.route, Some(sch.wires[0].id));
        assert_eq!(shape.path[1], mil(x, 1100));
        assert_eq!(
            serde_json::from_str::<Wire>(&shape.info)?.vertices,
            shape.path
        );
    }
    Ok(())
}

#[test]
fn branch_label_and_uncertain_publication() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Branch.edasch");
    let mut s = fixture().schematic;
    let sheet_id = s.sheets[0].id;
    let position = mil(1500, 1300);
    s.wires.push(Wire {
        width_um: None,
        id: Id::new_v4(),
        sheet_id,
        color: None,
        vertices: vec![position, mil(1200, 1300)],
    });
    s.junctions.push(eda_model::Junction {
        id: Id::new_v4(),
        sheet_id,
        position,
    });
    s.labels.push(eda_model::NetLabel {
        style: Default::default(),
        id: Id::new_v4(),
        name: "DATA".into(),
        sheet_id,
        position,
        power: None,
        color: None,
        global: false,
    });
    cfb::write(&path, &codec::encode_schematic(&s)?)?;
    let mut tab = Snapshot::read(&path)?;
    let d = tab.draft.as_mut().unwrap();
    let l = &mut tab.lease;
    wire(d, l, 1600)?;
    assert_eq!(d.current().schematic.wires[1].vertices[0], mil(1600, 1300));
    assert_eq!(d.current().schematic.labels[0].position, mil(1600, 1300));
    assert_eq!(d.current().schematic.junctions[0].position, mil(1600, 1300));
    let fail = |_: &Path| Err(std::io::Error::other("sync failed"));
    assert!(
        d.publish_with_sync(l, None, false, fail)
            .unwrap_err()
            .to_string()
            .contains("durability uncertain")
    );
    assert!(d.dirty());
    assert_eq!(cfb::read(&path)?.revision, s.revision + 1);
    d.publish(l, None, false)?;
    assert_eq!(cfb::read(&path)?.revision, s.revision + 1);
    assert!(!d.dirty());
    wire(d, l, 1700)?;
    assert!(d.publish_with_sync(l, None, false, fail).is_err());
    fs::write(&path, b"external")?;
    assert!(d.publish(l, None, false).is_err());
    assert_eq!(fs::read(&path)?, b"external");
    Ok(())
}

#[test]
fn motionless_release_and_escape_never_edit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Trace.edapcb");
    let pcb = fixture().pcb;
    cfb::write(&path, &codec::encode_pcb(&pcb)?)?;
    let mut tab = Snapshot::read(&path)?;
    let draft = tab.draft.as_mut().unwrap();
    let page = Design::board(&pcb)?;
    let v = View {
        pcb_origin: None,
        rect: Rect::from_center_size(egui::Pos2::ZERO, egui::vec2(1000., 600.)),
        camera: Camera {
            center: egui::Vec2::ZERO,
            vertical: -1.,
            scale: 10.,
        },
    };
    let ctx = egui::Context::default();
    let pos = v.screen(mil(900, 642));
    for (release, escape) in [(pos, false), (v.screen(mil(900, 750)), true)] {
        draft.pick(&page, &v, pos, false);
        let mut events = vec![egui::Event::PointerMoved(pos)];
        for pressed in [true, false] {
            events.push(egui::Event::PointerButton {
                pressed,
                pos: if pressed { pos } else { release },
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            });
        }
        if escape {
            events.push(egui::Event::Key {
                physical_key: None,
                key: Key::Escape,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                assert!(!draft.preview(ui, &v, ui.painter(), &mut tab.lease, 0));
            },
        )
        .textures_delta
        .clear();
        assert!(!draft.dirty());
        assert_eq!(draft.history.len(), 1);
    }
    Ok(())
}

#[test]
fn free_shortcuts_require_exact_modifiers() {
    let ctx = egui::Context::default();
    for modifiers in [
        egui::Modifiers::CTRL,
        egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
        egui::Modifiers::CTRL | egui::Modifiers::ALT,
    ] {
        let keys = [Key::S, Key::Z, Key::Y, Key::O, Key::F4];
        let events = keys
            .map(|key| egui::Event::Key {
                key,
                physical_key: None,
                modifiers,
                pressed: true,
                repeat: false,
            })
            .to_vec();
        ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                for key in keys {
                    assert_eq!(ctrl(ui, key), modifiers == egui::Modifiers::CTRL);
                }
            },
        )
        .textures_delta
        .clear();
    }
}

#[test]
fn inactive_save_as_refuses_before_picker_during_project_wire() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let manifest = dir.path().join("Project.edaproj");
    eda_format::project_io::save_all(&manifest, &fixture())?;
    let host = Host::start(&manifest, SessionMode::Visible)?;
    let mut app = DesktopApp::new(Client::attach(&manifest)?, Some(host));
    let path = dir.path().join("Wire.edasch");
    cfb::write(&path, &codec::encode_schematic(&fixture().schematic)?)?;
    let original = fs::read(&path)?;
    let mut tab = Snapshot::read(&path)?;
    let id = tab.key;
    wire(tab.draft.as_mut().unwrap(), &mut tab.lease, 1600)?;
    app.free.tabs.push(tab);
    app.activate_free(id);
    app.select_tab(Tab::Schematic);
    app.tool = Tool::Wire;
    app.path.push(mil(100, 100));
    app.free_action(id, Action::As);
    assert!(
        app.open_notice
            .as_deref()
            .is_some_and(|s| s.contains("Finish or cancel"))
    );
    assert!(app.tool == Tool::Wire);
    assert_eq!(app.path, [mil(100, 100)]);
    assert_eq!(app.free.active, None);
    assert_eq!(app.free.existing(&path), Some(id));
    assert!(app.free.has_dirty());
    assert_eq!(fs::read(&path)?, original);
    Ok(())
}
#[test]
fn standalone_save_all_reports_cancellation_without_publishing_membership() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let project = dir.path().join("Project.edaproj");
    eda_format::project_io::save_all(&project, &fixture())?;
    let group = dir.path().join("group.edagroup");
    fs::write(&group, r#"{"version":1,"projects":["Project.edaproj"]}"#)?;
    let original = fs::read(&group)?;
    let mut files = Files::default();
    files.workspace.saved = Some(group::saved::Saved::read(&group)?);
    let path = dir.path().join("Wire.edasch");
    cfb::write(&path, &codec::encode_schematic(&fixture().schematic)?)?;
    let mut tab = Snapshot::read(&path)?;
    wire(tab.draft.as_mut().unwrap(), &mut tab.lease, 1600)?;
    files.tabs.push(tab);
    files.save_all_with(|_, _| false);
    assert!(files.workspace.save.is_none());
    assert!(files.workspace.message.contains("Remaining unsaved"));
    assert!(files.workspace.message.contains("Wire.edasch"));
    assert!(files.workspace.message.contains("Project group"));
    assert!(files.has_dirty());
    assert_eq!(fs::read(&group)?, original);
    Ok(())
}

#[test]
fn inspection_snapshots_are_lossless_independent_and_stale_checked() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("source");
    let project = source.join("Board.edaproj");
    let mut engine = eda_engine::Engine::new(fixture());
    eda_format::project_io::save_all(&project, engine.snapshot())?;
    engine.add_bom(&project, "Parts", Default::default())?;
    let drawing = eda_engine::publishing::Drawing::new(engine.snapshot(), "Sheet");
    let book = eda_engine::publishing::Book {
        documents: vec![drawing.clone()],
        ..Default::default()
    };
    engine.execute(
        engine.revision(),
        eda_engine::Command::SetDocumentation {
            book: serde_json::json!(book),
        },
    )?;
    engine.save_drawing_as(&project, drawing.id, "Assembly")?;
    let mut count = 0;
    for doc in &engine.snapshot().manifest.documents {
        let mut tab = Snapshot::read(&source.join(&doc.path))?;
        if tab.kind < 4 {
            continue;
        }
        count += 1;
        let id = tab.key;
        let original = tab.lease.path.clone();
        let bytes = fs::read(&original)?;
        let copy = dir.path().join(format!("copy-{}", doc.path));
        let next = dir.path().join(&doc.path);
        assert!(tab.publish_settings(&original, true).is_err());
        tab.publish_settings(&copy, true)?;
        assert_eq!(tab.lease.path, original);
        assert!(tab.publish_settings(&copy, false).is_err());
        tab.publish_settings(&next, false)?;
        assert_eq!(tab.key, id);
        assert!(tab.draft.is_none() && !tab.dirty());
        assert_eq!(tab.lease.path, next.canonicalize()?);
        assert_eq!(fs::read(&original)?, bytes);
        assert_eq!(fs::read(&next)?, bytes);
        assert_eq!(fs::read(&copy)?, bytes);
        fs::write(&next, b"foreign")?;
        assert!(
            tab.publish_settings(&dir.path().join(format!("bad-{}", doc.path)), true)
                .is_err()
        );
    }
    assert_eq!(count, 3);
    fs::remove_dir_all(source)?;
    for doc in &engine.snapshot().manifest.documents {
        let copy = dir.path().join(format!("copy-{}", doc.path));
        if copy.exists() {
            assert!(Snapshot::read(&copy)?.draft.is_none());
        }
    }
    Ok(())
}

impl Files {
    pub(in crate::desktop::ui) fn dirty_window_fixture(&mut self, path: &Path) -> Result<Id> {
        cfb::write(path, &codec::encode_schematic(&fixture().schematic)?)?;
        let mut s = Snapshot::read(path)?;
        wire(s.draft.as_mut().unwrap(), &mut s.lease, 1600)?;
        let id = s.key;
        self.tabs.push(s);
        Ok(id)
    }
}
