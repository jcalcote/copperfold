//! Keep duplicate settings visible before normal JSON object construction.
//! A repeated class, rule collection or field can hide the binding minimum.
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, SeqAccess, Visitor},
};
use serde_json::Value;

struct Setting(Value);

impl<'de> Deserialize<'de> for Setting {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(SettingsVisitor).map(Self)
    }
}
struct SettingsVisitor;
impl<'de> Visitor<'de> for SettingsVisitor {
    type Value = Value;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a KiCad project setting")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<Self::Value, A::Error> {
        let mut result = serde_json::Map::new();
        while let Some(key) = fields.next_key::<String>()? {
            if result.contains_key(&key) {
                return Err(A::Error::custom(format!(
                    "Duplicate KiCad project setting {key}"
                )));
            }
            result.insert(key, fields.next_value::<Setting>()?.0);
        }
        Ok(Value::Object(result))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut entries: A) -> Result<Value, A::Error> {
        let mut result = Vec::new();
        while let Some(Setting(value)) = entries.next_element()? {
            result.push(value);
        }
        Ok(Value::Array(result))
    }
    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
}
pub(super) fn read(path: &std::path::Path) -> anyhow::Result<Value> {
    if super::legacy::ext(path, "pro")
        || super::legacy::ext(path, "kicad_sch")
        || super::legacy::ext(path, "sch")
    {
        return Ok(serde_json::json!({}));
    }
    let data = std::fs::read(path)?;
    super::batch::observe(path, &data);
    Ok(serde_json::from_slice::<Setting>(&data)?.0)
}
