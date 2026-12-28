//! Project page navigation and print inclusion are independent.
use super::*;
use eda_model::Id;

pub(in crate::desktop::ui) fn source_control(ui: &mut Ui, physical: bool) -> bool {
    let mut next = physical;
    ui.strong("Data Source");
    egui::ComboBox::from_id_salt("sch_print_source")
        .width(ui.available_width())
        .selected_text(if physical {
            "[Project Physical Documents]"
        } else {
            "All SCH Documents"
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut next, false, "All SCH Documents");
            ui.selectable_value(&mut next, true, "[Project Physical Documents]");
        });
    next
}
pub(in crate::desktop::ui) fn expansions(ui: &mut Ui, p: &mut pubdoc::Expansions) {
    ui.strong("Drawings");
    ui.group(|ui|{
        ui.strong("Name Expansions");
        ui.checkbox(&mut p.designator,"Designator");
        ui.checkbox(&mut p.labels,"Net Labels").on_hover_text("Includes Power Ports");
        ui.checkbox(&mut p.terminals,"Ports and Sheet Entries");
        ui.checkbox(&mut p.sheet,"Sheet Number Parameter");
        ui.checkbox(&mut p.document,"Document Number Parameter");
        ui.small("Use physical names on these drawings only. Net Labels includes power ports. Unchecked names retain source text.");
    });
}
#[derive(Default)]
pub(super) struct Sheets {
    pub(super) tab: Option<Id>,
    names: Vec<String>,
    other: Option<Box<Self>>,
    pending: Option<Box<Self>>,
    saved: Vec<Id>,
    expansion: Option<pubdoc::Expansions>,
    ambiguous: Vec<Id>,
    current: bool,

    order: Vec<Id>,
    opening: Option<Id>,
    cursor: usize,
    range: Option<(usize, usize)>,
}

impl Sheets {
    pub(super) fn new(source: &ProjectState, profile: &pubdoc::Print) -> Self {
        let (order, names): (Vec<_>, Vec<_>) =
            pubdoc::schematic_choices(source, profile.physical.is_some())
                .unwrap_or_default()
                .into_iter()
                .unzip();
        let cursor = profile
            .sheets
            .iter()
            .find_map(|id| order.iter().position(|v| v == id))
            .unwrap_or(0);
        Self {
            order,
            names,
            cursor,
            ..Default::default()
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
    pub(super) fn needs_review(&self, selected: &[Id]) -> bool {
        self.order.is_empty()
            || selected
                .iter()
                .enumerate()
                .any(|(i, id)| !self.order.contains(id) || selected[..i].contains(id))
    }
    pub(super) fn ready(&self, selected: &[Id]) -> bool {
        self.pending.is_none() && !self.needs_review(selected)
    }
    fn retained(&self, selected: &[Id]) -> Vec<Id> {
        let mut seen = std::collections::HashSet::new();
        selected
            .iter()
            .copied()
            .filter(|id| self.order.contains(id) && seen.insert(*id))
            .collect()
    }
    pub(super) fn preview(&self, profile: &pubdoc::Print) -> (pubdoc::Print, usize) {
        let mut view = profile.clone();
        if self.needs_review(&profile.sheets) {
            return (view, 0);
        }
        if profile.physical.is_some()
            && (profile.sheets.is_empty() || self.page(&profile.sheets).is_none())
        {
            view.sheets.clone_from(&self.order);
            return (view, self.cursor);
        }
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
            self.current = false;
            self.range = None;
            *selected = if ids == self.order { vec![] } else { ids };
        }
    }
    fn switch(&mut self, s: &ProjectState, p: &mut pubdoc::Print) -> Result<()> {
        anyhow::ensure!(
            !self.needs_review(&p.sheets),
            "Review missing sheets before changing Data Source."
        );
        let physical = p.physical.is_none();
        let next = if let Some(saved) = self.other.take() {
            *saved
        } else {
            let rows = eda_engine::numbering::rows(
                &eda_engine::numbering::load(&s.manifest, &s.schematic)?,
                &s.manifest,
                &s.schematic,
                true,
            )?;
            let mut first = Self::new(
                s,
                &pubdoc::Print {
                    physical: physical.then(pubdoc::Expansions::default),
                    ..Default::default()
                },
            );
            first.expansion = physical.then(pubdoc::Expansions::default);
            if let Some(id) = self.opening {
                if physical {
                    let matches: Vec<_> = rows
                        .iter()
                        .filter(|r| r.sheet == id && self.tab.is_none_or(|t| r.tab == Some(t)))
                        .map(|r| r.id)
                        .collect();
                    if let [key] = matches.as_slice() {
                        first.open(*key)
                    } else {
                        first.ambiguous = matches;
                    }
                } else if let Some(r) = rows.iter().find(|r| r.id == id) {
                    first.open(r.sheet)
                }
                if self.current
                    && let Some(id) = first.opening
                {
                    first.current = true;
                    first.saved = vec![id];
                }
            }
            first
        };
        if self.current
            && physical
            && !next.ambiguous.is_empty()
            && next.opening.is_none()
            && next.saved.is_empty()
        {
            self.pending = Some(Box::new(next));
            return Ok(());
        }
        self.activate(next, p);
        Ok(())
    }
    fn choose_current(&mut self, id: Id, p: &mut pubdoc::Print) {
        if let Some(mut next) = self.pending.take() {
            next.open(id);
            next.saved = vec![id];
            next.current = true;
            self.activate(*next, p);
        }
    }
    fn activate(&mut self, mut next: Self, p: &mut pubdoc::Print) {
        self.saved = std::mem::take(&mut p.sheets);
        self.expansion = p.physical;
        p.sheets = std::mem::take(&mut next.saved);
        p.physical = next.expansion;
        let old = std::mem::replace(self, next);
        self.other = Some(Box::new(old));
    }
    pub(super) fn controls(&mut self, ui: &mut Ui, s: &ProjectState, p: &mut pubdoc::Print) {
        if self.needs_review(&p.sheets) {
            ui.strong("Data Source");
            ui.label(if p.physical.is_some() {
                "[Project Physical Documents]"
            } else {
                "All SCH Documents"
            });
            if self.order.is_empty() {
                ui.colored_label(
                    Color32::YELLOW,
                    "No sheets available. Check the project and reload.",
                );
                return;
            }
            let live = self.retained(&p.sheets);
            ui.colored_label(
                Color32::YELLOW,
                format!(
                    "Missing or repeated sheets in saved selection. {} of {} still available.",
                    live.len(),
                    p.sheets.len()
                ),
            );
            ui.label("Review the selection before changing source or publishing.");
            if !live.is_empty() && ui.button("Keep only available sheets").clicked() {
                p.sheets = live;
            }
            if ui.button("Replace selection with All Pages").clicked() {
                p.sheets.clear();
            }
            ui.label("Or replace with one sheet");
            for (i, name) in self.names.iter().enumerate() {
                if ui.button(name).clicked() {
                    self.cursor = i;
                    p.sheets = vec![self.order[i]];
                }
            }
            return;
        }
        if self.pending.is_none()
            && source_control(ui, p.physical.is_some()) != p.physical.is_some()
            && let Err(e) = self.switch(s, p)
        {
            ui.colored_label(Color32::LIGHT_RED, e.to_string());
        }
        if let Some(next) = &self.pending {
            ui.strong("Choose an occurrence for Current Page");
            ui.label("The logical page is still selected.");
            let mut choice = None;
            for id in &next.ambiguous {
                if let Some(i) = next.order.iter().position(|v| v == id)
                    && ui.button(&next.names[i]).clicked()
                {
                    choice = Some(*id);
                }
            }
            if ui.button("Keep logical page").clicked() {
                self.pending = None;
            }
            if let Some(id) = choice {
                self.choose_current(id, p);
            }
            return;
        }
        let selected = &mut p.sheets;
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
                self.current = false;
                self.range = None;
            }
            if !self.ambiguous.is_empty() {
                ui.menu_button("Current Page…", |ui| {
                    for id in self.ambiguous.clone() {
                        if let Some(i) = self.order.iter().position(|v| *v == id)
                            && ui.button(&self.names[i]).clicked()
                        {
                            self.open(id);
                            self.current = true;
                            self.range = None;
                            *selected = vec![id];
                            ui.close();
                        }
                    }
                });
            } else if let Some(id) = self.opening
                && ui
                    .selectable_label(self.current && selected == &[id], "Current Page")
                    .on_hover_text("The sheet where you opened Print")
                    .clicked()
            {
                self.range = None;
                self.current = true;
                *selected = vec![id];
                self.open(id);
            }
            if ui
                .selectable_label(self.range.is_some(), "Pages From")
                .clicked()
            {
                self.current = false;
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
            let name = self.names[i].clone();
            ui.horizontal(|ui| {
                let mut on = selected.is_empty() || selected.contains(&id);
                if ui
                    .add_enabled(
                        !(on && (n == 1 || selected.len() == 1)),
                        egui::Checkbox::without_text(&mut on),
                    )
                    .on_hover_text(format!("Include {} in output", name))
                    .on_disabled_hover_text("Select another sheet first")
                    .changed()
                {
                    self.include(selected, id, on);
                }
                ui.selectable_value(&mut self.cursor, i, format!("{}   {}", i + 1, name));
            });
        }
        let count = if selected.is_empty() {
            n
        } else {
            selected.len()
        };
        ui.label(format!("{count} of {n} sheets in output"));
        if let Some(ex) = &mut p.physical {
            expansions(ui, ex)
        }
    }
    pub(super) fn pager(&mut self, ui: &mut Ui, selected: &[Id]) {
        let n = self.order.len();
        if self.needs_review(selected) {
            ui.colored_label(
                Color32::YELLOW,
                "Preview unavailable until sheet selection is reviewed.",
            );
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
    fn missing_saved_sheets_block_preview_and_mode_switch_until_reviewed() {
        let s = crate::desktop::ui::hierarchy::controller::build();
        for physical in [false, true] {
            let mut print = pubdoc::Print {
                physical: physical.then(pubdoc::Expansions::default),
                ..Default::default()
            };
            let gone = Id::new_v4();
            let choices = pubdoc::schematic_choices(&s, physical).unwrap();
            let retained = vec![choices[1].0, choices[0].0];
            for selected in [vec![gone], vec![gone, retained[0], retained[1]]] {
                print.sheets.clone_from(&selected);
                let mut pages = Sheets::new(&s, &print);
                assert!(!pages.ready(&print.sheets));
                assert_eq!(pages.preview(&print).0.sheets, selected);
                assert!(pages.switch(&s, &mut print).is_err());
                assert_eq!(print.sheets, selected);
                let live = pages.retained(&selected);
                if live.is_empty() {
                    print.sheets = vec![retained[1]];
                } else {
                    assert_eq!(live, retained);
                    print.sheets = live;
                }
                let recovered = print.clone();
                assert!(pages.ready(&print.sheets));
                pages.switch(&s, &mut print).unwrap();
                pages.switch(&s, &mut print).unwrap();
                assert_eq!(print, recovered);
            }
        }
    }
    #[test]
    fn source_switch_remembers_original_occurrence_and_independent_inclusion() {
        let s = crate::desktop::ui::hierarchy::controller::build();
        let n = eda_engine::numbering::load(&s.manifest, &s.schematic).unwrap();
        let rows = eda_engine::numbering::rows(&n, &s.manifest, &s.schematic, true).unwrap();
        let right = rows.iter().rev().find(|r| r.level == 2).unwrap();
        let mut print = pubdoc::Print::default();
        let mut pages = Sheets::new(&s, &print);
        pages.open(right.sheet);
        pages.tab = right.tab;
        pages.switch(&s, &mut print).unwrap();
        assert_eq!(pages.opening, Some(right.id));
        assert!(print.sheets.is_empty());
        print.sheets = vec![right.id];
        pages.cursor = 0;
        pages.switch(&s, &mut print).unwrap();
        assert!(print.physical.is_none() && print.sheets.is_empty());
        assert_eq!(pages.opening, Some(right.sheet));
        pages.switch(&s, &mut print).unwrap();
        assert_eq!(pages.opening, Some(right.id));
        assert_eq!(pages.cursor, 0);
        assert_eq!(print.sheets, vec![right.id]);
        let mut print = pubdoc::Print::default();
        let mut shared = Sheets::new(&s, &print);
        shared.open(right.sheet);
        shared.switch(&s, &mut print).unwrap();
        assert!(shared.opening.is_none());
        assert_eq!(shared.ambiguous.len(), 8);
        let mut print = pubdoc::Print {
            sheets: vec![right.sheet],
            ..Default::default()
        };
        let mut current = Sheets::new(&s, &print);
        current.open(right.sheet);
        current.current = true;
        current.switch(&s, &mut print).unwrap();
        assert!(current.pending.is_some() && print.physical.is_none());
        assert_eq!(print.sheets, [right.sheet]);
        current.choose_current(right.id, &mut print);
        assert_eq!(print.sheets, [right.id]);
        assert!(current.pending.is_none() && print.physical.is_some());
        assert_eq!(current.opening, Some(right.id));
    }
    #[test]
    fn browsing_does_not_edit_or_reorder_output() {
        let mut s = Sheets {
            order: (0..4).map(|_| Id::new_v4()).collect(),
            opening: None,
            cursor: 0,
            range: None,
            ..Default::default()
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
