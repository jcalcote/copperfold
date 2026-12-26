use super::*;
use eda_engine::kicad_project::{SchematicOptions, configure_schematic};

impl ImportWizard {
    fn change_schematic(&mut self, options: SchematicOptions) -> Result<()> {
        let base = self.analysis.as_ref().unwrap();
        let (state, report) = configure_schematic(&base.state, &base.report, options)?;
        let configured = Arc::new(Preview {
            state,
            report,
            link: base.link.clone(),
        });
        let current = self.preview.as_mut().unwrap();
        // A board remap always starts at source layer order. Keep both the
        // mapped preview and the source-order backup on the same schematic.
        if current.report.layers.changed {
            let p = Arc::make_mut(current);
            p.state.schematic.clone_from(&configured.state.schematic);
            p.state.symbols.clone_from(&configured.state.symbols);
            p.report.schematic.clone_from(&configured.report.schematic);
        } else {
            *current = configured.clone();
        }
        if self.mapping.source.is_some() {
            self.mapping.source = Some(configured);
        }
        Ok(())
    }

    pub(super) fn schematic_page(&mut self, ui: &mut egui::Ui) -> bool {
        let review = self
            .preview
            .as_ref()
            .unwrap()
            .report
            .schematic
            .as_ref()
            .unwrap();
        let mut options = review.options;
        ui.separator();
        for (value, name) in [
            (&mut options.force_passive, "Force passive pin types"),
            (&mut options.recognize_power, "Recognize Power Ports"),
            (&mut options.use_colors, "Use KiCad colors"),
        ] {
            ui.add_space(6.);
            let response = ui.checkbox(value, name);
            if response.has_focus() {
                ui.painter().rect_stroke(
                    response.rect.expand(2.),
                    2.,
                    egui::Stroke::new(1.5, ui.visuals().strong_text_color()),
                    egui::StrokeKind::Outside,
                );
            }
            if response.gained_focus() {
                response.scroll_to_me(None);
            }
        }
        if options != review.options {
            self.error.clear();
            if let Err(e) = self.change_schematic(options) {
                self.error = format!("Cannot apply options · {e:#}. Previous settings retained.");
                self.scroll_to_top = true;
            }
            ui.ctx().request_repaint();
        }
        ui.add_space(10.);
        ui.separator();
        ui.strong("Conversion effects");
        let report = &self.preview.as_ref().unwrap().report;
        for line in &report.schematic.as_ref().unwrap().effects {
            if line.starts_with("Warning") {
                ui.colored_label(ui.visuals().warn_fg_color, line);
            } else {
                ui.label(line);
            }
        }
        for note in report.notices.iter().filter(|n| {
            n.starts_with("Local supply")
                || n.contains("schematic color")
                || n.starts_with("Unknown power glyph")
        }) {
            ui.colored_label(ui.visuals().warn_fg_color, note);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Key;
    use std::fs;
    fn frame(ctx: &egui::Context, w: &mut ImportWizard, key: Option<Key>) {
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
            assert_eq!(w.page, Page::Schematic);
        }
        let area = ctx
            .memory(|m| m.area_rect(egui::Id::unique("KiCad Import Wizard")))
            .unwrap();
        assert!(area.width() <= 430. && area.height() <= 340., "{area:?}");
    }
    fn supply_wizard(legacy: bool) -> Result<(egui::Context, ImportWizard)> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Case.kicad_sch");
        let text = include_str!("../../../../../../fixtures/kicad_rules/Channel.kicad_sch")
            .split_once("(instances")
            .unwrap()
            .0;
        fs::write(&path,format!(r##"{}))"##,text.replace(r#"(label "LOCAL_ALIAS" (at 53 50 0))"#,r##"(symbol (lib_id "power:VCC")(at 20 20 0)(uuid bfc4be7d-357b-4569-a404-1f0cf068b158)(property Reference "#PWR20")(property Value "vcc"))"##)))?;
        let mut preview = Preview::analyze(&path, false)?;
        assert!(preview.state.manifest.exact_names());
        if legacy {
            // Before M8H, removing power recognition could fold vcc into VCC.
            // Recreate that analysis to exercise real topology rejection.
            preview
                .state
                .manifest
                .extensions
                .remove("extension.schematic_connectivity");
        }
        let mut w = ImportWizard {
            open: true,
            page: Page::Output,
            preview: Some(Arc::new(preview)),
            ..Default::default()
        };
        w.next();
        let ctx = egui::Context::default();
        frame(&ctx, &mut w, None);
        for _ in 0..3 {
            frame(&ctx, &mut w, Some(Key::Tab));
        }
        Ok((ctx, w))
    }

    #[test]
    fn exact_case_supplies_toggle_without_merging() -> Result<()> {
        let (ctx, mut w) = supply_wizard(false)?;
        for recognized in [false, true] {
            frame(&ctx, &mut w, Some(Key::Space));
            assert!(w.error.is_empty(), "{}", w.error);
            let preview = w.preview.as_ref().unwrap();
            assert_eq!(
                preview
                    .report
                    .schematic
                    .as_ref()
                    .unwrap()
                    .options
                    .recognize_power,
                recognized
            );
            let supply = preview
                .state
                .schematic
                .labels
                .iter()
                .find(|l| l.name == "vcc")
                .unwrap();
            assert_eq!(supply.power.is_some(), recognized);
            let nets = eda_engine::connectivity::compile(&preview.state);
            assert!(nets.iter().any(|n| n.names == ["vcc"] && n.pins.is_empty()));
            assert!(nets.iter().any(|n| n.names == ["VCC"] && n.pins.len() == 1));
        }
        Ok(())
    }

    #[test]
    fn repeated_rejected_space_keeps_recognition_focused() -> Result<()> {
        let (ctx, mut w) = supply_wizard(true)?;
        let focus = ctx.memory(|m| m.focused()).unwrap();
        for _ in 0..3 {
            frame(&ctx, &mut w, Some(Key::Space));
            assert!(w.error.contains("change connections"));
            assert_eq!(ctx.memory(|m| m.focused()), Some(focus));
            assert_eq!(
                w.preview
                    .as_ref()
                    .unwrap()
                    .report
                    .schematic
                    .as_ref()
                    .unwrap()
                    .options,
                SchematicOptions::default()
            );
        }
        frame(&ctx, &mut w, Some(Key::Tab));
        frame(&ctx, &mut w, Some(Key::Space));
        assert!(w.error.is_empty());
        assert!(
            !w.preview
                .as_ref()
                .unwrap()
                .report
                .schematic
                .as_ref()
                .unwrap()
                .options
                .use_colors
        );
        Ok(())
    }

    #[test]
    fn narrow_keyboard_toggles_snapshot_and_keeps_mapping() -> Result<()> {
        let src = tempfile::tempdir()?;
        let dst = tempfile::tempdir()?;
        let project = src.path().join("Dual.kicad_pro");
        for f in
            fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules"))?
        {
            let f = f?;
            fs::copy(f.path(), src.path().join(f.file_name()))?;
        }
        let mut w = ImportWizard {
            open: true,
            page: Page::Output,
            preview: Some(Arc::new(Preview::analyze(&project, false)?)),
            destination: dst.path().join("out").display().to_string(),
            ..Default::default()
        };
        drop(src);
        w.next();
        assert_eq!(w.page, Page::Schematic);
        let ctx = egui::Context::default();
        frame(&ctx, &mut w, None);
        frame(&ctx, &mut w, Some(Key::Tab)); // Window close button
        for _ in 0..3 {
            frame(&ctx, &mut w, Some(Key::Tab));
            frame(&ctx, &mut w, Some(Key::Space));
        }
        let options = |w: &ImportWizard| {
            w.preview
                .as_ref()
                .unwrap()
                .report
                .schematic
                .as_ref()
                .unwrap()
                .options
        };
        let changed = SchematicOptions {
            force_passive: true,
            recognize_power: false,
            use_colors: false,
        };
        assert_eq!(options(&w), changed);
        w.next();
        assert_eq!(w.page, Page::Pcb);
        w.next();
        assert_eq!(w.page, Page::Mapping);
        w.next();
        w.back();
        w.back();
        w.back();
        assert_eq!(w.page, Page::Schematic);
        assert_eq!(options(&w), changed);
        w.change_schematic(SchematicOptions::default())?;
        w.next();
        assert_eq!(
            w.mapping
                .source
                .as_ref()
                .unwrap()
                .report
                .schematic
                .as_ref()
                .unwrap()
                .options,
            SchematicOptions::default()
        );
        w.back();
        w.change_schematic(changed)?;
        w.next();
        w.next();
        w.next();
        assert_eq!(w.page, Page::Review);
        let folder = Path::new(&w.destination);
        assert!(!folder.exists());
        w.preview.as_ref().unwrap().save(folder, false)?;
        let log = fs::read_to_string(folder.join(LOG))?;
        for line in [
            "Force passive pin types · On",
            "Recognize Power Ports · Off",
            "Use KiCad colors · Off",
            "suppress ERC",
        ] {
            assert!(log.contains(line));
        }
        for _ in 0..7 {
            w.back();
        }
        assert_eq!(w.page, Page::Libraries);
        assert!(w.analysis.is_none() && w.preview.is_none());
        Ok(())
    }
}
