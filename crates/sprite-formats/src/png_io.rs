//! Lecture/écriture PNG (RGBA 8 bits).
//!
//! L'écriture produit toujours du RGBA 8 bits non entrelacé. La lecture
//! accepte tous les types PNG (indexé, gris, RGB, 16 bits) et les convertit en
//! RGBA 8 bits.

use crate::error::FormatError;
use sprite_core::{Rgba8, Size};
use sprite_i18n::tr;
use sprite_render::Image;
use std::io::Cursor;

/// Encode une image en PNG.
///
/// # Erreurs
/// Erreur de l'encodeur.
pub fn encode_png(img: &Image) -> Result<Vec<u8>, FormatError> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.size.width, img.size.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc
            .write_header()
            .map_err(|e| FormatError::Png(e.to_string()))?;
        writer
            .write_image_data(&img.to_rgba_bytes())
            .map_err(|e| FormatError::Png(e.to_string()))?;
    }
    Ok(out)
}

/// Décode un PNG en image RGBA 8 bits.
///
/// # Erreurs
/// PNG invalide ou trop grand.
pub fn decode_png(bytes: &[u8]) -> Result<Image, FormatError> {
    let mut dec = png::Decoder::new(Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec
        .read_info()
        .map_err(|e| FormatError::Png(e.to_string()))?;
    let buf_size = reader
        .output_buffer_size()
        .ok_or_else(|| FormatError::Png(tr!("image trop grande")))?;
    let mut buf = vec![0u8; buf_size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| FormatError::Png(e.to_string()))?;
    let size = Size::new(info.width, info.height);
    if !size.is_valid() {
        return Err(FormatError::Png(tr!(
            "taille {}×{} non prise en charge",
            info.width,
            info.height
        )));
    }
    let data = &buf[..info.buffer_size()];
    let pixels: Vec<Rgba8> = match info.color_type {
        png::ColorType::Rgba => data
            .chunks_exact(4)
            .map(|c| Rgba8::new(c[0], c[1], c[2], c[3]))
            .collect(),
        png::ColorType::Rgb => data
            .chunks_exact(3)
            .map(|c| Rgba8::rgb(c[0], c[1], c[2]))
            .collect(),
        png::ColorType::GrayscaleAlpha => data
            .chunks_exact(2)
            .map(|c| Rgba8::new(c[0], c[0], c[0], c[1]))
            .collect(),
        png::ColorType::Grayscale => data.iter().map(|&g| Rgba8::rgb(g, g, g)).collect(),
        png::ColorType::Indexed => {
            return Err(FormatError::Png(tr!("PNG indexé non converti")));
        }
    };
    if pixels.len() != size.area() {
        return Err(FormatError::Png(tr!("taille de tampon incohérente")));
    }
    Ok(Image { size, pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_roundtrip() {
        let mut img = Image::new(Size::new(3, 2), Rgba8::TRANSPARENT);
        img.set(0, 0, Rgba8::rgb(1, 2, 3));
        img.set(2, 1, Rgba8::new(200, 100, 50, 128));
        let bytes = encode_png(&img).unwrap();
        assert_eq!(&bytes[1..4], b"PNG");
        assert_eq!(decode_png(&bytes).unwrap(), img);
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(decode_png(b"not a png").is_err());
    }
}
