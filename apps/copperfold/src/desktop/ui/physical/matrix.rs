use super::*;
use eda_model::routing::{OBJECTS, pair_microns, pair_name};

pub(super) struct Entry {
    key: &'static str,
    text: String,
    original: Option<u32>,
    mm: Option<bool>,
    focus: bool,
}

impl Entry {
    fn new(key: &'static str, original: Option<u32>, mm: Option<bool>) -> Self {
        Self {
            key,
            text: original.map_or_else(String::new, |v| display(v, mm)),
            original,
            mm,
            focus: true,
        }
    }
    fn value(&self) -> Option<u32> {
        // Rendered mil values can repeat. Preserve an untouched original,
        // but require exact precision when entering a replacement.
        if let Some(n) = self.original
            && self.text == display(n, self.mm)
        {
            return Some(n);
        }
        pair_microns(&self.text, sheet::units(self.mm))
    }
}

fn reset(r: &mut Rule, key: &str) {
    r.pair_um.remove(key);
    if r.pair_um.is_empty() {
        r.opposing_net = None;
    }
}

impl Editor {
    pub(super) fn matrix(&mut self, ui: &mut egui::Ui, r: &mut Rule, s: &ProjectState) {
        let title = format!(
            "Minimum Clearance Matrix ({} overrides) · {}",
            r.pair_um.len(),
            sheet::units(self.mm)
        );
        let reveal = std::mem::take(&mut self.reveal_matrix);
        egui::CollapsingHeader::new(title)
            .id_salt("physical_clearances")
            .open((reveal || self.pair.is_some()).then_some(true))
            .show(ui, |ui| {
                ui.small("Additional floors · Check the effective gap in Applicable Binary Rules.");
                pick(
                    ui,
                    "Opposing net (matrix only)",
                    &mut r.opposing_net,
                    s.pcb.nets.iter().map(|n| (n.id, n.name.clone())),
                );
                if let Some(e) = &self.pair {
                    let msg = format!(
                        "{} · {} · Enter to set · Esc to cancel",
                        e.key.replace('_', " / "),
                        sheet::units(e.mm)
                    );
                    if e.value().is_none() {
                        ui.colored_label(
                            Color32::ORANGE,
                            format!("{msg} · Requires whole µm from 1 to 100000"),
                        );
                    } else {
                        ui.strong(msg);
                    }
                } else if let Some(key) = self.report_pair {
                    ui.strong(format!("Reported pair · {key}"));
                } else {
                    ui.label("+ inherits · Click to edit · Right-click to inherit");
                }
                egui::Grid::new("pair_clearances")
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label("");
                        for name in OBJECTS {
                            ui.add_sized(
                                [100., 20.],
                                egui::Label::new(egui::RichText::new(name).strong()),
                            );
                        }
                        ui.end_row();
                        for (i, name) in OBJECTS.iter().enumerate() {
                            ui.strong(*name);
                            for (j, column) in OBJECTS.iter().enumerate().take(i + 1) {
                                let key = pair_name(i, j);
                                self.matrix_cell(ui, r, key, name, column, reveal);
                            }
                            ui.end_row();
                        }
                    });
            });
    }
    fn matrix_cell(
        &mut self,
        ui: &mut egui::Ui,
        r: &mut Rule,
        key: &'static str,
        name: &str,
        column: &str,
        reveal: bool,
    ) {
        let value = r.pair_um.get(key).copied();
        if let Some(e) = self.pair.as_mut().filter(|e| e.key == key) {
            let response = ui.add(
                egui::TextEdit::singleline(&mut e.text)
                    .id_salt(("pair", self.row, key))
                    .desired_width(92.),
            );
            if e.focus {
                response.request_focus();
                let mut state =
                    egui::TextEdit::load_state(ui.ctx(), response.id).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(e.text.chars().count()),
                    )));
                state.store(ui.ctx(), response.id);
                e.focus = false;
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.pair = None;
            } else if response.secondary_clicked() {
                reset(r, key);
                self.pair = None;
            } else if response.lost_focus()
                || response.clicked_elsewhere()
                || ui.input(|i| i.key_pressed(egui::Key::Enter))
            {
                if let Some(n) = e.value() {
                    r.pair_um.insert(key.into(), n);
                    self.pair = None;
                } else {
                    response.request_focus();
                }
            }
        } else {
            let label = value.map_or_else(|| "+".into(), |v| display(v, self.mm));
            let selected = self.report_pair == Some(key);
            let hint = value.map_or_else(
                || "Inherited".into(),
                |v| format!("{v} µm · Right-click to inherit"),
            );
            let response = ui
                .add_enabled(
                    self.pair.is_none(),
                    egui::Button::selectable(selected, label).min_size(egui::vec2(100., 20.)),
                )
                .on_hover_text(format!("{name} / {column} · {hint}"));
            if selected && reveal {
                response.scroll_to_me(Some(egui::Align::Center));
            }
            if response.secondary_clicked() {
                reset(r, key);
            }
            if response.clicked() {
                self.pair = Some(Entry::new(key, value, self.mm));
                self.report_pair = None;
                ui.ctx().request_repaint();
            }
        }
    }
}

#[test]
fn matrix_edit_preserves_precision_and_inheritance() {
    let mut r = Rule::default();
    let mut e = Entry::new("track_region", None, Some(true));
    assert_eq!(e.value(), None);
    for bad in [
        "0",
        "-1",
        "NaN",
        "1e-3",
        "100.001",
        "100001um",
        "0.2002mm",
        "9.843mil",
        "0.250.0",
        "99999999999999999999999999999999",
    ] {
        e.text = bad.into();
        assert_eq!(e.value(), None, "{bad}");
    }
    for (text, n) in [
        ("0.501", 501),
        ("5 mil", 127),
        ("1µm", 1),
        ("100000 um", 100000),
    ] {
        e.text = text.into();
        assert_eq!(e.value(), Some(n));
    }
    let e = Entry::new("track_region", Some(501), Some(false));
    assert_eq!(e.value(), Some(501));
    r.pair_um.insert(e.key.into(), 501);
    r.opposing_net = Some(Id::new_v4());
    reset(&mut r, e.key);
    assert!(r.pair_um.is_empty() && r.opposing_net.is_none());
}

#[test]
fn matrix_rejects_invalid_enter_and_escape_never_sets_an_inherited_cell() {
    let ctx = egui::Context::default();
    let mut editor = Editor::default();
    let mut rule = Rule::default();
    let key = "track_region";
    let frame = |ed: &mut Editor, r: &mut Rule, events: Vec<egui::Event>| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ed.matrix_cell(ui, r, key, "Region", "Track", false);
            },
        );
        output.textures_delta.clear();
    };
    let press = |key| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    editor.pair = Some(Entry::new(key, None, Some(true)));
    frame(&mut editor, &mut rule, vec![]);
    frame(
        &mut editor,
        &mut rule,
        vec![egui::Event::Text("0.2002".into()), press(egui::Key::Enter)],
    );
    assert!(editor.pending_cell());
    assert_eq!(editor.pair.as_ref().unwrap().text, "0.2002");
    frame(&mut editor, &mut rule, vec![press(egui::Key::Escape)]);
    assert!(!editor.pending_cell() && rule.pair_um.is_empty());
    editor.pair = Some(Entry::new(key, None, Some(true)));
    frame(&mut editor, &mut rule, vec![]);
    frame(
        &mut editor,
        &mut rule,
        vec![egui::Event::Text("0.501".into()), press(egui::Key::Enter)],
    );
    assert!(!editor.pending_cell());
    assert_eq!(rule.pair_um[key], 501);
}
