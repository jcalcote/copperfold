use serde::{Deserialize, Serialize};

/// Native length: one ten-thousandth of a mil (2.54 nanometres).
pub const NATIVE_UNITS_PER_MIL: i64 = 10_000;

#[derive(
    schemars::JsonSchema, Clone, Copy, Debug, Default, Hash, PartialEq, Eq, Serialize, Deserialize,
)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

impl Point {
    #[must_use]
    pub const fn new(x: i64, y: i64) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Native,
    Mil,
    Millimeter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitError {
    InvalidNumber,
    Overflow,
}

impl std::fmt::Display for UnitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidNumber => f.write_str("invalid decimal length"),
            Self::Overflow => f.write_str("length exceeds native coordinate range"),
        }
    }
}

impl std::error::Error for UnitError {}

/// Parses a decimal without passing through a floating-point value. Rounds to
/// the nearest native unit, with ties away from zero.
pub fn parse_length(value: &str, unit: Unit) -> Result<i64, UnitError> {
    let value = value.trim();
    let (negative, unsigned) = if let Some(rest) = value.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = value.strip_prefix('+') {
        (false, rest)
    } else {
        (false, value)
    };
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if whole.is_empty() && fraction.is_empty() {
        return Err(UnitError::InvalidNumber);
    }
    if !whole.bytes().all(|b| b.is_ascii_digit()) || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return Err(UnitError::InvalidNumber);
    }
    let scale = 10_i128
        .checked_pow(fraction.len().try_into().map_err(|_| UnitError::Overflow)?)
        .ok_or(UnitError::Overflow)?;
    let whole: i128 = if whole.is_empty() {
        0
    } else {
        whole.parse().map_err(|_| UnitError::Overflow)?
    };
    let frac: i128 = if fraction.is_empty() {
        0
    } else {
        fraction.parse().map_err(|_| UnitError::Overflow)?
    };
    let decimal = whole
        .checked_mul(scale)
        .and_then(|n| n.checked_add(frac))
        .ok_or(UnitError::Overflow)?;
    let (numerator, denominator) = match unit {
        Unit::Native => (1_i128, 1_i128),
        Unit::Mil => (10_000, 1),
        Unit::Millimeter => (50_000_000, 127),
    };
    let scaled = decimal.checked_mul(numerator).ok_or(UnitError::Overflow)?;
    let divisor = scale.checked_mul(denominator).ok_or(UnitError::Overflow)?;
    let rounded = scaled.checked_add(divisor / 2).ok_or(UnitError::Overflow)? / divisor;
    let signed = if negative { -rounded } else { rounded };
    signed.try_into().map_err(|_| UnitError::Overflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_rounded_units() {
        assert_eq!(parse_length("1", Unit::Mil), Ok(10_000));
        assert_eq!(parse_length("0.0254", Unit::Millimeter), Ok(10_000));
        assert_eq!(parse_length("-0.0254", Unit::Millimeter), Ok(-10_000));
        assert_eq!(
            parse_length("1e9", Unit::Mil),
            Err(UnitError::InvalidNumber)
        );
    }
}
