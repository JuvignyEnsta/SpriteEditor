//! Thomson : programmes BASIC 1.0 (famille A : paramètres par `POKE`, puis
//! `EXEC`) pour MO5, TO7/70, TO8 et TO9.
//!
//! Le bloc (préambule [`TS_STUB`], routine de tracé de `thomson-asm` du
//! format, table des sprites, frames au format `thomson-linear`, puis
//! tampons de fond) est **indépendant de la position** : le 6809 adresse
//! les variables, la table et les tampons relativement au PC, et la table
//! porte des décalages. L'export le place donc juste sous le haut de la
//! mémoire du BASIC 1.0 (`&H9FFF` sur MO5, `&HDFFF` sur TO8 et TO9, relevés
//! dans dcmoto ; `&HDFFF` supposé sur TO7/70, dont la cartouche BASIC n'est
//! pas disponible, comme sur le TO8 en BASIC 1.0), protégé par `CLEAR`. Quatre variantes assemblées :
//! [`Variant`].
//!
//! - `EXEC b` affiche : `POKE b+4,sprite : POKE b+5,INT(x/256) : POKE
//!   b+6,x AND 255 : POKE b+7,y : POKE b+8,frame : POKE b+9,tampon`
//!   (tampon 255 : sans sauvegarde du fond) ;
//! - `EXEC b+2` restaure le fond du tampon `b+9` et le libère.
//!
//! x en points (0–319, 0–159 en bitmap 16), ramené à l'unité (8 points, 4
//! en bitmap 16) ; y en lignes (0–199). Un sprite qui sortirait de l'écran,
//! ou hors table, n'est pas dessiné. Interruptions masquées pendant l'appel.
//! TO8 et TO9 : le programme écrit la palette (`$E7DB`, `$E7DA`) et le mode
//! (`$E7DC`). Le programme est un texte à saisir, ou à faire taper par
//! dcmoto (Fichier, Simuler le clavier). Référence : `[thomson-basic]` dans
//! `docs/hardware/verification.md` ; vérification dans dcmoto
//! (`sprite-verify thomson-basic`).

use super::{DataFormat, Program};
use crate::asm::ThomsonTarget;
use crate::error::FormatError;
use crate::native::thomson::Format;
use sprite_i18n::{t, tr};

/// Source vasm (`vasm6809_oldstyle`) du préambule, modèle : `{BANK}`
/// (registre de banque), `{SCREEN}` (octet fort de l'écran), `{SHIFT}` et
/// `{SHIFTS}` (décalage de x), `{DRAW}` (routine) ; suivi de la routine de
/// [`crate::asm::thomson_draw_routine`] et de l'étiquette `ts_table`.
pub const TS_STUB: &str = r#"; ts : sprites Thomson depuis le BASIC 1.0 (EXEC), code indépendant de la
;   position (6809, vasm6809_oldstyle) : variables, table et tampons sont
;   adressés relativement au PC, la table porte des décalages.
;   EXEC b   : affiche ; paramètres POKE b+4 sprite, b+5/b+6 x en points
;              (poids fort, poids faible), b+7 y (ligne 0-199), b+8 frame,
;              b+9 tampon de fond (255 : sans sauvegarde) ;
;   EXEC b+2 : restaure le fond du tampon b+9 et le libère.
;   Interruptions masquées pendant l'appel (le curseur du BASIC bascule la
;   même banque vidéo). Écran en ${SCREEN}00, banque par {BANK} bit 0.
;   Table (ts_table) : nombre de sprites, puis 8 octets par sprite :
;   décalage des données depuis ts_table (16 bits, poids fort d'abord),
;   taille d'une frame, frames, largeur en unités, hauteur en lignes, 0.
ts_entry:
        bra     ts_draw         ; EXEC b
        bra     ts_r0           ; EXEC b+2
ts_par:
        fcb     0,0,0,0,0,255   ; sprite, x (fort, faible), y, frame, tampon
ts_r0:  lbra    ts_rest
ts_draw:
        pshs    cc,d,dp,x,y,u
        orcc    #$50
        leau    ts_par,pcr
        leax    ts_table,pcr
        lda     ,u              ; sprite
        cmpa    ,x
        lbhs    ts_out
        ldb     #8
        mul                     ; D = 8 × sprite
        leax    d,x
        leax    1,x             ; entrée du sprite
        lda     4,u             ; frame
        cmpa    4,x
        lbhs    ts_out
        ldd     ,x              ; données de la frame 0
        leay    ts_table,pcr
        leay    d,y
        ldb     4,u
        beq     ts_d1
        pshs    b
ts_dm:  ldd     2,x             ; + frame × taille
        leay    d,y
        dec     ,s
        bne     ts_dm
        leas    1,s
ts_d1:  sty     ts_data,pcr
        ldd     1,u             ; unité = x >> {SHIFT}
{SHIFTS}        tsta
        lbne    ts_out
        stb     ts_col,pcr
        addb    5,x             ; + largeur
        lbcs    ts_out
        cmpb    #40
        lbhi    ts_out
        lda     3,u             ; y + hauteur <= 200
        adda    6,x
        lbcs    ts_out
        cmpa    #200
        lbhi    ts_out
        lda     5,x
        ldb     6,x
        std     ts_w,pcr        ; largeur, hauteur
        lda     #40             ; adresse = écran + 40 × y + unité
        ldb     3,u
        mul
        addb    ts_col,pcr
        adca    #${SCREEN}
        std     ts_addr,pcr
        lda     5,u             ; tampon de fond
        lbsr    ts_slot
        bcs     ts_go
        lda     #1              ; fiche : indicateur, adresse, l, h
        sta     ,x
        ldd     ts_addr,pcr
        std     1,x
        ldd     ts_w,pcr
        std     3,x
        leax    5,x
        lda     #1              ; écran -> tampon
        lbsr    ts_copy
ts_go:  ldx     ts_data,pcr
        ldy     ts_addr,pcr
        ldd     ts_w,pcr        ; A = largeur, B = hauteur
        lbsr    {DRAW}
ts_out: puls    cc,d,dp,x,y,u,pc

; ts_rest : remet le fond du tampon b+9, puis le libère.
ts_rest:
        pshs    cc,d,dp,x,y,u
        orcc    #$50
        lda     ts_par+5,pcr
        lbsr    ts_slot
        bcs     tr_x
        lda     ,x
        beq     tr_x            ; rien de sauvegardé
        clr     ,x
        ldd     1,x
        std     ts_addr,pcr
        ldd     3,x
        std     ts_w,pcr
        leax    5,x
        clra                    ; tampon -> écran
        lbsr    ts_copy
tr_x:   puls    cc,d,dp,x,y,u,pc

; ts_slot : A = n° de tampon -> X = sa fiche ; retenue si n° >= nombre.
ts_slot:
        cmpa    ts_nslots,pcr
        bhs     ts_sn
        pshs    a
        ldd     ts_slots,pcr    ; décalage depuis ts_table
        leax    ts_table,pcr
        leax    d,x
        tst     ,s
        beq     ts_sok
ts_sm:  ldd     ts_slotsize,pcr
        leax    d,x
        dec     ,s
        bne     ts_sm
ts_sok: puls    a
        andcc   #$FE
        rts
ts_sn:  orcc    #$01
        rts

; ts_copy : A = sens (1 : écran -> tampon), X = octets de la fiche ;
;   copie la zone (ts_addr, ts_w, ts_h) des banques forme puis couleur ;
;   laisse la banque forme active.
ts_copy:
        sta     ts_dir,pcr
        lda     {BANK}
        ora     #$01
        sta     {BANK}          ; banque forme
        bsr     ts_plane
        lda     {BANK}
        anda    #$FE
        sta     {BANK}          ; banque couleur
        bsr     ts_plane
        lda     {BANK}
        ora     #$01
        sta     {BANK}
        rts
ts_plane:                       ; ts_h lignes de ts_w octets, pas de 40
        ldy     ts_addr,pcr
        lda     ts_h,pcr
        sta     ts_cnt,pcr
tp_l:   ldb     ts_w,pcr
        pshs    y
tp_o:   tst     ts_dir,pcr
        beq     tp_r
        lda     ,y+
        sta     ,x+
        bra     tp_n
tp_r:   lda     ,x+
        sta     ,y+
tp_n:   decb
        bne     tp_o
        puls    y
        leay    40,y
        dec     ts_cnt,pcr
        bne     tp_l
        rts

ts_data:
        fdb     0
ts_addr:
        fdb     0
ts_w:   fcb     0
ts_h:   fcb     0
ts_col: fcb     0
ts_dir: fcb     0
ts_cnt: fcb     0
ts_slots:                       ; décalage des tampons depuis ts_table (export)
        fdb     0
ts_slotsize:                    ; taille d'une fiche
        fdb     0
ts_nslots:                      ; nombre de tampons
        fcb     0
"#;

/// Préambule et routine de tracé : MO5, attributs 8×1.
pub const TS_MO5_ATTR: [u8; 465] = [
    0x20, 0x0B, 0x20, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x16, 0x00, 0xB1, 0x34, 0x7F, 0x1A,
    0x50, 0x33, 0x8C, 0xF0, 0x30, 0x8D, 0x01, 0xB9, 0xA6, 0xC4, 0xA1, 0x84, 0x10, 0x24, 0x00, 0x9C,
    0xC6, 0x08, 0x3D, 0x30, 0x8B, 0x30, 0x01, 0xA6, 0x44, 0xA1, 0x04, 0x10, 0x24, 0x00, 0x8D, 0xEC,
    0x84, 0x31, 0x8D, 0x01, 0x9C, 0x31, 0xAB, 0xE6, 0x44, 0x27, 0x0C, 0x34, 0x04, 0xEC, 0x02, 0x31,
    0xAB, 0x6A, 0xE4, 0x26, 0xF8, 0x32, 0x61, 0x10, 0xAF, 0x8D, 0x01, 0x09, 0xEC, 0x41, 0x44, 0x56,
    0x44, 0x56, 0x44, 0x56, 0x4D, 0x10, 0x26, 0x00, 0x63, 0xE7, 0x8D, 0x00, 0xFE, 0xEB, 0x05, 0x10,
    0x25, 0x00, 0x59, 0xC1, 0x28, 0x10, 0x22, 0x00, 0x53, 0xA6, 0x43, 0xAB, 0x06, 0x10, 0x25, 0x00,
    0x4B, 0x81, 0xC8, 0x10, 0x22, 0x00, 0x45, 0xA6, 0x05, 0xE6, 0x06, 0xED, 0x8D, 0x00, 0xDA, 0x86,
    0x28, 0xE6, 0x43, 0x3D, 0xEB, 0x8D, 0x00, 0xD3, 0x89, 0x00, 0xED, 0x8D, 0x00, 0xC9, 0xA6, 0x45,
    0x17, 0x00, 0x51, 0x25, 0x17, 0x86, 0x01, 0xA7, 0x84, 0xEC, 0x8D, 0x00, 0xBA, 0xED, 0x01, 0xEC,
    0x8D, 0x00, 0xB6, 0xED, 0x03, 0x30, 0x05, 0x86, 0x01, 0x17, 0x00, 0x5D, 0xAE, 0x8D, 0x00, 0xA5,
    0x10, 0xAE, 0x8D, 0x00, 0xA2, 0xEC, 0x8D, 0x00, 0xA0, 0x17, 0x00, 0xA7, 0x35, 0xFF, 0x34, 0x7F,
    0x1A, 0x50, 0xA6, 0x8D, 0xFF, 0x43, 0x17, 0x00, 0x1B, 0x25, 0x17, 0xA6, 0x84, 0x27, 0x13, 0x6F,
    0x84, 0xEC, 0x01, 0xED, 0x8D, 0x00, 0x80, 0xEC, 0x03, 0xED, 0x8C, 0x7D, 0x30, 0x05, 0x4F, 0x17,
    0x00, 0x27, 0x35, 0xFF, 0xA1, 0x8C, 0x7B, 0x24, 0x1D, 0x34, 0x02, 0xEC, 0x8C, 0x70, 0x30, 0x8D,
    0x00, 0xDF, 0x30, 0x8B, 0x6D, 0xE4, 0x27, 0x09, 0xEC, 0x8C, 0x65, 0x30, 0x8B, 0x6A, 0xE4, 0x26,
    0xF7, 0x35, 0x02, 0x1C, 0xFE, 0x39, 0x1A, 0x01, 0x39, 0xA7, 0x8C, 0x50, 0xB6, 0xA7, 0xC0, 0x8A,
    0x01, 0xB7, 0xA7, 0xC0, 0x8D, 0x13, 0xB6, 0xA7, 0xC0, 0x84, 0xFE, 0xB7, 0xA7, 0xC0, 0x8D, 0x09,
    0xB6, 0xA7, 0xC0, 0x8A, 0x01, 0xB7, 0xA7, 0xC0, 0x39, 0x10, 0xAE, 0x8C, 0x2A, 0xA6, 0x8C, 0x2A,
    0xA7, 0x8C, 0x2A, 0xE6, 0x8C, 0x23, 0x34, 0x20, 0x6D, 0x8C, 0x21, 0x27, 0x06, 0xA6, 0xA0, 0xA7,
    0x80, 0x20, 0x04, 0xA6, 0x80, 0xA7, 0xA0, 0x5A, 0x26, 0xEE, 0x35, 0x20, 0x31, 0xA8, 0x28, 0x6A,
    0x8C, 0x0B, 0x26, 0xDF, 0x39, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x34, 0x36, 0xB6, 0xA7, 0xC0, 0x8A, 0x01, 0xB7, 0xA7, 0xC0, 0xAE, 0x62, 0x10,
    0xAE, 0x64, 0xE6, 0x61, 0x34, 0x04, 0x34, 0x20, 0xE6, 0x63, 0xA6, 0xA4, 0xA4, 0x84, 0xAA, 0x01,
    0xA7, 0xA0, 0x30, 0x04, 0x5A, 0x26, 0xF3, 0x35, 0x20, 0x31, 0xA8, 0x28, 0x6A, 0xE4, 0x26, 0xE6,
    0x32, 0x61, 0xB6, 0xA7, 0xC0, 0x84, 0xFE, 0xB7, 0xA7, 0xC0, 0xAE, 0x62, 0x10, 0xAE, 0x64, 0xE6,
    0x61, 0x34, 0x04, 0x34, 0x20, 0xE6, 0x63, 0xA6, 0x84, 0x81, 0xFF, 0x27, 0x08, 0xA6, 0xA4, 0xA4,
    0x03, 0xAA, 0x02, 0xA7, 0xA4, 0x31, 0x21, 0x30, 0x04, 0x5A, 0x26, 0xEB, 0x35, 0x20, 0x31, 0xA8,
    0x28, 0x6A, 0xE4, 0x26, 0xDE, 0x32, 0x61, 0xB6, 0xA7, 0xC0, 0x8A, 0x01, 0xB7, 0xA7, 0xC0, 0x35,
    0xB6,
];

/// Préambule et routine de tracé : TO7/70, TO8, TO9, attributs 8×1.
pub const TS_TO_ATTR: [u8; 465] = [
    0x20, 0x0B, 0x20, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x16, 0x00, 0xB1, 0x34, 0x7F, 0x1A,
    0x50, 0x33, 0x8C, 0xF0, 0x30, 0x8D, 0x01, 0xB9, 0xA6, 0xC4, 0xA1, 0x84, 0x10, 0x24, 0x00, 0x9C,
    0xC6, 0x08, 0x3D, 0x30, 0x8B, 0x30, 0x01, 0xA6, 0x44, 0xA1, 0x04, 0x10, 0x24, 0x00, 0x8D, 0xEC,
    0x84, 0x31, 0x8D, 0x01, 0x9C, 0x31, 0xAB, 0xE6, 0x44, 0x27, 0x0C, 0x34, 0x04, 0xEC, 0x02, 0x31,
    0xAB, 0x6A, 0xE4, 0x26, 0xF8, 0x32, 0x61, 0x10, 0xAF, 0x8D, 0x01, 0x09, 0xEC, 0x41, 0x44, 0x56,
    0x44, 0x56, 0x44, 0x56, 0x4D, 0x10, 0x26, 0x00, 0x63, 0xE7, 0x8D, 0x00, 0xFE, 0xEB, 0x05, 0x10,
    0x25, 0x00, 0x59, 0xC1, 0x28, 0x10, 0x22, 0x00, 0x53, 0xA6, 0x43, 0xAB, 0x06, 0x10, 0x25, 0x00,
    0x4B, 0x81, 0xC8, 0x10, 0x22, 0x00, 0x45, 0xA6, 0x05, 0xE6, 0x06, 0xED, 0x8D, 0x00, 0xDA, 0x86,
    0x28, 0xE6, 0x43, 0x3D, 0xEB, 0x8D, 0x00, 0xD3, 0x89, 0x40, 0xED, 0x8D, 0x00, 0xC9, 0xA6, 0x45,
    0x17, 0x00, 0x51, 0x25, 0x17, 0x86, 0x01, 0xA7, 0x84, 0xEC, 0x8D, 0x00, 0xBA, 0xED, 0x01, 0xEC,
    0x8D, 0x00, 0xB6, 0xED, 0x03, 0x30, 0x05, 0x86, 0x01, 0x17, 0x00, 0x5D, 0xAE, 0x8D, 0x00, 0xA5,
    0x10, 0xAE, 0x8D, 0x00, 0xA2, 0xEC, 0x8D, 0x00, 0xA0, 0x17, 0x00, 0xA7, 0x35, 0xFF, 0x34, 0x7F,
    0x1A, 0x50, 0xA6, 0x8D, 0xFF, 0x43, 0x17, 0x00, 0x1B, 0x25, 0x17, 0xA6, 0x84, 0x27, 0x13, 0x6F,
    0x84, 0xEC, 0x01, 0xED, 0x8D, 0x00, 0x80, 0xEC, 0x03, 0xED, 0x8C, 0x7D, 0x30, 0x05, 0x4F, 0x17,
    0x00, 0x27, 0x35, 0xFF, 0xA1, 0x8C, 0x7B, 0x24, 0x1D, 0x34, 0x02, 0xEC, 0x8C, 0x70, 0x30, 0x8D,
    0x00, 0xDF, 0x30, 0x8B, 0x6D, 0xE4, 0x27, 0x09, 0xEC, 0x8C, 0x65, 0x30, 0x8B, 0x6A, 0xE4, 0x26,
    0xF7, 0x35, 0x02, 0x1C, 0xFE, 0x39, 0x1A, 0x01, 0x39, 0xA7, 0x8C, 0x50, 0xB6, 0xE7, 0xC3, 0x8A,
    0x01, 0xB7, 0xE7, 0xC3, 0x8D, 0x13, 0xB6, 0xE7, 0xC3, 0x84, 0xFE, 0xB7, 0xE7, 0xC3, 0x8D, 0x09,
    0xB6, 0xE7, 0xC3, 0x8A, 0x01, 0xB7, 0xE7, 0xC3, 0x39, 0x10, 0xAE, 0x8C, 0x2A, 0xA6, 0x8C, 0x2A,
    0xA7, 0x8C, 0x2A, 0xE6, 0x8C, 0x23, 0x34, 0x20, 0x6D, 0x8C, 0x21, 0x27, 0x06, 0xA6, 0xA0, 0xA7,
    0x80, 0x20, 0x04, 0xA6, 0x80, 0xA7, 0xA0, 0x5A, 0x26, 0xEE, 0x35, 0x20, 0x31, 0xA8, 0x28, 0x6A,
    0x8C, 0x0B, 0x26, 0xDF, 0x39, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x34, 0x36, 0xB6, 0xE7, 0xC3, 0x8A, 0x01, 0xB7, 0xE7, 0xC3, 0xAE, 0x62, 0x10,
    0xAE, 0x64, 0xE6, 0x61, 0x34, 0x04, 0x34, 0x20, 0xE6, 0x63, 0xA6, 0xA4, 0xA4, 0x84, 0xAA, 0x01,
    0xA7, 0xA0, 0x30, 0x04, 0x5A, 0x26, 0xF3, 0x35, 0x20, 0x31, 0xA8, 0x28, 0x6A, 0xE4, 0x26, 0xE6,
    0x32, 0x61, 0xB6, 0xE7, 0xC3, 0x84, 0xFE, 0xB7, 0xE7, 0xC3, 0xAE, 0x62, 0x10, 0xAE, 0x64, 0xE6,
    0x61, 0x34, 0x04, 0x34, 0x20, 0xE6, 0x63, 0xA6, 0x84, 0x81, 0xFF, 0x27, 0x08, 0xA6, 0xA4, 0xA4,
    0x03, 0xAA, 0x02, 0xA7, 0xA4, 0x31, 0x21, 0x30, 0x04, 0x5A, 0x26, 0xEB, 0x35, 0x20, 0x31, 0xA8,
    0x28, 0x6A, 0xE4, 0x26, 0xDE, 0x32, 0x61, 0xB6, 0xE7, 0xC3, 0x8A, 0x01, 0xB7, 0xE7, 0xC3, 0x35,
    0xB6,
];

/// Préambule et routine de tracé : TO8, bitmap 4.
pub const TS_TO_BM4: [u8; 459] = [
    0x20, 0x0B, 0x20, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x16, 0x00, 0xB1, 0x34, 0x7F, 0x1A,
    0x50, 0x33, 0x8C, 0xF0, 0x30, 0x8D, 0x01, 0xB3, 0xA6, 0xC4, 0xA1, 0x84, 0x10, 0x24, 0x00, 0x9C,
    0xC6, 0x08, 0x3D, 0x30, 0x8B, 0x30, 0x01, 0xA6, 0x44, 0xA1, 0x04, 0x10, 0x24, 0x00, 0x8D, 0xEC,
    0x84, 0x31, 0x8D, 0x01, 0x96, 0x31, 0xAB, 0xE6, 0x44, 0x27, 0x0C, 0x34, 0x04, 0xEC, 0x02, 0x31,
    0xAB, 0x6A, 0xE4, 0x26, 0xF8, 0x32, 0x61, 0x10, 0xAF, 0x8D, 0x01, 0x09, 0xEC, 0x41, 0x44, 0x56,
    0x44, 0x56, 0x44, 0x56, 0x4D, 0x10, 0x26, 0x00, 0x63, 0xE7, 0x8D, 0x00, 0xFE, 0xEB, 0x05, 0x10,
    0x25, 0x00, 0x59, 0xC1, 0x28, 0x10, 0x22, 0x00, 0x53, 0xA6, 0x43, 0xAB, 0x06, 0x10, 0x25, 0x00,
    0x4B, 0x81, 0xC8, 0x10, 0x22, 0x00, 0x45, 0xA6, 0x05, 0xE6, 0x06, 0xED, 0x8D, 0x00, 0xDA, 0x86,
    0x28, 0xE6, 0x43, 0x3D, 0xEB, 0x8D, 0x00, 0xD3, 0x89, 0x40, 0xED, 0x8D, 0x00, 0xC9, 0xA6, 0x45,
    0x17, 0x00, 0x51, 0x25, 0x17, 0x86, 0x01, 0xA7, 0x84, 0xEC, 0x8D, 0x00, 0xBA, 0xED, 0x01, 0xEC,
    0x8D, 0x00, 0xB6, 0xED, 0x03, 0x30, 0x05, 0x86, 0x01, 0x17, 0x00, 0x5D, 0xAE, 0x8D, 0x00, 0xA5,
    0x10, 0xAE, 0x8D, 0x00, 0xA2, 0xEC, 0x8D, 0x00, 0xA0, 0x17, 0x00, 0xA7, 0x35, 0xFF, 0x34, 0x7F,
    0x1A, 0x50, 0xA6, 0x8D, 0xFF, 0x43, 0x17, 0x00, 0x1B, 0x25, 0x17, 0xA6, 0x84, 0x27, 0x13, 0x6F,
    0x84, 0xEC, 0x01, 0xED, 0x8D, 0x00, 0x80, 0xEC, 0x03, 0xED, 0x8C, 0x7D, 0x30, 0x05, 0x4F, 0x17,
    0x00, 0x27, 0x35, 0xFF, 0xA1, 0x8C, 0x7B, 0x24, 0x1D, 0x34, 0x02, 0xEC, 0x8C, 0x70, 0x30, 0x8D,
    0x00, 0xD9, 0x30, 0x8B, 0x6D, 0xE4, 0x27, 0x09, 0xEC, 0x8C, 0x65, 0x30, 0x8B, 0x6A, 0xE4, 0x26,
    0xF7, 0x35, 0x02, 0x1C, 0xFE, 0x39, 0x1A, 0x01, 0x39, 0xA7, 0x8C, 0x50, 0xB6, 0xE7, 0xC3, 0x8A,
    0x01, 0xB7, 0xE7, 0xC3, 0x8D, 0x13, 0xB6, 0xE7, 0xC3, 0x84, 0xFE, 0xB7, 0xE7, 0xC3, 0x8D, 0x09,
    0xB6, 0xE7, 0xC3, 0x8A, 0x01, 0xB7, 0xE7, 0xC3, 0x39, 0x10, 0xAE, 0x8C, 0x2A, 0xA6, 0x8C, 0x2A,
    0xA7, 0x8C, 0x2A, 0xE6, 0x8C, 0x23, 0x34, 0x20, 0x6D, 0x8C, 0x21, 0x27, 0x06, 0xA6, 0xA0, 0xA7,
    0x80, 0x20, 0x04, 0xA6, 0x80, 0xA7, 0xA0, 0x5A, 0x26, 0xEE, 0x35, 0x20, 0x31, 0xA8, 0x28, 0x6A,
    0x8C, 0x0B, 0x26, 0xDF, 0x39, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x34, 0x36, 0xB6, 0xE7, 0xC3, 0x8A, 0x01, 0xB7, 0xE7, 0xC3, 0xAE, 0x62, 0x10,
    0xAE, 0x64, 0xE6, 0x61, 0x34, 0x04, 0x34, 0x20, 0xE6, 0x63, 0xA6, 0xA4, 0xA4, 0x84, 0xAA, 0x01,
    0xA7, 0xA0, 0x30, 0x03, 0x5A, 0x26, 0xF3, 0x35, 0x20, 0x31, 0xA8, 0x28, 0x6A, 0xE4, 0x26, 0xE6,
    0x32, 0x61, 0xB6, 0xE7, 0xC3, 0x84, 0xFE, 0xB7, 0xE7, 0xC3, 0xAE, 0x62, 0x10, 0xAE, 0x64, 0xE6,
    0x61, 0x34, 0x04, 0x34, 0x20, 0xE6, 0x63, 0xA6, 0xA4, 0xA4, 0x00, 0xAA, 0x02, 0xA7, 0xA4, 0x31,
    0x21, 0x30, 0x03, 0x5A, 0x26, 0xF1, 0x35, 0x20, 0x31, 0xA8, 0x28, 0x6A, 0xE4, 0x26, 0xE4, 0x32,
    0x61, 0xB6, 0xE7, 0xC3, 0x8A, 0x01, 0xB7, 0xE7, 0xC3, 0x35, 0xB6,
];

/// Préambule et routine de tracé : TO8, bitmap 16.
pub const TS_TO_BM16: [u8; 457] = [
    0x20, 0x0B, 0x20, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x16, 0x00, 0xAF, 0x34, 0x7F, 0x1A,
    0x50, 0x33, 0x8C, 0xF0, 0x30, 0x8D, 0x01, 0xB1, 0xA6, 0xC4, 0xA1, 0x84, 0x10, 0x24, 0x00, 0x9A,
    0xC6, 0x08, 0x3D, 0x30, 0x8B, 0x30, 0x01, 0xA6, 0x44, 0xA1, 0x04, 0x10, 0x24, 0x00, 0x8B, 0xEC,
    0x84, 0x31, 0x8D, 0x01, 0x94, 0x31, 0xAB, 0xE6, 0x44, 0x27, 0x0C, 0x34, 0x04, 0xEC, 0x02, 0x31,
    0xAB, 0x6A, 0xE4, 0x26, 0xF8, 0x32, 0x61, 0x10, 0xAF, 0x8D, 0x01, 0x07, 0xEC, 0x41, 0x44, 0x56,
    0x44, 0x56, 0x4D, 0x10, 0x26, 0x00, 0x63, 0xE7, 0x8D, 0x00, 0xFE, 0xEB, 0x05, 0x10, 0x25, 0x00,
    0x59, 0xC1, 0x28, 0x10, 0x22, 0x00, 0x53, 0xA6, 0x43, 0xAB, 0x06, 0x10, 0x25, 0x00, 0x4B, 0x81,
    0xC8, 0x10, 0x22, 0x00, 0x45, 0xA6, 0x05, 0xE6, 0x06, 0xED, 0x8D, 0x00, 0xDA, 0x86, 0x28, 0xE6,
    0x43, 0x3D, 0xEB, 0x8D, 0x00, 0xD3, 0x89, 0x40, 0xED, 0x8D, 0x00, 0xC9, 0xA6, 0x45, 0x17, 0x00,
    0x51, 0x25, 0x17, 0x86, 0x01, 0xA7, 0x84, 0xEC, 0x8D, 0x00, 0xBA, 0xED, 0x01, 0xEC, 0x8D, 0x00,
    0xB6, 0xED, 0x03, 0x30, 0x05, 0x86, 0x01, 0x17, 0x00, 0x5D, 0xAE, 0x8D, 0x00, 0xA5, 0x10, 0xAE,
    0x8D, 0x00, 0xA2, 0xEC, 0x8D, 0x00, 0xA0, 0x17, 0x00, 0xA7, 0x35, 0xFF, 0x34, 0x7F, 0x1A, 0x50,
    0xA6, 0x8D, 0xFF, 0x45, 0x17, 0x00, 0x1B, 0x25, 0x17, 0xA6, 0x84, 0x27, 0x13, 0x6F, 0x84, 0xEC,
    0x01, 0xED, 0x8D, 0x00, 0x80, 0xEC, 0x03, 0xED, 0x8C, 0x7D, 0x30, 0x05, 0x4F, 0x17, 0x00, 0x27,
    0x35, 0xFF, 0xA1, 0x8C, 0x7B, 0x24, 0x1D, 0x34, 0x02, 0xEC, 0x8C, 0x70, 0x30, 0x8D, 0x00, 0xD9,
    0x30, 0x8B, 0x6D, 0xE4, 0x27, 0x09, 0xEC, 0x8C, 0x65, 0x30, 0x8B, 0x6A, 0xE4, 0x26, 0xF7, 0x35,
    0x02, 0x1C, 0xFE, 0x39, 0x1A, 0x01, 0x39, 0xA7, 0x8C, 0x50, 0xB6, 0xE7, 0xC3, 0x8A, 0x01, 0xB7,
    0xE7, 0xC3, 0x8D, 0x13, 0xB6, 0xE7, 0xC3, 0x84, 0xFE, 0xB7, 0xE7, 0xC3, 0x8D, 0x09, 0xB6, 0xE7,
    0xC3, 0x8A, 0x01, 0xB7, 0xE7, 0xC3, 0x39, 0x10, 0xAE, 0x8C, 0x2A, 0xA6, 0x8C, 0x2A, 0xA7, 0x8C,
    0x2A, 0xE6, 0x8C, 0x23, 0x34, 0x20, 0x6D, 0x8C, 0x21, 0x27, 0x06, 0xA6, 0xA0, 0xA7, 0x80, 0x20,
    0x04, 0xA6, 0x80, 0xA7, 0xA0, 0x5A, 0x26, 0xEE, 0x35, 0x20, 0x31, 0xA8, 0x28, 0x6A, 0x8C, 0x0B,
    0x26, 0xDF, 0x39, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x34, 0x36, 0xB6, 0xE7, 0xC3, 0x8A, 0x01, 0xB7, 0xE7, 0xC3, 0xAE, 0x62, 0x10, 0xAE, 0x64,
    0xE6, 0x61, 0x34, 0x04, 0x34, 0x20, 0xE6, 0x63, 0xA6, 0xA4, 0xA4, 0x84, 0xAA, 0x01, 0xA7, 0xA0,
    0x30, 0x04, 0x5A, 0x26, 0xF3, 0x35, 0x20, 0x31, 0xA8, 0x28, 0x6A, 0xE4, 0x26, 0xE6, 0x32, 0x61,
    0xB6, 0xE7, 0xC3, 0x84, 0xFE, 0xB7, 0xE7, 0xC3, 0xAE, 0x62, 0x10, 0xAE, 0x64, 0xE6, 0x61, 0x34,
    0x04, 0x34, 0x20, 0xE6, 0x63, 0xA6, 0xA4, 0xA4, 0x02, 0xAA, 0x03, 0xA7, 0xA4, 0x31, 0x21, 0x30,
    0x04, 0x5A, 0x26, 0xF1, 0x35, 0x20, 0x31, 0xA8, 0x28, 0x6A, 0xE4, 0x26, 0xE4, 0x32, 0x61, 0xB6,
    0xE7, 0xC3, 0x8A, 0x01, 0xB7, 0xE7, 0xC3, 0x35, 0xB6,
];

/// Variante du préambule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// MO5, attributs 8×1 (écran en `$0000`, banque `$A7C0`).
    Mo5Attr,
    /// TO7/70, TO8, TO9, attributs 8×1 (écran en `$4000`, banque `$E7C3`).
    ToAttr,
    /// Bitmap 4 (TO8, seule machine qui le propose ici).
    ToBitmap4,
    /// Bitmap 16 (TO8, seule machine qui le propose ici).
    ToBitmap16,
}

impl Variant {
    /// Variante d'un format et d'une machine.
    pub fn of(format: Format, target: ThomsonTarget) -> Self {
        match (format, target) {
            (Format::Attr(_), ThomsonTarget::Mo5) => Variant::Mo5Attr,
            (Format::Attr(_), ThomsonTarget::To) => Variant::ToAttr,
            (Format::Bitmap4, _) => Variant::ToBitmap4,
            (Format::Bitmap16, _) => Variant::ToBitmap16,
        }
    }

    /// Code assemblé.
    pub fn code(self) -> &'static [u8] {
        match self {
            Variant::Mo5Attr => &TS_MO5_ATTR,
            Variant::ToAttr => &TS_TO_ATTR,
            Variant::ToBitmap4 => &TS_TO_BM4,
            Variant::ToBitmap16 => &TS_TO_BM16,
        }
    }

    /// Position de l'en-tête des tampons de fond dans le code : décalage
    /// des tampons depuis la table (mot, poids fort d'abord), taille d'une
    /// fiche (mot), nombre (octet).
    pub fn slots_at(self) -> usize {
        match self {
            Variant::ToBitmap16 => 0x15C,
            _ => 0x15E,
        }
    }

    /// Machine et format de la routine de tracé.
    pub fn routine(self) -> (ThomsonTarget, Format) {
        use crate::native::thomson::AttrLayout;
        match self {
            Variant::Mo5Attr => (ThomsonTarget::Mo5, Format::Attr(AttrLayout::Mo5)),
            Variant::ToAttr => (ThomsonTarget::To, Format::Attr(AttrLayout::To770)),
            Variant::ToBitmap4 => (ThomsonTarget::To, Format::Bitmap4),
            Variant::ToBitmap16 => (ThomsonTarget::To, Format::Bitmap16),
        }
    }

    /// Source complète (préambule et routine).
    pub fn source(self) -> String {
        let (target, format) = self.routine();
        let (bank, screen) = match target {
            ThomsonTarget::Mo5 => ("$A7C0", "00"),
            ThomsonTarget::To => ("$E7C3", "40"),
        };
        let shift = if self == Variant::ToBitmap16 { 2 } else { 3 };
        let draw = match format {
            Format::Attr(_) => "th_draw_attr",
            Format::Bitmap4 => "th_draw_bm4",
            Format::Bitmap16 => "th_draw_bm16",
        };
        let stub = TS_STUB
            .replace("{BANK}", bank)
            .replace("{SCREEN}", screen)
            .replace("{SHIFT}", &shift.to_string())
            .replace("{SHIFTS}", &"        lsra\n        rorb\n".repeat(shift))
            .replace("{DRAW}", draw);
        format!(
            "{stub}{}ts_table:\n",
            crate::asm::thomson_draw_routine(target, format)
        )
    }
}

/// Données d'un sprite : frames `thomson-linear`, dimensions.
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Frames.
    pub frames: Vec<Vec<u8>>,
    /// Largeur en unités (octets d'écran, groupes de 4 points en bitmap 16).
    pub units: u8,
    /// Hauteur en lignes.
    pub height: u8,
}

/// Taille d'une fiche de tampon de fond : indicateur, adresse, largeur,
/// hauteur, puis les octets des banques forme et couleur.
pub fn slot_size(sprites: &[SpriteData]) -> usize {
    let w = sprites
        .iter()
        .map(|s| usize::from(s.units))
        .max()
        .unwrap_or(0);
    let h = sprites
        .iter()
        .map(|s| usize::from(s.height))
        .max()
        .unwrap_or(0);
    5 + 2 * w * h
}

/// Bloc complet et son adresse (juste sous `top + 1`) : code, table
/// (nombre de sprites, 8 octets par sprite, décalages et tailles poids fort
/// d'abord), frames, puis `slots` tampons mis à zéro.
///
/// # Erreurs
/// Aucun sprite ou plus de 31, aucune frame ou plus de 255, dimensions hors
/// de l'écran, frame de taille incohérente, bloc trop gros.
pub fn blob(
    variant: Variant,
    sprites: &[SpriteData],
    slots: u8,
    top: u16,
) -> Result<(u16, Vec<u8>), FormatError> {
    if sprites.is_empty() || sprites.len() > 31 {
        return Err(FormatError::Unsupported(tr!(
            "{} sprite(s) : 1 à 31 par programme",
            sprites.len()
        )));
    }
    let (_, format) = variant.routine();
    for (n, s) in sprites.iter().enumerate() {
        if s.frames.is_empty() || s.frames.len() > 255 {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} : {} frame(s), 1 à 255",
                s.frames.len()
            )));
        }
        if s.units == 0 || s.units > 40 || s.height == 0 || s.height > 200 {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} : {} unité(s) × {} ligne(s) hors de l'écran",
                s.units,
                s.height
            )));
        }
        let size = usize::from(s.units) * usize::from(s.height) * format.stride();
        if s.frames.iter().any(|f| f.len() != size) {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} : frame de taille différente de {size} octets"
            )));
        }
    }
    let code = variant.code();
    let size = slot_size(sprites);
    let table = 1 + 8 * sprites.len();
    let frames: usize = sprites.iter().flat_map(|s| &s.frames).map(Vec::len).sum();
    let len = code.len() + table + frames + usize::from(slots) * size;
    if len > 0x4000 {
        return Err(FormatError::Unsupported(tr!(
            "bloc de {len} octets : 16 Kio au plus (réduire frames, sprites ou tampons)"
        )));
    }
    let base = (usize::from(top) + 1 - len) as u16;
    let mut out = code.to_vec();
    out.push(sprites.len() as u8);
    let mut data = table;
    for s in sprites {
        let fsize = s.frames[0].len();
        out.extend((data as u16).to_be_bytes());
        out.extend((fsize as u16).to_be_bytes());
        out.extend([s.frames.len() as u8, s.units, s.height, 0]);
        data += s.frames.len() * fsize;
    }
    for f in sprites.iter().flat_map(|s| &s.frames) {
        out.extend_from_slice(f);
    }
    if slots > 0 {
        let at = variant.slots_at();
        let offset = (out.len() - code.len()) as u16;
        out[at..at + 2].copy_from_slice(&offset.to_be_bytes());
        out[at + 2..at + 4].copy_from_slice(&(size as u16).to_be_bytes());
        out[at + 4] = slots;
        out.resize(out.len() + usize::from(slots) * size, 0);
    }
    Ok((base, out))
}

/// Exemple : premier sprite animé au centre de l'écran.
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
    /// Variante du préambule.
    pub variant: Variant,
    /// Dernière adresse utilisable par le BASIC (le bloc finit là).
    pub top: u16,
    /// TO8 et TO9 : valeur de `$E7DC` et octets de palette EF9369.
    pub to8: Option<(u8, &'a [u8])>,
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
    /// Adresse du bloc.
    pub base: u16,
    /// Taille du bloc (tampons compris).
    pub blob_len: usize,
    /// Tampons de fond : adresse et taille d'une fiche.
    pub slots_at: Option<(u16, usize)>,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
}

/// Mémoire libre du BASIC 1.0 au démarrage (`FRE(0)` relevé dans dcmoto :
/// MO5 31 008, TO8 30 883, TO9 30 869 octets) : borne du programme et du
/// bloc réunis. Par prudence, la plus petite valeur des TO (celle du TO9)
/// sert pour tous, TO8 et TO7/70 compris.
fn free_memory(top: u16) -> usize {
    if top == 0x9FFF { 31_008 } else { 30_869 }
}

/// Programme complet.
///
/// # Erreurs
/// Bloc refusé par [`blob`], programme et bloc trop gros pour la mémoire
/// du BASIC, numéros de ligne au-delà de 63 999.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let (base, full) = blob(p.variant, p.sprites, p.slots, p.top)?;
    let size = slot_size(p.sprites);
    let loaded = full.len() - usize::from(p.slots) * size;
    let bytes = &full[..loaded];
    let slots_at = (p.slots > 0).then_some((base + loaded as u16, size));
    let hex = text(p, base, bytes, full.len(), slots_at, DataFormat::Hex)?;
    let dec = text(p, base, bytes, full.len(), slots_at, DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.0.len() <= dec.0.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let ((text, example_line), other_len) = match chosen {
        DataFormat::Hex => (hex, dec.0.len()),
        DataFormat::Decimal => (dec, hex.0.len()),
    };
    // Estimation prudente : le programme tokenisé est plus court que son
    // texte ; marge de 1 Kio pour les variables et les chaînes (CLEAR 300).
    if text.len() + 1024 + full.len() > free_memory(p.top) {
        return Err(FormatError::Unsupported(tr!(
            "programme de {} caractères et bloc de {} octets : trop gros pour la mémoire du BASIC 1.0 ; réduire le nombre de frames (--opt frames=) ou de sprites",
            text.len(),
            full.len()
        )));
    }
    Ok(Generated {
        text,
        data: chosen,
        other_len,
        base,
        blob_len: full.len(),
        slots_at,
        example_line,
    })
}

/// Paramètres de l'affichage du sprite 0 à la frame `F` en (`x`, `y`).
fn show(x: u32, y: u32, slot: u8) -> String {
    format!(
        "POKE B+4,0:POKE B+5,{}:POKE B+6,{}:POKE B+7,{y}:POKE B+8,F:POKE B+9,{slot}:EXEC B",
        x / 256,
        x % 256
    )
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
        .take(60)
        .collect();
    prog.line(format!("REM {title}"));
    prog.line(
        t("REM EXEC B : POKE B+4,SPRITE:POKE B+5,INT(X/256):POKE B+6,X AND 255").to_uppercase(),
    );
    prog.line(t("REM POKE B+7,Y:POKE B+8,FRAME:POKE B+9,TAMPON (255 : SANS FOND)").to_uppercase());
    if slots_at.is_some() {
        prog.line(t("REM FOND : POKE B+9,TAMPON:EXEC B+2 LE RESTAURE").to_uppercase());
    }
    let (_, format_) = p.variant.routine();
    let ppu = format_.pixels_per_unit();
    let width = 40 * ppu;
    prog.line(
        tr!(
            "REM X 0-{} (PAR {ppu}), Y 0-199 ; BLOC DE {full_len} OCTETS EN {base}",
            width - 1
        )
        .to_uppercase(),
    );
    prog.line(format!("CLEAR 300,{}", base - 1));
    prog.line("CLS");
    if let Some((mode, palette)) = p.to8 {
        prog.line("POKE &HE7DB,0");
        for chunk in palette.chunks(8) {
            let parts: Vec<String> = chunk.iter().map(|v| format!("POKE &HE7DA,{v}")).collect();
            prog.line(parts.join(":"));
        }
        prog.line(format!("POKE &HE7DC,{mode}"));
    }
    prog.line(format!("B={base}:A=B:READ N"));
    prog.line("FOR L=1 TO N");
    match format {
        DataFormat::Hex => {
            prog.line("READ D$,C:S=0:FOR I=1 TO LEN(D$) STEP 2");
            prog.line("V=VAL(\"&H\"+MID$(D$,I,2)):POKE A,V:A=A+1:S=S+V:NEXT I");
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
    if let Some((at, size)) = slots_at {
        prog.line(format!(
            "FOR I=0 TO {}:POKE {at}+I*{size},0:NEXT I",
            p.slots - 1
        ));
    }
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let delay = (250.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        let last = ex.frames.saturating_sub(1);
        let x = width.saturating_sub(ex.width) / 2 / ppu * ppu;
        let y = 200u32.saturating_sub(ex.height) / 2;
        let erase = if slots_at.is_some() {
            "POKE B+9,0:EXEC B+2"
        } else {
            "CLS"
        };
        let first = prog.line(format!("FOR F=0 TO {last}:{erase}"));
        example_line = Some(first);
        prog.line(show(x, y, if slots_at.is_some() { 0 } else { 255 }));
        prog.line(format!("FOR T=1 TO {delay}:NEXT T:NEXT F:GOTO {first}"));
    }
    prog.line("END");
    let payloads = super::data_payloads(bytes, format);
    prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    if prog.last_number().unwrap_or(0) > 63_999 {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de 63999 (réduire --opt ligne= ou --opt pas=)"
        )));
    }
    Ok((prog.text(), example_line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprites() -> Vec<SpriteData> {
        vec![SpriteData {
            frames: vec![vec![0x0F, 0xF0, 0x12, 0x00], vec![0xFF, 0x00, 0x00, 0xFF]],
            units: 1,
            height: 1,
        }]
    }

    #[test]
    fn blob_layout() {
        let (base, b) = blob(Variant::ToAttr, &sprites(), 0, 0xDFFF).unwrap();
        let t = TS_TO_ATTR.len();
        assert_eq!(usize::from(base) + b.len(), 0xE000);
        assert_eq!(&b[t..t + 9], &[1, 0, 9, 0, 4, 2, 1, 1, 0]);
        assert_eq!(
            &b[t + 9..],
            &[0x0F, 0xF0, 0x12, 0x00, 0xFF, 0x00, 0x00, 0xFF]
        );
        assert_eq!(slot_size(&sprites()), 7);
        let (base3, f) = blob(Variant::ToAttr, &sprites(), 3, 0xDFFF).unwrap();
        assert_eq!(usize::from(base3) + f.len(), 0xE000);
        let at = Variant::ToAttr.slots_at();
        assert_eq!(&f[at..at + 5], &[0, 17, 0, 7, 3]);
        assert!(f[b.len()..].iter().all(|&x| x == 0));
        assert_eq!(&b[at..at + 5], &[0; 5]);
        let (mo5, _) = blob(Variant::Mo5Attr, &sprites(), 0, 0x9FFF).unwrap();
        assert!(mo5 < 0xA000);
        assert!(blob(Variant::ToAttr, &[], 0, 0xDFFF).is_err());
        let bad = vec![SpriteData {
            frames: vec![vec![0; 3]],
            units: 1,
            height: 1,
        }];
        assert!(blob(Variant::ToAttr, &bad, 0, 0xDFFF).is_err());
        let big = vec![SpriteData {
            frames: vec![vec![0; 4 * 40 * 200]; 3],
            units: 40,
            height: 200,
        }];
        assert!(blob(Variant::ToAttr, &big, 0, 0xDFFF).is_err());
    }

    #[test]
    fn programs() {
        let s = sprites();
        let pal = [0x00u8, 0x0F, 0xF0, 0x0F];
        let mut p = Params {
            variant: Variant::Mo5Attr,
            top: 0x9FFF,
            to8: None,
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
        assert!(g.text.contains(&format!("CLEAR 300,{}\n", g.base - 1)));
        assert!(g.text.contains("FOR F=0 TO 1:CLS\n"));
        assert!(
            g.text
                .contains("POKE B+5,0:POKE B+6,152:POKE B+7,99:POKE B+8,F:POKE B+9,255:EXEC B\n")
        );
        assert!(!g.text.contains("E7DC"));
        assert_eq!(g.text, g.text.to_uppercase());
        p.variant = Variant::ToBitmap16;
        p.top = 0xDFFF;
        p.to8 = Some((0x7B, &pal));
        p.slots = 2;
        p.data = Some(DataFormat::Decimal);
        p.sprites = &s;
        let g = program(&p).unwrap();
        assert!(g.text.contains(
            " POKE &HE7DB,0
"
        ));
        assert!(g.text.contains(
            " POKE &HE7DA,0:POKE &HE7DA,15:POKE &HE7DA,240:POKE &HE7DA,15
"
        ));
        assert!(g.text.contains("POKE &HE7DC,123\n"));
        assert!(g.text.contains("READ K:S=0"));
        assert!(g.text.contains("FOR F=0 TO 1:POKE B+9,0:EXEC B+2\n"));
        assert!(
            g.text
                .contains("POKE B+5,0:POKE B+6,76:POKE B+7,99:POKE B+8,F:POKE B+9,0:EXEC B\n")
        );
        let (at, size) = g.slots_at.unwrap();
        assert_eq!(usize::from(at) + 2 * size, usize::from(g.base) + g.blob_len);
        p.start = 63_990;
        assert!(program(&p).is_err());
    }

    /// Les quatre variantes correspondent à vasm (`VASM6809`, `PATH` ou
    /// `~/Logiciels/vbcc/bin/vasm6809_oldstyle`), assemblées à deux
    /// origines : code identique, donc indépendant de la position.
    #[test]
    fn code_matches_vasm_and_is_position_independent() {
        let vasm = std::env::var_os("VASM6809")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::process::Command::new("vasm6809_oldstyle")
                    .arg("-v")
                    .output()
                    .ok()
                    .map(|_| "vasm6809_oldstyle".into())
            })
            .or_else(|| {
                std::env::var("HOME")
                    .map(|h| std::path::Path::new(&h).join("Logiciels/vbcc/bin/vasm6809_oldstyle"))
                    .ok()
                    .filter(|p| p.exists())
            });
        let Some(vasm) = vasm else {
            eprintln!("vasm6809_oldstyle absent : code non comparé");
            return;
        };
        let dir = std::env::temp_dir().join(format!("ts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for v in [
            Variant::Mo5Attr,
            Variant::ToAttr,
            Variant::ToBitmap4,
            Variant::ToBitmap16,
        ] {
            for org in ["$0000", "$1234"] {
                std::fs::write(
                    dir.join("b.s"),
                    format!("        org {org}\n{}", v.source()),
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
                    v.code().to_vec(),
                    "{v:?} {org}"
                );
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
