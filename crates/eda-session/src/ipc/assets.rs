//! Wire-only compression for native snapshots. Never infer equality from a
//! footprint ID, filename, placement or revision. The authenticated client
//! advertises only digests of immutable bytes it still holds for this call.
use super::*;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
pub(crate) type Assets = BTreeMap<String, Arc<String>>;
pub(crate) type Cache = Arc<Mutex<Arc<Assets>>>;

fn key(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

pub(crate) fn encode(state: &ProjectState, known: Option<&[String]>, cache: &Cache) -> Value {
    let Some(known) = known else {
        return serde_json::to_value(state).unwrap();
    };
    let previous = cache.lock().unwrap().clone();
    let mut current = Assets::new();
    let mut state = state.clone();
    let mut assets = BTreeMap::new();
    let mut pack = |model: &mut eda_model::schematic::StepModel| {
        for bytes in std::iter::once(&mut model.contents)
            .chain(model.assets.iter_mut().filter_map(|a| a.contents.as_mut()))
        {
            // A borrowed digest is valid only after a full byte comparison.
            let digest = previous
                .iter()
                .chain(current.iter())
                .find(|(_, old)| old.as_str() == bytes.as_str())
                .map_or_else(|| key(bytes), |(d, _)| d.clone());
            let original = std::mem::replace(bytes, digest.clone());
            let value = current.entry(digest.clone()).or_insert_with(|| {
                previous
                    .get(&digest)
                    .cloned()
                    .unwrap_or_else(|| Arc::new(original))
            });
            if !known.contains(&digest) {
                assets.entry(digest).or_insert_with(|| value.clone());
            }
        }
    };
    for fp in &mut state.footprints.footprints {
        if let Some(model) = &mut fp.details.step {
            pack(model)
        }
        if let Some(eda_model::schematic::OriginalBody::Embedded(model)) =
            &mut fp.details.step_before_override
        {
            pack(model)
        }
    }
    for symbol in &mut state.symbols.symbols {
        if let Some(model) = symbol.import.as_mut().and_then(|i| i.step_model.as_mut()) {
            pack(model)
        }
    }
    *cache.lock().unwrap() = Arc::new(current);
    serde_json::json!({"snapshot":state,"step_bytes":assets})
}

pub(super) fn decode(value: &mut Value, known: &Assets, cache: &Cache) -> Result<(), ClientError> {
    // A protocol-1 owner without compression returns an ordinary full state.
    if value.get("step_bytes").is_none() {
        return Ok(());
    }
    let mut assets: Assets = Assets::new();
    let mut supplied: BTreeMap<String, String> =
        serde_json::from_value(value["step_bytes"].take())?;
    for (id, text) in &supplied {
        if key(text) != *id {
            return Err(ClientError::WrongResponse);
        }
    }
    let mut state: ProjectState = serde_json::from_value(value["snapshot"].take())?;
    let mut restore = |model: &mut eda_model::schematic::StepModel| -> Result<(), ClientError> {
        for id in std::iter::once(&mut model.contents)
            .chain(model.assets.iter_mut().filter_map(|a| a.contents.as_mut()))
        {
            let bytes = assets
                .get(id)
                .or_else(|| known.get(id))
                .cloned()
                .or_else(|| supplied.remove(id).map(Arc::new))
                .ok_or(ClientError::WrongResponse)?;
            let digest = std::mem::replace(id, bytes.as_ref().clone());
            assets.insert(digest, bytes);
        }
        Ok(())
    };
    for fp in &mut state.footprints.footprints {
        if let Some(model) = &mut fp.details.step {
            restore(model)?
        }
        if let Some(eda_model::schematic::OriginalBody::Embedded(model)) =
            &mut fp.details.step_before_override
        {
            restore(model)?
        }
    }
    for symbol in &mut state.symbols.symbols {
        if let Some(model) = symbol.import.as_mut().and_then(|i| i.step_model.as_mut()) {
            restore(model)?
        }
    }
    *value = serde_json::to_value(state)?;
    *cache.lock().unwrap() = Arc::new(assets);
    Ok(())
}

// The old protocol cannot decode StepEdit, so it cannot accidentally install
// a digest as model data. The current project cache supplies only matching, previously verified bytes.
pub(super) fn compress(operation: &mut Operation, known: &Assets) {
    let Operation::Execute {
        expected_revision,
        command,
        ..
    } = operation
    else {
        return;
    };
    let Command::SetStepModel {
        footprint,
        model: Some(model),
    } = command.as_mut()
    else {
        return;
    };
    let mut reused = vec![];
    for (index, text) in std::iter::once(Some(&mut model.contents))
        .chain(model.assets.iter_mut().map(|a| a.contents.as_mut()))
        .enumerate()
    {
        if let Some(text) = text
            && !text.is_empty()
            && let Some((digest, _)) = known
                .iter()
                .find(|(_, bytes)| bytes.as_str() == text.as_str())
        {
            reused.push((index, digest.clone()));
        }
    }
    // Partial substitutions can reorder occurrences. Transfer them normally.
    if !reused.is_empty()
        && reused.len() == 1 + model.assets.iter().filter(|a| a.contents.is_some()).count()
    {
        for text in std::iter::once(&mut model.contents)
            .chain(model.assets.iter_mut().filter_map(|a| a.contents.as_mut()))
        {
            text.clear()
        }
        *operation = Operation::StepEdit {
            expected_revision: *expected_revision,
            footprint: *footprint,
            model: Box::new(std::mem::take(model)),
            reused,
        };
    }
}

pub(crate) fn expand(cache: &Cache, operation: &mut Operation, revision: ProjectRevision) -> bool {
    let Operation::StepEdit {
        expected_revision,
        footprint,
        model,
        reused,
    } = operation
    else {
        return true;
    };
    if revision != *expected_revision {
        return false;
    }
    let current = cache.lock().unwrap().clone();
    for (index, digest) in reused {
        let Some(text) = current.get(digest).map(|s| s.as_str()) else {
            return false;
        };
        if *index == 0 {
            model.contents = text.to_owned()
        } else if let Some(asset) = model.assets.get_mut(*index - 1) {
            asset.contents = Some(text.to_owned())
        } else {
            return false;
        }
    }
    *operation = Operation::Execute {
        preserve_wire_segments: false,
        expected_revision: revision,
        command: Box::new(Command::SetStepModel {
            footprint: *footprint,
            model: Some(std::mem::take(model.as_mut())),
        }),
    };
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_model::schematic::{OriginalBody, StepAsset, StepModel};
    #[test]
    fn repeated_models_and_hidden_originals_refresh_by_bytes() {
        let mut state = eda_engine::fixture::power_io();
        let fp = &mut state.footprints.footprints[0];
        let model = StepModel {
            contents: "abcdef".repeat(400_000),
            assets: vec![StepAsset {
                name: "hidden".into(),
                contents: Some("second".repeat(5000)),
            }],
            ..Default::default()
        };
        fp.details.step_before_override = Some(OriginalBody::Embedded(Box::new(model.clone())));
        fp.details.step = Some(model);
        let server = Cache::default();
        let client = Cache::default();
        let exchange = |state: &ProjectState, count: usize| {
            let previous = client.lock().unwrap().clone();
            let mut v = encode(
                state,
                Some(&previous.keys().cloned().collect::<Vec<_>>()),
                &server,
            );
            assert_eq!(v["step_bytes"].as_object().unwrap().len(), count);
            if count == 0 {
                assert!(serde_json::to_vec(&v).unwrap().len() < 1_000_000)
            }
            decode(&mut v, &previous, &client).unwrap();
            assert_eq!(v, serde_json::to_value(state).unwrap());
        };
        exchange(&state, 2);
        exchange(&state, 0);
        state.footprints.footprints[0]
            .details
            .step
            .as_mut()
            .unwrap()
            .contents
            .replace_range(1..2, "x");
        exchange(&state, 1);
        exchange(&state, 0);
        let mut v = encode(&state, Some(&[]), &server);
        *v["step_bytes"]
            .as_object_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap() = Value::from("bad");
        assert!(decode(&mut v, &Default::default(), &client).is_err());
        let mut v = encode(&state, None, &server);
        decode(&mut v, &Default::default(), &client).unwrap();
        assert_eq!(v, serde_json::to_value(state).unwrap());
    }
}
