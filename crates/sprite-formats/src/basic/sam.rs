//! SAM Coupé : programmes SAM BASIC — famille A (`CALL b,…` avec
//! paramètres) et famille B (procédures `sprite`, `spritef`, `efface`
//! définies par `DEF PROC`), modes 1 à 4.
//!
//! Le bloc (préambule [`SB_STUB`], routines de `sam-asm` :
//! `sam_draw_masked` en MODE 3 et 4, `sam_mode2_draw` en MODE 2,
//! `zx_draw_masked` en MODE 1, table des sprites, frames au format
//! `sam-linear` du mode, puis tampons de fond) est chargé à l'adresse
//! linéaire **65 536** (49 152 s'il dépasse 16 Kio ; 32 Kio au plus) : un
//! multiple de 16 384 que `CALL` place en `&8000` (section C, page suivante
//! en D). Le code est donc assemblé une fois en `&8000` ([`SB_CODE`]) et
//! rien n'est relogé ; `CLEAR` protège le bloc (`RAMTOP` vaut 81 919 au
//! démarrage d'un SAM de 512 Kio avec SAMDOS).
//!
//! - famille A : `CALL b,sprite,x,y,frame` affiche, `CALL
//!   b,sprite,x,y,frame,tampon` sauve le fond dans le tampon puis affiche,
//!   `CALL b,tampon` restaure le fond et libère le tampon ;
//! - famille B : `sprite n,x,y,f`, `spritef t,n,x,y,f` et `efface t`,
//!   procédures qui appellent le bloc.
//!
//! Les paramètres sont lus sur la pile du calculateur par `JGETINT`
//! (`&0121`) : chaque paramètre y occupe deux entrées (valeur, puis type),
//! constaté dans SimCoupe. Pendant le dessin : interruptions masquées,
//! pile privée, écran projeté par LMPR d'après `CUSCRNP` (`&5A78`). x en
//! points (0–255, 0–511 en MODE 3), ramené à l'octet d'écran (2, 4 ou 8
//! points) ; y en lignes (0–191). Un écran d'un autre mode, un sprite ou une
//! frame hors table, un sprite qui sortirait de l'écran : rien n'est
//! dessiné. MODE 1 : les attributs suivent la disposition du Spectrum
//! (rangées de 8 lignes à partir de `y / 8`).
//!
//! Livrables : texte `.bas` (mots-clés en majuscules, noms en minuscules,
//! comme une liste du SAM) et disquette `.mgt` dont le fichier `auto` se
//! lance seul au démarrage de SAMDOS ([`crate::native::sam_basic`]).
//! Références : `[sam-basic]` dans `docs/hardware/verification.md` (*SAM
//! Coupé Technical Manual* v3.0, fichiers enregistrés par la ROM dans
//! SimCoupe) ; vérification dans SimCoupe (`sprite-verify sam-basic`).

use super::{DataFormat, Program};
use crate::error::FormatError;
use crate::native::sam_basic;
use sprite_i18n::{t, tr};

/// Source sjasmplus du préambule, suivie de `zx_draw_masked`
/// ([`crate::asm::ZX_DRAW_MASKED`]), de `sam_draw_masked`
/// ([`crate::asm::SAM_DRAW_MASKED`]), de `sam_mode2_draw`
/// ([`crate::asm::SAM_MODE2_DRAW`]) et de l'étiquette `sb_table`.
pub const SB_STUB: &str = r#"; sb : sprites du SAM Coupé depuis le BASIC (CALL), modes 1 à 4.
;   CPU Z80, sjasmplus. Bloc chargé à une adresse linéaire multiple de
;   16384 (65536 ou 49152) : CALL le voit en &8000 (section C, page
;   suivante en D) ; assemblé en ORG &8000, rien n'est relogé.
;   CALL b,sprite,x,y,frame         affiche
;   CALL b,sprite,x,y,frame,tampon  sauve le fond dans le tampon, affiche
;   CALL b,tampon                   restaure le fond du tampon, le libère
;   Paramètres lus par JGETINT (&0121) sur la pile du calculateur, le
;   dernier en premier : chaque paramètre y occupe deux entrées, sa valeur
;   puis son type (au sommet) ; A = nombre de paramètres. Puis : interruptions
;   masquées, pile privée, écran projeté par LMPR (port 250) d'après
;   CUSCRNP (&5A78 : page en bits 4-0, mode - 1 en bits 6-5) : MODE 3 et
;   4 en &0000 (24 Ko), MODE 2 en &0000 (bitmap, attributs en &2000),
;   MODE 1 en &4000 (disposition du Spectrum). Un écran d'un autre mode
;   que celui du bloc, un sprite ou une frame hors table, un sprite qui
;   sortirait de l'écran : rien n'est dessiné.
;   Table (sb_table) : mode (1-4), nombre de sprites, puis 8 octets par
;   sprite : données (adresse en section C/D), taille d'une frame, frames,
;   largeur en octets, hauteur en lignes, 0.
JGETINT equ 0x0121
CUSCRNP equ 0x5A78
sb_entry:
        push ix
        push iy
        ld (sb_np), a
        cp 1
        jr z, sb_p1
        cp 4
        jr z, sb_p4
        cp 5
        jr z, sb_p5
        ; autre nombre : les paramètres restent sur la pile du calculateur
        ; (leur devenir après le retour n'a pas été vérifié)
        jr sb_exit
sb_p1:  call sb_int                 ; CALL b,tampon
        ld (sb_t), hl
        jr sb_go
sb_p5:  call sb_int                 ; tampon (dernier paramètre)
        ld (sb_t), hl
        jr sb_p4b
sb_p4:  ld hl, 255
        ld (sb_t), hl
sb_p4b: call sb_int                 ; frame
        ld (sb_f), hl
        call sb_int                 ; y
        ld (sb_y), hl
        call sb_int                 ; x
        ld (sb_x), hl
        call sb_int                 ; sprite
        ld (sb_n), hl
sb_go:  ld a, (CUSCRNP)
        ld (sb_scr), a
        di
        ld (sb_sp), sp
        ld sp, sb_stack_top
        in a, (250)
        ld (sb_lmpr), a
        ld a, (sb_scr)              ; mode de l'écran = mode du bloc ?
        and 0x60
        rrca
        rrca
        rrca
        rrca
        rrca                        ; mode - 1
        inc a
        ld b, a
        ld a, (sb_table)
        cp b
        jr nz, sb_back
        ld a, (sb_scr)
        and 0x1F
        ld b, a
        ld a, (sb_table)
        cp 1
        ld a, b
        jr nz, sb_lm
        dec a                       ; MODE 1 : écran en section B (&4000)
sb_lm:  or 0x20                     ; RAM en section A
        out (250), a
        ld a, (sb_np)
        cp 1
        jr nz, sb_show
        call sb_restore
        jr sb_back
sb_show:
        call sb_draw
sb_back:
        ld a, (sb_lmpr)
        out (250), a
        ld sp, (sb_sp)
        ei
sb_exit:
        pop iy
        pop ix
        ret

; sb_int : HL = paramètre suivant (le type, au sommet, est d'abord jeté).
sb_int: call JGETINT
        jp JGETINT

; sb_draw : contrôle les paramètres, sauve le fond si un tampon est
;   demandé, affiche.
sb_draw:
        ld a, (sb_n+1)              ; sprite, frame, y : < 256
        ld hl, sb_f+1
        or (hl)
        ld hl, sb_y+1
        or (hl)
        ret nz
        ld a, (sb_n)
        ld hl, sb_table+1
        cp (hl)
        ret nc                      ; sprite hors table
        add a, a
        add a, a
        add a, a
        ld e, a
        ld d, 0
        ld ix, sb_table+2
        add ix, de                  ; fiche du sprite
        ld a, (sb_f)
        cp (ix+4)
        ret nc                      ; frame hors table
        ld l, (ix+0)                ; données de la frame
        ld h, (ix+1)
        ld b, a
        or a
        jr z, sb_d1
        ld e, (ix+2)
        ld d, (ix+3)
sb_dm:  add hl, de
        djnz sb_dm
sb_d1:  ld (sb_data), hl
        ld a, (ix+5)
        ld (sb_w), a
        ld a, (ix+6)
        ld (sb_h), a
        ; colonne d'octet = x >> décalage du mode (1, 2 ou 3)
        ld hl, (sb_x)
        ld a, (sb_table)
        ld b, 3                     ; MODE 1 et 2 : 8 points par octet
        cp 3
        jr c, sb_sh
        ld b, 2                     ; MODE 3 : 4 points
        jr z, sb_sh
        ld b, 1                     ; MODE 4 : 2 points
sb_sh:  srl h
        rr l
        djnz sb_sh
        ld a, h
        or a
        ret nz
        ld a, l
        ld (sb_col), a
        ; bornes : colonne + largeur <= octets par ligne, y + hauteur <= 192
        ld a, (sb_table)
        ld c, 32
        cp 3
        jr c, sb_bl
        ld c, 128
sb_bl:  ld a, (sb_col)
        ld hl, sb_w
        add a, (hl)
        jr c, sb_out
        cp c
        jr z, sb_xok
        jr nc, sb_out
sb_xok: ld a, (sb_y)
        ld hl, sb_h
        add a, (hl)
        jr c, sb_out
        cp 193
        jr nc, sb_out
        ; sauvegarde du fond
        ld hl, (sb_t)
        ld a, h
        or a
        jr nz, sb_nosave
        ld a, l
        call sb_slot
        jr c, sb_nosave
        ld (hl), 1                  ; fiche : indicateur, y, colonne, l, h
        inc hl
        ld a, (sb_y)
        ld (hl), a
        inc hl
        ld a, (sb_col)
        ld (hl), a
        inc hl
        ld a, (sb_w)
        ld (hl), a
        inc hl
        ld a, (sb_h)
        ld (hl), a
        inc hl
        ld a, 1                     ; écran -> tampon
        call sb_copy
sb_nosave:
        ; affichage selon le mode
        ld ix, (sb_data)
        ld a, (sb_h)
        ld b, a
        ld a, (sb_w)
        ld c, a
        ld a, (sb_y)
        ld d, a
        ld a, (sb_col)
        ld e, a
        ld a, (sb_table)
        cp 1
        jp z, zx_draw_masked        ; D = ligne, E = colonne
        call sb_addr                ; HL = adresse de la ligne D, colonne E
        ld a, (sb_table)
        cp 2
        jp z, sam_mode2_draw
        jp sam_draw_masked
sb_out: ret

; sb_addr : HL = adresse de (D = ligne, E = colonne d'octet) en MODE 2
;   (32 octets par ligne) ou 3/4 (128 octets par ligne), écran en &0000.
;   Détruit AF.
sb_addr:
        ld a, (sb_table)
        cp 3
        jp nc, sam_scr_addr         ; D * 128 + E
        ld l, d
        ld h, 0
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl                  ; 32 * ligne
        ld a, l
        or e
        ld l, a
        ret

; sb_slot : A = n° de tampon -> HL = sa fiche ; retenue si n° >= nombre.
sb_slot:
        ld hl, sb_nslots
        cp (hl)
        ccf
        ret c
        ld hl, (sb_slots)
        or a
        ret z
        ld de, (sb_slotsize)
        ld b, a
sb_sm:  add hl, de
        djnz sb_sm
        or a
        ret

; sb_restore : remet le fond du tampon sb_t, puis le libère.
sb_restore:
        ld hl, (sb_t)
        ld a, h
        or a
        ret nz
        ld a, l
        call sb_slot
        ret c
        ld a, (hl)
        or a
        ret z                       ; rien de sauvegardé
        ld (hl), 0
        inc hl
        ld a, (hl)
        ld (sb_y), a
        inc hl
        ld a, (hl)
        ld (sb_col), a
        inc hl
        ld a, (hl)
        ld (sb_w), a
        inc hl
        ld a, (hl)
        ld (sb_h), a
        inc hl
        xor a                       ; tampon -> écran
        ; (suite dans sb_copy)

; sb_copy : A = sens (1 : écran -> tampon), HL = octets de la fiche ;
;   copie la zone (sb_y, sb_col, sb_w, sb_h) : lignes (et, en MODE 2,
;   le plan des attributs ; en MODE 1, les rangées d'attributs).
sb_copy:
        ld (sb_dir), a
        ex de, hl                   ; DE = tampon
        ld a, (sb_h)
        ld b, a
        ld a, (sb_y)
        ld (sb_row), a
sb_cl:  push bc
        ld a, (sb_row)
        push de
        ld d, a
        ld a, (sb_col)
        ld e, a
        ld a, (sb_table)
        cp 1
        jr nz, sb_cl2
        call zx_scr_addr            ; MODE 1 : disposition du Spectrum
        jr sb_cl3
sb_cl2: call sb_addr
sb_cl3: pop de
        call sb_move
        ld a, (sb_table)
        cp 2
        jr nz, sb_cl4
        set 5, h                    ; MODE 2 : attributs en +&2000
        call sb_move
sb_cl4: ld hl, sb_row
        inc (hl)
        pop bc
        djnz sb_cl
        ld a, (sb_table)
        cp 1
        ret nz
        ; MODE 1 : (h + 7) / 8 rangées d'attributs à partir de y / 8
        ld a, (sb_h)
        add a, 7
        rrca
        rrca
        rrca
        and 0x1F
        ld b, a
        ld a, (sb_y)
        rrca
        rrca
        rrca
        and 0x1F
        ld l, a
        ld h, 0
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl
        ld a, (sb_col)
        or l
        ld l, a
        push de
        ld de, 0x5800
        add hl, de
        pop de
sb_ca:  push bc
        push hl
        call sb_move
        pop hl
        ld bc, 32
        add hl, bc
        pop bc
        djnz sb_ca
        ret

; sb_move : copie sb_w octets entre l'écran (HL) et le tampon (DE) selon
;   sb_dir ; avance DE ; conserve HL.
sb_move:
        push hl
        ld a, (sb_w)
        ld c, a
        ld b, 0
        ld a, (sb_dir)
        or a
        jr z, sb_mr
        ldir                        ; écran -> tampon
        pop hl
        ret
sb_mr:  ex de, hl                   ; tampon -> écran
        ldir
        ex de, hl
        pop hl
        ret

sb_np:  db 0
sb_scr: db 0
sb_lmpr: db 0
sb_sp:  dw 0
sb_n:   dw 0
sb_x:   dw 0
sb_y:   dw 0
sb_f:   dw 0
sb_t:   dw 255
sb_data: dw 0
sb_w:   db 0
sb_h:   db 0
sb_col: db 0
sb_dir: db 0
sb_row: db 0
sb_slots:                           ; adresse des tampons (écrite à l'export)
        dw 0
sb_slotsize:                        ; taille d'une fiche
        dw 0
sb_nslots:                          ; nombre de tampons
        db 0
sb_stack:
        ds 48
sb_stack_top:
"#;

/// Préambule et routines assemblés en `&8000`.
pub const SB_CODE: [u8; 873] = [
    0xDD, 0xE5, 0xFD, 0xE5, 0x32, 0x5F, 0x82, 0xFE, 0x01, 0x28, 0x0A, 0xFE, 0x04, 0x28, 0x16, 0xFE,
    0x05, 0x28, 0x0A, 0x18, 0x7F, 0xCD, 0x99, 0x80, 0x22, 0x6C, 0x82, 0x18, 0x26, 0xCD, 0x99, 0x80,
    0x22, 0x6C, 0x82, 0x18, 0x06, 0x21, 0xFF, 0x00, 0x22, 0x6C, 0x82, 0xCD, 0x99, 0x80, 0x22, 0x6A,
    0x82, 0xCD, 0x99, 0x80, 0x22, 0x68, 0x82, 0xCD, 0x99, 0x80, 0x22, 0x66, 0x82, 0xCD, 0x99, 0x80,
    0x22, 0x64, 0x82, 0x3A, 0x78, 0x5A, 0x32, 0x60, 0x82, 0xF3, 0xED, 0x73, 0x62, 0x82, 0x31, 0xAA,
    0x82, 0xDB, 0xFA, 0x32, 0x61, 0x82, 0x3A, 0x60, 0x82, 0xE6, 0x60, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F,
    0x3C, 0x47, 0x3A, 0x69, 0x83, 0xB8, 0x20, 0x22, 0x3A, 0x60, 0x82, 0xE6, 0x1F, 0x47, 0x3A, 0x69,
    0x83, 0xFE, 0x01, 0x78, 0x20, 0x01, 0x3D, 0xF6, 0x20, 0xD3, 0xFA, 0x3A, 0x5F, 0x82, 0xFE, 0x01,
    0x20, 0x05, 0xCD, 0xAA, 0x81, 0x18, 0x03, 0xCD, 0x9F, 0x80, 0x3A, 0x61, 0x82, 0xD3, 0xFA, 0xED,
    0x7B, 0x62, 0x82, 0xFB, 0xFD, 0xE1, 0xDD, 0xE1, 0xC9, 0xCD, 0x21, 0x01, 0xC3, 0x21, 0x01, 0x3A,
    0x65, 0x82, 0x21, 0x6B, 0x82, 0xB6, 0x21, 0x69, 0x82, 0xB6, 0xC0, 0x3A, 0x64, 0x82, 0x21, 0x6A,
    0x83, 0xBE, 0xD0, 0x87, 0x87, 0x87, 0x5F, 0x16, 0x00, 0xDD, 0x21, 0x6B, 0x83, 0xDD, 0x19, 0x3A,
    0x6A, 0x82, 0xDD, 0xBE, 0x04, 0xD0, 0xDD, 0x6E, 0x00, 0xDD, 0x66, 0x01, 0x47, 0xB7, 0x28, 0x09,
    0xDD, 0x5E, 0x02, 0xDD, 0x56, 0x03, 0x19, 0x10, 0xFD, 0x22, 0x6E, 0x82, 0xDD, 0x7E, 0x05, 0x32,
    0x70, 0x82, 0xDD, 0x7E, 0x06, 0x32, 0x71, 0x82, 0x2A, 0x66, 0x82, 0x3A, 0x69, 0x83, 0x06, 0x03,
    0xFE, 0x03, 0x38, 0x06, 0x06, 0x02, 0x28, 0x02, 0x06, 0x01, 0xCB, 0x3C, 0xCB, 0x1D, 0x10, 0xFA,
    0x7C, 0xB7, 0xC0, 0x7D, 0x32, 0x72, 0x82, 0x3A, 0x69, 0x83, 0x0E, 0x20, 0xFE, 0x03, 0x38, 0x02,
    0x0E, 0x80, 0x3A, 0x72, 0x82, 0x21, 0x70, 0x82, 0x86, 0x38, 0x65, 0xB9, 0x28, 0x02, 0x30, 0x60,
    0x3A, 0x68, 0x82, 0x21, 0x71, 0x82, 0x86, 0x38, 0x57, 0xFE, 0xC1, 0x30, 0x53, 0x2A, 0x6C, 0x82,
    0x7C, 0xB7, 0x20, 0x22, 0x7D, 0xCD, 0x95, 0x81, 0x38, 0x1C, 0x36, 0x01, 0x23, 0x3A, 0x68, 0x82,
    0x77, 0x23, 0x3A, 0x72, 0x82, 0x77, 0x23, 0x3A, 0x70, 0x82, 0x77, 0x23, 0x3A, 0x71, 0x82, 0x77,
    0x23, 0x3E, 0x01, 0xCD, 0xD0, 0x81, 0xDD, 0x2A, 0x6E, 0x82, 0x3A, 0x71, 0x82, 0x47, 0x3A, 0x70,
    0x82, 0x4F, 0x3A, 0x68, 0x82, 0x57, 0x3A, 0x72, 0x82, 0x5F, 0x3A, 0x69, 0x83, 0xFE, 0x01, 0xCA,
    0xAA, 0x82, 0xCD, 0x81, 0x81, 0x3A, 0x69, 0x83, 0xFE, 0x02, 0xCA, 0x37, 0x83, 0xC3, 0x11, 0x83,
    0xC9, 0x3A, 0x69, 0x83, 0xFE, 0x03, 0xD2, 0x2C, 0x83, 0x6A, 0x26, 0x00, 0x29, 0x29, 0x29, 0x29,
    0x29, 0x7D, 0xB3, 0x6F, 0xC9, 0x21, 0x79, 0x82, 0xBE, 0x3F, 0xD8, 0x2A, 0x75, 0x82, 0xB7, 0xC8,
    0xED, 0x5B, 0x77, 0x82, 0x47, 0x19, 0x10, 0xFD, 0xB7, 0xC9, 0x2A, 0x6C, 0x82, 0x7C, 0xB7, 0xC0,
    0x7D, 0xCD, 0x95, 0x81, 0xD8, 0x7E, 0xB7, 0xC8, 0x36, 0x00, 0x23, 0x7E, 0x32, 0x68, 0x82, 0x23,
    0x7E, 0x32, 0x72, 0x82, 0x23, 0x7E, 0x32, 0x70, 0x82, 0x23, 0x7E, 0x32, 0x71, 0x82, 0x23, 0xAF,
    0x32, 0x73, 0x82, 0xEB, 0x3A, 0x71, 0x82, 0x47, 0x3A, 0x68, 0x82, 0x32, 0x74, 0x82, 0xC5, 0x3A,
    0x74, 0x82, 0xD5, 0x57, 0x3A, 0x72, 0x82, 0x5F, 0x3A, 0x69, 0x83, 0xFE, 0x01, 0x20, 0x05, 0xCD,
    0xFB, 0x82, 0x18, 0x03, 0xCD, 0x81, 0x81, 0xD1, 0xCD, 0x48, 0x82, 0x3A, 0x69, 0x83, 0xFE, 0x02,
    0x20, 0x05, 0xCB, 0xEC, 0xCD, 0x48, 0x82, 0x21, 0x74, 0x82, 0x34, 0xC1, 0x10, 0xD0, 0x3A, 0x69,
    0x83, 0xFE, 0x01, 0xC0, 0x3A, 0x71, 0x82, 0xC6, 0x07, 0x0F, 0x0F, 0x0F, 0xE6, 0x1F, 0x47, 0x3A,
    0x68, 0x82, 0x0F, 0x0F, 0x0F, 0xE6, 0x1F, 0x6F, 0x26, 0x00, 0x29, 0x29, 0x29, 0x29, 0x29, 0x3A,
    0x72, 0x82, 0xB5, 0x6F, 0xD5, 0x11, 0x00, 0x58, 0x19, 0xD1, 0xC5, 0xE5, 0xCD, 0x48, 0x82, 0xE1,
    0x01, 0x20, 0x00, 0x09, 0xC1, 0x10, 0xF3, 0xC9, 0xE5, 0x3A, 0x70, 0x82, 0x4F, 0x06, 0x00, 0x3A,
    0x73, 0x82, 0xB7, 0x28, 0x04, 0xED, 0xB0, 0xE1, 0xC9, 0xEB, 0xED, 0xB0, 0xEB, 0xE1, 0xC9, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xD5, 0xC5, 0xC5, 0xD5, 0xCD, 0xFB,
    0x82, 0x41, 0x7E, 0xDD, 0xA6, 0x00, 0xDD, 0xB6, 0x01, 0x77, 0xDD, 0x23, 0xDD, 0x23, 0x2C, 0x10,
    0xF1, 0xD1, 0xC1, 0x14, 0x10, 0xE6, 0xC1, 0xD1, 0x78, 0xC6, 0x07, 0x0F, 0x0F, 0x0F, 0xE6, 0x1F,
    0x47, 0x7A, 0x0F, 0x0F, 0x0F, 0xE6, 0x1F, 0x6F, 0x26, 0x00, 0x29, 0x29, 0x29, 0x29, 0x29, 0x7D,
    0xB3, 0x6F, 0x11, 0x00, 0x58, 0x19, 0xC5, 0xE5, 0x41, 0xDD, 0x7E, 0x00, 0x77, 0xDD, 0x23, 0x23,
    0x10, 0xF7, 0xE1, 0x11, 0x20, 0x00, 0x19, 0xC1, 0x10, 0xEC, 0xC9, 0x7A, 0xE6, 0x07, 0xF6, 0x40,
    0x67, 0x7A, 0x1F, 0x1F, 0x1F, 0xE6, 0x18, 0xB4, 0x67, 0x7A, 0x17, 0x17, 0xE6, 0xE0, 0xB3, 0x6F,
    0xC9, 0x11, 0x80, 0x00, 0xC5, 0xE5, 0x41, 0x7E, 0xDD, 0xA6, 0x00, 0xDD, 0xB6, 0x01, 0x77, 0xDD,
    0x23, 0xDD, 0x23, 0x23, 0x10, 0xF1, 0xE1, 0x19, 0xC1, 0x10, 0xE9, 0xC9, 0x62, 0x2E, 0x00, 0xCB,
    0x3C, 0xCB, 0x1D, 0x7D, 0xB3, 0x6F, 0xC9, 0x11, 0x20, 0x00, 0xC5, 0xE5, 0x41, 0x7E, 0xDD, 0xA6,
    0x00, 0xDD, 0xB6, 0x01, 0x77, 0xDD, 0x7E, 0x00, 0xFE, 0xFF, 0x28, 0x0C, 0xCB, 0xEC, 0x7E, 0xDD,
    0xA6, 0x03, 0xDD, 0xB6, 0x02, 0x77, 0xCB, 0xAC, 0xDD, 0x23, 0xDD, 0x23, 0xDD, 0x23, 0xDD, 0x23,
    0x23, 0x10, 0xDA, 0xE1, 0x19, 0xC1, 0x10, 0xD2, 0xC9,
];

/// Position, dans [`SB_CODE`], de l'en-tête des tampons de fond écrit à
/// l'export : adresse des tampons dans la section C (mot), taille d'une
/// fiche (mot), nombre (octet). Fiche : indicateur, ligne, colonne
/// d'octet, largeur, hauteur, puis les octets recouverts (MODE 2 : bitmap
/// puis attributs de chaque ligne ; MODE 1 : lignes puis rangées
/// d'attributs).
pub const SB_SLOTS_AT: usize = 0x275;

/// Adresse linéaire du bloc s'il tient en 16 Kio.
pub const BASE_SMALL: u32 = 65_536;

/// Adresse linéaire du bloc de 16 à 32 Kio.
pub const BASE_LARGE: u32 = 49_152;

/// Données d'un sprite : frames au format `sam-linear` du mode,
/// dimensions en octets d'écran et en lignes.
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Frames.
    pub frames: Vec<Vec<u8>>,
    /// Largeur en octets d'écran.
    pub width_bytes: u8,
    /// Hauteur en lignes.
    pub height: u8,
}

/// Octets d'écran par ligne du mode (32 en MODE 1 et 2, 128 en MODE 3 et 4).
pub fn bytes_per_line(mode: u8) -> u32 {
    if mode >= 3 { 128 } else { 32 }
}

/// Points par octet d'écran (8 en MODE 1 et 2, 4 en MODE 3, 2 en MODE 4).
pub fn points_per_byte(mode: u8) -> u32 {
    match mode {
        4 => 2,
        3 => 4,
        _ => 8,
    }
}

/// Taille d'une frame au format du mode.
fn frame_len(mode: u8, w: usize, h: usize) -> usize {
    match mode {
        1 => 2 * w * h + w * h.div_ceil(8),
        2 => 4 * w * h,
        _ => 2 * w * h,
    }
}

/// Taille d'une fiche de tampon de fond pour `mode`.
pub fn slot_size(mode: u8, sprites: &[SpriteData]) -> usize {
    let w = sprites
        .iter()
        .map(|s| usize::from(s.width_bytes))
        .max()
        .unwrap_or(0);
    let h = sprites
        .iter()
        .map(|s| usize::from(s.height))
        .max()
        .unwrap_or(0);
    5 + match mode {
        1 => w * (h + h.div_ceil(8)),
        2 => 2 * w * h,
        _ => w * h,
    }
}

/// Bloc complet et son adresse linéaire : code, table (mode, nombre de
/// sprites, 8 octets par sprite), frames, puis `slots` tampons de fond mis
/// à zéro (non chargés par les `DATA`).
///
/// # Erreurs
/// Mode hors de 1–4, aucun sprite ou plus de 31, aucune frame ou plus de
/// 255, dimensions hors de l'écran, frame de taille incohérente, bloc de
/// plus de 32 Kio.
pub fn blob(mode: u8, sprites: &[SpriteData], slots: u8) -> Result<(u32, Vec<u8>), FormatError> {
    if !(1..=4).contains(&mode) {
        return Err(FormatError::Unsupported(tr!("MODE {mode} : 1 à 4")));
    }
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
        let (w, h) = (usize::from(s.width_bytes), usize::from(s.height));
        if w == 0 || w as u32 > bytes_per_line(mode) || h == 0 || h > 192 {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} : {w} octet(s) × {h} ligne(s) hors de l'écran"
            )));
        }
        let size = frame_len(mode, w, h);
        if s.frames.iter().any(|f| f.len() != size) {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} : frame de taille différente de {size} octets"
            )));
        }
    }
    let size = slot_size(mode, sprites);
    let table = 2 + 8 * sprites.len();
    let frames: usize = sprites.iter().flat_map(|s| &s.frames).map(Vec::len).sum();
    let len = SB_CODE.len() + table + frames + usize::from(slots) * size;
    let base = match len {
        0..=16_384 => BASE_SMALL,
        16_385..=32_768 => BASE_LARGE,
        _ => {
            return Err(FormatError::Unsupported(tr!(
                "bloc de {len} octets : 32 Kio au plus (réduire frames, sprites ou tampons)"
            )));
        }
    };
    let mut out = SB_CODE.to_vec();
    out.extend([mode, sprites.len() as u8]);
    let mut data = 0x8000 + SB_CODE.len() + table;
    for s in sprites {
        let fsize = s.frames[0].len();
        out.extend((data as u16).to_le_bytes());
        out.extend((fsize as u16).to_le_bytes());
        out.extend([s.frames.len() as u8, s.width_bytes, s.height, 0]);
        data += s.frames.len() * fsize;
    }
    for f in sprites.iter().flat_map(|s| &s.frames) {
        out.extend_from_slice(f);
    }
    if slots > 0 {
        let at = (0x8000 + out.len()) as u16;
        out[SB_SLOTS_AT..SB_SLOTS_AT + 2].copy_from_slice(&at.to_le_bytes());
        out[SB_SLOTS_AT + 2..SB_SLOTS_AT + 4].copy_from_slice(&(size as u16).to_le_bytes());
        out[SB_SLOTS_AT + 4] = slots;
        out.resize(out.len() + usize::from(slots) * size, 0);
    }
    Ok((base, out))
}

/// Famille de programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Famille A : `CALL b,…`.
    Call,
    /// Famille B : procédures `sprite`, `spritef`, `efface`.
    Procedure,
}

/// Noms des procédures de la famille B.
pub const PROCEDURES: [&str; 3] = ["sprite", "spritef", "efface"];

/// Exemple : premier sprite animé au centre de l'écran.
#[derive(Debug, Clone, Copy)]
pub struct Example {
    /// Largeur en points.
    pub width: u32,
    /// Hauteur en lignes.
    pub height: u32,
    /// Frames du premier sprite.
    pub frames: u32,
    /// Images par seconde (`PAUSE`, en cinquantièmes de seconde).
    pub fps: f32,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Famille.
    pub family: Family,
    /// Mode d'écran (1 à 4).
    pub mode: u8,
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Forme imposée des `DATA` (`None` : la plus courte une fois tokenisée).
    pub data: Option<DataFormat>,
    /// Couleurs des entrées de la CLUT (codes 0–127), écrites par `PALETTE`
    /// (MODE 3 : 4 entrées ; SimCoupe les enregistre dans l'ordre des valeurs
    /// de pixel 0, 2, 1, 3, voir `[sam-tech]`).
    pub palette: &'a [u8],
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
    /// Texte du programme.
    pub text: String,
    /// Disquette `.mgt` (fichier `auto`, lancé à la première ligne).
    pub mgt: Vec<u8>,
    /// Forme des `DATA` retenue.
    pub data: DataFormat,
    /// Taille du programme tokenisé.
    pub program_len: usize,
    /// Taille du programme tokenisé avec l'autre forme.
    pub other_len: usize,
    /// Adresse linéaire du bloc.
    pub base: u32,
    /// Taille du bloc (tampons compris).
    pub blob_len: usize,
    /// Tampons de fond : adresse linéaire et taille d'une fiche.
    pub slots_at: Option<(u32, usize)>,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
    /// Ligne `REM` qui termine la partie principale (point d'insertion).
    pub end_line: u32,
}

/// Programme complet.
///
/// # Erreurs
/// Bloc refusé par [`blob`], programme qui atteindrait le bloc, numéros de
/// ligne trop grands, palette de plus de 16 entrées.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let (base, full) = blob(p.mode, p.sprites, p.slots)?;
    if p.palette.len() > 16 {
        return Err(FormatError::Unsupported(tr!(
            "palette de plus de 16 entrées"
        )));
    }
    let size = slot_size(p.mode, p.sprites);
    let loaded = full.len() - usize::from(p.slots) * size;
    let bytes = &full[..loaded];
    let slots_at = (p.slots > 0).then_some((base + loaded as u32, size));
    let procs: &[&str] = match p.family {
        Family::Call => &[],
        Family::Procedure => &PROCEDURES,
    };
    let build = |format| -> Result<(String, Option<u32>, u32, Vec<u8>), FormatError> {
        let (text, line, end) = text(p, base, bytes, full.len(), slots_at, format)?;
        let tokens = sam_basic::tokenize(&text, procs)?;
        Ok((text, line, end, tokens))
    };
    let hex = build(DataFormat::Hex)?;
    let dec = build(DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.3.len() <= dec.3.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let ((text, example_line, end_line, tokens), other_len) = match chosen {
        DataFormat::Hex => (hex, dec.3.len()),
        DataFormat::Decimal => (dec, hex.3.len()),
    };
    // Programme (en PROG), variables numériques, écart de 512 octets,
    // chaînes du chargeur : marge de 2 Kio sous le bloc.
    let end = sam_basic::PROG as usize + tokens.len() + 2048;
    if end > base as usize {
        return Err(FormatError::Unsupported(tr!(
            "programme de {} octets (tokenisé) : il atteindrait le bloc en {base} ; réduire le nombre de frames (--opt frames=) ou de sprites",
            tokens.len()
        )));
    }
    let first = text
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse::<u16>().ok())
        .unwrap_or(10);
    let mgt = sam_basic::mgt("auto", &tokens, Some(first))?;
    Ok(Generated {
        text,
        mgt,
        data: chosen,
        program_len: tokens.len(),
        other_len,
        base,
        blob_len: full.len(),
        slots_at,
        example_line,
        end_line,
    })
}

/// Affichage du sprite 0 à la frame `f` en (`x`, `y`), avec sauvegarde du
/// fond dans le tampon 0 si `save`.
fn show(family: Family, x: u32, y: u32, save: bool) -> String {
    match (family, save) {
        (Family::Call, false) => format!("CALL b,0,{x},{y},f"),
        (Family::Call, true) => format!("CALL b,0,{x},{y},f,0"),
        (Family::Procedure, false) => format!("sprite 0,{x},{y},f"),
        (Family::Procedure, true) => format!("spritef 0,0,{x},{y},f"),
    }
}

fn text(
    p: &Params<'_>,
    base: u32,
    bytes: &[u8],
    full_len: usize,
    slots_at: Option<(u32, usize)>,
    format: DataFormat,
) -> Result<(String, Option<u32>, u32), FormatError> {
    let mut prog = Program::new(p.start, p.step);
    let title: String = super::ascii_text(p.title).chars().take(60).collect();
    prog.line(format!("REM {title}"));
    match p.family {
        Family::Call => {
            prog.line(t("REM Famille A : CALL b,sprite,x,y,frame"));
            if slots_at.is_some() {
                prog.line(t(
                    "REM CALL b,sprite,x,y,frame,tampon sauve le fond, CALL b,tampon le restaure",
                ));
            }
        }
        Family::Procedure => {
            prog.line(t("REM Famille B : sprite n,x,y,f"));
            if slots_at.is_some() {
                prog.line(t(
                    "REM spritef t,n,x,y,f sauve le fond, efface t le restaure",
                ));
            }
        }
    }
    let max_x = 256 * if p.mode == 3 { 2 } else { 1 } - 1;
    prog.line(tr!(
        "REM MODE {} : x 0-{max_x} (par {}), y 0-191 ; bloc de {full_len} octets en {base}",
        p.mode,
        points_per_byte(p.mode)
    ));
    prog.line(format!("CLEAR {}", base - 1));
    prog.line(format!("MODE {}", p.mode));
    for chunk in p.palette.iter().enumerate().collect::<Vec<_>>().chunks(8) {
        let parts: Vec<String> = chunk
            .iter()
            .map(|(i, c)| format!("PALETTE {i},{c}"))
            .collect();
        prog.line(parts.join(": "));
    }
    prog.line(format!("LET b={base}: LET a=b: READ n"));
    prog.line("FOR l=1 TO n");
    match format {
        DataFormat::Hex => {
            prog.line("READ d$,c: LET s=0: FOR i=1 TO LEN d$ STEP 2");
            prog.line("LET v=VAL (\"&\"+d$(i TO i+1)): POKE a,v: LET a=a+1: LET s=s+v: NEXT i");
        }
        DataFormat::Decimal => {
            prog.line("READ k: LET s=0: FOR i=1 TO k: READ v: POKE a,v: LET a=a+1: LET s=s+v: NEXT i: READ c");
        }
    }
    prog.line(format!(
        "IF s<>c THEN PRINT \"{}\";l: STOP",
        t("Erreur DATA")
    ));
    prog.line("NEXT l");
    if let Some((at, size)) = slots_at {
        prog.line(format!(
            "FOR i=0 TO {}: POKE {at}+i*{size},0: NEXT i",
            p.slots - 1
        ));
    }
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let delay = (50.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        let last = ex.frames.saturating_sub(1);
        let unit = points_per_byte(p.mode);
        let width_points: u32 = if p.mode == 3 { 512 } else { 256 };
        let x = width_points.saturating_sub(ex.width) / 2 / unit * unit;
        let mut y = 192u32.saturating_sub(ex.height) / 2;
        if p.mode == 1 {
            y &= !7;
        }
        let erase = match (slots_at.is_some(), p.family) {
            (true, Family::Call) => "CALL b,0".to_owned(),
            (true, Family::Procedure) => "efface 0".to_owned(),
            (false, _) => "CLS".to_owned(),
        };
        let first = prog.line(format!("FOR f=0 TO {last}: {erase}"));
        example_line = Some(first);
        prog.line(show(p.family, x, y, slots_at.is_some()));
        prog.line(format!("PAUSE {delay}: NEXT f: GO TO {first}"));
    }
    let end_line = prog.line(format!("REM {}", t("Fin")));
    let payloads = super::data_payloads(bytes, format);
    prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    if p.family == Family::Procedure {
        prog.line("DEF PROC sprite n,x,y,f");
        prog.line("CALL b,n,x,y,f: END PROC");
        prog.line("DEF PROC spritef t,n,x,y,f");
        prog.line("CALL b,n,x,y,f,t: END PROC");
        prog.line("DEF PROC efface t");
        prog.line("CALL b,t: END PROC");
    }
    if prog.last_number().unwrap_or(0) > sam_basic::MAX_LINE {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de {} (réduire --opt ligne= ou --opt pas=)",
            sam_basic::MAX_LINE
        )));
    }
    Ok((prog.text(), example_line, end_line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprites() -> Vec<SpriteData> {
        vec![SpriteData {
            frames: vec![vec![0x00, 0x77, 0xF0, 0x05], vec![0x0F, 0x50, 0x00, 0x11]],
            width_bytes: 2,
            height: 1,
        }]
    }

    #[test]
    fn blob_layout() {
        let (base, b) = blob(4, &sprites(), 0).unwrap();
        assert_eq!(base, BASE_SMALL);
        let t = SB_CODE.len();
        let data = 0x8000 + t + 10;
        assert_eq!(
            &b[t..t + 10],
            &[4, 1, data as u8, (data >> 8) as u8, 4, 0, 2, 2, 1, 0]
        );
        assert_eq!(
            &b[t + 10..],
            &[0x00, 0x77, 0xF0, 0x05, 0x0F, 0x50, 0x00, 0x11]
        );
        assert_eq!(slot_size(4, &sprites()), 5 + 2);
        assert_eq!(slot_size(2, &sprites()), 5 + 4);
        assert_eq!(slot_size(1, &sprites()), 5 + 2 * 2);
        let (_, f) = blob(4, &sprites(), 3).unwrap();
        let at = 0x8000 + b.len();
        assert_eq!(f.len(), b.len() + 21);
        assert_eq!(
            &f[SB_SLOTS_AT..SB_SLOTS_AT + 5],
            &[at as u8, (at >> 8) as u8, 7, 0, 3]
        );
        assert!(f[b.len()..].iter().all(|&x| x == 0));
        assert_eq!(&b[SB_SLOTS_AT..SB_SLOTS_AT + 5], &[0; 5]);
        // Gros bloc : en 49 152 ; au-delà de 32 Kio : refus.
        let big = vec![SpriteData {
            frames: vec![vec![0; 2 * 64 * 100]; 2],
            width_bytes: 64,
            height: 100,
        }];
        assert_eq!(blob(4, &big, 0).unwrap().0, BASE_LARGE);
        let huge = vec![SpriteData {
            frames: vec![vec![0; 2 * 64 * 100]; 3],
            width_bytes: 64,
            height: 100,
        }];
        assert!(blob(4, &huge, 0).is_err());
        assert!(blob(5, &sprites(), 0).is_err());
        assert!(blob(4, &[], 0).is_err());
        let bad = vec![SpriteData {
            frames: vec![vec![0; 3]],
            width_bytes: 2,
            height: 1,
        }];
        assert!(blob(4, &bad, 0).is_err());
        let wide = vec![SpriteData {
            frames: vec![vec![0; 66]],
            width_bytes: 33,
            height: 1,
        }];
        assert!(blob(2, &wide, 0).is_err());
    }

    #[test]
    fn programs() {
        let s = sprites();
        let pal = [0u8, 127, 34];
        let mut p = Params {
            family: Family::Call,
            mode: 4,
            start: 10,
            step: 10,
            data: None,
            palette: &pal,
            example: Some(Example {
                width: 4,
                height: 1,
                frames: 2,
                fps: 10.0,
            }),
            sprites: &s,
            title: "Essai é",
            slots: 0,
        };
        let g = program(&p).unwrap();
        assert!(g.text.starts_with("10 REM Essai e\n"));
        assert!(g.text.contains("CLEAR 65535\n"));
        assert!(g.text.contains("MODE 4\n"));
        assert!(
            g.text
                .contains("PALETTE 0,0: PALETTE 1,127: PALETTE 2,34\n")
        );
        assert!(g.text.contains("FOR f=0 TO 1: CLS\n"));
        assert!(g.text.contains("CALL b,0,126,95,f\n"));
        assert!(g.text.contains("PAUSE 5: NEXT f: GO TO "));
        assert!(!g.text.contains("DEF PROC"));
        assert_eq!(
            sam_basic::tokenize(&g.text, &[]).unwrap().len(),
            g.program_len
        );
        assert_eq!(g.mgt.len(), sam_basic::MGT_SIZE);
        assert_eq!(&g.mgt[1..5], b"auto");
        p.family = Family::Procedure;
        p.data = Some(DataFormat::Decimal);
        p.slots = 2;
        p.mode = 3;
        let g = program(&p).unwrap();
        assert!(g.text.contains("DEF PROC spritef t,n,x,y,f\n"));
        assert!(g.text.contains("READ k: LET s=0"));
        assert!(g.text.contains("FOR i=0 TO 1: POKE "));
        assert!(g.text.contains(": efface 0\n"));
        assert!(g.text.contains("spritef 0,0,252,95,f\n"));
        let (at, size) = g.slots_at.unwrap();
        assert_eq!(size, 7);
        assert_eq!(at as usize + 2 * size, g.base as usize + g.blob_len);
        let s1 = vec![SpriteData {
            frames: vec![vec![0; 6]; 2],
            width_bytes: 2,
            height: 1,
        }];
        p.family = Family::Call;
        p.mode = 1;
        p.sprites = &s1;
        let g = program(&p).unwrap();
        assert!(g.text.contains("FOR f=0 TO 1: CALL b,0\n"));
        assert!(g.text.contains("CALL b,0,120,88,f,0\n"));
        p.start = 65270;
        assert!(program(&p).is_err());
    }

    /// Le code correspond à sjasmplus (`PATH`).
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
        let dir = std::env::temp_dir().join(format!("sb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("b.asm"),
            format!(
                "        OUTPUT \"b.bin\"\n        ORG 0x8000\n{SB_STUB}{}{}{}sb_table:\n",
                crate::asm::ZX_DRAW_MASKED,
                crate::asm::SAM_DRAW_MASKED,
                crate::asm::SAM_MODE2_DRAW
            ),
        )
        .unwrap();
        let r = std::process::Command::new("sjasmplus")
            .args(["--nologo", "--sym=b.sym", "b.asm"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stdout));
        assert_eq!(std::fs::read(dir.join("b.bin")).unwrap(), SB_CODE.to_vec());
        let sym = std::fs::read_to_string(dir.join("b.sym")).unwrap();
        assert!(sym.contains(&format!("sb_slots: EQU 0x0000{:04X}", 0x8000 + SB_SLOTS_AT)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
