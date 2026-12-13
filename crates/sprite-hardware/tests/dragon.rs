//! Dragon 32 et Dragon 64 (ADR-088) : cinq modes `PMODE` × deux jeux de
//! couleurs (`CSS`), palettes imposées par le VDG MC6847, tests positifs et
//! négatifs, tailles, transparence par masque, conversions vers et depuis
//! d'autres machines (et d'un jeu de couleurs à l'autre).

// Fichier de test : unwrap autorisé (CLAUDE.md §4).
#![allow(clippy::unwrap_used)]

use sprite_core::{FrameRef, HwColor, Ink, Point, Project, Size, SpriteRef, Transparency};
use sprite_hardware::catalog::find_machine;
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::find_mode;
use sprite_hardware::model::{ColorModel, PaletteRule, PixelAspect, default_palette};
use sprite_hardware::profiles::dragon::graphics_of;
use sprite_hardware::validate::validate_project;

fn fr() -> FrameRef {
    SpriteRef::new(0, 0).anim(0).frame(0)
}

fn dragon(mode_id: &str, size: Size) -> Project {
    let (_, m) = find_mode("dragon", mode_id).unwrap();
    Project::new("t", "dragon", mode_id, default_palette(m), size, 0).unwrap()
}

fn codes(p: &Project) -> Vec<&'static str> {
    validate_project(p)
        .diagnostics
        .iter()
        .filter(|d| d.severity == sprite_hardware::Severity::Error)
        .map(|d| d.code)
        .collect()
}

#[test]
fn profile_is_listed_with_its_models_and_ten_modes() {
    let m = find_machine("dragon").unwrap();
    assert_eq!(m.family, "Dragon Data");
    assert_eq!(m.models.len(), 2);
    assert!(m.models.iter().any(|s| s.contains("64 Ko")));
    assert_eq!(m.modes.len(), 10);
    for (id, screen, aspect, colours, palette) in [
        (
            "sw-pmode4-css0",
            (256, 192),
            PixelAspect::SQUARE,
            2,
            &[8, 0][..],
        ),
        (
            "sw-pmode4-css1",
            (256, 192),
            PixelAspect::SQUARE,
            2,
            &[8, 4],
        ),
        (
            "sw-pmode3-css0",
            (128, 192),
            PixelAspect::WIDE,
            4,
            &[0, 1, 2, 3],
        ),
        (
            "sw-pmode3-css1",
            (128, 192),
            PixelAspect::WIDE,
            4,
            &[4, 5, 6, 7],
        ),
        ("sw-pmode2-css0", (128, 192), PixelAspect::WIDE, 2, &[8, 0]),
        (
            "sw-pmode1-css1",
            (128, 96),
            PixelAspect::SQUARE,
            4,
            &[4, 5, 6, 7],
        ),
        ("sw-pmode0-css1", (128, 96), PixelAspect::SQUARE, 2, &[8, 4]),
    ] {
        let (_, mode) = find_mode("dragon", id).unwrap();
        assert_eq!(mode.transparency, Transparency::Mask, "{id}");
        assert_eq!(mode.screen, Some(Size::new(screen.0, screen.1)), "{id}");
        assert_eq!(mode.pixel_aspect, aspect, "{id}");
        let ColorModel::Indexed {
            max_entries, rule, ..
        } = mode.color
        else {
            panic!("{id}");
        };
        assert_eq!(max_entries, colours, "{id}");
        assert!(matches!(rule, PaletteRule::Fixed(_)), "{id}");
        assert_eq!(mode.default_palette, palette, "{id}");
    }
}

#[test]
fn every_colour_of_the_set_is_accepted_with_holes() {
    for mode_id in [
        "sw-pmode3-css0",
        "sw-pmode1-css1",
        "sw-pmode4-css0",
        "sw-pmode0-css1",
    ] {
        let n = 1 << graphics_of(mode_id).unwrap().bpp();
        let mut p = dragon(mode_id, Size::new(8, 2));
        for x in 0..8 {
            p.frame_mut(fr()).unwrap().paint(
                Point::new(x, 0),
                Ink::Color(x as u32 % n),
                Transparency::Mask,
            );
        }
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(0, 1), Ink::Erase, Transparency::Mask);
        assert!(codes(&p).is_empty(), "{mode_id} : {:?}", codes(&p));
        let f = p.frame(fr()).unwrap();
        assert!(!f.is_opaque(Point::new(0, 1), Transparency::Mask));
        // La valeur 0 (vert, chamois ou noir) est une vraie couleur.
        assert!(f.is_opaque(Point::new(0, 0), Transparency::Mask));
    }
}

#[test]
fn the_colour_set_is_imposed_by_css() {
    // Jeu mélangé (vert du CSS 0 dans le jeu du CSS 1) : refusé.
    let mut p = dragon("sw-pmode3-css1", Size::new(4, 4));
    p.palettes[0].entries[0] = HwColor(0);
    assert!(codes(&p).contains(&"palette.fixed"), "{:?}", codes(&p));
    // Réordonné : refusé (la valeur du pixel choisit la couleur).
    let mut q = dragon("sw-pmode3-css0", Size::new(4, 4));
    q.palettes[0].entries.swap(1, 2);
    assert!(codes(&q).contains(&"palette.fixed"));
    // Couleur 9 : n'existe pas (9 couleurs du VDG).
    let mut r = dragon("sw-pmode4-css0", Size::new(4, 4));
    r.palettes[0].entries[1] = HwColor(9);
    assert!(codes(&r).contains(&"palette.not-physical"));
    // Troisième couleur en mode 2 couleurs.
    let mut s = dragon("sw-pmode4-css1", Size::new(4, 4));
    s.palettes[0].entries.push(HwColor(0));
    assert!(validate_project(&s).has_errors());
}

#[test]
fn pixel_values_beyond_the_mode_are_refused() {
    let mut p = dragon("sw-pmode4-css0", Size::new(4, 4));
    p.frame_mut(fr()).unwrap().pixels.set(Point::new(1, 1), 2);
    assert!(validate_project(&p).has_errors());
    let mut q = dragon("sw-pmode1-css0", Size::new(4, 4));
    q.frame_mut(fr()).unwrap().pixels.set(Point::new(1, 1), 4);
    assert!(validate_project(&q).has_errors());
}

#[test]
fn sizes_up_to_the_screen_are_accepted() {
    let (_, p4) = find_mode("dragon", "sw-pmode4-css0").unwrap();
    let (_, p1) = find_mode("dragon", "sw-pmode1-css0").unwrap();
    for s in [Size::new(1, 1), Size::new(13, 7), Size::new(128, 96)] {
        assert!(p4.size_rule.accepts(s), "{s:?}");
        assert!(p1.size_rule.accepts(s), "{s:?}");
    }
    assert!(p4.size_rule.accepts(Size::new(256, 192)));
    assert!(!p4.size_rule.accepts(Size::new(257, 8)));
    assert!(!p1.size_rule.accepts(Size::new(129, 8)));
    assert!(!p1.size_rule.accepts(Size::new(8, 97)));
}

#[test]
fn conversion_from_a_richer_machine_reports_the_losses() {
    // CPC mode 0 : 16 encres → 4 couleurs du jeu CSS 0.
    let (_, m) = find_mode("cpc", "sw-mode0").unwrap();
    let mut p = Project::new(
        "c",
        "cpc",
        "sw-mode0",
        default_palette(m),
        Size::new(16, 8),
        0,
    )
    .unwrap();
    for pt in Size::new(16, 8).rect().points() {
        let ink = if pt.y == 0 {
            Ink::Color(pt.x as u32)
        } else {
            Ink::Erase
        };
        p.frame_mut(fr())
            .unwrap()
            .paint(pt, ink, Transparency::Mask);
    }
    for mode_id in ["sw-pmode3-css0", "sw-pmode4-css1"] {
        let c = convert_project(&p, "dragon", mode_id, ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        let g = graphics_of(mode_id).unwrap();
        let want: Vec<HwColor> = g.codes().iter().map(|&c| HwColor(c)).collect();
        assert_eq!(c.project.palettes[0].entries, want);
        assert!(!c.losses.is_empty());
        let f = c.project.frame(fr()).unwrap();
        assert!(f.is_opaque(Point::new(3, 0), Transparency::Mask));
        assert!(!f.is_opaque(Point::new(3, 1), Transparency::Mask));
    }
}

#[test]
fn conversion_between_colour_sets_and_to_other_machines() {
    let mut p = dragon("sw-pmode3-css0", Size::new(16, 16));
    for (i, pt) in Size::new(16, 16).rect().points().enumerate() {
        let ink = if i % 5 == 0 {
            Ink::Erase
        } else {
            Ink::Color((i % 4) as u32)
        };
        p.frame_mut(fr())
            .unwrap()
            .paint(pt, ink, Transparency::Mask);
    }
    assert!(!validate_project(&p).has_errors());
    for (machine, mode) in [
        ("dragon", "sw-pmode3-css1"),
        ("dragon", "sw-pmode1-css0"),
        ("cpc", "sw-mode1"),
        ("lynx", "sw-48k"),
        ("pc-modern", "rgba32"),
    ] {
        let c = convert_project(
            &p,
            machine,
            mode,
            ConversionOptions {
                repair_blocks: true,
            },
        )
        .unwrap();
        assert!(
            !c.report.has_errors(),
            "{machine}/{mode} : {:?}",
            c.report.diagnostics
        );
        let f = c.project.frame(fr()).unwrap();
        let (_, target) = find_mode(machine, mode).unwrap();
        assert!(
            !f.is_opaque(Point::new(0, 0), target.transparency),
            "{machine}"
        );
    }
    // Vers l'autre jeu de couleurs : palette remplacée, pertes signalées.
    let c = convert_project(&p, "dragon", "sw-pmode3-css1", ConversionOptions::default()).unwrap();
    assert_eq!(
        c.project.palettes[0].entries,
        (4..8).map(HwColor).collect::<Vec<_>>()
    );
    assert!(!c.losses.is_empty());
}
