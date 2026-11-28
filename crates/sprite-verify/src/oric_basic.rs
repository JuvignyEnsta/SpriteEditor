//! Vérification des exports BASIC de l'Oric Atmos (`oric-basic`, famille
//! A, et `oric-basic-ext`, famille B) dans **Oricutron** (Atmos, ROM 1.1b).
//!
//! Le programme exporté (sans exemple) est complété : son `END` devient un
//! saut vers des lignes ajoutées qui remplissent un fond à motif (`POKE`)
//! autour des zones, affichent la frame 0 puis la frame 1 (`CALL B` ou
//! `!`), appellent la routine hors de l'écran (à droite, en bas, x au-delà
//! de 239) et hors table (sprite 5, frame 7) sur des zones témoins, sauvent
//! et restaurent le fond (frame 0 affichée, frame 1 sauvée par-dessus 4
//! lignes plus bas, deux restaurations, frame 1 sauvée plus bas et
//! laissée), puis bouclent. Le programme est **tokenisé** par l'éditeur
//! ([`sprite_formats::native::oric_tap`]) et passé en cassette à Oricutron,
//! qui tape `CLOAD""` : il se lance seul. L'écran est capturé toutes les
//! 5 secondes jusqu'à ce qu'il corresponde au modèle (la dernière
//! instruction dessinée est celle de la zone du fond : un état
//! intermédiaire ne peut pas lui être égal) ou jusqu'au délai.
//!
//! Modèle : mémoire HIRES à `$40` (papier, ce que laisse `HIRES` ; encre 7
//! et papier 0 en début de ligne), zones de fond, frames appliquées par
//! `(écran AND masque) OR donnée`, décodée par
//! [`sprite_hardware::profiles::oric::decode_cell`].

use crate::capture::{capture_window, on_display};
use crate::oric::{find_oricutron, prepare, test_project};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Rgba8, SpriteRef, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::oric::encode_frame;
use sprite_formats::native::oric_tap;
use sprite_formats::png_io::decode_png;
use sprite_hardware::profiles::oric::{PALETTE, decode_cell};
use std::path::Path;
use std::process::Stdio;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Octets de fond (colonnes paires, impaires) : données, bit 6 à 1.
const FILL: (u8, u8) = (0x55, 0x6A);

/// Un cas : exporteur, DATA décimales ou non.
fn run_case(
    dir: &Path,
    exe: &Path,
    id: &str,
    decimal: bool,
) -> Result<(bool, Vec<String>), String> {
    let bang = id == "oric-basic-ext";
    let tag = format!(
        "{}{}",
        if bang { "b" } else { "a" },
        if decimal { "-dec" } else { "" }
    );
    let mut project = test_project()?;
    let size = project.sheets[0].sprites[0].size;
    let mut f1 = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?
        .clone();
    for pt in size.rect().points() {
        if (pt.x + pt.y) % 3 == 0 {
            f1.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    project.sheets[0].sprites[0].animations[0].frames.push(f1);
    let mut opts = vec!["exemple=non"];
    if decimal {
        opts.push("data=decimal");
    }
    let options = ExportOptions::parse(opts).map_err(|e| e.to_string())?;
    let files = run_export_with(&project, id, &ExportScope::Project, &options)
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
    let end_line = text
        .lines()
        .find(|l| l.split_whitespace().nth(1) == Some("END"))
        .ok_or("ligne END introuvable")?;
    let number = end_line.split_whitespace().next().unwrap_or("0");
    let text = text.replacen(
        &format!("{end_line}\n"),
        &format!("{number} GOTO {}\n", last + 10),
        1,
    );

    // Géométrie (ligne, cellule).
    let frames: Vec<Vec<u8>> = project.sheets[0].sprites[0].animations[0]
        .frames
        .iter()
        .map(|f| encode_frame(f, Transparency::Mask))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let (w, h) = (size.width / 6, size.height);
    let positions: [(u32, u32); 2] = [(20, 4), (101, 20)];
    let (bg, shift, span) = ((120u32, 28u32), 4, h + 6);
    let mut rects: Vec<(u32, u32, u32, u32)> = positions
        .iter()
        .map(|&(r, c)| (r - 2, r + h + 1, c - 2, c + w + 1))
        .collect();
    // Témoins : à droite (cellule 41 - w), en bas (ligne 201 - h), x = 246
    // (cellule 41), sprite 5 et frame 7.
    let right = 41 - w;
    rects.push((58, 58 + h + 1, right - 4, 39));
    rects.push((201 - h - 2, 199, 0, w + 3));
    // x = 246 : une cellule 41 mal refusée déborderait au début de la
    // ligne suivante.
    rects.push((38, 40 + h + 1, 0, 5));
    let tab = (140u32, 10u32);
    rects.push((tab.0 - 2, tab.0 + h + 1, tab.1 - 2, tab.1 + w + 1));
    rects.push((bg.0 - 2, bg.0 + span + h + 1, bg.1 - 2, bg.1 + w + 1));
    let call = |n: u32, x: u32, y: u32, f: u32, slot: u8| {
        if bang {
            if slot == 255 {
                format!("! {n},{x},{y},{f}")
            } else {
                format!("! {n},{x},{y},{f},{slot}")
            }
        } else {
            format!("POKE B+6,{n}:POKE B+7,{x}:POKE B+8,{y}:POKE B+9,{f}:POKE B+10,{slot}:CALL B")
        }
    };
    let restore = if bang { "! 0" } else { "POKE B+10,0:CALL B+3" };
    let mut extra = Vec::new();
    let mut line = last + 10;
    let mut push = |t: String| {
        extra.push(format!("{line} {t}"));
        line += 10;
    };
    for &(r0, r1, k0, k1) in &rects {
        push(format!(
            "FOR Y={r0} TO {r1}:FOR X={k0} TO {k1}:POKE 40960+40*Y+X,{}+{}*(X-2*INT(X/2)):NEXT X,Y",
            FILL.0,
            FILL.1 - FILL.0
        ));
    }
    for (f, &(r, c)) in positions.iter().enumerate() {
        push(call(0, 6 * c, r, f as u32, 255));
    }
    push(call(0, 6 * right, 60, 0, 255));
    push(call(0, 12, 201 - h, 0, 255));
    push(call(0, 246, 40, 0, 255));
    push(call(5, 6 * tab.1, tab.0, 0, 255));
    push(call(0, 6 * tab.1, tab.0, 7, 255));
    push(call(0, 6 * bg.1, bg.0, 0, 255));
    push(call(0, 6 * bg.1, bg.0 + shift, 1, 0));
    push(restore.into());
    push(restore.into());
    push(call(0, 6 * bg.1, bg.0 + span, 1, 0));
    extra.push(format!("{line} GOTO {line}"));
    let program = format!("{text}{}\n", extra.join("\n"));
    std::fs::write(dir.join(format!("verif-{tag}.bas")), &program).map_err(|e| e.to_string())?;
    let tokens = oric_tap::tokenize(&program).map_err(|e| e.to_string())?;
    let tap =
        std::path::absolute(dir.join(format!("verif-{tag}.tap"))).map_err(|e| e.to_string())?;
    std::fs::write(&tap, oric_tap::basic_tap("VERIF", &tokens, true)).map_err(|e| e.to_string())?;

    // Modèle de l'écran.
    let mut mem = vec![0x40u8; 8000];
    for &(r0, r1, k0, k1) in &rects {
        for r in r0..=r1 {
            for c in k0..=k1 {
                mem[(r * 40 + c) as usize] = if c % 2 == 0 { FILL.0 } else { FILL.1 };
            }
        }
    }
    let draws = [
        (0usize, positions[0]),
        (1, positions[1]),
        (0, bg),
        (1, (bg.0 + span, bg.1)),
    ];
    let wu = w as usize;
    for &(f, (row, cell)) in &draws {
        for r in 0..h as usize {
            for c in 0..wu {
                let (m, d) = (frames[f][r * 2 * wu + c], frames[f][r * 2 * wu + wu + c]);
                let a = (row as usize + r) * 40 + cell as usize + c;
                mem[a] = (mem[a] & m) | d;
            }
        }
    }
    let mut screen = vec![0u8; 240 * 200];
    for y in 0..200usize {
        let (mut ink, mut paper) = (7u8, 0u8);
        for c in 0..40usize {
            let px = decode_cell(mem[y * 40 + c], &mut ink, &mut paper);
            screen[y * 240 + c * 6..y * 240 + c * 6 + 6].copy_from_slice(&px);
        }
    }

    // Oricutron : captures toutes les 5 s jusqu'à l'égalité ou au délai.
    let mut child = on_display(exe)?
        .args([
            "--machine",
            "atmos",
            "--rendermode",
            "soft",
            "--statusbar",
            "none",
            "--scanlines",
            "off",
        ])
        .arg(&tap)
        .current_dir(dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let cap = dir.join(format!("capture-{tag}.png"));
    let started = Instant::now();
    let mut result = Err("aucune capture".to_owned());
    while started.elapsed() < Duration::from_secs(300) {
        sleep(Duration::from_secs(5));
        if capture_window("oricutron", &cap).is_err() {
            continue;
        }
        let Ok(img) = std::fs::read(&cap)
            .map_err(|e| e.to_string())
            .and_then(|b| decode_png(&b).map_err(|e| e.to_string()))
        else {
            continue;
        };
        let (mut mismatches, mut first) = (0, None);
        for y in 0..200u32 {
            for x in 0..240u32 {
                let want = PALETTE[screen[(y * 240 + x) as usize] as usize].rgb;
                let got = img.get(80 + 2 * x, 14 + 2 * y).unwrap_or(Rgba8::BLACK);
                if want.distance2(got) > 3 * 8 * 8 {
                    mismatches += 1;
                    first.get_or_insert((x, y, want, got));
                }
            }
        }
        result = Ok((mismatches, first));
        if mismatches == 0 {
            break;
        }
    }
    // Arrêt de l'émulateur : son échec éventuel ne change pas le résultat.
    let _ = child.kill();
    let _ = child.wait();
    let (mismatches, first) = result?;
    let mut details = vec![format!(
        "{id}{} : frames 0 et 1 en (ligne, cellule) {positions:?}, appels hors écran (droite, bas, x = 246) et hors table, fond sauvé et restauré deux fois en {bg:?} ; écran Oricutron ↔ modèle (240×200) : {mismatches} point(s) différent(s) après {} s",
        if decimal { " (DATA décimales)" } else { "" },
        started.elapsed().as_secs()
    )];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification des exports BASIC de l'Oric.
pub fn run() -> Result<Outcome, String> {
    let exe = find_oricutron().ok_or("Oricutron introuvable (variable ORICUTRON)")?;
    let dir = work_dir("oric-basic")?;
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verify-cache/oric");
    let copy = prepare(&exe, &cache)?;
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : Oricutron (copie de {}), Atmos, ROM basic11b ; cassette tokenisée par l'éditeur",
        exe.display()
    )];
    for (id, decimal) in [
        ("oric-basic", false),
        ("oric-basic-ext", false),
        ("oric-basic-ext", true),
    ] {
        match run_case(&dir, &copy, id, decimal) {
            Ok((good, d)) => {
                ok &= good;
                details.extend(d);
            }
            Err(e) => {
                ok = false;
                details.push(format!("{id} : erreur : {e}"));
            }
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "oric-basic",
        ok,
        details,
    })
}
