//! Vérification Acorn Electron (ADR-090) : cassettes `.uef` produites par
//! l'export `electron-asm`, chargées par `*RUN` dans **MAME** 0.264 sans
//! fenêtre (pilote `electron`), capture comparée pixel par pixel à l'écran
//! attendu.
//!
//! **ROM** : jeux complets de MAME `electron.zip` (`os_basic.ic2`, CRC
//! `b997f9cb` : système et BBC BASIC II), `electron_plus1.zip`
//! (`plus1.rom`) et `electron_plus3.zip` (`adfs.rom`…), **lus en place** par
//! `-rompath` dans `ELECTRON_ROMPATH` ou
//! `~/Emulations/Retrobios/retrobios/bios/Acorn/Electron`. Aucune copie ni
//! extraction.
//!
//! **Configurations** : le pilote `electron` de MAME branche par défaut un
//! Plus 3 (ADFS) portant un Plus 1 ; `-exp ""` retire toute extension
//! (Electron seul), `-exp plus1` ne branche que le Plus 1. `PAGE` mesuré :
//! `&E00` sans Plus 3, `&1D00` avec (option `memoire` de l'export).
//!
//! **Assemblage** : `exemple.s` est assemblé par `vasm6502_oldstyle -Fbin`
//! et le binaire doit être **identique** aux octets de `exemple.uef`
//! (relus par `native::electron::read_uef`, CRC vérifiés).
//!
//! **Déroulement** (script Lua, MAME 0.264) : à 4 s de temps émulé, frappe
//! de `*RUN EXEMPLE` (précédée de `*TAPE` avec le Plus 3) ; la cassette
//! défile quand le système allume le moteur ; dès que le processeur tourne
//! 10 images de suite sur la boucle finale (`JMP *`), la mémoire chargée
//! est relue (comparée au binaire), puis capture et sortie.
//!
//! **Comparaison** : capture de 640×256 (zone visible de MAME = les
//! 256 lignes actives, sans bordure), comparée **entièrement** (163 840
//! pixels ; un pixel du mode 1 ou 4 en couvre 2, du mode 2 ou 5, 4). Écran
//! attendu calculé de deux façons qui doivent concorder : modèle de la
//! mémoire (`native::electron::Screen`, qui reproduit la routine) et
//! peinture directe de l'image éditée aux positions acceptées. Couleur d'un
//! pixel = couleur physique (RVB de MAME) de l'entrée de la palette du
//! sprite, que le programme écrit dans les registres de palette de l'ULA.
//!
//! Mode sonde (mise au point) : `ELECTRON_PROBE` = script Lua lancé tel
//! quel, `ELECTRON_EXP` = carte du port d'extension (vide pour aucune),
//! `ELECTRON_CASS` = cassette.

use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::{
    ELECTRON_EXAMPLE_LOOP, ELECTRON_EXAMPLE_START, ElectronExample, electron_example_binary,
    electron_example_source,
};
use sprite_formats::export::{
    ELECTRON_TAPE_NAME, ExportOptions, ExportScope, electron_example_positions, electron_pattern,
    run_export_with,
};
use sprite_formats::native::electron::{Memory, Screen, encode_frame, read_uef, uef_file};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::electron::{Graphics, PALETTE, graphics_of, ula_palette};
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Largeur de la capture de MAME.
const CAPTURE_W: u32 = 640;
/// Hauteur de la capture de MAME.
const CAPTURE_H: u32 = 256;

/// Script Lua de pilotage (MAME 0.264). `@TAPE@` : `true` pour taper
/// `*TAPE` d'abord (Plus 3) ; `@LOOP@` : adresse de la boucle finale ;
/// `@DUMP@` : fichier où écrire la mémoire chargée (`@LEN@` octets depuis
/// `@ORG@`).
const RUN_LUA: &str = r#"-- sprite-verify : cassette Electron.
S = S or { step = 0, n = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if S.step == 0 and t >= 4.0 then
    print(string.format("PAGE = %02X00, HIMEM = %02X%02X", mem:read_u8(0x18), mem:read_u8(0x07), mem:read_u8(0x06)))
    manager.machine.natkeyboard.in_use = true
    if @TAPE@ then
      manager.machine.natkeyboard:post('*TAPE\r'); S.step = 1; S.t = t
    else
      S.step = 2; S.t = t - 2
    end
  elseif S.step == 1 and t >= S.t + 2 then
    S.step = 2
  elseif S.step == 2 and t >= S.t + 2 then
    manager.machine.natkeyboard:post('*RUN @NAME@\r'); S.step = 3
  elseif S.step == 3 then
    local pc = cpu.state["PC"].value
    if pc == @LOOP@ then
      S.n = S.n + 1
    else
      S.n = 0
    end
    if S.n >= 10 or t > 900 then
      local f = io.open("@DUMP@", "wb")
      for a = @ORG@, @ORG@ + @LEN@ - 1 do f:write(string.char(mem:read_u8(a))) end
      f:close()
      print(string.format("fin : t = %.1f s, PC = %04X, boucle finale = %s", t, pc, tostring(S.n >= 10)))
      manager.machine.video:snapshot()
      manager.machine:exit()
    end
  end
end)
"#;

/// Répertoire des ROM (lues en place) : variable `ELECTRON_ROMPATH`, sinon
/// `~/Emulations/Retrobios/retrobios/bios/Acorn/Electron` ; il doit contenir
/// `electron.zip`, `electron_plus1.zip` et `electron_plus3.zip`.
pub(crate) fn rom_dir() -> Result<PathBuf, String> {
    let dir = match std::env::var("ELECTRON_ROMPATH") {
        Ok(p) => PathBuf::from(p),
        Err(_) => PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?)
            .join("Emulations/Retrobios/retrobios/bios/Acorn/Electron"),
    };
    for zip in ["electron.zip", "electron_plus1.zip", "electron_plus3.zip"] {
        if !dir.join(zip).exists() {
            return Err(format!(
                "{zip} introuvable dans {} (variable ELECTRON_ROMPATH)",
                dir.display()
            ));
        }
    }
    Ok(dir)
}

/// Couleur MAME d'un code de la palette de l'Electron.
fn rgb_of(code: u32) -> Option<(u8, u8, u8)> {
    PALETTE
        .iter()
        .find(|p| p.code == code)
        .map(|p| (p.rgb.r, p.rgb.g, p.rgb.b))
}

/// Projet Electron (`mode_id`) d'un sprite `size`, palette `palette` (celle
/// du mode par défaut si `None`), pixels `paint(x, y)` (valeur de pixel,
/// `None` = transparent) ; erreur s'il n'est pas conforme.
pub(crate) fn project(
    mode_id: &str,
    size: Size,
    palette: Option<&[u32]>,
    paint: impl Fn(i32, i32) -> Option<u32>,
) -> Result<Project, String> {
    let (_, mode) = find_mode("electron", mode_id).ok_or("profil electron absent")?;
    let mut p = Project::new(
        "Electron",
        "electron",
        mode_id,
        default_palette(mode),
        size,
        0,
    )
    .map_err(|e| e.to_string())?;
    if let Some(codes) = palette {
        p.palettes[0].entries = codes.iter().map(|&c| HwColor(c)).collect();
    }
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
    graphics_of(&p.mode).ok_or_else(|| format!("mode {} : pas un mode de l'Electron", p.mode))
}

fn codes(p: &Project) -> Vec<u32> {
    p.palettes[0].entries.iter().map(|c| c.0).collect()
}

fn frame_bytes(p: &Project) -> Result<Vec<u8>, String> {
    let (_, mode) = find_mode("electron", &p.mode).ok_or("profil electron absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    encode_frame(&cc, &sprite.animations[0].frames[0], graphics(p)?).map_err(|e| e.to_string())
}

/// Écran attendu (couleurs logiques, ligne par ligne, `width × 256`) pour
/// `positions`, calculé deux fois (modèle de la mémoire et peinture
/// directe) ; erreur si les deux diffèrent.
fn expected(p: &Project, positions: &[(u16, u8)]) -> Result<Vec<u32>, String> {
    let g = graphics(p)?;
    let bytes = frame_bytes(p)?;
    let frame = &p.sheets[0].sprites[0].animations[0].frames[0];
    let mut screen = Screen::filled(g, electron_pattern(g));
    let lines = Graphics::LINES;
    let mut direct: Vec<u32> = (0..lines * g.width)
        .map(|i| screen.value(i % g.width, i / g.width))
        .collect();
    let size = frame.size();
    for &(x, y) in positions {
        let (x, y) = (u32::from(x), u32::from(y));
        let drawn = screen.draw(&bytes, x, y).map_err(|e| e.to_string())?;
        let lw = (size.width + x % g.ppb).div_ceil(g.ppb);
        let accepted = x / g.ppb + lw <= g.columns && y + size.height <= lines;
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
    let mut out = Vec::with_capacity((g.width * lines) as usize);
    for y in 0..lines {
        for x in 0..g.width {
            let v = screen.value(x, y);
            if v != direct[(y * g.width + x) as usize] {
                return Err(format!(
                    "modèle et peinture directe diffèrent en ({x}, {y})"
                ));
            }
            out.push(v);
        }
    }
    Ok(out)
}

/// Compare la capture `png` à l'écran attendu `screen` (couleurs logiques)
/// du mode `g`, couleur logique `v` = code physique `codes[v]`, sur toute la
/// capture. Retourne le nombre de pixels différents et le premier écart.
pub(crate) fn compare(
    png: &Path,
    g: Graphics,
    screen: &[u32],
    codes: &[u32],
) -> Result<(usize, Option<String>), String> {
    let img = decode_png(&std::fs::read(png).map_err(|e| format!("capture MAME absente ({e})"))?)
        .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (CAPTURE_W, CAPTURE_H) {
        return Err(format!(
            "capture MAME de {}×{} au lieu de {CAPTURE_W}×{CAPTURE_H}",
            img.size.width, img.size.height
        ));
    }
    let sx = CAPTURE_W / g.width;
    let mut mismatches = 0usize;
    let mut first = None;
    for cy in 0..CAPTURE_H {
        for cx in 0..CAPTURE_W {
            let v = screen[(cy * g.width + cx / sx) as usize];
            let want = codes.get(v as usize).copied().unwrap_or(u32::MAX);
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

/// Assemble `exemple.s` de `dir` (`vasm6502_oldstyle -Fbin`) et vérifie que
/// le binaire est celui de `exemple.uef` ; retourne ce binaire.
fn assemble(dir: &Path, memory: Memory) -> Result<Vec<u8>, String> {
    let vasm =
        crate::oric::find_vasm6502().ok_or("vasm6502_oldstyle introuvable (variable VASM6502)")?;
    let out = Command::new(vasm)
        .args(["-quiet", "-Fbin", "-o", "exemple.bin", "exemple.s"])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }
    let bin = std::fs::read(dir.join("exemple.bin")).map_err(|e| e.to_string())?;
    let tape = read_uef(&std::fs::read(dir.join("exemple.uef")).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let org = u32::from(memory.org());
    if tape.data != bin
        || tape.load != 0xFFFF_0000 | org
        || tape.exec != 0xFFFF_0000 | (org + u32::from(ELECTRON_EXAMPLE_START))
        || tape.name != ELECTRON_TAPE_NAME
    {
        return Err("exemple.uef ne contient pas le binaire assemblé par vasm".into());
    }
    Ok(bin)
}

/// Positions `(x, y)` de la frame dans l'exemple.
type Positions = Vec<(u16, u8)>;

/// Exporte `p` par `electron-asm` (option `memoire`) dans `dir` et
/// assemble ; retourne les positions de l'exemple et le binaire.
fn build_export(dir: &Path, p: &Project, memory: Memory) -> Result<(Positions, Vec<u8>), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let opt = format!("memoire={}", memory.name());
    let opts = ExportOptions::parse([opt.as_str()]).map_err(|e| e.to_string())?;
    let files = run_export_with(p, "electron-asm", &ExportScope::Project, &opts)
        .map_err(|e| e.to_string())?;
    if !files.iter().any(|f| f.name == "exemple.uef") {
        return Err("pas de programme d'exemple (frame trop grande)".into());
    }
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    let bin = assemble(dir, memory)?;
    let s = p.sheets[0].sprites[0].size;
    Ok((
        electron_example_positions(graphics(p)?, s.width, s.height),
        bin,
    ))
}

/// Programme d'exemple à des positions choisies (cas des bords) : mêmes
/// générateurs que l'export.
fn build_custom(
    dir: &Path,
    p: &Project,
    positions: &[(u16, u8)],
    memory: Memory,
) -> Result<Vec<u8>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let g = graphics(p)?;
    let data = frame_bytes(p)?;
    std::fs::write(dir.join("bords.elk"), &data).map_err(|e| e.to_string())?;
    let e = ElectronExample {
        memory,
        graphics: g,
        data: "bords.elk",
        palette: ula_palette(g, &codes(p)),
        pattern: electron_pattern(g),
        positions,
    };
    std::fs::write(dir.join("exemple.s"), electron_example_source(&e))
        .map_err(|e| e.to_string())?;
    let bin = electron_example_binary(&e, &data);
    let org = memory.org();
    let uef = uef_file(ELECTRON_TAPE_NAME, org, org + ELECTRON_EXAMPLE_START, &bin)
        .map_err(|e| e.to_string())?;
    std::fs::write(dir.join("exemple.uef"), uef).map_err(|e| e.to_string())?;
    assemble(dir, memory)
}

/// Configuration de l'extension dans MAME.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expansion {
    /// Aucune extension (`-exp ""`).
    None,
    /// Plus 1 seul (`-exp plus1`).
    Plus1,
    /// Plus 3 portant un Plus 1 (configuration par défaut du pilote).
    Plus3,
}

impl Expansion {
    fn args(self) -> &'static [&'static str] {
        match self {
            Self::None => &["-exp", ""],
            Self::Plus1 => &["-exp", "plus1"],
            Self::Plus3 => &[],
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::None => "Electron seul",
            Self::Plus1 => "Electron + Plus 1",
            Self::Plus3 => "Electron + Plus 3 + Plus 1",
        }
    }
}

/// Écran attendu d'un cas : mode, couleurs logiques par pixel, codes
/// physiques de la palette, binaire chargé.
struct Expected<'a> {
    g: Graphics,
    screen: &'a [u32],
    codes: &'a [u32],
    bin: &'a [u8],
}

/// Lance `exemple.uef` de `dir` avec l'extension `exp` et compare à `want` ;
/// retourne (succès, nombre de pixels différents, lignes du rapport).
fn run_uef(
    dir: &Path,
    roms: &Path,
    exp: Expansion,
    memory: Memory,
    want: &Expected<'_>,
) -> Result<(bool, usize, Vec<String>), String> {
    let Expected {
        g,
        screen,
        codes,
        bin,
    } = *want;
    let run = dir.join(format!("mame-{exp:?}").to_lowercase());
    // Exécution précédente éventuelle : à refaire.
    let _ = std::fs::remove_dir_all(&run);
    std::fs::create_dir_all(&run).map_err(|e| e.to_string())?;
    let dump = std::path::absolute(run.join("memoire.bin")).map_err(|e| e.to_string())?;
    let org = memory.org();
    let lua = RUN_LUA
        .replace(
            "@TAPE@",
            if exp == Expansion::Plus3 {
                "true"
            } else {
                "false"
            },
        )
        .replace("@NAME@", ELECTRON_TAPE_NAME)
        .replace("@LOOP@", &(org + ELECTRON_EXAMPLE_LOOP).to_string())
        .replace("@ORG@", &org.to_string())
        .replace("@DUMP@", &dump.display().to_string())
        .replace("@LEN@", &bin.len().to_string());
    let start = std::time::Instant::now();
    let status = crate::dragon::launch(
        &run,
        roms,
        "electron",
        &lua,
        Some(&dir.join("exemple.uef")),
        exp.args(),
    )?;
    let text = std::fs::read_to_string(run.join("sortie.txt")).unwrap_or_default();
    let fin = text
        .lines()
        .find(|l| l.starts_with("fin"))
        .unwrap_or("fin : absente")
        .to_owned();
    let page = text
        .lines()
        .find(|l| l.starts_with("PAGE"))
        .unwrap_or("PAGE : absent")
        .to_owned();
    let loaded = std::fs::read(&dump).unwrap_or_default() == bin;
    let (mismatches, first) = compare(&run.join("snap/electron/0000.png"), g, screen, codes)
        .map_err(|e| format!("{e} ({status})"))?;
    let mut lines = vec![format!(
        "  MAME electron, {} ({page}) : mémoire chargée {} ; capture ↔ modèle : {mismatches} pixel(s) différent(s) ({fin} ; {:.0} s)",
        exp.label(),
        if loaded {
            "identique au binaire"
        } else {
            "DIFFÉRENTE du binaire"
        },
        start.elapsed().as_secs_f64()
    )];
    if let Some(f) = first {
        lines.push(format!("  premier écart : {f}"));
    }
    // Succès : boucle finale atteinte, mémoire identique au binaire,
    // capture identique au modèle.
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

/// Sprite 13×11 : diagonales de toutes les couleurs, coins transparents.
fn case_odd(colours: u32) -> impl Fn(i32, i32) -> Option<u32> {
    move |x, y| {
        if (x == 0 || x == 12) && (y == 0 || y == 10) || (x * 5 + y * 3) % 11 == 0 {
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
/// à une autre hauteur (ligne 7 d'une cellule), puis deux positions
/// refusées (`x / P + L` au-delà de la ligne, `y + h` au-delà de l'écran).
fn edge_positions(g: Graphics, w: u32, h: u32) -> Vec<(u16, u8)> {
    let (r, b) = (g.width - w, Graphics::LINES - h);
    [
        (0, 0),
        (r, 0),
        (0, b),
        (r, b),
        (r - 8, 127),
        (r + 1, 40),
        (20, b + 1),
    ]
    .iter()
    .map(|&(x, y)| (x as u16, y as u8))
    .collect()
}

/// Un cas : identifiant, titre, projet, positions imposées, organisation
/// mémoire, configurations de MAME.
type Case = (
    String,
    String,
    Project,
    Option<Vec<(u16, u8)>>,
    Memory,
    Vec<Expansion>,
);

fn colours_of(mode_id: &str) -> Result<u32, String> {
    Ok(graphics_of(mode_id)
        .ok_or("mode de l'Electron inconnu")?
        .colours())
}

/// Palettes autres que celles du démarrage, pour éprouver les registres de
/// palette (l'ordre des index de la figure 14.7c du guide avancé).
fn custom_palette(mode_id: &str) -> Option<&'static [u32]> {
    match mode_id {
        "sw-mode0" => Some(&[4, 3]),
        "sw-mode1" => Some(&[4, 6, 1, 3]),
        "sw-mode2" => Some(&[7, 6, 5, 4, 3, 2, 1, 0, 1, 3, 5, 7, 0, 2, 4, 6]),
        "sw-mode5" => Some(&[2, 0, 7, 5]),
        _ => None,
    }
}

fn cases() -> Result<Vec<Case>, String> {
    use Expansion::{None as Bare, Plus1, Plus3};
    let mut out = Vec::new();
    for (mode, size16, palette, memory, exps) in [
        ("sw-mode0", true, false, Memory::Cassette, vec![Bare]),
        ("sw-mode0", false, true, Memory::Plus3, vec![Plus3]),
        ("sw-mode1", true, false, Memory::Cassette, vec![Bare, Plus1]),
        ("sw-mode1", false, true, Memory::Plus3, vec![Plus3]),
        ("sw-mode2", true, false, Memory::Cassette, vec![Bare]),
        ("sw-mode2", false, true, Memory::Cassette, vec![Plus1]),
        ("sw-mode4", true, false, Memory::Plus3, vec![Plus3]),
        ("sw-mode4", false, false, Memory::Cassette, vec![Bare]),
        ("sw-mode5", true, true, Memory::Cassette, vec![Bare]),
        ("sw-mode5", false, false, Memory::Plus3, vec![Plus3]),
    ] {
        let c = colours_of(mode)?;
        let pal = if palette { custom_palette(mode) } else { None };
        let p = if size16 {
            project(mode, Size::new(16, 16), pal, case_colours(c))?
        } else {
            project(mode, Size::new(13, 11), pal, case_odd(c))?
        };
        let what = if size16 {
            "16×16, toutes les couleurs et trous"
        } else {
            "13×11 (largeur impaire)"
        };
        let pal_txt = if pal.is_some() {
            "palette modifiée"
        } else {
            "palette du démarrage"
        };
        out.push((
            format!("{mode}-{}-{}", if size16 { 16 } else { 13 }, memory.name()),
            format!(
                "{mode} : {what}, {pal_txt}, memoire={}, positions de l'exemple exporté",
                memory.name()
            ),
            p,
            None,
            memory,
            exps,
        ));
    }
    for mode in ["sw-mode1", "sw-mode2", "sw-mode4"] {
        let g = graphics_of(mode).ok_or("mode de l'Electron inconnu")?;
        let edges = edge_positions(g, 13, 11);
        out.push((
            format!("{mode}-bords"),
            format!("{mode} : 13×11 aux bords {edges:?} (les deux dernières refusées)"),
            project(
                mode,
                Size::new(13, 11),
                custom_palette(mode),
                case_odd(colours_of(mode)?),
            )?,
            Some(edges),
            Memory::Cassette,
            vec![Expansion::None],
        ));
    }
    // Frame qui ne tient pas sous l'écran avec le Plus 3 : 40×64 en mode 1
    // (plus de 4 864 octets avec son code), memoire=cassette.
    out.push((
        "sw-mode1-grand".into(),
        "sw-mode1 : 40×64 (trop grand pour memoire=plus3), memoire=cassette".into(),
        project(
            "sw-mode1",
            Size::new(40, 64),
            Some(&[1, 2, 4, 7]),
            case_large(4, 40, 64),
        )?,
        None,
        Memory::Cassette,
        vec![Expansion::None],
    ));
    Ok(out)
}

/// Mode sonde : script Lua `ELECTRON_PROBE` lancé tel quel ;
/// `ELECTRON_EXP` = carte du port d'extension (vide pour aucune ; Plus 3
/// par défaut), `ELECTRON_CASS` = cassette.
fn probe(roms: &Path, dir: &Path, lua_path: &str) -> Result<Outcome, String> {
    let lua = std::fs::read_to_string(lua_path).map_err(|e| e.to_string())?;
    let cass = std::env::var("ELECTRON_CASS").ok().map(PathBuf::from);
    let out = dir.join("sonde");
    let exp = std::env::var("ELECTRON_EXP").ok();
    let extra: Vec<&str> = exp.as_deref().map_or_else(Vec::new, |e| vec!["-exp", e]);
    let status = crate::dragon::launch(&out, roms, "electron", &lua, cass.as_deref(), &extra)?;
    let text = std::fs::read_to_string(out.join("sortie.txt")).unwrap_or_default();
    let mut details = vec![format!("sonde : {} ({status})", out.display())];
    details.extend(text.lines().map(str::to_owned));
    Ok(Outcome {
        name: "electron",
        ok: true,
        details,
    })
}

/// Cible `electron`.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("electron")?;
    if let Ok(lua) = std::env::var("ELECTRON_PROBE") {
        return probe(&roms, &dir, &lua);
    }
    let only = std::env::var("ELECTRON_CASE").ok();
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, ROM lues en place dans {} ; *RUN {ELECTRON_TAPE_NAME}, cassette .uef",
        roms.display()
    )];
    let mut ok = true;
    let mut runs = 0usize;
    for (tag, title, p, custom, memory, exps) in cases()? {
        if only.as_deref().is_some_and(|o| !tag.starts_with(o)) {
            continue;
        }
        details.push(format!("— {title} —"));
        let d = dir.join(&tag);
        let (positions, bin) = match custom {
            Some(pos) => {
                let bin = build_custom(&d, &p, &pos, memory)?;
                (pos, bin)
            }
            None => build_export(&d, &p, memory)?,
        };
        let g = graphics(&p)?;
        let screen = expected(&p, &positions)?;
        details.push(format!(
            "  positions {positions:?} ; {} octets chargés en &{:04X} ; registres de palette {:02X?}",
            bin.len(),
            memory.org(),
            ula_palette(g, &codes(&p))
        ));
        let pal = codes(&p);
        for exp in exps {
            let (good, _, lines) = run_uef(
                &d,
                &roms,
                exp,
                memory,
                &Expected {
                    g,
                    screen: &screen,
                    codes: &pal,
                    bin: &bin,
                },
            )?;
            ok &= good;
            runs += 1;
            details.extend(lines);
            if tag == "sw-mode2-13-cassette" {
                // Contre-épreuve informative : la même capture comparée à
                // l'écran attendu avec la palette du démarrage (que le
                // programme n'a pas écrite) doit différer.
                let (_, mode) = find_mode("electron", &p.mode).ok_or("profil electron absent")?;
                let run = d.join(format!("mame-{exp:?}").to_lowercase());
                let (n, _) = compare(
                    &run.join("snap/electron/0000.png"),
                    g,
                    &screen,
                    mode.default_palette,
                )?;
                details.push(format!(
                    "  (contre-épreuve : avec la palette du démarrage, {n} pixel(s) différent(s) ; la comparaison voit bien la palette écrite)"
                ));
            }
        }
    }
    details.push(format!(
        "{runs} exécution(s) ; fichiers : {}",
        dir.display()
    ));
    Ok(Outcome {
        name: "electron",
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
            let pos = custom.unwrap_or_else(|| electron_example_positions(g, s.width, s.height));
            let screen = expected(&p, &pos).unwrap();
            assert!(screen.iter().all(|&v| v < g.colours()), "{tag}");
            assert_eq!(screen.len(), (g.width * 256) as usize, "{tag}");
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
            if g.colours() <= 4 || s.width == 16 {
                assert_eq!(vals, (0..g.colours()).collect::<Vec<_>>(), "{tag}");
            }
            // Le programme tient sous l'écran avec l'organisation choisie.
            let e = ElectronExample {
                memory,
                graphics: g,
                data: "x",
                palette: ula_palette(g, &codes(&p)),
                pattern: electron_pattern(g),
                positions: &pos,
            };
            let len = electron_example_binary(&e, &frame_bytes(&p).unwrap()).len();
            assert!(len <= usize::from(memory.end(g) - memory.org()), "{tag}");
            if tag == "sw-mode1-grand" {
                assert!(len > usize::from(Memory::Plus3.end(g) - Memory::Plus3.org()));
            }
        }
    }

    #[test]
    fn edge_positions_refuse_the_last_two() {
        for mode in ["sw-mode1", "sw-mode2", "sw-mode4"] {
            let g = graphics_of(mode).unwrap();
            let pos = edge_positions(g, 13, 11);
            let p = project(mode, Size::new(13, 11), None, case_odd(g.colours())).unwrap();
            let bytes = frame_bytes(&p).unwrap();
            let mut screen = Screen::filled(g, electron_pattern(g));
            let drawn: Vec<bool> = pos
                .iter()
                .map(|&(x, y)| screen.draw(&bytes, u32::from(x), u32::from(y)).unwrap())
                .collect();
            assert_eq!(
                drawn,
                vec![true, true, true, true, true, false, false],
                "{mode}"
            );
        }
    }
}
