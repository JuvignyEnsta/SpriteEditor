//! Commodore Plus/4, C16 et C116 (TED 7360/8360) : sprite logiciel masqué
//! sur l'écran bitmap, haute résolution et multicolore.
//!
//! Référence : `[ted]` dans `docs/hardware/verification.md` (VICE
//! `ted-draw.c` et `ted.c`, FPGATED `ted.v`, *C= Hacking* n° 12).
//!
//! ## Mémoire de l'écran bitmap du TED
//!
//! - **bitmap** de 8000 octets à l'adresse `($FF12 & $38) << 10` (bits 5–3
//!   de `$FF12`, pas de 8 Ko ; bit 2 à 0 pour lire la RAM). Les 40 × 25
//!   cellules sont rangées ligne de cellules par ligne de cellules, et
//!   chaque cellule occupe **8 octets consécutifs** (ses 8 lignes) : l'octet
//!   de la ligne `y` d'une cellule de colonne `c` est en
//!   `base + 320 × (y / 8) + 8 × c + y mod 8`. Bit 7 = pixel de gauche ;
//! - **matrice de luminance** : 1000 octets en `($FF14 & $F8) << 8` (pas de
//!   2 Ko), un par cellule ; **matrice de couleur** : 1000 octets en
//!   `+ $400`. Pour la cellule (colonne `c`, ligne `r`) : décalage
//!   `40 × r + c` ;
//! - **haute résolution** : un bit à 1 affiche teinte = quartet **haut** de
//!   l'octet de couleur, luminance = bits **2–0** de l'octet de luminance ;
//!   un bit à 0 : quartet **bas** et bits **6–4** ;
//! - **multicolore** : paires de bits (bits 7–6 = pixel de gauche) ; `00` =
//!   `$FF15`, `01` = couleur « bit à 1 » ci-dessus, `10` = couleur « bit à
//!   0 », `11` = `$FF16`.
//!
//! Une couleur TED est `luminance × 16 + teinte` ; la teinte 0 est noire à
//! toutes les luminances (le noir s'écrit teinte 0, luminance 0).
//!
//! ## Format `plus4-bitmap` (`.p4s`), une frame
//!
//! La frame est découpée en cellules de 8×8 pixels (haute résolution) ou de
//! 4×8 pixels doubles (multicolore), depuis son coin supérieur gauche ; la
//! dernière ligne de cellules est complétée par des lignes transparentes.
//! Pour `C` colonnes et `R` lignes de cellules :
//!
//! 1. **bitmap** : pour chaque ligne de cellules (de haut en bas), pour
//!    chaque cellule (de gauche à droite) : **8 octets de masque** (lignes 0
//!    à 7) puis **8 octets de données** ; `16 × C × R` octets. Masque : bit
//!    (ou paire) à 1 = pixel transparent, l'écran est conservé ; données :
//!    bits du pixel, 0 sous un pixel transparent. Affichage :
//!    `écran = (écran AND masque) OR données` ;
//! 2. **attributs** : pour chaque cellule, dans le même ordre, 4 octets
//!    `lum_and, lum_or, col_and, col_or` ; affichage :
//!    `luminance = (luminance AND lum_and) OR lum_or`, idem pour la couleur.
//!    Une cellule sans pixel opaque a `$FF, $00, $FF, $00` : ses attributs ne
//!    changent pas. Ne sont remplacés que les quartets des couleurs que la
//!    cellule emploie : les pixels conservés de l'écran qui utilisent ces
//!    quartets prennent les couleurs du sprite (*color clash*, comme sur le
//!    Spectrum), les autres gardent les leurs.
//!
//! Choix des quartets, déterministe :
//!
//! - haute résolution : 2 couleurs → « bit à 0 » (quartet bas, luminance
//!   bits 6–4) = la plus fréquente (égalité : plus petit code), « bit à 1 »
//!   = l'autre ; 1 couleur → « bit à 1 » seulement ;
//! - multicolore : un pixel de la couleur de `$FF15` (entrée 0) est codé
//!   `00`, de celle de `$FF16` (entrée 1) `11` (si les deux registres ont la
//!   même couleur, `00`) ; les couleurs propres, triées par fréquence
//!   décroissante (égalité : plus petit code), prennent `01` puis `10`.
//!
//! Taille d'une frame : `20 × C × R` octets.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Size, Transparency};
use sprite_hardware::ColorContext;
use sprite_i18n::tr;
use std::collections::BTreeMap;

/// Octets d'une cellule : 8 de masque, 8 de données, 4 d'attributs.
pub const CELL_BYTES: usize = 20;

/// Colonnes et lignes de cellules de l'écran.
pub const SCREEN_CELLS: (u32, u32) = (40, 25);

/// Mode bitmap du TED.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plus4Mode {
    /// Haute résolution 320×200, 1 bit par pixel, cellules de 8×8.
    Hires,
    /// Multicolore 160×200, 2 bits par pixel double, cellules de 4×8.
    Multicolor,
}

impl Plus4Mode {
    /// Mode d'un identifiant de mode du profil `plus4`.
    pub fn from_mode_id(id: &str) -> Option<Self> {
        match id {
            "sw-hires" => Some(Self::Hires),
            "sw-multicolor" => Some(Self::Multicolor),
            _ => None,
        }
    }

    /// Largeur d'une cellule en pixels logiques (8 ou 4).
    pub fn cell_width(self) -> u32 {
        match self {
            Self::Hires => 8,
            Self::Multicolor => 4,
        }
    }

    /// Bits par pixel logique (1 ou 2).
    pub fn bits(self) -> u32 {
        8 / self.cell_width()
    }
}

/// Nombre de cellules `(colonnes, lignes)` d'une frame de taille `size`.
pub fn cells(mode: Plus4Mode, size: Size) -> (u32, u32) {
    (
        size.width.div_ceil(mode.cell_width()),
        size.height.div_ceil(8),
    )
}

/// Taille d'une frame encodée.
pub fn encoded_len(mode: Plus4Mode, size: Size) -> usize {
    let (c, r) = cells(mode, size);
    CELL_BYTES * (c * r) as usize
}

/// Attributs d'une cellule (opérations AND/OR sur les deux matrices).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellAttr {
    /// Masque appliqué à l'octet de luminance.
    pub lum_and: u8,
    /// Bits de luminance du sprite.
    pub lum_or: u8,
    /// Masque appliqué à l'octet de couleur.
    pub col_and: u8,
    /// Quartets de teinte du sprite.
    pub col_or: u8,
}

impl CellAttr {
    /// Cellule sans pixel opaque : attributs inchangés.
    pub const KEEP: CellAttr = CellAttr {
        lum_and: 0xFF,
        lum_or: 0,
        col_and: 0xFF,
        col_or: 0,
    };

    /// Ajoute la couleur `code` dans l'emplacement « bit à 1 » (`high` :
    /// quartet haut de la couleur, luminance bits 2–0) ou « bit à 0 »
    /// (quartet bas, luminance bits 6–4).
    fn set(&mut self, high: bool, code: u32) {
        let (hue, lum) = hue_lum(code);
        if high {
            self.lum_and &= !0x07;
            self.lum_or |= lum;
            self.col_and &= !0xF0;
            self.col_or |= hue << 4;
        } else {
            self.lum_and &= !0x70;
            self.lum_or |= lum << 4;
            self.col_and &= !0x0F;
            self.col_or |= hue;
        }
    }

    /// Octets dans l'ordre du format.
    pub fn bytes(self) -> [u8; 4] {
        [self.lum_and, self.lum_or, self.col_and, self.col_or]
    }
}

/// Teinte (0–15) et luminance (0–7) d'un code ; le noir est en luminance 0.
fn hue_lum(code: u32) -> (u8, u8) {
    let hue = (code & 0x0F) as u8;
    let lum = if hue == 0 { 0 } else { ((code >> 4) & 7) as u8 };
    (hue, lum)
}

/// Code TED normalisé : la teinte 0 (noir) donne toujours `$00`.
pub fn normalize(code: u32) -> u32 {
    let code = code & 0x7F;
    if code & 0x0F == 0 { 0 } else { code }
}

/// Code matériel d'un pixel opaque, `None` s'il est transparent ou hors de
/// la frame.
fn code_at(ctx: &ColorContext, frame: &Frame, t: Transparency, p: Point) -> Option<u32> {
    if !frame.size().contains(p) || !frame.is_opaque(p, t) {
        return None;
    }
    let v = frame.pixels.get(p)?;
    ctx.codes.get(v as usize).map(|c| normalize(c.0))
}

/// Couleurs d'une cellule triées par fréquence décroissante, puis par
/// code croissant.
fn ranked(counts: BTreeMap<u32, usize>) -> Vec<u32> {
    let mut v: Vec<(u32, usize)> = counts.into_iter().collect();
    v.sort_by_key(|&(code, n)| (std::cmp::Reverse(n), code));
    v.into_iter().map(|(c, _)| c).collect()
}

/// Encode une frame au format `plus4-bitmap` (voir le module).
///
/// # Erreurs
/// Cellule de plus de 2 couleurs (haute résolution) ou de plus de 2
/// couleurs propres (multicolore), index hors palette.
pub fn encode_frame(
    mode: Plus4Mode,
    ctx: &ColorContext,
    frame: &Frame,
) -> Result<Vec<u8>, FormatError> {
    let t = ctx.mode.transparency;
    let size = frame.size();
    if let Some(p) = size.rect().points().find(|&p| {
        frame.is_opaque(p, t)
            && frame
                .pixels
                .get(p)
                .is_none_or(|v| v as usize >= ctx.codes.len())
    }) {
        return Err(FormatError::Unsupported(tr!(
            "pixel ({}, {}) : index hors palette",
            p.x,
            p.y
        )));
    }
    let shared: [Option<u32>; 2] = [
        ctx.codes.first().map(|c| normalize(c.0)),
        ctx.codes.get(1).map(|c| normalize(c.0)),
    ];
    let (cw, ch) = cells(mode, size);
    let cell_w = mode.cell_width() as i32;
    let bits = mode.bits();
    let mut bitmap = Vec::with_capacity(16 * (cw * ch) as usize);
    let mut attrs = Vec::with_capacity(4 * (cw * ch) as usize);
    for r in 0..ch as i32 {
        for c in 0..cw as i32 {
            let (x0, y0) = (c * cell_w, r * 8);
            let pixels: Vec<(Point, Option<u32>)> = (0..8)
                .flat_map(|dy| (0..cell_w).map(move |dx| Point::new(x0 + dx, y0 + dy)))
                .map(|p| (p, code_at(ctx, frame, t, p)))
                .collect();
            // Couleurs à placer dans la cellule (hors registres communs en
            // multicolore).
            let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
            for &(_, code) in &pixels {
                let Some(code) = code else { continue };
                if mode == Plus4Mode::Multicolor && shared.contains(&Some(code)) {
                    continue;
                }
                *counts.entry(code).or_default() += 1;
            }
            let order = ranked(counts);
            if order.len() > 2 {
                return Err(FormatError::Unsupported(tr!(
                    "cellule ({c}, {r}) : {} couleurs à coder, 2 au plus",
                    order.len()
                )));
            }
            let mut attr = CellAttr::KEEP;
            // Valeur de pixel de chaque couleur de la cellule.
            let value_of = |code: u32| -> u8 {
                match mode {
                    Plus4Mode::Hires => match order.as_slice() {
                        [_] => 1,
                        // 2 couleurs : la plus fréquente sur les bits à 0.
                        [bg, _] if *bg == code => 0,
                        _ => 1,
                    },
                    Plus4Mode::Multicolor => {
                        if shared[0] == Some(code) {
                            0b00
                        } else if shared[1] == Some(code) {
                            0b11
                        } else if order.first() == Some(&code) {
                            0b01
                        } else {
                            0b10
                        }
                    }
                }
            };
            match (mode, order.as_slice()) {
                (_, []) => {}
                (Plus4Mode::Hires, [only]) => attr.set(true, *only),
                (Plus4Mode::Hires, [bg, fg, ..]) => {
                    attr.set(false, *bg);
                    attr.set(true, *fg);
                }
                (Plus4Mode::Multicolor, [first]) => attr.set(true, *first),
                (Plus4Mode::Multicolor, [first, second, ..]) => {
                    attr.set(true, *first);
                    attr.set(false, *second);
                }
            }
            let mut mask = [0u8; 8];
            let mut data = [0u8; 8];
            for (dy, row) in pixels.chunks(cell_w as usize).enumerate() {
                for (dx, &(_, code)) in row.iter().enumerate() {
                    let shift = 8 - bits * (dx as u32 + 1);
                    let ones = ((1u16 << bits) - 1) as u8;
                    match code {
                        None => mask[dy] |= ones << shift,
                        Some(code) => data[dy] |= value_of(code) << shift,
                    }
                }
            }
            bitmap.extend_from_slice(&mask);
            bitmap.extend_from_slice(&data);
            attrs.extend_from_slice(&attr.bytes());
        }
    }
    bitmap.extend(attrs);
    Ok(bitmap)
}

/// Modèle de l'écran bitmap du TED (mémoire et registres), pour vérifier
/// l'encodeur par décodage et calculer l'image attendue dans `sprite-verify`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Bitmap (8000 octets, disposition du module).
    pub bitmap: Vec<u8>,
    /// Matrice de luminance (1000 octets).
    pub lum: Vec<u8>,
    /// Matrice de couleur (1000 octets).
    pub col: Vec<u8>,
    /// Registre `$FF15` (paire `00` du multicolore).
    pub ff15: u8,
    /// Registre `$FF16` (paire `11` du multicolore).
    pub ff16: u8,
}

impl Screen {
    /// Écran rempli : chaque octet du bitmap vaut `pattern[ligne mod 8]`,
    /// chaque cellule a les octets de luminance et de couleur donnés.
    pub fn filled(pattern: [u8; 8], lum: u8, col: u8, ff15: u8, ff16: u8) -> Self {
        Self {
            bitmap: (0..8000).map(|i| pattern[i % 8]).collect(),
            lum: vec![lum; 1000],
            col: vec![col; 1000],
            ff15,
            ff16,
        }
    }

    /// Applique une frame encodée de `cw × ch` cellules à la cellule
    /// (colonne `col`, ligne `row`) de l'écran, comme la routine
    /// `plus4_draw_masked`. Les cellules hors de l'écran sont ignorées.
    ///
    /// # Erreurs
    /// Données trop courtes.
    pub fn draw(
        &mut self,
        bytes: &[u8],
        cw: u32,
        ch: u32,
        col: u32,
        row: u32,
    ) -> Result<(), FormatError> {
        let n = (cw * ch) as usize;
        if bytes.len() < CELL_BYTES * n {
            return Err(FormatError::Corrupt(tr!(
                "frame Plus/4 tronquée : {} octets pour {n} cellules",
                bytes.len()
            )));
        }
        let (bitmap, attrs) = bytes.split_at(16 * n);
        for r in 0..ch {
            for c in 0..cw {
                let (sc, sr) = (col + c, row + r);
                if sc >= SCREEN_CELLS.0 || sr >= SCREEN_CELLS.1 {
                    continue;
                }
                let k = (r * cw + c) as usize;
                let cell = &bitmap[16 * k..16 * k + 16];
                let base = (320 * sr + 8 * sc) as usize;
                for y in 0..8 {
                    let b = &mut self.bitmap[base + y];
                    *b = (*b & cell[y]) | cell[8 + y];
                }
                let a = &attrs[4 * k..4 * k + 4];
                let off = (40 * sr + sc) as usize;
                self.lum[off] = (self.lum[off] & a[0]) | a[1];
                self.col[off] = (self.col[off] & a[2]) | a[3];
            }
        }
        Ok(())
    }

    /// Code TED (normalisé, voir [`normalize`]) du pixel logique `(x, y)`
    /// affiché dans `mode` (`x` < 320 en haute résolution, < 160 en
    /// multicolore ; `y` < 200).
    pub fn pixel(&self, mode: Plus4Mode, x: u32, y: u32) -> u32 {
        let cell_w = mode.cell_width();
        let (c, r) = (x / cell_w, y / 8);
        let byte = self.bitmap[(320 * r + 8 * c + y % 8) as usize];
        let bits = mode.bits();
        let shift = 8 - bits * (x % cell_w + 1);
        let v = (byte >> shift) & (((1u16 << bits) - 1) as u8);
        let off = (40 * r + c) as usize;
        let (lum, col) = (self.lum[off], self.col[off]);
        // Couleur « bit à 1 » et « bit à 0 » (VICE `ted-draw.c`, FPGATED).
        let on = u32::from(lum & 0x07) << 4 | u32::from(col >> 4);
        let off_colour = u32::from(lum & 0x70) | u32::from(col & 0x0F);
        normalize(match (mode, v) {
            (Plus4Mode::Hires, 1) => on,
            (Plus4Mode::Hires, _) => off_colour,
            (Plus4Mode::Multicolor, 0) => u32::from(self.ff15),
            (Plus4Mode::Multicolor, 1) => on,
            (Plus4Mode::Multicolor, 2) => off_colour,
            (Plus4Mode::Multicolor, _) => u32::from(self.ff16),
        })
    }
}

/// Codes `(entrée 0, entrée 1)` d'une palette multicolore : valeurs des
/// registres `$FF15` et `$FF16` (normalisées).
pub fn shared_registers(codes: &[HwColor]) -> (u8, u8) {
    let get = |i: usize| codes.get(i).map_or(0, |c| normalize(c.0) as u8);
    (get(0), get(1))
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

    fn project(mode_id: &str, size: Size) -> Project {
        let (_, mode) = find_mode("plus4", mode_id).unwrap();
        Project::new("t", "plus4", mode_id, default_palette(mode), size, 0).unwrap()
    }

    /// Index de la palette (haute résolution : rang dans les 121 couleurs ;
    /// multicolore : 2 + rang) du code `code`.
    fn index_of(p: &Project, code: u32) -> u32 {
        let skip = if p.mode == "sw-multicolor" { 2 } else { 0 };
        (p.palettes[0]
            .entries
            .iter()
            .skip(skip)
            .position(|c| c.0 == code)
            .unwrap()
            + skip) as u32
    }

    fn ctx(p: &Project) -> ColorContext {
        let (_, mode) = find_mode("plus4", &p.mode).unwrap();
        ColorContext::for_sprite(mode, p, &p.sheets[0].sprites[0])
    }

    #[test]
    fn hires_reference_vector() {
        // 8×8 : ligne 0 = rouge lum 3 ($32) sur les 4 pixels de gauche,
        // bleu lum 5 ($56) à droite ; autres lignes en bleu, sauf le pixel
        // (7, 7) transparent.
        let mut p = project("sw-hires", Size::new(8, 8));
        let (red, blue) = (index_of(&p, 0x32), index_of(&p, 0x56));
        let f = p.frame_mut(fr()).unwrap();
        for pt in Size::new(8, 8).rect().points() {
            let v = if pt.y == 0 && pt.x < 4 { red } else { blue };
            f.paint(pt, Ink::Color(v), Transparency::Mask);
        }
        f.paint(Point::new(7, 7), Ink::Erase, Transparency::Mask);
        assert!(!validate_project(&p).has_errors());
        let bytes = encode_frame(Plus4Mode::Hires, &ctx(&p), p.frame(fr()).unwrap()).unwrap();
        // Bleu majoritaire → bits à 0 ; rouge → bits à 1.
        assert_eq!(
            bytes,
            vec![
                0, 0, 0, 0, 0, 0, 0, 0x01, // masque
                0xF0, 0, 0, 0, 0, 0, 0, 0, // données
                0x88, 0x53, 0x00, 0x26, // attributs : lum (5 << 4) | 3, couleur (2 << 4) | 6
            ]
        );
    }

    #[test]
    fn hires_single_colour_cell_only_touches_the_on_nibbles() {
        let mut p = project("sw-hires", Size::new(16, 8));
        let green = index_of(&p, 0x45);
        let f = p.frame_mut(fr()).unwrap();
        for pt in Size::new(16, 8).rect().points() {
            if pt.x < 8 && (pt.x + pt.y) % 2 == 0 {
                f.paint(pt, Ink::Color(green), Transparency::Mask);
            } else {
                f.paint(pt, Ink::Erase, Transparency::Mask);
            }
        }
        let bytes = encode_frame(Plus4Mode::Hires, &ctx(&p), p.frame(fr()).unwrap()).unwrap();
        assert_eq!(bytes.len(), encoded_len(Plus4Mode::Hires, Size::new(16, 8)));
        assert_eq!(
            &bytes[..8],
            &[0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA]
        );
        assert_eq!(
            &bytes[8..16],
            &[0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55]
        );
        // Deuxième cellule entièrement transparente.
        assert_eq!(&bytes[16..24], &[0xFF; 8]);
        assert_eq!(&bytes[24..32], &[0; 8]);
        assert_eq!(&bytes[32..36], &[0xF8, 0x04, 0x0F, 0x50]);
        assert_eq!(&bytes[36..40], &CellAttr::KEEP.bytes());
    }

    #[test]
    fn multicolor_reference_vector() {
        // 4×8 : $FF15 = noir, $FF16 = blanc lum 7 ; ligne 0 = noir, blanc,
        // jaune lum 6 ($67), cyan lum 2 ($23) ; autres lignes jaune.
        let mut p = project("sw-multicolor", Size::new(4, 8));
        let (yellow, cyan) = (index_of(&p, 0x67), index_of(&p, 0x23));
        let f = p.frame_mut(fr()).unwrap();
        for pt in Size::new(4, 8).rect().points() {
            let v = match (pt.y, pt.x) {
                (0, 0) => 0,
                (0, 1) => 1,
                (0, 3) => cyan,
                _ => yellow,
            };
            f.paint(pt, Ink::Color(v), Transparency::Mask);
        }
        f.paint(Point::new(0, 7), Ink::Erase, Transparency::Mask);
        assert!(!validate_project(&p).has_errors());
        let bytes = encode_frame(Plus4Mode::Multicolor, &ctx(&p), p.frame(fr()).unwrap()).unwrap();
        assert_eq!(
            bytes,
            vec![
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0xC0, // masque : pixel (0, 7) transparent
                0b00_11_01_10,
                0x55,
                0x55,
                0x55,
                0x55,
                0x55,
                0x55,
                0x15, // données
                0x88,
                0x26,
                0x00,
                0x73, // jaune → 01, cyan → 10
            ]
        );
    }

    #[test]
    fn multicolor_entry_with_a_shared_colour_is_coded_as_the_register() {
        // Le blanc imposé (entrée 2 + …) et l'entrée 1 ($FF16 = blanc) ont le
        // même code : la paire 11 sert aux deux, aucune couleur propre.
        let mut p = project("sw-multicolor", Size::new(4, 8));
        let white = index_of(&p, 0x71);
        let f = p.frame_mut(fr()).unwrap();
        f.paint(Point::new(0, 0), Ink::Color(white), Transparency::Mask);
        f.paint(Point::new(1, 0), Ink::Color(1), Transparency::Mask);
        let bytes = encode_frame(Plus4Mode::Multicolor, &ctx(&p), p.frame(fr()).unwrap()).unwrap();
        assert_eq!(bytes[8] >> 4, 0b1111);
        assert_eq!(&bytes[16..20], &CellAttr::KEEP.bytes());
    }

    #[test]
    fn three_colours_are_refused() {
        let mut p = project("sw-hires", Size::new(8, 8));
        let f = p.frame_mut(fr()).unwrap();
        for (x, v) in [(0, 3), (1, 4), (2, 5)] {
            f.paint(Point::new(x, 0), Ink::Color(v), Transparency::Mask);
        }
        assert!(encode_frame(Plus4Mode::Hires, &ctx(&p), p.frame(fr()).unwrap()).is_err());
    }

    /// Aller-retour : l'écran modèle, après affichage, montre les couleurs du
    /// sprite sur ses pixels opaques et garde le fond ailleurs (fond choisi
    /// de couleurs que le sprite n'emploie pas, quartets non touchés).
    #[test]
    fn decoding_through_the_screen_model_gives_the_sprite_back() {
        for mode_id in ["sw-hires", "sw-multicolor"] {
            let mode = Plus4Mode::from_mode_id(mode_id).unwrap();
            let size = Size::new(4 * mode.cell_width(), 20);
            let mut p = project(mode_id, size);
            let codes: Vec<u32> = [0x12, 0x35, 0x6D, 0x0E].to_vec();
            let idx: Vec<u32> = codes.iter().map(|&c| index_of(&p, c)).collect();
            let f = p.frame_mut(fr()).unwrap();
            for pt in size.rect().points() {
                let cell = (pt.x as u32 / mode.cell_width()) as usize;
                // Deux couleurs par cellule au plus, quelques trous.
                let k = (cell + (pt.y as usize / 8)) % 3;
                let v = idx[k + usize::from((pt.x + pt.y) % 3 == 0)];
                if (pt.x * 7 + pt.y * 3) % 11 == 0 {
                    f.paint(pt, Ink::Erase, Transparency::Mask);
                } else {
                    f.paint(pt, Ink::Color(v), Transparency::Mask);
                }
            }
            assert!(
                !validate_project(&p).has_errors(),
                "{mode_id} : {:?}",
                validate_project(&p).diagnostics
            );
            let c = ctx(&p);
            let frame = p.frame(fr()).unwrap();
            let bytes = encode_frame(mode, &c, frame).unwrap();
            let (cw, ch) = cells(mode, size);
            let mut screen = Screen::filled([0xAA, 0x55, 0, 0, 0, 0, 0, 0], 0x11, 0x11, 0, 0x71);
            screen.draw(&bytes, cw, ch, 3, 2).unwrap();
            for pt in size.rect().points() {
                let got = screen.pixel(mode, 3 * mode.cell_width() + pt.x as u32, 16 + pt.y as u32);
                if frame.is_opaque(pt, Transparency::Mask) {
                    let v = frame.pixels.get(pt).unwrap();
                    assert_eq!(got, c.codes[v as usize].0, "{mode_id} {pt:?}");
                }
            }
        }
    }
}
