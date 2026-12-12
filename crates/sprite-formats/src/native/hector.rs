//! Micronique Hector HRX, MX40c, MX80c (et 2HR, 2HR+) : sprite logiciel
//! masqué sur l'écran haute résolution, au pixel près.
//!
//! Référence : `[hector]` dans `docs/hardware/verification.md` (MAME 0.264
//! `hec2hrp_v.cpp` et `hec2hrp_m.cpp`, ROM du HRX, *Auto-formation sur
//! Hector HRX*).
//!
//! ## Mémoire vidéo haute résolution
//!
//! - 228 lignes de **64 octets** à partir de `$C000` : l'octet du pixel
//!   `(x, y)` est en `$C000 + 64 × y + x / 4` ;
//! - **4 pixels par octet**, 2 bits chacun, le pixel de **gauche dans les
//!   bits 1–0** : pixel `x` dans les bits `2 × (x mod 4) + 1` et
//!   `2 × (x mod 4)` ;
//! - la valeur 0 à 3 d'un pixel désigne un des quatre registres de couleur
//!   (`$1000` : couleurs 0 et 2 ; `$1800` : couleurs 1 et 3, bit 6 =
//!   demi-teinte de la couleur 2 ; voir
//!   `sprite_hardware::profiles::hector::registers`). Valeur = index de la
//!   palette du sprite (4 entrées).
//!
//! ## Format `hector-hr` (`.hhr`), une frame
//!
//! Un sprite placé à `x` commence au pixel `s = x mod 4` de son premier
//! octet : chaque frame porte ses **quatre décalages précalculés** (`s` = 0
//! à 3), pour que la routine n'ait jamais à décaler de bits.
//!
//! 1. **en-tête de 13 octets** : hauteur `h` (1 octet, 1 à 228), puis pour
//!    `s` = 0 à 3 : largeur en octets `L_s = ⌈(w + s) / 4⌉` (1 octet) et
//!    décalage du bloc depuis le début de la frame (2 octets, poids faible
//!    d'abord) ;
//! 2. **quatre blocs**, `s` = 0 à 3 : pour chaque ligne (de haut en bas),
//!    pour chacun des `L_s` octets (de gauche à droite), **un octet de
//!    masque puis un octet de données**. Pixel `p` de la ligne du sprite
//!    (0 à `w − 1`) dans l'octet `(p + s) / 4`, bits `2 × ((p + s) mod 4)`.
//!    Masque : paire `11` = pixel transparent ou hors du sprite (l'écran est
//!    conservé), `00` = pixel du sprite ; données : valeur du pixel, `00`
//!    sous un pixel transparent. Affichage :
//!    `écran = (écran AND masque) OR données`.
//!
//! Taille d'une frame : `13 + 2 × h × (L_0 + L_1 + L_2 + L_3)` octets,
//! 65 535 au plus (adressage du Z80 ; sinon refus). Aucune couleur n'est
//! écrite : les registres sont communs à tout l'écran (à écrire une fois,
//! `registers`).

use crate::error::FormatError;
use sprite_core::{Frame, Point, Size, Transparency};
use sprite_hardware::ColorContext;
use sprite_i18n::tr;

/// Octets de l'en-tête d'une frame.
pub const HEADER: usize = 13;

/// Lignes de l'écran haute résolution.
pub const LINES: u32 = 228;

/// Octets par ligne de la mémoire vidéo.
pub const BYTES_PER_LINE: u32 = 64;

/// Largeur en octets du bloc du décalage `shift` (0 à 3) d'une frame large
/// de `width` pixels.
pub fn block_width(width: u32, shift: u32) -> u32 {
    (width + shift).div_ceil(4)
}

/// Taille d'une frame encodée de taille `size`.
pub fn encoded_len(size: Size) -> usize {
    HEADER
        + (0..4)
            .map(|s| 2 * (size.height * block_width(size.width, s)) as usize)
            .sum::<usize>()
}

/// Valeur (0 à 3) d'un pixel opaque, `None` s'il est transparent.
fn value_at(frame: &Frame, t: Transparency, p: Point) -> Option<u8> {
    if !frame.is_opaque(p, t) {
        return None;
    }
    frame.pixels.get(p).map(|v| v as u8)
}

/// Encode une frame au format `hector-hr` (voir le module).
///
/// # Erreurs
/// Valeur de pixel hors des 4 registres ou au-delà de la palette, hauteur
/// hors de 1 à 228, frame encodée de plus de 65 535 octets.
pub fn encode_frame(ctx: &ColorContext, frame: &Frame) -> Result<Vec<u8>, FormatError> {
    let t = ctx.mode.transparency;
    let size = frame.size();
    if let Some(p) = size.rect().points().find(|&p| {
        frame.is_opaque(p, t)
            && frame
                .pixels
                .get(p)
                .is_none_or(|v| v > 3 || v as usize >= ctx.codes.len())
    }) {
        return Err(FormatError::Unsupported(tr!(
            "pixel ({}, {}) : valeur hors des 4 registres de couleur",
            p.x,
            p.y
        )));
    }
    if size.height == 0 || size.height > LINES {
        return Err(FormatError::Unsupported(tr!(
            "hauteur {} : l'écran de l'Hector compte {LINES} lignes",
            size.height
        )));
    }
    let len = encoded_len(size);
    if len > usize::from(u16::MAX) {
        return Err(FormatError::Unsupported(tr!(
            "frame {}×{} : {len} octets avec ses quatre décalages, plus que les 65 535 adressables par le Z80",
            size.width,
            size.height
        )));
    }
    let mut out = vec![0u8; HEADER];
    out[0] = size.height as u8;
    for s in 0..4u32 {
        let lw = block_width(size.width, s);
        let offset = out.len() as u16;
        let h = 1 + 3 * s as usize;
        out[h] = lw as u8;
        out[h + 1..h + 3].copy_from_slice(&offset.to_le_bytes());
        for y in 0..size.height as i32 {
            let mut mask = vec![0xFFu8; lw as usize];
            let mut data = vec![0u8; lw as usize];
            for x in 0..size.width as i32 {
                let Some(v) = value_at(frame, t, Point::new(x, y)) else {
                    continue;
                };
                let pos = x as u32 + s;
                let (byte, shift) = ((pos / 4) as usize, 2 * (pos % 4));
                mask[byte] &= !(0b11 << shift);
                data[byte] |= v << shift;
            }
            for (m, d) in mask.into_iter().zip(data) {
                out.push(m);
                out.push(d);
            }
        }
    }
    Ok(out)
}

/// Modèle de la mémoire vidéo haute résolution (228 lignes de 64 octets),
/// pour vérifier l'encodeur par décodage et calculer l'image attendue dans
/// `sprite-verify`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Octets de `$C000` à `$F8FF`.
    pub vram: Vec<u8>,
}

impl Screen {
    /// Écran rempli : chaque octet de la ligne `y` vaut
    /// `pattern[y mod pattern.len()]` (motif vide : 0).
    pub fn filled(pattern: &[u8]) -> Self {
        let vram = (0..LINES * BYTES_PER_LINE)
            .map(|i| {
                let y = (i / BYTES_PER_LINE) as usize;
                if pattern.is_empty() {
                    0
                } else {
                    pattern[y % pattern.len()]
                }
            })
            .collect();
        Self { vram }
    }

    /// Applique une frame encodée à la position `(x, y)` en pixels, comme la
    /// routine `hector_draw` : rien n'est dessiné (résultat `false`) si la
    /// frame dépasse la mémoire de la ligne (`x + w > 256`) ou l'écran
    /// (`y + h > 228`).
    ///
    /// # Erreurs
    /// Données tronquées ou en-tête incohérent.
    pub fn draw(&mut self, bytes: &[u8], x: u32, y: u32) -> Result<bool, FormatError> {
        let corrupt = || FormatError::Corrupt(tr!("frame Hector tronquée ou incohérente"));
        let h = u32::from(*bytes.first().ok_or_else(corrupt)?);
        let s = x % 4;
        let e = bytes
            .get(1 + 3 * s as usize..4 + 3 * s as usize)
            .ok_or_else(corrupt)?;
        let lw = u32::from(e[0]);
        let offset = usize::from(u16::from_le_bytes([e[1], e[2]]));
        if h == 0 {
            return Ok(true);
        }
        if y + h > LINES || x / 4 + lw > BYTES_PER_LINE {
            return Ok(false);
        }
        let block = bytes
            .get(offset..offset + 2 * (lw * h) as usize)
            .ok_or_else(corrupt)?;
        for row in 0..h {
            for b in 0..lw {
                let k = 2 * (row * lw + b) as usize;
                let at = ((y + row) * BYTES_PER_LINE + x / 4 + b) as usize;
                self.vram[at] = (self.vram[at] & block[k]) | block[k + 1];
            }
        }
        Ok(true)
    }

    /// Valeur (0 à 3, numéro de registre) du pixel `(x, y)`, `x` < 256,
    /// `y` < 228.
    pub fn value(&self, x: u32, y: u32) -> u8 {
        let byte = self.vram[(y * BYTES_PER_LINE + x / 4) as usize];
        (byte >> (2 * (x % 4))) & 0b11
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Project, SpriteRef};
    use sprite_hardware::model::default_palette;
    use sprite_hardware::{find_mode, validate::validate_project};

    fn fr() -> sprite_core::FrameRef {
        SpriteRef::new(0, 0).anim(0).frame(0)
    }

    fn project(size: Size) -> Project {
        let (_, mode) = find_mode("hector", "sw-hr").unwrap();
        Project::new("t", "hector", "sw-hr", default_palette(mode), size, 0).unwrap()
    }

    fn ctx(p: &Project) -> ColorContext {
        let (_, mode) = find_mode("hector", "sw-hr").unwrap();
        ColorContext::for_sprite(mode, p, &p.sheets[0].sprites[0])
    }

    /// 3×2 : ligne 0 = 1, 2, 3 ; ligne 1 = 0, transparent, 3.
    fn small() -> Project {
        let mut p = project(Size::new(3, 2));
        let f = p.frame_mut(fr()).unwrap();
        for (x, y, v) in [(0, 0, 1), (1, 0, 2), (2, 0, 3), (0, 1, 0), (2, 1, 3)] {
            f.paint(Point::new(x, y), Ink::Color(v), Transparency::Mask);
        }
        f.paint(Point::new(1, 1), Ink::Erase, Transparency::Mask);
        p
    }

    #[test]
    fn reference_vector() {
        let p = small();
        assert!(!validate_project(&p).has_errors());
        let bytes = encode_frame(&ctx(&p), p.frame(fr()).unwrap()).unwrap();
        #[rustfmt::skip]
        let want = vec![
            // En-tête : h = 2 ; (L, décalage) des décalages 0 à 3.
            2, 1, 13, 0, 1, 17, 0, 2, 21, 0, 2, 29, 0,
            // s = 0 : masque/données, ligne 0 puis ligne 1.
            0xC0, 0b00_11_10_01, 0xCC, 0b00_11_00_00,
            // s = 1 : pixels décalés d'un cran (bits 3–2, 5–4, 7–6).
            0x03, 0b11_10_01_00, 0x33, 0b11_00_00_00,
            // s = 2 : le troisième pixel passe dans l'octet suivant.
            0x0F, 0b10_01_00_00, 0xFC, 0b0000_0011,
            0xCF, 0b00_00_00_00, 0xFC, 0b0000_0011,
            // s = 3.
            0x3F, 0b01_00_00_00, 0xF0, 0b0000_1110,
            0x3F, 0b00_00_00_00, 0xF3, 0b0000_1100,
        ];
        // Ligne 1, s = 2 : pixel 0 (valeur 0) en bits 5–4 de l'octet 0,
        // pixel 1 transparent, pixel 2 (valeur 3) en bits 1–0 de l'octet 1.
        assert_eq!(bytes, want);
        assert_eq!(bytes.len(), encoded_len(Size::new(3, 2)));
    }

    #[test]
    fn decoding_through_the_screen_model_gives_the_sprite_back() {
        let size = Size::new(13, 9);
        let mut p = project(size);
        let f = p.frame_mut(fr()).unwrap();
        for pt in size.rect().points() {
            if (pt.x * 3 + pt.y * 5) % 7 == 0 {
                f.paint(pt, Ink::Erase, Transparency::Mask);
            } else {
                f.paint(
                    pt,
                    Ink::Color(((pt.x + 2 * pt.y) % 4) as u32),
                    Transparency::Mask,
                );
            }
        }
        let frame = p.frame(fr()).unwrap();
        let bytes = encode_frame(&ctx(&p), frame).unwrap();
        for x in [0u32, 1, 2, 3, 6, 101, 243 - 12] {
            let mut screen = Screen::filled(&[0x1B, 0xE4]);
            let before = screen.clone();
            assert!(screen.draw(&bytes, x, 7).unwrap());
            for sy in 0..LINES {
                for sx in 0..256 {
                    let inside = (x..x + 13).contains(&sx) && (7..16).contains(&sy);
                    let got = screen.value(sx, sy);
                    let pt = Point::new(sx as i32 - x as i32, sy as i32 - 7);
                    if inside && frame.is_opaque(pt, Transparency::Mask) {
                        assert_eq!(u32::from(got), frame.pixels.get(pt).unwrap(), "{x} {pt:?}");
                    } else {
                        assert_eq!(got, before.value(sx, sy), "fond ({sx}, {sy}) pour x = {x}");
                    }
                }
            }
        }
    }

    #[test]
    fn positions_outside_the_memory_draw_nothing() {
        let p = small();
        let bytes = encode_frame(&ctx(&p), p.frame(fr()).unwrap()).unwrap();
        let mut screen = Screen::filled(&[0x55]);
        let before = screen.clone();
        // x + w = 256 : dernier octet de la ligne, accepté.
        assert!(screen.draw(&bytes, 253, 226).unwrap());
        assert_ne!(screen, before);
        let mut s2 = before.clone();
        assert!(!s2.draw(&bytes, 254, 0).unwrap());
        assert!(!s2.draw(&bytes, 0, 227).unwrap());
        assert_eq!(s2, before);
    }

    #[test]
    fn invalid_values_and_huge_frames_are_refused() {
        let mut p = small();
        p.frame_mut(fr()).unwrap().pixels.set(Point::new(0, 0), 4);
        assert!(encode_frame(&ctx(&p), p.frame(fr()).unwrap()).is_err());
        let q = project(Size::new(244, 228));
        assert!(encoded_len(Size::new(244, 228)) > 65_535);
        assert!(encode_frame(&ctx(&q), q.frame(fr()).unwrap()).is_err());
        let r = project(Size::new(128, 100));
        assert_eq!(
            encode_frame(&ctx(&r), r.frame(fr()).unwrap())
                .unwrap()
                .len(),
            encoded_len(Size::new(128, 100))
        );
    }
}
