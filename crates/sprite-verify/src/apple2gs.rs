//! Vérification Apple IIGS : `gs-shr` + routine 65816 `gs_draw_masked` dans
//! **MAME** (pilotes `apple2gs`, ROM 03, et `apple2gsr1`, ROM 01 ; romset
//! `apple2gs.zip` et `apple2gs.chr` fournis par l'utilisateur), super haute
//! résolution 320×200.
//!
//! Le programme d'exemple ([`gs_example`], binaire brut pour `$00:2000`) est
//! assemblé par `ca65` et lié par `ld65` ; un script Lua, piloté par le temps
//! émulé, l'écrit en `$00:2000` au bout de 4 s, le relit, met la banque de
//! programme du 65816 à 0 et le PC à `$2000` ; 2 s plus tard,
//! `video:snapshot()` et sortie, sans fenêtre (`-video none`). Vue native
//! 704×231 : image de 640×200 en (32, 16), un point du mode 320 couvre
//! 2 colonnes. Chaque point est comparé **exactement** à la couleur MAME de
//! l'index attendu (composantes de 4 bits × 17).

use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{GS_LD65_CFG, GsExample, gs_example};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Script Lua de pilotage (MAME 0.264).
const RUN_LUA: &str = r#"-- sprite-verify : binaire 65816 injecté en $00:2000.
local f = assert(io.open(os.getenv("GS_BIN"), "rb")); local code = f:read("*a"); f:close()
G = G or { B = tonumber(os.getenv("GS_BOOT") or "4"), step = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if G.step == 0 and t >= G.B then
    for i = 1, #code do mem:write_u8(0x2000 + i - 1, code:byte(i)) end
    for i = 1, #code do
      if mem:read_u8(0x2000 + i - 1) ~= code:byte(i) then
        print("ERREUR relecture"); manager.machine:exit(); return
      end
    end
    cpu.state["PB"].value = 0
    cpu.state["PC"].value = 0x002000
    G.step = 1
  elseif G.step == 1 and t >= G.B + 2 then
    manager.machine.video:snapshot()
    manager.machine:exit()
  end
end)
"#;

/// Pilotes vérifiés (ROM 03, ROM 01).
const DRIVERS: [&str; 2] = ["apple2gs", "apple2gsr1"];
/// Taille du sprite de test.
const SIZE: Size = Size::new(24, 16);
/// Positions de test (ligne, colonne d'octet).
const POSITIONS: [(u16, u16); 3] = [(10, 3), (95, 70), (184, 148)];
/// Mot de fond (octets `$5A`, `$3C` en mémoire : index 5, 10, 3, 12).
const FILL: u16 = 0x3C5A;
/// Origine de l'image dans la capture native.
const ORIGIN: (u32, u32) = (32, 16);

/// Répertoires où chercher les ROM Apple : variable `APPLE_ROMPATH`,
/// `~/Emulations/Apple`, `~/.mame/roms`, `~/mame/roms`, `~/Téléchargements`,
/// `~/Downloads`, `/media/<utilisateur>/SHARE/bios/mame`.
pub fn apple_rom_dirs() -> Result<Vec<PathBuf>, String> {
    let home = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?);
    let mut dirs: Vec<PathBuf> = std::env::var("APPLE_ROMPATH")
        .map(|p| vec![PathBuf::from(p)])
        .unwrap_or_default();
    dirs.extend([
        home.join("Emulations/Apple"),
        home.join(".mame/roms"),
        home.join("mame/roms"),
        home.join("Téléchargements"),
        home.join("Downloads"),
    ]);
    if let Some(user) = home.file_name() {
        dirs.push(Path::new("/media").join(user).join("SHARE/bios/mame"));
    }
    Ok(dirs)
}

/// Prépare le cache des ROM : `apple2gs.zip` et `apple2gs.chr` (ROM de
/// caractères, absente du zip de l'utilisateur), rangée dans `apple2gs/`
/// où MAME la cherche.
fn prepare_roms(cache: &Path) -> Result<PathBuf, String> {
    let roms = cache.join("roms");
    std::fs::create_dir_all(roms.join("apple2gs")).map_err(|e| e.to_string())?;
    let dirs = apple_rom_dirs()?;
    let find = |name: &str| dirs.iter().map(|d| d.join(name)).find(|p| p.exists());
    if !roms.join("apple2gs.zip").exists() {
        let zip =
            find("apple2gs.zip").ok_or("apple2gs.zip introuvable (variable APPLE_ROMPATH)")?;
        std::fs::copy(zip, roms.join("apple2gs.zip")).map_err(|e| e.to_string())?;
    }
    let chr = roms.join("apple2gs/apple2gs.chr");
    if !chr.exists()
        && let Some(src) = find("apple2gs.chr").or_else(|| find("apple2gs/apple2gs.chr"))
    {
        std::fs::copy(src, chr).map_err(|e| e.to_string())?;
    }
    Ok(roms)
}

/// Projet de test : 16 couleurs distinctes, points transparents.
fn test_project() -> Result<Project, String> {
    let (_, mode) = find_mode("apple2gs", "sw-shr320").ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    for (i, e) in pal.entries.iter_mut().enumerate() {
        let k = i as u32;
        *e = HwColor(((k * 7 + 3) % 16) << 8 | ((k * 11 + 5) % 16) << 4 | ((k * 13 + 1) % 16));
    }
    let mut p = Project::new("verif-iigs", "apple2gs", "sw-shr320", pal, SIZE, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in SIZE.rect().points() {
        f.paint(
            pt,
            Ink::Color(((pt.x * 3 + pt.y * 5) % 16) as u32),
            Transparency::Mask,
        );
        if (pt.x + 2 * pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Couleur affichée par MAME pour un code `$0RGB` (4 bits × 17).
fn mame_rgb(code: u32) -> Rgba8 {
    let c = |s: u32| ((code >> s & 15) * 17) as u8;
    Rgba8::rgb(c(8), c(4), c(0))
}

fn run_driver(
    dir: &Path,
    roms: &Path,
    driver: &str,
    bin: &Path,
    screen: &[u8],
    codes: &[u32],
) -> Result<(bool, Vec<String>), String> {
    let run = dir.join(format!("mame-{driver}"));
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let lua = run.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(run.join(format!("snap/{driver}/0000.png")));
    let status = Command::new("timeout")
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
        .arg("-autoboot_script")
        .arg(&lua)
        .args(["-autoboot_delay", "0"])
        .env("GS_BIN", bin)
        .env("GS_BOOT", "4")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let cap = run.join(format!("snap/{driver}/0000.png"));
    let img = decode_png(
        &std::fs::read(&cap).map_err(|e| format!("capture MAME absente ({e}, {status})"))?,
    )
    .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (704, 231) {
        return Err(format!(
            "capture MAME de {}×{} au lieu de 704×231",
            img.size.width, img.size.height
        ));
    }
    let (mut mismatches, mut first) = (0, None);
    for y in 0..200u32 {
        for x in 0..320u32 {
            let b = screen[(y * 160 + x / 2) as usize];
            let index = if x % 2 == 0 { b >> 4 } else { b & 15 };
            let want = mame_rgb(codes[index as usize]);
            let bad = (0..2).any(|k| {
                img.get(ORIGIN.0 + 2 * x + k, ORIGIN.1 + y)
                    .map(|c| (c.r, c.g, c.b))
                    != Some((want.r, want.g, want.b))
            });
            if bad {
                mismatches += 1;
                first.get_or_insert((x, y, index, img.get(ORIGIN.0 + 2 * x, ORIGIN.1 + y)));
            }
        }
    }
    let mut details = vec![format!(
        "  {driver} : écran MAME ↔ attendu (320×200) : {mismatches} point(s) différent(s)"
    )];
    if let Some(f) = first {
        details.push(format!(
            "  premier écart (x, y, index attendu, capturé) : {f:?}"
        ));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification de l'Apple IIGS (super haute résolution 320).
pub fn run() -> Result<Outcome, String> {
    for tool in ["mame", "ca65", "ld65"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let dir = work_dir("apple2gs")?;
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verify-cache/apple2gs");
    let roms = std::path::absolute(prepare_roms(&cache)?).map_err(|e| e.to_string())?;
    let project = test_project()?;
    let files = run_export(&project, "gs-shr", &ExportScope::Project).map_err(|e| e.to_string())?;
    let get = |ext: &str| {
        files
            .iter()
            .find(|f| f.name.ends_with(ext))
            .map(|f| f.bytes.clone())
            .ok_or(format!("pas de {ext}"))
    };
    let (data, pal) = (get(".gss")?, get(".pal")?);
    std::fs::write(dir.join("sprite.gss"), &data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("sprite.pal"), &pal).map_err(|e| e.to_string())?;
    let wb = SIZE.width / 2;
    let example = GsExample {
        data: "sprite.gss",
        palette: "sprite.pal",
        fill: FILL,
        width_bytes: wb as u16,
        height: SIZE.height as u16,
        positions: &POSITIONS,
    };
    let frame_len = example.frame_len() as usize;
    std::fs::write(dir.join("verif.s"), gs_example(&example)).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("verif.cfg"), GS_LD65_CFG).map_err(|e| e.to_string())?;
    for (tool, args) in [
        ("ca65", vec!["-o", "verif.o", "verif.s"]),
        (
            "ld65",
            vec!["-C", "verif.cfg", "-o", "verif.bin", "verif.o"],
        ),
    ] {
        let out = Command::new(tool)
            .args(&args)
            .current_dir(&dir)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!(
                "{tool} : {}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }
    let bin = std::path::absolute(dir.join("verif.bin")).map_err(|e| e.to_string())?;

    // Modèle de l'écran (32 000 octets en $E1:2000).
    let mut screen: Vec<u8> = (0..32000)
        .map(|i| {
            if i % 2 == 0 {
                FILL as u8
            } else {
                (FILL >> 8) as u8
            }
        })
        .collect();
    let frame = data.get(..frame_len).ok_or("données incomplètes")?;
    for &(y0, c0) in &POSITIONS {
        for (i, pair) in frame.chunks_exact(2).enumerate() {
            let (row, c) = (i as u32 / wb, i as u32 % wb);
            let a = ((u32::from(y0) + row) * 160 + u32::from(c0) + c) as usize;
            screen[a] = (screen[a] & pair[0]) | pair[1];
        }
    }
    let codes: Vec<u32> = pal
        .chunks_exact(2)
        .map(|w| u32::from(u16::from_le_bytes([w[0], w[1]])))
        .collect();

    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut ok = true;
    let mut details = vec![
        format!("émulateur : MAME {version}"),
        format!(
            "sw-shr320 : sprite {}×{} masqué, 16 couleurs de test, positions (ligne, octet) {POSITIONS:?}, fond ${FILL:04X}",
            SIZE.width, SIZE.height
        ),
    ];
    for driver in DRIVERS {
        let (good, d) = run_driver(&dir, &roms, driver, &bin, &screen, &codes)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "apple2gs",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_is_compliant() {
        let p = test_project().unwrap();
        assert!(!sprite_hardware::validate::validate_project(&p).has_errors());
    }

    #[test]
    fn mame_colours() {
        assert_eq!(mame_rgb(0xF70), Rgba8::rgb(255, 119, 0));
    }
}
