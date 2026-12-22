//! Source names in setup files use one-based row numbers. References belong
//! to the original source, even when a preceding row is removed.
use super::*;

pub(super) const WAVEFORM: &str =
    "Clear this waveform selection before changing source type, disabling or removing.";
fn trace(i: usize) -> String {
    format!("I(V{}) [A]", i + 1)
}
fn sweep(i: usize) -> String {
    format!("Source {} DC", i + 1)
}

pub(super) fn dependency(setup: &Setup, i: usize) -> Option<&'static str> {
    let label = trace(i);
    if setup.dc_checks.iter().any(|c| c.trace == label) {
        Some("Source in use · remove its DC reference check first.")
    } else if setup.limits.iter().any(|l| l.trace == label) {
        Some("Source in use · remove its operating limit first.")
    } else if setup.sweep.as_ref().is_some_and(|s| s.target == sweep(i)) {
        Some("Source in use · change or disable the sweep first.")
    } else if setup.waveforms.contains(&label) {
        Some(WAVEFORM)
    } else {
        None
    }
}

// Digital buses expand after the independent sources, one drive per bit.
fn source_count(setup: &Setup) -> usize {
    setup.sources.len() + setup.buses.iter().map(|b| b.nets.len()).sum::<usize>()
}

fn remap(setup: &mut Setup, old: usize, new: usize) {
    let key = trace(old);
    for name in setup
        .waveforms
        .iter_mut()
        .chain(setup.limits.iter_mut().map(|l| &mut l.trace))
        .chain(setup.dc_checks.iter_mut().map(|c| &mut c.trace))
    {
        if *name == key {
            *name = trace(new);
        }
    }
    if let Some(s) = &mut setup.sweep
        && s.target == sweep(old)
    {
        s.target = sweep(new);
    }
}

impl Dashboard {
    pub(super) fn append_source(&mut self, current: bool) {
        self.page = 1;
        for old in (self.setup.sources.len()..source_count(&self.setup)).rev() {
            remap(&mut self.setup, old, old + 1);
        }

        self.setup.sources.push(Source {
            current,
            negative: self.setup.ground.clone(),
            ..Default::default()
        });
        self.refresh_source_traces();
        self.message = "Choose source terminals and verify before running".into();
    }

    pub(super) fn forget_source_waveform(&mut self, i: usize) {
        let label = trace(i);
        self.setup.waveforms.retain(|name| name != &label);
        self.refresh_source_traces();
    }
    fn refresh_source_traces(&mut self) {
        self.invalidate();
        self.stacked = self.setup.waveforms.iter().skip(1).cloned().collect();
    }
    pub(super) fn remove_source(&mut self, i: usize) {
        if dependency(&self.setup, i).is_some() {
            return;
        }
        // Walk forwards when shifting down so a renamed row is not visited twice.
        for old in i + 1..source_count(&self.setup) {
            remap(&mut self.setup, old, old - 1);
        }
        self.setup.sources.remove(i);
        self.fields.remove_source(i + 1);
        self.refresh_source_traces();
    }
}

#[test]
fn removing_source_cannot_reassign_checks_to_a_different_drive() {
    let mut d = Dashboard::default();
    d.setup.sources[0].positive = "LED_A".into();
    d.setup.sources.push(Source {
        positive: "+5V".into(),
        dc: 4.,
        ..Default::default()
    });
    d.setup.dc_checks.push(sim::DcCheck {
        trace: trace(0),
        expected: 0.,
        tolerance: 1e-6,
        source: "control".into(),
    });
    d.remove_source(0);
    assert_eq!(d.setup.sources[0].positive, "LED_A");
    d.setup.dc_checks[0].trace = trace(1);
    d.setup.limits.push(sim::analysis::Limit {
        trace: trace(1),
        min: 0.,
        max: 1.,
    });
    d.setup.sweep = Some(sim::analysis::Sweep {
        target: sweep(1),
        ..Default::default()
    });
    d.setup.waveforms = vec!["net [V]".into(), trace(1)];
    d.remove_source(0);
    assert_eq!(d.setup.sources[0].positive, "+5V");
    assert_eq!(d.setup.dc_checks[0].trace, trace(0));
    assert_eq!(d.setup.limits[0].trace, trace(0));
    assert_eq!(d.setup.sweep.as_ref().unwrap().target, sweep(0));
    assert_eq!(d.setup.waveforms[1], trace(0));
    assert!(d.stacked.contains(&trace(0)));
    d.setup.dc_checks.clear();
    assert!(dependency(&d.setup, 0).unwrap().contains("limit"));
    d.setup.limits.clear();
    assert!(dependency(&d.setup, 0).unwrap().contains("sweep"));
    d.setup.sweep = None;
    assert_eq!(dependency(&d.setup, 0), Some(WAVEFORM));
    d.forget_source_waveform(0);
    d.remove_source(0);
    assert!(d.setup.sources.is_empty());
}

#[test]
fn adding_and_removing_a_source_preserves_generated_bus_current_references() {
    let mut d = Dashboard::default();
    d.setup.buses.push(sim::digital::Bus {
        nets: vec!["A".into(), "B".into()],
        reference: "GND".into(),
        low: 0.,
        high: 3.,
        period: 0.001,
        words: "00 01".into(),
    });
    d.setup.waveforms = vec![trace(1), trace(2)];
    let original = d.setup.clone();
    d.append_source(false);
    assert_eq!(d.setup.waveforms, [trace(2), trace(3)]);
    d.remove_source(1);
    assert_eq!(d.setup, original);
}
