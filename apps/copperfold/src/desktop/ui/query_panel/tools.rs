use super::*;
use egui::text::{CCursor, CCursorRange};

fn edit(ui: &mut egui::Ui, text: &mut String, rows: usize) -> egui::text_edit::TextEditOutput {
    let mut layout = |ui: &egui::Ui, b: &dyn egui::TextBuffer, width: f32| {
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = width;
        let mut quoted = false;
        for token in b.as_str().split_inclusive(|c: char| !c.is_alphanumeric()) {
            let color = if quoted || token.starts_with('\'') {
                Color32::from_rgb(215, 168, 108)
            } else if token.trim().starts_with(char::is_alphabetic) {
                Color32::from_rgb(95, 169, 224)
            } else {
                ui.visuals().text_color()
            };
            job.append(
                token,
                0.,
                egui::TextFormat {
                    font_id: egui::FontId::monospace(13.),
                    color,
                    ..Default::default()
                },
            );
            quoted ^= token.ends_with('\'');
        }
        ui.fonts_mut(|f| f.layout_job(job))
    };
    egui::TextEdit::multiline(text)
        .desired_width(f32::INFINITY)
        .desired_rows(rows)
        .return_key(None)
        .layouter(&mut layout)
        .show(ui)
}
pub(super) fn input(ui: &mut egui::Ui, text: &mut String, rows: usize) -> (egui::Response, bool) {
    let r = edit(ui, text, rows).response;
    let enter = r.has_focus() && free::exact_key(ui, egui::Key::Enter, |m| m.is_none());
    (r.response, enter)
}

const KEYWORDS: &[(&str, &str, &str)] = &[
    ("Objects", "IsPart", "Schematic part"),
    ("Objects", "IsComponent", "Board component"),
    ("Objects", "IsPad", "Board or footprint pad"),
    ("Objects", "IsVia", "Via"),
    ("Objects", "IsPin", "Symbol pin"),
    ("Objects", "IsTrack", "Track or free copper line"),
    ("Objects", "IsWire", "Schematic wire"),
    ("Objects", "IsJunction", "Wire junction"),
    ("Objects", "IsNetLabel", "Net label"),
    ("Objects", "IsPolygon", "Unshelved polygon"),
    ("Objects", "IsArc", "Arc"),
    ("Objects", "All", "All addressable rows"),
    ("Properties", "ObjectKind", "Type name in single quotes"),
    ("Properties", "Designator", "Reference, e.g. Like 'J?'"),
    ("Properties", "Name", "Name or number"),
    ("Properties", "Value", "Part value"),
    ("Properties", "Comment", "Component comment"),
    ("Properties", "Symbol", "Symbol name"),
    ("Properties", "Footprint", "Footprint name"),
    ("Properties", "Sheet", "Owning sheet name"),
    ("Properties", "Layer", "Copper layer or Multi-Layer"),
    ("Properties", "Rotation", "Rotation in degrees"),
    ("Properties", "Locked", "Lock flag where defined"),
    ("Properties", "Selected", "Desktop selection before Apply"),
    ("Properties", "Net", "Net name, e.g. = 'GND'"),
    ("Functions", "InNet('GND')", "Members of the named net"),
    (
        "Functions",
        "InComponent('J3')",
        "Owned pads of a board component",
    ),
    (
        "Functions",
        "ExistsOnLayer('Top Layer')",
        "Occupies this layer, including multi-layer pads",
    ),
    (
        "Functions",
        "AsMM(HoleDiameter)",
        "Drill size in millimeters",
    ),
    ("Functions", "AsMils(Width)", "Width in mils"),
    ("Functions", "Has(Net)", "Property is present"),
    ("Operators", " Like ", "Wildcards * and ?"),
    ("Operators", " Not ", "Negate following test"),
    ("Operators", " And ", "Both tests true"),
    ("Operators", " Or ", "Either test true"),
];

pub(super) struct Helper {
    text: String,
    mask: String,
    group: &'static str,
    selected: usize,
    feedback: String,
    cursor: Option<CCursorRange>,
    focus: bool,
}
impl Helper {
    pub(super) fn new(text: &str) -> Self {
        Self {
            text: text.into(),
            mask: String::new(),
            group: "All",
            selected: 0,
            feedback: String::new(),
            cursor: None,
            focus: true,
        }
    }
    fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        let mut close = None;
        let dialog = surface::dialog(ctx, "query helper").show(ctx, |ui| {
            let bounds = surface::title(ui, "Query Helper", surface::Size::Review);
            egui::ScrollArea::vertical()
                .max_height(bounds.y - 56.)
                .show(ui, |ui| {
                    let mut insert = None;
                    let mut edit = edit(ui, &mut self.text, 3);
                    if std::mem::take(&mut self.focus) {
                        edit.response.request_focus()
                    }
                    if edit.response.changed() {
                        self.feedback.clear()
                    }
                    if let Some(range) = edit.cursor_range {
                        self.cursor = Some(range)
                    }
                    let range = self.cursor.unwrap_or_else(|| {
                        CCursorRange::one(CCursor::new(self.text.chars().count()))
                    });
                    let selected = range.as_sorted_char_range();
                    let mut span = selected.start.0..selected.end.0;
                    let chars = self.text.chars().collect::<Vec<_>>();
                    let end = span.start.min(chars.len());
                    let start = chars[..end]
                        .iter()
                        .rposition(|c| !c.is_alphanumeric())
                        .map_or(0, |n| n + 1);
                    let prefix = chars[start..end].iter().collect::<String>().to_lowercase();
                    if !prefix.is_empty() && range.is_empty() {
                        let suggestion = KEYWORDS
                            .iter()
                            .position(|(_, k, _)| k.to_lowercase().starts_with(&prefix));
                        if let Some(i) = suggestion {
                            if ui
                                .small_button(format!("Complete · {}", KEYWORDS[i].1))
                                .clicked()
                                || edit.response.has_focus()
                                    && free::exact_key(ui, egui::Key::Enter, |m| m.is_none())
                            {
                                span.start = start;
                                insert = Some(KEYWORDS[i].1)
                            }
                            if edit.response.has_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::F1))
                            {
                                self.selected = i
                            }
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        for op in [
                            "(", ")", " = ", " <> ", " < ", " > ", " <= ", " >= ", " And ", " Or ",
                            " Not ", " Like ",
                        ] {
                            if ui.button(op.trim()).clicked() {
                                insert = Some(op)
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("category")
                            .selected_text(self.group)
                            .show_ui(ui, |ui| {
                                for g in ["All", "Objects", "Properties", "Functions", "Operators"]
                                {
                                    ui.selectable_value(&mut self.group, g, g);
                                }
                            });
                        ui.label("Mask");
                        ui.text_edit_singleline(&mut self.mask);
                    });
                    let mask = self.mask.to_lowercase();
                    egui::ScrollArea::vertical()
                        .max_height(185.)
                        .id_salt("keywords")
                        .show(ui, |ui| {
                            egui::Grid::new("keyword grid")
                                .striped(true)
                                .show(ui, |ui| {
                                    ui.strong("Name");
                                    ui.strong("Description");
                                    ui.end_row();
                                    for (i, &(group, word, desc)) in KEYWORDS.iter().enumerate() {
                                        let line = format!("{word} {desc}").to_lowercase();
                                        if (self.group != "All" && group != self.group)
                                            || (!line.contains(&mask)
                                                && !filter::like(&line, &mask))
                                        {
                                            continue;
                                        }
                                        let a = ui.selectable_label(i == self.selected, word);
                                        let b = ui.selectable_label(i == self.selected, desc);
                                        if a.clicked() || b.clicked() {
                                            self.selected = i
                                        }
                                        if a.double_clicked() || b.double_clicked() {
                                            insert = Some(word)
                                        }
                                        ui.end_row()
                                    }
                                });
                        });
                    let (_, word, desc) = KEYWORDS[self.selected];
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Insert").clicked() {
                            insert = Some(word)
                        }
                        if ui.button("Help (F1)").clicked()
                            || ui.input(|i| i.key_pressed(egui::Key::F1))
                        {
                            self.feedback = format!("{word} · {desc}")
                        }
                        if ui.button("Check Syntax").clicked() {
                            self.feedback = check(&self.text)
                                .err()
                                .unwrap_or_else(|| "Syntax OK".into())
                        }
                    });
                    if let Some(fragment) = insert {
                        let byte = |n| {
                            self.text
                                .char_indices()
                                .nth(n)
                                .map_or(self.text.len(), |(i, _)| i)
                        };
                        let from = byte(span.start);
                        let to = byte(span.end);
                        self.text.replace_range(from..to, fragment);
                        self.cursor = Some(CCursorRange::one(CCursor::new(
                            span.start + fragment.chars().count(),
                        )));
                        edit.state.cursor.set_char_range(self.cursor);
                        edit.state.store(ctx, edit.response.id);
                        edit.response.request_focus();
                        self.feedback.clear()
                    }
                    ui.label(&self.feedback);
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            match check(&self.text) {
                                Ok(()) => close = Some(true),
                                Err(e) => self.feedback = e,
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            close = Some(false)
                        }
                    });
                });
        });
        close.or_else(|| dialog.should_close().then_some(false))
    }
}
fn check(text: &str) -> Result<(), String> {
    Query::parse(text, true).map(|_| ())
}

#[derive(Default)]
pub(super) struct Builder {
    conditions: Vec<Condition>,
    anchor: Option<usize>,
    index: usize,
}
struct Condition {
    join: &'static str,
    kind: &'static str,
    value: String,
    left: usize,
    right: usize,
}
impl Default for Condition {
    fn default() -> Self {
        Self {
            join: "And",
            kind: "IsPad",
            value: String::new(),
            left: 0,
            right: 0,
        }
    }
}
impl Builder {
    fn expression(&self) -> String {
        let mut parts = vec![];
        for (i, c) in self.conditions.iter().enumerate() {
            if i != 0 {
                parts.push(c.join.to_owned())
            }
            let clause = match c.kind {
                "Expression" => c.value.clone(),
                "InNet" | "InComponent" | "OnLayer" => {
                    format!("{}({})", c.kind, filter::quoted(&c.value))
                }
                "ObjectKind" => format!("ObjectKind = {}", filter::quoted(&c.value)),
                _ => c.kind.to_owned(),
            };
            parts.push(format!(
                "{}{}{}",
                "(".repeat(c.left),
                clause,
                ")".repeat(c.right)
            ))
        }
        parts.join(" ")
    }
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.conditions.len() < 48,
                    egui::Button::new("Add Condition"),
                )
                .clicked()
            {
                self.anchor = None;
                self.index = self.conditions.len();
                self.conditions.push(Default::default())
            }
            if self.conditions.is_empty() {
                return;
            }
            let i = self.index;
            let a = self.anchor.unwrap_or(i);
            let first = i.min(a);
            let last = i.max(a);
            if ui.button("Delete").clicked() {
                self.conditions.drain(first..=last);
                self.anchor = None;
                self.index = first.saturating_sub(1);
                return;
            }
            use egui::Key::*;
            for (k, title) in [
                (ArrowUp, "Up"),
                (ArrowDown, "Down"),
                (ArrowRight, "Add ( )"),
                (ArrowLeft, "Remove ( )"),
            ] {
                if ui
                    .button(title)
                    .on_hover_text(format!("Ctrl+{k:?}"))
                    .clicked()
                    || free::exact_key(ui, k, |m| m.ctrl && !m.shift && !m.alt)
                {
                    match k {
                        ArrowUp if first > 0 => {
                            self.conditions[first - 1..=last].rotate_left(1);
                            self.index -= 1;
                            if let Some(a) = &mut self.anchor {
                                *a -= 1
                            }
                        }
                        ArrowDown if last + 1 < self.conditions.len() => {
                            self.conditions[first..=last + 1].rotate_right(1);
                            self.index += 1;
                            if let Some(a) = &mut self.anchor {
                                *a += 1
                            }
                        }
                        ArrowRight => {
                            self.conditions[first].left = (self.conditions[first].left + 1).min(30);
                            self.conditions[last].right = (self.conditions[last].right + 1).min(30)
                        }
                        ArrowLeft => {
                            self.conditions[first].left =
                                self.conditions[first].left.saturating_sub(1);
                            self.conditions[last].right =
                                self.conditions[last].right.saturating_sub(1)
                        }
                        _ => (),
                    }
                }
            }
        });
    }
    fn validate(&self) -> Result<(), String> {
        if self.conditions.iter().any(|c| {
            matches!(
                c.kind,
                "Expression" | "InNet" | "InComponent" | "OnLayer" | "ObjectKind"
            ) && c.value.trim().is_empty()
        }) {
            Err("Specify the condition value".into())
        } else {
            check(&self.expression())
        }
    }
    fn show(&mut self, ctx: &egui::Context, s: &ProjectState, library: bool) -> Option<bool> {
        let mut close = None;
        let d = surface::dialog(ctx, "query builder").show(ctx, |ui| {
            let bounds = surface::title(ui, "Query Builder", surface::Size::Review);
            ui.set_width((ctx.content_rect().width() - 64.).min(780.));
            self.toolbar(ui);
            let anchor=self.anchor.unwrap_or(self.index);
            let selected=anchor.min(self.index)..=anchor.max(self.index);
            ui.columns(2, |cols| {
                cols[0].strong("Condition Type / Operator and Value");
                egui::ScrollArea::vertical()
                    .max_height((bounds.y - 190.).min(320.))
                    .show(&mut cols[0], |ui| {
                        for (i, c) in self.conditions.iter_mut().enumerate() {
                            ui.push_id(i, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .selectable_label(selected.contains(&i), format!("{}", i + 1))
                                        .clicked()
                                    {
                                        if ui.input(|i| i.modifiers.shift) {
                                            self.anchor.get_or_insert(self.index);
                                        } else {
                                            self.anchor = None
                                        }
                                        self.index = i
                                    }
                                    if i > 0 && ui.button(c.join).clicked() {
                                        c.join = if c.join == "And" { "Or" } else { "And" }
                                    }
                                    ui.add(
                                        egui::DragValue::new(&mut c.left).range(0..=30).prefix("("),
                                    );
                                    egui::ComboBox::from_id_salt("condition")
                                        .selected_text(c.kind)
                                        .show_ui(ui, |ui| {
                                            for k in [
                                                "IsPad",
                                                "IsVia",
                                                "IsTrack",
                                                "IsComponent",
                                                "InNet",
                                                "InComponent",
                                                "OnLayer",
                                                "ObjectKind",
                                                "Locked",
                                                "Expression",
                                            ] {
                                                if (!library
                                                    || !matches!(
                                                        k,
                                                        "InNet" | "InComponent" | "IsComponent"
                                                    )) && ui
                                                        .selectable_value(&mut c.kind, k, k)
                                                        .changed()
                                                    {
                                                        self.index = i;
                                                        self.anchor = None;
                                                        c.value.clear()
                                                }
                                            }
                                        });
                                    ui.add(
                                        egui::DragValue::new(&mut c.right)
                                            .range(0..=30)
                                            .suffix(")"),
                                    );
                                });
                                if matches!(
                                    c.kind,
                                    "Expression"
                                        | "InNet"
                                        | "InComponent"
                                        | "OnLayer"
                                        | "ObjectKind"
                                ) {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut c.value)
                                                .desired_width(168.),
                                        );
                                        if c.kind != "Expression" {
                                            ui.menu_button("Value", |ui| {
                                                let options = match c.kind {
                                                    "InNet" => s
                                                        .pcb
                                                        .nets
                                                        .iter()
                                                        .map(|n| n.name.clone())
                                                        .collect(),
                                                    "InComponent" => s
                                                        .pcb
                                                        .components
                                                        .iter()
                                                        .map(|v| v.designator.clone())
                                                        .collect(),
                                                    "OnLayer" if !library => s
                                                        .pcb
                                                        .board
                                                        .layers()
                                                        .iter()
                                                        .map(|l| s.pcb.board.title(*l))
                                                        .collect(),
                                                    "OnLayer" => vec![
                                                        "Top Layer".into(),
                                                        "Bottom Layer".into(),
                                                        "Multi-Layer".into(),
                                                    ],
                                                    _ => [
                                                        "Pad", "Via", "Track", "Arc", "Fill",
                                                        "Region", "Polygon", "String", "Line",
                                                        "Hole",
                                                    ]
                                                    .map(String::from)
                                                    .to_vec(),
                                                };
                                                for name in options {
                                                    if ui.button(&name).clicked() {
                                                        c.value = name;
                                                        ui.close()
                                                    }
                                                }
                                            });
                                        }
                                    });
                                }
                                ui.separator();
                            });
                        }
                    });
                cols[1].strong("Query preview");
                egui::ScrollArea::vertical()
                    .id_salt("preview")
                    .max_height((bounds.y - 190.).min(320.))
                    .show(&mut cols[1], |ui| {
                        ui.monospace(self.expression());
                    });
            });
            let result=self.validate();
            if let Err(e) = &result {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.horizontal_wrapped(|ui| {
                ui.weak("Shift-click row numbers, then Ctrl+Right to group. Ctrl+Left removes brackets.");
                if ui
                    .add_enabled(result.is_ok(), egui::Button::new("OK"))
                    .clicked()
                {
                    close = Some(true)
                }
                if ui.button("Cancel").clicked() {
                    close = Some(false)
                }
            });
        });
        close.or_else(|| d.should_close().then_some(false))
    }
}

impl Editor {
    pub(super) fn dialogs(
        &mut self,
        ctx: &egui::Context,
        pcb: bool,
        library: bool,
        s: &ProjectState,
    ) {
        self.manager_dialog(ctx, pcb);
        if let Some(mut helper) = self.helper.take() {
            match helper.show(ctx) {
                Some(true) => self.load(helper.text),
                None => self.helper = Some(helper),
                _ => (),
            }
        }
        if let Some(mut b) = self.builder.take() {
            match b.show(ctx, s, library) {
                Some(true) => self.load(b.expression()),
                None => self.builder = Some(b),
                _ => (),
            }
        }
    }
    pub(super) fn examples(&mut self, ui: &mut egui::Ui, pcb: bool, state: &ProjectState) -> bool {
        let mut chosen = false;
        let samples: &[(&str, &str)] = if pcb {
            &[
                ("Ground routing", "IsTrack And InNet('GND')"),
                ("Ground pads and vias", "(IsPad Or IsVia) And InNet('GND')"),
                ("Top tracks", "IsTrack And OnLayer('Top Layer')"),
                ("Through-hole pads", "IsThruPin"),
                ("Custom pads", "IsCustomShapePad"),
                ("Top custom pads", "IsCustomPadShapeOnLayer('Top Layer')"),
                (
                    "Small drills",
                    "AsMM(HoleDiameter) > 0 And AsMM(HoleDiameter) < 0.5",
                ),
                ("Fabrication points", "IsFabTestpoint"),
                ("Assembly points", "IsAssyTestpoint"),
            ]
        } else {
            &[
                ("Parts", "ObjectKind = 'Part'"),
                ("Connectors", "IsPart And Designator Like 'J*'"),
                ("Wiring", "IsWire Or IsJunction"),
                ("Parameter Sets", "IsParameterSet"),
                ("Blankets", "IsBlanket"),
                ("Compile Masks", "IsCompileMask"),
                ("Named nets", "ObjectKind = 'Net Label'"),
            ]
        };
        for &(label, expr) in samples {
            if ui.button(label).on_hover_text(expr).clicked() {
                chosen = true;
                self.text = expr.into();
                ui.close();
            }
        }
        if pcb {
            ui.menu_button("On net", |ui| {
                for n in &state.pcb.nets {
                    if ui.button(&n.name).clicked() {
                        chosen = true;
                        self.text = format!("InNet('{}')", n.name.replace('\'', "''"));
                        ui.close();
                    }
                }
            });
            ui.menu_button("Component pads", |ui| {
                for c in &state.pcb.components {
                    if ui.button(&c.designator).clicked() {
                        chosen = true;
                        self.text = format!(
                            "IsPad And InComponent('{}')",
                            c.designator.replace('\'', "''")
                        );
                        ui.close();
                    }
                }
            });
        }
        if chosen {
            self.matrix = Default::default()
        }
        chosen
    }
}

#[test]
fn builder_groups_and_escapes_membership_without_implicit_apply() {
    let mut b = Builder {
        conditions: vec![
            Condition {
                left: 1,
                ..Default::default()
            },
            Condition {
                join: "Or",
                kind: "IsVia",
                right: 1,
                ..Default::default()
            },
            Condition {
                kind: "InNet",
                value: "D'Ω".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(b.expression(), "(IsPad Or IsVia) And InNet('D''Ω')");
    b.validate().unwrap();
    b.conditions[0].left = 0;
    assert!(b.validate().is_err());
    b.conditions[1].left = 1;
    b.conditions[1].right = 0;
    b.conditions[2].right = 1;
    assert_eq!(b.expression(), "IsPad Or (IsVia And InNet('D''Ω'))");
    b.validate().unwrap();
    b.conditions[2].value.clear();
    assert!(b.validate().is_err());
}
