use super::*;
use drawing::geometry::Item;
use eda_engine::schematic_selection::{MAX_OBJECTS, PasteSet};
use eda_model::schematic::SheetTerminal;
use std::collections::{BTreeMap, BTreeSet};
mod plan;
pub(super) use plan::*;
mod dialog;

#[derive(Default, Clone)]
pub(in crate::desktop::ui) struct Native {
    pub(super) owner: Option<Id>,
    marker: String,
    pub(super) at: Option<Point>,
    pub(super) block: Option<Block>,
    pub(super) terms: Vec<(Kind, Row)>,
    art: Vec<Item>,
}
const PREFIX: &str = "Copperfold schematic selection";
const SVG: &str = "<!-- Copperfold schematic selection ";
impl Native {
    fn counts(&self) -> BTreeMap<Kind, usize> {
        let mut map = BTreeMap::new();
        if let Some(b) = &self.block {
            let power = b.labels.iter().filter(|l| l.power.is_some()).count();
            for (k, n) in [
                (Kind::Parts, b.components.len()),
                (Kind::Wires, b.wires.len()),
                (Kind::Junctions, b.junctions.len()),
                (Kind::Masks, b.masks.len()),
                (Kind::Buses, b.buses.len()),
                (Kind::Directives, b.directives.len()),
                (Kind::Labels, b.labels.len() - power),
                (Kind::Power, power),
            ] {
                if n > 0 {
                    map.insert(k, n);
                }
            }
        }
        for (k, _) in &self.terms {
            *map.entry(*k).or_default() += 1
        }
        for i in &self.art {
            *map.entry(Kind::item(i)).or_default() += 1
        }
        map
    }
    fn template(&self, s: &ProjectState) -> Result<String, String> {
        let mut state = s.clone();
        let sch = &mut state.schematic;
        let page = &mut sch.sheets[0];
        let b = self
            .block
            .clone()
            .unwrap_or_else(|| Block::blank(s.manifest.id));
        sch.components = b.components;
        sch.bindings = b.bindings;
        sch.wires = b.wires;
        sch.labels = b.labels;
        sch.junctions = b.junctions;
        page.buses = b.buses;
        page.directives = b.directives;
        page.masks = b.masks;
        page.symbols.clear();
        page.ports.clear();
        page.pairs.clear();
        page.graphics.clear();
        page.notes.clear();
        for item in &self.art {
            match item {
                Item::Text(t) => page.notes.push(t.clone()),
                Item::Figure(g) => page.graphics.push(g.clone()),
            }
        }
        page.name.clear();
        page.text_variables.clear();
        page.page.title.clear();
        page.page.revision.clear();
        page.page.document_number.clear();
        page.page.document_blank = false;
        page.page.drawn_by.clear();
        state.manifest.documents.clear();
        state
            .manifest
            .extensions
            .remove(eda_engine::numbering::SECTION);
        let print = eda_engine::publishing::Print {
            sheets: vec![page.id],
            ..Default::default()
        };
        let page =
            eda_engine::publishing::schematic_page(&state, &print, 0).map_err(|e| e.to_string())?;
        Ok(format!("{SVG}{} -->\n{}", Id::new_v4(), page.svg))
    }
    pub(in crate::desktop::ui) fn seal(
        &mut self,
        s: &ProjectState,
        template: bool,
    ) -> Result<(), String> {
        if self.counts().values().sum::<usize>() > MAX_OBJECTS {
            return Err(BIG.into());
        }
        self.marker = if template && self.terms.is_empty() {
            self.template(s)?
        } else {
            format!("{PREFIX}\n{}", Id::new_v4())
        };
        if self.marker.len() > LIMIT {
            return Err("Clipboard exceeds 1 MiB · try disabling Add Template to Clipboard".into());
        }
        Ok(())
    }
    pub(super) fn pickup(&mut self, s: &ProjectState, at: Option<Point>, hotspot: bool) {
        let Some(b) = &self.block else { return };
        self.at = at.or_else(|| b.anchor());
        if hotspot && let Some(q) = self.at {
            let points = b
                .components
                .iter()
                .flat_map(|c| {
                    s.symbols
                        .symbols
                        .iter()
                        .filter(move |sym| sym.id == c.symbol_id)
                        .flat_map(move |sym| {
                            sym.pins.iter().filter(|p| !p.hidden).map(move |p| {
                                (eda_engine::connectivity::pin_position(c, p.position), p.id)
                            })
                        })
                })
                .chain(b.labels.iter().map(|l| (l.position, l.id)))
                .chain(b.junctions.iter().map(|l| (l.position, l.id)))
                .chain(
                    b.wires
                        .iter()
                        .flat_map(|w| w.vertices.iter().map(|&p| (p, w.id))),
                )
                .chain(
                    b.buses
                        .iter()
                        .flat_map(|w| w.vertices.iter().map(|&p| (p, w.id))),
                );
            if let Some((p, _)) = points.min_by_key(|(p, id)| {
                let dx = i128::from(p.x) - i128::from(q.x);
                let dy = i128::from(p.y) - i128::from(q.y);
                (dx * dx + dy * dy, p.x, p.y, *id)
            }) {
                self.at = Some(p)
            }
        }
    }
    pub(super) fn capture(s: &ProjectState, ids: &[Id], owner: Id) -> Result<Self, String> {
        let mut clip = Self {
            owner: Some(owner),
            ..Default::default()
        };
        let page = &s.schematic.sheets[0];
        let mut rest: HashSet<_> = ids.iter().copied().collect();
        for (parent, t) in page.ports.iter().map(|p| (None, p)).chain(
            page.symbols
                .iter()
                .flat_map(|sym| sym.entries.iter().map(move |e| (Some(sym), e))),
        ) {
            if rest.remove(&t.id) {
                let side = parent.map(|sym| {
                    if t.position.x == sym.position.x {
                        0
                    } else if t.position.x == sym.position.x + sym.dimensions().x {
                        1
                    } else if t.position.y == sym.position.y {
                        2
                    } else {
                        3
                    }
                });
                clip.terms.push((
                    if side.is_some() {
                        Kind::Entries
                    } else {
                        Kind::Ports
                    },
                    Row {
                        name: t.name.clone(),
                        point: Some(t.position),
                        io: t.io,
                        side,
                    },
                ));
            }
        }
        if !rest.is_empty() {
            let b = Block::capture(s, &rest.into_iter().collect::<Vec<_>>())
                .map_err(|_| "Select whole objects · sheet symbols cannot be duplicated")?;
            clip.block = Some(b)
        }
        Ok(clip)
    }
}
pub(super) struct Draft {
    target: drawing::Target,
    native: Native,
    external: String,
    chosen: BTreeSet<Kind>,
    opt: Options,
    error: Option<String>,
}
impl Draft {
    fn from_clip(target: drawing::Target, native: Native, text: String) -> Self {
        let mut d = Self {
            target,
            native,
            external: String::new(),
            chosen: BTreeSet::new(),
            opt: Options::default(),
            error: None,
        };
        if text.len() > LIMIT {
            d.error = Some("Clipboard exceeds 1 MiB".into())
        } else if text.trim().is_empty() {
            d.error = Some("Clipboard unavailable or empty · copy a selection or plain text".into())
        } else if text == d.native.marker {
            d.chosen.extend(d.native.counts().into_keys());
            if !d.native.terms.is_empty() {
                d.opt.output = Output::Label
            }
        } else if text.starts_with(PREFIX)
            || text.starts_with(SVG)
            || text.starts_with("Copperfold sheet drawings ·")
        {
            d.error = Some("Clipboard is stale or from another project · copy again".into())
        } else if text.trim_start().starts_with("<svg") || text.contains('\t') {
            d.error = Some("Tables and external images require DC-501".into())
        } else {
            d.external = text.replace("\r\n", "\n");
            d.chosen.insert(Kind::Plain);
            d.opt.output = Output::Label;
        }
        d
    }
}
pub(super) struct Pending {
    target: drawing::Target,
    smart: bool,
    start: std::time::Instant,
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn prepare_art(
        &self,
        items: Vec<Item>,
        origin: Point,
    ) -> Result<Native, String> {
        let mut n = Native {
            owner: Some(self.session()),
            art: items,
            at: Some(origin),
            ..Default::default()
        };
        n.seal(
            self.state.as_ref().ok_or("Drawing closed")?,
            self.preferences.clipboard_template,
        )?;
        Ok(n)
    }
    pub(in crate::desktop::ui) fn publish_clip(&mut self, ctx: &egui::Context, n: Native) {
        ctx.copy_text(n.marker.clone());
        self.block_editor.native = n;
    }
    pub(in crate::desktop::ui) fn request_sheet_paste(&mut self, ctx: &egui::Context, smart: bool) {
        let Some(target) = self.drawing_target() else {
            self.status = "Select an editable schematic first".into();
            return;
        };
        if self.block_editor.busy() || self.drawing.busy() {
            self.status = "Finish the active placement first".into();
            return;
        }
        self.block_editor.pending = Some(Pending {
            target,
            smart,
            start: std::time::Instant::now(),
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        ctx.request_repaint();
    }
    pub(in crate::desktop::ui) fn sheet_paste_keys(&mut self, ui: &egui::Ui) -> bool {
        if self.block_editor.dialog.is_some() {
            return true;
        }
        if self.block_editor.busy()
            || self.drawing.busy()
            || self.dragging
            || self.tool != Tool::Select
            || ui.ctx().text_edit_focused()
            || egui::Popup::is_any_open(ui.ctx())
        {
            return false;
        }
        if self.block_editor.pending.is_none() && ui.ctx().egui_wants_keyboard_input() {
            return false;
        }
        let smart = ui.input_mut(|i| {
            i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::V,
            )
        });
        let text = ui.input_mut(|i| {
            let idx = i
                .events
                .iter()
                .position(|e| matches!(e, egui::Event::Paste(_)))?;
            if let egui::Event::Paste(s) = i.events.remove(idx) {
                Some(s)
            } else {
                None
            }
        });
        if smart && text.is_none() {
            self.request_sheet_paste(ui.ctx(), true);
            return true;
        }
        if text.is_none() && self.block_editor.pending.is_none() {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::V)) {
                self.request_sheet_paste(ui.ctx(), false);
                return true;
            }
            return false;
        }
        if let Some(p) = &self.block_editor.pending
            && text.is_none()
            && p.start.elapsed().as_millis() < 600
        {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
            return true;
        }
        let pending = self.block_editor.pending.take();
        let Some(target) = self
            .drawing_target()
            .filter(|t| pending.as_ref().is_none_or(|p| p.target == *t))
        else {
            self.status = "Paste canceled · destination changed".into();
            return true;
        };
        let n = &self.block_editor.native;
        let n = if n.owner == Some(self.session()) {
            n.clone()
        } else {
            Native::default()
        };
        let mut draft = Draft::from_clip(target, n, text.unwrap_or_default());
        if smart
            || pending.map_or_else(
                || ui.input(|i| i.modifiers.command && i.modifiers.shift),
                |p| p.smart,
            )
        {
            self.block_editor.dialog = Some(draft);
            return true;
        }
        if let Some(error) = draft.error {
            self.status = error;
            return true;
        }
        if !draft.external.is_empty() {
            draft.opt.output = Output::Frame;
            draft.opt.frame = 1;
            match self.paste_plan(&draft) {
                Ok(p) => self.float_art(p.art, p.anchor),
                Err(e) => self.status = e,
            }
        } else if !draft.native.terms.is_empty() {
            self.status = "Interfaces need conversion · use Smart Paste".into();
        } else if !draft.native.art.is_empty() {
            self.float_art(draft.native.art, draft.native.at.unwrap_or_default())
        } else if let Some(b) = draft.native.block {
            self.block_editor.clipboard =
                Some((self.state.as_ref().unwrap().manifest.id, b, draft.native.at));
            self.begin_block(Action::Paste);
        }
        true
    }
    fn paste_plan(&self, d: &Draft) -> Result<Plan, String> {
        let s = self.state.as_ref().ok_or("Project closed")?;
        if Some(d.target) != self.drawing_target() {
            return Err("Destination changed · cancel and reopen Smart Paste".into());
        }
        let parent = s.schematic.sheets[0]
            .symbols
            .iter()
            .find(|p| Some(p.id) == self.selection.single());
        d.plan(&Target {
            state: s,
            parent,
            grid: grid_native_step(self.grid),
            mils: self.preferences.wiring.mils,
            reset: self.preferences.reset_designators_on_paste,
        })
    }
    pub(in crate::desktop::ui) fn copy_as_text(&mut self, ctx: &egui::Context) {
        let Some(s) = &self.state else { return };
        let sch = &s.schematic;
        let mut rows = vec![];
        let page = &sch.sheets[0];
        let mut add = |p: Point, name: String| {
            if !name.is_empty() {
                rows.push((p.y, p.x, name))
            }
        };
        for t in page
            .ports
            .iter()
            .chain(page.symbols.iter().flat_map(|p| &p.entries))
        {
            if self.selection.contains(t.id) {
                add(t.position, t.name.clone())
            }
        }
        for l in &sch.labels {
            if l.is_power_flag() || l.power.as_ref().is_some_and(|p| p.hide_name) {
                continue;
            }
            if self.selection.contains(l.id)
                || self
                    .selection
                    .captions
                    .contains(&(l.id, captions::CaptionField::Power))
            {
                add(l.position, l.name.clone())
            }
        }
        for c in &sch.components {
            if !self.selection.contains(c.id)
                && !self.selection.captions.iter().any(|(id, _)| *id == c.id)
            {
                continue;
            }
            let Some(sym) = s.symbols.symbols.iter().find(|v| v.id == c.symbol_id) else {
                continue;
            };
            let reference = s.symbols.displayed_reference(
                sym,
                &c.designator,
                self.preferences.numeric_unit_suffix,
            );
            let o = &c.part_options;
            let whole = self.selection.contains(c.id);
            let mut field = |kind, name: String| {
                if whole || self.selection.captions.contains(&(c.id, kind)) {
                    let p = self
                        .caption_edit
                        .hits
                        .iter()
                        .find(|h| h.id == c.id && h.field == kind)
                        .map_or(c.position, |h| h.center);
                    add(p, name)
                }
            };
            use captions::CaptionField::*;
            if !o.hide_designator {
                field(Designator, reference.clone())
            }
            if !o.hide_value {
                field(Value, c.value.clone())
            }
            for f in eda_engine::parameters::fields(sym, o) {
                if self.selection.captions.contains(&(c.id, Parameter(f.id))) {
                    field(
                        Parameter(f.id),
                        eda_engine::parameters::raw(f, o, &reference, &c.value).into(),
                    )
                }
            }
            if let Some(name) = o.visible_comment() {
                field(Comment, name.into())
            }
        }
        for item in self.clipboard_art() {
            if let Item::Text(t) = item
                && t.sheet.as_ref().is_none_or(|d| !d.hidden && d.alpha > 0)
            {
                add(t.position, t.value)
            }
        }
        rows.sort();
        if rows.is_empty() {
            self.status = "No visible text selected · clipboard unchanged".into();
            return;
        }
        let count = rows.len();
        let text = rows
            .into_iter()
            .map(|(_, _, s)| s)
            .collect::<Vec<_>>()
            .join("\n");
        if text.len() > LIMIT {
            self.status = "Text exceeds 1 MiB · clipboard unchanged".into();
            return;
        }
        ctx.copy_text(text);
        self.status = format!("Copied {count} text items");
    }
    pub(in crate::desktop::ui) fn extra_clip_menu(&mut self, ui: &mut egui::Ui, selected: bool) {
        if ui
            .add_enabled(
                selected,
                egui::Button::new((surface::gutter("Copy As Text"), "Copy As Text")),
            )
            .clicked()
        {
            self.copy_as_text(ui.ctx());
            ui.close()
        }
        for (smart, label, key) in [
            (false, "Paste", "Ctrl+V"),
            (true, "Smart Paste…", "Ctrl+Shift+V"),
        ] {
            if ui
                .add_enabled(
                    self.drawing_target().is_some() && !self.block_editor.busy(),
                    egui::Button::new((surface::gutter(label), label)).shortcut_text(key),
                )
                .clicked()
            {
                self.request_sheet_paste(ui.ctx(), smart);
                ui.close()
            }
        }
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn arm_art_reference(&mut self, cut: bool, items: Vec<Item>) {
        if let Some(target) = self.drawing_target() {
            self.block_editor.art_reference = Some((target, cut, items));
            self.status = "Click clipboard reference point · Enter accepts · Esc cancels".into()
        }
    }
}
#[cfg(test)]
impl BlockEditor {
    pub(in crate::desktop::ui) fn test_marker(&self) -> String {
        self.native.marker.clone()
    }
}

#[cfg(test)]
mod tests;
