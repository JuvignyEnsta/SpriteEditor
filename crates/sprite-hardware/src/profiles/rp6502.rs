//! Picocomputer 6502 (RP6502) — sprites matériels du VGA (modes 4 et 5).
//!
//! Règles (référence `[rp6502-vga]` de `docs/hardware/verification.md`,
//! d'après la documentation officielle <https://picocomputer.github.io/vga.html>
//! et le code du micrologiciel v0.44, `src/core/vga/mode/mode4.c`,
//! `mode5.c`, `src/core/term/color.c`) :
//!
//! - couleur 16 bits : rouge bits 0–4, **alpha bit 5** (1 = opaque), vert
//!   bits 6–10, bleu bits 11–15 (RGB555) ; dans l'éditeur, une couleur est
//!   codée `r << 10 | g << 5 | b` (convention de [`PhysicalPalette::Rgb`])
//!   et l'alpha vient de la transparence du mode ;
//! - **mode 5** (sprites indexés) : 1, 2, 4 ou 8 bits par pixel, pixel de
//!   gauche dans les bits de poids fort, chaque ligne alignée sur un
//!   octet ; une palette de `2^bpp` couleurs 16 bits **par sprite** ; tous
//!   les sprites d'un tableau ont la même taille, carrée, de 8 à 256 (512
//!   en 1 et 2 bits par pixel) ; en mode « personnalisé », chaque sprite a
//!   sa largeur et sa hauteur (4 à 64 par pas de 4) et sa profondeur ;
//! - **mode 4** (sprites 16 bits) : une couleur 16 bits par pixel, l'alpha
//!   de chaque pixel servant de masque ; images carrées de 1 à 128 ;
//! - transparence : seule compte l'alpha de la couleur. Aucun index n'est
//!   transparent par principe ; **convention de l'éditeur** en mode 5 :
//!   l'entrée 0 est exportée sans alpha (transparente), les autres avec,
//!   comme les palettes intégrées du micrologiciel (entrée 0, noir, sans
//!   alpha) ;
//! - aucun nombre fixe de sprites : la limite est un budget de cycles par
//!   ligne, que seul le matériel applique (l'émulateur affiche tout). La
//!   documentation (`port.html`, *Sprite Limits*) le chiffre pour le
//!   RP6502-FPGA seulement (1 600 horloges par ligne de signal, coûts par
//!   sprite candidat, affiché, pixel et défaut de cache de palette) ; il
//!   n'est pas modélisé.
//!
//! ## Méta-sprites (modes `hw-composite-1/2/4/8bpp`)
//!
//! ADR-060 ; règles dans `crate::compose` (`CompositionRule::Tiles`,
//! `TileTarget::Rp6502`). Le mode 5 personnalisé limite un sprite à 64×64 ;
//! un objet de 4×4 à 256×256 pixels (pas de 4) est découpé en tuiles de
//! 64×64 au plus (dernière colonne et dernière ligne réduites au reste),
//! chacune étant une entrée `mode5_csprite_t` du tableau (largeur, hauteur,
//! profondeur propres), toutes avec la palette du sprite. Le mode 5
//! standard n'est pas concerné (sprites jusqu'à 256 ou 512 pixels, taille
//! commune au tableau), ni le mode 4 (carrés de 1 à 128).

use crate::model::*;
use sprite_core::{Size, Transparency};
use sprite_i18n::ts;

/// Palette physique : RGB555 (32 768 couleurs).
const RGB555: PhysicalPalette = PhysicalPalette::Rgb {
    r_bits: 5,
    g_bits: 5,
    b_bits: 5,
};

/// Code éditeur (`r << 10 | g << 5 | b`) d'une couleur 8 bits, réduite
/// comme `SCANVIDEO_PIXEL_FROM_RGB8` (troncature à 5 bits).
const fn rgb8(r: u32, g: u32, b: u32) -> u32 {
    (r >> 3) << 10 | (g >> 3) << 5 | (b >> 3)
}

/// Les 16 couleurs ANSI de `color_256` (micrologiciel v0.44).
const ANSI16: [(u32, u32, u32); 16] = [
    (0, 0, 0),
    (205, 0, 0),
    (0, 205, 0),
    (205, 205, 0),
    (0, 0, 238),
    (205, 0, 205),
    (0, 205, 205),
    (229, 229, 229),
    (127, 127, 127),
    (255, 0, 0),
    (0, 255, 0),
    (255, 255, 0),
    (92, 92, 255),
    (255, 0, 255),
    (0, 255, 255),
    (255, 255, 255),
];

/// Niveaux du cube 6 × 6 × 6.
const CUBE: [u32; 6] = [0, 95, 135, 175, 215, 255];

/// Palette intégrée ANSI de 256 couleurs (entrées 0–15 ANSI, 16–231 cube,
/// 232–255 gris de 8 à 238 par pas de 10), en codes éditeur.
const fn ansi256() -> [u32; 256] {
    let mut out = [0u32; 256];
    let mut i = 0;
    while i < 16 {
        let (r, g, b) = ANSI16[i];
        out[i] = rgb8(r, g, b);
        i += 1;
    }
    while i < 232 {
        let k = i - 16;
        out[i] = rgb8(CUBE[k / 36], CUBE[k / 6 % 6], CUBE[k % 6]);
        i += 1;
    }
    while i < 256 {
        let v = 8 + 10 * (i as u32 - 232);
        out[i] = rgb8(v, v, v);
        i += 1;
    }
    out
}

/// Palette intégrée de 256 couleurs, en codes éditeur.
pub static ANSI256: [u32; 256] = ansi256();
/// Palette intégrée 1 bit : noir (transparent) et blanc ANSI (229).
static COLOR2: [u32; 2] = [rgb8(0, 0, 0), rgb8(229, 229, 229)];

/// Tailles carrées du mode 5 en 1 et 2 bits par pixel.
const SQUARES_512: &[Size] = &[
    Size::new(8, 8),
    Size::new(16, 16),
    Size::new(32, 32),
    Size::new(64, 64),
    Size::new(128, 128),
    Size::new(256, 256),
    Size::new(512, 512),
];
/// Tailles carrées du mode 5 en 4 et 8 bits par pixel (512 refusé).
const SQUARES_256: &[Size] = &[
    Size::new(8, 8),
    Size::new(16, 16),
    Size::new(32, 32),
    Size::new(64, 64),
    Size::new(128, 128),
    Size::new(256, 256),
];
/// Tailles du mode 4 : `1 << log_size`, log_size 0 à 7.
const SQUARES_128: &[Size] = &[
    Size::new(1, 1),
    Size::new(2, 2),
    Size::new(4, 4),
    Size::new(8, 8),
    Size::new(16, 16),
    Size::new(32, 32),
    Size::new(64, 64),
    Size::new(128, 128),
];

/// Écran par défaut : canevas 1 (320 × 240) ; les sprites s'affichent aussi
/// sur les canevas 320 × 180, 320 × 200, 640 × 480, 640 × 360 et 640 × 400.
const SCREEN: Size = Size::new(320, 240);

const LIMITS_UNIFORM: HardwareLimits = HardwareLimits {
    max_sprites: None,
    max_per_line: None,
    uniform_size: true,
    or_combine: false,
    notes: ts!(
        "Aucun nombre fixe : le tableau de sprites est en XRAM (8 octets par sprite) ; la limite est un budget de cycles par ligne (port.html, « Sprite Limits », chiffres publiés pour le RP6502-FPGA seulement), non appliqué par l'émulateur. Taille et profondeur communes à tout le tableau ; le sprite suivant du tableau est devant."
    ),
};

const LIMITS_FREE: HardwareLimits = HardwareLimits {
    max_sprites: None,
    max_per_line: None,
    uniform_size: false,
    or_combine: false,
    notes: ts!(
        "Aucun nombre fixe (tableau en XRAM) ; budget de cycles par ligne non appliqué par l'émulateur ; le sprite suivant du tableau est devant."
    ),
};

/// Mode 5 à taille commune pour `bpp` bits par pixel.
const fn mode5(
    id: &'static str,
    name: &'static str,
    bpp: u32,
    sizes: &'static [Size],
    palette: &'static [u32],
) -> ModeProfile {
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Hardware,
        screen: Some(SCREEN),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: RGB555,
            max_entries: 1 << bpp,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::OneOf(sizes),
        default_size: Size::new(16, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: Some(LIMITS_UNIFORM),
        default_palette: palette,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Mode 5 du VGA : palette de 2^bpp couleurs 16 bits par sprite (RGB555 et alpha) ; entrée 0 exportée transparente (convention de l'éditeur, comme les palettes intégrées). Palette par défaut : palette intégrée ANSI."
        ),
        references: &["rp6502-vga"],
        composition: None,
    }
}

/// Mode 5 « personnalisé » (`mode5_csprite_t`) pour `bpp` bits par pixel.
const fn mode5c(
    id: &'static str,
    name: &'static str,
    bpp: u32,
    palette: &'static [u32],
) -> ModeProfile {
    ModeProfile {
        id,
        name,
        kind: SpriteKind::Hardware,
        screen: Some(SCREEN),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Indexed {
            physical: RGB555,
            max_entries: 1 << bpp,
            rule: PaletteRule::Free,
        },
        transparency: Transparency::Index(0),
        size_rule: SizeRule::Grid {
            step: 4,
            min: 4,
            max: 64,
        },
        default_size: Size::new(16, 16),
        grid: Size::new(4, 4),
        constraints: &[],
        limits: Some(LIMITS_FREE),
        default_palette: palette,
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Mode 5 personnalisé du VGA : largeur et hauteur propres à chaque sprite (4 à 64 par pas de 4), miroirs et doublement possibles ; palette de 2^bpp couleurs par sprite, entrée 0 exportée transparente."
        ),
        references: &["rp6502-vga"],
        composition: None,
    }
}

/// Taille des méta-sprites : de 4×4 à 256×256 par pas de 4 (tuiles de 64×64
/// au plus, celles du bord réduites à un multiple de 4).
const COMPOSITE_SIZE: SizeRule = SizeRule::Grid {
    step: 4,
    min: 4,
    max: 256,
};

const LIMITS_COMPOSITE: HardwareLimits = HardwareLimits {
    notes: ts!(
        "Une entrée du tableau (mode 5 personnalisé, 10 octets) par tuile de 64×64 au plus ; aucun nombre fixe de sprites ; budget de cycles par ligne (port.html, chiffré pour le RP6502-FPGA seulement) non modélisé et non appliqué par l'émulateur ; le sprite suivant du tableau est devant."
    ),
    ..LIMITS_FREE
};

/// Méta-sprite du mode 5 personnalisé pour `bpp` bits par pixel.
const fn composite(
    id: &'static str,
    name: &'static str,
    bpp: u8,
    palette: &'static [u32],
) -> ModeProfile {
    let base = mode5c(id, name, bpp as u32, palette);
    ModeProfile {
        size_rule: COMPOSITE_SIZE,
        default_size: Size::new(128, 64),
        grid: Size::new(64, 64),
        limits: Some(LIMITS_COMPOSITE),
        notes: ts!(
            "Méta-sprite du mode 5 personnalisé : image de 4×4 à 256×256 (pas de 4) découpée en tuiles de 64×64 au plus (bord droit et bas réduits au reste), une entrée du tableau des sprites par tuile, palette du sprite commune aux tuiles, entrée 0 exportée transparente."
        ),
        composition: Some(CompositionRule::Tiles {
            target: TileTarget::Rp6502 { bpp },
        }),
        ..base
    }
}

/// Modes du Picocomputer 6502.
pub const MODES: &[ModeProfile] = &[
    mode5(
        "hw-m5-8bpp",
        ts!("Mode 5, sprites 256 couleurs (taille commune, 8 à 256)"),
        8,
        SQUARES_256,
        &ANSI256,
    ),
    mode5(
        "hw-m5-4bpp",
        ts!("Mode 5, sprites 16 couleurs (taille commune, 8 à 256)"),
        4,
        SQUARES_256,
        ANSI16_CODES,
    ),
    mode5(
        "hw-m5-2bpp",
        ts!("Mode 5, sprites 4 couleurs (taille commune, 8 à 512)"),
        2,
        SQUARES_512,
        ANSI4_CODES,
    ),
    mode5(
        "hw-m5-1bpp",
        ts!("Mode 5, sprites 2 couleurs (taille commune, 8 à 512)"),
        1,
        SQUARES_512,
        &COLOR2,
    ),
    mode5c(
        "hw-m5c-8bpp",
        ts!("Mode 5 personnalisé, sprites 256 couleurs (4 à 64 par pas de 4)"),
        8,
        &ANSI256,
    ),
    mode5c(
        "hw-m5c-4bpp",
        ts!("Mode 5 personnalisé, sprites 16 couleurs (4 à 64 par pas de 4)"),
        4,
        ANSI16_CODES,
    ),
    mode5c(
        "hw-m5c-2bpp",
        ts!("Mode 5 personnalisé, sprites 4 couleurs (4 à 64 par pas de 4)"),
        2,
        ANSI4_CODES,
    ),
    mode5c(
        "hw-m5c-1bpp",
        ts!("Mode 5 personnalisé, sprites 2 couleurs (4 à 64 par pas de 4)"),
        1,
        &COLOR2,
    ),
    ModeProfile {
        id: "hw-m4-16bpp",
        name: ts!("Mode 4, sprites 16 bits (RGB555, carrés de 1 à 128)"),
        kind: SpriteKind::Hardware,
        screen: Some(SCREEN),
        pixel_aspect: PixelAspect::SQUARE,
        color: ColorModel::Direct {
            r_bits: 5,
            g_bits: 5,
            b_bits: 5,
            alpha: false,
        },
        transparency: Transparency::Mask,
        size_rule: SizeRule::OneOf(SQUARES_128),
        default_size: Size::new(16, 16),
        grid: Size::new(8, 8),
        constraints: &[],
        limits: Some(LIMITS_FREE),
        default_palette: &[],
        support: SupportLevel::NativeExport,
        notes: ts!(
            "Mode 4 du VGA : une couleur 16 bits par pixel, le bit d'alpha (bit 5) donné par le masque de l'éditeur ; images carrées 1 << log_size (1 à 128) ; sprites affines possibles (non modélisés : l'export produit des sprites simples)."
        ),
        references: &["rp6502-vga"],
        composition: None,
    },
    composite(
        "hw-composite-8bpp",
        ts!("Mode 5 personnalisé, méta-sprite 256 couleurs (tuiles de 64×64 au plus)"),
        8,
        &ANSI256,
    ),
    composite(
        "hw-composite-4bpp",
        ts!("Mode 5 personnalisé, méta-sprite 16 couleurs (tuiles de 64×64 au plus)"),
        4,
        ANSI16_CODES,
    ),
    composite(
        "hw-composite-2bpp",
        ts!("Mode 5 personnalisé, méta-sprite 4 couleurs (tuiles de 64×64 au plus)"),
        2,
        ANSI4_CODES,
    ),
    composite(
        "hw-composite-1bpp",
        ts!("Mode 5 personnalisé, méta-sprite 2 couleurs (tuiles de 64×64 au plus)"),
        1,
        &COLOR2,
    ),
];

/// Les 16 premières entrées de la palette intégrée (mode 5, 4 bits).
const ANSI16_CODES: &[u32] = {
    const P: [u32; 256] = ansi256();
    const S: [u32; 16] = {
        let mut s = [0u32; 16];
        let mut i = 0;
        while i < 16 {
            s[i] = P[i];
            i += 1;
        }
        s
    };
    &S
};

/// Les 4 premières entrées de la palette intégrée (mode 5, 2 bits).
const ANSI4_CODES: &[u32] = {
    const P: [u32; 256] = ansi256();
    const S: [u32; 4] = [P[0], P[1], P[2], P[3]];
    &S
};

/// Mot couleur 16 bits du VGA (rouge bits 0–4, alpha bit 5, vert 6–10,
/// bleu 11–15) d'un code éditeur `r << 10 | g << 5 | b`.
pub fn vga_color(code: u32, opaque: bool) -> u16 {
    let r = code >> 10 & 31;
    let g = code >> 5 & 31;
    let b = code & 31;
    (b << 11 | g << 6 | u32::from(opaque) << 5 | r) as u16
}

/// Profondeur (bits par pixel) d'un mode du RP6502, `None` hors de ses
/// modes ; 16 pour le mode 4. Les méta-sprites (`hw-composite-*`) ont la
/// profondeur de leurs tuiles.
pub fn bits_per_pixel(mode_id: &str) -> Option<u32> {
    match mode_id {
        "hw-m5-8bpp" | "hw-m5c-8bpp" | "hw-composite-8bpp" => Some(8),
        "hw-m5-4bpp" | "hw-m5c-4bpp" | "hw-composite-4bpp" => Some(4),
        "hw-m5-2bpp" | "hw-m5c-2bpp" | "hw-composite-2bpp" => Some(2),
        "hw-m5-1bpp" | "hw-m5c-1bpp" | "hw-composite-1bpp" => Some(1),
        "hw-m4-16bpp" => Some(16),
        _ => None,
    }
}

/// Vrai pour les modes de méta-sprites (`hw-composite-1/2/4/8bpp`), dont
/// chaque tuile est un sprite du mode 5 personnalisé.
pub fn is_composite_mode(mode_id: &str) -> bool {
    mode_id.starts_with("hw-composite-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_palette() {
        // Entrées relues dans color.c (v0.44) : rouge 205, bleu vif
        // (92, 92, 255), premier gris 8, cube (0, 95, 135) en 24.
        assert_eq!(ANSI256[1], rgb8(205, 0, 0));
        assert_eq!(ANSI256[12], rgb8(92, 92, 255));
        assert_eq!(ANSI256[232], rgb8(8, 8, 8));
        assert_eq!(ANSI256[255], rgb8(238, 238, 238));
        assert_eq!(ANSI256[24], rgb8(0, 95, 135));
        assert_eq!(ANSI256[231], rgb8(255, 255, 255));
        assert_eq!(ANSI16_CODES, &ANSI256[..16]);
        assert_eq!(ANSI4_CODES, &ANSI256[..4]);
    }

    #[test]
    fn color_word() {
        // COLOR_FROM_RGBA(r, g, b, a) = (b>>3)<<11 | (g>>3)<<6 | (a>>7)<<5 | (r>>3)
        let code = rgb8(255, 0, 0);
        assert_eq!(vga_color(code, true), 0x001F | 0x20);
        assert_eq!(vga_color(code, false), 0x001F);
        assert_eq!(vga_color(rgb8(0, 255, 0), true), 0x07C0 | 0x20);
        assert_eq!(vga_color(rgb8(0, 0, 255), false), 0xF800);
    }

    #[test]
    fn sizes() {
        let m = |id: &str| MODES.iter().find(|m| m.id == id).unwrap();
        assert!(m("hw-m5-1bpp").size_rule.accepts(Size::new(512, 512)));
        assert!(!m("hw-m5-4bpp").size_rule.accepts(Size::new(512, 512)));
        assert!(m("hw-m5c-4bpp").size_rule.accepts(Size::new(12, 64)));
        assert!(!m("hw-m5c-4bpp").size_rule.accepts(Size::new(10, 16)));
        assert!(!m("hw-m5c-4bpp").size_rule.accepts(Size::new(68, 16)));
        assert!(m("hw-m4-16bpp").size_rule.accepts(Size::new(1, 1)));
        assert!(!m("hw-m4-16bpp").size_rule.accepts(Size::new(256, 256)));
        assert_eq!(bits_per_pixel("hw-m5c-2bpp"), Some(2));
        assert_eq!(bits_per_pixel("hw-composite-4bpp"), Some(4));
        let c = m("hw-composite-8bpp");
        assert!(c.size_rule.accepts(Size::new(256, 132)));
        assert!(!c.size_rule.accepts(Size::new(260, 16)));
        assert_eq!(
            c.composition,
            Some(CompositionRule::Tiles {
                target: TileTarget::Rp6502 { bpp: 8 }
            })
        );
        assert!(is_composite_mode(c.id));
        assert!(!is_composite_mode("hw-m5c-8bpp"));
    }
}
