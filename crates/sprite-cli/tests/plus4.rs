//! `sprite-cli` sur le Commodore Plus/4 (TED, ADR-076) : création d'un projet
//! dans les deux modes bitmap, validation, export `plus4-bitmap` (taille et
//! manifeste), `plus4-asm` et `plus4-basic` (ADR-077), conversion réparée
//! depuis le Spectrum.
//!
//! Le binaire est lancé avec `--lang fr` et un `XDG_CONFIG_HOME` propre au
//! test (la configuration de l'utilisateur n'est jamais lue).

// Fonctions d'aide des tests : un échec d'E/S doit faire échouer le test.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sprite-cli-plus4")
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
fn plus4_profiles_new_validate_and_export() {
    let dir = work("export");
    let o = run(&dir, &["profiles"]);
    let text = stdout(&o);
    assert!(text.contains("plus4"), "{text}");
    assert!(text.contains("sw-multicolor"), "{text}");
    for (mode, size, cells) in [("sw-hires", "16x16", 4), ("sw-multicolor", "8x16", 4)] {
        let file = format!("{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "new",
                "--machine",
                "plus4",
                "--mode",
                mode,
                "--size",
                size,
                &file,
            ],
        );
        assert!(o.status.success(), "{o:?}");
        let o = run(&dir, &["validate", &file]);
        assert!(o.status.success(), "{mode} : {o:?}");
        let out = format!("out-{mode}");
        let o = run(
            &dir,
            &["export", &file, "--format", "plus4-bitmap", "--out", &out],
        );
        assert!(o.status.success(), "{mode} : {o:?}");
        let p4s = std::fs::read(dir.join(&out).join("Nouveau_projet_sprite1.p4s")).unwrap();
        // Une frame : 20 octets par cellule.
        assert_eq!(p4s.len(), 20 * cells, "{mode}");
        let manifest =
            std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.manifest.txt")).unwrap();
        assert!(manifest.contains("2×2 cellules"), "{manifest}");
        let o = run(
            &dir,
            &["export", &file, "--format", "plus4-asm", "--out", &out],
        );
        assert!(o.status.success(), "{mode} : {o:?}");
        assert!(dir.join(&out).join("exemple.s").exists());
        assert!(dir.join(&out).join("plus4_draw.s").exists());
    }
}

#[test]
fn plus4_conversion_from_the_spectrum_is_repaired() {
    let dir = work("convert");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "zx-spectrum",
            "--mode",
            "sw-attr8x8",
            "zx.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    for mode in ["sw-hires", "sw-multicolor"] {
        let out = format!("{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "convert",
                "zx.rsprite",
                &out,
                "--machine",
                "plus4",
                "--mode",
                mode,
                "--repair",
            ],
        );
        assert!(o.status.success(), "{mode} : {o:?}");
        let o = run(&dir, &["validate", &out]);
        assert!(o.status.success(), "{mode} : {o:?}");
    }
}

#[test]
fn plus4_basic_export_from_the_cli() {
    let dir = work("basic");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "plus4",
            "--mode",
            "sw-hires",
            "--size",
            "16x16",
            "p.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(&dir, &["exporters", "p.rsprite"]);
    assert!(stdout(&o).contains("plus4-basic"), "{o:?}");
    // C16 : sans exemple ni tampon, le programme tient dans 16 Ko.
    let o = run(
        &dir,
        &[
            "export",
            "p.rsprite",
            "--format",
            "plus4-basic",
            "--out",
            "c16",
            "--opt",
            "memoire=16",
            "--opt",
            "exemple=non",
            "--opt",
            "fonds=0",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let bas = std::fs::read_to_string(dir.join("c16/Nouveau_projet.bas")).unwrap();
    let prg = std::fs::read(dir.join("c16/Nouveau_projet.prg")).unwrap();
    assert!(bas.contains("graphic 1,1"), "{bas}");
    assert_eq!(&prg[..2], &[0x01, 0x10]);
    let manifest = std::fs::read_to_string(dir.join("c16/Nouveau_projet.manifest.txt")).unwrap();
    assert!(manifest.contains("C16, C116 et Plus/4"), "{manifest}");
    // Valeur d'option refusée proprement.
    let o = run(
        &dir,
        &[
            "export",
            "p.rsprite",
            "--format",
            "plus4-basic",
            "--out",
            "bad",
            "--opt",
            "memoire=32",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("memoire"),
        "{o:?}"
    );
}
