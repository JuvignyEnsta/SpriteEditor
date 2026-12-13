//! `sprite-cli` sur l'Atari 600XL et 800XL (ADR-086, ADR-087) : profil
//! listé, création, validation, exports `atari-pmg`, `atari-pmg-asm`,
//! `atari-bitmap`, `atari-bitmap-asm` et `atari-basic`, conversions
//! réparées depuis et vers d'autres machines avec pertes signalées.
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
        .join("sprite-cli-atari8")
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
fn atari_profile_new_validate_and_export() {
    let dir = work("export");
    let text = stdout(&run(&dir, &["profiles"]));
    assert!(
        text.contains("atari-xl") && text.contains("hw-player") && text.contains("sw-gr15"),
        "{text}"
    );
    // Joueur 8×16.
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "atari-xl",
            "--mode",
            "hw-player",
            "--size",
            "8x16",
            "j.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(&dir, &["validate", "j.rsprite"]);
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "j.rsprite",
            "--format",
            "atari-pmg",
            "--out",
            "pmg",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let apm = std::fs::read(dir.join("pmg/Nouveau_projet_sprite1.apm")).unwrap();
    assert_eq!(apm.len(), 1 + 16);
    assert_eq!(apm[0], 16);
    let o = run(
        &dir,
        &[
            "export",
            "j.rsprite",
            "--format",
            "atari-pmg-asm",
            "--out",
            "pmasm",
            "--opt",
            "memoire=16",
            "--opt",
            "lignes=2",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    for f in ["atari_pm.s", "exemple.s", "Nouveau_projet_exemple.apm"] {
        assert!(dir.join("pmasm").join(f).exists(), "{f}");
    }
    let manifest = std::fs::read_to_string(dir.join("pmasm/Nouveau_projet.manifest.txt")).unwrap();
    assert!(manifest.contains("validé par émulateur"), "{manifest}");
    assert!(manifest.contains("double ligne"), "{manifest}");
    let o = run(
        &dir,
        &[
            "export",
            "j.rsprite",
            "--format",
            "atari-pmg-asm",
            "--out",
            "refus",
            "--opt",
            "lignes=3",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    // Programme Atari BASIC (ADR-087) : 16 Ko, simple ligne.
    let o = run(
        &dir,
        &[
            "export",
            "j.rsprite",
            "--format",
            "atari-basic",
            "--out",
            "bas",
            "--opt",
            "memoire=16",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    for f in [
        "Nouveau_projet.lst",
        "Nouveau_projet_lst.txt",
        "Nouveau_projet.BAS",
        "atari_bas.s",
    ] {
        assert!(dir.join("bas").join(f).exists(), "{f}");
    }
    let text = std::fs::read_to_string(dir.join("bas/Nouveau_projet_lst.txt")).unwrap();
    assert!(text.contains("IF PEEK(740)<64 THEN"), "{text}");
    assert!(text.contains("POKE 54279,48:R=USR(B)"), "{text}");
    let manifest = std::fs::read_to_string(dir.join("bas/Nouveau_projet.manifest.txt")).unwrap();
    assert!(manifest.contains("validé par émulateur"), "{manifest}");
    // Double ligne : 120 octets au plus par joueur.
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "atari-xl",
            "--mode",
            "hw-player",
            "--size",
            "8x130",
            "haut.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "haut.rsprite",
            "--format",
            "atari-basic",
            "--out",
            "refus-bas",
            "--opt",
            "lignes=2",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    // Paire multicolore : validée par tests seulement.
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "atari-xl",
            "--mode",
            "hw-multicolor",
            "--size",
            "8x8",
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
            "atari-pmg",
            "--out",
            "pair",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let manifest = std::fs::read_to_string(dir.join("pair/Nouveau_projet.manifest.txt")).unwrap();
    assert!(manifest.contains("validé par tests"), "{manifest}");
    assert!(manifest.contains("$CE (OU, index 3)"), "{manifest}");
    // Sprite logiciel en GRAPHICS 15 et 8.
    for (mode, ppb) in [("sw-gr15", 4usize), ("sw-gr8", 8)] {
        let file = format!("{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "new",
                "--machine",
                "atari-xl",
                "--mode",
                mode,
                "--size",
                "13x9",
                &file,
            ],
        );
        assert!(o.status.success(), "{o:?}");
        let out = format!("bmp-{mode}");
        let o = run(
            &dir,
            &["export", &file, "--format", "atari-bitmap", "--out", &out],
        );
        assert!(o.status.success(), "{o:?}");
        let a8b = std::fs::read(dir.join(&out).join("Nouveau_projet_sprite1.a8b")).unwrap();
        assert_eq!(a8b[0], 9);
        assert_eq!(usize::from(a8b[1]), 13usize.div_ceil(ppb));
        assert_eq!(
            usize::from(u16::from_le_bytes([a8b[2], a8b[3]])),
            1 + 3 * ppb
        );
        let out = format!("asm-{mode}");
        let o = run(
            &dir,
            &[
                "export",
                &file,
                "--format",
                "atari-bitmap-asm",
                "--out",
                &out,
            ],
        );
        assert!(o.status.success(), "{o:?}");
        for f in ["atari_draw.s", "exemple.s", "Nouveau_projet_exemple.a8b"] {
            assert!(dir.join(&out).join(f).exists(), "{f}");
        }
    }
    // Autre machine : exporteur refusé.
    save_project(&dir.join("cpc.rsprite"), &cpc_project()).unwrap();
    let o = run(
        &dir,
        &[
            "export",
            "cpc.rsprite",
            "--format",
            "atari-bitmap",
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
fn atari_conversions_are_repaired_and_report_losses() {
    let dir = work("convert");
    save_project(&dir.join("cpc.rsprite"), &cpc_project()).unwrap();
    for (mode, out) in [
        ("sw-gr15", "gr15.rsprite"),
        ("hw-player", "joueur.rsprite"),
        ("hw-multicolor", "paire.rsprite"),
    ] {
        let o = run(
            &dir,
            &[
                "convert",
                "cpc.rsprite",
                out,
                "--machine",
                "atari-xl",
                "--mode",
                mode,
                "--repair",
            ],
        );
        assert!(o.status.success(), "{mode} : {o:?}");
        let text = stdout(&o);
        assert!(text.contains("perte :"), "{mode} : {text}");
        let o = run(&dir, &["validate", out]);
        assert!(o.status.success(), "{mode} : {o:?}");
    }
    // Retour vers d'autres machines.
    for (src, machine, mode) in [
        ("gr15.rsprite", "cpc", "sw-mode1"),
        ("gr15.rsprite", "zx-spectrum", "sw-attr8x8"),
        ("gr15.rsprite", "atari-xl", "sw-gr8"),
        ("paire.rsprite", "c64", "hw-multicolor"),
        ("joueur.rsprite", "msx1", "hw-sprite"),
        ("paire.rsprite", "atari-xl", "sw-gr7"),
    ] {
        let out = format!("{machine}-{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "convert",
                src,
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
        assert!(o.status.success(), "{machine} {mode} : {o:?}");
    }
}
