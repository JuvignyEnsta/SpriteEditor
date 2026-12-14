//! Programmes BASIC générés (voir `docs/requirements/proposition-export-basic.md`).
//!
//! Partie commune à toutes les machines : numérotation des lignes, lignes
//! `DATA` avec **somme de contrôle par ligne**, et choix de leur forme
//! (hexadécimal en chaînes ou décimal) selon l'empreinte du programme.
//! Chaque machine a son sous-module (dialecte, appel de la routine,
//! conteneur chargeable).
//!
//! ## Langue des commentaires
//!
//! Les `REM` et les messages affichés par les programmes sont rédigés en
//! français (sans accents) et traduits dans la langue courante par
//! `sprite_i18n`. Les machines n'acceptent que l'ASCII : chaque ligne passe
//! par [`basic_ascii`] (translittération des lettres allemandes et
//! espagnoles des traductions) ; les traductions des catalogues sont
//! d'ailleurs écrites sans accents et assez courtes pour les limites de
//! ligne de chaque BASIC (test `tests/i18n_exports.rs`). Les mots-clés,
//! noms de variables et de procédures ne sont jamais traduits.

pub mod adam;
pub mod alice;
pub mod amos;
pub mod apple2;
pub mod aquarius;
pub mod atari8;
pub mod c64;
pub mod cpc;
pub mod cpcplus;
pub mod dai;
pub mod dragon;
pub mod electron;
pub mod enterprise;
pub mod exl100;
pub mod gwbasic;
pub mod lynx;
pub mod msx;
pub mod msx_bmp;
pub mod oric;
pub mod plus4;
pub mod ql;
pub mod rp6502;
pub mod sam;
pub mod stos;
pub mod thomson;
pub mod vg5000;
pub mod zx;
pub mod zx_boriel;

use crate::error::FormatError;
use crate::export::ExportOptions;
use sprite_i18n::{t, tr};

/// Forme des lignes `DATA`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataFormat {
    /// Octets en hexadécimal dans une chaîne (`DATA "3E01CD…",somme`).
    Hex,
    /// Octets en décimal (`DATA n,o1,…,on,somme`).
    Decimal,
}

impl DataFormat {
    /// Libellé dans la langue courante (manifestes).
    pub fn label(self) -> &'static str {
        match self {
            DataFormat::Hex => t("hexadécimal"),
            DataFormat::Decimal => t("décimal"),
        }
    }
}

/// Choix de la forme des `DATA` demandé par l'option `data` : `auto`
/// (la plus compacte), `hex` ou `decimal`.
///
/// # Erreurs
/// Valeur inconnue.
pub fn data_choice(options: &ExportOptions) -> Result<Option<DataFormat>, FormatError> {
    match options.get("data").map(str::to_lowercase).as_deref() {
        None | Some("auto") => Ok(None),
        Some("hex" | "hexa" | "hexadecimal") => Ok(Some(DataFormat::Hex)),
        Some("decimal" | "dec") => Ok(Some(DataFormat::Decimal)),
        Some(v) => Err(FormatError::Unsupported(tr!(
            "option data : « {v} » (auto, hex ou decimal attendu)"
        ))),
    }
}

/// Contenu des lignes `DATA` (sans le mot-clé ni le numéro) pour `bytes` :
/// chaque ligne porte un bloc d'octets suivi de sa somme (entier sur 16
/// bits, au plus 32 × 255).
pub fn data_payloads(bytes: &[u8], format: DataFormat) -> Vec<String> {
    let per_line = match format {
        DataFormat::Hex => 32,
        DataFormat::Decimal => 16,
    };
    data_payloads_per_line(bytes, format, per_line)
}

/// Comme [`data_payloads`], avec `per_line` octets par ligne (lignes plus
/// courtes pour un éditeur d'écran limité, comme les 80 caractères du
/// C64).
pub fn data_payloads_per_line(bytes: &[u8], format: DataFormat, per_line: usize) -> Vec<String> {
    let per_line = per_line.max(1);
    bytes
        .chunks(per_line)
        .map(|chunk| {
            let sum: u32 = chunk.iter().map(|&b| u32::from(b)).sum();
            match format {
                DataFormat::Hex => {
                    let hex: String = chunk.iter().map(|b| format!("{b:02X}")).collect();
                    format!("\"{hex}\",{sum}")
                }
                DataFormat::Decimal => {
                    let list: Vec<String> = chunk.iter().map(u8::to_string).collect();
                    format!("{},{},{sum}", chunk.len(), list.join(","))
                }
            }
        })
        .collect()
}

/// Programme BASIC en construction : lignes numérotées à partir de `start`,
/// de `step` en `step`.
#[derive(Debug, Clone)]
pub struct Program {
    lines: Vec<(u32, String)>,
    next: u32,
    step: u32,
}

impl Program {
    /// Programme vide.
    pub fn new(start: u32, step: u32) -> Self {
        Self {
            lines: Vec::new(),
            next: start,
            step: step.max(1),
        }
    }

    /// Numéro de la prochaine ligne.
    pub fn next_number(&self) -> u32 {
        self.next
    }

    /// Pas de numérotation.
    pub fn step(&self) -> u32 {
        self.step
    }

    /// Ajoute une ligne ; retourne son numéro. Le texte passe par
    /// [`basic_ascii`] (sans effet sur une ligne déjà en ASCII).
    pub fn line(&mut self, text: impl Into<String>) -> u32 {
        let n = self.next;
        let text = text.into();
        let text = if text.is_ascii() {
            text
        } else {
            basic_ascii(&text)
        };
        self.lines.push((n, text));
        self.next += self.step;
        n
    }

    /// Dernier numéro attribué.
    pub fn last_number(&self) -> Option<u32> {
        self.lines.last().map(|(n, _)| *n)
    }

    /// Texte du programme (une ligne par ligne BASIC, fins de ligne `\n`).
    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(|(n, t)| format!("{n} {t}\n"))
            .collect()
    }
}

/// Texte ASCII pour un commentaire ou une chaîne BASIC : lettres
/// accentuées françaises (et `á`, `í`, `ó`, `ú`, `ñ` espagnols) ramenées à
/// leur lettre de base, guillemets remplacés par `'`, autres caractères non
/// ASCII par `?`.
pub fn ascii_text(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'À' | 'Â' | 'Ä' => 'A',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'î' | 'ï' => 'i',
            'Î' | 'Ï' => 'I',
            'ô' | 'ö' => 'o',
            'Ô' | 'Ö' => 'O',
            'ù' | 'û' | 'ü' => 'u',
            'Ù' | 'Û' | 'Ü' => 'U',
            'ç' => 'c',
            'Ç' => 'C',
            'á' => 'a',
            'Á' => 'A',
            'í' => 'i',
            'Í' => 'I',
            'ó' => 'o',
            'Ó' => 'O',
            'ú' => 'u',
            'Ú' => 'U',
            'ñ' => 'n',
            'Ñ' => 'N',
            '"' => '\'',
            c if c.is_ascii() && !c.is_ascii_control() => c,
            _ => '?',
        })
        .collect()
}

/// Garde de jeu de caractères pour une ligne de programme : les caractères
/// ASCII (dont `"`) sont conservés ; les lettres accentuées des
/// traductions sont translittérées à la manière de leur langue (`ä` → `ae`,
/// `ö` → `oe`, `ü` → `ue`, `ß` → `ss`, `ñ` → `n`, `é` → `e`…), les signes
/// `¿` et `¡` supprimés, tout autre caractère non ASCII remplacé par `?`.
///
/// ```
/// use sprite_formats::basic::basic_ascii;
/// assert_eq!(basic_ascii("REM Größe ¿año?"), "REM Groesse ano?");
/// assert_eq!(basic_ascii("PRINT \"OK\""), "PRINT \"OK\"");
/// ```
pub fn basic_ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            c if c.is_ascii() => out.push(c),
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'Ä' => out.push_str("Ae"),
            'Ö' => out.push_str("Oe"),
            'Ü' => out.push_str("Ue"),
            'ß' => out.push_str("ss"),
            '¿' | '¡' => {}
            c => out.push_str(&ascii_text(c.encode_utf8(&mut [0; 4]))),
        }
    }
    out
}

/// Nombre de tampons de fond demandé par l'option `fonds` (0 à 16, 1 par
/// défaut) : chaque tampon garde ce qu'un affichage a recouvert, pour le
/// restaurer ensuite.
///
/// # Erreurs
/// Valeur hors de 0–16.
pub fn slots(options: &ExportOptions) -> Result<u8, FormatError> {
    Ok(options.number("fonds", 1, 0..=16)? as u8)
}

/// Options de numérotation communes (`ligne`, `pas`).
///
/// # Erreurs
/// Valeurs hors bornes.
pub fn numbering(options: &ExportOptions, max_line: u32) -> Result<(u32, u32), FormatError> {
    Ok((
        options.number("ligne", 10, 1..=max_line)?,
        options.number("pas", 10, 1..=1000)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_payloads_and_checksums() {
        let bytes: Vec<u8> = (0..40).collect();
        let hex = data_payloads(&bytes, DataFormat::Hex);
        assert_eq!(hex.len(), 2);
        assert!(hex[0].starts_with("\"000102"));
        assert!(hex[0].ends_with(&format!(",{}", (0..32).sum::<u32>())));
        let dec = data_payloads(&bytes, DataFormat::Decimal);
        assert_eq!(dec.len(), 3);
        assert_eq!(
            dec[2],
            format!("8,32,33,34,35,36,37,38,39,{}", (32..40).sum::<u32>())
        );
        let mut p = Program::new(100, 5);
        assert_eq!(p.line("PRINT 1"), 100);
        assert_eq!(p.line("END"), 105);
        assert_eq!(p.text(), "100 PRINT 1\n105 END\n");
        assert_eq!(ascii_text("Héros « été » \"x\""), "Heros ? ete ? 'x'");
        assert_eq!(basic_ascii("Fläche ñ ¡sí! « x »"), "Flaeche n si! ? x ?");
        p.line("REM Größe");
        assert!(p.text().ends_with("110 REM Groesse\n"));
    }
}
