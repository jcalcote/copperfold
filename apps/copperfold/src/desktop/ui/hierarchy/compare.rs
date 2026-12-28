use super::*;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Comparison {
    pub(super) instance: Option<Id>,
    pub(super) focused: bool,
    pub(super) revision: Option<ProjectRevision>,
    pub(super) selected: [Vec<Id>; 2],
    pub(super) anchor: [Option<Id>; 2],
    pub(super) draft: Option<(Id, String, PortDirection)>,
    pub(super) loose: HashSet<(Id, Id)>,
    pub(super) filter: bool,
    pub(super) exact: bool,
}

impl Comparison {
    fn linked(&self, entry: &SheetTerminal, port: &SheetTerminal) -> bool {
        port.matches_name(&entry.name, self.exact)
            && port.io == entry.io
            && !self.loose.contains(&(entry.id, port.id))
    }

    pub(super) fn targets<'a>(
        &mut self,
        full: &'a eda_model::Schematic,
    ) -> Vec<(
        &'a eda_model::schematic::Sheet,
        &'a SheetSymbol,
        &'a eda_model::schematic::Sheet,
    )> {
        let mut pairs = Vec::new();
        for parent in &full.sheets {
            for symbol in &parent.symbols {
                if self.focused && self.instance != Some(symbol.id) {
                    continue;
                }
                let Some(child) = full.sheets.iter().find(|c| c.id == symbol.child) else {
                    continue;
                };
                if self.filter
                    && symbol.entries.len() == child.ports.len()
                    && symbol
                        .entries
                        .iter()
                        .all(|e| child.ports.iter().any(|p| self.linked(e, p)))
                {
                    continue;
                }
                pairs.push((parent, symbol, child));
            }
        }
        if !self.focused
            && !pairs
                .iter()
                .any(|(_, sym, _)| Some(sym.id) == self.instance)
        {
            self.instance = pairs.first().map(|(_, sym, _)| sym.id);
            self.clear();
        }
        pairs
    }

    fn clear(&mut self) {
        self.selected = Default::default();
        self.anchor = Default::default();
        self.draft = None;
    }
    fn relink(&mut self, pairs: Vec<(Id, Id)>) {
        for pair in pairs {
            self.loose.remove(&pair);
        }
        self.clear();
    }
    fn unlink(&mut self, entry: Id, port: Id) {
        self.clear();
        self.loose.insert((entry, port));
        self.selected = [vec![entry], vec![port]];
    }
    /// Queue only missing names after applying selected pairs, in placement order (pop).
    fn surplus(
        &self,
        source: usize,
        visible: &[&SheetTerminal],
        targets: &[SheetTerminal],
        paired: usize,
    ) -> Vec<SheetTerminal> {
        let mut remaining: Vec<_> = visible
            .iter()
            .copied()
            .filter(|t| self.selected[source].contains(&t.id))
            .skip(paired)
            .filter(|t| {
                !targets.iter().any(|p| {
                    p.matches_name(&t.name, self.exact)
                        && !self.selected[1 - source].contains(&p.id)
                })
            })
            .cloned()
            .collect();
        remaining.reverse();
        remaining
    }
    fn list(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        list: &[&SheetTerminal],
        peer: &[SheetTerminal],
    ) {
        for (i, t) in list.iter().enumerate() {
            let matched = peer.iter().any(|other| {
                if index == 0 {
                    self.linked(t, other)
                } else {
                    self.linked(other, t)
                }
            });
            let selected = &mut self.selected[index];
            let row = ui.add(
                egui::Button::selectable(
                    selected.contains(&t.id),
                    format!(
                        "{} · {:?}{}",
                        t.caption(),
                        t.io,
                        if matched { "" } else { " · unmatched" }
                    ),
                )
                .sense(egui::Sense::click_and_drag()),
            );
            let drag = row.contains_pointer()
                && ui.input(|i| i.pointer.primary_down() && i.pointer.is_decidedly_dragging())
                && self.anchor[index].is_some()
                && !selected.contains(&t.id);
            if row.clicked() || row.drag_started() || drag {
                let mods = ui.input(|i| i.modifiers);
                if (mods.shift || drag)
                    && let Some(start) = list.iter().position(|p| Some(p.id) == self.anchor[index])
                {
                    *selected = list[start.min(i)..=start.max(i)]
                        .iter()
                        .map(|p| p.id)
                        .collect();
                } else {
                    self.anchor[index] = Some(t.id);
                    if !mods.command {
                        selected.clear();
                    }
                    if selected.contains(&t.id) {
                        selected.retain(|id| *id != t.id)
                    } else {
                        selected.push(t.id);
                    }
                }
                if selected.contains(&t.id) {
                    self.draft = Some((t.id, t.name.clone(), t.io));
                } else {
                    self.anchor[index] = None;
                    self.draft = None;
                }
            }
        }
    }
}
impl DesktopApp {
    pub(super) fn compare_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut review) = self.documents.hierarchy.comparison.take() else {
            return;
        };
        let Some(full) = self.documents.full_schematic.as_ref() else {
            return;
        };
        let stale = review.revision.is_some() && review.revision != self.revision;
        if stale {
            review.clear();
            review.loose.clear();
            self.status = "Project changed · select rows again".into();
        }
        review.revision = self.revision;
        review.exact = self
            .state
            .as_ref()
            .is_some_and(|s| s.manifest.exact_names());
        if review.focused && review.targets(full).is_empty() {
            self.status = "Selected sheet symbol is no longer available".into();
            return;
        }
        let mut command = None;
        let mut relink = Vec::new();
        let mut create = None;
        let mut locate = None;
        let mut open = true;
        // ui.close() here collapses the window body and leaves the title bar.
        let mut close_requested = false;
        surface::tool("Synchronize Sheet Entries and Ports")
            .open(&mut open)
            .default_size([620., 320.])
            .vscroll(true)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Close").clicked() {
                        close_requested = true;
                    }
                    ui.label("Changes apply immediately · use Undo to reverse a command");
                });
                if !review.focused
                    && ui
                        .checkbox(&mut review.filter, "Only show unmatched sheet symbols")
                        .changed()
                {
                    review.clear();
                }
                let pairs = review.targets(full);
                let Some(&(parent, sym, child)) =
                    pairs.iter().find(|(_, s, _)| Some(s.id) == review.instance)
                else {
                    if review.filter && full.sheets.iter().any(|s| !s.symbols.is_empty()) {
                        ui.label(
                            "All project entries and ports match. Clear the filter to see links.",
                        );
                    } else {
                        ui.label("No linked sheets to synchronize");
                    }
                    return;
                };
                ui.horizontal_wrapped(|ui| {
                    for &(_, s, c) in &pairs {
                        if ui
                            .selectable_label(sym.id == s.id, s.channel.as_ref().unwrap_or(&c.name))
                            .clicked()
                        {
                            review.instance = Some(s.id);
                            review.clear();
                        }
                    }
                });
                if review.instance != Some(sym.id) {
                    return;
                }
                ui.strong(format!(
                    "Parent {} · Symbol {} · Child {}",
                    parent.name,
                    sym.channel.as_ref().unwrap_or(&child.name),
                    child.name
                ));
                let links: Vec<_> = sym
                    .entries
                    .iter()
                    .filter_map(|e| {
                        child
                            .ports
                            .iter()
                            .find(|p| review.linked(e, p))
                            .map(|p| (e, p))
                    })
                    .collect();
                let entries: Vec<_> = sym
                    .entries
                    .iter()
                    .filter(|t| !review.filter || !links.iter().any(|(e, _)| e.id == t.id))
                    .collect();
                let ports: Vec<_> = child
                    .ports
                    .iter()
                    .filter(|t| !review.filter || !links.iter().any(|(_, p)| p.id == t.id))
                    .collect();
                ui.columns(2, |cols| {
                    for (i, terms, peer, title, page, owner, other) in [
                        (
                            0,
                            &entries,
                            &child.ports,
                            "Sheet Entries",
                            parent,
                            child.id,
                            child,
                        ),
                        (1, &ports, &sym.entries, "Ports", child, sym.id, parent),
                    ] {
                        let ui = &mut cols[i];
                        ui.strong(format!("{title} · {}", page.name));
                        egui::ScrollArea::vertical()
                            .id_salt(i)
                            .max_height(200.)
                            .show(ui, |ui| review.list(ui, i, terms, peer));
                        let selected: Vec<_> = terms
                            .iter()
                            .filter(|p| review.selected[i].contains(&p.id))
                            .collect();
                        let missing: Vec<_> = selected
                            .iter()
                            .filter(|t| !peer.iter().any(|o| o.matches_name(&t.name, review.exact)))
                            .map(|t| (**t).clone())
                            .rev()
                            .collect();
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(
                                    !missing.is_empty(),
                                    egui::Button::new(if i == 0 {
                                        "Add Port"
                                    } else {
                                        "Add Sheet Entry"
                                    }),
                                )
                                .clicked()
                            {
                                create = Some((
                                    i == 1,
                                    owner,
                                    other.file.map_or(Tab::Schematic, |f| Tab::Child(f.0)),
                                    missing,
                                ));
                            }
                            if ui
                                .add_enabled(!selected.is_empty(), egui::Button::new("Delete"))
                                .clicked()
                            {
                                command = Some(Command::DeleteSchematicSelection {
                                    object_ids: selected.iter().map(|t| t.id).collect(),
                                });
                            }
                        });
                    }
                });
                let selected: Vec<_> = entries
                    .iter()
                    .filter(|e| review.selected[0].contains(&e.id))
                    .zip(ports.iter().filter(|p| review.selected[1].contains(&p.id)))
                    .map(|(e, p)| (e.id, p.id))
                    .collect();
                if !selected.is_empty() {
                    ui.label(format!(
                        "Adjacent pairs · {} · place missing counterparts for extra source rows",
                        selected.len()
                    ));
                    ui.horizontal_wrapped(|ui| {
                        for (label, reverse) in [
                            ("Apply Entry to Port", false),
                            ("Apply Port to Entry", true),
                        ] {
                            if ui.button(label).clicked() {
                                let (source, visible, targets, owner, destination) = if reverse {
                                    (1, &ports, &sym.entries, sym.id, parent)
                                } else {
                                    (0, &entries, &child.ports, child.id, child)
                                };
                                let remaining =
                                    review.surplus(source, visible, targets, selected.len());
                                if !remaining.is_empty() {
                                    create = Some((
                                        reverse,
                                        owner,
                                        destination
                                            .file
                                            .map_or(Tab::Schematic, |f| Tab::Child(f.0)),
                                        remaining,
                                    ));
                                }
                                relink = selected.clone();
                                command = Some(action(Edit::Pair {
                                    pairs: selected
                                        .iter()
                                        .map(|&(e, p)| if reverse { (p, e) } else { (e, p) })
                                        .collect(),
                                }));
                            }
                        }
                        if !review.focused
                            && let [(entry, port)] = selected.as_slice()
                            && review.selected.iter().all(|side| side.len() == 1)
                        {
                            match eda_engine::hierarchy::matching_entries(
                                full,
                                *port,
                                *entry,
                                review.exact,
                            ) {
                                Ok(ids) if ids.len() > 1 => {
                                    if ui
                                        .button(format!("Apply Port to All {} Entries", ids.len()))
                                        .clicked()
                                    {
                                        relink.extend(ids.into_iter().map(|id| (id, *port)));
                                        command = Some(Command::SynchronizeChannelEntries {
                                            source: *port,
                                            target: *entry,
                                        });
                                    }
                                }
                                Err(error) => {
                                    ui.label(error.to_string());
                                }
                                _ => {}
                            }
                        }
                    });
                }
                if !review.filter {
                    ui.strong("Links");
                    egui::ScrollArea::vertical()
                        .id_salt("links")
                        .max_height(130.)
                        .show(ui, |ui| {
                            for (e, p) in links {
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .button("Unlink")
                                        .on_hover_text("Comparison only · no electrical changes")
                                        .clicked()
                                    {
                                        review.unlink(e.id, p.id);
                                    }
                                    ui.label(format!(
                                        "{} <-> {} · {:?}",
                                        e.caption(),
                                        p.caption(),
                                        e.io
                                    ));
                                });
                            }
                        });
                }
                if let Some((id, name, io)) = &mut review.draft
                    && review.selected.iter().any(|rows| rows.contains(id))
                {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Name");
                        buses::terminal_name(ui, Some(full), name);
                        placement::direction(ui, io);
                        if ui.button("Apply Properties").clicked() {
                            command = Some(Command::EditSheetTerminal {
                                facing: None,
                                terminal: *id,
                                name: name.clone(),
                                io: *io,
                            });
                        }
                        if ui.button("Show on Sheet").clicked() {
                            locate = sym
                                .entries
                                .iter()
                                .chain(&child.ports)
                                .find(|t| t.id == *id)
                                .map(|t| (self.tab_for_object(t.id), t.id, t.position));
                        }
                    });
                }
                ui.weak(&self.status);
            });
        if close_requested || !open {
            return;
        }
        if let Some(cmd) = command {
            if self.execute_result(cmd) {
                review.relink(relink);
                review.revision = self.revision;
                review.exact = self
                    .state
                    .as_ref()
                    .is_some_and(|s| s.manifest.exact_names());
            } else {
                create = None;
            }
        }
        if let Some((entry, owner, tab, mut remaining)) = create {
            review.clear();
            let term = remaining.pop().unwrap();
            self.reset_editor_interaction();
            self.select_tab(tab);
            self.tool = Tool::Select;
            self.documents.hierarchy.sync_placement = Some(SyncPlacement {
                owner,
                io: term.io,
                review,
                remaining,
                revision: self.revision,
            });
            self.documents.hierarchy.facing = PortFacing::Auto;
            self.documents.hierarchy.terminal = Some((entry, term.name));
            self.status =
                "Click or Enter places each counterpart · Esc returns to comparison".into();
        } else {
            if let Some((tab, id, at)) = locate {
                self.select_tab(tab);
                self.focused = Some((tab, at));
                self.jump_marker = self.focused;
                self.selection.replace(Some(id));
            }
            self.documents.hierarchy.comparison = Some(review);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_close_dismisses_window_and_reopens_with_body() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("controller.edaproj");
        eda_format::project_io::save_all(&path, &super::super::controller::build()).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let ctx = egui::Context::default();
        surface::install(&ctx);
        let render = |app: &mut DesktopApp, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 620.))),
                    events,
                    ..Default::default()
                },
                |ui| app.compare_dialog(ui.ctx()),
            );
            output.textures_delta.clear();
            output
                .shapes
                .into_iter()
                .find_map(|shape| match shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Close" => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
        };
        for _ in 0..2 {
            app.documents.hierarchy.comparison = Some(Comparison::default());
            for _ in 0..4 {
                render(&mut app, vec![]);
            }
            let pos = render(&mut app, vec![]).expect("comparison body visible");
            for pressed in [true, false] {
                render(
                    &mut app,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
            assert!(app.documents.hierarchy.comparison.is_none());
            assert!(render(&mut app, vec![]).is_none());
        }
    }

    #[test]
    fn comparison_loose_pairs_are_local_and_batch_relinks_each_sibling() {
        let full = super::super::controller::build().schematic;
        let child = full.sheets.iter().find(|p| p.name == "IO").unwrap();
        let port = child.ports.iter().find(|p| p.named("+5V")).unwrap();
        let entries = full
            .instances(child.id)
            .map(|s| s.entries.iter().find(|e| e.named(&port.name)).unwrap())
            .collect::<Vec<_>>();
        let mut review = Comparison {
            filter: true,
            ..Default::default()
        };
        review.unlink(entries[0].id, port.id);
        assert!(!review.linked(entries[0], port));
        assert!(review.linked(entries[1], port));
        assert_eq!(review.targets(&full).len(), 1);
        review.unlink(entries[2].id, port.id);
        let ids =
            eda_engine::hierarchy::matching_entries(&full, port.id, entries[0].id, false).unwrap();
        review.relink(ids.into_iter().map(|id| (id, port.id)).collect());
        assert!(review.targets(&full).is_empty());
    }

    #[test]
    fn comparison_unlink_discards_unrelated_draft_and_queues_only_extra_sources() {
        let term = |name: &str| SheetTerminal {
            off_sheet: false,
            hidden_reference: false,
            id: Id::new_v4(),
            name: name.into(),
            position: Point::default(),
            io: PortDirection::Input,
            facing: PortFacing::Auto,
            length: None,
        };
        let a = term("A");
        let b = term("B");
        let c = term("C");
        let port = term("X");
        let mut review = Comparison {
            draft: Some((c.id, c.name.clone(), c.io)),
            anchor: [None, Some(c.id)],
            ..Default::default()
        };
        review.unlink(a.id, port.id);
        assert!(review.draft.is_none());
        assert_eq!(review.anchor, [None, None]);
        assert_eq!(review.selected, [vec![a.id], vec![port.id]]);
        for source in [0, 1] {
            review.selected[source] = vec![c.id, a.id, b.id];
            review.selected[1 - source] = vec![port.id];
            let mut pending = review.surplus(source, &[&a, &b, &c], std::slice::from_ref(&port), 1);
            assert_eq!(pending.pop().unwrap().id, b.id);
            assert_eq!(pending.pop().unwrap().id, c.id);
            assert!(
                review
                    .surplus(1 - source, &[&port], &[a.clone(), b.clone(), c.clone()], 1)
                    .is_empty()
            );
        }
    }
}
