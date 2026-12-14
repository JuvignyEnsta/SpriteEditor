//! Matra Alice 32 et Alice 90 (ADR-092) : EF9345 en 40 colonnes, sprites en
//! caractères redéfinis, modes bichrome (cellules 8×10, 2 couleurs) et
//! quadrichrome (cellules 4×10 de points doubles, 4 couleurs) ; tests
//! positifs et négatifs des règles par cellule, du budget de caractères sur
//! toutes les frames, des tailles, et conversions.

// Fichier de test : unwrap autorisé (CLAUDE.md §4).
#![allow(clippy::unwrap_used)]

use sprite_core::{FrameRef, HwColor, Ink, Point, Project, Size, SpriteRef, Transparency};
use sprite_hardware::catalog::find_machine;
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::ef9345::CellKind;
use sprite_hardware::find_mode;
use sprite_hardware::model::{ColorModel, Constraint, PixelAspect, default_palette};
use sprite_hardware::validate::validate_project;

fn fr(frame: usize) -> FrameRef {
    SpriteRef::new(0, 0).anim(0).frame(frame)
}

fn alice(mode_id: &str, size: Size) -> Project {
    let (_, m) = find_mode("alice", mode_id).unwrap();
    Project::new("t", "alice", mode_id, default_palette(m), size, 0).unwrap()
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

/// Cellule bichrome `n` (0 à 959) toute différente : les 10 premiers points
/// portent les bits de `n + 1` (0 = fond).
fn distinct_cells(x: i32, y: i32, salt: u32) -> Option<u32> {
    let n = (x / 8 + 40 * (y / 10)) as u32 + salt;
    let k = (x % 8 + 8 * (y % 10)) as u32;
    Some(u32::from(k > 0 && k < 11 && ((n + 1) >> (k - 1)) & 1 == 1) * 6 + 1)
}

#[test]
fn profile_is_listed_with_two_character_modes() {
    let m = find_machine("alice").unwrap();
    assert_eq!(m.models.len(), 2);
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
        let (_, mode) = find_mode("alice", id).unwrap();
        assert_eq!(mode.transparency, Transparency::Mask, "{id}");
        assert_eq!(mode.screen, Some(Size::new(screen.0, screen.1)), "{id}");
        assert_eq!(mode.pixel_aspect, aspect, "{id}");
        assert_eq!(mode.grid, Size::new(cell.0, cell.1), "{id}");
        let ColorModel::Indexed { max_entries, .. } = mode.color else {
            panic!("{id}");
        };
        assert_eq!(max_entries, 8, "{id}");
        assert_eq!(mode.default_palette, &[0, 1, 2, 3, 4, 5, 6, 7]);
        assert!(mode.constraints.contains(&Constraint::ColorsPerBlock {
            block: Size::new(cell.0, cell.1),
            max: colours
        }));
        assert!(mode.constraints.iter().any(|c| matches!(
            c,
            Constraint::Ef9345Characters { max: m, .. } if *m == max
        )));
        assert_eq!(mode.attribute_block(), Some(Size::new(cell.0, cell.1)));
    }
    // Ni 80 colonnes ni bitmap : l'EF9345 n'en a pas.
    assert!(find_mode("alice", "sw-80col").is_none());
}

#[test]
fn compliant_cells_are_accepted() {
    // 16×20 bichrome : deux couleurs par cellule, cellule transparente,
    // cellule unie ; 8 couleurs en tout.
    let mut p = alice("sw-bichrome", Size::new(16, 20));
    paint(&mut p, 0, |x, y| match (x / 8, y / 10) {
        (0, 0) => Some(if (x + y) % 2 == 0 { 0 } else { 7 }),
        (1, 0) => None,
        (0, 1) => Some(5),
        _ => Some(if x % 3 == 0 { 2 } else { 3 }),
    });
    assert!(codes(&p).is_empty(), "{:?}", codes(&p));
    // Quadrichrome : 4 couleurs par cellule de 4×10.
    let mut q = alice("sw-quadrichrome", Size::new(8, 10));
    paint(&mut q, 0, |x, y| {
        Some([1, 3, 4, 6][((x + y) % 4) as usize] + u32::from(x >= 4))
    });
    assert!(codes(&q).is_empty(), "{:?}", codes(&q));
}

#[test]
fn too_many_colours_in_a_cell_are_refused() {
    let mut p = alice("sw-bichrome", Size::new(8, 10));
    paint(&mut p, 0, |x, _| Some(x as u32 % 3));
    assert!(codes(&p).contains(&"block.colors"), "{:?}", codes(&p));
    let mut q = alice("sw-quadrichrome", Size::new(4, 10));
    paint(&mut q, 0, |x, y| Some(((x + y) % 5) as u32));
    assert!(codes(&q).contains(&"block.colors"), "{:?}", codes(&q));
    // Code au-delà des 8 couleurs.
    let mut r = alice("sw-bichrome", Size::new(8, 10));
    r.palettes[0].entries[1] = HwColor(8);
    paint(&mut r, 0, |_, _| Some(1));
    assert!(validate_project(&r).has_errors());
}

#[test]
fn partially_transparent_cells_are_refused() {
    let mut p = alice("sw-bichrome", Size::new(16, 10));
    paint(&mut p, 0, |x, y| (x != 3 || y != 4).then_some(1));
    assert!(codes(&p).contains(&"block.mask"), "{:?}", codes(&p));
    let mut q = alice("sw-quadrichrome", Size::new(4, 10));
    paint(&mut q, 0, |x, _| (x > 0).then_some(1));
    assert!(codes(&q).contains(&"block.mask"), "{:?}", codes(&q));
}

#[test]
fn sizes_are_whole_cells_up_to_the_screen() {
    let (_, b) = find_mode("alice", "sw-bichrome").unwrap();
    let (_, q) = find_mode("alice", "sw-quadrichrome").unwrap();
    for s in [Size::new(8, 10), Size::new(320, 240), Size::new(24, 30)] {
        assert!(b.size_rule.accepts(s), "{s:?}");
    }
    for s in [Size::new(16, 16), Size::new(12, 10), Size::new(328, 10)] {
        assert!(!b.size_rule.accepts(s), "{s:?}");
    }
    assert!(q.size_rule.accepts(Size::new(4, 10)));
    assert!(q.size_rule.accepts(Size::new(160, 240)));
    assert!(!q.size_rule.accepts(Size::new(6, 10)));
    assert!(!q.size_rule.accepts(Size::new(164, 10)));
    let p = alice("sw-bichrome", Size::new(16, 16));
    assert!(codes(&p).contains(&"sprite.size"), "{:?}", codes(&p));
}

#[test]
fn the_character_budget_counts_every_frame() {
    // 320×100 : 400 cellules différentes → plus de 300 caractères.
    let mut p = alice("sw-bichrome", Size::new(320, 100));
    paint(&mut p, 0, |x, y| distinct_cells(x, y, 0));
    assert!(codes(&p).contains(&"ef9345.characters"), "{:?}", codes(&p));
    // 160×80 : 160 cellules différentes, plus le caractère vide : accepté ;
    // une deuxième frame de 160 autres cellules dépasse 300.
    let mut q = alice("sw-bichrome", Size::new(160, 80));
    paint(&mut q, 0, |x, y| distinct_cells(x, y, 0));
    assert!(codes(&q).is_empty(), "{:?}", codes(&q));
    let copy = q.frame(fr(0)).unwrap().clone();
    q.sheets[0].sprites[0].animations[0].frames.push(copy);
    assert!(codes(&q).is_empty(), "frames identiques : {:?}", codes(&q));
    paint(&mut q, 1, |x, y| distinct_cells(x, y, 500));
    assert!(codes(&q).contains(&"ef9345.characters"), "{:?}", codes(&q));
    // Quadrichrome : 400 caractères ; 20×10 cellules différentes passent.
    let mut r = alice("sw-quadrichrome", Size::new(80, 100));
    paint(&mut r, 0, |x, y| {
        let n = (x / 4 + 20 * (y / 10)) as u32 + 1;
        let k = (x % 4 + 4 * (y % 10)) as u32;
        Some(if k < 9 && (n >> k) & 1 == 1 { 3 } else { 5 })
    });
    assert!(codes(&r).is_empty(), "{:?}", codes(&r));
}

#[test]
fn cell_kinds_match_the_ef9345() {
    assert_eq!(CellKind::Bichrome.cell(), Size::new(8, 10));
    assert_eq!(CellKind::Quadrichrome.cell(), Size::new(4, 10));
    assert_eq!(CellKind::Quadrichrome.colours(), 4);
}

#[test]
fn conversion_from_another_machine_fits_the_cells() {
    // Electron mode 1, 16×16 de 4 couleurs → Alice bichrome : taille
    // ramenée à 16×20, deux couleurs et masque uniforme par cellule après
    // réparation assistée, pertes signalées.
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
    for mode_id in ["sw-bichrome", "sw-quadrichrome"] {
        let opts = ConversionOptions {
            repair_blocks: true,
        };
        let c = convert_project(&p, "alice", mode_id, opts).unwrap();
        assert!(
            !c.report.has_errors(),
            "{mode_id} : {:?}",
            c.report.diagnostics
        );
        assert!(!c.losses.is_empty(), "{mode_id}");
        let s = c.project.sheets[0].sprites[0].size;
        assert_eq!(s.height, 20, "{mode_id}");
        assert!(
            s.width
                .is_multiple_of(if mode_id == "sw-bichrome" { 8 } else { 4 })
        );
    }
    // Alice → PC moderne : rien à perdre.
    let mut a = alice("sw-bichrome", Size::new(8, 10));
    paint(&mut a, 0, |x, _| Some(if x < 4 { 1 } else { 6 }));
    let c = convert_project(&a, "pc-modern", "rgba32", ConversionOptions::default()).unwrap();
    assert!(!c.report.has_errors());
    assert!(
        c.project
            .frame(fr(0))
            .unwrap()
            .is_opaque(Point::new(0, 0), Transparency::Alpha)
    );
}
