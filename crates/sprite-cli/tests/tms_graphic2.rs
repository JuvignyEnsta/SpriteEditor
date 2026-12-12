//! `sprite-cli` et le Graphic II du MSX1 et du TI-99/4A (ADR-079) :
//! profils, création, validation, exports `tms-graphic2` et `msx1-g2-rom`,
//! refus propres, conversion depuis le Coleco ADAM.
//!
//! Le binaire est lancé avec `--lang fr` et un `XDG_CONFIG_HOME` propre au
//! test (la configuration de l'utilisateur n'est jamais lue).

// Fonctions d'aide des tests : un échec d'E/S doit faire échouer le test.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sprite-cli-tms-graphic2")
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
fn msx1_and_ti99_graphic2_new_validate_and_export() {
    let dir = work("export");
    let profiles = stdout(&run(&dir, &["profiles"]));
    for machine in ["[msx1]", "[ti99]"] {
        let block: String = profiles
            .split(machine)
            .nth(1)
            .unwrap()
            .lines()
            .skip(1)
            .take_while(|l| l.starts_with(' '))
            .collect();
        assert!(block.contains("sw-graphic2"), "{machine} : {block}");
    }
    for (machine, line) in [("msx1", "ports $98"), ("ti99", ">8C00")] {
        let file = format!("{machine}.rsprite");
        let o = run(
            &dir,
            &[
                "new",
                "--machine",
                machine,
                "--mode",
                "sw-graphic2",
                "--size",
                "16x16",
                &file,
            ],
        );
        assert!(o.status.success(), "{o:?}");
        let o = run(&dir, &["validate", &file]);
        assert!(o.status.success(), "{machine} : {o:?}");
        let list = stdout(&run(&dir, &["exporters", &file]));
        assert!(list.contains("tms-graphic2"), "{list}");
        assert_eq!(list.contains("msx1-g2-rom"), machine == "msx1", "{list}");
        assert!(!list.contains("coleco-rom"), "{list}");
        let out = format!("out-{machine}");
        let o = run(
            &dir,
            &["export", &file, "--format", "tms-graphic2", "--out", &out],
        );
        assert!(o.status.success(), "{machine} : {o:?}");
        let data = std::fs::read_dir(dir.join(&out))
            .unwrap()
            .filter_map(Result::ok)
            .find(|e| e.file_name().to_string_lossy().ends_with(".g2s"))
            .unwrap();
        // 16×16 : 2 segments × 16 lignes × 4 octets.
        assert_eq!(std::fs::metadata(data.path()).unwrap().len(), 128);
        let manifest =
            std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.manifest.txt")).unwrap();
        assert!(manifest.contains(line), "{manifest}");
        assert!(manifest.contains(&format!("({machine})")), "{manifest}");
        let o = run(
            &dir,
            &["export", &file, "--format", "msx1-g2-rom", "--out", &out],
        );
        assert_eq!(o.status.success(), machine == "msx1", "{machine} : {o:?}");
        if machine == "msx1" {
            assert!(dir.join(&out).join("exemple.asm").exists());
            assert!(dir.join(&out).join("tms_g2_draw.asm").exists());
        }
    }
    // Écran entier : refusé par la cartouche MSX1 (16 Ko), message clair.
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "msx1",
            "--mode",
            "sw-graphic2",
            "--size",
            "256x192",
            "plein.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "plein.rsprite",
            "--format",
            "msx1-g2-rom",
            "--out",
            "out-plein",
        ],
    );
    assert!(!o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("tms-graphic2"),
        "{o:?}"
    );
}

#[test]
fn graphic2_conversion_from_the_adam_to_the_msx1_and_ti99() {
    let dir = work("convert");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "coleco-adam",
            "--mode",
            "sw-graphic2",
            "adam.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    for machine in ["msx1", "ti99"] {
        let out = format!("{machine}.rsprite");
        let o = run(
            &dir,
            &[
                "convert",
                "adam.rsprite",
                &out,
                "--machine",
                machine,
                "--mode",
                "sw-graphic2",
            ],
        );
        assert!(o.status.success(), "{o:?}");
        let o = run(&dir, &["validate", &out]);
        assert!(o.status.success(), "{machine} : {o:?}");
    }
}
