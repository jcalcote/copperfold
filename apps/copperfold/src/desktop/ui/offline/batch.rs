//! Cell drafts stay separate from validated specifications. This allows
//! Cut/Delete and intermediate invalid input without inventing zero ratings.
use super::*;
use anyhow::{Context, Result, bail, ensure};
use eda_engine::component_library::batch::{Draft, Library, Output};
use egui::{Key, Ui, vec2};
use std::path::PathBuf;

const HEAD: [&str; 11] = [
    "Origin",
    "Family · Revision",
    "Value",
    "Power mW",
    "Voltage mV",
    "Current mA",
    "Tolerance ppm",
    "Tempco ppm/K",
    "Construction",
    "Symbol",
    "Footprint",
];
const WIDTH: [f32; 11] = [138., 145., 96., 86., 86., 86., 108., 113., 119., 128., 181.];
const MODEL: usize = 10;
const VALUE: usize = 2;
const LAST: usize = 8;
const SCALAR_ONLY: &str =
    "Edit one field at a time. Press Esc and paste on the grid for multiple cells.";
const LINK: &str = "cfrev-model:";
type Cell = (Id, usize);

#[derive(Clone, PartialEq)]
struct Row {
    source: Draft,
    cells: [String; 11],
    model: Option<usize>,
}
impl Row {
    fn id(&self) -> Id {
        self.source.family_id
    }
    fn new(source: Draft, library: &Library) -> Result<Self> {
        let s = &source.spec;
        let r = &s.ratings;
        let i = source.origin;
        let (path, e) = &library.sources()[i];
        let cells = [
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            format!(
                "{} · {:.8} r{}",
                s.family,
                e.identity.family_id.to_string(),
                e.identity.number
            ),
            s.value.clone(),
            r.power_mw.to_string(),
            r.voltage_mv.to_string(),
            r.current_ma.to_string(),
            r.tolerance_ppm.to_string(),
            r.tempco_ppm.to_string(),
            r.construction.clone(),
            s.part()?.symbol.name,
            format!("{} · {:.10}", s.footprint()?.name, e.models),
        ];
        Ok(Self {
            source,
            cells,
            model: Some(i),
        })
    }
    fn duplicate(&self) -> Self {
        let mut row = self.clone();
        row.source = row.source.duplicate();
        row.cells[1] = format!(
            "{} · {:.8} r1 copy",
            row.source.spec.family,
            row.id().to_string()
        );
        row
    }
    fn parse(&self, lib: &Library) -> Result<Draft, (usize, String)> {
        let mut d = self.source.clone();
        let i = self
            .model
            .ok_or((MODEL, "Choose a footprint link".into()))?;
        d.assign(&lib.sources()[i].1)
            .map_err(|e| (MODEL, e.to_string()))?;
        let s = &mut d.spec;
        s.value.clone_from(&self.cells[VALUE]);
        let number = |i: usize| {
            self.cells[i]
                .parse::<u32>()
                .map_err(|_| (i, "Enter a whole number, 0 for unspecified".to_string()))
        };
        let r = &mut s.ratings;
        r.power_mw = number(3)?;
        r.voltage_mv = number(4)?;
        r.current_ma = number(5)?;
        r.tolerance_ppm = number(6)?;
        if r.tolerance_ppm > 1_000_000 {
            return Err((6, "Tolerance exceeds 100%".into()));
        }
        r.tempco_ppm = number(7)?;
        r.construction.clone_from(&self.cells[LAST]);
        if r.construction.len() > 256 || r.construction.contains(char::is_control) {
            return Err((LAST, "Use one line up to 256 bytes".into()));
        }
        s.validate().map_err(|e| (VALUE, e.to_string()))?;
        Ok(d)
    }
}

#[derive(Clone, Copy)]
enum Action {
    Copy,
    Cut,
    Paste,
    Clear,
    CopyRows,
    CutRows,
    PasteRows,
    Duplicate,
    Remove,
    Undo,
    Redo,
    Edit,
    Assign(usize),
    Validate,
    Save,
    Close,
}

struct Editing {
    cell: Cell,
    text: String,
    first: bool,
}

pub(in crate::desktop::ui) struct Editor {
    lib: Library,
    originals: Vec<Row>,
    rows: Vec<Row>,
    undo: Vec<Vec<Row>>,
    redo: Vec<Vec<Row>>,
    selection: HashSet<Id>,
    focus: Option<Cell>,
    anchor: Option<Id>,
    editing: Option<Editing>,
    clipboard: Vec<Row>,
    sort: Option<(usize, bool)>,
    visible: [bool; 11],
    filter: String,
    search: String,
    link: usize,
    pin: Option<String>,
    issues: HashMap<Id, (usize, String)>,
    message: String,
    error: bool,
    review: Option<Vec<Output>>,
    closing: bool,
    first: bool,
}

impl Editor {
    pub(super) fn new(files: Vec<(PathBuf, Entry)>) -> Result<Self> {
        let lib = Library::open(files)?;
        let rows = lib
            .drafts()
            .into_iter()
            .map(|d| Row::new(d, &lib))
            .collect::<Result<Vec<_>>>()?;
        let mut visible = [true; 11];
        visible[4..9].fill(false);
        Ok(Self {
            lib,
            originals: rows.clone(),
            rows,
            undo: vec![],
            redo: vec![],
            selection: Default::default(),
            focus: None,
            anchor: None,
            editing: None,
            clipboard: vec![],
            sort: None,
            visible,
            filter: String::new(),
            search: String::new(),
            link: 0,
            pin: None,
            issues: Default::default(),
            message:
                "Double-click or Enter to edit · Ctrl/Shift selects down a column · 0 = unspecified"
                    .into(),
            error: false,
            review: None,
            closing: false,
            first: true,
        })
    }
    fn order(&self) -> Vec<usize> {
        let terms = self.filter.to_lowercase();
        let mut indices = (0..self.rows.len())
            .filter(|&i| {
                terms.is_empty()
                    || terms.split('|').any(|t| {
                        !t.trim().is_empty()
                            && self.rows[i]
                                .cells
                                .iter()
                                .any(|v| v.to_lowercase().contains(t.trim()))
                    })
            })
            .collect::<Vec<_>>();
        if let Some((j, reverse)) = self.sort {
            indices.sort_by(|&a, &b| {
                let a = &self.rows[a].cells[j];
                let b = &self.rows[b].cells[j];
                let order = if (3..=7).contains(&j) {
                    a.parse::<u32>().ok().cmp(&b.parse::<u32>().ok())
                } else {
                    a.cmp(b)
                };
                if reverse { order.reverse() } else { order }
            });
        }
        indices
    }
    fn same_link(&self, a: usize, b: usize) -> bool {
        let a = &self.lib.sources()[a].1;
        let b = &self.lib.sources()[b].1;
        a.models == b.models
            && a.spec.package == b.spec.package
            && a.spec.arrays == b.spec.arrays
            && a.spec.physical == b.spec.physical
    }
    fn pending(&self, row: &Row) -> bool {
        let old = &self.originals[row.source.origin];
        row.id() != old.id()
            || row.cells != old.cells
            || !row
                .model
                .is_some_and(|i| self.same_link(i, row.source.origin))
    }
    fn reset(&mut self) {
        self.selection.clear();
        self.focus = None;
        self.anchor = None;
        self.editing = None;
    }
    fn revalidate(&mut self) {
        self.issues = self
            .rows
            .iter()
            .filter_map(|r| Some((r.id(), r.parse(&self.lib).err()?)))
            .collect();
        let visible = self
            .order()
            .into_iter()
            .map(|i| self.rows[i].id())
            .collect::<HashSet<_>>();
        self.selection.retain(|id| visible.contains(id));
        if self.focus.is_some_and(|(id, _)| !visible.contains(&id)) {
            self.reset();
        }
        self.review = None;
    }
    fn record(&mut self, rows: Vec<Row>) {
        if self.rows == rows {
            return;
        }
        if self.error {
            self.message.clear();
        }
        self.undo.push(std::mem::replace(&mut self.rows, rows));
        self.redo.clear();
        self.revalidate();
    }
    fn selected(&self) -> Result<(Vec<usize>, usize)> {
        let (_, col) = self.focus.context("Select a cell")?;
        let indices = self
            .order()
            .into_iter()
            .filter(|&i| self.selection.contains(&self.rows[i].id()))
            .collect::<Vec<_>>();
        ensure!(
            !indices.is_empty() && self.visible[col],
            "Select visible cells"
        );
        Ok((indices, col))
    }
    fn select(&mut self, cell: Cell, m: egui::Modifiers) {
        let (id, col) = cell;
        if self.focus.is_none_or(|(_, j)| j != col) {
            self.reset();
        }
        if m.shift
            && let Some(anchor) = self.anchor
        {
            let order = self.order();
            let pos = |x| order.iter().position(|&i| self.rows[i].id() == x);
            if let (Some(a), Some(b)) = (pos(anchor), pos(id)) {
                if !m.command {
                    self.selection.clear();
                }
                self.selection.extend(
                    order[a.min(b)..=a.max(b)]
                        .iter()
                        .map(|&i| self.rows[i].id()),
                );
            }
        } else {
            if !m.command {
                self.selection.clear();
            }
            if !self.selection.insert(id) {
                self.selection.remove(&id);
            }
            self.anchor = Some(id);
        }
        self.focus = self
            .selection
            .contains(&id)
            .then_some(cell)
            .or_else(|| self.selection.iter().next().map(|&i| (i, col)));
        if self.focus.is_none() {
            self.reset();
        }
    }
    fn assign(&mut self, link: Option<usize>) -> Result<()> {
        let (indices, col) = self.selected()?;
        ensure!(col == MODEL, "Select footprint cells");
        let mut rows = self.rows.clone();
        for i in indices {
            let r = &mut rows[i];
            if let Some(k) = link {
                r.source
                    .clone()
                    .assign(&self.lib.sources()[k].1)
                    .with_context(|| format!("{} · Footprint", r.cells[0]))?;
                r.cells[MODEL].clone_from(&self.originals[k].cells[MODEL]);
            } else {
                r.cells[MODEL].clear();
            }
            r.model = link;
        }
        self.record(rows);
        Ok(())
    }
    fn paste(&mut self, text: &str, strict: bool) -> Result<()> {
        let (mut targets, col) = self.selected()?;
        if col == MODEL {
            if !strict && text.is_empty() {
                return self.assign(None);
            }
            let link = self
                .lib
                .sources()
                .iter()
                .position(|(_, e)| Some(e.identity.digest.as_str()) == text.strip_prefix(LINK))
                .context("Use a loaded Model Link, not a package name")?;
            return self.assign(Some(link));
        }
        ensure!((VALUE..=LAST).contains(&col), "Read-only column");
        ensure!(
            !text.starts_with(LINK),
            "Model links require Footprint cells"
        );
        let text = text.replace("\r\n", "\n");
        // Spreadsheet rows can have a final terminator. Remove only one,
        // preserving any preceding blank rows written by Copy.
        let grid = text
            .strip_suffix('\n')
            .unwrap_or(&text)
            .split('\n')
            .map(|s| s.split('\t').collect::<Vec<_>>())
            .collect::<Vec<_>>();
        let width = grid[0].len();
        ensure!(
            grid.iter().all(|r| r.len() == width),
            "Ragged clipboard rectangle"
        );
        let columns = (col..=LAST)
            .filter(|&i| self.visible[i])
            .take(width)
            .collect::<Vec<_>>();
        ensure!(
            columns.len() == width,
            "Paste crosses the last visible parameter"
        );
        if targets.len() == 1 {
            let order = self.order();
            let start = order.iter().position(|&i| i == targets[0]).unwrap();
            targets = order
                .get(start..start + grid.len())
                .context("Paste crosses the last visible row")?
                .to_vec();
        } else {
            ensure!(
                width == 1 && (grid.len() == 1 || grid.len() == targets.len()),
                "Selection and clipboard size differ"
            );
        }
        let mut rows = self.rows.clone();
        for (y, i) in targets.into_iter().enumerate() {
            let r = &mut rows[i];
            for (x, &j) in columns.iter().enumerate() {
                r.cells[j] = grid[y % grid.len()][x].into();
            }
            if strict && let Err((j, why)) = r.parse(&self.lib) {
                bail!("{} · {} · {why}", r.cells[0], HEAD[j]);
            }
        }
        self.record(rows);
        Ok(())
    }
    fn drafts(&self) -> Result<Vec<Draft>> {
        self.rows
            .iter()
            .map(|r| {
                r.parse(&self.lib)
                    .map_err(|(j, e)| anyhow::anyhow!("{} · {} · {e}", r.cells[0], HEAD[j]))
            })
            .collect()
    }
    fn finish(&mut self) -> Result<()> {
        if let Some(edit) = self.editing.take() {
            ensure!(!edit.text.contains(char::is_control), "{SCALAR_ONLY}");
            self.paste(&edit.text, false)?;
        }
        Ok(())
    }
    fn action(&mut self, ctx: &egui::Context, a: Action) -> Result<()> {
        self.finish()?;
        use Action::*;
        match a {
            Undo | Redo => {
                let (from, to) = if matches!(a, Undo) {
                    (&mut self.undo, &mut self.redo)
                } else {
                    (&mut self.redo, &mut self.undo)
                };
                let rows = from.pop().context("No more draft history")?;
                to.push(std::mem::replace(&mut self.rows, rows));
                self.reset();
                self.revalidate();
            }
            Edit => {
                let cell = self.focus.context("Select an editable cell")?;
                if cell.1 == MODEL {
                    self.message =
                        "Choose a Model Link above · double-click, drag or search and press Enter"
                            .into();
                } else {
                    ensure!((VALUE..=LAST).contains(&cell.1), "Read-only column");
                    let row = self
                        .rows
                        .iter()
                        .find(|r| r.id() == cell.0)
                        .context("Select a row")?;
                    self.editing = Some(Editing {
                        cell,
                        text: row.cells[cell.1].clone(),
                        first: true,
                    });
                }
            }
            Validate | Save => {
                let outputs = self.lib.review(&self.drafts()?)?;
                self.message = if outputs.is_empty() {
                    "No changes · no files written".into()
                } else {
                    format!("{} validated · Save to review all changes", outputs.len())
                };
                if matches!(a, Save) && !outputs.is_empty() {
                    self.review = Some(outputs);
                }
            }
            Close => self.closing = true,
            Assign(k) => self.assign(Some(k))?,
            Paste => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            Clear => self.paste("", false)?,
            Copy | Cut => {
                let (indices, col) = self.selected()?;
                let text = if col == MODEL {
                    let k = self.rows[indices[0]]
                        .model
                        .context("Choose a model first")?;
                    ensure!(
                        indices
                            .iter()
                            .all(|&i| self.rows[i].model.is_some_and(|m| self.same_link(m, k))),
                        "Copy one model at a time"
                    );
                    format!("{LINK}{}", self.lib.sources()[k].1.identity.digest)
                } else {
                    let mut text = indices
                        .iter()
                        .map(|&i| self.rows[i].cells[col].as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                    // Terminate every row of a column, even empty final cells.
                    if indices.len() > 1 {
                        text.push('\n');
                    }
                    text
                };
                if matches!(a, Cut) {
                    self.paste("", false)?;
                }
                ctx.copy_text(text);
            }
            CopyRows | CutRows | PasteRows | Duplicate | Remove => {
                let selected = if matches!(a, PasteRows) {
                    ensure!(!self.clipboard.is_empty(), "Copy definitions first");
                    self.clipboard.clone()
                } else {
                    self.selected()?
                        .0
                        .into_iter()
                        .map(|i| self.rows[i].clone())
                        .collect()
                };
                if matches!(a, CopyRows | CutRows) {
                    self.clipboard.clone_from(&selected);
                }
                if !matches!(a, CopyRows) {
                    let mut rows = self.rows.clone();
                    if matches!(a, Remove | CutRows) {
                        rows.retain(|r| !self.selection.contains(&r.id()));
                    } else {
                        rows.extend(selected.iter().map(Row::duplicate));
                        self.message =
                            "Appended as new families · no candidates or approvals".into();
                    }
                    self.reset();
                    self.record(rows);
                }
            }
        }
        Ok(())
    }
}

struct DragLink(usize);

fn menu(ui: &mut Ui, a: &mut Option<Action>) {
    use Action::*;
    for (title, key, action) in [
        ("Edit cell", "Enter", Edit),
        ("Cut", "Ctrl+X", Cut),
        ("Copy", "Ctrl+C", Copy),
        ("Paste", "Ctrl+V", Paste),
        ("Clear", "Delete", Clear),
        ("Make a copy of the component", "Ctrl+D", Duplicate),
        ("Cut definitions", "Ctrl+Shift+X", CutRows),
        ("Copy definitions", "Ctrl+Shift+C", CopyRows),
        ("Paste as new definitions", "Ctrl+Shift+V", PasteRows),
        ("Remove from draft", "Ctrl+Delete", Remove),
        ("Undo", "Ctrl+Z", Undo),
        ("Redo", "Ctrl+Y", Redo),
    ] {
        if ui
            .add(egui::Button::new(title).shortcut_text(key))
            .clicked()
        {
            *a = Some(action);
            ui.close();
        }
    }
    ui.small("Definition paste appends new families.\nIt never overwrites a focused row.");
}

impl Editor {
    fn feedback(&mut self, result: Result<()>) {
        self.error = result.is_err();
        if let Err(e) = result {
            self.message = format!("{e:#}");
        }
    }
    fn input(&mut self, ui: &mut Ui, a: &mut Option<Action>) {
        if egui::Popup::is_any_open(ui.ctx()) {
            return;
        }
        if self.editing.is_some() {
            // TextEdit normalizes line breaks. Reject rectangles before it
            // transforms the payload or replaces the highlighted field.
            let rejected = ui.input_mut(|i| {
                let before = i.events.len();
                i.events.retain(
                    |event| !matches!(event,egui::Event::Paste(s) if s.contains(char::is_control)),
                );
                before != i.events.len()
            });
            if rejected {
                self.message = SCALAR_ONLY.into();
                self.error = true;
            }
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.editing = None;
            } else if ui.input(|i| i.key_pressed(Key::Enter)) {
                let result = self.finish();
                self.feedback(result);
            }
            return;
        }
        if ui.ctx().text_edit_focused() {
            return;
        }
        use Action::*;
        for event in ui.input(|i| i.events.clone()) {
            match event {
                egui::Event::Copy => *a = Some(Copy),
                egui::Event::Cut => *a = Some(Cut),
                egui::Event::Paste(text) => {
                    let result = self.paste(&text, true);
                    self.feedback(result);
                }
                egui::Event::Key {
                    key,
                    modifiers: m,
                    pressed: true,
                    repeat: false,
                    ..
                } => {
                    *a = Some(match (key, m.command, m.shift) {
                        (Key::X, true, true) => CutRows,
                        (Key::C, true, true) => CopyRows,
                        (Key::V, true, true) => PasteRows,
                        (Key::D, true, false) => Duplicate,
                        (Key::Delete, true, _) => Remove,
                        (Key::Delete, false, _) => Clear,
                        (Key::Z, true, false) => Undo,
                        (Key::Y, true, false) => Redo,
                        (Key::S, true, false) => Save,
                        (Key::Enter | Key::F2, false, _) => Edit,
                        (Key::Escape, false, _) => Close,
                        _ => continue,
                    });
                }
                _ => {}
            }
        }
    }
    fn links(&mut self, ui: &mut Ui, a: &mut Option<Action>) {
        fn group(ui: &mut Ui, width: f32, contents: impl FnOnce(&mut Ui)) {
            ui.group(|ui| {
                ui.set_width(width);
                ui.vertical(contents);
            });
        }
        ui.horizontal_top(|ui| {
            group(ui, 189., |ui| {
                ui.strong("Required Models/Parameters");
                egui::ScrollArea::vertical()
                    .id_salt("show")
                    .max_height(158.)
                    .show(ui, |ui| {
                        for i in [9, 10, 2, 3, 4, 5, 6, 7, 8] {
                            if ui.checkbox(&mut self.visible[i], HEAD[i]).changed()
                                && self.focus.is_some_and(|(_, j)| i == j)
                            {
                                self.reset();
                            }
                        }
                    });
            });
            group(ui, 360., |ui| {
                ui.strong("Model Links");
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .desired_width(322.)
                        .hint_text("Search links · Enter to assign"),
                );
                let query = self.search.to_lowercase();
                let mut found = None;
                egui::ScrollArea::both()
                    .id_salt("links")
                    .max_height(106.)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (i, r) in self.originals.iter().enumerate() {
                            let label =
                                format!("{}   {}   {}", r.cells[MODEL], r.cells[0], r.cells[1]);
                            if !label.to_lowercase().contains(&query) {
                                continue;
                            }
                            found.get_or_insert(i);
                            let entry = &self.lib.sources()[i].1;
                            let response = ui
                                .add(
                                    egui::Button::selectable(i == self.link, label)
                                        .sense(egui::Sense::click_and_drag()),
                                )
                                .on_hover_text(format!(
                                    "{}\nModel {}",
                                    entry.identity.digest, entry.models
                                ));
                            response.dnd_set_drag_payload(DragLink(i));
                            if response.clicked() || response.drag_started() {
                                self.link = i;
                                self.pin = None;
                            }
                            if response.double_clicked() {
                                *a = Some(Action::Assign(i));
                            }
                        }
                        if found.is_none() {
                            ui.weak("No matching models");
                        }
                    });
                if search.changed()
                    && let Some(i) = found
                {
                    self.link = i;
                    self.pin = None;
                }
                if ui
                    .add_enabled(found.is_some(), egui::Button::new("Assign footprint"))
                    .clicked()
                    || (search.lost_focus()
                        && ui.input(|i| i.key_pressed(Key::Enter))
                        && found.is_some())
                {
                    *a = Some(Action::Assign(self.link));
                }
            });
            group(ui, 324., |ui| {
                let entry = &self.lib.sources()[self.link].1;
                ui.strong(format!(
                    "{} · {}",
                    self.originals[self.link].cells[0], self.originals[self.link].cells[MODEL]
                ));
                if let (Ok(p), Ok(fp)) = (entry.spec.part(), entry.spec.footprint()) {
                    crate::desktop::library::preview_models(ui, &p.symbol, &fp, &mut self.pin);
                }
            });
        });
    }
    fn grid(&mut self, ui: &mut Ui, a: &mut Option<Action>) {
        let order = self.order();
        let columns = (0..HEAD.len())
            .filter(|&i| self.visible[i])
            .collect::<Vec<_>>();
        let width = columns.iter().map(|&i| WIDTH[i]).sum();
        let mut hit = None;
        let mut end = false;
        ui.spacing_mut().item_spacing = vec2(0., 1.);
        let (rect, _) = ui.allocate_exact_size(vec2(width, 25.), egui::Sense::hover());
        let mut x = rect.left();
        for &j in &columns {
            let r = egui::Rect::from_min_size(egui::pos2(x, rect.top()), vec2(WIDTH[j] - 1., 25.));
            let label = match self.sort {
                Some((i, rev)) if i == j => format!("{} {}", HEAD[i], if rev { "v" } else { "^" }),
                _ => HEAD[j].into(),
            };
            if ui.put(r, egui::Button::new(label).truncate()).clicked() {
                self.sort = Some((j, self.sort == Some((j, false))));
            }
            x += WIDTH[j];
        }
        for (n, i) in order.iter().copied().enumerate() {
            let row = &self.rows[i];
            let id = row.id();
            let (rect, _) = ui.allocate_exact_size(vec2(width, 25.), egui::Sense::hover());
            let mut x = rect.left();
            let original = &self.originals[row.source.origin];
            for &j in &columns {
                let cell = (id, j);
                let r =
                    egui::Rect::from_min_size(egui::pos2(x, rect.top()), vec2(WIDTH[j] - 1., 25.));
                x += WIDTH[j];
                if let Some(edit) = &mut self.editing
                    && edit.cell == cell
                {
                    let edit_id = ui.scope_id().with(("draft", cell));
                    let resp = ui.put(
                        r,
                        egui::TextEdit::singleline(&mut edit.text)
                            .id(edit_id)
                            .desired_width(r.width()),
                    );
                    if std::mem::take(&mut edit.first) {
                        resp.request_focus();
                        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), edit_id) {
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(0),
                                    egui::text::CCursor::new(edit.text.chars().count()),
                                )));
                            state.store(ui.ctx(), edit_id);
                        }
                    } else {
                        end |= resp.lost_focus() || resp.clicked_elsewhere();
                    }
                    continue;
                }
                let resp = ui.interact(r, ui.scope_id().with(cell), egui::Sense::click());
                let selected =
                    self.selection.contains(&id) && self.focus.is_some_and(|(_, c)| j == c);
                let bad = self.issues.get(&id).filter(|(c, _)| j == *c || j == 0);
                let changed = row.cells[j] != original.cells[j] || (j == 0 && self.pending(row));
                let fill = if selected {
                    ui.visuals().selection.bg_fill
                } else if bad.is_some() {
                    Color32::from_rgb(108, 39, 37)
                } else if resp.hovered() {
                    ui.visuals().widgets.hovered.bg_fill
                } else if n % 2 == 0 {
                    ui.visuals().faint_bg_color
                } else {
                    ui.visuals().extreme_bg_color
                };
                let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
                painter.rect_filled(r, 0., fill);
                if self.focus == Some(cell) {
                    painter.rect_stroke(
                        r,
                        0.,
                        egui::Stroke::new(1.5, Color32::WHITE),
                        egui::StrokeKind::Inside,
                    );
                }
                let color = if bad.is_some() {
                    Color32::LIGHT_RED
                } else if changed {
                    Color32::YELLOW
                } else {
                    ui.visuals().text_color()
                };
                let prefix = if bad.is_some() {
                    "! "
                } else if changed {
                    "* "
                } else {
                    ""
                };
                painter.text(
                    r.left_center() + vec2(5., 0.),
                    egui::Align2::LEFT_CENTER,
                    format!("{prefix}{}", row.cells[j]),
                    egui::FontId::proportional(13.),
                    color,
                );
                let (path, entry) = &self.lib.sources()[row.source.origin];
                let tip = bad.map_or_else(
                    || {
                        format!(
                            "{}\n{}\n{} · r{}\n{}",
                            row.cells[j],
                            path.display(),
                            entry.identity.family_id,
                            entry.identity.number,
                            entry.identity.digest
                        )
                    },
                    |(col, reason)| format!("{} · {reason}", HEAD[*col]),
                );
                let resp = resp.on_hover_text(tip);
                if resp.clicked() || (resp.secondary_clicked() && !selected) {
                    let m = ui.input(|i| i.modifiers);
                    if !selected || m.command || m.shift {
                        hit = Some((cell, m));
                    }
                    if resp.double_clicked() && !m.command && !m.shift {
                        *a = Some(Action::Edit);
                    }
                }
                resp.context_menu(|ui| menu(ui, a));
                if j == MODEL
                    && let Some(link) = resp.dnd_release_payload::<DragLink>()
                {
                    if !selected {
                        hit = Some((cell, egui::Modifiers::NONE));
                    }
                    *a = Some(Action::Assign(link.0));
                }
            }
        }
        if order.is_empty() {
            ui.weak("No definitions · clear the filter, paste definitions or undo removal.");
        }
        if end || hit.is_some() {
            let result = self.finish();
            self.feedback(result);
        }
        if let Some((cell, m)) = hit {
            self.select(cell, m);
        }
    }
    fn body(&mut self, ui: &mut Ui) {
        let mut a = None;
        self.input(ui, &mut a);
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Edit", |ui| menu(ui, &mut a));
            if ui.button("Validate").clicked() {
                a = Some(Action::Validate);
            }
            if ui.button("Save…").clicked() {
                a = Some(Action::Save);
            }
            if ui.button("Cancel").clicked() {
                a = Some(Action::Close);
            }
            let order = self.order();
            let pending = self.rows.iter().filter(|r| self.pending(r)).count();
            let hidden = pending
                - order
                    .iter()
                    .filter(|&&i| self.pending(&self.rows[i]))
                    .count();
            ui.strong(format!(
                "{} definitions · {} selected · {pending} pending · {hidden} hidden · {} invalid",
                self.rows.len(),
                self.selection.len(),
                self.issues.len()
            ));
        });
        egui::ScrollArea::vertical()
            .id_salt("status")
            .max_height(22.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.colored_label(
                    if self.error {
                        Color32::LIGHT_RED
                    } else {
                        ui.visuals().text_color()
                    },
                    if self.message.is_empty(){
                        self.rows.iter().find_map(|r|self.issues.get(&r.id()).map(|(j,why)|format!("{} · {} · {why}",r.cells[0],HEAD[*j]))).unwrap_or_else(||"Double-click or Enter to edit · Ctrl/Shift selects down a column · 0 = unspecified".into())
                    }else{self.message.clone()},
                );
            });
        let top = (ui.available_height() * 0.47).clamp(80., 228.);
        egui::ScrollArea::both()
            .max_height(top)
            .id_salt("models")
            .show(ui, |ui| self.links(ui, &mut a));
        ui.horizontal_wrapped(|ui| {
            ui.strong("Component Definitions");
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .desired_width(180.)
                    .hint_text("Filter · use | for alternatives"),
            );
            let clear = ui.button("Clear filter").clicked();
            if response.changed() || clear {
                if clear {
                    self.filter.clear();
                }
                let result = self.finish();
                self.feedback(result);
                self.reset();
            }
            ui.small("* Changed    ! Invalid");
        });
        egui::ScrollArea::both()
            .id_salt("definitions")
            .auto_shrink([false, false])
            .show(ui, |ui| self.grid(ui, &mut a));
        if let Some(a) = a {
            self.message.clear();
            let result = self.action(ui.ctx(), a);
            self.feedback(result);
        }
    }
    fn confirmation(&mut self, ui: &mut Ui) -> Option<usize> {
        let outputs = self.review.as_ref()?;
        ui.strong(format!(
            "Review all {} files, including hidden changes",
            outputs.len()
        ));
        ui.label("New external files cannot be undone. Placed components remain unchanged.");
        let back = ui.input(|i| i.key_pressed(Key::Escape));
        let mut confirm = false;
        let mut cancel = back;
        ui.horizontal(|ui| {
            cancel |= ui.button("Back").clicked();
            confirm = ui.button("Confirm Save").clicked();
        });
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for out in outputs {
                    let (path, source) = &self.lib.sources()[out.origin];
                    ui.separator();
                    ui.strong(format!(
                        "{} · {} r{} -> {} r{}",
                        if out.entry.parent.is_none() {
                            "Copy"
                        } else {
                            "Successor"
                        },
                        path.display(),
                        source.identity.number,
                        out.entry.spec.value,
                        out.entry.identity.number
                    ));
                    ui.label(format!(
                        "Source {} · {}",
                        source.identity.family_id, source.identity.digest
                    ));
                    ui.label(format!("Destination {}", out.path.display()));
                    for line in &out.changes {
                        ui.label(line);
                    }
                }
            });
        if confirm && !cancel {
            let result = self
                .drafts()
                .and_then(|drafts| self.lib.publish(&drafts, outputs));
            if result.is_ok() {
                return Some(outputs.len());
            }
            self.feedback(result);
            self.review = None;
        } else if cancel {
            self.review = None;
        }
        None
    }
}

impl Browser {
    pub(in crate::desktop::ui) fn batch_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.batch.take() else {
            return;
        };
        let mut open = true;
        let mut discard = false;
        let mut saved = None;
        let bounds = (ctx.content_rect().size() - vec2(32., 76.)).max(vec2(320., 260.));
        surface::tool("Component Editor")
            .id(egui::Id::unique("component revisions"))
            .order(egui::Order::Foreground)
            .open(&mut open)
            .default_size(vec2(982., 564.).min(bounds))
            .min_size(vec2(320., 260.))
            .max_size(bounds)
            .resizable(true)
            .show(ctx, |ui| {
                ui.memory_mut(|m| m.set_modal_layer(ui.layer_id()));
                if d.first {
                    ctx.move_to_top(ui.layer_id());
                    ctx.request_repaint();
                    d.first = false;
                }
                ui.spacing_mut().item_spacing = vec2(5., 4.);
                if d.closing {
                    ui.strong("Discard unsaved component edits?");
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Keep editing").clicked()
                            || ui.input(|i| i.key_pressed(Key::Escape))
                        {
                            d.closing = false;
                        }
                        discard = ui.button("Discard").clicked();
                    });
                } else if d.review.is_some() {
                    saved = d.confirmation(ui);
                } else {
                    d.body(ui);
                }
            });
        if let Some(count) = saved {
            self.library_status = match self.refresh() {
                Ok(()) => {
                    format!("Saved {count} revisions · Tools -> Item Manager to review consumers")
                }
                Err(e) => format!("Saved {count} revisions · refresh failed · {e}"),
            };
            return;
        }
        if !open {
            d.closing = true;
        }
        if d.closing && d.rows == d.originals && d.editing.is_none() {
            discard = true;
        }
        if !discard {
            self.batch = Some(d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filter_sort_fill_and_publish_selected_cells() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let s = eda_engine::fixture::empty_project("drafts");
        let mut files = vec![];
        for (i, (value, package, power)) in [
            ("20k", "0805", 250),
            ("10k", "0603", 125),
            ("22k", "0603", 100),
            ("47k", "0603", 100),
            ("Red", "0603", 0),
        ]
        .into_iter()
        .enumerate()
        {
            let mut spec = generic::family(if power == 0 { "led" } else { "r" })
                .unwrap()
                .draft();
            spec.value = value.into();
            spec.package = package.into();
            spec.ratings.power_mw = power;
            let path = tmp.path().join(format!(
                "{}.cfrev",
                ["A-Source", "B-Edit1", "C-Edit2", "D-Leave", "E-Diode"][i]
            ));
            let e = eda_engine::component_library::capture(&s, spec, None, None)?;
            write_entry(&path, &e)?;
            files.push((path, e));
        }
        if let Some(dir) = std::env::var_os("COPPERFOLD_BATCH_TEST_INPUTS") {
            for (path, e) in &mut files {
                let original = PathBuf::from(&dir).join(path.file_name().unwrap());
                std::fs::copy(original, &*path)?;
                *e = read_entry(path)?;
            }
        }
        let mut d = Editor::new(files)?;
        let ids = d.rows.iter().map(Row::id).collect::<Vec<_>>();
        let ctx = egui::Context::default();
        d.select((ids[0], VALUE), egui::Modifiers::NONE);
        d.action(&ctx, Action::Edit)?;
        d.editing.as_mut().unwrap().text = "21k\t17".into();
        assert!(d.finish().is_err());
        assert!(d.rows == d.originals && d.undo.is_empty());
        d.paste("21k\n", true)?;
        assert_eq!(d.rows[0].cells[VALUE], "21k");
        assert_eq!(d.rows[1].cells[VALUE], "10k");
        d.action(&ctx, Action::Undo)?;
        d.select((ids[0], VALUE), egui::Modifiers::NONE);
        d.paste("15k\t220\r\n3k\t190\r\n", true)?;
        assert_eq!(d.rows[0].cells[VALUE..=3], ["15k", "220"]);
        assert_eq!(d.rows[1].cells[VALUE..=3], ["3k", "190"]);
        d.action(&ctx, Action::Undo)?;
        for (first, second) in [("film", ""), ("", ""), ("", "film"), ("film", "ceramic")] {
            d.visible[LAST] = true;
            for (i, value) in [(0, first), (1, second), (2, "thick"), (3, "thin")] {
                d.select((ids[i], LAST), egui::Modifiers::NONE);
                d.paste(value, true)?;
            }
            d.select((ids[0], LAST), egui::Modifiers::NONE);
            d.select((ids[1], LAST), egui::Modifiers::SHIFT);
            let mut frame = ctx.run_ui(Default::default(), |ui| {
                d.action(ui.ctx(), Action::Copy).unwrap()
            });
            frame.textures_delta.clear();
            let text = frame
                .platform_output
                .commands
                .into_iter()
                .find_map(|cmd| match cmd {
                    egui::OutputCommand::CopyText(text) => Some(text),
                    _ => None,
                })
                .unwrap();
            assert_eq!(text, format!("{first}\n{second}\n"));
            d.select((ids[2], LAST), egui::Modifiers::NONE);
            d.select((ids[3], LAST), egui::Modifiers::SHIFT);
            d.paste(&text, true)?;
            assert_eq!(d.rows[2].cells[LAST], first);
            assert_eq!(d.rows[3].cells[LAST], second);
            d.action(&ctx, Action::Undo)?;
            assert_eq!(d.rows[2].cells[LAST], "thick");
            assert_eq!(d.rows[3].cells[LAST], "thin");
            while !d.undo.is_empty() {
                d.action(&ctx, Action::Undo)?;
            }
        }
        d.visible[LAST] = false;
        let link = format!("{LINK}{}", d.lib.sources()[0].1.identity.digest);
        d.filter = "edit".into();
        assert_eq!(d.order(), vec![1, 2]);
        d.select((ids[1], 3), egui::Modifiers::NONE);
        d.select((ids[2], 3), egui::Modifiers::SHIFT);
        d.paste("250", true)?;
        d.sort = Some((2, true));
        assert_eq!(d.order(), vec![2, 1]);
        d.action(&ctx, Action::Undo)?;
        assert_eq!(d.rows[1].cells[3], "125");
        assert_eq!(d.rows[2].cells[3], "100");
        d.action(&ctx, Action::Redo)?;
        d.select((ids[1], MODEL), egui::Modifiers::NONE);
        d.select((ids[2], MODEL), egui::Modifiers::COMMAND);
        d.paste(&link, true)?;
        d.filter.clear();
        d.select((ids[4], MODEL), egui::Modifiers::COMMAND);
        let saved = d.rows.clone();
        assert!(d.assign(Some(1)).is_err());
        assert!(d.rows == saved);
        d.sort = None;
        d.select((ids[1], VALUE), egui::Modifiers::NONE);
        for invalid in ["15k\t220\n3k\tbad", "15k\t220\n3k", "2k\n3k\n4k\n5k\n6k"] {
            assert!(d.paste(invalid, true).is_err());
            assert!(d.rows == saved);
        }
        d.paste("15k\t220\n3k\t190", true)?;
        assert_eq!(d.rows[2].cells[3], "190");
        d.action(&ctx, Action::Undo)?;
        assert!(d.rows == saved);
        d.select((ids[1], 3), egui::Modifiers::NONE);
        d.action(&ctx, Action::Cut)?;
        assert!(d.drafts().is_err());
        d.paste("250", true)?;
        d.action(&ctx, Action::CopyRows)?;
        d.action(&ctx, Action::PasteRows)?;
        assert_eq!(d.rows.len(), 6);
        assert_ne!(d.rows[5].id(), ids[1]);
        d.action(&ctx, Action::Undo)?;
        d.filter = "leave".into();
        d.action(&ctx, Action::Save)?;
        let outputs = d.review.unwrap();
        assert_eq!(outputs.len(), 2);
        let rows = d
            .rows
            .iter()
            .map(|r| r.parse(&d.lib).unwrap())
            .collect::<Vec<_>>();
        d.lib.publish(&rows, &outputs)?;
        let fresh = tempfile::tempdir()?;
        for (i, out) in outputs.iter().enumerate() {
            let entry = read_entry(&out.path)?;
            assert_eq!(entry.models, d.lib.sources()[0].1.models);
            assert_eq!(entry.spec.ratings.power_mw, 250);
            assert_eq!(entry.spec.value, ["10k", "22k"][i]);
            let copy = fresh.path().join(out.path.file_name().unwrap());
            std::fs::copy(&out.path, &copy)?;
            read_entry(&copy)?.compare(&eda_engine::fixture::empty_project("other"), None)?;
        }
        for (path, e) in d.lib.sources() {
            assert_eq!(&read_entry(path)?, e);
        }
        Ok(())
    }
}
