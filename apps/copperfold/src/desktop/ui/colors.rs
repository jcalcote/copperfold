use super::*;
use crate::desktop::surface;
use eda_engine::appearance::{self, Edit};
use eda_model::schematic::{Rgb, SymbolStroke};

#[derive(Default)]
pub(super) struct Colors {
    pub wires: HashMap<Id, Rgb>,
    pub board: HashMap<Id, Color32>,
    pub hide_board: bool,
    custom: Rgb,
    enable_override: Option<Rgb>,
    recovery: Option<Recovery>,
}
#[derive(Default)]
struct Recovery {
    path: String,
    review: Option<appearance::RecoveryReview>,
    message: String,
    rows: Vec<(bool, String, Vec<Edit>)>,
    revision: Option<ProjectRevision>,
}

impl Recovery {
    fn scan(&mut self, s: &ProjectState, revision: Option<ProjectRevision>) {
        self.rows.clear();
        self.revision = revision;
        self.review = None;
        let review = match appearance::recovery_review(s, self.path.trim()) {
            Err(e) => {
                self.message = format!("Cannot read KiCad source · {e}");
                return;
            }
            Ok(edits) => edits,
        };
        let edits = review.edits.clone();
        self.review = Some(review);
        let count = edits.len();
        let mut by_id: HashMap<_, _> = edits
            .into_iter()
            .filter_map(|edit| match edit {
                Edit::Graphic { id, .. } => Some((id, edit)),
                _ => None,
            })
            .collect();
        for sym in &s.symbols.symbols {
            let matches: Vec<_> = sym
                .artwork
                .iter()
                .filter_map(|g| by_id.remove(&g.id))
                .collect();
            if matches.is_empty() {
                continue;
            }
            let names = s
                .schematic
                .components
                .iter()
                .filter(|c| c.symbol_id == sym.id)
                .map(|c| c.designator.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let label = format!("{}  {}  · Fills ({})", sym.name, names, matches.len());
            self.rows.push((true, label, matches));
        }
        self.message = if count == 0 {
            "No matching missing fills in this source".into()
        } else {
            format!("Missing fills ({count}). Each checked symbol updates all its placements.")
        };
    }
}

impl Colors {
    pub fn refresh(&mut self, s: &ProjectState) {
        self.wires = appearance::resolved(s);
        self.board = s
            .pcb
            .nets
            .iter()
            .filter_map(|n| Some((n.id, rgb(n.color?))))
            .collect();
    }
}
fn optional(ui: &mut egui::Ui, title: &str, color: &mut Option<Rgb>, default: Rgb) {
    let mut enabled = color.is_some();
    if ui.checkbox(&mut enabled, title).changed() {
        *color = enabled.then_some(default);
    }
    if let Some(c) = color {
        palette::edit(ui, title, c);
    }
}

pub(super) fn joined_controls(ui: &mut egui::Ui, symbol: &mut eda_model::Symbol) {
    if let Some(frame) = appearance::body_frame(symbol) {
        let mut joined = frame.graphic(symbol);
        let before = (joined.ink, joined.filled);
        ui.label("Joined outline");
        ui.push_id("joined frame", |ui| graphic(ui, &mut joined));
        if (joined.ink, joined.filled) != before {
            frame.set_style(symbol, joined.ink, joined.filled);
        }
    }
}

pub(super) fn graphic(ui: &mut egui::Ui, g: &mut SymbolStroke) {
    if g.ink.frame_fill && !g.filled {
        ui.weak("Joined outline · choose Outline only above to edit sides");
        return;
    }
    let p = Palette::get(ui.painter());
    ui.push_id(("ink", g.id), |ui| {
        let mut mode = if !g.filled {
            0
        } else if g.ink.background {
            1
        } else {
            2
        };
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut mode, 0, "Outline only");
            ui.add_enabled_ui(g.vertices.len() >= 3, |ui| {
                ui.selectable_value(&mut mode, 1, "Body fill");
                ui.selectable_value(&mut mode, 2, "Solid ink");
            });
        });
        if mode == 0 && g.filled && g.vertices.first() != g.vertices.last() {
            g.vertices.push(g.vertices[0]);
        }
        g.filled = mode != 0;
        g.ink.background = mode == 1;
        optional(
            ui,
            "Line color",
            &mut g.ink.line,
            if mode == 1 { p.outline } else { p.art },
        );
        if g.filled {
            optional(
                ui,
                "Fill color",
                &mut g.ink.fill,
                if mode == 1 { p.body } else { p.art },
            );
        } else {
            g.ink.fill = None;
        }
    });
}
impl DesktopApp {
    fn apply_color(&mut self, edit: Edit) {
        self.execute(Command::SetSchematicAppearance { edits: vec![edit] });
    }
    pub(super) fn component_colors(&mut self, ui: &mut egui::Ui, c: &eda_model::Component) {
        ui.push_id(("colors", c.id), |ui| {
            let mut colors = c.part_options.local_colors;
            let mut enabled = colors.is_some();
            if ui.checkbox(&mut enabled, "Local Colors").changed() {
                colors = enabled.then_some(self.preferences.palette.local());
            }
            if let Some(ref mut value) = colors {
                palette::edit(ui, "Fill", &mut value.fill);
                palette::edit(ui, "Lines", &mut value.lines);
                palette::edit(ui, "Pins", &mut value.pins);
            }
            if colors != c.part_options.local_colors {
                self.apply_color(Edit::Component { id: c.id, colors });
            }
        });
    }
    pub(super) fn primitive_color(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        source: Option<Rgb>,
        default: Rgb,
    ) {
        let mut color = source;
        ui.push_id(id, |ui| optional(ui, "Custom color", &mut color, default));
        if color != source {
            self.apply_color(Edit::Primitive { id, color });
        }
    }
    pub(super) fn recover_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Restore KiCad Symbol Fills…").clicked() {
            ui.close();
            self.colors.recovery = Some(Recovery::default());
        }
    }
    pub(super) fn recovery_dialog(&mut self, ctx: &egui::Context) {
        if let Some(c) = self.colors.enable_override.take() {
            let response = surface::dialog(ctx, "enable net colors").show(ctx, |ui| {
                surface::title(ui, "Net Color Override", surface::Size::Form);
                ui.label("Enable net color display before highlighting wires?");
                ui.horizontal(|ui| {
                    if ui.button("Yes").clicked() {
                        self.toggle_net_colors();
                        self.start_net_color(Some(c));
                        ui.close();
                    }
                    if ui.button("Cancel").clicked() {
                        ui.close();
                    }
                });
            });
            if !response.should_close() {
                self.colors.enable_override = Some(c);
            }
        }
        let Some(mut draft) = self.colors.recovery.take() else {
            return;
        };
        if draft.revision.is_some() && draft.revision != self.revision {
            draft.rows.clear();
            draft.review = None;
            draft.message = "Project changed · scan the source again".into();
            draft.revision = None;
        }
        let mut apply = false;
        let response = surface::dialog(ctx, "recover fills").show(ctx, |ui| {
            ui.set_width(490.);
            ui.heading("Restore KiCad Symbol Fills");
            ui.label("Choose the original KiCad project, ZIP or package folder.");
            ui.label("Only matching source revisions and unchanged outlines qualify.");
            ui.horizontal(|ui| {
                let mut changed = ui
                    .add(
                        egui::TextEdit::singleline(&mut draft.path)
                            .desired_width(340.)
                            .hint_text("Path to source"),
                    )
                    .changed();
                if ui.button("Browse…").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter(
                            "Original KiCad project or package",
                            &["kicad_pro", "zip", "pro", "PRO", "KICAD_PRO"],
                        )
                        .pick_file()
                {
                    draft.path = path.to_string_lossy().into_owned();
                    changed = true;
                }
                if changed {
                    draft.rows.clear();
                    draft.review = None;
                    draft.message.clear();
                }
                if ui
                    .add_enabled(!draft.path.trim().is_empty(), egui::Button::new("Scan"))
                    .clicked()
                    && let Some(s) = &self.state
                {
                    draft.scan(s, self.revision);
                }
            });
            ui.label(&draft.message);
            egui::ScrollArea::vertical()
                .max_height(230.)
                .show(ui, |ui| {
                    for (include, name, _) in &mut draft.rows {
                        ui.checkbox(include, name.as_str());
                    }
                    if let Some(review) = &draft.review {
                        for reason in &review.skipped {
                            ui.weak(reason);
                        }
                    }
                });
            ui.horizontal(|ui| {
                apply = ui
                    .add_enabled(draft.rows.iter().any(|r| r.0), egui::Button::new("Restore"))
                    .clicked();
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if apply
            && !self.state.as_ref().is_some_and(|s| {
                appearance::recovery_review(s, draft.path.trim())
                    .is_ok_and(|current| Some(&current) == draft.review.as_ref())
            })
        {
            draft.rows.clear();
            draft.review = None;
            draft.message = "Source changed or unavailable · scan again".into();
            apply = false;
        }
        if apply {
            let edits = draft
                .rows
                .into_iter()
                .filter(|r| r.0)
                .flat_map(|r| r.2)
                .collect();
            self.execute(Command::SetSchematicAppearance { edits });
        } else if !response.should_close() {
            self.colors.recovery = Some(draft);
        }
    }
    pub(super) fn toggle_net_colors(&mut self) {
        let previous = self.preferences.clone();
        let hide = if self.tab == Tab::Pcb {
            &mut self.colors.hide_board
        } else {
            &mut self.preferences.hide_sheet_colors
        };
        *hide = !*hide;
        self.status = if *hide {
            "Net Color Override off"
        } else {
            "Net Color Override on"
        }
        .into();
        if previous != self.preferences
            && let Err(error) = self.preferences.save_checked(&previous)
        {
            self.status = format!("Net color display changed for this session only · {error}");
        }
    }
    pub(super) fn net_color_menu(&mut self, ui: &mut egui::Ui) {
        let on = if self.tab == Tab::Pcb {
            !self.colors.hide_board
        } else {
            !self.preferences.hide_sheet_colors
        };
        if ui
            .selectable_label(on, "Show Net Color Override    F5")
            .clicked()
        {
            self.toggle_net_colors();
            ui.close();
        }
        if !self.tab.is_schematic() {
            return;
        }
        ui.menu_button("Set Net Colors", |ui| {
            let mut chosen = None;
            for (name, c) in [
                ("Red", [225, 36, 40]),
                ("Orange", [235, 112, 0]),
                ("Green", [0, 157, 65]),
                ("Blue", [0, 100, 255]),
                ("Purple", [153, 40, 212]),
                ("Cyan", [0, 175, 194]),
            ] {
                let response = ui.button(format!("      {name}"));
                let center = response.rect.left_center() + Vec2::new(11., 0.);
                ui.painter().rect_filled(
                    Rect::from_center_size(center, Vec2::splat(11.)),
                    2.,
                    rgb(c),
                );
                if response.clicked() {
                    chosen = Some(Some(c));
                }
            }
            ui.separator();
            palette::edit(ui, "Custom", &mut self.colors.custom);
            if ui.button("Use Custom Color").clicked() {
                chosen = Some(Some(self.colors.custom));
            }
            if ui.button("Clear Net Color").clicked() {
                chosen = Some(None);
            }
            if ui.button("Clear All Net Colors").clicked() {
                self.apply_color(Edit::ClearNets);
                ui.close();
            }
            if let Some(c) = chosen {
                if c.is_some() && self.preferences.hide_sheet_colors {
                    self.colors.enable_override = c;
                } else {
                    self.start_net_color(c);
                }
                ui.close();
            }
        });
    }
    fn start_net_color(&mut self, c: Option<Rgb>) {
        self.reset_editor_interaction();
        self.selection.replace(None);
        self.tool = Tool::NetColor(c);
        self.status =
            "Click a Blanket edge, wire, pin or net identifier · right-click or Esc to finish"
                .into();
    }
    pub(super) fn color_channel(&self) -> Option<Id> {
        eda_engine::channels::drawing_scope(
            self.documents.full_schematic.as_ref()?,
            self.documents.hierarchy.compiled,
        )
    }
    pub(super) fn paint_net_tool(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        s: &ProjectState,
        v: &View,
        color: Option<Rgb>,
    ) {
        let p = ui.painter_at(v.rect);
        p.rect_filled(v.rect, 0., Color32::from_rgb(188, 196, 201));
        let hits = self.paint_sheet(&p, s, v, &Selection::default());
        if response.secondary_clicked() {
            self.tool = Tool::Select;
            self.status = "Ready".into();
            return;
        }
        let Some(pos) = response.hover_pos() else {
            return;
        };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let wire = wire_at(s, v, pos);
        if let Some(id) = wire
            && let Some(w) = s.schematic.wires.iter().find(|w| w.id == id)
        {
            p.add(egui::Shape::line(
                w.vertices.iter().map(|&x| v.screen(x)).collect(),
                Stroke::new(
                    3.,
                    rgb(color.or(w.color).unwrap_or(self.preferences.palette.wire)),
                ),
            ));
        }
        connection_hint(
            &p,
            v.rect,
            pos,
            if color.is_some() {
                "Set Net Color · Esc to finish"
            } else {
                "Clear Net Color · Esc to finish"
            },
        );
        if !response.clicked() {
            return;
        }
        let channel = self.color_channel();
        let physical = |id| channel.map_or(id, |c| eda_engine::channels::scoped(c, id));
        let mut drawings = std::collections::HashSet::new();
        for w in &s.schematic.wires {
            if w.vertices
                .windows(2)
                .any(|edge| segment_snap(v, pos, 0., edge).is_some())
            {
                drawings.insert(physical(w.id));
            }
        }
        for (id, r) in &hits.labels {
            if r.contains(pos) {
                drawings.insert(physical(*id));
            }
        }
        for h in &hits.captions {
            if h.field == captions::CaptionField::Power && h.rect.contains(pos) {
                drawings.insert(physical(h.id));
            }
        }
        for sheet in &s.schematic.sheets {
            for t in &sheet.ports {
                if hierarchy::port_rect(&p, v, s, t).contains(pos) {
                    drawings.insert(physical(t.id));
                }
            }
            for (t, _, rect) in sheet.symbols.iter().flat_map(|sym| {
                hierarchy::entry_labels(
                    &p,
                    v,
                    sym,
                    self.preferences.wiring.entry_direction,
                    s.manifest.exact_names(),
                    |_| Color32::BLACK,
                )
            }) {
                if rect.contains(pos) || v.screen(t.position).distance(pos) < 7. {
                    drawings.insert(physical(t.id));
                }
            }
        }
        if drawings.is_empty()
            && let Some(id) = wire
        {
            drawings.insert(physical(id));
        }
        let mut full = s.clone();
        if let Some(all) = &self.documents.full_schematic {
            full.schematic.clone_from(all);
        }
        for b in buses::lines(s) {
            if b.vertices
                .windows(2)
                .any(|edge| segment_snap(v, pos, 0., edge).is_some())
            {
                drawings.insert(physical(b.id));
            }
        }
        for d in s.schematic.sheets.iter().flat_map(|p| &p.directives) {
            if let eda_model::directives::Kind::Blanket(b) = &d.kind
                && !b.collapsed
                && eda_model::directives::edges(&b.vertices)
                    .any(|(a, b)| segment_snap(v, pos, 0., &[a, b]).is_some())
            {
                let membership = eda_engine::directives::analyze(&full);
                if let Some(scope) = membership.scopes.get(&physical(d.id)) {
                    let edits: Vec<_> = s
                        .schematic
                        .wires
                        .iter()
                        .map(|w| physical(w.id))
                        .filter(|i| scope.wires.contains(i))
                        .map(|wire_id| Edit::Net { wire_id, color })
                        .collect();
                    if !edits.is_empty() {
                        self.execute(Command::SetSchematicAppearance { edits });
                    } else {
                        self.status = "No wires in this Blanket".into();
                    }
                }
                return;
            }
        }
        let mut groups = eda_engine::bus::groups(&full)
            .into_iter()
            .filter(|g| !g.drawings.is_disjoint(&drawings));
        if let Some(group) = groups.next() {
            if groups.next().is_some() || !drawings.is_subset(&group.drawings) {
                self.status = "Ambiguous bus target · choose a clear segment or range label".into();
            } else if let Some(&wire_id) = drawings.iter().next() {
                self.apply_color(Edit::Net { wire_id, color });
            }
            return;
        }
        let components: std::collections::HashSet<_> = s
            .schematic
            .components
            .iter()
            .map(|part| physical(part.id))
            .collect();
        let target = appearance::unique_wire_for_hits(&full, &drawings, |pin| {
            components.contains(&pin.component_id) && v.screen(pin.position).distance(pos) < 7.
        });
        if let Some(wire_id) = target {
            self.apply_color(Edit::Net { wire_id, color });
        } else {
            self.status = "Choose a single net containing a wire".into();
        }
    }
}

#[test]
fn appearance_controls_preserve_joined_edges_and_styling() {
    let mut symbol = eda_engine::library::authoring::blank().symbol;
    let rect = symbol.artwork.remove(0);
    let mut edges = rect
        .vertices
        .windows(2)
        .map(|pair| pair.to_vec())
        .collect::<Vec<_>>();
    for pin in &symbol.pins {
        edges.push(vec![pin.position, Point::new(pin.position.x / 2, 0)]);
    }
    for vertices in edges {
        symbol.artwork.push(SymbolStroke {
            id: Id::new_v4(),
            vertices,
            width: rect.width,
            filled: false,
            ink: Default::default(),
        });
    }
    let frame = appearance::body_frame(&symbol).unwrap();
    let mut ink = rect.ink;
    ink.fill = Some([9, 8, 7]);
    frame.set_style(&mut symbol, ink, true);
    let original = symbol.clone();
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        joined_controls(ui, &mut symbol);
        for g in &mut symbol.artwork {
            graphic(ui, g);
        }
    });
    output.textures_delta.clear();
    assert_eq!(symbol, original);
}
