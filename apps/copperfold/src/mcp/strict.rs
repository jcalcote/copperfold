//! Model objects returned by queries can be passed back to a few original
//! commands. At this boundary, accept serde defaults and explicit nulls, but
//! never silently ignore a key or interpret an array as a named struct.
//! Keep this separate from native readers and their compatibility behavior.
use serde::de::{self, DeserializeOwned, Deserializer, Error as _, IntoDeserializer, Visitor};
use serde_json::{Error, Value};

pub(super) fn decode<T: DeserializeOwned>(value: &Value) -> Result<T, String> {
    T::deserialize(Strict(value)).map_err(|e| e.to_string())
}

struct Strict<'a>(&'a Value);

impl<'de> IntoDeserializer<'de, Error> for Strict<'de> {
    type Deserializer = Self;
    fn into_deserializer(self) -> Self {
        self
    }
}

impl<'de> Deserializer<'de> for Strict<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.0 {
            Value::Object(_) => self.deserialize_map(visitor),
            Value::Array(a) => {
                de::value::SeqDeserializer::new(a.iter().map(Strict)).deserialize_any(visitor)
            }
            primitive => primitive.deserialize_any(visitor),
        }
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let object = self
            .0
            .as_object()
            .ok_or_else(|| Error::custom("Expected a named object"))?;
        // Visit adjacent tags first. Serde otherwise buffers the payload
        // and loses our checks when replaying data before its variant name.
        let tag = if object.contains_key("operation") && object.contains_key("args") {
            "operation"
        } else {
            "kind"
        };
        let fields = object
            .get_key_value(tag)
            .into_iter()
            .chain(object.iter().filter(|(k, _)| *k != tag));
        visitor.visit_map(de::value::MapDeserializer::new(
            fields.map(|(k, v)| (k.as_str(), Strict(v))),
        ))
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        let object = self
            .0
            .as_object()
            .ok_or_else(|| Error::custom(format!("Expected {name} object")))?;
        for key in object.keys() {
            if !fields.contains(&key.as_str()) {
                return Err(Error::unknown_field(key, fields));
            }
        }
        self.deserialize_map(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.0.is_null() {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        if let Value::Object(object) = self.0 {
            if object.len() != 1 {
                return Err(Error::custom("Expected one variant"));
            }
            let fields = object.iter().map(|(k, v)| (k.as_str(), Strict(v)));
            return de::value::MapAccessDeserializer::new(de::value::MapDeserializer::new(fields))
                .deserialize_enum(name, variants, visitor);
        }
        self.0.deserialize_enum(name, variants, visitor)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
        Err(Error::custom("Unexpected field"))
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct identifier
    }
}

#[test]
fn r14_round_trips_reject_lossy_structs() {
    use eda_engine::{Command, Engine, eco, fixture, schematic_selection::Block};
    use serde_json::json;
    let state = fixture::power_io();
    let c = &state.schematic.components[0];
    for block in [
        Block::capture(&state, &[c.id]).unwrap(),
        Block::snippet(&state, &[c.id]).unwrap(),
    ] {
        let mut paste = json!({"operation":"paste_schematic_selection","args":{"sheet_id":c.sheet_id,"block":block,"transform":{"anchor":c.position,"destination":c.position,"rotation":0},"reset_designators":true}});
        paste["args"]["block"]["components"][0]["package_id"] = Value::Null;
        decode::<Command>(&paste).unwrap();
        let mut positional = paste.clone();
        positional["args"]["block"]["components"][0]["position"] = json!([0, 0]);
        assert!(decode::<Command>(&positional).is_err());
        paste["args"]["block"]["components"][0]["lock_desginator"] = json!(true);
        assert!(decode::<Command>(&paste).is_err());
    }
    let mut units = json!({"operation":"update_library_units","args":{"family_id":c.id,"units":state.symbols.symbols}});
    units["args"]["units"][0]["artwork"] =
        json!([{"id":c.id,"width":1,"filled":false,"vertices":[c.position,c.position]}]);
    decode::<Command>(&units).unwrap();
    units["args"]["units"][0]["artwork"][0]["vertices"][0] = json!([1, 2]);
    assert!(decode::<Command>(&units).is_err());
    let engine = Engine::new(state);
    let mut proposal = json!(eco::propose(engine.snapshot(), engine.revision()));
    decode::<eco::EcoProposal>(&proposal).unwrap();
    proposal["rows"][0]["operation"]["data"]["ignore"] = json!(true);
    assert!(decode::<eco::EcoProposal>(&proposal).is_err());
}
