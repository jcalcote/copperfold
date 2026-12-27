//! Navigation gestures are resolved against the visible sheet. A pending
//! Alt click does not acquire an object while the double-click window is open.
use super::*;
use egui::vec2;
type Links = Vec<(String, String)>;
#[derive(Default, Clone, PartialEq)]
struct Hit {
    key: Option<Key>,
    links: Links,
}
#[derive(Clone, Copy, PartialEq)]
struct Owner(Tab, Option<Id>, Option<ProjectRevision>);
#[derive(Default)]
pub(super) struct State {
    owner: Option<Owner>,
    hit: Hit,
    anchor: Option<Pos2>,
    since: f64,
    inside: f64,
    area: Option<Rect>,
    blocked: bool,
    explicit: bool,
    selected: Option<Key>,
    sheet_tree: bool,
    pending: Option<(f64, Hit, bool)>,
    context: Links,
}
fn destination(text: &str) -> Result<String, &'static str> {
    if text.contains(|c: char| c.is_control() || c.is_whitespace() || c == '\\')
        || text.len() > 4096
    {
        return Err("Invalid URL");
    }
    let address = if text.starts_with("www.") {
        format!("https://{text}")
    } else {
        text.to_owned()
    };
    let (scheme, rest) = address
        .split_once("://")
        .ok_or("Only HTTP and HTTPS web links can be opened")?;
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
        || rest.starts_with('/')
        || rest
            .split(['/', '?', '#'])
            .next()
            .is_none_or(|v| v.contains('@') || v.is_empty())
    {
        return Err("Unsafe URL");
    }
    let url = url::Url::parse(&address).map_err(|_| "Invalid URL")?;
    if url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() {
        return Err("Unsafe URL");
    }
    Ok(url.into())
}
fn address(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("www.")
        || lower.contains("://")
        || lower.starts_with("javascript:")
}
fn launch(link: &str, open: impl FnOnce(&str) -> std::io::Result<()>) -> String {
    match destination(link) {
        Ok(url) => match open(&url) {
            Ok(()) => format!("Sent to web browser · {url}"),
            Err(e) => format!("Cannot open URL · {e}"),
        },
        Err(e) => format!("Cannot open URL · {e}"),
    }
}
fn parameters(s: &ProjectState, id: Id) -> Links {
    let Some(c) = s.schematic.components.iter().find(|c| c.id == id) else {
        return vec![];
    };
    let mut values = c.part_options.source_parameters.clone();
    if let Some(sym) = s.symbols.symbols.iter().find(|sym| sym.id == c.symbol_id) {
        if let Some(origin) = &sym.import {
            for (k, v) in &origin.parameters {
                values.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        for f in eda_engine::parameters::fields(sym, &c.part_options) {
            values.insert(
                f.name.clone(),
                eda_engine::parameters::raw(f, &c.part_options, &c.designator, &c.value).into(),
            );
        }
    }
    values.insert("Value".into(), c.value.clone());
    values.into_iter().filter(|(_, v)| address(v)).collect()
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn hyperlink_context(&mut self, ui: &mut egui::Ui) {
        let state = &self.sch_nets.inspect;
        if state.context.is_empty()
            || state.owner
                != Some(Owner(
                    self.tab,
                    self.documents.hierarchy.compiled,
                    self.revision,
                ))
        {
            return;
        }
        ui.menu_button("Hyperlink", |ui| {
            for (caption, link) in &state.context {
                ui.label(caption);
                ui.label(link);
                if ui.button("Open URL").clicked() {
                    self.status = launch(link, webbrowser::open);
                    ui.close();
                }
            }
        });
    }
    fn inspect_hit(
        &self,
        p: &egui::Painter,
        s: &ProjectState,
        v: &View,
        hits: &captions::SheetHits,
        pos: Pos2,
    ) -> Hit {
        let Some(page) = s.schematic.sheets.first() else {
            return Hit::default();
        };
        let drawing = |id| Hit {
            key: Some(Key::Drawing(self.compiled_drawing(id))),
            links: vec![],
        };
        for t in &page.notes {
            if t.sheet.as_ref().is_some_and(|v| v.hidden) {
                continue;
            }
            if let Some(link) = t
                .sheet
                .as_ref()
                .and_then(|d| d.hyperlink.as_ref())
                .or_else(|| address(&t.value).then_some(&t.value))
                && drawing::geometry::text_rect(p, v, page, t)
                    .expand(2.)
                    .contains(pos)
            {
                return Hit {
                    key: None,
                    links: vec![(t.value.clone(), link.clone())],
                };
            }
        }
        for sym in &page.symbols {
            if let Some(t) = hierarchy::navigate::entry_hit(
                p,
                v,
                sym,
                pos,
                self.preferences.wiring.entry_direction,
                s.manifest.exact_names(),
            ) {
                return drawing(t.id);
            }
            if hierarchy::symbol_rect(v, sym).contains(pos) {
                return drawing(sym.id);
            }
        }
        for t in &page.ports {
            if hierarchy::port_rect(p, v, s, t).expand(2.).contains(pos) {
                return drawing(t.id);
            }
        }
        if let Some(&(id, _)) = hits.labels.iter().rev().find(|(_, r)| r.contains(pos)) {
            return drawing(id);
        }
        let pin = hits
            .pin_names
            .iter()
            .find(|(_, _, r)| r.contains(pos))
            .map(|&(id, pin, _)| (id, pin))
            .or_else(|| {
                s.schematic.components.iter().find_map(|c| {
                    let sym = s.symbols.symbols.iter().find(|sym| sym.id == c.symbol_id)?;
                    sym.pins
                        .iter()
                        .find(|pin| {
                            !pin.hidden
                                && v.screen(eda_engine::connectivity::pin_position(c, pin.position))
                                    .distance(pos)
                                    < 5.
                        })
                        .map(|pin| (c.id, pin.id))
                })
            });
        if let Some((id, pin)) = pin {
            return Hit {
                key: Some(Key::Pin(self.compiled_drawing(id), pin)),
                links: vec![],
            };
        }
        if let Some(id) = wire_at(s, v, pos) {
            return drawing(id);
        }
        if let Some(bus) = page.buses.iter().find(|b| {
            b.vertices
                .windows(2)
                .any(|w| primitive::segment_distance([v.screen(w[0]), v.screen(w[1])], pos) < 5.)
        }) {
            return drawing(bus.id);
        }
        if let Some(id) = hits
            .captions
            .iter()
            .find(|h| h.rect.contains(pos))
            .map(|h| h.id)
            .or_else(|| schematic_component_at(s, v, pos, 5.))
        {
            return Hit {
                key: Some(Key::Part(self.compiled_drawing(id))),
                links: parameters(s, id),
            };
        }
        Hit::default()
    }
    fn follow_pick(&mut self, hit: Hit, board: bool) {
        if let Some(key) = hit.key {
            let key = self.sch_nets.model.net_key(key);
            if self.visit(key, board, false, true) {
                self.reveal(PanelTab::Navigator)
            }
        } else {
            self.clear_navigation();
            self.status = "No connected object at cursor".into()
        }
    }
    pub(in crate::desktop::ui) fn cancel_inspection(&mut self, ui: &egui::Ui) -> bool {
        let i = &mut self.sch_nets.inspect;
        if (self.sch_nets.interactive || i.area.is_some() || i.pending.is_some())
            && self.tab.is_schematic()
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            i.blocked = true;
            i.area = None;
            i.pending = None;
            self.sch_nets.interactive = false;
            self.status = "Navigation ended".into();
            return true;
        }
        false
    }
    pub(in crate::desktop::ui) fn inspection_gesture(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        v: &View,
        s: &ProjectState,
        channel: Option<&eda_model::Schematic>,
    ) -> bool {
        let owner = Owner(self.tab, self.documents.hierarchy.compiled, self.revision);
        if self.sch_nets.inspect.owner != Some(owner) {
            self.sch_nets.inspect = State {
                owner: Some(owner),
                ..Default::default()
            };
        }
        if !self.inspection_enabled() || egui::Popup::is_any_open(ui.ctx()) {
            self.sch_nets.inspect.area = None;
            self.sch_nets.inspect.pending = None;
            return false;
        }
        let (alt, now, down) = ui.input(|i| (i.modifiers.alt, i.time, i.pointer.primary_down()));
        let interactive = self.sch_nets.interactive;
        if let Some((end, _, _)) = &self.sch_nets.inspect.pending {
            if *end <= now && !down {
                let (_, hit, board) = self.sch_nets.inspect.pending.take().unwrap();
                if !r.clicked() {
                    self.follow_pick(hit, board);
                    return true;
                }
            } else {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64((*end - now).max(0.01)));
            }
        }
        if interactive {
            r.clone().on_hover_cursor(egui::CursorIcon::Crosshair);
        }
        if interactive && r.secondary_clicked() {
            self.sch_nets.interactive = false;
            self.sch_nets.inspect.pending = None;
            self.status = "Navigation ended".into();
            return true;
        }
        if !(alt || interactive || r.secondary_clicked()) || !r.hovered() {
            return false;
        }
        if !r.clicked() && !r.secondary_clicked() {
            return down;
        }
        let Some(pos) = r.interact_pointer_pos() else {
            return false;
        };
        let mut projected;
        let visible = if let Some(c) = channel {
            projected = s.clone();
            projected.schematic.clone_from(c);
            &projected
        } else {
            s
        };
        let painter = ui.painter_at(Rect::NOTHING);
        let hits = self.paint_sheet(&painter, visible, v, &self.selection);
        let hit = self.inspect_hit(&painter, visible, v, &hits, pos);
        if r.secondary_clicked() {
            self.sch_nets.inspect.context = hit.links;
            return false;
        }
        self.sch_nets
            .update(s, self.documents.full_schematic.as_ref(), self.revision);
        if alt && r.double_clicked() {
            let i = &mut self.sch_nets.inspect;
            i.pending = None;
            i.anchor = Some(pos);
            i.since = now;
            i.inside = now;
            i.hit = hit;
            i.explicit = true;
            i.sheet_tree = false;
            i.blocked = false;
            i.selected = None;
            ui.ctx().request_repaint();
            self.status = "Design Insight · Esc closes".into();
        } else if alt {
            let wait = ui.ctx().options(|o| o.input_options.max_double_click_delay);
            self.sch_nets.inspect.area = None;
            self.sch_nets.inspect.pending = Some((now + wait, hit, interactive));
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(wait));
        } else {
            self.follow_pick(hit, false)
        }
        true
    }
    fn inspection_enabled(&self) -> bool {
        self.tab.is_schematic()
            && !self.snapshot_busy()
            && !self.placement_paused
            && !self.drawing.busy()
            && !self.block_editor.busy()
            && !self.documents.hierarchy.navigate
            && !self.similar.picking
            && !self.simulation.is_placing()
            && !self.jump.open
            && !self.zoom_open
            && !self.command_help
            && self.caption_drag.is_none()
    }
    pub(in crate::desktop::ui) fn inspect_sheet(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        v: &View,
        s: &ProjectState,
        hits: &captions::SheetHits,
    ) -> bool {
        if !self.inspection_enabled()
            || self.sch_nets.interactive
            || egui::Popup::is_any_open(ui.ctx())
            || ui.ctx().text_edit_focused()
        {
            return false;
        }
        let (now, pos, mods, pressed) = ui.input(|i| {
            (
                i.time,
                i.pointer.hover_pos(),
                i.modifiers,
                i.pointer.any_pressed(),
            )
        });
        let Some(pos) = pos else {
            self.sch_nets.inspect.area = None;
            return false;
        };
        let inside = self
            .sch_nets
            .inspect
            .area
            .is_some_and(|a| a.expand(3.).contains(pos));
        let hit = if r.hovered() && !inside {
            self.inspect_hit(&ui.painter_at(v.rect), s, v, hits, pos)
        } else {
            Hit::default()
        };
        let i = &mut self.sch_nets.inspect;
        if !hit.links.is_empty() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand)
        }
        if r.clicked() && hit == Hit::default() && !inside {
            self.clear_navigation();
            return false;
        }
        if inside {
            i.inside = now
        } else if (pressed && !mods.alt) || r.clicked() {
            i.area = None;
            i.blocked = true;
            return false;
        } else if r.hovered() && hit != Hit::default() && (i.area.is_none() || now - i.inside > 0.3)
        {
            if hit != i.hit || i.anchor.is_none() {
                i.hit = hit;
                i.anchor = Some(pos);
                i.since = now;
                i.blocked = false;
                i.explicit = false;
                i.sheet_tree = false;
                i.area = None;
                i.selected = None;
            }
            i.inside = now;
        } else if r.hovered() && i.hit == hit {
            i.inside = now
        } else if now - i.inside > 0.3 {
            i.area = None;
            i.anchor = None;
            i.blocked = false;
            i.explicit = false;
            i.sheet_tree = false;
            return false;
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(100))
        }
        let Some(anchor) = i.anchor else { return false };
        if mods.ctrl
            && mods.alt
            && self.preferences.hints.connection
            && self.preferences.hints.launch[0][0]
            && i.hit.key.is_some()
        {
            i.blocked = false;
            i.explicit = false;
            i.sheet_tree = true;
        }
        if i.blocked || i.pending.is_some() {
            return false;
        }
        let options = &self.preferences.hints;
        let j = usize::from(i.explicit);
        let tree = options.connection && i.hit.key.is_some() && options.launch[0][j];
        let preview = tree && options.launch[1][j];
        let hints = options.connection && i.hit.key.is_some() && options.launch[2][j];
        let links = options.link && !i.hit.links.is_empty() && options.launch[3][j];
        if !tree && !links && !hints {
            return false;
        }
        let wait = i.since + f64::from(options.delay) / 10. - now;
        if wait > 0. && !i.explicit && !i.sheet_tree {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(wait));
            return false;
        }
        let source = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&s.schematic);
        self.sch_nets
            .update(s, self.documents.full_schematic.as_ref(), self.revision);
        let nav = &self.sch_nets;
        let m = &nav.model;
        let i = &nav.inspect;
        let key = i.hit.key.filter(|k| m.sites.contains_key(k));
        let mut targets = vec![];
        if tree && let Some(k) = key {
            let origin = &m.sites[&k];
            if let Key::Part(id) = k {
                targets.extend(
                    m.packages
                        .iter()
                        .filter_map(|(&v, p)| (*p == m.packages[&id]).then_some(Key::Part(v))),
                );
            } else if origin.kind == 5 {
                if let Some(sym) = source
                    .sheets
                    .iter()
                    .flat_map(|p| &p.symbols)
                    .find(|s| s.id == origin.source)
                {
                    let tab = source
                        .repeated(sym.child)
                        .then_some(self.compiled_drawing(sym.id));
                    let child = Key::Document(sym.child, tab);
                    if m.sites.contains_key(&child) {
                        targets.push(child)
                    }
                }
            } else {
                targets = m.related(m.net_key(k))
            }
            targets.sort_by_cached_key(|t| (!m.sites[t].on(origin), m.owner(*t), m.label(*t)));
        }
        let sheets = if i.sheet_tree && tree {
            sheet_groups(source, m, &targets)
        } else {
            vec![]
        };
        let mut selected = i.selected.or_else(|| targets.first().copied());
        let mut follow = None;
        let mut open = None;
        let bounds = ui.ctx().content_rect().shrink(5.);
        let size = vec2(
            bounds.width().min(332.),
            bounds.height().min(if tree { 410. } else { 185. }),
        );
        let mut corner = anchor + vec2(9., 11.);
        if corner.x + size.x > bounds.max.x {
            corner.x = anchor.x - size.x - 8.
        }
        corner = corner.clamp(bounds.min, (bounds.max - size).max(bounds.min));
        let shown =
            egui::Area::new(r.id.with(("connectivity", key, tree, preview, links, i.sheet_tree)))
                .movable(false)
                .order(egui::Order::Foreground)
                .fixed_pos(corner)
                .default_size(size)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(Color32::from_rgb(244, 245, 246))
                        .show(ui, |ui| {
                            ui.set_width(size.x - 22.);
                            ui.set_max_height(size.y - 20.);
                            ui.style_mut().visuals = egui::Visuals::light();
                            ui.visuals_mut().selection.bg_fill = Color32::from_rgb(173, 214, 245);
                            ui.visuals_mut().override_text_color =
                                Some(Color32::from_rgb(26, 35, 45));
                            ui.visuals_mut().hyperlink_color = Color32::from_rgb(0, 78, 169);
                            egui::ScrollArea::vertical()
                                .max_height(size.y - 20.)
                                .show(ui, |ui| {
                                    if let Some(k) = key {
                                        if hints {
                                            ui.label(
                                                egui::RichText::new(m.label(k))
                                                    .strong()
                                                    .color(Color32::BLACK),
                                            );
                                            if !matches!(k, Key::Part(_)) && m.sites[&k].kind != 5 {
                                                ui.label(nav.names(k));
                                            }
                                        }
                                        if preview && let Some(pick) = selected {
                                            let (rect, response) = ui.allocate_exact_size(
                                                vec2(ui.available_width(), 147.),
                                                Sense::click(),
                                            );
                                            miniature(ui.painter(), rect, m, pick, source);
                                            if response.clicked() {
                                                follow = Some(pick)
                                            }
                                        }
                                        if tree {
                                            if targets.is_empty() {
                                                ui.label("No related sheet available");
                                            }
                                            if i.sheet_tree {
                                                show_sheets(
                                                    ui,
                                                    m,
                                                    k,
                                                    &sheets,
                                                    &mut selected,
                                                    &mut follow,
                                                );
                                            } else {
                                                for &t in &targets {
                                                    let row = ui.selectable_label(
                                                        Some(t) == selected,
                                                        format!("{}   {}", m.owner(t), m.label(t)),
                                                    );
                                                    if row.hovered() {
                                                        selected = Some(t)
                                                    }
                                                    if row.clicked() {
                                                        follow = Some(t)
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if links {
                                        for (caption, link) in &i.hit.links {
                                            if caption != link {
                                                ui.strong(caption);
                                            }
                                            if ui
                                                .link(egui::RichText::new(link).underline())
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                open = Some(link.clone())
                                            }
                                            if let Err(msg) = destination(link) {
                                                ui.label(msg);
                                            }
                                        }
                                    }
                                });
                        });
                });
        let i = &mut self.sch_nets.inspect;
        i.area = Some(shown.response.rect);
        i.selected = selected;
        if let Some(link) = open {
            i.area = None;
            i.blocked = true;
            self.status = launch(&link, webbrowser::open);
            return true;
        }
        if let Some(k) = follow {
            i.area = None;
            i.blocked = true;
            self.visit(k, false, false, true);
            return true;
        }
        false
    }
}
// Group by occurrence, never by a possibly repeated file or sheet name.
pub(super) fn sheet_groups(
    sch: &eda_model::Schematic,
    m: &Model,
    targets: &[Key],
) -> Vec<(Key, usize, Vec<Key>)> {
    let mut grouped = HashMap::<_, Vec<_>>::new();
    for &target in targets {
        let site = &m.sites[&target];
        grouped
            .entry(Key::Document(site.page, site.instance))
            .or_default()
            .push(target);
    }
    document_rows(sch, true)
        .into_iter()
        .filter_map(|r| {
            let key = Key::Document(r.page.id, r.channel);
            Some((key, r.depth, grouped.remove(&key)?))
        })
        .collect()
}
fn show_sheets(
    ui: &mut egui::Ui,
    m: &Model,
    key: Key,
    sheets: &[(Key, usize, Vec<Key>)],
    selected: &mut Option<Key>,
    follow: &mut Option<Key>,
) {
    for (doc, depth, members) in sheets {
        let id = ui.scope_id().with(("members", key, *doc));
        let mut state =
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
        ui.horizontal(|ui| {
            ui.add_space(12. * (*depth).min(7) as f32);
            state.show_toggle_button(ui, egui::collapsing_header::paint_default_icon);
            let first = members[0];
            let row = ui.selectable_label(
                selected.is_some_and(|k| members.contains(&k)),
                format!("{}  ({})", m.owner(first), members.len()),
            );
            if row.hovered() {
                *selected = Some(first)
            }
            if row.clicked() {
                *follow = Some(first)
            }
            state.store(ui.ctx());
        });
        if state.is_open() {
            ui.indent(id, |ui| {
                for &t in members {
                    let row = ui.selectable_label(*selected == Some(t), m.label(t));
                    if row.hovered() {
                        *selected = Some(t)
                    }
                    if row.clicked() {
                        *follow = Some(t)
                    }
                }
            });
        }
    }
}
fn miniature(p: &egui::Painter, rect: Rect, m: &Model, k: Key, sch: &eda_model::Schematic) {
    let s = &m.sites[&k];
    let Some(sheet) = sch.sheets.iter().find(|v| v.id == s.page) else {
        return;
    };
    let p = p.with_clip_rect(rect);
    let mut low = Point::new(sheet.width, sheet.height);
    let mut high = Point::default();
    for (key, site) in &m.sites {
        if !s.on(site) || matches!(key, Key::Document(..)) {
            continue;
        }
        for pt in std::iter::once(&site.at).chain(m.paths.get(key).into_iter().flatten()) {
            low.x = low.x.min(pt.x);
            low.y = low.y.min(pt.y);
            high.x = high.x.max(pt.x);
            high.y = high.y.max(pt.y);
        }
    }
    let bounds = if low.x < high.x && low.y < high.y {
        (low, high)
    } else {
        (Point::default(), Point::new(sheet.width, sheet.height))
    };
    let v = View {
        rect,
        camera: Camera::fit(rect, bounds),
        pcb_origin: None,
    };
    p.rect_filled(rect, 0., Color32::from_gray(227));
    let related = m.related(k);
    for (&key, site) in &m.sites {
        if !s.on(site) {
            continue;
        }
        let hot = matches!(k, Key::Document(..)) || related.contains(&key);
        let ink = if hot {
            Color32::from_rgb(5, 106, 188)
        } else {
            Color32::from_gray(116)
        };
        if let Some(path) = m.paths.get(&key) {
            p.add(egui::Shape::line(
                path.iter().map(|&q| v.screen(q)).collect(),
                (if hot { 2. } else { 0.7 }, ink),
            ));
        } else if matches!(key, Key::Part(_)) {
            let center = v.screen(site.at);
            let mut body = Rect::from_center_size(center, vec2(11., 9.));
            if let Key::Part(id) = key {
                for pin in m.pins.get(&id).into_iter().flatten() {
                    let tip = v.screen(m.sites[pin].at);
                    p.line_segment([center, tip], (1., ink));
                    body.extend_with(center.lerp(tip, 0.55));
                }
            }
            p.rect(
                body,
                0.,
                Color32::from_rgb(255, 244, 171),
                (1., ink),
                egui::StrokeKind::Inside,
            );
            p.text(
                body.left_top(),
                egui::Align2::LEFT_BOTTOM,
                &site.name,
                egui::FontId::proportional(10.),
                Color32::BLACK,
            );
        } else if matches!(site.kind, 2..=5) {
            p.circle_filled(v.screen(site.at), 2., ink);
        }
    }
    if !matches!(k, Key::Document(..)) {
        p.circle_stroke(v.screen(s.at), 5., (2., Color32::RED));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_dispatch_only() {
        for value in [
            "javascript:alert(1)",
            "file:///tmp/test",
            "https://account@host",
            "https://",
            "http:///host",
            "https://a b",
        ] {
            assert!(launch(value, |_| panic!("dispatch")).starts_with("Cannot"));
        }
        assert!(
            launch("https://example.invalid/a", |_| Err(std::io::Error::other(
                "offline"
            )))
            .contains("offline")
        );
        assert!(
            launch("www.example.invalid", |s| {
                assert_eq!(s, "https://www.example.invalid/");
                Ok(())
            })
            .starts_with("Sent")
        );
    }
}
