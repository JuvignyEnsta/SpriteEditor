//! Vérification des exports BASIC du C64 pour les **sprites composés**
//! (`c64/hw-composite`, tranche 6 de la proposition de composition) :
//! `c64-basic-sprites` (famille D, sous-programme `composer`) et `c64-basic`
//! (famille A, routine `c64c`) dans **VICE** (`x64sc`).
//!
//! Le programme exporté (sans exemple) est complété, comme pour la cible
//! `c64-basic`, de lignes qui règlent la bordure (14) et le fond (6) puis
//! placent les sprites ; sa ligne `end` est remplacée par un saut vers ces
//! lignes. Quatre cas :
//!
//! 1. **D, trois couches** : le sprite composé de la cible `c64-composite`
//!    (contour haute résolution devant, corps multicolore, couche haute
//!    résolution derrière), plus une frame 1 décalée de deux pixels, et un
//!    sprite d'une couche haute résolution ; placements : sprite 0 frame 0
//!    sur les sprites matériels 0–2, sprite 1 sur le sprite matériel 3 au-delà
//!    de x = 255, sprite 0 frame 1 sur les sprites matériels 4–6 à un X impair
//!    au-delà de 255 (`composer`, `h`, `s`, `f`, `x`, `y`) ;
//! 2. **A, même projet, agrandi** (`agrandi=oui`) par `POKE` et `SYS 49152`,
//!    suivis de trois appels hors limites (sprite matériel 6 pour trois
//!    couches, frame 9, sprite 7) qui ne doivent rien dessiner ;
//! 3. **D, couches uniques de types différents** (un sprite multicolore et un
//!    sprite haute résolution d'une couche) : forme « composée » du programme ;
//! 4. **D, couches uniques multicolores** : forme des modes simples (aucun
//!    `composer`), sous-programme d'affichage `h`, `b`, `c`, `x`, `y` ;
//! 5. **D, grille × couches** (ADR-073) : un sprite de 48×21 (corps
//!    multicolore sur deux tuiles, contour sur la tuile de droite : 3 sprites
//!    matériels, deux frames) et un sprite de 24×42 (2 tuiles) ; forme
//!    « grille » (`dx()`, `dy()`), dernier placement sur les sprites 5 à 7 ;
//! 6. **A, même projet, agrandi** : routine `c64g`, décalages doublés.
//!
//! Modèle : écran 320×200 de couleur 6 ; chaque placement dessine **l'image
//! composée éditée** (couleur de chaque index, indépendamment de la
//! décomposition), sprite matériel `h` en registre `(X, Y)` → pixel d'écran
//! `(X − 24, Y − 50)`, agrandi ×2 au besoin ; les placements ne se recouvrent
//! pas. La capture (palette « Pepto » sans filtre) est comparée pixel par
//! pixel.

use crate::{Outcome, has, work_dir};
use sprite_core::{HwColor, LayerKind, LayerStack, Project, Size, Sprite, SpriteRef};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::png_io::decode_png;
use sprite_hardware::profiles::c64::PALETTE;
use sprite_hardware::{ColorContext, find_mode};
use std::path::Path;
use std::process::{Command, Stdio};

/// Couleurs de bordure et de fond.
const BORDER: u32 = 14;
const BACKGROUND: u32 = 6;
/// Couleur propre du sprite haute résolution d'une couche (index 4).
const SINGLE: u32 = 10;

/// Placement : (premier sprite matériel, sprite du projet, frame, X, Y).
type Placed = (u32, usize, usize, u32, u32);

/// Cas 1 et 2 : composé de trois couches (frames 0 et 1) et sprite d'une
/// couche haute résolution.
const PLACED_LAYERS: [Placed; 3] = [
    (0, 0, 0, 160, 100),
    (3, 1, 0, 300, 100),
    (4, 0, 1, 263, 160),
];
/// Cas 3 et 4 : deux sprites d'une couche.
const PLACED_SINGLE: [Placed; 2] = [(0, 0, 0, 100, 100), (1, 1, 0, 200, 140)];

/// Projet des cas 1 et 2 : sprite composé de `c64-composite` avec une frame 1
/// (motif décalé de deux pixels, paires multicolores conservées) et sprite
/// « b » d'une couche haute résolution (index 4, couleur propre 10).
pub fn layers_project() -> Result<Project, String> {
    let mut p = crate::c64_composite::test_project()?;
    p.name = "verif-c64-basic-compose".into();
    let size = Size::new(24, 21);
    let mut f1 = p.sheets[0].sprites[0].animations[0].frames[0].clone();
    for pt in size.rect().points() {
        f1.pixels
            .set(pt, crate::c64_composite::pattern(pt.x + 2, pt.y));
    }
    p.sheets[0].sprites[0].animations[0].frames.push(f1);
    let mut b = Sprite::new("b", size, 0).map_err(|e| e.to_string())?;
    b.id = p.next_sprite_id();
    b.layers = Some(LayerStack::new([LayerKind::C64Hires { slot: 1 }]));
    b.own_colors
        .insert(LayerKind::C64_HIRES_BASE + 1, HwColor(SINGLE));
    for pt in size.rect().points() {
        if (pt.x * 2 + pt.y) % 5 < 2 {
            b.animations[0].frames[0].pixels.set(pt, 4);
        }
    }
    p.sheets[0].sprites.push(b);
    Ok(p)
}

/// Cas 5 et 6 (grille × couches, ADR-073) : sprite 0 de 48×21 (3 sprites
/// matériels), frames 0 et 1, puis sprite 1 de 24×42 (2 sprites matériels),
/// puis sprite 0 frame 1 sur les sprites matériels 5 à 7, au-delà de X = 255.
const PLACED_GRID: [Placed; 3] = [(0, 0, 0, 40, 60), (3, 1, 0, 300, 60), (5, 0, 1, 263, 160)];

/// Projet des cas 5 et 6 : sprite 0 en grille 48×21 (corps multicolore sur
/// les deux tuiles, contour haute résolution devant sur la tuile de droite),
/// frame 1 décalée de deux pixels (mêmes tuiles occupées) ; sprite 1 de 24×42
/// d'une couche haute résolution (deux tuiles l'une sous l'autre, couleur
/// propre 10).
pub fn grid_project() -> Result<Project, String> {
    let hires = LayerKind::C64Hires { slot: 1 };
    let px = |shift: i32| {
        move |x: i32, y: i32| -> u32 {
            let pair = (x + shift) / 2;
            if x >= 24 && (x * 3 + y + shift) % 7 == 0 {
                4
            } else if (pair * 2 + y) % 5 == 4 {
                0
            } else {
                1 + ((pair + y) % 3) as u32
            }
        }
    };
    let size = Size::new(48, 21);
    let mut p = crate::c64_composite::grid_project(
        "verif-c64-basic-grille",
        size,
        &[hires, LayerKind::C64Multicolor],
        px(0),
    )?;
    let mut f1 = p.sheets[0].sprites[0].animations[0].frames[0].clone();
    let shifted = px(2);
    for pt in size.rect().points() {
        f1.pixels.set(pt, shifted(pt.x, pt.y));
    }
    p.sheets[0].sprites[0].animations[0].frames.push(f1);
    let tall = Size::new(24, 42);
    let mut b = Sprite::new("b", tall, 0).map_err(|e| e.to_string())?;
    b.id = p.next_sprite_id();
    b.layers = Some(LayerStack::new([hires]));
    b.own_colors
        .insert(LayerKind::C64_HIRES_BASE + 1, HwColor(SINGLE));
    for pt in tall.rect().points() {
        if (pt.x * 2 + pt.y) % 5 < 2 || pt.y == 41 {
            b.animations[0].frames[0].pixels.set(pt, 4);
        }
    }
    p.sheets[0].sprites.push(b);
    Ok(p)
}

/// Projet des cas 3 (`mixed`) et 4 : sprite « a » d'une couche multicolore
/// (index 1 à 3) et sprite « b » d'une couche haute résolution (`mixed`) ou
/// multicolore.
pub fn single_project(mixed: bool) -> Result<Project, String> {
    let mut p = crate::c64_composite::test_project()?;
    p.name = "verif-c64-basic-couche".into();
    let size = Size::new(24, 21);
    let a = &mut p.sheets[0].sprites[0];
    a.name = "a".into();
    a.layers = Some(LayerStack::new([LayerKind::C64Multicolor]));
    for pt in size.rect().points() {
        let v = ((pt.x / 2 + pt.y) % 4) as u32;
        a.animations[0].frames[0].pixels.set(pt, v);
    }
    let mut b = Sprite::new("b", size, 0).map_err(|e| e.to_string())?;
    b.id = p.next_sprite_id();
    if mixed {
        b.layers = Some(LayerStack::new([LayerKind::C64Hires { slot: 1 }]));
        b.own_colors
            .insert(LayerKind::C64_HIRES_BASE + 1, HwColor(SINGLE));
        for pt in size.rect().points() {
            if (pt.x + pt.y) % 3 == 0 {
                b.animations[0].frames[0].pixels.set(pt, 4);
            }
        }
    } else {
        b.layers = Some(LayerStack::new([LayerKind::C64Multicolor]));
        b.own_colors.insert(2, HwColor(SINGLE));
        for pt in size.rect().points() {
            let v = ((pt.x / 2 * 3 + pt.y) % 4) as u32;
            b.animations[0].frames[0].pixels.set(pt, v);
        }
    }
    p.sheets[0].sprites.push(b);
    Ok(p)
}

/// Numéro de la ligne appelée par `gosub` dans la ligne `rem <marque>`.
fn gosub_of(text: &str, mark: &str) -> Option<u32> {
    text.lines()
        .find(|l| l.contains(&format!("rem {mark}")))
        .and_then(|l| l.rsplit("gosub ").next())
        .and_then(|n| n.trim().parse().ok())
}

/// Un cas : exporteur, projet, placements, options.
fn run_case(
    dir: &Path,
    tag: &str,
    id: &str,
    project: &Project,
    placed: &[Placed],
    expand: bool,
) -> Result<(bool, Vec<String>), String> {
    let sys = id == "c64-basic";
    let (_, mode) = find_mode("c64", "hw-composite").ok_or("profil absent")?;
    let report = sprite_hardware::validate::validate_project(project);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    let mut opts = vec!["exemple=non"];
    if expand {
        opts.push("agrandi=oui");
    }
    let options = ExportOptions::parse(opts).map_err(|e| e.to_string())?;
    let files =
        run_export_with(project, id, &ExportScope::Project, &options).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(
        &files
            .iter()
            .find(|f| f.name.ends_with(".bas"))
            .ok_or("pas de .bas")?
            .bytes,
    )
    .into_owned();
    std::fs::write(dir.join(format!("export-{tag}.bas")), &text).map_err(|e| e.to_string())?;
    let last: u32 = text
        .lines()
        .last()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .ok_or("dernier numéro de ligne")?;
    let compose = gosub_of(&text, "composer");
    let show = gosub_of(&text, "afficher");
    // La forme composée annonce les couleurs des couches de chaque sprite.
    let composite_form = text.lines().any(|l| l.contains("rem   couleurs"));
    // La forme grille (ADR-073) annonce en plus les tuiles.
    let grid_form = text.lines().any(|l| l.contains("rem   tuiles"));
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
    let ctx_of = |s: usize| ColorContext::for_sprite(mode, project, &project.sheets[0].sprites[s]);
    let mut extra = vec![format!(
        "{} print chr$(147):poke 53280,{BORDER}:poke 53281,{BACKGROUND}",
        last + 10
    )];
    let mut line = last + 20;
    for &(h, s, f, x, y) in placed {
        let cmd = if sys {
            format!(
                "poke 49155,{h}:poke 49156,{s}:poke 49157,{}:poke 49158,{}:poke 49159,{y}:poke 49160,{f}:sys 49152",
                x % 256,
                x / 256
            )
        } else if let Some(c) = compose {
            format!("h={h}:s={s}:f={f}:x={x}:y={y}:gosub {c}")
        } else {
            // Forme des modes simples : couleur propre du multicolore (index 2).
            let colour = ctx_of(s).codes.get(2).map_or(0, |c| c.0);
            format!(
                "h={h}:b={}:c={colour}:x={x}:y={y}:gosub {}",
                first_block(s)? + f as u32,
                show.ok_or("ligne du sous-programme introuvable")?
            )
        };
        extra.push(format!("{line} {cmd}"));
        line += 10;
    }
    if sys {
        // Hors limites (h + 3 couches > 8, frame 9, sprite 7) en des points
        // visibles : rien ne doit être dessiné ni modifié.
        for (h, s, f) in [(6, 0, 0), (0, 0, 9), (0, 7, 0)] {
            extra.push(format!(
                "{line} poke 49155,{h}:poke 49156,{s}:poke 49157,90:poke 49158,0:poke 49159,200:poke 49160,{f}:sys 49152"
            ));
            line += 10;
        }
    }
    extra.push(format!("{line} goto {line}"));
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

    // Modèle : images composées éditées, du sprite matériel le plus grand au
    // plus petit (le plus petit numéro est devant).
    let scale = if expand { 2 } else { 1 };
    let mut screen = vec![BACKGROUND; 320 * 200];
    let mut order: Vec<&Placed> = placed.iter().collect();
    order.sort_by_key(|p| std::cmp::Reverse(p.0));
    for &&(_, s, f, x, y) in &order {
        let cc = ctx_of(s);
        let frame = project
            .frame(SpriteRef::new(0, s).anim(0).frame(f))
            .map_err(|e| e.to_string())?;
        for pt in frame.size().rect().points() {
            if !frame.is_opaque(pt, mode.transparency) {
                continue;
            }
            let code = cc.codes[frame.pixels.get(pt).unwrap_or(0) as usize].0;
            for dx in 0..scale {
                for dy in 0..scale {
                    let sx = (x + pt.x as u32 * scale + dx) as i64 - 24;
                    let sy = (y + pt.y as u32 * scale + dy) as i64 - 50;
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
            "60000000",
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
    let opaque = screen.iter().filter(|&&c| c != BACKGROUND).count();
    let mut details = vec![format!(
        "{tag} : {id}, forme {}{}{} ; placements (h, sprite, frame, X, Y) {placed:?} ; {opaque} pixel(s) de sprite attendus ; capture {}×{}, écran en ({ox}, {oy}) ; écran ↔ images composées (320×200) : {mismatches} pixel(s) différent(s)",
        if grid_form {
            "grille"
        } else if composite_form {
            "composée"
        } else {
            "des modes simples"
        },
        if expand { ", agrandi" } else { "" },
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

/// Exécute la vérification.
pub fn run() -> Result<Outcome, String> {
    if !has("x64sc") {
        return Err("outil manquant : x64sc (VICE)".into());
    }
    let dir = work_dir("c64-basic-composite")?;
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
    let mut details = vec![format!("émulateur : {version}")];
    let layers = layers_project()?;
    let mixed = single_project(true)?;
    let single = single_project(false)?;
    let grid = grid_project()?;
    let cases: [(&str, &str, &Project, &[Placed], bool); 6] = [
        (
            "d-3-couches",
            "c64-basic-sprites",
            &layers,
            &PLACED_LAYERS,
            false,
        ),
        (
            "a-3-couches-agrandi",
            "c64-basic",
            &layers,
            &PLACED_LAYERS,
            true,
        ),
        (
            "d-couches-uniques-mixtes",
            "c64-basic-sprites",
            &mixed,
            &PLACED_SINGLE,
            false,
        ),
        (
            "d-couches-uniques-multicolores",
            "c64-basic-sprites",
            &single,
            &PLACED_SINGLE,
            false,
        ),
        ("d-grille", "c64-basic-sprites", &grid, &PLACED_GRID, false),
        ("a-grille-agrandi", "c64-basic", &grid, &PLACED_GRID, true),
    ];
    for (tag, id, project, placed, expand) in cases {
        match run_case(&dir, tag, id, project, placed, expand) {
            Ok((good, d)) => {
                ok &= good;
                details.extend(d);
            }
            Err(e) => {
                ok = false;
                details.push(format!("{tag} : erreur : {e}"));
            }
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "c64-basic-composite",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        for p in [
            layers_project().unwrap(),
            single_project(true).unwrap(),
            single_project(false).unwrap(),
            grid_project().unwrap(),
        ] {
            let report = sprite_hardware::validate::validate_project(&p);
            assert!(!report.has_errors(), "{:?}", report.diagnostics);
        }
        // Grille : 3 puis 2 sprites matériels, mêmes tuiles pour les deux
        // frames ; les placements tiennent dans les 8 sprites.
        let g = grid_project().unwrap();
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        let n: Vec<usize> = g.sheets[0]
            .sprites
            .iter()
            .map(|s| sprite_hardware::compose::channels(mode, s))
            .collect();
        assert_eq!(n, vec![3, 2]);
        assert!(PLACED_GRID.iter().all(|&(h, s, ..)| h as usize + n[s] <= 8));
        // La frame 1 diffère de la frame 0.
        let p = layers_project().unwrap();
        let s = &p.sheets[0].sprites[0];
        assert_ne!(
            s.animations[0].frames[0].pixels.data(),
            s.animations[0].frames[1].pixels.data()
        );
        assert_eq!(
            s.animations[0].frames[1]
                .pixels
                .get(sprite_core::Point::new(0, 0)),
            Some(crate::c64_composite::pattern(2, 0))
        );
    }
}
