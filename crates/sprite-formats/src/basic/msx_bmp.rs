//! MSX2, MSX2+, turbo R : programme MSX-BASIC pour les **modes bitmap**
//! (famille A : routine en `DATA`, `DEFUSR` et `USR`).
//!
//! Le bloc chargé contient le préambule [`MSXB_STUB`], la routine
//! `msx2_bmp_draw` de l'export `msx2-bitmap-asm` ([`crate::asm::MSX2_BMP_DRAW`] :
//! lecture de la VRAM, `AND` masque, `OR` donnée, écriture), la table des
//! sprites et les frames masquées (un octet de masque puis un octet de VRAM
//! par octet d'écran, format commun à `msx2-bitmap`, `msx2plus-yae` et
//! `msx2plus-yjk`).
//!
//! Appel depuis le BASIC : `DEFUSR=B` puis, pour chaque affichage, `POKE`
//! des paramètres en `B+3` (sprite), `B+4`/`B+5` (x en pixels, 16 bits),
//! `B+6` (y = ligne 0–211), `B+7` (frame) et `U=USR(0)`. La colonne d'octet
//! est `x / pixels par octet` (arrondie au groupe de 4 pixels en SCREEN 10
//! à 12) ; un sprite qui sortirait de l'écran n'est pas dessiné.
//!
//! **Placement à l'exécution** : la mémoire libre du MSX dépend des
//! lecteurs et du DOS. Le programme abaisse donc `HIMEM` (variable système
//! `&HFC4A`) par `CLEAR 200,HIMEM-n`, place le tampon de ligne (256 octets)
//! puis le bloc au-dessus, et **reloge** lui-même le bloc : les octets sont
//! assemblés pour l'adresse 0 et une liste d'offsets (`DATA` en fin de
//! programme) désigne les mots auxquels ajouter l'adresse de chargement
//! (opérandes absolus du code, adresses des frames dans la table).

use super::{DataFormat, Program, data_payloads};
use crate::error::FormatError;

/// Source sjasmplus du préambule (à assembler avant
/// [`crate::asm::MSX2_BMP_DRAW`], puis l'étiquette `msxb_table`).
pub const MSXB_STUB: &str = r#"; msxb : point d'entrée BASIC des sprites bitmap MSX (DEFUSR=base : U=USR(0)).
;   Paramètres (POKE) : base+3 sprite, base+4/5 x (16 bits), base+6 y, base+7 frame.
;   Table (msxb_table) : nombre de sprites, décalage x → octet, masque
;   d'alignement des octets, 0, octets par ligne (16 bits), puis 8 octets
;   par sprite : données (16 bits), taille d'une frame (16 bits), frames,
;   largeur en octets, hauteur, 0.
;   Tampon de ligne : 256 octets sous le bloc (base-256).
msxb_entry:
        jp msxb_go
msxb_par:
        db 0,0,0,0,0            ; sprite, x (bas, haut), y, frame
msxb_go:
        push ix
        call msxb_main
        pop ix
        ret
msxb_main:
        ld a,(msxb_par)         ; n° de sprite
        ld hl,msxb_table
        cp (hl)
        ret nc
        ld l,a
        ld h,0
        add hl,hl
        add hl,hl
        add hl,hl               ; 8 × n°
        ld de,msxb_table+6
        add hl,de               ; fiche du sprite
        push hl
        pop ix
        ld a,(msxb_par+4)       ; n° de frame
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
        push hl                 ; données de la frame
        ld hl,(msxb_par+1)      ; x
        ld a,(msxb_table+1)     ; décalage : pixels par octet
        or a
        jr z,.colonne
        ld b,a
.decale:
        srl h
        rr l
        djnz .decale
.colonne:
        ld a,(msxb_table+2)     ; alignement (groupes de 4 octets en YJK)
        and l
        ld l,a
        push hl                 ; colonne d'octet
        ld e,(ix+5)
        ld d,0
        add hl,de               ; colonne + largeur
        ld de,(msxb_table+4)    ; octets par ligne
        or a
        sbc hl,de
        jr z,.x_ok
        jr nc,.hors
.x_ok:  ld a,(msxb_par+3)       ; y
        ld c,a
        add a,(ix+6)
        jr c,.hors
        cp 213                  ; y + hauteur <= 212
        jr nc,.hors
        ld hl,0                 ; adresse = y × octets par ligne + colonne
        ld b,c
        inc b
        jr .y_test
.y_ligne:
        add hl,de
.y_test:
        djnz .y_ligne
        pop de
        add hl,de
        ld b,(ix+6)             ; hauteur
        ld c,(ix+5)             ; largeur en octets
        ld de,(msxb_table+4)    ; octets par ligne
        pop ix                  ; données de la frame
        di
        call msx2_bmp_draw
        ei
        ret
.hors:  pop hl
        pop hl
        ret
msx2_bmp_buffer EQU msxb_entry-256
"#;

/// Octets du préambule et de `msx2_bmp_draw` assemblés en `ORG 0`
/// (sjasmplus 1.21, [`MSXB_STUB`] + `MSX2_BMP_DRAW`), sans la table.
pub const MSXB_CODE: [u8; 226] = [
    0xC3, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xDD, 0xE5, 0xCD, 0x10, 0x00, 0xDD, 0xE1, 0xC9,
    0x3A, 0x03, 0x00, 0x21, 0xE2, 0x00, 0xBE, 0xD0, 0x6F, 0x26, 0x00, 0x29, 0x29, 0x29, 0x11, 0xE8,
    0x00, 0x19, 0xE5, 0xDD, 0xE1, 0x3A, 0x07, 0x00, 0xDD, 0xBE, 0x04, 0xD0, 0xDD, 0x6E, 0x00, 0xDD,
    0x66, 0x01, 0xB7, 0x28, 0x0A, 0xDD, 0x5E, 0x02, 0xDD, 0x56, 0x03, 0x47, 0x19, 0x10, 0xFD, 0xE5,
    0x2A, 0x04, 0x00, 0x3A, 0xE3, 0x00, 0xB7, 0x28, 0x07, 0x47, 0xCB, 0x3C, 0xCB, 0x1D, 0x10, 0xFA,
    0x3A, 0xE4, 0x00, 0xA5, 0x6F, 0xE5, 0xDD, 0x5E, 0x05, 0x16, 0x00, 0x19, 0xED, 0x5B, 0xE6, 0x00,
    0xB7, 0xED, 0x52, 0x28, 0x02, 0x30, 0x2B, 0x3A, 0x06, 0x00, 0x4F, 0xDD, 0x86, 0x06, 0x38, 0x22,
    0xFE, 0xD5, 0x30, 0x1E, 0x21, 0x00, 0x00, 0x41, 0x04, 0x18, 0x01, 0x19, 0x10, 0xFD, 0xD1, 0x19,
    0xDD, 0x46, 0x06, 0xDD, 0x4E, 0x05, 0xED, 0x5B, 0xE6, 0x00, 0xDD, 0xE1, 0xF3, 0xCD, 0x95, 0x00,
    0xFB, 0xC9, 0xE1, 0xE1, 0xC9, 0xC5, 0xE5, 0xAF, 0xCD, 0xCA, 0x00, 0xD5, 0x11, 0x00, 0xFF, 0x41,
    0xDB, 0x98, 0x12, 0x13, 0x10, 0xFA, 0xD1, 0xE1, 0xE5, 0x3E, 0x40, 0xCD, 0xCA, 0x00, 0xD5, 0x11,
    0x00, 0xFF, 0x41, 0x1A, 0xDD, 0xA6, 0x00, 0xDD, 0xB6, 0x01, 0xD3, 0x98, 0x13, 0xDD, 0x23, 0xDD,
    0x23, 0x10, 0xF0, 0xD1, 0xE1, 0x19, 0xC1, 0x10, 0xCC, 0xC9, 0xC5, 0x47, 0x7C, 0x07, 0x07, 0xE6,
    0x03, 0xD3, 0x99, 0x3E, 0x8E, 0xD3, 0x99, 0x7D, 0xD3, 0x99, 0x7C, 0xE6, 0x3F, 0xB0, 0xD3, 0x99,
    0xC1, 0xC9,
];

/// Offsets, dans [`MSXB_CODE`], des mots absolus à reloger (obtenus en
/// assemblant en `ORG 0` et en `ORG 4660`) ; le tampon `base-256` s'y
/// trouve aussi (mots `&FF00` en `ORG 0`).
pub const MSXB_RELOC: [usize; 17] = [
    1, 11, 17, 20, 31, 38, 65, 68, 81, 94, 104, 136, 142, 153, 157, 172, 176,
];

/// Octets réservés sous le bloc pour le tampon de ligne de `msx2_bmp_draw`.
pub const BUFFER: usize = 256;

/// Géométrie d'un mode bitmap pour la table du bloc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BmpMode {
    /// Numéro de `SCREEN`.
    pub screen: u8,
    /// Décalage de x vers la colonne d'octet (`log2` des pixels par octet).
    pub shift: u8,
    /// Masque d'alignement de la colonne (`&FC` : groupes de 4 en SCREEN
    /// 10 à 12 ; `&FF` sinon).
    pub align: u8,
    /// Octets par ligne de VRAM (128 ou 256).
    pub bytes_per_line: u16,
    /// Pixels par octet.
    pub pixels_per_byte: u32,
    /// Le mode a une palette réglable par `COLOR=` (SCREEN 5, 6, 7, 10).
    pub palette: bool,
}

impl BmpMode {
    /// Géométrie d'un mode de l'éditeur (`sw-screen5` à `sw-screen8`,
    /// `sw-yae`, `sw-yjk`).
    pub fn from_mode(mode_id: &str) -> Option<Self> {
        let m = |screen, ppb: u32, bpl, align, palette| Self {
            screen,
            shift: ppb.trailing_zeros() as u8,
            align,
            bytes_per_line: bpl,
            pixels_per_byte: ppb,
            palette,
        };
        Some(match mode_id {
            "sw-screen5" => m(5, 2, 128, 0xFF, true),
            "sw-screen6" => m(6, 4, 128, 0xFF, true),
            "sw-screen7" => m(7, 2, 256, 0xFF, true),
            "sw-screen8" => m(8, 1, 256, 0xFF, false),
            "sw-yae" => m(10, 1, 256, 0xFC, true),
            "sw-yjk" => m(12, 1, 256, 0xFC, false),
            _ => return None,
        })
    }
}

/// Sprite exporté.
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Frames masquées (masque, octet VRAM), toutes de même taille.
    pub frames: Vec<Vec<u8>>,
    /// Largeur en octets de VRAM (1–255).
    pub width_bytes: u8,
    /// Hauteur en lignes (1–212).
    pub height: u8,
}

/// Bloc assemblé pour l'adresse 0 et offsets des mots à reloger.
///
/// # Erreurs
/// Plus de 255 sprites ou frames, frame de plus de 65 535 octets, bloc de
/// plus de 65 535 octets.
pub fn blob(mode: &BmpMode, sprites: &[SpriteData]) -> Result<(Vec<u8>, Vec<usize>), FormatError> {
    if sprites.len() > 255 || sprites.iter().any(|s| s.frames.len() > 255) {
        return Err(FormatError::Unsupported(
            "plus de 255 sprites ou de 255 frames par sprite".into(),
        ));
    }
    let mut out = MSXB_CODE.to_vec();
    let mut reloc = MSXB_RELOC.to_vec();
    let bpl = mode.bytes_per_line.to_le_bytes();
    out.extend([
        sprites.len() as u8,
        mode.shift,
        mode.align,
        0,
        bpl[0],
        bpl[1],
    ]);
    let mut data_at = out.len() + 8 * sprites.len();
    for s in sprites {
        let frame_len = s.frames.first().map_or(0, Vec::len);
        let frame_len16 = u16::try_from(frame_len).map_err(|_| {
            FormatError::Unsupported(format!("frame de {frame_len} octets (65 535 au plus)"))
        })?;
        reloc.push(out.len());
        out.extend((data_at as u16).to_le_bytes());
        out.extend(frame_len16.to_le_bytes());
        out.extend([s.frames.len() as u8, s.width_bytes, s.height, 0]);
        data_at += frame_len * s.frames.len();
    }
    for s in sprites {
        for f in &s.frames {
            out.extend_from_slice(f);
        }
    }
    if out.len() > 0xFFFF {
        return Err(FormatError::Unsupported(format!(
            "bloc de {} octets : trop gros pour le MSX",
            out.len()
        )));
    }
    Ok((out, reloc))
}

/// Exemple d'animation : premier sprite au centre.
#[derive(Debug, Clone)]
pub struct Example {
    /// Largeur du premier sprite en pixels.
    pub width: u32,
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
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Forme des `DATA` (sinon la plus courte).
    pub data: Option<DataFormat>,
    /// Mode bitmap.
    pub mode: BmpMode,
    /// Palette (r, g, b sur 0–7) si le mode en a une.
    pub palette: Vec<(u8, u8, u8)>,
    /// Exemple éventuel.
    pub example: Option<Example>,
    /// Sprites.
    pub sprites: &'a [SpriteData],
    /// Titre (ASCII).
    pub title: &'a str,
}

/// Programme engendré.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte (fins de ligne `\n`).
    pub text: String,
    /// Forme des `DATA` retenue.
    pub data: DataFormat,
    /// Taille du texte avec l'autre forme.
    pub other_len: usize,
    /// Taille du bloc (code, table, frames).
    pub blob_len: usize,
    /// Nombre de mots relogés.
    pub relocations: usize,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
}

/// Taille maximale du programme et du bloc réunis : le BASIC commence en
/// `&8000` et `HIMEM` vaut environ `&DE00` avec un lecteur de disquette
/// (moins avec deux lecteurs ou MSX-DOS 2) ; marge pour les variables.
pub const MEMORY_MAX: usize = 20_000;

/// Engendre le programme.
///
/// # Erreurs
/// Sprite de largeur nulle (l'exporteur refuse en amont plus de 255
/// octets) ou de hauteur hors de 1–212, bloc trop gros, numéros de ligne
/// au-delà de 65 529.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    for s in p.sprites {
        if s.width_bytes == 0 || s.height == 0 || u32::from(s.height) > 212 {
            return Err(FormatError::Unsupported(format!(
                "sprite de {} octets × {} lignes : 1–255 octets et 1–212 lignes attendus",
                s.width_bytes, s.height
            )));
        }
    }
    let (bytes, reloc) = blob(&p.mode, p.sprites)?;
    let hex = text(p, &bytes, &reloc, DataFormat::Hex)?;
    let dec = text(p, &bytes, &reloc, DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.0.len() <= dec.0.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let ((text, example_line), other_len) = match chosen {
        DataFormat::Hex => (hex, dec.0.len()),
        DataFormat::Decimal => (dec, hex.0.len()),
    };
    if text.len() + bytes.len() + BUFFER > MEMORY_MAX {
        return Err(FormatError::Unsupported(format!(
            "programme ({} octets) et bloc ({} octets) dépassent la mémoire du BASIC MSX (environ {MEMORY_MAX} octets) : réduire le nombre de frames (--opt frames=) ou de sprites",
            text.len(),
            bytes.len() + BUFFER
        )));
    }
    Ok(Generated {
        text,
        data: chosen,
        other_len,
        blob_len: bytes.len(),
        relocations: reloc.len(),
        example_line,
    })
}

/// Texte du programme pour une forme de `DATA`.
fn text(
    p: &Params<'_>,
    bytes: &[u8],
    reloc: &[usize],
    format: DataFormat,
) -> Result<(String, Option<u32>), FormatError> {
    let mut prog = Program::new(p.start, p.step);
    prog.line(format!("' {} (famille A, DEFUSR et USR)", p.title));
    prog.line(format!(
        "' Bloc de {} octets en B (calcule ligne suivante) ; afficher :",
        bytes.len()
    ));
    prog.line(
        "' POKE B+3,sprite:POKE B+4,x MOD 256:POKE B+5,x\\256:POKE B+6,y:POKE B+7,frame:U=USR(0)",
    );
    prog.line(format!("SCREEN {}:COLOR 15,0,0:CLS", p.mode.screen));
    if p.mode.palette {
        let entries: Vec<String> = p
            .palette
            .iter()
            .enumerate()
            .map(|(i, (r, g, b))| format!("COLOR=({i},{r},{g},{b})"))
            .collect();
        for chunk in entries.chunks(6) {
            prog.line(chunk.join(":"));
        }
    }
    // Réserve : bloc, tampon et marge ; le tampon commence 2 octets au-dessus
    // du nouveau HIMEM, quelle que soit sa convention (dernier octet du
    // BASIC ou premier octet libre).
    let reserve = bytes.len() + BUFFER + 16;
    prog.line(format!("CLEAR 200,PEEK(&HFC4A)+256*PEEK(&HFC4B)-{reserve}"));
    prog.line(format!(
        "DEFINT C,I,L,S,V:B=PEEK(&HFC4A)+256*PEEK(&HFC4B)+{}:DEFUSR=B:A=B",
        BUFFER + 2
    ));
    let payloads = data_payloads(bytes, format);
    let restore_at = prog.line(String::new());
    match format {
        DataFormat::Hex => prog.line(
            "FOR L=1 TO N:READ D$,C:S=0:FOR I=1 TO LEN(D$) STEP 2:V=VAL(\"&H\"+MID$(D$,I,2)):POKE A,V:A=A+1:S=S+V:NEXT I",
        ),
        DataFormat::Decimal => prog.line(
            "FOR L=1 TO N:READ K:S=0:FOR I=1 TO K:READ V:POKE A,V:A=A+1:S=S+V:NEXT I:READ C",
        ),
    };
    let check_at = prog.line(String::new());
    prog.line("NEXT L");
    prog.line(
        "READ R:FOR I=1 TO R:READ O:W=PEEK(B+O)+256*PEEK(B+O+1)+B:IF W>65535! THEN W=W-65536!",
    );
    prog.line("POKE B+O,W-256*INT(W/256):POKE B+O+1,INT(W/256):NEXT I");
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let screen_w: u32 = 256
            * if p.mode.pixels_per_byte == 4 || p.mode.screen == 7 {
                2
            } else {
                1
            };
        let unit = p.mode.pixels_per_byte * if p.mode.align == 0xFC { 4 } else { 1 };
        let x = (screen_w.saturating_sub(ex.width) / 2) / unit * unit;
        let y = 212u32.saturating_sub(ex.height) / 2;
        let delay = (60.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        let loop_at = prog.next_number();
        example_line = Some(loop_at);
        prog.line(format!(
            "FOR F=0 TO {}:LINE ({x},{y})-({},{}),0,BF:POKE B+3,0:POKE B+4,{}:POKE B+5,{}:POKE B+6,{y}:POKE B+7,F:U=USR(0):TIME=0",
            ex.frames.saturating_sub(1),
            x + ex.width - 1,
            y + ex.height - 1,
            x % 256,
            x / 256
        ));
        let wait = prog.next_number();
        prog.line(format!("IF TIME<{delay} THEN {wait}"));
        prog.line(format!("NEXT F:GOTO {loop_at}"));
    }
    let data_first = prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    let mut offsets = vec![reloc.len().to_string()];
    offsets.extend(reloc.iter().map(usize::to_string));
    for chunk in offsets.chunks(16) {
        prog.line(format!("DATA {}", chunk.join(",")));
    }
    if prog.last_number().unwrap_or(0) > 65529 {
        return Err(FormatError::Unsupported(
            "numéros de ligne au-delà de 65 529 : réduire --opt pas ou --opt ligne".into(),
        ));
    }
    let mut text = prog.text();
    text = text.replacen(
        &format!("{restore_at} \n"),
        &format!("{restore_at} RESTORE {data_first}:READ N\n"),
        1,
    );
    text = text.replacen(
        &format!("{check_at} \n"),
        &format!(
            "{check_at} IF S<>C THEN PRINT \"Erreur dans la ligne DATA\";{data_first}+L*{}:END\n",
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
            frames: vec![vec![0xF0, 0x05, 0x0F, 0x50], vec![0x00, 0x11, 0xFF, 0x00]],
            width_bytes: 2,
            height: 1,
        }]
    }

    #[test]
    fn blob_layout_and_relocations() {
        let mode = BmpMode::from_mode("sw-screen5").unwrap();
        assert_eq!(
            (mode.shift, mode.align, mode.bytes_per_line),
            (1, 0xFF, 128)
        );
        let yjk = BmpMode::from_mode("sw-yjk").unwrap();
        assert_eq!((yjk.screen, yjk.shift, yjk.align), (12, 0, 0xFC));
        let (b, reloc) = blob(&mode, &sprites()).unwrap();
        let t = MSXB_CODE.len();
        assert_eq!(&b[t..t + 6], &[1, 1, 0xFF, 0, 128, 0]);
        // Fiche : données juste après la table (adresse relative), 4 octets
        // par frame, 2 frames, 2 octets de large, 1 ligne.
        let data = (t + 6 + 8) as u16;
        assert_eq!(
            &b[t + 6..t + 14],
            &[data as u8, (data >> 8) as u8, 4, 0, 2, 2, 1, 0]
        );
        assert_eq!(reloc.len(), MSXB_RELOC.len() + 1);
        assert_eq!(*reloc.last().unwrap(), t + 6);
        assert_eq!(
            &b[data as usize..],
            &[0xF0, 0x05, 0x0F, 0x50, 0x00, 0x11, 0xFF, 0x00]
        );
    }

    #[test]
    fn program_loader_relocation_and_example() {
        let s = sprites();
        let p = Params {
            start: 10,
            step: 10,
            data: None,
            mode: BmpMode::from_mode("sw-screen5").unwrap(),
            palette: vec![(0, 0, 0), (7, 0, 0)],
            example: Some(Example {
                width: 4,
                height: 1,
                frames: 2,
                fps: 10.0,
            }),
            sprites: &s,
            title: "essai",
        };
        let g = program(&p).unwrap();
        assert_eq!(g.data, DataFormat::Hex);
        assert!(g.text.contains("SCREEN 5:COLOR 15,0,0:CLS"));
        assert!(g.text.contains("COLOR=(1,7,0,0)"));
        assert!(g.text.contains("CLEAR 200,PEEK(&HFC4A)+256*PEEK(&HFC4B)-"));
        assert!(g.text.contains("+258:DEFUSR=B"));
        assert!(g.text.contains("W=PEEK(B+O)+256*PEEK(B+O+1)+B"));
        assert!(g.text.contains("U=USR(0)"));
        assert!(g.text.contains("DATA 18,1,11,17,"));
        let mut q = p.clone();
        q.example = None;
        q.data = Some(DataFormat::Decimal);
        let g = program(&q).unwrap();
        assert!(!g.text.contains("USR(0):TIME"));
        assert!(!g.text.contains("DATA \""));
        let wide = vec![SpriteData {
            frames: vec![vec![0; 2]],
            width_bytes: 0,
            height: 1,
        }];
        q.sprites = &wide;
        assert!(program(&q).is_err());
    }

    /// Les octets et les relogements correspondent à sjasmplus assemblant
    /// le source à une autre adresse.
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
        let dir = std::env::temp_dir().join(format!("msxb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let base = 0xC123usize;
        let src = format!(
            "        OUTPUT \"b.bin\"\n        ORG 0x{base:X}\n{MSXB_STUB}{}\nmsxb_table:\n",
            crate::asm::MSX2_BMP_DRAW
        );
        std::fs::write(dir.join("b.asm"), src).unwrap();
        let r = std::process::Command::new("sjasmplus")
            .args(["--nologo", "b.asm"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stdout));
        let assembled = std::fs::read(dir.join("b.bin")).unwrap();
        let mut ours = MSXB_CODE.to_vec();
        for &o in &MSXB_RELOC {
            let w = u16::from_le_bytes([ours[o], ours[o + 1]]).wrapping_add(base as u16);
            ours[o..o + 2].copy_from_slice(&w.to_le_bytes());
        }
        assert_eq!(ours, assembled);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
