//! `sprite-cli` sur l'Exelvision EXL 100 (ADR-096) : profil listé,
//! création, validation, exports `exl100-bitmap` et `exl100-asm`, refus
//! d'une autre machine et d'une frame trop grande pour le programme
//! d'exemple, programme `exl100-basic` (ADR-097) et ses refus,
//! conversions réparées depuis et vers d'autres machines.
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
        .join("sprite-cli-exl100")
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
fn exl100_profile_new_validate_and_export() {
    let dir = work("export");
    let text = stdout(&run(&dir, &["profiles"]));
    assert!(
        text.contains("exl100") && text.contains("sw-graphic"),
        "{text}"
    );
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "exl100",
            "--mode",
            "sw-graphic",
            "--size",
            "13x9",
            "p.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(&dir, &["validate", "p.rsprite"]);
    assert!(o.status.success(), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "p.rsprite",
            "--format",
            "exl100-bitmap",
            "--out",
            "exb",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let exb = std::fs::read(dir.join("exb/Nouveau_projet_sprite1.exb")).unwrap();
    // En-tête 4 octets + 4 octets × 2 groupes × 9 lignes ; largeur 13 poids
    // fort d'abord.
    assert_eq!(exb.len(), 4 + 4 * 2 * 9);
    assert_eq!(&exb[..4], &[2, 9, 0, 13]);
    let o = run(
        &dir,
        &[
            "export",
            "p.rsprite",
            "--format",
            "exl100-asm",
            "--out",
            "asm",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    for f in [
        "exl100_draw.asm",
        "exemple.asm",
        "exemple.bin",
        "Nouveau_projet_exemple.exb",
    ] {
        assert!(dir.join("asm").join(f).exists(), "{f}");
    }
    let bin = std::fs::read(dir.join("asm/exemple.bin")).unwrap();
    assert!(bin.len() <= 768 && bin[0] == 0x06, "{}", bin.len());
    let manifest = std::fs::read_to_string(dir.join("asm/Nouveau_projet.manifest.txt")).unwrap();
    assert!(manifest.contains("CALL EXEC(50432)"), "{manifest}");
    assert!(manifest.contains("validé par émulateur"), "{manifest}");
    let src = std::fs::read_to_string(dir.join("asm/exemple.asm")).unwrap();
    assert!(
        src.contains("AORG >C500") && src.contains("BYTE >D7,>28"),
        "{src}"
    );
    // Frame de 64×64 : trop grande pour la RAM libre, pas d'exemple.
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "exl100",
            "--mode",
            "sw-graphic",
            "--size",
            "64x64",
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
            "exl100-asm",
            "--out",
            "grand",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    assert!(dir.join("grand/exl100_draw.asm").exists());
    assert!(!dir.join("grand/exemple.bin").exists());
    // Autre machine : exporteur refusé.
    save_project(&dir.join("cpc.rsprite"), &cpc_project()).unwrap();
    let o = run(
        &dir,
        &[
            "export",
            "cpc.rsprite",
            "--format",
            "exl100-bitmap",
            "--out",
            "cpc",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
}

/// `exl100-basic` (ADR-097) : programme `.bas` de lignes de 80 caractères
/// au plus, source du bloc, manifeste ; options `reserve`, `exemple` ;
/// refus d'une réserve invalide et d'une frame plus grande que le tampon.
#[test]
fn exl100_basic_program_and_refusals() {
    let dir = work("basic");
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "exl100",
            "--mode",
            "sw-graphic",
            "--size",
            "16x16",
            "p.rsprite",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let o = run(&dir, &["exporters", "p.rsprite"]);
    assert!(stdout(&o).contains("exl100-basic"), "{o:?}");
    let o = run(
        &dir,
        &[
            "export",
            "p.rsprite",
            "--format",
            "exl100-basic",
            "--out",
            "bas",
            "--opt",
            "exemple=non",
            "--opt",
            "reserve=1000",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let bas = std::fs::read_to_string(dir.join("bas/Nouveau_projet.bas")).unwrap();
    assert!(bas.lines().all(|l| l.len() <= 80), "{bas}");
    assert!(bas.contains("CALL POKE(50680,0):CALL EXEC(50681)"), "{bas}");
    assert!(
        sprite_formats::basic::exl100::tokenize(
            sprite_formats::basic::exl100::Dialect::ExelBasic,
            &bas
        )
        .is_ok()
    );
    let src = std::fs::read_to_string(dir.join("bas/Nouveau_projet_code.asm")).unwrap();
    assert!(
        src.contains("AORG >C500") && src.contains("STA @PRES"),
        "{src}"
    );
    let manifest = std::fs::read_to_string(dir.join("bas/Nouveau_projet.manifest.txt")).unwrap();
    assert!(manifest.contains("1000 octets de réserve"), "{manifest}");
    assert!(manifest.contains("validé par émulateur"), "{manifest}");
    // Réserve invalide.
    let o = run(
        &dir,
        &[
            "export",
            "p.rsprite",
            "--format",
            "exl100-basic",
            "--out",
            "x",
            "--opt",
            "reserve=9000",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    // ExelBASIC+ (ADR-098) : programme en >0FDD, manifeste propre ;
    // cartouche inconnue refusée.
    let o = run(
        &dir,
        &[
            "export",
            "p.rsprite",
            "--format",
            "exl100-basic",
            "--out",
            "plus",
            "--opt",
            "cartouche=basicplus",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    let plus = std::fs::read_to_string(dir.join("plus/Nouveau_projet.bas")).unwrap();
    assert!(
        sprite_formats::basic::exl100::tokenize(
            sprite_formats::basic::exl100::Dialect::ExelBasicPlus,
            &plus
        )
        .is_ok()
    );
    let manifest = std::fs::read_to_string(dir.join("plus/Nouveau_projet.manifest.txt")).unwrap();
    assert!(
        manifest.contains("ExelBASIC+")
            && manifest.contains(">0FDD")
            && manifest.contains("DCExel"),
        "{manifest}"
    );
    let o = run(
        &dir,
        &[
            "export",
            "p.rsprite",
            "--format",
            "exl100-basic",
            "--out",
            "y",
            "--opt",
            "cartouche=exeldos",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("basicplus"),
        "{o:?}"
    );
    // 8×129 : 520 octets, tampon de 519.
    let o = run(
        &dir,
        &[
            "new",
            "--machine",
            "exl100",
            "--mode",
            "sw-graphic",
            "--size",
            "8x129",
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
            "exl100-basic",
            "--out",
            "g",
        ],
    );
    assert!(!o.status.success(), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("519") && err.contains("1 de trop"), "{err}");
}

#[test]
fn exl100_conversions_are_repaired_and_report_losses() {
    let dir = work("convert");
    save_project(&dir.join("cpc.rsprite"), &cpc_project()).unwrap();
    let o = run(
        &dir,
        &[
            "convert",
            "cpc.rsprite",
            "exl.rsprite",
            "--machine",
            "exl100",
            "--mode",
            "sw-graphic",
            "--repair",
        ],
    );
    assert!(o.status.success(), "{o:?}");
    assert!(stdout(&o).contains("perte :"), "{}", stdout(&o));
    let o = run(&dir, &["validate", "exl.rsprite"]);
    assert!(o.status.success(), "{o:?}");
    for (machine, mode) in [
        ("lynx", "sw-48k"),
        ("zx-spectrum", "sw-attr8x8"),
        ("msx1", "sw-graphic2"),
    ] {
        let out = format!("{machine}.rsprite");
        let o = run(
            &dir,
            &[
                "convert",
                "exl.rsprite",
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
