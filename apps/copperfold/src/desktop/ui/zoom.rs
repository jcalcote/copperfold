use super::*;
use crate::desktop::surface;

#[derive(Default)]
pub(super) struct ZoomHistory {
    views: Vec<Camera>,
    last_motion: Option<Instant>,
}
impl ZoomHistory {
    pub(super) fn remember(&mut self, camera: Camera, continuous: bool) {
        if !continuous
            || self
                .last_motion
                .is_none_or(|t| t.elapsed() > Duration::from_millis(350))
        {
            if self.views.len() == 32 {
                self.views.remove(0);
            }
            if self.views.last() != Some(&camera) {
                self.views.push(camera);
            }
        }
        self.last_motion = continuous.then(Instant::now);
    }
    pub(super) fn pop(&mut self) -> Option<Camera> {
        self.last_motion = None;
        self.views.pop()
    }
}
impl DesktopApp {
    pub(super) fn zoom_menu(&mut self, ui: &mut egui::Ui) {
        if ui
            .add_enabled(
                !self.selection.ids.is_empty(),
                egui::Button::new("Selected Objects"),
            )
            .clicked()
        {
            self.fit_view = Some(FitTarget::Selected);
            self.zoom_open = false;
            ui.close();
        }
        if ui
            .add_enabled(
                !self.zoom_history[usize::from(self.tab == Tab::Pcb)]
                    .views
                    .is_empty(),
                egui::Button::new("Zoom Last"),
            )
            .clicked()
        {
            self.restore_view = true;
            self.zoom_open = false;
            ui.close();
        }
    }
    pub(super) fn zoom_dialog(&mut self, ctx: &egui::Context) {
        if !self.zoom_open {
            return;
        }
        let modal = surface::dialog(ctx, "zoom_choices").show(ctx, |ui| {
            surface::title(ui, "Zoom", surface::Size::Form);
            self.zoom_menu(ui);
            if ui.button("Fit Document").clicked() {
                self.fit_view = Some(FitTarget::Document);
                ui.close();
            }
        });
        if modal.should_close() {
            self.zoom_open = false;
        }
    }
}

impl DesktopApp {
    pub(super) fn page_zoom_keys(&mut self, ui: &egui::Ui) {
        // A complete key chord can arrive within one frame. The frame's final
        // modifiers need not match the modifiers at the instant of keydown.
        ui.input_mut(|input| {
            input.events.retain(|event| {
                let egui::Event::Key {
                    key: key @ (egui::Key::PageUp | egui::Key::PageDown),
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                if modifiers.alt || modifiers.mac_cmd {
                    return true;
                }
                if modifiers.ctrl && *key == egui::Key::PageDown && !modifiers.shift {
                    self.fit_view = Some(FitTarget::Document);
                    self.zoom_request = None;
                } else if !modifiers.ctrl && !modifiers.command {
                    let step = if modifiers.shift { 1.05 } else { 1.5 };
                    let ratio = if *key == egui::Key::PageUp {
                        step
                    } else {
                        1. / step
                    };
                    self.zoom_request = Some(self.zoom_request.unwrap_or(1.) * ratio);
                } else {
                    return true;
                }
                false
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Key, Modifiers};

    #[test]
    fn page_keys_zoom_both_editors_using_each_press_modifiers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("zoom.edaproj");
        let state = eda_engine::fixture::empty_project("Zoom");
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let ctx = egui::Context::default();
        let frame = |app: &mut DesktopApp, keys: &[(Key, Modifiers)]| {
            let events = keys
                .iter()
                .flat_map(|&(key, modifiers)| {
                    [true, false].map(|pressed| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    })
                })
                .collect();
            ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.))),
                    ..Default::default()
                },
                |ui| {
                    app.editor_keys(ui);
                    app.editor(ui);
                },
            )
            .textures_delta
            .clear();
            match app.tab {
                Tab::Pcb => app.pcb_camera,
                _ => app.schematic_camera,
            }
            .unwrap()
            .scale
        };
        for tab in [Tab::Schematic, Tab::Pcb] {
            app.tab = tab;
            let base = frame(&mut app, &[]);
            for (mods, factor) in [(Modifiers::NONE, 1.5), (Modifiers::SHIFT, 1.05)] {
                assert!((frame(&mut app, &[(Key::PageUp, mods)]) / base - factor).abs() < 1e-5);
                assert!((frame(&mut app, &[(Key::PageDown, mods)]) / base - 1.).abs() < 1e-5);
            }
            assert!(
                (frame(
                    &mut app,
                    &[
                        (Key::PageUp, Modifiers::SHIFT),
                        (Key::PageUp, Modifiers::NONE)
                    ]
                ) / base
                    - 1.575)
                    .abs()
                    < 1e-5
            );
            assert!(
                (frame(&mut app, &[(Key::PageDown, Modifiers::CTRL)]) / base - 1.).abs() < 1e-5
            );
        }
    }
}
