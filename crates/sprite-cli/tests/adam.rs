//! `sprite-cli` sur le Coleco ADAM (TMS9928A, ADR-078) : profils, création
//! d'un projet dans les trois modes, validation, exports `msx1-patterns`,
//! `tms-graphic2`, `coleco-rom` et `adam-smartbasic` (ADR-080 : programme,
//! disquette EOS, refus propres), conversion réparée depuis le Thomson MO5.
//!
//! Le binaire est lancé avec `--lang fr` et un `XDG_CONFIG_HOME` propre au
//! test (la configuration de l'utilisateur n'est jamais lue).

// Fonctions d'aide des tests : un échec d'E/S doit faire échouer le test.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sprite-cli-adam")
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
fn adam_profiles_new_validate_and_export() {
    let dir = work("export");
    let text = stdout(&run(&dir, &["profiles"]));
    assert!(text.contains("coleco-adam"), "{text}");
    assert!(text.contains("sw-graphic2"), "{text}");
    for (mode, native, ext) in [
        ("hw-sprite", "msx1-patterns", ".pat"),
        ("hw-composite", "msx1-patterns", ".pat"),
        ("sw-graphic2", "tms-graphic2", ".g2s"),
    ] {
        let file = format!("{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "new",
                "--machine",
                "coleco-adam",
                "--mode",
                mode,
                "--size",
                "16x16",
                &file,
            ],
        );
        assert!(o.status.success(), "{o:?}");
        let o = run(&dir, &["validate", &file]);
        assert!(o.status.success(), "{mode} : {o:?}");
        let list = stdout(&run(&dir, &["exporters", &file]));
        assert!(
            list.contains(native) && list.contains("coleco-rom"),
            "{list}"
        );
        let out = format!("out-{mode}");
        let o = run(&dir, &["export", &file, "--format", native, "--out", &out]);
        assert!(o.status.success(), "{mode} : {o:?}");
        let data = std::fs::read_dir(dir.join(&out))
            .unwrap()
            .filter_map(Result::ok)
            .find(|e| e.file_name().to_string_lossy().ends_with(ext))
            .unwrap();
        let len = std::fs::metadata(data.path()).unwrap().len();
        // 16×16 : un motif de 32 octets, ou 2 segments × 16 lignes × 4.
        assert_eq!(len, if ext == ".g2s" { 128 } else { 32 }, "{mode}");
        let manifest =
            std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.manifest.txt")).unwrap();
        assert!(manifest.contains("Coleco ADAM (coleco-adam)"), "{manifest}");
        let o = run(
            &dir,
            &["export", &file, "--format", "coleco-rom", "--out", &out],
        );
        assert!(o.status.success(), "{mode} : {o:?}");
        assert!(dir.join(&out).join("exemple.asm").exists());
        // SmartBASIC v1.0 : programme texte et disquette EOS de 160 Ko.
        let o = run(
            &dir,
            &[
                "export",
                &file,
                "--format",
                "adam-smartbasic",
                "--out",
                &out,
            ],
        );
        assert!(o.status.success(), "{mode} : {o:?}");
        let bas = std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.bas")).unwrap();
        assert!(bas.starts_with("10 REM NOUVEAU PROJET"), "{bas}");
        assert!(bas.contains("LOMEM: ") && bas.contains("HGR2"), "{bas}");
        let dsk = std::fs::read(dir.join(&out).join("Nouveau_projet.dsk")).unwrap();
        assert_eq!(dsk.len(), 160 * 1024);
        // Le fichier de la disquette est le programme, lignes terminées par CR.
        let cr = bas.replace('\n', "\r");
        assert!(
            dsk.windows(cr.len().min(64))
                .any(|w| w == &cr.as_bytes()[..cr.len().min(64)]),
            "{mode}"
        );
        let manifest =
            std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.manifest.txt")).unwrap();
        assert!(manifest.contains("LOAD NOUVEAUPRO,D6"), "{manifest}");
    }
}

#[test]
fn adam_smartbasic_refusals() {
    let dir = work("smartbasic");
    // Mode non pris en charge : le MSX1 a son propre export BASIC.
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "msx1",
            "--mode",
            "hw-sprite",
            "--size",
            "16x16",
            "m.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "m.rsprite",
            "--format",
            "adam-smartbasic",
            "--out",
            "m",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    // Graphic II plein écran : bien trop grand pour la mémoire de SmartBASIC.
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "coleco-adam",
            "--mode",
            "sw-graphic2",
            "--size",
            "256x192",
            "g.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "g.rsprite",
            "--format",
            "adam-smartbasic",
            "--out",
            "g",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("SmartBASIC v1.0"), "{err}");
}

#[test]
fn adam_conversion_from_the_mo5_is_repaired() {
    let dir = work("convert");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "thomson-mo5",
            "--mode",
            "sw-attr8x1",
            "mo5.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "convert",
            "mo5.rsprite",
            "adam.rsprite",
            "--machine",
            "coleco-adam",
            "--mode",
            "sw-graphic2",
            "--repair",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(&dir, &["validate", "adam.rsprite"]);
    assert!(o.status.success(), "{o:?}");
    // Mode inconnu : refus clair.
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "coleco-adam",
            "--mode",
            "sw-graphic3",
            "x.rsprite",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
}
