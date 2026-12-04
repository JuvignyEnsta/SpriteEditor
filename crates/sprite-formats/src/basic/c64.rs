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

/// Sprite exporté.
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Nom (ASCII, minuscules) pour les commentaires.
    pub name: String,
    /// Blocs de 64 octets (un par frame).
    pub frames: Vec<[u8; 64]>,
    /// Couleur propre (`$D027+n`, code 0–15).
    pub color: u8,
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
    /// Sprites multicolores.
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
    let routine = match p.family {
        Family::Vic => None,
        Family::Sys => {
            let mut r = C64B_CODE.to_vec();
            r.extend(routine_table(p.sprites, &first_blocks));
            Some(r)
        }
    };
    let build = |format| text(p, blocks, &bytes, routine.as_deref(), &first_blocks, format);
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
        p.step
    ));
    prog.line("next l:return");
    let (per_hex, per_dec) = (24, 12);
    let per = match format {
        DataFormat::Hex => per_hex,
        DataFormat::Decimal => per_dec,
    };
    let mut streams = Vec::new();
    if let Some(r) = routine {
        streams.push((usize::from(ROUTINE_ADDR), r.to_vec()));
    }
    streams.push((blocks, bytes.to_vec()));
    let mut calls = Vec::new();
    for (addr, data) in &streams {
        let payloads = data_payloads_per_line(data, format, per);
        let first = prog.line(format!("data {}", payloads.len()));
        for pl in &payloads {
            // Minuscules : chiffres hexadécimaux `a`–`f` en PETSCII non
            // décalé (codes 65–70), ce que le décodeur attend.
            prog.line(format!("data {}", pl.to_lowercase()));
        }
        calls.push(format!("a={addr}:z={first}:gosub {loader}"));
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sprites() -> Vec<SpriteData> {
        vec![
            SpriteData {
                name: "a".into(),
                frames: vec![[0xFF; 64], [0x0F; 64]],
                color: 5,
            },
            SpriteData {
                name: "b".into(),
                frames: vec![[0x81; 64]],
                color: 10,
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
        }];
        assert!(program(&params(Family::Vic, &many)).is_err());
        // Plus de 63 sprites.
        let lots: Vec<SpriteData> = (0..64)
            .map(|i| SpriteData {
                name: format!("s{i}"),
                frames: vec![[0; 64]],
                color: 1,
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
        std::fs::write(
            dir.join("b.s"),
            format!("        org $C000\n{C64B_ROUTINE}c64b_table:\n"),
        )
        .unwrap();
        let r = std::process::Command::new(vasm)
            .args(["-quiet", "-Fbin", "-o", "b.bin", "b.s"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        assert_eq!(
            std::fs::read(dir.join("b.bin")).unwrap(),
            C64B_CODE.to_vec()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
