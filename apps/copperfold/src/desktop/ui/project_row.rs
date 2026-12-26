//! One full-width target, with independent name, open and disk status regions.
use super::*;
use egui::{collapsing_header::CollapsingState, vec2};

#[derive(Default)]
pub(super) struct Row<'a> {
    pub kind: &'a str,
    pub name: &'a str,
    pub selected: bool,
    pub focused: bool,
    pub strong: bool,
    pub open: bool,
    pub dirty: bool,
    pub vcs: Option<&'a str>,
}

impl Row<'_> {
    pub fn show(&self, ui: &mut egui::Ui, id: egui::Id) -> egui::Response {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 18.));
        let r = ui.interact(rect, id, egui::Sense::click_and_drag());
        r.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Button,
                ui.is_enabled(),
                self.selected,
                self.name,
            )
        });
        let dark = ui.visuals().dark_mode;
        let fg = if self.selected || self.strong {
            if dark { Color32::WHITE } else { Color32::BLACK }
        } else {
            ui.visuals().text_color()
        };
        let p = ui.painter();
        let mut label = rect;
        label.min.x += 19.;
        if self.selected || self.focused || r.hovered() || self.strong {
            p.rect_filled(
                label,
                0.,
                if self.selected {
                    ui.visuals().selection.bg_fill
                } else if self.focused {
                    ui.visuals().widgets.inactive.bg_fill
                } else if r.hovered() {
                    ui.visuals().widgets.hovered.bg_fill
                } else {
                    ui.visuals().widgets.inactive.weak_bg_fill
                },
            );
        }
        surface::document_icon(p, insight::icon(&r).center(), self.kind, fg);
        let hover = r.hover_pos();
        let mut detail = None;
        if let Some(status) = self.vcs {
            label.max.x -= 18.;
            let center = label.right_center() + vec2(9., 0.);
            disk(p, center, status, fg, dark);
            if hover.is_some_and(|h| h.x >= label.right()) {
                detail = Some(format!(
                    "Git on disk · {status}{}",
                    if self.dirty { " · Unsaved edits" } else { "" }
                ));
            }
        }
        label.max.x -= 17.;
        if self.open || self.dirty {
            let c = label.right_center() + vec2(8., 0.);
            let color = if self.dirty {
                if dark {
                    Color32::LIGHT_RED
                } else {
                    Color32::DARK_RED
                }
            } else {
                fg
            };
            let at = |x, y| c + vec2(x, y);
            p.line(
                vec![
                    at(-4., -5.),
                    at(1., -5.),
                    at(4., -2.),
                    at(4., 5.),
                    at(-4., 5.),
                    at(-4., -5.),
                ],
                (1., color),
            );
            if self.dirty {
                p.line_segment([at(-2., 3.), at(2., -1.)], (2., color));
            }
            if detail.is_none() && hover.is_some_and(|h| h.x >= label.right()) {
                detail = Some(if self.dirty { "Unsaved edits" } else { "Open" }.to_owned());
            }
        }
        if self.dirty {
            label.max.x -= 9.;
            p.text(
                label.right_center(),
                egui::Align2::LEFT_CENTER,
                "*",
                egui::FontId::proportional(15.),
                fg,
            );
        }
        let text = egui::RichText::new(self.name).color(fg);
        let galley = egui::WidgetText::from(if self.strong { text.strong() } else { text })
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                (label.width() - 2.).max(1.),
                egui::TextStyle::Button,
            );
        let elided = galley.elided;
        p.with_clip_rect(label).galley(
            label.left_center() + vec2(1., -galley.size().y / 2.),
            galley,
            fg,
        );
        if let Some(hint) = detail {
            r.clone().on_hover_text(hint);
        } else if elided && hover.is_some_and(|h| h.x >= label.left()) {
            r.clone().on_hover_text(self.name);
        }
        r
    }
}

fn disk(p: &egui::Painter, c: Pos2, status: &str, fg: Color32, dark: bool) {
    let at = |x, y| c + vec2(x, y);
    let line = |x, y, u, v, color| {
        p.line_segment([at(x, y), at(u, v)], (2., color));
    };
    let amber = if dark { Color32::GOLD } else { Color32::BROWN };
    let blue = if dark {
        Color32::LIGHT_BLUE
    } else {
        Color32::DARK_BLUE
    };
    match status {
        "Clean" => {
            p.line(
                vec![at(-4., 0.), at(-1., 3.), at(5., -4.)],
                (
                    2.2,
                    if dark {
                        Color32::from_rgb(27, 210, 128)
                    } else {
                        Color32::DARK_GREEN
                    },
                ),
            );
        }
        "Conflict" => {
            let red = if dark {
                Color32::LIGHT_RED
            } else {
                Color32::DARK_RED
            };
            line(-4., -4., 4., 4., red);
            line(-4., 4., 4., -4., red);
        }
        "Modified" => line(-4., 4., 4., -4., amber),
        "Staged" | "Staged + modified" => {
            line(0., -5., 0., 3., blue);
            p.line(vec![at(-4., -1.), at(0., -5.), at(4., -1.)], (2., blue));
            if status != "Staged" {
                line(-5., 5., 5., 5., amber);
            }
        }
        "Ignored" => {
            p.circle_stroke(c, 5., (1., fg));
            line(-3., 3., 3., -3., fg);
        }
        "Standalone" => line(-4., 0., 4., 0., fg),
        "Untracked" => {
            line(-4., 0., 4., 0., amber);
            line(0., -4., 0., 4., amber);
        }
        _ => {
            p.text(
                c,
                egui::Align2::CENTER_CENTER,
                "?",
                egui::FontId::proportional(13.),
                fg,
            );
        }
    }
}

pub(super) fn indent<R>(
    ui: &mut egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let mut area = ui.available_rect_before_wrap();
    area.min.x += (area.width() - 105.).clamp(0., 14.);
    ui.scope_builder(egui::UiBuilder::new().id_salt(key).max_rect(area), body)
        .inner
}

pub(super) fn disclosure(
    ui: &mut egui::Ui,
    id: egui::Id,
    default: bool,
    search: bool,
    body: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> (egui::Response, bool) {
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, default);
    let row = indent(ui, id, body);
    let area = Rect::from_min_size(row.rect.min - vec2(14., 0.), vec2(14., 18.));
    let arrow = ui.interact(area, id.with("toggle"), egui::Sense::click());
    if !search && (arrow.clicked() || row.id == id && row.clicked()) {
        state.toggle(ui);
    }
    let expanded = search || state.is_open();
    if !search {
        state.store(ui.ctx());
    }
    let c = area.center();
    let vertices = if expanded {
        [(-4., -2.), (4., -2.), (0., 3.)]
    } else {
        [(-2., -4.), (-2., 4.), (3., 0.)]
    };
    ui.painter().add(egui::Shape::convex_polygon(
        vertices.map(|(x, y)| c + vec2(x, y)).to_vec(),
        ui.style().interact(&arrow).text_color(),
        Stroke::NONE,
    ));
    (row, expanded)
}

pub(super) fn folder(
    ui: &mut egui::Ui,
    name: &str,
    search: &str,
    default: bool,
    body: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let id = ui.make_persistent_id((name, !search.is_empty()));
    let (row, expanded) = disclosure(ui, id, default, !search.is_empty(), |ui| {
        Row {
            kind: "Folder",
            name,
            ..Default::default()
        }
        .show(ui, id)
    });
    if expanded {
        indent(ui, name, body);
    }
    row
}
pub(super) fn action(ui: &mut egui::Ui, kind: &str, label: &str) -> bool {
    let (_, rect) = ui.allocate_space(vec2(23., 23.));
    panel_tools::icon_button(ui, rect, label, |p, c, s| {
        surface::document_icon(p, c, kind, s.color)
    })
    .clicked()
}

#[test]
fn project_tree_narrow_row_keeps_name_icon_and_disk_columns_separate() {
    for width in [220., 440.] {
        let ctx = egui::Context::default();
        surface::install(&ctx);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 150.))),
                ..Default::default()
            },
            |ui| {
                let row = Row {
                    kind: "Schematic",
                    name: &"long_file".repeat(20),
                    selected: true,
                    focused: false,
                    strong: false,
                    open: true,
                    dirty: true,
                    vcs: Some("Clean"),
                }
                .show(ui, ui.make_persistent_id("doc"));
                assert_eq!(row.rect.width(), width);
                assert_eq!(row.rect.height(), 18.);
            },
        );
        output.textures_delta.clear();
        let texts = output
            .shapes
            .iter()
            .filter_map(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    Some((t, s.clip_rect))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert!(
            texts
                .iter()
                .any(|(t, _)| t.galley.text() == "*" && t.pos.x == width - 44.)
        );
        assert!(
            texts.iter().any(|(t, rect)| t.galley.elided
                && rect.left() >= 19.
                && rect.right() <= width - 44.)
        );
    }
}
