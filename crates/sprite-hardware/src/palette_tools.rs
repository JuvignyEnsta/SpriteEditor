//! Outils de construction de palette : copie d'une entrée, retouche dans le
//! modèle TSV (HSV), dégradé, et palette temporaire des modes en couleur
//! directe.
//!
//! Ce module ne contient que des fonctions pures : l'interface choisit les
//! index et les couleurs, puis applique l'[`Edit`] retourné (une seule étape
//! d'annulation par opération).
//!
//! ## Arrondi matériel
//!
//! Toute couleur produite est ramenée à une couleur **réellement
//! disponible** :
//!
//! - palette indexée, registres de base Hold-And-Modify, palette de
//!   SCREEN 10/11 : couleur la plus proche de la palette physique
//!   ([`PhysicalPalette::nearest`]) ;
//! - palette temporaire d'un mode direct : quantification du mode
//!   ([`ColorContext::quantize`] : profondeur de chaque composante, alpha
//!   seulement si le mode en a un ; en HAM, cette grille est celle des
//!   composantes de [`HamMode`]).
//!
//! ## Règles de palette ([`EntryAccess`])
//!
//! Les outils ne modifient que les entrées libres
//! ([`EntryAccess::is_tool_target`]) :
//!
//! - [`PaletteRule::Fixed`] : aucune entrée (palette imposée) ;
//! - [`PaletteRule::HalfBrite`] : entrées 0 à 31 ; l'entrée `32 + n` suit
//!   l'entrée `n` (demi-teinte calculée par Denise) dans la même édition ;
//! - [`PaletteRule::NickFixBias`] : entrées 0 à 7 ; les entrées 8 à 15
//!   forment le bloc FIXBIAS (8 couleurs consécutives communes à l'écran)
//!   qu'une copie, une retouche ou un dégradé casseraient : elles restent
//!   modifiables une par une dans le dialogue « Couleur de palette », où le
//!   validateur signale un bloc invalide ;
//! - [`PaletteRule::BackgroundAndSet`] (CGA 320×200) : l'entrée 0 (fond)
//!   seulement ; les entrées suivantes forment l'un des jeux imposés, qui se
//!   choisit d'un bloc par [`PaletteScope::choose_set`] ;
//! - [`PaletteRule::SharedThenFixed`] (TED multicolore) : les entrées des
//!   registres communs (`$FF15`, `$FF16`) seulement ; les suivantes sont
//!   imposées ;
//! - [`PaletteRule::Slots`] (Hector) : toutes les entrées, chacune ramenée
//!   à la couleur la plus proche parmi celles que son registre admet ;
//! - [`PaletteRule::Gtia`] (Atari 8 bits) : les registres ; l'entrée
//!   calculée par le GTIA (OU de la paire multicolore) n'est jamais
//!   modifiée, elle est refaite à chaque édition
//!   ([`crate::model::GtiaPalette::normalize`]) ; en GRAPHICS 8, l'entrée 1
//!   ne garde que la luminance choisie (sa teinte est celle de l'entrée 0) ;
//! - [`PaletteRule::Roles`] : entrées partagées et registres propres au
//!   sprite (modifiés dans `Sprite::own_colors` du sprite courant), jamais
//!   l'entrée transparente ;
//! - index transparent du mode (`Transparency::Index`) : jamais modifié par
//!   un outil, sa couleur n'est pas affichée (choix documenté : un dégradé
//!   le **saute** au lieu de demander une confirmation, et le signale) ;
//! - SCREEN 10/11 : les pixels de palette sont stockés par leur couleur et
//!   suivent leur entrée ([`crate::yae::recolor_map`]), dans la même
//!   édition.
//!
//! [`PaletteScope::edit`] applique ces règles pour **toute** modification
//! d'entrée, y compris celle du dialogue « Couleur de palette » de
//! l'application : les règles ne sont écrites qu'ici.
//!
//! ## Palette temporaire
//!
//! Voir `sprite_core::palette` : elle ne sert qu'à l'auteur, n'est lue ni
//! par le rendu, ni par la validation, ni par les exports. En HAM, un
//! dégradé y est construit **en escalier** ([`crate::ham::staircase`]) :
//! peint de gauche à droite, chaque pixel après le premier est un pixel
//! « modifier ».

use crate::context::ColorContext;
use crate::ham::{self, HamMode};
use crate::model::{ColorModel, Constraint, ModeProfile, PaletteRule, PhysicalPalette, SlotRole};
use sprite_core::palette::SCRATCH_MAX;
use sprite_core::{Edit, HwColor, Project, Rgba8, SpriteRef, Transparency};
use sprite_i18n::{t, tr};
use std::fmt;

/// Espace d'interpolation d'un dégradé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GradientSpace {
    /// Interpolation linéaire des composantes rouge, verte, bleue (et
    /// alpha).
    #[default]
    Rgb,
    /// Interpolation en teinte (plus court arc), saturation et valeur
    /// (voir `sprite_core::color::Hsv::lerp`).
    Hsv,
}

/// Ce qu'on peut faire d'une entrée de palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryAccess {
    /// Entrée partagée libre (palette logique, registre de base HAM, entrée
    /// de SCREEN 10/11).
    Shared,
    /// Registre propre au sprite courant (`Sprite::own_colors`).
    PerSprite,
    /// Entrée transparente : modifiable à la main dans le dialogue (la
    /// valeur est conservée), jamais par un outil.
    Transparent,
    /// Entrée 8 à 15 du mode 16 couleurs de l'Enterprise (bloc FIXBIAS) :
    /// modifiable à la main (le validateur vérifie le bloc), jamais par un
    /// outil.
    FixBiasBlock,
    /// Demi-teinte Extra Half-Brite de l'entrée `source` : pas de registre.
    HalfBriteDerived {
        /// Entrée dont elle dérive (`index − 32`).
        source: usize,
    },
    /// Entrée calculée par le GTIA de l'Atari 8 bits
    /// ([`crate::model::GtiaPalette::derived_entry`]) : pas de registre.
    GtiaDerived,
    /// Entrée 1 et suivantes d'une règle [`PaletteRule::BackgroundAndSet`] :
    /// elles changent ensemble par [`PaletteScope::choose_set`].
    SetMember,
    /// Palette imposée par le matériel.
    Fixed,
    /// Entrée absente de la palette.
    Missing,
}

impl EntryAccess {
    /// Vrai si un outil (copie, TSV, dégradé) peut modifier l'entrée.
    pub fn is_tool_target(self) -> bool {
        matches!(self, EntryAccess::Shared | EntryAccess::PerSprite)
    }

    /// Vrai si l'entrée peut être modifiée à la main (dialogue « Couleur de
    /// palette »).
    pub fn is_editable(self) -> bool {
        matches!(
            self,
            EntryAccess::Shared
                | EntryAccess::PerSprite
                | EntryAccess::Transparent
                | EntryAccess::FixBiasBlock
        )
    }
}

/// Refus d'un outil de palette (message traduit par `Display`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteToolError {
    /// Le mode n'a pas de palette modifiable (couleur directe sans palette).
    NoPalette,
    /// Palette imposée par le matériel.
    Fixed,
    /// Entrée absente.
    Missing(usize),
    /// Entrée transparente.
    Transparent(usize),
    /// Entrée du bloc FIXBIAS de l'Enterprise.
    FixBias(usize),
    /// Demi-teinte Extra Half-Brite.
    HalfBrite {
        /// Entrée visée.
        index: usize,
        /// Entrée dont elle dérive.
        source: usize,
    },
    /// Entrée d'un jeu de couleurs imposé (CGA 320×200).
    SetMember(usize),
    /// Entrée calculée par le GTIA (Atari 8 bits).
    GtiaDerived(usize),
    /// Jeu de couleurs inexistant.
    UnknownSet(usize),
    /// Registre propre au sprite sans sprite courant.
    NoSprite(usize),
    /// Aucune entrée modifiable strictement entre les deux extrémités d'un
    /// dégradé.
    NothingBetween,
    /// La palette temporaire n'a pas assez de cases libres.
    ScratchFull {
        /// Cases demandées.
        wanted: usize,
        /// Cases libres.
        free: usize,
    },
}

impl fmt::Display for PaletteToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            PaletteToolError::NoPalette => t("ce mode n'a pas de palette modifiable").to_owned(),
            PaletteToolError::Fixed => {
                t("palette imposée par le matériel : aucune entrée n'est modifiable").to_owned()
            }
            PaletteToolError::Missing(i) => tr!("l'entrée {i} n'existe pas"),
            PaletteToolError::Transparent(i) => {
                tr!("l'entrée {i} est transparente : les outils ne la modifient pas")
            }
            PaletteToolError::FixBias(i) => tr!(
                "l'entrée {i} appartient au bloc FIXBIAS (entrées 8 à 15) : la modifier une par une dans le dialogue de l'entrée"
            ),
            PaletteToolError::HalfBrite { index, source } => tr!(
                "l'entrée {index} est la demi-teinte de l'entrée {source}, calculée par Denise : modifier l'entrée {source}"
            ),
            PaletteToolError::SetMember(i) => tr!(
                "l'entrée {i} appartient au jeu de couleurs fixes du matériel : choisir un autre jeu dans la liste « Palette du mode »"
            ),
            PaletteToolError::GtiaDerived(i) => tr!(
                "l'entrée {i} est calculée par le GTIA (OU des couleurs des deux joueurs) : modifier les entrées 1 et 2"
            ),
            PaletteToolError::UnknownSet(i) => tr!("le jeu de couleurs {i} n'existe pas"),
            PaletteToolError::NoSprite(i) => {
                tr!("l'entrée {i} est un registre propre au sprite : aucun sprite courant")
            }
            PaletteToolError::NothingBetween => {
                t("aucune entrée modifiable strictement entre les deux extrémités").to_owned()
            }
            PaletteToolError::ScratchFull { wanted, free } => tr!(
                "palette temporaire pleine : {wanted} couleur(s) demandée(s), {free} case(s) libre(s) sur {SCRATCH_MAX}"
            ),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for PaletteToolError {}

/// Résultat d'un dégradé dans une palette (voir [`PaletteScope::gradient`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GradientPlan {
    /// Entrées modifiées et leur nouveau code (arrondi), dans l'ordre des
    /// index.
    pub changes: Vec<(usize, HwColor)>,
    /// Entrées strictement entre les extrémités laissées telles quelles
    /// (transparente, bloc FIXBIAS, demi-teinte).
    pub skipped: Vec<usize>,
    /// Vrai si deux couleurs voisines du dégradé (extrémités comprises) sont
    /// identiques après arrondi : normal sur une palette physique pauvre
    /// (27 couleurs du CPC), à signaler.
    pub repeated: bool,
}

/// Palette visée par les outils : palette logique du sprite courant (mode
/// indexé) ou palette d'un mode direct (registres de base HAM, palette de
/// SCREEN 10/11).
#[derive(Debug, Clone, PartialEq)]
pub struct PaletteScope {
    /// Mode cible.
    pub mode: &'static ModeProfile,
    /// Palette physique des entrées.
    pub physical: PhysicalPalette,
    /// Index de la palette dans le projet.
    pub palette: usize,
    /// Sprite courant (registres propres), s'il y en a un.
    pub sprite: Option<SpriteRef>,
    /// Code effectif de chaque entrée (registres propres du sprite
    /// appliqués).
    pub codes: Vec<HwColor>,
    /// Règle des entrées d'un mode indexé ; `None` pour la palette d'un mode
    /// direct (entrées toutes libres).
    rule: Option<PaletteRule>,
}

impl PaletteScope {
    /// Portée des outils pour la palette `palette` du projet et, le cas
    /// échéant, le sprite `sprite` (registres propres).
    ///
    /// # Erreurs
    /// [`PaletteToolError::NoPalette`] pour un mode direct sans palette
    /// (PC, 565…), [`PaletteToolError::Missing`] si la palette n'existe pas.
    pub fn new(
        mode: &'static ModeProfile,
        project: &Project,
        palette: usize,
        sprite: Option<SpriteRef>,
    ) -> Result<Self, PaletteToolError> {
        let pal = project
            .palettes
            .get(palette)
            .ok_or(PaletteToolError::Missing(palette))?;
        let own = sprite.and_then(|r| project.sprite(r).ok());
        match mode.color {
            ColorModel::Indexed { physical, rule, .. } => Ok(Self {
                mode,
                physical,
                palette,
                sprite,
                codes: pal
                    .entries
                    .iter()
                    .enumerate()
                    .map(|(i, &c)| {
                        own.and_then(|s| s.own_colors.get(&(i as u32)).copied())
                            .unwrap_or(c)
                    })
                    .collect(),
                rule: Some(rule),
            }),
            ColorModel::Direct { .. } => {
                let (physical, max) = mode.base_palette().ok_or(PaletteToolError::NoPalette)?;
                Ok(Self {
                    mode,
                    physical,
                    palette,
                    sprite,
                    codes: pal.entries.iter().copied().take(max).collect(),
                    rule: None,
                })
            }
        }
    }

    /// Vrai si la palette est imposée (outils indisponibles).
    pub fn is_fixed(&self) -> bool {
        matches!(self.rule, Some(PaletteRule::Fixed(_)))
    }

    /// Droits sur l'entrée `index` (voir la documentation du module).
    pub fn access(&self, index: usize) -> EntryAccess {
        if index >= self.codes.len() {
            return EntryAccess::Missing;
        }
        let transparent = self.mode.transparency == Transparency::Index(index as u32);
        match self.rule {
            None => EntryAccess::Shared,
            Some(PaletteRule::Fixed(_)) => EntryAccess::Fixed,
            Some(PaletteRule::Roles(roles)) => match roles.get(index) {
                Some(SlotRole::Transparent) => EntryAccess::Transparent,
                Some(SlotRole::PerSprite) => EntryAccess::PerSprite,
                _ if transparent => EntryAccess::Transparent,
                _ => EntryAccess::Shared,
            },
            Some(PaletteRule::HalfBrite) if index >= 32 => {
                EntryAccess::HalfBriteDerived { source: index - 32 }
            }
            Some(PaletteRule::NickFixBias) if index >= 8 => EntryAccess::FixBiasBlock,
            Some(PaletteRule::BackgroundAndSet(_)) if index >= 1 => EntryAccess::SetMember,
            Some(PaletteRule::Gtia(g @ crate::model::GtiaPalette::PlayerOr))
                if index == g.derived_entry() =>
            {
                EntryAccess::GtiaDerived
            }
            Some(PaletteRule::SharedThenFixed { shared, .. }) if index >= usize::from(shared) => {
                EntryAccess::Fixed
            }
            Some(_) if transparent => EntryAccess::Transparent,
            Some(_) => EntryAccess::Shared,
        }
    }

    /// Erreur d'un outil visant l'entrée `index`, `None` si elle est libre.
    fn tool_refusal(&self, index: usize) -> Option<PaletteToolError> {
        match self.access(index) {
            EntryAccess::Shared | EntryAccess::PerSprite => None,
            EntryAccess::Transparent => Some(PaletteToolError::Transparent(index)),
            EntryAccess::FixBiasBlock => Some(PaletteToolError::FixBias(index)),
            EntryAccess::HalfBriteDerived { source } => {
                Some(PaletteToolError::HalfBrite { index, source })
            }
            EntryAccess::SetMember => Some(PaletteToolError::SetMember(index)),
            EntryAccess::GtiaDerived => Some(PaletteToolError::GtiaDerived(index)),
            EntryAccess::Fixed => Some(PaletteToolError::Fixed),
            EntryAccess::Missing => Some(PaletteToolError::Missing(index)),
        }
    }

    /// Couleur d'affichage de l'entrée `index`.
    pub fn rgba(&self, index: usize) -> Option<Rgba8> {
        self.codes
            .get(index)
            .and_then(|&c| self.physical.to_rgba(c))
    }

    /// `code`, ou la couleur la plus proche admise par l'entrée `index`
    /// d'une règle [`PaletteRule::Slots`] (Hector : une demi-teinte hors de
    /// l'entrée 2 devient la couleur pleine la plus proche).
    fn slot_code(&self, index: usize, code: HwColor) -> HwColor {
        let Some(PaletteRule::Slots(slots)) = self.rule else {
            return code;
        };
        let Some(allowed) = slots.get(index) else {
            return code;
        };
        if allowed.contains(&code.0) {
            return code;
        }
        let Some(target) = self.physical.to_rgba(code) else {
            return code;
        };
        allowed
            .iter()
            .filter_map(|&k| {
                self.physical
                    .to_rgba(HwColor(k))
                    .map(|c| (c.distance2(target), k))
            })
            .min()
            .map_or(code, |(_, k)| HwColor(k))
    }

    /// Code de la couleur disponible la plus proche de `c` (arrondi
    /// matériel).
    pub fn round(&self, c: Rgba8) -> HwColor {
        self.physical.nearest(c)
    }

    /// Copie de la couleur de l'entrée `from` vers l'entrée `to` (même
    /// palette physique : aucun arrondi).
    ///
    /// # Erreurs
    /// Entrée absente, ou `to` non modifiable par un outil.
    pub fn copy(&self, from: usize, to: usize) -> Result<Vec<(usize, HwColor)>, PaletteToolError> {
        let code = *self
            .codes
            .get(from)
            .ok_or(PaletteToolError::Missing(from))?;
        if let Some(e) = self.tool_refusal(to) {
            return Err(e);
        }
        Ok(vec![(to, code)])
    }

    /// Nouvelle couleur de l'entrée `index` donnée en TSV, arrondie à la
    /// couleur disponible la plus proche.
    ///
    /// # Erreurs
    /// Entrée absente ou non modifiable par un outil.
    pub fn hsv(
        &self,
        index: usize,
        hsv: sprite_core::color::Hsv,
    ) -> Result<Vec<(usize, HwColor)>, PaletteToolError> {
        if let Some(e) = self.tool_refusal(index) {
            return Err(e);
        }
        Ok(vec![(index, self.round(hsv.to_rgba(255)))])
    }

    /// Dégradé entre les entrées `from` et `to` (dans un sens ou dans
    /// l'autre) : chaque entrée **strictement entre les deux** reçoit la
    /// couleur interpolée à sa position (`|i − from| / |to − from|`), puis
    /// arrondie. Les extrémités ne changent pas ; les entrées non
    /// modifiables par un outil sont sautées et listées.
    ///
    /// # Erreurs
    /// Extrémité absente, ou aucune entrée modifiable entre les deux.
    ///
    /// ```
    /// use sprite_core::{Palette, Project, Size, HwColor};
    /// use sprite_hardware::find_mode;
    /// use sprite_hardware::palette_tools::{GradientSpace, PaletteScope};
    /// let (_, mode) = find_mode("cpc", "sw-mode0").unwrap();
    /// // Noir (0), 3 entrées quelconques, blanc vif (26).
    /// let pal = Palette::new("p", [0, 0, 0, 0, 26].map(HwColor).to_vec());
    /// let p = Project::new("t", "cpc", "sw-mode0", pal, Size::new(8, 8), 0).unwrap();
    /// let scope = PaletteScope::new(mode, &p, 0, None).unwrap();
    /// let plan = scope.gradient(0, 4, GradientSpace::Rgb).unwrap();
    /// // Gris du CPC : 13 (gris) au milieu.
    /// assert_eq!(plan.changes[1], (2, HwColor(13)));
    /// ```
    pub fn gradient(
        &self,
        from: usize,
        to: usize,
        space: GradientSpace,
    ) -> Result<GradientPlan, PaletteToolError> {
        let a = self.rgba(from).ok_or(PaletteToolError::Missing(from))?;
        let b = self.rgba(to).ok_or(PaletteToolError::Missing(to))?;
        let (lo, hi) = (from.min(to), from.max(to));
        let span = (hi - lo) as f32;
        let mut changes = Vec::new();
        let mut skipped = Vec::new();
        for i in lo + 1..hi {
            if !self.access(i).is_tool_target() {
                skipped.push(i);
                continue;
            }
            let t = (i as f32 - from as f32).abs() / span;
            changes.push((i, self.round(interpolate(a, b, t, space))));
        }
        if changes.is_empty() {
            return Err(PaletteToolError::NothingBetween);
        }
        let mut sequence = vec![self.codes[lo]];
        sequence.extend(changes.iter().map(|&(_, c)| c));
        sequence.push(self.codes[hi]);
        let repeated = sequence.windows(2).any(|w| w[0] == w[1]);
        Ok(GradientPlan {
            changes,
            skipped,
            repeated,
        })
    }

    /// Édition **unique** (une étape d'annulation) qui donne à chaque entrée
    /// `index` le code `code`, en appliquant les règles du mode :
    ///
    /// - registre propre au sprite : `Sprite::own_colors` du sprite courant
    ///   ([`Edit::Sprite`]) ;
    /// - Extra Half-Brite : l'entrée `index + 32` reçoit la demi-teinte ;
    /// - SCREEN 10/11 : les pixels de l'ancienne couleur suivent l'entrée
    ///   ([`crate::yae::recolor_map`]) ;
    /// - une seule entrée changée : [`Edit::PaletteEntry`], sinon
    ///   [`Edit::Palette`] ; plusieurs éditions sont groupées dans un
    ///   [`Edit::Batch`] de libellé `label`.
    ///
    /// Les entrées transparentes et du bloc FIXBIAS sont acceptées (édition
    /// manuelle) : les outils les écartent avant d'appeler cette fonction.
    /// `Ok(None)` si rien ne change.
    ///
    /// # Erreurs
    /// Palette imposée, entrée absente, demi-teinte, registre propre sans
    /// sprite courant.
    pub fn edit(
        &self,
        project: &Project,
        changes: &[(usize, HwColor)],
        label: &str,
    ) -> Result<Option<Edit>, PaletteToolError> {
        let before = project
            .palettes
            .get(self.palette)
            .ok_or(PaletteToolError::Missing(self.palette))?;
        let mut after = before.clone();
        let mut own: Option<(SpriteRef, sprite_core::Sprite)> = None;
        for &(index, code) in changes {
            match self.access(index) {
                EntryAccess::Fixed => return Err(PaletteToolError::Fixed),
                EntryAccess::Missing => return Err(PaletteToolError::Missing(index)),
                EntryAccess::SetMember => return Err(PaletteToolError::SetMember(index)),
                EntryAccess::GtiaDerived => return Err(PaletteToolError::GtiaDerived(index)),
                EntryAccess::HalfBriteDerived { source } => {
                    return Err(PaletteToolError::HalfBrite { index, source });
                }
                EntryAccess::PerSprite => {
                    let r = self.sprite.ok_or(PaletteToolError::NoSprite(index))?;
                    if own.is_none() {
                        let s = project
                            .sprite(r)
                            .map_err(|_| PaletteToolError::NoSprite(index))?;
                        own = Some((r, s.clone()));
                    }
                    if let Some((_, s)) = own.as_mut() {
                        s.own_colors.insert(index as u32, code);
                    }
                }
                EntryAccess::Shared | EntryAccess::Transparent | EntryAccess::FixBiasBlock => {
                    let code = self.slot_code(index, code);
                    if let Some(e) = after.entries.get_mut(index) {
                        *e = code;
                    }
                    if self.rule == Some(PaletteRule::HalfBrite)
                        && index < 32
                        && let Some(e) = after.entries.get_mut(index + 32)
                    {
                        *e = HwColor(crate::profiles::amiga::half_brite(code.0));
                    }
                }
            }
        }
        // Atari 8 bits : l'entrée calculée par le GTIA suit les registres.
        if let Some(PaletteRule::Gtia(g)) = self.rule {
            let codes: Vec<u32> = after.entries.iter().map(|c| c.0).collect();
            after.entries = g.normalize(&codes).into_iter().map(HwColor).collect();
        }
        let mut edits = Vec::new();
        let diff: Vec<usize> = (0..before.entries.len())
            .filter(|&i| before.entries.get(i) != after.entries.get(i))
            .collect();
        match diff[..] {
            [] => {}
            [i] => edits.push(Edit::PaletteEntry {
                palette: self.palette,
                index: i,
                before: before.entries[i],
                after: after.entries[i],
            }),
            _ => edits.push(Edit::Palette {
                palette: self.palette,
                before: before.clone(),
                after: after.clone(),
            }),
        }
        if self.mode.constraints.contains(&Constraint::YjkPalette) && !diff.is_empty() {
            let rgb = |c: HwColor| self.physical.to_rgba(c).unwrap_or(Rgba8::BLACK);
            let pairs: Vec<(Rgba8, Rgba8)> = diff
                .iter()
                .map(|&i| (rgb(before.entries[i]), rgb(after.entries[i])))
                .collect();
            for (at, s) in project.sprites() {
                if s.palette == self.palette
                    && let Some(new) = crate::yae::recolor_map(s, &pairs)
                {
                    edits.push(Edit::Sprite {
                        at,
                        before: Box::new(s.clone()),
                        after: Box::new(new),
                    });
                }
            }
        }
        if let Some((at, s)) = own
            && let Ok(old) = project.sprite(at)
            && *old != s
        {
            edits.push(Edit::Sprite {
                at,
                before: Box::new(old.clone()),
                after: Box::new(s),
            });
        }
        Ok(match edits.len() {
            0 => None,
            1 => edits.pop(),
            _ => Some(Edit::Batch {
                label: label.to_owned(),
                edits,
            }),
        })
    }
}

impl PaletteScope {
    /// Jeux de couleurs imposés du mode (règle
    /// [`PaletteRule::BackgroundAndSet`]), vide pour les autres règles.
    pub fn color_sets(&self) -> &'static [crate::model::ColorSet] {
        match self.rule {
            Some(PaletteRule::BackgroundAndSet(sets)) => sets,
            _ => &[],
        }
    }

    /// Rang du jeu imposé que forment les entrées 1 et suivantes, s'il y en
    /// a un.
    pub fn current_set(&self) -> Option<usize> {
        self.rule
            .and_then(|r| r.color_set(&self.codes))
            .map(|(i, _)| i)
    }

    /// Édition **unique** qui remplace les entrées 1 et suivantes par le jeu
    /// `set` (le fond, entrée 0, est conservé ; une palette vide reçoit un
    /// fond noir) : choix de la palette, et de l'intensité, du mode
    /// 320×200 de la CGA. `Ok(None)` si le jeu est déjà en place.
    ///
    /// # Erreurs
    /// Règle autre que [`PaletteRule::BackgroundAndSet`] ou jeu inexistant
    /// ([`PaletteToolError::UnknownSet`]).
    ///
    /// ```
    /// use sprite_core::{HwColor, Palette, Project, Size};
    /// use sprite_hardware::find_mode;
    /// use sprite_hardware::palette_tools::PaletteScope;
    /// let (_, mode) = find_mode("pc-cga", "sw-320x200").unwrap();
    /// let pal = Palette::new("p", [1, 11, 13, 15].map(HwColor).to_vec());
    /// let mut p = Project::new("t", "pc-cga", "sw-320x200", pal, Size::new(8, 8), 0).unwrap();
    /// let scope = PaletteScope::new(mode, &p, 0, None).unwrap();
    /// let edit = scope.choose_set(&p, 0).unwrap().unwrap();
    /// edit.apply(&mut p, true).unwrap();
    /// assert_eq!(p.palettes[0].entries, [1, 2, 4, 6].map(HwColor).to_vec());
    /// ```
    pub fn choose_set(
        &self,
        project: &Project,
        set: usize,
    ) -> Result<Option<Edit>, PaletteToolError> {
        let chosen = self
            .color_sets()
            .get(set)
            .ok_or(PaletteToolError::UnknownSet(set))?;
        let before = project
            .palettes
            .get(self.palette)
            .ok_or(PaletteToolError::Missing(self.palette))?;
        let background = before.entries.first().copied().unwrap_or(HwColor(0));
        let mut after = before.clone();
        after.entries = std::iter::once(background)
            .chain(chosen.codes.iter().map(|&c| HwColor(c)))
            .collect();
        Ok((after != *before).then(|| Edit::Palette {
            palette: self.palette,
            before: before.clone(),
            after,
        }))
    }
}

/// Couleur à la fraction `t` entre `a` et `b` dans l'espace `space` (alpha
/// interpolé linéairement dans les deux cas).
pub fn interpolate(a: Rgba8, b: Rgba8, t: f32, space: GradientSpace) -> Rgba8 {
    match space {
        GradientSpace::Rgb => a.lerp(b, t),
        GradientSpace::Hsv => {
            let alpha = a.lerp(b, t).a;
            a.to_hsv().lerp(b.to_hsv(), t).to_rgba(alpha)
        }
    }
}

/// Vrai si le mode propose une palette temporaire (modes en couleur
/// directe : les pixels n'y sont pas des index).
pub fn has_scratch(mode: &ModeProfile) -> bool {
    !mode.color.is_indexed()
}

/// Couleur `c` arrondie à la profondeur du mode direct du contexte (couleur
/// d'une case de palette temporaire) ; `c` inchangée en mode indexé.
pub fn snap_scratch(ctx: &ColorContext, c: Rgba8) -> Rgba8 {
    if ctx.is_direct() {
        Rgba8::from_u32(ctx.quantize(c))
    } else {
        c
    }
}

/// Palette temporaire `scratch` prolongée de `colors`.
///
/// # Erreurs
/// [`PaletteToolError::ScratchFull`] au-delà de [`SCRATCH_MAX`] cases.
pub fn scratch_extend(scratch: &[Rgba8], colors: &[Rgba8]) -> Result<Vec<Rgba8>, PaletteToolError> {
    let free = SCRATCH_MAX.saturating_sub(scratch.len());
    if colors.len() > free {
        return Err(PaletteToolError::ScratchFull {
            wanted: colors.len(),
            free,
        });
    }
    let mut out = scratch.to_vec();
    out.extend_from_slice(colors);
    Ok(out)
}

/// Dégradé calculé pour la palette temporaire ([`scratch_gradient`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScratchGradient {
    /// Couleurs, départ et arrivée compris, arrondies au mode.
    pub colors: Vec<Rgba8>,
    /// Faux si la dernière couleur n'est pas exactement l'arrivée demandée
    /// (HAM8 : 2 bits faibles du départ conservés, voir
    /// [`crate::ham::Staircase::exact_end`]).
    pub exact_end: bool,
    /// Vrai si deux couleurs consécutives sont identiques après arrondi.
    pub repeated: bool,
    /// Variante HAM du mode : dégradé en escalier.
    pub ham: Option<HamMode>,
}

/// Nombres de couleurs `(minimum, maximum)` d'un dégradé de palette
/// temporaire de `a` à `b` : en HAM, ceux du dégradé en escalier
/// ([`crate::ham::staircase_bounds`], au plus [`SCRATCH_MAX`]) ; sinon de
/// 2 à [`SCRATCH_MAX`].
pub fn scratch_gradient_bounds(ctx: &ColorContext, a: Rgba8, b: Rgba8) -> (usize, usize) {
    match ctx.mode.ham() {
        Some(mode) => {
            let (min, max) = ham::staircase_bounds(
                mode,
                ham::code_of(mode, snap_scratch(ctx, a)),
                ham::code_of(mode, snap_scratch(ctx, b)),
            );
            (min.min(SCRATCH_MAX), max.min(SCRATCH_MAX))
        }
        None => (2, SCRATCH_MAX),
    }
}

/// Dégradé de `colors` couleurs (départ et arrivée compris, ramené dans
/// [`scratch_gradient_bounds`]) de `a` à `b` pour la palette temporaire.
///
/// - mode direct ordinaire : interpolation dans `space`, puis arrondi à la
///   profondeur du mode ;
/// - Hold-And-Modify : dégradé **en escalier** ([`crate::ham::staircase`]),
///   en codes HAM (l'espace d'interpolation est ignoré : le tracé suit la
///   droite RGB dans la grille des composantes). Deux couleurs
///   consécutives ne diffèrent que par une composante : le dégradé peint
///   de gauche à droite est atteignable par des pixels « modifier », à
///   condition que la première couleur soit un registre de base
///   ([`ham_base_index`]).
///
/// ```
/// use sprite_core::{Palette, Rgba8};
/// use sprite_hardware::{ColorContext, find_mode};
/// use sprite_hardware::palette_tools::{GradientSpace, scratch_gradient};
/// let (_, mode) = find_mode("amiga-ocs", "sw-ham6").unwrap();
/// let ctx = ColorContext::new(mode, &Palette::new("p", vec![]), None);
/// let g = scratch_gradient(&ctx, Rgba8::BLACK, Rgba8::WHITE, 100, GradientSpace::Rgb);
/// assert_eq!(g.colors.len(), 46); // 3 × 15 crans + le départ
/// ```
pub fn scratch_gradient(
    ctx: &ColorContext,
    a: Rgba8,
    b: Rgba8,
    colors: usize,
    space: GradientSpace,
) -> ScratchGradient {
    let a = snap_scratch(ctx, a);
    let b = snap_scratch(ctx, b);
    let (min, max) = scratch_gradient_bounds(ctx, a, b);
    let n = colors.clamp(min, max);
    let (colors, exact_end) = match ctx.mode.ham() {
        Some(mode) => {
            let s = ham::staircase(mode, ham::code_of(mode, a), ham::code_of(mode, b), n);
            (
                s.codes.iter().map(|&c| ham::rgba_of(mode, c)).collect(),
                s.exact_end,
            )
        }
        None => (
            (0..n)
                .map(|k| {
                    let t = k as f32 / (n - 1).max(1) as f32;
                    snap_scratch(ctx, interpolate(a, b, t, space))
                })
                .collect::<Vec<_>>(),
            true,
        ),
    };
    let repeated = colors.windows(2).any(|w: &[Rgba8]| w[0] == w[1]);
    ScratchGradient {
        colors,
        exact_end,
        repeated,
        ham: ctx.mode.ham(),
    }
}

/// Index du registre de base Hold-And-Modify de couleur `c`, `None` si `c`
/// n'en est pas un (ou si le mode n'est pas HAM). Le premier pixel d'une
/// ligne HAM, et le premier après un pixel transparent, doit être un
/// registre de base.
pub fn ham_base_index(ctx: &ColorContext, c: Rgba8) -> Option<usize> {
    let mode = ctx.mode.ham()?;
    let code = ham::code_of(mode, c);
    ham::base_codes(mode, &ctx.base)
        .iter()
        .position(|&b| b == code)
}

/// Description d'une couleur de palette temporaire : code HAM (`$RGB`,
/// `$RRGGBB`), sinon `#RRGGBB` (et l'alpha si le mode en a un).
pub fn describe_scratch(mode: &ModeProfile, c: Rgba8) -> String {
    if let Some(h) = mode.ham() {
        let digits = (h.component_bits() * 3 / 4) as usize;
        return format!("${:0digits$X}", ham::code_of(h, c));
    }
    match mode.color {
        ColorModel::Direct { alpha: true, .. } => {
            format!("#{:06X} α{}", c.to_rgb24(), c.a)
        }
        _ => format!("#{:06X}", c.to_rgb24()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::find_mode;
    use crate::model::{default_fill, default_palette};
    use sprite_core::color::Hsv;
    use sprite_core::{History, Ink, Palette, Point, Size, Sprite};

    fn project(machine: &str, mode: &str) -> (&'static ModeProfile, Project) {
        let (_, m) = find_mode(machine, mode).unwrap();
        let p = Project::new(
            "t",
            machine,
            mode,
            default_palette(m),
            m.default_size,
            default_fill(m),
        )
        .unwrap();
        (m, p)
    }

    fn scope(m: &'static ModeProfile, p: &Project) -> PaletteScope {
        PaletteScope::new(m, p, 0, Some(SpriteRef::new(0, 0))).unwrap()
    }

    #[test]
    fn cga_set_is_chosen_as_a_whole() {
        let (m, mut p) = project("pc-cga", "sw-320x200");
        let s = scope(m, &p);
        assert_eq!(s.color_sets().len(), 6);
        assert_eq!(s.current_set(), Some(3));
        // Fond : entrée libre ; entrées 1 à 3 : refusées aux outils et à
        // l'édition une par une.
        assert_eq!(s.access(0), EntryAccess::Shared);
        assert_eq!(s.access(2), EntryAccess::SetMember);
        assert_eq!(s.copy(0, 2), Err(PaletteToolError::SetMember(2)));
        assert_eq!(
            s.edit(&p, &[(1, HwColor(9))], "x"),
            Err(PaletteToolError::SetMember(1))
        );
        assert!(s.edit(&p, &[(0, HwColor(9))], "x").unwrap().is_some());
        assert_eq!(s.choose_set(&p, 6), Err(PaletteToolError::UnknownSet(6)));
        assert_eq!(s.choose_set(&p, 3).unwrap(), None);
        let mut h = History::new(32);
        let edit = s.choose_set(&p, 4).unwrap().unwrap();
        h.execute(&mut p, edit).unwrap();
        assert_eq!(p.palettes[0].entries, [0, 3, 4, 7].map(HwColor).to_vec());
        assert!(!crate::validate::validate_project(&p).has_errors());
        h.undo(&mut p).unwrap();
        assert_eq!(p.palettes[0].entries, [0, 11, 13, 15].map(HwColor).to_vec());
    }

    #[test]
    fn copy_is_one_undo_step() {
        let (m, mut p) = project("cpc", "sw-mode0");
        let s = scope(m, &p);
        let changes = s.copy(3, 5).unwrap();
        assert_eq!(changes, vec![(5, s.codes[3])]);
        let edit = s.edit(&p, &changes, "copie").unwrap().unwrap();
        assert!(matches!(edit, Edit::PaletteEntry { index: 5, .. }));
        let before = p.clone();
        let mut h = History::default();
        h.execute(&mut p, edit).unwrap();
        assert_eq!(p.palettes[0].entries[5], p.palettes[0].entries[3]);
        h.undo(&mut p).unwrap();
        assert_eq!(p, before);
        // Copie d'une entrée sur elle-même : rien à faire.
        assert_eq!(s.edit(&p, &s.copy(2, 2).unwrap(), "x").unwrap(), None);
        assert_eq!(s.copy(40, 2), Err(PaletteToolError::Missing(40)));
    }

    #[test]
    fn hsv_result_is_rounded_to_the_physical_palette() {
        let (m, p) = project("cpc", "sw-mode0");
        let s = scope(m, &p);
        // Orange pur : n'existe pas sur le CPC, arrondi à une des 27
        // couleurs.
        let hsv = Hsv {
            h: 30.0,
            s: 1.0,
            v: 1.0,
        };
        let [(i, code)] = s.hsv(1, hsv).unwrap()[..] else {
            panic!()
        };
        assert_eq!(i, 1);
        assert!(m.color.physical().contains(code));
        assert_eq!(code, m.color.physical().nearest(hsv.to_rgba(255)));
    }

    #[test]
    fn indexed_gradient_rounds_and_reports_repeats() {
        let (m, mut p) = project("cpc", "sw-mode0");
        // Noir en 0, blanc vif en 15 : 14 entrées entre les deux pour
        // 3 niveaux de gris sur le CPC (0, 13, 26) → répétitions.
        p.palettes[0].entries[0] = HwColor(0);
        p.palettes[0].entries[15] = HwColor(26);
        let s = scope(m, &p);
        let plan = s.gradient(0, 15, GradientSpace::Rgb).unwrap();
        assert_eq!(plan.changes.len(), 14);
        assert!(plan.repeated);
        assert!(
            plan.changes
                .iter()
                .all(|(_, c)| m.color.physical().contains(*c))
        );
        // Dans l'autre sens : mêmes entrées, ordre des couleurs inversé.
        let back = s.gradient(15, 0, GradientSpace::Rgb).unwrap();
        assert_eq!(back.changes.len(), 14);
        assert_eq!(back.changes[0].1, HwColor(0));
        // Entrées voisines : rien entre les deux.
        assert_eq!(
            s.gradient(3, 4, GradientSpace::Hsv),
            Err(PaletteToolError::NothingBetween)
        );
        // Une seule étape d'annulation pour tout le dégradé.
        let edit = s.edit(&p, &plan.changes, "dégradé").unwrap().unwrap();
        assert!(matches!(edit, Edit::Palette { .. }));
    }

    #[test]
    fn fixed_palette_refuses_every_tool() {
        let (m, p) = project("zx-spectrum", "sw-attr8x8");
        let s = scope(m, &p);
        assert!(s.is_fixed());
        assert_eq!(s.copy(1, 2), Err(PaletteToolError::Fixed));
        assert!(s.gradient(0, 7, GradientSpace::Rgb).is_err());
        assert_eq!(
            s.edit(&p, &[(2, HwColor(1))], "x"),
            Err(PaletteToolError::Fixed)
        );
    }

    #[test]
    fn half_brite_follows_and_derived_entries_are_refused() {
        let (m, mut p) = project("amiga-ocs", "sw-ehb");
        let s = scope(m, &p);
        assert_eq!(
            s.copy(1, 40),
            Err(PaletteToolError::HalfBrite {
                index: 40,
                source: 8
            })
        );
        let changes = s.copy(1, 8).unwrap();
        let edit = s.edit(&p, &changes, "copie").unwrap().unwrap();
        assert!(
            matches!(edit, Edit::Palette { .. }),
            "registre et demi-teinte"
        );
        edit.apply(&mut p, true).unwrap();
        let e = &p.palettes[0].entries;
        assert_eq!(e[8], e[1]);
        assert_eq!(e[40].0, crate::profiles::amiga::half_brite(e[1].0));
        // Dégradé 0 → 40 : seules les entrées 1 à 31 changent (33 à 39
        // sautées), chacune avec sa demi-teinte.
        let s = scope(m, &p);
        let plan = s.gradient(0, 40, GradientSpace::Rgb).unwrap();
        assert_eq!(plan.changes.len(), 31);
        assert_eq!(plan.skipped, (32..40).collect::<Vec<_>>());
    }

    #[test]
    fn enterprise_fixbias_block_is_left_to_manual_editing() {
        let (m, p) = project("enterprise", "sw-pixel16");
        let s = scope(m, &p);
        assert_eq!(s.access(7), EntryAccess::Shared);
        assert_eq!(s.access(8), EntryAccess::FixBiasBlock);
        assert_eq!(s.copy(0, 9), Err(PaletteToolError::FixBias(9)));
        let plan = s.gradient(0, 15, GradientSpace::Rgb).unwrap();
        assert_eq!(plan.changes.len(), 7, "entrées 1 à 7");
        assert_eq!(plan.skipped, (8..15).collect::<Vec<_>>());
        // Édition manuelle (dialogue) : acceptée.
        assert!(s.edit(&p, &[(9, HwColor(1))], "x").unwrap().is_some());
    }

    #[test]
    fn roles_per_sprite_and_transparent_entries() {
        let (m, mut p) = project("c64", "hw-multicolor");
        let s = scope(m, &p);
        assert_eq!(s.access(0), EntryAccess::Transparent);
        assert_eq!(s.access(2), EntryAccess::PerSprite);
        assert_eq!(s.copy(1, 0), Err(PaletteToolError::Transparent(0)));
        // Registre propre : écrit dans le sprite courant, pas dans la
        // palette partagée.
        let shared = p.palettes[0].clone();
        let edit = s
            .edit(&p, &s.copy(1, 2).unwrap(), "copie")
            .unwrap()
            .unwrap();
        assert!(matches!(edit, Edit::Sprite { .. }));
        edit.apply(&mut p, true).unwrap();
        assert_eq!(p.palettes[0], shared);
        assert_eq!(
            p.sheets[0].sprites[0].own_colors.get(&2),
            Some(&shared.entries[1])
        );
        // Sans sprite courant : refus explicite.
        let s = PaletteScope::new(m, &p, 0, None).unwrap();
        assert_eq!(
            s.edit(&p, &[(2, HwColor(3))], "x"),
            Err(PaletteToolError::NoSprite(2))
        );
    }

    #[test]
    fn transparent_index_of_a_free_palette_is_skipped_by_gradients() {
        let (m, p) = project("msx2", "hw-sprite-m2");
        let s = scope(m, &p);
        if m.transparency == Transparency::Index(0) {
            assert_eq!(s.access(0), EntryAccess::Transparent);
            assert!(s.gradient(1, 3, GradientSpace::Rgb).is_ok());
        }
        let (m, p) = project("msx2", "sw-screen5");
        let s = scope(m, &p);
        assert!(s.gradient(0, 15, GradientSpace::Rgb).is_ok());
    }

    #[test]
    fn screen11_palette_pixels_follow_their_entry() {
        let (m, mut p) = project("msx2plus", "sw-yae");
        let s = scope(m, &p);
        let physical = s.physical;
        let c1 = physical.to_rgba(s.codes[1]).unwrap();
        let c2 = physical.to_rgba(s.codes[2]).unwrap();
        let f = &mut p.sheets[0].sprites[0].animations[0].frames[0];
        f.paint(Point::new(0, 0), Ink::Color(c1.to_u32()), m.transparency);
        f.paint(Point::new(1, 0), Ink::Color(c2.to_u32()), m.transparency);
        // Entrée 1 ← couleur de l'entrée 2 et entrée 2 ← couleur de
        // l'entrée 1, en même temps : chaque pixel suit sa propre entrée.
        let changes = [(1, s.codes[2]), (2, s.codes[1])];
        let edit = s.edit(&p, &changes, "échange").unwrap().unwrap();
        assert!(matches!(edit, Edit::Batch { .. }));
        edit.apply(&mut p, true).unwrap();
        let f = &p.sheets[0].sprites[0].animations[0].frames[0];
        assert_eq!(f.pixels.get(Point::new(0, 0)), Some(c2.to_u32()));
        assert_eq!(f.pixels.get(Point::new(1, 0)), Some(c1.to_u32()));
    }

    #[test]
    fn direct_modes_without_palette_have_no_scope_but_a_scratch_palette() {
        let (m, p) = project("pc-modern", "rgba32");
        assert_eq!(
            PaletteScope::new(m, &p, 0, None),
            Err(PaletteToolError::NoPalette)
        );
        assert!(has_scratch(m));
        let (m, _) = project("cpc", "sw-mode0");
        assert!(!has_scratch(m));
    }

    #[test]
    fn scratch_gradient_in_a_direct_mode_is_quantized() {
        let (m, p) = project("pc-modern", "rgb565");
        let ctx = ColorContext::for_sprite(m, &p, &p.sheets[0].sprites[0]);
        let g = scratch_gradient(
            &ctx,
            Rgba8::rgb(0, 0, 0),
            Rgba8::rgb(255, 128, 0),
            9,
            GradientSpace::Rgb,
        );
        assert_eq!(g.colors.len(), 9);
        assert!(g.exact_end);
        for c in &g.colors {
            assert_eq!(snap_scratch(&ctx, *c), *c, "couleur hors grille 565");
        }
        assert_eq!(g.colors[8], snap_scratch(&ctx, Rgba8::rgb(255, 128, 0)));
        // RGBA : alpha interpolé.
        let (m, p) = project("pc-modern", "rgba32");
        let ctx = ColorContext::for_sprite(m, &p, &p.sheets[0].sprites[0]);
        let g = scratch_gradient(
            &ctx,
            Rgba8::new(255, 0, 0, 0),
            Rgba8::new(255, 0, 0, 255),
            3,
            GradientSpace::Hsv,
        );
        assert_eq!(g.colors[1], Rgba8::new(255, 0, 0, 128));
    }

    #[test]
    fn scratch_gradient_in_ham_is_a_staircase_of_modify_pixels() {
        for (machine, mode_id) in [("amiga-ocs", "sw-ham6"), ("amiga-aga", "sw-ham8")] {
            let (m, mut p) = project(machine, mode_id);
            let ham_mode = m.ham().unwrap();
            let a = Rgba8::rgb(20, 200, 40);
            let b = Rgba8::rgb(240, 30, 180);
            let ctx = ColorContext::for_sprite(m, &p, &p.sheets[0].sprites[0]);
            let (min, max) = scratch_gradient_bounds(&ctx, a, b);
            for n in [min, max / 2, max] {
                let g = scratch_gradient(&ctx, a, b, n, GradientSpace::Hsv);
                assert_eq!(g.ham, Some(ham_mode));
                assert_eq!(g.colors.len(), n.clamp(min, max));
                let codes: Vec<u32> = g
                    .colors
                    .iter()
                    .map(|&c| ham::code_of(ham_mode, c))
                    .collect();
                for w in codes.windows(2) {
                    assert!(
                        matches!(
                            ham::op_for(ham_mode, Some(w[0]), w[1], &[]),
                            Some(op) if !matches!(op, ham::HamOp::Base(_))
                        ),
                        "{mode_id} : {:X} → {:X}",
                        w[0],
                        w[1]
                    );
                }
            }
            // Départ hors des registres de base : signalé ; une fois ajouté,
            // la ligne peinte avec le dégradé est conforme.
            let g = scratch_gradient(&ctx, a, b, max, GradientSpace::Rgb);
            assert_eq!(ham_base_index(&ctx, g.colors[0]), None);
            let start = HwColor(ham::code_of(ham_mode, g.colors[0]));
            let entries = &mut p.palettes[0].entries;
            if entries.len() < ham_mode.base_entries() {
                entries.push(start);
            } else if let Some(e) = entries.last_mut() {
                *e = start;
            }
            let last = entries.len() - 1;
            let mut s = Sprite::new("s", Size::new(g.colors.len() as u32, 1), 0).unwrap();
            for (x, c) in g.colors.iter().enumerate() {
                s.animations[0].frames[0].paint(
                    Point::new(x as i32, 0),
                    Ink::Color(c.to_u32()),
                    m.transparency,
                );
            }
            p.sheets[0].sprites[0] = s;
            let ctx = ColorContext::for_sprite(m, &p, &p.sheets[0].sprites[0]);
            assert_eq!(ham_base_index(&ctx, g.colors[0]), Some(last));
            let report = crate::validate::validate_project(&p);
            assert!(
                !report.diagnostics.iter().any(|d| d.code.starts_with("ham")),
                "{mode_id} : {:?}",
                report.diagnostics
            );
        }
    }

    #[test]
    fn scratch_capacity_is_bounded() {
        let full = vec![Rgba8::BLACK; SCRATCH_MAX - 1];
        assert_eq!(scratch_extend(&full, &[Rgba8::WHITE]).unwrap().len(), 256);
        assert_eq!(
            scratch_extend(&full, &[Rgba8::WHITE; 2]),
            Err(PaletteToolError::ScratchFull { wanted: 2, free: 1 })
        );
    }

    #[test]
    fn errors_are_translated() {
        let msg = PaletteToolError::Fixed.to_string();
        assert!(!msg.is_empty());
        assert_ne!(
            sprite_i18n::t_in(
                sprite_i18n::Lang::En,
                "aucune entrée modifiable strictement entre les deux extrémités"
            ),
            "aucune entrée modifiable strictement entre les deux extrémités"
        );
        let _ = Palette::new("p", vec![]);
    }
}
