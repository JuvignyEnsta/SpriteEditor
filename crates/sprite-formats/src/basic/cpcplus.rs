//! Amstrad CPC Plus : programmes Locomotive BASIC 1.1 qui pilotent les
//! **sprites matériels de l'ASIC** par `POKE`, sans code machine
//! (famille D, comme `rp6502-basic`).
//!
//! Le programme est lancé depuis le BASIC 1.1 de la cartouche système
//! (`RUN"SPRITES` sur la disquette fournie). Références : `[cpc-asic]`
//! (Arnold V Specs), `[cpcwiki-unlock-asic]` et les deux articles de
//! roudoudou (`[roudoudou-sprites-hard]`, `[roudoudou-anim-hard]`) dans
//! `docs/hardware/verification.md` ; ADR-062.
//!
//! ## Déroulement
//!
//! 1. `MEMORY &3FFF` : le programme, ses variables, ses tableaux **et ses
//!    chaînes** (le tas des chaînes descend depuis `HIMEM`) restent sous
//!    `&4000`. C'est indispensable : tant que la page des registres de
//!    l'ASIC est connectée, les lectures et écritures de `&4000` à `&7FFF`
//!    vont à l'ASIC, plus à la RAM.
//! 2. Déverrouillage : les 17 octets de [`ASIC_UNLOCK`] (`DATA`) envoyés
//!    par `OUT &BC00` (sélection de registre du CRTC), séquence identique à
//!    l'étiquette `deverrouillage` des cartouches `cpcplus-cpr`.
//! 3. `OUT &7F00,&B8` (RMR2 : `101` + `11000`) connecte la page des
//!    registres en `&4000`–`&7FFF`, ROM basse = page 0 de la cartouche
//!    (celle du système, déjà en place) ; `OUT &7F00,&A0` la retire et
//!    laisse la même ROM basse (valeur au démarrage). Établi dans cpcec et
//!    exécuté par `sprite-verify cpcplus-basic` avec la vraie cartouche.
//! 4. Les 16 registres d'agrandissement (`&6004 + 8n`) sont mis à 0
//!    (sprites cachés), la palette des sprites est copiée en `&6422`
//!    (30 octets, `RRRRBBBB` puis `0000GGGG` par couleur), puis les motifs
//!    en `&4000 + &100·n` (256 octets, un pixel par octet).
//! 5. La page est retirée. Deux sous-programmes la reconnectent le temps de
//!    quelques `POKE` : *afficher* (`s`, `f`, `x`, `y` : position de chaque
//!    tuile, `&6000 + 8n` et `&6002 + 8n`, puis agrandissement) et
//!    *cacher* (`s`).
//!
//! ## Frames et méta-sprites
//!
//! Toutes les frames de tous les sprites exportés sont chargées une fois
//! pour toutes dans les 16 sprites de l'ASIC : changer de frame revient à
//! cacher les sprites de l'ancienne (agrandissement 0) et à montrer ceux
//! de la nouvelle, ce qui est instantané, alors que réécrire 256 octets par
//! `POKE` prend environ une seconde. Un méta-sprite (tranche 7) occupe un
//! sprite de l'ASIC par tuile ; la tuile placée en (colonne c, rangée l)
//! est affichée en `x + 16·agrandissement·c`, `y + 16·l` (décalages lus
//! dans les `DATA`). Le total (frames × tuiles) est donc limité à 16.
//!
//! ## Forme des `DATA`
//!
//! Un pixel par chiffre hexadécimal (deux par octet de texte, comme le
//! regroupement de pixels de roudoudou) : 64 pixels, soit 4 rangées d'un
//! sprite, par ligne `DATA "…",somme`. La palette est en octets
//! hexadécimaux (60 chiffres). Chaque ligne porte la somme de ses valeurs ;
//! une ligne altérée est signalée par son numéro.

use super::Program;
use crate::error::FormatError;
use sprite_i18n::{t, tr};

/// Séquence de déverrouillage de l'ASIC : 17 octets envoyés au port de
/// sélection de registre du CRTC (`&BC00`). Le premier doit être non nul,
/// l'avant-dernier (`&CD`) déverrouille ; le dernier est indifférent
/// (`[cpcwiki-unlock-asic]`, Arnold V Specs § 2.11).
pub const ASIC_UNLOCK: [u8; 17] = [
    0xFF, 0x00, 0xFF, 0x77, 0xB3, 0x51, 0xA8, 0xD4, 0x62, 0x39, 0x9C, 0x46, 0x2B, 0x15, 0x8A, 0xCD,
    0xEE,
];

/// Valeur de RMR2 qui connecte la page des registres de l'ASIC en
/// `&4000`–`&7FFF` (ROM basse : page 0 de la cartouche en `&0000`).
pub const RMR2_ASIC_ON: u8 = 0xB8;

/// Valeur de RMR2 qui retire la page des registres (ROM basse : page 0 en
/// `&0000`, état au démarrage).
pub const RMR2_ASIC_OFF: u8 = 0xA0;

/// Nombre de sprites de l'ASIC.
pub const ASIC_SPRITES: usize = 16;

/// Plus grand programme accepté (caractères du texte). Le BASIC range le
/// programme à partir de `&170` ; avec `MEMORY &3FFF`, programme,
/// variables et chaînes doivent tenir sous `&4000`. Le texte rangé
/// (tokenisé) n'est pas plus long que le texte ASCII pour les lignes
/// `DATA`, qui en forment l'essentiel ; on garde 2 Kio pour les variables,
/// les tableaux et le tas des chaînes.
pub const MAX_PROGRAM_LEN: usize = 0x4000 - 0x170 - 0x800;

/// Longueur maximale d'une ligne (tampon de saisie du Locomotive BASIC).
pub const MAX_LINE_LEN: usize = 255;

/// Une tuile : un sprite de l'ASIC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    /// 256 pixels (index 0 à 15), rangée par rangée.
    pub pixels: [u8; 256],
    /// Décalage horizontal par rapport à l'objet, en pixels du mode 2.
    pub dx: u16,
    /// Décalage vertical, en lignes.
    pub dy: u16,
}

/// Un objet (sprite du projet) : ses frames, chacune faite d'une tuile au
/// moins (une seule pour un sprite simple).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    /// Tuiles de chaque frame.
    pub frames: Vec<Vec<Tile>>,
}

/// Exemple : frames du premier objet enchaînées, objet déplacé de gauche à
/// droite et retour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Example {
    /// Largeur du premier objet en pixels du mode 2.
    pub width: u32,
    /// Hauteur en lignes.
    pub height: u32,
    /// Images par seconde.
    pub fps: f32,
    /// Agrandissement horizontal (1, 2 ou 4) : pas du déplacement.
    pub x_mag: u32,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Objets, dans l'ordre des sprites de l'ASIC.
    pub objects: &'a [Object],
    /// Palette des sprites : 30 octets (couleurs 1 à 15), comme le `.pal`
    /// de `cpcplus-asic`.
    pub palette: &'a [u8],
    /// Registre d'agrandissement (`&6004 + 8n`) de toutes les tuiles.
    pub magnification: u8,
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Exemple éventuel.
    pub example: Option<Example>,
    /// Titre (commentaire de tête).
    pub title: &'a str,
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte (fins de ligne `\n`).
    pub text: String,
    /// Sprites de l'ASIC occupés.
    pub sprites: usize,
    /// Ligne du sous-programme *afficher*.
    pub show_line: u32,
    /// Ligne du sous-programme *cacher*.
    pub hide_line: u32,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
    /// Ligne `DATA` de la palette (les motifs suivent).
    pub palette_line: u32,
}

/// Numéros des lignes référencées avant d'être écrites.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Lines {
    show: u32,
    hide: u32,
    hide_tiles: u32,
    error: u32,
    main: u32,
    palette: u32,
}

/// Engendre le programme.
///
/// # Erreurs
/// Aucun objet, frame sans tuile, plus de 16 sprites de l'ASIC (frames ×
/// tuiles), palette qui n'a pas 30 octets, programme trop grand pour
/// rester sous `&4000` ([`MAX_PROGRAM_LEN`]), ligne trop longue, numéros
/// au-delà de 65 535.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    if p.objects.is_empty() || p.objects.iter().any(|o| o.frames.is_empty()) {
        return Err(FormatError::Unsupported(tr!("aucun sprite")));
    }
    if p.objects.iter().flat_map(|o| &o.frames).any(Vec::is_empty) {
        return Err(FormatError::Unsupported(tr!(
            "frame sans tuile : rien à afficher"
        )));
    }
    let sprites: usize = p.objects.iter().flat_map(|o| &o.frames).map(Vec::len).sum();
    if sprites > ASIC_SPRITES {
        return Err(FormatError::Unsupported(tr!(
            "{sprites} sprites de l'ASIC nécessaires (toutes les frames de tous les sprites, une par tuile) : l'ASIC en a 16 ; réduire les frames (--opt frames=a-b) ou les sprites exportés"
        )));
    }
    if p.palette.len() != 30 {
        return Err(FormatError::Unsupported(tr!(
            "palette des sprites de {} octets (30 attendus)",
            p.palette.len()
        )));
    }
    // Deux passes : les numéros des sous-programmes et de la palette ne
    // dépendent que du nombre de lignes, connu après la première.
    let mut lines = Lines::default();
    let mut out = body(p, sprites, lines)?;
    for _ in 0..2 {
        if out.1 == lines {
            break;
        }
        lines = out.1;
        out = body(p, sprites, lines)?;
    }
    let (text, lines, example_line) = out;
    if let Some(l) = text.lines().find(|l| l.len() > MAX_LINE_LEN) {
        return Err(FormatError::Unsupported(tr!(
            "ligne de {} caractères (au plus {MAX_LINE_LEN}) : {l}",
            l.len()
        )));
    }
    check_size(text.len())?;
    Ok(Generated {
        text,
        sprites,
        show_line: lines.show,
        hide_line: lines.hide,
        example_line,
        palette_line: lines.palette,
    })
}

/// Refuse un programme de plus de [`MAX_PROGRAM_LEN`] caractères.
///
/// # Erreurs
/// Programme trop grand.
pub fn check_size(len: usize) -> Result<(), FormatError> {
    if len > MAX_PROGRAM_LEN {
        return Err(FormatError::Unsupported(tr!(
            "programme de {len} caractères : au-delà de {MAX_PROGRAM_LEN}, le BASIC et ses variables pourraient dépasser &3FFF, où la page des registres de l'ASIC masque la RAM ; réduire les frames ou les sprites exportés"
        )));
    }
    Ok(())
}

/// Lignes `DATA` des pixels d'une tuile : 4 lignes de 64 chiffres
/// hexadécimaux (un par pixel) suivis de leur somme.
pub fn tile_payloads(tile: &Tile) -> Vec<String> {
    tile.pixels
        .chunks(64)
        .map(|chunk| {
            let digits: String = chunk
                .iter()
                .map(|&v| char::from(b"0123456789ABCDEF"[usize::from(v & 15)]))
                .collect();
            let sum: u32 = chunk.iter().map(|&v| u32::from(v & 15)).sum();
            format!("\"{digits}\",{sum}")
        })
        .collect()
}

/// Ligne `DATA` de la palette : 30 octets en hexadécimal et leur somme.
pub fn palette_payload(palette: &[u8]) -> String {
    let hex: String = palette.iter().map(|b| format!("{b:02X}")).collect();
    let sum: u32 = palette.iter().map(|&b| u32::from(b)).sum();
    format!("\"{hex}\",{sum}")
}

type Body = (String, Lines, Option<u32>);

fn body(p: &Params<'_>, sprites: usize, l: Lines) -> Result<Body, FormatError> {
    let mut prog = Program::new(p.start, p.step);
    let mut got = Lines::default();
    let on = format!("OUT &7F00,&{RMR2_ASIC_ON:02X}");
    let off = format!("OUT &7F00,&{RMR2_ASIC_OFF:02X}");
    prog.line(format!(
        "' {} - {}",
        p.title,
        t("sprites de l'ASIC par POKE, sans code machine")
    ));
    prog.line(tr!(
        "' Editeur de sprites retro : {sprites} sprite(s) de l'ASIC sur 16 ; a lancer depuis le BASIC 1.1 de la cartouche systeme du CPC Plus"
    ));
    prog.line(tr!(
        "' Afficher : s=sprite:f=frame:x=..:y=..:GOSUB {} (x en pixels du mode 2, y = ligne) ; cacher : s=..:GOSUB {}",
        l.show,
        l.hide
    ));
    prog.line(tr!(
        "' Registres de l'ASIC en &4000-&7FFF : {on} les connecte, {off} les retire ; MEMORY &3FFF garde le BASIC dessous"
    ));
    prog.line(format!("GOTO {}", l.main));
    // Afficher : positions de toutes les tuiles de la frame, puis, si la
    // frame change, l'ancienne est cachée et la nouvelle montrée
    // (agrandissement écrit en dernier).
    got.show = prog.line(format!(
        "{on}:FOR n=b(s,f) TO b(s,f)+t(s,f)-1:p=x+u(n):q=y+o(n):a=&6000+8*n:POKE a,p AND 255:POKE a+1,INT(p/256) AND 255:POKE a+2,q AND 255:POKE a+3,INT(q/256) AND 255:NEXT"
    ));
    prog.line(format!(
        "IF w(s)<>f THEN GOSUB {}:FOR n=b(s,f) TO b(s,f)+t(s,f)-1:POKE &6004+8*n,m:NEXT:w(s)=f",
        l.hide_tiles
    ));
    prog.line(format!("{off}:RETURN"));
    got.hide = prog.line(format!("{on}:GOSUB {}:w(s)=-1:{off}:RETURN", l.hide_tiles));
    got.hide_tiles =
        prog.line("IF w(s)>=0 THEN FOR n=b(s,w(s)) TO b(s,w(s))+t(s,w(s))-1:POKE &6004+8*n,0:NEXT");
    prog.line("RETURN");
    got.error = prog.line(format!(
        "{off}:PRINT\"{}\";{}+l*{}:END",
        super::basic_ascii(t("Erreur dans la ligne DATA")),
        l.palette,
        p.step
    ));
    got.main = prog.line("MEMORY &3FFF:DEFINT a-z:RESTORE");
    prog.line(format!(
        "FOR i=1 TO 17:READ v:OUT &BC00,v:NEXT:' {}",
        t("deverrouille l'ASIC (17 octets vers le CRTC)")
    ));
    prog.line("READ m,k,h,r:DIM w(h-1),e(h-1),b(h-1,r-1),t(h-1,r-1),u(15),o(15)");
    prog.line(
        "n=0:FOR s=0 TO h-1:w(s)=-1:READ e(s):FOR f=0 TO e(s)-1:READ t(s,f):b(s,f)=n:n=n+t(s,f):NEXT:NEXT",
    );
    prog.line("FOR n=0 TO k-1:READ u(n),o(n):NEXT");
    prog.line(format!(
        "{on}:FOR n=0 TO 15:POKE &6004+8*n,0:NEXT:' {}",
        t("registres connectes, 16 sprites caches")
    ));
    prog.line(format!(
        "READ d$,c:z=0:FOR i=0 TO 29:v=VAL(\"&\"+MID$(d$,2*i+1,2)):POKE &6422+i,v:z=z+v:NEXT:l=0:IF z<>c THEN GOSUB {}",
        l.error
    ));
    // Motifs : un chiffre hexadécimal par pixel ; ASC - 48, moins 7 pour
    // A-F (vrai vaut -1 en Locomotive BASIC).
    prog.line("FOR n=0 TO k-1:a=&4000+256*n:FOR j=0 TO 3:READ d$,c:z=0");
    prog.line("FOR i=1 TO 64:v=ASC(MID$(d$,i,1))-48:v=v+7*(v>9):POKE a,v:a=a+1:z=z+v:NEXT");
    prog.line(format!("l=1+4*n+j:IF z<>c THEN GOSUB {}", l.error));
    prog.line(format!(
        "NEXT:NEXT:{off}:' {}",
        t("registres retires ; sprites caches jusqu'au premier affichage")
    ));
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let w = ex.width.min(640);
        let x0 = ((640 - w) / 2) & !1;
        let y0 = 200u32.saturating_sub(ex.height) / 2;
        let delay = (300.0 / ex.fps.max(0.5)).round() as u32;
        example_line = Some(prog.line(format!(
            "MODE 1:BORDER 0:INK 0,0:s=0:f=0:x={x0}:y={y0}:d={}",
            2 * ex.x_mag
        )));
        let loop_at = prog.line(format!(
            "GOSUB {}:f=(f+1) MOD e(0):x=x+d:IF x<0 OR x>{} THEN d=-d:x=x+2*d",
            l.show,
            640 - w
        ));
        prog.line(format!("t!=TIME+{delay}:WHILE TIME<t!:WEND:GOTO {loop_at}"));
    }
    // DATA : déverrouillage, en-tête, frames, décalages, palette, motifs.
    let unlock: Vec<String> = ASIC_UNLOCK.iter().map(u8::to_string).collect();
    prog.line(format!("DATA {}", unlock.join(",")));
    let max_frames = p.objects.iter().map(|o| o.frames.len()).max().unwrap_or(1);
    prog.line(format!(
        "DATA {},{sprites},{},{max_frames}",
        p.magnification,
        p.objects.len()
    ));
    for o in p.objects {
        let mut values = vec![o.frames.len().to_string()];
        values.extend(o.frames.iter().map(|f| f.len().to_string()));
        for chunk in values.chunks(17) {
            prog.line(format!("DATA {}", chunk.join(",")));
        }
    }
    let tiles: Vec<&Tile> = p.objects.iter().flat_map(|o| &o.frames).flatten().collect();
    let offsets: Vec<String> = tiles.iter().map(|t| format!("{},{}", t.dx, t.dy)).collect();
    for chunk in offsets.chunks(8) {
        prog.line(format!("DATA {}", chunk.join(",")));
    }
    got.palette = prog.line(format!("DATA {}", palette_payload(p.palette)));
    for tile in &tiles {
        for payload in tile_payloads(tile) {
            prog.line(format!("DATA {payload}"));
        }
    }
    if prog.last_number().unwrap_or(0) > 65535 {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de 65 535 : réduire --opt pas ou --opt ligne"
        )));
    }
    Ok((prog.text(), got, example_line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(seed: u8, dx: u16, dy: u16) -> Tile {
        let mut pixels = [0u8; 256];
        for (i, p) in pixels.iter_mut().enumerate() {
            *p = ((i as u8).wrapping_mul(7).wrapping_add(seed)) % 16;
        }
        Tile { pixels, dx, dy }
    }

    fn palette() -> Vec<u8> {
        (0..30u8).map(|i| i.wrapping_mul(9)).collect()
    }

    fn params<'a>(objects: &'a [Object], pal: &'a [u8], ex: Option<Example>) -> Params<'a> {
        Params {
            objects,
            palette: pal,
            magnification: 0x09,
            start: 10,
            step: 10,
            example: ex,
            title: "test - CPC Plus",
        }
    }

    #[test]
    fn unlock_sequence_matches_cartridges() {
        // Même séquence que l'étiquette `deverrouillage` des cartouches.
        let asm = crate::asm::cpcplus_example_cpr("d.asp", "p.pal", "e.cpr", 0, 200, 80, 5);
        let db: Vec<String> = ASIC_UNLOCK.iter().map(|b| format!("0x{b:02X}")).collect();
        assert!(asm.contains(&format!("db {}", db.join(", "))));
    }

    #[test]
    fn payloads_are_one_digit_per_pixel() {
        let t = tile(3, 0, 0);
        let lines = tile_payloads(&t);
        assert_eq!(lines.len(), 4);
        let first = &lines[0];
        let digits = &first[1..65];
        assert_eq!(digits.len(), 64);
        for (c, &v) in digits.chars().zip(&t.pixels[..64]) {
            assert_eq!(c.to_digit(16), Some(u32::from(v)));
        }
        let sum: u32 = t.pixels[..64].iter().map(|&v| u32::from(v)).sum();
        assert!(first.ends_with(&format!("\",{sum}")));
        // Palette : octets tels quels (RRRRBBBB puis 0000GGGG).
        let pal = crate::native::cpcplus::encode_palette(&[
            sprite_core::HwColor(0),
            sprite_core::HwColor(0xF0A),
            sprite_core::HwColor(0x0F0),
        ]);
        assert_eq!(palette_payload(&pal), "\"FA00000F\",265");
    }

    #[test]
    fn program_layout() {
        let objects = [Object {
            frames: vec![vec![tile(1, 0, 0)], vec![tile(2, 0, 0)]],
        }];
        let pal = palette();
        let g = program(&params(
            &objects,
            &pal,
            Some(Example {
                width: 32,
                height: 16,
                fps: 10.0,
                x_mag: 2,
            }),
        ))
        .unwrap();
        assert_eq!(g.sprites, 2);
        let text = &g.text;
        assert!(text.contains("MEMORY &3FFF:DEFINT a-z"));
        assert!(text.contains("OUT &7F00,&B8:FOR n=0 TO 15:POKE &6004+8*n,0:NEXT"));
        assert!(text.contains("DATA 255,0,255,119,179,81,168,212,98,57,156,70,43,21,138,205,238"));
        assert!(text.contains("\nDATA 9,2,1,2\n") || text.contains(" DATA 9,2,1,2\n"));
        assert!(text.contains(" DATA 2,1,1\n"));
        assert!(text.contains(" DATA 0,0,0,0\n"));
        assert!(text.contains(&format!("\n{} OUT &7F00,&B8:FOR n=b(s,f)", g.show_line)));
        assert!(text.contains(&format!("\n{} OUT &7F00,&B8:GOSUB", g.hide_line)));
        assert!(text.contains(&format!("GOSUB {} (x en pixels", g.show_line)));
        assert!(text.contains(&format!("{}+l*10:END", g.palette_line)));
        assert!(text.contains(&format!("\n{} DATA \"", g.palette_line)));
        // 4 lignes de motif par sprite après la palette.
        let after: Vec<&str> = text
            .lines()
            .skip_while(|l| !l.starts_with(&format!("{} ", g.palette_line)))
            .skip(1)
            .collect();
        assert_eq!(after.len(), 8);
        let ex = g.example_line.unwrap();
        assert!(text.contains(&format!(
            "\n{ex} MODE 1:BORDER 0:INK 0,0:s=0:f=0:x=304:y=92:d=4"
        )));
        assert!(text.contains("x>608 THEN"));
        assert!(text.contains("t!=TIME+30:"));
        assert!(
            text.lines()
                .all(|l| l.len() <= MAX_LINE_LEN && l.is_ascii())
        );
        // Numérotation cohérente : chaque GOSUB/GOTO vise une ligne existante.
        let numbers: Vec<u32> = text
            .lines()
            .filter_map(|l| l.split(' ').next()?.parse().ok())
            .collect();
        for l in text.lines() {
            for part in l.split("GOSUB ").skip(1).chain(l.split("GOTO ").skip(1)) {
                let n: u32 = part
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
                    .parse()
                    .unwrap();
                assert!(numbers.contains(&n), "{l}");
            }
        }
    }

    #[test]
    fn meta_sprite_offsets_and_limits() {
        let frame: Vec<Tile> = (0..3).map(|i| tile(i, 32 * u16::from(i), 0)).collect();
        let objects = [Object {
            frames: vec![frame.clone()],
        }];
        let pal = palette();
        let g = program(&params(&objects, &pal, None)).unwrap();
        assert_eq!(g.sprites, 3);
        assert!(g.text.contains(" DATA 0,0,32,0,64,0\n"));
        assert!(g.example_line.is_none());
        // 17 sprites : refus.
        let big = [Object {
            frames: vec![frame.clone(); 6],
        }];
        let err = program(&params(&big, &pal, None)).unwrap_err().to_string();
        assert!(err.contains("18"), "{err}");
        // Palette incomplète, frame vide : refus.
        assert!(program(&params(&objects, &pal[..28], None)).is_err());
        let empty = [Object {
            frames: vec![vec![]],
        }];
        assert!(program(&params(&empty, &pal, None)).is_err());
        // Taille : la limite garde le BASIC sous &4000.
        assert!(check_size(MAX_PROGRAM_LEN).is_ok());
        assert!(check_size(MAX_PROGRAM_LEN + 1).is_err());
        // 16 sprites (le plus grand programme possible) : bien sous la limite.
        let full = [Object {
            frames: vec![(0..16).map(|i| tile(i, 0, 0)).collect()],
        }];
        let g = program(&params(&full, &pal, None)).unwrap();
        assert!(g.text.len() < 8000, "{}", g.text.len());
    }
}
