//! Compile synchronized binary words to the same PWL sources as single GPIOs.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bus {
    pub nets: Vec<String>,
    pub reference: String,
    pub words: String,
    pub low: f64,
    pub high: f64,
    pub period: f64,
}
impl Bus {
    pub fn compile(&self) -> Result<Vec<Source>> {
        let width = self.nets.len();
        ensure!(
            (1..=16).contains(&width)
                && self.nets.iter().collect::<BTreeSet<_>>().len() == width
                && !self.nets.contains(&self.reference),
            "Choose 1–16 distinct data lines and a separate reference"
        );
        let words = self.words.split_whitespace().collect::<Vec<_>>();
        ensure!(
            (1..=256).contains(&words.len())
                && words
                    .iter()
                    .all(|s| s.len() == width && s.bytes().all(|v| matches!(v, b'0' | b'1'))),
            "Use 1–256 space-separated binary words of width {width}"
        );
        ensure!(
            self.high > self.low
                && self.high.is_finite()
                && self.low.is_finite()
                && self.period.is_finite()
                && self.period > 0.,
            "Check high, low and word time"
        );
        Ok(self
            .nets
            .iter()
            .enumerate()
            .map(|(i, n)| Source {
                positive: n.clone(),
                negative: self.reference.clone(),
                dc: self.low,
                ac: 0.,
                high: self.high,
                period: self.period,
                pattern: words.iter().map(|w| char::from(w.as_bytes()[i])).collect(),
                ..Default::default()
            })
            .collect())
    }
}
