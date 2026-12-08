//! PC CGA et EGA : programmes **GW-BASIC 3.23** qui affichent les sprites
//! sans code machine (`pc-gwbasic`, ADR-070).
//!
//! Le programme est un texte ASCII (fins de ligne CR LF, lignes numérotées
//! de 255 caractères au plus), lancé par `GWBASIC PROG.BAS` ou chargé par
//! `LOAD`/`RUN`. Toutes les règles ci-dessous ont été établies dans DOSBox
//! 0.74-3 avec `GWBASIC.EXE` 3.23 (référence `[gw-basic]` de
//! `docs/hardware/verification.md`) :
//!
//! - une ligne de **255** caractères (numéro compris, CR LF exclus) se
//!   charge ; à 256, GW-BASIC répond « Line buffer overflow » et ne lance
//!   rien ;
//! - `GET` et `PUT` n'acceptent qu'un **nom de tableau entier** :
//!   `PUT (X,Y),A%(K)` est une erreur de syntaxe (code 2). Chaque image a
//!   donc ses propres tableaux, `M<k>` (masque) et `D<k>` (donnée), et le
//!   sous-programme *afficher* choisit la ligne `PUT` de l'image par
//!   `ON K+1 GOSUB` ;
//! - `VAL("&HFFFF")` vaut −1 : un mot hexadécimal se range directement dans
//!   un entier signé ;
//! - `SCREEN 7` et `SCREEN 9` sont acceptés avec une carte EGA (modes BIOS
//!   0Dh et 10h), refusés (« Illegal function call ») avec une CGA ;
//!   `PALETTE` admet 0 à 63 en `SCREEN 9`, 0 à 15 en `SCREEN 7`.
//!
//! ## Modes graphiques (`SCREEN 1`, `SCREEN 7`, `SCREEN 9`)
//!
//! Chaque image est rangée au format des tableaux de `GET` : deux mots
//! d'en-tête, puis les lignes. En `SCREEN 1` : largeur **en bits** (2 par
//! pixel), hauteur, puis `⌈2·largeur / 8⌉` octets par ligne, pixel de
//! gauche dans les bits 7-6 (même octet que la mémoire écran). En
//! `SCREEN 7` et `9` : largeur **en pixels**, hauteur, puis pour chaque
//! ligne les octets du plan 0, du plan 1, du plan 2 et du plan 3
//! (`⌈largeur / 8⌉` chacun). L'affichage masqué est
//! `PUT (X,Y),M<k>,AND` (le masque garde l'écran sous les pixels
//! transparents, efface le reste) puis `PUT (X,Y),D<k>,OR` ; `PUT`
//! positionne **au pixel**. Le fond est sauvé par `GET` dans un tableau
//! `G<t>` par tampon et restauré par `PUT …,PSET`.
//!
//! Réglage des couleurs :
//!
//! - 320×200 : `SCREEN 1,0` (mode BIOS 4) ou `SCREEN 1,1` (mode 5, signal
//!   de couleur coupé : jeu cyan, rouge, gris clair), puis
//!   `COLOR fond,palette`. `COLOR` passe par le BIOS et **remet à 0** le
//!   bit d'intensité (bit 4 de `3D9h`) : un jeu intense est obtenu ensuite
//!   par `OUT &H3D9,valeur` (bits 0–3 fond, 4 intensité, 5 palette) ;
//! - 0Dh : `SCREEN 7` puis `PALETTE` sans argument (palette du BIOS,
//!   ADR-069) ;
//! - 10h : `SCREEN 9` puis les seize `PALETTE registre,couleur` (0 à 63).
//!
//! ## 160×100 (`SCREEN 0`)
//!
//! Mêmes registres que `cga-asm` : `SCREEN 0,1:WIDTH 40:WIDTH 80` (un
//! simple `SCREEN 0:WIDTH 80` ne refait **pas** le mode si l'écran est déjà
//! en 80 colonnes, et le 6845 resterait reprogrammé), vidéo coupée
//! (`OUT &H3D8,1`), 6845 reprogrammé par `OUT &H3D4`/`&H3D5`
//! (`CRTC_160X100`), 8000 cellules `DEh` d'attribut 0 par `POKE` dans
//! `DEF SEG=&HB800`, puis `OUT &H3D8,9` (clignotement coupé) et bordure
//! noire. Les frames sont rangées dans le tableau `P` (un mot par cellule :
//! masque dans l'octet bas, attribut dans l'octet haut, l'ordre des octets
//! de `cga-linear`) ; l'affichage lit, masque et réécrit chaque attribut :
//! `POKE J,(PEEK(J) AND W) OR ((W AND &HFF00)\256 AND 255)`, à la cellule
//! (2 pixels). GW-BASIC ne reprogramme pas le 6845 par `CLS`, `PRINT` ni au
//! retour à l'invite, mais ces opérations écrivent dans les 4000 premiers
//! octets (rangées 0 à 24 du 160×100) : il faut les éviter, ainsi que
//! `KEY ON`, `LOCATE`, `INPUT` et les messages d'erreur.
//!
//! ## Lignes `DATA`
//!
//! Chaque tableau commence sur une nouvelle ligne `DATA`, au format commun
//! (`"hex",somme` ou `n,o1,…,on,somme`, voir [`super::data_payloads`]) ;
//! le sous-programme de lecture rend un mot (octet bas d'abord) et vérifie
//! la somme de chaque ligne dès sa lecture.

use super::{DataFormat, Program, data_payloads};
use crate::error::FormatError;
use sprite_hardware::profiles::cga::{CELL_CHAR, CRTC_160X100, MODE_CONTROL_160X100};
use sprite_i18n::{t, tr};

/// Mémoire libre de GW-BASIC 3.23 (segment de données de 64 Ko) : 60 206
/// octets avec un programme d'une ligne de 127 caractères, mesurés par
/// `FRE(0)` dans DOSBox. Le programme rangé est plus court que son texte
/// ASCII (numéros sur 2 octets, mots-clés en jetons) : le texte sert de
/// borne.
pub const FREE_MEMORY: usize = 60_200;

/// Marge gardée pour les variables simples, les chaînes, la pile de
/// `GOSUB`/`FOR` et le programme de l'utilisateur. L'estimation est
/// prudente : dans le cas `memoire` de `sprite-verify gwbasic` (plus grand
/// programme accepté, 40 394 caractères), `FRE(0)` vaut encore 2 869
/// octets après 4 091 caractères de lignes de vérification ajoutées.
pub const MEMORY_MARGIN: usize = 4096;

/// Longueur maximale d'une ligne (numéro compris, CR LF exclus) : 255 se
/// charge, 256 provoque « Line buffer overflow ».
pub const MAX_LINE_LEN: usize = 255;

/// Plus grand numéro de ligne de GW-BASIC.
pub const MAX_LINE: u32 = 65_529;

/// Cibles par ligne `ON … GOSUB` du choix de l'image.
const TARGETS_PER_LINE: usize = 24;

/// Écran du programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// CGA 160×100 : texte 80×25 reprogrammé (`SCREEN 0`).
    Text160,
    /// CGA 320×200 (`SCREEN 1`).
    Cga320 {
        /// Mode BIOS 5 (`SCREEN 1,1`) plutôt que 4 (`SCREEN 1,0`).
        mode5: bool,
        /// Valeur du registre `3D9h` (fichier `.pal` de `cga-linear`) :
        /// bits 0–3 fond, bit 4 intensité, bit 5 palette.
        color_select: u8,
    },
    /// EGA mode 0Dh, 320×200 en 16 couleurs (`SCREEN 7`).
    Ega0Dh,
    /// EGA mode 10h, 640×350 en 16 couleurs parmi 64 (`SCREEN 9`).
    Ega10h {
        /// Registres de palette 0 à 15 (`rgbRGB`, 0 à 63).
        palette: [u8; 16],
    },
}

impl Screen {
    /// Largeur de l'écran en pixels.
    pub fn width(self) -> u32 {
        match self {
            Screen::Text160 => 160,
            Screen::Cga320 { .. } | Screen::Ega0Dh => 320,
            Screen::Ega10h { .. } => 640,
        }
    }

    /// Hauteur de l'écran en lignes.
    pub fn height(self) -> u32 {
        match self {
            Screen::Text160 => 100,
            Screen::Cga320 { .. } | Screen::Ega0Dh => 200,
            Screen::Ega10h { .. } => 350,
        }
    }

    /// Vrai pour les modes graphiques (`PUT`), faux pour le 160×100.
    pub fn uses_put(self) -> bool {
        !matches!(self, Screen::Text160)
    }

    /// Taille en octets d'un tableau de `GET` de `width` × `height`
    /// pixels (en-tête de 4 octets compris), arrondie au mot.
    pub fn get_bytes(self, width: u32, height: u32) -> usize {
        let row = match self {
            Screen::Text160 => 2 * width.div_ceil(2) as usize,
            Screen::Cga320 { .. } => width.div_ceil(4) as usize,
            Screen::Ega0Dh | Screen::Ega10h { .. } => 4 * width.div_ceil(8) as usize,
        };
        let n = row * height as usize + if self.uses_put() { 4 } else { 0 };
        n + n % 2
    }
}

/// Un sprite : dimensions et frames au format natif (`cga-linear` en CGA,
/// `ega-planar` en EGA).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteData {
    /// Largeur en pixels.
    pub width: u32,
    /// Hauteur en lignes.
    pub height: u32,
    /// Frames encodées.
    pub frames: Vec<Vec<u8>>,
}

/// Exemple : frames du premier sprite enchaînées, sprite déplacé de gauche
/// à droite et retour ; une touche rend la main en mode texte.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Example {
    /// Images par seconde.
    pub fps: f32,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Écran.
    pub screen: Screen,
    /// Sprites exportés.
    pub sprites: &'a [SpriteData],
    /// Nombre de tampons de fond (0 à 16).
    pub slots: u8,
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Forme imposée des `DATA` (`None` : la plus courte).
    pub data: Option<DataFormat>,
    /// Exemple éventuel.
    pub example: Option<Example>,
    /// Titre (commentaire de tête, ASCII).
    pub title: &'a str,
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte du programme, fins de ligne CR LF.
    pub text: String,
    /// Forme des `DATA` retenue.
    pub data: DataFormat,
    /// Taille du texte avec l'autre forme.
    pub other_len: usize,
    /// Ligne du sous-programme *afficher*.
    pub show_line: u32,
    /// Ligne du sous-programme *restaurer* (`None` sans tampon).
    pub restore_line: Option<u32>,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
    /// Octets des tableaux (images, tampons de fond, tables).
    pub array_bytes: usize,
    /// Taille d'un tampon de fond (octets du tableau de `GET` ou des
    /// attributs sauvés).
    pub slot_bytes: usize,
}

/// Images d'une frame `cga-linear` du 320×200 au format de `PUT` : masque
/// puis donnée, chacun avec son en-tête (largeur en bits, hauteur) et
/// complété à un nombre pair d'octets.
pub fn put_images_cga(frame: &[u8], width: u32, height: u32) -> (Vec<u8>, Vec<u8>) {
    let header = header(2 * width, height);
    let (mut mask, mut data) = (header.clone(), header);
    for pair in frame.chunks_exact(2) {
        mask.push(pair[0]);
        data.push(pair[1]);
    }
    (even(mask), even(data))
}

/// Images d'une frame `ega-planar` au format de `PUT` des modes EGA :
/// masque (le même octet dans les quatre plans) puis donnée ; en-tête
/// (largeur en pixels, hauteur), puis par ligne les octets des plans 0 à 3.
pub fn put_images_ega(frame: &[u8], width: u32, height: u32) -> (Vec<u8>, Vec<u8>) {
    let header = header(width, height);
    let (mut mask, mut data) = (header.clone(), header);
    let row = width.div_ceil(8) as usize;
    for line in frame.chunks_exact(row * 5) {
        for plane in 0..4 {
            for group in line.chunks_exact(5) {
                mask.push(group[0]);
                data.push(group[1 + plane]);
            }
        }
    }
    (even(mask), even(data))
}

fn header(width_units: u32, height: u32) -> Vec<u8> {
    let mut h = Vec::with_capacity(4);
    h.extend((width_units as u16).to_le_bytes());
    h.extend((height as u16).to_le_bytes());
    h
}

fn even(mut v: Vec<u8>) -> Vec<u8> {
    if v.len() % 2 == 1 {
        v.push(0);
    }
    v
}

/// Tableaux d'un sprite (un ou deux par frame) : octets, à ranger en mots.
fn arrays(screen: Screen, s: &SpriteData) -> Vec<Vec<u8>> {
    match screen {
        Screen::Text160 => s.frames.iter().map(|f| even(f.clone())).collect(),
        Screen::Cga320 { .. } => s
            .frames
            .iter()
            .flat_map(|f| {
                let (m, d) = put_images_cga(f, s.width, s.height);
                [m, d]
            })
            .collect(),
        Screen::Ega0Dh | Screen::Ega10h { .. } => s
            .frames
            .iter()
            .flat_map(|f| {
                let (m, d) = put_images_ega(f, s.width, s.height);
                [m, d]
            })
            .collect(),
    }
}

/// Engendre le programme.
///
/// # Erreurs
/// Aucun sprite ou sprite sans frame, sprite plus grand que l'écran, plus
/// de 16 tampons, programme et tableaux au-delà de la mémoire de GW-BASIC
/// ([`FREE_MEMORY`]), ligne de plus de [`MAX_LINE_LEN`] caractères,
/// numéros au-delà de [`MAX_LINE`].
///
/// # Exemple
///
/// Sprite de 4×1 pixels en 320×200 (une frame `cga-linear` : un octet de
/// masque puis un octet de donnée par octet d'écran), un tampon de fond :
///
/// ```
/// use sprite_formats::basic::gwbasic::{program, Params, Screen, SpriteData};
///
/// let sprite = SpriteData { width: 4, height: 1, frames: vec![vec![0x00, 0x1B]] };
/// let g = program(&Params {
///     screen: Screen::Cga320 { mode5: false, color_select: 0x11 },
///     sprites: &[sprite],
///     slots: 1,
///     start: 10,
///     step: 10,
///     data: None,
///     example: None,
///     title: "doc",
/// })?;
/// assert!(g.text.contains("SCREEN 1,0:COLOR 1,0:CLS\r\n"));
/// assert!(g.text.contains("PUT (X,Y),M0,AND:PUT (X,Y),D0,OR:RETURN"));
/// assert!(g.restore_line.is_some());
/// assert!(g.text.lines().all(|l| l.len() <= 255));
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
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
        if s.width == 0
            || s.height == 0
            || s.width > p.screen.width()
            || s.height > p.screen.height()
        {
            return Err(FormatError::Unsupported(tr!(
                "sprite {n} ({}×{}) plus grand que l'écran ({}×{})",
                s.width,
                s.height,
                p.screen.width(),
                p.screen.height()
            )));
        }
    }
    let all: Vec<Vec<Vec<u8>>> = p.sprites.iter().map(|s| arrays(p.screen, s)).collect();
    let hex = text(p, &all, DataFormat::Hex)?;
    let dec = text(p, &all, DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.text.len() <= dec.text.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let (body, other_len) = match chosen {
        DataFormat::Hex => (hex, dec.text.len()),
        DataFormat::Decimal => (dec, hex.text.len()),
    };
    if let Some(l) = body.text.lines().find(|l| l.len() > MAX_LINE_LEN) {
        return Err(FormatError::Unsupported(tr!(
            "ligne de {} caractères (au plus {MAX_LINE_LEN}) : {l}",
            l.len()
        )));
    }
    let slot_bytes = slot_bytes(p);
    let array_bytes = array_bytes(p, &all, slot_bytes);
    let need = body.text.len() + array_bytes + MEMORY_MARGIN;
    if need > FREE_MEMORY {
        return Err(FormatError::Unsupported(tr!(
            "programme de {} caractères et {array_bytes} octets de tableaux : au-delà des {FREE_MEMORY} octets libres de GW-BASIC (marge de {MEMORY_MARGIN} comprise) ; réduire les frames (--opt frames=a-b), les sprites exportés, leur taille ou les tampons (--opt fonds)",
            body.text.len()
        )));
    }
    Ok(Generated {
        text: body.text,
        data: chosen,
        other_len,
        show_line: body.lines.show,
        restore_line: (p.slots > 0).then_some(body.lines.restore),
        example_line: body.example_line,
        array_bytes,
        slot_bytes,
    })
}

/// Taille d'un tampon : tableau de `GET` de la plus grande largeur et de
/// la plus grande hauteur (modes graphiques), ou un mot par cellule
/// (160×100).
fn slot_bytes(p: &Params<'_>) -> usize {
    let w = p.sprites.iter().map(|s| s.width).max().unwrap_or(0);
    let h = p.sprites.iter().map(|s| s.height).max().unwrap_or(0);
    p.screen.get_bytes(w, h)
}

/// Octets des tableaux : images (2 octets par mot, 11 d'en-tête par
/// tableau, nom et dimensions), tampons et tables (6 tableaux par sprite, 3 par tampon).
fn array_bytes(p: &Params<'_>, all: &[Vec<Vec<u8>>], slot_bytes: usize) -> usize {
    const ARRAY_HEADER: usize = 11;
    let images: usize = all.iter().flatten().map(|a| a.len() + ARRAY_HEADER).sum();
    let slots = usize::from(p.slots) * (slot_bytes + ARRAY_HEADER);
    let tables = 6 * (2 * p.sprites.len() + ARRAY_HEADER) + 3 * (2 * 16 + ARRAY_HEADER);
    images + slots + tables
}

/// Numéros des lignes référencées avant d'être écrites.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Lines {
    show: u32,
    restore: u32,
    save: u32,
    read: u32,
    error: u32,
    main: u32,
    first_data: u32,
    images: u32,
    gets: u32,
    puts: u32,
}

struct Body {
    text: String,
    lines: Lines,
    example_line: Option<u32>,
}

fn text(p: &Params<'_>, all: &[Vec<Vec<u8>>], format: DataFormat) -> Result<Body, FormatError> {
    // Les numéros des sous-programmes ne dépendent que du nombre de
    // lignes et de leurs chiffres : quelques passes suffisent.
    let mut lines = Lines::default();
    for _ in 0..4 {
        let b = body(p, all, format, lines)?;
        if b.lines == lines {
            return Ok(b);
        }
        lines = b.lines;
    }
    body(p, all, format, lines)
}

/// Libellé du mode (commentaire de tête).
fn mode_label(screen: Screen) -> &'static str {
    match screen {
        Screen::Text160 => t("CGA 160x100 en 16 couleurs (texte 80x25 reprogramme)"),
        Screen::Cga320 { .. } => t("CGA 320x200 en 4 couleurs (SCREEN 1)"),
        Screen::Ega0Dh => t("EGA 320x200 en 16 couleurs (SCREEN 7, mode 0Dh)"),
        Screen::Ega10h { .. } => t("EGA 640x350, 16 couleurs parmi 64 (SCREEN 9, mode 10h)"),
    }
}

fn body(
    p: &Params<'_>,
    all: &[Vec<Vec<u8>>],
    format: DataFormat,
    l: Lines,
) -> Result<Body, FormatError> {
    let mut prog = Program::new(p.start, p.step);
    let mut got = Lines::default();
    let n = p.sprites.len();
    let nt = usize::from(p.slots);
    let images: usize = p.sprites.iter().map(|s| s.frames.len()).sum();
    let put = p.screen.uses_put();
    prog.line(format!("REM {}", p.title));
    prog.line(tr!(
        "REM Editeur de sprites retro : GW-BASIC 3.23, {}, {n} sprite(s), {images} frame(s), sans code machine",
        mode_label(p.screen)
    ));
    if nt > 0 {
        prog.line(tr!(
            "REM Afficher : S=sprite:F=frame:X=..:Y=..:GOSUB {} ; T=tampon (0 a {}) sauve d'abord le fond, T=255 non",
            l.show,
            nt - 1
        ));
        prog.line(tr!("REM Restaurer le fond : T=tampon:GOSUB {}", l.restore));
    } else {
        prog.line(tr!(
            "REM Afficher : S=sprite:F=frame:X=..:Y=..:GOSUB {}",
            l.show
        ));
    }
    prog.line(if put {
        tr!(
            "REM X et Y en pixels ({}x{}) ; masque par PUT (X,Y),M,AND puis donnee par PUT (X,Y),D,OR",
            p.screen.width(),
            p.screen.height()
        )
    } else {
        tr!(
            "REM X pair (cellule de 2 pixels), Y = ligne ; ne pas employer PRINT, CLS, LOCATE ni INPUT, qui ecrivent dans les 25 premieres lignes"
        )
    });
    prog.line(format!("GOTO {}", l.main));
    // Afficher.
    got.show = prog.line("IF S<0 OR S>=NS THEN RETURN");
    if put {
        prog.line(format!(
            "IF F<0 OR F>=E(S) OR X<0 OR Y<0 OR X+W(S)>{} OR Y+H(S)>{} THEN RETURN",
            p.screen.width(),
            p.screen.height()
        ));
        if nt > 0 {
            prog.line(format!(
                "IF T>=0 AND T<NT THEN O(T)=1:U(T)=X:V(T)=Y:ON T+1 GOSUB {}",
                targets(l.gets, nt, p.step)
            ));
        }
        // Choix de l'image : lignes `ON … GOSUB` de 24 cibles au plus.
        let mut first = 0;
        let mut k = 0;
        while first < images {
            let count = (images - first).min(TARGETS_PER_LINE);
            let list = targets(l.puts + (first as u32) * p.step, count, p.step);
            let offset = if first == 0 {
                "K+1".to_owned()
            } else {
                format!("K-{}", first - 1)
            };
            let last = first + count >= images;
            let lead = if k == 0 { "K=B(S)+F:" } else { "" };
            prog.line(if last {
                format!("{lead}ON {offset} GOSUB {list}:RETURN")
            } else {
                format!(
                    "{lead}IF K<{} THEN ON {offset} GOSUB {list}:RETURN",
                    first + count
                )
            });
            first += count;
            k += 1;
        }
        got.puts = prog.next_number();
        for k in 0..images {
            prog.line(format!("PUT (X,Y),M{k},AND:PUT (X,Y),D{k},OR:RETURN"));
        }
        if nt > 0 {
            got.gets = prog.next_number();
            for t in 0..nt {
                prog.line(format!("GET (X,Y)-(X+W(S)-1,Y+H(S)-1),G{t}:RETURN"));
            }
            got.restore = prog.line("IF T<0 OR T>=NT THEN RETURN");
            prog.line(format!(
                "IF O(T)=0 THEN RETURN ELSE O(T)=0:ON T+1 GOSUB {}:RETURN",
                targets(l.save, nt, p.step)
            ));
            got.save = prog.next_number();
            for t in 0..nt {
                prog.line(format!("PUT (U({t}),V({t})),G{t},PSET:RETURN"));
            }
        }
    } else {
        prog.line("IF F<0 OR F>=E(S) OR X<0 OR Y<0 OR X\\2+C(S)>80 OR Y+H(S)>100 THEN RETURN");
        let save = if nt > 0 {
            format!(":IF T>=0 AND T<NT THEN GOSUB {}", l.save)
        } else {
            String::new()
        };
        prog.line(format!(
            "DEF SEG=&HB800:A=160*Y+2*(X\\2)+1:K=B(S)+F*L(S){save}"
        ));
        prog.line(
            "FOR R=1 TO H(S):FOR J=A TO A+2*C(S)-2 STEP 2:W=P(K):POKE J,(PEEK(J) AND W) OR ((W AND &HFF00)\\256 AND 255):K=K+1:NEXT:A=A+160:NEXT:RETURN",
        );
        if nt > 0 {
            got.save = prog.line(
                "O(T)=1:U(T)=A:V(T)=S:N=0:FOR R=0 TO H(S)-1:FOR J=A+160*R TO A+160*R+2*C(S)-2 STEP 2:G(N,T)=PEEK(J):N=N+1:NEXT:NEXT:RETURN",
            );
            got.restore = prog.line("IF T<0 OR T>=NT THEN RETURN");
            prog.line("IF O(T)=0 THEN RETURN ELSE O(T)=0:DEF SEG=&HB800:A=U(T):Q=V(T):N=0");
            prog.line(
                "FOR R=0 TO H(Q)-1:FOR J=A+160*R TO A+160*R+2*C(Q)-2 STEP 2:POKE J,G(N,T):N=N+1:NEXT:NEXT:RETURN",
            );
        }
    }
    // Lecture d'un mot des DATA (V), somme de chaque ligne vérifiée.
    match format {
        DataFormat::Hex => {
            got.read = prog.line(format!("IF J>LEN(D$) THEN GOSUB {}", l.read + 2 * p.step));
            prog.line("V=VAL(\"&H\"+MID$(D$,J+2,2)+MID$(D$,J,2)):J=J+4:RETURN");
            prog.line(
                "READ D$,C:J=1:Z=0:L=L+1:FOR Q=1 TO LEN(D$) STEP 2:Z=Z+VAL(\"&H\"+MID$(D$,Q,2)):NEXT:IF Z=C THEN RETURN",
            );
        }
        DataFormat::Decimal => {
            got.read = prog.line(format!(
                "GOSUB {}:V=Q:GOSUB {}:V=V+256*(Q+256*(Q>127)):RETURN",
                l.read + p.step,
                l.read + p.step
            ));
            prog.line("IF N=0 THEN READ N:Z=0:L=L+1");
            prog.line("READ Q:Z=Z+Q:N=N-1:IF N>0 THEN RETURN ELSE READ C:IF Z=C THEN RETURN");
        }
    }
    got.error = prog.line(format!(
        "PRINT \"{}\";{}+(L-1)*{}:END",
        t("Erreur dans la ligne DATA"),
        l.images,
        p.step
    ));
    // Programme principal : écran, tables, images.
    got.main = prog.line(format!("DEFINT A-Z:KEY OFF:NS={n}:NT={nt}:T=255:J=1"));
    match p.screen {
        Screen::Text160 => {
            prog.line(format!(
                "SCREEN 0,1:WIDTH 40:WIDTH 80:' {}",
                t("WIDTH 40 puis 80 : mode texte refait, meme s'il etait deja en place")
            ));
            let crtc: Vec<String> = CRTC_160X100
                .iter()
                .map(|(r, v)| format!("OUT &H3D4,{r}:OUT &H3D5,{v}"))
                .collect();
            prog.line(format!("OUT &H3D8,1:{}", crtc.join(":")));
            prog.line(format!(
                "DEF SEG=&HB800:FOR I=0 TO 15998 STEP 2:POKE I,{CELL_CHAR}:POKE I+1,0:NEXT:OUT &H3D8,{MODE_CONTROL_160X100}:OUT &H3D9,0:' {}",
                t("cellules DEh, video coupee pendant le remplissage")
            ));
        }
        Screen::Cga320 {
            mode5,
            color_select,
        } => {
            let background = color_select & 15;
            let palette = (color_select >> 5) & 1;
            prog.line(format!(
                "SCREEN 1,{}:COLOR {background},{palette}:CLS",
                u8::from(mode5)
            ));
            if color_select & 0x10 != 0 {
                prog.line(format!(
                    "OUT &H3D9,{color_select}:' {}",
                    t("intensite : COLOR remet le bit 4 de 3D9h a 0")
                ));
            }
        }
        Screen::Ega0Dh => {
            prog.line(format!(
                "SCREEN 7:PALETTE:CLS:' {}",
                t("palette du BIOS (index = code RGBI)")
            ));
        }
        Screen::Ega10h { .. } => {
            prog.line(format!(
                "SCREEN 9:CLS:FOR I=0 TO 15:READ V:PALETTE I,V:NEXT:' {}",
                t("16 registres de palette (0 a 63)")
            ));
        }
    }
    if put {
        prog.line("DIM W(NS-1),H(NS-1),E(NS-1),B(NS-1)");
        prog.line("K=0:FOR I=0 TO NS-1:READ W(I),H(I),E(I):B(I)=K:K=K+E(I):NEXT");
        if nt > 0 {
            prog.line("DIM O(NT-1),U(NT-1),V(NT-1)");
            let words = slot_bytes(p) / 2 - 1;
            let dims: Vec<String> = (0..nt).map(|t| format!("G{t}({words})")).collect();
            for chunk in dims.chunks(8) {
                prog.line(format!("DIM {}", chunk.join(",")));
            }
        }
        for k in 0..images {
            let words = all.iter().flatten().nth(2 * k).map_or(0, Vec::len) / 2 - 1;
            prog.line(format!(
                "DIM M{k}({words}),D{k}({words}):FOR I=0 TO {words}:GOSUB {r}:M{k}(I)=V:NEXT:FOR I=0 TO {words}:GOSUB {r}:D{k}(I)=V:NEXT",
                r = l.read
            ));
        }
    } else {
        prog.line("DIM W(NS-1),H(NS-1),E(NS-1),B(NS-1),C(NS-1),L(NS-1)");
        prog.line(
            "K=0:FOR I=0 TO NS-1:READ W(I),H(I),E(I):C(I)=(W(I)+1)\\2:L(I)=C(I)*H(I):B(I)=K:K=K+E(I)*L(I):NEXT",
        );
        prog.line(format!(
            "DIM P(K-1):FOR I=0 TO K-1:GOSUB {}:P(I)=V:NEXT",
            l.read
        ));
        if nt > 0 {
            prog.line(format!(
                "DIM O(NT-1),U(NT-1),V(NT-1),G({},NT-1)",
                slot_bytes(p) / 2 - 1
            ));
        }
    }
    let example_line = p.example.map(|_| example(&mut prog, p, nt, l));
    if p.example.is_some() {
        prog.line(format!(
            "SCREEN 0,1:WIDTH 40:WIDTH 80:END:' {}",
            t("retour au mode texte")
        ));
    }
    // DATA : palette (10h), table des sprites, puis un tableau par ligne
    // nouvelle.
    if let Screen::Ega10h { palette } = p.screen {
        let list: Vec<String> = palette.iter().map(u8::to_string).collect();
        got.first_data = prog.line(format!("DATA {}", list.join(",")));
    }
    let table: Vec<String> = p
        .sprites
        .iter()
        .map(|s| format!("{},{},{}", s.width, s.height, s.frames.len()))
        .collect();
    for chunk in table.chunks(16) {
        let at = prog.line(format!("DATA {}", chunk.join(",")));
        if got.first_data == 0 {
            got.first_data = at;
        }
    }
    got.images = prog.next_number();
    for a in all.iter().flatten() {
        for payload in data_payloads(a, format) {
            prog.line(format!("DATA {payload}"));
        }
    }
    if prog.last_number().unwrap_or(0) > MAX_LINE {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de {MAX_LINE} : réduire --opt pas ou --opt ligne"
        )));
    }
    let text = prog.text().replace('\n', "\r\n");
    Ok(Body {
        text,
        lines: got,
        example_line,
    })
}

/// `count` numéros de ligne consécutifs à partir de `first`, séparés par
/// des virgules.
fn targets(first: u32, count: usize, step: u32) -> String {
    (0..count as u32)
        .map(|i| (first + i * step).to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// Lignes de l'exemple ; rend la première.
fn example(prog: &mut Program, p: &Params<'_>, nt: usize, l: Lines) -> u32 {
    let s = &p.sprites[0];
    let (sw, sh) = (p.screen.width(), p.screen.height());
    // Pas horizontal : 2 pixels (une cellule) en 160×100, 4 en 320×200,
    // 8 en 640×350.
    let dx = match p.screen {
        Screen::Text160 => 2,
        Screen::Cga320 { .. } | Screen::Ega0Dh => 4,
        Screen::Ega10h { .. } => 8,
    };
    let span = if p.screen.uses_put() {
        s.width
    } else {
        2 * s.width.div_ceil(2)
    };
    let xmax = sw - span;
    let x0 = (xmax / 2) / dx * dx;
    let y0 = (sh - s.height) / 2;
    let d = if xmax >= 2 * dx { dx } else { 0 };
    // Attente entre deux frames, en secondes (TIMER avance par 1/18,2 s).
    let fps = p.example.map_or(8.0, |e| e.fps).max(0.5);
    let delay = format!("{:.2}", 1.0 / fps);
    let first = prog.line(format!(
        "S=0:F=0:X={x0}:Y={y0}:D={d}:T={}:' {}",
        if nt > 0 { 0 } else { 255 },
        t("exemple : frames du sprite 0, deplacement horizontal ; une touche pour finir")
    ));
    let restore = if nt > 0 {
        format!("GOSUB {}:", l.restore)
    } else {
        String::new()
    };
    let lp = prog.line(format!(
        "{restore}GOSUB {}:F=(F+1) MOD E(0):Q!=TIMER:WHILE TIMER>=Q! AND TIMER<Q!+{delay}:WEND",
        l.show
    ));
    let erase = if nt > 0 {
        ""
    } else if p.screen.uses_put() {
        "LINE (X,Y)-(X+W(0)-1,Y+H(0)-1),0,BF:"
    } else {
        "A=160*Y+2*(X\\2)+1:FOR R=1 TO H(0):FOR J=A TO A+2*C(0)-2 STEP 2:POKE J,0:NEXT:A=A+160:NEXT:"
    };
    prog.line(format!("{erase}X=X+D:IF X<0 OR X>{xmax} THEN D=-D:X=X+2*D"));
    prog.line(format!("IF INKEY$=\"\" THEN {lp}"));
    first
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::{cga, ega};
    use sprite_core::{Frame, Ink, Size, Transparency};

    /// Frame de `size` dont les pixels valent `f(x, y)` (`None` :
    /// transparent).
    fn frame(size: Size, f: impl Fn(i32, i32) -> Option<u32>) -> Frame {
        let mut fr = Frame::new(size, 0).unwrap();
        for p in size.rect().points() {
            match f(p.x, p.y) {
                Some(v) => fr.paint(p, Ink::Color(v), Transparency::Mask),
                None => fr.paint(p, Ink::Erase, Transparency::Mask),
            };
        }
        fr
    }

    fn words(bytes: &[u8]) -> Vec<i16> {
        bytes
            .chunks_exact(2)
            .map(|w| i16::from_le_bytes([w[0], w[1]]))
            .collect()
    }

    /// Tableaux relevés par `GET` dans GW-BASIC 3.23 (DOSBox) : rectangle
    /// 10×5 de couleur 1 en `SCREEN 1` ; rectangle 10×3 de couleur 5, point
    /// (0, 0) de couleur 15 et point (9, 1) de couleur 2 en `SCREEN 7`
    /// (même résultat en `SCREEN 9`).
    #[test]
    fn put_images_match_gw_basic_get() {
        let f = frame(Size::new(10, 5), |_, _| Some(1));
        let data = cga::encode_mode4_frame(&f, Transparency::Mask).unwrap();
        let (mask, image) = put_images_cga(&data, 10, 5);
        assert_eq!(words(&image)[..6], [20, 5, 21845, 21840, 20565, 21845]);
        assert_eq!(image.len(), 4 + 3 * 5 + 1);
        // Opaque, sauf les 2 pixels de complément de chaque ligne.
        assert_eq!(&mask[4..19], &[0, 0, 0x0F].repeat(5)[..]);

        let f = frame(Size::new(10, 3), |x, y| match (x, y) {
            (0, 0) => Some(15),
            (9, 1) => Some(2),
            _ => Some(5),
        });
        let data = ega::encode_frame(&f, Transparency::Mask).unwrap();
        let (mask, image) = put_images_ega(&data, 10, 3);
        let got: Vec<u16> = words(&image).iter().map(|&w| w as u16).collect();
        assert_eq!(
            got,
            [
                0x000A, 0x0003, 0xC0FF, 0x0080, 0xC0FF, 0x0080, 0x80FF, 0x4000, 0x80FF, 0x0000,
                0xC0FF, 0x0000, 0xC0FF, 0x0000
            ]
        );
        // Masque : les colonnes 10 à 15 (complément de l'octet) sont
        // transparentes, dans chacun des quatre plans.
        assert_eq!(&mask[4..12], &[0, 0x3F, 0, 0x3F, 0, 0x3F, 0, 0x3F]);
    }

    #[test]
    fn get_sizes() {
        let cga = Screen::Cga320 {
            mode5: false,
            color_select: 0x30,
        };
        // GET de 10×5 en SCREEN 1 : 4 + 3 × 5 = 19 octets, arrondis à 20.
        assert_eq!(cga.get_bytes(10, 5), 20);
        assert_eq!(Screen::Ega0Dh.get_bytes(10, 3), 4 + 4 * 2 * 3);
        assert_eq!(Screen::Text160.get_bytes(13, 10), 2 * 7 * 10);
    }

    fn sprite(screen: Screen, size: Size, frames: usize) -> SpriteData {
        let fr = frame(size, |x, y| {
            if (x + y) % 3 == 0 {
                None
            } else {
                Some(((x + y) % 4) as u32)
            }
        });
        let one = match screen {
            Screen::Text160 => {
                let codes: Vec<_> = (0..16).map(sprite_core::HwColor).collect();
                cga::encode_text_frame(&fr, Transparency::Mask, &codes).unwrap()
            }
            Screen::Cga320 { .. } => cga::encode_mode4_frame(&fr, Transparency::Mask).unwrap(),
            Screen::Ega0Dh | Screen::Ega10h { .. } => {
                ega::encode_frame(&fr, Transparency::Mask).unwrap()
            }
        };
        SpriteData {
            width: size.width,
            height: size.height,
            frames: vec![one; frames],
        }
    }

    fn params<'a>(screen: Screen, sprites: &'a [SpriteData], slots: u8) -> Params<'a> {
        Params {
            screen,
            sprites,
            slots,
            start: 10,
            step: 10,
            data: None,
            example: Some(Example { fps: 8.0 }),
            title: "Demo - PC",
        }
    }

    const SCREENS: [Screen; 4] = [
        Screen::Text160,
        Screen::Cga320 {
            mode5: true,
            color_select: 0x19,
        },
        Screen::Ega0Dh,
        Screen::Ega10h {
            palette: [0, 1, 2, 3, 4, 5, 20, 7, 56, 57, 58, 59, 60, 61, 62, 63],
        },
    ];

    /// Numéros de ligne visés par `GOSUB`, `GOTO` et `THEN` (listes de
    /// `ON … GOSUB` comprises), hors chaînes et commentaires.
    fn jump_targets(text: &str) -> Vec<u32> {
        let mut out = Vec::new();
        for line in text.lines() {
            let code = line.split(":'").next().unwrap_or(line);
            if code.contains(" REM ") || code.contains(" DATA ") {
                continue;
            }
            for kw in ["GOSUB ", "GOTO ", "THEN "] {
                for part in code.split(kw).skip(1) {
                    let list = part.split(':').next().unwrap_or("");
                    for n in list.split(',') {
                        if let Ok(n) = n.trim().parse() {
                            out.push(n);
                        }
                    }
                }
            }
        }
        out
    }

    #[test]
    fn program_layout() {
        for screen in SCREENS {
            let sprites = [
                sprite(screen, Size::new(13, 10), 3),
                sprite(screen, Size::new(6, 4), 2),
            ];
            let g = program(&params(screen, &sprites, 2)).unwrap();
            assert!(g.text.ends_with("\r\n"));
            assert!(!g.text.replace("\r\n", "").contains('\n'));
            for l in g.text.lines() {
                assert!(l.len() <= MAX_LINE_LEN, "{l}");
                assert!(l.is_ascii());
            }
            let numbers: Vec<u32> = g
                .text
                .lines()
                .map(|l| l.split(' ').next().unwrap().parse().unwrap())
                .collect();
            assert_eq!(numbers[0], 10);
            assert!(numbers.windows(2).all(|w| w[1] == w[0] + 10));
            let targets = jump_targets(&g.text);
            assert!(targets.len() > 5, "{screen:?} : {targets:?}");
            for t in targets {
                assert!(numbers.contains(&t), "{screen:?} : ligne {t} absente");
            }
            assert!(
                g.text
                    .contains(&format!("{} IF S<0 OR S>=NS THEN RETURN", g.show_line))
            );
            let r = g.restore_line.unwrap();
            assert!(g.text.contains(&format!("{r} IF T<0 OR T>=NT THEN RETURN")));
            assert!(g.text.contains("NS=2:NT=2:T=255:J=1"));
            assert_eq!(g.data, DataFormat::Hex);
            assert!(g.other_len > g.text.len());
            match screen {
                Screen::Text160 => {
                    assert!(g.text.contains("SCREEN 0,1:WIDTH 40:WIDTH 80"));
                    assert!(g.text.contains(
                        "OUT &H3D8,1:OUT &H3D4,4:OUT &H3D5,127:OUT &H3D4,6:OUT &H3D5,100:OUT &H3D4,7:OUT &H3D5,112:OUT &H3D4,9:OUT &H3D5,1:OUT &H3D4,10:OUT &H3D5,32"
                    ));
                    assert!(
                        g.text
                            .contains("POKE I,222:POKE I+1,0:NEXT:OUT &H3D8,9:OUT &H3D9,0")
                    );
                    assert!(!g.text.contains("PUT ("));
                    assert!(g.text.contains("DIM O(NT-1),U(NT-1),V(NT-1),G(69,NT-1)"));
                }
                Screen::Cga320 { .. } => {
                    assert!(g.text.contains("SCREEN 1,1:COLOR 9,0:CLS"));
                    assert!(g.text.contains("OUT &H3D9,25:'"));
                    assert!(g.text.contains("PUT (X,Y),M4,AND:PUT (X,Y),D4,OR:RETURN"));
                    assert!(!g.text.contains("M5,AND"));
                    assert!(g.text.contains("GET (X,Y)-(X+W(S)-1,Y+H(S)-1),G1:RETURN"));
                    assert!(g.text.contains("PUT (U(1),V(1)),G1,PSET:RETURN"));
                }
                Screen::Ega0Dh => assert!(g.text.contains("SCREEN 7:PALETTE:CLS")),
                Screen::Ega10h { .. } => {
                    assert!(
                        g.text
                            .contains("SCREEN 9:CLS:FOR I=0 TO 15:READ V:PALETTE I,V:NEXT")
                    );
                    assert!(
                        g.text
                            .contains("DATA 0,1,2,3,4,5,20,7,56,57,58,59,60,61,62,63\r\n")
                    );
                }
            }
            // Ligne d'erreur : première ligne DATA des tableaux.
            let first_image = g
                .text
                .lines()
                .find(|l| l.contains(" DATA \""))
                .and_then(|l| l.split(' ').next())
                .unwrap()
                .to_owned();
            assert!(g.text.contains(&format!(";{first_image}+(L-1)*10:END")));
            // Forme décimale.
            let mut p = params(screen, &sprites, 2);
            p.data = Some(DataFormat::Decimal);
            let d = program(&p).unwrap();
            assert_eq!(d.data, DataFormat::Decimal);
            assert!(d.text.contains("V=V+256*(Q+256*(Q>127)):RETURN"));
            assert!(!d.text.contains("DATA \""));
        }
    }

    #[test]
    fn many_frames_and_no_slot() {
        let screen = Screen::Ega0Dh;
        let sprites = [sprite(screen, Size::new(6, 4), 30)];
        let g = program(&params(screen, &sprites, 0)).unwrap();
        assert!(g.text.contains("K=B(S)+F:IF K<24 THEN ON K+1 GOSUB "));
        assert!(g.text.contains(" ON K-23 GOSUB "));
        assert!(g.text.contains("PUT (X,Y),M29,AND:PUT (X,Y),D29,OR:RETURN"));
        let numbers: Vec<u32> = g
            .text
            .lines()
            .map(|l| l.split(' ').next().unwrap().parse().unwrap())
            .collect();
        assert!(jump_targets(&g.text).iter().all(|t| numbers.contains(t)));
        assert_eq!(g.restore_line, None);
        assert!(!g.text.contains("GET ("));
        assert!(g.text.contains("LINE (X,Y)-(X+W(0)-1,Y+H(0)-1),0,BF:X=X+D"));
        assert!(g.text.contains("NT=0:T=255"));
        let text = program(&params(
            Screen::Text160,
            &[sprite(Screen::Text160, Size::new(6, 4), 2)],
            0,
        ))
        .unwrap()
        .text;
        assert!(text.contains("FOR J=A TO A+2*C(0)-2 STEP 2:POKE J,0:NEXT"));
        // Sans exemple : pas de END avant les DATA (l'utilisateur ajoute
        // ses lignes à la suite).
        let mut p = params(screen, &sprites, 1);
        p.example = None;
        let g = program(&p).unwrap();
        assert_eq!(g.example_line, None);
        assert!(!g.text.contains("END:'"));
    }

    #[test]
    fn refusals() {
        let screen = Screen::Cga320 {
            mode5: false,
            color_select: 0x20,
        };
        assert!(program(&params(screen, &[], 1)).is_err());
        let big = [SpriteData {
            width: 321,
            height: 10,
            frames: vec![vec![0; 81 * 10 * 2]],
        }];
        assert!(program(&params(screen, &big, 1)).is_err());
        let one = [sprite(screen, Size::new(8, 8), 1)];
        assert!(program(&params(screen, &one, 17)).is_err());
        // 200×100 en 10h : 4 + 4 × 25 × 100 octets par image, deux images,
        // et plus de 40 000 caractères de DATA.
        let screen = Screen::Ega10h { palette: [0; 16] };
        let full = [sprite(screen, Size::new(200, 100), 1)];
        let err = program(&params(screen, &full, 0)).unwrap_err().to_string();
        assert!(err.contains("60200"), "{err}");
        let mut p = params(screen, &one, 0);
        p.start = 65_000;
        p.step = 100;
        assert!(program(&p).is_err());
    }
}
