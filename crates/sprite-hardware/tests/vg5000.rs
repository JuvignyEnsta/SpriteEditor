//! Philips VG 5000 (ADR-094) : EF9345 en 40 colonnes, comme les Matra
//! Alice ; sprites en caractères redéfinis, modes bichrome (cellules 8×10,
//! 2 couleurs) et quadrichrome (cellules 4×10 de points doubles,
//! 4 couleurs). Tests positifs et négatifs des règles par cellule, du
//! budget de caractères sur toutes les frames, des tailles, accès au
//! circuit et état du BASIC, et conversions (Alice ↔ VG 5000 sans perte).

// Fichier de test : unwrap autorisé (CLAUDE.md §4).
#![allow(clippy::unwrap_used)]

use sprite_core::{FrameRef, Ink, Project, Size, SpriteRef, Transparency};
use sprite_hardware::catalog::find_machine;
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::find_mode;
use sprite_hardware::model::{ColorModel, Constraint, PixelAspect, default_palette};
use sprite_hardware::profiles::vg5000;
use sprite_hardware::validate::validate_project;

fn fr(frame: usize) -> FrameRef {
    SpriteRef::new(0, 0).anim(0).frame(frame)
}

fn project(machine: &str, mode_id: &str, size: Size) -> Project {
    let (_, m) = find_mode(machine, mode_id).unwrap();
    Project::new("t", machine, mode_id, default_palette(m), size, 0).unwrap()
}

fn paint(p: &mut Project, frame: usize, f: impl Fn(i32, i32) -> Option<u32>) {
    let size = p.sheets[0].sprites[0].size;
    let fm = p.frame_mut(fr(frame)).unwrap();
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

/// Cellule bichrome toute différente : les 10 premiers points portent les
/// bits de `n + 1`.
fn distinct_cells(x: i32, y: i32, salt: u32) -> Option<u32> {
    let n = (x / 8 + 40 * (y / 10)) as u32 + salt;
    let k = (x % 8 + 8 * (y % 10)) as u32;
    Some(u32::from(k > 0 && k < 11 && ((n + 1) >> (k - 1)) & 1 == 1) * 6 + 1)
}

#[test]
fn profile_is_listed_with_the_two_alice_modes() {
    let m = find_machine("vg5000").unwrap();
    assert_eq!(m.modes.len(), 2);
    for (id, screen, aspect, cell, colours, max) in [
        (
            "sw-bichrome",
            (320, 240),
            PixelAspect::SQUARE,
            (8, 10),
            2,
            300,
        ),
        (
            "sw-quadrichrome",
            (160, 240),
            PixelAspect::WIDE,
            (4, 10),
            4,
            400,
        ),
    ] {
        let (_, mode) = find_mode("vg5000", id).unwrap();
        let (_, alice) = find_mode("alice", id).unwrap();
        assert_eq!(mode.transparency, Transparency::Mask, "{id}");
        assert_eq!(mode.screen, Some(Size::new(screen.0, screen.1)), "{id}");
        assert_eq!(mode.pixel_aspect, aspect, "{id}");
        assert_eq!(mode.grid, Size::new(cell.0, cell.1), "{id}");
        let ColorModel::Indexed { max_entries, .. } = mode.color else {
            panic!("{id}");
        };
        assert_eq!(max_entries, 8, "{id}");
        assert!(mode.constraints.contains(&Constraint::ColorsPerBlock {
            block: Size::new(cell.0, cell.1),
            max: colours
        }));
        assert!(mode.constraints.iter().any(|c| matches!(
            c,
            Constraint::Ef9345Characters { max: m, .. } if *m == max
        )));
        // Même circuit, mêmes blocs libres : mêmes règles que l'Alice.
        assert_eq!(mode.constraints, alice.constraints, "{id}");
        assert_eq!(
            vg5000::sets_of(id),
            sprite_hardware::profiles::alice::sets_of(id)
        );
    }
    assert!(find_mode("vg5000", "sw-80col").is_none());
}

#[test]
fn registers_and_ports_follow_mame_and_the_rom() {
    // MAME 0.264 vg5k.cpp : adresse en $8F, donnée en $CF ; ROM 1.1 :
    // $20 + r, $28 + r pour lancer la commande.
    assert_eq!((vg5000::ADDRESS_PORT, vg5000::DATA_PORT), (0x8F, 0xCF));
    assert_eq!((vg5000::REGISTER, vg5000::EXECUTE), (0x20, 0x28));
    // Codes longs (bit 7 de PAT à 0), curseur éteint (bit 6 de MAT à 0),
    // marge du BASIC conservée.
    assert_eq!(vg5000::SPRITE_PAT, 0x77);
    assert_eq!(vg5000::SPRITE_MAT, 0x2E);
    assert_eq!(vg5000::basic::MAT & 0x07, vg5000::SPRITE_MAT & 0x07);
}

#[test]
fn compliant_cells_are_accepted_and_others_refused() {
    let mut p = project("vg5000", "sw-bichrome", Size::new(16, 20));
    paint(&mut p, 0, |x, y| match (x / 8, y / 10) {
        (0, 0) => Some(if (x + y) % 2 == 0 { 0 } else { 7 }),
        (1, 0) => None,
        (0, 1) => Some(5),
        _ => Some(if x % 3 == 0 { 2 } else { 3 }),
    });
    assert!(codes(&p).is_empty(), "{:?}", codes(&p));
    let mut q = project("vg5000", "sw-quadrichrome", Size::new(8, 10));
    paint(&mut q, 0, |x, y| {
        Some([1, 3, 4, 6][((x + y) % 4) as usize] + u32::from(x >= 4))
    });
    assert!(codes(&q).is_empty(), "{:?}", codes(&q));
    // Trois couleurs (bichrome), cinq (quadrichrome), cellule partielle,
    // taille hors cellule.
    let mut three = project("vg5000", "sw-bichrome", Size::new(8, 10));
    paint(&mut three, 0, |x, _| Some(x as u32 % 3));
    assert!(codes(&three).contains(&"block.colors"));
    let mut five = project("vg5000", "sw-quadrichrome", Size::new(4, 10));
    paint(&mut five, 0, |x, y| Some(((x + y) % 5) as u32));
    assert!(codes(&five).contains(&"block.colors"));
    let mut partial = project("vg5000", "sw-bichrome", Size::new(8, 10));
    paint(&mut partial, 0, |x, _| (x > 0).then_some(1));
    assert!(codes(&partial).contains(&"block.mask"));
    let size = project("vg5000", "sw-bichrome", Size::new(16, 16));
    assert!(codes(&size).contains(&"sprite.size"));
}

#[test]
fn the_character_budget_counts_every_frame() {
    let mut p = project("vg5000", "sw-bichrome", Size::new(320, 100));
    paint(&mut p, 0, |x, y| distinct_cells(x, y, 0));
    assert!(codes(&p).contains(&"ef9345.characters"), "{:?}", codes(&p));
    let mut q = project("vg5000", "sw-bichrome", Size::new(160, 80));
    paint(&mut q, 0, |x, y| distinct_cells(x, y, 0));
    assert!(codes(&q).is_empty(), "{:?}", codes(&q));
    let copy = q.frame(fr(0)).unwrap().clone();
    q.sheets[0].sprites[0].animations[0].frames.push(copy);
    paint(&mut q, 1, |x, y| distinct_cells(x, y, 500));
    assert!(codes(&q).contains(&"ef9345.characters"), "{:?}", codes(&q));
}

#[test]
fn alice_and_vg5000_convert_without_loss() {
    for mode in ["sw-bichrome", "sw-quadrichrome"] {
        let mut a = project("alice", mode, Size::new(8, 10));
        paint(&mut a, 0, |x, y| Some(((x + y) % 2) as u32 * 5 + 1));
        let c = convert_project(&a, "vg5000", mode, ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{mode}");
        assert!(c.losses.is_empty(), "{mode} : {:?}", c.losses);
        // Mêmes couleurs matérielles point par point (la conversion peut
        // renuméroter la palette).
        let colours = |p: &Project| -> Vec<_> {
            let f = p.frame(fr(0)).unwrap();
            Size::new(8, 10)
                .rect()
                .points()
                .map(|pt| p.palettes[0].entries[f.pixels.get(pt).unwrap() as usize])
                .collect()
        };
        assert_eq!(colours(&c.project), colours(&a), "{mode}");
        let back =
            convert_project(&c.project, "alice", mode, ConversionOptions::default()).unwrap();
        assert!(back.losses.is_empty(), "{mode}");
    }
}
