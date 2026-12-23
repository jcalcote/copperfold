use super::*;
use eda_model::physical::*;

fn number(ui: &mut egui::Ui, v: &mut u32, mil: bool) {
    let scale = if mil { 25.4 } else { 1000. };
    let mut x = f64::from(*v) / scale;
    if ui
        .add(
            egui::DragValue::new(&mut x)
                .speed(10. / scale)
                .max_decimals(3)
                .range(0.0..=500000. / scale),
        )
        .changed()
    {
        *v = (x * scale).round() as u32;
    }
}
fn source(ui: &mut egui::Ui, s: &mut Source) {
    let old = s.clone();
    ui.horizontal_wrapped(|ui| {
        ui.label("Document");
        ui.add(egui::TextEdit::singleline(&mut s.document).desired_width(180.));
        ui.label("Rev");
        ui.add(egui::TextEdit::singleline(&mut s.revision).desired_width(55.));
        ui.label("Page");
        let mut page = s.page.unwrap_or_default();
        if ui
            .add(egui::DragValue::new(&mut page))
            .on_hover_text("0 for unspecified")
            .changed()
        {
            s.page = (page > 0).then_some(page);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Drawing");
        ui.add(egui::TextEdit::singleline(&mut s.drawing).desired_width(112.));
        egui::ComboBox::from_id_salt("method")
            .selected_text(format!("{:?}", s.method))
            .show_ui(ui, |ui| {
                for m in [
                    Origin::Manual,
                    Origin::Datasheet,
                    Origin::Agent,
                    Origin::Calculated,
                    Origin::Reference,
                ] {
                    ui.selectable_value(&mut s.method, m, format!("{m:?}"));
                }
            });
        if old != *s {
            s.confirmed = false;
        }
        ui.checkbox(&mut s.confirmed, "Source checked");
    });
}

pub(super) fn editor(
    ui: &mut egui::Ui,
    r: &mut Recipe,
    mil: &mut bool,
    state: &ProjectState,
    family: &generic::Family,
    presets: Vec<Recipe>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.strong(if family.key == "electro" {
            "Radial electrolytic"
        } else {
            "Examples"
        });
        for (i, preset) in presets.into_iter().enumerate() {
            let name = if family.key == "electro" {
                ["10 × 12.5", "10 × 20", "12.5 × 12.5"][i]
            } else {
                &preset.designation
            };
            if ui
                .small_button(name)
                .on_hover_text("Load example dimensions in mm, discarding draft changes")
                .clicked()
            {
                *r = preset;
            }
        }
        if let Some(example) = generic::physical::calculation_example(family)
            && ui
                .small_button(format!("{} · calculated", example.designation))
                .on_hover_text(
                    "Replace draft with illustrative tolerance limits and nominal density",
                )
                .clicked()
        {
            *r = example;
        }
        ui.selectable_value(mil, false, "mm");
        ui.selectable_value(mil, true, "mil");
    });
    ui.horizontal(|ui| {
        ui.label("Package");
        ui.add(egui::TextEdit::singleline(&mut r.designation).desired_width(110.));
        ui.label("Rev");
        ui.add(egui::TextEdit::singleline(&mut r.revision).desired_width(45.));
        ui.menu_button("Project variants", |ui| {
            let mut found = false;
            for fp in &state.footprints.footprints {
                if let Some(p) = &fp.details.physical
                    && family.accepts(&p.recipe.housing)
                {
                    found = true;
                    if ui
                        .button(&fp.name)
                        .on_hover_text(format!("{} · {}", p.recipe.source.document, fp.id))
                        .clicked()
                    {
                        *r = p.recipe.clone();
                        ui.close();
                    }
                }
            }
            if !found {
                ui.weak("No saved variants yet");
            }
        });
    });
    let original = r.housing.clone();
    let fields: Vec<_> = match &mut r.housing {
        Housing::RadialCan(c) => vec![
            ("Diameter", &mut c.diameter),
            ("Case height", &mut c.height),
            ("Standoff", &mut c.standoff),
            ("Lead pitch", &mut c.pitch),
            ("Lead diameter", &mut c.lead),
        ],
        Housing::Pattern(p) => {
            ui.horizontal_wrapped(|ui| match p.kind {
                Kind::Terminal => {
                    ui.label("Poles");
                    ui.add(egui::DragValue::new(&mut p.pins).range(2..=64));
                    ui.weak("Adjust body X to fit. Front is −Y.");
                }
                Kind::Qfn => {
                    ui.label("Pins per side");
                    let mut side = p.pins / 4;
                    if ui
                        .add(egui::DragValue::new(&mut side).range(2..=32))
                        .changed()
                    {
                        p.pins = side * 4;
                    }
                    ui.weak(format!(
                        "EP = pin {} · 2 × 2 paste windows",
                        u32::from(p.pins) + 1
                    ));
                }
                Kind::AxialDiode => {
                    ui.weak("Pin 1 is the cathode. Pitch is the formed lead spacing.");
                }
                Kind::Axial => {
                    ui.weak("Pitch is the formed lead spacing.");
                }
                Kind::Soic if p.dimensions.contains_key(&Measure::OuterSpan) => {
                    ui.weak(format!(
                        "{} pins · measure between opposing lead tips",
                        p.pins
                    ));
                }
                Kind::Dip | Kind::Soic => {
                    ui.weak(format!(
                        "{} pins · terminal span between row centers",
                        p.pins
                    ));
                }
                _ => {}
            });
            p.dimensions
                .iter_mut()
                .map(|(k, v)| (k.label(), v))
                .collect()
        }
    };
    egui::Grid::new("case").striped(true).show(ui, |ui| {
        let heading = if *mil { "Size (mil)" } else { "Size (mm)" };
        for t in [heading, "Minimum", "Nominal", "Maximum", "Source"] {
            ui.strong(t);
        }
        ui.end_row();
        for (name, d) in fields {
            let old = d.clone();
            ui.label(name);
            let initial = d.nominal_um.or(d.max_um).or(d.min_um).unwrap_or_default();
            for v in [&mut d.min_um, &mut d.nominal_um, &mut d.max_um] {
                ui.horizontal(|ui| {
                    let mut on = v.is_some();
                    if ui
                        .checkbox(&mut on, "")
                        .on_hover_text("Unchecked means unknown")
                        .changed()
                    {
                        *v = on.then_some(initial);
                    }
                    if let Some(x) = v {
                        number(ui, x, *mil);
                    }
                });
            }
            if old != *d {
                // A cleared override would silently inherit the package's
                // (possibly confirmed) source for this new measurement.
                d.source = Some(Source::default());
            }
            ui.push_id(name, |ui| {
                ui.menu_button(
                    if d.source.is_some() {
                        "Local"
                    } else {
                        "Shared"
                    },
                    |ui| {
                        if let Some(src) = &mut d.source {
                            source(ui, src);
                            if ui.button("Use package source").clicked() {
                                d.source = None;
                                ui.close();
                            }
                        } else if ui.button("Override source").clicked() {
                            d.source = Some(r.source.clone());
                        }
                    },
                );
            });
            ui.end_row();
        }
    });
    ui.horizontal(|ui| {
        if let Housing::RadialCan(c) = &mut r.housing {
            ui.checkbox(&mut c.positive_right, "Pad 1 (+) on right");
        }
        if r.calculation.is_none() {
            ui.label("Courtyard");
            number(ui, &mut r.courtyard_um, *mil);
        }
        ui.label("Silk gap");
        number(ui, &mut r.silk_clearance_um, *mil);
    });
    if generic::physical::supports_calculation(r) {
        sizing(ui, r, *mil);
    }
    ui.horizontal_wrapped(|ui| {
        if r.calculation.is_some() {
            return;
        }
        if let Lands::Surface {
            span_um,
            length_um,
            width_um,
            exposed_um,
        } = &mut r.lands
        {
            for (name, value) in [
                ("Land span", span_um),
                ("Length", length_um),
                ("Width", width_um),
            ] {
                ui.label(name);
                number(ui, value, *mil);
            }
            if matches!(&r.housing,Housing::Pattern(p) if p.kind==Kind::Qfn) {
                ui.label("EP side");
                number(ui, exposed_um, *mil);
            }
            return;
        }
        let mut i = match r.lands {
            Lands::Surface { .. } => unreachable!(),
            Lands::Calculated { .. } => 0,
            Lands::Manufacturer { .. } => 1,
            Lands::Custom { .. } => 2,
        };
        let old = i;
        let names = ["Calculated", "Manufacturer", "Custom"];
        egui::ComboBox::from_id_salt("lands")
            .selected_text(names[i])
            .show_ui(ui, |ui| {
                for (j, name) in names.into_iter().enumerate() {
                    ui.selectable_value(&mut i, j, name);
                }
            });
        if i != old {
            r.lands = match i {
                0 => Lands::Calculated {
                    diametral_allowance_um: 300,
                    annular_ring_um: 400,
                },
                1 => Lands::Manufacturer {
                    finished_hole_um: 900,
                    land_um: 1700,
                },
                _ => Lands::Custom {
                    finished_hole_um: 900,
                    land_um: 1700,
                },
            };
        }
        let (a, b, x, y) = match &mut r.lands {
            Lands::Surface { .. } => unreachable!(),
            Lands::Calculated {
                diametral_allowance_um,
                annular_ring_um,
            } => (
                "Hole allowance",
                "Ring",
                diametral_allowance_um,
                annular_ring_um,
            ),
            Lands::Manufacturer {
                finished_hole_um,
                land_um,
            }
            | Lands::Custom {
                finished_hole_um,
                land_um,
            } => ("Finished hole", "Land Ø", finished_hole_um, land_um),
        };
        ui.label(a);
        number(ui, x, *mil);
        ui.label(b);
        number(ui, y, *mil);
    });
    if match (&original, &r.housing) {
        (Housing::RadialCan(a), Housing::RadialCan(b)) => a.positive_right != b.positive_right,
        (Housing::Pattern(a), Housing::Pattern(b)) => a.pins != b.pins,
        _ => true,
    } {
        r.source.confirmed = false;
    }
    ui.horizontal_wrapped(|ui| {
        let mut enabled = r.body.is_some();
        let tht = !matches!(r.lands, Lands::Surface { .. });
        if ui
            .checkbox(&mut enabled, "Produce 3D / STEP model")
            .on_hover_text(
                "Embed the parametric body in this variant. Uncheck to retain the basic envelope.",
            )
            .changed()
        {
            r.body = enabled.then_some(GeneratedBody {
                below_face_um: if tht { 3000 } else { 0 },
            });
        }
        if tht && let Some(settings) = &mut r.body {
            ui.label("Lead below face")
                .on_hover_text("Measured from the mounting face, including PCB thickness");
            number(ui, &mut settings.below_face_um, *mil);
        }
    });
    ui.collapsing("Package source and verification", |ui| {
        source(ui, &mut r.source)
    });
    if let Ok(fp) = generic::physical::generate(r) {
        ui.strong(&fp.name);
        ui.weak("Top view · H includes standoff · maximum where given, otherwise nominal");
    }
}

pub(super) fn review(ui: &mut egui::Ui, check: &generic::physical::Review) {
    for (title, list) in [
        ("Electrical", &check.electrical),
        ("Mechanical", &check.mechanical),
        ("Changes", &check.changes),
        ("Unknown", &check.unknown),
    ] {
        if !list.is_empty() {
            ui.strong(title);
            for message in list {
                ui.label(message);
            }
        }
    }
    ui.weak("Screening only. Check the drawing, tolerances and unmodeled neighbors.");
}

fn sizing(ui: &mut egui::Ui, r: &mut Recipe, mil: bool) {
    let mut enabled = r.calculation.is_some();
    if ui
        .checkbox(&mut enabled, "Calculate lands from tolerances")
        .changed()
    {
        r.calculation = enabled.then(Calculation::default);
    }
    let Some(policy) = &mut r.calculation else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label("Density");
        for (value, title) in [
            (Density::Most, "A · Most"),
            (Density::Nominal, "B · Nominal"),
            (Density::Least, "C · Least"),
        ] {
            ui.selectable_value(&mut policy.density, value, title);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Fabrication").on_hover_text(
            "Enter the fabrication tolerance F directly. The calculator does not double it.",
        );
        number(ui, &mut policy.fabrication_um, mil);
        ui.label("Placement");
        number(ui, &mut policy.placement_um, mil);
    });
    let scale = if mil { 25.4 } else { 1000. };
    let units = if mil { "mil" } else { "mm" };
    let fmt = |v: i32| format!("{:.3}", v as f64 / scale);
    let result = generic::physical::calculate(r);
    if let Ok(Some(s)) = result {
        let c = s.calculated;
        ui.label(format!(
            "Fillets ({units}) · toe {} · heel {} · side {}",
            fmt(s.toe_um),
            fmt(s.heel_um),
            fmt(s.side_um)
        ));
        ui.label(format!(
            "Calculated · outer {} · inner gap {}",
            fmt(s.outer_um as i32),
            fmt(s.gap_um as i32)
        ));
        ui.label(format!(
            "Land {} × {} · centers {} · courtyard +{} {units}",
            fmt(c.length_um as i32),
            fmt(c.width_um as i32),
            fmt(c.span_um as i32),
            fmt(c.courtyard_um as i32)
        ));
        if !s.overridden && ui.button("Override dimensions…").clicked() {
            r.calculation.as_mut().unwrap().override_size = Some(c);
        }
    }
    let policy = r.calculation.as_mut().unwrap();
    if let Some(size) = &mut policy.override_size {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(Color32::YELLOW, "Override active · fixed dimensions");
            for (name, v) in [
                ("Span", &mut size.span_um),
                ("Length", &mut size.length_um),
                ("Width", &mut size.width_um),
                ("Courtyard", &mut size.courtyard_um),
            ] {
                ui.label(name);
                number(ui, v, mil);
            }
        });
        if ui.button("Restore calculated dimensions").clicked() {
            policy.override_size = None;
        }
    }
    ui.weak("IPC-based estimate · check manufacturer drawing and process limits.");
}
