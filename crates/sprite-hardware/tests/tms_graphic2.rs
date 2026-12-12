//! Graphic II (`sw-graphic2`) sur le MSX1 et le TI-99/4A (ADR-079) : mode
//! partagé par les trois machines à TMS9918A/9928A/9929A, règle des
//! segments de 8×1 (positive et négative), conversions entre machines,
//! depuis et vers les modes matériels, depuis d'autres machines (pertes
//! signalées, réparation explicite).

// Fichier de test : unwrap autorisé (CLAUDE.md §4).
#![allow(clippy::unwrap_used)]

use sprite_core::{
    FrameRef, Ink, LayerKind, LayerStack, Point, Project, Rect, Size, SpriteRef, Transparency,
};
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::find_mode;
use sprite_hardware::model::{default_fill, default_palette};
use sprite_hardware::profiles::tms9918;
use sprite_hardware::validate::validate_project;

const TMS: [&str; 3] = ["msx1", "ti99", "coleco-adam"];

fn fr() -> FrameRef {
    SpriteRef::new(0, 0).anim(0).frame(0)
}

fn g2(machine: &str, size: Size) -> Project {
    let (_, m) = find_mode(machine, "sw-graphic2").unwrap();
    Project::new("t", machine, "sw-graphic2", default_palette(m), size, 0).unwrap()
}

/// Peint le code `code` (1–15 ; palette imposée : index = code − 1), ou
/// efface (masque) si `code` vaut 0.
fn paint(p: &mut Project, x: i32, y: i32, code: u32) {
    let ink = if code == 0 {
        Ink::Erase
    } else {
        Ink::Color(code - 1)
    };
    p.frame_mut(fr())
        .unwrap()
        .paint(Point::new(x, y), ink, Transparency::Mask);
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
fn graphic2_is_the_shared_mode_of_the_three_tms_machines() {
    for machine in TMS {
        let (m, mode) = find_mode(machine, "sw-graphic2").unwrap();
        assert_eq!(*mode, tms9918::GRAPHIC2, "{machine}");
        let ids: Vec<&str> = m.modes.iter().map(|m| m.id).collect();
        assert_eq!(
            ids,
            ["hw-sprite", "hw-composite", "sw-graphic2"],
            "{machine}"
        );
        // Mode par défaut inchangé : le premier, sprites matériels.
        assert_eq!(m.modes[0].id, "hw-sprite");
    }
}

#[test]
fn segment_rule_on_the_msx1_and_the_ti99() {
    for machine in ["msx1", "ti99"] {
        let mut p = g2(machine, Size::new(16, 2));
        for x in 0..16 {
            // Ligne 0 : deux couleurs dans chaque segment ; ligne 1 :
            // d'autres couleurs, transparent compris.
            paint(&mut p, x, 0, if x % 8 < 3 { 6 } else { 15 });
            paint(
                &mut p,
                x,
                1,
                if x % 2 == 0 { 0 } else { 4 + (x as u32 / 8) },
            );
        }
        assert!(!validate_project(&p).has_errors(), "{machine}");
        paint(&mut p, 9, 0, 2);
        paint(&mut p, 10, 0, 13);
        assert_eq!(
            block_errors(&p),
            vec![Some(Rect::new(8, 0, 8, 1))],
            "{machine} : seul le segment (1, 0) a trois couleurs"
        );
    }
}

#[test]
fn graphic2_converts_losslessly_between_the_three_machines() {
    let mut p = g2("coleco-adam", Size::new(16, 8));
    for pt in Size::new(16, 8).rect().points() {
        let code = if pt.x % 3 == 0 {
            0
        } else {
            (pt.x / 8) as u32 * 5 + 1 + (pt.y % 2) as u32
        };
        paint(&mut p, pt.x, pt.y, code);
    }
    assert!(!validate_project(&p).has_errors());
    let msx = convert_project(&p, "msx1", "sw-graphic2", ConversionOptions::default()).unwrap();
    assert!(msx.losses.is_empty(), "{:?}", msx.losses);
    let ti = convert_project(
        &msx.project,
        "ti99",
        "sw-graphic2",
        ConversionOptions::default(),
    )
    .unwrap();
    assert!(ti.losses.is_empty() && !ti.report.has_errors());
    let back = convert_project(
        &ti.project,
        "coleco-adam",
        "sw-graphic2",
        ConversionOptions::default(),
    )
    .unwrap()
    .project;
    assert_eq!(back.sheets, p.sheets);
    assert_eq!(back.palettes, p.palettes);
}

#[test]
fn hardware_modes_and_graphic2_convert_with_reported_losses() {
    for machine in ["msx1", "ti99"] {
        // hw-sprite (une couleur, index 0 transparent) → Graphic II → retour :
        // aller et retour sans perte (le transparent devient le masque).
        let (_, m) = find_mode(machine, "hw-sprite").unwrap();
        let mut p = Project::new(
            "s",
            machine,
            "hw-sprite",
            default_palette(m),
            Size::new(16, 16),
            0,
        )
        .unwrap();
        for pt in Size::new(16, 16).rect().points() {
            if (pt.x + pt.y) % 3 == 0 {
                p.frame_mut(fr()).unwrap().pixels.set(pt, 1);
            }
        }
        let g = convert_project(&p, machine, "sw-graphic2", ConversionOptions::default()).unwrap();
        assert!(!g.report.has_errors(), "{machine}");
        let f = g.project.frame(fr()).unwrap();
        assert!(f.is_opaque(Point::new(0, 0), Transparency::Mask));
        assert!(!f.is_opaque(Point::new(1, 0), Transparency::Mask));
        let back = convert_project(
            &g.project,
            machine,
            "hw-sprite",
            ConversionOptions::default(),
        )
        .unwrap();
        assert_eq!(back.project.sheets, p.sheets, "{machine}");

        // hw-composite à trois plans → Graphic II : sprite aplati (perte
        // signalée) ; trois couleurs par segment : erreurs, puis réparation
        // explicite.
        let (_, mc) = find_mode(machine, "hw-composite").unwrap();
        let mut q = Project::new(
            "c",
            machine,
            "hw-composite",
            default_palette(mc),
            Size::new(16, 16),
            0,
        )
        .unwrap();
        q.sheets[0].sprites[0].layers = Some(LayerStack::new(
            (1..=3).map(|slot| LayerKind::TmsPlane { slot }),
        ));
        for pt in Size::new(16, 16).rect().points() {
            q.frame_mut(fr())
                .unwrap()
                .pixels
                .set(pt, ((pt.x + pt.y) % 4) as u32);
        }
        let c = convert_project(&q, machine, "sw-graphic2", ConversionOptions::default()).unwrap();
        assert!(
            c.losses.iter().any(|l| l.contains("aplati")),
            "{:?}",
            c.losses
        );
        assert!(!block_errors(&c.project).is_empty());
        let r = convert_project(
            &q,
            machine,
            "sw-graphic2",
            ConversionOptions {
                repair_blocks: true,
            },
        )
        .unwrap();
        assert!(!r.report.has_errors(), "{:?}", r.report.diagnostics);

        // Graphic II à plusieurs couleurs → sprite monochrome : couleurs
        // perdues, signalées.
        let mut many = g2(machine, Size::new(16, 16));
        for pt in Size::new(16, 16).rect().points() {
            paint(&mut many, pt.x, pt.y, if pt.x < 8 { 6 } else { 15 });
        }
        let h = convert_project(&many, machine, "hw-sprite", ConversionOptions::default()).unwrap();
        assert!(!h.losses.is_empty(), "{machine}");
        assert_eq!(h.project.mode, "hw-sprite");
    }
}

#[test]
fn conversions_from_other_machines_to_the_msx1_and_ti99_are_repaired() {
    let sources = [
        ("pc-modern", "rgba32"),
        ("thomson-mo5", "sw-attr8x1"),
        ("zx-spectrum", "sw-attr8x8"),
        ("c64", "hw-multicolor"),
        ("coleco-adam", "hw-composite"),
    ];
    for target in ["msx1", "ti99"] {
        for (machine, mode_id) in sources {
            let Some((_, m)) = find_mode(machine, mode_id) else {
                panic!("{machine}/{mode_id} absent");
            };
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
                target,
                "sw-graphic2",
                ConversionOptions {
                    repair_blocks: true,
                },
            )
            .unwrap();
            assert_eq!(
                (c.project.machine.as_str(), c.project.mode.as_str()),
                (target, "sw-graphic2")
            );
            assert!(
                !c.report.has_errors(),
                "{machine}/{mode_id} → {target} : {:?}",
                c.report.diagnostics
            );
        }
    }
}
