use eda_engine::Command;
use eda_format::{FormatError, cfb, history, model_codec};
use eda_model::{DocumentKind, Id, Manifest};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Version {
    pub key: String,
    pub revision: u64,
    pub saved_unix_seconds: u64,
    pub bytes: u64,
}
fn document(
    manifest_path: &Path,
    manifest: &Manifest,
    id: Id,
) -> Result<(DocumentKind, PathBuf), FormatError> {
    let doc = manifest
        .documents
        .iter()
        .find(|d| {
            d.id == id
                && matches!(
                    d.kind,
                    DocumentKind::ActiveBom
                        | DocumentKind::Pcb
                        | DocumentKind::Schematic
                        | DocumentKind::Drawing
                )
        })
        .ok_or_else(|| {
            FormatError::Invalid("Expected a project schematic, ActiveBOM, drawing or PCB".into())
        })?;
    Ok((doc.kind, manifest_path.with_file_name(&doc.path)))
}
pub fn versions(path: &Path, manifest: &Manifest, id: Id) -> Result<Vec<Version>, FormatError> {
    document(path, manifest, id)?;
    let dir = history::member_dir(path.parent().unwrap(), manifest, id)?;
    let mut entries = Vec::new();
    for backup in history::retained_in(&dir)? {
        let Some(key) = backup.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(stem) = key.strip_suffix(".bak") else {
            continue;
        };
        let mut fields = stem.split('-');
        let (Some(time), Some(revision), Some(_)) = (
            fields.next().and_then(|s| s.parse::<u64>().ok()),
            fields.next().and_then(|s| s.parse().ok()),
            fields.next(),
        ) else {
            continue;
        };
        let meta = backup.symlink_metadata()?;
        if meta.is_file() {
            entries.push(Version {
                key: key.into(),
                revision,
                saved_unix_seconds: time / 1_000_000_000,
                bytes: meta.len(),
            });
        }
    }
    Ok(entries)
}
pub fn restore(
    path: &Path,
    state: &eda_model::ProjectState,
    id: Id,
    key: &str,
) -> Result<Command, FormatError> {
    let (kind, doc) = document(path, &state.manifest, id)?;
    let dir = history::member_dir(path.parent().unwrap(), &state.manifest, id)?;
    let archive = history::retained_in(&dir)?
        .into_iter()
        .find(|f| f.file_name().and_then(|n| n.to_str()) == Some(key))
        .ok_or_else(|| FormatError::Invalid("Version is no longer retained".into()))?;
    if !archive.symlink_metadata()?.is_file() {
        return Err(FormatError::Invalid("Invalid archive".into()));
    }
    if kind == DocumentKind::ActiveBom {
        let doc = eda_format::project_io::parse_bom(&std::fs::read(archive)?)?;
        if doc.id != id {
            return Err(FormatError::Invalid("Wrong ActiveBOM archive".into()));
        }
        return Ok(Command::SetActiveBom {
            settings: Box::new(doc.settings),
        });
    }
    if kind == DocumentKind::Drawing {
        use eda_engine::publishing::{Book, Drawing};
        let invalid = || FormatError::Invalid("Invalid drawing archive".into());
        let file: eda_model::project::DrawingFile =
            serde_json::from_slice(&std::fs::read(archive)?).map_err(|_| invalid())?;
        let drawing: Drawing = serde_json::from_value(file.content).map_err(|_| invalid())?;
        if file.id != id || drawing.id != id {
            return Err(invalid());
        }
        let mut book = Book::read(state).map_err(|_| invalid())?;
        *book
            .documents
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(invalid)? = drawing;
        return Ok(Command::SetDocumentation {
            book: serde_json::json!(book),
        });
    }
    let native = cfb::read(&archive)?;
    if native.id != id {
        return Err(FormatError::Invalid(
            "Archive document identity mismatch".into(),
        ));
    }
    let (command, mut expected) = match kind {
        DocumentKind::Pcb => {
            let board = Box::new(model_codec::decode_pcb(&native)?);
            let encoded = model_codec::encode_pcb(&board)?;
            (Command::RestoreBoard { board }, encoded)
        }
        DocumentKind::Schematic => {
            let schematic = Box::new(model_codec::decode_schematic(&native)?);
            let encoded = model_codec::encode_schematic(&schematic)?;
            (Command::RestoreSchematic { schematic }, encoded)
        }
        _ => return Err(FormatError::Invalid("Unsupported document".into())),
    };
    // Save preserves opaque extensions from the working document. Only stage a
    // restore when that will reproduce the extensions of the retained version.
    let mut on_save = expected.clone();
    model_codec::preserve_unknown(&native, &mut expected)?;
    model_codec::preserve_unknown(&cfb::read(&doc)?, &mut on_save)?;
    if expected != on_save {
        return Err(FormatError::Invalid(
            "Archived extension data differs from the working file".into(),
        ));
    }
    Ok(command)
}
