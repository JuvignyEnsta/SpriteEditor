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
//!
//! **SCREEN 10/11** (R#25 : YJK et YAE, référence `msx2plus-yae`) : le
//! bit 3 de chaque octet devient l'attribut A. A = 1 : pixel de la palette
//! (16 couleurs parmi 512), index = bits 7–4 ; A = 0 : pixel YJK dont la
//! luminance est réduite à 4 bits (bits 7–4), soit **Y pair** sur 5 bits.
//! Les bits 2–0 portent toujours la chrominance du groupe, quel que soit A
//! ([`Luma::Even`], [`yae_byte`]).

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

/// Luminances permises : toutes (SCREEN 12) ou paires seulement
/// (SCREEN 10/11, le bit 3 servant d'attribut A).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Luma {
    /// Y = 0…31 (SCREEN 12).
    Full,
    /// Y = 0, 2, …, 30 (SCREEN 10/11).
    Even,
}

impl Luma {
    /// Valeurs de Y permises.
    fn values(self) -> impl Iterator<Item = i32> + Clone {
        (0..32).step_by(match self {
            Luma::Full => 1,
            Luma::Even => 2,
        })
    }
}

/// Résout exactement un groupe de couleurs 5 bits (1 à 4 pixels) : `None`
/// si aucune chrominance commune ne les reproduit toutes.
pub fn solve(colors: &[(u8, u8, u8)]) -> Option<Group> {
    solve_luma(colors, Luma::Full)
}

/// Comme [`solve`], avec les luminances permises par `luma`.
pub fn solve_luma(colors: &[(u8, u8, u8)], luma: Luma) -> Option<Group> {
    let first = *colors.first()?;
    let try_jk = |j: i32, k: i32| -> Option<Group> {
        let mut ys = Vec::with_capacity(colors.len());
        for &c in colors {
            let y = luma.values().find(|&y| to_rgb5(y, j, k) == c)?;
            ys.push(y as u8);
        }
        Some(Group { j, k, y: ys })
    };
    // Candidats rapides : J = R − Y, K = V − Y pour le premier pixel.
    for y in luma.values() {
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
    best_luma(colors, Luma::Full)
}

/// Comme [`best`], avec les luminances permises par `luma`.
pub fn best_luma(colors: &[(u8, u8, u8)], luma: Luma) -> (Group, u32) {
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
                let (y, e) = luma
                    .values()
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

/// Octet VRAM d'un pixel en SCREEN 10/11, en position `i` (0–3) d'un
/// groupe de chrominance `(j, k)` : pixel de palette (`Palette(index)`,
/// A = 1) ou pixel YJK (`Yjk(y)`, Y pair, A = 0).
pub fn yae_byte(px: YaePixel, i: usize, j: i32, k: i32) -> u8 {
    let (k6, j6) = ((k & 63) as u8, (j & 63) as u8);
    let chroma = [k6 & 7, k6 >> 3, j6 & 7, j6 >> 3][i & 3];
    match px {
        YaePixel::Palette(index) => (index & 15) << 4 | 0x08 | chroma,
        YaePixel::Yjk(y) => (y & 0x1E) << 3 | chroma,
    }
}

/// Pixel de SCREEN 10/11.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YaePixel {
    /// Entrée de la palette (0–15).
    Palette(u8),
    /// Luminance YJK (paire, 0–30).
    Yjk(u8),
}

/// Décode les 4 octets VRAM d'un groupe de SCREEN 10/11 : pixel de palette
/// (index) ou composantes 5 bits YJK.
pub fn decode_yae(b: [u8; 4]) -> [Result<(u8, u8, u8), u8>; 4] {
    let sx = |v: u8| ((v << 2) as i8 >> 2) as i32;
    let k = sx((b[0] & 7) | (b[1] & 7) << 3);
    let j = sx((b[2] & 7) | (b[3] & 7) << 3);
    b.map(|v| {
        if v & 0x08 != 0 {
            Err(v >> 4)
        } else {
            Ok(to_rgb5(i32::from(v >> 3), j, k))
        }
    })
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

    #[test]
    fn yae_even_luma_and_attribute() {
        // Y impair sans écrêtage : (9, 9, 11) exige Y = 9 (Y pair donne un
        // bleu de 9 ou 13) ; exprimable en SCREEN 12, pas en SCREEN 10/11.
        let odd = to_rgb5(9, 0, 0);
        assert!(solve(&[odd]).is_some());
        assert!(solve_luma(&[odd], Luma::Even).is_none());
        let even = to_rgb5(20, -7, 5);
        let g = solve_luma(&[even], Luma::Even).unwrap();
        assert_eq!(g.y[0] % 2, 0);
        // Octets : palette 9 en position 0, YJK Y = 20 en position 3.
        let (j, k) = (-7, 5);
        let b0 = yae_byte(YaePixel::Palette(9), 0, j, k);
        let b3 = yae_byte(YaePixel::Yjk(20), 3, j, k);
        assert_eq!(b0, 0x90 | 0x08 | 5);
        assert_eq!(b3, 20 << 3 | 7);
        let b1 = yae_byte(YaePixel::Yjk(0), 1, j, k);
        let b2 = yae_byte(YaePixel::Palette(15), 2, j, k);
        let d = decode_yae([b0, b1, b2, b3]);
        assert_eq!(d[0], Err(9));
        assert_eq!(d[2], Err(15));
        assert_eq!(d[3], Ok(to_rgb5(20, j, k)));
        assert_eq!(d[1], Ok(to_rgb5(0, j, k)));
    }
}
