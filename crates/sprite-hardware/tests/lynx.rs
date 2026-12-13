//! Camputers Lynx 48K, 96K et 128K (ADR-084) : palette fixe des 8 couleurs
//! (trois plans de bits), tests positifs et négatifs, tailles, transparence
//! par masque, conversions vers et depuis d'autres machines.

// Fichier de test : unwrap autorisé (CLAUDE.md §4).
#![allow(clippy::unwrap_used)]

use sprite_core::{FrameRef, HwColor, Ink, Point, Project, Size, SpriteRef, Transparency};
use sprite_hardware::catalog::find_machine;
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::find_mode;
use sprite_hardware::model::{ColorModel, PaletteRule, PixelAspect, default_palette};
use sprite_hardware::validate::validate_project;

fn fr() -> FrameRef {
    SpriteRef::new(0, 0).anim(0).frame(0)
}

fn lynx(mode_id: &str, size: Size) -> Project {
    let (_, m) = find_mode("lynx", mode_id).unwrap();
    Project::new("t", "lynx", mode_id, default_palette(m), size, 0).unwrap()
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
fn profile_is_listed_with_its_models_and_two_modes() {
    let m = find_machine("lynx").unwrap();
    assert_eq!(m.family, "Camputers");
    assert_eq!(m.models.len(), 3);
    assert!(m.models.iter().any(|s| s.contains("96K")));
    assert_eq!(m.modes.len(), 2);
    for (id, width, aspect) in [
        ("sw-48k", 256, PixelAspect::SQUARE),
        ("sw-128k", 512, PixelAspect::TALL),
    ] {
        let (_, mode) = find_mode("lynx", id).unwrap();
        assert_eq!(mode.transparency, Transparency::Mask);
        assert_eq!(mode.screen, Some(Size::new(width, 252)));
        assert_eq!(mode.pixel_aspect, aspect);
        assert!(matches!(
            mode.color,
            ColorModel::Indexed {
                max_entries: 8,
                rule: PaletteRule::Fixed(_),
                ..
            }
        ));
        // Aucune valeur de pixel n'est transparente par défaut : la couleur
        // 0 (noir) est une vraie couleur ; palette = numéros du BASIC.
        assert_eq!(mode.default_palette, &[0, 1, 2, 3, 4, 5, 6, 7]);
    }
}

#[test]
fn the_eight_colours_are_accepted_together() {
    for mode_id in ["sw-48k", "sw-128k"] {
        let mut p = lynx(mode_id, Size::new(8, 2));
        for x in 0..8 {
            p.frame_mut(fr()).unwrap().paint(
                Point::new(x, 0),
                Ink::Color(x as u32),
                Transparency::Mask,
            );
        }
        assert!(codes(&p).is_empty(), "{:?}", codes(&p));
        // Trous : transparence par masque, sans couleur réservée.
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(0, 1), Ink::Erase, Transparency::Mask);
        let f = p.frame(fr()).unwrap();
        assert!(!f.is_opaque(Point::new(0, 1), Transparency::Mask));
        assert!(f.is_opaque(Point::new(0, 0), Transparency::Mask));
        assert!(codes(&p).is_empty());
    }
}

#[test]
fn the_palette_is_fixed_by_the_hardware() {
    // Réordonnée : refusée (le numéro de couleur est l'index du pixel).
    let mut p = lynx("sw-48k", Size::new(4, 4));
    p.palettes[0].entries.swap(1, 2);
    assert!(codes(&p).contains(&"palette.fixed"));
    // Couleur 8 : n'existe pas (trois plans).
    let mut q = lynx("sw-48k", Size::new(4, 4));
    q.palettes[0].entries[7] = HwColor(8);
    assert!(codes(&q).contains(&"palette.not-physical"));
    // Entrée en trop.
    let mut r = lynx("sw-128k", Size::new(4, 4));
    r.palettes[0].entries.push(HwColor(7));
    assert!(validate_project(&r).has_errors());
}

#[test]
fn pixel_values_beyond_the_eight_colours_are_refused() {
    let mut p = lynx("sw-48k", Size::new(4, 4));
    p.frame_mut(fr()).unwrap().pixels.set(Point::new(1, 1), 8);
    assert!(validate_project(&p).has_errors());
}

#[test]
fn sizes_up_to_the_screen_are_accepted() {
    let (_, m48) = find_mode("lynx", "sw-48k").unwrap();
    let (_, m128) = find_mode("lynx", "sw-128k").unwrap();
    for s in [Size::new(1, 1), Size::new(13, 7), Size::new(256, 252)] {
        assert!(m48.size_rule.accepts(s), "{s:?}");
        assert!(m128.size_rule.accepts(s), "{s:?}");
    }
    assert!(!m48.size_rule.accepts(Size::new(257, 8)));
    assert!(m128.size_rule.accepts(Size::new(512, 252)));
    assert!(!m128.size_rule.accepts(Size::new(513, 8)));
    assert!(!m48.size_rule.accepts(Size::new(8, 253)));
}

#[test]
fn conversion_from_a_richer_machine_reports_the_losses() {
    // CPC mode 0 : 16 encres (dont orange, gris…) → 8 couleurs du Lynx.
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
    for mode_id in ["sw-48k", "sw-128k"] {
        let c = convert_project(&p, "lynx", mode_id, ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        assert_eq!(
            c.project.palettes[0].entries,
            (0..8).map(HwColor).collect::<Vec<_>>()
        );
        assert!(!c.losses.is_empty());
        // Transparence conservée (masque des deux côtés).
        let f = c.project.frame(fr()).unwrap();
        assert!(f.is_opaque(Point::new(3, 0), Transparency::Mask));
        assert!(!f.is_opaque(Point::new(3, 1), Transparency::Mask));
    }
}

#[test]
fn conversion_to_other_machines_works() {
    let mut p = lynx("sw-48k", Size::new(16, 16));
    for (i, pt) in Size::new(16, 16).rect().points().enumerate() {
        let ink = if i % 5 == 0 {
            Ink::Erase
        } else {
            Ink::Color((i % 8) as u32)
        };
        p.frame_mut(fr())
            .unwrap()
            .paint(pt, ink, Transparency::Mask);
    }
    assert!(!validate_project(&p).has_errors());
    for (machine, mode) in [
        ("cpc", "sw-mode1"),
        ("zx-spectrum", "sw-attr8x8"),
        ("hector", "sw-hr"),
        ("lynx", "sw-128k"),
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
            "{machine} : {:?}",
            c.report.diagnostics
        );
        // Les pixels transparents le restent.
        let f = c.project.frame(fr()).unwrap();
        let (_, target) = find_mode(machine, mode).unwrap();
        assert!(
            !f.is_opaque(Point::new(0, 0), target.transparency),
            "{machine}"
        );
    }
    // Du 48K au 128K : mêmes couleurs ; seule perte signalée : le ratio des
    // pixels (deux fois plus étroits sur le 128K).
    let c = convert_project(&p, "lynx", "sw-128k", ConversionOptions::default()).unwrap();
    assert_eq!(c.losses.len(), 1, "{:?}", c.losses);
    assert!(c.losses[0].contains("1:2"), "{:?}", c.losses);
    assert_eq!(
        c.project.frame(fr()).unwrap().pixels,
        p.frame(fr()).unwrap().pixels
    );
}
