//! Validateur de contraintes matérielles.
//!
//! Le validateur ne modifie jamais le projet. Il produit des [`Diagnostic`]
//! avec une **localisation stable** (sprite, animation, frame, bloc, entrée
//! de palette), une [`Severity`], un code stable (pour les tests et la
//! documentation) et, si possible, une suggestion de réparation.
//!
//! Règle d'export : un projet comportant au moins un diagnostic de sévérité
//! [`Severity::Error`] ne peut pas être exporté dans un format natif.
//!
//! Hypothèse de placement : les contraintes par bloc sont évaluées avec le
//! sprite **aligné sur la grille des blocs** (coin supérieur gauche du sprite
//! sur une frontière de bloc). Le placement non aligné relève de la
//! validation de scène.

use crate::catalog::find_mode;
use crate::context::ColorContext;
use crate::model::{ColorModel, Constraint, ModeProfile, PaletteRule, SlotRole};
use crate::profiles::spectrum;
use sprite_core::{
    Frame, HwColor, Palette, Point, Project, Px, Rect, Rgba8, Size, SpriteRef, Transparency,
};
use sprite_i18n::{t, tr};
use std::collections::BTreeMap;
use std::fmt;

/// Gravité d'un diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Information.
    Info,
    /// Avertissement : export possible, résultat peut-être inattendu.
    Warning,
    /// Erreur : les données ne sont pas représentables sur la cible.
    Error,
}

impl Severity {
    /// Libellé, traduit dans la langue courante.
    pub fn label(self) -> &'static str {
        match self {
            Severity::Info => t("info"),
            Severity::Warning => t("avertissement"),
            Severity::Error => t("erreur"),
        }
    }
}

/// Localisation d'un diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Location {
    /// Sprite concerné.
    pub sprite: Option<SpriteRef>,
    /// Animation.
    pub anim: Option<usize>,
    /// Frame.
    pub frame: Option<usize>,
    /// Zone de pixels (bloc d'attributs, pixel…), en coordonnées du sprite.
    pub region: Option<Rect>,
    /// Palette.
    pub palette: Option<usize>,
    /// Entrée de palette.
    pub palette_entry: Option<usize>,
    /// Scène (la zone `region` est alors en coordonnées de la scène).
    pub scene: Option<usize>,
    /// Placement dans la scène.
    pub placement: Option<usize>,
}

impl Location {
    /// Description lisible, avec les noms tirés du projet si fourni.
    pub fn describe(&self, project: Option<&Project>) -> String {
        let mut parts = Vec::new();
        if let Some(sc) = self.scene {
            parts.push(match project.and_then(|p| p.scenes.get(sc)) {
                Some(s) => tr!("scène « {} »", s.name),
                None => tr!("scène #{}", sc + 1),
            });
            if let Some(pl) = self.placement {
                parts.push(tr!("placement {}", pl + 1));
            }
        }
        if let Some(s) = self.sprite {
            parts.push(match project.and_then(|p| p.sprite(s).ok()) {
                Some(sp) => tr!("sprite « {} »", sp.name),
                None => tr!("sprite #{}", s.sprite),
            });
            if let Some(a) = self.anim {
                parts.push(match project.and_then(|p| p.animation(s.anim(a)).ok()) {
                    Some(an) => tr!("animation « {} »", an.name),
                    None => tr!("animation #{a}"),
                });
            }
        }
        if let Some(f) = self.frame {
            parts.push(tr!("frame {}", f + 1));
        }
        if let Some(r) = self.region {
            if r.width == 1 && r.height == 1 {
                parts.push(tr!("pixel ({}, {})", r.x, r.y));
            } else {
                parts.push(tr!(
                    "zone ({}, {})–({}, {})",
                    r.x,
                    r.y,
                    r.right() - 1,
                    r.bottom() - 1
                ));
            }
        }
        if let Some(p) = self.palette {
            parts.push(tr!("palette {}", p + 1));
        }
        if let Some(e) = self.palette_entry {
            parts.push(tr!("entrée {e}"));
        }
        parts.join(", ")
    }
}

/// Diagnostic produit par le validateur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Gravité.
    pub severity: Severity,
    /// Code stable (ex. `"spectrum.attr.colors"`).
    pub code: &'static str,
    /// Message, dans la langue courante au moment du diagnostic.
    pub message: String,
    /// Suggestion de réparation.
    pub suggestion: Option<String>,
    /// Localisation.
    pub location: Location,
}

impl Diagnostic {
    /// Vrai si ce diagnostic est **couvert** par `other` : même code, même
    /// localisation hors zone, et zone de `self` incluse dans celle de
    /// `other` (ou diagnostics identiques s'ils n'ont pas de zone).
    ///
    /// C'est la règle du mode strict : une modification n'est refusée que si
    /// elle fait apparaître une erreur couverte par aucune erreur existante.
    /// Un diagnostic de ligne ou de bloc dont le message change (nombre de
    /// pixels ou de couleurs) sans sortir de la zone déjà signalée n'est pas
    /// une erreur nouvelle : on peut ainsi corriger progressivement une
    /// ligne Hold-And-Modify ou un bloc d'attributs déjà fautifs.
    pub fn covered_by(&self, other: &Diagnostic) -> bool {
        let (a, b) = (&self.location, &other.location);
        let same_place = Location { region: None, ..*a } == Location { region: None, ..*b };
        self.code == other.code
            && same_place
            && match (a.region, b.region) {
                (Some(r), Some(o)) => {
                    r.x >= o.x && r.y >= o.y && r.right() <= o.right() && r.bottom() <= o.bottom()
                }
                (None, None) => self == other,
                _ => false,
            }
    }
}

/// Erreurs de `after` qui ne sont couvertes par aucune erreur de `before`
/// (voir [`Diagnostic::covered_by`]) : ce qu'une modification a ajouté.
pub fn new_errors<'a>(before: &[Diagnostic], after: &'a [Diagnostic]) -> Vec<&'a Diagnostic> {
    after
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .filter(|d| {
            !before
                .iter()
                .any(|o| o.severity == Severity::Error && d.covered_by(o))
        })
        .collect()
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.severity.label(), self.message)?;
        if let Some(s) = &self.suggestion {
            write!(f, " — {s}")?;
        }
        Ok(())
    }
}

pub(crate) fn diag(
    severity: Severity,
    code: &'static str,
    message: impl Into<String>,
    suggestion: Option<&str>,
    location: Location,
) -> Diagnostic {
    Diagnostic {
        severity,
        code,
        message: message.into(),
        suggestion: suggestion.map(str::to_owned),
        location,
    }
}

/// Résultat d'une validation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Diagnostics dans un ordre stable.
    pub diagnostics: Vec<Diagnostic>,
}

impl Report {
    /// Nombre d'erreurs.
    pub fn error_count(&self) -> usize {
        self.count(Severity::Error)
    }

    /// Nombre de diagnostics d'une gravité.
    pub fn count(&self, s: Severity) -> usize {
        self.diagnostics.iter().filter(|d| d.severity == s).count()
    }

    /// Vrai si au moins une erreur est présente (scènes comprises).
    pub fn has_errors(&self) -> bool {
        self.error_count() > 0
    }

    /// Erreurs portant sur les données des sprites (hors scènes) : ce sont
    /// elles qui empêchent un export natif. Une scène non conforme est
    /// signalée sans bloquer l'export des sprites.
    pub fn data_errors(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error && d.location.scene.is_none())
    }

    /// Diagnostics d'une frame précise.
    pub fn for_frame(
        &self,
        sprite: SpriteRef,
        anim: usize,
        frame: usize,
    ) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics.iter().filter(move |d| {
            d.location.sprite == Some(sprite)
                && d.location.anim == Some(anim)
                && d.location.frame == Some(frame)
        })
    }
}

/// Valide un projet entier contre son mode cible.
pub fn validate_project(project: &Project) -> Report {
    let mut out = Vec::new();
    if let Err(e) = project.check() {
        out.push(diag(
            Severity::Error,
            "project.structure",
            e.to_string(),
            None,
            Location::default(),
        ));
        return Report { diagnostics: out };
    }
    let Some((machine, mode)) = find_mode(&project.machine, &project.mode) else {
        out.push(diag(
            Severity::Error,
            "project.unknown-mode",
            tr!(
                "machine/mode inconnus : {}/{}",
                project.machine,
                project.mode
            ),
            Some(t(
                "choisir un mode du catalogue (commande « profiles » de la CLI)",
            )),
            Location::default(),
        ));
        return Report { diagnostics: out };
    };
    if !mode.support.is_editable() {
        out.push(diag(
            Severity::Error,
            "project.mode-not-editable",
            tr!(
                "le mode {} / {} est au statut « {} »",
                t(machine.name),
                t(mode.name),
                mode.support.label()
            ),
            None,
            Location::default(),
        ));
    }
    for (i, pal) in project.palettes.iter().enumerate() {
        out.extend(validate_palette(mode, pal, i));
    }
    for (sref, _) in project.sprites() {
        out.extend(validate_sprite(mode, project, sref));
    }
    // Sprites matériels : une seule palette dans le circuit vidéo.
    if mode.kind == crate::model::SpriteKind::Hardware {
        let mut used: Vec<usize> = project.sprites().map(|(_, s)| s.palette).collect();
        used.sort_unstable();
        used.dedup();
        if used.len() > 1 {
            out.push(diag(
                Severity::Warning,
                "project.multiple-palettes",
                tr!("{} palettes logiques utilisées alors que le circuit vidéo n'a qu'un jeu de registres de couleur",
                    used.len()
                ),
                Some(t("utiliser une seule palette ; les exports n'écrivent que celle du premier sprite")),
                Location::default(),
            ));
        }
    }
    // Registres communs à l'écran (multicolore du TED : $FF15, $FF16 ;
    // Hector HR : les quatre registres) : un seul jeu pour tous les sprites
    // affichés.
    let shared_registers = match mode.color {
        ColorModel::Indexed {
            rule: PaletteRule::SharedThenFixed { shared, .. },
            ..
        } => Some(shared),
        ColorModel::Indexed {
            rule: PaletteRule::Slots(slots),
            ..
        } => Some(slots.len() as u8),
        ColorModel::Indexed {
            rule: PaletteRule::Gtia(crate::model::GtiaPalette::HiresLuma),
            ..
        } => Some(2),
        _ => None,
    };
    if let Some(shared) = shared_registers {
        let mut used: Vec<usize> = project.sprites().map(|(_, s)| s.palette).collect();
        used.sort_unstable();
        used.dedup();
        let heads: Vec<&[HwColor]> = used
            .iter()
            .filter_map(|&i| project.palettes.get(i))
            .map(|p| &p.entries[..p.entries.len().min(usize::from(shared))])
            .collect();
        if heads.windows(2).any(|w| w[0] != w[1]) {
            out.push(diag(
                Severity::Warning,
                "palette.shared-mismatch",
                tr!(
                    "les palettes des sprites n'ont pas les mêmes couleurs communes (entrées 0 à {}) alors que l'écran n'a qu'un jeu de ces registres",
                    shared.saturating_sub(1)
                ),
                Some(t(
                    "employer une seule palette, ou les mêmes couleurs dans ces entrées ; les exports écrivent les registres de la palette de chaque sprite, le programme d'exemple ceux du premier",
                )),
                Location::default(),
            ));
        }
    }
    for i in 0..project.scenes.len() {
        out.extend(crate::scene::validate_scene(project, i));
    }
    if mode.limits.is_some_and(|l| l.uniform_size) {
        // Grille × couches (ADR-074) : c'est la taille des **tuiles** (des
        // sprites matériels) qui est un réglage global, pas celle des images.
        if mode
            .composition
            .is_some_and(|r| project.sprites().any(|(_, s)| r.is_multi_tile(s.size)))
        {
            let mut tiles = project
                .sprites()
                .map(|(_, s)| (s, hardware_sprite_size(mode, s.size)));
            if let Some((first, tile)) = tiles.next()
                && let Some((other, other_tile)) = tiles.find(|&(_, t)| t != tile)
            {
                out.push(diag(
                    Severity::Error,
                    "project.uniform-size",
                    tr!("taille des sprites matériels commune à tout l'écran (réglage global) : « {} » ({}×{}) emploie des sprites de {}×{}, « {} » ({}×{}) des sprites de {}×{}",
                        first.name, first.size.width, first.size.height, tile.width, tile.height,
                        other.name, other.size.width, other.size.height, other_tile.width, other_tile.height
                    ),
                    Some(t("donner à toutes les images des dimensions multiples de 16 (sprites de 16×16) ou en garder une non multiple de 16 partout (sprites de 8×8)")),
                    Location::default(),
                ));
            }
        } else {
            let mut sizes = project.sprites().map(|(_, s)| s.size);
            if let Some(first) = sizes.next()
                && sizes.any(|s| s != first)
            {
                out.push(diag(
                    Severity::Error,
                    "project.uniform-size",
                    tr!("tous les sprites doivent avoir la même taille sur ce matériel (réglage global) ; le premier mesure {}×{}",
                        first.width, first.height
                    ),
                    Some(t("redimensionner les sprites à une taille commune")),
                    Location::default(),
                ));
            }
        }
    }
    Report { diagnostics: out }
}

/// Taille des **sprites matériels** d'une image de taille `size` dans `mode` :
/// la tuile d'une grille × couches (`CompositionRule::grid_tile`, ADR-073 et
/// ADR-074), sinon l'image elle-même. C'est elle que fixent les réglages
/// globaux de taille (registre 1 du TMS9918A).
///
/// ```
/// use sprite_core::Size;
/// use sprite_hardware::{find_mode, validate::hardware_sprite_size};
/// let (_, m) = find_mode("msx1", "hw-composite").unwrap();
/// assert_eq!(hardware_sprite_size(m, Size::new(32, 48)), Size::new(16, 16));
/// assert_eq!(hardware_sprite_size(m, Size::new(24, 16)), Size::new(8, 8));
/// let (_, s) = find_mode("msx1", "hw-sprite").unwrap();
/// assert_eq!(hardware_sprite_size(s, Size::new(8, 8)), Size::new(8, 8));
/// ```
pub fn hardware_sprite_size(mode: &ModeProfile, size: Size) -> Size {
    mode.composition
        .and_then(|r| r.grid_tile(size))
        .unwrap_or(size)
}

/// Valide une palette logique.
pub fn validate_palette(mode: &ModeProfile, palette: &Palette, index: usize) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let loc = Location {
        palette: Some(index),
        ..Location::default()
    };
    let ColorModel::Indexed {
        physical,
        max_entries,
        rule,
    } = mode.color
    else {
        if let Some(ham) = mode.ham() {
            out.extend(validate_ham_base(mode, ham, palette, loc));
        }
        return out;
    };
    if palette.len() > max_entries {
        out.push(diag(
            Severity::Error,
            "palette.too-many",
            tr!(
                "{} entrées pour {} couleurs simultanées au maximum",
                palette.len(),
                max_entries
            ),
            Some(t(
                "supprimer des entrées ou convertir les pixels (mode assisté)",
            )),
            loc,
        ));
    }
    for (e, &c) in palette.entries.iter().enumerate() {
        if !physical.contains(c) {
            out.push(diag(
                Severity::Error,
                "palette.not-physical",
                tr!("le code couleur {} n'existe pas sur cette machine", c.0),
                Some(t("choisir une couleur de la palette physique")),
                Location {
                    palette_entry: Some(e),
                    ..loc
                },
            ));
        }
    }
    match rule {
        PaletteRule::Fixed(fixed) => {
            let codes: Vec<u32> = palette.entries.iter().map(|c| c.0).collect();
            if codes != fixed {
                out.push(diag(
                    Severity::Error,
                    "palette.fixed",
                    t("la palette de ce mode est imposée par le matériel et a été modifiée"),
                    Some(t("rétablir la palette par défaut du mode")),
                    loc,
                ));
            }
        }
        PaletteRule::Roles(roles) => {
            // Couleur physique transparente (code 0 du TMS9918) dans une entrée
            // affichée : le sprite serait invisible.
            for (e, &c) in palette.entries.iter().enumerate() {
                if roles.get(e).is_some_and(|r| *r != SlotRole::Transparent)
                    && is_invisible(physical, c)
                {
                    out.push(diag(
                        Severity::Warning,
                        "palette.invisible-colour",
                        tr!("l'entrée {e} utilise la couleur « transparent » du circuit : ces pixels seront invisibles"),
                        Some(t("choisir une couleur visible (1–15)")),
                        Location {
                            palette_entry: Some(e),
                            ..loc
                        },
                    ));
                }
            }
            if palette.len() != roles.len() {
                out.push(diag(
                    Severity::Error,
                    "palette.roles",
                    tr!(
                        "ce mode attend exactement {} entrées ({})",
                        roles.len(),
                        roles
                            .iter()
                            .map(|r| r.label())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    Some(t("rétablir la palette par défaut du mode")),
                    loc,
                ));
            }
        }
        PaletteRule::NickFixBias => {
            let codes: Vec<u32> = palette.entries.iter().map(|c| c.0).collect();
            if codes.len() > 8 && crate::profiles::enterprise::fixbias(&codes).is_none() {
                let message = if codes.len() < 16 {
                    tr!(
                        "{} entrées : au-delà de 8, les entrées 8 à 15 doivent toutes exister et former un bloc FIXBIAS (8 couleurs consécutives, 8 × FIXBIAS à 8 × FIXBIAS + 7 en octets de couleur, communes à tout l'écran)",
                        codes.len()
                    )
                } else {
                    t("les entrées 8 à 15 ne forment pas un bloc FIXBIAS : en 16 couleurs, Nick les prend dans 8 couleurs consécutives (8 × FIXBIAS à 8 × FIXBIAS + 7, octets de couleur), communes à tout l'écran").to_owned()
                };
                out.push(diag(
                    Severity::Error,
                    "palette.fixbias",
                    message,
                    Some(t("choisir pour l'entrée 8 la couleur de base du bloc, puis ses 7 variantes (bits de poids fort de R, V, B), ou rétablir la palette par défaut")),
                    Location {
                        palette_entry: Some(8),
                        ..loc
                    },
                ));
            }
        }
        PaletteRule::HalfBrite => {
            let bad = palette.entries.iter().enumerate().skip(32).find(|&(e, c)| {
                palette
                    .entries
                    .get(e - 32)
                    .is_none_or(|b| c.0 != crate::profiles::amiga::half_brite(b.0))
            });
            if let Some((e, &c)) = bad {
                let base = palette.entries[e - 32];
                out.push(diag(
                    Severity::Error,
                    "palette.half-brite",
                    tr!("l'entrée {e} ({}) n'est pas la demi-teinte de l'entrée {} ({} → {}) : en Extra Half-Brite, Denise calcule les index 32–63 en divisant par deux chaque composante des registres 0–31, sans registre propre",
                        physical.describe(c),
                        e - 32,
                        physical.describe(base),
                        physical.describe(HwColor(crate::profiles::amiga::half_brite(base.0)))
                    ),
                    Some(t("modifier l'entrée de base (0–31) : l'éditeur recalcule sa demi-teinte ; ou rétablir la palette par défaut")),
                    Location {
                        palette_entry: Some(e),
                        ..loc
                    },
                ));
            }
        }
        PaletteRule::BackgroundAndSet(sets) => {
            if rule.color_set(&palette.entries).is_none() {
                let list = sets
                    .iter()
                    .map(|s| {
                        format!(
                            "{} : {}",
                            t(s.name),
                            s.codes
                                .iter()
                                .map(|&c| physical.describe(HwColor(c)))
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" ; ");
                let message = if palette.len() != sets.first().map_or(0, |s| s.codes.len()) + 1 {
                    tr!(
                        "{} entrées : ce mode attend exactement {} entrées, le fond (entrée 0) puis l'un des jeux de couleurs fixes ({list})",
                        palette.len(),
                        sets.first().map_or(0, |s| s.codes.len()) + 1
                    )
                } else {
                    tr!(
                        "les entrées 1 et suivantes ne forment aucun des jeux de couleurs fixes du matériel, dans l'ordre des valeurs de pixel ({list})"
                    )
                };
                out.push(diag(
                    Severity::Error,
                    "palette.color-set",
                    message,
                    Some(t("choisir un jeu dans la liste « Palette du mode » du panneau des couleurs (le fond reste libre), ou rétablir la palette par défaut")),
                    Location {
                        palette_entry: Some(1),
                        ..loc
                    },
                ));
            }
        }
        PaletteRule::SharedThenFixed { shared, fixed } => {
            let shared = usize::from(shared);
            let codes: Vec<u32> = palette.entries.iter().map(|c| c.0).collect();
            if codes.len() != shared + fixed.len() || codes[shared..] != *fixed {
                out.push(diag(
                    Severity::Error,
                    "palette.shared-fixed",
                    tr!(
                        "{} entrées : ce mode attend {shared} entrées libres (registres communs à l'écran) puis les {} couleurs imposées du matériel, dans l'ordre",
                        codes.len(),
                        fixed.len()
                    ),
                    Some(t(
                        "ne modifier que les entrées des registres communs, ou rétablir la palette par défaut",
                    )),
                    Location {
                        palette_entry: Some(shared),
                        ..loc
                    },
                ));
            }
        }
        PaletteRule::Slots(slots) => {
            if palette.len() != slots.len() {
                out.push(diag(
                    Severity::Error,
                    "palette.slots",
                    tr!(
                        "{} entrées : ce mode attend exactement {} entrées, une par registre de couleur commun à l'écran",
                        palette.len(),
                        slots.len()
                    ),
                    Some(t("rétablir la palette par défaut du mode, puis choisir la couleur de chaque registre")),
                    loc,
                ));
            }
            for (e, (&c, allowed)) in palette.entries.iter().zip(slots.iter()).enumerate() {
                if physical.contains(c) && !allowed.contains(&c.0) {
                    out.push(diag(
                        Severity::Error,
                        "palette.slot-colour",
                        tr!(
                            "l'entrée {e} ({}) ne peut pas prendre cette couleur : ce registre n'admet que {}",
                            physical.describe(c),
                            allowed
                                .iter()
                                .map(|&k| physical.describe(HwColor(k)))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        Some(t("choisir une couleur admise par ce registre (sur l'Hector, la demi-teinte n'existe que pour l'entrée 2)")),
                        Location {
                            palette_entry: Some(e),
                            ..loc
                        },
                    ));
                }
            }
        }
        PaletteRule::Gtia(g) => {
            let codes: Vec<u32> = palette.entries.iter().map(|c| c.0).collect();
            if codes.len() != g.len() {
                out.push(diag(
                    Severity::Error,
                    "palette.gtia",
                    tr!(
                        "{} entrées : ce mode attend exactement {} entrées ({})",
                        codes.len(),
                        g.len(),
                        g.describe()
                    ),
                    Some(t("rétablir la palette par défaut du mode")),
                    loc,
                ));
            } else if g.normalize(&codes) != codes {
                let e = g.derived_entry();
                let want = HwColor(g.normalize(&codes)[e]);
                out.push(diag(
                    Severity::Error,
                    "palette.gtia",
                    tr!(
                        "l'entrée {e} ({}) n'est pas la couleur que produit le GTIA ({}) : {}",
                        physical.describe(palette.entries[e]),
                        physical.describe(want),
                        g.describe()
                    ),
                    Some(t("modifier les autres entrées : l'éditeur recalcule l'entrée déduite ; ou rétablir la palette par défaut du mode")),
                    Location {
                        palette_entry: Some(e),
                        ..loc
                    },
                ));
            }
        }
        PaletteRule::Free => {}
    }
    if let Transparency::Index(t) = mode.transparency
        && t as usize >= palette.len()
    {
        out.push(diag(
            Severity::Error,
            "palette.transparent-index",
            tr!("l'index transparent {t} n'existe pas dans la palette"),
            None,
            loc,
        ));
    }
    out
}

/// Registres de base d'un mode Hold-And-Modify : au plus
/// [`HamMode::base_entries`](crate::ham::HamMode::base_entries) entrées, toutes
/// représentables en 12 bits ; une palette vide ne laisse aucune couleur
/// accessible en début de ligne.
fn validate_ham_base(
    mode: &ModeProfile,
    ham: crate::ham::HamMode,
    palette: &Palette,
    loc: Location,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let physical = mode.color.physical();
    if palette.len() > ham.base_entries() {
        out.push(diag(
            Severity::Error,
            "palette.ham-base",
            tr!(
                "{} registres de base pour {} en {} (COLOR00–{:02})",
                palette.len(),
                ham.base_entries(),
                ham.label(),
                ham.base_entries() - 1
            ),
            Some(t("supprimer des entrées de la palette")),
            loc,
        ));
    }
    if palette.is_empty() {
        out.push(diag(
            Severity::Error,
            "palette.ham-base",
            tr!("aucun registre de base : en {}, le premier pixel opaque de chaque segment doit être une couleur de base",
                ham.label()
            ),
            Some(t("rétablir la palette par défaut du mode")),
            loc,
        ));
    }
    for (e, &c) in palette.entries.iter().enumerate() {
        if !physical.contains(c) {
            out.push(diag(
                Severity::Error,
                "palette.not-physical",
                tr!("le code couleur {} n'existe pas sur cette machine", c.0),
                Some(t("choisir une couleur de la palette physique")),
                Location {
                    palette_entry: Some(e),
                    ..loc
                },
            ));
        }
    }
    out
}

/// Valide un sprite et toutes ses frames.
pub fn validate_sprite(
    mode: &'static ModeProfile,
    project: &Project,
    sref: SpriteRef,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let Ok(sprite) = project.sprite(sref) else {
        return out;
    };
    let base = Location {
        sprite: Some(sref),
        ..Location::default()
    };
    if !mode.size_rule.accepts(sprite.size) {
        out.push(diag(
            Severity::Error,
            "sprite.size",
            tr!(
                "taille {}×{} non permise ({})",
                sprite.size.width,
                sprite.size.height,
                mode.size_rule.describe()
            ),
            Some(t("redimensionner le sprite")),
            base,
        ));
    }
    if let ColorModel::Indexed {
        physical,
        rule: PaletteRule::Roles(roles),
        ..
    } = mode.color
    {
        for (&slot, &c) in &sprite.own_colors {
            if roles.get(slot as usize) != Some(&SlotRole::PerSprite) {
                out.push(diag(
                    Severity::Warning,
                    "sprite.own-color-slot",
                    tr!("couleur propre définie pour l'index {slot}, qui n'est pas un registre individuel"),
                    Some(t("supprimer cette couleur propre (elle est ignorée)")),
                    base,
                ));
            } else if is_invisible(physical, c) {
                out.push(diag(
                    Severity::Warning,
                    "palette.invisible-colour",
                    t("la couleur propre du sprite est la couleur « transparent » du circuit : le sprite sera invisible"),
                    Some(t("choisir une couleur visible (1–15)")),
                    base,
                ));
            } else if !physical.contains(c) {
                out.push(diag(
                    Severity::Error,
                    "sprite.own-color-code",
                    tr!("couleur propre {} inexistante sur cette machine", c.0),
                    None,
                    base,
                ));
            }
        }
    } else if !sprite.own_colors.is_empty() {
        out.push(diag(
            Severity::Warning,
            "sprite.own-color-slot",
            t("couleurs propres définies alors que ce mode n'a pas de registre individuel"),
            Some(t("supprimer ces couleurs propres (elles sont ignorées)")),
            base,
        ));
    }
    let ctx = ColorContext::for_sprite(mode, project, sprite);
    for (ai, anim) in sprite.animations.iter().enumerate() {
        for (fi, frame) in anim.frames.iter().enumerate() {
            let loc = Location {
                anim: Some(ai),
                frame: Some(fi),
                ..base
            };
            out.extend(validate_frame(mode, &ctx, frame, loc));
        }
    }
    // Sprites composés : pile de couches et pixels non représentables.
    out.extend(crate::compose::sprite_diagnostics(mode, project, sref));
    // Caractères redéfinis de l'EF9345 : budget pour toutes les frames.
    out.extend(crate::ef9345::sprite_diagnostics(mode, project, sref));
    out
}

/// Valide une frame (règles indépendantes du placement).
pub fn validate_frame(
    mode: &ModeProfile,
    ctx: &ColorContext,
    frame: &Frame,
    loc: Location,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if frame.mask.is_some() && mode.transparency != Transparency::Mask {
        out.push(diag(
            Severity::Warning,
            "frame.mask-ignored",
            t("la frame possède un masque mais ce mode n'utilise pas de masque : il sera ignoré"),
            Some(t("supprimer le masque")),
            loc,
        ));
    }
    match mode.color {
        ColorModel::Indexed { .. } => {
            let n = ctx.colors.len() as Px;
            let bad = collect_points(frame, |_, v| v >= n);
            if let Some((count, rect)) = bad {
                out.push(diag(
                    Severity::Error,
                    "frame.index-range",
                    tr!("{count} pixel(s) utilisent un index absent de la palette ({n} entrées)"),
                    Some(t(
                        "réparer : remplacer par l'index 0 ou agrandir la palette",
                    )),
                    Location {
                        region: Some(rect),
                        ..loc
                    },
                ));
            }
        }
        ColorModel::Direct {
            r_bits,
            g_bits,
            b_bits,
            alpha,
        } => {
            let palette = ctx.direct_palette();
            let unq = collect_points(frame, |_, v| {
                let c = Rgba8::from_u32(v);
                crate::context::snap_direct(c, r_bits, g_bits, b_bits, true) != c
                    && !palette.iter().any(|p| p.to_rgb24() == c.to_rgb24())
            });
            if let Some((count, rect)) = unq {
                out.push(diag(
                    Severity::Error,
                    "frame.quantization",
                    tr!("{count} pixel(s) ne sont pas représentables en {r_bits}-{g_bits}-{b_bits} bits"),
                    Some(t("réparer : arrondir les couleurs")),
                    Location {
                        region: Some(rect),
                        ..loc
                    },
                ));
            }
            if !alpha {
                // Seuls les pixels affichés comptent : sous un masque binaire
                // (HAM6/HAM8…), un pixel masqué n'est jamais tracé et sa valeur
                // (noir d'alpha nul après un agrandissement, un décalage ou une
                // rotation) est sans effet sur l'image ni sur l'export.
                let shown = mode.transparency;
                let partial = collect_points(frame, |p, v| {
                    frame.is_opaque(p, shown) && Rgba8::from_u32(v).a != 255
                });
                if let Some((count, rect)) = partial {
                    out.push(diag(
                        Severity::Error,
                        "frame.alpha",
                        tr!("{count} pixel(s) ont un alpha partiel alors que ce mode n'a pas de canal alpha"),
                        Some(t("réparer : convertir l'alpha en masque binaire (seuil 50 %)")),
                        Location {
                            region: Some(rect),
                            ..loc
                        },
                    ));
                }
            }
        }
    }
    for c in mode.constraints {
        for issue in block_issues(*c, ctx, frame, mode.transparency) {
            out.push(issue.to_diagnostic(ctx, loc));
        }
    }
    out
}

/// Vrai si le code désigne la couleur « transparent » d'une palette physique
/// fixe (code 0 du TMS9918 : il n'affiche rien).
fn is_invisible(physical: crate::model::PhysicalPalette, c: HwColor) -> bool {
    matches!(physical, crate::model::PhysicalPalette::Fixed(colors)
        if colors.iter().any(|p| p.code == c.0 && p.name == "transparent"))
}

/// Retourne `(nombre, rectangle englobant)` des pixels satisfaisant `pred`.
fn collect_points(frame: &Frame, pred: impl Fn(Point, Px) -> bool) -> Option<(usize, Rect)> {
    let mut count = 0;
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for p in frame.size().rect().points() {
        let Some(v) = frame.pixels.get(p) else {
            continue;
        };
        if pred(p, v) {
            count += 1;
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
    }
    (count > 0).then(|| {
        (
            count,
            Rect::from_corners(Point::new(x0, y0), Point::new(x1, y1)),
        )
    })
}

/// Nature d'une violation de bloc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockProblem {
    /// Trop de couleurs dans le bloc.
    TooManyColors {
        /// Maximum autorisé.
        max: u8,
    },
    /// Couleurs normales et brillantes mélangées (Spectrum) ou de moitiés de
    /// CLUT différentes (SAM).
    BrightMix,
    /// Groupe YJK partiellement transparent.
    YjkPartialMask,
    /// Bloc partiellement transparent (contrainte `UniformBlockMask`).
    PartialMask,
    /// Couleurs d'un groupe YJK sans chrominance commune.
    YjkColors,
    /// Mode 640 (Apple IIGS) : points dont l'entrée n'appartient pas à la
    /// sous-palette de leur colonne.
    Shr640Column {
        /// Nombre de points fautifs sur la ligne.
        pixels: u32,
    },
    /// Mode remplissage (Apple IIGS) : points 0 en début de suite, dont la
    /// couleur serait celle du décor.
    FillStart {
        /// Nombre de points fautifs sur la ligne.
        pixels: u32,
    },
    /// Plusieurs palettes sur une même ligne (Apple IIGS, un SCB par ligne).
    LinePalettes {
        /// Nombre de palettes différentes sur la ligne.
        count: u32,
    },
    /// SCREEN 10/11 : pixel YJK dans un groupe qui contient un pixel
    /// transparent.
    YaePartialMask,
    /// SCREEN 10/11 : pixels YJK du groupe sans chrominance commune à
    /// luminance paire.
    YaeColors,
    /// Haute résolution Apple II : deux groupes de couleurs (violet/vert et
    /// bleu/orange) dans un même octet de 7 points de l'écran.
    HgrGroups {
        /// Octet de la ligne du sprite (0 = premier).
        byte: u32,
    },
    /// Pixels Hold-And-Modify inaccessibles sur une ligne (ni couleur de
    /// base, ni une seule composante changée par rapport au pixel de gauche).
    HamUnreachable {
        /// Nombre de pixels fautifs sur la ligne.
        pixels: u32,
    },
    /// Cellule semi-graphique (Aquarius) dont des blocs ne sont pas unis :
    /// aucun caractère de la ROM ne l'affiche.
    MosaicBlocks {
        /// Nombre de blocs non unis dans la cellule.
        blocks: u32,
    },
}

/// Violation d'une contrainte de bloc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockIssue {
    /// Code stable du diagnostic.
    pub code: &'static str,
    /// Bloc concerné (coordonnées du sprite, rogné à la frame).
    pub rect: Rect,
    /// Problème.
    pub problem: BlockProblem,
    /// Index logiques présents dans le bloc et leur nombre d'occurrences
    /// (pixels opaques uniquement), par ordre d'index.
    pub usage: Vec<(Px, usize)>,
}

impl BlockIssue {
    fn to_diagnostic(&self, ctx: &ColorContext, loc: Location) -> Diagnostic {
        let phys = ctx.mode.color.physical();
        let names: Vec<String> = distinct_codes(ctx, &self.usage)
            .into_iter()
            .map(|c| phys.describe(c))
            .collect();
        let (message, suggestion) = match self.problem {
            // SAM : la règle compte des index de CLUT (deux index peuvent
            // porter la même couleur), on les nomme donc un par un.
            BlockProblem::TooManyColors { max } if self.code == "sam.attr.colors" => (
                tr!(
                    "{} index distincts dans une cellule de {}×{} (maximum {max}) : {}",
                    self.usage.len(),
                    self.rect.width,
                    self.rect.height,
                    self.usage
                        .iter()
                        .map(|&(i, _)| match ctx.codes.get(i as usize) {
                            Some(&c) => tr!("index {i} ({})", phys.describe(c)),
                            None => tr!("index {i}"),
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                t("garder deux index de la moitié la plus utilisée (réparation assistée)"),
            ),
            BlockProblem::TooManyColors { max } if self.code == "ted.cell.colors" => {
                let shared = ctx
                    .mode
                    .constraints
                    .iter()
                    .find_map(|c| match c {
                        Constraint::SharedColorsPerBlock { shared, .. } => Some(*shared),
                        _ => None,
                    })
                    .unwrap_or(0);
                let local: Vec<String> = local_codes(ctx, &self.usage, shared)
                    .into_iter()
                    .map(|c| phys.describe(c))
                    .collect();
                let common: Vec<String> = shared_codes(ctx, shared)
                    .into_iter()
                    .map(|c| phys.describe(c))
                    .collect();
                (
                    tr!(
                        "{} couleurs propres dans une cellule de {}×{} (maximum {max} en plus des couleurs communes à l'écran : {}) : {}",
                        local.len(),
                        self.rect.width,
                        self.rect.height,
                        common.join(", "),
                        local.join(", ")
                    ),
                    t(
                        "garder les deux couleurs propres majoritaires de la cellule, ou employer les couleurs communes (réparation assistée)",
                    ),
                )
            }
            BlockProblem::TooManyColors { max } => (
                tr!(
                    "{} couleurs dans un bloc de {}×{} (maximum {max}) : {}",
                    names.len(),
                    self.rect.width,
                    self.rect.height,
                    names.join(", ")
                ),
                t("réduire le bloc à ses couleurs majoritaires (réparation assistée)"),
            ),
            BlockProblem::BrightMix => (
                tr!(
                    "couleurs de luminosités (BRIGHT) différentes dans un bloc d'attributs de {}×{} : {}",
                    self.rect.width,
                    self.rect.height,
                    names.join(", ")
                ),
                if self.code.starts_with("sam.") {
                    t("utiliser deux couleurs de la même moitié de la CLUT (index 0–7 ou 8–15)")
                } else {
                    t("utiliser une seule luminosité par bloc 8×8 (le noir est neutre)")
                },
            ),
            BlockProblem::PartialMask => (
                tr!(
                    "bloc de {}×{} ({}, {}) partiellement transparent",
                    self.rect.width,
                    self.rect.height,
                    self.rect.x,
                    self.rect.y
                ),
                t(
                    "rendre le bloc entièrement opaque ou entièrement transparent (réparation assistée)",
                ),
            ),
            BlockProblem::YjkPartialMask => (
                tr!(
                    "groupe YJK de 4 pixels ({}, {}) partiellement transparent",
                    self.rect.x,
                    self.rect.y
                ),
                t("rendre le groupe entièrement opaque ou entièrement transparent"),
            ),
            BlockProblem::YjkColors => (
                tr!(
                    "couleurs du groupe YJK ({}, {}) sans chrominance commune : {}",
                    self.rect.x,
                    self.rect.y,
                    names.join(", ")
                ),
                t("quantifier le groupe en YJK (réparation assistée)"),
            ),
            BlockProblem::Shr640Column { pixels } => (
                tr!(
                    "ligne {} : {pixels} point(s) dont la couleur manque à la sous-palette de leur colonne (mode 640 : colonnes 4n → entrées 8–11, 4n+1 → 12–15, 4n+2 → 0–3, 4n+3 → 4–7)",
                    self.rect.y
                ),
                t(
                    "employer une couleur de la sous-palette de la colonne, ou l'y ajouter (réparation assistée : couleur la plus proche de la sous-palette)",
                ),
            ),
            BlockProblem::FillStart { pixels } => (
                tr!(
                    "ligne {} : {pixels} point(s) de remplissage (index 0) au début d'une suite ; leur couleur serait celle du décor à gauche du sprite",
                    self.rect.y
                ),
                t(
                    "donner une couleur (index 1 à 15) au premier point de chaque suite (réparation assistée : couleur de l'aplat)",
                ),
            ),
            BlockProblem::LinePalettes { count } => {
                let bank = ctx.mode.line_palette().unwrap_or(16);
                let list: Vec<String> =
                    crate::line_palette::banks(self.usage.iter().map(|&(v, _)| v), bank)
                        .into_iter()
                        .map(|b| b.to_string())
                        .collect();
                (
                    tr!(
                        "ligne {} : {count} palettes ({}) ; un seul SCB par ligne, donc une seule palette",
                        self.rect.y,
                        list.join(", ")
                    ),
                    t(
                        "n'employer sur la ligne que les entrées d'une palette (réparation assistée : palette majoritaire, couleurs les plus proches)",
                    ),
                )
            }
            BlockProblem::YaePartialMask => (
                tr!(
                    "groupe de 4 pixels ({}, {}) : une couleur YJK (hors palette) à côté d'un pixel transparent",
                    self.rect.x,
                    self.rect.y
                ),
                t(
                    "n'utiliser que des couleurs de la palette dans ce groupe, ou le rendre entièrement opaque (réparation assistée : couleurs de palette les plus proches)",
                ),
            ),
            BlockProblem::YaeColors => (
                tr!(
                    "couleurs YJK du groupe ({}, {}) sans chrominance commune à luminance paire : {}",
                    self.rect.x,
                    self.rect.y,
                    names.join(", ")
                ),
                t(
                    "employer des couleurs de la palette ou une chrominance commune (réparation assistée)",
                ),
            ),
            BlockProblem::HgrGroups { byte } => (
                tr!(
                    "ligne {}, octet {byte} de la ligne (points {} à {}) : violet ou vert et bleu ou orange dans le même octet ; le bit 7 de l'octet choisit un seul groupe (violet/vert ou bleu/orange)",
                    self.rect.y,
                    self.rect.x,
                    self.rect.right() - 1
                ),
                t(
                    "n'utiliser qu'un groupe dans ces points, ou du noir et du blanc ; réparation assistée : le groupe le plus représenté est gardé (violet/vert en cas d'égalité), les autres points prennent la couleur la plus proche parmi noir, blanc et ce groupe",
                ),
            ),
            BlockProblem::MosaicBlocks { blocks } => {
                let rows = match ctx.mode.constraints.iter().find_map(|c| match c {
                    Constraint::Mosaic(l) => Some(*l),
                    _ => None,
                }) {
                    Some(l) => l
                        .rows
                        .iter()
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(", "),
                    None => String::new(),
                };
                (
                    tr!(
                        "cellule de {}×{} ({}, {}) : {blocks} bloc(s) non uni(s) ; un caractère semi-graphique n'allume que des blocs entiers (2 colonnes de 4 points, rangées de {rows} lignes)",
                        self.rect.width,
                        self.rect.height,
                        self.rect.x,
                        self.rect.y
                    ),
                    t(
                        "peindre chaque bloc d'une seule couleur (réparation assistée : couleur majoritaire de chaque bloc)",
                    ),
                )
            }
            BlockProblem::HamUnreachable { pixels } => (
                tr!(
                    "ligne {} : {pixels} pixel(s) Hold-And-Modify inaccessibles à partir de x = {} (ni couleur de base, ni une seule composante R, V ou B changée par rapport au pixel de gauche — en HAM8, seuls ses 6 bits forts changent, les 2 bits faibles restent ceux du pixel de gauche ; après un pixel transparent ou en début de ligne, seule une couleur de base est permise)",
                    self.rect.y,
                    self.rect.x
                ),
                t(
                    "choisir une couleur de base ou ne changer qu'une composante à la fois ; réparation assistée : approximation HAM gloutonne",
                ),
            ),
        };
        diag(
            Severity::Error,
            self.code,
            message,
            Some(suggestion),
            Location {
                region: Some(self.rect),
                ..loc
            },
        )
    }
}

/// Codes matériels distincts utilisés par `usage` (index invalides ignorés).
///
/// En mode indexé, `usage` contient des index logiques, traduits par
/// `ctx.codes`. En mode direct, il contient des couleurs RGBA (`ctx.codes`
/// est vide) : le code est celui de la couleur dans la palette RGB du mode.
fn distinct_codes(ctx: &ColorContext, usage: &[(Px, usize)]) -> Vec<HwColor> {
    let physical = ctx.mode.color.physical();
    let indexed = ctx.mode.color.is_indexed();
    let mut codes: Vec<HwColor> = usage
        .iter()
        .filter_map(|&(v, _)| {
            if indexed {
                ctx.codes.get(v as usize).copied()
            } else {
                Some(physical.nearest(sprite_core::Rgba8::from_u32(v)))
            }
        })
        .map(|c| spectrum_normalize(ctx, c))
        .collect();
    codes.sort();
    codes.dedup();
    codes
}

/// Codes des `shared` premières entrées de la palette (registres communs à
/// l'écran, contrainte [`Constraint::SharedColorsPerBlock`]).
pub fn shared_codes(ctx: &ColorContext, shared: u8) -> Vec<HwColor> {
    ctx.codes
        .iter()
        .take(usize::from(shared))
        .copied()
        .collect()
}

/// Codes distincts de `usage` qui ne sont pas ceux d'un registre commun
/// (couleurs **propres** au bloc, contrainte
/// [`Constraint::SharedColorsPerBlock`]).
pub fn local_codes(ctx: &ColorContext, usage: &[(Px, usize)], shared: u8) -> Vec<HwColor> {
    let common = shared_codes(ctx, shared);
    distinct_codes(ctx, usage)
        .into_iter()
        .filter(|c| !common.contains(c))
        .collect()
}

/// Le noir brillant (code 8) est le même noir que le code 0 : on les fusionne
/// pour le décompte des couleurs Spectrum.
fn spectrum_normalize(ctx: &ColorContext, c: HwColor) -> HwColor {
    let is_spectrum = ctx
        .mode
        .constraints
        .contains(&Constraint::SpectrumAttributes);
    if is_spectrum && c.0 == 8 {
        HwColor(0)
    } else {
        c
    }
}

/// Points opaques de la ligne `y` dont la couleur (code de l'entrée) ne
/// figure pas dans la sous-palette de leur colonne (mode 640 de l'Apple
/// IIGS).
pub fn shr640_wrong_points(
    frame: &Frame,
    ctx: &ColorContext,
    t: Transparency,
    y: i32,
) -> Vec<Point> {
    use crate::profiles::apple2gs::shr640_value;
    (0..frame.size().width as i32)
        .map(|x| Point::new(x, y))
        .filter(|&p| frame.is_opaque(p, t))
        .filter(|&p| {
            let v = frame.pixels.get(p).unwrap_or(0);
            shr640_value(&ctx.codes, v, p.x as u32).is_none()
        })
        .collect()
}

/// Analyse une contrainte de bloc sur une frame.
pub fn block_issues(
    constraint: Constraint,
    ctx: &ColorContext,
    frame: &Frame,
    transparency: Transparency,
) -> Vec<BlockIssue> {
    let block = match constraint {
        Constraint::ColorsPerBlock { block, .. }
        | Constraint::BrightHalves { block }
        | Constraint::SharedColorsPerBlock { block, .. } => block,
        Constraint::YjkGroups | Constraint::YjkPalette => Size::new(4, 1),
        Constraint::UniformBlockMask { block } => block,
        Constraint::SpectrumAttributes => Size::new(8, 8),
        Constraint::ColorsPerSpriteLine { .. }
        | Constraint::HoldAndModify(_)
        | Constraint::AppleHgrGroups
        | Constraint::LinePalette { .. }
        | Constraint::FillMode
        | Constraint::Shr640Columns => Size::new(frame.size().width, 1),
        // Budget de caractères vérifié par sprite (`ef9345::sprite_diagnostics`) ;
        // couleurs et masque par cellule : `ColorsPerBlock` et
        // `UniformBlockMask` du même mode.
        Constraint::Ef9345Characters { .. } => return Vec::new(),
        Constraint::Mosaic(layout) => layout.cell,
    };
    let size = frame.size();
    let mut out = Vec::new();
    for by in (0..size.height).step_by(block.height.max(1) as usize) {
        for bx in (0..size.width).step_by(block.width.max(1) as usize) {
            let rect = Rect::new(bx as i32, by as i32, block.width, block.height)
                .intersect(size.rect())
                .unwrap_or_default();
            let mut usage: BTreeMap<Px, usize> = BTreeMap::new();
            for p in rect.points() {
                if frame.is_opaque(p, transparency)
                    && let Some(v) = frame.pixels.get(p)
                {
                    *usage.entry(v).or_default() += 1;
                }
            }
            let usage: Vec<(Px, usize)> = usage.into_iter().collect();
            if let Constraint::HoldAndModify(ham) = constraint {
                out.extend(ham_row_issue(ham, ctx, frame, transparency, rect, usage));
                continue;
            }
            if constraint == Constraint::AppleHgrGroups {
                out.extend(hgr_row_issues(ctx, frame, transparency, rect.y));
                continue;
            }
            if let Constraint::Mosaic(layout) = constraint {
                // Blocs unis en couleur matérielle (deux index de même code
                // donnent le même bloc).
                let code = |v: Px| ctx.codes.get(v as usize).copied();
                let broken = crate::mosaic::broken_blocks(
                    layout,
                    frame,
                    Point::new(rect.x, rect.y),
                    transparency,
                    |a, b| code(a) == code(b),
                );
                if broken > 0 {
                    out.push(BlockIssue {
                        code: "mosaic.block",
                        rect,
                        problem: BlockProblem::MosaicBlocks { blocks: broken },
                        usage,
                    });
                }
                continue;
            }
            if constraint == Constraint::Shr640Columns {
                let n = shr640_wrong_points(frame, ctx, transparency, rect.y).len();
                if n > 0 {
                    out.push(BlockIssue {
                        code: "shr640.column",
                        rect,
                        problem: BlockProblem::Shr640Column { pixels: n as u32 },
                        usage,
                    });
                }
                continue;
            }
            if constraint == Constraint::FillMode {
                let n = crate::fill::start_points(frame, transparency, rect.y).len();
                if n > 0 {
                    out.push(BlockIssue {
                        code: "fill.start",
                        rect,
                        problem: BlockProblem::FillStart { pixels: n as u32 },
                        usage,
                    });
                }
                continue;
            }
            if let Constraint::LinePalette { bank } = constraint {
                let n = crate::line_palette::banks(usage.iter().map(|&(v, _)| v), bank).len();
                if n > 1 {
                    out.push(BlockIssue {
                        code: "line.palettes",
                        rect,
                        problem: BlockProblem::LinePalettes { count: n as u32 },
                        usage,
                    });
                }
                continue;
            }
            if constraint == Constraint::YjkPalette {
                let colours: Vec<Option<Rgba8>> = rect
                    .points()
                    .map(|p| {
                        frame
                            .is_opaque(p, transparency)
                            .then(|| Rgba8::from_u32(frame.pixels.get(p).unwrap_or(0)))
                    })
                    .collect();
                let palette = ctx.direct_palette();
                match crate::yae::group_problem(&colours, &palette) {
                    Some(crate::yae::GroupProblem::PartialMask) => out.push(BlockIssue {
                        code: "yae.group.mask",
                        rect,
                        problem: BlockProblem::YaePartialMask,
                        usage,
                    }),
                    Some(crate::yae::GroupProblem::Colors) => out.push(BlockIssue {
                        code: "yae.group.colors",
                        rect,
                        problem: BlockProblem::YaeColors,
                        usage,
                    }),
                    None => {}
                }
                continue;
            }
            let codes = distinct_codes(ctx, &usage);
            match constraint {
                Constraint::ColorsPerBlock { max, .. } => {
                    if codes.len() > max as usize {
                        out.push(BlockIssue {
                            code: "block.colors",
                            rect,
                            problem: BlockProblem::TooManyColors { max },
                            usage,
                        });
                    }
                }
                Constraint::SharedColorsPerBlock { shared, max, .. } => {
                    if local_codes(ctx, &usage, shared).len() > usize::from(max) {
                        out.push(BlockIssue {
                            code: "ted.cell.colors",
                            rect,
                            problem: BlockProblem::TooManyColors { max },
                            usage,
                        });
                    }
                }
                Constraint::ColorsPerSpriteLine { max } => {
                    if codes.len() > max as usize {
                        out.push(BlockIssue {
                            code: "sprite.line.colors",
                            rect,
                            problem: BlockProblem::TooManyColors { max },
                            usage,
                        });
                    }
                }
                Constraint::UniformBlockMask { .. } => {
                    let opaque = rect
                        .points()
                        .filter(|&p| frame.is_opaque(p, transparency))
                        .count();
                    if opaque != 0 && opaque != rect.points().count() {
                        out.push(BlockIssue {
                            code: "block.mask",
                            rect,
                            problem: BlockProblem::PartialMask,
                            usage,
                        });
                    }
                }
                Constraint::YjkGroups => {
                    let opaque = rect
                        .points()
                        .filter(|&p| frame.is_opaque(p, transparency))
                        .count();
                    if opaque != 0 && opaque != rect.points().count() {
                        out.push(BlockIssue {
                            code: "yjk.group.mask",
                            rect,
                            problem: BlockProblem::YjkPartialMask,
                            usage,
                        });
                    } else if opaque != 0 {
                        let cols: Vec<(u8, u8, u8)> = rect
                            .points()
                            .filter_map(|p| frame.pixels.get(p))
                            .map(|v| {
                                let c = sprite_core::Rgba8::from_u32(v);
                                (c.r >> 3, c.g >> 3, c.b >> 3)
                            })
                            .collect();
                        if crate::yjk::solve(&cols).is_none() {
                            out.push(BlockIssue {
                                code: "yjk.group.colors",
                                rect,
                                problem: BlockProblem::YjkColors,
                                usage,
                            });
                        }
                    }
                }
                // Traitée avant le match (ham_row_issue).
                Constraint::HoldAndModify(_)
                | Constraint::AppleHgrGroups
                | Constraint::YjkPalette
                | Constraint::LinePalette { .. }
                | Constraint::FillMode
                | Constraint::Shr640Columns
                | Constraint::Ef9345Characters { .. }
                | Constraint::Mosaic(_) => {}
                Constraint::BrightHalves { .. } => {
                    // Index distincts (la moitié de la CLUT dépend de l'index).
                    let halves: Vec<Px> = usage.iter().map(|&(i, _)| i / 8).collect();
                    if usage.len() > 2 {
                        out.push(BlockIssue {
                            code: "sam.attr.colors",
                            rect,
                            problem: BlockProblem::TooManyColors { max: 2 },
                            usage,
                        });
                    } else if halves.windows(2).any(|w| w[0] != w[1]) {
                        out.push(BlockIssue {
                            code: "sam.attr.bright",
                            rect,
                            problem: BlockProblem::BrightMix,
                            usage,
                        });
                    }
                }
                Constraint::SpectrumAttributes => {
                    if codes.len() > 2 {
                        out.push(BlockIssue {
                            code: "spectrum.attr.colors",
                            rect,
                            problem: BlockProblem::TooManyColors { max: 2 },
                            usage,
                        });
                    } else {
                        let brights: Vec<bool> = codes
                            .iter()
                            .filter(|c| c.0 & 7 != 0)
                            .map(|c| spectrum::split_code(c.0).1)
                            .collect();
                        if brights.windows(2).any(|w| w[0] != w[1]) {
                            out.push(BlockIssue {
                                code: "spectrum.attr.bright",
                                rect,
                                problem: BlockProblem::BrightMix,
                                usage,
                            });
                        }
                    }
                }
            }
        }
    }
    out
}

/// Octets de la ligne `y` d'une frame haute résolution Apple II qui mêlent
/// les deux groupes de couleurs (voir `profiles::apple2::hgr_group`) ; le
/// rectangle couvre les points logiques qui touchent l'octet.
fn hgr_row_issues(
    ctx: &ColorContext,
    frame: &Frame,
    transparency: Transparency,
    y: i32,
) -> Vec<BlockIssue> {
    use crate::profiles::apple2::{hgr_byte_of, hgr_group};
    let width = frame.size().width;
    let bytes = (2 * width).div_ceil(7);
    // Groupes rencontrés (bit 0 : groupe 0, bit 1 : groupe 1) par octet.
    let mut seen = vec![0u8; bytes as usize];
    let mut usage: Vec<BTreeMap<Px, usize>> = vec![BTreeMap::new(); bytes as usize];
    for x in 0..width {
        let p = sprite_core::Point::new(x as i32, y);
        if !frame.is_opaque(p, transparency) {
            continue;
        }
        let Some(v) = frame.pixels.get(p) else {
            continue;
        };
        let code = ctx.codes.get(v as usize).map_or(0, |c| c.0);
        if let Some((g, odd)) = hgr_group(code) {
            let b = hgr_byte_of(x, odd) as usize;
            seen[b] |= 1 << u8::from(g);
            *usage[b].entry(v).or_default() += 1;
        }
    }
    (0..bytes)
        .filter(|&b| seen[b as usize] == 3)
        .map(|b| {
            let (x0, x1) = (7 * b / 2, ((7 * b + 6) / 2).min(width - 1));
            BlockIssue {
                code: "a2.hgr.groups",
                rect: Rect::new(x0 as i32, y, x1 - x0 + 1, 1),
                problem: BlockProblem::HgrGroups { byte: b },
                usage: std::mem::take(&mut usage[b as usize]).into_iter().collect(),
            }
        })
        .collect()
}

/// Ligne `rect` d'une frame Hold-And-Modify : pixels inaccessibles
/// (voir [`crate::ham::encode_row`]), regroupés en un seul problème couvrant
/// le premier et le dernier pixel fautif.
fn ham_row_issue(
    ham: crate::ham::HamMode,
    ctx: &ColorContext,
    frame: &Frame,
    transparency: Transparency,
    rect: Rect,
    usage: Vec<(Px, usize)>,
) -> Option<BlockIssue> {
    let base = crate::ham::base_codes(ham, &ctx.base);
    let row = crate::ham::frame_row(ham, frame, rect.y, transparency);
    let bad = crate::ham::encode_row(ham, &row, &base).err()?;
    let (first, last) = (*bad.first()?, *bad.last()?);
    Some(BlockIssue {
        code: "ham.unreachable",
        rect: Rect::new(rect.x + first as i32, rect.y, (last - first + 1) as u32, 1),
        problem: BlockProblem::HamUnreachable {
            pixels: bad.len() as u32,
        },
        usage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::default_palette;
    use sprite_core::{Ink, Project, Size};

    fn cga_project(codes: &[u32]) -> Project {
        Project::new(
            "t",
            "pc-cga",
            "sw-320x200",
            Palette::new("p", codes.iter().map(|&c| HwColor(c)).collect()),
            Size::new(8, 2),
            0,
        )
        .unwrap()
    }

    #[test]
    fn cga_320x200_palette_rule() {
        // Positif : chaque jeu, avec n'importe quel fond.
        for set in crate::profiles::cga::PALETTES {
            for bg in [0, 6, 15] {
                let mut codes = vec![bg];
                codes.extend(set.codes);
                let r = validate_project(&cga_project(&codes));
                assert!(!r.has_errors(), "{} fond {bg}", set.name);
            }
        }
        // Négatif : couleur hors du jeu, ordre faux, entrée en trop ou
        // manquante.
        for codes in [
            &[0, 2, 4, 14][..],
            &[0, 4, 2, 6],
            &[0, 3, 5, 7, 1],
            &[0, 11, 13],
        ] {
            let r = validate_project(&cga_project(codes));
            assert!(
                r.diagnostics.iter().any(|d| d.code == "palette.color-set"),
                "{codes:?}"
            );
        }
        // Négatif : valeur de pixel au-delà de 3 (couleur hors palette).
        let mut p = cga_project(&[0, 11, 13, 15]);
        p.frame_mut(sprite_core::SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap()
            .paint(
                sprite_core::Point::new(1, 1),
                Ink::Color(4),
                Transparency::Mask,
            );
        assert!(validate_project(&p).has_errors());
    }

    #[test]
    fn cga_160x100_palette_is_fixed() {
        let (_, mode) = find_mode("pc-cga", "sw-160x100").unwrap();
        let pal = default_palette(mode);
        let p = Project::new("t", "pc-cga", "sw-160x100", pal.clone(), Size::new(5, 3), 0).unwrap();
        assert!(!validate_project(&p).has_errors());
        let mut changed = pal;
        changed.entries.swap(1, 2);
        let p = Project::new("t", "pc-cga", "sw-160x100", changed, Size::new(5, 3), 0).unwrap();
        assert!(
            validate_project(&p)
                .diagnostics
                .iter()
                .any(|d| d.code == "palette.fixed")
        );
    }

    #[test]
    fn ega_palettes() {
        // 0Dh : palette du BIOS imposée (index = code RGBI).
        let (_, mode) = find_mode("pc-ega", "sw-mode0dh").unwrap();
        let pal = default_palette(mode);
        let p = Project::new("t", "pc-ega", "sw-mode0dh", pal.clone(), Size::new(9, 3), 0).unwrap();
        assert!(!validate_project(&p).has_errors());
        let mut changed = pal;
        changed.entries.swap(3, 4);
        let p = Project::new("t", "pc-ega", "sw-mode0dh", changed, Size::new(9, 3), 0).unwrap();
        assert!(
            validate_project(&p)
                .diagnostics
                .iter()
                .any(|d| d.code == "palette.fixed")
        );
        // 10h : seize codes libres parmi 64 ; un code 64 est refusé.
        let codes: Vec<HwColor> = (0..16).map(|i| HwColor(63 - 4 * i)).collect();
        let p = Project::new(
            "t",
            "pc-ega",
            "sw-mode10h",
            Palette::new("p", codes.clone()),
            Size::new(9, 3),
            0,
        )
        .unwrap();
        assert!(!validate_project(&p).has_errors());
        let mut bad = codes;
        bad[5] = HwColor(64);
        let p = Project::new(
            "t",
            "pc-ega",
            "sw-mode10h",
            Palette::new("p", bad),
            Size::new(9, 3),
            0,
        )
        .unwrap();
        assert!(validate_project(&p).has_errors());
    }

    #[test]
    fn tandy_palette() {
        // Seize registres remappables parmi les 16 couleurs RGBI : une
        // permutation est admise, un code 16 refusé.
        let codes: Vec<HwColor> = (0..16).map(|i| HwColor((i * 7 + 3) % 16)).collect();
        let p = Project::new(
            "t",
            "tandy-1000",
            "sw-640x200",
            Palette::new("p", codes.clone()),
            Size::new(9, 3),
            0,
        )
        .unwrap();
        assert!(!validate_project(&p).has_errors());
        let mut bad = codes.clone();
        bad[2] = HwColor(16);
        let p = Project::new(
            "t",
            "tandy-1000",
            "sw-640x200",
            Palette::new("p", bad),
            Size::new(9, 3),
            0,
        )
        .unwrap();
        assert!(validate_project(&p).has_errors());
        // 160×200 et 320×200 : même palette remappable ; sprite plus large
        // que l'écran refusé.
        for (mode, width) in [("sw-160x200", 160), ("sw-320x200", 320)] {
            let new = |w: u32| {
                Project::new(
                    "t",
                    "tandy-1000",
                    mode,
                    Palette::new("p", codes.clone()),
                    Size::new(w, 3),
                    0,
                )
                .unwrap()
            };
            assert!(!validate_project(&new(width)).has_errors(), "{mode}");
            assert!(validate_project(&new(width + 1)).has_errors(), "{mode}");
        }
    }

    fn spectrum_project(size: Size) -> Project {
        let (_, mode) = find_mode("zx-spectrum", "sw-attr8x8").unwrap();
        Project::new(
            "t",
            "zx-spectrum",
            "sw-attr8x8",
            default_palette(mode),
            size,
            0,
        )
        .unwrap()
    }

    #[test]
    fn yjk_groups() {
        use crate::model::expand_level;
        let (_, mode) = find_mode("msx2plus", "sw-yjk").unwrap();
        let mut p = Project::new(
            "t",
            "msx2plus",
            "sw-yjk",
            default_palette(mode),
            Size::new(8, 1),
            0,
        )
        .unwrap();
        let rgb = |c: (u8, u8, u8)| {
            Rgba8::rgb(
                expand_level(c.0.into(), 5),
                expand_level(c.1.into(), 5),
                expand_level(c.2.into(), 5),
            )
            .to_u32()
        };
        // Groupe 0 : un vrai groupe YJK ; groupe 1 : rouge et cyan (impossible).
        for x in 0..4 {
            paint(&mut p, x, 0, rgb(crate::yjk::to_rgb5(4 + 6 * x, -7, 5)));
        }
        for x in 4..8 {
            paint(
                &mut p,
                x,
                0,
                rgb(if x < 6 { (31, 0, 0) } else { (0, 31, 31) }),
            );
        }
        let codes = |p: &Project| {
            validate_project(p)
                .diagnostics
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>()
        };
        let c = codes(&p);
        assert!(c.contains(&"yjk.group.colors"), "{c:?}");
        assert_eq!(c.iter().filter(|&&x| x == "yjk.group.colors").count(), 1);
        // Le message nomme les couleurs (codes RGB 5-5-5), même en mode direct.
        let msg = validate_project(&p)
            .diagnostics
            .into_iter()
            .find(|d| d.code == "yjk.group.colors")
            .map(|d| d.message)
            .unwrap();
        assert!(msg.ends_with(": $03FF, $7C00"), "{msg}");
        // Masque partiel dans le groupe 0.
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(1, 0), Ink::Erase, Transparency::Mask);
        assert!(codes(&p).contains(&"yjk.group.mask"));
        // La réparation assistée rend le sprite conforme.
        let ctx = crate::ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let fixed = crate::repair::repair_frame(mode, &ctx, p.frame(fr()).unwrap()).unwrap();
        *p.frame_mut(fr()).unwrap() = fixed.frame;
        assert!(!validate_project(&p).has_errors(), "{:?}", codes(&p));
    }

    #[test]
    fn shr640_columns_positive_and_negative() {
        // Apple IIGS, mode 640 : colonne 4n → entrées 8–11, 4n+1 → 12–15,
        // 4n+2 → 0–3, 4n+3 → 4–7.
        let (_, mode) = find_mode("apple2gs", "sw-shr640").unwrap();
        let mut p = Project::new(
            "t",
            "apple2gs",
            "sw-shr640",
            default_palette(mode),
            Size::new(8, 1),
            0,
        )
        .unwrap();
        for (x, v) in [9u32, 13, 1, 5, 11, 15, 3, 7].iter().enumerate() {
            paint(&mut p, x as i32, 0, *v);
        }
        let codes = |p: &Project| {
            validate_project(p)
                .diagnostics
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>()
        };
        assert!(!validate_project(&p).has_errors(), "{:?}", codes(&p));
        // Positif : entrée 1 (bleu de la sous-palette 0–3) en colonne 0 :
        // le bleu figure aussi dans la sous-palette 8–11 (entrée 9).
        paint(&mut p, 0, 0, 1);
        assert!(!validate_project(&p).has_errors(), "{:?}", codes(&p));
        // Négatif : entrée 5 (rouge) en colonne 0, sous-palette 8–11 sans
        // rouge (noir, bleu, jaune, blanc).
        paint(&mut p, 0, 0, 5);
        assert_eq!(codes(&p), vec!["shr640.column"]);
        // Réparation : couleur la plus proche de la sous-palette 8–11 (noir,
        // entrée 8).
        let ctx = crate::ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let fixed = crate::repair::repair_frame(mode, &ctx, p.frame(fr()).unwrap()).unwrap();
        *p.frame_mut(fr()).unwrap() = fixed.frame;
        assert!(!validate_project(&p).has_errors(), "{:?}", codes(&p));
        assert_eq!(p.frame(fr()).unwrap().pixels.get(Point::new(0, 0)), Some(8));
    }

    #[test]
    fn fill_mode_positive_and_negative() {
        // Apple IIGS en remplissage : un point 0 ne peut pas commencer une
        // suite (son voisin de gauche serait le décor).
        let (_, mode) = find_mode("apple2gs", "sw-shr320-fill").unwrap();
        let mut p = Project::new(
            "t",
            "apple2gs",
            "sw-shr320-fill",
            default_palette(mode),
            Size::new(8, 1),
            0,
        )
        .unwrap();
        for (x, v) in [7u32, 0, 0, 9, 0, 0, 0, 3].iter().enumerate() {
            paint(&mut p, x as i32, 0, *v);
        }
        let codes = |p: &Project| {
            validate_project(p)
                .diagnostics
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>()
        };
        assert!(!validate_project(&p).has_errors(), "{:?}", codes(&p));
        // Négatif : point 0 au bord gauche, puis après un point transparent.
        paint(&mut p, 0, 0, 0);
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(3, 0), Ink::Erase, Transparency::Mask);
        assert_eq!(codes(&p), vec!["fill.start"]);
        let msg = validate_project(&p).diagnostics[0].message.clone();
        assert!(msg.contains("2 point(s) de remplissage"), "{msg}");
        // Réparation : couleur de l'aplat (index non nul à droite), sinon 1.
        let ctx = crate::ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let fixed = crate::repair::repair_frame(mode, &ctx, p.frame(fr()).unwrap()).unwrap();
        *p.frame_mut(fr()).unwrap() = fixed.frame;
        assert!(!validate_project(&p).has_errors(), "{:?}", codes(&p));
        let f = p.frame(fr()).unwrap();
        assert_eq!(f.pixels.get(Point::new(0, 0)), Some(1));
        assert_eq!(f.pixels.get(Point::new(4, 0)), Some(3));
    }

    #[test]
    fn line_palette_positive_and_negative() {
        // Apple IIGS : une palette (index / 16) par ligne.
        let (_, mode) = find_mode("apple2gs", "sw-shr320-scb").unwrap();
        let mut p = Project::new(
            "t",
            "apple2gs",
            "sw-shr320-scb",
            default_palette(mode),
            Size::new(8, 2),
            0,
        )
        .unwrap();
        for x in 0..8 {
            paint(&mut p, x, 0, 32 + x as u32); // palette 2
            paint(&mut p, x, 1, 240 + x as u32); // palette 15
        }
        let codes = |p: &Project| {
            validate_project(p)
                .diagnostics
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>()
        };
        assert!(!validate_project(&p).has_errors(), "{:?}", codes(&p));
        // Négatif : palette 3 sur la ligne 0.
        paint(&mut p, 5, 0, 48 + 1);
        assert_eq!(codes(&p), vec!["line.palettes"]);
        let msg = validate_project(&p).diagnostics[0].message.clone();
        assert!(msg.contains("2 palettes (2, 3)"), "{msg}");
        // La réparation garde la palette majoritaire (2) et la couleur la
        // plus proche : la palette par défaut répète la même palette, donc
        // l'entrée 32 + 1.
        let ctx = crate::ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let fixed = crate::repair::repair_frame(mode, &ctx, p.frame(fr()).unwrap()).unwrap();
        *p.frame_mut(fr()).unwrap() = fixed.frame;
        assert!(!validate_project(&p).has_errors(), "{:?}", codes(&p));
        assert_eq!(
            p.frame(fr()).unwrap().pixels.get(Point::new(5, 0)),
            Some(33)
        );
    }

    #[test]
    fn yae_groups_positive_and_negative() {
        // SCREEN 10/11 : palette (masque au pixel près) ou YJK à Y pair
        // (chrominance commune, groupe opaque).
        let (_, mode) = find_mode("msx2plus", "sw-yae").unwrap();
        let mut p = Project::new(
            "t",
            "msx2plus",
            "sw-yae",
            default_palette(mode),
            Size::new(8, 1),
            0,
        )
        .unwrap();
        let pal = crate::yae::palette_rgba_of(&p.palettes[0].entries);
        let yjk = |y, j, k| crate::yae::rgba5(crate::yjk::to_rgb5(y, j, k)).to_u32();
        for x in 0..8 {
            paint(&mut p, x, 0, pal[(x % 4 + 4) as usize].to_u32());
        }
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(5, 0), Ink::Erase, Transparency::Mask);
        let codes = |p: &Project| {
            validate_project(p)
                .diagnostics
                .iter()
                .map(|d| d.code)
                .collect::<Vec<_>>()
        };
        // Positif : couleurs de palette, groupe masqué au pixel près.
        assert!(!validate_project(&p).has_errors(), "{:?}", codes(&p));
        // Positif : YJK de même chrominance + palette, groupe opaque.
        paint(&mut p, 0, 0, yjk(20, -7, 5));
        paint(&mut p, 2, 0, yjk(10, -7, 5));
        assert!(!validate_project(&p).has_errors(), "{:?}", codes(&p));
        // Négatif : Y impair (SCREEN 12 seulement).
        paint(&mut p, 2, 0, yjk(9, 0, 0));
        assert!(codes(&p).contains(&"yae.group.colors"), "{:?}", codes(&p));
        paint(&mut p, 2, 0, yjk(10, -7, 5));
        // Négatif : couleur YJK à côté d'un pixel transparent.
        paint(&mut p, 4, 0, yjk(20, -7, 5));
        assert!(codes(&p).contains(&"yae.group.mask"), "{:?}", codes(&p));
        // Négatif : couleur ni de palette ni sur la grille 5 bits.
        paint(&mut p, 6, 0, Rgba8::rgb(1, 2, 3).to_u32());
        assert!(codes(&p).contains(&"frame.quantization"), "{:?}", codes(&p));
        // La réparation assistée rend le sprite conforme sans arrondir les
        // couleurs de palette.
        let ctx = crate::ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let fixed = crate::repair::repair_frame(mode, &ctx, p.frame(fr()).unwrap()).unwrap();
        *p.frame_mut(fr()).unwrap() = fixed.frame;
        assert!(!validate_project(&p).has_errors(), "{:?}", codes(&p));
        assert_eq!(
            p.frame(fr()).unwrap().pixels.get(Point::new(1, 0)),
            Some(pal[5].to_u32())
        );
    }

    #[test]
    fn dai_fields_two_colours_and_uniform_mask() {
        // DAI 16 couleurs : champs 8×1 à 2 couleurs, entièrement opaques ou
        // transparents (ColorsPerBlock + UniformBlockMask).
        let (_, mode) = find_mode("dai", "sw-352-16").unwrap();
        let mut p = Project::new(
            "t",
            "dai",
            "sw-352-16",
            default_palette(mode),
            Size::new(16, 1),
            0,
        )
        .unwrap();
        for x in 0..16 {
            paint(&mut p, x, 0, if x % 3 == 0 { 3 } else { 9 });
        }
        let codes = |p: &Project| {
            validate_project(p)
                .diagnostics
                .into_iter()
                .map(|d| (d.code, d.location.region))
                .collect::<Vec<_>>()
        };
        assert!(codes(&p).is_empty(), "{:?}", codes(&p));
        // Champ 1 partiellement transparent : block.mask sur ce seul champ.
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(12, 0), Ink::Erase, Transparency::Mask);
        assert_eq!(codes(&p), vec![("block.mask", Some(Rect::new(8, 0, 8, 1)))]);
        // Troisième couleur dans le champ 0 : block.colors.
        paint(&mut p, 1, 0, 14);
        assert!(codes(&p).contains(&("block.colors", Some(Rect::new(0, 0, 8, 1)))));
        // La réparation assistée rend le sprite conforme (champ 1 : 7 points
        // opaques sur 8 → rendu opaque).
        let ctx = crate::ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let fixed = crate::repair::repair_frame(mode, &ctx, p.frame(fr()).unwrap()).unwrap();
        assert!(
            fixed
                .actions
                .iter()
                .any(|a| a.contains("masque uniformisé")),
            "{:?}",
            fixed.actions
        );
        *p.frame_mut(fr()).unwrap() = fixed.frame;
        assert!(codes(&p).is_empty(), "{:?}", codes(&p));
        assert!(
            p.frame(fr())
                .unwrap()
                .is_opaque(Point::new(12, 0), Transparency::Mask)
        );
    }

    #[test]
    fn enterprise_fixbias_block() {
        // PIXEL 16 couleurs : entrées 8 à 15 = bloc FIXBIAS (octets Nick
        // 8·bias à 8·bias + 7).
        let (_, mode) = find_mode("enterprise", "sw-pixel16").unwrap();
        let mut p = Project::new(
            "t",
            "enterprise",
            "sw-pixel16",
            default_palette(mode),
            Size::new(4, 1),
            0,
        )
        .unwrap();
        let has = |p: &Project| {
            validate_project(p)
                .diagnostics
                .iter()
                .any(|d| d.code == "palette.fixbias")
        };
        assert!(!has(&p), "palette par défaut : bloc FIXBIAS 0");
        // Bloc FIXBIAS 9 (octets &48 à &4F) : conforme aussi.
        for n in 0..8u8 {
            p.palettes[0].entries[8 + n as usize] =
                HwColor(crate::profiles::enterprise::code_of_nick(0x48 | n));
        }
        assert!(!has(&p));
        // Entrée 9 hors du bloc : refusée.
        p.palettes[0].entries[9] = HwColor(0xFF);
        assert!(has(&p));
    }

    fn plus4_project(mode_id: &str, size: Size) -> Project {
        let (_, mode) = find_mode("plus4", mode_id).unwrap();
        Project::new("t", "plus4", mode_id, default_palette(mode), size, 0).unwrap()
    }

    fn plus4_cells(p: &Project) -> Vec<Option<Rect>> {
        validate_project(p)
            .diagnostics
            .into_iter()
            .filter(|d| d.code == "block.colors" || d.code == "ted.cell.colors")
            .map(|d| d.location.region)
            .collect()
    }

    #[test]
    fn plus4_hires_two_colours_per_8x8_cell() {
        let mut p = plus4_project("sw-hires", Size::new(16, 8));
        // Frame neuve : opaque, index 0 (noir). Cellule 0 : noir et index 7 ;
        // cellule 1 : noir, 7, puis une troisième couleur.
        for x in 0..8 {
            paint(&mut p, x, 0, if x < 4 { 0 } else { 7 });
        }
        assert!(plus4_cells(&p).is_empty(), "{:?}", plus4_cells(&p));
        assert!(!validate_project(&p).has_errors());
        paint(&mut p, 9, 0, 7);
        assert!(plus4_cells(&p).is_empty());
        paint(&mut p, 10, 7, 20);
        assert_eq!(plus4_cells(&p), vec![Some(Rect::new(8, 0, 8, 8))]);
        assert!(validate_project(&p).has_errors());
        // Réparation : 2 couleurs gardées, plus d'erreur.
        let (_, mode) = find_mode("plus4", "sw-hires").unwrap();
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let out = crate::repair::repair_frame(mode, &ctx, p.frame(fr()).unwrap()).unwrap();
        *p.frame_mut(fr()).unwrap() = out.frame;
        assert!(plus4_cells(&p).is_empty());
    }

    #[test]
    fn plus4_multicolor_shared_registers_do_not_count_in_the_cell() {
        let mut p = plus4_project("sw-multicolor", Size::new(8, 8));
        // Cellule 0 (4×8) : $FF15 (0), $FF16 (1) et deux couleurs propres :
        // conforme.
        for (x, v) in [(0, 0), (1, 1), (2, 10), (3, 11)] {
            paint(&mut p, x, 0, v);
        }
        assert!(plus4_cells(&p).is_empty(), "{:?}", plus4_cells(&p));
        // Troisième couleur propre : refus de la seule cellule 0.
        paint(&mut p, 0, 5, 12);
        assert_eq!(plus4_cells(&p), vec![Some(Rect::new(0, 0, 4, 8))]);
        let d = validate_project(&p)
            .diagnostics
            .into_iter()
            .find(|d| d.code == "ted.cell.colors")
            .unwrap();
        assert_eq!(d.severity, Severity::Error);
        // Réparation : les registres communs sont toujours gardés.
        let (_, mode) = find_mode("plus4", "sw-multicolor").unwrap();
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let out = crate::repair::repair_frame(mode, &ctx, p.frame(fr()).unwrap()).unwrap();
        let f = &out.frame;
        assert_eq!(f.pixels.get(Point::new(0, 0)), Some(0));
        assert_eq!(f.pixels.get(Point::new(1, 0)), Some(1));
        *p.frame_mut(fr()).unwrap() = out.frame;
        assert!(plus4_cells(&p).is_empty());
    }

    #[test]
    fn plus4_palette_rules() {
        // Haute résolution : les 121 couleurs, figées.
        let mut p = plus4_project("sw-hires", Size::new(8, 8));
        assert_eq!(p.palettes[0].entries.len(), 121);
        assert!(!validate_project(&p).has_errors());
        p.palettes[0].entries[5] = sprite_core::HwColor(0x10);
        assert!(
            validate_project(&p).has_errors(),
            "$10 = noir bis, hors palette"
        );
        // Multicolore : 2 registres libres puis les 121 couleurs.
        let mut p = plus4_project("sw-multicolor", Size::new(8, 8));
        assert_eq!(p.palettes[0].entries.len(), 123);
        p.palettes[0].entries[0] = sprite_core::HwColor(0x32);
        p.palettes[0].entries[1] = sprite_core::HwColor(0x32);
        assert!(!validate_project(&p).has_errors());
        p.palettes[0].entries[10] = sprite_core::HwColor(0x32);
        assert!(
            validate_project(&p)
                .diagnostics
                .iter()
                .any(|d| d.code == "palette.shared-fixed")
        );
        p.palettes[0].entries.pop();
        assert!(validate_project(&p).has_errors());
    }

    #[test]
    fn thomson_block_colors_two_per_8x1_group() {
        // TO8, attributs : 2 couleurs par groupe de 8×1 (ColorsPerBlock).
        let (_, mode) = find_mode("thomson-to8", "sw-attr8x1").unwrap();
        let mut p = Project::new(
            "t",
            "thomson-to8",
            "sw-attr8x1",
            default_palette(mode),
            Size::new(8, 2),
            0,
        )
        .unwrap();
        // Ligne 0 : index 1 et 2 ; ligne 1 : index 3 seul. Conforme.
        for x in 0..8 {
            paint(&mut p, x, 0, if x < 4 { 1 } else { 2 });
            paint(&mut p, x, 1, 3);
        }
        let codes = |p: &Project| {
            validate_project(p)
                .diagnostics
                .into_iter()
                .filter(|d| d.code == "block.colors")
                .map(|d| d.location.region)
                .collect::<Vec<_>>()
        };
        assert!(codes(&p).is_empty(), "{:?}", codes(&p));
        // Un 3ᵉ index sur la ligne 0 : seul ce groupe 8×1 est refusé.
        paint(&mut p, 7, 0, 3);
        assert_eq!(codes(&p), vec![Some(Rect::new(0, 0, 8, 1))]);
    }

    #[test]
    fn sam_bright_halves() {
        let (_, mode) = find_mode("sam-coupe", "sw-mode2").unwrap();
        let mut p = Project::new(
            "t",
            "sam-coupe",
            "sw-mode2",
            default_palette(mode),
            Size::new(8, 2),
            0,
        )
        .unwrap();
        // Ligne 0 : index 2 et 5 (même moitié) : conforme.
        for x in 0..8 {
            paint(&mut p, x, 0, if x < 4 { 2 } else { 5 });
        }
        // Ligne 1 : index 3 et 11 (moitiés différentes) : BRIGHT mélangé.
        for x in 0..8 {
            paint(&mut p, x, 1, if x < 4 { 3 } else { 11 });
        }
        let r = validate_project(&p);
        let codes: Vec<&str> = r.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&"sam.attr.bright"), "{codes:?}");
        assert!(!codes.contains(&"sam.attr.colors"));
        // Trois index dans une cellule 8×1 : trop de couleurs.
        paint(&mut p, 7, 0, 6);
        let r = validate_project(&p);
        let d = r
            .diagnostics
            .iter()
            .find(|d| d.code == "sam.attr.colors")
            .unwrap();
        // Le message compte des index (la règle), pas des couleurs.
        assert!(
            d.message
                .starts_with("3 index distincts dans une cellule de 8×1"),
            "{}",
            d.message
        );
        assert!(d.message.contains("index 6 ("), "{}", d.message);
    }

    fn fr() -> sprite_core::FrameRef {
        SpriteRef::new(0, 0).anim(0).frame(0)
    }

    fn paint(p: &mut Project, x: i32, y: i32, v: Px) {
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(x, y), Ink::Color(v), Transparency::Mask);
    }

    #[test]
    fn spectrum_two_colours_per_block_ok() {
        let mut p = spectrum_project(Size::new(16, 8));
        paint(&mut p, 1, 1, 2); // rouge dans le bloc 0 (avec le noir)
        paint(&mut p, 9, 1, 4); // vert dans le bloc 1
        let r = validate_project(&p);
        assert!(!r.has_errors(), "{:?}", r.diagnostics);
    }

    #[test]
    fn spectrum_third_colour_is_located_in_its_block() {
        let mut p = spectrum_project(Size::new(16, 16));
        paint(&mut p, 9, 9, 2);
        paint(&mut p, 10, 9, 4);
        let r = validate_project(&p);
        assert_eq!(r.error_count(), 1);
        let d = &r.diagnostics[0];
        assert_eq!(d.code, "spectrum.attr.colors");
        assert_eq!(d.location.region, Some(Rect::new(8, 8, 8, 8)));
        assert_eq!(d.location.frame, Some(0));
    }

    #[test]
    fn spectrum_bright_mix_detected_but_black_is_neutral() {
        let mut p = spectrum_project(Size::new(8, 8));
        paint(&mut p, 0, 0, 10); // rouge brillant + noir normal : OK
        assert!(!validate_project(&p).has_errors());
        paint(&mut p, 1, 0, 8); // noir brillant : même noir, OK
        assert!(!validate_project(&p).has_errors());
        let (_, mode) = find_mode("zx-spectrum", "sw-attr8x8").unwrap();
        let mut q = Project::new(
            "t",
            "zx-spectrum",
            "sw-attr8x8",
            default_palette(mode),
            Size::new(8, 8),
            7,
        )
        .unwrap();
        paint(&mut q, 0, 0, 10); // rouge brillant + blanc normal : erreur
        let r = validate_project(&q);
        assert_eq!(r.diagnostics[0].code, "spectrum.attr.bright");
    }

    #[test]
    fn transparent_pixels_do_not_count() {
        let mut p = spectrum_project(Size::new(8, 8));
        paint(&mut p, 0, 0, 2);
        paint(&mut p, 1, 0, 4);
        assert!(validate_project(&p).has_errors());
        let f = p.frame_mut(fr()).unwrap();
        for y in 0..8 {
            for x in 0..8 {
                if (x, y) != (0, 0) && (x, y) != (1, 0) {
                    f.paint(Point::new(x, y), Ink::Erase, Transparency::Mask);
                }
            }
        }
        // Reste rouge + vert opaques, le noir est devenu transparent : 2 couleurs.
        assert!(!validate_project(&p).has_errors());
    }

    #[test]
    fn spectrum_width_must_be_byte_aligned_and_palette_fixed() {
        let mut p = spectrum_project(Size::new(12, 8));
        let r = validate_project(&p);
        assert!(r.diagnostics.iter().any(|d| d.code == "sprite.size"));
        p.palettes[0].entries[3] = HwColor(1);
        let r = validate_project(&p);
        assert!(r.diagnostics.iter().any(|d| d.code == "palette.fixed"));
    }

    #[test]
    fn index_out_of_range_detected() {
        let (_, mode) = find_mode("c64", "hw-hires").unwrap();
        let mut p = Project::new(
            "t",
            "c64",
            "hw-hires",
            default_palette(mode),
            Size::new(24, 21),
            0,
        )
        .unwrap();
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(5, 6), Ink::Color(3), Transparency::Index(0));
        let r = validate_project(&p);
        let d = r
            .diagnostics
            .iter()
            .find(|d| d.code == "frame.index-range")
            .unwrap();
        assert_eq!(d.location.region, Some(Rect::new(5, 6, 1, 1)));
    }

    #[test]
    fn msx1_transparent_colour_as_sprite_colour_warns() {
        let (_, mode) = find_mode("msx1", "hw-sprite").unwrap();
        let mut p = Project::new(
            "t",
            "msx1",
            "hw-sprite",
            default_palette(mode),
            Size::new(16, 16),
            0,
        )
        .unwrap();
        assert!(validate_project(&p).diagnostics.is_empty());
        p.sheets[0].sprites[0].own_colors.insert(1, HwColor(0));
        assert!(
            validate_project(&p)
                .diagnostics
                .iter()
                .any(|d| d.code == "palette.invisible-colour")
        );
        p.sheets[0].sprites[0].own_colors.clear();
        p.palettes[0].entries[1] = HwColor(0);
        assert!(
            validate_project(&p)
                .diagnostics
                .iter()
                .any(|d| d.code == "palette.invisible-colour")
        );
        // Sur C64, le code 0 (noir) est une couleur visible.
        let (_, c64) = find_mode("c64", "hw-hires").unwrap();
        let mut q = Project::new(
            "t",
            "c64",
            "hw-hires",
            default_palette(c64),
            Size::new(24, 21),
            0,
        )
        .unwrap();
        q.palettes[0].entries[1] = HwColor(0);
        assert!(validate_project(&q).diagnostics.is_empty());
    }

    #[test]
    fn c64_size_is_fixed() {
        let (_, mode) = find_mode("c64", "hw-multicolor").unwrap();
        let p = Project::new(
            "t",
            "c64",
            "hw-multicolor",
            default_palette(mode),
            Size::new(24, 21),
            0,
        )
        .unwrap();
        assert!(
            validate_project(&p)
                .diagnostics
                .iter()
                .any(|d| d.code == "sprite.size")
        );
    }

    #[test]
    fn msx1_sprite_size_is_global() {
        let (_, mode) = find_mode("msx1", "hw-sprite").unwrap();
        let mut p = Project::new(
            "t",
            "msx1",
            "hw-sprite",
            default_palette(mode),
            Size::new(16, 16),
            0,
        )
        .unwrap();
        p.sheets[0]
            .sprites
            .push(sprite_core::Sprite::new("b", Size::new(16, 16), 0).unwrap());
        assert!(!validate_project(&p).has_errors());
        p.sheets[0]
            .sprites
            .push(sprite_core::Sprite::new("c", Size::new(8, 8), 0).unwrap());
        let r = validate_project(&p);
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.code == "project.uniform-size")
        );
    }

    #[test]
    fn direct_mode_rules() {
        let (_, mode) = find_mode("pc-modern", "rgb565").unwrap();
        let mut p = Project::new(
            "t",
            "pc-modern",
            "rgb565",
            default_palette(mode),
            Size::new(4, 4),
            Rgba8::BLACK.to_u32(),
        )
        .unwrap();
        assert!(!validate_project(&p).has_errors());
        p.frame_mut(fr())
            .unwrap()
            .pixels
            .set(Point::new(0, 0), Rgba8::new(3, 0, 0, 255).to_u32());
        p.frame_mut(fr())
            .unwrap()
            .pixels
            .set(Point::new(1, 0), Rgba8::new(0, 0, 0, 100).to_u32());
        let codes: Vec<_> = validate_project(&p)
            .diagnostics
            .iter()
            .map(|d| d.code)
            .collect();
        assert!(codes.contains(&"frame.quantization"));
        assert!(codes.contains(&"frame.alpha"));
    }

    #[test]
    fn planned_machine_is_rejected() {
        let p = Project::new(
            "t",
            "sam-coupe",
            "mode4",
            Palette::new("p", vec![]),
            Size::new(8, 8),
            0,
        )
        .unwrap();
        assert_eq!(
            validate_project(&p).diagnostics[0].code,
            "project.unknown-mode"
        );
    }

    #[test]
    fn location_description() {
        let p = spectrum_project(Size::new(8, 8));
        let loc = Location {
            sprite: Some(SpriteRef::new(0, 0)),
            anim: Some(0),
            frame: Some(2),
            region: Some(Rect::new(8, 0, 8, 8)),
            ..Location::default()
        };
        assert_eq!(
            loc.describe(Some(&p)),
            "sprite « sprite1 », animation « défaut », frame 3, zone (8, 0)–(15, 7)"
        );
    }

    fn amiga_project(mode_id: &str) -> Project {
        let (_, mode) = find_mode("amiga-ocs", mode_id).unwrap();
        Project::new(
            "t",
            "amiga-ocs",
            mode_id,
            default_palette(mode),
            Size::new(16, 2),
            crate::model::default_fill(mode),
        )
        .unwrap()
    }

    #[test]
    fn apple_hgr_groups_positive_and_negative() {
        let (_, mode) = find_mode("apple2e", "sw-hgr").unwrap();
        let mut p = Project::new(
            "t",
            "apple2e",
            "sw-hgr",
            default_palette(mode),
            Size::new(14, 1),
            0,
        )
        .unwrap();
        let fr = SpriteRef::new(0, 0).anim(0).frame(0);
        let paint = |p: &mut Project, x: i32, v: u32| {
            p.frame_mut(fr)
                .unwrap()
                .paint(Point::new(x, 0), Ink::Color(v), Transparency::Mask);
        };
        // Octet 0 (points logiques 0–2 et point pair de 3) : violet, vert,
        // blanc ; point 3 orange : son point impair (7) est dans l'octet 1.
        for (x, v) in [(0, 1), (1, 2), (2, 5), (3, 4), (4, 3)] {
            paint(&mut p, x, v);
        }
        assert!(!validate_project(&p).has_errors());
        // Point 3 bleu : point pair 6, dans l'octet 0 avec violet et vert.
        paint(&mut p, 3, 3);
        let r = validate_project(&p);
        let d = r
            .diagnostics
            .iter()
            .find(|d| d.code == "a2.hgr.groups")
            .expect("a2.hgr.groups");
        assert_eq!(d.location.region, Some(Rect::new(0, 0, 4, 1)));
        // Réparation : le groupe majoritaire (violet/vert) est gardé.
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let out = crate::repair::repair_frame(mode, &ctx, p.frame(fr).unwrap()).unwrap();
        *p.frame_mut(fr).unwrap() = out.frame;
        assert!(!validate_project(&p).has_errors());
        let v = p.frame(fr).unwrap().pixels.get(Point::new(3, 0)).unwrap();
        assert!([0, 1, 2, 5].contains(&v), "point 3 → {v}");
    }

    #[test]
    fn ham8_rule_positive_and_negative() {
        use crate::ham::{HamMode, rgba_of};
        let (_, mode) = find_mode("amiga-aga", "sw-ham8").unwrap();
        let mut p = Project::new(
            "t",
            "amiga-aga",
            "sw-ham8",
            default_palette(mode),
            Size::new(16, 1),
            crate::model::default_fill(mode),
        )
        .unwrap();
        assert_eq!(p.palettes[0].len(), 64);
        assert!(
            !validate_project(&p).has_errors(),
            "sprite noir = registre 0"
        );
        let fr = SpriteRef::new(0, 0).anim(0).frame(0);
        let ink = |c: u32| Ink::Color(rgba_of(HamMode::Ham8, c).to_u32());
        {
            let f = p.frame_mut(fr).unwrap();
            // Depuis le noir : bleu $FC, rouge $80, vert $40 (bits faibles 00).
            f.paint(Point::new(1, 0), ink(0x00_00_FC), Transparency::Mask);
            f.paint(Point::new(2, 0), ink(0x80_00_FC), Transparency::Mask);
            f.paint(Point::new(3, 0), ink(0x80_40_FC), Transparency::Mask);
        }
        assert!(!validate_project(&p).has_errors());
        // Une seule composante change, mais ses bits faibles (00 → 01) aussi.
        p.frame_mut(fr)
            .unwrap()
            .paint(Point::new(4, 0), ink(0x80_41_FC), Transparency::Mask);
        let r = validate_project(&p);
        let d = r
            .diagnostics
            .iter()
            .find(|d| d.code == "ham.unreachable")
            .expect("ham.unreachable");
        assert_eq!(d.location.region, Some(Rect::new(4, 0, 1, 1)));
        assert!(d.message.contains("HAM8"));
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let out = crate::repair::repair_frame(mode, &ctx, p.frame(fr).unwrap()).unwrap();
        *p.frame_mut(fr).unwrap() = out.frame;
        assert!(!validate_project(&p).has_errors());
        // 65 registres de base : refusé.
        p.palettes[0].entries.push(HwColor(0x123456));
        assert!(
            validate_project(&p)
                .diagnostics
                .iter()
                .any(|d| d.code == "palette.ham-base")
        );
    }

    #[test]
    fn new_errors_ignore_changes_inside_a_reported_zone() {
        let d = |code: &'static str, r: Rect, msg: &str| Diagnostic {
            severity: Severity::Error,
            code,
            message: msg.into(),
            suggestion: None,
            location: Location {
                region: Some(r),
                ..Location::default()
            },
        };
        let before = vec![d("ham.unreachable", Rect::new(4, 2, 7, 1), "3 pixels")];
        // Erreur réduite (moins de pixels, zone incluse) : pas nouvelle.
        let fewer = vec![d("ham.unreachable", Rect::new(5, 2, 3, 1), "1 pixel")];
        assert!(new_errors(&before, &fewer).is_empty());
        // Zone élargie, autre ligne, autre code : nouvelles.
        for after in [
            d("ham.unreachable", Rect::new(4, 2, 9, 1), "4 pixels"),
            d("ham.unreachable", Rect::new(4, 3, 7, 1), "3 pixels"),
            d("block.colors", Rect::new(4, 2, 7, 1), "3 pixels"),
        ] {
            assert_eq!(new_errors(&before, std::slice::from_ref(&after)).len(), 1);
        }
        // Les avertissements ne comptent pas.
        let mut w = d("x", Rect::new(0, 0, 1, 1), "");
        w.severity = Severity::Warning;
        assert!(new_errors(&[], &[w]).is_empty());
    }

    #[test]
    fn half_brite_palette_rule() {
        let mut p = amiga_project("sw-ehb");
        assert_eq!(p.palettes[0].len(), 64);
        assert!(!validate_project(&p).has_errors());
        // Pixel d'index 63 (demi-teinte) : permis.
        p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap()
            .paint(Point::new(0, 0), Ink::Color(63), Transparency::Mask);
        assert!(!validate_project(&p).has_errors());
        // Demi-teinte modifiée à la main : refusée, entrée localisée.
        p.palettes[0].entries[40] = HwColor(0xFFF);
        let r = validate_project(&p);
        let d = r
            .diagnostics
            .iter()
            .find(|d| d.code == "palette.half-brite")
            .expect("palette.half-brite");
        assert_eq!(d.location.palette_entry, Some(40));
        assert_eq!(crate::profiles::amiga::half_brite(0xFFF), 0x777);
        assert_eq!(crate::profiles::amiga::half_brite(0xE45), 0x722);
    }

    /// Agrandir le canevas d'un mode HAM (transparence par masque) : les
    /// pixels ajoutés sont masqués ; leur valeur (noir d'alpha nul) n'est
    /// jamais affichée et ne doit pas produire `frame.alpha` (bogue signalé :
    /// une erreur « alpha partiel » par frame après agrandissement).
    #[test]
    fn ham_canvas_growth_keeps_masked_pixels_valid() {
        use sprite_core::tools::transform::{Anchor, resize_canvas, rotate, shift};
        for (machine, mode_id) in [("amiga-ocs", "sw-ham6"), ("amiga-aga", "sw-ham8")] {
            let (_, mode) = find_mode(machine, mode_id).unwrap();
            assert_eq!(mode.transparency, Transparency::Mask);
            let mut p = Project::new(
                "t",
                machine,
                mode_id,
                default_palette(mode),
                Size::new(16, 2),
                crate::model::default_fill(mode),
            )
            .unwrap();
            let anim = &mut p.sheets[0].sprites[0].animations[0];
            anim.duplicate_frame(0).unwrap();
            anim.duplicate_frame(0).unwrap();
            assert!(!validate_project(&p).has_errors(), "{mode_id} : départ");
            let size = Size::new(32, 8);
            for f in &mut p.sheets[0].sprites[0].animations[0].frames {
                *f = resize_canvas(f, size, Anchor::Center, Transparency::Mask).unwrap();
                *f = shift(f, 3, 1, false, Transparency::Mask).unwrap();
                *f = rotate(f, 30.0, Transparency::Mask).unwrap();
            }
            p.sheets[0].sprites[0].size = size;
            let r = validate_project(&p);
            assert!(
                !r.has_errors(),
                "{mode_id} : {:?}",
                r.diagnostics
                    .iter()
                    .map(|d| (d.code, d.message.clone()))
                    .collect::<Vec<_>>()
            );
            // Un pixel visible d'alpha partiel reste une erreur.
            let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
            f.paint(
                Point::new(10, 4),
                Ink::Color(Rgba8::new(0, 0, 0, 128).to_u32()),
                Transparency::Mask,
            );
            assert!(
                validate_project(&p)
                    .diagnostics
                    .iter()
                    .any(|d| d.code == "frame.alpha"),
                "{mode_id} : alpha partiel visible"
            );
        }
    }

    #[test]
    fn ham6_rule_positive_and_negative() {
        use crate::ham::{HamMode, rgba_of};
        let mut p = amiga_project("sw-ham6");
        assert!(
            !validate_project(&p).has_errors(),
            "sprite noir = registre 0"
        );
        let fr = SpriteRef::new(0, 0).anim(0).frame(0);
        let ink = |c: u32| Ink::Color(rgba_of(HamMode::Ham6, c).to_u32());
        {
            let f = p.frame_mut(fr).unwrap();
            // Ligne 0 : noir, bleu → $00F, rouge → $80F, vert → $8AF.
            f.paint(Point::new(1, 0), ink(0x00F), Transparency::Mask);
            f.paint(Point::new(2, 0), ink(0x80F), Transparency::Mask);
            f.paint(Point::new(3, 0), ink(0x8AF), Transparency::Mask);
        }
        assert!(!validate_project(&p).has_errors());
        {
            let f = p.frame_mut(fr).unwrap();
            // Deux composantes à la fois, puis « modifier » après un trou.
            f.paint(Point::new(4, 0), ink(0x1BF), Transparency::Mask);
            f.paint(Point::new(6, 1), Ink::Erase, Transparency::Mask);
            f.paint(Point::new(7, 1), ink(0x00A), Transparency::Mask);
        }
        let r = validate_project(&p);
        let ham: Vec<_> = r
            .diagnostics
            .iter()
            .filter(|d| d.code == "ham.unreachable")
            .collect();
        assert_eq!(ham.len(), 2, "{ham:?}");
        assert_eq!(ham[0].location.region, Some(Rect::new(4, 0, 1, 1)));
        assert_eq!(ham[1].location.region, Some(Rect::new(7, 1, 1, 1)));
        // Réparation assistée : plus aucune erreur HAM.
        let (_, mode) = find_mode("amiga-ocs", "sw-ham6").unwrap();
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let out = crate::repair::repair_frame(mode, &ctx, p.frame(fr).unwrap()).unwrap();
        assert!(out.actions.iter().any(|a| a.contains("HAM6")));
        *p.frame_mut(fr).unwrap() = out.frame;
        assert!(!validate_project(&p).has_errors());
        // Plus de 16 registres de base : refusé.
        p.palettes[0].entries.push(HwColor(0x123));
        assert!(
            validate_project(&p)
                .diagnostics
                .iter()
                .any(|d| d.code == "palette.ham-base")
        );
    }
}
