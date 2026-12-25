use super::*;
use eda_engine::bus;
use eda_model::project::BusOptions;

#[derive(Default)]
pub(super) struct Draft {
    pub options: BusOptions,
    pub selected: usize,
    validated: bool,
    issue: Option<(usize, usize, String)>,
    focus: bool,
}

impl Draft {
    pub fn new(m: &eda_model::Manifest) -> Self {
        Self {
            options: m.bus_options(),
            validated: true,
            ..Default::default()
        }
    }

    pub fn generation(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.strong("User-Defined Classes");
            ui.checkbox(&mut self.options.user_nets, "Generate Net Classes");
            ui.checkbox(
                &mut self.options.user_components,
                "Generate Component Classes",
            );
        });
        ui.group(|ui|{
            ui.strong("Automatically Generated Classes");
            ui.horizontal_wrapped(|ui|{
                ui.checkbox(&mut self.options.buses,"Generate Net Classes for Buses");
                ui.add_enabled_ui(self.options.buses,|ui|{
                    ui.checkbox(&mut self.options.sections,"Generate Separate Net Classes for Bus Sections");
                });
            });
            ui.checkbox(&mut self.options.harnesses,"Generate Net Classes for Named Signal Harnesses");
            ui.separator();
            ui.label("Review class membership in Design > Update PCB Document. Only signals with PCB nets are included.");
        });
    }
    pub fn ready(&self) -> bool {
        self.validated
    }

    pub fn aliases(
        &mut self,
        ui: &mut egui::Ui,
        sch: &eda_model::Schematic,
        symbols: &eda_model::schematic::SymbolLibrary,
    ) {
        let aliases = &mut self.options.aliases;
        if aliases.is_empty() {
            ui.label("No bus aliases are defined in this project.");
            return;
        }
        self.selected = self.selected.min(aliases.len() - 1);
        ui.strong("Bus Aliases");
        egui::ScrollArea::vertical()
            .id_salt("definitions")
            .max_height(92.)
            .show(ui, |ui| {
                for (i, a) in aliases.iter().enumerate() {
                    let r = ui.selectable_value(
                        &mut self.selected,
                        i,
                        format!("{}   ·   {}", a.name, a.owner),
                    );
                    if self.focus && i == self.selected {
                        r.scroll_to_me(None)
                    }
                }
            });
        let i = self.selected;
        let name = aliases[i].name.clone();
        let uses = bus::alias_uses(sch, symbols, &name);
        let a = &mut aliases[i];
        ui.separator();
        ui.label(format!("{}   ·   Owner   {}", name, a.owner));
        ui.horizontal_wrapped(|ui| {
            ui.strong("Members");
            if ui.button("Add Member").clicked() {
                a.members.push(String::new());
                self.validated = false;
                self.issue = None;
            }
        });
        let mut remove = None;
        egui::ScrollArea::vertical()
            .id_salt(("members", i))
            .max_height(184.)
            .show(ui, |ui| {
                for (j, m) in a.members.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("{}", j + 1));
                        let field = ui.add(
                            egui::TextEdit::singleline(m)
                                .id_salt(("alias", i, j))
                                .desired_width((ui.available_width() - 86.).max(65.)),
                        );
                        if self.focus
                            && self
                                .issue
                                .as_ref()
                                .is_some_and(|(owner, index, _)| *owner == i && *index == j)
                        {
                            field.request_focus();
                            field.scroll_to_me(None);
                            self.focus = false;
                        }
                        if field.changed() {
                            self.validated = false;
                            self.issue = None;
                        }
                        if ui.button("Remove").clicked() {
                            remove = Some(j)
                        }
                    });
                }
            });
        if let Some(j) = remove {
            a.members.remove(j);
            self.validated = false;
            self.issue = None;
        }
        if let Some(m) = aliases[i]
            .members
            .iter()
            .find(|m| aliases.iter().any(|other| other.name == **m))
        {
            ui.label(format!(
                "{m} is a literal member here. Alias names in member rows never expand recursively."
            ));
        }
        ui.label(format!("Affected uses   ·   {}", uses.len()));
        egui::ScrollArea::vertical()
            .id_salt(("uses", i))
            .max_height(90.)
            .show(ui, |ui| {
                if uses.is_empty() {
                    ui.weak("Unused definition");
                }
                for text in uses {
                    ui.label(text);
                }
            });
        if ui.button("Validate Aliases").clicked() {
            self.issue = bus::validate_aliases(aliases).err();
            self.validated = self.issue.is_none();
            if let Some((index, _, _)) = &self.issue {
                self.selected = *index;
                self.focus = true;
            }
        }
        if let Some((index, row, error)) = &self.issue {
            ui.colored_label(
                Color32::LIGHT_RED,
                format!("{} · member {} · {error}", aliases[*index].name, row + 1),
            );
        } else if !self.validated {
            ui.weak("Validate before applying. Shared changes affect every use.");
        } else {
            ui.weak("Run project validation after editing to check connected labels and ports.");
        }
    }
}

impl DesktopApp {
    pub(super) fn bus_members(&mut self, ui: &mut egui::Ui, name: &str) {
        let Some(s) = &self.state else { return };
        let options = s.manifest.bus_options();
        match bus::expression(name, &options.aliases) {
            Ok(expr) => {
                ui.strong(if bus::group_expression(name) {
                    "Signal group"
                } else {
                    "Indexed bus"
                });
                ui.label(name);
                for a in &expr.aliases {
                    if ui.link(format!("Bus Alias · {a}")).clicked()
                        && let Some(i) = options.aliases.iter().position(|d| &d.name == a)
                    {
                        self.open_bus_alias(i);
                    }
                }
                ui.label(format!("{} signals", expr.members.len()));
                egui::ScrollArea::vertical()
                    .id_salt(("resolved", name))
                    .max_height(104.)
                    .show(ui, |ui| {
                        ui.label(expr.members.join(", "));
                    });
            }
            Err(error) => {
                ui.colored_label(Color32::LIGHT_RED, error);
                if ui.link("Review Bus Aliases").clicked() {
                    self.open_bus_alias(0)
                }
            }
        }
    }
}
