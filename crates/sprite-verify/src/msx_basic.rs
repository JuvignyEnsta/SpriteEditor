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
