//! Project page navigation and print inclusion are independent.
use super::*;
use eda_model::Id;

pub(super) struct Sheets {
    order: Vec<Id>,
    opening: Option<Id>,
    cursor: usize,
    range: Option<(usize, usize)>,
}

impl Sheets {
    pub(super) fn new(source: &ProjectState, profile: &pubdoc::Print) -> Self {
        let mut sheets = source.schematic.sheets.iter().collect::<Vec<_>>();
        sheets.sort_by_key(|sh| sh.file.is_some());
        let order: Vec<_> = sheets.iter().map(|sh| sh.id).collect();
        let cursor = order
            .iter()
            .position(|id| Some(id) == profile.sheets.first())
            .unwrap_or(0);
        Self {
            order,
            opening: None,
            cursor,
            range: None,
        }
    }
    pub(super) fn open(&mut self, id: Id) {
        if let Some(index) = self.order.iter().position(|v| *v == id) {
            self.opening = Some(id);
            self.cursor = index;
        }
    }
    fn page(&self, selected: &[Id]) -> Option<usize> {
        let id = self.order.get(self.cursor)?;
        if selected.is_empty() {
            Some(self.cursor)
        } else {
            selected.iter().position(|v| v == id)
        }
    }
    pub(super) fn preview(&self, profile: &pubdoc::Print) -> (pubdoc::Print, usize) {
        let mut view = profile.clone();
        if let Some(index) = self.page(&profile.sheets) {
            (view, index)
        } else {
            // Browsing an excluded sheet must never change the output range.
            view.sheets.clear();
            (view, self.cursor)
        }
    }
    fn include(&mut self, selected: &mut Vec<Id>, target: Id, checked: bool) {
        let ids: Vec<_> = self
            .order
            .iter()
            .copied()
            .filter(|v| {
                if *v == target {
                    checked
                } else {
                    selected.is_empty() || selected.contains(v)
                }
            })
            .collect();
        if !ids.is_empty() {
            self.range = None;
            *selected = if ids == self.order { vec![] } else { ids };
        }
    }
    pub(super) fn controls(&mut self, ui: &mut Ui, s: &ProjectState, selected: &mut Vec<Id>) {
        let n = self.order.len();
        if n == 0 {
            return;
        }
        ui.strong("Print Range");
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.range.is_none() && selected.is_empty(), "All Pages")
                .clicked()
            {
                selected.clear();
                self.range = None;
            }
            if let Some(id) = self.opening
                && ui
                    .selectable_label(self.range.is_none() && selected == &[id], "Current Page")
                    .on_hover_text("The sheet where you opened Print")
                    .clicked()
            {
                self.range = None;
                *selected = vec![id];
                self.open(id);
            }
            if ui
                .selectable_label(self.range.is_some(), "Pages From")
                .clicked()
            {
                self.range = Some((1, n));
            }
        });
        let mut endpoints = self.range.unwrap_or((1, n));
        ui.add_enabled_ui(self.range.is_some(), |ui| {
            ui.horizontal(|ui| {
                ui.add(DragValue::new(&mut endpoints.0).range(1..=n));
                ui.label("to");
                endpoints.1 = endpoints.1.max(endpoints.0);
                ui.add(DragValue::new(&mut endpoints.1).range(endpoints.0..=n));
            });
        });
        if let Some((a, b)) = &mut self.range {
            (*a, *b) = endpoints;
            let range = &self.order[*a - 1..*b];
            if selected != range {
                *selected = range.to_vec();
            }
        }
        ui.separator();
        ui.label("Click a name to preview. Check to print.");
        for i in 0..n {
            let id = self.order[i];
            let Some(sheet) = s.schematic.sheets.iter().find(|sh| sh.id == id) else {
                continue;
            };
            ui.horizontal(|ui| {
                let mut on = selected.is_empty() || selected.contains(&id);
                if ui
                    .add_enabled(
                        !(on && (n == 1 || selected.len() == 1)),
                        egui::Checkbox::without_text(&mut on),
                    )
                    .on_hover_text(format!("Include {} in output", sheet.name))
                    .on_disabled_hover_text("Select another sheet first")
                    .changed()
                {
                    self.include(selected, id, on);
                }
                ui.selectable_value(&mut self.cursor, i, format!("{}   {}", i + 1, sheet.name));
            });
        }
        let count = if selected.is_empty() {
            n
        } else {
            selected.len()
        };
        ui.label(format!("{count} of {n} sheets in output"));
    }
    pub(super) fn pager(&mut self, ui: &mut Ui, selected: &[Id]) {
        let n = self.order.len();
        if n == 0 {
            return;
        }
        let mut next = self.cursor;
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - 152.) * 0.5).max(0.));
                if ui
                    .add_enabled(
                        self.cursor > 0,
                        egui::Button::new("‹").min_size(Vec2::splat(23.)),
                    )
                    .on_hover_text("Previous sheet")
                    .clicked()
                {
                    next -= 1;
                }
                ui.label(format!("Page {} of {n}", self.cursor + 1));
                if ui
                    .add_enabled(
                        self.cursor + 1 < n,
                        egui::Button::new("›").min_size(Vec2::splat(23.)),
                    )
                    .on_hover_text("Next sheet")
                    .clicked()
                {
                    next += 1;
                }
            });
            match self.page(selected) {
                None => {
                    ui.colored_label(Color32::YELLOW, "Preview only · excluded from output");
                }
                Some(i) => {
                    ui.label(format!(
                        "Output page {} of {}",
                        i + 1,
                        if selected.is_empty() {
                            n
                        } else {
                            selected.len()
                        }
                    ));
                }
            }
        });
        if self.cursor != next {
            self.cursor = next;
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browsing_does_not_edit_or_reorder_output() {
        let mut s = Sheets {
            order: (0..4).map(|_| Id::new_v4()).collect(),
            opening: None,
            cursor: 0,
            range: None,
        };
        s.open(s.order[1]);
        let mut profile = pubdoc::Print {
            sheets: vec![s.order[3], s.order[1]],
            ..Default::default()
        };
        let original = profile.clone();
        assert_eq!(s.preview(&profile).1, 1);
        s.cursor = 2;
        let (view, i) = s.preview(&profile);
        assert!(view.sheets.is_empty());
        assert_eq!(i, 2);
        assert_eq!(profile, original);
        assert_eq!(s.opening, Some(s.order[1]));
        s.include(&mut profile.sheets, s.order[2], true);
        assert_eq!(profile.sheets, &s.order[1..]);
        s.include(&mut profile.sheets, s.order[1], false);
        assert_eq!(s.preview(&profile).1, 0);
        assert_eq!(s.cursor, 2);
    }
}
