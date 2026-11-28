//! Vérification des exports BASIC du C64 (`c64-basic-sprites`, famille D,
//! et `c64-basic`, famille A) dans **VICE** (`x64sc`).
//!
//! Le programme exporté (sans exemple) est complété de lignes qui règlent
//! la bordure (14) et le fond (6), puis placent quatre sprites matériels :
//! le sprite 0 du projet (frame 0), le sprite 1 au-delà de x = 255 (bit 8
//! dans `$D010`), la frame 1 du sprite 0, et le sprite 1 qui chevauche le
//! sprite matériel 0 (le plus petit numéro est devant). Famille D : par le
//! sous-programme `GOSUB` ; famille A : par `POKE` et `SYS 49152`, sprites
//! agrandis (`agrandi=oui`), suivis de trois appels hors limites qui ne
//! doivent rien dessiner. Un cinquième cas (famille D) combine
//! agrandissement et `DATA` en décimal. Le `.prg` produit par l'export (tokeniseur de
//! l'éditeur) est lancé par `-autostart` ; VICE s'arrête au bout d'un
//! nombre de cycles et écrit sa capture (`-exitscreenshot`), palette
//! « Pepto » sans filtre comme la cible `c64`.
//!
//! Modèle : écran 320×200 de couleur 6 ; sprite matériel `h` en registre
//! `(X, Y)` → pixel d'écran `(X − 24, Y − 50)` ; l'origine de l'écran dans
//! la capture est repérée par la zone de couleur de fond.

use crate::{Outcome, has, work_dir};
use sprite_core::{HwColor, Ink, Project, Sprite, SpriteRef, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::c64::{decode_sprite, encode_sprite};
use sprite_formats::png_io::decode_png;
use sprite_hardware::profiles::c64::PALETTE;
use sprite_hardware::{ColorContext, find_mode};
use std::path::Path;
use std::process::{Command, Stdio};

/// Couleurs de bordure et de fond.
const BORDER: u32 = 14;
const BACKGROUND: u32 = 6;
/// Placements : (sprite matériel, sprite du projet, frame, X, Y).
const PLACED: [(u32, usize, usize, u32, u32); 4] = [
    (0, 0, 0, 60, 70),
    (1, 1, 0, 300, 110),
    (2, 0, 1, 120, 160),
    (3, 1, 0, 72, 80),
];

/// Projet de test : sprite de la cible `c64`, un second sprite de couleur
/// propre différente et une frame 1 pour le premier.
fn project(multicolor: bool) -> Result<Project, String> {
    let mut p = crate::c64::test_project(multicolor)?;
    let size = p.sheets[0].sprites[0].size;
    let mut f1 = p
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?
        .clone();
    for pt in size.rect().points() {
        if (pt.x + pt.y) % 4 == 0 {
            f1.paint(pt, Ink::Erase, Transparency::Index(0));
        }
    }
    p.sheets[0].sprites[0].animations[0].frames.push(f1);
    let mut b = Sprite::new("b", size, 0).map_err(|e| e.to_string())?;
    b.id = p.next_sprite_id();
    // Couleur propre : index 2 en multicolore, 1 en haute résolution.
    b.own_colors
        .insert(if multicolor { 2 } else { 1 }, HwColor(10));
    let colours = if multicolor { 4 } else { 2 };
    for pt in size.rect().points() {
        let v = ((pt.x * 3 + pt.y) % 7) as u32 % colours;
        b.animations[0].frames[0].paint(pt, Ink::Color(v), Transparency::Index(0));
    }
    p.sheets[0].sprites.push(b);
    Ok(p)
}

/// Un cas : famille (identifiant d'exporteur) et mode.
fn run_case(
    dir: &Path,
    id: &str,
    multicolor: bool,
    expand: bool,
    decimal: bool,
) -> Result<(bool, Vec<String>), String> {
    let sys = id == "c64-basic";
    let tag = format!(
        "{}-{}{}{}",
        if sys { "a" } else { "d" },
        if multicolor { "multicolore" } else { "hires" },
        if expand { "-agrandi" } else { "" },
        if decimal { "-decimal" } else { "" }
    );
    let mode_id = if multicolor {
        "hw-multicolor"
    } else {
        "hw-hires"
    };
    let (_, mode) = find_mode("c64", mode_id).ok_or("profil absent")?;
    let project = project(multicolor)?;
    let mut opts = vec!["exemple=non"];
    if expand {
        opts.push("agrandi=oui");
    }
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
    let show_line: Option<u32> = text
        .lines()
        .find_map(|l| {
            l.split("gosub ")
                .nth(1)
                .filter(|_| l.contains("rem afficher"))
        })
        .and_then(|n| n.trim().parse().ok());
    let first_block = |s: usize| -> Result<u32, String> {
        text.lines()
            .find_map(|l| {
                l.split(&format!("rem sprite {s} "))
                    .nth(1)
                    .and_then(|r| r.split("blocs ").nth(1))
                    .and_then(|r| r.split_whitespace().next())
                    .and_then(|n| n.parse().ok())
            })
            .ok_or_else(|| format!("premier bloc du sprite {s}"))
    };
    let colour_of = |s: usize| {
        let cc = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[s]);
        cc.codes
            .get(if multicolor { 2 } else { 1 })
            .map_or(0, |c| c.0)
    };
    let mut extra = vec![format!(
        "{} print chr$(147):poke 53280,{BORDER}:poke 53281,{BACKGROUND}",
        last + 10
    )];
    let mut line = last + 20;
    for &(h, s, f, x, y) in &PLACED {
        let cmd = if sys {
            format!(
                "poke 49155,{h}:poke 49156,{s}:poke 49157,{}:poke 49158,{}:poke 49159,{y}:poke 49160,{f}:sys 49152",
                x % 256,
                x / 256
            )
        } else {
            format!(
                "h={h}:b={}:c={}:x={x}:y={y}:gosub {}",
                first_block(s)? + f as u32,
                colour_of(s),
                show_line.ok_or("ligne du sous-programme introuvable")?
            )
        };
        extra.push(format!("{line} {cmd}"));
        line += 10;
    }
    if sys {
        // Paramètres hors limites (sprite matériel 8, frame 9, sprite du
        // projet 7) en des points visibles : rien ne doit être dessiné.
        for (h, s, f) in [(8, 0, 0), (4, 0, 9), (5, 7, 0)] {
            extra.push(format!(
                "{line} poke 49155,{h}:poke 49156,{s}:poke 49157,200:poke 49158,0:poke 49159,200:poke 49160,{f}:sys 49152"
            ));
            line += 10;
        }
    }
    extra.push(format!("{line} goto {line}"));
    // Le programme s'arrête sur son `end` (avant les sous-programmes) :
    // on le remplace par un saut vers les lignes ajoutées.
    let end_line = text
        .lines()
        .find(|l| l.split_whitespace().nth(1) == Some("end"))
        .ok_or("ligne end introuvable")?;
    let number = end_line.split_whitespace().next().unwrap_or("0");
    let text = text.replacen(
        &format!("{end_line}\n"),
        &format!("{number} goto {}\n", last + 10),
        1,
    );
    let program = format!("{text}{}\n", extra.join("\n"));
    std::fs::write(dir.join(format!("verif-{tag}.bas")), &program).map_err(|e| e.to_string())?;
    let prg = dir.join(format!("verif-{tag}.prg"));
    std::fs::write(
        &prg,
        sprite_formats::native::c64_prg::tokenize(&program).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;

    // Modèle : codes couleur de l'écran 320×200.
    let scale = if expand { 2 } else { 1 };
    let cc0 = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let shared = |i: usize| cc0.codes.get(i).map_or(0, |c| c.0);
    let mut screen = vec![BACKGROUND; 320 * 200];
    for &(_, s, f, x, y) in PLACED.iter().rev() {
        let frame = &project.sheets[0].sprites[s].animations[0].frames[f];
        let block = encode_sprite(frame, multicolor).map_err(|e| e.to_string())?;
        let idx = decode_sprite(&block, multicolor).map_err(|e| e.to_string())?;
        let (lw, pw) = if multicolor { (12, 2) } else { (24, 1) };
        for (i, &v) in idx.iter().enumerate() {
            if v == 0 {
                continue;
            }
            let code = match (multicolor, v) {
                (false, _) | (true, 2) => colour_of(s),
                (true, 1) => shared(1),
                _ => shared(3),
            };
            let (lx, ly) = ((i % lw) as u32, (i / lw) as u32);
            for dx in 0..pw * scale {
                for dy in 0..scale {
                    let sx = (x + lx * pw * scale + dx) as i64 - 24;
                    let sy = (y + ly * scale + dy) as i64 - 50;
                    if (0..320).contains(&sx) && (0..200).contains(&sy) {
                        screen[(sy * 320 + sx) as usize] = code;
                    }
                }
            }
        }
    }
    let mut used = screen.clone();
    used.push(BORDER);
    used.sort_unstable();
    used.dedup();
    let classify = |c: sprite_core::Rgba8| {
        used.iter()
            .copied()
            .min_by_key(|&k| PALETTE[k as usize].rgb.distance2(c))
            .unwrap_or(0)
    };

    let cap = dir.join(format!("capture-{tag}.png"));
    let status = crate::capture::on_display("x64sc")?
        .args([
            "-default",
            "-warp",
            "-sounddev",
            "dummy",
            "-autostartprgmode",
            "1",
            "-VICIIextpal",
            "-VICIIpalette",
            "pepto-pal.vpl",
            "-VICIIfilter",
            "0",
            "-limitcycles",
            "40000000",
            "-exitscreenshot",
        ])
        .arg(&cap)
        .arg("-autostart")
        .arg(&prg)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    // VICE quitte avec un code non nul à la limite de cycles : on juge sur
    // la capture.
    let _ = status;
    let img = decode_png(&std::fs::read(&cap).map_err(|e| format!("capture absente : {e}"))?)
        .map_err(|e| e.to_string())?;
    // Origine de l'écran : coin supérieur gauche de la zone de fond.
    let mut origin: Option<(u32, u32)> = None;
    for y in 0..img.size.height {
        for x in 0..img.size.width {
            if img.get(x, y).map(classify) == Some(BACKGROUND) {
                origin = Some(origin.map_or((x, y), |(a, b)| (a.min(x), b.min(y))));
            }
        }
    }
    let (ox, oy) = origin.ok_or("fond introuvable dans la capture")?;
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..200u32 {
        for x in 0..320u32 {
            let want = screen[(y * 320 + x) as usize];
            let got = img.get(ox + x, oy + y).map(classify);
            if got != Some(want) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![format!(
        "{id} {mode_id}{}{}{} — capture {}×{}, écran en ({ox}, {oy}) ; écran ↔ modèle (320×200) : {mismatches} pixel(s) différent(s)",
        if expand { ", agrandi" } else { "" },
        if decimal { ", DATA décimales" } else { "" },
        if sys {
            ", appels hors limites ignorés"
        } else {
            ""
        },
        img.size.width,
        img.size.height
    )];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, lu) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification des exports BASIC du C64.
pub fn run() -> Result<Outcome, String> {
    if !has("x64sc") {
        return Err("outil manquant : x64sc (VICE)".into());
    }
    let dir = work_dir("c64-basic")?;
    let version = Command::new("x64sc")
        .arg("-version")
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .to_owned()
        })
        .unwrap_or_default();
    let mut ok = true;
    let mut details = vec![
        format!("émulateur : {version}"),
        format!(
            "placements (sprite matériel, sprite, frame, X, Y) {PLACED:?}, bordure {BORDER}, fond {BACKGROUND}"
        ),
    ];
    let cases = [
        ("c64-basic-sprites", false, false, false),
        ("c64-basic-sprites", true, false, false),
        ("c64-basic-sprites", false, true, true),
        ("c64-basic", false, true, false),
        ("c64-basic", true, true, false),
    ];
    for (id, multicolor, expand, decimal) in cases {
        match run_case(&dir, id, multicolor, expand, decimal) {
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
        name: "c64-basic",
        ok,
        details,
    })
}
