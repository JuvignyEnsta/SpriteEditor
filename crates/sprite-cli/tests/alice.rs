//! `sprite-cli` sur les Matra Alice 32 et Alice 90 (ADR-092) : profil
//! listé, création, validation (taille en cellules), exports `alice-chars`
//! et `alice-asm` (option `memoire`, refus d'une valeur inconnue, exemple
//! trop grand pour 8 Ko), conversions réparées depuis et vers d'autres
//! machines.
//!
//! Le binaire est lancé avec `--lang fr` et un `XDG_CONFIG_HOME` propre au
//! test (la configuration de l'utilisateur n'est jamais lue).

// Fonctions d'aide des tests : un échec d'E/S doit faire échouer le test.
#![allow(clippy::unwrap_used)]

use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::project_file::save_project;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sprite-cli-alice")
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

/// Projet Alice de `size` peint par `f` (`None` = transparent).
fn alice_project(mode: &str, size: Size, f: impl Fn(i32, i32) -> Option<u32>) -> Project {
    let (_, m) = find_mode("alice", mode).unwrap();
    let mut p = Project::new("a", "alice", mode, default_palette(m), size, 0).unwrap();
    let fm = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
    for pt in size.rect().points() {
        fm.paint(
            pt,
            f(pt.x, pt.y).map_or(Ink::Erase, Ink::Color),
            Transparency::Mask,
        );
    }
    p
}

#[test]
fn alice_profile_new_validate_and_export() {
    let dir = work("export");
    let text = stdout(&run(&dir, &["profiles"]));
    assert!(
        text.contains("alice") && text.contains("sw-bichrome") && text.contains("sw-quadrichrome"),
        "{text}"
    );
    // Taille hors cellule : refusée à la création.
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "alice",
            "--mode",
            "sw-bichrome",
            "--size",
            "16x16",
            "x.rsprite",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    // (mode, taille, longueur du .alf d'une frame)
    for (mode, size, len) in [
        ("sw-bichrome", "16x20", 2 + 3 * 4),
        ("sw-quadrichrome", "12x10", 2 + 3 * 3),
    ] {
        let file = format!("{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "new",
                "--machine",
                "alice",
                "--mode",
                mode,
                "--size",
                size,
                &file,
            ],
        );
        assert!(o.status.success(), "{o:?}");
        let o = run(&dir, &["validate", &file]);
        assert!(o.status.success(), "{o:?}");
        let out = format!("chars-{mode}");
        let o = run(
            &dir,
            &["export", &file, "--format", "alice-chars", "--out", &out],
        );
        assert!(o.status.success(), "{o:?}");
        let alf = std::fs::read(dir.join(&out).join("Nouveau_projet_sprite1.alf")).unwrap();
        assert_eq!(alf.len(), len, "{mode}");
        let alc = std::fs::read(dir.join(&out).join("Nouveau_projet_car.alc")).unwrap();
        assert_eq!((alc.len() - 2) % 12, 0, "{mode}");
        for memory in ["8", "32"] {
            let out = format!("asm-{mode}-{memory}");
            let opt = format!("memoire={memory}");
            let o = run(
                &dir,
                &[
                    "export",
                    &file,
                    "--format",
                    "alice-asm",
                    "--out",
                    &out,
                    "--opt",
                    &opt,
                ],
            );
            assert!(o.status.success(), "{o:?}");
            for f in [
                "alice_sprite.s",
                "exemple.s",
                "exemple.c10",
                "Nouveau_projet_exemple.alc",
                "Nouveau_projet_exemple.alf",
            ] {
                assert!(dir.join(&out).join(f).exists(), "{f}");
            }
            let manifest =
                std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.manifest.txt"))
                    .unwrap();
            assert!(manifest.contains("CLOADM puis EXEC"), "{manifest}");
            assert!(manifest.contains("validé par émulateur"), "{manifest}");
            assert!(manifest.contains("chargés de $3400"), "{manifest}");
        }
        let o = run(
            &dir,
            &[
                "export",
                &file,
                "--format",
                "alice-asm",
                "--out",
                "refus",
                "--opt",
                "memoire=16",
            ],
        );
        assert!(!o.status.success(), "{o:?}");
    }
    // Plein écran de cellules différentes : trop grand pour 8 Ko, routine
    // seule et piste memoire=24 ou 32 dans le manifeste.
    let big = alice_project("sw-bichrome", Size::new(320, 240), |x, y| {
        let n = (x / 8 + 40 * (y / 10)) as u32 % 288;
        let k = (x % 8 + 8 * (y % 10)) as u32;
        Some(u32::from(k < 10 && (n >> k) & 1 == 1))
    });
    save_project(&dir.join("grand.rsprite"), &big).unwrap();
    let o = run(
        &dir,
        &[
            "export",
            "grand.rsprite",
            "--format",
            "alice-asm",
            "--out",
            "grand",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    assert!(dir.join("grand/alice_sprite.s").exists());
    assert!(!dir.join("grand/exemple.c10").exists());
    let manifest = std::fs::read_to_string(dir.join("grand/a.manifest.txt")).unwrap();
    assert!(manifest.contains("memoire=24 ou 32"), "{manifest}");
    // Projet non conforme (trois couleurs dans une cellule) : refusé.
    let bad = alice_project("sw-bichrome", Size::new(8, 10), |x, _| Some(x as u32 % 3));
    save_project(&dir.join("bad.rsprite"), &bad).unwrap();
    let o = run(&dir, &["validate", "bad.rsprite"]);
    assert!(!o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "bad.rsprite",
            "--format",
            "alice-chars",
            "--out",
            "bad",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
}

#[test]
fn alice_conversions_are_repaired_and_report_losses() {
    let dir = work("convert");
    let (_, m) = find_mode("electron", "sw-mode1").unwrap();
    let mut p = Project::new(
        "e",
        "electron",
        "sw-mode1",
        default_palette(m),
        Size::new(16, 16),
        0,
    )
    .unwrap();
    let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
    for pt in Size::new(16, 16).rect().points() {
        f.paint(
            pt,
            Ink::Color(((pt.x / 3 + pt.y) % 4) as u32),
            Transparency::Mask,
        );
    }
    save_project(&dir.join("e.rsprite"), &p).unwrap();
    for mode in ["sw-bichrome", "sw-quadrichrome"] {
        let out = format!("{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "convert",
                "e.rsprite",
                &out,
                "--machine",
                "alice",
                "--mode",
                mode,
                "--repair",
            ],
        );
        assert!(o.status.success(), "{o:?}");
        assert!(stdout(&o).contains("perte :"), "{}", stdout(&o));
        let o = run(&dir, &["validate", &out]);
        assert!(o.status.success(), "{o:?}");
    }
    let o = run(
        &dir,
        &[
            "convert",
            "sw-bichrome.rsprite",
            "back.rsprite",
            "--machine",
            "electron",
            "--mode",
            "sw-mode2",
            "--repair",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(&dir, &["validate", "back.rsprite"]);
    assert!(o.status.success(), "{o:?}");
}
