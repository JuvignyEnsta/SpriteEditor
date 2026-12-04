//! Format de projet natif (niveau A).
//!
//! ## Spécification (version 2)
//!
//! Fichier JSON UTF-8, extension conseillée `.rsprite` :
//!
//! ```json
//! {
//!   "format": "retro-sprite-editor/projet",
//!   "version": 2,
//!   "generator": "sprite-formats 0.1.0",
//!   "project": { "name": …, "machine": …, "mode": …, "palettes": […], "sheets": […] }
//! }
//! ```
//!
//! Version 2 : chaque sprite porte un identifiant stable `id` et le projet
//! une liste `scenes` (voir `sprite_core::Scene`). Les fichiers de version 1
//! sont migrés au chargement ([`migrate`]).
//!
//! Les pixels sont encodés en base64 (voir `sprite_core::raster`). Le contenu
//! de `project` est la sérialisation serde de `sprite_core::Project`.
//!
//! ## Versionnement
//!
//! - version supérieure à [`CURRENT_VERSION`] → [`FormatError::FutureVersion`]
//!   (jamais d'interprétation hasardeuse) ;
//! - version inférieure → chaîne de migrations [`migrate`] appliquée sur le
//!   JSON brut avant désérialisation ;
//! - après chargement, les invariants du projet sont vérifiés.
//!
//! ## Sauvegarde atomique
//!
//! [`save_project`] écrit dans un fichier temporaire du même répertoire, le
//! synchronise sur disque puis le renomme : un fichier existant n'est jamais
//! laissé à moitié écrit.

use crate::error::FormatError;
use serde_json::Value;
use sprite_core::Project;
use sprite_i18n::tr;
use std::fs;
use std::io::Write;
use std::path::Path;

/// Identifiant du format.
pub const FORMAT_ID: &str = "retro-sprite-editor/projet";
/// Version courante du format.
pub const CURRENT_VERSION: u64 = 2;
/// Extension conseillée.
pub const EXTENSION: &str = "rsprite";

/// Sérialise un projet en JSON (indenté, déterministe).
///
/// # Erreurs
/// Erreur de sérialisation (ne doit pas arriver).
///
/// ```
/// use sprite_core::{Palette, Project, Size};
/// use sprite_formats::project_file::{from_json, to_json};
/// let p = Project::new("démo", "pc-modern", "rgba32", Palette::new("p", vec![]), Size::new(8, 8), 0).unwrap();
/// let json = to_json(&p).unwrap();
/// assert_eq!(from_json(&json).unwrap(), p);
/// ```
pub fn to_json(project: &Project) -> Result<String, FormatError> {
    let envelope = serde_json::json!({
        "format": FORMAT_ID,
        "version": CURRENT_VERSION,
        "generator": concat!("sprite-formats ", env!("CARGO_PKG_VERSION")),
        "project": project,
    });
    Ok(serde_json::to_string_pretty(&envelope)?)
}

/// Désérialise un projet depuis du JSON (avec migrations et vérifications).
///
/// # Erreurs
/// JSON invalide, format inconnu, version future, projet incohérent.
pub fn from_json(text: &str) -> Result<Project, FormatError> {
    let value: Value = serde_json::from_str(text)?;
    let Value::Object(mut obj) = value else {
        return Err(FormatError::NotAProject(tr!("objet JSON attendu")));
    };
    match obj.get("format").and_then(Value::as_str) {
        Some(FORMAT_ID) => {}
        Some(other) => return Err(FormatError::NotAProject(format!("format « {other} »"))),
        None => return Err(FormatError::NotAProject("champ « format » absent".into())),
    }
    let version = obj
        .get("version")
        .and_then(Value::as_u64)
        .ok_or_else(|| FormatError::NotAProject(tr!("champ « version » absent ou invalide")))?;
    if version > CURRENT_VERSION {
        return Err(FormatError::FutureVersion {
            found: version,
            supported: CURRENT_VERSION,
        });
    }
    let raw = obj
        .remove("project")
        .ok_or_else(|| FormatError::Corrupt("champ « project » absent".into()))?;
    let migrated = migrate(raw, version)?;
    let mut project: Project =
        serde_json::from_value(migrated).map_err(|e| FormatError::Corrupt(e.to_string()))?;
    // Fichiers édités à la main : identifiants manquants ou en double.
    project.assign_ids();
    project
        .check()
        .map_err(|e| FormatError::Corrupt(e.to_string()))?;
    Ok(project)
}

/// Fait passer le JSON `project` de la version `from` à
/// [`CURRENT_VERSION`]. Chaque nouvelle version du format ajoute ici une
/// étape `n → n+1` testée.
///
/// # Erreurs
/// Version inconnue (inférieure à 1).
pub fn migrate(mut project: Value, from: u64) -> Result<Value, FormatError> {
    if from == 0 {
        return Err(FormatError::Corrupt(tr!(
            "version de format 0 inconnue (première version : 1)"
        )));
    }
    let mut version = from;
    while version < CURRENT_VERSION {
        project = match version {
            1 => migrate_v1_to_v2(project)?,
            v => {
                return Err(FormatError::Corrupt(tr!(
                    "aucune migration depuis la version {v}"
                )));
            }
        };
        version += 1;
    }
    Ok(project)
}

/// Version 1 → 2 : chaque sprite reçoit un identifiant stable `id`
/// (numérotation 1, 2, 3… dans l'ordre planche → sprite) et le projet reçoit
/// une liste de scènes vide.
fn migrate_v1_to_v2(mut project: Value) -> Result<Value, FormatError> {
    let obj = project
        .as_object_mut()
        .ok_or_else(|| FormatError::Corrupt(tr!("projet v1 : objet attendu")))?;
    let mut next = 1u64;
    if let Some(sheets) = obj.get_mut("sheets").and_then(Value::as_array_mut) {
        for sheet in sheets {
            if let Some(sprites) = sheet.get_mut("sprites").and_then(Value::as_array_mut) {
                for sprite in sprites {
                    if let Some(s) = sprite.as_object_mut() {
                        s.insert("id".into(), Value::from(next));
                        next += 1;
                    }
                }
            }
        }
    }
    obj.entry("scenes")
        .or_insert_with(|| Value::Array(Vec::new()));
    Ok(project)
}

/// Enregistre un projet de façon atomique.
///
/// # Erreurs
/// Erreur d'écriture.
pub fn save_project(path: &Path, project: &Project) -> Result<(), FormatError> {
    let json = to_json(project)?;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("projet");
    let tmp = dir.join(format!(".{file_name}.tmp-{}", std::process::id()));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(json.as_bytes())?;
        f.sync_all()?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        // Nettoyage best effort : l'erreur de renommage est celle qui compte.
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

/// Charge un projet.
///
/// # Erreurs
/// Fichier illisible ou projet invalide.
pub fn load_project(path: &Path) -> Result<Project, FormatError> {
    from_json(&fs::read_to_string(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{HwColor, Ink, Palette, Point, Size, SpriteRef, Transparency};

    fn sample() -> Project {
        let mut p = Project::new(
            "essai",
            "zx-spectrum",
            "sw-attr8x8",
            Palette::new("p", (0..16).map(HwColor).collect()),
            Size::new(16, 8),
            0,
        )
        .unwrap();
        let fr = SpriteRef::new(0, 0).anim(0).frame(0);
        let f = p.frame_mut(fr).unwrap();
        f.paint(Point::new(3, 2), Ink::Color(10), Transparency::Mask);
        f.paint(Point::new(4, 2), Ink::Erase, Transparency::Mask);
        f.events.push("pas".into());
        p.sheets[0].sprites[0].animations[0]
            .duplicate_frame(0)
            .unwrap();
        p.sheets[0].sprites[0].own_colors.insert(1, HwColor(3));
        p
    }

    #[test]
    fn roundtrip_preserves_everything() {
        let p = sample();
        let back = from_json(&to_json(&p).unwrap()).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn version_1_file_is_migrated() {
        // Fichier au format 1 : pas d'identifiant de sprite ni de scènes.
        let mut v: Value = serde_json::from_str(&to_json(&sample()).unwrap()).unwrap();
        v["version"] = Value::from(1);
        let sprites = v["project"]["sheets"][0]["sprites"].as_array_mut().unwrap();
        let copy = sprites[0].clone();
        sprites.push(copy);
        for s in sprites.iter_mut() {
            s.as_object_mut().unwrap().remove("id");
        }
        let p = from_json(&v.to_string()).unwrap();
        let ids: Vec<u64> = p.sprites().map(|(_, s)| s.id).collect();
        assert_eq!(ids, vec![1, 2]);
        assert!(p.scenes.is_empty());
        // Réenregistré au format courant.
        assert!(to_json(&p).unwrap().contains("\"version\": 2"));
    }

    #[test]
    fn future_version_is_refused_explicitly() {
        let json = to_json(&sample())
            .unwrap()
            .replace("\"version\": 2", "\"version\": 7");
        match from_json(&json) {
            Err(FormatError::FutureVersion {
                found: 7,
                supported: 2,
            }) => {}
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn foreign_and_corrupt_files() {
        assert!(matches!(
            from_json("[1,2]"),
            Err(FormatError::NotAProject(_))
        ));
        assert!(matches!(
            from_json(r#"{"format":"autre","version":1}"#),
            Err(FormatError::NotAProject(_))
        ));
        assert!(matches!(from_json("{"), Err(FormatError::Json(_))));
        let mut json = to_json(&sample()).unwrap();
        json = json.replacen("\"width\": 16", "\"width\": 15", 1);
        assert!(matches!(from_json(&json), Err(FormatError::Corrupt(_))));
    }

    #[test]
    fn atomic_save_and_load() {
        let dir = std::env::temp_dir().join(format!("rsprite-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.rsprite");
        let p = sample();
        save_project(&path, &p).unwrap();
        save_project(&path, &p).unwrap(); // écrasement
        assert_eq!(load_project(&path).unwrap(), p);
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
