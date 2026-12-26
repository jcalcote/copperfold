//! Import history has no waiver, No ERC, fix, or validation actions.
use super::super::import_wizard::record::{self, Row};
use super::*;
use std::{io::Write, path::Path};

#[derive(Default)]
pub(super) struct History {
    pub(super) active: bool,
    pub(super) loaded: bool,
    cleared: bool,
    error: String,
    source: Vec<Row>,
    live: Vec<Row>,
    revision: Option<ProjectRevision>,
    selected: Option<usize>,
    group: bool,
    sort: usize,
    reverse: bool,
    reveal: bool,
    search: String,
}

fn export(path: &Path, rows: impl Iterator<Item = String>) -> anyhow::Result<()> {
    if path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        anyhow::bail!("Destination already exists · choose a new name");
    }
    eda_engine::release::available(path)?;
    let mut file = std::fs::File::create_new(path)?;
    writeln!(file, "Class\tDocument\tTarget\tMessage")?;
    for line in rows {
        writeln!(file, "{line}")?;
    }
    file.sync_all()?;
    Ok(())
}

impl History {
    fn load(&mut self, path: &Path, m: &eda_model::Manifest) {
        self.source.clear();
        self.search.clear();
        self.error.clear();
        self.cleared = false;
        self.loaded = true;
        match record::read(path, m) {
            Ok(rows) => self.source = rows,
            Err(e) => self.error = format!("History unavailable · {e:#}"),
        }
        self.selected = None;
        self.reveal = true;
    }
    fn rows(&self) -> impl Iterator<Item = &Row> {
        self.live
            .iter()
            .chain(self.source.iter().filter(|_| !self.cleared))
    }
    fn order(&self) -> Vec<usize> {
        let rows = self.rows().collect::<Vec<_>>();
        let query = self.search.to_lowercase();
        let mut ids = (0..rows.len())
            .filter(|&i| query.is_empty() || rows[i].line().to_lowercase().contains(&query))
            .collect::<Vec<_>>();
        ids.sort_by(|&a, &b| {
            let x = rows[a];
            let y = rows[b];
            let group = if self.group {
                x.document.cmp(&y.document)
            } else {
                std::cmp::Ordering::Equal
            };
            let cmp = match self.sort {
                1 => x.class.cmp(&y.class),
                2 => x.document.cmp(&y.document),
                3 => x.summary().cmp(y.summary()),
                _ => a.cmp(&b),
            };
            group.then(if self.reverse { cmp.reverse() } else { cmp })
        });
        ids
    }
    pub(super) fn step(&mut self, step: MessageStep) {
        self.selected = step.index(&self.order(), self.selected);
        self.reveal = true;
    }
}

impl DesktopApp {
    pub(in crate::desktop::ui) fn show_import_results(&mut self) {
        self.diagnostics.history.active = true;
        self.diagnostics.history.loaded = false;
        self.free
            .docks
            .load_layouts(self.preferences.panels.autosave);
        self.free.docks.reveal_import();
    }

    pub(super) fn import_history(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.state.as_ref() else {
            ui.label("Loading project…");
            return;
        };
        let path = &self.client.record.manifest_path;
        let h = &mut self.diagnostics.history;
        if !h.loaded {
            h.load(path, &s.manifest);
        }
        if self.revision.is_none() || h.revision != self.revision {
            h.revision = self.revision;
            let full = self.documents.full_schematic.as_ref().map(|sch| {
                let mut all = s.clone();
                all.schematic = sch.clone();
                all
            });
            let previous = h.live.len();
            h.live = eda_engine::eco::unplaced_terminals(full.as_ref().unwrap_or(s))
                .into_iter()
                .map(|(id, text)| Row {
                    class: "Error".into(),
                    document: "Live schematic".into(),
                    target: Some(id),
                    text,
                })
                .collect();
            if previous != h.live.len() {
                h.selected = None;
                h.reveal = true;
            }
        }
        let mut restore = false;
        let mut write = false;
        let mut copy = false;
        let compact = ui.available_width() < 810.;
        ui.horizontal_wrapped(|ui| {
            if !compact {
                ui.strong("Messages");
            }
            for check in [Check::Erc, Check::Drc] {
                if ui.selectable_label(false, check.name()).clicked() {
                    h.active = false;
                    self.diagnostics.active = check;
                    self.diagnostics.eco_active = false;
                }
            }
            if self.diagnostics.eco_revision.is_some()
                && ui.selectable_label(false, "ECO").clicked()
            {
                h.active = false;
                self.diagnostics.eco_active = true;
            }
            ui.selectable_label(true, "Import")
                .on_hover_text("Import-time history and current unmapped terminals");
            ui.add(
                egui::TextEdit::singleline(&mut h.search)
                    .hint_text("Filter")
                    .desired_width(90.),
            );
            let mut controls = |ui: &mut egui::Ui| {
                if ui.checkbox(&mut h.group, "Group by document").changed() {
                    h.reveal = true;
                }
                copy = ui.button("Copy").clicked();
                if ui
                    .button("Clear")
                    .on_hover_text("Hide history only. Live mapping errors remain.")
                    .clicked()
                {
                    h.cleared = true;
                    h.search.clear();
                    h.selected = None;
                }
                restore = ui
                    .button("Restore")
                    .on_hover_text("Read the saved import report again")
                    .clicked();
                write = ui
                    .button("Export…")
                    .on_hover_text("Save visible results to a new file")
                    .clicked();
                ui.small(format!(
                    "{} live · {} at import",
                    h.live.len(),
                    h.source.len()
                ));
            };
            if compact {
                ui.menu_button("Messages…", controls);
            } else {
                controls(ui);
            }
        });
        if restore {
            h.load(path, &s.manifest);
        }
        if !h.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &h.error);
        }
        if h.cleared {
            ui.label("Import history hidden. Use Restore to read it again.");
        }
        let mut order = h.order();
        if order.is_empty() {
            if !h.cleared && h.error.is_empty() {
                ui.label("No matching rows. Change the filter.");
            }
            return;
        }
        if h.selected.is_none_or(|id| !order.contains(&id)) {
            h.selected = order.first().copied();
            h.reveal = true;
        }
        if write
            && let Some(dest) = rfd::FileDialog::new()
                .set_file_name("Import messages.txt")
                .save_file()
        {
            let rows = h.rows().collect::<Vec<_>>();
            self.status = match export(&dest, order.iter().map(|&i| rows[i].line())) {
                Ok(()) => format!("Exported {}", dest.display()),
                Err(e) => format!("Export failed · {e:#}. Choose a new file."),
            };
        }
        let width = ui.available_width();
        let doc = (width * 0.25).clamp(65., 230.);
        let class = 70.;
        let summary = (width - doc - class - 54.).max(64.);
        let widths = [class, doc, summary];
        ui.horizontal(|ui| {
            for (i, name) in ["Class", "Document", "Summary"].iter().enumerate() {
                let title = if h.sort == i + 1 {
                    format!("{name} {}", if h.reverse { "(Z-A)" } else { "(A-Z)" })
                } else {
                    name.to_string()
                };
                if ui
                    .add_sized(
                        [widths[i], 17.],
                        egui::Button::new(title).right_text("").frame(false),
                    )
                    .clicked()
                {
                    h.reverse = h.sort == i + 1 && !h.reverse;
                    h.sort = i + 1;
                    order = h.order();
                    h.reveal = true;
                }
            }
        });
        let rows = h.live.iter().chain(&h.source).collect::<Vec<_>>();
        let mut jump = None;
        let height = 19.;
        let available = ui.available_height();
        let mut area = egui::ScrollArea::vertical()
            .id_salt("import-results")
            .auto_shrink([false, false])
            .min_scrolled_height(height)
            .max_height((available * 0.48).min(available - 38.).max(height));
        if std::mem::take(&mut h.reveal)
            && let Some(i) = order.iter().position(|i| Some(*i) == h.selected)
        {
            area = area.vertical_scroll_offset(i as f32 * (height + ui.spacing().item_spacing.y));
        }
        area.show_rows(ui, height, order.len(), |ui, range| {
            for idx in range {
                let id = order[idx];
                let row = rows[id];
                let selected = h.selected == Some(id);
                let color = match row.class.as_str() {
                    "Error" => ui.visuals().error_fg_color,
                    "Warning" => ui.visuals().warn_fg_color,
                    _ => ui.visuals().text_color(),
                };
                let label = if h.group && idx > 0 && rows[order[idx - 1]].document == row.document {
                    "…"
                } else {
                    &row.document
                };
                ui.horizontal(|ui| {
                    for (i, text) in [row.class.as_str(), label, row.summary()]
                        .into_iter()
                        .enumerate()
                    {
                        let text = egui::RichText::new(text).color(if i == 0 {
                            color
                        } else {
                            ui.visuals().text_color()
                        });
                        let r = ui.add_sized(
                            [widths[i], height],
                            egui::Button::selectable(selected, text)
                                .right_text("")
                                .truncate(),
                        );
                        if r.clicked() || r.gained_focus() {
                            h.selected = Some(id);
                        }
                        if r.double_clicked() {
                            jump = Some((id < h.live.len(), row.target));
                        }
                    }
                });
            }
        });
        if let Some(id) = h.selected {
            let row = rows[id];
            if copy {
                ui.ctx().copy_text(row.line());
            }
            let context = if id < h.live.len() {
                "Live"
            } else {
                "At import"
            };
            egui::ScrollArea::vertical()
                .id_salt("import-details")
                .min_scrolled_height(16.)
                .max_height(ui.available_height().max(16.))
                .show(ui, |ui| {
                    ui.label(format!(
                        "{context} · {} · {} · {}",
                        row.class,
                        row.document,
                        row.summary()
                    ));
                    ui.small(if row.target.is_some() {
                        "Double-click to locate the surviving native object."
                    } else {
                        "Source only · no unique native target."
                    });
                });
        }
        if let Some((live, target)) = jump {
            let location = target.and_then(|id| {
                if live {
                    let sch = self
                        .documents
                        .full_schematic
                        .as_ref()
                        .unwrap_or(&s.schematic);
                    eda_engine::channels::locate(sch, id).map(|(c, channel, _)| {
                        (self.tab_for_object(c.id), c.id, c.position, channel)
                    })
                } else {
                    object_position(s, Tab::Pcb, id).map(|p| (Tab::Pcb, id, p, None))
                }
            });
            if let Some((tab, id, position, channel)) = location {
                self.select_tab(tab);
                if self.tab == tab && !self.flow.editing() {
                    self.reset_editor_interaction();
                    if live {
                        self.documents.hierarchy.compiled = channel;
                    }
                    self.selection.replace(Some(id));
                    self.focused = Some((tab, position));
                }
            } else {
                self.status =
                    "Source only or native target unavailable. Review import details.".into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn summary_order_ignores_the_hidden_document_prefix() {
        let row = |document: &str, message: &str| Row {
            class: "Warning".into(),
            document: document.into(),
            target: None,
            text: format!("{document} · {message}"),
        };
        let mut h = History {
            sort: 3,
            selected: Some(0),
            source: vec![row("Alpha", "Zener"), row("Zulu", "Anode")],
            ..Default::default()
        };
        assert_eq!(h.order(), vec![1, 0]);
        h.reverse = true;
        assert_eq!(h.order(), vec![0, 1]);
        assert_eq!(h.selected, Some(0));
    }

    #[test]
    fn sorted_history_uses_identity_and_clear_retains_live_rows() -> anyhow::Result<()> {
        let row = |text: &str| Row {
            class: "Warning".into(),
            document: "PCB".into(),
            text: text.into(),
            target: None,
        };
        let mut h = History {
            live: vec![row("Live")],
            source: vec![row("Z"), row("A")],
            sort: 3,
            selected: Some(1),
            ..Default::default()
        };
        assert_eq!(h.order(), vec![2, 0, 1]);
        assert_eq!(h.selected, Some(1));
        h.cleared = true;
        assert_eq!(h.order(), vec![0]);
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("Copy.txt");
        export(&file, h.rows().map(Row::line))?;
        assert!(
            export(&file, std::iter::empty())
                .unwrap_err()
                .to_string()
                .contains("already exists")
        );
        assert!(std::fs::read_to_string(&file)?.contains("Live"));
        Ok(())
    }
}
