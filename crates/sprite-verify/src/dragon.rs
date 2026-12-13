//! Vérification Dragon 32 et Dragon 64 (ADR-088) : cassettes `.cas`
//! produites par l'export `dragon-asm`, chargées par `CLOADM` dans
//! **MAME** 0.264 sans fenêtre (pilotes `dragon32` et `dragon64`), capture
//! comparée pixel par pixel à l'écran attendu.
//!
//! **ROM** : jeux complets de MAME `dragon32.zip` (`d32.rom`, CRC
//! `e3879310`, et `ddos10.rom` de la cartouche DragonDOS branchée par
//! défaut) et `dragon64.zip` (`d64_1.rom` `60a4634c`, `d64_2.rom`
//! `17893a42`, `ddos10.rom`), **lus en place** par `-rompath` dans
//! `DRAGON_ROMPATH` ou `~/Emulations/Retrobios/retrobios/bios/Dragon/Dragon`.
//! Aucune copie ni extraction.
//!
//! **Assemblage** : `exemple.s` est assemblé par `vasm6809_oldstyle -Fbin`
//! et le binaire doit être **identique** aux octets de `exemple.cas`
//! (relus par `native::dragon::read_cas`, sommes de contrôle vérifiées).
//!
//! **Déroulement** (script Lua, MAME 0.264) : l'option `Artifacting` du VDG
//! est mise à `Off` (valeur 0 ; sinon MAME simule le mélange de chrominance d'un
//! décodeur PAL entre lignes paires et impaires dans les modes à
//! 4 couleurs, effet du téléviseur que l'éditeur ne modélise pas) ; à 4 s
//! de temps émulé, frappe de `CLOADM"EXEMPLE":EXEC` (précédée, en
//! `memoire=64`, de `EXEC 48000` et de 6 s d'attente : BASIC du mode 64K
//! du Dragon 64) ; dès que le processeur tourne 10 images sur la boucle
//! finale (`BRA *`, `$20 $FE`, au-delà de `$2600`), la mémoire chargée est
//! relue (comparée au binaire), puis capture et sortie.
//!
//! **Comparaison** : capture de 372×293 ; les 192 lignes actives (lignes 50
//! à 241 de la capture, 25 lignes de remplissage PAL et 25 de bordure au
//! dessus) sont comparées sur toute la largeur : bordure gauche et droite
//! de 58 pixels de la couleur de `CSS` (vert ou chamois), puis l'écran
//! (256 points par ligne ; un pixel des modes de 128 pixels en couvre 2,
//! une ligne des modes de 96 lignes en couvre 2). Écran attendu calculé de
//! deux façons qui doivent concorder : modèle de la mémoire
//! (`native::dragon::Screen`, qui reproduit la routine) et peinture
//! directe de l'image éditée aux positions acceptées. Couleur d'un pixel =
//! couleur de MAME du code de la palette imposée.
//!
//! Mode sonde (mise au point) : `DRAGON_PROBE` = script Lua lancé tel quel,
//! `DRAGON_DRIVER` (défaut `dragon32`), `DRAGON_CASS` = cassette.

use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::{DragonExample, dragon_example_binary, dragon_example_source};
use sprite_formats::export::{
    DRAGON_TAPE_NAME, ExportOptions, ExportScope, dragon_example_positions, dragon_pattern,
    run_export_with,
};
use sprite_formats::native::dragon::{Memory, Screen, cas_file, encode_frame, read_cas};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::dragon::{Graphics, PALETTE, border, graphics_of};
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Largeur de la capture de MAME.
const CAPTURE_W: u32 = 372;
/// Hauteur de la capture de MAME.
const CAPTURE_H: u32 = 293;
/// Première colonne de l'écran actif (bordure gauche de 29 horloges).
const ACTIVE_X: u32 = 58;
/// Première ligne de l'écran actif (25 lignes de remplissage PAL + 25 de
/// bordure).
const ACTIVE_Y: u32 = 50;

/// Script Lua de pilotage (MAME 0.264). `@K64@` : `true` pour passer en
/// mode 64K avant le chargement ; `@DUMP@` : fichier où écrire la mémoire
/// chargée (`@LEN@` octets depuis `$2600`).
const RUN_LUA: &str = r#"-- sprite-verify : cassette Dragon.
S = S or { step = 0, n = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local function artifacting_off()
  local port = manager.machine.ioport.ports[":vdg:artifacting"]
  for _, f in pairs(port.fields) do f.user_value = @ART@ end
end
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if S.step == 0 and t >= 4.0 then
    artifacting_off()
    for _, f in pairs(manager.machine.ioport.ports[":vdg:artifacting"].fields) do print("Artifacting = " .. f.user_value) end
    manager.machine.natkeyboard.in_use = true
    if @K64@ then
      manager.machine.natkeyboard:post('EXEC 48000\r'); S.step = 1; S.t = t
    else
      S.step = 2; S.t = t - 6
    end
  elseif S.step == 1 and t >= S.t + 6 then
    print(string.format("mode 64K : MEMSIZ = %04X", mem:read_u8(0x27) * 256 + mem:read_u8(0x28)))
    S.step = 2
  elseif S.step == 2 and t >= S.t + 6 then
    manager.machine.natkeyboard:post('CLOADM"@NAME@":EXEC\r'); S.step = 3
  elseif S.step == 3 then
    local pc = cpu.state["PC"].value
    -- Le 6809 de MAME peut être arrêté au milieu d'une instruction : PC
    -- vaut l'adresse du BRA, de son déplacement ou celle qui suit.
    local loop = false
    for at = pc - 2, pc do
      if at >= 0x2600 and mem:read_u8(at) == 0x20 and mem:read_u8(at + 1) == 0xFE then loop = true end
    end
    if loop then
      S.n = S.n + 1
    else
      S.n = 0
    end
    if S.n >= 10 or t > 400 then
      local f = io.open("@DUMP@", "wb")
      for a = 0x2600, 0x2600 + @LEN@ - 1 do f:write(string.char(mem:read_u8(a))) end
      f:close()
      print(string.format("fin : t = %.1f s, PC = %04X, boucle finale = %s", t, pc, tostring(S.n >= 10)))
      manager.machine.video:snapshot()
      manager.machine:exit()
    end
  end
end)
"#;

/// Répertoire des ROM (lues en place) : variable `DRAGON_ROMPATH`, sinon
/// `~/Emulations/Retrobios/retrobios/bios/Dragon/Dragon` ; il doit contenir
/// `dragon32.zip` et `dragon64.zip`.
pub(crate) fn rom_dir() -> Result<PathBuf, String> {
    let dir = match std::env::var("DRAGON_ROMPATH") {
        Ok(p) => PathBuf::from(p),
        Err(_) => PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?)
            .join("Emulations/Retrobios/retrobios/bios/Dragon/Dragon"),
    };
    for zip in ["dragon32.zip", "dragon64.zip"] {
        if !dir.join(zip).exists() {
            return Err(format!(
                "{zip} introuvable dans {} (variable DRAGON_ROMPATH)",
                dir.display()
            ));
        }
    }
    Ok(dir)
}

/// Lance MAME (`driver`) sans fenêtre avec le script `lua`, la cassette
/// `cass` éventuelle et les arguments `extra` (par exemple `-ext ""` :
/// port d'extension vide, sans DragonDOS) ; sortie standard dans
/// `run/sortie.txt`, erreurs dans `run/erreurs.txt`.
pub(crate) fn launch(
    run: &Path,
    roms: &Path,
    driver: &str,
    lua: &str,
    cass: Option<&Path>,
    extra: &[&str],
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
        .args(extra);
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

/// Couleur MAME d'un code de la palette du Dragon.
fn rgb_of(code: u32) -> Option<(u8, u8, u8)> {
    PALETTE
        .iter()
        .find(|p| p.code == code)
        .map(|p| (p.rgb.r, p.rgb.g, p.rgb.b))
}

/// Projet Dragon (`mode_id`) d'un sprite `size`, pixels `paint(x, y)`
/// (valeur de pixel, `None` = transparent) ; erreur s'il n'est pas
/// conforme.
pub(crate) fn project(
    mode_id: &str,
    size: Size,
    paint: impl Fn(i32, i32) -> Option<u32>,
) -> Result<Project, String> {
    let (_, mode) = find_mode("dragon", mode_id).ok_or("profil dragon absent")?;
    let mut p = Project::new("Dragon", "dragon", mode_id, default_palette(mode), size, 0)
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

fn graphics(p: &Project) -> Result<Graphics, String> {
    graphics_of(&p.mode).ok_or_else(|| format!("mode {} : pas un mode du Dragon", p.mode))
}

fn frame_bytes(p: &Project) -> Result<Vec<u8>, String> {
    let (_, mode) = find_mode("dragon", &p.mode).ok_or("profil dragon absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    encode_frame(&cc, &sprite.animations[0].frames[0], graphics(p)?).map_err(|e| e.to_string())
}

/// Écran attendu (codes de couleur, ligne par ligne, `width × lines`) pour
/// `positions`, calculé deux fois (modèle de la mémoire et peinture
/// directe) ; erreur si les deux diffèrent.
fn expected(p: &Project, positions: &[(u8, u8)]) -> Result<Vec<u32>, String> {
    let g = graphics(p)?;
    let codes = g.codes();
    let bytes = frame_bytes(p)?;
    let frame = &p.sheets[0].sprites[0].animations[0].frames[0];
    let mut screen = Screen::filled(g, dragon_pattern(g));
    let mut direct: Vec<u32> = (0..g.lines * g.width)
        .map(|i| u32::from(screen.value(i % g.width, i / g.width)))
        .collect();
    let size = frame.size();
    for &(x, y) in positions {
        let (x, y) = (u32::from(x), u32::from(y));
        let drawn = screen.draw(&bytes, x, y).map_err(|e| e.to_string())?;
        let lw = (size.width + x % g.ppb).div_ceil(g.ppb);
        let accepted = x / g.ppb + lw <= g.bytes_per_line() && y + size.height <= g.lines;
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
                direct[((y + pt.y as u32) * g.width + x + pt.x as u32) as usize] = v;
            }
        }
    }
    let mut out = Vec::with_capacity((g.width * g.lines) as usize);
    for y in 0..g.lines {
        for x in 0..g.width {
            let v = u32::from(screen.value(x, y));
            if v != direct[(y * g.width + x) as usize] {
                return Err(format!(
                    "modèle et peinture directe diffèrent en ({x}, {y})"
                ));
            }
            out.push(codes[v as usize]);
        }
    }
    Ok(out)
}

/// Compare la capture `png` à l'écran attendu `screen` (codes) du mode `g` :
/// lignes actives, bordures latérales comprises. Retourne le nombre de
/// pixels différents et le premier écart.
pub(crate) fn compare(
    png: &Path,
    g: Graphics,
    screen: &[u32],
) -> Result<(usize, Option<String>), String> {
    let img = decode_png(&std::fs::read(png).map_err(|e| format!("capture MAME absente ({e})"))?)
        .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (CAPTURE_W, CAPTURE_H) {
        return Err(format!(
            "capture MAME de {}×{} au lieu de {CAPTURE_W}×{CAPTURE_H}",
            img.size.width, img.size.height
        ));
    }
    let (sx, sy) = (256 / g.width, 192 / g.lines);
    let edge = border(g.css);
    let mut mismatches = 0usize;
    let mut first = None;
    for cy in ACTIVE_Y..ACTIVE_Y + 192 {
        for cx in 0..CAPTURE_W {
            let want = if (ACTIVE_X..ACTIVE_X + 256).contains(&cx) {
                let (x, y) = ((cx - ACTIVE_X) / sx, (cy - ACTIVE_Y) / sy);
                screen[(y * g.width + x) as usize]
            } else {
                edge
            };
            let got = img.get(cx, cy).map(|c| (c.r, c.g, c.b));
            if got.is_none() || got != rgb_of(want) {
                mismatches += 1;
                first.get_or_insert_with(|| {
                    format!("({cx}, {cy}) : code {want} attendu, RVB capturé {got:?}")
                });
            }
        }
    }
    Ok((mismatches, first))
}

/// Assemble `exemple.s` de `dir` (`vasm6809_oldstyle -Fbin`) et vérifie
/// que le binaire est celui de `exemple.cas` ; retourne ce binaire.
fn assemble(dir: &Path) -> Result<Vec<u8>, String> {
    let vasm = crate::thomson::find_vasm6809()
        .ok_or("vasm6809_oldstyle introuvable (variable VASM6809)")?;
    let out = Command::new(vasm)
        .args(["-quiet", "-Fbin", "-o", "exemple.bin", "exemple.s"])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }
    let bin = std::fs::read(dir.join("exemple.bin")).map_err(|e| e.to_string())?;
    let cas = read_cas(&std::fs::read(dir.join("exemple.cas")).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if cas.data != bin || cas.load != Memory::ORG || cas.name != DRAGON_TAPE_NAME {
        return Err("exemple.cas ne contient pas le binaire assemblé par vasm".into());
    }
    Ok(bin)
}

/// Positions `(x, y)` de la frame dans l'exemple.
type Positions = Vec<(u8, u8)>;

/// Exporte `p` par `dragon-asm` (option `memoire`) dans `dir` et
/// assemble ; retourne les positions de l'exemple et le binaire.
fn build_export(dir: &Path, p: &Project, memory: Memory) -> Result<(Positions, Vec<u8>), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let opt = format!("memoire={}", memory.kib());
    let opts = ExportOptions::parse([opt.as_str()]).map_err(|e| e.to_string())?;
    let files = run_export_with(p, "dragon-asm", &ExportScope::Project, &opts)
        .map_err(|e| e.to_string())?;
    if !files.iter().any(|f| f.name == "exemple.cas") {
        return Err("pas de programme d'exemple (frame trop grande)".into());
    }
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    let bin = assemble(dir)?;
    let s = p.sheets[0].sprites[0].size;
    Ok((
        dragon_example_positions(graphics(p)?, s.width, s.height),
        bin,
    ))
}

/// Programme d'exemple à des positions choisies (cas des bords) :
/// mêmes générateurs que l'export.
fn build_custom(dir: &Path, p: &Project, positions: &[(u8, u8)]) -> Result<Vec<u8>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let g = graphics(p)?;
    let data = frame_bytes(p)?;
    std::fs::write(dir.join("bords.dgb"), &data).map_err(|e| e.to_string())?;
    let e = DragonExample {
        memory: Memory::K32,
        graphics: g,
        data: "bords.dgb",
        pattern: dragon_pattern(g),
        positions,
    };
    std::fs::write(dir.join("exemple.s"), dragon_example_source(&e)).map_err(|e| e.to_string())?;
    let bin = dragon_example_binary(&e, &data);
    let exec = Memory::ORG + sprite_formats::asm::DRAGON_EXAMPLE_START;
    let cas = cas_file(DRAGON_TAPE_NAME, Memory::ORG, exec, &bin).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("exemple.cas"), cas).map_err(|e| e.to_string())?;
    assemble(dir)
}

/// Une exécution : pilote, organisation mémoire, valeur de l'option
/// `Artifacting` du VDG (0 = `Off`, 1 = `Standard`, simulation PAL de
/// MAME).
#[derive(Debug, Clone, Copy)]
struct Run {
    driver: &'static str,
    memory: Memory,
    artifacting: u8,
}

/// Lance `exemple.cas` de `dir` selon `r` et compare ; retourne (succès,
/// nombre de pixels différents, lignes du rapport).
fn run_cas(
    dir: &Path,
    roms: &Path,
    r: Run,
    g: Graphics,
    screen: &[u32],
    bin: &[u8],
) -> Result<(bool, usize, Vec<String>), String> {
    let driver = r.driver;
    let run = dir.join(format!("mame-{driver}-a{}", r.artifacting));
    // Exécution précédente éventuelle : à refaire.
    let _ = std::fs::remove_dir_all(&run);
    std::fs::create_dir_all(&run).map_err(|e| e.to_string())?;
    let dump = std::path::absolute(run.join("memoire.bin")).map_err(|e| e.to_string())?;
    let k64 = if r.memory == Memory::K64 {
        "true"
    } else {
        "false"
    };
    let lua = RUN_LUA
        .replace("@K64@", k64)
        .replace("@ART@", &r.artifacting.to_string())
        .replace("@NAME@", DRAGON_TAPE_NAME)
        .replace("@DUMP@", &dump.display().to_string())
        .replace("@LEN@", &bin.len().to_string());
    let start = std::time::Instant::now();
    let status = launch(
        &run,
        roms,
        driver,
        &lua,
        Some(&dir.join("exemple.cas")),
        &[],
    )?;
    let text = std::fs::read_to_string(run.join("sortie.txt")).unwrap_or_default();
    let fin = text
        .lines()
        .find(|l| l.starts_with("fin"))
        .unwrap_or("fin : absente")
        .to_owned();
    let loaded = std::fs::read(&dump).unwrap_or_default() == bin;
    let (mismatches, first) = compare(&run.join(format!("snap/{driver}/0000.png")), g, screen)
        .map_err(|e| format!("{e} ({status})"))?;
    let mut lines = Vec::new();
    if let Some(l) = text.lines().find(|l| l.starts_with("mode 64K")) {
        lines.push(format!("  {l}"));
    }
    lines.push(format!(
        "  MAME {driver}, Artifacting = {} : mémoire chargée {} ; capture ↔ modèle : {mismatches} pixel(s) différent(s) ({fin} ; {:.0} s)",
        if r.artifacting == 0 { "Off" } else { "Standard" },
        if loaded { "identique au binaire" } else { "DIFFÉRENTE du binaire" },
        start.elapsed().as_secs_f64()
    ));
    if let Some(f) = first {
        lines.push(format!("  premier écart : {f}"));
    }
    // Succès : boucle finale atteinte (programme terminé sans plantage),
    // mémoire identique au binaire, capture identique au modèle.
    let looped = fin.contains("boucle finale = true");
    Ok((mismatches == 0 && loaded && looped, mismatches, lines))
}

/// Sprite 16×16 : cadre de la dernière couleur, bandes de toutes les
/// couleurs, trous.
fn case_colours(colours: u32) -> impl Fn(i32, i32) -> Option<u32> {
    move |x, y| {
        if (x - 8).abs() + (y - 8).abs() <= 2 || (x + y) % 7 == 3 {
            None
        } else if x == 0 || y == 0 || x == 15 || y == 15 {
            Some(colours - 1)
        } else {
            Some(((x + 2 * y) / 2) as u32 % colours)
        }
    }
}

/// Sprite 13×9 : diagonales de toutes les couleurs, coins transparents.
fn case_odd(colours: u32) -> impl Fn(i32, i32) -> Option<u32> {
    move |x, y| {
        if (x == 0 || x == 12) && (y == 0 || y == 8) || (x * 5 + y * 3) % 11 == 0 {
            None
        } else {
            Some((x + y) as u32 % colours)
        }
    }
}

/// Grand sprite : damier de 8×8, bord transparent.
fn case_large(colours: u32, w: i32, h: i32) -> impl Fn(i32, i32) -> Option<u32> {
    move |x, y| {
        if x < 2 || y < 2 || x > w - 3 || y > h - 3 {
            None
        } else {
            Some((x / 8 + 3 * (y / 8)) as u32 % colours)
        }
    }
}

/// Positions du cas des bords (sprite `w`×`h`) : quatre coins, bord droit
/// à une autre hauteur, puis deux positions refusées (`x / P + L` au-delà
/// de la ligne, `y + h` au-delà de l'écran).
fn edge_positions(g: Graphics, w: u32, h: u32) -> Vec<(u8, u8)> {
    let (r, b) = (g.width - w, g.lines - h);
    [
        (0, 0),
        (r, 0),
        (0, b),
        (r, b),
        (r - 8, g.lines / 2),
        (r + 1, 40),
        (20, b + 1),
    ]
    .iter()
    .map(|&(x, y)| (x as u8, y as u8))
    .collect()
}

/// Un cas : identifiant, titre, projet, positions imposées, organisation
/// mémoire, pilotes.
type Case = (
    String,
    String,
    Project,
    Option<Vec<(u8, u8)>>,
    Memory,
    Vec<&'static str>,
);

fn colours_of(mode_id: &str) -> Result<u32, String> {
    Ok(1 << graphics_of(mode_id).ok_or("mode du Dragon inconnu")?.bpp())
}

fn cases() -> Result<Vec<Case>, String> {
    let both = vec!["dragon32", "dragon64"];
    let mut out = Vec::new();
    for (mode, size16, drivers) in [
        ("sw-pmode4-css0", true, vec!["dragon32"]),
        ("sw-pmode4-css1", true, vec!["dragon64"]),
        ("sw-pmode3-css0", true, both.clone()),
        ("sw-pmode3-css1", false, vec!["dragon32"]),
        ("sw-pmode2-css0", false, vec!["dragon32"]),
        ("sw-pmode2-css1", true, vec!["dragon64"]),
        ("sw-pmode1-css0", false, vec!["dragon32"]),
        ("sw-pmode1-css1", true, vec!["dragon64"]),
        ("sw-pmode0-css0", true, vec!["dragon32"]),
        ("sw-pmode0-css1", false, vec!["dragon64"]),
    ] {
        let c = colours_of(mode)?;
        let p = if size16 {
            project(mode, Size::new(16, 16), case_colours(c))?
        } else {
            project(mode, Size::new(13, 9), case_odd(c))?
        };
        let what = if size16 {
            "16×16, toutes les couleurs et trous"
        } else {
            "13×9 (largeur impaire)"
        };
        out.push((
            mode.to_owned(),
            format!("{mode} : {what}, positions de l'exemple exporté"),
            p,
            None,
            Memory::K32,
            drivers,
        ));
    }
    for mode in ["sw-pmode3-css0", "sw-pmode4-css1", "sw-pmode1-css1"] {
        let g = graphics_of(mode).ok_or("mode du Dragon inconnu")?;
        let edges = edge_positions(g, 13, 9);
        out.push((
            format!("{mode}-bords"),
            format!("{mode} : 13×9 aux bords {edges:?} (les deux dernières refusées)"),
            project(mode, Size::new(13, 9), case_odd(colours_of(mode)?))?,
            Some(edges),
            Memory::K32,
            vec!["dragon32"],
        ));
    }
    // Frame qui ne tient pas dans 32 Ko : 120×96 en PMODE 4 (24 410 octets
    // avec ses 8 décalages).
    out.push((
        "sw-pmode4-64k".into(),
        "sw-pmode4-css0 : 120×96 (trop grand pour memoire=32), memoire=64 après EXEC 48000".into(),
        project("sw-pmode4-css0", Size::new(120, 96), case_large(2, 120, 96))?,
        None,
        Memory::K64,
        vec!["dragon64"],
    ));
    Ok(out)
}

/// Mode sonde : script Lua `DRAGON_PROBE` lancé tel quel (`DRAGON_EXT` =
/// carte du port d'extension, vide pour aucune ; DragonDOS par défaut).
fn probe(roms: &Path, dir: &Path, lua_path: &str) -> Result<Outcome, String> {
    let lua = std::fs::read_to_string(lua_path).map_err(|e| e.to_string())?;
    let driver = match std::env::var("DRAGON_DRIVER").as_deref() {
        Ok("dragon64") => "dragon64",
        _ => "dragon32",
    };
    let cass = std::env::var("DRAGON_CASS").ok().map(PathBuf::from);
    let out = dir.join("sonde");
    let ext = std::env::var("DRAGON_EXT").ok();
    let extra: Vec<&str> = ext.as_deref().map_or_else(Vec::new, |e| vec!["-ext", e]);
    let status = launch(&out, roms, driver, &lua, cass.as_deref(), &extra)?;
    let text = std::fs::read_to_string(out.join("sortie.txt")).unwrap_or_default();
    let mut details = vec![format!("sonde : {} ({status})", out.display())];
    details.extend(text.lines().map(str::to_owned));
    Ok(Outcome {
        name: "dragon",
        ok: true,
        details,
    })
}

/// Cible `dragon`.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("dragon")?;
    if let Ok(lua) = std::env::var("DRAGON_PROBE") {
        return probe(&roms, &dir, &lua);
    }
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, ROM lues en place dans {} ; CLOADM\"{DRAGON_TAPE_NAME}\":EXEC, cassette .cas ; Artifacting = Off",
        roms.display()
    )];
    let mut ok = true;
    for (tag, title, p, custom, memory, drivers) in cases()? {
        details.push(format!("— {title} —"));
        let d = dir.join(&tag);
        let (positions, bin) = match custom {
            Some(pos) => {
                let bin = build_custom(&d, &p, &pos)?;
                (pos, bin)
            }
            None => build_export(&d, &p, memory)?,
        };
        let g = graphics(&p)?;
        let screen = expected(&p, &positions)?;
        details.push(format!(
            "  positions {positions:?} ; {} octets chargés en ${:04X}",
            bin.len(),
            Memory::ORG
        ));
        for driver in drivers {
            let r = Run {
                driver,
                memory,
                artifacting: 0,
            };
            let (good, _, lines) = run_cas(&d, &roms, r, g, &screen, &bin)?;
            ok &= good;
            details.extend(lines);
        }
        if tag == "sw-pmode3-css0" {
            // Contre-épreuve informative : simulation PAL de MAME
            // (mélange des lignes paires et impaires), non modélisée.
            let r = Run {
                driver: "dragon32",
                memory,
                artifacting: 1,
            };
            let (_, n, lines) = run_cas(&d, &roms, r, g, &screen, &bin)?;
            details.extend(lines);
            details.push(format!(
                "  (informatif : {n} pixel(s) changés par la simulation PAL de MAME, non comptés)"
            ));
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "dragon",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant_and_models_agree() {
        for (tag, _, p, custom, memory, _) in cases().unwrap() {
            let g = graphics(&p).unwrap();
            let s = p.sheets[0].sprites[0].size;
            let pos = custom.unwrap_or_else(|| dragon_example_positions(g, s.width, s.height));
            let screen = expected(&p, &pos).unwrap();
            assert_eq!(screen.len(), (g.width * g.lines) as usize, "{tag}");
            // Toutes les couleurs du mode sont dans le sprite.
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
            assert_eq!(vals, (0..1 << g.bpp()).collect::<Vec<_>>(), "{tag}");
            // Le grand cas ne tient qu'en 64 Ko.
            let e = DragonExample {
                memory,
                graphics: g,
                data: "x",
                pattern: dragon_pattern(g),
                positions: &pos,
            };
            let len = dragon_example_binary(&e, &frame_bytes(&p).unwrap()).len();
            let fits32 = len <= usize::from(Memory::K32.end() - Memory::ORG);
            assert_eq!(fits32, memory == Memory::K32, "{tag} : {len}");
            assert!(len <= usize::from(memory.end() - Memory::ORG), "{tag}");
        }
    }

    #[test]
    fn edge_positions_refuse_the_last_two() {
        for mode in ["sw-pmode3-css0", "sw-pmode4-css1", "sw-pmode1-css1"] {
            let g = graphics_of(mode).unwrap();
            let p = project(mode, Size::new(13, 9), case_odd(colours_of(mode).unwrap())).unwrap();
            let edges = edge_positions(g, 13, 9);
            let bg = expected(&p, &[]).unwrap();
            assert_eq!(expected(&p, &edges[5..]).unwrap(), bg, "{mode}");
            assert_ne!(expected(&p, &edges[4..5]).unwrap(), bg, "{mode}");
            // Bord droit avec un décalage non nul.
            assert_ne!(u32::from(edges[1].0) % g.ppb, 0, "{mode}");
        }
    }
}
