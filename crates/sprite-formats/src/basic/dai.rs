//! DAI Personal Computer : programmes BASIC V1.1 (famille A : paramètres
//! par `POKE`, puis `CALLM`) pour les modes graphiques 88, 176 et 352 points.
//!
//! Le BASIC du DAI ouvre ses écrans graphiques par `MODE n` (relevé dans
//! MAME, voir `[dai-basic]` dans `docs/hardware/verification.md`) : `n`
//! impair = 16 couleurs, pair = 4 couleurs ; pendant l'exécution d'un
//! programme, 1–2 : 88 points × 65 lignes, 3–4 : 176 × 130, 5–6 : 352 ×
//! 256, en plein écran sous 4 lignes de chargement des registres (en mode
//! direct, et avec `MODE nA`, le BASIC garde une fenêtre de 4 lignes de
//! texte : 53, 106 ou 212 lignes d'image). La liste d'affichage commence
//! toujours en `&BFFF` ; l'octet de mode de la première ligne de l'image est
//! en `&BFEF` (sous les 4 lignes de registres de 4 octets), les lignes
//! suivantes à 24, 46 ou 90 octets. `COLORG a b c d` charge les 4 registres
//! (4 couleurs).
//!
//! Le bloc est placé sous la mémoire d'écran que réserve `MODE` (pointeur
//! `&02A5`, plus bas avec la fenêtre de texte : `&B7A0`, `&A65C`, `&63B8`),
//! et au plus bas sous celle du mode texte (`&B350`) : le programme le
//! charge **en mode texte** (messages lisibles), puis ouvre l'écran
//! graphique ; le bloc survit à un retour en `MODE 0`. De bas en haut :
//! tampons de fond, table, frames `dai-linear`, puis le préambule
//! [`DA_STUB`] et les routines de `dai-asm`, assemblés pour finir juste sous
//! cette limite ([`Resolution::org`]) : l'adresse `B` du préambule est donc
//! fixe pour chaque résolution, et le programme vérifie au lancement que
//! l'écran et ses variables laissent la place au bloc.
//!
//! - `CALLM B` affiche : `POKE B+6,sprite : POKE B+7,INT(x/256) : POKE
//!   B+8,x MOD 256 : POKE B+9,y : POKE B+10,frame : POKE B+11,tampon`
//!   (tampon 255 : sans sauvegarde du fond) ;
//! - `CALLM B+3` restaure le fond du tampon `B+11` et le libère.
//!
//! x en points (ramené au champ de 8 points inférieur), y en lignes depuis
//! le haut de l'image. Un sprite qui sortirait de l'image, ou hors table,
//! n'est pas dessiné. Le programme est un texte à saisir (la saisie perd les
//! touches frappées pendant que le BASIC range une ligne : la vérification
//! attend après chaque retour chariot). Vérification dans MAME
//! (`sprite-verify dai-basic`).

use super::{DataFormat, Program};
use crate::error::FormatError;
use sprite_i18n::{t, tr};

/// Source sjasmplus (`--i8080`) du préambule, modèle : `{FIELDS}` (champs
/// d'une ligne de l'image), `{LINES}` (lignes de l'image) ; suivi de la
/// routine de [`crate::asm::dai_draw_routine`] (qui définit
/// `DAI_OCTETS_LIGNE`) pour l'adresse [`IMAGE_TOP`], le tout assemblé en
/// [`Resolution::org`].
pub const DA_STUB: &str = r#"; da : sprites du DAI depuis le BASIC V1.1 (CALLM), Intel 8080.
DA_CHAMPS       EQU {FIELDS}
DA_LIGNES       EQU {LINES}
da_entry:
        jp da_draw              ; CALLM B
        jp da_rest              ; CALLM B+3
da_par: db 0,0,0,0,0,255        ; B+6 sprite, B+7/B+8 x (fort, faible), B+9 y, B+10 frame, B+11 tampon
da_table:                       ; B+12 : adresse de la table (export)
        dw 0
da_slots:                       ; B+14 : adresse des tampons (export)
        dw 0
da_slotsize:                    ; B+16 : taille d'une fiche
        dw 0
da_nslots:                      ; B+18 : nombre de tampons
        db 0
da_data: dw 0
da_addr: dw 0
da_w:   db 0
da_h:   db 0
da_dir: db 0

da_draw:
        push af
        push bc
        push de
        push hl
        call da_find
        jp c, da_out
        ld a, (da_par+5)
        call da_slot
        jp c, da_go
        ld (hl), 1              ; fiche : indicateur, adresse, l, h
        inc hl
        ex de, hl
        ld hl, (da_addr)
        ex de, hl
        ld (hl), e
        inc hl
        ld (hl), d
        inc hl
        ld a, (da_w)
        ld (hl), a
        inc hl
        ld a, (da_h)
        ld (hl), a
        inc hl
        ld a, 1                 ; écran -> tampon
        call da_copy
da_go:  ld hl, (da_data)
        ex de, hl
        ld hl, (da_addr)
        ld a, (da_h)
        ld b, a
        ld a, (da_w)
        ld c, a
        call dai_draw_masked
da_out: pop hl
        pop de
        pop bc
        pop af
        ret

da_rest:
        push af
        push bc
        push de
        push hl
        ld a, (da_par+5)
        call da_slot
        jp c, da_out
        ld a, (hl)
        or a
        jp z, da_out            ; rien de sauvegardé
        ld (hl), 0
        inc hl
        ld e, (hl)
        inc hl
        ld d, (hl)
        inc hl
        ex de, hl
        ld (da_addr), hl
        ex de, hl
        ld a, (hl)
        ld (da_w), a
        inc hl
        ld a, (hl)
        ld (da_h), a
        inc hl
        xor a                   ; tampon -> écran
        call da_copy
        jp da_out

; da_find : sprite, frame et position -> da_data, da_addr, da_w, da_h ;
;   retenue si hors table ou hors écran.
da_find:
        ld hl, (da_table)
        ld a, (da_par)
        cp (hl)
        jp nc, da_bad
        inc hl
        ld e, a
        ld d, 0
        ex de, hl
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, de              ; entrée : table + 1 + 8 × sprite
        ld e, (hl)
        inc hl
        ld d, (hl)              ; DE = frame 0
        inc hl
        ld c, (hl)
        inc hl
        ld b, (hl)              ; BC = taille d'une frame
        inc hl
        ld a, (da_par+4)
        cp (hl)
        jp nc, da_bad
        inc hl
        push hl
        ex de, hl
da_fm:  or a
        jp z, da_f1
        add hl, bc
        dec a
        jp da_fm
da_f1:  ld (da_data), hl
        pop hl
        ld a, (hl)
        ld (da_w), a
        inc hl
        ld a, (hl)
        ld (da_h), a
        ld a, (da_par+1)        ; champ = x >> 3
        ld h, a
        ld a, (da_par+2)
        ld l, a
        ld b, 3
da_sh:  or a
        ld a, h
        rra
        ld h, a
        ld a, l
        rra
        ld l, a
        dec b
        jp nz, da_sh
        ld a, h
        or a
        jp nz, da_bad
        ld c, l
        ld a, (da_w)
        add a, c
        jp c, da_bad
        cp DA_CHAMPS+1
        jp nc, da_bad
        ld a, (da_par+3)        ; dernière ligne y + hauteur - 1 < DA_LIGNES
        ld e, a
        ld a, (da_h)
        dec a
        add a, e
        jp c, da_bad
    IF DA_LIGNES < 256
        cp DA_LIGNES
        jp nc, da_bad
    ENDIF
        ld d, 0
        call dai_scr_addr
        ld (da_addr), hl
        or a
        ret
da_bad: scf
        ret

; da_slot : A = n° de tampon -> HL = sa fiche ; retenue si n° >= nombre.
da_slot:
        ld hl, da_nslots
        cp (hl)
        jp nc, da_bad
        ld hl, (da_slotsize)
        ex de, hl
        ld hl, (da_slots)
da_sm:  or a
        ret z
        add hl, de
        dec a
        jp da_sm

; da_copy : A = sens (1 : écran -> tampon), HL = octets de la fiche ;
;   da_h lignes de 2 × da_w octets, à adresses décroissantes depuis da_addr.
da_copy:
        ld (da_dir), a
        ex de, hl
        ld hl, (da_addr)
        ld a, (da_h)
        ld b, a
dc_l:   push hl
        ld a, (da_w)
        add a, a
        ld c, a
dc_o:   ld a, (da_dir)
        or a
        jp z, dc_r
        ld a, (hl)
        ld (de), a
        jp dc_n
dc_r:   ld a, (de)
        ld (hl), a
dc_n:   inc de
        dec hl
        dec c
        jp nz, dc_o
        pop hl
        push de
        ld de, -DAI_OCTETS_LIGNE
        add hl, de
        pop de
        dec b
        jp nz, dc_l
        ret
"#;

/// Préambule et routines assemblés en `&B1B8` (DA_88).
pub const DA_88: [u8; 408] = [
    0xC3, 0xD2, 0xB1, 0xC3, 0x17, 0xB2, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF5, 0xC5, 0xD5, 0xE5, 0xCD, 0x46,
    0xB2, 0xDA, 0x12, 0xB2, 0x3A, 0xC3, 0xB1, 0xCD, 0xC5, 0xB2, 0xDA, 0x00, 0xB2, 0x36, 0x01, 0x23,
    0xEB, 0x2A, 0xCD, 0xB1, 0xEB, 0x73, 0x23, 0x72, 0x23, 0x3A, 0xCF, 0xB1, 0x77, 0x23, 0x3A, 0xD0,
    0xB1, 0x77, 0x23, 0x3E, 0x01, 0xCD, 0xDA, 0xB2, 0x2A, 0xCB, 0xB1, 0xEB, 0x2A, 0xCD, 0xB1, 0x3A,
    0xD0, 0xB1, 0x47, 0x3A, 0xCF, 0xB1, 0x4F, 0xCD, 0x0B, 0xB3, 0xE1, 0xD1, 0xC1, 0xF1, 0xC9, 0xF5,
    0xC5, 0xD5, 0xE5, 0x3A, 0xC3, 0xB1, 0xCD, 0xC5, 0xB2, 0xDA, 0x12, 0xB2, 0x7E, 0xB7, 0xCA, 0x12,
    0xB2, 0x36, 0x00, 0x23, 0x5E, 0x23, 0x56, 0x23, 0xEB, 0x22, 0xCD, 0xB1, 0xEB, 0x7E, 0x32, 0xCF,
    0xB1, 0x23, 0x7E, 0x32, 0xD0, 0xB1, 0x23, 0xAF, 0xCD, 0xDA, 0xB2, 0xC3, 0x12, 0xB2, 0x2A, 0xC4,
    0xB1, 0x3A, 0xBE, 0xB1, 0xBE, 0xD2, 0xC3, 0xB2, 0x23, 0x5F, 0x16, 0x00, 0xEB, 0x29, 0x29, 0x29,
    0x19, 0x5E, 0x23, 0x56, 0x23, 0x4E, 0x23, 0x46, 0x23, 0x3A, 0xC2, 0xB1, 0xBE, 0xD2, 0xC3, 0xB2,
    0x23, 0xE5, 0xEB, 0xB7, 0xCA, 0x74, 0xB2, 0x09, 0x3D, 0xC3, 0x6B, 0xB2, 0x22, 0xCB, 0xB1, 0xE1,
    0x7E, 0x32, 0xCF, 0xB1, 0x23, 0x7E, 0x32, 0xD0, 0xB1, 0x3A, 0xBF, 0xB1, 0x67, 0x3A, 0xC0, 0xB1,
    0x6F, 0x06, 0x03, 0xB7, 0x7C, 0x1F, 0x67, 0x7D, 0x1F, 0x6F, 0x05, 0xC2, 0x8B, 0xB2, 0x7C, 0xB7,
    0xC2, 0xC3, 0xB2, 0x4D, 0x3A, 0xCF, 0xB1, 0x81, 0xDA, 0xC3, 0xB2, 0xFE, 0x0C, 0xD2, 0xC3, 0xB2,
    0x3A, 0xC1, 0xB1, 0x5F, 0x3A, 0xD0, 0xB1, 0x3D, 0x83, 0xDA, 0xC3, 0xB2, 0xFE, 0x41, 0xD2, 0xC3,
    0xB2, 0x16, 0x00, 0xCD, 0x31, 0xB3, 0x22, 0xCD, 0xB1, 0xB7, 0xC9, 0x37, 0xC9, 0x21, 0xCA, 0xB1,
    0xBE, 0xD2, 0xC3, 0xB2, 0x2A, 0xC8, 0xB1, 0xEB, 0x2A, 0xC6, 0xB1, 0xB7, 0xC8, 0x19, 0x3D, 0xC3,
    0xD3, 0xB2, 0x32, 0xD1, 0xB1, 0xEB, 0x2A, 0xCD, 0xB1, 0x3A, 0xD0, 0xB1, 0x47, 0xE5, 0x3A, 0xCF,
    0xB1, 0x87, 0x4F, 0x3A, 0xD1, 0xB1, 0xB7, 0xCA, 0xF7, 0xB2, 0x7E, 0x12, 0xC3, 0xF9, 0xB2, 0x1A,
    0x77, 0x13, 0x2B, 0x0D, 0xC2, 0xEB, 0xB2, 0xE1, 0xD5, 0x11, 0xE8, 0xFF, 0x19, 0xD1, 0x05, 0xC2,
    0xE5, 0xB2, 0xC9, 0xC5, 0xE5, 0x1A, 0x47, 0x13, 0x7E, 0xA0, 0xEB, 0xB6, 0x23, 0xEB, 0x77, 0x2B,
    0x7E, 0xA0, 0xEB, 0xB6, 0x23, 0xEB, 0x77, 0x2B, 0x0D, 0xC2, 0x0D, 0xB3, 0xE1, 0xD5, 0x11, 0xE8,
    0xFF, 0x19, 0xD1, 0xC1, 0x05, 0xC2, 0x0B, 0xB3, 0xC9, 0xC5, 0xD5, 0x21, 0xED, 0xBF, 0x79, 0x87,
    0x4F, 0x7D, 0x91, 0x6F, 0x7C, 0xDE, 0x00, 0x67, 0x01, 0xE8, 0xFF, 0x7A, 0xB3, 0xCA, 0x4D, 0xB3,
    0x09, 0x1B, 0xC3, 0x43, 0xB3, 0xD1, 0xC1, 0xC9,
];

/// Préambule et routines assemblés en `&A4C4` (DA_176).
pub const DA_176: [u8; 408] = [
    0xC3, 0xDE, 0xA4, 0xC3, 0x23, 0xA5, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF5, 0xC5, 0xD5, 0xE5, 0xCD, 0x52,
    0xA5, 0xDA, 0x1E, 0xA5, 0x3A, 0xCF, 0xA4, 0xCD, 0xD1, 0xA5, 0xDA, 0x0C, 0xA5, 0x36, 0x01, 0x23,
    0xEB, 0x2A, 0xD9, 0xA4, 0xEB, 0x73, 0x23, 0x72, 0x23, 0x3A, 0xDB, 0xA4, 0x77, 0x23, 0x3A, 0xDC,
    0xA4, 0x77, 0x23, 0x3E, 0x01, 0xCD, 0xE6, 0xA5, 0x2A, 0xD7, 0xA4, 0xEB, 0x2A, 0xD9, 0xA4, 0x3A,
    0xDC, 0xA4, 0x47, 0x3A, 0xDB, 0xA4, 0x4F, 0xCD, 0x17, 0xA6, 0xE1, 0xD1, 0xC1, 0xF1, 0xC9, 0xF5,
    0xC5, 0xD5, 0xE5, 0x3A, 0xCF, 0xA4, 0xCD, 0xD1, 0xA5, 0xDA, 0x1E, 0xA5, 0x7E, 0xB7, 0xCA, 0x1E,
    0xA5, 0x36, 0x00, 0x23, 0x5E, 0x23, 0x56, 0x23, 0xEB, 0x22, 0xD9, 0xA4, 0xEB, 0x7E, 0x32, 0xDB,
    0xA4, 0x23, 0x7E, 0x32, 0xDC, 0xA4, 0x23, 0xAF, 0xCD, 0xE6, 0xA5, 0xC3, 0x1E, 0xA5, 0x2A, 0xD0,
    0xA4, 0x3A, 0xCA, 0xA4, 0xBE, 0xD2, 0xCF, 0xA5, 0x23, 0x5F, 0x16, 0x00, 0xEB, 0x29, 0x29, 0x29,
    0x19, 0x5E, 0x23, 0x56, 0x23, 0x4E, 0x23, 0x46, 0x23, 0x3A, 0xCE, 0xA4, 0xBE, 0xD2, 0xCF, 0xA5,
    0x23, 0xE5, 0xEB, 0xB7, 0xCA, 0x80, 0xA5, 0x09, 0x3D, 0xC3, 0x77, 0xA5, 0x22, 0xD7, 0xA4, 0xE1,
    0x7E, 0x32, 0xDB, 0xA4, 0x23, 0x7E, 0x32, 0xDC, 0xA4, 0x3A, 0xCB, 0xA4, 0x67, 0x3A, 0xCC, 0xA4,
    0x6F, 0x06, 0x03, 0xB7, 0x7C, 0x1F, 0x67, 0x7D, 0x1F, 0x6F, 0x05, 0xC2, 0x97, 0xA5, 0x7C, 0xB7,
    0xC2, 0xCF, 0xA5, 0x4D, 0x3A, 0xDB, 0xA4, 0x81, 0xDA, 0xCF, 0xA5, 0xFE, 0x17, 0xD2, 0xCF, 0xA5,
    0x3A, 0xCD, 0xA4, 0x5F, 0x3A, 0xDC, 0xA4, 0x3D, 0x83, 0xDA, 0xCF, 0xA5, 0xFE, 0x82, 0xD2, 0xCF,
    0xA5, 0x16, 0x00, 0xCD, 0x3D, 0xA6, 0x22, 0xD9, 0xA4, 0xB7, 0xC9, 0x37, 0xC9, 0x21, 0xD6, 0xA4,
    0xBE, 0xD2, 0xCF, 0xA5, 0x2A, 0xD4, 0xA4, 0xEB, 0x2A, 0xD2, 0xA4, 0xB7, 0xC8, 0x19, 0x3D, 0xC3,
    0xDF, 0xA5, 0x32, 0xDD, 0xA4, 0xEB, 0x2A, 0xD9, 0xA4, 0x3A, 0xDC, 0xA4, 0x47, 0xE5, 0x3A, 0xDB,
    0xA4, 0x87, 0x4F, 0x3A, 0xDD, 0xA4, 0xB7, 0xCA, 0x03, 0xA6, 0x7E, 0x12, 0xC3, 0x05, 0xA6, 0x1A,
    0x77, 0x13, 0x2B, 0x0D, 0xC2, 0xF7, 0xA5, 0xE1, 0xD5, 0x11, 0xD2, 0xFF, 0x19, 0xD1, 0x05, 0xC2,
    0xF1, 0xA5, 0xC9, 0xC5, 0xE5, 0x1A, 0x47, 0x13, 0x7E, 0xA0, 0xEB, 0xB6, 0x23, 0xEB, 0x77, 0x2B,
    0x7E, 0xA0, 0xEB, 0xB6, 0x23, 0xEB, 0x77, 0x2B, 0x0D, 0xC2, 0x19, 0xA6, 0xE1, 0xD5, 0x11, 0xD2,
    0xFF, 0x19, 0xD1, 0xC1, 0x05, 0xC2, 0x17, 0xA6, 0xC9, 0xC5, 0xD5, 0x21, 0xED, 0xBF, 0x79, 0x87,
    0x4F, 0x7D, 0x91, 0x6F, 0x7C, 0xDE, 0x00, 0x67, 0x01, 0xD2, 0xFF, 0x7A, 0xB3, 0xCA, 0x59, 0xA6,
    0x09, 0x1B, 0xC3, 0x4F, 0xA6, 0xD1, 0xC1, 0xC9,
];

/// Préambule et routines assemblés en `&6225` (DA_352).
pub const DA_352: [u8; 403] = [
    0xC3, 0x3F, 0x62, 0xC3, 0x84, 0x62, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF5, 0xC5, 0xD5, 0xE5, 0xCD, 0xB3,
    0x62, 0xDA, 0x7F, 0x62, 0x3A, 0x30, 0x62, 0xCD, 0x2D, 0x63, 0xDA, 0x6D, 0x62, 0x36, 0x01, 0x23,
    0xEB, 0x2A, 0x3A, 0x62, 0xEB, 0x73, 0x23, 0x72, 0x23, 0x3A, 0x3C, 0x62, 0x77, 0x23, 0x3A, 0x3D,
    0x62, 0x77, 0x23, 0x3E, 0x01, 0xCD, 0x42, 0x63, 0x2A, 0x38, 0x62, 0xEB, 0x2A, 0x3A, 0x62, 0x3A,
    0x3D, 0x62, 0x47, 0x3A, 0x3C, 0x62, 0x4F, 0xCD, 0x73, 0x63, 0xE1, 0xD1, 0xC1, 0xF1, 0xC9, 0xF5,
    0xC5, 0xD5, 0xE5, 0x3A, 0x30, 0x62, 0xCD, 0x2D, 0x63, 0xDA, 0x7F, 0x62, 0x7E, 0xB7, 0xCA, 0x7F,
    0x62, 0x36, 0x00, 0x23, 0x5E, 0x23, 0x56, 0x23, 0xEB, 0x22, 0x3A, 0x62, 0xEB, 0x7E, 0x32, 0x3C,
    0x62, 0x23, 0x7E, 0x32, 0x3D, 0x62, 0x23, 0xAF, 0xCD, 0x42, 0x63, 0xC3, 0x7F, 0x62, 0x2A, 0x31,
    0x62, 0x3A, 0x2B, 0x62, 0xBE, 0xD2, 0x2B, 0x63, 0x23, 0x5F, 0x16, 0x00, 0xEB, 0x29, 0x29, 0x29,
    0x19, 0x5E, 0x23, 0x56, 0x23, 0x4E, 0x23, 0x46, 0x23, 0x3A, 0x2F, 0x62, 0xBE, 0xD2, 0x2B, 0x63,
    0x23, 0xE5, 0xEB, 0xB7, 0xCA, 0xE1, 0x62, 0x09, 0x3D, 0xC3, 0xD8, 0x62, 0x22, 0x38, 0x62, 0xE1,
    0x7E, 0x32, 0x3C, 0x62, 0x23, 0x7E, 0x32, 0x3D, 0x62, 0x3A, 0x2C, 0x62, 0x67, 0x3A, 0x2D, 0x62,
    0x6F, 0x06, 0x03, 0xB7, 0x7C, 0x1F, 0x67, 0x7D, 0x1F, 0x6F, 0x05, 0xC2, 0xF8, 0x62, 0x7C, 0xB7,
    0xC2, 0x2B, 0x63, 0x4D, 0x3A, 0x3C, 0x62, 0x81, 0xDA, 0x2B, 0x63, 0xFE, 0x2D, 0xD2, 0x2B, 0x63,
    0x3A, 0x2E, 0x62, 0x5F, 0x3A, 0x3D, 0x62, 0x3D, 0x83, 0xDA, 0x2B, 0x63, 0x16, 0x00, 0xCD, 0x99,
    0x63, 0x22, 0x3A, 0x62, 0xB7, 0xC9, 0x37, 0xC9, 0x21, 0x37, 0x62, 0xBE, 0xD2, 0x2B, 0x63, 0x2A,
    0x35, 0x62, 0xEB, 0x2A, 0x33, 0x62, 0xB7, 0xC8, 0x19, 0x3D, 0xC3, 0x3B, 0x63, 0x32, 0x3E, 0x62,
    0xEB, 0x2A, 0x3A, 0x62, 0x3A, 0x3D, 0x62, 0x47, 0xE5, 0x3A, 0x3C, 0x62, 0x87, 0x4F, 0x3A, 0x3E,
    0x62, 0xB7, 0xCA, 0x5F, 0x63, 0x7E, 0x12, 0xC3, 0x61, 0x63, 0x1A, 0x77, 0x13, 0x2B, 0x0D, 0xC2,
    0x53, 0x63, 0xE1, 0xD5, 0x11, 0xA6, 0xFF, 0x19, 0xD1, 0x05, 0xC2, 0x4D, 0x63, 0xC9, 0xC5, 0xE5,
    0x1A, 0x47, 0x13, 0x7E, 0xA0, 0xEB, 0xB6, 0x23, 0xEB, 0x77, 0x2B, 0x7E, 0xA0, 0xEB, 0xB6, 0x23,
    0xEB, 0x77, 0x2B, 0x0D, 0xC2, 0x75, 0x63, 0xE1, 0xD5, 0x11, 0xA6, 0xFF, 0x19, 0xD1, 0xC1, 0x05,
    0xC2, 0x73, 0x63, 0xC9, 0xC5, 0xD5, 0x21, 0xED, 0xBF, 0x79, 0x87, 0x4F, 0x7D, 0x91, 0x6F, 0x7C,
    0xDE, 0x00, 0x67, 0x01, 0xA6, 0xFF, 0x7A, 0xB3, 0xCA, 0xB5, 0x63, 0x09, 0x1B, 0xC3, 0xAB, 0x63,
    0xD1, 0xC1, 0xC9,
];

/// Adresse de l'octet de mode de la première ligne de l'image après `MODE`
/// (sous 4 lignes de chargement des registres de 4 octets).
pub const IMAGE_TOP: u16 = 0xBFEF;

/// Position, dans le préambule, de l'en-tête écrit à l'export : adresse de
/// la table (mot), des tampons de fond (mot), taille d'une fiche (mot),
/// nombre de tampons (octet), tous poids faible d'abord.
pub const DA_HEADER_AT: usize = 12;

/// Début du programme BASIC (pointeur `&029F` après `NEW` : tas de 256
/// octets en `&02EC`, programme en `&03EC`).
pub const PROGRAM_START: u16 = 0x03EC;

/// Bas de la mémoire d'écran du mode texte (`&02A5` après `MODE 0`).
pub const TEXT_SCREEN_BOTTOM: u16 = 0xB350;

/// Boucles `FOR` vides par seconde (mesuré dans MAME, environ 2 770).
pub const LOOPS_PER_SECOND: f32 = 2770.0;

/// Résolution d'un mode graphique du BASIC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// 88 points, 65 lignes (`MODE 1` en 16 couleurs, `MODE 2` en 4).
    R88,
    /// 176 points, 130 lignes (`MODE 3`, `MODE 4`).
    R176,
    /// 352 points, 256 lignes (`MODE 5`, `MODE 6`).
    R352,
}

impl Resolution {
    /// Résolution d'un nombre de champs (11, 22, 44), `None` sinon (528
    /// points : pas de mode graphique du BASIC).
    pub fn from_fields(fields: u32) -> Option<Self> {
        match fields {
            11 => Some(Self::R88),
            22 => Some(Self::R176),
            44 => Some(Self::R352),
            _ => None,
        }
    }

    /// Champs de 8 points d'une ligne.
    pub fn fields(self) -> u32 {
        match self {
            Self::R88 => 11,
            Self::R176 => 22,
            Self::R352 => 44,
        }
    }

    /// Lignes de l'image sous `MODE` pendant l'exécution (plein écran).
    pub fn lines(self) -> u32 {
        match self {
            Self::R88 => 65,
            Self::R176 => 130,
            Self::R352 => 256,
        }
    }

    /// Octets d'une ligne de la liste d'affichage.
    pub fn bytes_per_line(self) -> u32 {
        2 + 2 * self.fields()
    }

    /// Numéro de `MODE` (16 couleurs : impair).
    pub fn mode_number(self, sixteen: bool) -> u8 {
        let n = match self {
            Self::R88 => 2,
            Self::R176 => 4,
            Self::R352 => 6,
        };
        if sixteen { n - 1 } else { n }
    }

    /// Fin (exclue) du bloc : bas de la mémoire d'écran du mode avec la
    /// fenêtre de texte (`&02A5` relevé après `MODE nA` ou en mode direct ;
    /// plein écran : `&B9C8`, `&A884`, `&65E0`, plus haut), au plus `&B350`
    /// (mode texte).
    pub fn block_end(self) -> u16 {
        match self {
            Self::R88 => TEXT_SCREEN_BOTTOM, // MODE 1A/2A : &B7A0
            Self::R176 => 0xA65C,
            Self::R352 => 0x63B8,
        }
    }

    /// Adresse du préambule (`B`) : il finit juste sous [`Self::block_end`].
    pub fn org(self) -> u16 {
        self.block_end() - self.code().len() as u16
    }

    /// Code assemblé en [`Self::org`].
    pub fn code(self) -> &'static [u8] {
        match self {
            Self::R88 => &DA_88,
            Self::R176 => &DA_176,
            Self::R352 => &DA_352,
        }
    }

    /// Source complète (préambule et routines), sans `org`.
    pub fn source(self) -> String {
        let stub = DA_STUB
            .replace("{FIELDS}", &self.fields().to_string())
            .replace("{LINES}", &self.lines().to_string());
        format!(
            "{stub}{}",
            crate::asm::dai_draw_routine(self.bytes_per_line(), u32::from(IMAGE_TOP))
        )
    }
}

/// Données d'un sprite : frames `dai-linear`, dimensions.
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Frames (3 octets par champ : masque, haut, bas).
    pub frames: Vec<Vec<u8>>,
    /// Largeur en champs de 8 points.
    pub fields: u8,
    /// Hauteur en lignes.
    pub height: u8,
}

/// Taille d'une fiche de tampon de fond : indicateur, adresse (mot),
/// largeur, hauteur, puis 2 octets par champ recouvert.
pub fn slot_size(sprites: &[SpriteData]) -> usize {
    let w = sprites
        .iter()
        .map(|s| usize::from(s.fields))
        .max()
        .unwrap_or(0);
    let h = sprites
        .iter()
        .map(|s| usize::from(s.height))
        .max()
        .unwrap_or(0);
    5 + 2 * w * h
}

/// Bloc placé en mémoire.
#[derive(Debug, Clone)]
pub struct Block {
    /// Octets chargés par les `DATA` : table, frames, puis le préambule
    /// (en-tête rempli).
    pub bytes: Vec<u8>,
    /// Adresse du premier octet chargé (la table).
    pub table_at: u16,
    /// Adresse des tampons de fond (sous la table ; égale à `table_at`
    /// sans tampon).
    pub slots_at: u16,
    /// Taille d'une fiche.
    pub slot_size: usize,
}

/// Bloc complet : table (nombre de sprites, puis 8 octets par sprite :
/// adresse des données, taille d'une frame, poids faible d'abord, frames,
/// largeur en champs, hauteur, 0), frames, préambule ; `slots` tampons sous
/// la table.
///
/// # Erreurs
/// Aucun sprite ou plus de 31, aucune frame ou plus de 255, sprite plus
/// grand que l'image du mode, frame de taille incohérente, bloc qui
/// descendrait sous le programme BASIC.
pub fn blob(res: Resolution, sprites: &[SpriteData], slots: u8) -> Result<Block, FormatError> {
    if sprites.is_empty() || sprites.len() > 31 {
        return Err(FormatError::Unsupported(tr!(
            "{} sprite(s) : 1 à 31 par programme",
            sprites.len()
        )));
    }
    for (n, s) in sprites.iter().enumerate() {
        if s.frames.is_empty() || s.frames.len() > 255 {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} : {} frame(s), 1 à 255",
                s.frames.len()
            )));
        }
        if s.fields == 0
            || u32::from(s.fields) > res.fields()
            || s.height == 0
            || u32::from(s.height) > res.lines()
        {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} : {} champ(s) × {} ligne(s), plus grand que l'image du BASIC ({} × {})",
                s.fields,
                s.height,
                res.fields(),
                res.lines()
            )));
        }
        let size = 3 * usize::from(s.fields) * usize::from(s.height);
        if s.frames.iter().any(|f| f.len() != size) {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} : frame de taille différente de {size} octets"
            )));
        }
    }
    let code = res.code();
    let org = usize::from(res.org());
    let size = slot_size(sprites);
    let table = 1 + 8 * sprites.len();
    let frames: usize = sprites.iter().flat_map(|s| &s.frames).map(Vec::len).sum();
    let below = table + frames + usize::from(slots) * size;
    let room = org - usize::from(PROGRAM_START);
    if below >= room {
        return Err(FormatError::Unsupported(tr!(
            "bloc de {} octets : trop gros pour la mémoire du BASIC dans ce mode (réduire frames, sprites ou tampons)",
            below + code.len()
        )));
    }
    let table_at = org - table - frames;
    let slots_at = table_at - usize::from(slots) * size;
    let mut out = Vec::with_capacity(table + frames + code.len());
    out.push(sprites.len() as u8);
    let mut data = table_at + table;
    for s in sprites {
        let fsize = s.frames[0].len();
        out.extend((data as u16).to_le_bytes());
        out.extend((fsize as u16).to_le_bytes());
        out.extend([s.frames.len() as u8, s.fields, s.height, 0]);
        data += s.frames.len() * fsize;
    }
    for f in sprites.iter().flat_map(|s| &s.frames) {
        out.extend_from_slice(f);
    }
    let at = out.len() + DA_HEADER_AT;
    out.extend_from_slice(code);
    out[at..at + 2].copy_from_slice(&(table_at as u16).to_le_bytes());
    if slots > 0 {
        out[at + 2..at + 4].copy_from_slice(&(slots_at as u16).to_le_bytes());
        out[at + 4..at + 6].copy_from_slice(&(size as u16).to_le_bytes());
        out[at + 6] = slots;
    }
    Ok(Block {
        bytes: out,
        table_at: table_at as u16,
        slots_at: slots_at as u16,
        slot_size: size,
    })
}

/// Exemple : premier sprite animé au centre de l'image.
#[derive(Debug, Clone, Copy)]
pub struct Example {
    /// Largeur en points.
    pub width: u32,
    /// Hauteur en lignes.
    pub height: u32,
    /// Frames du premier sprite.
    pub frames: u32,
    /// Images par seconde (attente approximative par boucle vide).
    pub fps: f32,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Résolution du mode.
    pub res: Resolution,
    /// 16 couleurs (sinon 4 couleurs et `COLORG`).
    pub sixteen: bool,
    /// Numéros de couleur des registres 0 à 3 (4 couleurs).
    pub registers: [u8; 4],
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Forme imposée des `DATA` (`None` : la plus courte).
    pub data: Option<DataFormat>,
    /// Exemple éventuel.
    pub example: Option<Example>,
    /// Sprites.
    pub sprites: &'a [SpriteData],
    /// Titre (commentaire).
    pub title: &'a str,
    /// Nombre de tampons de fond (0 : pas de sauvegarde).
    pub slots: u8,
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte du programme (majuscules, fins de ligne `\n`).
    pub text: String,
    /// Forme des `DATA` retenue.
    pub data: DataFormat,
    /// Taille du texte avec l'autre forme.
    pub other_len: usize,
    /// Adresse du préambule (`B`).
    pub base: u16,
    /// Adresse du premier octet chargé.
    pub table_at: u16,
    /// Taille du bloc (tampons compris).
    pub blob_len: usize,
    /// Tampons de fond : adresse et taille d'une fiche.
    pub slots_at: Option<(u16, usize)>,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
}

/// Longueur maximale d'une ligne générée : le BASIC V1.1 a rangé une ligne
/// de 102 caractères et refusé une de 132 (« LINE TOO COMPLEX ») dans MAME.
pub const MAX_LINE_LEN: usize = 100;

/// Plus grand numéro de ligne admis (65 535 rangé, 65 536 ignoré dans
/// MAME).
pub const MAX_LINE: u32 = 65_535;

/// Programme complet.
///
/// # Erreurs
/// Bloc refusé par [`blob`], programme et bloc trop gros pour la mémoire
/// du BASIC dans ce mode, numéros de ligne au-delà de [`MAX_LINE`].
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let block = blob(p.res, p.sprites, p.slots)?;
    let hex = text(p, &block, DataFormat::Hex)?;
    let dec = text(p, &block, DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.0.len() <= dec.0.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let ((text, example_line), other_len) = match chosen {
        DataFormat::Hex => (hex, dec.0.len()),
        DataFormat::Decimal => (dec, hex.0.len()),
    };
    // Estimation prudente : le programme rangé est plus court que son
    // texte ; marge de 1 Kio pour les variables.
    let room = usize::from(block.slots_at - PROGRAM_START);
    if text.len() + 1024 > room {
        return Err(FormatError::Unsupported(tr!(
            "programme de {} caractères pour {room} octets libres sous le bloc : trop gros pour la mémoire du BASIC dans ce mode ; réduire le nombre de frames (--opt frames=) ou de sprites",
            text.len()
        )));
    }
    let slots_len = usize::from(p.slots) * block.slot_size;
    Ok(Generated {
        text,
        data: chosen,
        other_len,
        base: p.res.org(),
        table_at: block.table_at,
        blob_len: block.bytes.len() + slots_len,
        slots_at: (p.slots > 0).then_some((block.slots_at, block.slot_size)),
        example_line,
    })
}

/// Paramètres de l'affichage du sprite 0 à la frame `F` en (`x`, `y`).
fn show(x: u32, y: u32, slot: u8) -> String {
    format!(
        "POKE B+6,0:POKE B+7,{}:POKE B+8,{}:POKE B+9,{y}:POKE B+10,F:POKE B+11,{slot}:CALLM B",
        x / 256,
        x % 256
    )
}

fn text(
    p: &Params<'_>,
    block: &Block,
    format: DataFormat,
) -> Result<(String, Option<u32>), FormatError> {
    let mut prog = Program::new(p.start, p.step);
    let res = p.res;
    let base = res.org();
    let title: String = super::ascii_text(p.title)
        .to_uppercase()
        .chars()
        .take(60)
        .collect();
    prog.line(format!("REM {title}"));
    prog.line(t("REM CALLM B : POKE B+6,SPRITE:POKE B+7,INT(X/256)").to_uppercase());
    prog.line("REM POKE B+8,X MOD 256:POKE B+9,Y:POKE B+10,FRAME");
    prog.line(t("REM POKE B+11,TAMPON (255 : SANS FOND)").to_uppercase());
    if p.slots > 0 {
        prog.line(t("REM FOND : POKE B+11,TAMPON:CALLM B+3 LE RESTAURE").to_uppercase());
    }
    let width = 8 * res.fields();
    let blob_len = usize::from(res.block_end() - block.slots_at);
    prog.line(
        tr!(
            "REM X 0-{} (PAR 8), Y 0-{} ; BLOC DE {blob_len} OCTETS",
            width - 1,
            res.lines() - 1
        )
        .to_uppercase(),
    );
    let mode = res.mode_number(p.sixteen);
    let colorg = (!p.sixteen).then(|| {
        let [a, b, c, d] = p.registers;
        format!("COLORG {a} {b} {c} {d}")
    });
    let open = match &colorg {
        Some(c) => format!("MODE {mode}:{c}"),
        None => format!("MODE {mode}"),
    };
    // Chargement en mode texte : le bloc finit sous l'écran texte.
    prog.line(format!(
        "IF PEEK(#2A3)+256*PEEK(#2A4)>{} THEN PRINT \"{}\":STOP",
        block.slots_at - 256,
        super::basic_ascii(t("PROGRAMME TROP GROS")).to_uppercase()
    ));
    prog.line(format!("B={base}:A={}:READ N", block.table_at));
    prog.line("FOR L=1 TO N");
    match format {
        // MID$ compte à partir de 0 sur le DAI.
        DataFormat::Hex => {
            prog.line("READ D$,C:S=0:FOR I=0 TO LEN(D$)-1 STEP 2");
            prog.line("H=ASC(MID$(D$,I,1))-48:G=ASC(MID$(D$,I+1,1))-48");
            prog.line("H=H-7*INT(H/16):G=G-7*INT(G/16):V=16*H+G");
            prog.line("POKE A,V:A=A+1:S=S+V:NEXT I");
        }
        DataFormat::Decimal => {
            prog.line("READ K:S=0:FOR I=1 TO K:READ V:POKE A,V:A=A+1:S=S+V:NEXT I:READ C");
        }
    }
    prog.line(format!(
        "IF S<>C THEN PRINT \"{}\";L:STOP",
        super::basic_ascii(t("ERREUR DATA")).to_uppercase()
    ));
    prog.line("NEXT L");
    prog.line(open.clone());
    prog.line(format!(
        "IF PEEK(#2A5)+256*PEEK(#2A6)<{} THEN MODE 0:PRINT \"{}\":STOP",
        res.block_end(),
        super::basic_ascii(t("ECRAN TROP GRAND")).to_uppercase()
    ));
    if p.slots > 0 {
        prog.line(format!(
            "FOR I=0 TO {}:POKE {}+I*{},0:NEXT I",
            p.slots - 1,
            block.slots_at,
            block.slot_size
        ));
    }
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let delay = (LOOPS_PER_SECOND / ex.fps.max(0.5)).round().max(1.0) as u32;
        let last = ex.frames.saturating_sub(1);
        let x = width.saturating_sub(ex.width) / 2 / 8 * 8;
        let y = res.lines().saturating_sub(ex.height) / 2;
        let erase = if p.slots > 0 {
            "POKE B+11,0:CALLM B+3".to_owned()
        } else {
            open.clone()
        };
        let first = prog.line(format!("FOR F=0 TO {last}:{erase}"));
        example_line = Some(first);
        prog.line(show(x, y, if p.slots > 0 { 0 } else { 255 }));
        prog.line(format!("FOR T=1 TO {delay}:NEXT T:NEXT F:GOTO {first}"));
    }
    prog.line("END");
    let payloads = super::data_payloads(&block.bytes, format);
    prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    let text = prog.text();
    if let Some(l) = text.lines().find(|l| l.len() > MAX_LINE_LEN) {
        return Err(FormatError::Unsupported(tr!(
            "ligne de {} caractères (au plus {MAX_LINE_LEN}) : {l}",
            l.len()
        )));
    }
    if prog.last_number().unwrap_or(0) > MAX_LINE {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de {MAX_LINE} (réduire --opt ligne= ou --opt pas=)"
        )));
    }
    Ok((text, example_line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprites() -> Vec<SpriteData> {
        vec![SpriteData {
            frames: vec![vec![0x0F, 0xF0, 0x12], vec![0xFF, 0x00, 0x00]],
            fields: 1,
            height: 1,
        }]
    }

    #[test]
    fn geometry() {
        assert_eq!(Resolution::R352.mode_number(true), 5);
        assert_eq!(Resolution::R352.mode_number(false), 6);
        assert_eq!(Resolution::R88.mode_number(true), 1);
        assert_eq!(Resolution::R176.bytes_per_line(), 46);
        assert_eq!(Resolution::from_fields(66), None);
        for r in [Resolution::R88, Resolution::R176, Resolution::R352] {
            assert_eq!(
                usize::from(r.org()) + r.code().len(),
                usize::from(r.block_end())
            );
            assert!(r.block_end() <= TEXT_SCREEN_BOTTOM);
        }
    }

    #[test]
    fn blob_layout() {
        let r = Resolution::R352;
        let b = blob(r, &sprites(), 0).unwrap();
        let t = 9 + 6;
        assert_eq!(
            usize::from(b.table_at) + b.bytes.len(),
            usize::from(r.block_end())
        );
        let data = b.table_at + 9;
        assert_eq!(
            &b.bytes[..9],
            &[1, data as u8, (data >> 8) as u8, 3, 0, 2, 1, 1, 0]
        );
        assert_eq!(&b.bytes[9..t], &[0x0F, 0xF0, 0x12, 0xFF, 0x00, 0x00]);
        let h = t + DA_HEADER_AT;
        assert_eq!(&b.bytes[h..h + 2], &b.table_at.to_le_bytes());
        assert_eq!(&b.bytes[h + 2..h + 7], &[0; 5]);
        assert_eq!(b.slots_at, b.table_at);
        assert_eq!(slot_size(&sprites()), 7);
        let f = blob(r, &sprites(), 3).unwrap();
        assert_eq!(f.table_at, b.table_at);
        assert_eq!(f.slots_at, b.table_at - 21);
        assert_eq!(
            &f.bytes[h + 2..h + 7],
            &[f.slots_at as u8, (f.slots_at >> 8) as u8, 7, 0, 3]
        );
        assert!(blob(r, &[], 0).is_err());
        let bad = vec![SpriteData {
            frames: vec![vec![0; 2]],
            fields: 1,
            height: 1,
        }];
        assert!(blob(r, &bad, 0).is_err());
        let tall = vec![SpriteData {
            frames: vec![vec![0; 3 * 66]],
            fields: 1,
            height: 66,
        }];
        assert!(blob(Resolution::R88, &tall, 0).is_err());
        let big = vec![SpriteData {
            frames: vec![vec![0; 3 * 44 * 200]; 2],
            fields: 44,
            height: 200,
        }];
        assert!(blob(r, &big, 0).is_err());
    }

    #[test]
    fn programs() {
        let s = sprites();
        let mut p = Params {
            res: Resolution::R352,
            sixteen: true,
            registers: [0, 5, 10, 15],
            start: 10,
            step: 10,
            data: None,
            example: Some(Example {
                width: 8,
                height: 1,
                frames: 2,
                fps: 10.0,
            }),
            sprites: &s,
            title: "Essai é",
            slots: 0,
        };
        let g = program(&p).unwrap();
        assert!(g.text.starts_with("10 REM ESSAI E\n"));
        assert!(g.text.contains(" MODE 5\n"));
        assert!(!g.text.contains("COLORG"));
        assert!(
            g.text
                .contains(&format!("B={}:A={}:READ N\n", g.base, g.table_at))
        );
        assert!(g.text.contains("FOR F=0 TO 1:MODE 5\n"));
        assert!(g.text.contains(
            "POKE B+6,0:POKE B+7,0:POKE B+8,168:POKE B+9,127:POKE B+10,F:POKE B+11,255:CALLM B\n"
        ));
        assert!(g.text.contains("FOR T=1 TO 277:NEXT T"));
        assert_eq!(g.text, g.text.to_uppercase());
        assert!(
            g.text.lines().all(|l| l.len() <= MAX_LINE_LEN),
            "{}",
            g.text
        );
        p.sixteen = false;
        p.res = Resolution::R88;
        p.registers = [1, 3, 12, 14];
        p.slots = 2;
        p.data = Some(DataFormat::Decimal);
        let g = program(&p).unwrap();
        assert!(g.text.contains(" MODE 2:COLORG 1 3 12 14\n"));
        assert!(g.text.contains("READ K:S=0"));
        assert!(g.text.contains("FOR F=0 TO 1:POKE B+11,0:CALLM B+3\n"));
        assert!(
            g.text
                .contains("POKE B+9,32:POKE B+10,F:POKE B+11,0:CALLM B\n")
        );
        let (at, size) = g.slots_at.unwrap();
        assert_eq!(
            usize::from(at) + g.blob_len,
            usize::from(Resolution::R88.block_end())
        );
        assert_eq!(size, 7);
        p.data = Some(DataFormat::Hex);
        let g = program(&p).unwrap();
        assert!(g.text.contains("FOR I=0 TO LEN(D$)-1 STEP 2\n"));
        assert!(
            g.text
                .contains("H=H-7*INT(H/16):G=G-7*INT(G/16):V=16*H+G\n")
        );
        assert!(g.text.lines().all(|l| l.len() <= MAX_LINE_LEN));
        p.start = 65_530;
        assert!(program(&p).is_err());
    }

    /// Les trois variantes correspondent à sjasmplus (`--i8080`, `PATH`),
    /// assemblées en [`Resolution::org`] (contrôle de la source).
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
        let dir = std::env::temp_dir().join(format!("da-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for r in [Resolution::R88, Resolution::R176, Resolution::R352] {
            std::fs::write(
                dir.join("b.asm"),
                format!("        org 0x{:04X}\n{}", r.org(), r.source()),
            )
            .unwrap();
            let out = std::process::Command::new("sjasmplus")
                .args(["--i8080", "--nologo", "--raw=b.bin", "b.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stdout)
            );
            assert_eq!(std::fs::read(dir.join("b.bin")).unwrap(), r.code(), "{r:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
