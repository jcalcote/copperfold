//! Non-interactive landing cues above both dark and light editors.
use super::egui::{Color32, Painter, Rect, StrokeKind};
pub(super) fn highlight(p: &Painter, r: Rect) {
    p.rect_filled(r, 2., Color32::from_rgba_unmultiplied(48, 145, 255, 72));
    p.rect_stroke(
        r,
        2.,
        (4., Color32::from_rgb(13, 59, 108)),
        StrokeKind::Inside,
    );
    p.rect_stroke(
        r.shrink(1.),
        2.,
        (2., Color32::from_rgb(103, 203, 255)),
        StrokeKind::Inside,
    );
}
