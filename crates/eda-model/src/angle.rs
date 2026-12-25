//! Exact CCW orientation. Serialized command and report values are degrees.
use crate::Point;
use serde::{Deserialize, Serialize};
use std::ops::{Add, Neg, Sub};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Angle(i32);
impl Angle {
    pub const TURN: i32 = 360_000_000;
    pub fn from_micro(value: i32) -> Self {
        Self(value.rem_euclid(Self::TURN))
    }
    pub fn micro(self) -> i32 {
        self.0
    }
    pub fn zero(&self) -> bool {
        self.0 == 0
    }
    pub fn degrees(self) -> f64 {
        self.0 as f64 / 1e6
    }
    pub fn signed(self) -> f64 {
        if self.0 > 180_000_000 {
            (self.0 - Self::TURN) as f64 / 1e6
        } else {
            self.degrees()
        }
    }
    pub fn cardinal(self) -> bool {
        self.0 % 90_000_000 == 0
    }
    pub fn import(degrees: f64) -> Result<Self, &'static str> {
        if !degrees.is_finite() {
            return Err("Invalid nonfinite rotation");
        }
        Ok(Self::from_micro(((degrees % 360.) * 1e6).round() as i32))
    }
    /// Validate typed degrees before any floating point conversion. Preserve
    /// the sign and a full turn for relative moves and step-size checks.
    pub fn parse_micro(text: &str) -> Result<i32, &'static str> {
        const INVALID: &str = "Enter −360 to 360 degrees in whole microdegrees";
        let (negative, raw) = match text.as_bytes().first() {
            Some(b'-') => (true, &text[1..]),
            Some(b'+') => (false, &text[1..]),
            _ => (false, text),
        };
        let (mantissa, exponent) = match raw.split_once(['e', 'E']) {
            Some((m, e)) => (m, e.parse::<i32>().map_err(|_| INVALID)?),
            None => (raw, 0),
        };
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = format!("{whole}{fraction}");
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(INVALID);
        }
        let significant = digits.trim_end_matches('0');
        if significant.is_empty() {
            return Ok(0);
        }
        // Discard only trailing zeroes. A negative remaining exponent
        // would require rounding, including values that underflow f64.
        let power = 6 + i64::from(exponent) + whole.len() as i64 - significant.len() as i64;
        if !(0..=8).contains(&power) {
            return Err(INVALID);
        }
        let micro = significant
            .parse::<i32>()
            .map_err(|_| INVALID)?
            .checked_mul(10i32.pow(power as u32))
            .filter(|&n| n <= Self::TURN)
            .ok_or(INVALID)?;
        Ok(if negative { -micro } else { micro })
    }
    pub fn exact(degrees: f64) -> Result<Self, &'static str> {
        let result = Self::import(degrees)?;
        if degrees.abs() > 360. || (degrees * 1e6).round() / 1e6 != degrees {
            return Err(
                "Enter a rotation from −360 to 360 degrees with at most six decimal places",
            );
        }
        Ok(result)
    }
    pub fn reflected(self, flip: bool) -> Self {
        if flip { -self } else { self }
    }
    pub fn rotate(self, p: Point, bottom: bool) -> Point {
        let x = if bottom { -p.x } else { p.x };
        match self.0 {
            0 => Point::new(x, p.y),
            90_000_000 => Point::new(-p.y, x),
            180_000_000 => Point::new(-x, -p.y),
            270_000_000 => Point::new(p.y, -x),
            _ => {
                let (s, c) = self.degrees().to_radians().sin_cos();
                Point::new(
                    (x as f64 * c - p.y as f64 * s).round() as i64,
                    (p.y as f64 * c + x as f64 * s).round() as i64,
                )
            }
        }
    }
}
impl Add for Angle {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::from_micro(self.0 + rhs.0)
    }
}
impl Sub for Angle {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::from_micro(self.0 - rhs.0)
    }
}
impl Neg for Angle {
    type Output = Self;
    fn neg(self) -> Self {
        Self::from_micro(-self.0)
    }
}
impl From<u16> for Angle {
    fn from(a: u16) -> Self {
        Self(i32::from(a % 360) * 1_000_000)
    }
}
impl From<Angle> for f64 {
    fn from(a: Angle) -> Self {
        a.degrees()
    }
}
impl std::fmt::Display for Angle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.degrees().fmt(f)
    }
}
impl Serialize for Angle {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.0 % 1_000_000 == 0 {
            s.serialize_u16((self.0 / 1_000_000) as u16)
        } else {
            s.serialize_f64(self.degrees())
        }
    }
}
impl<'de> Deserialize<'de> for Angle {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::exact(f64::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

#[test]
fn precise_placement_decimal_validation_precedes_rounding() {
    for (text, expected) in [
        ("-360", -Angle::TURN),
        ("+.1", 100_000),
        ("-0.000001", -1),
        ("360.0000000", Angle::TURN),
        ("1e-6", 1),
        ("2.23750010e1", 22_375_001),
        ("000.000", 0),
        ("37e+0", 37_000_000),
    ] {
        assert_eq!(Angle::parse_micro(text), Ok(expected), "{text}");
    }
    for text in [
        "",
        ".",
        "1e-500",
        "-360.000000000000001",
        "37.0000000000000001",
        "NaN",
        "1e999",
        "1e-",
        "0.0000001",
        "360.000001",
        "1.2.3",
        "++1",
        "90deg",
    ] {
        assert!(Angle::parse_micro(text).is_err(), "{text}");
    }
}
