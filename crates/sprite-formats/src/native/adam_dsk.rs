//! Coleco ADAM : image de disquette `.dsk` de 160 Ko au format de fichiers
//! **EOS**, lisible par SmartBASIC v1.0 (`LOAD NOM,D2`) et par MAME (pilote
//! `adam`, `-flop1`/`-flop2`), ADR-080.
//!
//! ## Géométrie et entrelacement
//!
//! Une disquette ADAM de 160 Ko a 40 pistes de 8 secteurs de 512 octets, une
//! face. EOS la lit par **blocs** de 1 Ko numérotés à partir de 0 : le bloc
//! `b` couvre les secteurs **logiques** `2b` et `2b + 1` ; le secteur
//! logique `s` est le secteur physique `SKEW[s mod 8]` de la piste `s / 8`,
//! avec `SKEW = [0, 5, 2, 7, 4, 1, 6, 3]`. L'image `.dsk` range les secteurs
//! dans l'ordre **physique** (piste après piste, secteurs 1 à 8). Relevé sur
//! la disquette de SmartBASIC v1.0 (TOSEC, SHA-1 `016b7544…`) : le
//! répertoire (bloc 1) commence à l'octet `$400` (secteur physique 2) et le
//! fichier texte `PROGRAMA` (blocs 32 et 33) se lit dans l'ordre
//! `$8000`, `$8A00`, `$8400`, `$8E00` ; confirmé dans MAME 0.264 par
//! `sprite-verify adam-smartbasic`, qui charge les images produites ici.
//!
//! ## Répertoire (bloc 1)
//!
//! Entrées de 26 octets (*EOS Programmer's Manual*, G. Cousineau, « File
//! Control Block », p. 31–48 ; vérifié sur la disquette de SmartBASIC) :
//!
//! | Octets | Champ |
//! |---|---|
//! | 0–11 | nom, lettre de type, `$03`, puis bourrage |
//! | 12 | attributs (bit 7 verrouillé, bit 3 système, bit 2 effacé) |
//! | 13–16 | premier bloc (32 bits, poids faible d'abord) |
//! | 17–18 | blocs alloués |
//! | 19–20 | blocs utilisés |
//! | 21–22 | octets utilisés du dernier bloc (1 à 1 024) |
//! | 23–25 | date (non renseignée ici : 0) |
//!
//! La première entrée est le **volume** : nom, attributs `$80 +` nombre de
//! blocs du répertoire, signature `$55 $AA $00 $FF` en 13–16, taille du
//! volume en blocs en 17–18. Suivent `BOOT` (bloc 0, attributs `$88`),
//! `DIRECTORY` (bloc 1, `$C8`), les fichiers, et `BLOCKS LEFT` (attributs
//! `$01` : premier bloc libre et nombre de blocs libres), qui termine la
//! recherche d'EOS. Les fichiers de programme de SmartBASIC sont de type
//! `A` (texte ASCII, lignes terminées par CR, `$0D`) : SmartBASIC les
//! tokenise au chargement. Attributs d'un fichier : `$10`, comme les fichiers
//! que SmartBASIC écrit (relevé sur sa disquette).
//!
//! Le bloc 0 (amorçage, chargé en `$C800` par EOS au démarrage) contient
//! `DI ; JR $` : la disquette n'est pas amorçable (elle se lit dans le
//! lecteur 2, ou dans le lecteur 1 une fois SmartBASIC chargé) et une
//! tentative d'amorçage s'arrête là au lieu d'exécuter des octets
//! quelconques.

use crate::error::FormatError;
use sprite_i18n::tr;

/// Taille d'un bloc EOS.
pub const BLOCK: usize = 1024;
/// Nombre de blocs d'une disquette de 160 Ko.
pub const BLOCKS: usize = 160;
/// Taille de l'image (40 pistes × 8 secteurs × 512 octets).
pub const IMAGE_SIZE: usize = BLOCKS * BLOCK;
/// Ordre physique des secteurs logiques d'une piste.
pub const SKEW: [usize; 8] = [0, 5, 2, 7, 4, 1, 6, 3];
/// Taille d'une entrée du répertoire.
pub const ENTRY: usize = 26;
/// Longueur maximale d'un nom de fichier (sans la lettre de type ni `$03`).
pub const MAX_NAME: usize = 10;
/// Signature du répertoire (octets 13 à 16 de l'entrée du volume).
pub const SIGNATURE: [u8; 4] = [0x55, 0xAA, 0x00, 0xFF];
/// Bloc d'amorçage : `DI ; JR $`.
pub const BOOT_CODE: [u8; 3] = [0xF3, 0x18, 0xFE];
/// Attributs d'un fichier de l'utilisateur (comme ceux que SmartBASIC
/// écrit).
pub const USER_FILE: u8 = 0x10;

/// Fichier à placer sur la disquette.
#[derive(Debug, Clone)]
pub struct EosFile {
    /// Nom (1 à 10 caractères : majuscules, chiffres, espace, `-`, `.`).
    pub name: String,
    /// Lettre de type (`A` : programme SmartBASIC en texte).
    pub kind: u8,
    /// Contenu.
    pub bytes: Vec<u8>,
}

/// Décalage dans l'image du secteur logique `s` (512 octets).
fn sector_offset(s: usize) -> usize {
    (s / 8) * 4096 + SKEW[s % 8] * 512
}

/// Lit le bloc `b` (1 Ko) d'une image ; `None` hors de l'image.
pub fn read_block(image: &[u8], b: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(BLOCK);
    for s in [2 * b, 2 * b + 1] {
        let off = sector_offset(s);
        out.extend_from_slice(image.get(off..off + 512)?);
    }
    Some(out)
}

/// Écrit le bloc `b` (au plus 1 Ko, complété par des zéros).
fn write_block(image: &mut [u8], b: usize, data: &[u8]) {
    for (half, s) in [2 * b, 2 * b + 1].into_iter().enumerate() {
        let off = sector_offset(s);
        for i in 0..512 {
            image[off + i] = data.get(half * 512 + i).copied().unwrap_or(0);
        }
    }
}

/// Vrai si `name` est un nom de fichier accepté.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name.bytes().all(|c| {
            c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, b' ' | b'-' | b'.')
        })
        && !name.starts_with(' ')
}

/// Nom de fichier EOS tiré d'un nom libre : lettres et chiffres ASCII en
/// majuscules (accents retirés), 10 caractères au plus ; `SPRITES` si rien
/// ne reste.
///
/// ```
/// use sprite_formats::native::adam_dsk::file_name;
/// assert_eq!(file_name("Héros du jeu"), "HEROSDUJEU");
/// assert_eq!(file_name("¿?"), "SPRITES");
/// ```
pub fn file_name(free: &str) -> String {
    let name: String = crate::basic::ascii_text(free)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .take(MAX_NAME)
        .collect();
    if name.is_empty() {
        "SPRITES".into()
    } else {
        name
    }
}

/// Entrée de répertoire (26 octets).
fn entry(
    name: &[u8],
    pad: u8,
    attr: u8,
    start: u32,
    alloc: u16,
    used: u16,
    last: u16,
) -> [u8; ENTRY] {
    let mut e = [pad; ENTRY];
    e[..name.len()].copy_from_slice(name);
    e[12] = attr;
    e[13..17].copy_from_slice(&start.to_le_bytes());
    e[17..19].copy_from_slice(&alloc.to_le_bytes());
    e[19..21].copy_from_slice(&used.to_le_bytes());
    e[21..23].copy_from_slice(&last.to_le_bytes());
    e[23..26].fill(0);
    e
}

/// Nom suivi de `$03` (entrées système et volume).
fn terminated(name: &str) -> Vec<u8> {
    let mut v = name.as_bytes().to_vec();
    v.push(0x03);
    v
}

/// Construit une disquette de données EOS de 160 Ko (volume `volume`)
/// contenant `files`, à partir du bloc 2, dans l'ordre donné.
///
/// # Erreurs
/// Nom de volume ou de fichier invalide, nom en double, fichier vide ou
/// disquette pleine.
///
/// ```
/// use sprite_formats::native::adam_dsk::{EosFile, build, list, read_file};
/// let img = build("SPRITES", &[EosFile { name: "DEMO".into(), kind: b'A', bytes: b"10 PRINT 1\r".to_vec() }])?;
/// assert_eq!(img.len(), 163_840);
/// assert_eq!(list(&img)?[0].name, "DEMO");
/// assert_eq!(read_file(&img, "DEMO", b'A')?, b"10 PRINT 1\r");
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
pub fn build(volume: &str, files: &[EosFile]) -> Result<Vec<u8>, FormatError> {
    if volume.is_empty() || volume.len() > 11 || !volume.is_ascii() {
        return Err(FormatError::Unsupported(tr!(
            "nom de volume EOS « {volume} » (1 à 11 caractères ASCII)"
        )));
    }
    // Volume, BOOT, DIRECTORY, fichiers, BLOCKS LEFT.
    if files.len() + 4 > BLOCK / ENTRY {
        return Err(FormatError::Unsupported(tr!(
            "{} fichiers : le répertoire EOS d'un bloc en contient {} au plus",
            files.len(),
            BLOCK / ENTRY - 4
        )));
    }
    let mut image = vec![0u8; IMAGE_SIZE];
    write_block(&mut image, 0, &BOOT_CODE);
    let mut dir = Vec::with_capacity(BLOCK);
    let mut vol = entry(&terminated(volume), 0x20, 0x81, 0, BLOCKS as u16, 0, 0);
    vol[13..17].copy_from_slice(&SIGNATURE);
    dir.extend_from_slice(&vol);
    dir.extend_from_slice(&entry(
        &terminated("BOOT"),
        0x20,
        0x88,
        0,
        1,
        1,
        BLOCK as u16,
    ));
    dir.extend_from_slice(&entry(
        &terminated("DIRECTORY"),
        0x20,
        0xC8,
        1,
        1,
        1,
        BLOCK as u16,
    ));
    let mut next = 2usize;
    let mut seen = Vec::new();
    for f in files {
        if !valid_name(&f.name) || !f.kind.is_ascii_alphabetic() {
            return Err(FormatError::Unsupported(tr!(
                "nom de fichier EOS « {} » (1 à 10 caractères : majuscules, chiffres, espace, - ou .)",
                f.name
            )));
        }
        if seen.contains(&(&f.name, f.kind)) {
            return Err(FormatError::Unsupported(tr!(
                "fichier EOS « {} » en double",
                f.name
            )));
        }
        seen.push((&f.name, f.kind));
        if f.bytes.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "fichier EOS « {} » vide",
                f.name
            )));
        }
        let blocks = f.bytes.len().div_ceil(BLOCK);
        if next + blocks > BLOCKS {
            return Err(FormatError::Unsupported(tr!(
                "fichier EOS « {} » : {} octets, la disquette de 160 Ko n'a plus que {} blocs libres",
                f.name,
                f.bytes.len(),
                BLOCKS - next
            )));
        }
        let last = f.bytes.len() - (blocks - 1) * BLOCK;
        let mut name = f.name.as_bytes().to_vec();
        name.push(f.kind);
        name.push(0x03);
        dir.extend_from_slice(&entry(
            &name,
            0xFF,
            USER_FILE,
            next as u32,
            blocks as u16,
            blocks as u16,
            last as u16,
        ));
        for (k, chunk) in f.bytes.chunks(BLOCK).enumerate() {
            write_block(&mut image, next + k, chunk);
        }
        next += blocks;
    }
    dir.extend_from_slice(&entry(
        &terminated("BLOCKS LEFT"),
        0x20,
        0x01,
        next as u32,
        (BLOCKS - next) as u16,
        0,
        0,
    ));
    write_block(&mut image, 1, &dir);
    Ok(image)
}

/// Entrée de fichier lue dans le répertoire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    /// Nom (sans type).
    pub name: String,
    /// Lettre de type.
    pub kind: u8,
    /// Attributs.
    pub attributes: u8,
    /// Premier bloc.
    pub start: u32,
    /// Taille en octets.
    pub len: usize,
}

/// Fichiers du répertoire d'une image (hors volume, `BOOT`, `DIRECTORY`,
/// entrées effacées), jusqu'à `BLOCKS LEFT`.
///
/// # Erreurs
/// Image trop courte ou répertoire sans signature EOS.
pub fn list(image: &[u8]) -> Result<Vec<DirEntry>, FormatError> {
    let dir =
        read_block(image, 1).ok_or_else(|| FormatError::Corrupt(tr!("image EOS trop courte")))?;
    if dir[13..17] != SIGNATURE {
        return Err(FormatError::Corrupt(tr!(
            "répertoire EOS sans signature $55 $AA $00 $FF"
        )));
    }
    let mut out = Vec::new();
    for e in dir.chunks_exact(ENTRY).skip(1) {
        let Some(end) = e[..12].iter().position(|&c| c == 0x03) else {
            break;
        };
        let raw = &e[..end];
        if raw == b"BLOCKS LEFT" {
            break;
        }
        let attributes = e[12];
        if raw == b"BOOT" || raw == b"DIRECTORY" || attributes & 0x04 != 0 || raw.is_empty() {
            continue;
        }
        let (name, kind) = raw.split_at(raw.len() - 1);
        let used = usize::from(u16::from_le_bytes([e[19], e[20]]));
        let last = usize::from(u16::from_le_bytes([e[21], e[22]]));
        out.push(DirEntry {
            name: String::from_utf8_lossy(name).into_owned(),
            kind: kind[0],
            attributes,
            start: u32::from_le_bytes([e[13], e[14], e[15], e[16]]),
            len: used.saturating_sub(1) * BLOCK + last,
        });
    }
    Ok(out)
}

/// Contenu du fichier `name` de type `kind`.
///
/// # Erreurs
/// Fichier absent, image trop courte.
pub fn read_file(image: &[u8], name: &str, kind: u8) -> Result<Vec<u8>, FormatError> {
    let e = list(image)?
        .into_iter()
        .find(|e| e.name == name && e.kind == kind)
        .ok_or_else(|| FormatError::Corrupt(tr!("fichier EOS « {name} » absent")))?;
    let mut out = Vec::with_capacity(e.len);
    let mut b = e.start as usize;
    while out.len() < e.len {
        let block = read_block(image, b)
            .ok_or_else(|| FormatError::Corrupt(tr!("image EOS trop courte")))?;
        let take = (e.len - out.len()).min(BLOCK);
        out.extend_from_slice(&block[..take]);
        b += 1;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_of_a_one_file_disk() {
        let text: Vec<u8> = (0..1500u32).map(|i| b'A' + (i % 26) as u8).collect();
        let img = build(
            "SPRITES",
            &[EosFile {
                name: "DEMO".into(),
                kind: b'A',
                bytes: text.clone(),
            }],
        )
        .unwrap();
        assert_eq!(img.len(), IMAGE_SIZE);
        // Bloc 0 : DI ; JR $ dans le secteur physique 0 de la piste 0.
        assert_eq!(&img[..3], &BOOT_CODE);
        // Répertoire : secteur logique 2 = physique 2 (octet $400).
        assert_eq!(&img[0x400..0x40C], b"SPRITES\x03    ");
        assert_eq!(img[0x40C], 0x81);
        assert_eq!(&img[0x40D..0x411], &SIGNATURE);
        assert_eq!(&img[0x411..0x413], &[160, 0]);
        let boot = 0x400 + ENTRY;
        assert_eq!(&img[boot..boot + 5], b"BOOT\x03");
        assert_eq!(img[boot + 12], 0x88);
        let file = 0x400 + 3 * ENTRY;
        assert_eq!(&img[file..file + 12], b"DEMOA\x03\xFF\xFF\xFF\xFF\xFF\xFF");
        assert_eq!(
            &img[file + 12..file + 26],
            &[0x10, 2, 0, 0, 0, 2, 0, 2, 0, 0xDC, 0x01, 0, 0, 0]
        );
        let left = 0x400 + 4 * ENTRY;
        assert_eq!(&img[left..left + 12], b"BLOCKS LEFT\x03");
        assert_eq!(&img[left + 12..left + 19], &[1, 4, 0, 0, 0, 156, 0]);
        // Bloc 2 : secteurs logiques 4 et 5 = physiques 4 et 1 de la piste 0.
        assert_eq!(&img[4 * 512..4 * 512 + 512], &text[..512]);
        assert_eq!(&img[512..1024], &text[512..1024]);
        // Bloc 3 : logiques 6 et 7 = physiques 6 et 3.
        assert_eq!(&img[6 * 512..6 * 512 + 476], &text[1024..]);
        assert_eq!(read_file(&img, "DEMO", b'A').unwrap(), text);
        let l = list(&img).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].start, l[0].len, l[0].attributes), (2, 1500, 0x10));
    }

    #[test]
    fn skew_matches_the_smartbasic_disk() {
        // Bloc 32 de la disquette de SmartBASIC : $8000 puis $8A00 ; bloc 33 :
        // $8400 puis $8E00 (relevé sur l'image TOSEC, voir l'en-tête).
        assert_eq!(sector_offset(64), 0x8000);
        assert_eq!(sector_offset(65), 0x8A00);
        assert_eq!(sector_offset(66), 0x8400);
        assert_eq!(sector_offset(67), 0x8E00);
        assert_eq!(sector_offset(2), 0x400);
    }

    #[test]
    fn refusals() {
        let f = |name: &str, n: usize| EosFile {
            name: name.into(),
            kind: b'A',
            bytes: vec![b'X'; n],
        };
        assert!(build("", &[f("A", 1)]).is_err());
        assert!(build("V", &[f("bas", 1)]).is_err());
        assert!(build("V", &[f("TROPLONGNOM", 1)]).is_err());
        assert!(build("V", &[f("A", 0)]).is_err());
        assert!(build("V", &[f("A", 1), f("A", 2)]).is_err());
        // 158 blocs libres.
        assert!(build("V", &[f("A", 158 * BLOCK)]).is_ok());
        assert!(build("V", &[f("A", 158 * BLOCK + 1)]).is_err());
        assert!(valid_name("SPRITES"));
        assert!(!valid_name(" A"));
    }
}
