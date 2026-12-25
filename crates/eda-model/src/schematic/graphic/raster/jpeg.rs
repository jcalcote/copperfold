//! wx reads JFIF X density, including after a comment. Walk length-delimited
//! header segments only, never search inside thumbnails or entropy data.
use anyhow::{Context, Result, ensure};
use zune_jpeg::{
    JpegDecoder,
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
};

pub(super) fn read(bytes: &[u8]) -> Result<(image::RgbaImage, u32)> {
    let density = inspect(bytes)?;
    // image's generic JPEG path disables strict mode.
    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_max_width(super::MAX_EDGE as usize)
        .set_max_height(super::MAX_EDGE as usize);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers()?;
    let (w, h) = decoder.dimensions().context("Missing JPEG dimensions")?;
    let (w, h) = (w as u32, h as u32);
    super::dimensions(w, h)?;
    let pic = if decoder.input_colorspace() == Some(ColorSpace::Luma) {
        decoder.set_options(options.jpeg_set_out_colorspace(ColorSpace::Luma));
        image::DynamicImage::ImageLuma8(
            image::GrayImage::from_raw(w, h, decoder.decode()?)
                .context("Invalid grayscale JPEG")?,
        )
    } else {
        decoder.set_options(options.jpeg_set_out_colorspace(ColorSpace::RGB));
        image::DynamicImage::ImageRgb8(
            image::RgbImage::from_raw(w, h, decoder.decode()?).context("Invalid JPEG")?,
        )
    };
    Ok((pic.into_rgba8(), density))
}

fn inspect(bytes: &[u8]) -> Result<u32> {
    ensure!(bytes.ends_with(&[255, 217]), "Truncated JPEG");
    let mut rest = &bytes[2..];
    let mut density = 300;
    loop {
        ensure!(rest.first() == Some(&255), "Invalid JPEG marker");
        while rest.first() == Some(&255) {
            rest = &rest[1..];
        }
        ensure!(rest.len() >= 3, "Truncated JPEG segment");
        let tag = rest[0];
        let len = usize::from(u16::from_be_bytes([rest[1], rest[2]]));
        ensure!(len >= 2 && len < rest.len(), "Invalid JPEG segment");
        let body = &rest[3..=len];
        rest = &rest[len + 1..];
        match tag {
            0xe0 if body.starts_with(b"JFIF\0") => {
                ensure!(body.len() >= 14, "Truncated JFIF");
                let x = u16::from_be_bytes([body[8], body[9]]);
                if x > 1 {
                    density = if body[7] == 2 {
                        (f64::from(x) * 2.54).round() as u32
                    } else {
                        u32::from(x)
                    };
                }
            }
            0xda => return Ok(density),
            _ => {}
        }
    }
}

#[test]
fn comment_before_density_and_premature_end() -> Result<()> {
    let mut stream = std::io::Cursor::new(vec![]);
    let img = image::RgbImage::from_fn(120, 60, |x, y| image::Rgb([x as u8, y as u8, 230]));
    img.write_to(&mut stream, image::ImageFormat::Jpeg)?;
    let mut data = stream.into_inner();
    data[13] = 1;
    data[14..16].copy_from_slice(&144u16.to_be_bytes());
    data.splice(2..2, [255, 254, 0, 5, 97, 98, 99]);
    assert_eq!(read(&data)?.1, 144);
    let end = data.len();
    data.truncate(end - 55);
    assert!(read(&data).is_err());
    Ok(())
}
