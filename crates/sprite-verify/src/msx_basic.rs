//! Vérification de l'export MSX-BASIC à sprites matériels
//! (`msx-basic-sprites`, famille D).
//!
//! Le programme exporté (sans exemple) est complété de lignes qui effacent
//! l'écran (`COLOR 15,4,4:CLS`) et placent trois plans : le sprite 0
//! (frame 0), le sprite 1 qui le chevauche (le plan 0 est devant) et la
//! frame 1 du sprite 0. Il est placé avec `AUTOEXEC.BAS` sur la disquette
//! `.dsk` de l'export et lancé par le Disk BASIC :
//!
//! - msxec avec les ROM MSX BASIC de Microsoft (`-m0` MSX 1983, `-m1` MSX2
//!   1985, `-m2` MSX2+ 1988) et le Disk BASIC 1.0 ;
//! - openMSX sur Panasonic FS-A1GT (turbo R, ROM système de l'utilisateur).
//!
//! La capture est comparée au modèle : fond de couleur 4, motifs décodés de
//! l'export, couleur du sprite (MSX1) ou de chaque ligne (mode 2), **ligne
//! du haut = y + 1** (le VDP affiche un sprite une ligne sous sa
//! coordonnée verticale, et `PUT SPRITE` la transmet telle quelle).

use crate::capture::run_and_capture;
use crate::cpc::find_cpcec;
use crate::msxemu::openmsx_raw_disk;
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::msx_dsk::{DskFile, basic_ascii, build};
use sprite_formats::native::{msx1, msx2};
use sprite_hardware::model::PhysicalPalette;
use sprite_hardware::profiles::msx1::PALETTE;
use sprite_hardware::{ColorContext, find_mode};
use sprite_render::Image;
use std::path::Path;
use std::process::Command;

/// Couleur de fond (`COLOR 15,4,4`).
const BACKDROP: u32 = 4;
/// Plans placés : (x, y de `PUT SPRITE`, sprite, frame).
const PLACED: [(u32, u32, usize, usize); 3] = [(40, 29, 0, 0), (48, 37, 1, 0), (180, 119, 0, 1)];

/// Émulateur et machine d'un cas.
#[derive(Debug, Clone, Copy)]
enum Run {
    /// msxec, modèle `-m0`, `-m1` ou `-m2`.
    Msxec(&'static str),
    /// openMSX, turbo R.
    TurboR,
}

/// Ajoute la frame 1 (motif différent) au sprite 0.
fn add_second_frame(p: &mut Project, colour: u32) -> Result<(), String> {
    let mut f = p
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?
        .clone();
    for pt in Size::new(16, 16).rect().points() {
        if (pt.x + pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Index(0));
        } else if pt.x == 15 - pt.y {
            f.paint(pt, Ink::Color(colour), Transparency::Index(0));
        }
    }
    p.sheets[0].sprites[0].animations[0].frames.push(f);
    Ok(())
}

/// Exécute la disquette `dsk` et renvoie l'écran (image, origine, échelle,
/// libellé).
fn shoot(
    dir: &Path,
    dsk: &Path,
    run: Run,
    tag: &str,
) -> Result<(Image, (u32, u32), u32, String), String> {
    match run {
        Run::Msxec(model) => {
            let msxec = find_cpcec("msxec").ok_or("msxec introuvable (~/Logiciels/cpcec)")?;
            let cap = dir.join(format!("capture-{tag}.png"));
            let mut cmd = Command::new(&msxec);
            cmd.args([model, "-O", "-S", "-+"]).arg(dsk);
            if let Some(parent) = msxec.parent() {
                cmd.current_dir(parent);
            }
            run_and_capture(&mut cmd, "msxec", 14, &cap)?;
            let img = sprite_formats::png_io::decode_png(
                &std::fs::read(&cap).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            // Écran de 192 lignes en (64, 48), de 212 lignes en (64, 28).
            let origin = if model == "-m0" { (64, 48) } else { (64, 28) };
            Ok((
                img,
                origin,
                2,
                format!("msxec {model} ({}), Disk BASIC 1.0", msxec.display()),
            ))
        }
        Run::TurboR => {
            let (m, roms) = crate::msx2plus::turbo_r_machine()?;
            let img = openmsx_raw_disk(dir, dsk, &m, tag, 25, Some(&roms))?;
            Ok((
                img,
                (32, 14),
                1,
                format!("{}, machine {m}", crate::msxemu::openmsx_version()),
            ))
        }
    }
}

/// Un cas : machine du projet, émulateur.
fn run_case(dir: &Path, machine: &str, run: Run, tag: &str) -> Result<(bool, Vec<String>), String> {
    let mode1 = machine == "msx1";
    let mode_id = if mode1 { "hw-sprite" } else { "hw-sprite-m2" };
    let mut project = if mode1 {
        crate::msx::test_project()?
    } else {
        crate::msx::msx2::test_project_for(machine)?
    };
    add_second_frame(&mut project, if mode1 { 1 } else { 9 })?;
    let options = ExportOptions::parse(["exemple=non"]).map_err(|e| e.to_string())?;
    let files = run_export_with(
        &project,
        "msx-basic-sprites",
        &ExportScope::Project,
        &options,
    )
    .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(
        &files
            .iter()
            .find(|f| f.name.ends_with(".bas"))
            .ok_or("pas de .bas")?
            .bytes,
    )
    .into_owned();
    let last: u32 = text
        .lines()
        .last()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .ok_or("dernier numéro de ligne")?;
    let (_, mode) = find_mode(machine, mode_id).ok_or("profil absent")?;
    // Motif (numéro = rang de la frame dans l'export) de chaque (sprite, frame).
    let pattern_of = |s: usize, f: usize| if s == 0 { f } else { 2 };
    let mut extra = vec![format!("{} COLOR 15,4,4:CLS", last + 10)];
    let mut line = last + 20;
    for (plane, &(x, y, s, f)) in PLACED.iter().enumerate() {
        let pat = pattern_of(s, f);
        let cmd = if mode1 {
            let cc = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[s]);
            let c = cc.codes.get(1).map_or(15, |c| c.0);
            format!("PUT SPRITE {plane},({x},{y}),{c},{pat}")
        } else {
            format!("COLOR SPRITE$({plane})=C$({pat}):PUT SPRITE {plane},({x},{y}),,{pat}")
        };
        extra.push(format!("{line} {cmd}"));
        line += 10;
    }
    extra.push(format!("{line} GOTO {line}"));
    let program = format!("{text}{}\n", extra.join("\n"));
    std::fs::write(dir.join(format!("verif-{tag}.bas")), &program).map_err(|e| e.to_string())?;
    let dsk = dir.join(format!("verif-{tag}.dsk"));
    std::fs::write(
        &dsk,
        build(&[
            DskFile {
                name: "AUTOEXEC.BAS".into(),
                bytes: basic_ascii("10 RUN\"SPRITES.BAS\""),
            },
            DskFile {
                name: "SPRITES.BAS".into(),
                bytes: basic_ascii(&program),
            },
        ])
        .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;

    // Modèle : index de palette par pixel (256×192).
    let mut screen = vec![BACKDROP; 256 * 192];
    for &(x, y, s, f) in PLACED.iter().rev() {
        let sprite = &project.sheets[0].sprites[s];
        let frame = &sprite.animations[0].frames[f];
        let cc = ColorContext::for_sprite(mode, &project, sprite);
        let idx: Vec<u32> = if mode1 {
            let (_, bits) =
                msx1::decode_pattern(&msx1::encode_pattern(frame).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            let c = cc.codes.get(1).map_or(15, |c| c.0);
            bits.iter().map(|&b| if b == 1 { c } else { 0 }).collect()
        } else {
            let colours = msx2::encode_colors(frame, &cc.codes).map_err(|e| e.to_string())?;
            msx2::decode(
                &msx2::encode_pattern(frame).map_err(|e| e.to_string())?,
                &colours,
            )
            .map_err(|e| e.to_string())?
        };
        for (i, &v) in idx.iter().enumerate() {
            let (sx, sy) = (x + (i % 16) as u32, y + 1 + (i / 16) as u32);
            if v != 0 && sx < 256 && sy < 192 {
                screen[(sy * 256 + sx) as usize] = v;
            }
        }
    }
    let phys = PhysicalPalette::Rgb {
        r_bits: 3,
        g_bits: 3,
        b_bits: 3,
    };
    let cc0 = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let rgb = |v: u32| -> Rgba8 {
        if mode1 {
            PALETTE[v as usize].rgb
        } else {
            cc0.codes
                .get(v as usize)
                .and_then(|c| phys.to_rgba(*c))
                .unwrap_or(Rgba8::BLACK)
        }
    };
    let mut used = screen.clone();
    used.sort_unstable();
    used.dedup();
    let classify = |c: Rgba8| {
        used.iter()
            .copied()
            .min_by_key(|&k| rgb(k).distance2(c))
            .unwrap_or(0)
    };

    let (img, origin, scale, label) = shoot(dir, &dsk, run, tag)?;
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..192u32 {
        for x in 0..256u32 {
            let want = screen[(y * 256 + x) as usize];
            let got = img
                .get(
                    origin.0 + x * scale + scale / 2,
                    origin.1 + y * scale + scale / 2,
                )
                .map(classify);
            if got.map(rgb) != Some(rgb(want)) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![
        format!("{machine} ({mode_id}) — émulateur : {label}"),
        format!(
            "  plans (x, y, sprite, frame) {PLACED:?}, {} couleur(s) à l'écran ; écran ↔ attendu (256×192) : {mismatches} pixel(s) différent(s)",
            used.len()
        ),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification de `msx-basic-sprites`.
pub fn run() -> Result<Outcome, String> {
    let dir = work_dir("msx-basic")?;
    let mut ok = true;
    let mut details = Vec::new();
    let cases: [(&str, Run, &str); 4] = [
        ("msx1", Run::Msxec("-m0"), "msx1-msxec"),
        ("msx2", Run::Msxec("-m1"), "msx2-msxec"),
        ("msx2plus", Run::Msxec("-m2"), "msx2plus-msxec"),
        ("msx-turbo-r", Run::TurboR, "turbor-openmsx"),
    ];
    for (machine, run, tag) in cases {
        match run_case(&dir, machine, run, tag) {
            Ok((good, d)) => {
                ok &= good;
                details.extend(d);
            }
            Err(e) => {
                ok = false;
                details.push(format!("{machine} : erreur : {e}"));
            }
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "msx-basic",
        ok,
        details,
    })
}

/// Vérification de l'export `msx-basic` (famille A, modes bitmap).
///
/// Le programme exporté (sans exemple) est complété de lignes qui
/// remplissent d'un octet de fond (`VPOKE`) un rectangle autour de chacune
/// des deux positions, affichent la frame 0 puis la frame 1 (`POKE` des
/// paramètres et `U=USR(0)`) et appellent la routine hors de l'écran (rien
/// ne doit être dessiné). Le modèle applique `(fond AND masque) OR donnée`
/// dans ces rectangles :
///
/// - msxec (ROM MSX BASIC 1985 et 1988, Disk BASIC 1.0), SCREEN 5 à 8 :
///   capture comparée pixel par pixel dans les rectangles ;
/// - openMSX, turbo R : **VRAM** relue par le débogueur et comparée octet
///   par octet dans les rectangles, pour tous les modes (SCREEN 10 et 12
///   compris, dont les couleurs YJK proches se prêtent mal à une capture).
pub mod bitmap {
    use super::Run;
    use crate::capture::run_and_capture;
    use crate::cpc::find_cpcec;
    use crate::msx2_sw::rgb333;
    use crate::msxemu::openmsx_disk_vram;
    use crate::{Outcome, work_dir};
    use sprite_core::{Ink, Project, Rgba8, SpriteRef, Transparency};
    use sprite_formats::basic::msx_bmp::BmpMode;
    use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
    use sprite_formats::native::msx_dsk::{DskFile, basic_ascii, build};
    use sprite_formats::native::msx2_bitmap::screen8_color;
    use sprite_formats::native::{msx2_bitmap, msx2plus};
    use sprite_hardware::{ColorContext, find_mode};
    use std::path::Path;
    use std::process::Command;

    /// Octet de fond.
    const FILL: u8 = 0x5A;
    /// Positions (ligne, colonne d'octet multiple de 4) des frames 0 et 1.
    const POSITIONS: [(u32, u32); 2] = [(20, 8), (101, 36)];
    /// Zone du test des tampons de fond (ligne, colonne d'octet) et écart
    /// vertical entre ses deux affichages conservés.
    const BG: (u32, u32) = (140, 8);
    const BG_SPAN: u32 = 20;

    /// Projet de test du mode, avec une frame 1 (groupes de 4 pixels
    /// effacés en plus).
    fn project(machine: &str, mode_id: &str) -> Result<Project, String> {
        let mut p = match mode_id {
            "sw-yjk" => crate::msx2plus::test_project_for(machine)?,
            "sw-yae" => crate::msx2plus_yae::test_project(machine)?,
            _ => crate::msx2_sw::test_project(machine, mode_id)?,
        };
        let size = p.sheets[0].sprites[0].size;
        let mut f = p
            .frame(SpriteRef::new(0, 0).anim(0).frame(0))
            .map_err(|e| e.to_string())?
            .clone();
        for pt in size.rect().points() {
            if pt.y % 3 == 0 && (pt.x / 4) % 2 == 0 {
                f.paint(pt, Ink::Erase, Transparency::Mask);
            }
        }
        p.sheets[0].sprites[0].animations[0].frames.push(f);
        Ok(p)
    }

    /// Un cas : machine, mode, émulateur.
    fn run_case(
        dir: &Path,
        machine: &str,
        mode_id: &str,
        run: Run,
    ) -> Result<(bool, Vec<String>), String> {
        let tag = format!(
            "{}-{}",
            mode_id.trim_start_matches("sw-"),
            match run {
                Run::Msxec(m) => format!("msxec{m}"),
                Run::TurboR => "turbor".into(),
            }
        );
        let bm = BmpMode::from_mode(mode_id).ok_or("mode non bitmap")?;
        let (_, mode) = find_mode(machine, mode_id).ok_or("profil absent")?;
        let project = project(machine, mode_id)?;
        let sprite = &project.sheets[0].sprites[0];
        let size = sprite.size;
        let ppb = bm.pixels_per_byte;
        let bpl = u32::from(bm.bytes_per_line);
        let wb = size.width / ppb;
        let options = ExportOptions::parse(["exemple=non"]).map_err(|e| e.to_string())?;
        let files = run_export_with(&project, "msx-basic", &ExportScope::Project, &options)
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(
            &files
                .iter()
                .find(|f| f.name.ends_with(".bas"))
                .ok_or("pas de .bas")?
                .bytes,
        )
        .into_owned();
        let last: u32 = text
            .lines()
            .last()
            .and_then(|l| l.split_whitespace().next())
            .and_then(|n| n.parse().ok())
            .ok_or("dernier numéro de ligne")?;
        // Rectangles remplis : 4 octets de plus de chaque côté, 2 lignes
        // au-dessus et au-dessous.
        let mut rects: Vec<(u32, u32, u32, u32)> = POSITIONS
            .iter()
            .map(|&(y, c)| (y - 2, y + size.height + 1, c - 4, c + wb + 3))
            .collect();
        // Témoins des appels hors écran (rien ne doit y changer) : là où le
        // premier dessinerait (fin des lignes 50 et suivantes, et début des
        // lignes suivantes s'il débordait) et là où le second dessinerait
        // (lignes 208 à 211, à gauche).
        rects.push((48, 50 + size.height + 1, bpl - wb - 4, bpl - 1));
        rects.push((48, 50 + size.height + 1, 0, 7));
        rects.push((208, 211, 0, wb + 3));
        // Zone du test des tampons de fond.
        rects.push((
            BG.0 - 2,
            BG.0 + BG_SPAN + size.height + 1,
            BG.1 - 4,
            BG.1 + wb + 3,
        ));
        let mut line = last + 10;
        let mut extra = Vec::new();
        for &(r0, r1, k0, k1) in &rects {
            extra.push(format!(
                "{line} FOR Y={r0} TO {r1}:Q=Y*{bpl}:FOR X={k0} TO {k1}:VPOKE Q+X,{FILL}:NEXT X,Y"
            ));
            line += 10;
        }
        // fond : 255 = sans sauvegarde, 0 = tampon 0.
        let call = |x: u32, y: u32, f: u32, fond: u32| {
            format!(
                "POKE B+6,0:POKE B+7,{}:POKE B+8,{}:POKE B+9,{y}:POKE B+10,{f}:POKE B+11,{fond}:U=USR(0)",
                x % 256,
                x / 256
            )
        };
        let show = |x: u32, y: u32, f: u32| call(x, y, f, 255);
        let restore = "POKE B+11,0:U=USR1(0)".to_owned();
        for (f, &(y, c)) in POSITIONS.iter().enumerate() {
            extra.push(format!("{line} {}", show(c * ppb, y, f as u32)));
            line += 10;
        }
        // Hors de l'écran : colonne + largeur > octets par ligne, puis
        // y + hauteur > 212.
        extra.push(format!(
            "{line} {}:{}",
            show((bpl - wb + 4) * ppb, 50, 0),
            show(0, 210, 0)
        ));
        line += 10;
        // Fond : frame 0 en BG, frame 1 sauvée par-dessus (4 lignes plus
        // bas) puis restaurée deux fois, frame 1 sauvée BG_SPAN plus bas.
        let (by, bx) = (BG.0, BG.1 * ppb);
        for cmd in [
            show(bx, by, 0),
            call(bx, by + 4, 1, 0),
            restore.clone(),
            restore.clone(),
            call(bx, by + BG_SPAN, 1, 0),
        ] {
            extra.push(format!("{line} {cmd}"));
            line += 10;
        }
        extra.push(format!("{line} GOTO {line}"));
        let program = format!("{text}{}\n", extra.join("\n"));
        std::fs::write(dir.join(format!("verif-{tag}.bas")), &program)
            .map_err(|e| e.to_string())?;
        let dsk = dir.join(format!("verif-{tag}.dsk"));
        std::fs::write(
            &dsk,
            build(&[
                DskFile {
                    name: "AUTOEXEC.BAS".into(),
                    bytes: basic_ascii("10 RUN\"SPRITES.BAS\""),
                },
                DskFile {
                    name: "SPRITES.BAS".into(),
                    bytes: basic_ascii(&program),
                },
            ])
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;

        // Modèle de la VRAM logique dans les rectangles.
        let cc = ColorContext::for_sprite(mode, &project, sprite);
        let frames: Vec<Vec<u8>> = sprite.animations[0]
            .frames
            .iter()
            .map(|f| match mode_id {
                "sw-yae" => msx2plus::encode_frame_yae(f, mode.transparency, &cc.direct_palette()),
                "sw-yjk" => msx2plus::encode_frame(f, mode.transparency),
                _ => msx2_bitmap::encode_frame(f, ppb, mode.transparency),
            })
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        let mut mem = vec![None::<u8>; (212 * bpl) as usize];
        for &(r0, r1, k0, k1) in &rects {
            for y in r0..=r1 {
                for x in k0..=k1 {
                    mem[(y * bpl + x) as usize] = Some(FILL);
                }
            }
        }
        let placed = [
            (POSITIONS[0].0, POSITIONS[0].1, 0usize),
            (POSITIONS[1].0, POSITIONS[1].1, 1),
            (BG.0, BG.1, 0),
            (BG.0 + BG_SPAN, BG.1, 1),
        ];
        for &(y0, c0, f) in &placed {
            let data = &frames[f];
            let mut i = 0;
            for row in 0..size.height {
                for c in 0..wb {
                    let a = ((y0 + row) * bpl + c0 + c) as usize;
                    let v = mem[a].ok_or("modèle : octet hors rectangle")?;
                    mem[a] = Some((v & data[i]) | data[i + 1]);
                    i += 2;
                }
            }
        }

        let mut details = Vec::new();
        let mut mismatches = 0;
        let mut first = None;
        let label;
        match run {
            Run::TurboR => {
                let (m, roms) = crate::msx2plus::turbo_r_machine()?;
                let vram = openmsx_disk_vram(dir, &dsk, &m, &tag, 180, Some(&roms))?;
                label = format!(
                    "{}, machine {m}, VRAM relue",
                    crate::msxemu::openmsx_version()
                );
                for (l, want) in mem.iter().enumerate() {
                    let Some(want) = want else { continue };
                    let got = vram.get(l).copied();
                    if got != Some(*want) {
                        mismatches += 1;
                        first.get_or_insert(format!(
                            "octet {} de la ligne {} : attendu {want:#04X}, lu {got:02X?}",
                            l % bpl as usize,
                            l / bpl as usize
                        ));
                    }
                }
                details.push(format!(
                    "{machine} {mode_id} — émulateur : {label} ; VRAM ↔ modèle (rectangles) : {mismatches} octet(s) différent(s)"
                ));
            }
            Run::Msxec(model) => {
                let msxec = find_cpcec("msxec").ok_or("msxec introuvable (~/Logiciels/cpcec)")?;
                let cap = dir.join(format!("capture-{tag}.png"));
                let mut cmd = Command::new(&msxec);
                cmd.args([model, "-R", "-O", "-S", "-+"]).arg(&dsk);
                if let Some(parent) = msxec.parent() {
                    cmd.current_dir(parent);
                }
                run_and_capture(&mut cmd, "msxec", 30, &cap)?;
                let img = sprite_formats::png_io::decode_png(
                    &std::fs::read(&cap).map_err(|e| e.to_string())?,
                )
                .map_err(|e| e.to_string())?;
                label = format!("msxec {model} ({}), Disk BASIC 1.0", msxec.display());
                let bits = 8 / ppb;
                let field = ((1u32 << bits) - 1) as u8;
                let colour_of = |byte: u8, x: u32| -> Rgba8 {
                    if ppb == 1 {
                        screen8_color(byte)
                    } else {
                        let v = (byte >> (8 - bits * (x % ppb + 1))) & field;
                        rgb333(cc.codes.get(v as usize).map_or(0, |c| c.0))
                    }
                };
                let screen_w = bpl * ppb;
                let step = 512 / screen_w;
                let mut want_px = Vec::new();
                for &(r0, r1, k0, k1) in &rects {
                    for y in r0..=r1 {
                        for x in k0 * ppb..(k1 + 1) * ppb {
                            let byte = mem[(y * bpl + x / ppb) as usize].unwrap_or(0);
                            want_px.push((x, y, colour_of(byte, x)));
                        }
                    }
                }
                let mut palette: Vec<Rgba8> = want_px.iter().map(|w| w.2).collect();
                palette.sort_by_key(|c| c.to_u32());
                palette.dedup();
                for &(x, y, want) in &want_px {
                    let got = img
                        .get(64 + x * step + step / 2, 28 + y * 2 + 1)
                        .and_then(|c| palette.iter().copied().min_by_key(|k| k.distance2(c)));
                    if got != Some(want) {
                        mismatches += 1;
                        first.get_or_insert(format!(
                            "pixel ({x}, {y}) : attendu {want:?}, lu {got:?}"
                        ));
                    }
                }
                details.push(format!(
                    "{machine} {mode_id} — émulateur : {label} ; écran ↔ modèle (rectangles, {} couleurs) : {mismatches} pixel(s) différent(s)",
                    palette.len()
                ));
            }
        }
        if let Some(f) = first {
            details.push(format!("  premier écart : {f}"));
        }
        Ok((mismatches == 0, details))
    }

    /// Exécute la vérification de `msx-basic`.
    pub fn run() -> Result<Outcome, String> {
        let dir = work_dir("msx-basic-bitmap")?;
        let mut ok = true;
        let mut details = vec![format!(
            "frames 0 et 1 aux positions (ligne, colonne d'octet) {POSITIONS:?}, fond &{FILL:02X} ; deux appels hors écran, zones témoins inchangées"
        )];
        let mut cases: Vec<(&str, &str, Run)> = Vec::new();
        for m in ["sw-screen5", "sw-screen6", "sw-screen7", "sw-screen8"] {
            cases.push(("msx2", m, Run::Msxec("-m1")));
        }
        cases.push(("msx2plus", "sw-screen5", Run::Msxec("-m2")));
        for m in [
            "sw-screen5",
            "sw-screen6",
            "sw-screen7",
            "sw-screen8",
            "sw-yae",
            "sw-yjk",
        ] {
            cases.push(("msx-turbo-r", m, Run::TurboR));
        }
        for (machine, mode_id, run) in cases {
            match run_case(&dir, machine, mode_id, run) {
                Ok((good, d)) => {
                    ok &= good;
                    details.extend(d);
                }
                Err(e) => {
                    ok = false;
                    details.push(format!("{machine} {mode_id} : erreur : {e}"));
                }
            }
        }
        details.push(format!("fichiers : {}", dir.display()));
        Ok(Outcome {
            name: "msx-basic-bitmap",
            ok,
            details,
        })
    }
}
