//! Reversible source encoding shared by native storage and SPICE acquisition.
//! The digest covers the supplier's original bytes, including BOM and line endings.
use crate::FormatError;
use eda_model::schematic::{SpiceAsset, SpiceEncoding};
use sha2::{Digest, Sha256};

pub const LIMIT: usize = 256 * 1024;

// Undefined C1 slots are never valid characters in this dialect.
const C1: [char; 32] = [
    '€', '\0', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\0', 'Ž', '\0', '\0', '‘',
    '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\0', 'ž', 'Ÿ',
];

pub fn decode(bytes: &[u8]) -> Result<(SpiceEncoding, String), FormatError> {
    if bytes.len() > LIMIT {
        return Err(FormatError::Invalid("Model exceeds 256 KiB".into()));
    }
    let (encoding, contents) = if let Ok(text) = std::str::from_utf8(bytes) {
        (SpiceEncoding::Utf8, text.to_owned())
    } else {
        if bytes.starts_with(&[255, 254])
            || bytes.starts_with(&[254, 255])
            || bytes.starts_with(&[239, 187, 191])
        {
            return Err(FormatError::Invalid(
                "Unsupported encoding or damaged UTF-8 BOM source".into(),
            ));
        }
        let mut text = String::with_capacity(bytes.len());
        for (i, &b) in bytes.iter().enumerate() {
            let ch = if (128..160).contains(&b) {
                let ch = C1[usize::from(b - 128)];
                if ch == '\0' {
                    return Err(FormatError::Invalid(format!(
                        "Encoding error · undefined Windows-1252 byte {b:02X} at byte {}",
                        i + 1
                    )));
                }
                ch
            } else {
                char::from(b)
            };
            text.push(ch);
            if text.len() > LIMIT {
                return Err(FormatError::Invalid("Decoded model exceeds 256 KiB".into()));
            }
        }
        (SpiceEncoding::Windows1252, text)
    };
    for (i, line) in contents.lines().enumerate() {
        if line.chars().any(|c| c.is_control() && c != '\t') {
            return Err(FormatError::Invalid(format!(
                "Encoding error · binary or control character at line {}",
                i + 1
            )));
        }
    }
    Ok((encoding, contents))
}

pub fn original_bytes(asset: &SpiceAsset) -> Result<Vec<u8>, FormatError> {
    let invalid = || {
        FormatError::Invalid(format!(
            "Invalid SPICE source or digest for {} · {}",
            asset.source, asset.definition
        ))
    };
    if asset.contents.len() > LIMIT
        || asset.contents.trim().is_empty()
        || asset.source.trim().is_empty()
        || asset.definition.trim().is_empty()
    {
        return Err(invalid());
    }
    let bytes = match asset.encoding {
        SpiceEncoding::Utf8 => asset.contents.as_bytes().to_owned(),
        SpiceEncoding::Windows1252 => asset
            .contents
            .chars()
            .map(|c| match c as u32 {
                0..=127 | 160..=255 => Ok(c as u8),
                _ => C1
                    .iter()
                    .position(|&ch| ch == c)
                    .map(|n| 128 + n as u8)
                    .ok_or_else(invalid),
            })
            .collect::<Result<Vec<_>, _>>()?,
    };
    let (encoding, text) = decode(&bytes)?;
    if encoding != asset.encoding
        || text != asset.contents
        || asset.sha256 != format!("{:x}", Sha256::digest(&bytes))
    {
        return Err(invalid());
    }
    Ok(bytes)
}
