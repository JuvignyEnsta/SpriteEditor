//! `sprite-cli layers` sur une **grille × couches** du C64 (ADR-073) :
//! liste des sprites matériels (un par tuile occupée, avec couche, tuile et
//! décalage), budget de 8 sprites dépassé signalé, export `c64-raw` d'un bloc
//! par tuile occupée.
//!
//! Le binaire est lancé avec `--lang fr` et un `XDG_CONFIG_HOME` propre au
//! test (la configuration de l'utilisateur n'est jamais lue).

// Fonctions d'aide des tests : un échec d'E/S doit faire échouer le test.
#![allow(clippy::unwrap_used)]

use sprite_core::{LayerKind, LayerStack, Point, Project, Size};
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sprite-cli-layers-c64-grid")
        .join(name);
    // Absence tolérée : premier lancement du test.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sprite-cli"))
        .arg("--lang")
        .arg("fr")
        .args(args)
        .current_dir(dir)
        .env("XDG_CONFIG_HOME", dir)
        .env("APPDATA", dir)
        .env_remove("SPRITE_EDITOR_LANG")
        .output()
        .unwrap()
}

/// Projet 72×63 : contour haute résolution devant (tuile (1, 0)), corps
/// multicolore sur les tuiles `cells`.
fn project(cells: &[(i32, i32)]) -> Project {
    let (_, m) = find_mode("c64", "hw-composite").unwrap();
    let size = Size::new(72, 63);
    let mut p = Project::new("grille", "c64", "hw-composite", default_palette(m), size, 0).unwrap();
    let s = &mut p.sheets[0].sprites[0];
    s.layers = Some(LayerStack::new([
        LayerKind::C64Hires { slot: 1 },
        LayerKind::C64Multicolor,
    ]));
    let f = &mut s.animations[0].frames[0];
    f.pixels.set(Point::new(30, 2), 4);
    for &(c, r) in cells {
        f.pixels.set(Point::new(24 * c, 21 * r), 2);
        f.pixels.set(Point::new(24 * c + 1, 21 * r), 2);
    }
    p
}

#[test]
fn c64_grid_lists_hardware_sprites_budget_and_export() {
    let dir = work("grille");
    sprite_formats::save_project(&dir.join("a.rsprite"), &project(&[(0, 0), (2, 2)])).unwrap();
    let o = run(&dir, &["layers", "a.rsprite", "--sprite", "0:0"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(o.status.success(), "{o:?}");
    for want in [
        "grille de 3×3 tuiles de 24×21 : 3 sprite(s) matériel(s) sur 8",
        "sprite n+0 : couche 0 « Haute résolution 1 », tuile (1, 0) → X + 24, Y + 0",
        "sprite n+1 : couche 1 « Multicolore », tuile (0, 0) → X + 0, Y + 0",
        "sprite n+2 : couche 1 « Multicolore », tuile (2, 2) → X + 48, Y + 42",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    assert!(!out.contains("erreur"), "{out}");
    let o = run(
        &dir,
        &["export", "a.rsprite", "--format", "c64-raw", "--out", "out"],
    );
    assert!(o.status.success(), "{o:?}");
    let spr = std::fs::read(dir.join("out/grille.spr")).unwrap();
    assert_eq!(spr.len(), 3 * 64);

    // Neuf tuiles de corps + le contour : 10 sprites, budget signalé, export
    // refusé.
    let all: Vec<(i32, i32)> = (0..9).map(|i| (i % 3, i / 3)).collect();
    sprite_formats::save_project(&dir.join("b.rsprite"), &project(&all)).unwrap();
    let o = run(&dir, &["layers", "b.rsprite", "--sprite", "0:0"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.contains("10 sprite(s) matériel(s) sur 8"), "{out}");
    assert!(
        out.contains("erreur : 10 sprites matériels pour 8"),
        "{out}"
    );
    let o = run(
        &dir,
        &["export", "b.rsprite", "--format", "c64-raw", "--out", "out"],
    );
    assert!(!o.status.success(), "{o:?}");
}
