//! Oric Atmos : programmes BASIC — famille A (`CALL B` et paramètres par
//! `POKE`) et famille B (instruction `!` : `! sprite,x,y,frame`).
//!
//! Le bloc (préambule [`OB_STUB`], routine `oric_draw_masked` de
//! `oric-asm`, table des sprites, frames masquées au format `oric-hires`,
//! puis tampons de fond) est placé **juste sous `$9800`**, où commence le
//! jeu de caractères en mode HIRES, à une adresse alignée sur une page
//! choisie à l'export ; `HIMEM` le protège. Le code est assemblé en
//! [`CODE_ORG`] ; l'export ajoute le décalage de page aux octets de poids
//! fort listés dans [`OB_RELOC`] (les poids faibles ne changent pas, la
//! base étant alignée).
//!
//! - famille A : `POKE B+6,sprite : POKE B+7,x : POKE B+8,y : POKE
//!   B+9,frame : POKE B+10,tampon : CALL B` (tampon 255 : sans sauvegarde
//!   du fond) ; `CALL B+3` restaure le fond du tampon `B+10` ;
//! - famille B : `DOKE 757,B+11` dirige le vecteur `!` (`$02F5`) vers le
//!   préambule ; `! sprite,x,y,frame` affiche, `! sprite,x,y,frame,tampon`
//!   sauve le fond puis affiche, `! tampon` restaure. La routine lit ses
//!   paramètres par les sous-programmes de la ROM BASIC 1.1 (évaluation
//!   d'un octet `$D8C8`, virgule obligatoire `$D065`) : la famille B
//!   demande un **Atmos**.
//!
//! x : point 0–239, ramené au multiple de 6 inférieur (cellule HIRES) ;
//! y : ligne 0–199. Un sprite qui sortirait de l'écran n'est pas dessiné,
//! un sprite ou une frame hors table non plus. Les couleurs sont celles des
//! attributs de la ligne (après `HIRES` : encre blanche, papier noir ;
//! `INK` et `PAPER` écrivent leurs attributs dans les cellules 0 et 1,
//! qu'un sprite ne doit pas recouvrir). Interruptions masquées pendant
//! l'appel, page zéro `$F0–$FB` sauvegardée puis restaurée.
//!
//! Le programme est livré en texte (`.bas`, majuscules, lignes d'au plus
//! 78 caractères : le tampon de saisie de la ROM en compte 79) et en
//! cassette `.tap` tokenisée qui se lance seule après `CLOAD ""`
//! ([`crate::native::oric_tap`]). Références : `[oric-basic]` dans
//! `docs/hardware/verification.md` (ROM BASIC 1.1 désassemblée, symboles
//! d'Oricutron) ; vérification dans Oricutron (`sprite-verify oric-basic`).

use super::{DataFormat, Program};
use crate::error::FormatError;
use crate::native::oric_tap;
use sprite_i18n::{t, tr};

/// Source vasm (`vasm6502_oldstyle`) du préambule, suivie de la routine
/// `oric_draw_masked` ([`crate::asm::ORIC_DRAW_MASKED`]) et de l'étiquette
/// `ob_table`.
pub const OB_STUB: &str = r#"; ob : sprites de l'Oric Atmos depuis le BASIC (bloc sous $9800, HIMEM).
;   CPU 6502, vasm6502_oldstyle. Bloc aligné sur une page, relogé à
;   l'export (octets de poids fort des adresses internes).
;   CALL B : paramètres POKE B+6 sprite, B+7 x (points 0-239, ramené au
;   multiple de 6 inférieur), B+8 y (lignes 0-199), B+9 frame, B+10 tampon
;   de fond (255 : sans sauvegarde) ; CALL B+3 : restaure le tampon B+10.
;   Vecteur ! ($02F5) vers ob_bang (B+11), ROM BASIC 1.1 : ! tampon
;   (restaure), ! n,x,y,f (affiche), ! n,x,y,f,tampon (sauve puis affiche).
;   Interruptions masquées pendant l'appel ; page zéro $F0-$FB sauvegardée
;   puis restaurée.
;   Table (ob_table) : nombre de sprites, puis 8 octets par sprite :
;   données (16 bits), taille d'une frame (16 bits), frames, largeur en
;   cellules, hauteur en lignes, 0.
ob_entry:
        jmp ob_call             ; CALL B : affiche
        jmp ob_erase            ; CALL B+3 : restaure le fond
ob_par:
        byte 0,0,0,0,255        ; sprite, x, y, frame, tampon
ob_bang:                        ; ! tampon | ! sprite,x,y,frame[,tampon]
        jsr $D8C8               ; octet -> X, A = caractère suivant (CHRGOT)
        cmp #','
        beq ob_b4
        stx ob_par+4            ; ! tampon : restauration
        jmp ob_erase
ob_b4:  stx ob_par
        jsr $D065               ; virgule obligatoire
        jsr $D8C8
        stx ob_par+1            ; x
        jsr $D065
        jsr $D8C8
        stx ob_par+2            ; y
        jsr $D065
        jsr $D8C8
        stx ob_par+3            ; frame
        ldx #255                ; sans sauvegarde...
        cmp #','
        bne ob_b5
        jsr $D065               ; ... sauf « ,tampon »
        jsr $D8C8
ob_b5:  stx ob_par+4
ob_call:
        php
        sei
        jsr ob_zsave
        jsr ob_show
        jmp ob_end
ob_erase:
        php
        sei
        jsr ob_zsave
        jsr ob_restore
ob_end: jsr ob_zrest
        plp
        rts
ob_zsave:                       ; page zéro $F0-$FB -> ob_save
        ldx #11
ob_sv:  lda $F0,x
        sta ob_save,x
        dex
        bpl ob_sv
        rts
ob_zrest:
        ldx #11
ob_rs:  lda ob_save,x
        sta $F0,x
        dex
        bpl ob_rs
        rts
ob_save:
        byte 0,0,0,0,0,0,0,0,0,0,0,0
ob_r0:  rts
ob_show:
        lda ob_par+4            ; tampon de fond
        jsr ob_slot
        lda #0
        bcs ob_sans
        lda #1
ob_sans:
        sta ob_use
        lda $F8
        sta ob_cur
        lda $F9
        sta ob_cur+1
        lda ob_par              ; sprite
        cmp ob_table
        bcs ob_r0
        asl
        asl
        asl
        tax                     ; 8 × sprite
        lda ob_par+3            ; frame
        cmp ob_table+5,x
        bcs ob_r0
        lda ob_table+1,x        ; données de la frame 0
        sta $F0
        lda ob_table+2,x
        sta $F1
        ldy ob_par+3
        beq ob_pos
ob_mul: clc
        lda $F0
        adc ob_table+3,x
        sta $F0
        lda $F1
        adc ob_table+4,x
        sta $F1
        dey
        bne ob_mul
ob_pos: lda ob_par+1            ; cellule = x / 6
        ldy #0
ob_div: cmp #6
        bcc ob_q
        sbc #6
        iny
        bne ob_div
ob_q:   sty $FA
        tya
        clc
        adc ob_table+6,x        ; + largeur
        cmp #41
        bcs ob_ret              ; au-delà de la cellule 39
        lda ob_par+2
        clc
        adc ob_table+7,x        ; + hauteur
        bcs ob_ret
        cmp #201
        bcs ob_ret              ; au-delà de la ligne 199
        lda ob_table+6,x
        sta $F4
        lda ob_table+7,x
        sta $F5
        lda ob_par+2            ; $F2/$F3 = $A000 + 40 × y + cellule
        sta $FB
        lda #0
        sta $F3
        lda $FB
        asl
        rol $F3
        asl
        rol $F3                 ; 4y
        clc
        adc $FB
        bcc ob_a5
        inc $F3                 ; 5y
ob_a5:  asl
        rol $F3
        asl
        rol $F3
        asl
        rol $F3                 ; 40y
        clc
        adc $FA
        sta $F2
        lda $F3
        adc #$A0
        sta $F3
        lda ob_use
        beq ob_go
        jsr ob_bsave            ; fond sous le sprite -> tampon
ob_go:  jmp oric_draw_masked
ob_ret: rts
; ob_slot : A = n° de tampon -> $F8/$F9 = sa fiche ; retenue si n° >= nombre.
ob_slot:
        cmp ob_nslots
        bcs ob_sx
        tax
        lda ob_slots
        sta $F8
        lda ob_slots+1
        sta $F9
        cpx #0
        beq ob_sok
ob_sm:  clc
        lda $F8
        adc ob_slotsize
        sta $F8
        lda $F9
        adc ob_slotsize+1
        sta $F9
        dex
        bne ob_sm
ob_sok: clc
ob_sx:  rts
; ob_bsave : fiche (ob_cur) = indicateur, adresse écran ($F2/$F3),
;   largeur, hauteur ($F4, $F5), puis les octets recouverts.
ob_bsave:
        lda ob_cur
        sta $F8
        lda ob_cur+1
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
        jmp ob_copy
; ob_restore : remet le fond du tampon demandé, puis le libère.
ob_restore:
        lda ob_par+4
        jsr ob_slot
        bcs ob_rx
        ldy #0
        lda ($F8),y
        beq ob_rx               ; rien de sauvegardé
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
        lda #0                  ; tampon -> écran
        jmp ob_copy
ob_rx:  rts
; ob_copy : A = sens (1 : écran -> tampon), $F8/$F9 = fiche ; copie $F5
;   lignes de $F4 octets à partir de $F2/$F3 (pas de 40 octets) ;
;   $F2/$F3 sont conservés.
ob_copy:
        sta ob_dir
        lda $F2
        pha
        lda $F3
        pha
        clc
        lda $F8
        adc #5
        sta $F8
        bcc ob_c0
        inc $F9
ob_c0:  lda $F5
        sta ob_cnt
ob_cl:  ldy #0
ob_cb:  lda ob_dir
        beq ob_cr
        lda ($F2),y
        sta ($F8),y
        jmp ob_cn
ob_cr:  lda ($F8),y
        sta ($F2),y
ob_cn:  iny
        cpy $F4
        bne ob_cb
        clc
        lda $F8
        adc $F4
        sta $F8
        bcc ob_c1
        inc $F9
ob_c1:  clc
        lda $F2
        adc #40
        sta $F2
        bcc ob_c2
        inc $F3
ob_c2:  dec ob_cnt
        bne ob_cl
        pla
        sta $F3
        pla
        sta $F2
        rts
ob_cur:
        byte 0,0
ob_use:
        byte 0
ob_dir:
        byte 0
ob_cnt:
        byte 0
ob_slots:                       ; adresse des tampons (écrite à l'export)
        byte 0,0
ob_slotsize:                    ; taille d'une fiche
        byte 0,0
ob_nslots:                      ; nombre de tampons
        byte 0
"#;

/// Adresse d'assemblage de [`OB_CODE`].
pub const CODE_ORG: u16 = 0x8000;

/// Préambule et `oric_draw_masked` assemblés en [`CODE_ORG`].
pub const OB_CODE: [u8; 590] = [
    0x4C, 0x45, 0x80, 0x4C, 0x50, 0x80, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x20, 0xC8, 0xD8, 0xC9, 0x2C,
    0xF0, 0x06, 0x8E, 0x0A, 0x80, 0x4C, 0x50, 0x80, 0x8E, 0x06, 0x80, 0x20, 0x65, 0xD0, 0x20, 0xC8,
    0xD8, 0x8E, 0x07, 0x80, 0x20, 0x65, 0xD0, 0x20, 0xC8, 0xD8, 0x8E, 0x08, 0x80, 0x20, 0x65, 0xD0,
    0x20, 0xC8, 0xD8, 0x8E, 0x09, 0x80, 0xA2, 0xFF, 0xC9, 0x2C, 0xD0, 0x06, 0x20, 0x65, 0xD0, 0x20,
    0xC8, 0xD8, 0x8E, 0x0A, 0x80, 0x08, 0x78, 0x20, 0x5D, 0x80, 0x20, 0x80, 0x80, 0x4C, 0x58, 0x80,
    0x08, 0x78, 0x20, 0x5D, 0x80, 0x20, 0x87, 0x81, 0x20, 0x68, 0x80, 0x28, 0x60, 0xA2, 0x0B, 0xB5,
    0xF0, 0x9D, 0x73, 0x80, 0xCA, 0x10, 0xF8, 0x60, 0xA2, 0x0B, 0xBD, 0x73, 0x80, 0x95, 0xF0, 0xCA,
    0x10, 0xF8, 0x60, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x60,
    0xAD, 0x0A, 0x80, 0x20, 0x36, 0x81, 0xA9, 0x00, 0xB0, 0x02, 0xA9, 0x01, 0x8D, 0x07, 0x82, 0xA5,
    0xF8, 0x8D, 0x05, 0x82, 0xA5, 0xF9, 0x8D, 0x06, 0x82, 0xAD, 0x06, 0x80, 0xCD, 0x4E, 0x82, 0xB0,
    0xDE, 0x0A, 0x0A, 0x0A, 0xAA, 0xAD, 0x09, 0x80, 0xDD, 0x53, 0x82, 0xB0, 0xD2, 0xBD, 0x4F, 0x82,
    0x85, 0xF0, 0xBD, 0x50, 0x82, 0x85, 0xF1, 0xAC, 0x09, 0x80, 0xF0, 0x12, 0x18, 0xA5, 0xF0, 0x7D,
    0x51, 0x82, 0x85, 0xF0, 0xA5, 0xF1, 0x7D, 0x52, 0x82, 0x85, 0xF1, 0x88, 0xD0, 0xEE, 0xAD, 0x07,
    0x80, 0xA0, 0x00, 0xC9, 0x06, 0x90, 0x05, 0xE9, 0x06, 0xC8, 0xD0, 0xF7, 0x84, 0xFA, 0x98, 0x18,
    0x7D, 0x54, 0x82, 0xC9, 0x29, 0xB0, 0x4E, 0xAD, 0x08, 0x80, 0x18, 0x7D, 0x55, 0x82, 0xB0, 0x45,
    0xC9, 0xC9, 0xB0, 0x41, 0xBD, 0x54, 0x82, 0x85, 0xF4, 0xBD, 0x55, 0x82, 0x85, 0xF5, 0xAD, 0x08,
    0x80, 0x85, 0xFB, 0xA9, 0x00, 0x85, 0xF3, 0xA5, 0xFB, 0x0A, 0x26, 0xF3, 0x0A, 0x26, 0xF3, 0x18,
    0x65, 0xFB, 0x90, 0x02, 0xE6, 0xF3, 0x0A, 0x26, 0xF3, 0x0A, 0x26, 0xF3, 0x0A, 0x26, 0xF3, 0x18,
    0x65, 0xFA, 0x85, 0xF2, 0xA5, 0xF3, 0x69, 0xA0, 0x85, 0xF3, 0xAD, 0x07, 0x82, 0xF0, 0x03, 0x20,
    0x5E, 0x81, 0x4C, 0x0F, 0x82, 0x60, 0xCD, 0x0E, 0x82, 0xB0, 0x22, 0xAA, 0xAD, 0x0A, 0x82, 0x85,
    0xF8, 0xAD, 0x0B, 0x82, 0x85, 0xF9, 0xE0, 0x00, 0xF0, 0x12, 0x18, 0xA5, 0xF8, 0x6D, 0x0C, 0x82,
    0x85, 0xF8, 0xA5, 0xF9, 0x6D, 0x0D, 0x82, 0x85, 0xF9, 0xCA, 0xD0, 0xEE, 0x18, 0x60, 0xAD, 0x05,
    0x82, 0x85, 0xF8, 0xAD, 0x06, 0x82, 0x85, 0xF9, 0xA0, 0x00, 0xA9, 0x01, 0x91, 0xF8, 0xC8, 0xA5,
    0xF2, 0x91, 0xF8, 0xC8, 0xA5, 0xF3, 0x91, 0xF8, 0xC8, 0xA5, 0xF4, 0x91, 0xF8, 0xC8, 0xA5, 0xF5,
    0x91, 0xF8, 0xA9, 0x01, 0x4C, 0xB3, 0x81, 0xAD, 0x0A, 0x80, 0x20, 0x36, 0x81, 0xB0, 0x23, 0xA0,
    0x00, 0xB1, 0xF8, 0xF0, 0x1D, 0xA9, 0x00, 0x91, 0xF8, 0xC8, 0xB1, 0xF8, 0x85, 0xF2, 0xC8, 0xB1,
    0xF8, 0x85, 0xF3, 0xC8, 0xB1, 0xF8, 0x85, 0xF4, 0xC8, 0xB1, 0xF8, 0x85, 0xF5, 0xA9, 0x00, 0x4C,
    0xB3, 0x81, 0x60, 0x8D, 0x08, 0x82, 0xA5, 0xF2, 0x48, 0xA5, 0xF3, 0x48, 0x18, 0xA5, 0xF8, 0x69,
    0x05, 0x85, 0xF8, 0x90, 0x02, 0xE6, 0xF9, 0xA5, 0xF5, 0x8D, 0x09, 0x82, 0xA0, 0x00, 0xAD, 0x08,
    0x82, 0xF0, 0x07, 0xB1, 0xF2, 0x91, 0xF8, 0x4C, 0xDE, 0x81, 0xB1, 0xF8, 0x91, 0xF2, 0xC8, 0xC4,
    0xF4, 0xD0, 0xEB, 0x18, 0xA5, 0xF8, 0x65, 0xF4, 0x85, 0xF8, 0x90, 0x02, 0xE6, 0xF9, 0x18, 0xA5,
    0xF2, 0x69, 0x28, 0x85, 0xF2, 0x90, 0x02, 0xE6, 0xF3, 0xCE, 0x09, 0x82, 0xD0, 0xCE, 0x68, 0x85,
    0xF3, 0x68, 0x85, 0xF2, 0x60, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xA5,
    0xF5, 0x85, 0xF6, 0x18, 0xA5, 0xF0, 0x65, 0xF4, 0x85, 0xF8, 0xA5, 0xF1, 0x69, 0x00, 0x85, 0xF9,
    0xA0, 0x00, 0xB1, 0xF2, 0x31, 0xF0, 0x11, 0xF8, 0x91, 0xF2, 0xC8, 0xC4, 0xF4, 0xD0, 0xF3, 0x18,
    0xA5, 0xF8, 0x65, 0xF4, 0x85, 0xF0, 0xA5, 0xF9, 0x69, 0x00, 0x85, 0xF1, 0x18, 0xA5, 0xF2, 0x69,
    0x28, 0x85, 0xF2, 0xA5, 0xF3, 0x69, 0x00, 0x85, 0xF3, 0xC6, 0xF6, 0xD0, 0xC6, 0x60,
];

/// Positions, dans [`OB_CODE`], des octets de poids fort des adresses
/// internes (à augmenter du décalage de page de la base).
pub const OB_RELOC: [u16; 57] = [
    2, 5, 20, 23, 26, 35, 44, 53, 68, 73, 76, 79, 84, 87, 90, 99, 108, 130, 133, 142, 147, 152,
    155, 158, 167, 170, 175, 180, 185, 193, 200, 208, 226, 233, 237, 246, 251, 256, 300, 305, 308,
    312, 318, 323, 335, 342, 352, 357, 390, 393, 396, 433, 437, 459, 464, 473, 507,
];

/// Position, dans [`OB_CODE`], de l'en-tête des tampons de fond écrit à
/// l'export : adresse des tampons (mot), taille d'une fiche (mot), nombre
/// (octet). Fiche : indicateur, adresse écran (mot), largeur en cellules,
/// hauteur, puis les octets recouverts.
pub const OB_SLOTS_AT: usize = 0x20A;

/// Déplacement du point d'entrée de l'instruction `!` (`B+11`).
pub const OB_BANG: u16 = 11;

/// Fin (exclue) du bloc : `$9800`, début du jeu de caractères en HIRES.
pub const BLOCK_END: u16 = 0x9800;

/// Vecteur de l'instruction `!` dans la ROM BASIC 1.1.
pub const BANG_VECTOR: u16 = 0x02F5;

/// Famille de programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Famille A : `POKE` des paramètres puis `CALL B`.
    Call,
    /// Famille B : instruction `!` (Atmos).
    Bang,
}

/// Données d'un sprite : frames au format `oric-hires`, dimensions.
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Frames (masques et données de chaque ligne).
    pub frames: Vec<Vec<u8>>,
    /// Largeur en cellules de 6 points.
    pub cells: u8,
    /// Hauteur en lignes.
    pub height: u8,
}

/// Taille d'une fiche de tampon de fond.
pub fn slot_size(sprites: &[SpriteData]) -> usize {
    let w = sprites
        .iter()
        .map(|s| usize::from(s.cells))
        .max()
        .unwrap_or(0);
    let h = sprites
        .iter()
        .map(|s| usize::from(s.height))
        .max()
        .unwrap_or(0);
    5 + w * h
}

/// Bloc complet et son adresse : code relogé, table, frames, puis `slots`
/// tampons de fond mis à zéro (non chargés par les `DATA`).
///
/// # Erreurs
/// Aucun sprite ou plus de 31, aucune frame ou plus de 255, dimensions hors
/// de l'écran, frame de taille incohérente, bloc trop gros pour la mémoire.
pub fn blob(sprites: &[SpriteData], slots: u8) -> Result<(u16, Vec<u8>), FormatError> {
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
        if s.cells == 0 || s.cells > 40 || s.height == 0 || s.height > 200 {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} : {} cellule(s) × {} ligne(s) hors de l'écran HIRES",
                s.cells,
                s.height
            )));
        }
        let size = 2 * usize::from(s.cells) * usize::from(s.height);
        if s.frames.iter().any(|f| f.len() != size) {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} : frame de taille différente de {size} octets"
            )));
        }
    }
    let size = slot_size(sprites);
    let table = 1 + 8 * sprites.len();
    let frames: usize = sprites.iter().flat_map(|s| &s.frames).map(Vec::len).sum();
    let len = OB_CODE.len() + table + frames + usize::from(slots) * size;
    let room = usize::from(BLOCK_END - oric_tap::BASIC_START);
    if len >= room {
        return Err(FormatError::Unsupported(tr!(
            "bloc de {len} octets : trop gros pour la mémoire de l'Oric (réduire frames ou sprites)"
        )));
    }
    let base = (usize::from(BLOCK_END) - len) & !0xFF;
    let mut out = OB_CODE.to_vec();
    // Décalage de page, modulo 256 : la base peut être sous CODE_ORG
    // (bloc de plus de 6 Kio).
    let shift = ((base >> 8) as u8).wrapping_sub((CODE_ORG >> 8) as u8);
    for &at in &OB_RELOC {
        let b = &mut out[usize::from(at)];
        *b = b.wrapping_add(shift);
    }
    out.push(sprites.len() as u8);
    let mut data = base + OB_CODE.len() + table;
    for s in sprites {
        let fsize = 2 * u16::from(s.cells) * u16::from(s.height);
        out.extend((data as u16).to_le_bytes());
        out.extend(fsize.to_le_bytes());
        out.extend([s.frames.len() as u8, s.cells, s.height, 0]);
        data += s.frames.len() * usize::from(fsize);
    }
    for f in sprites.iter().flat_map(|s| &s.frames) {
        out.extend_from_slice(f);
    }
    if slots > 0 {
        let at = (base + out.len()) as u16;
        out[OB_SLOTS_AT..OB_SLOTS_AT + 2].copy_from_slice(&at.to_le_bytes());
        out[OB_SLOTS_AT + 2..OB_SLOTS_AT + 4].copy_from_slice(&(size as u16).to_le_bytes());
        out[OB_SLOTS_AT + 4] = slots;
        out.resize(out.len() + usize::from(slots) * size, 0);
    }
    Ok((base as u16, out))
}

/// Exemple : premier sprite animé au centre de l'écran.
#[derive(Debug, Clone, Copy)]
pub struct Example {
    /// Largeur en points (multiple de 6).
    pub width: u32,
    /// Hauteur en lignes.
    pub height: u32,
    /// Frames du premier sprite.
    pub frames: u32,
    /// Images par seconde (`WAIT`, en centièmes de seconde).
    pub fps: f32,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Famille.
    pub family: Family,
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Forme imposée des `DATA` (`None` : la plus courte une fois tokenisée).
    pub data: Option<DataFormat>,
    /// Exemple éventuel.
    pub example: Option<Example>,
    /// Sprites.
    pub sprites: &'a [SpriteData],
    /// Titre (commentaire et nom de la cassette).
    pub title: &'a str,
    /// Nombre de tampons de fond (0 : pas de sauvegarde).
    pub slots: u8,
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte du programme (majuscules, fins de ligne `\n`).
    pub text: String,
    /// Cassette `.tap` (programme tokenisé, lancement automatique).
    pub tap: Vec<u8>,
    /// Forme des `DATA` retenue.
    pub data: DataFormat,
    /// Taille du programme tokenisé.
    pub program_len: usize,
    /// Taille du programme tokenisé avec l'autre forme.
    pub other_len: usize,
    /// Adresse du bloc.
    pub base: u16,
    /// Taille du bloc (tampons compris).
    pub blob_len: usize,
    /// Tampons de fond : adresse et taille d'une fiche.
    pub slots_at: Option<(u16, usize)>,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
}

/// Longueur maximale d'une ligne (numéro compris) : le tampon de saisie
/// de la ROM (`$35`) accepte 79 caractères, le 79ᵉ étant refusé.
pub const MAX_LINE_LEN: usize = 78;

/// Programme complet.
///
/// # Erreurs
/// Bloc refusé par [`blob`], programme qui atteindrait le bloc, numéros de
/// ligne au-delà de 63 999.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let (base, full) = blob(p.sprites, p.slots)?;
    let size = slot_size(p.sprites);
    let loaded = full.len() - usize::from(p.slots) * size;
    let bytes = &full[..loaded];
    let slots_at = (p.slots > 0).then_some((base + loaded as u16, size));
    let build = |format| -> Result<(String, Option<u32>, Vec<u8>), FormatError> {
        let (text, line) = text(p, base, bytes, full.len(), slots_at, format)?;
        let tokens = oric_tap::tokenize(&text)?;
        Ok((text, line, tokens))
    };
    let hex = build(DataFormat::Hex)?;
    let dec = build(DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.2.len() <= dec.2.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let ((text, example_line, tokens), other_len) = match chosen {
        DataFormat::Hex => (hex, dec.2.len()),
        DataFormat::Decimal => (dec, hex.2.len()),
    };
    // Variables (une quinzaine, 7 octets chacune) et chaînes (sous HIMEM) :
    // marge de 512 octets.
    let end = usize::from(oric_tap::BASIC_START) + tokens.len() + 512;
    if end > usize::from(base) {
        return Err(FormatError::Unsupported(tr!(
            "programme de {} octets (tokenisé) : il atteindrait le bloc en #{base:04X} ; réduire le nombre de frames (--opt frames=) ou de sprites, ou choisir data=hex",
            tokens.len()
        )));
    }
    let name: String = super::ascii_text(p.title)
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-')
        .take(16)
        .collect();
    let tap = oric_tap::basic_tap(name.trim(), &tokens, true);
    Ok(Generated {
        text,
        tap,
        data: chosen,
        program_len: tokens.len(),
        other_len,
        base,
        blob_len: full.len(),
        slots_at,
        example_line,
    })
}

/// Instruction d'affichage du sprite 0 à la frame `F` en (`x`, `y`)
/// (tampon de fond 0 si `save`).
fn show(family: Family, x: u32, y: u32, save: bool) -> String {
    match family {
        Family::Call => format!(
            "POKE B+6,0:POKE B+7,{x}:POKE B+8,{y}:POKE B+9,F:POKE B+10,{}:CALL B",
            if save { 0 } else { 255 }
        ),
        Family::Bang => {
            if save {
                format!("! 0,{x},{y},F,0")
            } else {
                format!("! 0,{x},{y},F")
            }
        }
    }
}

fn text(
    p: &Params<'_>,
    base: u16,
    bytes: &[u8],
    full_len: usize,
    slots_at: Option<(u16, usize)>,
    format: DataFormat,
) -> Result<(String, Option<u32>), FormatError> {
    let mut prog = Program::new(p.start, p.step);
    let title: String = super::ascii_text(p.title)
        .to_uppercase()
        .chars()
        .take(64)
        .collect();
    prog.line(format!("REM {title}"));
    match p.family {
        Family::Call => {
            prog.line(t("REM FAMILLE A : POKE B+6,SPRITE:POKE B+7,X").to_uppercase());
            prog.line(t("REM POKE B+8,Y:POKE B+9,FRAME:POKE B+10,TAMPON").to_uppercase());
            prog.line(t("REM CALL B (TAMPON 255 : SANS FOND)").to_uppercase());
            if slots_at.is_some() {
                prog.line(t("REM FOND : POKE B+10,TAMPON:CALL B+3 LE RESTAURE").to_uppercase());
            }
        }
        Family::Bang => {
            prog.line(t("REM FAMILLE B (ATMOS) : ! SPRITE,X,Y,FRAME").to_uppercase());
            if slots_at.is_some() {
                prog.line(t("REM ! SPRITE,X,Y,FRAME,TAMPON SAUVE LE FOND").to_uppercase());
                prog.line(t("REM ! TAMPON LE RESTAURE").to_uppercase());
            }
        }
    }
    prog.line(
        tr!("REM X 0-239 (PAR 6), Y 0-199 ; BLOC DE {full_len} OCTETS EN {base}").to_uppercase(),
    );
    prog.line(format!("HIMEM {}", base - 1));
    prog.line("HIRES");
    prog.line(format!("B={base}:A=B:READ N"));
    prog.line("FOR L=1 TO N");
    match format {
        DataFormat::Hex => {
            prog.line("READ D$,C:S=0:FOR I=1 TO LEN(D$) STEP 2");
            prog.line("H=ASC(MID$(D$,I,1))-48:H=H-7*ABS(H>9)");
            prog.line("G=ASC(MID$(D$,I+1,1))-48:G=G-7*ABS(G>9)");
            prog.line("V=16*H+G:POKE A,V:A=A+1:S=S+V:NEXT I");
        }
        DataFormat::Decimal => {
            prog.line("READ K:S=0:FOR I=1 TO K:READ V:POKE A,V:A=A+1");
            prog.line("S=S+V:NEXT I:READ C");
        }
    }
    prog.line(format!(
        "IF S<>C THEN PRINT \"{}\";L:STOP",
        super::basic_ascii(t("ERREUR DATA")).to_uppercase()
    ));
    prog.line("NEXT L");
    if p.family == Family::Bang {
        prog.line(format!("DOKE {BANG_VECTOR},B+{OB_BANG}"));
    }
    if let Some((at, size)) = slots_at {
        prog.line(format!(
            "FOR I=0 TO {}:POKE {at}+I*{size},0:NEXT I",
            p.slots - 1
        ));
    }
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let delay = (100.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        let last = ex.frames.saturating_sub(1);
        let x = 240u32.saturating_sub(ex.width) / 2 / 6 * 6;
        let y = 200u32.saturating_sub(ex.height) / 2;
        let erase = match (slots_at.is_some(), p.family) {
            // Tampon 0 : restaure ce que la frame précédente recouvrait.
            (true, Family::Call) => "POKE B+10,0:CALL B+3".to_owned(),
            (true, Family::Bang) => "! 0".to_owned(),
            // Sans tampon : la zone est remise au papier (octets $40).
            (false, _) => format!("CURSET {x},{y},3:FILL {},{},64", ex.height, ex.width / 6),
        };
        let first = prog.line(format!("FOR F=0 TO {last}:{erase}"));
        example_line = Some(first);
        prog.line(show(p.family, x, y, slots_at.is_some()));
        prog.line(format!("WAIT {delay}:NEXT F:GOTO {first}"));
    }
    prog.line("END");
    let payloads = super::data_payloads_per_line(
        bytes,
        format,
        match format {
            DataFormat::Hex => 28,
            DataFormat::Decimal => 14,
        },
    );
    prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    if prog.last_number().unwrap_or(0) > oric_tap::MAX_LINE {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de {} (réduire --opt ligne= ou --opt pas=)",
            oric_tap::MAX_LINE
        )));
    }
    Ok((prog.text(), example_line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprites() -> Vec<SpriteData> {
        vec![SpriteData {
            frames: vec![vec![0x80, 0x9F, 0x7F, 0x60], vec![0xBF, 0x80, 0x40, 0x7F]],
            cells: 2,
            height: 1,
        }]
    }

    #[test]
    fn blob_layout_and_relocation() {
        let (base, b) = blob(&sprites(), 0).unwrap();
        let t = OB_CODE.len();
        assert_eq!(b.len(), t + 9 + 8);
        assert_eq!(base, 0x9500);
        assert_eq!(base % 256, 0);
        assert!(usize::from(base) + b.len() <= usize::from(BLOCK_END));
        let data = base + t as u16 + 9;
        assert_eq!(
            &b[t..t + 9],
            &[1, data as u8, (data >> 8) as u8, 4, 0, 2, 2, 1, 0]
        );
        assert_eq!(
            &b[t + 9..],
            &[0x80, 0x9F, 0x7F, 0x60, 0xBF, 0x80, 0x40, 0x7F]
        );
        // Premier saut : jmp ob_call, poids fort relogé de $80 à $95.
        assert_eq!(b[0], 0x4C);
        assert_eq!(b[2], OB_CODE[2] + 0x15);
        assert_eq!(b[1], OB_CODE[1]);
        // Tampons : en-tête écrit, fiches à zéro après les frames.
        assert_eq!(slot_size(&sprites()), 5 + 2);
        let (base3, f) = blob(&sprites(), 3).unwrap();
        assert_eq!(f.len(), b.len() + 21);
        let at = base3 + b.len() as u16;
        assert_eq!(
            &f[OB_SLOTS_AT..OB_SLOTS_AT + 5],
            &[at as u8, (at >> 8) as u8, 7, 0, 3]
        );
        assert!(f[b.len()..].iter().all(|&x| x == 0));
        assert_eq!(&b[OB_SLOTS_AT..OB_SLOTS_AT + 5], &[0; 5]);
        // Refus.
        assert!(blob(&[], 0).is_err());
        let bad = vec![SpriteData {
            frames: vec![vec![0; 3]],
            cells: 2,
            height: 1,
        }];
        assert!(blob(&bad, 0).is_err());
        let wide = vec![SpriteData {
            frames: vec![vec![0; 82]],
            cells: 41,
            height: 1,
        }];
        assert!(blob(&wide, 0).is_err());
        // Bloc de plus de 6 Kio : base sous CODE_ORG, poids forts relogés
        // vers le bas.
        let large = vec![SpriteData {
            frames: vec![vec![0x80; 3200]; 2],
            cells: 20,
            height: 80,
        }];
        let (lb, l) = blob(&large, 1).unwrap();
        assert!(lb < CODE_ORG);
        assert_eq!(l[2], OB_CODE[2] - ((CODE_ORG - lb) >> 8) as u8);
        let big = vec![SpriteData {
            frames: vec![vec![0; 16000]; 3],
            cells: 40,
            height: 200,
        }];
        assert!(blob(&big, 0).is_err());
    }

    #[test]
    fn programs() {
        let s = sprites();
        let mut p = Params {
            family: Family::Call,
            start: 10,
            step: 10,
            data: None,
            example: Some(Example {
                width: 12,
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
        assert!(g.text.contains(&format!("HIMEM {}", g.base - 1)));
        assert!(g.text.contains(" HIRES\n"));
        assert!(g.text.contains("CURSET 114,99,3:FILL 1,2,64"));
        assert!(g.text.contains("POKE B+9,F:POKE B+10,255:CALL B"));
        assert!(g.text.contains("WAIT 10:NEXT F:GOTO "));
        assert!(!g.text.contains("DOKE"));
        assert!(
            g.text.lines().all(|l| l.len() <= MAX_LINE_LEN),
            "{}",
            g.text
        );
        assert_eq!(g.text, g.text.to_uppercase());
        assert_eq!(oric_tap::tokenize(&g.text).unwrap().len(), g.program_len);
        assert_eq!(&g.tap[..5], &[0x16, 0x16, 0x16, 0x16, 0x24]);
        assert_eq!(g.tap[8], 0xC7);
        p.family = Family::Bang;
        p.data = Some(DataFormat::Decimal);
        p.slots = 2;
        let g = program(&p).unwrap();
        assert!(g.text.contains("DOKE 757,B+11"));
        assert!(g.text.contains("READ K:S=0"));
        assert!(g.text.contains("FOR I=0 TO 1:POKE "));
        assert!(g.text.contains(":! 0\n"));
        assert!(g.text.contains("! 0,114,99,F,0"));
        assert!(!g.text.contains("FILL"));
        assert!(
            g.text.lines().all(|l| l.len() <= MAX_LINE_LEN),
            "{}",
            g.text
        );
        let (at, size) = g.slots_at.unwrap();
        assert_eq!(size, 7);
        assert_eq!(usize::from(at) + 2 * size, usize::from(g.base) + g.blob_len);
        p.family = Family::Call;
        let g = program(&p).unwrap();
        assert!(g.text.contains("FOR F=0 TO 1:POKE B+10,0:CALL B+3"));
        assert!(g.text.contains("POKE B+9,F:POKE B+10,0:CALL B"));
        p.start = 63990;
        assert!(program(&p).is_err());
    }

    /// Le code correspond à vasm (`VASM6502`, `PATH` ou
    /// `~/Logiciels/vbcc/bin/vasm6502_oldstyle`), assemblé en `CODE_ORG`
    /// et à une autre page : les octets qui diffèrent sont exactement ceux
    /// de [`OB_RELOC`].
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
        let dir = std::env::temp_dir().join(format!("ob-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut bins = Vec::new();
        for org in [CODE_ORG, 0x9300] {
            std::fs::write(
                dir.join("b.s"),
                format!(
                    "        org ${org:04X}\n{OB_STUB}{}ob_table:\n",
                    crate::asm::ORIC_DRAW_MASKED
                ),
            )
            .unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-Fbin", "-o", "b.bin", "b.s"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
            bins.push(std::fs::read(dir.join("b.bin")).unwrap());
        }
        assert_eq!(bins[0], OB_CODE.to_vec());
        let diff: Vec<u16> = (0..bins[0].len())
            .filter(|&i| bins[0][i] != bins[1][i])
            .map(|i| i as u16)
            .collect();
        assert_eq!(diff, OB_RELOC.to_vec());
        assert!(
            OB_RELOC
                .iter()
                .all(|&i| bins[1][usize::from(i)] == bins[0][usize::from(i)] + 0x13)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
