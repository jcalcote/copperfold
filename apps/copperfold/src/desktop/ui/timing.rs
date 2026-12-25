use super::signal_tools::{choice, dimension, layer, name};
use super::*;
use crate::desktop::surface;
use eda_engine::signals::{
    self, Action, Tune,
    timing::{self, Measurement, ParallelStatus},
};
use eda_model::{
    Layer,
    timing::{Leg, Path, Plan, Profile},
};

type Trial = Result<(ProjectState, Vec<Measurement>), String>;
pub(super) struct Editor {
    revision: Option<eda_model::ProjectRevision>,
    plan: Plan,
    selected: usize,
    profiles: bool,
    tune: Option<Tune>,
    live: bool,
    gauge: bool,
    automatic: bool,
    trial: Option<(Action, Trial)>,
}
fn option(ui: &mut egui::Ui, label: &str, v: &mut Option<u32>, default: u32, unit: &str) {
    let mut enabled = v.is_some();
    if ui.checkbox(&mut enabled, label).changed() {
        *v = enabled.then_some(default)
    }
    if let Some(n) = v {
        ui.add(egui::DragValue::new(n).suffix(unit));
    }
}
fn number(x: Option<f64>) -> String {
    x.map_or("—".into(), |a| format!("{a:.6}"))
}
fn readout(m: &Measurement) -> String {
    format!(
        "{}    {} mm    {} ps    {} vias    Δ {} mm / {} ps",
        m.name,
        number(m.signal_mm),
        number(m.delay_ps),
        m.vias,
        number(m.mismatch_mm),
        number(m.mismatch_ps)
    )
}
fn parallel_readout(s: &ProjectState, m: &Measurement) -> String {
    let name = |id| {
        s.pcb
            .nets
            .iter()
            .find(|n| n.id == id)
            .map_or("?", |n| n.name.as_str())
    };
    let mut value = match m.parallel_status {
        ParallelStatus::Disabled => "disabled".into(),
        ParallelStatus::Unavailable => "unavailable".into(),
        ParallelStatus::PairExcluded => "excluded (differential pair)".into(),
        ParallelStatus::Measured => {
            if let Some((a, b)) = m.parallel_measured_net.zip(m.parallel_opposing_net) {
                format!("{:.6} mm · {} vs {}", m.parallel_mm, name(a), name(b))
            } else {
                "0.000 mm".into()
            }
        }
    };
    if m.parallel_status == ParallelStatus::Measured {
        for &id in &m.parallel_excluded_nets {
            value.push_str(&format!(" · {} excluded (pair)", name(id)));
        }
    }
    format!("Parallel · {value}")
}
fn gauge(s: &ProjectState, next: &ProjectState, t: &Tune, automatic: bool) -> String {
    let measured = |state: &ProjectState| {
        timing::reports(state)
            .into_iter()
            .find(|r| r.objects.contains(&t.track))
            .and_then(|r| r.signal_mm)
    };
    let planar = |state: &ProjectState| {
        let net = state
            .pcb
            .tracks
            .iter()
            .find(|a| a.id == t.track)
            .map(|a| a.net_id);
        state
            .pcb
            .tracks
            .iter()
            .filter(|a| Some(a.net_id) == net)
            .flat_map(|a| a.vertices.windows(2))
            .map(|w| {
                (w[0].x.abs_diff(w[1].x) as f64).hypot(w[0].y.abs_diff(w[1].y) as f64) * 0.00000254
            })
            .sum::<f64>()
    };
    let (kind, before, actual) = match measured(s).zip(measured(next)) {
        Some((x, y)) => ("Signal", x, y),
        None => ("Planar", planar(s), planar(next)),
    };
    let (label, target) =
        if automatic && let Ok(g) = signals::automatic_target(s, t.track, t.paired) {
            ("automatic target", g.target_mm)
        } else {
            ("manual target", before + t.added_um as f64 / 1000.)
        };
    let mut text = format!(
        "{kind} actual {actual:.6} · {label} {target:.6} · {} {:.6} mm",
        if (actual * 1e6).round() > (target * 1e6).round() {
            "overrun"
        } else {
            "remaining"
        },
        (target - actual).abs()
    );
    for (row, path) in timing::reports(next)
        .iter()
        .zip(&next.pcb.board.timing.paths)
    {
        if !next
            .pcb
            .tracks
            .iter()
            .any(|a| row.objects.contains(&a.id) && !s.pcb.tracks.contains(a))
        {
            continue;
        }
        if let Some((mm, max)) = row.signal_mm.zip(path.max_um) {
            let limit = max.mm();
            let delta = limit - (mm * 1e6).round() / 1e6;
            text.push_str(&format!(
                "\n{}{} maximum {limit:.6} mm · budget {} {:.6} mm",
                row.name,
                path.length_rule
                    .as_ref()
                    .map_or_else(String::new, |name| format!(" · {name} ·")),
                if delta < 0. { "overrun" } else { "remaining" },
                delta.abs()
            ));
        }
        if let Some((ps, max)) = row.delay_ps.zip(path.max_ps) {
            let delta = max as f64 - ps;
            text.push_str(&format!(
                "\n{} maximum {max} ps · budget {} {:.3} ps",
                row.name,
                if delta < 0. { "overrun" } else { "remaining" },
                delta.abs()
            ));
        }
    }
    if let Some(pair) = signals::reports(next)
        .iter()
        .find(|p| p.tracks.contains(&t.track))
    {
        text.push_str(&format!(" · pair skew {:.6} mm", pair.skew_mm));
    }
    text
}
fn pad_list(s: &ProjectState) -> Vec<(Id, String)> {
    s.pcb
        .pads
        .iter()
        .filter_map(|a| {
            let c = s.pcb.components.iter().find(|c| c.id == a.component_id)?;
            let n = s.pcb.nets.iter().find(|n| Some(n.id) == a.net_id)?;
            Some((a.id, format!("{}-{}  {}", c.designator, a.number, n.name)))
        })
        .collect()
}
impl Editor {
    fn test(
        &mut self,
        s: &ProjectState,
        spec: &Action,
    ) -> &Result<(ProjectState, Vec<Measurement>), String> {
        if self.trial.as_ref().is_none_or(|(a, _)| a != spec) {
            self.trial = Some((
                spec.clone(),
                signals::preview(s, spec)
                    .map(|next| {
                        let rows = timing::reports(&next);
                        (next, rows)
                    })
                    .map_err(|e| e.to_string()),
            ))
        }
        &self.trial.as_ref().unwrap().1
    }
    fn profile_controls(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        ui.label("Use fabricator geometry and propagation data. Impedance is a target in Ω. Rates are fs/mm.");
        ui.horizontal(|ui| {
            option(ui, "Via delay", &mut self.plan.barrel_fs_mm, 6000, " fs/mm");
            option(
                ui,
                "Package delay",
                &mut self.plan.package_fs_mm,
                6000,
                " fs/mm",
            );
            if ui.button("Add layer profile").clicked() {
                self.plan.profiles.push(Profile {
                    name: "Profile".into(),
                    layer: Layer::TopCopper,
                    reference: None,
                    reference_net: None,
                    width_um: None,
                    gap_um: None,
                    fs_mm: None,
                    ohms: None,
                })
            }
        });
        let nets = s
            .pcb
            .nets
            .iter()
            .map(|n| (n.id, n.name.clone()))
            .collect::<Vec<_>>();
        let mut i = 0;
        self.plan.profiles.retain_mut(|r| {
            i += 1;
            ui.push_id(i, |ui| {
                ui.separator();
                let remove = ui
                    .horizontal(|ui| {
                        name(ui, "Profile", &mut r.name);
                        let mut l = Some(r.layer);
                        layer(ui, s, "Layer", &mut l, "");
                        r.layer = l.unwrap();
                        option(ui, "Rate", &mut r.fs_mm, 6000, " fs/mm");
                        ui.button("Remove").clicked()
                    })
                    .inner;
                ui.horizontal(|ui| {
                    option(ui, "Target", &mut r.ohms, 50, " Ω");
                    dimension(ui, "Width", &mut r.width_um, 250);
                    dimension(ui, "Pair gap", &mut r.gap_um, 350);
                });
                ui.horizontal(|ui| {
                    egui::ComboBox::from_label("Reference layer")
                        .selected_text(r.reference.map_or("None".into(), |l| l.key()))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut r.reference, None, "None");
                            for l in s.pcb.board.layers() {
                                if l != r.layer {
                                    ui.selectable_value(&mut r.reference, Some(l), l.key());
                                }
                            }
                        });
                    if r.reference.is_some() {
                        choice(ui, "Net", r.reference_net.get_or_insert(Id::nil()), &nets)
                    } else {
                        r.reference_net = None
                    }
                });
                !remove
            })
            .inner
        });
    }
    fn path_controls(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        let paths = &mut self.plan.paths;
        ui.horizontal(|ui| {
            if ui.button("From two-pad nets").clicked() {
                for n in &s.pcb.nets {
                    if let Some(l) = signals::terminals(s, n.id, None)
                        && !paths.iter().any(|p| {
                            p.name == n.name
                                || p.legs
                                    .iter()
                                    .any(|leg| [leg.start, leg.end].contains(&l.start))
                        })
                    {
                        paths.push(Path {
                            name: n.name.clone(),
                            legs: vec![Leg {
                                start: l.start,
                                end: l.end,
                            }],
                            ..Default::default()
                        })
                    }
                }
            }
            if ui.button("Add xSignal").clicked() {
                self.selected = paths.len();
                paths.push(Path {
                    name: format!("Path {}", self.selected + 1),
                    legs: vec![Leg::default()],
                    ..Default::default()
                })
            }
            if !paths.is_empty() {
                self.selected = self.selected.min(paths.len() - 1);
                egui::ComboBox::from_id_salt("path")
                    .selected_text(&paths[self.selected].name)
                    .show_ui(ui, |ui| {
                        for (i, p) in paths.iter().enumerate() {
                            ui.selectable_value(&mut self.selected, i, &p.name);
                        }
                    });
                if ui.button("Remove path").clicked() {
                    paths.remove(self.selected);
                    self.selected = self.selected.saturating_sub(1)
                }
            }
        });
        let Some(p) = paths.get_mut(self.selected) else {
            ui.label("Choose two pads per net. Add another leg to cross a series component.");
            return;
        };
        ui.horizontal(|ui| {
            name(ui, "Name", &mut p.name);
            name(ui, "Matched group", &mut p.group);
            name(ui, "Profile", &mut p.profile);
            ui.checkbox(&mut p.point_to_point, "Point to point");
        });
        let pads = pad_list(s);
        let mut i = 0;
        p.legs.retain_mut(|l| {
            i += 1;
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    choice(ui, "From", &mut l.start, &pads);
                    choice(ui, "To", &mut l.end, &pads);
                    if ui.button("Reverse").clicked() {
                        std::mem::swap(&mut l.start, &mut l.end)
                    }
                    !ui.button("Remove leg").clicked()
                })
                .inner
            })
            .inner
        });
        if ui.button("Add series leg").clicked() {
            p.legs.push(Leg::default())
        }
        ui.horizontal_wrapped(|ui| {
            for (id, label) in &pads {
                if p.legs.iter().any(|l| [l.start, l.end].contains(id)) {
                    let mut length = self.plan.pins.get(id).copied().unwrap_or_default();
                    ui.label(format!(
                        "Package {}",
                        label.split_whitespace().next().unwrap_or("")
                    ));
                    if ui
                        .add(egui::DragValue::new(&mut length).suffix(" µm"))
                        .changed()
                    {
                        if length == 0 {
                            self.plan.pins.remove(id);
                        } else {
                            self.plan.pins.insert(*id, length);
                        }
                    }
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            super::signal_tools::precise(ui, "Min length", &mut p.min_um, 40000);
            super::signal_tools::precise(ui, "Max length", &mut p.max_um, 50000);
            dimension(ui, "Group skew", &mut p.skew_um, 100);
        });
        ui.horizontal_wrapped(|ui| {
            option(ui, "Min delay", &mut p.min_ps, 100, " ps");
            option(ui, "Max delay", &mut p.max_ps, 500, " ps");
            option(ui, "Group skew (time)", &mut p.skew_ps, 10, " ps");
        });
        ui.horizontal_wrapped(|ui| {
            option(ui, "Max vias", &mut p.max_vias, 2, "");
            dimension(ui, "Return via radius", &mut p.return_um, 1500);
            dimension(ui, "Max parallel", &mut p.parallel_um, 10000);
            dimension(ui, "Within", &mut p.proximity_um, 500);
        });
        ui.small("Parallel sums distinct same-layer runs per net pair and excludes differential pairs. Earlier longest-run results may change.");
    }
    fn controls(&mut self, ui: &mut egui::Ui, s: &ProjectState) -> Action {
        if let Some(t) = &mut self.tune {
            ui.label("Set the total extra length for each lane. Move along the run to position the accordion.");
            ui.horizontal(|ui| {
                ui.label("Add");
                ui.add(egui::DragValue::new(&mut t.added_um).suffix(" µm"));
                ui.label("Lobes");
                ui.add(egui::DragValue::new(&mut t.lobes).range(1..=64));
                ui.label("Flat");
                ui.add(egui::DragValue::new(&mut t.flat_um).suffix(" µm"));
                ui.checkbox(&mut t.reverse, "Other side");
                ui.checkbox(&mut t.paired, "Tune pair");
            });
            ui.small("Fixed 45° miter · paired additions preserve skew. Tune only the shorter lane to reduce it.");
            ui.checkbox(&mut self.gauge, "Gauge (Shift+G)");
            if !t.track.is_nil() {
                match signals::automatic_target(s, t.track, t.paired) {
                    Ok(goal) => {
                        if ui
                            .button(format!(
                                "Automatic match {} · {:.6} → {:.6} mm",
                                goal.path, goal.length_mm, goal.target_mm
                            ))
                            .clicked()
                        {
                            t.added_um = goal.added_um;
                            self.automatic = true;
                        }
                        if t.added_um != goal.added_um {
                            self.automatic = false;
                        }
                    }
                    Err(err) => {
                        self.automatic = false;
                        ui.small(format!("Automatic match unavailable · {err}"));
                    }
                }
                if self.automatic {
                    ui.label("Automatic match active");
                } else {
                    ui.colored_label(Color32::YELLOW,"Manual addition · may increase mismatch or exceed timing limits. Review DRC.");
                }
            }
            return Action::Tune { tune: t.clone() };
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.profiles, false, "Paths and matched lengths");
            ui.selectable_value(&mut self.profiles, true, "Impedance and delay profiles");
        });
        ui.separator();
        if self.profiles {
            self.profile_controls(ui, s)
        } else {
            self.path_controls(ui, s)
        }
        Action::Timing {
            plan: self.plan.clone(),
        }
    }
}
impl DesktopApp {
    fn speed_start(&mut self, tune: Option<Tune>, live: bool) {
        self.reset_editor_interaction();
        let Some(s) = &self.state else { return };
        self.speed = Some(Editor {
            revision: self.revision,
            plan: s.pcb.board.timing.clone(),
            selected: 0,
            profiles: false,
            tune,
            live,
            gauge: true,
            automatic: false,
            trial: None,
        });
    }
    pub(super) fn selected_path(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        let [start, end] = self.selection.ids.as_slice() else {
            return;
        };
        if ![*start, *end]
            .iter()
            .all(|id| s.pcb.pads.iter().any(|p| p.id == *id))
            || !ui.button("Create xSignal from Selected Pins…").clicked()
        {
            return;
        }
        let leg = Leg {
            start: *start,
            end: *end,
        };
        ui.close();
        self.speed_start(None, false);
        if let Some(e) = &mut self.speed {
            e.selected = e.plan.paths.len();
            e.plan.paths.push(Path {
                name: format!("Path {}", e.selected + 1),
                legs: vec![leg],
                ..Default::default()
            });
        }
    }
    pub(super) fn timing_button(&mut self, ui: &mut egui::Ui) {
        if ui.button("xSignals…").clicked() {
            ui.close();
            self.speed_start(None, false)
        }
    }
    pub(super) fn tune_buttons(&mut self, ui: &mut egui::Ui, hit: Option<(Id, usize)>) {
        for (label, paired) in [
            ("Interactive Length Tuning", false),
            ("Interactive Diff Pair Length Tuning", true),
        ] {
            if ui.button(label).clicked() {
                let (track, segment) = hit.unwrap_or_default();
                ui.close();
                if hit.is_some()
                    && !self.state.as_ref().is_some_and(|s| {
                        s.pcb
                            .tracks
                            .iter()
                            .any(|a| a.id == track && a.layer == self.layer)
                    })
                {
                    self.status = "Select a straight run on the active layer".into();
                    return;
                }
                self.speed_start(
                    Some(Tune {
                        track,
                        segment,
                        added_um: 2000,
                        lobes: 2,
                        flat_um: 1500,
                        reverse: false,
                        paired,
                        offset_um: 0,
                    }),
                    hit.is_none(),
                )
            }
        }
    }
    pub(super) fn timing_dialog(&mut self, ctx: &egui::Context) {
        if self.speed.as_ref().is_none_or(|e| e.live) {
            return;
        }
        let mut e = self.speed.take().unwrap();
        if e.revision != self.revision {
            self.status = "Timing editor closed after project change".into();
            return;
        }
        let Some(s) = &self.state else { return };
        let mut commit = None;
        let mut close = false;
        let mut highlight = None;
        let allow_highlight = e.tune.is_none() && e.plan == s.pcb.board.timing;
        let modal=surface::dialog(ctx,"high-speed").show(ctx,|ui|{
 ui.set_width((ctx.content_rect().width()-48.).clamp(360.,745.));
 let tuning=e.tune.is_some();
 ui.heading(if tuning{"Interactive Length Tuning"}else{"xSignals"});
 let spec=egui::ScrollArea::vertical().max_height((ctx.content_rect().height()*0.48).max(160.)).show(ui,|ui|e.controls(ui,s)).inner;
 ui.separator();
 let automatic=e.automatic;
 let selected=e.selected;
 let valid=match e.test(s,&spec){
 Err(err)=>{ui.colored_label(Color32::YELLOW,err);false}
 Ok((next,rows))=>{
 if let Action::Tune{tune}=&spec{ui.label(gauge(s,next,tune,automatic));}

 let state=if allow_highlight{"Applied"}else{"Preview"};
 ui.small(format!("{state} · Centerline estimates in mm · missing package lengths count as zero · — indicates missing data"));
 egui::ScrollArea::vertical().id_salt("measures").max_height((ctx.content_rect().height()*0.52-170.).clamp(70.,190.)).show(ui,|ui|{
 for (index,r) in rows.iter().enumerate(){
 if !tuning && index==selected {ui.colored_label(ui.visuals().selection.stroke.color,format!("Selected · {}",r.name));}
 ui.horizontal_wrapped(|ui|{if ui.add_enabled(allow_highlight,egui::Button::new("Highlight")).on_disabled_hover_text("Apply the path settings before highlighting").clicked(){highlight=Some(r.objects.clone())}ui.strong(readout(r));});
 ui.small(format!("Planar tracks {:.6}   Path {:.6}   Via {:.6}   Package {:.6}   Branches {}",r.routed_mm,r.path_mm,r.via_mm,r.package_mm,r.branches));
 ui.label(parallel_readout(next,r));
 for msg in &r.issues{ui.colored_label(Color32::YELLOW,msg);}
 }
 });true}
 };
 ui.separator();
 ui.horizontal(|ui|{
 if tuning&&ui.button("Preview on PCB").clicked(){e.live=true}
 if ui.add_enabled(valid,egui::Button::new("Apply")).clicked(){commit=Some(spec)}
 close=ui.button("Cancel").clicked();
 });
 });
        if let Some(ids) = highlight {
            self.selection.ids = ids.into_iter().collect();
            self.status = "Path highlighted".into()
        } else if let Some(spec) = commit {
            if self.execute_result(Command::SignalTools { spec }) {
                self.status = "Timing edit applied · Ctrl+Z to undo".into()
            }
        } else if !close && !modal.should_close() {
            self.speed = Some(e)
        }
    }
    pub(super) fn timing_canvas(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        p: &egui::Painter,
        s: &ProjectState,
        v: &View,
    ) -> bool {
        if self.speed.as_ref().is_none_or(|e| !e.live) {
            return false;
        }
        let mut e = self.speed.take().unwrap();
        if self.revision != e.revision {
            self.status = "Project changed · reopen tuning".into();
            return true;
        }
        draw_pcb_components(p, s, v, &self.selection, self.pcb_options());
        if response.secondary_clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            let t = e.tune.as_mut().unwrap();
            if !t.track.is_nil() {
                t.track = Id::nil();
                t.offset_um = 0;
                e.automatic = false;
                e.trial = None;
                self.speed = Some(e);
                self.status = "Preview dropped · pick another run or Esc to exit".into();
                return true;
            }
            self.status = "Tuning cancelled".into();
            return true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Tab)) {
            e.live = false;
            self.speed = Some(e);
            return true;
        }
        let Some(pos) = response.hover_pos() else {
            self.speed = Some(e);
            return true;
        };
        let t = e.tune.as_mut().unwrap();
        use egui::Key;
        let key = |k| ui.input(|i| i.key_pressed(k));
        if key(Key::G) && ui.input(|i| i.modifiers.shift) {
            e.gauge = !e.gauge;
        }
        if key(Key::Comma) || key(Key::Period) {
            e.automatic = false;
            t.added_um = if key(Key::Comma) {
                t.added_um.saturating_sub(100).max(1)
            } else {
                t.added_um.saturating_add(100)
            };
        }
        if key(Key::Num3) {
            t.flat_um = t.flat_um.saturating_sub(100).max(1);
        }
        if key(Key::Num4) {
            t.flat_um = t.flat_um.saturating_add(100);
        }
        let mut message =
            "Click a horizontal or vertical track · Tab settings · Esc cancel".to_string();
        let mut color = Color32::LIGHT_GREEN;
        if t.track.is_nil() {
            let mut best = 10.;
            let mut nearest = None;
            for a in s.pcb.tracks.iter().filter(|a| a.layer == self.layer) {
                for (j, w) in a.vertices.windows(2).enumerate() {
                    let ends = [v.screen(w[0]), v.screen(w[1])];
                    let d = primitive::segment_distance(ends, pos);
                    if d < best {
                        best = d;
                        nearest = Some((ends, a.id, j));
                    }
                }
            }
            if let Some((ends, id, j)) = nearest {
                p.line_segment(ends, egui::Stroke::new(4., color));
                if response.clicked() {
                    t.track = id;
                    t.segment = j;
                }
            }
            if !t.track.is_nil() {
                ui.ctx().request_repaint();
            }
        } else if let Some(w) = s
            .pcb
            .tracks
            .iter()
            .find(|a| a.id == t.track)
            .and_then(|a| a.vertices.windows(2).nth(t.segment))
        {
            let axis = |q: Point| if w[0].x == w[1].x { q.y } else { q.x };
            t.offset_um = ((axis(v.native(pos, self.grid)) - (axis(w[0]) + axis(w[1])) / 2) as f64
                * 0.00254)
                .round() as i32;
            let mut changed = vec![];
            let mut fallback = String::new();
            let add = t.added_um;
            let tune = t.clone();
            let action = Action::Tune { tune: tune.clone() };
            let show = e.gauge;
            let automatic = e.automatic;
            match e.test(s, &action) {
                Err(msg) => {
                    message = format!("{msg} · Tab settings · Esc cancel");
                    color = Color32::YELLOW
                }
                Ok((next, rows)) => {
                    for a in next.pcb.tracks.iter().filter(|a| !s.pcb.tracks.contains(a)) {
                        changed.push(a.id);
                        if !rows.iter().any(|r| r.objects.contains(&a.id))
                            && let Some(n) = next.pcb.nets.iter().find(|n| n.id == a.net_id)
                        {
                            let mm = next
                                .pcb
                                .tracks
                                .iter()
                                .filter(|t| t.net_id == n.id)
                                .flat_map(|t| t.vertices.windows(2))
                                .map(|w| {
                                    (w[0].x.abs_diff(w[1].x) as f64)
                                        .hypot(w[0].y.abs_diff(w[1].y) as f64)
                                        * 0.00000254
                                })
                                .sum::<f64>();
                            fallback.push_str(&format!("\n{}    {:.6} mm of tracks", n.name, mm));
                        }
                        p.add(egui::Shape::line(
                            a.vertices.iter().map(|q| v.screen(*q)).collect(),
                            egui::Stroke::new(3., color),
                        ));
                    }
                    message = format!(
                        "+{add} µm · click to commit · Tab settings · Esc cancel{fallback}"
                    );
                    if show {
                        message.push_str(&format!("\n{}", gauge(s, next, &tune, automatic)));
                    }
                    if !automatic {
                        message.push_str("\nManual addition · review skew and DRC");
                    }
                    for r in rows
                        .iter()
                        .filter(|r| r.objects.iter().any(|id| changed.contains(id)))
                    {
                        message.push_str(&format!("\n{}", readout(r)));
                        if !r.issues.is_empty() {
                            color = Color32::YELLOW;
                            message.push_str(&format!("\n{}", r.issues.join(" · ")));
                        }
                    }
                    if response.clicked() {
                        self.execute_result(Command::SignalTools { spec: action });
                        return true;
                    }
                }
            }
        }
        let tune = e.tune.as_ref().unwrap();
        message.push_str(&format!("\nFixed accordion · Space style / 1,2 miter fixed at 45° · ,/. +{} µm · 3/4 spacing {} µm · Shift+G gauge",tune.added_um,tune.flat_um));
        let origin = response.rect.left_top() + egui::vec2(10., 55.);
        let galley = p.layout(
            message,
            egui::FontId::proportional(14.),
            color,
            response.rect.width() - 24.,
        );
        p.rect_filled(
            egui::Rect::from_min_size(origin, galley.size()).expand(4.),
            3.,
            Color32::BLACK,
        );
        p.galley(origin, galley, color);
        self.speed = Some(e);
        true
    }
}
