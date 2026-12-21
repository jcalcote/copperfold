use super::*;
use std::sync::mpsc;

type Analysis = Result<(Arc<Extraction>, Option<Comparison>), String>;
#[derive(Default)]
pub(super) struct State {
    pub worker: Option<mpsc::Receiver<Analysis>>,
    pub extraction: Option<Arc<Extraction>>,
    pub comparison: Option<Comparison>,
    pub highlight: Option<usize>,
    pub marker: Option<Point>,
    message: String,
}
impl State {
    pub fn label(&self, k: usize) -> String {
        self.comparison
            .as_ref()
            .map_or_else(|| format!("Net{}", k + 1), |c| c.labels[k].clone())
    }
    pub fn group(&self, m: Member) -> Option<usize> {
        let mut hits = self
            .extraction
            .as_ref()?
            .groups
            .iter()
            .enumerate()
            .filter(|(_, g)| g.contains(&m));
        let k = hits.next()?.0;
        hits.next().is_none().then_some(k)
    }
}
const SCOPE: &str = "Copperfold additional IPC comparison · two foils, positive flashes and strokes, round through holes. Read-only. No other CAM DRC, Auto Fix, clearance or fabrication approval.";
impl Editor {
    pub(super) fn query_net(&mut self) {
        if self.nets.extraction.is_some() {
            self.mode = Mode::Net;
            self.cycle = None
        } else {
            self.review(Page::Nets)
        }
    }
    pub(super) fn review(&mut self, page: Page) {
        self.page = page;
        self.mode = Mode::Idle;
        self.nets.message.clear();
        if page != Page::Nets
            && self.nets.extraction.is_some()
            && self.nets.comparison.is_none()
            && self.data.ipc.is_some()
        {
            self.analyze(page)
        }
    }
    pub(super) fn analyze(&mut self, page: Page) {
        self.page = page;
        self.mode = Mode::Idle;
        self.nets.message.clear();
        let (tx, rx) = mpsc::channel();
        let existing = if page == Page::Nets {
            None
        } else {
            self.nets.extraction.clone()
        };
        let data = self.data.clone();
        let assignments = self.assignments.clone();
        self.nets.worker = Some(rx);
        std::thread::spawn(move || {
            let run = || -> anyhow::Result<_> {
                let e = match existing {
                    Some(v) => v,
                    None => Arc::new(data.extract(&assignments)?),
                };
                let comparison = if page != Page::Nets && data.ipc.is_some() {
                    Some(data.compare(&assignments, &e)?)
                } else {
                    None
                };
                Ok((e, comparison))
            };
            let _ = tx.send(run().map_err(|e| format!("Inconclusive · {e:#}")));
        });
    }
    fn export_report(&self, c: &Comparison) -> anyhow::Result<()> {
        use std::io::Write;
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("Netlist-Compare.rpt")
            .save_file()
        {
            let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
            writeln!(
                file,
                "Netlist Compare\n{SCOPE}\n{}\nReference {}\nCoordinates in pm",
                c.status,
                self.data.ipc.as_ref().unwrap().path.display()
            )?;
            writeln!(file, "{}", c.summary())?;
            for l in &self.data.layers {
                writeln!(file, "{}", l.path.display())?
            }
            for (name, rows) in [
                ("Different nets", &c.different),
                ("Missing or ambiguous nets", &c.missing),
            ] {
                writeln!(file, "{name} · findings {}", rows.len())?;
                for f in rows {
                    writeln!(file, "{},{} {}", f.center.0, f.center.1, f.reason)?
                }
            }
            for issue in &self.issues {
                writeln!(file, "Registration · {}", issue.reason)?
            }
            for (label, rows) in c.labels.iter().zip(&c.terminals) {
                writeln!(file, "{label}")?;
                for &n in rows {
                    let t = &self.data.ipc.as_ref().unwrap().terminals[n];
                    writeln!(
                        file,
                        "  #{} {},{} {}",
                        n + 1,
                        t.center.0,
                        t.center.1,
                        t.description()
                    )?
                }
            }
            file.as_file().sync_all()?;
            file.persist_noclobber(path)?;
        }
        Ok(())
    }
    pub(super) fn electrical(&mut self, ui: &mut Ui) {
        if let Some(rx) = &self.nets.worker {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ui.spinner();
                    ui.label("Checking loaded snapshot…");
                    if ui.button("Cancel").clicked() {
                        self.dismiss();
                    }
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(50));
                    return;
                }
                Ok(Ok((e, c))) => {
                    self.nets.extraction = Some(e);
                    self.nets.comparison = c;
                }
                Ok(Err(msg)) => self.nets.message = msg,
                Err(_) => self.nets.message = "Analysis interrupted".into(),
            }
            self.nets.worker = None;
        }
        let nets = self.page == Page::Nets;
        let mut close = false;
        let mut export = false;
        ui.horizontal(|ui| {
            ui.heading(match self.page {
                Page::Check => "PCB Design Check/Fix",
                Page::Compare => "Netlist Compare",
                _ => "Nets",
            });
            if !nets && self.nets.comparison.is_some() {
                export = ui.button("Export Netlist-Compare.rpt…").clicked()
            }
            close = ui
                .button(if self.nets.extraction.is_some() {
                    "Close"
                } else {
                    "Cancel"
                })
                .clicked()
        });
        if close {
            self.dismiss();
            return;
        }
        if export {
            self.nets.message = self
                .export_report(self.nets.comparison.as_ref().unwrap())
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default()
        }
        ui.label(SCOPE);
        if !self.nets.message.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.nets.message);
        }
        if self.nets.extraction.is_none() {
            ui.label(
                "Extraction required. Verify Tables » Layers, Layers Order and Layers Sets first.",
            );
            if ui.button("Extract").clicked() {
                self.analyze(self.page);
                return;
            }
        }
        if !nets && self.nets.comparison.is_none() {
            ui.strong(if self.data.ipc.is_none() {
                "Opens and shorts unchecked · File » Import » Netlist required"
            } else {
                "Opens and shorts unchecked"
            });
        }
        let mut target = None;
        egui::ScrollArea::both().show(ui, |ui| {
            let mut locate =
                |ui: &mut Ui, text: String, p: Point, m: Option<Member>, group: Option<usize>| {
                    ui.horizontal(|ui| {
                        if ui.button("Locate").clicked()
                            || ui
                                .selectable_label(
                                    false,
                                    format!("{text} · {} {}", self.xy(p), self.unit().0),
                                )
                                .double_clicked()
                        {
                            target = Some((m, p, group));
                        }
                    });
                };
            ui.strong(format!(
                "Registration · {} unresolved · endpoint flash and tool check only",
                self.issues.len()
            ));
            for issue in &self.issues {
                if let (Some(i), Some(j)) = (issue.layer, issue.feature) {
                    locate(
                        ui,
                        issue.reason.clone(),
                        self.data.layers[i].features[j].kind.center(),
                        Some((i, j)),
                        None,
                    )
                } else {
                    ui.label(&issue.reason);
                }
            }
            if let Some(e) = &self.nets.extraction {
                if !e.profile_checked {
                    ui.label("No profile loaded · board outline and cutouts unchecked");
                }
                ui.strong(format!(
                    "{} extracted groups · {} top and {} bottom islands",
                    e.groups.len(),
                    e.islands[0],
                    e.islands[1]
                ));
                if nets {
                    for (k, g) in e.groups.iter().enumerate() {
                        ui.collapsing(
                            format!("{} · {} members", self.nets.label(k), g.len()),
                            |ui| {
                                for &(i, j) in g {
                                    let l = &self.data.layers[i];
                                    let p = l.features[j].kind.center();
                                    locate(
                                        ui,
                                        format!("{} #{}", l.name, j + 1),
                                        p,
                                        Some((i, j)),
                                        Some(k),
                                    );
                                }
                            },
                        );
                    }
                } else if let Some(c) = &self.nets.comparison {
                    ui.heading(c.status);
                    ui.strong(c.summary());
                    for (label, list) in [
                        ("Different nets", &c.different),
                        ("Missing or ambiguous nets", &c.missing),
                    ] {
                        ui.strong(format!("{label} · findings {}", list.len()));
                        for f in list {
                            locate(
                                ui,
                                f.reason.clone(),
                                f.center,
                                f.member,
                                f.member.and_then(|m| self.nets.group(m)),
                            );
                        }
                    }
                }
            }
            if let Some(r) = &self.data.ipc {
                ui.collapsing(format!("IPC terminals · {}", r.terminals.len()), |ui| {
                    for (n, t) in r.terminals.iter().enumerate() {
                        let k =
                            self.nets.comparison.as_ref().and_then(|c| {
                                c.terminals.iter().position(|rows| rows.contains(&n))
                            });
                        locate(
                            ui,
                            format!(
                                "#{} {} {}",
                                n + 1,
                                t.description(),
                                k.map(|i| self.nets.label(i)).unwrap_or_default()
                            ),
                            t.center,
                            None,
                            k,
                        );
                    }
                });
            }
        });
        if let Some((m, p, k)) = target {
            self.dismiss();
            if let Some((i, _)) = m {
                self.current = i;
                self.styles[i].on = true;
            }
            self.selected = m;
            self.empty = false;
            self.cycle = None;
            self.nets.marker = Some(p);
            self.nets.highlight = k;
            self.camera = Some(Camera {
                vertical: -1.,
                center: canvas::mm(p),
                scale: 80.,
            });
        }
    }
}
