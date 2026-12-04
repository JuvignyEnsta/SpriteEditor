//! Sinclair QL : programmes SuperBASIC — famille A (`CALL a+4,…`) et
//! famille B (procédure résidente `SPRITE n,x,y,f`).
//!
//! Le programme réserve de la mémoire par `a=RESPR(n)` (zone des
//! procédures résidentes, jamais rendue), y copie depuis des `DATA` à
//! somme de contrôle le bloc [`QLB_SOURCE`] (code 68008 **indépendant de
//! la position** : seuls des branchements et des adressages relatifs au
//! PC, d'où l'absence de relogement), la table des sprites et les frames
//! `ql-linear` masquées, puis :
//!
//! - famille A : `CALL a+4,sprite,x,y,frame` (`CALL` passe ses paramètres
//!   dans D1 à D4) ;
//! - famille B : `CALL a` relie la procédure `SPRITE` au SuperBASIC
//!   (vecteur `BP.INIT`, `$110`) ; `SPRITE sprite,x,y,frame` lit ensuite
//!   ses quatre entiers par `CA.GTINT` (`$112`).
//!
//! x est en points du mode (0–511 en MODE 4, 0–255 en MODE 8), arrondi au
//! mot de 8 ou 4 points ; y = ligne 0–255. Un sprite hors table ou qui
//! sortirait de l'écran n'est pas dessiné. Références : *QL Technical
//! Guide* (Sinclair, 1984 : `RESPR`, `CALL`, vecteurs `BP.INIT` et
//! `CA.GTINT`) ; vérification dans sQLux (`sprite-verify ql-basic`).

use super::{DataFormat, Program, data_payloads};
use crate::error::FormatError;
use sprite_i18n::{t, tr};

/// Source vasm (`vasmm68k_mot -m68008`) du bloc, à assembler avant
/// [`crate::asm::QL_DRAW_MASKED`], puis `even` et l'étiquette `qlb_table`.
pub const QLB_SOURCE: &str = r#"; qlb : sprites du Sinclair QL depuis le SuperBASIC (code indépendant de
;   la position, chargé à l'adresse rendue par RESPR), avec sauvegarde du
;   fond. CPU 68008, vasmm68k_mot -m68008 (syntaxe Motorola).
;   +0  : CALL a                  installe SPRITE et EFFACE (BP.INIT, $110)
;   +4  : CALL a+4,n,x,y,f        affiche (paramètres dans D1-D4)
;   +8  : CALL a+8,b,n,x,y,f      sauve le fond dans le tampon b, affiche
;   +12 : CALL a+12,b             restaure le fond du tampon b
;   SPRITE n,x,y,f ou SPRITE b,n,x,y,f ; EFFACE b   (CA.GTINT, $112)
;   n = sprite, x en points du mode, y = ligne 0-255, f = frame ; un sprite
;   hors table ou qui sortirait de l'écran n'est pas dessiné.
;   Table (qlb_table) : nombre de sprites (mot), décalage x → mot (mot),
;   tampons (long, depuis qlb_table), taille d'une fiche (mot), nombre de
;   tampons (mot), puis 12 octets par sprite : données (long, depuis
;   qlb_table), taille d'une frame (mot), frames (mot), largeur en mots,
;   hauteur. Fiche d'un tampon : indicateur (mot), adresse écran (long),
;   largeur (mot), hauteur (mot), puis les mots de l'écran.
qlb_base:
        bra.w   qlb_init
        bra.w   qlb_call
        bra.w   qlb_callsave
        bra.w   qlb_callerase
qlb_init:
        lea     qlb_procs(pc),a1
        movea.w $110,a2         ; BP.INIT
        jsr     (a2)
        moveq   #0,d0
        rts
qlb_procs:
        dc.w    2               ; procédures
        dc.w    qlb_proc-*
        dc.b    6,'SPRITE'
        even
        dc.w    qlb_proce-*
        dc.b    6,'EFFACE'
        even
        dc.w    0               ; fin des procédures
        dc.w    0               ; fonctions
        dc.w    0               ; fin des fonctions
qlb_proc:
        movea.w $112,a2         ; CA.GTINT : D3.W = nombre, entiers en (A6,A1.L)
        jsr     (a2)
        tst.l   d0
        bne.s   .fin
        moveq   #-1,d5          ; sans sauvegarde
        cmpi.w  #4,d3
        beq.s   .lire
        cmpi.w  #5,d3
        bne.s   .param
        move.w  0(a6,a1.l),d5   ; tampon de fond en tête
        addq.l  #2,a1
.lire:  move.w  0(a6,a1.l),d1
        move.w  2(a6,a1.l),d2
        move.w  6(a6,a1.l),d4
        move.w  4(a6,a1.l),d3
        bsr     qlb_show
        moveq   #0,d0
.fin:   rts
.param: moveq   #-15,d0         ; ERR.BP : mauvais paramètre
        rts
qlb_proce:
        movea.w $112,a2
        jsr     (a2)
        tst.l   d0
        bne.s   .fin
        cmpi.w  #1,d3
        bne.s   .param
        move.w  0(a6,a1.l),d5
        bsr     qlb_restore
        moveq   #0,d0
.fin:   rts
.param: moveq   #-15,d0
        rts
qlb_call:
        moveq   #-1,d5
        bsr     qlb_show
        moveq   #0,d0
        rts
qlb_callsave:                   ; D1 = tampon, D2-D5 = n, x, y, f
        move.l  d5,d0
        move.l  d1,d5
        move.l  d2,d1
        move.l  d3,d2
        move.l  d4,d3
        move.l  d0,d4
        bsr     qlb_show
        moveq   #0,d0
        rts
qlb_callerase:
        move.l  d1,d5
        bsr     qlb_restore
        moveq   #0,d0
        rts
; qlb_slot : D5.W = n° de tampon -> A3 = sa fiche, ou 0 si n° >= nombre.
qlb_slot:
        lea     qlb_table(pc),a0
        suba.l  a3,a3
        cmp.w   10(a0),d5
        bcc.s   .fin
        movea.l a0,a3
        adda.l  4(a0),a3
        move.w  8(a0),d0
        mulu.w  d5,d0
        adda.l  d0,a3
.fin:   rts
; qlb_show : D1.W = sprite, D2.W = x, D3.W = y, D4.W = frame, D5.W =
;   tampon (-1 : sans sauvegarde) ; registres préservés.
qlb_show:
        movem.l d0-d7/a0-a4,-(sp)
        bsr.s   qlb_slot
        movea.l a3,a4           ; fiche du tampon ou 0
        lea     qlb_table(pc),a0
        cmp.w   (a0),d1
        bcc.s   .hors
        mulu.w  #12,d1
        lea     12(a0,d1.l),a3  ; fiche du sprite
        cmp.w   6(a3),d4
        bcc.s   .hors
        movea.l a0,a2
        adda.l  (a3),a2         ; frame 0
        move.w  4(a3),d0
        mulu.w  d4,d0
        adda.l  d0,a2           ; frame demandée
        move.w  2(a0),d0
        lsr.w   d0,d2           ; colonne de mot
        move.w  8(a3),d6        ; largeur en mots
        move.w  d2,d0
        add.w   d6,d0
        cmpi.w  #64,d0
        bhi.s   .hors
        cmpi.w  #256,d3
        bcc.s   .hors
        move.w  10(a3),d7       ; hauteur
        move.w  d3,d0
        add.w   d7,d0
        cmpi.w  #256,d0
        bhi.s   .hors
        move.w  d3,d0
        move.w  d2,d1
        bsr     ql_scr_addr
        move.l  a4,d0
        beq.s   .dessin
        bsr.s   qlb_save        ; fond sous le sprite -> tampon
.dessin:
        movea.l a2,a0
        move.w  d6,d2
        move.w  d7,d3
        bsr     ql_draw_masked
.hors:  movem.l (sp)+,d0-d7/a0-a4
        rts
; qlb_save : A4 = fiche, A1 = écran, D6.W = largeur (mots), D7.W = hauteur.
qlb_save:
        movem.l d1-d2/a1/a3-a4,-(sp)
        move.w  #1,(a4)+        ; fond sauvegardé
        move.l  a1,(a4)+
        move.w  d6,(a4)+
        move.w  d7,(a4)+
        move.w  d7,d1
        subq.w  #1,d1
.ligne: movea.l a1,a3
        move.w  d6,d2
        subq.w  #1,d2
.mot:   move.w  (a3)+,(a4)+
        dbf     d2,.mot
        lea     128(a1),a1      ; ligne suivante
        dbf     d1,.ligne
        movem.l (sp)+,d1-d2/a1/a3-a4
        rts
; qlb_restore : D5.W = tampon ; remet les mots sauvegardés et libère.
qlb_restore:
        movem.l d0-d2/a0-a4,-(sp)
        bsr     qlb_slot
        move.l  a3,d0
        beq.s   .fin
        tst.w   (a3)
        beq.s   .fin            ; rien de sauvegardé
        clr.w   (a3)+
        movea.l (a3)+,a1
        move.w  (a3)+,d0        ; largeur
        move.w  (a3)+,d1        ; hauteur
        subq.w  #1,d1
.ligne: movea.l a1,a4
        move.w  d0,d2
        subq.w  #1,d2
.mot:   move.w  (a3)+,(a4)+
        dbf     d2,.mot
        lea     128(a1),a1
        dbf     d1,.ligne
.fin:   movem.l (sp)+,d0-d2/a0-a4
        rts
"#;

/// Octets de [`QLB_SOURCE`] et de `QL_DRAW_MASKED` assemblés
/// (vasmm68k_mot -m68008 -Fbin), sans la table : identiques à toute
/// adresse.
pub const QLB_CODE: [u8; 490] = [
    0x60, 0x00, 0x00, 0x0E, 0x60, 0x00, 0x00, 0x8C, 0x60, 0x00, 0x00, 0x90, 0x60, 0x00, 0x00, 0x9E,
    0x43, 0xFA, 0x00, 0x0C, 0x34, 0x78, 0x01, 0x10, 0x4E, 0x92, 0x70, 0x00, 0x4E, 0x75, 0x00, 0x02,
    0x00, 0x1A, 0x06, 0x53, 0x50, 0x52, 0x49, 0x54, 0x45, 0x00, 0x00, 0x48, 0x06, 0x45, 0x46, 0x46,
    0x41, 0x43, 0x45, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x34, 0x78, 0x01, 0x12, 0x4E, 0x92,
    0x4A, 0x80, 0x66, 0x28, 0x7A, 0xFF, 0x0C, 0x43, 0x00, 0x04, 0x67, 0x0C, 0x0C, 0x43, 0x00, 0x05,
    0x66, 0x1C, 0x3A, 0x36, 0x98, 0x00, 0x54, 0x89, 0x32, 0x36, 0x98, 0x00, 0x34, 0x36, 0x98, 0x02,
    0x38, 0x36, 0x98, 0x06, 0x36, 0x36, 0x98, 0x04, 0x61, 0x68, 0x70, 0x00, 0x4E, 0x75, 0x70, 0xF1,
    0x4E, 0x75, 0x34, 0x78, 0x01, 0x12, 0x4E, 0x92, 0x4A, 0x80, 0x66, 0x10, 0x0C, 0x43, 0x00, 0x01,
    0x66, 0x0C, 0x3A, 0x36, 0x98, 0x00, 0x61, 0x00, 0x00, 0xE4, 0x70, 0x00, 0x4E, 0x75, 0x70, 0xF1,
    0x4E, 0x75, 0x7A, 0xFF, 0x61, 0x3C, 0x70, 0x00, 0x4E, 0x75, 0x20, 0x05, 0x2A, 0x01, 0x22, 0x02,
    0x24, 0x03, 0x26, 0x04, 0x28, 0x00, 0x61, 0x2A, 0x70, 0x00, 0x4E, 0x75, 0x2A, 0x01, 0x61, 0x00,
    0x00, 0xBC, 0x70, 0x00, 0x4E, 0x75, 0x41, 0xFA, 0x01, 0x32, 0x97, 0xCB, 0xBA, 0x68, 0x00, 0x0A,
    0x64, 0x0E, 0x26, 0x48, 0xD7, 0xE8, 0x00, 0x04, 0x30, 0x28, 0x00, 0x08, 0xC0, 0xC5, 0xD7, 0xC0,
    0x4E, 0x75, 0x48, 0xE7, 0xFF, 0xF8, 0x61, 0xDE, 0x28, 0x4B, 0x41, 0xFA, 0x01, 0x0E, 0xB2, 0x50,
    0x64, 0x58, 0xC2, 0xFC, 0x00, 0x0C, 0x47, 0xF0, 0x18, 0x0C, 0xB8, 0x6B, 0x00, 0x06, 0x64, 0x4A,
    0x24, 0x48, 0xD5, 0xD3, 0x30, 0x2B, 0x00, 0x04, 0xC0, 0xC4, 0xD5, 0xC0, 0x30, 0x28, 0x00, 0x02,
    0xE0, 0x6A, 0x3C, 0x2B, 0x00, 0x08, 0x30, 0x02, 0xD0, 0x46, 0x0C, 0x40, 0x00, 0x40, 0x62, 0x2A,
    0x0C, 0x43, 0x01, 0x00, 0x64, 0x24, 0x3E, 0x2B, 0x00, 0x0A, 0x30, 0x03, 0xD0, 0x47, 0x0C, 0x40,
    0x01, 0x00, 0x62, 0x16, 0x30, 0x03, 0x32, 0x02, 0x61, 0x00, 0x00, 0x9C, 0x20, 0x0C, 0x67, 0x02,
    0x61, 0x0E, 0x20, 0x4A, 0x34, 0x06, 0x36, 0x07, 0x61, 0x66, 0x4C, 0xDF, 0x1F, 0xFF, 0x4E, 0x75,
    0x48, 0xE7, 0x60, 0x58, 0x38, 0xFC, 0x00, 0x01, 0x28, 0xC9, 0x38, 0xC6, 0x38, 0xC7, 0x32, 0x07,
    0x53, 0x41, 0x26, 0x49, 0x34, 0x06, 0x53, 0x42, 0x38, 0xDB, 0x51, 0xCA, 0xFF, 0xFC, 0x43, 0xE9,
    0x00, 0x80, 0x51, 0xC9, 0xFF, 0xEE, 0x4C, 0xDF, 0x1A, 0x06, 0x4E, 0x75, 0x48, 0xE7, 0xE0, 0xF8,
    0x61, 0x00, 0xFF, 0x44, 0x20, 0x0B, 0x67, 0x22, 0x4A, 0x53, 0x67, 0x1E, 0x42, 0x5B, 0x22, 0x5B,
    0x30, 0x1B, 0x32, 0x1B, 0x53, 0x41, 0x28, 0x49, 0x34, 0x00, 0x53, 0x42, 0x38, 0xDB, 0x51, 0xCA,
    0xFF, 0xFC, 0x43, 0xE9, 0x00, 0x80, 0x51, 0xC9, 0xFF, 0xEE, 0x4C, 0xDF, 0x1F, 0x07, 0x4E, 0x75,
    0x48, 0xE7, 0x98, 0xE0, 0x53, 0x43, 0x24, 0x49, 0x38, 0x02, 0x53, 0x44, 0x30, 0x11, 0xC0, 0x58,
    0x80, 0x58, 0x32, 0xC0, 0x51, 0xCC, 0xFF, 0xF6, 0x43, 0xEA, 0x00, 0x80, 0x51, 0xCB, 0xFF, 0xE8,
    0x4C, 0xDF, 0x07, 0x19, 0x4E, 0x75, 0x48, 0xE7, 0xC0, 0x00, 0xC0, 0xBC, 0x00, 0x00, 0x00, 0xFF,
    0xEF, 0x88, 0xC2, 0xBC, 0x00, 0x00, 0x00, 0x3F, 0xD2, 0x81, 0xD0, 0x81, 0x43, 0xF9, 0x00, 0x02,
    0x00, 0x00, 0xD3, 0xC0, 0x4C, 0xDF, 0x00, 0x03, 0x4E, 0x75,
];

/// Famille du programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// `CALL a+4,sprite,x,y,frame` ; fond : `CALL a+8,tampon,sprite,x,y,frame`
    /// et `CALL a+12,tampon`.
    Call,
    /// Procédures résidentes `SPRITE [tampon,]sprite,x,y,frame` et
    /// `EFFACE tampon`.
    Procedure,
}

/// Sprite exporté.
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Frames `ql-linear` masquées (mot de masque, mot de données…).
    pub frames: Vec<Vec<u8>>,
    /// Largeur en mots (1–64).
    pub words: u16,
    /// Hauteur en lignes (1–256).
    pub height: u16,
}

/// Bloc complet : code, table, frames (gros-boutiste, comme le 68008),
/// puis `slots` tampons de fond mis à zéro (non chargés par les `DATA`).
///
/// # Erreurs
/// Plus de 65 535 sprites ou frames, frame de plus de 65 535 octets.
pub fn blob(mode8: bool, sprites: &[SpriteData], slots: u8) -> Result<Vec<u8>, FormatError> {
    let too_many = |n: usize| u16::try_from(n).is_err();
    if too_many(sprites.len()) || sprites.iter().any(|s| too_many(s.frames.len())) {
        return Err(FormatError::Unsupported(tr!(
            "trop de sprites ou de frames"
        )));
    }
    let mut out = QLB_CODE.to_vec();
    let shift: u16 = if mode8 { 2 } else { 3 };
    out.extend((sprites.len() as u16).to_be_bytes());
    out.extend(shift.to_be_bytes());
    // Tampons de fond : déplacement (rempli plus bas), taille, nombre.
    let size = slot_size(sprites);
    let header = out.len();
    out.extend([0u8; 4]);
    out.extend((size as u16).to_be_bytes());
    out.extend(u16::from(slots).to_be_bytes());
    let mut data_at = 12 + 12 * sprites.len();
    for s in sprites {
        let frame_len = s.frames.first().map_or(0, Vec::len);
        let len16 = u16::try_from(frame_len).map_err(|_| {
            FormatError::Unsupported(tr!("frame de {frame_len} octets (65 535 au plus)"))
        })?;
        out.extend((data_at as u32).to_be_bytes());
        out.extend(len16.to_be_bytes());
        out.extend((s.frames.len() as u16).to_be_bytes());
        out.extend(s.words.to_be_bytes());
        out.extend(s.height.to_be_bytes());
        data_at += frame_len * s.frames.len();
    }
    for s in sprites {
        for f in &s.frames {
            out.extend_from_slice(f);
        }
    }
    let at = (out.len() - QLB_CODE.len()) as u32;
    out[header..header + 4].copy_from_slice(&at.to_be_bytes());
    out.resize(out.len() + usize::from(slots) * size, 0);
    Ok(out)
}

/// Taille d'une fiche de tampon de fond : 10 octets d'en-tête et les mots
/// de la plus grande largeur par la plus grande hauteur.
pub fn slot_size(sprites: &[SpriteData]) -> usize {
    let w = sprites
        .iter()
        .map(|s| usize::from(s.words))
        .max()
        .unwrap_or(0);
    let h = sprites
        .iter()
        .map(|s| usize::from(s.height))
        .max()
        .unwrap_or(0);
    10 + 2 * w * h
}

/// Exemple : premier sprite animé au centre.
#[derive(Debug, Clone)]
pub struct Example {
    /// Largeur en points du mode.
    pub width: u32,
    /// Hauteur.
    pub height: u32,
    /// Frames du premier sprite.
    pub frames: u32,
    /// Images par seconde.
    pub fps: f32,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Famille.
    pub family: Family,
    /// MODE 8 (sinon MODE 4).
    pub mode8: bool,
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
    /// Texte SuperBASIC (fins de ligne `\n`, comme le QL).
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

/// Taille maximale du programme et du bloc réunis : un QL de base a
/// 128 Kio, dont 32 Kio d'écran et les zones du système ; on garde de la
/// place pour le SuperBASIC tokenisé et ses variables.
pub const MEMORY_MAX: usize = 60_000;

/// Engendre le programme.
///
/// # Erreurs
/// Sprite hors de l'écran (plus de 64 mots ou de 256 lignes), bloc trop
/// gros, programme et bloc au-delà de [`MEMORY_MAX`], numéros de ligne
/// au-delà de 32 767.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    for s in p.sprites {
        if s.words == 0 || s.words > 64 || s.height == 0 || s.height > 256 {
            return Err(FormatError::Unsupported(tr!(
                "sprite de {} mots × {} lignes : l'écran en a 64 × 256",
                s.words,
                s.height
            )));
        }
    }
    let full = blob(p.mode8, p.sprites, p.slots)?;
    // Tampons de fond (fin du bloc) non chargés : le programme remet leurs
    // indicateurs à 0 (la mémoire de RESPR n'est pas effacée).
    let size = slot_size(p.sprites);
    let loaded = full.len() - usize::from(p.slots) * size;
    let bytes = &full[..loaded];
    let slots_at = (p.slots > 0).then_some((loaded, size));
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
    if text.len() + full.len() > MEMORY_MAX {
        return Err(FormatError::Unsupported(tr!(
            "programme ({} octets) et bloc ({} octets) dépassent la mémoire d'un QL de base (environ {MEMORY_MAX} octets) : réduire le nombre de frames (--opt frames=), de sprites ou de tampons (--opt fonds=)",
            text.len(),
            full.len()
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
        Family::Call => t("famille A, CALL"),
        Family::Procedure => t("famille B, procedure SPRITE"),
    };
    prog.line(format!("REMark {} ({family})", p.title));
    prog.line(tr!(
        "REMark Bloc de {full_len} octets en a (RESPR) ; x en points du MODE {}, y = ligne",
        if p.mode8 { 8 } else { 4 }
    ));
    match p.family {
        Family::Call => prog.line(t("REMark Afficher : CALL a+4,sprite,x,y,frame")),
        Family::Procedure => prog.line(t("REMark Afficher : SPRITE sprite,x,y,frame")),
    };
    if slots_at.is_some() {
        match p.family {
            Family::Call => prog.line(
                t("REMark Fond : CALL a+8,tampon,sprite,x,y,frame le sauve ; CALL a+12,tampon le restaure"),
            ),
            Family::Procedure => prog.line(
                t("REMark Fond : SPRITE tampon,sprite,x,y,frame le sauve ; EFFACE tampon le restaure"),
            ),
        };
    }
    prog.line(format!("MODE {}", if p.mode8 { 8 } else { 4 }));
    prog.line(format!("a=RESPR({full_len})"));
    let payloads = data_payloads(bytes, format);
    let restore_at = prog.line(String::new());
    prog.line("FOR l=1 TO n");
    match format {
        DataFormat::Hex => {
            prog.line("  READ d$,c:s=0");
            prog.line("  FOR i=1 TO LEN(d$) STEP 2");
            prog.line(
                "    v=16*(CODE(d$(i))-48-7*(d$(i)>\"9\"))+CODE(d$(i+1))-48-7*(d$(i+1)>\"9\")",
            );
            prog.line("    POKE p,v:p=p+1:s=s+v");
            prog.line("  END FOR i");
        }
        DataFormat::Decimal => {
            prog.line("  READ k:s=0");
            prog.line("  FOR i=1 TO k");
            prog.line("    READ v:POKE p,v:p=p+1:s=s+v");
            prog.line("  END FOR i");
            prog.line("  READ c");
        }
    }
    let check_at = prog.line(String::new());
    prog.line("END FOR l");
    if p.family == Family::Procedure {
        prog.line(format!("CALL a:REMark {}", t("installe SPRITE et EFFACE")));
    }
    if let Some((at, size)) = slots_at {
        prog.line(format!(
            "FOR i=0 TO {}:POKE_W a+{at}+i*{size},0",
            p.slots - 1
        ));
    }
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let screen_w = if p.mode8 { 256 } else { 512 };
        let unit = if p.mode8 { 4 } else { 8 };
        let x = (screen_w - ex.width.min(screen_w)) / 2 / unit * unit;
        let y = (256 - ex.height.min(256)) / 2;
        // Les fenêtres se décrivent en points du MODE 4 (512 de large).
        let k = if p.mode8 { 2 } else { 1 };
        let delay = (50.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        example_line = Some(prog.line("WINDOW #1,512,256,0,0:PAPER #1,0:CLS #1"));
        prog.line("REPeat anime");
        prog.line(format!("  FOR f=0 TO {}", ex.frames.saturating_sub(1)));
        if slots_at.is_some() {
            // Tampon 0 : restaure ce que la frame précédente recouvrait.
            match p.family {
                Family::Call => {
                    prog.line("    CALL a+12,0");
                    prog.line(format!("    CALL a+8,0,0,{x},{y},f"));
                }
                Family::Procedure => {
                    prog.line("    EFFACE 0");
                    prog.line(format!("    SPRITE 0,0,{x},{y},f"));
                }
            }
        } else {
            prog.line(format!(
                "    BLOCK #1,{},{},{},{y},0",
                ex.width * k,
                ex.height,
                x * k
            ));
            match p.family {
                Family::Call => prog.line(format!("    CALL a+4,0,{x},{y},f")),
                Family::Procedure => prog.line(format!("    SPRITE 0,{x},{y},f")),
            };
        }
        prog.line(format!("    PAUSE {delay}"));
        prog.line("  END FOR f");
        prog.line("END REPeat anime");
    }
    let data_first = prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    if prog.last_number().unwrap_or(0) > 32767 {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de 32 767 : réduire --opt pas ou --opt ligne"
        )));
    }
    let mut text = prog.text();
    text = text.replacen(
        &format!("{restore_at} \n"),
        &format!("{restore_at} RESTORE {data_first}:READ n:p=a\n"),
        1,
    );
    text = text.replacen(
        &format!("{check_at} \n"),
        &format!(
            "{check_at}   IF s<>c THEN PRINT \"{} \";{data_first}+l*{}:STOP\n",
            super::basic_ascii(t("Erreur ligne DATA")),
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
            frames: vec![vec![0xFF, 0x00, 0x00, 0x12], vec![0x00, 0xFF, 0x34, 0x00]],
            words: 1,
            height: 1,
        }]
    }

    #[test]
    fn blob_layout() {
        let b = blob(false, &sprites(), 0).unwrap();
        let t = QLB_CODE.len();
        // En-tête : 1 sprite, décalage 3 (8 points par mot en MODE 4),
        // tampons à 32 octets de la table, fiches de 10 + 2 octets, 0 tampon.
        assert_eq!(&b[t..t + 12], &[0, 1, 0, 3, 0, 0, 0, 32, 0, 12, 0, 0]);
        // Fiche du sprite : données à 24 octets de la table, 4 octets par
        // frame, 2 frames, 1 mot, 1 ligne.
        assert_eq!(&b[t + 12..t + 24], &[0, 0, 0, 24, 0, 4, 0, 2, 0, 1, 0, 1]);
        assert_eq!(&b[t + 24..], &[0xFF, 0, 0, 0x12, 0, 0xFF, 0x34, 0]);
        assert_eq!(blob(true, &sprites(), 0).unwrap()[t + 3], 2);
        // Deux tampons de 12 octets à la suite, à zéro.
        let b = blob(false, &sprites(), 2).unwrap();
        assert_eq!(&b[t + 10..t + 12], &[0, 2]);
        assert_eq!(b.len(), t + 32 + 24);
        assert!(b[t + 32..].iter().all(|&v| v == 0));
    }

    #[test]
    fn programs() {
        let s = sprites();
        let mut p = Params {
            family: Family::Call,
            mode8: false,
            start: 10,
            step: 10,
            data: None,
            example: Some(Example {
                width: 8,
                height: 1,
                frames: 2,
                fps: 10.0,
            }),
            slots: 0,
            sprites: &s,
            title: "essai",
        };
        let g = program(&p).unwrap();
        assert_eq!(g.data, DataFormat::Hex);
        assert!(
            g.text
                .contains(&format!("a=RESPR({})", QLB_CODE.len() + 32))
        );
        assert!(g.text.contains("RESTORE "));
        assert!(g.text.contains("CALL a+4,0,248,127,f"));
        assert!(g.text.contains("BLOCK #1,8,1,248,127,0"));
        assert!(!g.text.contains("CALL a:"));
        p.family = Family::Procedure;
        p.mode8 = true;
        p.data = Some(DataFormat::Decimal);
        let g = program(&p).unwrap();
        assert!(g.text.contains("MODE 8"));
        assert!(g.text.contains("CALL a:REMark installe SPRITE et EFFACE"));
        assert!(g.text.contains("SPRITE 0,124,127,f"));
        // MODE 8 : fenêtre en points du MODE 4 (×2).
        assert!(g.text.contains("BLOCK #1,16,1,248,127,0"));
        assert!(g.text.contains("READ k:s=0"));
        // Avec un tampon : EFFACE puis SPRITE à cinq paramètres.
        p.slots = 1;
        let g = program(&p).unwrap();
        assert!(g.text.contains("    EFFACE 0\n"));
        assert!(g.text.contains("SPRITE 0,0,124,127,f"));
        assert!(
            g.text
                .contains(&format!("POKE_W a+{}+i*12,0", QLB_CODE.len() + 32))
        );
        p.family = Family::Call;
        let g = program(&p).unwrap();
        assert!(g.text.contains("CALL a+12,0") && g.text.contains("CALL a+8,0,0,124,127,f"));
        p.start = 32760;
        assert!(program(&p).is_err());
        // Mémoire : 2 frames de 64 mots × 64 lignes (16 Kio chacune).
        let big = vec![SpriteData {
            frames: vec![vec![0; 64 * 64 * 4]; 2],
            words: 64,
            height: 64,
        }];
        p.start = 10;
        p.sprites = &big;
        let err = program(&p).unwrap_err().to_string();
        assert!(err.contains("mémoire"), "{err}");
    }

    /// Le bloc correspond à vasm (variable `VASM`, `PATH` ou
    /// `~/Logiciels/vbcc/bin/vasmm68k_mot`).
    #[test]
    fn code_matches_vasm() {
        let vasm = std::env::var_os("VASM")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::process::Command::new("vasmm68k_mot")
                    .arg("-v")
                    .output()
                    .ok()
                    .map(|_| "vasmm68k_mot".into())
            })
            .or_else(|| {
                std::env::var("HOME")
                    .map(|h| std::path::Path::new(&h).join("Logiciels/vbcc/bin/vasmm68k_mot"))
                    .ok()
                    .filter(|p| p.exists())
            });
        let Some(vasm) = vasm else {
            eprintln!("vasmm68k_mot absent : bloc non comparé");
            return;
        };
        let dir = std::env::temp_dir().join(format!("qlb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("b.s"),
            format!(
                "{QLB_SOURCE}{}        even\nqlb_table:\n",
                crate::asm::QL_DRAW_MASKED
            ),
        )
        .unwrap();
        let r = std::process::Command::new(vasm)
            .args(["-quiet", "-m68008", "-Fbin", "-o", "b.bin", "b.s"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        assert_eq!(std::fs::read(dir.join("b.bin")).unwrap(), QLB_CODE.to_vec());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
