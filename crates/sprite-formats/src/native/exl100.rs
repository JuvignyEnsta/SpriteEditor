//! Exelvision EXL 100 : sprites logiciels masqués dans le mode graphique du
//! TMS3556 (machine `exl100`, mode `sw-graphic`).
//!
//! Références : `[exl100]` dans `docs/hardware/verification.md` (fiche
//! préliminaire du TMS3556 ; MAME 0.264 `tms3556.cpp`, `exelv.cpp` ; ROM
//! interne du TMS7020 et cartouche ExelBASIC désassemblées par MAME).
//!
//! ## Mémoire de page du mode graphique
//!
//! 250 lignes de **122 octets** à partir de l'adresse de page : 40 groupes
//! de 3 octets (plans **bleu, vert, rouge**, 8 points chacun, point de
//! gauche dans le bit 7), puis 2 octets de fin de ligne : bits 7 à 5 du
//! premier = couleur de la marge (`4 × bleu + 2 × vert + rouge`), second à 0.
//! Le point `(x, y)` a la couleur `4 b + 2 v + r` où `b`, `v`, `r` sont les
//! bits `7 − x mod 8` des octets `122 y + 3 ⌊x / 8⌋ + 0, 1, 2`.
//!
//! ## Format `exl100-bitmap` (`.exb`), une frame
//!
//! 1. **en-tête de 4 octets** : `G` = largeur en groupes de 8 points
//!    (`⌈w / 8⌉`, 1 à 40), `h` = hauteur (1 à 250), largeur `w` en points
//!    sur 2 octets, **poids fort d'abord** (ordre du TMS7000) ;
//! 2. pour chaque ligne, pour chaque groupe : **masque**, puis les octets
//!    **bleu, vert, rouge**. Masque : bit à 1 = point transparent ou hors du
//!    sprite (écran conservé) ; plans : bits de couleur, 0 sous un point
//!    transparent. Affichage : `écran = (écran AND masque) OR plan` pour
//!    chacun des trois octets du groupe.
//!
//! Taille : `4 + 4 G h` octets. Le sprite est placé à une **colonne de
//! groupe** (x multiple de 8) : la routine `exl100_draw` ne décale pas les
//! bits.

use crate::error::FormatError;
use sprite_core::{Frame, Point, Size};
use sprite_hardware::ColorContext;
use sprite_hardware::profiles::exl100::{GROUPS, LINE_BYTES, LINES, PAGE_BYTES, PLANE_BITS, WIDTH};
use sprite_i18n::tr;

/// Octets de l'en-tête d'une frame.
pub const HEADER: usize = 4;

/// Adresse de chargement des programmes d'exemple dans la RAM du TMS7020
/// (`>C500` = 50432, zone qu'ExelBASIC laisse libre et qu'emploient ses
/// exemples de `CALL POKE` et `CALL EXEC`).
pub const ORG: u16 = 0xC500;

/// Fin (exclue) de la RAM du TMS7020 : 2 Ko de `>C000` à `>C7FF`.
pub const END: u16 = 0xC800;

/// Adresse de la page graphique dans la VRAM (30 500 octets jusqu'à
/// `>7823`, sous la limite de 32 Ko).
pub const PAGE: u16 = 0x0100;

/// Largeur en groupes d'une frame large de `width` points.
pub fn groups(width: u32) -> u32 {
    width.div_ceil(8)
}

/// Taille d'une frame encodée de taille `size`.
pub fn encoded_len(size: Size) -> usize {
    HEADER + 4 * (groups(size.width) * size.height) as usize
}

/// Encode une frame au format `exl100-bitmap` (voir le module).
///
/// # Erreurs
/// Pixel opaque hors des 8 couleurs, largeur hors de 1 à 320, hauteur hors
/// de 1 à 250.
///
/// # Exemple
/// ```
/// use sprite_core::{Ink, Point, Project, Size, SpriteRef, Transparency};
/// use sprite_hardware::{find_mode, model::default_palette, ColorContext};
/// use sprite_formats::native::exl100::encode_frame;
/// let (_, mode) = find_mode("exl100", "sw-graphic").unwrap();
/// let mut p = Project::new("t", "exl100", "sw-graphic", default_palette(mode), Size::new(2, 1), 0).unwrap();
/// let fr = SpriteRef::new(0, 0).anim(0).frame(0);
/// let f = p.frame_mut(fr).unwrap();
/// f.paint(Point::new(0, 0), Ink::Color(6), Transparency::Mask); // cyan : bleu + vert
/// f.paint(Point::new(1, 0), Ink::Erase, Transparency::Mask);
/// let cc = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
/// let bytes = encode_frame(&cc, p.frame(fr).unwrap()).unwrap();
/// // G = 1, h = 1, w = 2 ; masque, bleu, vert, rouge.
/// assert_eq!(bytes, [1, 1, 0, 2, 0x7F, 0x80, 0x80, 0x00]);
/// ```
pub fn encode_frame(ctx: &ColorContext, frame: &Frame) -> Result<Vec<u8>, FormatError> {
    let t = ctx.mode.transparency;
    let size = frame.size();
    if size.width == 0 || size.width > WIDTH {
        return Err(FormatError::Unsupported(tr!(
            "largeur {} : {WIDTH} points au plus (mode graphique de l'EXL 100)",
            size.width
        )));
    }
    if size.height == 0 || size.height > LINES {
        return Err(FormatError::Unsupported(tr!(
            "hauteur {} : le mode graphique de l'EXL 100 compte {LINES} lignes",
            size.height
        )));
    }
    let g = groups(size.width) as usize;
    let mut out = Vec::with_capacity(encoded_len(size));
    out.push(g as u8);
    out.push(size.height as u8);
    out.extend_from_slice(&(size.width as u16).to_be_bytes());
    for y in 0..size.height as i32 {
        let mut row = vec![[0xFFu8, 0, 0, 0]; g];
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
                        "pixel ({}, {}) : couleur hors des 8 couleurs de l'EXL 100",
                        p.x,
                        p.y
                    ))
                })?;
            let (grp, bit) = ((x / 8) as usize, 7 - (x % 8) as u32);
            row[grp][0] &= !(1 << bit);
            for (k, plane_bit) in PLANE_BITS.iter().enumerate() {
                if code & plane_bit != 0 {
                    row[grp][k + 1] |= 1 << bit;
                }
            }
        }
        for quad in row {
            out.extend_from_slice(&quad);
        }
    }
    Ok(out)
}

/// Frame relue : taille et code de couleur de chaque point (`None` =
/// transparent), ligne par ligne.
pub type DecodedFrame = (Size, Vec<Option<u8>>);

/// Relit une frame `exl100-bitmap` (décodeur inverse de [`encode_frame`]).
///
/// # Erreurs
/// Données tronquées, en-tête incohérent (`G ≠ ⌈w / 8⌉`, dimension nulle),
/// bit de plan à 1 sous un point transparent.
pub fn decode_frame(bytes: &[u8]) -> Result<DecodedFrame, FormatError> {
    let corrupt = |why: String| FormatError::Corrupt(tr!("frame EXL 100 incohérente : {why}"));
    let head = bytes
        .get(..HEADER)
        .ok_or_else(|| corrupt(tr!("en-tête tronqué")))?;
    let (g, h) = (usize::from(head[0]), u32::from(head[1]));
    let width = u32::from(u16::from_be_bytes([head[2], head[3]]));
    if width == 0 || h == 0 || groups(width) as usize != g {
        return Err(corrupt(tr!("largeur {width}, {g} groupes, hauteur {h}")));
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
        for x in 0..width as usize {
            let quad = &bytes[HEADER + 4 * (g * y + x / 8)..][..4];
            let bit = 7 - (x % 8);
            let at = |k: usize| quad[k] >> bit & 1;
            let code = at(1) << 2 | at(2) << 1 | at(3);
            if at(0) == 1 {
                if code != 0 {
                    return Err(corrupt(tr!("couleur sous le point transparent ({x}, {y})")));
                }
                pixels.push(None);
            } else {
                pixels.push(Some(code));
            }
        }
    }
    Ok((size, pixels))
}

/// Colonne de marge à gauche et à droite de l'image capturée par MAME
/// 0.264 (`LEFT_BORDER`, `RIGHT_BORDER` de `tms3556.h`).
pub const BORDER_X: u32 = 8;

/// Lignes de marge en haut et en bas de l'image capturée par MAME 0.264.
pub const BORDER_Y: u32 = 1;

/// Largeur de l'image capturée par MAME (336).
pub const IMAGE_WIDTH: u32 = WIDTH + 2 * BORDER_X;

/// Hauteur de l'image capturée par MAME (252).
pub const IMAGE_HEIGHT: u32 = LINES + 2 * BORDER_Y;

/// Modèle de la page graphique (30 500 octets) et du registre de marge
/// CM4, pour vérifier l'encodeur et calculer l'image attendue dans
/// `sprite-verify`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Mémoire de page (250 lignes de 122 octets).
    pub page: Vec<u8>,
    /// Couleur de marge du registre CM4 (0 à 7).
    pub border: u8,
}

impl Screen {
    /// Page dont le groupe `g` de la ligne `y` est uni de la couleur
    /// `colour(g, y)` (0 à 7) et dont toutes les marges valent `border`.
    pub fn filled(border: u8, colour: impl Fn(u32, u32) -> u8) -> Self {
        let mut page = vec![0u8; PAGE_BYTES as usize];
        for y in 0..LINES {
            let line = &mut page[(y * LINE_BYTES) as usize..][..LINE_BYTES as usize];
            for g in 0..GROUPS {
                let c = u32::from(colour(g, y) & 7);
                for (k, bit) in PLANE_BITS.iter().enumerate() {
                    line[(3 * g) as usize + k] = if c & bit != 0 { 0xFF } else { 0 };
                }
            }
            line[(3 * GROUPS) as usize] = (border & 7) << 5;
        }
        Self {
            page,
            border: border & 7,
        }
    }

    /// Applique une frame encodée à la colonne de groupe `col` et à la ligne
    /// `y`, comme la routine `exl100_draw` : rien n'est dessiné (résultat
    /// `false`) si `col + G > 40` ou `y + h > 250`.
    ///
    /// # Erreurs
    /// Données tronquées.
    pub fn draw(&mut self, bytes: &[u8], col: u32, y: u32) -> Result<bool, FormatError> {
        let corrupt = || FormatError::Corrupt(tr!("frame EXL 100 tronquée"));
        let head = bytes.get(..HEADER).ok_or_else(corrupt)?;
        let (g, h) = (u32::from(head[0]), u32::from(head[1]));
        if h == 0 {
            return Ok(true);
        }
        if col + g > GROUPS || y + h > LINES {
            return Ok(false);
        }
        for row in 0..h {
            for k in 0..g {
                let src = HEADER + 4 * (g * row + k) as usize;
                let quad = bytes.get(src..src + 4).ok_or_else(corrupt)?;
                let dst = ((y + row) * LINE_BYTES + 3 * (col + k)) as usize;
                for p in 0..3 {
                    self.page[dst + p] = self.page[dst + p] & quad[0] | quad[p + 1];
                }
            }
        }
        Ok(true)
    }

    /// Code de couleur du point `(x, y)` de la page.
    pub fn colour(&self, x: u32, y: u32) -> u8 {
        let at = (y * LINE_BYTES + 3 * (x / 8)) as usize;
        let bit = 7 - x % 8;
        let b = |k: usize| self.page[at + k] >> bit & 1;
        b(0) << 2 | b(1) << 1 | b(2)
    }

    /// Couleur de la marge de fin de la ligne `y`.
    fn trailer(&self, y: u32) -> u8 {
        self.page[(y * LINE_BYTES + 3 * GROUPS) as usize] >> 5 & 7
    }

    /// Image de 336 × 252 codes de couleur selon le modèle de MAME 0.264
    /// (`tms3556_device::draw_line_bitmap`) : marges de 8 colonnes et d'une
    /// ligne ; la marge de la ligne 0 et de la marge haute est la couleur de
    /// CM4, celle de la ligne `y > 0` la couleur de fin de la ligne `y − 1`,
    /// la marge basse celle de la ligne 249. (Dans la capture de MAME 0.264, les
    /// 168 premiers points de chaque ligne sont en outre décalés d'une
    /// colonne vers la droite par un défaut de recopie des lignes ;
    /// `sprite-verify` en tient compte.)
    pub fn image(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity((IMAGE_WIDTH * IMAGE_HEIGHT) as usize);
        for iy in 0..IMAGE_HEIGHT {
            let margin = match iy {
                0 | 1 => self.border,
                _ => self.trailer(iy - 2),
            };
            if iy == 0 || iy == IMAGE_HEIGHT - 1 {
                out.extend(std::iter::repeat_n(margin, IMAGE_WIDTH as usize));
                continue;
            }
            let y = iy - 1;
            out.extend(std::iter::repeat_n(margin, BORDER_X as usize));
            out.extend((0..WIDTH).map(|x| self.colour(x, y)));
            out.extend(std::iter::repeat_n(margin, BORDER_X as usize));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filled_screen_and_draw() {
        let mut s = Screen::filled(0, |g, _| (g % 8) as u8);
        assert_eq!(s.colour(0, 0), 0);
        assert_eq!(s.colour(8, 0), 1);
        assert_eq!(s.colour(8 * 6, 3), 6);
        // Frame 1 groupe × 1 ligne : point 0 blanc, point 1 transparent,
        // autres noirs.
        let f = [1, 1, 0, 8, 0x40, 0x80, 0x80, 0x80];
        assert!(s.draw(&f, 6, 3).unwrap());
        assert_eq!(s.colour(48, 3), 7);
        assert_eq!(s.colour(49, 3), 6);
        assert_eq!(s.colour(50, 3), 0);
        assert!(!s.draw(&f, 40, 0).unwrap());
        assert!(!s.draw(&f, 0, 250).unwrap());
        assert!(s.draw(&f, 39, 249).unwrap());
    }

    #[test]
    fn image_has_mame_margins() {
        let s = Screen::filled(4, |_, _| 2);
        let img = s.image();
        assert_eq!(img.len(), 336 * 252);
        assert_eq!(img[0], 4);
        assert_eq!(img[336 + 7], 4);
        assert_eq!(img[336 + 8], 2);
        assert_eq!(img[336 * 251 + 335], 4);
    }

    /// Vecteur de la figure du manuel (`exl100-ligne.tex`) : les 8
    /// couleurs dans un groupe donnent les plans `0F 33 55`.
    #[test]
    fn eight_colours_in_one_group() {
        use sprite_core::{Ink, Project, SpriteRef, Transparency};
        use sprite_hardware::{find_mode, model::default_palette};
        let (_, mode) = find_mode("exl100", "sw-graphic").unwrap();
        let mut p = Project::new(
            "t",
            "exl100",
            "sw-graphic",
            default_palette(mode),
            Size::new(8, 1),
            0,
        )
        .unwrap();
        let fr = SpriteRef::new(0, 0).anim(0).frame(0);
        for x in 0..8 {
            p.frame_mut(fr).unwrap().paint(
                Point::new(x, 0),
                Ink::Color(x as u32),
                Transparency::Mask,
            );
        }
        let cc = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let bytes = encode_frame(&cc, p.frame(fr).unwrap()).unwrap();
        assert_eq!(bytes, [1, 1, 0, 8, 0x00, 0x0F, 0x33, 0x55]);
        let mut s = Screen::filled(0, |_, _| 0);
        assert!(s.draw(&bytes, 0, 0).unwrap());
        assert_eq!(&s.page[..3], &[0x0F, 0x33, 0x55]);
        assert_eq!(
            (0..8).map(|x| s.colour(x, 0)).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5, 6, 7]
        );
    }

    #[test]
    fn decode_rejects_inconsistent_frames() {
        assert!(decode_frame(&[1, 1, 0, 9, 0, 0, 0, 0]).is_err());
        assert!(decode_frame(&[1, 1, 0, 8, 0x80, 0x80, 0, 0]).is_err());
        let (size, px) = decode_frame(&[1, 1, 0, 2, 0x7F, 0x80, 0x80, 0]).unwrap();
        assert_eq!(size, Size::new(2, 1));
        assert_eq!(px, vec![Some(6), None]);
    }
}
