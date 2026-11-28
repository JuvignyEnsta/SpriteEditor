//! Amstrad CPC : programmes Locomotive BASIC qui affichent les sprites
//! (familles A, `CALL`, et B, RSX `|SPRITE`).
//!
//! Le programme charge en mémoire, par des lignes `DATA` à somme de
//! contrôle, un **binaire Z80** (préambule [`CPCB_STUB`] + routines
//! `cpc_draw_masked` et `cpc_scr_addr` de [`crate::asm::CPC_DRAW_MASKED`]),
//! une table des sprites et les frames au format `cpc-linear` masqué.
//!
//! Disposition en mémoire, à partir de l'adresse de base `B` :
//!
//! | Adresse | Contenu |
//! |---|---|
//! | `B` | `JP` installation de la RSX `\|SPRITE` (KL LOG EXT, `&BCD1`) : `CALL B` |
//! | `B + 3` | point d'entrée `CALL B+3,s,x,y,f` (et cible de `\|SPRITE,s,x,y,f`) |
//! | `B + 218` | table : nombre de sprites, puis 8 octets par sprite : adresse de la frame 0 (2), taille d'une frame (2), nombre de frames, largeur en octets, hauteur, décalage points → octets (1, 2 ou 3 pour les modes 0, 1, 2) |
//! | ensuite | frames (masque, donnée par octet, lignes consécutives) |
//!
//! Paramètres (convention `CALL`/RSX du firmware : `A` = nombre, `IX` →
//! liste, dernier paramètre en `IX+0`) : `s` = n° de sprite, `x` = abscisse
//! en points du mode, `y` = ligne (0 en haut), `f` = n° de frame. Un appel
//! avec un autre nombre de paramètres, un n° hors table, ou un sprite qui
//! sortirait de l'écran (la routine ne découpe pas) ne dessine rien.
//! Registres : `IY` préservé ; registres auxiliaires et interruptions non
//! touchés (le firmware en a besoin).
//!
//! Le binaire est relogeable : [`CPCB_CODE`] est assemblé en `ORG 0`, et les
//! 8 opérandes absolus listés dans [`CPCB_RELOC`] reçoivent l'adresse de
//! base. Le test `blob_matches_sjasmplus` compare le résultat à
//! l'assemblage de [`CPCB_STUB`] par sjasmplus à une autre adresse.

use super::{DataFormat, Program, data_payloads};
use crate::error::FormatError;

/// Source sjasmplus du préambule (à assembler avant
/// [`crate::asm::CPC_DRAW_MASKED`], puis l'étiquette `cpcb_table`).
pub const CPCB_STUB: &str = r#"; cpcb : point d'entrée BASIC des sprites CPC (familles A et B).
cpcb_install:                   ; +0 : CALL base : installe la RSX |SPRITE
        jp cpcb_do_install
cpcb_call:                      ; +3 : CALL base+3,s,x,y,f (ou |SPRITE,s,x,y,f)
        cp 4                    ; A = nombre de paramètres
        ret nz
        push iy
        ld a,(ix+7)             ; octets forts de s et de f : 0
        or (ix+1)
        jr nz,.fin
        ld a,(ix+6)             ; n° de sprite
        ld hl,cpcb_table
        cp (hl)
        jr nc,.fin
        inc hl
        ld e,a
        ld d,0
        ex de,hl
        add hl,hl
        add hl,hl
        add hl,hl               ; 8 × n°
        add hl,de               ; fiche du sprite
        push hl
        pop iy
        ld a,(ix+0)             ; n° de frame
        cp (iy+4)
        jr nc,.fin
        ld l,(iy+0)
        ld h,(iy+1)             ; données de la frame 0
        or a
        jr z,.adresse
        ld e,(iy+2)
        ld d,(iy+3)             ; taille d'une frame
        ld b,a
.mul:   add hl,de
        djnz .mul
.adresse:
        push hl                 ; données de la frame
        ld l,(ix+4)
        ld h,(ix+5)             ; x en points du mode
        ld b,(iy+7)             ; décalage points -> octets (1, 2 ou 3)
.div:   srl h
        rr l
        djnz .div
        ld a,h
        or (ix+3)               ; colonne < 256 et y < 256
        jr nz,.rejet
        ld a,l
        add a,(iy+5)
        jr c,.rejet
        cp 81                   ; colonne + largeur <= 80
        jr nc,.rejet
        ld a,(ix+2)
        add a,(iy+6)
        jr c,.rejet
        cp 201                  ; ligne + hauteur <= 200
        jr nc,.rejet
        ld e,l
        ld d,(ix+2)
        call cpc_scr_addr
        ld b,(iy+6)
        ld c,(iy+5)
        pop ix
        call cpc_draw_masked
        jr .fin
.rejet: pop hl
.fin:   pop iy
        ret
cpcb_do_install:
        ld bc,cpcb_rsx
        ld hl,cpcb_work
        jp 0xBCD1               ; KL LOG EXT
cpcb_rsx:
        dw cpcb_names
        jp cpcb_call
cpcb_names:
        db "SPRIT","E"+0x80,0
cpcb_work:
        ds 4
"#;

/// Octets du binaire assemblé en `ORG 0` (préambule et routines), sans la
/// table : sjasmplus 1.21, source [`CPCB_STUB`] + `CPC_DRAW_MASKED`.
pub const CPCB_CODE: [u8; 218] = [
    0xC3, 0x84, 0x00, 0xFE, 0x04, 0xC0, 0xFD, 0xE5, 0xDD, 0x7E, 0x07, 0xDD, 0xB6, 0x01, 0x20, 0x71,
    0xDD, 0x7E, 0x06, 0x21, 0xDA, 0x00, 0xBE, 0x30, 0x68, 0x23, 0x5F, 0x16, 0x00, 0xEB, 0x29, 0x29,
    0x29, 0x19, 0xE5, 0xFD, 0xE1, 0xDD, 0x7E, 0x00, 0xFD, 0xBE, 0x04, 0x30, 0x54, 0xFD, 0x6E, 0x00,
    0xFD, 0x66, 0x01, 0xB7, 0x28, 0x0A, 0xFD, 0x5E, 0x02, 0xFD, 0x56, 0x03, 0x47, 0x19, 0x10, 0xFD,
    0xE5, 0xDD, 0x6E, 0x04, 0xDD, 0x66, 0x05, 0xFD, 0x46, 0x07, 0xCB, 0x3C, 0xCB, 0x1D, 0x10, 0xFA,
    0x7C, 0xDD, 0xB6, 0x03, 0x20, 0x2A, 0x7D, 0xFD, 0x86, 0x05, 0x38, 0x24, 0xFE, 0x51, 0x30, 0x20,
    0xDD, 0x7E, 0x02, 0xFD, 0x86, 0x06, 0x38, 0x18, 0xFE, 0xC9, 0x30, 0x14, 0x5D, 0xDD, 0x56, 0x02,
    0xCD, 0xBE, 0x00, 0xFD, 0x46, 0x06, 0xFD, 0x4E, 0x05, 0xDD, 0xE1, 0xCD, 0x9D, 0x00, 0x18, 0x01,
    0xE1, 0xFD, 0xE1, 0xC9, 0x01, 0x8D, 0x00, 0x21, 0x99, 0x00, 0xC3, 0xD1, 0xBC, 0x92, 0x00, 0xC3,
    0x03, 0x00, 0x53, 0x50, 0x52, 0x49, 0x54, 0xC5, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC5, 0xE5, 0x41,
    0x7E, 0xDD, 0xA6, 0x00, 0xDD, 0xB6, 0x01, 0x77, 0xDD, 0x23, 0xDD, 0x23, 0x23, 0x10, 0xF1, 0xE1,
    0x7C, 0xC6, 0x08, 0x67, 0x30, 0x04, 0x11, 0x50, 0xC0, 0x19, 0xC1, 0x10, 0xE0, 0xC9, 0x7A, 0xE6,
    0xF8, 0x6F, 0x26, 0x00, 0x29, 0x44, 0x4D, 0x29, 0x29, 0x09, 0x7A, 0xE6, 0x07, 0x87, 0x87, 0x87,
    0xF6, 0xC0, 0x84, 0x67, 0x7D, 0x83, 0x6F, 0xD0, 0x24, 0xC9,
];

/// Positions des opérandes absolus (mots petit-boutistes) de [`CPCB_CODE`]
/// auxquels ajouter l'adresse de base : `JP` d'installation, adresse de la
/// table, `CALL cpc_scr_addr`, `CALL cpc_draw_masked`, `LD BC`/`LD HL` de
/// l'installation, mot du nom de la RSX, `JP` de la RSX.
pub const CPCB_RELOC: [usize; 8] = [1, 20, 113, 124, 133, 136, 141, 144];

/// Adresse limite haute (exclue) du bloc : `HIMEM` du firmware avec AMSDOS
/// (`&A67B`, inclus).
pub const HIMEM: u32 = 0xA67C;

/// Données d'un sprite pour le binaire.
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Frames encodées (`cpc-linear` masqué), toutes de même taille.
    pub frames: Vec<Vec<u8>>,
    /// Largeur en octets.
    pub width_bytes: u8,
    /// Hauteur en lignes.
    pub height: u8,
    /// Décalage points → octets (1, 2, 3 pour les modes 0, 1, 2).
    pub shift: u8,
}

/// Taille du binaire complet (code, table, frames).
pub fn blob_len(sprites: &[SpriteData]) -> usize {
    CPCB_CODE.len()
        + 1
        + 8 * sprites.len()
        + sprites
            .iter()
            .map(|s| s.frames.iter().map(Vec::len).sum::<usize>())
            .sum::<usize>()
}

/// Binaire complet relogé en `base`.
///
/// # Erreurs
/// Plus de 255 sprites ou frames, frame de plus de 65 535 octets, bloc qui
/// dépasse 64 Kio.
pub fn blob(base: u16, sprites: &[SpriteData]) -> Result<Vec<u8>, FormatError> {
    if sprites.len() > 255 || sprites.iter().any(|s| s.frames.len() > 255) {
        return Err(FormatError::Unsupported(
            "plus de 255 sprites ou de 255 frames par sprite".into(),
        ));
    }
    let len = blob_len(sprites);
    if usize::from(base) + len > 0x1_0000 {
        return Err(FormatError::Unsupported(format!(
            "bloc de {len} octets en &{base:04X} : dépasse 64 Kio"
        )));
    }
    let mut out = CPCB_CODE.to_vec();
    for &at in &CPCB_RELOC {
        let v = u16::from_le_bytes([out[at], out[at + 1]]).wrapping_add(base);
        out[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }
    out.push(sprites.len() as u8);
    let mut data_at = usize::from(base) + CPCB_CODE.len() + 1 + 8 * sprites.len();
    for s in sprites {
        let frame_len = s.frames.first().map_or(0, Vec::len);
        let frame_len = u16::try_from(frame_len).map_err(|_| {
            FormatError::Unsupported(format!("frame de {frame_len} octets (65 535 au plus)"))
        })?;
        out.extend_from_slice(&(data_at as u16).to_le_bytes());
        out.extend_from_slice(&frame_len.to_le_bytes());
        out.extend([s.frames.len() as u8, s.width_bytes, s.height, s.shift]);
        data_at += usize::from(frame_len) * s.frames.len();
    }
    for s in sprites {
        for f in &s.frames {
            out.extend_from_slice(f);
        }
    }
    Ok(out)
}

/// Famille de programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// A : `CALL base+3,s,x,y,f`.
    Call,
    /// B : `CALL base` (installation), puis `|SPRITE,s,x,y,f`.
    Rsx,
}

/// Exemple d'animation ajouté au programme.
#[derive(Debug, Clone)]
pub struct Example {
    /// Mode écran (0, 1, 2).
    pub mode: u8,
    /// Couleurs firmware (0–26) des encres 0, 1, …
    pub inks: Vec<u32>,
    /// Largeur du premier sprite en points du mode.
    pub width: u32,
    /// Hauteur du premier sprite.
    pub height: u32,
    /// Frames du premier sprite.
    pub frames: u32,
    /// Images par seconde de l'animation.
    pub fps: f32,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Famille.
    pub family: Family,
    /// Adresse de base imposée (sinon la plus haute sous `HIMEM`).
    pub base: Option<u16>,
    /// Premier numéro de ligne et pas.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Forme des `DATA` imposée (sinon la plus compacte).
    pub data: Option<DataFormat>,
    /// Exemple d'animation (sinon chargement seul).
    pub example: Option<Example>,
    /// Sprites.
    pub sprites: &'a [SpriteData],
    /// Commentaire de tête (projet, mode).
    pub title: &'a str,
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte du programme (fins de ligne `\n`).
    pub text: String,
    /// Forme retenue pour les `DATA`.
    pub data: DataFormat,
    /// Taille du texte avec l'autre forme (comparaison d'empreinte).
    pub other_len: usize,
    /// Adresse de base.
    pub base: u16,
    /// Taille du binaire chargé.
    pub blob_len: usize,
    /// Premier numéro de ligne du programme d'exemple (s'il y en a un).
    pub example_line: Option<u32>,
}

/// Engendre le programme Locomotive BASIC.
///
/// # Erreurs
/// Bloc trop gros pour tenir entre le programme et `HIMEM`, adresse
/// imposée qui recouvre le programme, numéros de ligne au-delà de 65 535.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let len = blob_len(p.sprites) as u32;
    let base = match p.base {
        Some(b) => u32::from(b),
        None => {
            HIMEM.checked_sub(len).ok_or_else(|| {
                FormatError::Unsupported(format!("bloc de {len} octets : trop gros pour le CPC"))
            })? & !0xFF
        }
    };
    let base16 = u16::try_from(base)
        .map_err(|_| FormatError::Unsupported(format!("adresse &{base:X} hors mémoire")))?;
    let bytes = blob(base16, p.sprites)?;
    let build = |format: DataFormat| -> Result<(String, Option<u32>), FormatError> {
        text(p, base16, &bytes, format)
    };
    let (hex, hex_ex) = build(DataFormat::Hex)?;
    let (dec, dec_ex) = build(DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.len() <= dec.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let (text, other_len, example_line) = match chosen {
        DataFormat::Hex => (hex, dec.len(), hex_ex),
        DataFormat::Decimal => (dec, hex.len(), dec_ex),
    };
    // Le programme (en mémoire à partir de &170) ne doit pas atteindre le
    // bloc : marge de 2 Kio pour les variables et la pile du BASIC.
    let program_end = 0x170 + text.len() as u32 + 0x800;
    if base < program_end {
        return Err(FormatError::Unsupported(format!(
            "le bloc de {len} octets en &{base:04X} recouvrirait le programme BASIC (environ {} octets) : réduire le nombre de frames ou de sprites, ou choisir --opt adresse=",
            text.len()
        )));
    }
    if base + len > HIMEM && p.base.is_some() {
        return Err(FormatError::Unsupported(format!(
            "le bloc &{base:04X}–&{:04X} dépasse HIMEM (&A67B avec AMSDOS)",
            base + len - 1
        )));
    }
    Ok(Generated {
        text,
        data: chosen,
        other_len,
        base: base16,
        blob_len: len as usize,
        example_line,
    })
}

/// Texte du programme pour une forme de `DATA`.
fn text(
    p: &Params<'_>,
    base: u16,
    bytes: &[u8],
    format: DataFormat,
) -> Result<(String, Option<u32>), FormatError> {
    let mut prog = Program::new(p.start, p.step);
    let family = match p.family {
        Family::Call => "famille A, CALL",
        Family::Rsx => "famille B, RSX |SPRITE",
    };
    prog.line(format!("' {} ({family})", p.title));
    prog.line(format!(
        "' Editeur de sprites retro : routine et donnees en &{base:04X} ({} octets)",
        bytes.len()
    ));
    match p.family {
        Family::Call => prog.line(format!(
            "' Afficher : CALL &{:04X},sprite,x,y,frame (x en points du mode, y = ligne)",
            base.wrapping_add(3)
        )),
        Family::Rsx => prog.line(
            "' Afficher : |SPRITE,sprite,x,y,frame (x en points du mode, y = ligne)".to_owned(),
        ),
    };
    prog.line(format!("MEMORY &{:04X}", base.wrapping_sub(1)));
    prog.line("DEFINT c,i,k,l,s,v");
    let payloads = data_payloads(bytes, format);
    // Les DATA suivent le chargeur (5 lignes) et l'exemple éventuel : leur
    // premier numéro n'est connu qu'à la fin ; on réserve la ligne RESTORE.
    let restore_at = prog.line(String::new());
    let decode = match format {
        DataFormat::Hex => "FOR l=1 TO n:READ d$,c:s=0:FOR i=1 TO LEN(d$) STEP 2:v=VAL(\"&\"+MID$(d$,i,2)):POKE a,v:a=a+1:s=s+v:NEXT".to_owned(),
        DataFormat::Decimal => {
            "FOR l=1 TO n:READ k:s=0:FOR i=1 TO k:READ v:POKE a,v:a=a+1:s=s+v:NEXT:READ c".to_owned()
        }
    };
    prog.line(decode);
    let check_at = prog.line(String::new());
    prog.line("NEXT");
    if p.family == Family::Rsx {
        prog.line(format!("CALL &{base:04X}:' installe |SPRITE"));
    }
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let screen_w = [160u32, 320, 640][usize::from(ex.mode.min(2))];
        let ppb = [2u32, 4, 8][usize::from(ex.mode.min(2))];
        let x = ((screen_w.saturating_sub(ex.width)) / 2) / ppb * ppb;
        let y = (200u32.saturating_sub(ex.height)) / 2;
        // Fenêtre texte qui couvre le sprite (CLS #1 efface la frame
        // précédente) : colonnes de caractères de 8 points du mode.
        let (cols, chr_px) = ([20u32, 40, 80][usize::from(ex.mode.min(2))], 8u32);
        let left = x / chr_px + 1;
        let right = ((x + ex.width).div_ceil(chr_px)).min(cols);
        let top = y / 8 + 1;
        let bottom = (y + ex.height).div_ceil(8).min(25);
        let inks: Vec<String> = ex
            .inks
            .iter()
            .enumerate()
            .map(|(i, c)| format!("INK {i},{c}"))
            .collect();
        example_line = Some(prog.line(format!(
            "MODE {}:BORDER {}:{}",
            ex.mode,
            ex.inks.first().copied().unwrap_or(0),
            inks.join(":")
        )));
        prog.line(format!(
            "x={x}:y={y}:WINDOW #1,{left},{right},{top},{bottom}:PAPER #1,0"
        ));
        let delay = (300.0 / ex.fps.max(0.5)).round() as u32;
        let show = match p.family {
            Family::Call => format!("CALL &{:04X},0,x,y,f", base.wrapping_add(3)),
            Family::Rsx => "|SPRITE,0,x,y,f".to_owned(),
        };
        let loop_at = prog.next_number();
        prog.line(format!(
            "FOR f=0 TO {}:CLS #1:{show}:t!=TIME+{delay}:WHILE TIME<t!:WEND:NEXT",
            ex.frames.saturating_sub(1)
        ));
        prog.line(format!("GOTO {loop_at}"));
    }
    let data_first = prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    if prog.last_number().unwrap_or(0) > 65535 {
        return Err(FormatError::Unsupported(
            "numéros de ligne au-delà de 65 535 : réduire --opt pas ou --opt ligne".into(),
        ));
    }
    // Lignes réservées : RESTORE et contrôle (numéro de la ligne DATA fautive).
    let mut text = prog.text();
    text = text.replacen(
        &format!("{restore_at} \n"),
        &format!("{restore_at} a=&{base:04X}:RESTORE {data_first}:READ n\n"),
        1,
    );
    text = text.replacen(
        &format!("{check_at} \n"),
        &format!(
            "{check_at} IF s<>c THEN PRINT\"Erreur dans la ligne DATA\";{data_first}+l*{}:END\n",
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
            frames: vec![vec![0x00, 0x88, 0x0F, 0x40], vec![0x0F, 0x10, 0x00, 0xFF]],
            width_bytes: 1,
            height: 2,
            shift: 2,
        }
    }

    #[test]
    fn blob_layout_and_relocation() {
        let s = [sprite()];
        let b = blob(0x9000, &s).unwrap();
        assert_eq!(b.len(), 218 + 1 + 8 + 8);
        // JP installation relogé : &9000 + &84.
        assert_eq!(&b[0..3], &[0xC3, 0x84, 0x90]);
        // LD HL,table = &9000 + 218.
        assert_eq!(&b[20..22], &(0x9000u16 + 218).to_le_bytes());
        // Table : 1 sprite, frame 0 en &9000 + 227, 4 octets, 2 frames, 1, 2, 2.
        assert_eq!(b[218], 1);
        assert_eq!(&b[219..221], &(0x9000u16 + 227).to_le_bytes());
        assert_eq!(&b[221..227], &[4, 0, 2, 1, 2, 2]);
        assert_eq!(&b[227..231], &[0x00, 0x88, 0x0F, 0x40]);
    }

    #[test]
    fn program_loader_and_example() {
        let s = [sprite()];
        let ex = Example {
            mode: 1,
            inks: vec![1, 24, 20, 6],
            width: 4,
            height: 2,
            frames: 2,
            fps: 10.0,
        };
        let g = program(&Params {
            family: Family::Rsx,
            base: None,
            start: 10,
            step: 10,
            data: None,
            example: Some(ex),
            sprites: &s,
            title: "test",
        })
        .unwrap();
        assert_eq!(g.base, ((HIMEM - g.blob_len as u32) & !0xFF) as u16);
        assert_eq!(g.data, DataFormat::Hex);
        assert!(g.text.len() < g.other_len);
        assert!(g.text.contains(&format!("MEMORY &{:04X}", g.base - 1)));
        assert!(
            g.text
                .contains(&format!("CALL &{:04X}:' installe |SPRITE", g.base))
        );
        assert!(g.text.contains("|SPRITE,0,x,y,f"));
        assert!(g.text.contains("RESTORE "));
        assert!(!g.text.contains("\n \n"));
        // Adresse imposée qui recouvre le programme : refus.
        let err = program(&Params {
            family: Family::Call,
            base: Some(0x0400),
            start: 10,
            step: 10,
            data: Some(DataFormat::Decimal),
            example: None,
            sprites: &s,
            title: "t",
        });
        assert!(err.is_err());
    }

    /// Le binaire relogé est identique à l'assemblage du source par
    /// sjasmplus à la même adresse (si sjasmplus est installé).
    #[test]
    fn blob_matches_sjasmplus() {
        let Ok(out) = std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
        else {
            eprintln!("sjasmplus absent : binaire non comparé");
            return;
        };
        let _ = out;
        let dir = std::env::temp_dir().join(format!("cpcb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = format!(
            "        OUTPUT \"b.bin\"\n        ORG 0x8765\n{CPCB_STUB}{}\ncpcb_table:\n",
            crate::asm::CPC_DRAW_MASKED
        );
        std::fs::write(dir.join("b.asm"), src).unwrap();
        let r = std::process::Command::new("sjasmplus")
            .args(["--nologo", "b.asm"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stdout));
        let assembled = std::fs::read(dir.join("b.bin")).unwrap();
        let ours = blob(0x8765, &[]).unwrap();
        assert_eq!(&ours[..CPCB_CODE.len()], &assembled[..]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
