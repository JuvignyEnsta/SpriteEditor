//! Vérification Coleco ADAM (VDP TMS9928A, ADR-078) : cartouches
//! `coleco-rom` exportées, exécutées dans **MAME** (pilote `adam`), sans
//! fenêtre.
//!
//! Les ROM de l'ADAM (`adam.zip` : OS7 `os7.u2`, EOS, etc., plus
//! `adam_ddp.zip`, `adam_fdc.zip`, `adam_kb.zip`, `adam_prn.zip`) sont **lues
//! en place** (option `-rompath` de MAME) dans le premier répertoire qui
//! contient `adam.zip` : variable `ADAM_ROMPATH`, `~/Emulations/Coleco`,
//! `~/.mame/roms`, `~/mame/roms`, `/media/<utilisateur>/SHARE/bios/mame`.
//! Aucune copie n'en est faite. Si `coleco.zip` (BIOS du ColecoVision) est
//! présent au même endroit, les cartouches sont aussi lancées par le pilote
//! `coleco`.
//!
//! La cible `colecovision` (ADR-079) lance les mêmes cas dans le seul
//! pilote `coleco` et **échoue** si `coleco.zip` est introuvable (mêmes
//! répertoires, variable `COLECO_ROMPATH` en tête) : c'est elle qui fonde le
//! statut « vérifié en émulateur » du ColecoVision.
//!
//! Chaque cas exporte un projet par `coleco-rom` (la cartouche fournie à
//! l'utilisateur), l'assemble avec sjasmplus, lance MAME (`-cart1`), et un
//! script Lua prend une capture (`video:snapshot()`) après 3 s de temps
//! émulé. La capture native fait 280×216 : écran actif de 256×192 en (12,
//! 12), bordure de 12 pixels de la couleur de fond (MAME `tms9928a.cpp`,
//! `set_raw`). Elle est comparée **exactement**, pixel par pixel, bordure
//! comprise, aux couleurs de la palette du profil (celle de MAME) :
//!
//! 1. `hw-sprite` : cinq sprites 16×16 de couleurs différentes, 4 sur la
//!    première rangée (4 par ligne), modèle = images éditées ;
//! 2. `hw-composite` : objets de trois et deux plans superposés (projet du
//!    cas 1 de `msx1-composite`, converti du MSX1 vers l'ADAM) ;
//! 3. `hw-composite`, grille × couches : carré 32×32, bande 64×16 (4 sprites
//!    sur chaque ligne), objet de trois plans à 4 sprites par ligne ;
//! 4. `sw-graphic2` : sprite 24×16 (segments à deux couleurs, une couleur
//!    trouée, transparents, deux couleurs trouées) affiché deux fois sur un
//!    fond rayé, dont une à une ligne non multiple de 8 ; modèle = écran
//!    Graphic II (`tms_graphic2::Screen`) ; les pixels opaques sont en outre
//!    comparés aux couleurs éditées ;
//! 5. `sw-graphic2` : sprite 8×56 qui franchit la limite entre le premier et
//!    le deuxième tiers de l'écran (ligne 64).

use crate::msx1_composite::{composed_screen, grid_project, test_project};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Size, Sprite, SpriteRef, Transparency};
use sprite_formats::export::{
    ExportScope, TMS_G2_BACKGROUND, TMS_G2_BACKGROUND_COLOUR, composite_rom_layout,
    grid_rom_layout, run_export, tms_g2_example_positions,
};
use sprite_formats::native::tms_graphic2::{Screen, encode_frame};
use sprite_formats::png_io::decode_png;
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::msx1::PALETTE;
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Script Lua de pilotage (MAME 0.264) : capture après 3 s émulées.
const RUN_LUA: &str = r#"-- sprite-verify : capture de la cartouche Coleco.
sub = emu.add_machine_frame_notifier(function()
  if manager.machine.time:as_double() >= 3 then
    manager.machine.video:snapshot()
    manager.machine:exit()
  end
end)
"#;

/// Couleur de fond (registre 7) des cartouches d'exemple : noir.
const BACKDROP: u8 = 1;

/// Taille de la capture native de MAME et position de l'écran actif.
const CAPTURE: (u32, u32) = (280, 216);
const ACTIVE: (u32, u32) = (12, 12);

/// Répertoire des ROM (lues en place) qui contient `archive` (`adam.zip`
/// ou `coleco.zip`) ; `var` : variable d'environnement consultée d'abord.
fn rom_dir(archive: &str, var: &str) -> Result<PathBuf, String> {
    let home = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?);
    let mut dirs: Vec<PathBuf> = std::env::var(var)
        .map(|p| vec![PathBuf::from(p)])
        .unwrap_or_default();
    dirs.extend([
        home.join("Emulations/Coleco"),
        home.join(".mame/roms"),
        home.join("mame/roms"),
    ]);
    if let Some(user) = home.file_name() {
        dirs.push(Path::new("/media").join(user).join("SHARE/bios/mame"));
    }
    dirs.into_iter()
        .find(|d| d.join(archive).exists())
        .ok_or_else(|| format!("{archive} introuvable (variable {var})"))
}

/// Écran attendu : code de chaque pixel de l'écran actif (256×192).
pub(crate) type Expected = Vec<u8>;

/// Lance une cartouche dans MAME (`driver` : `adam` ou `coleco`) et compare
/// la capture à `screen` ; retourne (succès, lignes du rapport).
fn run_cart(
    dir: &Path,
    roms: &Path,
    driver: &str,
    screen: &Expected,
) -> Result<(bool, Vec<String>), String> {
    let run = dir.join(format!("mame-{driver}"));
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let lua = run.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let rom = std::path::absolute(dir.join("exemple.rom")).map_err(|e| e.to_string())?;
    let status = crate::headless(&mut Command::new("timeout"))
        .args([
            "-k",
            "5",
            "120",
            "mame",
            driver,
            "-noreadconfig",
            "-rompath",
        ])
        .arg(roms)
        .arg("-cfg_directory")
        .arg(run.join("cfg"))
        .arg("-nvram_directory")
        .arg(run.join("nvram"))
        .arg("-snapshot_directory")
        .arg(run.join("snap"))
        .arg("-homepath")
        .arg(run.join("home"))
        .args([
            "-video",
            "none",
            "-sound",
            "none",
            "-skip_gameinfo",
            "-nothrottle",
        ])
        .arg(if driver == "adam" { "-cart1" } else { "-cart" })
        .arg(&rom)
        .arg("-autoboot_script")
        .arg(&lua)
        .args(["-autoboot_delay", "0"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let cap = run.join(format!("snap/{driver}/0000.png"));
    let img = decode_png(
        &std::fs::read(&cap).map_err(|e| format!("capture MAME absente ({e}, {status})"))?,
    )
    .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != CAPTURE {
        return Err(format!(
            "capture MAME de {}×{} au lieu de {}×{}",
            img.size.width, img.size.height, CAPTURE.0, CAPTURE.1
        ));
    }
    let mut mismatches = 0usize;
    let mut first = None;
    for y in 0..CAPTURE.1 {
        for x in 0..CAPTURE.0 {
            let inside =
                (ACTIVE.0..ACTIVE.0 + 256).contains(&x) && (ACTIVE.1..ACTIVE.1 + 192).contains(&y);
            let want = if inside {
                screen[((y - ACTIVE.1) * 256 + x - ACTIVE.0) as usize]
            } else {
                BACKDROP
            };
            let rgb = PALETTE[usize::from(want)].rgb;
            let got = img.get(x, y).map(|c| (c.r, c.g, c.b));
            if got != Some((rgb.r, rgb.g, rgb.b)) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut lines = vec![format!(
        "  MAME {driver} : capture {}×{} ↔ modèle (bordure comprise) : {mismatches} pixel(s) différent(s)",
        CAPTURE.0, CAPTURE.1
    )];
    if let Some(f) = first {
        lines.push(format!(
            "  premier écart (x, y de la capture, code attendu, RGB capturé) : {f:?}"
        ));
    }
    Ok((mismatches == 0, lines))
}

/// Exporte `project` par `coleco-rom` dans `dir` et assemble la cartouche.
fn build_cart(dir: &Path, project: &Project) -> Result<(), String> {
    let report = sprite_hardware::validate::validate_project(project);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    let files =
        run_export(project, "coleco-rom", &ExportScope::Project).map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    let out = Command::new("sjasmplus")
        .args(["--nologo", "exemple.asm"])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }
    Ok(())
}

/// Projet MSX1 converti vers l'ADAM (même VDP : conversion sans perte).
fn to_adam(p: &Project) -> Result<Project, String> {
    let c = convert_project(p, "coleco-adam", &p.mode, ConversionOptions::default())
        .map_err(|e| e.to_string())?;
    Ok(c.project)
}

/// Écran des codes TMS d'un `composed_screen` (codes 1–15 sur 256×192).
fn as_codes(screen: &[u32]) -> Expected {
    screen.iter().map(|&c| c as u8).collect()
}

/// Cas 1 : cinq sprites simples 16×16.
pub(crate) fn simple_project() -> Result<Project, String> {
    let (_, mode) = find_mode("coleco-adam", "hw-sprite").ok_or("profil absent")?;
    let size = Size::new(16, 16);
    let mut p = Project::new(
        "verif-adam",
        "coleco-adam",
        "hw-sprite",
        default_palette(mode),
        size,
        0,
    )
    .map_err(|e| e.to_string())?;
    p.sheets[0].sprites.clear();
    for (k, colour) in [15u32, 8, 3, 7, 11].into_iter().enumerate() {
        let mut s = Sprite::new(format!("s{k}"), size, 0).map_err(|e| e.to_string())?;
        s.id = p.next_sprite_id();
        s.own_colors.insert(1, HwColor(colour));
        for pt in size.rect().points() {
            let on = pt.x == 0 || pt.y == 15 || (pt.x * (k as i32 + 2) + pt.y * 3) % 5 < 2;
            s.animations[0].frames[0].pixels.set(pt, u32::from(on));
        }
        p.sheets[0].sprites.push(s);
    }
    Ok(p)
}

/// Écran attendu des sprites simples : positions de `coleco-rom` (comme
/// `msx1-rom` : 4 par rangée, pas de 24 pixels, à partir de (8, 8)).
fn simple_screen(p: &Project) -> Result<Expected, String> {
    let positions: Vec<(u8, u8)> = (0..p.sprites().count())
        .map(|i| (8 + (i % 4) as u8 * 24, 8 + (i / 4) as u8 * 24))
        .collect();
    Ok(as_codes(
        &composed_screen(p, &positions, u32::from(BACKDROP))?.0,
    ))
}

/// Code (1–15) de chaque pixel du sprite Graphic II de 24×16, `None` =
/// transparent.
pub(crate) fn g2_wide(x: i32, y: i32) -> Option<u32> {
    match x / 8 {
        // Deux couleurs, opaque.
        0 => Some(if (x + y) % 3 == 0 { 6 } else { 15 }),
        // Une couleur trouée.
        1 => ((x * y + x) % 4 != 0).then_some(2),
        // Transparent en haut, puis deux couleurs trouées.
        _ => {
            if y < 4 || (x + 2 * y) % 5 == 0 {
                None
            } else if x % 2 == 0 {
                Some(11)
            } else {
                Some(1)
            }
        }
    }
}

/// Sprite Graphic II de 8×56 : deux couleurs trouées, qui changent toutes les
/// 8 lignes.
pub(crate) fn g2_tall(x: i32, y: i32) -> Option<u32> {
    let pair = [(13, 7), (9, 4), (10, 12), (5, 14), (3, 6), (15, 1), (8, 2)];
    let (a, b) = pair[(y / 8) as usize % pair.len()];
    if (x + y) % 6 == 5 {
        None
    } else if (x * 3 + y) % 4 < 2 {
        Some(a)
    } else {
        Some(b)
    }
}

/// Projet Graphic II de la machine `machine` (`coleco-adam` ou `msx1`)
/// d'un sprite de taille `size` peint par `paint`.
pub(crate) fn g2_project(
    machine: &str,
    size: Size,
    paint: fn(i32, i32) -> Option<u32>,
) -> Result<Project, String> {
    let (_, mode) = find_mode(machine, "sw-graphic2").ok_or("profil absent")?;
    let name = if machine == "coleco-adam" {
        "verif-adam-g2".to_owned()
    } else {
        format!("verif-{machine}-g2")
    };
    let mut p = Project::new(name, machine, "sw-graphic2", default_palette(mode), size, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        // Palette imposée : index = code − 1. Le booléen rendu (pixel
        // modifié ou non) est sans intérêt ici.
        let _ = match paint(pt.x, pt.y) {
            Some(code) => f.paint(pt, Ink::Color(code - 1), Transparency::Mask),
            None => f.paint(pt, Ink::Erase, Transparency::Mask),
        };
    }
    Ok(p)
}

/// Écran Graphic II attendu, pixels opaques de la dernière copie, nombre de
/// ces pixels dont la couleur diffère de la couleur éditée (doit être 0) et
/// positions (colonne, ligne) des copies.
pub(crate) type G2Screen = (Expected, usize, usize, Vec<(u8, u8)>);

/// Écran Graphic II attendu après la cartouche, et nombre de pixels opaques
/// dont la couleur affichée diffère de la couleur éditée (doit être 0).
pub(crate) fn g2_screen(p: &Project) -> Result<G2Screen, String> {
    let (_, mode) = find_mode(&p.machine, "sw-graphic2").ok_or("profil absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let frame = &sprite.animations[0].frames[0];
    let ctx = ColorContext::for_sprite(mode, p, sprite);
    let data = encode_frame(&ctx, frame).map_err(|e| e.to_string())?;
    let size = frame.size();
    let (columns, height) = (size.width / 8, size.height);
    let positions = tms_g2_example_positions(columns, height);
    let mut screen = Screen::filled(TMS_G2_BACKGROUND, TMS_G2_BACKGROUND_COLOUR, BACKDROP);
    for &(c, l) in &positions {
        screen.draw(&data, columns, height, u32::from(c), u32::from(l));
    }
    let mut out = vec![0u8; 256 * 192];
    for y in 0..192 {
        for x in 0..256 {
            out[(y * 256 + x) as usize] = screen.code_at(x, y);
        }
    }
    // Pixels opaques de la dernière copie (non recouverte) : couleur éditée.
    let (mut opaque, mut wrong) = (0, 0);
    if let Some(&(c, l)) = positions.last() {
        for pt in size.rect().points() {
            if frame.is_opaque(pt, Transparency::Mask) {
                opaque += 1;
                let v = frame.pixels.get(pt).unwrap_or(0) as usize;
                let want = ctx.codes.get(v).map_or(0, |h| h.0) as u8;
                let (x, y) = (u32::from(c) * 8 + pt.x as u32, u32::from(l) + pt.y as u32);
                if out[(y * 256 + x) as usize] != want {
                    wrong += 1;
                }
            }
        }
    }
    Ok((out, opaque, wrong, positions))
}

/// Un cas : projet exporté, cartouche lancée dans chaque pilote.
fn case(
    dir: &Path,
    roms: &Path,
    drivers: &[&str],
    project: &Project,
    screen: &Expected,
    details: &mut Vec<String>,
) -> Result<bool, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    build_cart(dir, project)?;
    let mut ok = true;
    for driver in drivers {
        let (good, lines) = run_cart(dir, roms, driver, screen)?;
        ok &= good;
        details.extend(lines);
    }
    Ok(ok)
}

/// Cible `adam` : les cinq cas dans le pilote `adam` (et `coleco` si
/// `coleco.zip` est présent au même endroit).
pub fn run() -> Result<Outcome, String> {
    run_target("adam")
}

/// Cible `colecovision` : les cinq cas dans le seul pilote `coleco` ;
/// échoue si `coleco.zip` est introuvable.
pub fn run_colecovision() -> Result<Outcome, String> {
    run_target("colecovision")
}

/// Exécute les cinq cas pour la cible `name` (`adam` ou `colecovision`).
fn run_target(name: &'static str) -> Result<Outcome, String> {
    for tool in ["mame", "sjasmplus"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let colecovision = name == "colecovision";
    let roms = if colecovision {
        rom_dir("coleco.zip", "COLECO_ROMPATH")?
    } else {
        rom_dir("adam.zip", "ADAM_ROMPATH")?
    };
    let roms = std::path::absolute(roms).map_err(|e| e.to_string())?;
    let dir = work_dir(name)?;
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut drivers = vec![if colecovision { "coleco" } else { "adam" }];
    let mut details = vec![format!(
        "émulateur : MAME {version}, pilote {}, ROM lues en place dans {}",
        drivers[0],
        roms.display()
    )];
    if colecovision {
        details.push(
            "ColecoVision : BIOS coleco.zip (OS7, 313_10031-4005_73108a.u2), cartouches coleco-rom (-cart)".into(),
        );
    } else if roms.join("coleco.zip").exists() {
        drivers.push("coleco");
    } else {
        details.push(
            "coleco.zip absent : ColecoVision (pilote coleco) non émulé ; même OS7 (CRC 3aa93ef3) que os7.u2 de l'ADAM".into(),
        );
    }
    let mut ok = true;

    details.push("— cas 1 : hw-sprite, cinq sprites 16×16 (4 par ligne) —".into());
    let p = simple_project()?;
    let screen = simple_screen(&p)?;
    ok &= case(
        &dir.join("hw-sprite"),
        &roms,
        &drivers,
        &p,
        &screen,
        &mut details,
    )?;

    details.push("— cas 2 : hw-composite, plans superposés (projet MSX1 converti) —".into());
    let p = to_adam(&test_project(16, [2, 1])?)?;
    let planes: Vec<usize> = p
        .sprites()
        .map(|(_, s)| s.layers.as_ref().map_or(1, sprite_core::LayerStack::len))
        .collect();
    let layout = composite_rom_layout(&planes, 16, 4);
    let screen = as_codes(&composed_screen(&p, &layout, u32::from(BACKDROP))?.0);
    details.push(format!("  objets de {planes:?} plans en {layout:?}"));
    ok &= case(
        &dir.join("hw-composite"),
        &roms,
        &drivers,
        &p,
        &screen,
        &mut details,
    )?;

    details.push("— cas 3 : hw-composite, grille × couches (4 sprites par ligne) —".into());
    let p = to_adam(&grid_project()?)?;
    let (_, mode) = find_mode("coleco-adam", "hw-composite").ok_or("profil absent")?;
    let objects: Vec<(u32, Vec<usize>, usize)> = p
        .sprites()
        .map(|(_, s)| {
            (
                s.size.width,
                sprite_hardware::compose::channels_per_row(mode, s),
                sprite_hardware::compose::channels(mode, s),
            )
        })
        .collect();
    let layout = grid_rom_layout(&objects, 4);
    let screen = as_codes(&composed_screen(&p, &layout, u32::from(BACKDROP))?.0);
    let counts: Vec<usize> = objects.iter().map(|o| o.2).collect();
    details.push(format!(
        "  carre 32×32, bande 64×16, zones 32×16 (3 plans) en {layout:?} ; sprites matériels {counts:?}"
    ));
    ok &= case(
        &dir.join("hw-grid"),
        &roms,
        &drivers,
        &p,
        &screen,
        &mut details,
    )?;

    for (n, tag, size, paint) in [
        (
            4,
            "g2-wide",
            Size::new(24, 16),
            g2_wide as fn(i32, i32) -> Option<u32>,
        ),
        (5, "g2-tall", Size::new(8, 56), g2_tall),
    ] {
        details.push(format!(
            "— cas {n} : sw-graphic2, sprite {}×{} masqué sur fond rayé —",
            size.width, size.height
        ));
        let p = g2_project("coleco-adam", size, paint)?;
        let (screen, opaque, wrong, positions) = g2_screen(&p)?;
        details.push(format!(
            "  positions (colonne, ligne) {positions:?} ; fond : motifs ${:02X}/${:02X}, couleur ${:02X} ; pixels opaques de la 2ᵉ copie conformes à l'image éditée : {} sur {opaque}",
            TMS_G2_BACKGROUND[0],
            TMS_G2_BACKGROUND[1],
            TMS_G2_BACKGROUND_COLOUR,
            opaque - wrong
        ));
        ok &= wrong == 0;
        ok &= case(&dir.join(tag), &roms, &drivers, &p, &screen, &mut details)?;
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome { name, ok, details })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        let projects = [
            simple_project().unwrap(),
            to_adam(&test_project(16, [2, 1]).unwrap()).unwrap(),
            to_adam(&grid_project().unwrap()).unwrap(),
            g2_project("coleco-adam", Size::new(24, 16), g2_wide).unwrap(),
            g2_project("coleco-adam", Size::new(8, 56), g2_tall).unwrap(),
        ];
        for p in &projects {
            let r = sprite_hardware::validate::validate_project(p);
            assert!(!r.has_errors(), "{}/{} : {r:?}", p.machine, p.mode);
            assert_eq!(p.machine, "coleco-adam");
        }
    }

    #[test]
    fn graphic2_model_shows_the_edited_colours() {
        for (size, paint) in [
            (Size::new(24, 16), g2_wide as fn(i32, i32) -> Option<u32>),
            (Size::new(8, 56), g2_tall),
        ] {
            let p = g2_project("coleco-adam", size, paint).unwrap();
            let (_, opaque, wrong, positions) = g2_screen(&p).unwrap();
            assert!(opaque > 0);
            assert_eq!(wrong, 0);
            assert_eq!(positions.len(), 2);
        }
        // Le sprite haut franchit la ligne 64 (deuxième tiers).
        let pos = tms_g2_example_positions(1, 56);
        assert!(
            pos.iter()
                .all(|&(_, l)| u32::from(l) < 64 && u32::from(l) + 56 > 64)
        );
    }
}
