//! KiCad 10 stores a seeded MurmurHash3 x64-128 over decompressed data.
//! Its streaming word padding differs from the standard final block. See
//! 10.0.6 include/embedded_files.h and libs/kimath/include/mmh3_hash.h.
use super::*;
use base64::Engine;
use sha2::{Digest, Sha256};

fn checksum(bytes: &[u8]) -> String {
    // Public-domain MurmurHash3, Austin Appleby. KiCad pads a partial
    // block to the NEXT word, omitting the tail if padding fills it.
    fn mix(mut x: u64) -> u64 {
        x = (x ^ (x >> 33)).wrapping_mul(0xff51afd7ed558ccd);
        x = (x ^ (x >> 33)).wrapping_mul(0xc4ceb9fe1a85ec53);
        x ^ (x >> 33)
    }
    const A: u64 = 0x87c37b91114253d5;
    const B: u64 = 0x4cf5ad432745937f;
    let low = |s: &[u8]| {
        u64::from_le_bytes(s[..8].try_into().unwrap())
            .wrapping_mul(A)
            .rotate_left(31)
            .wrapping_mul(B)
    };
    let high = |s: &[u8]| {
        u64::from_le_bytes(s[8..].try_into().unwrap())
            .wrapping_mul(B)
            .rotate_left(33)
            .wrapping_mul(A)
    };
    let mut a = 0xabba2345_u64;
    let mut b = a;
    let (blocks, tail) = bytes.as_chunks::<16>();
    for block in blocks {
        a = (a ^ low(block))
            .rotate_left(27)
            .wrapping_add(b)
            .wrapping_mul(5)
            .wrapping_add(0x52dce729);
        b = (b ^ high(block))
            .rotate_left(31)
            .wrapping_add(a)
            .wrapping_mul(5)
            .wrapping_add(0x38495ab5);
    }

    let mut len = bytes.len() as u64;
    if !tail.is_empty() {
        len += 4 - len % 4;
        if !len.is_multiple_of(16) {
            let mut padded = [0; 16];
            padded[..tail.len()].copy_from_slice(tail);
            a ^= low(&padded);
            b ^= high(&padded);
        }
    }
    a = (a ^ len).wrapping_add(b ^ len);
    b = (b ^ len).wrapping_add(a);
    a = mix(a).wrapping_add(mix(b));
    b = mix(b).wrapping_add(a);
    format!("{a:016X}{b:016X}")
}

pub(super) fn read(scopes: &[&Node], name: &str, pdf: bool, limit: usize) -> Result<Vec<u8>> {
    ensure!(
        !name.contains(['/', '\\', ':']),
        "Invalid embedded filename"
    );
    let mut content = None;
    let mut expected: Option<&str> = None;
    for scope in scopes {
        let mut seen = false;
        for file in scope
            .children("embedded_files")
            .flat_map(|n| n.children("file"))
        {
            if !file.children("name").any(|n| n.atom(1).ok() == Some(name)) {
                continue;
            }
            file.scalar("name")?;
            ensure!(!seen, "Duplicate embedded filename");
            seen = true;
            let kind = file.scalar("type")?;
            ensure!(
                kind == "other" || pdf && kind == "datasheet",
                "Wrong embedded type {kind}"
            );
            let digest = file
                .scalar("checksum")
                .context("Missing embedded checksum")?;
            ensure!(
                expected.is_none_or(|s| s.eq_ignore_ascii_case(digest)),
                "Ambiguous embedded references · checksum mismatch"
            );
            expected = Some(digest);
            if file.children("data").next().is_some() {
                ensure!(
                    content.replace(file.one("data")?).is_none(),
                    "Ambiguous embedded payloads"
                );
            }
        }
    }
    let data = content.context("Missing embedded payload")?;
    let mut text = String::new();
    for i in 1..data.items().len() {
        let piece = data.atom(i)?;
        ensure!(
            text.len() + piece.len() <= 2 * limit,
            "Excessive embedded data"
        );
        text.push_str(piece);
    }
    let encoded = text
        .strip_prefix('|')
        .and_then(|s| s.strip_suffix('|'))
        .context("Malformed embedded data")?;
    let compressed = base64::engine::general_purpose::STANDARD.decode(encoded)?;
    let mut reader = zstd::stream::read::Decoder::new(compressed.as_slice())?;
    reader.window_log_max(25)?;
    let mut bytes = vec![];
    reader.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "Excessive decompressed size");
    let expected = expected.context("Missing checksum")?;
    let actual = if expected.len() == 64 {
        format!("{:x}", Sha256::digest(&bytes))
    } else {
        checksum(&bytes)
    };
    ensure!(
        expected.eq_ignore_ascii_case(&actual),
        "Embedded checksum mismatch"
    );
    Ok(bytes)
}

#[test]
fn kicad_10_tail_padding() {
    assert_eq!(
        checksum(b"* passive resistance\n.subckt TEST_R A B\nR1 A B 1k\n.ends TEST_R\n"),
        "2C0A4FC22A5692F3F745D8E1857D1358"
    );
}
