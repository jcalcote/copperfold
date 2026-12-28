//! Direct and logical-job dialogs share controls but never a persistence target.
use super::*;
use eda_model::outputs::{Grid, Registration, Zeroes};
const X2_FORMAT_LABEL: &str =
    "Single board · X2 pad functions · optional net attributes · unmirrored";
const X2_NET_LABEL: &str = "Include net object attributes (.N) on copper (extension)";
const X2_NET_TOOLTIP: &str = "Opt-in extension: writes Gerber X2 %TO.N net object attributes on copper layers when Gerber X2 is selected. Default unchecked so standard X2 output carries no net names.";
use std::{io::Write, path::PathBuf};

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Choices {
    registration: Registration,
    layers: Vec<String>,
    destination: String,
}
pub(super) struct Draft {
    accept: bool,
    intent: Option<bool>,
    revision: ProjectRevision,
    direct: Option<PathBuf>,
    drill: bool,
    choices: Choices,
    origin: [String; 2],
    error: String,
    result: Option<eda_engine::export::OutputManifest>,
}
pub(super) fn read_origin(origin: &[String; 2]) -> anyhow::Result<[i64; 2]> {
    let mut out = [0; 2];
    for (n, t) in out.iter_mut().zip(origin) {
        let nm = t.trim().parse::<f64>().unwrap_or(f64::NAN) * 1e6;
        anyhow::ensure!(
            nm.is_finite() && nm.abs() <= 1e12 && (nm - nm.round()).abs() < 0.0002,
            "Enter finite X and Y in mm, up to six decimal places"
        );
        *n = nm.round() as i64;
    }
    Ok(out)
}
pub(super) fn references(
    ui: &mut egui::Ui,
    s: &ProjectState,
    origin: &mut [String; 2],
    absolute: &mut bool,
) {
    let Some(src) = &s.pcb.board.stack_details.source else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        for (aux, label) in [(false, "Source page"), (true, "Drill/place")] {
            if let Some(pair) = src.reference(aux) {
                let [x, y] = pair.map(|n| n as f64 / 1e6);
                if ui
                    .selectable_label(
                        !*absolute && read_origin(origin).ok() == Some(pair),
                        format!("{label} ({x}, {y}) mm"),
                    )
                    .on_hover_text(
                        "Copy this source reference into the native PCB coordinate frame",
                    )
                    .clicked()
                {
                    *origin = [x.to_string(), y.to_string()];
                    *absolute = false;
                }
            }
        }
    });
    if let Some([x, y]) = src.auxiliary_nm {
        ui.small(format!(
            "Drill/place from source page · {}, {} mm (Y down)",
            x as f64 / 1e6,
            y as f64 / 1e6
        ));
    }
    if let Some([x, y]) = src.grid_nm {
        ui.small(format!(
            "Grid only · {}, {} mm from page (Y down)",
            x as f64 / 1e6,
            y as f64 / 1e6
        ));
    }
}

impl Draft {
    fn settings(mut r: Registration, origin: &[String; 2]) -> anyhow::Result<Registration> {
        r.origin_nm = [0; 2];
        if !r.absolute {
            r.origin_nm = read_origin(origin)?;
        }
        Ok(r)
    }
    fn controls(&mut self, ui: &mut egui::Ui, s: &ProjectState, origin: Point) {
        if eda_engine::export::protection::needs_review(s) {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                eda_engine::export::protection::WARNING,
            );
        }
        if !self.drill && ui.available_width() > 755. {
            ui.columns(2, |cols| {
                self.reference_controls(&mut cols[0], s, origin);
                self.layers(&mut cols[1], s);
            });
        } else {
            self.reference_controls(ui, s, origin);
            if !self.drill {
                self.layers(ui, s);
            }
        }
        if let Some(src) = &s.pcb.board.stack_details.source {
            ui.collapsing("Original KiCad plot and process settings", |ui| {
                for line in src.summary() {
                    ui.label(line);
                }
            });
            if self.direct.is_none()
                && eda_engine::outputs::pending_plot_review(&s.output_job, self.drill)
            {
                for issue in &src.review {
                    ui.colored_label(ui.visuals().warn_fg_color, issue);
                }
                ui.checkbox(
                    &mut self.accept,
                    "Accept native replacement using these settings for Gerber and NC Drill",
                );
            }
        }
        ui.label("Coarse grids can erase margins. Check suppressed openings and geometry in CAM.");
        if self.direct.is_some() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Base board · no DRC. Regenerate companions after registration changes.",
            );
            ui.horizontal_wrapped(|ui| {
                ui.label("Destination");
                ui.add(
                    egui::TextEdit::singleline(&mut self.choices.destination)
                        .desired_width((ui.available_width() - 92.).clamp(80., 360.)),
                );
                if ui.button("Browse…").clicked()
                    && let Some(p) = rfd::FileDialog::new().pick_folder()
                {
                    self.choices.destination = p.display().to_string()
                }
            });
        }
    }
    fn reference_controls(&mut self, ui: &mut egui::Ui, s: &ProjectState, origin: Point) {
        let b = &s.pcb.board;
        let r = &mut self.choices.registration;
        let scope = if self.direct.is_some() {
            "Direct inspection"
        } else {
            &s.output_job.name
        };
        ui.strong(format!(
            "{scope} · Gerber and NC Drill share units, precision and origin"
        ));
        ui.horizontal_wrapped(|ui| {
            for grid in Grid::ALL {
                let (i, d) = grid.digits();
                ui.selectable_value(&mut r.format, grid, format!("{} {i}:{d}", grid.units()));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut r.absolute, true, "Native absolute (0,0)");
            ui.radio_value(&mut r.absolute, false, "Relative");
            ui.add_enabled_ui(!r.absolute, |ui| {
                for (label, t) in ["X mm", "Y mm"].iter().zip(&mut self.origin) {
                    ui.label(*label);
                    ui.add(egui::TextEdit::singleline(t).desired_width(80.));
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            let coords = [origin.x, origin.y].map(|v| format!("{:.6}", v as f64 * 0.00000254));
            ui.label(format!(
                "PCB editor origin ({}, {}) mm · independent of output",
                coords[0], coords[1]
            ));
            if ui
                .button("Copy PCB origin")
                .on_hover_text("Copy once to output origin, rounded to nm")
                .clicked()
            {
                r.absolute = false;
                self.origin = coords;
            }
        });
        let (i, d) = r.format.digits();
        ui.label(format!(
            "Grid {} {} · Gerber {i}:{} · NC {i}:{d} · L1 {} → L{} {}",
            1. / 10f64.powi(d as i32),
            r.format.units(),
            if r.x2 { 6 } else { d },
            b.title(eda_model::Layer::TopCopper),
            b.layers().len(),
            b.title(eda_model::Layer::BottomCopper)
        ));
        if self.drill {
            ui.horizontal_wrapped(|ui| {
                ui.label("Zeroes");
                ui.radio_value(&mut r.zeroes, Zeroes::Keep, "Keep all");
                ui.radio_value(
                    &mut r.zeroes,
                    Zeroes::SuppressLeading,
                    "Suppress leading (TZ)",
                );
                ui.radio_value(
                    &mut r.zeroes,
                    Zeroes::SuppressTrailing,
                    "Suppress trailing (LZ)",
                );
            });
            ui.label("ASCII by plating, span and technology · round and G85 slots");
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.radio_value(&mut r.x2, false, "Classic");
                ui.radio_value(&mut r.x2, true, "Gerber X2");
                ui.label(X2_FORMAT_LABEL);
            });
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(r.x2, |ui| {
                    ui.checkbox(&mut r.net_attributes, X2_NET_LABEL)
                        .on_hover_text(X2_NET_TOOLTIP);
                });
            });
            ui.small("File names · layer key + .gbr");
        }
        references(ui, s, &mut self.origin, &mut r.absolute);
    }
    fn layers(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        let b = &s.pcb.board;
        let r = &self.choices.registration;
        ui.strong("Layers to plot");
        let copper = b
            .layers()
            .into_iter()
            .enumerate()
            .map(|(i, l)| (l.gerber(), format!("L{} {}", i + 1, b.title(l))))
            .collect::<Vec<_>>();
        let mut groups = vec![("Copper", copper)];
        for (name, keys) in [
            ("Mask", &["top_mask", "bottom_mask"]),
            ("Paste", &["top_paste", "bottom_paste"]),
            ("Legend", &["top_silkscreen", "bottom_silkscreen"]),
            ("Other", &["board_outline", "mechanical_1"]),
        ] {
            groups.push((
                name,
                keys.iter()
                    .map(|&key| (key.into(), String::new()))
                    .collect(),
            ));
        }
        let all = groups
            .iter()
            .flat_map(|(_, v)| v.iter().map(|(key, _)| key.clone()))
            .collect::<Vec<_>>();
        let selected = &mut self.choices.layers;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Select All").clicked() {
                *selected = all.clone()
            }
            if ui.button("Deselect All").clicked() {
                selected.clear()
            }
            if ui.button("Select Used").clicked() {
                let mut snapshot = s.clone();
                if self.direct.is_some() {
                    snapshot.output_job.variant_id = None;
                    snapshot.output_job.layout = None;
                }
                match Self::settings(*r, &self.origin) {
                    Ok(registration) => snapshot.output_job.registration = Some(registration),
                    Err(e) => {
                        self.error = e.to_string();
                        return;
                    }
                }
                match eda_engine::export::used_layers(&snapshot, &all) {
                    Ok(l) => *selected = l,
                    Err(e) => self.error = e.to_string(),
                }
            }
            ui.label(format!("{} selected", selected.len()));
        });
        egui::ScrollArea::vertical()
            .max_height(205.)
            .show(ui, |ui| {
                for (group, entries) in groups {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(group);
                        if ui.small_button("All").clicked() {
                            for (layer, _) in &entries {
                                if !selected.contains(layer) {
                                    selected.push(layer.clone())
                                }
                            }
                        }
                        if ui.small_button("Clear").clicked() {
                            selected.retain(|l| !entries.iter().any(|(k, _)| k == l))
                        }
                        for (layer, title) in entries {
                            let mut checked = selected.contains(&layer);
                            if ui
                                .checkbox(&mut checked, format!("{title} {layer}.gbr"))
                                .changed()
                            {
                                if checked {
                                    selected.push(layer)
                                } else {
                                    selected.retain(|l| l != &layer)
                                }
                            }
                        }
                    });
                }
            });
        if let Some(all) = &mut self.intent {
            let full = b.layers().iter().all(|l| selected.contains(&l.gerber()));
            *all &= full;
            ui.add_enabled(
                full,
                egui::Checkbox::new(all, "Include all copper when the stack expands"),
            );
        }
        if selected.iter().any(|l| !all.contains(l)) {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Missing foil. Reselect layers with Select All or Select Used.",
            );
        }
        if !selected.iter().any(|l| l == "board_outline")
            || b.layers().iter().any(|l| !selected.contains(&l.gerber()))
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Incomplete for release. Include all copper and outline.",
            );
        }
    }
    fn apply(&mut self, app: &mut DesktopApp) -> anyhow::Result<bool> {
        let registration = Self::settings(self.choices.registration, &self.origin)?;
        let layers = self.choices.layers.clone();
        anyhow::ensure!(
            self.drill || !layers.is_empty(),
            "Select at least one Gerber layer"
        );
        let Some(path) = &self.direct else {
            anyhow::ensure!(
                app.execute_result(Command::EditOutputs {
                    edit: match self.intent {
                        _ if self.accept => eda_engine::outputs::Edit::ConfigureReviewedPlots {
                            registration,
                            layers,
                            all_copper: self.intent
                        },
                        Some(all_copper) => eda_engine::outputs::Edit::ConfigureCopper {
                            registration,
                            layers,
                            all_copper
                        },
                        None => eda_engine::outputs::Edit::ConfigurePlots {
                            registration,
                            layers
                        },
                    }
                }),
                "{}",
                app.status
            );
            return Ok(true);
        };
        anyhow::ensure!(
            !self.choices.destination.trim().is_empty(),
            "Choose an empty or new destination"
        );
        let parent = path.parent().unwrap();
        std::fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        self.choices.registration = registration;
        temp.write_all(&serde_json::to_vec_pretty(&self.choices)?)?;
        temp.as_file().sync_all()?;
        let path = path.clone();
        app.production(
            "Fabrication Outputs",
            Operation::DirectFabrication {
                destination: self.choices.destination.clone().into(),
                checked_revision: self.revision,
                registration,
                layers,
                drill: self.drill,
            },
            move |app, reply| {
                let Some(draft) = app.plot_setup.as_mut() else {
                    return;
                };
                let result = (|| -> anyhow::Result<()> {
                    let response = reply?;

                    anyhow::ensure!(
                        response.error_code.is_none(),
                        "{}",
                        response.error_message.unwrap_or("Generation failed".into())
                    );
                    draft.result =
                        Some(serde_json::from_value(response.result.unwrap_or_default())?);
                    draft.error.clear();
                    app.status = format!("Generated · not_checked · {}", draft.choices.destination);
                    if let Err(e) = temp.persist(path) {
                        draft.error = format!("Generated but could not remember settings: {e}")
                    }
                    Ok(())
                })();
                if let Err(error) = result {
                    draft.error = error.to_string();
                    app.status = draft.error.clone();
                }
            },
        );
        Ok(false)
    }
}
impl DesktopApp {
    pub(super) fn direct_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("IPC-2581…").clicked() {
            self.open_exchange();
            ui.close();
        }
        for (name, drill, x2) in [
            ("Gerber Files…", false, false),
            ("Gerber X2 Files…", false, true),
            ("NC Drill Files…", true, false),
        ] {
            if ui.button(name).clicked() {
                self.open_plot_setup(drill, Some(x2));
                ui.close();
            }
        }
    }
    pub(super) fn open_plot_setup(&mut self, drill: bool, direct: Option<bool>) {
        let (Some(s), Some(revision)) = (&self.state, self.revision) else {
            return;
        };
        let mut choices = Choices {
            registration: eda_engine::export::effective_registration(s).unwrap_or_default(),
            layers: s.output_job.gerber_layers.clone(),
            destination: self
                .client
                .record
                .manifest_path
                .with_file_name("outputs")
                .display()
                .to_string(),
        };
        let mut path = None;
        if let Some(x2) = direct {
            choices.registration = eda_engine::export::default_registration(s);
            choices.layers = s
                .pcb
                .board
                .layers()
                .into_iter()
                .map(eda_model::Layer::gerber)
                .chain(
                    ["top_mask", "bottom_mask", "top_silkscreen", "board_outline"]
                        .map(str::to_owned),
                )
                .collect();
            let file = match preferences::Preferences::path() {
                Ok(p) => p.with_file_name(eda_engine::export::direct_settings_name(
                    s.manifest.id,
                    &self.client.record.manifest_path,
                )),
                Err(e) => {
                    self.status = e.to_string();
                    return;
                }
            };
            if file.exists() {
                match std::fs::read(&file)
                    .map_err(anyhow::Error::from)
                    .and_then(|bytes| Ok(serde_json::from_slice::<Choices>(&bytes)?))
                {
                    Ok(c)
                        if c.registration.valid()
                            && eda_model::OutputJob::valid_layers(&c.layers) =>
                    {
                        choices = c
                    }
                    _ => {
                        self.status =
                            format!("Repair invalid direct settings in {}", file.display());
                        return;
                    }
                }
            }
            if !drill {
                choices.registration.x2 = x2
            }
            path = Some(file);
        }
        let origin = choices
            .registration
            .origin_nm
            .map(|n| (n as f64 / 1e6).to_string());
        self.plot_setup = Some(Draft {
            accept: false,
            intent: if direct.is_none() && !drill {
                s.output_job
                    .layout
                    .as_ref()
                    .and_then(|l| l.active.all_copper)
            } else {
                None
            },
            revision,
            direct: path,
            drill,
            origin,
            choices,
            error: String::new(),
            result: None,
        });
    }
    pub(super) fn plot_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.plot_setup.take() else {
            return;
        };
        if Some(d.revision) != self.revision {
            self.status = "Revision changed. Reopen fabrication setup.".into();
            return;
        }
        let mut done = false;
        let modal = surface::dialog(ctx, "plot_setup").show(ctx, |ui| {
            ui.set_width(
                (ctx.content_rect().width() - 66.).clamp(240., if d.drill { 630. } else { 880. }),
            );
            ui.horizontal_wrapped(|ui| {
                ui.heading(if d.drill {
                    "NC Drill Setup"
                } else {
                    "Gerber Setup"
                });
                if ui.button("×").clicked() {
                    done = true
                }
            });
            if let Some(result) = &d.result {
                ui.label(format!(
                    "{} · revision {} · {}",
                    result.validation_status,
                    result.project_revision.sequence,
                    d.choices.destination
                ));
                let r = d.choices.registration;
                let (i, digits) = r.format.digits();
                ui.label(format!(
                    "{} {i}:{digits} · {} mm grid · {} origin ({}, {}) mm",
                    r.format.units(),
                    r.format.nm() as f64 / 1e6,
                    r.reference(),
                    r.origin_nm[0] as f64 / 1e6,
                    r.origin_nm[1] as f64 / 1e6
                ));
                ui.label("Regenerate companions after registration changes.");
                egui::ScrollArea::vertical()
                    .max_height(280.)
                    .show(ui, |ui| {
                        for file in &result.files {
                            ui.label(&file.path);
                        }
                    });
                if ui.button("Close").clicked() {
                    done = true
                }
            } else {
                if let Some(s) = &self.state {
                    egui::ScrollArea::vertical()
                        .max_height(ctx.content_rect().height() * 0.67)
                        .show(ui, |ui| d.controls(ui, s, self.pcb_ui.origin));
                }
                actions(ui, |ui| {
                    if ui.button("Cancel").clicked() {
                        done = true;
                    }
                    if ui.button("OK").clicked() {
                        match d.apply(self) {
                            Ok(close) => done = close,
                            Err(e) => {
                                d.error = e.to_string();
                                self.status = d.error.clone()
                            }
                        }
                    }
                });
            }
            if !d.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &d.error);
            }
        });
        if self.production.is_some() || (!done && !modal.should_close()) {
            self.plot_setup = Some(d)
        }
    }
}

// Reserve one row. Using the entire remaining modal height here feeds the
// validation line back into the next frame's available height.
pub(super) fn actions<R>(
    ui: &mut egui::Ui,
    buttons: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
        egui::Layout::right_to_left(egui::Align::Center),
        buttons,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn x2_format_and_net_labels_reflect_opt_in_checkbox_scope() {
        assert_eq!(
            X2_FORMAT_LABEL,
            "Single board · X2 pad functions · optional net attributes · unmirrored"
        );
        assert_eq!(
            X2_NET_LABEL,
            "Include net object attributes (.N) on copper (extension)"
        );
        assert!(X2_FORMAT_LABEL.contains("optional net attributes"));
        assert!(!X2_FORMAT_LABEL.contains("no net"));
        assert!(!eda_model::outputs::Registration::default().net_attributes);
    }
    #[test]
    fn invalid_origin_keeps_setup_controls_visible_until_repaired() {
        let ctx = egui::Context::default();
        let r = Registration {
            absolute: false,
            x2: true,
            format: Grid::Mm46,
            ..Default::default()
        };
        let mut origin = ["bad".into(), "2".into()];
        let mut heights = vec![];
        for i in 0..36 {
            if i == 30 {
                origin[0] = "1.25".into();
            }
            let result = Draft::settings(r, &origin);
            let mut height = 0.;
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(740., 520.),
                    )),
                    ..Default::default()
                },
                |root| {
                    let ctx = root.ctx();
                    height = surface::dialog(ctx, "plot_setup")
                        .show(ctx, |ui| {
                            ui.set_width(630.);
                            ui.heading("Gerber Setup");
                            ui.add_space(240.);
                            actions(ui, |ui| {
                                let _ = ui.button("Cancel");
                                let _ = ui.button("OK");
                            });
                            if let Err(e) = &result {
                                ui.colored_label(ui.visuals().error_fg_color, e.to_string());
                            }
                        })
                        .response
                        .rect
                        .height();
                },
            );
            frame.textures_delta.clear();
            heights.push(height);
        }
        assert!(
            heights[4..30].iter().all(|h| *h == heights[4] && *h < 520.),
            "{heights:?}"
        );
        assert!(heights[35] < heights[29]);
        assert_eq!(
            Draft::settings(r, &origin).unwrap().origin_nm,
            [1_250_000, 2_000_000]
        );
    }
}
