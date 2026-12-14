//! Exelvision EXL 100 (ADR-096) : mode graphique du TMS3556, palette fixe
//! des 8 couleurs, tests positifs et négatifs, tailles, transparence par
//! masque, conversions vers et depuis d'autres machines.

// Fichier de test : unwrap autorisé (CLAUDE.md §4).
#![allow(clippy::unwrap_used)]

use sprite_core::{FrameRef, HwColor, Ink, Point, Project, Size, SpriteRef, Transparency};
use sprite_hardware::catalog::find_machine;
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::find_mode;
use sprite_hardware::model::{ColorModel, PaletteRule, PixelAspect, SpriteKind, default_palette};
use sprite_hardware::validate::validate_project;

fn fr() -> FrameRef {
    SpriteRef::new(0, 0).anim(0).frame(0)
}

fn exl(size: Size) -> Project {
    let (_, m) = find_mode("exl100", "sw-graphic").unwrap();
    Project::new("t", "exl100", "sw-graphic", default_palette(m), size, 0).unwrap()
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
fn profile_is_listed_with_one_graphic_mode() {
    let m = find_machine("exl100").unwrap();
    assert_eq!(m.family, "Exelvision");
    assert_eq!(m.name, "Exelvision EXL 100");
    assert_eq!(m.modes.len(), 1);
    let (_, mode) = find_mode("exl100", "sw-graphic").unwrap();
    assert_eq!(mode.kind, SpriteKind::Software);
    assert_eq!(mode.transparency, Transparency::Mask);
    assert_eq!(mode.screen, Some(Size::new(320, 250)));
    assert_eq!(mode.pixel_aspect, PixelAspect::SQUARE);
    assert!(matches!(
        mode.color,
        ColorModel::Indexed {
            max_entries: 8,
            rule: PaletteRule::Fixed(_),
            ..
        }
    ));
    // Aucune couleur réservée à la transparence ; index = code du TMS3556.
    assert_eq!(mode.default_palette, &[0, 1, 2, 3, 4, 5, 6, 7]);
    // Les modes texte, mosaïque et mixte ne sont pas proposés.
    assert!(find_mode("exl100", "sw-text").is_none());
    assert!(find_mode("exl100", "sw-mixed").is_none());
}

#[test]
fn the_eight_colours_are_accepted_side_by_side() {
    // Aucune contrainte de proximité : 8 couleurs différentes dans un même
    // groupe de 8 points.
    let mut p = exl(Size::new(8, 2));
    for x in 0..8 {
        p.frame_mut(fr()).unwrap().paint(
            Point::new(x, 0),
            Ink::Color(x as u32),
            Transparency::Mask,
        );
    }
    assert!(codes(&p).is_empty(), "{:?}", codes(&p));
    p.frame_mut(fr())
        .unwrap()
        .paint(Point::new(0, 1), Ink::Erase, Transparency::Mask);
    let f = p.frame(fr()).unwrap();
    assert!(!f.is_opaque(Point::new(0, 1), Transparency::Mask));
    assert!(f.is_opaque(Point::new(0, 0), Transparency::Mask));
    assert!(codes(&p).is_empty());
}

#[test]
fn the_palette_is_fixed_by_the_hardware() {
    let mut p = exl(Size::new(4, 4));
    p.palettes[0].entries.swap(1, 4);
    assert!(codes(&p).contains(&"palette.fixed"));
    let mut q = exl(Size::new(4, 4));
    q.palettes[0].entries[7] = HwColor(8);
    assert!(codes(&q).contains(&"palette.not-physical"));
    let mut r = exl(Size::new(4, 4));
    r.palettes[0].entries.push(HwColor(7));
    assert!(validate_project(&r).has_errors());
}

#[test]
fn pixel_values_beyond_the_eight_colours_are_refused() {
    let mut p = exl(Size::new(4, 4));
    p.frame_mut(fr()).unwrap().pixels.set(Point::new(1, 1), 8);
    assert!(validate_project(&p).has_errors());
}

#[test]
fn sizes_up_to_the_screen_are_accepted() {
    let (_, m) = find_mode("exl100", "sw-graphic").unwrap();
    for s in [Size::new(1, 1), Size::new(13, 9), Size::new(320, 250)] {
        assert!(m.size_rule.accepts(s), "{s:?}");
    }
    assert!(!m.size_rule.accepts(Size::new(321, 8)));
    assert!(!m.size_rule.accepts(Size::new(8, 251)));
}

#[test]
fn conversion_from_and_to_other_machines() {
    // Lynx (mêmes 8 couleurs, autre numérotation : bleu 1, rouge 2, vert 4)
    // → EXL 100 : couleurs reprises par leur valeur RVB, sans perte de
    // couleur.
    let (_, lm) = find_mode("lynx", "sw-48k").unwrap();
    let mut p = Project::new(
        "l",
        "lynx",
        "sw-48k",
        default_palette(lm),
        Size::new(8, 2),
        0,
    )
    .unwrap();
    for x in 0..8 {
        let f = p.frame_mut(fr()).unwrap();
        f.paint(Point::new(x, 0), Ink::Color(x as u32), Transparency::Mask);
        f.paint(Point::new(x, 1), Ink::Erase, Transparency::Mask);
    }
    let c = convert_project(&p, "exl100", "sw-graphic", ConversionOptions::default()).unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    let f = c.project.frame(fr()).unwrap();
    // Lynx 1 = bleu → EXL 100 4 ; Lynx 2 = rouge → 1 ; Lynx 4 = vert → 2.
    assert_eq!(f.pixels.get(Point::new(1, 0)), Some(4));
    assert_eq!(f.pixels.get(Point::new(2, 0)), Some(1));
    assert_eq!(f.pixels.get(Point::new(4, 0)), Some(2));
    assert!(!f.is_opaque(Point::new(0, 1), Transparency::Mask));
    // EXL 100 → autres machines.
    let mut q = exl(Size::new(16, 16));
    for (i, pt) in Size::new(16, 16).rect().points().enumerate() {
        let ink = if i % 5 == 0 {
            Ink::Erase
        } else {
            Ink::Color((i % 8) as u32)
        };
        q.frame_mut(fr())
            .unwrap()
            .paint(pt, ink, Transparency::Mask);
    }
    assert!(!validate_project(&q).has_errors());
    for (machine, mode) in [
        ("lynx", "sw-48k"),
        ("cpc", "sw-mode1"),
        ("zx-spectrum", "sw-attr8x8"),
        ("pc-modern", "rgba32"),
    ] {
        let c = convert_project(
            &q,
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
        let (_, target) = find_mode(machine, mode).unwrap();
        assert!(
            !c.project
                .frame(fr())
                .unwrap()
                .is_opaque(Point::new(0, 0), target.transparency),
            "{machine}"
        );
    }
}
