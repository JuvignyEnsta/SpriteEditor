//! Micronique Hector HR (ADR-081) : palette de quatre registres communs à
//! l'écran (règle `Slots`, demi-teinte sur le registre 2 seulement), tests
//! positifs et négatifs, palettes différentes entre sprites, transparence
//! par masque, conversions vers et depuis d'autres machines.

// Fichier de test : unwrap autorisé (CLAUDE.md §4).
#![allow(clippy::unwrap_used)]

use sprite_core::{
    FrameRef, HwColor, Ink, Palette, Point, Project, Size, Sprite, SpriteRef, Transparency,
};
use sprite_hardware::catalog::find_machine;
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::find_mode;
use sprite_hardware::model::{ColorModel, PaletteRule, default_palette};
use sprite_hardware::profiles::hector::{SLOTS, registers};
use sprite_hardware::validate::validate_project;

fn fr() -> FrameRef {
    SpriteRef::new(0, 0).anim(0).frame(0)
}

fn hr(size: Size) -> Project {
    let (_, m) = find_mode("hector", "sw-hr").unwrap();
    Project::new("t", "hector", "sw-hr", default_palette(m), size, 0).unwrap()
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
fn profile_is_listed_with_its_models() {
    let m = find_machine("hector").unwrap();
    assert_eq!(m.family, "Micronique");
    assert_eq!(m.modes.len(), 1);
    assert!(m.models.iter().any(|s| s.contains("HRX")));
    let (_, mode) = find_mode("hector", "sw-hr").unwrap();
    assert_eq!(mode.transparency, Transparency::Mask);
    assert_eq!(mode.screen, Some(Size::new(244, 228)));
    assert!(matches!(
        mode.color,
        ColorModel::Indexed {
            max_entries: 4,
            rule: PaletteRule::Slots(_),
            ..
        }
    ));
    // Aucune valeur de pixel n'est transparente par défaut : la couleur 0 est
    // une vraie couleur (registre 0).
    assert_eq!(mode.default_palette, &[0, 1, 7, 3]);
}

#[test]
fn four_registers_and_the_half_tone_on_register_2_only() {
    let mut p = hr(Size::new(8, 8));
    for (i, x) in (0..4).zip([0, 2, 4, 6]) {
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(x, 0), Ink::Color(i), Transparency::Mask);
    }
    assert!(codes(&p).is_empty(), "{:?}", codes(&p));
    // Demi-teinte (bleu sombre, code 12) dans le registre 2 : admis.
    p.palettes[0].entries[2] = HwColor(12);
    assert!(codes(&p).is_empty());
    assert_eq!(registers(&p.palettes[0].entries), (0x20, 0x59));
    // Dans le registre 1 : refusé, entrée localisée.
    p.palettes[0].entries[1] = HwColor(12);
    let r = validate_project(&p);
    let d = r
        .diagnostics
        .iter()
        .find(|d| d.code == "palette.slot-colour")
        .unwrap();
    assert_eq!(d.location.palette_entry, Some(1));
    // Le « noir demi-teinte » (code 8) n'existe pas.
    p.palettes[0].entries[1] = HwColor(8);
    assert!(codes(&p).contains(&"palette.not-physical"));
}

#[test]
fn the_palette_has_exactly_four_entries() {
    let mut p = hr(Size::new(4, 4));
    p.palettes[0].entries.push(HwColor(2));
    let c = codes(&p);
    assert!(c.contains(&"palette.slots") && c.contains(&"palette.too-many"));
    let mut q = hr(Size::new(4, 4));
    q.palettes[0].entries.truncate(3);
    assert!(codes(&q).contains(&"palette.slots"));
}

#[test]
fn pixel_values_beyond_the_four_registers_are_refused() {
    let mut p = hr(Size::new(4, 4));
    p.frame_mut(fr()).unwrap().pixels.set(Point::new(1, 1), 4);
    assert!(validate_project(&p).has_errors());
}

#[test]
fn sprites_with_different_registers_are_flagged() {
    let mut p = hr(Size::new(8, 8));
    let mut other = Palette::new(
        "autre",
        vec![HwColor(4), HwColor(0), HwColor(2), HwColor(7)],
    );
    other.name = "autre".into();
    p.palettes.push(other);
    let mut s = Sprite::new("b", Size::new(8, 8), 1).unwrap();
    s.id = p.next_sprite_id();
    s.palette = 1;
    p.sheets[0].sprites.push(s);
    let r = validate_project(&p);
    assert!(!r.has_errors());
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.code == "palette.shared-mismatch"),
        "{:?}",
        r.diagnostics
    );
    // Même couleurs dans une seconde palette : pas d'avertissement.
    p.palettes[1].entries = p.palettes[0].entries.clone();
    assert!(
        !validate_project(&p)
            .diagnostics
            .iter()
            .any(|d| d.code == "palette.shared-mismatch")
    );
}

#[test]
fn every_size_up_to_the_screen_is_accepted() {
    let (_, mode) = find_mode("hector", "sw-hr").unwrap();
    for s in [Size::new(1, 1), Size::new(13, 7), Size::new(244, 228)] {
        assert!(mode.size_rule.accepts(s), "{s:?}");
    }
    assert!(!mode.size_rule.accepts(Size::new(245, 8)));
    assert!(!mode.size_rule.accepts(Size::new(8, 229)));
}

#[test]
fn conversion_from_a_richer_machine_reports_the_losses() {
    // CPC mode 0 : 16 encres → 4 registres, pertes signalées.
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
    let c = convert_project(&p, "hector", "sw-hr", ConversionOptions::default()).unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    assert_eq!(c.project.palettes[0].entries.len(), 4);
    assert!(!c.losses.is_empty());
    for (e, allowed) in c.project.palettes[0].entries.iter().zip(SLOTS) {
        assert!(allowed.contains(&e.0));
    }
    // Transparence conservée (masque des deux côtés).
    let f = c.project.frame(fr()).unwrap();
    assert!(f.is_opaque(Point::new(3, 0), Transparency::Mask));
    assert!(!f.is_opaque(Point::new(3, 1), Transparency::Mask));
}

#[test]
fn dark_colours_go_to_the_half_tone_register() {
    // Plus/4 haute résolution : rouge sombre et blanc → l'entrée 2 prend la
    // demi-teinte la plus proche, aucune perte.
    let (_, m) = find_mode("plus4", "sw-hires").unwrap();
    let mut p = Project::new(
        "t",
        "plus4",
        "sw-hires",
        default_palette(m),
        Size::new(8, 8),
        0,
    )
    .unwrap();
    let entries = p.palettes[0].entries.clone();
    let idx = |code: u32| entries.iter().position(|c| c.0 == code).unwrap() as u32;
    for x in 0..8 {
        let v = if x < 4 { idx(0x71) } else { idx(0x00) };
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(x, 0), Ink::Color(v), Transparency::Mask);
    }
    let c = convert_project(&p, "hector", "sw-hr", ConversionOptions::default()).unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    let pal = &c.project.palettes[0].entries;
    assert!(
        pal.contains(&HwColor(7)) && pal.contains(&HwColor(0)),
        "{pal:?}"
    );
    assert!(
        c.losses.iter().all(|l| !l.contains("registres")),
        "{:?}",
        c.losses
    );
}

#[test]
fn conversion_to_other_machines_works() {
    let mut p = hr(Size::new(16, 16));
    p.palettes[0].entries[2] = HwColor(10); // vert sombre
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
        ("cpc", "sw-mode1"),
        ("zx-spectrum", "sw-attr8x8"),
        ("plus4", "sw-hires"),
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
        assert!(
            f.is_opaque(Point::new(1, 0), target.transparency),
            "{machine}"
        );
    }
    // Aller-retour Hector → PC moderne → Hector : mêmes couleurs.
    let pc = convert_project(&p, "pc-modern", "rgba32", ConversionOptions::default()).unwrap();
    let back =
        convert_project(&pc.project, "hector", "sw-hr", ConversionOptions::default()).unwrap();
    assert!(!back.report.has_errors());
    let mut a: Vec<u32> = p.palettes[0].entries.iter().map(|c| c.0).collect();
    let mut b: Vec<u32> = back.project.palettes[0]
        .entries
        .iter()
        .map(|c| c.0)
        .collect();
    a.sort_unstable();
    b.sort_unstable();
    assert_eq!(a, b);
}

#[test]
fn palette_tools_keep_each_register_within_its_colours() {
    use sprite_hardware::palette_tools::PaletteScope;
    let p = hr(Size::new(4, 4));
    let (_, mode) = find_mode("hector", "sw-hr").unwrap();
    let scope = PaletteScope::new(mode, &p, 0, Some(SpriteRef::new(0, 0))).unwrap();
    // Blanc demi-teinte (gris, code 15) demandé pour l'entrée 0 : couleur
    // pleine la plus proche (blanc) ; pour l'entrée 2 : conservé.
    let edit = scope
        .edit(&p, &[(0, HwColor(15)), (2, HwColor(9))], "t")
        .unwrap()
        .unwrap();
    let mut q = p.clone();
    edit.apply(&mut q, true).unwrap();
    assert_eq!(q.palettes[0].entries[0], HwColor(7));
    assert_eq!(q.palettes[0].entries[2], HwColor(9));
    assert!(!validate_project(&q).has_errors());
}
