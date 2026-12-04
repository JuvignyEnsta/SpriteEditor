//! Éditeur de sprites rétro — application desktop.
//!
//! L'interface (egui/eframe) ne contient **aucune** règle matérielle ni
//! encodage : elle délègue au noyau (`sprite-core`), aux profils
//! (`sprite-hardware`), au rendu (`sprite-render`) et aux formats
//! (`sprite-formats`).
//!
//! Lancement : `cargo run --release -p sprite-app [fichier.rsprite]`.
//!
//! Sous Windows, la version optimisée est une application graphique
//! (sous-système « windows ») : aucune fenêtre de console ne s'ouvre
//! derrière l'éditeur. La version de mise au point garde la console.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod canvas;
mod color_wheel;
mod dialogs;
mod document;
mod icons;
mod layers_ui;
mod palette_ui;
mod panels;
mod scene_view;
mod tools;

use eframe::egui;

fn main() -> eframe::Result<()> {
    // Langue : celle de la configuration partagée avec sprite-cli
    // (anglais par défaut).
    sprite_i18n::set_lang(sprite_i18n::config::Config::load().language);
    // Arguments : [fichier.rsprite] [--scenes] (ouvre la fenêtre des scènes).
    let args: Vec<String> = std::env::args().skip(1).collect();
    let open_scenes = args.iter().any(|a| a == "--scenes");
    let path = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title(sprite_i18n::t("Éditeur de sprites rétro")),
        ..Default::default()
    };
    eframe::run_native(
        "Éditeur de sprites rétro",
        options,
        Box::new(move |cc| {
            let mut app = app::EditorApp::new(cc, path);
            app.scenes.open = open_scenes;
            Ok(Box::new(app))
        }),
    )
}
