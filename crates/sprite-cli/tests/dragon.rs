//! `sprite-cli` sur les Dragon 32 et Dragon 64 (ADR-088, ADR-089) : profil
//! listé, création, validation, exports `dragon-bitmap`, `dragon-asm`
//! (option `memoire`) et `dragon-basic` (option `nom`), conversions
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
        .join("sprite-cli-dragon")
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
fn dragon_profile_new_validate_and_export() {
    let dir = work("export");
    let text = stdout(&run(&dir, &["profiles"]));
    assert!(
        text.contains("dragon")
            && text.contains("sw-pmode4-css0")
            && text.contains("sw-pmode1-css1"),
        "{text}"
    );
    // (mode, longueur du .dgb d'une frame 13×9, en-tête attendu)
    for (mode, len, header) in [
        // P = 4 : 4 blocs de L = 4 octets, 9 lignes × 2L.
        ("sw-pmode3-css0", 14 + 4 * 9 * 8, [9u8, 4, 4, 0, 14]),
        // P = 8 : L = 2 pour s < 4, 3 ensuite.
        (
            "sw-pmode4-css1",
            26 + 9 * 2 * (4 * 2 + 4 * 3),
            [9, 8, 2, 0, 26],
        ),
    ] {
        let file = format!("{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "new",
                "--machine",
                "dragon",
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
        let out = format!("dgb-{mode}");
        let o = run(
            &dir,
            &["export", &file, "--format", "dragon-bitmap", "--out", &out],
        );
        assert!(o.status.success(), "{o:?}");
        let dgb = std::fs::read(dir.join(&out).join("Nouveau_projet_sprite1.dgb")).unwrap();
        assert_eq!(dgb.len(), len, "{mode}");
        assert_eq!(&dgb[..5], &header, "{mode}");
        for memory in ["32", "64"] {
            let out = format!("asm-{mode}-{memory}");
            let opt = format!("memoire={memory}");
            let o = run(
                &dir,
                &[
                    "export",
                    &file,
                    "--format",
                    "dragon-asm",
                    "--out",
                    &out,
                    "--opt",
                    &opt,
                ],
            );
            assert!(o.status.success(), "{o:?}");
            for f in [
                "dragon_draw.s",
                "exemple.s",
                "exemple.cas",
                "Nouveau_projet_exemple.dgb",
            ] {
                assert!(dir.join(&out).join(f).exists(), "{f}");
            }
            let manifest =
                std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.manifest.txt"))
                    .unwrap();
            assert!(manifest.contains("CLOADM\"EXEMPLE\""), "{manifest}");
            assert!(manifest.contains("validé par émulateur"), "{manifest}");
            assert_eq!(
                manifest.contains("EXEC 48000"),
                memory == "64",
                "{manifest}"
            );
        }
        // Programme Dragon BASIC (ADR-089) : texte, cassette, source.
        let out = format!("bas-{mode}");
        let o = run(
            &dir,
            &[
                "export",
                &file,
                "--format",
                "dragon-basic",
                "--out",
                &out,
                "--opt",
                "nom=DEMO1",
            ],
        );
        assert!(o.status.success(), "{o:?}");
        let bas = std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.bas")).unwrap();
        assert!(
            bas.contains("DEFUSR0=B") && bas.contains("R=USR0("),
            "{bas}"
        );
        assert!(bas.lines().all(|l| l.len() <= 249));
        assert!(dir.join(&out).join("Nouveau_projet.cas").exists());
        assert!(dir.join(&out).join("dragon_bas.s").exists());
        let manifest =
            std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.manifest.txt")).unwrap();
        assert!(manifest.contains("CLOAD\"DEMO1\""), "{manifest}");
        let o = run(
            &dir,
            &[
                "export",
                &file,
                "--format",
                "dragon-basic",
                "--out",
                "refus-nom",
                "--opt",
                "nom=demo",
            ],
        );
        assert!(!o.status.success(), "{o:?}");
        // Mémoire inconnue : refus.
        let o = run(
            &dir,
            &[
                "export",
                &file,
                "--format",
                "dragon-asm",
                "--out",
                "refus",
                "--opt",
                "memoire=16",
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
            "dragon-bitmap",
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
fn dragon_conversions_are_repaired_and_report_losses() {
    let dir = work("convert");
    save_project(&dir.join("cpc.rsprite"), &cpc_project()).unwrap();
    let o = run(
        &dir,
        &[
            "convert",
            "cpc.rsprite",
            "dragon.rsprite",
            "--machine",
            "dragon",
            "--mode",
            "sw-pmode3-css0",
            "--repair",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let text = stdout(&o);
    assert!(text.contains("perte :"), "{text}");
    let o = run(&dir, &["validate", "dragon.rsprite"]);
    assert!(o.status.success(), "{o:?}");
    // Vers l'autre jeu de couleurs, un autre PMODE et d'autres machines.
    for (machine, mode) in [
        ("dragon", "sw-pmode3-css1"),
        ("dragon", "sw-pmode0-css0"),
        ("cpc", "sw-mode1"),
        ("zx-spectrum", "sw-attr8x8"),
        ("lynx", "sw-48k"),
    ] {
        let out = format!("{machine}-{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "convert",
                "dragon.rsprite",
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
