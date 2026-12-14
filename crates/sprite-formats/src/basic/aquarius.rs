//! Mattel Aquarius et Aquarius II : programme **BASIC** (Microsoft, ROM S1
//! et S2, BASIC étendu de l'Aquarius II) qui dessine les sprites en blocs
//! semi-graphiques **sans code machine**, par des `POKE` dans la mémoire
//! des caractères et des couleurs (`aquarius-basic`, ADR-100).
//!
//! ## Ce que la machine offre
//!
//! Faits relevés dans les ROM S2 et S1 désassemblées et mesurés dans MAME
//! 0.264 (pilotes `aquarius` et `aquarius2`) par les sondes de
//! `sprite-verify aquarius-basic` (section `[aquarius-basic]` de
//! `docs/hardware/verification.md`) :
//!
//! - écran : caractère de la cellule `n` en `12288 + n` (`$3000`), couleur
//!   en `13312 + n` (`$3400`), `n = 40·rangée + colonne` ; la rangée 0
//!   n'est jamais écrite par le BASIC ; la cellule 0 donne la bordure
//!   (voir [`crate::native::aquarius`]) ;
//! - `POKE` et `PEEK` (`$0B6D`, `$0B63`) convertissent l'adresse en entier
//!   de **−32 768 à 32 767** (`$0682`) et refusent (« ?FC Error ») les
//!   adresses de `$0000` à `$2FFF` (`$0B88`) : `$8000`–`$FFFF` s'écrivent
//!   **négatives** (`PEEK(-16385)` lit `$BFFF`) ;
//! - `CLEAR n,h` (`$0CCD`) : `MEMSIZ` (`$38AD`) = `h`, début des chaînes et
//!   de la pile (`$384B`) = `h − n`, variables effacées, `DATA` repris au
//!   début (`RESTORE`), pile replacée ; `h` passe par `$067B`, qui refuse
//!   les valeurs négatives : **`h` ≤ 32 767** (`CLEAR 50,40000` : « ?FC
//!   Error ») ; mesuré : `CLEAR 50,15000` → `MEMSIZ` = 15 000, `$384B` =
//!   14 950 ;
//! - `RESTORE n` existe (`$0C05`) mais n'accepte qu'un numéro écrit en
//!   chiffres (pas d'expression) ;
//! - une ligne tapée garde **72 caractères** au plus, numéro compris
//!   (`$0DEA`) ; numéros de 0 à **65 529** (`$069C` ; « 65530 END » est
//!   rangé comme la ligne 6553 « 0 END ») ;
//! - tokenisation : [`crate::native::aquarius::crunch`] (`$04C0`, jetons
//!   `$80`–`$CA`), identique sur les trois ROM ; le BASIC étendu de
//!   l'Aquarius II ajoute `XOR`, `EDIT`, `LOCATE`, `MENU`, `CLS`, `LINE`,
//!   `CIRCLE`, `GET`, `PUT`, `DRAW` (`$CF`–`$D8`), mais laisse intacts le
//!   texte des `REM`, des chaînes et des `DATA` (mesuré) ;
//! - `CURLIN` en `$384D` (14413), `$FFFF` en mode direct ; `TXTTAB` en
//!   `$384F` : `$3901` (S2), `$38FA` (S1), `$3949` (Aquarius II) ;
//! - après `CLOAD`, `VARTAB` = `TXTTAB` + programme + **7** (mesuré sur les
//!   trois ROM, 826 à 15 539 octets : [`CLOAD_SLACK`]) ;
//! - marge de l'estimation ([`program`]) : programme `memoire=4` annoncé
//!   avec 2 octets libres, tapé sur l'Aquarius II puis allongé d'une ligne
//!   `REM` : il tourne encore avec 18 octets de plus, « ?OM Error » avec 19
//!   (dans la boucle `FOR` du sous-programme) ; l'estimation est donc
//!   prudente de 16 octets (9 après `CLOAD`).
//!
//! ## Technique retenue (sans code machine)
//!
//! Comme `alice-basic` : un **bloc** ([`block`]) collé sous le haut de la
//! RAM visée (option `memoire`) reçoit, par `READ`/`POKE` depuis des
//! `DATA` décimales contrôlées par une somme, la table des sprites puis les
//! cellules des frames ; `CLEAR 50,M` le met hors d'atteinte du BASIC
//! (`M` = `B − 1`, ou 32 767 quand le bloc est au-delà de `$7FFF`, avec
//! 36 Ko). Le sous-programme d'affichage (`S`, `F`, `X`, `Y` → `R`) lit la
//! frame dans le bloc et écrit le caractère et la couleur de chaque cellule
//! opaque par deux `POKE` ; une cellule transparente (code 0) est sautée.
//! Ni `PSET` ni `PRESET` (ils n'écrivent pas la couleur), aucun mot clé du
//! BASIC étendu : le même programme sert les trois ROM.
//!
//! Le programme d'exemple finit par une boucle `N GOTO N` : le retour à
//! « Ok » ferait défiler l'écran par-dessus les sprites.

use crate::error::FormatError;
use crate::native::aquarius::{MAX_TYPED_LINE, Memory, TRANSPARENT_CHAR, program_bytes};
use sprite_hardware::profiles::aquarius::{COLOR_RAM, COLUMNS, SCREEN_RAM, SPRITE_ROWS, basic};
use sprite_i18n::tr;

pub use crate::basic::alice::{Show, placements};

/// Plus grand numéro de ligne (`$069C` : `65530 END` devient la ligne 6553).
pub const MAX_LINE: u32 = 65_529;

/// Longueur maximale (numéro compris) d'une ligne produite : celle que
/// l'éditeur de la ROM accepte au clavier.
pub const MAX_TEXT_LINE: usize = MAX_TYPED_LINE;

/// Octets réservés aux chaînes (`CLEAR 50,…` : valeur du démarrage, `$384B`
/// = haut − 50). Le programme n'emploie aucune chaîne.
pub const STRING_SPACE: u32 = 50;

/// Plus haut `MEMSIZ` que `CLEAR` accepte (`$067B` refuse les valeurs
/// négatives, donc au-delà de 32 767).
pub const CLEAR_TOP: u16 = 0x7FFF;

/// Variables simples du programme (`A`, `B`, `C`, `F`, `H`, `I`, `J`, `P`,
/// `Q`, `R`, `S`, `V`, `W`, `X`, `Y`, et une de réserve), 6 octets chacune
/// (nom sur 2 octets, nombre sur 4).
pub const VARIABLES: usize = 16;

/// Octets d'une variable simple.
pub const VARIABLE_BYTES: usize = 6;

/// Octets que `CLOAD` ajoute au programme : il range la cassette jusqu'au
/// dixième octet nul consécutif (les trois derniers octets nuls du
/// programme et sept de la fin de la cassette) et fait de l'adresse
/// suivante le début des variables.
pub const CLOAD_SLACK: usize = 7;

/// Marge laissée sous la pile du BASIC : les 48 octets exigés par le
/// contrôle « OM » (`$0BA9`), un `GOSUB`, deux boucles `FOR` imbriquées et
/// l'évaluation des expressions.
pub const STACK_MARGIN: usize = 128;

/// Adresse (BASIC) du caractère de la première cellule des sprites : rangée
/// 1, colonne 0.
pub const FIRST_CELL: u32 = SCREEN_RAM as u32 + COLUMNS;

/// Écart entre un caractère et sa couleur (`$3400 − $3000`).
pub const COLOR_OFFSET: u32 = (COLOR_RAM - SCREEN_RAM) as u32;

/// Octets de la table d'un sprite dans le bloc.
pub const SPRITE_ENTRY: usize = 5;

/// Valeurs écrites puis relues dans le dernier octet de la RAM visée
/// (`memoire` > 4) : deux valeurs, pour qu'une lecture constante (adresse
/// sans RAM) ne puisse les rendre toutes deux.
pub const PROBE: [u8; 2] = [85, 170];

/// Écrit une adresse comme `POKE` et `PEEK` l'acceptent : de `$8000` à
/// `$FFFF`, négative.
///
/// ```
/// use sprite_formats::basic::aquarius::basic_address;
/// assert_eq!(basic_address(0x3FFF), 16383);
/// assert_eq!(basic_address(0xBFFF), -16385);
/// ```
pub fn basic_address(a: u16) -> i32 {
    if a >= 0x8000 {
        i32::from(a) - 0x1_0000
    } else {
        i32::from(a)
    }
}

/// Frames d'un sprite pour le bloc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteFrames {
    /// Nom (ASCII, manifeste).
    pub name: String,
    /// Frames `.aqf` de l'export `aquarius-blocks` (W, H en cellules, puis
    /// code et couleur par cellule ; transparente : `$00`, `$FF`), toutes de
    /// la même taille.
    pub frames: Vec<Vec<u8>>,
}

/// Taille du bloc : `N`, table des sprites, cellules.
pub fn block_len(sprites: &[SpriteFrames]) -> usize {
    1 + SPRITE_ENTRY * sprites.len()
        + sprites
            .iter()
            .flat_map(|s| s.frames.iter().map(|f| f.len().saturating_sub(2)))
            .sum::<usize>()
}

/// Bloc lu par le sous-programme d'affichage : nombre de sprites `N`, puis
/// pour chaque sprite 5 octets (nombre de frames, largeur `W` et hauteur
/// `H` en cellules, **décalage** de sa première frame depuis le début du
/// bloc, poids faible d'abord), puis les frames sans en-tête : `H` rangées
/// de `W` cellules (code, couleur) ; cellule transparente : 0, 0. Le
/// décalage (et non une adresse) rend le bloc indépendant de sa place,
/// donc du signe des adresses au-delà de `$7FFF`.
///
/// # Erreurs
/// Aucun sprite, plus de 255 sprites, sprite sans frame ou de plus de 255
/// frames, frames tronquées ou de tailles différentes, décalage au-delà de
/// 65 535.
///
/// # Exemple
/// ```
/// use sprite_formats::basic::aquarius::{SpriteFrames, block, block_len};
/// let s = [SpriteFrames { name: "A".into(), frames: vec![vec![2, 1, 0xA1, 0x71, 0, 0xFF]] }];
/// let b = block(&s)?;
/// assert_eq!(b.len(), block_len(&s));
/// // N ; 1 frame de 2×1, décalage 6 ; cellule opaque ; cellule transparente.
/// assert_eq!(b, vec![1, 1, 2, 1, 6, 0, 0xA1, 0x71, 0, 0]);
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
pub fn block(sprites: &[SpriteFrames]) -> Result<Vec<u8>, FormatError> {
    if sprites.is_empty() || sprites.len() > 255 {
        return Err(FormatError::Unsupported(tr!(
            "{} sprite(s) : 1 à 255 attendus",
            sprites.len()
        )));
    }
    let mut table = vec![sprites.len() as u8];
    let mut cells = Vec::new();
    let head = 1 + SPRITE_ENTRY * sprites.len();
    for s in sprites {
        let first = s
            .frames
            .first()
            .ok_or_else(|| FormatError::Unsupported(tr!("sprite « {} » : aucune frame", s.name)))?;
        if s.frames.len() > 255 {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : {} frames, 255 au plus",
                s.name,
                s.frames.len()
            )));
        }
        let (w, h) = match first[..] {
            [w, h, ..] => (w, h),
            _ => return Err(FormatError::Corrupt(tr!("frame Aquarius tronquée"))),
        };
        let offset = u16::try_from(head + cells.len()).map_err(|_| {
            FormatError::Unsupported(tr!("bloc des frames au-delà de 65 535 octets"))
        })?;
        table.extend([s.frames.len() as u8, w, h]);
        table.extend(offset.to_le_bytes());
        for f in &s.frames {
            let n = 2 * usize::from(w) * usize::from(h);
            if f.len() != 2 + n || f[0] != w || f[1] != h {
                return Err(FormatError::Corrupt(tr!(
                    "sprite « {} » : frames de tailles différentes ou tronquées",
                    s.name
                )));
            }
            for c in f[2..].chunks_exact(2) {
                if c[0] == TRANSPARENT_CHAR {
                    cells.extend([0, 0]);
                } else {
                    cells.extend_from_slice(c);
                }
            }
        }
    }
    table.extend(cells);
    debug_assert_eq!(table.len(), block_len(sprites));
    Ok(table)
}

/// Paramètres du programme.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// RAM visée (bloc sous son dernier octet).
    pub memory: Memory,
    /// Sprites (frames `.aqf`).
    pub sprites: &'a [SpriteFrames],
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Affichages de l'exemple (`None` : pas d'exemple, `END` après la
    /// préparation).
    pub example: Option<&'a [Show]>,
    /// Titre (premier `REM`).
    pub title: &'a str,
    /// Ligne `REM` d'aide sur les codes rendus.
    pub codes_help: &'a str,
    /// Message affiché si la RAM visée manque (`memoire` > 4).
    pub memory_message: &'a str,
    /// Message affiché si la somme des `DATA` est fausse.
    pub data_message: &'a str,
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte, une ligne numérotée par ligne, fins de ligne `\n`.
    pub text: String,
    /// Nombre de lignes.
    pub line_count: usize,
    /// Mémoire du programme rangé en `TXTTAB` de la ROM S2 (`$3901`) :
    /// contenu de la cassette (`CLOAD` refait les liens ailleurs).
    pub program: Vec<u8>,
    /// Adresse du bloc (`B`, non signée).
    pub base: u16,
    /// Bloc des frames.
    pub block: Vec<u8>,
    /// `MEMSIZ` après le `CLEAR` du programme.
    pub memsize: u16,
    /// Somme de toutes les valeurs des `DATA` (`C`).
    pub checksum: u32,
    /// Première ligne du sous-programme d'affichage (`GOSUB`).
    pub draw_line: u32,
    /// Ligne de la boucle finale (exemple) ou de `END`.
    pub end_line: u32,
    /// Première ligne `DATA`.
    pub data_line: u32,
    /// Octets libres entre la fin des variables (programme chargé par
    /// `CLOAD` sur l'Aquarius II) + [`STACK_MARGIN`] et l'espace des
    /// chaînes.
    pub spare: usize,
}

/// Lignes `DATA` des valeurs `values`, numérotées à partir de `first` de
/// `step` en `step`, chacune d'au plus [`MAX_TEXT_LINE`] caractères.
fn data_lines(values: &[u8], first: u32, step: u32) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = Vec::new();
    let mut cur = String::new();
    for v in values {
        let v = v.to_string();
        let number = first + step * out.len() as u32;
        let head = format!("{number} DATA ").len();
        if !cur.is_empty() && head + cur.len() + 1 + v.len() > MAX_TEXT_LINE {
            out.push((number, format!("DATA {}", std::mem::take(&mut cur))));
        }
        if !cur.is_empty() {
            cur.push(',');
        }
        cur.push_str(&v);
    }
    if !cur.is_empty() {
        let number = first + step * out.len() as u32;
        out.push((number, format!("DATA {cur}")));
    }
    out
}

/// Piste de correction quand le programme ne tient pas dans `memory`.
fn hint(memory: Memory) -> String {
    match memory {
        Memory::K4 => tr!(
            "réduire les frames (option frames), retirer l'exemple (exemple=non) ou viser une cartouche de RAM (memoire=8, 20 ou 36)"
        ),
        Memory::K8 => tr!(
            "réduire les frames (option frames), retirer l'exemple (exemple=non) ou viser plus de mémoire (memoire=20 ou 36)"
        ),
        Memory::K20 => tr!(
            "réduire les frames (option frames), retirer l'exemple (exemple=non) ou viser la cartouche de 32 Ko (memoire=36)"
        ),
        Memory::K36 => {
            tr!("réduire les frames (option frames) ou retirer l'exemple (exemple=non)")
        }
    }
}

/// Construit le programme, le bloc et la mémoire tokenisée (voir le
/// module).
///
/// # Erreurs
/// Bloc invalide ([`block`]), bloc à cheval sur `$8000`, numérotation
/// au-delà de [`MAX_LINE`], ligne de plus de [`MAX_TEXT_LINE`] caractères,
/// ou programme qui ne tient pas : programme chargé par `CLOAD` sur
/// l'Aquarius II (le `TXTTAB` le plus haut), variables et
/// [`STACK_MARGIN`] octets de pile sous les [`STRING_SPACE`] octets des
/// chaînes, eux-mêmes sous `MEMSIZ`.
///
/// # Exemple
/// ```
/// use sprite_formats::basic::aquarius::{Params, SpriteFrames, program};
/// use sprite_formats::native::aquarius::Memory;
/// let sprites = [SpriteFrames { name: "A".into(), frames: vec![vec![1, 1, 0xA1, 0x71]] }];
/// let g = program(&Params {
///     memory: Memory::K4,
///     sprites: &sprites,
///     start: 10,
///     step: 10,
///     example: None,
///     title: "DEMO",
///     codes_help: "R",
///     memory_message: "RAM",
///     data_message: "DATA",
/// })?;
/// assert_eq!(usize::from(g.base) + g.block.len(), 0x4000);
/// assert!(g.text.contains(&format!("CLEAR 50,{}:B={}:C=0\n", g.base - 1, g.base)));
/// assert!(g.text.lines().all(|l| l.len() <= 72));
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let block = block(p.sprites)?;
    let top = u32::from(p.memory.top());
    let len = block.len() as u32;
    let base = (top + 1)
        .checked_sub(len)
        .filter(|&b| b > u32::from(basic::TXTTAB_II))
        .ok_or_else(|| {
            FormatError::Unsupported(tr!(
                "bloc des frames de {len} octets : ne tient pas sous {top}, au moins {} octets de trop (memoire={}) ; {}",
                (u32::from(basic::TXTTAB_II) + len).saturating_sub(top),
                p.memory.kib(),
                hint(p.memory)
            ))
        })?;
    // Bloc d'un seul côté de $8000 : sinon ses adresses changeraient de
    // signe en son milieu (impossible en pratique : le texte des DATA, plus
    // long que le bloc, ne tiendrait pas sous lui).
    if base <= u32::from(CLEAR_TOP) && top > u32::from(CLEAR_TOP) {
        return Err(FormatError::Unsupported(tr!(
            "bloc des frames de {len} octets à cheval sur $8000 ; {}",
            hint(p.memory)
        )));
    }
    let base = base as u16;
    let memsize = (base - 1).min(CLEAR_TOP);
    let checksum: u32 = block.iter().map(|&b| u32::from(b)).sum();

    // Lignes, avant numérotation : `None` = ligne complétée plus bas (aide
    // sur l'appel, appels de l'exemple, boucle finale).
    let mut head: Vec<Option<String>> = vec![Some(format!("REM {}", p.title)), None];
    head.push(Some(format!("REM {}", p.codes_help)));
    if p.memory != Memory::K4 {
        // Dernier octet de la RAM visée : deux valeurs écrites puis relues
        // (sans RAM, la lecture rend toujours la même valeur).
        let t = basic_address(p.memory.top());
        head.push(Some(format!(
            "T={t}:POKE T,{}:V=PEEK(T):POKE T,{}:V=V+256*PEEK(T)",
            PROBE[0], PROBE[1]
        )));
        head.push(Some(format!(
            "IF V<>{} THEN PRINT \"{}\":END",
            u32::from(PROBE[0]) + 256 * u32::from(PROBE[1]),
            p.memory_message
        )));
    }
    head.push(Some(format!(
        "CLEAR {STRING_SPACE},{memsize}:B={}:C=0",
        basic_address(base)
    )));
    head.push(Some(format!(
        "FOR I=0 TO {}:READ V:POKE B+I,V:C=C+V:NEXT I",
        block.len() - 1
    )));
    head.push(Some(format!(
        "IF C<>{checksum} THEN PRINT \"{}\":END",
        p.data_message
    )));
    match p.example {
        Some(shows) => {
            // Écran entier (bordure comprise : cellule 0) en cellules unies
            // de couleur (colonne + rangée) mod 16.
            head.push(Some(format!(
                "FOR J=0 TO 24:FOR I=0 TO 39:A={SCREEN_RAM}+40*J+I:POKE A,160"
            )));
            head.push(Some(format!(
                "POKE A+{COLOR_OFFSET},17*((I+J) AND 15):NEXT I,J"
            )));
            head.extend(shows.iter().map(|_| None));
            head.push(None);
        }
        None => head.push(Some("END".into())),
    }
    let number_of = |i: usize| p.start + p.step * i as u32;
    let draw_index = head.len();
    let d = number_of(draw_index);
    let sub = [
        "R=3:IF S<0 OR F<0 OR X<0 OR Y<0 THEN RETURN".to_owned(),
        "IF S<>INT(S) OR F<>INT(F) OR X<>INT(X) OR Y<>INT(Y) THEN RETURN".to_owned(),
        "R=2:IF S>=PEEK(B) THEN RETURN".to_owned(),
        format!("Q=B+1+{SPRITE_ENTRY}*S:IF F>=PEEK(Q) THEN RETURN"),
        format!("W=PEEK(Q+1):H=PEEK(Q+2):R=1:IF X+W>{COLUMNS} OR Y+H>{SPRITE_ROWS} THEN RETURN"),
        format!("P=B+PEEK(Q+3)+256*PEEK(Q+4)+2*W*H*F-2:A={FIRST_CELL}+40*Y+X"),
        "FOR J=1 TO H:FOR I=A TO A+W-1:P=P+2:C=PEEK(P)".to_owned(),
        format!("IF C THEN POKE I,C:POKE I+{COLOR_OFFSET},PEEK(P+1)"),
        "NEXT I:A=A+40:NEXT J:R=0:RETURN".to_owned(),
    ];
    let end_index = draw_index - 1;
    let mut calls = p.example.unwrap_or(&[]).iter();
    let mut lines: Vec<(u32, String)> = head
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            let n = number_of(i);
            let text = match item {
                Some(t) => t,
                None if i == 1 => format!("REM S=SPRITE F=FRAME X=0-39 Y=0-23 GOSUB {d}"),
                None if i == end_index => format!("GOTO {n}"),
                None => {
                    let s = calls.next().copied().unwrap_or(Show {
                        sprite: 0,
                        frame: 0,
                        col: 0,
                        row: 0,
                    });
                    format!(
                        "S={}:F={}:X={}:Y={}:GOSUB {d}",
                        s.sprite, s.frame, s.col, s.row
                    )
                }
            };
            (n, text)
        })
        .collect();
    lines.extend(
        sub.into_iter()
            .enumerate()
            .map(|(k, t)| (number_of(draw_index + k), t)),
    );
    let data_line = number_of(draw_index + 9);
    lines.extend(data_lines(&block, data_line, p.step));
    let last = lines.last().map_or(0, |l| l.0);
    if p.start > MAX_LINE || last > MAX_LINE {
        return Err(FormatError::Unsupported(tr!(
            "numérotation : {} lignes de {} en {} dépassent {MAX_LINE}",
            lines.len(),
            p.start,
            p.step
        )));
    }
    let text: String = lines.iter().map(|(n, l)| format!("{n} {l}\n")).collect();
    if let Some(l) = text.lines().find(|l| l.len() > MAX_TEXT_LINE) {
        return Err(FormatError::Unsupported(tr!(
            "ligne de plus de {MAX_TEXT_LINE} caractères : {l}"
        )));
    }
    let numbered: Vec<(u16, &str)> = lines.iter().map(|(n, l)| (*n as u16, l.as_str())).collect();
    let program = program_bytes(basic::TXTTAB_S2, &numbered);
    // Programme chargé par CLOAD sur l'Aquarius II (TXTTAB le plus haut),
    // variables et pile sous l'espace des chaînes.
    let need = usize::from(basic::TXTTAB_II)
        + program.len()
        + CLOAD_SLACK
        + VARIABLE_BYTES * VARIABLES
        + STACK_MARGIN;
    // Début de la pile ($384B) : MEMSIZ − 50.
    let limit = usize::from(memsize) - STRING_SPACE as usize;
    if need > limit {
        return Err(FormatError::Unsupported(tr!(
            "mémoire insuffisante : programme BASIC de {} octets, variables, {STACK_MARGIN} octets de pile et {STRING_SPACE} de chaînes sous MEMSIZ = {memsize}, bloc des frames de {} octets en {base} : {} octets de trop (memoire={}) ; {}",
            program.len(),
            block.len(),
            need - limit,
            p.memory.kib(),
            hint(p.memory)
        )));
    }
    Ok(Generated {
        line_count: lines.len(),
        text,
        program,
        base,
        block,
        memsize,
        checksum,
        draw_line: d,
        end_line: number_of(end_index),
        data_line,
        spare: limit - need,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::aquarius::{KEYWORDS, crunch};
    use sprite_hardware::profiles::aquarius::basic::EXTENDED_KEYWORDS;

    fn frames(n: usize, w: u8, h: u8) -> Vec<Vec<u8>> {
        (0..n)
            .map(|k| {
                let mut f = vec![w, h];
                for c in 0..usize::from(w) * usize::from(h) {
                    if c % 3 == 1 {
                        f.extend([0, 0xFF]);
                    } else {
                        f.extend([0xA0 + (c as u8 & 0x1E), (k as u8) << 4 | 3]);
                    }
                }
                f
            })
            .collect()
    }

    fn params<'a>(
        memory: Memory,
        sprites: &'a [SpriteFrames],
        example: Option<&'a [Show]>,
    ) -> Params<'a> {
        Params {
            memory,
            sprites,
            start: 10,
            step: 10,
            example,
            title: "T",
            codes_help: "R",
            memory_message: "RAM",
            data_message: "DATA",
        }
    }

    #[test]
    fn block_table_and_cells() {
        let s = [
            SpriteFrames {
                name: "A".into(),
                frames: frames(2, 2, 1),
            },
            SpriteFrames {
                name: "B".into(),
                frames: frames(1, 1, 2),
            },
        ];
        let b = block(&s).unwrap();
        assert_eq!(&b[..11], &[2, 2, 2, 1, 11, 0, 1, 1, 2, 19, 0]);
        // Frame 1 du sprite A : décalage 11 + 4 ; cellule 1 transparente.
        assert_eq!(&b[15..19], &[0xA0, 0x13, 0, 0]);
        assert_eq!(b.len(), block_len(&s));
        assert!(block(&[]).is_err());
        let odd = SpriteFrames {
            name: "C".into(),
            frames: vec![frames(1, 1, 1)[0].clone(), frames(1, 2, 1)[0].clone()],
        };
        assert!(block(&[odd]).is_err());
        let empty = SpriteFrames {
            name: "V".into(),
            frames: Vec::new(),
        };
        assert!(block(&[empty]).is_err());
    }

    /// Partie « code » d'une ligne (hors `REM`, chaînes et `DATA`).
    fn code_part(line: &str) -> String {
        let body = line.split_once(' ').map_or(line, |x| x.1);
        let body = body.split("REM").next().unwrap_or("");
        let mut out = String::new();
        let mut string = false;
        for c in body.chars() {
            if c == '"' {
                string = !string;
            } else if !string {
                out.push(c);
            }
        }
        out.split("DATA").next().unwrap_or("").to_owned()
    }

    #[test]
    fn program_lines_and_memory() {
        let s = [SpriteFrames {
            name: "A".into(),
            frames: frames(2, 3, 2),
        }];
        let shows = placements(&[(3, 2, 2)]);
        let g = program(&params(Memory::K4, &s, Some(&shows))).unwrap();
        assert_eq!(usize::from(g.base) + g.block.len(), 0x4000);
        assert_eq!(g.memsize, g.base - 1);
        let lines: Vec<&str> = g.text.lines().collect();
        assert_eq!(lines[1], "20 REM S=SPRITE F=FRAME X=0-39 Y=0-23 GOSUB 120");
        assert_eq!(
            lines[3],
            format!("40 CLEAR 50,{}:B={}:C=0", g.base - 1, g.base)
        );
        assert_eq!(
            lines[4],
            format!(
                "50 FOR I=0 TO {}:READ V:POKE B+I,V:C=C+V:NEXT I",
                g.block.len() - 1
            )
        );
        assert_eq!(
            lines[6],
            "70 FOR J=0 TO 24:FOR I=0 TO 39:A=12288+40*J+I:POKE A,160"
        );
        assert_eq!(lines[7], "80 POKE A+1024,17*((I+J) AND 15):NEXT I,J");
        assert_eq!(lines[8], "90 S=0:F=0:X=1:Y=1:GOSUB 120");
        assert_eq!(lines[9], "100 S=0:F=1:X=5:Y=1:GOSUB 120");
        assert_eq!(lines[10], "110 GOTO 110");
        assert_eq!(
            lines[16],
            "170 P=B+PEEK(Q+3)+256*PEEK(Q+4)+2*W*H*F-2:A=12328+40*Y+X"
        );
        assert_eq!((g.draw_line, g.end_line, g.data_line), (120, 110, 210));
        assert!(lines.iter().all(|l| l.len() <= MAX_TEXT_LINE));
        let data: Vec<u8> = lines[20..]
            .iter()
            .flat_map(|l| l.split_once("DATA ").unwrap().1.split(','))
            .map(|v| v.parse().unwrap())
            .collect();
        assert_eq!(data, g.block);
        assert_eq!(g.checksum, data.iter().map(|&b| u32::from(b)).sum::<u32>());
        let numbered: Vec<(u16, &str)> = lines
            .iter()
            .map(|l| {
                let (n, t) = l.split_once(' ').unwrap();
                (n.parse().unwrap(), t)
            })
            .collect();
        assert_eq!(g.program, program_bytes(basic::TXTTAB_S2, &numbered));
        // Ni PSET ni PRESET, et aucun mot clé du BASIC étendu de
        // l'Aquarius II dans le code : même programme sur les trois ROM.
        for l in &lines {
            let code = code_part(l);
            for k in EXTENDED_KEYWORDS {
                assert!(!code.contains(k), "{k} dans « {l} »");
            }
            assert!(!crunch(&code).contains(&0x9C) && !crunch(&code).contains(&0x9D));
        }
        assert!(KEYWORDS.contains(&"RESTORE"));
        // Sans exemple : END, puis le sous-programme.
        let q = program(&params(Memory::K4, &s, None)).unwrap();
        assert!(
            q.text
                .contains(&format!("\n{} END\n{} R=3:", q.end_line, q.draw_line))
        );
        assert!(!q.text.contains("FOR J=0 TO 24"));
    }

    #[test]
    fn memory_option_places_the_block_and_probes_the_ram() {
        let s = [SpriteFrames {
            name: "A".into(),
            frames: frames(1, 2, 2),
        }];
        let g8 = program(&params(Memory::K8, &s, None)).unwrap();
        assert_eq!(usize::from(g8.base) + g8.block.len(), 0x5000);
        assert!(g8.text.contains(
            "40 T=20479:POKE T,85:V=PEEK(T):POKE T,170:V=V+256*PEEK(T)\n50 IF V<>43605 THEN PRINT \"RAM\":END\n"
        ));
        // 36 Ko : bloc au-delà de $8000 (adresses négatives), MEMSIZ à 32 767.
        let g36 = program(&params(Memory::K36, &s, None)).unwrap();
        assert_eq!(usize::from(g36.base) + g36.block.len(), 0xC000);
        assert_eq!(g36.memsize, 0x7FFF);
        assert!(g36.text.contains("T=-16385:"));
        assert!(g36.text.contains(&format!(
            "CLEAR 50,32767:B={}:C=0",
            i32::from(g36.base) - 65536
        )));
        let g4 = program(&params(Memory::K4, &s, None)).unwrap();
        assert!(!g4.text.contains("T="));
    }

    #[test]
    fn program_refuses_what_does_not_fit() {
        let big = [SpriteFrames {
            name: "A".into(),
            frames: frames(1, 40, 24),
        }];
        let e = program(&params(Memory::K4, &big, None)).unwrap_err();
        assert!(e.to_string().contains("memoire=8"), "{e}");
        assert!(program(&params(Memory::K20, &big, None)).is_ok());
        let fits = |n: usize| {
            let s = [SpriteFrames {
                name: "A".into(),
                frames: frames(n, 4, 2),
            }];
            program(&params(Memory::K4, &s, None)).map(|p| p.spare)
        };
        let (mut lo, mut hi) = (1, 100);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if fits(mid).is_ok() {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        assert!(fits(lo).unwrap() < 100, "{:?}", fits(lo));
        let e = fits(hi).unwrap_err();
        assert!(e.to_string().contains("octets de trop"), "{e}");
        // Numérotation au-delà de 65 529.
        let s = [SpriteFrames {
            name: "A".into(),
            frames: frames(1, 1, 1),
        }];
        let mut p = params(Memory::K4, &s, None);
        p.start = 65_000;
        p.step = 100;
        assert!(program(&p).is_err());
    }
}
