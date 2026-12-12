//! Vérification Micronique Hector (ADR-081) : cassettes `.k7` produites par
//! l'export `hector-asm` (assemblées par sjasmplus), chargées par la ROM
//! dans **MAME** sans fenêtre, écran comparé pixel par pixel au modèle.
//!
//! Les ROM (`hec2hrp.zip`, ensemble fusionné de MAME : `hec2hrx`,
//! `hec2mx40`, `hec2mx80`, `hec2mdhrx`, `hec2hrp`…) sont **lues en place**
//! (option `-rompath`) dans le premier répertoire qui contient
//! `hec2hrp.zip` : variable `HECTOR_ROMPATH`, `~/Emulations/Hector`,
//! `~/.mame/roms`, `~/mame/roms`. Aucune copie n'en est faite.
//!
//! Déroulement (script Lua, MAME 0.264) : à 2 s de temps émulé, touche « 2 »
//! (option « CASSETTE » du menu du HRX et du MX) ; à 2,5 s, lecture de la
//! cassette (`cassettes[":cassette"]:play()` : la ROM coupe le moteur au
//! démarrage, ce qui met la cassette de MAME à l'arrêt) ; la ROM charge le
//! programme en `$6000` et l'exécute (bloc `$FD`) ; dès que le processeur
//! tourne sur la boucle finale (`JR $`, octets `$18 $FE`, en `$6000`–`$BFFF`)
//! pendant 10 images, capture (`video:snapshot()`) et sortie. La capture fait
//! 244×228 pixels (MAME `hec2hrp_v.cpp` : `set_visible_area(0, 243, 0,
//! 227)`) ; elle est comparée **exactement** à l'écran attendu, calculé de
//! deux façons qui doivent concorder : modèle de la mémoire vidéo appliquant
//! les octets exportés (`native::hector::Screen`) et peinture directe de
//! l'image éditée aux positions acceptées par la routine. Couleur d'un pixel
//! = couleur (MAME) du registre désigné.
//!
//! Cas :
//!
//! 1. sprite 16×16, palette par défaut, quatre couleurs et trous, quatre
//!    copies aux quatre décalages (`x mod 4` = 0 à 3) sur le fond à quatre
//!    couleurs ;
//! 2. sprite 13×9 (largeur impaire), palette avec la demi-teinte du registre
//!    2 (magenta sombre) ;
//! 3. bords : le sprite du cas 2 aux quatre coins de l'écran affiché, en
//!    `x` = 243 (dernier octet de la ligne en mémoire, en partie hors de la
//!    zone affichée), et à deux positions refusées par la routine (`x + w >
//!    256`, `y + h > 228`) qui ne doivent rien dessiner ;
//! 4. sprite 96×64 (cassette de plusieurs blocs de 256 octets, deux rangées).
//!
//! Pilotes : `hec2hrx` (tous les cas), `hec2mx40`, `hec2mx80` et `hec2mdhrx`
//! (cas 1 et 2). Le 2HR+ (`hec2hrp`) n'est pas lancé : sa ROM charge la
//! cassette mais rend la main au menu sur le bloc `$FD`.

use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Palette, Project, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportScope, HECTOR_PATTERN, hector_example_positions, run_export};
use sprite_formats::native::hector::{BYTES_PER_LINE, LINES, Screen, encode_frame};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::hector::{PALETTE, VISIBLE_WIDTH, registers};
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Script Lua de pilotage (MAME 0.264).
const RUN_LUA: &str = r#"-- sprite-verify : cassette Hector.
S = S or { step = 0, n = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if S.step == 0 and t >= 2.0 then
    manager.machine.natkeyboard:post("2"); S.step = 1
  elseif S.step == 1 and t >= 2.5 then
    manager.machine.cassettes[":cassette"]:play(); S.step = 2
  elseif S.step == 2 then
    local pc = cpu.state["PC"].value
    if pc >= 0x6000 and pc < 0xC000 and mem:read_u8(pc) == 0x18 and mem:read_u8(pc + 1) == 0xFE then
      S.n = S.n + 1
    else
      S.n = 0
    end
    if S.n >= 10 or t > 600 then
      manager.machine.video:snapshot()
      manager.machine:exit()
    end
  end
end)
"#;

/// Répertoire des ROM (lues en place) qui contient `hec2hrp.zip`.
pub(crate) fn rom_dir() -> Result<PathBuf, String> {
    let home = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?);
    let mut dirs: Vec<PathBuf> = std::env::var("HECTOR_ROMPATH")
        .map(|p| vec![PathBuf::from(p)])
        .unwrap_or_default();
    dirs.extend([
        home.join("Emulations/Hector"),
        home.join(".mame/roms"),
        home.join("mame/roms"),
    ]);
    dirs.into_iter()
        .find(|d| d.join("hec2hrp.zip").exists())
        .ok_or_else(|| "hec2hrp.zip introuvable (variable HECTOR_ROMPATH)".into())
}

/// Écran attendu : valeur (0–3) de chaque pixel de la zone affichée.
type Expected = Vec<u8>;

/// Lance `exemple.k7` de `dir` dans MAME (`driver`) et compare la capture à
/// `screen` (registres `codes`) ; retourne (succès, lignes du rapport).
fn run_k7(
    dir: &Path,
    roms: &Path,
    driver: &str,
    codes: &[HwColor],
    screen: &Expected,
) -> Result<(bool, Vec<String>), String> {
    let run = dir.join(format!("mame-{driver}"));
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let lua = run.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let k7 = std::path::absolute(dir.join("exemple.k7")).map_err(|e| e.to_string())?;
    let start = std::time::Instant::now();
    let status = crate::headless(&mut Command::new("timeout"))
        .args([
            "-k",
            "5",
            "600",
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
        .arg("-cass")
        .arg(&k7)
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
    if (img.size.width, img.size.height) != (VISIBLE_WIDTH, LINES) {
        return Err(format!(
            "capture MAME de {}×{} au lieu de {VISIBLE_WIDTH}×{LINES}",
            img.size.width, img.size.height
        ));
    }
    let rgb_of = |v: u8| {
        let code = codes.get(usize::from(v)).copied().unwrap_or(HwColor(0));
        PALETTE
            .iter()
            .find(|p| p.code == code.0)
            .map(|p| (p.rgb.r, p.rgb.g, p.rgb.b))
    };
    let mut mismatches = 0usize;
    let mut first = None;
    for y in 0..LINES {
        for x in 0..VISIBLE_WIDTH {
            let want = screen[(y * VISIBLE_WIDTH + x) as usize];
            let got = img.get(x, y).map(|c| (c.r, c.g, c.b));
            if got.is_none() || got != rgb_of(want) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut lines = vec![format!(
        "  MAME {driver} : capture {VISIBLE_WIDTH}×{LINES} ↔ modèle : {mismatches} pixel(s) différent(s) ({:.0} s)",
        start.elapsed().as_secs_f64()
    )];
    if let Some(f) = first {
        lines.push(format!(
            "  premier écart (x, y, registre attendu, RGB capturé) : {f:?}"
        ));
    }
    Ok((mismatches == 0, lines))
}

/// Projet Hector d'un sprite `size`, palette `codes` (vide : palette par
/// défaut), pixels `paint(x, y)` (`None` = transparent).
fn project(
    size: Size,
    codes: &[u32],
    paint: impl Fn(i32, i32) -> Option<u32>,
) -> Result<Project, String> {
    let (_, mode) = find_mode("hector", "sw-hr").ok_or("profil hector absent")?;
    let mut palette = default_palette(mode);
    if !codes.is_empty() {
        palette = Palette::new(
            palette.name.clone(),
            codes.iter().map(|&c| HwColor(c)).collect(),
        );
    }
    let mut p =
        Project::new("Hector", "hector", "sw-hr", palette, size, 0).map_err(|e| e.to_string())?;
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

/// Écran attendu pour `positions`, calculé deux fois (modèle de la mémoire
/// vidéo et peinture directe) ; erreur si les deux diffèrent.
fn expected(p: &Project, positions: &[(u8, u8)]) -> Result<Expected, String> {
    let (_, mode) = find_mode("hector", "sw-hr").ok_or("profil hector absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let frame = &sprite.animations[0].frames[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    let bytes = encode_frame(&cc, frame).map_err(|e| e.to_string())?;
    let mut screen = Screen::filled(&HECTOR_PATTERN);
    let mut direct: Vec<u8> = (0..LINES * 256)
        .map(|i| screen.value(i % 256, i / 256))
        .collect();
    let size = frame.size();
    for &(x, y) in positions {
        let (x, y) = (u32::from(x), u32::from(y));
        let drawn = screen.draw(&bytes, x, y).map_err(|e| e.to_string())?;
        let accepted = x + size.width <= 4 * BYTES_PER_LINE && y + size.height <= LINES;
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
                direct[((y + pt.y as u32) * 256 + x + pt.x as u32) as usize] = v as u8;
            }
        }
    }
    let mut out = Vec::with_capacity((VISIBLE_WIDTH * LINES) as usize);
    for y in 0..LINES {
        for x in 0..256 {
            if screen.value(x, y) != direct[(y * 256 + x) as usize] {
                return Err(format!(
                    "modèle et peinture directe diffèrent en ({x}, {y})"
                ));
            }
            if x < VISIBLE_WIDTH {
                out.push(screen.value(x, y));
            }
        }
    }
    Ok(out)
}

/// Assemble `exemple.asm` de `dir` (sjasmplus produit `exemple.k7`).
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
    Ok(())
}

/// Exporte `p` par `hector-asm` (fichiers fournis à l'utilisateur) dans
/// `dir` et assemble ; retourne les positions de l'exemple.
fn build_export(dir: &Path, p: &Project) -> Result<Vec<(u8, u8)>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let files = run_export(p, "hector-asm", &ExportScope::Project).map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    assemble(dir)?;
    let s = p.sheets[0].sprites[0].size;
    Ok(hector_example_positions(s.width, s.height))
}

/// Programme d'exemple à des positions choisies (cas des bords).
fn build_custom(dir: &Path, p: &Project, positions: &[(u8, u8)]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (_, mode) = find_mode("hector", "sw-hr").ok_or("profil hector absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    let bytes = encode_frame(&cc, &sprite.animations[0].frames[0]).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("bords.hhr"), bytes).map_err(|e| e.to_string())?;
    let asm = sprite_formats::asm::hector_example_k7(&sprite_formats::asm::HectorExample {
        k7: "exemple.k7",
        data: "bords.hhr",
        registers: registers(&cc.codes),
        pattern: HECTOR_PATTERN,
        positions,
    });
    std::fs::write(dir.join("exemple.asm"), asm).map_err(|e| e.to_string())?;
    assemble(dir)
}

/// Sprite 16×16 : bandes des quatre registres, cadre du registre 3, trous.
pub(crate) fn case1(x: i32, y: i32) -> Option<u32> {
    if (x - 8).abs() + (y - 8).abs() <= 2 || (x + y) % 7 == 3 {
        None
    } else if x == 0 || y == 0 || x == 15 || y == 15 {
        Some(3)
    } else {
        Some(((x + 2 * y) / 3 % 4) as u32)
    }
}

/// Sprite 13×9 : diagonales des quatre registres, coins transparents.
pub(crate) fn case2(x: i32, y: i32) -> Option<u32> {
    if (x == 0 || x == 12) && (y == 0 || y == 8) || (x * 5 + y * 3) % 11 == 0 {
        None
    } else {
        Some(((x + y) % 4) as u32)
    }
}

/// Sprite 96×64 : damier de 8×8 des quatre registres, bord transparent.
fn case4(x: i32, y: i32) -> Option<u32> {
    if x < 2 || y < 2 || x > 93 || y > 61 {
        None
    } else {
        Some(((x / 8 + y / 8) % 4) as u32)
    }
}

/// Un cas : identifiant, titre, projet, positions imposées, pilotes.
type Case<'a> = (
    &'static str,
    String,
    Project,
    Option<Vec<(u8, u8)>>,
    &'a [&'a str],
);

/// Cible `hector`.
pub fn run() -> Result<Outcome, String> {
    for tool in ["mame", "sjasmplus"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("hector")?;
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![
        format!(
            "émulateur : MAME {version}, ROM lues en place dans {} ; menu « 2 CASSETTE », lecture de la cassette",
            roms.display()
        ),
        "2HR+ (hec2hrp) non lancé : sa ROM charge la cassette mais ne l'exécute pas".into(),
    ];
    let all = ["hec2hrx", "hec2mx40", "hec2mx80", "hec2mdhrx"];
    let mut ok = true;
    let p2 = project(Size::new(13, 9), &[4, 0, 13, 6], case2)?;
    let edges = edge_positions(13, 9);
    let cases: Vec<Case<'_>> = vec![
        (
            "couleurs",
            "cas 1 : 16×16, palette par défaut (noir, rouge, blanc, jaune), quatre décalages"
                .into(),
            project(Size::new(16, 16), &[], case1)?,
            None,
            &all,
        ),
        (
            "demi-teinte",
            "cas 2 : 13×9, palette bleu, noir, magenta demi-teinte, cyan".into(),
            p2.clone(),
            None,
            &all,
        ),
        (
            "bords",
            format!("cas 3 : 13×9 aux bords {edges:?} (les deux dernières refusées)"),
            p2,
            Some(edges.clone()),
            &all[..1],
        ),
        (
            "grand",
            "cas 4 : 96×64, cassette de plusieurs blocs".into(),
            project(Size::new(96, 64), &[0, 2, 11, 7], case4)?,
            None,
            &all[..1],
        ),
    ];
    for (tag, title, p, custom, drivers) in cases {
        details.push(format!("— {title} —"));
        let d = dir.join(tag);
        let positions = match custom {
            Some(pos) => {
                build_custom(&d, &p, &pos)?;
                pos
            }
            None => build_export(&d, &p)?,
        };
        let screen = expected(&p, &positions)?;
        let codes = p.palettes[0].entries.clone();
        let (r1000, r1800) = registers(&codes);
        details.push(format!(
            "  positions {positions:?} ; $1000 = ${r1000:02X}, $1800 = ${r1800:02X} ; fond ${:02X}/${:02X}",
            HECTOR_PATTERN[0], HECTOR_PATTERN[1]
        ));
        for driver in drivers {
            let (good, lines) = run_k7(&d, &roms, driver, &codes, &screen)?;
            ok &= good;
            details.extend(lines);
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "hector",
        ok,
        details,
    })
}

/// Positions du cas des bords pour un sprite `w`×`h` : quatre coins de la
/// zone affichée, `x + w = 256` (dernier octet de la ligne en mémoire), puis
/// deux positions refusées (`x + w > 256`, `y + h > 228`).
fn edge_positions(w: u32, h: u32) -> Vec<(u8, u8)> {
    let (r, b) = (VISIBLE_WIDTH - w, LINES - h);
    [
        (0, 0),
        (r, 0),
        (0, b),
        (r, b),
        (256 - w, 100),
        (250, 40),
        (100, b + 1),
    ]
    .iter()
    .map(|&(x, y)| (x as u8, y as u8))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant_and_models_agree() {
        let p1 = project(Size::new(16, 16), &[], case1).unwrap();
        let p2 = project(Size::new(13, 9), &[4, 0, 13, 6], case2).unwrap();
        let p4 = project(Size::new(96, 64), &[0, 2, 11, 7], case4).unwrap();
        for p in [&p1, &p2, &p4] {
            let s = p.sheets[0].sprites[0].size;
            let pos = hector_example_positions(s.width, s.height);
            let screen = expected(p, &pos).unwrap();
            assert_eq!(screen.len(), (VISIBLE_WIDTH * LINES) as usize);
        }
        // Positions refusées : rien de dessiné, écran = fond.
        let bg = expected(&p2, &[]).unwrap();
        let edges = edge_positions(13, 9);
        assert_eq!(edges[4..], [(243, 100), (250, 40), (100, 220)]);
        assert_eq!(expected(&p2, &edges[5..]).unwrap(), bg);
        assert_ne!(expected(&p2, &edges[4..5]).unwrap(), bg);
        assert!(expected(&p2, &edges).is_ok());
        // Les quatre valeurs sont présentes dans chaque sprite.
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
            assert_eq!(vals, vec![0, 1, 2, 3]);
        }
    }
}
