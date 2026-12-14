//! # sprite-hardware — profils de machines et moteur de règles
//!
//! Ce crate décrit **ce que chaque machine cible sait réellement afficher** et
//! vérifie qu'un projet le respecte :
//!
//! - [`model`] : types descriptifs ([`model::MachineProfile`],
//!   [`model::ModeProfile`], [`model::PhysicalPalette`], [`model::Constraint`]…) ;
//! - [`catalog`] : catalogue des machines (profils implémentés et familles
//!   prévues, avec leur statut de vérification) ;
//! - [`context`] : résolution des couleurs d'un sprite (palette logique →
//!   couleurs d'affichage, quantification) ;
//! - [`validate`] : validateur produisant des [`validate::Diagnostic`]
//!   localisés ;
//! - [`repair`] : réparations explicites proposées en mode assisté ;
//! - [`clash`] : gestion du color clash comme sur la machine (mode attributs) ;
//! - [`quantize`] : réduction de couleurs (median cut) ;
//! - [`convert`] : conversion entre machines/modes avec rapport de pertes ;
//! - [`ef9345`] : processeur vidéo Thomson EF9345 (Alice) : cellules,
//!   caractères redéfinis, budget de caractères ;
//! - [`mosaic`] : caractères semi-graphiques en mosaïque (Aquarius) :
//!   découpage des cellules en blocs, contrôle des blocs unis ;
//! - [`compose`] : sprites composés (plusieurs sprites matériels
//!   superposés) : décomposition déterministe, diagnostics, réparation ;
//! - [`color_wheel`] : géométrie du sélecteur « roue » (anneau de teinte,
//!   carré saturation/valeur) et aimantation sur la palette physique ;
//! - [`palette_tools`] : outils de construction de palette (copie, TSV,
//!   dégradé, dégradé HAM en escalier) et palette temporaire.
//!
//! Toute règle encodée ici doit être justifiée par une référence listée dans
//! `docs/hardware/verification.md`. Les familles non vérifiées sont
//! présentes dans le catalogue avec le statut [`model::SupportLevel::Planned`]
//! et ne sont **pas** éditables.

pub mod catalog;
pub mod clash;
pub mod color_wheel;
pub mod compose;
pub mod context;
pub mod convert;
pub mod ef9345;
pub mod fill;
pub mod ham;
pub mod line_palette;
pub mod model;
pub mod mosaic;
pub mod palette_tools;
pub mod profiles;
pub mod quantize;
pub mod repair;
pub mod scene;
pub mod validate;
pub mod yae;
pub mod yjk;

pub use catalog::{find_mode, machines};
pub use context::ColorContext;
pub use model::{MachineProfile, ModeProfile, SupportLevel};
pub use validate::{Diagnostic, Report, Severity};
