use super::*;

fn fixture(routed: bool) -> (tempfile::TempDir, DesktopApp, ProjectState) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    let name = if routed {
        "power_io_routed"
    } else {
        "power_io"
    };
    let mut s = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../fixtures/{name}/power_io.edaproj")),
    )
    .unwrap();
    if !routed {
        let proposal = eda_engine::eco::propose(
            &s,
            ProjectRevision {
                session_id: Id::new_v4(),
                sequence: 0,
            },
        );
        let enabled = proposal.rows.iter().map(|r| r.id).collect::<Vec<_>>();
        let _ = eda_engine::eco::execute(&mut s, &proposal, &enabled);
        assert_eq!(s.pcb.components.len(), 17);
    }
    eda_format::project_io::save_all(&path, &s).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.preferences = Default::default();
    app.preferences.cross_select = true;
    app.select_tab(Tab::Pcb);
    app.select_tab(Tab::Schematic);
    (dir, app, s)
}

#[test]
fn ordered_auto_reposition_is_atomic_and_cancels_on_document_change() {
    let (_dir, mut a, s) = fixture(false);
    let mut chosen = ["C1", "C2"].map(|name| {
        s.pcb
            .components
            .iter()
            .find(|b| b.designator == name)
            .unwrap()
    });
    chosen.sort_by_key(|p| std::cmp::Reverse(p.id));
    let order = chosen.map(|c| c.id);
    let source = chosen.map(|c| c.source_component_id);
    a.preferences.cross.reposition = true;
    let revision = a.revision;
    let position = |mm: u32| {
        Point::new(
            eda_model::stack::native_um(mm * 1000),
            eda_model::stack::native_um(15000),
        )
    };
    for cancel in [true, false] {
        a.selection.restore_ids(source.to_vec());
        a.documents.cross.deliberate = true;
        a.transfer(false, None);
        assert!(a.tab == Tab::Pcb && a.dragging, "{}", a.status);
        assert_eq!(a.selection.single(), Some(order[0]));
        a.place_sequence(position(12));
        assert_eq!(a.revision, revision);
        assert_eq!(a.selection.single(), Some(order[1]), "{}", a.status);
        a.place_sequence(position(12));
        assert!(a.dragging && a.status.contains("collision"), "{}", a.status);
        if cancel {
            a.select_tab(Tab::Schematic);
            assert!(!a.dragging && a.pcb_ui.pickup.sequence.is_none());
            assert_eq!(a.state.as_ref().unwrap().pcb.components, s.pcb.components);
        } else {
            a.place_sequence(position(25));
            assert!(!a.dragging, "{}", a.status);
            assert_ne!(a.revision, revision);
            let board = &a.state.as_ref().unwrap().pcb;
            assert_eq!(board.nets, s.pcb.nets);
            for (id, pos) in order.into_iter().zip([position(12), position(25)]) {
                assert_eq!(
                    board
                        .components
                        .iter()
                        .find(|p| p.id == id)
                        .unwrap()
                        .position,
                    pos
                );
            }
            a.change_history(false);
            assert_eq!(a.state.as_ref().unwrap().pcb.components, s.pcb.components);
        }
    }
}

#[test]
fn pin_is_not_a_package_or_a_net_and_reverse_selection_does_not_echo() {
    let (_dir, mut a, s) = fixture(true);
    let links = links::Links::new(&s);
    let part = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "J3")
        .unwrap();
    let pins = links
        .pins
        .iter()
        .filter(|p| p.part.source == part.id)
        .take(2)
        .collect::<Vec<_>>();
    assert_eq!(pins.len(), 2);
    for p in &pins {
        a.select_pin((part.id, p.pin), true);
    }
    a.transfer(false, None);
    a.select_tab(Tab::Pcb);
    assert_eq!(a.selection.ids.len(), 2, "{}", a.status);
    assert!(pins.iter().all(|p| a.selection.contains(p.pad)));
    a.selection.pick(Some(pins[1].pad), true);
    a.transfer(false, None);
    a.select_tab(Tab::Schematic);
    assert!(a.selection.ids.is_empty());
    assert_eq!(a.selection.pins, [(part.id, pins[0].pin)]);
    a.select_tab(Tab::Pcb);
    assert_eq!(a.selection.single(), Some(pins[0].pad));
    a.selection.replace(None);
    a.transfer(false, None);
    a.select_tab(Tab::Schematic);
    assert!(a.selection.pins.is_empty());
}

#[test]
fn clean_rows_select_union_and_track_only_drives_other_editor() {
    let (_dir, mut a, s) = fixture(true);
    let links = links::Links::new(&s);
    let nets = links
        .nets
        .iter()
        .filter(|n| {
            !n.drawings.is_empty() && s.pcb.tracks.iter().any(|t| Some(t.net_id) == n.board)
        })
        .take(2)
        .collect::<Vec<_>>();
    assert_eq!(nets.len(), 2);
    let expected: HashSet<_> = nets.iter().map(|n| n.board.unwrap()).collect();
    let revision = a.revision;
    a.select_networks(false, nets.iter().map(|n| n.row).collect(), None);
    assert_eq!(
        a.selection.ids.iter().copied().collect::<HashSet<_>>(),
        nets.iter()
            .flat_map(|n| n.drawings.iter().map(|d| d.0))
            .collect()
    );
    a.select_tab(Tab::Pcb);
    let ids = s
        .pcb
        .tracks
        .iter()
        .filter(|t| expected.contains(&t.net_id))
        .map(|t| t.id)
        .chain(
            s.pcb
                .vias
                .iter()
                .filter(|t| expected.contains(&t.net_id))
                .map(|t| t.id),
        )
        .chain(
            s.pcb
                .pads
                .iter()
                .filter(|p| p.net_id.is_some_and(|n| expected.contains(&n)))
                .map(|p| p.id),
        )
        .collect::<HashSet<_>>();
    assert_eq!(a.selection.ids.iter().copied().collect::<HashSet<_>>(), ids);
    let t = s
        .pcb
        .tracks
        .iter()
        .find(|t| Some(t.net_id) == nets[0].board)
        .unwrap();
    a.selection.replace(Some(t.id));
    a.transfer(false, None);
    assert_eq!(a.physical_ui.selected_nets, [t.net_id]);
    a.select_tab(Tab::Schematic);
    assert_eq!(a.selection.ids.len(), nets[0].drawings.len());
    a.select_tab(Tab::Pcb);
    assert_eq!(a.selection.single(), Some(t.id));
    a.preferences.cross_select = false;
    a.select_networks(
        false,
        HashSet::from([nets[1].row]),
        Some((Tab::Pcb, false, false, 2)),
    );
    assert_eq!(a.selection.single(), Some(t.id));
    assert!(!a.allows(t.id));
    a.clear_filter();
    assert!(a.allows(t.id));
    assert_eq!(a.revision, revision);
}

#[test]
fn repeated_occurrences_narrow_both_ways_and_require_unambiguous_automatic_transfer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    let state = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
    )
    .unwrap();
    let root = state
        .schematic
        .sheets
        .iter()
        .find(|s| s.file.is_none())
        .unwrap();
    let parent = root.id;
    let child = root.symbols[0].child;
    let mut e = eda_engine::Engine::new(state);
    let second = e
        .execute(
            e.revision(),
            Command::PlaceSheetInstance {
                parent,
                child,
                name: "IO2".into(),
                position: eda_engine::Coordinate {
                    x: "60".into(),
                    y: "150".into(),
                    unit: eda_model::Unit::Millimeter,
                },
            },
        )
        .unwrap()
        .changed_object_ids[0];
    let proposal = eda_engine::eco::propose(e.snapshot(), e.revision());
    e.execute(
        e.revision(),
        Command::ApplyEco {
            enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
            proposal,
        },
    )
    .unwrap();
    let s = e.snapshot();
    eda_format::project_io::save_all(&path, s).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut a = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    a.preferences = Default::default();
    a.preferences.cross_select = true;
    let links = links::Links::new(s);
    let pin = links
        .pins
        .iter()
        .find(|p| p.part.channel == Some(second))
        .unwrap();
    let tab = a.tab_for_object(pin.part.source);
    a.select_tab(Tab::Pcb);
    a.select_tab(tab);
    a.selection.replace(Some(pin.part.source));
    a.transfer(false, None);
    assert_eq!(a.documents.selections[&Tab::Pcb].len(), 2);
    a.preferences.cross.reposition = true;
    a.documents.cross.deliberate = true;
    a.transfer(false, None);
    assert!(!a.dragging && a.status.contains("compiled"), "{}", a.status);
    a.preferences.cross.reposition = false;
    a.documents.hierarchy.compiled = Some(second);
    a.select_pin((pin.part.source, pin.pin), false);
    a.transfer(false, None);
    assert_eq!(a.documents.selections[&Tab::Pcb], [pin.pad]);
    a.select_tab(Tab::Pcb);
    a.transfer(false, None);
    a.select_tab(tab);
    assert_eq!(a.documents.hierarchy.compiled, Some(second));
    assert_eq!(a.selection.pins, [(pin.part.source, pin.pin)]);
}

#[test]
fn linked_parts_honor_masks_locks_and_reordered_selection() {
    let (_dir, mut a, s) = fixture(false);
    let parts = links::Links::new(&s).parts;
    let (first, last) = (parts[0], parts[1]);
    a.selection.restore_ids(vec![first.source, last.source]);
    a.transfer(false, None);
    a.selection.pick(Some(first.source), true);
    a.transfer(false, None);
    a.selection.pick(Some(first.source), true);
    a.transfer(false, None);
    assert_eq!(a.documents.selections[&Tab::Pcb], [last.board, first.board]);
    a.documents.filters.insert(
        Tab::Pcb,
        query_panel::Applied::memory(vec![first.board], a.revision.unwrap(), true),
    );
    a.transfer(false, None);
    assert_eq!(a.documents.selections[&Tab::Pcb], [first.board]);
    a.documents.filters.clear();
    a.state
        .as_mut()
        .unwrap()
        .pcb
        .board
        .placement
        .locked
        .push(last.board);
    a.preferences.cross.reposition = true;
    a.documents.cross.deliberate = true;
    a.transfer(false, None);
    assert!(!a.dragging && a.status.contains("locked"), "{}", a.status);
}

#[test]
fn disconnected_applied_net_does_not_match_by_name() {
    let (_dir, _, mut s) = fixture(true);
    let links = links::Links::new(&s);
    let net = links.nets.iter().find(|n| n.board.is_some()).unwrap();
    let id = net.board.unwrap();
    let p = s
        .pcb
        .pads
        .iter_mut()
        .find(|p| p.net_id == Some(id))
        .unwrap();
    p.net_id = None;
    let updated = links::Links::new(&s);
    assert_eq!(
        updated
            .nets
            .iter()
            .find(|v| v.row == net.row)
            .unwrap()
            .board,
        None
    );
}

#[test]
fn shift_blank_is_not_a_pick_even_with_an_existing_component() {
    let (_dir, mut app, state) = fixture(false);
    let component = state.schematic.components[0].id;
    app.selection.replace(Some(component));
    app.preferences.cross.reposition = true;
    let ctx = egui::Context::default();
    let pos = Pos2::new(24., 28.);
    let frame = |app: &mut DesktopApp, events| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 720.))),
                events,
                ..Default::default()
            },
            |ui| app.editor(ui),
        )
        .textures_delta
        .clear();
    };
    frame(&mut app, vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(
            &mut app,
            vec![
                egui::Event::ModifiersChanged(egui::Modifiers::SHIFT),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::SHIFT,
                },
            ],
        );
    }
    assert_eq!(app.selection.single(), Some(component));
    assert!(!app.documents.cross.deliberate);
    app.transfer(false, None);
    assert!(app.tab.is_schematic() && !app.dragging);
}

#[test]
fn explicit_net_on_an_unrouted_board_is_not_inferred_from_pads() {
    let (_dir, mut app, s) = fixture(false);
    assert!(s.pcb.tracks.is_empty());
    app.select_tab(Tab::Pcb);
    app.preferences.cross.pins = false;
    let links = links::Links::new(&s);
    let net = links
        .nets
        .iter()
        .find(|n| n.board.is_some() && !n.drawings.is_empty())
        .unwrap();
    let id = net.board.unwrap();
    app.select_net_ids(HashSet::from([id]));
    assert_eq!(app.physical_ui.selected_nets, [id]);
    let pads = s
        .pcb
        .pads
        .iter()
        .filter(|p| p.net_id == Some(id))
        .map(|p| p.id)
        .collect::<HashSet<_>>();
    assert_eq!(
        app.selection.ids.iter().copied().collect::<HashSet<_>>(),
        pads
    );
    app.select_tab(Tab::Schematic);
    assert!(app.selection.pins.is_empty());
    assert_eq!(
        app.selection.ids.iter().copied().collect::<HashSet<_>>(),
        net.drawings.iter().map(|d| d.0).collect()
    );
}

#[test]
fn masked_probe_retains_selection_without_allowing_reselection_or_writes() {
    let (_dir, mut app, s) = fixture(true);
    app.select_tab(Tab::Pcb);
    let prior = s.pcb.components[0].id;
    let other = s.pcb.components[1].id;
    app.selection.replace(Some(prior));
    app.select_networks(
        true,
        HashSet::from([s.pcb.nets[0].id]),
        Some((Tab::Pcb, false, false, 2)),
    );
    app.refresh_selection();
    assert_eq!(app.selection.single(), Some(prior));
    assert!(!app.targets_allowed([prior].into_iter()));
    app.selection.replace(Some(other));
    app.refresh_selection();
    assert!(app.selection.ids.is_empty());
    app.selection.replace(Some(prior));
    app.refresh_selection();
    assert!(app.selection.ids.is_empty());
    app.clear_filter();
    assert!(app.targets_allowed([prior].into_iter()));
}
