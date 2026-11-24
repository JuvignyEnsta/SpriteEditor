//! Hold-And-Modify (HAM) de l'Amiga : règle, codage, décodage, approximation.
//!
//! Règles (référence `amiga-ham-ehb`, voir `docs/hardware/verification.md`,
//! vérifiées dans FS-UAE) pour **HAM6** (OCS/ECS, 6 bitplans en basse
//! résolution, `BPLCON0` bit 11 `HOMOD`) : la valeur de 6 bits d'un pixel se
//! lit `cc nnnn`, `cc` = bits des plans 6 et 5 (bits 5 et 4 de la valeur) :
//!
//! | `cc` | effet |
//! |---|---|
//! | `00` | couleur du registre `COLOR00…15` d'index `nnnn` |
//! | `01` | couleur du pixel de gauche, **bleu** remplacé par `nnnn` |
//! | `10` | couleur du pixel de gauche, **rouge** remplacé par `nnnn` |
//! | `11` | couleur du pixel de gauche, **vert** remplacé par `nnnn` |
//!
//! Au début de la fenêtre d'affichage, la couleur « de gauche » est
//! `COLOR00` (WinUAE, `drawing.cpp`, `decode_ham_pixel` et
//! `setlasthamcolor`).
//!
//! **Sprite logiciel** : le pixel à gauche d'un sprite appartient au décor,
//! que la routine d'affichage ne connaît pas. L'éditeur exige donc que le
//! premier pixel opaque de chaque ligne, et le premier qui suit un pixel
//! transparent, soit une **couleur de base** (registre) : la couleur de
//! chaque pixel du sprite est alors exacte quel que soit le décor. Les
//! pixels suivants sont soit une couleur de base, soit la couleur du pixel
//! précédent avec au plus une composante différente.
//!
//! Limite inhérente au matériel, documentée et non vérifiable par
//! l'éditeur : un pixel du **décor** situé juste à droite d'un segment opaque
//! du sprite, s'il est lui-même de type « modifier », change de couleur (il
//! hérite des deux autres composantes du dernier pixel du sprite). Un décor
//! dessiné en couleurs de base n'est pas affecté.
//!
//! Les couleurs manipulées ici sont des **codes 12 bits** `$RGB` (registres
//! OCS/ECS).

use sprite_core::Rgba8;

/// Variante Hold-And-Modify.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HamMode {
    /// HAM6 de l'OCS/ECS : 6 bitplans, 16 registres de base, composantes de
    /// 4 bits (4096 couleurs).
    Ham6,
}

impl HamMode {
    /// Nombre de registres de base (`COLOR00…15` en HAM6).
    pub fn base_entries(self) -> usize {
        match self {
            HamMode::Ham6 => 16,
        }
    }

    /// Nombre de bitplans.
    pub fn planes(self) -> u32 {
        match self {
            HamMode::Ham6 => 6,
        }
    }

    /// Libellé court.
    pub fn label(self) -> &'static str {
        match self {
            HamMode::Ham6 => "HAM6",
        }
    }
}

/// Opération HAM d'un pixel opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HamOp {
    /// Registre de base (index 0–15).
    Base(u8),
    /// Bleu remplacé (niveau 0–15).
    Blue(u8),
    /// Rouge remplacé.
    Red(u8),
    /// Vert remplacé.
    Green(u8),
}

impl HamOp {
    /// Valeur de pixel HAM6 sur 6 bits (`cc nnnn`).
    pub fn value(self) -> u8 {
        match self {
            HamOp::Base(n) => n & 15,
            HamOp::Blue(v) => 0x10 | (v & 15),
            HamOp::Red(v) => 0x20 | (v & 15),
            HamOp::Green(v) => 0x30 | (v & 15),
        }
    }

    /// Opération correspondant à une valeur de 6 bits.
    pub fn from_value(v: u8) -> Self {
        let n = v & 15;
        match v >> 4 & 3 {
            0 => HamOp::Base(n),
            1 => HamOp::Blue(n),
            2 => HamOp::Red(n),
            _ => HamOp::Green(n),
        }
    }

    /// Couleur produite à partir de la couleur de gauche `prev` (`None` si
    /// inconnue : seul un registre de base donne alors une couleur).
    pub fn apply(self, prev: Option<u16>, base: &[u16]) -> Option<u16> {
        match self {
            HamOp::Base(n) => base.get(n as usize).copied(),
            HamOp::Blue(v) => prev.map(|p| p & 0xFF0 | u16::from(v)),
            HamOp::Red(v) => prev.map(|p| p & 0x0FF | u16::from(v) << 8),
            HamOp::Green(v) => prev.map(|p| p & 0xF0F | u16::from(v) << 4),
        }
    }
}

/// Code 12 bits `$RGB` d'une couleur (composantes arrondies à 4 bits).
pub fn code_of(c: Rgba8) -> u16 {
    let q = |v: u8| crate::model::reduce_level(v, 4) as u16;
    q(c.r) << 8 | q(c.g) << 4 | q(c.b)
}

/// Couleur d'affichage d'un code 12 bits.
pub fn rgba_of(code: u16) -> Rgba8 {
    let e = |v: u16| crate::model::expand_level(u32::from(v & 15), 4);
    Rgba8::rgb(e(code >> 8), e(code >> 4), e(code))
}

/// Opération qui produit `target` après `prev`, sans perte : registre de
/// base d'abord (premier index égal), sinon une seule composante modifiée
/// (si `target == prev`, le bleu est « remplacé » par lui-même). `None` si
/// la couleur est inaccessible.
pub fn op_for(prev: Option<u16>, target: u16, base: &[u16]) -> Option<HamOp> {
    if let Some(i) = base.iter().position(|&b| b == target) {
        return Some(HamOp::Base(i as u8));
    }
    let p = prev?;
    let diff = p ^ target;
    let (r, g, b) = (target >> 8 & 15, target >> 4 & 15, target & 15);
    match (diff & 0xF00 != 0, diff & 0x0F0 != 0, diff & 0x00F != 0) {
        (false, false, _) => Some(HamOp::Blue(b as u8)),
        (true, false, false) => Some(HamOp::Red(r as u8)),
        (false, true, false) => Some(HamOp::Green(g as u8)),
        _ => None,
    }
}

/// Code une ligne de sprite (`None` = pixel transparent, dont le voisin de
/// droite repart d'une couleur inconnue).
///
/// # Erreurs
/// Abscisses des pixels inaccessibles (couleur ni de base ni à une seule
/// composante de la précédente, ou pixel « modifier » après un pixel
/// transparent ou en début de ligne).
pub fn encode_row(row: &[Option<u16>], base: &[u16]) -> Result<Vec<Option<HamOp>>, Vec<usize>> {
    let mut out = Vec::with_capacity(row.len());
    let mut bad = Vec::new();
    let mut prev = None;
    for (x, px) in row.iter().enumerate() {
        match px {
            None => {
                out.push(None);
                prev = None;
            }
            Some(c) => match op_for(prev, *c, base) {
                Some(op) => {
                    out.push(Some(op));
                    prev = Some(*c);
                }
                None => {
                    bad.push(x);
                    out.push(None);
                    // La suite de la ligne est jugée par rapport à la couleur
                    // voulue : une seule erreur par pixel fautif.
                    prev = Some(*c);
                }
            },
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
pub fn decode_row(ops: &[Option<HamOp>], base: &[u16]) -> Result<Vec<Option<u16>>, usize> {
    let mut prev = None;
    ops.iter()
        .enumerate()
        .map(|(x, op)| match op {
            None => {
                prev = None;
                Ok(None)
            }
            Some(op) => {
                let c = op.apply(prev, base).ok_or(x)?;
                prev = Some(c);
                Ok(Some(c))
            }
        })
        .collect()
}

/// Distance entre deux codes 12 bits : celle du reste de l'éditeur
/// (`Rgba8::distance2`, pondération « redmean ») sur les couleurs affichées.
fn distance(a: u16, b: u16) -> u32 {
    rgba_of(a).distance2(rgba_of(b))
}

/// Approximation gloutonne d'une ligne : chaque pixel opaque reçoit, parmi
/// les couleurs accessibles (registres de base, et la couleur obtenue du
/// pixel précédent en remplaçant une composante par celle de la cible), la
/// plus proche de la couleur voulue. Résultat toujours accepté par
/// [`encode_row`] ; les pixels déjà accessibles ne changent pas.
pub fn approximate_row(row: &[Option<u16>], base: &[u16]) -> Vec<Option<u16>> {
    let mut prev: Option<u16> = None;
    row.iter()
        .map(|px| {
            let Some(t) = *px else {
                prev = None;
                return None;
            };
            let mut cands: Vec<u16> = base.to_vec();
            if let Some(p) = prev {
                cands.push(p & 0x0FF | t & 0xF00);
                cands.push(p & 0xF0F | t & 0x0F0);
                cands.push(p & 0xFF0 | t & 0x00F);
            }
            // Sans couleur de base ni voisin connu, rien n'est accessible :
            // le pixel garde sa couleur (le validateur le signalera).
            let best = cands
                .iter()
                .copied()
                .min_by_key(|&c| distance(c, t))
                .unwrap_or(t);
            prev = Some(best);
            Some(best)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: [u16; 3] = [0x000, 0xF00, 0x0F0];

    #[test]
    fn op_values_match_winuae_decoding() {
        // WinUAE decode_ham_pixel : 0x10 bleu, 0x20 rouge, 0x30 vert.
        assert_eq!(HamOp::Blue(5).value(), 0x15);
        assert_eq!(HamOp::Red(5).value(), 0x25);
        assert_eq!(HamOp::Green(5).value(), 0x35);
        assert_eq!(HamOp::Base(9).value(), 0x09);
        for v in 0..64u8 {
            assert_eq!(HamOp::from_value(v).value(), v);
        }
        assert_eq!(HamOp::Red(0xA).apply(Some(0x123), &BASE), Some(0xA23));
        assert_eq!(HamOp::Green(0xA).apply(Some(0x123), &BASE), Some(0x1A3));
        assert_eq!(HamOp::Blue(0xA).apply(Some(0x123), &BASE), Some(0x12A));
        assert_eq!(HamOp::Blue(0xA).apply(None, &BASE), None);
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
        let ops = encode_row(&row, &BASE).unwrap();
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
        assert_eq!(decode_row(&ops, &BASE).unwrap(), row.to_vec());
    }

    #[test]
    fn rejects_unreachable_pixels() {
        // Deux composantes changent ; « modifier » en début de ligne et après
        // un pixel transparent.
        let row = [Some(0x123), Some(0xF00), Some(0xA5A), None, Some(0xF01)];
        assert_eq!(encode_row(&row, &BASE), Err(vec![0, 2, 4]));
        assert_eq!(
            decode_row(&[None, Some(HamOp::Red(1))], &BASE),
            Err(1),
            "un pixel « modifier » après un transparent n'a pas de couleur connue"
        );
    }

    #[test]
    fn approximation_is_encodable_and_keeps_valid_rows() {
        let valid = [Some(0xF00), Some(0xF0A), None, Some(0x0F0)];
        assert_eq!(approximate_row(&valid, &BASE), valid.to_vec());
        let row = [Some(0x123), Some(0x456), Some(0x789), None, Some(0xABC)];
        let a = approximate_row(&row, &BASE);
        assert!(encode_row(&a, &BASE).is_ok());
        assert_eq!(a[3], None);
        assert_eq!(code_of(rgba_of(0xA5C)), 0xA5C);
    }
}
