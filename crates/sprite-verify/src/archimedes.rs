//! Vérification Acorn Archimedes : `archimedes-sprite` + routine ARM2
//! `arc_draw_masked` dans **MAME** (`aa310`, RISC OS 3.10).
//!
//! Méthode (établie par un essai, voir `verification.md`) : MAME est lancé
//! dans l'affichage Xephyr isolé avec `-noreadconfig` et des répertoires
//! jetables (rien n'est écrit dans `~/.mame`) ; `-str 120` supprime l'écran
//! d'avertissement « THIS SYSTEM DOESN'T WORK » qui bloquerait le script.
//! Un script Lua (`-autoboot_script`), piloté par le temps émulé : après le
//! démarrage du bureau (25 s), F12 ouvre la ligne de commande ; le binaire
//! (programme d'exemple assemblé par vasm pour `&8000`) est écrit en mémoire
//! puis relu ; `Go 8000` est tapé ; 4 s plus tard, `video:snapshot()` et
//! sortie. La capture native (sans correction d'aspect) contient l'écran
//! centré horizontalement, 16 lignes sous le haut (mode 9/13 : 416×289,
//! mode 12 : 832×289).

use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{ArcExample, arc_example};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::archimedes::MODE13_PALETTE;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Script Lua de pilotage (MAME 0.264).
const RUN_LUA: &str = r#"-- sprite-verify : exécution d'un binaire à &8000 sous RISC OS 3.10.
local f = assert(io.open(os.getenv("ARC_BIN"), "rb")); local code = f:read("*a"); f:close()
ARC = ARC or { B = tonumber(os.getenv("ARC_BOOT") or "25"), step = 0 }
local mem = manager.machine.devices[":maincpu"].spaces["program"]
local nk = manager.machine.natkeyboard
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if ARC.step == 0 and t >= ARC.B then
    nk:post_coded("{F12}")
    ARC.step = 1
  elseif ARC.step == 1 and t >= ARC.B + 2 then
    for i = 1, #code do mem:write_u8(0x8000 + i - 1, code:byte(i)) end
    for i = 1, #code do
      if mem:read_u8(0x8000 + i - 1) ~= code:byte(i) then
        print("ERREUR relecture"); manager.machine:exit(); return
      end
    end
    nk:post("Go 8000\n")
    ARC.step = 2
  elseif ARC.step == 2 and t >= ARC.B + 6 then
    manager.machine.video:snapshot()
    manager.machine:exit()
  end
end)
"#;

const MODE_PALETTE: [u32; 16] = [
    0x000, 0xF00, 0x0F0, 0x00F, 0xFF0, 0x0FF, 0xF0F, 0xFFF, 0x842, 0x248, 0x4A6, 0xC37, 0x7C3,
    0x37C, 0x951, 0x195,
];

/// Recherche des ROM `aa310.zip` et `archimedes_keyboard.zip` (variable
/// `ARC_ROMPATH`, `~/.mame/roms`, `~/mame/roms`, `~/Téléchargements`) et
/// copie dans le cache.
fn prepare_roms(cache: &Path) -> Result<PathBuf, String> {
    let roms = cache.join("roms");
    std::fs::create_dir_all(&roms).map_err(|e| e.to_string())?;
    let home = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?);
    let mut dirs: Vec<PathBuf> = std::env::var("ARC_ROMPATH")
        .map(|p| vec![PathBuf::from(p)])
        .unwrap_or_default();
    dirs.extend([
        home.join(".mame/roms"),
        home.join("mame/roms"),
        home.join("Téléchargements"),
        home.join("Downloads"),
    ]);
    for name in ["aa310.zip", "archimedes_keyboard.zip"] {
        if roms.join(name).exists() {
            continue;
        }
        let src = dirs
            .iter()
            .map(|d| d.join(name))
            .find(|p| p.exists())
            .ok_or_else(|| format!("{name} introuvable (variable ARC_ROMPATH)"))?;
        std::fs::copy(src, roms.join(name)).map_err(|e| e.to_string())?;
    }
    Ok(roms)
}

/// vasm ARM : variable `VASMARM`, `PATH`, puis `~/Logiciels/vbcc/bin`.
fn find_vasm() -> Option<String> {
    if let Ok(p) = std::env::var("VASMARM") {
        return Some(p);
    }
    if crate::has("vasmarm_std") {
        return Some("vasmarm_std".into());
    }
    let p = Path::new(&std::env::var("HOME").ok()?).join("Logiciels/vbcc/bin/vasmarm_std");
    p.exists().then(|| p.display().to_string())
}

/// Projet de test d'un mode.
fn test_project(mode_id: &str) -> Result<Project, String> {
    let (_, mode) = find_mode("archimedes", mode_id).ok_or("profil absent")?;
    let eight = mode_id == "sw-mode13";
    let mut pal = default_palette(mode);
    if !eight {
        for (i, e) in pal.entries.iter_mut().enumerate() {
            *e = HwColor(MODE_PALETTE[i]);
        }
    }
    let size = Size::new(24, 16);
    let mut p = Project::new("verif-arc", "archimedes", mode_id, pal, size, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let v = if eight {
            ((pt.x * 7 + pt.y * 13) % 256) as u32
        } else {
            ((pt.x + pt.y * 3) % 16) as u32
        };
        f.paint(pt, Ink::Color(v), Transparency::Mask);
        if (pt.x * 2 + pt.y) % 7 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

fn run_mode(
    dir: &Path,
    roms: &Path,
    vasm: &str,
    mode_id: &str,
) -> Result<(bool, Vec<String>), String> {
    let (n, eight, line): (u8, bool, usize) = match mode_id {
        "sw-mode9" => (9, false, 160),
        "sw-mode12" => (12, false, 320),
        _ => (13, true, 320),
    };
    let width = if n == 12 { 640 } else { 320 };
    let project = test_project(mode_id)?;
    let files = run_export(&project, "archimedes-sprite", &ExportScope::Project)
        .map_err(|e| e.to_string())?;
    let data = files
        .iter()
        .find(|f| f.name.ends_with(".arc"))
        .ok_or("pas de .arc")?
        .bytes
        .clone();
    let pal = files
        .iter()
        .find(|f| f.name.ends_with(".pal"))
        .map(|f| f.bytes.clone());
    let tag = format!("mode{n}");
    std::fs::write(dir.join(format!("{tag}.arc")), &data).map_err(|e| e.to_string())?;
    let size = project.sheets[0].sprites[0].size;
    let wb = if eight {
        size.width as usize
    } else {
        size.width as usize / 2
    };
    let h = size.height as usize;
    let positions: [(u32, u32); 3] = [(0, 0), (77, 37), (240, (line - wb) as u32)];
    let fill: u32 = 0x1E2D_3C4B;
    let src = arc_example(&ArcExample {
        mode: n,
        data: &format!("{tag}.arc"),
        palette: pal.as_deref(),
        width_bytes: wb as u16,
        height: h as u16,
        line_length: line as u32,
        fill,
        positions: &positions,
    });
    std::fs::write(dir.join(format!("{tag}.s")), src).map_err(|e| e.to_string())?;
    let out = Command::new(vasm)
        .args([
            "-quiet",
            "-m2",
            "-Fbin",
            "-o",
            &format!("{tag}.bin"),
            &format!("{tag}.s"),
        ])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }

    // Modèle de la mémoire écran (mots petits-boutiens) puis des pixels.
    let fb = fill.to_le_bytes();
    let mut mem: Vec<u8> = (0..line * 256).map(|i| fb[i % 4]).collect();
    for &(y0, xb0) in &positions {
        for r in 0..h {
            for c in 0..wb {
                let (m, d) = (data[(r * wb + c) * 2], data[(r * wb + c) * 2 + 1]);
                let a = (y0 as usize + r) * line + xb0 as usize + c;
                mem[a] = (mem[a] & m) | d;
            }
        }
    }
    let codes = &project.palettes[0].entries;
    let rgb = |x: usize, y: usize| -> Rgba8 {
        if eight {
            MODE13_PALETTE[mem[y * line + x] as usize].rgb
        } else {
            let b = mem[y * line + x / 2];
            let v = if x.is_multiple_of(2) { b & 15 } else { b >> 4 };
            let c = codes.get(v as usize).map_or(0, |c| c.0);
            Rgba8::rgb(
                ((c >> 8 & 15) * 17) as u8,
                ((c >> 4 & 15) * 17) as u8,
                ((c & 15) * 17) as u8,
            )
        }
    };

    // MAME dans l'affichage isolé, répertoires jetables.
    let run = dir.join(format!("mame-{tag}"));
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let lua = run.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let bin = std::path::absolute(dir.join(format!("{tag}.bin"))).map_err(|e| e.to_string())?;
    let status = crate::capture::on_display("timeout")?
        .args([
            "-k",
            "5",
            "150",
            "mame",
            "aa310",
            "-bios",
            "310",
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
            "-window",
            "-nomaximize",
            "-video",
            "soft",
            "-sound",
            "none",
            "-skip_gameinfo",
            "-nothrottle",
            "-str",
            "120",
        ])
        .arg("-autoboot_script")
        .arg(&lua)
        .args(["-autoboot_delay", "0"])
        .env("ARC_BIN", &bin)
        .env("ARC_BOOT", "25")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let cap = run.join("snap/aa310/0000.png");
    let img = decode_png(
        &std::fs::read(&cap).map_err(|e| format!("capture MAME absente ({e}, {status})"))?,
    )
    .map_err(|e| e.to_string())?;
    let ox = (img.size.width as usize).saturating_sub(width) / 2;
    let oy = 16usize;
    let (mut mismatches, mut first) = (0, None);
    for y in 0..256usize {
        for x in 0..width {
            let want = rgb(x, y);
            let got = img
                .get((ox + x) as u32, (oy + y) as u32)
                .unwrap_or(Rgba8::BLACK);
            if want.r.abs_diff(got.r) > 3
                || want.g.abs_diff(got.g) > 3
                || want.b.abs_diff(got.b) > 3
            {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![
        format!(
            "mode {n} : sprite {}×{} masqué, positions (ligne, octet) {positions:?}{}",
            size.width,
            size.height,
            if eight {
                ", palette par défaut"
            } else {
                ", palette VDU 19 personnalisée"
            }
        ),
        format!(
            "  capture MAME {}×{} (écran en ({ox}, {oy}))",
            img.size.width, img.size.height
        ),
        format!("  écran MAME ↔ attendu ({width}×256) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification Archimedes (modes 9, 12, 13).
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let vasm = find_vasm().ok_or("vasmarm_std introuvable (variable VASMARM)")?;
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verify-cache/archimedes");
    let roms = std::path::absolute(prepare_roms(&cache)?).map_err(|e| e.to_string())?;
    let dir = work_dir("archimedes")?;
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut ok = true;
    let mut details = vec![format!("émulateur : MAME {version}, aa310, RISC OS 3.10")];
    for mode in ["sw-mode9", "sw-mode12", "sw-mode13"] {
        let (good, d) = run_mode(&dir, &roms, &vasm, mode)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "archimedes",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        for m in ["sw-mode9", "sw-mode12", "sw-mode13"] {
            let p = test_project(m).unwrap();
            assert!(
                !sprite_hardware::validate::validate_project(&p).has_errors(),
                "{m}"
            );
        }
    }
}
