//! Project-owned original bytes. No paths or external resolvers. Geometry
//! checks are cheap during drag. Verify the payload at transaction boundaries.
mod jpeg;
use super::SheetGraphic;
use crate::Id;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{AnimationDecoder, ImageDecoder, ImageFormat as Format, ImageReader, RgbaImage};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{io::Cursor, sync::Arc};

const MAX_EDGE: u32 = 8192;
const PIXELS: u64 = 16_777_216;
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_IMAGE_DATA: usize = MAX_IMAGE_BYTES.div_ceil(3) * 4;

#[derive(
    Default, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct SheetImage {
    pub id: Id,
    pub filename: String,
    pub linked: bool,
    pub turn: u16,
    pub reflected: bool,
    pub pixels: [u32; 2],
    pub sha256: String,
    /// Original source scale spelling and effective density, before frame edits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported: Option<(crate::Point, String, u32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub data: Option<Arc<str>>,
}

impl SheetImage {
    pub fn read(filename: String, bytes: &[u8]) -> Result<(Self, u32)> {
        let (pic, density) = decode(bytes)?;
        Ok((
            Self {
                id: Id::new_v4(),
                filename,
                linked: true,
                turn: 0,
                reflected: false,
                pixels: [pic.width(), pic.height()],
                sha256: format!("{:x}", Sha256::digest(bytes)),
                imported: None,
                data: Some(STANDARD.encode(bytes).into()),
            },
            density,
        ))
    }
    pub fn from_base64(data: &str) -> Result<(Self, u32)> {
        ensure!(data.len() <= MAX_IMAGE_DATA, "Image data too large");
        let bytes = STANDARD.decode(data).context("Invalid image base64")?;
        let ext = format(&bytes)?.extensions_str()[0];
        Self::read(format!("Embedded.{ext}"), &bytes)
    }
    pub(super) fn valid(&self) -> bool {
        !self.id.is_nil()
            && self.turn < 360
            && self.turn.is_multiple_of(90)
            && !self.filename.trim().is_empty()
            && self.filename.len() <= 255
            && !self.filename.contains(['/', '\\'])
            && !self.filename.chars().any(char::is_control)
            && self.imported.as_ref().is_none_or(|(c, s, p)| {
                *p > 0
                    && c.x.unsigned_abs() < 1 << 40
                    && c.y.unsigned_abs() < 1 << 40
                    && s.len() <= 64
                    && s.parse::<f64>().is_ok_and(|x| x.is_finite() && x >= 0.)
            })
            && self.pixels.iter().all(|v| (1..=MAX_EDGE).contains(v))
            && self
                .data
                .as_ref()
                .is_some_and(|d| !d.is_empty() && d.len() <= MAX_IMAGE_DATA)
    }
    pub fn png(&self) -> Result<String> {
        let mut bytes = Cursor::new(Vec::new());
        self.rgba()?.write_to(&mut bytes, Format::Png)?;
        Ok(STANDARD.encode(bytes.into_inner()))
    }
    pub fn rgba(&self) -> Result<RgbaImage> {
        ensure!(self.valid(), "Invalid embedded image metadata");
        let bytes = STANDARD.decode(self.data.as_deref().unwrap())?;
        ensure!(
            format!("{:x}", Sha256::digest(&bytes)) == self.sha256,
            "Image checksum mismatch"
        );
        let (pic, _) = decode(&bytes)?;
        ensure!(
            [pic.width(), pic.height()] == self.pixels,
            "Image dimensions changed"
        );
        Ok(pic)
    }
    /// The image is mirrored in local X before rotation. Return the size in
    /// unrotated image axes and center in sheet millimeters for both renderers.
    pub fn placement(&self, g: &SheetGraphic) -> ([f64; 2], [f64; 2]) {
        let mm = 0.00000254;
        let a = g.start;
        let b = g.end;
        let center = [
            (a.x as f64 + b.x as f64) * mm / 2.,
            (a.y as f64 + b.y as f64) * mm / 2.,
        ];
        let mut size = [a.x.abs_diff(b.x) as f64 * mm, a.y.abs_diff(b.y) as f64 * mm];
        if !self.turn.is_multiple_of(180) {
            size.swap(0, 1)
        }
        if self.linked {
            let [w, h] = self.pixels.map(f64::from);
            let scale = (size[0] / w).min(size[1] / h);
            size = [scale * w, scale * h];
        }
        (center, size)
    }
}
pub fn validate_images<'a>(graphics: impl IntoIterator<Item = &'a SheetGraphic>) -> Result<()> {
    let mut budget = ImageBudget::default();
    for g in graphics {
        budget.include(g)?;
        if let Some(i) = &g.image {
            i.rgba()
                .with_context(|| format!("Invalid image {} ({})", i.filename, i.id))?;
        }
    }
    Ok(())
}

#[derive(Default)]
pub struct ImageBudget {
    ids: std::collections::HashSet<Id>,
    encoded: usize,
    pixels: u64,
}
impl ImageBudget {
    pub fn include(&mut self, g: &SheetGraphic) -> Result<()> {
        if g.kind != super::DrawingKind::Image && g.image.is_none() {
            return Ok(());
        }
        let i = g.image.as_ref().context("Missing sheet image")?;
        ensure!(
            g.valid() && self.ids.insert(i.id),
            "Invalid or duplicate image {}",
            i.id
        );
        self.encoded += i.data.as_ref().unwrap().len();
        self.pixels += u64::from(i.pixels[0]) * u64::from(i.pixels[1]);
        ensure!(
            self.encoded <= MAX_IMAGE_DATA * 3
                && self.pixels <= PIXELS * 2
                && self.ids.len() <= 1024,
            "Aggregate sheet image budget exceeded"
        );
        Ok(())
    }
}

fn dimensions(w: u32, h: u32) -> Result<()> {
    ensure!(
        (1..=MAX_EDGE).contains(&w)
            && (1..=MAX_EDGE).contains(&h)
            && u64::from(w) * u64::from(h) <= PIXELS,
        "Invalid or excessive image dimensions {w}×{h}"
    );
    Ok(())
}
#[allow(deprecated)] // The image crate recognizes PCX but requires our own reader.
fn format(bytes: &[u8]) -> Result<Format> {
    ensure!(
        (12..=MAX_IMAGE_BYTES).contains(&bytes.len()),
        "Invalid image length"
    );
    if bytes.starts_with(&[10, 5, 1, 8]) {
        return Ok(Format::Pcx);
    }
    if bytes.ends_with(b"TRUEVISION-XFILE.\0") {
        return Ok(Format::Tga);
    }
    Ok(image::guess_format(bytes)?)
}
#[allow(deprecated)]
fn decode(bytes: &[u8]) -> Result<(RgbaImage, u32)> {
    let fmt = format(bytes)?;
    let mut density = 0;
    match fmt {
        Format::Pcx => return Ok((pcx(bytes)?, 300)),
        Format::Png => {
            let mut rest = &bytes[8..];
            loop {
                ensure!(rest.len() >= 12, "Truncated PNG");
                let len = u32::from_be_bytes(rest[..4].try_into()?) as usize;
                ensure!(len <= rest.len() - 12, "Truncated PNG chunk");
                let (chunk, next) = rest.split_at(12 + len);
                rest = next;
                ensure!(
                    crc32fast::hash(&chunk[4..8 + len])
                        == u32::from_be_bytes(chunk[8 + len..].try_into()?),
                    "Bad PNG checksum"
                );
                match &chunk[4..8] {
                    b"acTL" => bail!("Animated PNG unsupported"),
                    b"pHYs" if len == 9 && chunk[16] == 1 => {
                        density = metric(u32::from_be_bytes(chunk[8..12].try_into()?))
                    }
                    b"IEND" => {
                        ensure!(len == 0 && rest.is_empty(), "Invalid PNG ending");
                        break;
                    }
                    _ => {}
                }
            }
        }
        Format::Jpeg => return jpeg::read(bytes),
        Format::Bmp => {
            ensure!(
                u32::from_le_bytes(bytes[2..6].try_into()?) as usize <= bytes.len(),
                "Truncated bitmap"
            );
            if bytes.len() >= 46 && u32::from_le_bytes(bytes[14..18].try_into()?) >= 40 {
                density = metric(u32::from_le_bytes(bytes[38..42].try_into()?));
            }
        }
        Format::Gif => ensure!(bytes.ends_with(&[59]), "Truncated GIF"),
        Format::Tiff => {
            use tiff::{
                decoder::{Decoder, ifd::Value},
                tags::Tag,
            };
            let mut reader = Decoder::new(Cursor::new(bytes))?;
            ensure!(!reader.more_images(), "Multi-page TIFF unsupported");
            if let Some(value) = reader.find_tag(Tag::XResolution)? {
                let Value::Rational(n, d) = value else {
                    bail!("Invalid TIFF density")
                };
                let x = n.checked_div(d).context("Invalid TIFF density")?;
                density =
                    if x > 1 && reader.find_tag_unsigned::<u16>(Tag::ResolutionUnit)? == Some(3) {
                        (f64::from(x) * 2.54).round() as u32
                    } else {
                        x
                    };
            }
        }
        Format::Ico => {
            // Pillow and wx accept RGB PNG in a 32-bit icon slot. Decode
            // the largest PNG directly, keeping the entire icon in storage.
            let count = usize::from(u16::from_le_bytes(bytes[4..6].try_into()?));
            ensure!(
                (1..=256).contains(&count) && bytes.len() >= 6 + 16 * count,
                "Invalid icon directory"
            );
            let mut largest = None;
            for e in bytes[6..6 + 16 * count].as_chunks::<16>().0 {
                let edge = |x: u8| if x == 0 { 256 } else { u32::from(x) };
                let (w, h) = (edge(e[0]), edge(e[1]));
                let size = u32::from_le_bytes(e[8..12].try_into()?) as usize;
                let offset = u32::from_le_bytes(e[12..16].try_into()?) as usize;
                ensure!(
                    offset >= 6 + 16 * count
                        && size > 0
                        && offset.saturating_add(size) <= bytes.len(),
                    "Truncated icon"
                );
                if largest.is_none_or(|(x, y, _)| x * y < w * h) {
                    largest = Some((w, h, &bytes[offset..offset + size]));
                }
            }
            if let Some((w, h, png)) = largest
                && png.starts_with(b"\x89PNG\r\n\x1a\n")
            {
                let (pic, _) = decode(png)?;
                ensure!(pic.dimensions() == (w, h), "Invalid icon dimensions");
                return Ok((pic, 300));
            }
        }
        Format::Pnm | Format::Tga => {}
        _ => bail!("Unsupported image encoding {fmt:?}"),
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(128 << 20);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), fmt);
    reader.limits(limits.clone());
    let decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    dimensions(w, h)?;
    ensure!(decoder.total_bytes() <= 128 << 20, "Excessive image data");
    if fmt == Format::Gif {
        let mut gif = image::codecs::gif::GifDecoder::new(Cursor::new(bytes))?;
        gif.set_limits(limits)?;
        let mut frames = gif.into_frames();
        let pic = frames.next().context("Missing GIF frame")??.into_buffer();
        ensure!(frames.next().is_none(), "Animated GIF unsupported");
        return Ok((pic, 300));
    }
    let pic = image::DynamicImage::from_decoder(decoder)?.into_rgba8();
    Ok((pic, if density <= 1 { 300 } else { density }))
}
fn metric(ppm: u32) -> u32 {
    if ppm / 100 <= 1 {
        return 300;
    }
    (f64::from(ppm / 100) * 2.54).round() as u32
}

// PCX v5 24-bit RGB. Decode one planar scanline at a time.
fn pcx(b: &[u8]) -> Result<RgbaImage> {
    ensure!(b.len() > 128 && b[65] == 3, "Expected RGB PCX");
    let word = |n: usize| u32::from(u16::from_le_bytes([b[n], b[n + 1]]));
    let (w, h) = (
        (word(8) + 1).saturating_sub(word(4)),
        (word(10) + 1).saturating_sub(word(6)),
    );
    dimensions(w, h)?;
    let stride = word(66) as usize;
    ensure!(
        (w as usize..=MAX_EDGE as usize).contains(&stride),
        "Invalid PCX stride"
    );
    let mut src = b[128..].iter().copied();
    let mut pic = RgbaImage::new(w, h);
    let mut row = vec![0; 3 * stride];
    for line in pic.rows_mut() {
        let mut dst = &mut row[..];
        while !dst.is_empty() {
            let v = src.next().context("Short PCX")?;
            let (n, x) = if v >= 192 {
                ((v & 63) as usize, src.next().context("Short PCX run")?)
            } else {
                (1, v)
            };
            ensure!(n != 0 && n <= dst.len(), "Invalid PCX run");
            dst[..n].fill(x);
            dst = &mut dst[n..];
        }
        for (x, p) in line.enumerate() {
            *p = image::Rgba([row[x], row[x + stride], row[x + 2 * stride], 255]);
        }
    }
    Ok(pic)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut data = Cursor::new(vec![]);
        image::RgbImage::new(w, h)
            .write_to(&mut data, Format::Png)
            .unwrap();
        data.into_inner()
    }
    #[test]
    fn reject_corrupt_large_and_animated_content() {
        let mut bytes = png(3, 4);
        assert!(SheetImage::read("ok.png".into(), &bytes).is_ok());
        assert!(SheetImage::read("short.png".into(), &bytes[..bytes.len() - 1]).is_err());
        bytes[23] ^= 1;
        assert!(SheetImage::read("crc.png".into(), &bytes).is_err());
        assert!(SheetImage::read("wide.png".into(), &png(MAX_EDGE + 1, 1)).is_err());
        let mut gif = vec![];
        {
            let mut output = image::codecs::gif::GifEncoder::new(&mut gif);
            for _ in 0..2 {
                output
                    .encode_frame(image::Frame::new(RgbaImage::new(2, 2)))
                    .unwrap();
            }
        }
        assert!(SheetImage::read("animation.gif".into(), &gif).is_err());
    }
    #[test]
    fn multi_resolution_icon_with_rgb_png() {
        let mut bytes = vec![0, 0, 1, 0, 2, 0];
        let images = [png(16, 8), png(48, 24)];
        let mut offset = 38u32;
        for (w, data) in [16u8, 48].into_iter().zip(&images) {
            bytes.extend([w, w / 2, 0, 0, 0, 0, 32, 0]);
            bytes.extend((data.len() as u32).to_le_bytes());
            bytes.extend(offset.to_le_bytes());
            offset += data.len() as u32;
        }
        bytes.extend(images.concat());
        let (pic, density) = SheetImage::read("big.ico".into(), &bytes).unwrap();
        assert_eq!(density, 300);
        assert_eq!(pic.pixels, [48, 24]);
        assert!(SheetImage::read("bad.ico".into(), &bytes[..bytes.len() - 1]).is_err());
    }
}

#[test]
fn tiff_density_uses_truncated_horizontal_resolution() -> Result<()> {
    use tiff::{
        encoder::{Rational, TiffEncoder, colortype::Gray8},
        tags::ResolutionUnit::*,
    };
    for (unit, x, expected) in [
        (Inch, 1449, 144),
        (Inch, 6000, 600),
        (None, 1440, 144),
        (Centimeter, 1440, 366),
        (Centimeter, 1209, 305),
        (Centimeter, 10, 300),
    ] {
        let mut data = Cursor::new(Vec::new());
        let mut writer = TiffEncoder::new(&mut data)?;
        let mut image = writer.new_image::<Gray8>(2, 1)?;
        image.resolution_unit(unit);
        image.x_resolution(Rational { n: x, d: 10 });
        image.y_resolution(Rational { n: 72, d: 1 });
        image.write_data(&[10, 20])?;
        assert_eq!(decode(data.get_ref())?.1, expected);
    }
    Ok(())
}
