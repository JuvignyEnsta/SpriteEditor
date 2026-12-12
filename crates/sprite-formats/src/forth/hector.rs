//! Micronique Hector HRX, MX40c et MX80c : programme pour le **Forth
//! Pampuk** en ROM, sans code machine (exporteur `hector-forth`, ADR-082).
//!
//! Référence : `[hector-forth]` dans `docs/hardware/verification.md`
//! (désassemblage du Forth de la ROM du HRX par D. Contant, ROM des
//! modèles relues, dictionnaire relevé dans MAME 0.264 sur le HRX, le MX40c
//! et le MX80c, mesures).
//!
//! ## Dialecte
//!
//! « Forth Pampuk » (bannière de la ROM) : un **fig-FORTH** (en-têtes
//! nom/lien/code, `n VARIABLE nom` avec valeur initiale, `<BUILDS DOES>`,
//! `ENDIF`, `MINUS`, `-DUP`, `WORD` qui range le mot en `HERE`, `DIGIT`
//! `( c base -- n vrai | faux )`) complété de quelques mots FORTH-79
//! (`EXIT`, `PICK`, `ROLL`, `2DUP`, `NOT`) et des mots de l'Hector. Le
//! programme n'utilise que des mots relevés dans le dictionnaire des trois
//! ROM, dont :
//!
//! - `VC@ ( a -- c )`, `VC! ( c a -- )`, `VFILL ( a n c -- )` : accès à la
//!   **mémoire vidéo** `$C000`–`$FFFF`. La ROM encadre l'accès par
//!   `RST $18` (écriture en `$0800` : vidéo visible ; en `$0808` : RAM de
//!   programme). Un `C!` en `$0800` ne convient pas : le Forth garde ses
//!   variables (`$FF42`–`$FFB6`), sa pile de retour et ses tampons d'écran
//!   dans la RAM de programme de cette banque ; mesuré dans MAME, le mode
//!   lent (par défaut sur le HRX) rétablit la RAM de programme à chaque
//!   primitive (`?STACK` écrit `$0808`), et en mode rapide `;S` lit alors
//!   la pile de retour dans la mémoire vidéo et la machine se bloque ;
//! - `COLOR ( c0 c1 c2 c3 -- )` (registres `$1000` et `$1800`) et
//!   `BRIGHT ( n -- )` : `0 BRIGHT` met la couleur 2 en **demi-teinte**
//!   (bit 6 de `$1800`), `1 BRIGHT` la remet en pleine intensité (relevé
//!   dans MAME : `$1800` = `$30` puis `$70` après `0 BRIGHT`).
//!
//! ## Programme
//!
//! Chaque frame est encodée au format `hector-hr` (en-tête de 13 octets et
//! quatre décalages précalculés, voir [`crate::native::hector`]) et compilée
//! dans le dictionnaire par le mot `H,`, qui lit une chaîne hexadécimale
//! (deux chiffres par octet) dans le flot d'entrée. Mots fournis :
//!
//! - `AFFICHE ( x y s f t -- )` : frame `f` du sprite `s` au pixel `(x, y)`
//!   de l'écran (0–255, 0–227) ; écran = (écran AND masque) OR données,
//!   octet par octet (`VC@`, `VC!`) ; si `t` désigne un tampon (0 à
//!   `NB` − 1), les octets recouverts y sont d'abord sauvés. Rien n'est
//!   dessiné (tampon inchangé) si `x` ou `y` est négatif, si `x + w > 256`,
//!   si `y + h > 228`, ou si le sprite ou la frame n'existe pas ;
//! - `RESTAURE ( t -- )` : remet ce que le dernier `AFFICHE` avec ce tampon
//!   a recouvert, puis vide le tampon (sans effet sur un tampon vide) ;
//! - `COULEURS ( -- )` : `COLOR` et `BRIGHT` d'après la palette ;
//! - avec l'exemple : `FOND ( -- )` (motif des quatre registres) et
//!   `DEMO ( -- )`.
//!
//! ## Texte et cassette
//!
//! Le texte n'a que des majuscules ASCII et des lignes de **37 caractères
//! au plus** : un écran du Forth fait 21 lignes de 38 caractères
//! interprétées à la suite, et un espace final sépare ainsi toujours le
//! dernier mot d'une ligne du premier de la suivante. Une définition (`:`
//! … `;`) n'est jamais coupée entre deux écrans (`-->` n'est pas immédiat
//! dans ce Forth) ; chaque écran sauf le dernier se termine par `-->`. Le
//! `.fth` ne contient pas ces `-->` : il se tape tel quel au clavier.
//!
//! ## Mémoire
//!
//! Après `COLD`, le dictionnaire commence en `$6000` (`DP`) et ne doit pas
//! dépasser `FIRST` = `$DDBC` (premier tampon d'écran ; `?STACK` signale
//! « DICTIONNAIRE PLEIN » au-delà) : 32 188 octets. [`dictionary_bytes`]
//! calcule **exactement** ce que le programme y occupe (en-têtes, corps des
//! définitions, données, tampons) ; le programme est refusé si la fin
//! dépasse `FIRST` − [`MARGIN`] (place de `WORD`, qui écrit le mot lu en
//! `HERE`). Les données peuvent dépasser `$C000` : elles sont lues par `C@`
//! dans la RAM de programme.

use crate::error::FormatError;
use crate::native::hector::{BYTES_PER_LINE, LINES, Screen};
use crate::native::hector_for::{self, SCREEN_LINES};
use sprite_core::Size;
use sprite_i18n::tr;

/// Début du dictionnaire après `COLD` (`DP`).
pub const DICT_START: usize = 0x6000;

/// Premier tampon d'écran (`FIRST`) : fin du dictionnaire.
pub const FIRST: usize = 0xDDBC;

/// Marge laissée sous `FIRST` (mot lu par `WORD` en `HERE`, `PAD`).
pub const MARGIN: usize = 128;

/// Longueur maximale d'une ligne du programme.
pub const MAX_LINE: usize = 37;

/// Octets de données hexadécimales par ligne `H,`.
const HEX_PER_LINE: usize = 17;

/// En-tête d'un tampon de fond : adresse vidéo, largeur en octets, hauteur
/// (trois mots).
pub const BUFFER_HEADER: usize = 6;

/// Un sprite : taille et frames encodées au format `hector-hr`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteData {
    /// Taille en pixels.
    pub size: Size,
    /// Frames encodées (`native::hector::encode_frame`).
    pub frames: Vec<Vec<u8>>,
}

/// Animation de l'exemple : frames du sprite 0 de `x` = `xs` à `xe` − 1 sur
/// la ligne `y`, un pixel par pas, le tampon 0 restaurant le fond.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Animation {
    /// Ligne.
    pub y: u8,
    /// Première colonne.
    pub xs: u8,
    /// Colonne de fin (exclue).
    pub xe: u8,
}

/// Programme d'exemple (`DEMO`) : fond, frame 0 du sprite 0 aux positions
/// `statics`, puis l'animation éventuelle ; attend une touche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    /// Positions (x, y) des copies fixes.
    pub statics: Vec<(u8, u8)>,
    /// Animation (absente sans tampon ou sans place à l'écran).
    pub animation: Option<Animation>,
}

/// Motif du fond de `FOND` : lignes paires `$E4`, impaires `$1B` (les
/// quatre registres `0 1 2 3` puis `3 2 1 0`).
pub const PATTERN: [u8; 2] = [0xE4, 0x1B];

/// Plan de l'exemple pour un premier sprite `w`×`h` : copies fixes de
/// `crate::export::hector_example_positions`, puis, s'il y a un tampon et
/// la place, une animation quatre pixels sous la plus basse, de `x` = 4
/// sur 64 pixels au plus (sans dépasser la colonne 243).
pub fn example_plan(w: u32, h: u32, slots: u8) -> Example {
    let statics = crate::export::hector_example_positions(w, h);
    let bottom = statics
        .iter()
        .map(|&(_, y)| u32::from(y) + h)
        .max()
        .unwrap_or(0);
    let y = bottom + 4;
    let xs = 4u32;
    let xe = (xs + 64).min(245u32.saturating_sub(w));
    let animation = (slots > 0 && y + h <= LINES && xe > xs).then_some(Animation {
        y: y as u8,
        xs: xs as u8,
        xe: xe as u8,
    });
    Example { statics, animation }
}

/// Paramètres du programme.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Titre (commentaire de tête, nom des écrans sur cassette).
    pub title: &'a str,
    /// Sprites (au moins un).
    pub sprites: &'a [SpriteData],
    /// Codes des quatre registres (palette de 4 entrées, codes 0–15).
    pub codes: [u32; 4],
    /// Tampons de fond (0 à 16).
    pub slots: u8,
    /// Programme d'exemple.
    pub example: Option<Example>,
}

/// Occupation du dictionnaire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryUse {
    /// Octets des frames (`H,`).
    pub data: usize,
    /// Octets des tampons de fond.
    pub buffers: usize,
    /// Octets du reste (mots, tables, en-têtes).
    pub code: usize,
    /// Fin du programme (`HERE` après chargement dans un Forth neuf).
    pub end: usize,
    /// Fin admise (`FIRST` − [`MARGIN`]).
    pub limit: usize,
}

/// Programme généré.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte à taper (`.fth`, lignes séparées par `\n`, sans `-->`).
    pub text: String,
    /// Écrans de la cassette (avec `-->`).
    pub screens: Vec<hector_for::Screen>,
    /// Fichier `.for`.
    pub tape: Vec<u8>,
    /// Occupation du dictionnaire.
    pub memory: MemoryUse,
    /// Octets d'un tampon de fond (en-tête compris).
    pub buffer_bytes: usize,
}

/// Coupe une suite de mots en lignes de [`MAX_LINE`] caractères au plus
/// (lignes de suite décalées d'un espace). Un « mot » peut contenir des
/// espaces (`158 ,`) : il n'est pas coupé.
fn wrap(words: &[String]) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for w in words {
        if cur.is_empty() {
            cur = if lines.is_empty() {
                w.clone()
            } else {
                format!(" {w}")
            };
        } else if cur.len() + 1 + w.len() <= MAX_LINE {
            cur.push(' ');
            cur.push_str(w);
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = format!(" {w}");
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Découpe un texte source en mots ; un commentaire `( … )` reste un seul
/// mot (il ne doit pas être coupé : tapé au clavier, une ligne est
/// interprétée seule et `(` ne chercherait pas `)` sur la suivante), de
/// même qu'un groupe `0 VARIABLE NOM`.
fn words(src: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut it = src.split_whitespace();
    while let Some(w) = it.next() {
        if w == "(" {
            let mut c = w.to_owned();
            for x in it.by_ref() {
                c.push(' ');
                c.push_str(x);
                if x.ends_with(')') {
                    break;
                }
            }
            out.push(c);
        } else if w == "VARIABLE" || w == "CONSTANT" {
            let value = out.pop().unwrap_or_default();
            let name = it.next().unwrap_or_default();
            out.push(format!("{value} {w} {name}").trim_start().to_owned());
        } else {
            out.push(w.to_owned());
        }
    }
    out
}

/// Titre réduit aux caractères sûrs dans un commentaire `( … )` et un nom
/// d'écran : majuscules, chiffres, espace, `-`, `_`, `.`.
fn clean_title(title: &str) -> String {
    let t: String = crate::basic::ascii_text(title)
        .to_uppercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') {
                c
            } else {
                ' '
            }
        })
        .collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() { "SPRITES".into() } else { t }
}

/// Octets d'un tampon de fond : en-tête et plus grand bloc (hauteur ×
/// largeur en octets du décalage le plus large) parmi les sprites.
pub fn buffer_bytes(sprites: &[SpriteData]) -> usize {
    BUFFER_HEADER
        + sprites
            .iter()
            .map(|s| (s.size.height * (s.size.width + 3).div_ceil(4)) as usize)
            .max()
            .unwrap_or(0)
}

/// Mots du programme (définitions), indépendants des données.
fn code_units(p: &Params<'_>, first_frames: usize) -> Vec<Vec<String>> {
    let c = p.codes;
    let half = c[2] & 8 != 0;
    let mut units = vec![
        wrap(&words(
            "0 VARIABLE SX 0 VARIABLE SY 0 VARIABLE SH 0 VARIABLE SL 0 VARIABLE SB",
        )),
        wrap(&words(
            ": FA ( S F -- A ) OVER NS U< IF OVER 2 * SN + @ OVER SWAP U< IF \
             SWAP 2 * S1 + @ + 2 * FO + @ FD + EXIT ENDIF ENDIF 2DROP 0 ;",
        )),
        wrap(&words(
            ": PB ( B V -- B+2 V+1 ) DUP VC@ SB @ IF DUP SB @ C! 1 SB +! ENDIF \
             ROT DUP C@ ROT AND OVER 1+ C@ OR ROT DUP >R VC! 2+ R> 1+ ;",
        )),
        wrap(&words(
            ": AFFICHE ( X Y S F T -- ) >R FA DUP 0= IF 2DROP DROP R> DROP EXIT \
             ENDIF >R SY ! SX ! R> DUP C@ SH ! SX @ 3 AND 3 * 1+ OVER + DUP C@ \
             SL ! 1+ @ + SX @ 0< SY @ 0< OR SY @ 228 SH @ - > OR SX @ 4 / SL @ + \
             64 > OR IF DROP R> DROP EXIT ENDIF SY @ 64 * SX @ 4 / + -16384 + R> \
             DUP NB U< IF BS * BF + OVER OVER ! SL @ OVER 2+ ! SH @ OVER 4 + ! 6 \
             + ELSE DROP 0 ENDIF SB ! SH @ 0 DO SL @ 0 DO PB LOOP 64 SL @ - + \
             LOOP 2DROP ;",
        )),
        wrap(&words(
            ": RESTAURE ( T -- ) DUP NB U< 0= IF DROP EXIT ENDIF BS * BF + DUP 4 \
             + @ 0= IF DROP EXIT ENDIF DUP 2+ @ SL ! DUP 4 + @ SH ! 0 OVER 4 + ! \
             DUP @ SWAP 6 + SWAP SH @ 0 DO SL @ 0 DO OVER C@ OVER VC! SWAP 1+ \
             SWAP 1+ LOOP 64 SL @ - + LOOP 2DROP ;",
        )),
        wrap(&words(&format!(
            ": COULEURS {} {} {} {} COLOR {} BRIGHT ;",
            c[0] & 7,
            c[1] & 7,
            c[2] & 7,
            c[3] & 7,
            if half { 0 } else { 1 }
        ))),
    ];
    if let Some(ex) = &p.example {
        units.push(wrap(&words(
            ": FOND 228 0 DO I 64 * -16384 + 64 I 1 AND IF 27 ELSE 228 ENDIF \
             VFILL LOOP ;",
        )));
        // Une copie (`x y 0 0 255 AFFICHE`) n'est pas coupée.
        let mut demo = words(": DEMO COULEURS FOND");
        for &(x, y) in &ex.statics {
            demo.push(format!("{x} {y} 0 0 255 AFFICHE"));
        }
        if let Some(a) = ex.animation.filter(|_| p.slots > 0) {
            demo.extend(words(&format!(
                "0 BF 4 + ! {} {} DO 0 RESTAURE I {} 0 I {} - {first_frames} MOD 0 AFFICHE LOOP",
                a.xe, a.xs, a.y, a.xs
            )));
        }
        demo.extend(words("BEGIN ?TERMINAL UNTIL ;"));
        units.push(wrap(&demo));
    }
    units
}

/// Lignes `n , n , …` d'une table (paires non coupées).
fn table_lines(values: &[usize]) -> Vec<String> {
    let pairs: Vec<String> = values.iter().map(|v| format!("{v} ,")).collect();
    wrap(&pairs)
        .into_iter()
        .map(|l| l.trim_start().to_owned())
        .collect()
}

/// Génère le programme.
///
/// # Erreurs
/// Aucun sprite ou frame, plus de 16 tampons, programme trop grand pour le
/// dictionnaire (fin au-delà de `FIRST` − [`MARGIN`]).
///
/// # Exemple
///
/// ```
/// use sprite_core::Size;
/// use sprite_formats::forth::hector::{DICT_START, Params, SpriteData, program};
/// // Frame `hector-hr` d'un point opaque de valeur 3 : hauteur 1, puis pour
/// // chaque décalage largeur 1 et position du bloc ; blocs (masque, données).
/// let frame = vec![
///     1, 1, 13, 0, 1, 15, 0, 1, 17, 0, 1, 19, 0,
///     0xFC, 0x03, 0xF3, 0x0C, 0xCF, 0x30, 0x3F, 0xC0,
/// ];
/// let sprites = [SpriteData { size: Size::new(1, 1), frames: vec![frame] }];
/// let g = program(&Params {
///     title: "point",
///     sprites: &sprites,
///     codes: [0, 1, 7, 3],
///     slots: 0,
///     example: None,
/// })
/// .unwrap();
/// assert!(g.text.starts_with("( POINT )\nDECIMAL\n"));
/// assert!(g.text.contains("\nH, 01010D00010F00011100011300FC03F30C\nH, CF303FC0\n"));
/// assert_eq!(g.tape.len(), g.screens.len() * 822);
/// assert_eq!(g.memory.data, 21);
/// assert!(g.memory.end > DICT_START && g.memory.end <= g.memory.limit);
/// ```
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    if p.sprites.is_empty() || p.sprites.iter().any(|s| s.frames.is_empty()) {
        return Err(FormatError::Unsupported(tr!(
            "aucun sprite ou frame à exporter"
        )));
    }
    if p.slots > 16 {
        return Err(FormatError::Unsupported(tr!(
            "option fonds : {} hors de 0–16",
            p.slots
        )));
    }
    let title = clean_title(p.title);
    let mut units: Vec<Vec<String>> = vec![
        vec![
            format!("( {} )", truncate(&title, MAX_LINE - 4)),
            "DECIMAL".into(),
        ],
        // `DIGIT` ne connaît que les majuscules ; le Forth, lui, accepte les
        // mots en minuscules (mesuré dans MAME) : `HX` accepte les deux.
        wrap(&words(": HX DUP 96 > IF 32 - ENDIF 16 DIGIT DROP ;")),
        wrap(&words(
            ": H, BL WORD HERE COUNT 2 / DUP >R 0 DO DUP I 2 * + DUP C@ HX 16 * \
             SWAP 1+ C@ HX + HERE I + C! LOOP DROP R> ALLOT ;",
        )),
        vec!["HERE".into()],
    ];
    let mut offsets = Vec::new();
    let mut data = 0usize;
    for s in p.sprites {
        for f in &s.frames {
            offsets.push(data);
            data += f.len();
            for chunk in f.chunks(HEX_PER_LINE) {
                let hex: String = chunk.iter().map(|b| format!("{b:02X}")).collect();
                units.push(vec![format!("H, {hex}")]);
            }
        }
    }
    units.push(vec!["CONSTANT FD".into()]);
    let mut table = |name: &str, values: &[usize]| {
        let mut lines = vec!["HERE".to_owned()];
        lines.extend(table_lines(values));
        lines.push(format!("CONSTANT {name}"));
        // Chaque ligne est une unité : la valeur de HERE reste sur la pile
        // d'un écran à l'autre.
        units.extend(lines.into_iter().map(|l| vec![l]));
    };
    table("FO", &offsets);
    let mut first = Vec::new();
    let mut k = 0;
    for s in p.sprites {
        first.push(k);
        k += s.frames.len();
    }
    table("S1", &first);
    let counts: Vec<usize> = p.sprites.iter().map(|s| s.frames.len()).collect();
    table("SN", &counts);
    units.push(vec![format!("{} CONSTANT NS", p.sprites.len())]);
    let bsize = buffer_bytes(p.sprites);
    if p.slots > 0 {
        units.push(vec![format!("{} CONSTANT NB {bsize} CONSTANT BS", p.slots)]);
        units.push(vec![
            "HERE DUP NB BS * DUP ALLOT ERASE".into(),
            "CONSTANT BF".into(),
        ]);
    } else {
        units.push(vec![
            "0 CONSTANT NB 0 CONSTANT BS".into(),
            "0 CONSTANT BF".into(),
        ]);
    }
    units.extend(code_units(p, p.sprites[0].frames.len()));
    let lines: Vec<String> = units.iter().flatten().cloned().collect();
    debug_assert!(lines.iter().all(|l| l.len() <= MAX_LINE));
    let text = lines.join("\n") + "\n";
    let screens = pack(&units, &title);
    let tape = hector_for::build(&screens)?;
    let end = DICT_START + dictionary_bytes(&text)?;
    let buffers = usize::from(p.slots) * bsize;
    let memory = MemoryUse {
        data,
        buffers,
        code: end - DICT_START - data - buffers,
        end,
        limit: FIRST - MARGIN,
    };
    if end > memory.limit {
        return Err(FormatError::Unsupported(tr!(
            "programme Forth trop grand : {} octets de dictionnaire (données {data}, tampons {buffers}, mots {}) ; le Forth de l'Hector en offre {} de $6000 à $DDBC (marge de {MARGIN} comprise) ; réduire les frames (--opt frames=a-b), les sprites, leur taille ou les tampons (--opt fonds), ou retirer l'exemple (--opt exemple=non)",
            end - DICT_START,
            memory.code,
            memory.limit - DICT_START
        )));
    }
    Ok(Generated {
        text,
        screens,
        tape,
        memory,
        buffer_bytes: bsize,
    })
}

/// Tronque un texte ASCII.
fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect::<String>().trim_end().to_owned()
}

/// Range les unités dans des écrans de 21 lignes, sans couper une unité ;
/// chaque écran sauf le dernier finit par `-->`.
fn pack(units: &[Vec<String>], title: &str) -> Vec<hector_for::Screen> {
    let mut screens: Vec<Vec<String>> = vec![Vec::new()];
    for u in units {
        // Place réservée à `-->` dans tout écran qui n'est pas le dernier.
        let room = SCREEN_LINES - 1;
        let cur = screens.last().map_or(0, Vec::len);
        if cur + u.len() > room && cur > 0 {
            screens.push(Vec::new());
        }
        if let Some(s) = screens.last_mut() {
            s.extend(u.iter().cloned());
        }
    }
    let total = screens.len();
    screens
        .into_iter()
        .enumerate()
        .map(|(i, mut lines)| {
            if i + 1 < total {
                lines.push("-->".into());
            }
            let suffix = format!(" {}/{total}", i + 1);
            hector_for::Screen {
                name: format!(
                    "{}{suffix}",
                    truncate(title, hector_for::NAME_BYTES - suffix.len())
                ),
                lines,
            }
        })
        .collect()
}

/// Octets que le texte `src` ajoute au dictionnaire du Forth Pampuk.
///
/// Calcul exact pour le sous-ensemble produit par [`program`] :
/// en-tête d'une définition = 1 + longueur du nom + 2 (lien) + 2 (code) ;
/// dans une définition, 2 octets par mot, 4 par nombre (`LIT n`) sauf
/// `0 1 2 3` (constantes du dictionnaire), 4 pour `IF`, `ELSE`, `UNTIL`,
/// `LOOP` (mot et déplacement), 2 pour `DO` et `;`, rien pour `ENDIF` et
/// `BEGIN` ; `CONSTANT` et `VARIABLE` = en-tête + 2 ; `,` = 2 ; `ALLOT n`
/// = n ; `H, hex` = moitié des chiffres. Le résultat est comparé au `DP`
/// relu dans MAME par `sprite-verify hector-forth`.
///
/// # Erreurs
/// Mot inconnu hors d'une définition (texte hors du sous-ensemble).
pub fn dictionary_bytes(src: &str) -> Result<usize, FormatError> {
    let mut size = 0usize;
    let mut stack: Vec<i64> = Vec::new();
    let mut consts: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    let mut compiling = false;
    let mut it = src.split_whitespace();
    let bad =
        |w: &str| FormatError::Unsupported(tr!("mot Forth « {w} » hors du sous-ensemble calculé"));
    let header = |name: &str| 1 + name.len().min(31) + 2 + 2;
    while let Some(w) = it.next() {
        if w == "(" {
            for c in it.by_ref() {
                if c.ends_with(')') {
                    break;
                }
            }
            continue;
        }
        let number = w.parse::<i64>().ok();
        if compiling {
            size += match w {
                ";" => {
                    compiling = false;
                    2
                }
                "IF" | "ELSE" | "UNTIL" | "LOOP" | "+LOOP" | "AGAIN" | "WHILE" | "REPEAT" => 4,
                "ENDIF" | "THEN" | "BEGIN" => 0,
                "0" | "1" | "2" | "3" => 2,
                _ if number.is_some() => 4,
                _ => 2,
            };
            continue;
        }
        let mut pop = || stack.pop().ok_or_else(|| bad(w));
        match w {
            ":" => {
                let name = it.next().ok_or_else(|| bad(w))?;
                size += header(name);
                compiling = true;
            }
            "DECIMAL" | "-->" => {}
            "HERE" => stack.push((DICT_START + size) as i64),
            "DUP" => {
                let v = pop()?;
                stack.extend([v, v]);
            }
            "*" => {
                let (b, a) = (pop()?, pop()?);
                stack.push(a * b);
            }
            "ALLOT" => size += usize::try_from(pop()?).map_err(|_| bad(w))?,
            "ERASE" => {
                pop()?;
                pop()?;
            }
            "," => {
                pop()?;
                size += 2;
            }
            "CONSTANT" | "VARIABLE" => {
                let v = pop()?;
                let name = it.next().ok_or_else(|| bad(w))?;
                size += header(name) + 2;
                consts.insert(name.to_owned(), v);
            }
            "H," => size += it.next().ok_or_else(|| bad(w))?.len() / 2,
            _ => match number.or_else(|| consts.get(w).copied()) {
                Some(v) => stack.push(v),
                None => return Err(bad(w)),
            },
        }
    }
    Ok(size)
}

/// Contenu d'un tampon de fond du modèle.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Saved {
    video: usize,
    width: usize,
    height: usize,
    bytes: Vec<u8>,
}

/// Modèle de référence de `AFFICHE` et `RESTAURE` sur la mémoire vidéo
/// (même sémantique que le programme, entiers de 16 bits du Forth compris),
/// pour les tests et `sprite-verify`.
#[derive(Debug, Clone)]
pub struct Model<'a> {
    /// Écran.
    pub screen: Screen,
    sprites: &'a [SpriteData],
    buffers: Vec<Option<Saved>>,
}

impl<'a> Model<'a> {
    /// Écran rempli comme par `FOND` ([`PATTERN`]), tampons vides.
    pub fn new(sprites: &'a [SpriteData], slots: u8) -> Self {
        Self {
            screen: Screen::filled(&PATTERN),
            sprites,
            buffers: vec![None; usize::from(slots)],
        }
    }

    /// `x y s f t AFFICHE` ; vrai si quelque chose a été dessiné.
    pub fn affiche(&mut self, x: i32, y: i32, s: i32, f: i32, t: i32) -> bool {
        let u = |v: i32| v as u16 as usize;
        let Some(frame) = self.sprites.get(u(s)).and_then(|sp| sp.frames.get(u(f))) else {
            return false;
        };
        let h = usize::from(frame[0]);
        let e = 1 + 3 * (x & 3) as usize;
        let lw = usize::from(frame[e]);
        let block = usize::from(u16::from_le_bytes([frame[e + 1], frame[e + 2]]));
        if x < 0
            || y < 0
            || y as usize + h > LINES as usize
            || x as usize / 4 + lw > BYTES_PER_LINE as usize
        {
            return false;
        }
        let video = y as usize * BYTES_PER_LINE as usize + x as usize / 4;
        let mut saved = Vec::new();
        for row in 0..h {
            for b in 0..lw {
                let at = video + row * BYTES_PER_LINE as usize + b;
                let k = block + 2 * (row * lw + b);
                saved.push(self.screen.vram[at]);
                self.screen.vram[at] = (self.screen.vram[at] & frame[k]) | frame[k + 1];
            }
        }
        if let Some(slot) = self.buffers.get_mut(u(t)) {
            *slot = Some(Saved {
                video,
                width: lw,
                height: h,
                bytes: saved,
            });
        }
        true
    }

    /// `t RESTAURE`.
    pub fn restaure(&mut self, t: i32) {
        let Some(Some(s)) = self.buffers.get_mut(t as u16 as usize).map(Option::take) else {
            return;
        };
        for row in 0..s.height {
            for b in 0..s.width {
                self.screen.vram[s.video + row * BYTES_PER_LINE as usize + b] =
                    s.bytes[row * s.width + b];
            }
        }
    }

    /// Exécute l'exemple `DEMO` (après `FOND`).
    pub fn demo(&mut self, ex: &Example, first_frames: usize) {
        for &(x, y) in &ex.statics {
            self.affiche(i32::from(x), i32::from(y), 0, 0, 255);
        }
        if let Some(a) = ex.animation {
            if let Some(b) = self.buffers.first_mut() {
                *b = None;
            }
            for x in a.xs..a.xe {
                self.restaure(0);
                let f = (usize::from(x - a.xs) % first_frames) as i32;
                self.affiche(i32::from(x), i32::from(a.y), 0, f, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frame `hector-hr` de `w`×`h` où chaque pixel opaque vaut `v(x, y)`.
    fn frame(w: u32, h: u32, v: impl Fn(u32, u32) -> Option<u8>) -> Vec<u8> {
        let mut out = vec![0u8; 13];
        out[0] = h as u8;
        for s in 0..4u32 {
            let lw = (w + s).div_ceil(4);
            let off = out.len() as u16;
            out[1 + 3 * s as usize] = lw as u8;
            out[2 + 3 * s as usize..4 + 3 * s as usize].copy_from_slice(&off.to_le_bytes());
            for y in 0..h {
                let mut m = vec![0xFFu8; lw as usize];
                let mut d = vec![0u8; lw as usize];
                for x in 0..w {
                    if let Some(p) = v(x, y) {
                        let pos = x + s;
                        m[(pos / 4) as usize] &= !(3 << (2 * (pos % 4)));
                        d[(pos / 4) as usize] |= p << (2 * (pos % 4));
                    }
                }
                for (a, b) in m.into_iter().zip(d) {
                    out.extend([a, b]);
                }
            }
        }
        out
    }

    fn sprites() -> Vec<SpriteData> {
        vec![
            SpriteData {
                size: Size::new(5, 3),
                frames: vec![
                    frame(5, 3, |x, y| (x != 2).then_some(((x + y) % 4) as u8)),
                    frame(5, 3, |x, _| Some((x % 4) as u8)),
                ],
            },
            SpriteData {
                size: Size::new(2, 2),
                frames: vec![frame(2, 2, |_, _| Some(3))],
            },
        ]
    }

    fn params(s: &[SpriteData], example: bool) -> Params<'_> {
        Params {
            title: "Démo (1)",
            sprites: s,
            codes: [4, 0, 13, 6],
            slots: 2,
            example: example.then(|| example_plan(5, 3, 2)),
        }
    }

    #[test]
    fn program_text_shape() {
        let s = sprites();
        let g = program(&params(&s, true)).unwrap();
        assert!(g.text.is_ascii());
        assert!(g.text.lines().all(|l| l.len() <= MAX_LINE));
        assert!(!g.text.chars().any(|c| c.is_ascii_lowercase()));
        assert!(
            g.text.starts_with(
                "( DEMO 1 )\nDECIMAL\n: HX DUP 96 > IF 32 - ENDIF 16 DIGIT\n DROP ;\n"
            )
        );
        assert!(g.text.contains("\n: COULEURS 4 0 5 6 COLOR 0 BRIGHT ;\n"));
        assert!(g.text.contains("2 CONSTANT NB"));
        assert!(!g.text.contains("-->"));
        // Données : la frame 0 du sprite 0 en tête, 17 octets par ligne.
        let hex: String = s[0].frames[0][..17]
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
        assert!(g.text.contains(&format!("\nHERE\nH, {hex}\n")));
        // Table des positions des frames.
        let l0 = s[0].frames[0].len();
        let l1 = l0 + s[0].frames[1].len();
        assert!(
            g.text
                .contains(&format!("HERE\n0 , {l0} , {l1} ,\nCONSTANT FO\n"))
        );
        assert!(
            g.text.contains(
                "HERE\n0 , 2 ,\nCONSTANT S1\nHERE\n2 , 1 ,\nCONSTANT SN\n2 CONSTANT NS\n"
            )
        );
        // Exemple : copies fixes, puis animation au tampon 0.
        assert!(
            g.text
                .contains(": DEMO COULEURS FOND\n 4 6 0 0 255 AFFICHE")
        );
        assert!(g.text.contains("0 RESTAURE"));
        // Cassette : écrans de 21 lignes, `-->` sauf au dernier, aucune
        // définition coupée.
        assert_eq!(g.tape.len(), g.screens.len() * hector_for::SCREEN_BYTES);
        let back = hector_for::read(&g.tape).unwrap();
        assert_eq!(back, g.screens);
        for (i, sc) in g.screens.iter().enumerate() {
            assert!(sc.lines.len() <= 21);
            assert_eq!(
                sc.lines.last().map(String::as_str) == Some("-->"),
                i + 1 < g.screens.len()
            );
            let colons = sc
                .lines
                .iter()
                .flat_map(|l| l.split_whitespace())
                .filter(|w| *w == ":")
                .count();
            let semis = sc
                .lines
                .iter()
                .flat_map(|l| l.split_whitespace())
                .filter(|w| *w == ";")
                .count();
            assert_eq!(colons, semis, "écran {i}");
            assert!(
                sc.name.starts_with("DEMO 1 ")
                    && sc.name.ends_with(&format!("{}/{}", i + 1, g.screens.len()))
            );
        }
        // Le texte des écrans, sans les `-->`, est le `.fth`.
        let joined: Vec<String> = g
            .screens
            .iter()
            .flat_map(|s| s.lines.iter().cloned())
            .filter(|l| l != "-->")
            .collect();
        assert_eq!(joined.join("\n") + "\n", g.text);
    }

    #[test]
    fn dictionary_size_is_counted_exactly() {
        // Définitions : en-tête 1 + nom + 4, corps.
        assert_eq!(dictionary_bytes(": AB DUP ;").unwrap(), 1 + 2 + 4 + 2 + 2);
        assert_eq!(
            dictionary_bytes(": A 1 100 IF ENDIF ;").unwrap(),
            1 + 1 + 4 + 2 + 4 + 4 + 2
        );
        assert_eq!(dictionary_bytes("0 VARIABLE SX").unwrap(), 1 + 2 + 4 + 2);
        assert_eq!(
            dictionary_bytes("HERE H, 0A0B0C CONSTANT FD").unwrap(),
            3 + 1 + 2 + 4 + 2
        );
        assert_eq!(
            dictionary_bytes(
                "2 CONSTANT NB 70 CONSTANT BS HERE DUP NB BS * DUP ALLOT ERASE CONSTANT BF"
            )
            .unwrap(),
            2 * 9 + 140 + 9
        );
        assert_eq!(
            dictionary_bytes("( 1 2 3 ) HERE 5 , 6 , CONSTANT T").unwrap(),
            4 + 8
        );
        assert!(dictionary_bytes("FOO").is_err());
        assert!(dictionary_bytes("ALLOT").is_err());
        let s = sprites();
        let g = program(&params(&s, false)).unwrap();
        assert_eq!(
            g.memory.end,
            DICT_START + dictionary_bytes(&g.text).unwrap()
        );
        let data: usize = s.iter().flat_map(|x| &x.frames).map(Vec::len).sum();
        assert_eq!(g.memory.data, data);
        assert_eq!(g.memory.buffers, 2 * g.buffer_bytes);
        assert_eq!(g.buffer_bytes, 6 + 3 * 2);
    }

    #[test]
    fn too_large_programs_are_refused() {
        let big = |frames: usize| {
            vec![SpriteData {
                size: Size::new(64, 60),
                frames: vec![frame(64, 60, |x, y| Some(((x ^ y) % 4) as u8)); frames],
            }]
        };
        let one = big(1);
        let g = program(&Params {
            title: "t",
            sprites: &one,
            codes: [0, 1, 7, 3],
            slots: 1,
            example: None,
        })
        .unwrap();
        let per = one[0].frames[0].len();
        // Chaque frame de plus ajoute ses octets et 2 octets à la table FO.
        let n = 1 + (FIRST - MARGIN - g.memory.end) / (per + 2) + 1;
        let s = big(n);
        let e = program(&Params {
            title: "t",
            sprites: &s,
            codes: [0, 1, 7, 3],
            slots: 1,
            example: None,
        })
        .unwrap_err();
        assert!(e.to_string().contains("trop grand"), "{e}");
        let s = big(n - 1);
        let ok = program(&Params {
            title: "t",
            sprites: &s,
            codes: [0, 1, 7, 3],
            slots: 1,
            example: None,
        })
        .unwrap();
        assert!(ok.memory.end <= FIRST - MARGIN);
        let none: Vec<SpriteData> = Vec::new();
        assert!(
            program(&Params {
                title: "t",
                sprites: &none,
                codes: [0; 4],
                slots: 0,
                example: None
            })
            .is_err()
        );
    }

    #[test]
    fn model_draws_saves_and_restores() {
        let s = sprites();
        let mut m = Model::new(&s, 2);
        let bg = m.screen.clone();
        // Refus : sprite, frame, tampon ou position hors bornes.
        assert!(!m.affiche(0, 0, 2, 0, 0));
        assert!(!m.affiche(0, 0, 1, 1, 0));
        assert!(!m.affiche(0, 0, -1, 0, 0));
        assert!(!m.affiche(-1, 0, 0, 0, 0));
        assert!(!m.affiche(0, -1, 0, 0, 0));
        assert!(!m.affiche(252, 0, 0, 0, 0));
        assert!(!m.affiche(0, 226, 0, 0, 0));
        // Grandes valeurs : le programme compare y à 228 − h (pas de
        // débordement de y + h sur 16 bits).
        assert!(!m.affiche(0, 32760, 0, 0, 0));
        assert!(!m.affiche(32767, 0, 0, 0, 0));
        assert_eq!(m.screen, bg);
        // x + w = 256, y + h = 228 : acceptés.
        assert!(m.affiche(251, 225, 0, 0, 0));
        assert_ne!(m.screen, bg);
        m.restaure(0);
        assert_eq!(m.screen, bg);
        m.restaure(0);
        assert_eq!(m.screen, bg);
        // Deux tampons empilés, restaurés dans l'ordre inverse.
        assert!(m.affiche(7, 10, 0, 1, 0));
        let one = m.screen.clone();
        assert!(m.affiche(9, 11, 1, 0, 1));
        m.restaure(1);
        assert_eq!(m.screen, one);
        m.restaure(0);
        assert_eq!(m.screen, bg);
        // Sans tampon (255) : rien de sauvé.
        assert!(m.affiche(3, 3, 1, 0, 255));
        m.restaure(255);
        assert_ne!(m.screen, bg);
        // Le pixel transparent (colonne 2 de la frame 0) garde le fond.
        let mut m = Model::new(&s, 0);
        assert!(m.affiche(1, 4, 0, 0, 0));
        assert_eq!(m.screen.value(3, 4), bg.value(3, 4));
        assert_eq!(m.screen.value(1, 4), 0);
        assert_eq!(m.screen.value(5, 6), 2);
    }

    #[test]
    fn example_plan_fits_the_screen() {
        let ex = example_plan(16, 16, 1);
        assert_eq!(ex.statics.len(), 4);
        let a = ex.animation.unwrap();
        assert_eq!((a.y, a.xs, a.xe), (26, 4, 68));
        assert!(example_plan(16, 16, 0).animation.is_none());
        // Sprite trop haut pour une rangée d'animation.
        assert!(example_plan(100, 200, 1).animation.is_none());
        // Sprite large : l'animation s'arrête à la colonne 243.
        let a = example_plan(200, 20, 1).animation.unwrap();
        assert_eq!(usize::from(a.xe) - 1 + 200, 244);
    }
}
