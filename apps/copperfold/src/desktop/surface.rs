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

pub(super) fn quick(ui: &mut egui::Ui, kind: &'static str, hint: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(gutter(kind))
            .frame(false)
            .min_size(vec2(23., 21.)),
    )
    .on_hover_text(hint)
    .on_disabled_hover_text(hint)
    .clicked()
}

pub(super) fn gutter(kind: &'static str) -> egui::Atom<'static> {
    egui::Atom::paint(vec2(17., 16.), move |ui, args| {
        if !kind.is_empty() {
            document_icon(
                ui.painter(),
                args.rect.center(),
                kind,
                args.fallback_text_color,
            );
        }
    })
}

pub(super) fn document_icon(p: &egui::Painter, center: Pos2, kind: &str, color: Color32) {
    let at = |x, y| center + vec2(x, y);
    let block = |x, y, w, h, c| {
        p.rect_filled(Rect::from_min_size(at(x, y), vec2(w, h)), 0.5, c);
    };
    let line = |x, y, u, v, c| {
        p.line_segment([at(x, y), at(u, v)], (1., c));
    };
    let gold = Color32::from_rgb(255, 225, 134);
    let bronze = Color32::from_rgb(140, 112, 52);
    let green = Color32::from_rgb(7, 140, 98);
    let mint = Color32::from_rgb(166, 220, 148);
    let blue = Color32::from_rgb(100, 147, 212);
    let white = Color32::from_rgb(242, 246, 254);
    let ink = Color32::from_gray(80);
    let page = |x, y| {
        block(x, y, 10., 13., ink);
        block(x + 1., y + 1., 9., 12., white);
    };
    match kind {
        "Rule Set" | "Default Rule Set" | "Rule Class" => {
            let tint = match kind {
                "Rule Set" => mint,
                "Default Rule Set" => blue,
                _ => gold,
            };
            block(-6., -4., 12., 10., tint);
            block(-6., -6., 5., 3., tint);
            for y in [-1., 2.] {
                line(-3., y, 3., y, ink);
            }
        }
        "Health Warning" => {
            p.add(egui::Shape::convex_polygon(
                vec![at(0., -7.), at(7., 6.), at(-7., 6.)],
                Color32::ORANGE,
                Stroke::NONE,
            ));
            line(0., -3., 0., 1., ink);
            p.circle_filled(at(0., 3.), 0.9, ink);
        }
        "Cut" => {
            for sign in [-1., 1.] {
                p.circle_stroke(at(sign * 3., 5.), 2., (1.4, blue));
                line(sign * 2., 3., -sign * 5., -7., white);
            }
        }
        "Copy" | "Duplicate" => {
            page(-7., -7.);
            page(-2., -5.);
            for y in [-2., 1., 4.] {
                line(0., y, 6., y, blue)
            }
        }
        "Paste" | "Smart Paste…" | "Copy As Text" => {
            block(-7., -6., 12., 13., gold);
            block(-4., -7., 6., 3., bronze);
            page(-2., -5.);
            if kind == "Smart Paste…" {
                block(2., -3., 2., 9., green);
                block(-1., 0., 8., 2., green);
            } else {
                for y in [-2., 1., 4.] {
                    line(0., y, 6., y, blue)
                }
            }
        }
        "Schematic" => {
            block(-8., -6., 16., 12., bronze);
            block(-7., -5., 14., 10., gold);
            for y in [1., 3.] {
                line(1., y, 7., y, bronze);
            }
            line(1., 1., 1., 5., bronze);
        }
        "CAM" => {
            block(-7., -7., 14., 14., green);
            p.circle_stroke(center, 4., (1., white));
            line(-7., 0., 7., 0., white);
            line(0., -7., 0., 7., white);
        }
        "Component" => {
            for x in [-7., 4.] {
                for y in [-5., -1., 3.] {
                    block(x, y, 3., 2., gold);
                }
            }
            block(-4., -7., 8., 14., blue);
            p.circle_filled(at(-1.5, -4.), 1., white);
        }
        "Library" => {
            page(-3., -7.);
            for y in [-4., -2.] {
                line(0., y, 5., y, blue);
            }
            block(-7., 0., 11., 7., blue);
            block(-3., 0., 3., 3., gold);
            line(-7., 0., 4., 0., white);
        }
        "PCB" | "Project" | "Variant" => {
            if kind == "Project" {
                page(-2., -8.);
            }
            let y = if kind == "Project" { -2. } else { -5. };
            block(-8., y, 15., 11., green);
            for i in [0., 3., 6.] {
                block(-7., y + 2. + i, 1.5, 1.5, gold);
                line(-5., y + 3. + i, -2., y + 3. + i, white);
                block(i - 1., y + 8., 1.5, 2., gold);
            }
            block(
                1.,
                y + 1.,
                5.,
                5.,
                if kind == "Variant" {
                    Color32::LIGHT_RED
                } else {
                    white
                },
            );
            if kind == "Variant" {
                line(-6., 4., 0., -4., Color32::RED);
                line(0., 4., -6., -4., Color32::RED);
            }
        }
        "Local" => {
            block(-8., -7., 16., 12., color);
            block(-7., -6., 14., 10., Color32::from_rgb(86, 182, 227));
            block(-1., 5., 2., 2., color);
            block(-5., 7., 10., 1., color);
        }
        "Empty folder" => {
            let red = Color32::from_rgb(225, 77, 67);
            block(-7., -6., 6., 4., red);
            block(-7., -4., 14., 10., red);
            line(-6., -3., 6., -3., Color32::LIGHT_RED);
        }
        "Folder" | "Open" | "Open Project" => {
            let fill = if kind == "Folder" { mint } else { gold };
            block(-7., -6., 6., 4., fill);
            block(-7., -4., 14., 10., fill);
            if kind == "Open Project" {
                block(-5., -7., 9., 10., white);
                for y in [-5., -3.] {
                    line(-4., y, 3., y, blue);
                }
            }
            if kind != "Folder" {
                p.add(egui::Shape::convex_polygon(
                    vec![at(-7., 6.), at(-4., -1.), at(8., -1.), at(5., 6.)],
                    gold,
                    (1., bronze),
                ));
            }
        }
        "PCB Library" | "Schematic Library" | "Group" => {
            for i in [0., 4., 8.] {
                block(
                    i - 7.,
                    -6.,
                    3.,
                    12.,
                    if kind == "Group" { blue } else { green },
                );
                block(i - 7., -4., 3., 1., white);
            }
            if kind == "PCB Library" {
                block(-1., -1., 9., 8., ink);
                for x in [0., 5.] {
                    for y in [0., 4.] {
                        block(x, y, 2., 2., gold);
                    }
                }
            } else if kind == "Group" {
                block(-1., -2., 8., 8., white);
                line(1., 1., 5., 1., blue);
            } else {
                block(-2., 0., 10., 6., bronze);
                block(-1., 1., 8., 4., gold);
            }
        }
        "Undo" | "Redo" => {
            let d = if kind == "Undo" { 1. } else { -1. };
            let tint = Color32::from_rgb(173, 207, 246);
            p.line(
                vec![
                    at(-5. * d, -2.),
                    at(0., -2.),
                    at(4. * d, 0.),
                    at(6. * d, 4.),
                ],
                (1.7, tint),
            );
            p.add(egui::Shape::convex_polygon(
                vec![at(-7. * d, -2.), at(-2. * d, -6.), at(-2. * d, 2.)],
                tint,
                egui::Stroke::NONE,
            ));
        }
        "Save" | "Save All" => {
            if kind == "Save All" {
                block(-4., -8., 12., 12., white);
            }
            block(-7., -6., 13., 13., Color32::from_rgb(128, 137, 185));
            block(-5., -5., 8., 4., ink);
            block(0., -5., 2., 3., white);
            block(-5., 2., 9., 4., white);
        }
        "Validate" => {
            page(-6., -7.);
            p.line(vec![at(-3., 1.), at(0., 5.), at(7., -4.)], (2., green));
        }
        "Git" => {
            line(-4., -5., -4., 5., color);
            line(-4., 3., 4., -3., color);
            for (x, y) in [(-4., -5.), (-4., 5.), (4., -3.)] {
                p.circle_filled(at(x, y), 2., color);
            }
        }
        "Options" => {
            for i in 0..8 {
                let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                p.line_segment([at(4. * s, 4. * c), at(7. * s, 7. * c)], (2.5, color));
            }
            p.circle_stroke(center, 4., (2., color));
        }
        "ActiveBOM" | "Constraints" => {
            block(-7., -6., 14., 12., white);
            block(
                -7.,
                -6.,
                14.,
                3.,
                if kind == "ActiveBOM" { green } else { blue },
            );
            for y in [0., 3.] {
                line(-7., y, 7., y, ink);
            }
            line(-2., -3., -2., 6., ink);
        }
        "PDF" => {
            page(-5., -7.);
            block(-7., -3., 14., 7., Color32::from_rgb(191, 42, 49));
            p.text(
                center,
                egui::Align2::CENTER_CENTER,
                "PDF",
                egui::FontId::proportional(6.),
                white,
            );
        }
        "Output Job" | "Output Job File" => {
            block(-7., -5., 12., 9., gold);
            block(0., 0., 8., 7., blue);
            p.circle_filled(at(4., 3.), 2., white);
        }
        "Draftsman Drawing" => {
            page(-5., -7.);
            p.line(vec![at(-7., 4.), at(5., -4.), at(2., 7.)], (2., blue));
            line(-7., -1., 6., -1., Color32::RED);
        }
        _ => {
            page(-5., -7.);
            for y in [-3., 0., 3.] {
                line(-3., y, 3., y, blue);
            }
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
    Checker,
    Annotation,
}
impl Size {
    fn bounds(self, available: Vec2) -> Vec2 {
        let usable = (available - Vec2::new(52., 62.)).max(Vec2::splat(1.));
        let width: f32 = match self {
            Self::Form => 360.,
            Self::Review => 560.,
            Self::Checker => 755.,
            Self::Annotation => 1110.,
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

#[test]
fn file_menu_gutter_keeps_disabled_text_aligned_and_new_icons_distinct() {
    let ctx = Context::default();
    install(&ctx);
    let mut out = ctx.run_ui(Default::default(), |ui| {
        for (kind, label) in [
            ("", "Project…"),
            ("Schematic", "Schematic"),
            ("", "Save Project As…"),
        ] {
            ui.add_enabled(
                label != "Save Project As…",
                egui::Button::new((gutter(kind), label)),
            );
        }
    });
    out.textures_delta.clear();
    let labels = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.pos.x),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(labels.len(), 3);
    assert!(labels.iter().all(|x| *x == labels[0]));
    let mut icons = Vec::new();
    for kind in [
        "Library",
        "Undo",
        "Redo",
        "Save",
        "Save All",
        "Open",
        "Open Project",
        "Component",
        "PCB",
        "CAM",
        "Schematic Library",
        "PCB Library",
    ] {
        let mut out = ctx.run_ui(Default::default(), |ui| {
            document_icon(ui.painter(), egui::pos2(16., 16.), kind, Color32::WHITE)
        });
        out.textures_delta.clear();
        let shapes = out.shapes.into_iter().map(|s| s.shape).collect::<Vec<_>>();
        assert!(!icons.contains(&shapes), "{kind}");
        icons.push(shapes);
    }
}
