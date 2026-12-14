//! Matra Alice 32 et Alice 90 : programme **Micro Color BASIC 1.0**
//! (celui du TRS-80 MC-10) qui charge les caractères redéfinis dans
//! l'EF9345 et dessine les sprites **sans code machine**, par des `POKE`
//! dans les registres du processeur vidéo (`alice-basic`, ADR-093).
//!
//! ## Ce que la machine offre
//!
//! Faits mesurés dans MAME 0.264 (pilotes `alice32` et `alice90`, ROM de
//! l'utilisateur lues en place) par les sondes de `sprite-verify alice`
//! (section `[alice-basic]` de `docs/hardware/verification.md`) :
//!
//! - le BASIC n'a **aucune instruction** pour l'EF9345 (table des mots-clés
//!   de la ROM, en `$E045` : 73 mots, jetons `$80` à `$C8`, ceux du MC-10 ;
//!   ni `&H`, ni `ELSE`, ni `'`) : tout passe par `POKE` dans R0–R7
//!   (`$BF20`–`$BF27`, 48928 à 48935) et par l'accès à `$BF28` (48936) qui
//!   lance la commande écrite (bit `XQR` de l'adresse) ;
//! - `&H10` est refusé (`?SN ERROR`) : nombres en **décimal** ;
//! - `CLEAR n,h` existe : `MEMSIZ` (`$A1`) = `h − 1`, `FRETOP` (`$9B`) =
//!   `MEMSIZ − n`, pile du 6803 juste sous `FRETOP` ;
//! - variables du BASIC en page 0 : `TXTTAB` `$93` (= `$3346`, fixe),
//!   `VARTAB` `$95`, `ARYTAB` `$97`, `ARYEND` `$99`, `FRETOP` `$9B`,
//!   `MEMSIZ` `$A1` (`$4FFE`, `$8FFE` ou `$AFFE` au démarrage selon la RAM),
//!   `CURLIN` `$E2` (`$FFFF` en mode direct) ;
//! - une ligne tapée garde ses **127 premiers caractères** (numéro compris) ;
//!   numéros de 0 à **63 999** (`64000 END` : `?SN ERROR`) ;
//! - pendant l'exécution d'un programme qui n'affiche rien, la ROM
//!   **n'écrit pas** dans l'EF9345 (0 écriture en 1 s de `10 GOTO 10`) ;
//!   `PRINT` repositionne lui-même le pointeur de l'EF9345 : un `PRINT`
//!   après des `POKE` dans les registres s'affiche à sa place ; le
//!   défilement du texte se fait par recopie (`ROR` reste à `$08`) ;
//! - programme en mémoire : pour chaque ligne, adresse de la suivante (2
//!   octets, poids fort d'abord), numéro (2 octets), texte **tokenisé**
//!   (mots-clés remplacés par leur jeton à toute position hors des chaînes,
//!   des `REM` et des `DATA` jusqu'au `:` ; `?` = `PRINT` ; espaces
//!   conservés sauf ceux qui suivent le numéro), `$00` ; fin = deux octets
//!   nuls ;
//! - `CSAVE` écrit un en-tête de 15 octets (nom sur 8, type 0, drapeaux 0
//!   et 0, `$0000`, puis la **longueur du programme** sur 2 octets) et la
//!   mémoire de `TXTTAB` à `VARTAB − 1` (voir [`crate::native::alice::c10_basic`]).
//!
//! ## Technique retenue (sans code machine)
//!
//! `CLEAR 100,B−1` protège un bloc de RAM `B` collé sous le `MEMSIZ` de
//! départ (table des sprites puis frames `.alf`, voir [`block`]) ; `DOR`
//! (`IND` `$84`) et `ROR` (`IND` `$87`, valeur `$08` du BASIC) écrits par
//! `POKE 48929,v:POKE 48936,$84` ; les caractères sont lus dans des
//! `DATA` décimales (R6, R7, 10 tranches) et écrits par la commande `OCT`
//! (`$30`, 48) ; les frames sont recopiées par `POKE` dans le bloc ; une
//! **somme de contrôle** couvre toutes les `DATA`. Le sous-programme
//! d'affichage (`S`, `F`, `X`, `Y` → `R`) lit la frame dans le bloc et
//! écrit chaque cellule opaque par `KRF` (`$00`) : R1, R2, R3 (C, B, A), R6
//! (tampon `Y + 8`), R7 (colonne).
//!
//! Pas d'attente de `BUSY` : la commande la plus longue employée (`KRF`,
//! `OCT` : 4 µs ; plus 104 µs de suspension au pire, tableau 4 et note 4 de
//! la fiche) est bien plus courte que le temps qui sépare deux `POKE` du
//! BASIC : écart minimal mesuré dans MAME entre l'accès à `$BF28` et
//! l'accès suivant aux registres, sur toutes les exécutions de
//! `sprite-verify alice-basic`, **7,25 ms** (section `[alice-basic]`).

use crate::error::FormatError;
use crate::native::alice::Memory;
use sprite_hardware::ef9345::CellKind;
use sprite_hardware::profiles::alice::Sets;
use sprite_i18n::tr;

/// Plus grand numéro de ligne du BASIC (mesuré : `64000 END` est refusé).
pub const MAX_LINE: u32 = 63_999;

/// Longueur maximale (numéro compris) d'une ligne produite : le BASIC garde
/// les 127 premiers caractères d'une ligne tapée (mesuré dans MAME).
pub const MAX_TEXT_LINE: usize = 127;

/// Adresse du programme BASIC (`TXTTAB`), la même sur toutes les Alice.
pub const TXTTAB: u16 = 0x3346;

/// Octets réservés aux chaînes (`CLEAR 100,…` : valeur du démarrage).
pub const STRING_SPACE: u32 = 100;

/// Marge laissée entre les variables et la pile du BASIC (une boucle `FOR`
/// y range environ 16 octets, un `GOSUB` 5 ; le programme en imbrique au
/// plus trois, plus l'évaluation des expressions).
pub const STACK_MARGIN: usize = 256;

/// Variables simples du programme (`A`, `B`, `C`, `F`, `H`, `I`, `J`, `K`,
/// `P`, `R`, `S`, `T`, `V`, `W`, `X`, `Y`), 7 octets chacune.
pub const VARIABLES: usize = 16;

/// Tableau `Q(7)` de l'exemple : nom (2), longueur (2), dimensions (1 + 2),
/// 8 valeurs de 5 octets.
pub const EXAMPLE_ARRAY: usize = 47;

/// Registre R0 de l'EF9345 (`$BF20`) ; R1 à R7 suivent.
pub const R0: u32 = 0xBF20;

/// Accès qui lance la commande écrite (R0 avec `XQR`, `$BF28`).
pub const EXEC: u32 = 0xBF28;

// ---------------------------------------------------------------------------
// Jetons
// ---------------------------------------------------------------------------

/// Mots-clés, jetons `$80` à `$C8` dans l'ordre (table de la ROM en
/// `$E045`, relue dans la mémoire de MAME ; celle du MC-10).
pub const KEYWORDS: [&str; 73] = [
    "FOR", "GOTO", "GOSUB", "REM", "IF", "DATA", "PRINT", "ON", "INPUT", "END", "NEXT", "DIM",
    "READ", "LET", "RUN", "RESTORE", "RETURN", "STOP", "POKE", "CONT", "LIST", "CLEAR", "NEW",
    "CLOAD", "CSAVE", "LLIST", "LPRINT", "SET", "RESET", "CLS", "SOUND", "EXEC", "SKIPF", "TAB(",
    "TO", "THEN", "NOT", "STEP", "OFF", "+", "-", "*", "/", "^", "AND", "OR", ">", "=", "<", "SGN",
    "INT", "ABS", "USR", "RND", "SQR", "LOG", "EXP", "SIN", "COS", "TAN", "PEEK", "LEN", "STR$",
    "VAL", "ASC", "CHR$", "LEFT$", "RIGHT$", "MID$", "POINT", "VARPTR", "INKEY$", "MEM",
];

const TOK_REM: u8 = 0x83;
const TOK_DATA: u8 = 0x85;
const TOK_PRINT: u8 = 0x86;

/// Tokenise une ligne tapée `"numéro texte"` comme la ROM : numéro, espaces
/// qui le suivent sautés, puis chaque mot-clé (première correspondance dans
/// l'ordre de la table, à toute position hors des chaînes) remplacé par son
/// jeton ; texte des chaînes, des `REM` et des `DATA` (jusqu'au `:`)
/// conservé ; `?` = `PRINT`. Retourne le numéro et le corps (sans le `$00`
/// final).
///
/// ```
/// use sprite_formats::basic::alice::crunch;
/// let (n, body) = crunch("30 GOTO 30").unwrap();
/// assert_eq!((n, body), (30, vec![0x81, b' ', b'3', b'0']));
/// assert_eq!(crunch("5 R=PEEK(7)").unwrap().1, b"R\xAF\xBC(7)".to_vec());
/// ```
///
/// # Erreurs
/// Numéro absent ou au-delà de [`MAX_LINE`], ligne de plus de
/// [`MAX_TEXT_LINE`] caractères, caractère non ASCII ou minuscule.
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
    let mut i = digits;
    while bytes.get(i) == Some(&b' ') {
        i += 1;
    }
    let mut out = Vec::new();
    let (mut string, mut data, mut rem) = (false, false, false);
    while i < bytes.len() {
        let c = bytes[i];
        if rem {
            out.push(c);
            i += 1;
            continue;
        }
        if c == b'"' {
            string = !string;
        }
        if string || (data && c != b':') || c == b'"' {
            out.push(c);
            i += 1;
            continue;
        }
        data = false;
        if c == b'?' {
            out.push(TOK_PRINT);
            i += 1;
            continue;
        }
        match KEYWORDS
            .iter()
            .position(|k| bytes[i..].starts_with(k.as_bytes()))
        {
            Some(k) => {
                let tok = 0x80 + k as u8;
                rem = tok == TOK_REM;
                data = tok == TOK_DATA;
                out.push(tok);
                i += KEYWORDS[k].len();
            }
            None => {
                out.push(c);
                i += 1;
            }
        }
    }
    Ok((number, out))
}

/// Mémoire du programme tapé `listing` (une ligne numérotée par ligne de
/// texte, numéros croissants) rangé à partir de `txttab` : lignes
/// (adresse de la suivante, numéro, corps, `$00`), puis deux octets nuls
/// (de `TXTTAB` à `VARTAB` − 1).
///
/// ```
/// use sprite_formats::basic::alice::{TXTTAB, tokenize};
/// let m = tokenize("10 END\n", TXTTAB).unwrap();
/// assert_eq!(m, vec![0x33, 0x4C, 0, 10, 0x89, 0, 0, 0]);
/// ```
///
/// # Erreurs
/// Ligne refusée par [`crunch`], numéros non croissants, programme de plus
/// de 64 Kio.
pub fn tokenize(listing: &str, txttab: u16) -> Result<Vec<u8>, FormatError> {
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
        let next = usize::from(txttab) + out.len() + 5 + body.len();
        let next = u16::try_from(next)
            .map_err(|_| FormatError::Unsupported(tr!("programme au-delà de 64 Kio")))?;
        out.extend(next.to_be_bytes());
        out.extend((number as u16).to_be_bytes());
        out.extend(body);
        out.push(0);
    }
    out.extend([0, 0]);
    Ok(out)
}

// ---------------------------------------------------------------------------
// Mémoire et bloc des frames
// ---------------------------------------------------------------------------

/// `MEMSIZ` au démarrage (mesuré dans MAME) : dernier octet que le bloc
/// peut occuper.
pub fn memsize(memory: Memory) -> u16 {
    match memory {
        Memory::K8 => 0x4FFE,
        Memory::K24 => 0x8FFE,
        Memory::K32 => 0xAFFE,
    }
}

/// Frames encodées (`.alf` de `alice-chars`) d'un sprite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteFrames {
    /// Nom (ASCII, manifeste).
    pub name: String,
    /// Frames encodées (W, H en cellules, puis C, B, A par cellule).
    pub frames: Vec<Vec<u8>>,
}

/// Taille de la table : N, deux octets par sprite, deux par frame.
fn table_len(sprites: &[SpriteFrames]) -> usize {
    1 + 2 * sprites.len() + 2 * sprites.iter().map(|s| s.frames.len()).sum::<usize>()
}

/// Taille du bloc : table et frames.
pub fn block_len(sprites: &[SpriteFrames]) -> usize {
    table_len(sprites)
        + sprites
            .iter()
            .flat_map(|s| s.frames.iter().map(Vec::len))
            .sum::<usize>()
}

/// Bloc de RAM lu par le sous-programme d'affichage, chargé en `base` :
/// nombre de sprites `N`, nombre de frames de chaque sprite, rang de sa
/// première frame, **adresse absolue** de chaque frame (2 octets, poids
/// fort d'abord, lue par `256*PEEK(P)+PEEK(P+1)`), puis les frames.
///
/// # Erreurs
/// Aucun sprite, sprite sans frame, plus de 255 sprites ou de 255 frames en
/// tout, bloc au-delà de 64 Kio.
///
/// # Exemple
/// ```
/// use sprite_formats::basic::alice::{SpriteFrames, block, block_len};
/// let s = [SpriteFrames { name: "A".into(), frames: vec![vec![1, 1, 0, 0x80, 0x11]] }];
/// let b = block(&s, 0x4000).unwrap();
/// assert_eq!(b.len(), block_len(&s));
/// // N, frames, rang, adresse $4005, puis la frame.
/// assert_eq!(b, vec![1, 1, 0, 0x40, 0x05, 1, 1, 0, 0x80, 0x11]);
/// ```
pub fn block(sprites: &[SpriteFrames], base: u16) -> Result<Vec<u8>, FormatError> {
    let total: usize = sprites.iter().map(|s| s.frames.len()).sum();
    if sprites.is_empty() || sprites.len() > 255 || total > 255 {
        return Err(FormatError::Unsupported(tr!(
            "{} sprite(s) et {total} frame(s) : 1 à 255 de chaque attendus",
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
    if usize::from(base) + len > 0x1_0000 {
        return Err(FormatError::Unsupported(tr!(
            "bloc de {len} octets en {base} : au-delà de 65 535"
        )));
    }
    let mut out = vec![sprites.len() as u8];
    out.extend(sprites.iter().map(|s| s.frames.len() as u8));
    let mut first = 0usize;
    for s in sprites {
        out.push(first as u8);
        first += s.frames.len();
    }
    let mut at = usize::from(base) + out.len() + 2 * total;
    for f in sprites.iter().flat_map(|s| &s.frames) {
        out.extend((at as u16).to_be_bytes());
        at += f.len();
    }
    for f in sprites.iter().flat_map(|s| &s.frames) {
        out.extend_from_slice(f);
    }
    debug_assert_eq!(out.len(), len);
    Ok(out)
}

// ---------------------------------------------------------------------------
// Programme
// ---------------------------------------------------------------------------

/// Affichage d'une frame par le programme d'exemple :
/// `S=s:F=f:X=x:Y=y:GOSUB d`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Show {
    /// N° de sprite.
    pub sprite: u8,
    /// N° de frame.
    pub frame: u8,
    /// Colonne (0 à 39).
    pub col: u8,
    /// Rangée du bulk (0 à 23).
    pub row: u8,
}

/// Positions de l'exemple (`sizes` = largeur et hauteur en cellules,
/// nombre de frames de chaque sprite) : chaque frame de chaque sprite, de
/// gauche à droite à partir de la cellule (1, 1), une colonne d'écart,
/// rangée de copies suivante (une rangée d'écart) quand la ligne est
/// pleine ; arrêt à la première copie qui ne tient plus.
///
/// ```
/// use sprite_formats::basic::alice::placements;
/// let p = placements(&[(4, 2, 2), (30, 3, 1)]);
/// assert_eq!(p.iter().map(|s| (s.col, s.row)).collect::<Vec<_>>(), vec![(1, 1), (6, 1), (1, 4)]);
/// ```
pub fn placements(sizes: &[(u32, u32, usize)]) -> Vec<Show> {
    // Marge d'une cellule à gauche et en haut, sauf pour un sprite qui ne
    // tiendrait pas autrement.
    let left = |w: u32| u32::from(w <= 39);
    let mut out = Vec::new();
    let (mut col, mut top, mut band) = (None::<u32>, 1u32, 0u32);
    for (s, &(w, h, n)) in sizes.iter().enumerate() {
        for f in 0..n {
            let mut c = col.unwrap_or_else(|| left(w));
            if c + w > 40 {
                top += band + 1;
                band = 0;
                c = left(w);
            }
            let r = if out.is_empty() && top + h > 24 {
                0
            } else {
                top
            };
            if c + w > 40 || r + h > 24 {
                return out;
            }
            out.push(Show {
                sprite: s as u8,
                frame: f as u8,
                col: c as u8,
                row: r as u8,
            });
            top = r;
            band = band.max(h);
            col = Some(c + w + 1);
        }
    }
    out
}

/// Paramètres du programme.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Jeux du mode (`DOR`, octet B du caractère vide, sorte de cellule).
    pub sets: Sets,
    /// Mémoire visée (bloc sous [`memsize`]).
    pub memory: Memory,
    /// Table des caractères `.alc` (N sur 2 octets puis 12 octets par
    /// caractère : R6, R7, 10 tranches).
    pub chars: &'a [u8],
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
    /// Ligne `REM` d'aide sur les codes rendus, après celle de l'appel.
    pub codes_help: &'a str,
    /// Message affiché si la RAM de la machine est plus petite que celle de
    /// l'option `memoire` (24 ou 32 Ko).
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
    /// Mémoire du programme rangé en [`TXTTAB`] (contenu de la cassette).
    pub program: Vec<u8>,
    /// Adresse du bloc (`B`).
    pub base: u16,
    /// Bloc des frames.
    pub block: Vec<u8>,
    /// Nombre de caractères chargés.
    pub glyphs: usize,
    /// Somme de toutes les valeurs des `DATA` (`C`).
    pub checksum: u32,
    /// Première ligne du sous-programme d'affichage (`GOSUB`).
    pub draw_line: u32,
    /// Ligne de la boucle finale (exemple) ou de `END`.
    pub end_line: u32,
    /// Première ligne `DATA`.
    pub data_line: u32,
    /// Octets libres entre la fin des variables + [`STACK_MARGIN`] et
    /// l'espace des chaînes.
    pub spare: usize,
}

/// Lignes `DATA` des valeurs `values`, numérotées à partir de `first` de
/// `step` en `step`, chacune d'au plus [`MAX_TEXT_LINE`] caractères.
fn data_lines(values: &[u8], first: u32, step: u32) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = Vec::new();
    let mut cur = String::new();
    for v in values {
        let v = v.to_string();
        let number = first + step * out.len() as u32;
        let head = format!("{number} DATA ").len();
        if !cur.is_empty() && head + cur.len() + 1 + v.len() > MAX_TEXT_LINE {
            out.push((number, format!("DATA {}", std::mem::take(&mut cur))));
        }
        if !cur.is_empty() {
            cur.push(',');
        }
        cur.push_str(&v);
    }
    if !cur.is_empty() {
        let number = first + step * out.len() as u32;
        out.push((number, format!("DATA {cur}")));
    }
    out
}

/// Registres de l'EF9345 vus du BASIC (R`r` = `48928 + r`).
const fn reg(r: u32) -> u32 {
    R0 + r
}

/// Construit le programme, le bloc et la mémoire tokenisée (voir le
/// module).
///
/// # Erreurs
/// Bloc invalide ([`block`]), table des caractères tronquée, numérotation
/// au-delà de [`MAX_LINE`], ligne trop longue, ou programme et bloc qui ne
/// tiennent pas dans la mémoire visée (programme en [`TXTTAB`], variables
/// et [`STACK_MARGIN`] octets de pile sous les [`STRING_SPACE`] octets des
/// chaînes, eux-mêmes sous le bloc).
///
/// # Exemple
/// ```
/// use sprite_formats::basic::alice::{Params, SpriteFrames, memsize, program};
/// use sprite_formats::native::alice::Memory;
/// use sprite_hardware::profiles::alice::sets_of;
/// let chars = [0, 1, 0x20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// let sprites = [SpriteFrames { name: "A".into(), frames: vec![vec![1, 1, 0, 0x80, 0x11]] }];
/// let g = program(&Params {
///     sets: sets_of("sw-bichrome").unwrap(),
///     memory: Memory::K8,
///     chars: &chars,
///     sprites: &sprites,
///     start: 10,
///     step: 10,
///     example: None,
///     title: "DEMO",
///     codes_help: "R",
///     memory_message: "RAM",
///     data_message: "DATA",
/// })?;
/// assert_eq!(usize::from(g.base) + g.block.len() - 1, usize::from(memsize(Memory::K8)));
/// assert!(g.text.contains(&format!("CLEAR 100,{}\n", g.base - 1)));
/// assert!(g.text.contains("POKE 48929,52:POKE 48936,132"));
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let sprites_len = block_len(p.sprites);
    let top = usize::from(memsize(p.memory));
    let hint = || match p.memory {
        Memory::K8 => tr!(
            "réduire les frames (option frames) ou viser plus de mémoire (memoire=24 avec l'extension de 16 Ko, memoire=32 sur l'Alice 90)"
        ),
        Memory::K24 => tr!("réduire les frames (option frames) ou viser l'Alice 90 (memoire=32)"),
        Memory::K32 => tr!("réduire les frames (option frames)"),
    };
    let base = (top + 1)
        .checked_sub(sprites_len)
        .filter(|&b| b > usize::from(TXTTAB))
        .ok_or_else(|| {
            FormatError::Unsupported(tr!(
                "bloc des frames de {sprites_len} octets : ne tient pas sous {top} ; {}",
                hint()
            ))
        })? as u16;
    let block = block(p.sprites, base)?;
    let glyph_bytes = p
        .chars
        .get(2..)
        .filter(|g| g.len().is_multiple_of(12) && !g.is_empty())
        .ok_or_else(|| FormatError::Corrupt(tr!("table des caractères Alice tronquée")))?;
    let glyphs = glyph_bytes.len() / 12;
    let values: Vec<u8> = glyph_bytes.iter().chain(&block).copied().collect();
    let checksum: u32 = values.iter().map(|&b| u32::from(b)).sum();

    // Lignes, avant numérotation : `None` = boucle finale `N GOTO N`.
    let mut head: Vec<Option<String>> = vec![Some(format!("REM {}", p.title))];
    // Ligne d'aide sur l'appel : complétée quand le numéro du
    // sous-programme est connu.
    head.push(None);
    head.push(Some(format!("REM {}", p.codes_help)));
    if p.memory != Memory::K8 {
        // MEMSIZ ($A1) mesuré par la ROM au démarrage : plus bas que B − 2
        // si la RAM visée manque (après le CLEAR qui suit, il vaut B − 2 :
        // un second RUN passe).
        head.push(Some(format!(
            "IF PEEK(161)*256+PEEK(162)<{} THEN PRINT \"{}\":END",
            base - 2,
            p.memory_message
        )));
    }
    head.push(Some(format!("CLEAR {STRING_SPACE},{}", base - 1)));
    head.push(Some(format!("B={base}:C=0")));
    head.push(Some(format!(
        "POKE {},{}:POKE {EXEC},132:POKE {},8:POKE {EXEC},135",
        reg(1),
        p.sets.dor,
        reg(1)
    )));
    head.push(Some(format!(
        "FOR K=1 TO {glyphs}:READ A,P:POKE {},A:C=C+A+P",
        reg(6)
    )));
    head.push(Some(format!(
        "FOR T=P TO P+36 STEP 4:READ V:POKE {},V:POKE {},T:POKE {EXEC},48:C=C+V:NEXT T,K",
        reg(1),
        reg(7)
    )));
    head.push(Some(format!(
        "FOR I=0 TO {}:READ V:POKE B+I,V:C=C+V:NEXT I",
        block.len() - 1
    )));
    head.push(Some(format!(
        "IF C<>{checksum} THEN PRINT \"{}\":END",
        p.data_message
    )));
    match p.example {
        Some(shows) => {
            head.push(Some(match p.sets.kind {
                CellKind::Bichrome => "DIM Q(7):FOR K=0 TO 7:Q(K)=17*K:NEXT K".to_owned(),
                CellKind::Quadrichrome => {
                    "DIM Q(7):V=1:FOR K=0 TO 7:Q(K)=V:V=V+V:NEXT K".to_owned()
                }
            }));
            head.push(Some(format!(
                "POKE {},{}:POKE {},{}:FOR J=0 TO 24:Y=J+7:IF J=0 THEN Y=0",
                reg(1),
                crate::native::alice::BLANK_CODE,
                reg(2),
                p.sets.b_bytes.first().copied().unwrap_or(0)
            )));
            head.push(Some(format!(
                "POKE {},Y:POKE {},0:FOR I=0 TO 39:POKE {},Q((I+J) AND 7):POKE {EXEC},1:NEXT I,J",
                reg(6),
                reg(7),
                reg(3)
            )));
            // Appels : complétés plus bas avec le numéro du sous-programme.
            head.extend(shows.iter().map(|_| None));
            head.push(None);
        }
        None => head.push(Some("END".into())),
    }
    let number_of = |i: usize| p.start + p.step * i as u32;
    let draw_index = head.len();
    let d = number_of(draw_index);
    let skip = number_of(draw_index + 7);
    let sub = [
        "R=3:IF S<0 OR F<0 OR X<0 OR Y<0 OR S<>INT(S) OR F<>INT(F) OR X<>INT(X) OR Y<>INT(Y) THEN RETURN".to_owned(),
        "R=2:IF S>=PEEK(B) THEN RETURN".to_owned(),
        "IF F>=PEEK(B+1+S) THEN RETURN".to_owned(),
        "P=B+1+2*PEEK(B)+2*(PEEK(B+1+PEEK(B)+S)+F):P=256*PEEK(P)+PEEK(P+1)".to_owned(),
        "W=PEEK(P):H=PEEK(P+1):R=1:IF X+W>40 OR Y+H>24 THEN RETURN".to_owned(),
        format!(
            "FOR J=Y+8 TO Y+H+7:POKE {},J:FOR I=X TO X+W-1:P=P+3:IF PEEK(P)=0 THEN {skip}",
            reg(6)
        ),
        format!(
            "POKE {},PEEK(P-1):POKE {},PEEK(P):POKE {},PEEK(P+1):POKE {},I:POKE {EXEC},0",
            reg(1),
            reg(2),
            reg(3),
            reg(7)
        ),
        "NEXT I,J:R=0:RETURN".to_owned(),
    ];
    let end_index = draw_index - 1;
    let mut calls = p.example.unwrap_or(&[]).iter();
    let mut lines: Vec<(u32, String)> = head
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            let n = number_of(i);
            let text = match item {
                Some(t) => t,
                None if i == 1 => format!("REM S=SPRITE F=FRAME X=0-39 Y=0-23 GOSUB {d}"),
                None if i == end_index => format!("GOTO {n}"),
                None => {
                    let s = calls.next().copied().unwrap_or(Show {
                        sprite: 0,
                        frame: 0,
                        col: 0,
                        row: 0,
                    });
                    format!(
                        "S={}:F={}:X={}:Y={}:GOSUB {d}",
                        s.sprite, s.frame, s.col, s.row
                    )
                }
            };
            (n, text)
        })
        .collect();
    lines.extend(
        sub.into_iter()
            .enumerate()
            .map(|(k, t)| (number_of(draw_index + k), t)),
    );
    let data_line = number_of(draw_index + 8);
    lines.extend(data_lines(&values, data_line, p.step));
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
    let program = tokenize(&text, TXTTAB)?;
    // Fin des variables + pile, sous l'espace des chaînes (FRETOP = MEMSIZ
    // − 100, MEMSIZ = B − 2 après CLEAR 100,B−1).
    let array = if p.example.is_some() {
        EXAMPLE_ARRAY
    } else {
        0
    };
    let need = usize::from(TXTTAB) + program.len() + 7 * VARIABLES + array + STACK_MARGIN;
    let fretop = usize::from(base).saturating_sub(2 + STRING_SPACE as usize);
    if need > fretop {
        return Err(FormatError::Unsupported(tr!(
            "mémoire insuffisante : programme BASIC de {} octets en {}, variables, {STACK_MARGIN} octets de pile et {STRING_SPACE} de chaînes sous le bloc des frames de {} octets en {base} : {} octets de trop (memoire={}) ; {}",
            program.len(),
            TXTTAB,
            block.len(),
            need - fretop,
            p.memory.kib(),
            hint()
        )));
    }
    Ok(Generated {
        line_count: lines.len(),
        text,
        program,
        base,
        block,
        glyphs,
        checksum,
        draw_line: d,
        end_line: number_of(end_index),
        data_line,
        spare: fretop - need,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_hardware::profiles::alice::sets_of;

    /// Lignes tapées dans MAME (sonde `[alice-basic]`) et octets relevés
    /// dans sa mémoire.
    #[test]
    fn crunch_matches_the_rom() {
        let c = |s: &str| crunch(s).unwrap().1;
        let h = |s: &str| -> Vec<u8> {
            s.split(' ')
                .map(|x| u8::from_str_radix(x, 16).unwrap())
                .collect()
        };
        assert_eq!(c("10 REM ABC"), h("83 20 41 42 43"));
        assert_eq!(
            c("20 CLEAR 100,16000:FOR I=0 TO 52:READ A:POKE 48929+I,A:NEXT I"),
            h(
                "95 20 31 30 30 2c 31 36 30 30 30 3a 80 20 49 af 30 20 a2 20 35 32 3a 8c 20 41 3a 92 20 34 38 39 32 39 a7 49 2c 41 3a 8a 20 49"
            )
        );
        assert_eq!(
            c("30 IF PEEK(39)<12 THEN PRINT \"AB\":END"),
            h("84 20 bc 28 33 39 29 b0 31 32 20 a3 20 86 20 22 41 42 22 3a 89")
        );
        assert_eq!(
            c("40 ?A:GOTO40:GOSUB40:A=B<>C:A=B>=C"),
            h("86 41 3a 81 34 30 3a 82 34 30 3a 41 af 42 b0 ae 43 3a 41 af 42 ae af 43")
        );
        assert_eq!(
            c("50 DATA X Y,PRINT:PRINT \"PRINT\""),
            h("85 20 58 20 59 2c 50 52 49 4e 54 3a 86 20 22 50 52 49 4e 54 22")
        );
        assert_eq!(
            c("60 X=INT(I/4)*4-1:R=USR(0):RETURN"),
            h("58 af b2 28 49 aa 34 29 a9 34 a8 31 3a 52 af b4 28 30 29 3a 90")
        );
        assert_eq!(
            c("70 FOR J=Y+8 TO Y+H+7 STEP 2:NEXT I,J"),
            h("80 20 4a af 59 a7 38 20 a2 20 59 a7 48 a7 37 20 a5 20 32 3a 8a 20 49 2c 4a")
        );
        assert_eq!(
            c("80 A=(I+J) AND 7:B=NOT A OR C"),
            h("41 af 28 49 a7 4a 29 20 ac 20 37 3a 42 af a4 20 41 20 ad 20 43")
        );
        assert_eq!(c("90   A=1"), h("41 af 31"));
        assert_eq!(
            c("100 IF PEEK(P)>0 THEN POKE 48929,PEEK(P-1):POKE 48935,I"),
            h(
                "84 20 bc 28 50 29 ae 30 20 a3 20 92 20 34 38 39 32 39 2c bc 28 50 a8 31 29 3a 92 20 34 38 39 33 35 2c 49"
            )
        );
        assert_eq!(c("63999 END"), vec![0x89]);
        assert_eq!(c("1 REM !\"#$%&'()*+,-./:;<=>?@"), {
            let mut v = vec![0x83, 0x20];
            v.extend(b"!\"#$%&'()*+,-./:;<=>?@");
            v
        });
        // Table entière, dans l'ordre (sans REM ni DATA) : lignes 1 à 3 de
        // la sonde, mots séparés par des espaces.
        let words: Vec<&str> = KEYWORDS
            .iter()
            .filter(|k| !matches!(**k, "REM" | "DATA"))
            .copied()
            .collect();
        let mut lines: Vec<Vec<&str>> = vec![Vec::new()];
        for w in words {
            let cur = lines.last_mut().unwrap();
            if format!("1 {} {w}", cur.join(" ")).len() > 120 {
                lines.push(vec![w]);
            } else {
                cur.push(w);
            }
        }
        assert_eq!(lines.len(), 3);
        let mut toks: Vec<u8> = lines
            .iter()
            .enumerate()
            .flat_map(|(n, l)| c(&format!("{} {}", n + 1, l.join(" "))))
            .collect();
        toks.retain(|&b| b != b' ');
        let want: Vec<u8> = (0x80..=0xC8)
            .filter(|t| ![TOK_REM, TOK_DATA].contains(t))
            .collect();
        assert_eq!(toks, want);
    }

    #[test]
    fn crunch_and_tokenize_refuse_bad_lines() {
        assert!(crunch("REM SANS NUMERO").is_err());
        assert!(crunch("64000 END").is_err());
        assert!(crunch("10 print").is_err());
        assert!(crunch(&format!("10 REM {}", "A".repeat(121))).is_err());
        assert!(crunch(&format!("10 REM {}", "A".repeat(120))).is_ok());
        assert!(tokenize("20 END\n10 END\n", TXTTAB).is_err());
    }

    #[test]
    fn tokenize_links_lines_from_txttab() {
        // Programme de la première sonde : 28 octets en $3346.
        let m = tokenize("10 A=&H10:B=12\n20 PRINT A;B\n", TXTTAB).unwrap();
        assert_eq!(&m[..4], &[0x33, 0x56, 0, 10]);
        assert_eq!(&m[16..20], &[0x33, 0x60, 0, 20]);
        assert_eq!(m.len(), 28);
        assert_eq!(&m[26..], &[0, 0]);
    }

    fn frames(n: usize, w: u8, h: u8) -> Vec<Vec<u8>> {
        (0..n)
            .map(|k| {
                let mut f = vec![w, h];
                for c in 0..usize::from(w) * usize::from(h) {
                    f.extend([c as u8, if c % 3 == 1 { 0 } else { 0x80 }, k as u8]);
                }
                f
            })
            .collect()
    }

    #[test]
    fn block_table_points_to_each_frame() {
        let s = [
            SpriteFrames {
                name: "A".into(),
                frames: frames(2, 2, 1),
            },
            SpriteFrames {
                name: "B".into(),
                frames: frames(1, 1, 1),
            },
        ];
        let base = 0x4F00u16;
        let b = block(&s, base).unwrap();
        assert_eq!(&b[..5], &[2, 2, 1, 0, 2]);
        let addr = |k: usize| usize::from(u16::from_be_bytes([b[5 + 2 * k], b[6 + 2 * k]]));
        let at = |k: usize| addr(k) - usize::from(base);
        assert_eq!(at(0), 11);
        assert_eq!(&b[at(1)..at(1) + 8], &s[0].frames[1][..]);
        assert_eq!(&b[at(2)..], &s[1].frames[0][..]);
        assert!(block(&[], base).is_err());
        let empty = SpriteFrames {
            name: "V".into(),
            frames: Vec::new(),
        };
        assert!(block(&[empty], base).is_err());
    }

    fn chars(n: usize) -> Vec<u8> {
        let mut t = (n as u16).to_be_bytes().to_vec();
        for j in 0..n {
            t.extend([0x20, j as u8]);
            t.extend((0..10).map(|k| (j * 7 + k) as u8));
        }
        t
    }

    fn params<'a>(
        kind: &str,
        memory: Memory,
        chars: &'a [u8],
        sprites: &'a [SpriteFrames],
        example: Option<&'a [Show]>,
    ) -> Params<'a> {
        Params {
            sets: sets_of(kind).unwrap(),
            memory,
            chars,
            sprites,
            start: 10,
            step: 10,
            example,
            title: "T",
            codes_help: "R",
            memory_message: "RAM",
            data_message: "DATA",
        }
    }

    #[test]
    fn program_lines_and_memory() {
        let t = chars(3);
        let s = [SpriteFrames {
            name: "A".into(),
            frames: frames(2, 3, 2),
        }];
        let shows = placements(&[(3, 2, 2)]);
        let res = program(&params("sw-bichrome", Memory::K8, &t, &s, Some(&shows))).unwrap();
        assert_eq!(usize::from(res.base) + res.block.len(), 0x4FFF);
        let lines: Vec<&str> = res.text.lines().collect();
        assert_eq!(lines[1], "20 REM S=SPRITE F=FRAME X=0-39 Y=0-23 GOSUB 170");
        assert_eq!(lines[3], format!("40 CLEAR 100,{}", res.base - 1));
        assert_eq!(lines[4], format!("50 B={}:C=0", res.base));
        assert_eq!(
            lines[5],
            "60 POKE 48929,52:POKE 48936,132:POKE 48929,8:POKE 48936,135"
        );
        assert_eq!(lines[6], "70 FOR K=1 TO 3:READ A,P:POKE 48934,A:C=C+A+P");
        assert_eq!(
            lines[8],
            format!(
                "90 FOR I=0 TO {}:READ V:POKE B+I,V:C=C+V:NEXT I",
                res.block.len() - 1
            )
        );
        assert_eq!(lines[10], "110 DIM Q(7):FOR K=0 TO 7:Q(K)=17*K:NEXT K");
        assert_eq!(
            lines[11],
            "120 POKE 48929,0:POKE 48930,128:FOR J=0 TO 24:Y=J+7:IF J=0 THEN Y=0"
        );
        assert_eq!(lines[13], "140 S=0:F=0:X=1:Y=1:GOSUB 170");
        assert_eq!(lines[14], "150 S=0:F=1:X=5:Y=1:GOSUB 170");
        assert_eq!(lines[15], "160 GOTO 160");
        assert!(lines[21].ends_with("IF PEEK(P)=0 THEN 240"));
        assert_eq!(lines[23], "240 NEXT I,J:R=0:RETURN");
        assert_eq!(
            (res.draw_line, res.end_line, res.data_line),
            (170, 160, 250)
        );
        assert!(lines.iter().all(|l| l.len() <= MAX_TEXT_LINE));
        let data: Vec<u8> = lines[24..]
            .iter()
            .flat_map(|l| l.split_once("DATA ").unwrap().1.split(','))
            .map(|v| v.parse().unwrap())
            .collect();
        assert_eq!(&data[..36], &t[2..]);
        assert_eq!(&data[36..], &res.block[..]);
        assert_eq!(
            res.checksum,
            data.iter().map(|&b| u32::from(b)).sum::<u32>()
        );
        assert_eq!(res.program, tokenize(&res.text, TXTTAB).unwrap());
        // Sans exemple : END, puis le sous-programme ; quadrichrome : DOR = $13.
        let q = program(&params("sw-quadrichrome", Memory::K32, &t, &s, None)).unwrap();
        assert_eq!(usize::from(q.base) + q.block.len(), 0xAFFF);
        assert!(q.text.contains("POKE 48929,19:POKE 48936,132"));
        assert!(
            q.text
                .contains(&format!("\n{} END\n{} R=3:", q.end_line, q.draw_line))
        );
        assert!(!q.text.contains("DIM Q"));
        // memoire=32 : MEMSIZ contrôlé avant le CLEAR.
        assert!(q.text.contains(&format!(
            "40 IF PEEK(161)*256+PEEK(162)<{} THEN PRINT \"RAM\":END\n50 CLEAR 100,",
            q.base - 2
        )));
        assert!(!res.text.contains("PEEK(161)"));
        let qe = program(&params("sw-quadrichrome", Memory::K8, &t, &s, Some(&shows))).unwrap();
        assert!(
            qe.text
                .contains("DIM Q(7):V=1:FOR K=0 TO 7:Q(K)=V:V=V+V:NEXT K")
        );
        assert!(qe.text.contains("POKE 48930,224:FOR J"));
    }

    #[test]
    fn program_refuses_what_does_not_fit() {
        let t = chars(100);
        let big = [SpriteFrames {
            name: "A".into(),
            frames: frames(1, 40, 24),
        }];
        let e = program(&params("sw-bichrome", Memory::K8, &t, &big, None)).unwrap_err();
        assert!(e.to_string().contains("memoire=24"), "{e}");
        assert!(program(&params("sw-bichrome", Memory::K24, &t, &big, None)).is_ok());
        // Limite : le plus grand programme accepté laisse peu de place.
        let fits = |n: usize| {
            let s = [SpriteFrames {
                name: "A".into(),
                frames: frames(n, 10, 2),
            }];
            program(&params("sw-bichrome", Memory::K8, &t, &s, None)).map(|p| p.spare)
        };
        let (mut lo, mut hi) = (1, 200);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if fits(mid).is_ok() {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        assert!(fits(lo).unwrap() < 400, "{:?}", fits(lo));
        let e = fits(hi).unwrap_err();
        assert!(e.to_string().contains("octets de trop"), "{e}");
    }

    #[test]
    fn placements_stay_on_screen() {
        let p = placements(&[(10, 6, 9)]);
        assert!(p.iter().all(|s| s.col + 10 <= 40 && s.row + 6 <= 24));
        assert_eq!(p.len(), 9);
        let full = placements(&[(40, 24, 2)]);
        assert_eq!(
            full.iter().map(|s| (s.col, s.row)).collect::<Vec<_>>(),
            vec![(0, 0)]
        );
        assert_eq!(placements(&[(39, 23, 2)]).len(), 1);
    }
}
