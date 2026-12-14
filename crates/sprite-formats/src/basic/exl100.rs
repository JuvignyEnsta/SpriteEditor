//! Exelvision EXL 100 : programme **ExelBASIC** (cartouche) qui dépose la
//! routine TMS7020 `EXLDRW` par `CALL POKE`, construit une page **mixte**
//! du TMS3556 (bande graphique entre des rangées de texte) et affiche les
//! sprites par `CALL EXEC` (`exl100-basic`, ADR-097).
//!
//! ## Ce que la machine offre
//!
//! Faits relevés dans MAME 0.264 (pilote `exl100`, cartouche
//! `EXELBAS.ROM` de l'utilisateur lue en place) par les sondes de
//! `sprite-verify exl100` et `exl100-basic`, et dans la cartouche
//! désassemblée par le débogueur de MAME (section `[exl100-basic]` de
//! `docs/hardware/verification.md`) :
//!
//! - le programme BASIC est rangé **tokenisé dans la VRAM** à partir de
//!   `>0F00` : en-tête `>80 >03`, longueur (2 octets, **poids fort
//!   d'abord**) de tout ce qui suit, puis chaque ligne : numéro (2 octets,
//!   **poids faible d'abord**), longueur `L` (1 octet, elle-même comprise),
//!   jetons, `>00` ; lignes rangées dans l'ordre des numéros ; fin = ligne
//!   sentinelle `32767 END` (`>FF >7F >03 >86 >00`) ;
//! - jetons ([`crunch`]) : mots-clés sur un octet (`REM` `>82`, `GOTO`
//!   `>92`, `GOSUB` `>93`, `RETURN` `>94`, `CALL` `>95`, `IF` `>9D`,
//!   `THEN` `>AA`…), `:` = `>00` (comme la fin de ligne), `>00` inséré avant
//!   `ELSE` ; nombre = `>C0 + n` suivi de `n` octets : exposant (`>40` +
//!   puissance de 100) puis chiffres **décimaux codés par paires** (BCD
//!   base 100), paires nulles de fin omises (`12` → `C2 40 12`, `50432` →
//!   `C4 42 05 04 32`, `100` → `C2 41 01`, `0` → `C2 00 00`) ; numéro de
//!   ligne après `GOTO`, `GOSUB`, `THEN`, `ELSE` et dans la liste d'un
//!   `ON … GOSUB` = `>CB` + 2 octets (poids faible d'abord) ; nom d'un
//!   sous-programme `CALL` et texte d'un `REM` = `>CA`, longueur, texte ;
//!   chaîne = `>C9`, longueur, texte ; **variable = son rang** dans la table
//!   des noms (`>20` pour la première tapée, puis `>21`…) ; espaces non
//!   rangés ;
//! - table des noms des variables **en VRAM sous la page de texte** du
//!   BASIC (`>77FE`), créée à la frappe : 1 octet de tête, pour chaque nom
//!   sa longueur et ses lettres, 1 octet de rang suivant, soit `2 + Σ (1 +
//!   longueur)` octets ;
//! - au `RUN`, les variables sont rangées **juste après le programme** :
//!   table (rang, adresse) de 3 octets, un octet nul, puis 9 octets par
//!   variable numérique (mesuré : `12 n + 1` octets pour `n` variables) ;
//!   rien d'autre n'est écrit en VRAM par un programme sans chaîne ni
//!   tableau, hors de la page de texte ;
//! - une ligne tapée garde **80 caractères** (numéro compris : deux rangées
//!   de l'écran) ; numéros de 1 à **32 766** (`32767` : `Err 1`) ;
//! - `CALL POKE(adresse,o1,o2,…)` écrit plusieurs octets dans la RAM du
//!   TMS7020, `CALL PEEK(adresse,V1,V2,…)` les relit dans des variables,
//!   `CALL EXEC(adresse)` appelle le code (`CALL *R79` de la cartouche) puis
//!   reprend : l'interpréteur **repositionne lui-même** les pointeurs du
//!   TMS3556 (mesuré : une routine qui les déplace puis rend la main laisse
//!   le programme continuer normalement) ;
//! - le BASIC laisse le TMS3556 en **mode mixte** (`CM3` = `>C8`) ; pendant
//!   l'exécution d'un programme, la ROM ne réécrit ni `CM3`, ni `CM4`, ni
//!   `BAPA` (mesuré : aucune écriture de ces registres de la frappe de `RUN`
//!   à la boucle finale) ; elle écrit sa page de texte (`>77FE`) par
//!   recopie, sans changer `BAPA`.
//!
//! ## Technique retenue
//!
//! Le programme dépose par `CALL POKE` (plusieurs octets par instruction) un
//! bloc de code TMS7020 en `>C500` (RAM laissée libre par ExelBASIC) : la
//! routine `EXLDRW` de `exl100-asm` **inchangée**, une entrée `INIT` qui
//! construit une **page mixte** dans la VRAM libre (rangées de texte
//! d'espaces en haut et en bas, bande graphique de `H` lignes au milieu,
//! octets de fin de ligne avec le bit `C/G`), écrit `CM3` = `>C8`, `CM4`
//! (marge) et `BAPA`, et une entrée `DRAW` qui contrôle la hauteur, appelle
//! `EXLDRW` sur la frame du tampon et range le code rendu. La frame est
//! **redéposée à chaque affichage** par les `CALL POKE` de son
//! sous-programme (choisi par `ON K GOSUB`) dans un tampon qui suit le
//! code : rien n'est rangé ailleurs, le programme BASIC (en VRAM) garde
//! les données. La page est placée **sous la table des noms**, au-dessus
//! du programme et de ses variables : sa hauteur (nombre de rangées de
//! texte `T`, bande de `H` = 250 − 10 `T` lignes) est la plus grande qui
//! laisse au moins [`MARGIN`] octets (plus la réserve demandée) libres
//! au-dessus des variables ; [`NAMES_ROOM`] octets restent libres entre la
//! page et la table des noms.
//!
//! `DRAW` empile et rend `R3:R4` et `R5:R6` : ExelBASIC garde un pointeur
//! dans `R3:R4` d'un `CALL EXEC` à l'autre (mesuré : sans cette sauvegarde,
//! tout s'affiche juste, mais après `END` la page de texte du BASIC se
//! remplit de caractères parasites).
//!
//! Le programme ne rend jamais la main au BASIC : il finit par une boucle
//! `N GOTO N` (sa page de texte n'est plus affichée ; un message d'erreur
//! n'y serait pas visible).
//!
//! Une ligne ne peut dépasser [`Dialect::max_tokens`] octets tokenisés :
//! au-delà, le BASIC la refuse à la frappe (`Err 27`, mesuré dans DCExel et
//! MAME) ; les `CALL POKE` générés sont coupés en conséquence (une suite de
//! petits nombres atteint cette limite avant les 80 caractères).
//!
//! ## Dialectes
//!
//! [`Dialect`] regroupe ce qui dépend de la cartouche (adresses, jetons,
//! limites). ExelBASIC est mesuré dans MAME 0.264 et DCExel 2024.05.12 ;
//! **ExelBASIC+** (`EXLBASPL.ROM`), qui ne démarre pas dans MAME 0.264,
//! est mesuré dans DCExel 2024.05.12 (état sauvé par l'émulateur, relu ;
//! section `[exl100-dcexel]` de `verification.md`) : mêmes jetons, même
//! format des lignes, des nombres, de la table des noms et des variables,
//! mêmes limites et même page de texte (`>77FE`) ; seul le programme
//! commence plus haut, en **`>0FDD`** (ExelBASIC+ garde en `>0F00` à
//! `>0FDC` sa ligne en cours de frappe, sa ligne tokenisée et quelques
//! dessins de caractères). ExelBASIC+ range aussi en RAM, de `>C2E0` à
//! `>C5F7`, une table de dessins de caractères (de `0` à `DEL`, lignes de
//! bas en haut) ; le bloc de code en `>C500` en recouvre la fin (`f` à
//! `DEL`) : sans effet sur le texte du mode texte (mesuré), l'usage de
//! cette table n'a pas été établi. `>C5F8` à `>C7FF` restent libres (mesuré
//! après un programme à `FOR` et `GOSUB` imbriqués).

use crate::asm::exl100::draw_routine;
use crate::error::FormatError;
use crate::tms7000::{Alu, AsmError, Cond, Ins, Opd, Program, Target, Unary};
use sprite_hardware::profiles::exl100::{GROUPS, LINE_BYTES, LINES};
use sprite_i18n::tr;

/// Cartouche BASIC visée. Une variante s'ajoute en complétant chaque
/// méthode (constantes mesurées) ; le générateur n'en dépend que par elles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// ExelBASIC (cartouche `EXELBAS.ROM`, mesurée dans MAME 0.264 et
    /// DCExel 2024.05.12).
    ExelBasic,
    /// ExelBASIC+ (cartouche `EXLBASPL.ROM`, mesurée dans DCExel
    /// 2024.05.12 seulement : elle ne démarre pas dans MAME 0.264).
    ExelBasicPlus,
}

impl Dialect {
    /// Nom de la cartouche (`ExelBASIC`, `ExelBASIC+`).
    pub fn name(self) -> &'static str {
        match self {
            Dialect::ExelBasic => "ExelBASIC",
            Dialect::ExelBasicPlus => "ExelBASIC+",
        }
    }

    /// Adresse VRAM de l'en-tête du programme (`>0F00` ; `>0FDD` sous
    /// ExelBASIC+).
    pub fn program_start(self) -> u16 {
        match self {
            Dialect::ExelBasic => 0x0F00,
            Dialect::ExelBasicPlus => 0x0FDD,
        }
    }

    /// Adresse VRAM de la page de texte du BASIC (`>77FE` pour les deux
    /// cartouches, VRAM de 32 Ko) : la table des noms des variables est
    /// rangée juste en dessous.
    pub fn text_page(self) -> u16 {
        match self {
            Dialect::ExelBasic | Dialect::ExelBasicPlus => 0x77FE,
        }
    }

    /// Plus grand numéro de ligne accepté (32 766).
    pub fn max_line(self) -> u32 {
        match self {
            Dialect::ExelBasic | Dialect::ExelBasicPlus => 32_766,
        }
    }

    /// Longueur maximale d'une ligne tapée, numéro compris (80).
    pub fn max_text_line(self) -> usize {
        match self {
            Dialect::ExelBasic | Dialect::ExelBasicPlus => 80,
        }
    }

    /// Plus grand nombre d'octets tokenisés d'une ligne, `>00` final
    /// compris (sans le numéro ni l'octet de longueur) : 117. Au-delà,
    /// ExelBASIC refuse la ligne à la frappe par `Err 27` (mesuré dans
    /// DCExel 2024.05.12 et MAME 0.264 : 117 octets acceptés, 118 refusés,
    /// que la ligne soit un `CALL POKE` ou une affectation ; même limite
    /// sous ExelBASIC+, mesurée dans DCExel).
    pub fn max_tokens(self) -> usize {
        match self {
            Dialect::ExelBasic | Dialect::ExelBasicPlus => 117,
        }
    }

    /// Jeton d'un mot-clé (voir [`KEYWORDS`]).
    pub fn keyword(self, word: &str) -> Option<u8> {
        match self {
            // Mêmes jetons (ExelBASIC+ : relevés dans l'état sauvé par
            // DCExel ; il ajoute des mots, dont FRE, sans déplacer ceux-ci).
            Dialect::ExelBasic | Dialect::ExelBasicPlus => {
                KEYWORDS.iter().find(|(k, _)| *k == word).map(|k| k.1)
            }
        }
    }
}

/// Plus grand numéro de ligne d'ExelBASIC (`32767` est refusé : `Err 1`).
pub const MAX_LINE: u32 = 32_766;

/// Longueur maximale d'une ligne tapée sous ExelBASIC (deux rangées de
/// l'écran, numéro compris ; mesuré : le 81ᵉ caractère remplace le 80ᵉ).
pub const MAX_TEXT_LINE: usize = 80;

/// En-tête du programme en VRAM (suivi de la longueur, poids fort d'abord).
pub const PROGRAM_HEADER: [u8; 2] = [0x80, 0x03];

/// Ligne sentinelle `32767 END` qui termine le programme en VRAM.
pub const END_SENTINEL: [u8; 5] = [0xFF, 0x7F, 0x03, 0x86, 0x00];

/// Rang de la première variable tapée.
pub const FIRST_VARIABLE: u8 = 0x20;

/// Octets d'une variable numérique simple rangée au `RUN` (3 dans la table
/// rang/adresse, 9 pour la valeur).
pub const VARIABLE_SIZE: usize = 12;

/// Octets libres laissés au moins entre la fin des variables du BASIC et la
/// page graphique (marge de prudence : rien n'y a été vu écrit).
pub const MARGIN: usize = 16;

/// Octets laissés libres entre la page et la table des noms, qui descend
/// d'`1 + longueur` octets à chaque nouveau nom de variable tapé.
pub const NAMES_ROOM: u16 = 32;

/// Mots-clés employés et leur jeton (relevés un à un dans la VRAM de MAME
/// après la frappe de lignes de test).
pub const KEYWORDS: &[(&str, u8)] = &[
    ("REM", 0x82),
    ("STOP", 0x85),
    ("END", 0x86),
    ("PRINT", 0x8A),
    ("ON", 0x91),
    ("GOTO", 0x92),
    ("GOSUB", 0x93),
    ("RETURN", 0x94),
    ("CALL", 0x95),
    ("FOR", 0x9B),
    ("NEXT", 0x9C),
    ("IF", 0x9D),
    ("ELSE", 0x9E),
    ("THEN", 0xAA),
    ("TO", 0xAB),
    ("STEP", 0xAC),
    ("OR", 0xB0),
    ("AND", 0xB1),
    ("INT", 0xDF),
];

/// Opérateurs et ponctuation (deux caractères d'abord).
const OPERATORS: &[(&str, u8)] = &[
    ("<>", 0xB3),
    ("<=", 0xB4),
    (">=", 0xB5),
    ("=", 0xB6),
    ("<", 0xB7),
    (">", 0xB8),
    ("+", 0xBA),
    ("-", 0xBB),
    ("*", 0xBC),
    ("/", 0xBD),
    (",", 0xAD),
    (";", 0xAE),
    (")", 0xAF),
    ("(", 0xC0),
    (":", 0x00),
];

const TOK_REM: u8 = 0x82;
const TOK_CALL: u8 = 0x95;
const TOK_ELSE: u8 = 0x9E;
const TOK_COMMA: u8 = 0xAD;
const TOK_STRING: u8 = 0xC9;
const TOK_NAME: u8 = 0xCA;
const TOK_LINE: u8 = 0xCB;

/// Nombre entier `n` codé comme ExelBASIC : `>C0 + longueur`, exposant
/// (`>40` + puissance de 100), paires de chiffres décimaux (BCD), paires
/// nulles de fin omises ; 0 = `C2 00 00`.
///
/// ```
/// use sprite_formats::basic::exl100::number;
/// assert_eq!(number(12), [0xC2, 0x40, 0x12]);
/// assert_eq!(number(50432), [0xC4, 0x42, 0x05, 0x04, 0x32]);
/// assert_eq!(number(1500), [0xC2, 0x41, 0x15]);
/// assert_eq!(number(0), [0xC2, 0x00, 0x00]);
/// ```
pub fn number(n: u32) -> Vec<u8> {
    if n == 0 {
        return vec![0xC2, 0x00, 0x00];
    }
    let mut pairs = Vec::new();
    let mut v = n;
    while v > 0 {
        let p = (v % 100) as u8;
        pairs.push(((p / 10) << 4) | (p % 10));
        v /= 100;
    }
    pairs.reverse();
    let exponent = 0x40 + pairs.len() as u8 - 1;
    while pairs.last() == Some(&0) {
        pairs.pop();
    }
    let mut out = vec![0xC0 + 1 + pairs.len() as u8, exponent];
    out.extend(pairs);
    out
}

/// Table des noms de variables, dans l'ordre de leur première frappe.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names(pub Vec<String>);

impl Names {
    /// Rang de `name` (ajouté s'il est nouveau).
    fn index(&mut self, name: &str) -> Result<u8, FormatError> {
        if let Some(i) = self.0.iter().position(|n| n == name) {
            return Ok(FIRST_VARIABLE + i as u8);
        }
        if self.0.len() >= usize::from(0xC0 - FIRST_VARIABLE) {
            return Err(FormatError::Unsupported(tr!("trop de variables")));
        }
        self.0.push(name.to_owned());
        Ok(FIRST_VARIABLE + self.0.len() as u8 - 1)
    }

    /// Octets de la table des noms en VRAM : `2 + Σ (1 + longueur)`.
    pub fn table_len(&self) -> usize {
        2 + self.0.iter().map(|n| 1 + n.len()).sum::<usize>()
    }
}

/// Tokenise le corps d'une ligne (sans son numéro) ; `names` reçoit les
/// variables nouvelles. Seuls les mots de [`KEYWORDS`], les noms de
/// sous-programme après `CALL`, les variables d'une lettre (éventuellement
/// suivie de chiffres) et les entiers sont acceptés : le générateur
/// n'emploie rien d'autre.
///
/// ```
/// use sprite_formats::basic::exl100::{Dialect, Names, crunch};
/// let mut names = Names::default();
/// let t = crunch(Dialect::ExelBasic, "IF A<>1 THEN 10 ELSE 300", &mut names).unwrap();
/// assert_eq!(t, [0x9D, 0x20, 0xB3, 0xC2, 0x40, 0x01, 0xAA, 0xCB, 0x0A, 0x00, 0x00, 0x9E, 0xCB, 0x2C, 0x01, 0x00]);
/// ```
///
/// # Erreurs
/// Mot inconnu, nombre non entier, caractère non pris en charge.
pub fn crunch(dialect: Dialect, body: &str, names: &mut Names) -> Result<Vec<u8>, FormatError> {
    let bad = |what: String| FormatError::Unsupported(tr!("ligne « {body} » : {what}"));
    let s = body.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    // Vrai après GOTO, GOSUB, THEN, ELSE (et dans une liste de numéros) :
    // un entier y est un numéro de ligne.
    let mut line_ref = false;
    while i < s.len() {
        let c = s[i];
        if c == b' ' {
            i += 1;
            continue;
        }
        if c.is_ascii_uppercase() {
            let start = i;
            while i < s.len() && (s[i].is_ascii_uppercase() || s[i].is_ascii_digit()) {
                i += 1;
            }
            if i < s.len() && s[i] == b'$' {
                i += 1;
            }
            let word = &body[start..i];
            if let Some(tok) = dialect.keyword(word) {
                line_ref = matches!(word, "GOTO" | "GOSUB" | "THEN" | "ELSE");
                if tok == TOK_ELSE {
                    out.push(0x00);
                }
                out.push(tok);
                if tok == TOK_REM {
                    let text = body[i..].trim();
                    out.push(TOK_NAME);
                    out.push(u8::try_from(text.len()).map_err(|_| bad(tr!("REM trop long")))?);
                    out.extend_from_slice(text.as_bytes());
                    i = s.len();
                } else if tok == TOK_CALL {
                    while i < s.len() && s[i] == b' ' {
                        i += 1;
                    }
                    let start = i;
                    while i < s.len() && s[i].is_ascii_uppercase() {
                        i += 1;
                    }
                    if i == start {
                        return Err(bad(tr!("nom de sous-programme absent après CALL")));
                    }
                    out.push(TOK_NAME);
                    out.push((i - start) as u8);
                    out.extend_from_slice(&s[start..i]);
                }
                continue;
            }
            let first_digit = word.find(|ch: char| ch.is_ascii_digit());
            if word.len() > 1 && first_digit != Some(1) && !word.ends_with('$') {
                return Err(bad(tr!("mot « {word} » non pris en charge")));
            }
            out.push(names.index(word)?);
            line_ref = false;
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            while i < s.len() && s[i].is_ascii_digit() {
                i += 1;
            }
            if i < s.len() && (s[i] == b'.' || s[i] == b'E') {
                return Err(bad(tr!("nombre non entier non pris en charge")));
            }
            let v: u32 = body[start..i]
                .parse()
                .map_err(|_| bad(tr!("nombre « {} »", &body[start..i])))?;
            if line_ref {
                let n = u16::try_from(v).map_err(|_| bad(tr!("numéro de ligne {v}")))?;
                out.push(TOK_LINE);
                out.extend_from_slice(&n.to_le_bytes());
            } else {
                out.extend(number(v));
            }
            continue;
        }
        if c == b'"' {
            let end = body[i + 1..]
                .find('"')
                .ok_or_else(|| bad(tr!("chaîne non fermée")))?;
            let text = &body[i + 1..i + 1 + end];
            out.push(TOK_STRING);
            out.push(text.len() as u8);
            out.extend_from_slice(text.as_bytes());
            i += end + 2;
            line_ref = false;
            continue;
        }
        let rest = &body[i..];
        let (op, tok) = OPERATORS
            .iter()
            .find(|(o, _)| rest.starts_with(o))
            .ok_or_else(|| bad(tr!("caractère « {} » non pris en charge", c as char)))?;
        out.push(*tok);
        i += op.len();
        // La virgule garde la liste de numéros (ON … GOSUB a,b,c).
        line_ref &= *tok == TOK_COMMA;
    }
    out.push(0x00);
    Ok(out)
}

/// Programme tokenisé tel qu'ExelBASIC le range en VRAM à partir de
/// [`Dialect::program_start`] (en-tête, longueur, lignes, sentinelle) et
/// table des noms. `listing` : lignes `"numéro texte"` dans l'ordre de la
/// frappe (croissant).
///
/// # Erreurs
/// Ligne sans numéro, numéros non croissants ou hors de 1 à
/// [`Dialect::max_line`], ligne de plus de [`Dialect::max_tokens`] octets
/// tokenisés (refusée par le BASIC), voir [`crunch`].
pub fn tokenize(dialect: Dialect, listing: &str) -> Result<(Vec<u8>, Names), FormatError> {
    let mut last = 0u32;
    for line in listing.lines().filter(|l| !l.trim().is_empty()) {
        let n = line_number(dialect, line)?;
        if n <= last {
            return Err(FormatError::Unsupported(tr!(
                "ligne « {line} » : numéros croissants attendus"
            )));
        }
        last = n;
    }
    tokenize_typed(dialect, listing)
}

/// Numéro d'une ligne `"numéro texte"` (1 à [`Dialect::max_line`]).
fn line_number(dialect: Dialect, line: &str) -> Result<u32, FormatError> {
    line.split(' ')
        .next()
        .and_then(|n| n.parse().ok())
        .filter(|n| (1..=dialect.max_line()).contains(n))
        .ok_or_else(|| {
            FormatError::Unsupported(tr!(
                "ligne « {line} » : numéro de 1 à {} attendu",
                dialect.max_line()
            ))
        })
}

/// Comme [`tokenize`], mais `listing` est l'ordre réel de la frappe, dans
/// un ordre quelconque : les variables prennent leur rang à leur première
/// frappe, les lignes sont rangées par numéro, une ligne retapée remplace
/// l'ancienne (comme sous ExelBASIC ; une variable qui n'y figure plus
/// garde son rang).
///
/// # Erreurs
/// Voir [`tokenize`].
pub fn tokenize_typed(dialect: Dialect, listing: &str) -> Result<(Vec<u8>, Names), FormatError> {
    let mut names = Names::default();
    let mut lines = std::collections::BTreeMap::new();
    for line in listing.lines().filter(|l| !l.trim().is_empty()) {
        let n = line_number(dialect, line)?;
        let text = line.split_once(' ').map_or("", |(_, t)| t);
        let tokens = crunch(dialect, text, &mut names)?;
        if tokens.len() > dialect.max_tokens() {
            return Err(FormatError::Unsupported(tr!(
                "ligne {n} : {} octets tokenisés, {} au plus (le BASIC la refuserait : Err 27)",
                tokens.len(),
                dialect.max_tokens()
            )));
        }
        let len = u8::try_from(tokens.len() + 1).map_err(|_| {
            FormatError::Unsupported(tr!("ligne {n} : plus de 255 octets tokenisés"))
        })?;
        lines.insert(n, (len, tokens));
    }
    let mut body = Vec::new();
    for (n, (len, tokens)) in lines {
        body.extend_from_slice(&(n as u16).to_le_bytes());
        body.push(len);
        body.extend(tokens);
    }
    body.extend_from_slice(&END_SENTINEL);
    let len = u16::try_from(body.len())
        .map_err(|_| FormatError::Unsupported(tr!("programme de plus de 65 535 octets")))?;
    let mut out = PROGRAM_HEADER.to_vec();
    out.extend_from_slice(&len.to_be_bytes());
    out.extend(body);
    Ok((out, names))
}

// ---------------------------------------------------------------------------
// Page mixte et code TMS7020
// ---------------------------------------------------------------------------

/// Adresse du code dans la RAM du TMS7020 (`>C500` = 50432).
pub const ORG: u16 = 0xC500;

/// Fin (exclue) de la RAM libre (`>C800`).
pub const RAM_END: u16 = 0xC800;

/// Octets d'une rangée de texte de la page (40 × 2 octets, puis 2 octets de
/// fin de rangée).
pub const TEXT_ROW_BYTES: u32 = 82;

/// Lignes d'une rangée de texte.
pub const TEXT_ROW_LINES: u32 = 10;

/// Bit `C/G` de l'octet de fin de rangée ou de ligne : 1 = l'élément suivant
/// de la page est une ligne graphique (MAME 0.264, `draw_line_mixed`).
pub const CG_BIT: u8 = 0x10;

/// Valeur de `CM3` d'ExelBASIC (mode mixte), réécrite par `INIT`.
pub const CM3_MIXED: u8 = 0xC8;

/// Caractère des rangées de texte (espace, attribut `>00` : caractère
/// alphanumérique du générateur 0, fond = couleur de la marge).
pub const BLANK: [u8; 2] = [0x00, 0x20];

/// Disposition de la page mixte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// Adresse VRAM de la page (`BAPA`).
    pub page: u16,
    /// Rangées de texte au-dessus de la bande (au moins 1 : MAME commence
    /// toujours la page mixte par une rangée de texte).
    pub top_rows: u32,
    /// Lignes de la bande graphique.
    pub lines: u32,
    /// Rangées de texte sous la bande.
    pub bottom_rows: u32,
    /// Couleur de la marge et des rangées de texte (0 à 7).
    pub border: u8,
}

impl Layout {
    /// Disposition à `rows` rangées de texte (2 à 24) dont la page finit en
    /// `end` (exclu).
    pub fn new(rows: u32, end: u16, border: u8) -> Option<Self> {
        if !(2..=24).contains(&rows) {
            return None;
        }
        let lines = LINES - TEXT_ROW_LINES * rows;
        let bytes = TEXT_ROW_BYTES * rows + LINE_BYTES * lines;
        let page = u32::from(end).checked_sub(bytes)?;
        Some(Self {
            page: page as u16,
            top_rows: rows.div_ceil(2),
            lines,
            bottom_rows: rows / 2,
            border: border & 7,
        })
    }

    /// Octets de la page.
    pub fn bytes(&self) -> u32 {
        TEXT_ROW_BYTES * (self.top_rows + self.bottom_rows) + LINE_BYTES * self.lines
    }

    /// Adresse VRAM de la première ligne de la bande.
    pub fn band(&self) -> u16 {
        self.page + (TEXT_ROW_BYTES * self.top_rows) as u16
    }

    /// Octet de fin de rangée ou de ligne : marge, bit `C/G` si l'élément
    /// suivant est graphique.
    pub fn trailer(&self, next_graphic: bool) -> u8 {
        self.border << 5 | if next_graphic { CG_BIT } else { 0 }
    }

    /// Page complète, la bande remplie par `colour(groupe, ligne)` (0 à 7).
    pub fn page_bytes(&self, colour: impl Fn(u32, u32) -> u8) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.bytes() as usize);
        let text_row = |out: &mut Vec<u8>, next_graphic: bool| {
            for _ in 0..40 {
                out.extend_from_slice(&BLANK);
            }
            out.extend([self.trailer(next_graphic), 0]);
        };
        for r in 0..self.top_rows {
            text_row(&mut out, r + 1 == self.top_rows);
        }
        for y in 0..self.lines {
            for g in 0..GROUPS {
                let c = u32::from(colour(g, y) & 7);
                for bit in [4, 2, 1] {
                    out.push(if c & bit != 0 { 0xFF } else { 0 });
                }
            }
            out.extend([self.trailer(y + 1 < self.lines), 0]);
        }
        for _ in 0..self.bottom_rows {
            text_row(&mut out, false);
        }
        out
    }
}

/// Couleur du groupe `g` de la ligne `y` de la bande pour le fond `fond`
/// (0 à 7 : uni ; 8 : bandes diagonales `(g + y / 8) mod 8`).
pub fn background(fond: u8, g: u32, y: u32) -> u8 {
    if fond < 8 {
        fond
    } else {
        ((g + y / 8) % 8) as u8
    }
}

const A: Opd = Opd::A;
const B: Opd = Opd::B;

fn r(n: u8) -> Opd {
    Opd::R(n)
}

fn imm(n: u8) -> Opd {
    Opd::Imm(n)
}

/// Port d'écriture d'un registre du TMS3556.
const P_REG: u8 = 45;
/// Port d'écriture d'un octet de VRAM.
const P_DATA: u8 = 46;

fn vdp_reg(p: &mut Program, reg: u8, value: u8, comment: &str) {
    p.op(Ins::MovpImm(reg, P_REG), comment)
        .op(Ins::MovpImm(value, P_REG), "");
}

/// En-tête de la source du bloc de code.
pub const CODE_HEADER: &[&str] = &[
    "Bloc de code de l'export exl100-basic (ExelBASIC), généré par l'éditeur de sprites rétro.",
    "CPU TMS7020 (Exelvision EXL 100), syntaxe Texas Instruments (Exelmax) ; LVDP écrit BYTE >D7,>28.",
    "Déposé par CALL POKE en >C500. INIT : CALL POKE(PF,fond) puis CALL EXEC(INIT), une seule fois :",
    "INIT et TROW servent ensuite de tampon de frame (la première frame déposée les écrase).",
    "DRAW : frame dans le tampon (INIT), CALL POKE(PX,colonne,ligne), CALL EXEC(DRAW) ; code dans PRES.",
    "Les entrées masquent les interruptions pendant l'accès au TMS3556 et rendent tous les registres",
    "qu'elles emploient (sauf A et B) ; EXLDRW est celle de exl100-asm, inchangée.",
];

/// Bloc de code (voir le module) pour la disposition `l`. Étiquettes :
/// `DRAW` (en [`ORG`]), `EXLDRW`, `PX` (colonne de groupe), `PY` (ligne),
/// `PRES` (code rendu), `PF` (fond de la bande), `INIT` et `TROW`
/// (préparation de la page, à n'appeler qu'une fois : le tampon de la frame
/// commence en `INIT` et les recouvre dès le premier affichage).
///
/// # Erreurs
/// Erreur d'assemblage (aucune pour une disposition de [`Layout::new`]).
pub fn code(l: &Layout) -> Result<Program, AsmError> {
    let mut p = Program::new(ORG);
    p.header = CODE_HEADER.iter().map(|&h| h.to_owned()).collect();
    let [s_hi, s_lo] = l.page.to_be_bytes();
    let [b_hi, b_lo] = l.page.wrapping_sub(1).to_be_bytes();
    let text = l.trailer(false);
    // --- DRAW : frame du tampon (INIT) à (PX, PY) de la bande. R3:R4 et
    // R5:R6 appartiennent au BASIC : EXLDRW rend R3:R4 tels qu'il les
    // reçoit (l'adresse de la frame) et ne rend pas R5:R6, d'où les quatre
    // PUSH (mesuré : sans eux, le BASIC repris par END affiche n'importe
    // quoi).
    p.at(
        "DRAW",
        Ins::Unary(Unary::Push, r(5)),
        "DRAW : R5, R6, R3, R4 rendus",
    )
    .op(Ins::Unary(Unary::Push, r(6)), "")
    .op(Ins::Unary(Unary::Push, r(3)), "")
    .op(Ins::Unary(Unary::Push, r(4)), "")
    .op(Ins::LdaDir(Target::Label("PY")), "B = ligne")
    .op(Ins::Alu(Alu::Mov, A, B), "")
    .op(
        Ins::LdaDir(Target::LabelPlus("INIT", 1)),
        "h (tampon en INIT)",
    )
    .op(Ins::Alu(Alu::Add, B, A), "ligne + h > H : refus")
    .op(Ins::Jump(Cond::Hs, "HORS"), "")
    .op(Ins::Alu(Alu::Cmp, imm(l.lines as u8 + 1), A), "")
    .op(Ins::Jump(Cond::Hs, "HORS"), "")
    .op(
        Ins::MovdImm(Target::Label("INIT"), 4),
        "R3:R4 = frame (tampon)",
    )
    .op(Ins::MovdImm(Target::Addr(l.band()), 6), "R5:R6 = bande")
    .op(Ins::LdaDir(Target::Label("PX")), "A = colonne de groupe")
    .op(Ins::Call(Target::Label("EXLDRW")), "A = 0 ou 1")
    .op(Ins::Jump(Cond::Always, "RANGE"), "")
    .at("HORS", Ins::Alu(Alu::Mov, imm(1), A), "A = 1 : refusée")
    .at("RANGE", Ins::StaDir(Target::Label("PRES")), "code rendu")
    .op(Ins::Unary(Unary::Pop, r(4)), "")
    .op(Ins::Unary(Unary::Pop, r(3)), "")
    .op(Ins::Unary(Unary::Pop, r(6)), "")
    .op(Ins::Unary(Unary::Pop, r(5)), "")
    .op(Ins::Implied("RETS", 0x0A), "");
    draw_routine(&mut p);
    p.at("PX", Ins::Bytes(vec![0]), "colonne de groupe")
        .at("PY", Ins::Bytes(vec![0]), "ligne de la bande")
        .at("PRES", Ins::Bytes(vec![0]), "code rendu")
        .at("PF", Ins::Bytes(vec![0]), "fond (0 à 7, 8 : diagonale)");
    // --- INIT : construit la page, puis CM3, CM4 et BAPA.
    let saved = [5u8, 7, 8, 9, 10];
    p.at(
        "INIT",
        Ins::Implied("PUSH ST", 0x0E),
        "INIT (puis tampon) : état (I) sauvegardé",
    )
    .op(
        Ins::Implied("DINT", 0x06),
        "pas d'interruption pendant l'accès VDP",
    );
    for n in saved {
        p.op(Ins::Unary(Unary::Push, r(n)), "");
    }
    vdp_reg(&mut p, 0x01, s_lo, "pointeur d'écriture = page (COL)");
    vdp_reg(&mut p, 0x02, s_hi, "(ROW)");
    p.op(
        Ins::Alu(Alu::Mov, imm(l.top_rows as u8), r(7)),
        "rangées de texte du haut",
    )
    .at("HAUT", Ins::Alu(Alu::Mov, imm(text), A), "fin de rangée")
    .op(Ins::Alu(Alu::Cmp, imm(1), r(7)), "dernière : C/G = 1")
    .op(Ins::Jump(Cond::Nz, "HAUT1"), "")
    .op(Ins::Alu(Alu::Or, imm(CG_BIT), A), "")
    .at("HAUT1", Ins::Call(Target::Label("TROW")), "")
    .op(Ins::Djnz(7, "HAUT"), "")
    .op(Ins::Unary(Unary::Clr, r(8)), "R8 = ligne y de la bande")
    .at("GLIGNE", Ins::LdaDir(Target::Label("PF")), "fond")
    .op(Ins::Alu(Alu::Mov, A, r(9)), "R9 = couleur du groupe")
    .op(
        Ins::Unary(Unary::Clr, r(5)),
        "R5 = incrément de couleur (0 : uni)",
    )
    .op(Ins::Alu(Alu::Cmp, imm(8), A), "fond < 8 : uni")
    .op(Ins::Jump(Cond::L, "GREMPL"), "")
    .op(Ins::Alu(Alu::Mov, r(8), A), "fond 8 : (g + y / 8) mod 8")
    .op(Ins::Unary(Unary::Rr, A), "")
    .op(Ins::Unary(Unary::Rr, A), "")
    .op(Ins::Unary(Unary::Rr, A), "")
    .op(Ins::Alu(Alu::And, imm(0x1F), A), "")
    .op(Ins::Alu(Alu::Mov, A, r(9)), "")
    .op(Ins::Unary(Unary::Inc, r(5)), "")
    .at(
        "GREMPL",
        Ins::Alu(Alu::Mov, imm(GROUPS as u8), r(10)),
        "40 groupes",
    )
    .at("GGRP", Ins::Alu(Alu::Mov, r(9), B), "B = couleur (0 à 7)")
    .op(Ins::Alu(Alu::And, imm(7), B), "");
    for (bit, label) in [(4u8, "GPB"), (2, "GPV"), (1, "GPR")] {
        p.op(Ins::Alu(Alu::Mov, B, A), "")
            .op(Ins::Alu(Alu::And, imm(bit), A), "")
            .op(Ins::Jump(Cond::Eq, label), "")
            .op(Ins::Alu(Alu::Mov, imm(0xFF), A), "")
            .at(label, Ins::MovpA(P_DATA), "");
    }
    p.op(Ins::Alu(Alu::Add, r(5), r(9)), "couleur suivante")
        .op(Ins::Djnz(10, "GGRP"), "")
        .op(Ins::Unary(Unary::Inc, r(8)), "")
        .op(
            Ins::Alu(Alu::Mov, imm(l.trailer(true)), A),
            "fin de ligne : C/G = 1",
        )
        .op(
            Ins::Alu(Alu::Cmp, imm(l.lines as u8), r(8)),
            "sauf la dernière",
        )
        .op(Ins::Jump(Cond::Nz, "GFIN"), "")
        .op(Ins::Alu(Alu::Mov, imm(text), A), "")
        .at("GFIN", Ins::MovpA(P_DATA), "")
        .op(Ins::MovpImm(0, P_DATA), "")
        .op(Ins::Alu(Alu::Cmp, imm(l.lines as u8), r(8)), "")
        .op(Ins::Jump(Cond::Nz, "GLIGNE"), "")
        .op(
            Ins::Alu(Alu::Mov, imm(l.bottom_rows as u8), r(7)),
            "rangées de texte du bas",
        )
        .at("BAS", Ins::Alu(Alu::Mov, imm(text), A), "")
        .op(Ins::Call(Target::Label("TROW")), "")
        .op(Ins::Djnz(7, "BAS"), "");
    vdp_reg(&mut p, 0x06, CM3_MIXED, "CM3 = >C8 : mode mixte");
    vdp_reg(&mut p, 0x07, text, "CM4 : couleur de marge");
    vdp_reg(&mut p, 0x01, b_lo, "COL, ROW = page − 1");
    vdp_reg(&mut p, 0x02, b_hi, "");
    vdp_reg(&mut p, 0x0A, 0x00, "registre >A : BAPA = page");
    for n in saved.iter().rev() {
        p.op(Ins::Unary(Unary::Pop, r(*n)), "");
    }
    p.op(Ins::Implied("POP ST", 0x08), "état (I) restauré")
        .op(Ins::Implied("RETS", 0x0A), "");
    // --- TROW : une rangée d'espaces ; A = octet de fin de rangée.
    p.at(
        "TROW",
        Ins::Alu(Alu::Mov, imm(40), r(10)),
        "TROW : 40 espaces, puis A",
    )
    .at("TCAR", Ins::MovpImm(BLANK[0], P_DATA), "attribut")
    .op(Ins::MovpImm(BLANK[1], P_DATA), "espace")
    .op(Ins::Djnz(10, "TCAR"), "")
    .op(Ins::MovpA(P_DATA), "fin de rangée")
    .op(Ins::MovpImm(0, P_DATA), "")
    .op(Ins::Implied("RETS", 0x0A), "");
    Ok(p)
}

/// Adresses du bloc de code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entries {
    /// Entrée `INIT`.
    pub init: u16,
    /// Entrée `DRAW`.
    pub draw: u16,
    /// Paramètres `PX`, `PY`, puis `PRES`, `PF`.
    pub px: u16,
    /// Code rendu par `DRAW`.
    pub result: u16,
    /// Fond de la bande.
    pub fond: u16,
    /// Tampon de la frame (= `INIT` : la préparation est recouverte par la
    /// première frame déposée).
    pub buffer: u16,
}

/// Adresses des entrées et des paramètres de `program`.
///
/// # Erreurs
/// Étiquette absente.
pub fn entries(program: &Program) -> Result<Entries, AsmError> {
    let at = |l: &str| {
        program
            .address_of(l)
            .ok_or_else(|| AsmError(format!("étiquette {l} absente")))
    };
    Ok(Entries {
        init: at("INIT")?,
        draw: at("DRAW")?,
        px: at("PX")?,
        result: at("PRES")?,
        fond: at("PF")?,
        buffer: at("INIT")?,
    })
}

// ---------------------------------------------------------------------------
// Programme BASIC
// ---------------------------------------------------------------------------

/// Variables du programme, dans l'ordre de leur première frappe.
pub const VARIABLES: [&str; 6] = ["S", "F", "X", "Y", "R", "K"];

/// Frames encodées d'un sprite.
#[derive(Debug, Clone)]
pub struct SpriteFrames {
    /// Nom (pour le manifeste).
    pub name: String,
    /// Frames `exl100-bitmap`.
    pub frames: Vec<Vec<u8>>,
}

/// Affichage de l'exemple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Show {
    /// Sprite.
    pub sprite: u8,
    /// Frame.
    pub frame: u8,
    /// Colonne de groupe (0 à 39).
    pub col: u8,
    /// Ligne de la bande.
    pub line: u8,
}

/// Positions de l'exemple : chaque frame de chaque sprite (`sizes` :
/// groupes, hauteur, nombre de frames), de gauche à droite à partir du
/// groupe 1 et de la ligne 2, un groupe d'écart, rangée suivante (4 lignes
/// d'écart) quand la ligne est pleine ; arrêt à la première frame qui ne
/// tient plus dans la bande de `lines` lignes, et à 16 affichages.
///
/// ```
/// use sprite_formats::basic::exl100::placements;
/// let p = placements(&[(2, 16, 2), (38, 10, 1)], 100);
/// assert_eq!(p.iter().map(|s| (s.col, s.line)).collect::<Vec<_>>(), vec![(1, 2), (4, 2), (1, 22)]);
/// ```
pub fn placements(sizes: &[(u32, u32, usize)], lines: u32) -> Vec<Show> {
    let mut out = Vec::new();
    let (mut col, mut top, mut tall) = (1u32, 2u32, 0u32);
    for (s, &(g, h, n)) in sizes.iter().enumerate() {
        for f in 0..n {
            let left = u32::from(g < GROUPS);
            if col + g > GROUPS {
                top += tall + 4;
                tall = 0;
                col = left;
            }
            let line = if out.is_empty() && top + h > lines {
                0
            } else {
                top
            };
            let c = col.min(GROUPS.saturating_sub(g));
            if c + g > GROUPS || line + h > lines || out.len() >= 16 {
                return out;
            }
            out.push(Show {
                sprite: s as u8,
                frame: f as u8,
                col: c as u8,
                line: line as u8,
            });
            top = line;
            tall = tall.max(h);
            col = c + g + 1;
        }
    }
    out
}

/// Paramètres du programme.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Cartouche visée.
    pub dialect: Dialect,
    /// Sprites (frames encodées).
    pub sprites: &'a [SpriteFrames],
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Ajouter l'exemple (fond en bandes diagonales et affichages de
    /// [`placements`]) ; sinon fond noir.
    pub example: bool,
    /// Couleur de la marge et des rangées de texte (0 à 7).
    pub border: u8,
    /// Titre (premier `REM`).
    pub title: &'a str,
    /// `REM` d'aide sur les codes rendus.
    pub codes_help: &'a str,
    /// `REM` qui rappelle la boucle finale (suivi de son numéro).
    pub loop_help: &'a str,
    /// Octets de VRAM réservés, en plus de [`MARGIN`], entre les variables
    /// et la page pour les lignes que l'utilisateur ajoutera.
    pub reserve: usize,
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte, une ligne numérotée par ligne, fins de ligne `\n`.
    pub text: String,
    /// Nombre de lignes.
    pub line_count: usize,
    /// Programme tokenisé tel qu'en VRAM à partir de `>0F00`.
    pub program: Vec<u8>,
    /// Table des noms.
    pub names: Names,
    /// Disposition de la page.
    pub layout: Layout,
    /// Bloc de code (source et octets).
    pub code: Program,
    /// Octets du bloc de code (sans le tampon).
    pub code_bytes: Vec<u8>,
    /// Adresses du bloc.
    pub entries: Entries,
    /// Fond de la bande (0 à 8).
    pub fond: u8,
    /// Affichages de l'exemple.
    pub shows: Vec<Show>,
    /// Première ligne du sous-programme d'affichage.
    pub draw_line: u32,
    /// Ligne de la boucle finale.
    pub end_line: u32,
    /// Fin (exclue) des variables du BASIC en VRAM.
    pub variables_end: u16,
    /// Octets libres entre la fin des variables (plus [`MARGIN`] et la
    /// réserve) et la page.
    pub spare: usize,
    /// Octets qui manquent pour loger la page (0 si elle tient).
    pub overflow: usize,
    /// Plus grande frame (octets) et place dans le tampon.
    pub largest_frame: usize,
}

/// Octets tokenisés d'une instruction générée (`>00` final compris) ;
/// `usize::MAX` si elle ne se tokenise pas (elle ne tient alors nulle part).
fn statement_tokens(dialect: Dialect, statement: &str) -> usize {
    crunch(dialect, statement, &mut Names::default()).map_or(usize::MAX, |t| t.len())
}

/// Lignes `CALL POKE(adresse,…)` de `bytes` déposés à partir de `at`, d'au
/// plus [`Dialect::max_text_line`] caractères numéro compris (numéro de 5
/// chiffres supposé) et d'au plus [`Dialect::max_tokens`] octets
/// tokenisés ; chaque élément est une instruction.
fn poke_statements(dialect: Dialect, at: u16, bytes: &[u8]) -> Vec<String> {
    let max = dialect.max_text_line();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let mut s = format!("CALL POKE({}", u32::from(at) + i as u32);
        while i < bytes.len() {
            let v = format!(",{}", bytes[i]);
            // Une suite de petits nombres (3 octets chacun) dépasse la
            // limite des jetons avant celle des 80 caractères.
            if 6 + s.len() + v.len() + 1 > max
                || statement_tokens(dialect, &format!("{s}{v})")) > dialect.max_tokens()
            {
                break;
            }
            s.push_str(&v);
            i += 1;
        }
        s.push(')');
        out.push(s);
    }
    out
}

/// Numérotation d'une liste de lignes.
struct Numbered {
    start: u32,
    step: u32,
    lines: Vec<String>,
}

impl Numbered {
    fn next(&self) -> u32 {
        self.start + self.step * self.lines.len() as u32
    }
}

/// Construit le programme pour `rows` rangées de texte.
fn build(p: &Params<'_>, rows: u32, end: u16) -> Result<Option<Generated>, FormatError> {
    let asm = |e: AsmError| FormatError::Unsupported(tr!("assemblage TMS7000 : {e}"));
    let Some(layout) = Layout::new(rows, end, p.border) else {
        return Ok(None);
    };
    let program = code(&layout).map_err(asm)?;
    let code_bytes = program.assemble().map_err(asm)?;
    let e = entries(&program).map_err(asm)?;
    let max = p.dialect.max_text_line();
    let fond = if p.example { 8 } else { 0 };
    let sizes: Vec<(u32, u32, usize)> = p
        .sprites
        .iter()
        .map(|s| {
            let f = s.frames.first();
            (
                f.map_or(0, |f| u32::from(f[0])),
                f.map_or(0, |f| u32::from(f[1])),
                s.frames.len(),
            )
        })
        .collect();
    let shows = if p.example {
        placements(&sizes, layout.lines)
    } else {
        Vec::new()
    };
    // Lignes, numérotées au fil de l'eau ; les numéros des sous-programmes
    // sont connus d'avance (nombre de lignes de chaque partie).
    let mut n = Numbered {
        start: p.start,
        step: p.step,
        lines: Vec::new(),
    };
    let code_lines = poke_statements(p.dialect, ORG, &code_bytes);
    let head = 4 + code_lines.len() + 1;
    let end_line = n.start + n.step * (head + shows.len()) as u32;
    let d = end_line + n.step;
    n.lines.push(format!("REM {}", p.title));
    n.lines.push(format!(
        "REM S=SPRITE F=FRAME X=0-39 Y=0-{} GOSUB {d}",
        layout.lines - 1
    ));
    n.lines.push(format!("REM {}", p.codes_help));
    n.lines.push(format!("REM {} {end_line}", p.loop_help));
    n.lines.extend(code_lines);
    n.lines.push(format!(
        "CALL POKE({},{fond}):CALL EXEC({})",
        e.fond, e.init
    ));
    for s in &shows {
        n.lines.push(format!(
            "S={}:F={}:X={}:Y={}:GOSUB {d}",
            s.sprite, s.frame, s.col, s.line
        ));
    }
    debug_assert_eq!(n.next(), end_line);
    n.lines.push(format!("GOTO {end_line}"));
    // Sous-programme d'affichage.
    n.lines
        .push("R=3:IF S<0 OR F<0 OR X<0 OR Y<0 THEN RETURN".into());
    n.lines
        .push("IF S>255 OR F>255 OR X>255 OR Y>255 THEN RETURN".into());
    n.lines
        .push("IF S<>INT(S) OR F<>INT(F) OR X<>INT(X) OR Y<>INT(Y) THEN RETURN".into());
    n.lines.push("R=2:K=0".into());
    let mut first = 1usize;
    for (s, sp) in p.sprites.iter().enumerate() {
        let k = sp.frames.len();
        n.lines.push(if k == 1 {
            format!("IF S={s} AND F=0 THEN K={first}")
        } else {
            format!("IF S={s} AND F<{k} THEN K=F+{first}")
        });
        first += k;
    }
    let total = first - 1;
    n.lines.push("IF K=0 THEN RETURN".into());
    // Sous-programmes des frames : leurs numéros, puis les ON … GOSUB par
    // tranches qui tiennent dans une ligne.
    let frame_lines: Vec<Vec<String>> = p
        .sprites
        .iter()
        .flat_map(|s| s.frames.iter())
        .map(|f| {
            let mut v = poke_statements(p.dialect, e.buffer, f);
            let last = v.len() - 1;
            if 6 + v[last].len() + 7 <= max
                && statement_tokens(p.dialect, &format!("{}:RETURN", v[last]))
                    <= p.dialect.max_tokens()
            {
                v[last].push_str(":RETURN");
            } else {
                v.push("RETURN".into());
            }
            v
        })
        .collect();
    // Aiguillage : un seul ON K GOSUB s'il tient dans une ligne (numéros de
    // 5 chiffres au plus comptés), sinon des tranches « IF K>a AND K<b THEN
    // ON K-a GOSUB … ».
    let mut chunks: Vec<(usize, usize)> = Vec::new();
    if 6 + "ON K GOSUB ".len() + 6 * total - 1 <= max {
        chunks.push((1, total));
    } else {
        let mut k = 1;
        while k <= total {
            let head = format!("IF K>{} AND K<{} THEN ON K-{} GOSUB ", k - 1, k + 99, k - 1);
            let room = ((max + 1).saturating_sub(6 + head.len()) / 6).max(1);
            let last = (k + room - 1).min(total);
            chunks.push((k, last));
            k = last + 1;
        }
    }
    let switch_first = n.next();
    let call_line = switch_first + n.step * chunks.len() as u32;
    let mut target = call_line + n.step;
    let mut starts = Vec::new();
    for f in &frame_lines {
        starts.push(target);
        target += n.step * f.len() as u32;
    }
    for &(a, b) in &chunks {
        let list: Vec<String> = starts[a - 1..b].iter().map(u32::to_string).collect();
        n.lines.push(if chunks.len() == 1 {
            format!("ON K GOSUB {}", list.join(","))
        } else {
            format!(
                "IF K>{} AND K<{} THEN ON K-{} GOSUB {}",
                a - 1,
                b + 1,
                a - 1,
                list.join(",")
            )
        });
    }
    debug_assert_eq!(n.next(), call_line);
    n.lines.push(format!(
        "CALL POKE({},X,Y):CALL EXEC({}):CALL PEEK({},R):RETURN",
        e.px, e.draw, e.result
    ));
    for f in frame_lines {
        n.lines.extend(f);
    }
    let last = n.start + n.step * (n.lines.len() as u32 - 1);
    if last > p.dialect.max_line() {
        return Err(FormatError::Unsupported(tr!(
            "numérotation : {} lignes de {} en {} dépassent {}",
            n.lines.len(),
            p.start,
            p.step,
            p.dialect.max_line()
        )));
    }
    let mut text = String::new();
    for (i, l) in n.lines.iter().enumerate() {
        let line = format!("{} {l}", n.start + n.step * i as u32);
        if line.len() > max {
            return Err(FormatError::Unsupported(tr!(
                "ligne de {} caractères (ExelBASIC en garde {max}) : « {line} »",
                line.len()
            )));
        }
        text.push_str(&line);
        text.push('\n');
    }
    let (tokens, names) = tokenize(p.dialect, &text)?;
    let variables_end =
        usize::from(p.dialect.program_start()) + tokens.len() + VARIABLE_SIZE * names.0.len() + 1;
    let page = usize::from(layout.page);
    let largest_frame = p
        .sprites
        .iter()
        .flat_map(|s| s.frames.iter().map(Vec::len))
        .max()
        .unwrap_or(0);
    Ok(Some(Generated {
        line_count: n.lines.len(),
        text,
        program: tokens,
        names,
        layout,
        code: program,
        code_bytes,
        entries: e,
        fond,
        shows,
        draw_line: d,
        end_line,
        variables_end: variables_end as u16,
        spare: page.saturating_sub(variables_end + MARGIN + p.reserve),
        overflow: (variables_end + MARGIN + p.reserve).saturating_sub(page),
        largest_frame,
    }))
}

/// Construit le programme (voir le module) : la page la plus haute
/// (moins de rangées de texte) qui laisse [`MARGIN`] octets libres
/// au-dessus des variables.
///
/// # Erreurs
/// Aucun sprite ou frame vide ; frame plus grande que le tampon (`>C800` −
/// adresse du tampon) ; bande trop basse pour le plus haut des sprites, ou
/// programme qui ne laisse aucune place à la page (message avec
/// l'excédent et une piste) ; ligne trop longue, numérotation au-delà de
/// [`MAX_LINE`].
///
/// # Exemple
/// ```
/// use sprite_formats::basic::exl100::{Dialect, Params, SpriteFrames, program};
/// let sprites = [SpriteFrames { name: "A".into(), frames: vec![vec![1, 1, 0, 8, 0, 0xFF, 0, 0]] }];
/// let g = program(&Params {
///     dialect: Dialect::ExelBasic,
///     sprites: &sprites,
///     start: 10,
///     step: 10,
///     example: true,
///     border: 0,
///     title: "DEMO",
///     codes_help: "R",
///     loop_help: "BOUCLE",
///     reserve: 0,
/// })?;
/// assert!(g.text.starts_with("10 REM DEMO\n"));
/// assert!(g.text.contains("CALL EXEC(50432)"));
/// assert_eq!(g.layout.lines + 10 * (g.layout.top_rows + g.layout.bottom_rows), 250);
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    if p.sprites.is_empty() || p.sprites.iter().any(|s| s.frames.is_empty()) {
        return Err(FormatError::Unsupported(tr!("aucune frame à exporter")));
    }
    let tallest = p
        .sprites
        .iter()
        .flat_map(|s| s.frames.iter().map(|f| u32::from(f[1])))
        .max()
        .unwrap_or(0);
    let names_len = 2 + 2 * VARIABLES.len();
    let end = p.dialect.text_page() - names_len as u16 - NAMES_ROOM;
    let mut last = None;
    for rows in 2..=24 {
        let Some(g) = build(p, rows, end)? else {
            continue;
        };
        let fits = g.overflow == 0;
        last = Some(g);
        if fits {
            break;
        }
    }
    let g = last.ok_or_else(|| FormatError::Unsupported(tr!("page mixte impossible")))?;
    if g.overflow > 0 {
        return Err(FormatError::Unsupported(tr!(
            "mémoire vidéo insuffisante : programme BASIC de {} octets en VRAM ; même la plus petite page mixte ({} lignes graphiques) laisse {} octets de trop (réserve de {} octets comprise) ; réduire les frames (option frames), la taille des sprites ou la réserve",
            g.program.len(),
            g.layout.lines,
            g.overflow,
            p.reserve
        )));
    }
    if g.names.table_len() != names_len {
        return Err(FormatError::Unsupported(tr!(
            "table des noms de {} octets au lieu de {names_len}",
            g.names.table_len()
        )));
    }
    let room = usize::from(RAM_END - g.entries.buffer);
    if g.largest_frame > room {
        return Err(FormatError::Unsupported(tr!(
            "frame de {} octets : le tampon de la RAM du TMS7020 (>{:04X} à >C7FF) n'en accepte que {room}, {} de trop ; réduire la taille du sprite",
            g.largest_frame,
            g.entries.buffer,
            g.largest_frame - room
        )));
    }
    if tallest > g.layout.lines {
        return Err(FormatError::Unsupported(tr!(
            "bande graphique de {} lignes (programme BASIC de {} octets en VRAM) : le plus haut sprite en compte {tallest}, {} de trop ; réduire les frames (option frames) ou la hauteur des sprites",
            g.layout.lines,
            g.program.len(),
            tallest - g.layout.lines
        )));
    }
    Ok(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    /// Lignes tapées dans MAME (sondes du 2026-12-14) et octets relus en
    /// VRAM à partir de `>0F00`.
    #[test]
    fn tokenize_matches_the_vram_of_mame() {
        let listing = "10 REM HELLO WORLD
20 ON K GOSUB 100,200,300
30 IF S<0 OR F>255 THEN R=3
40 IF X<>INT(X) THEN 50
50 FOR I=0 TO 10 STEP 2:NEXT I
60 CALL EXEC(50432):CALL PEEK(50433,R)
70 GOTO 70
80 RETURN
90 END
100 STOP
120 IF A>=1 AND B<=2 THEN 10 ELSE 20
";
        let (t, names) = tokenize(Dialect::ExelBasic, listing).unwrap();
        let want = h("80 03 00 B7
            0A 00 10 82 CA 0B 48 45 4C 4C 4F 20 57 4F 52 4C 44 00
            14 00 10 91 20 93 CB 64 00 AD CB C8 00 AD CB 2C 01 00
            1E 00 15 9D 21 B7 C2 00 00 B0 22 B8 C3 41 02 55 AA 23 B6 C2 40 03 00
            28 00 0D 9D 24 B3 DF C0 24 AF AA CB 32 00 00
            32 00 13 9B 25 B6 C2 00 00 AB C2 40 10 AC C2 40 02 00 9C 25 00
            3C 00 21 95 CA 04 45 58 45 43 C0 C4 42 05 04 32 AF 00 95 CA 04 50 45 45 4B C0 C4 42 05 04 33 AD 23 AF 00
            46 00 06 92 CB 46 00 00
            50 00 03 94 00
            5A 00 03 86 00
            64 00 03 85 00
            78 00 17 9D 26 B5 C2 40 01 B1 27 B4 C2 40 02 AA CB 0A 00 00 9E CB 14 00 00
            FF 7F 03 86 00");
        assert_eq!(t, want);
        assert_eq!(names.0, ["K", "S", "F", "R", "X", "I", "A", "B"]);
        // Programme de la sonde 5 (CALL POKE, GOSUB, ON … GOSUB, FOR).
        let (t, _) = tokenize(
            Dialect::ExelBasic,
            "10 CALL POKE(50432,1,2,3)\n20 A=1:B=2:C=3\n30 GOSUB 100\n",
        )
        .unwrap();
        assert_eq!(
            &t[4..],
            h("0A 00 1C 95 CA 04 50 4F 4B 45 C0 C4 42 05 04 32 AD C2 40 01 AD C2 40 02 AD C2 40 03 AF 00
               14 00 13 20 B6 C2 40 01 00 21 B6 C2 40 02 00 22 B6 C2 40 03 00
               1E 00 06 93 CB 64 00 00
               FF 7F 03 86 00")
        );
    }

    /// Programme tapé sous ExelBASIC+ dans DCExel 2024.05.12 (lignes
    /// `170`, 118 octets, et `32767` refusées), relu dans l'état sauvé par
    /// l'émulateur : en `>0FDD`, octet pour octet.
    #[test]
    fn tokenize_matches_the_vram_of_exelbasic_plus() {
        let abc = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
        let listing = format!(
            "10 REM HELLO WORLD
20 ON K GOSUB 100,200,300
30 IF S<0 OR F>255 THEN R=3
40 IF X<>INT(X) THEN 50
50 FOR I=0 TO 10 STEP 2:NEXT I
60 CALL EXEC(50432):CALL PEEK(50433,R)
70 GOTO 70
80 RETURN
90 END
100 STOP
120 IF A>=1 AND B<=2 THEN 10 ELSE 20
130 PRINT A+B-C*D/E;
140 A=0:B=100:C=255:D=50432
150 REM {abc}{abc}{}Z
160 CALL POKE(1,{})
32766 END
",
            &abc[..19],
            vec!["0"; 26].join(",")
        );
        let (t, names) = tokenize(Dialect::ExelBasicPlus, &listing).unwrap();
        let mut want = h("80 03 01 B0
            0A 00 10 82 CA 0B 48 45 4C 4C 4F 20 57 4F 52 4C 44 00
            14 00 10 91 20 93 CB 64 00 AD CB C8 00 AD CB 2C 01 00
            1E 00 15 9D 21 B7 C2 00 00 B0 22 B8 C3 41 02 55 AA 23 B6 C2 40 03 00
            28 00 0D 9D 24 B3 DF C0 24 AF AA CB 32 00 00
            32 00 13 9B 25 B6 C2 00 00 AB C2 40 10 AC C2 40 02 00 9C 25 00
            3C 00 21 95 CA 04 45 58 45 43 C0 C4 42 05 04 32 AF 00 95 CA 04 50 45 45 4B C0 C4 42 05 04 33 AD 23 AF 00
            46 00 06 92 CB 46 00 00
            50 00 03 94 00
            5A 00 03 86 00
            64 00 03 85 00
            78 00 17 9D 26 B5 C2 40 01 B1 27 B4 C2 40 02 AA CB 0A 00 00 9E CB 14 00 00
            82 00 0D 8A 26 BA 27 BB 28 BC 29 BD 2A AE 00
            8C 00 1C 26 B6 C2 00 00 00 27 B6 C2 41 01 00 28 B6 C3 41 02 55 00 29 B6 C4 42 05 04 32 00
            96 00 4D 82 CA 48");
        want.extend(abc.bytes().chain(abc.bytes()).chain(abc[..19].bytes()));
        want.extend(h("5A 00 A0 00 76 95 CA 04 50 4F 4B 45 C0 C2 40 01"));
        for _ in 0..26 {
            want.extend(h("AD C2 00 00"));
        }
        want.extend(h("AF 00 FE 7F 03 86 00 FF 7F 03 86 00"));
        assert_eq!(t, want);
        // Table des noms relue sous >77FE : 2B, puis E, D, C, B, A, I, X,
        // R, F, S, K (longueur 1, lettre | >80, de bas en haut), 00.
        assert_eq!(
            names.0,
            ["K", "S", "F", "R", "X", "I", "A", "B", "C", "D", "E"]
        );
        assert_eq!(names.table_len(), 24);
        assert_eq!(Dialect::ExelBasicPlus.program_start(), 0x0FDD);
        assert_eq!(Dialect::ExelBasicPlus.text_page(), 0x77FE);
    }

    #[test]
    fn numbers_match_the_rom() {
        for (n, want) in [
            (5, "C2 40 05"),
            (99, "C2 40 99"),
            (100, "C2 41 01"),
            (255, "C3 41 02 55"),
            (65535, "C4 42 06 55 35"),
            (123456, "C4 42 12 34 56"),
        ] {
            assert_eq!(number(n), h(want), "{n}");
        }
    }

    #[test]
    fn crunch_refuses_what_it_does_not_know() {
        let mut names = Names::default();
        for bad in ["PRINT 1.5", "LET A=1", "A=\"X", "A=1&2", "CALL"] {
            assert!(
                crunch(Dialect::ExelBasic, bad, &mut names).is_err(),
                "{bad}"
            );
        }
        assert!(tokenize(Dialect::ExelBasic, "20 END\n10 END\n").is_err());
        assert!(tokenize(Dialect::ExelBasic, "32767 END\n").is_err());
    }

    /// `Err 27` (DCExel 2024.05.12 et MAME 0.264) : 117 octets tokenisés
    /// acceptés, 118 refusés, pour un `CALL POKE` comme pour une
    /// affectation ; les `CALL POKE` générés restent en deçà.
    #[test]
    fn lines_respect_the_err_27_limit() {
        let zeros = |n: usize| vec!["0"; n].join(",");
        let len = |body: &str| {
            crunch(Dialect::ExelBasic, body, &mut Names::default())
                .unwrap()
                .len()
        };
        assert_eq!(len(&format!("CALL POKE(1,{})", zeros(26))), 117);
        assert_eq!(len(&format!("CALL POKE(1,111,{})", zeros(25))), 118);
        let ones =
            |k: usize, j: usize| format!("A={}", [vec!["1"; k], vec!["111"; j]].concat().join("+"));
        assert_eq!(len(&ones(25, 3)), 117);
        assert_eq!(len(&ones(29, 0)), 118);
        assert!(tokenize(Dialect::ExelBasic, &format!("3 CALL POKE(1,{})", zeros(26))).is_ok());
        let err = tokenize(
            Dialect::ExelBasic,
            &format!("4 CALL POKE(1,111,{})", zeros(25)),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("118") && err.contains("Err 27"), "{err}");
        // Une frame noire opaque : que des zéros (29 tiendraient dans
        // 80 caractères, 25 seulement dans les jetons à cette adresse).
        let lines = poke_statements(Dialect::ExelBasic, 0xC5F9, &[0; 300]);
        assert!(
            lines.iter().all(|l| len(l) <= 117 && 6 + l.len() <= 80),
            "{lines:?}"
        );
        assert_eq!(
            lines.iter().map(|l| l.matches(',').count()).sum::<usize>(),
            300
        );
        assert_eq!(lines[0].matches(',').count(), 25);
    }

    #[test]
    fn layout_and_page() {
        let l = Layout::new(6, 0x77F0, 0).unwrap();
        assert_eq!((l.top_rows, l.lines, l.bottom_rows), (3, 190, 3));
        assert_eq!(l.bytes(), 6 * 82 + 190 * 122);
        assert_eq!(u32::from(l.page) + l.bytes(), 0x77F0);
        let page = l.page_bytes(|g, y| background(8, g, y));
        assert_eq!(page.len() as u32, l.bytes());
        // Fin de la 3ᵉ rangée de texte : C/G = 1 ; dernière ligne : 0.
        assert_eq!(page[3 * 82 - 2], CG_BIT);
        let last_line = 3 * 82 + 189 * 122;
        assert_eq!(page[last_line + 120], 0);
        assert_eq!(page[last_line - 2], CG_BIT);
        assert_eq!(&page[..2], &BLANK);
        assert!(Layout::new(1, 0x77F0, 0).is_none());
        assert!(Layout::new(25, 0x77F0, 0).is_none());
    }

    #[test]
    fn code_assembles_and_fits() {
        let l = Layout::new(6, 0x77F0, 0).unwrap();
        let p = code(&l).unwrap();
        let bytes = p.assemble().unwrap();
        let e = entries(&p).unwrap();
        assert_eq!(e.draw, ORG);
        assert_eq!(e.buffer, e.init);
        assert!(e.buffer - ORG < 260, ">{:04X}", e.buffer);
        assert!(bytes.len() < 460, "{} octets", bytes.len());
        assert_eq!(e.result, e.px + 2);
        assert_eq!(e.fond, e.px + 3);
        let listing = p.mame_listing().unwrap();
        assert!(listing.iter().any(|(_, t)| t.starts_with("STA @>")));
    }

    fn frames(n: usize, g: u8, h: u8) -> Vec<Vec<u8>> {
        (0..n)
            .map(|k| {
                let mut f = vec![g, h, 0, g * 8];
                f.extend((0..4 * usize::from(g) * usize::from(h)).map(|i| (i + k) as u8));
                f
            })
            .collect()
    }

    fn params(sprites: &[SpriteFrames]) -> Params<'_> {
        Params {
            dialect: Dialect::ExelBasic,
            sprites,
            start: 10,
            step: 10,
            example: true,
            border: 0,
            title: "TEST",
            codes_help: "R=0 AFFICHE",
            loop_help: "BOUCLE FINALE EN LIGNE",
            reserve: 64,
        }
    }

    #[test]
    fn program_lines_and_memory() {
        let sprites = [
            SpriteFrames {
                name: "A".into(),
                frames: frames(2, 2, 16),
            },
            SpriteFrames {
                name: "B".into(),
                frames: frames(1, 1, 8),
            },
        ];
        let g = program(&params(&sprites)).unwrap();
        assert!(g.text.lines().all(|l| l.len() <= MAX_TEXT_LINE));
        assert_eq!(g.names.0, VARIABLES);
        assert!(
            g.text
                .contains(&format!("{} GOTO {}\n", g.end_line, g.end_line))
        );
        assert!(g.text.contains("IF S=0 AND F<2 THEN K=F+1\n"));
        assert!(g.text.contains("IF S=1 AND F=0 THEN K=3\n"));
        assert!(g.text.contains(" ON K GOSUB "));
        assert_eq!(g.shows.len(), 3);
        assert!(g.spare < 1138 + 1);
        assert_eq!(
            usize::from(g.variables_end) + MARGIN + 64 + g.spare,
            usize::from(g.layout.page)
        );
        let (t, _) = tokenize(Dialect::ExelBasic, &g.text).unwrap();
        assert_eq!(t, g.program);
        // Plus de 13 frames : aiguillage en tranches.
        let many = [SpriteFrames {
            name: "M".into(),
            frames: frames(20, 1, 4),
        }];
        let g = program(&params(&many)).unwrap();
        assert!(g.text.contains("IF K>0 AND K<"));
        assert!(g.text.lines().all(|l| l.len() <= MAX_TEXT_LINE));
    }

    #[test]
    fn program_refuses_what_does_not_fit() {
        let big = [SpriteFrames {
            name: "G".into(),
            frames: frames(1, 6, 40),
        }];
        let e = program(&params(&big)).unwrap_err().to_string();
        assert!(e.contains("de trop"), "{e}");
        let tall = [SpriteFrames {
            name: "T".into(),
            frames: frames(30, 1, 60),
        }];
        let e = program(&params(&tall)).unwrap_err().to_string();
        assert!(e.contains("de trop"), "{e}");
    }
}
