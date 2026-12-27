//! Generate the predicate before evaluating, so the preview and transfer cannot diverge.
use super::*;
use eda_engine::filter::{Query, Row, Value, quoted};

#[derive(Clone)]
struct Criterion {
    key: &'static str,
    reference: Value,
    identity: Option<(&'static str, String)>,
    value: String,
    rule: MatchRule,
    pattern: bool,
}
#[derive(Clone)]
pub(in crate::desktop::ui) struct Criteria(Vec<Criterion>);

const GROUPS: [&str; 4] = ["Object Kind", "Design", "Object Specific", "Graphical"];
fn group(key: &str) -> usize {
    match key {
        "ObjectKind" => 0,
        "Sheet" | "Owner" => 1,
        "X" | "Y" | "Rotation" | "Mirrored" | "Locked" | "Selected" | "Layer" => 3,
        _ => 2,
    }
}

impl Criteria {
    pub(in crate::desktop::ui) fn new<'a>(
        seed: &Row,
        rows: impl Iterator<Item = &'a Row> + Clone,
    ) -> Self {
        Self(
            seed.fields
                .iter()
                .filter(|(key, _)| !key.ends_with("Id"))
                .map(|&(key, ref reference)| {
                    let id = match key {
                        "Footprint" => "FootprintId",
                        "Sheet" => "SheetId",
                        "Symbol" => "SymbolId",
                        "Net" => "NetId",
                        "Owner" => "OwnerId",
                        "Layer" => "LayerId",
                        _ => "",
                    };
                    let identity = seed
                        .get(id)
                        .filter(|&v| {
                            rows.clone().any(|r| {
                                r.get(key).is_some_and(|a| {
                                    a.edit_text().eq_ignore_ascii_case(&reference.edit_text())
                                }) && r.get(id) != Some(v)
                            })
                        })
                        .map(|v| (id, v.edit_text()));
                    Criterion {
                        key,
                        reference: reference.clone(),
                        identity,
                        value: reference.edit_text(),
                        rule: if key == "ObjectKind" {
                            MatchRule::Same
                        } else {
                            MatchRule::Any
                        },
                        pattern: false,
                    }
                })
                .collect(),
        )
    }
    pub(in crate::desktop::ui) fn show(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 3.;
        for (i, title) in GROUPS.iter().enumerate() {
            if !self.0.iter().any(|c| group(c.key) == i) {
                continue;
            }
            egui::CollapsingHeader::new(egui::RichText::new(*title).strong())
                .default_open(true)
                .show_background(true)
                .show(ui, |ui| {
                    for c in self.0.iter_mut().filter(|c| group(c.key) == i) {
                        ui.push_id(c.key, |ui| {
                            ui.horizontal(|ui| {
                                let label = if matches!(c.reference, Value::Length(_)) {
                                    format!("{} (mm)", c.key)
                                } else {
                                    c.key.to_string()
                                };
                                ui.add_sized(
                                    [132., 19.],
                                    egui::Label::new(label).halign(egui::Align::Min),
                                );
                                let width = (ui.available_width() - 157.).max(70.);
                                if matches!(c.reference, Value::Bool(_)) {
                                    ui.allocate_ui(egui::vec2(width, 19.), |ui| {
                                        let mut value = c.value == "true";
                                        if ui.checkbox(&mut value, &c.value).changed() {
                                            c.value = value.to_string()
                                        }
                                    });
                                } else {
                                    let edit = ui.add(
                                        egui::TextEdit::singleline(&mut c.value)
                                            .desired_width(width),
                                    );
                                    if edit.changed() {
                                        c.pattern = c.value.contains(['*', '?'])
                                            && c.value != c.reference.edit_text()
                                    }
                                    if let Some((key, id)) = &c.identity {
                                        edit.on_hover_text(format!("Original {key} · {id}"));
                                    }
                                }
                                ui.allocate_ui(egui::vec2(44., 19.), |ui| {
                                    if matches!(c.reference, Value::Text(_))
                                        && c.value.contains(['*', '?'])
                                    {
                                        ui.checkbox(&mut c.pattern, "* ?").on_hover_text(
                                            "Use wildcards instead of literal characters",
                                        );
                                    }
                                });
                                // Checkbox and optional wildcard cells shrink to their contents.
                                ui.add_space((ui.available_width() - 100.).max(0.));
                                egui::ComboBox::from_id_salt("comparison")
                                    .width(86.)
                                    .selected_text(c.rule.title())
                                    .show_ui(ui, |ui| {
                                        for r in
                                            [MatchRule::Any, MatchRule::Same, MatchRule::Different]
                                        {
                                            ui.selectable_value(&mut c.rule, r, r.title());
                                        }
                                    });
                            })
                        });
                    }
                });
        }
    }
    pub(in crate::desktop::ui) fn expression(&self) -> Result<String, String> {
        let mut clauses = vec![];
        for c in self.0.iter().filter(|c| c.rule != MatchRule::Any) {
            let key = c.key;
            let text = c.value.as_str();
            let clause = match &c.reference {
                Value::Text(original) => {
                    if let Some((identity, id)) = &c.identity
                        && original == text
                        && !c.pattern
                    {
                        format!("{identity} = {}", quoted(id))
                    } else {
                        format!(
                            "{key} {} {}",
                            if c.pattern { "Like" } else { "=" },
                            quoted(text)
                        )
                    }
                }
                Value::Length(_) => {
                    let t = text.trim().to_ascii_lowercase();
                    let (unit, v) =
                        if let Some(s) = t.strip_suffix("mils").or_else(|| t.strip_suffix("mil")) {
                            ("AsMils", s)
                        } else {
                            ("AsMM", t.strip_suffix("mm").unwrap_or(&t))
                        };
                    let v = v.trim();
                    eda_model::units::parse_length(v, eda_model::Unit::Millimeter)
                        .map_err(|e| format!("{key} · {e}"))?;
                    format!("{unit}({key}) = {v}")
                }
                Value::Number(_) | Value::Bool(_) => {
                    if text.trim().contains(char::is_whitespace) {
                        return Err(format!("Invalid {key}"));
                    }
                    format!("{key} = {}", text.trim())
                }
            };
            clauses.push(if c.rule == MatchRule::Different {
                let guard = if let Some((identity, _)) = &c.identity
                    && clause.starts_with(identity)
                {
                    identity
                } else {
                    key
                };
                format!("(Has({guard}) And Not ({clause}))")
            } else {
                clause
            })
        }
        let expression = if clauses.is_empty() {
            "All".into()
        } else {
            clauses.join(" And ")
        };
        Query::parse(&expression, true)?;
        Ok(expression)
    }
}

#[test]
fn selection_similarity_distinguishes_identity_from_edited_wildcards() {
    let mut a = Row::new("Part", None);
    a.text("Symbol", "x*");
    a.text("SymbolId", "abc");
    let mut b = Row::new("Part", None);
    b.text("Symbol", "x*");
    b.text("SymbolId", "def");
    let mut c = Criteria::new(&a, [&a, &b].into_iter());
    c.0[1].rule = MatchRule::Same;
    let test = |c: &Criteria, row: &Row| {
        Query::parse(&c.expression().unwrap(), true)
            .unwrap()
            .matches(row, false)
    };
    assert!(test(&c, &a));
    assert!(!test(&c, &b));
    c.0[1].value = "?*".into();
    c.0[1].pattern = true;
    assert!(test(&c, &b));
    c.0[1].rule = MatchRule::Different;
    assert!(!test(&c, &b));
    assert!(!test(&c, &Row::new("Part", None)))
}
