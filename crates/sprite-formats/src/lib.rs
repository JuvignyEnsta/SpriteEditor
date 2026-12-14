//! # sprite-formats — stockage, imports et exports
//!
//! Trois niveaux strictement séparés (cf. cahier) :
//!
//! - **A. Projet éditable** ([`project_file`]) : format natif JSON versionné,
//!   sauvegarde atomique, migrations, refus explicite des versions futures ;
//! - **B. Échanges génériques** ([`png_io`], [`atlas`], [`import`]) : PNG,
//!   atlas de planche + métadonnées TXT/JSON, import PNG quantifié ;
//! - **C. Exports machine** ([`export`], [`native`]) : encodages mémoire
//!   natifs, uniquement pour les modes vérifiés, refusés si le projet n'est
//!   pas conforme.

pub mod asm;
mod asm_comments;
pub mod atlas;
pub mod basic;
pub mod codegen;
pub mod error;
pub mod export;
pub mod forth;
pub mod import;
pub mod matrix;
pub mod native;
pub mod png_io;
pub mod project_file;
pub mod tms7000;

pub use error::FormatError;
pub use export::{
    ExportScope, ExportStatus, Exporter, OutputFile, exporters, find_exporter, run_export,
};
pub use project_file::{load_project, save_project};
