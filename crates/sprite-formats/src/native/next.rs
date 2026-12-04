//! ZX Spectrum Next : motifs de sprites 8 et 4 bits, palette 9 bits.
//!
//! Référence : `[next-sprites]` dans `docs/hardware/verification.md`.
//!
//! - Motif 8 bits : 256 octets, un octet par pixel (index de palette),
//!   lignes de haut en bas, pixels de gauche à droite ; la valeur `$E3`
//!   (registre `$4B` par défaut) est transparente.
//! - Motif 4 bits : 128 octets, deux pixels par octet, **quartet fort =
//!   pixel de gauche** ; la valeur 3 (quartet bas de `$4B`) est
//!   transparente ; à l'affichage, index = `offset × 16 + quartet`.
//! - Palette : deux octets par entrée, tels qu'écrits dans NextReg `$44` :
//!   `RRRGGGBB`, puis `0000000B` (bit bleu de poids faible). C'est aussi la
//!   disposition des fichiers `.nxp` de 512 octets.
//! - Envoi au matériel : motifs sur le port `$5B` après sélection du motif
//!   par le port `$303B` ; attributs sur le port `$57` (ou NextReg `$35`–`$39`
//!   pour le sprite choisi par `$34`, `$75`–`$79` avec incrément).
//! - Attributs à 5 octets ([`anchor_attributes`], [`relative_attributes`]),
//!   d'après wiki.specnext.dev/Sprites et le VHDL `sprites.vhd` (l. 756–804) :
//!   - ancre : `X[7:0]` ; `Y[7:0]` ; `PPPP XM YM R X8` ; `V E N5..N0` ;
//!     `H N6 T XX YY Y8` (H = 1 : motif 4 bits, N6 = demi-motif ; T = 1 :
//!     groupe unifié ; `{H, N6}` ne vaut jamais `01`) ;
//!   - relatif : `ΔX` ; `ΔY` (signés, −128 à 127) ; `PPPP XM YM R PR` ;
//!     `V E N5..N0` ; `0 1 N6 XX YY PO`. PR = 0 (offset de palette absolu) et
//!     PO = 0 (numéro de motif absolu) ici ; le format 4 ou 8 bits est celui
//!     de l'ancre (bit H recopié par le circuit).

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point};
use sprite_hardware::profiles::next::palette_bytes;
use sprite_i18n::tr;

/// Encode une frame 16×16 en motif 8 bits (`four_bit = false`) ou 4 bits.
///
/// # Erreurs
/// Taille différente de 16×16 ou index hors limites (> 255, > 15).
pub fn encode_pattern(frame: &Frame, four_bit: bool) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if (size.width, size.height) != (16, 16) {
        return Err(FormatError::Unsupported(tr!(
            "un motif de sprite Next mesure 16×16 (et non {}×{})",
            size.width,
            size.height
        )));
    }
    let max = if four_bit { 15 } else { 255 };
    let mut out = Vec::with_capacity(if four_bit { 128 } else { 256 });
    for y in 0..16 {
        for x in (0..16).step_by(if four_bit { 2 } else { 1 }) {
            let get = |x: i32| -> Result<u8, FormatError> {
                let v = frame.pixels.get(Point::new(x, y)).unwrap_or(0);
                if v > max {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: format!("pixel ({x}, {y}) : index {v} > {max}"),
                    });
                }
                Ok(v as u8)
            };
            out.push(if four_bit {
                get(x)? << 4 | get(x + 1)?
            } else {
                get(x)?
            });
        }
    }
    Ok(out)
}

/// Décode un motif en index (256 valeurs).
///
/// # Erreurs
/// Longueur différente de 128 (4 bits) ou 256 (8 bits).
pub fn decode_pattern(bytes: &[u8], four_bit: bool) -> Result<Vec<u32>, FormatError> {
    match (four_bit, bytes.len()) {
        (false, 256) => Ok(bytes.iter().map(|&b| u32::from(b)).collect()),
        (true, 128) => Ok(bytes
            .iter()
            .flat_map(|&b| [u32::from(b >> 4), u32::from(b & 15)])
            .collect()),
        (_, n) => Err(FormatError::Corrupt(tr!("motif de {n} octets"))),
    }
}

/// Champs « motif » des attributs : `(N5..N0, N6)` ; en 4 bits, le numéro
/// de motif de 128 octets `p` donne `N = p / 2` et `N6 = p mod 2`.
fn pattern_fields(pattern: u8, four_bit: bool) -> (u8, u8) {
    if four_bit {
        (pattern >> 1 & 0x3F, pattern & 1)
    } else {
        (pattern & 0x3F, 0)
    }
}

/// Attributs (5 octets) d'une **ancre** visible, non agrandie, sans miroir
/// ni rotation : position `(x, y)` dans la surface 320×256 (9 bits chacun),
/// motif `pattern` (0–63 en 8 bits, 0–127 en 4 bits), offset de palette
/// `palette_offset` (0–15) et type de groupe `unified` (bit T).
///
/// ```
/// use sprite_formats::native::next::anchor_attributes;
/// // 4 bits, motif 5 (N = 2, N6 = 1), offset 3, groupe unifié, x = 272.
/// assert_eq!(anchor_attributes(272, 40, 5, true, 3, true), [0x10, 40, 0x31, 0xC2, 0xE0]);
/// ```
pub fn anchor_attributes(
    x: u16,
    y: u16,
    pattern: u8,
    four_bit: bool,
    palette_offset: u8,
    unified: bool,
) -> [u8; 5] {
    let (n, n6) = pattern_fields(pattern, four_bit);
    [
        x as u8,
        y as u8,
        (palette_offset & 15) << 4 | (x >> 8) as u8 & 1,
        0x80 | 0x40 | n,
        u8::from(four_bit) << 7 | n6 << 6 | u8::from(unified) << 5 | (y >> 8) as u8 & 1,
    ]
}

/// Attributs (5 octets) d'un sprite **relatif** visible, sans miroir,
/// rotation ni agrandissement propres : décalage signé `(dx, dy)` par
/// rapport à l'ancre, motif `pattern` (numéro absolu, PO = 0), offset de
/// palette absolu `palette_offset` (PR = 0). `four_bit` doit être celui de
/// l'ancre (il ne fixe ici que le découpage du numéro de motif).
///
/// ```
/// use sprite_formats::native::next::relative_attributes;
/// assert_eq!(relative_attributes(-16, 16, 5, true, 2), [0xF0, 0x10, 0x20, 0xC2, 0x60]);
/// assert_eq!(relative_attributes(16, 0, 9, false, 0), [0x10, 0x00, 0x00, 0xC9, 0x40]);
/// ```
pub fn relative_attributes(
    dx: i8,
    dy: i8,
    pattern: u8,
    four_bit: bool,
    palette_offset: u8,
) -> [u8; 5] {
    let (n, n6) = pattern_fields(pattern, four_bit);
    [
        dx as u8,
        dy as u8,
        (palette_offset & 15) << 4,
        0x80 | 0x40 | n,
        0x40 | n6 << 5,
    ]
}

/// Palette : deux octets par entrée (format NextReg `$44` / `.nxp`).
pub fn encode_palette(codes: &[HwColor]) -> Vec<u8> {
    codes.iter().flat_map(|c| palette_bytes(c.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::Size;

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(16, 16), 0xE3).unwrap();
        f.pixels.set(Point::new(0, 0), 0x1C);
        f.pixels.set(Point::new(1, 0), 0x0F);
        let b = encode_pattern(&f, false).unwrap();
        assert_eq!(b.len(), 256);
        assert_eq!(&b[..3], &[0x1C, 0x0F, 0xE3]);
        assert_eq!(decode_pattern(&b, false).unwrap()[1], 0x0F);
        // 4 bits : rejet de 0x1C, puis motif valide.
        assert!(encode_pattern(&f, true).is_err());
        let mut g = Frame::new(Size::new(16, 16), 3).unwrap();
        g.pixels.set(Point::new(0, 0), 0xA);
        g.pixels.set(Point::new(15, 15), 0x1);
        let b = encode_pattern(&g, true).unwrap();
        assert_eq!(b.len(), 128);
        assert_eq!(b[0], 0xA3);
        assert_eq!(b[127], 0x31);
        assert_eq!(decode_pattern(&b, true).unwrap()[0], 0xA);
        assert!(encode_pattern(&Frame::new(Size::new(8, 8), 0).unwrap(), false).is_err());
        // Palette : magenta 9 bits 111 000 111 → E3 01.
        assert_eq!(
            encode_palette(&[HwColor(0b111_000_111), HwColor(0b000_111_010)]),
            vec![0xE3, 0x01, 0x1D, 0x00]
        );
    }

    #[test]
    fn attribute_vectors() {
        // Ancre 8 bits composite en (32, 32), motif 3 : {H, N6} = 00, T = 0.
        assert_eq!(
            anchor_attributes(32, 32, 3, false, 0, false),
            [0x20, 0x20, 0x00, 0xC3, 0x00]
        );
        // Bits X8 et Y8.
        assert_eq!(
            anchor_attributes(300, 260, 0, false, 0, false),
            [44, 4, 0x01, 0xC0, 0x01]
        );
        // Ancre 8 bits unifiée : T = 1 (bit 5), jamais confondue avec un
        // relatif (bits 7–6 = 00).
        assert_eq!(anchor_attributes(0, 0, 0, false, 0, true)[4], 0x20);
        // Relatif : bits 7–6 de l'attribut 4 à 01 ; décalage −128 et 127.
        let r = relative_attributes(-128, 127, 127, true, 15);
        assert_eq!(r, [0x80, 0x7F, 0xF0, 0xFF, 0x60]);
        assert_eq!(r[4] >> 6, 0b01);
    }
}
