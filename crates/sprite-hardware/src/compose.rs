//! Sprites composés : décomposition d'une image en sprites matériels.
//!
//! Un sprite composé (`sprite_core::Sprite::layers`) est dessiné comme
//! **une seule image** dans une palette logique étendue où chaque index
//! désigne une couche (`sprite_core::LayerKind::indices`). Ce module en tire
//! les sprites matériels, sans GUI et de façon **déterministe** :
//!
//! - [`decompose_frame`] : décomposition « au mieux » d'une frame (toujours
//!   des couches, plus la liste des problèmes localisés) ; elle sert à
//!   l'aperçu matériel et à la réparation ;
//! - [`decompose`] : décomposition stricte pour les exports (couches prêtes
//!   pour les encodeurs des modes simples, ou diagnostics) ;
//! - [`hardware_indices`] : ce que le circuit affiche, couches empilées selon
//!   la priorité matérielle, exprimé en index de l'image composée ;
//! - [`sprite_diagnostics`], [`frame_diagnostics`] : diagnostics de la
//!   validation (pile de couches, pixels non représentables) ;
//! - [`snap_pairs`] : peinture par paires de la couche multicolore ;
//! - [`repair`] : réparation explicite (mode assisté).
//!
//! ## Commodore 64 ([`CompositionRule::C64MulticolorHires`])
//!
//! Références : C. Bauer, *The MOS 6567/6569 video controller (VIC-II)*
//! (`vic-ii.txt`), § 3.8 ; C64-Wiki, *Sprite* ; clé `c64-vic` de
//! `docs/hardware/verification.md`. L'image mesure 24×21 pixels **haute
//! résolution**. Index 0 : transparent ; 1, 2, 3 : couche multicolore
//! (`$D025`, `$D027+n`, `$D026`) ; `3 + k` : couche haute résolution de rang
//! `k` (`$D027+n`). La pile va de l'avant vers l'arrière : la couche de rang
//! `r` devient le sprite matériel `base + r`, car le sprite de plus petit
//! numéro est devant (vic-ii.txt § 3.8.2). Toutes les couches ont la même
//! position et le même agrandissement.
//!
//! Règles de décomposition :
//!
//! 1. un pixel d'index `3 + k` va dans la couche haute résolution `k`
//!    (bit 1), et nulle part ailleurs ;
//! 2. dans la couche multicolore, la paire de pixels (x pair, x + 1) prend
//!    l'index multicolore commun des pixels de la paire qui en ont un : un
//!    sprite multicolore affiche ses pixels doubles en largeur (vic-ii.txt
//!    § 3.8, « the sprite's horizontal resolution is halved ») ;
//! 3. quand la paire a une valeur multicolore `v`, chacun de ses deux pixels
//!    doit valoir `v` ou appartenir à une couche haute résolution **placée
//!    devant** la couche multicolore ; sinon le circuit afficherait `v` à sa
//!    place : un pixel transparent ou d'un autre index multicolore donne
//!    `compose.c64-mc-pair`, un pixel d'une couche haute résolution placée
//!    **derrière** donne `compose.c64-hidden` ;
//! 4. un index qui n'appartient à aucune couche de la pile (couche absente)
//!    donne `compose.no-layer`.
//!
//! Choix « au mieux » (documentés, utilisés par l'aperçu et la réparation) :
//! deux index multicolores différents dans une paire → l'index du pixel de
//! **gauche** ; un pixel transparent ou masqué dans une paire multicolore
//! → la paire garde sa valeur multicolore ; un index sans couche n'est
//! affiché par aucune couche.
//!
//! Propriété (testée) : pour toute frame sans problème, [`hardware_indices`]
//! redonne exactement l'image composée.
//!
//! ## TMS9918A, MSX1 et TI-99/4A ([`CompositionRule::PriorityOverlay`])
//!
//! Références : MSX2 Technical Handbook, ch. 4, § 5.2.1 (*Number of sprites
//! to be displayed*) ; MSX Red Book, ch. 2 (*Sprites*, *VDP Status
//! Register*) ; TI VDP Programmer's Guide ; clé `tms9918` de
//! `docs/hardware/verification.md` (ADR-056). L'image a la taille des
//! sprites du mode (8×8 ou 16×16). Index 0 : transparent ; `k` : plan de rang
//! `k` (1 à 32), dont la couleur est l'octet 3 de sa table d'attributs. La
//! pile va de l'avant vers l'arrière : la couche de rang `r` devient le plan
//! `base + r`, car le plan de plus petit numéro est devant (« sprites with
//! the smallest numbers have the highest priority »). Tous les plans ont la
//! même position ; taille et agrandissement sont globaux.
//!
//! Règles de décomposition :
//!
//! 1. un pixel d'index `k` va dans le plan `k` (bit 1 du motif), et nulle
//!    part ailleurs : les autres plans sont transparents à cet endroit, si
//!    bien qu'**aucun pixel n'est jamais caché** par un autre plan de l'objet
//!    (il n'y a pas de pixels doubles comme sur le C64) ;
//! 2. le VDP n'affiche que les 4 premiers sprites d'une ligne (« up to 4
//!    sprites are placed in their order priority ») et compte un sprite sur
//!    toutes les lignes de sa plage verticale, motif vide compris (constaté
//!    dans openMSX et msxec, `sprite-verify msx1-composite`). Tous les plans
//!    d'un objet couvrent les mêmes lignes : ceux de rang 4 et plus (5ᵉ plan
//!    et suivants) ne sont **jamais** affichés. Un pixel d'un tel plan donne
//!    `compose.tms-line-limit` (le pixel serait perdu) ; une pile de plus de
//!    4 plans reçoit un avertissement `compose.tms-per-line` ;
//! 3. un index qui n'appartient à aucun plan de la pile donne
//!    `compose.no-layer`.
//!
//! Choix « au mieux » : un pixel d'un plan non affiché ou sans couche est
//! transparent dans l'aperçu matériel et après réparation.

use crate::model::{CompositionRule, ModeProfile};
use crate::profiles::{c64, msx1};
use crate::repair::RepairOutcome;
use crate::validate::{Diagnostic, Location, Severity, diag};
use sprite_core::{
    Frame, HwColor, LayerKind, LayerStack, Palette, Point, Project, Px, Raster, Rect, Size, Sprite,
    SpriteRef,
};
use sprite_i18n::{t, tr};
use std::borrow::Cow;

/// Pile de couches d'un sprite sans couches (`layers` absent) dans un mode
/// composé : C64, **une couche multicolore** (le sprite multicolore simple) ;
/// TMS9918A, **un plan** d'index 1 (le sprite monochrome simple).
pub fn default_stack(rule: CompositionRule) -> LayerStack {
    match rule {
        CompositionRule::C64MulticolorHires { .. } => LayerStack::new([LayerKind::C64Multicolor]),
        CompositionRule::PriorityOverlay { .. } => {
            LayerStack::new([LayerKind::TmsPlane { slot: 1 }])
        }
    }
}

/// Pile effective d'un sprite : sa pile, ou [`default_stack`] s'il n'en a
/// pas.
pub fn effective_stack(rule: CompositionRule, sprite: &Sprite) -> Cow<'_, LayerStack> {
    match &sprite.layers {
        Some(stack) => Cow::Borrowed(stack),
        None => Cow::Owned(default_stack(rule)),
    }
}

/// Nombre de sprites matériels (canaux) qu'occupe un sprite dans `mode` :
/// le nombre de couches dans un mode composé, 1 sinon.
pub fn channels(mode: &ModeProfile, sprite: &Sprite) -> usize {
    mode.composition
        .map_or(1, |rule| effective_stack(rule, sprite).len().max(1))
}

/// Libellé d'une couche (« Multicolore », « Haute résolution 2 », « Plan
/// 3 »), suivi de son nom libre s'il y en a un, dans la langue courante.
pub fn layer_label(kind: LayerKind, name: &str) -> String {
    let base = match kind {
        LayerKind::C64Multicolor => t("Multicolore").to_owned(),
        LayerKind::C64Hires { slot } => tr!("Haute résolution {slot}"),
        LayerKind::TmsPlane { slot } => tr!("Plan {slot}"),
    };
    if name.is_empty() {
        base
    } else {
        format!("{base} « {name} »")
    }
}

/// Remplace la pile de couches d'un sprite par `stack` et **efface** les
/// pixels dont l'index n'appartient plus à aucune couche (index de couche 1
/// à [`CompositionRule::max_index`] : 10 sur le C64, 32 sur le TMS9918A ; les
/// autres index sont signalés par la validation). Une pile égale
/// à [`default_stack`] est enregistrée comme `None` (sprite simple).
/// Retourne le nombre de pixels effacés.
///
/// ```
/// use sprite_core::{LayerKind, LayerStack, Point, Size, Sprite};
/// use sprite_hardware::compose::set_layers;
/// use sprite_hardware::model::CompositionRule;
/// let rule = CompositionRule::C64MulticolorHires { max_sprites: 8 };
/// let mut s = Sprite::new("s", Size::new(24, 21), 0).unwrap();
/// s.animations[0].frames[0].pixels.set(Point::new(0, 0), 2);
/// let erased = set_layers(rule, &mut s, LayerStack::new([LayerKind::C64Hires { slot: 1 }]));
/// assert_eq!(erased, 1);
/// assert!(s.layers.is_some());
/// ```
pub fn set_layers(rule: CompositionRule, sprite: &mut Sprite, stack: LayerStack) -> usize {
    let max = rule.max_index();
    let mut erased = 0;
    for frame in sprite.animations.iter_mut().flat_map(|a| &mut a.frames) {
        for v in frame.pixels.data_mut() {
            if *v != 0 && *v <= max && stack.layer_of(*v).is_none() {
                *v = 0;
                erased += 1;
            }
        }
    }
    sprite.layers = (stack != default_stack(rule)).then_some(stack);
    erased
}

/// Lit une pile de couches écrite de l'avant vers l'arrière, éléments
/// séparés par des virgules : `mc` (couche multicolore C64), `hiresK`
/// (couche haute résolution C64 de rang K, 1 à 7) ou `planK` (plan TMS9918A
/// de rang K, 1 à 32). Exemples : `hires1,mc,hires2`, `plan1,plan2,plan3`.
/// Les types admis par le mode sont vérifiés par [`stack_diagnostics`].
///
/// # Erreurs
/// Élément inconnu (message dans la langue courante).
///
/// ```
/// use sprite_core::LayerKind;
/// use sprite_hardware::compose::{parse_stack, stack_spec};
/// let s = parse_stack("hires1, mc").unwrap();
/// assert_eq!(s.layers[1].kind, LayerKind::C64Multicolor);
/// assert_eq!(stack_spec(&s), "hires1,mc");
/// assert!(parse_stack("hires1,xx").is_err());
/// let t = parse_stack("plan2,plan1").unwrap();
/// assert_eq!(t.layers[0].kind, LayerKind::TmsPlane { slot: 2 });
/// assert_eq!(stack_spec(&t), "plan2,plan1");
/// ```
pub fn parse_stack(text: &str) -> Result<LayerStack, String> {
    let kinds = text
        .split(',')
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(|w| match w.to_ascii_lowercase().as_str() {
            "mc" => Ok(LayerKind::C64Multicolor),
            other => {
                let slot = |prefix: &str| other.strip_prefix(prefix)?.parse::<u8>().ok();
                slot("hires")
                    .map(|slot| LayerKind::C64Hires { slot })
                    .or_else(|| slot("plan").map(|slot| LayerKind::TmsPlane { slot }))
                    .ok_or_else(|| {
                        tr!(
                            "couche « {w} » inconnue (attendu : mc ou hires1 à hires7 sur le C64, plan1 à plan32 sur le TMS9918A)"
                        )
                    })
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(LayerStack::new(kinds))
}

/// Écriture d'une pile au format lu par [`parse_stack`].
pub fn stack_spec(stack: &LayerStack) -> String {
    stack
        .layers
        .iter()
        .map(|l| match l.kind {
            LayerKind::C64Multicolor => "mc".to_owned(),
            LayerKind::C64Hires { slot } => format!("hires{slot}"),
            LayerKind::TmsPlane { slot } => format!("plan{slot}"),
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Problème de représentation d'un pixel ou d'une paire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposeProblem {
    /// Index qui n'appartient à aucune couche de la pile.
    NoLayer {
        /// Index du pixel.
        index: Px,
    },
    /// Paire multicolore incohérente : deux index multicolores différents,
    /// ou un pixel transparent à côté d'un pixel multicolore (le circuit
    /// afficherait la couleur multicolore sur les deux).
    McPair {
        /// Index du pixel de gauche (x pair).
        left: Px,
        /// Index du pixel de droite.
        right: Px,
    },
    /// Pixel d'une couche haute résolution placée **derrière** la couche
    /// multicolore, masqué par la valeur multicolore de sa paire.
    Hidden {
        /// Index du pixel masqué.
        index: Px,
        /// Valeur multicolore de la paire, affichée à sa place.
        by: Px,
    },
    /// TMS9918A : pixel d'un plan qui n'est pas affiché, parce que le VDP
    /// n'affiche que les 4 premiers sprites d'une ligne et que tous les plans
    /// de l'objet couvrent les mêmes lignes.
    LineLimit {
        /// Index du pixel (= rang du plan dans la palette).
        index: Px,
        /// Rang du plan dans la pile (0 = devant ; 4 et plus ici).
        rank: usize,
    },
}

impl ComposeProblem {
    /// Code stable du diagnostic correspondant.
    pub fn code(self) -> &'static str {
        match self {
            ComposeProblem::NoLayer { .. } => "compose.no-layer",
            ComposeProblem::McPair { .. } => "compose.c64-mc-pair",
            ComposeProblem::Hidden { .. } => "compose.c64-hidden",
            ComposeProblem::LineLimit { .. } => "compose.tms-line-limit",
        }
    }
}

/// Problème localisé (coordonnées de l'image composée : pixel, ou paire de
/// pixels 2×1 de la couche multicolore).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComposeIssue {
    /// Nature du problème.
    pub problem: ComposeProblem,
    /// Pixel ou paire concernés.
    pub region: Rect,
}

/// Pixels d'une couche décomposée, dans le **mode simple** de la couche :
/// C64 haute résolution 24×21 (index 0/1) ou multicolore 12×21 (index 0 à
/// 3, valeur de la paire de bits) ; plan TMS9918A 8×8 ou 16×16 (index 0/1).
#[derive(Debug, Clone, PartialEq)]
pub struct LayerPixels {
    /// Rang dans la pile (0 = devant).
    pub rank: usize,
    /// Nature de la couche.
    pub kind: LayerKind,
    /// Pixels dans le mode simple.
    pub frame: Frame,
    /// Faux si le circuit n'affiche jamais la couche : plan TMS9918A de rang
    /// 4 ou plus (5ᵉ sprite de chacune de ses lignes). Toujours vrai sur le
    /// C64.
    pub displayed: bool,
}

/// Décomposition d'une frame : une entrée par couche de la pile (dans
/// l'ordre de la pile) et les problèmes rencontrés (vides si la frame est
/// représentable).
#[derive(Debug, Clone, PartialEq)]
pub struct Decomposition {
    /// Couches, de l'avant vers l'arrière.
    pub layers: Vec<LayerPixels>,
    /// Problèmes, dans l'ordre de balayage (ligne par ligne).
    pub issues: Vec<ComposeIssue>,
}

/// Rang de la couche multicolore et ensemble des rangs haute résolution
/// placés devant elle.
fn mc_rank(stack: &LayerStack) -> Option<usize> {
    stack
        .layers
        .iter()
        .position(|l| l.kind == LayerKind::C64Multicolor)
}

/// Décompose une frame « au mieux » selon la règle et la pile (voir la
/// documentation du module pour les règles et les choix). Ne modifie pas la
/// frame ; ne panique pas sur une taille inattendue (la taille est vérifiée
/// par ailleurs, `sprite.size`).
///
/// ```
/// use sprite_core::{Frame, LayerKind, LayerStack, Point, Size};
/// use sprite_hardware::compose::decompose_frame;
/// use sprite_hardware::model::CompositionRule;
/// let rule = CompositionRule::C64MulticolorHires { max_sprites: 8 };
/// // Contour haute résolution (index 4) devant un corps multicolore.
/// let stack = LayerStack::new([LayerKind::C64Hires { slot: 1 }, LayerKind::C64Multicolor]);
/// let mut f = Frame::new(Size::new(24, 21), 0).unwrap();
/// f.pixels.set(Point::new(2, 0), 2);
/// f.pixels.set(Point::new(3, 0), 2);
/// f.pixels.set(Point::new(4, 0), 4);
/// let d = decompose_frame(rule, &stack, &f);
/// assert!(d.issues.is_empty());
/// assert_eq!(d.layers[0].frame.pixels.get(Point::new(4, 0)), Some(1));
/// assert_eq!(d.layers[1].frame.pixels.get(Point::new(1, 0)), Some(2));
/// ```
pub fn decompose_frame(rule: CompositionRule, stack: &LayerStack, frame: &Frame) -> Decomposition {
    match rule {
        CompositionRule::C64MulticolorHires { .. } => decompose_c64(stack, frame),
        CompositionRule::PriorityOverlay { per_line, .. } => {
            decompose_tms(stack, frame, usize::from(per_line), rule.max_index())
        }
    }
}

/// Frame d'une couche décomposée (sans masque ni événements).
fn layer_frame(pixels: Raster<Px>, source: &Frame) -> Frame {
    Frame {
        pixels,
        mask: None,
        duration_ms: source.duration_ms,
        events: Vec::new(),
    }
}

/// Décomposition TMS9918A (voir la documentation du module) : un plan par
/// couche, bit 1 là où l'image porte l'index du plan.
fn decompose_tms(stack: &LayerStack, frame: &Frame, per_line: usize, max: Px) -> Decomposition {
    let size = frame.size();
    let at = |p: Point| frame.pixels.get(p).unwrap_or(0);
    let mut layers = Vec::with_capacity(stack.len());
    for (rank, layer) in stack.layers.iter().enumerate() {
        if let Ok(pixels) = Raster::from_fn(size, |p| Px::from(layer.kind.owns(at(p)))) {
            layers.push(LayerPixels {
                rank,
                kind: layer.kind,
                frame: layer_frame(pixels, frame),
                displayed: rank < per_line,
            });
        }
    }
    let mut issues = Vec::new();
    for p in size.rect().points() {
        let v = at(p);
        if v == 0 || v > max {
            // Au-delà de la palette du mode : `frame.index-range` le signale.
            continue;
        }
        let problem = match stack.layer_of(v) {
            None => ComposeProblem::NoLayer { index: v },
            Some(rank) if rank >= per_line => ComposeProblem::LineLimit { index: v, rank },
            Some(_) => continue,
        };
        issues.push(ComposeIssue {
            problem,
            region: Rect::new(p.x, p.y, 1, 1),
        });
    }
    Decomposition { layers, issues }
}

fn decompose_c64(stack: &LayerStack, frame: &Frame) -> Decomposition {
    let size = frame.size();
    let (w, h) = (size.width as i32, size.height as i32);
    let at = |x: i32, y: i32| frame.pixels.get(Point::new(x, y)).unwrap_or(0);
    let mc = mc_rank(stack);
    let is_mc = |v: Px| mc.is_some() && (1..=3).contains(&v);
    // Couche haute résolution devant (true) ou derrière (false) la couche
    // multicolore ; `None` si l'index n'est pas haute résolution de la pile.
    let hires_front = |v: Px| -> Option<bool> {
        let r = stack.layer_of(v)?;
        match stack.layers[r].kind {
            LayerKind::C64Hires { .. } => Some(mc.is_none_or(|m| r < m)),
            LayerKind::C64Multicolor | LayerKind::TmsPlane { .. } => None,
        }
    };
    let mut issues = Vec::new();
    let mut layers = Vec::with_capacity(stack.len());
    for (rank, layer) in stack.layers.iter().enumerate() {
        let pixels = match layer.kind {
            // Un plan TMS9918A n'a rien à faire ici (`compose.stack`) : il est
            // décomposé comme une couche d'un seul index.
            LayerKind::C64Hires { .. } | LayerKind::TmsPlane { .. } => {
                Raster::from_fn(size, |p| Px::from(layer.kind.owns(at(p.x, p.y))))
            }
            LayerKind::C64Multicolor => {
                Raster::from_fn(Size::new(size.width.div_ceil(2).max(1), size.height), |p| {
                    let (l, r) = (at(2 * p.x, p.y), at(2 * p.x + 1, p.y));
                    match (is_mc(l), is_mc(r)) {
                        (true, _) => l,
                        (false, true) => r,
                        (false, false) => 0,
                    }
                })
            }
        };
        if let Ok(pixels) = pixels {
            layers.push(LayerPixels {
                rank,
                kind: layer.kind,
                frame: layer_frame(pixels, frame),
                displayed: true,
            });
        }
    }
    for y in 0..h {
        // Index sans couche (au-delà de l'index 10, `frame.index-range` les
        // signale déjà).
        for x in 0..w {
            let v = at(x, y);
            let max = LayerKind::C64_HIRES_BASE + Px::from(c64::SPRITE_COUNT - 1);
            if v != 0 && v <= max && stack.layer_of(v).is_none() {
                issues.push(ComposeIssue {
                    problem: ComposeProblem::NoLayer { index: v },
                    region: Rect::new(x, y, 1, 1),
                });
            }
        }
        if mc.is_none() {
            continue;
        }
        for x0 in (0..w).step_by(2) {
            let l = at(x0, y);
            let r = if x0 + 1 < w { at(x0 + 1, y) } else { l };
            let value = match (is_mc(l), is_mc(r)) {
                (true, _) => l,
                (false, true) => r,
                (false, false) => continue,
            };
            let pair = Rect::new(x0, y, if x0 + 1 < w { 2 } else { 1 }, 1);
            let mut pair_bad = false;
            for (x, v) in [(x0, l), (x0 + 1, r)] {
                if x >= w || v == value {
                    continue;
                }
                match hires_front(v) {
                    Some(true) => {}
                    Some(false) => issues.push(ComposeIssue {
                        problem: ComposeProblem::Hidden {
                            index: v,
                            by: value,
                        },
                        region: Rect::new(x, y, 1, 1),
                    }),
                    // Transparent ou autre index multicolore. Un index sans
                    // couche est déjà signalé (`NoLayer`).
                    None if v == 0 || is_mc(v) => pair_bad = true,
                    None => {}
                }
            }
            if pair_bad {
                issues.push(ComposeIssue {
                    problem: ComposeProblem::McPair { left: l, right: r },
                    region: pair,
                });
            }
        }
    }
    Decomposition { layers, issues }
}

/// Image affichée par le circuit, en **index de l'image composée** (0 =
/// transparent), à la taille de `frame` (la frame décomposée) : les
/// couches de `decomposition` sont empilées selon la priorité matérielle
/// (rang 0 devant), sans les couches que le circuit n'affiche pas
/// ([`LayerPixels::displayed`]). Seules les couches dont le rang satisfait
/// `visible` sont affichées (visibilité des couches dans l'éditeur ; elle ne
/// modifie jamais les données, et masquer une couche ne fait pas apparaître
/// un plan TMS9918A au-delà du 4ᵉ).
pub fn hardware_indices(
    decomposition: &Decomposition,
    frame: &Frame,
    visible: impl Fn(usize) -> bool,
) -> Raster<Px> {
    let shown = |p: Point| -> Px {
        for lp in decomposition
            .layers
            .iter()
            .filter(|l| l.displayed && visible(l.rank))
        {
            match lp.kind {
                LayerKind::C64Hires { .. } | LayerKind::TmsPlane { .. } => {
                    if lp.frame.pixels.get(p) == Some(1) {
                        return lp.kind.indices().first().copied().unwrap_or(0);
                    }
                }
                LayerKind::C64Multicolor => {
                    let v = lp.frame.pixels.get(Point::new(p.x / 2, p.y)).unwrap_or(0);
                    if v != 0 {
                        return v;
                    }
                }
            }
        }
        0
    };
    let mut out = frame.pixels.clone();
    for p in frame.size().rect().points() {
        out.set(p, shown(p));
    }
    out
}

/// Couche prête pour un encodeur de mode simple.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerFrame {
    /// Rang dans la pile (0 = devant) : la couche devient le sprite matériel
    /// `base + rang` (le plus petit numéro est devant sur le VIC-II).
    pub rank: usize,
    /// Nature de la couche.
    pub kind: LayerKind,
    /// Mode simple de la couche (`c64/hw-hires`, `c64/hw-multicolor` ou
    /// `msx1/hw-sprite`), dont l'encodeur existant sert tel quel.
    pub mode: &'static ModeProfile,
    /// Pixels dans le mode simple.
    pub frame: Frame,
    /// Palette de la couche dans le mode simple, avec les **codes
    /// effectifs** (couleurs propres comprises) : C64 haute résolution
    /// `[transparent, $D027+n]`, multicolore `[transparent, $D025, $D027+n,
    /// $D026]` ; plan TMS9918A `[transparent, couleur d'attribut]`.
    pub palette: Palette,
    /// Décalage de la couche par rapport à la position du sprite composé, en
    /// pixels (toujours (0, 0) sur le C64 et le TMS9918A : couches
    /// superposées).
    pub offset: Point,
}

/// Mode simple d'une couche (encodeur réutilisé) et identifiant de ce mode.
fn simple_mode(kind: LayerKind) -> (&'static str, Option<&'static ModeProfile>) {
    let (modes, id) = match kind {
        LayerKind::C64Multicolor => (c64::MODES, "hw-multicolor"),
        LayerKind::C64Hires { .. } => (c64::MODES, "hw-hires"),
        LayerKind::TmsPlane { .. } => (msx1::MODES, "hw-sprite"),
    };
    (id, modes.iter().find(|m| m.id == id))
}

/// Décompose une frame d'un sprite pour l'export : couches prêtes pour les
/// encodeurs des modes simples, ou diagnostics (localisés dans `loc`) si la
/// frame n'est pas représentable ou si le mode n'a pas de règle de
/// composition.
///
/// # Erreurs
/// Diagnostics de sévérité [`Severity::Error`].
pub fn decompose(
    mode: &'static ModeProfile,
    project: &Project,
    sprite: &Sprite,
    frame: &Frame,
    loc: Location,
) -> Result<Vec<LayerFrame>, Vec<Diagnostic>> {
    let Some(rule) = mode.composition else {
        return Err(vec![diag(
            Severity::Error,
            "compose.no-rule",
            tr!("le mode {} n'a pas de sprites composés", mode.id),
            None,
            loc,
        )]);
    };
    let stack = effective_stack(rule, sprite);
    // Les avertissements (plans jamais affichés mais vides) n'empêchent pas
    // l'export.
    let mut errors: Vec<Diagnostic> = stack_diagnostics(rule, &stack, loc)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    let d = decompose_frame(rule, &stack, frame);
    errors.extend(issue_diagnostics(&d.issues, loc));
    if !errors.is_empty() {
        return Err(errors);
    }
    let ctx = crate::context::ColorContext::for_sprite(mode, project, sprite);
    let code = |i: Px| ctx.codes.get(i as usize).copied().unwrap_or(HwColor(0));
    let mut out = Vec::with_capacity(d.layers.len());
    for lp in d.layers {
        let entries = match lp.kind {
            LayerKind::C64Multicolor => vec![code(0), code(1), code(2), code(3)],
            LayerKind::C64Hires { slot } => {
                vec![code(0), code(LayerKind::C64_HIRES_BASE + Px::from(slot))]
            }
            LayerKind::TmsPlane { slot } => vec![code(0), code(Px::from(slot))],
        };
        let (id, simple) = simple_mode(lp.kind);
        let Some(simple) = simple else {
            return Err(vec![diag(
                Severity::Error,
                "compose.internal",
                tr!("mode simple {id} introuvable"),
                None,
                loc,
            )]);
        };
        out.push(LayerFrame {
            rank: lp.rank,
            kind: lp.kind,
            mode: simple,
            frame: lp.frame,
            palette: Palette::new(layer_label(lp.kind, ""), entries),
            offset: Point::new(0, 0),
        });
    }
    Ok(out)
}

/// Diagnostics de la pile de couches (code `compose.stack`, erreurs) : trop
/// de couches, type de couche étranger à la technique, rang hors limites
/// (haute résolution C64 : 1 à 7 ; plan TMS9918A : 1 à 32), pile vide.
/// TMS9918A : une pile de plus de 4 plans reçoit en plus l'**avertissement**
/// `compose.tms-per-line` (seuls les 4 premiers plans de la pile sont affichés ;
/// les pixels des plans suivants sont des erreurs `compose.tms-line-limit` des
/// frames).
pub fn stack_diagnostics(
    rule: CompositionRule,
    stack: &LayerStack,
    loc: Location,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut push = |message: String, suggestion: &str| {
        out.push(diag(
            Severity::Error,
            "compose.stack",
            message,
            Some(suggestion),
            loc,
        ));
    };
    if stack.is_empty() {
        push(
            t("sprite composé sans couche").to_owned(),
            t("ajouter une couche (dialogue « Couches… »)"),
        );
    }
    for l in stack.layers.iter().filter(|l| !rule.admits(l.kind)) {
        push(
            tr!(
                "couche « {} » étrangère à la technique de ce mode",
                layer_label(l.kind, &l.name)
            ),
            t("recréer les couches dans le dialogue « Couches… »"),
        );
    }
    match rule {
        CompositionRule::C64MulticolorHires { max_sprites } => {
            if stack.len() > usize::from(max_sprites) {
                push(
                    tr!(
                        "{} couches pour {max_sprites} sprites matériels : chaque couche est un sprite du VIC-II",
                        stack.len()
                    ),
                    t("retirer des couches"),
                );
            }
            for l in &stack.layers {
                if let LayerKind::C64Hires { slot } = l.kind
                    && !(1..max_sprites).contains(&slot)
                {
                    push(
                        tr!(
                            "rang de couche haute résolution {slot} hors de 1 à {}",
                            max_sprites - 1
                        ),
                        t("recréer la couche dans le dialogue « Couches… »"),
                    );
                }
            }
        }
        CompositionRule::PriorityOverlay {
            max_sprites,
            per_line,
        } => {
            if stack.len() > usize::from(max_sprites) {
                push(
                    tr!(
                        "{} plans pour {max_sprites} sprites matériels : chaque plan est un sprite du VDP",
                        stack.len()
                    ),
                    t("retirer des plans"),
                );
            }
            for l in &stack.layers {
                if let LayerKind::TmsPlane { slot } = l.kind
                    && !(1..=max_sprites).contains(&slot)
                {
                    push(
                        tr!("rang de plan {slot} hors de 1 à {max_sprites}"),
                        t("recréer le plan dans le dialogue « Couches… »"),
                    );
                }
            }
            if stack.len() > usize::from(per_line) {
                out.push(diag(
                    Severity::Warning,
                    "compose.tms-per-line",
                    tr!(
                        "{} plans : l'objet occupe {} sprites sur chacune de ses lignes, mais le VDP n'en affiche que {per_line} par ligne ; seuls les {per_line} premiers plans de la pile (devant) seront affichés",
                        stack.len(),
                        stack.len()
                    ),
                    Some(t(
                        "garder 4 plans au plus (le multiplexage par alternance d'images n'est pas géré)",
                    )),
                    loc,
                ));
            }
        }
    }
    out
}

/// Regroupe les problèmes en diagnostics : un par ligne et par code pour
/// les paires et les pixels masqués (zone englobante des pixels fautifs de
/// la ligne), un par index pour les index sans couche (zone englobante).
/// Le regroupement par ligne permet au mode strict d'accepter une
/// correction progressive (voir `Diagnostic::covered_by`).
fn issue_diagnostics(issues: &[ComposeIssue], loc: Location) -> Vec<Diagnostic> {
    use std::collections::BTreeMap;
    // (code, clé) → (nombre, zone, premier problème)
    let mut groups: BTreeMap<(&'static str, i64), (usize, Rect, ComposeIssue)> = BTreeMap::new();
    for issue in issues {
        let key = match issue.problem {
            ComposeProblem::NoLayer { index } => i64::from(index),
            ComposeProblem::McPair { .. }
            | ComposeProblem::Hidden { .. }
            | ComposeProblem::LineLimit { .. } => i64::from(issue.region.y),
        };
        groups
            .entry((issue.problem.code(), key))
            .and_modify(|(n, r, _)| {
                *n += 1;
                *r = union(*r, issue.region);
            })
            .or_insert((1, issue.region, *issue));
    }
    let mut out: Vec<Diagnostic> = groups
        .into_values()
        .map(|(count, region, first)| {
            let loc = Location {
                region: Some(region),
                ..loc
            };
            let (message, suggestion) = match first.problem {
                ComposeProblem::NoLayer { index } => (
                    tr!(
                        "{count} pixel(s) utilisent l'index {index}, qui n'appartient à aucune couche du sprite"
                    ),
                    t("ajouter la couche correspondante (dialogue « Couches… ») ou repeindre ces pixels"),
                ),
                ComposeProblem::McPair { left, right } => (
                    tr!(
                        "ligne {} : {count} paire(s) multicolore(s) incohérente(s) ; première : pixels {} et {} (index {left} et {right}) — un sprite multicolore affiche ses pixels deux par deux",
                        first.region.y,
                        first.region.x,
                        first.region.x + 1
                    ),
                    t("peindre les deux pixels de la paire du même index multicolore, ou mettre un pixel d'une couche haute résolution placée devant ; réparation : uniformiser la paire"),
                ),
                ComposeProblem::Hidden { index, by } => (
                    tr!(
                        "ligne {} : {count} pixel(s) d'une couche haute résolution placée derrière sont masqués par la couche multicolore ; premier : pixel {} (index {index} sous l'index {by})",
                        first.region.y,
                        first.region.x
                    ),
                    t("placer cette couche devant la couche multicolore, ou rendre la paire multicolore transparente"),
                ),
                ComposeProblem::LineLimit { index, rank } => (
                    tr!(
                        "ligne {} : {count} pixel(s) de plans non affichés ; premier : pixel {} (index {index}, plan placé en position {} de la pile) — le VDP n'affiche que 4 sprites par ligne et tous les plans de l'objet couvrent les mêmes lignes",
                        first.region.y,
                        first.region.x,
                        rank + 1
                    ),
                    t("monter ce plan parmi les 4 premiers de la pile, repeindre ces pixels avec un des 4 premiers plans, ou réparer (pixels rendus transparents)"),
                ),
            };
            diag(Severity::Error, first.problem.code(), message, Some(suggestion), loc)
        })
        .collect();
    // Ordre stable : par ligne puis par code (les groupes d'index après).
    out.sort_by_key(|d| {
        (
            d.location.region.map_or(i32::MAX, |r| r.y),
            d.code,
            d.location.region.map_or(0, |r| r.x),
        )
    });
    out
}

fn union(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = a.right().max(b.right());
    let y1 = a.bottom().max(b.bottom());
    Rect::new(x0, y0, (x1 - x0) as u32, (y1 - y0) as u32)
}

/// Diagnostics de décomposition d'une frame (pixels non représentables),
/// localisés dans `loc`. Vide si le mode n'a pas de règle de composition.
pub fn frame_diagnostics(
    mode: &ModeProfile,
    sprite: &Sprite,
    frame: &Frame,
    loc: Location,
) -> Vec<Diagnostic> {
    let Some(rule) = mode.composition else {
        return Vec::new();
    };
    let stack = effective_stack(rule, sprite);
    let d = decompose_frame(rule, &stack, frame);
    issue_diagnostics(&d.issues, loc)
}

/// Diagnostics d'un sprite d'un mode composé : pile de couches, puis
/// chaque frame. Un sprite qui porte des couches dans un mode **sans**
/// composition reçoit un avertissement `sprite.layers-ignored`.
pub fn sprite_diagnostics(
    mode: &ModeProfile,
    project: &Project,
    sref: SpriteRef,
) -> Vec<Diagnostic> {
    let Ok(sprite) = project.sprite(sref) else {
        return Vec::new();
    };
    let base = Location {
        sprite: Some(sref),
        ..Location::default()
    };
    let Some(rule) = mode.composition else {
        if sprite.layers.is_some() {
            return vec![diag(
                Severity::Warning,
                "sprite.layers-ignored",
                t(
                    "le sprite a des couches, mais ce mode n'a pas de sprites composés : elles sont ignorées",
                ),
                Some(t(
                    "convertir le projet vers un mode composé, ou supprimer les couches",
                )),
                base,
            )];
        }
        return Vec::new();
    };
    let stack = effective_stack(rule, sprite);
    let mut out = stack_diagnostics(rule, &stack, base);
    for (ai, anim) in sprite.animations.iter().enumerate() {
        for (fi, frame) in anim.frames.iter().enumerate() {
            let loc = Location {
                anim: Some(ai),
                frame: Some(fi),
                ..base
            };
            let d = decompose_frame(rule, &stack, frame);
            out.extend(issue_diagnostics(&d.issues, loc));
        }
    }
    out
}

/// Peinture par paires de la couche multicolore : après un trait qui a
/// changé un seul des deux pixels d'une paire, le second suit, pour que la
/// paire reste représentable :
///
/// - pixel peint d'un index multicolore `v` → l'autre pixel prend `v`, sauf
///   s'il appartient à une couche haute résolution placée devant (il reste
///   visible par-dessus) ;
/// - pixel multicolore effacé → l'autre pixel est effacé s'il était
///   multicolore.
///
/// Les paires dont les deux pixels ont changé ne sont pas touchées (le
/// trait les a peintes entièrement). Retourne le nombre de pixels modifiés.
/// Sans effet hors d'un mode composé ou sans couche multicolore.
pub fn snap_pairs(
    rule: CompositionRule,
    stack: &LayerStack,
    before: &Frame,
    after: &mut Frame,
) -> usize {
    match rule {
        CompositionRule::C64MulticolorHires { .. } => {}
        // Pas de pixels doubles sur le TMS9918A.
        CompositionRule::PriorityOverlay { .. } => return 0,
    }
    let Some(mc) = mc_rank(stack) else {
        return 0;
    };
    if before.size() != after.size() {
        return 0;
    }
    let size = after.size();
    let is_mc = |v: Px| (1..=3).contains(&v);
    let front = |v: Px| {
        stack
            .layer_of(v)
            .is_some_and(|r| r < mc && matches!(stack.layers[r].kind, LayerKind::C64Hires { .. }))
    };
    let mut changed = 0;
    for y in 0..size.height as i32 {
        for x0 in (0..size.width as i32 - 1).step_by(2) {
            let (pl, pr) = (Point::new(x0, y), Point::new(x0 + 1, y));
            let get = |f: &Frame, p| f.pixels.get(p).unwrap_or(0);
            let cl = get(before, pl) != get(after, pl);
            let cr = get(before, pr) != get(after, pr);
            let (p, q) = match (cl, cr) {
                (true, false) => (pl, pr),
                (false, true) => (pr, pl),
                _ => continue,
            };
            let (v, old, other) = (get(after, p), get(before, p), get(after, q));
            let new_other = if is_mc(v) {
                (!front(other) && other != v).then_some(v)
            } else if v == 0 && is_mc(old) {
                is_mc(other).then_some(0)
            } else {
                None
            };
            if let Some(n) = new_other {
                after.pixels.set(q, n);
                changed += 1;
            }
        }
    }
    changed
}

/// Réparation explicite d'une frame d'un sprite composé : la frame devient
/// **ce que le circuit affichera** ([`hardware_indices`] de la
/// décomposition au mieux). Concrètement : paire multicolore incohérente
/// → index du pixel de gauche sur les deux pixels (pixel transparent :
/// valeur multicolore de la paire) ; pixel masqué d'une couche placée
/// derrière → valeur multicolore affichée ; index sans couche → transparent ;
/// pixel d'un plan TMS9918A non affiché (5ᵉ plan ou suivant) → transparent.
/// Les pixels des couches haute résolution placées devant ne changent pas.
/// `None` si la frame n'a aucun problème.
pub fn repair(rule: CompositionRule, stack: &LayerStack, frame: &Frame) -> Option<RepairOutcome> {
    let d = decompose_frame(rule, stack, frame);
    if d.issues.is_empty() {
        return None;
    }
    let shown = hardware_indices(&d, frame, |_| true);
    let mut out = frame.clone();
    let mut changed = 0;
    for p in frame.size().rect().points() {
        let (old, new) = (frame.pixels.get(p).unwrap_or(0), shown.get(p).unwrap_or(0));
        if old != new {
            out.pixels.set(p, new);
            changed += 1;
        }
    }
    let count = |code: &str| d.issues.iter().filter(|i| i.problem.code() == code).count();
    let mut actions = Vec::new();
    let pairs = count("compose.c64-mc-pair");
    if pairs > 0 {
        actions.push(tr!("{pairs} paire(s) multicolore(s) uniformisée(s)"));
    }
    let hidden = count("compose.c64-hidden");
    if hidden > 0 {
        actions.push(tr!(
            "{hidden} pixel(s) masqués remplacés par la couleur multicolore affichée"
        ));
    }
    let beyond = count("compose.tms-line-limit");
    if beyond > 0 {
        actions.push(tr!(
            "{beyond} pixel(s) de plans non affichés (au-delà de 4 sprites par ligne) rendus transparents"
        ));
    }
    let orphans = count("compose.no-layer");
    if orphans > 0 {
        actions.push(tr!("{orphans} pixel(s) sans couche rendus transparents"));
    }
    Some(RepairOutcome {
        frame: out,
        changed,
        actions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::find_mode;
    use crate::model::default_palette;
    use proptest::prelude::*;

    const RULE: CompositionRule = CompositionRule::C64MulticolorHires { max_sprites: 8 };

    fn hires(slot: u8) -> LayerKind {
        LayerKind::C64Hires { slot }
    }

    fn frame_from(rows: &[&[Px]]) -> Frame {
        let mut f = Frame::new(Size::new(24, 21), 0).unwrap();
        for (y, row) in rows.iter().enumerate() {
            for (x, &v) in row.iter().enumerate() {
                f.pixels.set(Point::new(x as i32, y as i32), v);
            }
        }
        f
    }

    fn codes(d: &Decomposition) -> Vec<&'static str> {
        d.issues.iter().map(|i| i.problem.code()).collect()
    }

    #[test]
    fn front_outline_over_multicolor_body() {
        let stack = LayerStack::new([hires(1), LayerKind::C64Multicolor]);
        // Paire (0,1) : contour 4 à gauche, corps 2 à droite → paire = 2.
        let f = frame_from(&[&[4, 2, 1, 1, 3, 3, 0, 0, 4, 0]]);
        let d = decompose_frame(RULE, &stack, &f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        let mc = &d.layers[1].frame;
        assert_eq!(mc.size(), Size::new(12, 21));
        let row: Vec<Px> = (0..5)
            .map(|x| mc.pixels.get(Point::new(x, 0)).unwrap())
            .collect();
        assert_eq!(row, vec![2, 1, 3, 0, 0]);
        let hi = &d.layers[0].frame;
        assert_eq!(hi.pixels.get(Point::new(0, 0)), Some(1));
        assert_eq!(hi.pixels.get(Point::new(8, 0)), Some(1));
        assert_eq!(hi.pixels.get(Point::new(1, 0)), Some(0));
        let shown = hardware_indices(&d, &f, |_| true);
        assert_eq!(shown, f.pixels);
    }

    /// Vecteur de la figure « couches d'un sprite composé » du manuel
    /// utilisateur (`docs/user-manual/figures/c64-compose.tex`) : l'image
    /// composée est valide et ses trois couches sont celles dessinées.
    #[test]
    fn manual_figure_vector() {
        let stack = LayerStack::new([hires(1), LayerKind::C64Multicolor, hires(2)]);
        let f = frame_from(&[
            &[0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 0, 0],
            &[0, 4, 1, 1, 2, 2, 2, 2, 1, 1, 4, 0],
            &[5, 4, 1, 1, 4, 3, 3, 4, 1, 1, 4, 5],
            &[0, 4, 2, 2, 2, 2, 2, 2, 2, 2, 4, 0],
            &[0, 0, 4, 4, 0, 5, 5, 0, 4, 4, 0, 0],
        ]);
        let d = decompose_frame(RULE, &stack, &f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        let rows = |l: usize, w: i32| -> Vec<Vec<Px>> {
            (0..5)
                .map(|y| {
                    (0..w)
                        .map(|x| d.layers[l].frame.pixels.get(Point::new(x, y)).unwrap())
                        .collect()
                })
                .collect()
        };
        assert_eq!(
            rows(0, 12),
            vec![
                vec![0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0],
                vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0],
                vec![0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 0],
                vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0],
                vec![0, 0, 1, 1, 0, 0, 0, 0, 1, 1, 0, 0],
            ]
        );
        assert_eq!(
            rows(1, 6),
            vec![
                vec![0, 0, 0, 0, 0, 0],
                vec![0, 1, 2, 2, 1, 0],
                vec![0, 1, 3, 3, 1, 0],
                vec![0, 2, 2, 2, 2, 0],
                vec![0, 0, 0, 0, 0, 0],
            ]
        );
        let behind: Vec<(i32, i32)> = Size::new(24, 21)
            .rect()
            .points()
            .filter(|&p| d.layers[2].frame.pixels.get(p) == Some(1))
            .map(|p| (p.x, p.y))
            .collect();
        assert_eq!(behind, vec![(0, 2), (11, 2), (5, 4), (6, 4)]);
        assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels);
    }

    #[test]
    fn multicolor_pair_must_be_uniform() {
        let stack = LayerStack::new([LayerKind::C64Multicolor]);
        // Deux index multicolores différents ; puis un demi-pixel.
        let bad = frame_from(&[&[1, 2], &[3, 0]]);
        let d = decompose_frame(RULE, &stack, &bad);
        assert_eq!(
            codes(&d),
            vec!["compose.c64-mc-pair", "compose.c64-mc-pair"]
        );
        assert_eq!(d.issues[0].region, Rect::new(0, 0, 2, 1));
        assert_eq!(
            d.issues[0].problem,
            ComposeProblem::McPair { left: 1, right: 2 }
        );
        let good = frame_from(&[&[1, 1], &[0, 0, 3, 3]]);
        assert!(decompose_frame(RULE, &stack, &good).issues.is_empty());
    }

    #[test]
    fn hires_behind_is_hidden_by_multicolor() {
        let stack = LayerStack::new([LayerKind::C64Multicolor, hires(1)]);
        // Paire (0,1) : 2 et 4 (4 derrière) → masqué ; paire (2,3) : 4 4 → visible.
        let f = frame_from(&[&[2, 4, 4, 4]]);
        let d = decompose_frame(RULE, &stack, &f);
        assert_eq!(codes(&d), vec!["compose.c64-hidden"]);
        assert_eq!(d.issues[0].region, Rect::new(1, 0, 1, 1));
        // Même image, couche devant : valide.
        let front = LayerStack::new([hires(1), LayerKind::C64Multicolor]);
        assert!(decompose_frame(RULE, &front, &f).issues.is_empty());
    }

    #[test]
    fn index_without_layer_is_reported() {
        // Couches haute résolution seules : les index multicolores et
        // l'index 6 (rang 3 absent) n'ont pas de couche.
        let stack = LayerStack::new([hires(1), hires(2)]);
        let f = frame_from(&[&[4, 5, 6, 1]]);
        let d = decompose_frame(RULE, &stack, &f);
        assert_eq!(codes(&d), vec!["compose.no-layer", "compose.no-layer"]);
        // Sans couche multicolore, aucune contrainte de paire.
        let ok = frame_from(&[&[4, 5, 0, 4]]);
        let d = decompose_frame(RULE, &stack, &ok);
        assert!(d.issues.is_empty());
        assert_eq!(hardware_indices(&d, &ok, |_| true), ok.pixels);
    }

    #[test]
    fn hidden_layers_are_not_shown() {
        let stack = LayerStack::new([hires(1), LayerKind::C64Multicolor]);
        let f = frame_from(&[&[4, 2, 2, 2]]);
        let d = decompose_frame(RULE, &stack, &f);
        let without_outline = hardware_indices(&d, &f, |r| r != 0);
        // Sous le contour, la paire multicolore réapparaît.
        assert_eq!(without_outline.get(Point::new(0, 0)), Some(2));
        let without_body = hardware_indices(&d, &f, |r| r != 1);
        assert_eq!(without_body.get(Point::new(1, 0)), Some(0));
        assert_eq!(without_body.get(Point::new(0, 0)), Some(4));
    }

    #[test]
    fn stack_rules() {
        let loc = Location::default();
        let nine = LayerStack::new((1..=8).map(hires).chain([LayerKind::C64Multicolor]));
        let d = stack_diagnostics(RULE, &nine, loc);
        // 9 couches et rang 8 hors limites.
        assert_eq!(d.len(), 2);
        assert!(d.iter().all(|x| x.code == "compose.stack"));
        let eight = LayerStack::new((1..=7).map(hires).chain([LayerKind::C64Multicolor]));
        assert!(stack_diagnostics(RULE, &eight, loc).is_empty());
        let zero = LayerStack::new([hires(0)]);
        assert_eq!(stack_diagnostics(RULE, &zero, loc).len(), 1);
    }

    #[test]
    fn diagnostics_are_grouped_by_row() {
        let stack = LayerStack::new([LayerKind::C64Multicolor]);
        let f = frame_from(&[&[1, 2, 0, 0, 3, 0], &[], &[2, 0]]);
        let loc = Location::default();
        let d = issue_diagnostics(&decompose_frame(RULE, &stack, &f).issues, loc);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].location.region, Some(Rect::new(0, 0, 6, 1)));
        assert!(d[0].message.contains("2 paire(s)"), "{}", d[0].message);
        assert_eq!(d[1].location.region, Some(Rect::new(0, 2, 2, 1)));
    }

    #[test]
    fn snapping_keeps_pairs_representable() {
        let stack = LayerStack::new([hires(1), LayerKind::C64Multicolor]);
        let before = frame_from(&[&[0, 0, 4, 0, 1, 1]]);
        let mut after = before.clone();
        after.pixels.set(Point::new(0, 0), 2); // peint un pixel : la paire suit
        after.pixels.set(Point::new(3, 0), 3); // l'autre pixel est un contour devant
        after.pixels.set(Point::new(4, 0), 0); // efface la moitié d'une paire
        assert_eq!(snap_pairs(RULE, &stack, &before, &mut after), 2);
        let row: Vec<Px> = (0..6)
            .map(|x| after.pixels.get(Point::new(x, 0)).unwrap())
            .collect();
        assert_eq!(row, vec![2, 2, 4, 3, 0, 0]);
        assert!(decompose_frame(RULE, &stack, &after).issues.is_empty());
        // Sans couche multicolore : rien à faire.
        let hires_only = LayerStack::new([hires(1)]);
        let mut a2 = before.clone();
        a2.pixels.set(Point::new(0, 0), 4);
        assert_eq!(snap_pairs(RULE, &hires_only, &before, &mut a2), 0);
    }

    #[test]
    fn repair_gives_the_hardware_image() {
        let stack = LayerStack::new([LayerKind::C64Multicolor, hires(1)]);
        let f = frame_from(&[&[1, 2, 3, 0, 2, 4, 7]]);
        let out = repair(RULE, &stack, &f).unwrap();
        let row: Vec<Px> = (0..8)
            .map(|x| out.frame.pixels.get(Point::new(x, 0)).unwrap())
            .collect();
        assert_eq!(row, vec![1, 1, 3, 3, 2, 2, 0, 0]);
        assert_eq!(out.changed, 4);
        assert_eq!(out.actions.len(), 3);
        assert!(decompose_frame(RULE, &stack, &out.frame).issues.is_empty());
        assert!(repair(RULE, &stack, &out.frame).is_none());
    }

    #[test]
    fn decompose_builds_simple_mode_layers_with_effective_colors() {
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        let mut p = Project::new(
            "t",
            "c64",
            "hw-composite",
            default_palette(mode),
            Size::new(24, 21),
            0,
        )
        .unwrap();
        let s = &mut p.sheets[0].sprites[0];
        s.layers = Some(LayerStack::new([hires(2), LayerKind::C64Multicolor]));
        s.own_colors.insert(5, HwColor(14));
        s.own_colors.insert(2, HwColor(10));
        s.animations[0].frames[0].pixels.set(Point::new(0, 0), 5);
        let sprite = p.sheets[0].sprites[0].clone();
        let layers = decompose(
            mode,
            &p,
            &sprite,
            &sprite.animations[0].frames[0],
            Location::default(),
        )
        .unwrap();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].mode.id, "hw-hires");
        assert_eq!(layers[0].palette.entries, vec![HwColor(0), HwColor(14)]);
        assert_eq!(layers[1].mode.id, "hw-multicolor");
        assert_eq!(
            layers[1].palette.entries,
            vec![HwColor(0), HwColor(11), HwColor(10), HwColor(12)]
        );
        // Frame invalide : diagnostics.
        let mut bad = sprite.animations[0].frames[0].clone();
        bad.pixels.set(Point::new(4, 0), 1);
        assert!(decompose(mode, &p, &sprite, &bad, Location::default()).is_err());
        // Mode simple : pas de composition.
        let (_, simple) = find_mode("c64", "hw-hires").unwrap();
        assert!(decompose(simple, &p, &sprite, &bad, Location::default()).is_err());
    }

    #[test]
    fn channels_count_layers() {
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        let (_, simple) = find_mode("c64", "hw-multicolor").unwrap();
        let mut s = Sprite::new("s", Size::new(24, 21), 0).unwrap();
        assert_eq!(channels(mode, &s), 1);
        s.layers = Some(LayerStack::new([
            hires(1),
            LayerKind::C64Multicolor,
            hires(2),
        ]));
        assert_eq!(channels(mode, &s), 3);
        assert_eq!(channels(simple, &s), 1);
    }

    const TMS: CompositionRule = CompositionRule::PriorityOverlay {
        max_sprites: 32,
        per_line: 4,
    };

    fn plan(slot: u8) -> LayerKind {
        LayerKind::TmsPlane { slot }
    }

    fn tms_frame(rows: &[&[Px]]) -> Frame {
        let mut f = Frame::new(Size::new(16, 16), 0).unwrap();
        for (y, row) in rows.iter().enumerate() {
            for (x, &v) in row.iter().enumerate() {
                f.pixels.set(Point::new(x as i32, y as i32), v);
            }
        }
        f
    }

    #[test]
    fn tms_planes_split_the_image_without_hidden_pixels() {
        // Pile réordonnée : le rang (priorité) ne change pas le sens des index.
        let stack = LayerStack::new([plan(3), plan(1), plan(2)]);
        let f = tms_frame(&[&[1, 2, 3, 0, 3], &[0, 0, 2]]);
        let d = decompose_frame(TMS, &stack, &f);
        assert!(d.issues.is_empty(), "{:?}", d.issues);
        assert_eq!(d.layers.len(), 3);
        assert!(d.layers.iter().all(|l| l.displayed));
        let bits = |l: usize| -> Vec<Px> {
            (0..5)
                .map(|x| d.layers[l].frame.pixels.get(Point::new(x, 0)).unwrap())
                .collect()
        };
        assert_eq!(bits(0), vec![0, 0, 1, 0, 1]); // plan 3
        assert_eq!(bits(1), vec![1, 0, 0, 0, 0]); // plan 1
        assert_eq!(bits(2), vec![0, 1, 0, 0, 0]); // plan 2
        assert_eq!(d.layers[0].frame.size(), Size::new(16, 16));
        assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels);
        // Masquer une couche ne montre rien d'autre à sa place.
        let shown = hardware_indices(&d, &f, |r| r != 1);
        assert_eq!(shown.get(Point::new(0, 0)), Some(0));
        assert_eq!(shown.get(Point::new(1, 0)), Some(2));
    }

    #[test]
    fn tms_fifth_plane_is_never_displayed() {
        let stack = LayerStack::new([plan(1), plan(2), plan(3), plan(4), plan(5)]);
        let loc = Location::default();
        // Pile de 5 plans : avertissement, pas d'erreur.
        let sd = stack_diagnostics(TMS, &stack, loc);
        assert_eq!(sd.len(), 1);
        assert_eq!(sd[0].code, "compose.tms-per-line");
        assert_eq!(sd[0].severity, Severity::Warning);
        // Plan 5 vide : rien n'est perdu.
        let ok = tms_frame(&[&[1, 2, 3, 4]]);
        let d = decompose_frame(TMS, &stack, &ok);
        assert!(d.issues.is_empty());
        assert!(!d.layers[4].displayed);
        // Pixels du plan 5 : perdus (erreur localisée par ligne).
        let bad = tms_frame(&[&[1, 5, 5], &[], &[5]]);
        let d = decompose_frame(TMS, &stack, &bad);
        assert_eq!(
            codes(&d),
            vec!["compose.tms-line-limit"; 3],
            "{:?}",
            d.issues
        );
        assert_eq!(
            d.issues[0].problem,
            ComposeProblem::LineLimit { index: 5, rank: 4 }
        );
        let shown = hardware_indices(&d, &bad, |_| true);
        assert_eq!(shown.get(Point::new(1, 0)), Some(0));
        let diags = issue_diagnostics(&d.issues, loc);
        assert_eq!(diags.len(), 2, "une erreur par ligne");
        assert_eq!(diags[0].location.region, Some(Rect::new(1, 0, 2, 1)));
        // Le même plan monté parmi les 4 premiers : affiché.
        let front = LayerStack::new([plan(5), plan(1), plan(2), plan(3), plan(4)]);
        assert!(decompose_frame(TMS, &front, &bad).issues.is_empty());
        // Réparation : pixels perdus rendus transparents.
        let out = repair(TMS, &stack, &bad).unwrap();
        assert_eq!(out.changed, 3);
        assert!(decompose_frame(TMS, &stack, &out.frame).issues.is_empty());
    }

    #[test]
    fn tms_stack_rules() {
        let loc = Location::default();
        assert!(stack_diagnostics(TMS, &LayerStack::new([plan(1), plan(32)]), loc).is_empty());
        let zero = stack_diagnostics(TMS, &LayerStack::new([plan(0)]), loc);
        assert_eq!(zero.len(), 1);
        assert_eq!(zero[0].code, "compose.stack");
        let big = stack_diagnostics(TMS, &LayerStack::new([plan(33)]), loc);
        assert_eq!(big[0].code, "compose.stack");
        // Couche C64 dans un mode TMS9918A, et inversement : refusées.
        let foreign = stack_diagnostics(TMS, &LayerStack::new([hires(1)]), loc);
        assert!(foreign.iter().any(|d| d.code == "compose.stack"));
        let foreign = stack_diagnostics(RULE, &LayerStack::new([plan(1)]), loc);
        assert!(foreign.iter().any(|d| d.code == "compose.stack"));
        // 33 plans : trop de sprites matériels.
        let many = LayerStack::new((1..=33).map(plan));
        assert!(
            stack_diagnostics(TMS, &many, loc)
                .iter()
                .any(|d| d.code == "compose.stack" && d.severity == Severity::Error)
        );
        // Pas de peinture par paires.
        let before = tms_frame(&[]);
        let mut after = tms_frame(&[&[1]]);
        assert_eq!(
            snap_pairs(TMS, &LayerStack::new([plan(1)]), &before, &mut after),
            0
        );
    }

    #[test]
    fn tms_index_without_plane_is_reported_and_set_layers_erases_it() {
        let stack = LayerStack::new([plan(1), plan(2)]);
        let f = tms_frame(&[&[1, 2, 7, 32]]);
        let d = decompose_frame(TMS, &stack, &f);
        assert_eq!(codes(&d), vec!["compose.no-layer", "compose.no-layer"]);
        let mut s = Sprite::new("s", Size::new(16, 16), 0).unwrap();
        s.animations[0].frames[0] = f;
        // Index 7 et 32 sans plan, index 2 retiré : trois pixels effacés.
        assert_eq!(set_layers(TMS, &mut s, LayerStack::new([plan(1)])), 3);
        // Pile par défaut (plan 1) : enregistrée comme sprite simple.
        assert_eq!(s.layers, None);
        assert_eq!(
            set_layers(TMS, &mut s, LayerStack::new([plan(2), plan(1)])),
            0
        );
        assert!(s.layers.is_some());
        assert_eq!(
            channels(find_mode("msx1", "hw-composite").unwrap().1, &s),
            2
        );
    }

    #[test]
    fn tms_decompose_builds_msx1_planes_with_attribute_colours() {
        for machine in ["msx1", "ti99"] {
            let (_, mode) = find_mode(machine, "hw-composite").unwrap();
            let mut p = Project::new(
                "t",
                machine,
                "hw-composite",
                default_palette(mode),
                Size::new(8, 8),
                0,
            )
            .unwrap();
            let s = &mut p.sheets[0].sprites[0];
            s.layers = Some(LayerStack::new([plan(2), plan(1)]));
            s.own_colors.insert(2, HwColor(13));
            s.animations[0].frames[0].pixels.set(Point::new(7, 7), 2);
            let sprite = p.sheets[0].sprites[0].clone();
            let layers = decompose(
                mode,
                &p,
                &sprite,
                &sprite.animations[0].frames[0],
                Location::default(),
            )
            .unwrap();
            assert_eq!(layers.len(), 2);
            assert!(layers.iter().all(|l| l.mode.id == "hw-sprite"));
            assert_eq!(layers[0].palette.entries, vec![HwColor(0), HwColor(13)]);
            assert_eq!(layers[1].palette.entries, vec![HwColor(0), HwColor(15)]);
            assert_eq!(layers[0].frame.pixels.get(Point::new(7, 7)), Some(1));
            assert_eq!(layers[1].frame.pixels.get(Point::new(7, 7)), Some(0));
        }
    }

    #[test]
    fn manual_figure_vector_tms() {
        // Vecteur de la figure « plans superposés » du manuel utilisateur
        // (`docs/user-manual/figures/tms-plans.tex`) : trois plans, image
        // valide, chaque pixel dans un seul plan.
        let stack = LayerStack::new([plan(1), plan(2), plan(3)]);
        let f = tms_frame(&[
            &[0, 0, 1, 1, 1, 1, 0, 0],
            &[0, 1, 2, 2, 2, 2, 1, 0],
            &[1, 2, 3, 2, 2, 3, 2, 1],
            &[1, 2, 2, 2, 2, 2, 2, 1],
            &[1, 2, 3, 3, 3, 3, 2, 1],
            &[0, 1, 2, 2, 2, 2, 1, 0],
            &[0, 0, 1, 1, 1, 1, 0, 0],
        ]);
        let d = decompose_frame(TMS, &stack, &f);
        assert!(d.issues.is_empty());
        let count = |l: usize| {
            d.layers[l]
                .frame
                .pixels
                .data()
                .iter()
                .filter(|&&v| v == 1)
                .count()
        };
        assert_eq!((count(0), count(1), count(2)), (18, 20, 6));
        assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels);
    }

    fn arb_stack() -> impl Strategy<Value = LayerStack> {
        // Couche multicolore présente ou non, à une position quelconque,
        // 0 à 3 couches haute résolution de rangs distincts.
        (any::<bool>(), 0usize..4, 0usize..4).prop_map(|(mc, n, pos)| {
            let mut kinds: Vec<LayerKind> = (1..=n as u8).map(hires).collect();
            if mc || kinds.is_empty() {
                kinds.insert(pos.min(kinds.len()), LayerKind::C64Multicolor);
            }
            LayerStack::new(kinds)
        })
    }

    proptest! {
        /// Pour toute frame **valide**, l'empilement matériel des couches
        /// décomposées redonne l'image composée ; pour toute frame, la
        /// réparation donne une frame valide.
        #[test]
        fn hardware_image_equals_valid_composed_image(
            stack in arb_stack(),
            seed in prop::collection::vec(0u32..8, 24 * 21),
        ) {
            let f = Frame::from_parts(
                Raster::from_fn(Size::new(24, 21), |p| seed[(p.y * 24 + p.x) as usize]).unwrap(),
                None,
            ).unwrap();
            let d = decompose_frame(RULE, &stack, &f);
            if d.issues.is_empty() {
                prop_assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels.clone());
            }
            let fixed = repair(RULE, &stack, &f).map_or(f, |r| r.frame);
            let d2 = decompose_frame(RULE, &stack, &fixed);
            prop_assert!(d2.issues.is_empty(), "{:?}", d2.issues);
            prop_assert_eq!(hardware_indices(&d2, &fixed, |_| true), fixed.pixels);
        }

        /// Même propriété pour les plans du TMS9918A (1 à 6 plans de rangs
        /// distincts dans un ordre quelconque, index 0 à 8).
        #[test]
        fn tms_hardware_image_equals_valid_composed_image(
            slots in prop::sample::subsequence((1u8..=8).collect::<Vec<_>>(), 1..=6).prop_shuffle(),
            seed in prop::collection::vec(0u32..9, 16 * 16),
        ) {
            let stack = LayerStack::new(slots.into_iter().map(plan));
            let f = Frame::from_parts(
                Raster::from_fn(Size::new(16, 16), |p| seed[(p.y * 16 + p.x) as usize]).unwrap(),
                None,
            ).unwrap();
            let d = decompose_frame(TMS, &stack, &f);
            if d.issues.is_empty() {
                prop_assert_eq!(hardware_indices(&d, &f, |_| true), f.pixels.clone());
            }
            let fixed = repair(TMS, &stack, &f).map_or(f, |r| r.frame);
            let d2 = decompose_frame(TMS, &stack, &fixed);
            prop_assert!(d2.issues.is_empty(), "{:?}", d2.issues);
            prop_assert_eq!(hardware_indices(&d2, &fixed, |_| true), fixed.pixels);
        }
    }
}
