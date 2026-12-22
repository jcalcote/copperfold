use super::{Catalog, Detail, Hit};
use crate::sourcing::{Query, digikey, resistance, scaled_decimal};
use anyhow::{Context, Result};
use eda_model::schematic::{FixedResistor, ResistorMount};
use serde_json::Value;

pub struct ResistorPage {
    pub matches: Vec<(Hit, Detail, FixedResistor)>,
    pub total_candidates: usize,
    pub examined: usize,
    pub incomplete: usize,
    pub unavailable: usize,
}

#[derive(serde::Deserialize)]
struct Candidates {
    total_count: usize,
    components: Vec<Candidate>,
}

#[derive(serde::Deserialize)]
struct Candidate {
    uuid: uuid::Uuid,
    metadata: Option<super::Metadata>,
    param_data: Option<Value>,
}

fn facet(value: u64) -> String {
    let (scale, unit) = if value >= 1_000_000_000 {
        (1_000_000_000, "MOhm")
    } else if value >= 1_000_000 {
        (1_000_000, "kOhm")
    } else if value >= 1000 || value == 0 {
        (1000, "Ohm")
    } else {
        (1, "mOhm")
    };
    let fraction = value % scale;
    if fraction == 0 {
        format!("{} {unit}", value / scale)
    } else {
        let decimal = format!("{:09}", fraction * (1_000_000_000 / scale));
        format!("{}.{} {unit}", value / scale, decimal.trim_end_matches('0'))
    }
}

impl Catalog {
    /// The facet narrows discovery. Only the per-part canonical parameters prove a match.
    pub fn resistors(&self, query: &Query, offset: usize, limit: usize) -> Result<ResistorPage> {
        let wanted = resistance(&query.text).context("Enter a resistance such as 20k")?;
        anyhow::ensure!(
            (1..=100).contains(&limit) && offset.is_multiple_of(limit),
            "Expected a bounded whole catalog page"
        );
        let page_number = (offset / limit)
            .checked_add(1)
            .context("Catalog page out of range")?;
        let candidates: Candidates = serde_json::from_slice(&self.bytes(
            "components/",
            &[
                ("f_param_Resistance", &facet(wanted)),
                ("include", "param_data"),
                ("section", "electrical_characteristics,package_information"),
                ("limit", &limit.to_string()),
                ("page", &page_number.to_string()),
            ],
            super::JSON_LIMIT,
        )?)?;
        Ok(candidates.verified(query, wanted))
    }
}

impl Candidates {
    fn verified(self, query: &Query, wanted: u64) -> ResistorPage {
        let mut page = ResistorPage {
            total_candidates: self.total_count,
            examined: self.components.len(),
            matches: vec![],
            incomplete: 0,
            unavailable: 0,
        };
        for row in self.components {
            let (Some(meta), Some(param_data)) = (row.metadata, row.param_data) else {
                page.unavailable += 1;
                continue;
            };
            let hit = Hit {
                uuid: row.uuid,
                manufacturer: meta.manufacturer.clone(),
                part_number: meta.part_number.clone(),
                category: meta.category.clone(),
            };
            let detail = Detail {
                uuid: row.uuid,
                metadata: vec![meta],
                documents: vec![],
                param_data,
            };
            let Some(r) = detail.fixed_resistor() else {
                page.incomplete += 1;
                continue;
            };
            if r.resistance_milliohms == wanted && query.accepts_specs(&r) {
                page.matches.push((hit, detail, r));
            }
        }
        page
    }
}

impl Detail {
    pub fn fixed_resistor(&self) -> Option<FixedResistor> {
        let [meta] = self.metadata.as_slice() else {
            return None;
        };
        if !meta
            .category
            .as_deref()?
            .to_ascii_lowercase()
            .contains("resistor")
        {
            return None;
        }
        let package_data = self.param_data["package_information"].as_array()?;
        for name in ["Package / Case", "Mounting Type", "Supplier Device Package"] {
            if package_data.iter().filter(|p| p["name"] == name).count() > 1 {
                return None;
            }
        }
        let field = |name| {
            package_data
                .iter()
                .find(|p| p["name"] == name)?
                .get("value")?
                .as_str()
        };
        let package = meta.package.as_ref()?;
        if meta.manufacturer.trim().is_empty()
            || meta.part_number.trim().is_empty()
            || package.trim().is_empty()
            || field("Package / Case").is_some_and(|case| case != package)
        {
            return None;
        }
        let mount = match field("Mounting Type")? {
            "Surface Mount" => {
                let code = crate::sourcing::chip_case(package)?;
                if let Some(supplier) = field("Supplier Device Package") {
                    let digits = supplier.trim_start_matches(|c: char| c.is_ascii_alphabetic());
                    if digits != code {
                        return None;
                    }
                }
                ResistorMount::Surface
            }
            "Through Hole"
                if package.eq_ignore_ascii_case("axial")
                    && field("Supplier Device Package")
                        .is_none_or(|s| s.eq_ignore_ascii_case("axial")) =>
            {
                ResistorMount::Axial
            }
            _ => return None,
        };
        let supplier_package = field("Supplier Device Package");
        let characteristics = self.param_data["electrical_characteristics"].as_array()?;
        let quantity = |name: &str| -> Option<(String, &str)> {
            let mut found = None;
            for p in characteristics
                .iter()
                .filter(|r| r["name"] == name && r["_status"] == "canonical" && !r["typ"].is_null())
            {
                // Family tables can list many package sizes and operating conditions.
                let applies = match p["condition"].as_str() {
                    None | Some("") => !p["_pn_derived"].is_null(),
                    Some(condition) => condition
                        .strip_prefix("Package = ")
                        .is_some_and(|v| Some(v) == supplier_package),
                };
                if !applies {
                    continue;
                }
                let value = match &p["typ"] {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => continue,
                };
                let pair = (value, p["unit"].as_str()?);
                if found.as_ref().is_some_and(|old| old != &pair) {
                    return None;
                }
                found = Some(pair);
            }
            found
        };
        let (value, unit) = quantity("Resistance")?;
        let scale = match unit {
            "Ohm" | "Ω" => 1000,
            "kOhm" | "kΩ" => 1_000_000,
            "mOhm" | "mΩ" => 1,
            "MOhm" | "MΩ" => 1_000_000_000,
            _ => return None,
        };
        let (tolerance, t_unit) = quantity("Tolerance")?;
        if t_unit != "%" {
            return None;
        }
        let (power, p_unit) = quantity("Power")?;
        Some(FixedResistor {
            manufacturer: meta.manufacturer.clone(),
            mpn: meta.part_number.clone(),
            resistance_milliohms: scaled_decimal(&value, scale)?,
            tolerance_ppm: digikey::tolerance(&tolerance)?,
            power_milliwatts: digikey::power(&format!("{power} {p_unit}"))?,
            mount,
            package: package.clone(),
        })
    }
}

#[test]
fn resistance_facets_keep_exact_units() {
    for (query, label) in [
        ("20k", "20 kOhm"),
        ("1k5", "1.5 kOhm"),
        ("100", "100 Ohm"),
        ("1M", "1 MOhm"),
        ("5m", "5 mOhm"),
    ] {
        assert_eq!(facet(resistance(query).unwrap()), label);
    }
}
