use super::*;
use eda_engine::generic::evidence::{self, Evidence, Proposal};

struct Preview {
    draft: Spec,
    mil: bool,
    result: anyhow::Result<Proposal>,
}

#[derive(Default)]
pub(super) struct Import {
    data: Evidence,
    page: String,
    preview: Option<Preview>,
    stale: bool,
}

impl Import {
    fn invalidate(&mut self) {
        self.stale |= self.preview.take().is_some();
    }

    // Browser::edit resets the import on a new target. Check the whole
    // draft here even when the evidence section is collapsed.
    pub(super) fn show(&mut self, ui: &mut egui::Ui, spec: &mut Spec, mil: bool) {
        if self
            .preview
            .as_ref()
            .is_some_and(|p| p.draft != *spec || p.mil != mil)
        {
            self.invalidate();
        }
        if spec.physical.is_some() {
            ui.collapsing("Review datasheet dimensions", |ui| {
                self.contents(ui, spec, mil)
            });
        }
    }

    fn contents(&mut self, ui: &mut egui::Ui, spec: &mut Spec, mil: bool) {
        let e = &mut self.data;
        if e.unit.is_empty() {
            e.unit = "mm".into();
            self.page = "1".into();
        }
        let old = e.clone();
        let mut focus = None;
        ui.group(|ui| {
            egui::Grid::new("drawing_source").show(ui, |ui| {
                for (name, v, required) in [
                    ("Document", &mut e.document, true),
                    ("Revision", &mut e.revision, false),
                    ("Drawing", &mut e.drawing, true),
                ] {
                    ui.label(name);
                    let hint = if required { "Required" } else { "Optional" };
                    let response =
                        ui.add_sized([282., 20.], egui::TextEdit::singleline(v).hint_text(hint));
                    if (required && v.trim().is_empty())
                        || v.len() > 256
                        || v.contains(char::is_control)
                    {
                        focus.get_or_insert(response);
                    }
                    ui.end_row();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Page");
                let page = ui.add(egui::TextEdit::singleline(&mut self.page).desired_width(61.));
                e.page = self.page.trim().parse().unwrap_or_default();
                if !(1..=evidence::MAX_PAGE).contains(&e.page) {
                    focus.get_or_insert(page);
                }
                ui.label("Units");
                for unit in ["mm", "µm", "mil", "in"] {
                    ui.selectable_value(&mut e.unit, unit.into(), unit);
                }
            });
        });
        ui.label("Paste one field = nominal, nominal ± tolerance or min nominal max per line. Use - for a missing cell. Separate triples with spaces, pipes or tabs.");
        ui.small(format!(
            "Fields · {}",
            evidence::keys(spec).unwrap_or_default().join(", ")
        ));
        let table = egui::ScrollArea::vertical()
            .id_salt("mapped rows")
            .max_height(132.)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut e.table)
                        .desired_rows(4)
                        .desired_width(430.)
                        .hint_text("height = 12.5 ± 0.5\npitch = 4.9 5 5.1"),
                )
            })
            .inner;
        if old != *e {
            self.invalidate();
        }
        let mut discard = false;
        ui.horizontal(|ui| {
            if ui.button("Preview dimensions").clicked() {
                let result = evidence::propose(spec, &self.data);
                if let Err(err) = &result {
                    if let Some(row) = err.downcast_ref::<evidence::Row>() {
                        select_row(ui, table.id, &self.data.table, row.0);
                    }
                    let target = focus.as_ref().unwrap_or(&table);
                    target.request_focus();
                    target.scroll_to_me(None);
                }
                self.preview = Some(Preview {
                    draft: spec.clone(),
                    mil,
                    result,
                });
                self.stale = false;
            }
            discard = ui.button("Discard").clicked();
        });
        if discard {
            *self = Default::default();
            return;
        }
        if self.stale {
            ui.colored_label(
                Color32::ORANGE,
                "Draft or input changed. Preview dimensions again.",
            );
        }
        if let Some(preview) = &self.preview {
            match &preview.result {
                Err(err) => {
                    ui.colored_label(Color32::LIGHT_RED, format!("{err:#}"));
                }
                Ok(proposal) => {
                    ui.strong("Before and after · minimum / nominal / maximum (µm)");
                    for row in &proposal.changes {
                        ui.label(row);
                    }
                    if !proposal.unchanged.is_empty() {
                        ui.colored_label(
                            Color32::ORANGE,
                            format!("Retained from draft · {}", proposal.unchanged.join(", ")),
                        );
                    }
                    ui.label("Replaces listed limits and clears review and ordering. Check unconfirmed rows against the drawing. Editing a mapped value detaches its source.");
                    if ui.button("Use in draft").clicked() {
                        *spec = proposal.spec.clone();
                        *self = Default::default();
                    }
                }
            }
        }
    }
}

fn select_row(ui: &egui::Ui, id: egui::Id, text: &str, row: usize) {
    use egui::text::{CCursor, CCursorRange};
    let mut lines = text.split_inclusive('\n');
    let start = lines
        .by_ref()
        .take(row - 1)
        .map(|line| line.chars().count())
        .sum::<usize>();
    let end = start
        + lines
            .next()
            .unwrap_or_default()
            .trim_end_matches(['\r', '\n'])
            .chars()
            .count();
    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(start),
        CCursor::new(end),
    )));
    state.store(ui.ctx(), id);
}
