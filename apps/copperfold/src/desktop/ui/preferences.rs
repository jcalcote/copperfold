//! User-level defaults. Drawing sheet overrides live in the schematic document.
use super::*;
use crate::desktop::surface;
use serde::{Deserialize, Serialize};
use std::{io::Write, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    #[serde(deserialize_with = "shortcuts::read_sch")]
    pub schematic_shortcuts: shortcuts::Bindings,
    #[serde(deserialize_with = "shortcuts::read_pcb")]
    pub pcb_shortcuts: shortcuts::Bindings,
    pub generate_symbol: bool,
    pub libraries: eda_engine::simulation::discovery::Libraries,
    pub probe_reports: std::collections::BTreeMap<String, eda_model::outputs::Report>,
    pub erc_defaults: Option<std::collections::BTreeMap<String, eda_engine::reporting::ReportMode>>,
    pub hints: navigation::Hints,
    pub highlight: navigation::Highlight,
    pub previews: [bool; 2],
    pub files: file_view::Options,
    pub panels: PanelSettings,
    pub cross_select: bool,
    pub cross: cross_select::Options,
    pub probe_zoom: bool,
    pub probe_dim: bool,
    pub navigation_dim: u8,
    pub recovery: eda_format::recovery::Policy,
    pub reopen_group: bool,
    pub reload: Reload,
    pub modified_only: bool,
    pub updates: crate::update::Frequency,
    pub restore_documents: bool,
    pub templates: templates::Settings,
    pub manage_missing: bool,
    pub manager: bool,
    pub migration: bool,
    pub click_mode: u8,
    pub previous_close: bool,
    pub last_tab: bool,
    pub middle_close: bool,
    pub bar: windows::Options,
    pub document_path: String,
    #[serde(deserialize_with = "read_profiles")]
    pub routing_strategies: Profiles,
    pub routing: interactive::Options,
    pub route_favorites: Vec<[String; 3]>,
    pub palette: Palette,
    pub hide_sheet_colors: bool,
    pub reset_designators_on_paste: bool,
    pub numeric_unit_suffix: bool,
    pub clipboard_reference: bool,
    pub clipboard_template: bool,
    pub clipboard_hotspot: bool,
    pub center_pickup: bool,
    pub drag_orthogonal: bool,
    pub always_drag: bool,
    pub references: eda_engine::cross_references::Format,
    #[serde(alias = "iec_resistors")]
    pub iec_symbols: bool,
    pub wiring: wire_settings::Settings,
    pub optimize_wires: bool,
    pub pin_swapping: bool,
    pub components_cut_wires: bool,
    pub directional_selection: bool,
    pub popup_enabled: bool,
    pub confirm_sch_memory: bool,
    pub confirm_pcb_memory: bool,
    pub sheet_mouse: gestures::Options,
    pub pcb_mouse: gestures::Options,
    pub wheel: WheelBindings,
    pub rotation_step: String,
    pub scene_steps: [String; 2],
    pub new_sheet: sheet_page::PageFormat,
    // Keep workstation-specific extensions opaque and out of portable files.
    #[serde(flatten)]
    pub extensions: std::collections::BTreeMap<String, serde_json::Value>,
}
#[test]
fn legacy_iec_resistors_do_not_replace_reference_settings() {
    let prefs: Preferences = serde_json::from_str(r#"{"iec_resistors":true}"#).unwrap();
    assert!(prefs.iec_symbols);
    assert_eq!(
        prefs.references,
        eda_engine::cross_references::Format::default()
    );
}
type Profiles = std::collections::BTreeMap<String, eda_engine::planning::batch::Request>;
// A normal map silently keeps just the last duplicate. A subsequent
// preference save would then discard the user's earlier strategy.
fn read_profiles<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Profiles, D::Error> {
    struct Unique;
    impl<'de> serde::de::Visitor<'de> for Unique {
        type Value = Profiles;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("named routing strategies")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Profiles, A::Error> {
            let mut profiles = Profiles::new();
            while let Some((name, request)) = map.next_entry()? {
                if profiles.insert(name, request).is_some() {
                    return Err(serde::de::Error::custom("Duplicate routing strategy"));
                }
            }
            Ok(profiles)
        }
    }
    d.deserialize_map(Unique)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Reload {
    Never,
    Ask,
    Always,
}

impl Preferences {
    fn reload_controls(&mut self, ui: &mut egui::Ui) {
        band(ui, "Reload Documents Modified Outside of Copperfold");
        ui.radio_value(&mut self.reload, Reload::Never, "Never");
        ui.radio_value(&mut self.reload, Reload::Ask, "Ask User");
        ui.indent("ask modified", |ui| {
            ui.add_enabled(
                self.reload == Reload::Ask,
                egui::Checkbox::new(&mut self.modified_only, "Only If Document Is Modified"),
            );
        });
        ui.radio_value(&mut self.reload, Reload::Always, "Always");
        ui.add(egui::Label::new("Reload replaces the whole project and clears undo and redo. Even Always asks before clearing history or backing up unsaved edits.").wrap());
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            updates: Default::default(),
            schematic_shortcuts: Default::default(),
            pcb_shortcuts: Default::default(),
            generate_symbol: false,
            libraries: Default::default(),
            probe_reports: Default::default(),
            erc_defaults: None,
            hints: Default::default(),
            highlight: Default::default(),
            previews: Default::default(),
            files: Default::default(),
            panels: Default::default(),
            navigation_dim: 65,
            cross_select: false,
            cross: Default::default(),
            probe_zoom: true,
            probe_dim: false,
            reopen_group: false,
            reload: Reload::Ask,
            modified_only: true,
            restore_documents: false,
            templates: Default::default(),
            manage_missing: true,
            manager: true,
            migration: true,
            recovery: Default::default(),
            click_mode: 1,
            previous_close: true,
            last_tab: false,
            middle_close: true,
            bar: Default::default(),
            document_path: String::new(),
            routing_strategies: Default::default(),
            route_favorites: vec![],
            routing: Default::default(),
            palette: Palette::default(),
            hide_sheet_colors: false,
            reset_designators_on_paste: true,
            numeric_unit_suffix: false,
            clipboard_reference: false,
            clipboard_template: false,
            clipboard_hotspot: false,
            center_pickup: false,
            drag_orthogonal: true,
            always_drag: true,
            references: Default::default(),
            iec_symbols: false,
            wiring: Default::default(),
            optimize_wires: true,
            pin_swapping: true,
            components_cut_wires: true,
            directional_selection: true,
            popup_enabled: false,
            confirm_sch_memory: true,
            confirm_pcb_memory: true,
            sheet_mouse: gestures::Options::new(false),
            pcb_mouse: gestures::Options::new(true),
            wheel: Default::default(),
            rotation_step: "90".into(),
            scene_steps: ["30".into(), "500".into()],
            new_sheet: Default::default(),
            extensions: Default::default(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct WheelBindings {
    // Entries are modifier bits (Ctrl = 1, Shift = 2, Alt = 4).
    vertical: u8,
    horizontal: u8,
    zoom: u8,
    layer: u8,
}
impl Default for WheelBindings {
    fn default() -> Self {
        Self {
            vertical: 0,
            horizontal: 2,
            zoom: 1,
            layer: 3,
        }
    }
}
impl WheelBindings {
    pub(super) fn chart_action(&self, m: egui::Modifiers) -> Option<usize> {
        let bits = u8::from(m.ctrl) | u8::from(m.shift) << 1 | u8::from(m.alt) << 2;
        [self.vertical, self.horizontal, self.zoom]
            .iter()
            .position(|&n| n == bits)
    }
    fn valid(&self) -> bool {
        let mut bindings = [self.vertical, self.horizontal, self.zoom, self.layer];
        bindings.sort_unstable();
        bindings[3] < 8 && bindings.windows(2).all(|w| w[0] != w[1])
    }
    fn controls(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("wheel bindings").show(ui, |ui| {
            for text in ["Wheel action", "Ctrl", "Shift", "Alt"] {
                ui.strong(text);
            }
            ui.end_row();
            for (label, bits) in [
                ("Vertical scroll", &mut self.vertical),
                ("Horizontal scroll", &mut self.horizontal),
                ("Zoom", &mut self.zoom),
                ("Change PCB layer", &mut self.layer),
            ] {
                ui.label(label);
                for bit in [1, 2, 4] {
                    let mut on = *bits & bit != 0;
                    if ui.checkbox(&mut on, "").changed() {
                        *bits ^= bit;
                    }
                }
                ui.end_row();
            }
        });
        if !self.valid() {
            ui.colored_label(
                Color32::LIGHT_RED,
                "Assign a different modifier combination to each action.",
            );
        }
    }

    /// Return signed PCB layer steps. Zoom and pan affect only the view.
    pub(super) fn navigate(
        &self,
        camera: &mut Camera,
        rect: Rect,
        pos: Pos2,
        events: &[egui::Event],
    ) -> i32 {
        let mut layer = 0;
        for event in events {
            match event {
                egui::Event::Zoom(factor) => camera.zoom_at(rect, pos, *factor),
                egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } => {
                    // Some backends deliver a shifted vertical wheel as an X delta.
                    let bits = u8::from(modifiers.ctrl)
                        | u8::from(modifiers.shift) << 1
                        | u8::from(modifiers.alt) << 2;
                    let distance = match unit {
                        egui::MouseWheelUnit::Point => 1.,
                        egui::MouseWheelUnit::Line => 32.,
                        egui::MouseWheelUnit::Page => rect.height() * 0.8,
                    };
                    let travel = if delta.y != 0. { delta.y } else { delta.x } * distance;
                    if bits == self.vertical {
                        camera.pan(Vec2::new(0., travel));
                    } else if bits == self.horizontal {
                        camera.pan(Vec2::new(travel, 0.));
                    } else if bits == self.zoom {
                        camera.zoom_at(rect, pos, (travel / 175.).clamp(-4., 4.).exp());
                    } else if bits == self.layer && travel != 0. {
                        layer += if travel > 0. { 1 } else { -1 };
                    }
                }
                _ => {}
            }
        }
        layer
    }
}
impl Preferences {
    pub(super) fn path() -> anyhow::Result<PathBuf> {
        let dirs = directories::ProjectDirs::from("org", "Copperfold", "Copperfold")
            .ok_or_else(|| anyhow::anyhow!("No user configuration directory"))?;
        Ok(dirs.config_dir().join("preferences.json"))
    }
    pub(super) fn load() -> anyhow::Result<Self> {
        Self::load_at(&Self::path()?)
    }
    fn valid_rotation_step(&self) -> Option<eda_model::Angle> {
        let micro = eda_model::Angle::parse_micro(self.rotation_step.trim()).ok()?;
        (micro >= 1000).then(|| eda_model::Angle::from_micro(micro))
    }
    pub(super) fn step(&self) -> eda_model::Angle {
        self.valid_rotation_step().unwrap_or_else(|| 90.into())
    }
    pub(super) fn scene_steps(&self) -> Option<[f64; 2]> {
        self.valid_rotation_step()?;
        let [rotation, mils] = self
            .scene_steps
            .each_ref()
            .map(|v| v.trim().parse::<f64>().unwrap_or_default());
        ((0.0..=360.).contains(&rotation) && rotation > 0. && mils > 0. && mils <= 1e8)
            .then_some([rotation.to_radians(), mils * 0.0254])
    }
    fn load_at(path: &std::path::Path) -> anyhow::Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => {
                let p: Self = serde_json::from_slice(&bytes)?;
                anyhow::ensure!(
                    batch::valid_profiles(&p)
                        && p.new_sheet.valid()
                        && p.sheet_mouse.valid(false)
                        && p.pcb_mouse.valid(true)
                        && p.wheel.valid()
                        && p.scene_steps().is_some(),
                    "Invalid preferences"
                );
                Ok(p)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    pub(super) fn save_checked(&self, expected: &Self) -> anyhow::Result<()> {
        self.save_at(&Self::path()?, expected)
    }
    fn save_at(&self, path: &std::path::Path, expected: &Self) -> anyhow::Result<()> {
        let parent = path.parent().expect("user settings folder");
        std::fs::create_dir_all(parent)?;
        let lock = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(parent.join("preferences.lock"))?;
        lock.try_lock()
            .map_err(|_| anyhow::anyhow!("Preferences busy. Try again."))?;
        anyhow::ensure!(
            self.sheet_mouse.valid(false) && self.pcb_mouse.valid(true),
            "Invalid graphical editing preferences"
        );
        anyhow::ensure!(
            batch::valid_profiles(self),
            "Invalid routing strategy preferences"
        );
        let current = Self::load_at(path)?;
        anyhow::ensure!(
            expected == &current,
            "Preferences changed. Cancel and reopen Preferences."
        );
        if self.recovery != current.recovery {
            self.recovery.validate()?;
        }
        self.templates.validate_change(&current.templates)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        #[cfg(unix)]
        std::fs::File::open(parent)?.sync_all()?;
        if self.recovery != current.recovery {
            RECOVERY_CHANGED.store(true, std::sync::atomic::Ordering::Release);
        }
        Ok(())
    }
}

pub(super) mod navigation;
use navigation::{NavigationState, band};
impl Preferences {
    fn graphical_controls(
        &mut self,
        ui: &mut egui::Ui,
        pcb: bool,
        primitives: &mut Option<gestures::PrimitiveList>,
    ) {
        ui.columns(2, |cols| {
            let options = if pcb {
                &mut self.pcb_mouse
            } else {
                &mut self.sheet_mouse
            };
            options.pan(&mut cols[1], pcb);
            let ui = &mut cols[0];
            if pcb {
                band(ui, "Editing Options");
                ui.checkbox(&mut self.routing.protect_locked, "Protect Locked Objects")
                    .on_hover_text(
                        "Ignore locked tracks and vias during graphical selection. \
                        Use All Locked to inspect or unlock them.",
                    );
                options.selection(ui, true, primitives);
                ui.checkbox(&mut self.popup_enabled, "Display popup selection dialog");
                ui.checkbox(
                    &mut self.confirm_pcb_memory,
                    "Confirm Selection Memory Clear",
                );
                band(ui, "Other");
                ui.spacing_mut().text_edit_width = 142.;
                ui.label("Rotation Step (°)");
                ui.text_edit_singleline(&mut self.rotation_step);
                for (value, label) in self
                    .scene_steps
                    .iter_mut()
                    .zip(["3D Scene Rotation (°)", "3D Scene Panning (mil)"])
                {
                    ui.label(label);
                    ui.text_edit_singleline(value);
                }
                if self.scene_steps().is_none() {
                    ui.colored_label(
                        Color32::LIGHT_RED,
                        "Enter positive steps up to 360° and 100000000 mil.",
                    );
                }
            } else {
                band(ui, "Options");
                ui.checkbox(&mut self.clipboard_reference, "Clipboard Reference");
                ui.checkbox(&mut self.clipboard_hotspot, "Object’s Electrical Hot Spot");
                ui.checkbox(&mut self.clipboard_template, "Add Template to Clipboard")
                    .on_hover_text(
                        "Copies a standalone SVG with page artwork and selected objects",
                    );
                ui.checkbox(&mut self.always_drag, "Always Drag");
                options.selection(ui, false, primitives);
                ui.checkbox(
                    &mut self.confirm_sch_memory,
                    "Confirm Selection Memory Clear",
                );
                ui.checkbox(&mut self.drag_orthogonal, "Drag Orthogonal");
                ui.checkbox(
                    &mut self.center_pickup,
                    "Always pick up component at center",
                );
                ui.checkbox(
                    &mut self.reset_designators_on_paste,
                    "Reset Parts Designators on Paste",
                );
                let mut show = !self.hide_sheet_colors;
                if ui.checkbox(&mut show, "Show Net Color Override").changed() {
                    self.hide_sheet_colors = !show;
                }
                band(ui, "Generic symbol mode");
                ui.radio_value(&mut self.iec_symbols, false, "ANSI · zigzag resistors");
                ui.radio_value(&mut self.iec_symbols, true, "IEC · rectangular resistors");
                ui.weak(
                    "Applies across schematics. Override individual generics in \
                    Properties under Mode. Imported and custom artwork keep their library style.",
                );
            }
        });
    }
    fn validate_location(&self) -> anyhow::Result<()> {
        let path = std::path::Path::new(&self.document_path);
        if self.document_path.is_empty() {
            return Ok(());
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let writable = {
            use rustix::fs::{Access, access};
            access(path, Access::WRITE_OK | Access::EXEC_OK).is_ok()
        };
        // Windows directory read-only bits control shell customization.
        // The staging operation performs the actual create/access check.
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let writable = true;
        anyhow::ensure!(
            path.is_absolute() && path.is_dir() && path.read_dir().is_ok() && writable,
            "Document Path · Choose an existing writable folder with an absolute path, or clear for default"
        );
        Ok(())
    }
    fn advanced(&mut self, ui: &mut egui::Ui) {
        ui.collapsing("Advanced", |ui| {
            let id = ui.scope_id().with("advanced search");
            let mut q = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
            ui.add(egui::TextEdit::singleline(&mut q).hint_text("Search"));
            ui.label("Change advanced settings with care. Restart Copperfold after applying missing file management changes.");
            let view=id.with("filter");
            let mut filter=ui.data(|d|d.get_temp::<usize>(view)).unwrap_or(0);
            ui.horizontal(|ui|{
                ui.selectable_value(&mut filter,0,"All");
                ui.selectable_value(&mut filter,1,"Modified");
                ui.selectable_value(&mut filter,2,"Open Beta");
                if ui.add_enabled(!self.manager||!self.migration||!self.manage_missing,egui::Button::new("Reset All")).clicked(){
                    self.manager=true;self.migration=true;self.manage_missing=true;
                }
            });
            ui.data_mut(|d|d.insert_temp(view,filter));
            for (key,value,description) in [
                ("WSM.ManageMissingFiles",&mut self.manage_missing,"Manage missing project documents and repair broken file paths"),
                ("System.ConstraintManager",&mut self.manager,"Constraint Manager"),
                ("ConstraintManager.ProjectMigrationWizard",&mut self.migration,"Project Migration Wizard"),
            ]{
                if filter==2 || filter==1 && *value || !format!("{key} {description}").to_lowercase().contains(&q.to_lowercase()){continue}
                ui.horizontal_wrapped(|ui|{
                    ui.checkbox(value,key);
                    ui.small(if *value {"Default · true"}else{"User Set · default true"});
                    if !*value && ui.button("Reset").clicked(){*value=true;}
                });
                ui.small(description);
            }
            if self.manage_missing!=super::manage_missing(){ui.strong("Restart required after applying");}
            ui.data_mut(|d| d.insert_temp(id, q));
        });
    }
    fn locations(&mut self, ui: &mut egui::Ui) {
        band(ui, "Default Locations");
        ui.label("Document Path");
        ui.add(
            egui::TextEdit::singleline(&mut self.document_path).desired_width(ui.available_width()),
        );
        if ui.button("Browse…").clicked()
            && let Some(folder) = rfd::FileDialog::new()
                .set_title("Document Path")
                .pick_folder()
        {
            if let Some(path) = folder.to_str() {
                self.document_path = path.into();
            } else {
                rfd::MessageDialog::new()
                    .set_description("Choose a folder with a UTF-8 path")
                    .show();
            }
        }
        ui.small(format!(
            "Leave blank for {}",
            super::startup::default_parent().display()
        ));
        if let Err(e) = self.validate_location() {
            ui.colored_label(Color32::LIGHT_RED, e.to_string());
        }
    }
}

pub(super) struct StartupPreferences {
    pub templates: templates::Manager,
    page: PreferencePage,
    nav: NavigationState,
    tools: RecoveryTools,
    saved: Preferences,
    draft: Preferences,
    error: Option<Problem>,
}

impl StartupPreferences {
    pub fn load() -> anyhow::Result<Self> {
        let saved = Preferences::load()?;
        let mut nav = NavigationState::default();
        nav.reveal(PreferencePage::Locations);
        Ok(Self {
            templates: Default::default(),
            page: PreferencePage::Locations,
            nav,
            tools: Default::default(),
            draft: saved.clone(),
            saved,
            error: None,
        })
    }
    pub fn closed(&mut self, ctx: &egui::Context) -> bool {
        let problem = self
            .draft
            .problem(&self.saved)
            .or_else(|| self.error.clone());
        let modified = navigation::PAGES
            .iter()
            .copied()
            .filter(|p| self.draft.modified(&self.saved, *p))
            .collect::<Vec<_>>();
        let modal = surface::dialog(ctx, "startup preferences").show(ctx, |ui| {
            self.nav.show(
                ui,
                &mut self.page,
                true,
                |p| modified.contains(&p),
                problem,
                |ui, page| {
                    use PreferencePage::*;
                    match page {
                        General => {
                            band(ui, "Startup");
                            ui.checkbox(&mut self.draft.reopen_group, "Reopen Last Project Group");
                            self.draft.reload_controls(ui);
                            self.draft.advanced(ui);
                        }
                        View => {
                            band(ui, "Documents");
                            ui.checkbox(
                                &mut self.draft.restore_documents,
                                "Restore open documents",
                            );
                        }
                        Installation => self.draft.installation(ui),
                        Locations => self.draft.locations(ui),
                        Templates => self.templates.controls(
                            ui,
                            &mut self.draft.templates,
                            &self.saved.templates,
                        ),
                        _ => {
                            self.tools
                                .controls(ui, page, &mut self.draft.recovery, None);
                        }
                    }
                },
            )
        });
        if self.nav.exchange(ctx, true, &mut self.draft, &self.saved) {
            return false;
        }
        let action = &modal.inner;
        if let Some(scope) = action.restore {
            self.draft.restore(scope, true);
            self.error = None;
        }
        if action.apply || action.ok {
            if let Some(problem) = self.draft.problem(&self.saved) {
                self.nav.reveal(problem.0);
                self.page = problem.0;
                return false;
            }
            if let Err(e) = self.draft.save_checked(&self.saved) {
                self.error = Some((self.draft.error_page(&self.saved, self.page), e.to_string()));
                return false;
            }
            self.saved = self.draft.clone();
            self.error = None;
        }
        self.templates.edit.is_some() || action.ok || action.cancel || modal.should_close()
    }
}

type Problem = (PreferencePage, String);

#[derive(Default)]
struct Provider {
    key: String,
    remove: bool,
    status: Option<String>,
}
impl Provider {
    fn pending(&self) -> bool {
        self.remove || !self.key.is_empty()
    }
    fn apply(
        &mut self,
        change: impl FnOnce(Option<&str>) -> anyhow::Result<()>,
    ) -> Result<bool, Problem> {
        if !self.pending() {
            return Ok(false);
        }
        if !self.remove && self.key.trim().is_empty() {
            return Err((
                PreferencePage::Providers,
                "Enter a key or clear the field.".into(),
            ));
        }
        change((!self.remove).then(||self.key.trim())).map_err(|_|(PreferencePage::Providers,"Other preferences applied. Credential change failed. Check the OS credential store and retry Apply.".into()))?;
        *self = Self::default();
        Ok(true)
    }
}

#[derive(Default)]
pub(super) struct PreferencesDialog {
    desktop: layouts::Choice,
    tools: RecoveryTools,
    templates: templates::Manager,
    pub draft: Option<Preferences>,
    page: PreferencePage,
    nav: NavigationState,
    provider: Provider,
    error: Option<Problem>,
    visited: EditorPages,
    primitives: Option<gestures::PrimitiveList>,
}
#[derive(Default)]
struct EditorPages {
    last_schematic: Option<PreferencePage>,
    last_pcb: Option<PreferencePage>,
}
#[derive(Default, PartialEq, Clone, Copy, Hash, Debug)]
enum PreferencePage {
    SchShortcuts,
    PcbShortcuts,
    Wheel,
    Scene,
    Navigation,
    Backup,
    LocalHistory,
    Projects,
    Insight,
    View,
    Transparency,
    Locations,
    Templates,
    #[default]
    General,
    Wiring,
    Routing,
    Graphical,
    Colors,
    Sheet,
    Providers,
    Installation,
    Simulation,
}
impl Preferences {
    fn installation(&mut self, ui: &mut egui::Ui) {
        band(ui, "Automatic checking");
        ui.horizontal(|ui| {
            ui.label("Check frequency");
            egui::ComboBox::from_id_salt("update frequency")
                .selected_text(self.updates.label())
                .show_ui(ui, |ui| {
                    for frequency in crate::update::Frequency::ALL {
                        ui.selectable_value(&mut self.updates, frequency, frequency.label());
                    }
                });
        });
        ui.label(
            "Checks run when Copperfold starts. Help > Check for Updates… is always available.",
        );
    }
    fn problem(&self, saved: &Self) -> Option<Problem> {
        use PreferencePage::*;
        if !self.sheet_mouse.valid(false) {
            Some((Graphical, "Enter positive pan steps in mil or mm.".into()))
        } else if !self.pcb_mouse.valid(true) {
            Some((
                Scene,
                "Use positive speed and steps in mil or mm. Shift Step Size must be at least Step Size."
                    .into(),
            ))
        } else if self.scene_steps().is_none() {
            Some((
                Scene,
                "Enter positive rotation up to 360° and panning up to 100000000 mil.".into(),
            ))
        } else if !self.new_sheet.valid() {
            Some((Sheet, "Adjust margins to leave a drawing area.".into()))
        } else if !self.wheel.valid() {
            Some((Wheel, "Use different modifiers for each action.".into()))
        } else if self.document_path != saved.document_path {
            self.validate_location()
                .err()
                .map(|e| (Locations, e.to_string()))
        } else {
            None
        }
    }
    fn error_page(&self, saved: &Self, current: PreferencePage) -> PreferencePage {
        if self.recovery != saved.recovery && self.recovery.validate().is_err() {
            let mut backup = saved.recovery.clone();
            backup.backup = self.recovery.backup.clone();
            if backup.validate().is_err() {
                PreferencePage::Backup
            } else {
                PreferencePage::LocalHistory
            }
        } else if self.templates.validate_change(&saved.templates).is_err() {
            PreferencePage::Templates
        } else {
            current
        }
    }
}

mod exchange;
mod portable;

impl EditorPages {
    fn remember(&mut self, page: PreferencePage) {
        let category = page.info().0;
        if category == PreferencePage::Wiring.info().0 {
            self.last_schematic = Some(page);
        }
        if category == PreferencePage::Scene.info().0 {
            self.last_pcb = Some(page);
        }
    }
}
impl DesktopApp {
    pub(super) fn open_preferences(&mut self) {
        self.open_page(PreferencePage::General);
    }
    pub(super) fn navigation_preferences(&mut self) {
        self.open_page(PreferencePage::Navigation)
    }
    fn open_page(&mut self, page: PreferencePage) {
        // Another desktop may have applied a template location meanwhile.
        if let Ok(saved) = Preferences::load() {
            self.preferences = saved;
        }
        self.preferences_dialog.templates = Default::default();
        self.preferences_dialog.draft = Some(self.preferences.clone());
        self.preferences_dialog.error = None;

        self.preferences_dialog.provider = Provider::default();
        self.preferences_dialog.page = page;
        self.preferences_dialog.nav = Default::default();
        self.preferences_dialog.nav.reveal(page);
    }
    pub(super) fn open_template_preferences(&mut self) {
        self.open_page(PreferencePage::Templates);
    }
    pub(super) fn open_supplier_preferences(&mut self) {
        self.open_page(PreferencePage::Providers);
    }
    pub(super) fn preferences_window(&mut self, ctx: &egui::Context) {
        let dialog = &mut self.preferences_dialog;
        let Some(draft) = dialog.draft.as_mut() else {
            return;
        };
        let mut edit_sheet = false;
        let key_id = egui::Id::unique("preferences credential draft");

        let problem = draft
            .problem(&self.preferences)
            .or_else(|| dialog.error.clone());
        let provider = dialog.provider.pending();
        let layout = dialog.desktop.pending();
        let modified = navigation::PAGES
            .iter()
            .copied()
            .filter(|p| draft.modified(&self.preferences, *p))
            .collect::<Vec<_>>();
        let controls = |ui: &mut egui::Ui, page: PreferencePage| {
            use PreferencePage::*;
            match page {
                Installation => draft.installation(ui),
                Backup | LocalHistory => {
                    dialog.tools.controls(
                        ui,
                        page,
                        &mut draft.recovery,
                        Some(&self.client.record.manifest_path),
                    );
                }
                Navigation => {
                    draft.highlight.controls(ui);
                    draft.cross.controls(ui, &mut draft.cross_select);
                    ui.checkbox(&mut draft.probe_zoom, "Zoom to probed objects");
                    ui.checkbox(&mut draft.probe_dim, "Dim other objects when probing");
                    ui.add(
                        egui::Slider::new(&mut draft.navigation_dim, 0..=100)
                            .text("Differences dimming %"),
                    );
                }
                Projects => {
                    band(ui, "Projects Panel");
                    ui.label("Single click");
                    for (i, label) in [
                        "Does nothing",
                        "Activates open documents / objects",
                        "Opens and shows documents / object",
                    ]
                    .iter()
                    .enumerate()
                    {
                        ui.radio_value(&mut draft.click_mode, i as u8, *label);
                    }
                    draft.files.controls(ui);
                }
                Insight => {
                    band(ui, "Design Insight");
                    ui.checkbox(&mut draft.previews[0], "Project Insight");
                    ui.checkbox(&mut draft.previews[1], "Document Insight");
                    draft.hints.controls(ui);
                }
                Transparency => {
                    draft.panels.transparency(ui);
                }
                View => {
                    band(ui, "View");
                    ui.checkbox(&mut draft.restore_documents, "Restore open documents");
                    ui.checkbox(
                        &mut draft.last_tab,
                        "Ctrl+Tab switches to the last active document",
                    );
                    ui.checkbox(
                        &mut draft.previous_close,
                        "Close switches to the last active document",
                    );
                    ui.checkbox(&mut draft.middle_close, "Middle click closes document tab");
                    draft.bar.controls(ui);
                    draft.panels.view(ui);
                    if let Err(e) = dialog.desktop.ui(ui, &self.free.docks.layout) {
                        dialog.error = Some((page, format!("{e:#}")))
                    }
                }
                Templates => {
                    dialog.templates.controls(
                        ui,
                        &mut draft.templates,
                        &self.preferences.templates,
                    );
                }
                Locations => {
                    draft.locations(ui);
                }
                Colors => {
                    band(ui, "Schematic Colors");
                    draft.palette.controls(ui);
                }
                Simulation => {
                    band(ui, "Simulation · General");
                    ui.checkbox(&mut draft.generate_symbol,"Always Generate Model Symbol for Manufacturer Part Search Panel Using Simulation Model Description");
                    self.simulation
                        .library
                        .preferences(ui, &mut draft.libraries);
                }
                Providers => {
                    band(ui, "Mouser Electronics");
                    let status =
                        dialog.provider.status.get_or_insert_with(
                            || match mouser_key::configured() {
                                Ok(true) => "Search API key saved".into(),
                                Ok(false) => "No Search API key saved".into(),
                                Err(_) => "Credential store unavailable".into(),
                            },
                        );
                    ui.label(status.as_str());
                    ui.add_enabled(
                        !dialog.provider.remove,
                        egui::TextEdit::singleline(&mut dialog.provider.key)
                            .id(key_id)
                            .password(true)
                            .hint_text("Enter a new or replacement key"),
                    );
                    ui.label("Leave blank to keep your saved key. Apply or OK saves changes to your OS credential store.");
                    ui.checkbox(&mut dialog.provider.remove, "Remove saved key");
                    ui.hyperlink_to(
                        "Request a Mouser Search API key",
                        "https://www.mouser.com/en/api-search/",
                    );
                }
                Sheet => {
                    band(ui, "Default sheet");
                    ui.label("Used for new desktop projects.");
                    draft.new_sheet.controls(ui);
                    ui.separator();
                    if ui
                        .add_enabled(
                            draft.new_sheet.valid()
                                && draft.wheel.valid()
                                && draft.scene_steps().is_some(),
                            egui::Button::new(
                                if *draft == self.preferences && !provider && !layout {
                                    "Edit current sheet…"
                                } else {
                                    "Save defaults and edit current sheet…"
                                },
                            ),
                        )
                        .on_hover_text("Open the schematic’s Document Options")
                        .clicked()
                    {
                        edit_sheet = true;
                    }
                }
                Graphical | Scene => {
                    draft.graphical_controls(ui, page == Scene, &mut dialog.primitives)
                }
                SchShortcuts | PcbShortcuts => {
                    band(ui, "General shortcuts");
                    ui.label("Edit assignments in View → Toolbars → Customize.");
                    let editor = if page == SchShortcuts {
                        shortcuts::Editor::Sch
                    } else {
                        shortcuts::Editor::Pcb
                    };
                    for a in editor.table(draft).ids(editor) {
                        let label = editor.table(draft).label(a);
                        ui.horizontal(|ui| {
                            let info = editor.table(draft).info(a);
                            info.image.preview(ui);
                            ui.label(info.title());
                            if label.is_empty() {
                                ui.weak("Unbound");
                            } else {
                                ui.strong(label);
                            }
                        });
                    }
                }
                Routing => {
                    band(ui, "Interactive Routing");
                    ui.checkbox(&mut draft.routing.pickup, "Pickup From Existing Routes");
                    ui.checkbox(
                        &mut draft.routing.terminate,
                        "Automatically Terminate Routing",
                    );
                    ui.checkbox(&mut draft.pin_swapping, "Pin Swapping");
                }
                Wiring => {
                    band(ui, "Cross References");
                    automatic_refs::format(ui, &mut draft.references);
                    band(ui, "Schematic wiring");
                    ui.checkbox(&mut draft.optimize_wires, "Optimize Wires & Buses");
                    ui.add_enabled(
                        draft.optimize_wires,
                        egui::Checkbox::new(
                            &mut draft.components_cut_wires,
                            "Components Cut Wires",
                        ),
                    );
                    draft.wiring.controls(ui);
                }
                General => {
                    band(ui, "Startup");
                    ui.checkbox(&mut draft.reopen_group, "Reopen Last Project Group");
                    band(ui, "General");
                    ui.checkbox(&mut draft.numeric_unit_suffix, "Numeric part suffix (U1:1)");
                    ui.checkbox(&mut draft.directional_selection, "Use Left/Right Selection");
                    draft.reload_controls(ui);
                    draft.advanced(ui);
                }
                Wheel => {
                    band(ui, "Mouse Wheel Configuration");
                    draft.wheel.controls(ui);
                }
            }
        };
        let response = surface::dialog(ctx, "preferences").show(ctx, |ui| {
            dialog.nav.show(
                ui,
                &mut dialog.page,
                false,
                |p| {
                    modified.contains(&p)
                        || (p == PreferencePage::Providers && provider)
                        || (p == PreferencePage::View && layout)
                },
                problem,
                controls,
            )
        });
        if let Some(list) = &mut dialog.primitives {
            if list.show(ctx, draft) {
                dialog.primitives = None;
            }
            return;
        }
        if dialog.nav.exchange(ctx, false, draft, &self.preferences) {
            return;
        }
        if dialog.nav.branch.is_none() {
            dialog.visited.remember(dialog.page);
        }
        let old_format = self.preferences.references;
        let action = &response.inner;
        if let Some(scope) = action.restore {
            draft.restore(scope, false);
            if dialog
                .error
                .as_ref()
                .is_some_and(|(page, _)| scope.includes(*page))
            {
                dialog.error = None;
            }
        }
        if action.apply || action.ok || edit_sheet {
            if let Some((p, _)) = draft.problem(&self.preferences) {
                dialog.page = p;
                dialog.nav.reveal(p);
                return;
            }
            if *draft != self.preferences {
                if let Err(e) = draft.save_checked(&self.preferences) {
                    dialog.error = Some((
                        draft.error_page(&self.preferences, dialog.page),
                        e.to_string(),
                    ));
                    return;
                }
                self.pickup_width = draft.routing.pickup;
                self.preferences = draft.clone();
            }
            dialog.error = None;
            if let Err(e) = dialog.desktop.apply(&mut self.free.docks) {
                dialog.error = Some((
                    PreferencePage::View,
                    format!("Preferences saved. Desktop layout failed: {e:#}"),
                ));
                return;
            }
            match dialog.provider.apply(mouser_key::change) {
                Ok(true) => {
                    ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(key_id));
                    self.sourcing.mouser_key_changed();
                    self.manufacturer.mouser_key_changed()
                }
                Ok(false) => {}
                Err(problem) => {
                    dialog.error = Some(problem);
                    return;
                }
            }
        }
        let edit = dialog.templates.edit.take();
        if action.ok || edit.is_some() || action.cancel || edit_sheet || response.should_close() {
            dialog.desktop = Default::default();
            ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(key_id));
            dialog.draft = None;
            dialog.provider = Default::default();
        }
        if old_format != self.preferences.references
            && let Some(s) = &self.state
        {
            let mut settings = eda_engine::cross_references::Settings::read(&s.manifest);
            if settings.automatic && settings.inherit {
                settings.format = self.preferences.references;
                self.execute(Command::SetProjectOptions {
                    references: Some(settings),
                    automatic: None,
                    buses: None,
                    net_colors: None,
                    parameters: None,
                    modes: Default::default(),
                });
            }
        }
        if let Some(p) = edit {
            self.template_edit = Some(p);
        }
        if edit_sheet {
            if !self.tab.is_schematic() {
                self.select_tab(Tab::Schematic);
            }
            self.show_sheet_options();
        }
    }
    pub(super) fn show_sheet_options(&mut self) {
        self.selection.replace(None);
        self.tool = Tool::Select;
        self.path.clear();
        self.placement_paused = false;
        self.reveal(PanelTab::Properties);
    }
}

pub(super) fn preferences_button(ui: &mut egui::Ui) -> egui::Response {
    let r = ui.small_button("       Preferences…");
    let center = Pos2::new(r.rect.left() + 9., r.rect.center().y);
    let stroke = Stroke::new(1.4, ui.visuals().text_color());
    ui.painter().circle_stroke(center, 4., stroke);
    for i in 0..8 {
        let axis = Vec2::angled(i as f32 * std::f32::consts::TAU / 8.);
        ui.painter()
            .line_segment([center + axis * 3.8, center + axis * 6.], stroke);
    }
    r
}

static RECOVERY_CHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) fn recovery_changed() -> bool {
    RECOVERY_CHANGED.swap(false, std::sync::atomic::Ordering::AcqRel)
}

#[derive(Default)]
struct RecoveryTools {
    loading: Option<std::thread::JoinHandle<anyhow::Result<CopyList>>>,
    slots: Vec<(eda_format::recovery::Slot, String)>,
    report: String,
}
type CopyList = (Vec<(eda_format::recovery::Slot, String)>, Vec<String>);
fn copy_details(slot: &eda_format::recovery::Slot) -> String {
    if slot.project.is_some() {
        let mut lines = vec![String::from(
            "Other project files at backup time. Presence alone does not establish compatibility. Open a complete project copy to check references.",
        )];
        for path in &slot.companions {
            let state = match path.symlink_metadata() {
                Ok(m) if m.is_file() => match std::fs::File::open(path) {
                    Ok(_) => "Readable".to_string(),
                    Err(e) => format!("Unavailable ({e})"),
                },
                Ok(_) => "Unavailable".into(),
                Err(e) => format!("Unavailable ({e})"),
            };
            lines.push(format!("{state} · {}", path.display()));
        }
        return lines.join("\n");
    }
    if slot
        .original
        .extension()
        .is_some_and(|ext| eda_format::native::SHEET.matches(ext))
    {
        let embedded = slot
            .read()
            .ok()
            .and_then(|b| eda_format::cfb::read_bytes(&b).ok())
            .is_some_and(|d| {
                d.extra_streams
                    .contains_key(eda_engine::free_symbols::STREAM)
            });
        if embedded {
            return "Cached symbols present. Source libraries are separate and may be required for updates.".into();
        }
        return "No cached symbols. Components may require the original source libraries, which are not included.".into();
    }
    "Single free document. Linked libraries and models may be required separately.".into()
}
fn list_copies() -> anyhow::Result<CopyList> {
    let (slots, issues) = eda_format::recovery::catalog_report()?;
    let details = slots
        .into_iter()
        .map(|slot| {
            let info = copy_details(&slot);
            (slot, info)
        })
        .collect();
    Ok((details, issues))
}
impl RecoveryTools {
    fn count(ui: &mut egui::Ui, n: &mut u8) {
        if ui.add_enabled(*n > 1, egui::Button::new("−")).clicked() {
            *n -= 1;
        }
        ui.add(egui::DragValue::new(n).range(1..=10));
        if ui.add_enabled(*n < 10, egui::Button::new("+")).clicked() {
            *n += 1;
        }
    }

    fn controls(
        &mut self,
        ui: &mut egui::Ui,
        page: PreferencePage,
        p: &mut eda_format::recovery::Policy,
        manifest: Option<&std::path::Path>,
    ) -> bool {
        let choose = |ui: &mut egui::Ui, path: &mut String, resolved: anyhow::Result<PathBuf>| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(path).desired_width(170.));
                if ui.button("Browse…").clicked()
                    && let Some(dir) = rfd::FileDialog::new().pick_folder()
                    && let Some(s) = dir.to_str()
                {
                    *path = s.into();
                }
            });
            if let Ok(dir) = resolved {
                ui.small(dir.display().to_string());
            }
        };
        match page {
            PreferencePage::Backup => {
                band(ui, "Backup");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut p.backup.enabled, "Auto save every");
                    if ui
                        .add_enabled(
                            p.backup.enabled && p.backup.minutes > 1,
                            egui::Button::new("−"),
                        )
                        .clicked()
                    {
                        p.backup.minutes -= 1;
                    }
                    ui.add_enabled(
                        p.backup.enabled,
                        egui::DragValue::new(&mut p.backup.minutes)
                            .range(1..=u32::MAX)
                            .suffix(" minutes"),
                    );
                    if ui
                        .add_enabled(
                            p.backup.enabled && p.backup.minutes < u32::MAX,
                            egui::Button::new("+"),
                        )
                        .clicked()
                    {
                        p.backup.minutes += 1;
                    }
                });
                let resolved = p.recovery();
                ui.add_enabled_ui(p.backup.enabled, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Versions per file");
                        Self::count(ui, &mut p.backup.versions);
                    });
                    ui.label("Path");
                    choose(ui, &mut p.backup.path, resolved);
                });
                ui.small("Only committed changes are backed up. Finish text edits and placement first. Each session has its own slots.");
                if ui
                    .add_enabled(
                        self.loading.is_none(),
                        egui::Button::new("Show recovery copies"),
                    )
                    .clicked()
                {
                    self.loading = Some(std::thread::spawn(list_copies));
                    self.report = "Checking recovery files…".into();
                }
                if self.loading.as_ref().is_some_and(|job| job.is_finished()) {
                    match self.loading.take().unwrap().join() {
                        Ok(Ok((slots, issues))) => {
                            self.report = format!(
                                "{} copies. Extract to a new file, then use File → Open.\n{}",
                                slots.len(),
                                issues.join("\n")
                            );
                            self.slots = slots;
                        }
                        Ok(Err(e)) => {
                            self.report = format!("Could not inspect recovery copies: {e:#}")
                        }
                        Err(_) => self.report = "Recovery inspection interrupted".into(),
                    }
                }
                if self.loading.is_some() {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
                ui.label(&self.report);
                for (slot, details) in &self.slots {
                    ui.separator();
                    ui.label(format!(
                        "{} · revision {} · {}",
                        slot.original.display(),
                        slot.revision,
                        project_picker::local_date(
                            std::time::UNIX_EPOCH + std::time::Duration::from_nanos(slot.time)
                        )
                        .unwrap_or_default()
                    ));
                    ui.small(slot.path.display().to_string());
                    ui.small(details);
                    if ui.button("Extract copy…").clicked()
                        && let Some(dest) = rfd::FileDialog::new()
                            .set_file_name(
                                slot.original
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy(),
                            )
                            .save_file()
                    {
                        self.report = match slot.extract(&dest) {
                            Ok(()) => format!("Use File → Open on {}", dest.display()),
                            Err(e) => format!("Cannot extract: {e:#}"),
                        };
                    }
                }
            }
            PreferencePage::LocalHistory => {
                band(ui, "Local History");
                ui.horizontal(|ui| {
                    ui.label("Keep file history for");
                    Self::count(ui, &mut p.history.days);
                    ui.label("days");
                });
                ui.checkbox(
                    &mut p.history.autosaves,
                    "Add autosaved documents to history",
                );
                ui.checkbox(&mut p.history.global, "Use global repository");
                let resolved = p.repository();
                ui.add_enabled_ui(p.history.global, |ui| {
                    choose(ui, &mut p.history.path, resolved)
                });
                ui.small("Keep at least ten ordinary versions and all labels. Native archives retain 30 days. Repository changes affect future saves only. Earlier versions stay at their existing locations.");
                if let Some(project) = manifest
                    && ui.button("Inspect private history").clicked()
                {
                    self.report = eda_format::history::audit(project)
                        .unwrap_or_else(|e| format!("Inspection incomplete: {e:#}"));
                }
                ui.label(&self.report);
            }
            _ => return false,
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn batch_profiles_preserve_malformed_preferences() -> anyhow::Result<()> {
        use eda_engine::planning::batch::{Request, Strategy};
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("preferences.json");
        let old = Preferences::load_at(&path)?;
        let mut draft = old.clone();
        let profile = Request {
            strategy: Strategy::GloballyOptimizedMain,
            via_miser: true,
            strict_orthogonal: true,
            description: "Example".into(),
            ..Default::default()
        };
        draft
            .routing_strategies
            .insert("Example".into(), profile.clone());
        draft.save_at(&path, &old)?;
        assert_eq!(Preferences::load_at(&path)?, draft);
        for key in ["Via Miser", "default", "EXAMPLE"] {
            let mut invalid = draft.clone();
            invalid
                .routing_strategies
                .insert(key.into(), profile.clone());
            assert!(invalid.save_at(&path, &draft).is_err());
        }
        for text in [
            r#"{"routing_strategies":{"A":{},"A":{}}}"#,
            r#"{"routing_strategies":{"A":{"max_nodes":0}}}"#,
            r#"{"routing_strategies":{"A":{"layers":["top_copper"]}}}"#,
            "{",
        ] {
            std::fs::write(&path, text)?;
            assert!(Preferences::load_at(&path).is_err());
            assert!(draft.save_at(&path, &old).is_err());
            assert_eq!(std::fs::read_to_string(&path)?, text);
        }
        Ok(())
    }
    #[test]
    fn graph_paper_legacy_apply_and_cancel() -> anyhow::Result<()> {
        use wire_settings::GridStyle;
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("preferences.json");
        std::fs::write(&path, r#"{"wiring":{"visible_um":1000,"dots":false}}"#)?;
        let saved = Preferences::load_at(&path)?;
        assert_eq!(saved.wiring.grid_style, GridStyle::Lines);
        let mut dialog = PreferencesDialog {
            draft: Some(saved.clone()),
            ..Default::default()
        };
        let draft = dialog.draft.as_mut().unwrap();
        draft.wiring.grid_style = GridStyle::Dots;
        assert_eq!(Preferences::load_at(&path)?, saved);
        draft.save_at(&path, &saved)?;
        draft.restore_page(PreferencePage::Wiring);
        assert_eq!(draft.wiring.grid_style, GridStyle::Lines);
        drop(dialog);
        let applied = Preferences::load_at(&path)?;
        assert_eq!(applied.wiring.grid_style, GridStyle::Dots);
        assert_eq!(applied.wiring.visible_um, 1000);
        assert!(!applied.wiring.dots);
        Ok(())
    }

    #[test]
    fn concurrent_settings_and_failed_writes_preserve_last_apply() -> anyhow::Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("preferences.json");
        let old = Preferences::load_at(&path)?;
        let mut draft = old.clone();
        draft.new_sheet.style.title = "Applied".into();
        draft.new_sheet.style.columns = 29;
        draft.save_at(&path, &old)?;
        let mut stale = old.clone();
        stale
            .route_favorites
            .push(["0.3".into(), "0.6".into(), "0.2".into()]);
        assert!(stale.save_at(&path, &old).is_err());
        assert_eq!(Preferences::load_at(&path)?.new_sheet.style.columns, 29);
        let lock = std::fs::File::options()
            .write(true)
            .open(tmp.path().join("preferences.lock"))?;
        lock.try_lock()?;
        assert!(old.save_at(&path, &draft).is_err());
        assert_eq!(Preferences::load_at(&path)?, draft);
        Ok(())
    }

    #[test]
    fn parameter_project_location_is_optional_and_never_creates_directories() {
        let mut p: Preferences = serde_json::from_str("{}").unwrap();
        assert!(p.document_path.is_empty() && p.validate_location().is_ok());
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("missing");
        p.document_path = missing.display().to_string();
        assert!(p.validate_location().is_err() && !missing.exists());
        std::fs::write(&missing, b"x").unwrap();
        assert!(p.validate_location().is_err());
        p.document_path = tmp.path().display().to_string();
        p.validate_location().unwrap();
        assert_eq!(
            serde_json::from_value::<Preferences>(serde_json::to_value(&p).unwrap()).unwrap(),
            p
        );
    }
    #[test]
    fn wheel_bindings_preserve_zoom_anchor_and_separate_pan_from_layer_changes() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.));
        let pos = Pos2::new(250., 200.);
        let start = Camera {
            center: Vec2::new(30., 15.),
            vertical: -1.,
            scale: 5.,
        };
        let wheel = |m| egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: Vec2::new(0., 1.),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: m,
        };
        let bindings = WheelBindings::default();
        let mut camera = start;
        assert_eq!(
            bindings.navigate(&mut camera, rect, pos, &[wheel(egui::Modifiers::NONE)]),
            0
        );
        assert_eq!(camera.scale, start.scale);
        assert_eq!(camera.center.x, start.center.x);
        assert_ne!(camera.center.y, start.center.y);
        camera = start;
        bindings.navigate(&mut camera, rect, pos, &[wheel(egui::Modifiers::SHIFT)]);
        assert_ne!(camera.center.x, start.center.x);
        assert_eq!(camera.center.y, start.center.y);
        camera = start;
        bindings.navigate(&mut camera, rect, pos, &[wheel(egui::Modifiers::CTRL)]);
        assert!(camera.scale > start.scale);
        assert!(
            (View {
                pcb_origin: None,
                rect,
                camera
            }
            .world_mm(pos)
                - View {
                    pcb_origin: None,
                    rect,
                    camera: start
                }
                .world_mm(pos))
            .length()
                < 0.001
        );
        let mut reverse = wheel(egui::Modifiers::CTRL | egui::Modifiers::SHIFT);
        if let egui::Event::MouseWheel { delta, .. } = &mut reverse {
            delta.y = -1.;
        }
        assert_eq!(bindings.navigate(&mut camera, rect, pos, &[reverse]), -1);
        assert_eq!(
            bindings.navigate(
                &mut camera,
                rect,
                pos,
                &[wheel(egui::Modifiers::CTRL | egui::Modifiers::SHIFT)]
            ),
            1
        );
    }
}

#[test]
fn navigation_preferences_survive_restart_and_upgrade() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("preferences.json");
    std::fs::write(&path, b"{}").unwrap();
    let mut saved = Preferences::load_at(&path).unwrap();
    assert!(saved.click_mode == 1 && saved.previous_close && saved.middle_close && !saved.last_tab);
    for mode in [0, 2, 1] {
        let mut applied = saved.clone();
        applied.click_mode = mode;
        applied.previous_close = !saved.previous_close;
        applied.middle_close = !saved.middle_close;
        applied.last_tab = !saved.last_tab;
        applied.save_at(&path, &saved).unwrap();
        assert_eq!(Preferences::load_at(&path).unwrap(), applied);
        saved = applied;
    }
}

#[test]
fn restore_navigation_defaults_is_scoped_to_the_current_page() {
    let changed = Preferences {
        click_mode: 2,
        last_tab: true,
        previous_close: false,
        middle_close: false,
        manager: false,
        document_path: "My Projects".into(),
        ..Default::default()
    };
    let mut projects = changed.clone();
    projects.restore_page(PreferencePage::Projects);
    assert_eq!(
        projects,
        Preferences {
            click_mode: 1,
            ..changed.clone()
        }
    );
    let mut view = changed.clone();
    view.restore_page(PreferencePage::View);
    assert_eq!(
        view,
        Preferences {
            last_tab: false,
            previous_close: true,
            middle_close: true,
            ..changed
        }
    );
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct PanelSettings {
    pub autosave: bool,
    pub delay: u16,
    pub hide_delay: u16,
    pub speed: u16,
    pub animate: bool,
    pub disable_fractal: bool,
    pub hide: bool,
    pub fade: bool,
    pub proximity: bool,
    pub near: u16,
    pub far: u16,
    pub distance: u16,
}
impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            autosave: true,
            delay: 200,
            hide_delay: 300,
            speed: 120,
            animate: true,
            disable_fractal: false,
            hide: false,
            fade: false,
            proximity: true,
            near: 90,
            far: 40,
            distance: 140,
        }
    }
}
impl PanelSettings {
    fn view(&mut self, ui: &mut egui::Ui) {
        ui.strong("Panels");
        ui.checkbox(&mut self.disable_fractal, "UI.DisableFractalMode");
        ui.checkbox(&mut self.hide, "Hide floating panels when inactive");
        ui.add(egui::Slider::new(&mut self.delay, 0..=2000).text("Popup delay (ms)"));
        ui.add(egui::Slider::new(&mut self.hide_delay, 0..=2000).text("Hide delay (ms)"));
        ui.checkbox(&mut self.animate, "Animate popups");
        ui.add(egui::Slider::new(&mut self.speed, 10..=1000).text("Animation time (ms)"));
        ui.strong("Desktop");
        ui.checkbox(&mut self.autosave, "Autosave desktop");
    }
    fn transparency(&mut self, ui: &mut egui::Ui) {
        band(ui, "Transparency");
        ui.checkbox(
            &mut self.fade,
            "Fade floating panels during interactive commands",
        );
        ui.add(egui::Slider::new(&mut self.far, 1..=100).text("Transparency %"));
        ui.checkbox(&mut self.proximity, "Increase transparency near pointer");
        ui.add(egui::Slider::new(&mut self.near, 1..=100).text("Close transparency %"));
        ui.add(egui::Slider::new(&mut self.distance, 1..=600).text("Distance (points)"));
    }
}

#[test]
fn scene_steps_survive_restart_and_reject_invalid_input() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("preferences.json");
    let original = Preferences::load_at(&path).unwrap();
    assert_eq!(original.scene_steps().unwrap(), [30f64.to_radians(), 12.7]);
    let mut draft = original.clone();
    for i in 0..2 {
        for bad in ["0", "-1", "NaN", "inf", ""] {
            draft.scene_steps[i] = bad.into();
            assert!(draft.scene_steps().is_none());
        }
        draft.restore_page(PreferencePage::Scene);
    }
    for bad in [
        "1e-500",
        "37.0000000000000001",
        "360.000000000000001",
        "-22.375",
    ] {
        draft.rotation_step = bad.into();
        assert!(draft.scene_steps().is_none());
    }
    draft.rotation_step = "22.375001".into();
    assert_eq!(draft.step().micro(), 22_375_001);
    draft.scene_steps = ["22.5".into(), "1000".into()];
    draft.save_at(&path, &original).unwrap();
    assert_eq!(
        Preferences::load_at(&path).unwrap().scene_steps().unwrap(),
        [22.5f64.to_radians(), 25.4]
    );
}

impl DesktopApp {
    pub(super) fn editor_preferences(&mut self) {
        self.open_page(if self.tab == Tab::Pcb {
            self.preferences_dialog
                .visited
                .last_pcb
                .unwrap_or(PreferencePage::Scene)
        } else {
            self.preferences_dialog
                .visited
                .last_schematic
                .unwrap_or(PreferencePage::Wiring)
        });
        self.status = "Preferences".into();
    }
}

#[test]
fn s5_manufacturer_preference_persists() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("preferences.json");
    let saved = Preferences::load_at(&path)?;
    assert!(!saved.generate_symbol);
    let mut applied = saved.clone();
    applied.generate_symbol = true;
    applied.save_at(&path, &saved)?;
    assert!(Preferences::load_at(&path)?.generate_symbol);
    saved.save_at(&path, &applied)?;
    assert!(!Preferences::load_at(&path)?.generate_symbol);
    Ok(())
}

#[test]
fn reload_preferences_keep_dependent_choice_and_reset_with_general() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("preferences.json");
    std::fs::write(&path, b"{}")?;
    let original = Preferences::load_at(&path)?;
    assert_eq!(original.reload, Reload::Ask);
    assert!(original.modified_only);
    let mut draft = original.clone();
    draft.modified_only = false;
    draft.reload = Reload::Always;
    assert!(draft.modified(&original, PreferencePage::General));
    draft.save_at(&path, &original)?;
    draft = Preferences::load_at(&path)?;
    assert!(!draft.modified_only);
    assert_eq!(draft.reload, Reload::Always);
    draft.restore_page(PreferencePage::View);
    assert_eq!(draft.reload, Reload::Always);
    draft.restore_page(PreferencePage::General);
    assert_eq!(draft, original);
    Ok(())
}
