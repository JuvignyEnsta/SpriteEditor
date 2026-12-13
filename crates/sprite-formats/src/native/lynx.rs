//! Camputers Lynx 48K, 96K et 128K : sprite logiciel masqué sur l'écran à
//! trois plans de bits, au pixel près.
//!
//! Référence : `[lynx]` dans `docs/hardware/verification.md` (MAME 0.264
//! `camplynx.cpp`, ROM des trois modèles relues : table du 6845 en `$0056`,
//! routines OUTB et CLS, variables `$628E`–`$6292`).
//!
//! ## Mémoire vidéo
//!
//! - trois **plans** d'un bit par pixel : bleu, rouge, vert ; le pixel de
//!   **gauche dans le bit 7** de l'octet (MAME `lynx48k_update_row`) ;
//!   couleur = bleu + 2 × rouge + 4 × vert (numéro de couleur du BASIC) ;
//! - **48K et 96K** : 252 lignes de 32 octets, ligne `y` à l'octet `32 × y`
//!   de chaque plan ; **128K** : 252 lignes de 64 octets, ligne `y` à
//!   l'octet `$100 + 64 × y` (les 256 premiers octets de chaque plan ne
//!   sont pas affichés ; la ROM du 128K y garde une copie de ses routines
//!   d'accès).
//!
//! ## Format `lynx-planar` (`.lyp`), une frame
//!
//! 1. **en-tête de 4 octets** : `W` = largeur en octets `⌈w / 8⌉` (1 à 64),
//!    hauteur `h` (1 à 252), largeur `w` en pixels (2 octets, poids faible
//!    d'abord, 1 à 512) ;
//! 2. pour chaque ligne (de haut en bas) : `W` octets de **masque**, puis
//!    `W` octets du plan **bleu**, `W` du **rouge**, `W` du **vert**. Pixel
//!    `p` de la ligne (0 à `w − 1`) dans l'octet `p / 8`, bit `7 − p mod 8`.
//!    Masque : bit à 1 = pixel transparent ou hors du sprite (l'écran est
//!    conservé), 0 = pixel du sprite ; plans : bit de couleur du pixel, 0
//!    sous un pixel transparent.
//!
//! Taille : `4 + 4 × W × h` octets. Les données ne sont pas décalées : la
//! routine `lynx_draw` (voir `asm.rs`) décale chaque ligne de `s = x mod 8`
//! bits vers la droite (des 1 entrent dans le masque, des 0 dans les plans)
//! sur `W + 1` octets, puis applique, octet par octet et plan par plan,
//! `écran = (écran AND masque) OR plan` ; un octet de masque `$FF` (rien à
//! dessiner) est sauté. La lecture de la mémoire vidéo étant réservée à la
//! ROM, cette opération est confiée à la routine de la ROM qu'utilise
//! l'affichage des caractères (`$08B6` sur le 48K et le 96K, `$0AF2` et
//! `$0AF7` sur le 128K).

use crate::error::FormatError;
use sprite_core::{Frame, Point, Size};
use sprite_hardware::ColorContext;
use sprite_i18n::tr;

/// Octets de l'en-tête d'une frame.
pub const HEADER: usize = 4;

/// Lignes de l'écran (48K, 96K et 128K).
pub const LINES: u32 = sprite_hardware::profiles::lynx::LINES;

/// Nombre de plans de couleur (bleu, rouge, vert).
pub const PLANES: usize = 3;

/// Largeur en octets d'une ligne de frame large de `width` pixels.
pub fn row_bytes(width: u32) -> u32 {
    width.div_ceil(8)
}

/// Taille d'une frame encodée de taille `size`.
pub fn encoded_len(size: Size) -> usize {
    HEADER + 4 * (row_bytes(size.width) * size.height) as usize
}

/// Encode une frame au format `lynx-planar` (voir le module).
///
/// # Erreurs
/// Pixel opaque dont la couleur n'est pas l'un des 8 numéros de couleur,
/// largeur hors de 1 à 512, hauteur hors de 1 à 252.
///
/// # Exemple
/// ```
/// use sprite_core::{Ink, Point, Project, Size, SpriteRef, Transparency};
/// use sprite_hardware::{find_mode, model::default_palette, ColorContext};
/// use sprite_formats::native::lynx::encode_frame;
/// let (_, mode) = find_mode("lynx", "sw-48k").unwrap();
/// let mut p = Project::new("t", "lynx", "sw-48k", default_palette(mode), Size::new(2, 1), 0).unwrap();
/// let fr = SpriteRef::new(0, 0).anim(0).frame(0);
/// let f = p.frame_mut(fr).unwrap();
/// f.paint(Point::new(0, 0), Ink::Color(6), Transparency::Mask); // jaune : rouge + vert
/// f.paint(Point::new(1, 0), Ink::Erase, Transparency::Mask);
/// let cc = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
/// let bytes = encode_frame(&cc, p.frame(fr).unwrap()).unwrap();
/// // W = 1, h = 1, w = 2 ; masque, bleu, rouge, vert.
/// assert_eq!(bytes, [1, 1, 2, 0, 0x7F, 0x00, 0x80, 0x80]);
/// ```
pub fn encode_frame(ctx: &ColorContext, frame: &Frame) -> Result<Vec<u8>, FormatError> {
    let t = ctx.mode.transparency;
    let size = frame.size();
    if size.width == 0 || size.width > 512 {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} : 512 pixels au plus (écran du Lynx 128K)",
            size.width
        )));
    }
    if size.height == 0 || size.height > LINES {
        return Err(FormatError::Unsupported(tr!(
            "hauteur {} : l'écran du Lynx compte {LINES} lignes",
            size.height
        )));
    }
    let w = row_bytes(size.width) as usize;
    let mut out = Vec::with_capacity(encoded_len(size));
    out.push(w as u8);
    out.push(size.height as u8);
    out.extend_from_slice(&(size.width as u16).to_le_bytes());
    for y in 0..size.height as i32 {
        let mut mask = vec![0xFFu8; w];
        let mut planes = vec![vec![0u8; w]; PLANES];
        for x in 0..size.width as i32 {
            let p = Point::new(x, y);
            if !frame.is_opaque(p, t) {
                continue;
            }
            let code = frame
                .pixels
                .get(p)
                .and_then(|v| ctx.codes.get(v as usize))
                .map(|c| c.0)
                .filter(|&c| c < 8)
                .ok_or_else(|| {
                    FormatError::Unsupported(tr!(
                        "pixel ({}, {}) : couleur hors des 8 couleurs du Lynx",
                        p.x,
                        p.y
                    ))
                })?;
            let (byte, bit) = ((x / 8) as usize, 7 - (x % 8) as u32);
            mask[byte] &= !(1 << bit);
            for (k, plane) in planes.iter_mut().enumerate() {
                if code >> k & 1 != 0 {
                    plane[byte] |= 1 << bit;
                }
            }
        }
        out.extend_from_slice(&mask);
        for plane in planes {
            out.extend_from_slice(&plane);
        }
    }
    Ok(out)
}

/// Frame relue : taille et couleur de chaque pixel (`None` = transparent),
/// ligne par ligne.
pub type DecodedFrame = (Size, Vec<Option<u8>>);

/// Relit une frame `lynx-planar` (décodeur inverse de [`encode_frame`]).
///
/// # Erreurs
/// Données tronquées, en-tête incohérent (`W ≠ ⌈w / 8⌉`, dimension nulle),
/// bit de plan à 1 sous un pixel transparent.
pub fn decode_frame(bytes: &[u8]) -> Result<DecodedFrame, FormatError> {
    let corrupt = |why: String| FormatError::Corrupt(tr!("frame Lynx incohérente : {why}"));
    let head = bytes
        .get(..HEADER)
        .ok_or_else(|| corrupt(tr!("en-tête tronqué")))?;
    let (w, h) = (usize::from(head[0]), u32::from(head[1]));
    let width = u32::from(u16::from_le_bytes([head[2], head[3]]));
    if width == 0 || h == 0 || row_bytes(width) as usize != w {
        return Err(corrupt(tr!(
            "largeur {width}, {w} octets par ligne, hauteur {h}"
        )));
    }
    let size = Size::new(width, h);
    if bytes.len() != encoded_len(size) {
        return Err(corrupt(tr!(
            "{} octets au lieu de {}",
            bytes.len(),
            encoded_len(size)
        )));
    }
    let mut pixels = Vec::with_capacity((width * h) as usize);
    for y in 0..h as usize {
        let row = &bytes[HEADER + 4 * w * y..HEADER + 4 * w * (y + 1)];
        for x in 0..width as usize {
            let bit = 7 - (x % 8);
            let at = |k: usize| row[k * w + x / 8] >> bit & 1;
            let code = at(1) | at(2) << 1 | at(3) << 2;
            if at(0) == 1 {
                if code != 0 {
                    return Err(corrupt(tr!("couleur sous le pixel transparent ({x}, {y})")));
                }
                pixels.push(None);
            } else {
                pixels.push(Some(code));
            }
        }
    }
    Ok((size, pixels))
}

/// Modèle de la mémoire vidéo du Lynx (252 lignes de `bpl` octets, trois
/// plans), pour vérifier l'encodeur et calculer l'image attendue dans
/// `sprite-verify`. Seules les lignes affichées sont représentées (sur le
/// 128K, l'octet 0 du modèle est l'octet `$100` du plan).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Octets par ligne (32 : 48K et 96K ; 64 : 128K).
    pub bpl: u32,
    /// Plans bleu, rouge, vert.
    pub planes: [Vec<u8>; PLANES],
}

impl Screen {
    /// Écran de `bpl` octets par ligne rempli : chaque octet de la ligne
    /// `y` du plan `k` vaut `pattern[y mod pattern.len()][k]` (motif vide :
    /// 0).
    pub fn filled(bpl: u32, pattern: &[[u8; PLANES]]) -> Self {
        let plane = |k: usize| {
            (0..LINES * bpl)
                .map(|i| {
                    let y = (i / bpl) as usize;
                    pattern.get(y % pattern.len().max(1)).map_or(0, |p| p[k])
                })
                .collect()
        };
        Self {
            bpl,
            planes: [plane(0), plane(1), plane(2)],
        }
    }

    /// Largeur de l'écran en pixels.
    pub fn width(&self) -> u32 {
        8 * self.bpl
    }

    /// Applique une frame encodée à la position `(x, y)` en pixels, comme la
    /// routine `lynx_draw` : rien n'est dessiné (résultat `false`) si la
    /// frame dépasse la ligne (`x + w > largeur`) ou l'écran (`y + h >
    /// 252`). Chaque ligne est décalée de `x mod 8` bits sur `W + 1`
    /// octets ; un octet de masque `$FF` est sauté.
    ///
    /// # Erreurs
    /// Données tronquées ou en-tête incohérent.
    pub fn draw(&mut self, bytes: &[u8], x: u32, y: u32) -> Result<bool, FormatError> {
        let corrupt = || FormatError::Corrupt(tr!("frame Lynx tronquée ou incohérente"));
        let head = bytes.get(..HEADER).ok_or_else(corrupt)?;
        let (w, h) = (usize::from(head[0]), u32::from(head[1]));
        let width = u32::from(u16::from_le_bytes([head[2], head[3]]));
        if h == 0 {
            return Ok(true);
        }
        if y + h > LINES || x + width > self.width() {
            return Ok(false);
        }
        let s = x % 8;
        for row in 0..h {
            let start = HEADER + 4 * w * row as usize;
            let src = bytes.get(start..start + 4 * w).ok_or_else(corrupt)?;
            // Tampons de W + 1 octets décalés de s bits : 1 entrent dans le
            // masque, 0 dans les plans (comme RR avec Cy = 1 puis 0).
            let shift = |part: &[u8], fill: u8| -> Vec<u8> {
                let mut v: Vec<u8> = part.iter().copied().chain([fill]).collect();
                for _ in 0..s {
                    let mut carry = fill & 1;
                    for b in &mut v {
                        let out = *b & 1;
                        *b = *b >> 1 | carry << 7;
                        carry = out;
                    }
                }
                v
            };
            let mask = shift(&src[..w], 0xFF);
            let planes: Vec<Vec<u8>> = (0..PLANES)
                .map(|k| shift(&src[(k + 1) * w..(k + 2) * w], 0))
                .collect();
            let base = ((y + row) * self.bpl + x / 8) as usize;
            for (i, &m) in mask.iter().enumerate() {
                if m == 0xFF {
                    continue;
                }
                for (k, plane) in planes.iter().enumerate() {
                    let cell = self.planes[k].get_mut(base + i).ok_or_else(corrupt)?;
                    *cell = (*cell & m) | plane[i];
                }
            }
        }
        Ok(true)
    }

    /// Couleur (0 à 7, numéro de couleur du BASIC) du pixel `(x, y)`, `x` <
    /// largeur, `y` < 252.
    pub fn value(&self, x: u32, y: u32) -> u8 {
        let at = (y * self.bpl + x / 8) as usize;
        let bit = 7 - x % 8;
        (0..PLANES).fold(0, |c, k| c | (self.planes[k][at] >> bit & 1) << k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Project, SpriteRef, Transparency};
    use sprite_hardware::model::default_palette;
    use sprite_hardware::{find_mode, validate::validate_project};

    fn fr() -> sprite_core::FrameRef {
        SpriteRef::new(0, 0).anim(0).frame(0)
    }

    fn project(mode_id: &str, size: Size) -> Project {
        let (_, mode) = find_mode("lynx", mode_id).unwrap();
        Project::new("t", "lynx", mode_id, default_palette(mode), size, 0).unwrap()
    }

    fn ctx(p: &Project) -> ColorContext {
        let (_, mode) = find_mode("lynx", &p.mode).unwrap();
        ColorContext::for_sprite(mode, p, &p.sheets[0].sprites[0])
    }

    /// 10×2 : ligne 0 = couleurs 0 à 7 puis 7, 1 ; ligne 1 = transparent,
    /// 6, transparent…, 5 en dernier.
    fn small() -> Project {
        let mut p = project("sw-48k", Size::new(10, 2));
        let f = p.frame_mut(fr()).unwrap();
        for (x, v) in [0, 1, 2, 3, 4, 5, 6, 7, 7, 1].into_iter().enumerate() {
            f.paint(Point::new(x as i32, 0), Ink::Color(v), Transparency::Mask);
        }
        for x in 0..10 {
            let ink = match x {
                1 => Ink::Color(6),
                9 => Ink::Color(5),
                _ => Ink::Erase,
            };
            f.paint(Point::new(x, 1), ink, Transparency::Mask);
        }
        p
    }

    #[test]
    fn reference_vector() {
        let p = small();
        assert!(!validate_project(&p).has_errors());
        let bytes = encode_frame(&ctx(&p), p.frame(fr()).unwrap()).unwrap();
        #[rustfmt::skip]
        let want = vec![
            // En-tête : W = 2, h = 2, w = 10.
            2, 2, 10, 0,
            // Ligne 0 : masque (10 pixels opaques, 6 bits de bourrage à 1).
            0x00, 0x3F,
            // Bleu : couleurs 1, 3, 5, 7 | 7, 1 → 0101_0101, 11.
            0b0101_0101, 0b1100_0000,
            // Rouge : couleurs 2, 3, 6, 7 | 7 → 0011_0011, 10.
            0b0011_0011, 0b1000_0000,
            // Vert : couleurs 4 à 7 | 7 → 0000_1111, 10.
            0b0000_1111, 0b1000_0000,
            // Ligne 1 : pixels 1 (jaune) et 9 (cyan) opaques.
            0b1011_1111, 0b1011_1111,
            0x00, 0b0100_0000,
            0b0100_0000, 0x00,
            0b0100_0000, 0b0100_0000,
        ];
        assert_eq!(bytes, want);
        assert_eq!(bytes.len(), encoded_len(Size::new(10, 2)));
        let (size, px) = decode_frame(&bytes).unwrap();
        assert_eq!(size, Size::new(10, 2));
        assert_eq!(
            px[..10].iter().map(|v| v.unwrap()).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5, 6, 7, 7, 1]
        );
        assert_eq!(px[11], Some(6));
        assert_eq!(px[19], Some(5));
        assert_eq!(px[10..].iter().filter(|v| v.is_none()).count(), 8);
    }

    #[test]
    fn drawing_through_the_screen_model_gives_the_sprite_back() {
        for (mode_id, bpl) in [("sw-48k", 32u32), ("sw-128k", 64)] {
            let size = Size::new(13, 9);
            let mut p = project(mode_id, size);
            let f = p.frame_mut(fr()).unwrap();
            for pt in size.rect().points() {
                if (pt.x * 3 + pt.y * 5) % 7 == 0 {
                    f.paint(pt, Ink::Erase, Transparency::Mask);
                } else {
                    let v = ((pt.x + 2 * pt.y) % 8) as u32;
                    f.paint(pt, Ink::Color(v), Transparency::Mask);
                }
            }
            let frame = p.frame(fr()).unwrap();
            let bytes = encode_frame(&ctx(&p), frame).unwrap();
            let width = 8 * bpl;
            for x in [0u32, 1, 3, 5, 7, 8, 101, width - 13] {
                let mut screen = Screen::filled(bpl, &[[0x0F, 0x33, 0x55], [0xF0, 0xCC, 0xAA]]);
                let before = screen.clone();
                assert!(screen.draw(&bytes, x, 7).unwrap());
                for sy in 0..LINES {
                    for sx in 0..width {
                        let inside = (x..x + 13).contains(&sx) && (7..16).contains(&sy);
                        let got = screen.value(sx, sy);
                        let pt = Point::new(sx as i32 - x as i32, sy as i32 - 7);
                        if inside && frame.is_opaque(pt, Transparency::Mask) {
                            assert_eq!(u32::from(got), frame.pixels.get(pt).unwrap(), "{x} {pt:?}");
                        } else {
                            assert_eq!(got, before.value(sx, sy), "fond ({sx}, {sy}), x = {x}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn positions_outside_the_screen_draw_nothing() {
        let p = small();
        let bytes = encode_frame(&ctx(&p), p.frame(fr()).unwrap()).unwrap();
        let mut screen = Screen::filled(32, &[[0x55, 0, 0xFF]]);
        let before = screen.clone();
        // x + w = 256 : fin de la ligne, accepté ; y + h = 252 aussi.
        assert!(screen.draw(&bytes, 246, 250).unwrap());
        assert_ne!(screen, before);
        let mut s2 = before.clone();
        assert!(!s2.draw(&bytes, 247, 0).unwrap());
        assert!(!s2.draw(&bytes, 0, 251).unwrap());
        assert_eq!(s2, before);
        // Le même sprite tient en x = 502 sur l'écran du 128K.
        let mut s3 = Screen::filled(64, &[]);
        assert!(s3.draw(&bytes, 502, 0).unwrap());
        assert!(!s3.draw(&bytes, 503, 0).unwrap());
    }

    #[test]
    fn invalid_values_sizes_and_data_are_refused() {
        let mut p = small();
        p.frame_mut(fr()).unwrap().pixels.set(Point::new(0, 0), 8);
        assert!(encode_frame(&ctx(&p), p.frame(fr()).unwrap()).is_err());
        let q = project("sw-128k", Size::new(512, 252));
        let bytes = encode_frame(&ctx(&q), q.frame(fr()).unwrap()).unwrap();
        assert_eq!(bytes.len(), encoded_len(Size::new(512, 252)));
        assert_eq!(bytes.len(), 4 + 4 * 64 * 252);
        // Décodeur : tronqué, en-tête faux, couleur sous un trou.
        let ok = encode_frame(&ctx(&small()), small().frame(fr()).unwrap()).unwrap();
        assert!(decode_frame(&ok[..ok.len() - 1]).is_err());
        let mut bad = ok.clone();
        bad[0] = 3;
        assert!(decode_frame(&bad).is_err());
        let mut hole = ok.clone();
        hole[HEADER + 8 + 2] |= 0x80; // bleu sous le pixel 0 (transparent) de la ligne 1
        assert!(decode_frame(&hole).is_err());
    }
}
