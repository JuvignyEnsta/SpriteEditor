//! Coleco ADAM : programmes **SmartBASIC v1.0** (Coleco / Lazer
//! MicroSystems, 1983) qui affichent les sprites (`adam-smartbasic`,
//! ADR-080).
//!
//! ## Ce que SmartBASIC offre, et ce qui manque
//!
//! Faits relevés dans MAME 0.264 (pilote `adam`, disquette SmartBASIC v1.0
//! de la collection TOSEC) par les sondes de `sprite-verify adam-smartbasic`
//! (journal des écritures sur le port de contrôle du VDP, mémoire et VRAM
//! relues ; section `[adam-smartbasic]` de `docs/hardware/verification.md`) :
//!
//! - `HGR` et `HGR2` passent le VDP en **Graphic II** (registres R0 = `$02`,
//!   R1 = `$C0` : écran allumé, **interruption du VDP coupée**, sprites 8×8
//!   non agrandis ; R2 = `$06`, R3 = `$7F`, R4 = `$07`, R5 = `$3F`, R6 =
//!   `$07`, R7 = `$01`) : **couleurs en `$0000`**, **motifs en `$2000`**
//!   (6 144 octets chacune, un octet par segment de 8×1), noms en `$1800`
//!   (0 à 255 dans chaque tiers ; `HGR` garde 4 lignes de texte en bas),
//!   attributs des sprites en `$1F80`, motifs des sprites en `$3800`.
//!   `HGR2` efface l'écran : motifs à 0, couleurs `$11` (noir sur noir),
//!   attributs des 32 sprites à 0 (Y = 0 : 32 sprites transparents sur les
//!   lignes 1 à 8) ;
//! - SmartBASIC n'a **aucune instruction** pour la VRAM ni les registres du
//!   VDP (pas de `VPOKE`, `OUT`, `INP`, `SPRITE`) : ses mots-clés relus
//!   en mémoire sont ceux d'Applesoft (plus `SPEED`, `RECALL`, `STORE`…) ;
//!   `POKE`/`PEEK` n'atteignent que la RAM du Z80 ; `AND`/`OR` sont
//!   **logiques** (résultat 0 ou 1). `HPLOT`/`HCOLOR` ne posent que des
//!   points à la couleur de tracé dans la table des couleurs : ni masque, ni
//!   couleur des bits à 0, ni sprites matériels ;
//! - `CALL adresse` exécute du code Z80 ; EOS (en RAM, table de sauts en
//!   `$FC30`–`$FD5F`) fournit `WRITE_VRAM` (`$FD1A` : HL tampon, DE adresse
//!   VRAM, BC nombre d'octets), `READ_VRAM` (`$FD1D`, mêmes registres) et
//!   `WRITE_REGISTER` (`$FD20` : B registre, C valeur ; EOS garde une copie
//!   de R0 et R1). Leurs boucles (`OUTI`/`INI`, `NOP`, `NOP`, `JR NZ`)
//!   espacent les accès de 36 cycles, 10 µs à 3,58 MHz : plus que les 8 µs
//!   qu'exige le Graphic II écran allumé (*EOS Programmer's Manual*, table
//!   de sauts ; code relu dans la RAM de l'émulateur) ;
//! - au chargement, les variables commencent à `LOMEM` = `$6C2C` (27 692) ;
//!   le programme est rangé **sous** `$D184` et descend ; `FRE(0)` vaut
//!   **25 944** sans programme. `LOMEM: n` dans un programme relève le
//!   début des variables sans l'interrompre : la zone `$6C2C`–`n` n'est
//!   plus touchée par SmartBASIC. Une variable numérique occupe 10 octets,
//!   une chaîne 8 plus son texte, un tableau 8 (+ 2 par dimension au-delà de
//!   la première) plus 5 par élément ;
//! - les programmes se chargent depuis un fichier **texte** de type `A`
//!   (lignes terminées par CR) que SmartBASIC tokenise : `LOAD NOM,D6`
//!   (lecteur de disquette 2 ; `D5` = lecteur 1, celui de SmartBASIC) ;
//!   voir [`crate::native::adam_dsk`].
//!
//! ## Technique retenue : une petite routine Z80 qui appelle EOS
//!
//! Sans accès à la VRAM depuis le BASIC, un programme sans code machine ne
//! peut ni charger un motif de sprite, ni placer un sprite, ni masquer un
//! segment Graphic II. Le programme poke donc en `$6C40` (27 712, juste
//! au-dessus du `LOMEM` d'origine, protégé par `LOMEM:`) une routine de
//! [`ROUTINE`] octets ([`ROUTINE_SOURCE`], sjasmplus) qui **n'écrit jamais
//! les ports du VDP elle-même** : elle passe par `WRITE_VRAM`, `READ_VRAM`
//! et `WRITE_REGISTER` d'EOS (temporisation sûre écran allumé, copie des
//! registres d'EOS à jour). Quatre entrées, paramètres poke-és dans un bloc
//! fixe ([`PARAMS`]) :
//!
//! - `B+0` copie RAM → VRAM (`p_src`, `p_vram`, `p_len` ; `p_vram` avance) ;
//! - `B+5` écrit un registre du VDP (`p_reg`, `p_val`) ;
//! - `B+10` affiche une frame `tms-graphic2` masquée : pour chaque segment,
//!   motif = (motif AND masque) OR données et couleur = (couleur AND
//!   couleur_and) OR couleur_or, exactement comme
//!   [`crate::native::tms_graphic2::Screen::draw`] ; si `p_slot` ≠ 0, les
//!   octets d'origine (motif puis couleur de chaque segment) sont d'abord
//!   rangés dans ce tampon, précédés de la géométrie ;
//! - `B+15` restaure le tampon `p_slot` puis le marque vide (une seconde
//!   restauration ne fait rien).
//!
//! **Sprites matériels** (`hw-sprite`, `hw-composite`, grille × couches) :
//! mêmes motifs que `msx1-patterns`, écrits en `$3800` ; R1 = `$C0` + 2
//! (16×16) + 1 (agrandis) ; les 32 attributs sont d'abord cachés (Y = 209,
//! ligne 210, sous l'écran : sinon les 32 sprites à Y = 0 de `HGR2`
//! occuperaient les lignes 1 à 8 et en cacheraient d'autres par la limite de
//! 4 sprites par ligne). *Afficher* (`H` premier sprite matériel, `S`, `F`,
//! `X`, `Y` en pixels, haut du sprite sur la ligne `Y`) écrit les 4 octets
//! de chaque sprite matériel de l'objet : Y − 1 (255 pour la ligne 0), X,
//! motif, couleur ; une tuile dont la ligne dépasse 191 ou la colonne 255 est
//! cachée (Y = 209), ce qui évite aussi l'octet 208 qui arrêterait la table.
//!
//! **Graphic II** (`sw-graphic2`) : frames décodées dans une table en RAM
//! (au-dessus de la routine, sous `LOMEM`), tampons de fond après elle.
//! *Afficher* (`S`, `F`, `C` colonne de segments 0–31, `L` ligne 0–191, `T`
//! tampon) ; un appel dont le sprite ne tiendrait pas entier à l'écran, ou
//! dont la frame ou le sprite n'existent pas, ne dessine rien.

use super::{DataFormat, Program, data_payloads};
use crate::basic::msx::SpriteData;
use crate::error::FormatError;
use sprite_i18n::{t, tr};

/// Adresse de la routine (`B`) : 27 712, juste au-dessus du `LOMEM`
/// d'origine de SmartBASIC v1.0.
pub const BASE: u16 = 0x6C40;
/// `LOMEM` de SmartBASIC v1.0 au chargement (début des variables).
pub const DEFAULT_LOMEM: u16 = 0x6C2C;
/// `FRE(0)` de SmartBASIC v1.0 sans programme : octets libres entre
/// `LOMEM` et le programme.
pub const FREE_BYTES: usize = 25_944;
/// Décalage du bloc de paramètres depuis [`BASE`].
pub const PARAMS: u16 = 20;
/// Adresse de la chaîne « V1.0 » de la bannière de SmartBASIC v1.0
/// (« Coleco SmartBASIC V1.0 » en `$0449`) : le programme vérifie `V`, `1`
/// et `0` avant de poker la routine.
pub const SIGNATURE: u16 = 1108;
/// Adresse VRAM des attributs des sprites (R5 = `$3F` de `HGR2`).
pub const SPRITE_ATTRIBUTES: u16 = 0x1F80;
/// Adresse VRAM des motifs des sprites (R6 = `$07`).
pub const SPRITE_PATTERNS: u16 = 0x3800;
/// Octet Y d'un sprite caché (ligne 210, sous l'écran ; pas 208, qui
/// arrêterait la table des attributs).
pub const HIDDEN_Y: u8 = 209;
/// Premier numéro de ligne interdit (SmartBASIC, comme Applesoft : 0 à
/// 63 999).
pub const MAX_LINE: u32 = 63_999;
/// Longueur maximale d'une ligne de programme produite (numéro compris).
pub const MAX_LINE_LEN: usize = 100;

/// Source sjasmplus de la routine (`BASE` = 27 712) ; [`ROUTINE`] en est
/// le binaire.
pub const ROUTINE_SOURCE: &str = r#"; ---------------------------------------------------------------------------
; adam_sb : routine des programmes SmartBASIC v1.0 du Coleco ADAM (export adam-smartbasic).
; CPU Z80, assembleur sjasmplus.
; Chargée par le programme BASIC en 27712 ($6C40), au-dessus du LOMEM d'origine ($6C2C), protégée par LOMEM:.
; Aucun accès direct aux ports du VDP : tout passe par EOS (table de sauts en RAM).
; Les boucles d'EOS espacent les accès à la VRAM de 36 cycles (10 µs) : assez écran allumé.
; Tables de HGR/HGR2 : couleurs en $0000, motifs en $2000 (Graphic II).
; CALL 27712 : copie ; CALL 27717 : registre ; CALL 27722 : affichage masqué ; CALL 27727 : restauration du fond.
; Registres préservés pour SmartBASIC : IX, IY, BC', DE', HL', AF'.
; ---------------------------------------------------------------------------
        DEVICE NOSLOT64K
BASE            EQU 0x6C40
EOS_WRITE_VRAM  EQU 0xFD1A      ; HL tampon, DE adresse VRAM, BC nombre
EOS_READ_VRAM   EQU 0xFD1D      ; HL tampon, DE adresse VRAM, BC nombre
EOS_WRITE_REG   EQU 0xFD20      ; B registre, C valeur
G2_PATTERNS     EQU 0x2000
G2_COLOURS      EQU 0x0000
        ORG BASE
vram_write:     ld hl, do_vram_write    ; B+0 : p_len octets de p_src en p_vram
                jr wrap
reg_write:      ld hl, do_reg_write     ; B+5 : registre p_reg = p_val
                jr wrap
g2_draw:        ld hl, do_g2_draw       ; B+10 : frame masquée (tms-graphic2)
                jr wrap
g2_restore:     ld hl, do_g2_restore    ; B+15 : restaure le tampon p_slot
                jr wrap
p_src:  dw 0            ; B+20 : tampon (copie) ou frame (affichage)
p_vram: dw 0            ; B+22 : adresse VRAM (avance après la copie)
p_len:  dw 0            ; B+24 : nombre d'octets
p_reg:  db 0            ; B+26 : registre du VDP
p_val:  db 0            ; B+27 : valeur
p_cols: db 0            ; B+28 : largeur en segments (1-32)
p_rows: db 0            ; B+29 : hauteur en lignes (1-192)
p_col:  db 0            ; B+30 : colonne 0-31
p_line: db 0            ; B+31 : ligne 0-191
p_slot: dw 0            ; B+32 : tampon de fond (0 : aucun)
wrap:
        push ix
        push iy
        exx
        push bc
        push de
        push hl
        exx
        ex af, af'
        push af
        ex af, af'
        call jp_hl
        ex af, af'
        pop af
        ex af, af'
        exx
        pop hl
        pop de
        pop bc
        exx
        pop iy
        pop ix
        ret
jp_hl:  jp (hl)

do_vram_write:
        ld hl, (p_src)
        ld de, (p_vram)
        ld bc, (p_len)
        push de
        push bc
        call EOS_WRITE_VRAM
        pop bc
        pop hl
        add hl, bc
        ld (p_vram), hl
        ret

do_reg_write:
        ld a, (p_reg)
        ld b, a
        ld a, (p_val)
        ld c, a
        jp EOS_WRITE_REG

; Affichage : en-tête du tampon (largeur, hauteur, colonne, ligne), puis parcours en mode 0.
do_g2_draw:
        ld hl, (p_slot)
        ld a, h
        or l
        jr z, gd_noslot
        ld a, (p_cols)
        ld (hl), a
        inc hl
        ld a, (p_rows)
        ld (hl), a
        inc hl
        ld a, (p_col)
        ld (hl), a
        inc hl
        ld a, (p_line)
        ld (hl), a
        inc hl
gd_noslot:
        ld (v_save), hl         ; 0 : pas de sauvegarde
        ld hl, (p_src)
        ld (v_src), hl
        xor a
        jr g2_walk

; Restauration : géométrie relue dans le tampon, marqué vide (largeur 0), puis parcours en mode 1.
do_g2_restore:
        ld hl, (p_slot)
        ld a, (hl)
        or a
        ret z
        ld (p_cols), a
        ld (hl), 0
        inc hl
        ld a, (hl)
        ld (p_rows), a
        inc hl
        ld a, (hl)
        ld (p_col), a
        inc hl
        ld a, (hl)
        ld (p_line), a
        inc hl
        ld (v_save), hl
        ld a, 1
; Parcours : lignes de haut en bas, segments de gauche à droite.
; Offset : 256 × (ligne / 8) + 8 × colonne + (ligne AND 7) ; motif puis couleur.
g2_walk:
        ld (v_mode), a
        ld a, (p_line)
        ld (v_y), a
        ld a, (p_rows)
        ld (v_rows), a
gw_row:
        ld a, (p_col)
        ld (v_x), a
        ld a, (p_cols)
        ld (v_n), a
gw_seg:
        ld a, (v_y)
        and 7
        ld c, a
        ld a, (v_x)
        add a, a
        add a, a
        add a, a
        or c
        ld e, a
        ld a, (v_y)
        rrca
        rrca
        rrca
        and 0x1F
        ld d, a
        push de
        add a, G2_PATTERNS >> 8
        ld d, a
        call g2_byte
        pop de
        ld a, d
        add a, G2_COLOURS >> 8
        ld d, a
        call g2_byte
        ld hl, v_x
        inc (hl)
        ld hl, v_n
        dec (hl)
        jr nz, gw_seg
        ld hl, v_y
        inc (hl)
        ld hl, v_rows
        dec (hl)
        jr nz, gw_row
        ret

; Un octet VRAM d'adresse DE ; mode 0 : lu, sauvé si v_save <> 0.
; Mode 0 : (octet AND (v_src)) OR (v_src + 1), v_src += 2 ; mode 1 : octet sauvé.
g2_byte:
        ld (v_addr), de
        ld a, (v_mode)
        or a
        jr nz, gb_restore
        ld hl, v_tmp
        ld bc, 1
        call EOS_READ_VRAM
        ld hl, (v_save)
        ld a, h
        or l
        jr z, gb_nosave
        ld a, (v_tmp)
        ld (hl), a
        inc hl
        ld (v_save), hl
gb_nosave:
        ld hl, (v_src)
        ld a, (v_tmp)
        and (hl)
        inc hl
        or (hl)
        inc hl
        ld (v_src), hl
        jr gb_write
gb_restore:
        ld hl, (v_save)
        ld a, (hl)
        inc hl
        ld (v_save), hl
gb_write:
        ld (v_tmp), a
        ld de, (v_addr)
        ld hl, v_tmp
        ld bc, 1
        jp EOS_WRITE_VRAM

v_mode: db 0
v_y:    db 0
v_rows: db 0
v_x:    db 0
v_n:    db 0
v_tmp:  db 0
v_addr: dw 0
v_src:  dw 0
v_save: dw 0
fin:
        SAVEBIN "adam_sb.bin", BASE, fin-BASE
"#;

/// Binaire de [`ROUTINE_SOURCE`] (sjasmplus 1.21, origine [`BASE`]) ;
/// le test `routine_matches_sjasmplus` le recompare quand sjasmplus est
/// installé.
pub const ROUTINE: [u8; 339] = [
    0x21, 0x7F, 0x6C, 0x18, 0x1D, 0x21, 0x96, 0x6C, 0x18, 0x18, 0x21, 0xA1, 0x6C, 0x18, 0x13, 0x21,
    0xC8, 0x6C, 0x18, 0x0E, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0xDD, 0xE5, 0xFD, 0xE5, 0xD9, 0xC5, 0xD5, 0xE5, 0xD9, 0x08, 0xF5, 0x08, 0xCD, 0x7E,
    0x6C, 0x08, 0xF1, 0x08, 0xD9, 0xE1, 0xD1, 0xC1, 0xD9, 0xFD, 0xE1, 0xDD, 0xE1, 0xC9, 0xE9, 0x2A,
    0x54, 0x6C, 0xED, 0x5B, 0x56, 0x6C, 0xED, 0x4B, 0x58, 0x6C, 0xD5, 0xC5, 0xCD, 0x1A, 0xFD, 0xC1,
    0xE1, 0x09, 0x22, 0x56, 0x6C, 0xC9, 0x3A, 0x5A, 0x6C, 0x47, 0x3A, 0x5B, 0x6C, 0x4F, 0xC3, 0x20,
    0xFD, 0x2A, 0x60, 0x6C, 0x7C, 0xB5, 0x28, 0x14, 0x3A, 0x5C, 0x6C, 0x77, 0x23, 0x3A, 0x5D, 0x6C,
    0x77, 0x23, 0x3A, 0x5E, 0x6C, 0x77, 0x23, 0x3A, 0x5F, 0x6C, 0x77, 0x23, 0x22, 0x91, 0x6D, 0x2A,
    0x54, 0x6C, 0x22, 0x8F, 0x6D, 0xAF, 0x18, 0x20, 0x2A, 0x60, 0x6C, 0x7E, 0xB7, 0xC8, 0x32, 0x5C,
    0x6C, 0x36, 0x00, 0x23, 0x7E, 0x32, 0x5D, 0x6C, 0x23, 0x7E, 0x32, 0x5E, 0x6C, 0x23, 0x7E, 0x32,
    0x5F, 0x6C, 0x23, 0x22, 0x91, 0x6D, 0x3E, 0x01, 0x32, 0x87, 0x6D, 0x3A, 0x5F, 0x6C, 0x32, 0x88,
    0x6D, 0x3A, 0x5D, 0x6C, 0x32, 0x89, 0x6D, 0x3A, 0x5E, 0x6C, 0x32, 0x8A, 0x6D, 0x3A, 0x5C, 0x6C,
    0x32, 0x8B, 0x6D, 0x3A, 0x88, 0x6D, 0xE6, 0x07, 0x4F, 0x3A, 0x8A, 0x6D, 0x87, 0x87, 0x87, 0xB1,
    0x5F, 0x3A, 0x88, 0x6D, 0x0F, 0x0F, 0x0F, 0xE6, 0x1F, 0x57, 0xD5, 0xC6, 0x20, 0x57, 0xCD, 0x3E,
    0x6D, 0xD1, 0x7A, 0xC6, 0x00, 0x57, 0xCD, 0x3E, 0x6D, 0x21, 0x8A, 0x6D, 0x34, 0x21, 0x8B, 0x6D,
    0x35, 0x20, 0xD0, 0x21, 0x88, 0x6D, 0x34, 0x21, 0x89, 0x6D, 0x35, 0x20, 0xBA, 0xC9, 0xED, 0x53,
    0x8D, 0x6D, 0x3A, 0x87, 0x6D, 0xB7, 0x20, 0x27, 0x21, 0x8C, 0x6D, 0x01, 0x01, 0x00, 0xCD, 0x1D,
    0xFD, 0x2A, 0x91, 0x6D, 0x7C, 0xB5, 0x28, 0x08, 0x3A, 0x8C, 0x6D, 0x77, 0x23, 0x22, 0x91, 0x6D,
    0x2A, 0x8F, 0x6D, 0x3A, 0x8C, 0x6D, 0xA6, 0x23, 0xB6, 0x23, 0x22, 0x8F, 0x6D, 0x18, 0x08, 0x2A,
    0x91, 0x6D, 0x7E, 0x23, 0x22, 0x91, 0x6D, 0x32, 0x8C, 0x6D, 0xED, 0x5B, 0x8D, 0x6D, 0x21, 0x8C,
    0x6D, 0x01, 0x01, 0x00, 0xC3, 0x1A, 0xFD, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00,
];

/// Adresses des entrées et des paramètres de la routine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entries;

impl Entries {
    /// Copie RAM → VRAM.
    pub const VRAM_WRITE: u16 = BASE;
    /// Écriture d'un registre du VDP.
    pub const REG_WRITE: u16 = BASE + 5;
    /// Affichage Graphic II masqué.
    pub const G2_DRAW: u16 = BASE + 10;
    /// Restauration d'un tampon de fond.
    pub const G2_RESTORE: u16 = BASE + 15;
    /// `p_src` (2 octets).
    pub const SRC: u16 = BASE + PARAMS;
    /// `p_vram` (2 octets).
    pub const VRAM: u16 = BASE + PARAMS + 2;
    /// `p_len` (2 octets).
    pub const LEN: u16 = BASE + PARAMS + 4;
    /// `p_reg`.
    pub const REG: u16 = BASE + PARAMS + 6;
    /// `p_val`.
    pub const VAL: u16 = BASE + PARAMS + 7;
    /// `p_cols`.
    pub const COLS: u16 = BASE + PARAMS + 8;
    /// `p_rows`.
    pub const ROWS: u16 = BASE + PARAMS + 9;
    /// `p_col`.
    pub const COL: u16 = BASE + PARAMS + 10;
    /// `p_line`.
    pub const LINE: u16 = BASE + PARAMS + 11;
    /// `p_slot` (2 octets).
    pub const SLOT: u16 = BASE + PARAMS + 12;
}

/// Trois octets libres après la routine (le premier sert de témoin à
/// `sprite-verify adam-smartbasic`, les deux suivants y reçoivent `FRE(0)`).
pub const SPARE: u16 = BASE + ROUTINE.len() as u16;
/// Début de la zone de données (tampon des sprites matériels, tables
/// Graphic II), après la routine et ses trois octets libres.
pub const DATA_AREA: u16 = SPARE + 3;
/// Taille du tampon des sprites matériels (32 attributs de 4 octets).
pub const HW_BUFFER: u16 = 128;

/// Sprite Graphic II exporté.
#[derive(Debug, Clone)]
pub struct G2Sprite {
    /// Nom (ASCII) pour les commentaires.
    pub name: String,
    /// Largeur en segments de 8 pixels (1 à 32).
    pub columns: u8,
    /// Hauteur en lignes (1 à 192).
    pub height: u8,
    /// Frames au format `tms-graphic2` (4 octets par segment).
    pub frames: Vec<Vec<u8>>,
}

/// Contenu du programme.
#[derive(Debug, Clone, Copy)]
pub enum Content<'a> {
    /// Sprites matériels du TMS9928A (forme des données de
    /// `msx-basic-sprites`, mode 1 : plans et décalages de grille).
    Hardware {
        /// Sprites 16×16 (sinon 8×8).
        size16: bool,
        /// Sprites agrandis ×2 (bit 0 de R1).
        magnified: bool,
        /// Sprites.
        sprites: &'a [SpriteData],
    },
    /// Sprites logiciels Graphic II.
    Graphic2 {
        /// Sprites.
        sprites: &'a [G2Sprite],
        /// Nombre de tampons de fond (0 à 16).
        slots: u8,
    },
}

/// Exemple : premier sprite animé au centre de l'écran.
#[derive(Debug, Clone, Copy)]
pub struct Example {
    /// Images par seconde (délai approximatif : boucle `FOR` vide).
    pub fps: f32,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Forme des `DATA` (sinon la plus courte).
    pub data: Option<DataFormat>,
    /// Contenu.
    pub content: Content<'a>,
    /// Exemple éventuel.
    pub example: Option<Example>,
    /// Titre (ASCII).
    pub title: &'a str,
}

/// Occupation de la mémoire de SmartBASIC (octets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryUse {
    /// Programme tokenisé (estimation majorante, voir [`stored_size`]).
    pub program: usize,
    /// Zone réservée par `LOMEM:` (routine, tampon, tables, tampons de
    /// fond), depuis le `LOMEM` d'origine.
    pub reserved: usize,
    /// Variables simples et tableaux.
    pub variables: usize,
    /// Marge (chaînes lues dans les `DATA` et temporaires de `MID$`, pile
    /// des `GOSUB`/`FOR`, variables de l'utilisateur).
    pub margin: usize,
    /// Limite : [`FREE_BYTES`].
    pub limit: usize,
}

impl MemoryUse {
    /// Total estimé.
    pub fn total(&self) -> usize {
        self.program + self.reserved + self.variables + self.margin
    }
}

/// Marge de la mémoire (voir [`MemoryUse::margin`]).
pub const MARGIN: usize = 512;

/// Programme engendré.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte (une ligne BASIC par ligne, fins de ligne `\n`).
    pub text: String,
    /// Forme des `DATA` retenue.
    pub data: DataFormat,
    /// Mémoire estimée.
    pub memory: MemoryUse,
    /// `LOMEM:` du programme.
    pub lomem: u16,
    /// Ligne du sous-programme *afficher*.
    pub show_line: u32,
    /// Ligne du sous-programme *restaurer* (Graphic II avec tampons).
    pub restore_line: Option<u32>,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
    /// Ligne `END` qui suit l'initialisation (sans exemple).
    pub end_line: Option<u32>,
    /// Matériel : premier motif de chaque sprite ; Graphic II : adresse de
    /// la première frame de chaque sprite.
    pub firsts: Vec<u32>,
    /// Graphic II : adresse et taille de chaque tampon de fond.
    pub slots: Option<(u16, u16)>,
}

impl Generated {
    /// Fichier texte chargeable par SmartBASIC : lignes terminées par CR.
    pub fn file(&self) -> Vec<u8> {
        self.text.replace('\n', "\r").into_bytes()
    }
}

/// Taille en mémoire d'une ligne (texte sans le numéro), **majorée**, dans
/// la représentation de SmartBASIC v1.0 relevée en mémoire : entrée de 4
/// octets (numéro, adresse) dans l'index des lignes ; corps fait, pour
/// chaque instruction, d'un octet de longueur, du jeton et des arguments, et
/// d'un `$00` final. `REM` et `DATA` gardent leur texte (marqueur et
/// longueur : 2 octets) : taille exacte `9 + longueur − mot-clé`. Ailleurs,
/// chaque caractère compte un octet, chaque nombre 6 de plus (constante en
/// virgule flottante) et chaque nom de variable 3 de plus (référence) :
/// majorant vérifié en émulateur (voir ADR-080).
pub fn stored_size(text: &str) -> usize {
    let t = text.trim_start();
    for kw in ["REM", "DATA"] {
        if let Some(rest) = t.strip_prefix(kw) {
            return 9 + rest.len();
        }
    }
    let mut size = 5;
    let mut in_string = false;
    let mut prev_alnum = false;
    let bytes = t.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' {
            in_string = !in_string;
            size += 1;
            prev_alnum = false;
        } else if in_string {
            size += 1;
        } else if c == b':' {
            size += 2;
            prev_alnum = false;
        } else if c.is_ascii_digit() && !prev_alnum {
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                size += 1;
                i += 1;
            }
            size += 6;
            prev_alnum = false;
            continue;
        } else if c.is_ascii_alphabetic() && !prev_alnum {
            size += 4;
            prev_alnum = true;
        } else {
            size += 1;
            prev_alnum = c.is_ascii_alphanumeric() || c == b'$';
        }
        i += 1;
    }
    size + 2
}

/// Variables simples et tableaux du programme (octets) : nombres 10, chaînes
/// 8 plus leur texte, tableaux 8 + 2 par dimension supplémentaire + 5 par
/// élément (mesures, voir l'en-tête du module).
fn variable_bytes(simple: usize, strings: usize, arrays: &[(usize, usize)]) -> usize {
    simple * 10
        + strings * 8
        + arrays
            .iter()
            .map(|&(dims, elements)| 8 + 2 * (dims - 1) + 5 * elements)
            .sum::<usize>()
}

/// Valeur 16 bits poke-ée en deux octets : `POKE a,lo:POKE a+1,hi`.
fn poke16(addr: u16, value: u16) -> String {
    format!(
        "POKE {addr},{}:POKE {},{}",
        value & 0xFF,
        addr + 1,
        value >> 8
    )
}

/// `POKE a,V-256*INT(V/256):POKE a+1,INT(V/256)` pour une variable.
fn poke16_var(addr: u16, var: &str) -> String {
    format!(
        "POKE {addr},{var}-256*INT({var}/256):POKE {},INT({var}/256)",
        addr + 1
    )
}

/// Numéros des lignes référencées avant d'être écrites.
#[derive(Debug, Clone, Copy, Default)]
struct Lines {
    show: u32,
    reserve: u32,
    restore: u32,
    main: u32,
    decode: u32,
    error: u32,
    first_bytes: u32,
}

/// Disposition des données en mémoire.
#[derive(Debug, Clone)]
struct Layout {
    /// `LOMEM:`.
    lomem: u16,
    /// Graphic II : adresse de la première frame de chaque sprite et taille
    /// d'une frame.
    frames: Vec<(u16, u16)>,
    /// Graphic II : tampons (adresse, taille).
    slots: Option<(u16, u16)>,
}

/// Contrôles et disposition.
fn layout(p: &Params<'_>) -> Result<Layout, FormatError> {
    match p.content {
        Content::Hardware {
            size16, sprites, ..
        } => {
            let pattern_len = if size16 { 32 } else { 8 };
            let capacity = if size16 { 64 } else { 256 };
            let patterns: usize = sprites.iter().map(|s| s.patterns.len()).sum();
            if sprites.is_empty() || patterns == 0 {
                return Err(FormatError::Unsupported(tr!("aucune frame à exporter")));
            }
            if patterns > capacity {
                return Err(FormatError::Unsupported(tr!(
                    "{patterns} motifs : la table des motifs des sprites de SmartBASIC ($3800–$3FFF) en contient {capacity} de {0}×{0}",
                    if size16 { 16 } else { 8 }
                )));
            }
            for s in sprites {
                if s.patterns.iter().any(|q| q.len() != pattern_len) {
                    return Err(FormatError::Unsupported(tr!(
                        "sprite « {} » : toutes les frames doivent mesurer {1}×{1}",
                        s.name,
                        if size16 { 16 } else { 8 }
                    )));
                }
                let planes = s.plane_count();
                if planes > 32 || s.patterns.len() % planes != 0 {
                    return Err(FormatError::Unsupported(tr!(
                        "sprite « {} » : {} motif(s) pour {} plan(s) (un motif par plan et par frame, 1 à 32 plans)",
                        s.name,
                        s.patterns.len(),
                        planes
                    )));
                }
                if !s.offsets.is_empty() && s.offsets.len() != s.planes.len() {
                    return Err(FormatError::Unsupported(tr!(
                        "sprite « {} » : {} décalage(s) pour {} sprite(s) matériel(s)",
                        s.name,
                        s.offsets.len(),
                        s.planes.len()
                    )));
                }
            }
            Ok(Layout {
                lomem: DATA_AREA + HW_BUFFER,
                frames: Vec::new(),
                slots: None,
            })
        }
        Content::Graphic2 { sprites, slots } => {
            if sprites.is_empty() {
                return Err(FormatError::Unsupported(tr!("aucun sprite")));
            }
            let mut addr = usize::from(DATA_AREA);
            let mut frames = Vec::new();
            let mut max_segments = 0usize;
            for s in sprites {
                let segments = usize::from(s.columns) * usize::from(s.height);
                if s.columns == 0 || s.columns > 32 || s.height == 0 || s.height > 192 {
                    return Err(FormatError::Unsupported(tr!(
                        "sprite « {} » : {} segment(s) × {} ligne(s) (1 à 32 segments, 1 à 192 lignes)",
                        s.name,
                        s.columns,
                        s.height
                    )));
                }
                if s.frames.is_empty()
                    || s.frames
                        .iter()
                        .any(|f| f.len() != segments * crate::native::tms_graphic2::SEGMENT_BYTES)
                {
                    return Err(FormatError::Corrupt(tr!(
                        "sprite « {} » : frames Graphic II de taille incohérente",
                        s.name
                    )));
                }
                let bytes = segments * crate::native::tms_graphic2::SEGMENT_BYTES;
                frames.push((addr as u16, bytes as u16));
                addr += bytes * s.frames.len();
                max_segments = max_segments.max(segments);
                if addr > usize::from(u16::MAX) {
                    break;
                }
            }
            let slot_size = 4 + 2 * 2 * max_segments;
            let slots_at = addr;
            let end = slots_at + usize::from(slots) * slot_size;
            if end >= 0xC000 {
                return Err(FormatError::Unsupported(tr!(
                    "tables Graphic II de {} octets : bien au-delà des {} octets libres de SmartBASIC v1.0 ; réduisez les sprites ou les frames (--opt frames=a-b)",
                    end - usize::from(DATA_AREA),
                    FREE_BYTES
                )));
            }
            Ok(Layout {
                lomem: end as u16 + 1,
                frames,
                slots: (slots > 0).then_some((slots_at as u16, slot_size as u16)),
            })
        }
    }
}

/// Engendre le programme.
///
/// ```
/// use sprite_formats::basic::adam::{Content, G2Sprite, Params, program, DATA_AREA};
/// // Un segment de 8×1 opaque : masque nul, motif $F0, couleur $F1.
/// let sprites = [G2Sprite {
///     name: "demo".into(),
///     columns: 1,
///     height: 1,
///     frames: vec![vec![0x00, 0xF0, 0x00, 0xF1]],
/// }];
/// let g = program(&Params {
///     start: 10,
///     step: 10,
///     data: None,
///     content: Content::Graphic2 { sprites: &sprites, slots: 1 },
///     example: None,
///     title: "demo",
/// })?;
/// assert!(g.text.contains("HGR2"));
/// assert!(g.text.lines().all(|l| l.len() <= 100));
/// assert_eq!(g.firsts, vec![u32::from(DATA_AREA)]);
/// assert!(g.memory.total() <= g.memory.limit);
/// assert!(g.file().ends_with(b"\r"));
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
///
/// # Erreurs
/// Aucun sprite, motifs ou plans incohérents, trop de motifs pour la table
/// des sprites, programme trop long pour la mémoire de SmartBASIC v1.0,
/// numéros de ligne au-delà de 63 999.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let lay = layout(p)?;
    let hex = text(p, &lay, DataFormat::Hex)?;
    let dec = text(p, &lay, DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.1.program <= dec.1.program {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let (text, memory, lines) = match chosen {
        DataFormat::Hex => hex,
        DataFormat::Decimal => dec,
    };
    if memory.total() > memory.limit {
        return Err(FormatError::Unsupported(tr!(
            "programme trop long pour SmartBASIC v1.0 : {} octets estimés (programme {}, zone réservée {}, variables {}, marge {}) pour {} libres ; réduisez les sprites ou les frames (--opt frames=a-b), retirez l'exemple (--opt exemple=non){}",
            memory.total(),
            memory.program,
            memory.reserved,
            memory.variables,
            memory.margin,
            memory.limit,
            match p.content {
                Content::Graphic2 { slots, .. } if slots > 0 =>
                    t(" ou les tampons de fond (--opt fonds=0)"),
                _ => "",
            }
        )));
    }
    let firsts = match p.content {
        Content::Hardware { sprites, .. } => {
            let mut n = 0u32;
            sprites
                .iter()
                .map(|s| {
                    let first = n;
                    n += s.patterns.len() as u32;
                    first
                })
                .collect()
        }
        Content::Graphic2 { .. } => lay.frames.iter().map(|&(a, _)| u32::from(a)).collect(),
    };
    Ok(Generated {
        text,
        data: chosen,
        memory,
        lomem: lay.lomem,
        show_line: lines.0.show,
        restore_line: lines.1,
        example_line: lines.2,
        end_line: lines.3,
        firsts,
        slots: lay.slots,
    })
}

/// Lignes renvoyées par [`text`] : références, restaurer, exemple, `END`.
type Refs = (Lines, Option<u32>, Option<u32>, Option<u32>);

/// Texte du programme pour une forme de `DATA` ; deux passes.
fn text(
    p: &Params<'_>,
    lay: &Layout,
    format: DataFormat,
) -> Result<(String, MemoryUse, Refs), FormatError> {
    let first = body(p, lay, format, Lines::default())?;
    let (prog, refs, vars) = body(p, lay, format, first.1.0)?;
    let text = prog.text();
    if let Some(line) = text.lines().find(|l| l.len() > MAX_LINE_LEN) {
        return Err(FormatError::Corrupt(tr!(
            "ligne SmartBASIC de {} caractères (au plus {MAX_LINE_LEN}) : {line}",
            line.len()
        )));
    }
    if prog.last_number().unwrap_or(0) > MAX_LINE {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de 63 999 : réduire --opt pas ou --opt ligne"
        )));
    }
    let program: usize = text
        .lines()
        .map(|l| stored_size(l.split_once(' ').map_or("", |(_, rest)| rest)))
        .sum();
    let memory = MemoryUse {
        program,
        reserved: usize::from(lay.lomem - DEFAULT_LOMEM),
        variables: vars,
        margin: MARGIN,
        limit: FREE_BYTES,
    };
    Ok((text, memory, refs))
}

/// Une passe : programme, références, octets des variables.
fn body(
    p: &Params<'_>,
    lay: &Layout,
    format: DataFormat,
    l: Lines,
) -> Result<(Program, Refs, usize), FormatError> {
    let mut prog = Program::new(p.start, p.step);
    let mut got = Lines::default();
    let mut restore = None;
    prog.line(format!("REM {}", up(p.title, 80)));
    let (summary, call) = match p.content {
        Content::Hardware {
            sprites, size16, ..
        } => (
            tr!(
                "sprites materiels {0}x{0}, {1} sprite(s), smartbasic v1.0",
                if size16 { 16 } else { 8 },
                sprites.len()
            ),
            format!("H=0-31:S=..:F=..:X=0-255:Y=0-191:GOSUB {}", l.show),
        ),
        Content::Graphic2 { sprites, slots } => (
            tr!(
                "graphic ii (hgr2), {} sprite(s), smartbasic v1.0",
                sprites.len()
            ),
            format!(
                "S=..:F=..:C=0-31:L=0-191{}:GOSUB {}",
                match slots {
                    0 => String::new(),
                    1 => ":T=0".into(),
                    n => format!(":T=0-{}", n - 1),
                },
                l.show
            ),
        ),
    };
    prog.line(format!("REM {}", up(&summary, 80)));
    prog.line(format!("REM {} : {call}", up(t("afficher"), 12)));
    if let Content::Graphic2 { slots, .. } = p.content
        && slots > 0
    {
        prog.line(format!(
            "REM {} : T=..:GOSUB {}",
            up(t("restaurer le fond"), 30),
            l.restore
        ));
    }
    if let Content::Hardware { .. } = p.content {
        prog.line(format!("REM {}", up(t("cacher : y=192 (ou plus)"), 60)));
    }
    prog.line(format!("GOTO {}", l.main));
    let mut simple = 0usize;
    let mut arrays: Vec<(usize, usize)> = Vec::new();
    match p.content {
        Content::Hardware {
            size16, sprites, ..
        } => {
            // Afficher : 4 octets par sprite matériel de l'objet dans le
            // tampon, puis une copie vers les attributs H à H+N-1.
            let q = DATA_AREA;
            got.show = prog.line("IF S<0 OR S>=NS OR F<0 OR H<0 OR X<0 OR Y<0 THEN RETURN");
            prog.line("IF F>=NF(S) OR H+NP(S)>32 THEN RETURN");
            prog.line(format!("M=PA(S)+F*NP(S):O={q}:FOR Q=0 TO NP(S)-1"));
            prog.line("T=Y+DY(S,Q):U=X+DX(S,Q):V=T-1:IF V<0 THEN V=255");
            prog.line(format!("IF T>191 OR U>255 THEN V={HIDDEN_Y}:U=0"));
            prog.line(format!(
                "POKE O,V:POKE O+1,U:POKE O+2,{}*(M+Q):POKE O+3,CO(S,Q):O=O+4:NEXT",
                if size16 { 4 } else { 1 }
            ));
            prog.line(format!(
                "G={}+4*H:{}",
                SPRITE_ATTRIBUTES,
                poke16_var(Entries::VRAM, "G")
            ));
            prog.line(format!(
                "POKE {},4*NP(S):CALL {}:RETURN",
                Entries::LEN,
                Entries::VRAM_WRITE
            ));
            // Variables : NS, M, O, Q, T, U, V, G, S, F, H, X, Y.
            simple += 13;
            let ns = sprites.len();
            let mp = sprites
                .iter()
                .map(SpriteData::plane_count)
                .max()
                .unwrap_or(1);
            arrays.extend([
                (1, ns),
                (1, ns),
                (1, ns),
                (2, ns * mp),
                (2, ns * mp),
                (2, ns * mp),
            ]);
        }
        Content::Graphic2 { sprites, slots } => {
            got.show = prog.line("IF S<0 OR S>=NS OR F<0 OR C<0 OR L<0 THEN RETURN");
            prog.line("IF F>=NF(S) OR C+CW(S)>32 OR L+LH(S)>192 THEN RETURN");
            prog.line(format!("M=PA(S)+F*FB(S):{}", poke16_var(Entries::SRC, "M")));
            prog.line(format!(
                "POKE {},CW(S):POKE {},LH(S):POKE {},C:POKE {},L",
                Entries::COLS,
                Entries::ROWS,
                Entries::COL,
                Entries::LINE
            ));
            if let Some((at, size)) = lay.slots {
                prog.line(format!("G=0:IF T>=0 AND T<NT THEN G={at}+{size}*T"));
                prog.line(format!(
                    "{}:CALL {}:RETURN",
                    poke16_var(Entries::SLOT, "G"),
                    Entries::G2_DRAW
                ));
                let r = prog.line(format!("IF T<0 OR T>={slots} THEN RETURN"));
                restore = Some(r);
                got.restore = r;
                prog.line(format!(
                    "G={at}+{size}*T:{}:CALL {}:RETURN",
                    poke16_var(Entries::SLOT, "G"),
                    Entries::G2_RESTORE
                ));
            } else {
                prog.line(format!(
                    "{}:CALL {}:RETURN",
                    poke16(Entries::SLOT, 0),
                    Entries::G2_DRAW
                ));
            }
            // Variables : NS, NT, M, G, S, F, C, L, T.
            simple += 9;
            let ns = sprites.len();
            arrays.extend([(1, ns); 5]);
        }
    }
    // Programme principal : version de SmartBASIC, réservation, tables,
    // routine, écran.
    got.main = prog.line(format!(
        "IF PEEK({})=86 AND PEEK({})=49 AND PEEK({})=48 THEN {}",
        SIGNATURE,
        SIGNATURE + 1,
        SIGNATURE + 3,
        l.reserve
    ));
    prog.line(format!(
        "PRINT \"{}\":END",
        up(t("smartbasic v1.0 requis"), 60)
    ));
    got.reserve = prog.line(format!(
        "LOMEM: {}:REM {}",
        lay.lomem,
        up(&tr!("routine et tables en {}-{}", BASE, lay.lomem - 1), 50)
    ));
    let mut info: Vec<u32> = Vec::new();
    match p.content {
        Content::Hardware {
            sprites, magnified, ..
        } => {
            let ns = sprites.len();
            let mp = sprites
                .iter()
                .map(SpriteData::plane_count)
                .max()
                .unwrap_or(1);
            prog.line(format!(
                "NS={ns}:DIM NF({0}),NP({0}),PA({0}),CO({0},{1}),DX({0},{1}),DY({0},{1})",
                ns - 1,
                mp - 1
            ));
            prog.line("FOR S=0 TO NS-1:READ NF(S),NP(S),PA(S):FOR Q=0 TO NP(S)-1");
            prog.line("READ CO(S,Q),DX(S,Q),DY(S,Q):NEXT:NEXT");
            let scale = if magnified { 2 } else { 1 };
            let mut first = 0u32;
            for s in sprites {
                let planes = s.plane_count();
                info.extend([s.frame_count() as u32, planes as u32, first]);
                first += s.patterns.len() as u32;
                for r in 0..planes {
                    let colour = s.planes.get(r).copied().unwrap_or(s.color);
                    let (dx, dy) = s.offsets.get(r).copied().unwrap_or((0, 0));
                    info.extend([
                        u32::from(colour),
                        u32::from(dx) * scale,
                        u32::from(dy) * scale,
                    ]);
                }
            }
        }
        Content::Graphic2 { sprites, slots } => {
            let ns = sprites.len();
            prog.line(format!(
                "NS={ns}:NT={slots}:DIM NF({0}),CW({0}),LH({0}),PA({0}),FB({0})",
                ns - 1
            ));
            prog.line("FOR S=0 TO NS-1:READ NF(S),CW(S),LH(S),PA(S),FB(S):NEXT");
            for (s, &(at, bytes)) in sprites.iter().zip(&lay.frames) {
                info.extend([
                    s.frames.len() as u32,
                    u32::from(s.columns),
                    u32::from(s.height),
                    u32::from(at),
                    u32::from(bytes),
                ]);
            }
        }
    }
    // Octets : routine, puis motifs (matériel) ou frames (Graphic II).
    let payload = |bytes: &[u8]| data_payloads(bytes, format);
    let routine_lines = payload(&ROUTINE);
    let data_bytes: Vec<u8> = match p.content {
        Content::Hardware { sprites, .. } => sprites
            .iter()
            .flat_map(|s| s.patterns.iter().flatten().copied())
            .collect(),
        Content::Graphic2 { sprites, .. } => sprites
            .iter()
            .flat_map(|s| s.frames.iter().flatten().copied())
            .collect(),
    };
    let data_lines = payload(&data_bytes);
    prog.line(format!(
        "A={BASE}:J=0:FOR U=1 TO {}:GOSUB {}:NEXT",
        routine_lines.len(),
        l.decode
    ));
    match p.content {
        Content::Hardware {
            size16, magnified, ..
        } => {
            let r1 = 0xC0 | if size16 { 2 } else { 0 } | u8::from(magnified);
            prog.line(format!(
                "HGR2:POKE {},1:POKE {},{r1}:CALL {}",
                Entries::REG,
                Entries::VAL,
                Entries::REG_WRITE
            ));
            let q = DATA_AREA;
            prog.line(format!(
                "FOR I=0 TO 127:POKE {q}+I,0:NEXT:FOR I=0 TO 124 STEP 4:POKE {q}+I,{HIDDEN_Y}:NEXT"
            ));
            prog.line(format!(
                "{}:{}",
                poke16(Entries::SRC, q),
                poke16(Entries::VRAM, SPRITE_ATTRIBUTES)
            ));
            prog.line(format!(
                "{}:CALL {}",
                poke16(Entries::LEN, HW_BUFFER),
                Entries::VRAM_WRITE
            ));
            prog.line(format!(
                "{}:FOR U=1 TO {}:A={q}:GOSUB {}",
                poke16(Entries::VRAM, SPRITE_PATTERNS),
                data_lines.len(),
                l.decode
            ));
            prog.line(format!(
                "POKE {},A-{q}:CALL {}:NEXT",
                Entries::LEN,
                Entries::VRAM_WRITE
            ));
        }
        Content::Graphic2 { slots, .. } => {
            prog.line(format!(
                "A={}:FOR U=1 TO {}:GOSUB {}:NEXT",
                DATA_AREA,
                data_lines.len(),
                l.decode
            ));
            if let Some((at, size)) = lay.slots {
                prog.line(format!(
                    "FOR I=0 TO {}:POKE {at}+{size}*I,0:NEXT",
                    slots - 1
                ));
            }
            prog.line("HGR2");
        }
    }
    let (example, end) = if let Some(ex) = p.example {
        (Some(example(&mut prog, p, ex, l, restore)), None)
    } else {
        (None, Some(prog.line("END")))
    };
    // Décodage d'une ligne DATA en A (A avance) ; J compte les lignes.
    got.decode = match format {
        DataFormat::Hex => {
            let d = prog.line("READ H$,K:Z=0:FOR I=1 TO LEN(H$)-1 STEP 2:D=ASC(MID$(H$,I,1))-48");
            prog.line("E=ASC(MID$(H$,I+1,1))-48:V=16*(D-7*(D>9))+E-7*(E>9)");
            prog.line(format!(
                "POKE A,V:A=A+1:Z=Z+V:NEXT:J=J+1:IF Z<>K THEN {}",
                l.error
            ));
            d
        }
        DataFormat::Decimal => prog.line(format!(
            "READ N:Z=0:FOR I=1 TO N:READ V:POKE A,V:A=A+1:Z=Z+V:NEXT:READ K:J=J+1:IF Z<>K THEN {}",
            l.error
        )),
    };
    prog.line("RETURN");
    got.error = prog.line(format!(
        "TEXT:PRINT \"{}\";{}+(J-1)*{}:END",
        up(t("erreur data ligne"), 30),
        l.first_bytes,
        p.step
    ));
    // Variables du chargement : A, J, U, I, Z, K, V, D, E, N, H$ ; exemple :
    // R, W, K$.
    simple += 13;
    let strings = 2;
    for chunk in info.chunks(12) {
        let list: Vec<String> = chunk.iter().map(u32::to_string).collect();
        prog.line(format!("DATA {}", list.join(",")));
    }
    got.first_bytes = prog.next_number();
    for line in routine_lines.iter().chain(&data_lines) {
        prog.line(format!("DATA {line}"));
    }
    let vars = variable_bytes(simple, strings, &arrays) + 64;
    Ok((prog, (got, restore, example, end), vars))
}

/// Lignes de l'exemple ; rend la première.
fn example(prog: &mut Program, p: &Params<'_>, ex: Example, l: Lines, restore: Option<u32>) -> u32 {
    // Boucle FOR vide : environ 1,5 tour par milliseconde (mesuré : 1 000
    // tours en 0,67 s émulées).
    let delay = (1500.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
    match p.content {
        Content::Hardware {
            sprites,
            size16,
            magnified,
        } => {
            let s = &sprites[0];
            let side = if size16 { 16 } else { 8 } * if magnified { 2 } else { 1 };
            let (w, h) = s.offsets.iter().fold((side, side), |(w, h), &(dx, dy)| {
                let k = if magnified { 2 } else { 1 };
                (
                    w.max(u32::from(dx) * k + side),
                    h.max(u32::from(dy) * k + side),
                )
            });
            let x = 256u32.saturating_sub(w) / 2;
            let y = 192u32.saturating_sub(h) / 2;
            let frames = s.frame_count().max(1) as u32;
            let cycles = (5.0 * ex.fps / frames as f32).round().max(2.0) as u32;
            let first = prog.line(format!("H=0:S=0:X={x}:Y={y}:REM {}", up(t("exemple"), 20)));
            prog.line(format!(
                "FOR R=1 TO {cycles}:FOR F=0 TO NF(0)-1:GOSUB {}:FOR W=1 TO {delay}:NEXT:NEXT:NEXT",
                l.show
            ));
            prog.line("GET K$:TEXT:END");
            first
        }
        Content::Graphic2 { sprites, .. } => {
            let s = &sprites[0];
            let c = (32 - u32::from(s.columns)) / 2;
            let line = (192 - u32::from(s.height)) / 2;
            let frames = s.frames.len().max(1) as u32;
            let cycles = (5.0 * ex.fps / frames as f32).round().max(2.0) as u32;
            let first = prog.line(format!(
                "S=0:C={c}:L={line}:T=0:REM {}",
                up(t("exemple"), 20)
            ));
            match restore {
                Some(r) => prog.line(format!(
                    "FOR R=1 TO {cycles}:FOR F=0 TO NF(0)-1:GOSUB {}:FOR W=1 TO {delay}:NEXT:GOSUB {r}:NEXT:NEXT",
                    l.show
                )),
                // Sans tampon, chaque frame est posée sur la précédente.
                None => prog.line(format!(
                    "FOR R=1 TO {cycles}:FOR F=0 TO NF(0)-1:GOSUB {}:FOR W=1 TO {delay}:NEXT:NEXT:NEXT",
                    l.show
                )),
            };
            prog.line(format!("F=0:GOSUB {}:GET K$:TEXT:END", l.show));
            first
        }
    }
}

/// Texte en majuscules ASCII (lettres accentuées ramenées à leur base,
/// guillemets remplacés), tronqué à `max` caractères.
fn up(s: &str, max: usize) -> String {
    super::basic_ascii(s)
        .replace('"', "'")
        .to_ascii_uppercase()
        .chars()
        .take(max)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hw_sprite() -> SpriteData {
        SpriteData {
            name: "A".into(),
            patterns: vec![vec![0x81; 32], vec![0x42; 32]],
            colors: Vec::new(),
            color: 15,
            planes: Vec::new(),
            offsets: Vec::new(),
        }
    }

    fn g2_sprite() -> G2Sprite {
        G2Sprite {
            name: "B".into(),
            columns: 3,
            height: 16,
            frames: vec![vec![0xFF, 0x00, 0xFF, 0x00]; 3 * 16]
                .into_iter()
                .flatten()
                .collect::<Vec<u8>>()
                .chunks(3 * 16 * 4)
                .map(<[u8]>::to_vec)
                .collect(),
        }
    }

    /// La routine correspond à sjasmplus (quand il est installé).
    #[test]
    fn routine_matches_sjasmplus() {
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : routine non comparée");
            return;
        }
        let dir = std::env::temp_dir().join(format!("adam-sb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("adam_sb.asm"), ROUTINE_SOURCE).unwrap();
        let r = std::process::Command::new("sjasmplus")
            .args(["--nologo", "adam_sb.asm"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stdout));
        let bin = std::fs::read(dir.join("adam_sb.bin")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(bin, ROUTINE);
    }

    #[test]
    fn hardware_program_shape() {
        let sprites = [hw_sprite()];
        let g = program(&Params {
            start: 10,
            step: 10,
            data: Some(DataFormat::Hex),
            content: Content::Hardware {
                size16: true,
                magnified: false,
                sprites: &sprites,
            },
            example: None,
            title: "Test",
        })
        .unwrap();
        assert!(g.text.starts_with("10 REM TEST\n"));
        assert!(g.text.contains("LOMEM: 28182"));
        assert!(
            g.text
                .contains("\n140 IF PEEK(1108)=86 AND PEEK(1109)=49 AND PEEK(1111)=48 THEN 160\n")
        );
        assert!(
            g.text
                .contains("HGR2:POKE 27738,1:POKE 27739,194:CALL 27717")
        );
        assert!(g.text.contains("POKE 27734,0:POKE 27735,56"));
        // Motifs : 64 octets en deux lignes de 32 (hexadécimal).
        assert!(
            g.text
                .contains(&format!("DATA \"{}\",4128", "81".repeat(32)))
        );
        assert!(g.text.contains("DATA 2,1,0,15,0,0"));
        assert_eq!(g.firsts, vec![0]);
        assert!(g.end_line.is_some());
        assert!(g.file().contains(&b'\r') && !g.file().contains(&b'\n'));
        assert!(g.text.lines().all(|l| l.len() <= MAX_LINE_LEN));
        assert!(g.memory.total() < FREE_BYTES);
    }

    #[test]
    fn graphic2_program_shape() {
        let sprites = [g2_sprite()];
        let g = program(&Params {
            start: 100,
            step: 5,
            data: None,
            content: Content::Graphic2 {
                sprites: &sprites,
                slots: 2,
            },
            example: Some(Example { fps: 8.0 }),
            title: "G2",
        })
        .unwrap();
        // Table après la routine, tampons après la table.
        let (at, size) = g.slots.unwrap();
        assert_eq!(g.firsts, vec![u32::from(DATA_AREA)]);
        assert_eq!(at, DATA_AREA + 192);
        assert_eq!(size, 4 + 4 * 48);
        assert_eq!(g.lomem, at + 2 * size + 1);
        assert!(g.restore_line.is_some() && g.example_line.is_some());
        assert!(g.text.contains("CALL 27722:RETURN"));
        assert!(g.text.contains("CALL 27727:RETURN"));
    }

    #[test]
    fn refusals() {
        let mut big = hw_sprite();
        big.patterns = vec![vec![0; 32]; 65];
        let sprites = [big];
        let p = Params {
            start: 10,
            step: 10,
            data: None,
            content: Content::Hardware {
                size16: true,
                magnified: false,
                sprites: &sprites,
            },
            example: None,
            title: "T",
        };
        assert!(program(&p).is_err());
        // Graphic II trop grand pour la mémoire de SmartBASIC.
        let huge = G2Sprite {
            name: "H".into(),
            columns: 32,
            height: 192,
            frames: vec![vec![0; 32 * 192 * 4]],
        };
        let sprites = [huge];
        let p = Params {
            start: 10,
            step: 10,
            data: None,
            content: Content::Graphic2 {
                sprites: &sprites,
                slots: 0,
            },
            example: None,
            title: "T",
        };
        let e = program(&p).unwrap_err().to_string();
        assert!(e.contains("SmartBASIC"), "{e}");
    }

    #[test]
    fn stored_size_of_measured_lines() {
        // Tailles relevées en mémoire (index compris) : REM 13, DATA 23.
        assert_eq!(stored_size("REM XYZ"), 13);
        assert_eq!(stored_size("DATA \"0F1E\",255,12"), 23);
        // PRINT "AB":GOTO 10 occupe 15 octets ; A=1 en occupe 17.
        assert!(stored_size("PRINT \"AB\":GOTO 10") >= 15);
        assert!(stored_size("A=1") >= 17);
    }
}
