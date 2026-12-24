//! Physical drawing sheet and document-level page options.
use super::*;
use eda_model::{
    Sheet,
    schematic::{PageStyle, STANDARD_PAPER, ZoneOrigin},
};
use serde::{Deserialize, Serialize};

fn native(mm: f64) -> i64 {
    (mm * 50_000_000. / 127.).round() as i64
}
fn mm(value: i64) -> f64 {
    value as f64 * 127. / 50_000_000.
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct PageFormat {
    pub width: i64,
    pub height: i64,
    pub style: PageStyle,
}
impl Default for PageFormat {
    fn default() -> Self {
        let (_, width, height) = eda_model::schematic::A4_PAPER;
        Self {
            width,
            height,
            style: PageStyle::default(),
        }
    }
}
impl From<&Sheet> for PageFormat {
    fn from(sheet: &Sheet) -> Self {
        Self {
            width: sheet.width,
            height: sheet.height,
            style: sheet.page.clone(),
        }
    }
}
impl PageFormat {
    pub(super) fn template(&self) -> Self {
        let mut t = self.clone();
        for field in [
            &mut t.style.title,
            &mut t.style.document_number,
            &mut t.style.revision,
        ] {
            if !field.starts_with('=') {
                field.clear();
            }
        }
        t
    }
    pub(super) fn decode(bytes: &[u8]) -> anyhow::Result<Self> {
        let page: Self = serde_json::from_slice(bytes)?;
        anyhow::ensure!(
            page.defaults().valid()
                && serde_json::to_value(&page)?
                    == serde_json::from_slice::<serde_json::Value>(bytes)?,
            "Incomplete or unsupported page template"
        );
        Ok(page)
    }
    pub(super) fn defaults(&self) -> eda_model::schematic::SheetDefaults {
        eda_model::schematic::SheetDefaults {
            width: self.width,
            height: self.height,
            style: self.style.clone(),
            notes: vec![],
            graphics: vec![],
        }
    }
    fn apply_template(&mut self, mut style: Self) {
        style.style.title.clone_from(&self.style.title);
        style
            .style
            .document_number
            .clone_from(&self.style.document_number);
        style.style.revision.clone_from(&self.style.revision);
        style.style.drawn_by.clone_from(&self.style.drawn_by);
        *self = style;
    }
    pub fn valid(&self) -> bool {
        self.defaults().valid()
    }
    fn paper(&self) -> &'static str {
        STANDARD_PAPER
            .iter()
            .find(|(_, w, h)| {
                *w == self.width.max(self.height) && *h == self.height.min(self.width)
            })
            .map_or("Custom", |s| s.0)
    }
    pub fn controls(&mut self, ui: &mut egui::Ui) {
        self.format(ui, None);
    }
    fn parameters(&mut self, ui: &mut egui::Ui) {
        for (label, value) in [
            ("Title", &mut self.style.title),
            ("Document number", &mut self.style.document_number),
            ("Revision", &mut self.style.revision),
            ("Drawn by", &mut self.style.drawn_by),
        ] {
            ui.label(label);
            ui.add(egui::TextEdit::singleline(value).desired_width(ui.available_width()));
        }
    }
    fn format(&mut self, ui: &mut egui::Ui, document: Option<(&mut FormatMode, TemplateControls)>) {
        let defaults = document.is_none();
        let mut mode = FormatMode::Standard;
        ui.strong("Formatting and Size");
        if let Some((selected, controls)) = document {
            ui.columns(3, |cols| {
                for (col, (option, label)) in cols.iter_mut().zip([
                    (FormatMode::Template, "Template"),
                    (FormatMode::Standard, "Standard"),
                    (FormatMode::Custom, "Custom"),
                ]) {
                    if col
                        .add_sized(
                            [col.available_width(), 21.],
                            egui::Button::selectable(*selected == option, label),
                        )
                        .clicked()
                    {
                        if option == FormatMode::Standard && self.paper() == "Custom" {
                            let (_, w, h) = eda_model::schematic::A4_PAPER;
                            (self.width, self.height) = if self.height > self.width {
                                (h, w)
                            } else {
                                (w, h)
                            };
                        }
                        *selected = option;
                    }
                }
            });
            mode = *selected;
            if mode == FormatMode::Template {
                ui.horizontal_wrapped(|ui| {
                    ui.menu_button("Local", |ui| {
                        choices(ui, controls.settings, controls.action)
                    });
                    if ui
                        .add_enabled(self.valid(), egui::Button::new("Save Template…"))
                        .clicked()
                    {
                        *controls.action = Some(TemplateAction::Save);
                    }
                });
            }
        }
        let portrait = self.height > self.width;
        let name = self.paper();
        if mode == FormatMode::Standard {
            ui.horizontal_wrapped(|ui| {
                ui.label("Sheet size");
                egui::ComboBox::from_id_salt("paper")
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        for &(label, w, h) in STANDARD_PAPER {
                            if ui.selectable_label(name == label, label).clicked() {
                                (self.width, self.height) = if portrait { (h, w) } else { (w, h) };
                            }
                        }
                    });
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Orientation");
            for (label, vertical) in [("Landscape", false), ("Portrait", true)] {
                if ui.selectable_label(portrait == vertical, label).clicked()
                    && portrait != vertical
                {
                    std::mem::swap(&mut self.width, &mut self.height);
                }
            }
        });
        if defaults || mode == FormatMode::Custom {
            egui::Grid::new("page_dimensions").show(ui, |ui| {
                length(ui, "Width", &mut self.width, 1.);
                length(ui, "Height", &mut self.height, 1.);
            });
        } else {
            ui.label(format!("{:.2} × {:.2} mm", mm(self.width), mm(self.height)));
        }
        egui::ComboBox::from_label("Title block")
            .selected_text(if self.style.title_block {
                "Copperfold"
            } else {
                "None"
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.style.title_block, true, "Copperfold");
                ui.selectable_value(&mut self.style.title_block, false, "None");
            });
        ui.separator();
        ui.collapsing("Border, Colors and Font", |ui| {
            let a = &mut self.style.appearance;
            let mut show = !a.hide_border;
            if ui.checkbox(&mut show, "Show Border").changed() {
                a.hide_border = !show;
            }
            for (title, c, default) in [
                ("Sheet", &mut a.paper, [255; 3]),
                ("Border", &mut a.ink, [55, 74, 89]),
            ] {
                ui.horizontal(|ui| {
                    ui.label(title);
                    let mut value = c.unwrap_or(default);
                    if ui.color_edit_button_srgb(&mut value).changed() {
                        *c = Some(value)
                    }
                    if ui.button("Default").clicked() {
                        *c = None
                    }
                });
            }
            let mut size = a.font_percent.unwrap_or(100);
            if ui
                .add(
                    egui::DragValue::new(&mut size)
                        .range(50..=150)
                        .prefix("Font ")
                        .suffix("%"),
                )
                .changed()
            {
                a.font_percent = (size != 100).then_some(size);
            }
        });
        ui.strong("Margin and Zones");
        ui.checkbox(&mut self.style.show_zones, "Show Zones");
        egui::Grid::new("zones").show(ui, |ui| {
            ui.label("Horizontal");
            ui.add(egui::DragValue::new(&mut self.style.columns).range(1..=99));
            ui.end_row();
            ui.label("Vertical");
            ui.add(egui::DragValue::new(&mut self.style.rows).range(1..=26));
            ui.end_row();
            for (name, m) in ["Left", "Top", "Right", "Bottom"]
                .into_iter()
                .zip(&mut self.style.margins)
            {
                length(ui, name, m, 0.);
            }
        });
        let origins = [
            (ZoneOrigin::TopLeft, "Top left"),
            (ZoneOrigin::TopRight, "Top right"),
            (ZoneOrigin::BottomLeft, "Bottom left"),
            (ZoneOrigin::BottomRight, "Bottom right"),
        ];
        egui::ComboBox::from_label("Origin")
            .selected_text(
                origins
                    .iter()
                    .find(|(o, _)| *o == self.style.origin)
                    .unwrap()
                    .1,
            )
            .show_ui(ui, |ui| {
                for (o, name) in origins {
                    ui.selectable_value(&mut self.style.origin, o, name);
                }
            });
        ui.separator();

        if defaults && self.style.title_block {
            ui.collapsing("Parameters", |ui| self.parameters(ui));
        }
        if !self.valid() {
            ui.colored_label(
                Color32::LIGHT_RED,
                "Margins must leave a drawing area inside the page.",
            );
        }
    }
}
fn length(ui: &mut egui::Ui, label: &str, value: &mut i64, min: f64) {
    ui.label(label);
    let mut v = mm(*value);
    if ui
        .add(
            egui::DragValue::new(&mut v)
                .speed(0.5)
                .range(min..=5000.)
                .max_decimals(3)
                .suffix(" mm"),
        )
        .changed()
    {
        *value = native(v);
    }
    ui.end_row();
}

#[derive(Clone, Copy, PartialEq)]
enum FormatMode {
    Standard,
    Custom,
    Template,
}

#[derive(Clone, Default)]
struct OptionsView {
    query: String,
    parameters: bool,
}

impl OptionsView {
    fn matches(&self, keywords: &str, parameters: bool) -> bool {
        if self.query.trim().is_empty() {
            self.parameters == parameters
        } else {
            self.query
                .to_lowercase()
                .split_whitespace()
                .all(|q| keywords.contains(q))
        }
    }
    fn group(
        &self,
        ui: &mut egui::Ui,
        title: &str,
        expanded: bool,
        controls: impl FnOnce(&mut egui::Ui),
    ) {
        egui::CollapsingHeader::new(egui::RichText::new(title).strong())
            .default_open(expanded)
            .open((!self.query.trim().is_empty()).then_some(true))
            .id_salt((title, !self.query.trim().is_empty()))
            .show_unindented(ui, controls);
    }
}
pub(super) struct PageDraft {
    mode: FormatMode,
    target: drawing::Target,
    review: Option<Review>,
    original: PageFormat,
    edited: PageFormat,
}
impl PageDraft {
    pub(super) fn dirty(&self) -> bool {
        self.review.is_some() || self.original != self.edited
    }
}
impl DesktopApp {
    pub(super) fn document_options(&mut self, ui: &mut egui::Ui, sheet: &Sheet) {
        ui.strong("Document Options");
        let id = ui.scope_id().with(("sheet options", sheet.id));
        let mut view = ui
            .data(|d| d.get_temp::<OptionsView>(id))
            .unwrap_or_default();
        panel_tools::search(ui, &mut view.query);
        ui.horizontal(|ui| {
            if ui
                .selectable_value(&mut view.parameters, false, "General")
                .clicked()
                || ui
                    .selectable_value(&mut view.parameters, true, "Parameters")
                    .clicked()
            {
                view.query.clear();
            }
        });
        ui.separator();
        let filter = view.matches(
            "selection filter components wires junctions net labels captions ports sheet symbols texts drawing objects",
            false,
        );
        let general = view.matches("general snap grid visible text drawings", false);
        let page=view.matches("page options formatting and size template custom standard orientation landscape portrait width height dimensions paper sheet size title block border colors font margin and zones origin vertical horizontal",false);
        let parameters = view.matches("parameters title document number revision drawn by", true);
        if filter {
            view.group(ui, "Selection Filter", false, |ui| self.type_controls(ui));
        }
        if general {
            view.group(ui, "General", false, |ui| {
                self.schematic_grid_controls(ui);
                self.drawing_controls(ui, sheet);
            });
        }
        if !filter && !general && !page && !parameters {
            ui.label("No matches");
        }
        let Some(target) = self.drawing_target() else {
            return;
        };
        let current = PageFormat::from(sheet);
        let d = self
            .page_draft
            .get_or_insert_with(|| PageDraft::new(target, current.clone()));
        if d.target != target || d.original != current {
            if d.dirty() && d.original != d.edited && d.edited != current {
                ui.colored_label(Color32::YELLOW, "Page draft is outdated · document changed");
                if !ui.button("Reload Page Options").clicked() {
                    return;
                }
            }
            *d = PageDraft::new(target, current);
        }
        let mut action = None;
        if page {
            view.group(ui, "Page Options", true, |ui| {
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .inner_margin(5)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        d.edited.format(
                            ui,
                            Some((
                                &mut d.mode,
                                TemplateControls {
                                    settings: &self.preferences.templates,
                                    action: &mut action,
                                },
                            )),
                        );
                    });
            });
        }
        if parameters {
            ui.strong("Parameters");
            d.edited.parameters(ui);
        }
        if !d.edited.valid() && !page {
            ui.colored_label(Color32::LIGHT_RED, "Check Page Options margins and size.");
        }
        ui.data_mut(|data| data.insert_temp(id, view));
        if let Some(a) = action {
            self.page_action(ui.ctx(), a);
            return;
        }

        if ui
            .add_enabled(
                d.edited != d.original && d.edited.valid(),
                egui::Button::new("Apply Page Options"),
            )
            .clicked()
        {
            let resized =
                (d.original.width, d.original.height) != (d.edited.width, d.edited.height);
            let cmd = Command::SetSchematicPage {
                sheet_id: sheet.id,
                width_native: d.edited.width,
                height_native: d.edited.height,
                page: d.edited.style.clone(),
            };
            if self.execute_result(cmd) {
                self.page_draft = None;
                if resized {
                    self.fit_view = Some(FitTarget::Document);
                }
            }
        }
    }
}

struct Review {
    name: std::path::PathBuf,
    format: PageFormat,
}
struct TemplateControls<'a> {
    settings: &'a templates::Settings,
    action: &'a mut Option<TemplateAction>,
}
enum TemplateAction {
    Load(std::path::PathBuf),
    Save,
}
fn recent() -> egui::Id {
    egui::Id::unique("saved page templates")
}
fn choices(ui: &mut egui::Ui, settings: &templates::Settings, action: &mut Option<TemplateAction>) {
    let mut paths = settings.local_pages(ui);
    if let Some(saved) = ui.data(|d| d.get_temp::<Vec<std::path::PathBuf>>(recent())) {
        paths.extend(saved);
    }
    paths.sort();
    paths.dedup();
    for path in paths {
        if ui
            .button((
                surface::gutter("Schematic"),
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
            ))
            .on_hover_text(path.display().to_string())
            .clicked()
        {
            *action = Some(TemplateAction::Load(path));
            ui.close();
        }
    }
    ui.separator();
    if ui.button("Load From File…").clicked() {
        ui.close();
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Copperfold page template",
                &eda_format::native::PAGE_TEMPLATE.0,
            )
            .pick_file()
        {
            *action = Some(TemplateAction::Load(path));
        }
    }
}
fn save_page(path: &std::path::Path, page: &PageFormat) -> anyhow::Result<()> {
    use std::io::Write;
    anyhow::ensure!(page.valid(), "Check page dimensions and parameters");
    anyhow::ensure!(
        path.extension()
            .is_some_and(|e| eda_format::native::PAGE_TEMPLATE.matches(e)),
        "Choose a .cftemplate file"
    );
    let mut format = page.clone();
    // Page Options copies formatting only, including when an identity
    // field starts with '='. Defaults keep their separate expression rules.
    format.style.title.clear();
    format.style.document_number.clear();
    format.style.drawn_by.clear();
    format.style.revision.clear();
    let bytes = serde_json::to_vec_pretty(&format)?;
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().unwrap_or(std::path::Path::new(".")))?;
    file.write_all(&bytes)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path)
        .map_err(|err| anyhow::anyhow!("Choose a new template name · {}", err.error))?;
    Ok(())
}
fn load_page(path: &std::path::Path) -> anyhow::Result<PageFormat> {
    anyhow::ensure!(
        path.extension()
            .is_some_and(|e| eda_format::native::PAGE_TEMPLATE.matches(e)),
        "Choose a .cftemplate file"
    );
    let data = templates::storage::Snapshot::read(path, &mut (8 * 1024 * 1024))?;
    PageFormat::decode(&data.bytes)
}
impl PageDraft {
    fn new(target: drawing::Target, current: PageFormat) -> Self {
        Self {
            target,
            review: None,
            mode: if current.paper() == "Custom" {
                FormatMode::Custom
            } else {
                FormatMode::Standard
            },
            original: current.clone(),
            edited: current,
        }
    }
}
impl DesktopApp {
    pub(super) fn template_menu(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        ui.menu_button("Sheet Templates", |ui| {
            ui.menu_button("Local", |ui| {
                choices(ui, &self.preferences.templates, &mut action)
            });
        });
        if let Some(a) = action {
            self.page_action(ui.ctx(), a);
        }
    }
    fn page_action(&mut self, ctx: &egui::Context, action: TemplateAction) {
        let Some(target) = self.drawing_target() else {
            return;
        };
        let current = PageFormat::from(&self.state.as_ref().unwrap().schematic.sheets[0]);
        let draft = self
            .page_draft
            .get_or_insert_with(|| PageDraft::new(target, current.clone()));
        if !draft.dirty() && (draft.target != target || draft.original != current) {
            *draft = PageDraft::new(target, current.clone());
        }
        if draft.target != target || draft.original != current || !draft.edited.valid() {
            self.status = "Page draft invalid or outdated · reload Page Options".into();
            return;
        }
        match action {
            TemplateAction::Load(name) => match load_page(&name) {
                Ok(format) => {
                    let mut page = draft.original.clone();
                    page.apply_template(format);
                    draft.review = Some(Review { name, format: page });
                }
                Err(err) => self.status = format!("Cannot load template · {err}"),
            },
            TemplateAction::Save => {
                let page = draft.edited.clone();
                if let Some(mut path) = rfd::FileDialog::new()
                    .set_file_name("Sheet.cftemplate")
                    .add_filter(
                        "Copperfold page template",
                        &eda_format::native::PAGE_TEMPLATE.0,
                    )
                    .save_file()
                {
                    if path.extension().is_none() {
                        path.set_extension(eda_format::native::PAGE_TEMPLATE.primary());
                    }
                    if self.document_status() != self.revision {
                        self.status = "Page changed · template save canceled".into();
                        return;
                    }
                    self.status = match save_page(&path, &page) {
                        Ok(()) => {
                            ctx.data_mut(|data| {
                                data.get_temp_mut_or_default::<Vec<std::path::PathBuf>>(recent())
                                    .push(path.clone())
                            });
                            format!("Saved independent template · {}", path.display())
                        }
                        Err(err) => format!("Cannot save template · {err}"),
                    };
                }
            }
        }
    }
    pub(super) fn template_review(&mut self, ctx: &egui::Context) {
        let target = self.drawing_target();
        let Some(d) = self.page_draft.as_mut() else {
            return;
        };
        let Some(review) = d.review.as_ref() else {
            return;
        };
        if Some(d.target) != target {
            d.review = None;
            self.status = "Template canceled · sheet or revision changed".into();
            return;
        }
        let f = &review.format;
        let a = &f.style;
        let mut apply = false;
        let dialog = surface::dialog(ctx, "page template").show(ctx, |ui| {
            surface::title(ui, "Update Template", surface::Size::Form);
            ui.strong(
                review
                    .name
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy(),
            );
            ui.small(review.name.display().to_string());
            ui.separator();
            ui.label("This document only · independent page settings");
            ui.label("Keep document parameters, text and drawings");
            if d.edited!=d.original{
                ui.colored_label(Color32::YELLOW,"Replace draft formatting. Pending parameter edits will remain unapplied in Page Options.");
            }
            ui.separator();
            ui.label(format!(
                "{} · {} · {:.2} × {:.2} mm",
                f.paper(),
                if f.width >= f.height {
                    "Landscape"
                } else {
                    "Portrait"
                },
                mm(f.width),
                mm(f.height)
            ));
            ui.label(format!(
                "Margins L / T / R / B · {} mm",
                a.margins.map(|v| format!("{:.3}", mm(v))).join(" / ")
            ));
            ui.label(format!(
                "Zones {} × {} · {:?} · {}",
                a.columns,
                a.rows,
                a.origin,
                if a.show_zones { "Visible" } else { "Hidden" }
            ));
            let show = |b| if b { "Shown" } else { "Hidden" };
            ui.label(format!(
                "Border {} · Title block {} · Font {}%",
                show(!a.appearance.hide_border),
                show(a.title_block),
                a.appearance.font_percent.unwrap_or(100)
            ));
            ui.label(format!(
                "Sheet {:?} · Ink {:?}",
                a.appearance.paper.unwrap_or([255; 3]),
                a.appearance.ink.unwrap_or([55, 74, 89])
            ));
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() {
                    apply = true;
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if apply {
            let cmd = Command::SetSchematicPage {
                sheet_id: d.target.sheet,
                width_native: f.width,
                height_native: f.height,
                page: a.clone(),
            };
            let mut pending = d.edited.clone();
            pending.apply_template(f.clone());
            let applied = f.clone();
            d.review = None;
            if self.execute_result(cmd) {
                self.page_draft = None;
                if pending != applied
                    && let Some(t) = self.drawing_target()
                    && Some(t) == target.map(drawing::Target::next)
                {
                    let mut draft = PageDraft::new(t, applied);
                    draft.edited = pending;
                    self.page_draft = Some(draft);
                }
                self.fit_view = Some(FitTarget::Document);
                self.status = "Applied page settings to this sheet · independent copy".into();
            }
        } else if dialog.should_close() {
            d.review = None;
            self.status = "Template canceled · prior page draft retained".into();
        }
    }
}

fn page_rects(view: &View, sheet: &Sheet) -> (Rect, Rect) {
    let page = Rect::from_two_pos(
        view.screen(Point::default()),
        view.screen(Point::new(sheet.width, sheet.height)),
    );
    let [l, t, r, b] = sheet.page.margins;
    let frame = Rect::from_min_max(
        view.screen(Point::new(l, t)),
        view.screen(Point::new(
            sheet.width.saturating_sub(r),
            sheet.height.saturating_sub(b),
        )),
    );
    (page, frame)
}
pub(super) fn on_border(view: &View, sheet: &Sheet, pos: Pos2) -> bool {
    let (page, frame) = page_rects(view, sheet);
    page.expand(3.).contains(pos) && !frame.shrink(3.).contains(pos)
}
// Thin by powers of two so zooming out retains a subset of the same lattice.
fn displayed_step(wiring: &wire_settings::Settings, snap: i64, scale: f32) -> i64 {
    let mut step = if wiring.visible_um == 0 {
        snap.max(1)
    } else {
        native(f64::from(wiring.visible_um) / 1000.)
    };
    while step as f32 * scale / NATIVE_PER_MM < 8. && step <= i64::MAX / 2 {
        step *= 2;
    }
    step
}

fn grid_axis(
    min: f32,
    max: f32,
    origin: f32,
    pitch: f32,
) -> impl Iterator<Item = (f32, bool)> + Clone {
    let first = ((min - origin) / pitch).ceil() as i64;
    let last = ((max - origin) / pitch).floor() as i64;
    (first..=last).map(move |i| (origin + i as f32 * pitch, i % 5 == 0))
}

fn graph_paper(
    p: &egui::Painter,
    view: &View,
    paper: Color32,
    wiring: &wire_settings::Settings,
    snap: i64,
) {
    let clip = p.clip_rect().intersect(view.rect);
    if !clip.is_positive() {
        return;
    }
    let origin = view.screen(Point::default());
    let pitch =
        displayed_step(wiring, snap, view.camera.scale) as f32 / NATIVE_PER_MM * view.camera.scale;
    let xs = grid_axis(clip.left(), clip.right(), origin.x, pitch);
    let ys = grid_axis(clip.top(), clip.bottom(), origin.y, pitch);
    let shade = if paper.intensity() > 0.5 {
        Color32::from_black_alpha
    } else {
        Color32::from_white_alpha
    };
    match wiring.grid_style {
        wire_settings::GridStyle::Lines => {
            let stroke = |major| Stroke::new(1., shade(if major { 28 } else { 15 }));
            for (x, major) in xs {
                p.vline(x, clip.y_range(), stroke(major));
            }
            for (y, major) in ys {
                p.hline(clip.x_range(), y, stroke(major));
            }
        }
        wire_settings::GridStyle::Dots => {
            let radius = (0.75 + (pitch - 16.) / 80.).clamp(0.75, 1.35);
            for (x, major_x) in xs {
                for (y, major_y) in ys.clone() {
                    let major = major_x && major_y;
                    p.circle_filled(
                        Pos2::new(x, y),
                        if major { radius + 0.35 } else { radius },
                        shade(if major { 76 } else { 50 }),
                    );
                }
            }
        }
    }
}

#[test]
fn graph_paper_tracks_snap_or_explicit_pitch_and_preserves_phase() {
    let mut w = wire_settings::Settings::default();
    let snap = native(2.54);
    assert_eq!(displayed_step(&w, snap, 10.), snap);
    w.visible_um = 1000;
    for step in [snap, native(1.27), native(0.25)] {
        assert_eq!(displayed_step(&w, step, 10.), native(1.));
        assert_eq!(displayed_step(&w, step, 0.6), native(1.) * 16);
    }
    assert_eq!(
        grid_axis(4., 26., -32., 10.).collect::<Vec<_>>(),
        [(8., false), (18., true)]
    );
    assert_eq!(
        grid_axis(4., 26., -35., 10.).collect::<Vec<_>>(),
        [(5., false), (15., true), (25., false)]
    );
}

pub(super) fn draw(
    manifest: &eda_model::Manifest,
    p: &egui::Painter,
    view: &View,
    sheet: &Sheet,
    file: &str,
    pagination: (usize, usize),
    wiring: &wire_settings::Settings,
) {
    let (paper, frame) = page_rects(view, sheet);
    if !paper.intersects(p.clip_rect()) {
        return;
    }
    let p = p.with_clip_rect(paper.intersect(p.clip_rect()));
    let background = rgb(sheet
        .page
        .appearance
        .paper
        .unwrap_or(Palette::get(&p).paper));
    p.rect_filled(paper, 0., background);
    if sheet.visible_grid {
        graph_paper(&p, view, background, wiring, sheet.snap_grid_native);
    }
    let ink = rgb(sheet.page.appearance.ink.unwrap_or([55, 74, 89]));
    let font = f32::from(sheet.page.appearance.font_percent.unwrap_or(100)) / 100.;
    let stroke = Stroke::new(1., ink);
    p.rect_stroke(paper, 0., stroke, egui::StrokeKind::Inside);
    if !frame.is_positive() {
        return;
    }
    if !sheet.page.appearance.hide_border {
        p.rect_stroke(frame, 0., stroke, egui::StrokeKind::Inside);
    }
    let scale = view.camera.scale;
    if sheet.page.show_zones {
        let right = matches!(
            sheet.page.origin,
            ZoneOrigin::TopRight | ZoneOrigin::BottomRight
        );
        let bottom = matches!(
            sheet.page.origin,
            ZoneOrigin::BottomLeft | ZoneOrigin::BottomRight
        );
        let label = |cell: Rect, text: String| {
            let size = (2.5 * scale * font)
                .min(cell.height() * 0.8)
                .min(cell.width() * 0.8)
                .min(60.);
            if size >= 4. && cell.intersects(p.clip_rect()) {
                p.text(
                    cell.center(),
                    egui::Align2::CENTER_CENTER,
                    text,
                    egui::FontId::proportional(size),
                    ink,
                );
            }
        };
        for i in 0..sheet.page.columns {
            let w = frame.width() / f32::from(sheet.page.columns);
            let x = frame.left() + f32::from(i) * w;
            let n = if right { sheet.page.columns - i } else { i + 1 };
            for (y0, y1) in [(paper.top(), frame.top()), (frame.bottom(), paper.bottom())] {
                if i > 0 {
                    p.line_segment([Pos2::new(x, y0), Pos2::new(x, y1)], stroke);
                }
                label(
                    Rect::from_min_max(Pos2::new(x, y0), Pos2::new(x + w, y1)),
                    n.to_string(),
                );
            }
        }
        for i in 0..sheet.page.rows {
            let h = frame.height() / f32::from(sheet.page.rows);
            let y = frame.top() + f32::from(i) * h;
            let letter = char::from(
                b'A' + if bottom {
                    (sheet.page.rows - i - 1) as u8
                } else {
                    i as u8
                },
            );
            for (x0, x1) in [(paper.left(), frame.left()), (frame.right(), paper.right())] {
                if i > 0 {
                    p.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], stroke);
                }
                label(
                    Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + h)),
                    letter.to_string(),
                );
            }
        }
    }
    if sheet.page.title_block {
        let page = manifest.sheet_title_block(sheet, file);
        let size = Vec2::new(
            (77. * scale).min(frame.width()),
            (14. * scale).min(frame.height()),
        );
        let block = Rect::from_min_max(frame.max - size, frame.max);
        let row = block.top() + size.y * 0.5;
        let cell = |x0: f32, x1: f32, y0: f32, y1: f32, caption: &str, value: &str| {
            let rect = Rect::from_min_max(
                Pos2::new(block.left() + size.x * x0, y0),
                Pos2::new(block.left() + size.x * x1, y1),
            );
            p.rect_filled(rect, 0., Color32::from_rgb(248, 249, 247));
            p.rect_stroke(rect, 0., stroke, egui::StrokeKind::Inside);
            let cp = p.with_clip_rect(p.clip_rect().intersect(rect.shrink(1.)));
            let x = rect.left() + scale * 0.9;
            cp.text(
                Pos2::new(x, y0 + scale * 0.25),
                egui::Align2::LEFT_TOP,
                caption,
                egui::FontId::proportional((scale * 1.8 * font).clamp(1., 60.)),
                ink,
            );
            // Shape at a legible font size, then scale the mesh. This also
            // fits values that would require a sub-pixel font at sheet zoom.
            let (lines, _) = eda_engine::publishing::title_lines(
                value,
                f64::from((x1 - x0) * 77. - 2.),
                4.,
                3.1,
            );
            let galley = cp.layout_no_wrap(lines.join("\n"), egui::FontId::proportional(32.), ink);
            let y = y0 + rect.height() * 0.35;
            let fit = ((rect.right() - x - scale * 0.9) / galley.size().x)
                .min((rect.bottom() - y - scale * 0.2) / galley.size().y)
                .min(scale * 3.1 * font / 32.);
            if fit > 0. && !value.is_empty() {
                let mut shape = egui::epaint::TextShape::new(Pos2::ZERO, galley, ink);
                shape.transform(egui::emath::TSTransform::new(Vec2::new(x, y), fit));
                cp.add(shape);
            }
        };
        cell(0., 0.76, block.top(), row, "TITLE", &page.title);
        cell(0.76, 1., block.top(), row, "REVISION", &page.revision);
        let number = &page.document_number;
        cell(
            0.,
            0.47,
            row,
            block.bottom(),
            if sheet.page.document_number.is_empty() {
                "DOCUMENT"
            } else {
                "NUMBER"
            },
            number,
        );
        cell(0.47, 0.76, row, block.bottom(), "DRAWN BY", &page.drawn_by);
        cell(
            0.76,
            1.,
            row,
            block.bottom(),
            "SHEET",
            &format!("{} / {}", pagination.0, pagination.1),
        );
    }
}

#[test]
fn template_keeps_destination_title_number_and_revision() {
    let mut src = PageFormat::default();
    src.style.title = "Source".into();
    std::mem::swap(&mut src.width, &mut src.height);
    let data = serde_json::to_string(&src.template()).unwrap();
    assert!(!data.contains("Source"));
    let mut dst = PageFormat::default();
    dst.style.title = "Target".into();
    dst.style.revision = "B".into();
    dst.style.document_number = "11".into();
    dst.apply_template(serde_json::from_str(&data).unwrap());
    assert!(dst.valid());
    assert_eq!(dst.width, src.width);
    assert_eq!(dst.style.title, "Target");
    assert_eq!(dst.style.revision, "B");
    assert_eq!(dst.style.document_number, "11");
}

#[test]
fn independent_page_copy_preserves_identity_and_rejects_invalid_writes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("format.edatemplate");
    let mut src = PageFormat::default();
    src.style.title = "=Title".into();
    src.style.drawn_by = "=Author".into();
    src.style.origin = ZoneOrigin::BottomRight;
    src.style.columns = 10;
    src.style.margins = [5, 6, 7, 8];
    src.style.appearance.hide_border = true;
    save_page(&path, &src).unwrap();
    let data = std::fs::read(&path).unwrap();
    let f = load_page(&path).unwrap();
    assert!(f.style.title.is_empty() && f.style.drawn_by.is_empty());
    assert_eq!(src.template().style.title, "=Title");
    let mut dest = PageFormat::default();
    dest.style.drawn_by = "Sam".into();
    dest.style.title = "=Destination".into();
    assert!(save_page(&path, &dest).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), data);
    dest.apply_template(f);
    assert_eq!(dest.style.title, "=Destination");
    assert_eq!(dest.style.drawn_by, "Sam");
    assert_eq!(dest.style.margins, [5, 6, 7, 8]);
    assert!(dest.style.appearance.hide_border);
    let mut unknown = serde_json::to_value(&dest).unwrap();
    unknown["style"]["bad"] = true.into();
    assert!(PageFormat::decode(&serde_json::to_vec(&unknown).unwrap()).is_err());
    dest.style.title.push('\0');
    assert!(save_page(&dir.path().join("bad.edatemplate"), &dest).is_err());
}
