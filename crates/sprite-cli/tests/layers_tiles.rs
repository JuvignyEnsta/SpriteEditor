//! `sprite-cli layers` sur les méta-sprites du CPC Plus et du RP6502
//! (ADR-060) : grille complète par défaut, mots `grid` et `omit-empty`,
//! liste de tuiles `tC.L`, refus des mots propres au Next et d'une tuile
//! hors de l'image, exports `cpcplus-asic` et `rp6502-xram` du résultat.
//!
//! Le binaire est lancé avec `--lang fr` et un `XDG_CONFIG_HOME` propre au
//! test (la configuration de l'utilisateur n'est jamais lue).

// Fonctions d'aide des tests : un échec d'E/S doit faire échouer le test.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sprite-cli-layers-tiles")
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

fn set(dir: &Path, input: &str, spec: &str, output: &str) -> Output {
    run(
        dir,
        &["layers", input, "--sprite", "0:0", "--set", spec, output],
    )
}

#[test]
fn cpcplus_meta_sprite_layers_and_export() {
    let dir = work("cpcplus");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "cpc-plus",
            "--mode",
            "hw-composite-x2",
            "--size",
            "48x32",
            "a.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    // Sans pile : grille complète de 6 tuiles, rangée par rangée.
    let o = run(&dir, &["layers", "a.rsprite", "--sprite", "0:0"]);
    assert!(
        stdout(&o).contains("6 couche(s) (t0.0,t1.0,t2.0,t0.1,t1.1,t2.1)"),
        "{}",
        stdout(&o)
    );
    // Image vide : omit-empty garde la première tuile.
    let o = set(&dir, "a.rsprite", "grid,omit-empty", "b.rsprite");
    assert!(o.status.success(), "{o:?}");
    let o = run(&dir, &["layers", "b.rsprite", "--sprite", "0:0"]);
    assert!(stdout(&o).contains("1 couche(s) (t0.0)"), "{}", stdout(&o));
    // Liste de tuiles, puis export : 2 tuiles de 256 octets, manifeste.
    let o = set(&dir, "a.rsprite", "t1.0,t0.1", "c.rsprite");
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "c.rsprite",
            "--format",
            "cpcplus-asic",
            "--out",
            "out",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let asp = std::fs::read(dir.join("out/Nouveau_projet.asp")).unwrap();
    assert_eq!(asp.len(), 2 * 256);
    let manifest = std::fs::read_to_string(dir.join("out/Nouveau_projet.manifest.txt")).unwrap();
    assert!(
        manifest.contains(
            "tuile 0 → sprite n+0 : Tuile (1, 0) ; X + 32 pixels du mode 2, Y + 0 lignes"
        ),
        "{manifest}"
    );
}

#[test]
fn rp6502_meta_sprite_layers_and_export() {
    let dir = work("rp6502");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "rp6502",
            "--mode",
            "hw-composite-4bpp",
            "--size",
            "100x72",
            "a.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(&dir, &["layers", "a.rsprite", "--sprite", "0:0"]);
    assert!(
        stdout(&o).contains("4 couche(s) (t0.0,t1.0,t0.1,t1.1)"),
        "{}",
        stdout(&o)
    );
    let o = run(
        &dir,
        &[
            "export",
            "a.rsprite",
            "--format",
            "rp6502-xram",
            "--out",
            "out",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    // Tuiles 64×64, 36×64, 64×8 et 36×8 à 4 bits par pixel, puis la
    // palette de 16 mots.
    let xram = std::fs::read(dir.join("out/Nouveau_projet.xram")).unwrap();
    assert_eq!(xram.len(), 2048 + 1152 + 256 + 144 + 32);
}

#[test]
fn meta_sprite_layers_refusals() {
    let dir = work("refus");
    for (machine, mode, file) in [
        ("cpc-plus", "hw-composite-x1", "c.rsprite"),
        ("rp6502", "hw-composite-8bpp", "r.rsprite"),
    ] {
        let o = run(&dir, &["new", "--machine", machine, "--mode", mode, file]);
        assert!(o.status.success(), "{o:?}");
    }
    for (file, spec, message) in [
        (
            "c.rsprite",
            "t0.0,t2.0",
            "tuile (2, 0) hors de l'image 32×32",
        ),
        ("c.rsprite", "t0.0,t0.0", "tuile (0, 0) en double"),
        (
            "c.rsprite",
            "grid-unified",
            "réservés aux sprites relatifs du Spectrum Next",
        ),
        (
            "r.rsprite",
            "auto-offsets",
            "réservés aux sprites relatifs du Spectrum Next",
        ),
        ("r.rsprite", "a0.0", "étrangère à la technique de ce mode"),
        ("r.rsprite", "grid,t0.0", "grid exclut une liste de tuiles"),
    ] {
        let o = set(&dir, file, spec, "x.rsprite");
        assert_eq!(o.status.code(), Some(2), "{spec}");
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(err.contains(message), "{spec} : {err}");
    }
    assert!(!dir.join("x.rsprite").exists());
}
