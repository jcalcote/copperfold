//! Project-only style edits. No provider lookup or footprint replacement.
use super::*;
use crate::desktop::surface;
use eda_engine::appearance::{Edit, body_candidate};
use eda_model::schematic::{Symbol, SymbolStroke};

struct Row {
    frame_id: Option<Id>,
    before: Symbol,
    after: Symbol,
    title: String,
    placements: Vec<String>,
    reason: &'static str,
    suggested: bool,
    review: bool,
    include: bool,
    index: usize,
}
impl Row {
    fn changes(&self) -> impl Iterator<Item = &SymbolStroke> {
        self.after
            .artwork
            .iter()
            .zip(&self.before.artwork)
            .filter(|(a, b)| a != b)
            .map(|(a, _)| a)
    }
    fn matches(&self, search: &str) -> bool {
        search.is_empty()
            || self.title.to_lowercase().contains(search)
            || self
                .placements
                .iter()
                .any(|n| n.to_lowercase().contains(search))
    }
    fn changed(&self) -> bool {
        self.changes().next().is_some()
    }
}
pub(super) struct Styles {
    revision: ProjectRevision,
    rows: Vec<Row>,
    selected: usize,
    message: String,
    search: String,
    batch: bool,
}

impl DesktopApp {
    pub(super) fn edit_styles(&mut self, family: Option<Id>) {
        let (Some(state), Some(revision)) = (&self.state, self.revision) else {
            return;
        };
        let schematic = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        let mut placed = HashMap::<Id, Vec<String>>::new();
        for c in &schematic.components {
            let name = if c.part_options.local_colors.is_some() {
                format!("{} (local colors)", c.designator)
            } else {
                c.designator.clone()
            };
            placed.entry(c.symbol_id).or_default().push(name);
        }
        let mut rows = Vec::new();
        for symbol in &state.symbols.symbols {
            if family.is_some_and(|id| symbol.unit.map_or(symbol.id, |u| u.family) != id) {
                continue;
            }
            let candidate = body_candidate(symbol);
            let frame = eda_engine::appearance::body_frame(symbol);
            let frame_id = frame.as_ref().map(|f| symbol.artwork[f.sides[0]].id);
            let before = frame
                .as_ref()
                .map_or_else(|| symbol.clone(), |f| f.joined_for_display(symbol));
            let mut after = before.clone();
            let index = if frame.is_some() {
                0
            } else {
                candidate.map_or(0, |c| c.index)
            };
            let suggested = family.is_none() && candidate.is_ok_and(|c| !c.review_only);
            let reason = match candidate {
                Ok(c) if c.frame && c.review_only => "Joined outline · review manually",
                Ok(c) if c.review_only => "Source specifies no fill · review manually",
                Ok(c) if c.frame => "Enclosing rectangle · joined sides",
                Ok(_) => "Enclosing rectangle",
                Err(reason) => reason,
            };
            let review = family.is_none() && candidate.is_ok_and(|c| c.review_only);
            if suggested || review {
                let g = &mut after.artwork[index];
                g.filled = true;
                g.ink.background = true;
                g.ink.frame_fill = frame_id.is_some();
            }
            let title = symbol.unit.map_or_else(
                || symbol.name.clone(),
                |u| format!("{} · {}", symbol.name, u.label()),
            );
            rows.push(Row {
                frame_id,
                before,
                after,
                title,
                placements: placed.remove(&symbol.id).unwrap_or_default(),
                reason,
                suggested,
                review,
                include: suggested,
                index,
            });
        }
        rows.sort_by(|a, b| {
            (!a.suggested, !a.review, &a.title).cmp(&(!b.suggested, !b.review, &b.title))
        });
        if rows.is_empty() {
            self.status = "No project symbols to review".into();
        } else {
            self.styles = Some(Styles {
                revision,
                rows,
                selected: 0,
                message: String::new(),
                search: String::new(),
                batch: family.is_none(),
            });
        }
    }

    pub(super) fn styles_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.styles.take() else {
            return;
        };
        let stale = Some(draft.revision) != self.revision;
        let mut apply = false;
        let modal = surface::dialog(ctx,"project symbol styles").show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 50.).clamp(340., 850.));
            ui.heading(if draft.batch {
                "Normalize Symbol Fills"
            } else {
                "Edit Symbol Appearance"
            });
            if draft.batch {
                let suggested = draft.rows.iter().filter(|r| r.suggested).count();
                let manual = draft.rows.iter().filter(|r| r.review).count();
                let skipped = draft.rows.len() - suggested - manual;
                ui.label(format!("{suggested} suggested   ·   {manual} hollow outlines (opt in)   ·   {skipped} skipped"));
            }
            let height = (ctx.content_rect().height() - 180.).clamp(220., 455.);
            egui::ScrollArea::vertical()
                .id_salt("style content")
                .max_height(height + 12.)
                .show(ui, |ui| {
                    ui.set_min_height(height);
                    if draft.batch || draft.rows.len() > 1 {
                        ui.horizontal_top(|ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width() * 0.32, height),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| draft.list(ui, height),
                            );
                            ui.separator();
                            ui.vertical(|ui| {
                                if draft.rows[draft.selected].matches(&draft.search.trim().to_lowercase()){
                                    draft.rows[draft.selected].editor(ui);
                                }else{ui.label("No matching symbols");}
                            });
                        });
                    } else {
                        draft.rows[0].editor(ui);
                    }
                });
            ui.separator();
            let count = draft
                .rows
                .iter()
                .filter(|r| r.include && r.changed())
                .count();
            if stale {
                ui.colored_label(
                    Color32::ORANGE,
                    "Project changed. Cancel and reopen to review the latest symbols.",
                );
            } else if !draft.message.is_empty() {
                ui.label(&draft.message);
            }
            ui.horizontal(|ui| {
                apply = ui
                    .add_enabled(
                        !stale && count > 0,
                        egui::Button::new(format!("Apply ({count})")),
                    )
                    .clicked();
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
                let search=draft.search.trim().to_lowercase();
                let hidden=draft.rows.iter().filter(|r|r.include && r.changed() && !r.matches(&search)).count();
                if hidden>0{ ui.colored_label(Color32::ORANGE,format!("{hidden} checked outside search. Apply includes all checked symbols.")); }
                else{ui.label("Checked symbols update all their placements.");}
            });
        });
        if apply {
            let edits = draft
                .rows
                .iter()
                .filter(|r| r.include)
                .flat_map(|row| {
                    row.changes().map(|g| {
                        if Some(g.id) == row.frame_id {
                            Edit::Frame {
                                symbol_id: row.before.id,
                                ink: g.ink,
                                filled: g.filled,
                            }
                        } else {
                            Edit::Graphic {
                                id: g.id,
                                ink: g.ink,
                                filled: g.filled,
                            }
                        }
                    })
                })
                .collect();
            if self.execute_result(Command::SetSchematicAppearance { edits }) {
                self.status =
                    "Symbol appearance updated · Save All to write the project library".into();
                return;
            }
            draft.message = self.status.clone();
        }
        if !modal.should_close() {
            self.styles = Some(draft);
        }
    }
}
impl Styles {
    fn list(&mut self, ui: &mut egui::Ui, height: f32) {
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Symbol or designator")
                .desired_width(ui.available_width()),
        );
        let search = self.search.trim().to_lowercase();
        if !self.rows[self.selected].matches(&search)
            && let Some(i) = self.rows.iter().position(|r| r.matches(&search))
        {
            self.selected = i;
        }
        if self.batch {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Check suggested").clicked() {
                    for r in &mut self.rows {
                        if r.suggested && r.matches(&search) {
                            r.include = r.changed()
                        }
                    }
                }
                if ui.button("Check hollow").on_hover_text("Include hollow source bodies and joined outlines matching this search. Review before applying.").clicked(){
                    for r in &mut self.rows{
                        if r.review && r.matches(&search){r.include=r.changed();}
                    }
                }
                if ui.button("Uncheck all").clicked() {
                    for r in &mut self.rows {
                        r.include = false;
                    }
                }
            });
        }
        egui::ScrollArea::vertical()
            .id_salt("style rows")
            .max_height(height - 82.)
            .show(ui, |ui| {
                for (i, row) in self.rows.iter_mut().enumerate() {
                    if !row.matches(&search) {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        let changed = row.changed();
                        ui.add_enabled(changed, egui::Checkbox::without_text(&mut row.include));
                        let name = format!(
                            "{} ({}){}",
                            row.title,
                            row.placements.len(),
                            if row.review { " · hollow" } else { "" }
                        );
                        if ui
                            .add(egui::Button::selectable(i == self.selected, &name).truncate())
                            .on_hover_text(format!("{name} · {}", row.reason))
                            .clicked()
                        {
                            self.selected = i;
                        }
                    });
                }
            });
    }
}

impl Row {
    fn editor(&mut self, ui: &mut egui::Ui) {
        ui.strong(&self.title);
        let source = self
            .before
            .import
            .as_ref()
            .map_or("Project", |o| &o.provider);
        ui.label(format!("{source} · {}", self.reason));
        let places = format!(
            "Placements ({})  {}",
            self.placements.len(),
            self.placements.join(", ")
        );
        ui.add(egui::Label::new(&places).truncate())
            .on_hover_text(&places);
        ui.columns(2, |cols| {
            preview(&mut cols[0], "Original", &self.before, None);
            if let Some(index) = preview(&mut cols[1], "Preview", &self.after, Some(self.index)) {
                self.index = index;
            }
        });
        if self.after.artwork.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("stroke")
                .selected_text(format!(
                    "Graphic {} of {}",
                    self.index + 1,
                    self.after.artwork.len()
                ))
                .show_ui(ui, |ui| {
                    for (i, g) in self.after.artwork.iter().enumerate() {
                        ui.selectable_value(
                            &mut self.index,
                            i,
                            format!("Graphic {} · {} points", i + 1, g.vertices.len()),
                        );
                    }
                });
            if ui.button("Reset symbol").clicked() {
                self.after.clone_from(&self.before);
                self.include = false;
            }
        });
        let g = &mut self.after.artwork[self.index];
        let old = g.clone();
        colors::graphic(ui, g);
        if Some(g.id) == self.frame_id {
            g.ink.frame_fill = g.filled;
        }
        if *g != old {
            self.include = self.changed();
        }
        if self.changed() {
            ui.checkbox(&mut self.include, "Include this symbol");
        }
    }
}

pub(super) fn preview(
    ui: &mut egui::Ui,
    label: &str,
    s: &Symbol,
    select: Option<usize>,
) -> Option<usize> {
    ui.label(label);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3., rgb(Palette::get(&painter).paper));
    let mut points = s
        .artwork
        .iter()
        .flat_map(|g| g.vertices.iter().copied())
        .chain(s.pins.iter().filter(|p| !p.hidden).map(|p| p.position))
        .chain(s.annotations.iter().map(|t| t.position));
    let mut min = points.next()?;
    let mut max = min;
    for p in points {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    }
    let view = View {
        pcb_origin: None,
        rect,
        camera: Camera::fit(
            rect.shrink(7.),
            (
                Point::new(
                    min.x.saturating_sub(grid_native_step(0.65)),
                    min.y.saturating_sub(grid_native_step(1.35)),
                ),
                Point::new(
                    max.x.saturating_add(grid_native_step(0.65)),
                    max.y.saturating_add(grid_native_step(1.35)),
                ),
            ),
        ),
    };
    draw_symbol(
        &painter,
        &view,
        s,
        Point::new(0, 0),
        (0, false),
        ("", "", None),
        None,
    );
    let index = select?;
    if let Some(g) = s.artwork.get(index) {
        for p in g.vertices.iter().take(8) {
            painter.circle_stroke(
                view.screen(*p),
                3.,
                Stroke::new(1., Color32::from_rgb(202, 98, 0)),
            );
        }
    }
    if !response.clicked() {
        response.on_hover_text("Click a line to select its graphic");
        return None;
    }
    let pos = response.interact_pointer_pos()?;
    let mut best = 8.;
    let mut hit = None;
    for (i, g) in s.artwork.iter().enumerate() {
        for pair in g.vertices.windows(2) {
            let a = view.screen(pair[0]);
            let v = view.screen(pair[1]) - a;
            let t = ((pos - a).dot(v) / v.length_sq().max(0.0001)).clamp(0., 1.);
            let dist = pos.distance(a + v * t);
            if dist < best {
                best = dist;
                hit = Some(i);
            }
        }
    }
    hit
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_draws_body_color_and_ignores_collapsed_outline() {
        let mut symbol = eda_engine::library::authoring::blank().symbol;
        let mut collapsed = symbol.artwork[0].clone();
        collapsed.vertices.fill(Point::new(0, 0));
        collapsed.filled = false;
        collapsed.ink = Default::default();
        symbol.artwork.push(collapsed);
        let ctx = egui::Context::default();
        for filled in [false, true] {
            symbol.artwork[0].filled = filled;
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(350., 210.))),
                    ..Default::default()
                },
                |ui| {
                    preview(ui, "Preview", &symbol, Some(0));
                },
            );
            frame.textures_delta.clear();
            let mut body = false;
            for clipped in ctx.tessellate(frame.shapes, frame.pixels_per_point) {
                if let egui::epaint::Primitive::Mesh(mesh) = clipped.primitive {
                    for vertex in mesh.vertices {
                        assert!(vertex.pos.is_finite());
                        body |= vertex.color == rgb(Palette::default().body);
                    }
                }
            }
            assert_eq!(body, filled);
        }
    }

    #[test]
    #[ignore = "set CF_SYMBOL_PREVIEWS to the local check_kicad_corpus.py --previews file"]
    fn preview_corpus() {
        use std::io::BufRead;
        let input = std::fs::File::open(std::env::var("CF_SYMBOL_PREVIEWS").unwrap()).unwrap();
        let ctx = egui::Context::default();
        let (mut total, mut eligible, mut hits, mut wrong, mut hollow) = (0, 0, 0, 0, 0);
        for line in std::io::BufReader::new(input).lines() {
            let original: Symbol = serde_json::from_str(&line.unwrap()).unwrap();
            let mut legacy = original.clone();
            // Hide the source fill, then compare recognition to the original
            // primitive identity. Never count an existing fill as a discovery.
            for g in &mut legacy.artwork {
                if g.ink.background {
                    g.filled = false;
                    g.ink = Default::default();
                    if g.vertices.first() != g.vertices.last() {
                        g.vertices.push(g.vertices[0]);
                    }
                }
            }
            if original.artwork.iter().any(|g| g.ink.background) {
                eligible += 1;
            }
            if let Ok(body) = body_candidate(&legacy) {
                if body.review_only {
                    hollow += 1;
                } else {
                    if original.artwork[body.index].ink.background {
                        hits += 1;
                    } else {
                        wrong += 1;
                    }
                    if body.frame {
                        legacy = eda_engine::appearance::body_frame(&legacy)
                            .unwrap()
                            .joined(&legacy);
                    }
                    let g = &mut legacy.artwork[body.index];
                    g.filled = true;
                    g.ink.background = true;
                }
            }
            render_pair(&ctx, &original, &legacy);
            total += 1;
        }
        eprintln!(
            "Rendered {total} drawings, {eligible} with source backgrounds. Recovered {hits}, missed {}, mismatches {wrong}, hollow review {hollow}",
            eligible - hits
        );
        assert!(total > 0 && hits > 0);
        assert_eq!(wrong, 0);
    }

    fn render_pair(ctx: &egui::Context, original: &Symbol, legacy: &Symbol) {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(660., 240.))),
                ..Default::default()
            },
            |ui| {
                ui.columns(2, |cols| {
                    preview(&mut cols[0], "Original", original, None);
                    preview(&mut cols[1], "Preview", legacy, None);
                });
            },
        );
        output.textures_delta.clear();
        let shapes = ctx.tessellate(output.shapes, output.pixels_per_point);
        assert!(!shapes.is_empty());
        for shape in shapes {
            if let egui::epaint::Primitive::Mesh(mesh) = shape.primitive {
                assert!(
                    mesh.is_valid() && mesh.vertices.iter().all(|v| v.pos.is_finite()),
                    "{}",
                    original.name
                );
            }
        }
    }

    #[test]
    #[ignore = "set CF_LIBREPCB to a local LibrePCB library collection"]
    fn preview_librepcb() {
        let source =
            eda_engine::library::open_source("librepcb", &std::env::var("CF_LIBREPCB").unwrap())
                .unwrap();
        let ctx = egui::Context::default();
        let (mut rendered, mut skipped, mut review) = (0, 0, 0);
        for offset in (0..).step_by(100) {
            let page = source.search_page("", offset).unwrap();
            if page.is_empty() {
                break;
            }
            for entry in page {
                let Ok(part) = source.resolve(&entry.key) else {
                    skipped += 1;
                    continue;
                };
                let original = part.symbol;
                let mut styled = original.clone();
                if let Ok(c) = body_candidate(&original) {
                    if c.frame {
                        styled = eda_engine::appearance::body_frame(&original)
                            .unwrap()
                            .joined(&original);
                    } else {
                        assert!(c.review_only, "a hollow source must require opt-in");
                    }
                    review += usize::from(c.review_only);
                    let g = &mut styled.artwork[c.index];
                    g.ink.background = true;
                    g.filled = true;
                }
                render_pair(&ctx, &original, &styled);
                rendered += 1;
            }
        }
        eprintln!(
            "LibrePCB rendered {rendered}, opt-in outlines {review}, unresolved devices {skipped}"
        );
        assert!(rendered > 0);
    }
}
