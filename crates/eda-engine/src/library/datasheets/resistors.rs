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

impl Catalog {
    /// The public index matches text in MPNs, including neighbouring values.
    /// Inspect a bounded page of individual records before reporting an electrical match.
    pub fn resistors(&self, query: &Query, offset: usize, limit: usize) -> Result<ResistorPage> {
        let wanted = resistance(&query.text).context("Enter a resistance such as 20k")?;
        let compact = query.text.trim().replace(['Ω', 'Ω', ' '], "");
        let lower = compact.to_ascii_lowercase();
        let len = lower
            .strip_suffix("ohms")
            .or_else(|| lower.strip_suffix("ohm"))
            .map_or(compact.len(), str::len);
        let candidates = self.find(&compact[..len], offset, limit)?;
        let mut page = ResistorPage {
            total_candidates: candidates.total_count,
            examined: candidates.components.len(),
            matches: vec![],
            incomplete: 0,
            unavailable: 0,
        };
        for hit in candidates.components {
            if !hit
                .category
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase()
                .contains("resistor")
            {
                continue;
            }
            let Ok(detail) = self.detail(hit.uuid) else {
                page.unavailable += 1;
                continue;
            };
            let Some(r) = detail.fixed_resistor() else {
                page.incomplete += 1;
                continue;
            };
            if r.mpn != hit.part_number || r.manufacturer != hit.manufacturer {
                page.incomplete += 1;
                continue;
            }
            if r.resistance_milliohms == wanted && query.accepts_specs(&r) {
                page.matches.push((hit, detail, r));
            }
        }
        Ok(page)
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
        let field = |name| {
            package_data
                .iter()
                .find(|p| p["name"] == name)?
                .get("value")?
                .as_str()
        };
        let package = meta.package.as_ref()?;
        let mount = match field("Mounting Type")? {
            "Surface Mount" => ResistorMount::Surface,
            "Through Hole" if package.to_lowercase().contains("axial") => ResistorMount::Axial,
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
