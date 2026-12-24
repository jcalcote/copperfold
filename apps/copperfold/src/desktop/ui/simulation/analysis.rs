use super::*;
use sim::analysis::{Limit, Sweep, targets};
fn unit(s: &Setup, target: &str) -> &'static str {
    if matches!(target, "Temperature" | "°C") {
        return "°C";
    }
    for (i, source) in s.sources.iter().enumerate() {
        if target == format!("Source {} DC", i + 1) {
            return if source.current { "A" } else { "V" };
        }
    }
    for b in &s.parts {
        if b.reference == target || target == format!("Part {}", b.reference) {
            return match b.model {
                Model::Resistor => "Ω",
                Model::Capacitor => "F",
                Model::Inductor => "H",
                _ => "",
            };
        }
    }
    ""
}

pub(super) fn settings(ui: &mut egui::Ui, s: &mut Setup, fields: &mut fields::Fields) {
    let mut active = s.sweep.is_some();
    if ui.checkbox(&mut active, "Sweep / Monte Carlo").changed() {
        fields.sweep = Default::default();
        s.sweep = active.then(Sweep::default)
    }
    if let Some(mut w) = s.sweep.take() {
        ui.horizontal_wrapped(|ui| {
            let old = w.monte_carlo;
            ui.selectable_value(&mut w.monte_carlo, false, "Parameter sweep");
            ui.selectable_value(&mut w.monte_carlo, true, "Monte Carlo");
            if old != w.monte_carlo {
                fields.sweep = Default::default();
            }
            let options = targets(s, w.monte_carlo);
            choose(ui, "sweep_target", &mut w.target, &options);
            if !options.contains(&w.target) {
                ui.label("Choose a valid target");
            } else {
                ui.label(unit(s, &w.target));
            }
        });
        ui.horizontal_wrapped(|ui| {
            let f = &mut fields.sweep;
            if w.monte_carlo {
                f.number(ui, 0, "Uniform ± %", &mut w.tolerance_pct);
                let mut runs = f64::from(w.runs);
                f.number(ui, 0, "Runs", &mut runs);
                w.runs = runs as u16;
                let mut seed = f64::from(w.seed);
                f.number(ui, 0, "Seed", &mut seed);
                w.seed = seed as u32;
                ui.weak("Independent draws · no yield estimate");
            } else {
                f.number(ui, 0, "From", &mut w.from);
                f.number(ui, 0, "To", &mut w.to);
                f.number(ui, 0, "Step", &mut w.step);
            }
            ui.weak("2–64 passes");
        });
        s.sweep = Some(w);
    }
    fields.limits.resize_with(s.limits.len(), Default::default);
    let mut remove = None;
    for (i, (limit, f)) in s.limits.iter_mut().zip(&mut fields.limits).enumerate() {
        ui.push_id(("limit", i), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(&limit.trace);
                f.number(ui, 0, "Min", &mut limit.min);
                f.number(ui, 0, "Max", &mut limit.max);
                if ui.small_button("Remove limit").clicked() {
                    remove = Some(i);
                }
            })
        });
    }
    if let Some(i) = remove {
        s.limits.remove(i);
        fields.limits.remove(i);
    }
}
pub(super) fn passes(
    ui: &mut egui::Ui,
    root: &Plot,
    setup: &Setup,
    index: &mut usize,
    sample: &mut usize,
    measured: &mut String,
) {
    if !root.more.is_empty() {
        let old = *index;
        let count = root.more.len() + 1;
        let failed = root.passes().filter(|p| !p.passed()).count();
        ui.horizontal_wrapped(|ui| {
            let kind = match &setup.sweep {
                Some(w) if w.monte_carlo => "Monte Carlo",
                Some(w) if w.target == "Temperature" => "Temperature",
                _ => "Parameter sweep",
            };
            ui.label(format!("{kind} · {count} passes · {failed} failing passes"));
            if let Some(last) = root.more.last()
                && setup.sweep.as_ref().is_some_and(|w| !w.monte_carlo)
                && let Some((k, v)) = last.varied.iter().next()
            {
                ui.label(format!("End {v} {}", unit(setup, k)));
            }
            egui::ComboBox::from_id_salt("pass")
                .selected_text(format!("Pass {}", *index + 1))
                .show_ui(ui, |ui| {
                    for (i, p) in root.passes().enumerate() {
                        let what = p
                            .varied
                            .iter()
                            .next()
                            .map(|(k, v)| format!("{k} {v:.5e}"))
                            .unwrap_or_default();
                        ui.selectable_value(
                            index,
                            i,
                            format!(
                                "{}  {} {}",
                                i + 1,
                                what,
                                if p.passed() { "" } else { "FAILED CHECK" }
                            ),
                        );
                    }
                });
            if let Some(i) = root.passes().position(|p| !p.passed())
                && ui.small_button("First failure").clicked()
            {
                *index = i;
            }
        });
        if *index != old {
            *sample = (*sample).min(root.passes().nth(*index).unwrap().axis.len() - 1);
            measured.clear();
        }
    }
    let p = root.passes().nth(*index).unwrap_or(root);
    if !p.varied.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for (name, value) in &p.varied {
                let label = if name == "°C" {
                    "Temperature"
                } else {
                    name.as_str()
                };
                ui.label(format!("{label} = {value} {}", unit(setup, name)));
            }
        });
    }
    for r in &p.readings {
        ui.label(format!(
            "Limit {} · {}    min {:e}   max {:e}",
            if r.passed { "PASS" } else { "OUTSIDE LIMIT" },
            r.trace,
            r.minimum,
            r.maximum
        ));
    }
}
pub(super) fn add_limit(ui: &mut egui::Ui, t: &sim::Trace, s: &mut Setup, page: &mut usize) {
    if !s.limits.iter().any(|l| l.trace == t.label)
        && ui
            .small_button("+ Operating limit")
            .on_hover_text("Check every sample, including all sweep passes. AC uses magnitude.")
            .clicked()
    {
        s.limits.push(Limit {
            trace: t.label.clone(),
            min: t.values.iter().copied().fold(f64::INFINITY, f64::min),
            max: t.values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        });
        *page = 1;
    }
}
pub(super) type StripStyle = (Color32, Option<String>);
#[allow(clippy::too_many_arguments)]
pub(super) fn strips(
    ui: &mut egui::Ui,
    plot: &Plot,
    active: usize,
    shown: &[String],
    phase: bool,
    sample: &mut usize,
    add: &mut Option<usize>,
    probes: (&[StripStyle], &mut Option<String>),
) {
    for name in shown {
        let Some((i, t)) = plot
            .traces
            .iter()
            .enumerate()
            .find(|(_, t)| &t.label == name)
        else {
            continue;
        };
        if i == active {
            continue;
        }
        let values = if phase { &t.phase_deg } else { &t.values };
        let (lo, hi) = values
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| {
                (lo.min(v), hi.max(v))
            });
        ui.label(format!(
            "{}    {:.4e}{}     [{lo:.3e}, {hi:.3e}]",
            t.label,
            values[*sample],
            if phase { "°" } else { "" }
        ));
        if plot.axis.len() == 1 {
            continue;
        }
        let (r, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 78.),
            Sense::click_and_drag(),
        );
        waves::plot_menu(&response, plot, add, probes.0[i].1.clone(), probes.1);
        let paint = ui.painter_at(r);
        let background = probes::graph_background(probes.0[i].0);
        paint.rect_filled(r, 4., background);
        let axis = |i: usize| {
            if plot.analysis == Analysis::Ac {
                plot.axis[i].log10()
            } else {
                plot.axis[i]
            }
        };
        let x = |i: usize| {
            r.left() + r.width() * ((axis(i) - axis(0)) / (axis(values.len() - 1) - axis(0))) as f32
        };
        let y = |v: f64| {
            if hi == lo {
                r.center().y
            } else {
                r.bottom() - 5. - (r.height() - 10.) * ((v - lo) / (hi - lo)) as f32
            }
        };
        paint.add(egui::Shape::line(
            values
                .iter()
                .enumerate()
                .map(|(k, &v)| Pos2::new(x(k), y(v)))
                .collect(),
            Stroke::new(1.5, probes.0[i].0),
        ));
        if (response.clicked() || response.dragged())
            && let Some(pos) = response.interact_pointer_pos()
        {
            *sample = (0..values.len())
                .min_by(|&a, &b| (x(a) - pos.x).abs().total_cmp(&(x(b) - pos.x).abs()))
                .unwrap();
        }
        paint.vline(
            x(*sample),
            r.y_range(),
            Stroke::new(1., probes::graph_cursor(background)),
        );
    }
}

pub(super) fn buses(ui: &mut egui::Ui, d: &mut Dashboard, nets: &BTreeSet<String>) {
    let count = d.bus_start(d.setup.buses.len());
    ui.weak(format!(
        "{count}/16 source slots · includes disabled rows and every bus bit"
    ));
    // Offer recovery for orphaned selections even when there is no result plot.
    for i in count..count + 2 {
        if sources::dependency(&d.setup, i) == Some(sources::WAVEFORM)
            && ui
                .small_button(format!("Forget waveform for missing V{}", i + 1))
                .clicked()
        {
            d.forget_source_waveform(i);
        }
    }
    d.fields
        .buses
        .resize_with(d.setup.buses.len(), Default::default);
    for i in 0..d.setup.buses.len() {
        let mut bus = d.setup.buses[i].clone();
        let start = d.bus_start(i);
        let mut forget = None;
        let f = &mut d.fields.buses[i];
        let remove = ui
            .push_id(("bus", i), |ui| {
                ui.group(|ui| {
                    ui.strong(format!("Digital bus {} · bits from left to right", i + 1));
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Reference");
                        choose(ui, "ref", &mut bus.reference, nets);
                        f.number(ui, 0, "Low (V)", &mut bus.low);
                        f.number(ui, 0, "High (V)", &mut bus.high);
                        f.number(ui, 0, "Word time (s)", &mut bus.period);
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (j, net) in bus.nets.iter_mut().enumerate() {
                            ui.label(format!("V{}", start + j + 1));
                            choose(ui, &format!("bit{j}"), net, nets);
                        }
                        if bus.nets.len() < 16 && ui.small_button("+ Bit").clicked() {
                            bus.nets.push(String::new());
                        }
                        if bus.nets.len() > 1 && ui.small_button("− Bit").clicked() {
                            bus.nets.pop();
                        }
                    });
                    for j in 0..d.setup.buses[i].nets.len() {
                        let k = start + j;
                        if let Some(reason) = sources::dependency(&d.setup, k) {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(format!("V{} · {reason}", k + 1));
                                if reason == sources::WAVEFORM
                                    && ui.small_button("Forget waveform").clicked()
                                {
                                    forget = Some(k);
                                }
                            });
                        }
                    }
                    ui.weak(
                        "Analog approximation · UTF-8 · one binary word per line · hold final word",
                    );
                    let saved = d.setup.bus_files.get(&i).cloned().unwrap_or_default();
                    let file = d
                        .editor
                        .files
                        .entry(i)
                        .or_insert_with(|| generators::Import::new(&saved));
                    let mut path = String::new();
                    if file.ui(ui, &saved, |name| {
                        bus.import(&sim::drives::snapshot(std::path::Path::new(name))?)?;
                        path = name.into();
                        Ok(())
                    }) {
                        d.setup.bus_files.insert(i, path);
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Words");
                        if ui.text_edit_singleline(&mut bus.words).changed() {
                            d.setup.bus_files.remove(&i);
                            d.editor.files.remove(&i);
                        }
                        ui.small_button("Remove bus").clicked()
                    })
                    .inner
                })
                .inner
            })
            .inner;
        if remove || bus != d.setup.buses[i] {
            d.edit_bus(i, (!remove).then_some(bus));
            if remove {
                break;
            }
        }
        if let Some(k) = forget {
            d.forget_source_waveform(k);
        }
    }
    if ui.button("+ Digital bus").clicked() {
        d.edit_bus(
            d.setup.buses.len(),
            Some(sim::digital::Bus {
                nets: vec![String::new(), String::new()],
                reference: d.setup.ground.clone(),
                low: 0.,
                high: 3.3,
                period: 0.001,
                words: "00 01 10 11".into(),
            }),
        );
    }
}
