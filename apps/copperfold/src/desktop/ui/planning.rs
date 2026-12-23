use super::*;
use super::{physical::pick, signal_tools::choice};
use crate::desktop::surface;
use eda_engine::planning::{Job, Proposal, Scope};
use eda_model::planning::{Kind, Matrix, Plan, Topology};

#[derive(Default)]
pub(super) struct Controls {
    pub(super) net: Id,
    from: Id,
    to: Id,
    picking_to: bool,
    last_layer: bool,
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
                (Topology::Horizontal, "Horizontal"),
                (Topology::Vertical, "Vertical"),
                (Topology::Star, "Starburst"),
                (Topology::Daisy, "Daisy Simple"),
                (Topology::MidDriven, "Daisy MidDriven"),
                (Topology::Balanced, "Daisy Balanced"),
            ] {
                ui.selectable_value(&mut i.topology, top, label);
            }
            if i.topology == Topology::Balanced && !i.order.is_empty() && i.roles.is_empty() {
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
                self.last_layer = false;
                i.allowed.clear()
            }
            for l in signal_layers(s) {
                if ui
                    .selectable_label(i.allowed.contains(&l), s.pcb.board.title(l))
                    .clicked()
                {
                    if i.allowed.contains(&l) {
                        self.last_layer = i.allowed.iter().all(|x| *x == l);
                        if !self.last_layer {
                            i.allowed.retain(|x| *x != l)
                        }
                    } else {
                        self.last_layer = false;
                        i.allowed.push(l)
                    }
                }
            }
        });
        if self.last_layer {
            ui.colored_label(
                Color32::YELLOW,
                "Keep one layer selected. Choose Protect from automation to disable routing.",
            );
        }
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
                i.roles.insert(self.from, eda_model::planning::Role::Source);
            }
        });
        i.from_to.retain(|&[a, b]| {
            ui.horizontal(|ui| {
                ui.label(format!("{} to {}", name(a), name(b)));
                !ui.button("Remove").clicked()
            })
            .inner
        });
        ui.horizontal_wrapped(|ui| {
            use eda_model::planning::Role;
            ui.label("From node role");
            for (label, role) in [
                ("Source", Role::Source),
                ("Load", Role::Load),
                ("Terminator", Role::Terminator),
            ] {
                if ui
                    .selectable_label(i.roles.get(&self.from) == Some(&role), label)
                    .clicked()
                    && !self.from.is_nil()
                {
                    i.roles.insert(self.from, role);
                }
            }
            if ui.button("Reset role").clicked() {
                i.roles.remove(&self.from);
            }
        });
        for (id, role) in &i.roles {
            ui.small(format!("{} · {role:?}", name(*id)));
        }
        ui.label("Explicit order · remaining pads follow in document order");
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
pub(super) fn unrouted(ui: &mut egui::Ui, p: &mut Plan) {
    ui.strong("Electrical · Un-Routed Net");
    ui.checkbox(&mut p.check_incomplete, "Check for incomplete connections");
    ui.small("This PCB · all nets · batch only. Flag touching copper where center paths miss or a direct pour misses the terminal center. Connectivity stays unchanged.");
    ui.separator();
}
pub(super) fn escape(ui: &mut egui::Ui, s: &ProjectState, p: &mut Plan) {
    ui.strong("Clearance matrix · first matching row · minimum gaps in µm");
    ui.small("A room applies when either shape enters it. Same-net track contacts are exempt. Via to SMD gaps apply even on contact.");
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
    ui.strong("Electrical, manufacturing and SMT checks");
    ui.small("Copper must stay on the board even at zero edge clearance. Touching the edge gives zero gap.");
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
    all: bool,
    selected: Vec<Id>,
    scope: Scope,
    job: Job,
    proposal: Option<Proposal>,
}
impl DesktopApp {
    pub(super) fn start_preflight(&mut self, all: bool) {
        let selected = std::mem::take(&mut self.selection.ids);
        self.reset_editor_interaction();
        if let (Some(s), Some(rev)) = (&self.state, self.revision) {
            self.preflight = Some(Editor {
                selected,
                all,
                rev,
                scope: Scope::default(),
                proposal: None,
                job: Job::start(s.clone(), rev, Scope::default(), None),
            });
        }
    }
    pub(super) fn setup_button(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Auto Route", |ui| {
            self.batch_menu(ui);
            if ui.button("Setup…").clicked() {
                ui.close();
                self.start_preflight(false)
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
        let mut goto = None;
        let mut batch = false;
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
                pick(
                    ui,
                    "Layer",
                    &mut e.scope.layer,
                    signal_layers(s).map(|l| (l, s.pcb.board.title(l))),
                );
                ui.checkbox(&mut e.scope.guided, "Guided");
                ui.menu_button("Components", |ui| {
                    ui.checkbox(&mut e.scope.between, "Both endpoints");
                    for c in &s.pcb.components {
                        if ui
                            .checkbox(&mut e.scope.components.contains(&c.id), &c.designator)
                            .changed()
                        {
                            if e.scope.components.contains(&c.id) {
                                e.scope.components.retain(|id| *id != c.id)
                            } else {
                                e.scope.components.push(c.id)
                            }
                        }
                    }
                });
                if e.scope.connection.is_some() && ui.button("All connections").clicked() {
                    e.scope.connection = None;
                }
                restart = ui.button("Recheck").clicked() || e.scope != old;
            });
            ui.separator();
            if !job.finished {
                ctx.request_repaint_after(Duration::from_millis(60));
                ui.add(
                    egui::ProgressBar::new(job.done as f32 / job.total as f32).show_percentage(),
                );
                if ui.button("Stop").clicked() {
                    e.job.request_cancel()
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
                        ui.small(
                            report
                                .counts
                                .iter()
                                .map(|(k, v)| format!("{k} {v}"))
                                .collect::<Vec<_>>()
                                .join(" · "),
                        );
                        let old = e.scope.connection;
                        review = report_rows(ui, s, report, &mut goto, &mut e.scope.connection);
                        restart |= old != e.scope.connection;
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
                if e.all {
                    batch = ui
                        .add_enabled(
                            job.report.is_some() && !restart,
                            egui::Button::new("Continue to Auto Route All…"),
                        )
                        .clicked();
                }
                if !e.all {
                    batch = ui.button("Edit routing strategy…").clicked();
                }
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
        } else if batch {
            self.batch_all(!e.all, e.selected)
        } else if let Some((f, rule)) = goto {
            if !rule {
                self.locate_finding(super::diagnostics::Check::Drc, &f, None)
            } else if f.rule_id == "DRC_ROUTING_PLAN" {
                if let Some(net) = eda_engine::geometry::copper(s)
                    .iter()
                    .find_map(|c| c.net_id.filter(|_| f.object_ids.contains(&c.object_id)))
                {
                    self.physical_ui.planning.net = net;
                }
                self.edit_report_owner(
                    if f.explanation.contains("layer") {
                        5
                    } else {
                        6
                    },
                    0,
                )
            } else {
                self.edit_check(&f.rule_id, Some(&f))
            }
        } else if rules {
            self.open_physical_tab(5);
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
    goto: &mut Option<(eda_model::Finding, bool)>,
    connection: &mut Option<[Id; 2]>,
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
            ui.collapsing("Rules, drill pairs and protected copper", |ui| {
                ui.small(&row.hint);
                let source = |idx: Option<usize>| {
                    idx.and_then(|i| s.pcb.board.routing.rules.get(i))
                        .map_or("Default", |r| r.name.as_str())
                };
                for c in &row.coverage {
                    ui.label(format!(
                        "{} · {} · width {:.1} µm ({}) · gap {:.1} µm ({})",
                        s.pcb.board.title(c.layer),
                        c.direction.map_or("Any".into(), |d| format!("{d}°")),
                        c.width as f64 * 0.00254,
                        source(c.width_rule),
                        c.clearance as f64 * 0.00254,
                        source(c.clearance_rule)
                    ));
                    if let Some(msg) = &c.conflict {
                        ui.colored_label(Color32::YELLOW, msg);
                    }
                }
                for &[a, b] in &row.drill_pairs {
                    ui.label(format!(
                        "Drill · {} to {}",
                        s.pcb.board.title(a),
                        s.pcb.board.title(b)
                    ));
                }
                for id in &row.protected {
                    ui.label(format!(
                        "Protected · {} · {id}",
                        super::diagnostics::object_name(s, *id)
                    ));
                }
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
                        if ui.small_button("Only").clicked() {
                            *connection = Some([c.start.id, c.end.id]);
                        }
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
            ui.horizontal_wrapped(|ui| {
                if ui.button("Locate").clicked() {
                    *goto = Some((f.clone(), false))
                }
                if ui.button("Rule…").clicked() {
                    *goto = Some((f.clone(), true))
                }
                ui.label(format!("{} · {}", f.rule_id, f.explanation));
            });
        }
    });

    review
}

impl DesktopApp {
    pub(super) fn paint_from_to_canvas(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        s: &ProjectState,
        v: &View,
    ) -> bool {
        if self.from_to.is_none() {
            return false;
        }
        let painter = ui.painter_at(v.rect);
        painter.rect_filled(v.rect, 0., self.workspace_color);
        self.paint_board(&painter, s, v, &self.selection, self.grid, false);
        draw_pcb_components(&painter, s, v, &self.selection, self.pcb_options());
        let e = self.from_to.as_mut().unwrap();
        let lands = eda_engine::geometry::lands(s);
        let point = |id| {
            lands
                .iter()
                .find(|c| c.object_id == id)
                .map(|c| v.screen(c.shape.center()))
        };
        if response.clicked()
            && let Some(pos) = response.hover_pos()
            && let Some((pad, net, _)) = s
                .pcb
                .pads
                .iter()
                .filter_map(|p| Some((p.id, p.net_id?, point(p.id)?.distance(pos))))
                .filter(|p| p.2 < 12.)
                .min_by(|a, b| a.2.total_cmp(&b.2))
        {
            if !e.picking_to || e.net != net {
                e.net = net;
                e.from = pad;
                e.picking_to = true
            } else {
                e.to = pad;
                e.picking_to = false
            }
        }
        if let Some(i) = s.pcb.board.routing.planning.nets.get(&e.net) {
            for &[a, b] in &i.from_to {
                if let (Some(a), Some(b)) = (point(a), point(b)) {
                    painter.extend(egui::Shape::dashed_line(
                        &[a, b],
                        Stroke::new(2., Color32::YELLOW),
                        7.,
                        4.,
                    ));
                }
            }
        }
        for id in [e.from, e.to] {
            if let Some(q) = point(id) {
                painter.circle_stroke(q, 8., Stroke::new(1., Color32::WHITE));
            }
        }
        if response.secondary_clicked() {
            self.from_to = None;
        }
        true
    }
    pub(super) fn show_from_to_window(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.from_to.take() else {
            return;
        };
        let Some(s) = &self.state else { return };
        if self.tab != Tab::Pcb {
            return;
        }
        let mut plan = s.pcb.board.routing.planning.clone();
        let mut open = true;
        surface::tool("PCB · From-To Editor")
            .open(&mut open)
            .default_width(330.)
            .show(ctx, |ui| {
                let nets: Vec<_> = s.pcb.nets.iter().map(|n| (n.id, n.name.clone())).collect();
                if !nets.iter().any(|n| n.0 == e.net) {
                    e.net = self
                        .highlight_net
                        .or_else(|| nets.first().map(|n| n.0))
                        .unwrap_or_default()
                }
                ui.horizontal(|ui| choice(ui, "Net", &mut e.net, &nets));
                let pads: Vec<_> = s
                    .pcb
                    .pads
                    .iter()
                    .filter(|p| p.net_id == Some(e.net))
                    .map(|p| (p.id, super::diagnostics::object_name(s, p.id)))
                    .collect();
                ui.small(if e.picking_to {
                    "Pick the second pad."
                } else {
                    "Pick two pads or choose nodes below."
                });
                ui.horizontal(|ui| {
                    for (k, (label, id)) in [("From", &mut e.from), ("To", &mut e.to)]
                        .into_iter()
                        .enumerate()
                    {
                        if !pads.iter().any(|p| p.0 == *id) {
                            *id = pads.get(k).map_or(Id::nil(), |p| p.0)
                        }
                        choice(ui, label, id, &pads);
                    }
                });
                if pads.len() < 2 {
                    return;
                }
                let mut intent = plan.nets.get(&e.net).cloned().unwrap_or_default();
                let edge = [e.from, e.to];
                let ok = e.from != e.to
                    && !intent
                        .from_to
                        .iter()
                        .any(|x| *x == edge || *x == [e.to, e.from]);
                if ui
                    .add_enabled(ok, egui::Button::new("Add From To"))
                    .clicked()
                {
                    intent.from_to.push(edge);
                    e.picking_to = false;
                }
                egui::ScrollArea::vertical()
                    .max_height(220.)
                    .show(ui, |ui| {
                        intent.from_to.retain(|&[a, b]| {
                            ui.horizontal(|ui| {
                                ui.label(format!(
                                    "{} to {}",
                                    super::diagnostics::object_name(s, a),
                                    super::diagnostics::object_name(s, b)
                                ));
                                !ui.button("Remove").clicked()
                            })
                            .inner
                        });
                    });
                if intent == Default::default() {
                    plan.nets.remove(&e.net);
                } else {
                    plan.nets.insert(e.net, intent);
                }
            });
        if plan != s.pcb.board.routing.planning {
            self.execute_result(Command::SetRoutingPlan { spec: plan });
        }
        if open {
            self.from_to = Some(e)
        }
    }
}
