use super::*;
use sim::{data::digest, spice};

pub(super) fn inspect(s: &ProjectState, setup: &Setup) -> Result<Value> {
    let (parts, targets) = sim::scoped_targets(s, &setup.scope);
    let mut rows = BTreeMap::new();
    for (name, part) in &parts {
        let mut candidates = vec![];
        for asset in targets.models.get(name).into_iter().flat_map(|v| v.iter()) {
            let entry = match spice::Assignment::suggest(asset.clone(), part) {
                Ok(m) => json!({"terminals":spice::definition(asset)?.terminals,"assignment":m}),
                Err(e) => json!({"asset":asset,"issue":format!("{e:#}")}),
            };
            candidates.push(entry);
        }
        let pkg = targets.packages.get(name);
        let sections=pkg.into_iter().flat_map(|p|&p.sections).map(|(n,unit)|json!({
            "unit":n,"component_id":unit.component,"symbol_id":unit.symbol.id,"sheet":unit.sheet,
            "datasheet_sha256":unit.datasheet_sha256(),"simulation_only":unit.symbol.simulation_only(),"no_connect":unit.nc,
            "pins":unit.symbol.pins.iter().map(|p|json!({"symbol_pin_id":p.id,"number":p.number,"name":p.name,"unavailable":unit.unavailable(p)})).collect::<Vec<_>>()
        })).collect::<Vec<_>>();
        let mut suggested =
            sim::Binding::suggest(name, part).filter(|b| !matches!(b.model, sim::Model::Diode(_)));
        if let Some(model) = targets.passive_model(name)
            && part.pins.len() == 2
        {
            let mut b = sim::Binding::suggest("R", part).unwrap();
            b.reference = name.clone();
            b.model = model.clone();
            suggested = Some(b);
        }
        if targets.has_source_model(name) {
            suggested = None;
        }
        rows.insert(name,json!({"physical_id":pkg.map(|p|p.physical),"sections":sections,"models":candidates,"passive_suggestion":suggested,
            "source":targets.devices.get(name).map(|d|json!({"maker":d.maker,"mpn":d.mpn,"package":d.package}))}));
    }
    let assignments = setup
        .parts
        .iter()
        .map(|b| {
            let skipped = targets.circuit.skipped.contains(&b.reference);
            let issue = if skipped {
                None
            } else {
                parts
                    .get(&b.reference)
                    .context("Missing or ambiguous part")
                    .and_then(|p| targets.check_assignment(p, b))
                    .err()
                    .map(|e| format!("{e:#}"))
            };
            json!({"binding":b,"skipped":skipped,"issue":issue})
        })
        .collect::<Vec<_>>();
    Ok(
        json!({"scope":setup.scope,"parts":parts,"details":rows,"assignments":assignments,
        "sources":setup.sources,"stimuli":setup.stimuli,"circuit":targets.summary(&parts,setup),
        "skipped":targets.circuit.skipped,"errors":targets.circuit.errors,"ambiguous_nets":targets.circuit.ambiguous,
        "nodes":targets.circuit.nodes,"analyses":setup.analyses()}),
    )
}

pub(super) struct Verified {
    id: Id,
    revision: ProjectRevision,
    setup: Setup,
    inputs: String,
}
pub(super) struct Run {
    revision: ProjectRevision,
    id: Id,
    result: Value,
}
fn studies(
    targets: &sim::Targets,
    parts: &sim::Catalog,
    setup: &Setup,
) -> Result<BTreeMap<Analysis, sim::Deck>> {
    let selected = setup.analyses();
    ensure!(!selected.is_empty(), "Enable at least one analysis");
    let mut decks = BTreeMap::new();
    for a in selected {
        decks.insert(
            a,
            targets.study(parts, setup, a).with_context(|| a.title())?,
        );
    }
    Ok(decks)
}
fn inputs(
    parts: &sim::Catalog,
    setup: &Setup,
    decks: &BTreeMap<Analysis, sim::Deck>,
) -> Result<String> {
    let hashes = decks
        .iter()
        .map(|(a, d)| Ok((*a, digest(&d.inputs())?)))
        .collect::<Result<Vec<_>>>()?;
    digest(&(parts, setup, hashes))
}
impl Session {
    pub(super) fn verify(
        &mut self,
        s: &ProjectState,
        rev: ProjectRevision,
        setup: Setup,
    ) -> Result<Value> {
        self.verified = None;
        self.run = None;
        let (parts, targets) = sim::scoped_targets(s, &setup.scope);
        let unmodeled = parts
            .keys()
            .filter(|name| !setup.parts.iter().any(|b| &b.reference == *name))
            .collect::<Vec<_>>();
        let model_issues = setup
            .parts
            .iter()
            .filter_map(|b| {
                let p = parts.get(&b.reference)?;
                let err = targets.check_assignment(p, b).err()?;
                Some(format!("{} · Edit Model · {err:#}", b.reference))
            })
            .collect::<Vec<_>>();
        let mut result = json!({"unmodeled":unmodeled,"model_issues":model_issues,"electrical":targets.circuit.electrical,"scope":setup.scope,"analyses":setup.analyses(),"ready":false,"findings":[],"setup":setup,
            "circuit":targets.summary(&parts,&setup),"warnings":setup.analyses().into_iter().map(|a|(a,setup.warnings(a))).collect::<BTreeMap<_,_>>(),
            "solver_checked":false});
        let decks = match studies(&targets, &parts, &setup) {
            Ok(decks) => decks,
            Err(e) => {
                result["findings"] = json!([format!("{e:#}")]);
                result["recovery"] = json!(
                    "Check simulation_inspect for scoped values, connected pins, skipped parts and assignments. Review models in Edit Model and verify again."
                );
                return Ok(result);
            }
        };
        let effective = targets.active_setup(&setup)?;
        let hash = inputs(&parts, &effective, &decks)?;
        let id = Id::new_v4();
        result["ready"] = json!(true);
        result["models_complete"] = json!(unmodeled.is_empty() && model_issues.is_empty());
        result["electrical_clear"] = json!(targets.circuit.electrical.is_empty());
        result["verification"] = json!(id);
        result["effective_setup"] = json!(effective);
        result["inputs_digest"] = json!(hash);
        self.verified = Some(Verified {
            id,
            revision: rev,
            setup,
            inputs: hash,
        });
        Ok(result)
    }
    pub(super) fn experiment(
        &mut self,
        client: &Client,
        s: &ProjectState,
        rev: ProjectRevision,
        args: &Value,
    ) -> Result<Value> {
        self.run = None;
        let v = self
            .verified
            .take()
            .context("Verification expired · repeat simulation_verify")?;
        ensure!(
            v.revision == rev && json!(v.id) == args["verification"],
            "Stale or mismatched verification · repeat simulation_verify"
        );
        let (parts, targets) = sim::scoped_targets(s, &v.setup.scope);
        let decks = studies(&targets, &parts, &v.setup)?;
        let effective = targets.active_setup(&v.setup)?;
        ensure!(
            inputs(&parts, &effective, &decks)? == v.inputs,
            "Simulation inputs changed · repeat simulation_verify"
        );
        let id = Id::new_v4();
        let mut result = json!({"run_id":id,"verification":v.id,"inputs_digest":v.inputs,"setup":v.setup,
            "effective_setup":effective,"catalog":parts,"solver":sim::solver().display().to_string(),"studies":{},
            "signs":"Positive pin probe current enters the named pin. A voltage source delivering power reports negative branch current. Operating annotation outward is positive leaving. Voltage is relative to ground, differential is first minus second. AC uses magnitude and phase_deg."});
        let mut size = serde_json::to_vec(&result)?.len();
        for (a, d) in decks {
            let mut plots = vec![];
            d.run_into(&Default::default(), &mut plots)
                .with_context(|| {
                    format!(
                        "{} incomplete · repeat verification after repair",
                        a.title()
                    )
                })?;
            ensure!(
                plots.len() == d.expected(),
                "Incomplete pass set · verify again"
            );
            let mut passes = vec![];
            for (pass, p) in plots.into_iter().enumerate() {
                ensure!(
                    p.analysis == a && !p.axis.is_empty(),
                    "Missing or mismatched solver samples"
                );
                let chart = effective.chart(&p);
                ensure!(
                    chart.errors.is_empty(),
                    "{a:?} pass {pass} output failed · {}",
                    chart.errors.join(" · ")
                );
                for m in &chart.measurements {
                    if let Err(e) = &m.reading {
                        bail!("{a:?} pass {pass} measurement {} failed · {e}", m.name);
                    }
                }
                let units = p
                    .traces
                    .iter()
                    .map(|t| (&t.label, sim::expressions::trace_unit(&t.label)))
                    .collect::<BTreeMap<_, _>>();
                let violations = p
                    .readings
                    .iter()
                    .filter(|r| !r.passed)
                    .map(|r| r.trace.as_str())
                    .chain(
                        p.comparisons
                            .iter()
                            .filter(|r| !r.passed)
                            .map(|r| r.check.trace.as_str()),
                    )
                    .collect::<Vec<_>>();
                let row = json!({"pass":pass,"analysis":a,"axis_unit":effective.axis_unit(a),"trace_units":units,
                    "plot":p,"chart":chart,"violations":violations});
                size += serde_json::to_vec(&row)?.len();
                ensure!(
                    size <= 16 * 1024 * 1024,
                    "Reduce probes, passes or samples to keep the experiment below 16 MiB"
                );
                passes.push(row);
            }
            result["studies"][format!("{a:?}")] =
                json!({"complete":true,"warnings":effective.warnings(a),"passes":passes});
        }
        result["complete"] = json!(true);
        ensure!(
            client.request(Operation::DocumentStatus)?.project_revision == rev,
            "Edited during solve · discard and verify again"
        );
        self.run = Some(Run {
            revision: rev,
            id,
            result: result.clone(),
        });
        Ok(result)
    }
    pub(super) fn measure(&self, rev: ProjectRevision, args: &Value) -> Result<Value> {
        let run = self
            .run
            .as_ref()
            .context("Run expired · verify and run again")?;
        ensure!(
            run.revision == rev && args["run_id"] == json!(run.id),
            "Stale or mismatched run · verify and run again"
        );
        let a = decode::<Analysis>(&args["analysis"])?;
        let pass = decode::<usize>(&args["pass"])?;
        let mut out = run.result["studies"][format!("{a:?}")]["passes"]
            .get(pass)
            .context("Choose a completed analysis and zero-based pass from this run")?
            .clone();
        for k in [
            "run_id",
            "verification",
            "inputs_digest",
            "solver",
            "effective_setup",
            "signs",
            "complete",
        ] {
            out[k] = run.result[k].clone();
        }
        Ok(out)
    }
}
