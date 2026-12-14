//! Test d'intégration : créer → dessiner → animer → sauvegarder → recharger
//! → exporter → vérifier les métadonnées, pour un profil PC moderne et un
//! profil rétro contraint (ZX Spectrum, Commodore Plus/4 multicolore, Coleco
//! ADAM en Graphic II, Micronique Hector, Atari 600XL et 800XL), plus la
//! non-régression d'une conversion de machine.

// Fichier de test : les fonctions utilitaires (non marquées #[test]) peuvent
// aussi utiliser unwrap (CLAUDE.md §4 autorise unwrap dans les tests).
#![allow(clippy::unwrap_used)]

use sprite_core::tools::paint_points;
use sprite_core::tools::shapes::{circle_filled, line};
use sprite_core::{Edit, History, Ink, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::spectrum;
use sprite_formats::png_io::decode_png;
use sprite_formats::project_file::{load_project, save_project};
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::model::{default_fill, default_palette};
use sprite_hardware::validate::validate_project;
use sprite_hardware::{ColorContext, find_mode};

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("sprite-it-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn new_project(machine: &str, mode: &str, size: Size) -> Project {
    let (_, m) = find_mode(machine, mode).unwrap();
    Project::new(
        "Intégration",
        machine,
        mode,
        default_palette(m),
        size,
        default_fill(m),
    )
    .unwrap()
}

#[test]
fn spectrum_full_workflow() {
    let (_, mode) = find_mode("zx-spectrum", "sw-attr8x8").unwrap();
    let mut p = new_project("zx-spectrum", "sw-attr8x8", Size::new(16, 16));
    let mut h = History::default();
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);

    // Dessin : un disque jaune brillant, contour transparent.
    let before = p.frame(fr0).unwrap().clone();
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in Size::new(16, 16).rect().points() {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
        paint_points(
            f,
            circle_filled(Point::new(7, 7), 6),
            Ink::Color(14),
            mode.transparency,
        );
    }
    let after = p.frame(fr0).unwrap().clone();
    h.record(Edit::Frame {
        at: fr0,
        delta: sprite_core::FrameDelta::between(&before, &after).unwrap(),
    });

    // Animation : copie de la frame, décalée d'un pixel.
    let copy =
        sprite_core::tools::transform::shift(&after, 1, 0, false, mode.transparency).unwrap();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    p.sheets[0].sprites[0].animations[0].fps = 12.0;
    assert!(!validate_project(&p).has_errors());

    // Sauvegarde / rechargement sans perte.
    let dir = temp_dir("zx");
    let path = dir.join("heros.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    // Export natif et décodage inverse.
    let files = run_export(&back, "zx-linear", &ExportScope::Project).unwrap();
    let zxs = files.iter().find(|f| f.name.ends_with(".zxs")).unwrap();
    let per_frame = spectrum::encoded_len(Size::new(16, 16), true);
    assert_eq!(zxs.bytes.len(), 2 * per_frame);
    let ctx = ColorContext::for_sprite(mode, &back, &back.sheets[0].sprites[0]);
    let decoded = spectrum::decode_frame(&zxs.bytes[..per_frame], Size::new(16, 16), true).unwrap();
    let f0 = back.frame(fr0).unwrap();
    for pt in Size::new(16, 16).rect().points() {
        let d = decoded[(pt.y * 16 + pt.x) as usize];
        assert_eq!(d.is_some(), f0.is_opaque(pt, mode.transparency));
        if let Some(code) = d {
            assert_eq!(ctx.rgba(code as u32), ctx.rgba(f0.pixels.get(pt).unwrap()));
        }
    }

    // Atlas générique + métadonnées.
    let files = run_export(&back, "png-atlas", &ExportScope::Project).unwrap();
    let png = files.iter().find(|f| f.name.ends_with(".png")).unwrap();
    let img = decode_png(&png.bytes).unwrap();
    assert_eq!((img.size.width, img.size.height), (33, 16));
    let txt = String::from_utf8(
        files
            .iter()
            .find(|f| f.name.ends_with(".txt"))
            .unwrap()
            .bytes
            .clone(),
    )
    .unwrap();
    assert!(txt.contains("sprite1\tdéfaut\t1\t17\t0\t16\t16\t0\t0\t12\tboucle\tavant"));
    let json = String::from_utf8(
        files
            .iter()
            .find(|f| f.name.ends_with(".json"))
            .unwrap()
            .bytes
            .clone(),
    )
    .unwrap();
    assert!(json.contains("\"fps\": 12.0"));
    std::fs::remove_dir_all(dir).unwrap();
}

/// Commodore Plus/4 multicolore : registres communs choisis, dessin,
/// deuxième frame, sauvegarde et rechargement sans perte, export natif
/// relu par le modèle d'écran du TED, atlas PNG.
#[test]
fn plus4_multicolor_full_workflow() {
    use sprite_formats::native::plus4::{Plus4Mode, Screen, cells, encoded_len};
    let (_, mode) = find_mode("plus4", "sw-multicolor").unwrap();
    let size = Size::new(8, 16);
    let mut p = new_project("plus4", "sw-multicolor", size);
    // $FF15 = rouge luminance 3, $FF16 = jaune luminance 6.
    p.palettes[0].entries[0] = sprite_core::HwColor(0x32);
    p.palettes[0].entries[1] = sprite_core::HwColor(0x67);
    let idx = |p: &Project, code: u32| {
        (p.palettes[0].entries[2..]
            .iter()
            .position(|c| c.0 == code)
            .unwrap()
            + 2) as u32
    };
    let (green, blue) = (idx(&p, 0x45), idx(&p, 0x56));
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in size.rect().points() {
            let ink = match (pt.x + pt.y) % 5 {
                0 => Ink::Erase,
                1 => Ink::Color(0),
                2 => Ink::Color(1),
                3 => Ink::Color(green),
                _ => Ink::Color(blue),
            };
            f.paint(pt, ink, mode.transparency);
        }
    }
    let copy =
        sprite_core::tools::transform::shift(p.frame(fr0).unwrap(), 4, 0, true, mode.transparency)
            .unwrap();
    let mut h = History::default();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    let report = validate_project(&p);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);

    let dir = temp_dir("plus4");
    let path = dir.join("ted.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    let files = run_export(&back, "plus4-bitmap", &ExportScope::Project).unwrap();
    let p4s = files.iter().find(|f| f.name.ends_with(".p4s")).unwrap();
    let per_frame = encoded_len(Plus4Mode::Multicolor, size);
    assert_eq!(p4s.bytes.len(), 2 * per_frame);
    let manifest = files
        .iter()
        .find(|f| f.name.ends_with(".manifest.txt"))
        .unwrap();
    let text = String::from_utf8_lossy(&manifest.bytes);
    assert!(
        text.contains("$FF15 = $32 (paire 00), $FF16 = $67 (paire 11)"),
        "{text}"
    );
    // Chaque frame, appliquée à un écran modèle, montre ses pixels opaques.
    let ctx = ColorContext::for_sprite(mode, &back, &back.sheets[0].sprites[0]);
    let (cw, ch) = cells(Plus4Mode::Multicolor, size);
    for k in 0..2 {
        let mut screen = Screen::filled([0; 8], 0x11, 0x11, 0x32, 0x67);
        screen
            .draw(&p4s.bytes[k * per_frame..], cw, ch, 0, 0)
            .unwrap();
        let f = back.frame(SpriteRef::new(0, 0).anim(0).frame(k)).unwrap();
        for pt in size.rect().points() {
            if f.is_opaque(pt, mode.transparency) {
                let want = ctx.codes[f.pixels.get(pt).unwrap() as usize].0;
                let got = screen.pixel(Plus4Mode::Multicolor, pt.x as u32, pt.y as u32);
                assert_eq!(got, want, "frame {k} {pt:?}");
            }
        }
    }
    let files = run_export(&back, "png-atlas", &ExportScope::Project).unwrap();
    assert!(files.iter().any(|f| f.name.ends_with(".png")));
    std::fs::remove_dir_all(dir).unwrap();
}

/// Micronique Hector HR : demi-teinte sur le registre 2, dessin, deuxième
/// frame décalée, sauvegarde et rechargement sans perte, export natif relu
/// par le modèle de la mémoire vidéo à une colonne non multiple de 4,
/// programme d'exemple, programme Forth (données, cassette, modèle de
/// `AFFICHE` et `RESTAURE`).
#[test]
fn hector_full_workflow() {
    use sprite_formats::native::hector::{Screen, encoded_len};
    let (_, mode) = find_mode("hector", "sw-hr").unwrap();
    let size = Size::new(10, 7);
    let mut p = new_project("hector", "sw-hr", size);
    // Registres : bleu, noir, vert demi-teinte, blanc.
    p.palettes[0].entries = [4, 0, 10, 7].map(sprite_core::HwColor).to_vec();
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in size.rect().points() {
            let ink = match (pt.x * 2 + pt.y) % 5 {
                0 => Ink::Erase,
                v => Ink::Color((v - 1) as u32),
            };
            f.paint(pt, ink, mode.transparency);
        }
    }
    let copy =
        sprite_core::tools::transform::shift(p.frame(fr0).unwrap(), 3, 0, true, mode.transparency)
            .unwrap();
    let mut h = History::default();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    let report = validate_project(&p);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);

    let dir = temp_dir("hector");
    let path = dir.join("hector.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    let files = run_export(&back, "hector-hr", &ExportScope::Project).unwrap();
    let hhr = files.iter().find(|f| f.name.ends_with(".hhr")).unwrap();
    let per_frame = encoded_len(size);
    assert_eq!(hhr.bytes.len(), 2 * per_frame);
    let manifest = files
        .iter()
        .find(|f| f.name.ends_with(".manifest.txt"))
        .unwrap();
    let text = String::from_utf8_lossy(&manifest.bytes);
    // $1000 = 4 | 2 << 3 ; $1800 = 0 | 7 << 3 | demi-teinte << 6.
    assert!(text.contains("$1000 = $14, $1800 = $78"), "{text}");
    let ctx = ColorContext::for_sprite(mode, &back, &back.sheets[0].sprites[0]);
    for k in 0..2 {
        let mut screen = Screen::filled(&[0xFF]);
        let (x0, y0) = (37, 101);
        assert!(screen.draw(&hhr.bytes[k * per_frame..], x0, y0).unwrap());
        let f = back.frame(SpriteRef::new(0, 0).anim(0).frame(k)).unwrap();
        for pt in size.rect().points() {
            let got = screen.value(x0 + pt.x as u32, y0 + pt.y as u32);
            if f.is_opaque(pt, mode.transparency) {
                let v = f.pixels.get(pt).unwrap();
                assert_eq!(u32::from(got), v, "frame {k} {pt:?}");
                assert!(ctx.codes.get(v as usize).is_some());
            } else {
                assert_eq!(got, 3, "fond conservé, frame {k} {pt:?}");
            }
        }
    }
    let files = run_export(&back, "hector-asm", &ExportScope::Project).unwrap();
    assert!(files.iter().any(|f| f.name == "exemple.asm"));
    // Programme Forth (ADR-082) : données `H,` = octets `hector-hr`,
    // cassette = texte, et l'affichage du modèle du programme garde le fond.
    let files = run_export(&back, "hector-forth", &ExportScope::Project).unwrap();
    let fth = files.iter().find(|f| f.name.ends_with(".fth")).unwrap();
    let text = String::from_utf8(fth.bytes.clone()).unwrap();
    let hex: String = text.lines().filter_map(|l| l.strip_prefix("H, ")).collect();
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    assert_eq!(bytes, hhr.bytes);
    let tape = files.iter().find(|f| f.name.ends_with(".for")).unwrap();
    let screens = sprite_formats::native::hector_for::read(&tape.bytes).unwrap();
    let lines: Vec<&str> = screens
        .iter()
        .flat_map(|s| s.lines.iter().map(String::as_str))
        .filter(|l| *l != "-->")
        .collect();
    assert_eq!(lines.join("\n") + "\n", text);
    assert!(
        text.contains(": COULEURS 4 0 2 7 COLOR 0 BRIGHT ;"),
        "{text}"
    );
    let manifest = files
        .iter()
        .find(|f| f.name.ends_with(".manifest.txt"))
        .unwrap();
    let m = String::from_utf8_lossy(&manifest.bytes);
    assert!(m.contains("$1000 = $14 et $1800 = $78"), "{m}");
    use sprite_formats::forth::hector::{Model, SpriteData};
    let data = [SpriteData {
        size,
        frames: vec![
            hhr.bytes[..per_frame].to_vec(),
            hhr.bytes[per_frame..].to_vec(),
        ],
    }];
    let mut model = Model::new(&data, 1);
    let bg = model.screen.clone();
    assert!(model.affiche(37, 101, 0, 1, 0));
    let f1 = back.frame(SpriteRef::new(0, 0).anim(0).frame(1)).unwrap();
    for pt in size.rect().points() {
        let got = model.screen.value(37 + pt.x as u32, 101 + pt.y as u32);
        let want = if f1.is_opaque(pt, mode.transparency) {
            f1.pixels.get(pt).unwrap() as u8
        } else {
            bg.value(37 + pt.x as u32, 101 + pt.y as u32)
        };
        assert_eq!(got, want, "{pt:?}");
    }
    model.restaure(0);
    assert_eq!(model.screen, bg);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Camputers Lynx (ADR-084) : dessin aux 8 couleurs avec trous, deuxième
/// frame décalée, sauvegarde et rechargement sans perte, export natif relu
/// par le décodeur inverse et par le modèle de la mémoire vidéo à une
/// colonne non multiple de 8 (48K et 128K), programme d'exemple, puis
/// conversion du 48K au 128K.
#[test]
fn lynx_full_workflow() {
    use sprite_formats::native::lynx::{Screen, decode_frame, encoded_len};
    let (_, mode) = find_mode("lynx", "sw-48k").unwrap();
    let size = Size::new(11, 6);
    let mut p = new_project("lynx", "sw-48k", size);
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in size.rect().points() {
            let ink = match (pt.x * 3 + pt.y) % 9 {
                8 => Ink::Erase,
                v => Ink::Color(v as u32),
            };
            f.paint(pt, ink, mode.transparency);
        }
    }
    let copy =
        sprite_core::tools::transform::shift(p.frame(fr0).unwrap(), 5, 1, true, mode.transparency)
            .unwrap();
    let mut h = History::default();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    let report = validate_project(&p);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);

    let dir = temp_dir("lynx");
    let path = dir.join("lynx.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    let files = run_export(&back, "lynx-planar", &ExportScope::Project).unwrap();
    let lyp = files.iter().find(|f| f.name.ends_with(".lyp")).unwrap();
    let per_frame = encoded_len(size);
    assert_eq!(lyp.bytes.len(), 2 * per_frame);
    for k in 0..2 {
        let bytes = &lyp.bytes[k * per_frame..(k + 1) * per_frame];
        let f = back.frame(SpriteRef::new(0, 0).anim(0).frame(k)).unwrap();
        let (dsize, px) = decode_frame(bytes).unwrap();
        assert_eq!(dsize, size);
        for (bpl, x0) in [(32, 37u32), (64, 413)] {
            let mut screen = Screen::filled(bpl, &[[0xFF, 0x00, 0xFF]]); // magenta
            let y0 = 101;
            assert!(screen.draw(bytes, x0, y0).unwrap());
            for pt in size.rect().points() {
                let got = screen.value(x0 + pt.x as u32, y0 + pt.y as u32);
                let i = (pt.y as u32 * size.width + pt.x as u32) as usize;
                if f.is_opaque(pt, mode.transparency) {
                    let v = f.pixels.get(pt).unwrap();
                    assert_eq!(u32::from(got), v, "frame {k} {pt:?}");
                    assert_eq!(px[i], Some(got));
                } else {
                    assert_eq!(got, 5, "fond conservé, frame {k} {pt:?}");
                    assert_eq!(px[i], None);
                }
            }
        }
    }
    let files = run_export(&back, "lynx-asm", &ExportScope::Project).unwrap();
    assert!(files.iter().any(|f| f.name == "exemple.asm"));
    assert!(files.iter().any(|f| f.name == "lynx_draw.asm"));

    // Programme Lynx BASIC : cassette relue (programme puis code), frames
    // lynx-planar en fin de bloc de code, bloc collé sous HIMEM.
    let files = run_export(&back, "lynx-basic", &ExportScope::Project).unwrap();
    let tap = files.iter().find(|f| f.name.ends_with(".tap")).unwrap();
    let blocks = sprite_formats::native::lynx_tap::read_blocks(&tap.bytes).unwrap();
    let [
        sprite_formats::native::lynx_tap::Block::Basic(prog),
        sprite_formats::native::lynx_tap::Block::Code(code),
    ] = &blocks[..]
    else {
        panic!("blocs {blocks:?}");
    };
    assert_eq!(prog.program.last(), Some(&0x80));
    assert_eq!(usize::from(code.load) + code.data.len(), 0x9FF8);
    assert!(
        code.data
            .ends_with(&lyp.bytes[lyp.bytes.len() - per_frame..])
    );
    let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
    let text = String::from_utf8_lossy(&bas.bytes);
    assert!(text.contains(&format!("RESERVE {}", code.load)), "{text}");
    assert!(text.contains(&format!("CALL {}", code.load)), "{text}");

    // Du 48K au 128K : mêmes octets (le format ne dépend pas du modèle).
    let c = convert_project(&back, "lynx", "sw-128k", ConversionOptions::default()).unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    let files = run_export(&c.project, "lynx-planar", &ExportScope::Project).unwrap();
    let again = files.iter().find(|f| f.name.ends_with(".lyp")).unwrap();
    assert_eq!(again.bytes, lyp.bytes);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Exelvision EXL 100 (ADR-096) : dessin aux 8 couleurs avec trous,
/// deuxième frame décalée, sauvegarde et rechargement sans perte, export
/// `exl100-bitmap` relu par le décodeur inverse et par le modèle de la page
/// graphique, programme d'exemple (binaire et source), programme
/// `exl100-basic` (frames redéposées par `CALL POKE`, programme tokenisé),
/// puis conversion vers le Lynx (mêmes couleurs, autre numérotation) et
/// retour.
#[test]
fn exl100_full_workflow() {
    use sprite_formats::native::exl100::{Screen, decode_frame, encoded_len};
    let (_, mode) = find_mode("exl100", "sw-graphic").unwrap();
    let size = Size::new(11, 6);
    let mut p = new_project("exl100", "sw-graphic", size);
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in size.rect().points() {
            let ink = match (pt.x * 3 + pt.y) % 9 {
                8 => Ink::Erase,
                v => Ink::Color(v as u32),
            };
            f.paint(pt, ink, mode.transparency);
        }
    }
    let copy =
        sprite_core::tools::transform::shift(p.frame(fr0).unwrap(), 5, 1, true, mode.transparency)
            .unwrap();
    let mut h = History::default();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    assert!(!validate_project(&p).has_errors());

    let dir = temp_dir("exl100");
    let path = dir.join("exl100.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    let files = run_export(&back, "exl100-bitmap", &ExportScope::Project).unwrap();
    let exb = files.iter().find(|f| f.name.ends_with(".exb")).unwrap();
    let per_frame = encoded_len(size);
    assert_eq!(exb.bytes.len(), 2 * per_frame);
    for k in 0..2 {
        let bytes = &exb.bytes[k * per_frame..(k + 1) * per_frame];
        let f = back.frame(SpriteRef::new(0, 0).anim(0).frame(k)).unwrap();
        let (dsize, px) = decode_frame(bytes).unwrap();
        assert_eq!(dsize, size);
        let mut screen = Screen::filled(0, |_, _| 5); // fond magenta
        let (col, y0) = (17, 101);
        assert!(screen.draw(bytes, col, y0).unwrap());
        for pt in size.rect().points() {
            let got = screen.colour(8 * col + pt.x as u32, y0 + pt.y as u32);
            let i = (pt.y as u32 * size.width + pt.x as u32) as usize;
            if f.is_opaque(pt, mode.transparency) {
                assert_eq!(
                    u32::from(got),
                    f.pixels.get(pt).unwrap(),
                    "frame {k} {pt:?}"
                );
                assert_eq!(px[i], Some(got));
            } else {
                assert_eq!(got, 5, "fond conservé, frame {k} {pt:?}");
                assert_eq!(px[i], None);
            }
        }
    }
    let files = run_export(&back, "exl100-asm", &ExportScope::Project).unwrap();
    let bin = files.iter().find(|f| f.name == "exemple.bin").unwrap();
    assert!(bin.bytes.len() <= 768);
    assert!(bin.bytes.ends_with(&exb.bytes[..per_frame]));
    assert!(files.iter().any(|f| f.name == "exemple.asm"));
    assert!(files.iter().any(|f| f.name == "exl100_draw.asm"));

    // Programme ExelBASIC (ADR-097) : chaque frame est redéposée dans le
    // tampon par les CALL POKE de son sous-programme ; lignes de 80
    // caractères au plus ; tokenisation sans erreur.
    let files = run_export(&back, "exl100-basic", &ExportScope::Project).unwrap();
    let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
    let text = String::from_utf8_lossy(&bas.bytes).into_owned();
    assert!(text.lines().all(|l| l.len() <= 80), "{text}");
    let pokes = |frame: usize| -> Vec<u8> {
        // Sous-programmes des frames : après la ligne qui appelle DRAW
        // (CALL POKE(PX,X,Y) ; PX = >C5F5), un par RETURN.
        let mut out = Vec::new();
        let mut k = 0;
        let mut on = false;
        for l in text.lines() {
            let body = l.split_once(' ').unwrap().1;
            if body.starts_with("CALL POKE(50677,X,Y)") {
                on = true;
                continue;
            }
            if !on {
                continue;
            }
            let body = body.trim_end_matches(":RETURN");
            if let Some(args) = body
                .strip_prefix("CALL POKE(")
                .and_then(|b| b.strip_suffix(')'))
            {
                // Premier argument : adresse dans le tampon.
                let v = args.split(',').skip(1).map(|a| a.parse::<u8>().unwrap());
                if k == frame {
                    out.extend(v);
                }
            }
            if l.ends_with("RETURN") {
                k += 1;
            }
        }
        out
    };
    for k in 0..2 {
        assert_eq!(
            pokes(k),
            exb.bytes[k * per_frame..(k + 1) * per_frame],
            "frame {k}"
        );
    }
    assert!(
        sprite_formats::basic::exl100::tokenize(
            sprite_formats::basic::exl100::Dialect::ExelBasic,
            &text
        )
        .is_ok()
    );

    // Vers le Lynx et retour : mêmes couleurs RVB, mêmes octets.
    let c = convert_project(&back, "lynx", "sw-48k", ConversionOptions::default()).unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    let r = convert_project(
        &c.project,
        "exl100",
        "sw-graphic",
        ConversionOptions::default(),
    )
    .unwrap();
    let files = run_export(&r.project, "exl100-bitmap", &ExportScope::Project).unwrap();
    let again = files.iter().find(|f| f.name.ends_with(".exb")).unwrap();
    assert_eq!(again.bytes, exb.bytes);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Atari 600XL et 800XL : sprite logiciel en GRAPHICS 15 (deux frames,
/// annulation, sauvegarde et rechargement), export `atari-bitmap` relu par le
/// modèle d'écran à chaque décalage, programme d'exemple, conversion vers
/// GRAPHICS 7 ; joueur matériel exporté en `atari-player` et relu.
#[test]
fn atari_xl_full_workflow() {
    use sprite_formats::native::atari8::{Bitmap, Screen, decode_player};
    let (_, mode) = find_mode("atari-xl", "sw-gr15").unwrap();
    let size = Size::new(13, 7);
    let mut p = new_project("atari-xl", "sw-gr15", size);
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in size.rect().points() {
            let ink = match (pt.x + 2 * pt.y) % 5 {
                4 => Ink::Erase,
                v => Ink::Color(v as u32),
            };
            f.paint(pt, ink, mode.transparency);
        }
    }
    let copy =
        sprite_core::tools::transform::shift(p.frame(fr0).unwrap(), 3, 2, true, mode.transparency)
            .unwrap();
    let mut h = History::default();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    // Une troisième frame annulée ne doit rien laisser.
    let extra = p.frame(fr0).unwrap().clone();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 2,
            frame: Box::new(extra),
        },
    )
    .unwrap();
    assert!(h.undo(&mut p).unwrap().is_some());
    assert_eq!(
        p.sprite(SpriteRef::new(0, 0)).unwrap().animations[0]
            .frames
            .len(),
        2
    );
    let report = validate_project(&p);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);

    let dir = temp_dir("atari-xl");
    let path = dir.join("atari.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    let bitmap = Bitmap::of_mode("sw-gr15").unwrap();
    let per_frame = bitmap.encoded_len(size);
    let files = run_export(&back, "atari-bitmap", &ExportScope::Project).unwrap();
    let a8b = files.iter().find(|f| f.name.ends_with(".a8b")).unwrap();
    assert_eq!(a8b.bytes.len(), 2 * per_frame);
    for k in 0..2 {
        let bytes = &a8b.bytes[k * per_frame..(k + 1) * per_frame];
        let f = back.frame(SpriteRef::new(0, 0).anim(0).frame(k)).unwrap();
        // x = 20 à 23 : les quatre décalages du bloc.
        for x0 in 20..24u32 {
            let mut screen = Screen::filled(bitmap, [0x1B, 0xE4]);
            let before = screen.clone();
            let y0 = 50;
            assert!(screen.draw(bytes, x0, y0).unwrap());
            for pt in size.rect().points() {
                let (x, y) = (x0 + pt.x as u32, y0 + pt.y as u32);
                let got = screen.value(x, y);
                if f.is_opaque(pt, mode.transparency) {
                    assert_eq!(
                        u32::from(got),
                        f.pixels.get(pt).unwrap(),
                        "frame {k} {pt:?}"
                    );
                } else {
                    assert_eq!(got, before.value(x, y), "fond conservé, frame {k} {pt:?}");
                }
            }
            // Hors de l'écran : refus, rien d'écrit.
            let mut out = before.clone();
            assert!(!out.draw(bytes, 160 - 12, 0).unwrap());
            assert_eq!(out, before);
        }
    }
    let files = run_export(&back, "atari-bitmap-asm", &ExportScope::Project).unwrap();
    assert!(files.iter().any(|f| f.name == "atari_draw.s"));
    assert!(files.iter().any(|f| f.name == "exemple.s"));
    // Programme Atari BASIC (ADR-087) : texte, double ATASCII, fichier de
    // SAVE dont l'en-tête décrit la mémoire qui suit.
    let files = run_export(&back, "atari-basic", &ExportScope::Project).unwrap();
    let text = files.iter().find(|f| f.name.ends_with("_lst.txt")).unwrap();
    let lst = files.iter().find(|f| f.name.ends_with(".lst")).unwrap();
    let bas = files.iter().find(|f| f.name.ends_with(".BAS")).unwrap();
    let ascii: Vec<u8> = text
        .bytes
        .iter()
        .map(|&b| if b == b'\n' { 0x9B } else { b })
        .collect();
    assert_eq!(lst.bytes, ascii);
    let word = |i: usize| usize::from(u16::from_le_bytes([bas.bytes[2 * i], bas.bytes[2 * i + 1]]));
    assert_eq!((word(0), word(1)), (0, 0x100));
    assert_eq!(word(6) - word(1), bas.bytes.len() - 14);
    assert!(String::from_utf8_lossy(&text.bytes).contains("GRAPHICS 15+16"));

    // GRAPHICS 15 → GRAPHICS 7 : même codage, mêmes octets.
    let c = convert_project(&back, "atari-xl", "sw-gr7", ConversionOptions::default()).unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    let files = run_export(&c.project, "atari-bitmap", &ExportScope::Project).unwrap();
    let again = files.iter().find(|f| f.name.ends_with(".a8b")).unwrap();
    assert_eq!(again.bytes, a8b.bytes);

    // Joueur matériel : 8 pixels de large, bit 7 = pixel de gauche.
    let (_, pm) = find_mode("atari-xl", "hw-player").unwrap();
    let psize = Size::new(8, 10);
    let mut q = new_project("atari-xl", "hw-player", psize);
    {
        let f = q.frame_mut(fr0).unwrap();
        for pt in psize.rect().points() {
            if (pt.x * pt.y + pt.x) % 3 == 0 {
                f.paint(pt, Ink::Color(1), pm.transparency);
            }
        }
    }
    let files = run_export(&q, "atari-pmg", &ExportScope::Project).unwrap();
    let apm = files.iter().find(|f| f.name.ends_with(".apm")).unwrap();
    let (hh, rows) = decode_player(&apm.bytes).unwrap();
    assert_eq!(hh, psize.height);
    let f = q.frame(fr0).unwrap();
    for pt in psize.rect().points() {
        let bit = rows[pt.y as usize] >> (7 - pt.x) & 1;
        assert_eq!(bit == 1, f.is_opaque(pt, pm.transparency), "{pt:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Dragon 32 et 64 (ADR-088) : dessin aux 4 couleurs du PMODE 3 avec trous,
/// deuxième frame décalée, sauvegarde et rechargement sans perte, export
/// `dragon-bitmap` relu par le modèle de l'écran à chaque décalage,
/// cassette d'exemple relue, programme `dragon-basic` (frames en `DATA`,
/// cassette tokenisée), conversion vers l'autre jeu de couleurs (CSS 1)
/// avec les mêmes valeurs de pixels, puis vers PMODE 4.
#[test]
fn dragon_full_workflow() {
    use sprite_formats::native::dragon::{Screen, encoded_len, read_cas};
    use sprite_hardware::profiles::dragon::graphics_of;
    let (_, mode) = find_mode("dragon", "sw-pmode3-css0").unwrap();
    let g = graphics_of(mode.id).unwrap();
    let size = Size::new(11, 6);
    let mut p = new_project("dragon", "sw-pmode3-css0", size);
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in size.rect().points() {
            let ink = match (pt.x * 3 + pt.y) % 5 {
                4 => Ink::Erase,
                v => Ink::Color(v as u32),
            };
            f.paint(pt, ink, mode.transparency);
        }
    }
    let copy =
        sprite_core::tools::transform::shift(p.frame(fr0).unwrap(), 3, 1, true, mode.transparency)
            .unwrap();
    let mut h = History::default();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    let report = validate_project(&p);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);

    let dir = temp_dir("dragon");
    let path = dir.join("dragon.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    let files = run_export(&back, "dragon-bitmap", &ExportScope::Project).unwrap();
    let dgb = files.iter().find(|f| f.name.ends_with(".dgb")).unwrap();
    let per_frame = encoded_len(g, size);
    assert_eq!(dgb.bytes.len(), 2 * per_frame);
    for k in 0..2 {
        let bytes = &dgb.bytes[k * per_frame..(k + 1) * per_frame];
        let f = back.frame(SpriteRef::new(0, 0).anim(0).frame(k)).unwrap();
        for x0 in [40u32, 41, 42, 43] {
            let mut screen = Screen::filled(g, [0xFF, 0xFF]); // valeur 3 partout
            let y0 = 101;
            assert!(screen.draw(bytes, x0, y0).unwrap());
            for pt in size.rect().points() {
                let got = screen.value(x0 + pt.x as u32, y0 + pt.y as u32);
                if f.is_opaque(pt, mode.transparency) {
                    assert_eq!(
                        u32::from(got),
                        f.pixels.get(pt).unwrap(),
                        "frame {k} {pt:?}"
                    );
                } else {
                    assert_eq!(got, 3, "fond conservé, frame {k} {pt:?}");
                }
            }
        }
    }
    let files = run_export(&back, "dragon-asm", &ExportScope::Project).unwrap();
    assert!(files.iter().any(|f| f.name == "dragon_draw.s"));
    assert!(files.iter().any(|f| f.name == "exemple.s"));
    let cas = files.iter().find(|f| f.name == "exemple.cas").unwrap();
    let tape = read_cas(&cas.bytes).unwrap();
    assert!(tape.data.ends_with(&dgb.bytes[..per_frame]));
    // Programme Dragon BASIC (ADR-089) : les deux frames en DATA, à la fin
    // du bloc ; cassette = texte tokenisé.
    let files = run_export(&back, "dragon-basic", &ExportScope::Project).unwrap();
    let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
    let text = String::from_utf8_lossy(&bas.bytes).into_owned();
    let data: Vec<u8> = text
        .lines()
        .filter_map(|l| l.split_once(" DATA "))
        .flat_map(|(_, d)| d.split(',').map(|v| v.parse::<u8>().unwrap()))
        .collect();
    assert!(data.ends_with(&dgb.bytes), "frames à la fin du bloc");
    assert!(text.contains("R=USR0(") && text.contains("PMODE 3,1:SCREEN 1,0"));
    let cas = files.iter().find(|f| f.name.ends_with(".cas")).unwrap();
    let tape = read_cas(&cas.bytes).unwrap();
    assert_eq!(
        tape.data,
        sprite_formats::basic::dragon::tokenize(&text, sprite_formats::basic::dragon::CAS_TXTTAB)
            .unwrap()
    );

    // Vers le CSS 1 : même codage, autres couleurs (pertes signalées).
    let c = convert_project(
        &back,
        "dragon",
        "sw-pmode3-css1",
        ConversionOptions::default(),
    )
    .unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    assert!(!c.losses.is_empty());
    // Vers PMODE 4 (2 couleurs) : conforme.
    let c4 = convert_project(
        &back,
        "dragon",
        "sw-pmode4-css0",
        ConversionOptions::default(),
    )
    .unwrap();
    assert!(!c4.report.has_errors(), "{:?}", c4.report.diagnostics);
    assert!(run_export(&c4.project, "dragon-bitmap", &ExportScope::Project).is_ok());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Acorn Electron, mode 2 (16 couleurs logiques parmi 8) : dessin, frame
/// décalée, palette modifiée, sauvegarde et rechargement sans perte,
/// export natif relu par le modèle d'écran pour chaque décalage, routine
/// et cassette `.uef` d'exemple, programme `electron-basic` (frames en
/// `DATA`, cassette tokenisée), conversions vers les modes 1 et 0.
#[test]
fn electron_full_workflow() {
    use sprite_core::HwColor;
    use sprite_formats::native::electron::{Screen, encoded_len, read_uef};
    use sprite_hardware::profiles::electron::graphics_of;
    let (_, mode) = find_mode("electron", "sw-mode2").unwrap();
    let g = graphics_of(mode.id).unwrap();
    let size = Size::new(11, 6);
    let mut p = new_project("electron", "sw-mode2", size);
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in size.rect().points() {
            let ink = match (pt.x * 3 + pt.y) % 17 {
                16 => Ink::Erase,
                v => Ink::Color(v as u32),
            };
            f.paint(pt, ink, mode.transparency);
        }
    }
    let copy =
        sprite_core::tools::transform::shift(p.frame(fr0).unwrap(), 3, 1, true, mode.transparency)
            .unwrap();
    let mut h = History::default();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    // Couleurs logiques 8 à 15 : autres couleurs physiques (la palette du
    // démarrage les rend clignotantes ; ici fixes).
    p.palettes[0].entries = (0..16).map(|i| HwColor((i * 5) % 8)).collect();
    let report = validate_project(&p);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);

    let dir = temp_dir("electron");
    let path = dir.join("electron.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    let files = run_export(&back, "electron-bitmap", &ExportScope::Project).unwrap();
    let elk = files.iter().find(|f| f.name.ends_with(".elk")).unwrap();
    let per_frame = encoded_len(g, size);
    assert_eq!(elk.bytes.len(), 2 * per_frame);
    for k in 0..2 {
        let bytes = &elk.bytes[k * per_frame..(k + 1) * per_frame];
        let f = back.frame(SpriteRef::new(0, 0).anim(0).frame(k)).unwrap();
        for (x0, y0) in [(40u32, 101u32), (41, 102), (148, 7)] {
            let mut screen = Screen::filled(g, [0xFF; 8]); // valeur 15 partout
            assert!(screen.draw(bytes, x0, y0).unwrap());
            for pt in size.rect().points() {
                let got = screen.value(x0 + pt.x as u32, y0 + pt.y as u32);
                if f.is_opaque(pt, mode.transparency) {
                    assert_eq!(got, f.pixels.get(pt).unwrap(), "frame {k} {pt:?}");
                } else {
                    assert_eq!(got, 15, "fond conservé, frame {k} {pt:?}");
                }
            }
        }
        // Une colonne de trop : refusée, écran intact.
        let mut screen = Screen::filled(g, [0; 8]);
        assert!(!screen.draw(bytes, 150, 0).unwrap());
        assert!((0..160).all(|x| screen.value(x, 0) == 0));
    }
    let files = run_export(&back, "electron-asm", &ExportScope::Project).unwrap();
    assert!(files.iter().any(|f| f.name == "electron_draw.s"));
    assert!(files.iter().any(|f| f.name == "exemple.s"));
    let uef = files.iter().find(|f| f.name == "exemple.uef").unwrap();
    let tape = read_uef(&uef.bytes).unwrap();
    assert!(tape.data.ends_with(&elk.bytes[..per_frame]));
    assert_eq!(tape.load, 0xFFFF_0E00);
    // Programme BBC BASIC (ADR-091) : les deux frames en DATA
    // hexadécimales, à la fin du bloc ; palette posée par VDU 19 ;
    // cassette = texte tokenisé.
    let files = run_export(&back, "electron-basic", &ExportScope::Project).unwrap();
    let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
    let text = String::from_utf8_lossy(&bas.bytes).into_owned();
    let data: Vec<u8> = text
        .lines()
        .filter_map(|l| l.split_once(" DATA "))
        .flat_map(|(_, d)| {
            (0..d.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&d[i..i + 2], 16).unwrap())
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(data.ends_with(&elk.bytes), "frames à la fin du bloc");
    assert!(text.contains("\n50 MODE 2\n") && text.contains("R%=USR(C%) AND 255"));
    assert!(text.contains("19,15,3,0,0,0"), "{text}");
    let uef = files.iter().find(|f| f.name.ends_with(".uef")).unwrap();
    let tape = read_uef(&uef.bytes).unwrap();
    assert_eq!(
        tape.data,
        sprite_formats::basic::electron::tokenize(&text).unwrap()
    );

    // Vers le mode 1 (4 couleurs) et le mode 0 (2 couleurs) : pertes
    // signalées, résultats conformes et exportables.
    for target in ["sw-mode1", "sw-mode0"] {
        let c = convert_project(&back, "electron", target, ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        assert!(!c.losses.is_empty(), "{target}");
        assert!(run_export(&c.project, "electron-bitmap", &ExportScope::Project).is_ok());
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Matra Alice, EF9345 bichrome (ADR-092) : dessin en cellules de 8×10
/// (deux couleurs, cellule transparente), deuxième frame décalée d'une
/// cellule, sauvegarde et rechargement sans perte, table des caractères
/// commune et frames relues par le modèle de l'EF9345, routine et cassette
/// `.c10` d'exemple, programme `alice-basic` (caractères et frames en
/// `DATA`, cassette tokenisée), conversion vers le quadrichrome et vers
/// l'Electron.
#[test]
fn alice_full_workflow() {
    use sprite_formats::native::alice::{BLANK_CODE, Screen, encoded_len, plain_attribute};
    use sprite_formats::native::dragon::read_cas;
    use sprite_hardware::ef9345::CellKind;
    let (_, mode) = find_mode("alice", "sw-bichrome").unwrap();
    let size = Size::new(24, 20);
    let mut p = new_project("alice", "sw-bichrome", size);
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in size.rect().points() {
            let (cx, cy) = (pt.x / 8, pt.y / 10);
            let ink = if (cx, cy) == (2, 1) {
                Ink::Erase
            } else {
                let n = (cx + 3 * cy) as u32;
                let bit = (pt.x * 2 + pt.y) % 5 < 2;
                Ink::Color(if bit { n % 8 } else { (n + 4) % 8 })
            };
            f.paint(pt, ink, mode.transparency);
        }
    }
    let copy =
        sprite_core::tools::transform::shift(p.frame(fr0).unwrap(), 8, 0, true, mode.transparency)
            .unwrap();
    let mut h = History::default();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    let report = validate_project(&p);
    assert!(!report.has_errors(), "{:?}", report.diagnostics);

    let dir = temp_dir("alice");
    let path = dir.join("alice.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    let files = run_export(&back, "alice-chars", &ExportScope::Project).unwrap();
    let alc = files.iter().find(|f| f.name.ends_with(".alc")).unwrap();
    let alf = files.iter().find(|f| f.name.ends_with(".alf")).unwrap();
    let per_frame = encoded_len(CellKind::Bichrome, size);
    assert_eq!(alf.bytes.len(), 2 * per_frame);
    for k in 0..2 {
        let bytes = &alf.bytes[k * per_frame..(k + 1) * per_frame];
        let f = back.frame(SpriteRef::new(0, 0).anim(0).frame(k)).unwrap();
        let mut screen = Screen::new();
        screen.dor = 0x34;
        screen.load_chars(&alc.bytes).unwrap();
        for row in 0..25 {
            let y = if row == 0 { 0 } else { 7 + row as u8 };
            for col in 0..40 {
                screen.krf(
                    y,
                    col,
                    [BLANK_CODE, 0x80, plain_attribute(CellKind::Bichrome, 7)],
                );
            }
        }
        assert!(screen.draw(bytes, 10, 4).unwrap());
        // Une colonne de trop : refusée.
        assert!(!screen.draw(bytes, 38, 0).unwrap());
        let img = screen.render().unwrap();
        for pt in size.rect().points() {
            let (x, y) = (8 + 80 + pt.x as usize, 20 + 40 + pt.y as usize);
            let want = if f.is_opaque(pt, mode.transparency) {
                f.pixels.get(pt).unwrap() as u8
            } else {
                7
            };
            assert_eq!(img[y * 336 + x], want, "frame {k} {pt:?}");
        }
    }
    let files = run_export(&back, "alice-asm", &ExportScope::Project).unwrap();
    assert!(files.iter().any(|f| f.name == "alice_sprite.s"));
    assert!(files.iter().any(|f| f.name == "exemple.s"));
    let tape = files.iter().find(|f| f.name == "exemple.c10").unwrap();
    let tape = read_cas(&tape.bytes).unwrap();
    assert!(tape.data.ends_with(&alf.bytes[..per_frame]));
    assert_eq!(tape.load, 0x3400);
    // Programme Micro Color BASIC (ADR-093) : table des caractères (sans
    // son compte) puis bloc finissant par les deux frames, en DATA
    // décimales ; cassette = texte tokenisé.
    let files = run_export(&back, "alice-basic", &ExportScope::Project).unwrap();
    let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
    let text = String::from_utf8_lossy(&bas.bytes).into_owned();
    let data: Vec<u8> = text
        .lines()
        .filter_map(|l| l.split_once(" DATA "))
        .flat_map(|(_, d)| {
            d.split(',')
                .map(|v| v.parse::<u8>().unwrap())
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(data.starts_with(&alc.bytes[2..]), "caractères en tête");
    assert!(data.ends_with(&alf.bytes), "frames à la fin du bloc");
    assert!(text.contains("POKE 48929,52:POKE 48936,132"), "{text}");
    let c10 = files.iter().find(|f| f.name.ends_with(".c10")).unwrap();
    let tape = read_cas(&c10.bytes).unwrap();
    assert_eq!(
        tape.data,
        sprite_formats::basic::alice::tokenize(&text, sprite_formats::basic::alice::TXTTAB)
            .unwrap()
    );

    // Vers le quadrichrome (même machine) et l'Electron : pertes
    // signalées, résultats conformes et exportables.
    let repair = ConversionOptions {
        repair_blocks: true,
    };
    let c = convert_project(&back, "alice", "sw-quadrichrome", repair).unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    assert!(!c.losses.is_empty());
    assert!(run_export(&c.project, "alice-chars", &ExportScope::Project).is_ok());
    let c = convert_project(&back, "electron", "sw-mode2", repair).unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    assert!(run_export(&c.project, "electron-bitmap", &ExportScope::Project).is_ok());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Philips VG 5000 (ADR-094) : projet bichrome de deux frames, sauvegarde et
/// rechargement, mêmes octets de caractères et de frames que l'Alice
/// (même circuit), frames relues par le modèle de l'EF9345 réglé comme le
/// programme d'exemple, cassette `.k7` (en-tête de la ROM, somme) chargée
/// en `$5000`, programme `vg5000-basic` (bloc en `DATA` : code, caractères,
/// frames ; cassette tokenisée), conversion vers le quadrichrome.
#[test]
fn vg5000_full_workflow() {
    use sprite_formats::native::ef9345::{BLANK_CODE, encoded_len, plain_attribute};
    use sprite_formats::native::vg5000::{ORG, read_k7, screen};
    use sprite_hardware::ef9345::CellKind;
    let (_, mode) = find_mode("vg5000", "sw-bichrome").unwrap();
    let size = Size::new(16, 20);
    let mut p = new_project("vg5000", "sw-bichrome", size);
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in size.rect().points() {
            let (cx, cy) = (pt.x / 8, pt.y / 10);
            let ink = if (cx, cy) == (1, 1) {
                Ink::Erase
            } else {
                let n = (cx + 2 * cy) as u32;
                Ink::Color(if (pt.x + pt.y) % 3 == 0 { n } else { 7 - n })
            };
            f.paint(pt, ink, mode.transparency);
        }
    }
    let copy =
        sprite_core::tools::transform::shift(p.frame(fr0).unwrap(), 8, 0, true, mode.transparency)
            .unwrap();
    let mut h = History::default();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    assert!(!validate_project(&p).has_errors());
    let dir = temp_dir("vg5000");
    let path = dir.join("vg5000.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    let files = run_export(&back, "vg5000-chars", &ExportScope::Project).unwrap();
    let vgc = files.iter().find(|f| f.name.ends_with(".vgc")).unwrap();
    let vgf = files.iter().find(|f| f.name.ends_with(".vgf")).unwrap();
    // Même circuit, mêmes blocs : octets identiques à ceux de l'Alice.
    let mut alice = back.clone();
    alice.machine = "alice".into();
    let a = run_export(&alice, "alice-chars", &ExportScope::Project).unwrap();
    assert_eq!(
        a.iter().find(|f| f.name.ends_with(".alc")).unwrap().bytes,
        vgc.bytes
    );
    assert_eq!(
        a.iter().find(|f| f.name.ends_with(".alf")).unwrap().bytes,
        vgf.bytes
    );
    let per_frame = encoded_len(CellKind::Bichrome, size);
    for k in 0..2 {
        let bytes = &vgf.bytes[k * per_frame..(k + 1) * per_frame];
        let f = back.frame(SpriteRef::new(0, 0).anim(0).frame(k)).unwrap();
        let mut s = screen(sprite_hardware::ef9345::BICHROME_UPPER);
        s.load_chars(&vgc.bytes).unwrap();
        for row in 0..25 {
            let y = if row == 0 { 0 } else { 7 + row as u8 };
            for col in 0..40 {
                s.krf(
                    y,
                    col,
                    [BLANK_CODE, 0x80, plain_attribute(CellKind::Bichrome, 4)],
                );
            }
        }
        assert!(s.draw(bytes, 20, 10).unwrap());
        assert!(!s.draw(bytes, 39, 0).unwrap());
        let img = s.render().unwrap();
        // Marge cyan du BASIC conservée.
        assert_eq!(img[0], 6);
        for pt in size.rect().points() {
            let (x, y) = (8 + 160 + pt.x as usize, 20 + 100 + pt.y as usize);
            let want = if f.is_opaque(pt, mode.transparency) {
                f.pixels.get(pt).unwrap() as u8
            } else {
                4
            };
            assert_eq!(img[y * 336 + x], want, "frame {k} {pt:?}");
        }
    }
    let files = run_export(&back, "vg5000-asm", &ExportScope::Project).unwrap();
    assert!(files.iter().any(|f| f.name == "vg5000_sprite.asm"));
    let src = files.iter().find(|f| f.name == "exemple.asm").unwrap();
    assert!(String::from_utf8_lossy(&src.bytes).contains("org $5000"));
    let tape = files.iter().find(|f| f.name == "exemple.k7").unwrap();
    let tape = read_k7(&tape.bytes).unwrap();
    assert_eq!(
        (tape.load, tape.name.as_str(), tape.file_type),
        (ORG, "SPRITE", b'M')
    );
    assert!(tape.data.ends_with(&vgf.bytes[..per_frame]));
    assert!(
        tape.data
            .starts_with(sprite_formats::asm::VG5000_EXAMPLE_CODE)
    );
    // Programme BASIC (ADR-095) : bloc en DATA décimales = code, table des
    // caractères, table des sprites, puis les deux frames ; cassette = texte
    // tokenisé, de type ' ' en TXTTAB.
    let files = run_export(&back, "vg5000-basic", &ExportScope::Project).unwrap();
    let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
    let text = String::from_utf8_lossy(&bas.bytes).into_owned();
    let data: Vec<u8> = text
        .lines()
        .filter_map(|l| l.split_once(" DATA "))
        .flat_map(|(_, d)| {
            d.split(',')
                .map(|v| v.parse::<u8>().unwrap())
                .collect::<Vec<_>>()
        })
        .collect();
    let code = &sprite_formats::basic::vg5000::CODE;
    assert_eq!(&data[..5], &code[..5]);
    assert_eq!(
        &data[code.len()..code.len() + vgc.bytes.len()],
        &vgc.bytes[..]
    );
    assert!(data.ends_with(&vgf.bytes), "frames à la fin du bloc");
    assert!(text.contains(":CALL B\n"), "{text}");
    let k7 = files.iter().find(|f| f.name.ends_with(".k7")).unwrap();
    let k7 = read_k7(&k7.bytes).unwrap();
    assert_eq!((k7.file_type, k7.load), (b' ', 0x49FC));
    assert_eq!(
        k7.data,
        sprite_formats::basic::vg5000::tokenize(&text).unwrap()
    );

    let repair = ConversionOptions {
        repair_blocks: true,
    };
    let c = convert_project(&back, "vg5000", "sw-quadrichrome", repair).unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    run_export(&c.project, "vg5000-asm", &ExportScope::Project).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Coleco ADAM, Graphic II : dessin conforme (2 couleurs par segment de
/// 8×1), deuxième frame, annulation, sauvegarde et rechargement sans perte,
/// export natif relu par le modèle d'écran du VDP, cartouche d'exemple,
/// programme SmartBASIC.
#[test]
fn adam_graphic2_full_workflow() {
    graphic2_full_workflow("coleco-adam", Some("coleco-rom"));
}

/// Même parcours sur le MSX1 (cartouche `msx1-g2-rom`) et le TI-99/4A
/// (données seules), même VDP (ADR-079).
#[test]
fn msx1_and_ti99_graphic2_full_workflow() {
    graphic2_full_workflow("msx1", Some("msx1-g2-rom"));
    graphic2_full_workflow("ti99", None);
}

/// Parcours Graphic II complet sur `machine` ; `rom` : exporteur du
/// programme d'exemple de la machine, s'il en existe un.
fn graphic2_full_workflow(machine: &str, rom: Option<&str>) {
    use sprite_formats::native::tms_graphic2::{Screen, encoded_len};
    let (_, mode) = find_mode(machine, "sw-graphic2").unwrap();
    let size = Size::new(16, 8);
    let mut p = new_project(machine, "sw-graphic2", size);
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in size.rect().points() {
            // Segment de gauche : blanc (index 14) et magenta (index 12) ;
            // segment de droite : cyan (index 6) troué.
            let ink = match (pt.x / 8, (pt.x + pt.y) % 4) {
                (0, 0) => Ink::Color(12),
                (0, _) => Ink::Color(14),
                (_, 0) => Ink::Erase,
                _ => Ink::Color(6),
            };
            f.paint(pt, ink, mode.transparency);
        }
    }
    let mut h = History::default();
    let copy = p.frame(fr0).unwrap().clone();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    assert!(!validate_project(&p).has_errors());
    // Troisième couleur dans un segment : refusée, puis annulée.
    let fr1 = SpriteRef::new(0, 0).anim(0).frame(1);
    let before = p.frame(fr1).unwrap().clone();
    let mut after = before.clone();
    after.paint(Point::new(1, 0), Ink::Color(2), mode.transparency);
    h.execute(
        &mut p,
        Edit::Frame {
            at: fr1,
            delta: sprite_core::FrameDelta::between(&before, &after).unwrap(),
        },
    )
    .unwrap();
    assert!(
        validate_project(&p)
            .diagnostics
            .iter()
            .any(|d| d.code == "block.colors")
    );
    h.undo(&mut p).unwrap();
    assert!(!validate_project(&p).has_errors());

    let dir = temp_dir(&format!("g2-{machine}"));
    let path = dir.join("g2.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    let files = run_export(&back, "tms-graphic2", &ExportScope::Project).unwrap();
    let g2s = files.iter().find(|f| f.name.ends_with(".g2s")).unwrap();
    let per_frame = encoded_len(size);
    assert_eq!(g2s.bytes.len(), 2 * per_frame);
    let ctx = ColorContext::for_sprite(mode, &back, &back.sheets[0].sprites[0]);
    for k in 0..2 {
        let mut screen = Screen::filled([0x0F, 0xF0], 0x23, 1);
        screen.draw(&g2s.bytes[k * per_frame..], 2, 8, 3, 13);
        let f = back.frame(SpriteRef::new(0, 0).anim(0).frame(k)).unwrap();
        for pt in size.rect().points() {
            if f.is_opaque(pt, mode.transparency) {
                let want = ctx.codes[f.pixels.get(pt).unwrap() as usize].0 as u8;
                let got = screen.code_at(24 + pt.x as u32, 13 + pt.y as u32);
                assert_eq!(got, want, "frame {k} {pt:?}");
            }
        }
    }
    if let Some(rom) = rom {
        let rom = run_export(&back, rom, &ExportScope::Project).unwrap();
        assert!(rom.iter().any(|f| f.name == "exemple.asm"));
        assert!(rom.iter().any(|f| f.name == "tms_g2_draw.asm"));
    }
    for other in ["coleco-rom", "msx1-g2-rom"] {
        if Some(other) != rom {
            assert!(
                run_export(&back, other, &ExportScope::Project).is_err(),
                "{machine} {other}"
            );
        }
    }
    // Programme SmartBASIC (ADR-080) : ADAM seulement ; les mêmes frames
    // en DATA hexadécimales.
    let basic = run_export(&back, "adam-smartbasic", &ExportScope::Project);
    if machine == "coleco-adam" {
        let basic = basic.unwrap();
        let bas = basic.iter().find(|f| f.name.ends_with(".bas")).unwrap();
        let text = String::from_utf8_lossy(&bas.bytes);
        let hex: String = g2s.bytes[..32].iter().map(|b| format!("{b:02X}")).collect();
        assert!(text.contains(&hex), "{text}");
        assert!(basic.iter().any(|f| f.name.ends_with(".dsk")));
    } else {
        assert!(basic.is_err(), "{machine} adam-smartbasic");
    }
    let atlas = run_export(&back, "png-atlas", &ExportScope::Project).unwrap();
    assert!(atlas.iter().any(|f| f.name.ends_with(".png")));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pc_modern_workflow_with_alpha() {
    let mut p = new_project("pc-modern", "rgba32", Size::new(8, 4));
    let fr = SpriteRef::new(0, 0).anim(0).frame(0);
    let f = p.frame_mut(fr).unwrap();
    paint_points(
        f,
        line(Point::new(0, 0), Point::new(7, 3)),
        Ink::Color(Rgba8::new(255, 0, 0, 128).to_u32()),
        Transparency::Alpha,
    );
    assert!(!validate_project(&p).has_errors());
    let files = run_export(&p, "pc-raw", &ExportScope::Project).unwrap();
    let raw = files.iter().find(|f| f.name.ends_with(".rgba")).unwrap();
    assert_eq!(raw.bytes.len(), 8 * 4 * 4);
    assert_eq!(&raw.bytes[0..4], &[255, 0, 0, 128]);
    // Pixel (0, 1) hors du segment : transparent (alpha nul).
    assert_eq!(&raw.bytes[32..36], &[0, 0, 0, 0]);
}

#[test]
fn conversion_non_regression_palette_and_transparency() {
    // CPC mode 0 → Spectrum : transparence par masque conservée, couleurs
    // ramenées à la palette Spectrum, réparation du color clash.
    let mut p = new_project("cpc", "sw-mode0", Size::new(16, 8));
    let fr = SpriteRef::new(0, 0).anim(0).frame(0);
    {
        let f = p.frame_mut(fr).unwrap();
        for pt in Size::new(16, 8).rect().points() {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
        for x in 1..16 {
            f.paint(Point::new(x, 3), Ink::Color(3), Transparency::Mask); // encre 3 = rouge vif (fw 6)
        }
    }
    let c = convert_project(
        &p,
        "zx-spectrum",
        "sw-attr8x8",
        ConversionOptions {
            repair_blocks: true,
        },
    )
    .unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    let f = c.project.frame(fr).unwrap();
    assert!(!f.is_opaque(Point::new(0, 0), Transparency::Mask));
    // Rouge vif CPC (FF0000) → rouge brillant Spectrum (index 10).
    assert_eq!(f.pixels.get(Point::new(5, 3)), Some(10));
    // Fond bleu CPC + trait rouge vif : mélange de luminosités Spectrum,
    // réparé vers la luminosité majoritaire (le bleu normal du fond).
    let mut q = new_project("cpc", "sw-mode0", Size::new(16, 8));
    for x in 0..16 {
        q.frame_mut(fr)
            .unwrap()
            .paint(Point::new(x, 3), Ink::Color(3), Transparency::Mask);
    }
    let c2 = convert_project(
        &q,
        "zx-spectrum",
        "sw-attr8x8",
        ConversionOptions {
            repair_blocks: true,
        },
    )
    .unwrap();
    assert!(!c2.report.has_errors());
    assert_eq!(
        c2.project.frame(fr).unwrap().pixels.get(Point::new(5, 3)),
        Some(1)
    );
    // Et le résultat est exportable nativement.
    assert!(run_export(&c.project, "zx-linear", &ExportScope::Project).is_ok());
}

/// Mattel Aquarius (ADR-099, ADR-100) : créer, dessiner deux frames en
/// blocs semi-graphiques, annuler/refaire, sauvegarder, recharger,
/// exporter (`aquarius-blocks`, `aquarius-asm`, `aquarius-basic`), rendre
/// l'écran par le modèle et comparer aux pixels édités, convertir vers un
/// autre mode.
#[test]
fn aquarius_full_workflow() {
    use sprite_formats::native::aquarius::{Screen, encoded_len, launcher, read_caq};
    let (_, mode) = find_mode("aquarius", "sw-blocks").unwrap();
    let size = Size::new(16, 16);
    let mut p = new_project("aquarius", "sw-blocks", size);
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);
    // Bloc (0 à 5) d'un point d'une cellule : rangées de 3, 2, 3 lignes.
    let block = |x: i32, y: i32| {
        (if y % 8 < 3 {
            0
        } else if y % 8 < 5 {
            1
        } else {
            2
        }) * 2
            + x % 8 / 4
    };
    {
        let f = p.frame_mut(fr0).unwrap();
        for pt in size.rect().points() {
            let (cx, cy) = (pt.x / 8, pt.y / 8);
            let ink = if (cx, cy) == (1, 1) {
                Ink::Erase
            } else {
                let n = (cx + 2 * cy) as u32;
                Ink::Color(if (block(pt.x, pt.y) + cx) % 2 == 0 {
                    n + 1
                } else {
                    15 - n
                })
            };
            f.paint(pt, ink, mode.transparency);
        }
    }
    let copy =
        sprite_core::tools::transform::shift(p.frame(fr0).unwrap(), 8, 0, true, mode.transparency)
            .unwrap();
    let mut h = History::default();
    h.execute(
        &mut p,
        Edit::InsertFrame {
            anim: fr0.anim,
            index: 1,
            frame: Box::new(copy),
        },
    )
    .unwrap();
    assert!(!validate_project(&p).has_errors());
    let dir = temp_dir("aquarius");
    let path = dir.join("aquarius.rsprite");
    save_project(&path, &p).unwrap();
    let back = load_project(&path).unwrap();
    assert_eq!(back, p);

    let files = run_export(&back, "aquarius-blocks", &ExportScope::Project).unwrap();
    let aqf = files.iter().find(|f| f.name.ends_with(".aqf")).unwrap();
    let per_frame = encoded_len(size);
    assert_eq!(aqf.bytes.len(), 2 * per_frame);
    for k in 0..2 {
        let bytes = &aqf.bytes[k * per_frame..(k + 1) * per_frame];
        let f = back.frame(SpriteRef::new(0, 0).anim(0).frame(k)).unwrap();
        let mut s = Screen::new();
        s.chars.fill(0xA0);
        s.colors.fill(0x44);
        assert!(s.draw(bytes, 20, 10).unwrap());
        assert!(!s.draw(bytes, 39, 0).unwrap());
        let img = s.render().unwrap();
        for pt in size.rect().points() {
            // Colonne 20, rangée 10 des sprites = rangée 11 de l'écran, plus
            // 2 cellules de bordure.
            let (x, y) = (16 + 160 + pt.x as usize, 16 + 88 + pt.y as usize);
            let want = if f.is_opaque(pt, mode.transparency) {
                f.pixels.get(pt).unwrap() as u8
            } else {
                4
            };
            assert_eq!(img[y * 352 + x], want, "frame {k} {pt:?}");
        }
    }
    let files = run_export(&back, "aquarius-asm", &ExportScope::Project).unwrap();
    assert!(files.iter().any(|f| f.name == "aquarius_sprite.asm"));
    let tape = files.iter().find(|f| f.name == "exemple.caq").unwrap();
    let tape = read_caq(&tape.bytes).unwrap();
    assert_eq!(tape.name, "SPRITE");
    assert!(tape.data.starts_with(&launcher()));
    // La frame 0 termine le programme, avant les 10 octets nuls de fin.
    let program = &tape.data[..tape.data.len() - 10];
    assert!(program.ends_with(&aqf.bytes[..per_frame]));
    // Programme BASIC (ADR-100) : les DATA contiennent la table du sprite
    // et les cellules des deux frames (transparente : 0, 0) ; la cassette
    // contient le texte tokenisé.
    let files = run_export(&back, "aquarius-basic", &ExportScope::Project).unwrap();
    let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
    let bas = String::from_utf8(bas.bytes.clone()).unwrap();
    assert!(bas.lines().all(|l| l.len() <= 72));
    let data: Vec<u8> = bas
        .lines()
        .filter_map(|l| l.split_once(" DATA "))
        .flat_map(|(_, d)| d.split(',').map(|v| v.parse::<u8>().unwrap()))
        .collect();
    assert_eq!(&data[..6], &[1, 2, 2, 2, 6, 0]);
    let cells: Vec<u8> = (0..2)
        .flat_map(|k| aqf.bytes[k * per_frame + 2..(k + 1) * per_frame].to_vec())
        .collect();
    let cells: Vec<u8> = cells
        .chunks(2)
        .flat_map(|c| if c[0] == 0 { [0, 0] } else { [c[0], c[1]] })
        .collect();
    assert_eq!(&data[6..], &cells[..]);
    let tape = files.iter().find(|f| f.name.ends_with(".caq")).unwrap();
    assert_eq!(read_caq(&tape.bytes).unwrap().name, "SPRITE");

    let repair = ConversionOptions {
        repair_blocks: true,
    };
    let c = convert_project(&back, "alice", "sw-bichrome", repair).unwrap();
    assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
    std::fs::remove_dir_all(&dir).unwrap();
}
