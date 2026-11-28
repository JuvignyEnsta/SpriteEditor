//! Vérification des exports BASIC du Spectrum (`zx-basic`, famille A, et
//! `zx-boriel`, famille C) dans **ZXSEC** (émulateur Spectrum de l'auteur
//! de cpcec), avec la ROM 48K de Sinclair (`spectrum.rom` à côté de
//! l'exécutable).
//!
//! `zx-boriel` : mêmes opérations écrites en Boriel ZX Basic (boucles
//! `FOR`, `SpriteShow`, boucle `DO`/`LOOP` finale) insérées avant le `END`
//! du source exporté, compilé par `zxbc -f tap -B -a` (Boriel ZX Basic,
//! `~/Logiciels/zxbasic/zxbc.py` ou variable `ZXBC`) ; le reste est commun.
//!
//! Le programme exporté (sans exemple) est complété de lignes de
//! vérification : `BORDER`/`PAPER`/`INK`/`CLS`, fond à motif (`&5A`) autour
//! des positions de test (adresses écran calculées en BASIC), frame 0 puis
//! frame 1 du sprite de test par `POKE` des paramètres et `RANDOMIZE USR`,
//! un appel hors de l'écran qui ne doit rien dessiner, et le test des
//! tampons de fond (affichage sauvé par-dessus un sprite, restauré deux
//! fois, puis affichage sauvé laissé ; attributs compris). Le programme
//! tokenisé est placé sur une cassette `.tap`, que ZXSEC charge et lance
//! seul (`-R` : sans limitation de vitesse) ; la fenêtre est capturée et
//! comparée point par point au modèle (bitmap et attributs).

use crate::capture::run_and_capture;
use crate::cpc::find_cpcec;
use crate::spectrum::{POSITIONS, Zx, classify, norm, test_project};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::spectrum::encode_frame;
use sprite_formats::native::zx_tap::{program_tap, tokenize};
use sprite_formats::png_io::decode_png;
use sprite_hardware::{ColorContext, find_mode};
use std::process::Command;

/// Octet de fond autour des positions de test.
const FILL: u8 = 0x5A;
/// Zone du test de sauvegarde du fond (ligne, colonne) et écart vertical
/// entre ses deux affichages conservés.
const BG: (u8, u8) = (150, 10);
const BG_SPAN: u32 = 20;
/// Origine de l'écran 256×192 dans la fenêtre de ZXSEC (zoom 100 %, un
/// point sur 2 × 2).
const ORIGIN: (u32, u32) = (64, 48);

fn zx_at(bitmap: &[u8], attrs: &[u8], x: usize, y: usize) -> Zx {
    let bit = bitmap[y * 32 + x / 8] & (0x80 >> (x % 8)) != 0;
    let a = attrs[(y / 8) * 32 + x / 8];
    let bright = a & 0x40 != 0;
    let c = if bit { a & 7 } else { (a >> 3) & 7 };
    norm(u32::from(c) + if bright { 8 } else { 0 })
}

/// Compilateur Boriel (`ZXBC` ou `~/Logiciels/zxbasic/zxbc.py`).
fn find_zxbc() -> Option<std::path::PathBuf> {
    if let Ok(p) = std::env::var("ZXBC") {
        return Some(p.into());
    }
    let p = std::path::Path::new(&std::env::var("HOME").ok()?).join("Logiciels/zxbasic/zxbc.py");
    p.exists().then_some(p)
}

/// Exécute la vérification de l'export BASIC du Spectrum (famille A).
pub fn run() -> Result<Outcome, String> {
    run_target("zx-basic")
}

/// Exécute la vérification de l'export Boriel ZX Basic (famille C).
pub fn run_boriel() -> Result<Outcome, String> {
    run_target("zx-boriel")
}

/// Vérification commune ; `target` : `zx-basic` ou `zx-boriel`.
fn run_target(target: &'static str) -> Result<Outcome, String> {
    let zxsec = find_cpcec("zxsec").ok_or("zxsec introuvable (~/Logiciels/cpcec/zxsec)")?;
    let rom = zxsec.with_file_name("spectrum.rom");
    if !rom.exists() {
        return Err(format!("ROM 48K absente : {}", rom.display()));
    }
    let dir = work_dir(target)?;
    let mut project = test_project()?;
    let size = project.sheets[0].sprites[0].size;
    // Frame 1 : même dessin, points supplémentaires transparents.
    let mut second = project.sheets[0].sprites[0].animations[0].frames[0].clone();
    for p in size.rect().points() {
        if (p.x + p.y) % 3 == 0 {
            second.paint(p, Ink::Erase, Transparency::Mask);
        }
    }
    project.sheets[0].sprites[0].animations[0]
        .frames
        .push(second);
    let options = ExportOptions::parse(["exemple=non"]).map_err(|e| e.to_string())?;
    let files = run_export_with(&project, target, &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(
        &files
            .iter()
            .find(|f| f.name.ends_with(".bas"))
            .ok_or("pas de .bas")?
            .bytes,
    )
    .into_owned();
    let wb = size.width / 8;
    // Zones remplies du fond : positions de test, puis zone du test de
    // sauvegarde du fond (sur BG_SPAN lignes de plus).
    let zones = [
        (POSITIONS[0].0, POSITIONS[0].1, 0u32),
        (POSITIONS[1].0, POSITIONS[1].1, 0),
        (BG.0, BG.1, BG_SPAN),
    ];
    let (tap, base) = if target == "zx-basic" {
        let base: u32 = text
            .lines()
            .find_map(|l| l.split("CLEAR ").nth(1))
            .and_then(|v| v.trim().parse::<u32>().ok())
            .map(|v| v + 1)
            .ok_or("adresse CLEAR introuvable")?;
        let par = base + 6;
        let mut extra = vec!["9000 BORDER 7: PAPER 7: INK 0: CLS".to_owned()];
        let mut line = 9010;
        for &(y0, c0, span) in &zones {
            let (r0, r1) = (
                u32::from(y0).saturating_sub(2),
                (u32::from(y0) + span + size.height + 1).min(191),
            );
            let (k0, k1) = (
                u32::from(c0).saturating_sub(1),
                (u32::from(c0) + wb).min(31),
            );
            extra.push(format!(
                "{line} FOR y={r0} TO {r1}: LET h=INT (y/64): LET r=y-64*h: LET e=INT (r/8): LET a=16384+2048*h+256*(r-8*e)+32*e: FOR x={k0} TO {k1}: POKE a+x,{FILL}: NEXT x: NEXT y"
            ));
            line += 10;
        }
        // fond : 255 = sans sauvegarde, 0 = tampon 0.
        let call = |x: u32, y: u32, f: u32, fond: u32| {
            format!(
                "POKE {par},0: POKE {},{x}: POKE {},{y}: POKE {},{f}: POKE {},{fond}: RANDOMIZE USR {base}",
                par + 1,
                par + 2,
                par + 3,
                par + 4
            )
        };
        let restore = format!("POKE {},0: RANDOMIZE USR {}", par + 4, base + 3);
        for (n, &(y0, c0)) in POSITIONS.iter().enumerate() {
            extra.push(format!(
                "{line} {}",
                call(u32::from(c0) * 8, u32::from(y0), n as u32, 255)
            ));
            line += 10;
        }
        // Hors de l'écran (colonne 31 + largeur, ligne 190) : rien ne doit être
        // dessiné.
        extra.push(format!("{line} {}", call(248, 190, 0, 255)));
        line += 10;
        // Fond : frame 0 en BG, frame 1 sauvée par-dessus (4 lignes plus
        // bas) puis restaurée deux fois, frame 1 sauvée BG_SPAN plus bas.
        let (by, bx) = (u32::from(BG.0), u32::from(BG.1) * 8);
        for cmd in [
            call(bx, by, 0, 255),
            call(bx, by + 4, 1, 0),
            restore.clone(),
            restore.clone(),
            call(bx, by + BG_SPAN, 1, 0),
        ] {
            extra.push(format!("{line} {cmd}"));
            line += 10;
        }
        extra.push(format!("{line} GO TO {line}"));
        let program = format!("{text}{}\n", extra.join("\n"));
        std::fs::write(dir.join("verif.bas"), &program).map_err(|e| e.to_string())?;
        let tokens = tokenize(&program).map_err(|e| e.to_string())?;
        let first: u16 = program
            .split_whitespace()
            .next()
            .and_then(|n| n.parse().ok())
            .ok_or("premier numéro de ligne")?;
        let tap = dir.join("verif.tap");
        std::fs::write(&tap, program_tap("SPRITES", &tokens, first)).map_err(|e| e.to_string())?;
        (tap, Some(base))
    } else {
        let zxbc = find_zxbc()
            .ok_or("Boriel ZX Basic introuvable (~/Logiciels/zxbasic/zxbc.py ou ZXBC)")?;
        let mut extra = vec![
            "DIM x, y, h, r, e AS UBYTE".to_owned(),
            "DIM a AS UINTEGER".to_owned(),
            "BORDER 7: PAPER 7: INK 0: CLS".to_owned(),
        ];
        for &(y0, c0, span) in &zones {
            let (r0, r1) = (
                u32::from(y0).saturating_sub(2),
                (u32::from(y0) + span + size.height + 1).min(191),
            );
            let (k0, k1) = (
                u32::from(c0).saturating_sub(1),
                (u32::from(c0) + wb).min(31),
            );
            extra.push(format!(
                "FOR y = {r0} TO {r1}: h = y / 64: r = y - 64 * h: e = r / 8: a = 16384 + 2048 * CAST(UINTEGER, h) + 256 * CAST(UINTEGER, r - 8 * e) + 32 * CAST(UINTEGER, e): FOR x = {k0} TO {k1}: POKE a + x, {FILL}: NEXT x: NEXT y"
            ));
        }
        for (n, &(y0, c0)) in POSITIONS.iter().enumerate() {
            extra.push(format!("SpriteShow(0, {}, {y0}, {n})", u32::from(c0) * 8));
        }
        extra.push("SpriteShow(0, 248, 190, 0)".to_owned());
        let (by, bx) = (u32::from(BG.0), u32::from(BG.1) * 8);
        extra.push(format!("SpriteShow(0, {bx}, {by}, 0)"));
        extra.push(format!("SpriteShowSave(0, 0, {bx}, {}, 1)", by + 4));
        extra.push("SpriteRestore(0)".to_owned());
        extra.push("SpriteRestore(0)".to_owned());
        extra.push(format!("SpriteShowSave(0, 0, {bx}, {}, 1)", by + BG_SPAN));
        extra.push("DO: LOOP".to_owned());
        let marker = "END\n\nzxbblob:\n";
        let at = text
            .find(marker)
            .ok_or("fin du programme Boriel introuvable")?;
        let program = format!("{}{}\n{}", &text[..at], extra.join("\n"), &text[at..]);
        std::fs::write(dir.join("verif.bas"), &program).map_err(|e| e.to_string())?;
        let r = Command::new("python3")
            .arg(&zxbc)
            .args(["-f", "tap", "-B", "-a", "-o", "verif.tap", "verif.bas"])
            .current_dir(&dir)
            .output()
            .map_err(|e| e.to_string())?;
        if !r.status.success() {
            return Err(format!(
                "zxbc : {}{}",
                String::from_utf8_lossy(&r.stdout),
                String::from_utf8_lossy(&r.stderr)
            ));
        }
        (dir.join("verif.tap"), None)
    };

    // Modèle de l'écran.
    let (_, mode) = find_mode("zx-spectrum", "sw-attr8x8").ok_or("profil absent")?;
    let cc = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let frames: Vec<Vec<u8>> = project.sheets[0].sprites[0].animations[0]
        .frames
        .iter()
        .map(|f| encode_frame(&cc, f, true))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let mut bitmap = vec![0u8; 32 * 192];
    let mut attrs = vec![0x38u8; 768];
    for &(y0, c0, span) in &zones {
        for y in u32::from(y0).saturating_sub(2)..=(u32::from(y0) + span + size.height + 1).min(191)
        {
            for x in u32::from(c0).saturating_sub(1)..=(u32::from(c0) + wb).min(31) {
                bitmap[(y * 32 + x) as usize] = FILL;
            }
        }
    }
    let placed = [
        (POSITIONS[0].0, POSITIONS[0].1, 0usize),
        (POSITIONS[1].0, POSITIONS[1].1, 1),
        (BG.0, BG.1, 0),
        (BG.0 + BG_SPAN as u8, BG.1, 1),
    ];
    for &(y0, c0, n) in &placed {
        let data = &frames[n];
        let mut i = 0;
        for row in 0..size.height as usize {
            for c in 0..wb as usize {
                let b = &mut bitmap[(y0 as usize + row) * 32 + c0 as usize + c];
                *b = (*b & data[i]) | data[i + 1];
                i += 2;
            }
        }
        for r in 0..(size.height as usize).div_ceil(8) {
            for c in 0..wb as usize {
                attrs[(y0 as usize / 8 + r) * 32 + c0 as usize + c] = data[i];
                i += 1;
            }
        }
    }

    let cap = dir.join("capture-zxsec.png");
    let mut cmd = Command::new(&zxsec);
    cmd.args(["-R", "-O", "-S", "-+"]).arg(&tap);
    if let Some(parent) = zxsec.parent() {
        cmd.current_dir(parent);
    }
    run_and_capture(&mut cmd, "zxsec", 20, &cap)?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut mismatches = 0;
    let mut first_diff = None;
    for y in 0..192usize {
        for x in 0..256usize {
            let want = zx_at(&bitmap, &attrs, x, y);
            let got = img
                .get(ORIGIN.0 + 2 * x as u32 + 1, ORIGIN.1 + 2 * y as u32 + 1)
                .map(classify);
            if got != Some(want) {
                mismatches += 1;
                first_diff.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![
        format!("émulateur : {} (ROM 48K de Sinclair)", zxsec.display()),
        format!(
            "{target} : sprite {}×{}, frames 0 et 1 aux positions (ligne, colonne) {POSITIONS:?}{}, appel hors écran ignoré ; fond sauvé puis restauré en {BG:?}",
            size.width,
            size.height,
            base.map(|b| format!(", bloc en {b}")).unwrap_or_default()
        ),
        format!("  écran ZXSEC ↔ attendu (256×192) : {mismatches} point(s) différent(s)"),
    ];
    if let Some(f) = first_diff {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: target,
        ok: mismatches == 0,
        details,
    })
}
