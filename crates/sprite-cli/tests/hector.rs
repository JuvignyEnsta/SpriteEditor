//! `sprite-cli` sur le Micronique Hector (ADR-081) : profil listé, création,
//! validation, exports `hector-hr`, `hector-asm` et `hector-forth`
//! (ADR-082), conversions réparées
//! depuis et vers d'autres machines avec pertes signalées.
//!
//! Le binaire est lancé avec `--lang fr` et un `XDG_CONFIG_HOME` propre au
//! test (la configuration de l'utilisateur n'est jamais lue).

// Fonctions d'aide des tests : un échec d'E/S doit faire échouer le test.
#![allow(clippy::unwrap_used)]

use sprite_core::{Ink, Point, Project, Size, SpriteRef, Transparency};
use sprite_formats::project_file::save_project;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sprite-cli-hector")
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
fn hector_profile_new_validate_and_export() {
    let dir = work("export");
    let text = stdout(&run(&dir, &["profiles"]));
    assert!(text.contains("hector") && text.contains("sw-hr"), "{text}");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "hector",
            "--mode",
            "sw-hr",
            "--size",
            "13x9",
            "h.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(&dir, &["validate", "h.rsprite"]);
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "h.rsprite",
            "--format",
            "hector-hr",
            "--out",
            "hr",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let hhr = std::fs::read(dir.join("hr/Nouveau_projet_sprite1.hhr")).unwrap();
    // En-tête 13 octets + 2 × 9 × (4 + 4 + 4 + 4).
    assert_eq!(hhr.len(), 13 + 2 * 9 * 16);
    assert_eq!(&hhr[..2], &[9, 4]);
    let manifest = std::fs::read_to_string(dir.join("hr/Nouveau_projet.manifest.txt")).unwrap();
    assert!(manifest.contains("$1000 = $38, $1800 = $19"), "{manifest}");
    let o = run(
        &dir,
        &[
            "export",
            "h.rsprite",
            "--format",
            "hector-asm",
            "--out",
            "asm",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    for f in [
        "hector_draw.asm",
        "exemple.asm",
        "Nouveau_projet_exemple.hhr",
    ] {
        assert!(dir.join("asm").join(f).exists(), "{f}");
    }
}

#[test]
fn hector_forth_export_and_refusals() {
    let dir = work("forth");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "hector",
            "--mode",
            "sw-hr",
            "--size",
            "13x9",
            "h.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "h.rsprite",
            "--format",
            "hector-forth",
            "--out",
            "forth",
            "--opt",
            "fonds=2",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let fth = std::fs::read_to_string(dir.join("forth/Nouveau_projet.fth")).unwrap();
    assert!(fth.starts_with("( NOUVEAU PROJET )\nDECIMAL\n"), "{fth}");
    assert!(fth.contains("2 CONSTANT NB"), "{fth}");
    assert!(fth.lines().all(|l| l.len() <= 37));
    let tape = std::fs::read(dir.join("forth/Nouveau_projet.for")).unwrap();
    assert_eq!(tape.len() % 822, 0);
    assert!(tape.starts_with(b"NOUVEAU PROJET 1/"));
    let manifest = std::fs::read_to_string(dir.join("forth/Nouveau_projet.manifest.txt")).unwrap();
    assert!(manifest.contains("1 LOAD"), "{manifest}");
    assert!(manifest.contains("validé par émulateur"), "{manifest}");
    // Option hors bornes : refus propre.
    let o = run(
        &dir,
        &[
            "export",
            "h.rsprite",
            "--format",
            "hector-forth",
            "--out",
            "bad",
            "--opt",
            "fonds=17",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("fonds"),
        "{o:?}"
    );
    // Autre machine : exporteur refusé.
    save_project(&dir.join("cpc.rsprite"), &cpc_project()).unwrap();
    let o = run(
        &dir,
        &[
            "export",
            "cpc.rsprite",
            "--format",
            "hector-forth",
            "--out",
            "cpc",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
}

/// Projet CPC mode 0 de 16×4 : une colonne par encre (16 couleurs).
fn cpc_project() -> Project {
    let (_, m) = find_mode("cpc", "sw-mode0").unwrap();
    let mut p = Project::new(
        "c",
        "cpc",
        "sw-mode0",
        default_palette(m),
        Size::new(16, 4),
        0,
    )
    .unwrap();
    let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
    for pt in Size::new(16, 4).rect().points() {
        let ink = if pt.y == 3 {
            Ink::Erase
        } else {
            Ink::Color(pt.x as u32)
        };
        f.paint(Point::new(pt.x, pt.y), ink, Transparency::Mask);
    }
    p
}

#[test]
fn hector_conversions_are_repaired_and_report_losses() {
    let dir = work("convert");
    save_project(&dir.join("cpc.rsprite"), &cpc_project()).unwrap();
    let o = run(
        &dir,
        &[
            "convert",
            "cpc.rsprite",
            "hector.rsprite",
            "--machine",
            "hector",
            "--mode",
            "sw-hr",
            "--repair",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let text = stdout(&o);
    assert!(text.contains("perte :"), "{text}");
    assert!(text.contains("registres communs"), "{text}");
    let o = run(&dir, &["validate", "hector.rsprite"]);
    assert!(o.status.success(), "{o:?}");
    // Retour vers d'autres machines.
    for (machine, mode) in [
        ("cpc", "sw-mode1"),
        ("zx-spectrum", "sw-attr8x8"),
        ("plus4", "sw-multicolor"),
        ("msx1", "sw-graphic2"),
    ] {
        let out = format!("{machine}.rsprite");
        let o = run(
            &dir,
            &[
                "convert",
                "hector.rsprite",
                &out,
                "--machine",
                machine,
                "--mode",
                mode,
                "--repair",
            ],
        );
        assert!(o.status.success(), "{machine} : {o:?}");
        let o = run(&dir, &["validate", &out]);
        assert!(o.status.success(), "{machine} : {o:?}");
    }
}
