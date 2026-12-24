use super::*;
use sim::{
    Binding, Model,
    data::digest,
    extraction::{Diode, Family, Recipe},
    spice,
};
pub(super) struct Proposal {
    revision: ProjectRevision,
    evidence: Value,
    setup: Setup,
    binding: Binding,
}

const LIMITS: &str = "Forward DC estimate at 27 °C only. No temperature dependence, reverse behavior, switching or manufacturer validation. External citation freshness and axis interpretation require independent human review.";

impl Session {
    pub(super) fn fit(
        &mut self,
        s: &ProjectState,
        rev: ProjectRevision,
        setup: Setup,
        args: &Value,
    ) -> Result<Value> {
        self.proposal = None;
        let curve: Curve = decode(&args["curve"])?;
        ensure!(
            !curve.revision.trim().is_empty() && !curve.page_figure.trim().is_empty(),
            "Identify the source revision and page/figure"
        );
        ensure!(
            curve.points.iter().any(|p| p.withheld),
            "Withhold at least one independent sample"
        );
        let adjusted = curve.fit()?.fields();
        let model = Diode::parse(&adjusted)?;
        let report = curve.evaluate(model)?;
        let reference: String = decode(&args["reference"])?;
        ensure!(
            !setup
                .parts
                .iter()
                .any(|b| b.reference.eq_ignore_ascii_case(&reference)),
            "Already assigned · preserve the existing binding and choose an unassigned target"
        );
        let (parts, targets) = sim::scoped_targets(s, &setup.scope);
        ensure!(
            targets.circuit.errors.is_empty(),
            "Review scope · {}",
            targets.circuit.errors.join(" · ")
        );
        let part = parts
            .get(&reference)
            .context("Unknown or ambiguous target · inspect the scoped physical reference")?;
        let pkg = targets
            .packages
            .get(&reference)
            .context("Missing physical package")?;
        let recipe = Recipe {
            name: "CF_FORWARD".into(),
            description: format!(
                "Copperfold forward estimate · package PDFs {} · 27 °C · voltage {} · current {} · physical readings",
                pkg.datasheet_stamp(),
                args["voltage_scale"].as_str().unwrap(),
                args["current_scale"].as_str().unwrap()
            ),
            family: Family::Forward { curve, adjusted },
        };
        let asset = recipe.preview(&recipe.source()?)?;
        Recipe::reopen(&asset)?;
        let pins: Vec<String> = decode(&args["pins"])?;
        let def = spice::definition(&asset)?;
        ensure!(
            def.valid_mapping(&pins)
                && pins.iter().all(|p| part.pins.contains_key(p))
                && part.pins[&pins[0]] != part.pins[&pins[1]],
            "Map anode and cathode to distinct connected pins on different nets"
        );
        let mut binding = Binding {
            reference,
            positive: String::new(),
            negative: String::new(),
            instance: Default::default(),
            model: Model::Spice(Box::new(spice::Assignment {
                asset: asset.clone(),
                pins,
                reviewed: false,
            })),
        };
        if pkg.count > 1 {
            binding.instance.unit = Some(
                pkg.suggested_unit(&binding)
                    .context("Ambiguous package section · choose pins of one unit")?,
            );
        }
        targets.check_section(&binding)?;
        targets.track(&mut binding);
        let mut evidence = args.clone();
        let fields = evidence.as_object_mut().unwrap();
        fields.remove("expected_revision");
        fields.remove("setup");
        evidence["setup_digest"] = json!(digest(&setup)?);
        evidence["model_sha256"] = json!(asset.sha256);
        evidence["id"] = json!(Id::new_v4());
        evidence["target"] = json!(pkg.physical);
        let mut count = 0;
        let mut sum = 0.;
        let mut max = 0f64;
        let points=report.points.iter().map(|p|{
            let delta=p.predicted-p.voltage;
            if p.withheld{count+=1;sum+=delta*delta;max=max.max(delta.abs());}
            json!({"volts":p.voltage,"amps":p.current,"predicted_volts":p.predicted,"residual_volts":delta,"withheld":p.withheld,"extrapolated":p.extrapolated})
        }).collect::<Vec<_>>();
        let out = json!({"proposal":evidence,"package_pdf_stamp":pkg.datasheet_stamp(),"reviewed":false,"limitations":LIMITS,"binding":binding,"terminals":def.terminals,
            "is_amps":model.saturation,"n":model.ideality,"rs_ohms":model.resistance,"training_interval_amps":report.range,
            "points":points,"training_rms_mv":report.rms_mv,"held_out":{"count":count,"rms_mv":1000.*(sum/f64::from(count)).sqrt(),"max_abs_mv":1000.*max}});
        self.proposal = Some(Proposal {
            revision: rev,
            evidence,
            setup,
            binding,
        });
        Ok(out)
    }
    pub(super) fn draft(
        &mut self,
        s: &ProjectState,
        rev: ProjectRevision,
        args: &Value,
    ) -> Result<Value> {
        let mut p = self
            .proposal
            .take()
            .context("Proposal expired · repeat simulation_fit_curve")?;
        ensure!(
            args["request_review"] == true && p.revision == rev && p.evidence == args["proposal"],
            "Review must be requested for the exact current proposal · refit after changes"
        );
        let (_, targets) = sim::scoped_targets(s, &p.setup.scope);
        targets.check_link(&p.binding)?;
        targets.check_section(&p.binding)?;
        p.setup.parts.push(p.binding);
        ensure!(p.setup.parts.len() <= 1000, "Setup exceeds 1000 bindings");
        p.setup.check_drives()?;
        Ok(
            json!({"draft":p.setup,"reviewed":false,"limitations":LIMITS,
            "instructions":"Save draft to a NEW .cfsim. Open in Dashboard, inspect the S5 curve, source revision and mapping in Edit Model. Only the engineer should check review and Apply. Cancel to decline. Refit after changes."}),
        )
    }
}
