//! Erreurs de stockage, d'import et d'export.
//!
//! Les messages peuvent remonter jusqu'à l'utilisateur : ils sont rédigés
//! en français (langue source) et traduits dans la langue courante par
//! `sprite_i18n::tr!` dans l'implémentation de `Display`. Le détail porté
//! par les variantes (`String`) est déjà rédigé dans la langue courante au
//! moment où l'erreur est créée.

use sprite_i18n::tr;
use std::fmt;

/// Erreur d'un format.
#[derive(Debug)]
pub enum FormatError {
    /// Erreur d'entrée/sortie (fichier absent, droits…).
    Io(std::io::Error),
    /// JSON illisible.
    Json(serde_json::Error),
    /// Le fichier n'est pas un projet de l'éditeur.
    NotAProject(String),
    /// Version de format plus récente que celle comprise par ce logiciel.
    FutureVersion {
        /// Version trouvée.
        found: u64,
        /// Version maximale gérée.
        supported: u64,
    },
    /// Données incohérentes.
    Corrupt(String),
    /// PNG illisible ou non encodable.
    Png(String),
    /// Le projet ne respecte pas les contraintes de la cible.
    NotCompliant {
        /// Nombre d'erreurs.
        count: usize,
        /// Première erreur.
        first: String,
    },
    /// Exporteur inexistant ou incompatible avec le mode.
    Unsupported(String),
    /// Erreur du noyau.
    Core(sprite_core::CoreError),
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&match self {
            FormatError::Io(e) => tr!("erreur de fichier : {e}"),
            FormatError::Json(e) => tr!("fichier projet illisible (JSON invalide) : {e}"),
            FormatError::NotAProject(why) => {
                tr!("ce fichier n'est pas un projet de l'éditeur de sprites ({why})")
            }
            FormatError::FutureVersion { found, supported } => tr!(
                "projet enregistré au format {found}, plus récent que le format {supported} géré par cette version : mettez le logiciel à jour"
            ),
            FormatError::Corrupt(why) => tr!("projet corrompu : {why}"),
            FormatError::Png(why) => tr!("PNG : {why}"),
            FormatError::NotCompliant { count, first } => tr!(
                "export refusé : {count} erreur(s) de conformité, la première : {first}"
            ),
            FormatError::Unsupported(why) => tr!("export non pris en charge : {why}"),
            // Transparent : le message du noyau, déjà traduit.
            FormatError::Core(e) => return fmt::Display::fmt(e, f),
        })
    }
}

impl std::error::Error for FormatError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FormatError::Io(e) => Some(e),
            FormatError::Json(e) => Some(e),
            // `#[error(transparent)]` déléguait aussi la source.
            FormatError::Core(e) => e.source(),
            _ => None,
        }
    }
}

impl From<std::io::Error> for FormatError {
    fn from(e: std::io::Error) -> Self {
        FormatError::Io(e)
    }
}

impl From<serde_json::Error> for FormatError {
    fn from(e: serde_json::Error) -> Self {
        FormatError::Json(e)
    }
}

impl From<sprite_core::CoreError> for FormatError {
    fn from(e: sprite_core::CoreError) -> Self {
        FormatError::Core(e)
    }
}
