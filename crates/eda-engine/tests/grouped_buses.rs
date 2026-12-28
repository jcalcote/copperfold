//! Project-owned Pair, based on the KiCad CLI XML controls in M8I.
#[path = "support/bus.rs"]
#[allow(dead_code)]
mod fixture;
use eda_engine::{Command, Engine, bus, checks, connectivity, eco, kicad_project};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    Id, Point, ProjectState,
    project::{BusAlias, BusOptions},
    routing::NetClass,
};
use std::fs;
const ROOT: &str = include_str!("../../../fixtures/kicad_buses/Pair.kicad_sch");
const SUB: &str = include_str!("../../../fixtures/kicad_buses/Sub.kicad_sch");
fn pair(root: &str, child: &str, board: bool) -> ProjectState {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("Pair.kicad_sch");
    fs::write(&f, root).unwrap();
    fs::write(dir.path().join("Sub.kicad_sch"), child).unwrap();
    let path = if board {
        let project = f.with_extension("kicad_pro");
        fs::write(
            &project,
            include_str!("../../../fixtures/kicad_buses/Pair.kicad_pro"),
        )
        .unwrap();
        fs::write(
            f.with_extension("kicad_pcb"),
            include_str!("../../../fixtures/kicad_buses/Pair.kicad_pcb"),
        )
        .unwrap();
        project
    } else {
        f
    };
    kicad_project::convert_project(&path).unwrap().0
}
fn reopen(s: &ProjectState) -> ProjectState {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join(format!("{}.cfproj", s.manifest.name));
    save_all(&f, s).unwrap();
    load_project(&f).unwrap()
}
fn pairs(s: &ProjectState) -> Vec<String> {
    let mut groups = vec![];
    for n in connectivity::compile(s) {
        if n.pins.len() < 2 {
            continue;
        }
        let mut ids = n
            .pins
            .iter()
            .map(|p| {
                let c = s
                    .schematic
                    .components
                    .iter()
                    .find(|c| c.id == p.component_id)
                    .unwrap();
                format!("{}.{}", c.designator, p.number)
            })
            .collect::<Vec<_>>();
        ids.sort();
        groups.push(ids.join(","));
    }
    groups.sort();
    groups
}
fn settings(options: BusOptions) -> Command {
    Command::SetProjectOptions {
        references: None,
        automatic: None,
        buses: Some(options),
        net_colors: None,
        parameters: None,
        modes: Default::default(),
    }
}
fn update(e: &mut Engine) {
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert!(
        !proposal.rows.is_empty() && proposal.rows.iter().all(|r| r.valid),
        "{:?}",
        proposal.rows
    );
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}

#[test]
fn shared_alias_review_history_and_generated_members_survive_offline() {
    let s = reopen(&pair(ROOT, SUB, true));
    let mut options = s.manifest.bus_options();
    let alias = &options.aliases[0];
    assert_eq!(alias.owner, "Pair.kicad_sch");
    assert_eq!(alias.members, ["DP", "DN"]);
    assert_eq!(bus::alias_uses(&s.schematic, &s.symbols, "USB").len(), 3);
    assert_eq!(pairs(&s), ["R1.1,R2.1", "R1.2,R2.2"]);
    let mut e = Engine::new(s);
    let before = e.revision();
    assert!(eco::propose(e.snapshot(), before).rows.is_empty());
    let imported = e.snapshot().pcb.board.routing.clone();
    options.aliases[0].members[0] = "X".into();
    let transaction_id = e
        .execute(before, settings(options.clone()))
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(pairs(e.snapshot()), ["R1.2,R2.2"]);
    assert!(e.execute(before, settings(options.clone())).is_err());
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(pairs(e.snapshot()).len(), 2);
    e.execute(e.revision(), Command::Redo { transaction_id })
        .unwrap();
    assert_eq!(pairs(e.snapshot()).len(), 1);
    options.aliases[0].members = vec!["DN".into(), "DP".into()];
    options.harnesses = true;
    e.execute(e.revision(), settings(options.clone())).unwrap();
    update(&mut e);
    let mut s = reopen(e.snapshot());
    let routing = &s.pcb.board.routing;
    assert_eq!(routing.rules, imported.rules);
    assert_eq!(&routing.classes[..imported.classes.len()], imported.classes);
    assert_eq!(routing.generated_classes.len(), 1);
    let generated = routing.classes.last().unwrap();
    assert_eq!(generated.name, "HOST");
    assert_eq!(generated.nets.len(), 2);
    assert!(s.pcb.nets.iter().all(|n| generated.nets.contains(&n.id)));
    let mut forged = routing.clone();
    forged.classes.last_mut().unwrap().nets.clear();
    assert!(
        e.execute(e.revision(), Command::SetRoutingPolicy { policy: forged })
            .is_err()
    );
    options.harnesses = false;
    s.manifest.set_bus_options(&options);
    s.pcb.board.routing.rules.push(eda_model::routing::Rule {
        name: "Bus width".into(),
        class: Some("HOST".into()),
        clearance: Some(eda_model::Microns::whole(150)),
        ..Default::default()
    });
    let review = eco::propose(&s, e.revision());
    assert!(
        review
            .rows
            .iter()
            .any(|r| !r.valid && r.reason.as_ref().unwrap().contains("HOST"))
    );
    e.execute(e.revision(), settings(options)).unwrap();
    update(&mut e);
    assert_eq!(e.snapshot().pcb.board.routing, imported);
}

#[test]
fn mapped_member_keys_and_scalar_boundary() {
    for (fields, a, b, expected) in [
        ("DN DP", "DN", "DP", vec!["R1.1,R2.2", "R1.2,R2.1"]),
        ("Dp DN", "Dp", "DN", vec!["R1.2,R2.2"]),
        ("P N", "P", "N", vec![]),
        ("DN", "DN", "DN", vec!["R1.2,R2.1,R2.2"]),
    ] {
        let root = ROOT.replace("DEV{USB}", &format!("DEV{{{fields}}}"));
        let child = SUB
            .replace("DEV{USB}", &format!("DEV{{{fields}}}"))
            .replace("DEV.DP", "TEMP")
            .replace("DEV.DN", &format!("DEV.{b}"))
            .replace("TEMP", &format!("DEV.{a}"));
        assert_eq!(pairs(&reopen(&pair(&root, &child, false))), expected);
    }
    for (vector, n) in [("D[0..1]", 0), ("D[1..0]", 2)] {
        let convert = |s: &str| {
            s.replace("DEV{USB}", &format!("DEV{{{vector}}}"))
                .replace("HOST{USB}", "HOST{D[1..0]}")
                .replace(".DP", ".D1")
                .replace(".DN", ".D0")
        };
        assert_eq!(pairs(&pair(&convert(ROOT), &convert(SUB), false)).len(), n);
    }
    let scalar = include_str!("../../../fixtures/kicad_names/Pair.kicad_sch");
    for name in ["IO{A B}", "A[3..0]"] {
        let source = scalar.replace("Data", name).replace("DATA", name);
        assert_eq!(pairs(&pair(&source, SUB, false)).len(), 2);
    }
    assert_eq!(
        pairs(&pair(
            &scalar.replace("Data", "IO{A B}").replace("DATA", "IO{B A}"),
            SUB,
            false
        ))
        .len(),
        1
    );
}

#[test]
fn shared_alias_ambiguity_cycles_and_expansion() {
    let alias = |name: &str, owner: &str, members: &[&str]| BusAlias {
        name: name.into(),
        owner: owner.into(),
        members: members.iter().map(|m| (*m).into()).collect(),
    };
    let mut definitions = vec![
        alias("USB", "a", &["D_P", "D_N"]),
        alias("USB", "b", &["D_N", "D_P"]),
    ];
    bus::validate_aliases(&definitions).unwrap();
    let expr = bus::expression("X{USB A{space}B ~{OE} D[1..0]}", &definitions).unwrap();
    assert_eq!(
        expr.members,
        ["X.D_P", "X.D_N", "X.A", "X.B", "X.~{OE}", "X.D1", "X.D0"]
    );
    definitions[1].members.pop();
    assert!(bus::validate_aliases(&definitions).is_err());
    assert!(bus::expression("{USB}", &definitions).is_err());
    let cycle = [alias("A", "a", &["B"]), alias("B", "b", &["A"])];
    bus::validate_aliases(&cycle).unwrap();
    assert_eq!(bus::expression("{A}", &cycle).unwrap().members, ["B"]);
    for expr in [
        "{}",
        "{A A}",
        "{A[0..65536]}",
        "{A[0..4] A2}",
        "{D[0..]}",
        "{A",
    ] {
        assert!(bus::expression(expr, &[]).is_err(), "{expr}");
    }
    let child = SUB.replace(
        "(symbol(lib_id",
        r#"(bus_alias "USB" (members "DP" "XX"))(symbol(lib_id"#,
    );
    let s = reopen(&pair(ROOT, &child, false));
    assert!(pairs(&s).is_empty());
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.explanation.contains("Conflicting alias"))
    );
}

#[test]
fn native_section_classes_and_conflicts() {
    let mut s = fixture::build();
    let parent = &mut s.schematic.sheets[0];
    let mut branch = parent.buses[0].clone();
    branch.id = Id::new_v4();
    let tee = Point::new(branch.vertices[1].x, branch.vertices[1].y + 2_000_000);
    let end = Point::new(tee.x + 4_000_000, tee.y);
    branch.vertices = vec![tee, end];
    parent.buses.push(branch);
    let mut label = s
        .schematic
        .labels
        .iter()
        .find(|l| l.name == "D[0..3]")
        .unwrap()
        .clone();
    label.id = Id::new_v4();
    label.name = "D[1..2]".into();
    label.position = end;
    s.schematic.labels.insert(0, label);
    s.manifest.set_bus_options(&BusOptions {
        buses: true,
        sections: true,
        ..Default::default()
    });
    s.pcb.board.routing.classes.push(NetClass {
        name: "Manual".into(),
        nets: vec![s.pcb.nets[0].id],
    });
    let mut e = Engine::new(s);
    update(&mut e);
    let mut s = reopen(e.snapshot());
    let classes = &s.pcb.board.routing.classes;
    assert_eq!(classes.len(), 3);
    assert_eq!(classes[0].name, "Manual");
    assert_eq!(classes[1].nets.len(), 4);
    assert_eq!(classes[2].name, "D[1..2]");
    let mut names = s
        .pcb
        .nets
        .iter()
        .filter(|n| classes[2].nets.contains(&n.id))
        .map(|n| n.name.as_str())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, ["D1", "D2"]);
    s.schematic.labels[0].name = "D[2..1]".into();
    assert!(checks::erc(&s).iter().any(|f| f.rule_id == "ERC_BUS_ORDER"));
    s.schematic.labels[0].name = "D[1..4]".into();
    assert!(checks::erc(&s).iter().any(|f| f.rule_id == "ERC_BUS"));
    s.schematic.labels.remove(0);
    let mut e = Engine::new(s);
    update(&mut e);
    assert_eq!(e.snapshot().pcb.board.routing.classes.len(), 2);
}

#[test]
fn imported_tee_conflicts_do_not_produce_sections() {
    let root = ROOT
        .replace("HOST{USB}", "D[15..0]")
        .replace("HOST.DP", "D8")
        .replace("HOST.DN", "D0");
    let mut root = root.split("(sheet(at").next().unwrap().to_string();
    root.push_str(
        r#"(bus(pts(xy 63.5 60.96)(xy 63.5 73.66)))(label "D[15..8]"(at 63.5 73.66 0)))"#,
    );
    let s = pair(&root, SUB, false);
    assert!(pairs(&s).is_empty());
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.explanation.contains("Conflicting KiCad"))
    );
}

#[test]
fn graphical_entries_are_optional_and_global_scope_is_explicit() {
    let no_entries = |s: &str| {
        s.replace("(bus_entry(at 48.26 58.42)(size 2.54 2.54))(bus_entry(at 53.34 58.42)(size 2.54 2.54))","")
    };
    let connected = ["R1.1,R2.1", "R1.2,R2.2"];
    assert_eq!(
        pairs(&pair(&no_entries(ROOT), &no_entries(SUB), false)),
        connected
    );
    let bare = ROOT
        .replace(r#"(label "HOST{USB}"(at 63.5 60.96 0))"#, "")
        .replace("HOST.", "DEV.");
    assert_eq!(pairs(&pair(&bare, SUB, false)), connected);
    let child = format!(
        "{}(hierarchical_label{}",
        SUB.split("(bus_entry").next().unwrap(),
        SUB.split_once("(hierarchical_label").unwrap().1
    );
    assert_eq!(pairs(&pair(ROOT, &child, false)), connected);
    let a = ROOT
        .replace("HOST", "DEV")
        .replace(r#"pin "DEV{USB}""#, r#"pin "OTHER""#);
    let b = SUB.replace("(hierarchical_label", "(label");
    assert!(pairs(&pair(&a, &b, false)).is_empty());
    let global = |s: &str| s.replace(r#"(label "DEV{USB}""#, r#"(global_label "DEV{USB}""#);
    assert_eq!(pairs(&pair(&global(&a), &global(&b), false)), connected);
    let mut s = pair(ROOT, SUB, true);
    let mut second = s
        .schematic
        .labels
        .iter()
        .find(|l| l.name == "HOST{USB}")
        .unwrap()
        .clone();
    second.id = Id::new_v4();
    second.name = "HOST{X Y}".into();
    second.position.x += 10000;
    s.schematic.labels.push(second);
    let blocked = eco::propose(&s, eda_model::ProjectRevision::new_session());
    assert!(
        blocked
            .unavailable
            .unwrap()
            .contains("pin membership unverified")
    );
    s.schematic.labels.pop();
    assert!(
        eco::propose(&s, eda_model::ProjectRevision::new_session())
            .rows
            .is_empty()
    );
}

#[test]
fn generated_class_collisions_are_qualified_or_blocked() {
    let mut s = pair(ROOT, SUB, true);
    let mut options = s.manifest.bus_options();
    options.harnesses = true;
    s.manifest.set_bus_options(&options);
    s.pcb.board.routing.classes.push(NetClass {
        name: "host".into(),
        nets: vec![],
    });
    let proposal = eco::propose(&s, eda_model::ProjectRevision::new_session());
    assert!(proposal.rows.iter().any(|r| {
        !r.valid
            && r.reason
                .as_ref()
                .unwrap()
                .contains("conflicting class HOST")
    }));
    // Both sheets now have an independently labeled HOST. No shared entry.
    s.pcb.board.routing.classes.pop();
    s.schematic.sheets[0].symbols[0].entries.clear();
    let page = &mut s.schematic.sheets[1];
    page.ports.clear();
    let mut other = s
        .schematic
        .labels
        .iter()
        .find(|l| l.name == "HOST{USB}")
        .unwrap()
        .clone();
    other.id = Id::new_v4();
    other.sheet_id = page.id;
    for l in &mut s.schematic.labels {
        l.name = l.name.replace("DEV.", "HOST.");
    }
    s.schematic.labels.push(other);
    let proposal = eco::propose(&s, eda_model::ProjectRevision::new_session());
    let names = proposal
        .rows
        .iter()
        .find_map(|r| match &r.operation {
            eco::EcoOperation::GeneratedClasses { updates, .. } => {
                Some(updates.iter().map(|c| c.name.as_str()).collect::<Vec<_>>())
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(names, ["Pair/Child/HOST", "Pair/HOST"]);
}

#[test]
fn disjoint_branch_interfaces_only_carry_their_own_members() {
    use eda_model::stack::native_um as u;
    let mut s = fixture::build();
    let point = |x, y| Point::new(u(x), u(y));
    for page in &mut s.schematic.sheets {
        let parent = !page.symbols.is_empty();
        let side = if parent { 150000 } else { 100000 };
        page.buses[0].vertices = vec![point(125000, 76000), point(125000, 98000)];
        let mut template = if parent {
            page.symbols[0].entries.remove(0)
        } else {
            page.ports.remove(0)
        };
        for (y, name) in [(78000, "D[0..1]"), (82000, "D[2..3]")] {
            let mut run = page.buses[0].clone();
            run.id = Id::new_v4();
            run.vertices = vec![point(125000, y), point(side, y)];
            page.buses.push(run);
            let mut label = s
                .schematic
                .labels
                .iter()
                .find(|l| l.name == "D[0..3]" && l.sheet_id == page.id)
                .unwrap()
                .clone();
            label.id = Id::new_v4();
            label.name = name.into();
            label.position = point((side + 125000) / 2, y);
            s.schematic.labels.push(label);
            template.id = Id::new_v4();
            template.name = name.into();
            template.position = point(side, y);
            if parent {
                page.symbols[0].entries.push(template.clone())
            } else {
                page.ports.push(template.clone())
            }
        }
    }
    assert_eq!(pairs(&s).len(), 4);
    let second = s.schematic.sheets[0].symbols[0].entries.pop().unwrap();
    assert_eq!(pairs(&s), ["J1.A1,J2.A1", "J1.B1,J2.B1"]);
    s.schematic.sheets[0].symbols[0].entries.push(second);
    let child = s.schematic.sheets[1].id;
    let mut wire = s
        .schematic
        .wires
        .iter()
        .find(|w| w.sheet_id == child)
        .unwrap()
        .clone();
    wire.id = Id::new_v4();
    wire.vertices = vec![point(110000, 82000), point(110000, 84000)];
    let mut l = s
        .schematic
        .labels
        .iter()
        .find(|l| l.name == "D0")
        .unwrap()
        .clone();
    l.id = Id::new_v4();
    l.sheet_id = child;
    l.position = wire.vertices[1];
    s.schematic.labels.push(l);
    s.schematic.wires.push(wire);
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.explanation.contains("D0 is outside D[2..3]"))
    );
}

#[test]
fn class_replacement_and_clipboard_keep_alias_references() {
    use eda_engine::schematic_selection::{Block, Transform};
    let mut s = pair(ROOT, SUB, true);
    let mut options = s.manifest.bus_options();
    options.harnesses = true;
    s.manifest.set_bus_options(&options);
    let mut e = Engine::new(s);
    let stale = eco::propose(e.snapshot(), e.revision());
    update(&mut e);
    let enabled_row_ids = stale.rows.iter().map(|r| r.id).collect();
    assert!(
        e.execute(
            e.revision(),
            Command::ApplyEco {
                proposal: stale,
                enabled_row_ids
            }
        )
        .is_err()
    );
    let mut s = e.snapshot().clone();
    for l in &mut s.schematic.labels {
        l.name = l.name.replace("HOST", "CPU")
    }
    let mut e = Engine::new(s);
    update(&mut e);
    let mut s = reopen(e.snapshot());
    assert!(s.pcb.board.routing.generated_classes.contains_key("CPU"));
    assert!(!s.pcb.board.routing.generated_classes.contains_key("HOST"));
    let page = &s.schematic.sheets[0];
    let sheet = page.id;
    let mut ids = page
        .buses
        .iter()
        .filter(|b| !b.entry)
        .map(|b| b.id)
        .collect::<Vec<_>>();
    ids.push(
        s.schematic
            .labels
            .iter()
            .find(|l| l.name == "CPU{USB}")
            .unwrap()
            .id,
    );
    let block = Block::capture(&s, &ids).unwrap();
    let block: Block = serde_json::from_str(&serde_json::to_string(&block).unwrap()).unwrap();
    block
        .paste(
            &mut s,
            sheet,
            Transform {
                anchor: Point::default(),
                destination: Point::new(0, 5_000_000),
                rotation: 0,
            },
            false,
        )
        .unwrap();
    let s = reopen(&s);
    assert_eq!(bus::alias_uses(&s.schematic, &s.symbols, "USB").len(), 4);
}

// KiCad 10.0.6 XML. The alias parser reads one literal member per
// S-expression field, but an inline group splits after unescaping.
#[test]
fn imported_group_tokens_and_literal_alias_members_remain_distinct() {
    for (alias, member, tap, connected) in [
        (true, "A{space}P", "A P", false),
        (true, "A{space}P", "A{space}P", false),
        (true, "A{space}P", "A{brace}space}P", true),
        (true, "A P", "A P", true),
        (true, "A P", "A{space}P", true),
        (true, "A{slash}P", "A/P", true),
        (true, "A{colon}P", "A:P", false),
        (false, "A{space}P", "A P", false),
        (false, "A{space}P", "A{space}P", false),
        (false, "A{space}P", "A", true),
        (false, "A{space}P", "P", true),
        (false, "A{slash}P", "A/P", true),
        (false, "A{tab}P", "A{tab}P", true),
        (false, "A{colon}P", "A:P", true),
    ] {
        let modify = |source: &str| {
            let s = source.replace(".DP\"", &format!(".{tap}\""));
            if alias {
                s.replace("(members \"DP\"", &format!("(members \"{member}\""))
            } else {
                s.replace("{USB}", &format!("{{{member} DN}}"))
            }
        };
        let s = reopen(&pair(&modify(ROOT), &modify(SUB), false));
        let expected = if connected {
            vec!["R1.1,R2.1", "R1.2,R2.2"]
        } else {
            vec!["R1.2,R2.2"]
        };
        assert_eq!(pairs(&s), expected, "{alias} {member} {tap}");
    }
}

#[test]
fn alias_member_matching_a_definition_is_literal_and_detached_ports_count() {
    let root = ROOT.replace(
        r#"(members "DP" "DN")"#,
        r#"(members "PAIR"))(bus_alias "PAIR"(members "DP" "DN")"#,
    );
    for (left, right, connected) in [
        ("USB", "USB", false),
        ("PAIR", "USB", false),
        ("USB", "DP DN", false),
        ("PAIR", "DP DN", true),
    ] {
        let a = root
            .replace("HOST{USB}", &format!("HOST{{{left}}}"))
            .replace("DEV{USB}", &format!("DEV{{{right}}}"));
        let b = SUB.replace("DEV{USB}", &format!("DEV{{{right}}}"));
        let s = reopen(&pair(&a, &b, false));
        assert_eq!(pairs(&s).len(), if connected { 2 } else { 0 });
        assert_eq!(
            bus::alias_uses(&s.schematic, &s.symbols, "PAIR").len(),
            usize::from(left == "PAIR")
        );
    }
    let s = pair(
        &root.replace("HOST.DP", "HOST.PAIR"),
        &SUB.replace("DEV.DP", "DEV.PAIR"),
        false,
    );
    assert_eq!(pairs(&s), ["R1.1,R2.1"]);
    let child = format!(
        "{}(hierarchical_label{}",
        SUB.split("(bus_entry").next().unwrap(),
        SUB.split_once("(hierarchical_label").unwrap().1
    );
    let s = reopen(&pair(ROOT, &child, false));
    let uses = bus::alias_uses(&s.schematic, &s.symbols, "USB");
    assert_eq!(uses.len(), 3);
    assert!(
        uses.iter()
            .any(|u| u.contains("Child") && u.contains("DEV{USB}"))
    );
}

#[test]
fn self_named_alias_members_are_literal_and_allow_class_updates() {
    let a = ROOT.replace("USB", "DP");
    let b = SUB.replace("USB", "DP");
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("Pair.kicad_sch");
    fs::write(&f, &a).unwrap();
    fs::write(dir.path().join("Sub.kicad_sch"), &b).unwrap();
    let (_, report) = kicad_project::convert_project(&f).unwrap();
    assert!(
        report
            .notices
            .iter()
            .any(|n| n.contains("DP as a literal member"))
    );
    let s = reopen(&pair(&a, &b, true));
    assert_eq!(pairs(&s), ["R1.1,R2.1", "R1.2,R2.2"]);
    let mut options = s.manifest.bus_options();
    options.harnesses = true;
    let mut e = Engine::new(s);
    e.execute(e.revision(), settings(options)).unwrap();
    update(&mut e);
}

// KiCad 10.0.6 XML, including both directions of a mixed interface.
#[test]
fn mapped_vector_offsets_and_mixed_group_interfaces() {
    let both = &["R1.1,R2.1", "R1.2,R2.2"][..];
    for (a, x, y, b, z, w, expected, mixed) in [
        ("D[1..0]", "D1", "D0", "X[1..0]", "X1", "X0", both, false),
        ("D[1..0]", "D1", "D0", "D[1..2]", "D2", "D1", both, false),
        ("D[2..3]", "D3", "D2", "X[7..6]", "X7", "X6", both, false),
        ("D[1..0]", "D1", "D0", "{D[1..0]}", "D1", "D0", both, true),
        (
            "D[1..0]",
            "D1",
            "D0",
            "{D1 D0}",
            "D1",
            "D0",
            &["R1.2,R2.1,R2.2"],
            true,
        ),
        (
            "D[1..0]",
            "D1",
            "D0",
            "DEV{X[2..1] A}",
            "DEV.X2",
            "DEV.A",
            both,
            true,
        ),
        ("D[1..0]", "D1", "D0", "D[0..3]", "D3", "D2", &[], false),
        (
            "HOST{D[1..0]}",
            "HOST.D1",
            "HOST.D0",
            "X[2..3]",
            "X3",
            "X2",
            both,
            true,
        ),
        (
            "HOST{D[1..0]}",
            "HOST.D1",
            "HOST.D0",
            "D[2..1]",
            "D2",
            "D1",
            &["R1.1,R2.1,R2.2"],
            true,
        ),
        (
            "HOST{X1 X0}",
            "HOST.X1",
            "HOST.X0",
            "Y[1..0]",
            "Y1",
            "Y0",
            &["R1.1,R2.2", "R1.2,R2.1"],
            true,
        ),
    ] {
        let root = ROOT
            .replace("HOST{USB}", a)
            .replace("DEV{USB}", b)
            .replace("HOST.DP", x)
            .replace("HOST.DN", y);
        let child = SUB
            .replace("DEV{USB}", b)
            .replace("DEV.DP", z)
            .replace("DEV.DN", w);
        let s = reopen(&pair(&root, &child, false));
        assert_eq!(pairs(&s), expected, "{a} to {b}");
        assert_eq!(
            checks::erc(&s)
                .iter()
                .any(|f| f.explanation.contains("mixed vector and group")),
            mixed,
            "{a} to {b}"
        );
    }
}
