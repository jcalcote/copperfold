//! Review a single immutable drawing revision before changing the working book.
use super::*;

pub(super) fn check_live(client: &Client, revision: Option<ProjectRevision>) -> Result<()> {
    anyhow::ensure!(
        Some(client.verify()?.project_revision) == revision,
        "Project changed. Reopen the drawing and review the current revision."
    );
    Ok(())
}

struct Issue {
    sheet: usize,
    item: usize,
    end: Option<usize>,
    message: String,
}
#[derive(Default)]
pub(super) struct Issues {
    cached: Option<Drawing>,
    stale: bool,
    list: Vec<Issue>,
}

fn inspect(d: &Drawing, s: &ProjectState, fs: &[Feature]) -> Vec<Issue> {
    let mut list = Vec::new();
    for (sheet, sh) in d.sheets.iter().enumerate() {
        for (item, o) in sh
            .items
            .iter()
            .enumerate()
            .filter(|(_, o)| o.kind.targets() > 0)
        {
            let mut issue = |end, message| {
                list.push(Issue {
                    sheet,
                    item,
                    end,
                    message,
                })
            };
            let Some(view) = sh
                .items
                .iter()
                .find(|v| Some(v.id) == o.view && v.kind.planar())
            else {
                issue(None, "Choose a parent view".into());
                continue;
            };
            let mut missing = false;
            for (n, end) in o.endpoints(s, d.variant, view, fs).into_iter().enumerate() {
                if let Some(reason) = end.error {
                    let part = if o.kind == Kind::Balloon {
                        "Source"
                    } else {
                        "End"
                    };
                    issue(Some(n), format!("{part} {} · {reason}", n + 1));
                    missing = true;
                }
            }
            if !missing {
                let result = if o.kind.measurement() {
                    pubdoc::measure(sh, o, fs).map(|_| ())
                } else if o.kind == Kind::Balloon {
                    o.callout(s, d.variant, view, fs).map(|_| ())
                } else {
                    Ok(())
                };
                if let Err(e) = result {
                    issue(None, e.to_string());
                }
            }
        }
    }
    list
}
pub(super) struct Import {
    before: Drawing,
    worker: Job<(Drawing, usize)>,
    ready: Option<(Drawing, usize)>,
}
impl Import {
    pub fn start(s: Arc<ProjectState>, d: &Drawing) -> Self {
        let mut next = d.clone();
        Self {
            before: d.clone(),
            ready: None,
            worker: Job::start(move || {
                next.refresh(&s);
                let count = inspect(&next, &s, &pubdoc::features(&s)).len();
                Ok((next, count))
            }),
        }
    }
}
impl Editor {
    pub(super) fn import_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut pending) = self.refreshing.take() else {
            return;
        };
        if self.book.documents.get(self.doc) != Some(&pending.before) {
            self.error = "Drawing changed. Retry Import Changes.".into();
            return;
        }
        if pending.ready.is_none()
            && let Some(result) = pending.worker.poll(ctx)
        {
            match result {
                Ok(result) => pending.ready = Some(result),
                Err(e) => {
                    self.error = e.to_string();
                    return;
                }
            }
        }
        let mut apply = false;
        let mut cancel = false;
        let response = surface::dialog(ctx, "review_drawing").show(ctx, |ui| {
            ui.heading("Import Changes");
            ui.label(pending.before.filename(&self.source));
            if let Some((next, count)) = &pending.ready {
                ui.label(format!(
                    "{} sheets · {count} unresolved references",
                    next.sheets.len()
                ));
                ui.label("Update this drawing only. Review broken links before publishing.");
            } else {
                rendering::loading(ui, "Checking views and references…");
            }
            ui.horizontal(|ui| {
                apply = ui
                    .add_enabled(pending.ready.is_some(), egui::Button::new("Apply"))
                    .clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel || response.should_close() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        if apply && let Some((d, _)) = pending.ready.take() {
            if let Err(e) = check_live(&self.client, self.revision) {
                self.error = e.to_string();
                return;
            }
            self.book.documents[self.doc] = d;
            self.error.clear();
        } else {
            self.refreshing = Some(pending);
        }
    }

    pub(super) fn issue_bar(&mut self, ui: &mut Ui) {
        let d = &self.book.documents[self.doc];
        if let Some(fs) = &self.features
            && self.issues.cached.as_ref() != Some(d)
            && self.drag.is_none()
        {
            self.issues = Issues {
                cached: Some(d.clone()),
                stale: d.stale(&self.source),
                list: inspect(d, &self.source, fs),
            };
        }
        if !self.issues.stale && self.issues.list.is_empty() {
            return;
        }
        let mut selected = None;
        ui.horizontal(|ui| {
            if !self.issues.list.is_empty() {
                ui.menu_button(format!("Broken ({})", self.issues.list.len()), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(275.)
                        .show(ui, |ui| {
                            for issue in &self.issues.list {
                                let Some(sh) = d.sheets.get(issue.sheet) else {
                                    continue;
                                };
                                let Some(o) = sh.items.get(issue.item) else {
                                    continue;
                                };
                                let parent = sh
                                    .items
                                    .iter()
                                    .position(|v| Some(v.id) == o.view)
                                    .map_or(0, |i| i + 1);
                                if ui
                                    .button(format!(
                                        "Sheet {} · {} · View {parent} · {:?} {} · {}",
                                        issue.sheet + 1,
                                        sh.name,
                                        o.kind,
                                        issue.item + 1,
                                        issue.message
                                    ))
                                    .clicked()
                                {
                                    selected = Some((issue.sheet, issue.item, issue.end));
                                    ui.close();
                                }
                            }
                        });
                });
            }
            let state = if self.issues.stale {
                "Out of date · All sheets"
            } else {
                "Review links"
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!(
                        "{state} · {} · Sheet {}",
                        d.filename(&self.source),
                        self.index + 1
                    ))
                    .color(Color32::YELLOW),
                )
                .truncate(),
            );
        });
        if let Some((sheet, item, end)) = selected {
            self.clear_selection();
            self.index = sheet;
            self.selected = Some(item);
            self.motion.focus = Some(item);
            let o = &self.book.documents[self.doc].sheets[sheet].items[item];
            self.branch = end.map(|n| (o.id, n));
            self.item_properties = true;
        }
    }
}
