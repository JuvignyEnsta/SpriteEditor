//! Vérification Camputers Lynx 48K, 96K et 128K (ADR-084) : cassettes `.tap`
//! produites par l'export `lynx-asm` (assemblées par sjasmplus), chargées
//! par `MLOAD` dans **MAME** sans fenêtre, écran entier comparé pixel par
//! pixel au modèle.
//!
//! Les ROM (`lynx48k.zip`, `lynx96k.zip`, `lynx128k.zip`) sont **lues en
//! place** (option `-rompath`) dans le premier répertoire qui contient
//! `lynx48k.zip` : variable `LYNX_ROMPATH`,
//! `~/Emulations/Retrobios/retrobios/bios/Camputers/Lynx`,
//! `~/Emulations/Lynx`, `~/.mame/roms`, `~/mame/roms`. Aucune copie n'en
//! est faite.
//!
//! Déroulement (script Lua, MAME 0.264) : à 6 s de temps émulé (BASIC
//! prêt), frappe de `MLOAD "EXEMPLE"` puis Entrée (`natkeyboard`, activé
//! par `in_use`) ; la ROM met le moteur de la cassette en marche, charge le
//! programme en `$7000` et l'exécute ; dès que le processeur tourne sur la
//! boucle finale (`JR $`, octets `$18 $FE`, en `$6000`–`$DFFF`) pendant 10
//! images, capture (`video:snapshot()`) et sortie. La capture fait 256×252
//! (48K, 96K) ou 512×252 pixels (128K) : tout l'écran du 6845 (registres
//! relevés en émulation, voir `[lynx]` dans `docs/hardware/verification.md`).
//! Elle est comparée **exactement** à l'écran attendu, calculé de deux
//! façons qui doivent concorder : modèle de la mémoire vidéo appliquant les
//! octets exportés (`native::lynx::Screen`, qui reproduit la routine) et
//! peinture directe de l'image éditée aux positions acceptées. Couleur d'un
//! pixel = couleur MAME (`RGB_3BIT`) du numéro de couleur.
//!
//! Cas (chacun dans les modes `sw-48k` et `sw-128k`) :
//!
//! 1. sprite 16×16 aux 8 couleurs avec trous, quatre copies aux décalages
//!    `x mod 8` = 0, 3, 5 et 7 sur le fond aux 8 couleurs ;
//! 2. sprite 13×9 (largeur impaire, deux octets par ligne) ;
//! 3. bords : le sprite du cas 2 aux quatre coins, en `x + w` = largeur avec
//!    décalage non nul, et à deux positions refusées (`x + w` > largeur, `y
//!    + h > 252`) qui ne doivent rien dessiner ;
//! 4. sprite 96×64 (deux rangées sur le 48K).
//!
//! Pilotes : `lynx48k` (jeu de ROM 1, par défaut ; tous les cas) et
//! `lynx96k` (cas 1 et 2) pour `sw-48k` ; `lynx128k` (tous les cas) pour
//! `sw-128k`. Le jeu de ROM 2 du 48K (`-bios 2`, `lynx4811`/`lynx4812`)
//! n'est pas lancé : sous MAME 0.264, son BASIC affiche en boucle `NOT YET
//! IMPLEMENTED` dès la mise sous tension, sans aucune frappe (sonde
//! `LYNX_BIOS=2`, capture à 5 s) ; sa routine `$08B6` et son code `MLOAD`
//! (`$3F6A`) sont identiques octet pour octet à ceux du jeu 1.
//!
//! Mode sonde (mise au point) : `LYNX_PROBE` = script Lua lancé tel quel,
//! `LYNX_DRIVER` (défaut `lynx48k`), `LYNX_BIOS` (`2` : jeu de ROM 2 du
//! 48K), `LYNX_CASS` = cassette.

use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::{LynxExample, LynxModel, lynx_example_tap};
use sprite_formats::export::{
    ExportScope, LYNX_PATTERN, LYNX_TAPE_NAME, lynx_example_positions, run_export,
};
use sprite_formats::native::lynx::{LINES, Screen, encode_frame};
use sprite_formats::native::lynx_tap;
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::lynx::PALETTE;
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Script Lua de pilotage (MAME 0.264).
const RUN_LUA: &str = r#"-- sprite-verify : cassette Lynx.
S = S or { step = 0, n = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if S.step == 0 and t >= 6.0 then
    manager.machine.natkeyboard.in_use = true
    manager.machine.natkeyboard:post('MLOAD "@NAME@"\r'); S.step = 1
  elseif S.step == 1 then
    local pc = cpu.state["PC"].value
    if pc >= 0x6000 and pc < 0xE000 and mem:read_u8(pc) == 0x18 and mem:read_u8(pc + 1) == 0xFE then
      S.n = S.n + 1
    else
      S.n = 0
    end
    if S.n >= 10 or t > 300 then
      print(string.format("fin : t = %.1f s, PC = %04X, boucle finale = %s", t, pc, tostring(S.n >= 10)))
      manager.machine.video:snapshot()
      manager.machine:exit()
    end
  end
end)
"#;

/// Répertoire des ROM (lues en place) qui contient `lynx48k.zip`.
pub(crate) fn rom_dir() -> Result<PathBuf, String> {
    let home = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?);
    let mut dirs: Vec<PathBuf> = std::env::var("LYNX_ROMPATH")
        .map(|p| vec![PathBuf::from(p)])
        .unwrap_or_default();
    dirs.extend([
        home.join("Emulations/Retrobios/retrobios/bios/Camputers/Lynx"),
        home.join("Emulations/Lynx"),
        home.join(".mame/roms"),
        home.join("mame/roms"),
    ]);
    dirs.into_iter()
        .find(|d| d.join("lynx48k.zip").exists())
        .ok_or_else(|| "lynx48k.zip introuvable (variable LYNX_ROMPATH)".into())
}

/// Pilote MAME et jeu de ROM éventuel (`-bios`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Driver {
    pub(crate) name: &'static str,
    pub(crate) bios: Option<&'static str>,
}

impl Driver {
    pub(crate) const fn new(name: &'static str, bios: Option<&'static str>) -> Self {
        Self { name, bios }
    }

    pub(crate) fn label(self) -> String {
        match self.bios {
            Some(b) => format!("{} -bios {b}", self.name),
            None => self.name.to_owned(),
        }
    }
}

/// Lance MAME (`driver`) sans fenêtre avec le script `lua`, la cassette
/// `cass` éventuelle ; sortie standard dans `run/sortie.txt`, erreurs dans
/// `run/erreurs.txt`.
pub(crate) fn launch(
    run: &Path,
    roms: &Path,
    driver: Driver,
    lua: &str,
    cass: Option<&Path>,
) -> Result<std::process::ExitStatus, String> {
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let script = run.join("run.lua");
    std::fs::write(&script, lua).map_err(|e| e.to_string())?;
    let out = std::fs::File::create(run.join("sortie.txt")).map_err(|e| e.to_string())?;
    let err = std::fs::File::create(run.join("erreurs.txt")).map_err(|e| e.to_string())?;
    let mut cmd = Command::new("timeout");
    crate::headless(&mut cmd)
        .args([
            "-k",
            "5",
            "600",
            "mame",
            driver.name,
            "-noreadconfig",
            "-rompath",
        ])
        .arg(roms);
    if let Some(b) = driver.bios {
        cmd.args(["-bios", b]);
    }
    cmd.arg("-cfg_directory")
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
        ]);
    if let Some(c) = cass {
        cmd.arg("-cass")
            .arg(std::path::absolute(c).map_err(|e| e.to_string())?);
    }
    cmd.arg("-autoboot_script")
        .arg(&script)
        .args(["-autoboot_delay", "0"])
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .status()
        .map_err(|e| e.to_string())
}

/// Couleur MAME (`RGB_3BIT`) d'un numéro de couleur du Lynx.
pub(crate) fn rgb_of(v: u8) -> Option<(u8, u8, u8)> {
    PALETTE
        .iter()
        .find(|p| p.code == u32::from(v))
        .map(|p| (p.rgb.r, p.rgb.g, p.rgb.b))
}

/// Lance `exemple.tap` de `dir` dans MAME et compare la capture à `screen`
/// (`width` pixels par ligne) ; retourne (succès, lignes du rapport).
fn run_tap(
    dir: &Path,
    roms: &Path,
    driver: Driver,
    width: u32,
    screen: &[u8],
) -> Result<(bool, Vec<String>), String> {
    let run = dir.join(format!(
        "mame-{}{}",
        driver.name,
        driver.bios.map(|b| format!("-bios{b}")).unwrap_or_default()
    ));
    let _ = std::fs::remove_dir_all(&run); // capture précédente : à refaire
    let lua = RUN_LUA.replace("@NAME@", LYNX_TAPE_NAME);
    let tap = dir.join("exemple.tap");
    let start = std::time::Instant::now();
    let status = launch(&run, roms, driver, &lua, Some(&tap))?;
    let fin = std::fs::read_to_string(run.join("sortie.txt"))
        .unwrap_or_default()
        .lines()
        .find(|l| l.starts_with("fin"))
        .unwrap_or("fin : absente")
        .to_owned();
    let cap = run.join(format!("snap/{}/0000.png", driver.name));
    let img = decode_png(
        &std::fs::read(&cap).map_err(|e| format!("capture MAME absente ({e}, {status})"))?,
    )
    .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (width, LINES) {
        return Err(format!(
            "capture MAME de {}×{} au lieu de {width}×{LINES}",
            img.size.width, img.size.height
        ));
    }
    let mut mismatches = 0usize;
    let mut first = None;
    for y in 0..LINES {
        for x in 0..width {
            let want = screen[(y * width + x) as usize];
            let got = img.get(x, y).map(|c| (c.r, c.g, c.b));
            if got.is_none() || got != rgb_of(want) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut lines = vec![format!(
        "  MAME {} : capture {width}×{LINES} ↔ modèle : {mismatches} pixel(s) différent(s) ({fin} ; {:.0} s)",
        driver.label(),
        start.elapsed().as_secs_f64()
    )];
    if let Some(f) = first {
        lines.push(format!(
            "  premier écart (x, y, couleur attendue, RGB capturé) : {f:?}"
        ));
    }
    Ok((mismatches == 0, lines))
}

/// Projet Lynx (`mode_id`) d'un sprite `size`, pixels `paint(x, y)` (numéro
/// de couleur, `None` = transparent).
pub(crate) fn project(
    mode_id: &str,
    size: Size,
    paint: impl Fn(i32, i32) -> Option<u32>,
) -> Result<Project, String> {
    let (_, mode) = find_mode("lynx", mode_id).ok_or("profil lynx absent")?;
    let mut p = Project::new("Lynx", "lynx", mode_id, default_palette(mode), size, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let ink = paint(pt.x, pt.y).map_or(Ink::Erase, Ink::Color);
        f.paint(pt, ink, Transparency::Mask);
    }
    let report = sprite_hardware::validate::validate_project(&p);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    Ok(p)
}

/// Modèle de Lynx du projet.
fn model_of(p: &Project) -> Result<LynxModel, String> {
    LynxModel::of_mode(&p.mode).ok_or_else(|| format!("mode {} : pas un mode du Lynx", p.mode))
}

/// Écran attendu pour `positions` (couleur 0–7 de chaque pixel, ligne par
/// ligne), calculé deux fois (modèle de la mémoire vidéo et peinture
/// directe) ; erreur si les deux diffèrent.
fn expected(p: &Project, positions: &[(u16, u8)]) -> Result<Vec<u8>, String> {
    let model = model_of(p)?;
    let (_, mode) = find_mode("lynx", &p.mode).ok_or("profil lynx absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let frame = &sprite.animations[0].frames[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    let bytes = encode_frame(&cc, frame).map_err(|e| e.to_string())?;
    let width = model.width();
    let mut screen = Screen::filled(model.bytes_per_line(), &LYNX_PATTERN);
    let mut direct: Vec<u8> = (0..LINES * width)
        .map(|i| screen.value(i % width, i / width))
        .collect();
    let size = frame.size();
    for &(x, y) in positions {
        let (x, y) = (u32::from(x), u32::from(y));
        let drawn = screen.draw(&bytes, x, y).map_err(|e| e.to_string())?;
        let accepted = x + size.width <= width && y + size.height <= LINES;
        if drawn != accepted {
            return Err(format!(
                "position ({x}, {y}) : modèle et règle de la routine diffèrent"
            ));
        }
        if !accepted {
            continue;
        }
        for pt in size.rect().points() {
            if frame.is_opaque(pt, Transparency::Mask) {
                let v = frame.pixels.get(pt).ok_or("pixel hors du sprite")?;
                let code = cc.codes.get(v as usize).ok_or("index hors palette")?.0;
                direct[((y + pt.y as u32) * width + x + pt.x as u32) as usize] = code as u8;
            }
        }
    }
    let mut out = Vec::with_capacity((width * LINES) as usize);
    for y in 0..LINES {
        for x in 0..width {
            let v = screen.value(x, y);
            if v != direct[(y * width + x) as usize] {
                return Err(format!(
                    "modèle et peinture directe diffèrent en ({x}, {y})"
                ));
            }
            out.push(v);
        }
    }
    Ok(out)
}

/// Assemble `exemple.asm` de `dir` (sjasmplus produit `exemple.tap`) et
/// relit la cassette (format `MLOAD`).
fn assemble(dir: &Path) -> Result<(), String> {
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
    let tap = std::fs::read(dir.join("exemple.tap")).map_err(|e| e.to_string())?;
    lynx_tap::read(&tap).map_err(|e| e.to_string())?;
    Ok(())
}

/// Exporte `p` par `lynx-asm` (fichiers fournis à l'utilisateur) dans `dir`
/// et assemble ; retourne les positions de l'exemple.
fn build_export(dir: &Path, p: &Project) -> Result<Vec<(u16, u8)>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let files = run_export(p, "lynx-asm", &ExportScope::Project).map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    assemble(dir)?;
    let s = p.sheets[0].sprites[0].size;
    Ok(lynx_example_positions(
        model_of(p)?.width(),
        s.width,
        s.height,
    ))
}

/// Programme d'exemple à des positions choisies (cas des bords).
fn build_custom(dir: &Path, p: &Project, positions: &[(u16, u8)]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (_, mode) = find_mode("lynx", &p.mode).ok_or("profil lynx absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    let bytes = encode_frame(&cc, &sprite.animations[0].frames[0]).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("bords.lyp"), bytes).map_err(|e| e.to_string())?;
    let asm = lynx_example_tap(&LynxExample {
        model: model_of(p)?,
        tap: "exemple.tap",
        name: LYNX_TAPE_NAME,
        data: "bords.lyp",
        pattern: LYNX_PATTERN,
        positions,
    });
    std::fs::write(dir.join("exemple.asm"), asm).map_err(|e| e.to_string())?;
    assemble(dir)
}

/// Sprite 16×16 : bandes des 8 couleurs, cadre blanc, trous.
pub(crate) fn case1(x: i32, y: i32) -> Option<u32> {
    if (x - 8).abs() + (y - 8).abs() <= 2 || (x + y) % 7 == 3 {
        None
    } else if x == 0 || y == 0 || x == 15 || y == 15 {
        Some(7)
    } else {
        Some(((x + 2 * y) / 2 % 8) as u32)
    }
}

/// Sprite 13×9 : diagonales des 8 couleurs, coins transparents.
pub(crate) fn case2(x: i32, y: i32) -> Option<u32> {
    if (x == 0 || x == 12) && (y == 0 || y == 8) || (x * 5 + y * 3) % 11 == 0 {
        None
    } else {
        Some(((x + y) % 8) as u32)
    }
}

/// Sprite 96×64 : damier de 8×8 des 8 couleurs, bord transparent.
fn case4(x: i32, y: i32) -> Option<u32> {
    if x < 2 || y < 2 || x > 93 || y > 61 {
        None
    } else {
        Some(((x / 8 + 3 * (y / 8)) % 8) as u32)
    }
}

/// Positions du cas des bords pour un sprite `w`×`h` sur un écran de
/// `width` pixels : quatre coins, `x + w = width` à une autre hauteur, puis
/// deux positions refusées (`x + w > width`, `y + h > 252`).
fn edge_positions(width: u32, w: u32, h: u32) -> Vec<(u16, u8)> {
    let (r, b) = (width - w, LINES - h);
    [
        (0, 0),
        (r, 0),
        (0, b),
        (r, b),
        (r - 8, 120),
        (r + 1, 40),
        (100, b + 1),
    ]
    .iter()
    .map(|&(x, y)| (x as u16, y as u8))
    .collect()
}

/// Un cas : identifiant, titre, projet, positions imposées, pilotes.
type Case = (String, String, Project, Option<Vec<(u16, u8)>>, Vec<Driver>);

/// Cas d'un mode (`sw-48k` ou `sw-128k`) avec ses pilotes : `all` pour les
/// cas 1 et 2, `all[0]` pour les cas 3 et 4.
fn cases(mode_id: &str, all: &[Driver]) -> Result<Vec<Case>, String> {
    let width = LynxModel::of_mode(mode_id)
        .ok_or("mode du Lynx inconnu")?
        .width();
    let p2 = project(mode_id, Size::new(13, 9), case2)?;
    let edges = edge_positions(width, 13, 9);
    Ok(vec![
        (
            format!("{mode_id}-couleurs"),
            format!("{mode_id}, cas 1 : 16×16, 8 couleurs et trous, décalages 0, 3, 5, 7"),
            project(mode_id, Size::new(16, 16), case1)?,
            None,
            all.to_vec(),
        ),
        (
            format!("{mode_id}-impair"),
            format!("{mode_id}, cas 2 : 13×9 (deux octets par ligne)"),
            p2.clone(),
            None,
            all.to_vec(),
        ),
        (
            format!("{mode_id}-bords"),
            format!("{mode_id}, cas 3 : 13×9 aux bords {edges:?} (les deux dernières refusées)"),
            p2,
            Some(edges),
            all[..1].to_vec(),
        ),
        (
            format!("{mode_id}-grand"),
            format!("{mode_id}, cas 4 : 96×64"),
            project(mode_id, Size::new(96, 64), case4)?,
            None,
            all[..1].to_vec(),
        ),
    ])
}

/// Mode sonde : script Lua `LYNX_PROBE` lancé tel quel.
fn probe(roms: &Path, dir: &Path, lua_path: &str) -> Result<Outcome, String> {
    let lua = std::fs::read_to_string(lua_path).map_err(|e| e.to_string())?;
    let name: &'static str = match std::env::var("LYNX_DRIVER").as_deref() {
        Ok("lynx96k") => "lynx96k",
        Ok("lynx128k") => "lynx128k",
        _ => "lynx48k",
    };
    let bios = std::env::var("LYNX_BIOS")
        .is_ok_and(|b| b == "2")
        .then_some("2");
    let cass = std::env::var("LYNX_CASS").ok().map(PathBuf::from);
    let out = dir.join("sonde");
    let status = launch(&out, roms, Driver::new(name, bios), &lua, cass.as_deref())?;
    Ok(Outcome {
        name: "lynx",
        ok: true,
        details: vec![format!("sonde : {} ({status})", out.display())],
    })
}

/// Cible `lynx`.
pub fn run() -> Result<Outcome, String> {
    for tool in ["mame", "sjasmplus"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("lynx")?;
    if let Ok(lua) = std::env::var("LYNX_PROBE") {
        return probe(&roms, &dir, &lua);
    }
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, ROM lues en place dans {} ; MLOAD \"{LYNX_TAPE_NAME}\", cassette .tap",
        roms.display()
    )];
    let d48 = [Driver::new("lynx48k", None), Driver::new("lynx96k", None)];
    let d128 = [Driver::new("lynx128k", None)];
    let mut all = cases("sw-48k", &d48)?;
    all.extend(cases("sw-128k", &d128)?);
    let mut ok = true;
    for (tag, title, p, custom, drivers) in all {
        details.push(format!("— {title} —"));
        let d = dir.join(&tag);
        let positions = match custom {
            Some(pos) => {
                build_custom(&d, &p, &pos)?;
                pos
            }
            None => build_export(&d, &p)?,
        };
        let screen = expected(&p, &positions)?;
        let width = model_of(&p)?.width();
        details.push(format!("  positions {positions:?}"));
        for driver in drivers {
            let (good, lines) = run_tap(&d, &roms, driver, width, &screen)?;
            ok &= good;
            details.extend(lines);
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "lynx",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant_and_models_agree() {
        for (mode_id, width) in [("sw-48k", 256u32), ("sw-128k", 512)] {
            let p1 = project(mode_id, Size::new(16, 16), case1).unwrap();
            let p2 = project(mode_id, Size::new(13, 9), case2).unwrap();
            let p4 = project(mode_id, Size::new(96, 64), case4).unwrap();
            for p in [&p1, &p2, &p4] {
                let s = p.sheets[0].sprites[0].size;
                let pos = lynx_example_positions(width, s.width, s.height);
                let screen = expected(p, &pos).unwrap();
                assert_eq!(screen.len(), (width * LINES) as usize);
            }
            // Positions refusées : rien de dessiné, écran = fond.
            let bg = expected(&p2, &[]).unwrap();
            let edges = edge_positions(width, 13, 9);
            assert_eq!(edges[5..], [(width as u16 - 12, 40), (100, 244)]);
            assert_eq!(expected(&p2, &edges[5..]).unwrap(), bg);
            assert_ne!(expected(&p2, &edges[4..5]).unwrap(), bg);
            assert!(expected(&p2, &edges).is_ok());
            // Décalage non nul au bord droit : x + w = largeur, x mod 8 = 3.
            assert_eq!(edges[1].0 % 8, 3);
            // Les 8 couleurs sont présentes dans chaque sprite.
            for p in [&p1, &p2, &p4] {
                let f = &p.sheets[0].sprites[0].animations[0].frames[0];
                let mut vals: Vec<u32> = f
                    .size()
                    .rect()
                    .points()
                    .filter(|&q| f.is_opaque(q, Transparency::Mask))
                    .filter_map(|q| f.pixels.get(q))
                    .collect();
                vals.sort_unstable();
                vals.dedup();
                assert_eq!(vals, (0..8).collect::<Vec<_>>());
            }
        }
    }
}
