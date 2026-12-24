use super::*;

impl Dashboard {
    pub(super) fn dirty(&self) -> bool {
        self.source_pending()
            || self.review.pending()
            || self.setup != self.saved_setup
            || self.fields.error().is_some()
            || !self.waveforms_saved()
    }

    pub(in crate::desktop::ui) fn confirm_leave(&mut self) -> bool {
        self.stop_worker();
        if !self.data.confirm() {
            return false;
        }
        self.confirm_setup()
    }
    fn confirm_setup(&mut self) -> bool {
        if !self.dirty() {
            return true;
        }
        let description = format!(
            "Save changes to {} separately?\nYes — Save setup as…\nNo — Discard changes on replacement or close\nCancel — Keep editing",
            self.file.display()
        );
        match rfd::MessageDialog::new()
            .set_title("Unsaved simulation setup")
            .set_description(description)
            .set_buttons(rfd::MessageButtons::YesNoCancel)
            .show()
        {
            rfd::MessageDialogResult::Yes => self.save_as(),
            rfd::MessageDialogResult::No => true,
            _ => false,
        }
    }
    pub(super) fn open_setup(&mut self, path: PathBuf) {
        if self.confirm_setup() {
            self.read(path);
        }
    }
    pub(super) fn read(&mut self, path: PathBuf) -> bool {
        // Do not discard the old experiment if the read fails.
        self.invalidate();
        self.run = false;
        match sim::load(&path) {
            Ok(s) => {
                self.load_error = None;
                self.saved_setup = s.clone();
                self.setup = s;
                self.studies = Default::default();
                self.circuit.mismatch = true;
                if self.targets.circuit.scope != self.setup.scope {
                    self.targets = Default::default();
                    self.parts.clear();
                }
                self.circuit.checked = None;
                self.circuit.details.clear();
                self.circuit.stale = false;
                self.fields = Default::default();
                self.review = Default::default();
                self.editor = Default::default();
                self.stacked = self.setup.waveforms.iter().skip(1).cloned().collect();
                self.hidden = false;
                self.cancel_probe();
                self.locate = None;
                self.file = path;
                self.page = 0;
                self.message = "Setup loaded. Review scope and sources.".into();
                true
            }
            Err(e) => {
                self.load_error = Some(format!(
                    "Cannot load {} · {e:#} · current setup retained",
                    path.display()
                ));
                self.message.clear();
                false
            }
        }
    }

    pub(super) fn check_saved_studies(&self) -> anyhow::Result<()> {
        if self.setup.variation.active()
            || self.setup.sweep.is_some()
            || !self.setup.limits.is_empty()
        {
            for (a, result) in self.prepare_studies(self.setup.analyses()) {
                result.map_err(|e| anyhow::anyhow!("{} · {e:#}", a.title()))?;
            }
        }
        Ok(())
    }
    pub(super) fn save_as(&mut self) -> bool {
        if self.circuit.mismatch
            || self.setup.scope != self.targets.circuit.scope
            || !self.targets.circuit.errors.is_empty()
        {
            self.message = "Resolve the target before saving".into();
        } else if self.source_pending() {
            self.message = "Finish or discard pending source edits before saving".into();
        } else if self.review.pending() {
            self.message = "Apply or Cancel model drafts before saving".into();
        } else if let Some(msg) = self.fields.error() {
            self.message = msg;
        } else if let Err(error) = self.check_saved_studies() {
            self.message = format!("{error:#}");
        } else if let Some(p) = rfd::FileDialog::new()
            .set_directory(
                self.file
                    .parent()
                    .unwrap_or_else(|| std::path::Path::new(".")),
            )
            .add_filter("Simulation", &eda_format::native::SIMULATION.0)
            .set_file_name(self.file.file_name().unwrap_or_default().to_string_lossy())
            .save_file()
        {
            let mut setup = self.setup.clone();
            for name in setup.active_nets() {
                if !setup.endpoints.contains_key(&name)
                    && !self.targets.endpoint_issue(&setup, &name)
                {
                    self.targets.rebind(&mut setup, &name);
                }
            }
            if let Some(names) = self.waveforms() {
                setup.waveforms = names;
            }
            match sim::save(&p, &setup) {
                Ok(()) => {
                    self.load_error = None;
                    self.saved_setup = setup.clone();
                    self.setup = setup;
                    self.file = p;
                    self.message = "Saved simulation setup".into();
                    return true;
                }
                Err(e) => self.message = format!("Cannot save {} · {e:#}", p.display()),
            }
        } else {
            return false;
        }
        rfd::MessageDialog::new()
            .set_title("Simulation setup was not saved")
            .set_description(&self.message)
            .set_level(rfd::MessageLevel::Error)
            .show();
        false
    }
}

#[test]
fn failed_read_retains_edits_and_detaches_previous_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.edasim");
    std::fs::write(&path, "{\"sources\":[{\"unknown\":0}]}").unwrap();
    let mut d = Dashboard::default();
    d.append_source(true);
    let edited = d.setup.clone();
    d.worker = Some(std::thread::spawn(|| anyhow::bail!("stale result")));
    d.run = true;
    assert!(!d.read(path.clone()));
    assert!(d.dirty() && !d.run && d.worker.is_none());
    assert_eq!(d.setup, edited);
    assert!(d.load_error.unwrap().contains("broken.edasim"));
}
