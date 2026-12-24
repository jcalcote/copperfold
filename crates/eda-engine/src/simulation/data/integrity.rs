//! Verify evidence against the acquisition settings before opening or
//! replacing a document. Never run solver code or read external models.
use super::*;

impl Capture {
    pub(super) fn check_inputs(&self) -> Result<()> {
        let s = &self.setup;
        let parts = &self.catalog;
        ensure!(
            parts.len() <= 1000
                && parts.keys().all(|name| s
                    .parts
                    .iter()
                    .any(|b| !b.instance.excluded && &b.reference == name)),
            "Unrelated or excessive capture catalog"
        );
        // Recompile the frozen active study purely numerically. This
        // verifies targets, ordering, all decks and requested probes.
        let deck = compile_deck(parts, s)?;
        ensure!(
            deck.expected() == self.expected && deck.inputs() == self.decks,
            "Captured inputs do not match the study"
        );
        let mut outputs = deck
            .labels
            .values()
            .filter(|k| !deck.disabled.contains(*k))
            .cloned()
            .collect::<BTreeSet<_>>();
        outputs.extend(deck.pin_power.iter().map(|(_, _, k)| k.clone()));
        for (p, d) in self.passes.iter().zip(
            std::iter::once(&deck)
                .chain(&deck.more)
                .step_by(deck.dc_axis.len().max(1)),
        ) {
            ensure!(
                p.varied == d.varied,
                "Parameter values do not match the captured pass"
            );
            ensure!(
                outputs.len() == p.traces.len()
                    && p.traces.iter().all(|t| outputs.contains(&t.label)),
                "Captured traces do not match requested probes"
            );
        }
        for p in &self.passes {
            self.check_axis(p)?;
            self.check_readings(p)?;
        }
        Ok(())
    }
    fn check_axis(&self, p: &Plot) -> Result<()> {
        let s = &self.setup;
        let start = p.axis[0];
        let last = *p.axis.last().unwrap();
        match s.analysis {
            Analysis::OperatingPoint => ensure!(p.operating.is_some(), "Missing operating data"),
            Analysis::DcSweep => {
                let mut rows = s.dc_rows();
                let row = rows.next().context("Missing DC axis")?;
                ensure!(
                    row.grid()? == p.axis
                        && rows.next().map_or(Ok(1), |r| r.grid().map(|v| v.len()))?
                            == self.expected,
                    "Inconsistent DC grid"
                );
            }
            Analysis::Transient => {
                let stop = s.transient()?.1;
                ensure!(
                    start >= s.from
                        && (s.use_ic || start == s.from)
                        && start < last
                        && (last - stop).abs() <= stop * 1e-6,
                    "Incomplete time axis"
                );
            }
            Analysis::Ac => {
                let (_, count, end) = s.ac_grid()?;
                let n = (p.axis.len() - 1) as f64;
                ensure!(
                    n >= 1. && (n == count.floor() || (n - count).abs() <= 1e-8),
                    "Invalid AC sample count"
                );
                for (i, &x) in p.axis.iter().enumerate() {
                    let t = i as f64 / n;
                    let valid = if s.spacing == Spacing::Linear {
                        let target = s.start_hz + (end - s.start_hz) * t;
                        (x - target).abs() <= target * 1e-7
                    } else {
                        x > 0.
                            && (x.ln() - s.start_hz.ln() - (end / s.start_hz).ln() * t).abs() < 1e-7
                    };
                    ensure!(valid, "Inconsistent AC frequency axis");
                }
            }
        }
        Ok(())
    }
    fn check_readings(&self, p: &Plot) -> Result<()> {
        let values = |label: &str| {
            p.traces
                .iter()
                .find(|t| t.label == label)
                .map(|t| &t.values)
                .context("Missing check trace")
        };
        let s = &self.setup;
        ensure!(
            p.readings.len() == s.limits.len(),
            "Missing or additional limit readings"
        );
        for (limit, r) in s.limits.iter().zip(&p.readings) {
            let v = values(&limit.trace)?;
            let min = v.iter().copied().fold(f64::INFINITY, f64::min);
            let max = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            ensure!(
                r.trace == limit.trace
                    && min == r.minimum
                    && max == r.maximum
                    && r.passed == (min >= limit.min && max <= limit.max),
                "Contradictory limit reading for {}",
                r.trace
            );
        }
        let checks = if s.analysis == Analysis::OperatingPoint {
            s.dc_checks.as_slice()
        } else {
            &[]
        };
        ensure!(
            checks.len() == p.comparisons.len(),
            "Missing or additional DC checks"
        );
        for (check, r) in checks.iter().zip(&p.comparisons) {
            let v = values(&check.trace)?[0];
            ensure!(
                check == &r.check
                    && check.tolerance >= 0.
                    && r.simulated == v
                    && r.passed == ((v - check.expected).abs() <= check.tolerance),
                "Contradictory DC check for {}",
                r.check.trace
            );
        }
        Ok(())
    }
}
