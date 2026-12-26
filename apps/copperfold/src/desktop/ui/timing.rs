use super::signal_tools::{choice, dimension, layer, name};
use super::*;
use crate::desktop::surface;
use eda_engine::signals::{
    self, Action,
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
    fn speed_start(&mut self) {
        self.reset_editor_interaction();
        let Some(s) = &self.state else { return };
        self.speed = Some(Editor {
            revision: self.revision,
            plan: s.pcb.board.timing.clone(),
            selected: 0,
            profiles: false,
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
        self.speed_start();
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
            self.speed_start()
        }
    }
    pub(super) fn timing_dialog(&mut self, ctx: &egui::Context) {
        if self.speed.is_none() {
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
        let allow_highlight = e.plan == s.pcb.board.timing;
        let modal=surface::dialog(ctx,"high-speed").show(ctx,|ui|{
 ui.set_width((ctx.content_rect().width()-48.).clamp(360.,745.));
 ui.heading("xSignals");
 let spec=egui::ScrollArea::vertical().max_height((ctx.content_rect().height()*0.48).max(160.)).show(ui,|ui|e.controls(ui,s)).inner;
 ui.separator();

 let selected=e.selected;
 let valid=match e.test(s,&spec){
 Err(err)=>{ui.colored_label(Color32::YELLOW,err);false}
 Ok((next,rows))=>{


 let state=if allow_highlight{"Applied"}else{"Preview"};
 ui.small(format!("{state} · Centerline estimates in mm · missing package lengths count as zero · — indicates missing data"));
 egui::ScrollArea::vertical().id_salt("measures").max_height((ctx.content_rect().height()*0.52-170.).clamp(70.,190.)).show(ui,|ui|{
 for (index,r) in rows.iter().enumerate(){
 if index==selected {ui.colored_label(ui.visuals().selection.stroke.color,format!("Selected · {}",r.name));}
 ui.horizontal_wrapped(|ui|{if ui.add_enabled(allow_highlight,egui::Button::new("Highlight")).on_disabled_hover_text("Apply the path settings before highlighting").clicked(){highlight=Some(r.objects.clone())}ui.strong(readout(r));});
 ui.small(format!("Planar tracks {:.6}   Path {:.6}   Via {:.6}   Package {:.6}   Branches {}",r.routed_mm,r.path_mm,r.via_mm,r.package_mm,r.branches));
 ui.label(parallel_readout(next,r));
 for msg in &r.issues{ui.colored_label(Color32::YELLOW,msg);}
 }
 });true}
 };
 ui.separator();
 ui.horizontal(|ui|{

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
}
