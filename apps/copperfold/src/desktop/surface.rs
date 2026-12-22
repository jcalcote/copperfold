//! Shared window policy. See docs/specs/design-environment.md.
use eframe::egui::{
    self, Color32, Context, Frame, Id, Modal, Pos2, Rect, Stroke, Ui, Vec2, Window, vec2,
};

use std::sync::{Arc, LazyLock};

/// Native viewports share this context. Use logical points and keep the
/// system's theme preference and user zoom intact.
pub(super) fn install(ctx: &Context) {
    ctx.all_styles_mut(|s| {
        use egui::{FontId, TextStyle};
        for role in [TextStyle::Body, TextStyle::Button] {
            s.text_styles.insert(role, FontId::proportional(13.));
        }
        s.text_styles
            .insert(TextStyle::Heading, FontId::proportional(16.));
        s.spacing.item_spacing = vec2(6., 2.);
        s.spacing.interact_size.y = 18.;
        s.spacing.button_padding = vec2(4., 1.);
        let v = &mut s.visuals;
        v.disabled_alpha = 0.65;
        v.window_corner_radius = 3.into();
        v.menu_corner_radius = 2.into();
        let w = &mut v.widgets;
        for widget in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
        ] {
            widget.corner_radius = 2.into();
        }
        if v.dark_mode {
            v.panel_fill = Color32::from_gray(59);
            v.window_fill = Color32::from_gray(63);
            v.extreme_bg_color = Color32::from_gray(43);
            v.window_stroke.color = Color32::from_gray(89);
            w.noninteractive.bg_fill = v.panel_fill;
            w.noninteractive.bg_stroke.color = Color32::from_gray(83);
            w.noninteractive.fg_stroke.color = Color32::from_gray(226);
            w.inactive.fg_stroke.color = Color32::from_gray(221);
            w.inactive.bg_fill = Color32::from_gray(45);
            w.inactive.weak_bg_fill = Color32::from_gray(77);
            w.hovered.bg_fill = Color32::from_gray(89);
            w.hovered.weak_bg_fill = w.hovered.bg_fill;
            v.selection.bg_fill = Color32::from_rgb(49, 93, 131);
            v.selection.stroke.color = Color32::from_rgb(113, 190, 255);
        } else {
            v.selection.bg_fill = Color32::from_rgb(193, 225, 250);
            v.selection.stroke.color = Color32::from_rgb(15, 89, 155);
        }
        w.active.bg_stroke = Stroke::new(1., v.selection.stroke.color);
        w.active.bg_fill = v.selection.bg_fill;
        w.active.weak_bg_fill = v.selection.bg_fill;
    });
}

#[test]
fn desktop_style_preserves_theme_and_scale() {
    let ctx = Context::default();
    ctx.options_mut(|o| o.zoom_factor = 1.5);
    install(&ctx);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let style = ctx.style_of(theme);
        let v = &style.visuals;
        assert_eq!(v.dark_mode, theme == egui::Theme::Dark);
        assert_ne!(v.selection.bg_fill, v.panel_fill);
        assert_eq!(v.widgets.active.bg_stroke.color, v.selection.stroke.color);
        assert_eq!(style.spacing.interact_size.y, 18.);
        assert_eq!(style.text_styles[&egui::TextStyle::Button].size, 13.);
    }
    assert_eq!(ctx.zoom_factor(), 1.5);
}

pub(super) fn document_icon(painter: &egui::Painter, center: Pos2, kind: &str, color: Color32) {
    let at = |x, y| center + vec2(x, y);
    let stroke = Stroke::new(1.4, color);
    match kind {
        "Schematic" => {
            // A resistor with leads.
            painter.line(
                vec![
                    at(-8., 0.),
                    at(-5., 0.),
                    at(-3., -4.),
                    at(0., 4.),
                    at(3., -4.),
                    at(5., 0.),
                    at(8., 0.),
                ],
                stroke,
            );
        }
        "PCB" => {
            painter.rect_stroke(
                Rect::from_center_size(center, vec2(15., 15.)),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line(
                vec![at(-3., 3.), at(-3., 0.), at(0., -3.), at(3., -3.)],
                stroke,
            );
            painter.circle_filled(at(-3., 3.), 2., color);
            painter.circle_filled(at(3., -3.), 2., color);
        }
        _ => {
            let symbol = match kind {
                "PCB Library" | "Schematic Library" => "L",
                "Constraints" => "C",
                "Output Job" => "J",
                "ActiveBOM" => "B",
                _ => "D",
            };
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                symbol,
                egui::FontId::monospace(13.),
                color,
            );
        }
    }
}
/// Wayland resolves each top-level window through Copperfold.desktop. The
/// application ID is not inherited when eframe copies the parent icon.
pub(super) fn native_window() -> egui::ViewportBuilder {
    static ICON: LazyLock<Arc<egui::IconData>> = LazyLock::new(|| {
        Arc::new(
            eframe::icon_data::from_png_bytes(include_bytes!(
                "../../assets/icons/copperfold-256.png"
            ))
            .expect("valid bundled Copperfold icon"),
        )
    });
    egui::ViewportBuilder::default()
        .with_app_id("Copperfold")
        .with_icon(Arc::clone(&ICON))
}

/// A floating tool allows access to the underlying editor while it is open.
pub(super) fn tool<'a>(title: impl Into<String>) -> Window<'a> {
    Window::new(title.into()).constrain(true).collapsible(false)
}
pub(super) fn panel_id(id: u64) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("desktop panel", id))
}
/// Native tool viewport. The shared dock renderer owns caption movement,
/// hit testing, close semantics and geometry for the complete tiled tree.
pub(super) fn panel(
    ctx: &Context,
    id: u64,
    title: &str,
    bounds: [f32; 4],
    maximized: bool,
    opacity: f32,
    mut body: impl FnMut(&mut Ui),
) {
    let [x, y, w, h] = bounds;
    let builder = native_window()
        .with_title(title)
        .with_position([x, y])
        .with_inner_size([w, h])
        .with_min_inner_size([180., 105.])
        .with_active(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_resizable(true)
        .with_maximized(maximized)
        .with_mouse_passthrough(opacity < 1.);
    ctx.show_viewport_immediate(panel_id(id), builder, |root, class| {
        if class != egui::ViewportClass::EmbeddedWindow
            && root.input(|i| i.viewport().close_requested())
        {
            root.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        root.set_opacity(opacity);
        if opacity < 1. {
            root.disable()
        }
        egui::CentralPanel::default()
            .frame(Frame::window(root.style()).inner_margin(5))
            .show(root, |ui| body(ui));
    });
}
/// Modal tasks share the same foreground, dimming, centering and frame.
pub(super) fn dialog(ctx: &Context, id: &'static str) -> Modal {
    Modal::new(Id::unique(id)).frame(Frame::window(&ctx.global_style()).inner_margin(10))
}
/// A detached design workspace shares the owner session but has its own OS
/// title bar, keyboard focus and monitor. Its owner decides whether to close.
pub(super) fn workspace(
    ctx: &Context,
    id: &str,
    title: &str,
    focus: bool,
    mut contents: impl FnMut(&mut Ui),
) -> bool {
    let viewport = egui::ViewportId::from_hash_of(id);
    let mut close = false;
    ctx.show_viewport_immediate(
        viewport,
        native_window()
            .with_title(title)
            .with_inner_size([1080., 720.])
            .with_min_inner_size([740., 520.])
            .with_resizable(true),
        |root, class| {
            if class != egui::ViewportClass::EmbeddedWindow {
                if focus {
                    root.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                if root.input(|i| i.viewport().close_requested()) {
                    root.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    close = true;
                }
            }
            let popup = egui::Popup::is_any_open(root.ctx());
            egui::CentralPanel::default().show(root, |ui| contents(ui));
            if !popup && root.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                close = true;
            }
        },
    );
    close
}
pub(super) enum Size {
    Form,
    Review,
}
impl Size {
    fn bounds(self, available: Vec2) -> Vec2 {
        let usable = (available - Vec2::new(52., 62.)).max(Vec2::splat(1.));
        let width: f32 = match self {
            Self::Form => 360.,
            Self::Review => 560.,
        };
        Vec2::new(width.min(usable.x), usable.y)
    }
}
/// Use the dialog's normal cancellation path for the close button, Escape
/// and backdrop clicks, including the editor's unsaved-work checks.
pub(super) fn title(ui: &mut Ui, name: &str, size: Size) -> Vec2 {
    let bounds = size.bounds(ui.ctx().content_rect().size());
    ui.set_width(bounds.x);
    ui.horizontal(|ui| {
        ui.heading(name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("×").on_hover_text("Close (Esc)").clicked() {
                ui.close_kind(egui::UiKind::Modal);
            }
        });
    });
    ui.separator();
    bounds
}
/// Live design windows share one workspace. Closing is a request to review
/// the views in this window, never an implicit discard or an Escape binding.
pub(super) fn design(
    ctx: &Context,
    id: egui::ViewportId,
    title: &str,
    bounds: [f32; 4],
    mut draw: impl FnMut(&mut Ui, bool),
) {
    let [x, y, w, h] = bounds;
    ctx.show_viewport_immediate(
        id,
        native_window()
            .with_title(title)
            .with_position([x, y])
            .with_inner_size([w, h])
            .with_min_inner_size([290., 210.])
            .with_active(false),
        |root, _| {
            let closing = root.input(|i| i.viewport().close_requested());
            if closing {
                root.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose)
            }
            egui::CentralPanel::default().show(root, |ui| draw(ui, closing));
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_windows_share_the_registered_desktop_identity() {
        let main = native_window();
        let child = native_window().with_title("Print & Draftsman");
        assert_eq!(child.app_id.as_deref(), Some("Copperfold"));
        let icon = child.icon.unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert!(Arc::ptr_eq(&icon, &main.icon.unwrap()));
        assert!(
            include_str!("../../assets/linux/Copperfold.desktop")
                .lines()
                .any(|l| l == "Icon=copperfold")
        );
    }
    #[test]
    fn dialog_width_is_limited_by_work_area() {
        for size in [Size::Form, Size::Review] {
            let bounds = size.bounds(Vec2::new(350., 440.));
            assert!(bounds.x <= 300. && bounds.y <= 400.);
        }
    }
    #[test]
    fn keep_window_construction_in_one_module() {
        fn check(dir: &std::path::Path) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let p = entry.unwrap().path();
                if p.is_dir() {
                    check(&p);
                } else if p.extension().is_some_and(|e| e == "rs")
                    && p.file_name().unwrap() != "surface.rs"
                {
                    let body = std::fs::read_to_string(&p).unwrap();
                    for pattern in [
                        "Window::new(",
                        "Modal::new(",
                        ".show_viewport_immediate(",
                        ".show_viewport_deferred(",
                    ] {
                        assert!(
                            !body.contains(pattern),
                            "Use desktop::surface in {}",
                            p.display()
                        );
                    }
                }
            }
        }
        check(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/desktop"));
    }
}
