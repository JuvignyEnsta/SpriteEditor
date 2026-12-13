//! Camputers Lynx 48K, 96K et 128K : programme **Lynx BASIC** qui affiche
//! les sprites par `MLOAD` et `CALL` (`lynx-basic`, ADR-085).
//!
//! ## Ce que la ROM offre
//!
//! Faits relevés dans les ROM des trois modèles (désassemblage, tables des
//! mots-clés) et mesurés dans MAME 0.264 par les sondes de `sprite-verify
//! lynx-basic` (section `[lynx-basic]` de `docs/hardware/verification.md`) :
//!
//! - **une instruction par ligne** : le Lynx BASIC n'a pas de séparateur
//!   `:` (une ligne `A=0:B=1` est refusée, *Syntax error*) ; la boucle
//!   d'exécution (`$24BE`) passe à la ligne suivante après chaque
//!   instruction. Variables numériques **d'une lettre** (`AB=1` refusé),
//!   rangées dans une zone fixe (créer une variable ne consomme pas de
//!   mémoire du programme) ;
//! - `RESERVE n` (jeton `$3D`, routine `$2A4E`, `$3DC7` sur le 128K) fixe
//!   `HIMEM` à `n` et déplace sous `n` les 256 octets du haut de la pile :
//!   la zone `n`…`HIMEM` d'origine n'est plus touchée par le BASIC. Refus
//!   (*Number out of range*) si `n` dépasse la pile en cours ou si `n` ≤
//!   fin du programme (`$621F`) + 512 ;
//! - `HIMEM` d'origine : **40 952** (`$9FF8`) sur un vrai 48K (16 Ko de
//!   RAM, test de la ROM en `$0DCB`), **57 336** (`$DFF8`) sur le 96K et le
//!   128K ; le programme commence en `$694D` (48K, 96K) ou `$69E6` (128K) ;
//! - `MLOAD "NOM"` (jeton `$49`, `$3F62`) cherche sur la cassette le bloc
//!   `M` de ce nom, le charge à son adresse, vérifie la somme et saute à
//!   l'adresse d'exécution, ou **revient au BASIC** si elle vaut 0 (après
//!   un retour à la ligne) : le programme continue à la ligne suivante ;
//! - `CALL a[,v]` (jeton `$24`, `$205F`) : `IX` = `a`, `HL` = `v` (ou `a`),
//!   `DE` = pointeur du texte, adresse de retour `$2070` empilée, puis
//!   `JP (IX)` ; au retour, `HL` est rangé en `$61F4` et se lit par la
//!   fonction **`HL`**. La pile est celle du BASIC, interruptions masquées ;
//! - `POKE a,v`, `DPOKE a,v` (mot, poids faible d'abord), `PAPER n`,
//!   `INK n`, `CLS` (écran entier à la couleur du papier), numéros de
//!   couleur 0 à 7 = bleu + 2 × rouge + 4 × vert ;
//! - programme en mémoire : lignes `[numéro sur 5 octets][longueur][jeton
//!   de l'instruction]…[$0D]`, fin `$80` ; nombres en **décimal codé
//!   binaire** (exposant `$C0` + e, 8 chiffres ; zéro = `$80 00 00 00 00`) ;
//!   expressions entre `$7D` et `$7F`, en **notation polonaise inversée**
//!   (constante = `$7E` + nombre, variable = son rang 1 à 26) ; voir
//!   [`Stmt::tokens`] ;
//! - sauvegarde `SAVE "NOM"` (`$0BC5`) : bloc `B` de la cassette (voir
//!   [`crate::native::lynx_tap::write_basic`]), relu par `LOAD "NOM"`.
//!
//! ## Technique retenue
//!
//! Le programme réserve le haut de la mémoire (`RESERVE`), y charge par
//! `MLOAD` un **bloc de code machine** (préambule [`STUB_SOURCE`], routine
//! `lynx_draw` de [`crate::asm::lynx_draw_routine`], table des sprites et
//! frames `lynx-planar`), choisit le papier et l'encre, efface l'écran, puis
//! affiche chaque sprite par un sous-programme qui poke les paramètres et
//! appelle `CALL base` :
//!
//! | Adresse | Contenu |
//! |---|---|
//! | `base` | `JP` vers le point d'entrée (`CALL base`) |
//! | `base + 3` | n° de sprite (`POKE`) |
//! | `base + 4` | n° de frame (`POKE`) |
//! | `base + 5` | colonne `x` en pixels, mot (`DPOKE`) |
//! | `base + 7` | ligne `y` (`POKE`) |
//! | ensuite | préambule et `lynx_draw`, puis la table : nombre de sprites, 3 octets par sprite (nombre de frames, adresse de sa liste), listes des adresses des frames, frames |
//!
//! Au retour, `HL` vaut 0 (dessiné), 1 (hors de l'écran : rien d'écrit) ou
//! 2 (sprite ou frame inexistant) ; `DE`, `IX` et `IY` sont préservés. Le
//! bloc finit à `HIMEM` d'origine du modèle visé ([`Memory::top`]) : `base`
//! = haut − taille. Le binaire du préambule et de la routine est
//! pré-assemblé en `ORG 0` ([`CODE_48`], [`CODE_128`]) et relogé par
//! [`RELOC_48`], [`RELOC_128`] ; le test `blob_matches_sjasmplus` le
//! recompare à sjasmplus.

use crate::asm::LynxModel;
use crate::error::FormatError;
use sprite_i18n::tr;

/// Source sjasmplus du préambule (avant [`crate::asm::lynx_draw_routine`],
/// puis l'étiquette `lyb_table`).
pub const STUB_SOURCE: &str = r#"; lynx_bas : point d'entrée BASIC des sprites Lynx (CALL base).
lyb_call:                       ; +0 : CALL base
        jp lyb_draw
lyb_s:  db 0                    ; +3 : n° de sprite (POKE)
lyb_f:  db 0                    ; +4 : n° de frame (POKE)
lyb_x:  dw 0                    ; +5 : colonne x en pixels (DPOKE)
lyb_y:  db 0                    ; +7 : ligne y (POKE)
lyb_draw:
        push de                 ; DE, IX, IY préservés
        push ix
        push iy
        ld hl, lyb_table        ; nombre de sprites
        ld a, (lyb_s)
        cp (hl)
        jr nc, .inconnu
        inc hl
        ld e, a
        ld d, 0
        add hl, de
        add hl, de
        add hl, de              ; fiche du sprite : nombre de frames, liste
        ld a, (lyb_f)
        cp (hl)
        jr nc, .inconnu
        inc hl
        ld e, (hl)
        inc hl
        ld d, (hl)              ; DE = liste des adresses des frames
        ld l, a
        ld h, 0
        add hl, hl
        add hl, de
        ld a, (hl)
        inc hl
        ld h, (hl)
        ld l, a                 ; HL = frame lynx-planar
        ld de, (lyb_x)
        ld a, (lyb_y)
        ld c, a
        call lynx_draw
        ld hl, 0                ; HL = 0 : dessiné
        jr nc, .fin
        inc l                   ; HL = 1 : hors de l'écran, rien d'écrit
        jr .fin
.inconnu:
        ld hl, 2                ; HL = 2 : sprite ou frame inexistant
.fin:   pop iy
        pop ix
        pop de
        ret
"#;

/// Binaire de [`STUB_SOURCE`] suivi de `lynx_draw` (Lynx 48K et 96K),
/// assemblé par sjasmplus 1.21 en `ORG 0`.
pub const CODE_48: [u8; 536] = [
    0xC3, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xD5, 0xDD, 0xE5, 0xFD, 0xE5, 0x21, 0x18, 0x02,
    0x3A, 0x03, 0x00, 0xBE, 0x30, 0x2D, 0x23, 0x5F, 0x16, 0x00, 0x19, 0x19, 0x19, 0x3A, 0x04, 0x00,
    0xBE, 0x30, 0x20, 0x23, 0x5E, 0x23, 0x56, 0x6F, 0x26, 0x00, 0x29, 0x19, 0x7E, 0x23, 0x66, 0x6F,
    0xED, 0x5B, 0x05, 0x00, 0x3A, 0x07, 0x00, 0x4F, 0xCD, 0x4C, 0x00, 0x21, 0x00, 0x00, 0x30, 0x06,
    0x2C, 0x18, 0x03, 0x21, 0x02, 0x00, 0xFD, 0xE1, 0xDD, 0xE1, 0xD1, 0xC9, 0x7E, 0x32, 0x88, 0x01,
    0x23, 0x7E, 0xB7, 0xC8, 0x32, 0x89, 0x01, 0x81, 0xDA, 0x67, 0x01, 0xFE, 0xFD, 0xD2, 0x67, 0x01,
    0x23, 0xE5, 0x7E, 0x23, 0x66, 0x6F, 0x19, 0xDA, 0x66, 0x01, 0x7D, 0xD6, 0x01, 0x7C, 0xDE, 0x01,
    0xD2, 0x66, 0x01, 0xE1, 0x23, 0x23, 0x22, 0x8C, 0x01, 0x7B, 0xE6, 0x07, 0x32, 0x8A, 0x01, 0xCB,
    0x3A, 0xCB, 0x1B, 0xCB, 0x3A, 0xCB, 0x1B, 0xCB, 0x3A, 0xCB, 0x1B, 0x69, 0x26, 0x00, 0x29, 0x29,
    0x29, 0x29, 0x29, 0x19, 0x22, 0x8E, 0x01, 0xED, 0x57, 0xF5, 0xF3, 0x2A, 0x8C, 0x01, 0x11, 0x94,
    0x01, 0x3E, 0xFF, 0xCD, 0x69, 0x01, 0xAF, 0xCD, 0x69, 0x01, 0xAF, 0xCD, 0x69, 0x01, 0xAF, 0xCD,
    0x69, 0x01, 0x22, 0x8C, 0x01, 0x3A, 0x8A, 0x01, 0xB7, 0x28, 0x20, 0x4F, 0x21, 0x94, 0x01, 0x37,
    0xCD, 0x7D, 0x01, 0x21, 0xB5, 0x01, 0xB7, 0xCD, 0x7D, 0x01, 0x21, 0xD6, 0x01, 0xB7, 0xCD, 0x7D,
    0x01, 0x21, 0xF7, 0x01, 0xB7, 0xCD, 0x7D, 0x01, 0x0D, 0x20, 0xE1, 0x3A, 0x88, 0x01, 0x3C, 0x32,
    0x8B, 0x01, 0x21, 0x94, 0x01, 0x22, 0x90, 0x01, 0x2A, 0x8E, 0x01, 0x22, 0x92, 0x01, 0x2A, 0x90,
    0x01, 0x7E, 0x3C, 0x28, 0x3F, 0x3D, 0x5F, 0x01, 0x21, 0x00, 0x09, 0x56, 0xE5, 0x2A, 0x92, 0x01,
    0x01, 0x00, 0x80, 0x3E, 0xE8, 0x08, 0x3E, 0x63, 0xCD, 0xB6, 0x08, 0xE1, 0x01, 0x21, 0x00, 0x09,
    0x56, 0xE5, 0x2A, 0x92, 0x01, 0x01, 0x00, 0xC0, 0x3E, 0xE8, 0x08, 0x3E, 0x63, 0xCD, 0xB6, 0x08,
    0xE1, 0x01, 0x21, 0x00, 0x09, 0x56, 0x2A, 0x92, 0x01, 0x01, 0x00, 0xC0, 0x3E, 0xE4, 0x08, 0x3E,
    0x65, 0xCD, 0xB6, 0x08, 0x2A, 0x90, 0x01, 0x23, 0x22, 0x90, 0x01, 0x2A, 0x92, 0x01, 0x23, 0x22,
    0x92, 0x01, 0x3A, 0x8B, 0x01, 0x3D, 0x32, 0x8B, 0x01, 0x20, 0xA3, 0x2A, 0x8E, 0x01, 0x01, 0x20,
    0x00, 0x09, 0x22, 0x8E, 0x01, 0x3A, 0x89, 0x01, 0x3D, 0x32, 0x89, 0x01, 0xC2, 0x9B, 0x00, 0xF1,
    0xE2, 0x64, 0x01, 0xFB, 0xB7, 0xC9, 0xE1, 0x37, 0xC9, 0xD5, 0x08, 0x3A, 0x88, 0x01, 0x4F, 0x06,
    0x00, 0x08, 0xED, 0xB0, 0x12, 0xD1, 0xEB, 0x01, 0x21, 0x00, 0x09, 0xEB, 0xC9, 0x3A, 0x88, 0x01,
    0x3C, 0x47, 0xCB, 0x1E, 0x23, 0x10, 0xFB, 0xC9, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];
/// Positions des opérandes absolus de [`CODE_48`] (mots petit-boutistes)
/// auxquels ajouter l'adresse de chargement (assemblage en `ORG 0` et en
/// `ORG $1234` comparés).
pub const RELOC_48: [usize; 56] = [
    1, 14, 17, 30, 50, 53, 57, 78, 85, 89, 94, 104, 113, 119, 125, 149, 156, 159, 164, 168, 172,
    176, 179, 182, 189, 193, 196, 200, 203, 207, 210, 214, 220, 224, 227, 230, 233, 236, 239, 254,
    275, 295, 309, 313, 316, 320, 323, 327, 332, 339, 342, 346, 349, 353, 364, 382,
];
/// Binaire de [`STUB_SOURCE`] suivi de `lynx_draw` (Lynx 128K), assemblé
/// par sjasmplus 1.21 en `ORG 0`.
pub const CODE_128: [u8; 641] = [
    0xC3, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xD5, 0xDD, 0xE5, 0xFD, 0xE5, 0x21, 0x81, 0x02,
    0x3A, 0x03, 0x00, 0xBE, 0x30, 0x2D, 0x23, 0x5F, 0x16, 0x00, 0x19, 0x19, 0x19, 0x3A, 0x04, 0x00,
    0xBE, 0x30, 0x20, 0x23, 0x5E, 0x23, 0x56, 0x6F, 0x26, 0x00, 0x29, 0x19, 0x7E, 0x23, 0x66, 0x6F,
    0xED, 0x5B, 0x05, 0x00, 0x3A, 0x07, 0x00, 0x4F, 0xCD, 0x4C, 0x00, 0x21, 0x00, 0x00, 0x30, 0x06,
    0x2C, 0x18, 0x03, 0x21, 0x02, 0x00, 0xFD, 0xE1, 0xDD, 0xE1, 0xD1, 0xC9, 0x7E, 0x32, 0x71, 0x01,
    0x23, 0x7E, 0xB7, 0xC8, 0x32, 0x72, 0x01, 0x81, 0xDA, 0x50, 0x01, 0xFE, 0xFD, 0xD2, 0x50, 0x01,
    0x23, 0xE5, 0x7E, 0x23, 0x66, 0x6F, 0x19, 0xDA, 0x4F, 0x01, 0x7D, 0xD6, 0x01, 0x7C, 0xDE, 0x02,
    0xD2, 0x4F, 0x01, 0xE1, 0x23, 0x23, 0x22, 0x75, 0x01, 0x7B, 0xE6, 0x07, 0x32, 0x73, 0x01, 0xCB,
    0x3A, 0xCB, 0x1B, 0xCB, 0x3A, 0xCB, 0x1B, 0xCB, 0x3A, 0xCB, 0x1B, 0x69, 0x26, 0x00, 0x29, 0x29,
    0x29, 0x29, 0x29, 0x29, 0x19, 0x24, 0x22, 0x77, 0x01, 0x2A, 0x75, 0x01, 0x11, 0x7D, 0x01, 0x3E,
    0xFF, 0xCD, 0x52, 0x01, 0xAF, 0xCD, 0x52, 0x01, 0xAF, 0xCD, 0x52, 0x01, 0xAF, 0xCD, 0x52, 0x01,
    0x22, 0x75, 0x01, 0x3A, 0x73, 0x01, 0xB7, 0x28, 0x20, 0x4F, 0x21, 0x7D, 0x01, 0x37, 0xCD, 0x66,
    0x01, 0x21, 0xBE, 0x01, 0xB7, 0xCD, 0x66, 0x01, 0x21, 0xFF, 0x01, 0xB7, 0xCD, 0x66, 0x01, 0x21,
    0x40, 0x02, 0xB7, 0xCD, 0x66, 0x01, 0x0D, 0x20, 0xE1, 0x3A, 0x71, 0x01, 0x3C, 0x32, 0x74, 0x01,
    0x21, 0x7D, 0x01, 0x22, 0x79, 0x01, 0x2A, 0x77, 0x01, 0x22, 0x7B, 0x01, 0x2A, 0x79, 0x01, 0x7E,
    0x3C, 0x28, 0x2F, 0x3D, 0x5F, 0x01, 0x41, 0x00, 0x09, 0x56, 0xE5, 0x2A, 0x7B, 0x01, 0x01, 0x00,
    0x40, 0x09, 0xCD, 0xF2, 0x0A, 0xE1, 0x01, 0x41, 0x00, 0x09, 0x56, 0xE5, 0x2A, 0x7B, 0x01, 0xCD,
    0xF2, 0x0A, 0xE1, 0x01, 0x41, 0x00, 0x09, 0x56, 0x2A, 0x7B, 0x01, 0x01, 0x00, 0x80, 0x09, 0xCD,
    0xF7, 0x0A, 0x2A, 0x79, 0x01, 0x23, 0x22, 0x79, 0x01, 0x2A, 0x7B, 0x01, 0x23, 0x22, 0x7B, 0x01,
    0x3A, 0x74, 0x01, 0x3D, 0x32, 0x74, 0x01, 0x20, 0xB3, 0x2A, 0x77, 0x01, 0x01, 0x40, 0x00, 0x09,
    0x22, 0x77, 0x01, 0x3A, 0x72, 0x01, 0x3D, 0x32, 0x72, 0x01, 0xC2, 0x99, 0x00, 0xB7, 0xC9, 0xE1,
    0x37, 0xC9, 0xD5, 0x08, 0x3A, 0x71, 0x01, 0x4F, 0x06, 0x00, 0x08, 0xED, 0xB0, 0x12, 0xD1, 0xEB,
    0x01, 0x41, 0x00, 0x09, 0xEB, 0xC9, 0x3A, 0x71, 0x01, 0x3C, 0x47, 0xCB, 0x1E, 0x23, 0x10, 0xFB,
    0xC9, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00,
];
/// Positions des opérandes absolus de [`CODE_128`] (voir [`RELOC_48`]).
pub const RELOC_128: [usize; 55] = [
    1, 14, 17, 30, 50, 53, 57, 78, 85, 89, 94, 104, 113, 119, 125, 151, 154, 157, 162, 166, 170,
    174, 177, 180, 187, 191, 194, 198, 201, 205, 208, 212, 218, 222, 225, 228, 231, 234, 237, 252,
    269, 281, 291, 295, 298, 302, 305, 309, 314, 321, 324, 328, 331, 341, 359,
];

/// Décalage, depuis `base`, du n° de sprite (`POKE`).
pub const PARAM_SPRITE: u16 = 3;
/// Décalage du n° de frame (`POKE`).
pub const PARAM_FRAME: u16 = 4;
/// Décalage de la colonne `x` (mot, `DPOKE`).
pub const PARAM_X: u16 = 5;
/// Décalage de la ligne `y` (`POKE`).
pub const PARAM_Y: u16 = 7;

/// Plus grand numéro de ligne produit (choix prudent : la ROM accepte des
/// numéros plus grands, 99 999 essayé).
pub const MAX_LINE: u32 = 32_767;

/// Marge exigée par `RESERVE` entre la fin du programme (`$621F`) et la
/// nouvelle valeur de `HIMEM` : `RESERVE n` est refusé si `n` ≤ fin + 512
/// (`$2A5C`), d'où au moins 513 octets (mesuré : avec `$621F` = 26 958,
/// `RESERVE 27470` est refusé, `RESERVE 27471` accepté).
pub const RESERVE_GAP: usize = 0x201;

/// Longueur maximale (en caractères, numéro compris) d'une ligne produite :
/// une ligne et demie de l'écran du 48K, saisie sans risque.
pub const MAX_TEXT_LINE: usize = 64;

/// Mémoire visée par le programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    /// Lynx 48K (16 Ko de RAM pour le BASIC : `HIMEM` = `$9FF8`) ; le
    /// programme marche aussi sur le 96K.
    Lynx48,
    /// Lynx 96K seulement (`HIMEM` = `$DFF8`).
    Lynx96,
    /// Lynx 128K (`HIMEM` = `$DFF8`, programme en `$69E6`).
    Lynx128,
}

impl Memory {
    /// Mémoire demandée par l'option `memoire` (`48`, `96` ou `128`) pour
    /// le modèle d'écran du mode ; défaut : 48 (`sw-48k`) ou 128
    /// (`sw-128k`).
    ///
    /// # Erreurs
    /// Valeur inconnue, ou qui ne correspond pas à l'écran du mode.
    pub fn from_option(model: LynxModel, value: Option<&str>) -> Result<Self, FormatError> {
        match (model, value.map(str::trim)) {
            (LynxModel::Lynx48, None | Some("48")) => Ok(Self::Lynx48),
            (LynxModel::Lynx48, Some("96")) => Ok(Self::Lynx96),
            (LynxModel::Lynx128, None | Some("128")) => Ok(Self::Lynx128),
            (LynxModel::Lynx48, Some(v)) => Err(FormatError::Unsupported(tr!(
                "option memoire : « {v} » (48 ou 96 pour l'écran de 256 pixels)"
            ))),
            (LynxModel::Lynx128, Some(v)) => Err(FormatError::Unsupported(tr!(
                "option memoire : « {v} » (128 seulement pour l'écran de 512 pixels)"
            ))),
        }
    }

    /// Modèle d'écran (routine `lynx_draw`).
    pub fn model(self) -> LynxModel {
        match self {
            Self::Lynx48 | Self::Lynx96 => LynxModel::Lynx48,
            Self::Lynx128 => LynxModel::Lynx128,
        }
    }

    /// `HIMEM` d'origine (exclu) : fin du bloc de code machine.
    pub fn top(self) -> u16 {
        match self {
            Self::Lynx48 => 0x9FF8,
            Self::Lynx96 | Self::Lynx128 => 0xDFF8,
        }
    }

    /// Début du programme BASIC (`$61FA`).
    pub fn program_start(self) -> u16 {
        match self {
            Self::Lynx48 | Self::Lynx96 => 0x694D,
            Self::Lynx128 => 0x69E6,
        }
    }

    /// Libellé (manifeste).
    pub fn label(self) -> &'static str {
        match self {
            Self::Lynx48 => "Lynx 48K, 96K",
            Self::Lynx96 => "Lynx 96K",
            Self::Lynx128 => "Lynx 128K",
        }
    }
}

/// Binaire du préambule et de la routine (en `ORG 0`) et ses positions à
/// reloger.
pub fn code(model: LynxModel) -> (&'static [u8], &'static [usize]) {
    match model {
        LynxModel::Lynx48 => (&CODE_48, &RELOC_48),
        LynxModel::Lynx128 => (&CODE_128, &RELOC_128),
    }
}

/// Frames encodées (`lynx-planar`) d'un sprite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteFrames {
    /// Nom (ASCII, manifeste).
    pub name: String,
    /// Frames `lynx-planar`.
    pub frames: Vec<Vec<u8>>,
}

/// Taille du bloc de code machine : code, table (1 + 3 octets par sprite,
/// 2 par frame) et frames.
pub fn block_len(model: LynxModel, sprites: &[SpriteFrames]) -> usize {
    code(model).0.len()
        + 1
        + 3 * sprites.len()
        + sprites
            .iter()
            .map(|s| s.frames.iter().map(|f| 2 + f.len()).sum::<usize>())
            .sum::<usize>()
}

/// Bloc de code machine relogé en `base` (voir le module).
///
/// # Erreurs
/// Aucun sprite, plus de 255 sprites ou de 255 frames par sprite, sprite
/// sans frame, bloc qui dépasse 64 Kio.
///
/// # Exemple
/// ```
/// use sprite_formats::asm::LynxModel;
/// use sprite_formats::basic::lynx::{SpriteFrames, block, block_len, code};
/// let s = [SpriteFrames { name: "A".into(), frames: vec![vec![1, 1, 1, 0, 0x7F, 0x80, 0, 0]] }];
/// let b = block(LynxModel::Lynx48, 0x9000, &s).unwrap();
/// assert_eq!(b.len(), block_len(LynxModel::Lynx48, &s));
/// let t = code(LynxModel::Lynx48).0.len();
/// assert_eq!(&b[0..3], &[0xC3, 0x08, 0x90]); // JP base + 8
/// assert_eq!(b[t], 1); // un sprite
/// assert_eq!(b[t + 1], 1); // une frame, liste en base + t + 4
/// assert_eq!(&b[t + 2..t + 4], &(0x9000 + t as u16 + 4).to_le_bytes());
/// ```
pub fn block(
    model: LynxModel,
    base: u16,
    sprites: &[SpriteFrames],
) -> Result<Vec<u8>, FormatError> {
    if sprites.is_empty() || sprites.len() > 255 {
        return Err(FormatError::Unsupported(tr!(
            "{} sprite(s) : 1 à 255 attendus",
            sprites.len()
        )));
    }
    if let Some(s) = sprites
        .iter()
        .find(|s| s.frames.is_empty() || s.frames.len() > 255)
    {
        return Err(FormatError::Unsupported(tr!(
            "sprite « {} » : {} frame(s), 1 à 255 attendues",
            s.name,
            s.frames.len()
        )));
    }
    let len = block_len(model, sprites);
    if usize::from(base) + len > 0x1_0000 {
        return Err(FormatError::Unsupported(tr!(
            "bloc de {len} octets en {base} : dépasse 64 Kio"
        )));
    }
    let (bin, reloc) = code(model);
    let mut out = bin.to_vec();
    for &at in reloc {
        let v = u16::from_le_bytes([out[at], out[at + 1]]).wrapping_add(base);
        out[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }
    let addr = |offset: usize| (usize::from(base) + offset) as u16;
    out.push(sprites.len() as u8);
    let lists = out.len() + 3 * sprites.len();
    let total_frames: usize = sprites.iter().map(|s| s.frames.len()).sum();
    let mut list_at = lists;
    let mut frame_at = lists + 2 * total_frames;
    let mut list_bytes = Vec::with_capacity(2 * total_frames);
    for s in sprites {
        out.push(s.frames.len() as u8);
        out.extend_from_slice(&addr(list_at).to_le_bytes());
        list_at += 2 * s.frames.len();
        for f in &s.frames {
            list_bytes.extend_from_slice(&addr(frame_at).to_le_bytes());
            frame_at += f.len();
        }
    }
    out.extend(list_bytes);
    for s in sprites {
        for f in &s.frames {
            out.extend_from_slice(f);
        }
    }
    debug_assert_eq!(out.len(), len);
    Ok(out)
}

/// Nombre du Lynx BASIC sur 5 octets : zéro = `$80 00 00 00 00` ; sinon
/// exposant `$C0 + e` (`e` = nombre de chiffres − 1) puis les 8 premiers
/// chiffres décimaux, deux par octet (DCB), complétés de zéros. Exemples
/// relevés dans la mémoire du programme : 12 → `C1 12 00 00 00`, 28 672 →
/// `C4 28 67 20 00`, 65 535 → `C4 65 53 50 00`.
///
/// ```
/// use sprite_formats::basic::lynx::number;
/// assert_eq!(number(0), [0x80, 0, 0, 0, 0]);
/// assert_eq!(number(3), [0xC0, 0x30, 0, 0, 0]);
/// assert_eq!(number(28672), [0xC4, 0x28, 0x67, 0x20, 0x00]);
/// ```
pub fn number(v: u32) -> [u8; 5] {
    if v == 0 {
        return [0x80, 0, 0, 0, 0];
    }
    let digits = v.to_string();
    let mut d = [0u8; 8];
    for (slot, c) in d.iter_mut().zip(digits.bytes()) {
        *slot = c - b'0';
    }
    let mut out = [0xC0 + (digits.len() as u8 - 1), 0, 0, 0, 0];
    for k in 0..4 {
        out[1 + k] = d[2 * k] << 4 | d[2 * k + 1];
    }
    out
}

/// Expression simple : constante entière ou variable d'une lettre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expr {
    /// Constante (0 à 99 999 999).
    Num(u32),
    /// Variable `A` à `Z`.
    Var(char),
}

impl Expr {
    fn text(self) -> String {
        match self {
            Expr::Num(n) => n.to_string(),
            Expr::Var(c) => c.to_string(),
        }
    }

    /// `$7D`, l'opérande, `$7F` : constante `$7E` + [`number`], variable =
    /// son rang (`A` = 1).
    fn tokens(self, out: &mut Vec<u8>) -> Result<(), FormatError> {
        out.push(0x7D);
        match self {
            Expr::Num(n) => {
                out.push(0x7E);
                out.extend_from_slice(&number(n));
            }
            Expr::Var(c) => out.push(var_rank(c)?),
        }
        out.push(0x7F);
        Ok(())
    }
}

/// Rang d'une variable (`A` = 1 … `Z` = 26).
fn var_rank(c: char) -> Result<u8, FormatError> {
    if c.is_ascii_uppercase() {
        Ok(c as u8 - b'A' + 1)
    } else {
        Err(FormatError::Unsupported(tr!(
            "variable « {c} » : une lettre de A à Z"
        )))
    }
}

/// Instruction du sous-ensemble produit (une par ligne).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    /// `REM texte` (jeton `$17`, texte tel quel).
    Rem(String),
    /// `RESERVE n` (`$3D`).
    Reserve(u32),
    /// `MLOAD "nom"` (`$49`).
    Mload(String),
    /// `PAPER n` (`$07`).
    Paper(u8),
    /// `INK n` (`$06`).
    Ink(u8),
    /// `CLS` (`$13`).
    Cls,
    /// `V=expression` (`LET` implicite, `$00`).
    Let(char, Expr),
    /// `POKE adresse,valeur` (`$0C`).
    Poke(u32, Expr),
    /// `DPOKE adresse,valeur` (`$0A`).
    Dpoke(u32, Expr),
    /// `CALL adresse` (`$24`).
    Call(u32),
    /// `GOSUB ligne` (`$11`).
    Gosub(u32),
    /// `GOTO ligne` (`$10`).
    Goto(u32),
    /// `RETURN` (`$12`).
    Return,
    /// `END` (`$0D`).
    End,
}

impl Stmt {
    /// Texte tapé au clavier (majuscules, sans espace superflu).
    pub fn text(&self) -> String {
        match self {
            Stmt::Rem(t) => format!("REM {t}"),
            Stmt::Reserve(n) => format!("RESERVE {n}"),
            Stmt::Mload(n) => format!("MLOAD \"{n}\""),
            Stmt::Paper(n) => format!("PAPER {n}"),
            Stmt::Ink(n) => format!("INK {n}"),
            Stmt::Cls => "CLS".into(),
            Stmt::Let(v, e) => format!("{v}={}", e.text()),
            Stmt::Poke(a, e) => format!("POKE {a},{}", e.text()),
            Stmt::Dpoke(a, e) => format!("DPOKE {a},{}", e.text()),
            Stmt::Call(a) => format!("CALL {a}"),
            Stmt::Gosub(n) => format!("GOSUB {n}"),
            Stmt::Goto(n) => format!("GOTO {n}"),
            Stmt::Return => "RETURN".into(),
            Stmt::End => "END".into(),
        }
    }

    /// Octets de l'instruction tels que la ROM les range après avoir lu
    /// [`Stmt::text`] (relevés dans MAME : jeton de l'instruction, puis
    /// pour `V=e` la lettre en ASCII et `=` ($3D), pour `POKE a,v` deux
    /// expressions séparées par `,` ($2C) ; le texte de `REM` et la chaîne
    /// de `MLOAD` sont gardés tels quels).
    ///
    /// # Erreurs
    /// Texte non ASCII ou contenant `"` ou un retour à la ligne, variable
    /// hors de `A`–`Z`.
    pub fn tokens(&self) -> Result<Vec<u8>, FormatError> {
        let mut out = Vec::new();
        let plain = |t: &str| -> Result<(), FormatError> {
            if t.is_ascii() && !t.contains(['"', '\r', '\n']) && !t.starts_with(' ') {
                Ok(())
            } else {
                Err(FormatError::Unsupported(tr!(
                    "texte « {t} » : ASCII, sans guillemet ni espace initial"
                )))
            }
        };
        match self {
            Stmt::Rem(t) => {
                plain(t)?;
                out.push(0x17);
                out.extend_from_slice(t.as_bytes());
            }
            Stmt::Reserve(n) => {
                out.push(0x3D);
                Expr::Num(*n).tokens(&mut out)?;
            }
            Stmt::Mload(n) => {
                plain(n)?;
                out.extend_from_slice(&[0x49, b'"']);
                out.extend_from_slice(n.as_bytes());
                out.push(b'"');
            }
            Stmt::Paper(n) => {
                out.push(0x07);
                Expr::Num(u32::from(*n)).tokens(&mut out)?;
            }
            Stmt::Ink(n) => {
                out.push(0x06);
                Expr::Num(u32::from(*n)).tokens(&mut out)?;
            }
            Stmt::Cls => out.push(0x13),
            Stmt::Let(v, e) => {
                var_rank(*v)?;
                out.extend_from_slice(&[0x00, *v as u8, b'=']);
                e.tokens(&mut out)?;
            }
            Stmt::Poke(a, e) | Stmt::Dpoke(a, e) => {
                out.push(if matches!(self, Stmt::Poke(..)) {
                    0x0C
                } else {
                    0x0A
                });
                Expr::Num(*a).tokens(&mut out)?;
                out.push(b',');
                e.tokens(&mut out)?;
            }
            Stmt::Call(a) => {
                out.push(0x24);
                Expr::Num(*a).tokens(&mut out)?;
            }
            Stmt::Gosub(n) => {
                out.push(0x11);
                Expr::Num(*n).tokens(&mut out)?;
            }
            Stmt::Goto(n) => {
                out.push(0x10);
                Expr::Num(*n).tokens(&mut out)?;
            }
            Stmt::Return => out.push(0x12),
            Stmt::End => out.push(0x0D),
        }
        Ok(out)
    }
}

/// Ligne numérotée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Numéro (1 à [`MAX_LINE`]).
    pub number: u32,
    /// Instruction.
    pub stmt: Stmt,
}

/// Texte du programme (une ligne par ligne BASIC, fins de ligne `\n`).
pub fn listing(lines: &[Line]) -> String {
    lines
        .iter()
        .map(|l| format!("{} {}\n", l.number, l.stmt.text()))
        .collect()
}

/// Programme en mémoire, tel que le range la ROM après la saisie de
/// [`listing`] (et tel que `SAVE` l'écrit) : pour chaque ligne, numéro
/// ([`number`]), longueur totale de la ligne (octet), instruction
/// ([`Stmt::tokens`]), `$0D` ; puis l'octet de fin `$80`.
///
/// # Erreurs
/// Numéros non croissants ou hors de 1–[`MAX_LINE`], ligne de plus de 255
/// octets, instruction refusée par [`Stmt::tokens`].
pub fn tokenize(lines: &[Line]) -> Result<Vec<u8>, FormatError> {
    let mut out = Vec::new();
    let mut last = 0;
    for l in lines {
        if l.number <= last || l.number > MAX_LINE {
            return Err(FormatError::Unsupported(tr!(
                "ligne {} : numéros croissants de 1 à {MAX_LINE} attendus",
                l.number
            )));
        }
        last = l.number;
        let body = l.stmt.tokens()?;
        let len = 5 + 1 + body.len() + 1;
        let len = u8::try_from(len).map_err(|_| {
            FormatError::Unsupported(tr!("ligne {} : {len} octets (255 au plus)", l.number))
        })?;
        out.extend_from_slice(&number(l.number));
        out.push(len);
        out.extend(body);
        out.push(0x0D);
    }
    out.push(0x80);
    Ok(out)
}

/// Copie d'une frame dans l'exemple : sprite, frame, colonne `x`, ligne `y`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// N° de sprite.
    pub sprite: u8,
    /// N° de frame.
    pub frame: u8,
    /// Colonne en pixels.
    pub x: u16,
    /// Ligne.
    pub y: u8,
}

/// Positions de l'exemple : chaque frame de chaque sprite (`sizes` =
/// largeur, hauteur, nombre de frames), de gauche à droite à partir de
/// (8, 6), espacées de 4 pixels, la copie `k` en colonne `x ≡ [0, 3, 5,
/// 7][k mod 4] (mod 8)` (décalages dans l'octet), rangée suivante quand la
/// ligne est pleine ; arrêt à la première copie qui ne tient plus.
pub fn example_placements(width: u32, sizes: &[(u32, u32, usize)]) -> Vec<Placement> {
    const SHIFTS: [u32; 4] = [0, 3, 5, 7];
    let mut out = Vec::new();
    let (mut cx, mut y, mut row_h) = (8u32, 6u32, 0u32);
    let mut k = 0usize;
    for (s, &(w, h, n)) in sizes.iter().enumerate() {
        for f in 0..n {
            let shift = SHIFTS[k % 4];
            let mut x = cx.next_multiple_of(8) + shift;
            if x + w > width {
                y += row_h + 4;
                row_h = 0;
                x = 8 + shift;
            }
            if x + w > width || y + h > crate::native::lynx::LINES {
                return out;
            }
            out.push(Placement {
                sprite: s as u8,
                frame: f as u8,
                x: x as u16,
                y: y as u8,
            });
            row_h = row_h.max(h);
            cx = x + w + 4;
            k += 1;
        }
    }
    out
}

/// Paramètres du programme.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Mémoire visée.
    pub memory: Memory,
    /// Sprites (frames `lynx-planar`).
    pub sprites: &'a [SpriteFrames],
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Couleur du papier (`PAPER`, 0 à 7).
    pub paper: u8,
    /// Couleur de l'encre (`INK`, 0 à 7).
    pub ink: u8,
    /// Copies de l'exemple (`None` : pas d'exemple, `END` après `CLS`).
    pub example: Option<&'a [Placement]>,
    /// Titre (premier `REM`, ASCII).
    pub title: &'a str,
    /// Lignes `REM` d'aide (ASCII), après le titre.
    pub help: &'a [String],
    /// Nom du programme sur la cassette (`LOAD "nom"`) ; le bloc de code
    /// s'appelle `nom` + `M`.
    pub name: &'a str,
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Lignes du programme.
    pub lines: Vec<Line>,
    /// Texte (`.bas`).
    pub text: String,
    /// Programme en mémoire (bloc `B` de la cassette).
    pub tokens: Vec<u8>,
    /// Adresse du bloc de code (`RESERVE`, `CALL`).
    pub base: u16,
    /// Bloc de code machine (bloc `M`).
    pub block: Vec<u8>,
    /// Cassette `.tap` : bloc `B` puis bloc `M`.
    pub tape: Vec<u8>,
    /// Nom du bloc de code (`MLOAD`).
    pub code_name: String,
    /// Ligne du sous-programme d'affichage (`GOSUB`).
    pub show_line: u32,
    /// Dernière ligne (`GOTO` sur elle-même avec l'exemple, sinon `END`).
    pub end_line: u32,
    /// Octets libres entre la fin du programme + 513 et `base` (≥ 0).
    pub spare: usize,
}

/// Nom de cassette valide : 1 à 9 caractères `A`–`Z`, `0`–`9`.
///
/// # Erreurs
/// Autre nom.
pub fn check_name(name: &str) -> Result<(), FormatError> {
    if (1..=9).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        Ok(())
    } else {
        Err(FormatError::Unsupported(tr!(
            "nom de cassette « {name} » : 1 à 9 lettres majuscules ou chiffres"
        )))
    }
}

/// Construit le programme, le bloc de code et la cassette (voir le module).
///
/// # Erreurs
/// Couleur hors de 0–7, nom de cassette invalide, numérotation qui dépasse
/// [`MAX_LINE`], bloc invalide ([`block`]), ou programme et bloc qui ne
/// tiennent pas dans la mémoire du modèle (fin du programme + 513 octets ≤
/// `base`).
///
/// # Exemple
/// ```
/// use sprite_formats::basic::lynx::{Memory, Params, SpriteFrames, program};
/// // Un pixel blanc opaque : en-tête (W = 1, h = 1, w = 1), masque $7F,
/// // bleu, rouge et vert $80.
/// let sprites = [SpriteFrames {
///     name: "point".into(),
///     frames: vec![vec![1, 1, 1, 0, 0x7F, 0x80, 0x80, 0x80]],
/// }];
/// let g = program(&Params {
///     memory: Memory::Lynx48,
///     sprites: &sprites,
///     start: 10,
///     step: 10,
///     paper: 1,
///     ink: 7,
///     example: None,
///     title: "DEMO",
///     help: &[],
///     name: "DEMO",
/// })?;
/// // Bloc collé sous HIMEM (40952 sur un Lynx 48K).
/// assert_eq!(usize::from(g.base) + g.block.len(), 40952);
/// assert!(g.text.contains(&format!("RESERVE {}", g.base)));
/// assert!(g.text.contains("MLOAD \"DEMOM\""));
/// assert_eq!(g.tokens.last(), Some(&0x80));
/// assert!(g.tape.starts_with(b"\"DEMO\"B"));
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    if p.paper > 7 || p.ink > 7 {
        return Err(FormatError::Unsupported(tr!(
            "couleurs {} et {} : 0 à 7 attendus",
            p.paper,
            p.ink
        )));
    }
    check_name(p.name)?;
    let model = p.memory.model();
    let len = block_len(model, p.sprites);
    let top = usize::from(p.memory.top());
    let hint = || {
        if p.memory == Memory::Lynx48 {
            tr!(" ou viser le 96K (option memoire=96)")
        } else {
            String::new()
        }
    };
    let base = top
        .checked_sub(len)
        .filter(|&b| b > 0x6000)
        .ok_or_else(|| {
            FormatError::Unsupported(tr!(
                "bloc de code de {len} octets : ne tient pas sous {top} ({}) ; réduire les frames (option frames){}",
                p.memory.label(),
                hint()
            ))
        })? as u16;
    let b = u32::from(base);
    let code_name = format!("{}M", p.name);
    // Instructions, le saut vers le sous-programme étant résolu après
    // numérotation (index de l'instruction cible).
    enum Item {
        Plain(Stmt),
        GosubShow,
        GotoSelf,
    }
    let mut items: Vec<Item> = Vec::new();
    items.push(Item::Plain(Stmt::Rem(p.title.to_owned())));
    items.extend(p.help.iter().map(|h| Item::Plain(Stmt::Rem(h.clone()))));
    items.push(Item::Plain(Stmt::Reserve(b)));
    items.push(Item::Plain(Stmt::Mload(code_name.clone())));
    items.push(Item::Plain(Stmt::Paper(p.paper)));
    items.push(Item::Plain(Stmt::Ink(p.ink)));
    items.push(Item::Plain(Stmt::Cls));
    match p.example {
        Some(places) => {
            let mut last: Option<Placement> = None;
            for pl in places {
                let changed = |f: fn(&Placement) -> u32| last.is_none_or(|l| f(&l) != f(pl));
                if changed(|q| u32::from(q.sprite)) {
                    items.push(Item::Plain(Stmt::Let('S', Expr::Num(pl.sprite.into()))));
                }
                if changed(|q| u32::from(q.frame)) {
                    items.push(Item::Plain(Stmt::Let('F', Expr::Num(pl.frame.into()))));
                }
                if changed(|q| u32::from(q.x)) {
                    items.push(Item::Plain(Stmt::Let('X', Expr::Num(pl.x.into()))));
                }
                if changed(|q| u32::from(q.y)) {
                    items.push(Item::Plain(Stmt::Let('Y', Expr::Num(pl.y.into()))));
                }
                items.push(Item::GosubShow);
                last = Some(*pl);
            }
            items.push(Item::GotoSelf);
        }
        None => items.push(Item::Plain(Stmt::End)),
    }
    let show_index = items.len();
    let at = |o: u16| u32::from(base + o);
    items.push(Item::Plain(Stmt::Poke(at(PARAM_SPRITE), Expr::Var('S'))));
    items.push(Item::Plain(Stmt::Poke(at(PARAM_FRAME), Expr::Var('F'))));
    items.push(Item::Plain(Stmt::Dpoke(at(PARAM_X), Expr::Var('X'))));
    items.push(Item::Plain(Stmt::Poke(at(PARAM_Y), Expr::Var('Y'))));
    items.push(Item::Plain(Stmt::Call(b)));
    items.push(Item::Plain(Stmt::Return));
    let number_of = |i: usize| p.start + p.step * i as u32;
    let last_number = number_of(items.len() - 1);
    if p.start == 0 || last_number > MAX_LINE {
        return Err(FormatError::Unsupported(tr!(
            "numérotation : {} lignes de {} en {} dépassent {MAX_LINE}",
            items.len(),
            p.start,
            p.step
        )));
    }
    let show_line = number_of(show_index);
    let end_line = number_of(show_index - 1);
    let lines: Vec<Line> = items
        .into_iter()
        .enumerate()
        .map(|(i, item)| Line {
            number: number_of(i),
            stmt: match item {
                Item::Plain(s) => s,
                Item::GosubShow => Stmt::Gosub(show_line),
                Item::GotoSelf => Stmt::Goto(number_of(i)),
            },
        })
        .collect();
    let text = listing(&lines);
    if let Some(long) = text.lines().find(|l| l.len() > MAX_TEXT_LINE) {
        return Err(FormatError::Unsupported(tr!(
            "ligne de plus de {MAX_TEXT_LINE} caractères : {long}"
        )));
    }
    let tokens = tokenize(&lines)?;
    let need = usize::from(p.memory.program_start()) + tokens.len() + RESERVE_GAP;
    if need > usize::from(base) {
        return Err(FormatError::Unsupported(tr!(
            "mémoire insuffisante ({}) : programme BASIC de {} octets en {}, 513 octets de pile, bloc de code de {len} octets sous {top} : {} octets de trop ; réduire les frames (option frames){}",
            p.memory.label(),
            tokens.len(),
            p.memory.program_start(),
            need - usize::from(base),
            hint()
        )));
    }
    let block = block(model, base, p.sprites)?;
    let mut tape = crate::native::lynx_tap::write_basic(&crate::native::lynx_tap::BasicProgram {
        name: p.name.to_owned(),
        program: tokens.clone(),
    })?;
    tape.extend(crate::native::lynx_tap::write(
        &crate::native::lynx_tap::MachineCode {
            name: code_name.clone(),
            load: base,
            data: block.clone(),
            exec: 0,
        },
    )?);
    Ok(Generated {
        lines,
        text,
        tokens,
        base,
        block,
        tape,
        code_name,
        show_line,
        end_line,
        spare: usize::from(base) - need,
    })
}

/// Source sjasmplus du bloc de code en `base` (préambule, routine, puis
/// l'étiquette de la table, écrite par l'éditeur), fourni avec le
/// programme pour référence.
pub fn block_source(memory: Memory, base: u16) -> String {
    format!(
        "; Bloc de code machine du programme Lynx BASIC ({}), chargé par MLOAD en {base}.\n; CPU Z80A, assembleur sjasmplus.\n        ORG {base}\n{STUB_SOURCE}{}lyb_table:\n        ; table des sprites et frames lynx-planar (voir le manifeste)\n",
        memory.label(),
        crate::asm::lynx_draw_routine(memory.model())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprites() -> Vec<SpriteFrames> {
        vec![
            SpriteFrames {
                name: "A".into(),
                frames: vec![
                    vec![1, 1, 1, 0, 0x7F, 0x80, 0, 0],
                    vec![1, 1, 2, 0, 0x3F, 0xC0, 0, 0],
                ],
            },
            SpriteFrames {
                name: "B".into(),
                frames: vec![vec![1, 1, 8, 0, 0x00, 0xFF, 0xFF, 0xFF]],
            },
        ]
    }

    #[test]
    fn numbers_match_the_rom() {
        // Valeurs relevées dans la mémoire du programme (MAME, 48K).
        assert_eq!(number(10), [0xC1, 0x10, 0, 0, 0]);
        assert_eq!(number(12), [0xC1, 0x12, 0, 0, 0]);
        assert_eq!(number(255), [0xC2, 0x25, 0x50, 0, 0]);
        assert_eq!(number(1000), [0xC3, 0x10, 0, 0, 0]);
        assert_eq!(number(50000), [0xC4, 0x50, 0, 0, 0]);
        assert_eq!(number(65535), [0xC4, 0x65, 0x53, 0x50, 0x00]);
        assert_eq!(number(100000), [0xC5, 0x10, 0, 0, 0]);
        assert_eq!(number(32767), [0xC4, 0x32, 0x76, 0x70, 0x00]);
        assert_eq!(number(99999), [0xC4, 0x99, 0x99, 0x90, 0x00]);
    }

    #[test]
    fn statements_match_the_rom() {
        // Lignes tapées dans MAME (48K) et relues dans la mémoire.
        let l = |n, s| Line { number: n, stmt: s };
        let prog = tokenize(&[
            l(10, Stmt::Rem("ABC".into())),
            l(20, Stmt::Let('A', Expr::Num(12))),
            l(110, Stmt::Ink(7)),
            l(120, Stmt::Paper(0)),
            l(130, Stmt::Cls),
            l(140, Stmt::Dpoke(28672, Expr::Num(0))),
            l(150, Stmt::Poke(28674, Expr::Num(255))),
            l(180, Stmt::End),
            l(200, Stmt::Return),
            l(300, Stmt::Reserve(50000)),
            l(310, Stmt::Mload("AB".into())),
        ])
        .unwrap();
        let want: Vec<u8> = [
            "C1 10 00 00 00 0B 17 41 42 43 0D",
            "C1 20 00 00 00 12 00 41 3D 7D 7E C1 12 00 00 00 7F 0D",
            "C2 11 00 00 00 10 06 7D 7E C0 70 00 00 00 7F 0D",
            "C2 12 00 00 00 10 07 7D 7E 80 00 00 00 00 7F 0D",
            "C2 13 00 00 00 08 13 0D",
            "C2 14 00 00 00 19 0A 7D 7E C4 28 67 20 00 7F 2C 7D 7E 80 00 00 00 00 7F 0D",
            "C2 15 00 00 00 19 0C 7D 7E C4 28 67 40 00 7F 2C 7D 7E C2 25 50 00 00 7F 0D",
            "C2 18 00 00 00 08 0D 0D",
            "C2 20 00 00 00 08 12 0D",
            "C2 30 00 00 00 10 3D 7D 7E C4 50 00 00 00 7F 0D",
            "C2 31 00 00 00 0C 49 22 41 42 22 0D",
            "80",
        ]
        .join(" ")
        .split(' ')
        .map(|h| u8::from_str_radix(h, 16).unwrap())
        .collect();
        assert_eq!(prog, want);
        // GOSUB 200, CALL 28672, variable dans une expression (S = 19).
        assert_eq!(
            Stmt::Gosub(200).tokens().unwrap(),
            [0x11, 0x7D, 0x7E, 0xC2, 0x20, 0, 0, 0, 0x7F]
        );
        assert_eq!(
            Stmt::Poke(1, Expr::Var('S')).tokens().unwrap(),
            [
                0x0C, 0x7D, 0x7E, 0xC0, 0x10, 0, 0, 0, 0x7F, 0x2C, 0x7D, 0x13, 0x7F
            ]
        );
        assert!(Stmt::Let('a', Expr::Num(1)).tokens().is_err());
        assert!(Stmt::Rem("\"X\"".into()).tokens().is_err());
        assert!(tokenize(&[l(20, Stmt::End), l(10, Stmt::End)]).is_err());
        assert!(tokenize(&[l(MAX_LINE + 1, Stmt::End)]).is_err());
    }

    #[test]
    fn block_layout_and_relocation() {
        let s = sprites();
        for model in [LynxModel::Lynx48, LynxModel::Lynx128] {
            let b = block(model, 0x9000, &s).unwrap();
            let t = code(model).0.len();
            assert_eq!(b.len(), block_len(model, &s));
            assert_eq!(b.len(), t + 1 + 6 + 6 + 24);
            assert_eq!(&b[0..3], &[0xC3, 0x08, 0x90]);
            // Table : 2 sprites ; 2 frames, liste en t+7 ; 1 frame, liste en t+11.
            assert_eq!(b[t], 2);
            assert_eq!(b[t + 1], 2);
            assert_eq!(&b[t + 2..t + 4], &(0x9000 + t as u16 + 7).to_le_bytes());
            assert_eq!(b[t + 4], 1);
            assert_eq!(&b[t + 5..t + 7], &(0x9000 + t as u16 + 11).to_le_bytes());
            // Frames en t+13, t+21, t+29.
            for (k, off) in [13u16, 21, 29].into_iter().enumerate() {
                assert_eq!(
                    &b[t + 7 + 2 * k..t + 9 + 2 * k],
                    &(0x9000 + t as u16 + off).to_le_bytes()
                );
            }
            assert_eq!(&b[t + 29..], &s[1].frames[0][..]);
        }
        assert!(block(LynxModel::Lynx48, 0x9000, &[]).is_err());
        let mut many = sprites();
        many[0].frames = vec![vec![1, 1, 1, 0, 0, 0, 0, 0]; 256];
        assert!(block(LynxModel::Lynx48, 0x9000, &many).is_err());
    }

    #[test]
    fn program_layout_memory_and_refusals() {
        let s = sprites();
        let places = example_placements(256, &[(8, 1, 2), (8, 1, 1)]);
        assert_eq!(
            places,
            [
                Placement {
                    sprite: 0,
                    frame: 0,
                    x: 8,
                    y: 6
                },
                Placement {
                    sprite: 0,
                    frame: 1,
                    x: 27,
                    y: 6
                },
                Placement {
                    sprite: 1,
                    frame: 0,
                    x: 45,
                    y: 6
                },
            ]
        );
        let help = vec!["AIDE".to_owned()];
        let params = Params {
            memory: Memory::Lynx48,
            sprites: &s,
            start: 10,
            step: 10,
            paper: 1,
            ink: 7,
            example: Some(&places),
            title: "T",
            help: &help,
            name: "SPRITES",
        };
        let g = program(&params).unwrap();
        let len = block_len(LynxModel::Lynx48, &s);
        assert_eq!(usize::from(g.base), 0x9FF8 - len);
        let b = g.base;
        assert!(g.text.starts_with(&format!(
            "10 REM T\n20 REM AIDE\n30 RESERVE {b}\n40 MLOAD \"SPRITESM\"\n50 PAPER 1\n60 INK 7\n70 CLS\n80 S=0\n90 F=0\n100 X=8\n110 Y=6\n120 GOSUB {}\n130 F=1\n140 X=27\n150 GOSUB",
            g.show_line
        )));
        assert!(g.text.contains(&format!("{0} GOTO {0}\n", g.end_line)));
        assert!(g.text.ends_with(&format!(
            "{} POKE {},S\n{} POKE {},F\n{} DPOKE {},X\n{} POKE {},Y\n{} CALL {b}\n{} RETURN\n",
            g.show_line,
            b + 3,
            g.show_line + 10,
            b + 4,
            g.show_line + 20,
            b + 5,
            g.show_line + 30,
            b + 7,
            g.show_line + 40,
            g.show_line + 50
        )));
        assert_eq!(g.tokens, tokenize(&g.lines).unwrap());
        assert_eq!(
            g.spare,
            usize::from(b) - 0x694D - g.tokens.len() - RESERVE_GAP
        );
        // Cassette : bloc B puis bloc M de code relu à l'identique.
        let blocks = crate::native::lynx_tap::read_blocks(&g.tape).unwrap();
        assert_eq!(blocks.len(), 2);
        match (&blocks[0], &blocks[1]) {
            (crate::native::lynx_tap::Block::Basic(p), crate::native::lynx_tap::Block::Code(c)) => {
                assert_eq!((p.name.as_str(), &p.program), ("SPRITES", &g.tokens));
                assert_eq!((c.name.as_str(), c.load, c.exec), ("SPRITESM", b, 0));
                assert_eq!(c.data, g.block);
            }
            other => panic!("{other:?}"),
        }
        // Sans exemple : END puis le sous-programme.
        let g = program(&Params {
            example: None,
            memory: Memory::Lynx128,
            ..params.clone()
        })
        .unwrap();
        assert!(g.text.contains("80 END\n90 POKE"));
        assert_eq!(
            usize::from(g.base),
            0xDFF8 - block_len(LynxModel::Lynx128, &s)
        );
        // Refus : couleur, nom, numérotation, mémoire.
        assert!(
            program(&Params {
                paper: 8,
                ..params.clone()
            })
            .is_err()
        );
        assert!(
            program(&Params {
                name: "sprites",
                ..params.clone()
            })
            .is_err()
        );
        assert!(
            program(&Params {
                start: 32_700,
                ..params.clone()
            })
            .is_err()
        );
        let big = vec![SpriteFrames {
            name: "G".into(),
            frames: vec![vec![0; 4 + 4 * 32 * 50]; 2],
        }];
        let err = program(&Params {
            sprites: &big,
            ..params.clone()
        })
        .unwrap_err();
        assert!(err.to_string().contains("memoire=96"), "{err}");
        assert!(
            program(&Params {
                sprites: &big,
                memory: Memory::Lynx96,
                ..params.clone()
            })
            .is_ok()
        );
    }

    #[test]
    fn memory_option() {
        use LynxModel::*;
        assert_eq!(Memory::from_option(Lynx48, None).unwrap(), Memory::Lynx48);
        assert_eq!(
            Memory::from_option(Lynx48, Some("96")).unwrap(),
            Memory::Lynx96
        );
        assert_eq!(Memory::from_option(Lynx128, None).unwrap(), Memory::Lynx128);
        assert!(Memory::from_option(Lynx48, Some("128")).is_err());
        assert!(Memory::from_option(Lynx128, Some("48")).is_err());
        assert_eq!(Memory::Lynx48.top(), 40952);
        assert_eq!(Memory::Lynx96.top(), 57336);
    }

    /// Le binaire relogé est identique à l'assemblage du source par
    /// sjasmplus à la même adresse (si sjasmplus est installé).
    #[test]
    fn blob_matches_sjasmplus() {
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : binaire non comparé");
            return;
        }
        for (tag, model) in [("48", LynxModel::Lynx48), ("128", LynxModel::Lynx128)] {
            let dir = std::env::temp_dir().join(format!("lynxb-{tag}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let src = format!(
                "        DEVICE NOSLOT64K\n        OUTPUT \"b.bin\"\n        ORG 0x8765\n{STUB_SOURCE}{}lyb_table:\n",
                crate::asm::lynx_draw_routine(model)
            );
            std::fs::write(dir.join("b.asm"), src).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--nologo", "b.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stdout));
            let assembled = std::fs::read(dir.join("b.bin")).unwrap();
            let ours = block(
                model,
                0x8765,
                &[SpriteFrames {
                    name: "A".into(),
                    frames: vec![vec![0]],
                }],
            )
            .unwrap();
            assert_eq!(&ours[..code(model).0.len()], &assembled[..], "{tag}");
            // Le source fourni avec le programme s'assemble aussi.
            std::fs::write(dir.join("c.asm"), block_source(Memory::Lynx48, 0x9000)).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--nologo", "c.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stdout));
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}
