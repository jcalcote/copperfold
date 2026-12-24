//! Source names in setup files use one-based row numbers. References belong
//! to the original source, even when a preceding row is removed.
use super::*;

pub(super) fn mode(s: &Source) -> usize {
    if s.pulse {
        1
    } else if s.sine {
        2
    } else if !s.pattern.is_empty() {
        3
    } else {
        0
    }
}

pub(super) fn set_mode(s: &mut Source, k: usize) {
    s.pulse = k == 1;
    s.sine = k == 2;
    if k != 3 {
        s.pattern.clear()
    } else if s.pattern.is_empty() {
        s.pattern = "0101".into()
    }
}

#[test]
fn waveform_transitions() {
    for from in 0..4 {
        for to in 0..4 {
            let mut s = Source::default();
            set_mode(&mut s, from);
            if from == 3 {
                s.pattern = "00110".into()
            }
            set_mode(&mut s, to);
            assert_eq!(mode(&s), to);
            assert_eq!(s.pulse, to == 1);
            assert_eq!(s.sine, to == 2);
            assert_eq!(
                s.pattern,
                match (from, to) {
                    (3, 3) => "00110",
                    (_, 3) => "0101",
                    _ => "",
                }
            );
        }
    }
}

pub(super) const WAVEFORM: &str = "Forget this waveform before changing or removing the drive.";
fn trace(i: usize) -> String {
    format!("I(V{}) [A]", i + 1)
}
fn sweep(i: usize) -> String {
    format!("Source {} DC", i + 1)
}

pub(super) fn variation_target(setup: &Setup, i: usize) -> bool {
    let key = sweep(i);
    setup.variation.rows.iter().any(|r| r.target == key)
        || setup.variation.overrides.contains_key(&key)
}
pub(super) fn dependency(setup: &Setup, i: usize) -> Option<&'static str> {
    let label = trace(i);
    if let Some(source) = setup.sources.get(i) {
        let name = source.name(i);
        if setup
            .sources
            .iter()
            .any(|s| matches!(&s.drive.control,Some(sim::drives::Control::Current(n)) if *n==name))
        {
            return Some("Source in use · change the current controller first.");
        }
    }
    if variation_target(setup, i) {
        return Some(
            "Source in use · change the Parameter Sweep row or remove its Monte Carlo override first.",
        );
    }
    if setup.dc.iter().any(|r| r.target == sweep(i)) {
        return Some("Source in use · change the DC Sweep target first.");
    }
    if references_source(setup, i) {
        return Some("Source in use · change its output expression first.");
    }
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

fn references_source(setup: &Setup, i: usize) -> bool {
    let key = format!("i(v{})", i + 1);
    setup.outputs.values().flatten().any(|o| {
        [&o.x, &o.y].iter().any(|expr| {
            expr.to_ascii_lowercase()
                .replace(char::is_whitespace, "")
                .contains(&key)
        })
    })
}
// Digital buses expand after the independent sources, one drive per bit.
fn source_count(setup: &Setup) -> usize {
    setup.sources.len() + setup.buses.iter().map(|b| b.nets.len()).sum::<usize>()
}

fn remap(setup: &mut Setup, old: usize, new: usize) {
    let key = trace(old);
    for r in &mut setup.variation.rows {
        if r.target == sweep(old) {
            r.target = sweep(new)
        }
    }
    if let Some(value) = setup.variation.overrides.remove(&sweep(old)) {
        setup.variation.overrides.insert(sweep(new), value);
    }
    for r in &mut setup.dc {
        if r.target == sweep(old) {
            r.target = sweep(new);
        }
    }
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
    // The editor only grows and trims at the right edge of a bus. Shift
    // subsequent labels in collision-free order, including disabled slots.
    pub(super) fn resize_drives(&mut self, start: usize, old: usize, new: usize) -> bool {
        let count = source_count(&self.setup);
        if new != old && (start + old..count).any(|i| references_source(&self.setup, i)) {
            self.message =
                "Source renumbering would change an output expression · edit it first".into();
            return false;
        }
        if new > old {
            // A saved reference beyond the previous end has no known owner.
            for i in count..count + (new - old) {
                if let Some(reason) = dependency(&self.setup, i) {
                    self.message = format!("Missing V{} · {reason}", i + 1);
                    return false;
                }
            }
            for i in (start + old..count).rev() {
                remap(&mut self.setup, i, i + (new - old));
            }
        } else if old > new {
            for i in start + new..start + old {
                if let Some(reason) = dependency(&self.setup, i) {
                    self.message = format!("V{} · {reason}", i + 1);
                    return false;
                }
            }
            for i in start + old..count {
                remap(&mut self.setup, i, i - (old - new));
            }
        }
        true
    }

    pub(super) fn bus_start(&self, index: usize) -> usize {
        self.setup.sources.len()
            + self.setup.buses[..index]
                .iter()
                .map(|b| b.nets.len())
                .sum::<usize>()
    }

    pub(super) fn edit_bus(&mut self, index: usize, next: Option<sim::digital::Bus>) {
        let start = self.bus_start(index);
        let previous = self.setup.buses.get(index);
        if let (Some(a), Some(b)) = (previous, &next) {
            for (bit, (old, new)) in a.nets.iter().zip(&b.nets).enumerate() {
                if (a.reference != b.reference || old != new)
                    && let Some(reason) = dependency(&self.setup, start + bit)
                {
                    self.message = format!("V{} · {reason}", start + bit + 1);
                    return;
                }
            }
        }
        let old = previous.map_or(0, |b| b.nets.len());
        let new = next.as_ref().map_or(0, |b| b.nets.len());
        if !self.resize_drives(start, old, new) {
            return;
        }
        match next {
            Some(bus) if index == self.setup.buses.len() => self.setup.buses.push(bus),
            Some(bus) => self.setup.buses[index] = bus,
            None => {
                self.setup.bus_files = std::mem::take(&mut self.setup.bus_files)
                    .into_iter()
                    .filter(|(k, _)| *k != index)
                    .map(|(k, v)| (if k > index { k - 1 } else { k }, v))
                    .collect();
                self.editor.files = std::mem::take(&mut self.editor.files)
                    .into_iter()
                    .filter(|(k, _)| *k != index)
                    .map(|(k, v)| (if k > index { k - 1 } else { k }, v))
                    .collect();
                self.setup.buses.remove(index);
                if index < self.fields.buses.len() {
                    self.fields.buses.remove(index);
                }
            }
        }
        self.refresh_source_traces();
    }

    #[cfg(test)]
    pub(super) fn append_source(&mut self, current: bool) {
        self.page = 1;
        if !self.resize_drives(self.setup.sources.len(), 0, 1) {
            return;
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
        if !self.resize_drives(i, 1, 0) {
            return;
        }
        if i + 1 < self.setup.sources.len() {
            self.setup.pin_names();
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

#[cfg(test)]
mod bus_edits {
    use super::*;
    use sim::digital::Bus;

    fn bus(lines: &[&str]) -> Bus {
        Bus {
            nets: lines.iter().map(|s| s.to_string()).collect(),
            reference: "GND".into(),
            low: 0.,
            high: 3.3,
            period: 0.001,
            words: "1".repeat(lines.len()),
        }
    }

    #[test]
    fn consecutive_edits_keep_loaded_line_identity_without_a_plot() {
        let mut d = Dashboard::default();
        d.setup.sources[0].positive = "VCC".into();
        d.setup.sweep = Some(sim::analysis::Sweep {
            target: sweep(0),
            ..Default::default()
        });
        d.setup.buses = vec![bus(&["EN"]), bus(&["A", "B"])];
        d.setup.waveforms = vec![trace(3), trace(2)];
        for i in [2, 3] {
            d.setup.limits.push(sim::analysis::Limit {
                trace: trace(i),
                min: -(i as f64) * 1e-3,
                max: 0.,
            });
        }
        d.setup.dc_checks.push(sim::DcCheck {
            trace: trace(3),
            expected: -0.003,
            tolerance: 1e-6,
            source: "B".into(),
        });
        let check = |d: &Dashboard, a: usize| {
            let b = a + 1;
            assert_eq!(d.setup.waveforms, [trace(b), trace(a)]);
            assert!(d.stacked.contains(&trace(a)));
            assert_eq!(d.setup.limits[0].trace, trace(a));
            assert_eq!(d.setup.limits[0].min, -0.002);
            assert_eq!(d.setup.limits[1].trace, trace(b));
            assert_eq!(d.setup.limits[1].min, -0.003);
            assert_eq!(d.setup.dc_checks[0].trace, trace(b));
            assert_eq!(d.setup.sweep.as_ref().unwrap().target, sweep(0));
            assert!(d.plot.is_none());
        };
        d.edit_bus(0, Some(bus(&["EN", "X"])));
        check(&d, 3);
        d.append_source(true);
        d.setup.sources[1].enabled = false;
        check(&d, 4);
        d.edit_bus(0, None);
        check(&d, 2);
        d.remove_source(1);
        check(&d, 1);
        let before = d.setup.clone();
        let mut shifted = bus(&["A", "B"]);
        shifted.reference = "REF".into();
        for edit in [
            None,
            Some(shifted),
            Some(bus(&["A"])),
            Some(bus(&["B", "A"])),
            Some(bus(&["C", "B"])),
        ] {
            d.edit_bus(0, edit);
            assert_eq!(d.setup, before);
        }
        let mut changed = bus(&["A", "B"]);
        changed.words = "10 01".into();
        changed.high = 5.;
        changed.period = 0.002;
        d.edit_bus(0, Some(changed.clone()));
        assert_eq!(d.setup.buses[0], changed);
        check(&d, 1);
        d.setup.dc_checks.clear();
        d.setup.limits.pop();
        d.edit_bus(0, Some(bus(&["A"])));
        assert_eq!(d.setup.buses[0], changed);
        d.forget_source_waveform(2);
        d.edit_bus(0, Some(bus(&["A"])));
        d.edit_bus(1, Some(bus(&["C"])));
        assert_eq!(d.setup.waveforms, [trace(1)]);
        assert_eq!(d.setup.buses[1].nets, ["C"]);
        assert_eq!(d.setup.limits[0].trace, trace(1));
    }

    #[test]
    fn vacant_labels_cannot_acquire_an_unrelated_drive() {
        let mut d = Dashboard::default();
        d.setup.buses.push(bus(&["EN"]));
        d.setup.waveforms = vec![trace(1), trace(2)];
        let before = d.setup.clone();
        d.append_source(false);
        d.edit_bus(0, Some(bus(&["EN", "B"])));
        d.edit_bus(1, Some(bus(&["B"])));
        assert_eq!(d.setup, before);
        d.forget_source_waveform(2);
        d.append_source(false);
        assert_eq!(d.setup.waveforms, [trace(2)]);
        d.setup.sweep = Some(sim::analysis::Sweep {
            target: sweep(4),
            ..Default::default()
        });
        d.edit_bus(1, Some(bus(&["B", "C"])));
        assert_eq!(d.setup.buses.len(), 1);
    }
}

#[test]
fn variation_references_keep_original_source_slots() {
    let mut d = Dashboard::default();
    d.setup.sources.push(Source {
        positive: "in".into(),
        ..Default::default()
    });
    d.setup.variation.rows.push(sim::variation::Row {
        target: sweep(1),
        enabled: false,
        ..Default::default()
    });
    d.setup.variation.overrides.insert(sweep(1), None);
    d.remove_source(1);
    assert_eq!(d.setup.sources.len(), 2);
    d.remove_source(0);
    assert_eq!(d.setup.sources.len(), 1);
    assert_eq!(d.setup.variation.rows[0].target, sweep(0));
    assert_eq!(d.setup.variation.overrides.get(&sweep(0)), Some(&None));
    d.setup.variation.rows.clear();
    d.remove_source(0);
    assert_eq!(d.setup.sources.len(), 1);
}
