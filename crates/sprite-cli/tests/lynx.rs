//! `sprite-cli` sur le Camputers Lynx 48K, 96K et 128K (ADR-084) : profil
//! listé, création, validation, exports `lynx-planar`, `lynx-asm` et `lynx-basic`,
//! conversions réparées depuis et vers d'autres machines avec pertes
//! signalées.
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
        .join("sprite-cli-lynx")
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
fn lynx_profile_new_validate_and_export() {
    let dir = work("export");
    let text = stdout(&run(&dir, &["profiles"]));
    assert!(
        text.contains("lynx") && text.contains("sw-48k") && text.contains("sw-128k"),
        "{text}"
    );
    for mode in ["sw-48k", "sw-128k"] {
        let file = format!("{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "new",
                "--machine",
                "lynx",
                "--mode",
                mode,
                "--size",
                "13x9",
                &file,
            ],
        );
        assert!(o.status.success(), "{o:?}");
        let o = run(&dir, &["validate", &file]);
        assert!(o.status.success(), "{o:?}");
        let out = format!("lyp-{mode}");
        let o = run(
            &dir,
            &["export", &file, "--format", "lynx-planar", "--out", &out],
        );
        assert!(o.status.success(), "{o:?}");
        let lyp = std::fs::read(dir.join(&out).join("Nouveau_projet_sprite1.lyp")).unwrap();
        // En-tête 4 octets + 4 × 2 octets × 9 lignes.
        assert_eq!(lyp.len(), 4 + 4 * 2 * 9);
        assert_eq!(&lyp[..4], &[2, 9, 13, 0]);
        let out = format!("asm-{mode}");
        let o = run(
            &dir,
            &["export", &file, "--format", "lynx-asm", "--out", &out],
        );
        assert!(o.status.success(), "{o:?}");
        for f in ["lynx_draw.asm", "exemple.asm", "Nouveau_projet_exemple.lyp"] {
            assert!(dir.join(&out).join(f).exists(), "{f}");
        }
        let manifest =
            std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.manifest.txt")).unwrap();
        assert!(manifest.contains("MLOAD"), "{manifest}");
        assert!(manifest.contains("validé par émulateur"), "{manifest}");
        // Programme Lynx BASIC : texte, cassette (bloc B puis bloc M).
        let out = format!("bas-{mode}");
        let o = run(
            &dir,
            &[
                "export",
                &file,
                "--format",
                "lynx-basic",
                "--out",
                &out,
                "--opt",
                "papier=4",
            ],
        );
        assert!(o.status.success(), "{o:?}");
        let bas = std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.bas")).unwrap();
        assert!(bas.contains("MLOAD \"SPRITESM\""), "{bas}");
        assert!(bas.contains(" PAPER 4\n"), "{bas}");
        assert!(bas.contains(" CALL "), "{bas}");
        let tap = std::fs::read(dir.join(&out).join("Nouveau_projet.tap")).unwrap();
        assert!(tap.starts_with(b"\"SPRITES\"B"), "{:?}", &tap[..12]);
        assert!(dir.join(&out).join("lynx_bas.asm").exists());
        // Mémoire inconnue : refus.
        let o = run(
            &dir,
            &[
                "export",
                &file,
                "--format",
                "lynx-basic",
                "--out",
                "refus",
                "--opt",
                "memoire=32",
            ],
        );
        assert!(!o.status.success(), "{o:?}");
    }
    // Autre machine : exporteur refusé.
    save_project(&dir.join("cpc.rsprite"), &cpc_project()).unwrap();
    let o = run(
        &dir,
        &[
            "export",
            "cpc.rsprite",
            "--format",
            "lynx-planar",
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
fn lynx_conversions_are_repaired_and_report_losses() {
    let dir = work("convert");
    save_project(&dir.join("cpc.rsprite"), &cpc_project()).unwrap();
    let o = run(
        &dir,
        &[
            "convert",
            "cpc.rsprite",
            "lynx.rsprite",
            "--machine",
            "lynx",
            "--mode",
            "sw-48k",
            "--repair",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let text = stdout(&o);
    assert!(text.contains("perte :"), "{text}");
    let o = run(&dir, &["validate", "lynx.rsprite"]);
    assert!(o.status.success(), "{o:?}");
    // Retour vers d'autres machines, et vers le 128K.
    for (machine, mode) in [
        ("cpc", "sw-mode1"),
        ("zx-spectrum", "sw-attr8x8"),
        ("hector", "sw-hr"),
        ("msx1", "sw-graphic2"),
        ("lynx", "sw-128k"),
    ] {
        let out = format!("{machine}-{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "convert",
                "lynx.rsprite",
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
