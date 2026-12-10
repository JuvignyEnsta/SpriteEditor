//! `sprite-cli layers` sur une **grille × couches** du V9938/V9958 (MSX2,
//! MSX2+ et turbo R, ADR-075) : liste des sprites matériels (un par tuile
//! occupée, numérotés case par case, plan de base puis plans en OU), sprites
//! par rangée de tuiles (8 au plus par ligne), limite par ligne dépassée
//! signalée et export refusé ; `--set` signale la limite sans bloquer ;
//! export `msx2-sprites` d'un motif et d'une table de couleurs par tuile.
//!
//! Le binaire est lancé avec `--lang fr` et un `XDG_CONFIG_HOME` propre au
//! test (la configuration de l'utilisateur n'est jamais lue).

// Fonctions d'aide des tests : un échec d'E/S doit faire échouer le test.
#![allow(clippy::unwrap_used)]

use sprite_core::{LayerKind, LayerStack, Point, Project, Size, V9938Combine};
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sprite-cli-layers-v9938-grid")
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

/// Projet `machine/hw-composite` de taille `size` (tuiles de 16×16), deux
/// plans en OU de codes 1 et 2 ; pixels `(x, y, code)`.
fn project(machine: &str, size: Size, pixels: &[(i32, i32, u32)]) -> Project {
    let (_, m) = find_mode(machine, "hw-composite").unwrap();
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
        LayerKind::V9938Plane {
            slot: 1,
            combine: V9938Combine::OrCode(1),
        },
        LayerKind::V9938Plane {
            slot: 2,
            combine: V9938Combine::OrCode(2),
        },
    ]));
    let f = &mut s.animations[0].frames[0];
    for &(x, y, v) in pixels {
        f.pixels.set(Point::new(x, y), v);
    }
    p
}

#[test]
fn v9938_grid_lists_hardware_sprites_rows_and_export() {
    for machine in ["msx2", "msx2plus", "msx-turbo-r"] {
        let dir = work(machine);
        // 32×32 : case (0, 0) code 3 (deux plans), case (1, 1) code 2 (plan
        // en OU seul, plan de base gardé).
        let a = project(machine, Size::new(32, 32), &[(0, 0, 3), (20, 20, 2)]);
        sprite_formats::save_project(&dir.join("a.rsprite"), &a).unwrap();
        let o = run(&dir, &["layers", "a.rsprite", "--sprite", "0:0"]);
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(o.status.success(), "{o:?}");
        for want in [
            "grille de 2×2 tuiles de 16×16 : 4 sprite(s) matériel(s) sur 32",
            "V9938 : numéros case par case",
            "sprite n+0 : couche 0 « Plan 1 (OU, code 1) », tuile (0, 0) → X + 0, Y + 0",
            "sprite n+1 : couche 1 « Plan 2 (OU, code 2) », tuile (0, 0) → X + 0, Y + 0",
            "sprite n+2 : couche 0 « Plan 1 (OU, code 1) », tuile (1, 1) → X + 16, Y + 16",
            "sprite n+3 : couche 1 « Plan 2 (OU, code 2) », tuile (1, 1) → X + 16, Y + 16",
            "sprites par ligne (8 au plus) : rangée 0 : 2, rangée 1 : 2",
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
                "msx2-sprites",
                "--out",
                "out",
            ],
        );
        assert!(o.status.success(), "{o:?}");
        assert_eq!(
            std::fs::read(dir.join("out/grille.pat")).unwrap().len(),
            4 * 32
        );
        let col = std::fs::read(dir.join("out/grille.col")).unwrap();
        assert_eq!(col.len(), 4 * 16);
        assert_eq!((col[0], col[16], col[32], col[48]), (1, 0x42, 1, 0x42));

        // 80×16 : 5 cases de code 3 → 10 sprites sur la rangée, limite
        // signalée, export refusé.
        let row: Vec<(i32, i32, u32)> = (0..5).map(|c| (16 * c, 0, 3)).collect();
        let b = project(machine, Size::new(80, 16), &row);
        sprite_formats::save_project(&dir.join("b.rsprite"), &b).unwrap();
        let o = run(&dir, &["layers", "b.rsprite", "--sprite", "0:0"]);
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(
            out.contains("sprites par ligne (8 au plus) : rangée 0 : 10"),
            "{out}"
        );
        assert!(out.contains("erreur : rangée de tuiles 0"), "{out}");
        let o = run(
            &dir,
            &[
                "export",
                "b.rsprite",
                "--format",
                "msx2-sprites",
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
                "or1=1,or2=2",
                "c.rsprite",
            ],
        );
        let err = String::from_utf8_lossy(&o.stderr).into_owned();
        assert!(o.status.success(), "{o:?}");
        assert!(err.contains("avertissement : rangée de tuiles 0"), "{err}");
        assert!(dir.join("c.rsprite").exists());
    }
}
