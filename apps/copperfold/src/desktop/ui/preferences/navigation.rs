use super::*;
use PreferencePage::*;
use portable::Reset;

pub(super) const GROUPS: [&str; 5] = [
    "System",
    "Data Management",
    "Schematic",
    "PCB Editor",
    "Simulation",
];
pub(super) const PAGES: &[PreferencePage] = &[
    General,
    View,
    Transparency,
    Navigation,
    Insight,
    Projects,
    Locations,
    Wheel,
    Providers,
    Installation,
    Backup,
    LocalHistory,
    Templates,
    Wiring,
    Graphical,
    Colors,
    Sheet,
    SchShortcuts,
    Scene,
    Routing,
    PcbShortcuts,
    Simulation,
];

impl PreferencePage {
    pub(super) fn info(self) -> (usize, &'static str, &'static str) {
        match self {
            SchShortcuts => (
                2,
                "Schematic Shortcuts",
                "general commands keyboard assignments",
            ),
            PcbShortcuts => (3, "PCB Shortcuts", "general commands keyboard assignments"),
            Simulation => (
                4,
                "General",
                "simulation model path spice libraries components install",
            ),
            General => (
                0,
                "General",
                "startup reopen last project group reload documents modified outside Copperfold never ask user only if document is modified always advanced missing files constraint manager migration",
            ),
            View => (0, "View", "restore open documents"),
            Transparency => (
                0,
                "Transparency",
                "fade floating panels pointer proximity distance",
            ),
            Navigation => (
                0,
                "Navigation",
                "cross select mode probe zoom dim differences graph power pins display labels ports",
            ),
            Insight => (
                0,
                "Design Insight",
                "project insight document insight preview connectivity hyperlink delay hints",
            ),
            Projects => (
                0,
                "Projects Panel",
                "single click position full path hints vcs status project structure document structure grouping sort startup expansion",
            ),
            Locations => (0, "Default Locations", "document path folder"),
            Wheel => (
                0,
                "Mouse Wheel Configuration",
                "ctrl shift alt vertical horizontal scroll zoom layer",
            ),
            Installation => (
                0,
                "Installation",
                "automatic checking check frequency updates startup",
            ),
            Providers => (
                0,
                "Parts Providers",
                "mouser electronics supplier search api key",
            ),
            Backup => (
                1,
                "Backup",
                "auto save autosave minutes versions path recovery copies",
            ),
            LocalHistory => (
                1,
                "Local History",
                "days file history autosaved global repository path",
            ),
            Templates => (1, "Templates", "visibility local folder server defaults"),
            Wiring => (
                2,
                "General",
                "wiring optimize wires buses components cut wires sheet entries direction automatic junctions crossovers permanent mark manual parameters in-place editing primary increment grids snap visible dots lines electrical break wire",
            ),
            Graphical => (
                2,
                "Graphical Editing",
                "confirm selection memory clear click clears selection shift click to select primitives enable auto pan fixed jump recenter speed step size net color override generic symbol mode ansi iec resistors always drag orthogonal center clipboard reference add template to clipboard object electrical hot spot reset parts designators on paste",
            ),
            Colors => (2, "Colors", "palette wire pin junction bus symbol"),
            Sheet => (
                2,
                "Default sheet",
                "page options paper size orientation dimensions width height title block parameters border colors font margin zones origin",
            ),
            Scene => (
                3,
                "General",
                "confirm selection memory clear display popup selection dialog click clears selection shift click to select primitives enable auto pan autopan fixed size jump re-center shift accelerate decelerate ballistic adaptive pixels mils speed step size protect locked objects 3d scene rotation panning",
            ),
            Routing => (
                3,
                "Interactive Routing",
                "pickup from existing routes automatically terminate routing pin swapping",
            ),
        }
    }
    pub(super) fn matches(self, startup: bool, q: &str) -> bool {
        if startup
            && !matches!(
                self,
                General | View | Locations | Backup | LocalHistory | Templates | Installation
            )
        {
            return false;
        }
        let (group, name, keywords) = self.info();
        let extra = match self {
            General if !startup => "numeric part suffix use left/right selection directional",
            View if !startup => {
                "desktop layout panels autosave popup delay hide animation tabs ctrl+tab middle click close window documents bar equal widths group remember multiline"
            }
            _ => "",
        };
        let haystack = format!("{} {name} {keywords} {extra}", GROUPS[group]).to_lowercase();
        q.split_whitespace()
            .all(|word| haystack.contains(&word.to_lowercase()))
    }
    pub(super) fn heading(self) -> String {
        let (group, name, _) = self.info();
        format!("{} – {name}", GROUPS[group])
    }
}

#[derive(Default)]
pub(super) struct NavigationState {
    pub(super) branch: Option<usize>,
    file: Option<Box<exchange::Exchange>>,
    notice: String,
    query: String,
    expanded: [bool; 5],
    reveal: bool,
}

impl NavigationState {
    pub(super) fn reveal(&mut self, page: PreferencePage) {
        self.branch = None;
        self.query.clear();
        self.expanded[page.info().0] = true;
        self.reveal = true;
    }
    fn tree(
        &mut self,
        ui: &mut egui::Ui,
        page: &mut PreferencePage,
        startup: bool,
        dirty: impl Fn(PreferencePage) -> bool,
    ) {
        let was_filtered = !self.query.is_empty();
        panel_tools::search(ui, &mut self.query);
        if was_filtered && self.query.is_empty() {
            self.expanded[self.branch.unwrap_or_else(|| page.info().0)] = true;
            self.reveal = true;
        }
        let filtering = !self.query.is_empty();
        egui::ScrollArea::vertical()
            .id_salt("tree")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                let mut found = false;
                for (i, category) in GROUPS.iter().enumerate() {
                    let entries = PAGES
                        .iter()
                        .copied()
                        .filter(|p| p.info().0 == i && p.matches(startup, &self.query));
                    if entries.clone().next().is_none() {
                        continue;
                    }
                    found = true;
                    let open = filtering || self.expanded[i];
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        let (_, mut arrow) =
                            ui.allocate_exact_size(Vec2::new(17., 20.), egui::Sense::click());
                        if arrow.clicked() && !filtering {
                            self.expanded[i] = !open;
                        }
                        arrow.rect = Rect::from_center_size(arrow.rect.center(), Vec2::splat(9.));
                        egui::collapsing_header::paint_default_icon(
                            ui,
                            if open { 1. } else { 0. },
                            &arrow,
                        );
                        let row = ui.add_sized(
                            [ui.available_width(), 20.],
                            egui::Button::selectable(self.branch == Some(i), *category)
                                .right_text(""),
                        );
                        if row.clicked() {
                            self.branch = Some(i);
                            self.expanded[i] = true;
                        }
                        if self.branch == Some(i) && self.reveal {
                            row.scroll_to_me(None);
                        }
                    });
                    if open {
                        for p in entries {
                            let name = p.info().1;
                            let label = if dirty(p) {
                                egui::RichText::new(format!("{name} *")).strong()
                            } else {
                                egui::RichText::new(name)
                            };
                            ui.horizontal(|ui| {
                                ui.add_space(17.);
                                let row = ui.add_sized(
                                    [ui.available_width(), 20.],
                                    egui::Button::selectable(
                                        self.branch.is_none() && *page == p,
                                        label,
                                    )
                                    .right_text("")
                                    .wrap(),
                                );
                                if row.clicked() {
                                    self.branch = None;
                                    *page = p;
                                }
                                if self.branch.is_none() && *page == p && self.reveal {
                                    row.scroll_to_me(None);
                                }
                            });
                        }
                    }
                }
                if !found {
                    ui.label("No matches");
                }
            });
        self.reveal = false;
    }
}

#[derive(Default)]
pub(super) struct Action {
    pub cancel: bool,
    pub restore: Option<Reset>,
    pub ok: bool,
    pub apply: bool,
}
fn dropdown(ui: &mut egui::Ui, text: &str, contents: impl FnOnce(&mut egui::Ui)) {
    let button = ui.menu_button(format!("{text}     "), contents).response;
    let c = button.rect.right_center() - Vec2::new(9., 0.);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            c + Vec2::new(-4., -2.),
            c + Vec2::new(4., -2.),
            c + Vec2::new(0., 2.),
        ],
        ui.visuals().text_color(),
        Stroke::NONE,
    ));
}

pub(in super::super) fn band(ui: &mut egui::Ui, label: &str) {
    ui.add_space(4.);
    egui::Frame::new()
        .fill(ui.visuals().window_fill().gamma_multiply(1.25))
        .inner_margin(4)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.strong(label);
        });
    ui.add_space(3.);
}

impl NavigationState {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        page: &mut PreferencePage,
        startup: bool,
        dirty: impl Fn(PreferencePage) -> bool,
        problem: Option<(PreferencePage, String)>,
        controls: impl FnOnce(&mut egui::Ui, PreferencePage),
    ) -> Action {
        let size = (ui.ctx().content_rect().size() - Vec2::splat(32.)).min(Vec2::new(880., 630.));
        ui.set_width(size.x);
        let mut action = Action::default();
        ui.horizontal(|ui| {
            ui.add_space(size.x * 0.5 - 45.);
            ui.strong(if startup {
                "Preferences · Startup"
            } else {
                "Preferences"
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                action.cancel = ui.button("×").on_hover_text("Cancel preferences").clicked()
            });
        });
        ui.separator();
        let compact = size.x < 560.;
        let h = (size.y
            - 86.
            - if compact { 32. } else { 0. }
            - if !self.notice.is_empty() { 24. } else { 0. }
            - if problem.is_some() { 55. } else { 0. })
        .max(85.);
        ui.allocate_ui_with_layout(
            Vec2::new(size.x, h),
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| {
                let left = (size.x * 0.26).max(145.);
                ui.allocate_ui(Vec2::new(left, h), |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(left);
                        self.tree(ui, page, startup, &dirty);
                    });
                });
                ui.separator();
                let w = ui.available_width();
                ui.allocate_ui_with_layout(
                    Vec2::new(w, h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(w);
                        ui.horizontal_wrapped(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(30.), egui::Sense::hover());
                            let c = rect.center();
                            let stroke = Stroke::new(1.6, ui.visuals().strong_text_color());
                            let screen =
                                Rect::from_center_size(c - Vec2::splat(3.), Vec2::new(19., 14.));
                            let painter = ui.painter();
                            painter.rect_filled(screen, 1., Color32::from_rgb(75, 137, 170));
                            painter.rect_stroke(screen, 1., stroke, egui::StrokeKind::Inside);
                            painter.line_segment(
                                [c + Vec2::new(-8., 7.), c + Vec2::new(2., 7.)],
                                stroke,
                            );
                            painter.circle(
                                c + Vec2::splat(3.),
                                5.,
                                Color32::from_rgb(73, 88, 100),
                                stroke,
                            );
                            painter
                                .line_segment([c + Vec2::splat(7.), c + Vec2::splat(12.)], stroke);
                            ui.strong(self.branch.map_or_else(||page.heading(),|i|GROUPS[i].into()));
                        });
                        egui::ScrollArea::both()
                            .id_salt(("settings", *page))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(w.max(380.) - 12.);
                                if let Some(i)=self.branch {
                                    band(ui,"Preferences pages");
                                    for &p in PAGES.iter().filter(|p|p.info().0==i&&p.matches(startup,"")){
                                        if ui.link(p.info().1).clicked(){*page=p;self.reveal(p);}
                                    }
                                    ui.weak("Default (Branch) resets every page in this category, including filtered pages.");
                                }else{ui.push_id(*page, |ui| controls(ui, *page));}
                            });
                    },
                );
            },
        );
        ui.separator();
        if let Some((target, msg)) = problem {
            ui.horizontal(|ui| {
                if ui.button("Show").on_hover_text(target.heading()).clicked() {
                    *page = target;
                    self.reveal(target);
                }
                egui::ScrollArea::vertical()
                    .id_salt("errors")
                    .max_height(47.)
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            let reason =
                                egui::RichText::new(format!("{} · {msg}", target.heading()))
                                    .color(Color32::LIGHT_RED);
                            ui.add(egui::Label::new(reason).wrap());
                        });
                    });
            });
        }
        if !self.notice.is_empty() {
            ui.horizontal(|ui| {
                if ui.small_button("×").clicked() {
                    self.notice.clear();
                }
                ui.add(egui::Label::new(&self.notice).truncate());
            });
        }
        ui.horizontal_wrapped(|ui| {
            dropdown(ui, "Set To Defaults", |ui| {
                if ui
                    .add_enabled(
                        self.branch.is_none() && *page != Providers,
                        egui::Button::new("Default (Page)"),
                    )
                    .clicked()
                {
                    action.restore = Some(Reset::Page(*page));
                    ui.close();
                }
                if ui
                    .add_enabled(self.branch.is_some(), egui::Button::new("Default (Branch)"))
                    .clicked()
                {
                    action.restore = self.branch.map(Reset::Branch);
                    ui.close();
                }
                if ui.button("Default (All)").clicked() {
                    action.restore = Some(Reset::All);
                    ui.close();
                }
                ui.small("Includes filtered pages. Keeps credentials and layouts.");
            });
            for (save, menu, label) in [
                (true, "Save…", "Save to file"),
                (false, "Load…", "Load from file"),
            ] {
                dropdown(ui, menu, |ui| {
                    if ui.button(label).clicked() {
                        self.file = Some(Box::new(exchange::Exchange::new(save)));
                        self.notice.clear();
                        ui.close();
                    }
                });
            }
            if compact {
                ui.end_row();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let width = if size.x > 520. { 76. } else { 53. };
                action.apply = ui
                    .add_enabled_ui(PAGES.iter().copied().any(&dirty), |ui| {
                        ui.add_sized([width, 24.], egui::Button::new("Apply"))
                            .clicked()
                    })
                    .inner;
                action.cancel |= ui
                    .add_sized([width, 24.], egui::Button::new("Cancel"))
                    .clicked();
                action.ok = ui
                    .add_sized([width, 24.], egui::Button::new("OK"))
                    .clicked();
            });
        });
        if action.restore.is_some() || action.apply {
            self.notice.clear();
        }
        action
    }
    pub(super) fn exchange(
        &mut self,
        ctx: &egui::Context,
        startup: bool,
        draft: &mut Preferences,
        saved: &Preferences,
    ) -> bool {
        let Some(file) = &mut self.file else {
            return false;
        };
        if file.show(ctx, startup, draft, saved, &mut self.notice) {
            self.file = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filtered_invalid_page_recovery_and_reset() {
        let saved = Preferences::default();
        let mut draft = saved.clone();
        draft.scene_steps[0] = "invalid".into();
        draft.reopen_group = true;
        let mut nav = NavigationState::default();
        nav.reveal(General);
        nav.query = "zzzzz".into();
        assert!(PAGES.iter().all(|p| !p.matches(false, &nav.query)));
        let (target, _) = draft.problem(&saved).unwrap();
        assert_eq!(target, Scene);
        nav.reveal(target);
        assert!(nav.query.is_empty() && nav.expanded[0] && nav.expanded[3]);
        assert!(Scene.matches(false, "PCB ROTATION"));
        assert!(!Scene.matches(true, ""));
        draft.restore_page(target);
        assert!(draft.problem(&saved).is_none());
        for p in PAGES {
            assert_eq!(draft.modified(&saved, *p), *p == General);
        }
    }
    #[test]
    fn preferences_bounds() {
        let ctx = egui::Context::default();
        let saved = Preferences::default();
        let mut draft = saved.clone();
        draft.numeric_unit_suffix = true;
        draft.scene_steps[0] = "a".into();
        for size in [Vec2::new(1600., 1000.), Vec2::new(420., 320.)] {
            let mut nav = NavigationState::default();
            let mut page = Scene;
            nav.reveal(page);
            nav.query = "rotaz".into();
            let mut rect = Rect::NOTHING;
            for _ in 0..4 {
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| {
                        rect = surface::dialog(ui.ctx(), "preferences")
                            .show(ui.ctx(), |ui| {
                                nav.show(
                                    ui,
                                    &mut page,
                                    false,
                                    |p| draft.modified(&saved, p),
                                    draft.problem(&saved),
                                    |ui, _| {
                                        ui.set_min_size(Vec2::new(700., 1000.));
                                    },
                                )
                            })
                            .response
                            .rect;
                    },
                )
                .textures_delta
                .clear();
            }
            assert!(
                rect.width() <= size.x.min(905.) && rect.height() <= size.y.min(660.),
                "{size:?}: {rect:?}"
            );
        }
    }
    #[test]
    fn provider_failure_after_save_is_retryable() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("preferences.json");
        let saved = Preferences::default();
        let draft = Preferences {
            reopen_group: true,
            ..Default::default()
        };
        draft.save_at(&path, &saved)?;
        let mut provider = Provider {
            key: "fake-token".into(),
            ..Default::default()
        };
        let (page, message) = provider.apply(|_| anyhow::bail!("fake-token")).unwrap_err();
        assert_eq!(page, Providers);
        assert!(!message.contains("fake-token") && message.contains("applied"));
        assert!(provider.pending());
        assert_eq!(Preferences::load_at(&path)?, draft);
        assert!(
            provider
                .apply(|key| {
                    assert_eq!(key, Some("fake-token"));
                    Ok(())
                })
                .unwrap()
        );
        assert!(!provider.pending());
        Ok(())
    }
    #[test]
    fn preference_links_and_editor_chords() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.edaproj");
        eda_format::project_io::save_all(&path, &eda_engine::fixture::empty_project("Preferences"))
            .unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.open_template_preferences();
        assert_eq!(app.preferences_dialog.page, Templates);
        app.open_supplier_preferences();
        assert_eq!(app.preferences_dialog.page, Providers);
        app.open_preferences();
        assert_eq!(app.preferences_dialog.page, General);
        let ctx = egui::Context::default();
        let key = |app: &mut DesktopApp, key| {
            for pressed in [true, false] {
                ctx.run_ui(
                    egui::RawInput {
                        events: vec![egui::Event::Key {
                            key,
                            pressed,
                            physical_key: None,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        }],
                        ..Default::default()
                    },
                    |ui| app.editor_frame_with_menus(ui),
                )
                .textures_delta
                .clear();
            }
        };
        for (tab, target, visit) in [
            (Tab::Schematic, Wiring, Colors),
            (Tab::Pcb, Scene, Routing),
            (Tab::Schematic, Colors, General),
            (Tab::Pcb, Routing, General),
        ] {
            app.preferences_dialog.draft = None;
            app.tab = tab;
            key(&mut app, egui::Key::T);
            key(&mut app, egui::Key::P);
            assert!(app.preferences_dialog.draft.is_some());
            assert_eq!(app.preferences_dialog.page, target);
            app.preferences_dialog.page = visit;
            app.preferences_dialog.visited.remember(visit);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::desktop::ui) struct Hints {
    pub connection: bool,
    pub link: bool,
    pub delay: u8,
    pub launch: [[bool; 2]; 4],
}
impl Default for Hints {
    fn default() -> Self {
        Self {
            connection: true,
            link: true,
            delay: 10,
            launch: [[false, true], [false, true], [true, true], [true, true]],
        }
    }
}
impl Hints {
    pub(super) fn controls(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.connection, "Connectivity Insight");
        ui.checkbox(&mut self.link, "Hyperlink Insight");
        ui.horizontal(|ui| {
            ui.label("Mouse Hover Delay");
            ui.add(egui::Slider::new(&mut self.delay, 0..=40).show_value(false));
            ui.label(format!("{:.1} s", self.delay as f32 / 10.));
        });
        band(ui, "Connectivity Insight Options");
        egui::Grid::new("launch").striped(true).show(ui, |ui| {
            ui.strong("Insight Content to Show");
            ui.label("Mouse Hover");
            ui.label("Alt+Double Click");
            ui.end_row();
            for (i, label) in [
                "Document Tree",
                "Document Preview",
                "Object Hints",
                "Hyperlink",
            ]
            .iter()
            .enumerate()
            {
                ui.label(*label);
                for j in 0..2 {
                    let enabled = if i == 3 {
                        self.link
                    } else {
                        self.connection && (i != 1 || self.launch[0][j])
                    };
                    ui.add_enabled(
                        enabled,
                        egui::Checkbox::without_text(&mut self.launch[i][j]),
                    )
                    .on_hover_text(*label);
                }
                ui.end_row();
            }
        });
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::desktop::ui) struct Highlight {
    pub select: bool,
    pub zoom: bool,
    pub close: u8,
    pub dim: bool,
    pub opacity: u8,
    pub graph: bool,
    pub power: bool,
    pub show: [bool; 7],
}
impl Default for Highlight {
    fn default() -> Self {
        Self {
            select: true,
            zoom: true,
            close: 60,
            dim: true,
            opacity: 70,
            graph: false,
            power: false,
            show: [true, true, true, true, true, true, false],
        }
    }
}
impl Highlight {
    pub(in crate::desktop::ui) fn display(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("objects").num_columns(2).show(ui, |ui| {
            for (i, label) in [
                "Pins",
                "Net Labels",
                "Ports",
                "Sheet Entries",
                "Sheet Connectors",
                "Sheet Symbols",
                "Graphical Lines",
            ]
            .iter()
            .enumerate()
            {
                ui.checkbox(&mut self.show[i], *label);
                if i % 2 == 1 {
                    ui.end_row()
                }
            }
        });
    }
    pub(super) fn controls(&mut self, ui: &mut egui::Ui) {
        band(ui, "Highlight Methods");
        ui.checkbox(&mut self.select, "Selecting");
        egui::Grid::new("methods").show(ui, |ui| {
            for (enabled, label, value, a, b) in [
                (&mut self.zoom, "Zooming", &mut self.close, "Far", "Close"),
                (
                    &mut self.dim,
                    "Dimming",
                    &mut self.opacity,
                    "None",
                    "Invisible",
                ),
            ] {
                ui.checkbox(enabled, label);
                ui.label(a);
                ui.add_enabled(
                    *enabled,
                    egui::Slider::new(value, 0..=100).show_value(false),
                );
                ui.label(b);
                ui.end_row();
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.graph, "Connective Graph");
            ui.add_enabled(
                self.graph,
                egui::Checkbox::new(&mut self.power, "Include Power Parts"),
            );
        });
        band(ui, "Objects to Display");
        self.display(ui);
        band(ui, "Cross Select Mode");
    }
}
