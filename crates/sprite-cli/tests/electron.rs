//! `sprite-cli` sur l'Acorn Electron (ADR-090) : profil listé, création,
//! validation, exports `electron-bitmap`, `electron-asm` (option
//! `memoire`, refus d'un exemple trop grand avec le Plus 3), conversions
//! réparées depuis et vers d'autres machines avec pertes signalées ;
//! programme `electron-basic` (ADR-091).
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
        .join("sprite-cli-electron")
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
fn electron_profile_new_validate_and_export() {
    let dir = work("export");
    let text = stdout(&run(&dir, &["profiles"]));
    assert!(
        text.contains("electron") && text.contains("sw-mode0") && text.contains("sw-mode5"),
        "{text}"
    );
    // (mode, longueur du .elk d'une frame 13×9, début de l'en-tête)
    for (mode, len, header) in [
        // P = 4 : 4 blocs de L = 4 octets, 9 lignes × 2L.
        ("sw-mode1", 15 + 4 * 9 * 8, [9u8, 0, 4, 4, 15, 0]),
        // P = 8 : L = 2 pour s < 4, 3 ensuite.
        (
            "sw-mode0",
            27 + 9 * 2 * (4 * 2 + 4 * 3),
            [9, 0, 8, 2, 27, 0],
        ),
        // P = 2 : L = 7 pour les deux décalages.
        ("sw-mode2", 9 + 2 * 9 * 14, [9, 0, 2, 7, 9, 0]),
    ] {
        let file = format!("{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "new",
                "--machine",
                "electron",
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
        let out = format!("elk-{mode}");
        let o = run(
            &dir,
            &[
                "export",
                &file,
                "--format",
                "electron-bitmap",
                "--out",
                &out,
            ],
        );
        assert!(o.status.success(), "{o:?}");
        let elk = std::fs::read(dir.join(&out).join("Nouveau_projet_sprite1.elk")).unwrap();
        assert_eq!(elk.len(), len, "{mode}");
        assert_eq!(&elk[..6], &header, "{mode}");
        for memory in ["cassette", "plus3"] {
            let out = format!("asm-{mode}-{memory}");
            let opt = format!("memoire={memory}");
            let o = run(
                &dir,
                &[
                    "export",
                    &file,
                    "--format",
                    "electron-asm",
                    "--out",
                    &out,
                    "--opt",
                    &opt,
                ],
            );
            assert!(o.status.success(), "{o:?}");
            for f in [
                "electron_draw.s",
                "exemple.s",
                "exemple.uef",
                "Nouveau_projet_exemple.elk",
            ] {
                assert!(dir.join(&out).join(f).exists(), "{f}");
            }
            let manifest =
                std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.manifest.txt"))
                    .unwrap();
            assert!(manifest.contains("*RUN EXEMPLE"), "{manifest}");
            assert!(manifest.contains("validé par émulateur"), "{manifest}");
            assert_eq!(
                manifest.contains("*TAPE puis *RUN"),
                memory == "plus3",
                "{manifest}"
            );
            let org = if memory == "plus3" { "&1D00" } else { "&0E00" };
            assert!(
                manifest.contains(&format!("chargés de {org}")),
                "{manifest}"
            );
        }
        // Mémoire inconnue : refus.
        let o = run(
            &dir,
            &[
                "export",
                &file,
                "--format",
                "electron-asm",
                "--out",
                "refus",
                "--opt",
                "memoire=64",
            ],
        );
        assert!(!o.status.success(), "{o:?}");
    }
    // Frame trop grande sous l'écran du mode 1 avec le Plus 3 : routine
    // seule, pas de cassette, piste memoire=cassette dans le manifeste.
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "electron",
            "--mode",
            "sw-mode1",
            "--size",
            "40x64",
            "grand.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "grand.rsprite",
            "--format",
            "electron-asm",
            "--out",
            "grand",
            "--opt",
            "memoire=plus3",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    assert!(dir.join("grand/electron_draw.s").exists());
    assert!(!dir.join("grand/exemple.uef").exists());
    let manifest = std::fs::read_to_string(dir.join("grand/Nouveau_projet.manifest.txt")).unwrap();
    assert!(manifest.contains("memoire=cassette"), "{manifest}");
    // Autre machine : exporteur refusé.
    save_project(&dir.join("cpc.rsprite"), &cpc_project()).unwrap();
    let o = run(
        &dir,
        &[
            "export",
            "cpc.rsprite",
            "--format",
            "electron-bitmap",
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
fn electron_conversions_are_repaired_and_report_losses() {
    let dir = work("convert");
    save_project(&dir.join("cpc.rsprite"), &cpc_project()).unwrap();
    let o = run(
        &dir,
        &[
            "convert",
            "cpc.rsprite",
            "electron.rsprite",
            "--machine",
            "electron",
            "--mode",
            "sw-mode1",
            "--repair",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let text = stdout(&o);
    assert!(text.contains("perte :"), "{text}");
    let o = run(&dir, &["validate", "electron.rsprite"]);
    assert!(o.status.success(), "{o:?}");
    for (machine, mode) in [
        ("electron", "sw-mode2"),
        ("electron", "sw-mode0"),
        ("cpc", "sw-mode1"),
        ("dragon", "sw-pmode3-css0"),
        ("zx-spectrum", "sw-attr8x8"),
    ] {
        let out = format!("{machine}-{mode}.rsprite");
        let o = run(
            &dir,
            &[
                "convert",
                "electron.rsprite",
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

/// `electron-basic` (ADR-091) : programme `.bas`, cassette `.uef` du
/// programme tokenisé et source du bloc ; options `memoire` et `nom` ;
/// refus d'un projet trop grand avec le Plus 3 et d'un nom invalide.
#[test]
fn electron_basic_program_and_cassette() {
    let dir = work("basic");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "electron",
            "--mode",
            "sw-mode5",
            "--size",
            "13x9",
            "m5.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(&dir, &["exporters", "m5.rsprite"]);
    assert!(stdout(&o).contains("electron-basic"), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "m5.rsprite",
            "--format",
            "electron-basic",
            "--out",
            "bas",
            "--opt",
            "nom=DEMO5",
            "--opt",
            "memoire=plus3",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let bas = std::fs::read_to_string(dir.join("bas/Nouveau_projet.bas")).unwrap();
    assert!(bas.contains("\n50 MODE 5\n"), "{bas}");
    assert!(bas.contains("IF &5800-TOP<"), "{bas}");
    assert!(bas.lines().all(|l| l.len() <= 238));
    let uef = std::fs::read(dir.join("bas/Nouveau_projet.uef")).unwrap();
    let tape = sprite_formats::native::electron::read_uef(&uef).unwrap();
    assert_eq!((tape.name.as_str(), tape.load), ("DEMO5", 0xFFFF_1D00));
    assert_eq!(
        tape.data,
        sprite_formats::basic::electron::tokenize(&bas).unwrap()
    );
    assert!(dir.join("bas/electron_bas.s").exists());
    let manifest = std::fs::read_to_string(dir.join("bas/Nouveau_projet.manifest.txt")).unwrap();
    assert!(manifest.contains("CHAIN \"DEMO5\""), "{manifest}");
    assert!(manifest.contains("validé par émulateur"), "{manifest}");
    // Nom invalide ; mode 1 de 40×64 avec le Plus 3 : refus.
    let o = run(
        &dir,
        &[
            "export",
            "m5.rsprite",
            "--format",
            "electron-basic",
            "--out",
            "x",
            "--opt",
            "nom=demo",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "electron",
            "--mode",
            "sw-mode1",
            "--size",
            "40x64",
            "grand.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "grand.rsprite",
            "--format",
            "electron-basic",
            "--out",
            "y",
            "--opt",
            "memoire=plus3",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("mémoire insuffisante"), "{err}");
}
