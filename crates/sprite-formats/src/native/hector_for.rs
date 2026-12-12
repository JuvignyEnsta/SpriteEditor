//! Micronique Hector HRX, MX40c, MX80c : cassette d'écrans du Forth en ROM
//! (fichier `.for`).
//!
//! Référence : `[hector-forth]` dans `docs/hardware/verification.md`
//! (désassemblage du Forth Pampuk de la ROM du HRX, D. Contant ; MAME 0.264
//! `formats/hect_tap.cpp` ; mesures dans MAME).
//!
//! ## Écran du Forth
//!
//! Le Forth Pampuk de l'Hector range un écran (« bloc ») de **798**
//! caractères : `L/SCR` = 21 lignes de `C/L` = 38 caractères, interprétés à
//! la suite (sans fin de ligne : un mot ne doit pas chevaucher deux lignes).
//! Sur cassette, chaque écran est précédé de son **nom** sur `C/NAME` = 24
//! caractères : `R/W` lit ou écrit `B/BUF + C/NAME` = **822** octets d'un
//! seul tenant (ROM du HRX, `R/W` en `$3361`, routines `$3F4B` et `$3F5A`),
//! après une amorce de synchronisation.
//!
//! ## Fichier `.for`
//!
//! Suite d'écrans de 822 octets (nom, puis texte), sans en-tête : c'est le
//! format `.for` de MAME (`hect_tap.cpp` : taille multiple de 822, chaque
//! bloc précédé de 768 périodes de synchronisation à la lecture). `1 LOAD`
//! lit le premier écran de la cassette, `-->` le suivant : le Forth ne
//! vérifie pas les noms, l'ordre de la cassette fait foi.

use crate::error::FormatError;
use sprite_i18n::tr;

/// Caractères par ligne d'écran (`C/L`).
pub const LINE_CHARS: usize = 38;

/// Lignes par écran (`L/SCR`).
pub const SCREEN_LINES: usize = 21;

/// Caractères du texte d'un écran (`B/BUF`).
pub const TEXT_BYTES: usize = LINE_CHARS * SCREEN_LINES;

/// Caractères du nom d'un écran sur cassette (`C/NAME`).
pub const NAME_BYTES: usize = 24;

/// Octets d'un écran sur cassette (`B/BUF + C/NAME`).
pub const SCREEN_BYTES: usize = NAME_BYTES + TEXT_BYTES;

/// Un écran : nom et lignes de texte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Nom (24 caractères au plus, ASCII).
    pub name: String,
    /// Lignes (21 au plus, de 38 caractères au plus, ASCII).
    pub lines: Vec<String>,
}

/// Construit un fichier `.for` : chaque écran complété par des espaces
/// (nom sur 24 caractères, lignes sur 38, 21 lignes).
///
/// # Erreurs
/// Texte non ASCII ou de contrôle, nom, ligne ou nombre de lignes trop
/// grands.
///
/// ```
/// use sprite_formats::native::hector_for::{Screen, build, read, SCREEN_BYTES};
/// let s = Screen { name: "DEMO 1/1".into(), lines: vec!["1 2 + .".into()] };
/// let bytes = build(std::slice::from_ref(&s)).unwrap();
/// assert_eq!(bytes.len(), SCREEN_BYTES);
/// assert_eq!(&bytes[24..31], b"1 2 + .");
/// assert_eq!(read(&bytes).unwrap()[0].lines[0], "1 2 + .");
/// ```
pub fn build(screens: &[Screen]) -> Result<Vec<u8>, FormatError> {
    let mut out = Vec::with_capacity(screens.len() * SCREEN_BYTES);
    for (n, s) in screens.iter().enumerate() {
        let bad = |what: &str| FormatError::Unsupported(tr!("écran Forth {} : {what}", n + 1));
        let printable = |t: &str| t.bytes().all(|b| (0x20..0x7F).contains(&b));
        if s.name.len() > NAME_BYTES || !printable(&s.name) {
            return Err(bad(&tr!(
                "nom « {} » (24 caractères ASCII au plus)",
                s.name
            )));
        }
        if s.lines.len() > SCREEN_LINES {
            return Err(bad(&tr!("{} lignes (21 au plus)", s.lines.len())));
        }
        if let Some(l) = s
            .lines
            .iter()
            .find(|l| l.len() > LINE_CHARS || !printable(l))
        {
            return Err(bad(&tr!("ligne « {l} » (38 caractères ASCII au plus)")));
        }
        out.extend(format!("{:<NAME_BYTES$}", s.name).bytes());
        for k in 0..SCREEN_LINES {
            let line = s.lines.get(k).map_or("", String::as_str);
            out.extend(format!("{line:<LINE_CHARS$}").bytes());
        }
    }
    Ok(out)
}

/// Relit un fichier `.for` (espaces de fin de nom et de ligne retirés, et
/// lignes vides de fin d'écran).
///
/// # Erreurs
/// Taille non multiple de 822 octets.
pub fn read(bytes: &[u8]) -> Result<Vec<Screen>, FormatError> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(SCREEN_BYTES) {
        return Err(FormatError::Corrupt(tr!(
            "cassette Forth de {} octets : multiple de 822 attendu",
            bytes.len()
        )));
    }
    Ok(bytes
        .chunks(SCREEN_BYTES)
        .map(|c| {
            let text = |b: &[u8]| String::from_utf8_lossy(b).trim_end().to_owned();
            let mut lines: Vec<String> = c[NAME_BYTES..].chunks(LINE_CHARS).map(text).collect();
            while lines.last().is_some_and(String::is_empty) {
                lines.pop();
            }
            Screen {
                name: text(&c[..NAME_BYTES]),
                lines,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_of_two_screens() {
        let s = [
            Screen {
                name: "A 1/2".into(),
                lines: vec!["DECIMAL".into(), "-->".into()],
            },
            Screen {
                name: "A 2/2".into(),
                lines: (0..21).map(|i| format!("{i} DROP")).collect(),
            },
        ];
        let b = build(&s).unwrap();
        assert_eq!(b.len(), 2 * 822);
        assert_eq!(&b[..5], b"A 1/2");
        assert_eq!(b[5..24], [b' '; 19]);
        assert_eq!(&b[24..31], b"DECIMAL");
        assert_eq!(&b[24 + 38..24 + 41], b"-->");
        assert_eq!(&b[822 + 24 + 20 * 38..822 + 24 + 20 * 38 + 7], b"20 DROP");
        assert_eq!(read(&b).unwrap(), s);
    }

    #[test]
    fn refusals() {
        let long = Screen {
            name: "X".into(),
            lines: vec!["A".repeat(39)],
        };
        assert!(build(&[long]).is_err());
        let many = Screen {
            name: "X".into(),
            lines: vec![String::new(); 22],
        };
        assert!(build(&[many]).is_err());
        let accent = Screen {
            name: "écran".into(),
            lines: vec![],
        };
        assert!(build(&[accent]).is_err());
        assert!(read(&[0; 821]).is_err());
        assert!(read(&[]).is_err());
    }
}
