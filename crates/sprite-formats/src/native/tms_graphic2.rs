//! VDP TMS9918A/9928A, mode **Graphic II** (256×192, 2 couleurs par
//! segment de 8×1) : sprite logiciel masqué, format `tms-graphic2`.
//!
//! Référence : `[tms9918-graphic2]` dans `docs/hardware/verification.md`
//! (MAME `tms9928a.cpp`, *ColecoVision Coding Guide*), règles dans
//! `sprite_hardware::profiles::tms9918`.
//!
//! ## Mémoire vidéo du Graphic II
//!
//! - **table des motifs** (6144 octets) et **table des couleurs** (6144
//!   octets), un octet par **segment** de 8×1 pixels dans chacune ;
//! - avec la table des noms remplie de 0 à 255 dans chacun des trois tiers
//!   de l'écran (ce que fait la cartouche d'exemple, registres 3 = `$FF`,
//!   4 = `$03`), le segment de la colonne de cellules `c` (0–31) et de la
//!   ligne `y` (0–191) est à l'offset `256 × (y / 8) + 8 × c + (y mod 8)`
//!   dans les deux tables ;
//! - motif : **bit 7 = pixel de gauche** ; un bit à 1 prend la couleur du
//!   **quartet haut** de l'octet de couleur, un bit à 0 celle du **quartet
//!   bas** ; un quartet 0 (transparent) montre la couleur de fond (quartet
//!   bas du registre 7).
//!
//! ## Format `tms-graphic2` (`.g2s`), une frame
//!
//! Largeur `W` multiple de 8, hauteur `H` ; `C = W / 8` segments par ligne.
//! Pour chaque ligne du sprite (de haut en bas), pour chaque segment (de
//! gauche à droite), **4 octets** :
//!
//! 1. `masque` : bit à 1 = pixel transparent (l'écran est conservé) ;
//! 2. `données` : bits du pixel, 0 sous un pixel transparent ;
//! 3. `couleur_and`, 4. `couleur_or` : appliqués à l'octet de couleur.
//!
//! Affichage : `motif = (motif AND masque) OR données` et
//! `couleur = (couleur AND couleur_and) OR couleur_or`. Taille d'une frame :
//! `4 × C × H` octets.
//!
//! Choix des quartets, déterministe :
//!
//! - segment sans pixel opaque : `$FF, $00, $FF, $00` (rien ne change) ;
//! - une couleur : bits à 1, quartet **haut** (`couleur_and = $0F`,
//!   `couleur_or = code << 4`) ; le quartet bas de l'écran est gardé ;
//! - deux couleurs : la plus fréquente du segment (égalité : plus petit
//!   code) sur les bits à **0** (quartet bas), l'autre sur les bits à 1
//!   (`couleur_and = $00`).
//!
//! Dans un segment que le sprite ne couvre qu'en partie, les pixels conservés
//! de l'écran qui emploient un quartet remplacé prennent la couleur du sprite
//! (*color clash* du Graphic II) ; les autres gardent la leur. Les codes
//! écrits vont de 1 à 15 : le sprite n'écrit jamais le code 0 (transparent).

use crate::error::FormatError;
use sprite_core::{Frame, Point, Size};
use sprite_hardware::ColorContext;
use sprite_hardware::profiles::tms9918::{TABLE_BYTES, pixel_code, segment_offset};
use sprite_i18n::tr;
use std::collections::BTreeMap;

/// Octets d'un segment encodé : masque, données, couleur AND, couleur OR.
pub const SEGMENT_BYTES: usize = 4;

/// Segment sans pixel opaque : l'écran n'est pas modifié.
pub const KEEP: [u8; 4] = [0xFF, 0x00, 0xFF, 0x00];

/// Taille d'une frame encodée.
///
/// ```
/// use sprite_core::Size;
/// use sprite_formats::native::tms_graphic2::encoded_len;
/// assert_eq!(encoded_len(Size::new(16, 16)), 128);
/// ```
pub fn encoded_len(size: Size) -> usize {
    SEGMENT_BYTES * (size.width / 8 * size.height) as usize
}

/// Code matériel (1–15) d'un pixel opaque, `None` s'il est transparent.
fn code_at(ctx: &ColorContext, frame: &Frame, p: Point) -> Result<Option<u8>, FormatError> {
    if !frame.is_opaque(p, ctx.mode.transparency) {
        return Ok(None);
    }
    let v = frame.pixels.get(p).unwrap_or(0);
    match ctx.codes.get(v as usize).map(|c| c.0) {
        Some(code @ 1..=15) => Ok(Some(code as u8)),
        _ => Err(FormatError::Unsupported(tr!(
            "pixel ({}, {}) : index {v} hors des codes 1 à 15 du VDP",
            p.x,
            p.y
        ))),
    }
}

/// Encode un segment de 8 pixels (codes 1–15 des pixels opaques, `None`
/// pour les transparents) en `[masque, données, couleur_and, couleur_or]`.
///
/// # Erreurs
/// Plus de deux couleurs (le message nomme le segment par `where_`).
pub fn encode_segment(pixels: &[Option<u8>; 8], where_: &str) -> Result<[u8; 4], FormatError> {
    let mut counts: BTreeMap<u8, usize> = BTreeMap::new();
    for code in pixels.iter().flatten() {
        *counts.entry(*code).or_default() += 1;
    }
    let mut order: Vec<(u8, usize)> = counts.into_iter().collect();
    order.sort_by_key(|&(code, n)| (std::cmp::Reverse(n), code));
    let (one, zero) = match order.as_slice() {
        [] => return Ok(KEEP),
        [(only, _)] => (*only, None),
        [(bg, _), (fg, _)] => (*fg, Some(*bg)),
        _ => {
            return Err(FormatError::Unsupported(tr!(
                "{where_} : {} couleurs dans un segment de 8×1, 2 au plus",
                order.len()
            )));
        }
    };
    let (mut mask, mut data) = (0u8, 0u8);
    for (i, px) in pixels.iter().enumerate() {
        let bit = 0x80u8 >> i;
        match px {
            None => mask |= bit,
            Some(c) if *c == one => data |= bit,
            Some(_) => {}
        }
    }
    Ok(match zero {
        None => [mask, data, 0x0F, one << 4],
        Some(bg) => [mask, data, 0x00, one << 4 | bg],
    })
}

/// Encode une frame au format `tms-graphic2` (voir le module).
///
/// # Erreurs
/// Largeur non multiple de 8, segment de plus de 2 couleurs, index hors des
/// codes 1 à 15.
pub fn encode_frame(ctx: &ColorContext, frame: &Frame) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    if !size.width.is_multiple_of(8) {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} : le Graphic II demande un multiple de 8",
            size.width
        )));
    }
    let mut out = Vec::with_capacity(encoded_len(size));
    for y in 0..size.height as i32 {
        for c in 0..(size.width / 8) as i32 {
            let mut pixels = [None; 8];
            for (dx, px) in pixels.iter_mut().enumerate() {
                *px = code_at(ctx, frame, Point::new(c * 8 + dx as i32, y))?;
            }
            let where_ = tr!("segment (colonne {c}, ligne {y})");
            out.extend(encode_segment(&pixels, &where_)?);
        }
    }
    Ok(out)
}

/// Modèle de l'écran Graphic II (tables des motifs et des couleurs, couleur
/// de fond), table des noms à 0–255 par tiers : sert de décodeur inverse
/// dans les tests et de modèle de l'écran attendu dans `sprite-verify`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Table des motifs (6144 octets).
    pub patterns: Vec<u8>,
    /// Table des couleurs (6144 octets).
    pub colours: Vec<u8>,
    /// Couleur de fond (quartet bas du registre 7).
    pub backdrop: u8,
}

impl Screen {
    /// Écran rempli : motif `pattern` sur les lignes paires et
    /// `pattern_odd` sur les impaires, octet de couleur `colour` partout.
    pub fn filled(pattern: [u8; 2], colour: u8, backdrop: u8) -> Self {
        let mut patterns = vec![0u8; TABLE_BYTES];
        for (i, p) in patterns.iter_mut().enumerate() {
            *p = pattern[i % 2];
        }
        Self {
            patterns,
            colours: vec![colour; TABLE_BYTES],
            backdrop,
        }
    }

    /// Affiche une frame encodée (`columns` segments par ligne, `height`
    /// lignes) à la colonne de cellules `column` et à la ligne `line`,
    /// comme la routine `tms_g2_draw` ; les segments hors de l'écran sont
    /// ignorés.
    pub fn draw(&mut self, data: &[u8], columns: u32, height: u32, column: u32, line: u32) {
        for (i, seg) in data
            .chunks_exact(SEGMENT_BYTES)
            .take((columns * height) as usize)
            .enumerate()
        {
            let (c, y) = (column + i as u32 % columns, line + i as u32 / columns);
            if c >= 32 || y >= 192 {
                continue;
            }
            let o = segment_offset(c, y);
            self.patterns[o] = (self.patterns[o] & seg[0]) | seg[1];
            self.colours[o] = (self.colours[o] & seg[2]) | seg[3];
        }
    }

    /// Code affiché (1–15, ou celui du fond) au pixel `(x, y)` de l'écran.
    pub fn code_at(&self, x: u32, y: u32) -> u8 {
        let o = segment_offset(x / 8, y);
        pixel_code(self.patterns[o], self.colours[o], x % 8, self.backdrop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Project, SpriteRef, Transparency};
    use sprite_hardware::find_mode;
    use sprite_hardware::model::default_palette;

    #[test]
    fn segment_vectors() {
        // Transparent : rien ne change.
        assert_eq!(encode_segment(&[None; 8], "s").unwrap(), KEEP);
        // Une couleur (code 6), pixels 0 et 7 opaques : quartet haut.
        let mut px = [None; 8];
        px[0] = Some(6);
        px[7] = Some(6);
        assert_eq!(
            encode_segment(&px, "s").unwrap(),
            [0b0111_1110, 0b1000_0001, 0x0F, 0x60]
        );
        // Deux couleurs : 15 (×5, fond, bits à 0) et 4 (×3, bits à 1).
        let px = [15u8, 15, 4, 15, 15, 4, 15, 4].map(Some);
        assert_eq!(
            encode_segment(&px, "s").unwrap(),
            [0x00, 0b0010_0101, 0x00, 0x4F]
        );
        // Égalité de fréquence : le plus petit code sur les bits à 0.
        let px = [2u8, 2, 2, 2, 9, 9, 9, 9].map(Some);
        assert_eq!(encode_segment(&px, "s").unwrap(), [0x00, 0x0F, 0x00, 0x92]);
        // Trois couleurs : refus.
        let px = [1u8, 2, 3, 3, 3, 3, 3, 3].map(Some);
        let e = encode_segment(&px, "segment (0, 0)").unwrap_err();
        assert!(e.to_string().contains("segment (0, 0)"), "{e}");
    }

    fn project() -> Project {
        let (_, mode) = find_mode("coleco-adam", "sw-graphic2").unwrap();
        let size = Size::new(16, 2);
        let mut p = Project::new(
            "t",
            "coleco-adam",
            "sw-graphic2",
            default_palette(mode),
            size,
            0,
        )
        .unwrap();
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        // Ligne 0 : segment 0 blanc (index 14 = code 15) et rouge foncé
        // (index 5 = code 6) ; segment 1 transparent sauf x = 15.
        for x in 0..8 {
            f.paint(
                Point::new(x, 0),
                Ink::Color(if x < 3 { 5 } else { 14 }),
                Transparency::Mask,
            );
        }
        for x in 8..16 {
            f.paint(Point::new(x, 0), Ink::Erase, Transparency::Mask);
        }
        f.paint(Point::new(15, 0), Ink::Color(0), Transparency::Mask);
        // Ligne 1 : entièrement transparente.
        for x in 0..16 {
            f.paint(Point::new(x, 1), Ink::Erase, Transparency::Mask);
        }
        p
    }

    #[test]
    fn frame_reference_vector_and_inverse_decoding() {
        let p = project();
        let (_, mode) = find_mode("coleco-adam", "sw-graphic2").unwrap();
        let sprite = &p.sheets[0].sprites[0];
        let ctx = ColorContext::for_sprite(mode, &p, sprite);
        let frame = &sprite.animations[0].frames[0];
        let bytes = encode_frame(&ctx, frame).unwrap();
        assert_eq!(bytes.len(), encoded_len(Size::new(16, 2)));
        assert_eq!(
            bytes,
            [
                // Ligne 0, segment 0 : 5 pixels blancs (fond, bits à 0),
                // 3 rouges (bits à 1).
                0x00, 0xE0, 0x00, 0x6F, //
                // Ligne 0, segment 1 : x = 15 noir (code 1), seul opaque.
                0xFE, 0x01, 0x0F, 0x10, //
                // Ligne 1 : transparente.
                0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00,
            ]
        );
        // Décodage par le modèle d'écran : fond rayé vert/cyan (couleur
        // $27), affichage en (colonne 3, ligne 10).
        let mut screen = Screen::filled([0xAA, 0x55], 0x27, 4);
        screen.draw(&bytes, 2, 2, 3, 10);
        for x in 0..16u32 {
            let got = screen.code_at(24 + x, 10);
            let want = if x < 3 {
                6
            } else if x < 8 {
                15
            } else if x == 15 {
                1
            } else {
                // Pixel conservé : le bit de l'écran (rayures $AA sur une
                // ligne paire) prend le quartet haut remplacé (code 1) ou
                // garde le quartet bas (7).
                if 0xAAu8 & (0x80 >> (x % 8)) != 0 {
                    1
                } else {
                    7
                }
            };
            assert_eq!(got, want, "x = {x}");
        }
        // Ligne 11 : inchangée ($55, couleurs 2/7).
        for x in 0..16u32 {
            let bit = 0x55u8 & (0x80 >> (x % 8)) != 0;
            assert_eq!(screen.code_at(24 + x, 11), if bit { 2 } else { 7 });
        }
    }

    #[test]
    fn transparent_nibble_and_backdrop() {
        let mut s = Screen::filled([0xF0, 0xF0], 0x05, 11);
        assert_eq!(s.code_at(0, 0), 11, "quartet haut nul : fond");
        assert_eq!(s.code_at(7, 0), 5);
        s.draw(&KEEP, 1, 1, 0, 0);
        assert_eq!(s.code_at(0, 0), 11);
        // Segment hors écran ignoré.
        s.draw(&[0, 0xFF, 0, 0xF1], 1, 1, 40, 0);
        assert_eq!(s, Screen::filled([0xF0, 0xF0], 0x05, 11));
    }
}
