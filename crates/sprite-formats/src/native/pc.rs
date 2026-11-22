//! PC moderne : données brutes documentées.
//!
//! | Mode | Fichier pixels | Disposition |
//! |---|---|---|
//! | `rgba32` | `.rgba` | 4 octets/pixel, ordre R, G, B, A |
//! | `rgb24` | `.rgb` | 3 octets/pixel, ordre R, G, B |
//! | `rgb565` | `.rgb565` | 2 octets/pixel petit-boutiste, `RRRRRGGG GGGBBBBB` (bit 15 = R4) |
//! | `indexed8` | `.idx` | 1 octet/pixel = index de palette |
//!
//! Lignes de haut en bas, pixels de gauche à droite, frames concaténées.
//! Masque éventuel (`.mask`) : 1 octet/pixel, `0x00` transparent, `0xFF`
//! opaque. Palette des modes indexés : fichier texte **JASC-PAL**
//! (`JASC-PAL`, `0100`, nombre d'entrées, puis `R G B` décimaux par ligne).

use sprite_core::{Frame, HwColor, Point, Rgba8, Transparency};

/// Encodage des pixels d'un mode PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcLayout {
    /// RGBA 8888.
    Rgba32,
    /// RGB 888.
    Rgb24,
    /// RGB 565 petit-boutiste.
    Rgb565,
    /// Index 8 bits.
    Indexed8,
}

impl PcLayout {
    /// Encodage d'un identifiant de mode.
    pub fn from_profile(id: &str) -> Option<Self> {
        match id {
            "rgba32" => Some(PcLayout::Rgba32),
            "rgb24" => Some(PcLayout::Rgb24),
            "rgb565" => Some(PcLayout::Rgb565),
            "indexed8" => Some(PcLayout::Indexed8),
            _ => None,
        }
    }

    /// Extension du fichier de pixels.
    pub fn extension(self) -> &'static str {
        match self {
            PcLayout::Rgba32 => "rgba",
            PcLayout::Rgb24 => "rgb",
            PcLayout::Rgb565 => "rgb565",
            PcLayout::Indexed8 => "idx",
        }
    }
}

/// Encode un pixel RGB en 565.
pub fn rgb565(c: Rgba8) -> u16 {
    ((c.r as u16 >> 3) << 11) | ((c.g as u16 >> 2) << 5) | (c.b as u16 >> 3)
}

/// Encode les pixels d'une frame.
pub fn encode_pixels(layout: PcLayout, frame: &Frame) -> Vec<u8> {
    let mut out = Vec::new();
    for &v in frame.pixels.data() {
        let c = Rgba8::from_u32(v);
        match layout {
            PcLayout::Rgba32 => out.extend([c.r, c.g, c.b, c.a]),
            PcLayout::Rgb24 => out.extend([c.r, c.g, c.b]),
            PcLayout::Rgb565 => out.extend(rgb565(c).to_le_bytes()),
            PcLayout::Indexed8 => out.push(v.min(255) as u8),
        }
    }
    out
}

/// Encode le masque d'une frame (1 octet/pixel).
pub fn encode_mask(frame: &Frame, t: Transparency) -> Vec<u8> {
    frame
        .size()
        .rect()
        .points()
        .map(|p: Point| if frame.is_opaque(p, t) { 0xFF } else { 0x00 })
        .collect()
}

/// Palette JASC-PAL.
pub fn jasc_pal(colors: &[HwColor]) -> String {
    let mut s = format!("JASC-PAL\r\n0100\r\n{}\r\n", colors.len());
    for c in colors {
        let rgb = Rgba8::from_rgb24(c.0);
        s.push_str(&format!("{} {} {}\r\n", rgb.r, rgb.g, rgb.b));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::Size;

    #[test]
    fn reference_vectors() {
        assert_eq!(rgb565(Rgba8::rgb(255, 0, 0)), 0xF800);
        assert_eq!(rgb565(Rgba8::rgb(0, 255, 0)), 0x07E0);
        assert_eq!(rgb565(Rgba8::rgb(0, 0, 255)), 0x001F);
        let f = Frame::new(Size::new(1, 1), Rgba8::rgb(255, 0, 0).to_u32()).unwrap();
        assert_eq!(encode_pixels(PcLayout::Rgb565, &f), vec![0x00, 0xF8]);
        assert_eq!(encode_pixels(PcLayout::Rgba32, &f), vec![255, 0, 0, 255]);
        assert_eq!(
            jasc_pal(&[HwColor(0x102030)]),
            "JASC-PAL\r\n0100\r\n1\r\n16 32 48\r\n"
        );
    }
}
