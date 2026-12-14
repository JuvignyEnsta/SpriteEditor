//! Types descriptifs des machines, modes vidéo et contraintes.
//!
//! Distinctions fondamentales modélisées explicitement :
//!
//! - **palette physique** ([`PhysicalPalette`]) : toutes les couleurs que le
//!   matériel sait produire (27 pour le CPC, 4096 pour un Amiga OCS…) ;
//! - **palette logique** (`sprite_core::Palette`) : les entrées réellement
//!   utilisables simultanément, choisies dans la palette physique, avec leur
//!   règle ([`PaletteRule`]) et leur rôle ([`SlotRole`]) ;
//! - **contraintes locales** ([`Constraint`]) : couleurs par bloc (color
//!   clash), attributs ;
//! - **géométrie** : résolution d'écran, ratio du pixel logique
//!   ([`PixelAspect`]) et règle de taille du sprite ([`SizeRule`]) ;
//! - **limites d'objets** ([`HardwareLimits`]) : nombre de sprites matériels
//!   au total et par ligne de balayage — elles ne concernent qu'une *scène*.

use sprite_core::{HwColor, Rgba8, Size, Transparency};
use sprite_i18n::{t, tr};

/// Niveau de prise en charge d'un mode (progression honnête, cf. cahier).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SupportLevel {
    /// Mentionné dans le cahier d'inception, non vérifié, non éditable.
    Planned,
    /// Spécification vérifiée et consignée, édition pas encore disponible.
    Specified,
    /// Édition contrainte fonctionnelle (validation, diagnostics), sans
    /// export natif vérifié.
    Editable,
    /// Édition fonctionnelle et au moins un export natif testé par vecteurs
    /// de référence.
    NativeExport,
}

impl SupportLevel {
    /// Libellé, traduit dans la langue courante (`sprite_i18n`).
    pub fn label(self) -> &'static str {
        match self {
            SupportLevel::Planned => t("prévue"),
            SupportLevel::Specified => t("spécifiée"),
            SupportLevel::Editable => t("édition fonctionnelle"),
            SupportLevel::NativeExport => t("export natif testé"),
        }
    }

    /// Vrai si l'on peut créer/éditer un projet dans ce mode.
    pub fn is_editable(self) -> bool {
        self >= SupportLevel::Editable
    }
}

/// Nature des sprites du mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpriteKind {
    /// Sprites gérés par le circuit vidéo (taille/couleurs fixées par le
    /// matériel).
    Hardware,
    /// Sprites dessinés par logiciel dans la mémoire écran.
    Software,
    /// Images génériques sans contrainte matérielle (PC moderne).
    Generic,
}

impl SpriteKind {
    /// Libellé, traduit dans la langue courante (`sprite_i18n`).
    pub fn label(self) -> &'static str {
        match self {
            SpriteKind::Hardware => t("matériel"),
            SpriteKind::Software => t("logiciel"),
            SpriteKind::Generic => t("générique"),
        }
    }
}

/// Couleur d'une palette physique fixe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaletteColor {
    /// Code matériel (voir la documentation de la palette concernée).
    pub code: u32,
    /// Nom français (clé de traduction : afficher `sprite_i18n::t(name)`).
    pub name: &'static str,
    /// Couleur d'affichage approchée (les vraies machines produisent un
    /// signal analogique ; les valeurs RGB sont des approximations
    /// documentées).
    pub rgb: Rgba8,
}

/// Palette physique d'une machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicalPalette {
    /// Liste finie de couleurs (Spectrum, C64, CPC, TMS9918…).
    Fixed(&'static [PaletteColor]),
    /// Niveaux RGB : code = `r << (g_bits + b_bits) | g << b_bits | b`
    /// (ex. 4/4/4 bits = 4096 couleurs Amiga OCS ; 8/8/8 = RGB 24 bits).
    Rgb {
        /// Bits de rouge.
        r_bits: u8,
        /// Bits de vert.
        g_bits: u8,
        /// Bits de bleu.
        b_bits: u8,
    },
}

/// Étend un niveau de `bits` bits sur 0–255 (réplication exacte des
/// extrémités : 0 → 0, max → 255).
pub fn expand_level(v: u32, bits: u8) -> u8 {
    let max = (1u32 << bits) - 1;
    if max == 0 {
        return 0;
    }
    ((v.min(max) * 255 + max / 2) / max) as u8
}

/// Réduit une composante 0–255 au niveau le plus proche sur `bits` bits.
pub fn reduce_level(v: u8, bits: u8) -> u32 {
    let max = (1u32 << bits) - 1;
    (v as u32 * max + 127) / 255
}

impl PhysicalPalette {
    /// Nombre de couleurs physiques.
    pub fn len(&self) -> u64 {
        match self {
            PhysicalPalette::Fixed(c) => c.len() as u64,
            PhysicalPalette::Rgb {
                r_bits,
                g_bits,
                b_bits,
            } => 1u64 << (*r_bits as u32 + *g_bits as u32 + *b_bits as u32),
        }
    }

    /// Toujours faux pour une palette valide.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Couleur d'affichage d'un code, `None` si le code n'existe pas.
    pub fn to_rgba(&self, c: HwColor) -> Option<Rgba8> {
        match self {
            PhysicalPalette::Fixed(colors) => colors.iter().find(|p| p.code == c.0).map(|p| p.rgb),
            PhysicalPalette::Rgb {
                r_bits,
                g_bits,
                b_bits,
            } => {
                if (c.0 as u64) >= self.len() {
                    return None;
                }
                let b = c.0 & ((1 << b_bits) - 1);
                let g = (c.0 >> b_bits) & ((1 << g_bits) - 1);
                let r = (c.0 >> (b_bits + g_bits)) & ((1 << r_bits) - 1);
                Some(Rgba8::rgb(
                    expand_level(r, *r_bits),
                    expand_level(g, *g_bits),
                    expand_level(b, *b_bits),
                ))
            }
        }
    }

    /// Vrai si le code existe dans la palette.
    pub fn contains(&self, c: HwColor) -> bool {
        self.to_rgba(c).is_some()
    }

    /// Code de la couleur physique la plus proche de `rgb`.
    pub fn nearest(&self, rgb: Rgba8) -> HwColor {
        match self {
            PhysicalPalette::Fixed(colors) => colors
                .iter()
                .min_by_key(|p| (p.rgb.distance2(rgb), p.code))
                .map_or(HwColor(0), |p| HwColor(p.code)),
            PhysicalPalette::Rgb {
                r_bits,
                g_bits,
                b_bits,
            } => {
                let r = reduce_level(rgb.r, *r_bits);
                let g = reduce_level(rgb.g, *g_bits);
                let b = reduce_level(rgb.b, *b_bits);
                HwColor(r << (g_bits + b_bits) | g << b_bits | b)
            }
        }
    }

    /// Énumère les couleurs si la palette compte au plus `limit` entrées
    /// (pour un sélecteur de couleurs), sinon `None`.
    pub fn enumerate(&self, limit: u64) -> Option<Vec<(HwColor, Rgba8)>> {
        if self.len() > limit {
            return None;
        }
        Some(match self {
            PhysicalPalette::Fixed(colors) => {
                colors.iter().map(|p| (HwColor(p.code), p.rgb)).collect()
            }
            PhysicalPalette::Rgb { .. } => (0..self.len() as u32)
                .filter_map(|c| self.to_rgba(HwColor(c)).map(|rgb| (HwColor(c), rgb)))
                .collect(),
        })
    }

    /// Description lisible d'un code (« n° 6 Rouge vif », « $F80 »…).
    pub fn describe(&self, c: HwColor) -> String {
        match self {
            PhysicalPalette::Fixed(colors) => colors.iter().find(|p| p.code == c.0).map_or_else(
                || tr!("code {} inconnu", c.0),
                |p| tr!("n° {} {}", p.code, t(p.name)),
            ),
            PhysicalPalette::Rgb {
                r_bits,
                g_bits,
                b_bits,
            } => {
                let digits =
                    (*r_bits as u32 + *g_bits as u32 + *b_bits as u32).div_ceil(4) as usize;
                format!("${:0digits$X}", c.0)
            }
        }
    }

    /// Profondeur `[rouge, vert, bleu]` en bits d'une palette
    /// [`PhysicalPalette::Rgb`] ; `None` pour une palette fixe (dont les
    /// couleurs ne se décomposent pas en niveaux indépendants).
    pub fn rgb_bits(&self) -> Option<[u8; 3]> {
        match *self {
            PhysicalPalette::Fixed(_) => None,
            PhysicalPalette::Rgb {
                r_bits,
                g_bits,
                b_bits,
            } => Some([r_bits, g_bits, b_bits]),
        }
    }

    /// Niveaux **natifs** `[r, g, b]` du code `c` (chacun de 0 à
    /// `2^bits − 1`, par exemple 0 à 15 sur l'Amiga OCS) ; `None` pour une
    /// palette fixe ou un code hors de la palette.
    ///
    /// ```
    /// use sprite_core::HwColor;
    /// use sprite_hardware::model::PhysicalPalette;
    /// let amiga = PhysicalPalette::Rgb { r_bits: 4, g_bits: 4, b_bits: 4 };
    /// assert_eq!(amiga.levels(HwColor(0xF80)), Some([15, 8, 0]));
    /// assert_eq!(amiga.from_levels([15, 8, 0]), Some(HwColor(0xF80)));
    /// ```
    pub fn levels(&self, c: HwColor) -> Option<[u32; 3]> {
        let [r_bits, g_bits, b_bits] = self.rgb_bits()?;
        if u64::from(c.0) >= self.len() {
            return None;
        }
        let mask = |bits: u8| (1u32 << bits) - 1;
        Some([
            (c.0 >> (g_bits + b_bits)) & mask(r_bits),
            (c.0 >> b_bits) & mask(g_bits),
            c.0 & mask(b_bits),
        ])
    }

    /// Code de la couleur de niveaux natifs `[r, g, b]` (inverse de
    /// [`PhysicalPalette::levels`]) ; `None` pour une palette fixe ou un
    /// niveau qui dépasse la profondeur de sa composante.
    pub fn from_levels(&self, levels: [u32; 3]) -> Option<HwColor> {
        let bits = self.rgb_bits()?;
        if levels.iter().zip(bits).any(|(&v, b)| v >= 1u32 << b) {
            return None;
        }
        let [r, g, b] = levels;
        Some(HwColor(r << (bits[1] + bits[2]) | g << bits[2] | b))
    }
}

/// Rôle d'une entrée de palette logique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlotRole {
    /// Entrée transparente (sa couleur n'est jamais affichée).
    Transparent,
    /// Couleur partagée par tous les sprites (registre global).
    Shared,
    /// Couleur propre à chaque sprite (registre individuel), stockée dans
    /// `Sprite::own_colors`.
    PerSprite,
}

impl SlotRole {
    /// Libellé, traduit dans la langue courante (`sprite_i18n`).
    pub fn label(self) -> &'static str {
        match self {
            SlotRole::Transparent => t("transparent"),
            SlotRole::Shared => t("partagée"),
            SlotRole::PerSprite => t("propre au sprite"),
        }
    }
}

/// Règle de composition de la palette logique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteRule {
    /// Entrées libres choisies dans la palette physique.
    Free,
    /// Palette logique imposée (codes dans l'ordre des index).
    Fixed(&'static [u32]),
    /// Une entrée par rôle, dans l'ordre (sprites matériels).
    Roles(&'static [SlotRole]),
    /// Enterprise, PIXEL 16 couleurs : entrées 0 à 7 libres (couleurs de la
    /// LPT) ; entrées 8 à 15 = bloc commun `8 × FIXBIAS + (n − 8)` en
    /// octets de couleur Nick (voir `profiles::enterprise::fixbias`).
    NickFixBias,
    /// Amiga Extra Half-Brite (6 bitplans sans HAM) : entrées 0 à 31 libres
    /// (registres `COLOR00…31`) ; entrée `32 + n` = **demi-teinte** de
    /// l'entrée `n`, calculée par Denise (`(code >> 1) & $777`, voir
    /// `profiles::amiga::half_brite`) : elle n'a pas de registre propre.
    HalfBrite,
    /// Entrée 0 libre (couleur de **fond** choisie dans la palette
    /// physique) ; entrées 1 à n : exactement l'un des jeux imposés, dans
    /// l'ordre des valeurs de pixel (mode 320×200 de la CGA : trois couleurs
    /// fixées par le bit de palette et le bit d'intensité du registre
    /// `3D9h`, ou par le bit 2 du registre `3D8h` en mode 5 ; voir
    /// `profiles::cga`). La palette compte donc toujours `1 + n` entrées.
    BackgroundAndSet(&'static [ColorSet]),
    /// Entrées 0 à `shared − 1` **libres** : couleurs de registres communs à
    /// tout l'écran (multicolore bitmap du TED : `$FF15` pour la paire `00`,
    /// `$FF16` pour la paire `11`, voir `profiles::plus4`) ; entrées
    /// suivantes : la palette imposée `fixed`, dans l'ordre. La palette
    /// compte donc toujours `shared + fixed.len()` entrées ; une couleur
    /// peut figurer à la fois parmi les registres communs et dans la partie
    /// imposée (c'est la contrainte de bloc qui décide du codage).
    SharedThenFixed {
        /// Nombre d'entrées libres en tête (registres communs).
        shared: u8,
        /// Codes imposés des entrées `shared` et suivantes.
        fixed: &'static [u32],
    },
    /// Une entrée par **registre de couleur commun à tout l'écran**, chacun
    /// avec ses propres couleurs possibles : l'entrée `n` prend un code de
    /// `slots[n]`, et la palette compte exactement `slots.len()` entrées
    /// (Hector HR : quatre registres choisis parmi 8 couleurs, la
    /// demi-teinte n'existant que pour le registre 2 ; voir
    /// `profiles::hector`). Tous les sprites de l'écran partagent ces
    /// registres.
    Slots(&'static [&'static [u32]]),
    /// Atari 8 bits (GTIA) : palette dont une entrée est **calculée** par le
    /// circuit à partir des autres (voir [`GtiaPalette`]) ; toutes les
    /// entrées sont des registres de couleur (valeurs paires, 128 couleurs).
    Gtia(GtiaPalette),
}

/// Règle de palette du GTIA de l'Atari 8 bits ([`PaletteRule::Gtia`]) :
/// une entrée n'a pas de registre propre, sa couleur est **déduite** des
/// autres par le circuit (référence `atari8` de `verification.md`, voir
/// `profiles::atari8`). [`GtiaPalette::normalize`] la recalcule ; la
/// validation refuse une palette qui en diffère.
///
/// ```
/// use sprite_hardware::model::GtiaPalette;
/// // Paire multicolore : entrée 3 = OU des registres des deux joueurs.
/// assert_eq!(GtiaPalette::PlayerOr.normalize(&[0, 0x46, 0x88, 0]), vec![0, 0x46, 0x88, 0xCE]);
/// // GRAPHICS 8 : entrée 1 = teinte de COLPF2 + luminance de COLPF1.
/// assert_eq!(GtiaPalette::HiresLuma.normalize(&[0x94, 0x0E]), vec![0x94, 0x9E]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GtiaPalette {
    /// Paire de joueurs superposés en multicolore (bit 5 de `PRIOR`) :
    /// 4 entrées, 0 transparent, 1 = `COLPM` du joueur pair, 2 = `COLPM` du
    /// joueur impair, 3 = **OU** des entrées 1 et 2 (zone commune).
    PlayerOr,
    /// ANTIC F (GRAPHICS 8) : 2 entrées, 0 = `COLPF2` (fond), 1 = teinte de
    /// `COLPF2` (bits 7–4 de l'entrée 0) et luminance de `COLPF1` (bits 3–1
    /// de l'entrée 1).
    HiresLuma,
}

impl GtiaPalette {
    /// Nombre d'entrées exigé.
    pub fn len(self) -> usize {
        match self {
            GtiaPalette::PlayerOr => 4,
            GtiaPalette::HiresLuma => 2,
        }
    }

    /// Toujours faux (une règle a au moins deux entrées).
    pub fn is_empty(self) -> bool {
        false
    }

    /// Index de l'entrée calculée par le circuit.
    pub fn derived_entry(self) -> usize {
        match self {
            GtiaPalette::PlayerOr => 3,
            GtiaPalette::HiresLuma => 1,
        }
    }

    /// Codes `codes` dont l'entrée calculée est refaite à partir des autres
    /// (les entrées manquantes valent 0 ; les entrées en trop sont gardées).
    pub fn normalize(self, codes: &[u32]) -> Vec<u32> {
        let mut out = codes.to_vec();
        if out.len() < self.len() {
            out.resize(self.len(), 0);
        }
        match self {
            GtiaPalette::PlayerOr => out[3] = (out[1] | out[2]) & 0xFE,
            GtiaPalette::HiresLuma => out[1] = (out[0] & 0xF0) | (out[1] & 0x0E),
        }
        out
    }

    /// Description de la règle, traduite dans la langue courante.
    pub fn describe(self) -> &'static str {
        match self {
            GtiaPalette::PlayerOr => t(
                "entrée 0 transparente, 1 et 2 libres (registres des deux joueurs), 3 = OU des entrées 1 et 2 (calculée)",
            ),
            GtiaPalette::HiresLuma => t(
                "entrée 0 libre (COLPF2), entrée 1 = teinte de l'entrée 0 et luminance choisie (COLPF1)",
            ),
        }
    }
}

/// Jeu de couleurs imposé d'une règle [`PaletteRule::BackgroundAndSet`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorSet {
    /// Nom français (clé de traduction : afficher `sprite_i18n::t(name)`).
    pub name: &'static str,
    /// Codes physiques des entrées 1, 2, 3… (valeurs de pixel 1, 2, 3…).
    pub codes: &'static [u32],
}

impl PaletteRule {
    /// Jeu imposé auquel correspondent les entrées 1 à n de `codes`
    /// (règle [`PaletteRule::BackgroundAndSet`]), `None` sinon ou si aucun
    /// jeu ne correspond.
    pub fn color_set(&self, codes: &[HwColor]) -> Option<(usize, &'static ColorSet)> {
        let PaletteRule::BackgroundAndSet(sets) = *self else {
            return None;
        };
        sets.iter().enumerate().find(|(_, set)| {
            codes.len() == set.codes.len() + 1
                && codes[1..].iter().zip(set.codes).all(|(c, &s)| c.0 == s)
        })
    }
}

/// Modèle de couleur du mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorModel {
    /// Pixels = index dans une palette logique.
    Indexed {
        /// Palette physique de référence.
        physical: PhysicalPalette,
        /// Nombre maximal d'entrées logiques simultanées.
        max_entries: usize,
        /// Règle de composition.
        rule: PaletteRule,
    },
    /// Pixels = couleur directe RGBA quantifiée.
    Direct {
        /// Bits de rouge.
        r_bits: u8,
        /// Bits de vert.
        g_bits: u8,
        /// Bits de bleu.
        b_bits: u8,
        /// Canal alpha 8 bits disponible.
        alpha: bool,
    },
}

impl ColorModel {
    /// Vrai pour les modes indexés.
    pub fn is_indexed(&self) -> bool {
        matches!(self, ColorModel::Indexed { .. })
    }

    /// Palette physique d'un mode indexé, ou palette RGB équivalente d'un
    /// mode direct.
    pub fn physical(&self) -> PhysicalPalette {
        match *self {
            ColorModel::Indexed { physical, .. } => physical,
            ColorModel::Direct {
                r_bits,
                g_bits,
                b_bits,
                ..
            } => PhysicalPalette::Rgb {
                r_bits,
                g_bits,
                b_bits,
            },
        }
    }

    /// Nombre de couleurs simultanées maximal (hors transparence).
    pub fn simultaneous_colors(&self) -> u64 {
        match self {
            ColorModel::Indexed { max_entries, .. } => *max_entries as u64,
            ColorModel::Direct {
                r_bits,
                g_bits,
                b_bits,
                ..
            } => 1u64 << (*r_bits as u32 + *g_bits as u32 + *b_bits as u32),
        }
    }
}

/// Règle de taille d'un sprite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeRule {
    /// Taille imposée par le matériel.
    Fixed(Size),
    /// Une taille parmi une liste.
    OneOf(&'static [Size]),
    /// Largeur multiple de `width_multiple` (alignement octet de
    /// l'encodage), hauteur libre, taille maximale `max`.
    Aligned {
        /// Multiple imposé pour la largeur.
        width_multiple: u32,
        /// Taille maximale.
        max: Size,
    },
    /// Toute taille jusqu'à `max`.
    Any {
        /// Taille maximale.
        max: Size,
    },
    /// Largeur et hauteur chacune multiple de `step`, entre `min` et `max`
    /// (sprites personnalisés du mode 5 du RP6502 : 4 à 64 par pas de 4).
    Grid {
        /// Pas commun à la largeur et à la hauteur.
        step: u32,
        /// Dimension minimale.
        min: u32,
        /// Dimension maximale.
        max: u32,
    },
    /// Largeur multiple de `tile.width` et hauteur multiple de
    /// `tile.height`, jusqu'à `max` : image d'une **grille × couches**
    /// (`CompositionRule::grid_tile`, ADR-073, ADR-074 et ADR-075), découpée
    /// en tuiles de la taille d'un sprite matériel (C64 : 24×21 pixels haute
    /// résolution, `max` 192×168, soit 8 tuiles de large ou de haut ;
    /// TMS9918A : 8×8, ou 16×16 quand les deux dimensions en sont multiples,
    /// `max` 256×192, l'écran ; V9938/V9958 : mêmes tuiles, `max` 256×208,
    /// 32 cases et 8 colonnes pour une couche pleine).
    ///
    /// `max_tiles` et `max_per_row` ne sont **pas** imposés par
    /// [`SizeRule::accepts`] : les tuiles vides n'occupent aucun sprite
    /// matériel, si bien qu'une grille plus grande peut rester dans le budget
    /// (le budget réel est vérifié par la validation des sprites composés,
    /// `compose.grid-budget` et `compose.grid-line`). Ils servent à choisir
    /// une taille sûre lors d'une conversion (`convert::fit_size`) : au plus
    /// `max_tiles` cases et `max_per_row` colonnes, de quoi loger une couche
    /// pleine.
    ///
    /// ```
    /// use sprite_core::Size;
    /// use sprite_hardware::model::SizeRule;
    /// let r = SizeRule::TileMultiple {
    ///     tile: Size::new(24, 21),
    ///     large_tile: None,
    ///     max: Size::new(192, 168),
    ///     max_tiles: 8,
    ///     max_per_row: 8,
    /// };
    /// assert!(r.accepts(Size::new(24, 21)));
    /// assert!(r.accepts(Size::new(48, 42)));
    /// assert!(!r.accepts(Size::new(36, 21)));
    /// assert!(!r.accepts(Size::new(216, 21)));
    /// ```
    TileMultiple {
        /// Taille d'une tuile (un sprite matériel) ; l'image en est un
        /// multiple.
        tile: Size,
        /// Tuile plus grande employée quand les deux dimensions de l'image en
        /// sont multiples (TMS9918A et V9938 : sprites 16×16, bit SI du
        /// registre 1, sinon 8×8) ; `None` si la tuile est unique (C64).
        large_tile: Option<Size>,
        /// Taille maximale de l'image.
        max: Size,
        /// Cases au plus d'une taille choisie par conversion (budget de
        /// sprites matériels d'une couche pleine).
        max_tiles: u32,
        /// Colonnes au plus d'une taille choisie par conversion (sprites par
        /// ligne de balayage : 4 sur le TMS9918A, 8 sur le V9938 ; 8 sur le
        /// C64, sans limite inférieure au total).
        max_per_row: u32,
    },
    /// Largeur multiple de `cell.width` et hauteur multiple de
    /// `cell.height`, jusqu'à `max` : sprite logiciel fait de **cellules de
    /// caractère redéfinies** (EF9345 de l'Alice : 8×10, ou 4×10 points
    /// doubles en quadrichrome). Chaque cellule devient un caractère.
    ///
    /// ```
    /// use sprite_core::Size;
    /// use sprite_hardware::model::SizeRule;
    /// let r = SizeRule::Cells { cell: Size::new(8, 10), max: Size::new(320, 240) };
    /// assert!(r.accepts(Size::new(16, 20)));
    /// assert!(!r.accepts(Size::new(16, 16)));
    /// assert!(!r.accepts(Size::new(328, 10)));
    /// ```
    Cells {
        /// Taille d'une cellule.
        cell: Size,
        /// Taille maximale (l'écran).
        max: Size,
    },
}

impl SizeRule {
    /// Vrai si `size` respecte la règle.
    pub fn accepts(&self, size: Size) -> bool {
        match *self {
            SizeRule::Fixed(s) => s == size,
            SizeRule::OneOf(list) => list.contains(&size),
            SizeRule::Aligned {
                width_multiple,
                max,
            } => {
                size.is_valid()
                    && size.width.is_multiple_of(width_multiple.max(1))
                    && size.width <= max.width
                    && size.height <= max.height
            }
            SizeRule::Any { max } => {
                size.is_valid() && size.width <= max.width && size.height <= max.height
            }
            SizeRule::Grid { step, min, max } => [size.width, size.height]
                .iter()
                .all(|&d| d >= min && d <= max && d.is_multiple_of(step.max(1))),
            SizeRule::TileMultiple {
                tile: cell, max, ..
            }
            | SizeRule::Cells { cell, max } => {
                size.is_valid()
                    && size.width.is_multiple_of(cell.width.max(1))
                    && size.height.is_multiple_of(cell.height.max(1))
                    && size.width <= max.width
                    && size.height <= max.height
            }
        }
    }

    /// Description de la règle, traduite dans la langue courante.
    pub fn describe(&self) -> String {
        match *self {
            SizeRule::Fixed(s) => tr!("{}×{} imposé", s.width, s.height),
            SizeRule::OneOf(list) => list
                .iter()
                .map(|s| format!("{}×{}", s.width, s.height))
                .collect::<Vec<_>>()
                .join(t(" ou ")),
            SizeRule::Aligned {
                width_multiple,
                max,
            } => tr!(
                "largeur multiple de {width_multiple}, max {}×{}",
                max.width,
                max.height
            ),
            SizeRule::Any { max } => tr!("libre, max {}×{}", max.width, max.height),
            SizeRule::Grid { step, min, max } => {
                tr!("largeur et hauteur de {min} à {max} par pas de {step}")
            }
            SizeRule::TileMultiple {
                tile,
                large_tile: None,
                max,
                ..
            } => tr!(
                "multiple de {}×{} (une tuile par sprite matériel), max {}×{}",
                tile.width,
                tile.height,
                max.width,
                max.height
            ),
            SizeRule::TileMultiple {
                tile,
                large_tile: Some(large),
                max,
                ..
            } => tr!(
                "multiple de {}×{} (tuiles de {}×{} si les deux dimensions en sont multiples, sinon de {}×{} ; une tuile par sprite matériel), max {}×{}",
                tile.width,
                tile.height,
                large.width,
                large.height,
                tile.width,
                tile.height,
                max.width,
                max.height
            ),
            SizeRule::Cells { cell, max } => tr!(
                "multiple de {}×{} (une cellule de caractère), max {}×{}",
                cell.width,
                cell.height,
                max.width,
                max.height
            ),
        }
    }
}

/// Contrainte locale de couleur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constraint {
    /// Au plus `max` couleurs matérielles distinctes parmi les pixels
    /// **opaques** de chaque bloc `block` (blocs alignés sur l'origine du
    /// sprite, supposé positionné sur la grille des attributs).
    ColorsPerBlock {
        /// Taille du bloc.
        block: Size,
        /// Couleurs maximales par bloc.
        max: u8,
    },
    /// Attributs ZX Spectrum : par bloc 8×8, au plus 2 couleurs (encre et
    /// papier) et un seul bit BRIGHT commun. Le noir (normal ou brillant) est
    /// compatible avec les deux valeurs de BRIGHT. Codes de palette attendus :
    /// 0–7 normaux, 8–15 brillants.
    SpectrumAttributes,
    /// Attributs SAM Coupé (MODE 1 : blocs 8×8, MODE 2 : blocs 8×1) : au
    /// plus **2 index** par bloc, tous dans la **même moitié** de la palette
    /// (0–7 ou 8–15), car l'octet d'attribut porte un seul bit BRIGHT qui
    /// choisit la moitié de la CLUT pour l'encre et le papier. Contrairement
    /// au Spectrum, les entrées 0 et 8 sont des couleurs distinctes.
    BrightHalves {
        /// Taille du bloc.
        block: Size,
    },
    /// Groupes YJK du V9958 (MSX2+, SCREEN 12) : chaque groupe de 4 pixels
    /// horizontaux partage sa chrominance (J, K) ; ses couleurs doivent être
    /// exprimables en YJK avec une chrominance commune, et le groupe doit
    /// être entièrement opaque ou entièrement transparent (un masque partiel
    /// mélangerait la chrominance du sprite et celle de l'écran).
    YjkGroups,
    /// SCREEN 10/11 du V9958 (MSX2+, turbo R ; voir [`crate::yjk`]) : chaque
    /// pixel est une couleur de la **palette** du sprite (16 parmi 512) ou
    /// une couleur YJK à **luminance paire** ; les pixels YJK d'un groupe de
    /// 4 pixels partagent leur chrominance. Un groupe qui contient un pixel
    /// YJK est entièrement opaque ; un groupe de pixels de palette peut être
    /// masqué pixel par pixel (la routine conserve alors les bits de
    /// chrominance de l'écran).
    YjkPalette,
    /// Une **palette par ligne** (Apple IIGS : SCB de chaque ligne de
    /// l'écran, voir [`crate::line_palette`]) : la palette logique est une
    /// suite de palettes de `bank` entrées ; tous les pixels opaques d'une
    /// ligne (du sprite, et de l'écran dans une scène) appartiennent à la
    /// même palette (même `index / bank`).
    LinePalette {
        /// Entrées par palette (16 sur le IIGS).
        bank: u8,
    },
    /// Mode 640 de l'Apple IIGS (voir `profiles::apple2gs`) : la couleur du
    /// point de la colonne `x` doit figurer dans la sous-palette de sa
    /// position dans l'octet (`x mod 4` → entrées 8–11, 12–15, 0–3, 4–7) ;
    /// l'export écrit la position de cette couleur dans la sous-palette.
    Shr640Columns,
    /// Mode remplissage de l'Apple IIGS (voir [`crate::fill`]) : un point
    /// d'index 0 affiche la couleur du point de gauche ; le premier point
    /// opaque d'une suite ne peut pas valoir 0 (son voisin est le décor).
    FillMode,
    /// Chaque bloc `block` est **entièrement opaque ou entièrement
    /// transparent** (ex. champs 8×1 du DAI en 16 couleurs : la routine
    /// écrit le champ entier, avant-plan et fond, ou le saute ; un masque
    /// partiel mélangerait les couleurs du champ et celles du décor).
    UniformBlockMask {
        /// Taille du bloc.
        block: Size,
    },
    /// Au plus `max` couleurs opaques par **ligne du sprite** (ex. sprites
    /// MSX2 en mode 2 : une couleur par ligne, table de couleurs des
    /// sprites). Contrainte propre au sprite, pas aux blocs de l'écran : deux
    /// sprites différents peuvent avoir des couleurs différentes sur une même
    /// ligne d'écran.
    ColorsPerSpriteLine {
        /// Couleurs maximales par ligne.
        max: u8,
    },
    /// Hold-And-Modify de l'Amiga (voir [`crate::ham`]) : la couleur d'un
    /// pixel est soit un **registre de base** (palette du sprite), soit
    /// celle de son voisin de gauche dont **une seule composante** est
    /// remplacée. Le premier pixel opaque de chaque ligne et le premier
    /// après un pixel transparent doivent être des couleurs de base : leur
    /// voisin de gauche est le décor, inconnu.
    HoldAndModify(crate::ham::HamMode),
    /// Au plus `max` couleurs matérielles distinctes parmi les pixels
    /// opaques de chaque bloc `block`, **sans compter** les couleurs des
    /// `shared` premières entrées de la palette (registres communs à tout
    /// l'écran, règle [`PaletteRule::SharedThenFixed`]) : multicolore bitmap
    /// du TED (Plus/4, C16), cellules de 4×8 pixels doubles, 2 couleurs
    /// propres (matrices de couleur et de luminance) en plus de `$FF15` et
    /// `$FF16`. Un pixel dont la couleur est celle d'un registre commun ne
    /// compte pas, quelle que soit l'entrée qui le peint.
    SharedColorsPerBlock {
        /// Taille du bloc.
        block: Size,
        /// Entrées de tête de la palette qui sont des registres communs.
        shared: u8,
        /// Couleurs propres au bloc au plus.
        max: u8,
    },
    /// Haute résolution de l'Apple II (voir `profiles::apple2`) : les points
    /// colorés dont le point allumé tombe dans un même octet de 7 points de
    /// l'écran appartiennent au même groupe (violet/vert si bit 7 = 0,
    /// bleu/orange si bit 7 = 1) ; noir et blanc vont avec les deux.
    AppleHgrGroups,
    /// Caractères redéfinis de l'EF9345 (Alice ; voir [`crate::ef9345`]) :
    /// chaque cellule de `kind.cell()` du sprite, **entièrement opaque ou
    /// entièrement transparente**, devient un caractère d'au plus
    /// `kind.colours()` couleurs ; les cellules différentes de **toutes les
    /// frames** d'un sprite demandent au plus `max` caractères (jeux rangés
    /// dans la mémoire vidéo).
    Ef9345Characters {
        /// Sorte de cellule (bichrome 8×10 ou quadrichrome 4×10).
        kind: crate::ef9345::CellKind,
        /// Caractères redéfinis disponibles.
        max: u16,
    },
    /// Caractères semi-graphiques en mosaïque (Mattel Aquarius ; voir
    /// [`crate::mosaic`]) : dans chaque cellule du découpage, chaque bloc est
    /// **uni** (même couleur matérielle pour tous ses pixels opaques). Le
    /// nombre de couleurs et le masque par cellule sont des règles à part
    /// (`ColorsPerBlock`, `UniformBlockMask` du même mode).
    Mosaic(crate::mosaic::MosaicLayout),
}

/// Limites de sprites matériels (contexte de scène).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HardwareLimits {
    /// Nombre de sprites matériels gérés simultanément (sans multiplexage
    /// logiciel) ; `None` si le matériel n'en fixe aucun (tableau de
    /// sprites en mémoire, limite de débit seulement : RP6502).
    pub max_sprites: Option<u32>,
    /// Nombre maximal de sprites affichables sur une même ligne de balayage
    /// (`None` si aucune limite inférieure à `max_sprites`).
    pub max_per_line: Option<u32>,
    /// Taille commune à tous les sprites (réglage global du circuit, ex.
    /// registre 1 du TMS9918 : 8×8 *ou* 16×16 pour tout l'écran).
    pub uniform_size: bool,
    /// Combinaison des couleurs par OU entre sprites superposés (bit CC du
    /// V9938) : voir `sprite_core::Placement::combine`.
    pub or_combine: bool,
    /// Remarques (agrandissement, superposition…).
    pub notes: &'static str,
}

impl HardwareLimits {
    /// Libellé du nombre de sprites : « 8 sprites », ou « nombre de
    /// sprites non fixé » quand le matériel n'en fixe aucun.
    pub fn count_label(&self) -> String {
        self.max_sprites.map_or_else(
            || t("nombre de sprites non fixé").to_owned(),
            |n| tr!("{n} sprites"),
        )
    }
}

/// Ratio largeur:hauteur d'un pixel logique à l'affichage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelAspect {
    /// Largeur relative.
    pub x: u8,
    /// Hauteur relative.
    pub y: u8,
}

impl PixelAspect {
    /// Pixel carré.
    pub const SQUARE: PixelAspect = PixelAspect { x: 1, y: 1 };
    /// Pixel deux fois plus large que haut.
    pub const WIDE: PixelAspect = PixelAspect { x: 2, y: 1 };
    /// Pixel deux fois plus haut que large.
    pub const TALL: PixelAspect = PixelAspect { x: 1, y: 2 };
}

/// Profil d'un mode vidéo / type de sprite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModeProfile {
    /// Identifiant stable (unique dans la machine).
    pub id: &'static str,
    /// Nom français (clé de traduction : afficher `sprite_i18n::t(name)`).
    pub name: &'static str,
    /// Nature des sprites.
    pub kind: SpriteKind,
    /// Résolution de l'écran dans ce mode (`None` = libre).
    pub screen: Option<Size>,
    /// Ratio du pixel logique.
    pub pixel_aspect: PixelAspect,
    /// Modèle de couleur.
    pub color: ColorModel,
    /// Représentation de la transparence.
    pub transparency: Transparency,
    /// Règle de taille.
    pub size_rule: SizeRule,
    /// Taille proposée pour un nouveau sprite.
    pub default_size: Size,
    /// Pas de grille par défaut (blocs d'attributs le cas échéant).
    pub grid: Size,
    /// Contraintes locales.
    pub constraints: &'static [Constraint],
    /// Limites de sprites matériels.
    pub limits: Option<HardwareLimits>,
    /// Palette logique proposée à la création (codes matériels).
    pub default_palette: &'static [u32],
    /// Niveau de prise en charge.
    pub support: SupportLevel,
    /// Remarques et hypothèses (français, clé de traduction : afficher
    /// `sprite_i18n::t(notes)`).
    pub notes: &'static str,
    /// Clés de références (voir `docs/hardware/verification.md`).
    pub references: &'static [&'static str],
    /// Règle de composition des **sprites composés** (plusieurs sprites
    /// matériels superposés, décrits par `sprite_core::Sprite::layers`) ;
    /// `None` : le mode n'a que des sprites simples. Voir [`crate::compose`].
    pub composition: Option<CompositionRule>,
}

/// Technique de composition d'un sprite en plusieurs sprites matériels.
///
/// Elle fixe les types de couches admis, leur nombre et le sens des index
/// de la palette logique ; la décomposition est faite par
/// [`crate::compose::decompose`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompositionRule {
    /// Commodore 64 (VIC-II) : au plus une couche multicolore
    /// (`sprite_core::LayerKind::C64Multicolor`) et des couches haute
    /// résolution (`C64Hires`), superposées à la même position et avec le
    /// même agrandissement, `max_sprites` sprites matériels au plus en
    /// tout. Chaque couche est un sprite matériel ; le plus petit numéro
    /// est devant (vic-ii.txt de C. Bauer, § 3.8.2 ; C64-Wiki, *Sprite*).
    ///
    /// Grille × couches (ADR-073, [`CompositionRule::grid_tile`]) : l'image
    /// peut mesurer un multiple de 24×21 ; chaque couche est alors découpée en
    /// tuiles de 24×21 et chaque tuile occupée est un sprite matériel, placé à
    /// la position de l'objet + (24·col, 21·ligne). `max_sprites` borne le
    /// nombre total de tuiles occupées de toutes les couches.
    C64MulticolorHires {
        /// Nombre maximal de couches (sprites matériels) : 8 sur le VIC-II.
        max_sprites: u8,
    },
    /// TMS9918A (MSX1, TI-99/4A) : plans monochromes superposés
    /// (`sprite_core::LayerKind::TmsPlane`), à la même position et de même
    /// taille (taille et agrandissement sont des réglages globaux du VDP,
    /// registre 1). Chaque plan est un sprite matériel d'**une** couleur
    /// (octet 3 de la table d'attributs, code 0 transparent) ; le plan de
    /// plus petit numéro est devant (MSX2 Technical Handbook, ch. 4,
    /// § 5.2.1 : « sprites with the smallest numbers have the highest
    /// priority » ; TI VDP Programmer's Guide). Sur une ligne, le VDP
    /// n'affiche que les `per_line` premiers sprites (« up to 4 sprites are
    /// placed in their order priority », même §) ; le suivant positionne le
    /// drapeau 5S (MSX Red Book, ch. 2, *VDP Status Register*). Un sprite
    /// compte sur toutes les lignes de sa plage verticale, que son motif y ait
    /// des pixels ou non : ce point n'est pas écrit dans ces documents, il est
    /// constaté dans openMSX et msxec par `sprite-verify msx1-composite`.
    ///
    /// Grille × couches (ADR-074, [`CompositionRule::grid_tile`]) : l'image
    /// peut mesurer un multiple de 8×8 ; chaque plan est alors découpé en
    /// tuiles de 16×16 (ou de 8×8) et chaque tuile occupée est un sprite
    /// matériel de la couleur du plan, placé à la position de l'objet +
    /// (16·col, 16·ligne). `max_sprites` borne le nombre total de tuiles
    /// occupées de tous les plans ; `per_line` le nombre de tuiles occupées
    /// d'une même rangée (toutes les tuiles d'une rangée couvrent les mêmes
    /// lignes).
    PriorityOverlay {
        /// Nombre maximal de plans (sprites matériels) : 32.
        max_sprites: u8,
        /// Sprites affichés au plus sur une ligne : 4.
        per_line: u8,
    },
    /// V9938/V9958 (MSX2, MSX2+, turbo R), sprite mode 2 : plans
    /// (`sprite_core::LayerKind::V9938Plane`) à la même position, avec une
    /// couleur **par ligne** (table de couleurs des sprites, 16 octets par
    /// plan). L'image composée est en codes de couleur 0 à 15 ; la technique
    /// (`sprite_core::V9938Combine`) est commune aux plans d'un sprite :
    ///
    /// - **superposition** (CC = 0 partout) : le plan de plus petit numéro est
    ///   devant (« the lower numbers having highest priority », MSX2
    ///   Technical Handbook, ch. 4, § 5.3.1), N plans donnent N couleurs par
    ///   ligne ;
    /// - **OU** (bit CC, § 5.3.2, figure 4.68) : une ligne de plan à CC = 1
    ///   prend la priorité du plan « that has the higher priority than this
    ///   sprite and whose CC bit is "0" and that is nearest to this sprite
    ///   plane » ; là où ces plans se recouvrent, le VDP affiche le OU de
    ///   leurs codes, sans collision. Le premier plan de la pile a CC = 0,
    ///   les suivants CC = 1 : jusqu'à 2^N − 1 couleurs par ligne (4 plans :
    ///   15).
    ///
    /// Le VDP n'affiche que `per_line` sprites sur une ligne (« up to eight
    /// sprites can be displayed on a given horizontal line », § 5.3.1) ; les
    /// plans à CC = 1 en font partie (openMSX, `SpriteChecker::checkSprites2`,
    /// et `sprite-verify msx2-composite`). Un objet a donc `per_line` plans au
    /// plus, et `max_or` plans au plus en OU (codes de 4 bits : 4 plans
    /// donnent déjà les 15 couleurs).
    ///
    /// Grille × couches (ADR-075, [`CompositionRule::grid_tile`]) : l'image
    /// peut mesurer un multiple de 8×8 ; chaque plan est découpé en tuiles de
    /// 16×16 (ou de 8×8) et chaque tuile occupée est un sprite matériel avec
    /// sa propre table de couleurs par ligne (la décomposition par ligne se
    /// fait tuile par tuile). Les sprites sont numérotés case par case : un
    /// groupe OU est formé des tuiles d'une même case, plan de base (CC = 0)
    /// en tête, car un plan à CC = 1 se combine avec le plan à CC = 0 de
    /// numéro inférieur **le plus proche**. 32 sprites en tout et `per_line`
    /// tuiles occupées par rangée.
    V9938Planes {
        /// Sprites affichés au plus sur une ligne : 8.
        per_line: u8,
        /// Plans au plus d'un groupe OU : 4.
        max_or: u8,
    },
    /// ZX Spectrum Next : **sprites relatifs** (`sprite_core::LayerKind::
    /// NextAnchor` puis `NextRelative`). L'image composée, de 16×16 à
    /// 128×128 pixels par pas de 16, est découpée en tuiles de 16×16 ; chaque
    /// tuile de la pile est un sprite matériel. La première est l'**ancre**
    /// (sprite ordinaire), les suivantes des sprites **relatifs** (bits 7–6
    /// de l'attribut 4 à `01`) dont les X et Y de 8 bits sont des décalages
    /// **signés** par rapport à l'ancre (« signed offsets from the anchor's
    /// X,Y coordinate », wiki.specnext.dev/Sprites ; VHDL `sprites.vhd`,
    /// l. 760–773 : extension de signe sur 9 bits, −128 à 127). Le module
    /// garde les caractéristiques de la **dernière ancre rencontrée** dans
    /// l'ordre 0 → 127 (VHDL l. 924–948) : les relatifs suivent leur ancre.
    ///
    /// - `four_bit` : l'ancre décide du format de tout le groupe (bit H de
    ///   l'attribut 4, recopié dans les relatifs, VHDL l. 785–786). En 4 bits,
    ///   chaque tuile a son offset de palette : ses pixels doivent appartenir
    ///   à la tranche `16·offset … 16·offset + 15` de la palette des sprites,
    ///   et le quartet 3 (quartet bas de `$4B`) est transparent. En 8 bits,
    ///   une seule palette de 256 entrées, offset 0, octet `$E3` transparent.
    /// - type du groupe (bit T de l'ancre) : composite ou unifié ; en unifié,
    ///   la rotation, les miroirs et l'agrandissement de l'ancre transforment
    ///   aussi les décalages des relatifs (VHDL l. 760–786).
    /// - coût : un sprite par tuile, `max_sprites` (128) au plus. Le temps de
    ///   tracé d'une ligne est un budget de cycles à 28 MHz : 16 cycles par
    ///   sprite non agrandi, `16 × agrandissement horizontal` sinon (VHDL
    ///   l. 907–915), et au moins 100 sprites ×1 garantis par ligne (wiki).
    NextRelative {
        /// Groupe en 4 bits (motifs de 128 octets, offset par tuile) ; sinon
        /// 8 bits.
        four_bit: bool,
        /// Sprites matériels : 128.
        max_sprites: u8,
    },
    /// **Méta-sprite juxtaposé** (CPC Plus, Picocomputer 6502 ; ADR-060 ;
    /// colonnes de paires attachées de l'Amiga OCS/ECS, ADR-061, et AGA,
    /// ADR-063) : l'image composée
    /// est découpée en tuiles (`sprite_core::LayerKind::Tile`) aux positions
    /// adjacentes, chacune étant un sprite matériel ordinaire (sur l'Amiga,
    /// une paire attachée) du mode simple de la cible, placé à la position de
    /// l'objet plus celle de sa case. Les pixels sont des index de la palette du mode
    /// (0 transparent) ; les tuiles ne se recouvrent jamais, donc la priorité
    /// entre sprites ne change pas l'image. Aucune couleur n'est gagnée : la
    /// technique n'agrandit que l'objet. Géométrie, nombre de sprites et
    /// mode simple : voir [`TileTarget`].
    Tiles {
        /// Machine cible et réglage commun à toutes les tuiles.
        target: TileTarget,
    },
}

/// Cible d'un méta-sprite juxtaposé ([`CompositionRule::Tiles`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TileTarget {
    /// Amstrad CPC Plus / GX4000, sprites de l'ASIC (référence `cpc-asic`,
    /// *Arnold V Specs Revised*) : tuiles de 16×16 pixels (taille fixe d'un
    /// sprite), 16 sprites au plus en tout, 4 bits par pixel, valeur 0
    /// transparente, 15 couleurs **communes à tous les sprites** (`&6422`).
    /// Toutes les tuiles ont le même agrandissement (registre `&6004 + 8n` ;
    /// X ×`x_mag`, Y ×1 comme les modes simples `hw-sprite-x1/x2/x4`) : la
    /// tuile de case (c, l) est placée en `X + 16·x_mag·c` (X en pixels du
    /// mode 2) et `Y + 16·l` (Y en lignes). La priorité « sprite 0 > … >
    /// sprite 15 » ne joue pas, les tuiles ne se recouvrant pas. Aucune
    /// limite par ligne n'est documentée (vérifié dans cpcec : 16 sprites
    /// sur une même ligne sont tous affichés, `sprite-verify
    /// cpcplus-composite`).
    CpcPlus {
        /// Agrandissement horizontal commun : 1, 2 ou 4.
        x_mag: u8,
    },
    /// Picocomputer 6502, mode 5 **personnalisé** du VGA (référence
    /// `rp6502-vga`, `mode5_csprite_t`) : tuiles de 64×64 pixels au plus (la
    /// taille maximale d'un sprite personnalisé), celles de la dernière
    /// colonne et de la dernière ligne réduites au reste de l'image (multiple
    /// de 4) ; chaque tuile est une entrée du tableau des sprites en XRAM,
    /// avec sa largeur, sa hauteur et sa profondeur, et pointe sur la palette
    /// du sprite. Aucun nombre fixe de sprites ; la limite est un budget de
    /// cycles par ligne publié pour le RP6502-FPGA seulement (port.html,
    /// *Sprite Limits*), non appliqué par l'éditeur ni par RP6502-EMU.
    Rp6502 {
        /// Profondeur des tuiles : 1, 2, 4 ou 8 bits par pixel.
        bpp: u8,
    },
    /// Amiga, **paires de sprites attachés juxtaposées** (référence
    /// `amiga-hrm`, nœuds 00C3 à 00C6 du *Hardware Reference Manual* ;
    /// ADR-061 ; AGA : référence `amiga-aga`, ADR-063). Chaque tuile est une
    /// **colonne** de `width` pixels de large sur toute la hauteur de l'image
    /// ([`AMIGA_COLUMN_HEIGHT`] au plus) : une paire attachée (sprite pair
    /// `2k`, bits 0–1 de la couleur ; sprite impair `2k + 1`, bits 2–3 et bit
    /// ATTACH, bit 7 du second mot de contrôle), donc **deux** canaux DMA sur
    /// 8. Les paires possibles sont 0/1, 2/3, 4/5 et 6/7 (« sprite 1 to
    /// sprite 0 […] sprite 7 to sprite 6 », nœud 00C6) : 4 colonnes au plus.
    /// Les colonnes partagent la même table de 15 couleurs (« any or all of
    /// these attachments can be active during the same display field », même
    /// nœud) : registres 17–31 sur l'OCS/ECS ; sur l'AGA, registres
    /// `OSPRM × 16 + 1…15`, la banque OSPRM (bits 3–0 de `BPLCON4`) servant à
    /// **toutes** les paires attachées (spécification AA), 17–31 avec la
    /// valeur par défaut `BPLCON4 = $0011`. La colonne `c` est placée en
    /// `HSTART + width·c` (pixels basse résolution), toutes au même
    /// `VSTART`/`VSTOP`. Le plus petit numéro est devant (nœud 00C3), mais
    /// les colonnes ne se recouvrent pas : l'ordre ne change pas l'image
    /// (« placing two sprites next to each other », nœud 00C5, figure 4-12).
    ///
    /// Invariant : `width` vaut 16 sur l'OCS/ECS ; 16, 32 ou 64 sur l'AGA
    /// (`FMODE` bits 3–2 = `00`, `01`, `11`), largeur commune à tous les
    /// sprites de l'écran.
    AmigaAttached {
        /// Jeu de circuits : registres 12 bits de l'OCS/ECS ou 24 bits de
        /// l'AGA, mode simple de chaque colonne.
        chipset: AmigaChipset,
        /// Largeur d'une colonne en pixels basse résolution : 16 (OCS/ECS),
        /// 16, 32 ou 64 (AGA, `FMODE`).
        width: u8,
    },
}

/// Jeu de circuits d'une colonne attachée de l'Amiga
/// ([`TileTarget::AmigaAttached`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AmigaChipset {
    /// OCS/ECS : sprites de 16 pixels, registres 17–31 en 12 bits (machine
    /// `amiga-ocs`, mode simple `hw-sprite-attached`).
    Ocs,
    /// AGA : sprites de 16, 32 ou 64 pixels selon `FMODE`, registres
    /// `OSPRM × 16 + 1…15` en 24 bits (machine `amiga-aga`, modes simples
    /// `hw-sprite-attached-16/32/64`).
    Aga,
}

/// Hauteur d'une colonne attachée de l'Amiga ([`TileTarget::AmigaAttached`]) :
/// la hauteur maximale des modes à sprites matériels de l'éditeur (256 lignes,
/// écran PAL), donc une seule rangée de colonnes. Le matériel admet des
/// sprites plus hauts (VSTOP sur 9 bits, 10 sur l'AGA), non proposés.
pub const AMIGA_COLUMN_HEIGHT: u32 = 256;

impl TileTarget {
    /// Taille maximale d'une tuile, en pixels de l'image : 16×16 sur le CPC
    /// Plus, 64×64 sur le RP6502 ; colonne de `width` × 256 (toute la
    /// hauteur de l'image) sur l'Amiga (`width` = 16, 32 ou 64 sur l'AGA).
    pub fn tile_size(self) -> sprite_core::Size {
        match self {
            TileTarget::CpcPlus { .. } => sprite_core::Size::new(16, 16),
            TileTarget::Rp6502 { .. } => sprite_core::Size::new(64, 64),
            TileTarget::AmigaAttached { width, .. } => {
                sprite_core::Size::new(u32::from(width), AMIGA_COLUMN_HEIGHT)
            }
        }
    }

    /// Nombre de sprites matériels (canaux) de la machine (`None` : pas de
    /// nombre fixe, RP6502) : 16 sur le CPC Plus, 8 canaux DMA sur l'Amiga.
    pub fn max_sprites(self) -> Option<u8> {
        match self {
            TileTarget::CpcPlus { .. } => Some(16),
            TileTarget::Rp6502 { .. } => None,
            TileTarget::AmigaAttached { .. } => Some(8),
        }
    }

    /// Sprites matériels (canaux) occupés par une tuile : 2 pour une colonne
    /// attachée de l'Amiga (sprite pair + sprite impair), 1 ailleurs.
    pub fn sprites_per_tile(self) -> usize {
        match self {
            TileTarget::AmigaAttached { .. } => 2,
            TileTarget::CpcPlus { .. } | TileTarget::Rp6502 { .. } => 1,
        }
    }

    /// Nombre maximal de tuiles d'un objet : `max_sprites / sprites_per_tile`
    /// (16 sur le CPC Plus, 4 colonnes sur l'Amiga) ; `None` sans nombre fixe
    /// (RP6502).
    pub fn max_tiles(self) -> Option<usize> {
        self.max_sprites()
            .map(|n| usize::from(n) / self.sprites_per_tile())
    }

    /// Identifiant de la machine et du mode **simple** dont l'encodeur sert
    /// pour chaque tuile (Amiga AGA : `hw-sprite-attached-W`, `W` = largeur
    /// de la colonne).
    ///
    /// ```
    /// use sprite_hardware::model::{AmigaChipset, TileTarget};
    /// let aga = TileTarget::AmigaAttached { chipset: AmigaChipset::Aga, width: 64 };
    /// assert_eq!(aga.simple_mode(), ("amiga-aga", "hw-sprite-attached-64"));
    /// let ocs = TileTarget::AmigaAttached { chipset: AmigaChipset::Ocs, width: 16 };
    /// assert_eq!(ocs.simple_mode(), ("amiga-ocs", "hw-sprite-attached"));
    /// ```
    pub fn simple_mode(self) -> (&'static str, &'static str) {
        match self {
            TileTarget::CpcPlus { x_mag: 4 } => ("cpc-plus", "hw-sprite-x4"),
            TileTarget::CpcPlus { x_mag: 2 } => ("cpc-plus", "hw-sprite-x2"),
            TileTarget::CpcPlus { .. } => ("cpc-plus", "hw-sprite-x1"),
            TileTarget::Rp6502 { bpp: 1 } => ("rp6502", "hw-m5c-1bpp"),
            TileTarget::Rp6502 { bpp: 2 } => ("rp6502", "hw-m5c-2bpp"),
            TileTarget::Rp6502 { bpp: 4 } => ("rp6502", "hw-m5c-4bpp"),
            TileTarget::Rp6502 { .. } => ("rp6502", "hw-m5c-8bpp"),
            TileTarget::AmigaAttached {
                chipset: AmigaChipset::Ocs,
                ..
            } => ("amiga-ocs", "hw-sprite-attached"),
            TileTarget::AmigaAttached { width: 32, .. } => ("amiga-aga", "hw-sprite-attached-32"),
            TileTarget::AmigaAttached { width: 64, .. } => ("amiga-aga", "hw-sprite-attached-64"),
            TileTarget::AmigaAttached { .. } => ("amiga-aga", "hw-sprite-attached-16"),
        }
    }

    /// Plus grand index de l'image : 15 sur le CPC Plus et l'Amiga (registres
    /// 17–31 de l'OCS/ECS, `OSPRM × 16 + 1…15` de l'AGA), `2^bpp − 1` sur le
    /// RP6502.
    pub fn max_index(self) -> sprite_core::Px {
        match self {
            TileTarget::CpcPlus { .. } => 15,
            TileTarget::Rp6502 { bpp } => (1 << u32::from(bpp.min(8))) - 1,
            TileTarget::AmigaAttached { .. } => 15,
        }
    }
}

impl CompositionRule {
    /// Nombre maximal de couches d'un sprite composé (Amiga : 4 colonnes
    /// attachées, deux canaux chacune).
    pub fn max_layers(self) -> usize {
        match self {
            CompositionRule::C64MulticolorHires { max_sprites }
            | CompositionRule::PriorityOverlay { max_sprites, .. }
            | CompositionRule::NextRelative { max_sprites, .. } => usize::from(max_sprites),
            CompositionRule::V9938Planes { per_line, .. } => usize::from(per_line),
            CompositionRule::Tiles { target } => target
                .max_tiles()
                .unwrap_or(sprite_core::layers::MAX_LAYERS),
        }
    }

    /// Nombre de sprites matériels du VDP, pour le coût d'un objet : 8 au C64,
    /// 32 sur le TMS9918A et le V9938 (sprite mode 2 : 32 plans, *MSX2
    /// Technical Handbook*, ch. 4 § 5.3), 128 sur le Spectrum Next, 16 sur le
    /// CPC Plus, 8 canaux DMA sur l'Amiga. Diffère de [`Self::max_layers`] sur
    /// le V9938, où un objet n'a pas plus de plans que de sprites par ligne, et
    /// sur l'Amiga, où une colonne attachée occupe deux canaux
    /// ([`Self::sprites_per_layer`]). RP6502 (pas de nombre fixe) : la borne
    /// de sûreté `sprite_core::layers::MAX_LAYERS`.
    pub fn total_sprites(self) -> usize {
        match self {
            CompositionRule::C64MulticolorHires { max_sprites }
            | CompositionRule::PriorityOverlay { max_sprites, .. }
            | CompositionRule::NextRelative { max_sprites, .. } => usize::from(max_sprites),
            CompositionRule::V9938Planes { .. } => 32,
            CompositionRule::Tiles { target } => target
                .max_sprites()
                .map_or(sprite_core::layers::MAX_LAYERS, usize::from),
        }
    }

    /// Sprites matériels (canaux) occupés par **une** couche : 2 pour une
    /// colonne attachée de l'Amiga (paire pair + impair), 1 ailleurs.
    pub fn sprites_per_layer(self) -> usize {
        match self {
            CompositionRule::Tiles { target } => target.sprites_per_tile(),
            _ => 1,
        }
    }

    /// Plus grand index de la palette logique qui désigne une couche (au-delà,
    /// l'index est hors de la palette du mode et signalé par la validation
    /// des frames) : C64 `3 + 7` = 10, TMS9918A 32 ; V9938 15 (codes de
    /// couleur de la palette du VDP, répartis entre les plans par la
    /// décomposition) ; Spectrum Next 255 (index de la palette des sprites,
    /// répartis entre les tuiles selon leur position) ; méta-sprite
    /// juxtaposé : celui de la palette de la cible ([`TileTarget::max_index`]).
    ///
    /// ```
    /// use sprite_hardware::model::CompositionRule;
    /// assert_eq!(CompositionRule::C64MulticolorHires { max_sprites: 8 }.max_index(), 10);
    /// assert_eq!(CompositionRule::PriorityOverlay { max_sprites: 32, per_line: 4 }.max_index(), 32);
    /// assert_eq!(CompositionRule::V9938Planes { per_line: 8, max_or: 4 }.max_index(), 15);
    /// assert_eq!(CompositionRule::NextRelative { four_bit: true, max_sprites: 128 }.max_index(), 255);
    /// ```
    pub fn max_index(self) -> sprite_core::Px {
        match self {
            CompositionRule::C64MulticolorHires { max_sprites } => {
                sprite_core::LayerKind::C64_HIRES_BASE + sprite_core::Px::from(max_sprites) - 1
            }
            CompositionRule::PriorityOverlay { max_sprites, .. } => {
                sprite_core::Px::from(max_sprites)
            }
            CompositionRule::V9938Planes { .. } => 15,
            CompositionRule::NextRelative { .. } => 255,
            CompositionRule::Tiles { target } => target.max_index(),
        }
    }

    /// Vrai si les index de l'image composée désignent chacun **une** couche
    /// (C64, TMS9918A) ; faux pour le V9938, dont l'image est en codes de
    /// couleur répartis entre les plans par la décomposition, et pour le
    /// Spectrum Next, dont les couches sont des tuiles (position dans
    /// l'image).
    pub fn index_per_layer(self) -> bool {
        matches!(
            self,
            CompositionRule::C64MulticolorHires { .. } | CompositionRule::PriorityOverlay { .. }
        )
    }

    /// Vrai si les couches sont des **tuiles** de l'image (sprites relatifs
    /// du Spectrum Next, méta-sprites juxtaposés du CPC Plus et du RP6502,
    /// colonnes attachées de l'Amiga).
    pub fn is_tiled(self) -> bool {
        matches!(
            self,
            CompositionRule::NextRelative { .. } | CompositionRule::Tiles { .. }
        )
    }

    /// Taille maximale d'une tuile en pixels (16×16 sur le Spectrum Next et
    /// le CPC Plus, 64×64 sur le RP6502, colonne de 16 × 256 sur l'Amiga
    /// OCS/ECS, de 16, 32 ou 64 × 256 sur l'AGA) ; `None` pour les couches
    /// superposées.
    ///
    /// ```
    /// use sprite_core::Size;
    /// use sprite_hardware::model::{AmigaChipset, CompositionRule, TileTarget};
    /// let amiga = CompositionRule::Tiles {
    ///     target: TileTarget::AmigaAttached { chipset: AmigaChipset::Ocs, width: 16 },
    /// };
    /// assert_eq!(amiga.tile_size(), Some(Size::new(16, 256)));
    /// assert_eq!(amiga.max_layers(), 4);
    /// assert_eq!(amiga.total_sprites(), 8);
    /// assert_eq!(amiga.sprites_per_layer(), 2);
    /// // AGA, colonnes de 64 pixels (FMODE $C) : objet de 256 pixels au plus.
    /// let aga = CompositionRule::Tiles {
    ///     target: TileTarget::AmigaAttached { chipset: AmigaChipset::Aga, width: 64 },
    /// };
    /// assert_eq!(aga.tile_size(), Some(Size::new(64, 256)));
    /// assert_eq!(aga.max_layers(), 4);
    /// ```
    pub fn tile_size(self) -> Option<sprite_core::Size> {
        match self {
            CompositionRule::NextRelative { .. } => Some(sprite_core::Size::new(16, 16)),
            CompositionRule::Tiles { target } => Some(target.tile_size()),
            _ => None,
        }
    }

    /// Taille d'une tuile du modèle **grille × couches** pour une image de
    /// taille `size` (ADR-073, ADR-074, ADR-075), `None` pour les techniques qui ne
    /// l'emploient pas. Dans ce modèle, chaque couche superposée couvre
    /// **toute** l'image, découpée en tuiles de la taille d'un sprite matériel
    /// depuis le coin supérieur gauche : chaque tuile non vide d'une couche
    /// est un sprite matériel, placé à la position de l'objet plus
    /// `(largeur·col, hauteur·ligne)`, avec la couleur propre de la couche.
    /// Les numéros de sprites sont attribués couche par couche (de l'avant
    /// vers l'arrière), ce qui garde la priorité entre couches, sauf sur le
    /// V9938 où ils le sont case par case (voir `compose::grid_sprites`).
    ///
    /// - C64 : 24×21 pixels haute résolution quelle que soit l'image (la
    ///   couche multicolore y garde ses pixels doubles : 12×21 paires) ;
    /// - TMS9918A (MSX1, TI-99/4A) : la taille des sprites est un réglage
    ///   **global** du VDP (bit SI du registre 1 : 8×8 ou 16×16, MSX Red
    ///   Book, ch. 2, *Mode Register 1*) ; la tuile est de **16×16** quand
    ///   les deux dimensions de l'image sont multiples de 16 (moins de sprites
    ///   par ligne pour la même largeur), de **8×8** sinon. Une image de 8×8
    ///   ou de 16×16 est donc une seule tuile, comme avant la grille ;
    /// - V9938/V9958 (MSX2, MSX2+, turbo R, sprite mode 2, ADR-075) : même
    ///   règle que le TMS9918A (bit SI du registre 1, *V9938 Technical Data
    ///   Book*, registre R#1) ; chaque tuile d'un plan a en plus **sa propre**
    ///   table de couleurs par ligne (16 octets par sprite). Les numéros y
    ///   sont attribués **case par case** (puis plan par plan dans la case),
    ///   et non couche par couche, pour la règle du bit CC (voir
    ///   `compose::grid_sprites`).
    ///
    /// ```
    /// use sprite_core::Size;
    /// use sprite_hardware::model::CompositionRule;
    /// let c64 = CompositionRule::C64MulticolorHires { max_sprites: 8 };
    /// assert_eq!(c64.grid_tile(Size::new(48, 42)), Some(Size::new(24, 21)));
    /// let tms = CompositionRule::PriorityOverlay { max_sprites: 32, per_line: 4 };
    /// assert_eq!(tms.grid_tile(Size::new(32, 32)), Some(Size::new(16, 16)));
    /// assert_eq!(tms.grid_tile(Size::new(24, 16)), Some(Size::new(8, 8)));
    /// assert_eq!(tms.grid_tile(Size::new(8, 8)), Some(Size::new(8, 8)));
    /// let v9938 = CompositionRule::V9938Planes { per_line: 8, max_or: 4 };
    /// assert_eq!(v9938.grid_tile(Size::new(64, 16)), Some(Size::new(16, 16)));
    /// assert_eq!(v9938.grid_tile(Size::new(16, 16)), Some(Size::new(16, 16)));
    /// assert_eq!(v9938.grid_tile(Size::new(24, 8)), Some(Size::new(8, 8)));
    /// ```
    pub fn grid_tile(self, size: sprite_core::Size) -> Option<sprite_core::Size> {
        match self {
            CompositionRule::C64MulticolorHires { .. } => Some(sprite_core::Size::new(24, 21)),
            CompositionRule::PriorityOverlay { .. } | CompositionRule::V9938Planes { .. } => {
                let side = if size.width.is_multiple_of(16) && size.height.is_multiple_of(16) {
                    16
                } else {
                    8
                };
                Some(sprite_core::Size::new(side, side))
            }
            CompositionRule::NextRelative { .. } | CompositionRule::Tiles { .. } => None,
        }
    }

    /// Vrai si une image de taille `size` est une grille de **plusieurs**
    /// tuiles ([`CompositionRule::grid_tile`]) : ses sprites matériels sont
    /// alors les tuiles occupées des couches, et non une couche entière.
    ///
    /// ```
    /// use sprite_core::Size;
    /// use sprite_hardware::model::CompositionRule;
    /// let tms = CompositionRule::PriorityOverlay { max_sprites: 32, per_line: 4 };
    /// assert!(!tms.is_multi_tile(Size::new(16, 16)));
    /// assert!(tms.is_multi_tile(Size::new(32, 16)));
    /// ```
    pub fn is_multi_tile(self, size: sprite_core::Size) -> bool {
        self.grid_tile(size).is_some_and(|t| t != size)
    }

    /// Vrai si la technique admet ce type de couche (une couche C64 dans un
    /// mode TMS9918A, par exemple, est refusée par la validation).
    pub fn admits(self, kind: sprite_core::LayerKind) -> bool {
        use sprite_core::LayerKind;
        match self {
            CompositionRule::C64MulticolorHires { .. } => {
                matches!(kind, LayerKind::C64Multicolor | LayerKind::C64Hires { .. })
            }
            CompositionRule::PriorityOverlay { .. } => matches!(kind, LayerKind::TmsPlane { .. }),
            CompositionRule::V9938Planes { .. } => matches!(kind, LayerKind::V9938Plane { .. }),
            CompositionRule::NextRelative { .. } => {
                matches!(
                    kind,
                    LayerKind::NextAnchor { .. } | LayerKind::NextRelative { .. }
                )
            }
            CompositionRule::Tiles { .. } => matches!(kind, LayerKind::Tile { .. }),
        }
    }

    /// Sprites affichés au plus sur une ligne, si la technique le limite
    /// **au sein de l'objet composé** (TMS9918A : 4 ; V9938 : 8, autant que
    /// de plans admis) ; `None` sinon (VIC-II : 8 sprites par ligne, autant
    /// que de couches possibles ; Spectrum Next : 8 tuiles au plus sur une
    /// ligne de l'objet, pour au moins 100 sprites ×1 par ligne ; CPC Plus :
    /// aucune limite documentée ni constatée ; RP6502 : budget de cycles non
    /// modélisé).
    pub fn per_line(self) -> Option<usize> {
        match self {
            CompositionRule::C64MulticolorHires { .. }
            | CompositionRule::NextRelative { .. }
            | CompositionRule::Tiles { .. } => None,
            CompositionRule::PriorityOverlay { per_line, .. }
            | CompositionRule::V9938Planes { per_line, .. } => Some(usize::from(per_line)),
        }
    }
}

impl ModeProfile {
    /// Taille des blocs d'attributs de l'écran (première contrainte de bloc),
    /// `None` si le mode n'a pas de contrainte locale de couleur.
    pub fn attribute_block(&self) -> Option<Size> {
        self.constraints.iter().find_map(|c| match c {
            Constraint::SpectrumAttributes => Some(Size::new(8, 8)),
            Constraint::ColorsPerBlock { block, .. }
            | Constraint::BrightHalves { block }
            | Constraint::SharedColorsPerBlock { block, .. } => Some(*block),
            Constraint::YjkGroups | Constraint::YjkPalette => Some(Size::new(4, 1)),
            Constraint::UniformBlockMask { block } => Some(*block),
            Constraint::Ef9345Characters { kind, .. } => Some(kind.cell()),
            Constraint::Mosaic(layout) => Some(layout.cell),
            Constraint::ColorsPerSpriteLine { .. }
            | Constraint::HoldAndModify(_)
            | Constraint::AppleHgrGroups
            | Constraint::LinePalette { .. }
            | Constraint::FillMode
            | Constraint::Shr640Columns => None,
        })
    }

    /// Vrai pour le mode remplissage de l'Apple IIGS.
    pub fn fill_mode(&self) -> bool {
        self.constraints.contains(&Constraint::FillMode)
    }

    /// Entrées par palette d'un mode à palette par ligne (Apple IIGS).
    pub fn line_palette(&self) -> Option<u8> {
        self.constraints.iter().find_map(|c| match c {
            Constraint::LinePalette { bank } => Some(*bank),
            _ => None,
        })
    }

    /// Variante Hold-And-Modify du mode, s'il en a une.
    pub fn ham(&self) -> Option<crate::ham::HamMode> {
        self.constraints.iter().find_map(|c| match c {
            Constraint::HoldAndModify(m) => Some(*m),
            _ => None,
        })
    }

    /// Palette physique des **entrées de palette d'un mode direct** (registres
    /// de base Hold-And-Modify, palette de SCREEN 10/11), et leur nombre
    /// maximal ; `None` pour un mode indexé ou un mode direct sans palette.
    pub fn base_palette(&self) -> Option<(PhysicalPalette, usize)> {
        if let Some(ham) = self.ham() {
            return Some((self.color.physical(), ham.base_entries()));
        }
        self.constraints
            .contains(&Constraint::YjkPalette)
            .then_some((
                PhysicalPalette::Rgb {
                    r_bits: 3,
                    g_bits: 3,
                    b_bits: 3,
                },
                16,
            ))
    }

    /// Contrainte de blocs de l'écran (attributs), s'il y en a une.
    ///
    /// Hold-And-Modify n'en est pas une : sa règle porte sur le voisin de
    /// gauche de chaque pixel, à l'intérieur du sprite. SCREEN 10/11
    /// (`YjkPalette`) non plus : la règle dépend de la palette de chaque
    /// sprite, et les scènes ne la vérifient pas (limite documentée).
    pub fn screen_constraint(&self) -> Option<Constraint> {
        self.constraints.iter().copied().find(|c| {
            !matches!(
                c,
                Constraint::ColorsPerSpriteLine { .. }
                    | Constraint::HoldAndModify(_)
                    | Constraint::AppleHgrGroups
                    | Constraint::YjkPalette
                    | Constraint::FillMode
                    | Constraint::Shr640Columns
                    | Constraint::Ef9345Characters { .. }
                    | Constraint::Mosaic(_)
            )
        })
    }
}

/// Mode mentionné dans le cahier mais non encore spécifié.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedMode {
    /// Libellé.
    pub name: &'static str,
    /// Formulation du cahier d'inception (non vérifiée).
    pub inception_claim: &'static str,
    /// Remarque de vérification (correction connue, doute…).
    pub remark: &'static str,
}

/// Profil de machine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MachineProfile {
    /// Identifiant stable.
    pub id: &'static str,
    /// Nom affiché.
    pub name: &'static str,
    /// Famille (regroupement dans l'interface).
    pub family: &'static str,
    /// Modèles/révisions couverts.
    pub models: &'static [&'static str],
    /// Modes spécifiés (éditables ou non).
    pub modes: &'static [ModeProfile],
    /// Modes seulement prévus.
    pub planned: &'static [PlannedMode],
    /// Remarques.
    pub notes: &'static str,
}

impl MachineProfile {
    /// Niveau de prise en charge le plus élevé parmi les modes.
    pub fn support(&self) -> SupportLevel {
        self.modes
            .iter()
            .map(|m| m.support)
            .max()
            .unwrap_or(SupportLevel::Planned)
    }

    /// Recherche un mode par identifiant.
    pub fn mode(&self, id: &str) -> Option<&'static ModeProfile> {
        self.modes.iter().find(|m| m.id == id)
    }
}

/// Valeur de pixel d'un sprite neuf : transparent si le mode le permet
/// (index transparent, alpha nul), sinon index 0 (1 en mode remplissage)
/// ou noir opaque.
pub fn default_fill(mode: &ModeProfile) -> sprite_core::Px {
    match (mode.color, mode.transparency) {
        (_, Transparency::Index(t)) => t,
        (ColorModel::Direct { .. }, Transparency::Alpha) => Rgba8::TRANSPARENT.to_u32(),
        (ColorModel::Direct { .. }, _) => Rgba8::BLACK.to_u32(),
        // Remplissage (IIGS) : l'index 0 répète le point de gauche, il ne
        // peut pas commencer une ligne ; une frame neuve prend l'index 1.
        (ColorModel::Indexed { .. }, _) if mode.fill_mode() => 1,
        (ColorModel::Indexed { .. }, _) => 0,
    }
}

/// Construit une palette logique par défaut d'un mode.
pub fn default_palette(mode: &ModeProfile) -> sprite_core::Palette {
    sprite_core::Palette::new(
        t("Palette 1"),
        mode.default_palette.iter().map(|&c| HwColor(c)).collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_levels_roundtrip() {
        let p = PhysicalPalette::Rgb {
            r_bits: 4,
            g_bits: 4,
            b_bits: 4,
        };
        assert_eq!(p.len(), 4096);
        assert_eq!(p.to_rgba(HwColor(0xF80)), Some(Rgba8::rgb(255, 136, 0)));
        assert_eq!(p.nearest(Rgba8::rgb(255, 136, 0)), HwColor(0xF80));
        assert_eq!(p.to_rgba(HwColor(0x1000)), None);
        assert_eq!(p.describe(HwColor(0xF80)), "$F80");
        for c in [0u32, 0x123, 0xFFF, 0xA5C] {
            let rgb = p.to_rgba(HwColor(c)).unwrap();
            assert_eq!(p.nearest(rgb), HwColor(c));
        }
    }

    #[test]
    fn native_levels_roundtrip_and_bounds() {
        let p = PhysicalPalette::Rgb {
            r_bits: 3,
            g_bits: 3,
            b_bits: 2,
        };
        for c in 0..p.len() as u32 {
            let l = p.levels(HwColor(c)).unwrap();
            assert_eq!(p.from_levels(l), Some(HwColor(c)));
        }
        assert_eq!(p.levels(HwColor(0xE3)), Some([7, 0, 3]));
        assert_eq!(p.levels(HwColor(256)), None);
        assert_eq!(p.from_levels([8, 0, 0]), None);
        assert_eq!(p.from_levels([0, 0, 4]), None);
        let fixed = PhysicalPalette::Fixed(&[]);
        assert_eq!(fixed.rgb_bits(), None);
        assert_eq!(fixed.levels(HwColor(0)), None);
        assert_eq!(fixed.from_levels([0, 0, 0]), None);
    }

    #[test]
    fn size_rules() {
        let r = SizeRule::Aligned {
            width_multiple: 8,
            max: Size::new(256, 192),
        };
        assert!(r.accepts(Size::new(16, 5)));
        assert!(!r.accepts(Size::new(12, 5)));
        assert!(!r.accepts(Size::new(264, 5)));
        assert!(SizeRule::Fixed(Size::new(24, 21)).accepts(Size::new(24, 21)));
        assert!(!SizeRule::Fixed(Size::new(24, 21)).accepts(Size::new(24, 20)));
        let g = SizeRule::TileMultiple {
            tile: Size::new(24, 21),
            large_tile: None,
            max: Size::new(192, 168),
            max_tiles: 8,
            max_per_row: 8,
        };
        assert!(g.accepts(Size::new(192, 168)));
        assert!(g.accepts(Size::new(72, 63)));
        assert!(!g.accepts(Size::new(24, 20)));
        assert!(!g.accepts(Size::new(0, 21)));
        assert!(!g.accepts(Size::new(24, 189)));
        assert_eq!(
            g.describe(),
            "multiple de 24×21 (une tuile par sprite matériel), max 192×168"
        );
    }

    #[test]
    fn levels() {
        assert_eq!(expand_level(0, 3), 0);
        assert_eq!(expand_level(7, 3), 255);
        assert_eq!(expand_level(31, 5), 255);
        assert_eq!(reduce_level(255, 5), 31);
        assert_eq!(reduce_level(0, 6), 0);
    }
}
