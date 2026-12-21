//! Free components have no external lookup or implicit model acquisition.
//! History owns the live definitions. The registry also remembers discarded
//! versions so a same-ID replacement cannot silently change a later placement.
use super::*;
use eda_model::Symbol;
use sha2::{Digest, Sha256};

const STREAM: &str = "Copperfold/FreeSymbols";
const LIMIT: usize = 16 * 1024 * 1024;

#[derive(Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Definition {
    library: Id,
    basename: String,
    symbol: Symbol,
}
type Registry = HashMap<Id, Definition>;

fn bounded(p: Point) -> bool {
    p.x.unsigned_abs() < 1 << 50 && p.y.unsigned_abs() < 1 << 50
}
impl Definition {
    fn new(lib: Id, name: &str, s: &Symbol) -> Self {
        let mut symbol = s.clone();
        if let Some(o) = &mut symbol.import {
            o.bodies.clear();
            o.step_model = None;
            o.spice_models.clear();
            o.datasheet_pdf.clear();
            o.alternate_footprint_ids.clear();
            o.footprint_id = Id::nil();
        }
        Self {
            library: lib,
            basename: name.to_owned(),
            symbol,
        }
    }
    fn validate(&self) -> Result<()> {
        let s = &self.symbol;
        ensure!(
            !self.library.is_nil()
                && !s.id.is_nil()
                && s.id != self.library
                && !s.name.trim().is_empty()
                && !self.basename.is_empty()
                && !self.basename.contains(['/', '\\'])
                && self.basename.len() <= 1024,
            "Invalid embedded library identity"
        );
        ensure!(
            Self::new(self.library, &self.basename, s) == *self,
            "Embedded physical assets unsupported"
        );
        ensure!(
            !s.pins.is_empty(),
            "Empty symbol or part slot · add pins first"
        );
        if let Some(u) = s.unit {
            ensure!(
                u.number > 0 && u.style > 0 && !u.family.is_nil(),
                "Invalid part slot"
            )
        }
        ensure!(
            !s.pins.iter().any(|pin| pin.hidden_net.is_some()
                && pin.electrical_type == eda_model::ElectricalType::NoConnect),
            "No Connect pin cannot have a hidden net"
        );
        let mut numbers = HashSet::new();
        ensure!(
            s.pins.iter().all(|p| !p.number.trim().is_empty()
                && numbers.insert(p.number.trim())
                && bounded(p.position)
                && p.hidden_net
                    .as_ref()
                    .is_none_or(|n| p.hidden && !n.trim().is_empty())
                && (!p.shared || s.unit.is_some())
                && p.inversion
                    .as_ref()
                    .is_none_or(|b| bounded(b.center) && b.radius > 0 && b.radius < 1 << 50)),
            "Invalid pin, hidden net or duplicate terminal"
        );
        ensure!(
            s.artwork.iter().all(
                |a| a.vertices.iter().copied().all(bounded) && a.width.unsigned_abs() < 1 << 50
            ) && s
                .annotations
                .iter()
                .all(|a| a.valid() && bounded(a.position)),
            "Invalid symbol geometry"
        );
        Ok(())
    }
}

fn validate(s: &ProjectState) -> Result<()> {
    let mut ids = HashSet::from([s.schematic.id]);
    ensure!(
        !s.schematic.id.is_nil()
            && s.schematic
                .sheets
                .iter()
                .all(|sheet| !sheet.id.is_nil() && ids.insert(sheet.id)),
        "Invalid schematic identity"
    );
    let mut names = HashMap::new();
    let mut slots = HashSet::new();
    let mut packages = HashMap::new();
    let mut terminals = HashMap::new();
    let mut used = HashSet::new();
    let syms = &s.symbols.symbols;
    for sym in syms {
        ensure!(
            ids.insert(sym.id) && sym.pins.iter().all(|p| !p.id.is_nil() && ids.insert(p.id)),
            "Conflicting symbol or pin identity"
        );
    }
    for c in &s.schematic.components {
        let sym = syms
            .iter()
            .find(|x| x.id == c.symbol_id)
            .context("Missing embedded symbol definition")?;
        used.insert(sym.id);
        ensure!(
            !c.id.is_nil()
                && ids.insert(c.id)
                && bounded(c.position)
                && matches!(c.rotation, 0 | 90 | 180 | 270)
                && s.schematic.sheets.iter().any(|p| p.id == c.sheet_id)
                && c.footprint_id.is_none()
                && c.package_id.is_some() == sym.unit.is_some(),
            "Invalid component identity, geometry or binding"
        );
        ensure!(
            !c.designator.trim().is_empty()
                && names
                    .insert(c.designator.trim().to_ascii_lowercase(), c.physical_id())
                    .is_none_or(|old| old == c.physical_id()),
            "Duplicate or empty designator · press Tab to repair"
        );
        if let (Some(unit), Some(package)) = (sym.unit, c.package_id) {
            let data = (unit.family, &c.designator, &c.value);
            ensure!(
                !package.is_nil()
                    && packages.insert(package, data).is_none_or(|old| old == data)
                    && slots.insert((package, unit.number)),
                "Conflicting package or part slot"
            );
            for p in &sym.pins {
                if let Some(prev) = terminals.insert((package, &p.number), p) {
                    ensure!(
                        prev.shared
                            && p.shared
                            && prev.hidden_net == p.hidden_net
                            && prev.electrical_type == p.electrical_type,
                        "Conflicting shared terminal {}",
                        p.number
                    );
                }
            }
        }
    }
    ensure!(
        packages.keys().all(|p| !ids.contains(p)),
        "Conflicting package identity"
    );
    ensure!(used.len() == syms.len(), "Orphan symbol definition");
    Ok(())
}
fn payload(s: &ProjectState, registry: &Registry) -> Result<Vec<u8>> {
    validate(s)?;
    let mut definitions = vec![];
    let mut families = HashMap::new();
    for sym in &s.symbols.symbols {
        let d = registry.get(&sym.id).context("Missing source identity")?;
        ensure!(d.symbol == *sym, "Conflicting definition");
        d.validate()?;
        if let Some(unit) = sym.unit {
            ensure!(
                families
                    .insert(unit.family, d.library)
                    .is_none_or(|lib| lib == d.library),
                "Conflicting multipart source libraries"
            );
        }
        definitions.push(d);
    }
    let data = serde_json::to_vec(&(s.schematic.id, definitions))?;
    ensure!(data.len() <= LIMIT, "Embedded symbols exceed 16 MiB");
    let mut out = b"CFSY\x01".to_vec();
    out.extend(Sha256::digest(&data));
    out.extend(data);
    Ok(out)
}
pub(super) fn decode(
    state: &ProjectState,
    doc: &cfb::NativeDocument,
) -> Result<(ProjectState, Registry)> {
    let mut s = state.clone();
    let mut registry = Registry::new();
    if let Some(bytes) = doc.extra_streams.get(STREAM) {
        ensure!(
            bytes.starts_with(b"CFSY\x01"),
            "Unsupported embedded symbol version"
        );
        ensure!(
            (37..=LIMIT + 37).contains(&bytes.len())
                && Sha256::digest(&bytes[37..])[..] == bytes[5..37],
            "Damaged embedded symbols"
        );
        let (id, list): (Id, Vec<Definition>) =
            serde_json::from_slice(&bytes[37..]).context("Invalid embedded symbols")?;
        ensure!(
            id == doc.id && !list.is_empty(),
            "Missing or foreign symbol payload"
        );
        for d in list {
            s.symbols.symbols.push(d.symbol.clone());
            ensure!(
                registry.insert(d.symbol.id, d).is_none(),
                "Duplicate embedded definition"
            );
        }
        ensure!(payload(&s, &registry)? == *bytes, "Unknown embedded fields");
    }
    Ok((s, registry))
}
impl Draft {
    pub(super) fn embed(&self, doc: &mut cfb::NativeDocument) -> Result<()> {
        if self.current().schematic.components.is_empty() {
            doc.extra_streams.remove(STREAM);
        } else {
            doc.extra_streams
                .insert(STREAM.into(), payload(self.current(), &self.sources)?);
        }
        Ok(())
    }
}

pub(super) struct Placement {
    parts: Vec<Definition>,
    index: usize,
    sheet: Id,
    rotation: u16,
    mirrored: bool,
    package: Option<Id>,
    designator: String,
    value: String,
    paused: bool,
    source: Source,
}
enum Source {
    Free(PathBuf, std::sync::Arc<Handle>, [u8; 32]),
    Project(ProjectRevision),
    #[cfg(test)]
    Test,
}
impl Placement {
    fn current(&self) -> &Definition {
        &self.parts[self.index]
    }
    fn begin(lib: &eda_model::SymbolLibrary, id: Id, name: &str, source: Source) -> Result<Self> {
        let sym = lib
            .symbols
            .iter()
            .find(|s| s.id == id)
            .context("Symbol removed")?;
        ensure!(
            eda_engine::generic::family_of(sym).is_none(),
            "Configure generic parts in Components before placement"
        );
        let mut parts = vec![Definition::new(lib.id, name, sym)];
        if let Some(unit) = sym.unit {
            let mut others: Vec<_> = lib
                .symbols
                .iter()
                .filter(|x| {
                    x.unit.is_some_and(|u| {
                        u.family == unit.family && u.style == unit.style && u.number > unit.number
                    })
                })
                .collect();
            others.sort_by_key(|x| x.unit.unwrap().number);
            parts.extend(others.into_iter().map(|x| Definition::new(lib.id, name, x)));
        }
        parts[0].validate()?;
        Ok(Self {
            value: sym.name.clone(),
            parts,
            index: 0,
            sheet: Id::nil(),
            rotation: 0,
            mirrored: false,
            package: None,
            designator: String::new(),
            paused: false,
            source,
        })
    }
    fn compatible(&self, d: &Draft) -> Result<()> {
        let def = self.current();
        if self.index > 0 {
            let prev = self.parts[self.index - 1]
                .symbol
                .unit
                .context("Missing preceding part")?;
            ensure!(
                def.symbol
                    .unit
                    .is_some_and(|u| Some(u.number) == prev.number.checked_add(1)),
                "Missing or duplicate part slot · select another part"
            );
        }
        def.validate()?;
        ensure!(
            d.sources
                .get(&def.symbol.id)
                .is_none_or(|old| old.library == def.library && old.symbol == def.symbol),
            "Conflicting source for this symbol ID · use a separate sheet"
        );
        Ok(())
    }
    fn place(&mut self, d: &mut Draft, lease: &mut Lease, point: Point) -> Result<()> {
        self.compatible(d)?;
        let def = self.current();
        let mut state = d.current().clone();
        let id = def.symbol.id;
        if !state.symbols.symbols.iter().any(|x| x.id == id) {
            state.symbols.symbols.push(def.symbol.clone())
        }
        eda_engine::commands::place_unbound(
            &mut state,
            Command::AddComponent {
                catalog_part: None,
                package_id: self.package,
                mirrored: self.mirrored,
                cut_wire: None,
                footprint_id: None,
                sheet_id: self.sheet,
                symbol_id: id,
                position: coordinate(point),
                rotation: self.rotation,
                designator: self.designator.trim().into(),
                value: self.value.clone(),
            },
        )?;
        let package = state.schematic.components.last().unwrap().package_id;
        let mut sources = d.sources.clone();
        sources.entry(id).or_insert_with(|| def.clone());
        payload(&state, &sources)?;
        d.commit(state, lease)?;
        d.sources = sources;
        if self.index + 1 < self.parts.len() {
            self.index += 1;
            self.package = package;
        } else {
            self.index = 0;
            self.package = None;
            let base = self
                .designator
                .trim()
                .trim_end_matches(|c: char| c.is_ascii_digit());
            let n = self.designator.trim()[base.len()..]
                .parse::<u64>()
                .unwrap_or_default();
            self.designator = format!("{base}{}", n.saturating_add(1));
        }
        Ok(())
    }
}
fn blank(name: String, page: eda_model::schematic::SheetDefaults) -> Result<Snapshot> {
    let mut s = eda_engine::fixture::project_only("");
    s.schematic = eda_engine::fixture::empty_project("").schematic;
    s.schematic.id = Id::new_v4();
    let sheet = &mut s.schematic.sheets[0];
    sheet.id = Id::new_v4();
    sheet.name = name.trim_end_matches(".edasch").into();
    page.install(sheet).map_err(anyhow::Error::msg)?;
    Draft::unnamed(name, s)
}
impl Files {
    pub(in crate::desktop::ui) fn target(&self, nav: &Navigation) -> Option<EditorView> {
        nav.placement_sheet(|id| self.tabs.iter().any(|s| s.key == id && s.kind == 0))
    }
    fn new_sheet(&self) -> Result<Snapshot> {
        let mut standard = sheet_page::PageFormat::default();
        let page = match Preferences::load().and_then(|prefs| {
            standard = prefs.new_sheet;
            prefs.templates.new_schematic(&standard)
        }) {
            Ok(p) => p,
            Err(e) => {
                ensure!(
                    rfd::MessageDialog::new()
                        .set_title("Schematic default unavailable")
                        .set_description(format!(
                            "{e:#}\nUse the standard page without the template?"
                        ))
                        .set_buttons(rfd::MessageButtons::OkCancel)
                        .show()
                        == rfd::MessageDialogResult::Ok,
                    "Placement cancelled"
                );
                standard.defaults()
            }
        };
        let name = (1..)
            .map(|i| format!("Sheet{i}.edasch"))
            .find(|n| {
                !self
                    .tabs
                    .iter()
                    .map(|s| &s.lease)
                    .chain(self.members.iter().map(|(_, l)| l))
                    .any(|l| {
                        l.path
                            .file_name()
                            .is_some_and(|f| f.eq_ignore_ascii_case(n))
                    })
            })
            .unwrap();
        blank(name, page)
    }
    fn prepare(&mut self, nav: &Navigation, mut placement: Placement) -> Result<(Id, Placement)> {
        let mut new = None;
        let tab = match self.target(nav) {
            Some(Free(key)) => self.tabs.iter_mut().find(|s| s.key == key).unwrap(),
            Some(_) => anyhow::bail!(
                "Project target · acquire this part through Components or activate a free sheet"
            ),
            None => new.insert(self.new_sheet()?),
        };
        let key = tab.key;
        let Content::Design(_, index) = &tab.data else {
            unreachable!()
        };
        let d = tab.draft.as_mut().unwrap();
        d.authorize(&mut tab.lease)
            .with_context(|| format!("{} · activate another sheet", tab.lease.path.display()))?;
        placement.compatible(d)?;
        placement.sheet = d.current().schematic.sheets[*index].id;
        let mut state = d.current().clone();
        let sym = &placement.current().symbol;
        state.symbols.symbols.push(sym.clone());
        placement.designator = next_designator(&state, &state.schematic, sym.id);
        if let Some(tab) = new {
            self.tabs.push(tab)
        }
        Ok((key, placement))
    }
    pub(super) fn requested(&mut self, nav: &Navigation) -> Option<(Id, Placement)> {
        let tab = self.tabs.iter_mut().find(|s| Some(s.key) == self.active)?;
        let Content::Library(lib) = &mut tab.data else {
            return None;
        };
        let id = lib.place.take()?;
        let d = tab.draft.as_ref()?;
        let path = &tab.lease.path;
        let source = Source::Free(path.clone(), tab.lease.identity.clone()?, d.source_digest());
        let p = Placement::begin(
            &d.current().symbols,
            id,
            &path.file_name()?.to_string_lossy(),
            source,
        );
        match p.and_then(|p| self.prepare(nav, p)) {
            Ok(pair) => Some(pair),
            Err(e) => {
                self.active_draft()?.message = format!("{e:#}");
                None
            }
        }
    }
    fn active_draft(&mut self) -> Option<&mut Draft> {
        self.tabs
            .iter_mut()
            .find(|s| Some(s.key) == self.active)?
            .draft
            .as_mut()
    }
    pub(super) fn start(&mut self, p: Placement) {
        if let Some(d) = self.active_draft() {
            d.message.clear();
            d.placing = Some(p);
        }
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn project_to_free(&mut self, id: Id) {
        if !self.can_activate_free() {
            return;
        }
        let result = (|| -> Result<_> {
            let s = self.state.as_ref().context("Missing project")?;
            ensure!(
                !self.documents.dirty.contains(&s.symbols.id),
                "Save library edits before placing on a free sheet"
            );
            let name = self.document_name(Tab::Symbols);
            let p = Placement::begin(
                &s.symbols,
                id,
                &Path::new(&name)
                    .file_name()
                    .context("Missing library name")?
                    .to_string_lossy(),
                Source::Project(self.revision.context("Missing revision")?),
            )?;
            self.free.prepare(&self.documents.nav, p)
        })();
        match result {
            Ok((key, p)) => {
                self.select_free(key);
                self.free.start(p)
            }
            Err(e) => self.open_feedback(format!("{e:#}")),
        }
    }
    pub(super) fn check_placement(&mut self, ui: &egui::Ui) {
        if ui.input(|i| i.pointer.primary_released())
            && let Some(p) = self.free.active_draft().and_then(|d| d.placing.as_ref())
            && let Source::Project(rev) = p.source
            && Some(rev) != self.document_status()
            && let Some(d) = self.free.active_draft()
        {
            d.placing = None;
            d.message = "Project changed · select the symbol again".into();
        }
    }
}
impl Placement {
    fn transform(&mut self, key: Key) {
        self.rotation = match key {
            Key::Space => (self.rotation + 270) % 360,
            Key::R => (self.rotation + 90) % 360,
            Key::X | Key::Y => {
                self.mirrored = !self.mirrored;
                (if key == Key::X { 360 } else { 540 } - self.rotation) % 360
            }
            _ => self.rotation,
        }
    }
    fn inputs(&mut self, ui: &mut egui::Ui) {
        let tab = exact_key(ui, Key::Tab, |m| m.is_none());
        let focus = tab && !self.paused;
        if focus {
            self.paused = true;
        }
        if self.paused {
            ui.horizontal_wrapped(|ui| {
                for (label, text) in [
                    ("Designator", &mut self.designator),
                    ("Value", &mut self.value),
                ] {
                    ui.label(label);
                    let field = ui.add(egui::TextEdit::singleline(text).desired_width(138.));
                    if focus && label == "Designator" || tab && !focus && label == "Value" {
                        field.request_focus();
                        if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), field.id) {
                            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(text.chars().count()),
                            )));
                            st.store(ui.ctx(), field.id);
                        }
                    }
                }
                if ui.button("Resume").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                    self.paused = false;
                }
            });
        } else if !ui.ctx().text_edit_focused() {
            if exact_key(ui, Key::Space, |m| m.shift && !m.ctrl && !m.alt) {
                self.transform(Key::R)
            }
            for key in [Key::X, Key::Y, Key::Space] {
                if exact_key(ui, key, |m| m.is_none()) {
                    self.transform(key)
                }
            }
        }
    }
    fn unchanged(&self) -> bool {
        if let Source::Free(path, handle, digest) = &self.source {
            return Handle::from_path(path).is_ok_and(|h| h == **handle)
                && std::fs::read(path).is_ok_and(|b| Sha256::digest(b)[..] == digest[..]);
        }
        true
    }
}

impl Draft {
    pub(super) fn controls(&mut self, ui: &mut egui::Ui, lease: &Lease, index: usize) {
        if self.placing.is_none() {
            return;
        }
        let sheet = &self.current().schematic.sheets[index];
        if ui.input(|i| i.key_pressed(Key::Escape) || i.pointer.secondary_pressed())
            || self.placing.as_ref().is_some_and(|p| p.sheet != sheet.id)
        {
            self.placing = None;
            self.message = "Placement cancelled".into();
            return;
        }
        ui.strong(format!(
            "Place on {} · {}",
            sheet.name,
            lease.path.display()
        ));
        let p = self.placing.as_mut().unwrap();
        ui.label(format!(
            "{} · {} · {} · Unbound · Space rotate · X/Y flip · Tab properties · Esc stop",
            p.current().symbol.part_designator(&p.designator),
            p.value,
            p.current()
                .symbol
                .unit
                .map(|u| u.label())
                .unwrap_or_default()
        ));
        p.inputs(ui);
    }
    pub(super) fn draw_components(&self, v: &View, p: &egui::Painter, index: usize) {
        if self.pcb {
            return;
        }
        let s = self.current();
        for c in &s.schematic.components {
            if c.sheet_id == s.schematic.sheets[index].id
                && let Some(sym) = s.symbols.symbols.iter().find(|x| x.id == c.symbol_id)
            {
                draw_symbol(
                    p,
                    v,
                    sym,
                    c.position,
                    (c.rotation, c.mirrored),
                    (
                        &sym.part_designator(&c.designator),
                        &c.value,
                        Some(&c.part_options),
                    ),
                    Some(Color32::LIGHT_BLUE),
                );
            }
        }
    }
    pub(super) fn float(
        &mut self,
        v: &View,
        p: &egui::Painter,
        r: &egui::Response,
        index: usize,
        lease: &mut Lease,
    ) -> bool {
        let Some(mut part) = self.placing.take() else {
            return false;
        };
        let mut changed = false;
        if !part.paused
            && let Some(pos) = r.hover_pos()
        {
            let point = v.native_at_step(pos, self.grid(index));
            let sym = &part.current().symbol;
            draw_symbol(
                p,
                v,
                sym,
                point,
                (part.rotation, part.mirrored),
                (&sym.part_designator(&part.designator), &part.value, None),
                Some(Color32::YELLOW),
            );
            p.circle_stroke(v.screen(point), 4., (1., Color32::WHITE));
            if r.clicked() {
                if !part.unchanged() {
                    self.message = "Library changed · reopen and select the symbol again".into();
                    return false;
                }
                match part.place(self, lease, point) {
                    Ok(()) => {
                        changed = true;
                        self.message = format!("Placed at {}, {}", point.x, point.y);
                        if let Err(e) = part.compatible(self) {
                            self.message = format!("Repeat stopped · {e:#}");
                            return true;
                        }
                    }
                    Err(e) => self.message = format!("{e:#}"),
                }
            }
        }
        self.placing = Some(part);
        changed
    }
    pub(super) fn details(&self, page: &mut Design, index: usize) -> Result<()> {
        let s = self.current();
        let sheet = &s.schematic.sheets[index];
        for c in s
            .schematic
            .components
            .iter()
            .filter(|c| c.sheet_id == sheet.id)
        {
            if let Some(def) = self.sources.get(&c.symbol_id) {
                page.extents.extend(
                    symbol_body_corners(&def.symbol)
                        .into_iter()
                        .chain(def.symbol.annotations.iter().map(|t| t.position))
                        .map(|q| eda_engine::connectivity::pin_position(c, q)),
                );
                let point = page
                    .objects
                    .iter_mut()
                    .find(|x| x.label == format!("? {}", c.designator) && x.path == [c.position]);
                if let Some(point) = point {
                    point.label.clear();
                    point.info = serde_json::to_string(&("Unbound", c, def))?;
                }
                for pin in &def.symbol.pins {
                    if !pin.hidden {
                        page.add(
                            &[eda_engine::connectivity::pin_position(c, pin.position)],
                            String::new(),
                            Color32::LIGHT_BLUE,
                            0,
                            &("Unbound", c, pin, &def.basename, &def.symbol.name),
                        )?;
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
