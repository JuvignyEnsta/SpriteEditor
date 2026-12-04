//! ZX Spectrum : sprite linéaire (masque/graphique entrelacés) + attributs,
//! et écran `.SCR`.
//!
//! Référence : `[zx-ula]` dans `docs/hardware/verification.md`.
//!
//! ## Format « sprite linéaire » (`.zxs`)
//!
//! Pour chaque frame, dans l'ordre d'export :
//!
//! 1. **lignes de pixels** de haut en bas ; pour chaque ligne, les
//!    `largeur/8` colonnes d'octets de gauche à droite ; pour chaque colonne :
//!    - si le sprite est masqué : **octet de masque** puis **octet graphique** ;
//!    - sinon : octet graphique seul ;
//! 2. **attributs** : un octet par bloc 8×8, ligne de blocs par ligne de
//!    blocs (`⌈hauteur/8⌉ × largeur/8` octets).
//!
//! Bits : bit 7 = pixel de gauche. Octet graphique : 1 = encre, 0 = papier.
//! Octet de masque (convention AND/OR) : **1 = pixel transparent** (l'écran
//! est conservé), 0 = pixel du sprite. Affichage typique :
//! `écran = (écran AND masque) OR graphique`.
//!
//! Attribut `F B P2 P1 P0 I2 I1 I0` (FLASH toujours 0). Règle déterministe de
//! choix encre/papier parmi les couleurs **opaques** du bloc :
//! - 2 couleurs : papier = la plus fréquente (égalité : plus petit numéro),
//!   encre = l'autre ;
//! - 1 couleur : encre = cette couleur, papier = noir ;
//! - bloc entièrement transparent : `0x07` (non significatif : une routine
//!   ne devrait pas réécrire cet attribut) ;
//! - BRIGHT = luminosité des couleurs non noires (0 si noir seul).
//!
//! ## Format `.SCR`
//!
//! Image mémoire de l'écran : 6144 octets de bitmap (adresse d'un octet :
//! `y7 y6 y2 y1 y0 y5 y4 y3 x7 x6 x5 x4 x3` relative à 16384) puis 768 octets
//! d'attributs. La frame est placée en (0, 0) ; les blocs non couverts ont
//! l'attribut `0x38` (papier blanc, encre noire, valeur après `CLS`).

use crate::error::FormatError;
use sprite_core::{Frame, Point, Rect, Size, Transparency};
use sprite_hardware::ColorContext;
use sprite_i18n::tr;

/// Taille d'un fichier `.SCR`.
pub const SCR_SIZE: usize = 6912;

/// Attribut d'un bloc 8×8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attr {
    /// Encre 0–7.
    pub ink: u8,
    /// Papier 0–7.
    pub paper: u8,
    /// BRIGHT.
    pub bright: bool,
}

impl Attr {
    /// Octet d'attribut (FLASH = 0).
    pub fn byte(self) -> u8 {
        (self.bright as u8) << 6 | (self.paper & 7) << 3 | (self.ink & 7)
    }

    /// Décode un octet d'attribut (FLASH ignoré).
    pub fn from_byte(b: u8) -> Self {
        Self {
            ink: b & 7,
            paper: (b >> 3) & 7,
            bright: b & 0x40 != 0,
        }
    }
}

/// Couleur Spectrum `(couleur 0–7, bright)` d'un pixel opaque.
fn spectrum_color(ctx: &ColorContext, frame: &Frame, p: Point) -> Option<(u8, bool)> {
    let v = frame.pixels.get(p)?;
    let code = ctx.codes.get(v as usize)?.0;
    Some(((code & 7) as u8, code & 8 != 0))
}

/// Calcule l'attribut d'un bloc.
///
/// # Erreurs
/// [`FormatError::NotCompliant`] si le bloc a plus de 2 couleurs ou mélange
/// les luminosités.
pub fn derive_attr(
    ctx: &ColorContext,
    frame: &Frame,
    block: Rect,
    t: Transparency,
) -> Result<Attr, FormatError> {
    let mut counts = [0usize; 8];
    let mut bright: Option<bool> = None;
    for p in block.points() {
        if !frame.is_opaque(p, t) {
            continue;
        }
        let Some((c, b)) = spectrum_color(ctx, frame, p) else {
            continue;
        };
        counts[c as usize] += 1;
        if c != 0 {
            match bright {
                Some(prev) if prev != b => {
                    return Err(not_compliant(
                        block,
                        sprite_i18n::t("luminosités mélangées"),
                    ));
                }
                _ => bright = Some(b),
            }
        }
    }
    let present: Vec<u8> = (0..8u8).filter(|&c| counts[c as usize] > 0).collect();
    let bright = bright.unwrap_or(false);
    Ok(match present.as_slice() {
        [] => Attr {
            ink: 7,
            paper: 0,
            bright: false,
        },
        [c] => Attr {
            ink: *c,
            paper: 0,
            bright,
        },
        [a, b] => {
            let (paper, ink) = if counts[*b as usize] > counts[*a as usize] {
                (*b, *a)
            } else {
                (*a, *b)
            };
            Attr { ink, paper, bright }
        }
        _ => return Err(not_compliant(block, sprite_i18n::t("plus de 2 couleurs"))),
    })
}

fn not_compliant(block: Rect, why: &str) -> FormatError {
    FormatError::NotCompliant {
        count: 1,
        first: format!("bloc ({}, {}) : {why}", block.x, block.y),
    }
}

fn check_width(size: Size) -> Result<(), FormatError> {
    if !size.width.is_multiple_of(8) {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} non multiple de 8",
            size.width
        )));
    }
    Ok(())
}

/// Encode une frame au format sprite linéaire.
///
/// # Erreurs
/// Largeur non multiple de 8, bloc non conforme.
pub fn encode_frame(
    ctx: &ColorContext,
    frame: &Frame,
    masked: bool,
) -> Result<Vec<u8>, FormatError> {
    let t = ctx.mode.transparency;
    let size = frame.size();
    check_width(size)?;
    let cols = size.width / 8;
    let rows_attr = size.height.div_ceil(8);
    let mut attrs = Vec::with_capacity((cols * rows_attr) as usize);
    for by in 0..rows_attr {
        for bx in 0..cols {
            let block = Rect::new(bx as i32 * 8, by as i32 * 8, 8, 8)
                .intersect(size.rect())
                .unwrap_or_default();
            attrs.push(derive_attr(ctx, frame, block, t)?);
        }
    }
    let mut out = Vec::new();
    for y in 0..size.height {
        for col in 0..cols {
            let attr = attrs[((y / 8) * cols + col) as usize];
            let (mut gfx, mut mask) = (0u8, 0u8);
            for bit in 0..8 {
                let p = Point::new((col * 8 + bit) as i32, y as i32);
                if frame.is_opaque(p, t) {
                    if spectrum_color(ctx, frame, p).is_some_and(|(c, _)| c == attr.ink) {
                        gfx |= 0x80 >> bit;
                    }
                } else {
                    mask |= 0x80 >> bit;
                }
            }
            if masked {
                out.push(mask);
            }
            out.push(gfx);
        }
    }
    out.extend(attrs.iter().map(|a| a.byte()));
    Ok(out)
}

/// Taille en octets d'une frame encodée.
pub fn encoded_len(size: Size, masked: bool) -> usize {
    let cols = (size.width / 8) as usize;
    cols * size.height as usize * if masked { 2 } else { 1 }
        + cols * size.height.div_ceil(8) as usize
}

/// Pixel décodé : `None` = transparent, sinon code Spectrum
/// `BRIGHT × 8 + couleur`.
pub type DecodedPixel = Option<u8>;

/// Décode une frame au format sprite linéaire.
///
/// # Erreurs
/// Longueur incohérente.
pub fn decode_frame(
    bytes: &[u8],
    size: Size,
    masked: bool,
) -> Result<Vec<DecodedPixel>, FormatError> {
    check_width(size)?;
    if bytes.len() != encoded_len(size, masked) {
        return Err(FormatError::Corrupt(tr!(
            "{} octets au lieu de {}",
            bytes.len(),
            encoded_len(size, masked)
        )));
    }
    let cols = (size.width / 8) as usize;
    let step = if masked { 2 } else { 1 };
    let attr_base = cols * size.height as usize * step;
    let mut out = Vec::with_capacity(size.area());
    for y in 0..size.height as usize {
        for x in 0..size.width as usize {
            let col = x / 8;
            let idx = (y * cols + col) * step;
            let (mask, gfx) = if masked {
                (bytes[idx], bytes[idx + 1])
            } else {
                (0, bytes[idx])
            };
            let bit = 0x80 >> (x % 8);
            let attr = Attr::from_byte(bytes[attr_base + (y / 8) * cols + col]);
            out.push(if mask & bit != 0 {
                None
            } else {
                let c = if gfx & bit != 0 { attr.ink } else { attr.paper };
                Some(c + if attr.bright { 8 } else { 0 })
            });
        }
    }
    Ok(out)
}

/// Décalage d'un octet de bitmap dans l'écran (`x_byte` 0–31, `y` 0–191).
pub fn scr_offset(x_byte: usize, y: usize) -> usize {
    ((y & 0xC0) << 5) | ((y & 0x07) << 8) | ((y & 0x38) << 2) | x_byte
}

/// Encode une frame en écran `.SCR` (frame en haut à gauche).
///
/// # Erreurs
/// Frame plus grande que 256×192, largeur non multiple de 8, bloc non
/// conforme.
pub fn encode_scr(ctx: &ColorContext, frame: &Frame) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if size.width > 256 || size.height > 192 {
        return Err(FormatError::Unsupported(tr!(
            "la frame dépasse l'écran 256×192"
        )));
    }
    let linear = encode_frame(ctx, frame, false)?;
    let cols = (size.width / 8) as usize;
    let mut scr = vec![0u8; SCR_SIZE];
    scr[6144..].fill(0x38);
    for y in 0..size.height as usize {
        for c in 0..cols {
            scr[scr_offset(c, y)] = linear[y * cols + c];
        }
    }
    let attr_base = cols * size.height as usize;
    let t = ctx.mode.transparency;
    for by in 0..size.height.div_ceil(8) as usize {
        for c in 0..cols {
            let block = Rect::new(c as i32 * 8, by as i32 * 8, 8, 8);
            let any_opaque = block.points().any(|p| frame.is_opaque(p, t));
            if any_opaque {
                scr[6144 + by * 32 + c] = linear[attr_base + by * cols + c];
            }
        }
    }
    Ok(scr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use sprite_core::{Ink, Palette};
    use sprite_hardware::find_mode;
    use sprite_hardware::model::{ModeProfile, default_palette};

    fn ctx() -> (ColorContext, &'static ModeProfile) {
        let (_, mode) = find_mode("zx-spectrum", "sw-attr8x8").unwrap();
        let pal: Palette = default_palette(mode);
        (ColorContext::new(mode, &pal, None), mode)
    }

    #[test]
    fn reference_vector_unmasked() {
        // 8×8 : 4 pixels rouge brillant en haut à gauche, reste noir.
        let (ctx, _) = ctx();
        let mut f = Frame::new(Size::new(8, 8), 0).unwrap();
        for x in 0..4 {
            f.paint(Point::new(x, 0), Ink::Color(10), Transparency::Mask);
        }
        let bytes = encode_frame(&ctx, &f, false).unwrap();
        // Papier = noir (60 px), encre = rouge (4 px), BRIGHT=1 → 0x42.
        assert_eq!(bytes, vec![0xF0, 0, 0, 0, 0, 0, 0, 0, 0x42]);
    }

    #[test]
    fn reference_vector_masked() {
        let (ctx, _) = ctx();
        let mut f = Frame::new(Size::new(8, 1), 1).unwrap(); // bleu
        f.paint(Point::new(0, 0), Ink::Erase, Transparency::Mask);
        f.paint(Point::new(7, 0), Ink::Erase, Transparency::Mask);
        let bytes = encode_frame(&ctx, &f, true).unwrap();
        // 1 seule couleur → encre bleue, papier noir ; masque 1 = transparent.
        assert_eq!(bytes, vec![0x81, 0x7E, 0x01]);
        let dec = decode_frame(&bytes, Size::new(8, 1), true).unwrap();
        assert_eq!(dec[0], None);
        assert_eq!(dec[1], Some(1));
    }

    #[test]
    fn non_compliant_block_is_refused() {
        let (ctx, _) = ctx();
        let mut f = Frame::new(Size::new(8, 8), 0).unwrap();
        f.paint(Point::new(0, 0), Ink::Color(2), Transparency::Mask);
        f.paint(Point::new(1, 0), Ink::Color(4), Transparency::Mask);
        assert!(matches!(
            encode_frame(&ctx, &f, false),
            Err(FormatError::NotCompliant { .. })
        ));
    }

    #[test]
    fn scr_addresses() {
        assert_eq!(scr_offset(0, 0), 0);
        assert_eq!(scr_offset(0, 1), 256);
        assert_eq!(scr_offset(0, 8), 32);
        assert_eq!(scr_offset(31, 63), 2047);
        assert_eq!(scr_offset(0, 64), 2048);
        assert_eq!(scr_offset(0, 191), 6112); // dernière ligne, colonne 0
    }

    #[test]
    fn scr_layout() {
        let (ctx, _) = ctx();
        let mut f = Frame::new(Size::new(8, 16), 0).unwrap();
        f.paint(Point::new(0, 1), Ink::Color(5), Transparency::Mask);
        f.paint(Point::new(0, 9), Ink::Color(5), Transparency::Mask);
        let scr = encode_scr(&ctx, &f).unwrap();
        assert_eq!(scr.len(), SCR_SIZE);
        assert_eq!(scr[256], 0x80);
        assert_eq!(scr[32 + 256], 0x80);
        assert_eq!(scr[6144], 0x05); // encre cyan, papier noir
        assert_eq!(scr[6145], 0x38); // bloc non couvert
    }

    fn valid_frame(seed: u64, w: u32, h: u32) -> Frame {
        // Chaque bloc : deux couleurs de même luminosité, masque aléatoire.
        let mut s = seed;
        let mut next = || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (s >> 33) as u32
        };
        let mut f = Frame::new(Size::new(w, h), 0).unwrap();
        f.ensure_mask();
        let blocks: Vec<(u32, u32)> = (0..(w / 8) * h.div_ceil(8))
            .map(|_| {
                let bright = if next() % 2 == 0 { 8 } else { 0 };
                (next() % 8 + bright, next() % 8 + bright)
            })
            .collect();
        for p in Size::new(w, h).rect().points() {
            let (a, b) = blocks[((p.y as u32 / 8) * (w / 8) + p.x as u32 / 8) as usize];
            let r = next();
            f.paint(
                p,
                Ink::Color(if r % 2 == 0 { a } else { b }),
                Transparency::Mask,
            );
            if r % 5 == 0 {
                f.paint(p, Ink::Erase, Transparency::Mask);
            }
        }
        f
    }

    proptest! {
        #[test]
        fn encode_decode_roundtrip(seed in any::<u64>(), wc in 1u32..4, h in 1u32..20, masked in any::<bool>()) {
            let (ctx, mode) = ctx();
            let w = wc * 8;
            let f = valid_frame(seed, w, h);
            let bytes = encode_frame(&ctx, &f, masked).unwrap();
            prop_assert_eq!(bytes.len(), encoded_len(f.size(), masked));
            let dec = decode_frame(&bytes, f.size(), masked).unwrap();
            for p in f.size().rect().points() {
                let i = (p.y as u32 * w + p.x as u32) as usize;
                let opaque = f.is_opaque(p, mode.transparency);
                if masked {
                    prop_assert_eq!(dec[i].is_some(), opaque);
                }
                if opaque {
                    let want = ctx.rgba(f.pixels.get(p).unwrap());
                    let got = ctx.rgba(dec[i].unwrap() as u32);
                    prop_assert_eq!(want, got, "pixel {:?}", p);
                }
            }
        }
    }
}
