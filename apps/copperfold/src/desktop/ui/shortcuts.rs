//! Editor-local general shortcuts. Gesture keys and sequential menu accelerators
//! deliberately remain with their respective tools.
use super::*;
use active_bar::Icon;
use egui::{Key, Modifiers};
use preferences::Preferences;
use serde::{Deserialize, Serialize};
mod bars;
mod menus;
pub(super) use bars::Fixed;
use bars::*;
pub(super) use menus::{access, submenu};
mod customize;
pub(super) use customize::Customization;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub(super) enum Action {
    FindSimilar,
    ClearFilter,
    CrossProbe,
    CrossSelect,
    AutoReposition,
    Part,
    Wire,
    Junction,
    NetLabel,
    Route,
    Unroute,
    ConnectedCopper,
    Custom(u32),
}
use Action::*;

pub(super) struct Definition {
    pub category: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub icon: Icon,
    pub default: Option<&'static str>,
}

impl Action {
    pub fn definition(self) -> Definition {
        let (category, title, description, icon, default) = match self {
            Custom(_) => ("Custom", "Custom", "", Icon::Pointer, None),
            FindSimilar => (
                "Edit",
                "Find Similar Objects",
                "Pick a reference and match its properties",
                Icon::Selection,
                Some("Shift+F"),
            ),
            ClearFilter => (
                "Edit",
                "Clear Filter",
                "Remove the active object filter",
                Icon::Filter,
                Some("Shift+C"),
            ),
            CrossProbe => (
                "Tools",
                "Cross Probe",
                "Locate a pin or pad in the other editor",
                Icon::Probe,
                None,
            ),
            AutoReposition => (
                "Tools",
                "Reposition selected component in PCB",
                "Toggle automatic placement during cross-selection",
                Icon::Connection,
                Some("Ctrl+Shift+Y"),
            ),
            CrossSelect => (
                "Tools",
                "Cross Select Mode",
                "Toggle selection across editors",
                Icon::Connection,
                Some("Ctrl+Shift+X"),
            ),
            Part => (
                "Place",
                "Part",
                "Choose a component to place",
                Icon::Part,
                None,
            ),
            Wire => (
                "Place",
                "Wire",
                "Place a wire on the schematic",
                Icon::Wire,
                Some("Ctrl+W"),
            ),
            Junction => (
                "Place",
                "Manual Junction",
                "Place a junction on the schematic",
                Icon::Junction,
                None,
            ),
            NetLabel => (
                "Place",
                "Net Label",
                "Name a net on the schematic",
                Icon::Label,
                None,
            ),
            Route => (
                "Route",
                "Interactive Routing",
                "Route copper interactively",
                Icon::Route,
                Some("Ctrl+W"),
            ),
            Unroute => (
                "Route",
                "Un-Route Net",
                "Pick a net to remove routing",
                Icon::Remove,
                None,
            ),
            ConnectedCopper => (
                "Edit",
                "Connected Copper",
                "Select connected copper",
                Icon::Connection,
                Some("Ctrl+H"),
            ),
        };
        Definition {
            category,
            title,
            description,
            icon,
            default,
        }
    }
    fn defaults(self) -> Slots {
        [self.definition().default.map(String::from), None]
    }
    pub fn preview(self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(21.), Sense::hover());
        active_bar::paint_icon(
            ui.painter(),
            rect,
            self.definition().icon,
            ui.visuals().text_color(),
        );
    }
    pub fn glyph(self) -> egui::Atom<'static> {
        let icon = self.definition().icon;
        egui::Atom::paint(Vec2::splat(21.), move |ui, args| {
            active_bar::paint_icon(ui.painter(), args.rect, icon, args.fallback_text_color);
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Editor {
    Sch,
    Pcb,
}
impl Editor {
    pub fn actions(self) -> &'static [Action] {
        match self {
            Self::Sch => &[
                Part,
                Wire,
                Junction,
                NetLabel,
                FindSimilar,
                ClearFilter,
                CrossProbe,
                CrossSelect,
                AutoReposition,
            ],
            Self::Pcb => &[
                Route,
                Unroute,
                ConnectedCopper,
                FindSimilar,
                ClearFilter,
                CrossProbe,
                CrossSelect,
                AutoReposition,
            ],
        }
    }
    pub fn table(self, p: &Preferences) -> &Bindings {
        match self {
            Self::Sch => &p.schematic_shortcuts,
            Self::Pcb => &p.pcb_shortcuts,
        }
    }
    fn table_mut(self, p: &mut Preferences) -> &mut Bindings {
        match self {
            Self::Sch => &mut p.schematic_shortcuts,
            Self::Pcb => &mut p.pcb_shortcuts,
        }
    }
    // Explicit allow-list shared by capture, chooser and persisted input.
    // Keep Ctrl literal on macOS. Egui also produces Command on Ctrl on other platforms.
    fn chord(self, k: Key, m: Modifiers) -> Result<String, &'static str> {
        use Key::*;
        if m.alt || m.mac_cmd || (m.command && !m.ctrl) {
            return Err("Alt and system modifiers are reserved.");
        }
        if !matches!(
            k,
            F6 | F7
                | F8
                | F10
                | F13
                | F14
                | F15
                | F16
                | F17
                | F18
                | F19
                | F20
                | F21
                | F22
                | F23
                | F24
        ) && (!(m.ctrl || m.shift) || !matches!(k.name().as_bytes(), [b'A'..=b'Z']))
        {
            return Err("Reserved key. Use a modified letter or a listed function key.");
        }
        if m.ctrl && matches!(k, A | C | O | P | Q | S | V | Z)
            || m.ctrl && !m.shift && matches!(k, X | Y)
        {
            return Err("Reserved for files, the clipboard or editing.");
        }
        if m.ctrl && m.shift && matches!(k, L | R | T | B | H | V | D | G) {
            return Err("Reserved for alignment, grids or gloss.");
        }
        if match self {
            Self::Sch => (m.ctrl && matches!(k, R | F | H)) || (m.shift && matches!(k, G | E | P)),
            Self::Pcb => {
                (m.ctrl && matches!(k, D | L | M | F))
                    || (m.shift && matches!(k, A | R | S | V | Z | Q | G | L | N | P))
            }
        } {
            return Err("Reserved for a fixed editor command.");
        }
        Ok(format!(
            "{}{}{}",
            if m.ctrl { "Ctrl+" } else { "" },
            if m.shift { "Shift+" } else { "" },
            k.name()
        ))
    }
    fn choices(self) -> impl Iterator<Item = String> {
        [
            Modifiers::NONE,
            Modifiers::CTRL,
            Modifiers::SHIFT,
            Modifiers::CTRL | Modifiers::SHIFT,
        ]
        .into_iter()
        .flat_map(move |m| Key::ALL.iter().filter_map(move |&k| self.chord(k, m).ok()))
    }
    fn owner(self, t: &Bindings, chord: &str) -> Option<Action> {
        t.ids(self)
            .find(|&a| t.slots(a).iter().flatten().any(|s| s == chord))
    }
    pub fn validate(self, t: Bindings) -> Result<Bindings, String> {
        let mut seen = HashSet::new();
        let mut used = HashSet::new();
        for row in &t.rows {
            if !t.ids(self).any(|a| a == row.action) || !seen.insert(row.action) {
                return Err(format!(
                    "Unexpected or repeated shortcut command {:?}",
                    row.action
                ));
            }
        }
        for a in t.ids(self) {
            for key in t.slots(a).into_iter().flatten() {
                if !self.choices().any(|c| c == key) || !used.insert(key.clone()) {
                    return Err(format!("Reserved or duplicate shortcut {key}"));
                }
            }
        }
        t.validate_resources(self, &mut used)?;
        Ok(t)
    }
}

type Slots = [Option<String>; 2];
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    action: Action,
    slots: Slots,
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Stored", into = "Stored")]
pub(super) struct Bindings {
    rows: Vec<Binding>,
    resources: Resources,
}
#[derive(Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Stored {
    Legacy(Vec<Binding>),
    Current {
        rows: Vec<Binding>,
        resources: Resources,
    },
}
impl From<Stored> for Bindings {
    fn from(value: Stored) -> Self {
        match value {
            Stored::Legacy(rows) => Self {
                rows,
                ..Default::default()
            },
            Stored::Current { rows, resources } => Self { rows, resources },
        }
    }
}
impl From<Bindings> for Stored {
    fn from(t: Bindings) -> Self {
        if t.resources == Resources::default() {
            Self::Legacy(t.rows)
        } else {
            Self::Current {
                rows: t.rows,
                resources: t.resources,
            }
        }
    }
}
impl Bindings {
    fn slots(&self, a: Action) -> Slots {
        self.rows
            .iter()
            .find(|r| r.action == a)
            .map_or_else(|| a.defaults(), |r| r.slots.clone())
    }
    pub fn label(&self, a: Action) -> String {
        self.slots(a)
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" / ")
    }
    // Materialize the displaced owner's other slot, even when the result is
    // entirely blank. Dropping a cleared row would revive the factory key.
    pub fn assign(&mut self, editor: Editor, action: Action, slots: Slots) {
        let mut overrides = Vec::new();
        for a in self.ids(editor) {
            let mut next = self.slots(a);
            if action == a {
                next.clone_from(&slots);
            } else {
                for slot in &mut next {
                    if slots.contains(slot) {
                        *slot = None;
                    }
                }
            }
            if next != a.defaults() {
                overrides.push(Binding {
                    action: a,
                    slots: next,
                });
            }
        }
        self.rows = overrides;
    }
}
pub(super) fn read_sch<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Bindings, D::Error> {
    Editor::Sch
        .validate(Bindings::deserialize(d)?)
        .map_err(serde::de::Error::custom)
}
pub(super) fn read_pcb<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Bindings, D::Error> {
    Editor::Pcb
        .validate(Bindings::deserialize(d)?)
        .map_err(serde::de::Error::custom)
}

impl DesktopApp {
    fn shortcut_editor(&self) -> Editor {
        if self.tab == Tab::Pcb {
            Editor::Pcb
        } else {
            Editor::Sch
        }
    }
    pub(super) fn command_hint(&self, a: Action) -> String {
        let mut label = self.shortcut_editor().table(&self.preferences).label(a);
        if a == Part
            && let Some(sequence) = self.menu_sequence(|item| item.target == Target::Command(a))
        {
            if !label.is_empty() {
                label.push_str(" · ");
            }
            label.push_str(&sequence);
        }
        label
    }
    pub(super) fn command_tip(&self, a: Action) -> String {
        let hint = self.command_hint(a);
        let title = self.command_info(a).title();
        if hint.is_empty() {
            title
        } else {
            format!("{title}    {hint}")
        }
    }
    pub(super) fn command_info(&self, a: Action) -> CommandInfo {
        self.shortcut_editor().table(&self.preferences).info(a)
    }
    pub(super) fn command_button(&mut self, ui: &mut egui::Ui, a: Action) {
        let info = self.command_info(a);
        let button = egui::Button::new((info.image.glyph(), info.title()))
            .selected(a == CrossSelect && self.preferences.cross_select)
            .shortcut_text(self.command_hint(a));
        if ui.add(button).on_hover_text(info.description).clicked() {
            self.command_click(ui, a);
            ui.close();
        }
    }
    // The modifier release and pointer-up can share a frame.
    pub(super) fn customize_click(ui: &egui::Ui) -> bool {
        ui.input(|i| {
            i.events
                .iter()
                .rev()
                .find_map(|ev| match ev {
                    egui::Event::PointerButton {
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers,
                        ..
                    } => Some(modifiers.ctrl),
                    _ => None,
                })
                .unwrap_or(i.modifiers.ctrl)
        })
    }
    pub(super) fn command_click(&mut self, ui: &egui::Ui, a: Action) {
        if Self::customize_click(ui) {
            self.start_customization(ui, Some(a));
        } else {
            self.invoke(a);
        }
    }
    fn invoke(&mut self, a: Action) {
        let a = self.command_info(a).process;
        if !self.shortcut_editor().actions().contains(&a) || !self.tab.is_design() {
            return;
        }
        if self.documents.hierarchy.compiled.is_some()
            && matches!(a, Wire | Junction | Part | NetLabel | FindSimilar)
        {
            self.status =
                "Compiled channel is read only · Select Editor to change all channels".into();
            return;
        }
        if self.tab == Tab::Pcb
            && (self.mechanical.active || self.preparing.is_some() || self.board_failed)
        {
            self.status = "Open a ready board in 2D Layout Mode first".into();
            return;
        }
        match a {
            Custom(_) => unreachable!(),
            FindSimilar => self.begin_similar(),
            ClearFilter => self.clear_filter(),
            CrossProbe => self.bar_tool(Tool::Probe),
            CrossSelect => self.toggle_cross_select(),
            AutoReposition => self.toggle_reposition(),
            Part => self.open_parts(),
            Wire => self.bar_tool(Tool::Wire),
            Junction => self.bar_tool(Tool::Junction),
            NetLabel => self.bar_tool(Tool::Label),
            Route => self.bar_tool(Tool::Route),
            Unroute => {
                self.bar_tool(Tool::Unroute);
                self.set_tool_prompt(
                    "Pick copper or a pad · click empty space for net names · Esc to finish",
                );
            }
            ConnectedCopper => self.begin_copper_selection(Tool::ConnectedCopper),
        }
    }
}

impl DesktopApp {
    pub(super) fn shortcut_idle(&self) -> bool {
        self.tab.is_design()
            && self.tool == Tool::Select
            && !self.dragging
            && !self.placement_paused
            && !self.block_editor.busy()
            && !self.drawing.busy()
            && !self.graphics.busy()
            && !self.fixed_busy()
            && !self.polygon_active()
            && !self.jump.open
            && !self.zoom_open
            && !self.command_help
            && (self.tab != Tab::Pcb || !self.mechanical.active && !self.jumpers.interacting())
            && !self.similar.picking
            && self.similar.seed.is_none()
            && !self.simulation.is_placing()
            && !self.documents.hierarchy.gesture()
            && !self.pcb_ui.setting_origin
            && self.selection.rectangle.is_none()
            && self.pcb_ui.pickup.connection.is_none()
            && self.route_drag.is_none()
            && self.physical_ui.picking.is_none()
            && self.arrangement.is_none()
            && self.preferences_dialog.draft.is_none()
            && !self.show_project_options
            && !self.git.dialog_open()
    }
    pub(super) fn shortcut_popup(&mut self, ui: &mut egui::Ui) -> bool {
        let menu = egui::Id::unique("toolbar shortcut menu");
        if egui::Popup::is_id_open(ui.ctx(), menu) {
            let at = ui
                .ctx()
                .data(|d| d.get_temp::<Pos2>(menu))
                .unwrap_or_default();
            egui::Popup::new(menu, ui.ctx().clone(), at, ui.layer_id())
                .kind(egui::PopupKind::Menu)
                .layout(egui::Layout::top_down_justified(egui::Align::Min))
                .open_memory(None)
                .show(|ui| self.toolbar_options(ui));
            return true;
        }
        false
    }
    pub(super) fn general_keys(&mut self, ui: &mut egui::Ui) -> bool {
        // A dock can retain focus after following a link. Preserve the user's
        // configured Clear Filter chord while the Navigator highlight is active.
        let panel_input =
            ui.ctx().egui_wants_keyboard_input() || self.free.docks.has_keyboard_focus();
        if !ui.is_enabled()
            || ui.ctx().text_edit_focused()
            || (panel_input
                && !self.navigation_highlighted()
                && self.panes.probe.is_none()
                && self.documents.cross.highlights.is_empty())
            || egui::Popup::is_any_open(ui.ctx())
            || !ui.memory(|m| m.is_above_modal_layer(ui.layer_id()))
            || !ui.input(|i| i.focused)
        {
            return false;
        }
        if self.tab == Tab::Pcb && (self.tool == Tool::Route || self.route_drag.is_some()) {
            if press(ui, |key, m| {
                key == Key::W && m.ctrl && !m.shift && !m.alt && !m.mac_cmd
            }) {
                self.clearance_visible = !self.clearance_visible;
                return true;
            }
            return false;
        }
        if !self.shortcut_idle() && self.tool != Tool::Probe {
            return false;
        }
        if panel_input || self.tool == Tool::Probe {
            let editor = self.shortcut_editor();
            if press(ui, |k, m| {
                editor
                    .chord(k, m)
                    .ok()
                    .and_then(|ch| editor.owner(editor.table(&self.preferences), &ch))
                    == Some(ClearFilter)
            }) {
                self.invoke(ClearFilter);
                return true;
            }
            return false;
        }
        if press(ui, |k, m| k == Key::B && m.is_none()) {
            let menu = egui::Id::unique("toolbar shortcut menu");
            let pos = ui
                .ctx()
                .pointer_latest_pos()
                .unwrap_or(ui.ctx().content_rect().center());
            ui.ctx().data_mut(|d| d.insert_temp(menu, pos));
            egui::Popup::open_id(ui.ctx(), menu);
            ui.ctx().request_repaint();
            return true;
        }
        let editor = self.shortcut_editor();
        let mut chosen = None;
        if press(ui, |k, m| {
            chosen = editor
                .chord(k, m)
                .ok()
                .and_then(|ch| editor.owner(editor.table(&self.preferences), &ch));
            chosen.is_some()
        }) && let Some(a) = chosen
        {
            self.invoke(a);
            return true;
        }
        false
    }
}

fn press(ui: &egui::Ui, mut matches: impl FnMut(Key, Modifiers) -> bool) -> bool {
    ui.input_mut(|input| {
        let index = input.events.iter().position(|event| match event {
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } => matches(*key, *modifiers),
            _ => false,
        });
        if let Some(i) = index {
            input.events.remove(i);
        }
        index.is_some()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Editor::*;
    use serde_json::json;
    #[test]
    fn takeover_restore_and_restart_preserve_sibling_slots() {
        let mut p = Preferences::default();
        let t = &mut p.schematic_shortcuts;
        assert_eq!(Sch.owner(t, "Ctrl+W"), Some(Wire));
        assert!(t.label(CrossProbe).is_empty());
        t.assign(
            Sch,
            FindSimilar,
            [Some("Shift+F".into()), Some("F7".into())],
        );
        t.assign(Sch, Wire, [Some("Shift+F".into()), Some("Ctrl+K".into())]);
        let mut p: Preferences = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        let t = &mut p.schematic_shortcuts;
        assert_eq!(t.slots(FindSimilar), [None, Some("F7".into())]);
        assert_eq!(Sch.owner(t, "Ctrl+W"), None);
        assert_eq!(Sch.owner(t, "Shift+F"), Some(Wire));
        assert_eq!(Pcb.owner(&p.pcb_shortcuts, "Ctrl+W"), Some(Route));
        t.assign(Sch, FindSimilar, FindSimilar.defaults());
        assert_eq!(t.slots(Wire), [None, Some("Ctrl+K".into())]);
        assert_eq!(Sch.owner(t, "Shift+F"), Some(FindSimilar));
        t.assign(Sch, Wire, [None, None]);
        assert_eq!(Sch.owner(t, "Ctrl+W"), None);
        let p: Preferences = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(p.schematic_shortcuts.slots(Wire), [None, None]);
    }
    #[test]
    fn reservations_and_malformed_bindings() {
        for e in [Sch, Pcb] {
            assert!(e.validate(Bindings::default()).is_ok());
            let mut t = Bindings::default();
            assert_eq!(e.owner(&t, "Ctrl+Shift+Y"), Some(AutoReposition));
            t.assign(e, AutoReposition, [Some("Ctrl+K".into()), None]);
            assert_eq!(e.owner(&t, "Ctrl+Shift+Y"), None);
            assert_eq!(e.owner(&t, "Ctrl+K"), Some(AutoReposition));
            assert!(e.validate(t).is_ok());
            for key in [
                "Ctrl+S",
                "Ctrl+Y",
                "Ctrl+Shift+H",
                "Ctrl+V",
                "Ctrl+X",
                "P",
                "B",
                "Shift+F1",
                "F3",
                "Ctrl+F",
                "Alt+F4",
            ] {
                assert!(!e.choices().any(|s| s == key));
            }
            assert!(e.chord(Key::K, Modifiers::MAC_CMD).is_err());
            assert_eq!(
                e.chord(Key::K, Modifiers::CTRL | Modifiers::COMMAND),
                Ok("Ctrl+K".into())
            );
        }
        for rows in [
            json!([{"action":"Wire","slots":["Shift+F",null]}]),
            json!([{"action":"Route","slots":["Ctrl+K",null]}]),
            json!([{"action":"Wire","slots":["Ctrl+S",null]}]),
            json!([{"action":"Wire","slots":["Ctrl+K","Ctrl+K"]}]),
            json!([{"action":"Wire","slots":[null,null]},{"action":"Wire","slots":[null,null]}]),
        ] {
            assert!(
                serde_json::from_value::<Preferences>(json!({"schematic_shortcuts":rows})).is_err()
            );
        }
    }

    pub(super) fn key(k: Key, m: Modifiers, repeat: bool) -> egui::Event {
        egui::Event::Key {
            key: k,
            physical_key: None,
            modifiers: m,
            repeat,
            pressed: true,
        }
    }
    #[test]
    fn dispatch_and_stage_are_distinct() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wire.edaproj");
        eda_format::project_io::save_all(&path, &eda_engine::fixture::empty_project("Wire"))
            .unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.preferences = Preferences::default();
        app.tab = Tab::Schematic;
        let frame = |app: &mut DesktopApp, event| {
            let ctx = egui::Context::default();
            ctx.run_ui(
                egui::RawInput {
                    events: vec![event],
                    ..Default::default()
                },
                |ui| app.editor_keys(ui),
            )
            .textures_delta
            .clear();
        };
        let ctx = egui::Context::default();
        for n in 0..4 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: if n == 0 {
                        vec![key(Key::B, Modifiers::NONE, false)]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                },
                |ui| app.editor_keys(ui),
            );
            output.textures_delta.clear();
            if n == 3 {
                assert!(output.shapes.iter().any(
                    |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Customize…")
                ));
            }
        }
        app.preferences
            .schematic_shortcuts
            .assign(Sch, Wire, [Some("Shift+F".into()), None]);
        app.preferences
            .schematic_shortcuts
            .assign(Sch, CrossProbe, [Some("Ctrl+W".into()), None]);
        frame(&mut app, key(Key::F, Modifiers::SHIFT, false));
        assert!(app.tool == Tool::Wire && !app.similar.picking);
        app.bar_tool(Tool::Select);
        for _ in 0..2 {
            ctx.run_ui(
                egui::RawInput {
                    events: vec![key(Key::W, Modifiers::CTRL, false)],
                    ..Default::default()
                },
                |ui| {
                    ui.add(egui::TextEdit::singleline(&mut String::new()))
                        .request_focus();
                    app.editor_keys(ui);
                },
            )
            .textures_delta
            .clear();
            assert!(app.tool == Tool::Select);
        }
        frame(&mut app, key(Key::W, Modifiers::CTRL, false));
        assert!(app.tool == Tool::Probe);
        app.bar_tool(Tool::Select);
        app.tab = Tab::Pcb;
        frame(&mut app, key(Key::W, Modifiers::CTRL, false));
        assert!(app.tool == Tool::Route);
        app.preferences
            .pcb_shortcuts
            .assign(Pcb, Route, [None, None]);
        let before = app.clearance_visible;
        frame(&mut app, key(Key::W, Modifiers::CTRL, false));
        assert_ne!(app.clearance_visible, before);
        let ctx = egui::Context::default();
        for _ in 0..2 {
            ctx.run_ui(
                egui::RawInput {
                    events: vec![key(Key::W, Modifiers::CTRL, false)],
                    ..Default::default()
                },
                |ui| app.editor_keys(ui),
            )
            .textures_delta
            .clear();
        }
        assert_eq!(app.clearance_visible, before);
        frame(&mut app, key(Key::F, Modifiers::SHIFT, false));
        assert!(!app.similar.picking);
        app.bar_tool(Tool::Select);
        frame(&mut app, key(Key::W, Modifiers::CTRL, false));
        assert!(app.tool == Tool::Select);
        frame(&mut app, key(Key::F, Modifiers::SHIFT, false));
        assert!(app.similar.picking);
    }
}
