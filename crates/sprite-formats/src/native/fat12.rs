//! Image de disquette double face **720 Ko en FAT12**, partagée par les
//! disquettes MSX ([`super::msx_dsk`]) et Atari ST (export `atari-stos`,
//! vérification `sprite-verify stos`).
//!
//! L'image est la suite brute des 1 440 secteurs de 512 octets (80 pistes,
//! 2 faces, 9 secteurs ; face 0 puis face 1 de chaque piste, ordre logique
//! du DOS) :
//!
//! | Secteurs | Contenu |
//! |---|---|
//! | 0 | secteur d'amorçage : 11 premiers octets et octets particuliers fournis par l'appelant, BPB écrit ici |
//! | 1–3, 4–6 | deux copies de la FAT (12 bits par entrée, `F9 FF FF` en tête) |
//! | 7–13 | répertoire racine (112 entrées de 32 octets) |
//! | 14– | données, grappes de 2 secteurs (1 Kio) numérotées à partir de 2 |
//!
//! BPB (petit-boutiste) : 512 octets par secteur, 2 secteurs par grappe,
//! 1 secteur réservé, 2 FAT de 3 secteurs, 112 entrées de racine,
//! 1 440 secteurs, descripteur de média `$F9`, 9 secteurs par piste,
//! 2 faces. C'est le format 720 Ko de MSX-DOS et celui que la TOS de
//! l'Atari ST formate en double face (le TOS lit la géométrie dans le BPB ;
//! un secteur d'amorçage dont la somme des mots ne vaut pas `$1234` n'est
//! pas exécuté).
//!
//! Les fichiers sont placés dans l'ordre donné, grappes consécutives à
//! partir de 2 ; un fichier `DOSSIER\NOM.EXT` crée, à sa première
//! apparition, l'entrée du dossier dans la racine et alloue ses grappes
//! (entrées `.` et `..` comprises) juste avant celles du fichier. Un seul
//! niveau de dossiers. Attribut « archive » (`$20`) pour les fichiers,
//! « dossier » (`$10`) pour les dossiers, dates nulles.

use crate::error::FormatError;
use sprite_i18n::tr;

/// Taille d'un secteur.
pub const SECTOR: usize = 512;
/// Nombre de secteurs (80 pistes × 2 faces × 9 secteurs).
pub const SECTORS: usize = 1440;
/// Octets par grappe.
pub const CLUSTER: usize = 1024;
/// Premier secteur des données.
pub const DATA_START: usize = 14;
/// Entrées du répertoire racine.
pub const ROOT_ENTRIES: usize = 112;

/// Fichier à placer sur la disquette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fat12File {
    /// Chemin : `NOM.EXT` à la racine ou `DOSSIER\NOM.EXT` (8.3 en
    /// majuscules, chiffres, `_` et `-`).
    pub path: String,
    /// Contenu.
    pub bytes: Vec<u8>,
}

/// Nom 8.3 sur 11 octets complétés d'espaces (`None` si invalide).
pub fn short_name(name: &str) -> Option<[u8; 11]> {
    let (base, ext) = name.split_once('.').unwrap_or((name, ""));
    let ok = !base.is_empty()
        && base.len() <= 8
        && ext.len() <= 3
        && !ext.contains('.')
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "_-.".contains(c));
    ok.then(|| {
        let mut out = [b' '; 11];
        out[..base.len()].copy_from_slice(base.as_bytes());
        out[8..8 + ext.len()].copy_from_slice(ext.as_bytes());
        out
    })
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

/// Entrée de répertoire de 32 octets.
fn dir_entry(name: &[u8; 11], attr: u8, cluster: usize, size: usize) -> [u8; 32] {
    let mut e = [0u8; 32];
    e[..11].copy_from_slice(name);
    e[11] = attr;
    e[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
    e[28..32].copy_from_slice(&(size as u32).to_le_bytes());
    e
}

/// Allocateur de grappes et FAT.
struct Alloc {
    fat: Vec<u8>,
    next: usize,
}

impl Alloc {
    /// Alloue `n` grappes consécutives chaînées ; rend la première (0 si
    /// `n` = 0).
    fn take(&mut self, n: usize) -> Result<usize, FormatError> {
        let max = 2 + (SECTORS - DATA_START) * SECTOR / CLUSTER;
        if self.next + n > max {
            return Err(FormatError::Unsupported(tr!(
                "contenu trop grand pour une disquette de 720 Ko"
            )));
        }
        if n == 0 {
            return Ok(0);
        }
        let first = self.next;
        for c in 0..n {
            let v = if c + 1 == n {
                0xFFF
            } else {
                (first + c + 1) as u16
            };
            fat_set(&mut self.fat, first + c, v);
        }
        self.next += n;
        Ok(first)
    }
}

/// Décalage, dans l'image, de la grappe `n`.
fn cluster_offset(n: usize) -> usize {
    DATA_START * SECTOR + (n - 2) * CLUSTER
}

/// Construit l'image (737 280 octets). `boot` reçoit le secteur
/// d'amorçage, BPB déjà écrit, pour y placer le saut, le nom OEM et les
/// octets propres à la machine (il ne doit pas modifier les octets 11 à
/// 29 du BPB).
///
/// ```
/// use sprite_formats::native::fat12::{Fat12File, build_720k};
/// let img = build_720k(
///     &[Fat12File { path: "DEMO\\A.BAS".into(), bytes: b"10".to_vec() }],
///     |b| b[3..11].copy_from_slice(b"SPRITES "),
/// )
/// .unwrap();
/// assert_eq!(img.len(), 737_280);
/// assert_eq!(&img[7 * 512..7 * 512 + 11], b"DEMO       ");
/// ```
///
/// # Erreurs
/// Nom invalide ou en double, plus de 112 entrées à la racine, dossier
/// imbriqué, contenu trop grand.
pub fn build_720k(
    files: &[Fat12File],
    boot: impl FnOnce(&mut [u8]),
) -> Result<Vec<u8>, FormatError> {
    let mut img = vec![0u8; SECTORS * SECTOR];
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
    boot(&mut img[..SECTOR]);

    let mut alloc = Alloc {
        fat: vec![0u8; 3 * SECTOR],
        next: 2,
    };
    fat_set(&mut alloc.fat, 0, 0xFF9);
    fat_set(&mut alloc.fat, 1, 0xFFF);
    // Entrées de la racine, et dossiers : nom, grappe, entrées.
    let mut root: Vec<[u8; 32]> = Vec::new();
    let mut dirs: Vec<([u8; 11], usize, Vec<[u8; 32]>)> = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    let bad = |p: &str| {
        FormatError::Unsupported(tr!(
            "nom de fichier « {p} » (8.3 en majuscules attendu, un seul niveau de dossier)"
        ))
    };
    for f in files {
        let (dir, name) = match f.path.split_once('\\') {
            Some((d, n)) => (Some(short_name(d).ok_or_else(|| bad(&f.path))?), n),
            None => (None, f.path.as_str()),
        };
        let short = short_name(name).ok_or_else(|| bad(&f.path))?;
        if !names.insert((dir, short)) {
            return Err(FormatError::Unsupported(tr!(
                "fichier « {} » en double",
                f.path
            )));
        }
        if let Some(d) = dir
            && !dirs.iter().any(|(n, _, _)| *n == d)
        {
            // Grappes du dossier : entrées . et .. puis ses fichiers.
            let count = 2 + files
                .iter()
                .filter(|g| {
                    g.path
                        .split_once('\\')
                        .is_some_and(|(x, _)| short_name(x) == Some(d))
                })
                .count();
            let first = alloc.take((count * 32).div_ceil(CLUSTER))?;
            root.push(dir_entry(&d, 0x10, first, 0));
            let dot = |c: u8| {
                let mut n = [b' '; 11];
                n[0] = b'.';
                n[1] = c;
                n
            };
            dirs.push((
                d,
                first,
                vec![
                    dir_entry(&dot(b' '), 0x10, first, 0),
                    dir_entry(&dot(b'.'), 0x10, 0, 0),
                ],
            ));
        }
        let first = alloc.take(f.bytes.len().div_ceil(CLUSTER))?;
        if first != 0 {
            let start = cluster_offset(first);
            img[start..start + f.bytes.len()].copy_from_slice(&f.bytes);
        }
        let entry = dir_entry(&short, 0x20, first, f.bytes.len());
        match dir {
            None => root.push(entry),
            Some(d) => {
                if let Some(slot) = dirs.iter_mut().find(|(n, _, _)| *n == d) {
                    slot.2.push(entry);
                }
            }
        }
    }
    if root.len() > ROOT_ENTRIES {
        return Err(FormatError::Unsupported(tr!(
            "{} fichiers (112 au plus à la racine)",
            root.len()
        )));
    }
    for (i, e) in root.iter().enumerate() {
        let o = 7 * SECTOR + 32 * i;
        img[o..o + 32].copy_from_slice(e);
    }
    for (_, first, entries) in &dirs {
        let o = cluster_offset(*first);
        for (i, e) in entries.iter().enumerate() {
            img[o + 32 * i..o + 32 * (i + 1)].copy_from_slice(e);
        }
    }
    for start in [SECTOR, 4 * SECTOR] {
        img[start..start + alloc.fat.len()].copy_from_slice(&alloc.fat);
    }
    Ok(img)
}

/// Fichiers d'une image FAT12 (racine et sous-dossiers, chemins
/// `DOSSIER/NOM.EXT`), dans l'ordre alphabétique des chemins. Géométrie
/// lue dans le BPB : sert aussi aux disquettes 360 Ko simple face.
///
/// # Erreurs
/// BPB invalide, chaîne de grappes hors de l'image ou en boucle, fichier
/// plus court que sa taille.
pub fn read_files(img: &[u8]) -> Result<Vec<(String, Vec<u8>)>, FormatError> {
    let corrupt = |m: String| FormatError::Corrupt(m);
    if img.len() < SECTOR {
        return Err(corrupt(tr!("image FAT12 trop courte")));
    }
    let le16 = |o: usize| usize::from(u16::from_le_bytes([img[o], img[o + 1]]));
    let (bps, spc, reserved, nfat, nroot, spf) = (
        le16(11),
        usize::from(img[13]),
        le16(14),
        usize::from(img[16]),
        le16(17),
        le16(22),
    );
    if bps == 0 || spc == 0 || nfat == 0 {
        return Err(corrupt(tr!("BPB FAT12 invalide")));
    }
    let fat_off = reserved * bps;
    let root_off = fat_off + nfat * spf * bps;
    let data_off = root_off + nroot * 32;
    let fat = img
        .get(fat_off..fat_off + spf * bps)
        .ok_or_else(|| corrupt(tr!("FAT hors de l'image")))?;
    let root = img
        .get(root_off..data_off)
        .ok_or_else(|| corrupt(tr!("répertoire racine hors de l'image")))?;
    let next = |c: usize| -> usize {
        let o = c * 3 / 2;
        let lo = fat.get(o).copied().unwrap_or(0xFF);
        let hi = fat.get(o + 1).copied().unwrap_or(0xFF);
        let v = usize::from(lo) | usize::from(hi) << 8;
        if c.is_multiple_of(2) {
            v & 0xFFF
        } else {
            v >> 4
        }
    };
    let chain = |mut c: usize| -> Result<Vec<u8>, FormatError> {
        let mut out = Vec::new();
        let mut guard = 0;
        while (2..0xFF0).contains(&c) {
            let o = data_off + (c - 2) * spc * bps;
            out.extend_from_slice(
                img.get(o..o + spc * bps)
                    .ok_or_else(|| corrupt(tr!("grappe {c} hors de l'image")))?,
            );
            c = next(c);
            guard += 1;
            if guard > 4096 {
                return Err(corrupt(tr!("chaîne de grappes en boucle")));
            }
        }
        Ok(out)
    };
    let mut files = Vec::new();
    let mut stack = vec![(String::new(), root.to_vec(), 0)];
    while let Some((path, raw, depth)) = stack.pop() {
        for e in raw.chunks_exact(32) {
            if e[0] == 0 {
                break;
            }
            if e[0] == 0xE5 || e[0] == b'.' || e[11] & 0x08 != 0 {
                continue;
            }
            let base = String::from_utf8_lossy(&e[..8]).trim_end().to_string();
            let ext = String::from_utf8_lossy(&e[8..11]).trim_end().to_string();
            let name = if ext.is_empty() {
                base
            } else {
                format!("{base}.{ext}")
            };
            let full = if path.is_empty() {
                name
            } else {
                format!("{path}/{name}")
            };
            let cluster = usize::from(u16::from_le_bytes([e[26], e[27]]));
            let size = u32::from_le_bytes([e[28], e[29], e[30], e[31]]) as usize;
            if e[11] & 0x10 != 0 {
                if depth < 8 {
                    stack.push((full, chain(cluster)?, depth + 1));
                }
            } else {
                let mut b = chain(cluster)?;
                if b.len() < size {
                    return Err(corrupt(tr!("{full} : fichier tronqué")));
                }
                b.truncate(size);
                files.push((full, b));
            }
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_read_back() {
        let big: Vec<u8> = (0..3000u32).map(|i| (i * 7) as u8).collect();
        let img = build_720k(
            &[
                Fat12File {
                    path: "AUTO\\STOS.PRG".into(),
                    bytes: big.clone(),
                },
                Fat12File {
                    path: "AUTOEXEC.BAS".into(),
                    bytes: b"x".to_vec(),
                },
                Fat12File {
                    path: "STOS\\A.BIN".into(),
                    bytes: vec![],
                },
            ],
            |_| {},
        )
        .unwrap();
        let files = read_files(&img).unwrap();
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["AUTO/STOS.PRG", "AUTOEXEC.BAS", "STOS/A.BIN"]);
        assert_eq!(files[0].1, big);
        // Racine : AUTO (dossier, grappe 2), AUTOEXEC.BAS, STOS.
        assert_eq!(&img[7 * SECTOR..7 * SECTOR + 11], b"AUTO       ");
        assert_eq!(img[7 * SECTOR + 11], 0x10);
        assert_eq!(img[7 * SECTOR + 26], 2);
        // Le fichier suit la grappe de son dossier.
        let auto = cluster_offset(2);
        assert_eq!(&img[auto + 64..auto + 75], b"STOS    PRG");
        assert_eq!(img[auto + 64 + 26], 3);
        assert!(
            build_720k(
                &[Fat12File {
                    path: "A\\B\\C.BAS".into(),
                    bytes: vec![]
                }],
                |_| {}
            )
            .is_err()
        );
        assert!(
            build_720k(
                &[Fat12File {
                    path: "minuscule.bas".into(),
                    bytes: vec![]
                }],
                |_| {}
            )
            .is_err()
        );
    }
}
