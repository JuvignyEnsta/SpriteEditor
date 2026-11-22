//! Test d'intégration : créer → dessiner → animer → sauvegarder → recharger
//! → exporter → vérifier les métadonnées, pour un profil PC moderne et un
//! profil rétro contraint (ZX Spectrum), plus la non-régression d'une
//! conversion de machine.

// Fichier de test : les fonctions utilitaires (non marquées #[test]) peuvent
// aussi utiliser unwrap (CLAUDE.md §4 autorise unwrap dans les tests).
#![allow(clippy::unwrap_used)]

use sprite_core::tools::paint_points;
use sprite_core::tools::shapes::{circle_filled, line};
use sprite_core::{Edit, History, Ink, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::spectrum;
use sprite_formats::png_io::decode_png;
use sprite_formats::project_file::{load_project, save_project};
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::model::{default_fill, default_palette};
use sprite_hardware::validate::validate_project;
use sprite_hardware::{ColorContext, find_mode};

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("sprite-it-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn new_project(machine: &str, mode: &str, size: Size) -> Project {
    let (_, m) = find_mode(machine, mode).unwrap();
    Project::new(
        "Intégration",
        machine,
        mode,
        default_palette(m),
        size,
        default_fill(m),
    )
    .unwrap()
}

#[test]
fn spectrum_full_workflow() {
    let (_, mode) = find_mode("zx-spectrum", "sw-attr8x8").unwrap();
    let mut p = new_project("zx-spectrum", "sw-attr8x8", Size::new(16, 16));
    let mut h = History::default();
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);

    // Dessin : un disque jaune brillant, contour transparent.
    let before = p.frame(fr0).unwrap().clone();
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in Size::new(16, 16).rect().points() {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
        paint_points(
            f,
            circle_filled(Point::new(7, 7), 6),
            Ink::Color(14),
            mode.transparency,
        );
    }
    let after = p.frame(fr0).unwrap().clone();
    h.record(Edit::Frame {
        at: fr0,
        delta: sprite_core::FrameDelta::between(&before, &after).unwrap(),
    });

    // Animation : copie de la frame, décalée d'un pixel.
    let copy =
        sprite_core::tools::transform::shift(&after, 1, 0, false, mode.transparency).unwrap();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    p.sheets[0].sprites[0].animations[0].fps = 12.0;
    assert!(!validate_project(&p).has_errors());

    // Sauvegarde / rechargement sans perte.
    let dir = temp_dir("zx");
    let path = dir.join("heros.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    // Export natif et décodage inverse.
    let files = run_export(&back, "zx-linear", &ExportScope::Project).unwrap();
    let zxs = files.iter().find(|f| f.name.ends_with(".zxs")).unwrap();
    let per_frame = spectrum::encoded_len(Size::new(16, 16), true);
    assert_eq!(zxs.bytes.len(), 2 * per_frame);
    let ctx = ColorContext::for_sprite(mode, &back, &back.sheets[0].sprites[0]);
    let decoded = spectrum::decode_frame(&zxs.bytes[..per_frame], Size::new(16, 16), true).unwrap();
    let f0 = back.frame(fr0).unwrap();
    for pt in Size::new(16, 16).rect().points() {
        let d = decoded[(pt.y * 16 + pt.x) as usize];
        assert_eq!(d.is_some(), f0.is_opaque(pt, mode.transparency));
        if let Some(code) = d {
            assert_eq!(ctx.rgba(code as u32), ctx.rgba(f0.pixels.get(pt).unwrap()));
        }
    }

    // Atlas générique + métadonnées.
    let files = run_export(&back, "png-atlas", &ExportScope::Project).unwrap();
    let png = files.iter().find(|f| f.name.ends_with(".png")).unwrap();
    let img = decode_png(&png.bytes).unwrap();
    assert_eq!((img.size.width, img.size.height), (33, 16));
    let txt = String::from_utf8(
        files
            .iter()
            .find(|f| f.name.ends_with(".txt"))
            .unwrap()
            .bytes
            .clone(),
    )
    .unwrap();
    assert!(txt.contains("sprite1\tdéfaut\t1\t17\t0\t16\t16\t0\t0\t12\tboucle\tavant"));
    let json = String::from_utf8(
        files
            .iter()
            .find(|f| f.name.ends_with(".json"))
            .unwrap()
            .bytes
            .clone(),
    )
    .unwrap();
    assert!(json.contains("\"fps\": 12.0"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pc_modern_workflow_with_alpha() {
    let mut p = new_project("pc-modern", "rgba32", Size::new(8, 4));
    let fr = SpriteRef::new(0, 0).anim(0).frame(0);
    let f = p.frame_mut(fr).unwrap();
    paint_points(
        f,
        line(Point::new(0, 0), Point::new(7, 3)),
        Ink::Color(Rgba8::new(255, 0, 0, 128).to_u32()),
        Transparency::Alpha,
    );
    assert!(!validate_project(&p).has_errors());
    let files = run_export(&p, "pc-raw", &ExportScope::Project).unwrap();
    let raw = files.iter().find(|f| f.name.ends_with(".rgba")).unwrap();
    assert_eq!(raw.bytes.len(), 8 * 4 * 4);
    assert_eq!(&raw.bytes[0..4], &[255, 0, 0, 128]);
    // Pixel (0, 1) hors du segment : transparent (alpha nul).
    assert_eq!(&raw.bytes[32..36], &[0, 0, 0, 0]);
}

#[test]
fn conversion_non_regression_palette_and_transparency() {
    // CPC mode 0 → Spectrum : transparence par masque conservée, couleurs
    // ramenées à la palette Spectrum, réparation du color clash.
    let mut p = new_project("cpc", "sw-mode0", Size::new(16, 8));
    let fr = SpriteRef::new(0, 0).anim(0).frame(0);
    {
        let f = p.frame_mut(fr).unwrap();
        for pt in Size::new(16, 8).rect().points() {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
        for x in 1..16 {
            f.paint(Point::new(x, 3), Ink::Color(3), Transparency::Mask); // encre 3 = rouge vif (fw 6)
        }
    }
    let c = convert_project(
        &p,
        "zx-spectrum",
        "sw-attr8x8",
        ConversionOptions {
            repair_blocks: true,
        },
    )
    .unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    let f = c.project.frame(fr).unwrap();
    assert!(!f.is_opaque(Point::new(0, 0), Transparency::Mask));
    // Rouge vif CPC (FF0000) → rouge brillant Spectrum (index 10).
    assert_eq!(f.pixels.get(Point::new(5, 3)), Some(10));
    // Fond bleu CPC + trait rouge vif : mélange de luminosités Spectrum,
    // réparé vers la luminosité majoritaire (le bleu normal du fond).
    let mut q = new_project("cpc", "sw-mode0", Size::new(16, 8));
    for x in 0..16 {
        q.frame_mut(fr)
            .unwrap()
            .paint(Point::new(x, 3), Ink::Color(3), Transparency::Mask);
    }
    let c2 = convert_project(
        &q,
        "zx-spectrum",
        "sw-attr8x8",
        ConversionOptions {
            repair_blocks: true,
        },
    )
    .unwrap();
    assert!(!c2.report.has_errors());
    assert_eq!(
        c2.project.frame(fr).unwrap().pixels.get(Point::new(5, 3)),
        Some(1)
    );
    // Et le résultat est exportable nativement.
    assert!(run_export(&c.project, "zx-linear", &ExportScope::Project).is_ok());
}
