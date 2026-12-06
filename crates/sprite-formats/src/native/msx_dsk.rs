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

use super::fat12::{Fat12File, build_720k};
use crate::error::FormatError;
use sprite_i18n::tr;

#[cfg(test)]
use super::fat12::{CLUSTER, DATA_START, ROOT_ENTRIES, SECTOR};

/// Fichier à placer à la racine de la disquette.
#[derive(Debug, Clone)]
pub struct DskFile {
    /// Nom au format 8.3 (majuscules, chiffres, `_` et `-`).
    pub name: String,
    /// Contenu.
    pub bytes: Vec<u8>,
}

/// Construit l'image (737 280 octets) contenant `files` à la racine
/// (disposition de [`super::fat12`]).
///
/// # Erreurs
/// Nom invalide ou en double, plus de 112 fichiers, contenu trop grand.
pub fn build(files: &[DskFile]) -> Result<Vec<u8>, FormatError> {
    if files.len() > super::fat12::ROOT_ENTRIES {
        return Err(FormatError::Unsupported(tr!(
            "{} fichiers (112 au plus à la racine)",
            files.len()
        )));
    }
    let mut list = Vec::with_capacity(files.len());
    for f in files {
        if super::fat12::short_name(&f.name).is_none() {
            let name = &f.name;
            return Err(FormatError::Unsupported(tr!(
                "nom de fichier MSX « {name} » (8.3 en majuscules attendu)"
            )));
        }
        list.push(Fat12File {
            path: f.name.clone(),
            bytes: f.bytes.clone(),
        });
    }
    build_720k(&list, |boot| {
        boot[0..3].copy_from_slice(&[0xEB, 0xFE, 0x90]);
        boot[3..11].copy_from_slice(b"SPRITES ");
        boot[0x1E] = 0xC9; // RET : pas d'amorçage MSX-DOS, Disk BASIC
    })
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
