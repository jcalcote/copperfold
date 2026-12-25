//! Physical rule scalars. JSON (including native policy records) uses µm as
//! before. Integer arithmetic keeps decimal half-nm cases independent of f64.
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Microns(u64);
impl Microns {
    pub const MAX: Self = Self(100_000_000);
    pub const fn whole(um: u32) -> Self {
        Self(um as u64 * 1000)
    }
    pub const fn nm(self) -> u64 {
        self.0
    }
    pub fn mm(self) -> f64 {
        self.0 as f64 / 1e6
    }
    pub fn um(self) -> f64 {
        self.0 as f64 / 1000.
    }
    pub fn native(self) -> i64 {
        ((self.0 * 50 + 63) / 127) as i64
    }
    pub fn from_native(n: i64) -> Self {
        Self(((n.max(0) as u128 * 127 + 25) / 50).min(u128::from(u32::MAX) * 1000) as u64)
    }
    pub fn from_nm(n: u64) -> Option<Self> {
        (n <= u64::from(u32::MAX) * 1000).then_some(Self(n))
    }
    pub fn parse(text: &str, unit: &str) -> Option<Self> {
        let (v, d) = crate::routing::micron_ratio(text, unit)?;
        let n = (u128::from(v) * 1000 + u128::from(d) / 2) / u128::from(d);
        Self::from_nm(n.try_into().ok()?)
    }
    pub fn valid(self) -> bool {
        self.0 > 0 && self <= Self::MAX
    }
}
impl std::fmt::Display for Microns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.um())
    }
}
impl Serialize for Microns {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.0.is_multiple_of(1000) {
            s.serialize_u64(self.0 / 1000)
        } else {
            s.serialize_f64(self.um())
        }
    }
}
impl<'de> Deserialize<'de> for Microns {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Number::deserialize(d)?;
        let (n, scale) = crate::routing::micron_ratio(&v.to_string(), "um")
            .ok_or_else(|| serde::de::Error::custom("Invalid µm dimension"))?;
        let nm = u128::from(n) * 1000;
        let scale = u128::from(scale);
        nm.is_multiple_of(scale)
            .then(|| Self::from_nm((nm / scale).try_into().ok()?))
            .flatten()
            .ok_or_else(|| serde::de::Error::custom("Use whole nanometres within range"))
    }
}

/// The projection is checked on every use. A native resize immediately
/// supersedes the imported size, including during in-progress edits.
pub fn retained_nm(native: i64, nm: Option<i64>) -> Option<i64> {
    nm.filter(|&n| n > 0 && (i128::from(n) * 50 + 63) / 127 == i128::from(native))
}
pub fn physical_ticks(native: i64, nm: Option<i64>) -> f64 {
    retained_nm(native, nm).map_or(native as f64, |n| n as f64 / 2.54)
}
pub fn scalar(native: i64, nm: Option<i64>) -> Microns {
    retained_nm(native, nm).map_or_else(
        || {
            let n = Microns::from_native(native);
            let whole = Microns::whole(n.nm().div_ceil(1000).min(u64::from(u32::MAX)) as u32);
            if whole.native() == native {
                return whole;
            }
            let lower = Microns::whole((n.nm() / 1000).min(u64::from(u32::MAX)) as u32);
            if lower.native() == native { lower } else { n }
        },
        |n| Microns(n as u64),
    )
}

/// Project a size from its retained nanometres, leaving coordinates and
/// explicit native tick input on their usual grid.
pub fn parse_size(text: &str, unit: crate::units::Unit) -> Result<i64, crate::units::UnitError> {
    let ticks = crate::units::parse_length(text, unit)?;
    Ok(entered_nm(text, unit).map_or(ticks, |v| Microns(v as u64).native()))
}
pub fn entered_nm(text: &str, unit: crate::units::Unit) -> Option<i64> {
    use crate::units::Unit;
    let unit = match unit {
        Unit::Native => return None,
        Unit::Millimeter => "mm",
        Unit::Mil => "mil",
    };
    Microns::parse(text.trim().trim_start_matches('+'), unit).map(|n| n.nm() as i64)
}
pub fn format_mm(value: i64, nm: Option<i64>) -> String {
    scalar(value, nm).mm().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimal_boundaries_and_legacy_wire_units() {
        for (raw, nm) in [
            ("0.2004005mm", 200401),
            ("0.2004008mm", 200401),
            ("0.2004002mm", 200400),
            ("7.8925mil", 200470),
            ("0.001µm", 1),
            ("0mm", 0),
        ] {
            let n = Microns::parse(raw, "").unwrap();
            assert_eq!(n.nm(), nm);
            assert_eq!(
                serde_json::from_value::<Microns>(serde_json::to_value(n).unwrap()).unwrap(),
                n
            );
        }
        assert_eq!(serde_json::to_string(&Microns::whole(150)).unwrap(), "150");
        assert_eq!(
            serde_json::to_string(&Microns::from_nm(200399).unwrap()).unwrap(),
            "200.399"
        );
        for raw in ["-1mm", "-0.0000001mm", "1..2mm", "NaNmm"] {
            assert!(Microns::parse(raw, "").is_none());
        }
    }
}
