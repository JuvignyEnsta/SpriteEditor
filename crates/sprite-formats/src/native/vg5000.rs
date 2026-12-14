//! Philips VG 5000 : sprites en **caractères redéfinis** de l'EF9345
//! (machine `vg5000`, modes `sw-bichrome` et `sw-quadrichrome`), cassettes
//! `.k7` et mémoire du programme d'exemple.
//!
//! Références : `[vg5000]` et `[ef9345]` dans `docs/hardware/verification.md`
//! (MAME 0.264 `vg5k.cpp`, `vg5k_cas.cpp` ; ROM 1.0 et 1.1 désassemblées ;
//! relevés de `sprite-verify vg5000`). Table des caractères (`.vgc`), frames
//! (`.vgf`) et modèle de l'écran : formats de l'EF9345 communs avec l'Alice
//! ([`crate::native::ef9345`]).
//!
//! ## Cassette `.k7` (`CLOAD"NOM"`)
//!
//! Format lu par MAME (`vg5k_cas.cpp`) et écrit par la routine `CSAVE` de la
//! ROM (désassemblée : `$1EC1`–`$1F27` en version 1.1) :
//!
//! 1. 10 octets `$D3` (synchronisation de l'en-tête) ;
//! 2. **en-tête de 22 octets** : type (`'M'` = `$4D` : code machine ; `' '`
//!    : programme BASIC), nom sur 6 octets (complété de `$00`), 9 octets
//!    mis à zéro par la ROM (`$1C45` ; l'octet 13 reçoit ensuite le drapeau
//!    de lancement automatique de `$4889`, laissé à 0 ici), adresse
//!    de chargement, longueur, puis **somme** des octets de données sur
//!    16 bits (chacune **poids faible d'abord**, ordre du Z80) ;
//! 3. 10 octets `$D6` (synchronisation des données), les données, puis
//!    10 octets nuls (MAME : bloc de `longueur + 20` octets).
//!
//! Un fichier de type `'M'` se charge par `CLOAD"NOM"` (la ROM n'a pas de
//! `CLOADM` : le type vient de l'en-tête ; `CLOADM` est refusé, « Opérande
//! mal adapté », relevé dans MAME) à l'adresse de l'en-tête, **sans
//! lancement** : `CALL adresse` ensuite.
//!
//! Un programme BASIC (type `' '`, [`k7_basic`]) porte l'adresse `TXTTAB`
//! (`$49FC`) et la longueur `VARTAB − TXTTAB` (lignes et deux octets nuls
//! de fin) : `CSAVE` les écrit ainsi (relevé dans MAME 0.264 avec les ROM
//! 1.0 et 1.1) ; `CLOAD"NOM"` range le programme au `TXTTAB` courant, refait
//! les liens des lignes (`$2328`) et affiche « Trouvé:NOM » ; `RUN` le lance
//! (section `[vg5000-basic]` de `docs/hardware/verification.md`).

use crate::error::FormatError;
use sprite_hardware::ef9345::Sets;
use sprite_hardware::profiles::vg5000::SPRITE_MAT;
use sprite_i18n::tr;

pub use super::ef9345::{Charset, Screen, encode_frame, encoded_len, plain_attribute};

/// Adresse de chargement du programme d'exemple : au-dessus du programme
/// BASIC vide (`TXTTAB` = `$49FC`, relevé dans MAME), place laissée à un
/// petit chargeur BASIC.
pub const ORG: u16 = 0x5000;

/// Fin (exclue) de la zone du programme d'exemple sur le VG 5000 de base
/// (16 Ko, `$4000`–`$7FFF`) : 446 octets sous la pile du BASIC (`SP` =
/// `$7FBE` au repos, relevé dans MAME avec les ROM 1.0 et 1.1). Les
/// extensions (32 ou 48 Ko de RAM) déplacent la pile en haut de la RAM :
/// cette limite reste valable.
pub const END: u16 = 0x7E00;

/// Type `'M'` de l'en-tête : code machine.
pub const K7_MACHINE: u8 = b'M';

/// Type `' '` de l'en-tête : programme BASIC.
pub const K7_BASIC: u8 = b' ';

/// Adresse du programme BASIC (`TXTTAB`, `$49FC`), la même avec toutes les
/// RAM (relevé dans MAME, ROM 1.0 et 1.1).
pub const TXTTAB: u16 = 0x49FC;

/// RAM visée par les programmes BASIC (option `memoire` de
/// `vg5000-basic`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    /// VG 5000 de base : 16 Ko, `$4000`–`$7FFF`.
    K16,
    /// Extension de 16 Ko (option `-ramsize 32K` de MAME) : jusqu'à `$BFFF`.
    K32,
    /// Extension de 32 Ko (option `-ramsize 48K` de MAME) : jusqu'à `$FFFF`.
    K48,
}

impl Memory {
    /// Option `memoire` : `16`, `32` ou `48` (Ko).
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "16" => Some(Self::K16),
            "32" => Some(Self::K32),
            "48" => Some(Self::K48),
            _ => None,
        }
    }

    /// Taille de la RAM en Ko.
    pub fn kib(self) -> u32 {
        match self {
            Self::K16 => 16,
            Self::K32 => 32,
            Self::K48 => 48,
        }
    }

    /// `MEMSIZ` (`$491F`) au démarrage : pile initiale − 2 (`$7FFC` relevé
    /// dans MAME avec 16 Ko ; `$BFFC` et `$FFFC` avec 32 et 48 Ko), dernier
    /// octet que le BASIC laisse aux chaînes.
    pub fn memsize(self) -> u16 {
        match self {
            Self::K16 => 0x7FFC,
            Self::K32 => 0xBFFC,
            Self::K48 => 0xFFFC,
        }
    }
}

/// Nombre d'octets de synchronisation avant l'en-tête, avant et après les
/// données.
const SYNC: usize = 10;
/// Taille de l'en-tête.
const HEADER: usize = 22;

/// Fichier relu d'une cassette `.k7`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct K7File {
    /// Type (`'M'` ou `' '`).
    pub file_type: u8,
    /// Nom (sans les `$00` de remplissage).
    pub name: String,
    /// Adresse de chargement.
    pub load: u16,
    /// Données.
    pub data: Vec<u8>,
}

/// Somme des octets sur 16 bits (champ de contrôle de l'en-tête).
fn checksum(data: &[u8]) -> u16 {
    data.iter().fold(0u16, |s, &b| s.wrapping_add(u16::from(b)))
}

/// Cassette `.k7` d'un fichier de code machine (type `'M'`) chargé en
/// `load` par `CLOAD"NOM"`.
///
/// ```
/// use sprite_formats::native::vg5000::{k7_file, read_k7};
/// let k7 = k7_file("DEMO", 0x5000, &[1, 2, 3]).unwrap();
/// assert_eq!(k7.len(), 10 + 22 + 10 + 3 + 10);
/// assert_eq!(&k7[10..17], b"MDEMO\0\0");
/// let f = read_k7(&k7).unwrap();
/// assert_eq!((f.name.as_str(), f.load, f.data), ("DEMO", 0x5000, vec![1, 2, 3]));
/// ```
///
/// # Erreurs
/// Nom vide, de plus de 6 caractères ou hors des majuscules et chiffres
/// ASCII ; données de plus de 65 535 octets.
pub fn k7_file(name: &str, load: u16, data: &[u8]) -> Result<Vec<u8>, FormatError> {
    k7(K7_MACHINE, name, load, data)
}

/// Cassette `.k7` d'un programme BASIC tokenisé (type `' '`, adresse
/// [`TXTTAB`]) : `CLOAD"NOM"` puis `RUN`. `program` = mémoire de `TXTTAB`
/// à `VARTAB − 1` (lignes, puis les deux octets nuls de fin), comme
/// `CSAVE` l'écrit.
///
/// ```
/// use sprite_formats::native::vg5000::{K7_BASIC, TXTTAB, k7_basic, read_k7};
/// let p = [0x03, 0x4A, 10, 0, 0x80, 0, 0, 0];
/// let f = read_k7(&k7_basic("DEMO", &p).unwrap()).unwrap();
/// assert_eq!((f.file_type, f.load, f.data.len()), (K7_BASIC, TXTTAB, 8));
/// ```
///
/// # Erreurs
/// Comme [`k7_file`].
pub fn k7_basic(name: &str, program: &[u8]) -> Result<Vec<u8>, FormatError> {
    k7(K7_BASIC, name, TXTTAB, program)
}

/// Cassette d'un fichier de type `file_type`.
fn k7(file_type: u8, name: &str, load: u16, data: &[u8]) -> Result<Vec<u8>, FormatError> {
    if name.is_empty()
        || name.len() > 6
        || !name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return Err(FormatError::Unsupported(tr!(
            "nom de cassette « {name} » : 1 à 6 lettres majuscules ou chiffres"
        )));
    }
    let len = u16::try_from(data.len()).map_err(|_| {
        FormatError::Unsupported(tr!(
            "{} octets : plus que les 65 535 adressables par le Z80",
            data.len()
        ))
    })?;
    let mut out = vec![0xD3; SYNC];
    let mut header = [0u8; HEADER];
    header[0] = file_type;
    header[1..1 + name.len()].copy_from_slice(name.as_bytes());
    header[16..18].copy_from_slice(&load.to_le_bytes());
    header[18..20].copy_from_slice(&len.to_le_bytes());
    header[20..22].copy_from_slice(&checksum(data).to_le_bytes());
    out.extend_from_slice(&header);
    out.extend([0xD6; SYNC]);
    out.extend_from_slice(data);
    out.extend([0; SYNC]);
    Ok(out)
}

fn corrupt(what: &str) -> FormatError {
    FormatError::Corrupt(tr!("cassette VG 5000 : {what}"))
}

/// Relit une cassette écrite par [`k7_file`] (premier fichier) en
/// contrôlant synchronisations, longueur et somme.
///
/// # Erreurs
/// Fichier tronqué, synchronisation absente ou somme fausse.
pub fn read_k7(bytes: &[u8]) -> Result<K7File, FormatError> {
    let sync = |at: usize, v: u8| {
        bytes
            .get(at..at + SYNC)
            .is_some_and(|s| s.iter().all(|&b| b == v))
    };
    if !sync(0, 0xD3) {
        return Err(corrupt("synchronisation de l'en-tête absente"));
    }
    let header = bytes
        .get(SYNC..SYNC + HEADER)
        .ok_or_else(|| corrupt("en-tête tronqué"))?;
    let load = u16::from_le_bytes([header[16], header[17]]);
    let len = usize::from(u16::from_le_bytes([header[18], header[19]]));
    let sum = u16::from_le_bytes([header[20], header[21]]);
    let at = SYNC + HEADER;
    if !sync(at, 0xD6) {
        return Err(corrupt("synchronisation des données absente"));
    }
    let data = bytes
        .get(at + SYNC..at + SYNC + len)
        .ok_or_else(|| corrupt("données tronquées"))?
        .to_vec();
    if checksum(&data) != sum {
        return Err(corrupt("somme de contrôle fausse"));
    }
    let name = header[1..7]
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| char::from(b))
        .collect();
    Ok(K7File {
        file_type: header[0],
        name,
        load,
        data,
    })
}

/// Modèle de l'écran tel que le programme d'exemple le règle : EF9345 en
/// codes longs, `DOR` des jeux `sets`, `ROR` = `$08`, marge de `MAT`
/// ([`SPRITE_MAT`] : cyan, comme le BASIC).
pub fn screen(sets: Sets) -> Screen {
    let mut s = Screen::new();
    s.dor = sets.dor;
    s.margin = SPRITE_MAT & 7;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn k7_header_matches_the_csave_layout() {
        let data: Vec<u8> = (0..=255).collect();
        let k7 = k7_file("SPRITE", 0x5000, &data).unwrap();
        // 10 × $D3, type, nom, 9 nuls, adresse, longueur, somme (Z80).
        assert!(k7[..10].iter().all(|&b| b == 0xD3));
        assert_eq!(&k7[10..17], b"MSPRITE");
        assert!(k7[17..26].iter().all(|&b| b == 0));
        assert_eq!(&k7[26..32], &[0x00, 0x50, 0x00, 0x01, 0x80, 0x7F]);
        // MAME : longueur des données lue 4 octets avant le premier $D6.
        assert_eq!(u16::from_le_bytes([k7[28], k7[29]]) + 20, 276);
        assert!(k7[32..42].iter().all(|&b| b == 0xD6));
        assert!(k7[k7.len() - 10..].iter().all(|&b| b == 0));
        assert_eq!(read_k7(&k7).unwrap().data, data);
        let mut bad = k7.clone();
        bad[50] ^= 1;
        assert!(read_k7(&bad).is_err());
        assert!(k7_file("sprite", 0x5000, &data).is_err());
        assert!(k7_file("TROPLONG", 0x5000, &data).is_err());
        assert!(k7_file("", 0x5000, &data).is_err());
    }

    #[test]
    fn basic_k7_header_matches_csave() {
        // CSAVE"TESTB" relevé dans MAME : type ' ', adresse $49FC, longueur
        // VARTAB − TXTTAB (deux octets nuls de fin compris).
        let p = [0x03, 0x4A, 10, 0, 0x80, 0, 0, 0];
        let k7 = k7_basic("TESTB", &p).unwrap();
        assert_eq!(&k7[10..16], b" TESTB");
        assert!(k7[17..26].iter().all(|&b| b == 0));
        assert_eq!(&k7[26..32], &[0xFC, 0x49, 8, 0, 0xD7, 0x00]);
        assert_eq!(read_k7(&k7).unwrap().data, p);
        assert!(k7_basic("NOMTROPLONG", &p).is_err());
        assert_eq!(
            [Memory::K16, Memory::K32, Memory::K48].map(Memory::memsize),
            [0x7FFC, 0xBFFC, 0xFFFC]
        );
        assert_eq!(Memory::parse("32"), Some(Memory::K32));
        assert_eq!(Memory::parse("24"), None);
    }

    #[test]
    fn example_area_is_below_the_basic_stack() {
        // TXTTAB = $49FC ; SP = $7FBE au repos (16 Ko).
        const { assert!(ORG > 0x49FC && END < 0x7FBE - 256) };
        let s = screen(sprite_hardware::ef9345::QUADRICHROME_UPPER);
        assert_eq!((s.dor, s.ror, s.margin), (0x13, 0x08, 6));
    }
}
