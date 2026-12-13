//! Acorn Electron : programme **BBC BASIC II** (BASIC de la ROM de
//! l'Electron) qui range un bloc de code machine dans une zone réservée par
//! `DIM` et affiche les sprites par `USR` (`electron-basic`, ADR-091).
//!
//! ## Ce que la machine offre
//!
//! Faits mesurés dans MAME 0.264 (pilote `electron`, Electron seul, avec
//! Plus 1 et avec Plus 3, ROM de l'utilisateur) par les sondes de
//! `sprite-verify electron` et `electron-basic` (section `[electron-basic]`
//! de `docs/hardware/verification.md`) ; le guide de l'utilisateur et le
//! guide avancé de l'Electron décrivent les mêmes adresses :
//!
//! - variables du BASIC en page zéro : `LOMEM` (`&00`/`&01`), `VARTOP`
//!   (`&02`/`&03`), pointeur de la pile du BASIC (`&04`/`&05`), `HIMEM`
//!   (`&06`/`&07`), pointeur du texte en cours (`&0B`/`&0C`), `TOP`
//!   (`&12`/`&13`), poids fort de `PAGE` (`&18`) ; `PAGE` = `&E00`
//!   (Electron seul, Plus 1) ou `&1D00` (Plus 3) ; `HIMEM` = `&6000` au
//!   démarrage (mode 6), puis le début de l'écran après `MODE` (`&3000`
//!   en modes 0 à 2, `&5800` en modes 4 et 5) ;
//! - variables entières **résidentes** `@%`, `A%` … `Z%` en `&0400 + 4 n`
//!   (4 octets, poids faible d'abord) : `C%` en `&040C`, `F%` en `&0418`,
//!   `S%` en `&044C`, `X%` en `&0460`, `Y%` en `&0464` ;
//! - `USR(a)` appelle `a` avec A, X, Y = octets faibles de `A%`, `X%`,
//!   `Y%` et rend `P × 2²⁴ + Y × 2¹⁶ + X × 2⁸ + A` (retenue au bit 24) ;
//! - `DIM C% n` réserve `n + 1` octets à partir de `VARTOP` (= `TOP` au
//!   `RUN` tant qu'aucune variable non résidente n'existe) ;
//! - une ligne tapée garde ses **238 premiers caractères** (numéro compris :
//!   tampon de `OSWORD 0` de `&EE` octets en `&0700`) ; les suivants sont
//!   refusés par une cloche ;
//! - programme en mémoire à partir de `PAGE` : pour chaque ligne `&0D`,
//!   numéro sur 2 octets (**poids fort d'abord**), longueur de la ligne
//!   (de `&0D` au dernier octet du texte), texte **tokenisé** ; fin = `&0D
//!   &FF` ; `TOP` = adresse qui suit `&FF` ; aucune adresse absolue (le
//!   même programme se charge à tout `PAGE`) ;
//! - `SAVE` écrit cette mémoire (de `PAGE` à `TOP − 1`) dans un fichier du
//!   système de fichiers cassette, chargement `&FFFF0E00` (= `PAGE`),
//!   exécution `&FFFF8023` (en-tête de cassette relevé dans la mémoire après `SAVE`) ;
//!   `CHAIN` charge le fichier à `PAGE` et le lance.
//!
//! ## Tokenisation
//!
//! [`crunch`] reproduit la routine de la ROM (relue dans la mémoire de
//! l'émulateur et vérifiée sur les lignes tapées du module de tests) : table des
//! mots-clés [`KEYWORDS`] dans l'ordre de la ROM (première correspondance,
//! abréviation par `.`), drapeaux de chaque mot-clé (conditionnel, milieu ou
//! début d'instruction, nom de `FN`/`PROC`, numéros de ligne, reste de la
//! ligne tel quel, pseudo-variable + `&40` en début d'instruction), numéros
//! de ligne codés `&8D` + 3 octets ([`line_number_bytes`]), chaînes,
//! constantes `&` hexadécimales et noms de variables recopiés.
//!
//! ## Technique retenue
//!
//! Vérification de la place (`IF &3000-TOP<n THEN PRINT … :END`, avant
//! `MODE`), `MODE m`, curseur coupé (`VDU 23,1,0;0;0;0;`), palette logique
//! par `VDU 19,l,p,0,0,0`, puis `DIM C% n` et lecture du bloc depuis des
//! `DATA` hexadécimales (chaînes lues par `READ A$`, octets par `EVAL`,
//! somme de contrôle). Le bloc commence par le point d'entrée de `USR` :
//!
//! | Décalage | Contenu |
//! |---|---|
//! | 0 | point d'entrée (`R%=USR(C%) AND 255`), lit `C%`, `S%`, `F%`, `X%`, `Y%` |
//! | [`DESC_OFFSET`] | descripteur de l'écran de `electron_draw` (début, octets par rangée, par ligne, rangées) |
//! | [`DESC_OFFSET`] + 6 | routine `electron_draw` de `electron-asm`, inchangée |
//! | [`CODE`]`.len()` | table (N, frames de chaque sprite, rang de la première, positions) puis frames |
//!
//! Code **relogeable** : le point d'entrée retrouve l'adresse du bloc dans
//! `C%` (que le programme a obtenue de `DIM`) et appelle `electron_draw`
//! par une adresse de retour empilée et un saut indirect ; aucune table de
//! relogement. Pré-assemblé par vasm6502_oldstyle ([`CODE`]) ; le test
//! `code_matches_vasm` le recompare à vasm.

use crate::error::FormatError;
use sprite_hardware::profiles::electron::Graphics;
use sprite_i18n::tr;

/// Plus grand numéro de ligne du BBC BASIC (la ROM refuse de coder un
/// numéro de 32 768 ou plus).
pub const MAX_LINE: u32 = 32_767;

/// Longueur maximale (numéro compris) d'une ligne produite : le BASIC lit
/// une ligne tapée par `OSWORD 0` avec un tampon de 238 caractères (`&EE`,
/// bloc de contrôle en `&37`–`&3B`) ; les caractères suivants sont refusés
/// (mesuré dans MAME : ligne de 245 caractères rangée avec ses 238
/// premiers).
pub const MAX_TEXT_LINE: usize = 238;

/// Place réservée au-dessus du bloc pour la variable `A$` (entrée de la
/// variable et chaîne de 255 octets au plus).
pub const STRING_MARGIN: usize = 264;

/// Place laissée à la pile du BASIC (boucles `REPEAT` et `FOR`,
/// évaluation des expressions) sous `HIMEM`.
pub const STACK_MARGIN: usize = 256;

/// Adresse d'exécution écrite par `SAVE` (point d'entrée du BASIC II,
/// relevée dans l'en-tête de la cassette après `SAVE` dans MAME).
pub const CASSETTE_EXEC: u16 = 0x8023;

/// Plus grand nombre de sprites du bloc (le point d'entrée indexe la table
/// sur un octet).
pub const MAX_SPRITES: usize = 127;

/// Plus grand nombre de frames en tout.
pub const MAX_FRAMES: usize = 255;

// ---------------------------------------------------------------------------
// Jetons
// ---------------------------------------------------------------------------

/// Mot-clé reconnu comme conditionnel : pas de jeton s'il est suivi d'une
/// lettre, d'un chiffre ou de `_` (`TIMER`, `ENDX` sont des variables).
pub const FLAG_CONDITIONAL: u8 = 0x01;
/// Après le jeton : milieu d'instruction, numéros de ligne non codés.
pub const FLAG_MIDDLE: u8 = 0x02;
/// Après le jeton : début d'instruction, numéros de ligne non codés.
pub const FLAG_START: u8 = 0x04;
/// `FN`, `PROC` : le nom qui suit est recopié.
pub const FLAG_NAME: u8 = 0x08;
/// Après le jeton : les nombres sont des numéros de ligne (`GOTO`, `THEN`…).
pub const FLAG_LINE_NUMBERS: u8 = 0x10;
/// Reste de la ligne recopié tel quel (`DATA`, `REM`).
pub const FLAG_VERBATIM: u8 = 0x20;
/// Pseudo-variable : jeton + `&40` en début d'instruction (`HIMEM=`…).
pub const FLAG_PSEUDO: u8 = 0x40;

/// Table des mots-clés du BBC BASIC II dans l'ordre de la ROM (texte,
/// jeton, drapeaux `FLAG_*`), relue dans la mémoire de l'émulateur à partir
/// de `&8071` ; la recherche s'arrête à `WIDTH`. `TOP` n'y figure pas : il
/// se range `TO` + `P` (mesuré).
#[rustfmt::skip]
pub const KEYWORDS: [(&str, u8, u8); 121] = [
    ("AND", 0x80, 0x00), ("ABS", 0x94, 0x00), ("ACS", 0x95, 0x00), ("ADVAL", 0x96, 0x00),
    ("ASC", 0x97, 0x00), ("ASN", 0x98, 0x00), ("ATN", 0x99, 0x00), ("AUTO", 0xC6, 0x10),
    ("BGET", 0x9A, 0x01), ("BPUT", 0xD5, 0x03), ("COLOUR", 0xFB, 0x02), ("CALL", 0xD6, 0x02),
    ("CHAIN", 0xD7, 0x02), ("CHR$", 0xBD, 0x00), ("CLEAR", 0xD8, 0x01), ("CLOSE", 0xD9, 0x03),
    ("CLG", 0xDA, 0x01), ("CLS", 0xDB, 0x01), ("COS", 0x9B, 0x00), ("COUNT", 0x9C, 0x01),
    ("DATA", 0xDC, 0x20), ("DEG", 0x9D, 0x00), ("DEF", 0xDD, 0x00), ("DELETE", 0xC7, 0x10),
    ("DIV", 0x81, 0x00), ("DIM", 0xDE, 0x02), ("DRAW", 0xDF, 0x02), ("ENDPROC", 0xE1, 0x01),
    ("END", 0xE0, 0x01), ("ENVELOPE", 0xE2, 0x02), ("ELSE", 0x8B, 0x14), ("EVAL", 0xA0, 0x00),
    ("ERL", 0x9E, 0x01), ("ERROR", 0x85, 0x04), ("EOF", 0xC5, 0x01), ("EOR", 0x82, 0x00),
    ("ERR", 0x9F, 0x01), ("EXP", 0xA1, 0x00), ("EXT", 0xA2, 0x01), ("FOR", 0xE3, 0x02),
    ("FALSE", 0xA3, 0x01), ("FN", 0xA4, 0x08), ("GOTO", 0xE5, 0x12), ("GET$", 0xBE, 0x00),
    ("GET", 0xA5, 0x00), ("GOSUB", 0xE4, 0x12), ("GCOL", 0xE6, 0x02), ("HIMEM", 0x93, 0x43),
    ("INPUT", 0xE8, 0x02), ("IF", 0xE7, 0x02), ("INKEY$", 0xBF, 0x00), ("INKEY", 0xA6, 0x00),
    ("INT", 0xA8, 0x00), ("INSTR(", 0xA7, 0x00), ("LIST", 0xC9, 0x10), ("LINE", 0x86, 0x00),
    ("LOAD", 0xC8, 0x02), ("LOMEM", 0x92, 0x43), ("LOCAL", 0xEA, 0x02), ("LEFT$(", 0xC0, 0x00),
    ("LEN", 0xA9, 0x00), ("LET", 0xE9, 0x04), ("LOG", 0xAB, 0x00), ("LN", 0xAA, 0x00),
    ("MID$(", 0xC1, 0x00), ("MODE", 0xEB, 0x02), ("MOD", 0x83, 0x00), ("MOVE", 0xEC, 0x02),
    ("NEXT", 0xED, 0x02), ("NEW", 0xCA, 0x01), ("NOT", 0xAC, 0x00), ("OLD", 0xCB, 0x01),
    ("ON", 0xEE, 0x02), ("OFF", 0x87, 0x00), ("OR", 0x84, 0x00), ("OPENIN", 0x8E, 0x00),
    ("OPENOUT", 0xAE, 0x00), ("OPENUP", 0xAD, 0x00), ("OSCLI", 0xFF, 0x02), ("PRINT", 0xF1, 0x02),
    ("PAGE", 0x90, 0x43), ("PTR", 0x8F, 0x43), ("PI", 0xAF, 0x01), ("PLOT", 0xF0, 0x02),
    ("POINT(", 0xB0, 0x00), ("PROC", 0xF2, 0x0A), ("POS", 0xB1, 0x01), ("RETURN", 0xF8, 0x01),
    ("REPEAT", 0xF5, 0x00), ("REPORT", 0xF6, 0x01), ("READ", 0xF3, 0x02), ("REM", 0xF4, 0x20),
    ("RUN", 0xF9, 0x01), ("RAD", 0xB2, 0x00), ("RESTORE", 0xF7, 0x12), ("RIGHT$(", 0xC2, 0x00),
    ("RND", 0xB3, 0x01), ("RENUMBER", 0xCC, 0x10), ("STEP", 0x88, 0x00), ("SAVE", 0xCD, 0x02),
    ("SGN", 0xB4, 0x00), ("SIN", 0xB5, 0x00), ("SQR", 0xB6, 0x00), ("SPC", 0x89, 0x00),
    ("STR$", 0xC3, 0x00), ("STRING$(", 0xC4, 0x00), ("SOUND", 0xD4, 0x02), ("STOP", 0xFA, 0x01),
    ("TAN", 0xB7, 0x00), ("THEN", 0x8C, 0x14), ("TO", 0xB8, 0x00), ("TAB(", 0x8A, 0x00),
    ("TRACE", 0xFC, 0x12), ("TIME", 0x91, 0x43), ("TRUE", 0xB9, 0x01), ("UNTIL", 0xFD, 0x02),
    ("USR", 0xBA, 0x00), ("VDU", 0xEF, 0x02), ("VAL", 0xBB, 0x00), ("VPOS", 0xBC, 0x01),
    ("WIDTH", 0xFE, 0x02),
];

const TOK_LINE_NUMBER: u8 = 0x8D;

/// Lettre, chiffre, `_`, `` ` `` ou minuscule (caractères d'un nom de
/// variable pour la ROM).
fn is_name_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'`'
}

/// Numéro de ligne codé après `GOTO`, `GOSUB`, `THEN`, `ELSE`,
/// `RESTORE`… : `&8D` puis trois octets (bits 7-6 des deux octets mélangés
/// et inversés par `&54`, puis les 6 bits faibles de chaque octet + `&40`).
///
/// ```
/// use sprite_formats::basic::electron::line_number_bytes;
/// assert_eq!(line_number_bytes(20), [0x8D, 0x54, 0x54, 0x40]);
/// assert_eq!(line_number_bytes(90), [0x8D, 0x44, 0x5A, 0x40]);
/// ```
pub fn line_number_bytes(n: u16) -> [u8; 4] {
    let [lo, hi] = n.to_le_bytes();
    let mixed = (((lo & 0xC0) >> 2) | ((hi & 0xC0) >> 4)) ^ 0x54;
    [
        TOK_LINE_NUMBER,
        mixed,
        (lo & 0x3F) | 0x40,
        (hi & 0x3F) | 0x40,
    ]
}

/// Résultat de la recherche d'un mot-clé à la position courante.
enum Word {
    /// Jeton, drapeaux, nombre de caractères remplacés.
    Keyword(u8, u8, usize),
    /// Nom de variable : nombre de caractères recopiés.
    Name(usize),
}

/// Recherche de la ROM à partir de `rest` (premier caractère de `A` à `W`) :
/// première entrée de [`KEYWORDS`] dont le texte commence `rest` (ou dont
/// un début suivi de `.` le commence), table parcourue dans l'ordre et
/// abandonnée au-delà de l'initiale ; sinon, nom de variable.
fn word(rest: &[u8]) -> Word {
    let name = || Word::Name(rest.iter().take_while(|&&c| is_name_char(c)).count());
    for &(text, token, flags) in &KEYWORDS {
        let k = text.as_bytes();
        if k[0] > rest[0] {
            break;
        }
        if k[0] < rest[0] {
            continue;
        }
        let same = k.iter().zip(rest).take_while(|(a, b)| a == b).count();
        let len = if same == k.len() {
            same
        } else if rest.get(same) == Some(&b'.') {
            same + 1
        } else {
            continue;
        };
        if flags & FLAG_CONDITIONAL != 0 && rest.get(len).is_some_and(|&c| is_name_char(c)) {
            return name();
        }
        return Word::Keyword(token, flags, len);
    }
    name()
}

/// Code du numéro de ligne en tête de `digits` (chiffres seulement), ou
/// `None` au-delà de [`MAX_LINE`] (la ROM laisse alors le nombre tel quel).
fn encoded_number(digits: &[u8]) -> Option<[u8; 4]> {
    let mut v: u32 = 0;
    for &d in digits {
        v = v * 10 + u32::from(d - b'0');
        if v > MAX_LINE {
            return None;
        }
    }
    Some(line_number_bytes(v as u16))
}

/// Tokenise le texte d'une ligne (sans son numéro) comme la ROM, à partir
/// de l'état qui suit le numéro : début d'instruction, numéros de ligne
/// codés.
fn crunch_text(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    let (mut start, mut numbers) = (true, true);
    let mut i = 0;
    let run = |from: usize, ok: &dyn Fn(u8) -> bool| {
        from + b[from..].iter().take_while(|&&c| ok(c)).count()
    };
    while i < b.len() {
        let c = b[i];
        match c {
            b' ' | b',' => {
                out.push(c);
                i += 1;
            }
            b'&' => {
                let end = run(i + 1, &|c| c.is_ascii_digit() || (b'A'..=b'F').contains(&c));
                out.extend_from_slice(&b[i..end]);
                i = end;
            }
            b'"' => {
                let end = b[i + 1..]
                    .iter()
                    .position(|&c| c == b'"')
                    .map_or(b.len(), |p| i + p + 2);
                out.extend_from_slice(&b[i..end]);
                i = end;
            }
            b':' => {
                (start, numbers) = (true, false);
                out.push(c);
                i += 1;
            }
            b'*' if start => {
                out.extend_from_slice(&b[i..]);
                i = b.len();
            }
            b'0'..=b'9' | b'.' => {
                let digits = run(i, &|c| c.is_ascii_digit());
                match (c != b'.' && numbers)
                    .then(|| encoded_number(&b[i..digits]))
                    .flatten()
                {
                    Some(code) => {
                        out.extend(code);
                        i = digits;
                    }
                    None => {
                        let end = run(i, &|c| c.is_ascii_digit() || c == b'.');
                        out.extend_from_slice(&b[i..end]);
                        i = end;
                        (start, numbers) = (false, false);
                    }
                }
            }
            b'A'..=b'W' => match word(&b[i..]) {
                Word::Name(len) => {
                    out.extend_from_slice(&b[i..i + len]);
                    i += len;
                    (start, numbers) = (false, false);
                }
                Word::Keyword(token, flags, len) => {
                    let pseudo = flags & FLAG_PSEUDO != 0 && start;
                    out.push(if pseudo { token + 0x40 } else { token });
                    i += len;
                    if flags & FLAG_MIDDLE != 0 {
                        (start, numbers) = (false, false);
                    }
                    if flags & FLAG_START != 0 {
                        (start, numbers) = (true, false);
                    }
                    if flags & FLAG_NAME != 0 {
                        let end = run(i, &|c| is_name_char(c));
                        out.extend_from_slice(&b[i..end]);
                        i = end;
                    }
                    if flags & FLAG_LINE_NUMBERS != 0 {
                        numbers = true;
                    }
                    if flags & FLAG_VERBATIM != 0 {
                        out.extend_from_slice(&b[i..]);
                        i = b.len();
                    }
                }
            },
            _ if is_name_char(c) => {
                let end = run(i, &|c| is_name_char(c));
                out.extend_from_slice(&b[i..end]);
                i = end;
                (start, numbers) = (false, false);
            }
            _ => {
                out.push(c);
                i += 1;
                (start, numbers) = (false, false);
            }
        }
    }
    out
}

/// Tokenise une ligne tapée `"numéro texte"` comme la ROM : le numéro (sans
/// espace avant) donne celui de la ligne, le texte qui le suit est rangé
/// tokenisé, **espace de tête compris**. Retourne le numéro et le texte
/// rangé (sans `&0D`, numéro ni longueur).
///
/// ```
/// use sprite_formats::basic::electron::crunch;
/// let (n, body) = crunch("20 PRINT \"X\":GOTO 20").unwrap();
/// assert_eq!(n, 20);
/// assert_eq!(body, b" \xF1 \"X\":\xE5 \x8D\x54\x54\x40".to_vec());
/// // TOP se range TO + P ; HIMEM en tête d'instruction : jeton + &40.
/// assert_eq!(crunch("30A%=TOP:HIMEM=HIMEM").unwrap().1, b"A%=\xB8P:\xD3=\x93".to_vec());
/// ```
///
/// # Erreurs
/// Numéro absent ou au-delà de [`MAX_LINE`], ligne de plus de
/// [`MAX_TEXT_LINE`] caractères, caractère non ASCII, de contrôle ou
/// minuscule (le clavier de l'Electron démarre en majuscules).
pub fn crunch(line: &str) -> Result<(u32, Vec<u8>), FormatError> {
    if line.len() > MAX_TEXT_LINE {
        return Err(FormatError::Unsupported(tr!(
            "ligne de plus de {MAX_TEXT_LINE} caractères : {line}"
        )));
    }
    let bytes = line.as_bytes();
    if bytes
        .iter()
        .any(|&b| !(0x20..0x7F).contains(&b) || b.is_ascii_lowercase())
    {
        return Err(FormatError::Unsupported(tr!(
            "ligne « {line} » : ASCII imprimable en majuscules attendu"
        )));
    }
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    let number: u32 = line[..digits]
        .parse()
        .ok()
        .filter(|&n| n <= MAX_LINE)
        .ok_or_else(|| {
            FormatError::Unsupported(tr!("ligne « {line} » : numéro de 0 à {MAX_LINE} attendu"))
        })?;
    Ok((number, crunch_text(&bytes[digits..])))
}

/// Mémoire du programme tapé `listing` (une ligne numérotée par ligne de
/// texte, numéros croissants), de `PAGE` à `TOP − 1` : pour chaque ligne
/// `&0D`, numéro (poids fort d'abord), longueur, texte tokenisé ; puis
/// `&0D &FF`. Indépendante de `PAGE`.
///
/// ```
/// use sprite_formats::basic::electron::tokenize;
/// let m = tokenize("10 REM AB\n").unwrap();
/// assert_eq!(m, vec![0x0D, 0, 10, 9, b' ', 0xF4, b' ', b'A', b'B', 0x0D, 0xFF]);
/// ```
///
/// # Erreurs
/// Ligne refusée par [`crunch`], numéros non croissants, ligne tokenisée
/// de plus de 251 octets.
pub fn tokenize(listing: &str) -> Result<Vec<u8>, FormatError> {
    let mut out = Vec::new();
    let mut last: Option<u32> = None;
    for line in listing.lines().filter(|l| !l.is_empty()) {
        let (number, body) = crunch(line)?;
        if last.is_some_and(|n| number <= n) {
            return Err(FormatError::Unsupported(tr!(
                "ligne {number} : numéros croissants attendus"
            )));
        }
        last = Some(number);
        let len = u8::try_from(4 + body.len()).map_err(|_| {
            FormatError::Unsupported(tr!(
                "ligne {number} : plus de 255 octets une fois tokenisée"
            ))
        })?;
        out.push(0x0D);
        out.extend((number as u16).to_be_bytes());
        out.push(len);
        out.extend(body);
    }
    out.extend([0x0D, 0xFF]);
    Ok(out)
}

/// Décalage, dans la mémoire [`tokenize`] d'un programme, de la ligne
/// `number` (son `&0D`) et sa longueur ; `None` si elle est absente.
pub fn line_offset(program: &[u8], number: u32) -> Option<(usize, usize)> {
    let mut at = 0;
    while at + 3 < program.len() && program[at] == 0x0D && program[at + 1] != 0xFF {
        let n = u32::from(u16::from_be_bytes([program[at + 1], program[at + 2]]));
        let len = usize::from(program[at + 3]);
        if n == number {
            return Some((at, len));
        }
        at += len.max(4);
    }
    None
}

// ---------------------------------------------------------------------------
// Bloc de code machine
// ---------------------------------------------------------------------------

/// Point d'entrée de `USR`, suivi du descripteur de l'écran, puis de
/// `electron_draw` ([`crate::asm::ELECTRON_DRAW`]) et de l'étiquette
/// `eb_table`.
pub const ENTRY_SOURCE: &str = r#"; electron_bas : point d'entrée USR des sprites (BBC BASIC II de l'Electron), en tête du bloc C%.
;   S% = sprite, F% = frame, X% = colonne en pixels, Y% = ligne, puis R%=USR(C%) AND 255.
;   Variables entières résidentes (&0400 + 4 × rang de la lettre, poids faible d'abord) :
;   C% en &040C (adresse du bloc), F% en &0418, S% en &044C, X% en &0460, Y% en &0464.
;   Rend A = 0 affiché, 1 hors de l'écran (rien d'écrit), 2 sprite ou frame inexistant,
;   3 argument refusé (X% hors de 0-65535 ou Y% hors de 0-255) ; X = Y = 0 ; C = 1 si A > 0.
;   Page zéro : &70-&8B (electron_draw) et &8C/&8D ; code relogeable.
ebas:
        lda     $0462           ; X% : 0 à 65535
        ora     $0463
        bne     eb_arg
        lda     $0465           ; Y% : 0 à 255
        ora     $0466
        ora     $0467
        bne     eb_arg
        lda     $044D           ; S% : 0 à 255
        ora     $044E
        ora     $044F
        bne     eb_unknown
        lda     $0419           ; F% : 0 à 255
        ora     $041A
        ora     $041B
        bne     eb_unknown
        clc                     ; &8C/&8D = table (C% + eb_table - ebas)
        lda     $040C
        adc     #<(eb_table-ebas)
        sta     $8C
        lda     $040D
        adc     #>(eb_table-ebas)
        sta     $8D
        ldy     #0
        lda     $044C
        cmp     ($8C),y         ; S < N
        bcs     eb_unknown
        tay
        iny                     ; Y = 1 + S : nombre de frames du sprite S
        lda     $0418
        cmp     ($8C),y         ; F < nombre de frames
        bcs     eb_unknown
        tya
        ldy     #0
        clc
        adc     ($8C),y
        tay                     ; Y = 1 + N + S : rang de la première frame du sprite S
        lda     $0418
        clc
        adc     ($8C),y         ; A = rang de la frame
        ldy     #0
        clc
        adc     ($8C),y         ; + N
        sta     $77
        lda     #0
        adc     #0
        sta     $78
        asl     $77             ; &77/&78 = 2 (N + rang)
        rol     $78
        clv                     ; saut par-dessus les sorties
        bvc     eb_go
eb_back:
        lda     #0
        bcc     eb_done         ; C = 0 : affiché
        lda     #1              ; C = 1 : hors de l'écran
        bne     eb_done
eb_unknown:
        lda     #2
        bne     eb_done
eb_arg:
        lda     #3
eb_done:
        ldx     #0
        ldy     #0
        cmp     #1              ; C = 1 si A > 0
        rts
eb_go:
        clc
        lda     $8C
        adc     $77
        sta     $8C
        lda     $8D
        adc     $78
        sta     $8D             ; position de la frame en (&8C) + 1, poids faible d'abord
        ldy     #1
        clc
        lda     ($8C),y
        adc     $040C
        sta     $70
        iny
        lda     ($8C),y
        adc     $040D
        sta     $71             ; &70/&71 = frame (C% + position)
        lda     $0460           ; &72/&73 = x, &74 = y
        sta     $72
        lda     $0461
        sta     $73
        lda     $0464
        sta     $74
        clc                     ; &75/&76 = descripteur de l'écran
        lda     $040C
        adc     #<(eb_desc-ebas)
        sta     $75
        lda     $040D
        adc     #>(eb_desc-ebas)
        sta     $76
        clc                     ; adresse de retour empilée : C% + eb_back - ebas - 1
        lda     $040C
        adc     #<(eb_back-ebas-1)
        tax
        lda     $040D
        adc     #>(eb_back-ebas-1)
        pha
        txa
        pha
        clc                     ; saut vers electron_draw par &8C/&8D
        lda     $040C
        adc     #<(electron_draw-ebas)
        sta     $8C
        lda     $040D
        adc     #>(electron_draw-ebas)
        sta     $8D
        jmp     ($008C)
eb_desc:
        word    0,0             ; début de l'écran, octets par rangée (écrits par l'éditeur)
        byte    0,0             ; octets par ligne, rangées
"#;

/// Source complète du code du bloc (point d'entrée, descripteur,
/// `electron_draw`, étiquette de la table).
pub fn code_source() -> String {
    format!("{ENTRY_SOURCE}{}eb_table:\n", crate::asm::ELECTRON_DRAW)
}

/// Octets produits par `vasm6502_oldstyle` pour [`code_source`] (618
/// octets, identiques à toute adresse : code relogeable). Les 6 octets du
/// descripteur en [`DESC_OFFSET`] sont remplis par [`block`].
#[rustfmt::skip]
pub const CODE: [u8; 618] = [
    0xAD, 0x62, 0x04, 0x0D, 0x63, 0x04, 0xD0, 0x6F, 0xAD, 0x65, 0x04, 0x0D,
    0x66, 0x04, 0x0D, 0x67, 0x04, 0xD0, 0x64, 0xAD, 0x4D, 0x04, 0x0D, 0x4E,
    0x04, 0x0D, 0x4F, 0x04, 0xD0, 0x55, 0xAD, 0x19, 0x04, 0x0D, 0x1A, 0x04,
    0x0D, 0x1B, 0x04, 0xD0, 0x4A, 0x18, 0xAD, 0x0C, 0x04, 0x69, 0x6A, 0x85,
    0x8C, 0xAD, 0x0D, 0x04, 0x69, 0x02, 0x85, 0x8D, 0xA0, 0x00, 0xAD, 0x4C,
    0x04, 0xD1, 0x8C, 0xB0, 0x32, 0xA8, 0xC8, 0xAD, 0x18, 0x04, 0xD1, 0x8C,
    0xB0, 0x29, 0x98, 0xA0, 0x00, 0x18, 0x71, 0x8C, 0xA8, 0xAD, 0x18, 0x04,
    0x18, 0x71, 0x8C, 0xA0, 0x00, 0x18, 0x71, 0x8C, 0x85, 0x77, 0xA9, 0x00,
    0x69, 0x00, 0x85, 0x78, 0x06, 0x77, 0x26, 0x78, 0xB8, 0x50, 0x15, 0xA9,
    0x00, 0x90, 0x0A, 0xA9, 0x01, 0xD0, 0x06, 0xA9, 0x02, 0xD0, 0x02, 0xA9,
    0x03, 0xA2, 0x00, 0xA0, 0x00, 0xC9, 0x01, 0x60, 0x18, 0xA5, 0x8C, 0x65,
    0x77, 0x85, 0x8C, 0xA5, 0x8D, 0x65, 0x78, 0x85, 0x8D, 0xA0, 0x01, 0x18,
    0xB1, 0x8C, 0x6D, 0x0C, 0x04, 0x85, 0x70, 0xC8, 0xB1, 0x8C, 0x6D, 0x0D,
    0x04, 0x85, 0x71, 0xAD, 0x60, 0x04, 0x85, 0x72, 0xAD, 0x61, 0x04, 0x85,
    0x73, 0xAD, 0x64, 0x04, 0x85, 0x74, 0x18, 0xAD, 0x0C, 0x04, 0x69, 0xDE,
    0x85, 0x75, 0xAD, 0x0D, 0x04, 0x69, 0x00, 0x85, 0x76, 0x18, 0xAD, 0x0C,
    0x04, 0x69, 0x6A, 0xAA, 0xAD, 0x0D, 0x04, 0x69, 0x00, 0x48, 0x8A, 0x48,
    0x18, 0xAD, 0x0C, 0x04, 0x69, 0xE4, 0x85, 0x8C, 0xAD, 0x0D, 0x04, 0x69,
    0x00, 0x85, 0x8D, 0x6C, 0x8C, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xA0, 0x00, 0xB1, 0x70, 0x85, 0x77, 0xC8, 0xB1, 0x70, 0x85, 0x78, 0x05,
    0x77, 0xD0, 0x04, 0x18, 0x60, 0x38, 0x60, 0xA5, 0x77, 0x0A, 0x85, 0x79,
    0xA5, 0x78, 0x2A, 0x85, 0x7A, 0x18, 0xA5, 0x74, 0x65, 0x77, 0x85, 0x8A,
    0xA9, 0x00, 0x65, 0x78, 0x85, 0x8B, 0xA0, 0x05, 0xB1, 0x75, 0x0A, 0x0A,
    0x0A, 0xAA, 0xA9, 0x00, 0x2A, 0xC5, 0x8B, 0x90, 0xD8, 0xD0, 0x04, 0xE4,
    0x8A, 0x90, 0xD2, 0xA0, 0x02, 0xB1, 0x70, 0xAA, 0xCA, 0x8A, 0x25, 0x72,
    0x85, 0x8A, 0x0A, 0x65, 0x8A, 0x69, 0x03, 0xA8, 0xB1, 0x70, 0x85, 0x7B,
    0xC8, 0x18, 0xB1, 0x70, 0x65, 0x70, 0x85, 0x7D, 0xC8, 0xB1, 0x70, 0x65,
    0x71, 0x85, 0x7E, 0xA5, 0x72, 0x85, 0x81, 0xA5, 0x73, 0x85, 0x82, 0xA0,
    0x02, 0xB1, 0x70, 0x4A, 0xF0, 0x07, 0x46, 0x82, 0x66, 0x81, 0x18, 0x90,
    0xF6, 0xA5, 0x82, 0xD0, 0x94, 0x18, 0xA5, 0x81, 0x65, 0x7B, 0xB0, 0x8D,
    0xA0, 0x04, 0xD1, 0x75, 0xF0, 0x02, 0xB0, 0x85, 0xA0, 0x00, 0xB1, 0x75,
    0x85, 0x7F, 0xC8, 0xB1, 0x75, 0x85, 0x80, 0xA5, 0x74, 0x4A, 0x4A, 0x4A,
    0xAA, 0xF0, 0x13, 0xA0, 0x02, 0x18, 0xA5, 0x7F, 0x71, 0x75, 0x85, 0x7F,
    0xC8, 0xA5, 0x80, 0x71, 0x75, 0x85, 0x80, 0xCA, 0xD0, 0xED, 0xA9, 0x00,
    0x85, 0x82, 0xA5, 0x81, 0x0A, 0x26, 0x82, 0x0A, 0x26, 0x82, 0x0A, 0x26,
    0x82, 0x18, 0x65, 0x7F, 0x85, 0x7F, 0xA5, 0x82, 0x65, 0x80, 0x85, 0x80,
    0xA5, 0x7B, 0x85, 0x7C, 0x38, 0xB0, 0x18, 0x18, 0xA5, 0x7D, 0x65, 0x79,
    0x85, 0x7D, 0xA5, 0x7E, 0x65, 0x7A, 0x85, 0x7E, 0x18, 0xA5, 0x7F, 0x69,
    0x08, 0x85, 0x7F, 0x90, 0x02, 0xE6, 0x80, 0xA5, 0x7F, 0x85, 0x81, 0xA5,
    0x80, 0x85, 0x82, 0xA5, 0x74, 0x29, 0x07, 0x85, 0x8A, 0x38, 0xA5, 0x7D,
    0xE5, 0x8A, 0x85, 0x83, 0xA5, 0x7E, 0xE9, 0x00, 0x85, 0x84, 0x18, 0xA5,
    0x83, 0x65, 0x77, 0x85, 0x85, 0xA5, 0x84, 0x65, 0x78, 0x85, 0x86, 0xA5,
    0x77, 0x85, 0x87, 0xA5, 0x78, 0x85, 0x88, 0xA4, 0x8A, 0x38, 0xB0, 0x2A,
    0xD0, 0xB1, 0x18, 0xA5, 0x83, 0x65, 0x89, 0x85, 0x83, 0x90, 0x02, 0xE6,
    0x84, 0x18, 0xA5, 0x85, 0x65, 0x89, 0x85, 0x85, 0x90, 0x02, 0xE6, 0x86,
    0xA0, 0x02, 0x18, 0xA5, 0x81, 0x71, 0x75, 0x85, 0x81, 0xC8, 0xA5, 0x82,
    0x71, 0x75, 0x85, 0x82, 0xA0, 0x00, 0x84, 0x8A, 0xA9, 0x08, 0x38, 0xE5,
    0x8A, 0xA6, 0x88, 0xD0, 0x06, 0xC5, 0x87, 0x90, 0x02, 0xA5, 0x87, 0x85,
    0x8B, 0x18, 0x65, 0x8A, 0x85, 0x89, 0x38, 0xA5, 0x87, 0xE5, 0x8B, 0x85,
    0x87, 0xB0, 0x02, 0xC6, 0x88, 0xB1, 0x81, 0x31, 0x83, 0x11, 0x85, 0x91,
    0x81, 0xC8, 0xC4, 0x89, 0xD0, 0xF3, 0xA5, 0x87, 0x05, 0x88, 0xD0, 0xA2,
    0xC6, 0x7C, 0xD0, 0x9C, 0x18, 0x60,
];

/// Décalage du descripteur de l'écran (`eb_desc`) dans le bloc.
pub const DESC_OFFSET: usize = 222;

/// Frames encodées (`electron-bitmap`) d'un sprite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteFrames {
    /// Nom (ASCII, manifeste).
    pub name: String,
    /// Frames encodées.
    pub frames: Vec<Vec<u8>>,
}

/// Taille de la table : N, deux octets par sprite, deux par frame.
fn table_len(sprites: &[SpriteFrames]) -> usize {
    1 + 2 * sprites.len() + 2 * sprites.iter().map(|s| s.frames.len()).sum::<usize>()
}

/// Taille du bloc : code, table et frames.
pub fn block_len(sprites: &[SpriteFrames]) -> usize {
    CODE.len()
        + table_len(sprites)
        + sprites
            .iter()
            .flat_map(|s| s.frames.iter().map(Vec::len))
            .sum::<usize>()
}

/// Bloc de code machine pour l'écran `g` : [`CODE`] (descripteur de
/// l'écran en [`DESC_OFFSET`] : début câblé de l'écran, octets par rangée
/// de caractères, octets par ligne, 32 rangées, mots de poids faible
/// d'abord), table (N, nombre de frames de chaque sprite, rang de sa
/// première frame, position de chaque frame depuis le début du bloc sur
/// 2 octets, **poids faible d'abord**), frames. Indépendant de l'adresse de
/// chargement.
///
/// # Erreurs
/// Aucun sprite, sprite sans frame, plus de [`MAX_SPRITES`] sprites ou de
/// [`MAX_FRAMES`] frames en tout, bloc de plus de 65 535 octets.
///
/// # Exemple
/// ```
/// use sprite_formats::basic::electron::{CODE, DESC_OFFSET, SpriteFrames, block, block_len};
/// use sprite_hardware::profiles::electron::graphics_of;
/// let g = graphics_of("sw-mode1").unwrap();
/// let s = [SpriteFrames { name: "A".into(), frames: vec![vec![0; 10]] }];
/// let b = block(g, &s).unwrap();
/// assert_eq!(b.len(), block_len(&s));
/// // Écran en &3000, rangées de 640 octets, 80 octets par ligne, 32 rangées.
/// assert_eq!(&b[DESC_OFFSET..DESC_OFFSET + 6], &[0x00, 0x30, 0x80, 0x02, 80, 32]);
/// let t = CODE.len();
/// assert_eq!(&b[t..t + 5], &[1, 1, 0, 0x6F, 0x02]); // N, frames, rang, position 623
/// ```
pub fn block(g: Graphics, sprites: &[SpriteFrames]) -> Result<Vec<u8>, FormatError> {
    let total: usize = sprites.iter().map(|s| s.frames.len()).sum();
    if sprites.is_empty() || sprites.len() > MAX_SPRITES || total > MAX_FRAMES {
        return Err(FormatError::Unsupported(tr!(
            "{} sprite(s) et {total} frame(s) : 1 à {MAX_SPRITES} sprites et 1 à {MAX_FRAMES} frames attendus",
            sprites.len()
        )));
    }
    if let Some(s) = sprites.iter().find(|s| s.frames.is_empty()) {
        return Err(FormatError::Unsupported(tr!(
            "sprite « {} » : aucune frame",
            s.name
        )));
    }
    let len = block_len(sprites);
    if len > usize::from(u16::MAX) {
        return Err(FormatError::Unsupported(tr!(
            "bloc de {len} octets : plus que les 65 535 adressables par le 6502"
        )));
    }
    let mut out = CODE.to_vec();
    let desc = &mut out[DESC_OFFSET..DESC_OFFSET + 6];
    desc[..2].copy_from_slice(&g.base().to_le_bytes());
    desc[2..4].copy_from_slice(&(g.row_bytes() as u16).to_le_bytes());
    desc[4] = g.columns as u8;
    desc[5] = (Graphics::LINES / 8) as u8;
    out.push(sprites.len() as u8);
    out.extend(sprites.iter().map(|s| s.frames.len() as u8));
    let mut first = 0usize;
    for s in sprites {
        out.push(first as u8);
        first += s.frames.len();
    }
    let mut at = out.len() + 2 * total;
    for f in sprites.iter().flat_map(|s| &s.frames) {
        out.extend((at as u16).to_le_bytes());
        at += f.len();
    }
    for f in sprites.iter().flat_map(|s| &s.frames) {
        out.extend_from_slice(f);
    }
    debug_assert_eq!(out.len(), len);
    Ok(out)
}

/// Source vasm6502_oldstyle du bloc rangé en `base` (`C%`), fournie avec le
/// programme pour référence (le descripteur, la table et les frames sont
/// écrits par l'éditeur, voir le manifeste).
pub fn block_source(base: u16) -> String {
    format!(
        "; Bloc de code machine du programme BBC BASIC, lu par READ et EVAL en C% = {base} (&{hex}).\n; CPU 6502, assembleur vasm6502_oldstyle ; Acorn Electron ; code relogeable.\n        org     ${hex}\n{}        ; table des sprites et frames (voir le manifeste)\n",
        code_source(),
        hex = format_args!("{base:04X}")
    )
}

// ---------------------------------------------------------------------------
// Programme
// ---------------------------------------------------------------------------

/// Affichage d'une frame par le programme d'exemple :
/// `S%=s:F%=f:X%=x:Y%=y:R%=USR(C%) AND 255`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Show {
    /// N° de sprite.
    pub sprite: u8,
    /// N° de frame.
    pub frame: u8,
    /// Colonne en pixels du mode.
    pub x: u16,
    /// Ligne (0 à 255).
    pub y: u8,
}

/// Positions de l'exemple (`sizes` = largeur, hauteur, nombre de frames
/// de chaque sprite) : chaque frame de chaque sprite, de gauche à droite à
/// partir de (8, 5), espacées de 4 pixels, la copie `k` au décalage `[0, 3,
/// 5, 7]` (8 pixels par octet), `[0, 1, 2, 3]` (4) ou `[0, 1, 0, 1]` (2)
/// d'indice `k mod 4` dans l'octet, rangée suivante (3 lignes plus bas que
/// la plus haute frame) quand la ligne est pleine ; arrêt à la première
/// copie qui ne tient plus.
pub fn placements(g: Graphics, sizes: &[(u32, u32, usize)]) -> Vec<Show> {
    let shifts: [u32; 4] = match g.ppb {
        8 => [0, 3, 5, 7],
        4 => [0, 1, 2, 3],
        _ => [0, 1, 0, 1],
    };
    let mut out = Vec::new();
    let (mut cx, mut y, mut row_h) = (8u32, 5u32, 0u32);
    let mut k = 0usize;
    for (s, &(w, h, n)) in sizes.iter().enumerate() {
        for f in 0..n {
            let shift = shifts[k % 4];
            let mut x = cx.next_multiple_of(g.ppb) + shift;
            if x + w > g.width {
                y += row_h + 3;
                row_h = 0;
                x = 8 + shift;
            }
            if x + w > g.width || y + h > Graphics::LINES {
                return out;
            }
            out.push(Show {
                sprite: s as u8,
                frame: f as u8,
                x: x as u16,
                y: y as u8,
            });
            row_h = row_h.max(h);
            cx = x + w + 4;
            k += 1;
        }
    }
    out
}

/// Lignes de l'écran (première, dernière) couvertes par les affichages
/// `shows` de hauteurs `heights` (bandes du fond de l'exemple) ; `None`
/// sans affichage.
pub fn stripe_rows(shows: &[Show], heights: &[u32]) -> Option<(u32, u32)> {
    shows
        .iter()
        .zip(heights)
        .filter(|(_, h)| **h > 0)
        .map(|(s, &h)| (u32::from(s.y), u32::from(s.y) + h - 1))
        .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
}

/// Organisation mémoire visée (option `memoire`) : `PAGE`.
pub use crate::native::electron::Memory;

/// Paramètres du programme.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Écran (mode du projet).
    pub graphics: Graphics,
    /// Codes physiques (0 à 7) des couleurs logiques, posés par `VDU 19`.
    pub palette: &'a [u32],
    /// `PAGE` visé (calcul de la place).
    pub memory: Memory,
    /// Sprites (frames encodées).
    pub sprites: &'a [SpriteFrames],
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Affichages de l'exemple (`None` : pas d'exemple, `END` après la
    /// préparation).
    pub example: Option<&'a [Show]>,
    /// Titre (premier `REM`).
    pub title: &'a str,
    /// Lignes `REM` d'aide, après le titre.
    pub help: &'a [String],
    /// Message affiché si la place manque.
    pub memory_message: &'a str,
    /// Message affiché si la somme des `DATA` est fausse.
    pub data_message: &'a str,
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte, une ligne numérotée par ligne, fins de ligne `\n`.
    pub text: String,
    /// Nombre de lignes.
    pub line_count: usize,
    /// Mémoire du programme de `PAGE` à `TOP − 1` (contenu de la cassette).
    pub program: Vec<u8>,
    /// Adresse du bloc (`C%` = `TOP`) avec le `PAGE` visé.
    pub base: u16,
    /// Bloc de code machine.
    pub block: Vec<u8>,
    /// Somme des octets du bloc (`K%`).
    pub checksum: u32,
    /// Place exigée par le programme entre `TOP` et le début de l'écran
    /// (bloc, `A$`, pile) : valeur testée avant `MODE`.
    pub need: usize,
    /// Lignes de l'écran des bandes du fond de l'exemple.
    pub stripes: Option<(u32, u32)>,
    /// Ligne de la boucle finale (exemple) ou de `END`.
    pub end_line: u32,
    /// Première ligne `DATA`.
    pub data_line: u32,
    /// Octets libres au-delà de [`Generated::need`] avec le `PAGE` visé.
    pub spare: usize,
}

/// Lignes `DATA` des octets `bytes` en hexadécimal (une chaîne par ligne,
/// sans guillemets), numérotées à partir de `first` de `step` en `step`,
/// chacune d'au plus [`MAX_TEXT_LINE`] caractères.
fn data_lines(bytes: &[u8], first: u32, step: u32) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let number = first + step * out.len() as u32;
        let room = (MAX_TEXT_LINE - format!("{number} DATA ").len()) / 2;
        let (chunk, tail) = rest.split_at(room.min(rest.len()));
        let hex: String = chunk.iter().map(|b| format!("{b:02X}")).collect();
        out.push((number, format!("DATA {hex}")));
        rest = tail;
    }
    out
}

/// Instructions `VDU 19,l,p,0,0,0` de la palette, regroupées en lignes de
/// [`MAX_TEXT_LINE`] caractères au plus (numéro de `digits` chiffres
/// compris).
fn palette_lines(palette: &[u32], digits: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for (l, p) in palette.iter().enumerate() {
        let item = format!("19,{l},{p},0,0,0");
        if !cur.is_empty() && digits + 1 + 4 + cur.len() + 1 + item.len() > MAX_TEXT_LINE {
            out.push(format!("VDU {}", std::mem::take(&mut cur)));
        }
        if !cur.is_empty() {
            cur.push(',');
        }
        cur.push_str(&item);
    }
    if !cur.is_empty() {
        out.push(format!("VDU {cur}"));
    }
    out
}

/// Construit le programme, le bloc et la mémoire tokenisée (voir le
/// module).
///
/// # Erreurs
/// Bloc invalide ([`block`]), palette de plus de couleurs que le mode,
/// numérotation au-delà de [`MAX_LINE`], ligne trop longue, ou programme,
/// bloc, `A$` et pile qui ne tiennent pas entre le `PAGE` visé et le début
/// de l'écran.
///
/// # Exemple
/// ```
/// use sprite_formats::basic::electron::{Memory, Params, SpriteFrames, program};
/// use sprite_hardware::profiles::electron::graphics_of;
/// let sprites = [SpriteFrames { name: "A".into(), frames: vec![vec![1, 0, 8, 1, 27, 0, 1, 29, 0, 1, 31, 0, 1, 33, 0, 1, 35, 0, 1, 37, 0, 1, 39, 0, 1, 41, 0, 0x7F, 0x80]] }];
/// let g = program(&Params {
///     graphics: graphics_of("sw-mode4").unwrap(),
///     palette: &[0, 7],
///     memory: Memory::Cassette,
///     sprites: &sprites,
///     start: 10,
///     step: 10,
///     example: None,
///     title: "DEMO",
///     help: &[],
///     memory_message: "MEMOIRE",
///     data_message: "DATA",
/// })?;
/// assert_eq!(usize::from(g.base), 0x0E00 + g.program.len()); // C% = TOP
/// assert!(g.text.contains("\n30 MODE 4\n"));
/// assert!(g.text.contains("VDU 19,0,0,0,0,0,19,1,7,0,0,0\n"));
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let g = p.graphics;
    if p.palette.len() > g.colours() as usize || p.palette.iter().any(|&c| c > 7) {
        return Err(FormatError::Unsupported(tr!(
            "palette de {} couleur(s) : au plus {} codes de 0 à 7 en mode {}",
            p.palette.len(),
            g.colours(),
            g.mode
        )));
    }
    let block = block(g, p.sprites)?;
    let len = block.len();
    let need = len + STRING_MARGIN + STACK_MARGIN;
    let checksum: u32 = block.iter().map(|&b| u32::from(b)).sum();
    let screen = g.base();
    let mut items: Vec<Option<String>> = vec![Some(format!("REM {}", p.title))];
    items.extend(p.help.iter().map(|h| Some(format!("REM {h}"))));
    items.push(Some(format!(
        "IF &{screen:X}-TOP<{need} THEN PRINT \"{}\":END",
        p.memory_message
    )));
    items.push(Some(format!("MODE {}", g.mode)));
    items.push(Some("VDU 23,1,0;0;0;0;".into()));
    let digits = MAX_LINE.to_string().len();
    items.extend(palette_lines(p.palette, digits).into_iter().map(Some));
    items.push(Some(format!("DIM C% {}:I%=0:K%=0", len - 1)));
    items.push(Some(format!(
        "REPEAT READ A$:FOR J%=1 TO LEN A$ STEP 2:B%=EVAL(\"&\"+MID$(A$,J%,2)):C%?I%=B%:K%=K%+B%:I%=I%+1:NEXT:UNTIL I%>={len}"
    )));
    items.push(Some(format!(
        "IF K%<>{checksum} THEN PRINT \"{}\":END",
        p.data_message
    )));
    let mut stripes = None;
    match p.example {
        Some(shows) => {
            let heights: Vec<u32> = shows
                .iter()
                .map(|s| {
                    p.sprites
                        .get(usize::from(s.sprite))
                        .and_then(|sp| sp.frames.get(usize::from(s.frame)))
                        .and_then(|f| f.get(..2))
                        .map_or(0, |h| u32::from(u16::from_le_bytes([h[0], h[1]])))
                })
                .collect();
            stripes = stripe_rows(shows, &heights);
            if let Some((a, b)) = stripes {
                items.push(Some(format!(
                    "FOR I%={a} TO {b}:GCOL 0,I% MOD {}:MOVE 0,1020-4*I%:DRAW 1279,1020-4*I%:NEXT",
                    g.colours()
                )));
            }
            for s in shows {
                items.push(Some(format!(
                    "S%={}:F%={}:X%={}:Y%={}:R%=USR(C%) AND 255",
                    s.sprite, s.frame, s.x, s.y
                )));
            }
            items.push(None);
        }
        None => items.push(Some("END".into())),
    }
    let number_of = |i: usize| p.start + p.step * i as u32;
    let end_index = items.len() - 1;
    let data_line = number_of(items.len());
    let mut lines: Vec<(u32, String)> = items
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            let n = number_of(i);
            (n, item.unwrap_or_else(|| format!("GOTO {n}")))
        })
        .collect();
    lines.extend(data_lines(&block, data_line, p.step));
    let last = lines.last().map_or(0, |l| l.0);
    if p.start > MAX_LINE || last > MAX_LINE {
        return Err(FormatError::Unsupported(tr!(
            "numérotation : {} lignes de {} en {} dépassent {MAX_LINE}",
            lines.len(),
            p.start,
            p.step
        )));
    }
    let text: String = lines.iter().map(|(n, l)| format!("{n} {l}\n")).collect();
    let program = tokenize(&text)?;
    let top = usize::from(p.memory.org()) + program.len();
    let room = usize::from(screen).saturating_sub(top);
    if room < need {
        return Err(FormatError::Unsupported(tr!(
            "mémoire insuffisante : programme BASIC de {} octets en &{:04X} (memoire={}), bloc de {len} octets, {STRING_MARGIN} octets pour A$ et {STACK_MARGIN} de pile sous l'écran en &{screen:04X} : {} octets de trop ; {}",
            program.len(),
            p.memory.org(),
            p.memory.name(),
            top + need - usize::from(screen),
            match p.memory {
                Memory::Plus3 => tr!(
                    "réduire les frames (option frames) ou viser l'Electron sans Plus 3 (option memoire=cassette)"
                ),
                Memory::Cassette if screen < 0x5800 => tr!(
                    "réduire les frames (option frames) ou choisir le mode 4 ou 5 (écran en &5800)"
                ),
                Memory::Cassette => tr!("réduire les frames (option frames)"),
            }
        )));
    }
    Ok(Generated {
        line_count: lines.len(),
        text,
        program,
        base: top as u16,
        block,
        checksum,
        need,
        stripes,
        end_line: number_of(end_index),
        data_line,
        spare: room - need,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_hardware::profiles::electron::graphics_of;

    /// vasm6502_oldstyle (`VASM6502`, `PATH`, puis `~/Logiciels/vbcc/bin`).
    fn vasm() -> Option<std::path::PathBuf> {
        if let Ok(p) = std::env::var("VASM6502") {
            return Some(p.into());
        }
        let in_path = std::process::Command::new("sh")
            .args(["-c", "command -v vasm6502_oldstyle"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().into());
        in_path.or_else(|| {
            let home = std::env::var("HOME").ok()?;
            let p = std::path::Path::new(&home).join("Logiciels/vbcc/bin/vasm6502_oldstyle");
            p.exists().then_some(p)
        })
    }

    /// Le binaire de [`CODE`] est celui de vasm, identique à deux adresses
    /// (code relogeable) ; test ignoré sans vasm.
    #[test]
    fn code_matches_vasm() {
        let Some(vasm) = vasm() else {
            eprintln!("vasm6502_oldstyle absent : comparaison non faite");
            return;
        };
        let dir = std::env::temp_dir().join(format!("electron-bas-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for org in [0x0EDCu16, 0x3A17] {
            let src = dir.join("bloc.s");
            std::fs::write(&src, block_source(org)).unwrap();
            let out = std::process::Command::new(&vasm)
                .args(["-quiet", "-Fbin", "-o", "bloc.bin", "bloc.s"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                std::fs::read(dir.join("bloc.bin")).unwrap(),
                CODE,
                "org {org:04X}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Lignes tapées dans MAME et relues dans sa mémoire (sondes de
    /// `[electron-basic]`).
    #[test]
    fn crunch_matches_the_rom() {
        let c = |s: &str| crunch(s).unwrap().1;
        assert_eq!(c("10 REM TOKENS"), b" \xF4 TOKENS".to_vec());
        assert_eq!(
            c("20 HIMEM=HIMEM:PAGE=PAGE:TIME=0:LOMEM=TOP"),
            b" \xD3=\x93:\xD0=\x90:\xD1=0:\xD2=\xB8P".to_vec()
        );
        assert_eq!(
            c("30 IF K%<>1234 THEN PRINT \"ERR\":END"),
            b" \xE7 K%<>1234 \x8C \xF1 \"ERR\":\xE0".to_vec()
        );
        assert_eq!(
            c(
                "40 REPEAT READ A$:FOR J%=1 TO LEN A$ STEP 2:B%=EVAL(\"&\"+MID$(A$,J%,2)):C%?I%=B%:K%=K%+B%:I%=I%+1:NEXT:UNTIL I%>=8"
            ),
            b" \xF5 \xF3 A$:\xE3 J%=1 \xB8 \xA9 A$ \x88 2:B%=\xA0(\"&\"+\xC1A$,J%,2)):C%?I%=B%:K%=K%+B%:I%=I%+1:\xED:\xFD I%>=8"
                .to_vec()
        );
        assert_eq!(
            c("50 FOR I%=5 TO 20:GCOL 0,I% MOD 4:MOVE 0,1020-4*I%:DRAW 1279,1020-4*I%:NEXT"),
            b" \xE3 I%=5 \xB8 20:\xE6 0,I% \x83 4:\xEC 0,1020-4*I%:\xDF 1279,1020-4*I%:\xED"
                .to_vec()
        );
        assert_eq!(
            c("60 S%=0:F%=1:X%=8:Y%=5:R%=USR(C%) AND 255:?&C00=USR(C%):?&C01=R%"),
            b" S%=0:F%=1:X%=8:Y%=5:R%=\xBA(C%) \x80 255:?&C00=\xBA(C%):?&C01=R%".to_vec()
        );
        assert_eq!(
            c("70 VDU 23,1,0;0;0;0;:VDU 19,1,4,0,0,0:DIM C% 7:MODE 1"),
            b" \xEF 23,1,0;0;0;0;:\xEF 19,1,4,0,0,0:\xDE C% 7:\xEB 1".to_vec()
        );
        assert_eq!(c("80 GOTO 80"), b" \xE5 \x8D\x44\x50\x40".to_vec());
        assert_eq!(
            c("90 DATA A905A200,A00018"),
            b" \xDC A905A200,A00018".to_vec()
        );
        assert_eq!(c("100 *TAPE"), b" *TAPE".to_vec());
        assert_eq!(
            c("110 TOPX=TIMER:PRINT TOP:ENDX=1:END"),
            b" \xB8PX=TIMER:\xF1 \xB8P:ENDX=1:\xE0".to_vec()
        );
        assert_eq!(
            c("120 ON X GOTO 10,20,30 ELSE 40"),
            b" \xEE X \xE5 \x8D\x54\x4A\x40,\x8D\x54\x54\x40,\x8D\x54\x5E\x40 \x8B \x8D\x54\x68\x40"
                .to_vec()
        );
        assert_eq!(
            c("130 A=&EF:B=.5E3:PROCFOO:Z=FNBAR(1):GOSUB 100:RESTORE 90"),
            b" A=&EF:B=.5E3:\xF2FOO:Z=\xA4BAR(1):\xE4 \x8D\x44\x64\x40:\xF7 \x8D\x44\x5A\x40"
                .to_vec()
        );
        assert_eq!(
            c("140 IF A THEN 10 ELSE PRINT:PAGE=1"),
            b" \xE7 A \x8C \x8D\x54\x4A\x40 \x8B \xF1:\xD0=1".to_vec()
        );
        assert_eq!(c("150 X=1:*FX 0"), b" X=1:*FX 0".to_vec());
        assert_eq!(
            c("160 COUNTER=COUNT:CLSX=1:CLS"),
            b" COUNTER=\x9C:CLSX=1:\xDB".to_vec()
        );
        // Ligne de la première sonde, sans espace après le numéro.
        assert_eq!(c("30A%=TOP:B%=HIMEM"), b"A%=\xB8P:B%=\x93".to_vec());
    }

    #[test]
    fn crunch_and_tokenize_refuse_bad_lines() {
        assert!(crunch("REM SANS NUMERO").is_err());
        assert!(crunch("32768 END").is_err());
        assert!(crunch("10 print").is_err());
        assert!(crunch(&format!("10 REM {}", "A".repeat(232))).is_err());
        assert!(crunch(&format!("10 REM {}", "A".repeat(231))).is_ok());
        assert!(tokenize("20 END\n10 END\n").is_err());
        // Numéro au-delà de 32767 après GOTO : laissé en chiffres.
        assert_eq!(crunch("1 GOTO 40000").unwrap().1, b" \xE5 40000".to_vec());
    }

    #[test]
    fn tokenize_and_line_offsets() {
        // Programme de la première sonde (`PAGE` = &E00, `TOP` = &E2A).
        let m = tokenize("10 REM AB\n20 PRINT \"X\":GOTO 20\n30A%=TOP:B%=HIMEM\n").unwrap();
        assert_eq!(m.len(), 0x2A);
        assert_eq!(&m[..9], &[0x0D, 0, 10, 9, 0x20, 0xF4, 0x20, 0x41, 0x42]);
        assert_eq!(&m[9..13], &[0x0D, 0, 20, 0x11]);
        assert_eq!(&m[m.len() - 2..], &[0x0D, 0xFF]);
        assert_eq!(line_offset(&m, 20), Some((9, 0x11)));
        assert_eq!(line_offset(&m, 30), Some((26, 14)));
        assert_eq!(line_offset(&m, 25), None);
    }

    fn frames(n: usize, len: usize) -> Vec<Vec<u8>> {
        (0..n).map(|k| vec![k as u8 + 1; len]).collect()
    }

    #[test]
    fn block_table_points_to_each_frame() {
        let g = graphics_of("sw-mode5").unwrap();
        let s = [
            SpriteFrames {
                name: "A".into(),
                frames: frames(2, 7),
            },
            SpriteFrames {
                name: "B".into(),
                frames: frames(1, 5),
            },
        ];
        let b = block(g, &s).unwrap();
        let t = CODE.len();
        assert_eq!(
            &b[DESC_OFFSET..DESC_OFFSET + 6],
            &[0x00, 0x58, 0x40, 0x01, 40, 32]
        );
        assert_eq!(&b[t..t + 5], &[2, 2, 1, 0, 2]);
        let pos = |k: usize| usize::from(u16::from_le_bytes([b[t + 5 + 2 * k], b[t + 6 + 2 * k]]));
        assert_eq!(pos(0), t + 11);
        assert_eq!(&b[pos(1)..pos(1) + 7], &[2; 7]);
        assert_eq!(&b[pos(2)..], &[1; 5]);
        assert!(block(g, &[]).is_err());
        let empty = SpriteFrames {
            name: "V".into(),
            frames: Vec::new(),
        };
        assert!(block(g, &[empty]).is_err());
        let many: Vec<SpriteFrames> = (0..=MAX_SPRITES)
            .map(|i| SpriteFrames {
                name: format!("S{i}"),
                frames: frames(1, 1),
            })
            .collect();
        assert!(block(g, &many).is_err());
        assert!(block(g, &many[..MAX_SPRITES]).is_ok());
    }

    fn params<'a>(
        g: Graphics,
        palette: &'a [u32],
        memory: Memory,
        sprites: &'a [SpriteFrames],
        example: Option<&'a [Show]>,
    ) -> Params<'a> {
        Params {
            graphics: g,
            palette,
            memory,
            sprites,
            start: 10,
            step: 10,
            example,
            title: "T",
            help: &[],
            memory_message: "MEMOIRE",
            data_message: "DATA",
        }
    }

    #[test]
    fn program_lines_and_memory() {
        let g = graphics_of("sw-mode2").unwrap();
        let s = [SpriteFrames {
            name: "A".into(),
            frames: vec![{
                let mut f = vec![2, 0];
                f.resize(400, 0x55);
                f
            }],
        }];
        let shows = [Show {
            sprite: 0,
            frame: 0,
            x: 8,
            y: 5,
        }];
        let pal: Vec<u32> = (0..16).map(|i| 7 - (i % 8)).collect();
        let res = program(&params(g, &pal, Memory::Cassette, &s, Some(&shows))).unwrap();
        assert_eq!(usize::from(res.base), 0x0E00 + res.program.len());
        let lines: Vec<&str> = res.text.lines().collect();
        assert_eq!(
            lines[1],
            format!("20 IF &3000-TOP<{} THEN PRINT \"MEMOIRE\":END", res.need)
        );
        assert_eq!(lines[2], "30 MODE 2");
        assert_eq!(lines[3], "40 VDU 23,1,0;0;0;0;");
        // 16 couleurs : une seule ligne VDU 19.
        assert!(lines[4].starts_with("50 VDU 19,0,7,0,0,0,19,1,6,0,0,0"));
        assert!(lines[4].ends_with(",19,15,0,0,0,0"), "{}", lines[4]);
        assert_eq!(
            lines[5],
            format!("60 DIM C% {}:I%=0:K%=0", res.block.len() - 1)
        );
        assert_eq!(
            lines[8],
            "90 FOR I%=5 TO 6:GCOL 0,I% MOD 16:MOVE 0,1020-4*I%:DRAW 1279,1020-4*I%:NEXT"
        );
        assert_eq!(lines[9], "100 S%=0:F%=0:X%=8:Y%=5:R%=USR(C%) AND 255");
        assert_eq!(lines[10], "110 GOTO 110");
        assert_eq!((res.end_line, res.data_line), (110, 120));
        assert!(lines.iter().all(|l| l.len() <= MAX_TEXT_LINE));
        let data: Vec<u8> = lines[11..]
            .iter()
            .flat_map(|l| {
                let hex = l.split_once("DATA ").unwrap().1;
                (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(data, res.block);
        assert_eq!(
            res.checksum,
            res.block.iter().map(|&b| u32::from(b)).sum::<u32>()
        );
        assert_eq!(res.program, tokenize(&res.text).unwrap());
        assert_eq!(res.need, res.block.len() + STRING_MARGIN + STACK_MARGIN);
        let none = program(&params(g, &pal, Memory::Plus3, &s, None)).unwrap();
        assert!(none.text.contains(&format!(
            "\n{} END\n{} DATA ",
            none.end_line, none.data_line
        )));
        assert_eq!(usize::from(none.base), 0x1D00 + none.program.len());
        // Palette trop longue, code physique au-delà de 7.
        let g4 = graphics_of("sw-mode4").unwrap();
        assert!(program(&params(g4, &[0, 7, 1], Memory::Cassette, &s, None)).is_err());
        assert!(program(&params(g4, &[0, 8], Memory::Cassette, &s, None)).is_err());
    }

    #[test]
    fn program_refuses_what_does_not_fit() {
        let g = graphics_of("sw-mode1").unwrap();
        let pal = [0, 1, 3, 7];
        let mid = [SpriteFrames {
            name: "A".into(),
            frames: frames(1, 1200),
        }];
        // Tient avec PAGE = &E00, pas avec le Plus 3 (PAGE = &1D00).
        assert!(program(&params(g, &pal, Memory::Cassette, &mid, None)).is_ok());
        let e = program(&params(g, &pal, Memory::Plus3, &mid, None)).unwrap_err();
        assert!(e.to_string().contains("memoire=cassette"), "{e}");
        // Le mode 5 laisse bien plus de place (écran en &5800).
        let g5 = graphics_of("sw-mode5").unwrap();
        assert!(program(&params(g5, &pal, Memory::Plus3, &mid, None)).is_ok());
        // Limite : le plus grand bloc accepté laisse moins de place libre
        // qu'une ligne DATA de plus.
        let fits = |n: usize| {
            let s = [SpriteFrames {
                name: "A".into(),
                frames: vec![vec![1; n]],
            }];
            program(&params(g, &pal, Memory::Cassette, &s, None)).map(|p| p.spare)
        };
        let (mut lo, mut hi) = (100, 10_000);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if fits(mid).is_ok() {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        assert!(fits(lo).unwrap() < 16, "{:?}", fits(lo));
    }

    #[test]
    fn placements_use_every_shift_and_stay_on_screen() {
        let g = graphics_of("sw-mode0").unwrap();
        let p = placements(g, &[(16, 16, 2), (13, 9, 3)]);
        assert_eq!(p.len(), 5);
        let shifts: Vec<u16> = p.iter().map(|s| s.x % 8).collect();
        assert_eq!(shifts, vec![0, 3, 5, 7, 0]);
        let g2 = graphics_of("sw-mode2").unwrap();
        let p2 = placements(g2, &[(40, 30, 12)]);
        assert!(
            p2.iter()
                .all(|s| u32::from(s.x) + 40 <= 160 && u32::from(s.y) + 30 <= 256)
        );
        assert_eq!(p2.len(), 12);
        assert_eq!(stripe_rows(&p2, &vec![30; p2.len()]), Some((5, 133)));
    }
}
