//! Fichier programme `.AMOS` et **banque de sprites** AMOS (`AmSp`).
//!
//! Référence : `[amos-formats]` (ExoticA, *AMOS file formats*, sections
//! « AMOS source code file format », « Multiple memory banks » et « AMOS
//! Sprite and Icon bank formats »), confrontée aux fichiers des
//! disquettes d'AMOS The Creator V1.2 (`Octopus.Abk`, banques intégrées
//! des exemples du manuel), voir `docs/hardware/verification.md`. Tous les
//! nombres sont **gros-boutistes**.
//!
//! ## Fichier `.AMOS`
//!
//! | octets | contenu |
//! |---|---|
//! | 0–15 | `AMOS Basic V1.00` (AMOS 1.0 à 1.2), `AMOS Basic V134 ` (1.3x), `AMOS Pro101V` + 4 octets (AMOS Professional 2.00 ; le 16ᵉ octet : drapeaux de précision des flottants) ; un `v` minuscule en 12ᵉ position = programme **non testé** |
//! | 16–19 | longueur `n` du code tokenisé |
//! | 20… | code tokenisé (voir [`super::tokenize`]) |
//! | 20 + n… | banques : `AmBs`, nombre de banques sur 16 bits, puis les banques bout à bout |
//!
//! ## Banque de sprites (`AmSp`, banque 1)
//!
//! `AmSp`, nombre d'images sur 16 bits, puis pour chaque image : largeur
//! **en mots de 16 pixels**, hauteur en lignes, profondeur en plans, point
//! chaud X et Y (16 bits signés), puis les plans **l'un après l'autre**
//! (plan 0 = bit de poids faible de l'index ; dans un plan, les lignes de
//! haut en bas, chaque ligne en mots dont le bit 15 est le pixel de
//! gauche). La banque se termine par la **palette** : 32 mots `$0RGB`
//! (registres `COLOR00`–`COLOR31`). Aucun masque n'est stocké : AMOS
//! traite l'index 0 comme transparent (masque calculé à l'affichage des
//! bobs, motif `00` des sprites matériels). La même forme est écrite dans
//! un fichier `.abk` isolé et dans la section `AmBs` d'un programme.
//!
//! ## AMOS Professional
//!
//! Sources d'AMOS Professional (`[amospro-source]`, fichier `+verif.s`) :
//! `Prg_Load` accepte un fichier dont les 10 premiers octets sont
//! `AMOS Basic` (programme 1.3, réenregistré sous l'en-tête
//! `AMOS Basic v134 `) ou les 8 premiers `AMOS Pro` (programme Pro, octet
//! 15 = drapeaux de précision des flottants) ; `Prg_Save` écrit
//! `AMOS Pro101` puis `V` (testé) ou `v`, trois octets nuls et les
//! drapeaux. Les banques (`Bnk.SaveA0` de `+lib.s`) ont la même forme
//! qu'en AMOS 1.x : les 237 programmes des disquettes d'AMOS Professional
//! 2.00 (24 d'en-tête « AMOS Pro », 213 d'en-tête « AMOS Basic ») sont
//! relus sans écart par [`parse_amos_file`].

use super::Version;
use crate::error::FormatError;
use sprite_i18n::tr;

/// En-tête d'un programme non testé (AMOS le teste avant de le lancer).
pub const HEADER_UNTESTED: &[u8; 16] = b"AMOS Basic v1.00";
/// En-tête d'un programme testé par AMOS 1.0 à 1.2.
pub const HEADER_TESTED: &[u8; 16] = b"AMOS Basic V1.00";
/// En-tête d'un programme AMOS Professional non testé, sans flottant
/// double précision (`H_Pro` des sources d'AMOS Professional).
pub const HEADER_PRO_UNTESTED: &[u8; 16] = b"AMOS Pro101v\0\0\0\0";
/// En-tête d'un programme AMOS Professional testé.
pub const HEADER_PRO_TESTED: &[u8; 16] = b"AMOS Pro101V\0\0\0\0";

/// Image d'une banque de sprites.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteImage {
    /// Largeur en pixels (multiple de 16).
    pub width: u16,
    /// Hauteur en lignes.
    pub height: u16,
    /// Nombre de plans (1 à 6).
    pub depth: u16,
    /// Point chaud (origine des coordonnées de `Sprite` et `Bob`).
    pub hot_spot: (i16, i16),
    /// Plans l'un après l'autre (`width / 8 × height × depth` octets).
    pub planes: Vec<u8>,
}

impl SpriteImage {
    /// Construit une image à partir d'index de pixels (ligne par ligne,
    /// `width × height` valeurs), point chaud en (0, 0).
    ///
    /// # Erreurs
    /// Largeur non multiple de 16, nombre de valeurs incohérent, profondeur
    /// hors de 1–6, index trop grand pour `depth` plans.
    pub fn from_indices(
        width: u32,
        height: u32,
        depth: u32,
        values: &[u32],
    ) -> Result<Self, FormatError> {
        if width == 0
            || !width.is_multiple_of(16)
            || width > 0xFFF0
            || height == 0
            || height > 0xFFFF
        {
            return Err(FormatError::Unsupported(tr!(
                "image {width}×{height} : largeur multiple de 16 requise (mots des plans)"
            )));
        }
        if !(1..=6).contains(&depth) {
            return Err(FormatError::Unsupported(tr!("{depth} plans (1 à 6)")));
        }
        if values.len() != (width * height) as usize {
            return Err(FormatError::Unsupported(tr!(
                "{} valeurs pour {width}×{height} pixels",
                values.len()
            )));
        }
        let max = (1u32 << depth) - 1;
        if let Some((i, v)) = values.iter().enumerate().find(|(_, v)| **v > max) {
            return Err(FormatError::NotCompliant {
                count: 1,
                first: tr!(
                    "pixel ({}, {}) : index {v} > {max}",
                    i as u32 % width,
                    i as u32 / width
                ),
            });
        }
        let row = (width / 8) as usize;
        let plane = row * height as usize;
        let mut planes = vec![0u8; plane * depth as usize];
        for (i, &v) in values.iter().enumerate() {
            let (x, y) = (i % width as usize, i / width as usize);
            for p in 0..depth as usize {
                if v >> p & 1 != 0 {
                    planes[p * plane + y * row + x / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        Ok(Self {
            width: width as u16,
            height: height as u16,
            depth: depth as u16,
            hot_spot: (0, 0),
            planes,
        })
    }

    /// Index des pixels (décodeur inverse de [`SpriteImage::from_indices`]).
    pub fn indices(&self) -> Vec<u32> {
        let (w, h) = (usize::from(self.width), usize::from(self.height));
        let row = w / 8;
        let plane = row * h;
        (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                (0..usize::from(self.depth)).fold(0, |v, p| {
                    let byte = self
                        .planes
                        .get(p * plane + y * row + x / 8)
                        .copied()
                        .unwrap_or(0);
                    v | (u32::from(byte >> (7 - x % 8) & 1) << p)
                })
            })
            .collect()
    }
}

fn push16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

/// Banque de sprites `AmSp` : images puis palette de 32 couleurs `$0RGB`.
///
/// ```
/// use sprite_formats::basic::amos::bank::{SpriteImage, parse_sprite_bank, sprite_bank};
/// let img = SpriteImage::from_indices(16, 1, 2, &[1; 16]).unwrap();
/// let bank = sprite_bank(&[img.clone()], &[0; 32]);
/// assert_eq!(&bank[..6], b"AmSp\x00\x01");
/// // Largeur 1 mot, hauteur 1, 2 plans, point chaud (0, 0).
/// assert_eq!(&bank[6..16], &[0, 1, 0, 1, 0, 2, 0, 0, 0, 0]);
/// assert_eq!(&bank[16..20], &[0xFF, 0xFF, 0x00, 0x00]);
/// assert_eq!(bank.len(), 20 + 64);
/// assert_eq!(parse_sprite_bank(&bank).unwrap().0, vec![img]);
/// ```
pub fn sprite_bank(images: &[SpriteImage], palette: &[u16; 32]) -> Vec<u8> {
    let mut out = b"AmSp".to_vec();
    push16(&mut out, images.len() as u16);
    for img in images {
        push16(&mut out, img.width / 16);
        push16(&mut out, img.height);
        push16(&mut out, img.depth);
        push16(&mut out, img.hot_spot.0 as u16);
        push16(&mut out, img.hot_spot.1 as u16);
        out.extend_from_slice(&img.planes);
    }
    for &c in palette {
        push16(&mut out, c & 0x0FFF);
    }
    out
}

fn be16(b: &[u8], at: usize) -> Result<u16, FormatError> {
    b.get(at..at + 2)
        .map(|s| u16::from_be_bytes([s[0], s[1]]))
        .ok_or_else(|| FormatError::Corrupt(tr!("AMOS : données tronquées à l'octet {at}")))
}

fn be32(b: &[u8], at: usize) -> Result<u32, FormatError> {
    b.get(at..at + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| FormatError::Corrupt(tr!("AMOS : données tronquées à l'octet {at}")))
}

/// Relit une banque de sprites ou d'icônes (`AmSp`/`AmIc`) : images,
/// palette et longueur totale en octets.
///
/// # Erreurs
/// Identifiant inconnu, données tronquées.
pub fn parse_sprite_bank(
    bytes: &[u8],
) -> Result<(Vec<SpriteImage>, [u16; 32], usize), FormatError> {
    if !matches!(bytes.get(..4), Some(b"AmSp" | b"AmIc")) {
        return Err(FormatError::Corrupt(tr!(
            "banque de sprites AMOS : identifiant AmSp attendu"
        )));
    }
    let count = be16(bytes, 4)?;
    let mut p = 6;
    let mut images = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let words = be16(bytes, p)?;
        let height = be16(bytes, p + 2)?;
        let depth = be16(bytes, p + 4)?;
        let hx = be16(bytes, p + 6)? as i16;
        let hy = be16(bytes, p + 8)? as i16;
        p += 10;
        let len = usize::from(words) * 2 * usize::from(height) * usize::from(depth);
        let planes = bytes
            .get(p..p + len)
            .ok_or_else(|| FormatError::Corrupt(tr!("banque de sprites AMOS tronquée")))?
            .to_vec();
        p += len;
        images.push(SpriteImage {
            width: words.saturating_mul(16),
            height,
            depth,
            hot_spot: (hx, hy),
            planes,
        });
    }
    let mut palette = [0u16; 32];
    for (i, c) in palette.iter_mut().enumerate() {
        *c = be16(bytes, p + 2 * i)?;
    }
    Ok((images, palette, p + 64))
}

/// Fichier `.AMOS` : en-tête de `version` (non testé ou testé), code
/// tokenisé, puis la section `AmBs` avec les banques fournies (déjà
/// encodées).
///
/// ```
/// use sprite_formats::basic::amos::Version;
/// use sprite_formats::basic::amos::bank::amos_file;
/// let f = amos_file(Version::Professional, &[], &[], false);
/// assert_eq!(&f[..16], b"AMOS Pro101v\0\0\0\0");
/// assert_eq!(&f[16..], [0, 0, 0, 0, b'A', b'm', b'B', b's', 0, 0]);
/// ```
pub fn amos_file(version: Version, source: &[u8], banks: &[Vec<u8>], tested: bool) -> Vec<u8> {
    let header = match (version, tested) {
        (Version::Creator, false) => HEADER_UNTESTED,
        (Version::Creator, true) => HEADER_TESTED,
        (Version::Professional, false) => HEADER_PRO_UNTESTED,
        (Version::Professional, true) => HEADER_PRO_TESTED,
    };
    let mut out = header.to_vec();
    out.extend_from_slice(&(source.len() as u32).to_be_bytes());
    out.extend_from_slice(source);
    out.extend_from_slice(b"AmBs");
    push16(&mut out, banks.len() as u16);
    for b in banks {
        out.extend_from_slice(b);
    }
    out
}

/// Programme `.AMOS` relu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmosFile {
    /// En-tête de 16 octets (version, testé ou non).
    pub header: [u8; 16],
    /// Code tokenisé.
    pub source: Vec<u8>,
    /// Banques, chacune avec son identifiant (`AmSp`, `AmIc`, `AmBk`).
    pub banks: Vec<Vec<u8>>,
}

impl AmosFile {
    /// Vrai si le programme est marqué testé (`V` majuscule).
    pub fn tested(&self) -> bool {
        self.header[11] == b'V'
    }

    /// Version d'après l'en-tête : AMOS Professional pour « AMOS Pro »,
    /// sinon AMOS 1.x.
    pub fn version(&self) -> Version {
        if self.header.starts_with(b"AMOS Pro") {
            Version::Professional
        } else {
            Version::Creator
        }
    }
}

/// Relit un fichier `.AMOS` (en-têtes « AMOS Basic » d'AMOS 1.x et
/// « AMOS Pro » d'AMOS Professional).
///
/// # Erreurs
/// En-tête inconnu, longueurs incohérentes, section `AmBs` absente ou
/// banque d'un type inconnu.
pub fn parse_amos_file(bytes: &[u8]) -> Result<AmosFile, FormatError> {
    let header: [u8; 16] = bytes
        .get(..16)
        .and_then(|h| h.try_into().ok())
        .filter(|h: &[u8; 16]| h.starts_with(b"AMOS Basic") || h.starts_with(b"AMOS Pro"))
        .ok_or_else(|| {
            FormatError::Corrupt(tr!(
                "pas un programme AMOS (en-tête « AMOS Basic » ou « AMOS Pro » attendu)"
            ))
        })?;
    let n = be32(bytes, 16)? as usize;
    let source = bytes
        .get(20..20 + n)
        .ok_or_else(|| FormatError::Corrupt(tr!("programme AMOS tronqué")))?
        .to_vec();
    let mut p = 20 + n;
    if bytes.get(p..p + 4) != Some(b"AmBs") {
        return Err(FormatError::Corrupt(tr!(
            "programme AMOS : section AmBs absente"
        )));
    }
    let count = be16(bytes, p + 4)?;
    p += 6;
    let mut banks = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let len = match bytes.get(p..p + 4) {
            Some(b"AmSp" | b"AmIc") => parse_sprite_bank(&bytes[p..])?.2,
            Some(b"AmBk") => 12 + (be32(bytes, p + 8)? & 0x0FFF_FFFF) as usize,
            _ => {
                return Err(FormatError::Corrupt(tr!(
                    "programme AMOS : banque de type inconnu à l'octet {p}"
                )));
            }
        };
        banks.push(
            bytes
                .get(p..p + len)
                .ok_or_else(|| FormatError::Corrupt(tr!("programme AMOS : banque tronquée")))?
                .to_vec(),
        );
        p += len;
    }
    Ok(AmosFile {
        header,
        source,
        banks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planar_layout_vector() {
        // 16×2, 2 plans : ligne 0 = index 1 sur le pixel 0, index 3 sur le
        // pixel 15 ; ligne 1 = index 2 sur le pixel 8.
        let mut v = vec![0u32; 32];
        v[0] = 1;
        v[15] = 3;
        v[16 + 8] = 2;
        let img = SpriteImage::from_indices(16, 2, 2, &v).unwrap();
        // Plan 0 (lignes 0 et 1) puis plan 1.
        assert_eq!(img.planes, [0x80, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x80]);
        assert_eq!(img.indices(), v);
    }

    #[test]
    fn file_roundtrip_and_refusals() {
        let img = SpriteImage::from_indices(32, 3, 4, &[5; 96]).unwrap();
        let mut pal = [0u16; 32];
        pal[17] = 0xF00;
        let bank = sprite_bank(std::slice::from_ref(&img), &pal);
        let src = vec![0x03, 0x01, 0x02, 0x86, 0x00, 0x00];
        let file = amos_file(Version::Creator, &src, std::slice::from_ref(&bank), false);
        assert_eq!(&file[..16], b"AMOS Basic v1.00");
        assert_eq!(&file[16..20], &[0, 0, 0, 6]);
        let back = parse_amos_file(&file).unwrap();
        assert!(!back.tested());
        assert_eq!(back.source, src);
        assert_eq!(back.banks, vec![bank.clone()]);
        let (imgs, p, len) = parse_sprite_bank(&back.banks[0]).unwrap();
        assert_eq!(imgs, vec![img]);
        assert_eq!(p[17], 0xF00);
        assert_eq!(len, bank.len());
        assert!(SpriteImage::from_indices(15, 1, 2, &[0; 15]).is_err());
        assert!(SpriteImage::from_indices(16, 1, 2, &[4; 16]).is_err());
        assert!(SpriteImage::from_indices(16, 1, 7, &[0; 16]).is_err());
        assert_eq!(back.version(), Version::Creator);
        let pro = amos_file(
            Version::Professional,
            &src,
            std::slice::from_ref(&bank),
            true,
        );
        assert_eq!(&pro[..16], b"AMOS Pro101V\0\0\0\0");
        assert_eq!(&pro[16..], &file[16..]);
        let pro = parse_amos_file(&pro).unwrap();
        assert!(pro.tested());
        assert_eq!(pro.version(), Version::Professional);
        assert_eq!(pro.banks, back.banks);
        assert!(parse_amos_file(b"AMOS Pro").is_err());
        assert!(parse_amos_file(b"AMOS Profess\0\0\0\0\0\0\0\0AmBs\0\0").is_ok());
        assert!(parse_amos_file(b"AMOS Prix101v\0\0\0\0\0\0\0\0AmBs\0\0").is_err());
        let mut cut = file.clone();
        cut.truncate(file.len() - 10);
        assert!(parse_amos_file(&cut).is_err());
    }
}
