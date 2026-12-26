//! Both entry points use the same component and ordered, inert link records.
//! A locator is display text, never a path for opening or writing a file.
use super::*;
use eda_model::schematic::{ImportOrigin, SourceLink};
use std::{io::Write, path::Path};

fn save(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)?;
    Ok(())
}

use std::borrow::Cow;
fn links(origin: Option<&ImportOrigin>) -> Cow<'_, [SourceLink]> {
    let Some(o) = origin else {
        return Cow::Borrowed(&[]);
    };
    if !o.references.links.is_empty() {
        return Cow::Borrowed(&o.references.links);
    }
    // Native projects written before the links table retain field 21.
    if o.datasheet_pdf.is_empty() && !o.parameters.contains_key("Datasheet") {
        return Cow::Borrowed(&[]);
    }
    Cow::Owned(vec![SourceLink {
        name: "Datasheet".into(),
        locator: o
            .parameters
            .get("Datasheet")
            .cloned()
            .unwrap_or_else(|| "Embedded PDF".into()),
        status: if o.datasheet_pdf.is_empty() {
            "Source metadata only"
        } else {
            "Project PDF"
        }
        .into(),
        source: vec![],
    }])
}

fn table(ui: &mut egui::Ui, sym: &eda_model::Symbol, owner: Id, menu: bool) -> Option<String> {
    let rows = links(sym.import.as_ref());
    if rows.is_empty() {
        ui.weak("No references");
        return None;
    }
    let key = egui::Id::unique(("part references", owner, sym.id));
    let mut index = ui
        .data(|d| d.get_temp::<usize>(key))
        .unwrap_or(0)
        .min(rows.len() - 1);
    let columns = |ui: &mut egui::Ui, name: &str, value: &str, selected: Option<bool>| {
        ui.horizontal(|ui| {
            let w = ui.available_width();
            let left = (w * 0.44).min(120.);
            let Some(active) = selected else {
                ui.add_sized(
                    [left, 18.],
                    egui::Label::new(egui::RichText::new(name).strong()).truncate(),
                );
                ui.strong(value);
                return false;
            };
            let a = ui
                .add_sized(
                    [left, 19.],
                    egui::Button::selectable(active, name).truncate(),
                )
                .on_hover_text(name);
            let b = ui
                .add_sized(
                    [ui.available_width(), 19.],
                    egui::Button::selectable(active, value).truncate(),
                )
                .on_hover_text(value);
            a.clicked() || b.clicked()
        })
        .inner
    };
    if !menu {
        columns(ui, "Name", "Value", None);
    }
    egui::ScrollArea::vertical()
        .id_salt(key)
        .max_height(132.)
        .show(ui, |ui| {
            for (i, row) in rows.iter().enumerate() {
                let clicked = if menu {
                    ui.selectable_label(index == i, &row.name)
                        .on_hover_text(&row.locator)
                        .clicked()
                } else {
                    columns(ui, &row.name, &row.locator, Some(index == i))
                };
                if clicked {
                    index = i;
                    ui.data_mut(|d| d.insert_temp(key, i));
                }
            }
        });
    let link = &rows[index];
    ui.separator();
    egui::ScrollArea::vertical()
        .id_salt(("link description", key, index))
        .max_height(120.)
        .show(ui, |ui| {
            ui.add(egui::Label::new(&link.locator).wrap().selectable(true));
            ui.add(egui::Label::new(&link.status).wrap());
        });
    let pdf = link.name == "Datasheet";
    let data = if pdf {
        sym.import.as_ref()?.datasheet_pdf.as_slice()
    } else {
        link.source.as_slice()
    };
    let web = link
        .locator
        .split_once("://")
        .is_some_and(|(p, _)| p.eq_ignore_ascii_case("http") || p.eq_ignore_ascii_case("https"));
    if !pdf && !data.is_empty() {
        ui.collapsing("Inspect source", |ui| {
            if let Ok((encoding, text)) = eda_format::spice::decode(data) {
                ui.label(format!("{} · {} bytes", encoding.label(), data.len()));
                egui::ScrollArea::both().max_height(140.).show(ui, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(text).monospace())
                            .extend()
                            .selectable(true),
                    );
                });
            }
        });
    }
    let result = if !data.is_empty() && ui.button("Save copy…").clicked() {
        let filename = if pdf { "datasheet.pdf" } else { "source.txt" };
        Some(
            match rfd::FileDialog::new().set_file_name(filename).save_file() {
                None => "Copy canceled".into(),
                Some(path) => match save(&path, data) {
                    Ok(()) => format!("Saved copy · {}", path.display()),
                    Err(e) => format!("Copy failed · {e}. Choose a new name in a writable folder."),
                },
            },
        )
    } else if web && ui.button("Copy URL").clicked() {
        ui.ctx().copy_text(link.locator.clone());
        Some("URL copied".into())
    } else {
        None
    };
    if !web && data.is_empty() {
        ui.add_enabled(false, egui::Button::new("Save copy…"));
    }
    let feedback = key.with((index, &link.locator));
    if let Some(message) = &result {
        ui.data_mut(|d| d.insert_temp(feedback, message.clone()));
    }
    if let Some(message) = ui.data(|d| d.get_temp::<String>(feedback)) {
        ui.add(egui::Label::new(message).wrap());
    }
    result
}

pub(super) fn parameters(
    ui: &mut egui::Ui,
    sym: &eda_model::Symbol,
    owner: Id,
) -> (bool, Option<String>) {
    let tab = ui.make_persistent_id("links tab");
    let mut show = ui.data(|d| d.get_temp::<bool>(tab)).unwrap_or(false);
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut show, false, "Parameters");
        ui.selectable_value(&mut show, true, "Links");
    });
    ui.data_mut(|d| d.insert_temp(tab, show));
    (
        show,
        if show {
            table(ui, sym, owner, false)
        } else {
            None
        },
    )
}

impl DesktopApp {
    pub(super) fn references_menu(
        &mut self,
        ui: &mut egui::Ui,
        state: &ProjectState,
        c: &eda_model::Component,
    ) {
        let Some(sym) = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id) else {
            return;
        };
        use egui::containers::menu::{MenuConfig, SubMenuButton};
        SubMenuButton::new("References")
            .config(MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside))
            .ui(ui, |ui| {
                ui.set_width(226.);
                ui.strong(&c.designator);
                if let Some(message) = table(ui, sym, c.id, true) {
                    self.status = format!("{} · {message}", c.designator);
                    ui.close();
                }
            });
    }
}

#[test]
fn copy_never_replaces_a_destination() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.pdf");
    save(&path, b"%PDF-original").unwrap();
    assert!(save(&path, b"wrong").is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"%PDF-original");
    assert!(save(&path.join("missing"), b"wrong").is_err());
}
