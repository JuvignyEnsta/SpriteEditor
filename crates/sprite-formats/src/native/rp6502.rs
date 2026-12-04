//! Picocomputer 6502 (RP6502) : images des sprites des modes 4 et 5 du
//! VGA en XRAM, palettes, et fichier ROM `.rp6502`.
//!
//! Référence : `[rp6502-vga]` et `[rp6502-asm]` dans
//! `docs/hardware/verification.md` (documentation officielle v0.44 :
//! `vga.html`, `sdk.html` ; micrologiciel `src/core/vga/mode/mode5.c`).
//!
//! - **Mode 5** : `bpp` bits par pixel (1, 2, 4, 8), **pixel de gauche dans
//!   les bits de poids fort** de l'octet, chaque ligne commençant sur un
//!   nouvel octet (`(largeur × bpp + 7) / 8` octets par ligne), lignes de
//!   haut en bas. Un pixel transparent de l'éditeur (index 0) vaut 0.
//! - **Palette** du mode 5 : `2^bpp` mots de 16 bits, petit-boutistes
//!   (rouge bits 0–4, alpha bit 5, vert 6–10, bleu 11–15) ; l'entrée 0 est
//!   écrite **sans** alpha (transparente), les autres avec (convention de
//!   l'éditeur) ; les entrées absentes de la palette du projet valent 0.
//! - **Mode 4** : un mot de 16 bits par pixel, petit-boutiste, lignes de
//!   haut en bas ; bit d'alpha = pixel opaque (masque de l'éditeur).
//! - **ROM** : ligne `#!RP6502`, puis le groupe des blocs mémoire
//!   (`#>len crc`, puis par bloc `addr len crc` et les octets), lignes
//!   terminées par `\r\n`, CRC-32 de zlib ; blocs d'au plus 1 024 octets,
//!   sans franchir une frontière de 64 Ko ; XRAM en `$10000–$1FFFF`.

use crate::error::FormatError;
use sprite_core::{Frame, HwColor, Point, Rgba8, Transparency};
use sprite_hardware::model::{expand_level, reduce_level};
use sprite_hardware::profiles::rp6502::vga_color;
use sprite_i18n::tr;

/// Octets par ligne d'une image de `width` pixels à `bpp` bits par pixel.
pub fn bytes_per_line(width: u32, bpp: u32) -> usize {
    (width * bpp).div_ceil(8) as usize
}

/// Encode une frame du mode 5 (`bpp` = 1, 2, 4 ou 8).
///
/// # Erreurs
/// Profondeur hors de 1/2/4/8, index supérieur à `2^bpp − 1`.
pub fn encode_indexed(frame: &Frame, bpp: u32, t: Transparency) -> Result<Vec<u8>, FormatError> {
    if !matches!(bpp, 1 | 2 | 4 | 8) {
        return Err(FormatError::Unsupported(tr!(
            "{bpp} bits par pixel (1, 2, 4 ou 8)"
        )));
    }
    let size = frame.size();
    let max = (1u32 << bpp) - 1;
    let bpl = bytes_per_line(size.width, bpp);
    let mut out = vec![0u8; bpl * size.height as usize];
    for y in 0..size.height {
        for x in 0..size.width {
            let p = Point::new(x as i32, y as i32);
            let v = if frame.is_opaque(p, t) {
                frame.pixels.get(p).unwrap_or(0)
            } else {
                0
            };
            if v > max {
                return Err(FormatError::NotCompliant {
                    count: 1,
                    first: tr!("point ({x}, {y}) : index {v} > {max}"),
                });
            }
            // Pixel de gauche dans les bits de poids fort.
            let bit = x * bpp;
            let shift = 8 - bpp - bit % 8;
            out[y as usize * bpl + (bit / 8) as usize] |= (v << shift) as u8;
        }
    }
    Ok(out)
}

/// Décode une image du mode 5 (inverse de [`encode_indexed`]) : index par
/// pixel, ligne par ligne.
///
/// # Erreurs
/// Taille des données incohérente.
pub fn decode_indexed(
    bytes: &[u8],
    width: u32,
    height: u32,
    bpp: u32,
) -> Result<Vec<u32>, FormatError> {
    let bpl = bytes_per_line(width, bpp);
    if bytes.len() != bpl * height as usize {
        return Err(FormatError::Corrupt(tr!(
            "{} octets au lieu de {}",
            bytes.len(),
            bpl * height as usize
        )));
    }
    let mask = (1u32 << bpp) - 1;
    let mut out = Vec::with_capacity((width * height) as usize);
    for y in 0..height as usize {
        for x in 0..width {
            let bit = x * bpp;
            let byte = u32::from(bytes[y * bpl + (bit / 8) as usize]);
            out.push(byte >> (8 - bpp - bit % 8) & mask);
        }
    }
    Ok(out)
}

/// Mots de palette du mode 5 (`2^bpp` entrées, petit-boutistes) : entrée 0
/// sans alpha, entrées suivantes opaques, entrées absentes à 0.
pub fn palette_words(codes: &[HwColor], bpp: u32) -> Vec<u8> {
    (0..1usize << bpp)
        .flat_map(|i| {
            codes
                .get(i)
                .map_or(0, |c| vga_color(c.0, i != 0))
                .to_le_bytes()
        })
        .collect()
}

/// Code RGB555 de l'éditeur (`r << 10 | g << 5 | b`) d'une couleur directe.
///
/// # Erreurs
/// Composante qui n'est pas un niveau exact sur 5 bits.
pub fn rgb555_of(c: Rgba8) -> Result<u32, FormatError> {
    let (r, g, b) = (
        reduce_level(c.r, 5),
        reduce_level(c.g, 5),
        reduce_level(c.b, 5),
    );
    if expand_level(r, 5) != c.r || expand_level(g, 5) != c.g || expand_level(b, 5) != c.b {
        return Err(FormatError::NotCompliant {
            count: 1,
            first: tr!(
                "couleur ({}, {}, {}) non représentable en RGB555",
                c.r,
                c.g,
                c.b
            ),
        });
    }
    Ok(r << 10 | g << 5 | b)
}

/// Encode une frame du mode 4 : un mot 16 bits par pixel (alpha = opaque).
///
/// # Erreurs
/// Couleur non représentable en RGB555.
pub fn encode_direct(frame: &Frame, t: Transparency) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let mut out = Vec::with_capacity((size.width * size.height * 2) as usize);
    for y in 0..size.height as i32 {
        for x in 0..size.width as i32 {
            let p = Point::new(x, y);
            let word = if frame.is_opaque(p, t) {
                let c = Rgba8::from_u32(frame.pixels.get(p).unwrap_or(0));
                vga_color(
                    rgb555_of(c).map_err(|e| match e {
                        FormatError::NotCompliant { first, .. } => FormatError::NotCompliant {
                            count: 1,
                            first: tr!("point ({x}, {y}) : {first}"),
                        },
                        other => other,
                    })?,
                    true,
                )
            } else {
                0
            };
            out.extend(word.to_le_bytes());
        }
    }
    Ok(out)
}

/// CRC-32 de zlib (polynôme réfléchi `$EDB88320`).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Fichier ROM `.rp6502` : `chunks` = (adresse, octets), adresses 6502
/// (`$0000–$FEFF`, vecteurs `$FFFA–$FFFF`) ou XRAM (`$10000–$1FFFF`).
/// Chaque zone est découpée en blocs d'au plus 1 024 octets sans franchir
/// une frontière de 64 Ko.
///
/// # Erreurs
/// Zone vide, adresse hors des plages admises, vecteur RESET (`$FFFC`)
/// absent.
pub fn rom(chunks: &[(u32, &[u8])]) -> Result<Vec<u8>, FormatError> {
    let mut group = Vec::new();
    let mut reset = false;
    for &(addr, data) in chunks {
        if data.is_empty() {
            return Err(FormatError::Unsupported(tr!("zone vide en ${addr:X}")));
        }
        let end = addr + data.len() as u32;
        let ok = (end <= 0xFF00)
            || (addr >= 0xFFFA && end <= 0x1_0000)
            || (addr >= 0x1_0000 && end <= 0x2_0000);
        if !ok {
            return Err(FormatError::Unsupported(tr!(
                "zone ${addr:X}–${:X} hors de la RAM, des vecteurs et de la XRAM",
                end - 1
            )));
        }
        reset |= addr <= 0xFFFC && end >= 0xFFFE;
        let mut at = addr;
        let mut rest = data;
        while !rest.is_empty() {
            let to_boundary = (0x1_0000 - (at & 0xFFFF)) as usize;
            let n = rest.len().min(1024).min(to_boundary);
            let (block, tail) = rest.split_at(n);
            group.extend(format!("${at:04X} ${n:03X} ${:08X}\r\n", crc32(block)).into_bytes());
            group.extend_from_slice(block);
            at += n as u32;
            rest = tail;
        }
    }
    if !reset {
        return Err(FormatError::Unsupported(tr!(
            "vecteur RESET ($FFFC) absent : la ROM ne démarrerait pas"
        )));
    }
    let mut out = b"#!RP6502\r\n".to_vec();
    out.extend(format!("#>${:08X} ${:08X}\r\n", group.len(), crc32(&group)).into_bytes());
    out.extend(group);
    Ok(out)
}

/// Source ca65 (`--cpu 65C02`) du programme d'exemple `rb`, assemblé en
/// [`RB_ORG`] ; ses paramètres ([`example_params`]) suivent le code.
pub const RB_SOURCE: &str = r#"; rb : sprites matériels du Picocomputer 6502 (RP6502), modes 4 et 5 du VGA.
;   CPU W65C02S, assembleur ca65 (--cpu 65C02). Programme chargé en $0200 ;
;   les images et palettes sont déjà en XRAM (blocs de la ROM .rp6502, ou
;   « rp6502.py create … -a 0x10000 xram.bin »). Paramètres (rb_params,
;   écrits par l'export) juste après le code.
;   1. canevas 1 (320×240) : xreg 1, 0, $00, 1 ;
;   2. tableau des sprites écrit en XRAM (rb_params+4) par le portail 0 ;
;   3. xreg 1, 0, $01, mode, options, tableau, nombre, plan 0, 0, 0 ;
;   4. toutes les rb_params+6 images (VSYNC), frame suivante de chaque
;      sprite : nouveau pointeur d'image écrit dans son entrée du tableau.
;   Paramètres : +0 mode (4 ou 5), +1 options, +2 nombre de sprites,
;   +3 taille d'une entrée (8 ou 10), +4 adresse XRAM du tableau,
;   +6 attente en images, +7 0, puis 16 octets par sprite :
;   x, y (s16), image courante (u16), palette (u16) ou log_size et 0,
;   largeur/hauteur et attributs (mode 5 personnalisé), taille d'une frame
;   (u16), nombre de frames, frame courante, image de la frame 0 (u16).

RIA_VSYNC   = $FFE3
RIA_RW0     = $FFE4
RIA_STEP0   = $FFE5
RIA_ADDR0   = $FFE6
RIA_XSTACK  = $FFEC
RIA_OP      = $FFEF
RIA_SPIN    = $FFF1
RIA_OP_XREG = $01

rb_ptr      = $00               ; pointeur de la fiche courante (page zéro)
rb_xa       = $02               ; adresse XRAM courante dans le tableau
rb_n        = $04               ; compteur de sprites
rb_wait     = $06               ; compteur d'attente

        .setcpu "65C02"
        .segment "CODE"
rb_start:
        sei
        cld
        ldx #$FF
        txs
        ; Canevas 1 : 320×240.
        lda #1
        sta RIA_XSTACK          ; périphérique 1 (VGA)
        stz RIA_XSTACK          ; canal 0
        stz RIA_XSTACK          ; registre $00 (CANVAS)
        stz RIA_XSTACK          ; valeur, octet fort
        lda #1
        sta RIA_XSTACK          ; valeur, octet faible
        jsr rb_xreg
        ; Tableau des sprites : entrée = premiers octets de chaque fiche.
        lda rb_params+4
        sta RIA_ADDR0
        lda rb_params+5
        sta RIA_ADDR0+1
        lda #1
        sta RIA_STEP0
        jsr rb_first
@fiche: ldy #0
@octet: lda (rb_ptr),y
        sta RIA_RW0
        iny
        cpy rb_params+3
        bne @octet
        jsr rb_next
        bne @fiche
        ; Mode 4 ou 5 : xreg 1, 0, $01, mode, options, tableau, nombre, 0, 0, 0.
        lda #1
        sta RIA_XSTACK
        stz RIA_XSTACK
        lda #1
        sta RIA_XSTACK          ; registre $01 (MODE)
        stz RIA_XSTACK
        lda rb_params+0
        sta RIA_XSTACK          ; mode
        stz RIA_XSTACK
        lda rb_params+1
        sta RIA_XSTACK          ; options
        lda rb_params+5
        sta RIA_XSTACK
        lda rb_params+4
        sta RIA_XSTACK          ; config : adresse du tableau
        stz RIA_XSTACK
        lda rb_params+2
        sta RIA_XSTACK          ; nombre de sprites
        ldx #6
@zero:  stz RIA_XSTACK          ; plan 0, début 0, fin 0
        dex
        bne @zero
        jsr rb_xreg
        ; Animation.
@boucle:
        lda rb_params+6
        sta rb_wait
@image: lda RIA_VSYNC
@vbl:   cmp RIA_VSYNC
        beq @vbl
        dec rb_wait
        bne @image
        jsr rb_step
        bra @boucle

; rb_step : frame suivante de chaque sprite (pointeur d'image réécrit).
rb_step:
        lda rb_params+4         ; rb_xa = tableau + 4 (champ de l'image)
        clc
        adc #4
        sta rb_xa
        lda rb_params+5
        adc #0
        sta rb_xa+1
        jsr rb_first
@fiche: ldy #13                 ; frame courante + 1
        lda (rb_ptr),y
        inc a
        dey
        cmp (rb_ptr),y          ; >= nombre de frames ?
        bcc @suite
        lda #0
@suite: iny
        sta (rb_ptr),y
        ; image = image de la frame 0 + frame × taille.
        tax
        ldy #14
        lda (rb_ptr),y
        pha
        iny
        lda (rb_ptr),y
        tay                     ; Y = octet fort
        pla                     ; A = octet faible
@mul:   cpx #0
        beq @fin
        phx
        phy
        ldy #10
        clc
        adc (rb_ptr),y
        sta rb_n+0              ; temporaire (octet faible)
        ply
        tya
        ldy #11
        adc (rb_ptr),y
        tay
        lda rb_n+0
        plx
        dex
        bra @mul
@fin:   pha
        phy
        ldy #5                  ; mémorise dans la fiche (+4, +5)
        pla
        sta (rb_ptr),y
        dey
        pla
        sta (rb_ptr),y
        ; Écrit les 2 octets en XRAM (rb_xa).
        lda rb_xa
        sta RIA_ADDR0
        lda rb_xa+1
        sta RIA_ADDR0+1
        lda #1
        sta RIA_STEP0
        ldy #4
        lda (rb_ptr),y
        sta RIA_RW0
        iny
        lda (rb_ptr),y
        sta RIA_RW0
        lda rb_xa               ; entrée suivante
        clc
        adc rb_params+3
        sta rb_xa
        bcc @nc
        inc rb_xa+1
@nc:    jsr rb_next
        bne @fiche
        rts

; rb_first : rb_ptr = première fiche, rb_n = nombre de sprites.
rb_first:
        lda #<(rb_params+8)
        sta rb_ptr
        lda #>(rb_params+8)
        sta rb_ptr+1
        lda rb_params+2
        sta rb_n+1
        rts

; rb_next : fiche suivante ; Z = 1 après la dernière.
rb_next:
        lda rb_ptr
        clc
        adc #16
        sta rb_ptr
        bcc @nc
        inc rb_ptr+1
@nc:    dec rb_n+1
        rts

; rb_xreg : appelle l'OS (xreg, arguments déjà sur XSTACK).
rb_xreg:
        lda #RIA_OP_XREG
        sta RIA_OP
        jmp RIA_SPIN

rb_params:
"#;

/// Configuration ld65 du programme d'exemple (binaire brut en `$0200`).
pub const RB_CFG: &str = r#"MEMORY { RAM: start = $0200, size = $FD00, file = %O; }
SEGMENTS { CODE: load = RAM, type = ro; }
"#;

/// Adresse de chargement du programme d'exemple.
pub const RB_ORG: u16 = 0x0200;

/// [`RB_SOURCE`] assemblé par ca65 et ld65 ([`RB_CFG`]).
pub const RB_CODE: [u8; 313] = [
    0x78, 0xD8, 0xA2, 0xFF, 0x9A, 0xA9, 0x01, 0x8D, 0xEC, 0xFF, 0x9C, 0xEC, 0xFF, 0x9C, 0xEC, 0xFF,
    0x9C, 0xEC, 0xFF, 0xA9, 0x01, 0x8D, 0xEC, 0xFF, 0x20, 0x31, 0x03, 0xAD, 0x3D, 0x03, 0x8D, 0xE6,
    0xFF, 0xAD, 0x3E, 0x03, 0x8D, 0xE7, 0xFF, 0xA9, 0x01, 0x8D, 0xE5, 0xFF, 0x20, 0x15, 0x03, 0xA0,
    0x00, 0xB1, 0x00, 0x8D, 0xE4, 0xFF, 0xC8, 0xCC, 0x3C, 0x03, 0xD0, 0xF5, 0x20, 0x23, 0x03, 0xD0,
    0xEE, 0xA9, 0x01, 0x8D, 0xEC, 0xFF, 0x9C, 0xEC, 0xFF, 0xA9, 0x01, 0x8D, 0xEC, 0xFF, 0x9C, 0xEC,
    0xFF, 0xAD, 0x39, 0x03, 0x8D, 0xEC, 0xFF, 0x9C, 0xEC, 0xFF, 0xAD, 0x3A, 0x03, 0x8D, 0xEC, 0xFF,
    0xAD, 0x3E, 0x03, 0x8D, 0xEC, 0xFF, 0xAD, 0x3D, 0x03, 0x8D, 0xEC, 0xFF, 0x9C, 0xEC, 0xFF, 0xAD,
    0x3B, 0x03, 0x8D, 0xEC, 0xFF, 0xA2, 0x06, 0x9C, 0xEC, 0xFF, 0xCA, 0xD0, 0xFA, 0x20, 0x31, 0x03,
    0xAD, 0x3F, 0x03, 0x85, 0x06, 0xAD, 0xE3, 0xFF, 0xCD, 0xE3, 0xFF, 0xF0, 0xFB, 0xC6, 0x06, 0xD0,
    0xF4, 0x20, 0x96, 0x02, 0x80, 0xEA, 0xAD, 0x3D, 0x03, 0x18, 0x69, 0x04, 0x85, 0x02, 0xAD, 0x3E,
    0x03, 0x69, 0x00, 0x85, 0x03, 0x20, 0x15, 0x03, 0xA0, 0x0D, 0xB1, 0x00, 0x1A, 0x88, 0xD1, 0x00,
    0x90, 0x02, 0xA9, 0x00, 0xC8, 0x91, 0x00, 0xAA, 0xA0, 0x0E, 0xB1, 0x00, 0x48, 0xC8, 0xB1, 0x00,
    0xA8, 0x68, 0xE0, 0x00, 0xF0, 0x16, 0xDA, 0x5A, 0xA0, 0x0A, 0x18, 0x71, 0x00, 0x85, 0x04, 0x7A,
    0x98, 0xA0, 0x0B, 0x71, 0x00, 0xA8, 0xA5, 0x04, 0xFA, 0xCA, 0x80, 0xE6, 0x48, 0x5A, 0xA0, 0x05,
    0x68, 0x91, 0x00, 0x88, 0x68, 0x91, 0x00, 0xA5, 0x02, 0x8D, 0xE6, 0xFF, 0xA5, 0x03, 0x8D, 0xE7,
    0xFF, 0xA9, 0x01, 0x8D, 0xE5, 0xFF, 0xA0, 0x04, 0xB1, 0x00, 0x8D, 0xE4, 0xFF, 0xC8, 0xB1, 0x00,
    0x8D, 0xE4, 0xFF, 0xA5, 0x02, 0x18, 0x6D, 0x3C, 0x03, 0x85, 0x02, 0x90, 0x02, 0xE6, 0x03, 0x20,
    0x23, 0x03, 0xD0, 0x94, 0x60, 0xA9, 0x41, 0x85, 0x00, 0xA9, 0x03, 0x85, 0x01, 0xAD, 0x3B, 0x03,
    0x85, 0x05, 0x60, 0xA5, 0x00, 0x18, 0x69, 0x10, 0x85, 0x00, 0x90, 0x02, 0xE6, 0x01, 0xC6, 0x05,
    0x60, 0xA9, 0x01, 0x8D, 0xEF, 0xFF, 0x4C, 0xF1, 0xFF,
];

/// Fiche d'un sprite du programme d'exemple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RbSprite {
    /// Position (pixels du canevas).
    pub x: i16,
    /// Position verticale.
    pub y: i16,
    /// Adresse XRAM de l'image de la frame 0.
    pub frame0: u16,
    /// Mode 5 : adresse XRAM de la palette ; mode 4 : `log_size` (octet
    /// faible) et 0.
    pub palette_or_log: u16,
    /// Mode 5 personnalisé : largeur/hauteur (`(w/4 − 1) | (h/4 − 1) << 4`).
    pub width_height: u8,
    /// Mode 5 personnalisé : attributs (profondeur, bits 0–2).
    pub attributes: u8,
    /// Taille d'une frame en octets.
    pub frame_size: u16,
    /// Nombre de frames (1 à 255).
    pub frames: u8,
}

/// Réglages globaux du programme d'exemple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RbSetup {
    /// Mode du VGA (4 ou 5).
    pub mode: u8,
    /// Registre OPTIONS du mode.
    pub options: u8,
    /// Taille d'une entrée du tableau (8, ou 10 en mode 5 personnalisé).
    pub entry_size: u8,
    /// Adresse XRAM (paire) du tableau des sprites.
    pub table: u16,
    /// Images (VSYNC) entre deux frames (1 à 255).
    pub delay: u8,
}

/// Paramètres du programme d'exemple (8 octets, puis 16 par sprite).
///
/// # Erreurs
/// Aucun sprite ou plus de 255, adresse de tableau impaire, entrée de
/// taille autre que 8 ou 10, frames hors de 1–255.
pub fn example_params(setup: &RbSetup, sprites: &[RbSprite]) -> Result<Vec<u8>, FormatError> {
    if sprites.is_empty() || sprites.len() > 255 {
        return Err(FormatError::Unsupported(tr!(
            "{} sprite(s) : 1 à 255",
            sprites.len()
        )));
    }
    if !setup.table.is_multiple_of(2) || !matches!(setup.entry_size, 8 | 10) {
        return Err(FormatError::Unsupported(tr!(
            "tableau à une adresse paire, entrées de 8 ou 10 octets"
        )));
    }
    let mut out = vec![
        setup.mode,
        setup.options,
        sprites.len() as u8,
        setup.entry_size,
    ];
    out.extend(setup.table.to_le_bytes());
    out.extend([setup.delay.max(1), 0]);
    for s in sprites {
        if s.frames == 0 {
            return Err(FormatError::Unsupported(tr!("sprite sans frame")));
        }
        out.extend(s.x.to_le_bytes());
        out.extend(s.y.to_le_bytes());
        out.extend(s.frame0.to_le_bytes());
        out.extend(s.palette_or_log.to_le_bytes());
        out.extend([s.width_height, s.attributes]);
        out.extend(s.frame_size.to_le_bytes());
        out.extend([s.frames, 0]);
        out.extend(s.frame0.to_le_bytes());
    }
    Ok(out)
}

/// Positions des sprites du programme d'exemple sur un canevas de
/// `canvas` : de gauche à droite à partir de (8, 8), 8 pixels d'écart,
/// ligne suivante quand la largeur est atteinte (une ligne a la hauteur de
/// son plus grand sprite).
pub fn example_positions(sizes: &[(u32, u32)], canvas: (u32, u32)) -> Vec<(i16, i16)> {
    let (mut x, mut y, mut row_h) = (8u32, 8u32, 0u32);
    sizes
        .iter()
        .map(|&(w, h)| {
            if x + w > canvas.0 && x > 8 {
                x = 8;
                y += row_h + 8;
                row_h = 0;
            }
            let p = (x as i16, y as i16);
            x += w + 8;
            row_h = row_h.max(h);
            p
        })
        .collect()
}

/// ROM `.rp6502` du programme d'exemple : code et paramètres en
/// [`RB_ORG`], image XRAM en `$10000`, vecteur RESET vers [`RB_ORG`].
///
/// # Erreurs
/// Paramètres refusés par [`example_params`], XRAM vide ou de plus de
/// 64 Ko.
pub fn example_rom(
    setup: &RbSetup,
    sprites: &[RbSprite],
    xram: &[u8],
) -> Result<Vec<u8>, FormatError> {
    if xram.is_empty() || xram.len() > 0x1_0000 {
        return Err(FormatError::Unsupported(tr!(
            "image XRAM de {} octets (1 à 65 536)",
            xram.len()
        )));
    }
    let mut prog = RB_CODE.to_vec();
    prog.extend(example_params(setup, sprites)?);
    rom(&[
        (u32::from(RB_ORG), &prog),
        (0x1_0000, xram),
        (0xFFFC, &RB_ORG.to_le_bytes()),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    fn frame(w: u32, values: &[u32]) -> Frame {
        let h = values.len() as u32 / w;
        let mut f = Frame::new(Size::new(w, h), 0).unwrap();
        for (i, &v) in values.iter().enumerate() {
            let p = Point::new((i as u32 % w) as i32, (i as u32 / w) as i32);
            f.paint(p, Ink::Color(v), Transparency::Index(0));
        }
        f
    }

    #[test]
    fn crc_reference() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn indexed_packing_msb_first() {
        // 4 bits : pixel de gauche dans le quartet fort ; largeur 3 → 2
        // octets par ligne (dernier quartet à 0).
        let f = frame(3, &[1, 2, 3, 15, 0, 7]);
        let b = encode_indexed(&f, 4, Transparency::Index(0)).unwrap();
        assert_eq!(b, vec![0x12, 0x30, 0xF0, 0x70]);
        assert_eq!(
            decode_indexed(&b, 3, 2, 4).unwrap(),
            vec![1, 2, 3, 15, 0, 7]
        );
        // 1 bit : 8 pixels, le premier dans le bit 7.
        let f = frame(8, &[1, 0, 0, 0, 0, 0, 0, 1]);
        assert_eq!(
            encode_indexed(&f, 1, Transparency::Index(0)).unwrap(),
            vec![0x81]
        );
        // 2 bits.
        let f = frame(4, &[3, 2, 1, 0]);
        assert_eq!(
            encode_indexed(&f, 2, Transparency::Index(0)).unwrap(),
            vec![0xE4]
        );
        // Index trop grand.
        let f = frame(2, &[4, 0]);
        assert!(encode_indexed(&f, 2, Transparency::Index(0)).is_err());
        assert!(encode_indexed(&f, 3, Transparency::Index(0)).is_err());
    }

    #[test]
    fn palette_alpha_and_padding() {
        let codes = [HwColor(0x7C00), HwColor(0x001F), HwColor(0x03E0)];
        let p = palette_words(&codes, 2);
        assert_eq!(p.len(), 8);
        // Entrée 0 : rouge sans alpha ; entrée 1 : bleu opaque (bits 11–15
        // et bit 5) ; entrée 2 : vert opaque ; entrée 3 absente → 0.
        assert_eq!(u16::from_le_bytes([p[0], p[1]]), 0x001F);
        assert_eq!(u16::from_le_bytes([p[2], p[3]]), 0xF800 | 0x20);
        assert_eq!(u16::from_le_bytes([p[4], p[5]]), 0x07C0 | 0x20);
        assert_eq!(u16::from_le_bytes([p[6], p[7]]), 0);
    }

    #[test]
    fn direct_words() {
        let mut f = Frame::new(Size::new(2, 1), 0).unwrap();
        f.ensure_mask();
        f.paint(
            Point::new(0, 0),
            Ink::Color(Rgba8::new(255, 0, 0, 255).to_u32()),
            Transparency::Mask,
        );
        f.paint(Point::new(1, 0), Ink::Erase, Transparency::Mask);
        let b = encode_direct(&f, Transparency::Mask).unwrap();
        assert_eq!(b, vec![0x3F, 0x00, 0x00, 0x00]);
        f.paint(
            Point::new(1, 0),
            Ink::Color(Rgba8::new(100, 0, 0, 255).to_u32()),
            Transparency::Mask,
        );
        assert!(encode_direct(&f, Transparency::Mask).is_err());
    }

    #[test]
    fn example_parameters_and_positions() {
        let setup = RbSetup {
            mode: 5,
            options: 0x0A,
            entry_size: 8,
            table: 0x0120,
            delay: 30,
        };
        let s = RbSprite {
            x: 40,
            y: -2,
            frame0: 0x0080,
            palette_or_log: 0x0100,
            width_height: 0,
            attributes: 0,
            frame_size: 128,
            frames: 2,
        };
        let p = example_params(&setup, &[s]).unwrap();
        assert_eq!(&p[..8], &[5, 0x0A, 1, 8, 0x20, 0x01, 30, 0]);
        assert_eq!(
            &p[8..24],
            &[
                40, 0, 0xFE, 0xFF, 0x80, 0, 0, 1, 0, 0, 128, 0, 2, 0, 0x80, 0
            ]
        );
        assert!(
            example_params(
                &RbSetup {
                    table: 0x121,
                    ..setup
                },
                &[s]
            )
            .is_err()
        );
        assert!(example_params(&setup, &[]).is_err());
        assert_eq!(
            example_positions(&[(16, 16), (300, 20), (16, 32)], (320, 240)),
            vec![(8, 8), (8, 32), (8, 60)]
        );
        let r = example_rom(&setup, &[s], &[0u8; 300]).unwrap();
        assert!(r.starts_with(b"#!RP6502\r\n"));
    }

    /// [`RB_CODE`] correspond à ca65 et ld65 (`PATH`) sur [`RB_SOURCE`].
    #[test]
    fn example_code_matches_ca65() {
        if std::process::Command::new("ca65")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("ca65 absent : code non comparé");
            return;
        }
        let dir = std::env::temp_dir().join(format!("rb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("rb.s"), RB_SOURCE).unwrap();
        std::fs::write(dir.join("rb.cfg"), RB_CFG).unwrap();
        let run = |cmd: &str, args: &[&str]| {
            let o = std::process::Command::new(cmd)
                .args(args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        };
        run("ca65", &["--cpu", "65C02", "-o", "rb.o", "rb.s"]);
        run("ld65", &["-C", "rb.cfg", "-o", "rb.bin", "rb.o"]);
        assert_eq!(std::fs::read(dir.join("rb.bin")).unwrap(), RB_CODE.to_vec());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rom_layout() {
        let code = [0xA9u8, 0x01, 0x60];
        let xram = vec![0x55u8; 1500];
        let r = rom(&[(0x0200, &code), (0x1_0000, &xram), (0xFFFC, &[0x00, 0x02])]).unwrap();
        let text = String::from_utf8_lossy(&r);
        assert!(text.starts_with("#!RP6502\r\n#>$"));
        assert!(text.contains(&format!("$0200 $003 ${:08X}\r\n", crc32(&code))));
        // XRAM découpée en 1 024 + 476 octets.
        assert!(text.contains(&format!("$10000 $400 ${:08X}\r\n", crc32(&xram[..1024]))));
        assert!(text.contains(&format!("$10400 $1DC ${:08X}\r\n", crc32(&xram[1024..]))));
        assert!(text.contains("$FFFC $002 "));
        // Longueur et CRC du groupe.
        let head_end = r.windows(2).skip(10).position(|w| w == b"\r\n").unwrap() + 12;
        let group = &r[head_end..];
        let header = String::from_utf8_lossy(&r[10..head_end]);
        assert_eq!(
            header,
            format!("#>${:08X} ${:08X}\r\n", group.len(), crc32(group))
        );
        assert!(rom(&[(0x0200, &code)]).is_err());
        assert!(rom(&[(0xFF00, &code), (0xFFFC, &[0, 2])]).is_err());
    }
}
