//! Erreurs de stockage, d'import et d'export.

use thiserror::Error;

/// Erreur d'un format.
#[derive(Debug, Error)]
pub enum FormatError {
    /// Erreur d'entrée/sortie (fichier absent, droits…).
    #[error("erreur de fichier : {0}")]
    Io(#[from] std::io::Error),
    /// JSON illisible.
    #[error("fichier projet illisible (JSON invalide) : {0}")]
    Json(#[from] serde_json::Error),
    /// Le fichier n'est pas un projet de l'éditeur.
    #[error("ce fichier n'est pas un projet de l'éditeur de sprites ({0})")]
    NotAProject(String),
    /// Version de format plus récente que celle comprise par ce logiciel.
    #[error(
        "projet enregistré au format {found}, plus récent que le format {supported} géré par cette version : mettez le logiciel à jour"
    )]
    FutureVersion {
        /// Version trouvée.
        found: u64,
        /// Version maximale gérée.
        supported: u64,
    },
    /// Données incohérentes.
    #[error("projet corrompu : {0}")]
    Corrupt(String),
    /// PNG illisible ou non encodable.
    #[error("PNG : {0}")]
    Png(String),
    /// Le projet ne respecte pas les contraintes de la cible.
    #[error("export refusé : {count} erreur(s) de conformité, la première : {first}")]
    NotCompliant {
        /// Nombre d'erreurs.
        count: usize,
        /// Première erreur.
        first: String,
    },
    /// Exporteur inexistant ou incompatible avec le mode.
    #[error("export non pris en charge : {0}")]
    Unsupported(String),
    /// Erreur du noyau.
    #[error(transparent)]
    Core(#[from] sprite_core::CoreError),
}
