use super::*;
use super::{physical::pick, signal_tools::choice};
use crate::desktop::surface;
use eda_engine::planning::{Job, Proposal, Scope};
use eda_model::planning::{Kind, Matrix, Plan, Topology};

#[derive(Default)]
pub(super) struct Controls {
    net: Id,
    from: Id,
    to: Id,
}
fn signal_layers(p: &ProjectState) -> impl Iterator<Item = Layer> + '_ {
    p.pcb
        .board
        .layers()
        .into_iter()
        .filter(|l| p.pcb.board.signal(*l))
}
impl Controls {
    pub(super) fn intent(&mut self, ui: &mut egui::Ui, s: &ProjectState, p: &mut Plan) {
        let nets: Vec<_> = s.pcb.nets.iter().map(|n| (n.id, n.name.clone())).collect();
        let Some(first) = nets.first() else {
            ui.label("Update the PCB to add nets.");
            return;
        };
        if !nets.iter().any(|x| x.0 == self.net) {
            self.net = first.0
        }
        ui.horizontal(|ui| {
            choice(ui, "Net", &mut self.net, &nets);
            ui.small("Connection order controls airwires. Existing copper stays in place.");
        });
        let mut i = p.nets.get(&self.net).cloned().unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label("Routing priority");
            ui.add(egui::DragValue::new(&mut i.priority).range(0..=100));
            ui.checkbox(&mut i.protect, "Protect from automation");
        });
        ui.horizontal_wrapped(|ui| {
            for (top, label) in [
                (Topology::Shortest, "Shortest"),
                (Topology::Star, "Starburst"),
                (Topology::Daisy, "Daisy Simple"),
                (Topology::MidDriven, "Daisy MidDriven"),
                (Topology::Balanced, "Daisy Balanced"),
            ] {
                ui.selectable_value(&mut i.topology, top, label);
            }
            if i.topology == Topology::Balanced {
                ui.label("Branches");
                i.branches = i.branches.max(2);
                ui.add(egui::DragValue::new(&mut i.branches).range(2..=64));
            }
        });
        if matches!(
            i.topology,
            Topology::Daisy | Topology::MidDriven | Topology::Balanced
        ) {
            ui.horizontal(|ui| {
                let mut on = i.max_stub_um.is_some();
                if ui.checkbox(&mut on, "Maximum stub length (µm)").changed() {
                    i.max_stub_um = on.then_some(1000);
                }
                if let Some(v) = &mut i.max_stub_um {
                    ui.add(egui::DragValue::new(v));
                }
            });
        } else {
            i.max_stub_um = None;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Permitted layers");
            if ui
                .selectable_label(i.allowed.is_empty(), "All signal layers")
                .clicked()
            {
                i.allowed.clear()
            }
            for l in signal_layers(s) {
                if ui
                    .selectable_label(i.allowed.contains(&l), s.pcb.board.title(l))
                    .clicked()
                {
                    if i.allowed.contains(&l) {
                        i.allowed.retain(|x| *x != l)
                    } else {
                        i.allowed.push(l)
                    }
                }
            }
        });
        let pads: Vec<_> = s
            .pcb
            .pads
            .iter()
            .filter(|a| a.net_id == Some(self.net))
            .map(|a| {
                let c = s
                    .pcb
                    .components
                    .iter()
                    .find(|c| c.id == a.component_id)
                    .map_or("?", |c| c.designator.as_str());
                (a.id, format!("{}-{}", c, a.number))
            })
            .collect();
        let name = |id| {
            pads.iter()
                .find(|p| p.0 == id)
                .map_or("?", |p| p.1.as_str())
        };
        if !pads.iter().any(|x| x.0 == self.from) {
            self.from = pads.first().map_or(Id::nil(), |p| p.0)
        }
        if !pads.iter().any(|x| x.0 == self.to) {
            self.to = pads.get(1).map_or(Id::nil(), |p| p.0)
        }
        ui.separator();
        ui.strong("From-To Editor");
        ui.horizontal(|ui| {
            choice(ui, "From", &mut self.from, &pads);
            choice(ui, "To", &mut self.to, &pads);
            if ui
                .add_enabled(self.from != self.to, egui::Button::new("Add From To"))
                .clicked()
            {
                i.from_to.push([self.from, self.to])
            }
            if ui
                .add_enabled(!self.from.is_nil(), egui::Button::new("Set Source"))
                .clicked()
            {
                i.order.retain(|v| *v != self.from);
                i.order.insert(0, self.from);
            }
        });
        i.from_to.retain(|&[a, b]| {
            ui.horizontal(|ui| {
                ui.label(format!("{} to {}", name(a), name(b)));
                !ui.button("Remove").clicked()
            })
            .inner
        });
        ui.label("Source and load order · unspecified pads follow in document order");
        ui.horizontal_wrapped(|ui| {
            let mut drop = None;
            for (k, &id) in i.order.iter().enumerate() {
                if ui.button(format!("{} ×", name(id))).clicked() {
                    drop = Some(k)
                }
            }
            if let Some(k) = drop {
                i.order.remove(k);
            }
            if ui
                .add_enabled(
                    !self.to.is_nil() && !i.order.contains(&self.to),
                    egui::Button::new("Append To pad"),
                )
                .clicked()
            {
                i.order.push(self.to);
            }
        });
        if i == Default::default() {
            p.nets.remove(&self.net);
        } else {
            p.nets.insert(self.net, i);
        }
    }
}
fn kind(ui: &mut egui::Ui, label: &str, k: &mut Kind) {
    egui::ComboBox::from_id_salt(label)
        .width(70.)
        .selected_text(format!("{k:?}"))
        .show_ui(ui, |ui| {
            for v in [Kind::Any, Kind::Track, Kind::Pad, Kind::Via] {
                ui.selectable_value(k, v, format!("{v:?}"));
            }
        });
}
pub(super) fn escape(ui: &mut egui::Ui, s: &ProjectState, p: &mut Plan) {
    ui.strong("Clearance matrix · first matching row · minimum gaps in µm");
    ui.small("A room applies when either shape enters it. Same-net contacts remain connected.");
    let mut up = None;
    let mut remove = None;
    for (j, r) in p.matrix.iter_mut().enumerate() {
        ui.push_id(j, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("{}", j + 1));
                kind(ui, "First", &mut r.first);
                kind(ui, "Second", &mut r.second);
                ui.add(
                    egui::DragValue::new(&mut r.gap_um)
                        .range(1..=100000)
                        .suffix(" µm"),
                );
                ui.checkbox(&mut r.same_net, "Same net");
                if ui.add_enabled(j > 0, egui::Button::new("Raise")).clicked() {
                    up = Some(j)
                }
                if ui.button("Remove").clicked() {
                    remove = Some(j)
                }
            });
            ui.horizontal_wrapped(|ui| {
                pick(
                    ui,
                    "Layer",
                    &mut r.layer,
                    signal_layers(s).map(|l| (l, s.pcb.board.title(l))),
                );
                pick(
                    ui,
                    "Room",
                    &mut r.room,
                    s.pcb
                        .board
                        .placement
                        .rooms
                        .iter()
                        .map(|r| (r.name.clone(), r.name.clone())),
                );
                pick(
                    ui,
                    "Net",
                    &mut r.net,
                    s.pcb.nets.iter().map(|n| (n.id, n.name.clone())),
                );
            });
        });
    }
    if let Some(k) = up {
        p.matrix.swap(k, k - 1)
    }
    if let Some(k) = remove {
        p.matrix.remove(k);
    }
    if ui.button("Add clearance row").clicked() {
        p.matrix.push(Matrix {
            gap_um: 250,
            ..Default::default()
        })
    }
    ui.separator();
    ui.strong("Electrical and manufacturing checks");
    ui.checkbox(
        &mut p.check_apertures,
        "Collapsed solder mask or paste apertures and touching paste windows",
    );
    ui.checkbox(&mut p.check_thermals, "Interrupted thermal relief spokes");
    ui.checkbox(
        &mut p.check_unassigned,
        "Unconnected pins · no net and no connecting track",
    );
    ui.horizontal(|ui| {
        let mut on = p.min_angle_deg.is_some();
        if ui
            .checkbox(&mut on, "Minimum angle between tracks")
            .changed()
        {
            p.min_angle_deg = on.then_some(90);
        }
        if let Some(a) = &mut p.min_angle_deg {
            ui.add(egui::DragValue::new(a).range(1..=180).suffix("°"));
        }
    });
    ui.horizontal(|ui| {
        let mut on = p.max_plane_um.is_some();
        if ui
            .checkbox(&mut on, "Maximum SMD to plane length")
            .changed()
        {
            p.max_plane_um = on.then_some(2500);
        }
        if let Some(v) = &mut p.max_plane_um {
            ui.add(egui::DragValue::new(v).range(1..=u32::MAX).suffix(" µm"));
        }
        ui.small("Assigned stack planes · routed centers");
    });
    ui.strong("Surface pad escape and narrow tracks");
    let e = &mut p.escape;
    ui.horizontal(|ui| {
        ui.checkbox(&mut e.axial, "Axial entry");
        ui.checkbox(&mut e.no_via_under_smd, "Prohibit vias under surface pads");
    });
    egui::Grid::new("escape").show(ui, |ui| {
        for (label, v) in [
            ("First bend from pad", &mut e.first_bend_um),
            ("Same-net via gap", &mut e.via_distance_um),
            ("Narrow below", &mut e.neck_below_um),
            ("Maximum narrow run", &mut e.max_neck_um),
        ] {
            ui.label(label);
            ui.add(egui::DragValue::new(v).suffix(" µm"));
            ui.end_row();
        }
    });
}
pub(super) fn weights(ui: &mut egui::Ui, s: &ProjectState, p: &mut Plan) {
    ui.strong("Layer directions · preferences only");
    for l in signal_layers(s) {
        ui.horizontal(|ui| {
            ui.label(s.pcb.board.title(l));
            let mut d = p.directions.iter().find(|r| r.0 == l).map(|r| r.1);
            let old = d;
            for (v, title) in [
                (None, "Any"),
                (Some(0), "Horizontal"),
                (Some(90), "Vertical"),
                (Some(45), "45°"),
                (Some(135), "135°"),
            ] {
                ui.selectable_value(&mut d, v, title);
            }
            if let Some(n) = &mut d {
                ui.add(egui::DragValue::new(n).range(0..=179).suffix("°"));
            }
            if d != old {
                p.directions.retain(|r| r.0 != l);
                if let Some(v) = d {
                    p.directions.push((l, v))
                }
            }
        });
    }
    ui.separator();
    ui.strong("Trial costs · lower totals preferred");
    let c = &mut p.costs;
    egui::Grid::new("cost").show(ui, |ui| {
        for (label, v) in [
            ("Length per µm", &mut c.length),
            ("Bend", &mut c.bend),
            ("Via", &mut c.via),
            ("Off-axis travel per µm", &mut c.wrong_way),
            ("Nearby obstacle", &mut c.congestion),
            ("Timing finding", &mut c.timing),
        ] {
            ui.label(label);
            ui.add(egui::DragValue::new(v));
            ui.end_row();
        }
    });
    if ui.button("Reset costs").clicked() {
        *c = Default::default()
    }
}

pub(super) struct Editor {
    rev: ProjectRevision,
    scope: Scope,
    job: Job,
    proposal: Option<Proposal>,
}
impl DesktopApp {
    pub(super) fn setup_button(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Auto Route", |ui| {
            self.batch_menu(ui);
            if ui.button("Setup…").clicked() {
                ui.close();
                self.reset_editor_interaction();
                if let (Some(s), Some(rev)) = (&self.state, self.revision) {
                    self.preflight = Some(Editor {
                        rev,
                        scope: Scope::default(),
                        proposal: None,
                        job: Job::start(s.clone(), rev, Scope::default(), None),
                    });
                }
            }
        });
    }
    pub(super) fn planning_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.preflight.take() else {
            return;
        };
        let Some(s) = &self.state else { return };
        if Some(e.rev) != self.revision {
            self.status = "Board changed · reopen routing setup".into();
            return;
        }
        let (mut close, mut rules, mut commit, mut restart) = (false, false, false, false);
        let mut review = None;
        let contents = |ui: &mut egui::Ui| {
            ui.set_width(780.);
            ui.heading("Auto Route Setup · Preflight");
            ui.small("Inspect open connections and trial straight segments. Eligibility does not guarantee a clear path.");
            let job = e.job.status.lock().unwrap();
            ui.horizontal_wrapped(|ui| {
                let old = e.scope.clone();
                let mut net = e.scope.nets.first().copied();
                pick(
                    ui,
                    "Net",
                    &mut net,
                    s.pcb.nets.iter().map(|n| (n.id, n.name.clone())),
                );
                e.scope.nets = net.into_iter().collect();
                pick(
                    ui,
                    "Class",
                    &mut e.scope.class,
                    s.pcb
                        .board
                        .routing
                        .classes
                        .iter()
                        .map(|c| (c.name.clone(), c.name.clone())),
                );
                pick(
                    ui,
                    "Room",
                    &mut e.scope.room,
                    s.pcb
                        .board
                        .placement
                        .rooms
                        .iter()
                        .map(|r| (r.name.clone(), r.name.clone())),
                );
                ui.checkbox(&mut e.scope.guided, "Guided");
                restart = ui.button("Recheck").clicked() || e.scope != old;
            });
            ui.separator();
            if !job.finished {
                ctx.request_repaint_after(Duration::from_millis(60));
                ui.add(
                    egui::ProgressBar::new(job.done as f32 / job.total as f32).show_percentage(),
                );
                if ui.button("Stop").clicked() {
                    e.job.cancel()
                }
            } else if let Some(err) = &job.error {
                ui.colored_label(Color32::YELLOW, err);
            }
            if let Some(report) = &job.report {
                ui.label(format!(
                    "{} nets · {} open connections in scope · {} board findings",
                    report.rows.len(),
                    report.rows.iter().map(|r| r.selected.len()).sum::<usize>(),
                    report.findings.len()
                ));
                egui::ScrollArea::vertical()
                    .max_height(315.)
                    .show(ui, |ui| {
                        review = report_rows(ui, s, report);
                    });
            }
            if let Some(t) = &job.trial
                && !restart
            {
                let r = &t.score;
                if let Some(track) = t.tracks.first() {
                    let net = s
                        .pcb
                        .nets
                        .iter()
                        .find(|n| n.id == track.net_id)
                        .map_or("?", |n| n.name.as_str());
                    ui.strong(format!(
                        "Trial · {} · {} · {:.3} mm wide",
                        net,
                        s.pcb.board.title(track.layer),
                        track.width as f64 * 0.00000254
                    ));
                }
                ui.label(format!(
                    "{} to {} groups · {:.3} mm · {} bends · {} vias · cost {:.1}",
                    t.before,
                    t.after,
                    r.length_um / 1000.,
                    r.bends,
                    r.vias,
                    r.total
                ));
                commit = ui.button("Apply reviewed route").clicked();
            }
            ui.separator();
            ui.horizontal(|ui| {
                rules = ui.button("Routing rules…").clicked();
                close = ui.button("Close").clicked();
                ui.small("Recheck discards the trial. Closing leaves copper untouched.");
            });
        };
        let modal = surface::dialog(ctx, "routing-preflight").show(ctx, contents);
        if commit && let Some(spec) = e.proposal.take() {
            if self.execute_result(Command::ApplyRouteTrial { spec }) {
                self.status = "Reviewed route applied · Ctrl+Z to undo".into()
            }
        } else if rules {
            self.physical_ui.tab = 5;
            self.show_constraints = true;
        } else if !close && !modal.should_close() {
            if restart || review.is_some() {
                e.job = Job::start(s.clone(), e.rev, e.scope.clone(), review.clone());
                e.proposal = review;
            }
            self.preflight = Some(e)
        }
    }
}

fn report_rows(
    ui: &mut egui::Ui,
    s: &ProjectState,
    report: &eda_engine::planning::Report,
) -> Option<Proposal> {
    let mut review = None;
    if !report.import_notes.is_empty() {
        ui.collapsing(
            format!(
                "Review {} imported rule notes before routing",
                report.import_notes.len()
            ),
            |ui| {
                for note in &report.import_notes {
                    ui.label(note);
                }
            },
        );
    }
    for row in &report.rows {
        ui.push_id(row.net, |ui| {
            ui.horizontal(|ui| {
                ui.strong(&row.name);
                ui.label(format!(
                    "{} · priority {} · {} groups · {} protected · {} replaceable",
                    row.status,
                    row.priority,
                    row.graph.groups,
                    row.protected.len(),
                    row.replaceable.len()
                ));
            });
            for &idx in &row.selected {
                let c = &row.graph.connections[idx];
                let name = |id: Id| {
                    s.pcb
                        .pads
                        .iter()
                        .find(|a| a.id == id)
                        .and_then(|a| {
                            s.pcb
                                .components
                                .iter()
                                .find(|v| v.id == a.component_id)
                                .map(|v| format!("{}-{}", v.designator, a.number))
                        })
                        .unwrap_or_else(|| id.to_string()[..8].to_string())
                };
                ui.push_id(idx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{} to {}", name(c.start.id), name(c.end.id)));
                        if row.status == "Eligible" {
                            for &l in &row.layers {
                                if c.start.layers & c.end.layers & l.bit() == 0 {
                                    continue;
                                }
                                if ui.button(format!("Try {}", s.pcb.board.title(l))).clicked() {
                                    let r =
                                        eda_engine::checks::physical::settings(s, row.net, l.bit());
                                    let vertices = [c.start.position, c.end.position]
                                        .map(|p| Coordinate {
                                            x: p.x.to_string(),
                                            y: p.y.to_string(),
                                            unit: Unit::Native,
                                        })
                                        .to_vec();
                                    review = Some(Proposal {
                                        net_id: row.net,
                                        width: eda_engine::planning::route_width(&r).to_string(),
                                        width_unit: Unit::Native,
                                        guided: true,
                                        replace: vec![],
                                        legs: vec![RouteLeg {
                                            width: None,
                                            layer: l,
                                            vertices,
                                            via: None,
                                        }],
                                    });
                                }
                            }
                        }
                    });
                });
            }
            ui.separator();
        });
    }
    ui.collapsing("Board findings", |ui| {
        for f in &report.findings {
            ui.label(format!("{} · {}", f.rule_id, f.explanation));
        }
    });

    review
}
