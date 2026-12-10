//! `sprite-cli layers` sur une **grille × couches** du TMS9918A (MSX1 et
//! TI-99/4A, ADR-074) : liste des sprites matériels (un par tuile occupée,
//! avec plan, tuile et décalage), sprites par rangée de tuiles (4 au plus par
//! ligne), limite par ligne dépassée signalée et export refusé ; `--set`
//! signale la limite sans bloquer ; export `msx1-patterns` d'un motif par
//! tuile occupée.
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
        .join("sprite-cli-layers-tms-grid")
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

/// Projet `machine/hw-composite` 64×32 (tuiles de 16×16) : plan 1 devant
/// sur les tuiles `front`, plan 2 derrière sur la tuile (1, 1).
fn project(machine: &str, front: &[(i32, i32)]) -> Project {
    let (_, m) = find_mode(machine, "hw-composite").unwrap();
    let size = Size::new(64, 32);
    let mut p = Project::new(
        "grille",
        machine,
        "hw-composite",
        default_palette(m),
        size,
        0,
    )
    .unwrap();
    let s = &mut p.sheets[0].sprites[0];
    s.layers = Some(LayerStack::new([
        LayerKind::TmsPlane { slot: 1 },
        LayerKind::TmsPlane { slot: 2 },
    ]));
    let f = &mut s.animations[0].frames[0];
    f.pixels.set(Point::new(20, 20), 2);
    for &(c, r) in front {
        f.pixels.set(Point::new(16 * c, 16 * r), 1);
    }
    p
}

#[test]
fn tms_grid_lists_hardware_sprites_rows_and_export() {
    for machine in ["msx1", "ti99"] {
        let dir = work(machine);
        sprite_formats::save_project(&dir.join("a.rsprite"), &project(machine, &[(0, 0), (3, 1)]))
            .unwrap();
        let o = run(&dir, &["layers", "a.rsprite", "--sprite", "0:0"]);
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(o.status.success(), "{o:?}");
        for want in [
            "grille de 4×2 tuiles de 16×16 : 3 sprite(s) matériel(s) sur 32",
            "sprite n+0 : couche 0 « Plan 1 », tuile (0, 0) → X + 0, Y + 0",
            "sprite n+1 : couche 0 « Plan 1 », tuile (3, 1) → X + 48, Y + 16",
            "sprite n+2 : couche 1 « Plan 2 », tuile (1, 1) → X + 16, Y + 16",
            "sprites par ligne (4 au plus) : rangée 0 : 1, rangée 1 : 2",
        ] {
            assert!(out.contains(want), "{machine} : {want}\n{out}");
        }
        assert!(!out.contains("erreur"), "{out}");
        let o = run(
            &dir,
            &[
                "export",
                "a.rsprite",
                "--format",
                "msx1-patterns",
                "--out",
                "out",
            ],
        );
        assert!(o.status.success(), "{o:?}");
        let pat = std::fs::read(dir.join("out/grille.pat")).unwrap();
        assert_eq!(pat.len(), 3 * 32);

        // Rangée 1 pleine sur le plan 1 + la tuile du plan 2 : 5 sprites sur
        // les lignes 16 à 31, limite signalée, export refusé.
        let row: Vec<(i32, i32)> = (0..4).map(|c| (c, 1)).collect();
        sprite_formats::save_project(&dir.join("b.rsprite"), &project(machine, &row)).unwrap();
        let o = run(&dir, &["layers", "b.rsprite", "--sprite", "0:0"]);
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(out.contains("rangée 0 : 0, rangée 1 : 5"), "{out}");
        assert!(out.contains("erreur : rangée de tuiles 1"), "{out}");
        let o = run(
            &dir,
            &[
                "export",
                "b.rsprite",
                "--format",
                "msx1-patterns",
                "--out",
                "out",
            ],
        );
        assert!(!o.status.success(), "{o:?}");

        // `--set` : la pile est enregistrée, la limite signalée sans bloquer.
        let o = run(
            &dir,
            &[
                "layers",
                "b.rsprite",
                "--sprite",
                "0:0",
                "--set",
                "plan1,plan2",
                "c.rsprite",
            ],
        );
        let err = String::from_utf8_lossy(&o.stderr).into_owned();
        assert!(o.status.success(), "{o:?}");
        assert!(err.contains("avertissement : rangée de tuiles 1"), "{err}");
        assert!(dir.join("c.rsprite").exists());
    }
}
