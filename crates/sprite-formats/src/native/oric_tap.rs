//! Oric Atmos : tokenisation d'un programme BASIC et cassette `.tap`.
//!
//! Référence : `[oric-basic]` dans `docs/hardware/verification.md` (ROM
//! BASIC 1.1 désassemblée : table des mots-clés en `$C0EA`, `TokeniseLine`
//! en `$C5FA`, `CSAVE` en `$E909`, en-tête de cassette en `$E607`, `CLOAD`
//! en `$E85B` ; symboles d'Oricutron `basic11b.sym`).
//!
//! **Tokenisation** (copie de `TokeniseLine`) : les mots-clés de la table
//! (119, jetons `$80`–`$F6`, dans l'ordre de la ROM) sont cherchés à chaque
//! position, le premier qui correspond l'emporte, même au milieu d'un nom ;
//! les espaces sont conservés ; `?` devient `PRINT` ; les chiffres et
//! `0`–`;` ne sont jamais le début d'un mot-clé ; une chaîne entre
//! guillemets, le reste d'une instruction `DATA` (jusqu'au `:`) et le reste
//! d'une ligne `REM` sont recopiés tels quels. Les mots-clés sont en
//! majuscules : un texte en minuscules ne serait pas tokenisé.
//!
//! **Programme en mémoire** (à partir de `$0501`) : pour chaque ligne,
//! adresse de la ligne suivante (16 bits, petit-boutiste), numéro (16 bits,
//! petit-boutiste), jetons, `00` ; puis `00 00`.
//!
//! **Cassette** : `$16` × 4, `$24`, puis les 9 octets d'en-tête écrits par
//! la ROM de `$02B0` à `$02A8` : `00`, `00`, type (`00` : BASIC), démarrage
//! automatique (non nul : `RUN` après le chargement ; `CSAVE "X",AUTO`
//! écrit `$C7`), dernière adresse (poids fort d'abord), première adresse
//! (poids fort d'abord), `00` ; nom terminé par `00` ; données de la
//! première à la dernière adresse **incluse**. Pour un programme BASIC,
//! `CSAVE` prend la fin du programme (`VARTAB`, `$9C/$9D`) comme dernière
//! adresse et `CLOAD` la remet dans `VARTAB` : la dernière adresse est donc
//! celle qui suit le `00 00` final, et un octet de plus est enregistré.

use crate::error::FormatError;
use sprite_i18n::tr;

/// Mots-clés de la ROM BASIC 1.1 de l'Atmos, jeton `$80 + rang`.
pub const KEYWORDS: [&str; 119] = [
    "END", "EDIT", "STORE", "RECALL", "TRON", "TROFF", "POP", "PLOT", "PULL", "LORES", "DOKE",
    "REPEAT", "UNTIL", "FOR", "LLIST", "LPRINT", "NEXT", "DATA", "INPUT", "DIM", "CLS", "READ",
    "LET", "GOTO", "RUN", "IF", "RESTORE", "GOSUB", "RETURN", "REM", "HIMEM", "GRAB", "RELEASE",
    "TEXT", "HIRES", "SHOOT", "EXPLODE", "ZAP", "PING", "SOUND", "MUSIC", "PLAY", "CURSET",
    "CURMOV", "DRAW", "CIRCLE", "PATTERN", "FILL", "CHAR", "PAPER", "INK", "STOP", "ON", "WAIT",
    "CLOAD", "CSAVE", "DEF", "POKE", "PRINT", "CONT", "LIST", "CLEAR", "GET", "CALL", "!", "NEW",
    "TAB(", "TO", "FN", "SPC(", "@", "AUTO", "ELSE", "THEN", "NOT", "STEP", "+", "-", "*", "/",
    "^", "AND", "OR", ">", "=", "<", "SGN", "INT", "ABS", "USR", "FRE", "POS", "HEX$", "&", "SQR",
    "RND", "LN", "EXP", "COS", "SIN", "TAN", "ATN", "PEEK", "DEEK", "LOG", "LEN", "STR$", "VAL",
    "ASC", "CHR$", "PI", "TRUE", "FALSE", "KEY$", "SCRN", "POINT", "LEFT$", "RIGHT$", "MID$",
];

const DATA: u8 = 0x91;
const REM: u8 = 0x9D;
const PRINT: u8 = 0xBA;

/// Début du programme BASIC (`TXTTAB`).
pub const BASIC_START: u16 = 0x0501;

/// Dernier numéro de ligne accepté.
pub const MAX_LINE: u32 = 63999;

fn ascii(c: char) -> Result<u8, FormatError> {
    if c.is_ascii() && !c.is_ascii_control() {
        Ok(c as u8)
    } else {
        Err(FormatError::Unsupported(tr!(
            "caractère « {c} » hors du jeu ASCII de l'Oric"
        )))
    }
}

/// Tokenise le texte d'une ligne (sans son numéro), comme `TokeniseLine`.
fn crunch(text: &str) -> Result<Vec<u8>, FormatError> {
    let bytes = text.chars().map(ascii).collect::<Result<Vec<u8>, _>>()?;
    let mut out = Vec::with_capacity(bytes.len());
    let mut data = false;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' {
            // Chaîne recopiée jusqu'au guillemet fermant (compris).
            out.push(c);
            i += 1;
            while i < bytes.len() {
                out.push(bytes[i]);
                i += 1;
                if out.last() == Some(&b'"') {
                    break;
                }
            }
            continue;
        }
        let stored = if c == b' ' || data || (b'0'..=b';').contains(&c) {
            i += 1;
            c
        } else if c == b'?' {
            i += 1;
            PRINT
        } else if let Some((n, k)) = KEYWORDS
            .iter()
            .enumerate()
            .find(|(_, k)| bytes[i..].starts_with(k.as_bytes()))
        {
            i += k.len();
            0x80 + n as u8
        } else {
            i += 1;
            c
        };
        out.push(stored);
        match stored {
            b':' => data = false,
            DATA => data = true,
            REM => {
                out.extend_from_slice(&bytes[i..]);
                break;
            }
            _ => {}
        }
    }
    Ok(out)
}

/// Programme tokenisé tel qu'en mémoire à partir de [`BASIC_START`] (lignes
/// « numéro texte », une par ligne de `program`), `00 00` final compris.
///
/// # Erreurs
/// Numéro de ligne absent ou au-delà de [`MAX_LINE`], caractère non ASCII.
pub fn tokenize(program: &str) -> Result<Vec<u8>, FormatError> {
    let mut out = Vec::new();
    let mut addr = usize::from(BASIC_START);
    for line in program.lines().filter(|l| !l.trim().is_empty()) {
        let line = line.trim_start();
        let digits: String = line.chars().take_while(char::is_ascii_digit).collect();
        let number: u32 = digits
            .parse()
            .map_err(|_| FormatError::Unsupported(tr!("ligne sans numéro : « {line} »")))?;
        if number > MAX_LINE {
            return Err(FormatError::Unsupported(tr!(
                "ligne {number} : le BASIC de l'Oric s'arrête à {MAX_LINE}"
            )));
        }
        let body = crunch(line[digits.len()..].trim_start())?;
        let next = addr + 4 + body.len() + 1;
        out.extend((next as u16).to_le_bytes());
        out.extend((number as u16).to_le_bytes());
        out.extend(body);
        out.push(0);
        addr = next;
    }
    out.extend([0, 0]);
    Ok(out)
}

/// Cassette `.tap` d'un programme BASIC tokenisé (sortie de [`tokenize`]),
/// lancé par `RUN` après `CLOAD ""` si `autorun` ; `name` : 16 caractères
/// au plus (tronqué), ASCII.
pub fn basic_tap(name: &str, program: &[u8], autorun: bool) -> Vec<u8> {
    let start = BASIC_START;
    let end = start + program.len() as u16;
    let mut out = vec![0x16, 0x16, 0x16, 0x16, 0x24, 0, 0, 0];
    out.push(if autorun { 0xC7 } else { 0 });
    out.extend(end.to_be_bytes());
    out.extend(start.to_be_bytes());
    out.push(0);
    out.extend(
        name.bytes()
            .filter(|b| b.is_ascii_graphic() || *b == b' ')
            .take(16),
    );
    out.push(0);
    out.extend_from_slice(program);
    // Dernière adresse incluse : un octet après le 00 00 final.
    out.push(0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lignes et jetons calculés à la main d'après la table de la ROM.
    #[test]
    fn reference_lines() {
        let p = tokenize("10 PRINT \"PRINT\":? A\n20 DATA 1,ABS,\"X\":GOTO 10\n30 REM HIRES:CALL\n40 IF A>9THEN ! 0,X:DOKE 757,B+11\n").unwrap();
        let want: Vec<u8> = [
            vec![
                0x13, 0x05, 10, 0, 0xBA, b' ', b'"', b'P', b'R', b'I', b'N', b'T', b'"', b':',
                0xBA, b' ', b'A', 0,
            ],
            vec![
                0x28, 0x05, 20, 0, 0x91, b' ', b'1', b',', b'A', b'B', b'S', b',', b'"', b'X',
                b'"', b':', 0x97, b' ', b'1', b'0', 0,
            ],
            vec![
                0x39, 0x05, 30, 0, 0x9D, b' ', b'H', b'I', b'R', b'E', b'S', b':', b'C', b'A',
                b'L', b'L', 0,
            ],
            vec![
                0x55, 0x05, 40, 0, 0x99, b' ', b'A', 0xD3, b'9', 0xC9, b' ', 0xC0, b' ', b'0',
                b',', b'X', b':', 0x8A, b' ', b'7', b'5', b'7', b',', b'B', 0xCC, b'1', b'1', 0,
            ],
            vec![0, 0],
        ]
        .concat();
        assert_eq!(p, want);
        assert!(tokenize("64000 END").is_err());
        assert!(tokenize("10 PRINT \"é\"").is_err());
        assert!(tokenize("PRINT").is_err());
    }

    #[test]
    fn tape_header() {
        let p = tokenize("10 END\n").unwrap();
        let t = basic_tap("ESSAI", &p, true);
        assert_eq!(
            &t[..14],
            &[
                0x16, 0x16, 0x16, 0x16, 0x24, 0, 0, 0, 0xC7, 0x05, 0x09, 0x05, 0x01, 0
            ]
        );
        assert_eq!(&t[14..20], b"ESSAI\0");
        assert_eq!(&t[20..], &[0x07, 0x05, 10, 0, 0x80, 0, 0, 0, 0]);
        assert_eq!(basic_tap("X", &p, false)[8], 0);
    }

    /// La table des mots-clés est celle de la ROM (`$C0EA`), quand la ROM
    /// est présente (`target/verify-cache/oric/roms/basic11b.rom`, préparée
    /// par `sprite-verify oric`, ou `ORIC_ROM`).
    #[test]
    fn keywords_match_rom() {
        let path = std::env::var_os("ORIC_ROM")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/verify-cache/oric/roms/basic11b.rom")
            });
        let Ok(rom) = std::fs::read(&path) else {
            eprintln!("ROM basic11b.rom absente : table non comparée");
            return;
        };
        let mut words = Vec::new();
        let mut word = String::new();
        for &b in &rom[0x00EA..] {
            if b == 0 {
                break;
            }
            word.push(char::from(b & 0x7F));
            if b & 0x80 != 0 {
                words.push(std::mem::take(&mut word));
            }
        }
        assert_eq!(words, KEYWORDS.to_vec());
    }
}
