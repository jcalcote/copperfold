use super::*;
use eda_engine::kicad_project::{LayerMapping, MappingRow, remap_layers};
use eda_model::Layer;

#[derive(Default)]
pub(super) struct Editor {
    pub source: Option<Arc<Preview>>,
    pub pending: Option<JoinHandle<Result<Preview>>>,
    pub choosing: bool,
    pub refocus: bool,
    pub accepted: bool,
    selected: usize,
}

fn key(row: &MappingRow) -> String {
    row.key.map(|k| k.to_string()).unwrap_or_else(|| "–".into())
}

fn target(row: &MappingRow) -> &str {
    if row.destination.is_empty() {
        "Unmapped"
    } else {
        &row.destination
    }
}

pub(super) fn append_log(lines: &mut Vec<String>, map: &LayerMapping) {
    if map.rows.is_empty() {
        return;
    }
    lines.push("Current Board Layer Mapping".into());
    for row in &map.rows {
        lines.push(format!("{} · {} to {}", key(row), row.label(), target(row)));
        if !row.artwork.is_empty() {
            lines.push(row.artwork.clone());
        }
    }
    lines.extend(map.locks.iter().cloned());
    lines.push("Physical stack · top to bottom".into());
    lines.extend(map.stack.iter().cloned());
}

pub(super) fn changes(ui: &mut egui::Ui, map: &LayerMapping) {
    ui.strong("Changed artwork · physical stack unchanged");
    for row in map.rows.iter().filter(|r| r.target != r.copper) {
        ui.label(format!(
            "{} to {} · {}",
            row.name, row.destination, row.artwork
        ));
    }
    for line in &map.stack {
        ui.label(line);
    }
}

fn row_ui(
    ui: &mut egui::Ui,
    columns: [String; 3],
    selected: bool,
    warning: bool,
    header: bool,
) -> egui::Response {
    let width = ui.available_width();
    let key = width.min(74.);
    let source = (width - key) * 0.54;
    let widths = [key, source, width - key - source];
    let font = if header {
        egui::TextStyle::Button
    } else {
        egui::TextStyle::Body
    }
    .resolve(ui.style());
    let selection = ui.visuals().selection;
    let cells = std::array::from_fn::<_, 3, _>(|i| {
        let color = if selected && i > 0 {
            selection.stroke.color
        } else if i == 2 && warning {
            ui.visuals().warn_fg_color
        } else if header {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().text_color()
        };
        ui.painter().layout(
            columns[i].clone(),
            font.clone(),
            color,
            (widths[i] - 10.).max(1.),
        )
    });
    let height = cells.iter().map(|c| c.size().y + 6.).fold(22., f32::max);
    let (rect, r) = ui.allocate_exact_size(
        egui::vec2(width, height),
        if header {
            egui::Sense::hover()
        } else {
            egui::Sense::click()
        },
    );
    let paint = ui.painter();
    let mut pair = rect;
    pair.min.x += key;
    if header {
        paint.rect_filled(rect, 0., ui.visuals().widgets.inactive.bg_fill);
    } else if selected || r.hovered() {
        paint.rect_filled(
            pair,
            0.,
            if selected {
                selection.bg_fill
            } else {
                ui.visuals().widgets.hovered.bg_fill
            },
        );
    }
    let mut x = rect.min.x;
    for (i, cell) in cells.into_iter().enumerate() {
        let y = rect.center().y - cell.size().y / 2.;
        paint.galley(egui::pos2(x + 5., y), cell, ui.visuals().text_color());
        x += widths[i];
    }
    if r.has_focus() {
        paint.rect_stroke(
            pair,
            0.,
            egui::Stroke::new(1.5, ui.visuals().strong_text_color()),
            egui::StrokeKind::Inside,
        );
    }
    if r.gained_focus() {
        r.scroll_to_me(None);
    }
    r
}

impl ImportWizard {
    pub(super) fn has_board(&self) -> bool {
        self.preview
            .as_ref()
            .is_some_and(|p| !p.report.layers.rows.is_empty())
    }

    pub(super) fn poll_mapping(&mut self, ctx: &egui::Context) {
        if self
            .mapping
            .pending
            .as_ref()
            .is_some_and(JoinHandle::is_finished)
        {
            match result(self.mapping.pending.take().unwrap()) {
                Ok(p) => self.preview = Some(Arc::new(p)),
                Err(e) => {
                    self.error =
                        format!("Cannot change mapping · {e:#}. Previous mapping retained.")
                }
            }
            self.scroll_to_top = true;
            ctx.request_repaint();
        }
    }

    fn exchange(&mut self, source: Layer, destination: Layer) {
        let p = self.preview.as_ref().unwrap();
        let base = self.mapping.source.clone().unwrap();
        let mut targets: Vec<_> = p
            .report
            .layers
            .rows
            .iter()
            .filter_map(|r| r.target)
            .collect();
        let from = p
            .state
            .pcb
            .board
            .layers()
            .iter()
            .position(|l| *l == source)
            .unwrap();
        let to = targets.iter().position(|l| *l == destination).unwrap();
        self.mapping.choosing = false;
        self.error.clear();
        if from == to {
            self.mapping.refocus = true;
            return;
        }
        targets.swap(from, to);
        self.repair = false;
        self.mapping.accepted = false;
        self.scroll_to_top = true;
        if targets == base.state.pcb.board.layers() {
            self.preview = Some(base);
        } else {
            self.mapping.pending = Some(std::thread::spawn(move || {
                let (state, report) = remap_layers(&base.state, &base.report, &targets)?;
                let link = if report.drc_count == 1 {
                    suggested_link(&state)
                } else {
                    None
                };
                Ok(Preview {
                    state,
                    report,
                    link,
                })
            }));
        }
    }

    pub(super) fn mapping_page(&mut self, ui: &mut egui::Ui) -> bool {
        let p = self.preview.clone().unwrap();
        let map = &p.report.layers;
        if let Some(file) = p
            .report
            .inputs
            .keys()
            .find(|f| f.extension().is_some_and(|s| s == "kicad_pcb"))
        {
            ui.strong(file.display().to_string());
        }
        if self.mapping.pending.is_some() {
            ui.spinner();
            ui.label("Checking connectivity and design rules for the new mapping…");
            return false;
        }
        let stack = p.state.pcb.board.stackup();
        let editable = map.locks.is_empty() && stack.len() > 3;
        if editable {
            ui.label("Select an inner layer to exchange artwork. Outer faces and process layers stay fixed to preserve sides and registration.");
        } else {
            ui.label("Source order locked. Outer faces and process layers must stay on their original sides.");
            for reason in &map.locks {
                ui.colored_label(ui.visuals().warn_fg_color, reason);
            }
        }
        let reset = ui.add_enabled(map.changed, egui::Button::new("Reset to source order"));
        if reset.gained_focus() {
            reset.scroll_to_me(None);
        }
        if reset.clicked() {
            self.preview = self.mapping.source.clone();
            self.mapping.accepted = false;
            self.mapping.choosing = false;
            self.error.clear();
            self.repair = false;
            return false;
        }
        let mut change = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 1.;
            row_ui(
                ui,
                ["Sort Key", "KiCad Layer", "Copperfold Layer"].map(String::from),
                false,
                false,
                true,
            );
            for (i, row) in map.rows.iter().enumerate() {
                let inner = editable && matches!(row.copper, Some(Layer::Inner(_)));
                let hint = if inner { " …" } else { "" };
                let warn = if row.warning.is_some() {
                    " · Review"
                } else {
                    ""
                };
                let selected = self.mapping.selected == i;
                let response = ui
                    .push_id(("source", i), |ui| {
                        row_ui(
                            ui,
                            [
                                key(row),
                                row.label(),
                                if row.copper.is_none() && !row.artwork.is_empty() {
                                    format!("{} · {}", target(row), row.artwork)
                                } else {
                                    format!("{}{hint}{warn}", target(row))
                                },
                            ],
                            selected,
                            row.warning.is_some(),
                            false,
                        )
                    })
                    .inner;
                if selected && std::mem::take(&mut self.mapping.refocus) {
                    response.request_focus();
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    self.mapping.selected = i;
                    self.mapping.choosing = inner && !(selected && self.mapping.choosing);
                    response.request_focus();
                }
                if self.mapping.choosing && i == self.mapping.selected {
                    ui.push_id(("choices", i), |ui| {
                        ui.label("Choose destination · Esc keeps the current mapping");
                        ui.horizontal_wrapped(|ui| {
                            for dest in stack.iter().filter(|r| matches!(r.layer, Layer::Inner(_)))
                            {
                                let btn =
                                    ui.selectable_label(Some(dest.layer) == row.target, &dest.name);
                                if btn.gained_focus() {
                                    btn.scroll_to_me(None);
                                }
                                if btn.clicked() {
                                    change = Some((row.copper.unwrap(), dest.layer));
                                }
                            }
                        });
                    });
                }
            }
        });
        if let Some((from, to)) = change {
            self.exchange(from, to);
            ui.ctx().request_repaint();
            return false;
        }
        if let Some(warning) = &map.rows[self.mapping.selected].warning {
            ui.colored_label(ui.visuals().warn_fg_color, warning);
        }
        ui.separator();
        if map.changed {
            changes(ui, map);
        } else {
            ui.strong("Physical stack · top to bottom");
            for line in &map.stack {
                ui.label(line);
            }
        }
        !self.mapping.choosing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Key;
    use std::fs;

    #[test]
    fn narrow_mapping_chooser_recovery_and_snapshot() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let board = dir.path().join("Board with spaces.kicad_pcb");
        fs::write(
            &board,
            include_str!("../../../../../../fixtures/kicad_layers/Four.kicad_pcb"),
        )?;
        let mut w = ImportWizard {
            open: true,
            page: Page::Output,
            preview: Some(Arc::new(Preview::analyze(&board, false)?)),
            destination: dir.path().join("Imported project").display().to_string(),
            ..Default::default()
        };
        fs::remove_file(board)?;
        w.next();
        assert_eq!(w.page, Page::Pcb);
        w.next();
        let ctx = egui::Context::default();
        let render = |w: &mut ImportWizard, key: Option<Key>| {
            for pressed in [true, false] {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(430., 340.),
                    )),
                    ..Default::default()
                };
                if let Some(key) = key {
                    input.events.push(egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Default::default(),
                    });
                }
                ctx.run_pass(input, |ctx| {
                    w.show(ctx);
                })
                .textures_delta
                .clear();
            }
            let area = ctx
                .memory(|m| m.area_rect(egui::Id::unique("KiCad Import Wizard")))
                .unwrap();
            assert!(area.width() <= 430. && area.height() <= 340., "{area:?}");
        };
        render(&mut w, None);
        for key in [Key::Tab, Key::Tab, Key::Tab, Key::Enter] {
            render(&mut w, Some(key));
        }
        assert!(w.mapping.choosing && w.mapping.selected == 1);
        render(&mut w, Some(Key::Escape));
        assert!(w.open && !w.mapping.choosing);
        for key in [Key::Enter, Key::Tab, Key::Tab, Key::Enter] {
            render(&mut w, Some(key));
        }
        while w.mapping.pending.is_some() {
            w.poll(&ctx);
            std::thread::yield_now();
        }
        assert!(
            w.preview.as_ref().unwrap().report.layers.changed,
            "{}",
            w.error
        );
        w.next();
        assert_eq!(w.page, Page::Review);
        assert!(!w.mapping.accepted);
        w.back();
        assert_eq!(w.page, Page::Mapping);
        w.back();
        assert_eq!(w.page, Page::Pcb);
        w.back();
        assert_eq!(w.page, Page::Output);
        w.next();
        w.next();
        assert!(w.preview.as_ref().unwrap().report.layers.changed);
        let folder = Path::new(&w.destination);
        let dest = w.preview.as_ref().unwrap().save(folder, false)?;
        let saved = eda_format::project_io::load_project(&dest.path)?;
        assert_eq!(saved.pcb.tracks[0].layer, Layer::Inner(2));
        assert!(fs::read_to_string(folder.join(LOG))?.contains("In1.Cu to Mid-Layer 2"));
        w.exchange(Layer::Inner(1), Layer::Inner(1));
        assert!(!w.preview.as_ref().unwrap().report.layers.changed);
        w.back();
        w.back();
        w.back();
        w.back();
        assert!(w.preview.is_none() && w.mapping.source.is_none());
        Ok(())
    }
}
