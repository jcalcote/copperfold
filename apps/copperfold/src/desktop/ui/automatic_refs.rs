use super::*;
use eda_engine::{cross_references::*, numbering};
use schematic_nets::Key;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

pub(super) fn format(ui: &mut egui::Ui, f: &mut Format) {
    egui::ComboBox::from_label("Sheet Style")
        .selected_text(format!("{:?}", f.sheet))
        .show_ui(ui, |ui| {
            for v in [SheetStyle::None, SheetStyle::Name, SheetStyle::Number] {
                ui.selectable_value(&mut f.sheet, v, format!("{v:?}"));
            }
        });
    let location = |v| match v {
        Location::None => "None",
        Location::Zone => "Zone",
        Location::Coordinates => "Location X,Y",
    };
    egui::ComboBox::from_label("Location Style")
        .selected_text(location(f.location))
        .show_ui(ui, |ui| {
            for v in [Location::None, Location::Zone, Location::Coordinates] {
                ui.selectable_value(&mut f.location, v, location(v));
            }
        });
}
pub(super) fn options(ui: &mut egui::Ui, s: &mut Settings, default: Format) {
    let enabled = ui
        .checkbox(&mut s.automatic, "Automatic Cross References")
        .changed();
    ui.add_enabled_ui(s.automatic, |ui| {
        ui.group(|ui| {
            ui.strong("Cross References");
            let changed = ui
                .checkbox(
                    &mut s.inherit,
                    "Follow Cross References settings in Preferences",
                )
                .changed();
            if s.inherit && (changed || enabled) {
                s.format = default;
            }
            ui.add_enabled_ui(!s.inherit, |ui| format(ui, &mut s.format));
            if s.inherit
                && s.format != default
                && ui
                    .button("Use local preferences for this project")
                    .clicked()
            {
                s.format = default;
            }
            ui.small("The applied format is stored with this project for repeatable output.");
            ui.label("Display Cross References for");
            ui.horizontal_wrapped(|ui| {
                let label = |v| match v {
                    Ports::Both => "Sheet Entry & Ports",
                    Ports::Entries => "Sheet Entries",
                    Ports::Ports => "Ports",
                    Ports::None => "None",
                };
                egui::ComboBox::from_label("Ports")
                    .selected_text(label(s.ports))
                    .show_ui(ui, |ui| {
                        for v in [Ports::None, Ports::Entries, Ports::Ports, Ports::Both] {
                            ui.selectable_value(&mut s.ports, v, label(v));
                        }
                    });
                ui.checkbox(&mut s.connectors, "Off-sheet Connectors");
                ui.checkbox(&mut s.entries, "Sheet Entries");
            });
        })
    });
}
struct Cache {
    revision: ProjectRevision,
    index: Index,
    settings: Settings,
    logical: HashMap<(Id, Id), String>,
    physical: HashMap<(Id, Id), String>,
}
#[derive(Default)]
pub(super) struct References {
    cache: RefCell<Option<Rc<Cache>>>,
    pub(super) opening: Option<(Pos2, f64)>,
    choice: Option<(ProjectRevision, Vec<Jump>)>,
}
pub(super) struct Jump {
    pub label: String,
    key: Key,
    id: Option<Id>,
    at: Option<Point>,
    matches: Vec<Key>,
}
impl DesktopApp {
    pub(super) fn automatic_references_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Automatic Cross References Settings…").clicked() {
            self.diagnostics.page = 7;
            self.show_project_options = true;
            ui.close();
        }
    }
    fn reference_cache(&self) -> Option<Rc<Cache>> {
        let revision = self.revision?;
        let holder = &self.documents.hierarchy.references.cache;
        if let Some(cache) = holder.borrow().as_ref().filter(|v| v.revision == revision) {
            return Some(cache.clone());
        }
        let mut s = self.state.clone()?;
        if let Some(full) = &self.documents.full_schematic {
            s.schematic.clone_from(full);
        }
        let n = numbering::load(&s.manifest, &s.schematic).ok()?;
        let index = Index::build(&s, &n).ok()?;
        let labels = |physical| {
            let numbers = if physical {
                index
                    .pages
                    .iter()
                    .enumerate()
                    .map(|(i, r)| {
                        (
                            r.id,
                            n.compiled
                                .get(&r.id)
                                .or_else(|| n.numbers.get(&r.sheet))
                                .cloned()
                                .unwrap_or_else(|| (i + 1).to_string()),
                        )
                    })
                    .collect()
            } else {
                s.schematic
                    .sheets
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        (
                            p.id,
                            n.numbers
                                .get(&p.id)
                                .cloned()
                                .unwrap_or_else(|| (i + 1).to_string()),
                        )
                    })
                    .collect()
            };
            index
                .captions(&s, physical, &numbers)
                .into_iter()
                .map(|(k, v)| {
                    (
                        k,
                        v.into_iter().map(|(_, t)| t).collect::<Vec<_>>().join(", "),
                    )
                })
                .collect()
        };
        let cache = Rc::new(Cache {
            revision,
            logical: labels(false),
            physical: labels(true),
            index,
            settings: Settings::read(&s.manifest),
        });
        *holder.borrow_mut() = Some(cache.clone());
        Some(cache)
    }
    pub(super) fn reference_text(&self, sheet: Id, id: Id) -> Option<String> {
        if !self
            .state
            .as_ref()
            .is_some_and(|s| Settings::read(&s.manifest).automatic)
        {
            return None;
        }
        let c = self.reference_cache()?;
        if let Some(tab) = self.documents.hierarchy.compiled
            && let Some(row) = c
                .index
                .pages
                .iter()
                .find(|r| r.sheet == sheet && r.tab == Some(tab))
        {
            c.physical.get(&(row.id, id)).cloned()
        } else {
            c.logical.get(&(sheet, id)).cloned()
        }
    }
    pub(super) fn reference_properties(
        &mut self,
        ui: &mut egui::Ui,
        sheet: Id,
        t: &eda_model::schematic::SheetTerminal,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Cross Ref");
            let (rect, r) = ui.allocate_exact_size(Vec2::new(23., 19.), egui::Sense::click());
            let ink = ui.visuals().text_color();
            let center = rect.center();
            ui.painter().add(egui::Shape::ellipse_stroke(
                center,
                Vec2::new(8., 4.5),
                Stroke::new(1., ink),
            ));
            ui.painter().circle_filled(center, 2.5, ink);
            if t.hidden_reference {
                ui.painter().line_segment(
                    [rect.left_bottom(), rect.right_top()],
                    Stroke::new(1.5, ink),
                );
            }
            if r.on_hover_text(if t.hidden_reference {
                "Show Cross Ref"
            } else {
                "Hide Cross Ref"
            })
            .clicked()
            {
                self.execute(Command::Hierarchy {
                    edit: Box::new(eda_engine::hierarchy::Edit::ReferenceVisibility {
                        id: t.id,
                        visible: t.hidden_reference,
                    }),
                });
            }
            if let Some(v) = self.reference_text(sheet, t.id) {
                ui.label(v);
            } else {
                ui.weak(if t.hidden_reference { "Hidden" } else { "—" });
            }
        });
    }
    pub(super) fn terminal_jumps(&self, id: Id, automatic: bool) -> Vec<Jump> {
        let Some(cache) = self.reference_cache() else {
            return vec![];
        };
        let index = &cache.index;
        let mut jumps = vec![];
        let mut seen = std::collections::HashSet::new();
        for t in index.terminals.iter().filter(|t| {
            t.id == id
                && self
                    .documents
                    .hierarchy
                    .compiled
                    .is_none_or(|v| index.row(t.page).tab == Some(v))
        }) {
            let vertical = index.targets(t).any(|d| d.kind == Kind::Entry);
            for d in index.targets(t) {
                let allowed = if automatic {
                    cache.settings.allows(t.kind, d.kind)
                } else {
                    !vertical || d.kind == Kind::Entry
                };
                if !allowed || !seen.insert(d.drawing) {
                    continue;
                }
                let mut matches = vec![];
                for other in std::iter::once(d).chain(index.targets(d)) {
                    matches.push(Key::Drawing(other.drawing));
                    if let Some(w) = index.wires.get(&other.drawing) {
                        matches.extend(
                            w.iter()
                                .map(|id| Key::Drawing(index.drawing(other.page, *id))),
                        )
                    }
                }
                let mut label = format!(
                    "Jump to {} {} on {}",
                    d.kind.label(),
                    d.name,
                    index.row(d.page).path
                );
                if self.documents.hierarchy.compiled.is_none()
                    && index
                        .pages
                        .iter()
                        .filter(|r| r.sheet == index.row(t.page).sheet)
                        .count()
                        > 1
                {
                    label.push_str(&format!(" · from {}", index.row(t.page).path))
                }
                jumps.push(Jump {
                    label,
                    key: Key::Drawing(d.drawing),
                    id: Some(d.id),
                    at: Some(d.at),
                    matches,
                })
            }
        }
        jumps
    }
    pub(super) fn sheet_jumps(&self, sheet: Id, down: Option<Id>) -> Vec<Jump> {
        let Some(cache) = self.reference_cache() else {
            return vec![];
        };
        let Some(sch) = &self.documents.full_schematic else {
            return vec![];
        };
        let mut jumps = vec![];
        for parent in &cache.index.pages {
            let Some(p) = sch.sheets.iter().find(|p| p.id == parent.sheet) else {
                continue;
            };
            for sym in &p.symbols {
                let child = cache.index.row(child(parent.id, sym));
                let (from, to) = if let Some(id) = down {
                    if sym.id != id {
                        continue;
                    }
                    (parent, child)
                } else {
                    (child, parent)
                };
                if from.sheet != sheet
                    || self
                        .documents
                        .hierarchy
                        .compiled
                        .is_some_and(|t| Some(t) != from.tab)
                {
                    continue;
                }
                let instance = to.tab.filter(|_| sch.repeated(to.sheet));
                let label = if down.is_none() {
                    format!("{} · from {}", to.path, from.path)
                } else {
                    to.path.clone()
                };
                jumps.push(Jump {
                    label,
                    key: Key::Document(to.sheet, instance),
                    id: None,
                    at: None,
                    matches: vec![],
                });
            }
        }
        jumps
    }
    pub(super) fn reference_jump_menu(&mut self, ui: &mut egui::Ui, id: Id) {
        let mut jumps = self.terminal_jumps(id, true);
        if jumps.is_empty() {
            return;
        }
        let mut rows = |ui: &mut egui::Ui| {
            for j in jumps.drain(..) {
                if ui.button(&j.label).clicked() {
                    ui.close();
                    self.follow_jump(j);
                    return;
                }
            }
        };
        egui::ScrollArea::vertical()
            .max_height(280.)
            .show(ui, &mut rows);
    }
    fn follow_jump(&mut self, j: Jump) {
        self.navigate_project_object(j.key, false, j.matches.into_iter());
        if let Some(id) = j.id
            && let Some(at) = j.at
            && self.tab == self.tab_for_object(id)
        {
            self.selection.replace(Some(id));
            self.focused = Some((self.tab, at));
            self.jump_marker = self.focused;
        }
    }
    pub(super) fn choose_jump(&mut self, mut jumps: Vec<Jump>) {
        if jumps.len() == 1 {
            self.follow_jump(jumps.remove(0));
        } else if jumps.is_empty() {
            self.status = "No linked sheet or matching terminal".into();
        } else if let Some(rev) = self.revision {
            self.documents.hierarchy.references.opening = None;
            self.documents.hierarchy.references.choice = Some((rev, jumps));
        }
    }
    pub(super) fn reference_jump_dialog(&mut self, ctx: &egui::Context) {
        let Some((rev, mut choices)) = self.documents.hierarchy.references.choice.take() else {
            return;
        };
        if Some(rev) != self.revision {
            self.status = "Project changed. Choose a destination again.".into();
            return;
        }
        // The initial Ctrl+click already opened this dialog. A second release
        // can now hit the backdrop or a row under the original pointer.
        let repeated = self
            .documents
            .hierarchy
            .references
            .opening
            .is_some_and(|(pos, time)| {
                ctx.input(|i| {
                    i.pointer.primary_clicked()
                        && i.time - time < 0.5
                        && i.pointer
                            .interact_pos()
                            .is_some_and(|p| p.distance(pos) <= 6.)
                })
            });
        let mut target = None;
        let r = crate::desktop::surface::dialog(ctx, "jump destinations").show(ctx, |ui| {
            crate::desktop::surface::title(ui, "Jump To", crate::desktop::surface::Size::Form);
            egui::ScrollArea::vertical()
                .max_height(280.)
                .show(ui, |ui| {
                    for (i, c) in choices.iter().enumerate() {
                        if ui.button(&c.label).clicked() {
                            target = Some(i);
                        }
                    }
                });
            if ui.button("Cancel").clicked() {
                ui.close();
            }
        });
        if repeated {
            self.documents.hierarchy.references.choice = Some((rev, choices));
        } else if let Some(i) = target {
            self.follow_jump(choices.remove(i))
        } else if !r.should_close() {
            self.documents.hierarchy.references.choice = Some((rev, choices))
        }
    }
}

#[test]
fn ctrl_double_click_keeps_shared_port_choices_until_escape() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("controller.edaproj");
    let state = hierarchy::controller::build();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    let leaf = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.name == "IO")
        .unwrap();
    let port = leaf.ports.iter().find(|p| p.named("IO_OUT")).unwrap();
    app.select_tab(app.tab_for_object(port.id));
    let ctx = egui::Context::default();
    crate::desktop::surface::install(&ctx);
    let pos = egui::pos2(10., 10.);
    let pointer = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::CTRL,
    };
    let frame = |app: &mut DesktopApp, time, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 700.))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| app.reference_jump_dialog(ui.ctx()),
        );
        output.textures_delta.clear();
    };
    frame(
        &mut app,
        0.,
        vec![egui::Event::PointerMoved(pos), pointer(true)],
    );
    let jumps = app.terminal_jumps(port.id, false);
    assert_eq!(jumps.len(), 8);
    app.choose_jump(jumps);
    app.documents.hierarchy.references.opening = Some((pos, 0.02));
    frame(&mut app, 0.02, vec![pointer(false)]);
    frame(&mut app, 0.12, vec![pointer(true)]);
    frame(&mut app, 0.15, vec![pointer(false)]);
    assert!(app.documents.hierarchy.references.choice.is_some());
    frame(
        &mut app,
        0.2,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(app.documents.hierarchy.references.choice.is_none());
}
