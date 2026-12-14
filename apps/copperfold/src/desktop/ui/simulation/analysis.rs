use super::*;
use sim::analysis::{Limit, Sweep, targets};
pub(super) fn settings(ui: &mut egui::Ui, s: &mut Setup) {
    let mut active = s.sweep.is_some();
    if ui.checkbox(&mut active, "Sweep / Monte Carlo").changed() {
        s.sweep = active.then(Sweep::default)
    }
    if let Some(mut w) = s.sweep.take() {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut w.monte_carlo, false, "Parameter sweep");
            ui.selectable_value(&mut w.monte_carlo, true, "Monte Carlo");
            let options = targets(s, w.monte_carlo);
            choose(ui, "sweep_target", &mut w.target, &options);
            if !options.contains(&w.target) {
                ui.label("Choose a valid target");
            }
        });
        ui.horizontal_wrapped(|ui| {
            if w.monte_carlo {
                number(ui, "Uniform ± %", &mut w.tolerance_pct);
                ui.label("Runs");
                ui.add(egui::DragValue::new(&mut w.runs).range(2..=64));
                ui.label("Seed");
                ui.add(egui::DragValue::new(&mut w.seed));
            } else {
                number(ui, "From", &mut w.from);
                number(ui, "To", &mut w.to);
                number(ui, "Step", &mut w.step);
                ui.weak("SI units or °C · 2–64 passes");
            }
        });
        s.sweep = Some(w);
    }
    s.limits.retain_mut(|limit| {
        ui.horizontal_wrapped(|ui| {
            ui.label(&limit.trace);
            number(ui, "Min", &mut limit.min);
            number(ui, "Max", &mut limit.max);
            !ui.small_button("Remove limit").clicked()
        })
        .inner
    });
}
pub(super) fn passes<'a>(
    ui: &mut egui::Ui,
    root: &'a Plot,
    index: &mut usize,
    sample: &mut usize,
    measured: &mut String,
) -> &'a Plot {
    if !root.more.is_empty() {
        let old = *index;
        let count = root.more.len() + 1;
        let failed = root.passes().filter(|p| !p.passed()).count();
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{count} passes · {failed} outside limits"));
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
                                if p.passed() { "" } else { "OUTSIDE LIMIT" }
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
            *sample = 0;
            measured.clear();
        }
    }
    let p = root.passes().nth(*index).unwrap_or(root);
    if !p.varied.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for (name, value) in &p.varied {
                ui.label(format!("{name} = {value:.5e}"));
            }
        });
    }
    for r in &p.readings {
        ui.label(format!(
            "{} · {}    min {:.5e}   max {:.5e}",
            if r.passed { "PASS" } else { "OUTSIDE LIMIT" },
            r.trace,
            r.minimum,
            r.maximum
        ));
    }
    p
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
pub(super) fn strips(
    ui: &mut egui::Ui,
    plot: &Plot,
    active: usize,
    shown: &BTreeSet<String>,
    phase: bool,
    sample: &mut usize,
) {
    for (i, t) in plot.traces.iter().enumerate() {
        if i == active || !shown.contains(&t.label) {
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
        let paint = ui.painter_at(r);
        paint.rect_filled(r, 4., Color32::from_rgb(11, 24, 38));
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
            Stroke::new(1.5, Color32::LIGHT_BLUE),
        ));
        if let Some(pos) = response.interact_pointer_pos() {
            *sample = (0..values.len())
                .min_by(|&a, &b| (x(a) - pos.x).abs().total_cmp(&(x(b) - pos.x).abs()))
                .unwrap();
        }
        paint.vline(x(*sample), r.y_range(), Stroke::new(1., Color32::YELLOW));
    }
}

pub(super) fn buses(ui: &mut egui::Ui, s: &mut Setup, nets: &BTreeSet<String>) {
    let mut i = 0;
    s.buses.retain_mut(|bus| {
        i += 1;
        ui.push_id(("bus", i), |ui| {
            ui.group(|ui| {
                ui.strong(format!("Digital bus {i} · bits from left to right"));
                ui.horizontal_wrapped(|ui| {
                    ui.label("Reference");
                    choose(ui, "ref", &mut bus.reference, nets);
                    number(ui, "Low (V)", &mut bus.low);
                    number(ui, "High (V)", &mut bus.high);
                    number(ui, "Word time (s)", &mut bus.period);
                });
                ui.horizontal_wrapped(|ui| {
                    for (j, net) in bus.nets.iter_mut().enumerate() {
                        choose(ui, &format!("bit{j}"), net, nets);
                    }
                    if bus.nets.len() < 16 && ui.small_button("+ Bit").clicked() {
                        bus.nets.push(String::new());
                    }
                    if bus.nets.len() > 1 && ui.small_button("− Bit").clicked() {
                        bus.nets.pop();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Words");
                    ui.text_edit_singleline(&mut bus.words);
                    !ui.small_button("Remove bus").clicked()
                })
                .inner
            })
            .inner
        })
        .inner
    });
    if ui.button("+ Digital bus").clicked() {
        s.buses.push(sim::digital::Bus {
            nets: vec![String::new(), String::new()],
            reference: s.ground.clone(),
            low: 0.,
            high: 3.3,
            period: 0.001,
            words: "00 01 10 11".into(),
        });
    }
}
