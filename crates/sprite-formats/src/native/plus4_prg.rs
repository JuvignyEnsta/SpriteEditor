//! Commodore Plus/4, C16 et C116 : tokenisation d'un programme **BASIC
//! 3.5** et fichier `.prg`.
//!
//! Même convention de texte que [`super::c64_prg`] (celle de **petcat**,
//! outil de VICE, option `-w3`) : programme en minuscules ASCII, qui
//! deviennent les majuscules PETSCII du jeu de caractères par défaut.
//!
//! Format en mémoire (et dans le `.prg`, précédé de l'adresse de
//! chargement **`$1001`**, début du BASIC du Plus/4 et du C16 en mode
//! texte) : pour chaque ligne, adresse de la ligne suivante (2 octets,
//! petit-boutiste), numéro de ligne (2 octets), texte tokenisé, `&00` ; le
//! programme finit par un lien nul (`&00 &00`). Le BASIC 3.5 refait les
//! liens au chargement (`LOAD` relocalise un programme chargé ailleurs,
//! comme après `GRAPHIC`, qui déplace le texte du programme) : les liens
//! écrits ici sont ceux d'un programme en `$1001`.
//!
//! Tokenisation : celle du BASIC V2 (routine `CRUNCH`, voir
//! [`super::c64_prg`]), avec la table de mots-clés du BASIC 3.5 : les 76
//! mots-clés du V2 (`&80` `END` à `&CB` `GO`), puis 50 mots-clés propres au
//! BASIC 3.5, de `&CC` `RGR` à `&FD` `WHILE`, tous sur un octet. L'ordre de
//! la table décide (premier mot-clé qui commence à la position courante,
//! sans contrôle de limite de mot) : un nom de variable ne doit contenir
//! aucun mot-clé (`do`, `key`, `vol`, `box`, `dec`… s'ajoutent à ceux du
//! V2).
//!
//! Références : table relue dans la ROM BASIC **318006-01** de l'utilisateur
//! par `sprite-verify plus4-basic` (comparaison mot à mot avec
//! [`KEYWORDS_V35_EXTRA`]) ; contrôle des octets avec `petcat -w3` (VICE 3.7.1,
//! tests) ; *Commodore Plus/4 User's Guide*, chapitre BASIC 3.5.

use super::c64_prg::{KEYWORDS, crunch_with};
use crate::error::FormatError;
use sprite_i18n::tr;

/// Mots-clés propres au BASIC 3.5, jetons `&CC` à `&FD`, dans l'ordre de la
/// table de la ROM.
pub const KEYWORDS_V35_EXTRA: [&str; 50] = [
    "rgr",
    "rclr",
    "rlum",
    "joy",
    "rdot",
    "dec",
    "hex$",
    "err$",
    "instr",
    "else",
    "resume",
    "trap",
    "tron",
    "troff",
    "sound",
    "vol",
    "auto",
    "pudef",
    "graphic",
    "paint",
    "char",
    "box",
    "circle",
    "gshape",
    "sshape",
    "draw",
    "locate",
    "color",
    "scnclr",
    "scale",
    "help",
    "do",
    "loop",
    "exit",
    "directory",
    "dsave",
    "dload",
    "header",
    "scratch",
    "collect",
    "copy",
    "rename",
    "backup",
    "delete",
    "renumber",
    "key",
    "monitor",
    "using",
    "until",
    "while",
];

/// Table complète du BASIC 3.5 (jeton = `&80` + rang) : V2 puis
/// [`KEYWORDS_V35_EXTRA`].
pub fn keywords_v35() -> Vec<&'static str> {
    KEYWORDS
        .iter()
        .chain(KEYWORDS_V35_EXTRA.iter())
        .copied()
        .collect()
}

/// Adresse de chargement d'un programme BASIC du Plus/4 et du C16.
pub const BASIC_START: u16 = 0x1001;

/// Plus grand numéro de ligne du BASIC 3.5.
pub const MAX_LINE: u32 = 63999;

/// Tokenise une ligne (texte sans son numéro) en BASIC 3.5.
///
/// # Erreurs
/// Caractère sans équivalent PETSCII dans la convention petcat.
pub fn crunch(text: &str) -> Result<Vec<u8>, FormatError> {
    crunch_with(text, &keywords_v35())
}

/// Fichier `.prg` (adresse de chargement `$1001` comprise) d'un programme
/// texte, une ligne BASIC par ligne (« numéro texte »).
///
/// ```
/// use sprite_formats::native::plus4_prg::tokenize;
/// let prg = tokenize("10 graphic 1,1\n").unwrap();
/// assert_eq!(prg, [0x01, 0x10, 0x0B, 0x10, 0x0A, 0x00, 0xDE, 0x20, 0x31, 0x2C, 0x31, 0x00, 0x00, 0x00]);
/// ```
///
/// # Erreurs
/// Ligne sans numéro ou au-delà de 63 999, caractère non transcrit,
/// programme au-delà de 64 Ko.
pub fn tokenize(program: &str) -> Result<Vec<u8>, FormatError> {
    let mut out = BASIC_START.to_le_bytes().to_vec();
    let mut addr = usize::from(BASIC_START);
    let table = keywords_v35();
    for line in program.lines().filter(|l| !l.trim().is_empty()) {
        let line = line.trim_start();
        let digits: String = line.chars().take_while(char::is_ascii_digit).collect();
        let number: u32 = digits
            .parse()
            .map_err(|_| FormatError::Unsupported(tr!("ligne sans numéro : « {line} »")))?;
        if number > MAX_LINE {
            return Err(FormatError::Unsupported(tr!(
                "ligne {number} : le BASIC 3.5 s'arrête à 63 999"
            )));
        }
        let body = crunch_with(line[digits.len()..].trim_start(), &table)?;
        let next = addr + 4 + body.len() + 1;
        if next > 0xFFFF {
            return Err(FormatError::Unsupported(tr!(
                "programme trop long pour la mémoire du Plus/4"
            )));
        }
        out.extend((next as u16).to_le_bytes());
        out.extend((number as u16).to_le_bytes());
        out.extend(body);
        out.push(0);
        addr = next;
    }
    out.extend([0, 0]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Programme qui emploie tous les mots-clés propres au BASIC 3.5.
    const SAMPLE: &str = "10 graphic 1,1:color 0,2,3:gshape a$,8,16,3:sshape b$,0,0,7,7\n\
20 locate 1,2:scnclr:x=dec(\"ff\"):print hex$(255);rclr(0);rlum(1)\n\
30 do:loop until x:while:exit:else:trap:resume:using:key:box:char:circle:draw:paint:scale:help:vol:sound:joy(1):rdot(0):rgr(0):err$(1):instr(a$,b$)\n\
40 pudef:tron:troff:auto:directory:dsave:dload:header:scratch:collect:copy:rename:backup:delete:renumber:monitor\n";

    /// Octets produits par `petcat -w3` (VICE 3.7.1) pour [`SAMPLE`].
    const PETCAT: [u8; 197] = [
        0x01, 0x10, 0x2c, 0x10, 0x0a, 0x00, 0xde, 0x20, 0x31, 0x2c, 0x31, 0x3a, 0xe7, 0x20, 0x30,
        0x2c, 0x32, 0x2c, 0x33, 0x3a, 0xe3, 0x20, 0x41, 0x24, 0x2c, 0x38, 0x2c, 0x31, 0x36, 0x2c,
        0x33, 0x3a, 0xe4, 0x20, 0x42, 0x24, 0x2c, 0x30, 0x2c, 0x30, 0x2c, 0x37, 0x2c, 0x37, 0x00,
        0x55, 0x10, 0x14, 0x00, 0xe6, 0x20, 0x31, 0x2c, 0x32, 0x3a, 0xe8, 0x3a, 0x58, 0xb2, 0xd1,
        0x28, 0x22, 0x46, 0x46, 0x22, 0x29, 0x3a, 0x99, 0x20, 0xd2, 0x28, 0x32, 0x35, 0x35, 0x29,
        0x3b, 0xcd, 0x28, 0x30, 0x29, 0x3b, 0xce, 0x28, 0x31, 0x29, 0x00, 0x9e, 0x10, 0x1e, 0x00,
        0xeb, 0x3a, 0xec, 0x20, 0xfc, 0x20, 0x58, 0x3a, 0xfd, 0x3a, 0xed, 0x3a, 0xd5, 0x3a, 0xd7,
        0x3a, 0xd6, 0x3a, 0xfb, 0x3a, 0xf9, 0x3a, 0xe1, 0x3a, 0xe0, 0x3a, 0xe2, 0x3a, 0xe5, 0x3a,
        0xdf, 0x3a, 0xe9, 0x3a, 0xea, 0x3a, 0xdb, 0x3a, 0xda, 0x3a, 0xcf, 0x28, 0x31, 0x29, 0x3a,
        0xd0, 0x28, 0x30, 0x29, 0x3a, 0xcc, 0x28, 0x30, 0x29, 0x3a, 0xd3, 0x28, 0x31, 0x29, 0x3a,
        0xd4, 0x28, 0x41, 0x24, 0x2c, 0x42, 0x24, 0x29, 0x00, 0xc2, 0x10, 0x28, 0x00, 0xdd, 0x3a,
        0xd8, 0x3a, 0xd9, 0x3a, 0xdc, 0x3a, 0xee, 0x3a, 0xef, 0x3a, 0xf0, 0x3a, 0xf1, 0x3a, 0xf2,
        0x3a, 0xf3, 0x3a, 0xf4, 0x3a, 0xf5, 0x3a, 0xf6, 0x3a, 0xf7, 0x3a, 0xf8, 0x3a, 0xfa, 0x00,
        0x00, 0x00,
    ];

    #[test]
    fn matches_petcat_reference() {
        assert_eq!(tokenize(SAMPLE).unwrap(), PETCAT.to_vec());
        assert_eq!(keywords_v35().len(), 126);
        assert_eq!(keywords_v35()[0xDE - 0x80], "graphic");
        assert_eq!(keywords_v35()[0xFD - 0x80], "while");
        assert!(tokenize("64000 end").is_err());
        assert!(tokenize("10 print \"é\"").is_err());
        assert!(tokenize("rem sans numero").is_err());
    }

    /// Les mots-clés du V2 gardent leur jeton (programme sans mot-clé du
    /// BASIC 3.5 : mêmes octets que le C64, hors adresse de chargement).
    #[test]
    fn v2_subset_is_unchanged() {
        let text = "10 for i=0 to 9:read v:poke 8192+i,v:next i\n20 data 1,2:goto 10\n";
        let c64 = super::super::c64_prg::tokenize(text).unwrap();
        let p4 = tokenize(text).unwrap();
        assert_eq!(c64.len(), p4.len());
        // Mêmes corps de ligne : seuls l'adresse de chargement et les liens
        // diffèrent (de $1001 − $0801 = $0800).
        assert_eq!(c64[4..8], p4[4..8]);
        assert_eq!(&c64[6..20], &p4[6..20]);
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
        let dir = std::env::temp_dir().join(format!("petcat35-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = "10 rem essai : goto 20\n20 graphic 1,1:color 1,7,3:for i=0 to 7:read v$:m$(i)=m$(i)+chr$(dec(v$)):next\n30 data ff,0,\"ab\":print \"fin\";ti$:gshape m$(k),8*c,8*r,3\n40 poke 6144+40*r+c,(peek(6144+40*r+c)and a)or b:if s>9 then s=s-7:else s=0\n";
        std::fs::write(dir.join("a.bas"), text).unwrap();
        let r = std::process::Command::new("petcat")
            .args(["-w3", "-o", "a.prg", "--", "a.bas"])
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
