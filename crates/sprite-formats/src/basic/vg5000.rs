//! Philips VG 5000 : programme **BASIC du VG 5000** (1.0 et 1.1) qui
//! dépose un bloc de code machine Z80 sous le haut de la mémoire par
//! `READ`/`POKE` et affiche les sprites par `CALL` (`vg5000-basic`,
//! ADR-095).
//!
//! ## Ce que la machine offre
//!
//! Faits relevés dans MAME 0.264 (pilote `vg5k`, ROM 1.1 et 1.0 de
//! l'utilisateur) par les sondes de `sprite-verify vg5000` et
//! `vg5000-basic`, et dans les ROM désassemblées (section
//! `[vg5000-basic]` de `docs/hardware/verification.md`) :
//!
//! - le BASIC n'a **ni `OUT` ni `INP`** : il ne peut pas écrire lui-même
//!   dans l'EF9345 (ports d'entrée-sortie `$8F` et `$CF`) ; il a `POKE`,
//!   `PEEK` et `CALL` ;
//! - table des mots-clés en `$209E` (mêmes octets dans les deux ROM) :
//!   96 mots, jetons `$80` (`END`) à `$DF` (`MID$`) ([`KEYWORDS`]) ;
//! - nombres hexadécimaux `&"hhhh"` (0 à 65 535), mais `POKE`, `PEEK` et
//!   `CALL` n'acceptent que **−32 768 à 32 767** (conversion en entier de
//!   la ROM, `$2552`) : `POKE 40000,1` et `CALL 40000` sont refusés
//!   (« Appel de fonction incorrecte »), `POKE -25536,1` écrit en `$9C40` :
//!   les adresses de `$8000` à `$FFFF` (extensions de RAM) s'écrivent
//!   **négatives** ;
//! - `CALL a` écrit `JP a` en `$47D3` et y saute : à l'entrée de la
//!   routine, **`DE` = a** et `HL` = pointeur du texte du BASIC, qu'il faut
//!   rendre intact (mesuré : `DE` = 28672, `HL` sur la fin de l'instruction,
//!   ROM 1.1 et 1.0 identiques en `$0FAD`) ;
//! - variables du BASIC : `TXTTAB` (`$488E`, = `$49FC`), `VARTAB`
//!   (`$49D8`), `MEMSIZ` (`$491F` : `$7FFC`, `$BFFC` ou `$FFFC` au
//!   démarrage avec 16, 32 ou 48 Ko), début de la pile et des chaînes
//!   (`$4895` = `MEMSIZ` − 50), `CURLIN` (`$488C`, `$FFFF` en mode direct) ;
//!   `CLEAR n,h` donne `MEMSIZ` = h et `$4895` = h − n (mesuré : `CLEAR
//!   50,28671` → `$6FFF` et `$6FCD`) ;
//! - une ligne tapée garde ses **129 premiers caractères** (tampon de
//!   `$4898` à `$4918` ; la ROM 1.0 valide d'elle-même la ligne au 130ᵉ) ;
//!   numéros de 0 à **65 529** ;
//! - programme en mémoire : pour chaque ligne, adresse de la suivante (2
//!   octets, **poids faible d'abord**), numéro (2 octets, poids faible
//!   d'abord), texte tokenisé, `$00` ; fin = deux octets nuls ; un numéro
//!   de ligne qui suit `GOTO`, `GOSUB`, `RESTORE` ou `THEN` est rangé en
//!   **`$0E` + 2 octets** (espaces entre le mot et le numéro supprimés,
//!   listes de `ON … GOTO` comprises ; le numéro 0 reste en ASCII) ;
//! - `CSAVE` écrit, après la synchronisation, un en-tête de type `' '`,
//!   l'adresse `TXTTAB` et la longueur `VARTAB − TXTTAB` ; `CLOAD"NOM"`
//!   range le programme au `TXTTAB` courant, refait les liens et affiche
//!   « Trouvé:NOM » (voir [`crate::native::vg5000::k7_basic`]) ;
//! - pendant l'exécution, la ROM n'écrit dans l'EF9345 que pour recopier sa
//!   copie de l'écran, quand le bit 0 de `$47FB` est à 1 ; toute sortie du
//!   BASIC à l'écran (`PRINT`, retour à « Ok! », message d'erreur) met ce
//!   bit à 1 ; mesuré : après `CALL` et retour au BASIC, un programme qui
//!   boucle sans rien afficher ne provoque **aucune** écriture dans
//!   l'EF9345 ni aucune mise à 1 du drapeau en 10 s (et 100 images de la
//!   boucle finale observées par `sprite-verify vg5000-basic`).
//!
//! ## Technique retenue
//!
//! `CLEAR 50,B−1` protège un bloc `B` collé sous le `MEMSIZ` de départ de
//! la RAM visée (option `memoire`) ; le bloc (code, table des caractères,
//! table des sprites, frames) est lu dans des `DATA` décimales par
//! `READ`/`POKE`, avec une **somme de contrôle** ; `POKE B+9,fond:CALL B`
//! prépare l'écran ; un sous-programme `GOSUB` contrôle les arguments
//! (code 3), dépose `S`, `F`, `X`, `Y` en `B+5` à `B+8`, appelle `CALL
//! B+2` et lit le code en `B+10` (0 affiché, 1 hors de l'écran, 2 sprite
//! ou frame inexistant). Le code ([`CODE`]) est **indépendant de son
//! adresse** : il retrouve `B` dans `DE` et n'appelle les routines
//! `vg5000_chars` et `vg5000_draw` de `vg5000-asm` (inchangées) que par
//! `JP (IX)` après avoir empilé une adresse de retour calculée.
//! Pré-assemblé par sjasmplus ; le test `code_matches_sjasmplus` le
//! recompare à deux adresses.
//!
//! Le programme ne rend jamais la main au BASIC : il finit par une boucle
//! `N GOTO N` (un retour à « Ok! » ferait recopier par la ROM sa page en
//! codes courts par-dessus les sprites).

use crate::error::FormatError;
use crate::native::vg5000::Memory;
use sprite_hardware::ef9345::Sets;
use sprite_hardware::profiles::vg5000::{SPRITE_MAT, SPRITE_PAT, basic};
use sprite_i18n::tr;

pub use crate::basic::alice::{Show, placements};
pub use crate::native::vg5000::TXTTAB;

/// Plus grand numéro de ligne du BASIC (mesuré : `65529 END` est rangé,
/// `65530` ne l'est pas comme tel).
pub const MAX_LINE: u32 = 65_529;

/// Longueur maximale (numéro compris) d'une ligne produite : le BASIC garde
/// les 129 premiers caractères d'une ligne tapée (mesuré dans MAME avec
/// les deux ROM).
pub const MAX_TEXT_LINE: usize = 129;

/// Adresse de `MEMSIZ` (haut de la mémoire du BASIC, poids faible
/// d'abord) : 18719.
pub const MEMSIZ_ADDR: u16 = 0x491F;

/// Octets réservés aux chaînes (`CLEAR 50,…` : valeur du démarrage).
pub const STRING_SPACE: u32 = 50;

/// Marge laissée entre les variables et la pile du BASIC (une boucle `FOR`
/// et un `GOSUB` y rangent quelques dizaines d'octets, plus l'évaluation
/// des expressions et les 16 octets de pile du code machine).
pub const STACK_MARGIN: usize = 256;

/// Variables simples du programme (`B`, `C`, `F`, `I`, `R`, `S`, `V`, `X`,
/// `Y`).
pub const VARIABLES: usize = 9;

/// Octets d'une variable simple (nom sur 2 octets, nombre sur 4 ; mesuré
/// dans MAME, section `[vg5000-basic]`).
pub const VARIABLE_SIZE: usize = 6;

// ---------------------------------------------------------------------------
// Jetons
// ---------------------------------------------------------------------------

/// Mots-clés, jetons `$80` à `$DF` dans l'ordre (table de la ROM en `$209E`,
/// mêmes octets dans les versions 1.0 et 1.1, relue dans la mémoire de
/// MAME).
pub const KEYWORDS: [&str; 96] = [
    "END", "FOR", "NEXT", "DATA", "INPUT", "DIM", "READ", "LET", "GOTO", "RUN", "IF", "RESTORE",
    "GOSUB", "RETURN", "REM", "STOP", "ON", "LPRINT", "DEF", "POKE", "PRINT", "CONT", "LIST",
    "LLIST", "CLEAR", "RENUM", "AUTO", "LOAD", "SAVE", "CLOAD", "CSAVE", "CALL", "INIT", "SOUND",
    "PLAY", "TX", "GR", "SCREEN", "DISPLAY", "STORE", "SCROLL", "PAGE", "DELIM", "SETE", "ET",
    "EG", "CURSOR", "DISK", "MODEM", "NEW", "TAB(", "TO", "FN", "SPC(", "THEN", "NOT", "STEP", "+",
    "-", "*", "/", "^", "AND", "OR", ">", "=", "<", "SGN", "INT", "ABS", "USR", "FRE", "LPOS",
    "POS", "SQR", "RND", "LOG", "EXP", "COS", "SIN", "TAN", "ATN", "PEEK", "LEN", "STR$", "VAL",
    "ASC", "STICKX", "STICKY", "ACTION", "KEY", "LPEN", "CHR$", "LEFT$", "RIGHT$", "MID$",
];

const TOK_DATA: u8 = 0x83;
const TOK_GOTO: u8 = 0x88;
const TOK_RESTORE: u8 = 0x8B;
const TOK_GOSUB: u8 = 0x8C;
const TOK_REM: u8 = 0x8E;
const TOK_PRINT: u8 = 0x94;
const TOK_THEN: u8 = 0xB6;

/// Octet qui annonce un numéro de ligne rangé sur 2 octets.
pub const LINE_NUMBER: u8 = 0x0E;

/// Longueur du mot-clé (ou de `GO TO`, `GO SUB` espacés, que la ROM
/// reconnaît) qui commence `rest`, et son jeton.
fn keyword_at(rest: &[u8]) -> Option<(usize, u8)> {
    if let Some(k) = KEYWORDS.iter().position(|k| rest.starts_with(k.as_bytes())) {
        return Some((KEYWORDS[k].len(), 0x80 + k as u8));
    }
    // GO TO, GO SUB : espaces sautés après GO (relevé : `GO TO 10` →
    // `$88 $0E 10 0`).
    let after_go = rest.strip_prefix(b"GO")?;
    let spaces = after_go.iter().take_while(|&&b| b == b' ').count();
    let tail = &after_go[spaces..];
    if spaces == 0 {
        return None;
    }
    if tail.starts_with(b"TO") {
        Some((4 + spaces, TOK_GOTO))
    } else if tail.starts_with(b"SUB") {
        Some((5 + spaces, TOK_GOSUB))
    } else {
        None
    }
}

/// Numéro de ligne (1 à [`MAX_LINE`]) qui commence `rest` après des
/// espaces : nombre d'octets lus et valeur ; `None` si aucun chiffre ne
/// suit, ou pour 0 (que la ROM laisse en ASCII).
fn line_ref(rest: &[u8]) -> Result<Option<(usize, u16)>, FormatError> {
    let spaces = rest.iter().take_while(|&&b| b == b' ').count();
    let digits = rest[spaces..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if digits == 0 {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&rest[spaces..spaces + digits]);
    let value: u32 = text
        .parse()
        .ok()
        .filter(|&n| n <= MAX_LINE)
        .ok_or_else(|| {
            FormatError::Unsupported(tr!("numéro de ligne {text} : 0 à {MAX_LINE} attendu"))
        })?;
    Ok((value != 0).then_some((spaces + digits, value as u16)))
}

/// Tokenise une ligne tapée `"numéro texte"` comme la ROM (`$236B`) :
/// numéro, espaces qui le suivent sautés ; chiffres, `:` et `;` recopiés ;
/// chaque mot-clé (première correspondance dans l'ordre de la table, à
/// toute position hors des chaînes) remplacé par son jeton ; texte des
/// chaînes, des `REM` et des `DATA` (jusqu'au `:`) conservé ; `?` =
/// `PRINT` ; après `GOTO`, `GOSUB`, `RESTORE` et `THEN`, un numéro de ligne
/// (espaces avant lui supprimés, puis chaque numéro d'une liste séparée
/// par des virgules) rangé en `$0E` + 2 octets, poids faible d'abord.
/// Retourne le numéro et le corps (sans le `$00` final).
///
/// ```
/// use sprite_formats::basic::vg5000::crunch;
/// let (n, body) = crunch("30 GOTO 30").unwrap();
/// assert_eq!((n, body), (30, vec![0x88, 0x0E, 30, 0]));
/// assert_eq!(crunch("5 R=PEEK(7)").unwrap().1, b"R\xC1\xD2(7)".to_vec());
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
    // Après GOTO, GOSUB, RESTORE, THEN : numéros de ligne attendus.
    let mut lines_follow = false;
    while i < bytes.len() {
        let c = bytes[i];
        if lines_follow {
            lines_follow = false;
            if let Some((len, value)) = line_ref(&bytes[i..])? {
                out.push(LINE_NUMBER);
                out.extend(value.to_le_bytes());
                i += len;
                if bytes.get(i) == Some(&b',') {
                    out.push(b',');
                    i += 1;
                    lines_follow = true;
                }
                continue;
            }
        }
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
        if (0x30..=0x3B).contains(&c) {
            out.push(c);
            i += 1;
            continue;
        }
        match keyword_at(&bytes[i..]) {
            Some((len, tok)) => {
                rem = tok == TOK_REM;
                data = tok == TOK_DATA;
                lines_follow = matches!(tok, TOK_GOTO | TOK_GOSUB | TOK_RESTORE | TOK_THEN);
                out.push(tok);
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
/// texte, numéros croissants) rangé à partir de [`TXTTAB`] : lignes
/// (adresse de la suivante et numéro, poids faible d'abord, corps, `$00`),
/// puis deux octets nuls (de `TXTTAB` à `VARTAB` − 1).
///
/// ```
/// use sprite_formats::basic::vg5000::tokenize;
/// let m = tokenize("10 END\n").unwrap();
/// assert_eq!(m, vec![0x02, 0x4A, 10, 0, 0x80, 0, 0, 0]);
/// ```
///
/// # Erreurs
/// Ligne refusée par [`crunch`], numéros non croissants, programme au-delà
/// de 64 Kio.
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
        let next = usize::from(TXTTAB) + out.len() + 5 + body.len();
        let next = u16::try_from(next)
            .map_err(|_| FormatError::Unsupported(tr!("programme au-delà de 64 Kio")))?;
        out.extend(next.to_le_bytes());
        out.extend((number as u16).to_le_bytes());
        out.extend(body);
        out.push(0);
    }
    out.extend([0, 0]);
    Ok(out)
}

// ---------------------------------------------------------------------------
// Bloc de code machine
// ---------------------------------------------------------------------------

/// Préambule du bloc (points d'entrée `CALL B` et `CALL B+2`), suivi des
/// routines `vg5000_chars` et `vg5000_draw` ([`crate::asm::VG5000_SPRITE`]).
pub const ENTRY_SOURCE: &str = r#"; vg5000_bas : points d'entrée CALL des sprites (BASIC du VG 5000), en tête du bloc B.
;   CPU Z80, sjasmplus ; code sans adresse absolue (le bloc marche à toute adresse).
;   CALL B : recopie de l'écran par la ROM coupée, EF9345 en codes longs, caractères chargés,
;   page remplie de cellules unies (fond en B+9 : couleur 0 à 7, ou 8 : (colonne + rangée) mod 8).
;   CALL B+2 : frame F (B+6) du sprite S (B+5) en colonne X (B+7), rangée Y (B+8) ;
;   code en B+10 : 0 affiché, 1 hors de l'écran (rien d'écrit), 2 sprite ou frame inexistant.
;   Entrée : DE = adresse appelée (CALL des ROM 1.0 et 1.1), HL = pointeur du texte du BASIC.
;   HL, IX et IY rendus intacts ; interruptions masquées pendant l'appel, rétablies au retour.
vbas:
        or a                    ; B+0 : CALL B : C = 0 (préparation)
        db $3E                  ; B+1 : LD A,n, qui absorbe l'octet suivant
        scf                     ; B+2 : CALL B+2 : C = 1 (affichage)
        jr bas_entry
bas_s:  db 0                    ; B+5 : sprite S
bas_f:  db 0                    ; B+6 : frame F
bas_x:  db 0                    ; B+7 : colonne X (0-39)
bas_y:  db 0                    ; B+8 : rangée Y (0-23)
bas_bg: db 0                    ; B+9 : fond (0-7, ou 8)
bas_r:  db 0                    ; B+10 : code rendu
bas_ind:                        ; B+11 : valeurs et commandes IND (écrites par l'éditeur)
        db $77,$83              ; PAT : codes longs (bit 7 à 0)
        db $2E,$82              ; MAT : curseur éteint, marge cyan
        db $00,$84              ; DOR (B+15) : adresses des jeux redéfinis
        db $08,$87              ; ROR : page en bloc 0, YOR = 8
bas_blank:
        db $00                  ; B+19 : octet B du caractère vide (premier jeu)
bas_attr:
        db 0,0,0,0,0,0,0,0      ; B+20 : octets A d'une cellule unie de couleur 0 à 7
bas_chars:
        dw 0                    ; B+28 : position de la table des caractères (depuis B)
bas_table:
        dw 0                    ; B+30 : position de la table des sprites (depuis B)
bas_entry:
        push hl                 ; pointeur du texte du BASIC
        push ix
        push iy
        push de
        pop iy                  ; IY = adresse appelée (DE)
        jr nc,be_base
        dec iy
        dec iy                  ; CALL B+2 : IY = B
be_base:
        di                      ; interruptions masquées pendant l'appel (C intact)
        ld hl,$47FB
        res 0,(hl)              ; recopie de l'écran par la ROM coupée
        jr nc,bas_init
bas_draw:
        ld (iy+bas_r-vbas),2    ; code 2 : sprite ou frame inexistant
        push iy
        pop de                  ; DE = B
        ld l,(iy+bas_table-vbas)
        ld h,(iy+bas_table-vbas+1)
        add hl,de               ; HL = table : N, nombres de frames, premières frames, positions
        ld c,(hl)               ; C = N
        ld b,0
        ld a,(iy+bas_s-vbas)
        cp c
        jr nc,bas_end           ; S >= N
        inc hl                  ; HL = nombres de frames
        ld e,a
        ld d,0                  ; DE = S
        push hl
        add hl,de
        ld a,(iy+bas_f-vbas)
        cp (hl)
        pop hl
        jr nc,bas_end           ; F >= nombre de frames du sprite S
        add hl,bc               ; HL = rangs des premières frames
        push hl
        add hl,de
        add a,(hl)              ; A = rang de la frame (255 frames au plus : sans retenue)
        pop hl
        add hl,bc               ; HL = positions des frames (2 octets, poids faible d'abord)
        ld e,a
        add hl,de
        add hl,de
        ld e,(hl)
        inc hl
        ld d,(hl)               ; DE = position de la frame depuis B
        push iy
        pop hl
        add hl,de               ; HL = frame
        push iy
        pop de
        push hl
        ld hl,bd_back-vbas
        add hl,de
        ex (sp),hl              ; adresse de retour : bd_back ; HL = frame
        push de
        pop ix
        ld bc,vg5000_draw-vbas
        add ix,bc
        ld d,(iy+bas_x-vbas)    ; D = colonne
        ld e,(iy+bas_y-vbas)    ; E = rangée
        jp (ix)                 ; vg5000_draw : C = 1 si la frame déborde
bd_back:
        ld a,0
        adc a,a                 ; A = C : 0 affiché, 1 hors de l'écran
        ld (iy+bas_r-vbas),a
bas_end:
        pop iy
        pop ix
        pop hl                  ; pointeur du texte du BASIC
        ei                      ; le BASIC tourne interruptions autorisées
        ret
bas_init:
        push iy
        pop hl
        ld bc,bas_ind-vbas
        add hl,bc
        ld b,4                  ; PAT, MAT, DOR, ROR
bi_ind:
        ld a,$20                ; R0 : état
        out ($8F),a
bi_iw:
        in a,($CF)
        rla                     ; bit 7 (occupé) dans C
        jr c,bi_iw
        ld a,$21                ; R1 = C
        out ($8F),a
        ld a,(hl)
        out ($CF),a
        inc hl
        ld a,$28                ; R0 avec XQR : commande IND
        out ($8F),a
        ld a,(hl)
        out ($CF),a
        inc hl
        djnz bi_ind
        push iy
        pop de                  ; DE = B
        ld hl,bi_chars-vbas
        add hl,de
        push hl                 ; adresse de retour : bi_chars
        ld l,(iy+bas_chars-vbas)
        ld h,(iy+bas_chars-vbas+1)
        add hl,de               ; HL = table des caractères
        push de
        pop ix
        ld bc,vg5000_chars-vbas
        add ix,bc
        jp (ix)                 ; vg5000_chars (interruptions masquées : le restent)
bi_chars:
        ld e,0                  ; E = Y du tampon : 0, puis 8 à 31
        ld c,0                  ; C = rangée de l'écran (0 = rangée de service)
bi_line:
        ld d,0                  ; D = colonne
bi_cell:
        ld a,$20
        out ($8F),a
bi_cw:
        in a,($CF)
        rla
        jr c,bi_cw
        ld a,$21                ; R1 = 0 : caractère vide
        out ($8F),a
        xor a
        out ($CF),a
        ld a,$22                ; R2 = B du caractère vide
        out ($8F),a
        ld a,(iy+bas_blank-vbas)
        out ($CF),a
        ld a,(iy+bas_bg-vbas)   ; couleur : fond, ou (colonne + rangée) mod 8 si fond > 7
        cp 8
        jr c,bi_col
        ld a,d
        add a,c
bi_col:
        and 7
        push de
        add a,bas_attr-vbas
        ld e,a
        ld d,0
        push iy
        pop hl
        add hl,de
        pop de
        ld a,$23                ; R3 = A
        out ($8F),a
        ld a,(hl)
        out ($CF),a
        ld a,$26                ; R6 = Y
        out ($8F),a
        ld a,e
        out ($CF),a
        ld a,$27                ; R7 = colonne
        out ($8F),a
        ld a,d
        out ($CF),a
        ld a,$28                ; KRF : R1, R2, R3 -> C, B, A
        out ($8F),a
        xor a
        out ($CF),a
        inc d
        ld a,d
        cp 40
        jr nz,bi_cell
        ld a,e
        or a
        jr nz,bi_next
        ld e,7                  ; après la rangée de service : Y = 8
bi_next:
        inc e
        inc c
        ld a,c
        cp 25
        jr nz,bi_line
        xor a
        ld (iy+bas_r-vbas),a    ; code 0
        pop iy
        pop ix
        pop hl                  ; pointeur du texte du BASIC
        ei
        ret
"#;

/// Source complète du code du bloc (préambule, puis les routines de
/// `vg5000-asm`).
pub fn code_source() -> String {
    format!("{ENTRY_SOURCE}{}", crate::asm::VG5000_SPRITE)
}

/// Octets produits par sjasmplus pour [`code_source`] (508 octets,
/// identiques à toute adresse : le code ne contient aucune adresse
/// interne absolue). Les octets du descripteur (`DOR`, octet B du
/// caractère vide, octets A du fond, positions des tables) sont remplis
/// par [`block`].
#[rustfmt::skip]
pub const CODE: [u8; 508] = [
    0xB7, 0x3E, 0x37, 0x18, 0x1B, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x77,
    0x83, 0x2E, 0x82, 0x00, 0x84, 0x08, 0x87, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xE5, 0xDD, 0xE5, 0xFD,
    0xE5, 0xD5, 0xFD, 0xE1, 0x30, 0x04, 0xFD, 0x2B, 0xFD, 0x2B, 0xF3, 0x21,
    0xFB, 0x47, 0xCB, 0x86, 0x30, 0x5A, 0xFD, 0x36, 0x0A, 0x02, 0xFD, 0xE5,
    0xD1, 0xFD, 0x6E, 0x1E, 0xFD, 0x66, 0x1F, 0x19, 0x4E, 0x06, 0x00, 0xFD,
    0x7E, 0x05, 0xB9, 0x30, 0x3C, 0x23, 0x5F, 0x16, 0x00, 0xE5, 0x19, 0xFD,
    0x7E, 0x06, 0xBE, 0xE1, 0x30, 0x2F, 0x09, 0xE5, 0x19, 0x86, 0xE1, 0x09,
    0x5F, 0x19, 0x19, 0x5E, 0x23, 0x56, 0xFD, 0xE5, 0xE1, 0x19, 0xFD, 0xE5,
    0xD1, 0xE5, 0x21, 0x83, 0x00, 0x19, 0xE3, 0xD5, 0xDD, 0xE1, 0x01, 0x83,
    0x01, 0xDD, 0x09, 0xFD, 0x56, 0x07, 0xFD, 0x5E, 0x08, 0xDD, 0xE9, 0x3E,
    0x00, 0x8F, 0xFD, 0x77, 0x0A, 0xFD, 0xE1, 0xDD, 0xE1, 0xE1, 0xFB, 0xC9,
    0xFD, 0xE5, 0xE1, 0x01, 0x0B, 0x00, 0x09, 0x06, 0x04, 0x3E, 0x20, 0xD3,
    0x8F, 0xDB, 0xCF, 0x17, 0x38, 0xFB, 0x3E, 0x21, 0xD3, 0x8F, 0x7E, 0xD3,
    0xCF, 0x23, 0x3E, 0x28, 0xD3, 0x8F, 0x7E, 0xD3, 0xCF, 0x23, 0x10, 0xE5,
    0xFD, 0xE5, 0xD1, 0x21, 0xCD, 0x00, 0x19, 0xE5, 0xFD, 0x6E, 0x1C, 0xFD,
    0x66, 0x1D, 0x19, 0xD5, 0xDD, 0xE1, 0x01, 0x3C, 0x01, 0xDD, 0x09, 0xDD,
    0xE9, 0x1E, 0x00, 0x0E, 0x00, 0x16, 0x00, 0x3E, 0x20, 0xD3, 0x8F, 0xDB,
    0xCF, 0x17, 0x38, 0xFB, 0x3E, 0x21, 0xD3, 0x8F, 0xAF, 0xD3, 0xCF, 0x3E,
    0x22, 0xD3, 0x8F, 0xFD, 0x7E, 0x13, 0xD3, 0xCF, 0xFD, 0x7E, 0x09, 0xFE,
    0x08, 0x38, 0x02, 0x7A, 0x81, 0xE6, 0x07, 0xD5, 0xC6, 0x14, 0x5F, 0x16,
    0x00, 0xFD, 0xE5, 0xE1, 0x19, 0xD1, 0x3E, 0x23, 0xD3, 0x8F, 0x7E, 0xD3,
    0xCF, 0x3E, 0x26, 0xD3, 0x8F, 0x7B, 0xD3, 0xCF, 0x3E, 0x27, 0xD3, 0x8F,
    0x7A, 0xD3, 0xCF, 0x3E, 0x28, 0xD3, 0x8F, 0xAF, 0xD3, 0xCF, 0x14, 0x7A,
    0xFE, 0x28, 0x20, 0xAF, 0x7B, 0xB7, 0x20, 0x02, 0x1E, 0x07, 0x1C, 0x0C,
    0x79, 0xFE, 0x19, 0x20, 0xA0, 0xAF, 0xFD, 0x77, 0x0A, 0xFD, 0xE1, 0xDD,
    0xE1, 0xE1, 0xFB, 0xC9, 0xED, 0x57, 0xF5, 0xF3, 0x46, 0x23, 0x4E, 0x23,
    0x78, 0xB1, 0x28, 0x37, 0xC5, 0x56, 0x23, 0x5E, 0x23, 0x06, 0x0A, 0x3E,
    0x20, 0xD3, 0x8F, 0xDB, 0xCF, 0x17, 0x38, 0xFB, 0x3E, 0x21, 0xD3, 0x8F,
    0x7E, 0xD3, 0xCF, 0x23, 0x3E, 0x26, 0xD3, 0x8F, 0x7A, 0xD3, 0xCF, 0x3E,
    0x27, 0xD3, 0x8F, 0x7B, 0xD3, 0xCF, 0xC6, 0x04, 0x5F, 0x3E, 0x28, 0xD3,
    0x8F, 0x3E, 0x30, 0xD3, 0xCF, 0x10, 0xD4, 0xC1, 0x0B, 0x18, 0xC5, 0xF1,
    0xE0, 0xFB, 0xC9, 0xED, 0x57, 0xF5, 0xF3, 0x4E, 0x23, 0x46, 0x23, 0x78,
    0xB7, 0x28, 0x62, 0x83, 0x38, 0x65, 0xFE, 0x19, 0x30, 0x61, 0x79, 0xB7,
    0x28, 0x57, 0x82, 0x38, 0x5A, 0xFE, 0x29, 0x30, 0x56, 0x7B, 0xC6, 0x08,
    0x5F, 0xC5, 0xD5, 0x41, 0x23, 0x7E, 0x2B, 0xB7, 0x28, 0x38, 0x4F, 0x3E,
    0x20, 0xD3, 0x8F, 0xDB, 0xCF, 0x17, 0x38, 0xFB, 0x3E, 0x21, 0xD3, 0x8F,
    0x7E, 0xD3, 0xCF, 0x3E, 0x22, 0xD3, 0x8F, 0x79, 0xD3, 0xCF, 0x23, 0x23,
    0x3E, 0x23, 0xD3, 0x8F, 0x7E, 0xD3, 0xCF, 0x2B, 0x2B, 0x3E, 0x26, 0xD3,
    0x8F, 0x7B, 0xD3, 0xCF, 0x3E, 0x27, 0xD3, 0x8F, 0x7A, 0xD3, 0xCF, 0x3E,
    0x28, 0xD3, 0x8F, 0xAF, 0xD3, 0xCF, 0x23, 0x23, 0x23, 0x14, 0x10, 0xBC,
    0xD1, 0xC1, 0x1C, 0x10, 0xB4, 0xF1, 0x37, 0x3F, 0xE0, 0xFB, 0xC9, 0xF1,
    0x37, 0xE0, 0xFB, 0xC9,
];

/// `CALL B+2` : affichage d'une frame.
pub const DRAW_ENTRY: u16 = 2;
/// Décalage du numéro de sprite (`POKE B+5,S`).
pub const SPRITE_OFFSET: u16 = 5;
/// Décalage du numéro de frame (`POKE B+6,F`).
pub const FRAME_OFFSET: u16 = 6;
/// Décalage de la colonne (`POKE B+7,X`).
pub const COL_OFFSET: u16 = 7;
/// Décalage de la rangée (`POKE B+8,Y`).
pub const ROW_OFFSET: u16 = 8;
/// Décalage du fond (`POKE B+9,c` avant `CALL B` : couleur 0 à 7, ou 8 pour
/// la diagonale de l'exemple).
pub const BACKGROUND_OFFSET: u16 = 9;
/// Décalage du code rendu (`R=PEEK(B+10)`).
pub const RESULT_OFFSET: u16 = 10;
/// Valeurs et commandes `IND` (`PAT`, `MAT`, `DOR`, `ROR`).
const IND_OFFSET: usize = 11;
/// Octet B du caractère vide.
const BLANK_OFFSET: usize = 19;
/// Octets A des 8 fonds unis.
const ATTR_OFFSET: usize = 20;
/// Position de la table des caractères (2 octets, poids faible d'abord).
const CHARS_OFFSET: usize = 28;
/// Position de la table des sprites (2 octets, poids faible d'abord).
const TABLE_OFFSET: usize = 30;

/// Frames encodées (`.vgf` de `vg5000-chars`) d'un sprite.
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

/// Taille du bloc : code, table des caractères `chars`, table des sprites
/// et frames.
pub fn block_len(chars: &[u8], sprites: &[SpriteFrames]) -> usize {
    CODE.len()
        + chars.len()
        + table_len(sprites)
        + sprites
            .iter()
            .flat_map(|s| s.frames.iter().map(Vec::len))
            .sum::<usize>()
}

/// Bloc chargé en `B` : [`CODE`] et son descripteur (`PAT` codes longs,
/// `MAT` curseur éteint, `DOR` des jeux `sets`, `ROR` = `$08`, octet B du
/// caractère vide, octets A des 8 fonds unis, fond `background`, positions
/// des tables), table des caractères `chars` (`.vgc`), table des sprites
/// (N, nombre de frames de chaque sprite, rang de sa première frame,
/// position de chaque frame **depuis le début du bloc** sur 2 octets,
/// poids faible d'abord), frames. Indépendant de l'adresse de chargement.
///
/// # Erreurs
/// Aucun sprite, sprite sans frame, plus de 255 sprites ou de 255 frames en
/// tout, table des caractères tronquée, fond au-delà de 8, bloc de plus de
/// 65 535 octets.
///
/// # Exemple
/// ```
/// use sprite_formats::basic::vg5000::{CODE, SpriteFrames, block, block_len};
/// use sprite_hardware::ef9345::BICHROME_UPPER;
/// let chars = [0, 0];
/// let s = [SpriteFrames { name: "A".into(), frames: vec![vec![1, 1, 0, 0x80, 0x11]] }];
/// let b = block(BICHROME_UPPER, 8, &chars, &s).unwrap();
/// assert_eq!(b.len(), block_len(&chars, &s));
/// assert_eq!(b[9], 8); // fond
/// let t = CODE.len() + 2;
/// assert_eq!(u16::from_le_bytes([b[30], b[31]]) as usize, t);
/// assert_eq!(&b[t..t + 5], &[1, 1, 0, (t + 5) as u8, ((t + 5) >> 8) as u8]);
/// ```
pub fn block(
    sets: Sets,
    background: u8,
    chars: &[u8],
    sprites: &[SpriteFrames],
) -> Result<Vec<u8>, FormatError> {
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
    let glyphs = match chars {
        [hi, lo, rest @ ..] => usize::from(u16::from_be_bytes([*hi, *lo])) * 12 == rest.len(),
        _ => false,
    };
    if !glyphs {
        return Err(FormatError::Corrupt(tr!(
            "table des caractères VG 5000 tronquée"
        )));
    }
    if background > 8 {
        return Err(FormatError::Unsupported(tr!(
            "fond {background} : couleur 0 à 7, ou 8 (diagonale) attendu"
        )));
    }
    let len = block_len(chars, sprites);
    if len > usize::from(u16::MAX) {
        return Err(FormatError::Unsupported(tr!(
            "bloc de {len} octets : plus que les 65 535 adressables par le Z80"
        )));
    }
    let mut out = CODE.to_vec();
    out[BACKGROUND_OFFSET as usize] = background;
    out[IND_OFFSET..IND_OFFSET + 8].copy_from_slice(&[
        SPRITE_PAT,
        0x83,
        SPRITE_MAT,
        0x82,
        sets.dor,
        0x84,
        basic::ROR,
        0x87,
    ]);
    out[BLANK_OFFSET] = sets.b_bytes.first().copied().unwrap_or(0);
    for c in 0..8u8 {
        out[ATTR_OFFSET + usize::from(c)] = crate::native::ef9345::plain_attribute(sets.kind, c);
    }
    let chars_at = out.len() as u16;
    out[CHARS_OFFSET..CHARS_OFFSET + 2].copy_from_slice(&chars_at.to_le_bytes());
    out.extend_from_slice(chars);
    let table_at = out.len() as u16;
    out[TABLE_OFFSET..TABLE_OFFSET + 2].copy_from_slice(&table_at.to_le_bytes());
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

/// Source sjasmplus du code du bloc chargé en `base`, fournie avec le
/// programme pour référence (descripteur, tables et frames écrits par
/// l'éditeur : voir le manifeste).
pub fn block_source(base: u16) -> String {
    format!(
        "; Bloc de code machine du programme BASIC du VG 5000, lu par READ/POKE en {base} (${hex}).\n; CPU Z80, assembleur sjasmplus ; ROM 1.0 et 1.1.\n        org ${hex}\n{}        ; table des caractères, table des sprites et frames (voir le manifeste)\n",
        code_source(),
        hex = format_args!("{base:04X}")
    )
}

// ---------------------------------------------------------------------------
// Programme
// ---------------------------------------------------------------------------

/// Valeur que `POKE`, `PEEK`, `CALL` et `CLEAR` acceptent pour l'adresse
/// `addr` : de `$8000` à `$FFFF`, négative (`addr − 65536`), la ROM
/// n'acceptant que −32 768 à 32 767.
///
/// ```
/// use sprite_formats::basic::vg5000::signed;
/// assert_eq!((signed(0x7000), signed(0x9C40), signed(0xFFFF)), (28672, -25536, -1));
/// ```
pub fn signed(addr: u16) -> i32 {
    i32::from(addr as i16)
}

/// Paramètres du programme.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Jeux du mode (`DOR`, octet B du caractère vide, sorte de cellule).
    pub sets: Sets,
    /// Mémoire visée (bloc sous [`Memory::memsize`]).
    pub memory: Memory,
    /// Table des caractères `.vgc` (N sur 2 octets, poids fort d'abord,
    /// puis 12 octets par caractère : R6, R7, 10 tranches).
    pub chars: &'a [u8],
    /// Sprites (frames encodées).
    pub sprites: &'a [SpriteFrames],
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Affichages de l'exemple (`None` : pas d'exemple, fond noir et
    /// boucle finale juste après la préparation).
    pub example: Option<&'a [Show]>,
    /// Titre (premier `REM`).
    pub title: &'a str,
    /// Ligne `REM` d'aide sur les codes rendus, après celle de l'appel.
    pub codes_help: &'a str,
    /// Ligne `REM` qui rappelle la boucle finale (le programme ne rend
    /// jamais la main au BASIC).
    pub loop_help: &'a str,
    /// Message affiché si la RAM de la machine est plus petite que celle de
    /// l'option `memoire` (32 ou 48 Ko).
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
    /// Bloc (code, caractères, table, frames).
    pub block: Vec<u8>,
    /// Nombre de caractères chargés.
    pub glyphs: usize,
    /// Somme de toutes les valeurs des `DATA` (`C`).
    pub checksum: u32,
    /// Première ligne du sous-programme d'affichage (`GOSUB`).
    pub draw_line: u32,
    /// Ligne de la boucle finale `N GOTO N`.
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

/// Construit le programme, le bloc et la mémoire tokenisée (voir le
/// module).
///
/// # Erreurs
/// Bloc invalide ([`block`]), numérotation au-delà de [`MAX_LINE`], ligne
/// trop longue, ou programme et bloc qui ne tiennent pas dans la mémoire
/// visée (programme en [`TXTTAB`], variables et [`STACK_MARGIN`] octets de
/// pile sous les [`STRING_SPACE`] octets des chaînes, eux-mêmes sous le
/// bloc) : le message donne l'excédent en octets et une piste.
///
/// # Exemple
/// ```
/// use sprite_formats::basic::vg5000::{Params, SpriteFrames, program};
/// use sprite_formats::native::vg5000::Memory;
/// use sprite_hardware::profiles::vg5000::sets_of;
/// let chars = [0, 0];
/// let sprites = [SpriteFrames { name: "A".into(), frames: vec![vec![1, 1, 0, 0x80, 0x11]] }];
/// let g = program(&Params {
///     sets: sets_of("sw-bichrome").unwrap(),
///     memory: Memory::K16,
///     chars: &chars,
///     sprites: &sprites,
///     start: 10,
///     step: 10,
///     example: None,
///     title: "DEMO",
///     codes_help: "R",
///     loop_help: "BOUCLE",
///     memory_message: "RAM",
///     data_message: "DATA",
/// })?;
/// assert_eq!(usize::from(g.base) + g.block.len() - 1, usize::from(Memory::K16.memsize()));
/// assert!(g.text.contains(&format!("CLEAR 50,{}\n", g.base - 1)));
/// assert!(g.text.contains("POKE B+9,0:CALL B\n"));
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let background = if p.example.is_some() { 8 } else { 0 };
    let probe = block(p.sets, background, p.chars, p.sprites)?;
    let len = probe.len();
    let top = usize::from(p.memory.memsize());
    let hint = || match p.memory {
        Memory::K16 => tr!(
            "réduire les frames (option frames) ou viser une extension de mémoire (memoire=32 ou memoire=48)"
        ),
        Memory::K32 => tr!("réduire les frames (option frames) ou viser 48 Ko (memoire=48)"),
        Memory::K48 => tr!("réduire les frames (option frames)"),
    };
    let base = (top + 1)
        .checked_sub(len)
        .filter(|&b| b > usize::from(TXTTAB))
        .ok_or_else(|| {
            FormatError::Unsupported(tr!(
                "bloc de {len} octets : ne tient pas sous {top} ; {}",
                hint()
            ))
        })?;
    // B + I reste du même côté de 32 767 (POKE n'accepte que −32 768 à
    // 32 767, voir signed) : un bloc à cheval sur $8000 ferait plus de
    // 16 Ko avec memoire=32 (32 Ko avec memoire=48), et ses DATA (au moins
    // 2 octets par valeur) ne tiendraient pas sous lui.
    if base < 0x8000 && base + len > 0x8000 {
        return Err(FormatError::Unsupported(tr!(
            "bloc de {len} octets en {base} : à cheval sur 32 768 ; {}",
            hint()
        )));
    }
    let base = base as u16;
    let block = probe;
    let glyphs = (p.chars.len() - 2) / 12;
    let checksum: u32 = block.iter().map(|&b| u32::from(b)).sum();

    // Lignes, avant numérotation : `None` = lignes complétées quand les
    // numéros sont connus.
    let mut head: Vec<Option<String>> = vec![Some(format!("REM {}", p.title))];
    head.push(None);
    head.push(Some(format!("REM {}", p.codes_help)));
    head.push(None);
    if p.memory != Memory::K16 {
        // MEMSIZ ($491F) fixé par la ROM au démarrage selon la RAM : plus
        // bas que B − 1 si la RAM visée manque (après le CLEAR qui suit, il
        // vaut B − 1 : un second RUN passe).
        head.push(Some(format!(
            "IF PEEK({m})+256*PEEK({m1})<{} THEN PRINT \"{}\":END",
            base - 1,
            p.memory_message,
            m = MEMSIZ_ADDR,
            m1 = MEMSIZ_ADDR + 1
        )));
    }
    head.push(Some(format!("CLEAR {STRING_SPACE},{}", signed(base - 1))));
    head.push(Some(format!("B={}:C=0", signed(base))));
    head.push(Some(format!(
        "FOR I=0 TO {}:READ V:POKE B+I,V:C=C+V:NEXT I",
        block.len() - 1
    )));
    head.push(Some(format!(
        "IF C<>{checksum} THEN PRINT \"{}\":END",
        p.data_message
    )));
    head.push(Some(format!(
        "POKE B+{BACKGROUND_OFFSET},{background}:CALL B"
    )));
    let shows = p.example.unwrap_or(&[]);
    let first_call = head.len();
    head.extend(shows.iter().map(|_| None));
    let end_index = head.len();
    head.push(None);
    let number_of = |i: usize| p.start + p.step * i as u32;
    let draw_index = head.len();
    let d = number_of(draw_index);
    let end_line = number_of(end_index);
    let sub = [
        "R=3:IF S<0 OR F<0 OR X<0 OR Y<0 OR S>255 OR F>255 OR X>255 OR Y>255 THEN RETURN"
            .to_owned(),
        "IF S<>INT(S) OR F<>INT(F) OR X<>INT(X) OR Y<>INT(Y) THEN RETURN".to_owned(),
        format!(
            "POKE B+{SPRITE_OFFSET},S:POKE B+{FRAME_OFFSET},F:POKE B+{COL_OFFSET},X:POKE B+{ROW_OFFSET},Y"
        ),
        format!("CALL B+{DRAW_ENTRY}:R=PEEK(B+{RESULT_OFFSET}):RETURN"),
    ];
    let lines_sub = sub.len();
    let mut lines: Vec<(u32, String)> = head
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            let n = number_of(i);
            let text = match item {
                Some(t) => t,
                None if i == 1 => format!("REM S=SPRITE F=FRAME X=0-39 Y=0-23 GOSUB {d}"),
                None if i == 3 => format!("REM {} {end_line}", p.loop_help),
                None if i == end_index => format!("GOTO {n}"),
                None => {
                    let s = shows.get(i - first_call).copied().unwrap_or(Show {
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
    let data_line = number_of(draw_index + lines_sub);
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
    // Fin des variables + pile, sous l'espace des chaînes (MEMSIZ = B − 1
    // après CLEAR 50,B−1 ; pile sous MEMSIZ − 50).
    let need = usize::from(TXTTAB) + program.len() + VARIABLE_SIZE * VARIABLES + STACK_MARGIN;
    let stack_top = usize::from(base) - 1 - STRING_SPACE as usize;
    if need > stack_top {
        return Err(FormatError::Unsupported(tr!(
            "mémoire insuffisante : programme BASIC de {} octets en {}, variables, {STACK_MARGIN} octets de pile et {STRING_SPACE} de chaînes sous le bloc de {} octets en {base} : {} octets de trop (memoire={}) ; {}",
            program.len(),
            TXTTAB,
            block.len(),
            need - stack_top,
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
        end_line,
        data_line,
        spare: stack_top - need,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_hardware::profiles::vg5000::sets_of;

    fn h(s: &str) -> Vec<u8> {
        s.split(' ')
            .map(|x| u8::from_str_radix(x, 16).unwrap())
            .collect()
    }

    /// Lignes tapées dans MAME (ROM 1.1 et 1.0) et octets relevés dans sa
    /// mémoire (section `[vg5000-basic]`).
    #[test]
    fn crunch_matches_the_rom() {
        let c = |s: &str| crunch(s).unwrap().1;
        assert_eq!(c("10 REM ABC"), h("8e 20 41 42 43"));
        assert_eq!(
            c("20 FOR I=0 TO 7:READ V:POKE 28672+I,V:NEXT I"),
            h(
                "81 20 49 c1 30 20 b3 20 37 3a 86 20 56 3a 93 20 32 38 36 37 32 b9 49 2c 56 3a 82 20 49"
            )
        );
        assert_eq!(
            c("30 POKE 18427,0:CALL 28672"),
            h("93 20 31 38 34 32 37 2c 30 3a 9f 20 32 38 36 37 32")
        );
        assert_eq!(
            c("60 IF PEEK(18719)+256*PEEK(18720)<32000 THEN PRINT \"MEMOIRE\":END"),
            h(
                "8a 20 d2 28 31 38 37 31 39 29 b9 32 35 36 bb d2 28 31 38 37 32 30 29 c2 33 32 30 30 30 20 b6 20 94 20 22 4d 45 4d 4f 49 52 45 22 3a 80"
            )
        );
        assert_eq!(
            c("70 CLEAR 50,28671:B=28672:C=0"),
            h("98 20 35 30 2c 32 38 36 37 31 3a 42 c1 32 38 36 37 32 3a 43 c1 30")
        );
        assert_eq!(
            c("90 X=-1:Y=1E9:S=0.5:R=PEEK(B+9):A$=\"REM DATA\""),
            h(
                "58 c1 ba 31 3a 59 c1 31 45 39 3a 53 c1 30 2e 35 3a 52 c1 d2 28 42 b9 39 29 3a 41 24 c1 22 52 45 4d 20 44 41 54 41 22"
            )
        );
        assert_eq!(c("96 ?A;B,C"), h("94 41 3b 42 2c 43"));
        assert_eq!(
            c("99 IF X>=1 AND Y<>2 OR NOT Z THEN 10"),
            h("8a 20 58 c0 c1 31 20 be 20 59 c2 c0 32 20 bf 20 b7 20 5a 20 b6 0e 0a 00")
        );
        assert_eq!(c("101   A=1"), h("41 c1 31"));
        assert_eq!(
            c("102 FORI=1TO2STEP3:NEXTI,J"),
            h("81 49 c1 31 b3 32 b8 33 3a 82 49 2c 4a")
        );
        assert_eq!(
            c("103 X=INT(I/4)*4-1:R=USR(0):RETURN"),
            h("58 c1 c4 28 49 bc 34 29 bb 34 ba 31 3a 52 c1 c6 28 30 29 3a 8d")
        );
        assert_eq!(
            c("104 DATA X Y,PRINT,\"A:B\" :PRINT"),
            h("83 20 58 20 59 2c 50 52 49 4e 54 2c 22 41 3a 42 22 20 3a 94")
        );
        assert_eq!(
            c("106 A=B<>C:A=B>=C:A=B=<C:A=-B"),
            h("41 c1 42 c2 c0 43 3a 41 c1 42 c0 c1 43 3a 41 c1 42 c1 c2 43 3a 41 c1 ba 42")
        );
        assert_eq!(c("107 REM !\"#$%&'()*+,-./:;<=>?@[]^_|"), {
            let mut v = vec![0x8E, 0x20];
            v.extend(b"!\"#$%&'()*+,-./:;<=>?@[]^_|");
            v
        });
        // Numéros de ligne après GOTO, GOSUB : $0E + 2 octets.
        assert_eq!(c("110 GO TO 10"), h("88 0e 0a 00"));
        assert_eq!(c("111 GO SUB 20"), h("8c 0e 14 00"));
        assert_eq!(
            c("112 ON X GOTO 10,20, 30"),
            h("90 20 58 20 88 0e 0a 00 2c 0e 14 00 2c 0e 1e 00")
        );
        assert_eq!(c("113 GOTO0"), h("88 30"));
        assert_eq!(c("114 GOTO 00012"), h("88 0e 0c 00"));
        assert_eq!(c("65529 END"), vec![0x80]);
    }

    #[test]
    fn keyword_table_is_complete_and_ordered() {
        assert_eq!(KEYWORDS[0], "END");
        assert_eq!(KEYWORDS[usize::from(TOK_PRINT - 0x80)], "PRINT");
        assert_eq!(KEYWORDS[0x9F - 0x80], "CALL");
        assert_eq!(KEYWORDS[0xD2 - 0x80], "PEEK");
        assert_eq!(KEYWORDS[95], "MID$");
        // Chaque mot seul donne son jeton (sauf REM, DATA, qui ne changent
        // rien, et les mots qui commencent par un plus court placé avant).
        for (k, w) in KEYWORDS.iter().enumerate() {
            let (_, body) = crunch(&format!("1 {w}")).unwrap();
            assert_eq!(body[0], 0x80 + k as u8, "{w}");
        }
    }

    #[test]
    fn crunch_and_tokenize_refuse_bad_lines() {
        assert!(crunch("REM SANS NUMERO").is_err());
        assert!(crunch("65530 END").is_err());
        assert!(crunch("10 print").is_err());
        assert!(crunch(&format!("10 REM {}", "A".repeat(123))).is_err());
        assert!(crunch(&format!("10 REM {}", "A".repeat(122))).is_ok());
        assert!(tokenize("20 END\n10 END\n").is_err());
    }

    #[test]
    fn tokenize_links_lines_from_txttab() {
        // Programme de la cassette TESTB, chargé et lancé dans MAME.
        let m = tokenize("10 POKE 18427,0\n20 GOTO 20\n").unwrap();
        assert_eq!(
            m,
            h("0a 4a 0a 00 93 20 31 38 34 32 37 2c 30 00 13 4a 14 00 88 0e 14 00 00 00 00")
        );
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

    fn chars(n: usize) -> Vec<u8> {
        let mut t = (n as u16).to_be_bytes().to_vec();
        for j in 0..n {
            t.extend([0x20, j as u8]);
            t.extend((0..10).map(|k| (j * 7 + k) as u8));
        }
        t
    }

    #[test]
    fn block_descriptor_and_table() {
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
        let t = chars(2);
        let q = sets_of("sw-quadrichrome").unwrap();
        let b = block(q, 3, &t, &s).unwrap();
        assert_eq!(&b[..5], &CODE[..5]);
        assert_eq!(b[9], 3);
        assert_eq!(
            &b[11..19],
            &[0x77, 0x83, 0x2E, 0x82, 0x13, 0x84, 0x08, 0x87]
        );
        assert_eq!(b[19], q.b_bytes[0]);
        assert_eq!(&b[20..28], &[1, 2, 4, 8, 16, 32, 64, 128]);
        let at = |o: usize| usize::from(u16::from_le_bytes([b[o], b[o + 1]]));
        assert_eq!(at(28), CODE.len());
        assert_eq!(&b[at(28)..at(28) + t.len()], &t[..]);
        let table = at(30);
        assert_eq!(table, CODE.len() + t.len());
        assert_eq!(&b[table..table + 5], &[2, 2, 1, 0, 2]);
        let frame = |k: usize| at(table + 5 + 2 * k);
        assert_eq!(frame(0), table + 11);
        assert_eq!(&b[frame(1)..frame(1) + 8], &s[0].frames[1][..]);
        assert_eq!(&b[frame(2)..], &s[1].frames[0][..]);
        // Bichrome : C1 = C0.
        let bi = block(sets_of("sw-bichrome").unwrap(), 0, &t, &s).unwrap();
        assert_eq!(
            &bi[20..28],
            &[0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77]
        );
        assert!(block(q, 9, &t, &s).is_err());
        assert!(block(q, 0, &t[..5], &s).is_err());
        assert!(block(q, 0, &t, &[]).is_err());
        let empty = SpriteFrames {
            name: "V".into(),
            frames: Vec::new(),
        };
        assert!(block(q, 0, &t, &[empty]).is_err());
    }

    /// Le code pré-assemblé est celui de sjasmplus, à deux adresses
    /// (relogeable).
    #[test]
    fn code_matches_sjasmplus() {
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : code non comparé");
            return;
        }
        let dir = std::env::temp_dir().join(format!("vg5000-bas-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for org in [0x7000u16, 0xA123] {
            std::fs::write(dir.join("bloc.asm"), block_source(org)).unwrap();
            let out = std::process::Command::new("sjasmplus")
                .args(["--nologo", "--raw=bloc.bin", "bloc.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stdout)
            );
            assert_eq!(
                std::fs::read(dir.join("bloc.bin")).unwrap(),
                CODE,
                "org {org:04X}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
        // Les routines de vg5000-asm suivent le préambule, inchangées.
        let routines = &crate::asm::VG5000_EXAMPLE_CODE[..crate::asm::VG5000_SPRITE_LEN];
        assert!(CODE.ends_with(routines));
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
            loop_help: "FIN",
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
        let res = program(&params("sw-bichrome", Memory::K16, &t, &s, Some(&shows))).unwrap();
        assert_eq!(usize::from(res.base) + res.block.len(), 0x7FFD);
        let lines: Vec<&str> = res.text.lines().collect();
        assert_eq!(lines[1], "20 REM S=SPRITE F=FRAME X=0-39 Y=0-23 GOSUB 130");
        assert_eq!(lines[3], "40 REM FIN 120");
        assert_eq!(lines[4], format!("50 CLEAR 50,{}", res.base - 1));
        assert_eq!(lines[5], format!("60 B={}:C=0", res.base));
        assert_eq!(
            lines[6],
            format!(
                "70 FOR I=0 TO {}:READ V:POKE B+I,V:C=C+V:NEXT I",
                res.block.len() - 1
            )
        );
        assert_eq!(
            lines[7],
            format!("80 IF C<>{} THEN PRINT \"DATA\":END", res.checksum)
        );
        assert_eq!(lines[8], "90 POKE B+9,8:CALL B");
        assert_eq!(lines[9], "100 S=0:F=0:X=1:Y=1:GOSUB 130");
        assert_eq!(lines[10], "110 S=0:F=1:X=5:Y=1:GOSUB 130");
        assert_eq!(lines[11], "120 GOTO 120");
        assert_eq!(lines[14], "150 POKE B+5,S:POKE B+6,F:POKE B+7,X:POKE B+8,Y");
        assert_eq!(lines[15], "160 CALL B+2:R=PEEK(B+10):RETURN");
        assert_eq!(
            (res.draw_line, res.end_line, res.data_line),
            (130, 120, 170)
        );
        assert_eq!(res.glyphs, 3);
        assert!(lines.iter().all(|l| l.len() <= MAX_TEXT_LINE));
        let data: Vec<u8> = lines[16..]
            .iter()
            .flat_map(|l| l.split_once("DATA ").unwrap().1.split(','))
            .map(|v| v.parse().unwrap())
            .collect();
        assert_eq!(data, res.block);
        assert_eq!(
            res.checksum,
            data.iter().map(|&b| u32::from(b)).sum::<u32>()
        );
        assert_eq!(res.program, tokenize(&res.text).unwrap());
        // Sans exemple : fond 0 et boucle juste après la préparation ;
        // 48 Ko : adresses négatives et contrôle de MEMSIZ avant le CLEAR.
        let q = program(&params("sw-quadrichrome", Memory::K48, &t, &s, None)).unwrap();
        assert_eq!(usize::from(q.base) + q.block.len(), 0xFFFD);
        assert!(q.text.contains(&format!(
            "50 IF PEEK(18719)+256*PEEK(18720)<{} THEN PRINT \"RAM\":END\n60 CLEAR 50,{}\n70 B={}:C=0\n",
            q.base - 1,
            i32::from(q.base) - 65537,
            i32::from(q.base) - 65536
        )));
        assert!(q.text.contains(&format!(
            "\n100 POKE B+9,0:CALL B\n{n} GOTO {n}\n{} R=3:",
            q.draw_line,
            n = q.end_line
        )));
        assert!(!res.text.contains("PEEK(18719)"));
    }

    #[test]
    fn program_refuses_what_does_not_fit() {
        let t = chars(100);
        let big = [SpriteFrames {
            name: "A".into(),
            frames: frames(2, 40, 24),
        }];
        let e = program(&params("sw-bichrome", Memory::K16, &t, &big, None)).unwrap_err();
        assert!(e.to_string().contains("memoire=32"), "{e}");
        let e = program(&params("sw-bichrome", Memory::K32, &t, &big, None)).unwrap_err();
        assert!(e.to_string().contains("memoire=48"), "{e}");
        let one = [SpriteFrames {
            name: "A".into(),
            frames: frames(1, 40, 24),
        }];
        let g = program(&params("sw-bichrome", Memory::K32, &t, &one, None)).unwrap();
        assert!(g.base >= 0x8000 && g.text.contains(&format!("B={}:", signed(g.base))));
        assert!(program(&params("sw-bichrome", Memory::K48, &t, &big, None)).is_ok());
        // Limite : le plus grand programme accepté laisse peu de place.
        let fits = |n: usize| {
            let s = [SpriteFrames {
                name: "A".into(),
                frames: frames(n, 10, 2),
            }];
            program(&params("sw-bichrome", Memory::K16, &t, &s, None)).map(|p| p.spare)
        };
        let (mut lo, mut hi) = (1, 250);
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
}
