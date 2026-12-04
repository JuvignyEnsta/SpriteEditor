//! Atlas de planche PNG + métadonnées TXT/JSON (niveau B, **générique**).
//!
//! ## Disposition (stable)
//!
//! - une **ligne par animation**, dans l'ordre planche → sprite →
//!   animation ; les frames d'une animation sont rangées de gauche à droite
//!   dans l'ordre de lecture ;
//! - marge `margin` autour de l'atlas, espacement `spacing` entre cellules
//!   et entre lignes ;
//! - hauteur d'une ligne = hauteur du sprite ; largeur de l'atlas = ligne la
//!   plus large ;
//! - coordonnées en **pixels logiques** du mode (aucun ratio de pixel
//!   appliqué), origine en haut à gauche de l'image PNG ;
//! - pixels transparents : alpha 0 dans le PNG.
//!
//! La disposition ne dépend que de l'ordre et des tailles : deux exports du
//! même projet produisent des coordonnées identiques.
//!
//! ## Fichier TXT
//!
//! En-têtes commentés par `#`, puis une ligne par frame, champs séparés par
//! des tabulations :
//! `sprite animation frame x_min y_min largeur hauteur origine_x origine_y fps boucle sens duree_ms evenements`.

use crate::error::FormatError;
use serde::Serialize;
use sprite_core::{LoopMode, PlayDirection, Project, Rgba8, Size, SpriteRef};
use sprite_hardware::{ColorContext, ModeProfile};
use sprite_i18n::{t, tr};
use sprite_render::{Image, render_frame};

/// Paramètres de disposition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasOptions {
    /// Marge extérieure en pixels.
    pub margin: u32,
    /// Espacement entre cellules.
    pub spacing: u32,
    /// Restreindre à une planche (`None` = toutes).
    pub sheet: Option<usize>,
}

impl Default for AtlasOptions {
    fn default() -> Self {
        Self {
            margin: 0,
            spacing: 1,
            sheet: None,
        }
    }
}

/// Position d'une frame dans l'atlas.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AtlasEntry {
    /// Index de planche.
    pub sheet: usize,
    /// Nom du sprite.
    pub sprite: String,
    /// Nom de l'animation.
    pub animation: String,
    /// Numéro de frame (à partir de 0).
    pub frame: usize,
    /// Abscisse minimale (coin supérieur gauche).
    pub x_min: u32,
    /// Ordonnée minimale.
    pub y_min: u32,
    /// Largeur.
    pub width: u32,
    /// Hauteur.
    pub height: u32,
    /// Point d'ancrage relatif à `(x_min, y_min)`.
    pub origin: (i32, i32),
    /// Index de palette logique.
    pub palette: usize,
    /// Cadence de l'animation.
    pub fps: f32,
    /// Mode de répétition.
    pub loop_mode: &'static str,
    /// Sens de lecture.
    pub direction: &'static str,
    /// Durée spécifique de la frame (ms).
    pub duration_ms: Option<u32>,
    /// La frame a un masque.
    pub masked: bool,
    /// Événements.
    pub events: Vec<String>,
    #[serde(skip)]
    sprite_ref: SpriteRef,
    #[serde(skip)]
    anim: usize,
}

/// Disposition complète.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AtlasLayout {
    /// Taille de l'image.
    pub size: (u32, u32),
    /// Marge.
    pub margin: u32,
    /// Espacement.
    pub spacing: u32,
    /// Entrées dans l'ordre de disposition.
    pub entries: Vec<AtlasEntry>,
}

fn loop_label(l: LoopMode) -> &'static str {
    match l {
        LoopMode::Loop => "boucle",
        LoopMode::PingPong => "ping-pong",
        LoopMode::Once => "une-fois",
    }
}

fn dir_label(d: PlayDirection) -> &'static str {
    match d {
        PlayDirection::Forward => "avant",
        PlayDirection::Reverse => "arriere",
    }
}

/// Calcule la disposition.
pub fn layout(project: &Project, opts: &AtlasOptions) -> AtlasLayout {
    let mut entries = Vec::new();
    let mut y = opts.margin;
    let mut max_w = 0;
    for (sref, sprite) in project.sprites() {
        if opts.sheet.is_some_and(|s| s != sref.sheet) {
            continue;
        }
        for (ai, anim) in sprite.animations.iter().enumerate() {
            let mut x = opts.margin;
            for (fi, f) in anim.frames.iter().enumerate() {
                entries.push(AtlasEntry {
                    sheet: sref.sheet,
                    sprite: sprite.name.clone(),
                    animation: anim.name.clone(),
                    frame: fi,
                    x_min: x,
                    y_min: y,
                    width: sprite.size.width,
                    height: sprite.size.height,
                    origin: (sprite.origin.x, sprite.origin.y),
                    palette: sprite.palette,
                    fps: anim.fps,
                    loop_mode: loop_label(anim.loop_mode),
                    direction: dir_label(anim.direction),
                    duration_ms: f.duration_ms,
                    masked: f.mask.is_some(),
                    events: f.events.clone(),
                    sprite_ref: sref,
                    anim: ai,
                });
                x += sprite.size.width + opts.spacing;
            }
            max_w = max_w.max(x - opts.spacing);
            y += sprite.size.height + opts.spacing;
        }
    }
    let height = if entries.is_empty() {
        1
    } else {
        y - opts.spacing + opts.margin
    };
    AtlasLayout {
        size: ((max_w + opts.margin).max(1), height.max(1)),
        margin: opts.margin,
        spacing: opts.spacing,
        entries,
    }
}

/// Rend l'image de l'atlas.
///
/// # Erreurs
/// Référence invalide (projet incohérent).
pub fn render_atlas(
    project: &Project,
    mode: &'static ModeProfile,
    l: &AtlasLayout,
) -> Result<Image, FormatError> {
    let mut img = Image::new(Size::new(l.size.0, l.size.1), Rgba8::TRANSPARENT);
    for e in &l.entries {
        let sprite = project.sprite(e.sprite_ref)?;
        let ctx = ColorContext::for_sprite(mode, project, sprite);
        let frame = project.frame(e.sprite_ref.anim(e.anim).frame(e.frame))?;
        let tile = render_frame(frame, &ctx, mode.transparency);
        img.draw(&tile, e.x_min as i32, e.y_min as i32, 1.0);
    }
    Ok(img)
}

fn field(s: &str) -> String {
    if s.is_empty() || s.chars().any(|c| c.is_whitespace() || c == '"') {
        format!("\"{}\"", s.replace('"', "'"))
    } else {
        s.to_owned()
    }
}

/// Métadonnées TXT lisibles.
pub fn to_txt(project: &Project, l: &AtlasLayout, image_name: &str) -> String {
    let mut s = String::new();
    s.push_str(&tr!("# Planche de sprites : {}\n", project.name));
    s.push_str(&tr!(
        "# Machine/mode : {}/{}\n",
        project.machine,
        project.mode
    ));
    s.push_str(t(
        "# Export générique (PNG) : pas un format natif de la machine.\n",
    ));
    s.push_str(t(
        "# Coordonnées en pixels logiques, origine en haut à gauche de l'image.\n",
    ));
    s.push_str(&tr!(
        "# image: {image_name}  taille: {}x{}  marge: {}  espacement: {}\n",
        l.size.0,
        l.size.1,
        l.margin,
        l.spacing
    ));
    s.push_str("# sprite\tanimation\tframe\tx_min\ty_min\tlargeur\thauteur\torigine_x\torigine_y\tfps\tboucle\tsens\tduree_ms\tevenements\n");
    for e in &l.entries {
        s.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            field(&e.sprite),
            field(&e.animation),
            e.frame,
            e.x_min,
            e.y_min,
            e.width,
            e.height,
            e.origin.0,
            e.origin.1,
            e.fps,
            e.loop_mode,
            e.direction,
            e.duration_ms.map_or_else(|| "-".into(), |d| d.to_string()),
            if e.events.is_empty() {
                "-".into()
            } else {
                field(&e.events.join(","))
            }
        ));
    }
    s
}

/// Métadonnées JSON structurées.
///
/// # Erreurs
/// Erreur de sérialisation.
pub fn to_json(
    project: &Project,
    l: &AtlasLayout,
    image_name: &str,
) -> Result<String, FormatError> {
    let v = serde_json::json!({
        "format": "retro-sprite-editor/atlas",
        "version": 1,
        "generic": true,
        "project": project.name,
        "machine": project.machine,
        "mode": project.mode,
        "image": image_name,
        "coordinates": t("pixels logiques, origine en haut à gauche"),
        "layout": l,
    });
    Ok(serde_json::to_string_pretty(&v)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Palette, Sprite};

    #[test]
    fn layout_is_stable_and_coordinates_are_minimal_corners() {
        let mut p = Project::new(
            "t",
            "pc-modern",
            "rgba32",
            Palette::new("p", vec![]),
            Size::new(8, 4),
            0,
        )
        .unwrap();
        p.sheets[0].sprites[0].animations[0]
            .duplicate_frame(0)
            .unwrap();
        p.sheets[0]
            .sprites
            .push(Sprite::new("b", Size::new(3, 5), 0).unwrap());
        let opts = AtlasOptions {
            margin: 2,
            spacing: 1,
            sheet: None,
        };
        let l = layout(&p, &opts);
        assert_eq!(l.entries.len(), 3);
        assert_eq!((l.entries[0].x_min, l.entries[0].y_min), (2, 2));
        assert_eq!((l.entries[1].x_min, l.entries[1].y_min), (11, 2));
        assert_eq!((l.entries[2].x_min, l.entries[2].y_min), (2, 7));
        assert_eq!(l.size, (21, 14));
        assert_eq!(layout(&p, &opts), l);
        let txt = to_txt(&p, &l, "a.png");
        assert!(txt.contains("sprite1\tdéfaut\t1\t11\t2\t8\t4"));
        assert!(to_json(&p, &l, "a.png").unwrap().contains("\"x_min\": 11"));
    }
}
