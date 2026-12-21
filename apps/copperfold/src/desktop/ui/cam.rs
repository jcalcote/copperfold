mod canvas;
mod import;
mod nets;
use super::{Camera, View, preferences::WheelBindings};
use crate::desktop::surface;
use eda_engine::cam::*;
use eframe::egui::{self, Color32, Key, Modifiers, Ui};
use std::sync::Arc;

#[derive(Default, PartialEq)]
enum Mode {
    #[default]
    Idle,
    Query,
    Net,
    Measure(Option<Point>),
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Page {
    #[default]
    Canvas,
    Import,
    Report,
    Layers,
    Order,
    Sets,
    Tools,
    Nets,
    Compare,
    Check,
}
#[derive(Clone, PartialEq)]
struct Style {
    on: bool,
    color: Color32,
}
#[derive(Default)]
pub(super) struct Editor {
    pub focus: bool,
    nets: nets::State,
    data: Arc<Snapshot>,
    styles: Vec<Style>,
    current: usize,
    assignments: Vec<Assignment>,
    draft: Vec<Assignment>,
    issues: Vec<Issue>,
    page: Page,
    import: Option<import::Import>,
    failure: String,
    mode: Mode,
    inch: bool,
    snap: bool,
    measurements: Vec<(Point, Point)>,
    camera: Option<Camera>,
    render: Option<std::sync::mpsc::Receiver<canvas::Frame>>,
    image: Option<(View, Vec<Style>, egui::TextureHandle)>,
    selected: Option<(usize, usize)>,
    cycle: Option<(Point, usize, usize)>,
    empty: bool,
}
impl Editor {
    fn dismiss(&mut self) -> bool {
        if self.page != Page::Canvas {
            if matches!(self.page, Page::Layers | Page::Order | Page::Sets)
                && self.draft != self.assignments
            {
                self.issues = self.data.issues(&self.assignments);
            }
            self.nets.worker = None;
            self.import = None;
            self.page = Page::Canvas;
        } else if self.mode != Mode::Idle {
            self.mode = Mode::Idle
        } else {
            return true;
        }
        false
    }
    pub fn show(&mut self, ctx: &egui::Context, wheel: &WheelBindings) -> bool {
        let mut close = false;
        let requested = surface::workspace(
            ctx,
            "cam_review",
            "CAM Document · Copperfold",
            std::mem::take(&mut self.focus),
            |ui| {
                if self.page == Page::Import {
                    self.load_page(ui)
                } else if matches!(self.page, Page::Nets | Page::Compare | Page::Check) {
                    self.electrical(ui)
                } else if self.page != Page::Canvas {
                    self.table(ui)
                } else {
                    egui::MenuBar::new().ui(ui, |ui| {
                        ui.menu_button("File", |ui| {
                            ui.menu_button("Import", |ui| {
                                for (name, input) in [
                                    (
                                        "Quick Load…",
                                        Input::Folder {
                                            gerber: true,
                                            drill: true,
                                        },
                                    ),
                                    ("Gerber…", Input::Gerber),
                                    ("Drill…", Input::Drill),
                                    ("Netlist…", Input::Netlist),
                                ] {
                                    if ui.button(name).clicked() {
                                        self.begin(input);
                                        ui.close()
                                    }
                                }
                            });
                            if ui
                                .add_enabled(
                                    !self.data.layers.is_empty() || self.data.ipc.is_some(),
                                    egui::Button::new("Refresh from disk…"),
                                )
                                .clicked()
                            {
                                self.begin(Input::Refresh);
                                ui.close()
                            }
                            if ui.button("Close CAM Document").clicked() {
                                close = true;
                                ui.close()
                            }
                        });
                        ui.menu_button("Tables", |ui| {
                            for (name, page) in [
                                ("Layers", Page::Layers),
                                ("Layers Order", Page::Order),
                                ("Layers Sets", Page::Sets),
                                ("Apertures and Tools", Page::Tools),
                            ] {
                                if ui.button(name).clicked() {
                                    self.draft = self.assignments.clone();
                                    self.page = page;
                                    ui.close()
                                }
                            }
                        });
                        ui.menu_button("Tools", |ui| {
                            ui.menu_button("Netlist", |ui| {
                                if ui.button("Extract").clicked() {
                                    self.analyze(Page::Nets);
                                    ui.close()
                                }
                                if ui.button("Compare").clicked() {
                                    self.review(Page::Compare);
                                    ui.close()
                                }
                            });
                        });
                        ui.menu_button("Analysis", |ui| {
                            if ui.button("PCB Design Check/Fix…").clicked() {
                                self.review(Page::Check);
                                ui.close()
                            }
                            ui.menu_button("Query", |ui| {
                                if ui.button("Net    Shift+N").clicked() {
                                    self.query_net();
                                    ui.close()
                                }
                                if ui.button("Object    Q").clicked() {
                                    self.mode = Mode::Query;
                                    ui.close()
                                }
                            });
                            ui.menu_button("Measure", |ui| {
                                if ui.button("Point to Point    Shift+M").clicked() {
                                    self.mode = Mode::Measure(None);
                                    ui.close()
                                }
                            });
                        });
                        if ui.button("Nets").clicked() {
                            self.review(Page::Nets)
                        }
                        if ui.button("Process report").clicked() {
                            self.page = Page::Report
                        }
                        if ui.button("Fit").clicked() {
                            self.camera = None
                        }
                        ui.selectable_value(&mut self.inch, false, "mm");
                        ui.selectable_value(&mut self.inch, true, "in");
                        ui.checkbox(&mut self.snap, "Snap");
                        if ui.button("Close").clicked() {
                            close = true
                        }
                    });
                    if self.page != Page::Canvas {
                        return;
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Read-only snapshot · assignments and measurements lost on close");
                        if !self.data.layers.is_empty()
                            && ui
                                .button(format!("{} unresolved", self.issues.len()))
                                .clicked()
                        {
                            self.page = Page::Report
                        }
                    });
                    ui.separator();
                    if self.data.layers.is_empty() {
                        ui.heading("File » Import » Quick Load");
                        ui.label(
                            "Open Copperfold .gbr, .drl and .ipc files independently of this project.",
                        );
                        return;
                    }
                    if !egui::Popup::is_any_open(ui.ctx()) && !ui.ctx().egui_wants_keyboard_input()
                    {
                        ui.input_mut(|i| {
                            if i.consume_key(Modifiers::NONE, Key::Q) {
                                self.mode = Mode::Query
                            }
                            if i.consume_key(Modifiers::SHIFT, Key::N) {
                                self.query_net()
                            }
                            if i.consume_key(Modifiers::SHIFT, Key::M) {
                                self.mode = Mode::Measure(None)
                            }
                            if i.consume_key(Modifiers::CTRL, Key::PageDown) {
                                self.camera = None
                            }
                        })
                    }
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(220.);
                            ui.strong("Layers");
                            egui::ScrollArea::vertical()
                                .max_height(ui.available_height() * 0.46)
                                .id_salt("layers")
                                .show(ui, |ui| self.layers(ui));
                            ui.separator();
                            ui.strong("Info");
                            egui::ScrollArea::vertical()
                                .id_salt("cam info")
                                .show(ui, |ui| self.info(ui));
                        });
                        ui.separator();
                        ui.vertical(|ui| self.canvas(ui, wheel));
                    });
                }
            },
        );
        (requested || close) && self.dismiss()
    }
    fn layers(&mut self, ui: &mut Ui) {
        let mut change = None;
        let previous = self.current;
        let mut changed = false;
        for (i, l) in self.data.layers.iter().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut self.styles[i].on, "").changed();
                    egui::color_picker::color_edit_button_srgba(
                        ui,
                        &mut self.styles[i].color,
                        egui::color_picker::Alpha::Opaque,
                    );
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(10.), egui::Sense::hover());
                    if self.current == i {
                        for dir in [egui::Vec2::X, egui::Vec2::Y] {
                            ui.painter().line_segment(
                                [rect.center() - dir * 5., rect.center() + dir * 5.],
                                egui::Stroke::new(2., Color32::WHITE),
                            );
                        }
                    }
                    let response = ui
                        .add(
                            egui::Label::new(&l.name)
                                .truncate()
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text(l.path.display().to_string());
                    if response.double_clicked() {
                        self.current = i
                    }
                    response.context_menu(|ui| {
                        for item in ["ON", "Current", "Isolate", "All On", "All Off"] {
                            if ui.button(item).clicked() {
                                change = Some((i, item));
                                ui.close()
                            }
                        }
                    })
                })
            });
        }
        if let Some((i, action)) = change {
            changed = true;
            match action {
                "Current" => self.current = i,
                "ON" => self.styles[i].on = true,
                _ => {
                    for (j, s) in self.styles.iter_mut().enumerate() {
                        s.on = action == "All On" || action == "Isolate" && j == i
                    }
                }
            }
        }
        if changed || previous != self.current {
            self.cycle = None;
            self.empty = false;
        }
        if self.selected.is_some_and(|(i, _)| !self.styles[i].on) {
            self.selected = None;
            self.cycle = None
        }
    }
    fn unit(&self) -> (&'static str, f64) {
        if self.inch {
            ("in", INCH as f64)
        } else {
            ("mm", MM as f64)
        }
    }
    fn xy(&self, p: Point) -> String {
        let (_, u) = self.unit();
        format!("{:.6}, {:.6}", p.0 as f64 / u, p.1 as f64 / u)
    }
    fn info(&self, ui: &mut Ui) {
        let (unit, u) = self.unit();
        if let Some(k) = self.nets.highlight {
            ui.strong(self.nets.label(k));
            if let Some(e) = &self.nets.extraction {
                ui.label(format!("{} members", e.groups[k].len()));
            }
        }
        if self.empty {
            ui.label("No visible object here");
        }
        if let Some((i, j)) = self.selected {
            let l = &self.data.layers[i];
            let f = &l.features[j];
            ui.strong(format!("{} #{}", l.name, j + 1));
            if let Some((_, k, n)) = self.cycle {
                ui.label(format!("Candidate {} of {n}", k + 1));
            }
            let (a, b) = f.bounds(l);
            let kind = match f.kind {
                Kind::Hit(_) => "Hit",
                Kind::Slot(..) => "G85 slot",
                Kind::Stroke(..) => "Stroke",
                Kind::Flash(_) => "Flash",
                Kind::Region(_) => "Region",
            };
            ui.label(format!(
                "{kind} center ({unit})\n{}",
                self.xy(f.kind.center())
            ));
            if let Kind::Slot(a, b) | Kind::Stroke(a, b) = f.kind {
                ui.label(format!("{} to {}", self.xy(a), self.xy(b)));
            }
            if let Some(t) = l.tools.get(&f.tool) {
                ui.label(format!(
                    "{}{} {}\n{:.6} × {:.6} {unit}",
                    if l.drill { "T" } else { "D" },
                    f.tool,
                    t.shape,
                    t.width as f64 / u,
                    t.height as f64 / u
                ));
            }
            ui.label(format!(
                "Extent {:.6} × {:.6} {unit}",
                (b.0 - a.0) as f64 / u,
                (b.1 - a.1) as f64 / u
            ));
        }
        for (i, &(a, b)) in self.measurements.iter().enumerate().rev() {
            let (dx, dy) = ((b.0 - a.0) as f64 / u, (b.1 - a.1) as f64 / u);
            ui.separator();
            ui.strong(format!(
                "#{}   {:.6} {unit}   {:.3}°",
                i + 1,
                dx.hypot(dy),
                dy.atan2(dx).to_degrees()
            ));
            ui.label(format!(
                "From {}\nTo {}\nΔX {dx:+.6}   ΔY {dy:+.6}",
                self.xy(a),
                self.xy(b)
            ));
        }
    }
    fn table_row(&mut self, ui: &mut Ui, i: usize, n: usize) {
        let (unit, u) = self.unit();
        let l = &self.data.layers[i];
        let a = &mut self.draft[i];
        if self.page == Page::Order && !a.role.foil() || self.page == Page::Sets && !l.drill {
            return;
        }
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                ui.strong(format!("{}  {}", i + 1, l.name));
                if self.page == Page::Layers {
                    use Role::*;
                    let roles: &[Role] = if l.drill {
                        &[Unknown, Through, Nonplated, Laser, Plated]
                    } else {
                        &[
                            Unknown,
                            Top,
                            Inner,
                            Bottom,
                            Profile,
                            Mechanical,
                            TopPaste,
                            BottomPaste,
                            TopMask,
                            BottomMask,
                            TopLegend,
                            BottomLegend,
                        ]
                    };
                    egui::ComboBox::from_id_salt("role")
                        .selected_text(format!("{:?}", a.role))
                        .show_ui(ui, |ui| {
                            for &r in roles {
                                ui.selectable_value(&mut a.role, r, format!("{r:?}"));
                            }
                        });
                    ui.label(format!(
                        "{} · {} features",
                        if l.drill { "NC Drill" } else { "Gerber" },
                        l.features.len()
                    ));
                    if let Some(x) = l.x2 {
                        ui.label(format!("X2 {x:?}"));
                    }
                } else {
                    ui.label(format!("{:?}", a.role));
                }
                if self.page == Page::Order {
                    index(ui, "Order", &mut a.order, n)
                }
                if self.page == Page::Sets {
                    index(ui, "From", &mut a.first, n);
                    index(ui, "To", &mut a.last, n)
                }
            });
            if self.page == Page::Tools {
                for (id, t) in &l.tools {
                    ui.label(format!(
                        "{}{}   {}   {:.6} × {:.6}   R {:.6} {unit}",
                        if l.drill { "T" } else { "D" },
                        id,
                        t.shape,
                        t.width as f64 / u,
                        t.height as f64 / u,
                        t.radius as f64 / u
                    ));
                }
            }
        });
    }
    fn table(&mut self, ui: &mut Ui) {
        let edit = matches!(self.page, Page::Layers | Page::Order | Page::Sets);
        let mut done = false;
        ui.horizontal(|ui| {
            ui.heading(match self.page {
                Page::Report => "Process report",
                Page::Layers => "Layers",
                Page::Order => "Layers Order",
                Page::Sets => "Layers Sets",
                _ => "Apertures and Tools",
            });
            if edit {
                if ui.button("Apply").clicked() {
                    if self.assignments != self.draft {
                        self.nets = Default::default();
                        self.mode = Mode::Idle
                    }
                    self.assignments.clone_from(&self.draft);
                    done = true
                }
                if ui.button("Reset all").clicked() {
                    self.draft = self.data.assignments();
                    self.issues = self.data.issues(&self.draft)
                }
            }
            if ui.button(if edit { "Cancel" } else { "Close" }).clicked() {
                done = true
            }
        });
        let mut locate = None;
        let n = self.draft.iter().filter(|a| a.role.foil()).count();
        let before = self.draft.clone();
        egui::ScrollArea::both().show(ui, |ui| {
            if self.page == Page::Report {
                if !self.failure.is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, &self.failure);
                }
                ui.label(
                    "Loaded snapshot · absolute coordinates · role from X2, filename or title",
                );
                ui.label(
                    "Confirm physical order of classic inner layers in Tables » Layers Order.",
                );
                import::report(ui, &self.data);
            } else {
                if self.page == Page::Sets {
                    ui.label("One NC program per contiguous span. Laser = plated, adjacent.");
                }
                if self.page == Page::Order {
                    ui.label(
                        "Choose each physical index from top to bottom. ? requires confirmation.",
                    );
                }
                let mut ids = (0..self.data.layers.len()).collect::<Vec<_>>();
                if self.page == Page::Order {
                    ids.sort_by_key(|i| self.assignments[*i].order);
                }
                for i in ids {
                    self.table_row(ui, i, n);
                }
            }
            if before != self.draft {
                self.issues = self.data.issues(&self.draft);
            }
            ui.separator();
            ui.strong(format!(
                "{} unresolved · endpoint flash and tool check only",
                self.issues.len()
            ));
            ui.label(
                "Clearance and annular ring inconclusive. No net check or manufacturing approval.",
            );
            for issue in &self.issues {
                let name = issue.layer.map_or("", |i| &self.data.layers[i].name);
                if let (Some(i), Some(j)) = (issue.layer, issue.feature) {
                    let p = self.data.layers[i].features[j].kind.center();
                    let label = format!(
                        "Locate {name} #{} ({}) {} · {}",
                        j + 1,
                        self.xy(p),
                        self.unit().0,
                        issue.reason
                    );
                    if ui.button(label).clicked() {
                        locate = Some((i, j, p));
                    }
                } else {
                    ui.label(format!("{name}  {}", issue.reason));
                }
            }
        });
        if done || locate.is_some() {
            self.dismiss();
        }
        if let Some((i, j, p)) = locate {
            self.nets.highlight = None;
            self.current = i;
            self.styles[i].on = true;
            self.selected = Some((i, j));
            self.cycle = None;
            self.empty = false;
            self.mode = Mode::Idle;
            self.camera = Some(Camera {
                vertical: -1.,
                center: canvas::mm(p),
                scale: 80.,
            });
        }
    }
}
fn index(ui: &mut Ui, label: &str, k: &mut usize, n: usize) {
    egui::ComboBox::from_label(label)
        .selected_text(if *k == 0 { "?".into() } else { format!("L{k}") })
        .show_ui(ui, |ui| {
            for i in 1..=n {
                ui.selectable_value(k, i, format!("L{i}"));
            }
        });
}
