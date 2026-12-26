use super::*;
use crate::desktop::surface;
use eda_engine::RouteAction::{self, *};

pub(super) struct Edit {
    revision: Option<eda_model::ProjectRevision>,
    ids: Vec<Id>,
    segment: Option<usize>,
    radius: f64,
    action: RouteAction,
    all: bool,
    settings: eda_model::pcb::DropSettings,
    report: Vec<String>,
}
impl DesktopApp {
    pub(super) fn gloss_selection(&mut self) {
        self.change_routes(self.revision_scope(), Gloss, None, None)
    }
    fn revision_scope(&self) -> Vec<Id> {
        let mut ids = self.selection.ids.clone();
        if let Some(id) = self.primitive.route_object()
            && !ids.contains(&id)
        {
            ids.push(id)
        }
        ids
    }
    fn selected_routes(&self) -> Vec<Id> {
        self.state
            .as_ref()
            .map(|s| {
                s.pcb
                    .tracks
                    .iter()
                    .filter(|t| self.selection.ids.contains(&t.id))
                    .map(|t| t.id)
                    .collect()
            })
            .unwrap_or_default()
    }
    fn change_routes(
        &mut self,
        ids: Vec<Id>,
        action: RouteAction,
        segment: Option<usize>,
        radius_um: Option<u32>,
    ) {
        if ids.is_empty() {
            self.status = "Select a routed track first".into();
            return;
        }
        let before = self.revision;
        let cmd = if action == Gloss {
            Command::ReviseRouting {
                ids,
                vias: false,
                effort: Some(2),
            }
        } else if action == Retrace && segment.is_none() {
            Command::ReviseRouting {
                ids,
                vias: false,
                effort: None,
            }
        } else {
            Command::EditRoutes {
                track_ids: ids,
                action,
                segment_index: segment,
                radius_um,
            }
        };
        if self.execute_result(cmd) {
            self.status = if before == self.revision {
                "No eligible changes on the selected routing"
            } else {
                match action {
                    Gloss => "Selected tracks glossed",
                    Retrace => "Retraced selection within applicable width and clearance limits",
                    UnrouteSegment => "Segment removed · Ctrl+Z restores the connection",
                    Round => "Tangent arcs placed · select an arc to edit",
                    Teardrops => "Generated terminal teardrops",
                    RemoveTeardrops => "Terminal teardrops removed",
                }
            }
            .into();
        }
    }
    pub(super) fn route_actions(&mut self, ui: &mut egui::Ui, hit: Option<(Id, usize)>) {
        let ids = hit.map_or_else(|| self.selected_routes(), |(id, _)| vec![id]);
        if hit.is_some() {
            self.tune_buttons(ui, hit);
        }
        self.pair_action(ui, &ids);
        let segment = hit.map(|(_, j)| j);
        if hit.is_none()
            && let Some(s) = &self.state
        {
            let vias: Vec<_> = s
                .pcb
                .vias
                .iter()
                .filter(|v| self.selection.contains(v.id))
                .map(|v| v.id)
                .collect();
            if ui
                .add_enabled(!vias.is_empty(), egui::Button::new("Retrace Selected Vias"))
                .clicked()
            {
                self.execute(Command::ReviseRouting {
                    ids: vias,
                    vias: true,
                    effort: None,
                });
                ui.close();
                return;
            }
        }
        for (label, action) in [
            (
                if hit.is_some() {
                    "Gloss Track"
                } else {
                    "Gloss Selected"
                },
                Gloss,
            ),
            (
                if hit.is_some() {
                    "Retrace Segment"
                } else {
                    "Retrace Selected"
                },
                Retrace,
            ),
            (
                if hit.is_some() {
                    "Round Following Corner…"
                } else {
                    "Round Selected Corners…"
                },
                Round,
            ),
            ("Un-Route Segment", UnrouteSegment),
        ] {
            if action == UnrouteSegment && hit.is_none() {
                continue;
            }
            let ids = if hit.is_none() && matches!(action, Retrace | Gloss) {
                self.revision_scope()
            } else {
                ids.clone()
            };
            let enabled = !ids.is_empty()
                && (action != Round
                    || self.state.as_ref().is_some_and(|s| {
                        s.pcb.tracks.iter().any(|t| {
                            ids.contains(&t.id) && t.vertices.len() > segment.unwrap_or(0) + 2
                        })
                    }));
            if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                if action == Round {
                    self.route_edit = Some(Edit {
                        revision: self.revision,
                        ids,
                        segment,
                        radius: 0.5,
                        all: false,
                        settings: Default::default(),
                        report: vec![],
                        action,
                    });
                } else {
                    self.change_routes(ids, action, segment.filter(|_| action != Gloss), None);
                }
                ui.close();
                return;
            }
        }
    }
    pub(super) fn teardrop_menu(&mut self, ui: &mut egui::Ui) {
        let ids = self.revision_scope();
        if ui.button("Teardrops…").clicked() {
            self.route_edit = Some(Edit {
                revision: self.revision,
                ids,
                segment: None,
                radius: 0.5,
                action: Teardrops,
                all: false,
                settings: self
                    .state
                    .as_ref()
                    .map(|s| s.pcb.board.drops.settings)
                    .unwrap_or_default(),
                report: vec![],
            });
            ui.close();
        }
    }
    pub(super) fn route_edit_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut edit) = self.route_edit.take() else {
            return;
        };
        if edit.revision != self.revision {
            self.status = "Board changed · select routing again".into();
            return;
        }
        let mut accept = false;
        let mut cancel = false;
        let modal=surface::dialog(ctx,"edit tracks").show(ctx,|ui|{
            ui.set_width(350.);
            if !edit.report.is_empty(){
                ui.heading("Teardrop report");
                egui::ScrollArea::vertical().max_height(340.).show(ui,|ui|{for row in &edit.report{ui.label(row);}});
                cancel=ui.button("Close").clicked();
                return;
            }
            if edit.action==Round{
                ui.heading("Round Corners");
                ui.horizontal(|ui|{ui.label("Radius");ui.add(egui::DragValue::new(&mut edit.radius).range(0.001..=1000.).speed(0.01).suffix(" mm"));});
                ui.label("Trim straight runs and insert tangent copper arcs. If a corner cannot fit, the selection stays unchanged.");
            }else{
                ui.heading("Teardrops");
                ui.horizontal(|ui|{
                    ui.selectable_value(&mut edit.action,Teardrops,"Add");
                    ui.selectable_value(&mut edit.action,RemoveTeardrops,"Remove");
                });
                ui.horizontal(|ui|{
                    ui.selectable_value(&mut edit.all,false,format!("Selected ({})",edit.ids.len()));
                    ui.selectable_value(&mut edit.all,true,"All");
                });
                let o=&mut edit.settings;
                ui.horizontal(|ui|{
                    ui.checkbox(&mut o.vias,"Vias");
                    ui.checkbox(&mut o.through,"Through pads");
                    ui.checkbox(&mut o.smd,"SMD pads");
                });
                if edit.action==Teardrops{
                    ui.label("Length beyond edge / full base width");
                    for (label,values) in [("Via / TH % diameter",&mut o.round_percent),("SMD % track width",&mut o.smd_percent)]{
                       ui.horizontal(|ui|{ui.label(label);for v in values{ui.add(egui::DragValue::new(v).range(1..=1000).suffix("%"));}});
                    }
                    ui.checkbox(&mut o.adjust,"Adjust to fit");
                }
                ui.weak("Host changes retire attached teardrops. Manual regions stay independent.");
                if let Some(s)=&self.state{
                    let drops=&s.pcb.board.drops;
                    let count=drops.owners.values().filter(|o|o.imported.is_some()).count();
                    if count>0{
                        ui.label(format!("{count} attached KiCad contours · Remove before resizing. Add uses straight tapers and native size limits."));
                    }
                    if !drops.unresolved.is_empty(){
                        ui.colored_label(Color32::LIGHT_RED,format!("{} detached teardrops block output. Inspect regions in Properties.",drops.unresolved.len()));
                    }
                    if count>0 || !drops.via_settings.is_empty() || s.footprints.footprints.iter().flat_map(|f| &f.pads).any(|p|!p.zone_rules.teardrops.is_empty()){
                        ui.collapsing("Source settings · review only",|ui|{
                            egui::ScrollArea::vertical().max_height(145.).show(ui,|ui|{
                                let mut show=|name:String,v:&std::collections::BTreeMap<String,String>|{
                                    ui.strong(name);
                                    for (k,val) in v{ui.label(format!("{k}  {val}"));}
                                };
                                for f in &s.footprints.footprints{
                                    for p in &f.pads{
                                        if !p.zone_rules.teardrops.is_empty(){show(format!("{} · Pad {}",f.name,p.number),&p.zone_rules.teardrops);}
                                    }
                                }
                                for (id,v) in &drops.via_settings{show(format!("Via {id}"),v);}
                            });
                        });
                    }
                }
            }
            ui.horizontal(|ui|{
                accept=ui.add_enabled(edit.all||!edit.ids.is_empty(),egui::Button::new("Apply")).clicked();
                cancel=ui.button("Cancel").clicked();
            });
        });
        if accept && edit.action != Round {
            let ids = (!edit.all).then(|| edit.ids.clone());
            let settings = edit.settings;
            let remove = edit.action == RemoveTeardrops;
            if self.execute_with_report(
                Command::Teardrops {
                    ids,
                    settings,
                    remove,
                },
                Some(&mut edit.report),
            ) {
                edit.revision = self.revision;
                if edit.report.is_empty() {
                    edit.report.push("No teardrop report returned".into());
                }
                self.route_edit = Some(edit);
            }
        } else if accept {
            self.change_routes(
                edit.ids,
                edit.action,
                edit.segment,
                (edit.action == Round).then(|| (edit.radius * 1000.).round() as u32),
            );
        } else if !(cancel || modal.should_close()) {
            self.route_edit = Some(edit)
        }
    }
}

#[derive(Default)]
pub(super) struct Front {
    pub revision: Option<eda_model::ProjectRevision>,
    pub edges: Vec<eda_engine::unwind::Pick>,
}
impl DesktopApp {
    pub(super) fn paint_unwind(&self, p: &egui::Painter, s: &ProjectState, v: &View) {
        if self.revision != self.unwind.revision || self.dragging || self.tool != Tool::Select {
            return;
        }
        for hit in &self.unwind.edges {
            if !self.selection.ids.contains(&hit.object_id) {
                continue;
            }
            if let Some(t) = s
                .pcb
                .tracks
                .iter()
                .find(|t| t.id == hit.object_id && self.layer_shown(t.layer))
                && let Some(edge) = t.vertices.windows(2).nth(hit.segment_index)
            {
                p.line_segment(
                    [v.screen(edge[0]), v.screen(edge[1])],
                    Stroke::new(2., Color32::WHITE),
                );
            }
            if let Some(o) = s.pcb.board.primitives.iter().find(|o| {
                o.arc() && o.id == hit.object_id && o.layers() & self.pcb_options().visible() != 0
            }) {
                p.add(egui::Shape::line(
                    o.path().into_iter().map(|q| v.screen(q)).collect(),
                    Stroke::new(3., Color32::YELLOW),
                ));
            }
        }
    }
    pub(super) fn unwind_keys(&mut self, ui: &mut egui::Ui) -> bool {
        use eda_engine::unwind::{Pick, Removed};
        if self.tab != Tab::Pcb
            || self.tool != Tool::Select
            || self.dragging
            || ui.ctx().egui_wants_keyboard_input()
            || (self.selection.ids.is_empty() && self.primitive.route_object().is_none())
            || self.drc_dialog
            || self.net_status_open
        {
            return false;
        }
        let both = ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Delete));
        if !both && !ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::Backspace)) {
            return false;
        }
        let Some(s) = &self.state else { return true };
        let mut picks = Vec::new();
        if self.selection.ids.is_empty()
            && let Some(id) = self.primitive.route_object()
        {
            picks.push(Pick {
                object_id: id,
                segment_index: 0,
            });
        }
        for &id in &self.selection.ids {
            if let Some(t) = s.pcb.tracks.iter().find(|t| t.id == id) {
                let first = picks.len();
                if self.unwind.revision == self.revision {
                    picks.extend(
                        self.unwind
                            .edges
                            .iter()
                            .filter(|p| p.object_id == id)
                            .copied(),
                    );
                }
                if picks.len() > first {
                    continue;
                }
                if t.vertices.len() != 2 {
                    self.status = "Click the segment to unwind first".into();
                    return true;
                }
            }
            picks.push(Pick {
                object_id: id,
                segment_index: 0,
            });
        }
        let removed = Removed::capture(s, &picks);
        if self.execute_result(Command::UnwindRoutes {
            picks,
            both_directions: both,
        }) && let Some(s) = &self.state
        {
            self.primitive = Default::default();
            self.unwind = Front {
                revision: self.revision,
                edges: removed.next(s),
            };
            self.selection.replace(None);
            for p in &self.unwind.edges {
                if !self.selection.ids.contains(&p.object_id) {
                    self.selection.ids.push(p.object_id)
                }
            }
            self.status = format!(
                "Unwound routing · {} adjacent edges selected · Ctrl+Z restores",
                self.unwind.edges.len()
            );
        }
        true
    }
}
