//! Apple //e — sprites logiciels en haute résolution (HGR, 6 couleurs).
//!
//! Règles (référence `apple2-hgr`, voir `docs/hardware/verification.md`) :
//!
//! - page 1 en **`$2000–$3FFF`**, 192 lignes de **40 octets** dans un ordre
//!   entrelacé : adresse de la ligne `y` = `$2000 + (y mod 8) × $400 +
//!   ((y / 8) mod 8) × $80 + (y / 64) × 40` ;
//! - chaque octet affiche **7 points** (bit 0 = point de gauche) ; le
//!   **bit 7** retarde ces 7 points d'un demi-point et change leur couleur ;
//! - sur un moniteur couleur, la couleur naît du signal NTSC : un point
//!   isolé en colonne paire (absolue) est **violet** (bit 7 = 0) ou **bleu**
//!   (bit 7 = 1), en colonne impaire **vert** ou **orange** ; deux points
//!   allumés voisins donnent du **blanc**, deux points éteints du **noir** ;
//! - l'éditeur décrit l'image en **140 points logiques** de 2 points de
//!   l'écran (colonnes `2x` et `2x + 1`) : noir `00`, blanc `11`, violet ou
//!   bleu = point pair seul, vert ou orange = point impair seul ;
//! - **contrainte** (`Constraint::AppleHgrGroups`) : les points colorés d'un
//!   même octet appartiennent au même groupe (violet/vert si bit 7 = 0,
//!   bleu/orange si bit 7 = 1) ; noir et blanc vont avec les deux ;
//! - 2 octets = 14 points de l'écran = **7 points logiques** : un décalage
//!   d'un seul octet (7 points, nombre impair) échangerait violet et vert ;
//!   la largeur et la position d'un sprite sont donc des multiples de
//!   7 points logiques ;
//! - couleurs affichées : palette NTSC de MAME (`apple2_palette`, « Apple II
//!   Video Display Theory »). L'affichage réel présente des **franges** aux
//!   transitions de couleur, que l'éditeur ne montre pas.
//!
//! Sources : *Apple IIe Technical Reference Manual* (Apple, 1985),
//! *Understanding the Apple IIe* (J. Sather, 1985), code de MAME 0.264
//! (`src/mame/apple/apple2video.cpp`, `hgr_update`, `artifact_color_lut`).

use crate::model::*;
use sprite_core::{Rgba8, Size, Transparency};

const fn c(code: u32, name: &'static str, r: u8, g: u8, b: u8) -> PaletteColor {
    PaletteColor {
        code,
        name,
        rgb: Rgba8::rgb(r, g, b),
    }
}

/// Palette physique de la haute résolution : 6 couleurs (valeurs RVB de
/// MAME : noir, violet « Purple », vert « Light Green », bleu « Medium
/// Blue », orange, blanc).
pub const PALETTE: &[PaletteColor] = &[
    c(0, "noir", 0x00, 0x00, 0x00),
    c(1, "violet", 0xE6, 0x28, 0xFF),
    c(2, "vert", 0x19, 0xD7, 0x00),
    c(3, "bleu", 0x19, 0x90, 0xFF),
    c(4, "orange", 0xE6, 0x6F, 0x00),
    c(5, "blanc", 0xFF, 0xFF, 0xFF),
];

/// Codes des 6 couleurs (index = code).
const HGR_CODES: [u32; 6] = [0, 1, 2, 3, 4, 5];

/// Groupe et point allumé d'une couleur HGR : `None` pour le noir et le
/// blanc (compatibles avec les deux groupes), sinon `(bit 7, point
/// impair)` : violet `(false, false)`, vert `(false, true)`, bleu
/// `(true, false)`, orange `(true, true)`.
pub fn hgr_group(code: u32) -> Option<(bool, bool)> {
    match code {
        1 => Some((false, false)),
        2 => Some((false, true)),
        3 => Some((true, false)),
        4 => Some((true, true)),
        _ => None,
    }
}

/// Octet (relatif au début de la ligne du sprite) qui porte le point allumé
/// d'une couleur au point logique `x` : point de l'écran `2x` (pair) ou
/// `2x + 1` (impair), divisé par 7.
pub fn hgr_byte_of(x: u32, odd: bool) -> u32 {
    (2 * x + u32::from(odd)) / 7
}

/// Adresse de la ligne `y` (0–191) de la page 1.
pub fn hgr_line_address(y: u32) -> u32 {
    0x2000 + (y % 8) * 0x400 + (y / 8 % 8) * 0x80 + (y / 64) * 40
}

/// Modes de l'Apple //e.
pub const MODES: &[ModeProfile] = &[ModeProfile {
    id: "sw-hgr",
    name: "Logiciel, haute résolution (140×192 points logiques, 6 couleurs)",
    kind: SpriteKind::Software,
    screen: Some(Size::new(140, 192)),
    pixel_aspect: PixelAspect::WIDE,
    color: ColorModel::Indexed {
        physical: PhysicalPalette::Fixed(PALETTE),
        max_entries: 6,
        rule: PaletteRule::Fixed(&HGR_CODES),
    },
    transparency: Transparency::Mask,
    size_rule: SizeRule::Aligned {
        width_multiple: 7,
        max: Size::new(140, 192),
    },
    default_size: Size::new(14, 16),
    grid: Size::new(7, 8),
    constraints: &[Constraint::AppleHgrGroups],
    limits: None,
    default_palette: &HGR_CODES,
    support: SupportLevel::NativeExport,
    notes: "Point logique = 2 points de l'écran ; noir, blanc, violet/vert (bit 7 = 0) ou bleu/orange \
            (bit 7 = 1) ; un seul groupe de couleurs par octet de 7 points ; largeur et position par \
            multiples de 7 points logiques (2 octets). Franges de couleur du NTSC non montrées. Ratio \
            approché.",
    references: &["apple2-hgr"],
}];

/// Palette NTSC de MAME 0.264 (`apple2_palette`, « Apple II Video Display
/// Theory ») : index 0–15 produits par [`ntsc_render_row`].
pub const NTSC_PALETTE: [Rgba8; 16] = [
    Rgba8::rgb(0x00, 0x00, 0x00),
    Rgba8::rgb(0xa7, 0x0b, 0x40),
    Rgba8::rgb(0x40, 0x1c, 0xf7),
    Rgba8::rgb(0xe6, 0x28, 0xff),
    Rgba8::rgb(0x00, 0x74, 0x40),
    Rgba8::rgb(0x80, 0x80, 0x80),
    Rgba8::rgb(0x19, 0x90, 0xff),
    Rgba8::rgb(0xbf, 0x9c, 0xff),
    Rgba8::rgb(0x40, 0x63, 0x00),
    Rgba8::rgb(0xe6, 0x6f, 0x00),
    Rgba8::rgb(0x80, 0x80, 0x80),
    Rgba8::rgb(0xff, 0x8b, 0xbf),
    Rgba8::rgb(0x19, 0xd7, 0x00),
    Rgba8::rgb(0xbf, 0xe3, 0x08),
    Rgba8::rgb(0x58, 0xf4, 0xbf),
    Rgba8::rgb(0xff, 0xff, 0xff),
];

/// `artifact_color_lut[0]` de MAME 0.264 (« Pixel-run, B&W bias », réglage
/// par défaut du moniteur couleur) : couleur d'un point selon la fenêtre de
/// 7 bits qui l'entoure, dupliquée dans les deux quartets.
const NTSC_LUT: [u8; 128] = [
    0x00, 0x00, 0x00, 0x00, 0x88, 0x00, 0x00, 0x00, 0x11, 0x11, 0x55, 0x11, 0x99, 0x99, 0xdd, 0xff,
    0x22, 0x22, 0x66, 0x66, 0xaa, 0xaa, 0xee, 0xee, 0x33, 0x33, 0x33, 0x33, 0xbb, 0xbb, 0xff, 0xff,
    0x00, 0x00, 0x44, 0x44, 0xcc, 0xcc, 0xcc, 0xcc, 0x55, 0x55, 0x55, 0x55, 0x99, 0x99, 0xdd, 0xff,
    0x00, 0x22, 0x66, 0x66, 0xee, 0xaa, 0xee, 0xee, 0x77, 0x77, 0x77, 0x77, 0xff, 0xff, 0xff, 0xff,
    0x00, 0x00, 0x00, 0x00, 0x88, 0x88, 0x88, 0x88, 0x11, 0x11, 0x55, 0x11, 0x99, 0x99, 0xdd, 0xff,
    0x00, 0x22, 0x66, 0x66, 0xaa, 0xaa, 0xaa, 0xaa, 0x33, 0x33, 0x33, 0x33, 0xbb, 0xbb, 0xff, 0xff,
    0x00, 0x00, 0x44, 0x44, 0xcc, 0xcc, 0xcc, 0xcc, 0x11, 0x11, 0x55, 0x55, 0x99, 0x99, 0xdd, 0xdd,
    0x00, 0x22, 0x66, 0x66, 0xee, 0xaa, 0xee, 0xee, 0xff, 0xff, 0xff, 0x77, 0xff, 0xff, 0xff, 0xff,
];

/// `double_7_bits` de MAME : le bit `k` de `i` devient les bits `2k` et
/// `2k + 1` (un point de l'écran = 2 colonnes du rendu).
fn double7(i: u8) -> u32 {
    (0..7).fold(0, |a, k| a | (u32::from(i >> k & 1) * (3 << (2 * k))))
}

/// `rotl4b` de MAME : rotation à gauche sur 4 bits (bits 4–6 = copie des
/// bits 0–2).
fn rotl4b(n: u32, count: u32) -> u32 {
    (n >> (count.wrapping_neg() & 3)) & 0x0f
}

/// Rendu NTSC d'une suite d'octets haute résolution (une ligne, ou une
/// partie de ligne commençant à une colonne d'octet **paire**) en
/// `14 × octets` colonnes, index de [`NTSC_PALETTE`]. Copie de MAME 0.264
/// (`hgr_update` : doublement des 7 bits, décalage d'un bit et report du
/// dernier bit de l'octet précédent si le bit 7 est levé ; puis
/// `render_line_artifact_color` : fenêtre de 7 bits, `artifact_color_lut[0]`,
/// rotation selon la colonne). Les octets hors de la suite comptent comme
/// noirs.
pub fn ntsc_render_row(bytes: &[u8]) -> Vec<u8> {
    let n = bytes.len();
    let mut words = vec![0u32; n];
    let mut last = 0;
    for (col, &b) in bytes.iter().enumerate() {
        let mut word = double7(b & 0x7f);
        if b & 0x80 != 0 {
            word = (word * 2 + last) & 0x3fff;
        }
        words[col] = word;
        last = word >> 13;
    }
    let mut out = vec![0u8; 14 * n];
    let mut w = words.first().map_or(0, |&x| x << 3);
    for col in 0..n {
        if col + 1 < n {
            w += words[col + 1] << 17;
        }
        for b in 0..14 {
            let x = col * 14 + b;
            out[x] = rotl4b(u32::from(NTSC_LUT[(w & 0x7f) as usize]), x as u32) as u8;
            w >>= 1;
        }
    }
    out
}

/// Octets haute résolution d'une ligne de points logiques (`None` =
/// transparent, rendu noir), pour l'aperçu : points de l'écran tirés des
/// couleurs, bit 7 = 1 pour un octet bleu/orange, 0 sinon. La largeur est
/// complétée au multiple de 7 points logiques par du noir. Un octet qui
/// mêle les deux groupes (non conforme) prend le groupe du dernier point.
pub fn hgr_row_bytes(colours: &[Option<u32>]) -> Vec<u8> {
    let width = colours.len().div_ceil(7) * 7;
    let mut out = vec![0u8; 2 * width / 7];
    for d in 0..2 * width {
        let (b, bit) = (d / 7, d % 7);
        let Some(code) = colours.get(d / 2).copied().flatten() else {
            continue;
        };
        let lit = match (code, hgr_group(code)) {
            (5, _) => true,
            (_, Some((g, odd))) if odd == (d % 2 == 1) => {
                if g {
                    out[b] |= 0x80;
                } else {
                    out[b] &= 0x7F;
                }
                true
            }
            _ => false,
        };
        if lit {
            out[b] |= 1 << bit;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hgr_geometry() {
        // Adresses classiques : ligne 1 = $2400, ligne 8 = $2080, ligne 64 =
        // $2028, ligne 191 = $3FD0.
        assert_eq!(hgr_line_address(1), 0x2400);
        assert_eq!(hgr_line_address(8), 0x2080);
        assert_eq!(hgr_line_address(64), 0x2028);
        assert_eq!(hgr_line_address(191), 0x3FD0);
        // Point logique 3 : point pair 6 dans l'octet 0, point impair 7 dans
        // l'octet 1.
        assert_eq!(hgr_byte_of(3, false), 0);
        assert_eq!(hgr_byte_of(3, true), 1);
        assert_eq!(hgr_group(4), Some((true, true)));
        assert_eq!(hgr_group(5), None);
    }

    #[test]
    fn ntsc_rendering_of_solid_runs() {
        // Octets $2A/$55 alternés (points impairs, bit 7 = 0) : vert (12)
        // hors des bords.
        let row: Vec<u8> = (0..40)
            .map(|i| if i % 2 == 0 { 0x2A } else { 0x55 })
            .collect();
        assert!(ntsc_render_row(&row)[20..540].iter().all(|&i| i == 12));
        // Points logiques : séries de 4 de chaque couleur ; l'intérieur des
        // séries a la couleur de la palette de l'éditeur.
        for runs in [[1u32, 2, 5, 0], [3, 4, 5, 0]] {
            let colours: Vec<Option<u32>> = (0..140).map(|x| Some(runs[(x / 4) % 4])).collect();
            let cols = ntsc_render_row(&hgr_row_bytes(&colours));
            assert_eq!(cols.len(), 560);
            for x in (4..136).filter(|x| x % 4 == 1 || x % 4 == 2) {
                let want = PALETTE[runs[(x / 4) % 4] as usize].rgb;
                for k in 0..4 {
                    assert_eq!(NTSC_PALETTE[cols[4 * x + k] as usize], want, "{runs:?} {x}");
                }
            }
        }
        assert_eq!(double7(0b101), 0b110011);
    }
}
