//! Matra Alice 32 et Alice 90 : sprites en **caractères redéfinis** de
//! l'EF9345 (machine `alice`, modes `sw-bichrome` et `sw-quadrichrome`),
//! modèle de l'écran et cassettes `.c10` (`CLOADM`).
//!
//! Références : `[alice]` et `[ef9345]` dans `docs/hardware/verification.md`
//! (fiche technique de l'EF9345 ; MAME 0.264 `ef9345.cpp`, `mc10.cpp`,
//! `coco_cas.cpp`). Règles de l'EF9345 : [`sprite_hardware::ef9345`] ;
//! table des caractères, frames et modèle de l'écran, partagés avec le
//! VG 5000 : [`crate::native::ef9345`] (ré-exportés ici).
//!
//! ## Table des caractères (`.alc`) et frame (`.alf`)
//!
//! Formats décrits dans [`crate::native::ef9345`] (communs à l'Alice et au
//! VG 5000).
//!
//! ## Cassette `.c10` (`CLOADM`)
//!
//! Même format que les cassettes `.cas` du Color Computer et du Dragon
//! ([`crate::native::dragon::cas_file`]) : MAME 0.264 lit les cassettes de
//! l'Alice par `coco_cas.cpp` (`alice32_cassette_formats` : `cas`, `c10`,
//! `k7`). En-tête relevé par `sprite-verify alice` : nom (8), type 2, deux
//! octets nuls, adresse d'exécution puis de chargement, poids fort d'abord.

use crate::error::FormatError;
use sprite_i18n::tr;

pub use super::ef9345::{
    BLANK_CODE, COLUMNS, Cell, Charset, GLYPH_ENTRY, IMAGE_HEIGHT, IMAGE_WIDTH, SCREEN_ROWS,
    Screen, encode_frame, encoded_len, plain_attribute,
};

/// Cassette `.c10` d'un programme BASIC tokenisé (`CLOAD"NOM"` puis
/// `RUN`) : en-tête de 15 octets comme celui que `CSAVE` construit en
/// `$325F` (relevé dans MAME 0.264, section `[alice-basic]` de
/// `docs/hardware/verification.md`) : nom sur 8 octets, type 0 (programme
/// BASIC), drapeaux ASCII et de pause à 0, `$0000`, puis la **longueur du
/// programme** (poids fort d'abord) ; `program` = octets de `TXTTAB` à
/// `VARTAB` − 1 (lignes, puis les deux octets nuls de fin), en blocs de
/// 255 octets. Lecture : [`crate::native::dragon::read_cas`] (la longueur
/// y paraît comme adresse de chargement).
///
/// ```
/// use sprite_formats::native::alice::c10_basic;
/// use sprite_formats::native::dragon::read_cas;
/// let f = read_cas(&c10_basic("PROBE", &[0x33, 0x4E, 0, 1, 0x83, 0x20, 0x41, 0, 0, 0]).unwrap()).unwrap();
/// assert_eq!((f.name.as_str(), f.file_type, f.exec, f.load), ("PROBE", 0, 0, 10));
/// assert_eq!(f.data.len(), 10);
/// ```
///
/// # Erreurs
/// Nom vide, de plus de 8 caractères ou non ASCII ; programme de plus de
/// 65 535 octets.
pub fn c10_basic(name: &str, program: &[u8]) -> Result<Vec<u8>, FormatError> {
    let len = u16::try_from(program.len()).map_err(|_| {
        FormatError::Unsupported(tr!(
            "programme de {} octets : plus que les 65 535 adressables par le 6803",
            program.len()
        ))
    })?;
    // Arguments : type, adresse de chargement (octets 13-14 de l'en-tête),
    // adresse d'exécution (octets 11-12).
    crate::native::dragon::cas_with_type(name, 0, len, 0, program)
}

/// Organisation mémoire des programmes d'exemple (option `memoire`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    /// Alice 32 de base : 8 Ko de RAM, `$3000`–`$4FFF`.
    K8,
    /// Alice 32 avec extension de 16 Ko (option `-ramsize 24K` de MAME) :
    /// `$3000`–`$8FFF`.
    K24,
    /// Alice 90 : 32 Ko, `$3000`–`$AFFF`.
    K32,
}

impl Memory {
    /// Adresse de chargement des programmes d'exemple, la même partout :
    /// au-dessus du début du programme BASIC (`$3346`, relevé dans MAME).
    pub const ORG: u16 = 0x3400;

    /// Option `memoire` : `8`, `24` ou `32` (Ko).
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "8" => Some(Self::K8),
            "24" => Some(Self::K24),
            "32" => Some(Self::K32),
            _ => None,
        }
    }

    /// Taille de la RAM en Ko.
    pub fn kib(self) -> u32 {
        match self {
            Self::K8 => 8,
            Self::K24 => 24,
            Self::K32 => 32,
        }
    }

    /// Fin (exclue) de la zone du programme : environ 400 octets sous la
    /// pile du BASIC relevée dans MAME 0.264 (`S` = `$4F90`, `$8F90`,
    /// `$AF90` ; `$4F88` pendant `CLOADM`), pour laisser la pile intacte.
    pub fn end(self) -> u16 {
        match self {
            Self::K8 => 0x4E00,
            Self::K24 => 0x8E00,
            Self::K32 => 0xAE00,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_options() {
        assert_eq!(Memory::parse("8"), Some(Memory::K8));
        assert_eq!(Memory::parse("32").map(Memory::end), Some(0xAE00));
        assert_eq!(Memory::parse("16"), None);
        // Le programme commence après le texte BASIC vide (TXTTAB = $3346).
        const { assert!(Memory::ORG > 0x3348) };
        assert_eq!(Memory::K24.kib(), 24);
    }

    #[test]
    fn screen_starts_with_the_alice_basic_registers() {
        use sprite_hardware::profiles::alice::basic;
        let s = Screen::new();
        assert_eq!(
            (s.dor, s.ror, s.margin),
            (basic::DOR, basic::ROR, basic::MAT & 7)
        );
    }
}
