//! Codage YJK du V9958 (MSX2+, SCREEN 12).
//!
//! Règles (référence `msx2plus-yjk`, voir `docs/hardware/verification.md`,
//! vérifiées dans openMSX) : par groupe de **4 pixels horizontaux**
//! (octets alignés sur 4 en mémoire), chaque octet porte la luminance
//! **Y du pixel** (bits 7–3, 5 bits) et 3 bits de chrominance commune :
//! octet 0 = bits 2–0 de K, octet 1 = bits 5–3 de K, octet 2 = bits 2–0
//! de J, octet 3 = bits 5–3 de J (J et K sur 6 bits signés, −32…31).
//! Couleur : R = Y + J, V = Y + K, **B = (5Y − 2J − K + 2) / 4** (division
//! entière tronquée), chaque composante bornée à 0…31. L'arrondi du bleu
//! diffère de la formule « traditionnelle » de la fiche du V9958
//! (sans `+ 2`) : c'est celui d'openMSX (`BitmapConverter.cc`,
//! `yjk2rgb`, confirmé sur turbo R d'après l'issue openMSX n° 1394) et
//! celui que mesure la ligne d'étalonnage de `sprite-verify msx2plus`.

/// Composantes 5 bits (R, V, B) d'un triplet (Y, J, K).
pub fn to_rgb5(y: i32, j: i32, k: i32) -> (u8, u8, u8) {
    let clip = |v: i32| v.clamp(0, 31) as u8;
    (clip(y + j), clip(y + k), clip((5 * y - 2 * j - k + 2) / 4))
}

/// Chrominance (J, K) commune et luminances d'un groupe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// J (−32…31).
    pub j: i32,
    /// K (−32…31).
    pub k: i32,
    /// Y de chaque pixel (0…31).
    pub y: Vec<u8>,
}

/// Résout exactement un groupe de couleurs 5 bits (1 à 4 pixels) : `None`
/// si aucune chrominance commune ne les reproduit toutes.
pub fn solve(colors: &[(u8, u8, u8)]) -> Option<Group> {
    let first = *colors.first()?;
    let try_jk = |j: i32, k: i32| -> Option<Group> {
        let mut ys = Vec::with_capacity(colors.len());
        for &c in colors {
            let y = (0..32).find(|&y| to_rgb5(y, j, k) == c)?;
            ys.push(y as u8);
        }
        Some(Group { j, k, y: ys })
    };
    // Candidats rapides : J = R − Y, K = V − Y pour le premier pixel.
    for y in 0..32 {
        let (j, k) = (i32::from(first.0) - y, i32::from(first.1) - y);
        if (-32..32).contains(&j)
            && (-32..32).contains(&k)
            && let Some(g) = try_jk(j, k)
        {
            return Some(g);
        }
    }
    // Composantes bornées (0 ou 31) : recherche exhaustive.
    (-32..32)
        .flat_map(|j| (-32..32).map(move |k| (j, k)))
        .find_map(|(j, k)| try_jk(j, k))
}

/// Meilleure approximation d'un groupe (somme des carrés des écarts en
/// niveaux 5 bits) : `(groupe, erreur)`.
pub fn best(colors: &[(u8, u8, u8)]) -> (Group, u32) {
    let dist = |a: (u8, u8, u8), b: (u8, u8, u8)| {
        let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2) as u32;
        d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)
    };
    let mut best = (
        Group {
            j: 0,
            k: 0,
            y: vec![0; colors.len()],
        },
        u32::MAX,
    );
    for j in -32..32 {
        for k in -32..32 {
            let mut err = 0;
            let mut ys = Vec::with_capacity(colors.len());
            for &c in colors {
                let (y, e) = (0..32)
                    .map(|y| (y as u8, dist(to_rgb5(y, j, k), c)))
                    .min_by_key(|&(_, e)| e)
                    .unwrap_or((0, u32::MAX));
                err += e;
                ys.push(y);
            }
            if err < best.1 {
                best = (Group { j, k, y: ys }, err);
                if err == 0 {
                    return best;
                }
            }
        }
    }
    best
}

/// Les 4 octets VRAM d'un groupe complet.
pub fn encode(g: &Group) -> [u8; 4] {
    let (k, j) = ((g.k & 63) as u8, (g.j & 63) as u8);
    let y = |i: usize| g.y.get(i).copied().unwrap_or(0) << 3;
    [
        y(0) | (k & 7),
        y(1) | (k >> 3),
        y(2) | (j & 7),
        y(3) | (j >> 3),
    ]
}

/// Décode les 4 octets VRAM d'un groupe en composantes 5 bits.
pub fn decode(b: [u8; 4]) -> [(u8, u8, u8); 4] {
    let sx = |v: u8| ((v << 2) as i8 >> 2) as i32; // 6 bits signés
    let k = sx((b[0] & 7) | (b[1] & 7) << 3);
    let j = sx((b[2] & 7) | (b[3] & 7) << 3);
    b.map(|v| to_rgb5(i32::from(v >> 3), j, k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_groups() {
        // Valeurs observées dans openMSX (structure) : Y 31, J −7, K +5.
        assert_eq!(to_rgb5(31, -7, 5), (24, 31, 31));
        assert_eq!(to_rgb5(16, 31, -32), (31, 0, 13));
        // Arrondi du bleu mesuré sur la ligne d'étalonnage d'openMSX : Y = 2,
        // J = K = 0 donne B = 3 (la formule sans `+ 2` donnerait 2).
        assert_eq!(to_rgb5(2, 0, 0), (2, 2, 3));
        let g = Group {
            j: -7,
            k: 5,
            y: vec![31, 20, 10, 0],
        };
        let b = encode(&g);
        assert_eq!(b, [31 << 3 | 5, 20 << 3, 10 << 3 | 1, 7]);
        assert_eq!(decode(b)[0], (24, 31, 31));
        let cols: Vec<_> = decode(b).to_vec();
        let s = solve(&cols).unwrap();
        assert_eq!(cols, decode(encode(&s)).to_vec());
        // Rouge vif et cyan vif ne partagent pas de chrominance.
        assert!(solve(&[(31, 0, 0), (0, 31, 31)]).is_none());
        let (_, err) = best(&[(31, 0, 0), (0, 31, 31)]);
        assert!(err > 0);
    }
}
