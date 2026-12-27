//! Session-owned selection memories. Source document identity is part of every
//! key, even when two sheets use identical visible names.
use super::*;
use crate::desktop::surface;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Member {
    tab: Tab,
    document: Id,
    id: Id,
    kind: &'static str,
}

#[derive(Default)]
struct Slot {
    members: Vec<Member>,
    locked: bool,
}
impl Slot {
    fn label(&self, n: usize) -> String {
        let Some(first) = self.members.first() else {
            return format!("Memory {n} is empty");
        };
        let kind = if self.members.iter().all(|m| m.kind == first.kind) {
            first.kind
        } else {
            "Objects"
        };
        format!("{} · {kind}", self.members.len())
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Store,
    Add,
    Recall,
    Extend,
    Apply,
    Clear,
}
use Action::*;
const COMMANDS: [(Action, &str, &str); 5] = [
    (Store, "Store Selection", "Ctrl"),
    (Add, "Add Selection", "Shift"),
    (Recall, "Recall", "Alt"),
    (Extend, "Add to Selection", "Shift+Alt"),
    (Apply, "Apply as Filter", "Ctrl+Shift"),
];

pub(super) struct Bank {
    slots: [Slot; 8],
    scope: usize,
    mask: bool,
    select: bool,
    zoom: bool,
    clear: bool,
    open: bool,
    confirm: Option<(usize, Action, ProjectRevision, Vec<Member>)>,
}
impl Default for Bank {
    fn default() -> Self {
        Self {
            slots: Default::default(),
            scope: 0,
            mask: false,
            select: false,
            zoom: false,
            clear: true,
            open: false,
            confirm: None,
        }
    }
}
impl Bank {
    pub(super) fn close(&mut self) {
        self.open = false;
        self.confirm = None;
    }
}
fn append<T: Copy + Eq + std::hash::Hash>(to: &mut Vec<T>, from: impl IntoIterator<Item = T>) {
    let mut seen = to.iter().copied().collect::<HashSet<_>>();
    to.extend(from.into_iter().filter(|m| seen.insert(*m)));
}
impl DesktopApp {
    fn memory_ready(&self) -> bool {
        self.shortcut_idle()
            && self.pcb_ui.picker.is_none()
            && !self.primitive.placing
            && !(self.tab.is_schematic()
                && (self.documents.hierarchy.compiled.is_some() || self.sch_filter.text.active()))
    }
    pub(super) fn memory_menu(&mut self, ui: &mut egui::Ui) {
        let e = usize::from(self.tab == Tab::Pcb);
        ui.menu_button("Selection Memory", |ui| {
            ui.add_enabled_ui(self.memory_ready(), |ui| {
                if ui
                    .add(egui::Button::new("Selection Memory…").shortcut_text("Ctrl+Q"))
                    .clicked()
                {
                    self.documents.memory[e].open = true;
                    ui.close();
                }
                for (action, title, key) in COMMANDS {
                    ui.menu_button(title, |ui| {
                        for n in 0..8 {
                            let slot = &self.documents.memory[e].slots[n];
                            let enabled = !slot.locked || !matches!(action, Store | Add);
                            let label = format!(
                                "{}   {}{}",
                                n + 1,
                                slot.label(n + 1),
                                if slot.locked { " · Locked" } else { "" }
                            );
                            if ui
                                .add_enabled(
                                    enabled,
                                    egui::Button::new(label)
                                        .shortcut_text(format!("{key}+{}", n + 1)),
                                )
                                .clicked()
                            {
                                self.memory_action(action, n);
                                ui.close();
                            }
                        }
                    });
                }
            });
        });
    }
    pub(super) fn memory_keys(&mut self, ui: &egui::Ui) -> bool {
        use egui::Key::{Escape, Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Q};
        let e = usize::from(self.tab == Tab::Pcb);
        if self.documents.memory[e].confirm.is_some() {
            return true;
        }
        if !self.memory_ready()
            || ui.ctx().text_edit_focused()
            || egui::Popup::is_any_open(ui.ctx())
            || !ui.memory(|m| m.is_above_modal_layer(ui.layer_id()))
        {
            return false;
        }
        if self.documents.memory[e].open && free::exact_key(ui, Escape, |m| m.is_none()) {
            self.documents.memory[e].close();
            return true;
        }
        if free::exact_key(ui, Q, |m| m.ctrl && !m.shift && !m.alt) {
            self.documents.memory[e].open = true;
            return true;
        }
        let key = ui.input(|i| {
            i.events.iter().find_map(|event| {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    physical_key,
                    modifiers: m,
                    ..
                } = event
                else {
                    return None;
                };
                // Shift+digit may arrive as punctuation on a US keyboard.
                let digits = [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8];
                let n = digits
                    .iter()
                    .position(|k| k == key)
                    .or_else(|| digits.iter().position(|k| Some(*k) == *physical_key))?;
                let action = match (m.ctrl, m.shift, m.alt, m.mac_cmd) {
                    (true, false, false, false) => Store,
                    (false, true, false, false) => Add,
                    (false, false, true, false) => Recall,
                    (false, true, true, false) => Extend,
                    (true, true, false, false) => Apply,
                    _ => return None,
                };
                Some((*key, n, action))
            })
        });
        if let Some((key, n, action)) = key {
            free::exact_key(ui, key, |_| true);
            self.memory_action(action, n);
            return true;
        }
        false
    }

    fn memory_action(&mut self, action: Action, n: usize) {
        if !self.memory_ready() {
            return;
        }
        self.refresh_selection();
        let Some(rev) = self.revision else { return };
        let pcb = self.tab == Tab::Pcb;
        let e = usize::from(pcb);
        let bank = &self.documents.memory[e];
        let slot = &bank.slots[n];
        let number = n + 1;
        if matches!(action, Store | Clear | Add) && slot.locked {
            self.status = format!("Memory {number} is locked");
            return;
        }
        let Some(s) = &self.state else { return };
        let full = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&s.schematic);
        let mut tabs = vec![self.tab];
        if !pcb && bank.scope > 0 {
            for page in &full.sheets {
                let t = page.file.map_or(Tab::Schematic, |f| Tab::Child(f.0));
                if !tabs.contains(&t) && (bank.scope == 2 || self.documents.tabs.contains(&t)) {
                    tabs.push(t);
                }
            }
        }
        let visible = self.pick_mask();
        let hidden = self.hidden_primitives(s);
        let mut lookup = HashMap::new();
        for &tab in &tabs {
            let Some(document) = self.document_id(tab) else {
                continue;
            };
            let rows = if pcb {
                object_list::pcb_rows(s)
            } else if tab == self.tab {
                object_list::sheet_objects(s, &s.schematic)
            } else if let Some(sheet) = full.document(document) {
                object_list::sheet_objects(s, &sheet)
            } else {
                continue;
            };
            for row in rows {
                if !hidden.contains(&row.id)
                    && row.pickable(tab, self.pcb_ui.filter, self.sch_filter, visible)
                    && self
                        .documents
                        .filters
                        .get(&tab)
                        .is_none_or(|f| f.allows(row.id))
                {
                    lookup.insert(
                        (tab, row.id),
                        Member {
                            tab,
                            document,
                            id: row.id,
                            kind: row.kind,
                        },
                    );
                }
            }
        }
        let mut selected = vec![];
        for &tab in &tabs {
            let ids = if tab == self.tab {
                self.selected_members()
            } else {
                self.documents
                    .selections
                    .get(&tab)
                    .cloned()
                    .unwrap_or_default()
            };
            let ids = ids.into_iter().filter(|id| {
                tab != self.tab
                    || !matches!(action, Store | Add)
                    || !self.selection.segments.iter().any(|span| span.wire == *id)
            });
            append(
                &mut selected,
                ids.filter_map(|id| lookup.get(&(tab, id)).copied()),
            );
        }
        if matches!(action, Store | Add | Clear) {
            if action != Clear && selected.is_empty() {
                self.status = "Select whole objects to store".into();
                return;
            }
            if action == Clear {
                selected.clear();
            }
            let confirm = if pcb {
                self.preferences.confirm_pcb_memory
            } else {
                self.preferences.confirm_sch_memory
            };
            if confirm && action != Add && !slot.members.is_empty() && selected != slot.members {
                self.documents.memory[e].confirm = Some((n, action, rev, selected));
                return;
            }
            self.write_memory(n, action, selected);
            return;
        }
        let members: Vec<_> = slot
            .members
            .iter()
            .filter(|m| lookup.get(&(m.tab, m.id)) == Some(*m))
            .copied()
            .collect();
        let skipped = slot.members.len() - members.len();
        let note = if skipped > 0 {
            format!(" · {skipped} skipped (missing, filtered or outside scope)")
        } else {
            String::new()
        };
        if members.is_empty() {
            self.status = format!(
                "Memory {number} {}{note}",
                if skipped > 0 {
                    "has no available objects"
                } else {
                    "is empty"
                }
            );
            return;
        }
        let (mask, select, zoom, clear) = (bank.mask, bank.select, bank.zoom, bank.clear);
        let mut count = 0;
        for tab in tabs {
            let mut ids = members
                .iter()
                .filter(|m| m.tab == tab)
                .map(|m| m.id)
                .collect::<Vec<_>>();
            if action == Apply {
                if !clear {
                    let mut existing = self
                        .documents
                        .filters
                        .get(&tab)
                        .map(|f| f.ids.clone())
                        .unwrap_or_default();
                    existing.retain(|id| lookup.contains_key(&(tab, *id)));
                    append(&mut existing, ids);
                    ids = existing;
                }
                let mut sorted = ids.clone();
                sorted.sort_unstable();
                sorted.dedup();
                self.documents
                    .filters
                    .insert(tab, query_panel::Applied::memory(sorted, rev, mask));
                if tab == self.tab && zoom && !ids.is_empty() {
                    self.fit_view = Some(FitTarget::Filtered);
                }
            }
            count += ids.len();
            if action != Apply || select {
                if action == Extend {
                    let mut from = selected
                        .iter()
                        .filter(|m| m.tab == tab)
                        .map(|m| m.id)
                        .collect();
                    append(&mut from, ids);
                    ids = from;
                }
                if tab == self.tab {
                    self.drawing = Default::default();
                    self.primitive = Default::default();
                    self.fixed = Default::default();
                    self.graphics = Default::default();
                    self.selection.regroup(ids);
                    self.activate_board_editor();
                } else {
                    self.documents.selections.insert(tab, ids);
                }
            }
        }
        if action == Apply {
            self.documents.similar[e] = None;
            self.queries[e].result.clear();
        }
        self.refresh_selection();
        self.status = format!(
            "Memory {number} · {count} {}{note}",
            if action == Apply {
                "filtered"
            } else {
                "selected"
            }
        );
    }

    fn write_memory(&mut self, n: usize, action: Action, objects: Vec<Member>) {
        let slot = &mut self.documents.memory[usize::from(self.tab == Tab::Pcb)].slots[n];
        if slot.locked {
            return;
        }
        if action == Add {
            append(&mut slot.members, objects);
        } else {
            slot.members = objects;
        }
        self.status = format!("Memory {} · {} stored", n + 1, slot.members.len());
    }
    fn memory_selection_label(&self) -> String {
        if self.tab == Tab::Pcb && self.selection.ids.is_empty() && self.board_editor_id().is_some()
        {
            "1 object selected".into()
        } else {
            self.selection.selected_count()
        }
    }

    pub(super) fn memory_dialog(&mut self, ctx: &egui::Context) {
        if !self.tab.is_design() {
            return;
        }
        let pcb = self.tab == Tab::Pcb;
        let e = usize::from(pcb);
        let ready = self.memory_ready();
        let title = self.document_name(self.tab);
        let label = self.documents.memory[e]
            .open
            .then(|| self.memory_selection_label());
        let bank = &mut self.documents.memory[e];
        let mut action = None;
        let mut clear = false;
        if let Some(label) = label {
            let mut open = true;
            surface::tool("Selection Memory")
                .order(egui::Order::Foreground)
                .open(&mut open)
                .resizable(false)
                .default_pos(ctx.content_rect().center() - Vec2::new(224., 186.))
                .show(ctx, |ui| {
                    ui.set_width((ctx.content_rect().width() - 54.).clamp(188., 446.));
                    ui.add_enabled_ui(ready && bank.confirm.is_none(), |ui| {
                        egui::ScrollArea::both()
                            .max_height((ctx.content_rect().height() - 102.).clamp(90., 405.))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(4., 4.);
                                ui.small(format!("{title} · {label}"));
                                egui::Grid::new("selection slots")
                                    .spacing([4., 4.])
                                    .min_col_width(36.)
                                    .show(ui, |ui| {
                                        for (n, slot) in bank.slots.iter_mut().enumerate() {
                                            for (a, text) in [
                                                (Store, format!("STO {}", n + 1)),
                                                (Clear, "Clear".into()),
                                                (Apply, "Apply".into()),
                                                (Recall, format!("RCL {}", n + 1)),
                                            ] {
                                                if ui
                                                    .add_enabled(
                                                        !slot.locked || matches!(a, Apply | Recall),
                                                        egui::Button::new(text)
                                                            .min_size(Vec2::new(48., 23.)),
                                                    )
                                                    .clicked()
                                                {
                                                    action = Some((a, n));
                                                }
                                            }
                                            ui.add_sized(
                                                [146., 23.],
                                                egui::Label::new(slot.label(n + 1)).truncate(),
                                            );
                                            ui.checkbox(&mut slot.locked, "Lock");
                                            ui.end_row();
                                        }
                                    });
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut bank.mask, "Mask");
                                    ui.checkbox(&mut bank.select, "Select");
                                    ui.checkbox(&mut bank.zoom, "Zoom");
                                    ui.checkbox(&mut bank.clear, "Clear Existing");
                                    clear = selection::type_button(ui, "Clear", true);
                                });
                                if !pcb {
                                    let scopes =
                                        ["Current Document", "Open Documents", "Project Documents"];
                                    egui::ComboBox::from_label("Document Scope")
                                        .selected_text(scopes[bank.scope])
                                        .show_ui(ui, |ui| {
                                            for (i, text) in scopes.into_iter().enumerate() {
                                                ui.selectable_value(&mut bank.scope, i, text);
                                            }
                                        });
                                }
                                ui.add(egui::Label::new(&self.status).truncate())
                                    .on_hover_text(&self.status);
                            });
                    });
                });
            bank.open = open;
        }
        if let Some((n, a, ..)) = &bank.confirm {
            let mut yes = false;
            let mut no = false;
            let dialog = surface::dialog(ctx, "confirm selection memory").show(ctx, |ui| {
                ui.strong(format!(
                    "{} Selection Memory {}?",
                    if *a == Clear { "Clear" } else { "Overwrite" },
                    n + 1
                ));
                ui.horizontal(|ui| {
                    yes = ui.button("Yes").clicked();
                    no = ui.button("No").clicked();
                });
            });
            if (yes || no || dialog.should_close())
                && let Some((n, a, rev, objects)) = bank.confirm.take()
            {
                if yes && Some(rev) == self.revision && ready {
                    self.write_memory(n, a, objects);
                } else {
                    self.status = "Selection Memory unchanged".into();
                }
            }
        }
        if clear {
            self.clear_filter();
        }
        if let Some((a, n)) = action {
            self.memory_action(a, n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_wires_survive_narrowing_marquee_memory_and_filters() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let state = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let wire = state
            .schematic
            .wires
            .iter()
            .find(|w| w.vertices.len() >= 4)
            .unwrap();
        let span = eda_engine::wire_edit::segments(&state, wire)[0];
        let part = state.schematic.components[0].id;
        app.selection.replace(Some(wire.id));
        app.selection.segments.push(span);
        app.selection.pick(Some(part), true);
        let group = vec![wire.id, part];
        app.selection.filter_types(group.clone(), vec![part], false);
        assert!(app.selection.segments.is_empty());
        app.selection
            .filter_types(group.clone(), vec![wire.id], false);
        assert_eq!(app.selection.segments, [span]);
        app.memory_action(Store, 2);
        assert!(app.documents.memory[0].slots[2].members.is_empty());
        assert!(
            !app.edit_targets_allowed(&Command::DeleteSchematicSelection {
                object_ids: vec![wire.id]
            })
        );
        app.selection
            .filter_types(group.clone(), group.clone(), true);
        assert_eq!(app.selection.segments, [span]);
        app.selection.regroup(group.clone());
        app.memory_action(Store, 2);
        assert_eq!(
            app.documents.memory[0].slots[2]
                .members
                .iter()
                .map(|m| m.id)
                .collect::<Vec<_>>(),
            vec![part]
        );
        app.memory_action(Extend, 2);
        assert_eq!(app.selection.segments, [span]);
        app.apply_results(
            vec![wire.id],
            query_panel::Options {
                select: true,
                clear: true,
                ..Default::default()
            },
            None,
            None,
        );
        assert_eq!(app.selection.segments, [span]);
        app.selection.pick(Some(wire.id), true);
        assert!(app.selection.segments.is_empty());
    }

    #[test]
    fn stacked_board_objects_cycle_restore_group_and_recall() {
        use eda_model::{
            pcb::{CopperKind, FixedCopper},
            primitive::{Kind, Primitive},
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let mut state = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        let free = Point::new(7_000_000, 10_000_000);
        let fill = Point::new(3_500_000, 10_000_000);
        for _ in 0..2 {
            state.pcb.board.primitives.push(Primitive {
                id: Id::new_v4(),
                kind: Kind::Pad,
                points: vec![free],
                width: 600000,
                height: 600000,
                ..Default::default()
            });
            state.pcb.board.fixed_copper.push(FixedCopper {
                id: Id::new_v4(),
                kind: CopperKind::Fill,
                net_id: None,
                layer: Layer::TopCopper,
                locked: false,
                vertices: FixedCopper::rectangle(
                    Point::new(fill.x - 300000, fill.y - 300000),
                    Point::new(fill.x + 300000, fill.y + 300000),
                ),
            });
        }
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.select_tab(Tab::Pcb);
        app.activate_layer(Layer::TopCopper);
        app.object_list
            .update(&state, app.revision.unwrap(), app.tab);
        let view = View {
            pcb_origin: None,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.)),
            camera: Camera {
                center: Vec2::ZERO,
                scale: 20.,
                vertical: -1.,
            },
        };
        for (index, at) in [free, fill].into_iter().enumerate() {
            let pos = view.screen(at);
            let choices = app.board_choices(&state, &view, pos, false);
            assert_eq!(choices.len(), 2, "{choices:?}");
            let first = choices[0].0;
            let second = choices[1].0;
            assert_eq!(selection::is_pad(&state, first), index == 0);
            for (cycle, id) in [(false, first), (false, second), (true, first)] {
                app.choose_object(&state, &view, pos, cycle, choices.clone());
                assert_eq!(app.board_editor_id(), Some(id));
                assert_eq!(app.memory_selection_label(), "1 object selected");
                assert!(!app.free.docks.has_keyboard_focus());
            }
            app.memory_action(Store, index);
            app.navigation.primary.first_click = Some((
                app.revision,
                app.selection.membership(),
                app.board_editor_id(),
            ));
            app.choose_object(&state, &view, pos, false, choices.clone());
            app.navigation.primary.double = true;
            app.choose_object(&state, &view, pos, false, choices);
            assert_eq!(app.board_editor_id(), Some(first));
            app.navigation.primary.double = false;
            app.pcb_ui.picker = None;
            app.board_pick(Some(second), true);
            assert_eq!(app.selected_members(), [first, second]);
            assert_eq!(app.memory_selection_label(), "2 objects selected");
            app.memory_action(Recall, index);
            assert_eq!(app.board_editor_id(), Some(first));
        }
    }
    #[test]
    fn memory_scope_order_mask_union_and_lock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let state = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let rev = app.revision;
        let [a, b, c] = [0, 1, 2].map(|i| state.schematic.components[i].id);
        app.selection.restore_ids(vec![a, b]);
        for n in 0..8 {
            app.memory_action(Store, n);
        }
        app.selection.restore_ids(vec![b, c]);
        app.memory_action(Add, 1);
        app.documents.memory[0].slots[1].locked = true;
        for action in [Clear, Store, Add] {
            app.memory_action(action, 1);
            assert!(app.status.contains("locked"));
        }
        app.memory_action(Recall, 1);
        assert_eq!(app.selection.in_pick_order(), vec![a, b, c]);
        app.selection.restore_ids(vec![b, c]);
        app.memory_action(Store, 2);
        assert!(app.documents.memory[0].confirm.is_some());
        app.documents.memory[0].confirm = None;
        app.preferences.confirm_sch_memory = false;
        app.memory_action(Store, 2);
        app.documents.memory[0].select = true;
        app.memory_action(Apply, 0);
        assert_eq!(app.selection.in_pick_order(), vec![a, b]);
        app.documents.memory[0].clear = false;
        app.memory_action(Apply, 2);
        assert_eq!(app.selection.ids.len(), 3);
        app.documents.memory[0].clear = true;
        app.documents.memory[0].mask = true;
        app.memory_action(Apply, 2);
        assert_eq!(app.selection.in_pick_order(), vec![b, c]);
        app.memory_action(Recall, 0);
        assert_eq!(app.selection.single(), Some(b));
        assert!(app.status.contains("1 skipped"));
        app.clear_filter();
        app.memory_action(Recall, 0);
        assert_eq!(app.selection.in_pick_order(), vec![a, b]);
        app.select_tab(Tab::Pcb);
        let pad = state.pcb.pads[0].id;
        let track = state.pcb.tracks[0].id;
        app.selection.restore_ids(vec![pad, track]);
        app.memory_action(Store, 0);
        app.pcb_ui.filter.tracks = false;
        app.memory_action(Recall, 0);
        assert_eq!(app.selection.single(), Some(pad));
        assert!(!app.targets_allowed(std::iter::once(track)));
        app.pcb_ui.filter.tracks = true;
        app.memory_action(Recall, 0);
        assert_eq!(app.selection.in_pick_order(), vec![pad, track]);
        app.select_tab(Tab::Schematic);
        app.memory_action(Recall, 0);
        assert_eq!(app.selection.in_pick_order(), vec![a, b]);
        assert_eq!(app.revision, rev);
    }
}

#[test]
fn memory_across_closed_sources_and_same_identifiers_in_another_owner() {
    let root = tempfile::tempdir().unwrap();
    let state = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
    )
    .unwrap();
    let open = |name: &str| {
        let path = root.path().join(name).join("power_io.edaproj");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        DesktopApp::new(Client::attach(&path).unwrap(), Some(host))
    };
    let mut app = open("first");
    let child = state
        .schematic
        .sheets
        .iter()
        .find_map(|p| p.file.map(|f| f.0))
        .unwrap();
    let tab = Tab::Child(child);
    let root_id = object_list::sheet_objects(
        &state,
        &state.schematic.document(state.schematic.id).unwrap(),
    )[0]
    .id;
    let nested =
        object_list::sheet_objects(&state, &state.schematic.document(child).unwrap())[0].id;
    app.select_tab(tab);
    app.selection.replace(Some(nested));
    app.select_tab(Tab::Schematic);
    app.selection.replace(Some(root_id));
    app.documents.memory[0].scope = 1;
    app.memory_action(Store, 0);
    assert_eq!(
        app.documents.memory[0].slots[0].members.len(),
        2,
        "{}",
        app.status
    );
    app.documents.tabs.retain(|t| *t != tab);
    app.documents.selections.remove(&tab);
    app.memory_action(Recall, 0);
    assert_eq!(app.selection.single(), Some(root_id));
    assert!(app.status.contains("1 skipped"));
    app.documents.memory[0].scope = 2;
    app.memory_action(Recall, 0);
    assert_eq!(app.documents.selections[&tab], vec![nested]);
    assert!(app.tab == Tab::Schematic);
    let mut other = open("second");
    other.memory_action(Recall, 0);
    assert!(other.status.contains("empty"));
    assert_eq!(app.documents.memory[0].slots[0].members.len(), 2);
}
