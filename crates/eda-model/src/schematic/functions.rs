use super::{ElectricalType, Id, Pin, Symbol};
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinGraphic {
    #[default]
    Line,
    Clock,
    Inverted,
    InvertedClock,
    InputLow,
    OutputLow,
    ClockLow,
    EdgeClockHigh,
    NonLogic,
}

impl PinGraphic {
    pub const ALL: [Self; 9] = [
        Self::Line,
        Self::Clock,
        Self::Inverted,
        Self::InvertedClock,
        Self::InputLow,
        Self::OutputLow,
        Self::ClockLow,
        Self::EdgeClockHigh,
        Self::NonLogic,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinFunction {
    pub name: String,
    pub electrical_type: ElectricalType,
    pub graphic: PinGraphic,
}
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PinFunctions {
    pub graphic: PinGraphic,
    /// Base decorations are regular library artwork. Suppress them only
    /// in a rendered occurrence with a different graphic.
    pub decorations: Vec<Id>,
    pub alternatives: Vec<PinFunction>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinDisplay {
    Literal(String),
    Checked { base: bool, functions: Vec<String> },
}
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PinAssignment {
    pub active: Option<String>,
    pub display: Option<PinDisplay>,
    pub show_number: Option<bool>,
    pub show_name: Option<bool>,
    /// Unknown assignment explicitly reported and reset during migration.
    pub unresolved: Option<String>,
}
impl PinAssignment {
    pub fn shown(&self, pin: &Pin, functions: &[PinFunction]) -> String {
        match &self.display {
            Some(PinDisplay::Literal(s)) => s.clone(),
            Some(PinDisplay::Checked {
                base,
                functions: checked,
            }) => base
                .then_some(pin.name.as_str())
                .into_iter()
                .chain(
                    functions
                        .iter()
                        .filter(|f| checked.contains(&f.name))
                        .map(|f| f.name.as_str()),
                )
                .collect::<Vec<_>>()
                .join("/"),
            None => self.active.as_ref().unwrap_or(&pin.name).clone(),
        }
    }
}
impl Symbol {
    pub fn functions(&self, pin: &Pin) -> &[PinFunction] {
        self.display
            .pin_functions
            .get(&pin.id)
            .map_or(&[], |d| d.alternatives.as_slice())
    }
    pub fn active_function(&self, pin: &Pin, options: &super::PartOptions) -> Option<&PinFunction> {
        let name = options.pin_assignments.get(&pin.number)?.active.as_ref()?;
        self.functions(pin).iter().find(|f| &f.name == name)
    }
    pub fn effective_type(&self, pin: &Pin, options: &super::PartOptions) -> ElectricalType {
        self.active_function(pin, options)
            .map_or(pin.electrical_type, |f| f.electrical_type)
    }
    pub fn implicit_supply<'a>(
        &self,
        pin: &'a Pin,
        options: &super::PartOptions,
    ) -> Option<&'a String> {
        match self.active_function(pin, options) {
            Some(f) if pin.hidden && f.electrical_type != ElectricalType::PowerInput => None,
            Some(_) if pin.hidden && pin.electrical_type != ElectricalType::PowerInput => {
                Some(&pin.name)
            }
            _ => pin.hidden_net.as_ref(),
        }
    }
    pub fn validate_functions(&self) -> Result<(), String> {
        for (id, d) in &self.display.pin_functions {
            let Some(pin) = self.pins.iter().find(|p| p.id == *id) else {
                return Err(format!(
                    "{} has orphaned pin functions. Restore the pin or remove its functions.",
                    self.name
                ));
            };
            let mut names = std::collections::HashSet::from([&pin.name]);
            for f in &d.alternatives {
                if f.name.trim().is_empty()
                    || !names.insert(&f.name)
                    || f.name.contains(['\n', '\r'])
                {
                    return Err(format!(
                        "{} pin {} · invalid function {:?}. Enter unique, nonempty names and retry.",
                        self.name, pin.number, f.name
                    ));
                }
            }
        }
        Ok(())
    }
    pub fn validate_assignment(&self, number: &str, a: &PinAssignment) -> Result<(), String> {
        let fail = |what: &str| {
            format!("pin {number} · {what}. Reset or reassign the pin before updating.")
        };
        let p = self
            .pins
            .iter()
            .find(|p| p.number == number)
            .ok_or_else(|| fail("pin missing"))?;
        let lookup = |name: &String| {
            self.functions(p)
                .iter()
                .find(|f| &f.name == name)
                .ok_or_else(|| fail(&format!("missing function {name:?}")))
        };
        if let Some(name) = &a.active {
            let f = lookup(name)?;
            if p.hidden
                && f.electrical_type == ElectricalType::PowerInput
                && (p.name.trim().is_empty() || p.name == "~")
            {
                return Err(fail("supply needs a base name"));
            }
        }
        match &a.display {
            Some(PinDisplay::Literal(s)) if s.trim().is_empty() || s.contains(['\n', '\r']) => {
                return Err(fail("invalid temporary name"));
            }
            Some(PinDisplay::Checked { base, functions }) => {
                let mut seen = std::collections::HashSet::new();
                if !base && functions.is_empty() {
                    return Err(fail("empty display selection"));
                }
                for name in functions {
                    lookup(name)?;
                    if !seen.insert(name) {
                        return Err(fail("duplicate display selection"));
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
