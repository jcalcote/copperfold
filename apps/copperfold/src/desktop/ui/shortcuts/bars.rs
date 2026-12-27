//! User resources live in the editor's shortcut table. Menus own their
//! children by value. Only commands can have shared references.
use super::*;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::desktop::ui) struct CommandInfo {
    pub id: Action,
    pub process: Action,
    pub caption: String,
    pub description: String,
    pub image: Action,
}
impl CommandInfo {
    pub fn factory(a: Action) -> Self {
        let d = a.definition();
        let caption = match a {
            FindSimilar => "&Find Similar Objects",
            ClearFilter => "&Clear Filter",
            CrossProbe => "Cross Pro&be",
            CrossSelect => "Cross &Select Mode",
            AutoReposition => "Reposition selected component in PCB",
            Part => "&Part",
            Wire => "&Wire",
            Junction => "Manual &Junction",
            NetLabel => "&Net Label",
            Route => "&Interactive Routing",
            Unroute => "&Net",
            ConnectedCopper => "Connected Co&pper",
            Custom(_) => "",
        };
        Self {
            id: a,
            process: a,
            caption: caption.into(),
            description: d.description.into(),
            image: a,
        }
    }
    pub fn title(&self) -> String {
        if self.id == Unroute && self.caption == "&Net" {
            return Unroute.definition().title.to_owned();
        }
        parse(&self.caption).map(|(s, _)| s).unwrap_or_default()
    }
}
pub(super) fn parse(s: &str) -> Result<(String, Option<usize>), String> {
    check_text(s, 60)?;
    let mut out = String::new();
    let mut it = s.chars();
    let mut index = None;
    while let Some(c) = it.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('&') => out.push('&'),
            Some(c) if c.is_ascii_alphabetic() && index.is_none() => {
                index = Some(out.len());
                out.push(c);
            }
            _ => return Err("Use & before one letter or && for a literal ampersand.".into()),
        }
    }
    Ok((out, index))
}
fn check_text(s: &str, max: usize) -> Result<(), String> {
    if s.trim().is_empty() || s.chars().any(char::is_control) || s.chars().count() > max {
        return Err(format!(
            "Enter a name or description of 1–{max} printable characters."
        ));
    }
    Ok(())
}
pub(super) fn mnemonic(s: &str) -> Option<char> {
    let (name, at) = parse(s).ok()?;
    Some((name.as_bytes()[at?] as char).to_ascii_uppercase())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::desktop::ui) enum Fixed {
    File,
    Edit,
    View,
    Project,
    Place,
    Design,
    Tools,
    Route,
    Simulate,
    Reports,
    Window,
    Help,
    Unroute,
    Check,
    Placement,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DropDown {
    pub caption: String,
    pub key: Option<String>,
    pub icon: Option<Action>,
    pub fixed: Option<Fixed>,
    pub items: Vec<Item>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Target {
    Command(Action),
    Menu(DropDown),
    Group,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Item {
    pub target: Target,
    pub group: bool,
}
impl Item {
    pub fn new(target: Target) -> Self {
        Self {
            target,
            group: false,
        }
    }
    pub fn caption(&self, t: &Bindings) -> String {
        match &self.target {
            Target::Command(a) => t.info(*a).caption,
            Target::Menu(m) => m.caption.clone(),
            Target::Group => "Placement tools".into(),
        }
    }
    pub fn children(&self) -> Option<&[Item]> {
        if let Target::Menu(m) = &self.target {
            Some(&m.items)
        } else {
            None
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Kind {
    Main,
    Active,
    Toolbar,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bar {
    pub name: String,
    pub kind: Kind,
    pub visible: bool,
    pub items: Vec<Item>,
}
pub(super) const MAIN: usize = 0;
pub(super) const ACTIVE: usize = 1;
pub(super) const FACTORY: usize = 3;
fn cmd(a: Action) -> Item {
    Item::new(Target::Command(a))
}
fn menu(caption: &str, fixed: Fixed, items: Vec<Item>) -> Item {
    Item::new(Target::Menu(DropDown {
        caption: caption.into(),
        key: None,
        icon: None,
        fixed: Some(fixed),
        items,
    }))
}
impl Editor {
    pub(super) fn factory(self) -> Vec<Bar> {
        let pcb = self == Editor::Pcb;
        let wiring = if pcb {
            vec![cmd(Route), cmd(Unroute)]
        } else {
            vec![cmd(Wire), cmd(Junction), cmd(NetLabel)]
        };
        let mut edit = vec![cmd(FindSimilar), cmd(ClearFilter)];
        if pcb {
            edit.push(cmd(ConnectedCopper))
        }
        let mut tools = vec![cmd(CrossProbe), cmd(CrossSelect)];
        if pcb {
            tools.push(menu("C&omponent Placement", Fixed::Placement, vec![]));
            tools.push(menu("&Design Rule Check", Fixed::Check, vec![]))
        }
        let mut roots = vec![
            menu("&File", Fixed::File, vec![]),
            menu("&Edit", Fixed::Edit, edit),
            menu("&View", Fixed::View, vec![]),
            menu("Proje&ct", Fixed::Project, vec![]),
            menu(
                "&Place",
                Fixed::Place,
                if pcb {
                    vec![]
                } else {
                    vec![cmd(Part), cmd(Wire), cmd(Junction), cmd(NetLabel)]
                },
            ),
            menu("&Design", Fixed::Design, vec![]),
            menu("&Tools", Fixed::Tools, tools),
        ];
        if pcb {
            roots.push(menu(
                "Ro&ute",
                Fixed::Route,
                vec![
                    cmd(Route),
                    menu("&Un-Route", Fixed::Unroute, vec![cmd(Unroute)]),
                ],
            ));
            roots.push(menu("&Reports", Fixed::Reports, vec![]));
        } else {
            roots.push(menu("&Simulate", Fixed::Simulate, vec![]))
        }
        roots.push(menu("&Window", Fixed::Window, vec![]));
        roots.push(menu("&Help", Fixed::Help, vec![]));
        let mut active = vec![];
        if !pcb {
            active.push(cmd(Part))
        }
        active.push(Item::new(Target::Group));
        active.push(cmd(CrossProbe));
        vec![
            Bar {
                name: "Main Menu".into(),
                kind: Kind::Main,
                visible: true,
                items: roots,
            },
            Bar {
                name: "Active Bar".into(),
                kind: Kind::Active,
                visible: true,
                items: active,
            },
            Bar {
                name: "Wiring".into(),
                kind: Kind::Toolbar,
                visible: false,
                items: wiring,
            },
        ]
    }
}
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Resources {
    pub commands: Vec<CommandInfo>,
    pub bars: Vec<Bar>,
    pub command_status: bool,
}
impl Bindings {
    pub(in crate::desktop::ui) fn info(&self, a: Action) -> CommandInfo {
        self.resources
            .commands
            .iter()
            .find(|r| r.id == a)
            .cloned()
            .unwrap_or_else(|| CommandInfo::factory(a))
    }
    pub(in crate::desktop::ui) fn ids(&self, e: Editor) -> impl Iterator<Item = Action> + '_ {
        e.actions().iter().copied().chain(
            self.resources
                .commands
                .iter()
                .filter_map(|m| matches!(m.id, Custom(_)).then_some(m.id)),
        )
    }
    pub(super) fn next_id(&self) -> Action {
        (1..)
            .map(Custom)
            .find(|a| !self.resources.commands.iter().any(|r| r.id == *a))
            .unwrap()
    }
    pub(super) fn set_info(&mut self, info: CommandInfo) {
        self.resources.commands.retain(|r| r.id != info.id);
        if matches!(info.id, Custom(_)) || info != CommandInfo::factory(info.id) {
            self.resources.commands.push(info)
        }
    }
    pub(super) fn bars(&self, e: Editor) -> Vec<Bar> {
        if self.resources.bars.is_empty() {
            e.factory()
        } else {
            self.resources.bars.clone()
        }
    }
    pub(super) fn delete_definition(&mut self, a: Action) {
        if !matches!(a, Custom(_)) {
            return;
        }
        self.resources.commands.retain(|r| r.id != a);
        self.rows.retain(|r| r.action != a);
        fn remove(items: &mut Vec<Item>, a: Action) {
            items.retain(|item| item.target != Target::Command(a));
            for item in items.iter_mut() {
                if let Target::Menu(m) = &mut item.target {
                    remove(&mut m.items, a)
                }
            }
            tidy(items);
        }
        for bar in &mut self.resources.bars {
            remove(&mut bar.items, a)
        }
    }
    pub(super) fn popup_owner(&self, chord: &str) -> Option<String> {
        fn owner(items: &[Item], chord: &str) -> Option<String> {
            items.iter().find_map(|item| match &item.target {
                Target::Menu(m) if m.key.as_deref() == Some(chord) => {
                    Some(format!("{} menu", parse(&m.caption).ok()?.0))
                }
                Target::Menu(m) => owner(&m.items, chord),
                _ => None,
            })
        }
        self.resources
            .bars
            .iter()
            .find_map(|bar| owner(&bar.items, chord))
    }
    pub(super) fn validate_resources(
        &self,
        e: Editor,
        used: &mut HashSet<String>,
    ) -> Result<(), String> {
        let mut seen = HashSet::new();
        for info in &self.resources.commands {
            if !seen.insert(info.id)
                || !e.actions().contains(&info.process)
                || !e.actions().contains(&info.image)
                || (!matches!(info.id, Custom(_)) && info.id != info.process)
            {
                return Err("Invalid command, image or process reference.".into());
            }
            parse(&info.caption)?;
            check_text(&info.description, 280)?;
        }
        let defaults = e.factory();
        let bars = self.bars(e);
        if bars.len() < FACTORY
            || bars
                .iter()
                .filter(|b| b.kind == Kind::Main && b.visible)
                .count()
                != 1
        {
            return Err("Choose one main menu.".into());
        }
        let mut names = HashSet::new();
        for (i, bar) in bars.iter().enumerate() {
            check_text(&bar.name, 60)?;
            if !names.insert(bar.name.trim().to_lowercase()) {
                return Err("Bar name already in use.".into());
            }
            if let Some(base) = defaults.get(i) {
                if base.kind != bar.kind || base.name != bar.name {
                    return Err("Factory bar identity changed.".into());
                }
            } else if bar.kind == Kind::Active {
                return Err("Unexpected Active Bar.".into());
            }
            self.check_items(
                e,
                &bar.items,
                (bar.kind == Kind::Main).then_some(""),
                &bar.name,
                used,
                0,
            )?;
        }
        Ok(())
    }
    fn check_items(
        &self,
        e: Editor,
        items: &[Item],
        reserved: Option<&str>,
        caption: &str,
        used: &mut HashSet<String>,
        depth: usize,
    ) -> Result<(), String> {
        if depth > 10 {
            return Err("Menu nesting exceeds ten levels.".into());
        }
        let mut letters = reserved.unwrap_or_default().chars().collect::<HashSet<_>>();
        for (i, item) in items.iter().enumerate() {
            if i == 0 && item.group {
                return Err("Unexpected leading separator.".into());
            }
            let name = item.caption(self);
            parse(&name)?;
            if reserved.is_some()
                && let Some(letter) = mnemonic(&name)
                && !letters.insert(letter)
            {
                return Err(format!(
                    "{letter} is already used in {}.",
                    parse(caption)?.0
                ));
            }
            match &item.target {
                Target::Command(id) if !self.ids(e).any(|a| a == *id) => {
                    return Err("Missing command.".into());
                }
                Target::Menu(m) => {
                    if let Some(key) = &m.key
                        && (!e.choices().any(|k| &k == key) || !used.insert(key.clone()))
                    {
                        return Err(format!("Reserved or occupied popup key {key}."));
                    }
                    if m.icon.is_some_and(|a| !e.actions().contains(&a)) {
                        return Err("Unsupported menu image.".into());
                    }
                    let fixed = match m.fixed {
                        Some(Fixed::Place) if e == Editor::Pcb => "TPVFRH",
                        Some(Fixed::Unroute) if e == Editor::Pcb => "ACOR",
                        Some(Fixed::Check) if e == Editor::Pcb => "R",
                        Some(Fixed::Route | Fixed::Reports) if e == Editor::Pcb => "",
                        Some(Fixed::Simulate) if e == Editor::Sch => "D",
                        Some(
                            Fixed::Simulate
                            | Fixed::Unroute
                            | Fixed::Route
                            | Fixed::Reports
                            | Fixed::Check,
                        ) => return Err("Menu belongs to another editor.".into()),
                        Some(Fixed::Placement) if e == Editor::Pcb => "C",
                        Some(Fixed::Placement) => return Err("PCB menu only".into()),
                        Some(Fixed::Tools) if e == Editor::Pcb => "PM",
                        Some(Fixed::Tools) => "P",
                        Some(Fixed::Project) => "V",
                        Some(Fixed::View) => "DFT",
                        Some(Fixed::Help) => "H",
                        Some(Fixed::File) => "O",
                        Some(Fixed::Design) if e == Editor::Pcb => "E",
                        _ => "",
                    };
                    self.check_items(e, &m.items, Some(fixed), &name, used, depth + 1)?;
                }
                Target::Group if reserved.is_some() => {
                    return Err("Place multifunction tools on a toolbar.".into());
                }
                _ => {}
            }
        }
        Ok(())
    }
}
pub(super) fn tidy(items: &mut [Item]) {
    if let Some(first) = items.first_mut() {
        first.group = false
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Path {
    pub bar: usize,
    pub indices: Vec<usize>,
}
impl Path {
    pub fn root(bar: usize) -> Self {
        Self {
            bar,
            indices: vec![],
        }
    }
    pub fn at(&self, index: usize) -> Self {
        let mut next = self.clone();
        next.indices.push(index);
        next
    }
    pub fn parent(&self) -> (Self, usize) {
        let mut p = self.clone();
        let i = p.indices.pop().expect("item path");
        (p, i)
    }
    pub fn list<'a>(&self, bars: &'a [Bar]) -> Option<&'a [Item]> {
        let mut items = bars.get(self.bar)?.items.as_slice();
        for &i in &self.indices {
            items = items.get(i)?.children()?
        }
        Some(items)
    }
    pub fn list_mut<'a>(&self, bars: &'a mut [Bar]) -> Option<&'a mut Vec<Item>> {
        let mut items = &mut bars.get_mut(self.bar)?.items;
        for &i in &self.indices {
            let Target::Menu(m) = &mut items.get_mut(i)?.target else {
                return None;
            };
            items = &mut m.items;
        }
        Some(items)
    }
    pub fn item<'a>(&self, bars: &'a [Bar]) -> Option<&'a Item> {
        let (p, i) = self.parent();
        p.list(bars)?.get(i)
    }
    pub fn item_mut<'a>(&self, bars: &'a mut [Bar]) -> Option<&'a mut Item> {
        let (p, i) = self.parent();
        p.list_mut(bars)?.get_mut(i)
    }
}

#[cfg(test)]
impl Bindings {
    pub(in crate::desktop::ui) fn populated_for_transfer() -> Self {
        let mut t = Self::default();
        t.resources.bars = Editor::Sch.factory();
        t.resources.bars[ACTIVE].visible = false;
        let mut info = t.info(Wire);
        info.id = Custom(7);
        info.caption = "&Connect".to_owned();
        t.set_info(info);
        t.resources.bars.push(Bar {
            name: "Drafting".into(),
            kind: Kind::Toolbar,
            visible: true,
            items: vec![
                cmd(Wire),
                Item::new(Target::Menu(DropDown {
                    caption: "Tools".into(),
                    icon: Some(Part),
                    key: Some("F7".into()),
                    fixed: None,
                    items: vec![cmd(Custom(7))],
                })),
            ],
        });
        t.assign(Editor::Sch, Wire, [None, Some("Ctrl+K".into())]);
        t
    }
}
