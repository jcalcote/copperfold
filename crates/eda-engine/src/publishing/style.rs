use super::*;
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Tolerance {
    #[default]
    None,
    Symmetric,
    Bilateral,
    Limits,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct DimensionStyle {
    pub precision: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary_precision: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary_tolerance_precision: Option<u8>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub arrows: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub outside: bool,
    pub tolerance_precision: u8,
    pub tolerance: Tolerance,
    pub plus: f64,
    pub minus: f64,
    pub inches: bool,
    pub dual: bool,
    pub show_units: bool,
    pub prefix: String,
    pub height: f64,
    pub width: f64,
    pub gap: f64,
    pub overrun: f64,
}
impl Default for DimensionStyle {
    fn default() -> Self {
        Self {
            precision: None,
            secondary_precision: None,
            secondary_tolerance_precision: None,
            arrows: false,
            outside: false,
            tolerance_precision: 3,
            tolerance: Tolerance::None,
            plus: 0.,
            minus: 0.,
            inches: false,
            dual: false,
            show_units: false,
            prefix: String::new(),
            height: 2.7,
            width: 0.18,
            gap: 0.,
            overrun: 0.,
        }
    }
}
impl DimensionStyle {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub(super) fn valid(&self) -> bool {
        self.precision.unwrap_or(0) <= 5
            && self.secondary_precision.unwrap_or(0) <= 5
            && self.secondary_tolerance_precision.unwrap_or(0) <= 5
            && self.tolerance_precision <= 5
            && self.prefix.len() <= 256
            && [self.plus, self.minus]
                .into_iter()
                .all(|v| (0.0..=10000.).contains(&v))
            && (0.5..=30.).contains(&self.height)
            && (0.01..=5.).contains(&self.width)
            && [self.gap, self.overrun]
                .into_iter()
                .all(|v| (0.0..=100.).contains(&v))
    }
    pub(super) fn label(&self, value: f64, angular: bool) -> String {
        let fmt = |inch: bool| {
            let divisor = if inch { 25.4 } else { 1. };
            let (v, p, m) = (value / divisor, self.plus / divisor, self.minus / divisor);
            let second = inch != self.inches && !angular;
            let n = if second {
                self.secondary_precision.or(self.precision)
            } else {
                self.precision
            }
            .unwrap_or(if angular { 2 } else { 3 }) as usize;
            let t = if second {
                self.secondary_tolerance_precision
                    .unwrap_or(self.tolerance_precision)
            } else {
                self.tolerance_precision
            } as usize;
            let mut label = match self.tolerance {
                Tolerance::None => format!("{v:.n$}"),
                Tolerance::Symmetric => format!("{v:.n$} ±{p:.t$}"),
                Tolerance::Bilateral => format!("{v:.n$} +{p:.t$}/−{m:.t$}"),
                Tolerance::Limits => format!("{:.t$} … {:.t$}", v - m, v + p),
            };
            if angular {
                label.push('°');
            } else if inch || self.show_units || self.dual {
                label.push_str(if inch { " in" } else { " mm" });
            }
            label
        };
        let mut s = fmt(self.inches && !angular);
        if self.dual && !angular {
            s.push_str(&format!(" [{}]", fmt(!self.inches)));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits_convert_before_rounding_and_keep_angle_units() {
        let mut style = DimensionStyle {
            precision: Some(3),
            tolerance: Tolerance::Bilateral,
            plus: 0.254,
            minus: 0.127,
            inches: true,
            ..Default::default()
        };
        assert_eq!(style.label(25.4, false), "1.000 +0.010/−0.005 in");
        style.tolerance = Tolerance::Limits;
        assert_eq!(style.label(25.4, false), "0.995 … 1.010 in");
        style.dual = true;
        style.precision = Some(0);
        style.secondary_precision = Some(1);
        style.secondary_tolerance_precision = Some(2);
        assert_eq!(
            style.label(25.49, false),
            "0.999 … 1.014 in [25.36 … 25.74 mm]"
        );
        assert_eq!(style.label(25.49, true), "25.363 … 25.744°");
        style.tolerance = Tolerance::Symmetric;
        assert_eq!(style.label(-25.4, false), "-1 ±0.010 in [-25.4 ±0.25 mm]");
        style.plus = -0.1;
        assert!(!style.valid());
        style.plus = 0.1;
        style.secondary_precision = Some(6);
        assert!(!style.valid());
    }
}
