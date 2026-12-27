//! Physical rows and definition columns share one vertical scroll offset.
//! Page only the custom columns so the through span and foil labels stay put.
use super::*;
use egui::{Align2, FontId, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

pub(super) fn color(role: Role, rows: &[StackLayer]) -> Color32 {
    match role {
        Role::Mask(_) => Color32::from_rgb(33, 91, 53),
        Role::Gap(_) => Color32::from_rgb(85, 80, 65),
        Role::Foil(i) if rows[i].plane.is_some() => Color32::from_rgb(114, 60, 39),
        Role::Foil(_) => Color32::from_rgb(148, 75, 34),
    }
}

#[derive(Debug)]
struct Column {
    definition: Option<(usize, usize)>,
    first: usize,
    last: Option<usize>,
    laser: bool,
    placed: usize,
}

impl Column {
    fn title(&self, count: usize) -> String {
        let Some(j) = self.last else {
            return "Invalid".into();
        };
        let kind = if self.laser {
            "Laser"
        } else if self.first == 0 && j + 1 == count {
            "Thru"
        } else if self.first == 0 || j + 1 == count {
            "Blind"
        } else {
            "Buried"
        };
        format!("{kind} {}:{}", self.first + 1, j + 1)
    }
}

fn columns(rows: &[StackLayer], s: &ProjectState) -> Vec<Column> {
    let b = &s.pcb.board;
    let mut hits = HashMap::new();
    for (mask, laser) in s.pcb.vias.iter().map(|v| (v.layer_mask, b.laser(v))).chain(
        b.primitives
            .iter()
            .filter(|p| p.kind == eda_model::primitive::Kind::Via)
            .map(|p| (p.via_mask(b), p.via_micro)),
    ) {
        *hits.entry((mask, laser)).or_insert(0) += 1;
    }
    let mut out = vec![Column {
        definition: None,
        first: 0,
        last: Some(rows.len() - 1),
        laser: false,
        placed: hits.remove(&(3, false)).unwrap_or(0),
    }];
    let index = |l| rows.iter().position(|r| r.layer == l);
    for (i, r) in rows.iter().enumerate() {
        for (k, v) in r.via_types.iter().enumerate() {
            let last = index(v.end).filter(|&j| j > i && (!v.micro || j == i + 1));
            if i == 0 && last == Some(rows.len() - 1) && !v.micro {
                out[0].definition = Some((i, k));
                continue;
            }
            let placed = last
                .and_then(|j| {
                    let mask = if i == 0 && j + 1 == rows.len() {
                        3
                    } else {
                        rows[i..=j].iter().fold(0, |m, r| m | r.layer.bit())
                    };
                    if b.terminals(mask) == Some([r.layer, v.end]) {
                        hits.remove(&(mask, v.micro))
                    } else {
                        None
                    }
                })
                .unwrap_or(0);
            out.push(Column {
                definition: Some((i, k)),
                first: i,
                last,
                laser: v.micro,
                placed,
            });
        }
    }
    // Imported holes may have no definition, or use a different process.
    // Never draw a formerly contiguous bore across a newly inserted foil.
    let mut rest = hits.into_iter().collect::<Vec<_>>();
    rest.sort_by_key(|(key, _)| *key);
    for ((mask, laser), placed) in rest {
        let span = b
            .terminals(mask)
            .and_then(|[a, z]| Some((index(a)?, index(z)?)))
            .filter(|&(i, j)| {
                i < j
                    && (!laser || j == i + 1)
                    && (mask == 3 || rows[i..=j].iter().fold(0, |m, r| m | r.layer.bit()) == mask)
            });
        out.push(Column {
            definition: None,
            first: span.map_or(0, |p| p.0),
            last: span.map(|p| p.1),
            laser,
            placed,
        });
    }
    out
}

pub(super) fn show(ui: &mut egui::Ui, e: &mut Editor, s: &ProjectState, height: f32) {
    let rows = &e.draft.rows;
    let cols = columns(rows, s);
    let width = ui.available_width();
    let w = (width - 12.).max(266.);
    let cw = (w * 0.28).clamp(88., 108.);
    let label = (w - 2. * cw).clamp(90., 228.);
    let capacity = (((w - label) / cw).floor() as usize)
        .saturating_sub(1)
        .max(1);
    let max = cols.len().saturating_sub(1 + capacity);
    // Reveal a new selection, and keep it visible if Properties or a resize
    // reduces the page width. Respect manual paging away from the selection.
    if let Some(selected) = e.via
        && let Some(index) = cols
            .iter()
            .skip(1)
            .position(|c| c.definition == Some(selected))
        && (e.via != e.last_section_selection
            || (capacity < e.section_capacity
                && (e.first_column..e.first_column + e.section_capacity).contains(&index)))
    {
        e.first_column = e
            .first_column
            .clamp((index + 1).saturating_sub(capacity), index);
    }
    e.last_section_selection = e.via;
    e.section_capacity = capacity;
    e.first_column = e.first_column.min(max);
    ui.horizontal(|ui| {
        if max > 0 {
            if ui
                .add_enabled(e.first_column > 0, egui::Button::new("<"))
                .on_hover_text("Previous via types")
                .clicked()
            {
                e.first_column -= 1
            }
            ui.label(format!(
                "{}–{} / {}",
                e.first_column + 1,
                e.first_column + capacity,
                cols.len() - 1
            ));
            if ui
                .add_enabled(e.first_column < max, egui::Button::new(">"))
                .on_hover_text("Next via types")
                .clicked()
            {
                e.first_column += 1
            }
        }
        let caption = if width < 310. {
            "Not to scale"
        } else {
            "Schematic · not to scale"
        };
        ui.label(caption).on_hover_text(
            "Physical order only. Counts include placed vias of this span and process.",
        );
    });
    let visible = std::iter::once(&cols[0])
        .chain(cols.iter().skip(e.first_column + 1).take(capacity))
        .collect::<Vec<_>>();
    let font = FontId::proportional(12.);
    let h = 20.;
    let left = ui.cursor().left();
    let x = |i: usize| left + label + i as f32 * cw;
    let size = x(visible.len()) - left;
    let (header, _) = ui.allocate_exact_size(vec2(size, 38.), Sense::hover());
    let selected = |c: &Column, v| c.definition.is_some() && c.definition == v;
    let highlight = Color32::from_rgb(129, 202, 255);
    ui.painter().text(
        header.left_center(),
        Align2::LEFT_CENTER,
        "#   Layer / Type",
        font.clone(),
        Color32::WHITE,
    );
    for (i, c) in visible.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(x(i), header.top()), vec2(cw - 1., header.height()));
        let mut text = c.title(rows.len());
        let state = if c.definition.is_some() {
            "Def · "
        } else {
            ""
        };
        let hint = if let Some(j) = c.last {
            format!(
                "{} to {} · {} · {} placed",
                rows[c.first].name,
                rows[j].name,
                if c.laser { "Laser" } else { "Mechanical" },
                c.placed
            )
        } else {
            "Invalid span in draft. Check layer order and laser adjacency.".into()
        };
        let response = ui
            .interact(
                rect,
                ui.scope_id().with(("via-header", i)),
                if c.definition.is_some() {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            )
            .on_hover_text(hint);
        if response.clicked() {
            e.via = c.definition
        }
        let active = selected(c, e.via);
        let bg = if active {
            Color32::from_rgb(46, 97, 144)
        } else if response.hovered() {
            Color32::from_gray(82)
        } else {
            Color32::from_gray(55)
        };
        ui.painter().rect_filled(rect, 2., bg);
        text.push_str(&format!("\n{state}{} placed", c.placed));
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            font.clone(),
            if c.last.is_none() {
                Color32::LIGHT_RED
            } else {
                Color32::WHITE
            },
        );
    }
    let n = rows.len();
    egui::ScrollArea::vertical()
        .id_salt("section")
        .max_height((height * 0.58 - 40.).max(48.))
        .min_scrolled_height(32.)
        .show(ui, |ui| {
            let (body, _) =
                ui.allocate_exact_size(vec2(size, (2 * n + 1) as f32 * h), Sense::hover());
            let y = |k: usize| body.top() + k as f32 * h;
            for k in 0..=2 * n {
                let rect = Rect::from_min_size(pos2(left, y(k)), vec2(size, h - 1.));
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let (role, name) = if k == 0 {
                    (Role::Mask(0), "Top Solder Mask".into())
                } else if k == 2 * n {
                    (Role::Mask(1), "Bottom Solder Mask".into())
                } else if k % 2 == 0 {
                    (Role::Gap(k / 2 - 1), format!("D{}   Dielectric", k / 2))
                } else {
                    let r = &rows[k / 2];
                    let kind = if k == 1 {
                        "Top"
                    } else if k == 2 * n - 1 {
                        "Bottom"
                    } else if r.plane.is_some() {
                        "Plane"
                    } else {
                        "Signal"
                    };
                    (
                        Role::Foil(k / 2),
                        format!("{:02}   {kind}   {}", k / 2 + 1, r.name),
                    )
                };
                ui.painter().rect_filled(rect, 0., color(role, rows));
                let cell = rect.with_max_x(x(0) - 2.);
                ui.painter().with_clip_rect(cell).text(
                    cell.left_center() + vec2(3., 0.),
                    Align2::LEFT_CENTER,
                    &name,
                    font.clone(),
                    Color32::WHITE,
                );
                ui.interact(cell, ui.scope_id().with(("stack-name", k)), Sense::hover())
                    .on_hover_text(name);
            }
            for (i, c) in visible.iter().enumerate() {
                let rect = Rect::from_min_size(pos2(x(i), body.top()), vec2(cw, body.height()));
                let painter = ui.painter();
                painter.vline(x(i), body.y_range(), Stroke::new(1., Color32::BLACK));
                if let Some(j) = c.last {
                    let center = rect.center().x;
                    let land = Color32::from_rgb(245, 189, 128);
                    let bore = Rect::from_x_y_ranges(
                        center - 9. ..=center + 9.,
                        y(2 * c.first + 1)..=y(2 * j + 2) - 1.,
                    );
                    painter.rect(
                        bore,
                        0.,
                        land,
                        Stroke::new(1., Color32::BLACK),
                        StrokeKind::Inside,
                    );
                    for layer in [c.first, j] {
                        painter.rect_filled(
                            Rect::from_center_size(
                                pos2(center, y(2 * layer + 1) + h / 2.),
                                vec2(46., h - 2.),
                            ),
                            0.,
                            land,
                        );
                    }
                    painter.rect_filled(bore.shrink2(vec2(5., 0.)), 0., Color32::from_gray(43));
                }
                if c.definition.is_some() {
                    let response = ui
                        .interact(
                            rect,
                            ui.scope_id().with(("section-type", i)),
                            Sense::click(),
                        )
                        .on_hover_text(c.title(n));
                    if response.clicked() {
                        e.via = c.definition
                    }
                    if selected(c, e.via) || response.hovered() {
                        ui.painter().rect(
                            rect,
                            0.,
                            Color32::from_black_alpha(45),
                            Stroke::new(if selected(c, e.via) { 2. } else { 1. }, highlight),
                            StrokeKind::Inside,
                        );
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_follows_physical_order_process_and_draft_history() {
        let mut s = eda_engine::fixture::power_io();
        let mut rows = preset(64);
        rows.swap(59, 62);
        rows[59].via_types.push(ViaType {
            end: Layer::Inner(60),
            micro: true,
            lands_um: vec![],
        });
        rows[2].via_types.push(ViaType {
            end: Layer::Inner(6),
            micro: false,
            lands_um: vec![],
        });
        s.pcb.board.stack = rows.clone();
        let mut via = eda_model::Via {
            id: Id::new_v4(),
            net_id: Id::new_v4(),
            position: Default::default(),
            diameter: 300000,
            drill: 100000,
            layer_mask: (1 << 63) | (1 << 61),
            micro: None,
            diameter_nm: None,
            drill_nm: None,
            protection: Default::default(),
            locked: false,
            testpoints: [false; 4],
            tented: [false; 2],
        };
        s.pcb.vias = vec![via.clone()];
        via.micro = Some(false);
        s.pcb.vias.push(via);
        let mut editor = Editor::default();
        editor.draft.rows = rows;
        let current = columns(&editor.draft.rows, &s);
        assert_eq!(current.len(), 4);
        assert_eq!(current[0].title(64), "Thru 1:64");
        assert_eq!(current[1].placed, 0);
        assert_eq!(current[2].title(64), "Laser 60:61");
        assert_eq!(current[2].placed, 1);
        assert_eq!(current[3].title(64), "Buried 60:61");
        assert!(current[3].definition.is_none());
        let before = editor.draft.clone();
        editor.draft.rows.swap(60, 61);
        editor.record(before);
        let bad = columns(&editor.draft.rows, &s);
        assert!(bad[2..].iter().all(|c| c.last.is_none()));
        editor.history(false);
        assert_eq!(columns(&editor.draft.rows, &s)[2].placed, 1);
        editor.history(true);
        assert!(columns(&editor.draft.rows, &s)[2].last.is_none());
    }

    #[test]
    fn resizing_keeps_visible_laser_selected_without_overriding_manual_paging() {
        let mut s = eda_engine::fixture::power_io();
        s.pcb.vias.clear();
        let mut editor = Editor::default();
        editor.draft.rows = preset(64);
        for first in [1, 2, 3, 62] {
            editor.draft.rows[first].via_types.push(ViaType {
                end: Layer::BottomCopper,
                micro: first == 62,
                lands_um: vec![],
            });
        }
        editor.via = Some((62, 0));
        let ctx = egui::Context::default();
        let frame = |editor: &mut Editor, width| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(width, 480.))),
                    ..Default::default()
                },
                |ui| show(ui, editor, &s, 480.),
            );
            output.textures_delta.clear();
            output.shapes.iter().any(|item|matches!(&item.shape, egui::Shape::Text(t) if t.galley.text().starts_with("Laser 63:64")))
        };
        assert!(frame(&mut editor, 960.));
        assert!(frame(&mut editor, 600.));
        assert!(frame(&mut editor, 300.));
        assert!(frame(&mut editor, 600.));
        editor.first_column = 0;
        assert!(!frame(&mut editor, 600.));
        assert!(!frame(&mut editor, 300.));
        assert_eq!(editor.via, Some((62, 0)));
    }

    #[test]
    fn narrow_and_scaled_headers_stay_in_bounds_with_many_definitions() {
        let mut s = eda_engine::fixture::power_io();
        s.pcb.vias.clear();
        let mut editor = Editor::default();
        let rows = &mut editor.draft.rows;
        *rows = preset(64);
        rows[0].name = "Long foil name ".repeat(60);
        for (i, row) in rows.iter_mut().enumerate().take(63).skip(1) {
            row.via_types.push(ViaType {
                end: Layer::BottomCopper,
                micro: i == 62,
                lands_um: vec![],
            });
        }
        let original = editor.draft.clone();
        for (width, scale) in [(300., 1.), (380., 1.5), (960., 2.)] {
            let ctx = egui::Context::default();
            let screen = Rect::from_min_size(pos2(0., 0.), vec2(width, 480.));
            let mut input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            editor.first_column = usize::MAX;
            let mut output = ctx.run_ui(input, |ui| show(ui, &mut editor, &s, 480.));
            output.textures_delta.clear();
            let mut headers = Vec::new();
            for item in output.shapes {
                if let egui::Shape::Text(text) = item.shape
                    && text.galley.text().contains("placed")
                {
                    let rect = Rect::from_min_size(text.pos, text.galley.size());
                    assert!(screen.contains_rect(rect), "{rect:?}");
                    assert!(
                        headers.iter().all(|(_, other)| !rect.intersects(*other)),
                        "{rect:?} overlaps {headers:?}"
                    );
                    headers.push((text.galley.text().to_owned(), rect));
                }
            }
            assert!(headers.first().unwrap().0.starts_with("Thru 1:64"));
            assert!(headers.last().unwrap().0.starts_with("Laser 63:64"));
            assert!(editor.draft == original && editor.undo.is_empty());
        }
    }
}
