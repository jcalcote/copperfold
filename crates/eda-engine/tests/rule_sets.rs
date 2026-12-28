use eda_engine::{
    Command, Engine,
    checks::{self, batch, physical},
    health,
    reporting::finding_key,
    rule_sets::{self as files, Action, Options, Target},
};
use eda_model::{
    Id, Layer, Microns, Point, ProjectState,
    pcb::{Polygon, Zone},
    primitive::{Kind, Primitive},
    routing::{Policy, Rule, RuleSet},
};
use std::collections::BTreeSet;

fn board() -> ProjectState {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let mut s = eda_format::project_io::load_project(&path).unwrap();
    let t = &mut s.pcb.tracks[0];
    t.width = Microns::whole(200).native();
    t.width_nm = Some(200000);
    let set = RuleSet {
        id: Id::new_v4(),
        name: "MyManufacturer".into(),
        disabled: false,
        force: true,
    };
    let row = |name: &str, group: Option<Id>, min: u32| Rule {
        id: Some(Id::new_v4()),
        name: name.into(),
        net: Some(t.net_id),
        layer: Some(t.layer),
        set: group,
        width: Some([Some(Microns::whole(min)), None, None]),
        ..Default::default()
    };
    s.pcb.board.routing = Policy {
        rules: vec![
            row("Routing", None, 150),
            row("Fab", Some(set.id), 250),
            row("Fallback", Some(set.id), 300),
        ],
        sets: vec![set],
        ..Default::default()
    };
    s
}
fn forced(s: &ProjectState) -> Vec<eda_model::Finding> {
    batch::run(s)
        .findings
        .into_iter()
        .filter(|f| f.width_owner.as_ref().is_some_and(|o| o.forced))
        .collect()
}
#[test]
fn scoped_force_reuses_geometry_and_keeps_ordinary_width_and_waiver_independent() {
    let mut s = board();
    let t = s.pcb.tracks[0].clone();
    let width =
        |s: &ProjectState| physical::settings(s, t.net_id, t.layer.bit()).default_track_width;
    assert_eq!(width(&s), Microns::whole(150).native());
    let target = |s: &ProjectState| forced(s).into_iter().find(|f| f.object_ids.contains(&t.id));
    let hit = target(&s).unwrap();
    assert!(hit.explanation.contains("Force Checked MyManufacturer"));
    assert_eq!(hit.dimensions_pm, Some([200000000, 250000000]));
    assert_eq!(hit.foil, Some(t.layer));
    assert_eq!(hit.position, t.vertices.first().copied());
    let key = finding_key(&hit);
    s.pcb.board.routing.rules.swap(0, 1);
    let normal = checks::drc(&s)
        .into_iter()
        .find(|f| f.rule_id == "DRC_TRACK_WIDTH" && f.object_ids.contains(&t.id))
        .unwrap();
    assert_ne!(finding_key(&normal), key);
    assert_eq!(finding_key(&target(&s).unwrap()), key);
    let mut e = Engine::new(s.clone());
    e.execute(
        e.revision(),
        Command::SetDrcWaiver {
            key: key.clone(),
            enabled: true,
            reason: "Vendor review".into(),
            author: "".into(),
        },
    )
    .unwrap();
    let mut p = s.pcb.board.routing.clone();
    p.rules[0].id = Some(Id::new_v4());
    assert!(
        e.execute(
            e.revision(),
            Command::SetRoutingPolicy { policy: p.clone() }
        )
        .is_err()
    );
    s.pcb.board.routing = p;
    assert_ne!(finding_key(&target(&s).unwrap()), key);
    s.pcb.board.routing.rules[0].disabled = true;
    assert_eq!(
        target(&s).unwrap().required,
        Some(Microns::whole(300).native())
    );
    s.pcb.board.routing.sets[0].disabled = true;
    assert_eq!(width(&s), Microns::whole(150).native());
    assert!(target(&s).is_none() && batch::run(&s).incomplete);
    s.pcb.board.routing.sets[0].disabled = false;
    assert!(s.pcb.board.routing.rules[0].disabled);
    s.pcb
        .board
        .routing
        .checker
        .disabled
        .insert("DRC_TRACK_WIDTH".into());
    assert!(target(&s).is_none() && batch::run(&s).incomplete);
}
#[test]
fn maximum_arc_boundary_and_no_matching_scope() {
    let mut s = board();
    let t = &s.pcb.tracks[0];
    let point = |x: i64| Point::new(x * 400000, 4000000);
    let arc = Primitive {
        id: Id::new_v4(),
        net_id: Some(t.net_id),
        kind: Kind::Arc,
        points: vec![point(10), point(15), point(15), point(5)],
        width: Microns::whole(200).native(),
        width_nm: Some(200000),
        ..Default::default()
    };
    let id = arc.id;
    s.pcb.board.primitives.push(arc);
    let p = &mut s.pcb.board.routing;
    p.rules.truncate(2);
    p.rules[1].layer = Some(Layer::TopCopper);
    p.rules[1].width = Some([None, None, Some(Microns::whole(200))]);
    let hit = |s: &ProjectState| forced(s).into_iter().find(|f| f.object_ids.contains(&id));
    assert!(hit(&s).is_none());
    s.pcb.board.primitives.last_mut().unwrap().width_nm = Some(200001);
    s.pcb.board.primitives.last_mut().unwrap().width = Microns::from_nm(200001).unwrap().native();
    assert_eq!(hit(&s).unwrap().rule_id, "DRC_TRACK_WIDTH_MAX");
    s.pcb
        .board
        .routing
        .checker
        .disabled
        .insert("DRC_TRACK_WIDTH_MAX".into());
    assert!(hit(&s).is_none() && batch::run(&s).incomplete);
    s.pcb.board.routing.checker.disabled.clear();
    let r = &mut s.pcb.board.routing.rules[1];
    r.net = None;
    r.exclude_nets = s.pcb.nets.iter().map(|n| n.id).collect();
    assert!(
        batch::run(&s)
            .notes
            .iter()
            .any(|n| n.contains("0 matching objects"))
    );
}
#[test]
fn duplicate_preserves_interleaving_and_exact_cap_skips_next_pass() {
    let mut s = board();
    let p = &mut s.pcb.board.routing;
    let first = p.sets[0].id;
    p.rules.swap(0, 1);
    let copy = files::duplicate(p, first).unwrap();
    assert_eq!(
        p.rules.iter().map(|r| r.set).collect::<Vec<_>>(),
        [Some(first), Some(copy), None, Some(first), Some(copy)]
    );
    assert!(!p.sets[1].force);
    p.sets[0].disabled = true;
    let t = &s.pcb.tracks[0];
    assert_eq!(
        physical::resolve(&s, t.net_id, t.layer.bit(), &checks::constraints(&s)).sources[0][0],
        Some(1)
    );
    s.pcb.board.routing.sets[0].disabled = false;
    let ordinary = checks::drc(&s).len();
    let first_count = forced(&s).len();
    assert!(first_count > 0);
    s.pcb.board.routing.sets[1].force = true;
    for cap in [ordinary, ordinary + first_count, ordinary + 2 * first_count] {
        s.pcb.board.routing.checker.cap = cap;
        let b = batch::run(&s);
        assert_eq!(b.findings.len(), cap);
        assert!(b.incomplete);
        assert!(
            b.notes
                .iter()
                .any(|n| n.contains("MyManufacturer_1") && n.contains("limit"))
        );
    }
}
#[test]
fn portable_merge_rebinds_scope_and_rejects_protected_replacement() {
    let mut source = board();
    let mut target = board();
    let p = &mut source.pcb.board.routing;
    p.sets[0].disabled = true;
    p.rules[2].disabled = true;
    let file = files::export(
        &source.pcb,
        &source.pcb.board.routing,
        &BTreeSet::from([1, 2]),
    )
    .unwrap();
    let bytes = serde_json::to_string(&file).unwrap();
    let old = target.pcb.tracks[0].net_id;
    assert!(!bytes.contains(&old.to_string()));
    let new_id = Id::new_v4();
    target.pcb.nets.iter_mut().find(|n| n.id == old).unwrap().id = new_id;
    let mut dest = Policy::default();
    let mut options = Options::default();
    (dest, _) = files::preview(&target, &dest, &file, &options).unwrap();
    assert!(dest.sets[0].disabled && !dest.sets[0].force);
    assert!(dest.rules[1].disabled);
    assert_eq!(dest.rules[0].net, Some(new_id));
    assert_ne!(dest.rules[0].id, source.pcb.board.routing.rules[1].id);
    dest.sets[0].disabled = false;
    let (append, _) = files::preview(&target, &dest, &file, &options).unwrap();
    assert_eq!(append.rules.len(), 4);
    assert_ne!(append.rules[0].name, append.rules[2].name);
    for action in [Action::Matching, Action::Replace] {
        options.actions.insert("MyManufacturer".into(), action);
        let (next, _) = files::preview(&target, &append, &file, &options).unwrap();
        assert_eq!(
            next.rules.len(),
            if action == Action::Matching { 4 } else { 2 }
        );
        assert_ne!(next.rules[0].id, dest.rules[0].id);
        assert_eq!(next.sets, dest.sets);
    }
    options.target = Target::Existing(None);
    let mut mixed = dest.clone();
    mixed.rules[0].set = None;
    mixed.rules[0].clearance = Some(Microns::whole(100));
    assert!(files::preview(&target, &mixed, &file, &options).is_err());
    assert!(files::export(&target.pcb, &mixed, &BTreeSet::from([0])).is_err());
    let mut ambiguous = target
        .pcb
        .nets
        .iter()
        .find(|n| n.id == new_id)
        .unwrap()
        .clone();
    ambiguous.id = Id::new_v4();
    target.pcb.nets.push(ambiguous);
    assert!(files::preview(&target, &dest, &file, &options).is_err());
}
#[test]
fn health_uses_shelves_not_render_cache_and_blocks_generation() {
    let mut s = board();
    let mut z = Polygon::new(
        Layer::TopCopper,
        Zone::Pour(s.pcb.nets[0].id),
        s.pcb.board.outline.clone(),
    );
    z.shelved = true;
    let id = z.id;
    s.pcb.board.pours.polygons.push(z);
    let mut e = Engine::new(s);
    assert_eq!(health::inspect(e.snapshot())[0].id, id);
    let temp = tempfile::tempdir().unwrap();
    let out = temp.path().join("job");
    let err = eda_engine::export::generate(e.snapshot(), e.revision(), &out).unwrap_err();
    assert!(err.to_string().contains("Health Check"), "{err:?}");
    assert!(!out.exists());
    e.execute(
        e.revision(),
        Command::CopperTools {
            spec: eda_engine::pours::Action::Shelve {
                polygons: vec![id],
                shelved: false,
            },
        },
    )
    .unwrap();
    eda_engine::pours::invalidate();
    assert!(health::inspect(e.snapshot()).is_empty());
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert!(health::blocker(e.snapshot()).is_some());
}

#[test]
fn settings_and_identities_survive_save_and_require_explicit_saved_unforce() {
    let mut s = board();
    let config = &mut s.pcb.board.routing.checker;
    config.file = true;
    config.health = true;
    config.master = true;
    config.online.insert("DRC_TRACK_WIDTH".into());
    config.cap = 500;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("review.edaproj");
    eda_format::project_io::save_all(&path, &s).unwrap();
    let saved = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(saved.pcb.board.routing, s.pcb.board.routing);
    assert_eq!(forced(&saved), forced(&s));
    let mut e = Engine::new(saved);
    let mut p = s.pcb.board.routing;
    p.sets[0].force = false;
    e.execute(
        e.revision(),
        Command::SetRoutingPolicy { policy: p.clone() },
    )
    .unwrap();
    p.sets.clear();
    p.rules.retain(|r| r.set.is_none());
    let delete = Command::SetRoutingPolicy { policy: p };
    assert!(e.execute(e.revision(), delete.clone()).is_err());
    e.mark_saved(&[s.pcb.id]);
    e.execute(e.revision(), delete).unwrap();
    assert!(e.snapshot().pcb.board.routing.sets.is_empty());
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().pcb.board.routing.sets.len(), 1);
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: e.redo_tip().unwrap(),
        },
    )
    .unwrap();
    assert!(e.snapshot().pcb.board.routing.sets.is_empty());
}

#[test]
fn lower_global_max_and_mandatory_min_never_leak_into_force() {
    let mut s = board();
    let t = s.pcb.tracks[0].clone();
    let p = &mut s.pcb.board.routing;
    p.rules[1].width = Some([Some(Microns::whole(180)), None, None]);
    p.rules[2].set = None;
    p.rules[2].width = Some([None, None, Some(Microns::whole(190))]);
    let target = |s: &ProjectState| forced(s).iter().filter(|f| f.object_ids == [t.id]).count();
    assert_eq!(target(&s), 0);
    assert!(
        checks::drc(&s)
            .iter()
            .any(|f| f.object_ids == [t.id] && f.rule_id == "DRC_TRACK_WIDTH_MAX")
    );
    let p = &mut s.pcb.board.routing;
    p.rules[2].width = Some([None, None, Some(Microns::whole(400))]);
    p.rules.push(Rule {
        manufacturing: true,
        imported: true,
        name: "Process".into(),
        width: Some([Some(Microns::whole(350)), None, None]),
        ..Default::default()
    });
    assert_eq!(target(&s), 0);
    assert_eq!(
        physical::settings(&s, t.net_id, t.layer.bit()).default_track_width,
        Microns::whole(350).native()
    );
    let mut invalid = s.pcb.board.routing.clone();
    invalid.rules.last_mut().unwrap().set = Some(invalid.sets[0].id);
    invalid.rules.last_mut().unwrap().id = Some(Id::new_v4());
    assert!(invalid.validate(&s.pcb).is_err());
    let mut invalid = s.pcb.board.routing.clone();
    invalid.rules[1].set = Some(Id::new_v4());
    assert!(invalid.validate(&s.pcb).is_err());
    invalid.rules[1].set = None;
    invalid.rules[1].id = invalid.rules[2].id;
    assert!(invalid.validate(&s.pcb).is_err());
}
#[test]
fn masked_inverted_force_and_unknown_checks_are_rejected() {
    let mut s = board();
    let p = &mut s.pcb.board.routing;
    p.rules[0].width.as_mut().unwrap()[2] = Some(Microns::whole(600));
    p.rules[2].width = Some([None, None, Some(Microns::whole(220))]);
    let mut e = Engine::new(board());
    assert!(
        e.execute(
            e.revision(),
            Command::SetRoutingPolicy { policy: p.clone() }
        )
        .is_err()
    );
    assert!(batch::run(&s).incomplete);
    s.pcb
        .board
        .routing
        .checker
        .disabled
        .insert("DRC_TRACK_WIDTH_MAX".into());
    assert!(s.pcb.board.routing.validate(&s.pcb).is_err());
    s.pcb.board.routing.rules[2].disabled = true;
    s.pcb.board.routing.validate(&s.pcb).unwrap();
    s.pcb
        .board
        .routing
        .checker
        .disabled
        .insert("DRC_TRACK_WIDH".into());
    assert!(s.pcb.board.routing.validate(&s.pcb).is_err());
    s.pcb.board.routing.checker.disabled.clear();
    s.pcb
        .board
        .routing
        .checker
        .online
        .insert("DRC_NOT_A_CHECK".into());
    assert!(s.pcb.board.routing.validate(&s.pcb).is_err());
}
#[test]
fn file_requires_explicit_unrestricted_fields() {
    let s = board();
    let file = files::export(&s.pcb, &s.pcb.board.routing, &BTreeSet::from([1])).unwrap();
    let value = serde_json::to_value(file).unwrap();
    serde_json::from_value::<files::File>(value.clone()).unwrap();
    for key in ["net", "class", "component", "layer"] {
        let mut bad = value.clone();
        bad["widths"][0]
            .as_object_mut()
            .unwrap()
            .remove(key)
            .unwrap();
        assert!(serde_json::from_value::<files::File>(bad).is_err(), "{key}");
    }
}
#[test]
fn duplicate_shelf_labels_disambiguated_by_id_and_position() {
    let mut s = board();
    let mut z = Polygon::new(
        Layer::TopCopper,
        Zone::Pour(s.pcb.nets[0].id),
        s.pcb.board.outline.clone(),
    );
    z.shelved = true;
    let mut other = z.clone();
    other.id = Id::from_u128(z.id.as_u128() ^ 1);
    s.pcb.board.pours.polygons = vec![z, other];
    let issues = health::inspect(&s);
    assert_ne!(issues[0].label, issues[1].label);
    assert!(issues[0].label.contains(" mm"));
}

#[test]
fn saved_force_blocks_both_release_routes_without_a_report_link() -> anyhow::Result<()> {
    use eda_engine::{
        outputs::Edit,
        release::{self, Config, DataSet, Kind},
    };
    use eda_model::{ProjectRevision, outputs::Generator::Gerber};
    let root = tempfile::tempdir()?;
    let path = root.path().join("design.cfproj");
    let mut e = Engine::new(board());
    e.execute(
        e.revision(),
        Command::EditOutputs {
            edit: Edit::SetLinks {
                links: vec![Gerber],
            },
        },
    )?;
    let mut s = e.snapshot().clone();
    let config = Config {
        destination: root.path().join("new"),
        zip: false,
        sources: "Sources".into(),
        sets: vec![DataSet {
            kind: Kind::Fabrication,
            variant: None,
            child: "Fab".into(),
            jobs: vec![eda_engine::outputs::profile(&s).id],
        }],
    };
    for (suspended, expected) in [(false, "Force Checked MyManufacturer"), (true, "suspended")] {
        s.pcb.board.routing.sets[0].disabled = suspended;
        eda_format::project_io::save_all(&path, &s)?;
        let saved = eda_format::project_io::load_project(&path)?;
        for bypass in [false, true] {
            let err = release::prepare(
                &saved,
                &path,
                ProjectRevision::new_session(),
                config.clone(),
                bypass,
                |stage| {
                    assert!(!stage.starts_with("Generate"));
                    Ok(())
                },
            )
            .err()
            .expect("required DRC")
            .to_string();
            assert!(err.contains(expected), "{err}");
            assert!(!config.destination.exists());
        }
    }
    Ok(())
}
