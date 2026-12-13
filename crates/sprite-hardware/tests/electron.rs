//! Acorn Electron (ADR-090) : cinq modes graphiques de l'ULA (0, 1, 2, 4
//! et 5 ; 3 et 6 exclus), palette logique libre de 2, 4 ou 16 entrées
//! parmi les 8 couleurs physiques, tests positifs et négatifs, tailles,
//! transparence par masque, conversions vers et depuis d'autres machines.

// Fichier de test : unwrap autorisé (CLAUDE.md §4).
#![allow(clippy::unwrap_used)]

use sprite_core::{FrameRef, HwColor, Ink, Point, Project, Size, SpriteRef, Transparency};
use sprite_hardware::catalog::find_machine;
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::find_mode;
use sprite_hardware::model::{ColorModel, PaletteRule, PixelAspect, default_palette};
use sprite_hardware::profiles::electron::{graphics_of, ula_palette};
use sprite_hardware::validate::validate_project;

fn fr() -> FrameRef {
    SpriteRef::new(0, 0).anim(0).frame(0)
}

fn electron(mode_id: &str, size: Size) -> Project {
    let (_, m) = find_mode("electron", mode_id).unwrap();
    Project::new("t", "electron", mode_id, default_palette(m), size, 0).unwrap()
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
fn profile_is_listed_with_five_graphic_modes() {
    let m = find_machine("electron").unwrap();
    assert_eq!(m.family, "Acorn");
    assert_eq!(m.models.len(), 1);
    assert_eq!(m.modes.len(), 5);
    // Ni le mode 3 ni le mode 6 (lignes noires entre les rangées).
    assert!(find_mode("electron", "sw-mode3").is_none());
    assert!(find_mode("electron", "sw-mode6").is_none());
    for (id, screen, aspect, colours) in [
        ("sw-mode0", (640, 256), PixelAspect::TALL, 2),
        ("sw-mode1", (320, 256), PixelAspect::SQUARE, 4),
        ("sw-mode2", (160, 256), PixelAspect::WIDE, 16),
        ("sw-mode4", (320, 256), PixelAspect::SQUARE, 2),
        ("sw-mode5", (160, 256), PixelAspect::WIDE, 4),
    ] {
        let (_, mode) = find_mode("electron", id).unwrap();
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
        assert!(matches!(rule, PaletteRule::Free), "{id}");
        assert_eq!(mode.default_palette.len(), colours, "{id}");
        // Palette du démarrage : 0 = noir, dernière = blanc (guide de
        // l'utilisateur, chapitre 20) ; en mode 2, 8 à 15 = clignotantes,
        // non émulées, ramenées à 0 à 7.
        assert_eq!(mode.default_palette[0], 0, "{id}");
        assert_eq!(mode.default_palette[colours.min(8) - 1], 7, "{id}");
    }
}

#[test]
fn any_physical_colour_in_any_order_is_accepted_with_holes() {
    for (mode_id, palette) in [
        ("sw-mode1", vec![4, 6, 1, 3]),
        ("sw-mode5", vec![7, 7, 0, 2]),
        ("sw-mode0", vec![3, 4]),
        ("sw-mode2", (0..16).map(|i| (i * 3) % 8).collect()),
    ] {
        let n = graphics_of(mode_id).unwrap().colours();
        let mut p = electron(mode_id, Size::new(16, 2));
        p.palettes[0].entries = palette.into_iter().map(HwColor).collect();
        for x in 0..16 {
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
        // La couleur logique 0 est une vraie couleur (pas de transparence
        // par index : le masque est séparé).
        assert!(f.is_opaque(Point::new(0, 0), Transparency::Mask));
    }
}

#[test]
fn colours_beyond_the_eight_physical_ones_or_the_mode_are_refused() {
    // Code 8 : l'Electron n'a que 8 couleurs physiques.
    let mut p = electron("sw-mode1", Size::new(4, 4));
    p.palettes[0].entries[2] = HwColor(8);
    assert!(
        codes(&p).contains(&"palette.not-physical"),
        "{:?}",
        codes(&p)
    );
    // Cinquième entrée en mode 4 couleurs.
    let mut q = electron("sw-mode5", Size::new(4, 4));
    q.palettes[0].entries.push(HwColor(3));
    assert!(validate_project(&q).has_errors());
    // Valeur de pixel 2 en mode 2 couleurs, 16 en mode 2.
    let mut r = electron("sw-mode4", Size::new(4, 4));
    r.frame_mut(fr()).unwrap().pixels.set(Point::new(1, 1), 2);
    assert!(validate_project(&r).has_errors());
    let mut s = electron("sw-mode2", Size::new(4, 4));
    s.frame_mut(fr()).unwrap().pixels.set(Point::new(1, 1), 16);
    assert!(validate_project(&s).has_errors());
}

#[test]
fn sizes_up_to_the_screen_are_accepted() {
    let (_, m0) = find_mode("electron", "sw-mode0").unwrap();
    let (_, m2) = find_mode("electron", "sw-mode2").unwrap();
    for s in [Size::new(1, 1), Size::new(13, 11), Size::new(160, 256)] {
        assert!(m0.size_rule.accepts(s), "{s:?}");
        assert!(m2.size_rule.accepts(s), "{s:?}");
    }
    assert!(m0.size_rule.accepts(Size::new(640, 256)));
    assert!(!m0.size_rule.accepts(Size::new(641, 8)));
    assert!(!m2.size_rule.accepts(Size::new(161, 8)));
    assert!(!m2.size_rule.accepts(Size::new(8, 257)));
}

#[test]
fn palette_registers_are_shared_by_the_whole_screen() {
    // Les registres &FE08–&FE0F sont communs à l'écran : deux sprites de
    // palettes différentes donnent des registres différents (le programme
    // d'exemple n'en écrit qu'une).
    let g = graphics_of("sw-mode1").unwrap();
    assert_ne!(ula_palette(g, &[0, 1, 3, 7]), ula_palette(g, &[4, 6, 1, 3]));
    // Palette du démarrage du mode 1 (noir, rouge, jaune, blanc).
    let (_, m1) = find_mode("electron", "sw-mode1").unwrap();
    assert_eq!(m1.default_palette, &[0, 1, 3, 7]);
}

#[test]
fn conversion_from_a_richer_machine_reports_the_losses() {
    // CPC mode 0 (16 encres parmi 27) → modes 5, 0 et 2 (parmi 8).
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
    for mode_id in ["sw-mode5", "sw-mode0", "sw-mode2"] {
        let c = convert_project(&p, "electron", mode_id, ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        let n = graphics_of(mode_id).unwrap().colours() as usize;
        assert!(c.project.palettes[0].entries.len() <= n);
        assert!(c.project.palettes[0].entries.iter().all(|c| c.0 < 8));
        assert!(!c.losses.is_empty(), "{mode_id}");
        let f = c.project.frame(fr()).unwrap();
        assert!(f.is_opaque(Point::new(3, 0), Transparency::Mask));
        assert!(!f.is_opaque(Point::new(3, 1), Transparency::Mask));
    }
}

#[test]
fn conversion_between_modes_and_to_other_machines() {
    let mut p = electron("sw-mode1", Size::new(16, 16));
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
        ("electron", "sw-mode5"),
        ("electron", "sw-mode2"),
        ("electron", "sw-mode4"),
        ("dragon", "sw-pmode3-css0"),
        ("cpc", "sw-mode1"),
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
    // Mode 1 → mode 5 : mêmes 4 couleurs, rien de perdu en couleur.
    let c = convert_project(&p, "electron", "sw-mode5", ConversionOptions::default()).unwrap();
    assert_eq!(c.project.palettes[0].entries, p.palettes[0].entries);
}
