//! Commodore 64 : tokenisation d'un programme BASIC V2 et fichier `.prg`.
//!
//! Le texte suit la convention de **petcat** (outil de VICE) : programme
//! en minuscules ASCII, qui deviennent les majuscules PETSCII du jeu de
//! caractères par défaut (`a` → `&41`) ; une majuscule ASCII deviendrait un
//! caractère graphique (`A` → `&C1`).
//!
//! Format en mémoire (et dans le `.prg`, précédé de l'adresse de
//! chargement `$0801`) : pour chaque ligne, adresse de la ligne suivante
//! (2 octets, petit-boutiste), numéro de ligne (2 octets), texte
//! tokenisé, `&00` ; le programme finit par un lien nul (`&00 &00`).
//!
//! Tokenisation, comme la routine `CRUNCH` du BASIC V2 : hors chaînes, le
//! premier mot-clé de la table (jetons `&80` END à `&CB` GO) qui commence
//! à la position courante est remplacé par son jeton, **sans** contrôle de
//! limite de mot (`toto` contient `to`) ; les espaces et les nombres
//! restent en ASCII ; après `DATA`, le texte est copié tel quel jusqu'au
//! `:` suivant hors chaîne, après `REM` jusqu'à la fin de la ligne.
//! Référence : *Commodore 64 Programmer's Reference Guide*, annexe
//! (jetons) ; contrôle par comparaison avec petcat (test).

use crate::error::FormatError;
use sprite_i18n::tr;

/// Mots-clés du BASIC V2, jetons `&80` à `&CB`, dans l'ordre de la table
/// de la ROM (l'ordre décide : `input#` avant `input`, `goto` avant `go`).
pub(crate) const KEYWORDS: [&str; 76] = [
    "end", "for", "next", "data", "input#", "input", "dim", "read", "let", "goto", "run", "if",
    "restore", "gosub", "return", "rem", "stop", "on", "wait", "load", "save", "verify", "def",
    "poke", "print#", "print", "cont", "list", "clr", "cmd", "sys", "open", "close", "get", "new",
    "tab(", "to", "fn", "spc(", "then", "not", "step", "+", "-", "*", "/", "^", "and", "or", ">",
    "=", "<", "sgn", "int", "abs", "usr", "fre", "pos", "sqr", "rnd", "log", "exp", "cos", "sin",
    "tan", "atn", "peek", "len", "str$", "val", "asc", "chr$", "left$", "right$", "mid$", "go",
];

/// Jeton de `DATA`.
const DATA: u8 = 0x83;
/// Jeton de `REM`.
const REM: u8 = 0x8F;
/// Adresse de chargement d'un programme BASIC.
pub const BASIC_START: u16 = 0x0801;

/// Caractère ASCII → PETSCII (convention petcat).
pub(crate) fn petscii(c: char) -> Result<u8, FormatError> {
    match c {
        'a'..='z' => Ok(c as u8 - 32),
        'A'..='Z' => Ok(c as u8 + 0x80),
        ' '..='@' | '[' | ']' => Ok(c as u8),
        _ => Err(FormatError::Unsupported(tr!(
            "caractère « {c} » non transcrit en PETSCII"
        ))),
    }
}

/// Tokenise le texte d'une ligne (sans son numéro).
fn crunch(text: &str) -> Result<Vec<u8>, FormatError> {
    crunch_with(text, &KEYWORDS)
}

/// Tokenise le texte d'une ligne (sans son numéro) avec la table de
/// mots-clés `keywords` (jeton `&80` + rang ; les 76 premiers mots-clés,
/// `DATA` en `&83` et `REM` en `&8F` compris, sont ceux du BASIC V2, que le
/// BASIC 3.5 du Plus/4 prolonge : voir [`super::plus4_prg`]).
pub(crate) fn crunch_with(text: &str, keywords: &[&str]) -> Result<Vec<u8>, FormatError> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut quote = false;
    let mut data = false;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            quote = !quote;
        }
        if quote || (data && c != ':') {
            out.push(petscii(c)?);
            i += 1;
            continue;
        }
        data = false;
        let rest: String = chars[i..].iter().collect();
        if let Some((n, k)) = keywords
            .iter()
            .enumerate()
            .find(|(_, k)| rest.starts_with(*k))
        {
            let token = 0x80 + n as u8;
            out.push(token);
            i += k.chars().count();
            if token == REM {
                for ch in chars[i..].iter() {
                    out.push(petscii(*ch)?);
                }
                return Ok(out);
            }
            data = token == DATA;
            continue;
        }
        out.push(petscii(c)?);
        i += 1;
    }
    Ok(out)
}

/// Fichier `.prg` (adresse de chargement `$0801` comprise) d'un programme
/// texte, une ligne BASIC par ligne (« numéro texte »).
///
/// # Erreurs
/// Ligne sans numéro ou au-delà de 63 999, caractère non transcrit,
/// programme de plus de 38 911 octets.
pub fn tokenize(program: &str) -> Result<Vec<u8>, FormatError> {
    let mut out = BASIC_START.to_le_bytes().to_vec();
    let mut addr = usize::from(BASIC_START);
    for line in program.lines().filter(|l| !l.trim().is_empty()) {
        let line = line.trim_start();
        let digits: String = line.chars().take_while(char::is_ascii_digit).collect();
        let number: u32 = digits
            .parse()
            .map_err(|_| FormatError::Unsupported(tr!("ligne sans numéro : « {line} »")))?;
        if number > 63999 {
            return Err(FormatError::Unsupported(tr!(
                "ligne {number} : le BASIC V2 s'arrête à 63 999"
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
    if out.len() - 2 > 0xA000 - usize::from(BASIC_START) {
        return Err(FormatError::Unsupported(tr!(
            "programme trop long pour la mémoire BASIC du C64"
        )));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "10 print \"hello\";a$:rem toto goto\n20 data 1,2,\"ab\",toto:for i=1 to 10:next\n30 if a>9 then poke 53248,peek(53248)or 2:goto 10\n40 x=int(2^h+.5):t=ti:input#1,a\n";

    /// Octets produits par `petcat -w2` (VICE 3.7.1) pour [`SAMPLE`].
    const PETCAT: [u8; 129] = [
        0x01, 0x08, 0x1e, 0x08, 0x0a, 0x00, 0x99, 0x20, 0x22, 0x48, 0x45, 0x4c, 0x4c, 0x4f, 0x22,
        0x3b, 0x41, 0x24, 0x3a, 0x8f, 0x20, 0x54, 0x4f, 0x54, 0x4f, 0x20, 0x47, 0x4f, 0x54, 0x4f,
        0x00, 0x3f, 0x08, 0x14, 0x00, 0x83, 0x20, 0x31, 0x2c, 0x32, 0x2c, 0x22, 0x41, 0x42, 0x22,
        0x2c, 0x54, 0x4f, 0x54, 0x4f, 0x3a, 0x81, 0x20, 0x49, 0xb2, 0x31, 0x20, 0xa4, 0x20, 0x31,
        0x30, 0x3a, 0x82, 0x00, 0x64, 0x08, 0x1e, 0x00, 0x8b, 0x20, 0x41, 0xb1, 0x39, 0x20, 0xa7,
        0x20, 0x97, 0x20, 0x35, 0x33, 0x32, 0x34, 0x38, 0x2c, 0xc2, 0x28, 0x35, 0x33, 0x32, 0x34,
        0x38, 0x29, 0xb0, 0x20, 0x32, 0x3a, 0x89, 0x20, 0x31, 0x30, 0x00, 0x7e, 0x08, 0x28, 0x00,
        0x58, 0xb2, 0xb5, 0x28, 0x32, 0xae, 0x48, 0xaa, 0x2e, 0x35, 0x29, 0x3a, 0x54, 0xb2, 0x54,
        0x49, 0x3a, 0x84, 0x31, 0x2c, 0x41, 0x00, 0x00, 0x00,
    ];

    #[test]
    fn matches_petcat_reference() {
        assert_eq!(tokenize(SAMPLE).unwrap(), PETCAT.to_vec());
        assert!(tokenize("64000 end").is_err());
        assert!(tokenize("10 print \"é\"").is_err());
    }

    /// Comparaison directe avec petcat s'il est installé.
    #[test]
    fn matches_petcat_tool() {
        if std::process::Command::new("petcat")
            .arg("-h")
            .output()
            .is_err()
        {
            eprintln!("petcat absent : comparaison non faite");
            return;
        }
        let dir = std::env::temp_dir().join(format!("petcat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = "10 rem essai : goto 20\n20 for i=0 to 62:read v:poke 12288+i,v:next i\n30 data 255,0,\"ff\":print \"fin\";ti$\n40 s=s+asc(mid$(d$,i,1))-48:if s>9 then s=s-7\n";
        std::fs::write(dir.join("a.bas"), text).unwrap();
        let r = std::process::Command::new("petcat")
            .args(["-w2", "-o", "a.prg", "--", "a.bas"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success());
        assert_eq!(
            tokenize(text).unwrap(),
            std::fs::read(dir.join("a.prg")).unwrap()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
