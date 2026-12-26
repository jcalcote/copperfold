use super::*;
use eda_engine::fixture::power_io;
use eda_model::Point;

fn arguments(name: &str, data: Value) -> Result<Value> {
    contract::object(&find(name).unwrap().input_schema, data.as_object().unwrap())
        .map_err(anyhow::Error::msg)?;
    Ok(data)
}

#[test]
fn s11_contacts_not_spelling() -> Result<()> {
    let mut s = power_io();
    let sheet = s.schematic.sheets[0].id;
    let r = json!({"reference":"R1","pin":"2"});
    let d = json!({"reference":"D2","pin":"2"});
    let args = arguments(
        "eda.schematic_check",
        json!({"sheet_id":sheet,"groups":[[r,d]]}),
    )?;
    let check = |s: &ProjectState| schematic::inspect(s, &args);
    let good = check(&s)?;
    assert_eq!(good["matches"], true);
    assert_eq!(good["readability"], json!([]));
    let label = s
        .schematic
        .labels
        .iter()
        .find(|l| l.name == "LED_A")
        .unwrap()
        .clone();
    let i = s
        .schematic
        .wires
        .iter()
        .position(|w| {
            w.vertices[0].x == label.position.x
                && w.vertices[0].y < label.position.y
                && w.vertices[1].y > label.position.y
        })
        .unwrap();
    let wire = s.schematic.wires.remove(i);
    assert_eq!(check(&s)?["findings"][0]["kind"], "split");
    s.schematic.labels.retain(|l| l.name != "LED_A");
    for p in &wire.vertices {
        let q = Point::new(p.x + 100_000, p.y);
        s.schematic.wires.push(eda_model::Wire {
            id: Id::new_v4(),
            vertices: vec![*p, q],
            ..wire.clone()
        });
        s.schematic.labels.push(eda_model::NetLabel {
            id: Id::new_v4(),
            position: q,
            ..label.clone()
        });
    }
    let bad = check(&s)?;
    assert_eq!(bad["matches"], true);
    assert_eq!(bad["readability"][0]["kind"], "label_only");
    let wrong = schematic::inspect(
        &s,
        &json!({"sheet_id":sheet,"groups":[[r],[d],[{"reference":"Missing","pin":"1"}]]}),
    )?;
    for k in ["unintended", "joined", "unknown"] {
        assert!(
            wrong["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["kind"] == k)
        );
    }
    // A vertical interior tap joins both stubs.
    let p = wire.vertices[0];
    let q = wire.vertices[1];
    s.schematic.wires.push(eda_model::Wire {
        vertices: vec![Point::new(p.x + 50_000, p.y), Point::new(q.x + 50_000, q.y)],
        ..wire
    });
    assert_eq!(check(&s)?["readability"], json!([]));
    let mut duplicate = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "D2")
        .unwrap()
        .clone();
    duplicate.id = Id::new_v4();
    s.schematic.components.push(duplicate);
    assert!(check(&s).unwrap_err().to_string().contains("Ambiguous"));
    Ok(())
}

fn synthetic() -> Value {
    let model = sim::extraction::Diode {
        saturation: 2e-12,
        ideality: 1.8,
        resistance: 3.3,
    };
    let points=[0.01,0.1,1.,10.,30.,50.].into_iter().map(|ma|json!({
        "current":ma.to_string(),"voltage":model.voltage(ma*1e-3).to_string(),"withheld":ma==50.
    })).collect::<Vec<_>>();
    json!({"reference":"Synthetic fixture","revision":"A","page_figure":"1 Fig. 2","conditions":"Forward 27 °C","temperature":"27","amps":"mA","volts":"V","points":points})
}

#[test]
fn s11_curve_and_physical_handoff() -> Result<()> {
    let mut s = power_io();
    let target = s
        .schematic
        .components
        .iter()
        .find(|p| p.designator == "D2")
        .unwrap();
    let index = s
        .symbols
        .symbols
        .iter()
        .position(|p| p.id == target.symbol_id)
        .unwrap();
    s.symbols.symbols[index].import = Some(eda_model::schematic::ImportOrigin {
        parameters: Default::default(),
        references: Default::default(),
        datasheet_pdf: b"%PDF-test".to_vec(),
        bodies: vec![],
        spice_models: vec![],
        source_notice: None,
        step_model: None,
        alternate_footprint_ids: vec![],
        provider: "fixture".into(),
        device_key: "D2".into(),
        revision: "A".into(),
        prefix: "D".into(),
        footprint_id: target.footprint_id.unwrap(),
    });
    let rev = ProjectRevision::new_session();
    let setup = decode::<Setup>(
        &json!({"sources":[{"positive":"+5V","dc":5}],"probes":["LED_A"],
        "parts":[{"reference":"R1","model":"Resistor","positive":"1","negative":"2"}]}),
    )?;
    let mut args = arguments(
        "eda.simulation_fit_curve",
        json!({"expected_revision":rev,"setup":setup,"curve":synthetic(),"voltage_scale":"linear","current_scale":"log","reference":"D2","pins":["2","1"]}),
    )?;
    let mut session = Session::default();
    let fit = |session: &mut Session, args: &Value| session.fit(&s, rev, setup.clone(), args);
    let good = fit(&mut session, &args)?;
    assert!(good["held_out"]["max_abs_mv"].as_f64().unwrap() < 1.);
    let mut v = args["curve"]["points"][5]["voltage"]
        .as_str()
        .unwrap()
        .parse::<f64>()?;
    v += 0.04;
    args["curve"]["points"][5]["voltage"] = json!(v.to_string());
    let changed = fit(&mut session, &args)?;
    for k in ["is_amps", "n", "rs_ohms"] {
        assert_eq!(good[k], changed[k]);
    }
    assert!(changed["held_out"]["max_abs_mv"].as_f64().unwrap() > 35.);
    let mut request = arguments(
        "eda.simulation_draft",
        json!({"proposal":changed["proposal"],"expected_revision":rev,"request_review":true}),
    )?;
    request["proposal"]["curve"]["revision"] = json!("B");
    assert!(session.draft(&s, rev, &request).is_err());
    request["proposal"] = fit(&mut session, &args)?["proposal"].clone();
    let draft: Setup = decode(&session.draft(&s, rev, &request)?["draft"])?;
    assert_eq!(draft.parts[0], setup.parts[0]);
    let b = &draft.parts[1];
    assert!(b.instance.link.is_some());
    let sim::Model::Spice(m) = &b.model else {
        unreachable!()
    };
    assert!(!m.reviewed);
    assert!(
        sim::extraction::Recipe::reopen(&m.asset)?
            .description
            .contains("current log")
    );
    let (parts, targets) = sim::schematic_targets(&s);
    targets.check_link(b)?;
    assert!(targets.verify(&parts, &draft).is_err());
    let mut modified = s.clone();
    modified.symbols.symbols[index]
        .import
        .as_mut()
        .unwrap()
        .datasheet_pdf
        .push(1);
    let (_, stale) = sim::schematic_targets(&modified);
    assert!(
        stale
            .check_link(b)
            .unwrap_err()
            .to_string()
            .contains("datasheet")
    );
    let mut edited = b.clone();
    let sim::Model::Spice(m) = &mut edited.model else {
        unreachable!()
    };
    m.pins.swap(0, 1);
    assert!(targets.check_link(&edited).is_err());
    s.schematic
        .components
        .iter_mut()
        .find(|p| p.designator == "D2")
        .unwrap()
        .id = Id::new_v4();
    assert!(sim::schematic_targets(&s).1.check_link(b).is_err());
    Ok(())
}

#[test]
fn s11_verify_and_expiry() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("s11.cfproj");
    eda_format::project_io::save_all(&path, &power_io())?;
    let _host = Host::start(&path, SessionMode::Visible)?;
    let mcp = EdaMcp {
        client: Client::attach(&path)?,
        assist: Default::default(),
        routing: Default::default(),
        update_review: Default::default(),
    };
    let call = |name: &str, v: Value| {
        mcp.call(name, v.as_object().unwrap().clone())
            .map(|r| r.structured_content.unwrap())
            .map_err(anyhow::Error::msg)
    };
    let rev = call("eda.simulation_inspect", json!({}))?["project_revision"].clone();
    let setup: Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/simulation/power-io-sweep.edasim"
    ))?;
    let verify = |v: &Value| {
        call(
            "eda.simulation_verify",
            json!({"expected_revision":rev,"setup":v}),
        )
    };
    let ok = verify(&setup)?;
    assert_eq!(ok["ready"], true, "{ok}");
    let mut bad = setup.clone();
    bad["parts"][0]["model"]["Spice"]["reviewed"] = json!(false);
    assert_eq!(verify(&bad)?["ready"], false);
    assert!(
        call(
            "eda.simulation_experiment",
            json!({"expected_revision":rev,"verification":ok["verification"]})
        )
        .is_err()
    );
    assert!(verify(&json!({"parts":[{"unknown":true}]})).is_err());
    assert!(verify(&json!({"sources":[["positional"]]})).is_err());
    if std::process::Command::new(sim::solver())
        .arg("--version")
        .output()
        .is_err()
    {
        return Ok(());
    }
    let id = verify(&setup)?["verification"].clone();
    let run = call(
        "eda.simulation_experiment",
        json!({"expected_revision":rev,"verification":id}),
    )?;
    let measure = |a: &str, i: usize| {
        call(
            "eda.simulation_measure",
            json!({"expected_revision":rev,"analysis":a,"pass":i,"run_id":run["run_id"]}),
        )
    };
    assert!(measure("Ac", 0).is_err());
    assert!(measure("OperatingPoint", 5).is_err());
    let row = measure("OperatingPoint", 2)?;
    assert_eq!(
        row["plot"]["varied"],
        run["studies"]["OperatingPoint"]["passes"][2]["plot"]["varied"]
    );
    assert_eq!(row["violations"], json!([]));
    assert!(
        !measure("OperatingPoint", 0)?["violations"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    verify(&setup)?;
    assert!(measure("OperatingPoint", 2).is_err());
    Ok(())
}

#[test]
fn s11_setup_matches_schema() -> Result<()> {
    for tool in [
        "eda.simulation_verify",
        "eda.simulation_fit_curve",
        "eda.simulation_inspect",
    ] {
        let schema = &find(tool).unwrap().input_schema;
        assert_eq!(schema["$defs"]["Point"]["additionalProperties"], false);
    }
    for invalid in [
        json!({"enabled":["Ac","Ac"]}),
        json!({"analysis":{"OperatingPoint":null}}),
        json!({"enabled":[{"Transient":null}]}),
        json!({"parts":[{"reference":"R1","positive":"1","negative":"2","model":{"Resistor":null}}]}),
        json!({"display":{"offsets":{"probe":{"x":10,"y":2,"unit":"m"}}}}),
        json!({"disabled_probes":["A","A"]}),
        json!({"variation":{"distribution":{"Uniform":null}}}),
        json!({"pin_modes":{"P":{"Power":null}}}),
    ] {
        assert!(setup_input(&invalid).is_err(), "{invalid}");
    }
    setup_input(
        &json!({"analysis":"Ac","enabled":["Ac","Transient"],"display":{"offsets":{"probe":{"x":10,"y":2}}},"parts":[{"reference":"R1","positive":"1","negative":"2","model":"Resistor"}]}),
    )?;
    Ok(())
}
