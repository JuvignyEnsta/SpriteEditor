//! Tokeniseur et lecteur (listing) du code source **AMOS Basic 1.x** et
//! **AMOS Professional 2.00** (même format de ligne, jetons d'AMOS 1.2
//! conservés par AMOS Professional, voir [`super::Version`]).
//!
//! Références : `[amos-formats]` (ExoticA, *AMOS file formats*, section
//! « AMOS source code file format ») et `[amostools]` (`amoslib.c` de
//! Stuart Caie : `AMOS_print_source`), voir
//! `docs/hardware/verification.md`. La table des mots-clés vient de
//! l'exécutable d'AMOS 1.2 ([`super::tokens`]).
//!
//! ## Lignes
//!
//! Chaque ligne tokenisée commence par deux octets : sa **longueur en mots
//! de 16 bits** (en-tête compris, 255 au plus) et son **indentation**
//! (nombre d'espaces de tête + 1 ; l'éditeur décale de 3 espaces par
//! niveau de bloc, mais conserve la saisie : les programmes des
//! disquettes ont des indentations libres), suivis des jetons
//! **gros-boutistes** et d'un jeton nul `$0000` final.
//!
//! ## Jetons
//!
//! - `$0006` variable, `$000C` étiquette en tête de ligne, `$0012` appel
//!   de procédure (forme produite par la phase de test ; l'éditeur range
//!   un appel en `$0006`), `$0018` étiquette visée (`Goto`, `Gosub`…) : mot réservé
//!   à l'interpréteur (décalage de la variable, 6 octets par variable dans
//!   l'ordre de première apparition dans les programmes sans procédure),
//!   longueur du nom arrondie au nombre pair, drapeaux (`1` = `#`
//!   flottant, `2` = `$` chaîne, `$80` = nom de procédure), nom en
//!   **minuscules** complété d'un octet nul si sa longueur est impaire ;
//! - `$003E` entier décimal, `$0036` hexadécimal, `$001E` binaire : valeur
//!   sur 32 bits ;
//! - `$0046` flottant simple précision d'AMOS (format FFP de Motorola :
//!   mantisse de 24 bits au bit de poids fort à 1, bit 7 de signe toujours
//!   nul, exposant `e` sur 7 bits ; valeur `mantisse · 2^(e − 88)`) ;
//! - `$0026` chaîne entre `"` (`$002E` entre `'`) : longueur sur 16 bits,
//!   caractères, octet nul si la longueur est impaire ;
//! - `$064A` `Rem` et `$0652` `'` : un octet nul, la longueur du texte sur
//!   un octet, le texte (tel quel, espaces compris) ; la longueur est
//!   toujours **paire** (AMOS ajoute une espace à un texte impair ; un
//!   texte impair suivi d'un octet nul fait planter AMOS 1.2) ;
//! - `For`, `Repeat`, `While`, `Do`, `If`, `Else`, `Data` : suivis de
//!   2 octets, `Exit If`, `Exit`, `On` de 4 octets, `Procedure` de 8 octets
//!   (distance jusqu'à la ligne `End Proc` sur 4 octets, graine de
//!   chiffrement et drapeaux) ; ces champs sont **calculés par la phase de
//!   test** d'AMOS (les programmes non testés des disquettes les ont à
//!   zéro, comme le drapeau `$80` des noms de procédure) : le tokeniseur
//!   les laisse à zéro et le fichier est marqué « non testé » ;
//! - tous les autres jetons sont le décalage du mot-clé dans la table
//!   ([`super::tokens::KEYWORDS`], plus [`super::tokens::PRO_KEYWORDS`]
//!   pour AMOS Professional). Un mot-clé à **variantes** reçoit le
//!   jeton de la variante dont la signature a le même nombre de
//!   paramètres, séparés de la même façon (`,` ou `To`), que l'appel :
//!   `Cls` → `$0BAE`, `Cls 0` → `$0BB8`. Placé en tête d'instruction, un
//!   mot-clé à la fois instruction et fonction (`Colour`) prend la variante
//!   instruction, sinon la variante fonction. Les programmes testés des
//!   disquettes contiennent tantôt la variante, tantôt l'entrée de tête
//!   (ligne modifiée après le test) : AMOS accepte les deux, sa phase de
//!   test choisissant la variante.
//!
//! Le texte accepté est celui que produit [`list_source`] (et `listamos`) :
//! une instruction AMOS par mot-clé, variables en majuscules ou
//! minuscules, `Rem`/`'` jusqu'à la fin de la ligne. Les jetons
//! d'extension (`$004E`) et les flottants double précision d'AMOS Pro ne
//! sont pas produits.

use super::Version;
use super::tokens::{Keyword, all_keywords};
use crate::error::FormatError;
use sprite_i18n::tr;
use std::collections::HashMap;

/// Variable (`$0006`).
pub const TK_VAR: u16 = 0x0006;
/// Étiquette en tête de ligne (`$000C`).
pub const TK_LABEL: u16 = 0x000C;
/// Appel de procédure (`$0012`).
pub const TK_PROC_CALL: u16 = 0x0012;
/// Étiquette visée par `Goto`, `Gosub`… (`$0018`).
pub const TK_LABEL_REF: u16 = 0x0018;
/// Entier binaire (`$001E`).
pub const TK_BIN: u16 = 0x001E;
/// Chaîne entre guillemets (`$0026`).
pub const TK_STRING: u16 = 0x0026;
/// Chaîne entre apostrophes (`$002E`).
pub const TK_STRING_QUOTE: u16 = 0x002E;
/// Entier hexadécimal (`$0036`).
pub const TK_HEX: u16 = 0x0036;
/// Entier décimal (`$003E`).
pub const TK_INT: u16 = 0x003E;
/// Flottant simple précision (`$0046`).
pub const TK_FLOAT: u16 = 0x0046;
/// Instruction d'extension (`$004E`).
pub const TK_EXTENSION: u16 = 0x004E;
/// Flottant double précision d'AMOS Pro (`$2B6A`).
pub const TK_DOUBLE: u16 = 0x2B6A;
/// `Rem`.
pub const TK_REM: u16 = 0x064A;
/// `'` (commentaire).
pub const TK_QUOTE_REM: u16 = 0x0652;
/// `Procedure`.
pub const TK_PROCEDURE: u16 = 0x0376;
/// `End Proc`.
pub const TK_END_PROC: u16 = 0x0390;

const TK_COLON: u16 = 0x0054;
const TK_COMMA: u16 = 0x005C;
const TK_OPEN: u16 = 0x0074;
const TK_CLOSE: u16 = 0x007C;
const TK_OPEN_SQ: u16 = 0x0084;
const TK_CLOSE_SQ: u16 = 0x008C;
const TK_TO: u16 = 0x0094;
const TK_THEN: u16 = 0x02C6;
const TK_ELSE: u16 = 0x02D0;
const TK_GOTO: u16 = 0x02A8;
const TK_GOSUB: u16 = 0x02B2;
const TK_RESTORE: u16 = 0x0418;
const TK_RESUME_LABEL: u16 = 0x031E;
const TK_RESUME: u16 = 0x0330;
const TK_ADD: u16 = 0x0458;

/// Jetons suivis de 2 octets calculés par la phase de test.
const EXTRA2: [u16; 8] = [
    0x023C, 0x0250, 0x0268, 0x027E, 0x02BE, 0x02D0, 0x0404, 0x25A4,
];
/// Jetons suivis de 4 octets calculés par la phase de test.
const EXTRA4: [u16; 3] = [0x0290, 0x029E, 0x0316];
/// Jetons d'AMOS Pro suivis de 6 octets (`Equ`, `Lvo`, `Struc`, `Struct`).
const EXTRA6: [u16; 4] = [0x2A40, 0x2A4A, 0x2A54, 0x2A64];

/// Plus longue ligne admise par l'éditeur d'AMOS (caractères).
pub const MAX_LINE_CHARS: usize = 255;

/// Mot-clé de jeton `code`, s'il figure dans la table d'AMOS 1.2 ou
/// d'AMOS Professional ([`all_keywords`]).
pub fn keyword(code: u16) -> Option<&'static Keyword> {
    all_keywords().iter().find(|k| k.code == code)
}

/// Entrée `i` de la table complète.
fn kw(i: usize) -> &'static Keyword {
    &all_keywords()[i]
}

/// Taille des données qui suivent un mot-clé (champs de la phase de test).
pub fn extra_len(code: u16) -> usize {
    if EXTRA2.contains(&code) {
        2
    } else if EXTRA4.contains(&code) {
        4
    } else if EXTRA6.contains(&code) {
        6
    } else if code == TK_PROCEDURE {
        8
    } else {
        0
    }
}

// ---------------------------------------------------------------------------
// Flottants
// ---------------------------------------------------------------------------

/// Encode un réel positif au format flottant d'AMOS (FFP) : mantisse
/// arrondie au plus proche.
///
/// ```
/// use sprite_formats::basic::amos::tokenize::{decode_float, encode_float};
/// assert_eq!(encode_float(1.0), 0x8000_0041);
/// assert_eq!(decode_float(0x8000_0041), 1.0);
/// assert_eq!(encode_float(0.0), 0);
/// ```
pub fn encode_float(v: f64) -> u32 {
    if v <= 0.0 || !v.is_finite() {
        return 0;
    }
    let mut e = v.log2().floor() as i32 + 65;
    let mut mant = (v * 2f64.powi(88 - e)).round() as u64;
    if mant >= 1 << 24 {
        mant >>= 1;
        e += 1;
    }
    if mant < 1 << 23 {
        mant <<= 1;
        e -= 1;
    }
    if e <= 0 {
        return 0;
    }
    ((mant as u32) << 8) | (e.min(127) as u32)
}

/// Valeur d'un flottant AMOS (calcul en simple précision, comme
/// `listamos`).
pub fn decode_float(v: u32) -> f32 {
    let e = (v & 0x7F) as i32;
    if e == 0 {
        0.0
    } else {
        (v >> 8) as f32 * 2f32.powi(e - 88)
    }
}

/// Texte d'un flottant à la manière du `%G` de C (6 chiffres
/// significatifs), complété de `.0` s'il n'a ni point ni exposant
/// (forme de `listamos`).
pub fn format_float(f: f32) -> String {
    let v = f64::from(f);
    let mut s = if v == 0.0 {
        "0".to_owned()
    } else {
        let sci = format!("{v:.5e}");
        let (m, e) = sci.split_once('e').unwrap_or((&sci, "0"));
        let exp: i32 = e.parse().unwrap_or(0);
        if !(-4..6).contains(&exp) {
            let m = trim_zeros(m);
            format!(
                "{m}E{}{:02}",
                if exp < 0 { '-' } else { '+' },
                exp.unsigned_abs()
            )
        } else {
            let decimals = (5 - exp).max(0) as usize;
            trim_zeros(&format!("{v:.decimals$}")).to_owned()
        }
    };
    if !s.contains(['.', 'E']) {
        s.push_str(".0");
    }
    s
}

fn trim_zeros(s: &str) -> &str {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    }
}

// ---------------------------------------------------------------------------
// Listing
// ---------------------------------------------------------------------------

/// Nom d'un mot-clé tel que l'affiche le listing (initiale de chaque mot
/// en majuscule ; espace final retiré) et genre (`I` si le nom se termine
/// par une espace, comme dans `amoslib.c`).
fn display(k: &Keyword) -> (String, u8) {
    let mut kind = k.signature.bytes().next().unwrap_or(0xFF);
    let mut name = k.name;
    if let Some(n) = name.strip_suffix(' ') {
        name = n;
        kind = b'I';
    }
    // Initiale en majuscule au début du nom et après chaque espace
    // interne ; une espace de tête ne compte pas (« Until A or B », comme
    // `add_token` d'amoslib.c).
    let mut out = String::with_capacity(name.len());
    let mut start = true;
    for (i, c) in name.chars().enumerate() {
        out.push(if start { c.to_ascii_uppercase() } else { c });
        start = c == ' ' && i > 0;
    }
    (out, kind)
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *b.get(at)?,
        *b.get(at + 1)?,
        *b.get(at + 2)?,
        *b.get(at + 3)?,
    ]))
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// Texte d'une ligne tokenisée (sans son en-tête de deux octets), mise
/// en page comme `listamos`. Les caractères sont lus en ISO-8859-1.
fn list_line(line: &[u8], out: &mut String) -> Result<(), FormatError> {
    let bad = || FormatError::Corrupt(tr!("AMOS : ligne tokenisée tronquée"));
    let indent = usize::from(line[1]);
    if indent > 1 {
        out.extend(std::iter::repeat_n(' ', indent - 1));
    }
    let mut add_space = false;
    let mut start = true;
    let mut label_at_eol = false;
    let mut p = 2;
    while p + 1 < line.len() {
        let token = be16(line, p).ok_or_else(bad)?;
        if token == 0 {
            break;
        }
        p += 2;
        label_at_eol = false;
        if token <= TK_LABEL_REF {
            let n = usize::from(*line.get(p + 2).ok_or_else(bad)?);
            let flags = *line.get(p + 3).ok_or_else(bad)?;
            let name = line.get(p + 4..p + 4 + n).ok_or_else(bad)?;
            if add_space {
                out.push(' ');
            }
            for &c in name.iter().take_while(|&&c| c != 0) {
                out.push(char::from(c.to_ascii_uppercase()));
            }
            if token == TK_LABEL {
                if !name.first().is_some_and(u8::is_ascii_digit) {
                    out.push(':');
                }
                add_space = true;
                label_at_eol = true;
            } else {
                if flags & 1 != 0 {
                    out.push('#');
                } else if flags & 2 != 0 {
                    out.push('$');
                }
                add_space = false;
            }
            p += 4 + n + (n & 1);
        } else if token < TK_EXTENSION || token == TK_DOUBLE {
            if add_space {
                out.push(' ');
                add_space = false;
            }
            match token {
                TK_BIN => {
                    out.push_str(&format!("%{:b}", be32(line, p).ok_or_else(bad)?));
                    p += 4;
                }
                TK_STRING | TK_STRING_QUOTE => {
                    let n = usize::from(be16(line, p).ok_or_else(bad)?);
                    let q = if token == TK_STRING { '"' } else { '\'' };
                    let s = line.get(p + 2..p + 2 + n).ok_or_else(bad)?;
                    out.push(q);
                    out.push_str(&latin1(s));
                    out.push(q);
                    p += 2 + n + (n & 1);
                }
                TK_HEX => {
                    out.push_str(&format!("${:X}", be32(line, p).ok_or_else(bad)?));
                    p += 4;
                }
                TK_INT => {
                    out.push_str(&(be32(line, p).ok_or_else(bad)? as i32).to_string());
                    p += 4;
                }
                TK_FLOAT => {
                    out.push_str(&format_float(decode_float(be32(line, p).ok_or_else(bad)?)));
                    p += 4;
                }
                TK_DOUBLE => {
                    let hi = u64::from(be32(line, p).ok_or_else(bad)?);
                    let lo = u64::from(be32(line, p + 4).ok_or_else(bad)?);
                    out.push_str(&format!("{}", f64::from_bits((hi << 32 | lo) & !(1 << 63))));
                    p += 8;
                }
                _ => out.push_str(&format!("Illegal_Constant_{token:04X}")),
            }
        } else if token == TK_EXTENSION {
            let slot = *line.get(p).ok_or_else(bad)?;
            let off = be16(line, p + 2).ok_or_else(bad)?;
            out.push_str(&format!(" Extension_{slot}_{off:04X}"));
            add_space = true;
            p += 4;
        } else {
            match keyword(token) {
                Some(k) => {
                    let (name, kind) = display(k);
                    let is_func = matches!(kind, b'O' | b'0' | b'1' | b'2' | b'V');
                    if !is_func && !start {
                        add_space = true;
                    }
                    if token != TK_OPEN && add_space && !name.starts_with(' ') {
                        out.push(' ');
                    }
                    out.push_str(&name);
                    add_space = kind == b'I';
                }
                None => {
                    out.push_str(&format!(" Token_{token:04X}"));
                    add_space = true;
                }
            }
            if token == TK_REM || token == TK_QUOTE_REM {
                let n = usize::from(*line.get(p + 1).ok_or_else(bad)?);
                let text = line.get(p + 2..p + 2 + n).ok_or_else(bad)?;
                out.push_str(&latin1(
                    &text
                        .iter()
                        .copied()
                        .take_while(|&c| c != 0)
                        .collect::<Vec<_>>(),
                ));
                p += 2 + n + (n & 1);
            } else {
                p += extra_len(token);
            }
        }
        start = false;
    }
    if add_space && !label_at_eol {
        out.push(' ');
    }
    out.push('\n');
    Ok(())
}

/// Listing d'un code source tokenisé (suite de lignes, sans l'en-tête du
/// fichier `.AMOS`), une ligne de texte par ligne AMOS (voir
/// [`split_lines`]), mis en page comme `listamos` d'amostools
/// (indentation, espaces, majuscules). Les mots-clés d'AMOS 1.2 et d'AMOS
/// Professional sont reconnus ; un jeton inconnu est écrit `Token_XXXX`.
///
/// # Erreurs
/// Ligne tronquée ou qui dépasse la fin.
pub fn list_source(source: &[u8]) -> Result<String, FormatError> {
    let mut out = String::new();
    for line in split_lines(source)? {
        list_line(line, &mut out)?;
    }
    Ok(out)
}

/// Bit des drapeaux d'une ligne `Procedure` (octet 10 de la ligne) : la
/// procédure contient du code compilé (AMOS Professional), pas des jetons.
const PROC_COMPILED: u8 = 0x10;

/// Découpe un code source tokenisé en lignes (en-tête de deux octets
/// compris).
///
/// Comme `Prg_CptLines` d'AMOS Professional (`[amospro-source]`), un octet
/// de longueur nul termine le programme (certains programmes des
/// disquettes finissent par des mots nuls). Le corps d'une procédure
/// **compilée** (drapeau `$10`, code machine produit par le compilateur
/// d'AMOS Professional) n'est pas fait de lignes : il est sauté jusqu'à
/// la ligne `End Proc`, à la distance que donne la ligne `Procedure`
/// (comme `listamos`).
///
/// # Erreurs
/// Ligne qui dépasse la fin, procédure compilée sans fin.
pub fn split_lines(source: &[u8]) -> Result<Vec<&[u8]>, FormatError> {
    let mut out = Vec::new();
    let mut p = 0;
    while p < source.len() && source[p] != 0 {
        let len = usize::from(source[p]) * 2;
        let line = source.get(p..p + len).filter(|_| len >= 2).ok_or_else(|| {
            FormatError::Corrupt(tr!("AMOS : ligne de longueur invalide à l'octet {p}"))
        })?;
        out.push(line);
        let compiled = be16(line, 2) == Some(TK_PROCEDURE)
            && line.get(10).is_some_and(|f| f & PROC_COMPILED != 0);
        if compiled {
            let to_end = be32(line, 4).ok_or_else(|| {
                FormatError::Corrupt(tr!("AMOS : ligne de longueur invalide à l'octet {p}"))
            })? as usize;
            p += 8 + to_end;
            if p > source.len() {
                return Err(FormatError::Corrupt(tr!(
                    "AMOS : procédure compilée sans fin (octet {p})"
                )));
            }
        } else {
            p += len;
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Tokeniseur
// ---------------------------------------------------------------------------

/// Élément lexical d'une ligne.
#[derive(Debug, Clone, PartialEq)]
enum Item {
    /// Mot-clé (index de l'entrée de tête dans [`all_keywords`]).
    Keyword(usize),
    /// Identificateur (nom en minuscules, drapeaux de suffixe).
    Ident(String, u8),
    /// Étiquette en tête de ligne.
    Label(String),
    /// Constante numérique (jeton, valeur).
    Number(u16, u32),
    /// Chaîne (jeton, octets).
    Str(u16, Vec<u8>),
    /// Commentaire (jeton, texte).
    Rem(u16, Vec<u8>),
}

/// Noms de tête des mots-clés, en minuscules, triés du plus long au plus
/// court (pour une reconnaissance gloutonne), avec leur index dans la
/// table complète.
fn heads() -> &'static [(String, usize)] {
    static HEADS: std::sync::OnceLock<Vec<(String, usize)>> = std::sync::OnceLock::new();
    HEADS.get_or_init(|| {
        let mut v: Vec<(String, usize)> = all_keywords()
            .iter()
            .enumerate()
            .filter(|(_, k)| !k.alternative && !k.name.trim().is_empty())
            .map(|(i, k)| (k.name.trim().to_ascii_lowercase(), i))
            .collect();
        // Plus long d'abord ; à longueur égale, ordre de la table.
        v.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.1.cmp(&b.1)));
        v
    })
}

fn is_ident_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// Longueur reconnue du mot-clé `name` au début de `text` (espaces
/// internes : une ou plusieurs espaces).
fn match_keyword(text: &[u8], name: &str) -> Option<usize> {
    let mut p = 0;
    let nb = name.as_bytes();
    let mut i = 0;
    while i < nb.len() {
        let c = nb[i];
        if c == b' ' {
            if text.get(p) != Some(&b' ') {
                return None;
            }
            while text.get(p) == Some(&b' ') {
                p += 1;
            }
        } else {
            if !text.get(p).is_some_and(|t| t.eq_ignore_ascii_case(&c)) {
                return None;
            }
            p += 1;
        }
        i += 1;
    }
    // Un mot-clé d'un seul mot ne doit pas être le début d'un nom
    // (« TOTAL » n'est pas « To »). Un mot-clé de plusieurs mots est
    // reconnu même collé au nom suivant, comme l'imprime listamos
    // (« Screen SizeV(2) »).
    if !name.contains(' ')
        && nb.last().is_some_and(|&c| is_ident_char(c))
        && text.get(p).is_some_and(|&c| is_ident_char(c))
    {
        return None;
    }
    Some(p)
}

/// Mot-clé le plus long au début de `text` parmi les `limit` premières
/// entrées de la table complète (celles de la version visée).
fn find_keyword(text: &[u8], limit: usize) -> Option<(usize, usize)> {
    heads()
        .iter()
        .filter(|(_, i)| *i < limit)
        .filter_map(|(name, i)| match_keyword(text, name).map(|len| (*i, len)))
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
}

fn parse_err(line: usize, why: String) -> FormatError {
    FormatError::Unsupported(tr!("AMOS, ligne {line} : {why}"))
}

/// Découpe une ligne (octets ISO-8859-1) en éléments ; les caractères
/// non ASCII ne sont admis que dans les chaînes et les commentaires.
fn lex(b: &[u8], line_no: usize, limit: usize) -> Result<Vec<Item>, FormatError> {
    let text = |s: usize, e: usize| String::from_utf8_lossy(&b[s..e]).into_owned();
    let mut items = Vec::new();
    let mut p = 0;
    let mut statement_start = true;
    // Étiquette ou numéro de ligne en tête.
    while p < b.len() && b[p] == b' ' {
        p += 1;
    }
    if p < b.len() && b[p].is_ascii_digit() {
        let s = p;
        while p < b.len() && b[p].is_ascii_digit() {
            p += 1;
        }
        items.push(Item::Label(text(s, p)));
    } else if p < b.len() && (b[p].is_ascii_alphabetic() || b[p] == b'_') {
        let s = p;
        let mut q = p;
        while q < b.len() && is_ident_char(b[q]) {
            q += 1;
        }
        if b.get(q) == Some(&b':') && find_keyword(&b[s..], limit).is_none_or(|(_, l)| l < q - s) {
            items.push(Item::Label(text(s, q).to_ascii_lowercase()));
            p = q + 1;
        }
    }
    while p < b.len() {
        let c = b[p];
        if c == b' ' {
            p += 1;
            continue;
        }
        if c == b'\'' && statement_start {
            items.push(Item::Rem(TK_QUOTE_REM, b[p + 1..].to_vec()));
            break;
        }
        if c == b'"' || c == b'\'' {
            let end = b[p + 1..]
                .iter()
                .position(|&x| x == c)
                .ok_or_else(|| parse_err(line_no, tr!("chaîne non terminée")))?;
            let token = if c == b'"' {
                TK_STRING
            } else {
                TK_STRING_QUOTE
            };
            items.push(Item::Str(token, b[p + 1..p + 1 + end].to_vec()));
            p += end + 2;
            statement_start = false;
            continue;
        }
        if c.is_ascii_digit() || (c == b'.' && b.get(p + 1).is_some_and(u8::is_ascii_digit)) {
            let s = p;
            while p < b.len() && b[p].is_ascii_digit() {
                p += 1;
            }
            let mut float = false;
            if b.get(p) == Some(&b'.') {
                float = true;
                p += 1;
                while p < b.len() && b[p].is_ascii_digit() {
                    p += 1;
                }
            }
            if matches!(b.get(p), Some(b'E' | b'e'))
                && (b.get(p + 1).is_some_and(u8::is_ascii_digit)
                    || (matches!(b.get(p + 1), Some(b'+' | b'-'))
                        && b.get(p + 2).is_some_and(u8::is_ascii_digit)))
            {
                float = true;
                p += 2;
                while p < b.len() && b[p].is_ascii_digit() {
                    p += 1;
                }
            }
            let t = text(s, p);
            let item = if float {
                let v: f64 = t
                    .parse()
                    .map_err(|_| parse_err(line_no, tr!("nombre « {t} » illisible")))?;
                Item::Number(TK_FLOAT, encode_float(v))
            } else {
                let v: u64 = t
                    .parse()
                    .map_err(|_| parse_err(line_no, tr!("nombre « {t} » illisible")))?;
                Item::Number(TK_INT, v as u32)
            };
            items.push(item);
            statement_start = false;
            continue;
        }
        if (c == b'$' && b.get(p + 1).is_some_and(u8::is_ascii_hexdigit))
            || (c == b'%' && matches!(b.get(p + 1), Some(b'0' | b'1')))
        {
            let (radix, token) = if c == b'$' { (16, TK_HEX) } else { (2, TK_BIN) };
            let s = p + 1;
            p = s;
            while p < b.len() && (b[p] as char).is_digit(radix) {
                p += 1;
            }
            let digits = text(s, p);
            let v = u32::from_str_radix(&digits, radix)
                .map_err(|_| parse_err(line_no, tr!("constante « {digits} » hors limites")))?;
            items.push(Item::Number(token, v));
            statement_start = false;
            continue;
        }
        if let Some((i, len)) = find_keyword(&b[p..], limit) {
            let code = kw(i).code;
            p += len;
            if code == TK_REM {
                items.push(Item::Rem(TK_REM, b[p..].to_vec()));
                break;
            }
            items.push(Item::Keyword(i));
            statement_start = matches!(code, TK_COLON | TK_THEN | TK_ELSE);
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let s = p;
            while p < b.len() && is_ident_char(b[p]) {
                p += 1;
            }
            let flags = match b.get(p) {
                Some(b'#') => {
                    p += 1;
                    1
                }
                Some(b'$') => {
                    p += 1;
                    2
                }
                _ => 0,
            };
            let name = text(s, p - usize::from(flags != 0)).to_ascii_lowercase();
            items.push(Item::Ident(name, flags));
            statement_start = false;
            continue;
        }
        return Err(parse_err(
            line_no,
            tr!("caractère « {} » inattendu", char::from(c)),
        ));
    }
    Ok(items)
}

/// Forme des paramètres d'un appel (`0` par paramètre, `,` ou `t` entre
/// eux), lue à partir de l'élément `from` : jusqu'à la fin de
/// l'instruction pour une instruction, entre parenthèses pour une
/// fonction.
fn call_shape(items: &[Item], from: usize, function: bool) -> String {
    let code = |i: &Item| match i {
        Item::Keyword(k) => Some(kw(*k).code),
        _ => None,
    };
    let mut shape = String::new();
    let mut depth = 0i32;
    let mut pending = false;
    let mut j = from;
    if function {
        if items.get(j).and_then(code) != Some(TK_OPEN) {
            return shape;
        }
        j += 1;
        depth = 1;
    }
    while let Some(item) = items.get(j) {
        let c = code(item);
        match c {
            Some(TK_OPEN | TK_OPEN_SQ) => depth += 1,
            Some(TK_CLOSE | TK_CLOSE_SQ) => {
                depth -= 1;
                if function && depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        let top = if function { depth == 1 } else { depth == 0 };
        if top && !function && matches!(c, Some(TK_COLON | TK_THEN | TK_ELSE)) {
            break;
        }
        if top && matches!(c, Some(TK_COMMA | TK_TO)) {
            shape.push('0');
            shape.push(if c == Some(TK_TO) { 't' } else { ',' });
            pending = false;
        } else {
            pending = true;
        }
        j += 1;
    }
    if pending || !shape.is_empty() {
        shape.push('0');
    }
    shape
}

/// Signature réduite à sa forme (types remplacés par `0`) : le genre est
/// omis, ainsi que le type de valeur d'une variable réservée (`V0`, `V2`).
fn sig_shape(sig: &str) -> String {
    let skip = if sig.starts_with('V') { 2 } else { 1 };
    sig.chars()
        .skip(skip)
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect()
}

/// Variante d'un mot-clé (entrée de tête `head`) qui convient à l'appel
/// commençant à l'élément `at`. Les variantes sont les entrées qui suivent
/// la tête avec un nom `$80`, et les autres entrées de même nom (`Set Dir`
/// a deux entrées de tête, `$17B6` et `$17C4`), parmi les `limit`
/// premières.
fn resolve(items: &[Item], at: usize, head: usize, statement_start: bool, limit: usize) -> usize {
    let name = kw(head).name.trim();
    let mut variants: Vec<usize> = Vec::new();
    let mut current = false;
    for (i, k) in all_keywords().iter().enumerate().take(limit) {
        current = if k.alternative {
            current
        } else {
            k.name.trim().eq_ignore_ascii_case(name)
        };
        if current {
            variants.push(i);
        }
    }
    if !variants.contains(&head) {
        variants = vec![head];
    }
    if variants.len() == 1 {
        return head;
    }
    let is_instruction = |i: usize| kw(i).signature.starts_with('I');
    let candidates: Vec<usize> = {
        let same: Vec<usize> = variants
            .iter()
            .copied()
            .filter(|&i| is_instruction(i) == statement_start)
            .collect();
        // Mot-clé sans variante instruction placé en tête : toutes.
        if same.is_empty() { variants } else { same }
    };
    // Forme fonction (parenthèses) hors tête d'instruction, ou si aucune
    // variante n'est une instruction (« Mid$(A$,2)=B$ », « Amreg(1,2)=3 »).
    let function = !statement_start || !candidates.iter().any(|&i| is_instruction(i));
    let shape = call_shape(items, at + 1, function);
    // « Add v,n » et « Add v,n,a To b » ont la même signature (I) dans la
    // table : la forme à bornes est la variante.
    if kw(head).code == TK_ADD {
        return if shape.contains('t') { head + 1 } else { head };
    }
    candidates
        .iter()
        .copied()
        .find(|&i| sig_shape(kw(i).signature) == shape)
        .unwrap_or(candidates[0])
}

/// État du tokeniseur sur l'ensemble du programme.
#[derive(Debug, Default)]
struct State {
    /// Nombre d'entrées de la table complète reconnues (version visée).
    limit: usize,
    /// Variables globales : (nom, drapeaux) → décalage.
    vars: HashMap<(String, u8), u16>,
    /// Noms de procédures (minuscules).
    procedures: Vec<String>,
}

fn push16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn push_name(out: &mut Vec<u8>, token: u16, field: u16, name: &str, flags: u8) {
    push16(out, token);
    push16(out, field);
    let n = name.len() + (name.len() & 1);
    out.push(n as u8);
    out.push(flags);
    out.extend_from_slice(name.as_bytes());
    if name.len() & 1 == 1 {
        out.push(0);
    }
}

fn push_text(out: &mut Vec<u8>, text: &[u8]) {
    out.extend_from_slice(text);
    if text.len() & 1 == 1 {
        out.push(0);
    }
}

/// Tokenise une ligne : retourne ses jetons (sans l'en-tête de deux
/// octets).
///
/// Comme l'éditeur d'AMOS, un appel de procédure est rangé en variable
/// (`$0006`, drapeaux nuls, champ nul) : la phase de test le convertit en
/// `$0012`. L'indentation n'est pas calculée ici : AMOS conserve celle de
/// la saisie (voir [`tokenize_program`]).
fn tokenize_line(text: &[u8], line_no: usize, st: &mut State) -> Result<Vec<u8>, FormatError> {
    let items = lex(text, line_no, st.limit)?;
    let mut out = Vec::new();
    let mut statement_start = true;
    let mut label_context = false;
    let mut after_procedure = false;
    for (n, item) in items.iter().enumerate() {
        match item {
            Item::Label(name) => {
                push_name(&mut out, TK_LABEL, 0, name, 0);
                continue;
            }
            Item::Keyword(head) => {
                let i = resolve(&items, n, *head, statement_start, st.limit);
                let code = kw(i).code;
                push16(&mut out, code);
                out.extend(std::iter::repeat_n(0, extra_len(code)));
                label_context = matches!(
                    code,
                    TK_GOTO | TK_GOSUB | TK_RESTORE | TK_RESUME_LABEL | TK_RESUME
                ) || (label_context && code == TK_COMMA);
                after_procedure = code == TK_PROCEDURE;
                statement_start = matches!(code, TK_COLON | TK_THEN | TK_ELSE);
                continue;
            }
            Item::Ident(name, flags) => {
                if after_procedure || (*flags == 0 && st.procedures.contains(name)) {
                    // Nom de procédure : forme de l'éditeur (drapeaux nuls ;
                    // la phase de test pose $80 et convertit les appels).
                    push_name(&mut out, TK_VAR, 0, name, *flags);
                } else if label_context && *flags == 0 {
                    push_name(&mut out, TK_LABEL_REF, 0, name, 0);
                } else {
                    // Tableau : nom suivi d'une parenthèse (drapeau $40).
                    let array = matches!(
                        items.get(n + 1),
                        Some(Item::Keyword(k)) if kw(*k).code == TK_OPEN
                    );
                    let flags = *flags | if array { 0x40 } else { 0 };
                    let next = (st.vars.len() * 6) as u16;
                    let off = *st.vars.entry((name.clone(), flags)).or_insert(next);
                    push_name(&mut out, TK_VAR, off, name, flags);
                }
            }
            Item::Number(token, v) => {
                // « Then 3250 » : numéro de ligne visé (étiquette).
                let after_then = n > 0
                    && matches!(items[n - 1], Item::Keyword(k)
                        if matches!(kw(k).code, TK_THEN | TK_ELSE));
                if after_then && *token == TK_INT {
                    push_name(&mut out, TK_LABEL_REF, 0, &v.to_string(), 0);
                } else {
                    push16(&mut out, *token);
                    out.extend_from_slice(&v.to_be_bytes());
                }
            }
            Item::Str(token, s) => {
                push16(&mut out, *token);
                push16(&mut out, s.len() as u16);
                push_text(&mut out, s);
            }
            Item::Rem(token, s) => {
                // AMOS complète un commentaire de longueur impaire par une
                // espace : aucun des 3 810 commentaires des disquettes
                // d'AMOS 1.2 n'a une longueur impaire, et un commentaire
                // impair suivi d'un octet nul fait planter AMOS 1.2 au
                // chargement (constaté sous FS-UAE, `sprite-verify amos`).
                let mut text = s.clone();
                if text.len() % 2 == 1 {
                    text.push(b' ');
                }
                if text.len() > 254 {
                    return Err(parse_err(
                        line_no,
                        tr!("commentaire de plus de 254 caractères"),
                    ));
                }
                push16(&mut out, *token);
                out.push(0);
                out.push(text.len() as u8);
                push_text(&mut out, &text);
            }
        }
        after_procedure = false;
        statement_start = false;
    }
    Ok(out)
}

/// Tokenise un programme AMOS (texte, une ligne AMOS par ligne) : retourne
/// le code source tokenisé (suite de lignes), tel qu'il suit l'en-tête
/// d'un fichier `.AMOS`. Les lignes vides sont ignorées pour AMOS 1.x et
/// conservées pour AMOS Professional, dont l'éditeur les enregistre
/// (ligne de deux mots : longueur 2, indentation, jeton nul ; les
/// programmes de ses disquettes en contiennent). Seuls les
/// mots-clés de `version` sont reconnus : avec [`Version::Creator`], un
/// mot-clé propre à AMOS Professional (`Else If`, `Dialog`…) est lu
/// comme un nom de variable ou de procédure, comme le ferait AMOS 1.2.
///
/// # Erreurs
/// Caractère inattendu (non ASCII hors des chaînes et commentaires, hors
/// de l'ISO-8859-1), chaîne non terminée, ligne de plus
/// de 255 caractères ou de plus de 255 mots tokenisés.
///
/// ```
/// use sprite_formats::basic::amos::Version;
/// use sprite_formats::basic::amos::tokenize::tokenize_program;
/// // « Cls 0 » : variante à un paramètre ($0BB8) puis l'entier 0.
/// let src = tokenize_program("Cls 0\n", Version::Creator).unwrap();
/// assert_eq!(src, [0x06, 0x01, 0x0B, 0xB8, 0x00, 0x3E, 0, 0, 0, 0, 0, 0]);
/// // « Else If » n'existe que dans AMOS Professional ($25A4, 2 octets
/// // calculés par la phase de test).
/// let pro = tokenize_program("Else If A\n", Version::Professional).unwrap();
/// assert_eq!(&pro[2..6], [0x25, 0xA4, 0x00, 0x00]);
/// ```
pub fn tokenize_program(text: &str, version: Version) -> Result<Vec<u8>, FormatError> {
    let mut st = State {
        limit: super::tokens::keywords(version).len(),
        ..State::default()
    };
    // Noms de procédures : déclarés par « Procedure NOM ».
    for line in text.lines() {
        let l = line.trim_start();
        let lb = l.as_bytes();
        if lb.len() > 10 && lb[..10].eq_ignore_ascii_case(b"procedure ") {
            let name: String = lb[10..]
                .iter()
                .copied()
                .skip_while(|&c| c == b' ')
                .take_while(|&c| is_ident_char(c))
                .map(|c| char::from(c.to_ascii_lowercase()))
                .collect();
            if !name.is_empty() {
                st.procedures.push(name);
            }
        }
    }
    let mut source = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() && version == Version::Creator {
            continue;
        }
        let bytes: Vec<u8> = line
            .chars()
            .map(|c| u8::try_from(u32::from(c)))
            .collect::<Result<_, _>>()
            .map_err(|_| parse_err(n + 1, tr!("caractère hors de l'ISO-8859-1 de l'Amiga")))?;
        if bytes.len() > MAX_LINE_CHARS {
            return Err(parse_err(
                n + 1,
                tr!(
                    "{} caractères (l'éditeur d'AMOS en admet {MAX_LINE_CHARS})",
                    bytes.len()
                ),
            ));
        }
        let tokens = tokenize_line(&bytes, n + 1, &mut st)?;
        // Indentation : espaces de tête + 1 (forme de l'éditeur et de
        // listamos, qui affiche `indentation − 1` espaces).
        let spaces = bytes.iter().take_while(|&&c| c == b' ').count();
        let indent = (spaces + 1).min(255) as u8;
        let words = (tokens.len() + 4) / 2;
        if words > 255 {
            return Err(parse_err(
                n + 1,
                tr!("ligne tokenisée de {words} mots (255 au plus) : la couper"),
            ));
        }
        source.push(words as u8);
        source.push(indent);
        source.extend_from_slice(&tokens);
        push16(&mut source, 0);
    }
    Ok(source)
}

/// Octets d'une ligne tokenisée avec les champs calculés par la phase de
/// test d'AMOS remis à zéro (décalages des variables, données des `For`,
/// `If`, `Do`, `Procedure`…) et les conversions faites par le test
/// ramenées à la forme de l'éditeur (appels de procédure `$0012` et
/// étiquettes visées `$0018` en variables `$0006`, drapeaux autres que
/// `#` et `$` des noms retirés : `$80` des procédures, `$40` des tableaux,
/// `$08` des fonctions `Def Fn`) : sert à comparer une ligne
/// retokenisée à l'original d'un programme testé. Avec `heads`, chaque
/// variante de mot-clé est de plus remplacée par la première entrée de
/// tête de même nom.
///
/// # Erreurs
/// Ligne tronquée.
pub fn mask_test_fields(line: &[u8], heads: bool) -> Result<Vec<u8>, FormatError> {
    let bad = || FormatError::Corrupt(tr!("AMOS : ligne tokenisée tronquée"));
    let mut out = line.to_vec();
    let mut p = 2;
    while p + 1 < line.len() {
        let token = be16(line, p).ok_or_else(bad)?;
        if token == 0 {
            break;
        }
        p += 2;
        if token <= TK_LABEL_REF {
            let n = usize::from(*line.get(p + 2).ok_or_else(bad)?);
            out[p] = 0;
            out[p + 1] = 0;
            if token == TK_PROC_CALL || token == TK_LABEL_REF {
                out[p - 2..p].copy_from_slice(&TK_VAR.to_be_bytes());
            }
            // $80 : nom de procédure, $40 : tableau, $08 : nom de `Def Fn`…
            // posés par la phase de test : l'éditeur n'écrit que 0, 1 ou 2
            // (routine TkV8 de `+Token.s` d'AMOS Professional).
            out[p + 3] &= 0x03;
            p += 4 + n + (n & 1);
        } else if matches!(token, TK_BIN | TK_HEX | TK_INT | TK_FLOAT) {
            p += 4;
        } else if token == TK_STRING || token == TK_STRING_QUOTE {
            let n = usize::from(be16(line, p).ok_or_else(bad)?);
            p += 2 + n + (n & 1);
        } else if token == TK_DOUBLE || token == TK_EXTENSION {
            p += if token == TK_DOUBLE { 8 } else { 4 };
        } else if token == TK_REM || token == TK_QUOTE_REM {
            let n = usize::from(*line.get(p + 1).ok_or_else(bad)?);
            p += 2 + n + (n & 1);
        } else {
            if heads && let Some(i) = all_keywords().iter().position(|k| k.code == token) {
                let name = kw(i).name.trim();
                let head = all_keywords()
                    .iter()
                    .position(|k| !k.alternative && k.name.trim().eq_ignore_ascii_case(name))
                    .unwrap_or(i);
                out[p - 2..p].copy_from_slice(&kw(head).code.to_be_bytes());
            }
            let n = extra_len(token);
            for b in out.iter_mut().skip(p).take(n) {
                *b = 0;
            }
            p += n;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basic::amos::tokens::KEYWORDS;

    fn line(text: &str) -> Vec<u8> {
        tokenize_program(text, Version::Creator).unwrap()
    }

    #[test]
    fn keyword_table_is_sorted_and_unique() {
        let codes: Vec<i16> = KEYWORDS.iter().map(|k| k.code as i16).collect();
        assert!(codes.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(KEYWORDS.len(), 664);
        assert_eq!(keyword(0x1A94).unwrap().name, "sprite");
        assert_eq!(keyword(0x1B9E).unwrap().name, "bob");
        assert_eq!(keyword(0x09EA).unwrap().name, "screen open");
    }

    /// Vecteurs relevés dans les programmes de la disquette « AMOS
    /// Program » (`Hithere.AMOS`, `Example11_02.AMOS`), champs de la
    /// phase de test remis à zéro.
    #[test]
    fn vectors_from_real_programs() {
        // Hithere.AMOS, ligne 2 : « Cls 0 : Rem Clear the screen with colour zero  ».
        let mut want = vec![0x1B, 0x01, 0x0B, 0xB8, 0x00, 0x3E, 0, 0, 0, 0, 0x00, 0x54];
        want.extend([0x06, 0x4A, 0x00, 0x24]);
        want.extend(b" Clear the screen with colour zero  ");
        want.extend([0, 0]);
        assert_eq!(
            line("Cls 0 : Rem Clear the screen with colour zero  \n"),
            want
        );
        // Commentaire pair (espace après Rem comprise) : pas de bourrage.
        assert_eq!(
            line("Rem abc\n"),
            vec![
                0x06, 0x01, 0x06, 0x4A, 0x00, 0x04, b' ', b'a', b'b', b'c', 0, 0
            ]
        );
        // Commentaire impair : complété par une espace, comme dans AMOS.
        assert_eq!(
            line("Rem ab\n"),
            vec![
                0x06, 0x01, 0x06, 0x4A, 0x00, 0x04, b' ', b'a', b'b', b' ', 0, 0
            ]
        );
        // Example11_02.AMOS : « If Mouse Key Then Hide » (champ du If à 0).
        assert_eq!(
            line("If Mouse Key Then Hide\n"),
            [
                0x07, 0x01, 0x02, 0xBE, 0, 0, 0x1E, 0x32, 0x02, 0xC6, 0x1D, 0xE0, 0, 0
            ]
        );
        // « Next SX » : variable de deux lettres, sans octet nul.
        assert_eq!(
            line("Next SX\n"),
            [
                0x07, 0x01, 0x02, 0x46, 0x00, 0x06, 0, 0, 0x02, 0x00, b's', b'x', 0, 0
            ]
        );
        // Hithere.AMOS : « Text X,Y,"Hi there!" » (chaîne impaire).
        let src = line("Text X,Y,\"Hi there!\"\n");
        assert_eq!(&src[2..4], &[0x0F, 0x4A]);
        assert_eq!(
            &src[src.len() - 16..],
            &[
                0x00, 0x26, 0x00, 0x09, b'H', b'i', b' ', b't', b'h', b'e', b'r', b'e', b'!', 0, 0,
                0
            ]
        );
        // Variables : décalages 0 puis 6 dans l'ordre d'apparition.
        let src = line("X=1 : Y=X\n");
        assert_eq!(&src[2..10], &[0x00, 0x06, 0x00, 0x00, 0x02, 0x00, b'x', 0]);
        assert_eq!(&src[20..28], &[0x00, 0x06, 0x00, 0x06, 0x02, 0x00, b'y', 0]);
    }

    #[test]
    fn variants_follow_the_parameters() {
        let code = |s: &str| u16::from_be_bytes([line(s)[2], line(s)[3]]);
        assert_eq!(code("Cls\n"), 0x0BAE);
        assert_eq!(code("Cls 0\n"), 0x0BB8);
        assert_eq!(code("Cls 0,0,0 To 10,10\n"), 0x0BC0);
        assert_eq!(code("Get Sprite Palette\n"), 0x1BAE);
        assert_eq!(code("Get Sprite Palette $FFFE0000\n"), 0x1BC8);
        assert_eq!(code("Colour 1,$F00\n"), 0x0D1C);
        // X Hard(x) : fonction à un paramètre ; X Hard(s,x) : deux.
        let src = line("A=X Hard(16)+X Hard(0,16)\n");
        assert!(src.windows(2).any(|w| w == [0x0B, 0xEE]));
        assert!(src.windows(2).any(|w| w == [0x0B, 0xFC]));
        // Fonction Colour(n) en expression.
        let src = line("C=Colour(1)\n");
        assert!(src.windows(2).any(|w| w == [0x0D, 0x2C]));
    }

    #[test]
    fn listing_roundtrip_and_indentation() {
        let text = "Rem Essai\nScreen Open 0,320,256,4,Lowres\nCurs Off : Flash Off : Hide \n\
                    Do \n   For I=1 To 2\n      Sprite 0,X Hard(16),Y Hard(16),I : Wait 5\n   \
                    Next I\nLoop \n";
        let src = tokenize_program(text, Version::Creator).unwrap();
        assert_eq!(list_source(&src).unwrap(), text);
        // Indentation : 1 au niveau 0, 4 dans Do, 7 dans For.
        let lines = split_lines(&src).unwrap();
        let indents: Vec<u8> = lines.iter().map(|l| l[1]).collect();
        assert_eq!(indents, [1, 1, 1, 1, 4, 7, 4, 1]);
    }

    #[test]
    fn procedures_labels_and_floats() {
        let text = "MAKE\nGoto FIN\nFIN:\nProcedure MAKE\n   A#=0.5\nEnd Proc\n";
        let src = tokenize_program(text, Version::Creator).unwrap();
        let lines = split_lines(&src).unwrap();
        // Appel de procédure : forme de l'éditeur ($0006, drapeaux nuls).
        assert_eq!(&lines[0][2..4], &[0x00, 0x06]);
        assert_eq!(lines[0][7], 0x00);
        assert_eq!(&lines[1][4..6], &[0x00, 0x18]);
        assert_eq!(&lines[2][2..4], &[0x00, 0x0C]);
        assert_eq!(&lines[3][2..12], &[0x03, 0x76, 0, 0, 0, 0, 0, 0, 0, 0]);
        // Nom de la procédure : variable, drapeaux nuls (forme de l'éditeur).
        assert_eq!(&lines[3][12..18], &[0x00, 0x06, 0, 0, 4, 0]);
        assert_eq!(
            list_source(&src).unwrap(),
            "MAKE\nGoto FIN\nFIN:\nProcedure MAKE\n   A#=0.5\nEnd Proc\n"
        );
        assert_eq!(format_float(decode_float(encode_float(0.5))), "0.5");
        assert_eq!(format_float(1e7), "1E+07");
        assert_eq!(format_float(123.0), "123.0");
    }

    #[test]
    fn refusals() {
        assert!(tokenize_program("Print \"abc\n", Version::Creator).is_err());
        assert!(tokenize_program("Print \"€\"\n", Version::Creator).is_err());
        assert!(tokenize_program("Print é\n", Version::Creator).is_err());
        let long = format!("Rem {}\n", "x".repeat(300));
        assert!(tokenize_program(&long, Version::Creator).is_err());
        assert!(list_source(&[5, 1, 0, 0]).is_err());
    }

    /// Table d'AMOS Professional : préfixe d'AMOS 1.2 puis 117 mots-clés
    /// triés ; tokenisation selon la version visée.
    #[test]
    fn professional_keywords() {
        use crate::basic::amos::tokens::{PRO_KEYWORDS, all_keywords, keywords};
        let codes: Vec<i16> = all_keywords().iter().map(|k| k.code as i16).collect();
        assert!(codes.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(PRO_KEYWORDS.len(), 117);
        assert_eq!(keywords(Version::Creator).len(), 664);
        assert_eq!(keywords(Version::Professional).len(), 781);
        assert_eq!(keyword(0x2516).unwrap().name, "ntsc");
        // « Ntsc » : mot-clé d'AMOS Professional, variable pour AMOS 1.2.
        let pro = tokenize_program("A=Ntsc\n", Version::Professional).unwrap();
        assert_eq!(&pro[10..14], [0xFF, 0xA2, 0x25, 0x16]);
        let old = tokenize_program("A=Ntsc\n", Version::Creator).unwrap();
        assert_eq!(&old[10..14], [0xFF, 0xA2, 0x00, 0x06]);
        // Variantes d'un mot-clé d'AMOS Professional (Frame Load a To b[,c]).
        let pro = tokenize_program("X=Frame Load(1 To 2,3)\n", Version::Professional).unwrap();
        assert_eq!(&pro[12..14], [0x25, 0xE0]);
        assert_eq!(list_source(&pro).unwrap(), "X=Frame Load(1 To 2,3)\n");
        // Lignes vides : conservées pour AMOS Professional seulement.
        let text = "Cls\n\n   \nCls\n";
        let pro = tokenize_program(text, Version::Professional).unwrap();
        let lines = split_lines(&pro).unwrap();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[1], [2, 1, 0, 0]);
        assert_eq!(lines[2], [2, 4, 0, 0]);
        assert_eq!(
            split_lines(&tokenize_program(text, Version::Creator).unwrap())
                .unwrap()
                .len(),
            2
        );
    }

    /// `Set Dir` a deux entrées de tête ($17B6 « n », $17C4 « n,filtre$ ») :
    /// le nombre de paramètres choisit l'entrée ; `mask_test_fields` les
    /// confond avec `heads`, et retire les drapeaux posés par le test.
    #[test]
    fn same_name_heads_and_test_flags() {
        let one = tokenize_program("Set Dir 30\n", Version::Creator).unwrap();
        let two = tokenize_program("Set Dir 30,\"*\"\n", Version::Creator).unwrap();
        assert_eq!(&one[2..4], [0x17, 0xB6]);
        assert_eq!(&two[2..4], [0x17, 0xC4]);
        let mut a = two.clone();
        a[2..4].copy_from_slice(&[0x17, 0xB6]);
        assert_eq!(
            mask_test_fields(&a, true).unwrap(),
            mask_test_fields(&two, true).unwrap()
        );
        // « Dim A(3) » : drapeau $40 (tableau) du tokeniseur, absent de la
        // forme de l'éditeur ; confondus par mask_test_fields.
        let dim = tokenize_program("Dim A(3)\n", Version::Creator).unwrap();
        assert_eq!(dim[9], 0x40);
        let mut editor = dim.clone();
        editor[9] = 0;
        assert_eq!(
            mask_test_fields(&dim, false).unwrap(),
            mask_test_fields(&editor, false).unwrap()
        );
    }

    /// Octet de longueur nul : fin du programme ; procédure compilée
    /// (drapeau $10) : corps sauté jusqu'à `End Proc`.
    #[test]
    fn end_marker_and_compiled_procedure() {
        let mut src = tokenize_program("Cls\n", Version::Creator).unwrap();
        src.extend_from_slice(&[0, 0, 0, 0]);
        assert_eq!(split_lines(&src).unwrap().len(), 1);
        assert_eq!(list_source(&src).unwrap(), "Cls \n");
        // Procedure P (compilée, 6 octets de code) / code / End Proc.
        let mut prog = tokenize_program("Procedure P\n", Version::Creator).unwrap();
        let body = [0x4E, 0x75, 0x4E, 0x71, 0x4E, 0x71];
        let to_end = (prog.len() - 8 + body.len()) as u32;
        prog[4..8].copy_from_slice(&to_end.to_be_bytes());
        prog[10] = 0xD0;
        prog.extend_from_slice(&body);
        prog.extend(tokenize_program("End Proc\nCls\n", Version::Creator).unwrap());
        let lines = split_lines(&prog).unwrap();
        assert_eq!(lines.len(), 3);
        assert_eq!(&lines[1][2..4], [0x03, 0x90]);
        let listed = list_source(&prog).unwrap();
        let listed: Vec<&str> = listed.lines().map(str::trim_end).collect();
        assert_eq!(listed, ["Procedure P", "End Proc", "Cls"]);
        prog[4..8].copy_from_slice(&0x1000u32.to_be_bytes());
        assert!(split_lines(&prog).is_err());
    }
}
