//! Format de projet natif (niveau A).
//!
//! ## Spécification (version 4)
//!
//! Fichier JSON UTF-8, extension conseillée `.rsprite` :
//!
//! ```json
//! {
//!   "format": "retro-sprite-editor/projet",
//!   "version": 4,
//!   "generator": "sprite-formats 0.2.3",
//!   "project": { "name": …, "machine": …, "mode": …, "palettes": […], "sheets": […] }
//! }
//! ```
//!
//! Version 2 : chaque sprite porte un identifiant stable `id` et le projet
//! une liste `scenes` (voir `sprite_core::Scene`). Les fichiers de version 1
//! sont migrés au chargement ([`migrate`]).
//!
//! Version 3 : chaque palette peut porter une **palette temporaire**
//! `scratch` (liste de 0 à 256 couleurs `{"r","g","b","a"}`, voir
//! `sprite_core::Palette::scratch`), omise quand elle est vide. Elle ne
//! sert qu'à l'édition : aucun export ne la lit. Les fichiers de version 2
//! reçoivent une palette temporaire vide.
//!
//! Version 4 : un sprite peut porter une **pile de couches** `layers`
//! (sprite composé, voir `sprite_core::LayerStack`), omise quand le sprite
//! est simple. Exemple : `"layers": {"layers": [{"kind": {"C64Hires":
//! {"slot": 1}}}, {"kind": "C64Multicolor"}]}` (de l'avant vers l'arrière).
//! La migration 3 → 4 est l'identité (aucun sprite d'un fichier de version
//! 3 n'a de couches) ; un logiciel antérieur refuse un fichier de version 4
//! au lieu d'en perdre les couches en silence. Les plans du TMS9918A
//! (`{"kind": {"TmsPlane": {"slot": 2}}}`, ADR-056) sont une variante
//! ajoutée sans changer de version : les fichiers de version 4 existants se
//! relisent à l'identique, et un logiciel qui ne connaît pas la variante
//! refuse le fichier (variante inconnue) au lieu de perdre les plans. Les
//! plans du V9938 (`{"kind": {"V9938Plane": {"slot": 1, "combine":
//! {"OrCode": 1}}}}`, `"combine": "Overlay"` ou `"OrFree"`, ADR-057) sont
//! ajoutés de la même façon, toujours en version 4, comme les tuiles des
//! sprites relatifs du Spectrum Next (`{"kind": {"NextAnchor": {"col": 0,
//! "row": 0, "palette_offset": 1, "unified": true}}}` et `{"kind":
//! {"NextRelative": {"col": 1, "row": 0, "palette_offset": 2}}}`, ADR-058),
//! et les tuiles des méta-sprites du CPC Plus et du RP6502 (`{"kind":
//! {"Tile": {"col": 1, "row": 0}}}`, ADR-060), que réemploient sans
//! changement les colonnes attachées de l'Amiga (`amiga-ocs/hw-composite`,
//! `{"Tile": {"col": 3, "row": 0}}`, ADR-061 ; `amiga-aga/hw-composite-16/32/64`,
//! ADR-063 : la largeur des colonnes vient du mode, rien n'est ajouté au
//! fichier).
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
pub const CURRENT_VERSION: u64 = 4;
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
            2 => migrate_v2_to_v3(project)?,
            3 => migrate_v3_to_v4(project)?,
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

/// Version 2 → 3 : chaque palette reçoit une palette temporaire vide
/// (`"scratch": []`). Une palette temporaire déjà présente (fichier édité à
/// la main) est conservée.
fn migrate_v2_to_v3(mut project: Value) -> Result<Value, FormatError> {
    let obj = project
        .as_object_mut()
        .ok_or_else(|| FormatError::Corrupt(tr!("projet v2 : objet attendu")))?;
    if let Some(palettes) = obj.get_mut("palettes").and_then(Value::as_array_mut) {
        for palette in palettes {
            if let Some(p) = palette.as_object_mut() {
                p.entry("scratch")
                    .or_insert_with(|| Value::Array(Vec::new()));
            }
        }
    }
    Ok(project)
}

/// Version 3 → 4 : **identité**. La version 4 ajoute le champ facultatif
/// `layers` des sprites composés ; un fichier de version 3 n'en a pas, et
/// un champ absent se lit `None`. L'étape vérifie seulement que le projet
/// est un objet JSON.
fn migrate_v3_to_v4(project: Value) -> Result<Value, FormatError> {
    if !project.is_object() {
        return Err(FormatError::Corrupt(tr!("projet v3 : objet attendu")));
    }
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
    use sprite_core::{HwColor, Ink, Palette, Point, Rgba8, Size, SpriteRef, Transparency};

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
        p.palettes[0].scratch = vec![Rgba8::rgb(1, 2, 3), Rgba8::new(255, 128, 0, 64)];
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
        assert!(to_json(&p).unwrap().contains("\"version\": 4"));
    }

    #[test]
    fn roundtrip_keeps_the_scratch_palette() {
        let p = sample();
        let json = to_json(&p).unwrap();
        assert!(json.contains("\"scratch\""));
        let back = from_json(&json).unwrap();
        assert_eq!(back.palettes[0].scratch, p.palettes[0].scratch);
        // Palette temporaire vide : champ omis, relu vide.
        let mut q = sample();
        q.palettes[0].scratch.clear();
        let json = to_json(&q).unwrap();
        assert!(!json.contains("scratch"));
        assert_eq!(from_json(&json).unwrap(), q);
    }

    #[test]
    fn version_2_file_gets_an_empty_scratch_palette() {
        let mut v: Value = serde_json::from_str(&to_json(&sample()).unwrap()).unwrap();
        v["version"] = Value::from(2);
        v["project"]["palettes"][0]
            .as_object_mut()
            .unwrap()
            .remove("scratch");
        let p = from_json(&v.to_string()).unwrap();
        assert!(p.palettes[0].scratch.is_empty());
        let mut expected = sample();
        expected.palettes[0].scratch.clear();
        assert_eq!(p, expected);
        // L'étape de migration ajoute explicitement le champ.
        let migrated = migrate(v["project"].clone(), 2).unwrap();
        assert_eq!(migrated["palettes"][0]["scratch"], Value::Array(Vec::new()));
        assert!(to_json(&p).unwrap().contains("\"version\": 4"));
    }

    /// Fichier de format 2 **figé** (écrit par `sprite-cli new` avant la
    /// version 3, version remise à 2) : il ne dépend pas de la sérialisation
    /// courante.
    const FROZEN_V2: &str = r#"{
  "format": "retro-sprite-editor/projet",
  "generator": "sprite-formats 0.1.0",
  "project": {
    "machine": "pc-modern",
    "mode": "rgb565",
    "name": "v2",
    "palettes": [ { "entries": [], "name": "Palette 1" } ],
    "sheets": [ { "name": "Planche 1", "sprites": [ {
      "animations": [ { "direction": "Forward", "fps": 8.0,
        "frames": [ { "pixels": { "data": "//8=", "encoding": "u8", "height": 1, "width": 2 } } ],
        "loop_mode": "Loop", "name": "défaut" } ],
      "id": 1, "name": "sprite1", "origin": { "x": 0, "y": 0 }, "palette": 0,
      "size": { "height": 1, "width": 2 } } ] } ]
  },
  "version": 2
}"#;

    #[test]
    fn frozen_version_2_fixture_is_migrated() {
        let p = from_json(FROZEN_V2).unwrap();
        assert_eq!(p.palettes.len(), 1);
        assert!(p.palettes[0].scratch.is_empty());
        assert_eq!(p.sheets[0].sprites[0].size, Size::new(2, 1));
        let back = from_json(&to_json(&p).unwrap()).unwrap();
        assert_eq!(back, p);
    }

    /// Fichier de version 3 **figé**, écrit par `sprite-cli new --machine c64
    /// --mode hw-multicolor --name v3` avant le passage en version 4
    /// (commit f527680 ; mise en forme compactée, valeurs inchangées).
    const FROZEN_V3: &str = r#"{
  "format": "retro-sprite-editor/projet",
  "generator": "sprite-formats 0.1.0",
  "project": {
    "machine": "c64",
    "mode": "hw-multicolor",
    "name": "v3",
    "palettes": [ { "entries": [ 0, 11, 1, 12 ], "name": "Palette 1" } ],
    "sheets": [ { "name": "Planche 1", "sprites": [ {
      "animations": [ { "direction": "Forward", "fps": 8.0,
        "frames": [ { "pixels": { "data": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", "encoding": "u8", "height": 21, "width": 12 } } ],
        "loop_mode": "Loop", "name": "défaut" } ],
      "id": 1, "name": "sprite1", "origin": { "x": 0, "y": 0 }, "palette": 0,
      "size": { "height": 21, "width": 12 } } ] } ]
  },
  "version": 3
}"#;

    #[test]
    fn frozen_version_3_fixture_is_migrated() {
        let p = from_json(FROZEN_V3).unwrap();
        assert_eq!(p.mode, "hw-multicolor");
        assert!(p.sheets[0].sprites[0].layers.is_none());
        assert_eq!(p.sheets[0].sprites[0].size, Size::new(12, 21));
        let json = to_json(&p).unwrap();
        assert!(json.contains("\"version\": 4"));
        assert!(
            !json.contains("layers"),
            "sprite simple : pas de champ layers"
        );
        assert_eq!(from_json(&json).unwrap(), p);
    }

    /// Projet avec un sprite composé (couches) pour les tests du format 4.
    fn composite_sample() -> Project {
        use sprite_core::{LayerKind, LayerStack};
        let mut p = sample();
        let mut stack = LayerStack::new([
            LayerKind::C64Hires { slot: 1 },
            LayerKind::C64Multicolor,
            LayerKind::C64Hires { slot: 2 },
        ]);
        stack.layers[0].name = "contour".into();
        p.sheets[0].sprites[0].layers = Some(stack);
        p
    }

    #[test]
    fn roundtrip_keeps_the_layers_of_a_composite_sprite() {
        let p = composite_sample();
        let json = to_json(&p).unwrap();
        assert!(json.contains("\"version\": 4"));
        assert!(json.contains("\"layers\""));
        assert!(json.contains("C64Multicolor"));
        assert_eq!(from_json(&json).unwrap(), p);
        // Sprite simple : champ omis.
        assert!(!to_json(&sample()).unwrap().contains("\"layers\""));
    }

    #[test]
    fn version_3_file_is_migrated_identically() {
        let mut v: Value = serde_json::from_str(&to_json(&sample()).unwrap()).unwrap();
        v["version"] = Value::from(3);
        let raw = v["project"].clone();
        assert_eq!(migrate(raw.clone(), 3).unwrap(), raw);
        let p = from_json(&v.to_string()).unwrap();
        assert_eq!(p, sample());
        assert!(p.sprites().all(|(_, s)| s.layers.is_none()));
        assert!(to_json(&p).unwrap().contains("\"version\": 4"));
    }

    #[test]
    fn version_1_file_goes_through_every_step_up_to_4() {
        let mut v: Value = serde_json::from_str(&to_json(&sample()).unwrap()).unwrap();
        v["version"] = Value::from(1);
        let project = v["project"].as_object_mut().unwrap();
        project.remove("scenes");
        for s in project["sheets"][0]["sprites"].as_array_mut().unwrap() {
            s.as_object_mut().unwrap().remove("id");
        }
        project["palettes"][0]
            .as_object_mut()
            .unwrap()
            .remove("scratch");
        let p = from_json(&v.to_string()).unwrap();
        let mut expected = sample();
        expected.palettes[0].scratch.clear();
        assert_eq!(p, expected);
        assert!(to_json(&p).unwrap().contains("\"version\": 4"));
    }

    /// Plans TMS9918A (ADR-056) : nouvelle variante de `LayerKind`, ajoutée
    /// sans changer de version (un fichier de version 4 du C64 se relit à
    /// l'identique ; un logiciel qui ne connaît pas la variante refuse le
    /// fichier au lieu de perdre les plans).
    #[test]
    fn version_4_keeps_tms_planes() {
        use sprite_core::{LayerKind, LayerStack};
        let mut p = sample();
        p.machine = "msx1".into();
        p.mode = "hw-composite".into();
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([
            LayerKind::TmsPlane { slot: 2 },
            LayerKind::TmsPlane { slot: 1 },
        ]));
        let json = to_json(&p).unwrap();
        assert!(json.contains("\"version\": 4"));
        assert!(json.contains("\"TmsPlane\""), "{json}");
        assert_eq!(from_json(&json).unwrap(), p);
        // Variante inconnue (logiciel plus récent) : fichier refusé.
        let bad = json.replace("TmsPlane", "PlanInconnu");
        assert!(from_json(&bad).is_err());
    }

    /// Plans du V9938 (ADR-057) : variante ajoutée sans changer de version,
    /// avec sa technique (superposition, OU à code fixe, OU à codes libres).
    #[test]
    fn version_4_keeps_v9938_planes() {
        use sprite_core::{LayerKind, LayerStack, V9938Combine};
        let mut p = sample();
        p.machine = "msx2".into();
        p.mode = "hw-composite".into();
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([
            LayerKind::V9938Plane {
                slot: 1,
                combine: V9938Combine::OrCode(1),
            },
            LayerKind::V9938Plane {
                slot: 2,
                combine: V9938Combine::OrCode(6),
            },
        ]));
        let json = to_json(&p).unwrap();
        assert!(json.contains("\"version\": 4"));
        assert!(json.contains("\"V9938Plane\""), "{json}");
        assert_eq!(from_json(&json).unwrap(), p);
        let bad = json.replace("V9938Plane", "PlanInconnu");
        assert!(from_json(&bad).is_err());
        for combine in [V9938Combine::Overlay, V9938Combine::OrFree] {
            p.sheets[0].sprites[0].layers = Some(LayerStack::new([LayerKind::V9938Plane {
                slot: 3,
                combine,
            }]));
            assert_eq!(from_json(&to_json(&p).unwrap()).unwrap(), p);
        }
    }

    /// Tuiles du Spectrum Next (ADR-058) : variantes ajoutées sans changer
    /// de version, avec leur case, leur offset de palette et le type du
    /// groupe.
    #[test]
    fn version_4_keeps_next_tiles() {
        use sprite_core::{LayerKind, LayerStack};
        let mut p = sample();
        p.machine = "spectrum-next".into();
        p.mode = "hw-composite-4bit".into();
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([
            LayerKind::NextAnchor {
                col: 1,
                row: 0,
                palette_offset: 1,
                unified: true,
            },
            LayerKind::NextRelative {
                col: 0,
                row: 0,
                palette_offset: 15,
            },
        ]));
        let json = to_json(&p).unwrap();
        assert!(json.contains("\"version\": 4"));
        assert!(json.contains("\"NextAnchor\""), "{json}");
        assert!(json.contains("\"palette_offset\": 15"), "{json}");
        assert_eq!(from_json(&json).unwrap(), p);
        let bad = json.replace("NextRelative", "TuileInconnue");
        assert!(from_json(&bad).is_err());
    }

    /// Tuiles des méta-sprites (ADR-060) : variante ajoutée sans changer de
    /// version ; un fichier de version 4 antérieur se relit à l'identique.
    #[test]
    fn version_4_keeps_meta_sprite_tiles() {
        use sprite_core::{LayerKind, LayerStack};
        let mut p = sample();
        p.machine = "cpc-plus".into();
        p.mode = "hw-composite-x2".into();
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([
            LayerKind::Tile { col: 1, row: 0 },
            LayerKind::Tile { col: 0, row: 1 },
        ]));
        let json = to_json(&p).unwrap();
        assert!(json.contains("\"version\": 4"));
        assert!(json.contains("\"Tile\""), "{json}");
        assert_eq!(from_json(&json).unwrap(), p);
        let bad = json.replace("\"Tile\"", "\"TuileInconnue\"");
        assert!(from_json(&bad).is_err());
    }

    /// Colonnes attachées de l'Amiga (ADR-061, AGA : ADR-063) : mêmes
    /// tuiles, version 4 inchangée, relecture à l'identique.
    #[test]
    fn version_4_keeps_amiga_attached_columns() {
        use sprite_core::{LayerKind, LayerStack};
        let mut p = sample();
        p.machine = "amiga-ocs".into();
        p.mode = "hw-composite".into();
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([
            LayerKind::Tile { col: 3, row: 0 },
            LayerKind::Tile { col: 0, row: 0 },
        ]));
        let json = to_json(&p).unwrap();
        assert!(json.contains("\"version\": 4"));
        assert_eq!(from_json(&json).unwrap(), p);
        // Colonnes AGA de 64 pixels (ADR-063) : même forme, version 4.
        p.machine = "amiga-aga".into();
        p.mode = "hw-composite-64".into();
        let json = to_json(&p).unwrap();
        assert!(json.contains("\"version\": 4"));
        assert_eq!(from_json(&json).unwrap(), p);
    }

    #[test]
    fn invalid_layer_stack_is_corrupt() {
        let mut v: Value = serde_json::from_str(&to_json(&composite_sample()).unwrap()).unwrap();
        v["project"]["sheets"][0]["sprites"][0]["layers"]["layers"] = Value::Array(Vec::new());
        assert!(matches!(
            from_json(&v.to_string()),
            Err(FormatError::Corrupt(_))
        ));
        // Une version 3 qui contiendrait des couches (fichier édité à la
        // main) est lue telle quelle : la migration est l'identité.
        let mut w: Value = serde_json::from_str(&to_json(&composite_sample()).unwrap()).unwrap();
        w["version"] = Value::from(3);
        assert_eq!(from_json(&w.to_string()).unwrap(), composite_sample());
    }

    #[test]
    fn scratch_palette_over_256_colors_is_corrupt() {
        let mut v: Value = serde_json::from_str(&to_json(&sample()).unwrap()).unwrap();
        let c = serde_json::json!({"r": 0, "g": 0, "b": 0, "a": 255});
        v["project"]["palettes"][0]["scratch"] = Value::Array(vec![c; 257]);
        assert!(matches!(
            from_json(&v.to_string()),
            Err(FormatError::Corrupt(_))
        ));
    }

    #[test]
    fn future_version_is_refused_explicitly() {
        let json = to_json(&sample())
            .unwrap()
            .replace("\"version\": 4", "\"version\": 7");
        match from_json(&json) {
            Err(FormatError::FutureVersion {
                found: 7,
                supported: 4,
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
