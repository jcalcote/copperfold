use super::*;
use doc::{BoardPage, Book, Color, Print, PrintSettings};
use egui::Ui;

pub(super) struct Draft {
    composite: publishing::Composite,
    revision: ProjectRevision,
    g: G,
    settings: Option<PrintSettings>,
    page: usize,
    alternate: Option<(Print, usize)>,
    worker: Option<(Option<PrintSettings>, publishing::Job<Vec<doc::Page>>)>,
    preview: Option<Result<Vec<doc::Page>, String>>,
    texture: Option<(usize, egui::TextureHandle)>,
}

fn move_item<T>(ui: &mut Ui, items: &mut [T], i: usize) -> usize {
    for (label, target) in [("Up", i.wrapping_sub(1)), ("Down", i + 1)] {
        if ui
            .add_enabled(target < items.len(), egui::Button::new(label).small())
            .clicked()
        {
            items.swap(i, target);
            return target;
        }
    }
    i
}

fn ordered<T: Clone + PartialEq + std::fmt::Display>(
    ui: &mut Ui,
    choices: &[(T, String)],
    items: &mut Vec<T>,
    all: bool,
) {
    if all {
        if ui
            .radio(items.is_empty(), "All (including future sheets)")
            .clicked()
        {
            items.clear()
        }
        if ui
            .radio(!items.is_empty(), "Selected sheets in order")
            .clicked()
            && items.is_empty()
        {
            items.extend(choices.iter().map(|(id, _)| id.clone()));
        }
    }
    let mut remove = None;
    for i in 0..items.len() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                move_item(ui, items, i);
                if ui
                    .add_enabled(!all || items.len() > 1, egui::Button::new("×").small())
                    .on_hover_text("Remove")
                    .clicked()
                {
                    remove = Some(i)
                }
                ui.label(format!(
                    "{}. {}",
                    i + 1,
                    choices.iter().find(|(id, _)| *id == items[i]).map_or_else(
                        || format!("Missing {}", items[i]),
                        |(_, label)| label.clone()
                    )
                ));
            })
        });
    }
    if let Some(i) = remove {
        items.remove(i);
    }
    ui.horizontal_wrapped(|ui| {
        for (id, label) in choices {
            if !items.contains(id) && ui.small_button(format!("+ {label}")).clicked() {
                items.push(id.clone());
            }
        }
    });
}
fn layout(
    ui: &mut Ui,
    paper: &mut Option<[f64; 2]>,
    margin: &mut f64,
    scale: &mut Option<f64>,
    pcb: bool,
) {
    let mut source = paper.is_none();
    if !pcb && ui.checkbox(&mut source, "Use source paper").changed() {
        *paper = (!source).then_some([297., 210.]);
    }
    if pcb {
        paper.get_or_insert([297., 210.]);
    }
    if let Some(size) = paper {
        publishing::paper(ui, size)
    }
    ui.horizontal(|ui| {
        ui.label("Margin");
        ui.add(egui::DragValue::new(margin).range(0.0..=500.).suffix(" mm"));
    });
    publishing::scale(ui, scale);
}
fn setup(ui: &mut Ui, p: &mut Print, pcb: bool) {
    layout(ui, &mut p.paper, &mut p.margin, &mut p.scale, pcb);
    ui.horizontal(|ui| {
        for color in [Color::Color, Color::Gray, Color::Mono] {
            ui.selectable_value(&mut p.color, color, format!("{color:?}"));
        }
    });
}
fn controls(
    ui: &mut Ui,
    s: &ProjectState,
    settings: &mut PrintSettings,
    index: &mut usize,
    composite: &mut publishing::Composite,
    alternate: &mut Option<(Print, usize)>,
) {
    match settings {
        PrintSettings::Schematic(p) => {
            let physical = publishing::source_control(ui, p.physical.is_some());
            if physical != p.physical.is_some() {
                let (mut next, cursor) = alternate.take().unwrap_or_else(|| {
                    (
                        Print {
                            physical: physical.then(doc::Expansions::default),
                            ..Default::default()
                        },
                        0,
                    )
                });
                std::mem::swap(&mut p.physical, &mut next.physical);
                std::mem::swap(&mut p.sheets, &mut next.sheets);
                *alternate = Some((next, *index));
                *index = cursor;
            }
            if let Some(ex) = &mut p.physical {
                publishing::expansions(ui, ex)
            }
            let Ok(choices) = doc::schematic_choices(s, physical) else {
                ui.colored_label(Color32::LIGHT_RED, "Invalid schematic hierarchy");
                return;
            };
            let current = if p.sheets.is_empty() {
                choices.get(*index).map(|r| r.0)
            } else {
                p.sheets.get(*index).copied()
            };
            ordered(ui, &choices, &mut p.sheets, true);
            if let Some(id) = current {
                *index = if p.sheets.is_empty() {
                    choices.iter().position(|r| r.0 == id)
                } else {
                    p.sheets.iter().position(|v| *v == id)
                }
                .unwrap_or_default();
            }
            ui.separator();
            setup(ui, p, false);
        }
        PrintSettings::Drawing {
            document,
            sheets,
            paper,
            margin,
            scale,
        } => {
            let book = match Book::read(s) {
                Ok(b) => b,
                Err(e) => {
                    ui.label(e.to_string());
                    return;
                }
            };
            let old = *document;
            ui.selectable_value(document, None, "All Draftsman Documents");
            for d in &book.documents {
                ui.selectable_value(document, Some(d.id), &d.title);
            }
            if old != *document {
                sheets.clear()
            }
            if let Some(d) = book.documents.iter().find(|d| Some(d.id) == *document) {
                ordered(
                    ui,
                    &d.sheets
                        .iter()
                        .map(|sh| (sh.id, sh.name.clone()))
                        .collect::<Vec<_>>(),
                    sheets,
                    true,
                );
                if !sheets.is_empty() && sheets.len() < d.sheets.len() {
                    ui.strong("Drawing extract");
                }
            }
            layout(ui, paper, margin, scale, false);
        }
        PrintSettings::Board(pages) => {
            ui.horizontal(|ui| {
                if ui.button("Add Page").clicked() {
                    *index = pages.len();
                    pages.push(BoardPage {
                        name: format!("Page {}", *index + 1),
                        setup: Book::default().board,
                    });
                }
                if ui
                    .add_enabled(pages.len() > 1, egui::Button::new("Remove Page"))
                    .clicked()
                {
                    pages.remove(*index);
                    *index = (*index).min(pages.len() - 1);
                }
            });
            for i in 0..pages.len() {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        let j = move_item(ui, pages, i);
                        if i != j {
                            *index = j;
                        }
                        ui.selectable_value(index, i, &pages[i].name);
                    })
                });
            }
            let Some(page) = pages.get_mut(*index) else {
                return;
            };
            ui.text_edit_singleline(&mut page.name);
            let p = &mut page.setup;
            setup(ui, p, true);
            composite.card(ui, s, p, *index + 1);
        }
    }
}
impl DesktopApp {
    pub(super) fn open_print(&mut self, p: &Profile, g: G) {
        let Some(revision) = self.revision else {
            return;
        };
        let settings = if g == G::Bom {
            None
        } else {
            match doc::print_settings(p, g) {
                Ok(v) => Some(v),
                Err(e) => {
                    self.status = e.to_string();
                    return;
                }
            }
        };
        self.output_ui.print = Some(Draft {
            composite: Default::default(),
            revision,
            g,
            settings,
            page: 0,
            alternate: None,
            worker: None,
            preview: None,
            texture: None,
        });
    }
    pub(super) fn print_dialog(&mut self, ui: &mut Ui, s: &ProjectState) {
        let Some(mut d) = self.output_ui.print.take() else {
            return;
        };
        if self.revision != Some(d.revision) {
            self.status = "Project changed. Reopen print settings.".into();
            return;
        }
        let mut done = false;
        let r = surface::dialog(ui.ctx(), "job_print").show(ui.ctx(), |ui| {
            let bounds = surface::title(ui, doc::output_name(d.g), surface::Size::Review);
            let before = d.settings.clone();
            let height = (bounds.y - 115.).max(140.);
            ui.columns(2, |cols| {
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .show(&mut cols[0], |ui| {
                        if let Some(settings) = &mut d.settings {
                            controls(
                                ui,
                                s,
                                settings,
                                &mut d.page,
                                &mut d.composite,
                                &mut d.alternate,
                            )
                        } else {
                            ui.label("Edit columns in Bill of Materials. Long cells wrap.");
                        }
                    });
                show_preview(&mut cols[1], s, before != d.settings, &mut d, height);
            });
            ui.separator();
            ui.horizontal(|ui| {
                if let Some(settings) = &d.settings
                    && ui
                        .add_enabled(d.texture.is_some(), egui::Button::new("Apply"))
                        .clicked()
                {
                    done = self.apply_output(Edit::ConfigurePrint {
                        generator: d.g,
                        settings: serde_json::json!(settings),
                    });
                }
                if ui
                    .button(if d.settings.is_some() {
                        "Cancel"
                    } else {
                        "Close"
                    })
                    .clicked()
                {
                    done = true;
                }
            });
        });
        if !done && !r.should_close() {
            self.output_ui.print = Some(d);
        }
    }
}

fn show_preview(ui: &mut Ui, s: &ProjectState, changed: bool, d: &mut Draft, height: f32) {
    // Modal centering follows content height. Reserve the same preview column
    // during rendering and on every page so the paging buttons stay put.
    ui.set_min_height(height);
    let bottom = ui.cursor().min.y + height;
    if ui.button("Refresh    F5").clicked()
        || changed
        || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F5))
    {
        d.preview = None;
        d.texture = None;
    }
    if let Some((settings, job)) = &d.worker
        && let Some(result) = job.poll(ui.ctx())
    {
        if settings == &d.settings {
            d.preview = Some(result.map_err(|e| e.to_string()));
        }
        d.worker = None;
    }
    let Some(result) = &d.preview else {
        if d.worker.is_none() {
            let (source, g, settings) = (s.clone(), d.g, d.settings.clone());
            d.worker = Some((
                settings.clone(),
                publishing::Job::start(move || match settings {
                    Some(settings) => doc::print_output(&source, g, &settings),
                    None => doc::bom_pages(&source),
                }),
            ));
            ui.ctx().request_repaint();
        }
        ui.spinner();
        ui.label("Rendering output…");
        return;
    };
    match result {
        Err(e) => {
            ui.colored_label(Color32::LIGHT_RED, e.as_str());
        }
        Ok(pages) => {
            d.page = d.page.min(pages.len() - 1);
            ui.horizontal(|ui| {
                if !matches!(d.settings, Some(PrintSettings::Board(_))) {
                    if ui.small_button("Previous").clicked() {
                        d.page = d.page.saturating_sub(1);
                    }
                    if ui.small_button("Next").clicked() {
                        d.page = (d.page + 1).min(pages.len() - 1);
                    }
                }
                ui.label(format!("{} / {}", d.page + 1, pages.len()));
            });
            let page = &pages[d.page];
            ui.label(format!(
                "{} · {:.1} × {:.1} mm",
                page.title, page.size[0], page.size[1]
            ));
            if d.texture.as_ref().is_none_or(|(i, _)| *i != d.page) {
                d.texture = None;
                match doc::preview(page, 1250) {
                    Ok((w, h, pixels)) => {
                        let img = egui::ColorImage::from_rgba_premultiplied(
                            [w as usize, h as usize],
                            &pixels,
                        );
                        d.texture = Some((
                            d.page,
                            ui.ctx().load_texture("job page", img, Default::default()),
                        ));
                    }
                    Err(e) => {
                        ui.label(e.to_string());
                    }
                }
            }
            if let Some((_, t)) = &d.texture {
                let size = t.size_vec2();
                let remaining = (bottom - ui.cursor().min.y - 2.).max(1.);
                let scale = (ui.available_width() / size.x).min(remaining / size.y);
                ui.add(egui::Image::new((t.id(), size * scale)));
            }
        }
    }
}
