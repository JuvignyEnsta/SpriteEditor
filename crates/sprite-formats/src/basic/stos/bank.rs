//! Banque de sprites de STOS (banque 1, signature `$19861987`) et fichier
//! de banque `.MBK`.
//!
//! Références : manuel de STOS (`[stos-manual]`, annexe F « Structure of
//! the sprite bank », p. 267), sources de STOS 2.06 (`[stos-source]` :
//! `SPRITES.S`, routines `chgbank`, `gensprite` et `drawsp` ; `BASIC.S`,
//! routines `savembk`/`loadmbk` et `reserve`) et l'accessoire « Sprite
//! Definer » (`SPRITE.ACB`, lignes 8720 à 8730 : écriture de la banque et
//! de la palette). `sprite-verify stos-tokens` décode et réencode à
//! l'identique les banques des programmes des disquettes de l'utilisateur.
//!
//! ## Banque (mots gros-boutistes)
//!
//! | Octets | Contenu |
//! |---|---|
//! | 0 | `$19861987` |
//! | 4, 8, 12 | position des blocs de paramètres basse, moyenne et haute résolution, comptée depuis l'octet 4 |
//! | 16, 18, 20 | nombre d'images dans chaque résolution |
//!
//! Puis, pour chaque résolution dans cet ordre : un bloc de 8 octets par
//! image (mot long : position de ses données comptée depuis le début du
//! bloc de la résolution ; largeur en groupes de 16 pixels ; hauteur en
//! lignes ; point chaud x ; point chaud y), puis les données des images.
//! Après les blocs de la basse résolution, l'éditeur de sprites écrit
//! `PALT` (`$50414C54`) et les 16 mots de la palette (même sans image en
//! basse résolution) ; STOS lui-même ne les lit pas. La banque est
//! réservée « as data » (type `$81`), longueur arrondie au multiple de 256
//! supérieur.
//!
//! ## Image
//!
//! D'abord le **masque** sur un plan : ligne par ligne, un mot par groupe
//! de 16 pixels, bit 15 = pixel de gauche, **bit à 1 = transparent** ; puis
//! les **données**, ligne par ligne, pour chaque groupe de 16 pixels un mot
//! par plan (plan 0 = bit de poids faible de l'index), comme l'écran du ST
//! : 4 plans en basse résolution, 2 en moyenne, 1 en haute. La routine de
//! dessin calcule `écran = (écran AND masque) OR données` : les données
//! d'un pixel transparent sont nulles, et l'index 0 peut être opaque.
//!
//! ## Fichier `.MBK`
//!
//! `Lionpoubnk` (10 octets), numéro de la banque (mot long, 1), mot long
//! « type et longueur » (`$81` puis 24 bits), contenu de la banque.

use crate::error::FormatError;
use sprite_i18n::tr;

/// Signature de la banque de sprites.
pub const MAGIC: u32 = 0x1986_1987;
/// Marqueur de la palette écrite par l'éditeur de sprites (`PALT`).
pub const PALT: u32 = 0x5041_4C54;
/// Signature d'un fichier de banque.
pub const MBK_MAGIC: &[u8; 10] = b"Lionpoubnk";
/// Type de la banque de sprites : données conservées avec le programme.
pub const BANK_FLAG: u8 = 0x81;

/// Résolution des images d'une banque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// Basse résolution (`mode 0`, 320×200, 4 plans).
    Low,
    /// Moyenne résolution (`mode 1`, 640×200, 2 plans).
    Medium,
    /// Haute résolution (640×400 monochrome, 1 plan).
    High,
}

impl Resolution {
    /// Les trois résolutions, dans l'ordre de la banque.
    pub const ALL: [Resolution; 3] = [Self::Low, Self::Medium, Self::High];

    /// Nombre de plans.
    pub fn planes(self) -> usize {
        match self {
            Self::Low => 4,
            Self::Medium => 2,
            Self::High => 1,
        }
    }

    /// Rang dans la banque (0 à 2).
    pub fn index(self) -> usize {
        match self {
            Self::Low => 0,
            Self::Medium => 1,
            Self::High => 2,
        }
    }
}

/// Image de la banque : `pixels[y × largeur + x]` = index, `None` =
/// transparent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteImage {
    /// Largeur en pixels (multiple de 16, au plus 4080).
    pub width: u16,
    /// Hauteur en lignes (1 à 255).
    pub height: u16,
    /// Point chaud (abscisse, 0–255).
    pub hot_x: u8,
    /// Point chaud (ordonnée, 0–255).
    pub hot_y: u8,
    /// Pixels.
    pub pixels: Vec<Option<u8>>,
}

impl SpriteImage {
    /// Image de point chaud (0, 0).
    ///
    /// # Erreurs
    /// Largeur nulle, non multiple de 16 ou supérieure à 4080, hauteur hors
    /// de 1–255, nombre de pixels incohérent.
    pub fn new(width: u16, height: u16, pixels: Vec<Option<u8>>) -> Result<Self, FormatError> {
        if width == 0
            || !width.is_multiple_of(16)
            || width > 255 * 16
            || height == 0
            || height > 255
        {
            return Err(FormatError::Unsupported(tr!(
                "image STOS de {width}×{height} : largeur multiple de 16 jusqu'à 4080, hauteur de 1 à 255"
            )));
        }
        if pixels.len() != usize::from(width) * usize::from(height) {
            return Err(FormatError::Unsupported(tr!(
                "image STOS : {} pixels pour {width}×{height}",
                pixels.len()
            )));
        }
        Ok(Self {
            width,
            height,
            hot_x: 0,
            hot_y: 0,
            pixels,
        })
    }

    /// Masque puis données (voir la documentation du module).
    fn encode(&self, planes: usize) -> Vec<u8> {
        let groups = usize::from(self.width) / 16;
        let mut mask = Vec::with_capacity(groups * usize::from(self.height) * 2);
        let mut data = Vec::with_capacity(groups * usize::from(self.height) * 2 * planes);
        for row in self.pixels.chunks(usize::from(self.width)) {
            for group in row.chunks(16) {
                let mut m = 0u16;
                let mut p = [0u16; 4];
                for (b, px) in group.iter().enumerate() {
                    let bit = 1 << (15 - b);
                    match px {
                        None => m |= bit,
                        Some(i) => {
                            for (k, word) in p.iter_mut().enumerate().take(planes) {
                                if i >> k & 1 == 1 {
                                    *word |= bit;
                                }
                            }
                        }
                    }
                }
                mask.extend(m.to_be_bytes());
                for word in &p[..planes] {
                    data.extend(word.to_be_bytes());
                }
            }
        }
        mask.extend(data);
        mask
    }
}

/// Banque des trois résolutions, dans la disposition de l'éditeur de
/// sprites (blocs basse résolution, `PALT` et palette, données, puis
/// moyenne, puis haute résolution), longueur arrondie au multiple de 256.
pub fn sprite_bank_all(images: [&[SpriteImage]; 3], palette: &[u16; 16]) -> Vec<u8> {
    let mut out = MAGIC.to_be_bytes().to_vec();
    out.extend([0u8; 18]);
    for r in Resolution::ALL {
        let list = images[r.index()];
        let base = out.len();
        out[4 + 4 * r.index()..8 + 4 * r.index()]
            .copy_from_slice(&((base - 4) as u32).to_be_bytes());
        out[16 + 2 * r.index()..18 + 2 * r.index()]
            .copy_from_slice(&(list.len() as u16).to_be_bytes());
        let mut offset = 8 * list.len() + if r == Resolution::Low { 36 } else { 0 };
        let mut data = Vec::new();
        for img in list {
            let enc = img.encode(r.planes());
            out.extend((offset as u32).to_be_bytes());
            out.extend([
                (img.width / 16) as u8,
                img.height as u8,
                img.hot_x,
                img.hot_y,
            ]);
            offset += enc.len();
            data.extend(enc);
        }
        if r == Resolution::Low {
            out.extend(PALT.to_be_bytes());
            for c in palette {
                out.extend(c.to_be_bytes());
            }
        }
        out.extend(data);
    }
    let len = out.len().div_ceil(256) * 256;
    out.resize(len, 0);
    out
}

/// Banque d'une seule résolution (les deux autres vides).
///
/// ```
/// use sprite_formats::basic::stos::bank::{Resolution, SpriteImage, sprite_bank};
/// let img = SpriteImage::new(16, 1, vec![Some(1); 16]).unwrap();
/// let b = sprite_bank(Resolution::Low, &[img], &[0; 16]);
/// assert_eq!(&b[..4], &[0x19, 0x86, 0x19, 0x87]);
/// assert_eq!(b.len(), 256);
/// ```
pub fn sprite_bank(res: Resolution, images: &[SpriteImage], palette: &[u16; 16]) -> Vec<u8> {
    let mut all: [&[SpriteImage]; 3] = [&[], &[], &[]];
    all[res.index()] = images;
    sprite_bank_all(all, palette)
}

/// Banque relue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedBank {
    /// Images de chaque résolution ([`Resolution::index`]).
    pub images: [Vec<SpriteImage>; 3],
    /// Palette `PALT` de l'éditeur, si présente.
    pub palette: Option<[u16; 16]>,
    /// Fin des données utiles (le reste, jusqu'au multiple de 256, est sans
    /// objet).
    pub end: usize,
}

/// Décode une banque de sprites.
///
/// # Erreurs
/// Signature absente, banque tronquée, pixel transparent dont les
/// données ne sont pas nulles (dessin par `OR` que [`SpriteImage`] ne
/// représente pas).
pub fn parse_sprite_bank(b: &[u8]) -> Result<DecodedBank, FormatError> {
    let cut = || FormatError::Corrupt(tr!("banque de sprites STOS tronquée"));
    let long = |o: usize| {
        b.get(o..o + 4)
            .map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]))
            .ok_or_else(cut)
    };
    let word = |o: usize| {
        b.get(o..o + 2)
            .map(|x| u16::from_be_bytes([x[0], x[1]]))
            .ok_or_else(cut)
    };
    if long(0)? != MAGIC {
        return Err(FormatError::Corrupt(tr!("signature $19861987 absente")));
    }
    let mut images: [Vec<SpriteImage>; 3] = Default::default();
    let mut palette = None;
    let mut end = 22;
    for r in Resolution::ALL {
        let planes = r.planes();
        let base = 4 + long(4 + 4 * r.index())? as usize;
        let n = usize::from(word(16 + 2 * r.index())?);
        end = end.max(base + 8 * n);
        if r == Resolution::Low && long(base + 8 * n).ok() == Some(PALT) {
            let mut p = [0u16; 16];
            for (i, c) in p.iter_mut().enumerate() {
                *c = word(base + 8 * n + 4 + 2 * i)?;
            }
            palette = Some(p);
            end = end.max(base + 8 * n + 36);
        }
        for i in 0..n {
            let e = base + 8 * i;
            let start = base + long(e)? as usize;
            let head = b.get(e + 4..e + 8).ok_or_else(cut)?;
            let (groups, h) = (usize::from(head[0]), usize::from(head[1]));
            let size = groups * 2 * h * (1 + planes);
            let d = b.get(start..start + size).ok_or_else(cut)?;
            end = end.max(start + size);
            let w = groups * 16;
            let mut pixels = vec![None; w * h];
            let at = |o: usize| u16::from_be_bytes([d[o], d[o + 1]]);
            for y in 0..h {
                for g in 0..groups {
                    let m = at((y * groups + g) * 2);
                    let di = groups * h * 2 + (y * groups + g) * planes * 2;
                    for bit in 0..16 {
                        let sh = 15 - bit;
                        let v = (0..planes)
                            .fold(0u8, |a, k| a | ((at(di + 2 * k) >> sh & 1) as u8) << k);
                        let x = g * 16 + bit;
                        if m >> sh & 1 == 0 {
                            pixels[y * w + x] = Some(v);
                        } else if v != 0 {
                            return Err(FormatError::Corrupt(tr!(
                                "image {} : pixel ({x}, {y}) transparent avec des données",
                                i + 1
                            )));
                        }
                    }
                }
            }
            images[r.index()].push(SpriteImage {
                width: w as u16,
                height: h as u16,
                hot_x: head[2],
                hot_y: head[3],
                pixels,
            });
        }
    }
    Ok(DecodedBank {
        images,
        palette,
        end,
    })
}

/// Fichier `.MBK` de la banque `number` (type [`BANK_FLAG`]).
pub fn mbk_file(number: u8, bank: &[u8]) -> Vec<u8> {
    let mut out = MBK_MAGIC.to_vec();
    out.extend(u32::from(number).to_be_bytes());
    out.extend((u32::from(BANK_FLAG) << 24 | (bank.len() as u32 & 0xFF_FFFF)).to_be_bytes());
    out.extend_from_slice(bank);
    out
}

/// Relit un fichier `.MBK` d'une banque : (numéro, type, contenu).
///
/// # Erreurs
/// Signature absente, fichier de toutes les banques (`.MBS`), tronqué.
pub fn parse_mbk(d: &[u8]) -> Result<(u8, u8, &[u8]), FormatError> {
    if d.len() < 18 || &d[..10] != MBK_MAGIC {
        return Err(FormatError::Corrupt(tr!(
            "signature « Lionpoubnk » absente"
        )));
    }
    let n = u32::from_be_bytes([d[10], d[11], d[12], d[13]]);
    let z = u32::from_be_bytes([d[14], d[15], d[16], d[17]]);
    if n == 0 || n > 15 {
        return Err(FormatError::Corrupt(tr!(
            "banque {n} : numéro hors de 1 à 15"
        )));
    }
    let len = (z & 0xFF_FFFF) as usize;
    let body = d
        .get(18..18 + len)
        .ok_or_else(|| FormatError::Corrupt(tr!("banque tronquée")))?;
    Ok((n as u8, (z >> 24) as u8, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vecteur calculé à la main : image 16×2, index 1 (plan 0) sur la
    /// moitié gauche de la ligne 0, index 0 opaque à droite ; index 15 au
    /// pixel 0 de la ligne 1, le reste transparent.
    #[test]
    fn reference_vector() {
        let mut px = vec![None; 32];
        for (x, p) in px.iter_mut().enumerate().take(16) {
            *p = Some(if x < 8 { 1 } else { 0 });
        }
        px[16] = Some(15);
        let img = SpriteImage::new(16, 2, px).unwrap();
        let mut pal = [0u16; 16];
        pal[1] = 0x700;
        let b = sprite_bank(Resolution::Low, std::slice::from_ref(&img), &pal);
        let mut want = vec![0x19, 0x86, 0x19, 0x87];
        // Basse résolution en 0x16 (0x12 + 4) ; moyenne et haute après les
        // données : 22 + 8 + 36 + 2×2 (masque) + 2×4×2 (données) = 86.
        want.extend([0, 0, 0, 0x12, 0, 0, 0, 0x52, 0, 0, 0, 0x52]);
        want.extend([0, 1, 0, 0, 0, 0]);
        want.extend([0, 0, 0, 44, 1, 2, 0, 0]);
        want.extend(PALT.to_be_bytes());
        for c in pal {
            want.extend(c.to_be_bytes());
        }
        want.extend([0x00, 0x00, 0x7F, 0xFF]); // masque
        want.extend([0xFF, 0x00, 0, 0, 0, 0, 0, 0]); // ligne 0
        want.extend([0x80, 0x00, 0x80, 0x00, 0x80, 0x00, 0x80, 0x00]); // ligne 1
        assert_eq!(&b[..want.len()], &want[..]);
        assert!(b[want.len()..].iter().all(|&x| x == 0));
        let d = parse_sprite_bank(&b).unwrap();
        assert_eq!(d.images[0], vec![img]);
        assert_eq!(d.palette, Some(pal));
        assert_eq!(d.end, want.len());
    }

    #[test]
    fn medium_bank_and_mbk() {
        let img = SpriteImage::new(32, 1, (0..32).map(|i| Some((i % 4) as u8)).collect()).unwrap();
        let b = sprite_bank(Resolution::Medium, std::slice::from_ref(&img), &[0; 16]);
        // Moyenne résolution après la palette : 0x16 + 36 = 0x3A (0x36 + 4).
        assert_eq!(&b[8..12], &[0, 0, 0, 0x36]);
        assert_eq!(&b[16..22], &[0, 0, 0, 1, 0, 0]);
        let d = parse_sprite_bank(&b).unwrap();
        assert_eq!(d.images[1], vec![img]);
        let f = mbk_file(1, &b);
        assert_eq!(&f[..18], b"Lionpoubnk\0\0\0\x01\x81\0\x01\0");
        let (n, flag, body) = parse_mbk(&f).unwrap();
        assert_eq!((n, flag, body), (1, 0x81, &b[..]));
        assert!(SpriteImage::new(24, 1, vec![None; 24]).is_err());
        assert!(SpriteImage::new(16, 256, vec![None; 16 * 256]).is_err());
    }
}
