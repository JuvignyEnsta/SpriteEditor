//! Atari 600XL et 800XL (ADR-086) : palette des 128 couleurs du GTIA, joueurs
//! (8 pixels, 1 couleur propre), paires multicolores (OU calculé), modes
//! bitmap à registres communs, tests positifs et négatifs, conversions vers
//! et depuis d'autres machines avec pertes signalées.

// Fichier de test : unwrap autorisé (CLAUDE.md §4).
#![allow(clippy::unwrap_used)]

use sprite_core::{FrameRef, HwColor, Ink, Point, Project, Size, SpriteRef, Transparency};
use sprite_hardware::catalog::find_machine;
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::find_mode;
use sprite_hardware::model::{ColorModel, GtiaPalette, PaletteRule, default_palette};
use sprite_hardware::palette_tools::{EntryAccess, PaletteScope, PaletteToolError};
use sprite_hardware::validate::validate_project;

fn fr() -> FrameRef {
    SpriteRef::new(0, 0).anim(0).frame(0)
}

fn atari(mode_id: &str, size: Size) -> Project {
    let (_, m) = find_mode("atari-xl", mode_id).unwrap();
    Project::new("t", "atari-xl", mode_id, default_palette(m), size, 0).unwrap()
}

fn errors(p: &Project) -> Vec<&'static str> {
    validate_project(p)
        .diagnostics
        .iter()
        .filter(|d| d.severity == sprite_hardware::Severity::Error)
        .map(|d| d.code)
        .collect()
}

#[test]
fn machine_models_and_modes() {
    let m = find_machine("atari-xl").unwrap();
    assert_eq!(m.family, "Atari");
    assert_eq!(m.models.len(), 2);
    assert!(m.models[0].contains("600XL") && m.models[1].contains("800XL"));
    let ids: Vec<&str> = m.modes.iter().map(|m| m.id).collect();
    assert_eq!(
        ids,
        ["hw-player", "hw-multicolor", "sw-gr7", "sw-gr15", "sw-gr8"]
    );
    // Distinct de l'Atari ST.
    assert!(find_mode("atari-xl", "st-low").is_none());
    let (_, p) = find_mode("atari-xl", "hw-player").unwrap();
    assert!(matches!(
        p.color,
        ColorModel::Indexed {
            max_entries: 2,
            rule: PaletteRule::Roles(_),
            ..
        }
    ));
    assert_eq!(p.transparency, Transparency::Index(0));
    let (_, g) = find_mode("atari-xl", "sw-gr8").unwrap();
    assert_eq!(g.transparency, Transparency::Mask);
    assert!(matches!(
        g.color,
        ColorModel::Indexed {
            rule: PaletteRule::Gtia(GtiaPalette::HiresLuma),
            ..
        }
    ));
}

#[test]
fn players_are_8_pixels_wide_and_up_to_240_lines() {
    let (_, m) = find_mode("atari-xl", "hw-player").unwrap();
    assert!(m.size_rule.accepts(Size::new(8, 1)));
    assert!(m.size_rule.accepts(Size::new(8, 240)));
    assert!(!m.size_rule.accepts(Size::new(8, 241)));
    assert!(!m.size_rule.accepts(Size::new(16, 16)));
    assert!(!m.size_rule.accepts(Size::new(4, 16)));
    // Un pixel d'index 1 et un transparent : conforme ; index 2 : refusé.
    let mut p = atari("hw-player", Size::new(8, 4));
    let t = Transparency::Index(0);
    p.frame_mut(fr())
        .unwrap()
        .paint(Point::new(1, 1), Ink::Color(1), t);
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    p.frame_mut(fr()).unwrap().pixels.set(Point::new(2, 2), 2);
    assert!(!errors(&p).is_empty());
}

#[test]
fn player_colour_is_per_sprite_and_odd_codes_do_not_exist() {
    let mut p = atari("hw-player", Size::new(8, 8));
    p.sheets[0].sprites[0].own_colors.insert(1, HwColor(0x46));
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    // Bit 0 non câblé : $47 n'est pas une couleur du GTIA.
    p.sheets[0].sprites[0].own_colors.insert(1, HwColor(0x47));
    assert!(!errors(&p).is_empty());
}

#[test]
fn multicolor_pair_entry_3_is_the_or_of_entries_1_and_2() {
    let mut p = atari("hw-multicolor", Size::new(8, 8));
    assert_eq!(
        p.palettes[0].entries,
        [0x00, 0x46, 0x88, 0xCE].map(HwColor).to_vec()
    );
    assert!(errors(&p).is_empty());
    // Entrée 3 différente du OU : refusée, localisée sur l'entrée 3.
    p.palettes[0].entries[3] = HwColor(0x1A);
    let report = validate_project(&p);
    let d = report
        .diagnostics
        .iter()
        .find(|d| d.code == "palette.gtia")
        .unwrap();
    assert_eq!(d.location.palette_entry, Some(3));
    // L'outil de palette refait l'entrée 3 et refuse de la modifier.
    let mut q = atari("hw-multicolor", Size::new(8, 8));
    let (_, mode) = find_mode("atari-xl", "hw-multicolor").unwrap();
    let scope = PaletteScope::new(mode, &q, 0, Some(SpriteRef::new(0, 0))).unwrap();
    assert_eq!(scope.access(3), EntryAccess::GtiaDerived);
    assert_eq!(scope.access(0), EntryAccess::Transparent);
    assert!(matches!(
        scope.edit(&q, &[(3, HwColor(0x02))], "t"),
        Err(PaletteToolError::GtiaDerived(3))
    ));
    let edit = scope.edit(&q, &[(1, HwColor(0x10))], "t").unwrap().unwrap();
    edit.apply(&mut q, true).unwrap();
    assert_eq!(q.palettes[0].entries[3], HwColor(0x10 | 0x88));
    assert!(errors(&q).is_empty());
}

#[test]
fn graphics_8_takes_the_hue_of_the_background() {
    let mut p = atari("sw-gr8", Size::new(16, 8));
    assert!(errors(&p).is_empty());
    p.palettes[0].entries[1] = HwColor(0x1E); // autre teinte que $94
    assert!(errors(&p).contains(&"palette.gtia"));
    let mut q = atari("sw-gr8", Size::new(16, 8));
    let (_, mode) = find_mode("atari-xl", "sw-gr8").unwrap();
    let scope = PaletteScope::new(mode, &q, 0, Some(SpriteRef::new(0, 0))).unwrap();
    let edit = scope.edit(&q, &[(1, HwColor(0x3C))], "t").unwrap().unwrap();
    edit.apply(&mut q, true).unwrap();
    // Seule la luminance de l'entrée 1 est retenue.
    assert_eq!(q.palettes[0].entries[1], HwColor(0x9C));
    assert!(errors(&q).is_empty());
    // Valeur 2 : hors des 2 couleurs.
    q.frame_mut(fr()).unwrap().pixels.set(Point::new(0, 0), 2);
    assert!(!errors(&q).is_empty());
}

#[test]
fn bitmap_modes_use_four_common_registers_and_a_mask() {
    for (mode, w, h) in [("sw-gr7", 160, 96), ("sw-gr15", 160, 192)] {
        let (_, m) = find_mode("atari-xl", mode).unwrap();
        assert_eq!(m.screen, Some(Size::new(w, h)));
        assert!(m.size_rule.accepts(Size::new(w, h)));
        assert!(!m.size_rule.accepts(Size::new(w, h + 1)));
        let mut p = atari(mode, Size::new(8, 4));
        for x in 0..4 {
            p.frame_mut(fr()).unwrap().paint(
                Point::new(x, 0),
                Ink::Color(x as u32),
                Transparency::Mask,
            );
        }
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(0, 1), Ink::Erase, Transparency::Mask);
        assert!(errors(&p).is_empty(), "{mode} {:?}", errors(&p));
        // Couleur 0 : vraie couleur (COLBK), pas de transparence implicite.
        assert!(
            p.frame(fr())
                .unwrap()
                .is_opaque(Point::new(0, 0), Transparency::Mask)
        );
        p.frame_mut(fr()).unwrap().pixels.set(Point::new(5, 3), 4);
        assert!(!errors(&p).is_empty());
        // Toute couleur paire est admise dans chaque registre.
        let mut q = atari(mode, Size::new(8, 4));
        q.palettes[0].entries = [0xFE, 0x02, 0x80, 0x34].map(HwColor).to_vec();
        assert!(errors(&q).is_empty(), "{:?}", errors(&q));
        q.palettes[0].entries[2] = HwColor(0x81);
        assert!(!errors(&q).is_empty());
    }
}

#[test]
fn conversion_from_a_richer_machine_reports_the_losses() {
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
    for mode in ["sw-gr15", "sw-gr7", "sw-gr8"] {
        let c = convert_project(&p, "atari-xl", mode, ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{mode} {:?}", c.report.diagnostics);
        assert!(!c.losses.is_empty(), "{mode}");
        let f = c.project.frame(fr()).unwrap();
        assert!(f.is_opaque(Point::new(3, 0), Transparency::Mask));
        assert!(!f.is_opaque(Point::new(3, 1), Transparency::Mask));
    }
    // Vers un joueur : 16 pixels de large rognés à 8, pertes signalées.
    let c = convert_project(&p, "atari-xl", "hw-player", ConversionOptions::default()).unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    assert_eq!(c.project.sheets[0].sprites[0].size, Size::new(8, 8));
    assert!(
        c.losses.iter().any(|l| l.contains("16×8 → 8×8")),
        "{:?}",
        c.losses
    );
}

#[test]
fn conversion_of_a_pair_and_a_player_to_other_machines() {
    let mut p = atari("hw-multicolor", Size::new(8, 16));
    let t = Transparency::Index(0);
    for pt in Size::new(8, 16).rect().points() {
        p.frame_mut(fr())
            .unwrap()
            .paint(pt, Ink::Color(((pt.x + pt.y) % 4) as u32), t);
    }
    assert!(errors(&p).is_empty());
    for (machine, mode) in [
        ("c64", "hw-multicolor"),
        ("cpc", "sw-mode1"),
        ("atari-xl", "sw-gr15"),
        ("atari-xl", "hw-player"),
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
        // Index 0 transparent : reste transparent.
        let (_, target) = find_mode(machine, mode).unwrap();
        assert!(
            !c.project
                .frame(fr())
                .unwrap()
                .is_opaque(Point::new(0, 0), target.transparency),
            "{machine}/{mode}"
        );
    }
    // Paire → joueur : 3 couleurs vers 1, perte signalée.
    let c = convert_project(&p, "atari-xl", "hw-player", ConversionOptions::default()).unwrap();
    assert!(!c.losses.is_empty());
    // Conversion vers la paire : la palette respecte le OU.
    let mut q = atari("sw-gr15", Size::new(8, 8));
    for pt in Size::new(8, 8).rect().points() {
        q.frame_mut(fr())
            .unwrap()
            .paint(pt, Ink::Color((pt.x % 4) as u32), Transparency::Mask);
    }
    let c = convert_project(
        &q,
        "atari-xl",
        "hw-multicolor",
        ConversionOptions::default(),
    )
    .unwrap();
    let e = &c.project.palettes[0].entries;
    assert_eq!(e[3].0, e[1].0 | e[2].0);
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
}
