//! Matra Alice 32 et Alice 90 : sprites en **caractères redéfinis** de
//! l'EF9345 (machine `alice`, modes `sw-bichrome` et `sw-quadrichrome`),
//! modèle de l'écran et cassettes `.c10` (`CLOADM`).
//!
//! Références : `[alice]` et `[ef9345]` dans `docs/hardware/verification.md`
//! (fiche technique de l'EF9345 ; MAME 0.264 `ef9345.cpp`, `mc10.cpp`,
//! `coco_cas.cpp`). Règles de l'EF9345 : [`sprite_hardware::ef9345`].
//!
//! ## Table des caractères (`.alc`)
//!
//! Tous les caractères redéfinis d'un export, partagés par ses sprites :
//! nombre `N` sur 2 octets (**poids fort d'abord**, ordre du 6803), puis
//! pour chaque caractère `j` (0 à `N − 1`) **12 octets** : valeurs de R6 et
//! de R7 (pointeur principal) de sa tranche 0, puis ses 10 tranches de haut
//! en bas. La tranche `t` s'écrit par la commande `OCT` (`$30`) avec R6 et
//! `R7 + 4·t` ([`sprite_hardware::ef9345::slice_pointer`]). Le caractère
//! `j` est le code `C` = `j mod 100` (0 à 3, puis 32 à 127) du jeu
//! `j / 100` ([`sprite_hardware::profiles::alice::Sets`]) ; le caractère 0
//! est **vide** (tranches nulles).
//!
//! Tranches bichromes : bit `p` = point `p` depuis la gauche (1 =
//! avant-plan). Tranches quadrichromes : point double `p` dans les bits
//! `2p + 1, 2p` (rang de sa couleur dans le jeu de l'octet A).
//!
//! ## Frame (`.alf`)
//!
//! Largeur `W` et hauteur `H` en cellules (1 octet chacune), puis `H`
//! rangées de `W` cellules de **3 octets C, B, A** (code, jeu, couleurs),
//! écrits tels quels dans la page par la commande `KRF` ; **B = 0 :
//! cellule transparente** (non écrite ; les octets B des jeux redéfinis
//! valent `$80` et plus). Taille : `2 + 3·W·H` octets.
//!
//! ## Cassette `.c10` (`CLOADM`)
//!
//! Même format que les cassettes `.cas` du Color Computer et du Dragon
//! ([`crate::native::dragon::cas_file`]) : MAME 0.264 lit les cassettes de
//! l'Alice par `coco_cas.cpp` (`alice32_cassette_formats` : `cas`, `c10`,
//! `k7`). En-tête relevé par `sprite-verify alice` : nom (8), type 2, deux
//! octets nuls, adresse d'exécution puis de chargement, poids fort d'abord.

use crate::error::FormatError;
use sprite_core::{Frame, Size, Transparency};
use sprite_hardware::ColorContext;
use sprite_hardware::ef9345::{
    CellCode, CellKind, SLICES, Slices, dot_colour, frame_cell, set_code, slice_pointer,
};
use sprite_hardware::profiles::alice::{Sets, basic};
use sprite_i18n::tr;
use std::collections::HashMap;

/// Rangées affichées par le modèle : la rangée de service, puis les 24 du
/// bulk.
pub const SCREEN_ROWS: usize = 25;
/// Colonnes de la page.
pub const COLUMNS: usize = 40;
/// Largeur de l'image de MAME : 40 cellules + une de marge de chaque côté.
pub const IMAGE_WIDTH: u32 = 336;
/// Hauteur de l'image de MAME : 25 rangées + une de marge en haut et en bas.
pub const IMAGE_HEIGHT: u32 = 270;
/// Taille d'une entrée de la table des caractères.
pub const GLYPH_ENTRY: usize = 2 + SLICES;

fn corrupt(what: &str) -> FormatError {
    FormatError::Corrupt(tr!("données Alice : {what}"))
}

/// Jeu de caractères d'un export : caractères dans l'ordre, et index de
/// chacun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Charset {
    /// Jeux du mode.
    pub sets: Sets,
    /// Caractères (le premier est vide).
    pub glyphs: Vec<Slices>,
    index: HashMap<Slices, usize>,
}

impl Charset {
    /// Caractères de toutes les frames `frames` (avec leur contexte de
    /// couleur) ; erreur s'ils dépassent la capacité des jeux.
    ///
    /// # Erreurs
    /// [`FormatError::Unsupported`] si plus de caractères que
    /// [`Sets::capacity`].
    pub fn build<'a>(
        sets: Sets,
        t: Transparency,
        frames: impl IntoIterator<Item = (&'a ColorContext, &'a Frame)>,
    ) -> Result<Self, FormatError> {
        let mut glyphs = vec![[0u8; SLICES]];
        let mut index = HashMap::from([([0u8; SLICES], 0usize)]);
        for (ctx, frame) in frames {
            for g in sprite_hardware::ef9345::glyphs(sets.kind, ctx, t, [frame]) {
                index.entry(g).or_insert_with(|| {
                    glyphs.push(g);
                    glyphs.len() - 1
                });
            }
        }
        if glyphs.len() > sets.capacity() {
            return Err(FormatError::Unsupported(tr!(
                "{} caractères redéfinis nécessaires (caractère vide compris), {} disponibles dans la mémoire vidéo de l'Alice",
                glyphs.len(),
                sets.capacity()
            )));
        }
        Ok(Self {
            sets,
            glyphs,
            index,
        })
    }

    /// Octets C et B du caractère de tranches `slices`.
    pub fn code(&self, slices: &Slices) -> Option<(u8, u8)> {
        let j = *self.index.get(slices)?;
        let (_, b, c) = self.sets.glyph(j)?;
        Some((c, b))
    }

    /// Table des caractères (format `.alc`, voir le module).
    ///
    /// ```
    /// use sprite_formats::native::alice::Charset;
    /// use sprite_hardware::profiles::alice::sets_of;
    /// let cs = Charset::build(sets_of("sw-bichrome").unwrap(), sprite_core::Transparency::Mask, []).unwrap();
    /// // Caractère vide seul : bloc 4 (R6 = $20, d0), code 0, tranche 0.
    /// assert_eq!(cs.table(), [0, 1, 0x20, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    /// ```
    pub fn table(&self) -> Vec<u8> {
        let mut out = (self.glyphs.len() as u16).to_be_bytes().to_vec();
        for (j, g) in self.glyphs.iter().enumerate() {
            // `build` borne le nombre de caractères : glyph(j) existe.
            let (z, _, c) = self.sets.glyph(j).unwrap_or((0, 0, 0));
            let (r6, r7) = slice_pointer(z, c, 0);
            out.extend([r6, r7]);
            out.extend_from_slice(g);
        }
        out
    }
}

/// Taille d'une frame de `size` pixels en mode `kind` : `2 + 3·W·H`.
pub fn encoded_len(kind: CellKind, size: Size) -> usize {
    let cell = kind.cell();
    2 + 3 * (size.width / cell.width) as usize * (size.height / cell.height) as usize
}

/// Encode une frame (format `.alf`).
///
/// # Erreurs
/// [`FormatError::NotCompliant`] si une cellule est partiellement opaque,
/// a trop de couleurs, ou si la taille n'est pas un multiple de la cellule ;
/// [`FormatError::Unsupported`] si un caractère manque au jeu `charset`.
pub fn encode_frame(
    charset: &Charset,
    ctx: &ColorContext,
    frame: &Frame,
    t: Transparency,
) -> Result<Vec<u8>, FormatError> {
    let kind = charset.sets.kind;
    let cell = kind.cell();
    let size = frame.size();
    let (w, h) = (size.width / cell.width, size.height / cell.height);
    if !size.width.is_multiple_of(cell.width)
        || !size.height.is_multiple_of(cell.height)
        || w > COLUMNS as u32
        || h > 24
    {
        return Err(FormatError::NotCompliant {
            count: 1,
            first: tr!(
                "taille {}×{} : multiple de {}×{} attendu, 40 × 24 cellules au plus",
                size.width,
                size.height,
                cell.width,
                cell.height
            ),
        });
    }
    let mut out = vec![w as u8, h as u8];
    for cy in 0..h {
        for cx in 0..w {
            match frame_cell(kind, ctx, frame, t, cx, cy) {
                None => out.extend([0, 0, 0]),
                Some(None) => {
                    return Err(FormatError::NotCompliant {
                        count: 1,
                        first: tr!(
                            "cellule ({cx}, {cy}) : partiellement transparente ou plus de {} couleurs",
                            kind.colours()
                        ),
                    });
                }
                Some(Some(CellCode { slices, attribute })) => {
                    let (c, b) = charset.code(&slices).ok_or_else(|| {
                        FormatError::Unsupported(tr!(
                            "cellule ({cx}, {cy}) : caractère absent du jeu"
                        ))
                    })?;
                    out.extend([c, b, attribute]);
                }
            }
        }
    }
    Ok(out)
}

/// Cassette `.c10` d'un programme BASIC tokenisé (`CLOAD"NOM"` puis
/// `RUN`) : en-tête de 15 octets comme celui que `CSAVE` construit en
/// `$325F` (relevé dans MAME 0.264, section `[alice-basic]` de
/// `docs/hardware/verification.md`) : nom sur 8 octets, type 0 (programme
/// BASIC), drapeaux ASCII et de pause à 0, `$0000`, puis la **longueur du
/// programme** (poids fort d'abord) ; `program` = octets de `TXTTAB` à
/// `VARTAB` − 1 (lignes, puis les deux octets nuls de fin), en blocs de
/// 255 octets. Lecture : [`crate::native::dragon::read_cas`] (la longueur
/// y paraît comme adresse de chargement).
///
/// ```
/// use sprite_formats::native::alice::c10_basic;
/// use sprite_formats::native::dragon::read_cas;
/// let f = read_cas(&c10_basic("PROBE", &[0x33, 0x4E, 0, 1, 0x83, 0x20, 0x41, 0, 0, 0]).unwrap()).unwrap();
/// assert_eq!((f.name.as_str(), f.file_type, f.exec, f.load), ("PROBE", 0, 0, 10));
/// assert_eq!(f.data.len(), 10);
/// ```
///
/// # Erreurs
/// Nom vide, de plus de 8 caractères ou non ASCII ; programme de plus de
/// 65 535 octets.
pub fn c10_basic(name: &str, program: &[u8]) -> Result<Vec<u8>, FormatError> {
    let len = u16::try_from(program.len()).map_err(|_| {
        FormatError::Unsupported(tr!(
            "programme de {} octets : plus que les 65 535 adressables par le 6803",
            program.len()
        ))
    })?;
    // Arguments : type, adresse de chargement (octets 13-14 de l'en-tête),
    // adresse d'exécution (octets 11-12).
    crate::native::dragon::cas_with_type(name, 0, len, 0, program)
}

/// Organisation mémoire des programmes d'exemple (option `memoire`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    /// Alice 32 de base : 8 Ko de RAM, `$3000`–`$4FFF`.
    K8,
    /// Alice 32 avec extension de 16 Ko (option `-ramsize 24K` de MAME) :
    /// `$3000`–`$8FFF`.
    K24,
    /// Alice 90 : 32 Ko, `$3000`–`$AFFF`.
    K32,
}

impl Memory {
    /// Adresse de chargement des programmes d'exemple, la même partout :
    /// au-dessus du début du programme BASIC (`$3346`, relevé dans MAME).
    pub const ORG: u16 = 0x3400;

    /// Option `memoire` : `8`, `24` ou `32` (Ko).
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "8" => Some(Self::K8),
            "24" => Some(Self::K24),
            "32" => Some(Self::K32),
            _ => None,
        }
    }

    /// Taille de la RAM en Ko.
    pub fn kib(self) -> u32 {
        match self {
            Self::K8 => 8,
            Self::K24 => 24,
            Self::K32 => 32,
        }
    }

    /// Fin (exclue) de la zone du programme : environ 400 octets sous la
    /// pile du BASIC relevée dans MAME 0.264 (`S` = `$4F90`, `$8F90`,
    /// `$AF90` ; `$4F88` pendant `CLOADM`), pour laisser la pile intacte.
    pub fn end(self) -> u16 {
        match self {
            Self::K8 => 0x4E00,
            Self::K24 => 0x8E00,
            Self::K32 => 0xAE00,
        }
    }
}

/// Une cellule de la page : octets C, B, A.
pub type Cell = [u8; 3];

/// Modèle de l'EF9345 réglé comme le BASIC de l'Alice (40 colonnes, codes
/// longs, page en bloc 0) : mémoire vidéo de 8 Ko en blocs logiques `Z`
/// (0 à 7) de 32 tampons `Y` de 40 octets `X`, registres `DOR` et `ROR`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    blocks: Vec<[[u8; COLUMNS]; 32]>,
    /// Registre `DOR`.
    pub dor: u8,
    /// Registre `ROR`.
    pub ror: u8,
    /// Couleur de la marge (`MAT` bits 2–0).
    pub margin: u8,
}

impl Default for Screen {
    fn default() -> Self {
        Self::new()
    }
}

impl Screen {
    /// Mémoire vidéo nulle, registres du BASIC.
    pub fn new() -> Self {
        Self {
            blocks: vec![[[0; COLUMNS]; 32]; 8],
            dor: basic::DOR,
            ror: basic::ROR,
            margin: basic::MAT & 7,
        }
    }

    /// Adresse logique (bloc, Y, X) du pointeur R6/R7 (figure 11 de la
    /// fiche ; `d1` ignoré, 8 Ko). `None` si X > 39.
    fn locate(r6: u8, r7: u8) -> Option<(usize, usize, usize)> {
        let z =
            usize::from((r7 >> 7) & 1) | usize::from((r7 >> 5) & 2) | usize::from((r6 >> 3) & 4);
        let mut y = usize::from(r6 & 0x1F);
        if y < 8 {
            y &= 1;
        }
        let x = usize::from(r7 & 0x3F);
        (x < COLUMNS).then_some((z, y, x))
    }

    /// Commande `OCT` (`$30`) : R1 → mémoire au pointeur principal.
    pub fn oct(&mut self, r6: u8, r7: u8, r1: u8) {
        if let Some((z, y, x)) = Self::locate(r6, r7) {
            self.blocks[z][y][x] = r1;
        }
    }

    /// Commande `KRF` (`$00`) en codes longs : C, B, A dans les blocs `Z`,
    /// `Z + 1`, `Z + 2` (page en bloc pair ; MAME : `+ 0x800`, `+ 0x1000`).
    pub fn krf(&mut self, r6: u8, r7: u8, cell: Cell) {
        if let Some((z, y, x)) = Self::locate(r6, r7) {
            for (k, v) in cell.into_iter().enumerate() {
                if let Some(b) = self.blocks.get_mut(z + k) {
                    b[y][x] = v;
                }
            }
        }
    }

    /// Charge une table des caractères (`.alc`) comme `alice_chars`.
    ///
    /// # Erreurs
    /// Table tronquée.
    pub fn load_chars(&mut self, table: &[u8]) -> Result<(), FormatError> {
        let n = usize::from(u16::from_be_bytes([
            *table.first().ok_or_else(|| corrupt("table vide"))?,
            *table.get(1).ok_or_else(|| corrupt("table tronquée"))?,
        ]));
        for j in 0..n {
            let e = table
                .get(2 + j * GLYPH_ENTRY..2 + (j + 1) * GLYPH_ENTRY)
                .ok_or_else(|| corrupt("table tronquée"))?;
            for t in 0..SLICES {
                self.oct(e[0], e[1].wrapping_add(4 * t as u8), e[2 + t]);
            }
        }
        Ok(())
    }

    /// Tampon `Y` de la rangée d'écran `row` (0 = rangée de service, `Y` =
    /// 0 ; 1 à 24 = bulk, `Y` = `YOR + row − 1` modulo 24 dans 8 à 31 ;
    /// MAME, `indexblock`).
    pub fn row_buffer(&self, row: usize) -> usize {
        if row == 0 {
            return 0;
        }
        let j = usize::from(self.ror & 0x1F) + row - 1;
        if j > 31 { j - 24 } else { j }
    }

    /// Cellule de la page en rangée d'écran `row`, colonne `col`.
    pub fn cell(&self, row: usize, col: usize) -> Cell {
        let y = self.row_buffer(row);
        [0, 1, 2].map(|k| self.blocks[k][y][col])
    }

    /// Dessine une frame `.alf` en (colonne, rangée du bulk) comme
    /// `alice_draw` : `Ok(false)` et rien d'écrit si elle déborde.
    ///
    /// # Erreurs
    /// Frame tronquée.
    pub fn draw(&mut self, frame: &[u8], col: u8, row: u8) -> Result<bool, FormatError> {
        let (w, h) = match frame {
            [w, h, ..] => (*w, *h),
            _ => return Err(corrupt("frame tronquée")),
        };
        if h == 0 || w == 0 {
            return Ok(true);
        }
        if u16::from(row) + u16::from(h) > 24 || u16::from(col) + u16::from(w) > 40 {
            return Ok(false);
        }
        let cells = frame
            .get(2..2 + 3 * usize::from(w) * usize::from(h))
            .ok_or_else(|| corrupt("frame tronquée"))?;
        for (i, c) in cells.chunks_exact(3).enumerate() {
            if c[1] == 0 {
                continue;
            }
            let (cx, cy) = (i % usize::from(w), i / usize::from(w));
            let y = 8 + row + cy as u8;
            self.krf(y, col + cx as u8, [c[0], c[1], c[2]]);
        }
        Ok(true)
    }

    /// Tranche `nt` du caractère `code` du jeu rangé en bloc `z`.
    fn slice(&self, z: usize, code: u8, nt: usize) -> u8 {
        let y = usize::from((code & 0x7F) >> 2);
        let x = 4 * nt + usize::from(code & 3);
        let y = if y < 8 { y & 1 } else { y };
        self.blocks.get(z).map_or(0, |b| b[y][x])
    }

    /// Couleurs (codes 0 à 7) des 8 points de la ligne `line` (0 à 9) d'une
    /// cellule C, B, A.
    ///
    /// # Erreurs
    /// Cellule hors du sous-ensemble modélisé : jeux de la ROM, attributs
    /// (double taille, masquage, incrustation, clignotement, inversion,
    /// soulignement), jeu G'0 ou quadrichrome au-delà de 8 Ko.
    pub fn cell_line(&self, cell: Cell, line: usize) -> Result<[u8; 8], FormatError> {
        let [c, b, a] = cell;
        let unsupported =
            || FormatError::Unsupported(tr!("cellule C={c:02X} B={b:02X} A={a:02X} non modélisée"));
        if b & 0xC0 == 0xC0 {
            if b & 0x07 != 0 || self.dor & 0x80 != 0 {
                return Err(unsupported());
            }
            let z = usize::from((b >> 5) & 1) << 2
                | usize::from((b >> 3) & 1) << 1
                | usize::from((b >> 4) & 1);
            let s = self.slice(z, c, line);
            return Ok(std::array::from_fn(|x| {
                dot_colour(CellKind::Quadrichrome, s, a, x as u32)
            }));
        }
        if b & 0x0F != 0 || a & 0x88 != 0 {
            return Err(unsupported());
        }
        let g1 = usize::from((self.dor >> 4) & 7) << 1;
        let z = match b >> 4 {
            8 if self.dor & 8 == 0 => usize::from(self.dor & 7),
            0xA => g1,
            0xB => g1 | 1,
            _ => return Err(unsupported()),
        };
        let s = self.slice(z, c, line);
        Ok(std::array::from_fn(|x| {
            dot_colour(CellKind::Bichrome, s, a, x as u32)
        }))
    }

    /// Image de 336×270 codes de couleur comme MAME : marge d'une cellule
    /// autour de la rangée de service (lignes 10 à 19) et du bulk (lignes 20
    /// à 259).
    ///
    /// # Erreurs
    /// Comme [`Screen::cell_line`] ; page ailleurs qu'en bloc 0.
    pub fn render(&self) -> Result<Vec<u8>, FormatError> {
        if self.ror & 0xE0 != 0 {
            return Err(FormatError::Unsupported(tr!(
                "page de l'EF9345 hors du bloc 0 (ROR = {:02X})",
                self.ror
            )));
        }
        let (w, h) = (IMAGE_WIDTH as usize, IMAGE_HEIGHT as usize);
        let mut img = vec![self.margin; w * h];
        for row in 0..SCREEN_ROWS {
            for col in 0..COLUMNS {
                let cell = self.cell(row, col);
                for line in 0..SLICES {
                    let dots = self.cell_line(cell, line)?;
                    let y = (row + 1) * SLICES + line;
                    let x = (col + 1) * 8;
                    img[y * w + x..y * w + x + 8].copy_from_slice(&dots);
                }
            }
        }
        Ok(img)
    }
}

/// Code C du caractère vide (caractère 0 du premier jeu).
pub const BLANK_CODE: u8 = set_code(0);

/// Octet A d'une cellule unie de couleur `colour` : `C1 = C0` en
/// bichrome, masque d'une couleur en quadrichrome.
pub const fn plain_attribute(kind: CellKind, colour: u8) -> u8 {
    match kind {
        CellKind::Bichrome => (colour << 4) | colour,
        CellKind::Quadrichrome => 1 << colour,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Point, Project, SpriteRef};
    use sprite_hardware::find_mode;
    use sprite_hardware::model::default_palette;
    use sprite_hardware::profiles::alice::sets_of;

    fn project(mode_id: &str, w: u32, h: u32, f: impl Fn(i32, i32) -> Option<u32>) -> Project {
        let (_, mode) = find_mode("alice", mode_id).unwrap();
        let size = Size::new(w, h);
        let mut p = Project::new("t", "alice", mode_id, default_palette(mode), size, 0).unwrap();
        let fm = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for pt in size.rect().points() {
            fm.paint(
                pt,
                f(pt.x, pt.y).map_or(Ink::Erase, Ink::Color),
                Transparency::Mask,
            );
        }
        p
    }

    fn parts(p: &Project) -> (ColorContext, &Frame) {
        let (_, mode) = find_mode("alice", &p.mode).unwrap();
        let sprite = &p.sheets[0].sprites[0];
        (
            ColorContext::for_sprite(mode, p, sprite),
            &sprite.animations[0].frames[0],
        )
    }

    #[test]
    fn bichrome_frame_round_trips_through_the_screen_model() {
        // 16×20 : cellule (0,0) motif rouge/jaune, (1,0) transparente,
        // (0,1) unie bleue, (1,1) inverse de (0,0).
        let p = project("sw-bichrome", 16, 20, |x, y| {
            let (cx, cy) = (x / 8, y / 10);
            let bit = (x % 8 + 2 * (y % 10)) % 3 == 0;
            match (cx, cy) {
                (1, 0) => None,
                (0, 1) => Some(4),
                (0, 0) => Some(if bit { 1 } else { 3 }),
                _ => Some(if bit { 6 } else { 2 }),
            }
        });
        let (ctx, frame) = parts(&p);
        let sets = sets_of("sw-bichrome").unwrap();
        let cs = Charset::build(sets, Transparency::Mask, [(&ctx, frame)]).unwrap();
        // Vide, puis le motif (partagé par la cellule inverse).
        assert_eq!(cs.glyphs.len(), 2);
        let bytes = encode_frame(&cs, &ctx, frame, Transparency::Mask).unwrap();
        assert_eq!(
            bytes.len(),
            encoded_len(CellKind::Bichrome, Size::new(16, 20))
        );
        assert_eq!(&bytes[..2], &[2, 2]);
        assert_eq!(&bytes[5..8], &[0, 0, 0]);
        // Cellule unie : caractère vide, C1 = C0 = bleu.
        assert_eq!(&bytes[8..11], &[0, 0x80, 0x44]);
        let mut s = Screen::new();
        s.dor = sets.dor;
        s.load_chars(&cs.table()).unwrap();
        for row in 0..SCREEN_ROWS {
            for col in 0..COLUMNS {
                let y = s.row_buffer(row) as u8;
                s.krf(
                    y,
                    col as u8,
                    [BLANK_CODE, 0x80, plain_attribute(CellKind::Bichrome, 0)],
                );
            }
        }
        assert!(s.draw(&bytes, 3, 5).unwrap());
        assert!(!s.draw(&bytes, 39, 0).unwrap());
        assert!(!s.draw(&bytes, 0, 23).unwrap());
        let img = s.render().unwrap();
        for y in 0..20 {
            for x in 0..16 {
                let p = Point::new(x, y);
                let want = if frame.is_opaque(p, Transparency::Mask) {
                    frame.pixels.get(p).unwrap() as u8
                } else {
                    0
                };
                let (ix, iy) = (8 + 3 * 8 + x as usize, 20 + 5 * 10 + y as usize);
                assert_eq!(img[iy * 336 + ix], want, "({x}, {y})");
            }
        }
    }

    #[test]
    fn quadrichrome_cells_double_their_dots() {
        let p = project("sw-quadrichrome", 4, 10, |x, y| {
            Some(((x + y) % 4) as u32 * 2)
        });
        let (ctx, frame) = parts(&p);
        let sets = sets_of("sw-quadrichrome").unwrap();
        let cs = Charset::build(sets, Transparency::Mask, [(&ctx, frame)]).unwrap();
        let bytes = encode_frame(&cs, &ctx, frame, Transparency::Mask).unwrap();
        // Caractère 1 : code 1 du jeu Q4 (B = $E0), couleurs 0, 2, 4, 6.
        assert_eq!(bytes, {
            let mut v = vec![1, 1];
            v.extend([1, 0xE0, 0b0101_0101]);
            v
        });
        let table = cs.table();
        // Caractère 1 : bloc 4, code 1 → R6 = $20, R7 = 1 ; tranche 0 :
        // points 0, 2, 4, 6 → rangs 0, 1, 2, 3.
        assert_eq!(&table[14..17], &[0x20, 0x01, 0b11_10_01_00]);
        let mut s = Screen::new();
        s.load_chars(&table).unwrap();
        s.draw(&bytes, 0, 0).unwrap();
        let line = s.cell_line(s.cell(1, 0), 0).unwrap();
        assert_eq!(line, [0, 0, 2, 2, 4, 4, 6, 6]);
    }

    #[test]
    fn non_compliant_cells_and_budget_are_refused() {
        let p = project("sw-bichrome", 8, 10, |x, _| Some(x as u32 % 3));
        let (ctx, frame) = parts(&p);
        let sets = sets_of("sw-bichrome").unwrap();
        let cs = Charset::build(sets, Transparency::Mask, [(&ctx, frame)]).unwrap();
        assert!(matches!(
            encode_frame(&cs, &ctx, frame, Transparency::Mask),
            Err(FormatError::NotCompliant { .. })
        ));
        // 320×240 de cellules toutes différentes : 960 caractères > 300.
        let big = project("sw-bichrome", 320, 240, |x, y| {
            let n = (x / 8 + 40 * (y / 10)) as u32;
            let k = (x % 8 + 8 * (y % 10)) as u32;
            let bit = k < 10 && (n >> k) & 1 == 1;
            Some(u32::from(bit))
        });
        let (ctx, frame) = parts(&big);
        assert!(matches!(
            Charset::build(sets, Transparency::Mask, [(&ctx, frame)]),
            Err(FormatError::Unsupported(_))
        ));
    }

    #[test]
    fn memory_options() {
        assert_eq!(Memory::parse("8"), Some(Memory::K8));
        assert_eq!(Memory::parse("32").map(Memory::end), Some(0xAE00));
        assert_eq!(Memory::parse("16"), None);
        // Le programme commence après le texte BASIC vide (TXTTAB = $3346).
        const { assert!(Memory::ORG > 0x3348) };
        assert_eq!(Memory::K24.kib(), 24);
    }
}
