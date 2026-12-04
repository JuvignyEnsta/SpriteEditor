//! `sprite-cli layers` sur les sprites relatifs du Spectrum Next (ADR-058) :
//! grille complète par défaut, mots `grid-unified` et `omit-empty`, liste
//! de tuiles avec offsets, refus d'une tuile hors de l'image et des mots du
//! Next dans un autre mode, export `next-sprites` du résultat.
//!
//! Le binaire est lancé avec `--lang fr` et un `XDG_CONFIG_HOME` propre au
//! test (la configuration de l'utilisateur n'est jamais lue).

// Fonctions d'aide des tests : un échec d'E/S doit faire échouer le test.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sprite-cli-layers-next")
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

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn next_layers_grid_words_tiles_and_export() {
    let dir = work("grille");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "spectrum-next",
            "--mode",
            "hw-composite-4bit",
            "--size",
            "48x32",
            "a.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    // Sans pile : grille complète de 6 tuiles, ancre en (0, 0).
    let o = run(&dir, &["layers", "a.rsprite", "--sprite", "0:0"]);
    assert!(
        stdout(&o).contains("6 couche(s) (a0.0,r1.0,r2.0,r0.1,r1.1,r2.1)"),
        "{}",
        stdout(&o)
    );
    // Image vide : omit-empty garde la seule ancre, de type unifié.
    let o = run(
        &dir,
        &[
            "layers",
            "a.rsprite",
            "--sprite",
            "0:0",
            "--set",
            "grid-unified,omit-empty",
            "b.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(&dir, &["layers", "b.rsprite", "--sprite", "0:0"]);
    assert!(stdout(&o).contains("1 couche(s) (u0.0)"), "{}", stdout(&o));
    // Liste de tuiles avec offsets, puis export next-sprites.
    let o = run(
        &dir,
        &[
            "layers",
            "a.rsprite",
            "--sprite",
            "0:0",
            "--set",
            "a1.0/2,r0.0/1,r2.1",
            "c.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "c.rsprite",
            "--format",
            "next-sprites",
            "--out",
            "out",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let att = std::fs::read(dir.join("out/Nouveau_projet.att")).unwrap();
    // Ancre (1, 0) d'offset 2 en (16, 0), relatif (−16, 0) d'offset 1,
    // relatif (+16, +16) d'offset 0.
    assert_eq!(
        att,
        [
            0x10, 0x00, 0x20, 0xC0, 0x80, 0xF0, 0x00, 0x10, 0xC0, 0x60, 0x10, 0x10, 0x00, 0xC1,
            0x40
        ]
    );
    assert_eq!(
        std::fs::read(dir.join("out/Nouveau_projet.spr"))
            .unwrap()
            .len(),
        3 * 128
    );
}

#[test]
fn next_layers_refusals() {
    let dir = work("refus");
    for (machine, mode, file) in [
        ("spectrum-next", "hw-composite-8bit", "n.rsprite"),
        ("c64", "hw-composite", "c.rsprite"),
    ] {
        let o = run(&dir, &["new", "--machine", machine, "--mode", mode, file]);
        assert!(o.status.success(), "{o:?}");
    }
    for (file, spec, message) in [
        (
            "n.rsprite",
            "a0.0,r2.0",
            "tuile (2, 0) hors de l'image 32×32",
        ),
        ("n.rsprite", "grid,r0.0", "grid exclut une liste de tuiles"),
        ("n.rsprite", "a0.0/1", "offset de palette 1 en 8 bits"),
        (
            "c.rsprite",
            "grid",
            "réservés aux sprites relatifs du Spectrum Next",
        ),
    ] {
        let o = run(
            &dir,
            &[
                "layers",
                file,
                "--sprite",
                "0:0",
                "--set",
                spec,
                "x.rsprite",
            ],
        );
        assert_eq!(o.status.code(), Some(2), "{spec}");
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(err.contains(message), "{spec} : {err}");
    }
    assert!(!dir.join("x.rsprite").exists());
}
