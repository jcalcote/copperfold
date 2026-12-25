//! Compact controls shared by panel captions, toolbars and search fields.
use super::*;
use egui::vec2;

pub(super) fn icon_button(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &str,
    draw: impl FnOnce(&egui::Painter, Pos2, Stroke),
) -> egui::Response {
    let r = ui.interact(rect, ui.scope_id().with(label), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, r.enabled(), label));
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if r.hovered() || r.has_focus() || r.is_pointer_button_down_on() {
        painter.rect_filled(rect.shrink(1.), 1., ui.style().interact(&r).bg_fill);
    }
    let stroke = Stroke::new(1.4, ui.visuals().text_color());
    if r.has_focus() {
        painter.rect_stroke(rect.shrink(1.), 1., stroke, egui::StrokeKind::Inside);
    }
    draw(&painter, rect.center(), stroke);
    r.on_hover_text(label)
}

pub(super) fn cross(p: &egui::Painter, c: Pos2, s: Stroke) {
    for y in [-3.5, 3.5] {
        let d = vec2(3.5, y);
        p.line_segment([c - d, c + d], s);
    }
}

pub(super) fn search(ui: &mut egui::Ui, query: &mut String) {
    search_field(ui, query);
}

pub(super) fn search_field(ui: &mut egui::Ui, query: &mut String) -> egui::Response {
    let populated = !query.is_empty();
    let field = ui.add(
        egui::TextEdit::singleline(query)
            .hint_text("Search")
            .margin(egui::Margin {
                left: 20,
                right: if populated { 20 } else { 4 },
                top: 3,
                bottom: 3,
            })
            .desired_width(ui.available_width().max(48.)),
    );
    let center = field.rect.left_center() + vec2(9., -1.);
    let stroke = Stroke::new(1.3, ui.visuals().weak_text_color());
    ui.painter().circle_stroke(center, 3.5, stroke);
    ui.painter()
        .line_segment([center + vec2(2.5, 2.5), center + vec2(6., 6.)], stroke);
    if populated {
        let button =
            Rect::from_center_size(field.rect.right_center() - vec2(10., 0.), Vec2::splat(18.));
        if icon_button(ui, button, "Clear search", cross).clicked() {
            query.clear();
            field.request_focus();
        }
    }
    field
}

#[test]
fn panel_groups_clear_search_returns_typing_to_the_field() {
    let ctx = egui::Context::default();
    let mut query = String::from("power_io");
    let frame = |query: &mut String, events| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(112., 60.))),
                events,
                ..Default::default()
            },
            |ui| {
                search(ui, query);
            },
        )
        .textures_delta
        .clear();
    };
    let pos = egui::pos2(102., 11.);
    frame(&mut query, vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(
            &mut query,
            vec![egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Default::default(),
            }],
        );
    }
    assert!(query.is_empty());
    frame(&mut query, vec![egui::Event::Text("new".into())]);
    assert_eq!(query, "new");
}
