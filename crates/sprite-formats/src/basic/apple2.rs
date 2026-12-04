//! Apple //e : programmes Applesoft — famille A (`CALL 24576`) et famille B
//! (vecteur `&` : `& sprite,x,y,frame`).
//!
//! Le bloc est chargé en **`$6000`** (adresse fixe, protégée par
//! `HIMEM: 24576`) : préambule [`A2B_STUB`], routine d'affichage du mode
//! (`a2_draw_masked` de `a2-asm` en haute résolution, `a2_lores_draw` en
//! basse et double basse résolution), table des sprites et frames
//! masquées (formats `a2-hgr` et `a2-lores`). Le code étant assemblé
//! une fois pour cette adresse, rien n'est relogé.
//!
//! - famille A : `POKE 24582,sprite : POKE 24583,x bas : POKE 24584,x
//!   haut : POKE 24585,y : POKE 24586,frame : POKE 24587,tampon : CALL
//!   24576` (tampon 255 : sans sauvegarde du fond) ; `CALL 24579` restaure
//!   le fond du tampon `24587` ;
//! - famille B : `POKE 1013,76 : POKE 1014,12 : POKE 1015,96` (`JMP $600C`
//!   dans le vecteur `&` en `$3F5`), puis `& sprite,x,y,frame` (affiche),
//!   `& sprite,x,y,frame,tampon` (sauve le fond puis affiche) ou
//!   `& tampon` (restaure) : la routine lit ses paramètres par les
//!   sous-programmes de l'Applesoft (`CHRGOT` `$B7` pour la virgule),
//!   (`GETBYT` `$E6F8`, `CHKCOM` `$DEBE`, `FRMNUM` `$DD67`, `GETADR`
//!   `$E752`, `COMBYTE` `$E74C`).
//!
//! La page zéro `$F0–$FB` (utilisée par les routines, et en partie par
//! l'Applesoft : vitesse, masque d'inversion, rotation…) est sauvegardée
//! puis restaurée. x : points logiques (140 de large) en haute résolution,
//! arrondi à 7 points (2 octets, pour garder les couleurs) ; blocs (40 ou
//! 80 de large) en basse et double basse résolution. y : ligne 0–191, ou
//! bloc 0–47 arrondi à la rangée de texte (2 blocs). Un sprite qui
//! sortirait de l'écran n'est pas dessiné. La double haute résolution
//! n'est pas proposée (effacer sa page auxiliaire de 8 Kio depuis le BASIC
//! serait trop lent, et l'Applesoft n'a pas de primitive de tracé pour ce
//! mode).
//!
//! Le programme est un texte à saisir (ou à coller dans un émulateur) :
//! majuscules, lignes de moins de 239 caractères. Références : *Applesoft
//! II BASIC Programming Reference Manual* (Apple, 1978 : `CALL`, `&`,
//! `HIMEM:`), *Apple IIe Technical Reference Manual* (commutateurs
//! `80STORE`, `PAGE2`, `80COL`, `AN3`), points d'entrée de l'Applesoft
//! (*What's Where in the Apple*) ; vérification dans MAME par saisie
//! automatique (`sprite-verify a2-basic`).

use super::{DataFormat, Program};
use crate::error::FormatError;
use sprite_i18n::{t, tr};

/// Source vasm (`vasm6502_oldstyle`) du préambule, à assembler en `$6000`,
/// suivi de `a2b_draw equ <routine>`, `a2b_rowlo equ <table>` et `a2b_rowhi
/// equ <table>` (adresses des lignes ou rangées du mode : `a2_lo`/`a2_hi`
/// en haute résolution, `a2_txt_lo`/`a2_txt_hi` sinon), de la routine du
/// mode et de l'étiquette `a2b_table`.
pub const A2B_STUB: &str = r#"; a2b : sprites de l'Apple //e depuis Applesoft (code en $6000, HIMEM: 24576).
;   CPU 6502, vasm6502_oldstyle. a2b_draw : routine du mode (a2_draw_masked,
;   a2_lores_draw ou a2_dhgr_draw), même interface en page zéro.
;   CALL 24576 : paramètres POKE 24582 sprite, 24583/24584 x (bas, haut),
;   24585 y, 24586 frame, 24587 tampon de fond (255 : sans sauvegarde) ;
;   CALL 24579 : restaure le fond du tampon 24587.
;   Vecteur & ($3F5) vers a2b_amp ($600C) : & tampon (restaure),
;   & n,x,y,f (affiche), & n,x,y,f,tampon (sauve le fond puis affiche).
;   La page zéro $F0-$FB (utilisée par la routine, et en partie par
;   Applesoft) est sauvegardée puis restaurée.
;   Table (a2b_table) : nombre de sprites, unité de x (points par pas de
;   colonne), colonnes par pas (1 ou 2), unité de y (1 ou 2), valeur de $F6,
;   colonnes et lignes (ou rangées) de l'écran, 0 ; puis 8 octets par
;   sprite : données (16 bits), taille d'une frame (16 bits), frames,
;   largeur en colonnes, hauteur en lignes (ou rangées), 0.
a2b_entry:
        jmp a2b_call            ; CALL 24576 : affiche
        jmp a2b_erase           ; CALL 24579 : restaure le fond
a2b_par:
        byte 0,0,0,0,0,255      ; sprite, x bas, x haut, y, frame, tampon
a2b_amp:                        ; & tampon | & sprite,x,y,frame[,tampon]
        jsr $E6F8               ; GETBYT : X = premier nombre
        jsr $00B7               ; CHRGOT : A = caractère suivant
        cmp #','
        beq a2b_amp4
        stx a2b_par+5           ; & tampon : restauration
        jmp a2b_erase
a2b_amp4:
        stx a2b_par
        jsr $DEBE               ; CHKCOM
        jsr $DD67               ; FRMNUM
        jsr $E752               ; GETADR : x dans LINNUM ($50/$51)
        lda $50
        sta a2b_par+1
        lda $51
        sta a2b_par+2
        jsr $E74C               ; COMBYTE : X = y
        stx a2b_par+3
        jsr $E74C               ; COMBYTE : X = frame
        stx a2b_par+4
        ldx #255                ; sans sauvegarde...
        jsr $00B7
        cmp #','
        bne a2b_amp5
        jsr $E74C               ; ... sauf « ,tampon » : X = tampon
a2b_amp5:
        stx a2b_par+5
a2b_call:
        jsr a2b_zsave
        jsr a2b_show
        jmp a2b_zrest
a2b_erase:
        jsr a2b_zsave
        jsr a2b_restore
        jmp a2b_zrest
a2b_zsave:                      ; page zéro $F0-$FB -> a2b_save
        ldx #11
a2b_sv: lda $F0,x
        sta a2b_save,x
        dex
        bpl a2b_sv
        rts
a2b_zrest:
        ldx #11
a2b_rs: lda a2b_save,x
        sta $F0,x
        dex
        bpl a2b_rs
        rts
a2b_save:
        byte 0,0,0,0,0,0,0,0,0,0,0,0
a2b_ret:
        rts
a2b_show:
        lda a2b_par+5           ; tampon de fond
        jsr a2b_slot
        lda #0
        bcs a2b_sans
        lda #1
a2b_sans:
        sta a2b_use
        lda $F8
        sta a2b_cur
        lda $F9
        sta a2b_cur+1
        lda a2b_par             ; sprite
        cmp a2b_table
        bcs a2b_ret
        asl
        asl
        asl
        tax                     ; 8 × sprite
        lda a2b_par+4           ; frame
        cmp a2b_table+12,x
        bcs a2b_ret
        lda a2b_table+8,x       ; données de la frame 0
        sta $F0
        lda a2b_table+9,x
        sta $F1
        ldy a2b_par+4
        beq a2b_col
a2b_mul:
        clc
        lda $F0
        adc a2b_table+10,x
        sta $F0
        lda $F1
        adc a2b_table+11,x
        sta $F1
        dey
        bne a2b_mul
a2b_col:
        lda a2b_par+1           ; colonne = (x / unité) × pas
        sta $FA
        lda a2b_par+2
        sta $FB
        ldy #0
a2b_div:
        lda $FA
        sec
        sbc a2b_table+1
        pha
        lda $FB
        sbc #0
        bcc a2b_quot
        sta $FB
        pla
        sta $FA
        iny
        bne a2b_div
        rts                     ; x démesuré : rien
a2b_quot:
        pla
        tya
        ldy a2b_table+2
        cpy #2
        bne a2b_pas1
        asl
        bcs a2b_out             ; colonne > 255 : x démesuré
a2b_pas1:
        sta $F3
        clc
        adc a2b_table+13,x      ; + largeur
        bcs a2b_out
        cmp a2b_table+5
        beq a2b_xok
        bcs a2b_out
a2b_xok:
        lda a2b_par+3           ; ligne ou rangée = y / unité
        ldy a2b_table+3
        cpy #2
        bne a2b_y1
        lsr
a2b_y1: sta $F2
        clc
        adc a2b_table+14,x      ; + hauteur
        bcs a2b_out
        cmp a2b_table+6
        beq a2b_yok
        bcs a2b_out
a2b_yok:
        lda a2b_table+13,x
        sta $F4
        lda a2b_table+14,x
        sta $F5
        lda a2b_table+4
        sta $F6
        lda a2b_use
        beq a2b_go
        jsr a2b_bsave           ; fond sous le sprite -> tampon
a2b_go: jmp a2b_draw
a2b_out:
        rts
; a2b_slot : A = n° de tampon -> $F8/$F9 = sa fiche ; retenue si n° >= nombre.
a2b_slot:
        cmp a2b_nslots
        bcs a2b_sx
        tax
        lda a2b_slots
        sta $F8
        lda a2b_slots+1
        sta $F9
        cpx #0
        beq a2b_sok
a2b_sm: clc
        lda $F8
        adc a2b_slotsize
        sta $F8
        lda $F9
        adc a2b_slotsize+1
        sta $F9
        dex
        bne a2b_sm
a2b_sok:
        clc
a2b_sx: rts
; a2b_bsave : fiche (a2b_cur) = indicateur, ligne, colonne, largeur,
;   hauteur ($F2-$F5), puis les octets recouverts.
a2b_bsave:
        lda a2b_cur
        sta $F8
        lda a2b_cur+1
        sta $F9
        ldy #0
        lda #1
        sta ($F8),y
        iny
        lda $F2
        sta ($F8),y
        iny
        lda $F3
        sta ($F8),y
        iny
        lda $F4
        sta ($F8),y
        iny
        lda $F5
        sta ($F8),y
        lda #1                  ; écran -> tampon
        jmp a2b_copy5
; a2b_restore : remet le fond du tampon demandé, puis le libère.
a2b_restore:
        lda a2b_par+5
        jsr a2b_slot
        bcs a2b_rx
        ldy #0
        lda ($F8),y
        beq a2b_rx              ; rien de sauvegardé
        lda #0
        sta ($F8),y
        iny
        lda ($F8),y
        sta $F2
        iny
        lda ($F8),y
        sta $F3
        iny
        lda ($F8),y
        sta $F4
        iny
        lda ($F8),y
        sta $F5
        lda a2b_table+4
        sta $F6
        lda #0                  ; tampon -> écran
        jmp a2b_copy5
a2b_rx: rts
; a2b_copy5 : A = sens (1 : écran -> tampon), $F8/$F9 = fiche ; copie
;   $F5 lignes (ou rangées) de $F4 octets à partir de la ligne $F2,
;   colonne $F3 ; en DLGR ($F6 = 1), aussi le plan auxiliaire.
a2b_copy5:
        sta a2b_dir
        clc
        lda $F8
        adc #5
        sta $F8
        bcc a2b_c0
        inc $F9
a2b_c0: lda $F5
        sta a2b_cnt
        lda $F2
        sta a2b_row
a2b_cl: ldx a2b_row
        clc
        lda a2b_rowlo,x
        adc $F3
        sta $FA
        lda a2b_rowhi,x
        adc #0
        sta $FB
        jsr a2b_cbytes
        lda $F6
        beq a2b_cn
        sta $C001               ; 80STORE
        sta $C055               ; PAGE2 : page texte auxiliaire
        jsr a2b_cbytes
        sta $C054               ; PAGE1
a2b_cn: inc a2b_row
        dec a2b_cnt
        bne a2b_cl
        rts
; a2b_cbytes : copie $F4 octets entre ($FA) et ($F8) selon a2b_dir,
;   puis avance $F8/$F9.
a2b_cbytes:
        ldy #0
a2b_cb: lda a2b_dir
        beq a2b_cbr
        lda ($FA),y
        sta ($F8),y
        jmp a2b_cbn
a2b_cbr:
        lda ($F8),y
        sta ($FA),y
a2b_cbn:
        iny
        cpy $F4
        bne a2b_cb
        clc
        lda $F8
        adc $F4
        sta $F8
        bcc a2b_cbx
        inc $F9
a2b_cbx:
        rts
a2b_cur:
        byte 0,0
a2b_use:
        byte 0
a2b_dir:
        byte 0
a2b_cnt:
        byte 0
a2b_row:
        byte 0
a2b_slots:                      ; adresse des tampons (écrite à l'export)
        byte 0,0
a2b_slotsize:                   ; taille d'une fiche
        byte 0,0
a2b_nslots:                     ; nombre de tampons
        byte 0
"#;

/// Préambule et `a2_draw_masked` (haute résolution) assemblés en `$6000`.
pub const A2B_HGR: [u8; 1021] = [
    0x4C, 0x4D, 0x60, 0x4C, 0x56, 0x60, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x20, 0xF8, 0xE6, 0x20,
    0xB7, 0x00, 0xC9, 0x2C, 0xF0, 0x06, 0x8E, 0x0B, 0x60, 0x4C, 0x56, 0x60, 0x8E, 0x06, 0x60, 0x20,
    0xBE, 0xDE, 0x20, 0x67, 0xDD, 0x20, 0x52, 0xE7, 0xA5, 0x50, 0x8D, 0x07, 0x60, 0xA5, 0x51, 0x8D,
    0x08, 0x60, 0x20, 0x4C, 0xE7, 0x8E, 0x09, 0x60, 0x20, 0x4C, 0xE7, 0x8E, 0x0A, 0x60, 0xA2, 0xFF,
    0x20, 0xB7, 0x00, 0xC9, 0x2C, 0xD0, 0x03, 0x20, 0x4C, 0xE7, 0x8E, 0x0B, 0x60, 0x20, 0x5F, 0x60,
    0x20, 0x82, 0x60, 0x4C, 0x6A, 0x60, 0x20, 0x5F, 0x60, 0x20, 0x93, 0x61, 0x4C, 0x6A, 0x60, 0xA2,
    0x0B, 0xB5, 0xF0, 0x9D, 0x75, 0x60, 0xCA, 0x10, 0xF8, 0x60, 0xA2, 0x0B, 0xBD, 0x75, 0x60, 0x95,
    0xF0, 0xCA, 0x10, 0xF8, 0x60, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x60, 0xAD, 0x0B, 0x60, 0x20, 0x42, 0x61, 0xA9, 0x00, 0xB0, 0x02, 0xA9, 0x01, 0x8D, 0x2F,
    0x62, 0xA5, 0xF8, 0x8D, 0x2D, 0x62, 0xA5, 0xF9, 0x8D, 0x2E, 0x62, 0xAD, 0x06, 0x60, 0xCD, 0xFD,
    0x63, 0xB0, 0xDE, 0x0A, 0x0A, 0x0A, 0xAA, 0xAD, 0x0A, 0x60, 0xDD, 0x09, 0x64, 0xB0, 0xD2, 0xBD,
    0x05, 0x64, 0x85, 0xF0, 0xBD, 0x06, 0x64, 0x85, 0xF1, 0xAC, 0x0A, 0x60, 0xF0, 0x12, 0x18, 0xA5,
    0xF0, 0x7D, 0x07, 0x64, 0x85, 0xF0, 0xA5, 0xF1, 0x7D, 0x08, 0x64, 0x85, 0xF1, 0x88, 0xD0, 0xEE,
    0xAD, 0x07, 0x60, 0x85, 0xFA, 0xAD, 0x08, 0x60, 0x85, 0xFB, 0xA0, 0x00, 0xA5, 0xFA, 0x38, 0xED,
    0xFE, 0x63, 0x48, 0xA5, 0xFB, 0xE9, 0x00, 0x90, 0x09, 0x85, 0xFB, 0x68, 0x85, 0xFA, 0xC8, 0xD0,
    0xEB, 0x60, 0x68, 0x98, 0xAC, 0xFF, 0x63, 0xC0, 0x02, 0xD0, 0x03, 0x0A, 0xB0, 0x43, 0x85, 0xF3,
    0x18, 0x7D, 0x0A, 0x64, 0xB0, 0x3B, 0xCD, 0x02, 0x64, 0xF0, 0x02, 0xB0, 0x34, 0xAD, 0x09, 0x60,
    0xAC, 0x00, 0x64, 0xC0, 0x02, 0xD0, 0x01, 0x4A, 0x85, 0xF2, 0x18, 0x7D, 0x0B, 0x64, 0xB0, 0x21,
    0xCD, 0x03, 0x64, 0xF0, 0x02, 0xB0, 0x1A, 0xBD, 0x0A, 0x64, 0x85, 0xF4, 0xBD, 0x0B, 0x64, 0x85,
    0xF5, 0xAD, 0x01, 0x64, 0x85, 0xF6, 0xAD, 0x2F, 0x62, 0xF0, 0x03, 0x20, 0x6A, 0x61, 0x4C, 0x38,
    0x62, 0x60, 0xCD, 0x37, 0x62, 0xB0, 0x22, 0xAA, 0xAD, 0x33, 0x62, 0x85, 0xF8, 0xAD, 0x34, 0x62,
    0x85, 0xF9, 0xE0, 0x00, 0xF0, 0x12, 0x18, 0xA5, 0xF8, 0x6D, 0x35, 0x62, 0x85, 0xF8, 0xA5, 0xF9,
    0x6D, 0x36, 0x62, 0x85, 0xF9, 0xCA, 0xD0, 0xEE, 0x18, 0x60, 0xAD, 0x2D, 0x62, 0x85, 0xF8, 0xAD,
    0x2E, 0x62, 0x85, 0xF9, 0xA0, 0x00, 0xA9, 0x01, 0x91, 0xF8, 0xC8, 0xA5, 0xF2, 0x91, 0xF8, 0xC8,
    0xA5, 0xF3, 0x91, 0xF8, 0xC8, 0xA5, 0xF4, 0x91, 0xF8, 0xC8, 0xA5, 0xF5, 0x91, 0xF8, 0xA9, 0x01,
    0x4C, 0xC4, 0x61, 0xAD, 0x0B, 0x60, 0x20, 0x42, 0x61, 0xB0, 0x28, 0xA0, 0x00, 0xB1, 0xF8, 0xF0,
    0x22, 0xA9, 0x00, 0x91, 0xF8, 0xC8, 0xB1, 0xF8, 0x85, 0xF2, 0xC8, 0xB1, 0xF8, 0x85, 0xF3, 0xC8,
    0xB1, 0xF8, 0x85, 0xF4, 0xC8, 0xB1, 0xF8, 0x85, 0xF5, 0xAD, 0x01, 0x64, 0x85, 0xF6, 0xA9, 0x00,
    0x4C, 0xC4, 0x61, 0x60, 0x8D, 0x30, 0x62, 0x18, 0xA5, 0xF8, 0x69, 0x05, 0x85, 0xF8, 0x90, 0x02,
    0xE6, 0xF9, 0xA5, 0xF5, 0x8D, 0x31, 0x62, 0xA5, 0xF2, 0x8D, 0x32, 0x62, 0xAE, 0x32, 0x62, 0x18,
    0xBD, 0x7D, 0x62, 0x65, 0xF3, 0x85, 0xFA, 0xBD, 0x3D, 0x63, 0x69, 0x00, 0x85, 0xFB, 0x20, 0x0A,
    0x62, 0xA5, 0xF6, 0xF0, 0x0C, 0x8D, 0x01, 0xC0, 0x8D, 0x55, 0xC0, 0x20, 0x0A, 0x62, 0x8D, 0x54,
    0xC0, 0xEE, 0x32, 0x62, 0xCE, 0x31, 0x62, 0xD0, 0xD3, 0x60, 0xA0, 0x00, 0xAD, 0x30, 0x62, 0xF0,
    0x07, 0xB1, 0xFA, 0x91, 0xF8, 0x4C, 0x1C, 0x62, 0xB1, 0xF8, 0x91, 0xFA, 0xC8, 0xC4, 0xF4, 0xD0,
    0xEB, 0x18, 0xA5, 0xF8, 0x65, 0xF4, 0x85, 0xF8, 0x90, 0x02, 0xE6, 0xF9, 0x60, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xA5, 0xF5, 0x85, 0xF6, 0xA6, 0xF2, 0x18, 0xBD,
    0x7D, 0x62, 0x65, 0xF3, 0x85, 0xFA, 0xBD, 0x3D, 0x63, 0x69, 0x00, 0x85, 0xFB, 0x18, 0xA5, 0xF0,
    0x65, 0xF4, 0x85, 0xF8, 0xA5, 0xF1, 0x69, 0x00, 0x85, 0xF9, 0xA0, 0x00, 0xB1, 0xFA, 0x31, 0xF0,
    0x11, 0xF8, 0x91, 0xFA, 0xC8, 0xC4, 0xF4, 0xD0, 0xF3, 0x18, 0xA5, 0xF8, 0x65, 0xF4, 0x85, 0xF0,
    0xA5, 0xF9, 0x69, 0x00, 0x85, 0xF1, 0xE6, 0xF2, 0xC6, 0xF6, 0xD0, 0xC0, 0x60, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x28, 0x28, 0x28,
    0x28, 0x28, 0x28, 0x28, 0x28, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0x28, 0x28, 0x28,
    0x28, 0x28, 0x28, 0x28, 0x28, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0x28, 0x28, 0x28,
    0x28, 0x28, 0x28, 0x28, 0x28, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0x28, 0x28, 0x28,
    0x28, 0x28, 0x28, 0x28, 0x28, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0xA8, 0x50, 0x50, 0x50,
    0x50, 0x50, 0x50, 0x50, 0x50, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0x50, 0x50, 0x50,
    0x50, 0x50, 0x50, 0x50, 0x50, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0x50, 0x50, 0x50,
    0x50, 0x50, 0x50, 0x50, 0x50, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0x50, 0x50, 0x50,
    0x50, 0x50, 0x50, 0x50, 0x50, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0xD0, 0x20, 0x24, 0x28,
    0x2C, 0x30, 0x34, 0x38, 0x3C, 0x20, 0x24, 0x28, 0x2C, 0x30, 0x34, 0x38, 0x3C, 0x21, 0x25, 0x29,
    0x2D, 0x31, 0x35, 0x39, 0x3D, 0x21, 0x25, 0x29, 0x2D, 0x31, 0x35, 0x39, 0x3D, 0x22, 0x26, 0x2A,
    0x2E, 0x32, 0x36, 0x3A, 0x3E, 0x22, 0x26, 0x2A, 0x2E, 0x32, 0x36, 0x3A, 0x3E, 0x23, 0x27, 0x2B,
    0x2F, 0x33, 0x37, 0x3B, 0x3F, 0x23, 0x27, 0x2B, 0x2F, 0x33, 0x37, 0x3B, 0x3F, 0x20, 0x24, 0x28,
    0x2C, 0x30, 0x34, 0x38, 0x3C, 0x20, 0x24, 0x28, 0x2C, 0x30, 0x34, 0x38, 0x3C, 0x21, 0x25, 0x29,
    0x2D, 0x31, 0x35, 0x39, 0x3D, 0x21, 0x25, 0x29, 0x2D, 0x31, 0x35, 0x39, 0x3D, 0x22, 0x26, 0x2A,
    0x2E, 0x32, 0x36, 0x3A, 0x3E, 0x22, 0x26, 0x2A, 0x2E, 0x32, 0x36, 0x3A, 0x3E, 0x23, 0x27, 0x2B,
    0x2F, 0x33, 0x37, 0x3B, 0x3F, 0x23, 0x27, 0x2B, 0x2F, 0x33, 0x37, 0x3B, 0x3F, 0x20, 0x24, 0x28,
    0x2C, 0x30, 0x34, 0x38, 0x3C, 0x20, 0x24, 0x28, 0x2C, 0x30, 0x34, 0x38, 0x3C, 0x21, 0x25, 0x29,
    0x2D, 0x31, 0x35, 0x39, 0x3D, 0x21, 0x25, 0x29, 0x2D, 0x31, 0x35, 0x39, 0x3D, 0x22, 0x26, 0x2A,
    0x2E, 0x32, 0x36, 0x3A, 0x3E, 0x22, 0x26, 0x2A, 0x2E, 0x32, 0x36, 0x3A, 0x3E, 0x23, 0x27, 0x2B,
    0x2F, 0x33, 0x37, 0x3B, 0x3F, 0x23, 0x27, 0x2B, 0x2F, 0x33, 0x37, 0x3B, 0x3F,
];

/// Préambule et `a2_lores_draw` (LGR et DLGR) assemblés en `$6000`.
pub const A2B_LORES: [u8; 705] = [
    0x4C, 0x4D, 0x60, 0x4C, 0x56, 0x60, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x20, 0xF8, 0xE6, 0x20,
    0xB7, 0x00, 0xC9, 0x2C, 0xF0, 0x06, 0x8E, 0x0B, 0x60, 0x4C, 0x56, 0x60, 0x8E, 0x06, 0x60, 0x20,
    0xBE, 0xDE, 0x20, 0x67, 0xDD, 0x20, 0x52, 0xE7, 0xA5, 0x50, 0x8D, 0x07, 0x60, 0xA5, 0x51, 0x8D,
    0x08, 0x60, 0x20, 0x4C, 0xE7, 0x8E, 0x09, 0x60, 0x20, 0x4C, 0xE7, 0x8E, 0x0A, 0x60, 0xA2, 0xFF,
    0x20, 0xB7, 0x00, 0xC9, 0x2C, 0xD0, 0x03, 0x20, 0x4C, 0xE7, 0x8E, 0x0B, 0x60, 0x20, 0x5F, 0x60,
    0x20, 0x82, 0x60, 0x4C, 0x6A, 0x60, 0x20, 0x5F, 0x60, 0x20, 0x93, 0x61, 0x4C, 0x6A, 0x60, 0xA2,
    0x0B, 0xB5, 0xF0, 0x9D, 0x75, 0x60, 0xCA, 0x10, 0xF8, 0x60, 0xA2, 0x0B, 0xBD, 0x75, 0x60, 0x95,
    0xF0, 0xCA, 0x10, 0xF8, 0x60, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x60, 0xAD, 0x0B, 0x60, 0x20, 0x42, 0x61, 0xA9, 0x00, 0xB0, 0x02, 0xA9, 0x01, 0x8D, 0x2F,
    0x62, 0xA5, 0xF8, 0x8D, 0x2D, 0x62, 0xA5, 0xF9, 0x8D, 0x2E, 0x62, 0xAD, 0x06, 0x60, 0xCD, 0xC1,
    0x62, 0xB0, 0xDE, 0x0A, 0x0A, 0x0A, 0xAA, 0xAD, 0x0A, 0x60, 0xDD, 0xCD, 0x62, 0xB0, 0xD2, 0xBD,
    0xC9, 0x62, 0x85, 0xF0, 0xBD, 0xCA, 0x62, 0x85, 0xF1, 0xAC, 0x0A, 0x60, 0xF0, 0x12, 0x18, 0xA5,
    0xF0, 0x7D, 0xCB, 0x62, 0x85, 0xF0, 0xA5, 0xF1, 0x7D, 0xCC, 0x62, 0x85, 0xF1, 0x88, 0xD0, 0xEE,
    0xAD, 0x07, 0x60, 0x85, 0xFA, 0xAD, 0x08, 0x60, 0x85, 0xFB, 0xA0, 0x00, 0xA5, 0xFA, 0x38, 0xED,
    0xC2, 0x62, 0x48, 0xA5, 0xFB, 0xE9, 0x00, 0x90, 0x09, 0x85, 0xFB, 0x68, 0x85, 0xFA, 0xC8, 0xD0,
    0xEB, 0x60, 0x68, 0x98, 0xAC, 0xC3, 0x62, 0xC0, 0x02, 0xD0, 0x03, 0x0A, 0xB0, 0x43, 0x85, 0xF3,
    0x18, 0x7D, 0xCE, 0x62, 0xB0, 0x3B, 0xCD, 0xC6, 0x62, 0xF0, 0x02, 0xB0, 0x34, 0xAD, 0x09, 0x60,
    0xAC, 0xC4, 0x62, 0xC0, 0x02, 0xD0, 0x01, 0x4A, 0x85, 0xF2, 0x18, 0x7D, 0xCF, 0x62, 0xB0, 0x21,
    0xCD, 0xC7, 0x62, 0xF0, 0x02, 0xB0, 0x1A, 0xBD, 0xCE, 0x62, 0x85, 0xF4, 0xBD, 0xCF, 0x62, 0x85,
    0xF5, 0xAD, 0xC5, 0x62, 0x85, 0xF6, 0xAD, 0x2F, 0x62, 0xF0, 0x03, 0x20, 0x6A, 0x61, 0x4C, 0x38,
    0x62, 0x60, 0xCD, 0x37, 0x62, 0xB0, 0x22, 0xAA, 0xAD, 0x33, 0x62, 0x85, 0xF8, 0xAD, 0x34, 0x62,
    0x85, 0xF9, 0xE0, 0x00, 0xF0, 0x12, 0x18, 0xA5, 0xF8, 0x6D, 0x35, 0x62, 0x85, 0xF8, 0xA5, 0xF9,
    0x6D, 0x36, 0x62, 0x85, 0xF9, 0xCA, 0xD0, 0xEE, 0x18, 0x60, 0xAD, 0x2D, 0x62, 0x85, 0xF8, 0xAD,
    0x2E, 0x62, 0x85, 0xF9, 0xA0, 0x00, 0xA9, 0x01, 0x91, 0xF8, 0xC8, 0xA5, 0xF2, 0x91, 0xF8, 0xC8,
    0xA5, 0xF3, 0x91, 0xF8, 0xC8, 0xA5, 0xF4, 0x91, 0xF8, 0xC8, 0xA5, 0xF5, 0x91, 0xF8, 0xA9, 0x01,
    0x4C, 0xC4, 0x61, 0xAD, 0x0B, 0x60, 0x20, 0x42, 0x61, 0xB0, 0x28, 0xA0, 0x00, 0xB1, 0xF8, 0xF0,
    0x22, 0xA9, 0x00, 0x91, 0xF8, 0xC8, 0xB1, 0xF8, 0x85, 0xF2, 0xC8, 0xB1, 0xF8, 0x85, 0xF3, 0xC8,
    0xB1, 0xF8, 0x85, 0xF4, 0xC8, 0xB1, 0xF8, 0x85, 0xF5, 0xAD, 0xC5, 0x62, 0x85, 0xF6, 0xA9, 0x00,
    0x4C, 0xC4, 0x61, 0x60, 0x8D, 0x30, 0x62, 0x18, 0xA5, 0xF8, 0x69, 0x05, 0x85, 0xF8, 0x90, 0x02,
    0xE6, 0xF9, 0xA5, 0xF5, 0x8D, 0x31, 0x62, 0xA5, 0xF2, 0x8D, 0x32, 0x62, 0xAE, 0x32, 0x62, 0x18,
    0xBD, 0x91, 0x62, 0x65, 0xF3, 0x85, 0xFA, 0xBD, 0xA9, 0x62, 0x69, 0x00, 0x85, 0xFB, 0x20, 0x0A,
    0x62, 0xA5, 0xF6, 0xF0, 0x0C, 0x8D, 0x01, 0xC0, 0x8D, 0x55, 0xC0, 0x20, 0x0A, 0x62, 0x8D, 0x54,
    0xC0, 0xEE, 0x32, 0x62, 0xCE, 0x31, 0x62, 0xD0, 0xD3, 0x60, 0xA0, 0x00, 0xAD, 0x30, 0x62, 0xF0,
    0x07, 0xB1, 0xFA, 0x91, 0xF8, 0x4C, 0x1C, 0x62, 0xB1, 0xF8, 0x91, 0xFA, 0xC8, 0xC4, 0xF4, 0xD0,
    0xEB, 0x18, 0xA5, 0xF8, 0x65, 0xF4, 0x85, 0xF8, 0x90, 0x02, 0xE6, 0xF9, 0x60, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xA5, 0xF5, 0x85, 0xF7, 0xA6, 0xF2, 0x18, 0xBD,
    0x91, 0x62, 0x65, 0xF3, 0x85, 0xFA, 0xBD, 0xA9, 0x62, 0x69, 0x00, 0x85, 0xFB, 0xA5, 0xF6, 0xF0,
    0x0C, 0x8D, 0x01, 0xC0, 0x8D, 0x55, 0xC0, 0x20, 0x67, 0x62, 0x8D, 0x54, 0xC0, 0x20, 0x67, 0x62,
    0xE6, 0xF2, 0xC6, 0xF7, 0xD0, 0xD6, 0x60, 0x18, 0xA5, 0xF0, 0x65, 0xF4, 0x85, 0xF8, 0xA5, 0xF1,
    0x69, 0x00, 0x85, 0xF9, 0xA0, 0x00, 0xB1, 0xFA, 0x31, 0xF0, 0x11, 0xF8, 0x91, 0xFA, 0xC8, 0xC4,
    0xF4, 0xD0, 0xF3, 0x18, 0xA5, 0xF8, 0x65, 0xF4, 0x85, 0xF0, 0xA5, 0xF9, 0x69, 0x00, 0x85, 0xF1,
    0x60, 0x00, 0x80, 0x00, 0x80, 0x00, 0x80, 0x00, 0x80, 0x28, 0xA8, 0x28, 0xA8, 0x28, 0xA8, 0x28,
    0xA8, 0x50, 0xD0, 0x50, 0xD0, 0x50, 0xD0, 0x50, 0xD0, 0x04, 0x04, 0x05, 0x05, 0x06, 0x06, 0x07,
    0x07, 0x04, 0x04, 0x05, 0x05, 0x06, 0x06, 0x07, 0x07, 0x04, 0x04, 0x05, 0x05, 0x06, 0x06, 0x07,
    0x07,
];

/// Adresse du bloc (`CALL 24576`, `HIMEM: 24576`).
pub const BASE: u16 = 0x6000;

/// Position, dans le code du mode, de l'en-tête des tampons de fond écrit
/// à l'export : adresse des tampons (mot), taille d'une fiche (mot),
/// nombre (octet). Fiche : indicateur, ligne (ou rangée), colonne,
/// largeur, hauteur, puis les octets recouverts (en double basse
/// résolution, pour chaque rangée, ceux de la mémoire principale puis ceux
/// de la mémoire auxiliaire).
pub const A2B_SLOTS_AT: usize = 0x233;

/// Taille d'une fiche de tampon de fond pour `mode`.
pub fn slot_size(mode: A2Mode, sprites: &[SpriteData]) -> usize {
    let w = sprites
        .iter()
        .map(|s| usize::from(s.width))
        .max()
        .unwrap_or(0);
    let h = sprites
        .iter()
        .map(|s| usize::from(s.height))
        .max()
        .unwrap_or(0);
    5 + w * h * if mode == A2Mode::Dlgr { 2 } else { 1 }
}
/// Fin de la mémoire disponible pour le bloc : `HIMEM` laissé par le DOS
/// 3.3 (`$9600`) ; sans DOS, la mémoire va plus loin, mais le programme
/// doit fonctionner dans les deux cas.
pub const BLOB_END: usize = 0x9600;

/// Mode d'écran de l'Apple //e.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A2Mode {
    /// Haute résolution (page 1, 140 points logiques × 192 lignes).
    Hgr,
    /// Basse résolution (40 × 48 blocs, page texte 1).
    Lgr,
    /// Double basse résolution (80 × 48 blocs, mémoires principale et
    /// auxiliaire).
    Dlgr,
}

impl A2Mode {
    /// Mode de l'éditeur (`sw-hgr`, `sw-lgr`, `sw-dlgr`).
    pub fn from_mode(mode_id: &str) -> Option<Self> {
        match mode_id {
            "sw-hgr" => Some(Self::Hgr),
            "sw-lgr" => Some(Self::Lgr),
            "sw-dlgr" => Some(Self::Dlgr),
            _ => None,
        }
    }

    /// Octets du préambule et de la routine du mode.
    pub fn code(self) -> &'static [u8] {
        match self {
            Self::Hgr => &A2B_HGR,
            Self::Lgr | Self::Dlgr => &A2B_LORES,
        }
    }

    /// En-tête de la table : unité de x, colonnes par pas, unité de y,
    /// valeur de `$F6`, colonnes et lignes (ou rangées) de l'écran.
    fn header(self) -> [u8; 6] {
        match self {
            Self::Hgr => [7, 2, 1, 0, 40, 192],
            Self::Lgr => [1, 1, 2, 0, 40, 24],
            Self::Dlgr => [2, 1, 2, 1, 40, 24],
        }
    }

    /// Fin (exclue) de la place du programme BASIC : il commence en
    /// `$0801` ; la haute résolution occupe `$2000–$3FFF`.
    fn program_end(self) -> usize {
        match self {
            Self::Hgr => 0x2000,
            Self::Lgr | Self::Dlgr => usize::from(BASE),
        }
    }
}

/// Sprite exporté.
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Frames masquées (`a2-hgr` ou `a2-lores`), toutes de même taille.
    pub frames: Vec<Vec<u8>>,
    /// Largeur en colonnes (octets d'une ligne de la mémoire principale).
    pub width: u8,
    /// Hauteur en lignes (haute résolution) ou en rangées de texte.
    pub height: u8,
}

/// Bloc complet chargé en [`BASE`] : code du mode, table, frames, puis
/// `slots` tampons de fond mis à zéro (non chargés par les `DATA`).
///
/// # Erreurs
/// Plus de 31 sprites ou de 255 frames, frame de plus de 65 535 octets,
/// bloc au-delà de [`BLOB_END`].
pub fn blob(mode: A2Mode, sprites: &[SpriteData], slots: u8) -> Result<Vec<u8>, FormatError> {
    if sprites.len() > 31 || sprites.iter().any(|s| s.frames.len() > 255) {
        return Err(FormatError::Unsupported(tr!(
            "plus de 31 sprites ou de 255 frames par sprite"
        )));
    }
    let mut out = mode.code().to_vec();
    out.push(sprites.len() as u8);
    out.extend(mode.header());
    out.push(0);
    let mut data_at = usize::from(BASE) + out.len() + 8 * sprites.len();
    for s in sprites {
        let frame_len = s.frames.first().map_or(0, Vec::len);
        let len16 = u16::try_from(frame_len).map_err(|_| {
            FormatError::Unsupported(tr!("frame de {frame_len} octets (65 535 au plus)"))
        })?;
        out.extend((data_at as u16).to_le_bytes());
        out.extend(len16.to_le_bytes());
        out.extend([s.frames.len() as u8, s.width, s.height, 0]);
        data_at += frame_len * s.frames.len();
    }
    for s in sprites {
        for f in &s.frames {
            out.extend_from_slice(f);
        }
    }
    if slots > 0 {
        let size = slot_size(mode, sprites);
        let at = (usize::from(BASE) + out.len()) as u16;
        out[A2B_SLOTS_AT..A2B_SLOTS_AT + 2].copy_from_slice(&at.to_le_bytes());
        out[A2B_SLOTS_AT + 2..A2B_SLOTS_AT + 4].copy_from_slice(&(size as u16).to_le_bytes());
        out[A2B_SLOTS_AT + 4] = slots;
        out.resize(out.len() + usize::from(slots) * size, 0);
    }
    if usize::from(BASE) + out.len() > BLOB_END {
        return Err(FormatError::Unsupported(tr!(
            "bloc de {} octets : au-delà de $9600 (HIMEM du DOS 3.3) ; réduire le nombre de frames (--opt frames=)",
            out.len()
        )));
    }
    Ok(out)
}

/// Famille du programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// `CALL 24576` après les `POKE` des paramètres.
    Call,
    /// Vecteur `&` : `& sprite,x,y,frame`.
    Ampersand,
}

/// Exemple : premier sprite au centre.
#[derive(Debug, Clone)]
pub struct Example {
    /// Largeur en points logiques (haute résolution) ou en blocs.
    pub width: u32,
    /// Hauteur en lignes ou en blocs.
    pub height: u32,
    /// Frames du premier sprite.
    pub frames: u32,
    /// Images par seconde (attente approximative par boucle vide).
    pub fps: f32,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Famille.
    pub family: Family,
    /// Mode d'écran.
    pub mode: A2Mode,
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Forme des `DATA` (sinon la plus courte).
    pub data: Option<DataFormat>,
    /// Exemple éventuel.
    pub example: Option<Example>,
    /// Nombre de tampons de fond (0 : pas de sauvegarde).
    pub slots: u8,
    /// Sprites.
    pub sprites: &'a [SpriteData],
    /// Titre (ASCII).
    pub title: &'a str,
}

/// Programme engendré.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte Applesoft (majuscules, fins de ligne `\n`).
    pub text: String,
    /// Forme des `DATA` retenue.
    pub data: DataFormat,
    /// Taille du texte avec l'autre forme.
    pub other_len: usize,
    /// Taille du bloc.
    pub blob_len: usize,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
}

/// Mise en place de l'écran (en tête de programme).
fn setup(mode: A2Mode) -> Vec<String> {
    match mode {
        A2Mode::Hgr => vec!["HGR : POKE 49234,0".into()],
        A2Mode::Lgr => vec!["GR : POKE 49234,0 : CALL -1998".into()],
        A2Mode::Dlgr => vec![
            "GR : POKE 49234,0 : CALL -1998 : POKE 49165,0 : POKE 49246,0".into(),
            // Page texte auxiliaire (80STORE + PAGE2) mise à 0 : 24 rangées.
            "POKE 49153,0 : POKE 49237,0 : FOR R = 0 TO 23 : B = 1024 + 128 * (R - 8 * INT (R / 8)) + 40 * INT (R / 8)".into(),
            "FOR I = B TO B + 39 : POKE I,0 : NEXT I,R : POKE 49236,0 : POKE 49152,0".into(),
        ],
    }
}

/// Engendre le programme.
///
/// # Erreurs
/// Bloc trop gros, programme qui atteindrait l'écran haute résolution
/// (`$2000`) ou le bloc, numéros de ligne au-delà de 63 999.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let full = blob(p.mode, p.sprites, p.slots)?;
    let size = slot_size(p.mode, p.sprites);
    let loaded = full.len() - usize::from(p.slots) * size;
    let bytes = &full[..loaded];
    let slots_at = (p.slots > 0).then_some((usize::from(BASE) + loaded, size));
    let hex = text(p, bytes, full.len(), slots_at, DataFormat::Hex)?;
    let dec = text(p, bytes, full.len(), slots_at, DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.0.len() <= dec.0.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let ((text, example_line), other_len) = match chosen {
        DataFormat::Hex => (hex, dec.0.len()),
        DataFormat::Decimal => (dec, hex.0.len()),
    };
    // Le texte tokenisé est plus court que le texte ; marge pour les
    // variables.
    if 0x0801 + text.len() + 512 > p.mode.program_end() {
        return Err(FormatError::Unsupported(tr!(
            "programme de {} caractères : il atteindrait ${:04X} ({}) ; réduire le nombre de frames (--opt frames=) ou de sprites",
            text.len(),
            p.mode.program_end(),
            if p.mode == A2Mode::Hgr {
                t("page 1 de la haute résolution")
            } else {
                t("bloc en $6000")
            }
        )));
    }
    Ok(Generated {
        text,
        data: chosen,
        other_len,
        blob_len: full.len(),
        example_line,
    })
}

/// Instruction d'affichage du sprite 0 à la frame `F` (avec sauvegarde
/// du fond dans le tampon 0 si `save`).
fn show(family: Family, x: &str, y: u32, save: bool) -> String {
    match family {
        Family::Call => format!(
            "POKE 24582,0 : POKE 24583,{x} : POKE 24584,0 : POKE 24585,{y} : POKE 24586,F : POKE 24587,{} : CALL 24576",
            if save { 0 } else { 255 }
        ),
        Family::Ampersand => {
            if save {
                format!("& 0,{x},{y},F,0")
            } else {
                format!("& 0,{x},{y},F")
            }
        }
    }
}

/// Texte du programme pour une forme de `DATA`.
fn text(
    p: &Params<'_>,
    bytes: &[u8],
    full_len: usize,
    slots_at: Option<(usize, usize)>,
    format: DataFormat,
) -> Result<(String, Option<u32>), FormatError> {
    let mut prog = Program::new(p.start, p.step);
    let family = match p.family {
        Family::Call => t("FAMILLE A, CALL 24576"),
        Family::Ampersand => t("FAMILLE B, VECTEUR &"),
    };
    // Applesoft : programme en majuscules, traductions comprises.
    prog.line(format!("REM {} ({family})", p.title).to_uppercase());
    match p.family {
        Family::Call => {
            prog.line(
                t("REM POKE 24582,SPRITE : POKE 24583,X : POKE 24584,0 : POKE 24585,Y")
                    .to_uppercase(),
            );
            prog.line(
                t("REM POKE 24586,FRAME : POKE 24587,TAMPON (255 : SANS) : CALL 24576")
                    .to_uppercase(),
            );
            if slots_at.is_some() {
                prog.line(
                    t("REM FOND : POKE 24587,TAMPON : CALL 24579 LE RESTAURE").to_uppercase(),
                );
            }
        }
        Family::Ampersand => {
            prog.line(t("REM AFFICHER : & SPRITE,X,Y,FRAME").to_uppercase());
            if slots_at.is_some() {
                prog.line(
                    t("REM FOND : & SPRITE,X,Y,FRAME,TAMPON LE SAUVE ; & TAMPON LE RESTAURE")
                        .to_uppercase(),
                );
            }
        }
    };
    prog.line(
        tr!(
            "REM X EN {}, Y EN {} ; BLOC DE {} OCTETS EN $6000",
            match p.mode {
                A2Mode::Hgr => t("POINTS 0-139 (PAR 7)"),
                A2Mode::Lgr => t("BLOCS 0-39"),
                A2Mode::Dlgr => t("BLOCS 0-79 (PAR 2)"),
            },
            match p.mode {
                A2Mode::Hgr => t("LIGNES 0-191"),
                _ => t("BLOCS 0-47 (PAR 2)"),
            },
            full_len
        )
        .to_uppercase(),
    );
    prog.line("HIMEM: 24576");
    for l in setup(p.mode) {
        prog.line(l);
    }
    prog.line("A = 24576 : READ N");
    prog.line("FOR L = 1 TO N");
    match format {
        DataFormat::Hex => {
            prog.line("READ D$,C : S = 0 : FOR I = 1 TO LEN (D$) STEP 2");
            prog.line("H = ASC ( MID$ (D$,I,1)) - 48 : H = H - 7 * (H > 9) : G = ASC ( MID$ (D$,I + 1,1)) - 48 : G = G - 7 * (G > 9)");
            prog.line("V = 16 * H + G : POKE A,V : A = A + 1 : S = S + V : NEXT I");
        }
        DataFormat::Decimal => {
            prog.line("READ K : S = 0 : FOR I = 1 TO K : READ V : POKE A,V : A = A + 1 : S = S + V : NEXT I : READ C");
        }
    }
    let check_at = prog.line(String::new());
    prog.line("NEXT L");
    if p.family == Family::Ampersand {
        prog.line("POKE 1013,76 : POKE 1014,12 : POKE 1015,96 : REM & -> $600C");
    }
    if let Some((at, size)) = slots_at {
        prog.line(format!(
            "FOR I = 0 TO {} : POKE {at} + I * {size},0 : NEXT I",
            p.slots - 1
        ));
    }
    let mut example_line = None;
    if let (Some(ex), true) = (&p.example, slots_at.is_some()) {
        // Tampon 0 : restaure ce que la frame précédente recouvrait (les
        // trois modes, double basse résolution comprise).
        let delay = (500.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        let last = ex.frames.saturating_sub(1);
        let (x, y) = match p.mode {
            A2Mode::Hgr => (
                (140u32.saturating_sub(ex.width) / 2) / 7 * 7,
                192u32.saturating_sub(ex.height) / 2,
            ),
            A2Mode::Lgr => (
                40u32.saturating_sub(ex.width) / 2,
                (48u32.saturating_sub(ex.height) / 2) & !1,
            ),
            A2Mode::Dlgr => (
                (80u32.saturating_sub(ex.width) / 2) & !1,
                (48u32.saturating_sub(ex.height) / 2) & !1,
            ),
        };
        let restore = match p.family {
            Family::Call => "POKE 24587,0 : CALL 24579",
            Family::Ampersand => "& 0",
        };
        example_line = Some(prog.line(format!("FOR F = 0 TO {last} : {restore}")));
        let loop_at = example_line.unwrap_or(0);
        prog.line(show(p.family, &x.to_string(), y, true));
        prog.line(format!(
            "FOR T = 1 TO {delay} : NEXT T : NEXT F : GOTO {loop_at}"
        ));
    } else if let Some(ex) = &p.example {
        let delay = (500.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        let last = ex.frames.saturating_sub(1);
        match p.mode {
            A2Mode::Hgr => {
                let x = (140u32.saturating_sub(ex.width) / 2) / 7 * 7;
                let y = 192u32.saturating_sub(ex.height) / 2;
                example_line = Some(prog.line(format!("FOR F = 0 TO {last} : HCOLOR= 0")));
                let loop_at = example_line.unwrap_or(0);
                prog.line(format!(
                    "FOR Z = {y} TO {} : HPLOT {},Z TO {},Z : NEXT Z",
                    y + ex.height - 1,
                    2 * x,
                    2 * (x + ex.width) - 1
                ));
                prog.line(show(p.family, &x.to_string(), y, false));
                prog.line(format!(
                    "FOR T = 1 TO {delay} : NEXT T : NEXT F : GOTO {loop_at}"
                ));
            }
            A2Mode::Lgr => {
                let x = 40u32.saturating_sub(ex.width) / 2;
                let y = (48u32.saturating_sub(ex.height) / 2) & !1;
                example_line = Some(prog.line(format!("FOR F = 0 TO {last} : COLOR= 0")));
                let loop_at = example_line.unwrap_or(0);
                prog.line(format!(
                    "FOR Z = {y} TO {} : HLIN {},{} AT Z : NEXT Z",
                    y + ex.height - 1,
                    x,
                    x + ex.width - 1
                ));
                prog.line(show(p.family, &x.to_string(), y, false));
                prog.line(format!(
                    "FOR T = 1 TO {delay} : NEXT T : NEXT F : GOTO {loop_at}"
                ));
            }
            A2Mode::Dlgr => {
                // Pas de primitive de tracé en double basse résolution :
                // frames côte à côte, sans animation.
                let step = (ex.width + 2).max(2) & !1;
                let y = (48u32.saturating_sub(ex.height) / 2) & !1;
                example_line = Some(prog.line(format!(
                    "FOR F = 0 TO {last} : X = 2 + F * {step} : IF X + {} > 80 THEN {}",
                    ex.width,
                    prog.next_number() + 2 * p.step
                )));
                prog.line(show(p.family, "X", y, false));
                prog.line("NEXT F");
                // Boucle d'attente : à la fin du programme, l'invite de
                // l'Applesoft défilerait la page texte, qui est aussi la
                // page graphique.
                let wait = prog.next_number();
                prog.line(format!("GOTO {wait}"));
            }
        }
    }
    prog.line("END");
    let data_first = prog.next_number();
    let payloads = super::data_payloads(bytes, format);
    prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    if prog.last_number().unwrap_or(0) > 63999 {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de 63 999 : réduire --opt pas ou --opt ligne"
        )));
    }
    let mut text = prog.text();
    text = text.replacen(
        &format!("{check_at} \n"),
        &format!(
            "{check_at} IF S < > C THEN PRINT \"{} \";{data_first} + L * {} : END\n",
            super::basic_ascii(t("ERREUR LIGNE DATA")).to_uppercase(),
            p.step
        ),
        1,
    );
    Ok((text, example_line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprites() -> Vec<SpriteData> {
        vec![SpriteData {
            frames: vec![vec![0x80, 0x80, 0x01, 0x02], vec![0xFF, 0x80, 0x00, 0x05]],
            width: 2,
            height: 1,
        }]
    }

    #[test]
    fn blob_layout() {
        let b = blob(A2Mode::Hgr, &sprites(), 0).unwrap();
        let t = A2B_HGR.len();
        assert_eq!(&b[t..t + 8], &[1, 7, 2, 1, 0, 40, 192, 0]);
        let data = 0x6000 + t as u16 + 16;
        assert_eq!(
            &b[t + 8..t + 16],
            &[data as u8, (data >> 8) as u8, 4, 0, 2, 2, 1, 0]
        );
        assert_eq!(&b[t + 16..], &[0x80, 0x80, 1, 2, 0xFF, 0x80, 0, 5]);
        let l = blob(A2Mode::Dlgr, &sprites(), 0).unwrap();
        assert_eq!(
            &l[A2B_LORES.len()..A2B_LORES.len() + 8],
            &[1, 2, 1, 2, 1, 40, 24, 0]
        );
        // Tampons de fond : en-tête écrit, fiches à zéro après les frames
        // (double basse résolution : deux plans par rangée).
        assert_eq!(slot_size(A2Mode::Hgr, &sprites()), 5 + 2);
        assert_eq!(slot_size(A2Mode::Dlgr, &sprites()), 5 + 4);
        let f = blob(A2Mode::Dlgr, &sprites(), 3).unwrap();
        assert_eq!(f.len(), l.len() + 3 * 9);
        let at = 0x6000 + l.len() as u16;
        assert_eq!(
            &f[A2B_SLOTS_AT..A2B_SLOTS_AT + 5],
            &[at as u8, (at >> 8) as u8, 9, 0, 3]
        );
        assert!(f[l.len()..].iter().all(|&b| b == 0));
        assert_eq!(&l[A2B_SLOTS_AT..A2B_SLOTS_AT + 5], &[0; 5]);
    }

    #[test]
    fn programs() {
        let s = sprites();
        let mut p = Params {
            family: Family::Call,
            mode: A2Mode::Hgr,
            start: 10,
            step: 10,
            data: None,
            example: Some(Example {
                width: 7,
                height: 1,
                frames: 2,
                fps: 10.0,
            }),
            sprites: &s,
            title: "essai",
            slots: 0,
        };
        let g = program(&p).unwrap();
        assert!(g.text.contains("HIMEM: 24576"));
        assert!(g.text.contains("HGR : POKE 49234,0"));
        assert!(
            g.text
                .contains("POKE 24586,F : POKE 24587,255 : CALL 24576")
        );
        assert!(g.text.contains("HPLOT 126,Z TO 139,Z"));
        assert!(!g.text.contains("POKE 1013"));
        assert!(g.text.lines().all(|l| l.len() < 239));
        assert_eq!(g.text, g.text.to_uppercase());
        p.family = Family::Ampersand;
        p.mode = A2Mode::Lgr;
        p.data = Some(DataFormat::Decimal);
        let g = program(&p).unwrap();
        assert!(
            g.text
                .contains("POKE 1013,76 : POKE 1014,12 : POKE 1015,96")
        );
        assert!(g.text.contains("& 0,16,22,F"));
        assert!(g.text.contains("HLIN 16,22 AT Z"));
        assert!(g.text.contains("READ K : S = 0"));
        p.mode = A2Mode::Dlgr;
        let g = program(&p).unwrap();
        assert!(g.text.contains("POKE 49165,0 : POKE 49246,0"));
        assert!(g.text.contains("& 0,X,22,F"));
        // Fond sauvegardé : tampon remis à zéro, restauration puis
        // affichage avec sauvegarde, dans les trois modes.
        p.slots = 2;
        let g = program(&p).unwrap();
        assert!(g.text.contains("FOR I = 0 TO 1 : POKE "));
        assert!(g.text.contains(": & 0\n"));
        assert!(g.text.contains("& 0,36,22,F,0"));
        assert!(!g.text.contains("POKE 49246,0\nFOR F"));
        p.family = Family::Call;
        p.mode = A2Mode::Hgr;
        let g = program(&p).unwrap();
        assert!(g.text.contains("POKE 24587,0 : CALL 24579"));
        assert!(g.text.contains("POKE 24586,F : POKE 24587,0 : CALL 24576"));
        assert!(!g.text.contains("HPLOT"));
        p.slots = 0;
        // Programme trop long pour la haute résolution.
        let big = vec![SpriteData {
            frames: vec![vec![0; 1000]; 4],
            width: 10,
            height: 50,
        }];
        p.mode = A2Mode::Hgr;
        p.sprites = &big;
        assert!(program(&p).is_err());
    }

    /// Les deux variantes (haute résolution, basse et double basse
    /// résolution) correspondent à vasm (`VASM6502`, `PATH` ou
    /// `~/Logiciels/vbcc/bin/vasm6502_oldstyle`).
    #[test]
    fn code_matches_vasm() {
        let vasm = std::env::var_os("VASM6502")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::process::Command::new("vasm6502_oldstyle")
                    .arg("-v")
                    .output()
                    .ok()
                    .map(|_| "vasm6502_oldstyle".into())
            })
            .or_else(|| {
                std::env::var("HOME")
                    .map(|h| std::path::Path::new(&h).join("Logiciels/vbcc/bin/vasm6502_oldstyle"))
                    .ok()
                    .filter(|p| p.exists())
            });
        let Some(vasm) = vasm else {
            eprintln!("vasm6502_oldstyle absent : code non comparé");
            return;
        };
        let dir = std::env::temp_dir().join(format!("a2b-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (label, lo, hi, routine, want) in [
            (
                "a2_draw_masked",
                "a2_lo",
                "a2_hi",
                crate::asm::a2_draw_routine(),
                &A2B_HGR[..],
            ),
            (
                "a2_lores_draw",
                "a2_txt_lo",
                "a2_txt_hi",
                crate::asm::a2_lores_routine(),
                &A2B_LORES[..],
            ),
        ] {
            std::fs::write(
                dir.join("b.s"),
                format!(
                    "        org $6000\n{A2B_STUB}a2b_draw equ {label}\na2b_rowlo equ {lo}\na2b_rowhi equ {hi}\n{routine}a2b_table:\n"
                ),
            )
            .unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-Fbin", "-o", "b.bin", "b.s"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
            assert_eq!(
                std::fs::read(dir.join("b.bin")).unwrap(),
                want.to_vec(),
                "{label}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
