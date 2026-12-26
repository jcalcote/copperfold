use super::*;

fn unit(ui: &mut egui::Ui, value: &mut u32, suffix: &str) -> bool {
    ui.add(egui::DragValue::new(value).speed(1).suffix(suffix))
        .changed()
}
fn field(ui: &mut egui::Ui, label: &str, value: &mut u32, step: &mut u32, suffix: &str) -> bool {
    let old = *value;
    let narrow = ui.available_width() < 275.;
    if narrow {
        ui.label(label);
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.x = 30.;
        if !narrow {
            ui.label(label);
        }
        if ui.small_button("−").clicked() {
            *value = value.saturating_sub(*step);
        }
        unit(ui, value, suffix);
        if ui.small_button("+").clicked() {
            *value = value.saturating_add(*step);
        }
        ui.small("Step");
        unit(ui, step, "");
    });
    *value != old
}
fn style(ui: &mut egui::Ui, p: &mut Profile) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Style");
        let labels = ["Mitered Lines", "Mitered Arcs", "Rounded"];
        egui::ComboBox::from_id_salt("corners")
            .selected_text(labels[p.style as usize])
            .show_ui(ui, |ui| {
                for (label, style) in labels.into_iter().zip([
                    Style::MiteredLines,
                    Style::MiteredArcs,
                    Style::Rounded,
                ]) {
                    ui.selectable_value(&mut p.style, style, label);
                }
            });
    });
}
fn diagram(ui: &mut egui::Ui, p: &Profile) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 92.), Sense::hover());
    let paint = ui.painter();
    paint.rect_filled(r, 3., Color32::from_gray(35));
    let width = (r.width() - 90.).max(48.);
    let x = r.left() + 20.;
    let y = r.top() + 12.;
    let path: Vec<_> = signals::pattern::profile_diagram(p)
        .into_iter()
        .map(|[u, v]| Pos2::new(x + u * width, y + v * 48.))
        .collect();
    let Some(a) = path.first() else {
        return;
    };
    paint.line_segment(
        [*a, *path.last().unwrap()],
        Stroke::new(1., Color32::DARK_GREEN),
    );
    paint.add(egui::Shape::line(
        path,
        Stroke::new(3.5, Color32::from_rgb(243, 203, 83)),
    ));
    let dim = Stroke::new(1., Color32::LIGHT_GRAY);
    let right = x + width * 1.13;
    for i in [0., 1.] {
        let pt = Pos2::new(right, y + i * 48.);
        paint.line_segment([pt - Vec2::X * 4., pt + Vec2::X * 4.], dim);
    }
    paint.line_segment([Pos2::new(right, y), Pos2::new(right, y + 48.)], dim);
    let pitch = if p.shape == Shape::Sawtooth {
        p.tooth_width_um
    } else {
        p.flat_um
    };
    let quantity = if p.shape == Shape::Trombone {
        "Return"
    } else {
        "Height"
    };
    let space = if p.shape == Shape::Sawtooth {
        "Tooth"
    } else if p.style == Style::Rounded {
        "Radius"
    } else {
        "Space"
    };
    paint.text(
        r.center_bottom() - Vec2::Y * 5.,
        egui::Align2::CENTER_BOTTOM,
        format!("{space} {pitch}   ·   {quantity} {} µm", p.height_um),
        egui::FontId::proportional(11.),
        Color32::WHITE,
    );
}
fn radius_hint(p: &Profile) -> Option<String> {
    if p.shape != Shape::Accordion || p.style != Style::Rounded {
        return None;
    }
    let requested = p.flat_um as f64;
    let half = p.height_um as f64 * 0.5;
    let effective = requested.min(half) * p.radius_percent as f64 / 100.;
    let reason = if half < requested {
        "Radius limited to half the amplitude before applying the corner percentage."
    } else {
        "Radius includes the corner percentage."
    };
    Some(format!("Effective radius {effective:.1} µm. {reason}"))
}

fn controls(
    ui: &mut egui::Ui,
    p: &mut Profile,
    can_choose: bool,
    solved: Option<&Profile>,
    imported: bool,
) {
    ui.add_enabled_ui(can_choose, |ui| {
        ui.horizontal_wrapped(|ui| {
            for shape in [Shape::Accordion, Shape::Trombone, Shape::Sawtooth] {
                if ui
                    .selectable_value(&mut p.shape, shape, format!("{shape:?}"))
                    .changed()
                    && shape == Shape::Trombone
                {
                    p.lobes = 1;
                }
            }
        });
    });
    egui::CollapsingHeader::new("Preview")
        .default_open(true)
        .show(ui, |ui| diagram(ui, solved.unwrap_or(p)));
    let saw = p.shape == Shape::Sawtooth;
    ui.horizontal_wrapped(|ui| {
        ui.label(if saw { "Teeth" } else { "Lobes" });
        unit(ui, &mut p.lobes, "");
        ui.checkbox(&mut p.reverse, "Other side");
    });
    if saw {
        for (label, value, suffix) in [
            ("Min Joint", &mut p.min_joint_um, " µm"),
            ("Tooth Width", &mut p.tooth_width_um, " µm"),
            ("Min Height", &mut p.min_height_um, " µm"),
            ("Angle", &mut p.angle, "°"),
            ("Rounding", &mut p.rounding, "%"),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.label(label);
                unit(ui, value, suffix);
            });
        }
        ui.checkbox(&mut p.fixed_size, "Fixed Size");
    } else {
        field(
            ui,
            if p.style == Style::Rounded {
                "Radius"
            } else {
                "Space"
            },
            &mut p.flat_um,
            &mut p.space_step,
            " µm",
        );
        if p.style == Style::Rounded {
            if !imported && let Some(hint) = radius_hint(solved.unwrap_or(p)) {
                ui.small(hint);
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Corner radius");
                unit(ui, &mut p.radius_percent, "%");
            });
        } else {
            field(ui, "Miter", &mut p.miter, &mut p.miter_step, "%");
        }
        style(ui, p);
    }
    if field(
        ui,
        if saw {
            "Actual Height"
        } else if p.shape == Shape::Trombone {
            "Return length"
        } else {
            "Max Amplitude"
        },
        &mut p.height_um,
        &mut p.height_step,
        " µm",
    ) {
        p.goal = Goal::Height;
    }
    if ui.checkbox(&mut p.single_side, "Single Side").changed() && !p.single_side {
        p.shift_um = 0;
    }
    ui.collapsing("Position", |ui| {
        for (label, value) in [("Along", &mut p.offset_um), ("Across", &mut p.shift_um)] {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.add(egui::DragValue::new(value).suffix(" µm"));
            });
        }
        if p.shape == Shape::Accordion {
            ui.horizontal(|ui| {
                ui.label("Rotation");
                ui.add(egui::DragValue::new(&mut p.rotation_deg).suffix("°"));
            });
        }
    });
}
fn net_name(s: &ProjectState, id: Id) -> &str {
    s.pcb
        .nets
        .iter()
        .find(|n| n.id == id)
        .map_or("—", |n| &n.name)
}
fn target(ui: &mut egui::Ui, s: &ProjectState, track: Id, paired: bool, p: &mut Profile) {
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut p.goal, Goal::Manual, "Manual");
        ui.selectable_value(
            &mut p.goal,
            Goal::FromNet,
            if paired {
                "From Diff Pairs"
            } else {
                "From Net"
            },
        );
        ui.selectable_value(&mut p.goal, Goal::FromRules, "From Rules");
        ui.selectable_value(&mut p.goal, Goal::Increment, "Add length");
        ui.selectable_value(&mut p.goal, Goal::Height, "By height");
    });
    match p.goal {
        Goal::Increment | Goal::Manual => {
            ui.horizontal_wrapped(|ui| {
                ui.label(if p.goal == Goal::Increment {
                    "Add per lane"
                } else {
                    "Target"
                });
                unit(ui, &mut p.target_um, " µm");
            });
        }
        Goal::FromNet => {
            egui::ComboBox::from_id_salt("reference")
                .selected_text(p.reference.map_or("Choose reference", |id| net_name(s, id)))
                .show_ui(ui, |ui| {
                    if paired {
                        for pair in &s.pcb.board.signals.pairs {
                            ui.selectable_value(&mut p.reference, Some(pair.positive), &pair.name);
                        }
                    } else {
                        for n in &s.pcb.nets {
                            ui.selectable_value(&mut p.reference, Some(n.id), &n.name);
                        }
                    }
                });
            if let Some(id) = p.reference
                && let Ok(mm) = signals::pattern::reference_mm(s, id, paired)
            {
                ui.label(format!("Target   {mm:.6} mm"));
            }
        }
        Goal::FromRules => {
            ui.selectable_value(&mut p.rule, None, "All applicable constraints");
            let rows = signals::pattern::rule_rows(s, track, paired);
            let limit = |n: Option<f64>| n.map_or_else(|| "—".to_string(), |v| format!("{v:.4}"));
            for delay in [false, true] {
                if rows.iter().all(|r| r.delay != delay) {
                    continue;
                }
                ui.small(if delay { "Delay (ps)" } else { "Length (mm)" });
                for r in rows.iter().filter(|r| r.delay == delay) {
                    ui.selectable_value(&mut p.rule, Some(r.name.clone()), &r.name);
                    ui.small(format!("Min {}     Max {}", limit(r.min), limit(r.max)));
                }
            }
            match signals::pattern::rule_target(s, track, paired, p.rule.as_deref()) {
                Ok(t) => {
                    ui.label(format!("Target {t:.6} mm"));
                }
                Err(e) => {
                    ui.colored_label(Color32::YELLOW, e.to_string());
                }
            }
        }
        Goal::Height => {
            ui.small("Shape determines added length.");
        }
    }
    if matches!(p.goal, Goal::Manual | Goal::FromNet | Goal::FromRules) {
        ui.checkbox(&mut p.clip, "Clip to Target");
    } else {
        ui.colored_label(Color32::YELLOW, "Review skew and DRC after manual edits.");
    }
}
impl DesktopApp {
    pub(in super::super) fn pattern_properties(&mut self, ui: &mut egui::Ui) -> bool {
        self.sync_pattern();
        let Some(mut e) = self.tuning.edit.take() else {
            return false;
        };
        let Some(s) = self.state.as_ref() else {
            return false;
        };
        let g = e.ids.first().and_then(|&id| s.pcb.pattern(id));
        let track = e
            .tune
            .as_ref()
            .map(|t| t.track)
            .or_else(|| g.and_then(|p| p.members().next()))
            .unwrap_or_default();
        let paired = e
            .tune
            .as_ref()
            .map_or_else(|| g.is_some_and(|g| g.lanes.len() == 2), |t| t.paired);
        let title = if e.ids.len() > 1 {
            "Length Tuning · multiple"
        } else if g.is_some() {
            "Length Tuning"
        } else if paired {
            "Interactive Diff Pair Length Tuning"
        } else {
            "Interactive Length Tuning"
        };
        let mut lock = None;
        let mut apply = false;
        let mut cancel = false;
        let mut resume = false;
        ui.set_max_height(f32::INFINITY);
        ui.spacing_mut().item_spacing = Vec2::new(4., 4.);
        ui.spacing_mut().button_padding = Vec2::new(4., 3.);
        ui.strong(title);
        if g.is_some() {
            let mut enabled = e
                .ids
                .iter()
                .any(|&id| s.pcb.pattern(id).is_some_and(Pattern::generator_locked))
                || s.pcb
                    .tracks
                    .iter()
                    .any(|t| self.selection.ids.contains(&t.id) && t.locked)
                || s.pcb
                    .board
                    .primitives
                    .iter()
                    .any(|a| self.selection.ids.contains(&a.id) && a.locked);
            if ui.checkbox(&mut enabled, "Locked").changed() {
                lock = Some(enabled);
            }
        }
        ui.horizontal_wrapped(|ui| {
            if e.tune.is_some() {
                if e.paused {
                    resume = ui.button("Resume").clicked();
                } else if ui.button("Pause · Tab").clicked() {
                    e.paused = true;
                }
            }
            apply = ui
                .add_enabled(
                    !track.is_nil() && e.drag.is_none() && e.profile.valid(),
                    egui::Button::new("Apply"),
                )
                .clicked();
            cancel = ui.button("Cancel").clicked();
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.tuning.search)
                .hint_text("Search")
                .desired_width(ui.available_width()),
        );
        let query = self.tuning.search.to_lowercase();
        let show = |keys: &str| keys.contains(&query);
        ui.separator();
        if e.ids.len() > 1 {
            ui.small("Only common style and layer edits are available.");
            style(ui, &mut e.profile);
        } else {
            if show("net information differential pair length delay skew") {
                egui::CollapsingHeader::new("Net Information")
                    .default_open(g.is_some())
                    .show(ui, |ui| {
                        let net = s
                            .pcb
                            .tracks
                            .iter()
                            .find(|a| a.id == track)
                            .map(|a| a.net_id)
                            .or_else(|| g.map(|g| g.lanes[0].net_id));
                        if let Some(id) = net {
                            let mut ids = vec![id];
                            if let Some(pair) = s
                                .pcb
                                .board
                                .signals
                                .pairs
                                .iter()
                                .find(|p| p.nets().contains(&id))
                            {
                                ui.label(format!("Differential Pair · {}", pair.name));
                                ids = pair.nets().to_vec();
                            } else if let Some(g) = g {
                                ids = g.lanes.iter().map(|l| l.net_id).collect();
                            }
                            let mut lengths = vec![];
                            for n in ids {
                                ui.strong(net_name(s, n));
                                if let Some(mm) = net_mm(s, n) {
                                    lengths.push(mm);
                                    ui.label(format!("Planar   {mm:.6} mm"));
                                }
                                for row in signals::timing::reports(s)
                                    .iter()
                                    .filter(|r| r.nets.contains(&n))
                                {
                                    if let Some(mm) = row.signal_mm {
                                        ui.label(format!("{}   {mm:.6} mm", row.name));
                                    }
                                    if let Some(ps) = row.delay_ps {
                                        ui.label(format!("Delay   {ps:.3} ps"));
                                    }
                                }
                            }
                            if let [a, b] = lengths.as_slice() {
                                ui.label(format!("Planar skew   {:.6} mm", (a - b).abs()));
                            }
                        } else {
                            ui.small("Pick a routed trace.");
                        }
                    });
            }
            if show("target manual from net rules clip add increment") {
                egui::CollapsingHeader::new("Target")
                    .default_open(g.is_none())
                    .show(ui, |ui| target(ui, s, track, paired, &mut e.profile));
            }
            if show(
                "pattern shape style amplitude height space pitch angle miter rounding tooth radius side fixed size joint position accordion trombone sawtooth",
            ) {
                egui::CollapsingHeader::new("Pattern")
                    .default_open(true)
                    .show(ui, |ui| {
                        let solved = e
                            .trial
                            .as_ref()
                            .filter(|(a, _)| a == &e.action())
                            .and_then(|(_, res)| res.as_ref().ok())
                            .and_then(|next| next.pcb.board.patterns.last())
                            .map(|trial| &trial.profile);
                        controls(
                            ui,
                            &mut e.profile,
                            e.tune.as_ref().is_some_and(|t| t.track.is_nil()),
                            solved,
                            g.is_some_and(|g| g.source.is_some()),
                        )
                    });
            }
            if let Some(g) = g
                && let Some(src) = &g.source
            {
                ui.collapsing("KiCad source · original values",|ui|{
 ui.label(g.id.to_string());
 for l in &g.lanes{ui.label(format!("{} members · {:.6} mm now",l.original.len(),l.length_mm()));}
 if src.reconciled{ui.label("Baseline adjusted along original axis to routed attachments.");}
 for (k,v) in &src.fields{ui.label(format!("{k}   {v}"));}
 ui.small("Source settings and sentinel bounds are not active rules. Regeneration uses the native controls above.");
 });
                if !g.editable() {
                    ui.colored_label(
                        Color32::YELLOW,
                        format!(
                            "Review {}. Explode to edit copper.",
                            src.unsupported.join(", ")
                        ),
                    );
                }
            }
        }
        if g.is_some() {
            egui::ComboBox::from_label("Layer")
                .selected_text(s.pcb.board.title(e.layer))
                .show_ui(ui, |ui| {
                    for l in s.pcb.board.layers() {
                        if s.pcb.board.signal(l) {
                            ui.selectable_value(&mut e.layer, l, s.pcb.board.title(l));
                        }
                    }
                });
        }
        if !e.profile.valid() {
            ui.colored_label(
                Color32::YELLOW,
                "Use positive dimensions, 1–64 repeats, angle 1–89°, and 0–100%.",
            );
        }
        if let Some((_, Err(msg))) = &e.trial {
            ui.colored_label(Color32::YELLOW, msg);
        }
        if let Some(enabled) = lock {
            self.execute(Command::SetCopperLocked {
                object_ids: self.selection.ids.clone(),
                enabled,
            });
            return true;
        }
        if resume {
            e.paused = false;
            ui.memory_mut(|m| m.stop_text_input());
        }
        if apply {
            if e.preview(s).is_err() {
                self.tuning.edit = Some(e);
                return true;
            }
            if self.commit_pattern(&mut e) && e.tune.is_none() {
                return true;
            }
        }
        if !cancel {
            self.tuning.edit = Some(e);
        } else {
            self.tuning.cancel();
            self.status = "Tuning changes cancelled".into();
        }
        true
    }
}

#[test]
fn shallow_radius_is_explained_at_actual_height() {
    let mut p = Profile {
        style: Style::Rounded,
        height_um: 1000,
        ..Default::default()
    };
    for space in [1500, 1600] {
        p.flat_um = space;
        let text = radius_hint(&p).unwrap();
        assert!(text.contains("500.0 µm") && text.contains("half the amplitude"));
    }
    p.radius_percent = 80;
    assert!(radius_hint(&p).unwrap().contains("400.0 µm"));
}
