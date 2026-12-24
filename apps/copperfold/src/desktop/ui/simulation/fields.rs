use super::*;

/// Keep incomplete edits outside the serializable setup. Block Verify, Run
/// and Save until all fields are valid, including on other dashboard pages.
#[derive(Default)]
pub(super) struct Fields {
    pub(super) models: HashMap<usize, models::Draft>,
    pub(super) sweep: Numbers,
    pub(super) buses: Vec<Numbers>,
    pub(super) dc: Vec<Numbers>,
    pub(super) ac: Numbers,
    pub(super) tran: Numbers,
    pub(super) limits: Vec<Numbers>,
}

#[derive(Default)]
pub(super) struct Numbers {
    text: HashMap<(usize, &'static str), String>,
    invalid: BTreeSet<(usize, &'static str)>,
}
fn display(value: f64) -> String {
    let exact = value.to_string();
    if exact.len() <= 8 {
        return exact;
    }
    format!("{value:.3e}")
}

impl Fields {
    pub(super) fn remove_model(&mut self, row: usize) {
        self.models = std::mem::take(&mut self.models)
            .into_iter()
            .filter(|(i, _)| *i != row)
            .map(|(i, d)| (if i > row { i - 1 } else { i }, d))
            .collect();
    }

    pub(super) fn error(&self) -> Option<String> {
        self.common_error()
            .or_else(|| self.study_error(Analysis::Ac))
            .or_else(|| self.study_error(Analysis::Transient))
            .or_else(|| self.study_error(Analysis::DcSweep))
    }
    pub(super) fn study_error(&self, a: Analysis) -> Option<String> {
        let field = match a {
            Analysis::OperatingPoint => None,
            Analysis::DcSweep => self.dc.iter().find_map(|r| r.invalid.first()),
            Analysis::Transient => self.tran.invalid.first(),
            Analysis::Ac => self.ac.invalid.first(),
        };
        field.map(|(_, name)| format!("{} · invalid {name}", a.title()))
    }
    pub(super) fn common_error(&self) -> Option<String> {
        self.models
            .values()
            .find_map(models::Draft::blocked)
            .or_else(|| self.invalid_fields())
    }
    pub(super) fn invalid_fields(&self) -> Option<String> {
        if let Some(error) = self.models.values().find_map(|d| d.error.clone()) {
            return Some(error);
        }
        if let Some((_, name)) = self
            .sweep
            .invalid
            .first()
            .or_else(|| self.buses.iter().find_map(|b| b.invalid.first()))
            .or_else(|| self.limits.iter().find_map(|l| l.invalid.first()))
        {
            return Some(format!("Invalid {name} · check Sources & probes"));
        }
        None
    }
    pub(super) fn remove_source(&mut self, row: usize) {
        self.ac.remove_source(row);
    }
}

impl Numbers {
    pub(super) fn valid(&self) -> bool {
        self.invalid.is_empty()
    }
    fn remove_source(&mut self, row: usize) {
        let shift = |(i, k)| {
            if i == row {
                None
            } else {
                Some((if i > row { i - 1 } else { i }, k))
            }
        };
        self.text = std::mem::take(&mut self.text)
            .into_iter()
            .filter_map(|(key, v)| Some((shift(key)?, v)))
            .collect();
        self.invalid = std::mem::take(&mut self.invalid)
            .into_iter()
            .filter_map(shift)
            .collect();
    }

    pub(super) fn number(
        &mut self,
        ui: &mut egui::Ui,
        row: usize,
        name: &'static str,
        value: &mut f64,
    ) {
        let key = (row, name);
        let text = self.text.entry(key).or_insert_with(|| display(*value));
        ui.label(name);
        let response = ui.add(
            egui::TextEdit::singleline(text)
                .id_salt(key)
                .desired_width(82.),
        );
        if response.changed() {
            let valid = sim::spice::analysis_number(text)
                .ok()
                .filter(|v| match name {
                    "Points / decade" | "Points / octave" | "Total points" | "Periods"
                    | "Points / period" => v.fract() == 0. && (1.0..=65535.).contains(v),
                    "Frequency (Hz)" => (1e-15..=1e18).contains(v),
                    "Period (s)" => (1e-18..=1e15).contains(v),
                    "Runs" => v.fract() == 0. && (2.0..=64.).contains(v),
                    "Seed" => v.fract() == 0. && (0.0..=u32::MAX as f64).contains(v),
                    _ => true,
                });
            if let Some(v) = valid {
                *value = v;
                self.invalid.remove(&key);
            } else {
                self.invalid.insert(key);
            }
        } else if response.gained_focus() && !self.invalid.contains(&key) {
            // Re-enter with the exact number. Never write the rounded display back.
            *text = value.to_string();
        }
        if !self.invalid.contains(&key) {
            if !response.has_focus() {
                self.text.remove(&key);
            }
        } else {
            ui.colored_label(Color32::RED, "Invalid");
        }
    }
}

#[test]
fn small_committed_values_are_readable() {
    for (raw, expected) in [("100n", "1.000e-7"), ("60u", "6.000e-5")] {
        assert_eq!(display(sim::spice::analysis_number(raw).unwrap()), expected);
    }
}
