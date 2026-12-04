//! Hold-And-Modify (HAM) de l'Amiga : règle, codage, décodage, approximation.
//!
//! Règles (référence `amiga-ham-ehb`, voir `docs/hardware/verification.md`,
//! vérifiées dans FS-UAE).
//!
//! **HAM6** (OCS/ECS, 6 bitplans en basse résolution, `BPLCON0` bit 11
//! `HOMOD`) : la valeur de 6 bits d'un pixel se lit `cc nnnn`, `cc` = bits
//! des plans 6 et 5 (bits 5 et 4 de la valeur), `nnnn` = donnée de 4 bits.
//!
//! **HAM8** (AGA, 8 bitplans, `HOMOD`) : la valeur de 8 bits se lit
//! `nnnnnn cc`, `cc` = bits des plans 2 et 1 (bits 1 et 0), `nnnnnn` =
//! donnée de 6 bits (WinUAE, `drawing.cpp`, `decode_ham_pixel_aga` :
//! `switch (pv & 0x3)`, `pc = pv >> 2`).
//!
//! | `cc` | effet |
//! |---|---|
//! | `00` | couleur du registre de base d'index `n` (`COLOR00…15` en HAM6, `00…63` en HAM8) |
//! | `01` | couleur du pixel de gauche, **bleu** modifié |
//! | `10` | couleur du pixel de gauche, **rouge** modifié |
//! | `11` | couleur du pixel de gauche, **vert** modifié |
//!
//! « Modifié » : en HAM6, la composante de 4 bits est remplacée par `nnnn` ;
//! en HAM8, les **6 bits forts** de la composante de 8 bits sont remplacés
//! par `nnnnnn` et ses **2 bits faibles sont conservés** (WinUAE :
//! `ham_lastcolor &= 0xFFFF03; ham_lastcolor |= (pw & 0xFC)` pour le bleu).
//! Au début de la fenêtre d'affichage, la couleur « de gauche » est
//! `COLOR00` (WinUAE, `setlasthamcolor`).
//!
//! **Sprite logiciel** : le pixel à gauche d'un sprite appartient au décor,
//! que la routine d'affichage ne connaît pas. L'éditeur exige donc que le
//! premier pixel opaque de chaque ligne, et le premier qui suit un pixel
//! transparent, soit une **couleur de base** (registre) : la couleur de
//! chaque pixel du sprite est alors exacte quel que soit le décor. Les
//! pixels suivants sont soit une couleur de base, soit la couleur du pixel
//! précédent avec au plus une composante modifiée (en HAM8, les 2 bits
//! faibles de cette composante doivent rester ceux du pixel précédent).
//!
//! Limite inhérente au matériel, documentée et non vérifiable par
//! l'éditeur : un pixel du **décor** situé juste à droite d'un segment opaque
//! du sprite, s'il est lui-même de type « modifier », change de couleur (il
//! hérite des autres composantes du dernier pixel du sprite). Un décor
//! dessiné en couleurs de base n'est pas affecté.
//!
//! Les couleurs manipulées ici sont des **codes** `r << 2b | g << b | b`,
//! `b` = bits par composante ([`HamMode::component_bits`]) : `$RGB` sur
//! 12 bits en HAM6 (registres OCS/ECS), `$RRGGBB` sur 24 bits en HAM8
//! (registres AGA). Ce sont les codes `HwColor` des palettes physiques.

use sprite_core::{Frame, Point, Rgba8, Transparency};

/// Variante Hold-And-Modify.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HamMode {
    /// HAM6 de l'OCS/ECS : 6 bitplans, 16 registres de base, composantes de
    /// 4 bits entièrement remplacées (4096 couleurs).
    Ham6,
    /// HAM8 de l'AGA : 8 bitplans, 64 registres de base de 24 bits,
    /// modification des 6 bits forts d'une composante de 8 bits.
    Ham8,
}

impl HamMode {
    /// Nombre de registres de base (`COLOR00…15` en HAM6, `00…63` en HAM8).
    pub fn base_entries(self) -> usize {
        match self {
            HamMode::Ham6 => 16,
            HamMode::Ham8 => 64,
        }
    }

    /// Nombre de bitplans.
    pub fn planes(self) -> u32 {
        match self {
            HamMode::Ham6 => 6,
            HamMode::Ham8 => 8,
        }
    }

    /// Bits par composante des codes couleur (4 en HAM6, 8 en HAM8).
    pub fn component_bits(self) -> u32 {
        match self {
            HamMode::Ham6 => 4,
            HamMode::Ham8 => 8,
        }
    }

    /// Bits de donnée d'un pixel : bits forts d'une composante remplacés
    /// par une modification, et largeur de l'index de base (4 ou 6).
    pub fn data_bits(self) -> u32 {
        match self {
            HamMode::Ham6 => 4,
            HamMode::Ham8 => 6,
        }
    }

    /// Libellé court.
    pub fn label(self) -> &'static str {
        match self {
            HamMode::Ham6 => "HAM6",
            HamMode::Ham8 => "HAM8",
        }
    }

    /// Masque d'une composante (`$F` ou `$FF`).
    fn component_mask(self) -> u32 {
        (1 << self.component_bits()) - 1
    }

    /// Bits faibles d'une composante conservés par une modification (aucun
    /// en HAM6, 2 en HAM8).
    fn kept_bits(self) -> u32 {
        self.component_bits() - self.data_bits()
    }

    /// Décalage de la composante `c` (0 = bleu, 1 = vert, 2 = rouge) dans un
    /// code.
    fn shift(self, c: u32) -> u32 {
        c * self.component_bits()
    }

    /// Composante `c` d'un code.
    fn component(self, code: u32, c: u32) -> u32 {
        code >> self.shift(c) & self.component_mask()
    }

    /// `prev` dont les bits forts de la composante `c` sont remplacés par
    /// `data` (les bits faibles conservés).
    fn modify(self, prev: u32, c: u32, data: u32) -> u32 {
        let high = (self.component_mask() >> self.kept_bits()) << self.kept_bits();
        let mask = high << self.shift(c);
        prev & !mask | (data << self.kept_bits() << self.shift(c)) & mask
    }
}

/// Opération HAM d'un pixel opaque ; la donnée est un index de base ou les
/// bits forts de la composante modifiée ([`HamMode::data_bits`] bits).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HamOp {
    /// Registre de base.
    Base(u8),
    /// Bleu modifié.
    Blue(u8),
    /// Rouge modifié.
    Red(u8),
    /// Vert modifié.
    Green(u8),
}

impl HamOp {
    /// Code de contrôle `cc` et donnée.
    fn parts(self) -> (u8, u8) {
        match self {
            HamOp::Base(n) => (0, n),
            HamOp::Blue(v) => (1, v),
            HamOp::Red(v) => (2, v),
            HamOp::Green(v) => (3, v),
        }
    }

    /// Composante modifiée (0 = bleu, 1 = vert, 2 = rouge), `None` pour un
    /// registre de base.
    fn channel(self) -> Option<u32> {
        match self {
            HamOp::Base(_) => None,
            HamOp::Blue(_) => Some(0),
            HamOp::Green(_) => Some(1),
            HamOp::Red(_) => Some(2),
        }
    }

    /// Valeur du pixel dans les bitplans : `cc nnnn` (HAM6, 6 bits) ou
    /// `nnnnnn cc` (HAM8, 8 bits). La donnée est tronquée à
    /// [`HamMode::data_bits`] bits.
    pub fn value(self, mode: HamMode) -> u8 {
        let (cc, n) = self.parts();
        let n = n & ((1 << mode.data_bits()) - 1) as u8;
        match mode {
            HamMode::Ham6 => cc << 4 | n,
            HamMode::Ham8 => n << 2 | cc,
        }
    }

    /// Opération correspondant à une valeur de pixel (bits au-delà de
    /// [`HamMode::planes`] ignorés).
    pub fn from_value(v: u8, mode: HamMode) -> Self {
        let (cc, n) = match mode {
            HamMode::Ham6 => (v >> 4 & 3, v & 15),
            HamMode::Ham8 => (v & 3, v >> 2),
        };
        match cc {
            0 => HamOp::Base(n),
            1 => HamOp::Blue(n),
            2 => HamOp::Red(n),
            _ => HamOp::Green(n),
        }
    }

    /// Couleur produite à partir de la couleur de gauche `prev` (`None` si
    /// inconnue : seul un registre de base donne alors une couleur).
    pub fn apply(self, mode: HamMode, prev: Option<u32>, base: &[u32]) -> Option<u32> {
        let (_, n) = self.parts();
        match self.channel() {
            None => base.get(usize::from(n)).copied(),
            Some(c) => prev.map(|p| mode.modify(p, c, u32::from(n))),
        }
    }
}

/// Code d'une couleur (composantes arrondies à
/// [`HamMode::component_bits`] bits).
pub fn code_of(mode: HamMode, c: Rgba8) -> u32 {
    let b = mode.component_bits() as u8;
    let q = |v: u8| crate::model::reduce_level(v, b);
    q(c.r) << mode.shift(2) | q(c.g) << mode.shift(1) | q(c.b)
}

/// Couleur d'affichage d'un code.
pub fn rgba_of(mode: HamMode, code: u32) -> Rgba8 {
    let b = mode.component_bits() as u8;
    let e = |c: u32| crate::model::expand_level(mode.component(code, c), b);
    Rgba8::rgb(e(2), e(1), e(0))
}

/// Codes des registres de base pris dans les entrées d'une palette (au plus
/// [`HamMode::base_entries`]).
pub fn base_codes(mode: HamMode, entries: &[sprite_core::HwColor]) -> Vec<u32> {
    entries
        .iter()
        .take(mode.base_entries())
        .map(|c| c.0)
        .collect()
}

/// Ligne `y` d'une frame en codes (`None` = pixel transparent).
pub fn frame_row(mode: HamMode, frame: &Frame, y: i32, t: Transparency) -> Vec<Option<u32>> {
    (0..frame.size().width as i32)
        .map(|x| {
            let p = Point::new(x, y);
            frame
                .is_opaque(p, t)
                .then(|| frame.pixels.get(p))
                .flatten()
                .map(|v| code_of(mode, Rgba8::from_u32(v)))
        })
        .collect()
}

/// Opération qui produit `target` après `prev`, sans perte : registre de
/// base d'abord (premier index égal), sinon une seule composante modifiée
/// (si `target == prev`, le bleu est « modifié » en lui-même). `None` si la
/// couleur est inaccessible (en HAM8, aussi quand les 2 bits faibles de la
/// composante qui change diffèrent de ceux de `prev`).
pub fn op_for(mode: HamMode, prev: Option<u32>, target: u32, base: &[u32]) -> Option<HamOp> {
    if let Some(i) = base.iter().position(|&b| b == target) {
        return Some(HamOp::Base(i as u8));
    }
    let p = prev?;
    let changed: Vec<u32> = (0..3)
        .filter(|&c| mode.component(p, c) != mode.component(target, c))
        .collect();
    let c = match changed[..] {
        [] => 0,
        [c] => c,
        _ => return None,
    };
    let data = (mode.component(target, c) >> mode.kept_bits()) as u8;
    let op = match c {
        0 => HamOp::Blue(data),
        1 => HamOp::Green(data),
        _ => HamOp::Red(data),
    };
    (op.apply(mode, prev, base) == Some(target)).then_some(op)
}

/// Code une ligne de sprite (`None` = pixel transparent, dont le voisin de
/// droite repart d'une couleur inconnue).
///
/// # Erreurs
/// Abscisses des pixels inaccessibles (couleur ni de base ni obtenue en
/// modifiant une seule composante de la précédente, ou pixel « modifier »
/// après un pixel transparent ou en début de ligne).
pub fn encode_row(
    mode: HamMode,
    row: &[Option<u32>],
    base: &[u32],
) -> Result<Vec<Option<HamOp>>, Vec<usize>> {
    let mut out = Vec::with_capacity(row.len());
    let mut bad = Vec::new();
    let mut prev = None;
    for (x, px) in row.iter().enumerate() {
        match px {
            None => {
                out.push(None);
                prev = None;
            }
            Some(c) => {
                match op_for(mode, prev, *c, base) {
                    Some(op) => out.push(Some(op)),
                    None => {
                        bad.push(x);
                        out.push(None);
                    }
                }
                // Après un pixel fautif, la suite de la ligne est jugée par
                // rapport à la couleur voulue : une seule erreur par pixel.
                prev = Some(*c);
            }
        }
    }
    if bad.is_empty() { Ok(out) } else { Err(bad) }
}

/// Décode une ligne (inverse d'[`encode_row`]) : `None` = transparent.
///
/// # Erreurs
/// Abscisse du premier pixel « modifier » dont le voisin de gauche est
/// inconnu (début de ligne ou pixel transparent), ou d'un index de base
/// absent de `base`.
pub fn decode_row(
    mode: HamMode,
    ops: &[Option<HamOp>],
    base: &[u32],
) -> Result<Vec<Option<u32>>, usize> {
    let mut prev = None;
    ops.iter()
        .enumerate()
        .map(|(x, op)| match op {
            None => {
                prev = None;
                Ok(None)
            }
            Some(op) => {
                let c = op.apply(mode, prev, base).ok_or(x)?;
                prev = Some(c);
                Ok(Some(c))
            }
        })
        .collect()
}

/// Distance entre deux codes : celle du reste de l'éditeur
/// (`Rgba8::distance2`, pondération « redmean ») sur les couleurs affichées.
fn distance(mode: HamMode, a: u32, b: u32) -> u32 {
    rgba_of(mode, a).distance2(rgba_of(mode, b))
}

/// Approximation gloutonne d'une ligne : chaque pixel opaque reçoit, parmi
/// les couleurs accessibles (registres de base, et la couleur obtenue du
/// pixel précédent en modifiant une composante vers celle de la cible), la
/// plus proche de la couleur voulue. Résultat toujours accepté par
/// [`encode_row`] dès que `base` n'est pas vide ; les pixels déjà
/// accessibles ne changent pas.
pub fn approximate_row(mode: HamMode, row: &[Option<u32>], base: &[u32]) -> Vec<Option<u32>> {
    let mut prev: Option<u32> = None;
    row.iter()
        .map(|px| {
            let Some(t) = *px else {
                prev = None;
                return None;
            };
            if op_for(mode, prev, t, base).is_some() {
                prev = Some(t);
                return Some(t);
            }
            let mut cands: Vec<u32> = base.to_vec();
            if let Some(p) = prev {
                for c in 0..3 {
                    let data = mode.component(t, c) >> mode.kept_bits();
                    cands.push(mode.modify(p, c, data));
                }
            }
            // Sans couleur de base ni voisin connu, rien n'est accessible :
            // le pixel garde sa couleur (le validateur le signalera).
            let best = cands
                .iter()
                .copied()
                .min_by_key(|&c| distance(mode, c, t))
                .unwrap_or(t);
            prev = Some(best);
            Some(best)
        })
        .collect()
}

/// Applique [`approximate_row`] à la ligne `y` d'une frame et retourne les
/// pixels recolorés (position, code d'origine, nouveau code).
pub fn approximate_frame_row(
    mode: HamMode,
    frame: &mut Frame,
    y: i32,
    t: Transparency,
    base: &[u32],
) -> Vec<(Point, u32, u32)> {
    let row = frame_row(mode, frame, y, t);
    let mut changed = Vec::new();
    for (x, (old, new)) in row
        .iter()
        .zip(approximate_row(mode, &row, base))
        .enumerate()
    {
        if let (Some(o), Some(n)) = (*old, new)
            && o != n
        {
            let p = Point::new(x as i32, y);
            frame.pixels.set(p, rgba_of(mode, n).to_u32());
            changed.push((p, o, n));
        }
    }
    changed
}

/// Dégradé « en escalier » entre deux codes, calculé par [`staircase`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staircase {
    /// Codes successifs, départ compris : le premier est `from`, le dernier
    /// la couleur d'arrivée atteignable (voir [`Self::exact_end`]).
    pub codes: Vec<u32>,
    /// Vrai si le dernier code est exactement la couleur d'arrivée demandée.
    /// Faux seulement en HAM8 quand les 2 bits faibles d'une composante
    /// d'arrivée diffèrent de ceux du départ : une modification les
    /// conserve, la dernière couleur garde donc ceux du départ (seul un
    /// registre de base donnerait la couleur exacte).
    pub exact_end: bool,
}

/// Écart, en crans de modification, de chaque composante (0 = bleu,
/// 1 = vert, 2 = rouge) entre `from` et `to`.
fn staircase_gaps(mode: HamMode, from: u32, to: u32) -> [u32; 3] {
    let high = |code: u32, c: u32| mode.component(code, c) >> mode.kept_bits();
    [0, 1, 2].map(|c| high(from, c).abs_diff(high(to, c)))
}

/// Nombres de couleurs possibles `(minimum, maximum)`, départ et arrivée
/// compris, d'un dégradé en escalier de `from` à `to` (voir [`staircase`]).
///
/// - minimum : une couleur de plus que le nombre de composantes qui
///   changent (chaque pas ne peut en changer qu'une) ;
/// - maximum : une couleur de plus que la somme des écarts, en crans de
///   modification (pas d'un cran : 1/15 en HAM6, 4/255 en HAM8) ; au-delà,
///   des couleurs se répéteraient.
///
/// `(1, 1)` si les deux couleurs sont atteignables sans aucun pas.
pub fn staircase_bounds(mode: HamMode, from: u32, to: u32) -> (usize, usize) {
    let gaps = staircase_gaps(mode, from, to);
    let total: u32 = gaps.iter().sum();
    let changing = gaps.iter().filter(|&&g| g > 0).count();
    if total == 0 {
        (1, 1)
    } else {
        (changing + 1, total as usize + 1)
    }
}

/// Dégradé de `from` à `to` dont **deux couleurs consécutives ne diffèrent
/// que par une composante** : peint de gauche à droite, chaque pixel après
/// le premier est un pixel « modifier » ([`op_for`] le trouve sans registre
/// de base). `colors` (départ et arrivée compris) est ramené dans
/// [`staircase_bounds`].
///
/// ## Algorithme
///
/// Les composantes sont comptées en **crans de modification** : la donnée
/// d'un pixel « modifier » (4 bits en HAM6, 6 bits forts en HAM8 ; les
/// 2 bits faibles d'une composante HAM8 sont ceux du départ et ne changent
/// jamais). Pour `n` couleurs, il y a `n − 1` pas ; au pas `k`, le point
/// idéal est `from + (to − from) × k / (n − 1)` sur la droite. On choisit,
/// parmi les composantes qui n'ont pas atteint l'arrivée, celle qui est la
/// plus **en retard** sur ce point idéal (à égalité : vert, puis rouge,
/// puis bleu, l'œil étant plus sensible au vert), et on l'avance de son
/// retard arrondi, au moins d'un cran. Deux bornes garantissent d'arriver
/// exactement en `n` couleurs :
///
/// - une avance ne consomme jamais tant de crans qu'il en manquerait pour
///   les pas restants (chaque pas avance d'au moins un cran : aucune
///   couleur ne se répète) ;
/// - quand il reste autant de pas que de composantes à finir, chaque pas
///   amène une composante directement à sa valeur d'arrivée.
///
/// Chaque composante évolue donc de façon monotone de sa valeur de départ
/// à sa valeur d'arrivée. Avec le nombre maximal de couleurs, chaque pas
/// avance d'un seul cran : c'est le tracé discret (« en escalier ») le plus
/// proche de la droite. Avec moins de couleurs, les marches sont plus
/// hautes ; le retard sur la droite reste borné par la plus haute marche.
///
/// Le premier pixel d'une ligne (ou après un pixel transparent) doit être
/// un registre de base : c'est à l'appelant de vérifier que `from` en est
/// un (l'interface le signale et propose de l'ajouter).
///
/// ```
/// use sprite_hardware::ham::{HamMode, op_for, staircase};
/// let s = staircase(HamMode::Ham6, 0x000, 0x321, 7);
/// assert_eq!(s.codes, vec![0x000, 0x100, 0x110, 0x210, 0x211, 0x221, 0x321]);
/// for w in s.codes.windows(2) {
///     assert!(op_for(HamMode::Ham6, Some(w[0]), w[1], &[]).is_some());
/// }
/// ```
pub fn staircase(mode: HamMode, from: u32, to: u32, colors: usize) -> Staircase {
    let (min, max) = staircase_bounds(mode, from, to);
    let steps = colors.clamp(min, max) - 1;
    let high = |code: u32, c: usize| i64::from(mode.component(code, c as u32) >> mode.kept_bits());
    let start = [0, 1, 2].map(|c| high(from, c));
    let end = [0, 1, 2].map(|c| high(to, c));
    let reach = (0..3).fold(from, |code, c| {
        mode.modify(code, c as u32, end[c as usize] as u32)
    });
    let mut cur = start;
    let mut code = from;
    let mut codes = Vec::with_capacity(steps + 1);
    codes.push(from);
    for k in 1..=steps {
        let remaining = (steps - k + 1) as i64;
        let gap = |cur: &[i64; 3], c: usize| (end[c] - cur[c]).abs();
        let units: i64 = (0..3).map(|c| gap(&cur, c)).sum();
        // Ordre de préférence à égalité : vert, rouge, bleu.
        let changing: Vec<usize> = [1, 2, 0]
            .into_iter()
            .filter(|&c| gap(&cur, c) > 0)
            .collect();
        let t = k as f64 / steps as f64;
        let lag = |c: usize| {
            let ideal = start[c] as f64 + (end[c] - start[c]) as f64 * t;
            (ideal - cur[c] as f64) * (end[c] - cur[c]).signum() as f64
        };
        // Égalité à 1e-9 près : les retards égaux en théorie diffèrent
        // parfois au dernier bit (arrondi des flottants).
        let mut best: Option<usize> = None;
        for &c in &changing {
            if best.is_none_or(|b| lag(c) > lag(b) + 1e-9) {
                best = Some(c);
            }
        }
        // Invariant : il reste au moins autant de crans que de pas, donc
        // une composante à faire avancer.
        let Some(c) = best else { break };
        let amount = if changing.len() as i64 >= remaining {
            gap(&cur, c)
        } else {
            let limit = (units - (remaining - 1)).min(gap(&cur, c)).max(1);
            (lag(c).round() as i64).clamp(1, limit)
        };
        cur[c] += amount * (end[c] - cur[c]).signum();
        code = mode.modify(code, c as u32, cur[c] as u32);
        codes.push(code);
    }
    Staircase {
        codes,
        exact_end: reach == to,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use HamMode::{Ham6, Ham8};

    const BASE: [u32; 3] = [0x000, 0xF00, 0x0F0];

    #[test]
    fn ham6_op_values_match_winuae_decoding() {
        // WinUAE decode_ham_pixel : 0x10 bleu, 0x20 rouge, 0x30 vert.
        assert_eq!(HamOp::Blue(5).value(Ham6), 0x15);
        assert_eq!(HamOp::Red(5).value(Ham6), 0x25);
        assert_eq!(HamOp::Green(5).value(Ham6), 0x35);
        assert_eq!(HamOp::Base(9).value(Ham6), 0x09);
        for v in 0..64u8 {
            assert_eq!(HamOp::from_value(v, Ham6).value(Ham6), v);
        }
        let ap = |op: HamOp, p| op.apply(Ham6, p, &BASE);
        assert_eq!(ap(HamOp::Red(0xA), Some(0x123)), Some(0xA23));
        assert_eq!(ap(HamOp::Green(0xA), Some(0x123)), Some(0x1A3));
        assert_eq!(ap(HamOp::Blue(0xA), Some(0x123)), Some(0x12A));
        assert_eq!(ap(HamOp::Blue(0xA), None), None);
    }

    #[test]
    fn ham8_op_values_match_winuae_decoding() {
        // WinUAE decode_ham_pixel_aga (HAM8) : contrôle = bits 1–0, donnée
        // = bits 7–2 ; modification des 6 bits forts, 2 bits faibles gardés.
        assert_eq!(HamOp::Base(63).value(Ham8), 0xFC);
        assert_eq!(HamOp::Blue(0x15).value(Ham8), 0x55);
        assert_eq!(HamOp::Red(0x15).value(Ham8), 0x56);
        assert_eq!(HamOp::Green(0x15).value(Ham8), 0x57);
        for v in 0..=255u8 {
            assert_eq!(HamOp::from_value(v, Ham8).value(Ham8), v);
        }
        let prev = Some(0x81_42_C3);
        let ap = |op: HamOp| op.apply(Ham8, prev, &[]);
        // Bleu : (0xC3 & 0x03) | (0x15 << 2) = 0x57.
        assert_eq!(ap(HamOp::Blue(0x15)), Some(0x81_42_57));
        assert_eq!(ap(HamOp::Red(0x3F)), Some(0xFD_42_C3));
        assert_eq!(ap(HamOp::Green(0)), Some(0x81_02_C3));
        // Valeur 0xFC (index 63) : registre de base.
        let base: Vec<u32> = (0..64).collect();
        assert_eq!(
            HamOp::from_value(0xFC, Ham8).apply(Ham8, None, &base),
            Some(63)
        );
    }

    #[test]
    fn encode_decode_roundtrip() {
        let row = [
            Some(0xF00),
            Some(0xF0A),
            Some(0xF5A),
            Some(0xF5A),
            None,
            Some(0x0F0),
            Some(0x8F0),
        ];
        let ops = encode_row(Ham6, &row, &BASE).unwrap();
        assert_eq!(
            ops,
            vec![
                Some(HamOp::Base(1)),
                Some(HamOp::Blue(0xA)),
                Some(HamOp::Green(5)),
                Some(HamOp::Blue(0xA)),
                None,
                Some(HamOp::Base(2)),
                Some(HamOp::Red(8)),
            ]
        );
        assert_eq!(decode_row(Ham6, &ops, &BASE).unwrap(), row.to_vec());
    }

    #[test]
    fn ham8_encode_keeps_low_bits_rule() {
        let base = [0x00_00_00, 0x81_42_C3];
        // Bleu C3 → 57 (bits faibles 11 gardés) : accessible ; vert 42 → 41
        // (bits faibles 10 → 01) : inaccessible par modification.
        let row = [Some(0x81_42_C3), Some(0x81_42_57), Some(0x81_41_57)];
        assert_eq!(encode_row(Ham8, &row, &base), Err(vec![2]));
        let row = [Some(0x81_42_C3), Some(0x81_42_57), Some(0xFD_42_57)];
        let ops = encode_row(Ham8, &row, &base).unwrap();
        assert_eq!(
            ops,
            vec![
                Some(HamOp::Base(1)),
                Some(HamOp::Blue(0x15)),
                Some(HamOp::Red(0x3F))
            ]
        );
        assert_eq!(decode_row(Ham8, &ops, &base).unwrap(), row.to_vec());
        // Approximation : la couleur accessible la plus proche (vert 0x41 →
        // 0x42 ou 0x3E… avec bits faibles 10) est encodable.
        let a = approximate_row(Ham8, &[Some(0x81_42_C3), Some(0x81_41_57)], &base);
        assert!(encode_row(Ham8, &a, &base).is_ok());
        assert_eq!(code_of(Ham8, rgba_of(Ham8, 0x12_34_56)), 0x12_34_56);
    }

    #[test]
    fn rejects_unreachable_pixels() {
        // Deux composantes changent ; « modifier » en début de ligne et après
        // un pixel transparent.
        let row = [Some(0x123), Some(0xF00), Some(0xA5A), None, Some(0xF01)];
        assert_eq!(encode_row(Ham6, &row, &BASE), Err(vec![0, 2, 4]));
        assert_eq!(
            decode_row(Ham6, &[None, Some(HamOp::Red(1))], &BASE),
            Err(1),
            "un pixel « modifier » après un transparent n'a pas de couleur connue"
        );
    }

    #[test]
    fn approximation_is_encodable_and_keeps_valid_rows() {
        let valid = [Some(0xF00), Some(0xF0A), None, Some(0x0F0)];
        assert_eq!(approximate_row(Ham6, &valid, &BASE), valid.to_vec());
        let row = [Some(0x123), Some(0x456), Some(0x789), None, Some(0xABC)];
        let a = approximate_row(Ham6, &row, &BASE);
        assert!(encode_row(Ham6, &a, &BASE).is_ok());
        assert_eq!(a[3], None);
        assert_eq!(code_of(Ham6, rgba_of(Ham6, 0xA5C)), 0xA5C);
    }

    /// Codes pseudo-aléatoires reproductibles (générateur congruentiel).
    fn sample_codes(mode: HamMode, n: usize) -> Vec<u32> {
        let mask = (1u64 << (3 * mode.component_bits())) - 1;
        let mut x: u64 = 0x2545_F491_4F6C_DD1D;
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                ((x >> 20) & mask) as u32
            })
            .collect()
    }

    #[test]
    fn staircase_steps_are_single_modify_pixels() {
        for mode in [Ham6, Ham8] {
            let codes = sample_codes(mode, 40);
            for pair in codes.chunks(2) {
                let (from, to) = (pair[0], pair[1]);
                let (min, max) = staircase_bounds(mode, from, to);
                assert!(min <= max && max <= 3 * 63 + 1);
                for n in [min, (min + max) / 2, max, max + 10] {
                    let s = staircase(mode, from, to, n);
                    assert_eq!(s.codes.len(), n.clamp(min, max));
                    assert_eq!(s.codes[0], from);
                    let last = *s.codes.last().unwrap();
                    if s.exact_end {
                        assert_eq!(last, to);
                    }
                    // La dernière couleur a les bits forts de l'arrivée.
                    for c in 0..3 {
                        let hi = |v: u32| mode.component(v, c) >> mode.kept_bits();
                        assert_eq!(hi(last), hi(to), "{mode:?} {from:X}→{to:X}");
                    }
                    for w in s.codes.windows(2) {
                        // Une seule composante change, et un pixel
                        // « modifier » suffit (aucun registre de base).
                        let changed = (0..3)
                            .filter(|&c| mode.component(w[0], c) != mode.component(w[1], c))
                            .count();
                        assert_eq!(changed, 1, "{mode:?} {:X}→{:X}", w[0], w[1]);
                        let op = op_for(mode, Some(w[0]), w[1], &[]);
                        assert!(
                            matches!(op, Some(o) if !matches!(o, HamOp::Base(_))),
                            "{mode:?} {:X}→{:X}",
                            w[0],
                            w[1]
                        );
                    }
                    // Peinte de gauche à droite derrière un registre de
                    // base égal au départ, la ligne est encodable.
                    let row: Vec<Option<u32>> = s.codes.iter().copied().map(Some).collect();
                    assert!(encode_row(mode, &row, &[from]).is_ok());
                }
            }
        }
    }

    #[test]
    fn staircase_is_monotonic_and_unit_steps_at_maximum() {
        let (from, to) = (0x0F2, 0xA05);
        let (min, max) = staircase_bounds(Ham6, from, to);
        assert_eq!((min, max), (4, 10 + 15 + 3 + 1));
        let s = staircase(Ham6, from, to, max);
        for c in 0..3 {
            let v: Vec<u32> = s.codes.iter().map(|&x| Ham6.component(x, c)).collect();
            assert!(
                v.windows(2).all(|w| w[0] <= w[1]) || v.windows(2).all(|w| w[0] >= w[1]),
                "composante {c} non monotone : {v:?}"
            );
        }
        // Nombre maximal : un seul cran par pas.
        for w in s.codes.windows(2) {
            let d: u32 = (0..3)
                .map(|c| Ham6.component(w[0], c).abs_diff(Ham6.component(w[1], c)))
                .sum();
            assert_eq!(d, 1);
        }
        // Nombre minimal : une composante par pas, directement à l'arrivée.
        let s = staircase(Ham6, from, to, min);
        assert_eq!(s.codes.len(), 4);
        assert_eq!(*s.codes.last().unwrap(), to);
    }

    /// Vecteurs de la figure « dégradé HAM6 en escalier » du manuel
    /// utilisateur (`docs/user-manual/figures/ham-escalier.tex`).
    #[test]
    fn staircase_reference_vectors_of_the_manual() {
        let hex = |s: &Staircase| -> Vec<u32> { s.codes.clone() };
        assert_eq!(staircase_bounds(Ham6, 0xF60, 0xC93), (4, 10));
        assert_eq!(
            hex(&staircase(Ham6, 0xF60, 0xC93, 10)),
            vec![
                0xF60, 0xF70, 0xE70, 0xE71, 0xE81, 0xD81, 0xD82, 0xD92, 0xC92, 0xC93
            ]
        );
        assert_eq!(
            hex(&staircase(Ham6, 0xF60, 0xC93, 6)),
            vec![0xF60, 0xF70, 0xE70, 0xE73, 0xE93, 0xC93]
        );
        assert_eq!(
            hex(&staircase(Ham6, 0xF60, 0xC93, 4)),
            vec![0xF60, 0xF90, 0xC90, 0xC93]
        );
    }

    #[test]
    fn staircase_ham8_keeps_low_bits_of_the_start() {
        let s = staircase(Ham8, 0x81_42_C3, 0x00_00_00, 1000);
        assert!(!s.exact_end);
        // Bits faibles du départ : 01, 10, 11.
        assert_eq!(*s.codes.last().unwrap(), 0x01_02_03);
        let s = staircase(Ham8, 0x01_02_03, 0xFD_02_03, 1000);
        assert!(s.exact_end);
        assert_eq!(s.codes.len(), 64);
        // Même couleur : une seule case.
        assert_eq!(staircase(Ham6, 0x123, 0x123, 5).codes, vec![0x123]);
        assert_eq!(staircase_bounds(Ham6, 0x123, 0x123), (1, 1));
    }
}
