//! Éditeur de sprites rétro — application desktop.
//!
//! L'interface (egui/eframe) ne contient **aucune** règle matérielle ni
//! encodage : elle délègue au noyau (`sprite-core`), aux profils
//! (`sprite-hardware`), au rendu (`sprite-render`) et aux formats
//! (`sprite-formats`).
//!
//! Lancement : `cargo run --release -p sprite-app [fichier.rsprite]`.

mod app;
mod canvas;
mod dialogs;
mod document;
mod icons;
mod panels;
mod tools;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let path = std::env::args().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("Éditeur de sprites rétro"),
        ..Default::default()
    };
    eframe::run_native(
        "Éditeur de sprites rétro",
        options,
        Box::new(move |cc| Ok(Box::new(app::EditorApp::new(cc, path)))),
    )
}
