//! Coleco ADAM (TMS9928A, ADR-078) : règle des segments de 8×1 du Graphic
//! II (positive et négative), code 0 transparent exclu, alignement,
//! réparation, conversions depuis d'autres machines, modes matériels
//! partagés avec le MSX1.

// Fichier de test : unwrap autorisé (CLAUDE.md §4).
#![allow(clippy::unwrap_used)]

use sprite_core::{FrameRef, HwColor, Ink, Point, Project, Rect, Size, SpriteRef, Transparency};
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::model::{default_fill, default_palette};
use sprite_hardware::repair::repair_frame;
use sprite_hardware::validate::validate_project;
use sprite_hardware::{ColorContext, find_mode};

fn fr() -> FrameRef {
    SpriteRef::new(0, 0).anim(0).frame(0)
}

fn g2(size: Size) -> Project {
    let (_, m) = find_mode("coleco-adam", "sw-graphic2").unwrap();
    Project::new(
        "t",
        "coleco-adam",
        "sw-graphic2",
        default_palette(m),
        size,
        0,
    )
    .unwrap()
}

/// Peint le code `code` (1–15 ; palette imposée : index = code − 1).
fn paint(p: &mut Project, x: i32, y: i32, code: u32) {
    p.frame_mut(fr())
        .unwrap()
        .paint(Point::new(x, y), Ink::Color(code - 1), Transparency::Mask);
}

fn block_errors(p: &Project) -> Vec<Option<Rect>> {
    validate_project(p)
        .diagnostics
        .into_iter()
        .filter(|d| d.code == "block.colors")
        .map(|d| d.location.region)
        .collect()
}

#[test]
fn two_colours_per_8x1_segment() {
    let mut p = g2(Size::new(16, 2));
    // Ligne 0 : segment 0 blanc + rouge, segment 1 vert ; ligne 1 : trois
    // couleurs mais une par segment de 8×1 et deux au plus par segment.
    for x in 0..16 {
        paint(
            &mut p,
            x,
            0,
            if x < 3 {
                6
            } else if x < 8 {
                15
            } else {
                2
            },
        );
        paint(
            &mut p,
            x,
            1,
            if x < 8 {
                4
            } else if x % 2 == 0 {
                11
            } else {
                1
            },
        );
    }
    assert!(block_errors(&p).is_empty(), "{:?}", block_errors(&p));
    assert!(!validate_project(&p).has_errors());
    // Une troisième couleur dans le segment (0, 0) : seul ce segment est
    // refusé (la cellule 8×8 n'est pas l'unité, contrairement au Spectrum).
    paint(&mut p, 7, 0, 13);
    assert_eq!(block_errors(&p), vec![Some(Rect::new(0, 0, 8, 1))]);
    // Une couleur différente sur la ligne du dessous ne compte pas.
    let mut q = g2(Size::new(8, 2));
    for x in 0..8 {
        paint(&mut q, x, 0, if x < 4 { 6 } else { 15 });
        paint(&mut q, x, 1, if x < 4 { 2 } else { 3 });
    }
    assert!(block_errors(&q).is_empty());
}

#[test]
fn transparent_pixels_do_not_count_in_a_segment() {
    let mut p = g2(Size::new(8, 1));
    for x in 0..8 {
        paint(&mut p, x, 0, [6, 15, 2][x as usize % 3]);
    }
    assert_eq!(block_errors(&p).len(), 1);
    // Les pixels de la troisième couleur deviennent transparents (masque).
    for x in [2, 5] {
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(x, 0), Ink::Erase, Transparency::Mask);
    }
    assert!(block_errors(&p).is_empty());
}

#[test]
fn colour_code_0_is_not_offered_and_width_is_a_multiple_of_8() {
    let (_, mode) = find_mode("coleco-adam", "sw-graphic2").unwrap();
    assert!(!mode.color.physical().contains(HwColor(0)));
    assert_eq!(mode.default_palette.len(), 15);
    assert_eq!(mode.transparency, Transparency::Mask);
    // Palette modifiée vers le code 0 : refusée.
    let mut p = g2(Size::new(8, 8));
    p.palettes[0].entries[0] = HwColor(0);
    assert!(validate_project(&p).has_errors());
    // Largeur non multiple de 8 : taille refusée.
    assert!(!mode.size_rule.accepts(Size::new(12, 8)));
    assert!(mode.size_rule.accepts(Size::new(256, 192)));
    assert!(!mode.size_rule.accepts(Size::new(256, 200)));
}

#[test]
fn repair_is_explicit_and_leaves_the_frame_untouched() {
    let (_, mode) = find_mode("coleco-adam", "sw-graphic2").unwrap();
    let mut p = g2(Size::new(8, 2));
    for x in 0..8 {
        paint(&mut p, x, 0, [6, 15, 2, 15][x as usize % 4]);
        paint(&mut p, x, 1, 4);
    }
    assert_eq!(block_errors(&p).len(), 1);
    let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
    let before = p.frame(fr()).unwrap().clone();
    let out = repair_frame(mode, &ctx, &before).unwrap();
    assert!(out.changed > 0 && !out.actions.is_empty());
    // La réparation est proposée, pas appliquée : la frame d'origine est
    // intacte (l'application passe par l'historique, donc annulable).
    assert_eq!(p.frame(fr()).unwrap(), &before);
    *p.frame_mut(fr()).unwrap() = out.frame;
    assert!(!validate_project(&p).has_errors());
}

#[test]
fn conversions_from_other_machines_are_repaired() {
    let sources = [
        ("pc-modern", "rgba32"),
        ("thomson-mo5", "sw-attr8x1"),
        ("zx-spectrum", "sw-attr8x8"),
        ("msx1", "hw-sprite"),
        ("coleco-adam", "hw-composite"),
    ];
    for (machine, mode_id) in sources {
        let (_, m) = find_mode(machine, mode_id).unwrap();
        let p = Project::new(
            "src",
            machine,
            mode_id,
            default_palette(m),
            Size::new(16, 16),
            default_fill(m),
        )
        .unwrap();
        let c = convert_project(
            &p,
            "coleco-adam",
            "sw-graphic2",
            ConversionOptions {
                repair_blocks: true,
            },
        )
        .unwrap();
        assert_eq!(c.project.machine, "coleco-adam");
        assert_eq!(c.project.mode, "sw-graphic2");
        assert!(
            !c.report.has_errors(),
            "{machine}/{mode_id} : {:?}",
            c.report.diagnostics
        );
    }
}

#[test]
fn hardware_modes_convert_losslessly_with_the_msx1_and_the_ti99() {
    for mode in ["hw-sprite", "hw-composite"] {
        let (_, m) = find_mode("msx1", mode).unwrap();
        let p = Project::new(
            "src",
            "msx1",
            mode,
            default_palette(m),
            Size::new(16, 16),
            0,
        )
        .unwrap();
        let adam = convert_project(&p, "coleco-adam", mode, ConversionOptions::default()).unwrap();
        assert!(!adam.report.has_errors());
        let ti = convert_project(&adam.project, "ti99", mode, ConversionOptions::default())
            .unwrap()
            .project;
        let back = convert_project(&ti, "msx1", mode, ConversionOptions::default())
            .unwrap()
            .project;
        assert_eq!(back.sheets, p.sheets, "{mode}");
        assert_eq!(back.palettes, p.palettes, "{mode}");
    }
    // hw-composite → hw-sprite reste la conversion du TMS9918A (plan
    // retenu), pas celle d'un mode logiciel.
    let (_, m) = find_mode("coleco-adam", "hw-composite").unwrap();
    let p = Project::new(
        "src",
        "coleco-adam",
        "hw-composite",
        default_palette(m),
        Size::new(16, 16),
        0,
    )
    .unwrap();
    let c = convert_project(&p, "coleco-adam", "hw-sprite", ConversionOptions::default()).unwrap();
    assert!(!c.report.has_errors());
}
