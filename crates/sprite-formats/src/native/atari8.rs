//! Atari 600XL et 800XL : joueurs du *Player/Missile Graphics* et sprites
//! logiciels masqués sur les écrans bitmap d'ANTIC (machine `atari-xl`).
//!
//! Références : `[atari8]` dans `docs/hardware/verification.md` (*Altirra
//! Hardware Reference Manual*, édition du 2026-01-02, ch. 4 et 6 ; MAME 0.264
//! `antic.cpp`, `gtia.cpp`, `atari400.cpp` ; *Mapping the Atari*).
//!
//! ## Format `atari-player` (`.apm`), une frame
//!
//! - joueur (`hw-player`) : **1 octet de hauteur** `h` (1 à 240), puis `h`
//!   octets, un par ligne de haut en bas ; bit 7 = pixel de **gauche**,
//!   bit à 1 = pixel de la couleur du joueur (index 1), 0 = transparent
//!   (index 0). C'est l'octet que lit ANTIC dans la zone du joueur ;
//! - paire multicolore (`hw-multicolor`) : **deux frames de joueur** à la
//!   suite (`1 + h` octets chacune) : la première pour le joueur **pair**
//!   (bit à 1 pour les index 1 et 3), la seconde pour le joueur **impair**
//!   (index 2 et 3). Superposées avec le bit 5 de `PRIOR`, les zones communes
//!   prennent le OU des deux couleurs.
//!
//! Mémoire des joueurs ([`pm_area`]) : `PMBASE × 256` + `$400 + $100 × n`
//! (simple ligne, octet `k` sur la ligne de balayage `k`) ou `$200 + $80 ×
//! n` (double ligne, octet `k` sur les lignes `2k` et `2k + 1`) ; missiles
//! (cinquième joueur) en `+$300` ou `+$180`. Le cinquième joueur reprend
//! l'octet d'un joueur tel quel : bits 7–6 = missile 3, placé le plus à
//! gauche (`HPOSM3 = x`, `HPOSM2 = x + 2`, `HPOSM1 = x + 4`, `HPOSM0 = x +
//! 6`).
//!
//! ## Format `atari-bitmap` (`.a8b`), une frame
//!
//! Écran de 40 octets par ligne, pixel de gauche dans les bits de **poids
//! fort** : ANTIC D et E, 4 pixels de 2 bits par octet (pixel `x` dans les
//! bits `7 − 2·(x mod 4)` et `6 − 2·(x mod 4)`) ; ANTIC F, 8 pixels de 1 bit
//! (pixel `x` dans le bit `7 − x mod 8`). Un sprite placé en `x` commence au
//! pixel `s = x mod P` de son premier octet (`P` = pixels par octet) :
//! chaque frame porte ses **`P` décalages précalculés**.
//!
//! 1. **en-tête de `1 + 3P` octets** : hauteur `h` (1 octet), puis pour `s`
//!    = 0 à `P − 1` : largeur en octets `L_s = ⌈(w + s) / P⌉` et décalage du
//!    bloc depuis le début de la frame (2 octets, poids faible d'abord) ;
//! 2. **`P` blocs** : pour chaque ligne, `L_s` octets de **masque** puis
//!    `L_s` octets de **données**. Masque : bits à 1 = pixel transparent ou
//!    hors du sprite (écran conservé), à 0 = pixel du sprite ; données :
//!    valeur du pixel, 0 sous un pixel transparent. Affichage :
//!    `écran = (écran AND masque) OR données`.
//!
//! Taille : `1 + 3P + 2h·ΣL_s` octets, au plus 65 535 (adressage du 6502).
//! Aucune couleur n'est écrite : les registres sont communs à l'écran.
//!
//! ## Exécutable `.xex`
//!
//! Fichier binaire de l'Atari DOS 2 : `$FF $FF`, puis des segments (adresse
//! de début, adresse de fin incluse, poids faible d'abord, octets) ; un
//! segment qui couvre `RUNAD` (`$02E0`) donne l'adresse de lancement.
//! [`xex_segments`] le relit.

use crate::error::FormatError;
use sprite_core::{Frame, Point, Size, Transparency};
use sprite_hardware::ColorContext;
use sprite_i18n::tr;

/// Octets par ligne des écrans bitmap (champ de jeu normal).
pub const BYTES_PER_LINE: u32 = 40;

/// Hauteur maximale d'un joueur (lignes de balayage 8 à 247).
pub const PLAYER_LINES: u32 = sprite_hardware::profiles::atari8::PLAYER_LINES;

/// Adresse de `RUNAD`, lue par le chargeur à la fin du fichier `.xex`.
pub const RUNAD: u16 = 0x02E0;

/// Géométrie d'un écran bitmap d'ANTIC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bitmap {
    /// Pixels par octet (4 ou 8).
    pub ppb: u32,
    /// Largeur en pixels (160 ou 320).
    pub width: u32,
    /// Lignes de l'écran (96 ou 192).
    pub lines: u32,
    /// Instruction ANTIC du mode (`$0D`, `$0E`, `$0F`).
    pub antic: u8,
}

impl Bitmap {
    /// Géométrie du mode `mode_id` (`sw-gr7`, `sw-gr15`, `sw-gr8`).
    pub fn of_mode(mode_id: &str) -> Option<Self> {
        sprite_hardware::profiles::atari8::bitmap_of(mode_id).map(|(ppb, width, lines, antic)| {
            Self {
                ppb,
                width,
                lines,
                antic,
            }
        })
    }

    /// Bits par pixel (2 ou 1).
    pub fn bpp(self) -> u32 {
        8 / self.ppb
    }

    /// Lignes de balayage par ligne de l'écran (2 en ANTIC D, sinon 1).
    pub fn scanlines_per_line(self) -> u32 {
        192 / self.lines
    }

    /// Octets de l'écran.
    pub fn screen_bytes(self) -> u32 {
        BYTES_PER_LINE * self.lines
    }

    /// Largeur en octets du bloc du décalage `shift` d'une frame large de
    /// `width` pixels.
    pub fn block_width(self, width: u32, shift: u32) -> u32 {
        (width + shift).div_ceil(self.ppb)
    }

    /// Octets de l'en-tête d'une frame.
    pub fn header_len(self) -> usize {
        1 + 3 * self.ppb as usize
    }

    /// Taille d'une frame encodée de taille `size`.
    pub fn encoded_len(self, size: Size) -> usize {
        self.header_len()
            + (0..self.ppb)
                .map(|s| 2 * (size.height * self.block_width(size.width, s)) as usize)
                .sum::<usize>()
    }

    /// Bit de poids faible du pixel `pos` (0 à `ppb − 1`) dans son octet.
    fn shift_of(self, pos: u32) -> u32 {
        self.bpp() * (self.ppb - 1 - pos % self.ppb)
    }
}

/// Valeur d'un pixel opaque, `None` s'il est transparent.
fn value_at(frame: &Frame, t: Transparency, p: Point) -> Option<u32> {
    if !frame.is_opaque(p, t) {
        return None;
    }
    frame.pixels.get(p)
}

/// Vérifie qu'aucun pixel opaque n'a de valeur `> max` ni hors de la
/// palette.
fn check_values(ctx: &ColorContext, frame: &Frame, max: u32) -> Result<(), FormatError> {
    let t = ctx.mode.transparency;
    if let Some(p) = frame.size().rect().points().find(|&p| {
        frame.is_opaque(p, t)
            && frame
                .pixels
                .get(p)
                .is_none_or(|v| v > max || v as usize >= ctx.codes.len())
    }) {
        return Err(FormatError::Unsupported(tr!(
            "pixel ({}, {}) : valeur hors des {} couleurs du mode",
            p.x,
            p.y,
            max + 1
        )));
    }
    Ok(())
}

/// Vérifie la taille d'un joueur (8 pixels de large, 1 à 240 lignes).
fn check_player_size(size: Size) -> Result<(), FormatError> {
    if size.width != 8 || size.height == 0 || size.height > PLAYER_LINES {
        return Err(FormatError::Unsupported(tr!(
            "frame {}×{} : un joueur fait 8 pixels de large et 1 à {PLAYER_LINES} lignes",
            size.width,
            size.height
        )));
    }
    Ok(())
}

/// Octets d'un joueur : bit 7 = pixel de gauche, à 1 si `on(valeur)`.
fn player_bytes(frame: &Frame, t: Transparency, on: impl Fn(u32) -> bool) -> Vec<u8> {
    let size = frame.size();
    let mut out = Vec::with_capacity(1 + size.height as usize);
    out.push(size.height as u8);
    for y in 0..size.height as i32 {
        let mut b = 0u8;
        for x in 0..8 {
            if value_at(frame, t, Point::new(x, y)).is_some_and(&on) {
                b |= 0x80 >> x;
            }
        }
        out.push(b);
    }
    out
}

/// Encode une frame de joueur (`hw-player`) au format `atari-player`.
///
/// # Erreurs
/// Largeur différente de 8, hauteur hors de 1 à 240, valeur de pixel
/// au-delà de l'index 1.
pub fn encode_player(ctx: &ColorContext, frame: &Frame) -> Result<Vec<u8>, FormatError> {
    check_player_size(frame.size())?;
    check_values(ctx, frame, 1)?;
    Ok(player_bytes(frame, ctx.mode.transparency, |v| v == 1))
}

/// Encode une frame de paire multicolore (`hw-multicolor`) : frame du
/// joueur pair (index 1 et 3) puis frame du joueur impair (index 2 et 3).
///
/// # Erreurs
/// Largeur différente de 8, hauteur hors de 1 à 240, valeur de pixel
/// au-delà de l'index 3.
pub fn encode_pair(ctx: &ColorContext, frame: &Frame) -> Result<Vec<u8>, FormatError> {
    check_player_size(frame.size())?;
    check_values(ctx, frame, 3)?;
    let t = ctx.mode.transparency;
    let mut out = player_bytes(frame, t, |v| v & 1 == 1);
    out.extend(player_bytes(frame, t, |v| v & 2 == 2));
    Ok(out)
}

/// Relit une frame `atari-player` (un joueur) : hauteur et octets.
///
/// # Erreurs
/// Données vides, hauteur nulle ou tronquées.
pub fn decode_player(bytes: &[u8]) -> Result<(u32, &[u8]), FormatError> {
    let h = usize::from(*bytes.first().ok_or_else(corrupt)?);
    if h == 0 {
        return Err(corrupt());
    }
    let rows = bytes.get(1..1 + h).ok_or_else(corrupt)?;
    Ok((h as u32, rows))
}

fn corrupt() -> FormatError {
    FormatError::Corrupt(tr!("frame Atari tronquée ou incohérente"))
}

/// Encode une frame au format `atari-bitmap` pour l'écran `bitmap`.
///
/// # Erreurs
/// Valeur de pixel hors des couleurs du mode, hauteur hors de 1 à
/// `bitmap.lines`, largeur au-delà de l'écran, frame encodée de plus de
/// 65 535 octets.
pub fn encode_bitmap(
    ctx: &ColorContext,
    frame: &Frame,
    bitmap: Bitmap,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    check_values(ctx, frame, (1 << bitmap.bpp()) - 1)?;
    if size.height == 0
        || size.height > bitmap.lines
        || size.width == 0
        || size.width > bitmap.width
    {
        return Err(FormatError::Unsupported(tr!(
            "frame {}×{} : l'écran fait {}×{} pixels",
            size.width,
            size.height,
            bitmap.width,
            bitmap.lines
        )));
    }
    let len = bitmap.encoded_len(size);
    if len > usize::from(u16::MAX) {
        return Err(FormatError::Unsupported(tr!(
            "frame {}×{} : {len} octets avec ses {} décalages, plus que les 65 535 adressables par le 6502",
            size.width,
            size.height,
            bitmap.ppb
        )));
    }
    let t = ctx.mode.transparency;
    let pixel_mask = (1u8 << bitmap.bpp()) - 1;
    let mut out = vec![0u8; bitmap.header_len()];
    out[0] = size.height as u8;
    for s in 0..bitmap.ppb {
        let lw = bitmap.block_width(size.width, s) as usize;
        let offset = out.len() as u16;
        let h = 1 + 3 * s as usize;
        out[h] = lw as u8;
        out[h + 1..h + 3].copy_from_slice(&offset.to_le_bytes());
        for y in 0..size.height as i32 {
            let mut mask = vec![0xFFu8; lw];
            let mut data = vec![0u8; lw];
            for x in 0..size.width as i32 {
                let Some(v) = value_at(frame, t, Point::new(x, y)) else {
                    continue;
                };
                let pos = x as u32 + s;
                let (byte, shift) = ((pos / bitmap.ppb) as usize, bitmap.shift_of(pos));
                mask[byte] &= !(pixel_mask << shift);
                data[byte] |= (v as u8 & pixel_mask) << shift;
            }
            out.extend(mask);
            out.extend(data);
        }
    }
    Ok(out)
}

/// Modèle d'un écran bitmap (40 octets par ligne), pour vérifier
/// l'encodeur et calculer l'image attendue dans `sprite-verify`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Géométrie.
    pub bitmap: Bitmap,
    /// Octets de l'écran, ligne par ligne.
    pub bytes: Vec<u8>,
}

impl Screen {
    /// Écran rempli : l'octet `i` vaut `pattern[i mod 2]`, comme le
    /// remplissage du programme d'exemple.
    pub fn filled(bitmap: Bitmap, pattern: [u8; 2]) -> Self {
        let bytes = (0..bitmap.screen_bytes())
            .map(|i| pattern[(i % 2) as usize])
            .collect();
        Self { bitmap, bytes }
    }

    /// Applique une frame encodée à la position `(x, y)` en pixels, comme la
    /// routine `atari_draw` : rien n'est dessiné (résultat `false`) si la
    /// frame dépasse la ligne (`x / P + L_s > 40`) ou l'écran (`y + h >
    /// lignes`).
    ///
    /// # Erreurs
    /// Données tronquées ou en-tête incohérent.
    pub fn draw(&mut self, bytes: &[u8], x: u32, y: u32) -> Result<bool, FormatError> {
        let b = self.bitmap;
        let h = u32::from(*bytes.first().ok_or_else(corrupt)?);
        let s = x % b.ppb;
        let e = bytes
            .get(1 + 3 * s as usize..4 + 3 * s as usize)
            .ok_or_else(corrupt)?;
        let lw = u32::from(e[0]);
        let offset = usize::from(u16::from_le_bytes([e[1], e[2]]));
        if h == 0 {
            return Ok(true);
        }
        if y + h > b.lines || x / b.ppb + lw > BYTES_PER_LINE {
            return Ok(false);
        }
        let block = bytes
            .get(offset..offset + 2 * (lw * h) as usize)
            .ok_or_else(corrupt)?;
        for row in 0..h {
            for k in 0..lw {
                let m = block[(2 * row * lw + k) as usize];
                let d = block[(2 * row * lw + lw + k) as usize];
                let at = ((y + row) * BYTES_PER_LINE + x / b.ppb + k) as usize;
                self.bytes[at] = (self.bytes[at] & m) | d;
            }
        }
        Ok(true)
    }

    /// Valeur du pixel `(x, y)` (index de palette).
    pub fn value(&self, x: u32, y: u32) -> u8 {
        let b = self.bitmap;
        let byte = self.bytes[(y * BYTES_PER_LINE + x / b.ppb) as usize];
        (byte >> b.shift_of(x)) & ((1 << b.bpp()) - 1)
    }
}

/// Organisation mémoire des programmes d'exemple (option `memoire`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    /// 16 Ko (600XL de base) : programme et données en `$0800`–`$17FF`,
    /// joueurs en `$1800`, liste d'affichage en `$2100`, écran en
    /// `$21F0`–`$3FEF`. Écrase la zone d'un DOS : chargeur sans DOS.
    K16,
    /// 64 Ko (800XL, 600XL étendu) : programme et données en
    /// `$2000`–`$77FF` (au-dessus d'un DOS 2), joueurs en `$7800`, liste
    /// d'affichage en `$8100`, écran en `$81F0`–`$9FEF` (sous le BASIC en
    /// ROM).
    K64,
}

impl Memory {
    /// Option `memoire` : `16` ou `64`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "16" => Some(Self::K16),
            "64" => Some(Self::K64),
            _ => None,
        }
    }

    /// Adresse de chargement du programme.
    pub fn code(self) -> u16 {
        match self {
            Self::K16 => 0x0800,
            Self::K64 => 0x2000,
        }
    }

    /// Fin (exclue) de la zone du programme et de ses données.
    pub fn code_end(self) -> u16 {
        self.pm_base()
    }

    /// Début de la mémoire des joueurs (aligné sur 2 Ko).
    pub fn pm_base(self) -> u16 {
        match self {
            Self::K16 => 0x1800,
            Self::K64 => 0x7800,
        }
    }

    /// Adresse de la liste d'affichage.
    pub fn dlist(self) -> u16 {
        match self {
            Self::K16 => 0x2100,
            Self::K64 => 0x8100,
        }
    }

    /// Adresse de l'écran : 90 lignes de 40 octets avant une frontière de
    /// 4 Ko (`$3000`, `$9000`), où la liste d'affichage recharge
    /// l'adresse (ANTIC ne franchit pas une frontière de 4 Ko).
    pub fn screen(self) -> u16 {
        match self {
            Self::K16 => 0x21F0,
            Self::K64 => 0x81F0,
        }
    }
}

/// Liste d'affichage d'un écran bitmap à `screen` : 3 × 8 lignes vides,
/// `lines` instructions `antic` (la première et celle qui commence sur une
/// frontière de 4 Ko avec chargement d'adresse, `LMS`), puis saut avec
/// attente de la synchronisation verticale (`JVB`) vers `dlist`.
///
/// ```
/// use sprite_formats::native::atari8::display_list;
/// let dl = display_list(0x0E, 192, 0x21F0, 0x2100);
/// assert_eq!(&dl[..6], &[0x70, 0x70, 0x70, 0x4E, 0xF0, 0x21]);
/// assert_eq!(&dl[dl.len() - 3..], &[0x41, 0x00, 0x21]);
/// assert_eq!(dl.len(), 3 + 192 + 2 * 2 + 3);
/// ```
pub fn display_list(antic: u8, lines: u32, screen: u16, dlist: u16) -> Vec<u8> {
    let mut dl = vec![0x70, 0x70, 0x70];
    for i in 0..lines {
        let addr = u32::from(screen) + BYTES_PER_LINE * i;
        if i == 0 || addr.is_multiple_of(0x1000) {
            dl.extend([0x40 | antic, addr as u8, (addr >> 8) as u8]);
        } else {
            dl.push(antic);
        }
    }
    dl.extend([0x41, dlist as u8, (dlist >> 8) as u8]);
    dl
}

/// Objet du *Player/Missile Graphics*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PmObject {
    /// Joueur 0 à 3.
    Player(u8),
    /// Les quatre missiles réunis en cinquième joueur (bit 4 de `PRIOR`).
    Fifth,
}

/// Adresse de la zone de `object` pour `PMBASE × 256` = `base`, en
/// résolution double ligne si `double_line` (voir le module).
///
/// ```
/// use sprite_formats::native::atari8::{PmObject, pm_area};
/// assert_eq!(pm_area(0x1800, false, PmObject::Player(2)), 0x1E00);
/// assert_eq!(pm_area(0x1800, true, PmObject::Player(2)), 0x1B00);
/// assert_eq!(pm_area(0x1800, false, PmObject::Fifth), 0x1B00);
/// assert_eq!(pm_area(0x1800, true, PmObject::Fifth), 0x1980);
/// ```
pub fn pm_area(base: u16, double_line: bool, object: PmObject) -> u16 {
    let (missiles, player0, step) = if double_line {
        (0x180, 0x200, 0x80)
    } else {
        (0x300, 0x400, 0x100)
    };
    match object {
        PmObject::Player(n) => base + player0 + step * u16::from(n & 3),
        PmObject::Fifth => base + missiles,
    }
}

/// Segment d'un fichier `.xex` : adresse de début et octets chargés.
pub type XexSegment = (u16, Vec<u8>);

/// Segments d'un fichier `.xex` (adresse de début, octets) et adresse de
/// lancement (`RUNAD`) s'il y en a une.
///
/// # Erreurs
/// En-tête `$FFFF` absent, segment tronqué ou de fin avant son début.
pub fn xex_segments(bytes: &[u8]) -> Result<(Vec<XexSegment>, Option<u16>), FormatError> {
    let bad = || FormatError::Corrupt(tr!("fichier .xex tronqué ou incohérent"));
    let word = |i: usize| -> Result<u16, FormatError> {
        Ok(u16::from_le_bytes([
            *bytes.get(i).ok_or_else(bad)?,
            *bytes.get(i + 1).ok_or_else(bad)?,
        ]))
    };
    if word(0)? != 0xFFFF {
        return Err(bad());
    }
    let mut i = 2;
    let mut out = Vec::new();
    let mut run = None;
    while i < bytes.len() {
        let mut start = word(i)?;
        if start == 0xFFFF {
            i += 2;
            start = word(i)?;
        }
        let end = word(i + 2)?;
        if end < start {
            return Err(bad());
        }
        let n = usize::from(end - start) + 1;
        let data = bytes.get(i + 4..i + 4 + n).ok_or_else(bad)?.to_vec();
        if start <= RUNAD && RUNAD < end {
            let k = usize::from(RUNAD - start);
            run = Some(u16::from_le_bytes([data[k], data[k + 1]]));
        }
        out.push((start, data));
        i += 4 + n;
    }
    Ok((out, run))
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
        let (_, mode) = find_mode("atari-xl", mode_id).unwrap();
        Project::new("t", "atari-xl", mode_id, default_palette(mode), size, 0).unwrap()
    }

    fn ctx(p: &Project) -> ColorContext {
        let (_, mode) = find_mode("atari-xl", &p.mode).unwrap();
        ColorContext::for_sprite(mode, p, &p.sheets[0].sprites[0])
    }

    fn paint(p: &mut Project, f: impl Fn(i32, i32) -> Option<u32>) {
        let (_, mode) = find_mode("atari-xl", &p.mode).unwrap();
        let t = mode.transparency;
        let size = p.sheets[0].sprites[0].size;
        let fm = p.frame_mut(fr()).unwrap();
        for pt in size.rect().points() {
            fm.paint(pt, f(pt.x, pt.y).map_or(Ink::Erase, Ink::Color), t);
        }
    }

    #[test]
    fn player_reference_vector() {
        let mut p = project("hw-player", Size::new(8, 3));
        paint(&mut p, |x, y| match y {
            0 => Some(1),
            1 => Some(u32::from(x == 0 || x == 7)),
            _ => Some(u32::from(x == 2)),
        });
        assert!(!validate_project(&p).has_errors());
        let bytes = encode_player(&ctx(&p), p.frame(fr()).unwrap()).unwrap();
        assert_eq!(bytes, vec![3, 0xFF, 0x81, 0x20]);
        let (h, rows) = decode_player(&bytes).unwrap();
        assert_eq!((h, rows), (3, &[0xFF, 0x81, 0x20][..]));
    }

    #[test]
    fn pair_reference_vector() {
        let mut p = project("hw-multicolor", Size::new(8, 2));
        // Ligne 0 : 0 1 2 3 3 2 1 0 ; ligne 1 : 3 partout.
        paint(&mut p, |x, y| {
            Some(if y == 1 {
                3
            } else {
                [0, 1, 2, 3, 3, 2, 1, 0][x as usize]
            })
        });
        assert!(!validate_project(&p).has_errors());
        let bytes = encode_pair(&ctx(&p), p.frame(fr()).unwrap()).unwrap();
        // Joueur pair : index 1 et 3 ; impair : 2 et 3.
        assert_eq!(bytes, vec![2, 0b0101_1010, 0xFF, 2, 0b0011_1100, 0xFF]);
    }

    #[test]
    fn players_refuse_bad_sizes_and_values() {
        let p = project("hw-player", Size::new(8, 4));
        let mut f = p.frame(fr()).unwrap().clone();
        f.pixels.set(Point::new(0, 0), 2);
        assert!(encode_player(&ctx(&p), &f).is_err());
        let wide = Frame::new(Size::new(16, 4), 0).unwrap();
        assert!(encode_player(&ctx(&p), &wide).is_err());
        let tall = Frame::new(Size::new(8, 241), 0).unwrap();
        assert!(encode_player(&ctx(&p), &tall).is_err());
        assert!(decode_player(&[3, 1, 2]).is_err());
        assert!(decode_player(&[0]).is_err());
    }

    /// 3×2 en ANTIC E : ligne 0 = 1, 2, 3 ; ligne 1 = 0, transparent, 3.
    #[test]
    fn bitmap_reference_vector() {
        let mut p = project("sw-gr15", Size::new(3, 2));
        paint(&mut p, |x, y| match (x, y) {
            (1, 1) => None,
            (0, 1) => Some(0),
            (_, 1) => Some(3),
            _ => Some(x as u32 + 1),
        });
        assert!(!validate_project(&p).has_errors());
        let b = Bitmap::of_mode("sw-gr15").unwrap();
        let bytes = encode_bitmap(&ctx(&p), p.frame(fr()).unwrap(), b).unwrap();
        #[rustfmt::skip]
        let want = vec![
            // En-tête : h = 2 ; (L, décalage) des décalages 0 à 3.
            2, 1, 13, 0, 1, 17, 0, 2, 21, 0, 2, 29, 0,
            // s = 0 : masque puis données, ligne 0 puis ligne 1.
            0x03, 0b01_10_11_00, 0x33, 0b00_00_11_00,
            // s = 1.
            0xC0, 0b00_01_10_11, 0xCC, 0b00_00_00_11,
            // s = 2 : le troisième pixel passe dans l'octet suivant.
            0xF0, 0x3F, 0b0000_0110, 0b11_00_00_00,
            0xF3, 0x3F, 0b0000_0000, 0b11_00_00_00,
            // s = 3.
            0xFC, 0x0F, 0b0000_0001, 0b10_11_00_00,
            0xFC, 0xCF, 0b0000_0000, 0b00_11_00_00,
        ];
        assert_eq!(bytes, want);
        assert_eq!(bytes.len(), b.encoded_len(Size::new(3, 2)));
    }

    #[test]
    fn hires_reference_vector() {
        let mut p = project("sw-gr8", Size::new(3, 1));
        paint(&mut p, |x, _| match x {
            0 => Some(1),
            1 => None,
            _ => Some(0),
        });
        let b = Bitmap::of_mode("sw-gr8").unwrap();
        let bytes = encode_bitmap(&ctx(&p), p.frame(fr()).unwrap(), b).unwrap();
        assert_eq!(bytes.len(), 25 + 2 * (6 + 2 * 2));
        assert_eq!(&bytes[..4], &[1, 1, 25, 0]);
        // s = 0 : masque 0101_1111, données 1000_0000.
        assert_eq!(&bytes[25..27], &[0b0101_1111, 0b1000_0000]);
        // s = 7 : pixel 0 en bit 0 du premier octet, pixel 2 en bit 6 du second.
        let off = usize::from(u16::from_le_bytes([bytes[23], bytes[24]]));
        assert_eq!(bytes[22], 2);
        assert_eq!(&bytes[off..off + 4], &[0xFE, 0xBF, 0x01, 0x00]);
    }

    #[test]
    fn decoding_through_the_screen_model_gives_the_sprite_back() {
        for mode in ["sw-gr7", "sw-gr15", "sw-gr8"] {
            let b = Bitmap::of_mode(mode).unwrap();
            let size = Size::new(13, 9);
            let mut p = project(mode, size);
            let colours = 1 << b.bpp();
            paint(&mut p, |x, y| {
                ((x * 3 + y * 5) % 7 != 0).then_some(((x + 2 * y) % colours) as u32)
            });
            let frame = p.frame(fr()).unwrap().clone();
            let bytes = encode_bitmap(&ctx(&p), &frame, b).unwrap();
            for x in [0u32, 1, 2, 3, 5, 6, 7, 101, b.width - 13] {
                let mut screen = Screen::filled(b, [0x1B, 0xE4]);
                let before = screen.clone();
                assert!(screen.draw(&bytes, x, 7).unwrap());
                for sy in 0..b.lines {
                    for sx in 0..b.width {
                        let inside = (x..x + 13).contains(&sx) && (7..16).contains(&sy);
                        let pt = Point::new(sx as i32 - x as i32, sy as i32 - 7);
                        let got = u32::from(screen.value(sx, sy));
                        if inside && frame.is_opaque(pt, Transparency::Mask) {
                            assert_eq!(got, frame.pixels.get(pt).unwrap(), "{mode} {x} {pt:?}");
                        } else {
                            assert_eq!(
                                got,
                                u32::from(before.value(sx, sy)),
                                "{mode} fond ({sx}, {sy})"
                            );
                        }
                    }
                }
            }
            // Positions refusées : rien n'est écrit.
            let mut screen = Screen::filled(b, [0x55, 0xAA]);
            let before = screen.clone();
            assert!(!screen.draw(&bytes, b.width - 12, 0).unwrap());
            assert!(!screen.draw(&bytes, 0, b.lines - 8).unwrap());
            assert_eq!(screen, before);
            assert!(screen.draw(&bytes, b.width - 13, b.lines - 9).unwrap());
        }
    }

    #[test]
    fn bitmap_refuses_bad_values_and_sizes() {
        let p = project("sw-gr8", Size::new(4, 4));
        let b = Bitmap::of_mode("sw-gr8").unwrap();
        let mut f = p.frame(fr()).unwrap().clone();
        f.pixels.set(Point::new(0, 0), 2);
        assert!(encode_bitmap(&ctx(&p), &f, b).is_err());
        let g7 = Bitmap::of_mode("sw-gr7").unwrap();
        let q = project("sw-gr7", Size::new(4, 4));
        assert!(encode_bitmap(&ctx(&q), &Frame::new(Size::new(4, 97), 0).unwrap(), g7).is_err());
        assert!(g7.encoded_len(Size::new(160, 96)) < 65_535);
        let g8 = Bitmap::of_mode("sw-gr8").unwrap();
        assert!(g8.encoded_len(Size::new(320, 192)) > 65_535);
    }

    #[test]
    fn layouts_keep_antic_lines_inside_4k_blocks() {
        for m in [Memory::K16, Memory::K64] {
            assert_eq!(m.pm_base() % 0x800, 0);
            let end = u32::from(m.screen()) + 40 * 192;
            assert!(end <= if m == Memory::K16 { 0x4000 } else { 0xA000 });
            assert_eq!((0x1000 - u32::from(m.screen()) % 0x1000) % 40, 0);
            for (antic, lines) in [(0x0D, 96), (0x0E, 192), (0x0F, 192)] {
                let dl = display_list(antic, lines, m.screen(), m.dlist());
                assert!(u32::from(m.dlist()) + dl.len() as u32 <= u32::from(m.screen()));
                // Aucune ligne ne franchit une frontière de 4 Ko.
                for i in 0..lines {
                    let a = u32::from(m.screen()) + 40 * i;
                    assert_eq!(a / 0x1000, (a + 39) / 0x1000);
                }
                let lms = dl.iter().filter(|&&b| b == 0x40 | antic).count();
                assert_eq!(lms, 2);
            }
        }
    }

    #[test]
    fn xex_reader() {
        let x = [
            0xFF, 0xFF, 0x00, 0x08, 0x01, 0x08, 0xA9, 0x00, 0xE0, 0x02, 0xE1, 0x02, 0x00, 0x08,
        ];
        let (segs, run) = xex_segments(&x).unwrap();
        assert_eq!(segs, vec![(0x0800, vec![0xA9, 0]), (0x02E0, vec![0, 8])]);
        assert_eq!(run, Some(0x0800));
        assert!(xex_segments(&x[..9]).is_err());
        assert!(xex_segments(&[0, 0]).is_err());
    }
}
