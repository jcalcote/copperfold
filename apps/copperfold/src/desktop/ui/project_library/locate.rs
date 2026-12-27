//! Library positions and primitive indices are valid only within one definition
//! and revision. Changing the active item never edits or bulk-selects its peers.
use super::*;

#[derive(Default)]
pub(super) struct Locate {
    pub picking: bool,
    pub reference: Option<usize>,
    reviewing: Option<Id>,
    all: bool,
    same: [bool; 3],
    options: Option<query_panel::Options>,
    applied: Option<Applied>,
    open: bool,
    coords: [String; 2],
    focus: bool,
    mil: bool,
    message: String,
    pub marker: Option<Point>,
    pub cursor: Option<Point>,
    pub marks: [Option<Point>; 10],
    pending: Option<Point>,
    next: usize,
}
#[derive(Clone)]
struct Applied {
    revision: u64,
    origin: Id,
    reference: usize,
    same: [bool; 3],
    all: bool,
    hits: Vec<(Id, usize, String)>,
    options: query_panel::Options,
}
impl Locate {
    fn review(&mut self) {
        if let Some(a) = &self.applied {
            self.reviewing = Some(a.origin);
            self.reference = Some(a.reference);
            self.same = a.same;
            self.options = Some(a.options);
            self.all = a.all;
        }
    }
    pub(super) fn begin_jump(&mut self) {
        self.focus = true;
        self.open = true
    }
    pub(super) fn reset_item(&mut self) {
        self.marker = None;
        self.cursor = None;
        self.pending = None;
        self.next = 0;
        self.open = false;
        self.reference = None;
        self.reviewing = None;
        self.picking = false;
    }
    fn jump(&mut self, p: Point) {
        self.pending = Some(p);
        self.open = false;
        self.message = super::geometry::xy(p);
    }
    fn dialog(
        &mut self,
        ctx: &egui::Context,
        pcb: bool,
        selected: &[usize],
        items: &[Primitive<'_>],
    ) {
        let menu = surface::dialog(ctx, "library jump").show(ctx, |ui| {
            surface::title(ui, "Jump", surface::Size::Form);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(if pcb { "Reference" } else { "Origin" })
                    .clicked()
                {
                    self.jump(Point::default())
                }
                if ui.button("Selection").clicked() {
                    if let Some(&p) = selected
                        .get(self.next % selected.len().max(1))
                        .and_then(|&i| items.get(i)?.points.first())
                    {
                        self.next += 1;
                        self.jump(p)
                    } else {
                        self.message = "Select a library primitive".into()
                    }
                }
                for set in [true, false] {
                    ui.menu_button(
                        if set {
                            "Set Location Marks"
                        } else {
                            "Location Marks"
                        },
                        |ui| {
                            for slot in 0..10 {
                                if ui
                                    .button(format!(
                                        "{slot}   {}",
                                        self.marks[slot]
                                            .map_or_else(|| "Empty".into(), geometry::xy)
                                    ))
                                    .clicked()
                                {
                                    if set {
                                        if let Some(p) = self.marker.or(self.cursor) {
                                            self.marks[slot] = Some(p);
                                            self.open = false;
                                            self.message = format!("Set Location Mark {slot}")
                                        } else {
                                            self.message = "Point at the canvas first".into()
                                        }
                                    } else if let Some(p) = self.marks[slot] {
                                        self.jump(p)
                                    } else {
                                        self.message = "Empty mark".into()
                                    }
                                    ui.close();
                                }
                            }
                        },
                    );
                }
            });
            ui.strong("New Location");
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.mil, false, "mm");
                ui.radio_value(&mut self.mil, true, "mil");
            });
            for (i, label) in ["X", "Y"].iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(*label);
                    let edit = ui.text_edit_singleline(&mut self.coords[i]);
                    if std::mem::take(&mut self.focus) {
                        edit.request_focus()
                    }
                });
            }
            ui.label(&self.message);
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                    if let [Some(x), Some(y)] = self
                        .coords
                        .each_ref()
                        .map(|v| schematic_length(v, self.mil))
                    {
                        self.jump(Point::new(x, y))
                    } else {
                        self.message = "Enter valid coordinates".into()
                    }
                }
                if ui.button("Cancel").clicked() {
                    self.open = false
                }
            });
        });
        self.open &= !menu.should_close()
    }
    pub(super) fn position(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        v: &mut View,
    ) -> Option<Pos2> {
        if let Some(p) = self.pending.take() {
            if !v.rect.contains(v.screen(p)) {
                v.camera.center_on(p)
            }
            self.marker = Some(p);
        } else if !self.open
            && ui.input(|i| i.pointer.delta() != Vec2::ZERO || i.key_pressed(Key::Escape))
        {
            self.marker = None
        }
        if let Some(at) = r.hover_pos()
            && !self.open
            && !egui::Popup::is_any_open(ui.ctx())
        {
            self.cursor = Some(v.native_at_step(at, 1))
        }
        self.marker.map(|p| v.screen(p)).or_else(|| r.hover_pos())
    }
}
impl Browser {
    pub(in crate::desktop::ui) fn locate_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Jump…    J").clicked() {
            self.locate.focus = true;
            self.locate.open = true;
            ui.close()
        }
        if ui.button("Find Similar Objects…    Shift+F").clicked() {
            self.locate.picking = true;
            ui.close()
        }
    }
    pub(super) fn restore_results(&mut self, id: Id, revision: u64) {
        if let Some(a) = self
            .locate
            .applied
            .take()
            .filter(|a| a.revision == revision)
        {
            if a.all || id == a.origin || a.hits.iter().any(|h| h.0 == id) {
                self.apply_library(id, &a);
            }
            self.locate.applied = Some(a);
        }
    }
    fn apply_library(&mut self, id: Id, applied: &Applied) {
        let opt = applied.options;
        let ids = applied
            .hits
            .iter()
            .filter(|h| h.0 == id)
            .map(|v| v.1)
            .collect::<Vec<_>>();
        if opt.clear {
            self.details.selected.clear()
        }
        if opt.select {
            self.details.selected.extend(&ids);
            self.details.selected.sort_unstable();
            self.details.selected.dedup();
            self.details.active = ids.first().copied();
            self.details.reveal = true;
        }
        self.filter.cleared = false;
        self.filter.mode = match opt.display {
            query_panel::Display::Mask => 1,
            query_panel::Display::Dim => 2,
            _ => 0,
        };
        self.filter.applied = Some(ids.into_iter().collect());
        self.zoom_to = opt.zoom && !self.details.selected.is_empty();
    }
    pub(super) fn locate_controls(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        id: Id,
        items: &[Primitive<'_>],
        pcb: bool,
        keyboard: bool,
    ) {
        let revision = if pcb {
            s.footprints.revision
        } else {
            s.symbols.revision
        };
        if keyboard {
            if free::exact_key(ui, Key::J, |m| m.is_none()) {
                self.locate.focus = true;
                self.locate.open = true
            }
            if free::exact_key(ui, Key::Home, |m| m.ctrl && !m.shift && !m.alt) {
                self.locate.jump(Point::default())
            }
            if free::exact_key(ui, Key::F, |m| m.shift && !m.ctrl && !m.alt) {
                self.locate.picking = true
            }
            if free::exact_key(ui, Key::C, |m| m.shift && !m.ctrl && !m.alt) {
                self.filter.cleared = true;
                self.locate.applied = None
            }
        }
        if self.locate.open {
            self.locate
                .dialog(ui.ctx(), pcb, &self.details.selected, items)
        }
        if self.locate.picking {
            ui.label("Find Similar Objects · click reference · Esc cancels");
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.locate.picking = false
            }
        }
        if self
            .locate
            .applied
            .as_ref()
            .is_some_and(|a| a.revision != revision)
        {
            self.locate.applied = None
        }
        if let Some(a) = &self.locate.applied
            && ui
                .small_button(query_panel::match_count(a.hits.len()))
                .on_hover_text("Review applied matches")
                .clicked()
        {
            self.locate.review();
        }
        let Some(reference) = self.locate.reference else {
            return;
        };
        let origin = self.locate.reviewing.unwrap_or(id);
        let source = (origin != id).then(|| geometry::items(s, origin, pcb));
        let Some(seed) = source.as_deref().unwrap_or(items).get(reference) else {
            return;
        };
        let mut apply = false;
        let mut close = false;
        let mut follow = None;
        let mut hits = vec![];
        let dialog = surface::dialog(ui.ctx(), "library similar").show(ui.ctx(), |ui| {
            ui.set_height((ui.ctx().content_rect().height() - 108.).clamp(160., 385.));
            surface::title(ui, "Find Similar Objects", surface::Size::Form);

            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.strong(format!("{} {} · same kind", seed.kind, seed.name));
                for (i, label) in [
                    format!("Number or name · {}", seed.name),
                    format!(
                        "{} · {}",
                        if pcb { "Layer" } else { "Pin name" },
                        seed.layer
                    ),
                    format!(
                        "Position · {}",
                        seed.points
                            .first()
                            .copied()
                            .map(geometry::xy)
                            .unwrap_or_default()
                    ),
                ]
                .iter()
                .enumerate()
                {
                    ui.checkbox(&mut self.locate.same[i], format!("Same {label}"));
                }
                if pcb {
                    ui.checkbox(&mut self.locate.all, "Whole Library");
                } else {
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.locate.all, false, "Current Component");
                        ui.radio_value(&mut self.locate.all, true, "All Components");
                    });
                }
                for owner in entries(s, pcb, &HashSet::new()) {
                    if !self.locate.all && owner.key != origin {
                        continue;
                    }
                    for (index, p) in geometry::items(s, owner.key, pcb).iter().enumerate() {
                        let eq = [
                            seed.name == p.name,
                            seed.layer == p.layer,
                            seed.points.first() == p.points.first(),
                        ];
                        if p.kind == seed.kind
                            && self.locate.same.iter().zip(eq).all(|(same, e)| !*same || e)
                        {
                            hits.push((
                                owner.key,
                                index,
                                format!(
                                    "{} · {} {} · {}",
                                    owner.cells[0],
                                    p.kind,
                                    p.name,
                                    index + 1
                                ),
                            ))
                        }
                    }
                }
                if self.locate.reviewing.is_some()
                    && let Some(previous) = &self.locate.applied
                    && previous.all == self.locate.all
                    && previous.same == self.locate.same
                    && !previous.options.clear
                    && self.locate.options.is_some_and(|o| !o.clear)
                {
                    // Review includes retained matches when Clear Existing was off.
                    hits.clone_from(&previous.hits);
                }
                ui.label(query_panel::match_count(hits.len()));
                egui::ScrollArea::vertical()
                    .id_salt("results")
                    .max_height(125.)
                    .show(ui, |ui| {
                        for (owner, index, label) in &hits {
                            if ui.link(label).clicked() {
                                follow = Some((*owner, *index))
                            }
                        }
                    });
                self.locate
                    .options
                    .get_or_insert(query_panel::Options {
                        select: true,
                        clear: true,
                        ..Default::default()
                    })
                    .controls(ui, pcb);
                ui.horizontal(|ui| {
                    apply = ui.button("Apply").clicked();
                    if ui.button("OK").clicked() {
                        apply = true;
                        close = true
                    }
                    close |= ui.button("Cancel").clicked();
                });
            });
        });
        if apply {
            if let Some(prev) = &self.locate.applied
                && self.locate.options.is_some_and(|o| !o.clear)
            {
                let mut seen = hits
                    .iter()
                    .map(|(t, i, _)| (*t, *i))
                    .collect::<HashSet<_>>();
                hits.extend(
                    prev.hits
                        .iter()
                        .filter(|(t, i, _)| seen.insert((*t, *i)))
                        .cloned(),
                );
            }
            let a = Applied {
                origin,
                reference,
                same: self.locate.same,
                all: self.locate.all,
                revision,
                hits,
                options: self.locate.options.unwrap_or_default(),
            };
            if a.origin == id || a.all || a.hits.iter().any(|h| h.0 == id) {
                self.apply_library(id, &a);
            } else if a.options.clear {
                self.filter = Default::default();
                self.details = Default::default();
            }
            self.locate.applied = Some(a);
        }
        if close || dialog.should_close() {
            self.locate.reviewing = None;
            self.locate.reference = None
        }
        if let Some((target, index)) = follow {
            self.locate.reviewing = None;
            self.locate.reference = None;
            self.entries.mask.clear();
            self.collapsed.clear();
            self.select(target);
            let chosen = self.sync(s, target, pcb);
            self.details.selected = vec![index];
            self.details.active = Some(index);
            self.details.reveal = true;
            if let Some(&point) = chosen.get(index).and_then(|i| i.points.first()) {
                self.locate.jump(point)
            }
            self.entries.reveal = true;
            ui.ctx().request_repaint();
        }
    }
}

#[test]
fn review_restores_the_applied_seed_scope_and_criteria() {
    let origin = Id::new_v4();
    let mut locate = Locate {
        applied: Some(Applied {
            origin,
            reference: 4,
            revision: 2,
            all: false,
            same: [true, false, true],
            hits: vec![(origin, 7, String::new())],
            options: query_panel::Options {
                select: true,
                clear: true,
                ..Default::default()
            },
        }),
        all: true,
        same: [false; 3],
        options: Some(Default::default()),
        ..Default::default()
    };
    locate.review();
    assert_eq!(locate.reference, Some(4));
    assert_eq!(locate.reviewing, Some(origin));
    assert!(!locate.all);
    assert_eq!(locate.same, [true, false, true]);
    assert!(locate.options.unwrap().select);
}
