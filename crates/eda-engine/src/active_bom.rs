//! Engineering choices are reviewed independently from supplier observations.
use crate::{
    assembly::{self, BomLine},
    commands::ApplyEffects,
};
use anyhow::{Context, Result, ensure};
use eda_model::{Id, ProjectState, schematic::GenericRatings, sourcing::*};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    Save {
        index: Option<usize>,
        choice: Box<Choice>,
    },
    Approve {
        index: usize,
    },
    Withdraw {
        index: usize,
    },
    Prefer {
        index: usize,
    },
    Remove {
        index: usize,
    },
}

pub fn requirements(l: &BomLine<'_>) -> GenericRatings {
    let mut r = l.generic.cloned().unwrap_or_default();
    r.invalidate();
    if let Some(p) = l.catalog {
        r.power_mw = p.resistor.power_milliwatts;
        r.tolerance_ppm = p.resistor.tolerance_ppm;
    }
    r
}
pub fn design_id(l: &BomLine<'_>) -> Id {
    key(l.symbol_id, l.footprint_id, l.value, requirements(l))
}
pub(crate) fn key(symbol: Id, fp: Option<Id>, value: &str, r: GenericRatings) -> Id {
    let digest = Sha256::digest(serde_json::to_vec(&("design/v1", symbol, fp, value, r)).unwrap());
    Id::from_slice(&digest[..16]).unwrap()
}
pub fn group(s: &ProjectState, id: Id) -> Option<&Solutions> {
    s.symbols.solutions.iter().find(|g| g.id == id)
}
fn fingerprint(s: &ProjectState, l: &BomLine<'_>, p: &ManufacturerPart) -> String {
    let pins: Vec<_> = s
        .symbols
        .symbols
        .iter()
        .filter(|sym| sym.id == l.symbol_id || sym.unit.is_some_and(|u| u.family == l.symbol_id))
        .map(|sym| (&sym.id, &sym.pins))
        .collect();
    let fp = s
        .footprints
        .footprints
        .iter()
        .find(|f| Some(f.id) == l.footprint_id);
    let mut digest = Sha256::new();
    serde_json::to_writer(&mut digest, &(design_id(l), pins, fp, p)).unwrap();
    format!("{:x}", digest.finalize())
}
pub fn blockers(l: &BomLine<'_>, p: &ManufacturerPart) -> Vec<String> {
    let mut v = vec![];
    let mut check = |ok: bool, msg: &str| {
        if !ok {
            v.push(msg.to_owned())
        }
    };
    check(
        !p.manufacturer.trim().is_empty() && !p.mpn.trim().is_empty(),
        "Specify manufacturer and MPN",
    );
    check(
        !p.document.trim().is_empty(),
        "Identify the source drawing or datasheet",
    );
    check(
        !p.value.trim().is_empty() && l.value == p.value,
        "Value differs or is missing",
    );
    check(
        l.footprint_id.is_some() && !l.footprint.is_empty() && p.package == l.footprint,
        "Check package assignment",
    );
    check(p.pin_map_checked, "Review polarity and pin mapping");
    check(p.fit_checked, "Review lands, height and mechanical fit");
    let r = requirements(l);
    let a = &p.ratings;
    check(
        a.power_mw >= r.power_mw,
        "Insufficient or unknown power rating",
    );
    check(
        a.voltage_mv >= r.voltage_mv,
        "Insufficient or unknown voltage rating",
    );
    check(
        a.current_ma >= r.current_ma,
        "Insufficient or unknown current rating",
    );
    check(
        r.tolerance_ppm == 0 || (1..=r.tolerance_ppm).contains(&a.tolerance_ppm),
        "Tolerance missing or too high",
    );
    check(
        r.tempco_ppm == 0 || (1..=r.tempco_ppm).contains(&a.tempco_ppm),
        "Temperature coefficient missing or too high",
    );
    check(
        r.construction.is_empty() || r.construction.eq_ignore_ascii_case(&a.construction),
        "Construction differs",
    );
    v
}
pub fn approved(s: &ProjectState, l: &BomLine<'_>, c: &Choice) -> bool {
    c.approval.as_ref().is_some_and(|stamp| {
        blockers(l, &c.part).is_empty() && stamp == &fingerprint(s, l, &c.part)
    })
}
pub(crate) fn valid(c: &Choice) -> Result<()> {
    let p = &c.part;
    ensure!(
        !p.manufacturer.trim().is_empty() && !p.mpn.trim().is_empty(),
        "Enter a manufacturer and part number"
    );
    ensure!(
        p.ratings == {
            let mut r = p.ratings.clone();
            r.invalidate();
            r
        },
        "Keep ordering details separate from ratings"
    );
    ensure!(
        c.offers.len() <= 64 && serde_json::to_vec(c)?.len() <= 65536,
        "Choice too large"
    );
    let mut seen = std::collections::HashSet::new();
    for o in &c.offers {
        ensure!(
            !o.supplier.trim().is_empty() && !o.order_code.trim().is_empty(),
            "Enter supplier and order code"
        );
        ensure!(
            seen.insert((o.supplier.trim().to_lowercase(), o.order_code.trim())),
            "Duplicate supplier offer"
        );
        if o.unit_micros.is_some() {
            ensure!(
                o.currency.len() == 3 && o.currency.bytes().all(|b| b.is_ascii_uppercase()),
                "Enter a three-letter currency such as USD"
            );
        }
        ensure!(
            (o.stock.is_none() && o.unit_micros.is_none())
                || (!o.observed.trim().is_empty() && !o.source.trim().is_empty()),
            "Record a source and observation date for stock or price"
        );
    }
    Ok(())
}
pub(crate) fn apply(s: &mut ProjectState, id: Id, edit: Edit) -> Result<ApplyEffects> {
    ensure!(!missing_population(s), "Missing BOM variant");
    let lines = assembly::bom_for(
        s,
        assembly::population(s, eda_model::outputs::Generator::Bom),
        true,
    );
    let l = lines
        .iter()
        .find(|l| design_id(l) == id)
        .context("Design changed or unavailable in this output variant")?;
    let mut g = group(s, id).cloned().unwrap_or(Solutions {
        id,
        revision: 0,
        choices: vec![],
    });
    let at = |i: usize| -> Result<()> {
        ensure!(i < g.choices.len(), "Choice missing");
        Ok(())
    };
    match edit {
        Edit::Save { index, choice } => {
            let mut c = *choice;
            c.part.manufacturer = c.part.manufacturer.trim().into();
            c.part.mpn = c.part.mpn.trim().into();
            c.approval = None;
            valid(&c)?;
            ensure!(
                !g.choices.iter().enumerate().any(|(i, x)| Some(i) != index
                    && x.part
                        .manufacturer
                        .eq_ignore_ascii_case(&c.part.manufacturer)
                    && x.part.mpn == c.part.mpn),
                "Duplicate manufacturer part"
            );
            if let Some(i) = index {
                at(i)?;
                let old = &g.choices[i];
                if c.part == old.part && c.project_only == old.project_only {
                    c.approval.clone_from(&old.approval);
                }
                g.choices[i] = c;
            } else {
                ensure!(g.choices.len() < 128, "Too many choices");
                g.choices.push(c);
            }
        }
        Edit::Approve { index: i } => {
            at(i)?;
            let c = &mut g.choices[i];
            let issues = blockers(l, &c.part);
            ensure!(issues.is_empty(), "{}", issues.join(" · "));
            c.approval = Some(fingerprint(s, l, &c.part));
        }
        Edit::Withdraw { index: i } => {
            at(i)?;
            g.choices[i].approval = None;
        }
        Edit::Prefer { index: i } => {
            at(i)?;
            ensure!(
                approved(s, l, &g.choices[i]),
                "Approve before ranking first"
            );
            g.choices[..=i].rotate_right(1);
        }
        Edit::Remove { index: i } => {
            at(i)?;
            g.choices.remove(i);
        }
    }
    g.revision = g.revision.checked_add(1).context("Revision overflow")?;
    if let Some(old) = s.symbols.solutions.iter_mut().find(|old| old.id == id) {
        *old = g;
    } else {
        s.symbols.solutions.push(g);
    }
    Ok((vec![id], vec![s.symbols.id], vec![]))
}

pub fn order_quantity(o: &Offer, count: u64) -> Option<u64> {
    let n = u64::from(o.multiple.max(1));
    count.max(u64::from(o.minimum)).div_ceil(n).checked_mul(n)
}
fn available(o: &Offer, qty: u64) -> u8 {
    match o.stock {
        Some(n) if order_quantity(o, qty).is_some_and(|q| q <= u64::from(n)) => 0,
        None => 1,
        _ => 2,
    }
}
pub fn extended(o: &Offer, qty: u64) -> Option<u128> {
    let unit = o.unit_micros.filter(|&v| v > 0)?;
    let count = order_quantity(o, qty).filter(|_| qty > 0)?;
    Some(u128::from(unit) * u128::from(count))
}

pub fn mixed_currencies(c: &Choice) -> bool {
    let mut currencies = c
        .offers
        .iter()
        .filter(|o| o.unit_micros.is_some_and(|v| v > 0))
        .map(|o| &o.currency);
    let first = currencies.next();
    currencies.any(|currency| Some(currency) != first)
}

pub fn best_offer(c: &Choice, qty: u64) -> Option<&Offer> {
    let mixed = mixed_currencies(c);
    c.offers.iter().min_by_key(|o| {
        let total = extended(o, qty);
        (
            available(o, qty),
            total.is_none(),
            if mixed { None } else { total },
        )
    })
}
pub fn selected<'a>(s: &'a ProjectState, l: &BomLine<'_>) -> Option<&'a Choice> {
    if s.symbols.solutions.is_empty() {
        return None;
    }
    group(s, design_id(l))?.choices.iter().find(|c| {
        l.alternate.is_none_or(|a| {
            a.design == design_id(l) && a.manufacturer == c.part.manufacturer && a.mpn == c.part.mpn
        }) && approved(s, l, c)
    })
}
pub fn cells<'a>(s: &'a ProjectState, l: &BomLine<'a>) -> [&'a str; 4] {
    if let Some(c) = selected(s, l) {
        let o = best_offer(c, l.designators.len() as u64);
        return [
            &c.part.manufacturer,
            &c.part.mpn,
            o.map_or("", |x| &x.supplier),
            o.map_or("", |x| &x.order_code),
        ];
    }
    if l.alternate.is_some() {
        [""; 4]
    } else {
        assembly::sourcing_cells(s, l)
    }
}

pub fn blank(l: &BomLine<'_>) -> Choice {
    Choice {
        part: ManufacturerPart {
            value: l.value.into(),
            package: l.footprint.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}
pub fn from_product(l: &BomLine<'_>, p: &crate::sourcing::Product) -> Choice {
    let mut c = blank(l);
    let r = &p.resistor;
    c.part.manufacturer = r.manufacturer.clone();
    c.part.mpn = r.mpn.clone();
    c.part.document = p.source.clone();
    c.part.notes = format!("Supplier package {}", r.package);
    c.part.ratings.tolerance_ppm = r.tolerance_ppm;
    c.part.ratings.power_mw = r.power_milliwatts;
    if crate::sourcing::resistance(l.value) != Some(r.resistance_milliohms) {
        c.part.value = r.value_label();
    }
    c.offers = p
        .offers
        .iter()
        .map(|o| Offer {
            supplier: p.supplier.clone(),
            order_code: o.sku.clone(),
            packing: o.packing.clone(),
            source: p.source.clone(),
            ..Default::default()
        })
        .collect();
    c
}

#[derive(Serialize)]
pub struct Line<'a> {
    pub design_id: Id,
    pub designators: Vec<String>,
    pub value: &'a str,
    pub package: &'a str,
    pub fitted: bool,
    pub required: GenericRatings,
    pub quantity: u64,
    pub order: Option<u64>,
    pub total: Option<String>,
    pub currency: &'a str,
    pub manufacturer: &'a str,
    pub mpn: &'a str,
    pub supplier: &'a str,
    pub order_code: &'a str,
    pub warnings: Vec<String>,
    pub solutions: Option<&'a Solutions>,
    pub reviews: Vec<Vec<String>>,
}
pub fn money(v: u128) -> String {
    format!("{}.{:06}", v / 1000000, v % 1000000)
}
pub fn line<'a>(s: &'a ProjectState, l: &BomLine<'a>, boards: u32) -> Line<'a> {
    let id = design_id(l);
    let g = group(s, id);
    let mut warnings = Vec::new();
    let reviews = g
        .into_iter()
        .flat_map(|g| &g.choices)
        .map(|c| {
            let mut issues = blockers(l, &c.part);
            if issues.is_empty() && !approved(s, l, c) {
                issues.push(
                    if c.approval.is_some() {
                        "Models changed. Review again"
                    } else {
                        "Awaiting approval"
                    }
                    .into(),
                );
            }
            issues
        })
        .collect();
    let quantity = if l.fitted {
        l.designators.len() as u64 * u64::from(boards)
    } else {
        0
    };
    let choice = selected(s, l);
    let offer = choice.and_then(|c| best_offer(c, quantity));
    let order = offer
        .and_then(|o| order_quantity(o, quantity))
        .filter(|_| quantity > 0);
    let total = offer.and_then(|o| extended(o, quantity)).map(money);
    let [manufacturer, mpn, supplier, order_code] = if let Some(c) = choice {
        if mixed_currencies(c) {
            warnings.push(
                "Mixed currencies · input priority for equally available priced offers".into(),
            );
        }
        if c.part.lifecycle != Lifecycle::Active {
            warnings.push(format!("Lifecycle {:?}", c.part.lifecycle));
        }
        [
            &*c.part.manufacturer,
            &*c.part.mpn,
            offer.map_or("", |o| o.supplier.as_str()),
            offer.map_or("", |o| o.order_code.as_str()),
        ]
    } else {
        warnings.push(
            if l.alternate.is_some() {
                "Stale alternate"
            } else {
                "No approved choice"
            }
            .into(),
        );
        if l.alternate.is_some() {
            [""; 4]
        } else {
            assembly::sourcing_cells(s, l)
        }
    };
    if l.generic.is_some_and(|r| !r.reviewed) {
        warnings.push("Generic placeholder".into());
    }
    match offer {
        None => warnings.push("No supplier quote".into()),
        Some(o) => {
            match available(o, quantity) {
                1 => warnings.push("Stock unknown".into()),
                2 => warnings.push("Insufficient stock".into()),
                _ => (),
            }
            if !o.observed.is_empty() {
                warnings.push("Manual observation · refresh stock and price in Edit".into());
            }
            if o.unit_micros == Some(0) {
                warnings.push("Zero price unavailable · enter a current price".into());
            } else if total.is_none() {
                warnings.push("Price unknown".into());
            }
        }
    }
    if !l.fitted {
        warnings.clear();
    }
    Line {
        design_id: id,
        designators: l.designators.clone(),
        value: l.value,
        package: l.footprint,
        fitted: l.fitted,
        required: requirements(l),
        quantity,
        order,
        total,
        currency: offer.map_or("", |o| &o.currency),
        manufacturer,
        mpn,
        supplier,
        order_code,
        warnings,
        solutions: g,
        reviews,
    }
}
pub fn missing_population(s: &ProjectState) -> bool {
    let g = eda_model::outputs::Generator::Bom;
    s.output_job.population(g).is_some() && assembly::population(s, g).is_none()
}
pub fn report(s: &ProjectState, boards: u32) -> Vec<Line<'_>> {
    if missing_population(s) {
        return vec![];
    }
    assembly::bom_for(
        s,
        assembly::population(s, eda_model::outputs::Generator::Bom),
        true,
    )
    .iter()
    .map(|l| line(s, l, boards))
    .collect()
}
pub fn procurement(s: &ProjectState, boards: u32) -> Result<String, String> {
    check_population(s)?;
    if !(1..=1_000_000).contains(&boards) {
        return Err("Use a production quantity from 1 to 1,000,000".into());
    }
    let mut out = String::new();
    assembly::csv_row(
        &mut out,
        &[
            "Designators",
            "Value",
            "Footprint",
            "Required",
            "Order",
            "Manufacturer",
            "MPN",
            "Supplier",
            "Order code",
            "Currency",
            "Extended price",
            "Observed",
            "Source",
            "Checks",
        ],
    );
    for l in report(s, boards).into_iter().filter(|l| l.fitted) {
        let offer = l
            .solutions
            .and_then(|g| {
                g.choices.iter().zip(&l.reviews).find(|(c, issues)| {
                    issues.is_empty()
                        && c.part.manufacturer == l.manufacturer
                        && c.part.mpn == l.mpn
                })
            })
            .and_then(|(c, _)| best_offer(c, l.quantity));
        assembly::csv_row(
            &mut out,
            &[
                &l.designators.join(", "),
                l.value,
                l.package,
                &l.quantity.to_string(),
                &l.order.map(|q| q.to_string()).unwrap_or_default(),
                l.manufacturer,
                l.mpn,
                l.supplier,
                l.order_code,
                l.currency,
                l.total.as_deref().unwrap_or_default(),
                offer.map_or("", |x| &x.observed),
                offer.map_or("", |x| &x.source),
                &l.warnings.join(" / "),
            ],
        );
    }
    Ok(out)
}

/// Order review uses the BOM population and every designator, independent of
/// Report Manager filters. Keep stale rows inspectable for repair.
pub fn check_population(s: &ProjectState) -> Result<(), String> {
    s.manifest.require(&[eda_model::DocumentKind::Schematic])?;
    let g = eda_model::outputs::Generator::Bom;
    if s.output_job.population(g).is_some() {
        let v = assembly::population(s, g).ok_or("Missing BOM variant")?;
        crate::variants::check_alternates(s, v)?;
    }
    Ok(())
}
