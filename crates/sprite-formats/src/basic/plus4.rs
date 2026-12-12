//! Commodore Plus/4, C16 et C116 : programmes **BASIC 3.5** qui affichent
//! les sprites sur l'écran bitmap du TED **sans code machine**
//! (`plus4-basic`, ADR-077).
//!
//! Le programme est livré en texte (convention petcat, minuscules) et en
//! `.prg` tokenisé ([`crate::native::plus4_prg`], chargé en `$1001`). Les
//! règles ci-dessous ont été relevées dans VICE 3.7.1 (`xplus4`, ROM
//! BASIC 318006-01 et noyau 318004-03 de l'utilisateur) par les sondes de
//! `sprite-verify plus4-basic` (section `[ted-basic]` de
//! `docs/hardware/verification.md`) :
//!
//! - `GRAPHIC 1` (haute résolution) ou `GRAPHIC 3` (multicolore) réserve
//!   `$1800–$3FFF` : matrice de luminance en `$1800` (`$FF14` = `$18`),
//!   matrice de couleur en `$1C00`, bitmap en `$2000` (`$FF12` = `$C8`).
//!   Sur le Plus/4, le texte du programme est **déplacé** de `$1001` en
//!   `$4001` (le programme en cours continue) et la fin du BASIC reste en
//!   `$FD00`. Sur le C16 et le C116 (16 Ko), le programme **reste** en
//!   `$1001` et la fin du BASIC descend de `$3FF6` à `$1800` : **2 047
//!   octets** pour le programme, ses variables, ses tableaux et ses chaînes ;
//! - l'écran texte (`$0800–$0FFF` : attributs et caractères) n'est pas
//!   affiché en `GRAPHIC 1` ou `3` ; le programme y range ses données ;
//! - `COLOR n,c,l` écrit `l × 16 + (c − 1)` : couleur 1 à 16 = teinte 0 à
//!   15, luminance 0 à 7, soit exactement le code du profil. `COLOR 0` règle
//!   `$FF15` (paire `00` du multicolore), `COLOR 3` règle `$FF16` (paire
//!   `11`), `COLOR 4` la bordure (`$FF19`) ; `COLOR 1` et `COLOR 2` ne sont
//!   que des couleurs de tracé (« bit à 1 » / paire `01`, paire `10`) ;
//! - `DEC("0A")` vaut 10, `TI` avance de 60 par seconde ; `PEEK` et `POKE`
//!   atteignent la RAM au-delà de `$8000` (Plus/4) ; une variable simple
//!   occupe 7 octets, un tableau `5 + 2 × dimensions` octets d'en-tête plus
//!   5 octets par nombre, une chaîne 2 octets de plus que son texte.
//!
//! ## Technique : table en RAM et `POKE` masqués
//!
//! Au lancement, le programme décode les lignes `DATA` (une par cellule,
//! 20 octets en hexadécimal et leur somme de contrôle) dans une **table** en
//! RAM hors de la mémoire des variables : `$0800` (écran texte, 2 048
//! octets au plus, option `memoire=16`, C16 et Plus/4), ou le haut de la
//! mémoire du Plus/4 sous `$FD00`, réservé en abaissant la fin du BASIC
//! (`POKE 55`, `POKE 56`, `CLR` ; option `memoire=64`). Chaque cellule y
//! occupe **20 octets** : 8 octets de masque, 8 octets de données (lignes 0
//! à 7, comme `plus4-bitmap`), puis `lum_and, lum_or, col_and, col_or` ;
//! cellules de gauche à droite et de haut en bas, frames à la suite, sprites
//! à la suite, puis les tampons de fond.
//!
//! Le sous-programme *afficher* (sprite `S`, frame `F`, cellule `C`, `R`)
//! fait, pour chaque cellule, `POKE A,(PEEK(A) AND masque) OR donnée` sur
//! ses 8 octets du bitmap (`$2000 + 320 × ligne + 8 × colonne`), puis la même
//! opération sur son octet de luminance (`$1800 + 40 × ligne + colonne`) et
//! de couleur (`+ $400`) : l'écran obtenu est celui du modèle
//! [`crate::native::plus4::Screen::draw`]. Positionnement à la **cellule**.
//! Un appel hors de l'écran (sprite qui dépasserait la colonne 39 ou la
//! ligne 24, frame ou sprite inexistant) ne dessine rien.
//!
//! **Fonds** (option `fonds`, 0 à 16 tampons) : avec `T` = tampon, les 8
//! octets de bitmap et les 2 attributs de chaque cellule couverte sont
//! copiés dans la table avant l'affichage ; *restaurer* (`T`) les remet.
//!
//! `SSHAPE`/`GSHAPE` (formes en chaînes, au pixel) ont été essayés et
//! écartés (ADR-077) : les formes resteraient en double dans la mémoire du
//! BASIC (chaînes et `DATA`), `GSHAPE` réécrit les attributs de chaque
//! cellule touchée (couleurs de `COLOR`) et n'est guère plus rapide.

use super::Program;
use super::c64::c64_text;
use crate::error::FormatError;
use crate::native::plus4::{CELL_BYTES, Plus4Mode};
use crate::native::plus4_prg;
use sprite_i18n::{t, tr};
use std::collections::BTreeSet;

/// Longueur maximale d'une ligne de programme à l'écran (numéro compris) :
/// deux lignes de 40 colonnes de l'éditeur d'écran.
pub const MAX_LINE_LEN: usize = 80;

/// Début de la table en `memoire=16` : écran texte, non affiché en
/// `GRAPHIC 1` ou `3`.
pub const TEXT_TABLE: u16 = 0x0800;

/// Taille de l'écran texte (`$0800–$0FFF`).
pub const TEXT_TABLE_SIZE: usize = 0x0800;

/// Fin de la mémoire du BASIC du Plus/4 (exclue).
pub const PLUS4_TOP: usize = 0xFD00;

/// Début du texte du programme sur le Plus/4 après `GRAPHIC`.
pub const PLUS4_BASIC: usize = 0x4001;

/// Octets du BASIC d'un C16 après `GRAPHIC` (`$1001–$17FF`).
pub const C16_LIMIT: usize = 0x1800 - 0x1001;

/// Marge pour les chaînes (`H$` lu dans `DATA`, temporaires de `MID$`),
/// les variables créées par l'utilisateur et la pile des expressions.
const MARGIN: usize = 128;

/// Mémoire de la machine visée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    /// 16 Ko (C16, C116 ; le programme tourne aussi sur un Plus/4) : après
    /// `GRAPHIC`, le BASIC dispose de `$1001–$17FF` ; table en `$0800`.
    C16,
    /// 64 Ko (Plus/4 seulement) : après `GRAPHIC`, `$4001–$FCFF`, table en
    /// haut de cette zone.
    Plus4,
}

impl Memory {
    /// Choix de l'option `memoire` : `16`, `64` ou `auto` (défaut, rendu
    /// `None` : 16 Ko si le programme y tient, sinon 64 Ko ; voir
    /// [`program_auto`]).
    ///
    /// # Erreurs
    /// Autre valeur.
    pub fn from_option(v: Option<&str>) -> Result<Option<Self>, FormatError> {
        match v.map(str::trim) {
            None | Some("auto") => Ok(None),
            Some("16") => Ok(Some(Memory::C16)),
            Some("64") => Ok(Some(Memory::Plus4)),
            Some(v) => Err(FormatError::Unsupported(tr!(
                "option memoire : « {v} » (auto, 16 ou 64 attendu)"
            ))),
        }
    }
}

/// Un sprite : cellules et frames au format `plus4-bitmap`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteData {
    /// Colonnes et lignes de cellules.
    pub cells: (u32, u32),
    /// Frames encodées par [`crate::native::plus4::encode_frame`].
    pub frames: Vec<Vec<u8>>,
}

impl SpriteData {
    /// Cellules par frame.
    pub fn cell_count(&self) -> usize {
        (self.cells.0 * self.cells.1) as usize
    }
}

/// Octets d'une frame `plus4-bitmap` dans l'ordre de la table : pour chaque
/// cellule, ses 16 octets de bitmap (masque puis données) suivis de ses 4
/// attributs.
///
/// ```
/// use sprite_formats::basic::plus4::table_bytes;
/// // Une cellule : 8 de masque, 8 de données, 4 d'attributs (inchangée).
/// let frame: Vec<u8> = (0..20).collect();
/// assert_eq!(table_bytes(&frame, 1), frame);
/// // Deux cellules : bitmaps 0–31 puis attributs 32–39.
/// let frame: Vec<u8> = (0..40).collect();
/// let t = table_bytes(&frame, 2);
/// assert_eq!(&t[16..20], &[32, 33, 34, 35]);
/// assert_eq!(&t[20..22], &[16, 17]);
/// ```
pub fn table_bytes(frame: &[u8], cells: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(CELL_BYTES * cells);
    for k in 0..cells {
        out.extend_from_slice(frame.get(16 * k..16 * k + 16).unwrap_or(&[]));
        let attr = 16 * cells + 4 * k;
        out.extend_from_slice(frame.get(attr..attr + 4).unwrap_or(&[]));
    }
    out
}

/// Exemple : frames du premier sprite enchaînées au centre de l'écran,
/// sprite déplacé d'une cellule par frame entre les bords s'il y a un
/// tampon de fond pour l'effacer ; une touche rend le mode texte.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Example {
    /// Images par seconde.
    pub fps: f32,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Mode bitmap.
    pub mode: Plus4Mode,
    /// Registres `$FF15` et `$FF16` (codes TED ; multicolore).
    pub shared: (u8, u8),
    /// Sprites.
    pub sprites: &'a [SpriteData],
    /// Tampons de fond (0 à 16).
    pub slots: u8,
    /// Mémoire visée.
    pub memory: Memory,
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Exemple éventuel.
    pub example: Option<Example>,
    /// Titre (ASCII, minuscules).
    pub title: &'a str,
}

/// Mémoire occupée (octets), estimation prudente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryUse {
    /// Texte du programme tokenisé (liens et fin compris).
    pub program: usize,
    /// Variables simples (7 octets chacune).
    pub variables: usize,
    /// Tableaux (en-têtes et éléments).
    pub arrays: usize,
    /// Marge (chaînes, variables de l'utilisateur, pile).
    pub margin: usize,
    /// Octets disponibles pour le BASIC après `GRAPHIC` (et la réservation
    /// de la table en `memoire=64`).
    pub limit: usize,
    /// Octets de la table (sprites et tampons).
    pub table: usize,
    /// Place disponible pour la table.
    pub table_limit: usize,
}

impl MemoryUse {
    /// Total estimé dans la mémoire du BASIC.
    pub fn total(&self) -> usize {
        self.program + self.variables + self.arrays + self.margin
    }
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte (minuscules, convention petcat ; fins de ligne `\n`).
    pub text: String,
    /// Programme tokenisé (`.prg`, adresse de chargement `$1001` comprise).
    pub prg: Vec<u8>,
    /// Ligne du sous-programme *afficher*.
    pub show_line: u32,
    /// Ligne du sous-programme *restaurer* (`None` sans tampon).
    pub restore_line: Option<u32>,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
    /// Ligne `END` du programme sans exemple (fin du chargement).
    pub end_line: Option<u32>,
    /// Adresse de la table.
    pub table: u16,
    /// Adresse de la frame 0 de chaque sprite dans la table.
    pub sprite_addresses: Vec<u16>,
    /// Adresse du premier tampon de fond (les suivants tous les
    /// `slot_bytes` octets).
    pub slots_address: u16,
    /// Taille d'un tampon (20 octets par cellule du plus grand sprite, au
    /// format d'une cellule de sprite : masque nul).
    pub slot_bytes: usize,
    /// Mémoire estimée.
    pub memory: MemoryUse,
    /// Mémoire visée.
    pub target: Memory,
}

/// Lignes référencées avant d'être écrites.
#[derive(Debug, Clone, Copy, Default)]
struct Lines {
    show: u32,
    restore: u32,
    main: u32,
    first_cell: u32,
    end: Option<u32>,
    example: Option<u32>,
}

/// Disposition de la table.
struct Layout {
    table: usize,
    sprites: Vec<usize>,
    slots: usize,
    slot_bytes: usize,
    used: usize,
}

fn layout(p: &Params<'_>, table: usize) -> Layout {
    let mut at = table;
    let mut sprites = Vec::new();
    for s in p.sprites {
        sprites.push(at);
        at += CELL_BYTES * s.cell_count() * s.frames.len();
    }
    let slot_bytes = CELL_BYTES
        * p.sprites
            .iter()
            .map(SpriteData::cell_count)
            .max()
            .unwrap_or(0);
    let slots = at;
    at += usize::from(p.slots) * slot_bytes;
    Layout {
        table,
        sprites,
        slots,
        slot_bytes,
        used: at - table,
    }
}

/// Engendre le programme.
///
/// ```
/// use sprite_formats::basic::plus4::{Memory, Params, SpriteData, program};
/// use sprite_formats::native::plus4::Plus4Mode;
/// // Une cellule opaque de 8×8 : masque nul, données, attributs.
/// let mut frame = vec![0u8; 8];
/// frame.extend([0xFF, 0x81, 0x81, 0x81, 0x81, 0x81, 0x81, 0xFF]);
/// frame.extend([0x88, 0x51, 0x00, 0x26]);
/// let sprites = [SpriteData { cells: (1, 1), frames: vec![frame] }];
/// let g = program(&Params {
///     mode: Plus4Mode::Hires, shared: (0, 0), sprites: &sprites, slots: 1,
///     memory: Memory::C16, start: 10, step: 10, example: None, title: "demo",
/// })?;
/// assert!(g.text.contains("graphic 1,1"));
/// assert!(g.text.lines().all(|l| l.len() <= 80));
/// assert!(g.memory.total() <= g.memory.limit);
/// assert_eq!(g.table, 0x0800);
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
///
/// # Erreurs
/// Aucun sprite ou frame, sprite plus grand que l'écran, frame tronquée,
/// tampons hors de 0–16, numéros de ligne au-delà de 63 999, ligne de plus
/// de 80 caractères, programme ou table qui ne tient pas dans la mémoire
/// visée.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    if p.sprites.is_empty() || p.sprites.iter().any(|s| s.frames.is_empty()) {
        return Err(FormatError::Unsupported(tr!("aucun sprite")));
    }
    if p.slots > 16 {
        return Err(FormatError::Unsupported(tr!(
            "option fonds : {} hors de 0–16",
            p.slots
        )));
    }
    for (n, s) in p.sprites.iter().enumerate() {
        let (cw, ch) = s.cells;
        if cw == 0 || ch == 0 || cw > 40 || ch > 25 {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} ({cw}×{ch} cellules) : hors de l'écran de 40×25 cellules"
            )));
        }
        if s.frames
            .iter()
            .any(|f| f.len() < CELL_BYTES * s.cell_count())
        {
            return Err(FormatError::Corrupt(tr!(
                "sprite {n} : frame tronquée ({} octets attendus)",
                CELL_BYTES * s.cell_count()
            )));
        }
    }
    // Table : $0800 (16 Ko), ou sous $FD00 à une limite de page (64 Ko).
    let size = layout(p, 0).used;
    let (table, table_limit, limit) = match p.memory {
        Memory::C16 => (usize::from(TEXT_TABLE), TEXT_TABLE_SIZE, C16_LIMIT),
        Memory::Plus4 => {
            let start = PLUS4_TOP.saturating_sub(size) & !0xFF;
            (start, PLUS4_TOP - start, start.saturating_sub(PLUS4_BASIC))
        }
    };
    let lay = layout(p, table);
    let (text, lines) = text(p, &lay)?;
    if let Some(l) = text.lines().find(|l| l.len() > MAX_LINE_LEN) {
        return Err(FormatError::Unsupported(tr!(
            "ligne de {} caractères (au plus {MAX_LINE_LEN}) : {l}",
            l.len()
        )));
    }
    let prg = plus4_prg::tokenize(&text)?;
    let memory = memory_use(p, &prg, limit, lay.used, table_limit)?;
    if memory.table > memory.table_limit {
        return Err(FormatError::Unsupported(tr!(
            "{} octets de données et de tampons : au-delà des {} octets de l'écran texte ($0800–$0FFF) ; réduire les frames (--opt frames=a-b), les sprites, leur taille ou les tampons (--opt fonds), ou viser le Plus/4 (--opt memoire=64)",
            memory.table,
            memory.table_limit
        )));
    }
    if memory.total() > memory.limit {
        return Err(FormatError::Unsupported(match p.memory {
            Memory::C16 => tr!(
                "programme de {} octets (texte {}, variables et tableaux {}, marge {}) : au-delà des {} octets du BASIC d'un C16 après GRAPHIC ; réduire les frames (--opt frames=a-b), les sprites, leur taille ou les tampons (--opt fonds), ou viser le Plus/4 (--opt memoire=64)",
                memory.total(),
                memory.program,
                memory.variables + memory.arrays,
                memory.margin,
                memory.limit
            ),
            Memory::Plus4 => tr!(
                "programme de {} octets et table de {} octets : au-delà des {} octets du BASIC d'un Plus/4 après GRAPHIC ; réduire les frames (--opt frames=a-b), les sprites, leur taille ou les tampons (--opt fonds)",
                memory.total(),
                memory.table,
                PLUS4_TOP - PLUS4_BASIC
            ),
        }));
    }
    Ok(Generated {
        text,
        prg,
        show_line: lines.show,
        restore_line: (p.slots > 0).then_some(lines.restore),
        example_line: lines.example,
        end_line: lines.end,
        table: lay.table as u16,
        sprite_addresses: lay.sprites.iter().map(|&a| a as u16).collect(),
        slots_address: lay.slots as u16,
        slot_bytes: lay.slot_bytes,
        memory,
        target: p.memory,
    })
}

/// Texte d'une cellule dans sa ligne `DATA` : `g` pour `$00`, `h` pour
/// `$FF` (fréquents : masques, pixels transparents), sinon deux chiffres
/// hexadécimaux en minuscules.
///
/// ```
/// use sprite_formats::basic::plus4::cell_payload;
/// assert_eq!(cell_payload(&[0x00, 0xFF, 0x0A, 0x81]), "gh0a81");
/// ```
pub fn cell_payload(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            0x00 => "g".to_owned(),
            0xFF => "h".to_owned(),
            b => format!("{b:02x}"),
        })
        .collect()
}

/// Engendre le programme pour la mémoire demandée ou, avec `None`, pour un
/// C16 (16 Ko) s'il y tient, sinon pour un Plus/4 (64 Ko) : le champ
/// `memory` de `p` est alors ignoré. Le résultat dit la mémoire retenue
/// ([`Generated::target`]).
///
/// # Erreurs
/// Celles de [`program`] (pour le Plus/4 si aucune mémoire ne convient).
pub fn program_auto(p: &Params<'_>, memory: Option<Memory>) -> Result<Generated, FormatError> {
    match memory {
        Some(m) => program(&Params {
            memory: m,
            ..p.clone()
        }),
        None => program(&Params {
            memory: Memory::C16,
            ..p.clone()
        })
        .or_else(|_| {
            program(&Params {
                memory: Memory::Plus4,
                ..p.clone()
            })
        }),
    }
}

/// Libellé du mode (commentaire de tête).
fn mode_label(mode: Plus4Mode) -> &'static str {
    match mode {
        Plus4Mode::Hires => t("haute resolution 320x200"),
        Plus4Mode::Multicolor => t("multicolore 160x200"),
    }
}

/// Arguments de `COLOR` d'un code TED : `couleur,luminance` (couleur =
/// teinte + 1 ; le noir, teinte 0, est pris en luminance 0).
///
/// ```
/// use sprite_formats::basic::plus4::color_args;
/// assert_eq!(color_args(0x42), "3,4");
/// ```
pub fn color_args(code: u8) -> String {
    let hue = code & 0x0F;
    let lum = if hue == 0 { 0 } else { (code >> 4) & 7 };
    format!("{},{lum}", hue + 1)
}

/// Couleurs de tracé avant `GRAPHIC n,1` : `COLOR 1` = blanc luminance 5
/// (`$51`, « bit à 1 », paire `01`), `COLOR 0` (haute résolution) ou
/// `COLOR 2` (multicolore) = bleu luminance 2 (`$26`). Elles fixent les
/// attributs de l'écran effacé sous les sprites.
pub const CLEAR_COLORS: (u8, u8) = (0x51, 0x26);

/// Texte du programme ; deux passes (numéros des lignes référencées avant
/// d'être écrites).
fn text(p: &Params<'_>, lay: &Layout) -> Result<(String, Lines), FormatError> {
    let first = body(p, lay, Lines::default())?;
    body(p, lay, first.1)
}

fn body(p: &Params<'_>, lay: &Layout, l: Lines) -> Result<(String, Lines), FormatError> {
    let mut prog = Program::new(p.start, p.step);
    let mut got = Lines::default();
    let ns = p.sprites.len();
    let nt = usize::from(p.slots);
    let frames: usize = p.sprites.iter().map(|s| s.frames.len()).sum();
    let gmode = match p.mode {
        Plus4Mode::Hires => 1,
        Plus4Mode::Multicolor => 3,
    };
    // Textes traduits : minuscules, sans caractère étranger au PETSCII de
    // petcat (`c64_text`), longueurs bornées pour rester sous 80 colonnes.
    prog.line(format!("rem {}", c64_text(p.title, 70)));
    let target = match p.memory {
        Memory::C16 => t("c16, c116 et plus/4"),
        Memory::Plus4 => t("plus/4 (64 ko)"),
    };
    prog.line(format!(
        "rem {}",
        c64_text(
            &tr!(
                "{}, {ns} sprite(s), {frames} frame(s), {target}",
                mode_label(p.mode)
            ),
            70
        )
    ));
    let call = match nt {
        0 => String::new(),
        1 => "t=0:".to_owned(),
        _ => format!("t=0-{}:", nt - 1),
    };
    prog.line(format!(
        "rem {} : s=..:f=..:c=0-39:r=0-24:{call}gosub {}",
        c64_text(t("afficher"), 12),
        l.show
    ));
    if nt > 0 {
        prog.line(format!(
            "rem {} : t=..:gosub {}",
            c64_text(t("restaurer le fond"), 30),
            l.restore
        ));
    }
    prog.line(format!("goto {}", l.main));
    // Afficher : contrôles, adresses, tampon éventuel, puis boucle de tracé
    // `draw`, qui sauve d'abord chaque cellule dans le tampon si `g` ≠ 0,
    // au format d'une cellule de sprite : octets de bitmap en +8, ancienne
    // luminance en +17, ancienne couleur en +19 ; masque et ET des attributs
    // restent nuls (tampons mis à zéro au lancement). *Restaurer* trace le
    // tampon avec `g` = 0.
    got.show = prog.line("if s<0 or s>=ns or f<0 or c<0 or r<0 then return");
    prog.line("if f>=e(s) or c+w(s)>40 or r+h(s)>25 then return");
    prog.line(format!(
        "u=w(s):v=h(s):a=8192+320*r+8*c:q=6144+40*r+c{}",
        if nt > 0 { ":g=0" } else { "" }
    ));
    if nt > 0 {
        prog.line(format!(
            "if t>=0 and t<nt then o(t)=s+1:x(t)=c:y(t)=r:g={}+{}*t",
            lay.slots, lay.slot_bytes
        ));
    }
    prog.line("m=b(s)+20*u*v*f");
    let draw = if nt > 0 {
        prog.line("for i=1 to v:for j=1 to u:for k=0 to 7:if g then poke g+k+8,peek(a+k)")
    } else {
        prog.line("for i=1 to v:for j=1 to u:for k=0 to 7")
    };
    prog.line("poke a+k,(peek(a+k)and peek(m+k))or peek(m+k+8):next");
    if nt > 0 {
        prog.line("if g then poke g+17,peek(q):poke g+19,peek(q+1024):g=g+20");
    }
    prog.line("poke q,(peek(q)and peek(m+16))or peek(m+17)");
    prog.line("poke q+1024,(peek(q+1024)and peek(m+18))or peek(m+19)");
    prog.line("m=m+20:a=a+8:q=q+1:next:a=a+320-8*u:q=q+40-u:next:return");
    if nt > 0 {
        got.restore = prog.line("if t<0 or t>=nt then return");
        prog.line("if o(t)=0 then return");
        prog.line(format!(
            "g=o(t)-1:o(t)=0:m={}+{}*t:u=w(g):v=h(g):g=0",
            lay.slots, lay.slot_bytes
        ));
        prog.line(format!(
            "a=8192+320*y(t)+8*x(t):q=6144+40*y(t)+x(t):goto {draw}"
        ));
    }
    // Programme principal : écran, réservation de la table, tables, données.
    let mut colors = vec![
        "color 4,1,0".to_owned(),
        format!("color 1,{}", color_args(CLEAR_COLORS.0)),
    ];
    match p.mode {
        Plus4Mode::Hires => colors.push(format!("color 0,{}", color_args(CLEAR_COLORS.1))),
        Plus4Mode::Multicolor => {
            colors.push(format!("color 2,{}", color_args(CLEAR_COLORS.1)));
            colors.push(format!("color 0,{}", color_args(p.shared.0)));
            colors.push(format!("color 3,{}", color_args(p.shared.1)));
        }
    }
    got.main = prog.line(format!("{}:graphic {gmode},1", colors.join(":")));
    if p.memory == Memory::Plus4 {
        prog.line(format!(
            "poke 55,0:poke 56,{}:clr:rem {}",
            lay.table >> 8,
            c64_text(
                &tr!("fin du basic abaissee : table en ${:04x}", lay.table),
                40
            )
        ));
    }
    let n1 = ns - 1;
    let mut dims = format!("ns={ns}:nt={nt}:dim w({n1}),h({n1}),e({n1}),b({n1})");
    if nt > 0 {
        let t1 = nt - 1;
        dims.push_str(&format!(",o({t1}),x({t1}),y({t1})"));
    }
    prog.line(dims);
    if nt > 0 {
        prog.line(format!(
            "for a={} to {}:poke a,0:next",
            lay.slots,
            lay.slots + nt * lay.slot_bytes - 1
        ));
    }
    prog.line(format!(
        "a={}:for s=0 to ns-1:read w(s),h(s),e(s):b(s)=a",
        lay.table
    ));
    prog.line("a=a+20*w(s)*h(s)*e(s):next");
    let cells: usize = p
        .sprites
        .iter()
        .map(|s| s.cell_count() * s.frames.len())
        .sum();
    // Chargement : une ligne DATA par cellule ; une somme fausse arrête le
    // programme en nommant la ligne.
    prog.line(format!(
        "a={}:for u=1 to {cells}:read h$,p:z=0:i=1:for k=0 to 19",
        lay.table
    ));
    prog.line("v$=mid$(h$,i,1):i=i+1:v=-(v$=\"h\")*255");
    prog.line("if v$<\"g\" then v=dec(v$+mid$(h$,i,1)):i=i+1");
    let check = prog.next_number();
    let error = check + 2 * p.step;
    prog.line(format!("poke a+k,v:z=z+v:next:a=a+20:if z<>p then {error}"));
    prog.line(format!("next:goto {}", error + p.step));
    prog.line(format!(
        "graphic 0:scnclr:print \"{}\";{}+(u-1)*{}:end",
        c64_text(t("erreur data ligne"), 30),
        l.first_cell,
        p.step
    ));
    if let Some(ex) = p.example {
        got.example = Some(example(&mut prog, p, ex, l));
    } else {
        got.end = Some(prog.line("end"));
    }
    // DATA : table des sprites, puis une ligne par cellule.
    for s in p.sprites {
        prog.line(format!(
            "data {},{},{}",
            s.cells.0,
            s.cells.1,
            s.frames.len()
        ));
    }
    got.first_cell = prog.next_number();
    for s in p.sprites {
        for f in &s.frames {
            for cell in table_bytes(f, s.cell_count()).chunks(CELL_BYTES) {
                let sum: u32 = cell.iter().map(|&b| u32::from(b)).sum();
                prog.line(format!("data \"{}\",{sum}", cell_payload(cell)));
            }
        }
    }
    if prog.last_number().unwrap_or(0) > plus4_prg::MAX_LINE {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de 63 999 : réduire --opt pas ou --opt ligne"
        )));
    }
    Ok((prog.text(), got))
}

/// Lignes de l'exemple ; rend la première.
fn example(prog: &mut Program, p: &Params<'_>, ex: Example, l: Lines) -> u32 {
    let s = &p.sprites[0];
    let (cw, ch) = s.cells;
    let c0 = (40 - cw) / 2;
    let r0 = (25 - ch) / 2;
    let nt = usize::from(p.slots);
    // Déplacement d'une cellule par frame s'il y a de la place et un tampon
    // pour effacer.
    let d0 = u32::from(40 - cw >= 2 && nt > 0);
    let delay = (60.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
    let first = prog.line(format!(
        "s=0:f=0:c={c0}:r={r0}:d={d0}:{}rem {}",
        if nt > 0 { "t=0:" } else { "" },
        c64_text(t("exemple"), 20)
    ));
    // Décor : bande pleine (couleur 1) à mi-hauteur du sprite, pour voir le
    // masque.
    let y_mid = 8 * r0 + 4 * ch;
    prog.line(format!(
        "box 1,0,{},{},{},0,1",
        y_mid - 2,
        40 * p.mode.cell_width() - 1,
        y_mid + 1
    ));
    let lp = if nt > 0 {
        prog.line(format!(
            "gosub {}:gosub {}:f=f+1:if f>=e(0) then f=0",
            l.restore, l.show
        ))
    } else {
        // Sans tampon, l'exemple reste en place : chaque frame est posée
        // sur la précédente (masque compris).
        prog.line(format!("gosub {}:f=f+1:if f>=e(0) then f=0", l.show))
    };
    prog.line("z=ti:c=c+d:if c<0 or c+w(0)>40 then d=-d:c=c+2*d");
    let wait = prog.next_number();
    prog.line(format!("if ti-z<{delay} then {wait}"));
    prog.line(format!("get k$:if k$=\"\" then {lp}"));
    prog.line("graphic 0:scnclr:end");
    first
}

/// Noms des variables simples et des tableaux d'un programme tokenisé :
/// suites de lettres et de chiffres hors chaînes, `REM` et `DATA` (deux
/// premiers caractères significatifs, `$` compris ; `(` marque un tableau).
///
/// ```
/// use sprite_formats::basic::plus4::variables;
/// use sprite_formats::native::plus4_prg::tokenize;
/// let (s, a) = variables(&tokenize("10 ab=1:dim q(3)\n")?);
/// assert!(s.contains("AB") && a.contains("Q"));
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
pub fn variables(prg: &[u8]) -> (BTreeSet<String>, BTreeSet<String>) {
    const REM: u8 = 0x8F;
    const DATA: u8 = 0x83;
    let mut scalars = BTreeSet::new();
    let mut arrays = BTreeSet::new();
    let mut i = 2;
    while i + 4 <= prg.len() {
        if prg[i] == 0 && prg[i + 1] == 0 {
            break;
        }
        i += 4;
        let mut quote = false;
        let mut data = false;
        while i < prg.len() && prg[i] != 0 {
            let b = prg[i];
            if b == b'"' {
                quote = !quote;
            }
            if quote || (data && b != b':') {
                i += 1;
                continue;
            }
            data = false;
            if b == REM {
                while i < prg.len() && prg[i] != 0 {
                    i += 1;
                }
                break;
            }
            if b == DATA {
                data = true;
                i += 1;
                continue;
            }
            if b.is_ascii_uppercase() {
                let start = i;
                while i < prg.len() && (prg[i].is_ascii_uppercase() || prg[i].is_ascii_digit()) {
                    i += 1;
                }
                let mut name: String = prg[start..i]
                    .iter()
                    .take(2)
                    .map(|&c| char::from(c))
                    .collect();
                if prg.get(i) == Some(&b'$') {
                    name.push('$');
                    i += 1;
                }
                if prg.get(i) == Some(&b'(') {
                    arrays.insert(name);
                } else {
                    scalars.insert(name);
                }
                continue;
            }
            if b.is_ascii_digit() || b == b'.' {
                while i < prg.len() && (prg[i].is_ascii_digit() || prg[i] == b'.') {
                    i += 1;
                }
                continue;
            }
            i += 1;
        }
        i += 1;
    }
    (scalars, arrays)
}

/// Mémoire occupée (voir [`MemoryUse`]).
fn memory_use(
    p: &Params<'_>,
    prg: &[u8],
    limit: usize,
    table: usize,
    table_limit: usize,
) -> Result<MemoryUse, FormatError> {
    let (mut scalars, arrays) = variables(prg);
    // Variables réservées (horloge, état…) : sans place en mémoire.
    for reserved in ["TI", "TI$", "ST", "DS", "DS$", "ER", "EL"] {
        scalars.remove(reserved);
    }
    let ns = p.sprites.len();
    let nt = usize::from(p.slots);
    // Contrôle : les tableaux du texte sont bien ceux comptés ici.
    let mut expected: BTreeSet<String> = ["W", "H", "E", "B"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let mut array_bytes = 4 * (7 + 5 * ns);
    if nt > 0 {
        expected.extend(["O", "X", "Y"].iter().map(|s| (*s).to_owned()));
        array_bytes += 3 * (7 + 5 * nt);
    }
    if arrays != expected {
        return Err(FormatError::Unsupported(tr!(
            "tableaux du programme inattendus (erreur interne) : {:?}",
            arrays
        )));
    }
    Ok(MemoryUse {
        program: prg.len() - 2,
        variables: 7 * scalars.len(),
        arrays: array_bytes,
        margin: MARGIN,
        limit,
        table,
        table_limit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::plus4::{Screen, cells, encode_frame};
    use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
    use sprite_hardware::model::default_palette;
    use sprite_hardware::{ColorContext, find_mode};

    /// Sprite `mode_id` de taille `size` et `frames` frames, pixels
    /// `f(x, y, frame)` (index de palette, `None` = transparent).
    fn sprite(
        mode_id: &str,
        size: Size,
        frames: usize,
        f: impl Fn(i32, i32, usize) -> Option<u32>,
    ) -> SpriteData {
        let (_, m) = find_mode("plus4", mode_id).unwrap();
        let mut p = Project::new("t", "plus4", mode_id, default_palette(m), size, 0).unwrap();
        for _ in 1..frames {
            p.sheets[0].sprites[0].animations[0]
                .duplicate_frame(0)
                .unwrap();
        }
        let mode = Plus4Mode::from_mode_id(mode_id).unwrap();
        let mut out = Vec::new();
        for k in 0..frames {
            let fr = SpriteRef::new(0, 0).anim(0).frame(k);
            let frame = p.frame_mut(fr).unwrap();
            for pt in size.rect().points() {
                match f(pt.x, pt.y, k) {
                    Some(v) => frame.paint(pt, Ink::Color(v), Transparency::Mask),
                    None => frame.paint(pt, Ink::Erase, Transparency::Mask),
                };
            }
            let ctx = ColorContext::for_sprite(m, &p, &p.sheets[0].sprites[0]);
            out.push(encode_frame(mode, &ctx, p.frame(fr).unwrap()).unwrap());
        }
        SpriteData {
            cells: cells(mode, size),
            frames: out,
        }
    }

    fn params<'a>(mode: Plus4Mode, sprites: &'a [SpriteData]) -> Params<'a> {
        Params {
            mode,
            shared: (0x00, 0x71),
            sprites,
            slots: 1,
            memory: Memory::C16,
            start: 10,
            step: 10,
            example: Some(Example { fps: 8.0 }),
            title: "demo",
        }
    }

    /// La table, appliquée comme le sous-programme *afficher* (8 octets de
    /// bitmap puis 2 attributs par cellule), donne l'écran du modèle.
    #[test]
    fn table_reproduces_the_screen_model() {
        for (mode_id, w) in [("sw-hires", 24), ("sw-multicolor", 12)] {
            let mode = Plus4Mode::from_mode_id(mode_id).unwrap();
            let s = sprite(mode_id, Size::new(w, 13), 1, |x, y, _| {
                if (x + 2 * y) % 5 == 0 {
                    None
                } else if y < 8 {
                    Some(3 + (x as u32 / mode.cell_width()))
                } else {
                    Some(40)
                }
            });
            let frame = &s.frames[0];
            let mut want =
                Screen::filled([0xAA, 0x55, 0x0F, 0xF0, 1, 2, 4, 8], 0x25, 0x16, 0, 0x71);
            let mut got = want.clone();
            want.draw(frame, s.cells.0, s.cells.1, 5, 3).unwrap();
            let table = table_bytes(frame, s.cell_count());
            let mut m = 0;
            for r in 0..s.cells.1 {
                for c in 0..s.cells.0 {
                    let a = (320 * (3 + r) + 8 * (5 + c)) as usize;
                    for k in 0..8 {
                        got.bitmap[a + k] = (got.bitmap[a + k] & table[m + k]) | table[m + k + 8];
                    }
                    let q = (40 * (3 + r) + 5 + c) as usize;
                    got.lum[q] = (got.lum[q] & table[m + 16]) | table[m + 17];
                    got.col[q] = (got.col[q] & table[m + 18]) | table[m + 19];
                    m += 20;
                }
            }
            assert_eq!(got, want, "{mode_id}");
        }
    }

    #[test]
    fn program_lines_tokens_and_memory() {
        for (mode_id, w) in [("sw-hires", 16), ("sw-multicolor", 8)] {
            let mode = Plus4Mode::from_mode_id(mode_id).unwrap();
            let s = [sprite(mode_id, Size::new(w, 16), 2, |x, y, k| {
                ((x + y + k as i32) % 4 != 0).then_some(2 + (x as u32 % 2))
            })];
            for slots in [0, 1, 3] {
                for memory in [None, Some(Memory::Plus4)] {
                    let mut pp = params(mode, &s);
                    pp.slots = slots;
                    let g = program_auto(&pp, memory).unwrap_or_else(|e| panic!("{e}"));
                    assert!(
                        g.text.lines().all(|l| l.len() <= MAX_LINE_LEN),
                        "{}",
                        g.text
                    );
                    assert_eq!(g.prg, plus4_prg::tokenize(&g.text).unwrap());
                    assert_eq!(&g.prg[..2], &[0x01, 0x10]);
                    let gm = if mode == Plus4Mode::Hires { 1 } else { 3 };
                    assert!(g.text.contains(&format!("graphic {gm},1")));
                    assert_eq!(g.restore_line.is_some(), slots > 0);
                    assert!(g.memory.total() <= g.memory.limit, "{:?}", g.memory);
                    assert!(g.memory.table <= g.memory.table_limit, "{:?}", g.memory);
                    // Une ligne DATA par cellule.
                    let cells = g.text.lines().filter(|l| l.contains(" data \"")).count();
                    assert_eq!(cells, 2 * 4);
                    let (scalars, _) = variables(&g.prg);
                    assert!(scalars.iter().all(|v| v.len() <= 3), "{scalars:?}");
                    assert_eq!(usize::from(g.slots_address), usize::from(g.table) + 160);
                    assert_eq!(g.slot_bytes, 80);
                    match g.target {
                        Memory::C16 => assert_eq!(g.table, 0x0800),
                        Memory::Plus4 => {
                            assert_eq!(usize::from(g.table) % 256, 0);
                            assert!(usize::from(g.table) + g.memory.table <= PLUS4_TOP);
                            let poke = format!("poke 56,{}:clr", g.table >> 8);
                            assert!(g.text.contains(&poke));
                        }
                    }
                }
            }
        }
    }

    /// Projet par défaut (16×16, 2 frames) : avec exemple et un tampon, il
    /// faut le Plus/4 ; sans eux, il tient dans un C16.
    #[test]
    fn default_project_memory_choice() {
        let s = [sprite("sw-hires", Size::new(16, 16), 2, |_, _, _| Some(5))];
        let mut pp = params(Plus4Mode::Hires, &s);
        let g = program_auto(&pp, None).unwrap();
        assert_eq!(g.target, Memory::Plus4);
        assert!(g.text.contains("plus/4 (64 ko)"));
        pp.slots = 0;
        pp.example = None;
        let g = program_auto(&pp, None).unwrap();
        assert_eq!(g.target, Memory::C16, "{:?}", g.memory);
        assert!(g.memory.total() <= C16_LIMIT);
        assert!(g.text.contains("c16, c116 et plus/4"));
    }

    #[test]
    fn variables_are_read_from_the_tokens() {
        let prg = plus4_prg::tokenize(
            "10 ab=1:c$=\"xy\":dim q(3),r$(2):rem zz\n20 data 1,\"aa\":print nt;ns:u(1,2)=peek(5)\n",
        )
        .unwrap();
        let (s, a) = variables(&prg);
        assert_eq!(s.into_iter().collect::<Vec<_>>(), ["AB", "C$", "NS", "NT"]);
        assert_eq!(a.into_iter().collect::<Vec<_>>(), ["Q", "R$", "U"]);
    }

    #[test]
    fn colours_follow_the_basic_35_convention() {
        // COLOR n,couleur,luminance : couleur = teinte + 1 (relevé dans VICE,
        // voir `[ted-basic]`).
        assert_eq!(color_args(0x42), "3,4");
        assert_eq!(color_args(0x18), "9,1");
        assert_eq!(color_args(0x7F), "16,7");
        assert_eq!(color_args(0x00), "1,0");
        let s = [sprite("sw-multicolor", Size::new(8, 8), 1, |_, _, _| {
            Some(0)
        })];
        let mut pp = params(Plus4Mode::Multicolor, &s);
        pp.shared = (0x3E, 0x57);
        let g = program(&pp).unwrap();
        assert!(
            g.text
                .contains("color 2,7,2:color 0,15,3:color 3,8,5:graphic 3,1"),
            "{}",
            g.text
        );
    }

    #[test]
    fn refusals() {
        let s = [sprite("sw-hires", Size::new(16, 16), 1, |_, _, _| Some(1))];
        let mut pp = params(Plus4Mode::Hires, &s);
        pp.slots = 17;
        assert!(program(&pp).is_err());
        pp.slots = 1;
        pp.start = 63_990;
        assert!(program(&pp).is_err(), "numéros de ligne");
        pp.start = 10;
        assert!(
            program(&Params {
                sprites: &[],
                ..pp.clone()
            })
            .is_err()
        );
        // Trop grand pour un C16, accepté pour un Plus/4.
        let big = [sprite("sw-hires", Size::new(64, 48), 2, |x, y, _| {
            ((x ^ y) & 1 == 0).then_some(3)
        })];
        let mut pb = params(Plus4Mode::Hires, &big);
        let e = program(&pb).unwrap_err().to_string();
        assert!(e.contains("memoire=64"), "{e}");
        pb.memory = Memory::Plus4;
        assert!(program(&pb).is_ok());
        assert_eq!(program_auto(&pb, None).unwrap().target, Memory::Plus4);
        assert_eq!(program_auto(&pp, None).unwrap().target, Memory::C16);
        assert!(
            program_auto(&pp, Some(Memory::Plus4))
                .unwrap()
                .text
                .contains("poke 56,")
        );
        assert!(Memory::from_option(Some("32")).is_err());
        assert_eq!(Memory::from_option(None).unwrap(), None);
        assert_eq!(Memory::from_option(Some("auto")).unwrap(), None);
        assert_eq!(
            Memory::from_option(Some("64")).unwrap(),
            Some(Memory::Plus4)
        );
        // Frame tronquée.
        let bad = [SpriteData {
            cells: (1, 1),
            frames: vec![vec![0; 19]],
        }];
        assert!(program(&params(Plus4Mode::Hires, &bad)).is_err());
    }

    /// Vecteur de référence : programme complet d'une cellule opaque, sans
    /// tampon ni exemple.
    #[test]
    fn reference_program() {
        let mut frame = vec![0u8; 8];
        frame.extend([0xFF, 0x81, 0x81, 0x81, 0x81, 0x81, 0x81, 0xFF]);
        frame.extend([0x88, 0x51, 0x00, 0x26]);
        let sprites = [SpriteData {
            cells: (1, 1),
            frames: vec![frame],
        }];
        let g = program(&Params {
            mode: Plus4Mode::Hires,
            shared: (0, 0),
            sprites: &sprites,
            slots: 0,
            memory: Memory::C16,
            start: 10,
            step: 10,
            example: None,
            title: "demo",
        })
        .unwrap();
        assert_eq!(g.text, REFERENCE);
        assert_eq!(g.prg, plus4_prg::tokenize(REFERENCE).unwrap());
        assert_eq!(g.end_line, Some(240));
        assert_eq!(g.sprite_addresses, [0x0800]);
    }

    /// Programme attendu de [`reference_program`] (relu ligne à ligne) :
    /// cellule `g`×8 (masque nul), `h`, `81`×6, `h` (données), `88 51 g 26`
    /// (attributs) ; somme = 2 × 255 + 6 × 129 + 136 + 81 + 0 + 38 = 1 539.
    const REFERENCE: &str = "10 rem demo
20 rem haute resolution 320x200, 1 sprite(s), 1 frame(s), c16, c116 et plus/4
30 rem afficher : s=..:f=..:c=0-39:r=0-24:gosub 50
40 goto 140
50 if s<0 or s>=ns or f<0 or c<0 or r<0 then return
60 if f>=e(s) or c+w(s)>40 or r+h(s)>25 then return
70 u=w(s):v=h(s):a=8192+320*r+8*c:q=6144+40*r+c
80 m=b(s)+20*u*v*f
90 for i=1 to v:for j=1 to u:for k=0 to 7
100 poke a+k,(peek(a+k)and peek(m+k))or peek(m+k+8):next
110 poke q,(peek(q)and peek(m+16))or peek(m+17)
120 poke q+1024,(peek(q+1024)and peek(m+18))or peek(m+19)
130 m=m+20:a=a+8:q=q+1:next:a=a+320-8*u:q=q+40-u:next:return
140 color 4,1,0:color 1,2,5:color 0,7,2:graphic 1,1
150 ns=1:nt=0:dim w(0),h(0),e(0),b(0)
160 a=2048:for s=0 to ns-1:read w(s),h(s),e(s):b(s)=a
170 a=a+20*w(s)*h(s)*e(s):next
180 a=2048:for u=1 to 1:read h$,p:z=0:i=1:for k=0 to 19
190 v$=mid$(h$,i,1):i=i+1:v=-(v$=\"h\")*255
200 if v$<\"g\" then v=dec(v$+mid$(h$,i,1)):i=i+1
210 poke a+k,v:z=z+v:next:a=a+20:if z<>p then 230
220 next:goto 240
230 graphic 0:scnclr:print \"erreur data ligne\";260+(u-1)*10:end
240 end
250 data 1,1,1
260 data \"ggggggggh818181818181h8851g26\",1539
";
}
