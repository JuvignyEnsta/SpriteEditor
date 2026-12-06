//! Tokeniseur et lecteur (listing) des programmes **STOS Basic** (`.BAS`,
//! accessoires `.ACB`), et fichier programme avec ses banques.
//!
//! Écrit d'après les routines `tokenise`, `detok`, `valprg`, `save` et
//! `load` des sources de STOS 2.06 (`BASIC.S`, `[stos-source]`) : le
//! tokeniseur reproduit l'éditeur de STOS **à l'identique**, y compris ses
//! particularités, pour que le programme exporté soit celui que STOS
//! obtiendrait en tapant le listing. `sprite-verify stos-tokens` relit,
//! retokenise et compare toutes les lignes des programmes des disquettes
//! de l'utilisateur (ADR-067).
//!
//! ## Ligne
//!
//! Mot gros-boutiste de **longueur de la ligne en octets** (en-tête compris,
//! toujours paire : un octet nul complète une longueur impaire), mot du
//! **numéro de ligne** (1–65535), jetons, octet nul final.
//!
//! ## Jetons
//!
//! - Mots-clés : un octet `$80`–`$F9`, ou `$A0`/`$B8` suivi d'un second
//!   octet ([`super::tokens`]) ; mots-clés d'extension : `$A8`
//!   (instruction, jeton pair) ou `$C0` (fonction, jeton impair), numéro de
//!   l'extension (0 = `.EXA` … 25 = `.EXZ`), jeton.
//! - Les jetons de branchement `$98`–`$9F` (`goto`, `gosub`, `then`,
//!   `else`, `restore`, `for`, `while`, `repeat`) sont suivis, après un
//!   octet nul éventuel qui ramène à une adresse paire, d'un mot long
//!   **nul** que l'interpréteur remplit à l'exécution.
//! - `$FA` variable : alignement pair, mot long dont l'octet de poids fort
//!   vaut la longueur du nom (suffixe compris), plus `$80` pour une chaîne
//!   (`$`), `$40` pour un flottant (`#`), `$20` pour un tableau (nom suivi
//!   de `(`) ; les trois autres octets sont remplis à l'exécution (nuls dans
//!   une ligne neuve). Suivent le nom **en majuscules** et son suffixe.
//! - `$FE` entier décimal, `$FD` hexadécimal (`$…`), `$FB` binaire
//!   (`%…`) : alignement pair, valeur sur 32 bits.
//! - `$FC` chaîne : alignement pair, longueur sur 32 bits, caractères.
//! - `$FF` flottant (8 octets) : **non produit** ([`TokenizeError::Float`]).
//! - `rem` (`$8A`) : le reste de la ligne tel quel.
//! - Tout autre caractère est recopié (lettres en majuscules).
//!
//! ## Particularités de la saisie de STOS
//!
//! - Un mot-clé est reconnu **où qu'il soit**, espaces ignorés des deux
//!   côtés, en prenant la **première** entrée de la table qui correspond :
//!   une variable ne peut pas commencer par un mot-clé (`TOTAL` = `to`
//!   puis `TAL`).
//! - Pendant un nom de variable, seule la table réduite `minitok` est
//!   explorée (`to`, `step`, `then`, `else`, `xor`, `or`, `and`, `goto`,
//!   `gosub`, opérateurs, `mod`, `as`) : `COLOR` = variable `COL` puis
//!   `or`. Les espaces sont ignorés : `A B` = `AB`.
//! - Un nombre décimal, hexadécimal ou binaire saute les espaces : `10 20`
//!   = `1020`, `$FF and` = `$FFA` puis `nd`.
//!
//! Le générateur de programmes ([`super::program`]) n'écrit que des noms
//! et des constantes sûrs ; ses tests vérifient que chaque ligne se relit
//! ([`list_line`]) à l'identique.
//!
//! ## Fichier `.BAS`
//!
//! `Lionpoulos` (10 octets), mot long **LPRG** (longueur du source plus
//! celles des banques), 16 mots longs : longueur du source (terminateur
//! compris), puis pour les banques 1 à 15 un octet de type (`$81` =
//! données conservées avec le programme, `$82` écran de données, `$83`
//! programme, `$84` jeu de caractères ; bit 7 = banque enregistrée avec le
//! programme) et 24 bits de longueur ; le source (lignes puis mot nul), puis
//! les banques présentes dans l'ordre de leur numéro (routines `save`,
//! `chaine`, `reserve`).

use super::tokens::{KEYWORDS, Keyword, MINI_KEYWORDS};
use crate::error::FormatError;
use sprite_i18n::tr;

/// Signature d'un programme STOS.
pub const PROGRAM_MAGIC: &[u8; 10] = b"Lionpoulos";

/// Taille du tampon de tokenisation de STOS (`buftok`, 736 octets) : une
/// ligne tokenisée plus longue provoque l'erreur « Line too long ».
pub const MAX_TOKENIZED: usize = 736;

/// Erreur de tokenisation d'une ligne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenizeError {
    /// Pas de numéro de ligne, ou numéro hors de 1–65535.
    LineNumber,
    /// Constante flottante (non produite par ce tokeniseur).
    Float,
    /// Variable de fonction utilisateur (`fn`), non produite.
    FnVariable,
    /// Ligne tokenisée de plus de [`MAX_TOKENIZED`] octets.
    TooLong,
    /// Ligne tokenisée mal formée (listing).
    Malformed,
}

impl TokenizeError {
    /// Message dans la langue courante.
    pub fn message(&self) -> String {
        match self {
            Self::LineNumber => tr!("numéro de ligne absent ou hors de 1 à 65535"),
            Self::Float => tr!("constante flottante (non prise en charge)"),
            Self::FnVariable => tr!("variable de fonction utilisateur (fn, non prise en charge)"),
            Self::TooLong => tr!("ligne tokenisée de plus de 736 octets (Line too long)"),
            Self::Malformed => tr!("ligne tokenisée mal formée"),
        }
    }
}

/// Mot-clé d'une extension (`.EXA` … `.EXZ`) : nom et jeton (pair :
/// instruction, impair : fonction).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtKeyword {
    /// Nom (minuscules).
    pub name: String,
    /// Jeton.
    pub token: u8,
}

/// Extensions chargées, explorées après le noyau dans l'ordre de leur
/// numéro (0 = `.EXA` … 25 = `.EXZ`). Vide pour les programmes exportés.
#[derive(Debug, Clone, Default)]
pub struct Extensions {
    /// Numéro et table de chaque extension.
    pub tables: Vec<(u8, Vec<ExtKeyword>)>,
}

/// Octets d'un jeton de mot-clé.
fn code_bytes(code: u16) -> Vec<u8> {
    if code > 0xFF {
        code.to_be_bytes().to_vec()
    } else {
        vec![code as u8]
    }
}

/// Routine `sstok` : position après le nom s'il correspond à `s[pos..]`
/// (espaces ignorés des deux côtés, majuscules ramenées en minuscules,
/// octets ≥ `$80` lus comme `.`).
fn match_name(name: &str, s: &[u8], pos: usize) -> Option<usize> {
    let mut p = pos;
    for ch in name.bytes().filter(|&c| c != b' ') {
        let c = loop {
            let c = *s.get(p)?;
            p += 1;
            let c = if c >= 0x80 { b'.' } else { c };
            if c != b' ' {
                break c;
            }
        };
        if c.to_ascii_lowercase() != ch {
            return None;
        }
    }
    Some(p)
}

/// Premier mot-clé de la table qui correspond à `s[pos..]`.
fn search(table: &[Keyword], s: &[u8], pos: usize) -> Option<(u16, usize)> {
    table
        .iter()
        .find_map(|k| match_name(k.name, s, pos).map(|p| (k.code, p)))
}

/// Routine `pokepair` : octet nul si la position est impaire, puis le mot
/// long.
fn poke_pair(out: &mut Vec<u8>, v: u32) {
    if out.len() % 2 == 1 {
        out.push(0);
    }
    out.extend_from_slice(&v.to_be_bytes());
}

/// Routines `declong`, `hexalong`, `binlong` : chiffres de la base, espaces
/// sautés ; fin sur le premier autre caractère. `None` sans chiffre ou en
/// cas de dépassement (31 bits en décimal, 32 sinon).
fn read_number(s: &[u8], mut p: usize, base: u32) -> Option<(u32, usize)> {
    let mut v: u64 = 0;
    let mut digits = 0;
    loop {
        while s.get(p) == Some(&b' ') {
            p += 1;
        }
        let Some(&c) = s.get(p) else { break };
        let c = if c >= b'a' { c - 32 } else { c };
        let mut d = u32::from(c.wrapping_sub(b'0'));
        if base == 16 {
            if d >= 10 {
                if d < 17 {
                    break;
                }
                d -= 7;
                if d >= 16 {
                    break;
                }
            }
        } else if d >= base {
            break;
        }
        v = v * u64::from(base) + u64::from(d);
        digits += 1;
        p += 1;
        if v >= if base == 10 { 1 << 31 } else { 1 << 32 } {
            return None;
        }
    }
    (digits > 0).then_some((v as u32, p))
}

/// Routine `valprg` : constante à `pos` → (jeton, valeur, fin).
fn constant(s: &[u8], pos: usize) -> Result<Option<(u8, u32, usize)>, TokenizeError> {
    let mut p = pos;
    while s.get(p) == Some(&b' ') {
        p += 1;
    }
    let Some(&c) = s.get(p) else { return Ok(None) };
    match c {
        b'$' => return Ok(read_number(s, p + 1, 16).map(|(v, e)| (0xFD, v, e))),
        b'%' => return Ok(read_number(s, p + 1, 2).map(|(v, e)| (0xFB, v, e))),
        b'.' | b'0'..=b'9' => {}
        _ => return Ok(None),
    }
    // Flottant : un point, ou un exposant suivi d'un signe ou d'un chiffre.
    let mut a = p;
    let mut float = false;
    while let Some(&ch) = s.get(a) {
        a += 1;
        match ch {
            b' ' | b'0'..=b'9' => {}
            b'.' => {
                float = true;
                break;
            }
            b'e' | b'E' => {
                while s.get(a) == Some(&b' ') {
                    a += 1;
                }
                float = matches!(s.get(a), Some(b'+' | b'-' | b'0'..=b'9'));
                break;
            }
            _ => break,
        }
    }
    if float {
        return Err(TokenizeError::Float);
    }
    Ok(read_number(s, p, 10).map(|(v, e)| (0xFE, v, e)))
}

/// État de la tokenisation d'une ligne (drapeaux de la routine
/// `tokenise`).
struct Line<'a> {
    s: &'a [u8],
    p: usize,
    out: Vec<u8>,
    /// Drapeau `fn` : la prochaine variable est celle d'une fonction.
    fn_flag: bool,
    /// Variable en cours : position de son octet de drapeaux, longueur.
    var: Option<(usize, u8)>,
}

impl Line<'_> {
    /// Ferme la variable en cours (routine `tikd`) ; `c` est le caractère
    /// qui la termine, non consommé (`None` : mot-clé ou fin de ligne).
    fn close_var(&mut self, c: Option<u8>) -> Result<(), TokenizeError> {
        let Some((flag, len)) = self.var.take() else {
            return Ok(());
        };
        if self.fn_flag {
            return Err(TokenizeError::FnVariable);
        }
        let mut d3 = len;
        match c {
            Some(b'(') => d3 |= 0x20,
            Some(c @ (b'#' | b'$')) => {
                d3 = (d3 | if c == b'#' { 0x40 } else { 0x80 }) + 1;
                self.p += 1;
                self.out.push(c);
                if self.s.get(self.p) == Some(&b'(') {
                    d3 |= 0x20;
                }
            }
            _ => {}
        }
        self.out[flag] = d3;
        Ok(())
    }
}

/// Tokenise une ligne `numéro texte` comme l'éditeur de STOS (voir la
/// documentation du module).
///
/// ```
/// use sprite_formats::basic::stos::tokenize::{Extensions, list_line, tokenize_line};
/// let l = tokenize_line(b"10 sprite 1,X,100,1", &Extensions::default()).unwrap();
/// assert_eq!(&l[..5], &[0x00, 0x20, 0x00, 0x0A, 0xA4]);
/// assert_eq!(list_line(&l, &Extensions::default()).unwrap(), b"10 sprite 1,X,100,1");
/// ```
///
/// # Erreurs
/// [`TokenizeError`].
pub fn tokenize_line(text: &[u8], ext: &Extensions) -> Result<Vec<u8>, TokenizeError> {
    let mut p = 0;
    while text.get(p) == Some(&b' ') {
        p += 1;
    }
    let (num, e) = read_number(text, p, 10).ok_or(TokenizeError::LineNumber)?;
    if num == 0 || num > 65535 {
        return Err(TokenizeError::LineNumber);
    }
    let mut out = vec![0, 0];
    out.extend_from_slice(&(num as u16).to_be_bytes());
    let mut l = Line {
        s: text,
        p: e,
        out,
        fn_flag: false,
        var: None,
    };
    // Chaîne ouverte : position de ses caractères, longueur.
    let mut string: Option<(usize, u32)> = None;
    let mut rem = false;
    loop {
        if l.out.len() >= MAX_TOKENIZED {
            return Err(TokenizeError::TooLong);
        }
        let Some(&c) = l.s.get(l.p) else {
            l.close_var(None)?;
            if let Some((start, len)) = string {
                l.out[start - 4..start].copy_from_slice(&len.to_be_bytes());
            }
            break;
        };
        l.p += 1;
        if rem {
            l.out.push(c);
            continue;
        }
        if c == b'"' {
            match string.take() {
                Some((start, len)) => {
                    l.out[start - 4..start].copy_from_slice(&len.to_be_bytes());
                }
                None => {
                    l.fn_flag = false;
                    l.out.push(0xFC);
                    poke_pair(&mut l.out, 0);
                    string = Some((l.out.len(), 0));
                }
            }
            continue;
        }
        if let Some((_, len)) = &mut string {
            *len += 1;
            l.out.push(c);
            continue;
        }
        if c == b' ' {
            continue;
        }
        let table = if l.var.is_some() {
            MINI_KEYWORDS
        } else {
            KEYWORDS
        };
        if let Some((code, np)) = search(table, l.s, l.p - 1) {
            l.out.extend(code_bytes(code));
            l.p = np;
            let first = if code > 0xFF {
                (code >> 8) as u8
            } else {
                code as u8
            };
            rem |= first == 0x8A;
            if (0x98..0xA0).contains(&first) {
                poke_pair(&mut l.out, 0);
            }
            if l.var.is_some() {
                l.close_var(None)?;
            } else {
                l.fn_flag = code == 0xC9;
            }
            continue;
        }
        if l.var.is_none() {
            let found = ext.tables.iter().find_map(|(n, list)| {
                list.iter()
                    .find_map(|k| match_name(&k.name, l.s, l.p - 1).map(|np| (*n, k.token, np)))
            });
            if let Some((n, token, np)) = found {
                l.out
                    .extend([if token % 2 == 0 { 0xA8 } else { 0xC0 }, n, token]);
                l.p = np;
                l.fn_flag = false;
                continue;
            }
        }
        let u = c.to_ascii_uppercase();
        if let Some((flag, len)) = l.var {
            if u == b'_' || u.is_ascii_uppercase() || u.is_ascii_digit() {
                // 29 caractères au plus ; au trentième, STOS ferme la
                // variable et en commence une autre.
                if len + 1 < 0x1E {
                    l.var = Some((flag, len + 1));
                    l.out.push(u);
                    continue;
                }
                l.var = Some((flag, len + 1));
            }
            l.p -= 1;
            let next = l.s.get(l.p).copied();
            l.close_var(next)?;
            continue;
        }
        if u.is_ascii_uppercase() {
            l.out.push(0xFA);
            poke_pair(&mut l.out, 0);
            l.var = Some((l.out.len() - 4, 1));
            l.out.push(u);
            continue;
        }
        l.fn_flag = false;
        if let Some((token, v, np)) = constant(l.s, l.p - 1)? {
            l.out.push(token);
            poke_pair(&mut l.out, v);
            l.p = np;
            continue;
        }
        l.out.push(u);
    }
    let mut out = l.out;
    out.push(0);
    if out.len() % 2 == 1 {
        out.push(0);
    }
    let len = out.len() as u16;
    out[0..2].copy_from_slice(&len.to_be_bytes());
    Ok(out)
}

/// Nom d'un mot-clé du noyau (première entrée de ce jeton).
fn keyword_name(code: u16) -> Option<&'static str> {
    KEYWORDS.iter().find(|k| k.code == code).map(|k| k.name)
}

/// Liste une ligne tokenisée comme la routine `detok` de STOS (octets du
/// jeu de caractères de l'Atari ; espaces de fin retirés) : mots-clés en
/// minuscules, variables en majuscules, ` : ` entre les instructions.
///
/// # Erreurs
/// [`TokenizeError::Malformed`] (ligne tronquée, jeton inconnu),
/// [`TokenizeError::Float`] (constante flottante, non listée).
pub fn list_line(line: &[u8], ext: &Extensions) -> Result<Vec<u8>, TokenizeError> {
    let bad = TokenizeError::Malformed;
    if line.len() < 5 {
        return Err(bad);
    }
    let end = usize::from(u16::from_be_bytes([line[0], line[1]])).min(line.len());
    let num = u16::from_be_bytes([line[2], line[3]]);
    let mut out = format!("{num} ").into_bytes();
    // Dernier élément écrit : 0 = caractère, $FF = début ou `:`, sinon
    // jeton (règles d'espacement de `detok`).
    let mut d1: u8 = 0xFF;
    let mut rem = false;
    let mut i = 4;
    let long = |i: usize| {
        line.get(i..i + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or(TokenizeError::Malformed)
    };
    while i < end {
        let c = line[i];
        i += 1;
        if rem || c < 0x80 {
            if c == 0 {
                break;
            }
            if rem {
                out.push(c);
            } else if c == b':' {
                out.extend_from_slice(b" : ");
                d1 = 0xFF;
            } else {
                if d1 != 0 && d1 < 0xB0 {
                    out.push(b' ');
                }
                out.push(c);
                d1 = 0;
            }
            continue;
        }
        if c >= 0xFA || (0x98..0xA0).contains(&c) {
            if i % 2 == 1 {
                i += 1;
            }
            if c >= 0xA0 {
                if d1 != 0 && d1 < 0xEA {
                    out.push(b' ');
                }
                let v = long(i)?;
                i += 4;
                match c {
                    0xFA => {}
                    0xFD => out.extend(format!("${v:X}").bytes()),
                    0xFE => out.extend((v as i32).to_string().bytes()),
                    0xFB => out.extend(format!("%{v:b}").bytes()),
                    0xFC => {
                        let text = line.get(i..i + v as usize).ok_or(bad)?;
                        out.push(b'"');
                        out.extend_from_slice(text);
                        out.push(b'"');
                        i += v as usize;
                    }
                    _ => return Err(TokenizeError::Float),
                }
                d1 = 0;
                continue;
            }
            i += 4;
        }
        if !(d1 >= 0xEA || c >= 0xEA) && (c < 0xB8 || d1 != 0) {
            out.push(b' ');
        }
        rem = c == 0x8A;
        d1 = c;
        let name: String = match c {
            0xA0 | 0xB8 => {
                let code = u16::from(c) << 8 | u16::from(*line.get(i).ok_or(bad)?);
                i += 1;
                keyword_name(code).ok_or(bad)?.into()
            }
            0xA8 | 0xC0 => {
                let (n, t) = (*line.get(i).ok_or(bad)?, *line.get(i + 1).ok_or(bad)?);
                i += 2;
                ext.tables
                    .iter()
                    .find(|(m, _)| *m == n)
                    .and_then(|(_, l)| l.iter().find(|k| k.token == t))
                    .map(|k| k.name.clone())
                    .unwrap_or_else(|| format!("extension #{}", char::from(b'A' + n % 26)))
            }
            _ => keyword_name(u16::from(c)).ok_or(bad)?.into(),
        };
        out.extend(name.bytes());
    }
    while out.last() == Some(&b' ') {
        out.pop();
    }
    Ok(out)
}

/// Remet à zéro les champs qu'écrit l'interpréteur à l'exécution (adresses
/// des branchements, des variables), pour comparer une ligne d'un programme
/// déjà lancé à une ligne neuve.
pub fn mask_runtime(line: &[u8]) -> Vec<u8> {
    let mut b = line.to_vec();
    let mut i = 4;
    let mut rem = false;
    while i < b.len() {
        let c = b[i];
        i += 1;
        if rem || c < 0x80 {
            if c == 0 && !rem {
                break;
            }
            continue;
        }
        match c {
            0x8A => rem = true,
            0xA0 | 0xB8 => i += 1,
            0xA8 | 0xC0 => i += 2,
            _ if c >= 0xFA || (0x98..0xA0).contains(&c) => {
                if i % 2 == 1 {
                    i += 1;
                }
                if i + 4 > b.len() {
                    break;
                }
                match c {
                    0x98..=0x9F => b[i..i + 4].fill(0),
                    0xFA => b[i + 1..i + 4].fill(0),
                    0xFC => {
                        i += u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
                    }
                    0xFF => i += 4,
                    _ => {}
                }
                i += 4;
            }
            _ => {}
        }
    }
    b
}

/// Tokenise un programme texte (une ligne numérotée par ligne, fins `\n`).
///
/// # Erreurs
/// Ligne refusée par [`tokenize_line`] ou numéros non croissants.
pub fn tokenize_program(text: &str) -> Result<Vec<Vec<u8>>, FormatError> {
    let mut lines = Vec::new();
    let mut last = 0u16;
    for (k, t) in text.lines().enumerate() {
        let l = tokenize_line(t.as_bytes(), &Extensions::default()).map_err(|e| {
            FormatError::Unsupported(tr!("ligne {} du programme STOS : {}", k + 1, e.message()))
        })?;
        let num = u16::from_be_bytes([l[2], l[3]]);
        if num <= last {
            return Err(FormatError::Unsupported(tr!(
                "ligne {} du programme STOS : numéro {num} non croissant",
                k + 1
            )));
        }
        last = num;
        lines.push(l);
    }
    Ok(lines)
}

/// Banque d'un programme STOS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramBank {
    /// Numéro (1–15 ; 1 = sprites).
    pub number: u8,
    /// Type (`$81` : données enregistrées avec le programme).
    pub flag: u8,
    /// Contenu (STOS en arrondit la longueur au multiple de 256).
    pub bytes: Vec<u8>,
}

/// Fichier programme `.BAS` (voir la documentation du module) : lignes
/// tokenisées et banques.
pub fn program_file(lines: &[Vec<u8>], banks: &[ProgramBank]) -> Vec<u8> {
    let mut source: Vec<u8> = lines.concat();
    source.extend([0, 0]);
    let mut sorted: Vec<&ProgramBank> = banks
        .iter()
        .filter(|b| (1..16).contains(&b.number))
        .collect();
    sorted.sort_by_key(|b| b.number);
    let mut table = [0u32; 16];
    table[0] = source.len() as u32;
    for b in &sorted {
        table[usize::from(b.number)] = u32::from(b.flag) << 24 | (b.bytes.len() as u32 & 0xFF_FFFF);
    }
    let total = source.len() + sorted.iter().map(|b| b.bytes.len()).sum::<usize>();
    let mut out = PROGRAM_MAGIC.to_vec();
    out.extend((total as u32).to_be_bytes());
    for v in table {
        out.extend(v.to_be_bytes());
    }
    out.extend(source);
    for b in sorted {
        out.extend(&b.bytes);
    }
    out
}

/// Programme relu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// Lignes tokenisées (en-tête compris).
    pub lines: Vec<Vec<u8>>,
    /// Banques présentes.
    pub banks: Vec<ProgramBank>,
}

/// Relit un fichier `.BAS` ou `.ACB`. Le source peut être suivi d'octets
/// sans objet (reste de la mémoire de STOS, compté dans la longueur du
/// source) : ils sont ignorés.
///
/// # Erreurs
/// Signature absente, fichier tronqué, ligne mal formée.
pub fn parse_program(d: &[u8]) -> Result<Program, FormatError> {
    if d.len() < 78 || &d[..10] != PROGRAM_MAGIC {
        return Err(FormatError::Corrupt(tr!(
            "signature « Lionpoulos » absente"
        )));
    }
    let long = |o: usize| u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
    let src_len = long(14) as usize;
    let src = d
        .get(78..78 + src_len)
        .ok_or_else(|| FormatError::Corrupt(tr!("source tronqué")))?;
    let mut lines = Vec::new();
    let mut i = 0;
    while i + 2 <= src.len() {
        let n = usize::from(u16::from_be_bytes([src[i], src[i + 1]]));
        if n == 0 {
            break;
        }
        if n < 6 || i + n > src.len() {
            return Err(FormatError::Corrupt(tr!(
                "ligne mal formée à l'octet {i} du source"
            )));
        }
        lines.push(src[i..i + n].to_vec());
        i += n;
    }
    let mut banks = Vec::new();
    let mut o = 78 + src_len;
    for n in 1..16u8 {
        let z = long(14 + 4 * usize::from(n));
        if z == 0 {
            continue;
        }
        let len = (z & 0xFF_FFFF) as usize;
        let bytes = d
            .get(o..o + len)
            .ok_or_else(|| FormatError::Corrupt(tr!("banque {n} tronquée")))?
            .to_vec();
        o += len;
        banks.push(ProgramBank {
            number: n,
            flag: (z >> 24) as u8,
            bytes,
        });
    }
    Ok(Program { lines, banks })
}

/// Table d'une extension STOS (`.EXA` … `.EXZ`, programme TOS) : un octet
/// ≥ `$80` à l'offset `$20` (après l'en-tête de 28 octets et le `bra` de
/// tête), puis les noms terminés par leur jeton, un octet nul final.
///
/// # Erreurs
/// Table absente ou tronquée.
pub fn extension_table(file: &[u8]) -> Result<Vec<ExtKeyword>, FormatError> {
    let bad = || FormatError::Corrupt(tr!("table de mots-clés de l'extension absente ou tronquée"));
    if file.get(0x20).is_none_or(|&b| b < 0x80) {
        return Err(bad());
    }
    let mut out = Vec::new();
    let mut i = 0x21;
    while let Some(&b) = file.get(i) {
        if b == 0 {
            return Ok(out);
        }
        let start = i;
        while file.get(i).is_some_and(|&b| b < 0x80) {
            i += 1;
        }
        let token = *file.get(i).ok_or_else(bad)?;
        out.push(ExtKeyword {
            name: String::from_utf8_lossy(&file[start..i]).into_owned(),
            token,
        });
        i += 1;
    }
    Err(bad())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok(s: &str) -> Vec<u8> {
        tokenize_line(s.as_bytes(), &Extensions::default()).unwrap()
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// Vecteurs relus dans les programmes des disquettes (ASCII.ACB,
    /// AUTOEXEC.BAS du paquet « STOS and Compiler »), champs d'exécution
    /// masqués.
    #[test]
    fn reference_lines() {
        assert_eq!(
            tok("40 for Y=0 to 15"),
            hex("002000289d0000000000fa000100000059f1fe000000000080fe0000000f0000")
        );
        assert_eq!(
            tok("20 print \"loading compiler..\""),
            hex("001e0014a1fc000000126c6f6164696e6720636f6d70696c65722e2e0000")
        );
        assert_eq!(
            tok("10 rem exxos auto acb compiler loader"),
            hex("0026000a8a206578786f73206175746f2061636220636f6d70696c6572206c6f616465720000")
        );
        assert_eq!(
            tok("30 dir$=drive$+\":\\ACB\""),
            hex("0014001ebff1bef4fc00000000053a5c41434200")
        );
    }

    /// Particularités de la saisie : mot-clé en tête de nom, table réduite
    /// dans un nom, nombres qui sautent les espaces, suffixes et tableaux.
    #[test]
    fn stos_quirks() {
        // TOTAL = to + TAL.
        assert_eq!(&tok("1 TOTAL=1")[4..6], &[0x80, 0xFA]);
        // COLOR = COL + or.
        let l = tok("1 COLOR");
        assert_eq!(&l[4..14], &[0xFA, 0, 3, 0, 0, 0, b'C', b'O', b'L', 0xEC]);
        // 10 20 = 1020.
        let l = tok("1 A=10 20");
        assert_eq!(&l[l.len() - 6..l.len() - 2], &1020u32.to_be_bytes());
        // A$( : chaîne + tableau ; espaces ignorés dans le nom.
        let l = tok("1 dim N A$(3)");
        assert_eq!(&l[5..13], &[0xFA, 0xA3, 0, 0, 0, b'N', b'A', b'$']);
        // e sans chiffre ni signe : entier ; avec : flottant.
        assert!(tokenize_line(b"1 if A then 10 else 20", &Extensions::default()).is_ok());
        assert_eq!(
            tokenize_line(b"1 A=1.5", &Extensions::default()),
            Err(TokenizeError::Float)
        );
        assert_eq!(
            tokenize_line(b"sprite 1", &Extensions::default()),
            Err(TokenizeError::LineNumber)
        );
        assert_eq!(
            tokenize_line(b"0 cls", &Extensions::default()),
            Err(TokenizeError::LineNumber)
        );
    }

    #[test]
    fn listing_round_trip() {
        for s in [
            "10 key off : curs off : click off : hide : flash off : mode 0",
            "20 palette $0,$700,$70,$7",
            "30 colour 15,$FFF",
            "40 X=152 : Y=92 : D=6",
            "50 for I=1 to 4 : sprite 1,X,Y,I : wait D : next I : goto 50",
            "60 rem Sprite 'demo' : images 1 a 4",
            "70 if mode<>0 then print \"x\"",
        ] {
            let l = tok(s);
            assert_eq!(l.len() % 2, 0);
            assert_eq!(
                String::from_utf8(list_line(&l, &Extensions::default()).unwrap()).unwrap(),
                s
            );
            assert_eq!(mask_runtime(&l), l);
        }
    }

    #[test]
    fn program_file_layout() {
        let lines = tokenize_program("10 cls\n20 end\n").unwrap();
        let bank = ProgramBank {
            number: 1,
            flag: 0x81,
            bytes: vec![7; 256],
        };
        let f = program_file(&lines, std::slice::from_ref(&bank));
        assert_eq!(&f[..10], b"Lionpoulos");
        let src = lines.concat().len() + 2;
        assert_eq!(&f[10..14], &((src + 256) as u32).to_be_bytes());
        assert_eq!(&f[14..18], &(src as u32).to_be_bytes());
        assert_eq!(&f[18..22], &[0x81, 0, 1, 0]);
        assert_eq!(f.len(), 78 + src + 256);
        let p = parse_program(&f).unwrap();
        assert_eq!(p.lines, lines);
        assert_eq!(p.banks, vec![bank]);
        assert!(tokenize_program("20 cls\n10 end").is_err());
    }
}
