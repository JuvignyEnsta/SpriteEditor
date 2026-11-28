//! ZX Spectrum : tokenisation d'un programme Sinclair BASIC et fichier
//! cassette `.tap`, pour charger un programme dans un émulateur (Fuse :
//! `--tape`, chargement automatique).
//!
//! Références : *ZX Spectrum BASIC Programming* (Sinclair, 1982), annexe A
//! (jeu de caractères : mots-clés `&A5` RND … `&FF` COPY) et chapitre 24
//! (mémoire : ligne = numéro sur 2 octets **gros-boutiste**, longueur sur
//! 2 octets petit-boutiste, texte, `&0D`) ; format `.tap` (blocs précédés
//! de leur longueur sur 2 octets, octet d'indicateur `&00` en-tête / `&FF`
//! données, octet de contrôle = OU exclusif de l'indicateur et des
//! données).
//!
//! Tokenisation, conçue pour les programmes produits par l'éditeur :
//!
//! - mots-clés en majuscules → un octet (les mots-clés à espace « GO TO »,
//!   « GO SUB », « DEF FN », « OPEN # », « CLOSE # » sont reconnus avec ou
//!   sans espace) ; un mot-clé alphabétique doit être isolé (pas de lettre
//!   ni de chiffre accolé) ;
//! - nombre littéral (chiffres hors d'un nom de variable) : chiffres ASCII
//!   suivis de `&0E` et de sa forme cachée sur 5 octets ; seuls les
//!   **entiers** 0–65 535 sont acceptés (forme entière `00 00 lo hi 00`) ;
//! - espaces hors chaînes supprimés ; chaînes et texte après `REM` copiés
//!   tels quels.

use crate::error::FormatError;

/// Mots-clés du Spectrum 48K, du code `&A5` au code `&FF`.
const KEYWORDS: [&str; 91] = [
    "RND",
    "INKEY$",
    "PI",
    "FN",
    "POINT",
    "SCREEN$",
    "ATTR",
    "AT",
    "TAB",
    "VAL$",
    "CODE",
    "VAL",
    "LEN",
    "SIN",
    "COS",
    "TAN",
    "ASN",
    "ACS",
    "ATN",
    "LN",
    "EXP",
    "INT",
    "SQR",
    "SGN",
    "ABS",
    "PEEK",
    "IN",
    "USR",
    "STR$",
    "CHR$",
    "NOT",
    "BIN",
    "OR",
    "AND",
    "<=",
    ">=",
    "<>",
    "LINE",
    "THEN",
    "TO",
    "STEP",
    "DEF FN",
    "CAT",
    "FORMAT",
    "MOVE",
    "ERASE",
    "OPEN #",
    "CLOSE #",
    "MERGE",
    "VERIFY",
    "BEEP",
    "CIRCLE",
    "INK",
    "PAPER",
    "FLASH",
    "BRIGHT",
    "INVERSE",
    "OVER",
    "OUT",
    "LPRINT",
    "LLIST",
    "STOP",
    "READ",
    "DATA",
    "RESTORE",
    "NEW",
    "BORDER",
    "CONTINUE",
    "DIM",
    "REM",
    "FOR",
    "GO TO",
    "GO SUB",
    "INPUT",
    "LOAD",
    "LIST",
    "LET",
    "PAUSE",
    "NEXT",
    "POKE",
    "PRINT",
    "PLOT",
    "RUN",
    "SAVE",
    "RANDOMIZE",
    "IF",
    "CLS",
    "DRAW",
    "CLEAR",
    "RETURN",
    "COPY",
];

/// Code du mot-clé `REM`.
const REM: u8 = 0xEA;

/// Formes reconnues d'un mot-clé (avec et sans espace intérieur).
fn spellings(k: &str) -> Vec<String> {
    let mut v = vec![k.to_owned()];
    if k.contains(' ') {
        v.push(k.replace(' ', ""));
    }
    v
}

/// Tokenise le texte d'une ligne (sans son numéro).
fn tokenize_text(text: &str) -> Result<Vec<u8>, FormatError> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '$';
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            out.push(b'"');
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                out.push(ascii(chars[i])?);
                i += 1;
            }
            if i < chars.len() {
                out.push(b'"');
                i += 1;
            }
            continue;
        }
        if c == ' ' {
            i += 1;
            continue;
        }
        // Mot-clé le plus long qui commence ici.
        let prev_word = i > 0 && is_word(chars[i - 1]);
        let mut best: Option<(usize, u8)> = None;
        for (n, k) in KEYWORDS.iter().enumerate() {
            for sp in spellings(k) {
                let len = sp.chars().count();
                if i + len > chars.len() {
                    continue;
                }
                let cand: String = chars[i..i + len].iter().collect();
                if cand != sp {
                    continue;
                }
                let alpha_start = sp.starts_with(|ch: char| ch.is_ascii_alphabetic());
                let alpha_end = sp.ends_with(|ch: char| ch.is_ascii_alphabetic());
                if alpha_start && prev_word {
                    continue;
                }
                if alpha_end && i + len < chars.len() && is_word(chars[i + len]) {
                    continue;
                }
                if best.is_none_or(|(l, _)| len > l) {
                    best = Some((len, 0xA5 + n as u8));
                }
            }
        }
        if let Some((len, code)) = best {
            out.push(code);
            i += len;
            if code == REM {
                let rest: String = chars[i..].iter().collect();
                for ch in rest.strip_prefix(' ').unwrap_or(&rest).chars() {
                    out.push(ascii(ch)?);
                }
                return Ok(out);
            }
            continue;
        }
        // Nombre littéral (pas à l'intérieur d'un nom de variable).
        if c.is_ascii_digit() && !prev_word {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i < chars.len() && chars[i] == '.' {
                return Err(FormatError::Unsupported(format!(
                    "nombre non entier dans « {text} »"
                )));
            }
            let digits: String = chars[start..i].iter().collect();
            let v: u32 = digits
                .parse()
                .map_err(|_| FormatError::Unsupported(format!("nombre « {digits} »")))?;
            if v > 65535 {
                return Err(FormatError::Unsupported(format!(
                    "nombre {v} hors de la forme entière (0–65 535)"
                )));
            }
            out.extend(digits.bytes());
            out.extend([0x0E, 0x00, 0x00, v as u8, (v >> 8) as u8, 0x00]);
            continue;
        }
        out.push(ascii(c)?);
        i += 1;
    }
    Ok(out)
}

/// Caractère ASCII imprimable (le jeu du Spectrum en est un sur-ensemble).
fn ascii(c: char) -> Result<u8, FormatError> {
    if c.is_ascii() && !c.is_ascii_control() {
        Ok(c as u8)
    } else {
        Err(FormatError::Unsupported(format!(
            "caractère « {c} » hors du jeu ASCII du Spectrum"
        )))
    }
}

/// Programme tokenisé (lignes « numéro texte », une par ligne de `program`).
///
/// # Erreurs
/// Numéro de ligne absent ou au-delà de 9999, caractère non ASCII, nombre
/// non entier ou supérieur à 65 535.
pub fn tokenize(program: &str) -> Result<Vec<u8>, FormatError> {
    let mut out = Vec::new();
    for line in program.lines().filter(|l| !l.trim().is_empty()) {
        let line = line.trim_start();
        let digits: String = line.chars().take_while(char::is_ascii_digit).collect();
        let number: u32 = digits
            .parse()
            .map_err(|_| FormatError::Unsupported(format!("ligne sans numéro : « {line} »")))?;
        if number > 9999 {
            return Err(FormatError::Unsupported(format!(
                "ligne {number} : le Spectrum s'arrête à 9999"
            )));
        }
        let mut body = tokenize_text(&line[digits.len()..])?;
        body.push(0x0D);
        out.extend((number as u16).to_be_bytes());
        out.extend((body.len() as u16).to_le_bytes());
        out.extend(body);
    }
    Ok(out)
}

/// Bloc `.tap` (longueur, indicateur, données, contrôle).
fn tap_block(flag: u8, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 4);
    out.extend(((data.len() + 2) as u16).to_le_bytes());
    out.push(flag);
    out.extend_from_slice(data);
    out.push(data.iter().fold(flag, |a, &b| a ^ b));
    out
}

/// Fichier `.tap` d'un programme BASIC tokenisé, lancé à la ligne
/// `autostart` après `LOAD ""` ; `name` : 10 caractères au plus.
pub fn program_tap(name: &str, program: &[u8], autostart: u16) -> Vec<u8> {
    let mut header = vec![0u8];
    let mut n = [b' '; 10];
    for (d, s) in n.iter_mut().zip(name.bytes().filter(u8::is_ascii_graphic)) {
        *d = s;
    }
    header.extend(n);
    header.extend((program.len() as u16).to_le_bytes());
    header.extend(autostart.to_le_bytes());
    header.extend((program.len() as u16).to_le_bytes());
    let mut out = tap_block(0x00, &header);
    out.extend(tap_block(0xFF, program));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizer_reference_lines() {
        // 10 PRINT "A";x : PRINT = &F5, chaîne copiée, x en ASCII.
        let t = tokenize("10 PRINT \"A\";x\n").unwrap();
        assert_eq!(
            t,
            vec![
                0x00, 0x0A, 0x07, 0x00, 0xF5, b'"', b'A', b'"', b';', b'x', 0x0D
            ]
        );
        // 20 GO TO 10 : GO TO = &EC, 10 suivi de sa forme cachée.
        let t = tokenize("20 GO TO 10").unwrap();
        assert_eq!(
            t,
            vec![
                0x00, 0x14, 0x0A, 0x00, 0xEC, b'1', b'0', 0x0E, 0x00, 0x00, 10, 0, 0x00, 0x0D
            ]
        );
        // Mot-clé isolé : « TOP » est une variable, « a1 » aussi (chiffre
        // dans un nom), <> est un mot-clé, REM garde son texte.
        let t = tokenize("1 LET TOP=a1<>2:REM GO TO x").unwrap();
        assert_eq!(
            &t[4..],
            &[
                0xF1, b'T', b'O', b'P', b'=', b'a', b'1', 0xC9, b'2', 0x0E, 0, 0, 2, 0, 0, b':',
                0xEA, b'G', b'O', b' ', b'T', b'O', b' ', b'x', 0x0D
            ]
        );
        assert!(tokenize("10000 STOP").is_err());
        assert!(tokenize("10 LET a=1.5").is_err());
    }

    #[test]
    fn tap_blocks_and_checksums() {
        let prog = tokenize("10 STOP").unwrap();
        let tap = program_tap("SPRITES", &prog, 10);
        // En-tête : 17 octets de données + indicateur et contrôle (19).
        assert_eq!(&tap[0..3], &[19, 0, 0x00]);
        assert_eq!(tap[3], 0); // programme
        assert_eq!(&tap[4..14], b"SPRITES   ");
        assert_eq!(&tap[14..16], &(prog.len() as u16).to_le_bytes());
        assert_eq!(&tap[16..18], &10u16.to_le_bytes());
        let header_check = tap[2..20].iter().fold(0u8, |a, &b| a ^ b);
        assert_eq!(header_check, tap[20]);
        // Données : longueur, indicateur &FF, programme.
        assert_eq!(&tap[21..23], &((prog.len() + 2) as u16).to_le_bytes());
        assert_eq!(tap[23], 0xFF);
        assert_eq!(&tap[24..24 + prog.len()], &prog[..]);
        // Vecteur complet (31 octets), contrôles compris.
        assert_eq!(
            tap,
            vec![
                0x13, 0x00, 0x00, 0x00, b'S', b'P', b'R', b'I', b'T', b'E', b'S', b' ', b' ', b' ',
                0x06, 0x00, 0x0A, 0x00, 0x06, 0x00, 0x70, 0x08, 0x00, 0xFF, 0x00, 0x0A, 0x02, 0x00,
                0xE2, 0x0D, 0x18
            ]
        );
    }
}
