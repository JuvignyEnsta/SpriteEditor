//! Commodore 64 : programmes BASIC V2 pour les **sprites matériels** du
//! VIC-II.
//!
//! - **Famille D** (registres du VIC-II pilotés en BASIC) : le programme
//!   copie les frames (blocs de 64 octets, format de l'export `c64-raw`)
//!   dans la banque VIC 0, règle les registres communs (multicolore
//!   `$D01C`, couleurs partagées `$D025`/`$D026`, agrandissement
//!   `$D017`/`$D01D`) et fournit un sous-programme d'affichage : pointeur
//!   `2040+h`, couleur `$D027+h`, X (bit 8 dans `$D010`), Y, activation
//!   `$D015`.
//! - **Famille A** (routine en `DATA`, `SYS`) : les mêmes blocs, plus la
//!   routine 6502 [`C64B_ROUTINE`] chargée en `$C000` (RAM libre du C64,
//!   hors de la mémoire du BASIC : aucun relogement) ; paramètres par `POKE`
//!   en 49155–49160, puis `SYS 49152`.
//!
//! **Forme composée** (mode `c64/hw-composite`, dès qu'un sprite a
//! plusieurs couches ou que les couches uniques mêlent multicolore et haute
//! résolution) : une couche = un sprite matériel. Les blocs d'un sprite sont
//! rangés frame après frame, couche de devant d'abord (bloc = premier +
//! N·frame + rang) ; les couches occupent les sprites matériels `h` à
//! `h+N-1` aux mêmes X/Y, la couche de devant sur le plus petit numéro (le
//! VIC-II affiche le sprite 0 devant le sprite 7). Famille D : tableaux
//! `q()` (premier bloc), `n()` (couches), `p()` (première couche),
//! `k()` (couleur propre `$D027+n`), `w()` (1 = multicolore, bit de
//! `$D01C`) et sous-programme « composer » qui appelle le sous-programme
//! d'affichage pour chaque couche ; famille A : routine [`C64C_ROUTINE`]
//! (mêmes `POKE` qu'en forme simple, 49155 = premier sprite matériel).
//! `$D025`/`$D026`, `$D017`/`$D01D` et `$D01B` restent communs à toutes les
//! couches. Les autres programmes gardent la forme simple, octet pour octet.
//!
//! **Forme grille** (grille × couches, ADR-073 : un sprite plus grand que
//! 24×21, ou d'une tuile hors de la case (0, 0)) : chaque tuile occupée d'une
//! couche est un sprite matériel, rangé comme une couche ci-dessus (dans
//! l'ordre des numéros : couche de devant d'abord, puis ses tuiles ligne par
//! ligne), avec un **décalage** `(24·colonne, 21·ligne)`, doublé avec
//! l'agrandissement. Famille D : tableaux `dx()` et `dy()` en plus, que
//! `composer` ajoute à `x` et `y` (X sur 9 bits, Y modulo 256 comme les
//! registres) ; famille A : routine [`C64G_ROUTINE`] (4 octets par tuile dans
//! la table : couleur et type, décalage X sur 16 bits, décalage Y). Un
//! décalage Y de plus de 255 lignes (grille trop haute, agrandie) est
//! refusé. Les programmes sans tuile décalée gardent la forme composée,
//! octet pour octet.
//!
//! **Mémoire** : les blocs occupent le haut de `$2000–$3FFF` (le VIC voit
//! l'image de la ROM des caractères en `$1000–$1FFF` de la banque 0 : les
//! blocs ne peuvent pas y être). Le programme abaisse la fin de la mémoire
//! du BASIC (`POKE 52`, `POKE 56`, `CLR`) sous le premier bloc ; le texte
//! du programme et ses variables doivent tenir en dessous.
//!
//! Le texte suit la convention de petcat (minuscules) ; le `.prg` est
//! produit par [`crate::native::c64_prg::tokenize`]. Références : *Commodore
//! 64 Programmer's Reference Guide*, chapitre 3 (sprites, registres du
//! VIC-II) ; vérification dans VICE (`sprite-verify c64-basic`).

use super::{DataFormat, Program, data_payloads_per_line};
use crate::error::FormatError;
use crate::native::c64_prg;
use sprite_i18n::{t, tr};

/// Source vasm (`vasm6502_oldstyle`) de la routine de la famille A, à
/// assembler en `$C000`, suivie de l'étiquette `c64b_table`.
pub const C64B_ROUTINE: &str = r#"; c64b : affichage d'un sprite matériel du C64 depuis le BASIC (SYS 49152).
;   CPU 6502, vasm6502_oldstyle ; code en $C000 (RAM libre du C64).
;   Paramètres (POKE) : 49155 sprite matériel (0-7), 49156 sprite du projet,
;   49157/49158 x (bas, haut), 49159 y, 49160 frame.
;   Table (c64b_table) : nombre de sprites, puis 4 octets par sprite :
;   premier bloc (pointeur VIC), frames, couleur propre ($D027+n), 0.
;   Effet : pointeur $07F8+n, couleur, X (bit 8 dans $D010), Y, sprite
;   activé ($D015). Paramètre hors limites : rien n'est modifié.
;   Détruit A, X, Y.
c64b_entry:
        jmp c64b_go
c64b_par:
        byte 0,0,0,0,0,0        ; n, sprite, x bas, x haut, y, frame
c64b_go:
        lda c64b_par+1          ; sprite du projet
        cmp c64b_table
        bcs c64b_out
        asl
        asl
        tax                     ; 4 × sprite
        lda c64b_par+5          ; frame
        cmp c64b_table+2,x
        bcs c64b_out
        ldy c64b_par            ; sprite matériel
        cpy #8
        bcs c64b_out
        clc
        adc c64b_table+1,x      ; premier bloc + frame
        sta $07F8,y             ; pointeur
        lda c64b_table+3,x
        sta $D027,y             ; couleur propre
        tya
        asl
        tay                     ; 2 × n
        lda c64b_par+2
        sta $D000,y             ; X, bits 7-0
        lda c64b_par+4
        sta $D001,y             ; Y
        ldy c64b_par
        lda c64b_bits,y
        ora $D015
        sta $D015               ; sprite activé
        lda c64b_par+3
        lsr                     ; retenue = bit 8 de X
        lda c64b_bits,y
        bcs c64b_msb
        eor #$FF
        and $D010
        sta $D010
        rts
c64b_msb:
        ora $D010
        sta $D010
c64b_out:
        rts
c64b_bits:
        byte 1,2,4,8,16,32,64,128
"#;

/// Octets de [`C64B_ROUTINE`] assemblée en `$C000` (vasm6502_oldstyle),
/// sans la table.
pub const C64B_CODE: [u8; 108] = [
    0x4C, 0x09, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xAD, 0x04, 0xC0, 0xCD, 0x6C, 0xC0, 0xB0,
    0x52, 0x0A, 0x0A, 0xAA, 0xAD, 0x08, 0xC0, 0xDD, 0x6E, 0xC0, 0xB0, 0x47, 0xAC, 0x03, 0xC0, 0xC0,
    0x08, 0xB0, 0x40, 0x18, 0x7D, 0x6D, 0xC0, 0x99, 0xF8, 0x07, 0xBD, 0x6F, 0xC0, 0x99, 0x27, 0xD0,
    0x98, 0x0A, 0xA8, 0xAD, 0x05, 0xC0, 0x99, 0x00, 0xD0, 0xAD, 0x07, 0xC0, 0x99, 0x01, 0xD0, 0xAC,
    0x03, 0xC0, 0xB9, 0x64, 0xC0, 0x0D, 0x15, 0xD0, 0x8D, 0x15, 0xD0, 0xAD, 0x06, 0xC0, 0x4A, 0xB9,
    0x64, 0xC0, 0xB0, 0x09, 0x49, 0xFF, 0x2D, 0x10, 0xD0, 0x8D, 0x10, 0xD0, 0x60, 0x0D, 0x10, 0xD0,
    0x8D, 0x10, 0xD0, 0x60, 0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80,
];

/// Source vasm (`vasm6502_oldstyle`) de la routine de la famille A pour les
/// programmes à **sprites composés** (`c64/hw-composite`, tranche 6), à
/// assembler en `$C000`, suivie de l'étiquette `c64c_table`. Même interface
/// que [`C64B_ROUTINE`] (paramètres en 49155–49160, `SYS 49152`), mais le
/// sprite matériel donné est le **premier** des couches, et chaque couche
/// reçoit son pointeur, sa couleur et son bit de `$D01C`.
pub const C64C_ROUTINE: &str = r#"; c64c : affichage d'un sprite composé (couches superposées) depuis le BASIC (SYS 49152).
;   CPU 6502, vasm6502_oldstyle ; code en $C000 (RAM libre du C64).
;   Paramètres (POKE) : 49155 premier sprite matériel h (0-7), 49156 sprite
;   du projet, 49157/49158 x (bas, haut), 49159 y, 49160 frame.
;   Table (c64c_table) : nombre de sprites, puis 4 octets par sprite :
;   premier bloc (pointeur VIC), frames, couches N, position de la première
;   couche dans la table ; puis un octet par couche : couleur propre
;   (bits 3-0), bit 7 = couche multicolore.
;   Effet, pour chaque couche r (0 = devant) : sprite matériel h+r, pointeur
;   $07F8+h+r = premier bloc + N*frame + r, couleur $D027+h+r, bit de $D01C,
;   X (bit 8 dans $D010), Y, sprite activé ($D015). Paramètre hors limites
;   (h + N > 8 compris) : rien n'est modifié.
;   Détruit A, X, Y.
c64c_entry:
        jmp c64c_go
c64c_par:
        byte 0,0,0,0,0,0        ; h, sprite, x bas, x haut, y, frame
c64c_blk:
        byte 0                  ; bloc de la couche courante
c64c_end:
        byte 0                  ; h + N (premier sprite matériel non utilisé)
c64c_out:
        rts                     ; paramètre hors limites : rien n'est modifié
c64c_go:
        lda c64c_par+1          ; sprite du projet
        cmp c64c_table
        bcs c64c_out
        asl
        asl
        tax                     ; 4 × sprite
        lda c64c_par+5          ; frame
        cmp c64c_table+2,x
        bcs c64c_out
        lda c64c_par            ; premier sprite matériel
        cmp #8
        bcs c64c_out
        clc
        adc c64c_table+3,x      ; h + N
        cmp #9
        bcs c64c_out
        sta c64c_end
        lda c64c_table+1,x      ; premier bloc
        ldy c64c_par+5
        beq c64c_first
c64c_mul:
        clc
        adc c64c_table+3,x      ; + N par frame
        dey
        bne c64c_mul
c64c_first:
        sta c64c_blk
        lda c64c_table+4,x
        tax                     ; X = position de la couche dans la table
        ldy c64c_par            ; Y = sprite matériel
c64c_layer:
        lda c64c_blk
        sta $07F8,y             ; pointeur
        inc c64c_blk
        lda c64c_table,x
        and #$0F
        sta $D027,y             ; couleur propre
        lda c64c_bits,y
        eor #$FF
        and $D01C
        sta $D01C               ; haute résolution par défaut
        lda c64c_table,x
        bpl c64c_hires
        lda c64c_bits,y
        ora $D01C
        sta $D01C               ; couche multicolore
c64c_hires:
        lda c64c_bits,y
        ora $D015
        sta $D015               ; sprite activé
        lda c64c_bits,y
        eor #$FF
        and $D010
        sta $D010               ; bit 8 de X à 0
        lda c64c_par+3
        lsr                     ; retenue = bit 8 de X
        bcc c64c_low
        lda c64c_bits,y
        ora $D010
        sta $D010
c64c_low:
        tya
        asl
        tay                     ; 2 × n
        lda c64c_par+2
        sta $D000,y             ; X, bits 7-0
        lda c64c_par+4
        sta $D001,y             ; Y
        tya
        lsr
        tay                     ; n
        inx
        iny
        cpy c64c_end
        bne c64c_layer
        rts
c64c_bits:
        byte 1,2,4,8,16,32,64,128
"#;

/// Octets de [`C64C_ROUTINE`] assemblée en `$C000` (vasm6502_oldstyle),
/// sans la table.
pub const C64C_CODE: [u8; 185] = [
    0x4C, 0x0C, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x60, 0xAD, 0x04, 0xC0, 0xCD,
    0xB9, 0xC0, 0xB0, 0xF7, 0x0A, 0x0A, 0xAA, 0xAD, 0x08, 0xC0, 0xDD, 0xBB, 0xC0, 0xB0, 0xEC, 0xAD,
    0x03, 0xC0, 0xC9, 0x08, 0xB0, 0xE5, 0x18, 0x7D, 0xBC, 0xC0, 0xC9, 0x09, 0xB0, 0xDD, 0x8D, 0x0A,
    0xC0, 0xBD, 0xBA, 0xC0, 0xAC, 0x08, 0xC0, 0xF0, 0x07, 0x18, 0x7D, 0xBC, 0xC0, 0x88, 0xD0, 0xF9,
    0x8D, 0x09, 0xC0, 0xBD, 0xBD, 0xC0, 0xAA, 0xAC, 0x03, 0xC0, 0xAD, 0x09, 0xC0, 0x99, 0xF8, 0x07,
    0xEE, 0x09, 0xC0, 0xBD, 0xB9, 0xC0, 0x29, 0x0F, 0x99, 0x27, 0xD0, 0xB9, 0xB1, 0xC0, 0x49, 0xFF,
    0x2D, 0x1C, 0xD0, 0x8D, 0x1C, 0xD0, 0xBD, 0xB9, 0xC0, 0x10, 0x09, 0xB9, 0xB1, 0xC0, 0x0D, 0x1C,
    0xD0, 0x8D, 0x1C, 0xD0, 0xB9, 0xB1, 0xC0, 0x0D, 0x15, 0xD0, 0x8D, 0x15, 0xD0, 0xB9, 0xB1, 0xC0,
    0x49, 0xFF, 0x2D, 0x10, 0xD0, 0x8D, 0x10, 0xD0, 0xAD, 0x06, 0xC0, 0x4A, 0x90, 0x09, 0xB9, 0xB1,
    0xC0, 0x0D, 0x10, 0xD0, 0x8D, 0x10, 0xD0, 0x98, 0x0A, 0xA8, 0xAD, 0x05, 0xC0, 0x99, 0x00, 0xD0,
    0xAD, 0x07, 0xC0, 0x99, 0x01, 0xD0, 0x98, 0x4A, 0xA8, 0xE8, 0xC8, 0xCC, 0x0A, 0xC0, 0xD0, 0x9A,
    0x60, 0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80,
];

/// Source vasm (`vasm6502_oldstyle`) de la routine de la famille A pour les
/// programmes à sprites composés en **grille × couches** (ADR-073), à
/// assembler en `$C000`, suivie de l'étiquette `c64g_table`. Même interface
/// que [`C64C_ROUTINE`] (paramètres en 49155–49160, `SYS 49152`), mais chaque
/// sprite matériel (tuile occupée d'une couche) a dans la table, en plus de sa
/// couleur et de son type, un décalage X sur 16 bits et un décalage Y sur
/// 8 bits, ajoutés à la position de l'objet (X sur 9 bits avec son bit 8 dans
/// `$D010`, Y modulo 256).
pub const C64G_ROUTINE: &str = r#"; c64g : affichage d'un sprite composé en grille × couches (tuiles décalées) depuis le BASIC (SYS 49152).
;   CPU 6502, vasm6502_oldstyle ; code en $C000 (RAM libre du C64).
;   Paramètres (POKE) : 49155 premier sprite matériel h (0-7), 49156 sprite
;   du projet, 49157/49158 x (bas, haut), 49159 y, 49160 frame.
;   Table (c64g_table) : nombre de sprites, puis 4 octets par sprite :
;   premier bloc (pointeur VIC), frames, sprites matériels N, position du
;   premier dans la table ; puis 4 octets par sprite matériel (tuile) :
;   couleur propre (bits 3-0, bit 7 = multicolore), décalage X (bas, haut),
;   décalage Y.
;   Effet, pour chaque sprite matériel r (0 = devant) : sprite h+r, pointeur
;   $07F8+h+r = premier bloc + N*frame + r, couleur $D027+h+r, bit de $D01C,
;   X + dx (9 bits, bit 8 dans $D010), Y + dy (modulo 256), sprite activé
;   ($D015). Paramètre hors limites (h + N > 8 compris) : rien n'est modifié.
;   Détruit A, X, Y.
c64g_entry:
        jmp c64g_go
c64g_par:
        byte 0,0,0,0,0,0        ; h, sprite, x bas, x haut, y, frame
c64g_blk:
        byte 0                  ; bloc du sprite matériel courant
c64g_end:
        byte 0                  ; h + N (premier sprite matériel non utilisé)
c64g_xh:
        byte 0                  ; bits 15-8 de X + dx
c64g_out:
        rts                     ; paramètre hors limites : rien n'est modifié
c64g_go:
        lda c64g_par+1          ; sprite du projet
        cmp c64g_table
        bcs c64g_out
        asl
        asl
        tax                     ; 4 × sprite
        lda c64g_par+5          ; frame
        cmp c64g_table+2,x
        bcs c64g_out
        lda c64g_par            ; premier sprite matériel
        cmp #8
        bcs c64g_out
        clc
        adc c64g_table+3,x      ; h + N
        cmp #9
        bcs c64g_out
        sta c64g_end
        lda c64g_table+1,x      ; premier bloc
        ldy c64g_par+5
        beq c64g_first
c64g_mul:
        clc
        adc c64g_table+3,x      ; + N par frame
        dey
        bne c64g_mul
c64g_first:
        sta c64g_blk
        lda c64g_table+4,x
        tax                     ; X = position de la tuile dans la table
        ldy c64g_par            ; Y = sprite matériel
c64g_tile:
        lda c64g_blk
        sta $07F8,y             ; pointeur
        inc c64g_blk
        lda c64g_table,x
        and #$0F
        sta $D027,y             ; couleur propre
        lda c64g_bits,y
        eor #$FF
        and $D01C
        sta $D01C               ; haute résolution par défaut
        lda c64g_table,x
        bpl c64g_hires
        lda c64g_bits,y
        ora $D01C
        sta $D01C               ; tuile d'une couche multicolore
c64g_hires:
        lda c64g_bits,y
        ora $D015
        sta $D015               ; sprite activé
        lda c64g_bits,y
        eor #$FF
        and $D010
        sta $D010               ; bit 8 de X à 0
        tya
        asl
        tay                     ; 2 × n
        clc
        lda c64g_par+2
        adc c64g_table+1,x      ; X + dx, bits 7-0
        sta $D000,y
        lda c64g_par+3
        adc c64g_table+2,x      ; bits 15-8, retenue comprise
        sta c64g_xh
        clc
        lda c64g_par+4
        adc c64g_table+3,x      ; Y + dy, modulo 256
        sta $D001,y
        tya
        lsr
        tay                     ; n
        lda c64g_xh
        lsr                     ; retenue = bit 8 de X + dx
        bcc c64g_low
        lda c64g_bits,y
        ora $D010
        sta $D010
c64g_low:
        inx
        inx
        inx
        inx                     ; tuile suivante (4 octets)
        iny
        cpy c64g_end
        bne c64g_tile
        rts
c64g_bits:
        byte 1,2,4,8,16,32,64,128
"#;

/// Octets de [`C64G_ROUTINE`] assemblée en `$C000` (vasm6502_oldstyle),
/// sans la table.
pub const C64G_CODE: [u8; 206] = [
    0x4C, 0x0D, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x60, 0xAD, 0x04, 0xC0,
    0xCD, 0xCE, 0xC0, 0xB0, 0xF7, 0x0A, 0x0A, 0xAA, 0xAD, 0x08, 0xC0, 0xDD, 0xD0, 0xC0, 0xB0, 0xEC,
    0xAD, 0x03, 0xC0, 0xC9, 0x08, 0xB0, 0xE5, 0x18, 0x7D, 0xD1, 0xC0, 0xC9, 0x09, 0xB0, 0xDD, 0x8D,
    0x0A, 0xC0, 0xBD, 0xCF, 0xC0, 0xAC, 0x08, 0xC0, 0xF0, 0x07, 0x18, 0x7D, 0xD1, 0xC0, 0x88, 0xD0,
    0xF9, 0x8D, 0x09, 0xC0, 0xBD, 0xD2, 0xC0, 0xAA, 0xAC, 0x03, 0xC0, 0xAD, 0x09, 0xC0, 0x99, 0xF8,
    0x07, 0xEE, 0x09, 0xC0, 0xBD, 0xCE, 0xC0, 0x29, 0x0F, 0x99, 0x27, 0xD0, 0xB9, 0xC6, 0xC0, 0x49,
    0xFF, 0x2D, 0x1C, 0xD0, 0x8D, 0x1C, 0xD0, 0xBD, 0xCE, 0xC0, 0x10, 0x09, 0xB9, 0xC6, 0xC0, 0x0D,
    0x1C, 0xD0, 0x8D, 0x1C, 0xD0, 0xB9, 0xC6, 0xC0, 0x0D, 0x15, 0xD0, 0x8D, 0x15, 0xD0, 0xB9, 0xC6,
    0xC0, 0x49, 0xFF, 0x2D, 0x10, 0xD0, 0x8D, 0x10, 0xD0, 0x98, 0x0A, 0xA8, 0x18, 0xAD, 0x05, 0xC0,
    0x7D, 0xCF, 0xC0, 0x99, 0x00, 0xD0, 0xAD, 0x06, 0xC0, 0x7D, 0xD0, 0xC0, 0x8D, 0x0B, 0xC0, 0x18,
    0xAD, 0x07, 0xC0, 0x7D, 0xD1, 0xC0, 0x99, 0x01, 0xD0, 0x98, 0x4A, 0xA8, 0xAD, 0x0B, 0xC0, 0x4A,
    0x90, 0x09, 0xB9, 0xC6, 0xC0, 0x0D, 0x10, 0xD0, 0x8D, 0x10, 0xD0, 0xE8, 0xE8, 0xE8, 0xE8, 0xC8,
    0xCC, 0x0A, 0xC0, 0xD0, 0x86, 0x60, 0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80,
];

/// Adresse de la routine (`SYS 49152`).
pub const ROUTINE_ADDR: u16 = 0xC000;
/// Fin de la zone des blocs (exclue) : fin de la banque VIC 0.
const BLOCKS_END: usize = 0x4000;
/// Début le plus bas possible des blocs (après l'image de la ROM des
/// caractères vue par le VIC).
const BLOCKS_MIN: usize = 0x2000;
/// Marge pour les variables du BASIC sous les blocs.
const VARIABLES: usize = 1024;

/// Famille du programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Registres du VIC-II en BASIC (sous-programme `GOSUB`).
    Vic,
    /// Routine 6502 en `$C000` (`SYS 49152`).
    Sys,
}

/// Couche d'un sprite composé (`c64/hw-composite`) : un sprite matériel ;
/// dans une grille × couches (ADR-073), une tuile occupée d'une couche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layer {
    /// Couche multicolore (bit de `$D01C` à 1) ; sinon haute résolution.
    pub multicolor: bool,
    /// Couleur propre (`$D027+n`, code 0–15).
    pub color: u8,
    /// Case `(colonne, ligne)` de la tuile dans la grille de 24×21 : le
    /// sprite est placé en `X + 24·colonne`, `Y + 21·ligne` (×2 avec
    /// l'agrandissement). `(0, 0)` hors grille.
    pub cell: (u8, u8),
}

impl Layer {
    /// Décalage `(dx, dy)` du sprite, en pixels d'écran (registres X et Y),
    /// avec l'agrandissement ×2 éventuel (`$D01D`/`$D017`, commun à tous les
    /// sprites du programme).
    pub fn offset(&self, expand: bool) -> (u32, u32) {
        let m = if expand { 2 } else { 1 };
        (
            24 * m * u32::from(self.cell.0),
            21 * m * u32::from(self.cell.1),
        )
    }
}

/// Sprite exporté.
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Nom (ASCII, minuscules) pour les commentaires.
    pub name: String,
    /// Blocs de 64 octets : un par frame pour un sprite simple ; pour un
    /// sprite à couches, un par couche et par frame, **frame après frame**,
    /// couche de devant d'abord (bloc de la couche `r` de la frame `f` :
    /// `f × couches + r`).
    pub frames: Vec<[u8; 64]>,
    /// Couleur propre (`$D027+n`, code 0–15) d'un sprite simple.
    pub color: u8,
    /// Couches, de la couche de devant (plus petit numéro de sprite
    /// matériel, prioritaire sur le VIC-II) à celle de derrière. **Vide**
    /// pour un sprite simple : le programme garde alors la forme des modes
    /// simples (multicolore ou haute résolution pour tout le programme). Dès
    /// qu'un sprite a des couches, tous doivent en avoir (une au moins) et le
    /// programme prend la forme « composée » : réglages par sprite matériel
    /// (`$D027+n`, bit de `$D01C`), sous-programme `composer` (famille D) ou
    /// routine [`C64C_ROUTINE`] (famille A).
    pub layers: Vec<Layer>,
}

impl SpriteData {
    /// Nombre de sprites matériels par frame (1 pour un sprite simple).
    pub fn layer_count(&self) -> usize {
        self.layers.len().max(1)
    }

    /// Nombre de frames.
    pub fn frame_count(&self) -> usize {
        self.frames.len() / self.layer_count()
    }
}

/// Exemple : premier sprite animé au centre (sprite matériel 0).
#[derive(Debug, Clone)]
pub struct Example {
    /// Images par seconde.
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
    /// Forme des `DATA` (sinon la plus courte une fois tokenisée).
    pub data: Option<DataFormat>,
    /// Sprites multicolores (programme sans couches ; ignoré sinon, chaque
    /// couche portant son type).
    pub multicolor: bool,
    /// Couleurs partagées `$D025` et `$D026` (multicolore).
    pub shared: (u8, u8),
    /// Agrandissement ×2 horizontal et vertical.
    pub expand: bool,
    /// Exemple éventuel.
    pub example: Option<Example>,
    /// Sprites.
    pub sprites: &'a [SpriteData],
    /// Titre (ASCII, minuscules).
    pub title: &'a str,
}

/// Programme engendré.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte (minuscules, convention petcat ; fins de ligne `\n`).
    pub text: String,
    /// Programme tokenisé (`.prg`, adresse de chargement comprise).
    pub prg: Vec<u8>,
    /// Forme des `DATA` retenue.
    pub data: DataFormat,
    /// Taille tokenisée avec l'autre forme.
    pub other_len: usize,
    /// Adresse du premier bloc.
    pub blocks: u16,
    /// Premier bloc (pointeur VIC) de chaque sprite.
    pub first_blocks: Vec<u8>,
    /// Ligne du sous-programme d'affichage (famille D).
    pub show_line: Option<u32>,
    /// Ligne du sous-programme `composer` (famille D, programme à couches).
    pub compose_line: Option<u32>,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
}

/// Texte sûr pour un commentaire ou une chaîne du programme : ASCII
/// ([`super::ascii_text`]) en minuscules, caractères sans équivalent PETSCII
/// dans la convention petcat (`_`, `\`, `^`, `` ` ``, `{`, `|`, `}`, `~`)
/// remplacés par `-`, et au plus `max` caractères (lignes de 80 caractères).
pub fn c64_text(s: &str, max: usize) -> String {
    super::ascii_text(s)
        .to_lowercase()
        .chars()
        .map(|c| if "_\\^`{|}~".contains(c) { '-' } else { c })
        .take(max)
        .collect()
}

/// Table de la routine : nombre de sprites, puis premier bloc, frames,
/// couleur, 0.
pub fn routine_table(sprites: &[SpriteData], first_blocks: &[u8]) -> Vec<u8> {
    let mut t = vec![sprites.len() as u8];
    for (s, &b) in sprites.iter().zip(first_blocks) {
        t.extend([b, s.frames.len() as u8, s.color, 0]);
    }
    t
}

/// Vrai si un sprite du programme a une tuile hors de la case (0, 0) : le
/// programme prend alors la forme « grille » (décalages par sprite matériel,
/// routine [`C64G_ROUTINE`] en famille A). Sinon, la forme « composée »
/// d'avant la grille, octet pour octet.
pub fn is_grid(sprites: &[SpriteData]) -> bool {
    sprites
        .iter()
        .flat_map(|s| &s.layers)
        .any(|l| l.cell != (0, 0))
}

/// Table de la routine [`C64G_ROUTINE`] (grille × couches) : nombre de
/// sprites ; puis, par sprite, premier bloc, frames, sprites matériels `N` et
/// position (en octets depuis le début de la table) de son premier ; puis
/// 4 octets par sprite matériel : couleur propre (bits 3–0, bit 7 à 1 pour
/// une tuile multicolore), décalage X (bas, haut) et décalage Y, agrandissement
/// compris.
///
/// # Erreurs
/// Table de plus de 256 octets ; décalage Y au-delà de 255 (registre de
/// 8 bits : grille trop haute pour l'agrandissement vertical).
pub fn grid_table(
    sprites: &[SpriteData],
    first_blocks: &[u8],
    expand: bool,
) -> Result<Vec<u8>, FormatError> {
    let layers: usize = sprites.iter().map(|s| s.layers.len()).sum();
    let len = 1 + 4 * sprites.len() + 4 * layers;
    if len > 256 {
        return Err(FormatError::Unsupported(tr!(
            "table de la routine de {len} octets (256 au plus) : réduire le nombre de sprites ou de tuiles"
        )));
    }
    let mut t = vec![sprites.len() as u8];
    let mut at = 1 + 4 * sprites.len();
    for (s, &b) in sprites.iter().zip(first_blocks) {
        t.extend([b, s.frame_count() as u8, s.layers.len() as u8, at as u8]);
        at += 4 * s.layers.len();
    }
    for s in sprites {
        for l in &s.layers {
            let (dx, dy) = grid_offset(s, l, expand)?;
            t.extend([
                (l.color & 0x0F) | if l.multicolor { 0x80 } else { 0 },
                dx as u8,
                (dx >> 8) as u8,
                dy as u8,
            ]);
        }
    }
    Ok(t)
}

/// Décalage d'une tuile, refusé si le décalage Y dépasse les 8 bits du
/// registre Y (une grille de plus de 255 lignes ne tient pas à l'écran).
fn grid_offset(s: &SpriteData, l: &Layer, expand: bool) -> Result<(u32, u32), FormatError> {
    let (dx, dy) = l.offset(expand);
    if dy > 255 {
        return Err(FormatError::Unsupported(tr!(
            "sprite « {} » : décalage vertical de {dy} lignes pour la tuile ({}, {}) au-delà des 8 bits du registre Y ; réduire la hauteur de la grille ou retirer l'agrandissement",
            s.name,
            l.cell.0,
            l.cell.1
        )));
    }
    Ok((dx, dy))
}

/// Table de la routine [`C64C_ROUTINE`] (programme à couches) : nombre de
/// sprites ; puis, par sprite, premier bloc, frames, couches `N` et position
/// (en octets depuis le début de la table) de sa première couche ; puis un
/// octet par couche : couleur propre (bits 3–0) et bit 7 à 1 pour une couche
/// multicolore.
///
/// # Erreurs
/// Table de plus de 256 octets (positions sur 8 bits).
pub fn composite_table(
    sprites: &[SpriteData],
    first_blocks: &[u8],
) -> Result<Vec<u8>, FormatError> {
    let layers: usize = sprites.iter().map(|s| s.layers.len()).sum();
    let len = 1 + 4 * sprites.len() + layers;
    if len > 256 {
        return Err(FormatError::Unsupported(tr!(
            "table de la routine de {len} octets (256 au plus) : réduire le nombre de sprites ou de couches"
        )));
    }
    let mut t = vec![sprites.len() as u8];
    let mut at = 1 + 4 * sprites.len();
    for (s, &b) in sprites.iter().zip(first_blocks) {
        t.extend([b, s.frame_count() as u8, s.layers.len() as u8, at as u8]);
        at += s.layers.len();
    }
    for s in sprites {
        t.extend(
            s.layers
                .iter()
                .map(|l| (l.color & 0x0F) | if l.multicolor { 0x80 } else { 0 }),
        );
    }
    Ok(t)
}

/// Engendre le programme.
///
/// # Erreurs
/// Aucune frame, plus de 63 sprites, plus de 128 frames en tout (zone
/// `$2000–$3FFF`), programme qui atteindrait les blocs (en pratique vers
/// 50 frames, car les `DATA` du programme occupent elles aussi la mémoire
/// du BASIC), numéros de ligne au-delà de 63 999.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let frames: usize = p.sprites.iter().map(|s| s.frames.len()).sum();
    if frames == 0 {
        return Err(FormatError::Unsupported(tr!("aucune frame à exporter")));
    }
    if p.sprites.len() > 63 {
        return Err(FormatError::Unsupported(tr!(
            "{} sprites (63 au plus)",
            p.sprites.len()
        )));
    }
    let composite = p.sprites.iter().any(|s| !s.layers.is_empty());
    if composite {
        for s in p.sprites {
            if s.layers.is_empty() || s.layers.len() > 8 {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : {} couche(s) ; un programme à sprites composés attend de 1 à 8 couches pour chaque sprite",
                    s.name,
                    s.layers.len()
                )));
            }
            if s.frames.is_empty() || s.frames.len() % s.layers.len() != 0 {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : {} bloc(s) pour {} couche(s) (un bloc par couche et par frame attendu)",
                    s.name,
                    s.frames.len(),
                    s.layers.len()
                )));
            }
        }
    }
    let blocks = (BLOCKS_END - 64 * frames) & !0xFF;
    if blocks < BLOCKS_MIN {
        return Err(FormatError::Unsupported(tr!(
            "{frames} frames : la zone $2000–$3FFF de la banque VIC 0 en contient 128 au plus"
        )));
    }
    let mut first_blocks = Vec::new();
    let mut bytes = Vec::with_capacity(64 * frames);
    for s in p.sprites {
        first_blocks.push(((blocks + bytes.len()) / 64) as u8);
        for f in &s.frames {
            bytes.extend_from_slice(f);
        }
    }
    let grid = composite && is_grid(p.sprites);
    if grid {
        for s in p.sprites {
            for l in &s.layers {
                grid_offset(s, l, p.expand)?;
            }
        }
    }
    let routine = match p.family {
        Family::Vic => None,
        Family::Sys if grid => {
            let mut r = C64G_CODE.to_vec();
            r.extend(grid_table(p.sprites, &first_blocks, p.expand)?);
            Some(r)
        }
        Family::Sys if composite => {
            let mut r = C64C_CODE.to_vec();
            r.extend(composite_table(p.sprites, &first_blocks)?);
            Some(r)
        }
        Family::Sys => {
            let mut r = C64B_CODE.to_vec();
            r.extend(routine_table(p.sprites, &first_blocks));
            Some(r)
        }
    };
    let build = |format| {
        if composite {
            composite_text(p, blocks, &bytes, routine.as_deref(), &first_blocks, format)
        } else {
            text(p, blocks, &bytes, routine.as_deref(), &first_blocks, format)
                .map(|(t, (show, example))| (t, (show, example, None)))
        }
    };
    let (hex, hex_lines) = build(DataFormat::Hex)?;
    let (dec, dec_lines) = build(DataFormat::Decimal)?;
    let hex_prg = c64_prg::tokenize(&hex)?;
    let dec_prg = c64_prg::tokenize(&dec)?;
    let chosen = p.data.unwrap_or(if hex_prg.len() <= dec_prg.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let (text, prg, other_len, lines) = match chosen {
        DataFormat::Hex => (hex, hex_prg, dec_prg.len(), hex_lines),
        DataFormat::Decimal => (dec, dec_prg, hex_prg.len(), dec_lines),
    };
    let end = usize::from(c64_prg::BASIC_START) + prg.len() - 2 + VARIABLES;
    if end > blocks {
        return Err(FormatError::Unsupported(tr!(
            "le programme ({} octets tokenisés) et ses variables atteindraient les blocs en ${blocks:04X} : réduire le nombre de frames (--opt frames=) ou de sprites",
            prg.len() - 2
        )));
    }
    Ok(Generated {
        text,
        prg,
        data: chosen,
        other_len,
        blocks: blocks as u16,
        first_blocks,
        show_line: lines.0,
        compose_line: lines.2,
        example_line: lines.1,
    })
}

/// Lignes du sous-programme d'affichage et de l'exemple (si présents).
type Lines = (Option<u32>, Option<u32>);

/// Texte du programme ; renvoie aussi les lignes du sous-programme
/// d'affichage et de l'exemple.
fn text(
    p: &Params<'_>,
    blocks: usize,
    bytes: &[u8],
    routine: Option<&[u8]>,
    first_blocks: &[u8],
    format: DataFormat,
) -> Result<(String, Lines), FormatError> {
    let mut prog = Program::new(p.start, p.step);
    // Textes traduits : en minuscules et sans caractère étranger au PETSCII
    // (`c64_text`). En français, `rem afficher` et `rem sprite n … : blocs`
    // servent de repères à `sprite-verify`, qui lit toujours la sortie
    // française (langue non fixée).
    let family = c64_text(
        match p.family {
            Family::Vic => t("famille d, registres du vic-ii"),
            Family::Sys => t("famille a, routine en $c000"),
        },
        36,
    );
    prog.line(format!("rem {} ({family})", c64_text(p.title, 40)));
    match p.family {
        Family::Vic => prog.line(format!(
            "rem {} : {} : gosub {{show}}",
            c64_text(t("afficher"), 8),
            c64_text(t("h=sprite mat. 0-7, b=bloc, c=couleur, x, y"), 46)
        )),
        Family::Sys => prog.line(
            "rem poke 49155,h:poke 49156,s:poke 49157,x and 255:poke 49158,-(x>255)".to_owned(),
        ),
    };
    if p.family == Family::Sys {
        prog.line(format!(
            "rem poke 49159,y:poke 49160,f:sys 49152 {}",
            c64_text(t("(h=sprite mat. 0-7, f=frame)"), 30)
        ));
    }
    for (n, s) in p.sprites.iter().enumerate() {
        let last = u32::from(first_blocks[n]) + s.frames.len() as u32 - 1;
        prog.line(format!(
            "rem sprite {n} {} : {} {}{}",
            c64_text(&s.name, 30),
            c64_text(t("blocs"), 7),
            first_blocks[n],
            c64_text(&tr!(" a {last}, couleur {}", s.color), 24)
        ));
    }
    let hi = blocks / 256;
    prog.line(format!("poke 52,{hi}:poke 56,{hi}:clr:v=53248"));
    // Chargeurs : numéros des lignes DATA connus à la fin (réservées).
    let load_at = prog.line(String::new());
    prog.line(format!(
        "poke v+28,{}:poke v+37,{}:poke v+38,{}:poke v+23,{e}:poke v+29,{e}",
        if p.multicolor { 255 } else { 0 },
        p.shared.0,
        p.shared.1,
        e = if p.expand { 255 } else { 0 }
    ));
    let mut example_line = None;
    let shown_w = 24 * if p.expand { 2 } else { 1 };
    let shown_h = 21 * if p.expand { 2 } else { 1 };
    if let Some(ex) = &p.example {
        let (x, y) = (24 + (320 - shown_w) / 2, 50 + (200 - shown_h) / 2);
        let delay = (60.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        let frames = p.sprites[0].frames.len();
        prog.line("print chr$(147):poke 53280,0:poke 53281,0");
        let loop_at = prog.next_number();
        example_line = Some(loop_at);
        let show = match p.family {
            Family::Vic => format!(
                "h=0:c={}:x={x}:y={y}:b={}+f:gosub {{show}}",
                p.sprites[0].color, first_blocks[0]
            ),
            Family::Sys => "poke 49160,f:sys 49152".to_owned(),
        };
        if p.family == Family::Sys {
            prog.line(format!(
                "poke 49155,0:poke 49156,0:poke 49157,{}:poke 49158,{}:poke 49159,{y}",
                x % 256,
                x / 256
            ));
        }
        prog.line(format!("for f=0 to {}:{show}:t=ti", frames - 1));
        let wait = prog.next_number();
        prog.line(format!("if ti-t<{delay} then {wait}"));
        prog.line(format!("next f:goto {loop_at}"));
    }
    prog.line("end");
    let show_line = if p.family == Family::Vic {
        let l = prog.line("poke 2040+h,b:poke v+39+h,c:poke v+2*h,x and 255:poke v+1+2*h,y");
        prog.line("m=int(2^h+.5):poke v+16,(peek(v+16)and(255-m))or(-(x>255)*m)");
        prog.line("poke v+21,peek(v+21)or m:return");
        Some(l)
    } else {
        None
    };
    let mut streams = Vec::new();
    if let Some(r) = routine {
        streams.push((usize::from(ROUTINE_ADDR), r.to_vec()));
    }
    streams.push((blocks, bytes.to_vec()));
    let calls = loader_and_data(&mut prog, p.step, format, &streams);
    if prog.last_number().unwrap_or(0) > 63999 {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de 63 999 : réduire --opt pas ou --opt ligne"
        )));
    }
    let mut text = prog.text();
    text = text.replacen(
        &format!("{load_at} \n"),
        &format!("{load_at} {}\n", calls.join(":")),
        1,
    );
    if let Some(l) = show_line {
        text = text.replace("{show}", &l.to_string());
    }
    Ok((text, (show_line, example_line)))
}

/// Chargeur commun (z = numéro de la ligne « data n » du flux) et lignes
/// `DATA` de chaque flux `(adresse, octets)` ; renvoie les appels
/// `a=…:z=…:gosub …` à placer dans la ligne réservée du début.
fn loader_and_data(
    prog: &mut Program,
    step: u32,
    format: DataFormat,
    streams: &[(usize, Vec<u8>)],
) -> Vec<String> {
    // Chargeur commun : z = numéro de la ligne « data n » du flux.
    let loader = prog.next_number();
    match format {
        DataFormat::Hex => {
            prog.line("read n:for l=1 to n:read d$,k:s=0:for i=1 to len(d$) step 2");
            prog.line("u=asc(mid$(d$,i,1))-48:u=u+7*(u>9):w=asc(mid$(d$,i+1,1))-48:w=w+7*(w>9)");
            prog.line("q=16*u+w:poke a,q:a=a+1:s=s+q:next i");
        }
        DataFormat::Decimal => {
            // Deux lignes de moins de 80 caractères (limite de l'éditeur
            // d'écran) ; la boucle `for i` peut s'étendre sur deux lignes.
            prog.line("read n:for l=1 to n:read e:s=0:for i=1 to e:read q");
            prog.line("poke a,q:a=a+1:s=s+q:next i:read k");
        }
    }
    prog.line(format!(
        "if s<>k then print \"{}\";z+l*{}:end",
        c64_text(t("erreur data ligne"), 24),
        step
    ));
    prog.line("next l:return");
    let (per_hex, per_dec) = (24, 12);
    let per = match format {
        DataFormat::Hex => per_hex,
        DataFormat::Decimal => per_dec,
    };
    let mut calls = Vec::new();
    for (addr, data) in streams {
        let payloads = data_payloads_per_line(data, format, per);
        let first = prog.line(format!("data {}", payloads.len()));
        for pl in &payloads {
            // Minuscules : chiffres hexadécimaux `a`–`f` en PETSCII non
            // décalé (codes 65–70), ce que le décodeur attend.
            prog.line(format!("data {}", pl.to_lowercase()));
        }
        calls.push(format!("a={addr}:z={first}:gosub {loader}"));
    }
    calls
}

/// Lignes du sous-programme d'affichage, de l'exemple et du sous-programme
/// `composer` (si présents).
type CompositeLines = (Option<u32>, Option<u32>, Option<u32>);

/// Lignes de la forme `a:b:c` d'au plus `max` caractères (sans le numéro).
fn pack(items: &[String], max: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for it in items {
        match lines.last_mut() {
            Some(l) if l.len() + 1 + it.len() <= max => {
                l.push(':');
                l.push_str(it);
            }
            _ => lines.push(it.clone()),
        }
    }
    lines
}

/// Texte d'un programme à **sprites composés** (au moins un sprite a des
/// couches) ; renvoie aussi les lignes du sous-programme d'affichage, de
/// l'exemple et du sous-programme `composer`.
///
/// Famille D : tableaux `q(s)` (premier bloc), `n(s)` (couches), `p(s)`
/// (première couche dans `k` et `w`), `k(i)` (couleur propre de la couche),
/// `w(i)` (1 = multicolore) ; le sous-programme d'affichage règle en plus le
/// bit de `$D01C` du sprite matériel (`u`), et `composer` l'appelle pour
/// chaque couche, du sprite matériel `h` (devant) à `h + n(s) − 1`. Famille
/// A : routine [`C64C_ROUTINE`], mêmes `POKE` que la routine simple.
///
/// Grille × couches ([`is_grid`], ADR-073) : une « couche » est une tuile
/// occupée ; tableaux `dx(i)` et `dy(i)` (décalages, agrandissement compris),
/// que `composer` ajoute à `x` et `y` pour chaque sprite matériel ; famille A :
/// routine [`C64G_ROUTINE`].
fn composite_text(
    p: &Params<'_>,
    blocks: usize,
    bytes: &[u8],
    routine: Option<&[u8]>,
    first_blocks: &[u8],
    format: DataFormat,
) -> Result<(String, CompositeLines), FormatError> {
    let mut prog = Program::new(p.start, p.step);
    // Grille × couches (ADR-073) : décalage par sprite matériel ; sinon la
    // forme d'avant la grille, octet pour octet.
    let grid = is_grid(p.sprites);
    // Repères lus par `sprite-verify` (sortie française) : `rem afficher`,
    // `rem composer` et `rem sprite n … : blocs`.
    let family = c64_text(
        match p.family {
            Family::Vic => t("famille d, registres du vic-ii"),
            Family::Sys => t("famille a, routine en $c000"),
        },
        36,
    );
    prog.line(format!("rem {} ({family})", c64_text(p.title, 40)));
    match p.family {
        Family::Vic => {
            prog.line(format!(
                "rem {} : {} : gosub {{show}}",
                c64_text(t("afficher"), 8),
                c64_text(t("h=sprite mat. 0-7, b=bloc, c=couleur, x, y"), 46)
            ));
            prog.line(format!(
                "rem   {}",
                c64_text(
                    t("u=1 : couche multicolore, u=0 : haute resolution ($d01c)"),
                    64
                )
            ));
            prog.line(format!(
                "rem {} : {} : gosub {{comp}}",
                c64_text(t("composer"), 8),
                c64_text(t("h=1er sprite mat., s=sprite, f=frame, x, y"), 46)
            ));
        }
        Family::Sys => {
            prog.line(
                "rem poke 49155,h:poke 49156,s:poke 49157,x and 255:poke 49158,-(x>255)".to_owned(),
            );
            prog.line(format!(
                "rem poke 49159,y:poke 49160,f:sys 49152 {}",
                c64_text(t("(h=1er sprite mat., f=frame)"), 30)
            ));
        }
    }
    for (n, s) in p.sprites.iter().enumerate() {
        let last = u32::from(first_blocks[n]) + s.frames.len() as u32 - 1;
        prog.line(format!(
            "rem sprite {n} {} : {} {}{}",
            c64_text(&s.name, 30),
            c64_text(t("blocs"), 7),
            first_blocks[n],
            if grid {
                c64_text(&tr!(" a {last}, {} tuile(s)", s.layers.len()), 24)
            } else {
                c64_text(&tr!(" a {last}, {} couche(s)", s.layers.len()), 24)
            }
        ));
        let colours: Vec<String> = s
            .layers
            .iter()
            .map(|l| format!("{}{}", l.color, if l.multicolor { "m" } else { "" }))
            .collect();
        prog.line(format!(
            "rem   {} {} {}",
            c64_text(t("couleurs"), 10),
            colours.join(","),
            c64_text(t("(m = multicolore)"), 24)
        ));
        if grid {
            let cells: Vec<String> = s
                .layers
                .iter()
                .map(|l| format!("{}.{}", l.cell.0, l.cell.1))
                .collect();
            prog.line(format!(
                "rem   {} {} {}",
                c64_text(t("tuiles"), 10),
                cells.join(","),
                c64_text(t("(colonne.ligne, 24x21)"), 24)
            ));
        }
    }
    let hi = blocks / 256;
    let layers: usize = p.sprites.iter().map(|s| s.layers.len()).sum();
    match p.family {
        Family::Vic => {
            let last = p.sprites.len() - 1;
            if grid {
                prog.line(format!(
                    "poke 52,{hi}:poke 56,{hi}:clr:v=53248:dim q({last}),n({last}),p({last})"
                ));
                prog.line(format!("dim k({l}),w({l}),dx({l}),dy({l})", l = layers - 1));
            } else {
                prog.line(format!(
                    "poke 52,{hi}:poke 56,{hi}:clr:v=53248:dim q({last}),n({last}),p({last}),k({}),w({})",
                    layers - 1,
                    layers - 1
                ));
            }
            let mut items = Vec::new();
            let mut at = 0;
            for (n, s) in p.sprites.iter().enumerate() {
                items.push(format!("q({n})={}", first_blocks[n]));
                items.push(format!("n({n})={}", s.layers.len()));
                items.push(format!("p({n})={at}"));
                at += s.layers.len();
            }
            let mut i = 0;
            for s in p.sprites {
                for l in &s.layers {
                    items.push(format!("k({i})={}", l.color));
                    items.push(format!("w({i})={}", u8::from(l.multicolor)));
                    if grid {
                        let (dx, dy) = l.offset(p.expand);
                        items.push(format!("dx({i})={dx}"));
                        items.push(format!("dy({i})={dy}"));
                    }
                    i += 1;
                }
            }
            // 80 caractères au plus, numéro de ligne (5 chiffres) compris.
            for l in pack(&items, 73) {
                prog.line(l);
            }
        }
        Family::Sys => {
            prog.line(format!("poke 52,{hi}:poke 56,{hi}:clr:v=53248"));
        }
    }
    let load_at = prog.line(String::new());
    // Même priorité sur le décor ($D01B) et même agrandissement pour toutes
    // les couches ; $D01C est réglé couche par couche.
    prog.line(format!(
        "poke v+27,0:poke v+28,0:poke v+37,{}:poke v+38,{}:poke v+23,{e}:poke v+29,{e}",
        p.shared.0,
        p.shared.1,
        e = if p.expand { 255 } else { 0 }
    ));
    let mut example_line = None;
    // Taille affichée du premier sprite (grille : toutes ses tuiles).
    let (cols, rows) = p.sprites[0].layers.iter().fold((1, 1), |(c, r), l| {
        (
            c.max(usize::from(l.cell.0) + 1),
            r.max(usize::from(l.cell.1) + 1),
        )
    });
    let shown_w = 24 * cols * if p.expand { 2 } else { 1 };
    let shown_h = 21 * rows * if p.expand { 2 } else { 1 };
    if let Some(ex) = &p.example {
        let (x, y) = (
            24 + 320usize.saturating_sub(shown_w) / 2,
            50 + 200usize.saturating_sub(shown_h) / 2,
        );
        let delay = (60.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        let frames = p.sprites[0].frame_count();
        prog.line("print chr$(147):poke 53280,0:poke 53281,0");
        let loop_at = prog.next_number();
        example_line = Some(loop_at);
        let show = match p.family {
            Family::Vic => format!("h=0:s=0:x={x}:y={y}:gosub {{comp}}"),
            Family::Sys => "poke 49160,f:sys 49152".to_owned(),
        };
        if p.family == Family::Sys {
            prog.line(format!(
                "poke 49155,0:poke 49156,0:poke 49157,{}:poke 49158,{}:poke 49159,{y}",
                x % 256,
                x / 256
            ));
        }
        prog.line(format!("for f=0 to {}:{show}:t=ti", frames - 1));
        let wait = prog.next_number();
        prog.line(format!("if ti-t<{delay} then {wait}"));
        prog.line(format!("next f:goto {loop_at}"));
    }
    prog.line("end");
    let (show_line, compose_line) = if p.family == Family::Vic && grid {
        // Y + décalage modulo 256, comme le registre ; X sur 9 bits.
        let l =
            prog.line("poke 2040+h,b:poke v+39+h,c:poke v+2*h,x and 255:poke v+1+2*h,y and 255");
        prog.line("m=int(2^h+.5):poke v+16,(peek(v+16)and(255-m))or(-((x and 511)>255)*m)");
        prog.line("poke v+28,(peek(v+28)and(255-m))or(u*m):poke v+21,peek(v+21)or m:return");
        let c = prog.line("for r=0 to n(s)-1:b=q(s)+f*n(s)+r:i=p(s)+r:c=k(i):u=w(i)");
        prog.line(format!(
            "x=x+dx(i):y=y+dy(i):gosub {l}:x=x-dx(i):y=y-dy(i):h=h+1:next r"
        ));
        prog.line("h=h-n(s):return");
        (Some(l), Some(c))
    } else if p.family == Family::Vic {
        let l = prog.line("poke 2040+h,b:poke v+39+h,c:poke v+2*h,x and 255:poke v+1+2*h,y");
        prog.line("m=int(2^h+.5):poke v+16,(peek(v+16)and(255-m))or(-(x>255)*m)");
        prog.line("poke v+28,(peek(v+28)and(255-m))or(u*m):poke v+21,peek(v+21)or m:return");
        let c = prog.line("for r=0 to n(s)-1:b=q(s)+f*n(s)+r:i=p(s)+r:c=k(i):u=w(i)");
        prog.line(format!("gosub {l}:h=h+1:next r:h=h-n(s):return"));
        (Some(l), Some(c))
    } else {
        (None, None)
    };
    let mut streams = Vec::new();
    if let Some(r) = routine {
        streams.push((usize::from(ROUTINE_ADDR), r.to_vec()));
    }
    streams.push((blocks, bytes.to_vec()));
    let calls = loader_and_data(&mut prog, p.step, format, &streams);
    if prog.last_number().unwrap_or(0) > 63999 {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de 63 999 : réduire --opt pas ou --opt ligne"
        )));
    }
    let mut text = prog.text();
    text = text.replacen(
        &format!("{load_at} \n"),
        &format!("{load_at} {}\n", calls.join(":")),
        1,
    );
    if let Some(l) = show_line {
        text = text.replace("{show}", &l.to_string());
    }
    if let Some(l) = compose_line {
        text = text.replace("{comp}", &l.to_string());
    }
    Ok((text, (show_line, example_line, compose_line)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprites() -> Vec<SpriteData> {
        vec![
            SpriteData {
                name: "a".into(),
                frames: vec![[0xFF; 64], [0x0F; 64]],
                color: 5,
                layers: Vec::new(),
            },
            SpriteData {
                name: "b".into(),
                frames: vec![[0x81; 64]],
                color: 10,
                layers: Vec::new(),
            },
        ]
    }

    fn params(family: Family, sprites: &[SpriteData]) -> Params<'_> {
        Params {
            family,
            start: 10,
            step: 10,
            data: None,
            multicolor: false,
            shared: (2, 7),
            expand: false,
            example: Some(Example { fps: 10.0 }),
            sprites,
            title: "essai",
        }
    }

    #[test]
    fn vic_program() {
        let s = sprites();
        let g = program(&params(Family::Vic, &s)).unwrap();
        // 3 frames : 192 octets sous $4000, arrondis à 256 → $3F00.
        assert_eq!(g.blocks, 0x3F00);
        assert_eq!(g.first_blocks, vec![252, 254]);
        assert!(g.text.contains("poke 52,63:poke 56,63:clr:v=53248"));
        assert!(g.text.contains("a=16128:z="));
        assert!(
            g.text
                .contains(&format!("data \"{}\",{}", "ff".repeat(24), 24 * 255))
        );
        assert!(!g.text.contains("49152"));
        assert!(g.text.contains("poke 2040+h,b:poke v+39+h,c"));
        assert!(g.text.contains("h=0:c=5:x=172:y=139:b=252+f:gosub"));
        assert!(
            g.text
                .contains("rem sprite 1 b : blocs 254 a 254, couleur 10")
        );
        assert_eq!(&g.prg[..2], &[0x01, 0x08]);
        assert!(g.prg.len() < g.other_len);
        // Lignes de moins de 80 caractères (éditeur d'écran du C64).
        assert!(g.text.lines().all(|l| l.len() <= 80), "{}", g.text);
    }

    #[test]
    fn sys_program_and_errors() {
        let s = sprites();
        let g = program(&params(Family::Sys, &s)).unwrap();
        assert!(g.text.contains("a=49152:z="));
        assert!(g.text.contains("poke 49160,f:sys 49152"));
        assert!(g.text.lines().all(|l| l.len() <= 80), "{}", g.text);
        let t = routine_table(&s, &g.first_blocks);
        assert_eq!(t, vec![2, 252, 2, 5, 0, 254, 1, 10, 0]);
        let mut q = params(Family::Vic, &s);
        q.data = Some(DataFormat::Decimal);
        q.example = None;
        let g = program(&q).unwrap();
        assert!(!g.text.contains("data \""));
        assert!(!g.text.contains("ti-t"));
        let many = vec![SpriteData {
            name: "x".into(),
            frames: vec![[0; 64]; 129],
            color: 1,
            layers: Vec::new(),
        }];
        assert!(program(&params(Family::Vic, &many)).is_err());
        // Plus de 63 sprites.
        let lots: Vec<SpriteData> = (0..64)
            .map(|i| SpriteData {
                name: format!("s{i}"),
                frames: vec![[0; 64]],
                color: 1,
                layers: Vec::new(),
            })
            .collect();
        assert!(program(&params(Family::Vic, &lots)).is_err());
        // Numéros de ligne au-delà de 63 999.
        let mut q = params(Family::Vic, &s);
        q.start = 63_900;
        assert!(program(&q).is_err());
        // Mémoire : 60 frames (zone suffisante, programme trop long).
        let sixty = vec![SpriteData {
            name: "x".into(),
            frames: vec![[0x55; 64]; 60],
            color: 1,
            layers: Vec::new(),
        }];
        let err = program(&params(Family::Vic, &sixty))
            .unwrap_err()
            .to_string();
        assert!(err.contains("atteindraient les blocs"), "{err}");
        // Noms longs ou à caractères sans équivalent PETSCII.
        let named = vec![SpriteData {
            name: c64_text(
                "Un_très_long_nom_de_sprite{avec|accolades}~et plus encore",
                30,
            ),
            frames: vec![[1; 64]],
            color: 1,
            layers: Vec::new(),
        }];
        let mut q = params(Family::Sys, &named);
        let title = c64_text(
            "Mon_jeu : un titre vraiment très long, bien au-delà des limites",
            40,
        );
        q.title = &title;
        let g = program(&q).unwrap();
        assert!(g.text.lines().all(|l| l.len() <= 80), "{}", g.text);
        assert!(g.text.contains("rem mon-jeu"));
    }

    fn composed() -> Vec<SpriteData> {
        vec![
            SpriteData {
                name: "objet".into(),
                // 2 frames × 3 couches.
                frames: vec![[1; 64], [2; 64], [3; 64], [4; 64], [5; 64], [6; 64]],
                color: 1,
                layers: vec![
                    Layer {
                        multicolor: false,
                        color: 1,
                        cell: (0, 0),
                    },
                    Layer {
                        multicolor: true,
                        color: 5,
                        cell: (0, 0),
                    },
                    Layer {
                        multicolor: false,
                        color: 3,
                        cell: (0, 0),
                    },
                ],
            },
            SpriteData {
                name: "seul".into(),
                frames: vec![[7; 64]],
                color: 10,
                layers: vec![Layer {
                    multicolor: false,
                    color: 10,
                    cell: (0, 0),
                }],
            },
        ]
    }

    #[test]
    fn composite_programs() {
        let s = composed();
        assert_eq!((s[0].layer_count(), s[0].frame_count()), (3, 2));
        let mut q = params(Family::Vic, &s);
        q.data = Some(DataFormat::Hex);
        let g = program(&q).unwrap();
        // 7 blocs : $4000 − 448 arrondi à 256 → $3E00 (pointeur 248).
        assert_eq!(g.blocks, 0x3E00);
        assert_eq!(g.first_blocks, vec![248, 254]);
        let c = g.compose_line.unwrap();
        for want in [
            format!("rem composer : h=1er sprite mat., s=sprite, f=frame, x, y : gosub {c}"),
            "rem sprite 0 objet : blocs 248 a 253, 3 couche(s)".to_owned(),
            "rem   couleurs 1,5m,3 (m = multicolore)".to_owned(),
            "dim q(1),n(1),p(1),k(3),w(3)".to_owned(),
            "q(0)=248:n(0)=3:p(0)=0:q(1)=254:n(1)=1:p(1)=3:k(0)=1:w(0)=0".to_owned(),
            format!("{c} for r=0 to n(s)-1:b=q(s)+f*n(s)+r:i=p(s)+r:c=k(i):u=w(i)"),
            format!("for f=0 to 1:h=0:s=0:x=172:y=139:gosub {c}:t=ti"),
            "poke v+27,0:poke v+28,0:poke v+37,2:poke v+38,7".to_owned(),
        ] {
            assert!(g.text.contains(&want), "{want}\n{}", g.text);
        }
        assert!(g.text.lines().all(|l| l.len() <= 80), "{}", g.text);
        // Famille A : routine c64c et sa table.
        let g = program(&params(Family::Sys, &s)).unwrap();
        assert!(g.compose_line.is_none() && g.show_line.is_none());
        assert!(
            g.text.contains("(h=1er sprite mat., f=frame)"),
            "{}",
            g.text
        );
        let t = composite_table(&s, &g.first_blocks).unwrap();
        assert_eq!(t, vec![2, 248, 2, 3, 9, 254, 1, 1, 12, 1, 0x85, 3, 10]);
        // Un sprite sans couches dans un programme composé : refusé.
        let mut bad = s.clone();
        bad[1].layers.clear();
        assert!(program(&params(Family::Vic, &bad)).is_err());
        // Blocs non multiples du nombre de couches : refusé.
        let mut bad = s.clone();
        bad[0].frames.pop();
        assert!(program(&params(Family::Vic, &bad)).is_err());
        // Table de la routine au-delà de 256 octets : refusée.
        let lots: Vec<SpriteData> = (0..60)
            .map(|i| SpriteData {
                name: format!("s{i}"),
                frames: vec![[0; 64]; 2],
                color: 1,
                layers: vec![
                    Layer {
                        multicolor: false,
                        color: 1,
                        cell: (0, 0),
                    };
                    2
                ],
            })
            .collect();
        let fb: Vec<u8> = (0..60).collect();
        assert!(composite_table(&lots, &fb).is_err());
    }

    /// Forme grille (ADR-073) : décalages par tuile, `composer` et routine
    /// `c64g` ; refus d'un décalage Y au-delà de 255.
    #[test]
    fn grid_programs() {
        let tile = |multicolor, color, cell| Layer {
            multicolor,
            color,
            cell,
        };
        let s = vec![SpriteData {
            name: "grand".into(),
            // 1 frame × 3 tuiles : contour (1,0), corps (0,0) et (1,1).
            frames: vec![[1; 64], [2; 64], [3; 64]],
            color: 1,
            layers: vec![
                tile(false, 1, (1, 0)),
                tile(true, 5, (0, 0)),
                tile(true, 5, (1, 1)),
            ],
        }];
        assert!(is_grid(&s));
        assert!(!is_grid(&composed()));
        let mut q = params(Family::Vic, &s);
        q.data = Some(DataFormat::Hex);
        let g = program(&q).unwrap();
        let c = g.compose_line.unwrap();
        let l = g.show_line.unwrap();
        for want in [
            "rem sprite 0 grand : blocs 252 a 254, 3 tuile(s)".to_owned(),
            "rem   tuiles 1.0,0.0,1.1 (colonne.ligne, 24x21)".to_owned(),
            "dim k(2),w(2),dx(2),dy(2)".to_owned(),
            "q(0)=252:n(0)=3:p(0)=0:k(0)=1:w(0)=0:dx(0)=24:dy(0)=0:k(1)=5:w(1)=1".to_owned(),
            "dx(1)=0:dy(1)=0:k(2)=5:w(2)=1:dx(2)=24:dy(2)=21".to_owned(),
            format!("x=x+dx(i):y=y+dy(i):gosub {l}:x=x-dx(i):y=y-dy(i):h=h+1:next r"),
            format!("{l} poke 2040+h,b:poke v+39+h,c:poke v+2*h,x and 255:poke v+1+2*h,y and 255"),
            // Objet de 48×42 centré.
            format!("for f=0 to 0:h=0:s=0:x=160:y=129:gosub {c}:t=ti"),
        ] {
            assert!(g.text.contains(&want), "{want}\n{}", g.text);
        }
        assert!(g.text.lines().all(|l| l.len() <= 80), "{}", g.text);
        // Famille A, agrandi : routine c64g, décalages doublés.
        let mut q = params(Family::Sys, &s);
        q.expand = true;
        let g = program(&q).unwrap();
        let t = grid_table(&s, &g.first_blocks, true).unwrap();
        assert_eq!(
            t,
            vec![1, 252, 1, 3, 5, 1, 48, 0, 0, 0x85, 0, 0, 0, 0x85, 48, 0, 42]
        );
        assert!(g.compose_line.is_none() && g.show_line.is_none());
        // Décalage X sur 16 bits : colonne 7 agrandie = 336.
        let wide = vec![SpriteData {
            name: "large".into(),
            frames: vec![[0; 64]; 2],
            color: 1,
            layers: vec![tile(false, 1, (0, 0)), tile(false, 1, (7, 0))],
        }];
        let t = grid_table(&wide, &[200], true).unwrap();
        assert_eq!(&t[9..13], &[1, 0x50, 0x01, 0]);
        // Décalage Y : ligne 7 agrandie = 294 lignes, refusé.
        let tall = vec![SpriteData {
            name: "haut".into(),
            frames: vec![[0; 64]; 2],
            color: 1,
            layers: vec![tile(false, 1, (0, 0)), tile(false, 1, (0, 7))],
        }];
        let mut q = params(Family::Vic, &tall);
        q.expand = true;
        assert!(program(&q).is_err());
        q.expand = false;
        assert!(program(&q).is_ok());
    }

    /// La routine correspond à vasm (si `vasm6502_oldstyle` est disponible).
    #[test]
    fn routine_matches_vasm() {
        // VASM6502, puis le PATH, puis ~/Logiciels/vbcc/bin.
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
            eprintln!("vasm6502_oldstyle absent : routine non comparée");
            return;
        };
        let dir = std::env::temp_dir().join(format!("c64b-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, source, table, code) in [
            ("b", C64B_ROUTINE, "c64b_table", &C64B_CODE[..]),
            ("c", C64C_ROUTINE, "c64c_table", &C64C_CODE[..]),
            ("g", C64G_ROUTINE, "c64g_table", &C64G_CODE[..]),
        ] {
            std::fs::write(
                dir.join(format!("{name}.s")),
                format!("        org $C000\n{source}{table}:\n"),
            )
            .unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-Fbin", "-o"])
                .arg(format!("{name}.bin"))
                .arg(format!("{name}.s"))
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
            assert_eq!(
                std::fs::read(dir.join(format!("{name}.bin"))).unwrap(),
                code.to_vec(),
                "{name}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
