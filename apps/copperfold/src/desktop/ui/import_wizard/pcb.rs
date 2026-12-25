use super::*;
use eda_engine::testpoints::Stage;

fn focus(ui: &egui::Ui, r: &egui::Response) {
    if r.has_focus() {
        ui.painter().rect_stroke(
            r.rect.expand(2.),
            2.,
            egui::Stroke::new(1.5, ui.visuals().strong_text_color()),
            egui::StrokeKind::Outside,
        );
    }
    if r.gained_focus() {
        r.scroll_to_me(None);
    }
}

impl ImportWizard {
    pub(super) fn pcb_page(&mut self, ui: &mut egui::Ui) -> bool {
        ui.separator();
        ui.add_space(6.);
        let width = ui.available_width().min(520.);
        ui.label("Testpoint names (separated by semicolons)");
        let input = ui.add(egui::TextEdit::singleline(&mut self.pcb.names).desired_width(width));
        focus(ui, &input);
        ui.add_space(6.);
        ui.label("Font");
        let mut restore = false;
        let font = egui::ComboBox::from_id_salt("testpoint_font")
            .width(width)
            .selected_text(self.pcb.font())
            .show_ui(ui, |ui| {
                // Keep a pending choice until activation. Give the actual row
                // focus so Enter and pointer clicks commit the same control.
                let pending = ui.scope_id().with("pending_font");
                let mut choice = ui
                    .data(|d| d.get_temp::<bool>(pending))
                    .unwrap_or(self.pcb.condensed);
                for (key, value) in [(egui::Key::ArrowUp, false), (egui::Key::ArrowDown, true)] {
                    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                        choice = value;
                        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                    }
                }
                for (value, label) in [(false, "Standard"), (true, "Condensed")] {
                    let r = ui.selectable_label(choice == value, label);
                    if choice == value {
                        r.request_focus();
                    }
                    if r.clicked() {
                        self.pcb.condensed = value;
                        restore = true;
                        ui.close();
                    }
                }
                restore |= ui.input(|i| i.key_pressed(egui::Key::Escape));
                ui.data_mut(|d| d.insert_temp(pending, choice));
                pending
            });
        if let Some(pending) = font.inner {
            if !egui::ComboBox::is_open(ui.ctx(), font.response.id) {
                ui.data_mut(|d| d.remove::<bool>(pending));
            }
            if restore {
                font.response.request_focus();
            }
        } else if font.response.has_focus() {
            for (key, value) in [(egui::Key::ArrowUp, false), (egui::Key::ArrowDown, true)] {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                    self.pcb.condensed = value;
                    ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                }
            }
        }
        focus(ui, &font.response);
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            ui.label("Stage");
            for stage in [Stage::Fabrication, Stage::Assembly] {
                let r = ui.radio_value(&mut self.pcb.stage, stage, format!("{stage:?}"));
                focus(ui, &r);
            }
        });
        ui.add_space(8.);
        ui.label(
            "Enter exact, case-sensitive component references. Leave blank to skip testpoints.",
        );
        ui.label("Each reference needs one accessible, net-connected contact on the component face. Assembly requires explicit access on that face.");
        ui.label("The native stroke font replaces proprietary fonts only on assigned, visible designators. Check assignments and exceptions in Review Conversion.");
        if self.pcb.names.chars().any(char::is_control) {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "Remove control characters and separate names with semicolons.",
            );
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_engine::testpoints::report_rows;
    use std::fs;

    #[test]
    fn keyboard_font_chooser_tracks_pending_focus_and_escape() {
        use egui::Key;
        let mut w = ImportWizard {
            page: Page::Pcb,
            open: true,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let frame = |w: &mut ImportWizard, key: Option<Key>| {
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
                assert!(w.open);
            }
        };
        frame(&mut w, None);
        for _ in 0..3 {
            frame(&mut w, Some(Key::Tab));
        }
        let focused = || ctx.memory(|m| m.focused()).unwrap();
        let button = focused();
        frame(&mut w, Some(Key::Space));
        assert!(egui::Popup::is_any_open(&ctx));
        let first = focused();
        frame(&mut w, Some(Key::ArrowDown));
        assert_ne!(first, focused());
        assert!(!w.pcb.condensed);
        frame(&mut w, Some(Key::Enter));
        assert!(w.pcb.condensed);
        assert!(!egui::Popup::is_any_open(&ctx));
        assert_eq!(button, focused());
        frame(&mut w, Some(Key::Space));
        frame(&mut w, Some(Key::ArrowUp));
        frame(&mut w, Some(Key::Escape));
        assert!(!egui::Popup::is_any_open(&ctx));
        assert!(w.pcb.condensed);
        assert_eq!(button, focused());
    }

    #[test]
    fn reviewed_assignments_follow_back_and_offline_publication() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("Probe.kicad_pcb");
        fs::write(
            &file,
            include_str!("../../../../../../fixtures/kicad_board_options/Probe.kicad_pcb"),
        )?;
        let mut w = ImportWizard {
            open: true,
            page: Page::Output,
            preview: Some(Arc::new(Preview::analyze(&file, false)?)),
            ..Default::default()
        };
        fs::remove_file(file)?;
        w.next();
        assert_eq!(w.page, Page::Pcb);
        w.pcb.names = "TP1;tp1".into();
        w.pcb.condensed = true;
        w.pcb.stage = Stage::Assembly;
        w.next();
        w.next();
        assert_eq!(w.page, Page::Review);
        assert!(messages(&w.preview.as_ref().unwrap().report).contains("Component mounting face"));
        w.back();
        w.back();
        assert_eq!(w.page, Page::Pcb);
        assert!(w.pcb.condensed);
        w.pcb.stage = Stage::Fabrication;
        w.next();
        w.next();
        assert_eq!(w.page, Page::Review);
        let folder = tmp.path().join("Imported");
        let saved = w.preview.as_ref().unwrap().save(&folder, false)?;
        let s = eda_format::project_io::load_project(&saved.path)?;
        assert_eq!(report_rows(&s, Stage::Fabrication).len(), 1);
        let log = fs::read_to_string(folder.join(LOG))?;
        assert!(!log.contains("Component mounting face"));
        assert!(log.contains("TP1-1 · assigned · Fabrication · Top · Condensed"));
        w.back();
        w.back();
        w.pcb.names.clear();
        w.next();
        w.next();
        assert!(report_rows(&w.preview.as_ref().unwrap().state, Stage::Fabrication).is_empty());
        Ok(())
    }
}
