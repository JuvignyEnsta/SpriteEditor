//! Mattel Aquarius et Aquarius II : sprites en **blocs semi-graphiques**
//! (machine `aquarius`, mode `sw-blocks`), modèle de l'écran, programme
//! BASIC de lancement et cassettes `.caq`.
//!
//! Références : section `[aquarius]` de `docs/hardware/verification.md`
//! (MAME 0.264 `aquarius.cpp`, `aquarius_v.cpp`, `aquarius_caq.cpp`,
//! `bus/aquarius/ram.cpp` ; ROM S1 et S2 désassemblées ; relevés de
//! `sprite-verify aquarius`). Règles de l'écran :
//! [`sprite_hardware::profiles::aquarius`].
//!
//! ## Frame (`.aqf`)
//!
//! Largeur `W` et hauteur `H` en cellules (1 octet chacune, `W` ≤ 40,
//! `H` ≤ 24), puis `H` rangées de `W` cellules de **2 octets** : code du
//! caractère semi-graphique (`$A0`–`$BF`, `$E0`–`$FF`, écrit en `$3000 + n`)
//! puis octet de couleur (encre bits 7–4, papier bits 3–0, écrit en `$3400
//! + n`). **Cellule transparente : `$00`, `$FF`** (non écrite ; `$00`
//! n'est jamais un code semi-graphique). Taille : `2 + 2·W·H` octets.
//!
//! Forme canonique d'une cellule : le bloc en haut à gauche est en couleur
//! de **papier** (bit 0 du code à 0) ; l'autre couleur éventuelle est
//! l'encre ; une cellule unie est `$A0` avec encre = papier. Une frame ne
//! contient donc jamais deux octets nuls de suite : le chargeur de cassette
//! de la ROM, qui s'arrête après **10 octets nuls consécutifs**, la lit en
//! entier.
//!
//! ## Cassette `.caq` (`CLOAD`)
//!
//! Format lu par MAME (`aquarius_caq.cpp` : suite d'octets, chacun codé en
//! un bit de départ à 0, 8 bits de poids fort d'abord, deux bits d'arrêt à
//! 1) et écrit par `CSAVE` (ROM S2 : `$1C08`, `$1D25`, `$1D38`, `$1BBC`) :
//!
//! 1. synchronisation : 12 × `$FF`, puis `$00` ;
//! 2. nom sur **6 octets** (complété de `$00`) ;
//! 3. synchronisation : 12 × `$FF`, puis `$00` ;
//! 4. le programme, de `TXTTAB` à `VARTAB − 1` ;
//! 5. 15 octets `$00`.
//!
//! `CLOAD` (`$1C2C`) attend la touche `RETURN` (« `Press <PLAY>` »), cherche
//! 6 × `$FF` puis `$00` (`$1BCE`), compare le nom (aucun nom demandé :
//! le premier fichier), affiche « Found: NOM », range les octets à partir de
//! `TXTTAB` **jusqu'au dixième `$00` consécutif** (`$1D51`), fait de
//! l'adresse suivante le nouveau `VARTAB`, puis refait les liens des lignes
//! (`$0480`) : un bloc de code placé **après** la fin du programme est donc
//! chargé avec lui et protégé des variables (elles commencent après lui).
//!
//! ## Programme de lancement
//!
//! `TXTTAB` vaut `$3901` avec la ROM S2, `$38FA` avec la ROM S1 et `$3949`
//! sur l'Aquarius II (BASIC étendu) : le code
//! qui suit le programme n'a pas d'adresse fixe. Les deux lignes
//! ([`launcher`], 72 caractères au plus chacune pour pouvoir être tapées :
//! `$0DEA`) calculent son adresse à partir de `TXTTAB` (`PEEK(14415)`,
//! `PEEK(14416)`), la rangent dans le vecteur de `USR` (`$3804`, `$3805`)
//! puis appellent `USR(0)`, qui saute en `$3803` ; le code doit être
//! **relogeable**. Leur tokenisation ([`crunch`]) suit la routine de la ROM
//! (`$04C0`) et a été comparée à la mémoire de MAME après la frappe des
//! lignes (ROM S1 et S2, et Aquarius II, dont le BASIC étendu tokenise de
//! même les mots clés de la S2).

use crate::error::FormatError;
use sprite_core::{Frame, Point, Size, Transparency};
use sprite_hardware::ColorContext;
use sprite_hardware::profiles::aquarius::{
    COLUMNS, MOSAIC, ROWS, SPRITE_ROWS, basic, color_byte, mosaic_code, mosaic_pattern,
};
use sprite_i18n::tr;

/// Code d'une cellule transparente dans une frame `.aqf`.
pub const TRANSPARENT_CHAR: u8 = 0x00;
/// Octet de couleur d'une cellule transparente.
pub const TRANSPARENT_COLOR: u8 = 0xFF;
/// Largeur de l'image de MAME : 40 cellules + 2 de bordure de chaque côté.
pub const IMAGE_WIDTH: u32 = 352;
/// Hauteur de l'image de MAME : 25 rangées + 2 de bordure en haut et en bas.
pub const IMAGE_HEIGHT: u32 = 232;
/// Cellules de bordure à gauche et en haut de l'image de MAME.
pub const BORDER_CELLS: u32 = 2;

fn not_compliant(first: String) -> FormatError {
    FormatError::NotCompliant { count: 1, first }
}

/// Encode la cellule `(cx, cy)` (en cellules) de `frame` : `None` si elle
/// est entièrement transparente, sinon `(code, couleur)` sous forme
/// canonique (voir l'en-tête du module).
///
/// # Erreurs
/// [`FormatError::NotCompliant`] si la cellule est partiellement
/// transparente, a plus de 2 couleurs ou un bloc non uni.
pub fn encode_cell(
    ctx: &ColorContext,
    frame: &Frame,
    t: Transparency,
    cx: u32,
    cy: u32,
) -> Result<Option<(u8, u8)>, FormatError> {
    let origin = Point::new((cx * 8) as i32, (cy * 8) as i32);
    let rect = sprite_core::Rect::new(origin.x, origin.y, 8, 8);
    let opaque = rect.points().filter(|&p| frame.is_opaque(p, t)).count();
    if opaque == 0 {
        return Ok(None);
    }
    let code = |v: u32| ctx.codes.get(v as usize).map(|c| c.0);
    let fail = || {
        not_compliant(tr!(
            "cellule ({cx}, {cy}) : partiellement transparente, plus de 2 couleurs ou bloc non uni"
        ))
    };
    if opaque != 64 {
        return Err(fail());
    }
    let values = MOSAIC
        .cell_values(frame, origin, t, |a, b| code(a) == code(b))
        .map_err(|_| fail())?;
    let codes: Vec<u32> = values
        .iter()
        .map(|v| v.and_then(code).ok_or_else(fail))
        .collect::<Result<_, _>>()?;
    let paper = codes[0];
    let ink = codes.iter().copied().find(|&c| c != paper).unwrap_or(paper);
    if paper > 15 || ink > 15 || codes.iter().any(|&c| c != paper && c != ink) {
        return Err(fail());
    }
    let pattern = MOSAIC.pattern(|k| codes[k] != paper);
    Ok(Some((
        mosaic_code(pattern),
        color_byte(ink as u8, paper as u8),
    )))
}

/// Taille en octets d'une frame `.aqf` de `size` points.
pub fn encoded_len(size: Size) -> usize {
    2 + 2 * (size.width / 8) as usize * (size.height / 8) as usize
}

/// Encode une frame (format `.aqf`).
///
/// ```
/// use sprite_core::{Ink, Point, Project, SpriteRef, Size, Transparency};
/// use sprite_formats::native::aquarius::encode_frame;
/// use sprite_hardware::{ColorContext, find_mode, model::default_palette};
/// let (_, mode) = find_mode("aquarius", "sw-blocks").unwrap();
/// let mut p = Project::new("t", "aquarius", "sw-blocks", default_palette(mode), Size::new(16, 8), 0).unwrap();
/// let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
/// for pt in Size::new(8, 8).rect().points() {
///     f.paint(pt, Ink::Color(if pt.x >= 4 && pt.y >= 5 { 7 } else { 1 }), Transparency::Mask);
/// }
/// for x in 8..16 { for y in 0..8 { f.paint(Point::new(x, y), Ink::Erase, Transparency::Mask); } }
/// let sprite = &p.sheets[0].sprites[0];
/// let cc = ColorContext::for_sprite(mode, &p, sprite);
/// let bytes = encode_frame(&cc, &sprite.animations[0].frames[0], Transparency::Mask).unwrap();
/// // Bloc en bas à droite blanc (encre 7) sur papier rouge (1) ; cellule transparente.
/// assert_eq!(bytes, vec![2, 1, 0xE0, 0x71, 0x00, 0xFF]);
/// ```
///
/// # Erreurs
/// Taille qui n'est pas un multiple de 8×8 ou dépasse 40 × 24 cellules ;
/// cellule non conforme ([`encode_cell`]).
pub fn encode_frame(
    ctx: &ColorContext,
    frame: &Frame,
    t: Transparency,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let (w, h) = (size.width / 8, size.height / 8);
    if !size.width.is_multiple_of(8)
        || !size.height.is_multiple_of(8)
        || w > COLUMNS
        || h > SPRITE_ROWS
    {
        return Err(not_compliant(tr!(
            "taille {}×{} : multiple de 8×8 attendu, 40 × 24 cellules au plus",
            size.width,
            size.height
        )));
    }
    let mut out = vec![w as u8, h as u8];
    for cy in 0..h {
        for cx in 0..w {
            match encode_cell(ctx, frame, t, cx, cy)? {
                None => out.extend([TRANSPARENT_CHAR, TRANSPARENT_COLOR]),
                Some((code, color)) => out.extend([code, color]),
            }
        }
    }
    Ok(out)
}

/// Motif de points (8 octets, bit 7 = point de gauche) d'un caractère
/// **semi-graphique**, calculé à partir du découpage ([`MOSAIC`]) ; `None`
/// pour un autre code (glyphe de la ROM, que ce modèle ne connaît pas).
pub fn mosaic_glyph(code: u8) -> Option<[u8; 8]> {
    let pattern = mosaic_pattern(code)?;
    let mut rows = [0u8; 8];
    for (k, rect) in MOSAIC.block_rects(Point::new(0, 0)).iter().enumerate() {
        if pattern & (1 << k) == 0 {
            continue;
        }
        for p in rect.points() {
            rows[p.y as usize] |= 0x80 >> p.x;
        }
    }
    Some(rows)
}

/// Modèle de l'écran de l'Aquarius : 1 000 octets de caractères et
/// 1 000 octets de couleurs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Caractères (`$3000 + n`).
    pub chars: Vec<u8>,
    /// Couleurs (`$3400 + n`).
    pub colors: Vec<u8>,
}

impl Default for Screen {
    fn default() -> Self {
        Self::new()
    }
}

impl Screen {
    /// Écran effacé par `CLS` : espaces, encre noire sur papier 6.
    pub fn new() -> Self {
        let n = (COLUMNS * ROWS) as usize;
        Self {
            chars: vec![0x20; n],
            colors: vec![basic::CLS_COLOR; n],
        }
    }

    /// Écrit une frame `.aqf` à la colonne `col` (0 à 39) et à la rangée
    /// `row` des sprites (0 à 23, rangée `row + 1` de l'écran), comme la
    /// routine `aq_draw` : rien n'est écrit et `false` est rendu si
    /// `col + W > 40` ou `row + H > 24`.
    ///
    /// # Erreurs
    /// Frame tronquée.
    pub fn draw(&mut self, frame: &[u8], col: u8, row: u8) -> Result<bool, FormatError> {
        let (&w, &h) = (
            frame.first().ok_or_else(|| corrupt(tr!("frame vide")))?,
            frame.get(1).ok_or_else(|| corrupt(tr!("frame vide")))?,
        );
        let (w, h) = (u32::from(w), u32::from(h));
        if frame.len() < 2 + 2 * (w * h) as usize {
            return Err(corrupt(tr!("frame tronquée")));
        }
        // Même ordre de contrôle que la routine : hauteur, rangée, largeur,
        // colonne.
        if h == 0 {
            return Ok(true);
        }
        if u32::from(row) + h > SPRITE_ROWS {
            return Ok(false);
        }
        if w == 0 {
            return Ok(true);
        }
        if u32::from(col) + w > COLUMNS {
            return Ok(false);
        }
        for cy in 0..h {
            for cx in 0..w {
                let i = 2 + 2 * (cy * w + cx) as usize;
                let (code, color) = (frame[i], frame[i + 1]);
                if code == TRANSPARENT_CHAR {
                    continue;
                }
                let n = ((u32::from(row) + 1 + cy) * COLUMNS + u32::from(col) + cx) as usize;
                self.chars[n] = code;
                self.colors[n] = color;
            }
        }
        Ok(true)
    }

    /// Image de MAME (352 × 232, codes de couleur 0 à 15) : bordure de
    /// 2 cellules (3 en bas : 29 rangées de tuiles) faite de la cellule 0,
    /// puis les 40 × 25 cellules.
    ///
    /// # Erreurs
    /// Un caractère qui n'est pas semi-graphique (son glyphe vient de la
    /// ROM, absente du dépôt).
    pub fn render(&self) -> Result<Vec<u8>, FormatError> {
        let (w, h) = (IMAGE_WIDTH as usize, IMAGE_HEIGHT as usize);
        let mut out = vec![0u8; w * h];
        for ty in 0..h / 8 {
            for tx in 0..w / 8 {
                let inside =
                    (2..2 + ROWS as usize).contains(&ty) && (2..2 + COLUMNS as usize).contains(&tx);
                let n = if inside {
                    (ty - 2) * COLUMNS as usize + (tx - 2)
                } else {
                    0
                };
                let glyph = mosaic_glyph(self.chars[n]).ok_or_else(|| {
                    FormatError::Unsupported(tr!(
                        "caractère ${:02X} : glyphe de la ROM inconnu du modèle",
                        self.chars[n]
                    ))
                })?;
                let color = self.colors[n];
                for (y, bits) in glyph.iter().enumerate() {
                    for x in 0..8 {
                        let lit = bits & (0x80 >> x) != 0;
                        out[(ty * 8 + y) * w + tx * 8 + x] =
                            if lit { color >> 4 } else { color & 15 };
                    }
                }
            }
        }
        Ok(out)
    }
}

fn corrupt(what: String) -> FormatError {
    FormatError::Corrupt(tr!("frame Aquarius : {what}"))
}

/// Mémoire de l'Aquarius visée par le programme d'exemple (option
/// `memoire`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    /// Machine de base : 4 Ko (`$3000`–`$3FFF`, dont 2 Ko d'écran).
    K4,
    /// Cartouche de 4 Ko en `$4000` (MAME : `-exp ram4`).
    K8,
    /// Cartouche de 16 Ko (MAME : `-exp ram16`).
    K20,
    /// Cartouche de 32 Ko (MAME : `-exp ram32`).
    K36,
}

impl Memory {
    /// Toutes les tailles, de la plus petite à la plus grande.
    pub const ALL: [Memory; 4] = [Memory::K4, Memory::K8, Memory::K20, Memory::K36];

    /// Option `memoire` : `4`, `8`, `20` ou `36` (Ko).
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "4" => Some(Self::K4),
            "8" => Some(Self::K8),
            "20" => Some(Self::K20),
            "36" => Some(Self::K36),
            _ => None,
        }
    }

    /// Taille totale de la RAM en Ko.
    pub fn kib(self) -> u32 {
        match self {
            Self::K4 => 4,
            Self::K8 => 8,
            Self::K20 => 20,
            Self::K36 => 36,
        }
    }

    /// Dernier octet de RAM, trouvé par la ROM au démarrage (`$38AD`).
    pub fn top(self) -> u16 {
        match self {
            Self::K4 => 0x3FFF,
            Self::K8 => 0x4FFF,
            Self::K20 => 0x7FFF,
            Self::K36 => 0xBFFF,
        }
    }

    /// Carte d'extension de MAME 0.264 (`-exp`) ; `""` : aucune.
    pub fn mame_slot(self) -> &'static str {
        match self {
            Self::K4 => "",
            Self::K8 => "ram4",
            Self::K20 => "ram16",
            Self::K36 => "ram32",
        }
    }
}

/// Octets laissés libres au-dessus du programme chargé : variables des
/// lignes de lancement (`A`, `B`, `X` : 3 × 6 octets), et la marge de 48 octets
/// sous la pile exigée par la ROM (`$0BA9`, erreur « OM »), plus une
/// réserve pour la pile du BASIC.
pub const HEADROOM: u16 = 128;
/// Octets réservés aux chaînes sous le haut de la mémoire par la ROM
/// (`$384B` = haut − 50 : pile du BASIC).
pub const STRING_SPACE: u16 = 50;

/// Plus grande taille de **programme chargé** (`TXTTAB` à la fin du bloc de
/// code, octets nuls finaux compris) pour `memory`, valable sur les trois
/// ROM : elle est calculée avec le `TXTTAB` le plus haut, celui de
/// l'Aquarius II (`$3949`) ; la S2 (`$3901`) en a 72 de plus, la S1
/// (`$38FA`) 79.
pub fn max_program(memory: Memory) -> usize {
    usize::from(memory.top() - STRING_SPACE - HEADROOM - basic::TXTTAB_II + 1)
}

/// Mots clés du BASIC de l'Aquarius (ROM S1 et S2, table en `$0245`) :
/// le mot d'indice `k` est remplacé par le jeton `$80 + k`.
pub const KEYWORDS: [&str; 75] = [
    "END", "FOR", "NEXT", "DATA", "INPUT", "DIM", "READ", "LET", "GOTO", "RUN", "IF", "RESTORE",
    "GOSUB", "RETURN", "REM", "STOP", "ON", "LPRINT", "COPY", "DEF", "POKE", "PRINT", "CONT",
    "LIST", "LLIST", "CLEAR", "CLOAD", "CSAVE", "PSET", "PRESET", "SOUND", "NEW", "TAB(", "TO",
    "FN", "SPC(", "INKEY$", "THEN", "NOT", "STEP", "+", "-", "*", "/", "^", "AND", "OR", ">", "=",
    "<", "SGN", "INT", "ABS", "USR", "FRE", "LPOS", "POS", "SQR", "RND", "LOG", "EXP", "COS",
    "SIN", "TAN", "ATN", "PEEK", "LEN", "STR$", "VAL", "ASC", "CHR$", "LEFT$", "RIGHT$", "MID$",
    "POINT",
];

/// Jeton de `DATA`.
const DATA_TOKEN: u8 = 0x83;
/// Jeton de `REM`.
const REM_TOKEN: u8 = 0x8E;
/// Jeton de `PRINT` (`?` en est l'abréviation).
const PRINT_TOKEN: u8 = 0x95;

/// Tokenise le corps d'une ligne (sans son numéro) comme la routine de la
/// ROM (`$04C0`) : espaces, chiffres, `:` et `;` recopiés ; texte entre
/// guillemets recopié ; `?` devient `PRINT` ; ailleurs, minuscules mises en
/// majuscules et premier mot de [`KEYWORDS`] (dans l'ordre de la table)
/// qui commence à la position courante remplacé par son jeton ; après
/// `DATA`, recopie jusqu'au `:` ; après `REM`, jusqu'à la fin. (Seule
/// différence : la ROM accepte aussi `GO TO` en deux mots ; ce module ne
/// l'écrit jamais.)
///
/// ```
/// use sprite_formats::native::aquarius::crunch;
/// assert_eq!(crunch("A=PEEK(1)"), b"A\xB0\xC1(1)");
/// assert_eq!(crunch("?\"to\":rem to"), b"\x95\"to\":\x8E to");
/// ```
pub fn crunch(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut in_data = false;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' {
            // Chaîne : recopiée jusqu'au guillemet fermant compris.
            let end = bytes[i + 1..]
                .iter()
                .position(|&b| b == b'"')
                .map_or(bytes.len(), |k| i + 2 + k);
            out.extend_from_slice(&bytes[i..end]);
            i = end;
            continue;
        }
        if c == b' ' || in_data || (b'0'..=b';').contains(&c) {
            if c == b':' {
                in_data = false;
            }
            out.push(c);
            i += 1;
            continue;
        }
        if c == b'?' {
            out.push(PRINT_TOKEN);
            i += 1;
            continue;
        }
        let rest: Vec<u8> = bytes[i..].iter().map(u8::to_ascii_uppercase).collect();
        match KEYWORDS.iter().position(|k| rest.starts_with(k.as_bytes())) {
            Some(k) => {
                let token = 0x80 + k as u8;
                out.push(token);
                i += KEYWORDS[k].len();
                if token == REM_TOKEN {
                    out.extend_from_slice(&bytes[i..]);
                    break;
                }
                in_data = token == DATA_TOKEN;
            }
            None => {
                out.push(rest[0]);
                i += 1;
            }
        }
    }
    out
}

/// Plus longue ligne que l'éditeur de la ROM accepte au clavier, numéro
/// compris (`$0DEA` : au-delà, la touche sonne et le caractère est
/// ignoré).
pub const MAX_TYPED_LINE: usize = 72;

/// Numéros des deux lignes de lancement.
pub const LAUNCHER_LINES: [u16; 2] = [10, 20];

/// Texte des deux lignes de lancement (tel qu'on les tape, 72 caractères
/// au plus chacune) pour un code placé `offset` octets après `TXTTAB`.
pub fn launcher_text(offset: u16) -> [String; 2] {
    [
        format!(
            "{} A=PEEK({})+256*PEEK({})+{offset}:B=INT(A/256)",
            LAUNCHER_LINES[0],
            basic::TXTTAB_PTR,
            basic::TXTTAB_PTR + 1
        ),
        format!(
            "{} POKE{},A-256*B:POKE{},B:X=USR(0)",
            LAUNCHER_LINES[1],
            basic::USR_ADDRESS,
            basic::USR_ADDRESS + 1
        ),
    ]
}

/// Lignes `(numéro, texte)` rangées en mémoire à partir de `base` : lien,
/// numéro, corps tokenisé ([`crunch`] ; l'espace qui suit le numéro est
/// sauté par la ROM), `$00`, puis les deux `$00` de fin du programme.
pub fn program_bytes(base: u16, lines: &[(u16, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    for &(number, text) in lines {
        let body = crunch(text.trim_start());
        let next = base + (out.len() + 2 + 2 + body.len() + 1) as u16;
        out.extend(next.to_le_bytes());
        out.extend(number.to_le_bytes());
        out.extend(body);
        out.push(0);
    }
    out.extend([0, 0]);
    out
}

/// Programme BASIC de lancement tel que la ROM S2 le range en `TXTTAB`
/// (`$3901`) : lignes 10 et 20 ([`launcher_text`]), puis les deux `$00` de
/// fin. Sa longueur est l'`offset` du code qui le suit ; la ligne 10
/// contient ce nombre (point fixe calculé ici). Avec la ROM S1 (`TXTTAB` =
/// `$38FA`), seuls les liens diffèrent, et `CLOAD` les refait.
///
/// ```
/// use sprite_formats::native::aquarius::launcher;
/// let p = launcher();
/// assert_eq!(&p[2..4], &[10, 0]);           // ligne 10
/// assert_eq!(&p[p.len() - 3..], &[0, 0, 0]); // fin de ligne, fin du programme
/// ```
pub fn launcher() -> Vec<u8> {
    launcher_at(basic::TXTTAB_S2)
}

/// Lignes de lancement rangées à partir de `base` (`TXTTAB` : `$3901` avec
/// la ROM S2, `$38FA` avec la S1, `$3949` sur l'Aquarius II) ; même
/// longueur pour toute base.
pub fn launcher_at(base: u16) -> Vec<u8> {
    let lines = |offset: u16| -> Vec<(u16, String)> {
        launcher_text(offset)
            .into_iter()
            .map(|l| {
                let (n, t) = l.split_once(' ').unwrap_or(("0", ""));
                (n.parse().unwrap_or(0), t.to_owned())
            })
            .collect()
    };
    let bytes = |offset: u16| {
        let l = lines(offset);
        let refs: Vec<(u16, &str)> = l.iter().map(|(n, t)| (*n, t.as_str())).collect();
        program_bytes(base, &refs)
    };
    let mut offset = 0u16;
    loop {
        let out = bytes(offset);
        if out.len() == usize::from(offset) {
            return out;
        }
        offset = out.len() as u16;
    }
}

/// Octets de synchronisation `$FF` avant le nom et avant les données.
const SYNC_FF: usize = 12;
/// Octets nuls écrits par `CSAVE` après les données.
const TRAILER: usize = 15;

/// Cassette `.caq` d'un programme : `program` = octets de `TXTTAB` à
/// `VARTAB − 1` (lignes, fin du programme, et éventuellement le code qui
/// la suit).
///
/// ```
/// use sprite_formats::native::aquarius::{caq, read_caq};
/// let c = caq("DEMO", &[1, 2, 3]).unwrap();
/// assert_eq!(c.len(), 13 + 6 + 13 + 3 + 15);
/// let f = read_caq(&c).unwrap();
/// assert_eq!((f.name.as_str(), &f.data[..3]), ("DEMO", &[1u8, 2, 3][..]));
/// ```
///
/// # Erreurs
/// Nom vide, de plus de 6 caractères ou hors des majuscules et chiffres
/// ASCII ; programme contenant 10 octets nuls consécutifs (`CLOAD`
/// s'arrêterait avant la fin).
pub fn caq(name: &str, program: &[u8]) -> Result<Vec<u8>, FormatError> {
    if name.is_empty()
        || name.len() > 6
        || !name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return Err(FormatError::Unsupported(tr!(
            "nom de cassette « {name} » : 1 à 6 lettres majuscules ou chiffres"
        )));
    }
    if let Some(at) = zero_run(program, 10) {
        return Err(FormatError::Unsupported(tr!(
            "10 octets nuls consécutifs à l'octet {at} du programme : CLOAD s'arrêterait là"
        )));
    }
    let mut out = vec![0xFF; SYNC_FF];
    out.push(0);
    let mut padded = [0u8; 6];
    padded[..name.len()].copy_from_slice(name.as_bytes());
    out.extend(padded);
    out.extend([0xFF; SYNC_FF]);
    out.push(0);
    out.extend_from_slice(program);
    out.extend([0; TRAILER]);
    Ok(out)
}

/// Début de la première suite de `n` octets nuls de `bytes`.
fn zero_run(bytes: &[u8], n: usize) -> Option<usize> {
    bytes.windows(n).position(|w| w.iter().all(|&b| b == 0))
}

/// Fichier relu d'une cassette `.caq`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaqFile {
    /// Nom (sans les `$00` de remplissage).
    pub name: String,
    /// Octets rangés par `CLOAD` à partir de `TXTTAB` : jusqu'au dixième
    /// `$00` consécutif compris, comme la ROM.
    pub data: Vec<u8>,
}

/// Relit une cassette comme `CLOAD` : synchronisation (6 × `$FF` au moins
/// puis `$00`), nom, synchronisation, puis octets jusqu'au dixième nul
/// consécutif.
///
/// # Erreurs
/// Synchronisation absente, fichier tronqué ou sans fin de chargement.
pub fn read_caq(bytes: &[u8]) -> Result<CaqFile, FormatError> {
    let bad = |what: String| FormatError::Corrupt(tr!("cassette Aquarius : {what}"));
    let sync = |from: usize| -> Option<usize> {
        let mut i = from;
        let mut ff = 0;
        loop {
            match *bytes.get(i)? {
                0xFF => ff += 1,
                0x00 if ff >= 6 => return Some(i + 1),
                _ => ff = 0,
            }
            i += 1;
        }
    };
    let at = sync(0).ok_or_else(|| bad(tr!("synchronisation absente")))?;
    let name: String = bytes
        .get(at..at + 6)
        .ok_or_else(|| bad(tr!("nom tronqué")))?
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| char::from(b))
        .collect();
    let at = sync(at + 6).ok_or_else(|| bad(tr!("synchronisation des données absente")))?;
    let rest = bytes.get(at..).unwrap_or_default();
    let end =
        zero_run(rest, 10).ok_or_else(|| bad(tr!("pas de fin de chargement (10 octets nuls)")))?;
    Ok(CaqFile {
        name,
        data: rest[..end + 10].to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_follow_the_two_by_three_layout() {
        // Haut gauche : lignes 0–2, points 0–3 ; bas droite : lignes 5–7.
        assert_eq!(
            mosaic_glyph(0xA1).unwrap(),
            [0xF0, 0xF0, 0xF0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            mosaic_glyph(0xE0).unwrap(),
            [0, 0, 0, 0, 0, 0x0F, 0x0F, 0x0F]
        );
        assert_eq!(mosaic_glyph(0xAC).unwrap(), [0, 0, 0, 0xFF, 0xFF, 0, 0, 0]);
        assert_eq!(mosaic_glyph(0xFF).unwrap(), [0xFF; 8]);
        assert_eq!(mosaic_glyph(0x41), None);
    }

    #[test]
    fn screen_draw_refuses_the_edges_and_renders_the_border() {
        let mut s = Screen::new();
        s.chars.fill(0xA0);
        s.colors.fill(color_byte(0, 4));
        s.colors[0] = color_byte(0, 2);
        let frame = [2, 1, 0xFF, 0x70, 0x00, 0xFF];
        assert!(s.draw(&frame, 38, 23).unwrap());
        assert!(!s.draw(&frame, 39, 0).unwrap());
        assert!(!s.draw(&frame, 0, 24).unwrap());
        // (38, 23) → rangée 24 de l'écran ; cellule transparente non écrite.
        assert_eq!(s.chars[24 * 40 + 38], 0xFF);
        assert_eq!(s.chars[24 * 40 + 39], 0xA0);
        let img = s.render().unwrap();
        assert_eq!(img.len(), 352 * 232);
        // Bordure : papier de la cellule 0 (2), partout autour.
        assert_eq!(img[0], 2);
        assert_eq!(img[231 * 352 + 351], 2);
        // Cellule 0 elle-même, en (16, 16).
        assert_eq!(img[16 * 352 + 16], 2);
        // Cellule (38, 24) pleine, encre 7.
        assert_eq!(img[(16 + 24 * 8) * 352 + 16 + 38 * 8], 7);
        s.chars[5] = 0x41;
        assert!(s.render().is_err());
    }

    #[test]
    fn launcher_is_a_fixed_point_and_typable() {
        let p = launcher();
        let offset = p.len() as u16;
        let text = launcher_text(offset);
        assert!(text[0].contains(&format!("+{offset}:")));
        assert!(text.iter().all(|l| l.len() <= MAX_TYPED_LINE), "{text:?}");
        // Lien de la ligne 10 vers la ligne 20, de la ligne 20 vers la fin.
        let link = u16::from_le_bytes([p[0], p[1]]);
        let second = usize::from(link - basic::TXTTAB_S2);
        assert_eq!(&p[second + 2..second + 4], &[20, 0]);
        assert_eq!(
            u16::from_le_bytes([p[second], p[second + 1]]),
            basic::TXTTAB_S2 + offset - 2
        );
        assert!(!p[4..second - 1].contains(&0));
    }

    #[test]
    fn crunch_follows_the_rom_rules() {
        // Premier mot de la table : « TO » avant « TOTAL » n'existe pas,
        // mais ATN est après TAN ; « INT » avant « INKEY$ » n'est pas un
        // préfixe.
        assert_eq!(crunch("total"), b"\xA1TAL");
        assert_eq!(crunch("X=USR(0)"), b"X\xB0\xB5(0)");
        assert_eq!(crunch("DATA print,1:PRINT"), b"\x83 print,1:\x95");
        assert_eq!(crunch("A$=\"PEEK\""), b"A$\xB0\"PEEK\"");
        assert_eq!(crunch("pset(1,2)"), b"\x9C(1,2)");
        assert_eq!(KEYWORDS[0x4A], "POINT");
    }

    #[test]
    fn caq_layout_and_ten_zero_rule() {
        let c = caq("SPRITE", &[0x10, 0, 0, 7]).unwrap();
        assert!(c[..12].iter().all(|&b| b == 0xFF));
        assert_eq!(c[12], 0);
        assert_eq!(&c[13..19], b"SPRITE");
        assert!(c[19..31].iter().all(|&b| b == 0xFF));
        assert_eq!(c[31], 0);
        assert_eq!(&c[32..36], &[0x10, 0, 0, 7]);
        assert!(c[36..].iter().all(|&b| b == 0) && c.len() == 36 + 15);
        let f = read_caq(&c).unwrap();
        assert_eq!(f.data, [&[0x10, 0, 0, 7][..], &[0; 10]].concat());
        assert!(caq("SPRITE", &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2]).is_err());
        assert!(caq("sprite", &[1]).is_err());
        assert!(caq("TROPLONG", &[1]).is_err());
        assert!(read_caq(&[1, 2, 3]).is_err());
    }

    #[test]
    fn memory_sizes() {
        assert_eq!(
            Memory::ALL.map(Memory::top),
            [0x3FFF, 0x4FFF, 0x7FFF, 0xBFFF]
        );
        assert_eq!(Memory::parse("20"), Some(Memory::K20));
        assert_eq!(Memory::parse("16"), None);
        assert_eq!(max_program(Memory::K4), 0x3FFF - 50 - 128 - 0x3949 + 1);
        // TXTTAB de l'Aquarius II : le plus haut des trois ROM.
        const { assert!(basic::TXTTAB_II > basic::TXTTAB_S2 && basic::TXTTAB_S2 > basic::TXTTAB_S1) };
    }

    #[test]
    fn extended_tokens_follow_the_s2_table() {
        // Jetons du BASIC étendu (relevés dans MAME) : après le dernier jeton
        // de la S2 ($CA), sans mot commun avec la table de la ROM.
        assert_eq!(0x80 + KEYWORDS.len() - 1, 0xCA);
        const { assert!(basic::EXTENDED_FIRST_TOKEN > 0xCA) };
        assert!(
            basic::EXTENDED_KEYWORDS
                .iter()
                .all(|k| !KEYWORDS.contains(k))
        );
        // Sur la S2, « XOR » n'est pas un mot clé : X puis le jeton de OR.
        assert_eq!(crunch("XOR"), b"X\xAE");
    }
}
