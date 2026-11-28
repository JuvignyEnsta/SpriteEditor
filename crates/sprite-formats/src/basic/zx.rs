//! ZX Spectrum : programmes Sinclair BASIC qui affichent les sprites
//! (famille A : routine en `DATA`, `RANDOMIZE USR`).
//!
//! Le programme charge en mémoire, par des lignes `DATA` à somme de
//! contrôle, un **binaire Z80** (préambule [`ZXB_STUB`] + routines
//! `zx_draw_masked` et `zx_scr_addr` de [`crate::asm::ZX_DRAW_MASKED`]),
//! une table des sprites et les frames au format `zx-linear` masqué
//! (masque, graphique par octet, puis attributs).
//!
//! | Adresse | Contenu |
//! |---|---|
//! | `B` | `RANDOMIZE USR B` : affiche (sauve d'abord le fond si un tampon est demandé) |
//! | `B + 3` | `RANDOMIZE USR B+3` : restaure le fond du tampon demandé |
//! | `B + 6` | paramètres : n° de sprite, x (points), y (ligne), n° de frame, tampon de fond (255 : aucun) — un octet chacun, écrits par `POKE` |
//! | `B + 389` | table : nombre de sprites, puis 8 octets par sprite : adresse de la frame 0 (2), taille d'une frame (2), nombre de frames, largeur en octets, hauteur, (inutilisé) |
//! | ensuite | frames, puis les tampons de fond (non chargés) |
//!
//! `RANDOMIZE USR` ne passe aucun paramètre : le BASIC les écrit d'abord
//! dans le bloc de paramètres. `x` est arrondi à la colonne (8 points), `y`
//! est la ligne depuis le haut (0–191). Un n° hors table ou un sprite qui
//! sortirait de l'écran ne dessine rien. Le préambule ne touche ni à `IY`
//! (variables système, routine d'interruption de la ROM) ni aux registres
//! auxiliaires (`HL'` doit être conservé au retour au BASIC).
//!
//! Le binaire est relogeable comme celui du CPC ([`ZXB_CODE`],
//! [`ZXB_RELOC`]) ; le test `blob_matches_sjasmplus` le compare à
//! l'assemblage par sjasmplus.

use super::{DataFormat, Program, data_payloads};
use crate::error::FormatError;
use crate::native::zx_tap;

/// Source sjasmplus du préambule (à assembler avant
/// [`crate::asm::ZX_DRAW_MASKED`], puis l'étiquette `zxb_table`).
pub const ZXB_STUB: &str = r#"; zxb : point d'entrée BASIC des sprites Spectrum, avec sauvegarde du fond.
;   RANDOMIZE USR base   : affiche (sauve d'abord le fond si fond < nombre
;                          de tampons)
;   RANDOMIZE USR base+3 : restaure le fond du tampon n° « fond »
;   Paramètres (POKE base+6 à base+10) : sprite, x, y, frame, fond (255 :
;   sans sauvegarde).
zxb_entry:
        jp zxb_draw
zxb_erase_entry:
        jp zxb_erase
zxb_par:
        db 0,0,0,0,255          ; sprite, x, y, frame, fond (POKE base+6+n)
zxb_draw:
        ld a,(zxb_par+4)        ; tampon de fond
        call zxb_slot
        jr nc,.tampon
        ld hl,0
.tampon:
        ld (zxb_cur),hl
        ld a,(zxb_par)          ; n° de sprite
        ld hl,zxb_table
        cp (hl)
        ret nc
        inc hl
        ld e,a
        ld d,0
        ex de,hl
        add hl,hl
        add hl,hl
        add hl,hl               ; 8 × n°
        add hl,de               ; fiche du sprite
        push hl
        pop ix
        ld a,(zxb_par+3)        ; n° de frame
        cp (ix+4)
        ret nc
        ld l,(ix+0)
        ld h,(ix+1)             ; données de la frame 0
        or a
        jr z,.adresse
        ld e,(ix+2)
        ld d,(ix+3)             ; taille d'une frame
        ld b,a
.mul:   add hl,de
        djnz .mul
.adresse:
        ld a,(zxb_par+1)        ; x en points
        rrca
        rrca
        rrca
        and 0x1F
        ld e,a                  ; colonne
        add a,(ix+5)
        cp 33                   ; colonne + largeur <= 32
        ret nc
        ld a,(zxb_par+2)        ; y = ligne
        ld d,a
        add a,(ix+6)
        ret c
        cp 193                  ; ligne + hauteur <= 192
        ret nc
        ld b,(ix+6)
        ld c,(ix+5)
        push hl
        pop ix                  ; données de la frame
        ld hl,(zxb_cur)
        ld a,h
        or l
        call nz,zxb_save        ; fond sous le sprite -> tampon
        jp zx_draw_masked
zxb_erase:
        ld a,(zxb_par+4)
        call zxb_slot
        ret c
        ld a,(hl)
        or a
        ret z                   ; rien de sauvegardé
        ld (hl),0
        inc hl
        ld d,(hl)               ; ligne
        inc hl
        ld e,(hl)               ; colonne
        inc hl
        ld c,(hl)               ; largeur
        inc hl
        ld b,(hl)               ; hauteur
        inc hl
        ex de,hl                ; H = ligne, L = colonne, DE = tampon
        xor a                   ; tampon -> écran
        jp zxb_copy
; zxb_slot : A = n° de tampon -> HL = sa fiche ; retenue si n° >= nombre.
zxb_slot:
        ld hl,zxb_nslots
        cp (hl)
        ccf
        ret c
        ld hl,(zxb_slots)
        or a
        ret z
        ld de,(zxb_slotsize)
        ld b,a
.m:     add hl,de
        djnz .m
        or a
        ret
; zxb_save : HL = fiche, D = ligne, E = colonne, B = hauteur, C = largeur
;   (préservés) : sauve les lignes puis les attributs recouverts.
zxb_save:
        push bc
        push de
        ld (hl),1               ; fond sauvegardé
        inc hl
        ld (hl),d
        inc hl
        ld (hl),e
        inc hl
        ld (hl),c
        inc hl
        ld (hl),b
        inc hl
        ex de,hl                ; H = ligne, L = colonne, DE = tampon
        ld a,1                  ; écran -> tampon
        call zxb_copy
        pop de
        pop bc
        ret
; zxb_copy : H = ligne, L = colonne, B = hauteur, C = largeur, DE = tampon,
;   A = 1 (écran -> tampon) ou 0 (tampon -> écran) ; B lignes, puis
;   (B + 7) / 8 rangées d'attributs à partir de la rangée H / 8.
zxb_copy:
        ld (zxb_dir),a
        push bc
        push hl
.ligne: push bc
        push hl
        push de
        ld d,h
        ld e,l
        call zx_scr_addr        ; HL = adresse de la ligne
        pop de
        ld b,0
        call zxb_move
        pop hl
        inc h                   ; ligne suivante
        pop bc
        djnz .ligne
        pop hl
        pop bc
        ld a,b
        add a,7
        rrca
        rrca
        rrca
        and 0x1F
        ld b,a                  ; rangées d'attributs
        ld a,h
        rrca
        rrca
        rrca
        and 0x1F                ; rangée = ligne / 8
        push de
        ld e,l
        ld l,a
        ld h,0
        add hl,hl
        add hl,hl
        add hl,hl
        add hl,hl
        add hl,hl               ; 32 × rangée
        ld a,l
        or e
        ld l,a                  ; + colonne
        ld de,0x5800
        add hl,de
        pop de
.attr:  push bc
        push hl
        ld b,0
        call zxb_move
        pop hl
        ld a,l
        add a,32
        ld l,a
        jr nc,.suite
        inc h
.suite: pop bc
        djnz .attr
        ret
; zxb_move : HL = écran, DE = tampon, BC = longueur, sens dans zxb_dir.
zxb_move:
        ld a,(zxb_dir)
        or a
        jr z,.retour
        ldir                    ; écran -> tampon
        ret
.retour:
        ex de,hl
        ldir                    ; tampon -> écran
        ex de,hl
        ret
zxb_dir:
        db 0
zxb_cur:
        dw 0
zxb_slots:                      ; adresse des tampons (écrite à l'export)
        dw 0
zxb_slotsize:                   ; taille d'une fiche
        dw 0
zxb_nslots:                     ; nombre de tampons
        db 0
"#;

/// Octets du binaire assemblé en `ORG 0` (préambule et routines), sans la
/// table : sjasmplus 1.21, source [`ZXB_STUB`] + `ZX_DRAW_MASKED`.
pub const ZXB_CODE: [u8; 389] = [
    0xC3, 0x0B, 0x00, 0xC3, 0x75, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x3A, 0x0A, 0x00, 0xCD, 0x8F,
    0x00, 0x30, 0x03, 0x21, 0x00, 0x00, 0x22, 0x17, 0x01, 0x3A, 0x06, 0x00, 0x21, 0x85, 0x01, 0xBE,
    0xD0, 0x23, 0x5F, 0x16, 0x00, 0xEB, 0x29, 0x29, 0x29, 0x19, 0xE5, 0xDD, 0xE1, 0x3A, 0x09, 0x00,
    0xDD, 0xBE, 0x04, 0xD0, 0xDD, 0x6E, 0x00, 0xDD, 0x66, 0x01, 0xB7, 0x28, 0x0A, 0xDD, 0x5E, 0x02,
    0xDD, 0x56, 0x03, 0x47, 0x19, 0x10, 0xFD, 0x3A, 0x07, 0x00, 0x0F, 0x0F, 0x0F, 0xE6, 0x1F, 0x5F,
    0xDD, 0x86, 0x05, 0xFE, 0x21, 0xD0, 0x3A, 0x08, 0x00, 0x57, 0xDD, 0x86, 0x06, 0xD8, 0xFE, 0xC1,
    0xD0, 0xDD, 0x46, 0x06, 0xDD, 0x4E, 0x05, 0xE5, 0xDD, 0xE1, 0x2A, 0x17, 0x01, 0x7C, 0xB5, 0xC4,
    0xA4, 0x00, 0xC3, 0x1E, 0x01, 0x3A, 0x0A, 0x00, 0xCD, 0x8F, 0x00, 0xD8, 0x7E, 0xB7, 0xC8, 0x36,
    0x00, 0x23, 0x56, 0x23, 0x5E, 0x23, 0x4E, 0x23, 0x46, 0x23, 0xEB, 0xAF, 0xC3, 0xBA, 0x00, 0x21,
    0x1D, 0x01, 0xBE, 0x3F, 0xD8, 0x2A, 0x19, 0x01, 0xB7, 0xC8, 0xED, 0x5B, 0x1B, 0x01, 0x47, 0x19,
    0x10, 0xFD, 0xB7, 0xC9, 0xC5, 0xD5, 0x36, 0x01, 0x23, 0x72, 0x23, 0x73, 0x23, 0x71, 0x23, 0x70,
    0x23, 0xEB, 0x3E, 0x01, 0xCD, 0xBA, 0x00, 0xD1, 0xC1, 0xC9, 0x32, 0x16, 0x01, 0xC5, 0xE5, 0xC5,
    0xE5, 0xD5, 0x54, 0x5D, 0xCD, 0x6F, 0x01, 0xD1, 0x06, 0x00, 0xCD, 0x08, 0x01, 0xE1, 0x24, 0xC1,
    0x10, 0xED, 0xE1, 0xC1, 0x78, 0xC6, 0x07, 0x0F, 0x0F, 0x0F, 0xE6, 0x1F, 0x47, 0x7C, 0x0F, 0x0F,
    0x0F, 0xE6, 0x1F, 0xD5, 0x5D, 0x6F, 0x26, 0x00, 0x29, 0x29, 0x29, 0x29, 0x29, 0x7D, 0xB3, 0x6F,
    0x11, 0x00, 0x58, 0x19, 0xD1, 0xC5, 0xE5, 0x06, 0x00, 0xCD, 0x08, 0x01, 0xE1, 0x7D, 0xC6, 0x20,
    0x6F, 0x30, 0x01, 0x24, 0xC1, 0x10, 0xEE, 0xC9, 0x3A, 0x16, 0x01, 0xB7, 0x28, 0x03, 0xED, 0xB0,
    0xC9, 0xEB, 0xED, 0xB0, 0xEB, 0xC9, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xD5, 0xC5,
    0xC5, 0xD5, 0xCD, 0x6F, 0x01, 0x41, 0x7E, 0xDD, 0xA6, 0x00, 0xDD, 0xB6, 0x01, 0x77, 0xDD, 0x23,
    0xDD, 0x23, 0x2C, 0x10, 0xF1, 0xD1, 0xC1, 0x14, 0x10, 0xE6, 0xC1, 0xD1, 0x78, 0xC6, 0x07, 0x0F,
    0x0F, 0x0F, 0xE6, 0x1F, 0x47, 0x7A, 0x0F, 0x0F, 0x0F, 0xE6, 0x1F, 0x6F, 0x26, 0x00, 0x29, 0x29,
    0x29, 0x29, 0x29, 0x7D, 0xB3, 0x6F, 0x11, 0x00, 0x58, 0x19, 0xC5, 0xE5, 0x41, 0xDD, 0x7E, 0x00,
    0x77, 0xDD, 0x23, 0x23, 0x10, 0xF7, 0xE1, 0x11, 0x20, 0x00, 0x19, 0xC1, 0x10, 0xEC, 0xC9, 0x7A,
    0xE6, 0x07, 0xF6, 0x40, 0x67, 0x7A, 0x1F, 0x1F, 0x1F, 0xE6, 0x18, 0xB4, 0x67, 0x7A, 0x17, 0x17,
    0xE6, 0xE0, 0xB3, 0x6F, 0xC9,
];

/// Positions des opérandes absolus de [`ZXB_CODE`] (adresses de 16 bits,
/// petit-boutistes) auxquels ajouter l'adresse de base : sauts d'entrée,
/// lectures des paramètres, table, variables des tampons de fond, appels
/// internes (`zx_draw_masked`, `zx_scr_addr`, `zxb_slot`, `zxb_copy`…) ;
/// liste vérifiée par l'assemblage à deux adresses (`blob_matches_sjasmplus`).
pub const ZXB_RELOC: [usize; 26] = [
    1, 4, 12, 15, 23, 26, 29, 46, 72, 87, 107, 112, 115, 118, 121, 141, 144, 150, 156, 181, 187,
    197, 203, 250, 265, 291,
];

/// Décalage du bloc de paramètres dans le binaire.
pub const ZXB_PARAMS: u16 = 6;

/// Position, dans [`ZXB_CODE`], de l'en-tête des tampons de fond écrit à
/// l'export : adresse des tampons (mot), taille d'une fiche (mot), nombre
/// (octet). Fiche : indicateur, ligne, colonne, largeur, hauteur, puis les
/// lignes de l'écran et les attributs recouverts.
pub const ZXB_SLOTS_AT: usize = 281;

/// Début du programme BASIC sur un Spectrum 48K sans Interface 1 (`PROG`).
pub const PROG: u32 = 23755;

/// Limite haute du bloc : début des caractères définis (`UDG`, 65 368).
pub const UDG: u32 = 65368;

/// Données d'un sprite pour le binaire.
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Frames encodées (`zx-linear` masqué), toutes de même taille.
    pub frames: Vec<Vec<u8>>,
    /// Largeur en octets (colonnes).
    pub width_bytes: u8,
    /// Hauteur en lignes.
    pub height: u8,
}

/// Taille d'une fiche de tampon de fond : 5 octets d'en-tête, puis, pour
/// la plus grande largeur et la plus grande hauteur, les lignes et les
/// rangées d'attributs recouvertes.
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
    5 + w * (h + h.div_ceil(8) + 1)
}

/// Taille du binaire complet (code, table, frames, puis `slots` tampons).
pub fn blob_len(sprites: &[SpriteData], slots: u8) -> usize {
    ZXB_CODE.len()
        + 1
        + 8 * sprites.len()
        + sprites
            .iter()
            .map(|s| s.frames.iter().map(Vec::len).sum::<usize>())
            .sum::<usize>()
        + usize::from(slots) * slot_size(sprites)
}

/// Binaire complet relogé en `base`, avec `slots` tampons de fond mis à
/// zéro en fin de bloc.
///
/// # Erreurs
/// Plus de 255 sprites ou frames, frame de plus de 65 535 octets, bloc qui
/// dépasse 64 Kio.
pub fn blob(base: u16, sprites: &[SpriteData], slots: u8) -> Result<Vec<u8>, FormatError> {
    if sprites.len() > 255 || sprites.iter().any(|s| s.frames.len() > 255) {
        return Err(FormatError::Unsupported(
            "plus de 255 sprites ou de 255 frames par sprite".into(),
        ));
    }
    let len = blob_len(sprites, slots);
    if usize::from(base) + len > 0x1_0000 {
        return Err(FormatError::Unsupported(format!(
            "bloc de {len} octets en {base} : dépasse 64 Kio"
        )));
    }
    let mut out = ZXB_CODE.to_vec();
    for &at in &ZXB_RELOC {
        let v = u16::from_le_bytes([out[at], out[at + 1]]).wrapping_add(base);
        out[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }
    out.push(sprites.len() as u8);
    let mut data_at = usize::from(base) + ZXB_CODE.len() + 1 + 8 * sprites.len();
    for s in sprites {
        let frame_len = s.frames.first().map_or(0, Vec::len);
        let frame_len = u16::try_from(frame_len).map_err(|_| {
            FormatError::Unsupported(format!("frame de {frame_len} octets (65 535 au plus)"))
        })?;
        out.extend_from_slice(&(data_at as u16).to_le_bytes());
        out.extend_from_slice(&frame_len.to_le_bytes());
        out.extend([s.frames.len() as u8, s.width_bytes, s.height, 0]);
        data_at += usize::from(frame_len) * s.frames.len();
    }
    for s in sprites {
        for f in &s.frames {
            out.extend_from_slice(f);
        }
    }
    if slots > 0 {
        let size = slot_size(sprites);
        let at = (usize::from(base) + out.len()) as u16;
        out[ZXB_SLOTS_AT..ZXB_SLOTS_AT + 2].copy_from_slice(&at.to_le_bytes());
        out[ZXB_SLOTS_AT + 2..ZXB_SLOTS_AT + 4].copy_from_slice(&(size as u16).to_le_bytes());
        out[ZXB_SLOTS_AT + 4] = slots;
        out.resize(out.len() + usize::from(slots) * size, 0);
    }
    Ok(out)
}

/// Exemple d'animation.
#[derive(Debug, Clone)]
pub struct Example {
    /// Largeur du premier sprite en colonnes.
    pub width_bytes: u32,
    /// Hauteur du premier sprite.
    pub height: u32,
    /// Frames du premier sprite.
    pub frames: u32,
    /// Images par seconde.
    pub fps: f32,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Adresse de base imposée (sinon la plus haute sous les UDG).
    pub base: Option<u16>,
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas.
    pub step: u32,
    /// Forme des `DATA` imposée.
    pub data: Option<DataFormat>,
    /// Exemple.
    pub example: Option<Example>,
    /// Nombre de tampons de fond (0 : pas de sauvegarde).
    pub slots: u8,
    /// Sprites.
    pub sprites: &'a [SpriteData],
    /// Commentaire de tête (ASCII).
    pub title: &'a str,
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte du programme (fins de ligne `\n`).
    pub text: String,
    /// Programme tokenisé.
    pub tokens: Vec<u8>,
    /// Forme retenue.
    pub data: DataFormat,
    /// Taille tokenisée avec l'autre forme.
    pub other_len: usize,
    /// Adresse de base.
    pub base: u16,
    /// Taille du bloc réservé (tampons de fond compris).
    pub blob_len: usize,
    /// Adresse et taille d'une fiche des tampons de fond (si `slots` > 0).
    pub slots_at: Option<(u16, usize)>,
    /// Premier numéro de ligne du programme.
    pub first_line: u16,
    /// Premier numéro de ligne de l'exemple.
    pub example_line: Option<u32>,
}

/// Engendre le programme Sinclair BASIC.
///
/// # Erreurs
/// Bloc qui recouvrirait le programme ou dépasserait les UDG, numéros de
/// ligne au-delà de 9999.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let len = blob_len(p.sprites, p.slots) as u32;
    let base = match p.base {
        Some(b) => u32::from(b),
        None => {
            UDG.checked_sub(len).ok_or_else(|| {
                FormatError::Unsupported(format!(
                    "bloc de {len} octets : trop gros pour le Spectrum"
                ))
            })? & !0xFF
        }
    };
    let base16 = u16::try_from(base)
        .map_err(|_| FormatError::Unsupported(format!("adresse {base} hors mémoire")))?;
    let full = blob(base16, p.sprites, p.slots)?;
    // Tampons de fond (fin du bloc) non chargés : le programme remet leurs
    // indicateurs à 0.
    let size = slot_size(p.sprites);
    let loaded = full.len() - usize::from(p.slots) * size;
    let bytes = &full[..loaded];
    let slots_at = (p.slots > 0).then(|| ((u32::from(base16) + loaded as u32) as u16, size));
    let hex = text(p, base16, bytes, slots_at, DataFormat::Hex)?;
    let dec = text(p, base16, bytes, slots_at, DataFormat::Decimal)?;
    let hex_t = zx_tap::tokenize(&hex.0)?;
    let dec_t = zx_tap::tokenize(&dec.0)?;
    let chosen = p.data.unwrap_or(if hex_t.len() <= dec_t.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let ((text, example_line), tokens, other_len) = match chosen {
        DataFormat::Hex => (hex, hex_t, dec_t.len()),
        DataFormat::Decimal => (dec, dec_t, hex_t.len()),
    };
    // Programme, variables, pile de la machine et du calculateur : marge de
    // 2 Kio sous le bloc.
    let program_end = PROG + tokens.len() as u32 + 0x800;
    if base < program_end {
        return Err(FormatError::Unsupported(format!(
            "le bloc de {len} octets en {base} recouvrirait le programme BASIC ({} octets tokenisés) : réduire le nombre de frames ou de sprites, ou choisir --opt adresse=",
            tokens.len()
        )));
    }
    if base + len > UDG {
        return Err(FormatError::Unsupported(format!(
            "le bloc {base}–{} dépasse le début des UDG (65 368)",
            base + len - 1
        )));
    }
    Ok(Generated {
        text,
        tokens,
        data: chosen,
        other_len,
        base: base16,
        blob_len: len as usize,
        slots_at,
        first_line: p.start as u16,
        example_line,
    })
}

/// Texte du programme pour une forme de `DATA`.
fn text(
    p: &Params<'_>,
    base: u16,
    bytes: &[u8],
    slots_at: Option<(u16, usize)>,
    format: DataFormat,
) -> Result<(String, Option<u32>), FormatError> {
    let mut prog = Program::new(p.start, p.step);
    let par = u32::from(base) + u32::from(ZXB_PARAMS);
    prog.line(format!("REM {} (famille A, RANDOMIZE USR)", p.title));
    prog.line(format!(
        "REM Editeur de sprites retro : routine et donnees en {base} ({} octets)",
        bytes.len()
    ));
    prog.line(format!(
        "REM Afficher : POKE {par},sprite: POKE {},x: POKE {},y: POKE {},frame: RANDOMIZE USR {base}",
        par + 1,
        par + 2,
        par + 3
    ));
    if slots_at.is_some() {
        prog.line(format!(
            "REM Fond : POKE {},tampon avant RANDOMIZE USR {base} le sauve ; RANDOMIZE USR {} le restaure (255 : sans)",
            par + 4,
            u32::from(base) + 3
        ));
    }
    prog.line(format!("CLEAR {}", base - 1));
    let payloads = data_payloads(bytes, format);
    let restore_at = prog.line(String::new());
    let decode = match format {
        DataFormat::Hex => "FOR l=1 TO n: READ d$,c: LET s=0: FOR i=1 TO LEN d$ STEP 2: LET v=16*(CODE d$(i)-48-7*(d$(i)>\"9\"))+CODE d$(i+1)-48-7*(d$(i+1)>\"9\"): POKE a,v: LET a=a+1: LET s=s+v: NEXT i".to_owned(),
        DataFormat::Decimal => "FOR l=1 TO n: READ k: LET s=0: FOR i=1 TO k: READ v: POKE a,v: LET a=a+1: LET s=s+v: NEXT i: READ c".to_owned(),
    };
    prog.line(decode);
    let check_at = prog.line(String::new());
    prog.line("NEXT l");
    if let Some((at, size)) = slots_at {
        prog.line(format!(
            "FOR i=0 TO {}: POKE {at}+i*{size},0: NEXT i",
            p.slots - 1
        ));
    }
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let col = (32u32.saturating_sub(ex.width_bytes)) / 2;
        let rows = ex.height.div_ceil(8);
        let row = (24u32.saturating_sub(rows)) / 2;
        let erase: Vec<String> = (0..rows)
            .map(|r| {
                format!(
                    "AT {},{};\"{}\"",
                    row + r,
                    col,
                    " ".repeat(ex.width_bytes as usize)
                )
            })
            .collect();
        example_line = Some(prog.line("BORDER 7: PAPER 7: INK 0: CLS"));
        prog.line(format!("LET x={}: LET y={}", col * 8, row * 8));
        let pause = (50.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        let loop_at = prog.next_number();
        let erase = if slots_at.is_some() {
            // Tampon 0 : restaure ce que la frame précédente recouvrait.
            format!("POKE {},0: RANDOMIZE USR {}", par + 4, u32::from(base) + 3)
        } else {
            format!("PRINT {}", erase.join(";"))
        };
        prog.line(format!(
            "FOR f=0 TO {}: {erase}: POKE {par},0: POKE {},x: POKE {},y: POKE {},f: RANDOMIZE USR {base}: PAUSE {pause}: NEXT f",
            ex.frames.saturating_sub(1),
            par + 1,
            par + 2,
            par + 3
        ));
        prog.line(format!("GO TO {loop_at}"));
    }
    let data_first = prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    if prog.last_number().unwrap_or(0) > 9999 {
        return Err(FormatError::Unsupported(
            "numéros de ligne au-delà de 9999 : réduire --opt pas ou --opt ligne, ou le nombre de frames".into(),
        ));
    }
    let mut text = prog.text();
    text = text.replacen(
        &format!("{restore_at} \n"),
        &format!("{restore_at} LET a={base}: RESTORE {data_first}: READ n\n"),
        1,
    );
    text = text.replacen(
        &format!("{check_at} \n"),
        &format!(
            "{check_at} IF s<>c THEN PRINT \"Erreur DATA ligne \";{data_first}+l*{}: STOP\n",
            p.step
        ),
        1,
    );
    Ok((text, example_line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprite() -> SpriteData {
        SpriteData {
            frames: vec![vec![0x0F, 0xA0, 0x47], vec![0xF0, 0x05, 0x38]],
            width_bytes: 1,
            height: 1,
        }
    }

    #[test]
    fn blob_layout_and_program() {
        let s = [sprite()];
        let b = blob(60000, &s, 0).unwrap();
        let t = ZXB_CODE.len();
        assert_eq!(b.len(), t + 1 + 8 + 6);
        // JP zxb_draw relogé ; paramètres en base + 6 (fond à 255).
        assert_eq!(b[0], 0xC3);
        assert_eq!(&b[6..11], &[0, 0, 0, 0, 255]);
        assert_eq!(b[t], 1);
        assert_eq!(&b[t + 1..t + 3], &(60000u16 + t as u16 + 9).to_le_bytes());
        assert_eq!(&b[t + 3..t + 9], &[3, 0, 2, 1, 1, 0]);
        // Deux tampons : fiche de 5 + 1 × (1 + 1 + 1) octets.
        let b = blob(60000, &s, 2).unwrap();
        assert_eq!(slot_size(&s), 8);
        let at = 60000u16 + (t + 15) as u16;
        assert_eq!(
            &b[ZXB_SLOTS_AT..ZXB_SLOTS_AT + 5],
            &[at as u8, (at >> 8) as u8, 8, 0, 2]
        );
        assert_eq!(b.len(), t + 15 + 16);
        let g = program(&Params {
            base: None,
            start: 10,
            step: 10,
            data: None,
            example: Some(Example {
                width_bytes: 1,
                height: 1,
                frames: 2,
                fps: 10.0,
            }),
            slots: 1,
            sprites: &s,
            title: "test",
        })
        .unwrap();
        assert_eq!(g.data, DataFormat::Hex);
        assert!(g.text.contains(&format!(
            "POKE {},0: RANDOMIZE USR {}",
            g.base + 10,
            g.base + 3
        )));
        assert!(g.slots_at.is_some());
        assert!(g.tokens.len() < g.other_len);
        assert!(g.text.contains(&format!("CLEAR {}", g.base - 1)));
        assert!(g.text.contains(&format!("RANDOMIZE USR {}", g.base)));
        assert!(!g.text.contains("\n \n"));
        assert_eq!(g.tokens, zx_tap::tokenize(&g.text).unwrap());
    }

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
        let dir = std::env::temp_dir().join(format!("zxb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = format!(
            "        OUTPUT \"b.bin\"\n        ORG 0xE123\n{ZXB_STUB}{}\nzxb_table:\n",
            crate::asm::ZX_DRAW_MASKED
        );
        std::fs::write(dir.join("b.asm"), src).unwrap();
        let r = std::process::Command::new("sjasmplus")
            .args(["--nologo", "b.asm"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stdout));
        let assembled = std::fs::read(dir.join("b.bin")).unwrap();
        let ours = blob(0xE123, &[], 0).unwrap();
        assert_eq!(&ours[..ZXB_CODE.len()], &assembled[..]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
