//! A draft belongs to a single Options invocation and project revision.
use super::*;
use crate::desktop::surface;
use eda_model::parameters::Parameter;
use std::collections::BTreeSet;

// TextEdit keeps undo stacks by widget ID. Give each loaded set of rows a
// fresh namespace, including after a splice or replacement at the same index.
struct EditSession(egui::Id);
impl Default for EditSession {
    fn default() -> Self {
        Self(egui::Id::unique(Id::new_v4()))
    }
}

#[derive(Default)]
pub(super) struct Grid {
    session: EditSession,
    properties_session: EditSession,
    pub rows: Vec<Parameter>,
    selected: BTreeSet<usize>,
    focus: Option<usize>,
    editing: Option<(usize, Parameter)>,
    message: String,
}

#[derive(Clone, Copy)]
enum Action {
    Add,
    Edit,
    Remove,
    Copy,
    Paste,
}

// Single-line egui edits otherwise convert pasted CR/LF to spaces. Reject the
// whole field paste before replacing any selection or recording text undo.
fn field_edit(
    ui: &mut egui::Ui,
    id: egui::Id,
    field: &mut String,
    width: f32,
    message: &mut String,
) -> egui::Response {
    if ui.memory(|m| m.has_focus(id)) {
        ui.input_mut(|i| {
            i.events.retain(|event| {
                if matches!(event,egui::Event::Paste(s) if s.contains(char::is_control)) {
                    *message =
                        "Paste one field without tabs, line breaks or control characters.".into();
                    false
                } else {
                    true
                }
            })
        });
    }
    let response = ui.add(
        egui::TextEdit::singleline(field)
            .id(id)
            .desired_width(width),
    );
    if response.changed() {
        message.clear();
    }
    response
}

impl Grid {
    fn remove(&mut self) {
        for &index in self.selected.iter().rev() {
            self.rows.remove(index);
        }
        self.session = Default::default();
        self.selected.clear();
        self.message.clear();
    }
    fn copy(&self) -> String {
        self.selected
            .iter()
            .map(|&i| format!("{}\t{}", self.rows[i].name, self.rows[i].value))
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn paste(&mut self, text: &str) -> Result<(), String> {
        let mut batch = vec![];
        for line in text.lines() {
            let (name, value) = line
                .split_once('\t')
                .ok_or("Paste Name and Value columns separated by a tab")?;
            batch.push(Parameter {
                name: name.into(),
                value: value.into(),
            });
        }
        if batch.is_empty() {
            return Err("Clipboard contains no rows".into());
        }
        Parameter::validate(&batch)?;
        let mut rows = self.rows.clone();
        let mut selected = BTreeSet::new();
        for row in batch {
            if let Some(i) = rows
                .iter()
                .position(|r| r.name.to_lowercase() == row.name.to_lowercase())
            {
                rows[i].value = row.value;
                selected.insert(i);
            } else {
                selected.insert(rows.len());
                rows.push(row);
            }
        }
        Parameter::validate(&rows)?;
        self.session = Default::default();
        self.rows = rows;
        self.selected = selected;
        Ok(())
    }

    fn actions(&self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        use Action::*;
        for (label, op, enabled) in [
            ("Add", Add, true),
            ("Edit", Edit, self.selected.len() == 1),
            ("Remove", Remove, !self.selected.is_empty()),
            ("Copy", Copy, !self.selected.is_empty()),
            ("Paste", Paste, true),
        ] {
            if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                *action = Some(op);
            }
        }
    }

    fn table(&mut self, ui: &mut egui::Ui, options: bool) -> Option<Action> {
        let mut action = None;
        ui.small("Local design parameters · Check rows to select");
        let width = ((ui.available_width() - 60.) / 2.).max(70.);
        ui.horizontal(|ui| {
            ui.add_space(30.);
            ui.add_sized([width, 18.], egui::Label::new("Name"));
            ui.add_sized([width, 18.], egui::Label::new("Value"));
        });
        egui::ScrollArea::vertical()
            .id_salt("parameter rows")
            .max_height((ui.ctx().content_rect().height() * 0.33).min(270.))
            .show(ui, |ui| {
                if self.rows.is_empty() {
                    let response = ui.label("Add a parameter to begin");
                    if options {
                        response.container_context_menu(|ui| self.actions(ui, &mut action));
                    }
                }
                for index in 0..self.rows.len() {
                    let response = ui
                        .push_id(index, |ui| {
                            ui.horizontal(|ui| {
                                let mut selected = self.selected.contains(&index);
                                if ui.checkbox(&mut selected, "").changed() {
                                    if selected {
                                        self.selected.insert(index);
                                    } else {
                                        self.selected.remove(&index);
                                    }
                                }
                                let row = &mut self.rows[index];
                                for (col, field) in
                                    [&mut row.name, &mut row.value].into_iter().enumerate()
                                {
                                    let r = field_edit(
                                        ui,
                                        self.session.0.with((index, col)),
                                        field,
                                        width,
                                        &mut self.message,
                                    );
                                    if col == 0 && self.focus == Some(index) {
                                        r.request_focus();
                                        self.focus = None;
                                    }
                                    if r.gained_focus() {
                                        r.scroll_to_me(None);
                                    }
                                }
                            })
                            .response
                        })
                        .inner;
                    if options {
                        if response.container_secondary_clicked() && !self.selected.contains(&index)
                        {
                            self.selected = BTreeSet::from([index]);
                        }
                        response.container_context_menu(|ui| {
                            self.actions(ui, &mut action);
                            if action.is_some() {
                                ui.close();
                            }
                        });
                    }
                }
            });
        action
    }

    pub fn create_ui(&mut self, ui: &mut egui::Ui) -> bool {
        self.table(ui, false);
        if !self.message.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.message);
        }
        ui.horizontal(|ui| {
            if ui.button("Add").clicked() {
                self.focus = Some(self.rows.len());
                self.rows.push(Default::default());
                true
            } else if ui
                .add_enabled(!self.selected.is_empty(), egui::Button::new("Remove"))
                .clicked()
            {
                self.remove();
                true
            } else {
                false
            }
        })
        .inner
    }

    pub fn options(&mut self, ui: &mut egui::Ui) -> bool {
        let mut refresh = false;
        if self.editing.is_none() && !ui.ctx().text_edit_focused() {
            let events = ui.input(|i| i.events.clone());
            for e in events {
                match e {
                    egui::Event::Copy if !self.selected.is_empty() => {
                        ui.ctx().copy_text(self.copy())
                    }
                    egui::Event::Paste(text) => {
                        self.message = self.paste(&text).err().unwrap_or_default();
                    }
                    _ => {}
                }
            }
        }
        let mut action = self.table(ui, true);
        ui.horizontal_wrapped(|ui| {
            self.actions(ui, &mut action);
            refresh = ui.button("Refresh").clicked();
        });
        ui.small("Refresh reloads all rows and discards unapplied parameter and ERC changes.");
        if matches!(action, Some(Action::Add | Action::Edit)) {
            self.properties_session = Default::default();
            self.message.clear();
        }
        match action {
            Some(Action::Add) => self.editing = Some((self.rows.len(), Default::default())),
            Some(Action::Edit) => {
                let i = *self.selected.first().unwrap();
                self.editing = Some((i, self.rows[i].clone()));
            }
            Some(Action::Remove) => self.remove(),
            Some(Action::Copy) => ui.ctx().copy_text(self.copy()),
            Some(Action::Paste) => {
                ui.memory_mut(|m| m.stop_text_input());
                self.message = "No clipboard rows received. Copy two columns and retry.".into();
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            None => {}
        }
        if !self.message.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.message);
        }
        refresh
    }
    pub fn properties(&mut self, ctx: &egui::Context) {
        let Some((index, mut row)) = self.editing.take() else {
            return;
        };
        let mut close = false;
        let response = surface::dialog(ctx, "parameter properties").show(ctx, |ui| {
            ui.heading("Parameter Properties");
            ui.label("Name");
            field_edit(
                ui,
                self.properties_session.0.with("name"),
                &mut row.name,
                260.,
                &mut self.message,
            );
            ui.label("Value");
            field_edit(
                ui,
                self.properties_session.0.with("value"),
                &mut row.value,
                260.,
                &mut self.message,
            );
            if !self.message.is_empty() {
                ui.colored_label(Color32::LIGHT_RED, &self.message);
            }
            let mut rows = self.rows.clone();
            if index == rows.len() {
                rows.push(row.clone())
            } else {
                rows[index] = row.clone();
            }
            let valid = Parameter::validate(&rows);
            if let Err(e) = &valid {
                ui.colored_label(Color32::LIGHT_RED, e);
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(valid.is_ok(), egui::Button::new("OK"))
                    .clicked()
                {
                    self.session = Default::default();
                    self.rows = rows;
                    self.selected = BTreeSet::from([index]);
                    self.message.clear();
                    close = true;
                }
                close |= ui.button("Cancel").clicked();
            });
        });
        if !close && !response.should_close() && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.editing = Some((index, row));
        }
    }
}

pub(super) struct Draft {
    pub references: eda_engine::cross_references::Settings,
    pub automatic: bool,
    pub buses: bus_options::Draft,
    pub net_colors: eda_engine::appearance::NetColorOptions,
    pub manifest: eda_model::Manifest,
    pub modes: std::collections::BTreeMap<String, eda_engine::reporting::ReportMode>,
    pub selected: BTreeSet<usize>,
    pub anchor: usize,
    pub revision: ProjectRevision,
    original: Vec<Parameter>,
    pub grid: Grid,
    pub error: String,
}

impl Draft {
    pub fn new(revision: ProjectRevision, manifest: &eda_model::Manifest) -> Self {
        let rows = manifest.parameters().expect("validated project parameters");
        Self {
            revision,
            manifest: manifest.clone(),
            references: eda_engine::cross_references::Settings::read(manifest),
            automatic: eda_engine::numbering::automatic(manifest),
            buses: bus_options::Draft::new(manifest),
            net_colors: eda_engine::appearance::NetColorOptions::read(manifest),
            modes: Default::default(),
            selected: Default::default(),
            anchor: 0,
            original: rows.clone(),
            grid: Grid {
                rows,
                ..Default::default()
            },
            error: String::new(),
        }
    }
    pub fn pending(&self) -> bool {
        self.grid.rows != self.original
    }
}

#[test]
fn parameter_clipboard_is_atomic_and_round_trips_selected_rows() {
    let mut grid = Grid::default();
    grid.paste("One\t  x = y  \r\nTwo\tβ\r\n").unwrap();
    assert_eq!(grid.copy(), "One\t  x = y  \nTwo\tβ");
    let old = grid.rows.clone();
    for malformed in [
        "one\tx\nBAD",
        "one\tx\nONE\tz",
        "A\ta\tb",
        "",
        &format!("x\t{}", "a".repeat(256)),
    ] {
        assert!(grid.paste(malformed).is_err());
        assert_eq!(grid.rows, old);
    }
    grid.paste("two\t").unwrap();
    assert_eq!(grid.copy(), "Two\t");
    assert_eq!(grid.rows.len(), 2);
    grid.remove();
    assert_eq!(grid.rows.len(), 1);
    grid.paste("Two\tβ").unwrap();
    assert_eq!(grid.rows, old);
}

#[test]
fn parameter_refresh_and_row_removal_do_not_transfer_text_undo() {
    let ctx = egui::Context::default();
    let fresh = || {
        let mut grid = Grid::default();
        grid.paste("Designer\tJean\nBoard\tMain").unwrap();
        grid
    };
    let frame = |grid: &mut Grid, events: Vec<egui::Event>| {
        let id = grid.session.0.with((0usize, 1usize));
        ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ui.memory_mut(|m| m.request_focus(id));
                grid.table(ui, true);
            },
        )
        .textures_delta
        .clear();
    };
    let undo = || egui::Event::Key {
        key: egui::Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    let mut grid = fresh();
    frame(&mut grid, vec![]);
    frame(&mut grid, vec![egui::Event::Text("xyz".into())]);
    assert!(grid.rows[0].value.contains("xyz"));
    grid = fresh();
    frame(&mut grid, vec![undo()]);
    assert_eq!(grid.rows[0].value, "Jean");
    frame(&mut grid, vec![egui::Event::Text("xyz".into())]);
    grid.selected = BTreeSet::from([0]);
    grid.remove();
    frame(&mut grid, vec![undo()]);
    assert_eq!(grid.rows[0].value, "Main");
}
