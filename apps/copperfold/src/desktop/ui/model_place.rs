use super::*;
use anyhow::{Result, ensure};
use eda_engine::simulation::{discovery, virtual_parts as vp};
use eda_model::{Component, Symbol};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Placement {
    pub pending: Option<Pending>,
    selected: String,
    replacement: Option<(Id, Id, Vec<String>)>,
}
pub(super) struct Pending {
    pub symbol: Symbol,
    pub owner: offline::Owner,
    pub source: Option<(PathBuf, String)>,
}
impl Pending {
    pub fn command(
        &self,
        placement: Command,
        owner: offline::Owner,
        value: &str,
    ) -> Result<Command> {
        ensure!(
            self.owner == owner,
            "Project or sheet changed · select again"
        );
        if let Some((path, sha)) = &self.source {
            ensure!(
                &discovery::preview(path)?.sha256 == sha,
                "Source changed · refresh and review"
            );
        }
        let mut s = self.symbol.clone();
        if s.name == "OpAmp"
            && s.import
                .as_ref()
                .unwrap()
                .spice_models
                .first()
                .is_some_and(|a| a.definition == vp::AMPLIFIER)
        {
            let a = vp::amplifier(value)?;
            let original = &mut s.import.as_mut().unwrap().spice_models[0];
            if original.contents != a.contents {
                let hints = original.pin_hints.clone();
                *original = a;
                original.pin_hints = hints;
                s.id = Id::new_v4();
                let o = s.import.as_mut().unwrap();
                o.device_key = s.id.to_string();
                o.parameters
                    .insert("Simulation Value".into(), value.to_owned());
                for p in &mut s.pins {
                    p.id = Id::new_v4()
                }
                for g in &mut s.artwork {
                    g.id = Id::new_v4()
                }
            }
        }
        let mut cmd = placement;
        if let Command::AddComponent { symbol_id, .. } = &mut cmd {
            *symbol_id = s.id;
        }
        Ok(Command::PutSimulationSymbol {
            symbol: Box::new(s),
            placement: Some(Box::new(cmd)),
        })
    }
}
pub(super) fn details(ui: &mut egui::Ui, s: &Symbol) {
    ui.strong(format!("Details · {} · {} pins", s.name, s.pins.len()));
    ui.colored_label(Color32::ORANGE, vp::WARNING);
    if let Some(note) = s.import.as_ref().and_then(|o| o.source_notice.as_ref()) {
        ui.label(note);
    }
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 126.), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2., rgb(Palette::get(&painter).paper));
    let mut extent = Point::new(1_000_000, 1_000_000);
    for p in &s.pins {
        extent.x = extent.x.max(p.position.x.abs());
        extent.y = extent.y.max(p.position.y.abs())
    }
    let view = View {
        rect,
        pcb_origin: None,
        camera: Camera::fit(rect.shrink(5.), (Point::new(-extent.x, -extent.y), extent)),
    };
    draw_symbol(
        &painter,
        &view,
        s,
        Point::default(),
        (0, false),
        ("", "", None),
        None,
    );
    if s.name == "OpAmp" {
        ui.label(vp::LIMITS);
    }
    ui.label(
        s.pins
            .iter()
            .map(|p| format!("{} {}", p.number, p.name))
            .collect::<Vec<_>>()
            .join(" · "),
    );
    if let Some(a) = s.import.as_ref().and_then(|o| o.spice_models.first()) {
        ui.label(format!("Model · {} · {}", a.definition, a.source));
        egui::ScrollArea::both()
            .max_height(125.)
            .id_salt("model-preview")
            .show(ui, |ui| ui.monospace(&a.contents));
    }
}
pub(super) fn title(name: &str) -> &str {
    if name == "Op amp" {
        "Op amp · four-terminal reference"
    } else if name == "OpAmp" {
        "OpAmp with power terminals"
    } else {
        name
    }
}
pub(super) fn entries() -> impl Iterator<Item = &'static str> {
    vp::GENERICS.iter().copied().chain(
        eda_engine::simulation::generic::LIBRARY
            .iter()
            .map(|t| t.name)
            .filter(|n| !vp::GENERICS.contains(n)),
    )
}
pub(super) fn row(ui: &mut egui::Ui, name: &str, selected: bool) -> (egui::Response, bool) {
    let r = ui.add(egui::Button::selectable(selected, name).sense(egui::Sense::click_and_drag()));
    let mut place = r.double_clicked()
        || r.drag_started()
        || r.clicked() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if r.clicked() {
        r.request_focus()
    }
    r.context_menu(|ui| {
        if ui.button(format!("Place {name}")).clicked() {
            place = true;
            ui.close()
        }
    });
    (r, place)
}
impl DesktopApp {
    pub(super) fn generic_panel(&mut self, ui: &mut egui::Ui) {
        let q = self.component_search.trim().to_lowercase();
        let mut place = false;
        let mut drag = None;
        egui::ScrollArea::vertical()
            .id_salt("sgc")
            .max_height(224.)
            .show(ui, |ui| {
                for name in entries()
                    .chain(simulation::GENERICS)
                    .filter(|n| title(n).to_lowercase().contains(&q))
                {
                    let (r, start) = row(ui, title(name), self.model_place.selected == name);
                    if r.clicked() || start {
                        self.model_place.selected = name.into()
                    }
                    if start {
                        place = true;
                        drag = Some(r);
                    }
                }
            });
        let name = &self.model_place.selected;
        if name.is_empty() || !title(name).to_lowercase().contains(&q) {
            ui.weak("Select a simulation generic component");
            return;
        }
        if let Some(key) = simulation::GENERICS.into_iter().find(|n| *n == name) {
            ui.label("Simulation only · place + then − · Tab edits properties");
            if place || ui.button("Place").clicked() {
                self.simulation.request_source(key)
            }
            return;
        }
        match vp::generic(name) {
            Ok((symbol, value)) => {
                place |= ui.button("Place").clicked();
                details(ui, &symbol);
                if place {
                    self.begin_virtual(symbol, value, None, drag);
                }
            }
            Err(e) => {
                ui.colored_label(Color32::LIGHT_RED, format!("{e:#}"));
            }
        }
    }
    pub(super) fn begin_virtual(
        &mut self,
        symbol: Symbol,
        value: String,
        source: Option<(PathBuf, String)>,
        drag: Option<egui::Response>,
    ) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        if !self.tab.is_schematic() || !self.documents.tabs.contains(&self.tab) {
            self.status = "Activate a schematic before placement".into();
            return;
        }
        self.designator = designator_with_prefix(
            self.documents
                .full_schematic
                .as_ref()
                .unwrap_or(&state.schematic),
            symbol.import.as_ref().unwrap().prefix.clone(),
        );
        self.cancel_foreign();
        self.offline.pending = None;
        self.model_filter.placing = None;
        self.placement_catalog = None;
        self.placement_package = None;
        self.placement_footprint = None;
        self.selection.replace(None);
        self.placement_options = Default::default();
        self.preview_rotation = 0;
        self.preview_mirrored = false;
        self.placement_paused = false;
        self.symbol = Some(symbol.id);
        self.value = value;
        if let Some(r) = drag {
            r.dnd_set_drag_payload(ComponentDrop(
                self.session(),
                self.tab,
                symbol.id,
                self.revision,
            ));
        }
        self.model_place.pending = Some(Pending {
            symbol,
            owner: (self.revision, self.tab),
            source,
        });
        self.tool = Tool::Component;
        self.status = vp::WARNING.into();
    }
    pub(super) fn replacement(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        c: &Component,
        s: &Symbol,
    ) -> bool {
        ui.colored_label(Color32::ORANGE, vp::WARNING);
        if let Some(o) = &s.import {
            if let Some(note) = &o.source_notice {
                ui.label(note);
            }
            if let Some(a) = o.spice_models.first() {
                ui.label(format!("{} · {}", a.definition, a.source));
            }
        }
        let mut apply = None;
        ui.collapsing("Replace with physical component…",|ui|{
            ui.label("Keep the symbol and wire tips. Assign each terminal to a physical pad, then review Sim Model again.");
            let draft=&mut self.model_place.replacement;
            if draft.as_ref().is_none_or(|d|d.0!=c.id){*draft=Some((c.id,Id::nil(),vec![]))}
            let (_,id,pads)=draft.as_mut().unwrap();
            let fps=&state.footprints.footprints;
            egui::ComboBox::from_id_salt("physical").selected_text(fps.iter().find(|f|f.id==*id).map_or("Choose footprint",|f|&f.name)).show_ui(ui,|ui|{
                for f in fps{
                    if f.pads.iter().filter(|p|!p.footprint_only).map(|p|&p.number).collect::<std::collections::BTreeSet<_>>().len()==s.pins.len()&&ui.selectable_value(id,f.id,format!("{} · {:.8}",f.name,f.id.to_string())).changed(){
                        *pads=vec![String::new();s.pins.len()];
                    }
                }
            });
            if let Some(fp)=fps.iter().find(|f|f.id==*id){
                for (p,n) in s.pins.iter().zip(pads.iter_mut()){
                    egui::ComboBox::from_id_salt(p.id).selected_text(format!("{} {} → Pad {n}",p.number,p.name)).show_ui(ui,|ui|{
                        for pad in fp.pads.iter().filter(|p|!p.footprint_only){ui.selectable_value(n,pad.number.clone(),&pad.number);}
                    });
                }
                let valid=pads.len()==s.pins.len()&&!pads.iter().any(String::is_empty)&&pads.iter().collect::<std::collections::BTreeSet<_>>().len()==pads.len();
                if ui.add_enabled(valid,egui::Button::new("Confirm mapping and replace")).clicked(){apply=Some(Command::ReplaceVirtual{component_id:c.id,footprint_id:*id,pads:pads.clone()})}
            }
        });
        if let Some(cmd) = apply {
            self.model_place.replacement = None;
            self.component_draft = None;
            self.execute(cmd);
            return true;
        }
        false
    }
}
impl DesktopApp {
    // Acquired project models are usable offline, independently of search provider.
    pub(super) fn acquired_models(&mut self, ui: &mut egui::Ui) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let mut action = None;
        let generate = self.preferences.generate_symbol;
        ui.collapsing("Acquired simulation models",|ui|{
            ui.label(if generate{"Generate virtual rectangle · supplier footprint omitted"}else{"Physical · keep supplied symbol and footprint"});
            let mut count=0;
            for s in &state.symbols.symbols{
                let Some(o)=s.import.as_ref().filter(|o|!s.simulation_only()&&!o.spice_models.is_empty()&&!o.footprint_id.is_nil()&&eda_engine::generic::family_of(s).is_none())else{continue};
                let Some(fp)=state.footprints.footprints.iter().find(|f|f.id==o.footprint_id)else{continue};
                count+=1;
                let d=discovery::Device::symbol(s);
                let origin=format!("{} · {} {} {} · {} · {}",s.name,d.maker,d.mpn,d.package,o.provider,o.device_key);
                ui.push_id(s.id,|ui|{
                    ui.label(&origin);
                    for a in &o.spice_models{
                        let Ok(def)=eda_engine::simulation::spice::definition(a)else{ui.label("Invalid model · inspect source");continue};
                        ui.collapsing(format!("{} · {} · {:.10}",a.definition,a.source,a.sha256),|ui|{
                            ui.label(format!("{} · {}",def.terminals.join(" "),fp.name));
                            if !a.pin_hints.is_empty(){ui.label(format!("Vendor mapping {:?}",a.pin_hints));}
                            let candidate=if generate{
                                match vp::generate(a.clone(),Some(&format!("{origin} · {} · vendor mapping {:?}",fp.name,a.pin_hints))){
                                    Ok(v)=>{details(ui,&v);v}
                                    Err(e)=>{ui.label(format!("{e:#}"));return}
                                }
                            }else{
                                crate::desktop::library::preview_models(ui,s,fp,&mut self.preview_pin);
                                ui.weak("Keep pad numbers. Check the model and individual pin mapping in Sim Model.");
                                s.clone()
                            };
                            if ui.add_enabled(self.tab.is_schematic(),egui::Button::new(if generate{"Place virtual"}else{"Place supplied part"})).clicked(){action=Some(candidate)}
                        });
                    }
                });
            }
            if count==0{ui.weak("Availability unknown · import a supplier component with an embedded simulation model first.");}
        });
        let Some(s) = action else { return };
        if generate {
            self.begin_virtual(s.clone(), s.name, None, None);
        } else {
            self.designator = next_designator(
                state,
                self.documents
                    .full_schematic
                    .as_ref()
                    .unwrap_or(&state.schematic),
                s.id,
            );
            self.cancel_foreign();
            self.model_place.pending = None;
            self.offline.pending = None;
            self.placement_footprint = Some(s.import.as_ref().unwrap().footprint_id);
            self.placement_package = None;
            self.placement_catalog = None;
            self.placement_options = Default::default();
            self.placement_options.exclude_from_sim = s.simulation_excluded_by_default();
            self.model_filter.placing = None;
            self.selection.replace(None);
            self.value = eda_engine::library::datasheets::placement_value(&s).into();
            self.preview_rotation = 0;
            self.preview_mirrored = false;
            self.placement_paused = false;
            self.symbol = Some(s.id);
            self.tool = Tool::Component;
            self.status = "Place supplied physical component · review Sim Model".into();
        }
    }
}

#[test]
fn s5_retry_placement_clears_source_warning() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("parts.mdl");
    let path = dir.path().join("retry.edaproj");
    let mut preview = eda_engine::fixture::power_io();
    let before = preview.schematic.components.len();
    eda_format::project_io::save_all(&path, &preview)?;
    let host = Host::start(&path, SessionMode::Visible)?;
    let mut app = DesktopApp::new(Client::attach(&path)?, Some(host));
    app.select_tab(Tab::Schematic);
    let source = ".model DA D(IS=1p)";
    std::fs::write(&file, source)?;
    let asset = discovery::read_file(&file)?.remove(0);
    let checksum = asset.sha256.clone();
    let s = vp::generate(asset, None)?;
    preview.symbols.symbols.push(s.clone());
    app.begin_virtual(s, "DA".into(), Some((file.clone(), checksum)), None);
    std::fs::write(&file, ".model DA D(IS=2p)")?;
    let pos = Point::new(100_000_000, 100_000_000);
    app.place_component_at(&preview, pos);
    assert!(
        app.open_notice
            .as_deref()
            .is_some_and(|s| s.contains("Source changed"))
    );
    assert_eq!(
        app.state.as_ref().unwrap().schematic.components.len(),
        before
    );
    std::fs::write(&file, source)?;
    app.place_component_at(&preview, pos);
    assert!(
        app.open_notice.is_none(),
        "{} {:?}",
        app.status,
        app.open_notice
    );
    assert_eq!(
        app.state.as_ref().unwrap().schematic.components.len(),
        before + 1
    );
    Ok(())
}
