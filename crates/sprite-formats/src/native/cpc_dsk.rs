//! Image de disquette Amstrad CPC (`.dsk`, format « MV - CPCEMU » standard)
//! au **format DATA** d'AMSDOS, pour charger un programme dans un émulateur
//! (cpcec lance de lui-même le programme d'un disque passé en paramètre).
//!
//! Disposition (CPCEMU, *The Amstrad CPC Firmware Guide* / AMSDOS) :
//!
//! - bloc d'information du disque (256 octets) : signature
//!   `MV - CPCEMU Disk-File\r\nDisk-Info\r\n`, nombre de pistes (40), de
//!   faces (1), taille d'une piste `&1300` (256 + 9 × 512) ;
//! - par piste : bloc `Track-Info\r\n` (256 octets : n° de piste, taille de
//!   secteur 2 = 512 octets, 9 secteurs, octet de remplissage `&E5`, puis
//!   8 octets par secteur : piste, face, identifiant `&C1`…`&C9`, taille),
//!   suivi des 9 secteurs de 512 octets dans l'ordre de la liste ;
//! - format DATA : aucune piste réservée ; blocs d'allocation de 1 Kio
//!   (2 secteurs consécutifs dans l'ordre piste, secteur `&C1`…`&C9`) ; les
//!   blocs 0 et 1 portent le répertoire (64 entrées de 32 octets) ;
//! - entrée de répertoire : utilisateur 0, nom (8 octets) et extension (3)
//!   en majuscules complétés d'espaces, n° d'extension (16 Kio chacune),
//!   nombre d'enregistrements de 128 octets, 16 numéros de blocs ; entrée
//!   libre = `&E5`.
//!
//! Les fichiers sont écrits tels quels (sans en-tête AMSDOS) : un texte
//! ASCII terminé par `&1A` est lu par `LOAD`/`RUN` comme un programme BASIC
//! en clair.

use crate::error::FormatError;
use sprite_i18n::tr;

/// Pistes de l'image (format DATA standard).
const TRACKS: usize = 40;
/// Secteurs par piste.
const SECTORS: usize = 9;
/// Taille d'un secteur.
const SECTOR: usize = 512;
/// Taille d'un bloc d'allocation.
const BLOCK: usize = 1024;
/// Blocs réservés au répertoire.
const DIR_BLOCKS: usize = 2;

/// Fichier à placer sur le disque.
#[derive(Debug, Clone)]
pub struct DskFile<'a> {
    /// Nom AMSDOS `NOM.EXT` (8 + 3 caractères au plus).
    pub name: &'a str,
    /// Contenu.
    pub bytes: &'a [u8],
}

/// Nom et extension AMSDOS (majuscules, complétés d'espaces).
fn amsdos_name(name: &str) -> Result<([u8; 8], [u8; 3]), FormatError> {
    let (stem, ext) = name.split_once('.').unwrap_or((name, ""));
    let valid = |s: &str, max: usize| {
        !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    if !valid(stem, 8) || !(ext.is_empty() || valid(ext, 3)) {
        return Err(FormatError::Unsupported(tr!(
            "nom de fichier AMSDOS invalide : « {name} » (8 + 3 caractères alphanumériques)"
        )));
    }
    let mut n = [b' '; 8];
    let mut e = [b' '; 3];
    for (d, s) in n.iter_mut().zip(stem.bytes()) {
        *d = s.to_ascii_uppercase();
    }
    for (d, s) in e.iter_mut().zip(ext.bytes()) {
        *d = s.to_ascii_uppercase();
    }
    Ok((n, e))
}

/// Construit une image `.dsk` (40 pistes, format DATA) contenant `files`.
///
/// # Erreurs
/// Nom invalide, plus de 64 entrées de répertoire, disque plein (178 Kio).
pub fn build(files: &[DskFile<'_>]) -> Result<Vec<u8>, FormatError> {
    let total_blocks = TRACKS * SECTORS * SECTOR / BLOCK;
    let mut data = vec![0xE5u8; TRACKS * SECTORS * SECTOR];
    let mut dir: Vec<[u8; 32]> = Vec::new();
    let mut next_block = DIR_BLOCKS;
    for f in files {
        let (name, ext) = amsdos_name(f.name)?;
        let blocks = f.bytes.len().div_ceil(BLOCK).max(1);
        if next_block + blocks > total_blocks {
            return Err(FormatError::Unsupported(tr!(
                "disque plein : « {} » ({} octets) ne tient pas sur 178 Kio",
                f.name,
                f.bytes.len()
            )));
        }
        let first = next_block;
        for (i, chunk) in f.bytes.chunks(BLOCK).enumerate() {
            let at = (first + i) * BLOCK;
            data[at..at + chunk.len()].copy_from_slice(chunk);
        }
        next_block += blocks;
        // Une extension par 16 blocs (16 Kio).
        let records_total = f.bytes.len().div_ceil(128);
        for (extent, ext_blocks) in (first..first + blocks)
            .collect::<Vec<_>>()
            .chunks(16)
            .enumerate()
        {
            let mut e = [0u8; 32];
            e[1..9].copy_from_slice(&name);
            e[9..12].copy_from_slice(&ext);
            e[12] = extent as u8;
            let records = records_total.saturating_sub(extent * 128).min(128);
            e[15] = records as u8;
            for (k, b) in ext_blocks.iter().enumerate() {
                e[16 + k] = *b as u8;
            }
            dir.push(e);
        }
    }
    if dir.len() > 64 {
        return Err(FormatError::Unsupported(tr!(
            "plus de 64 entrées de répertoire"
        )));
    }
    for (i, e) in dir.iter().enumerate() {
        data[i * 32..i * 32 + 32].copy_from_slice(e);
    }
    // Conteneur CPCEMU.
    let mut out = Vec::with_capacity(256 + TRACKS * (256 + SECTORS * SECTOR));
    let mut info = [0u8; 256];
    let sig = b"MV - CPCEMU Disk-File\r\nDisk-Info\r\n";
    info[..sig.len()].copy_from_slice(sig);
    let creator = b"SpriteEditor";
    info[0x22..0x22 + creator.len()].copy_from_slice(creator);
    info[0x30] = TRACKS as u8;
    info[0x31] = 1;
    let track_size = (256 + SECTORS * SECTOR) as u16;
    info[0x32..0x34].copy_from_slice(&track_size.to_le_bytes());
    out.extend_from_slice(&info);
    for t in 0..TRACKS {
        let mut ti = [0u8; 256];
        ti[..12].copy_from_slice(b"Track-Info\r\n");
        ti[0x10] = t as u8;
        ti[0x11] = 0;
        ti[0x14] = 2;
        ti[0x15] = SECTORS as u8;
        ti[0x16] = 0x4E;
        ti[0x17] = 0xE5;
        for s in 0..SECTORS {
            let o = 0x18 + 8 * s;
            ti[o] = t as u8;
            ti[o + 1] = 0;
            ti[o + 2] = 0xC1 + s as u8;
            ti[o + 3] = 2;
        }
        out.extend_from_slice(&ti);
        let start = t * SECTORS * SECTOR;
        out.extend_from_slice(&data[start..start + SECTORS * SECTOR]);
    }
    Ok(out)
}

/// Texte BASIC prêt pour AMSDOS : fins de ligne CR LF, `&1A` final.
pub fn basic_ascii(program: &str) -> Vec<u8> {
    let mut out: Vec<u8> = program
        .lines()
        .flat_map(|l| l.bytes().chain(*b"\r\n"))
        .collect();
    out.push(0x1A);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Relit un fichier d'une image construite par [`build`].
    fn read_back(dsk: &[u8], name: &str) -> Option<Vec<u8>> {
        let (n, e) = amsdos_name(name).ok()?;
        // Secteurs logiques : piste t, secteur s à 256 + t × &1300 + 256 + s × 512.
        let sector = |l: usize| {
            let (t, s) = (l / SECTORS, l % SECTORS);
            let at = 256 + t * (256 + SECTORS * SECTOR) + 256 + s * SECTOR;
            &dsk[at..at + SECTOR]
        };
        let block = |b: usize| [sector(2 * b), sector(2 * b + 1)].concat();
        let dir = [block(0), block(1)].concat();
        let mut out = Vec::new();
        let mut entries: Vec<&[u8]> = dir
            .chunks(32)
            .filter(|d| d[0] == 0 && d[1..9] == n && d[9..12] == e)
            .collect();
        entries.sort_by_key(|d| d[12]);
        for d in entries {
            let records = d[15] as usize;
            let mut bytes = Vec::new();
            for &b in d[16..32].iter().filter(|&&b| b != 0) {
                bytes.extend(block(b as usize));
            }
            out.extend_from_slice(&bytes[..records * 128]);
        }
        Some(out)
    }

    #[test]
    fn image_layout_and_read_back() {
        let big: Vec<u8> = (0..20_000u32).map(|i| (i % 251) as u8).collect();
        let text = basic_ascii("10 PRINT \"OK\"\n20 END");
        let dsk = build(&[
            DskFile {
                name: "sprite.bas",
                bytes: &text,
            },
            DskFile {
                name: "DONNEES.BIN",
                bytes: &big,
            },
        ])
        .unwrap();
        assert_eq!(dsk.len(), 256 + 40 * 0x1300);
        assert!(dsk.starts_with(b"MV - CPCEMU Disk-File\r\nDisk-Info\r\n"));
        assert_eq!(&dsk[0x32..0x34], &[0x00, 0x13]);
        // Première piste : identifiants &C1…&C9.
        assert_eq!(&dsk[256..268], b"Track-Info\r\n");
        assert_eq!(dsk[256 + 0x18 + 2], 0xC1);
        assert_eq!(dsk[256 + 0x18 + 8 * 8 + 2], 0xC9);
        // Relecture (enregistrements de 128 octets, 2 extensions pour 20 000).
        let t = read_back(&dsk, "SPRITE.BAS").unwrap();
        assert_eq!(&t[..text.len()], &text[..]);
        let b = read_back(&dsk, "donnees.bin").unwrap();
        assert_eq!(&b[..big.len()], &big[..]);
        assert!(
            build(&[DskFile {
                name: "trop_long_nom.bas",
                bytes: b""
            }])
            .is_err()
        );
    }
}
