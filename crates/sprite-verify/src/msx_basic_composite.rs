//! Vérification de `msx-basic-sprites` pour les **sprites composés**
//! (tranche 6 de la proposition de composition) : MSX1 (plans superposés du
//! TMS9918A, `msx1/hw-composite`) et MSX2 (plans superposés ou combinés par
//! OU, bit CC posé par `COLOR SPRITE$`, `msx2/hw-composite`).
//!
//! Le programme exporté (sans exemple) est complété de lignes qui effacent
//! l'écran puis placent les objets par le sous-programme `composer` (`H`
//! premier plan, `S` sprite, `F` frame, `X`, `Y`) ; sa ligne `END` est
//! remplacée par un saut vers ces lignes. Il est placé avec `AUTOEXEC.BAS` sur
//! une disquette et lancé par le Disk BASIC :
//!
//! - **MSX1** : projet de la cible `msx1-composite` (objet A de trois plans,
//!   objet B de deux plans dans un ordre de pile permuté) avec une frame 1 de
//!   A ; A frame 0 sur les plans 0–2, B sur les plans 3–4, A frame 1 sur les
//!   plans 5–7, sur des lignes distinctes (4 sprites par ligne) ; msxec `-m0`
//!   (ROM MSX BASIC de Microsoft, Disk BASIC 1.0) et openMSX (turbo R, ROM
//!   système de l'utilisateur), fond de couleur 4 ;
//! - **MSX2** : projet de la cible `msx2-composite` (A : OU de quatre plans
//!   à codes 1, 2, 4, 8 ; B : OU de trois plans à codes choisis ligne par
//!   ligne ; C : trois plans superposés) avec une frame 1 de C ; A sur les
//!   plans 0–3 et B sur les plans 4–6 (7 sprites par ligne), C frame 0 sur
//!   les plans 7–9 et C frame 1 sur les plans 10–12 ; msxec `-m1` (MSX2) et
//!   `-m2` (MSX2+), openMSX (turbo R), fond de code 0 (noir) ;
//! - **grille × couches MSX1** (ADR-074) : projet `grid_project` de la
//!   cible `msx1-composite` (carré 32×32 et bande 64×16 sur un plan, objet
//!   32×16 de trois plans sur des zones différentes, tuiles de 16×16) ; le
//!   programme prend la forme « grille » (`DX()`, `DY()`). Placements : le
//!   carré en (200, 192) sur les sprites 0–3, dont la rangée 1 tombe sur
//!   l'octet Y **208** (remplacé par 209 : sans cette garde, les sprites
//!   suivants disparaîtraient tous) ; le carré visible, la bande (4 sprites
//!   par ligne), l'objet de trois plans ; une seconde bande en x = 220 dont
//!   la 4e tuile (x = 268, au-delà de 255) est cachée par le programme ;
//!   msxec `-m0` et openMSX (turbo R) ;
//! - **grille × couches MSX2** (ADR-075) : projet `grid_project` de la
//!   cible `msx2-composite` (carré 32×32 de deux plans superposés, bande
//!   64×16 en OU de codes 2 et 4, bande 128×16 d'un plan, tuiles de 16×16,
//!   8 sprites matériels chacun) ; forme « grille » du mode 2 (`DX()`,
//!   `DY()`, `COLOR SPRITE$` par tuile). Placements : le carré en (200, 200)
//!   sur les sprites 0–7, dont la rangée 1 tombe sur l'octet Y **216**
//!   (remplacé par 217 : sans cette garde, les sprites suivants
//!   disparaîtraient tous) ; le carré visible ; la bande en OU (8 sprites par
//!   ligne) ; la bande d'un plan en x = 150, dont la 8e tuile (x = 262) est
//!   cachée par le programme ; les 32 sprites sont employés ; msxec `-m1`,
//!   `-m2` et openMSX (turbo R) ;
//! - **sprites d'un plan** (MSX1 et MSX2, msxec `-m0` et `-m1`) : le
//!   programme garde la forme des modes simples (aucun `composer`) ; les
//!   lignes ajoutées placent les sprites par `PUT SPRITE` (et
//!   `COLOR SPRITE$` en mode 2).
//!
//! La capture est comparée pixel par pixel à **l'image composée éditée** de
//! chaque placement (couleur de chaque index ou code, indépendamment de la
//! décomposition), haut de l'objet en `y + 1` (le VDP affiche un sprite une
//! ligne sous sa coordonnée verticale).

use crate::capture::run_and_capture;
use crate::cpc::find_cpcec;
use crate::msxemu::openmsx_raw_disk;
use crate::{Outcome, work_dir};
use sprite_core::{Project, Rgba8, SpriteRef};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::msx_dsk::{DskFile, basic_ascii, build};
use sprite_hardware::model::PhysicalPalette;
use sprite_hardware::profiles::msx1::PALETTE;
use sprite_hardware::{ColorContext, find_mode};
use sprite_render::Image;
use std::path::Path;
use std::process::Command;

/// Placement : (premier plan, sprite du projet, frame, x et y de `PUT SPRITE`).
type Placed = (u32, usize, usize, u32, u32);

/// MSX1 : A frame 0, B, A frame 1.
const PLACED_MSX1: [Placed; 3] = [(0, 0, 0, 40, 29), (3, 1, 0, 48, 119), (5, 0, 1, 180, 69)];
/// MSX2 : A (OU 4 plans), B (OU 3 plans), C frame 0 et frame 1 (superposition).
const PLACED_MSX2: [Placed; 4] = [
    (0, 0, 0, 40, 29),
    (4, 1, 0, 120, 29),
    (7, 2, 0, 40, 99),
    (10, 2, 1, 120, 99),
];

/// MSX1 en grille × couches (`grid_project`, 4 sprites matériels par objet) :
/// carré hors écran (octet Y 192 puis 208 → 209), carré, bande, objet de
/// trois plans, bande coupée à droite (tuile en x = 268 cachée).
const PLACED_GRID: [Placed; 5] = [
    (0, 0, 0, 200, 192),
    (4, 0, 0, 40, 19),
    (8, 1, 0, 100, 69),
    (12, 2, 0, 180, 119),
    (16, 1, 0, 220, 149),
];

/// MSX2 en grille × couches (`msx2_composite::grid_project`, 8 sprites
/// matériels par objet, les 32 sprites employés) : carré dont la rangée 1
/// tombe sur l'octet Y 216 (→ 217), carré visible, bande en OU (8 sprites
/// par ligne), bande d'un plan coupée à droite (tuile en x = 262 cachée).
const PLACED_GRID_MSX2: [Placed; 4] = [
    (0, 0, 0, 200, 200),
    (8, 0, 0, 40, 19),
    (16, 1, 0, 100, 69),
    (24, 2, 0, 150, 119),
];

/// Sprites d'un plan : sprite 0 sur le plan 0, sprite 1 sur le plan 1.
const PLACED_SINGLE: [Placed; 2] = [(0, 0, 0, 40, 29), (1, 1, 0, 120, 99)];

/// Émulateur d'un cas.
#[derive(Debug, Clone, Copy)]
enum Run {
    /// msxec, modèle `-m0`, `-m1` ou `-m2`.
    Msxec(&'static str),
    /// openMSX, turbo R.
    TurboR,
}

/// Ajoute au sprite `s` une frame 1 : frame 0 décalée d'un pixel vers la
/// gauche (colonne 0 reportée en colonne 15).
fn add_shifted_frame(p: &mut Project, s: usize) -> Result<(), String> {
    let f0 = p
        .frame(SpriteRef::new(0, s).anim(0).frame(0))
        .map_err(|e| e.to_string())?
        .clone();
    let mut f1 = f0.clone();
    let w = f0.size().width as i32;
    for pt in f0.size().rect().points() {
        let src = sprite_core::Point::new((pt.x + 1) % w, pt.y);
        f1.pixels.set(pt, f0.pixels.get(src).unwrap_or(0));
    }
    p.sheets[0].sprites[s].animations[0].frames.push(f1);
    Ok(())
}

/// Projet MSX1 : `msx1-composite` (A trois plans, B deux plans) + frame 1 de A.
pub fn msx1_project() -> Result<Project, String> {
    let mut p = crate::msx1_composite::test_project(16, [2, 1])?;
    p.name = "verif-msx1-basic-compose".into();
    add_shifted_frame(&mut p, 0)?;
    Ok(p)
}

/// Projet MSX1 de sprites d'**un** plan (forme des modes simples du
/// programme) : A réduit au plan 1 (index 1), B au plan 2 (index 2).
pub fn msx1_single_project() -> Result<Project, String> {
    use sprite_core::{LayerKind, LayerStack};
    let mut p = crate::msx1_composite::test_project(16, [2, 1])?;
    p.name = "verif-msx1-basic-plan".into();
    for (s, slot) in [(0usize, 1u8), (1, 2)] {
        let sprite = &mut p.sheets[0].sprites[s];
        sprite.layers = Some(LayerStack::new([LayerKind::TmsPlane { slot }]));
        let f = &mut sprite.animations[0].frames[0];
        for pt in sprite_core::Size::new(16, 16).rect().points() {
            let v = f.pixels.get(pt).unwrap_or(0);
            let keep = if s == 0 { v != 0 } else { v == 2 };
            f.pixels.set(pt, if keep { u32::from(slot) } else { 0 });
        }
    }
    Ok(p)
}

/// Projet MSX2 de sprites d'**un** plan superposé (une couleur par ligne) :
/// A et C de `msx2-composite`, une couleur par ligne.
pub fn msx2_single_project() -> Result<Project, String> {
    use sprite_core::{LayerKind, LayerStack, V9938Combine};
    let mut p = crate::msx2_composite::example_project()?;
    p.name = "verif-msx2-basic-plan".into();
    p.sheets[0].sprites.remove(1);
    for sprite in &mut p.sheets[0].sprites {
        sprite.layers = Some(LayerStack::new([LayerKind::V9938Plane {
            slot: 1,
            combine: V9938Combine::Overlay,
        }]));
        let f = &mut sprite.animations[0].frames[0];
        for pt in sprite_core::Size::new(16, 16).rect().points() {
            let v = f.pixels.get(pt).unwrap_or(0);
            f.pixels
                .set(pt, if v == 0 { 0 } else { 2 + (pt.y % 13) as u32 });
        }
    }
    Ok(p)
}

/// Projet MSX2 : `msx2-composite` (A, B, C) + frame 1 de C.
pub fn msx2_project() -> Result<Project, String> {
    let mut p = crate::msx2_composite::example_project()?;
    p.name = "verif-msx2-basic-compose".into();
    add_shifted_frame(&mut p, 2)?;
    Ok(p)
}

/// Exécute la disquette `dsk` ; renvoie l'image, l'origine de l'écran, son
/// échelle et un libellé. `tall` : écran de 212 lignes (SCREEN 5) ; `secs` :
/// délai avant la capture (le chargement des `DATA` par le BASIC est lent).
fn shoot(
    dir: &Path,
    dsk: &Path,
    run: Run,
    tag: &str,
    tall: bool,
    secs: u32,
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
            // Chargement des DATA plus long que pour `msx-basic` (13 motifs).
            run_and_capture(&mut cmd, "msxec", u64::from(secs), &cap)?;
            let img = sprite_formats::png_io::decode_png(
                &std::fs::read(&cap).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            let origin = if tall { (64, 28) } else { (64, 48) };
            Ok((
                img,
                origin,
                2,
                format!("msxec {model} ({}), Disk BASIC 1.0", msxec.display()),
            ))
        }
        Run::TurboR => {
            let (m, roms) = crate::msx2plus::turbo_r_machine()?;
            let img = openmsx_raw_disk(dir, dsk, &m, tag, secs, Some(&roms))?;
            Ok((
                img,
                if tall { (32, 14) } else { (32, 24) },
                1,
                format!("{}, machine {m}", crate::msxemu::openmsx_version()),
            ))
        }
    }
}

/// Programme de vérification (texte) : export sans exemple ; forme composée :
/// `END` remplacé par un saut vers les placements (`composer`) ; forme des
/// modes simples (sprites d'un plan) : placements ajoutés à la fin par
/// `PUT SPRITE` (et `COLOR SPRITE$` en mode 2), motif = premier motif du
/// sprite + frame, couleur lue dans le commentaire du sprite (mode 1).
fn program(project: &Project, placed: &[Placed], clear: &str) -> Result<String, String> {
    let options = ExportOptions::parse(["exemple=non"]).map_err(|e| e.to_string())?;
    let files = run_export_with(
        project,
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
    let compose: Option<u32> = text
        .lines()
        .find(|l| l.contains("' Composer"))
        .and_then(|l| l.split("GOSUB ").nth(1))
        .and_then(|r| r.split_whitespace().next())
        .and_then(|n| n.parse().ok());
    let Some(compose) = compose else {
        return simple_program(&text, last, placed, clear);
    };
    let end_line = text
        .lines()
        .find(|l| l.split_whitespace().collect::<Vec<_>>().get(1..) == Some(&["END"]))
        .ok_or("ligne END introuvable")?;
    let number = end_line.split_whitespace().next().unwrap_or("0");
    let text = text.replacen(
        &format!("{end_line}\n"),
        &format!("{number} GOTO {}\n", last + 10),
        1,
    );
    let mut extra = vec![format!("{} {clear}", last + 10)];
    let mut line = last + 20;
    for &(h, s, f, x, y) in placed {
        extra.push(format!(
            "{line} H={h}:S={s}:F={f}:X={x}:Y={y}:GOSUB {compose}"
        ));
        line += 10;
    }
    extra.push(format!("{line} GOTO {line}"));
    Ok(format!("{text}{}\n", extra.join("\n")))
}

/// Programme de la forme des modes simples (voir [`program`]).
fn simple_program(text: &str, last: u32, placed: &[Placed], clear: &str) -> Result<String, String> {
    // « ' sprite n nom : motifs a a b[, couleur c] ».
    let info = |s: usize| -> Result<(u32, Option<u32>), String> {
        let l = text
            .lines()
            .find(|l| l.contains(&format!("' sprite {s} ")))
            .ok_or_else(|| format!("commentaire du sprite {s}"))?;
        let first = l
            .split("motifs ")
            .nth(1)
            .and_then(|r| r.split_whitespace().next())
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| format!("premier motif du sprite {s}"))?;
        let colour = l
            .split("couleur ")
            .nth(1)
            .and_then(|r| r.trim().parse().ok());
        Ok((first, colour))
    };
    let mut extra = vec![format!("{} {clear}", last + 10)];
    let mut line = last + 20;
    for &(h, s, f, x, y) in placed {
        let (first, colour) = info(s)?;
        let m = first + f as u32;
        extra.push(match colour {
            Some(c) => format!("{line} PUT SPRITE {h},({x},{y}),{c},{m}"),
            None => format!("{line} COLOR SPRITE$({h})=C$({m}):PUT SPRITE {h},({x},{y}),,{m}"),
        });
        line += 10;
    }
    extra.push(format!("{line} GOTO {line}"));
    Ok(format!("{text}{}\n", extra.join("\n")))
}

/// Un cas : machine du projet, émulateur.
fn run_case(
    dir: &Path,
    msx1: bool,
    project: &Project,
    run: Run,
    tag: &str,
) -> Result<(bool, Vec<String>), String> {
    let machine = if msx1 { "msx1" } else { "msx2" };
    let (_, mode) = find_mode(machine, "hw-composite").ok_or("profil absent")?;
    let report = sprite_hardware::validate::validate_project(project);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    let single = project
        .sprites()
        .all(|(_, s)| s.layers.as_ref().is_some_and(|l| l.len() == 1));
    let grid = mode
        .composition
        .is_some_and(|rule| project.sprites().any(|(_, s)| rule.is_multi_tile(s.size)));
    let (placed, backdrop, clear): (&[Placed], u32, &str) = match (msx1, single) {
        _ if grid && msx1 => (&PLACED_GRID, 4, "COLOR 15,4,4:CLS"),
        _ if grid => (&PLACED_GRID_MSX2, 0, "COLOR 15,0,0:CLS"),
        (_, true) => (
            &PLACED_SINGLE,
            if msx1 { 4 } else { 0 },
            if msx1 {
                "COLOR 15,4,4:CLS"
            } else {
                "COLOR 15,0,0:CLS"
            },
        ),
        (true, false) => (&PLACED_MSX1, 4, "COLOR 15,4,4:CLS"),
        (false, false) => (&PLACED_MSX2, 0, "COLOR 15,0,0:CLS"),
    };
    let text = program(project, placed, clear)?;
    std::fs::write(dir.join(format!("verif-{tag}.bas")), &text).map_err(|e| e.to_string())?;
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
                bytes: basic_ascii(&text),
            },
        ])
        .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;

    // Modèle : images composées éditées (code TMS9918 en MSX1, code de
    // couleur V9938 en MSX2), plan de plus petit numéro devant.
    let mut screen = vec![backdrop; 256 * 192];
    let mut order: Vec<&Placed> = placed.iter().collect();
    order.sort_by_key(|p| std::cmp::Reverse(p.0));
    for &&(_, s, f, x, y) in &order {
        let cc = ColorContext::for_sprite(mode, project, &project.sheets[0].sprites[s]);
        let frame = project
            .frame(SpriteRef::new(0, s).anim(0).frame(f))
            .map_err(|e| e.to_string())?;
        for pt in frame.size().rect().points() {
            let v = frame.pixels.get(pt).unwrap_or(0);
            if v == 0 {
                continue;
            }
            let code = if msx1 { cc.codes[v as usize].0 } else { v };
            let (sx, sy) = (x + pt.x as u32, y + 1 + pt.y as u32);
            if sx < 256 && sy < 192 {
                screen[(sy * 256 + sx) as usize] = code;
            }
        }
    }
    let phys = PhysicalPalette::Rgb {
        r_bits: 3,
        g_bits: 3,
        b_bits: 3,
    };
    let cc0 = ColorContext::for_sprite(mode, project, &project.sheets[0].sprites[0]);
    let rgb = |v: u32| -> Rgba8 {
        if msx1 {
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
    // 40 s suffisent jusqu'à ~700 octets de DATA (13 motifs de mode 2) ; la
    // grille du mode 2 en a 1152 (24 motifs et leurs couleurs).
    let data_bytes: usize = text
        .lines()
        .filter_map(|l| {
            l.split_once("DATA \"")
                .map(|(_, r)| r.split('"').next().unwrap_or("").len() / 2)
        })
        .sum();
    let secs = if data_bytes > 700 { 90 } else { 40 };
    let (img, origin, scale, label) = shoot(dir, &dsk, run, tag, !msx1, secs)?;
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
    let opaque = screen.iter().filter(|&&c| c != backdrop).count();
    let mut details = vec![
        format!("{machine} (hw-composite) — émulateur : {label}"),
        format!(
            "  placements (premier plan, sprite, frame, x, y) {placed:?}, {opaque} pixel(s) de sprite, {} couleur(s) ; écran ↔ images composées (256×192) : {mismatches} pixel(s) différent(s)",
            used.len()
        ),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification.
pub fn run() -> Result<Outcome, String> {
    let dir = work_dir("msx-basic-composite")?;
    let p1 = msx1_project()?;
    let p2 = msx2_project()?;
    let s1 = msx1_single_project()?;
    let s2 = msx2_single_project()?;
    let g1 = crate::msx1_composite::grid_project()?;
    let g2 = crate::msx2_composite::grid_project()?;
    let mut ok = true;
    let mut details = Vec::new();
    let cases: [(bool, &Project, Run, &str); 12] = [
        (true, &p1, Run::Msxec("-m0"), "msx1-msxec"),
        (true, &p1, Run::TurboR, "msx1-turbor-openmsx"),
        (false, &p2, Run::Msxec("-m1"), "msx2-msxec"),
        (false, &p2, Run::Msxec("-m2"), "msx2plus-msxec"),
        (false, &p2, Run::TurboR, "msx2-turbor-openmsx"),
        (true, &s1, Run::Msxec("-m0"), "msx1-un-plan-msxec"),
        (false, &s2, Run::Msxec("-m1"), "msx2-un-plan-msxec"),
        (true, &g1, Run::Msxec("-m0"), "msx1-grille-msxec"),
        (true, &g1, Run::TurboR, "msx1-grille-turbor-openmsx"),
        (false, &g2, Run::Msxec("-m1"), "msx2-grille-msxec"),
        (false, &g2, Run::Msxec("-m2"), "msx2plus-grille-msxec"),
        (false, &g2, Run::TurboR, "msx2-grille-turbor-openmsx"),
    ];
    for (msx1, project, run, tag) in cases {
        match run_case(&dir, msx1, project, run, tag) {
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
        name: "msx-basic-composite",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant_and_programs_compose() {
        for p in [
            msx1_project().unwrap(),
            msx2_project().unwrap(),
            msx1_single_project().unwrap(),
            msx2_single_project().unwrap(),
        ] {
            let report = sprite_hardware::validate::validate_project(&p);
            assert!(!report.has_errors(), "{:?}", report.diagnostics);
        }
        let t = program(&msx2_project().unwrap(), &PLACED_MSX2, "CLS").unwrap();
        assert!(t.contains("COLOR SPRITE$(H+R)=C$(M)"), "{t}");
        assert!(!t.lines().any(|l| l.ends_with(" END")), "{t}");
        let t = program(&msx1_single_project().unwrap(), &PLACED_SINGLE, "CLS").unwrap();
        assert!(!t.contains("Composer"), "{t}");
        assert!(t.contains("PUT SPRITE 1,(120,99),3,1"), "{t}");
        // Grille : forme « grille », gardes de l'octet Y 208 et de X > 255.
        let g = crate::msx1_composite::grid_project().unwrap();
        let t = program(&g, &PLACED_GRID, "CLS").unwrap();
        for want in [
            "DX(1)=16:DY(1)=0",
            "IF V=208 THEN V=209",
            "IF U>255 THEN U=0:V=209",
        ] {
            assert!(t.contains(want), "{want}\n{t}");
        }
        assert!(t.contains("H=16:S=1:F=0:X=220:Y=149:GOSUB "), "{t}");
        // Grille du mode 2 : garde de l'octet Y 216, COLOR SPRITE$ par tuile.
        let g = crate::msx2_composite::grid_project().unwrap();
        let t = program(&g, &PLACED_GRID_MSX2, "CLS").unwrap();
        for want in [
            "IF V=216 THEN V=217",
            "IF U>255 THEN U=0:V=217",
            "COLOR SPRITE$(H+R)=C$(M)",
            "H=24:S=2:F=0:X=150:Y=119:GOSUB ",
        ] {
            assert!(t.contains(want), "{want}\n{t}");
        }
    }
}
