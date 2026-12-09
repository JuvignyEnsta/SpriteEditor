//! Tandy 1000 : sprites masqués des modes graphiques en 16 couleurs, quatre
//! bits par pixel : 160×200 (mode BIOS 08h) et 320×200 (mode BIOS 09h) de
//! toute la famille, Video II 640×200 des SL/TL/RL.
//!
//! Référence : `[tandy-1000]` dans `docs/hardware/verification.md`
//! (640×200 : 86Box, `src/video/vid_tandy1k.c` ; essais `oemdisplay-tandy`
//! sur 86Box avec les ROM d'un SL/2 ; mode absent du manuel technique de
//! Tandy. 08h et 09h : MAME `pc_t1t.cpp`, BIOS de DOSBox-X,
//! `int10_modes.cpp`) ; règles du profil : `sprite_hardware::profiles::tandy`.
//!
//! ## Mémoire écran ([`Layout`])
//!
//! Deux pixels par octet, pixel **pair** (gauche) dans le **quartet haut**
//! (bits 7–4), pixel impair dans le quartet bas ; la valeur d'un pixel
//! désigne le registre de palette `10h + valeur`. Les lignes ne sont
//! consécutives qu'en 640×200 :
//!
//! - **640×200** ([`LAYOUT_640`]) : fenêtre `A000:0000` (registre 5 du
//!   Video Array à 1), 320 octets par ligne, octet du pixel `(x, y)` en
//!   `320 × y + x / 2` ;
//! - **320×200** ([`LAYOUT_320`], 32 Ko) : fenêtre `B800:0000`, quatre
//!   banques de 8 Ko (`2000h`) entrelacées, 160 octets par ligne : octet en
//!   `2000h × (y mod 4) + 160 × (y div 4) + x / 2` (6845 à quatre lignes
//!   de balayage par rangée, la ligne de la rangée choisissant la banque) ;
//! - **160×200** ([`LAYOUT_160`], 16 Ko) : fenêtre `B800:0000`, **deux**
//!   banques de 8 Ko, 80 octets par ligne : octet en
//!   `2000h × (y mod 2) + 80 × (y div 2) + x / 2`.
//!
//! ## Frame (`.tdy`), identique dans les trois modes
//!
//! Lignes de haut en bas, `⌈largeur / 2⌉` octets d'écran par ligne ; pour
//! chacun **deux octets** : masque puis donnée. Quartet du masque `Fh` =
//! pixel transparent (quartet de donnée à 0), `0h` = pixel opaque. Une
//! largeur impaire est complétée à droite par un pixel transparent.
//! Affichage : `écran = (écran AND masque) OR donnée`, à l'octet près
//! (2 pixels).
//!
//! ## Palette (`.pal`)
//!
//! Seize octets : les codes RGBI `I R V B` (0 à 15) des registres de
//! palette `10h` à `1Fh` du Video Array (index en `3DAh`, valeur en
//! `3DEh`), entrées absentes à 0.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Transparency};
use sprite_i18n::tr;

/// Octets par ligne de la mémoire écran du 640×200.
pub const ROW_BYTES: usize = 320;
/// Lignes de l'écran (les trois modes).
pub const LINES: usize = 200;
/// Octets de la mémoire écran du 640×200 (640 × 200 pixels de 4 bits).
pub const SCREEN_BYTES: usize = ROW_BYTES * LINES;
/// Taille d'une banque des modes entrelacés (8 Ko).
pub const BANK_BYTES: usize = 0x2000;

/// Disposition de la mémoire écran d'un mode en 16 couleurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// Identifiant du mode dans le profil `tandy-1000`.
    pub mode: &'static str,
    /// Mode BIOS (`INT 10h`, `AH = 0`) : 08h, 09h ou 0Ah (base du 640×200).
    pub bios_mode: u8,
    /// Largeur de l'écran en pixels.
    pub width: u32,
    /// Octets par ligne.
    pub row_bytes: usize,
    /// Banques entrelacées de [`BANK_BYTES`] (1 = mémoire linéaire).
    pub banks: usize,
    /// Segment de la fenêtre processeur (`B800h` ou `A000h`).
    pub segment: u16,
}

/// 160×200 en 16 couleurs (mode BIOS 08h) : deux banques de 8 Ko.
pub const LAYOUT_160: Layout = Layout {
    mode: "sw-160x200",
    bios_mode: 0x08,
    width: 160,
    row_bytes: 80,
    banks: 2,
    segment: 0xB800,
};
/// 320×200 en 16 couleurs (mode BIOS 09h) : quatre banques de 8 Ko.
pub const LAYOUT_320: Layout = Layout {
    mode: "sw-320x200",
    bios_mode: 0x09,
    width: 320,
    row_bytes: 160,
    banks: 4,
    segment: 0xB800,
};
/// Video II 640×200 en 16 couleurs (SL/TL/RL) : mémoire linéaire.
pub const LAYOUT_640: Layout = Layout {
    mode: "sw-640x200",
    bios_mode: 0x0A,
    width: 640,
    row_bytes: ROW_BYTES,
    banks: 1,
    segment: 0xA000,
};

/// Disposition du mode `mode` du profil `tandy-1000`.
pub fn layout(mode: &str) -> Option<&'static Layout> {
    [&LAYOUT_160, &LAYOUT_320, &LAYOUT_640]
        .into_iter()
        .find(|l| l.mode == mode)
}

impl Layout {
    /// Décalage, dans la fenêtre processeur, de l'octet qui contient le
    /// pixel `x` (arrondi à l'octet) de la ligne `y`.
    ///
    /// ```
    /// use sprite_formats::native::tandy::{LAYOUT_160, LAYOUT_320};
    /// assert_eq!(LAYOUT_320.offset(0, 1), 0x2000);
    /// assert_eq!(LAYOUT_320.offset(2, 4), 161);
    /// assert_eq!(LAYOUT_160.offset(159, 199), 0x2000 + 80 * 99 + 79);
    /// ```
    pub fn offset(&self, x: u32, y: u32) -> usize {
        let (y, x) = (y as usize, x as usize);
        BANK_BYTES * (y % self.banks) + self.row_bytes * (y / self.banks) + x / 2
    }

    /// Octets de la fenêtre occupés par l'écran (banques entières pour les
    /// modes entrelacés : 16 ou 32 Ko ; 64 000 en 640×200).
    pub fn screen_bytes(&self) -> usize {
        if self.banks == 1 {
            self.row_bytes * LINES
        } else {
            BANK_BYTES * self.banks
        }
    }

    /// Modèle de la routine : applique une frame de `width_bytes` octets
    /// d'écran par ligne, coin supérieur gauche en `(x, y)`, sur une image
    /// de la fenêtre ([`Layout::screen_bytes`] octets).
    pub fn apply_masked(&self, screen: &mut [u8], data: &[u8], width_bytes: usize, x: u32, y: u32) {
        if width_bytes == 0 {
            return;
        }
        for (r, row) in data.chunks_exact(2 * width_bytes).enumerate() {
            let start = self.offset(x, y + r as u32);
            for (i, pair) in row.chunks_exact(2).enumerate() {
                if let Some(b) = screen.get_mut(start + i) {
                    *b = (*b & pair[0]) | pair[1];
                }
            }
        }
    }

    /// Valeur (0 à 15) du pixel `(x, y)` d'une image de la fenêtre.
    pub fn pixel_value(&self, screen: &[u8], x: u32, y: u32) -> u8 {
        let b = screen.get(self.offset(x, y)).copied().unwrap_or(0);
        if x.is_multiple_of(2) {
            b >> 4
        } else {
            b & 0x0F
        }
    }
}

/// Adresse (décalage dans `A000h`) de l'octet qui contient le pixel `x`
/// (arrondi à l'octet) de la ligne `y`, en 640×200
/// ([`LAYOUT_640`]`.offset`).
///
/// ```
/// use sprite_formats::native::tandy::offset;
/// assert_eq!(offset(0, 1), 320);
/// assert_eq!(offset(639, 199), 63_999);
/// ```
pub fn offset(x: u32, y: u32) -> usize {
    LAYOUT_640.offset(x, y)
}

/// Longueur d'une frame de `width` × `height` pixels.
pub fn frame_len(width: u32, height: u32) -> usize {
    width.div_ceil(2) as usize * height as usize * 2
}

/// Encode une frame (index 0 à 15).
///
/// # Erreurs
/// Index supérieur à 15 (`NotCompliant`).
pub fn encode_frame(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let bytes = size.width.div_ceil(2);
    let mut out = Vec::with_capacity(frame_len(size.width, size.height));
    for y in 0..size.height {
        for b in 0..bytes {
            let (mut mask, mut data) = (0u8, 0u8);
            for (k, shift) in [(0, 4), (1, 0)] {
                let p = Point::new((2 * b + k) as i32, y as i32);
                if p.x >= size.width as i32 || !frame.is_opaque(p, t) {
                    mask |= 0x0F << shift;
                    continue;
                }
                let v = frame.pixels.get(p).unwrap_or(0);
                if v > 15 {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: tr!("pixel ({}, {}) : index {v} > 15", p.x, p.y),
                    });
                }
                data |= (v as u8) << shift;
            }
            out.extend([mask, data]);
        }
    }
    Ok(out)
}

/// Décode une frame : `None` = transparent, sinon l'index (0 à 15) ;
/// `largeur × hauteur` valeurs.
///
/// # Erreurs
/// Longueur différente de [`frame_len`], quartet de masque autre que `0h`
/// ou `Fh`, donnée sous le masque.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    if bytes.len() != frame_len(width, height) {
        return Err(FormatError::Corrupt(tr!("{} octets", bytes.len())));
    }
    let per_row = width.div_ceil(2) as usize * 2;
    let mut out = Vec::with_capacity((width * height) as usize);
    for row in bytes.chunks_exact(per_row.max(1)).take(height as usize) {
        for x in 0..width as usize {
            let (mask, data) = (row[2 * (x / 2)], row[2 * (x / 2) + 1]);
            let shift = if x.is_multiple_of(2) { 4 } else { 0 };
            let (m, v) = (mask >> shift & 0x0F, data >> shift & 0x0F);
            out.push(match m {
                0x0F if v == 0 => None,
                0x0F => return Err(FormatError::Corrupt(tr!("donnée sous le masque"))),
                0 => Some(u32::from(v)),
                _ => return Err(FormatError::Corrupt(tr!("quartet de masque {m:X}h"))),
            });
        }
    }
    Ok(out)
}

/// Fichier `.pal` : codes RGBI des registres de palette `10h` à `1Fh`
/// (entrées absentes à 0).
///
/// # Erreurs
/// Plus de 16 entrées ou code supérieur à 15.
pub fn encode_palette(codes: &[HwColor]) -> Result<[u8; 16], FormatError> {
    let mut out = [0u8; 16];
    if codes.len() > 16 {
        return Err(FormatError::NotCompliant {
            count: codes.len() - 16,
            first: tr!("palette Tandy : {} entrées (16 registres)", codes.len()),
        });
    }
    for (i, c) in codes.iter().enumerate() {
        out[i] = u8::try_from(c.0).ok().filter(|&v| v < 16).ok_or_else(|| {
            FormatError::NotCompliant {
                count: 1,
                first: tr!("palette Tandy : entrée {i}, code {} > 15", c.0),
            }
        })?;
    }
    Ok(out)
}

/// Modèle de la routine du 640×200 sur une image de la mémoire écran :
/// applique une frame de `width_bytes` octets d'écran par ligne à partir de
/// l'octet `start` ([`offset`]). Décodeur inverse des tests et de
/// `sprite-verify` ; autres modes : [`Layout::apply_masked`].
pub fn apply_masked(screen: &mut [u8], data: &[u8], width_bytes: usize, start: usize) {
    if width_bytes == 0 {
        return;
    }
    for (r, row) in data.chunks_exact(2 * width_bytes).enumerate() {
        for (i, pair) in row.chunks_exact(2).enumerate() {
            if let Some(b) = screen.get_mut(start + r * ROW_BYTES + i) {
                *b = (*b & pair[0]) | pair[1];
            }
        }
    }
}

/// Valeur (0 à 15) du pixel `(x, y)` d'une image de la mémoire écran du
/// 640×200.
pub fn pixel_value(screen: &[u8], x: u32, y: u32) -> u8 {
    let b = screen.get(offset(x, y)).copied().unwrap_or(0);
    if x.is_multiple_of(2) {
        b >> 4
    } else {
        b & 0x0F
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    fn frame(w: u32, h: u32, px: &[Option<u32>]) -> Frame {
        let mut f = Frame::new(Size::new(w, h), 0).unwrap();
        for (i, p) in px.iter().enumerate() {
            let pt = Point::new((i as u32 % w) as i32, (i as u32 / w) as i32);
            f.paint(pt, p.map_or(Ink::Erase, Ink::Color), Transparency::Mask);
        }
        f
    }

    #[test]
    fn reference_vectors() {
        // 5 × 2 pixels : 1, transparent, 15, 0, 6 | 9, 2, transparent, 12, 5.
        let px = [
            Some(1),
            None,
            Some(15),
            Some(0),
            Some(6),
            Some(9),
            Some(2),
            None,
            Some(12),
            Some(5),
        ];
        let f = frame(5, 2, &px);
        let b = encode_frame(&f, Transparency::Mask).unwrap();
        // Ligne 0 : (1, _) → masque 0Fh, donnée 10h ; (15, 0) → 00h, F0h ;
        // (6, bourrage) → 0Fh, 60h. Ligne 1 : (9, 2) → 00h, 92h ;
        // (_, 12) → F0h, 0Ch ; (5, bourrage) → 0Fh, 50h.
        assert_eq!(
            b,
            vec![
                0x0F, 0x10, 0x00, 0xF0, 0x0F, 0x60, 0x00, 0x92, 0xF0, 0x0C, 0x0F, 0x50
            ]
        );
        assert_eq!(decode_frame(&b, 5, 2).unwrap(), px.to_vec());
        // Index hors palette, donnée sous le masque, masque partiel,
        // longueur fausse.
        let bad = frame(1, 1, &[Some(16)]);
        assert!(encode_frame(&bad, Transparency::Mask).is_err());
        assert!(decode_frame(&[0xF0, 0x10], 1, 1).is_err());
        assert!(decode_frame(&[0x70, 0x00], 1, 1).is_err());
        assert!(decode_frame(&[0x00], 1, 1).is_err());
    }

    #[test]
    fn addresses() {
        assert_eq!(offset(2, 0), 1);
        assert_eq!(offset(3, 2), 641);
        assert_eq!(SCREEN_BYTES, 64_000);
        assert_eq!(frame_len(5, 3), 3 * 3 * 2);
        assert_eq!(frame_len(640, 200), 2 * SCREEN_BYTES);
    }

    #[test]
    fn palette_file() {
        let codes: Vec<HwColor> = [0, 9, 2, 15, 6].map(HwColor).to_vec();
        assert_eq!(
            encode_palette(&codes).unwrap(),
            [0, 9, 2, 15, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert!(encode_palette(&[HwColor(16)]).is_err());
        assert!(encode_palette(&[HwColor(0); 17]).is_err());
    }

    #[test]
    fn banked_layouts() {
        assert_eq!(layout("sw-320x200"), Some(&LAYOUT_320));
        assert_eq!(layout("sw-160x200"), Some(&LAYOUT_160));
        assert_eq!(layout("sw-640x200"), Some(&LAYOUT_640));
        assert_eq!(layout("sw-mode13h"), None);
        // 09h : ligne y dans la banque y mod 4, rangée y div 4.
        assert_eq!(LAYOUT_320.offset(0, 0), 0);
        assert_eq!(LAYOUT_320.offset(0, 3), 3 * 0x2000);
        assert_eq!(LAYOUT_320.offset(319, 199), 3 * 0x2000 + 160 * 49 + 159);
        assert_eq!(LAYOUT_320.screen_bytes(), 32 * 1024);
        // 08h : deux banques seulement.
        assert_eq!(LAYOUT_160.offset(0, 2), 80);
        assert_eq!(LAYOUT_160.offset(3, 1), 0x2000 + 1);
        assert_eq!(LAYOUT_160.screen_bytes(), 16 * 1024);
        // Chaque banque tient ses 8 000 octets de lignes.
        for l in [LAYOUT_160, LAYOUT_320] {
            assert_eq!(l.row_bytes * 2, l.width as usize);
            assert!(l.row_bytes * LINES / l.banks <= BANK_BYTES);
        }
        // 640×200 : la méthode et les fonctions historiques concordent.
        assert_eq!(LAYOUT_640.offset(3, 2), offset(3, 2));
        assert_eq!(LAYOUT_640.screen_bytes(), SCREEN_BYTES);
    }

    #[test]
    fn banked_masked_application() {
        // Fond A5h ; frame de 3 × 3 en (4, 3) du 320×200 : lignes 3, 4, 5
        // dans les banques 3, 0 et 1.
        let mut screen = vec![0xA5; LAYOUT_320.screen_bytes()];
        let f = frame(
            3,
            3,
            &[
                Some(3),
                None,
                Some(0),
                None,
                Some(7),
                Some(15),
                Some(1),
                Some(2),
                None,
            ],
        );
        let data = encode_frame(&f, Transparency::Mask).unwrap();
        LAYOUT_320.apply_masked(&mut screen, &data, 2, 4, 3);
        let px = |x, y| LAYOUT_320.pixel_value(&screen, x, y);
        assert_eq!([px(4, 3), px(5, 3), px(6, 3), px(7, 3)], [3, 5, 0, 5]);
        assert_eq!([px(4, 4), px(5, 4), px(6, 4), px(7, 4)], [10, 7, 15, 5]);
        assert_eq!([px(4, 5), px(5, 5), px(6, 5), px(7, 5)], [1, 2, 10, 5]);
        assert_eq!(screen[3 * 0x2000 + 2], 0x35);
        assert_eq!(screen[160 + 2], 0xA7);
        assert_eq!(screen[0x2000 + 160 + 2], 0x12);
        assert_eq!([px(4, 2), px(4, 6)], [10, 10]);
    }

    #[test]
    fn masked_application() {
        // Fond d'octets A5h (valeurs 10 et 5) ; frame de 3 × 2 en (4, 1).
        let mut screen = vec![0xA5; SCREEN_BYTES];
        let f = frame(3, 2, &[Some(3), None, Some(0), None, Some(7), Some(15)]);
        let data = encode_frame(&f, Transparency::Mask).unwrap();
        apply_masked(&mut screen, &data, 2, offset(4, 1));
        let px = |x, y| pixel_value(&screen, x, y);
        assert_eq!([px(4, 1), px(5, 1), px(6, 1), px(7, 1)], [3, 5, 0, 5]);
        assert_eq!([px(4, 2), px(5, 2), px(6, 2), px(7, 2)], [10, 7, 15, 5]);
        assert_eq!([px(3, 1), px(8, 1), px(4, 0), px(4, 3)], [5, 10, 10, 10]);
    }
}
