//! Vérification des exports BASIC du CPC (`cpc-basic`, famille A, et
//! `cpc-basic-ext`, famille B) dans **cpcec**, modes 0, 1 et 2.
//!
//! Le programme exporté (sans exemple, `--opt exemple=non`) est complété de
//! lignes de vérification : `MODE` et encres, fond à motif (`&5A`) autour
//! des positions de test, affichage de la frame 0 puis de la frame 1 du
//! sprite de test, un appel hors de l'écran qui ne doit rien dessiner, et
//! un test des tampons de fond : affichage sauvegardé par-dessus un autre
//! sprite, restauré (deux fois), puis affichage sauvegardé laissé.
//! Le tout est placé sur une disquette (`cpc_dsk`), que cpcec lance seul ;
//! la fenêtre est capturée et comparée **point par point** au modèle de la
//! mémoire écran (mêmes conventions que `sprite-verify cpc`).

use crate::capture::run_and_capture;
use crate::cpc::{ORIGIN, POSITIONS, classify, find_cpcec, screen_addr, test_project};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Size, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::cpc::{CpcMode, decode_byte, encode_frame};
use sprite_formats::native::cpc_dsk::{DskFile, basic_ascii, build};
use sprite_formats::png_io::decode_png;
use sprite_hardware::{ColorContext, find_mode};
use std::path::Path;
use std::process::Command;

/// Octet de fond autour des positions de test.
const FILL: u8 = 0x5A;
/// Zone du test de sauvegarde du fond (ligne, colonne d'octet) et écart
/// vertical entre ses deux affichages conservés.
const BG: (u8, u8) = (150, 20);
const BG_SPAN: u32 = 20;

fn run_case(
    dir: &Path,
    cpcec: &Path,
    mode_num: u8,
    exporter: &str,
) -> Result<(bool, Vec<String>), String> {
    let (mode_id, size, cmode) = match mode_num {
        0 => ("sw-mode0", Size::new(16, 16), CpcMode::Mode0),
        1 => ("sw-mode1", Size::new(16, 16), CpcMode::Mode1),
        _ => ("sw-mode2", Size::new(32, 16), CpcMode::Mode2),
    };
    let (_, mode) = find_mode("cpc", mode_id).ok_or("profil absent")?;
    let mut project = test_project(mode_id, size)?;
    // Frame 1 : couleurs décalées d'une encre, même masque.
    let pens = project.palettes[0].entries.len() as u32;
    let mut second = project.sheets[0].sprites[0].animations[0].frames[0].clone();
    for p in size.rect().points() {
        if second.is_opaque(p, Transparency::Mask) {
            let v = second.pixels.get(p).unwrap_or(0);
            second.paint(p, Ink::Color((v + 1) % pens), Transparency::Mask);
        }
    }
    project.sheets[0].sprites[0].animations[0]
        .frames
        .push(second);
    let options = ExportOptions::parse(["exemple=non"]).map_err(|e| e.to_string())?;
    let files = run_export_with(&project, exporter, &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    let bas = files
        .iter()
        .find(|f| f.name.ends_with(".bas"))
        .ok_or("pas de .bas")?;
    let text = String::from_utf8_lossy(&bas.bytes).replace("\r\n", "\n");
    let base = text
        .lines()
        .find_map(|l| l.split("MEMORY &").nth(1))
        .and_then(|h| u16::from_str_radix(h.trim(), 16).ok())
        .map(|m| m + 1)
        .ok_or("adresse MEMORY introuvable")?;
    let ppb = cmode.pixels_per_byte();
    let wb = size.width / ppb;
    let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let inks: Vec<String> = ctx
        .codes
        .iter()
        .enumerate()
        .map(|(i, c)| format!("INK {i},{}", c.0))
        .collect();
    let show = |x: u32, y: u32, f: u32| match exporter {
        "cpc-basic-ext" => format!("|SPRITE,0,{x},{y},{f}"),
        _ => format!("CALL &{:04X},0,{x},{y},{f}", base + 3),
    };
    // Affichage avec sauvegarde du fond dans le tampon 0, et restauration.
    let show_save = |x: u32, y: u32, f: u32| match exporter {
        "cpc-basic-ext" => format!("|SPRITE,0,0,{x},{y},{f}"),
        _ => format!("CALL &{:04X},0,0,{x},{y},{f}", base + 3),
    };
    let restore = match exporter {
        "cpc-basic-ext" => "|EFFACE,0".to_owned(),
        _ => format!("CALL &{:04X},0", base + 6),
    };
    let mut extra = vec![format!("30000 MODE {mode_num}:BORDER 0:{}", inks.join(":"))];
    let mut line = 30010;
    for &(y0, c0) in POSITIONS.iter().chain([&BG]) {
        let (r0, r1) = (
            u32::from(y0).saturating_sub(2),
            (u32::from(y0) + BG_SPAN + size.height + 1).min(199),
        );
        let (k0, k1) = (
            u32::from(c0).saturating_sub(1),
            (u32::from(c0) + wb).min(79),
        );
        extra.push(format!(
            "{line} FOR y={r0} TO {r1}:a=&C000+INT(y/8)*80+(y MOD 8)*&800:FOR x={k0} TO {k1}:POKE a+x,&{FILL:02X}:NEXT:NEXT"
        ));
        line += 10;
    }
    for (n, &(y0, c0)) in POSITIONS.iter().enumerate() {
        extra.push(format!(
            "{line} {}",
            show(u32::from(c0) * ppb, u32::from(y0), n as u32)
        ));
        line += 10;
    }
    // Hors de l'écran (x + largeur > 640 points en mode 2, ou ligne 195) :
    // rien ne doit être dessiné.
    extra.push(format!("{line} {}", show(640 - ppb, 195, 0)));
    line += 10;
    // Fond : frame 0 en BG ; frame 1 sauvée par-dessus (4 lignes plus bas),
    // puis restaurée (deux fois : la seconde ne fait rien) ; frame 1 sauvée
    // en BG + BG_SPAN, laissée.
    let (by, bx) = (u32::from(BG.0), u32::from(BG.1) * ppb);
    for cmd in [
        show(bx, by, 0),
        show_save(bx, by + 4, 1),
        restore.clone(),
        restore.clone(),
        show_save(bx, by + BG_SPAN, 1),
    ] {
        extra.push(format!("{line} {cmd}"));
        line += 10;
    }
    extra.push(format!("{line} GOTO {line}"));
    let program = format!("{text}{}\n", extra.join("\n"));
    std::fs::write(dir.join(format!("{exporter}-mode{mode_num}.bas")), &program)
        .map_err(|e| e.to_string())?;
    let ascii = basic_ascii(&program);
    let dsk = build(&[DskFile {
        name: "SPRITES.BAS",
        bytes: &ascii,
    }])
    .map_err(|e| e.to_string())?;
    let dsk_path = dir.join(format!("{exporter}-mode{mode_num}.dsk"));
    std::fs::write(&dsk_path, dsk).map_err(|e| e.to_string())?;

    // Modèle de la mémoire écran.
    let frames: Vec<Vec<u8>> = project.sheets[0].sprites[0].animations[0]
        .frames
        .iter()
        .map(|f| encode_frame(cmode, f, true, mode.transparency))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let mut mem = vec![0u8; 0x4000];
    for &(y0, c0) in POSITIONS.iter().chain([&BG]) {
        for y in
            u32::from(y0).saturating_sub(2)..=(u32::from(y0) + BG_SPAN + size.height + 1).min(199)
        {
            for x in u32::from(c0).saturating_sub(1)..=(u32::from(c0) + wb).min(79) {
                mem[screen_addr(y, x)] = FILL;
            }
        }
    }
    let placed = [
        (u32::from(POSITIONS[0].0), u32::from(POSITIONS[0].1), 0usize),
        (u32::from(POSITIONS[1].0), u32::from(POSITIONS[1].1), 1),
        (u32::from(BG.0), u32::from(BG.1), 0),
        (u32::from(BG.0) + BG_SPAN, u32::from(BG.1), 1),
    ];
    for &(y0, c0, n) in &placed {
        let data = &frames[n];
        let mut i = 0;
        for row in 0..size.height {
            for c in 0..wb {
                let a = screen_addr(y0 + row, c0 + c);
                mem[a] = (mem[a] & data[i]) | data[i + 1];
                i += 2;
            }
        }
    }
    let pen_colour = |pen: u32| ctx.codes.get(pen as usize).map_or(0, |c| c.0);
    let expected = |x: u32, y: u32| -> u32 {
        let byte = mem[screen_addr(y, x / ppb)];
        pen_colour(decode_byte(cmode, byte)[(x % ppb) as usize])
    };

    let cap = dir.join(format!("capture-{exporter}-mode{mode_num}.png"));
    let mut cmd = Command::new(cpcec);
    cmd.args(["-O", "-S", "-+"]).arg(&dsk_path);
    if let Some(parent) = cpcec.parent() {
        cmd.current_dir(parent);
    }
    // Lancement automatique, chargement des DATA, fond et affichages.
    run_and_capture(&mut cmd, "cpcec", 25, &cap)?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let pw = 1u32 << (2 - mode_num.min(2));
    let width_px = 640 / pw;
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..200u32 {
        for x in 0..width_px {
            let want = expected(x, y);
            let got = img
                .get(ORIGIN.0 + x * pw + pw / 2, ORIGIN.1 + y * 2)
                .map(classify);
            if got != Some(want) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![
        format!(
            "{exporter}, mode {mode_num} : sprite {}×{}, frames 0 et 1 aux positions (ligne, octet) {POSITIONS:?}, bloc en &{base:04X}, appel hors écran ignoré ; fond sauvé puis restauré en {BG:?}",
            size.width, size.height
        ),
        format!("  écran cpcec ↔ attendu ({width_px}×200) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification des exports BASIC du CPC.
pub fn run() -> Result<Outcome, String> {
    let cpcec = find_cpcec("cpcec")
        .ok_or("cpcec introuvable (variable CPCEC ou ~/Logiciels/cpcec/cpcec)")?;
    let dir = work_dir("cpc-basic")?;
    let mut ok = true;
    let mut details = vec![format!("émulateur : {}", cpcec.display())];
    for exporter in ["cpc-basic", "cpc-basic-ext"] {
        for m in 0..3u8 {
            let (good, d) = run_case(&dir, &cpcec, m, exporter)?;
            ok &= good;
            details.extend(d);
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "cpc-basic",
        ok,
        details,
    })
}
