//! # sprite-core — noyau de l'éditeur de sprites rétro
//!
//! Ce crate contient le **modèle de données** et les **opérations d'édition**
//! de l'éditeur, sans aucune dépendance à une interface graphique, à une
//! machine cible particulière ou à une boucle d'événements :
//!
//! - [`geom`] : points, tailles et rectangles entiers ;
//! - [`color`] : couleurs RGBA 8 bits et codes de couleur matériels opaques ;
//! - [`raster`] : grille 2D générique ([`raster::Raster`]) et sa sérialisation ;
//! - [`frame`] : une image d'animation (pixels + masque optionnel) ;
//! - [`palette`], [`sprite`], [`animation`], [`project`] : la hiérarchie
//!   projet → planches → sprites → animations → frames ;
//! - [`layers`] : pile de couches matérielles d'un sprite composé (format de
//!   projet 4) ;
//! - [`tools`] : algorithmes de tracé (lignes, cercles, polygones, remplissage,
//!   aérographe, transformations, filtres) ;
//! - [`playback`] : séquencement des animations (boucle, ping-pong, une fois,
//!   sens inverse) ;
//! - [`history`] : transactions réversibles pour annuler/rétablir.
//!
//! ## Sémantique des pixels
//!
//! Un pixel est stocké sous forme d'un [`frame::Px`] (`u32`) dont
//! l'interprétation dépend du **modèle de couleur** du mode cible, décrit par
//! le crate `sprite-hardware` :
//!
//! - mode indexé : index dans la *palette logique* du sprite ;
//! - mode direct : couleur RGBA empaquetée (`0xRRGGBBAA`, voir
//!   [`color::Rgba8::to_u32`]).
//!
//! La transparence n'est **jamais** supposée être l'index 0 : elle est décrite
//! par [`frame::Transparency`], fourni par le profil matériel.

pub mod animation;
pub mod color;
pub mod error;
pub mod frame;
pub mod geom;
pub mod history;
pub mod layers;
pub mod palette;
pub mod playback;
pub mod project;
pub mod raster;
pub mod scene;
pub mod sprite;
pub mod tools;

pub use animation::{Animation, LoopMode, PlayDirection};
pub use color::{HwColor, Rgba8};
pub use error::CoreError;
pub use frame::{Frame, Ink, Px, Transparency};
pub use geom::{Point, Rect, Size};
pub use history::{Edit, FrameDelta, History};
pub use layers::{Layer, LayerKind, LayerStack, V9938Combine};
pub use palette::Palette;
pub use project::{AnimRef, FrameRef, Project, Sheet, SpriteRef};
pub use raster::Raster;
pub use scene::{Placement, Scene};
pub use sprite::Sprite;
