//! Two opposing land rows. See docs/specs/parametric-packaging.md for
//! references, supported geometries and explicit rounding conventions.
use super::*;
use Measure::*;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Sizing {
    pub density: Density,
    pub toe_um: i32,
    pub heel_um: i32,
    pub side_um: i32,
    pub outer_um: u32,
    pub gap_um: u32,
    pub calculated: LandSize,
    pub applied: LandSize,
    pub overridden: bool,
}

impl Sizing {
    pub fn label(&self) -> &'static str {
        match self.density {
            Density::Most => "A · Most",
            Density::Nominal => "B · Nominal",
            Density::Least => "C · Least",
        }
    }
}

pub fn supports_calculation(r: &Recipe) -> bool {
    matches!(&r.housing,Housing::Pattern(p) if matches!(p.kind,Kind::Chip|Kind::Soic))
}

/// Illustrative *complete* examples only. Never add invented limits to a
/// user's measurements or mark an example as verified manufacturer data.
pub fn calculation_example(family: &Family) -> Option<Recipe> {
    let mut r = family
        .physical_presets()
        .into_iter()
        .find(supports_calculation)?;
    let Housing::Pattern(p) = &mut r.housing else {
        return None;
    };
    let limits = if p.kind == Kind::Chip {
        [(Width, 100), (ContactLength, 50), (Depth, 50)]
    } else {
        p.dimensions.remove(&Span);
        p.dimensions.insert(OuterSpan, Dimension::nominal(6000));
        [(OuterSpan, 200), (ContactLength, 100), (Lead, 40)]
    };
    for (k, delta) in limits {
        let d = p.dimensions.get_mut(&k)?;
        let v = d.nominal_um?;
        d.min_um = Some(v.checked_sub(delta)?);
        d.max_um = Some(v.checked_add(delta)?);
    }
    r.source.document = "Illustrative limits".into();
    r.source.method = Origin::Reference;
    r.calculation = Some(Calculation::default());
    Some(r)
}

pub fn calculate(r: &Recipe) -> Result<Option<Sizing>> {
    let Some(policy) = r.calculation else {
        return Ok(None);
    };
    ensure!(
        supports_calculation(r) && matches!(r.lands, Lands::Surface { exposed_um: 0, .. }),
        "Calculated lands require a chip or SOIC without an exposed pad"
    );
    let Housing::Pattern(p) = &r.housing else {
        unreachable!()
    };
    let dim = |key: Measure| {
        p.dimensions
            .get(&key)
            .with_context(|| format!("Missing {}", key.label()))
    };
    let limits = |key: Measure| -> Result<(i64, i64)> {
        let d = dim(key)?;
        let (Some(lo), Some(n), Some(hi)) = (d.min_um, d.nominal_um, d.max_um) else {
            anyhow::bail!("Enter minimum, nominal and maximum for {}", key.label())
        };
        ensure!(
            lo > 0 && lo <= n && n <= hi && hi <= 500000,
            "Check {} limits",
            key.label()
        );
        Ok((lo.into(), hi.into()))
    };
    let chip = p.kind == Kind::Chip;
    let (t0, t1) = limits(ContactLength)?;
    let (l0, l1, s0, s1) = if chip {
        let (a, b) = limits(Width)?;
        ensure!(
            dim(Width)?.nominal_um >= Some(1600),
            "Use manual lands for chips below 1.6 mm nominal length"
        );
        (a, b, a - 2 * t1, b - 2 * t0)
    } else {
        ensure!(
            dim(Pitch)?.nominal_um >= Some(800),
            "Use manual lands for SOIC pitch below 0.8 mm"
        );
        if p.dimensions.contains_key(&OuterSpan) {
            let (a, b) = limits(OuterSpan)?;
            (a, b, a - 2 * t1, b - 2 * t0)
        } else {
            let (a, b) = limits(Span)?;
            (a + t0, b + t1, a - t1, b - t0)
        }
    };
    ensure!(s0 > 0, "Terminal limits leave no inner gap");
    let (w0, w1) = limits(if chip { Depth } else { Lead })?;
    let (toe, heel, side, margin) = match (chip, policy.density) {
        (true, Density::Most) => (550, 0, 50, 500),
        (true, Density::Nominal) => (350, 0, 0, 250),
        (true, Density::Least) => (150, 0, -50, 120),
        (false, Density::Most) => (550, 450, 50, 500),
        (false, Density::Nominal) => (350, 350, 30, 250),
        (false, Density::Least) => (150, 250, 10, 100),
    };
    ensure!(
        policy.fabrication_um <= 1000 && policy.placement_um <= 1000,
        "Process tolerances must be in 0–1 mm"
    );
    // Ceiling RSS in integer µm. Round Z up and G down to even µm so
    // (Z ± G)/2 are exact and reproducible on all platforms.
    let rss = |range: i64| {
        let squared = range.pow(2)
            + i64::from(policy.fabrication_um).pow(2)
            + i64::from(policy.placement_um).pow(2);
        let root = squared.isqrt();
        root + i64::from(root * root != squared)
    };
    let outer = (l0 + 2 * i64::from(toe) + rss(l1 - l0) + 1) & !1;
    let gap = (s1 - 2 * i64::from(heel) - rss(s1 - s0)) & !1;
    let width = w0 + 2 * i64::from(side) + rss(w1 - w0);
    ensure!(
        gap > 0 && outer > gap && width > 0,
        "Tolerances and fillets leave no usable land or gap"
    );
    let calculated = LandSize {
        span_um: ((outer + gap) / 2) as u32,
        length_um: ((outer - gap) / 2) as u32,
        width_um: width as u32,
        courtyard_um: margin,
    };
    let applied = policy.override_size.unwrap_or(calculated);
    ensure!(
        applied.length_um < applied.span_um && applied.length_um > 0 && applied.width_um > 0,
        "Check overridden land dimensions and inner gap"
    );
    Ok(Some(Sizing {
        density: policy.density,
        toe_um: toe,
        heel_um: heel,
        side_um: side,
        outer_um: outer as u32,
        gap_um: gap as u32,
        calculated,
        applied,
        overridden: policy.override_size.is_some(),
    }))
}
