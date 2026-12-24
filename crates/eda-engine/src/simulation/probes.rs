//! Measurement identity is independent of display names and visibility.
use super::*;

/// Absent on legacy sensors which also acquire power during DC.
#[derive(schemars::JsonSchema, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PinMode {
    Current,
    Power,
    Both,
}

#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProbeStyle {
    pub alias: String,
    pub color: Option<[u8; 3]>,
    pub hide_name: bool,
    pub hide_value: bool,
}

#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProbeDisplay {
    pub styles: BTreeMap<String, ProbeStyle>,
    pub offsets: BTreeMap<String, Point>,
    /// Voltage, device power, output current.
    pub operating: [bool; 3],
}

pub fn difference_label([a, b]: &[String; 2]) -> String {
    format!("{a} − {b} [V]")
}

impl Setup {
    pub fn measures_current(&self, pin: &PinProbe) -> bool {
        self.pin_modes.get(&pin.label()) != Some(&PinMode::Power)
            && !self.disabled_probes.contains(&pin.label())
    }
    pub fn measures_power(&self, pin: &PinProbe) -> bool {
        !self.disabled_probes.contains(&pin.power_label())
            && match self.pin_modes.get(&pin.label()) {
                Some(PinMode::Current) => false,
                Some(_) => true,
                None => self.analysis == Analysis::OperatingPoint && self.measures_current(pin),
            }
    }
    pub fn sensing(&self, pin: &PinProbe) -> bool {
        self.measures_current(pin) || self.measures_power(pin)
    }
}

/// Values reserved for schematic annotations. Never populate the captured
/// waveform list or satisfy a requested check from these additional sensors.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperatingReadings {
    pub volts: BTreeMap<String, f64>,
    pub outward: BTreeMap<String, f64>,
    pub watts: BTreeMap<String, f64>,
}

#[derive(Debug, Default)]
pub(super) struct OperatingSensors {
    pub ground: String,
    pub nodes: BTreeMap<String, String>,
    pub terminals: Vec<(PinProbe, String, String)>,
}
impl OperatingSensors {
    pub fn read(&self, traces: &[Trace]) -> Result<OperatingReadings> {
        let mut op = OperatingReadings::default();
        let samples: BTreeMap<_, _> = traces.iter().map(|t| (&t.label, t.values[0])).collect();
        op.volts.insert(self.ground.clone(), 0.);
        for (node, key) in &self.nodes {
            op.volts.insert(
                node.clone(),
                *samples.get(key).context("Missing node voltage")?,
            );
        }
        for (pin, node, key) in &self.terminals {
            let inward = *samples.get(key).context("Missing terminal current")?;
            ensure!(
                op.outward.insert(pin.label(), -inward).is_none(),
                "Ambiguous terminal label {}",
                pin.label()
            );
            let total = op.watts.entry(pin.reference.clone()).or_default();
            *total += inward * op.volts.get(node).context("Missing terminal voltage")?;
            ensure!(total.is_finite(), "Invalid device power");
        }
        Ok(op)
    }
}
