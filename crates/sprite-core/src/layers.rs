//! Couches matérielles d'un sprite composé.
//!
//! Un **sprite composé** est dessiné comme une seule image (une frame par
//! image d'animation), dans une palette logique étendue où **chaque index
//! désigne une couche**. La pile de couches ([`LayerStack`]) dit quelles
//! couches existent et dans quel ordre de priorité ; la décomposition de
//! l'image en sprites matériels est une fonction déterministe du crate
//! `sprite-hardware` (`compose::decompose`), appelée par la validation,
//! l'aperçu matériel et les exports. C'est l'« option C » de
//! `docs/requirements/proposition-composition-sprites.md` (ADR-055).
//!
//! Le noyau ne fait que **stocker** la pile : les règles (nombre de couches,
//! types admis, sens de chaque index) sont celles du mode cible et sont
//! vérifiées par `sprite-hardware`. Les invariants structurels vérifiés ici
//! ([`LayerStack::check`]) sont indépendants de la machine : au moins une
//! couche, au plus [`MAX_LAYERS`], pas deux couches qui revendiquent le même
//! index.
//!
//! Techniques couvertes : Commodore 64 (couche multicolore et couches haute
//! résolution, ADR-055), TMS9918A du MSX1 et du TI-99/4A (plans
//! monochromes superposés, ADR-056) et V9938/V9958 des MSX2, MSX2+ et turbo R
//! (plans du mode 2 superposés ou combinés par OU grâce au bit CC, ADR-057).
//!
//! Le Spectrum Next (sprites relatifs, ADR-058) découpe l'image en **tuiles**
//! de 16×16 pixels : une couche est une tuile, désignée par sa position dans
//! la grille ([`LayerKind::NextAnchor`], [`LayerKind::NextRelative`]) et non
//! par un index de palette. L'image y est en index de la palette des sprites
//! (256 entrées) ; en 4 bits, l'offset de palette de chaque tuile fixe la
//! tranche de 16 entrées que ses pixels peuvent employer.
//!
//! Le CPC Plus (ASIC) et le Picocomputer 6502 (mode 5 personnalisé du VGA)
//! découpent de même l'image en tuiles juxtaposées (méta-sprite, ADR-060) :
//! [`LayerKind::Tile`] désigne une tuile par sa case, sans index ni attribut
//! propre (16×16 pixels sur le CPC Plus, 64×64 au plus sur le RP6502 ; la
//! géométrie est celle de la règle du mode, crate `sprite-hardware`).
//!
//! Le V9938 fait exception à « un index = une couche » : la couleur d'un plan
//! est choisie **par ligne** (table de couleurs du mode 2) et la combinaison OU
//! fabrique une couleur à partir de plusieurs plans. L'image composée y est
//! donc dessinée directement en **codes de couleur** (0 à 15, la palette du
//! VDP) et c'est la décomposition qui répartit les pixels entre les plans
//! ([`LayerKind::V9938Plane`], [`V9938Combine`]).
//!
//! La visibilité d'une couche dans l'éditeur n'est **pas** stockée ici : c'est
//! un réglage d'affichage de l'application, qui ne modifie jamais les
//! données (même principe que la table lumineuse).

use crate::error::CoreError;
use crate::frame::Px;
use serde::{Deserialize, Serialize};
use sprite_i18n::tr;

/// Nombre maximal de couches d'une pile (borne de sûreté, indépendante de la
/// machine) : 128, le nombre de sprites du Spectrum Next (une tuile par
/// sprite) ; le TMS9918A (MSX1, TI-99/4A) en admet 32, le C64 et le V9938
/// (MSX2) 8 au plus.
pub const MAX_LAYERS: usize = 128;

/// Nature d'une couche, propre à une technique de composition.
///
/// Chaque variante fixe les **index de la palette logique** qui
/// appartiennent à la couche ([`LayerKind::indices`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayerKind {
    /// Commodore 64 : sprite multicolore (pixels doubles en largeur). Index
    /// 1 (`$D025`, partagé), 2 (`$D027+n`, propre au sprite) et 3 (`$D026`,
    /// partagé).
    C64Multicolor,
    /// Commodore 64 : sprite haute résolution numéro `slot` (1 à 7) de la
    /// pile ; un seul index, `3 + slot`, de couleur `$D027+n` propre.
    C64Hires {
        /// Rang de la couche haute résolution (1 à 7). Il fixe l'index de
        /// palette de la couche, **pas** sa priorité : réordonner la pile ne
        /// change donc jamais le sens des pixels.
        slot: u8,
    },
    /// TMS9918A (MSX1, TI-99/4A) : plan de sprite monochrome de rang `slot`
    /// (1 à 32) ; un seul index, `slot`, dont la couleur est celle de
    /// l'octet 3 de la table d'attributs du plan (propre au sprite, code 0
    /// transparent).
    TmsPlane {
        /// Rang du plan (1 à 32). Il fixe l'index de palette du plan
        /// (`slot`), **pas** sa priorité : réordonner la pile ne change donc
        /// jamais le sens des pixels.
        slot: u8,
    },
    /// V9938/V9958 (MSX2, MSX2+, turbo R), sprite mode 2 : plan de rang
    /// `slot` (1 à 8). Sa couleur est donnée **ligne par ligne** par la table
    /// de couleurs des sprites (16 octets par plan : bit 7 EC, bit 6 CC,
    /// bit 5 IC, bits 3–0 code couleur). Le plan ne possède **aucun** index :
    /// l'image composée est en codes de couleur (0 à 15) et la décomposition
    /// (crate `sprite-hardware`, `compose`) attribue chaque pixel aux plans
    /// selon la technique `combine`, commune à tous les plans de la pile.
    V9938Plane {
        /// Rang du plan (1 à 8) : identité et libellé seulement ; la priorité
        /// est donnée par la position dans la pile.
        slot: u8,
        /// Technique de combinaison du plan.
        combine: V9938Combine,
    },
    /// ZX Spectrum Next : tuile **ancre** d'un groupe de sprites relatifs,
    /// à la colonne `col` et à la ligne `row` de la grille des tuiles de
    /// 16×16 pixels de l'image (pixels `16·col … 16·col + 15`). C'est un
    /// sprite ordinaire (attributs à 5 octets) : les sprites relatifs qui le
    /// suivent dans la table des attributs prennent sa position comme origine
    /// et sa visibilité (« it internally stores characteristics of the last
    /// anchor sprite seen », wiki.specnext.dev/Sprites ; VHDL `sprites.vhd`).
    /// Elle n'a aucun index propre ; elle est **la première** couche de la
    /// pile.
    NextAnchor {
        /// Colonne de la tuile (0 = gauche).
        col: u8,
        /// Ligne de la tuile (0 = haut).
        row: u8,
        /// Offset de palette (bits 7–4 de l'attribut 2) : en 4 bits, la tuile
        /// affiche les entrées `16·offset … 16·offset + 15` ; 0 en 8 bits.
        palette_offset: u8,
        /// Type du groupe (bit T de l'attribut 4) : `false` composite (les
        /// relatifs gardent leurs propres rotation, miroirs et
        /// agrandissement), `true` unifié (ceux de l'ancre s'appliquent au
        /// groupe entier, comme à un seul sprite).
        unified: bool,
    },
    /// ZX Spectrum Next : tuile **relative** (bits 7–6 de l'attribut 4 à
    /// `01`), placée par un décalage signé de 8 bits par rapport à l'ancre :
    /// `16·(col − col_ancre)`, `16·(row − row_ancre)`.
    NextRelative {
        /// Colonne de la tuile (0 = gauche).
        col: u8,
        /// Ligne de la tuile (0 = haut).
        row: u8,
        /// Offset de palette absolu de la tuile (bit PR à 0) ; 0 en 8 bits.
        palette_offset: u8,
    },
    /// Tuile d'un **méta-sprite** juxtaposé (CPC Plus, Picocomputer 6502,
    /// ADR-060), à la colonne `col` et à la ligne `row` de la grille des
    /// tuiles de l'image. Chaque tuile est un sprite matériel ordinaire, placé
    /// à la position de l'objet plus celle de sa case ; elle n'a ni index ni
    /// couleur propre (palette commune du CPC Plus, palette du sprite sur le
    /// RP6502). Le côté des tuiles est fixé par la règle du mode
    /// (`sprite_hardware::model::CompositionRule::Tiles`).
    Tile {
        /// Colonne de la tuile (0 = gauche).
        col: u8,
        /// Ligne de la tuile (0 = haut).
        row: u8,
    },
}

/// Technique de combinaison d'un plan du V9938 (sprite mode 2), commune à
/// tous les plans d'un sprite composé.
///
/// Référence : MSX2 Technical Handbook, ch. 4, § 5.3.2 (*Sprite colour
/// table*, bit CC, figure 4.68) ; ADR-057.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum V9938Combine {
    /// Superposition : bit CC à 0 sur toutes les lignes ; chaque pixel vient
    /// d'un seul plan, le plan de devant (plus petit numéro) est prioritaire.
    /// La couleur de chaque plan est choisie ligne par ligne par la
    /// décomposition (N plans : N couleurs au plus par ligne).
    Overlay,
    /// Combinaison OU à **code fixe** : le plan a le code couleur donné (1 à
    /// 15) sur toutes ses lignes. Le premier plan de la pile a CC = 0 (plan
    /// de base), les suivants CC = 1 : là où ils se recouvrent, le VDP
    /// affiche le OU de leurs codes. Codes 1, 2, 4 et 8 : les 15 couleurs.
    OrCode(u8),
    /// Combinaison OU à **codes libres par ligne** : la décomposition choisit,
    /// pour chaque ligne, les codes des plans dont les OU donnent les
    /// couleurs de la ligne. CC comme pour [`V9938Combine::OrCode`].
    OrFree,
}

impl V9938Combine {
    /// Vrai pour les deux techniques à combinaison OU (bit CC).
    pub fn is_or(self) -> bool {
        !matches!(self, V9938Combine::Overlay)
    }
}

impl LayerKind {
    /// Premier index de palette d'une couche haute résolution C64 : la
    /// couche de rang `slot` a l'index `C64_HIRES_BASE + slot`.
    pub const C64_HIRES_BASE: Px = 3;

    /// Index de palette logique qui appartiennent à la couche.
    ///
    /// ```
    /// use sprite_core::layers::LayerKind;
    /// assert_eq!(LayerKind::C64Multicolor.indices(), vec![1, 2, 3]);
    /// assert_eq!(LayerKind::C64Hires { slot: 2 }.indices(), vec![5]);
    /// assert_eq!(LayerKind::TmsPlane { slot: 3 }.indices(), vec![3]);
    /// // Plan du V9938 : aucun index propre (image en codes de couleur).
    /// use sprite_core::layers::V9938Combine;
    /// assert!(LayerKind::V9938Plane { slot: 1, combine: V9938Combine::Overlay }
    ///     .indices()
    ///     .is_empty());
    /// // Tuile du Spectrum Next : désignée par sa position, sans index.
    /// assert!(LayerKind::NextRelative { col: 1, row: 0, palette_offset: 2 }
    ///     .indices()
    ///     .is_empty());
    /// ```
    pub fn indices(self) -> Vec<Px> {
        match self {
            LayerKind::C64Multicolor => vec![1, 2, 3],
            LayerKind::C64Hires { slot } => vec![Self::C64_HIRES_BASE + Px::from(slot)],
            LayerKind::TmsPlane { slot } => vec![Px::from(slot)],
            LayerKind::V9938Plane { .. }
            | LayerKind::NextAnchor { .. }
            | LayerKind::NextRelative { .. }
            | LayerKind::Tile { .. } => Vec::new(),
        }
    }

    /// Vrai si l'index `px` appartient à la couche (toujours faux pour un
    /// plan du V9938 et pour une tuile, voir [`LayerKind::V9938Plane`],
    /// [`LayerKind::NextAnchor`] et [`LayerKind::Tile`]).
    pub fn owns(self, px: Px) -> bool {
        match self {
            LayerKind::C64Multicolor => (1..=3).contains(&px),
            LayerKind::C64Hires { slot } => px == Self::C64_HIRES_BASE + Px::from(slot),
            LayerKind::TmsPlane { slot } => px == Px::from(slot),
            LayerKind::V9938Plane { .. }
            | LayerKind::NextAnchor { .. }
            | LayerKind::NextRelative { .. }
            | LayerKind::Tile { .. } => false,
        }
    }

    /// Tuile du Spectrum Next : `(colonne, ligne, offset de palette)` ;
    /// `None` pour les autres couches.
    ///
    /// ```
    /// use sprite_core::layers::LayerKind;
    /// let a = LayerKind::NextAnchor { col: 1, row: 2, palette_offset: 3, unified: true };
    /// assert_eq!(a.next_tile(), Some((1, 2, 3)));
    /// assert_eq!(LayerKind::C64Multicolor.next_tile(), None);
    /// ```
    pub fn next_tile(self) -> Option<(u8, u8, u8)> {
        match self {
            LayerKind::NextAnchor {
                col,
                row,
                palette_offset,
                ..
            }
            | LayerKind::NextRelative {
                col,
                row,
                palette_offset,
            } => Some((col, row, palette_offset)),
            _ => None,
        }
    }

    /// Case `(colonne, ligne)` d'une couche qui est une tuile (Spectrum Next
    /// ou méta-sprite juxtaposé) ; `None` pour les couches superposées.
    ///
    /// ```
    /// use sprite_core::layers::LayerKind;
    /// assert_eq!(LayerKind::Tile { col: 2, row: 1 }.tile(), Some((2, 1)));
    /// let r = LayerKind::NextRelative { col: 1, row: 0, palette_offset: 4 };
    /// assert_eq!(r.tile(), Some((1, 0)));
    /// assert_eq!(LayerKind::TmsPlane { slot: 1 }.tile(), None);
    /// ```
    pub fn tile(self) -> Option<(u8, u8)> {
        match self {
            LayerKind::Tile { col, row } => Some((col, row)),
            other => other.next_tile().map(|(col, row, _)| (col, row)),
        }
    }
}

/// Couche d'un sprite composé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layer {
    /// Nature (et donc index de palette) de la couche.
    pub kind: LayerKind,
    /// Nom libre affiché dans l'éditeur (vide : nom par défaut).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

impl Layer {
    /// Couche sans nom.
    pub fn new(kind: LayerKind) -> Self {
        Self {
            kind,
            name: String::new(),
        }
    }
}

/// Pile de couches d'un sprite composé, **de l'avant vers l'arrière** : la
/// couche 0 est devant (elle recevra le plus petit numéro de sprite
/// matériel sur les machines où ce numéro donne la priorité, comme le
/// VIC-II).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerStack {
    /// Couches, de l'avant vers l'arrière.
    pub layers: Vec<Layer>,
}

impl LayerStack {
    /// Pile formée des couches données (de l'avant vers l'arrière).
    pub fn new(kinds: impl IntoIterator<Item = LayerKind>) -> Self {
        Self {
            layers: kinds.into_iter().map(Layer::new).collect(),
        }
    }

    /// Nombre de couches.
    pub fn len(&self) -> usize {
        self.layers.len()
    }

    /// Vrai si la pile est vide (état invalide, voir [`Self::check`]).
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// Rang (0 = devant) de la couche qui possède l'index `px`, `None` si
    /// aucune couche ne le possède.
    ///
    /// ```
    /// use sprite_core::layers::{LayerKind, LayerStack};
    /// let s = LayerStack::new([LayerKind::C64Hires { slot: 1 }, LayerKind::C64Multicolor]);
    /// assert_eq!(s.layer_of(4), Some(0));
    /// assert_eq!(s.layer_of(2), Some(1));
    /// assert_eq!(s.layer_of(5), None);
    /// ```
    pub fn layer_of(&self, px: Px) -> Option<usize> {
        self.layers.iter().position(|l| l.kind.owns(px))
    }

    /// Vérifie les invariants structurels : au moins une couche, au plus
    /// [`MAX_LAYERS`], et deux couches ne revendiquent jamais le même index.
    ///
    /// # Erreurs
    /// [`CoreError::Invariant`] décrivant le premier problème.
    pub fn check(&self) -> Result<(), CoreError> {
        if self.layers.is_empty() {
            return Err(CoreError::Invariant(tr!("pile de couches vide")));
        }
        if self.layers.len() > MAX_LAYERS {
            return Err(CoreError::Invariant(tr!(
                "{} couches (au plus {MAX_LAYERS})",
                self.layers.len()
            )));
        }
        for (i, a) in self.layers.iter().enumerate() {
            for b in &self.layers[i + 1..] {
                if let Some(px) = a.kind.indices().into_iter().find(|&px| b.kind.owns(px)) {
                    return Err(CoreError::Invariant(tr!(
                        "deux couches revendiquent l'index {px}"
                    )));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indices_are_tied_to_the_kind_not_the_rank() {
        let front = LayerStack::new([LayerKind::C64Hires { slot: 1 }, LayerKind::C64Multicolor]);
        let back = LayerStack::new([LayerKind::C64Multicolor, LayerKind::C64Hires { slot: 1 }]);
        assert_eq!(front.layer_of(4), Some(0));
        assert_eq!(back.layer_of(4), Some(1));
        // Index 0 (transparent) n'appartient à aucune couche.
        assert_eq!(front.layer_of(0), None);
    }

    #[test]
    fn check_refuses_empty_and_duplicate_stacks() {
        assert!(LayerStack::new([]).check().is_err());
        let dup = LayerStack::new([
            LayerKind::C64Hires { slot: 2 },
            LayerKind::C64Hires { slot: 2 },
        ]);
        assert!(dup.check().is_err());
        let two_mc = LayerStack::new([LayerKind::C64Multicolor, LayerKind::C64Multicolor]);
        assert!(two_mc.check().is_err());
        let ok = LayerStack::new([
            LayerKind::C64Hires { slot: 1 },
            LayerKind::C64Multicolor,
            LayerKind::C64Hires { slot: 2 },
        ]);
        assert!(ok.check().is_ok());
        let many = LayerStack::new((0..33).map(|_| LayerKind::C64Multicolor));
        // Deux couches multicolores revendiquent les mêmes index.
        assert!(many.check().is_err());
        // 32 plans TMS9918A distincts : la limite matérielle, admise.
        let planes = LayerStack::new((1..=32).map(|slot| LayerKind::TmsPlane { slot }));
        assert!(planes.check().is_ok());
        // 33 plans : la pile reste structurellement valide (borne de sûreté
        // de 128) ; la limite de 32 plans est celle du mode, vérifiée par
        // `sprite-hardware` (`compose.stack`).
        let more = LayerStack::new((1..=33).map(|slot| LayerKind::TmsPlane { slot }));
        assert!(more.check().is_ok());
        let dup = LayerStack::new([
            LayerKind::TmsPlane { slot: 1 },
            LayerKind::TmsPlane { slot: 1 },
        ]);
        assert!(dup.check().is_err());
    }

    #[test]
    fn tms_planes_own_their_slot_index() {
        let s = LayerStack::new([
            LayerKind::TmsPlane { slot: 3 },
            LayerKind::TmsPlane { slot: 1 },
        ]);
        assert_eq!(s.layer_of(3), Some(0));
        assert_eq!(s.layer_of(1), Some(1));
        assert_eq!(s.layer_of(2), None);
        assert_eq!(s.layer_of(0), None);
        // Sérialisation : variante ajoutée à la fin, les piles C64 du
        // format 4 se relisent à l'identique.
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains(r#"{"TmsPlane":{"slot":3}}"#), "{json}");
        assert_eq!(serde_json::from_str::<LayerStack>(&json).unwrap(), s);
    }

    #[test]
    fn v9938_planes_own_no_index_and_serialize_their_technique() {
        let s = LayerStack::new([
            LayerKind::V9938Plane {
                slot: 1,
                combine: V9938Combine::OrCode(1),
            },
            LayerKind::V9938Plane {
                slot: 2,
                combine: V9938Combine::OrCode(2),
            },
        ]);
        assert!(s.check().is_ok());
        assert_eq!(s.layer_of(1), None);
        assert!(V9938Combine::OrFree.is_or());
        assert!(!V9938Combine::Overlay.is_or());
        let json = serde_json::to_string(&s).unwrap();
        assert!(
            json.contains(r#"{"V9938Plane":{"slot":1,"combine":{"OrCode":1}}}"#),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<LayerStack>(&json).unwrap(), s);
        let free = LayerStack::new([LayerKind::V9938Plane {
            slot: 1,
            combine: V9938Combine::OrFree,
        }]);
        let json = serde_json::to_string(&free).unwrap();
        assert!(json.contains(r#""combine":"OrFree""#), "{json}");
    }

    #[test]
    fn next_tiles_own_no_index_and_serialize_their_position() {
        let s = LayerStack::new([
            LayerKind::NextAnchor {
                col: 0,
                row: 0,
                palette_offset: 1,
                unified: true,
            },
            LayerKind::NextRelative {
                col: 1,
                row: 0,
                palette_offset: 2,
            },
        ]);
        assert!(s.check().is_ok());
        assert_eq!(s.layer_of(1), None);
        let json = serde_json::to_string(&s).unwrap();
        assert!(
            json.contains(r#"{"NextAnchor":{"col":0,"row":0,"palette_offset":1,"unified":true}}"#),
            "{json}"
        );
        assert!(
            json.contains(r#"{"NextRelative":{"col":1,"row":0,"palette_offset":2}}"#),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<LayerStack>(&json).unwrap(), s);
        // 128 tuiles (128 sprites du Next) : admises ; 129 : refusées.
        let many = LayerStack::new((0..128u32).map(|i| LayerKind::NextRelative {
            col: (i % 8) as u8,
            row: (i / 8) as u8,
            palette_offset: 0,
        }));
        assert!(many.check().is_ok());
        let more = LayerStack::new((0..129).map(|_| LayerKind::C64Multicolor));
        assert!(more.check().is_err());
    }

    #[test]
    fn generic_tiles_own_no_index_and_serialize_their_position() {
        let s = LayerStack::new([
            LayerKind::Tile { col: 0, row: 0 },
            LayerKind::Tile { col: 1, row: 0 },
        ]);
        assert!(s.check().is_ok());
        assert_eq!(s.layer_of(0), None);
        assert_eq!(s.layer_of(1), None);
        assert!(LayerKind::Tile { col: 3, row: 2 }.indices().is_empty());
        assert_eq!(LayerKind::Tile { col: 3, row: 2 }.next_tile(), None);
        // Variante ajoutée à la fin : les piles déjà écrites en version 4 se
        // relisent à l'identique.
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains(r#"{"Tile":{"col":1,"row":0}}"#), "{json}");
        assert_eq!(serde_json::from_str::<LayerStack>(&json).unwrap(), s);
    }

    #[test]
    fn serde_roundtrip_and_compact_names() {
        let mut s = LayerStack::new([LayerKind::C64Multicolor, LayerKind::C64Hires { slot: 3 }]);
        s.layers[1].name = "contour".into();
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("\"name\":\"\""));
        assert_eq!(serde_json::from_str::<LayerStack>(&json).unwrap(), s);
    }
}
