//! Vérification DAI : `dai-linear` + routine 8080 `dai_draw_masked` dans
//! **MAME** (pilote `dai`, ROM `dai.zip` fournie par l'utilisateur), modes
//! graphiques 528, 352, 176 et 88 points en 16 et 4 couleurs.
//!
//! Le programme d'exemple ([`dai_example_bin`], binaire brut pour `&1000`)
//! est assemblé par `sjasmplus --i8080` ; un script Lua, piloté par le temps
//! émulé, l'écrit en `&1000` au bout de 3 s, le relit et met le PC du 8080
//! (`:maincpu`) à `&1000` ; 2 s plus tard, `video:snapshot()` et sortie, sans
//! fenêtre (`-video none`). Vue native 1056×302 : les 4 lignes de chargement
//! des registres (en 88 points) occupent les lignes 0 à 3, l'image commence à
//! la ligne 4 ;
//! un point couvre 2 (528 points), 3, 6 ou 12 colonnes et une ligne d'image
//! 1, 2 ou 4 lignes
//! de la capture (répétition 0, 1, 3). Chaque pixel est comparé
//! **exactement** à la couleur de la palette de MAME (`dai_v.cpp`, reprise
//! par le profil).

use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::{DaiExample, dai_example_bin};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::dai::field_value;
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::dai::{PALETTE, layout};
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Script Lua de pilotage (MAME 0.264).
const RUN_LUA: &str = r#"-- sprite-verify : binaire 8080 injecté en &1000.
local f = assert(io.open(os.getenv("DAI_BIN"), "rb")); local code = f:read("*a"); f:close()
D = D or { B = tonumber(os.getenv("DAI_BOOT") or "3"), step = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if D.step == 0 and t >= D.B then
    for i = 1, #code do mem:write_u8(0x1000 + i - 1, code:byte(i)) end
    for i = 1, #code do
      if mem:read_u8(0x1000 + i - 1) ~= code:byte(i) then
        print("ERREUR relecture"); manager.machine:exit(); return
      end
    end
    cpu.state["PC"].value = 0x1000
    D.step = 1
  elseif D.step == 1 and t >= D.B + 2 then
    manager.machine.video:snapshot()
    manager.machine:exit()
  end
end)
"#;

/// Registres de test du mode 4 couleurs (autres que ceux du BASIC).
const REGISTERS: [u32; 4] = [1, 3, 12, 14];

/// Recherche de `dai.zip` (variable `DAI_ROMPATH`, `~/.mame/roms`,
/// `~/mame/roms`, `~/Téléchargements`, `~/Downloads`,
/// `/media/<utilisateur>/SHARE/bios/mame`) et copie dans le cache.
pub(crate) fn prepare_roms(cache: &Path) -> Result<PathBuf, String> {
    let roms = cache.join("roms");
    std::fs::create_dir_all(&roms).map_err(|e| e.to_string())?;
    if roms.join("dai.zip").exists() {
        return Ok(roms);
    }
    let home = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?);
    let mut dirs: Vec<PathBuf> = std::env::var("DAI_ROMPATH")
        .map(|p| vec![PathBuf::from(p)])
        .unwrap_or_default();
    dirs.extend([
        home.join(".mame/roms"),
        home.join("mame/roms"),
        home.join("Téléchargements"),
        home.join("Downloads"),
    ]);
    if let Some(user) = home.file_name() {
        dirs.push(Path::new("/media").join(user).join("SHARE/bios/mame"));
    }
    let src = dirs
        .iter()
        .map(|d| d.join("dai.zip"))
        .find(|p| p.exists())
        .ok_or("dai.zip introuvable (variable DAI_ROMPATH)")?;
    std::fs::copy(src, roms.join("dai.zip")).map_err(|e| e.to_string())?;
    Ok(roms)
}

/// Modes vérifiés.
const MODES: [&str; 8] = [
    "sw-528-16",
    "sw-528-4",
    "sw-352-16",
    "sw-352-4",
    "sw-176-16",
    "sw-176-4",
    "sw-88-16",
    "sw-88-4",
];

/// Projet de test d'un mode : 16 × 16 points, 2 couleurs par champ en
/// 16 couleurs, champs ou points transparents.
pub(crate) fn test_project(mode_id: &str) -> Result<Project, String> {
    let (_, mode) = find_mode("dai", mode_id).ok_or("profil absent")?;
    let l = layout(mode_id).ok_or("mode inconnu")?;
    let size = Size::new(16, 16);
    let mut pal = default_palette(mode);
    if !l.sixteen {
        for (e, &c) in pal.entries.iter_mut().zip(&REGISTERS) {
            *e = HwColor(c);
        }
    }
    let mut p =
        Project::new("verif-dai", "dai", mode_id, pal, size, 0).map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let field = pt.x / 8;
        let (v, hole) = if l.sixteen {
            let (a, b) = ((field * 5 + pt.y) as u32 % 16, (pt.y * 3 + 7) as u32 % 16);
            (
                if (pt.x + pt.y) % 3 == 0 { a } else { b },
                (field + pt.y) % 4 == 0,
            )
        } else {
            (((pt.x / 2 + pt.y) as u32) % 4, (pt.x + pt.y) % 5 == 0)
        };
        f.paint(pt, Ink::Color(v), Transparency::Mask);
        if hole {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

fn run_mode(dir: &Path, roms: &Path, mode_id: &str) -> Result<(bool, Vec<String>), String> {
    let (_, mode) = find_mode("dai", mode_id).ok_or("profil absent")?;
    let l = layout(mode_id).ok_or("mode inconnu")?;
    let project = test_project(mode_id)?;
    let size = project.sheets[0].sprites[0].size;
    let files =
        run_export(&project, "dai-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".dai"))
        .ok_or("pas de .dai")?
        .bytes;
    let fields = size.width / 8;
    let frame_len = (fields * size.height * 3) as usize;
    let frame_data = data.get(..frame_len).ok_or("données incomplètes")?;
    let tag = mode_id.trim_start_matches("sw-");
    let data_name = format!("{tag}.dai");
    std::fs::write(dir.join(&data_name), frame_data).map_err(|e| e.to_string())?;
    let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let mut registers = [0u8; 4];
    if !l.sixteen {
        for (r, c) in registers.iter_mut().zip(&ctx.codes) {
            *r = c.0 as u8;
        }
    }
    let fill = if l.sixteen {
        (0xA5, 0xC4)
    } else {
        (0x5A, 0x33)
    };
    let positions = [
        ((l.lines * 20 / 260) as u16, (l.fields * 3 / 44) as u8),
        ((l.lines * 101 / 260) as u16, (l.fields * 37 / 44) as u8),
    ];
    let bin = format!("verif-{tag}.bin");
    let asm = dai_example_bin(&DaiExample {
        data: &data_name,
        bin: &bin,
        line_fields: l.fields,
        lines: l.lines,
        mode_byte: l.mode_byte(),
        registers,
        fill,
        fields: fields as u8,
        height: size.height as u8,
        positions: &positions,
    });
    let asm_name = format!("verif-{tag}.asm");
    std::fs::write(dir.join(&asm_name), asm).map_err(|e| e.to_string())?;
    let out = Command::new("sjasmplus")
        .args(["--i8080", "--nologo", &asm_name])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }

    // Modèle des champs de l'image après le programme.
    let mut screen = vec![fill; (l.lines * l.fields) as usize];
    for &(row0, field0) in &positions {
        let mut i = 0;
        for row in 0..size.height {
            for c in 0..fields {
                let (m, h, lo) = (frame_data[i], frame_data[i + 1], frame_data[i + 2]);
                i += 3;
                let k = ((u32::from(row0) + row) * l.fields + u32::from(field0) + c) as usize;
                let (sh, sl) = screen[k];
                screen[k] = ((sh & m) | h, (sl & m) | lo);
            }
        }
    }
    let colour_at = |x: u32, y: u32| -> u32 {
        let (h, lo) = screen[(y * l.fields + x / 8) as usize];
        let v = field_value(h, lo, x % 8, l.sixteen);
        if l.sixteen {
            v
        } else {
            u32::from(registers[v as usize])
        }
    };

    // Exécution dans MAME (répertoires jetables, sans fenêtre).
    let run = dir.join(format!("mame-{tag}"));
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let lua = run.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let bin_path = std::path::absolute(dir.join(&bin)).map_err(|e| e.to_string())?;
    let status = crate::headless(&mut Command::new("timeout"))
        .args(["-k", "5", "120", "mame", "dai", "-noreadconfig", "-rompath"])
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
        .env("DAI_BIN", &bin_path)
        .env("DAI_BOOT", "3")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let cap = run.join("snap/dai/0000.png");
    let img = decode_png(
        &std::fs::read(&cap).map_err(|e| format!("capture MAME absente ({e}, {status})"))?,
    )
    .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (1056, 302) {
        return Err(format!(
            "capture MAME de {}×{} au lieu de 1056×302",
            img.size.width, img.size.height
        ));
    }
    let width = 8 * l.fields;
    let (pw, ph) = (1056 / width, u32::from(l.repeat) + 1);
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..l.lines {
        for x in 0..width {
            let want = colour_at(x, y);
            let rgb = PALETTE[want as usize].rgb;
            let got = img.get(x * pw + pw / 2, 4 + y * ph);
            if got.map(|c| (c.r, c.g, c.b)) != Some((rgb.r, rgb.g, rgb.b)) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got.map(|c| (c.r, c.g, c.b))));
            }
        }
    }
    let mut details = vec![
        format!(
            "{mode_id} : sprite 16×16 masqué, positions (ligne, champ) {positions:?}{}",
            if l.sixteen {
                String::new()
            } else {
                format!(", registres {registers:?}")
            }
        ),
        format!(
            "  écran MAME ↔ attendu ({width}×{}) : {mismatches} pixel(s) différent(s)",
            l.lines
        ),
    ];
    if let Some(f) = first {
        details.push(format!(
            "  premier écart (x, y, couleur attendue, capturé) : {f:?}"
        ));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification DAI (6 modes graphiques).
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    if !crate::has("sjasmplus") {
        return Err("outil manquant : sjasmplus".into());
    }
    let dir = work_dir("dai")?;
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verify-cache/dai");
    let roms = std::path::absolute(prepare_roms(&cache)?).map_err(|e| e.to_string())?;
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut ok = true;
    let mut details = vec![format!("émulateur : MAME {version}, pilote dai")];
    for mode_id in MODES {
        let (good, d) = run_mode(&dir, &roms, mode_id)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "dai",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_projects_are_compliant() {
        for m in super::MODES {
            let p = super::test_project(m).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{m} : {r:?}");
        }
    }
}
