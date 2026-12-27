//! Standalone library authoring uses the document's savepoint and writer.
//! The canvas edits one stable ID, never the current index of a filtered row.
use super::*;
use footprint_library::valid_name;
use project_library::Action as Request;

#[derive(Default)]
pub(super) struct Library {
    pub(super) browser: project_library::Browser,
    editor: Option<(Id, component_editor::Editor)>,
    pub(super) place: Option<Id>,
    dragging: bool,
    checkpoint: Option<Checkpoint>,
    wizard: Option<layout_tools::Wizard>,
}

pub(super) fn supported(s: &ProjectState, pcb: bool, doc: &cfb::NativeDocument) -> Result<()> {
    if pcb {
        let mut ids = HashSet::from([doc.id]);
        ensure!(
            !doc.id.is_nil()
                && s.footprints.footprints.iter().all(|f| !f.id.is_nil()
                    && ids.insert(f.id)
                    && f.pads.iter().all(|p| !p.id.is_nil() && ids.insert(p.id))),
            "Invalid footprint or pad identity"
        );
        ensure!(
            codec::encode_footprints(&s.footprints)? == *doc,
            "Unsupported footprint records · original retained"
        );
    } else {
        codec::editable_symbols(doc)?;
    }
    Ok(())
}

pub(super) fn encoded(
    s: &ProjectState,
    base: &ProjectState,
    pcb: bool,
) -> Result<cfb::NativeDocument> {
    let mut numbers = HashSet::new();
    let doc =
        if pcb {
            for f in &s.footprints.footprints {
                let old = base.footprints.footprints.iter().find(|o| o.id == f.id);
                if old == Some(f) {
                    continue;
                }
                if old.is_none_or(|o| o.name != f.name) {
                    ensure!(
                        valid_name(&f.name)
                            && !s.footprints.footprints.iter().any(|o| o.id != f.id
                                && o.name.trim().eq_ignore_ascii_case(f.name.trim())),
                        "Choose a unique footprint name"
                    );
                }
                numbers.clear();
                for pad in &f.pads {
                    ensure!(
                        valid_name(&pad.number)
                            && numbers.insert(pad.number.trim())
                            && pad.drill >= 0
                            && pad.drill < pad.width.min(pad.height),
                        "Check pad number, drill and size on {}",
                        f.name
                    );
                }
            }
            let doc = codec::encode_footprints(&s.footprints)?;
            ensure!(
                codec::decode_footprints(&doc)? == s.footprints,
                "Cannot preserve footprint data"
            );
            doc
        } else {
            for sym in &s.symbols.symbols {
                let old = base.symbols.symbols.iter().find(|o| o.id == sym.id);
                if old == Some(sym) {
                    continue;
                }
                if old.is_none_or(|o| o.name != sym.name) {
                    ensure!(
                        valid_name(&sym.name)
                            && !s.symbols.symbols.iter().any(|o| o.id != sym.id
                                && o.name.trim().eq_ignore_ascii_case(sym.name.trim())),
                        "Choose a unique Design Item ID"
                    );
                }
                numbers.clear();
                ensure!(
                    sym.pins
                        .iter()
                        .all(|p| valid_name(&p.number) && numbers.insert(p.number.trim())),
                    "Enter unique pin numbers on {}",
                    sym.name
                );
            }
            let doc = codec::encode_symbols(&s.symbols)?;
            ensure!(
                codec::decode_symbols(&doc)? == s.symbols,
                "Cannot preserve symbol data"
            );
            doc
        };
    supported(s, pcb, &doc)?;
    Ok(doc)
}

fn check(s: &ProjectState, id: Id, pcb: bool) -> Result<&str> {
    if pcb {
        let f = s
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == id)
            .context("Footprint removed")?;
        ensure!(
            !f.details.mounting_hole && f.details.physical.is_none() && f.details.step.is_none(),
            "{} has a linked physical model or mounting hole",
            f.name
        );
        Ok(&f.name)
    } else {
        let sym = s
            .symbols
            .symbols
            .iter()
            .find(|x| x.id == id)
            .context("Symbol removed")?;
        ensure!(
            sym.unit.is_none(),
            "{} is multipart · inspect with Properties",
            sym.name
        );
        ensure!(
            !symbol_library::linked(&s.symbols, sym),
            "{} has linked models, shared pins or unsupported pin metadata · inspect with Properties",
            sym.name
        );
        Ok(&sym.name)
    }
}

fn delete(s: &mut ProjectState, ids: &[Id], pcb: bool) -> Result<()> {
    for &id in ids {
        check(s, id, pcb)?;
    }
    let count = if pcb {
        s.footprints.footprints.len()
    } else {
        s.symbols.symbols.len()
    };
    ensure!(ids.len() < count, "Keep at least one library entry");
    if pcb {
        s.footprints.footprints.retain(|f| !ids.contains(&f.id))
    } else {
        s.symbols.symbols.retain(|x| !ids.contains(&x.id))
    }
    Ok(())
}

fn profile(lib: &eda_model::FootprintLibrary) -> Result<eda_model::footprint_view::Profile> {
    let preferred = Preferences::load()?.templates.footprint_default()?;
    lib.resolve_profile(
        preferred
            .or_else(|| lib.profile.clone())
            .unwrap_or_default(),
        None,
    )
    .map_err(anyhow::Error::msg)
}
impl Library {
    pub(super) fn busy(&self) -> bool {
        self.dragging
            || self.place.is_some()
            || self.editor.as_ref().is_some_and(|(_, c)| c.gesture())
            || self.wizard.is_some()
    }

    fn tool(
        &mut self,
        d: &mut Draft,
        lease: &mut Lease,
        request: footprint_library::Request,
    ) -> Result<()> {
        d.authorize(lease)?;
        d.message.clear();
        if matches!(request, footprint_library::Request::Blank) {
            return self.add(d, lease, true);
        }
        self.wizard = Some(layout_tools::Wizard(
            eda_engine::library::packages::Family::Bga.preset(),
            String::new(),
            profile(&d.current().footprints)?,
            Default::default(),
            String::new(),
        ));
        Ok(())
    }
    fn finish(&mut self, d: &mut Draft, lease: &mut Lease, f: eda_model::Footprint) -> Result<()> {
        let lib = &d.current().footprints;
        ensure!(
            valid_name(&f.name)
                && !lib
                    .footprints
                    .iter()
                    .any(|old| old.name.trim().eq_ignore_ascii_case(f.name.trim())),
            "Choose a unique footprint name"
        );
        ensure!(
            Some(profile(lib)?) == f.details.view,
            "Layer defaults changed · cancel and reopen the wizard"
        );
        let mut state = d.current().clone();
        let id = f.id;
        state.footprints.footprints.push(f);
        state
            .footprints
            .validate_views()
            .map_err(anyhow::Error::msg)?;
        self.append(d, lease, state, id)
    }
    fn append(
        &mut self,
        d: &mut Draft,
        lease: &mut Lease,
        state: ProjectState,
        id: Id,
    ) -> Result<()> {
        let checkpoint = d.checkpoint();
        d.commit(state, lease)?;
        self.checkpoint = Some(checkpoint);
        self.dragging = false;
        self.browser.select(id);
        self.editor = Some((id, component_editor::Editor::new()));
        Ok(())
    }
    pub(super) fn checkpoint(&mut self, d: &Draft) {
        self.checkpoint = Some(d.checkpoint());
        self.dragging = false;
    }
    fn cancel(&mut self, d: &mut Draft) {
        if let Some(checkpoint) = self.checkpoint.take() {
            d.rollback(checkpoint);
        }
        self.dragging = false;
        d.message = "Edits cancelled".into();
    }
    fn add(&mut self, d: &mut Draft, lease: &mut Lease, pcb: bool) -> Result<()> {
        let mut state = d.current().clone();
        let id = if pcb {
            let lib = &mut state.footprints;
            let mut f = footprint_library::Editor::blank(lib);
            f.details.view = Some(profile(lib)?);
            let id = f.id;
            lib.footprints.push(f);
            id
        } else {
            let list = &mut state.symbols.symbols;
            let name = (1..)
                .map(|i| format!("Component_{i}"))
                .find(|n| !list.iter().any(|o| o.name.eq_ignore_ascii_case(n)))
                .unwrap();
            let sym = symbol_library::blank(name);
            let id = sym.id;
            list.push(sym);
            id
        };
        self.append(d, lease, state, id)
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, d: &mut Draft, lease: &mut Lease, pcb: bool) {
        let status = if d.message.is_empty() {
            " "
        } else {
            &d.message
        };
        if let Some(wizard) = self.wizard.take() {
            self.wizard = wizard.show(ui.ctx(), true, |part| self.finish(d, lease, part.footprint));
            return;
        }
        ui.horizontal(|ui| {
            if pcb {
                ui.menu_button("Tools", |ui| {
                    footprint_library::tools(ui, &mut self.browser.tools)
                });
            }
            ui.add(egui::Label::new(status).truncate())
                .on_hover_text(status);
        });
        let result = self.controls(ui, d, lease, pcb).and_then(|_| {
            if let Some(request) = self.browser.tools.take() {
                self.tool(d, lease, request)?;
            }
            Ok(())
        });
        if let Err(e) = result {
            d.message = format!("{e:#}");
        }
    }
    fn controls(
        &mut self,
        ui: &mut egui::Ui,
        d: &mut Draft,
        lease: &mut Lease,
        pcb: bool,
    ) -> Result<()> {
        let Some((id, canvas)) = &mut self.editor else {
            let Some((a, ids)) = self.browser.snapshot(ui, d.current(), pcb) else {
                return Ok(());
            };
            d.message.clear();
            if a == Request::Properties {
                return Ok(());
            }
            if a == Request::Place {
                ensure!(
                    !d.dirty(),
                    "Save the library or undo changes before placement"
                );
                ensure!(
                    d.reason.is_none(),
                    "Unsupported library records · cannot snapshot"
                );
                d.check_source(lease)?;
                let symbols = &d.current().symbols.symbols;
                let symbol = symbols
                    .iter()
                    .find(|s| s.id == ids[0])
                    .context("Missing symbol")?;
                self.place = Some(graphical::preferred(symbols, symbol).id);
                return Ok(());
            }
            d.authorize(lease)?;
            match a {
                Request::SetDefault => {
                    let mut s = d.current().clone();
                    let u = s
                        .symbols
                        .symbols
                        .iter()
                        .find(|s| s.id == ids[0])
                        .and_then(|s| s.unit)
                        .context("Missing mode")?;
                    let root = s
                        .symbols
                        .symbols
                        .iter_mut()
                        .find(|s| s.id == u.family)
                        .context("Missing symbol family")?;
                    root.display.placement_style = (u.style != 1).then_some(u.style);
                    d.commit(s, lease)?;
                }
                Request::Delete => {
                    let mut s = d.current().clone();
                    let names = ids
                        .iter()
                        .map(|&id| Ok(format!("{} · {id}", check(&s, id, pcb)?)))
                        .collect::<Result<Vec<_>>>()?;
                    delete(&mut s, &ids, pcb)?;
                    if rfd::MessageDialog::new()
                        .set_title("Delete library entries?")
                        .set_description(names.join("\n"))
                        .set_buttons(rfd::MessageButtons::OkCancelCustom(
                            "Delete".into(),
                            "Cancel".into(),
                        ))
                        .show()
                        == rfd::MessageDialogResult::Custom("Delete".into())
                    {
                        d.commit(s, lease)?;
                    }
                }
                Request::Add => self.add(d, lease, pcb)?,
                Request::Edit => {
                    check(d.current(), ids[0], pcb)?;
                    self.checkpoint(d);
                    self.browser.select(ids[0]);
                    self.editor = Some((ids[0], component_editor::Editor::new()));
                }
                _ => (),
            }
            return Ok(());
        };
        let id = *id;
        if check(d.current(), id, pcb).is_err() {
            self.editor = None;
            return Ok(());
        }
        let mut s = d.current().clone();
        let mut done = false;
        let mut cancel = false;
        let mut add = false;
        ui.horizontal_wrapped(|ui| {
            done = ui.button("Back to Library").clicked();
            add = ui.button("Add").clicked();
            cancel = ui.button("Cancel Edits").clicked();
            if !pcb {
                ui.label("Design Item ID");
                ui.text_edit_singleline(
                    &mut s
                        .symbols
                        .symbols
                        .iter_mut()
                        .find(|x| x.id == id)
                        .unwrap()
                        .name,
                );
            }
            ui.small(id.to_string());
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            if pcb {
                let mut defs = s.footprints.clone();
                let single = defs.footprints.len() == 1;
                if single {
                    defs.profile = None
                }
                let f = s
                    .footprints
                    .footprints
                    .iter_mut()
                    .find(|f| f.id == id)
                    .unwrap();
                let old = f.details.view.clone();
                canvas.standalone(ui, f, &defs);
                if single && old != f.details.view
                    || ui
                        .button("Use current settings as library default")
                        .clicked()
                {
                    s.footprints.profile = Some(f.details.view.clone().unwrap_or_default())
                }
                if let Some(request) = canvas.request.take() {
                    self.browser.tools = Some(request);
                }
            } else {
                let sym = s.symbols.symbols.iter_mut().find(|x| x.id == id).unwrap();
                add |= canvas.symbol(ui, sym, &mut s.symbols.view, false);
            }
        });
        let down = ui.input(|i| i.pointer.primary_down());
        if s != *d.current() {
            d.edit_entry(s, lease, self.dragging)?;
            self.dragging = down;
            d.message.clear();
        }
        if !down {
            self.dragging = false
        }
        if cancel {
            self.cancel(d);
            done = true;
        }
        if done {
            self.checkpoint = None;
            self.editor = None;
            self.browser.select(id)
        }
        if add {
            self.add(d, lease, pcb)?
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_identity_delete_and_adoption() -> Result<()> {
        for pcb in [false, true] {
            let root =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/power_io_hierarchical");
            let dir = tempfile::tempdir()?;
            let name = if pcb {
                "footprints.edapcblib"
            } else {
                "symbols.edaschlib"
            };
            let old = dir.path().join(name);
            let new = dir.path().join(format!("new-{name}"));
            std::fs::copy(root.join(name), &old)?;
            let mut tab = Snapshot::read(&old)?;
            let d = tab.draft.as_mut().unwrap();
            let l = &mut tab.lease;
            let before = d.current().clone();
            let mut changed = before.clone();
            let (first, id) = if pcb {
                let fs = &mut changed.footprints.footprints;
                fs[1].name = fs[0].name.clone();
                fs[1].pads[0].width += 1;
                (fs[0].id, fs[1].id)
            } else {
                let syms = &mut changed.symbols.symbols;
                syms[1].name = syms[0].name.clone();
                syms[1].pins[0].name = "New".into();
                (syms[0].id, syms[1].id)
            };
            d.commit(changed.clone(), l)?;
            assert!(d.publish(l, Some(&new), false).is_err());
            assert!(!new.exists());
            if pcb {
                changed.footprints.footprints[1].name = "Unique".into()
            } else {
                changed.symbols.symbols[1].name = "Unique".into()
            }
            d.commit(changed.clone(), l)?;
            assert!(Lease::acquire(&old, true).is_err());
            d.publish(l, Some(&new), false)?;
            assert!(!d.dirty());
            assert_eq!(l.path, new.canonicalize()?);
            assert!(Lease::acquire(&old, true).is_ok());
            assert!(Lease::acquire(&new, true).is_err());
            d.travel(false, l)?;
            assert!(d.dirty());
            d.travel(true, l)?;
            assert!(!d.dirty());
            let mut removed = d.current().clone();
            delete(&mut removed, &[first, id], pcb)?;
            d.commit(removed, l)?;
            d.publish(l, None, false)?;
            d.travel(false, l)?;
            d.publish(l, None, false)?;
            drop(tab);
            let reopened = Snapshot::read(&new)?.draft.unwrap();
            if pcb {
                assert_eq!(
                    reopened.current().footprints.footprints,
                    changed.footprints.footprints
                );
                assert_eq!(
                    codec::decode_footprints(&cfb::read(&old)?)?,
                    before.footprints
                );
            } else {
                assert_eq!(reopened.current().symbols.symbols, changed.symbols.symbols);
                assert_eq!(codec::decode_symbols(&cfb::read(&old)?)?, before.symbols);
            }
        }
        Ok(())
    }
    #[test]
    fn cancel_restores_preexisting_redo_and_post_save_as_history() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let old = dir.path().join("old.edaschlib");
        let fresh = dir.path().join("Fresh.edaschlib");
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/power_io_hierarchical");
        std::fs::copy(root.join("symbols.edaschlib"), &old)?;
        let mut tab = Snapshot::read(&old)?;
        let Content::Library(lib) = &mut tab.data else {
            unreachable!()
        };
        let d = tab.draft.as_mut().unwrap();
        let l = &mut tab.lease;
        let original = d.current().clone();
        lib.add(d, l, false)?;
        d.publish(l, Some(&fresh), false)?;
        lib.checkpoint(d);
        let saved = d.current().clone();
        let mut discarded = saved.clone();
        discarded.symbols.symbols.last_mut().unwrap().name = "DropIt".into();
        d.commit(discarded.clone(), l)?;
        lib.cancel(d);
        assert!(!d.dirty());
        d.travel(false, l)?;
        assert_eq!(d.current(), &original);
        // A second editing session starts in the middle of the history.
        lib.checkpoint(d);
        d.commit(discarded, l)?;
        lib.cancel(d);
        assert_eq!(d.current(), &original);
        d.travel(true, l)?;
        assert_eq!(d.current(), &saved);
        assert!(!d.dirty());
        assert!(d.travel(true, l).is_err());
        Ok(())
    }
    #[test]
    fn mixed_locked_selection_is_atomic() {
        let mut state = eda_engine::fixture::power_io();
        let a = state.symbols.symbols[0].id;
        let b = state.symbols.symbols[1].id;
        state.symbols.symbols[1].pins[0].shared = true;
        let original = state.clone();
        assert!(delete(&mut state, &[a, b], false).is_err());
        assert_eq!(state, original);
    }
    #[test]
    fn wizard_appends_only_to_its_library_and_preserves_profile() -> Result<()> {
        use eda_engine::library::packages;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Local.edapcblib");
        let other = dir.path().join("Peer.edapcblib");
        let mut view = eda_model::footprint_view::Profile::default();
        view.standard[0].color = [1, 2, 3];
        let mut source = eda_model::FootprintLibrary {
            id: Id::new_v4(),
            profile: Some(view.clone()),
            ..Default::default()
        };
        source
            .footprints
            .push(footprint_library::Editor::blank(&source));
        let before = codec::encode_footprints(&source)?;
        cfb::write(&path, &before)?;
        cfb::write(&other, &before)?;
        let mut tab = Snapshot::read(&path)?;
        let peer = Snapshot::read(&other)?;
        let Content::Library(lib) = &mut tab.data else {
            unreachable!()
        };
        let d = tab.draft.as_mut().unwrap();
        let l = &mut tab.lease;
        lib.tool(d, l, footprint_library::Request::Wizard)?;
        let mut wizard = lib.wizard.take().unwrap();
        assert_eq!(wizard.2, view);
        wizard.0.pitch_um = 0;
        assert!(packages::generate(&wizard.0).is_err());
        drop(wizard);
        assert!(!d.dirty());
        lib.tool(d, l, footprint_library::Request::Wizard)?;
        let wizard = lib.wizard.take().unwrap();
        let mut f = packages::generate(&wizard.0)?.footprint;
        assert_eq!(f.pads.len(), 36);
        assert!(lib.finish(d, l, f.clone()).is_err());
        f.details.view = Some(wizard.2);
        lib.finish(d, l, f.clone())?;
        assert!(lib.finish(d, l, f.clone()).is_err());
        assert_eq!(d.current().footprints.footprints.len(), 2);
        d.travel(false, l)?;
        assert!(!d.dirty());
        d.travel(true, l)?;
        d.publish(l, None, false)?;
        drop(tab);
        let reopened = Snapshot::read(&path)?.draft.unwrap();
        assert_eq!(
            reopened.current().footprints.footprints,
            [source.footprints[0].clone(), f]
        );
        assert_eq!(reopened.current().footprints.profile, Some(view));
        assert!(!peer.dirty());
        assert_eq!(cfb::read(&other)?, before);
        Ok(())
    }
}
