//! MSX : image de disquette `.dsk` double face 720 Ko (FAT12), lisible par
//! le Disk BASIC (1.0 et suivants) et les émulateurs (msxec, openMSX).
//!
//! Une image `.dsk` MSX est la suite brute des 1 440 secteurs de 512 octets
//! (face 0 puis face 1 de chaque piste, ordre logique du DOS). Disposition
//! retenue, identique à celle du format MSX-DOS 720 Ko (descripteur de
//! média `&F9`) :
//!
//! | Secteurs | Contenu |
//! |---|---|
//! | 0 | secteur d'amorçage : saut `&EB &FE &90`, nom OEM, BPB, puis `RET` (`&C9`) en `&1E` |
//! | 1–3, 4–6 | deux copies de la FAT (12 bits par entrée, `F9 FF FF` en tête) |
//! | 7–13 | répertoire racine (112 entrées de 32 octets) |
//! | 14– | données, grappes de 2 secteurs (1 Kio) numérotées à partir de 2 |
//!
//! Au démarrage, la ROM du disque appelle le code du secteur d'amorçage en
//! `&C01E` (avec la retenue à 0, puis à 1 pour amorcer MSX-DOS) : un `RET`
//! immédiat laisse démarrer le Disk BASIC, qui lance alors
//! `AUTOEXEC.BAS` s'il existe. Les fichiers BASIC ASCII (lignes CR LF,
//! `&1A` final) se chargent par `RUN"NOM.BAS"`.

use crate::error::FormatError;
use sprite_i18n::tr;

/// Taille d'un secteur.
const SECTOR: usize = 512;
/// Nombre de secteurs (80 pistes × 2 faces × 9 secteurs).
const SECTORS: usize = 1440;
/// Octets par grappe.
const CLUSTER: usize = 1024;
/// Premier secteur des données.
const DATA_START: usize = 14;
/// Entrées du répertoire racine.
const ROOT_ENTRIES: usize = 112;

/// Fichier à placer à la racine de la disquette.
#[derive(Debug, Clone)]
pub struct DskFile {
    /// Nom au format 8.3 (majuscules, chiffres, `_` et `-`).
    pub name: String,
    /// Contenu.
    pub bytes: Vec<u8>,
}

/// Nom 8.3 sur 11 octets complétés d'espaces.
fn short_name(name: &str) -> Result<[u8; 11], FormatError> {
    let (base, ext) = name.split_once('.').unwrap_or((name, ""));
    if base.is_empty()
        || base.len() > 8
        || ext.len() > 3
        || !name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "_-.".contains(c))
    {
        return Err(FormatError::Unsupported(tr!(
            "nom de fichier MSX « {name} » (8.3 en majuscules attendu)"
        )));
    }
    let mut out = [b' '; 11];
    out[..base.len()].copy_from_slice(base.as_bytes());
    out[8..8 + ext.len()].copy_from_slice(ext.as_bytes());
    Ok(out)
}

/// Écrit l'entrée `n` (12 bits) de la FAT.
fn fat_set(fat: &mut [u8], n: usize, v: u16) {
    let o = n * 3 / 2;
    if n.is_multiple_of(2) {
        fat[o] = v as u8;
        fat[o + 1] = (fat[o + 1] & 0xF0) | ((v >> 8) as u8 & 0x0F);
    } else {
        fat[o] = (fat[o] & 0x0F) | ((v as u8 & 0x0F) << 4);
        fat[o + 1] = (v >> 4) as u8;
    }
}

/// Construit l'image (737 280 octets) contenant `files` à la racine.
///
/// # Erreurs
/// Nom invalide ou en double, plus de 112 fichiers, contenu trop grand.
pub fn build(files: &[DskFile]) -> Result<Vec<u8>, FormatError> {
    if files.len() > ROOT_ENTRIES {
        return Err(FormatError::Unsupported(tr!(
            "{} fichiers (112 au plus à la racine)",
            files.len()
        )));
    }
    let mut img = vec![0u8; SECTORS * SECTOR];
    // Secteur d'amorçage et BPB.
    img[0..3].copy_from_slice(&[0xEB, 0xFE, 0x90]);
    img[3..11].copy_from_slice(b"SPRITES ");
    let words: [(usize, u16); 7] = [
        (11, SECTOR as u16),       // octets par secteur
        (14, 1),                   // secteurs réservés
        (17, ROOT_ENTRIES as u16), // entrées du répertoire racine
        (19, SECTORS as u16),      // secteurs
        (22, 3),                   // secteurs par FAT
        (24, 9),                   // secteurs par piste
        (26, 2),                   // faces
    ];
    for (off, v) in words {
        img[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
    img[13] = 2; // secteurs par grappe
    img[16] = 2; // nombre de FAT
    img[21] = 0xF9; // descripteur de média
    img[0x1E] = 0xC9; // RET : pas d'amorçage MSX-DOS, Disk BASIC

    let mut fat = vec![0u8; 3 * SECTOR];
    fat_set(&mut fat, 0, 0xFF9);
    fat_set(&mut fat, 1, 0xFFF);
    let mut next = 2usize;
    let mut names = std::collections::BTreeSet::new();
    let max_cluster = 2 + (SECTORS - DATA_START) * SECTOR / CLUSTER;
    for (i, f) in files.iter().enumerate() {
        let short = short_name(&f.name)?;
        if !names.insert(short) {
            return Err(FormatError::Unsupported(tr!(
                "fichier « {} » en double",
                f.name
            )));
        }
        let clusters = f.bytes.len().div_ceil(CLUSTER);
        if next + clusters > max_cluster {
            return Err(FormatError::Unsupported(tr!(
                "contenu trop grand pour une disquette de 720 Ko"
            )));
        }
        let first = if clusters == 0 { 0 } else { next };
        for c in 0..clusters {
            let v = if c + 1 == clusters {
                0xFFF
            } else {
                (next + c + 1) as u16
            };
            fat_set(&mut fat, next + c, v);
        }
        let start = (DATA_START * SECTOR) + (next - 2) * CLUSTER;
        img[start..start + f.bytes.len()].copy_from_slice(&f.bytes);
        next += clusters;
        let e = 7 * SECTOR + 32 * i;
        img[e..e + 11].copy_from_slice(&short);
        img[e + 11] = 0x20; // archive
        img[e + 26..e + 28].copy_from_slice(&(first as u16).to_le_bytes());
        img[e + 28..e + 32].copy_from_slice(&(f.bytes.len() as u32).to_le_bytes());
    }
    for start in [SECTOR, 4 * SECTOR] {
        img[start..start + fat.len()].copy_from_slice(&fat);
    }
    Ok(img)
}

/// Programme BASIC ASCII pour le Disk BASIC : lignes CR LF, `&1A` final.
pub fn basic_ascii(text: &str) -> Vec<u8> {
    let mut out: Vec<u8> = text
        .lines()
        .flat_map(|l| l.bytes().chain(*b"\r\n"))
        .collect();
    out.push(0x1A);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Relit un fichier de l'image par le répertoire et la FAT.
    fn read_back(img: &[u8], name: &[u8; 11]) -> Option<Vec<u8>> {
        let fat = &img[SECTOR..4 * SECTOR];
        let get = |n: usize| {
            let o = n * 3 / 2;
            let w = u16::from(fat[o]) | u16::from(fat[o + 1]) << 8;
            if n.is_multiple_of(2) {
                w & 0xFFF
            } else {
                w >> 4
            }
        };
        for i in 0..ROOT_ENTRIES {
            let e = &img[7 * SECTOR + 32 * i..7 * SECTOR + 32 * (i + 1)];
            if &e[..11] != name {
                continue;
            }
            let size = u32::from_le_bytes([e[28], e[29], e[30], e[31]]) as usize;
            let mut c = u16::from_le_bytes([e[26], e[27]]) as usize;
            let mut out = Vec::new();
            while out.len() < size {
                let s = DATA_START * SECTOR + (c - 2) * CLUSTER;
                out.extend_from_slice(&img[s..s + CLUSTER]);
                c = get(c) as usize;
            }
            out.truncate(size);
            return Some(out);
        }
        None
    }

    #[test]
    fn image_layout_and_read_back() {
        let big: Vec<u8> = (0..3000u32).map(|i| (i * 7) as u8).collect();
        let img = build(&[
            DskFile {
                name: "AUTOEXEC.BAS".into(),
                bytes: basic_ascii("10 RUN\"SPRITES.BAS\""),
            },
            DskFile {
                name: "SPRITES.BAS".into(),
                bytes: big.clone(),
            },
        ])
        .unwrap();
        assert_eq!(img.len(), 737_280);
        assert_eq!(&img[0..3], &[0xEB, 0xFE, 0x90]);
        assert_eq!(img[21], 0xF9);
        assert_eq!(img[0x1E], 0xC9);
        assert_eq!(&img[SECTOR..SECTOR + 3], &[0xF9, 0xFF, 0xFF]);
        assert_eq!(&img[SECTOR..4 * SECTOR], &img[4 * SECTOR..7 * SECTOR]);
        assert_eq!(
            read_back(&img, b"AUTOEXECBAS").unwrap(),
            b"10 RUN\"SPRITES.BAS\"\r\n\x1A"
        );
        assert_eq!(read_back(&img, b"SPRITES BAS").unwrap(), big);
        assert!(
            build(&[DskFile {
                name: "trop_long_nom.bas".into(),
                bytes: vec![]
            }])
            .is_err()
        );
    }
}
