//! Portable preferences exchange page controls only. Never deserialize an imported profile into the
//! live profile or serialize a profile then try to scrub sensitive values.
use super::*;
use anyhow::{Result, ensure};
use serde_json::{Value, value::RawValue};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: String,
    version: u32,
    scope: HostScope,
    #[serde(deserialize_with = "unique_fields")]
    settings: Fields,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
enum HostScope {
    Startup,
    Project,
}
type Fields = BTreeMap<String, Box<RawValue>>;

fn unique_fields<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Fields, D::Error> {
    struct Unique;
    impl<'de> serde::de::Visitor<'de> for Unique {
        type Value = Fields;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("unique preference fields")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Fields, A::Error> {
            let mut fields = Fields::new();
            while let Some((k, v)) = map.next_entry()? {
                if fields.insert(k, v).is_some() {
                    return Err(serde::de::Error::custom("Duplicate preference"));
                }
            }
            Ok(fields)
        }
    }
    d.deserialize_map(Unique)
}

// Deserialize directly into concrete types so duplicate struct members are
// errors. Round-trip each value to reject unknown, aliased and missing members
// even for structs that accept these in legacy local profiles.
fn take<T: serde::de::DeserializeOwned + Serialize>(fields: &mut Fields, key: &str) -> Result<T> {
    let raw = fields
        .remove(key)
        .ok_or_else(|| anyhow::anyhow!("Missing {key}"))?;
    let value: T = serde_json::from_str(raw.get())?;
    ensure!(
        serde_json::to_value(&value)? == serde_json::from_str::<Value>(raw.get())?,
        "Incomplete or unexpected fields in {key}"
    );
    Ok(value)
}

#[derive(Clone, Copy)]
pub(super) enum Reset {
    Page(PreferencePage),
    Branch(usize),
    All,
}
impl Reset {
    pub(super) fn includes(self, p: PreferencePage) -> bool {
        match self {
            Self::Page(target) => p == target,
            Self::Branch(group) => p.info().0 == group,
            Self::All => true,
        }
    }
}

// Each row lists portable controls (shared, then project-only), followed by
// local controls. The same ownership determines dirty marks, reset and merge.
macro_rules! pages {
 ($($page:ident => [$($($common:ident).+),*] [$($($editor:ident).+),*] [$($($local:ident).+),*]),* $(,)?)=>{
 impl Preferences {
 pub(super) fn modified(&self,saved:&Self,page:PreferencePage)->bool {
 match page {$(PreferencePage::$page=>false $(||self.$($common).+!=saved.$($common).+)* $(||self.$($editor).+!=saved.$($editor).+)* $(||self.$($local).+!=saved.$($local).+)*),*}
 }
 fn copy_controls(&mut self,source:&Self,page:PreferencePage,startup:bool,reset:bool){
 match page {$(PreferencePage::$page=>{
    $(self.$($common).+.clone_from(&source.$($common).+);)*
    if !startup {$(self.$($editor).+.clone_from(&source.$($editor).+);)*}
    if reset {$(self.$($local).+.clone_from(&source.$($local).+);)*}
 }),*}
 }
 fn fields(&self,startup:bool)->Result<Fields>{
 let mut fields=Fields::new();
 $(
 $(fields.insert(stringify!($($common).+).into(),serde_json::value::to_raw_value(&self.$($common).+)?);)*
 if !startup {$(fields.insert(stringify!($($editor).+).into(),serde_json::value::to_raw_value(&self.$($editor).+)?);)*}
 )*
 Ok(fields)
 }
 fn unpack(mut fields:Fields,startup:bool)->Result<Self>{
 let mut draft=Self::default();
 $(
 $(draft.$($common).+ = take(&mut fields,stringify!($($common).+))?;)*
 if !startup {$(draft.$($editor).+ = take(&mut fields,stringify!($($editor).+))?;)*}
 )*
 ensure!(fields.is_empty(),"Unexpected preference fields for this scope");
 draft.validate_portable()?;
 Ok(draft)
 }
 }
 };
}
pages!(
 SchShortcuts=> [] [schematic_shortcuts] [],
 PcbShortcuts=> [] [pcb_shortcuts] [],
 General=> [reopen_group,manage_missing,manager,migration] [directional_selection,numeric_unit_suffix] [reload,modified_only],
 View=> [restore_documents] [panels.autosave,panels.delay,panels.hide_delay,panels.speed,panels.animate,panels.disable_fractal,panels.hide,last_tab,previous_close,middle_close,bar] [],
 Transparency=> [] [panels.fade,panels.near,panels.far,panels.distance,panels.proximity] [],
 Navigation=> [] [highlight,navigation_dim,cross_select,cross,probe_zoom,probe_dim] [],
 Insight=> [] [previews,hints] [],
 Projects=> [] [click_mode,files] [],
 Locations=> [] [] [document_path],
 Wheel=> [] [wheel] [],
 Providers=> [] [] [],
 Installation=> [] [] [updates],
 Backup=> [recovery.backup.enabled,recovery.backup.minutes,recovery.backup.versions] [] [recovery.backup.path],
 LocalHistory=> [recovery.history.days,recovery.history.autosaves,recovery.history.global] [] [recovery.history.path],
 Templates=> [] [] [templates],
 Wiring=> [] [references,components_cut_wires,optimize_wires,wiring.automatic_entries,wiring.entry_direction,wiring.permanent,
 wiring.snap,wiring.electrical,wiring.radius,wiring.grid_style,wiring.visible_um,wiring.mils,wiring.metric,wiring.imperial,
 wiring.dots,wiring.split,wiring.crossover,wiring.in_place,wiring.mark_manual,wiring.increment,wiring.mode,wiring.multiple,
 wiring.length_um,wiring.box_display,wiring.ends] [],
 Graphical=> [] [confirm_sch_memory,sheet_mouse,reset_designators_on_paste,clipboard_reference,clipboard_template,clipboard_hotspot,center_pickup,drag_orthogonal,always_drag,iec_symbols,hide_sheet_colors] [],
 Colors=> [] [palette] [],
 Sheet=> [] [new_sheet.width,new_sheet.height,new_sheet.style.appearance,new_sheet.style.columns,new_sheet.style.rows,
 new_sheet.style.origin,new_sheet.style.margins,new_sheet.style.show_zones,new_sheet.style.title_block]
 [new_sheet.style.title,new_sheet.style.document_number,new_sheet.style.revision,new_sheet.style.drawn_by],
 Scene=> [] [popup_enabled,confirm_pcb_memory,pcb_mouse,rotation_step,scene_steps,routing.protect_locked] [],
 Routing=> [] [pin_swapping,routing.pickup,routing.terminate] [],
 Simulation=> [] [libraries.show,generate_symbol] [libraries.folder,libraries.installed],
);

impl Preferences {
    #[cfg(test)]
    pub(super) fn restore_page(&mut self, page: PreferencePage) {
        self.restore(Reset::Page(page), false);
    }
    pub(super) fn restore(&mut self, scope: Reset, startup: bool) {
        let defaults = Self::default();
        for &p in navigation::PAGES {
            if scope.includes(p) && p.matches(startup, "") {
                self.copy_controls(&defaults, p, startup, true);
            }
        }
    }
    fn validate_portable(&self) -> Result<()> {
        shortcuts::Editor::Sch
            .validate(self.schematic_shortcuts.clone())
            .map_err(anyhow::Error::msg)?;
        shortcuts::Editor::Pcb
            .validate(self.pcb_shortcuts.clone())
            .map_err(anyhow::Error::msg)?;
        let p = &self.panels;
        ensure!(
            p.delay <= 2000
                && p.hide_delay <= 2000
                && (10..=1000).contains(&p.speed)
                && (1..=100).contains(&p.near)
                && (1..=100).contains(&p.far)
                && (1..=600).contains(&p.distance),
            "Invalid View or Transparency settings"
        );
        ensure!(
            self.hints.delay <= 40
                && self.highlight.close <= 100
                && self.highlight.opacity <= 100
                && self.navigation_dim <= 100
                && self.click_mode <= 2
                && self.files.valid(),
            "Invalid Navigation or Projects Panel settings"
        );
        self.recovery.validate()?;
        let w = &self.wiring;
        ensure!(
            (1..=64).contains(&w.radius)
                && w.visible_um <= 10000
                && w.increment <= 999
                && w.mode <= 2
                && (2..=10).contains(&w.multiple)
                && w.length_um >= 10
                && w.box_display <= 2
                && w.ends <= 2
                && w.metric.iter().all(|v| (50..=10000).contains(v))
                && w.imperial.iter().all(|v| (2..=393).contains(v)),
            "Invalid Wiring settings"
        );
        ensure!(
            [self.new_sheet.width, self.new_sheet.height]
                .into_iter()
                .all(|n| (393701..=1968503937).contains(&n)),
            "Use a sheet size of 1–5000 mm"
        );
        ensure!(
            self.scene_steps
                .iter()
                .chain([&self.rotation_step])
                .all(|s| s.len() <= 64
                    && s.bytes()
                        .all(|b| b.is_ascii_whitespace() || b"0123456789eE+-.".contains(&b))),
            "Invalid PCB step"
        );
        if let Some((page, msg)) = self.problem(&Self::default()) {
            anyhow::bail!("{} · {msg}", page.heading());
        }
        Ok(())
    }
}

const FORMAT: &str = "Copperfold Preferences";
pub(super) fn encode(draft: &Preferences, startup: bool) -> Result<Vec<u8>> {
    let file = File {
        format: FORMAT.into(),
        version: if startup { 1 } else { 7 },
        scope: if startup {
            HostScope::Startup
        } else {
            HostScope::Project
        },
        settings: draft.fields(startup)?,
    };
    let bytes = serde_json::to_vec_pretty(&file)?;
    decode(&bytes)?;
    Ok(bytes)
}

pub(super) fn decode(bytes: &[u8]) -> Result<(Preferences, bool, u32)> {
    decode_for_draft(bytes, &Preferences::default())
}

pub(super) fn decode_for_draft(
    bytes: &[u8],
    draft: &Preferences,
) -> Result<(Preferences, bool, u32)> {
    ensure!(
        bytes.iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'{'),
        "Expected a Copperfold .cfprefs object"
    );
    let mut file: File = serde_json::from_slice(bytes)?;
    ensure!(
        file.format == FORMAT
            && (file.version == 1
                || matches!(file.version, 2..=7) && file.scope == HostScope::Project),
        "Choose Copperfold Preferences versions 1 through 7"
    );
    let startup = file.scope == HostScope::Startup;
    if file.version < 7 && !startup {
        ensure!(
            file.settings
                .insert(
                    "references".into(),
                    serde_json::value::to_raw_value(&draft.references)?
                )
                .is_none(),
            "Unexpected cross-reference format before version 7"
        );
        // Two clipboard controls first shipped together during version 6.
        // Only older files that omit both leave the current draft untouched.
        let template = file.settings.contains_key("clipboard_template");
        let hotspot = file.settings.contains_key("clipboard_hotspot");
        ensure!(
            template == hotspot && (!template || file.version == 6),
            "Unexpected or incomplete clipboard settings"
        );
        // Sheet numbers arrived after both clipboard controls during v6.
        // Preserve other fields verbatim for strict duplicate-key checks.
        if let Some(files) = file.settings.get_mut("files") {
            let mut options = unique_fields(&mut serde_json::Deserializer::from_str(files.get()))?;
            if let std::collections::btree_map::Entry::Vacant(slot) =
                options.entry("numbers".into())
            {
                slot.insert(serde_json::value::to_raw_value(
                    &serde_json::to_value(draft.files)?["numbers"],
                )?);
                *files = serde_json::value::to_raw_value(&options)?;
            } else {
                ensure!(
                    template,
                    "Unexpected sheet numbers before clipboard settings"
                );
            }
        }
        if !template {
            file.settings.insert(
                "clipboard_template".into(),
                serde_json::value::to_raw_value(&draft.clipboard_template)?,
            );
            file.settings.insert(
                "clipboard_hotspot".into(),
                serde_json::value::to_raw_value(&draft.clipboard_hotspot)?,
            );
        }
    }
    if file.version < 6 && !startup {
        ensure!(
            file.settings
                .insert(
                    "cross".into(),
                    Preferences::default()
                        .fields(false)?
                        .remove("cross")
                        .unwrap()
                )
                .is_none(),
            "Unexpected cross-selection settings before version 6"
        );
    }
    if file.version < 5 && !startup {
        let mut defaults = Preferences::default().fields(false)?;
        for key in ["popup_enabled", "confirm_sch_memory", "confirm_pcb_memory"] {
            ensure!(
                file.settings
                    .insert(key.into(), defaults.remove(key).unwrap())
                    .is_none(),
                "Unexpected selection settings before version 5"
            );
        }
    }
    if file.version < 4 && !startup {
        let mut defaults = Preferences::default().fields(false)?;
        for key in ["hints", "highlight"] {
            ensure!(
                file.settings
                    .insert(key.into(), defaults.remove(key).unwrap())
                    .is_none(),
                "Unexpected navigation settings before version 4"
            );
        }
    }
    let legacy = file.version == 1;
    if file.version < 3 && !startup {
        for (name, pcb) in [("sheet_mouse", false), ("pcb_mouse", true)] {
            ensure!(
                file.settings
                    .insert(
                        name.into(),
                        serde_json::value::to_raw_value(&gestures::Options::new(pcb))?
                    )
                    .is_none(),
                "Unexpected mouse settings before version 3"
            );
        }
    }
    if legacy && !startup {
        for key in ["schematic_shortcuts", "pcb_shortcuts"] {
            ensure!(
                file.settings
                    .insert(
                        key.into(),
                        serde_json::value::to_raw_value(&shortcuts::Bindings::default())?
                    )
                    .is_none(),
                "Unexpected shortcut field in version 1"
            );
        }
    }
    Ok((
        Preferences::unpack(file.settings, startup)?,
        startup,
        file.version,
    ))
}

pub(super) fn available(p: PreferencePage, limited: bool) -> bool {
    p.matches(limited, "")
        && !matches!(
            p,
            PreferencePage::Providers
                | PreferencePage::Locations
                | PreferencePage::Templates
                | PreferencePage::Installation
        )
}

pub(super) fn stage(
    draft: &mut Preferences,
    source: &Preferences,
    limited: bool,
    pages: &[PreferencePage],
) {
    for &p in pages {
        if available(p, limited) {
            draft.copy_controls(source, p, limited, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PreferencePage::*;
    use serde_json::json;

    #[test]
    fn shortcuts_transfer_validates_bars_with_their_editor_before_staging() {
        let source = Preferences {
            schematic_shortcuts: shortcuts::Bindings::populated_for_transfer(),
            ..Default::default()
        };
        let encoded = encode(&source, false).unwrap();
        let (decoded, _, _) = decode(&encoded).unwrap();
        let mut local = fixture();
        let original = local.clone();
        stage(&mut local, &decoded, false, &[SchShortcuts]);
        assert_eq!(local.schematic_shortcuts, source.schematic_shortcuts);
        local.schematic_shortcuts = original.schematic_shortcuts.clone();
        assert_eq!(local, original);
        for invalid in ["S", "B", "Ctrl+K", "Ctrl+S", "Shift+F"] {
            let mut file: Value = serde_json::from_slice(&encoded).unwrap();
            let menu = &mut file["settings"]["schematic_shortcuts"]["resources"]["bars"][3]["items"]
                [1]["target"]["Menu"];
            assert_eq!(menu["key"], "F7");
            menu["key"] = json!(invalid);
            assert!(decode(&serde_json::to_vec(&file).unwrap()).is_err());
        }
        let mut file: Value = serde_json::from_slice(&encoded).unwrap();
        file["settings"]["schematic_shortcuts"]["resources"]["commands"] = json!([]);
        assert!(decode(&serde_json::to_vec(&file).unwrap()).is_err());
    }
    fn fixture() -> Preferences {
        let mut p = Preferences {
            updates: crate::update::Frequency::Never,
            reopen_group: true,
            ..Default::default()
        };
        p.schematic_shortcuts.assign(
            shortcuts::Editor::Sch,
            shortcuts::Action::Wire,
            [None, None],
        );
        p.pcb_shortcuts.assign(
            shortcuts::Editor::Pcb,
            shortcuts::Action::Route,
            [None, None],
        );
        p.extensions
            .insert("custom".into(), json!({"key":"PRIVATE"}));
        p.numeric_unit_suffix = true;
        p.restore_documents = true;
        p.panels.delay = 555;
        p.panels.fade = true;
        p.cross_select = true;
        p.cross.reposition = true;
        p.cross.nets = false;
        p.click_mode = 2;
        p.previews[0] = true;
        p.document_path = "PRIVATE".into();
        p.wheel.layer = 7;
        p.recovery.backup.minutes = 11;
        p.recovery.backup.path = "PRIVATE".into();
        p.recovery.history.days = 4;
        p.recovery.history.path = "PRIVATE".into();
        p.templates =
            serde_json::from_value(json!({"folder":"PRIVATE","visibility":"Both"})).unwrap();
        p.wiring.increment = 5;
        p.wiring.interface_names[0] = "PRIVATE".into();
        p.iec_symbols = true;
        p.clipboard_template = true;
        p.clipboard_hotspot = true;
        p.palette.paper = [10, 12, 33];
        p.new_sheet.style.columns = 7;
        p.new_sheet.style.drawn_by = "PRIVATE".into();
        p.new_sheet.style.title = "PRIVATE".into();
        p.rotation_step = "45".into();
        p.pin_swapping = false;
        p.routing.lookahead = !p.routing.lookahead;
        p.route_favorites
            .push(["PRIVATE".into(), "".into(), "".into()]);
        p.generate_symbol = true;
        p.libraries.folder = Some("PRIVATE".into());
        p.libraries.installed.push("PRIVATE".into());
        p
    }
    #[test]
    fn reset_every_page_branch_and_host() {
        let p = fixture();
        let defaults = Preferences::default();
        for &page in navigation::PAGES {
            assert_eq!(p.modified(&defaults, page), page != Providers, "{page:?}");
            for scope in [Reset::Page(page), Reset::Branch(page.info().0), Reset::All] {
                for startup in [false, true] {
                    let mut d = p.clone();
                    d.restore(scope, startup);
                    for &other in navigation::PAGES {
                        if !other.matches(startup, "") || !scope.includes(other) {
                            assert!(!d.modified(&p, other));
                        } else if !(startup && matches!(other, General | View)) {
                            assert!(!d.modified(&defaults, other), "{other:?}");
                        }
                    }
                    if startup {
                        assert_eq!(d.panels, p.panels);
                        assert!(d.numeric_unit_suffix);
                        if scope.includes(View) {
                            assert!(!d.restore_documents);
                        }
                        if scope.includes(General) {
                            assert!(!d.reopen_group);
                        }
                    }
                    assert_eq!(d.routing.lookahead, p.routing.lookahead);
                    assert_eq!(d.wiring.interface_names, p.wiring.interface_names);
                    assert_eq!(d.route_favorites, p.route_favorites);
                }
            }
        }
    }

    #[test]
    fn round_trip_without_local_data() -> Result<()> {
        for startup in [true, false] {
            let bytes = encode(&fixture(), startup)?;
            assert!(!std::str::from_utf8(&bytes)?.contains("PRIVATE"));
            let (p, limited, _) = decode(&bytes)?;
            assert_eq!(p.clipboard_template, available(Graphical, startup));
            assert_eq!(p.clipboard_hotspot, available(Graphical, startup));
            assert_eq!(limited, startup);
            for &page in navigation::PAGES {
                assert_eq!(
                    p.modified(&Preferences::default(), page),
                    available(page, startup),
                    "{page:?}"
                );
            }
            let mut target = fixture();
            stage(
                &mut target,
                &Preferences::default(),
                limited,
                navigation::PAGES,
            );
            assert_eq!(target.document_path, "PRIVATE");
            assert_eq!(target.updates, crate::update::Frequency::Never);
            assert_eq!(target.extensions, fixture().extensions);
            assert_eq!(target.wiring.interface_names[0], "PRIVATE");
            assert_eq!(target.new_sheet.style.drawn_by, "PRIVATE");
            assert_eq!(target.libraries.installed, fixture().libraries.installed);
            assert_eq!(target.recovery.backup.path, "PRIVATE");
            assert_eq!(target.recovery.history.path, "PRIVATE");
            assert_eq!(target.templates, fixture().templates);
            assert_eq!(target.route_favorites, fixture().route_favorites);
            assert_eq!(target.panels.fade, startup);
            assert!(!target.restore_documents);
        }
        Ok(())
    }

    #[test]
    fn reject_wrong_envelope_nested_duplicates_and_invalid_values() -> Result<()> {
        let text = String::from_utf8(encode(&fixture(), false)?)?;
        let file: Value = serde_json::from_str(&text)?;
        for (key, val) in [
            ("version", json!(8)),
            ("scope", json!("Startup")),
            ("format", json!("DXPPrf")),
            ("other", json!(1)),
        ] {
            let mut changed = file.clone();
            changed[key] = val;
            assert!(decode(&serde_json::to_vec(&changed)?).is_err());
        }
        for (key, val) in [
            ("files", json!({})),
            ("document_path", json!("/tmp/x")),
            ("rotation_step", json!("NaN")),
            ("click_mode", json!(9)),
            ("navigation_dim", json!(101)),
            ("scene_steps", json!(["1", "1e999"])),
            (
                "wheel",
                json!({"horizontal":0,"vertical":0,"zoom":1,"layer":2}),
            ),
            ("reopen_group", json!("true")),
        ] {
            let mut changed = file.clone();
            changed["settings"][key] = val;
            assert!(decode(&serde_json::to_vec(&changed)?).is_err(), "{key}");
        }
        for key in ["version", "reopen_group", "horizontal"] {
            let name = format!("\"{key}\":");
            let broken = text.replacen(&name, &format!("{name}0,{name}"), 1);
            assert!(decode(broken.as_bytes()).is_err(), "{key}");
        }
        let mut missing = file.clone();
        missing["settings"]
            .as_object_mut()
            .unwrap()
            .remove("palette");
        assert!(decode(&serde_json::to_vec(&missing)?).is_err());
        Ok(())
    }
}

#[test]
fn historical_sheet_numbers_follow_clipboard_controls() -> Result<()> {
    let mut file: Value = serde_json::from_slice(&encode(&Preferences::default(), false)?)?;
    for version in (1..=7).rev() {
        file["version"] = version.into();
        let absent: &[&str] = match version {
            6 => &["references"],
            5 => &["cross"],
            4 => &["popup_enabled", "confirm_sch_memory", "confirm_pcb_memory"],
            3 => &["hints", "highlight"],
            2 => &["sheet_mouse", "pcb_mouse"],
            1 => &["schematic_shortcuts", "pcb_shortcuts"],
            _ => &[],
        };
        for key in absent {
            file["settings"].as_object_mut().unwrap().remove(*key);
        }
        for clipboard in [false, true] {
            for numbers in [false, true] {
                let mut sample = file.clone();
                if !clipboard {
                    for key in ["clipboard_template", "clipboard_hotspot"] {
                        sample["settings"].as_object_mut().unwrap().remove(key);
                    }
                }
                if !numbers {
                    sample["settings"]["files"]
                        .as_object_mut()
                        .unwrap()
                        .remove("numbers");
                }
                let valid = match version {
                    7 => clipboard && numbers,
                    6 => clipboard || !numbers,
                    _ => !clipboard && !numbers,
                };
                assert_eq!(
                    decode(&serde_json::to_vec(&sample)?).is_ok(),
                    valid,
                    "v{version}, clipboard={clipboard}, numbers={numbers}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn mouse_page_transfer_legacy_and_validation() -> Result<()> {
    use PreferencePage::*;
    let mut p = Preferences {
        popup_enabled: true,
        confirm_sch_memory: false,
        confirm_pcb_memory: false,
        ..Default::default()
    };
    p.sheet_mouse.shift = true;
    p.sheet_mouse.guarded = ["Wire".to_string()].into();
    p.pcb_mouse.clear = false;
    p.pcb_mouse.style = gestures::Style::Accelerate;
    p.pcb_mouse.steps = ["1 mm".into(), "300 mil".into()];
    let bytes = encode(&p, false)?;
    let (mut loaded, _, _) = decode(&bytes)?;
    assert_eq!(p, loaded);
    assert!(Scene.matches(false, "ballistic shift step"));
    assert!(Graphical.matches(false, "shift click primitives"));
    loaded.restore(Reset::Page(Graphical), false);
    assert_eq!(loaded.sheet_mouse, gestures::Options::new(false));
    assert_eq!(loaded.pcb_mouse, p.pcb_mouse);
    loaded.restore(Reset::Branch(Scene.info().0), false);
    assert_eq!(loaded, Preferences::default());
    let mut old: Value = serde_json::from_slice(&bytes)?;
    old["settings"]
        .as_object_mut()
        .unwrap()
        .remove("references");
    old["version"] = 6.into();
    assert_eq!(decode(&serde_json::to_vec(&old)?)?.0, p);
    old["settings"]["files"]
        .as_object_mut()
        .unwrap()
        .remove("numbers");
    assert_eq!(decode(&serde_json::to_vec(&old)?)?.0, p);
    old["settings"]
        .as_object_mut()
        .unwrap()
        .remove("clipboard_template");
    assert!(decode(&serde_json::to_vec(&old)?).is_err());
    old["settings"]
        .as_object_mut()
        .unwrap()
        .remove("clipboard_hotspot");
    assert_eq!(decode(&serde_json::to_vec(&old)?)?.0, p);
    old["settings"].as_object_mut().unwrap().remove("cross");
    old["version"] = 4.into();
    for key in ["popup_enabled", "confirm_sch_memory", "confirm_pcb_memory"] {
        old["settings"].as_object_mut().unwrap().remove(key);
    }
    let (legacy, _, version) = decode(&serde_json::to_vec(&old)?)?;
    assert_eq!(version, 4);
    assert!(!legacy.popup_enabled && legacy.confirm_pcb_memory && legacy.confirm_sch_memory);
    assert_eq!(legacy.sheet_mouse, p.sheet_mouse);
    old["version"] = 2.into();
    for key in [
        "sheet_mouse",
        "pcb_mouse",
        "popup_enabled",
        "confirm_sch_memory",
        "confirm_pcb_memory",
        "hints",
        "highlight",
    ] {
        old["settings"].as_object_mut().unwrap().remove(key);
    }
    assert_eq!(
        decode(&serde_json::to_vec(&old)?)?.0,
        Preferences::default()
    );
    for (field, value) in [
        ("steps", serde_json::json!(["20", "10"])),
        ("steps", serde_json::json!(["-1mil", "2mm"])),
        ("style", "Off".into()),
        ("guarded", serde_json::json!(["Wire"])),
        ("speed", "NaN".into()),
        ("speed", "0".into()),
    ] {
        let mut invalid: Value = serde_json::from_slice(&bytes)?;
        invalid["settings"]["pcb_mouse"][field] = value;
        assert!(decode(&serde_json::to_vec(&invalid)?).is_err());
    }
    Ok(())
}
