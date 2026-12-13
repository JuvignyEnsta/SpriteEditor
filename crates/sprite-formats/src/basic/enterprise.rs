//! Enterprise 64/128 : programmes IS-BASIC (famille A : paramètres par
//! `POKE`, appel par `USR`) pour les modes PIXEL et LPIXEL de Nick.
//!
//! L'IS-BASIC (cartouche « BASIC Interpreter v2.1 ») range le code machine
//! dans la zone réservée par `ALLOCATE` (page 0 du Z80, au plus 11 000
//! octets constatés) : `CODE B=HEX$("00")` donne l'adresse du premier
//! octet, et `USR(adresse,HL)` appelle une routine et rend HL. L'adresse de
//! la zone dépend de la configuration d'EXOS : le bloc est assemblé en 0 et
//! **relogé par le programme** (mots listés dans [`EB_RELOC`], plus la table
//! et l'en-tête des tampons), comme le chargeur MSX.
//!
//! `GRAPHICS HIRES n` ouvre le canal 101 en mode PIXEL (lignes de 80
//! octets), `GRAPHICS LORES n` en LPIXEL (40 octets), n = 2, 4, 16 ou 256
//! couleurs : page de 20 rangées de 9 lignes (180 lignes) au-dessus d'une
//! fenêtre de texte, en mémoire vidéo **linéaire** dont EXOS choisit
//! l'adresse. Le préambule la relève par la fonction spéciale 11 d'EXOS
//! (`@@SIZE` : B = octets par ligne, C = rangées ; `@@ADDR` : DE = **fin**
//! de la page, constaté dans MAME), puis met les segments vidéo voulus en
//! pages 1 et 2, interruptions masquées, pour dessiner avec la routine
//! `ep_draw_masked` de `ep-asm`. `SET PALETTE` remplit la palette de la LPT
//! (2, 4 et 16 couleurs), `SET BIAS c` le FIXBIAS c / 8 (couleurs 8 à 15).
//!
//! - `Z=USR(B+6,101)` relève la page (après `GRAPHICS`) ;
//! - `Z=USR(B,0)` affiche : `POKE B+9,sprite : POKE B+10,x MOD 256 : POKE
//!   B+11,INT(x/256) : POKE B+12,y : POKE B+13,frame : POKE B+14,tampon`
//!   (tampon 255 : sans sauvegarde du fond) ; rend 0, ou 1 si le sprite
//!   n'est pas dessiné (hors page, hors table, page non relevée) ;
//! - `Z=USR(B+3,0)` restaure le fond du tampon `B+14` et le libère.
//!
//! x en pixels (ramené à l'octet : 8, 4, 2 ou 1 pixel selon les couleurs),
//! y en lignes depuis le haut de la page. Le programme est un texte à
//! saisir ; numéros de ligne de 1 à 9 999. Référence : `[ep-basic]` dans
//! `docs/hardware/verification.md` ; vérification dans MAME
//! (`sprite-verify ep-basic`).

use super::{DataFormat, Program};
use crate::error::FormatError;
use sprite_i18n::{t, tr};

/// Source sjasmplus du préambule, suivie de [`crate::asm::EP_DRAW_MASKED`]
/// et de l'étiquette `eb_table`.
pub const EB_STUB: &str = r#"; eb : sprites de l'Enterprise depuis l'IS-BASIC (USR), Z80, sjasmplus.
;   Bloc dans la zone d'ALLOCATE (page 0), assemblé en 0 et relogé par le
;   BASIC (mots listés à l'export).
;   Z=USR(B,0)   : affiche ; paramètres POKE B+9 sprite, B+10/B+11 x en
;                  pixels (poids faible, poids fort), B+12 y (ligne de la
;                  page), B+13 frame, B+14 tampon de fond (255 : sans) ;
;                  rend 0 si affiché, 1 sinon (hors page, hors table, page
;                  inconnue).
;   Z=USR(B+3,0) : restaure le fond du tampon B+14 et le libère.
;   Z=USR(B+6,c) : relève la page vidéo du canal c (EXOS 11, @@SIZE puis
;                  @@ADDR) ; rend son adresse Nick, ou 0 (canal refusé, ou
;                  lignes d'une autre longueur que celle du mode exporté).
;   Pendant l'affichage, interruptions masquées et segments vidéo en pages
;   1 et 2 (ports &B1, &B2, relus puis rétablis).
;   Table (eb_table) : nombre de sprites, décalage (log2 des pixels par
;   octet : 3, 2, 1, 0 pour 8, 4, 2, 1 pixels), octets par ligne, 0, puis
;   8 octets par sprite : adresse des données, taille d'une frame, frames,
;   largeur en octets, hauteur, 0.
eb_entry:
        jp eb_draw              ; B
        jp eb_rest              ; B+3
        jp eb_init              ; B+6
eb_par: db 0,0,0,0,0,255        ; B+9 sprite, x (faible, fort), y, frame, tampon
eb_slots:                       ; B+15 : adresse des tampons (relogée)
        dw 0
eb_slotsize:                    ; B+17
        dw 0
eb_nslots:                      ; B+19
        db 0
eb_vbase: dw 0                  ; adresse Nick de la page (0 : inconnue)
eb_lines: db 0                  ; lignes de la page
eb_chan: db 0
eb_data: dw 0
eb_addr: dw 0                   ; adresse Nick du coin supérieur gauche
eb_w:   db 0
eb_h:   db 0
eb_p1:  db 0
eb_p2:  db 0
eb_ie:  db 0

; eb_init : HL = canal vidéo -> HL = adresse Nick de la page, 0 si refus.
eb_init:
        push ix
        push iy
        ld a, l
        ld (eb_chan), a
        ld hl, 0
        ld (eb_vbase), hl
        ld b, 2                 ; @@SIZE : B = octets par ligne, C = rangées
        rst 0x30
        db 11
        or a
        jp nz, .non
        ld a, (eb_table+2)
        cp b
        jp nz, .non
        ld a, c                 ; lignes = 9 × rangées
        add a, a
        add a, a
        add a, a
        add a, c
        ld (eb_lines), a
        ld a, (eb_chan)
        ld b, 3                 ; @@ADDR : DE = fin de la page
        rst 0x30
        db 11
        or a
        jp nz, .non
        ld a, (eb_lines)        ; DE -= lignes × octets par ligne
        ld b, a
        ld a, (eb_table+2)
        ld c, a
        ex de, hl
.taille:
        ld a, l
        sub c
        ld l, a
        jr nc, .ret0
        dec h
.ret0:  djnz .taille
        ld (eb_vbase), hl
        jr .fin
.non:   ld hl, 0
.fin:   pop iy
        pop ix
        ret

; eb_draw : affiche (et sauve le fond si B+14 < nombre de tampons).
eb_draw:
        push ix
        call eb_find
        jr c, .refus
        ld a, (eb_par+5)
        call eb_slot
        jr c, .trace
        ld (hl), 1              ; fiche : indicateur, adresse Nick, l, h
        inc hl
        ld de, (eb_addr)
        ld (hl), e
        inc hl
        ld (hl), d
        inc hl
        ld a, (eb_w)
        ld (hl), a
        inc hl
        ld a, (eb_h)
        ld (hl), a
        inc hl
        ex de, hl               ; DE = octets de la fiche
        call eb_map             ; HL = écran
        call eb_save
        call eb_unmap
.trace: call eb_map
        ld ix, (eb_data)
        ld a, (eb_h)
        ld b, a
        ld a, (eb_w)
        ld c, a
        ld a, (eb_table+2)
        ld e, a
        ld d, 0
        call ep_draw_masked
        call eb_unmap
        ld hl, 0
        pop ix
        ret
.refus: ld hl, 1
        pop ix
        ret

; eb_rest : remet le fond du tampon B+14 et le libère.
eb_rest:
        ld a, (eb_par+5)
        call eb_slot
        jr c, .fin
        ld a, (hl)
        or a
        jr z, .fin
        ld (hl), 0
        inc hl
        ld e, (hl)
        inc hl
        ld d, (hl)
        inc hl
        ld (eb_addr), de
        ld a, (hl)
        ld (eb_w), a
        inc hl
        ld a, (hl)
        ld (eb_h), a
        inc hl
        push hl
        call eb_map             ; HL = écran
        pop de                  ; DE = octets de la fiche
        call eb_load
        call eb_unmap
.fin:   ld hl, 0
        ret

; eb_find : sprite, frame, position -> eb_data, eb_addr, eb_w, eb_h ;
;   retenue si refus.
eb_find:
        ld hl, (eb_vbase)
        ld a, h
        or l
        jp z, .non
        ld hl, eb_table
        ld a, (eb_par)
        cp (hl)
        jp nc, .non
        ld e, a
        ld d, 0
        ex de, hl
        add hl, hl
        add hl, hl
        add hl, hl
        ld de, eb_table+4
        add hl, de              ; entrée du sprite
        ld e, (hl)
        inc hl
        ld d, (hl)              ; DE = frame 0
        inc hl
        ld c, (hl)
        inc hl
        ld b, (hl)              ; BC = taille d'une frame
        inc hl
        ld a, (eb_par+4)
        cp (hl)
        jp nc, .non
        inc hl
        ex de, hl
.fm:    or a
        jr z, .f1
        add hl, bc
        dec a
        jr .fm
.f1:    ld (eb_data), hl
        ex de, hl
        ld a, (hl)
        ld (eb_w), a
        inc hl
        ld a, (hl)
        ld (eb_h), a
        ld hl, (eb_par+1)       ; colonne = x >> décalage
        ld a, (eb_table+1)
        or a
        jr z, .col
        ld b, a
.sh:    srl h
        rr l
        djnz .sh
.col:   ld a, h
        or a
        jp nz, .non
        ld a, (eb_w)
        add a, l
        jp c, .non
        ld c, a
        ld a, (eb_table+2)
        cp c
        jp c, .non              ; colonne + largeur > octets par ligne
        ld a, (eb_par+3)        ; y + hauteur <= lignes
        ld c, a
        ld a, (eb_h)
        add a, c
        jp c, .non
        ld b, a
        ld a, (eb_lines)
        cp b
        jp c, .non
        ld b, 0                 ; adresse = vbase + y × octets + colonne
        ld h, b
        ld a, l
        ld (eb_addr), a         ; colonne (temporaire)
        ld l, b
        ld a, (eb_table+2)
        ld e, a
        ld d, b
        ld b, c                 ; B = y
        inc b
.my:    dec b
        jr z, .my1
        add hl, de
        jr .my
.my1:   ld a, (eb_addr)
        ld e, a
        add hl, de
        ld de, (eb_vbase)
        add hl, de
        ld (eb_addr), hl
        or a
        ret
.non:   scf
        ret

; eb_slot : A = n° de tampon -> HL = fiche ; retenue si n° >= nombre.
eb_slot:
        ld hl, eb_nslots
        cp (hl)
        jp nc, .non
        ld hl, (eb_slots)
        ld de, (eb_slotsize)
.m:     or a
        ret z
        add hl, de
        dec a
        jr .m
.non:   scf
        ret

; eb_map : masque les interruptions, met les segments vidéo de eb_addr en
;   pages 1 et 2 -> HL = adresse Z80 de eb_addr. Conserve DE.
eb_map:
        ld a, i                 ; P/V = IFF2
        jp pe, .ie
        ld a, i                 ; Z80 NMOS : P/V lu à 0 si une interruption
                                ; est acceptée pendant ld a,i ; on relit
.ie:    di
        ld a, 0
        jp po, .m0
        inc a
.m0:    ld (eb_ie), a
        in a, (0xB1)
        ld (eb_p1), a
        in a, (0xB2)
        ld (eb_p2), a
        ld hl, (eb_addr)
        ld a, h
        rlca
        rlca
        and 3
        add a, 0xFC
        out (0xB1), a
        inc a
        out (0xB2), a
        ld a, h
        and 0x3F
        or 0x40
        ld h, a
        ret

; eb_unmap : rétablit les pages 1 et 2 et les interruptions.
eb_unmap:
        ld a, (eb_p1)
        out (0xB1), a
        ld a, (eb_p2)
        out (0xB2), a
        ld a, (eb_ie)
        or a
        ret z
        ei
        ret

; eb_save : écran (HL) -> fiche (DE), eb_h lignes de eb_w octets.
eb_save:
        ld a, (eb_h)
.l:     push af
        push hl
        ld a, (eb_w)
        ld c, a
        ld b, 0
        ldir
        pop hl
        call eb_next
        pop af
        dec a
        jr nz, .l
        ret

; eb_load : fiche (DE) -> écran (HL).
eb_load:
        ld a, (eb_h)
.l:     push af
        push hl
        ex de, hl
        ld a, (eb_w)
        ld c, a
        ld b, 0
        ldir
        ex de, hl
        pop hl
        call eb_next
        pop af
        dec a
        jr nz, .l
        ret

; eb_next : HL += octets par ligne. Conserve DE.
eb_next:
        push de
        ld a, (eb_table+2)
        ld e, a
        ld d, 0
        add hl, de
        pop de
        ret
"#;

/// Préambule et routines assemblés en 0 (mots de [`EB_RELOC`] à reloger).
pub const EB_CODE: [u8; 620] = [
    0xC3, 0x6F, 0x00, 0xC3, 0xC4, 0x00, 0xC3, 0x21, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0xDD, 0xE5, 0xFD, 0xE5, 0x7D, 0x32, 0x17, 0x00, 0x21, 0x00, 0x00, 0x22, 0x14, 0x00, 0x06,
    0x02, 0xF7, 0x0B, 0xB7, 0xC2, 0x67, 0x00, 0x3A, 0x6E, 0x02, 0xB8, 0xC2, 0x67, 0x00, 0x79, 0x87,
    0x87, 0x87, 0x81, 0x32, 0x16, 0x00, 0x3A, 0x17, 0x00, 0x06, 0x03, 0xF7, 0x0B, 0xB7, 0xC2, 0x67,
    0x00, 0x3A, 0x16, 0x00, 0x47, 0x3A, 0x6E, 0x02, 0x4F, 0xEB, 0x7D, 0x91, 0x6F, 0x30, 0x01, 0x25,
    0x10, 0xF8, 0x22, 0x14, 0x00, 0x18, 0x03, 0x21, 0x00, 0x00, 0xFD, 0xE1, 0xDD, 0xE1, 0xC9, 0xDD,
    0xE5, 0xCD, 0xF4, 0x00, 0x38, 0x48, 0x3A, 0x0E, 0x00, 0xCD, 0x93, 0x01, 0x38, 0x1F, 0x36, 0x01,
    0x23, 0xED, 0x5B, 0x1A, 0x00, 0x73, 0x23, 0x72, 0x23, 0x3A, 0x1C, 0x00, 0x77, 0x23, 0x3A, 0x1D,
    0x00, 0x77, 0x23, 0xEB, 0xCD, 0xA9, 0x01, 0xCD, 0xEB, 0x01, 0xCD, 0xDA, 0x01, 0xCD, 0xA9, 0x01,
    0xDD, 0x2A, 0x18, 0x00, 0x3A, 0x1D, 0x00, 0x47, 0x3A, 0x1C, 0x00, 0x4F, 0x3A, 0x6E, 0x02, 0x5F,
    0x16, 0x00, 0xCD, 0x23, 0x02, 0xCD, 0xDA, 0x01, 0x21, 0x00, 0x00, 0xDD, 0xE1, 0xC9, 0x21, 0x01,
    0x00, 0xDD, 0xE1, 0xC9, 0x3A, 0x0E, 0x00, 0xCD, 0x93, 0x01, 0x38, 0x24, 0x7E, 0xB7, 0x28, 0x20,
    0x36, 0x00, 0x23, 0x5E, 0x23, 0x56, 0x23, 0xED, 0x53, 0x1A, 0x00, 0x7E, 0x32, 0x1C, 0x00, 0x23,
    0x7E, 0x32, 0x1D, 0x00, 0x23, 0xE5, 0xCD, 0xA9, 0x01, 0xD1, 0xCD, 0x01, 0x02, 0xCD, 0xDA, 0x01,
    0x21, 0x00, 0x00, 0xC9, 0x2A, 0x14, 0x00, 0x7C, 0xB5, 0xCA, 0x91, 0x01, 0x21, 0x6C, 0x02, 0x3A,
    0x09, 0x00, 0xBE, 0xD2, 0x91, 0x01, 0x5F, 0x16, 0x00, 0xEB, 0x29, 0x29, 0x29, 0x11, 0x70, 0x02,
    0x19, 0x5E, 0x23, 0x56, 0x23, 0x4E, 0x23, 0x46, 0x23, 0x3A, 0x0D, 0x00, 0xBE, 0xD2, 0x91, 0x01,
    0x23, 0xEB, 0xB7, 0x28, 0x04, 0x09, 0x3D, 0x18, 0xF9, 0x22, 0x18, 0x00, 0xEB, 0x7E, 0x32, 0x1C,
    0x00, 0x23, 0x7E, 0x32, 0x1D, 0x00, 0x2A, 0x0A, 0x00, 0x3A, 0x6D, 0x02, 0xB7, 0x28, 0x07, 0x47,
    0xCB, 0x3C, 0xCB, 0x1D, 0x10, 0xFA, 0x7C, 0xB7, 0xC2, 0x91, 0x01, 0x3A, 0x1C, 0x00, 0x85, 0xDA,
    0x91, 0x01, 0x4F, 0x3A, 0x6E, 0x02, 0xB9, 0xDA, 0x91, 0x01, 0x3A, 0x0C, 0x00, 0x4F, 0x3A, 0x1D,
    0x00, 0x81, 0xDA, 0x91, 0x01, 0x47, 0x3A, 0x16, 0x00, 0xB8, 0xDA, 0x91, 0x01, 0x06, 0x00, 0x60,
    0x7D, 0x32, 0x1A, 0x00, 0x68, 0x3A, 0x6E, 0x02, 0x5F, 0x50, 0x41, 0x04, 0x05, 0x28, 0x03, 0x19,
    0x18, 0xFA, 0x3A, 0x1A, 0x00, 0x5F, 0x19, 0xED, 0x5B, 0x14, 0x00, 0x19, 0x22, 0x1A, 0x00, 0xB7,
    0xC9, 0x37, 0xC9, 0x21, 0x13, 0x00, 0xBE, 0xD2, 0xA7, 0x01, 0x2A, 0x0F, 0x00, 0xED, 0x5B, 0x11,
    0x00, 0xB7, 0xC8, 0x19, 0x3D, 0x18, 0xFA, 0x37, 0xC9, 0xED, 0x57, 0xEA, 0xB0, 0x01, 0xED, 0x57,
    0xF3, 0x3E, 0x00, 0xE2, 0xB7, 0x01, 0x3C, 0x32, 0x20, 0x00, 0xDB, 0xB1, 0x32, 0x1E, 0x00, 0xDB,
    0xB2, 0x32, 0x1F, 0x00, 0x2A, 0x1A, 0x00, 0x7C, 0x07, 0x07, 0xE6, 0x03, 0xC6, 0xFC, 0xD3, 0xB1,
    0x3C, 0xD3, 0xB2, 0x7C, 0xE6, 0x3F, 0xF6, 0x40, 0x67, 0xC9, 0x3A, 0x1E, 0x00, 0xD3, 0xB1, 0x3A,
    0x1F, 0x00, 0xD3, 0xB2, 0x3A, 0x20, 0x00, 0xB7, 0xC8, 0xFB, 0xC9, 0x3A, 0x1D, 0x00, 0xF5, 0xE5,
    0x3A, 0x1C, 0x00, 0x4F, 0x06, 0x00, 0xED, 0xB0, 0xE1, 0xCD, 0x19, 0x02, 0xF1, 0x3D, 0x20, 0xEE,
    0xC9, 0x3A, 0x1D, 0x00, 0xF5, 0xE5, 0xEB, 0x3A, 0x1C, 0x00, 0x4F, 0x06, 0x00, 0xED, 0xB0, 0xEB,
    0xE1, 0xCD, 0x19, 0x02, 0xF1, 0x3D, 0x20, 0xEC, 0xC9, 0xD5, 0x3A, 0x6E, 0x02, 0x5F, 0x16, 0x00,
    0x19, 0xD1, 0xC9, 0xC5, 0xE5, 0x41, 0x7E, 0xDD, 0xA6, 0x00, 0xDD, 0xB6, 0x01, 0x77, 0x23, 0xDD,
    0x23, 0xDD, 0x23, 0x10, 0xF1, 0xE1, 0x19, 0xC1, 0x10, 0xE9, 0xC9, 0xC5, 0x26, 0x00, 0x6A, 0x29,
    0x29, 0x29, 0x29, 0x44, 0x4D, 0x29, 0x29, 0x09, 0x7D, 0x83, 0x6F, 0x30, 0x01, 0x24, 0x7C, 0xC6,
    0x40, 0x67, 0xC1, 0xC9, 0xC5, 0x26, 0x00, 0x6A, 0x29, 0x29, 0x29, 0x44, 0x4D, 0x29, 0x29, 0x09,
    0x7D, 0x83, 0x6F, 0x30, 0x01, 0x24, 0x7C, 0xC6, 0x40, 0x67, 0xC1, 0xC9,
];

/// Positions, dans [`EB_CODE`], des mots (poids faible d'abord) à augmenter
/// de l'adresse du bloc.
pub const EB_RELOC: [usize; 86] = [
    1, 4, 7, 39, 45, 53, 56, 60, 68, 71, 79, 82, 86, 99, 114, 119, 122, 131, 138, 143, 149, 152,
    155, 158, 162, 165, 169, 173, 179, 182, 197, 200, 217, 221, 226, 231, 235, 238, 245, 250, 253,
    256, 260, 270, 282, 286, 298, 303, 308, 311, 314, 329, 332, 336, 340, 344, 347, 351, 355, 359,
    363, 370, 374, 387, 393, 397, 404, 408, 411, 415, 428, 436, 440, 445, 450, 453, 475, 480, 485,
    492, 497, 506, 514, 520, 530, 539,
];

/// Position, dans [`EB_CODE`], de l'en-tête des tampons de fond écrit à
/// l'export : adresse des tampons (mot relogé), taille d'une fiche (mot),
/// nombre (octet).
pub const EB_SLOTS_AT: usize = 15;

/// Taille maximale du bloc : `ALLOCATE 11000` accepté, `ALLOCATE 12000`
/// refusé (« Insufficient ALLOCATE space ») dans MAME.
pub const MAX_BLOCK: usize = 11_000;

/// Plus grand numéro de ligne de l'IS-BASIC (10 000 refusé).
pub const MAX_LINE: u32 = 9_999;

/// Lignes de la page graphique de `GRAPHICS` (20 rangées de 9 lignes).
pub const PAGE_LINES: u32 = 180;

/// Canal vidéo ouvert par `GRAPHICS`.
pub const CHANNEL: u8 = 101;

/// Longueur maximale d'une ligne générée (113 caractères acceptés).
pub const MAX_LINE_LEN: usize = 100;

/// Mode graphique de l'IS-BASIC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphicsMode {
    /// `HIRES` (PIXEL, 80 octets par ligne) ou `LORES` (LPIXEL, 40).
    pub hires: bool,
    /// Pixels par octet (8, 4, 2, 1 pour 2, 4, 16, 256 couleurs).
    pub pixels_per_byte: u32,
}

impl GraphicsMode {
    /// Octets par ligne de la page.
    pub fn bytes_per_line(self) -> u32 {
        if self.hires { 80 } else { 40 }
    }

    /// Couleurs du mode.
    pub fn colours(self) -> u32 {
        match self.pixels_per_byte {
            8 => 2,
            4 => 4,
            2 => 16,
            _ => 256,
        }
    }

    /// Décalage de x (log2 des pixels par octet).
    pub fn shift(self) -> u8 {
        self.pixels_per_byte.trailing_zeros() as u8
    }

    /// Largeur de la page en pixels.
    pub fn width(self) -> u32 {
        self.bytes_per_line() * self.pixels_per_byte
    }

    /// Instruction `GRAPHICS` du mode.
    pub fn statement(self) -> String {
        format!(
            "GRAPHICS {} {}",
            if self.hires { "HIRES" } else { "LORES" },
            self.colours()
        )
    }
}

/// Données d'un sprite : frames `ep-linear` (masque, donnée par octet).
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Frames.
    pub frames: Vec<Vec<u8>>,
    /// Largeur en octets.
    pub width_bytes: u8,
    /// Hauteur en lignes.
    pub height: u8,
}

/// Taille d'une fiche de tampon de fond : indicateur, adresse Nick (mot),
/// largeur, hauteur, puis les octets recouverts.
pub fn slot_size(sprites: &[SpriteData]) -> usize {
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
    5 + w * h
}

/// Bloc assemblé pour l'adresse 0 (avec `slots` tampons mis à zéro en fin
/// de bloc) et positions des mots à reloger.
///
/// # Erreurs
/// Aucun sprite ou plus de 255, aucune frame ou plus de 255, sprite plus
/// grand que la page, frame de taille incohérente, bloc de plus de
/// [`MAX_BLOCK`] octets.
pub fn blob(
    mode: GraphicsMode,
    sprites: &[SpriteData],
    slots: u8,
) -> Result<(Vec<u8>, Vec<usize>), FormatError> {
    if sprites.is_empty() || sprites.len() > 255 {
        return Err(FormatError::Unsupported(tr!(
            "{} sprite(s) : 1 à 255 par programme",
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
        if s.width_bytes == 0
            || u32::from(s.width_bytes) > mode.bytes_per_line()
            || s.height == 0
            || u32::from(s.height) > PAGE_LINES
        {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} : {} octet(s) × {} ligne(s), plus grand que la page de GRAPHICS ({} × {PAGE_LINES})",
                s.width_bytes,
                s.height,
                mode.bytes_per_line()
            )));
        }
        let size = 2 * usize::from(s.width_bytes) * usize::from(s.height);
        if s.frames.iter().any(|f| f.len() != size) {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} : frame de taille différente de {size} octets"
            )));
        }
    }
    let mut out = EB_CODE.to_vec();
    let mut reloc = EB_RELOC.to_vec();
    out.extend([
        sprites.len() as u8,
        mode.shift(),
        mode.bytes_per_line() as u8,
        0,
    ]);
    let mut data_at = out.len() + 8 * sprites.len();
    for s in sprites {
        let frame_len = s.frames[0].len();
        reloc.push(out.len());
        out.extend((data_at as u16).to_le_bytes());
        out.extend((frame_len as u16).to_le_bytes());
        out.extend([s.frames.len() as u8, s.width_bytes, s.height, 0]);
        data_at += frame_len * s.frames.len();
    }
    for f in sprites.iter().flat_map(|s| &s.frames) {
        out.extend_from_slice(f);
    }
    if slots > 0 {
        let size = slot_size(sprites);
        let at = out.len() as u16;
        out[EB_SLOTS_AT..EB_SLOTS_AT + 2].copy_from_slice(&at.to_le_bytes());
        out[EB_SLOTS_AT + 2..EB_SLOTS_AT + 4].copy_from_slice(&(size as u16).to_le_bytes());
        out[EB_SLOTS_AT + 4] = slots;
        reloc.push(EB_SLOTS_AT);
        out.resize(out.len() + usize::from(slots) * size, 0);
    }
    if out.len() > MAX_BLOCK {
        return Err(FormatError::Unsupported(tr!(
            "bloc de {} octets : la zone d'ALLOCATE de l'IS-BASIC en admet {MAX_BLOCK} (réduire frames, sprites ou tampons)",
            out.len()
        )));
    }
    Ok((out, reloc))
}

/// Exemple : premier sprite animé au centre de la page.
#[derive(Debug, Clone, Copy)]
pub struct Example {
    /// Largeur en pixels.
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
    /// Mode graphique.
    pub mode: GraphicsMode,
    /// Octets de couleur Nick COL0–COL7 (`SET PALETTE` ; ignoré en 256
    /// couleurs).
    pub palette: [u8; 8],
    /// FIXBIAS 0–31 (16 couleurs ; écrit `SET BIAS 8 × FIXBIAS`).
    pub fixbias: Option<u8>,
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
    /// Taille du bloc (tampons compris, valeur d'`ALLOCATE`).
    pub blob_len: usize,
    /// Mots relogés.
    pub relocations: usize,
    /// Tampons de fond : position dans le bloc et taille d'une fiche.
    pub slots_at: Option<(usize, usize)>,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
}

/// Octets libres de l'IS-BASIC 2.1 sur l'Enterprise 64 (EXOS 2.0, 64 Ko) :
/// `PRINT FREE` juste après le démarrage, sans programme (MAME 0.264,
/// pilote `ep64` ; l'écran annonce « 65536 bytes in system, 50602 bytes
/// unused »).
pub const EP64_FREE: usize = 44_285;

/// `FREE` minimal avant `GRAPHICS` sur l'Enterprise 64 : la page graphique
/// (HIRES comme LORES, toutes couleurs) demande un segment libre entier.
/// Mesuré dans MAME : `GRAPHICS` réussit avec `FREE` = 16 393 avant
/// l'instruction et échoue (« Insufficient memory ») avec 16 363 (HIRES 4,
/// HIRES 256) ou 16 333 (LORES 4).
pub const EP64_GRAPHICS_MIN: usize = 16_393;

/// Majoration de la place prise par le programme tapé, au-delà de son texte
/// et du bloc d'`ALLOCATE` (tokenisation, variables, chaînes du chargeur).
///
/// Mesures de `sprite-verify ep-basic-ep64` (MAME 0.264, pilote `ep64`,
/// 2026-12-13) : la place réellement prise, `EP64_FREE − FREE − texte −
/// bloc` avec `FREE` relevé juste avant `GRAPHICS`, a valu +544 (3 246
/// caractères, 70 lignes), +344 (9 452 caractères), −16 (19 292 caractères,
/// HIRES 4), −40 (19 948 caractères, LORES 4) et −155 (14 928 caractères,
/// `DATA` décimales) : la tokenisation compense à peu près les en-têtes de
/// ligne et les variables. 600 majore tous ces points ; l'estimation de
/// [`ep64_estimate`] reste donc inférieure ou égale au `FREE` mesuré.
pub const EP64_OVERHEAD: usize = 600;

/// Estimation de `FREE` juste avant `GRAPHICS` sur l'Enterprise 64 pour un
/// programme de `text_len` caractères et un bloc de `blob_len` octets :
/// [`EP64_FREE`] − texte − bloc − [`EP64_OVERHEAD`] (valeur négative : le
/// programme ne tient même pas). Le programme tient si le résultat atteint
/// [`EP64_GRAPHICS_MIN`].
pub fn ep64_estimate(text_len: usize, blob_len: usize) -> i64 {
    EP64_FREE as i64 - (text_len + blob_len + EP64_OVERHEAD) as i64
}

/// Boucles `FOR` vides par seconde de l'IS-BASIC (6 000 tours en 15 s
/// d'après `TIME$`, à la seconde près, dans MAME).
pub const LOOPS_PER_SECOND: f32 = 400.0;

/// Programme complet.
///
/// # Erreurs
/// Bloc refusé par [`blob`], ligne trop longue, numéros de ligne au-delà de
/// [`MAX_LINE`].
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let (full, reloc) = blob(p.mode, p.sprites, p.slots)?;
    let size = slot_size(p.sprites);
    let loaded = full.len() - usize::from(p.slots) * size;
    let slots_at = (p.slots > 0).then_some((loaded, size));
    let bytes = &full[..loaded];
    let hex = text(p, bytes, full.len(), slots_at, &reloc, DataFormat::Hex)?;
    let dec = text(p, bytes, full.len(), slots_at, &reloc, DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.0.len() <= dec.0.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let ((text, example_line), other_len) = match chosen {
        DataFormat::Hex => (hex, dec.0.len()),
        DataFormat::Decimal => (dec, hex.0.len()),
    };
    Ok(Generated {
        text,
        data: chosen,
        other_len,
        blob_len: full.len(),
        relocations: reloc.len(),
        slots_at,
        example_line,
    })
}

/// Ajoute une ligne par instruction de `stmts` (séparées par `:`) :
/// l'IS-BASIC refuse le séparateur après certaines instructions (`READ`,
/// `RESTORE` : « Not understood », constaté dans MAME), le programme n'en
/// emploie donc aucun hors `REM` et `DATA`. Rend le numéro de la première.
fn stmts(prog: &mut Program, line: &str) -> u32 {
    // Coupe aux « : » hors parenthèses (tranches D$(I:I)) et hors chaînes.
    let (mut depth, mut quoted, mut start) = (0i32, false, 0usize);
    let mut parts = Vec::new();
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            ':' if !quoted && depth == 0 => {
                parts.push(&line[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&line[start..]);
    let first = prog.next_number();
    for part in parts {
        prog.line(part);
    }
    first
}

/// Lignes qui ouvrent la page graphique et relèvent son adresse.
fn open_page(p: &Params<'_>) -> Vec<String> {
    let mut lines = vec![p.mode.statement()];
    if p.mode.colours() < 256 {
        let pal: Vec<String> = p.palette.iter().map(u8::to_string).collect();
        lines.push(format!("SET PALETTE {}", pal.join(",")));
    }
    if let Some(bias) = p.fixbias {
        // SET BIAS prend une couleur (0-255) : FIXBIAS = couleur / 8
        // (SET BIAS 9 donne FIXBIAS 1, constaté dans MAME) ; on passe donc
        // la première couleur du bloc des couleurs 8 à 15.
        lines.push(format!("SET BIAS {}", u32::from(bias) * 8));
    }
    lines.push(format!("Z=USR(B+6,{CHANNEL})"));
    lines
}

fn text(
    p: &Params<'_>,
    bytes: &[u8],
    full_len: usize,
    slots_at: Option<(usize, usize)>,
    reloc: &[usize],
    format: DataFormat,
) -> Result<(String, Option<u32>), FormatError> {
    let mut prog = Program::new(p.start, p.step);
    let title: String = super::ascii_text(p.title)
        .to_uppercase()
        .chars()
        .take(60)
        .collect();
    prog.line(format!("REM {title}"));
    prog.line(
        t("REM Z=USR(B,0) : POKE B+9,SPRITE:POKE B+10,MOD(X,256):POKE B+11,INT(X/256)")
            .to_uppercase(),
    );
    prog.line(
        t("REM POKE B+12,Y:POKE B+13,FRAME:POKE B+14,TAMPON (255 : SANS FOND)").to_uppercase(),
    );
    if slots_at.is_some() {
        prog.line(t("REM FOND : POKE B+14,TAMPON:Z=USR(B+3,0) LE RESTAURE").to_uppercase());
    }
    prog.line(
        tr!(
            "REM X 0-{} (PAR {}), Y 0-{} ; BLOC DE {full_len} OCTETS",
            p.mode.width() - 1,
            p.mode.pixels_per_byte,
            PAGE_LINES - 1
        )
        .to_uppercase(),
    );
    prog.line(format!("ALLOCATE {full_len}"));
    prog.line("CODE B=HEX$(\"00\")");
    // RESTORE n doit rester seul sur sa ligne (« Not understood » sinon).
    let restore_at = prog.line(String::new());
    stmts(&mut prog, "A=B:READ N");
    prog.line("FOR L=1 TO N");
    match format {
        // Chaîne découpée par D$(I:I) ; ORD donne le code du caractère.
        DataFormat::Hex => {
            stmts(&mut prog, "READ D$,C:S=0");
            prog.line("FOR I=1 TO LEN(D$) STEP 2");
            stmts(&mut prog, "H=ORD(D$(I:I))-48:G=ORD(D$(I+1:I+1))-48");
            stmts(&mut prog, "H=H-7*INT(H/16):G=G-7*INT(G/16):V=16*H+G");
            stmts(&mut prog, "POKE A,V:A=A+1:S=S+V");
            prog.line("NEXT I");
        }
        DataFormat::Decimal => {
            stmts(&mut prog, "READ K:S=0");
            prog.line("FOR I=1 TO K");
            stmts(&mut prog, "READ V:POKE A,V:A=A+1:S=S+V");
            prog.line("NEXT I");
            prog.line("READ C");
        }
    }
    let check_at = prog.line(String::new());
    prog.line("IF S<>C THEN STOP");
    prog.line("NEXT L");
    prog.line("READ R");
    prog.line("FOR I=1 TO R");
    stmts(&mut prog, "READ O:W=PEEK(B+O)+256*PEEK(B+O+1)+B");
    prog.line("IF W>65535 THEN W=W-65536");
    stmts(&mut prog, "POKE B+O,MOD(W,256):POKE B+O+1,INT(W/256)");
    prog.line("NEXT I");
    if let Some((at, size)) = slots_at {
        prog.line(format!("FOR I=0 TO {}", p.slots - 1));
        prog.line(format!("POKE B+{at}+I*{size},0"));
        prog.line("NEXT I");
    }
    for l in open_page(p) {
        prog.line(l);
    }
    prog.line(format!(
        "IF Z=0 THEN PRINT \"{}\"",
        super::basic_ascii(t("PAGE GRAPHIQUE INCONNUE")).to_uppercase()
    ));
    prog.line("IF Z=0 THEN STOP");
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let delay = (LOOPS_PER_SECOND / ex.fps.max(0.5)).round().max(1.0) as u32;
        let last = ex.frames.saturating_sub(1);
        let unit = p.mode.pixels_per_byte;
        let x = p.mode.width().saturating_sub(ex.width) / 2 / unit * unit;
        let y = PAGE_LINES.saturating_sub(ex.height) / 2;
        let first = prog.line(format!("FOR F=0 TO {last}"));
        example_line = Some(first);
        if slots_at.is_some() {
            stmts(&mut prog, "POKE B+14,0:Z=USR(B+3,0)");
        } else {
            for l in open_page(p) {
                prog.line(l);
            }
        }
        stmts(
            &mut prog,
            &format!(
                "POKE B+9,0:POKE B+10,{}:POKE B+11,{}:POKE B+12,{y}",
                x % 256,
                x / 256
            ),
        );
        stmts(
            &mut prog,
            &format!(
                "POKE B+13,F:POKE B+14,{}:Z=USR(B,0)",
                if slots_at.is_some() { 0 } else { 255 }
            ),
        );
        prog.line(format!("FOR T=1 TO {delay}"));
        prog.line("NEXT T");
        prog.line("NEXT F");
        prog.line(format!("GOTO {first}"));
    }
    prog.line("END");
    let payloads = super::data_payloads(bytes, format);
    let data_first = prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    let mut offsets = vec![reloc.len().to_string()];
    offsets.extend(reloc.iter().map(usize::to_string));
    for chunk in offsets.chunks(16) {
        prog.line(format!("DATA {}", chunk.join(",")));
    }
    if prog.last_number().unwrap_or(0) > MAX_LINE {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de {MAX_LINE} (réduire --opt ligne= ou --opt pas=, ou les frames)"
        )));
    }
    let mut text = prog.text();
    text = text.replacen(
        &format!("{restore_at} \n"),
        &format!("{restore_at} RESTORE {data_first}\n"),
        1,
    );
    text = text.replacen(
        &format!("{check_at} \n"),
        &format!(
            "{check_at} IF S<>C THEN PRINT \"{}\";L\n",
            super::basic_ascii(t("ERREUR DATA")).to_uppercase()
        ),
        1,
    );
    if let Some(l) = text.lines().find(|l| l.len() > MAX_LINE_LEN) {
        return Err(FormatError::Unsupported(tr!(
            "ligne de {} caractères (au plus {MAX_LINE_LEN}) : {l}",
            l.len()
        )));
    }
    Ok((text, example_line))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HIRES4: GraphicsMode = GraphicsMode {
        hires: true,
        pixels_per_byte: 4,
    };

    fn sprites() -> Vec<SpriteData> {
        vec![SpriteData {
            frames: vec![vec![0x0F, 0x50, 0xF0, 0x05], vec![0x00, 0x11, 0xFF, 0x00]],
            width_bytes: 2,
            height: 1,
        }]
    }

    #[test]
    fn modes() {
        assert_eq!(HIRES4.statement(), "GRAPHICS HIRES 4");
        assert_eq!(HIRES4.width(), 320);
        assert_eq!(HIRES4.shift(), 2);
        let lores256 = GraphicsMode {
            hires: false,
            pixels_per_byte: 1,
        };
        assert_eq!(lores256.statement(), "GRAPHICS LORES 256");
        assert_eq!(lores256.bytes_per_line(), 40);
    }

    #[test]
    fn blob_layout_and_relocations() {
        let (b, reloc) = blob(HIRES4, &sprites(), 0).unwrap();
        let t = EB_CODE.len();
        assert_eq!(&b[t..t + 4], &[1, 2, 80, 0]);
        let data = (t + 12) as u16;
        assert_eq!(
            &b[t + 4..t + 12],
            &[data as u8, (data >> 8) as u8, 4, 0, 2, 2, 1, 0]
        );
        assert_eq!(b.len(), t + 12 + 8);
        assert_eq!(reloc.len(), EB_RELOC.len() + 1);
        assert_eq!(*reloc.last().unwrap(), t + 4);
        assert_eq!(&b[EB_SLOTS_AT..EB_SLOTS_AT + 5], &[0; 5]);
        let (f, reloc) = blob(HIRES4, &sprites(), 2).unwrap();
        assert_eq!(f.len(), b.len() + 2 * 7);
        assert_eq!(*reloc.last().unwrap(), EB_SLOTS_AT);
        assert_eq!(
            &f[EB_SLOTS_AT..EB_SLOTS_AT + 5],
            &[b.len() as u8, (b.len() >> 8) as u8, 7, 0, 2]
        );
        assert!(blob(HIRES4, &[], 0).is_err());
        let big = vec![SpriteData {
            frames: vec![vec![0; 2 * 80 * 180]],
            width_bytes: 80,
            height: 180,
        }];
        assert!(blob(HIRES4, &big, 0).is_err());
        let tall = vec![SpriteData {
            frames: vec![vec![0; 2 * 181]],
            width_bytes: 1,
            height: 181,
        }];
        assert!(blob(HIRES4, &tall, 0).is_err());
    }

    #[test]
    fn programs() {
        let s = sprites();
        let mut p = Params {
            mode: HIRES4,
            palette: [0, 1, 2, 3, 4, 5, 6, 7],
            fixbias: None,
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
            slots: 1,
        };
        let g = program(&p).unwrap();
        assert!(g.text.starts_with("10 REM ESSAI E\n"));
        assert!(g.text.contains(&format!(" ALLOCATE {}\n", g.blob_len)));
        assert!(g.text.contains(" CODE B=HEX$(\"00\")\n"));
        assert!(g.text.contains(" GRAPHICS HIRES 4\n"));
        assert!(g.text.contains(" SET PALETTE 0,1,2,3,4,5,6,7\n"));
        assert!(!g.text.contains("SET BIAS"));
        assert!(g.text.contains(" Z=USR(B+6,101)\n"));
        assert!(g.text.contains(" POKE B+14,0\n") && g.text.contains(" Z=USR(B+3,0)\n"));
        assert!(g.text.contains(" POKE B+10,156\n") && g.text.contains(" POKE B+12,89\n"));
        assert!(g.text.contains(" RESTORE "));
        assert!(g.text.contains("FOR I=1 TO LEN(D$) STEP 2\n"));
        assert_eq!(g.text, g.text.to_uppercase());
        assert!(g.text.lines().all(|l| l.len() <= MAX_LINE_LEN));
        // Une instruction par ligne hors REM et DATA (tranches D$(I:I) admises).
        assert!(g.text.lines().all(|l| {
            let body = l.split_once(' ').map_or("", |(_, b)| b);
            body.starts_with("REM")
                || body.starts_with("DATA")
                || !body
                    .replace("(I:I)", "")
                    .replace("(I+1:I+1)", "")
                    .contains(':')
        }));
        assert!(g.text.contains(" H=ORD(D$(I:I))-48\n"));
        p.mode = GraphicsMode {
            hires: false,
            pixels_per_byte: 2,
        };
        p.fixbias = Some(3);
        p.slots = 0;
        p.data = Some(DataFormat::Decimal);
        let g = program(&p).unwrap();
        assert!(g.text.contains(" GRAPHICS LORES 16\n"));
        assert!(g.text.contains(" SET BIAS 24\n"));
        assert!(g.text.contains(" READ V\n"));
        assert!(g.slots_at.is_none());
        p.start = 9_990;
        assert!(program(&p).is_err());
    }

    /// Le binaire correspond à sjasmplus assemblé à une autre adresse, une
    /// fois relogé (garantie que [`EB_CODE`], [`EB_RELOC`] et la source ne
    /// divergent pas).
    #[test]
    fn code_matches_sjasmplus() {
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : binaire non comparé");
            return;
        }
        let dir = std::env::temp_dir().join(format!("eb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let base = 0x12C9usize;
        let src = format!(
            "        OUTPUT \"b.bin\"\n        ORG 0x{base:X}\n{EB_STUB}{}\neb_table:\n",
            crate::asm::EP_DRAW_MASKED
        );
        std::fs::write(dir.join("b.asm"), src).unwrap();
        let r = std::process::Command::new("sjasmplus")
            .args(["--nologo", "b.asm"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stdout));
        let assembled = std::fs::read(dir.join("b.bin")).unwrap();
        let mut ours = EB_CODE.to_vec();
        for &o in &EB_RELOC {
            let w = u16::from_le_bytes([ours[o], ours[o + 1]]).wrapping_add(base as u16);
            ours[o..o + 2].copy_from_slice(&w.to_le_bytes());
        }
        assert_eq!(ours, assembled);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
