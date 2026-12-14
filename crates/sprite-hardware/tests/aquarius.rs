//! Mattel Aquarius et Aquarius II (ADR-099) : sprites en blocs
//! semi-graphiques (cellules 8×8 de 2×3 blocs, 2 couleurs parmi 16).
//! Tests positifs et négatifs des règles par cellule (couleurs, masque,
//! blocs unis), des tailles, de la réparation assistée et des conversions.

// Fichier de test : unwrap autorisé (CLAUDE.md §4).
#![allow(clippy::unwrap_used)]

use sprite_core::{FrameRef, Ink, Point, Project, Size, SpriteRef, Transparency};
use sprite_hardware::ColorContext;
use sprite_hardware::catalog::find_machine;
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::find_mode;
use sprite_hardware::model::{Constraint, PixelAspect, SizeRule, default_palette};
use sprite_hardware::profiles::aquarius::{self, MOSAIC};
use sprite_hardware::repair::repair_frame;
use sprite_hardware::validate::validate_project;

fn fr(frame: usize) -> FrameRef {
    SpriteRef::new(0, 0).anim(0).frame(frame)
}

fn project(size: Size) -> Project {
    let (_, m) = find_mode("aquarius", "sw-blocks").unwrap();
    Project::new("t", "aquarius", "sw-blocks", default_palette(m), size, 0).unwrap()
}

fn paint(p: &mut Project, f: impl Fn(i32, i32) -> Option<u32>) {
    let size = p.sheets[0].sprites[0].size;
    let fm = p.frame_mut(fr(0)).unwrap();
    for pt in size.rect().points() {
        fm.paint(
            pt,
            f(pt.x, pt.y).map_or(Ink::Erase, Ink::Color),
            Transparency::Mask,
        );
    }
}

fn codes(p: &Project) -> Vec<&'static str> {
    validate_project(p)
        .diagnostics
        .iter()
        .filter(|d| d.severity == sprite_hardware::Severity::Error)
        .map(|d| d.code)
        .collect()
}

/// Bloc (0 à 5) d'un point d'une cellule.
fn block(x: i32, y: i32) -> i32 {
    let row = match y % 8 {
        0..=2 => 0,
        3..=4 => 1,
        _ => 2,
    };
    row * 2 + i32::from(x % 8 >= 4)
}

#[test]
fn profile_has_one_block_mode() {
    let m = find_machine("aquarius").unwrap();
    assert_eq!(m.models.len(), 2);
    assert_eq!(m.modes.len(), 1);
    let (_, mode) = find_mode("aquarius", "sw-blocks").unwrap();
    assert_eq!(mode.pixel_aspect, PixelAspect { x: 12, y: 7 });
    assert_eq!(mode.transparency, Transparency::Mask);
    assert!(matches!(
        mode.size_rule,
        SizeRule::Cells { cell, max } if cell == Size::new(8, 8) && max == Size::new(320, 192)
    ));
    assert!(
        mode.constraints
            .iter()
            .any(|c| matches!(c, Constraint::Mosaic(l) if *l == MOSAIC))
    );
    assert_eq!(aquarius::PALETTE.len(), 16);
}

#[test]
fn uniform_blocks_with_two_colours_are_accepted() {
    let mut p = project(Size::new(16, 16));
    paint(&mut p, |x, y| match (x / 8, y / 8) {
        (0, 0) => Some(if block(x, y) % 2 == 0 { 7 } else { 1 }),
        (1, 0) => Some(15),
        (0, 1) => None,
        _ => Some(if block(x, y) == 5 { 2 } else { 0 }),
    });
    assert!(codes(&p).is_empty(), "{:?}", codes(&p));
}

#[test]
fn a_block_split_in_two_colours_is_refused_then_repaired() {
    let mut p = project(Size::new(8, 8));
    // Bloc du milieu à gauche (lignes 3 et 4) coupé : ligne 3 rouge, 4 blanche.
    paint(&mut p, |x, y| Some(if x < 4 && y == 4 { 7 } else { 1 }));
    assert_eq!(codes(&p), vec!["mosaic.block"]);
    let (_, mode) = find_mode("aquarius", "sw-blocks").unwrap();
    let sprite = &p.sheets[0].sprites[0];
    let ctx = ColorContext::for_sprite(mode, &p, sprite);
    let frame = &sprite.animations[0].frames[0];
    let out = repair_frame(mode, &ctx, frame).unwrap();
    // Couleur majoritaire du bloc (4 points rouges, 4 blancs : égalité →
    // plus petit code, rouge).
    assert_eq!(out.changed, 4);
    assert_eq!(out.frame.pixels.get(Point::new(0, 4)), Some(1));
    *p.frame_mut(fr(0)).unwrap() = out.frame;
    assert!(codes(&p).is_empty());
}

#[test]
fn three_colours_or_a_partial_mask_are_refused() {
    let mut p = project(Size::new(8, 8));
    paint(&mut p, |x, y| {
        Some(match block(x, y) {
            0 => 1,
            1 => 2,
            _ => 3,
        })
    });
    assert!(codes(&p).contains(&"block.colors"), "{:?}", codes(&p));
    let mut p = project(Size::new(8, 8));
    paint(&mut p, |x, _| if x < 4 { None } else { Some(4) });
    assert!(!codes(&p).is_empty());
}

#[test]
fn sizes_follow_the_cells_and_the_screen() {
    let (_, mode) = find_mode("aquarius", "sw-blocks").unwrap();
    assert!(
        Project::new(
            "t",
            "aquarius",
            "sw-blocks",
            default_palette(mode),
            Size::new(320, 192),
            0
        )
        .is_ok()
    );
    for bad in [
        Size::new(12, 8),
        Size::new(8, 10),
        Size::new(328, 8),
        Size::new(8, 200),
    ] {
        let refused =
            match Project::new("t", "aquarius", "sw-blocks", default_palette(mode), bad, 0) {
                Err(_) => true,
                Ok(p) => !codes(&p).is_empty(),
            };
        assert!(refused, "{bad:?}");
    }
}

#[test]
fn conversion_from_another_machine_fits_the_blocks() {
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
    for pt in Size::new(16, 16).rect().points() {
        p.frame_mut(fr(0)).unwrap().paint(
            pt,
            Ink::Color(((pt.x + pt.y) % 4) as u32),
            Transparency::Mask,
        );
    }
    let c = convert_project(
        &p,
        "aquarius",
        "sw-blocks",
        ConversionOptions {
            repair_blocks: true,
        },
    )
    .unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    assert!(!c.losses.is_empty());
    // Aquarius → PC moderne : rien à perdre.
    let mut a = project(Size::new(8, 8));
    paint(&mut a, |x, _| Some(if x < 4 { 1 } else { 6 }));
    let c = convert_project(&a, "pc-modern", "rgba32", ConversionOptions::default()).unwrap();
    assert!(!c.report.has_errors());
}
