//! `sprite-cli` sur le Philips VG 5000 (ADR-094) : profil listé, création,
//! validation (taille en cellules), exports `vg5000-chars` et `vg5000-asm`
//! (cassette `.k7` relue), refus d'un projet non conforme, programme
//! `vg5000-basic` (ADR-095), conversion depuis l'Alice.
//!
//! Le binaire est lancé avec `--lang fr` et un `XDG_CONFIG_HOME` propre au
//! test (la configuration de l'utilisateur n'est jamais lue).

// Fonctions d'aide des tests : un échec d'E/S doit faire échouer le test.
#![allow(clippy::unwrap_used)]

use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::native::vg5000::read_k7;
use sprite_formats::project_file::save_project;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sprite-cli-vg5000")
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
fn vg5000_profile_new_validate_and_export() {
    let dir = work("export");
    let text = stdout(&run(&dir, &["profiles"]));
    assert!(
        text.contains("vg5000") && text.contains("Philips VG 5000"),
        "{text}"
    );
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "vg5000",
            "--mode",
            "sw-bichrome",
            "--size",
            "16x16",
            "x.rsprite",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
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
                "vg5000",
                "--mode",
                mode,
                "--size",
                size,
                &file,
            ],
        );
        assert!(o.status.success(), "{o:?}");
        assert!(run(&dir, &["validate", &file]).status.success());
        let out = format!("chars-{mode}");
        let o = run(
            &dir,
            &["export", &file, "--format", "vg5000-chars", "--out", &out],
        );
        assert!(o.status.success(), "{o:?}");
        let vgf = std::fs::read(dir.join(&out).join("Nouveau_projet_sprite1.vgf")).unwrap();
        assert_eq!(vgf.len(), len, "{mode}");
        let vgc = std::fs::read(dir.join(&out).join("Nouveau_projet_car.vgc")).unwrap();
        assert_eq!((vgc.len() - 2) % 12, 0, "{mode}");
        let out = format!("asm-{mode}");
        let o = run(
            &dir,
            &["export", &file, "--format", "vg5000-asm", "--out", &out],
        );
        assert!(o.status.success(), "{o:?}");
        for f in [
            "vg5000_sprite.asm",
            "exemple.asm",
            "Nouveau_projet_exemple.vgc",
            "Nouveau_projet_exemple.vgf",
        ] {
            assert!(dir.join(&out).join(f).exists(), "{f}");
        }
        let tape = read_k7(&std::fs::read(dir.join(&out).join("exemple.k7")).unwrap()).unwrap();
        assert_eq!((tape.load, tape.name.as_str()), (0x5000, "SPRITE"));
        let manifest =
            std::fs::read_to_string(dir.join(&out).join("Nouveau_projet.manifest.txt")).unwrap();
        assert!(
            manifest.contains("CLOAD\"SPRITE\" puis CALL 20672"),
            "{manifest}"
        );
        assert!(manifest.contains("validé par émulateur"), "{manifest}");
    }
    // Non conforme (trois couleurs dans une cellule) : refusé.
    let bad = project("vg5000", "sw-bichrome", Size::new(8, 10), |x, _| {
        Some(x as u32 % 3)
    });
    save_project(&dir.join("bad.rsprite"), &bad).unwrap();
    assert!(!run(&dir, &["validate", "bad.rsprite"]).status.success());
    let o = run(
        &dir,
        &[
            "export",
            "bad.rsprite",
            "--format",
            "vg5000-asm",
            "--out",
            "bad",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    assert!(!dir.join("bad/exemple.k7").exists());
}

#[test]
fn alice_projects_convert_to_the_vg5000_without_loss() {
    let dir = work("convert");
    let a = project("alice", "sw-quadrichrome", Size::new(8, 10), |x, y| {
        Some(((x + y) % 4) as u32 + 1)
    });
    save_project(&dir.join("a.rsprite"), &a).unwrap();
    let o = run(
        &dir,
        &[
            "convert",
            "a.rsprite",
            "v.rsprite",
            "--machine",
            "vg5000",
            "--mode",
            "sw-quadrichrome",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    assert!(!stdout(&o).contains("perte :"), "{}", stdout(&o));
    assert!(run(&dir, &["validate", "v.rsprite"]).status.success());
    let o = run(
        &dir,
        &[
            "export",
            "v.rsprite",
            "--format",
            "vg5000-asm",
            "--out",
            "k7",
        ],
    );
    assert!(o.status.success(), "{o:?}");
}

/// `vg5000-basic` (ADR-095) : programme `.bas` et cassette `.k7` du
/// programme tokenisé ; options `memoire` et `nom` ; refus d'un nom
/// invalide et d'un projet trop grand pour 16 Ko (piste `memoire=32`).
#[test]
fn vg5000_basic_program_and_cassette() {
    let dir = work("basic");
    let p = project("vg5000", "sw-quadrichrome", Size::new(8, 20), |x, y| {
        Some(((x + y) % 4) as u32)
    });
    save_project(&dir.join("q.rsprite"), &p).unwrap();
    let o = run(&dir, &["exporters", "q.rsprite"]);
    assert!(stdout(&o).contains("vg5000-basic"), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "q.rsprite",
            "--format",
            "vg5000-basic",
            "--out",
            "bas",
            "--opt",
            "nom=DEMO4",
            "--opt",
            "memoire=32",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let bas = std::fs::read_to_string(dir.join("bas/v.bas")).unwrap();
    assert!(bas.contains("IF PEEK(18719)+256*PEEK(18720)<"), "{bas}");
    assert!(bas.contains("CLEAR 50,-"), "{bas}");
    assert!(bas.lines().all(|l| l.len() <= 129));
    let tape = read_k7(&std::fs::read(dir.join("bas/v.k7")).unwrap()).unwrap();
    assert_eq!((tape.name.as_str(), tape.file_type), ("DEMO4", b' '));
    assert_eq!(
        tape.data,
        sprite_formats::basic::vg5000::tokenize(&bas).unwrap()
    );
    assert!(dir.join("bas/v_bloc.asm").exists());
    let manifest = std::fs::read_to_string(dir.join("bas/v.manifest.txt")).unwrap();
    assert!(manifest.contains("CLOAD\"DEMO4\""), "{manifest}");
    assert!(manifest.contains("validé par émulateur"), "{manifest}");
    // Nom invalide : refus.
    let o = run(
        &dir,
        &[
            "export",
            "q.rsprite",
            "--format",
            "vg5000-basic",
            "--out",
            "x",
            "--opt",
            "nom=SPRITES",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    // 320×80 de 60 motifs, deux frames : trop grand pour 16 Ko.
    let mut big = project("vg5000", "sw-bichrome", Size::new(320, 80), |x, y| {
        let n = (x / 8 + 40 * (y / 10)) as u32 % 60;
        let k = (x % 8 + 8 * (y % 10)) as u32;
        Some(u32::from(k < 10 && (n >> k) & 1 == 1))
    });
    big.sheets[0].sprites[0].animations[0]
        .duplicate_frame(0)
        .unwrap();
    save_project(&dir.join("grand.rsprite"), &big).unwrap();
    let o = run(
        &dir,
        &[
            "export",
            "grand.rsprite",
            "--format",
            "vg5000-basic",
            "--out",
            "y",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("mémoire insuffisante") && err.contains("memoire=32"),
        "{err}"
    );
}
