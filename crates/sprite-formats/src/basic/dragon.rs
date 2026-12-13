//! Dragon 32 et Dragon 64 : programme **Dragon BASIC** (Extended Color
//! BASIC de Microsoft) qui charge un bloc de code machine sous le haut de la
//! mémoire et affiche les sprites par `USR0` (`dragon-basic`, ADR-089).
//!
//! ## Ce que la machine offre
//!
//! Faits mesurés dans MAME 0.264 (pilotes `dragon32` et `dragon64`, ROM de
//! l'utilisateur) par les sondes de `sprite-verify dragon` et
//! `dragon-basic` (section `[dragon-basic]` de
//! `docs/hardware/verification.md`) :
//!
//! - variables du BASIC en page 0 (mêmes adresses que le Color Computer) :
//!   `TXTTAB` (`$19`, début du programme), `VARTAB` (`$1B`), `MEMSIZ`
//!   (`$27`, haut de la mémoire du BASIC), `CURLIN` (`$68`), `PMODE`
//!   (`$B6`), `ENDGRP` (`$B7`), `HORBYT` (`$B9`, octets par ligne),
//!   `BEGGRP` (`$BA`, début de la page graphique affichée), `VALTYP`
//!   (`$06`, 0 = nombre), accumulateur flottant `FPA0` (`$4F` exposant,
//!   `$50`–`$53` mantisse, `$54` signe) et son octet de garde (`$63`) ;
//! - pages graphiques de 1 536 octets à partir de `$0600` (sans DOS) ou de
//!   `$0C00` (cartouche DragonDOS, zone de travail `$0600`–`$0BFF`) ;
//!   `PCLEAR n` place le programme juste après (`TXTTAB` = `$0601 + $600 n`
//!   ou `$0C01 + $600 n`) et le **déplace** même pendant son exécution ;
//!   `PMODE p,1` affiche la page 1 (`BEGGRP` = `$0600` ou `$0C00`) ;
//! - `MEMSIZ` = `$7FFE` au démarrage (32 Ko, et Dragon 64 en mode 32K),
//!   `$BFF0` sur le Dragon 64 après `EXEC 48000` (mode 64K : le programme
//!   en mémoire **survit** au passage) ; `CLEAR n,h` donne `MEMSIZ` =
//!   `h − 1` et l'espace des chaînes juste en dessous (`n` octets) ;
//! - `DEFUSR0=a` puis `USR0(v)` : la routine est appelée par `JSR` avec
//!   `DP` = 0, `X` = `$004F` (`FPA0`), l'argument dans `FPA0` ; la valeur
//!   rendue est celle que la routine laisse dans `FPA0` (sans appel à la
//!   ROM) ;
//! - couleurs du BASIC : dans les modes à 4 couleurs, la couleur `c` (0 à
//!   8) de `PCLS c` ou `COLOR c` donne la valeur de pixel `(c − 1) AND 3`
//!   (quel que soit CSS) ; dans les modes à 2 couleurs, `c AND 1` ;
//! - une ligne tapée garde ses **249 premiers caractères** (numéro compris)
//!   ; le clavier n'est lu que quand le BASIC attend une saisie : les
//!   touches frappées pendant l'analyse d'une ligne longue, ou pendant que
//!   le BASIC refait les liens des lignes qui suivent une ligne insérée,
//!   sont perdues (la frappe automatique de `sprite-verify` attend que la
//!   ligne soit rangée, puis 1,5 s) ;
//! - programme en mémoire : pour chaque ligne, adresse de la suivante (2
//!   octets, poids fort d'abord), numéro (2 octets), texte **tokenisé**
//!   (mots-clés `$80`–`$CD`, fonctions `$FF $80`–`$FF $A1`, reste en
//!   ASCII, espaces conservés), `$00` ; fin = deux octets nuls ; `CSAVE`
//!   écrit cette mémoire (`TXTTAB` à `VARTAB` − 1) après un en-tête de type
//!   0, voir [`crate::native::dragon::cas_basic`].
//!
//! ## Technique retenue
//!
//! `PCLEAR n` (pages du mode), test de la mémoire du mode 64K
//! (`memoire=64`), `CLEAR 200,B−1`, lecture du bloc par `READ` et `POKE`
//! depuis des lignes `DATA` avec somme de contrôle, `DEFUSR0=B`, puis
//! `PMODE p,1`, `SCREEN 1,css`, `PCLS`. Le bloc finit au `MEMSIZ` de
//! départ (`$7FFE` ou `$BFF0`) :
//!
//! | Décalage | Contenu |
//! |---|---|
//! | 0 | `BRA` vers le point d'entrée (`R=USR0(X+256*Y)`) |
//! | 2 | numéro de sprite `S` (`POKE B+2,S`) |
//! | 3 | numéro de frame `F` (`POKE B+3,F`) |
//! | 4 | descripteur de l'écran de `dragon_draw` : adresse (recopiée de `BEGGRP` à chaque appel), octets par ligne, lignes |
//! | 8 | point d'entrée, routine `dragon_draw` de `dragon-asm`, table, frames |
//!
//! Code **relogeable** (adresses relatives au compteur ordinal, table en
//! positions relatives au début du bloc) : le même binaire marche à toute
//! adresse, sans table de relogement. Pré-assemblé par vasm6809_oldstyle
//! ([`CODE`]) ; le test `code_matches_vasm` le recompare à vasm.

use crate::error::FormatError;
use crate::native::dragon::Memory;
use sprite_hardware::profiles::dragon::Graphics;
use sprite_i18n::tr;

/// Plus grand numéro de ligne du BASIC.
pub const MAX_LINE: u32 = 63_999;

/// Longueur maximale (numéro compris) d'une ligne produite : le BASIC garde
/// les 249 premiers caractères d'une ligne tapée et ignore les suivants
/// (mesuré dans MAME : ligne de 260 caractères rangée avec ses 249
/// premiers).
pub const MAX_TEXT_LINE: usize = 249;

/// Octets réservés aux chaînes (`CLEAR 200,…`).
pub const STRING_SPACE: u32 = 200;

/// Marge laissée entre les variables et l'espace des chaînes pour la pile
/// du BASIC (une boucle `FOR` y range 18 octets ; le BASIC exige lui-même
/// 58 octets libres à chaque réservation).
pub const STACK_MARGIN: usize = 256;

/// Nombre de variables du programme (`A`, `B`, `C`, `I`, `R`), 7 octets
/// chacune.
pub const VARIABLES: usize = 5;

/// Taille d'une page graphique du BASIC (`PCLEAR`).
pub const PAGE: u32 = 0x600;

/// Début des pages graphiques avec la cartouche DragonDOS (sa zone de
/// travail occupe `$0600`–`$0BFF`) ; `$0600` sans DOS.
pub const DOS_GRAPHICS: u16 = 0x0C00;

/// Début des pages graphiques sans DOS.
pub const PLAIN_GRAPHICS: u16 = 0x0600;

/// Adresse testée par le programme `memoire=64` (`$BFF0`, haut de la
/// mémoire du BASIC du mode 64K ; ROM dans le mode 32K).
pub const K64_PROBE: u32 = 0xBFF0;

/// Adresse du texte du programme (`TXTTAB`) d'un Dragon sans DOS au
/// démarrage (`PCLEAR 4`), base des liens écrits dans la cassette.
pub const CAS_TXTTAB: u16 = 0x1E01;

// ---------------------------------------------------------------------------
// Jetons
// ---------------------------------------------------------------------------

/// Mots-clés d'instruction, jetons `$80` à `$CD` dans l'ordre (table de la
/// ROM, relevée en tapant chaque mot dans MAME).
pub const COMMANDS: [&str; 78] = [
    "FOR", "GO", "REM", "'", "ELSE", "IF", "DATA", "PRINT", "ON", "INPUT", "END", "NEXT", "DIM",
    "READ", "LET", "RUN", "RESTORE", "RETURN", "STOP", "POKE", "CONT", "LIST", "CLEAR", "NEW",
    "DEF", "CLOAD", "CSAVE", "OPEN", "CLOSE", "LLIST", "SET", "RESET", "CLS", "MOTOR", "SOUND",
    "AUDIO", "EXEC", "SKIPF", "DEL", "EDIT", "TRON", "TROFF", "LINE", "PCLS", "PSET", "PRESET",
    "SCREEN", "PCLEAR", "COLOR", "CIRCLE", "PAINT", "GET", "PUT", "DRAW", "PCOPY", "PMODE", "PLAY",
    "DLOAD", "RENUM", "TAB(", "TO", "SUB", "FN", "THEN", "NOT", "STEP", "OFF", "+", "-", "*", "/",
    "^", "AND", "OR", ">", "=", "<", "USING",
];

/// Fonctions, jetons `$FF $80` à `$FF $A1` dans l'ordre.
pub const FUNCTIONS: [&str; 34] = [
    "SGN", "INT", "ABS", "POS", "RND", "SQR", "LOG", "EXP", "SIN", "COS", "TAN", "ATN", "PEEK",
    "LEN", "STR$", "VAL", "ASC", "CHR$", "EOF", "JOYSTK", "FIX", "HEX$", "LEFT$", "RIGHT$", "MID$",
    "POINT", "INKEY$", "MEM", "VARPTR", "INSTR", "TIMER", "PPOINT", "STRING$", "USR",
];

const TOK_REM: u8 = 0x82;
const TOK_APOSTROPHE: u8 = 0x83;
const TOK_ELSE: u8 = 0x84;
const TOK_DATA: u8 = 0x86;
const TOK_PRINT: u8 = 0x87;

/// Mot-clé reconnu au début de `rest` : jetons et longueur du texte.
fn keyword(rest: &[u8]) -> Option<(Vec<u8>, usize)> {
    let find = |table: &[&str]| {
        table
            .iter()
            .position(|k| rest.starts_with(k.as_bytes()))
            .map(|i| (i, table[i].len()))
    };
    if let Some((i, len)) = find(&COMMANDS) {
        return Some((vec![0x80 + i as u8], len));
    }
    find(&FUNCTIONS).map(|(i, len)| (vec![0xFF, 0x80 + i as u8], len))
}

/// Tokenise une ligne tapée `"numéro texte"` comme la ROM : numéro, espaces
/// qui le suivent sautés, puis chaque mot-clé (première correspondance dans
/// l'ordre des tables, à toute position hors des chaînes) remplacé par son
/// jeton ; texte des chaînes, des `REM` et des `DATA` (jusqu'au `:`)
/// conservé ; `?` = `PRINT` ; `'` et `ELSE` précédés d'un `:` ajouté.
/// Retourne le numéro et le corps (sans le `$00` final).
///
/// ```
/// use sprite_formats::basic::dragon::crunch;
/// let (n, body) = crunch("30 GOTO 30").unwrap();
/// assert_eq!((n, body), (30, vec![0x81, 0xBC, b' ', b'3', b'0']));
/// assert_eq!(crunch("5 R=USR0(7)").unwrap().1, b"R\xCB\xFF\xA10(7)".to_vec());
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
        match keyword(&bytes[i..]) {
            Some((tok, len)) => {
                if matches!(tok[0], TOK_APOSTROPHE | TOK_ELSE) && out.last() != Some(&b':') {
                    out.push(b':');
                }
                rem = matches!(tok[0], TOK_REM | TOK_APOSTROPHE);
                data = tok[0] == TOK_DATA;
                out.extend(tok);
                i += len;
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
/// use sprite_formats::basic::dragon::tokenize;
/// let m = tokenize("10 END\n", 0x2401).unwrap();
/// assert_eq!(m, vec![0x24, 0x07, 0, 10, 0x8A, 0, 0, 0]);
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
// Mémoire
// ---------------------------------------------------------------------------

/// Pages graphiques de 1 536 octets du mode (`PCLEAR` : 1 en PMODE 0, 2 en
/// PMODE 1 et 2, 4 en PMODE 3 et 4).
pub fn pages(g: Graphics) -> u32 {
    g.screen_bytes().div_ceil(PAGE)
}

/// `TXTTAB` après `PCLEAR` [`pages`] (avec DragonDOS si `dos`).
pub fn text_start(g: Graphics, dos: bool) -> u16 {
    let base = if dos { DOS_GRAPHICS } else { PLAIN_GRAPHICS };
    base + (pages(g) * PAGE) as u16 + 1
}

/// `MEMSIZ` au démarrage : `$7FFE` (32 Ko) ou `$BFF0` (Dragon 64 en mode
/// 64K) ; dernier octet que le bloc peut occuper.
pub fn memsize(memory: Memory) -> u16 {
    match memory {
        Memory::K32 => 0x7FFE,
        Memory::K64 => 0xBFF0,
    }
}

// ---------------------------------------------------------------------------
// Bloc de code machine
// ---------------------------------------------------------------------------

/// Préambule du bloc (point d'entrée de `USR0`), suivi de `dragon_draw`
/// ([`crate::asm::DRAGON_DRAW`]) puis de l'étiquette `db_table`.
pub const ENTRY_SOURCE: &str = r#"; dragon_bas : point d'entrée USR0 des sprites (Dragon BASIC), en tête du bloc.
;   DEFUSR0=B, POKE B+2,S, POKE B+3,F, puis R=USR0(X+256*Y).
;   Argument dans FPA0 ($4F exposant, $50-$53 mantisse, $54 signe), VALTYP ($06) = 0 si numérique.
;   Valeur rendue dans FPA0 : 0 affiché, 1 hors de l'écran (rien d'écrit),
;   2 sprite ou frame inexistant, 3 argument refusé (chaîne, négatif, non entier, > 65535).
;   Écran : BEGGRP ($BA), page graphique affichée par le BASIC. Code relogeable.
dbas:
        bra     db_entry        ; +0
db_sprite:
        fcb     0               ; +2 : S (POKE B+2,S)
db_frame:
        fcb     0               ; +3 : F (POKE B+3,F)
db_desc:
        fdb     0               ; +4 : adresse de l'écran (BEGGRP, recopiée à chaque appel)
        fcb     0,0             ; +6 : octets par ligne, lignes (écrits par l'éditeur)
db_entry:
        pshs    y,u
        lda     >$0006          ; VALTYP : 0 = nombre
        bne     db_arg
        clra
        clrb
        tst     >$004F          ; exposant nul : valeur 0
        beq     db_pos
        tst     >$0054          ; signe
        bmi     db_arg
        ldd     >$0052          ; mantisse au-delà de 16 bits : partie fractionnaire
        bne     db_arg
        ldb     >$004F
        cmpb    #$90
        bhi     db_arg          ; 65536 ou plus
        negb
        addb    #$90            ; décalages : $90 - exposant (0 à 15)
        pshs    b
        ldd     >$0050          ; 16 bits forts de la mantisse
db_shift:
        tst     ,s
        beq     db_int
        lsra
        rorb
        bcs     db_frac         ; bit à 1 perdu : valeur non entière
        dec     ,s
        bra     db_shift
db_frac:
        leas    1,s
        bra     db_arg
db_int:
        leas    1,s
db_pos:                         ; D = X + 256 Y : A = Y, B = X
        exg     a,b             ; A = x, B = y
        pshs    d
        leau    db_table,pcr    ; U = table : N, frames[N], premières[N], positions[T]
        ldb     db_sprite,pcr
        cmpb    ,u
        bhs     db_unknown
        leax    1,u
        abx                     ; X = nombre de frames du sprite S
        lda     db_frame,pcr
        cmpa    ,x
        bhs     db_unknown
        ldb     ,u
        abx                     ; X = rang de la première frame du sprite S
        adda    ,x              ; A = rang de la frame
        ldb     ,u
        leax    1,u
        abx
        abx                     ; X = positions des frames (2 octets, poids fort d'abord)
        tfr     a,b
        abx
        abx
        ldd     ,x              ; position de la frame depuis le début du bloc
        leax    dbas,pcr
        leax    d,x             ; X = frame
        ldd     >$00BA          ; BEGGRP : page graphique affichée
        std     db_desc,pcr
        leau    db_desc,pcr
        puls    d               ; A = x, B = y
        bsr     dragon_draw
        ldb     #0
        bcc     db_done
        ldb     #1              ; C = 1 : hors de l'écran
        bra     db_done
db_unknown:
        leas    2,s
        ldb     #2
        bra     db_done
db_arg:
        ldb     #3
db_done:
        leax    db_values,pcr   ; FPA0 = code : exposant et premier octet de mantisse
        aslb
        abx
        ldd     ,x
        sta     >$004F
        stb     >$0050
        clr     >$0051
        clr     >$0052
        clr     >$0053
        clr     >$0054          ; signe positif
        clr     >$0063          ; octet de garde de FPA0
        clr     >$0006          ; VALTYP : nombre
        puls    y,u,pc
db_values:
        fcb     $00,$00,$81,$80,$82,$80,$82,$C0  ; 0, 1, 2, 3
"#;

/// Source complète du code du bloc (préambule, `dragon_draw`, étiquette
/// de la table).
pub fn code_source() -> String {
    format!("{ENTRY_SOURCE}{}db_table:\n", crate::asm::DRAGON_DRAW)
}

/// Octets produits par `vasm6809_oldstyle` pour [`code_source`] (300
/// octets, identiques à toute adresse : code relogeable). Les octets 6 et 7
/// (octets par ligne, lignes) sont remplis par [`block`].
#[rustfmt::skip]
pub const CODE: [u8; 300] = [
    0x20, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x34, 0x60, 0xB6, 0x00,
    0x06, 0x26, 0x7C, 0x4F, 0x5F, 0x7D, 0x00, 0x4F, 0x27, 0x2B, 0x7D, 0x00,
    0x54, 0x2B, 0x70, 0xFC, 0x00, 0x52, 0x26, 0x6B, 0xF6, 0x00, 0x4F, 0xC1,
    0x90, 0x22, 0x64, 0x50, 0xCB, 0x90, 0x34, 0x04, 0xFC, 0x00, 0x50, 0x6D,
    0xE4, 0x27, 0x0C, 0x44, 0x56, 0x25, 0x04, 0x6A, 0xE4, 0x20, 0xF4, 0x32,
    0x61, 0x20, 0x4C, 0x32, 0x61, 0x1E, 0x89, 0x34, 0x06, 0x33, 0x8D, 0x00,
    0xE3, 0xE6, 0x8C, 0xB6, 0xE1, 0xC4, 0x24, 0x35, 0x30, 0x41, 0x3A, 0xA6,
    0x8C, 0xAD, 0xA1, 0x84, 0x24, 0x2B, 0xE6, 0xC4, 0x3A, 0xAB, 0x84, 0xE6,
    0xC4, 0x30, 0x41, 0x3A, 0x3A, 0x1F, 0x89, 0x3A, 0x3A, 0xEC, 0x84, 0x30,
    0x8C, 0x92, 0x30, 0x8B, 0xFC, 0x00, 0xBA, 0xED, 0x8C, 0x8E, 0x33, 0x8C,
    0x8B, 0x35, 0x06, 0x8D, 0x39, 0xC6, 0x00, 0x24, 0x0C, 0xC6, 0x01, 0x20,
    0x08, 0x32, 0x62, 0xC6, 0x02, 0x20, 0x02, 0xC6, 0x03, 0x30, 0x8C, 0x1E,
    0x58, 0x3A, 0xEC, 0x84, 0xB7, 0x00, 0x4F, 0xF7, 0x00, 0x50, 0x7F, 0x00,
    0x51, 0x7F, 0x00, 0x52, 0x7F, 0x00, 0x53, 0x7F, 0x00, 0x54, 0x7F, 0x00,
    0x63, 0x7F, 0x00, 0x06, 0x35, 0xE0, 0x00, 0x00, 0x81, 0x80, 0x82, 0x80,
    0x82, 0xC0, 0x34, 0x66, 0x32, 0x7C, 0xE6, 0x84, 0x27, 0x64, 0xE7, 0xE4,
    0xEB, 0x65, 0x25, 0x62, 0xE1, 0x43, 0x22, 0x5E, 0xA6, 0x01, 0x4A, 0xA4,
    0x64, 0xC6, 0x03, 0x3D, 0xCB, 0x02, 0x31, 0x85, 0xA6, 0xA4, 0xA7, 0x61,
    0xE6, 0x64, 0x54, 0x54, 0xA6, 0x01, 0x81, 0x08, 0x26, 0x01, 0x54, 0xE7,
    0x63, 0x1F, 0x98, 0xAB, 0x61, 0xA1, 0x42, 0x22, 0x39, 0xA6, 0x42, 0xA0,
    0x61, 0xA7, 0x62, 0xEC, 0x21, 0x30, 0x8B, 0xA6, 0x65, 0xE6, 0x42, 0x3D,
    0xE3, 0xC4, 0xEB, 0x63, 0x89, 0x00, 0x1F, 0x02, 0xE6, 0x61, 0x33, 0x85,
    0xE6, 0x61, 0xA6, 0xA4, 0xA4, 0x80, 0xAA, 0xC0, 0xA7, 0xA0, 0x5A, 0x26,
    0xF5, 0xE6, 0x61, 0x3A, 0x33, 0xC5, 0xE6, 0x62, 0x31, 0xA5, 0x6A, 0xE4,
    0x26, 0xE6, 0x1C, 0xFE, 0x20, 0x02, 0x1A, 0x01, 0x32, 0x64, 0x35, 0xE6,
];

/// Décalage du numéro de sprite dans le bloc (`POKE B+2,S`).
pub const SPRITE_OFFSET: u32 = 2;

/// Décalage du numéro de frame dans le bloc (`POKE B+3,F`).
pub const FRAME_OFFSET: u32 = 3;

/// Frames encodées (`dragon-bitmap`) d'un sprite.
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

/// Bloc de code machine pour l'écran `g` : [`CODE`] (octets par ligne et
/// lignes en +6 et +7), table (N, nombre de frames de chaque sprite, rang
/// de sa première frame, position de chaque frame depuis le début du bloc
/// sur 2 octets, poids fort d'abord), frames. Indépendant de l'adresse de
/// chargement.
///
/// # Erreurs
/// Aucun sprite, sprite sans frame, plus de 255 sprites ou de 255 frames en
/// tout, bloc de plus de 65 535 octets.
///
/// # Exemple
/// ```
/// use sprite_formats::basic::dragon::{CODE, SpriteFrames, block, block_len};
/// use sprite_hardware::profiles::dragon::graphics_of;
/// let g = graphics_of("sw-pmode4-css0").unwrap();
/// let s = [SpriteFrames { name: "A".into(), frames: vec![vec![0; 10]] }];
/// let b = block(g, &s).unwrap();
/// assert_eq!(b.len(), block_len(&s));
/// assert_eq!(&b[6..8], &[32, 192]); // octets par ligne, lignes
/// let t = CODE.len();
/// assert_eq!(&b[t..t + 5], &[1, 1, 0, 0x01, 0x31]); // N, frames, rang, position 305
/// ```
pub fn block(g: Graphics, sprites: &[SpriteFrames]) -> Result<Vec<u8>, FormatError> {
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
    if len > usize::from(u16::MAX) {
        return Err(FormatError::Unsupported(tr!(
            "bloc de {len} octets : plus que les 65 535 adressables par le 6809"
        )));
    }
    let mut out = CODE.to_vec();
    out[6] = g.bytes_per_line() as u8;
    out[7] = g.lines as u8;
    out.push(sprites.len() as u8);
    out.extend(sprites.iter().map(|s| s.frames.len() as u8));
    let mut first = 0usize;
    for s in sprites {
        out.push(first as u8);
        first += s.frames.len();
    }
    let mut at = out.len() + 2 * total;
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

/// Source vasm6809_oldstyle du bloc chargé en `base`, fournie avec le
/// programme pour référence (la table et les frames sont écrites par
/// l'éditeur, voir le manifeste).
pub fn block_source(base: u16) -> String {
    format!(
        "; Bloc de code machine du programme Dragon BASIC, lu par READ/POKE en {base} (${hex}).\n; CPU 6809E, assembleur vasm6809_oldstyle ; Dragon 32 et Dragon 64 ; code relogeable.\n        org     ${hex}\n{}        ; table des sprites et frames (voir le manifeste)\n",
        code_source(),
        hex = format_args!("{base:04X}")
    )
}

// ---------------------------------------------------------------------------
// Programme
// ---------------------------------------------------------------------------

/// Affichage d'une frame par le programme d'exemple :
/// `POKE B+2,S:POKE B+3,F:R=USR0(X+256*Y)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Show {
    /// N° de sprite.
    pub sprite: u8,
    /// N° de frame.
    pub frame: u8,
    /// Colonne en pixels.
    pub x: u8,
    /// Ligne.
    pub y: u8,
}

/// Positions de l'exemple (`sizes` = largeur, hauteur, nombre de frames
/// de chaque sprite) : chaque frame de chaque sprite, de gauche à droite à
/// partir de (8, 6) (ou (8, 3) sur 96 lignes), espacées de 4 pixels, la
/// copie `k` au décalage `[0, 1, 2, 3][k mod 4]` (4 couleurs) ou `[0, 3, 5,
/// 7][k mod 4]` (2 couleurs) dans l'octet, rangée suivante quand la ligne
/// est pleine ; arrêt à la première copie qui ne tient plus.
pub fn placements(g: Graphics, sizes: &[(u32, u32, usize)]) -> Vec<Show> {
    let shifts: [u32; 4] = if g.ppb == 4 {
        [0, 1, 2, 3]
    } else {
        [0, 3, 5, 7]
    };
    let (top, gap) = if g.lines == 96 { (3, 2) } else { (6, 4) };
    let mut out = Vec::new();
    let (mut cx, mut y, mut row_h) = (8u32, top, 0u32);
    let mut k = 0usize;
    for (s, &(w, h, n)) in sizes.iter().enumerate() {
        for f in 0..n {
            let shift = shifts[k % 4];
            let mut x = cx.next_multiple_of(g.ppb) + shift;
            if x + w > g.width {
                y += row_h + gap;
                row_h = 0;
                x = 8 + shift;
            }
            if x + w > g.width || y + h > g.lines {
                return out;
            }
            out.push(Show {
                sprite: s as u8,
                frame: f as u8,
                x: x as u8,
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

/// Couleur du BASIC qui donne la valeur de pixel 0 (`PCLS`) : 1 (ou 5 avec
/// CSS 1) dans les modes à 4 couleurs, 0 dans les modes à 2 couleurs.
pub fn background_colour(g: Graphics) -> u32 {
    if g.ppb == 4 {
        1 + 4 * u32::from(g.css)
    } else {
        0
    }
}

/// Expression de `COLOR` de la bande `I` : valeur de pixel `I AND 3` (4
/// couleurs) ou `I AND 1` (2 couleurs).
pub fn stripe_colour(g: Graphics) -> String {
    match (g.ppb, g.css) {
        (4, css) => format!("(I AND 3)+{}", 1 + 4 * u32::from(css)),
        (_, 0) => "I AND 1".into(),
        _ => "(I AND 1)*5".into(),
    }
}

/// Paramètres du programme.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Écran (mode du projet).
    pub graphics: Graphics,
    /// Mémoire visée.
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
    /// Message affiché si le mode 64K manque (`memoire=64`).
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
    /// Mémoire du programme rangé en [`CAS_TXTTAB`] (contenu de la
    /// cassette).
    pub program: Vec<u8>,
    /// Adresse du bloc (`B`).
    pub base: u16,
    /// Bloc de code machine.
    pub block: Vec<u8>,
    /// Somme des octets du bloc (`C`).
    pub checksum: u32,
    /// Pages graphiques réservées (`PCLEAR`).
    pub pages: u32,
    /// Lignes de l'écran des bandes du fond de l'exemple.
    pub stripes: Option<(u32, u32)>,
    /// Ligne de la boucle finale (exemple) ou de `END`.
    pub end_line: u32,
    /// Première ligne `DATA`.
    pub data_line: u32,
    /// `TXTTAB` pendant l'exécution, avec DragonDOS (cas le plus défavorable).
    pub text_start: u16,
    /// Octets libres entre la fin des variables + [`STACK_MARGIN`] et
    /// l'espace des chaînes, avec DragonDOS (davantage sans DOS : 1 536
    /// octets de plus).
    pub spare: usize,
}

/// Lignes `DATA` des octets `bytes`, numérotées à partir de `first` de
/// `step` en `step`, chacune d'au plus [`MAX_TEXT_LINE`] caractères.
fn data_lines(bytes: &[u8], first: u32, step: u32) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<(u32, String)>| {
        if !cur.is_empty() {
            let number = first + step * out.len() as u32;
            out.push((number, format!("DATA {}", std::mem::take(cur))));
        }
    };
    for b in bytes {
        let v = b.to_string();
        let number = first + step * out.len() as u32;
        let head = format!("{number} DATA ").len();
        if !cur.is_empty() && head + cur.len() + 1 + v.len() > MAX_TEXT_LINE {
            flush(&mut cur, &mut out);
        }
        if !cur.is_empty() {
            cur.push(',');
        }
        cur.push_str(&v);
    }
    flush(&mut cur, &mut out);
    out
}

/// Construit le programme, le bloc et la mémoire tokenisée (voir le
/// module).
///
/// # Erreurs
/// Bloc invalide ([`block`]), numérotation au-delà de [`MAX_LINE`], ligne
/// trop longue, ou programme et bloc qui ne tiennent pas dans la mémoire
/// visée (programme après les pages graphiques de DragonDOS, variables et
/// [`STACK_MARGIN`] octets de pile sous les [`STRING_SPACE`] octets des
/// chaînes, eux-mêmes sous le bloc).
///
/// # Exemple
/// ```
/// use sprite_formats::basic::dragon::{Params, SpriteFrames, program};
/// use sprite_formats::native::dragon::Memory;
/// use sprite_hardware::profiles::dragon::graphics_of;
/// let sprites = [SpriteFrames { name: "A".into(), frames: vec![vec![1, 4, 1, 0, 14, 1, 0, 16, 1, 0, 18, 1, 0, 20, 0x3F, 0xC0, 0x3F, 0xC0, 0x3F, 0xC0, 0x3F, 0xC0]] }];
/// let g = program(&Params {
///     graphics: graphics_of("sw-pmode3-css0").unwrap(),
///     memory: Memory::K32,
///     sprites: &sprites,
///     start: 10,
///     step: 10,
///     example: None,
///     title: "DEMO",
///     help: &[],
///     memory_message: "64K",
///     data_message: "DATA",
/// })?;
/// assert_eq!(usize::from(g.base) + g.block.len() - 1, 0x7FFE); // fin au MEMSIZ de départ
/// assert!(g.text.contains("PCLEAR 4\n"));
/// assert!(g.text.contains(&format!("CLEAR 200,{}\n", g.base - 1)));
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let g = p.graphics;
    let block = block(g, p.sprites)?;
    let len = block.len();
    let top = usize::from(memsize(p.memory));
    // Piste proposée en cas de refus : le mode 64K n'est suggéré qu'en
    // memoire=32.
    let hint = || match p.memory {
        Memory::K32 => {
            tr!("réduire les frames (option frames) ou viser 64 Ko (option memoire=64)")
        }
        Memory::K64 => tr!("réduire les frames (option frames)"),
    };
    let base = (top + 1)
        .checked_sub(len)
        .filter(|&b| b > usize::from(DOS_GRAPHICS))
        .ok_or_else(|| {
            FormatError::Unsupported(tr!(
                "bloc de code de {len} octets : ne tient pas sous {top} ; {}",
                hint()
            ))
        })? as u16;
    let checksum: u32 = block.iter().map(|&b| u32::from(b)).sum();
    let pages = pages(g);
    let mut items: Vec<Option<String>> = vec![Some(format!("REM {}", p.title))];
    items.extend(p.help.iter().map(|h| Some(format!("REM {h}"))));
    items.push(Some(format!("PCLEAR {pages}")));
    if p.memory == Memory::K64 {
        items.push(Some(format!(
            "POKE {K64_PROBE},85:A=PEEK({K64_PROBE}):POKE {K64_PROBE},170:IF A+PEEK({K64_PROBE})<>255 THEN PRINT \"{}\":END",
            p.memory_message
        )));
    }
    items.push(Some(format!("CLEAR {STRING_SPACE},{}", base - 1)));
    items.push(Some(format!("B={base}:C=0")));
    items.push(Some(format!(
        "FOR I=0 TO {}:READ A:POKE B+I,A:C=C+A:NEXT I",
        len - 1
    )));
    items.push(Some(format!(
        "IF C<>{checksum} THEN PRINT \"{}\":END",
        p.data_message
    )));
    items.push(Some("DEFUSR0=B".into()));
    items.push(Some(format!(
        "PMODE {},1:SCREEN 1,{}:PCLS {}",
        g.pmode,
        g.css,
        background_colour(g)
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
                        .and_then(|f| f.first())
                        .map_or(0, |&h| u32::from(h))
                })
                .collect();
            stripes = stripe_rows(shows, &heights);
            if let Some((a, b)) = stripes {
                let line = if g.lines == 96 {
                    "LINE(0,2*I)-(255,2*I+1),PSET,BF"
                } else {
                    "LINE(0,I)-(255,I),PSET"
                };
                items.push(Some(format!(
                    "FOR I={a} TO {b}:COLOR {}:{line}:NEXT I",
                    stripe_colour(g)
                )));
            }
            for s in shows {
                items.push(Some(format!(
                    "POKE B+{SPRITE_OFFSET},{}:POKE B+{FRAME_OFFSET},{}:R=USR0({}+256*{})",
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
    let program = tokenize(&text, CAS_TXTTAB)?;
    let text_start = text_start(g, true);
    // Fin des variables + pile, sous l'espace des chaînes (FRETOP = MEMSIZ
    // − 200, MEMSIZ = B − 2 après CLEAR 200,B−1).
    let need = usize::from(text_start) + program.len() + 7 * VARIABLES + STACK_MARGIN;
    let fretop = usize::from(base).saturating_sub(2 + STRING_SPACE as usize);
    if need > fretop {
        return Err(FormatError::Unsupported(tr!(
            "mémoire insuffisante : programme BASIC de {} octets en {} (avec DragonDOS, après PCLEAR {pages}), variables, {STACK_MARGIN} octets de pile et {STRING_SPACE} de chaînes sous le bloc de {len} octets en {base} : {} octets de trop ; {}",
            program.len(),
            text_start,
            need - fretop,
            hint()
        )));
    }
    Ok(Generated {
        line_count: lines.len(),
        text,
        program,
        base,
        block,
        checksum,
        pages,
        stripes,
        end_line: number_of(end_index),
        data_line,
        text_start,
        spare: fretop - need,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_hardware::profiles::dragon::graphics_of;

    /// vasm6809_oldstyle (`VASM6809`, `PATH`, puis `~/Logiciels/vbcc/bin`).
    fn vasm() -> Option<std::path::PathBuf> {
        if let Ok(p) = std::env::var("VASM6809") {
            return Some(p.into());
        }
        let in_path = std::process::Command::new("sh")
            .args(["-c", "command -v vasm6809_oldstyle"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().into());
        in_path.or_else(|| {
            let home = std::env::var("HOME").ok()?;
            let p = std::path::Path::new(&home).join("Logiciels/vbcc/bin/vasm6809_oldstyle");
            p.exists().then_some(p)
        })
    }

    /// Le binaire de [`CODE`] est celui de vasm, identique à deux adresses
    /// (code relogeable) ; test ignoré sans vasm.
    #[test]
    fn code_matches_vasm() {
        let Some(vasm) = vasm() else {
            eprintln!("vasm6809_oldstyle absent : comparaison non faite");
            return;
        };
        let dir = std::env::temp_dir().join(format!("dragon-bas-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for org in [0x7000u16, 0xA123] {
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

    /// Jetons relevés dans la mémoire de MAME après la frappe de lignes
    /// (sondes de `[dragon-basic]`).
    #[test]
    fn crunch_matches_the_rom() {
        let c = |s: &str| crunch(s).unwrap().1;
        assert_eq!(c("10 REM ABC"), vec![0x82, 0x20, b'A', b'B', b'C']);
        assert_eq!(
            c("20 PCLEAR 4:CLEAR 200,&H6FFF"),
            b"\xAF 4:\x96 200,&H6FFF".to_vec()
        );
        assert_eq!(
            c("30 FOR I=0 TO 52:READ A:POKE &H7000+I,A:NEXT I"),
            b"\x80 I\xCB0 \xBC 52:\x8D A:\x93 &H7000\xC3I,A:\x8B I".to_vec()
        );
        assert_eq!(c("40 DEFUSR0=&H7000"), b"\x98\xFF\xA10\xCB&H7000".to_vec());
        assert_eq!(
            c("100 IF PEEK(39)<12 THEN PRINT \"AB\":END"),
            b"\x85 \xFF\x8C(39)\xCC12 \xBF \x87 \"AB\":\x8A".to_vec()
        );
        assert_eq!(
            c("110 FOR I=0 TO 3 STEP 1:COLOR I+1,0:LINE(0,I*8)-(255,I*8+7),PSET,BF:NEXT I"),
            b"\x80 I\xCB0 \xBC 3 \xC1 1:\xB0 I\xC31,0:\xAA(0,I\xC58)\xC4(255,I\xC58\xC37),\xAC,BF:\x8B I"
                .to_vec()
        );
        assert_eq!(
            c("120 C=C+A:B=INT(I/4)*4-1:GOSUB 10:RETURN"),
            b"C\xCBC\xC3A:B\xCB\xFF\x81(I\xC64)\xC54\xC41:\x81\xBD 10:\x91".to_vec()
        );
        assert_eq!(
            c("130 DEFUSR0=B:SCREEN 1,1:PCLS:PMODE 4,1:IF C<>B THEN GOTO 10"),
            b"\x98\xFF\xA10\xCBB:\xAE 1,1:\xAB:\xB7 4,1:\x85 C\xCC\xCAB \xBF \x81\xBC 10".to_vec()
        );
        assert_eq!(c("4 IF A THEN B ELSE C"), b"\x85 A \xBF B :\x84 C".to_vec());
        assert_eq!(c("5 A=1' X"), b"A\xCB1:\x83 X".to_vec());
        assert_eq!(
            c("6 DATA X Y,PRINT:PRINT \"PRINT\""),
            b"\x86 X Y,PRINT:\x87 \"PRINT\"".to_vec()
        );
        assert_eq!(
            c("7 ?A:PCLEAR1:GOTO7:GOSUB7"),
            b"\x87A:\xAF1:\x81\xBC7:\x81\xBD7".to_vec()
        );
        // Tables entières, dans l'ordre : lignes de la sonde (tous les mots
        // séparés par des espaces, sans REM, ', ELSE ni DATA).
        let cmds: Vec<&str> = COMMANDS
            .iter()
            .filter(|k| !matches!(**k, "REM" | "'" | "ELSE" | "DATA"))
            .copied()
            .collect();
        let split = cmds.iter().position(|&k| k == "LINE").unwrap();
        let mut toks: Vec<u8> = c(&format!("1 {}", cmds[..split].join(" ")));
        toks.extend(c(&format!("2 {}", cmds[split..].join(" "))));
        toks.retain(|&b| b != b' ');
        let want: Vec<u8> = (0x80..=0xCD)
            .filter(|t| ![TOK_REM, TOK_APOSTROPHE, TOK_ELSE, TOK_DATA].contains(t))
            .collect();
        assert_eq!(toks, want);
        let mut funcs = c(&format!("3 {}", FUNCTIONS.join(" ")));
        funcs.retain(|&b| b != b' ');
        let want: Vec<u8> = (0x80..=0xA1).flat_map(|t| [0xFF, t]).collect();
        assert_eq!(funcs, want);
    }

    #[test]
    fn crunch_and_tokenize_refuse_bad_lines() {
        assert!(crunch("REM SANS NUMERO").is_err());
        assert!(crunch("64000 END").is_err());
        assert!(crunch("10 print").is_err());
        assert!(crunch(&format!("10 REM {}", "A".repeat(243))).is_err());
        assert!(crunch(&format!("10 REM {}", "A".repeat(242))).is_ok());
        assert!(tokenize("20 END\n10 END\n", 0x1E01).is_err());
    }

    #[test]
    fn tokenize_links_lines_from_txttab() {
        let m = tokenize("10 REM A\n20 GOTO 20\n", 0x1E01).unwrap();
        assert_eq!(
            m,
            vec![
                0x1E, 0x09, 0, 10, 0x82, b' ', b'A', 0, // ligne 10
                0x1E, 0x13, 0, 20, 0x81, 0xBC, b' ', b'2', b'0', 0, // ligne 20
                0, 0,
            ]
        );
        // Programme de la première sonde (CSAVE) : 10 octets en $2401.
        assert_eq!(
            tokenize("10 REM A\n", 0x2401).unwrap(),
            vec![0x24, 0x09, 0, 10, 0x82, 0x20, 0x41, 0, 0, 0]
        );
    }

    #[test]
    fn pages_and_text_start_follow_pclear() {
        let pclear_of = |m: &str| {
            let g = graphics_of(m).unwrap();
            (pages(g), text_start(g, true), text_start(g, false))
        };
        assert_eq!(pclear_of("sw-pmode0-css0"), (1, 0x1201, 0x0C01));
        assert_eq!(pclear_of("sw-pmode1-css1"), (2, 0x1801, 0x1201));
        assert_eq!(pclear_of("sw-pmode2-css0"), (2, 0x1801, 0x1201));
        assert_eq!(pclear_of("sw-pmode3-css0"), (4, 0x2401, 0x1E01));
        assert_eq!(pclear_of("sw-pmode4-css1"), (4, 0x2401, 0x1E01));
    }

    fn frames(n: usize, len: usize) -> Vec<Vec<u8>> {
        (0..n).map(|k| vec![k as u8 + 1; len]).collect()
    }

    #[test]
    fn block_table_points_to_each_frame() {
        let g = graphics_of("sw-pmode1-css0").unwrap();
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
        assert_eq!(&b[6..8], &[32, 96]);
        assert_eq!(&b[t..t + 5], &[2, 2, 1, 0, 2]);
        let pos = |k: usize| usize::from(u16::from_be_bytes([b[t + 5 + 2 * k], b[t + 6 + 2 * k]]));
        assert_eq!(pos(0), t + 11);
        assert_eq!(&b[pos(1)..pos(1) + 7], &[2; 7]);
        assert_eq!(&b[pos(2)..], &[1; 5]);
        assert!(block(g, &[]).is_err());
        let empty = SpriteFrames {
            name: "V".into(),
            frames: Vec::new(),
        };
        assert!(block(g, &[empty]).is_err());
    }

    fn params<'a>(
        g: Graphics,
        memory: Memory,
        sprites: &'a [SpriteFrames],
        example: Option<&'a [Show]>,
    ) -> Params<'a> {
        Params {
            graphics: g,
            memory,
            sprites,
            start: 10,
            step: 10,
            example,
            title: "T",
            help: &[],
            memory_message: "64K",
            data_message: "DATA",
        }
    }

    #[test]
    fn program_lines_and_memory() {
        let g = graphics_of("sw-pmode4-css1").unwrap();
        let s = [SpriteFrames {
            name: "A".into(),
            frames: vec![{
                let mut f = vec![2, 8];
                f.resize(400, 0x55);
                f
            }],
        }];
        let shows = [Show {
            sprite: 0,
            frame: 0,
            x: 8,
            y: 6,
        }];
        let res = program(&params(g, Memory::K32, &s, Some(&shows))).unwrap();
        assert_eq!(usize::from(res.base) + res.block.len(), 0x7FFF);
        let lines: Vec<&str> = res.text.lines().collect();
        assert_eq!(lines[1], "20 PCLEAR 4");
        assert_eq!(lines[2], format!("30 CLEAR 200,{}", res.base - 1));
        assert_eq!(lines[3], format!("40 B={}:C=0", res.base));
        assert_eq!(lines[4], "50 FOR I=0 TO 704:READ A:POKE B+I,A:C=C+A:NEXT I");
        assert_eq!(lines[7], "80 PMODE 4,1:SCREEN 1,1:PCLS 0");
        assert_eq!(
            lines[8],
            "90 FOR I=6 TO 7:COLOR (I AND 1)*5:LINE(0,I)-(255,I),PSET:NEXT I"
        );
        assert_eq!(lines[9], "100 POKE B+2,0:POKE B+3,0:R=USR0(8+256*6)");
        assert_eq!(lines[10], "110 GOTO 110");
        assert_eq!((res.end_line, res.data_line), (110, 120));
        assert!(lines.iter().all(|l| l.len() <= MAX_TEXT_LINE));
        let data: Vec<u8> = lines[11..]
            .iter()
            .flat_map(|l| l.split_once("DATA ").unwrap().1.split(','))
            .map(|v| v.parse().unwrap())
            .collect();
        assert_eq!(data, res.block);
        assert_eq!(
            res.checksum,
            res.block.iter().map(|&b| u32::from(b)).sum::<u32>()
        );
        assert_eq!(res.program, tokenize(&res.text, CAS_TXTTAB).unwrap());
        // Mémoire : 64K testé seulement avec memoire=64.
        assert!(!res.text.contains("49136"));
        let k64 = program(&params(g, Memory::K64, &s, None)).unwrap();
        assert_eq!(usize::from(k64.base) + k64.block.len(), 0xBFF1);
        assert!(k64.text.contains("POKE 49136,85:A=PEEK(49136):POKE 49136,170:IF A+PEEK(49136)<>255 THEN PRINT \"64K\":END"));
        assert!(
            k64.text
                .contains(&format!("\n{} END\n{} DATA ", k64.end_line, k64.data_line))
        );
    }

    #[test]
    fn program_refuses_what_does_not_fit() {
        let g = graphics_of("sw-pmode4-css0").unwrap();
        let big = [SpriteFrames {
            name: "A".into(),
            frames: frames(2, 6000),
        }];
        let e = program(&params(g, Memory::K32, &big, None)).unwrap_err();
        assert!(e.to_string().contains("memoire=64"), "{e}");
        assert!(program(&params(g, Memory::K64, &big, None)).is_ok());
        // Trop grand même en mode 64K : pas de piste memoire=64.
        let huge = [SpriteFrames {
            name: "A".into(),
            frames: frames(3, 12_000),
        }];
        let e = program(&params(g, Memory::K64, &huge, None)).unwrap_err();
        assert!(!e.to_string().contains("memoire=64"), "{e}");
        // Limite : le plus grand bloc accepté laisse moins de place libre
        // qu'un octet de plus (bloc, « 1, » des DATA, ligne DATA de plus).
        let fits = |n: usize| {
            let s = [SpriteFrames {
                name: "A".into(),
                frames: vec![vec![1; n]],
            }];
            program(&params(g, Memory::K32, &s, None)).map(|p| p.spare)
        };
        let (mut lo, mut hi) = (1000, 20_000);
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
        let g = graphics_of("sw-pmode4-css0").unwrap();
        let p = placements(g, &[(16, 16, 2), (13, 9, 3)]);
        assert_eq!(p.len(), 5);
        let shifts: Vec<u32> = p.iter().map(|s| u32::from(s.x) % 8).collect();
        assert_eq!(shifts, vec![0, 3, 5, 7, 0]);
        let g1 = graphics_of("sw-pmode1-css0").unwrap();
        let p1 = placements(g1, &[(40, 30, 9)]);
        assert!(
            p1.iter()
                .all(|s| u32::from(s.x) + 40 <= 128 && u32::from(s.y) + 30 <= 96)
        );
        assert_eq!(stripe_rows(&p1, &vec![30; p1.len()]), Some((3, 64)));
    }
}
