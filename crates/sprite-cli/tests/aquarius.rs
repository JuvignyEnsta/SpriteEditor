//! `sprite-cli` sur le Mattel Aquarius (ADR-099) : profil listé, création,
//! validation (taille en cellules de 8×8), exports `aquarius-blocks` et
//! `aquarius-asm` (cassette `.caq` relue), `aquarius-basic` (ADR-100),
//! option `memoire`, refus d'un
//! projet non conforme, conversion depuis l'Alice avec réparation.
//!
//! Le binaire est lancé avec `--lang fr` et un `XDG_CONFIG_HOME` propre au
//! test (la configuration de l'utilisateur n'est jamais lue).

// Fonctions d'aide des tests : un échec d'E/S doit faire échouer le test.
#![allow(clippy::unwrap_used)]

use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::native::aquarius::{launcher, read_caq};
use sprite_formats::project_file::save_project;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sprite-cli-aquarius")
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

fn project(machine: &str, mode: &str, size: Size, f: impl Fn(i32, i32) -> Option<u32>) -> Project {
    let (_, m) = find_mode(machine, mode).unwrap();
    let mut p = Project::new("v", machine, mode, default_palette(m), size, 0).unwrap();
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
fn aquarius_profile_new_validate_and_export() {
    let dir = work("export");
    let text = stdout(&run(&dir, &["profiles"]));
    assert!(
        text.contains("aquarius") && text.contains("Mattel Aquarius"),
        "{text}"
    );
    // Taille hors cellule refusée.
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "aquarius",
            "--mode",
            "sw-blocks",
            "--size",
            "12x8",
            "x.rsprite",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "aquarius",
            "--mode",
            "sw-blocks",
            "--size",
            "16x16",
            "a.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    assert!(run(&dir, &["validate", "a.rsprite"]).status.success());
    let o = run(
        &dir,
        &[
            "export",
            "a.rsprite",
            "--format",
            "aquarius-blocks",
            "--out",
            "blocs",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let aqf = std::fs::read(dir.join("blocs/Nouveau_projet_sprite1.aqf")).unwrap();
    assert_eq!(aqf.len(), 2 + 2 * 4);
    let o = run(
        &dir,
        &[
            "export",
            "a.rsprite",
            "--format",
            "aquarius-asm",
            "--out",
            "asm",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    for f in [
        "aquarius_sprite.asm",
        "exemple.asm",
        "Nouveau_projet_exemple.aqf",
    ] {
        assert!(dir.join("asm").join(f).exists(), "{f}");
    }
    let tape = read_caq(&std::fs::read(dir.join("asm/exemple.caq")).unwrap()).unwrap();
    assert_eq!(tape.name, "SPRITE");
    assert!(tape.data.starts_with(&launcher()));
    let manifest = std::fs::read_to_string(dir.join("asm/Nouveau_projet.manifest.txt")).unwrap();
    assert!(manifest.contains("CLOAD\"SPRITE\""), "{manifest}");
    assert!(manifest.contains("validé par émulateur"), "{manifest}");
    // Option memoire invalide : refusée.
    let o = run(
        &dir,
        &[
            "export",
            "a.rsprite",
            "--format",
            "aquarius-asm",
            "--opt",
            "memoire=16",
            "--out",
            "m",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    // Non conforme (bloc coupé en deux couleurs) : refusé.
    let bad = project("aquarius", "sw-blocks", Size::new(8, 8), |x, y| {
        Some(if x < 4 && y == 4 { 7 } else { 1 })
    });
    save_project(&dir.join("bad.rsprite"), &bad).unwrap();
    assert!(!run(&dir, &["validate", "bad.rsprite"]).status.success());
    let o = run(
        &dir,
        &[
            "export",
            "bad.rsprite",
            "--format",
            "aquarius-asm",
            "--out",
            "bad",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    assert!(!dir.join("bad/exemple.caq").exists());
}

/// Programme BASIC (`aquarius-basic`, ADR-100) : texte et cassette,
/// options `memoire` et `nom`, refus d'un projet trop grand pour 4 Ko.
#[test]
fn aquarius_basic_program_from_the_cli() {
    let dir = work("basic");
    let p = project("aquarius", "sw-blocks", Size::new(16, 8), |x, _| {
        (x < 8).then_some(3)
    });
    save_project(&dir.join("p.rsprite"), &p).unwrap();
    let o = run(
        &dir,
        &[
            "export",
            "p.rsprite",
            "--format",
            "aquarius-basic",
            "--opt",
            "nom=DEMO",
            "--out",
            "bas",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let text = std::fs::read_to_string(dir.join("bas/v.bas")).unwrap();
    assert!(text.lines().all(|l| l.len() <= 72), "{text}");
    assert!(text.contains("CLEAR 50,"), "{text}");
    let tape = read_caq(&std::fs::read(dir.join("bas/v.caq")).unwrap()).unwrap();
    assert_eq!(tape.name, "DEMO");
    let manifest = std::fs::read_to_string(dir.join("bas/v.manifest.txt")).unwrap();
    assert!(manifest.contains("CLOAD\"DEMO\""), "{manifest}");
    assert!(manifest.contains("validé par émulateur"), "{manifest}");
    // Plein écran : refusé avec 4 Ko, accepté avec 20 Ko.
    let big = project("aquarius", "sw-blocks", Size::new(320, 192), |x, y| {
        Some(((x / 8 + y / 8) % 16) as u32)
    });
    save_project(&dir.join("big.rsprite"), &big).unwrap();
    let o = run(
        &dir,
        &[
            "export",
            "big.rsprite",
            "--format",
            "aquarius-basic",
            "--out",
            "b4",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("memoire=8"),
        "{o:?}"
    );
    let o = run(
        &dir,
        &[
            "export",
            "big.rsprite",
            "--format",
            "aquarius-basic",
            "--opt",
            "memoire=20",
            "--out",
            "b20",
        ],
    );
    assert!(o.status.success(), "{o:?}");
}

#[test]
fn projects_convert_to_the_aquarius_with_assisted_repair() {
    let dir = work("convert");
    let a = project("alice", "sw-bichrome", Size::new(8, 10), |x, y| {
        Some(if (x + y) % 3 == 0 { 1 } else { 6 })
    });
    save_project(&dir.join("a.rsprite"), &a).unwrap();
    let o = run(
        &dir,
        &[
            "convert",
            "a.rsprite",
            "q.rsprite",
            "--machine",
            "aquarius",
            "--mode",
            "sw-blocks",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    // Sans réparation : blocs non unis signalés.
    assert!(!run(&dir, &["validate", "q.rsprite"]).status.success());
    let o = run(
        &dir,
        &[
            "convert",
            "a.rsprite",
            "q.rsprite",
            "--machine",
            "aquarius",
            "--mode",
            "sw-blocks",
            "--repair",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    assert!(stdout(&o).contains("perte"), "{}", stdout(&o));
    assert!(run(&dir, &["validate", "q.rsprite"]).status.success());
}
