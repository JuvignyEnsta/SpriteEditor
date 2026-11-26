//! Vérification Apple //e : `a2-hgr` + routine 6502 `a2_draw_masked` dans
//! **MAME** (pilote `apple2e`, romset `apple2e.zip` de l'utilisateur, slots 4
//! et 6 vides), haute résolution page 1.
//!
//! Le programme d'exemple ([`a2_example`], binaire brut pour `$6000`) est
//! assemblé par `vasm6502_oldstyle` ; un script Lua l'écrit en `$6000` au bout
//! de 2 s, le relit et met le PC à `$6000` ; 1 s plus tard,
//! `video:snapshot()` et sortie (`-video none`). Vue native 560×192 : un
//! point de l'écran couvre 2 colonnes.
//!
//! Les couleurs d'un moniteur couleur naissent du signal NTSC et dépendent
//! des points voisins : le modèle de l'écran (mémoire attendue) est rendu par
//! une **copie de l'algorithme de MAME 0.264** (`apple2video.cpp` :
//! `double_7_bits`, décalage du bit 7, `render_line_artifact_color` avec
//! `artifact_color_lut[0]`, réglage par défaut « Pixel-run (B&W bias) ») et
//! sa palette, puis comparé **exactement** à la capture. Ce contrôle établit
//! que la mémoire écrite par le programme est celle qu'attend le modèle, et
//! que les couleurs perçues sont celles de MAME, pas celles d'un téléviseur.

use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::{A2Example, a2_example};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::apple2::{PALETTE, hgr_line_address};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Script Lua de pilotage (MAME 0.264).
const RUN_LUA: &str = r#"-- sprite-verify : binaire 6502 injecté en $6000.
local f = assert(io.open(os.getenv("A2_BIN"), "rb")); local code = f:read("*a"); f:close()
A = A or { B = tonumber(os.getenv("A2_BOOT") or "2"), step = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if A.step == 0 and t >= A.B then
    for i = 1, #code do mem:write_u8(0x6000 + i - 1, code:byte(i)) end
    for i = 1, #code do
      if mem:read_u8(0x6000 + i - 1) ~= code:byte(i) then
        print("ERREUR relecture"); manager.machine:exit(); return
      end
    end
    cpu.state["PC"].value = 0x6000
    A.step = 1
  elseif A.step == 1 and t >= A.B + 1 then
    manager.machine.video:snapshot()
    manager.machine:exit()
  end
end)
"#;

/// Taille du sprite de test (4 octets de large).
const SIZE: Size = Size::new(14, 16);
/// Positions de test (ligne, colonne d'octet paire).
const POSITIONS: [(u8, u8); 3] = [(10, 2), (90, 20), (176, 36)];
/// Octets de fond (colonnes paires, impaires) : bit 7 à 1, pour vérifier
/// qu'il est conservé dans les octets noirs et blancs du sprite.
const FILL: (u8, u8) = (0xAA, 0xD5);

/// Palette de MAME (`apple2_palette`).
const MAME_PALETTE: [(u8, u8, u8); 16] = [
    (0x00, 0x00, 0x00),
    (0xa7, 0x0b, 0x40),
    (0x40, 0x1c, 0xf7),
    (0xe6, 0x28, 0xff),
    (0x00, 0x74, 0x40),
    (0x80, 0x80, 0x80),
    (0x19, 0x90, 0xff),
    (0xbf, 0x9c, 0xff),
    (0x40, 0x63, 0x00),
    (0xe6, 0x6f, 0x00),
    (0x80, 0x80, 0x80),
    (0xff, 0x8b, 0xbf),
    (0x19, 0xd7, 0x00),
    (0xbf, 0xe3, 0x08),
    (0x58, 0xf4, 0xbf),
    (0xff, 0xff, 0xff),
];

/// `artifact_color_lut[0]` de MAME 0.264 (« Pixel-run, B&W bias »).
const LUT: [u8; 128] = [
    0x00, 0x00, 0x00, 0x00, 0x88, 0x00, 0x00, 0x00, 0x11, 0x11, 0x55, 0x11, 0x99, 0x99, 0xdd, 0xff,
    0x22, 0x22, 0x66, 0x66, 0xaa, 0xaa, 0xee, 0xee, 0x33, 0x33, 0x33, 0x33, 0xbb, 0xbb, 0xff, 0xff,
    0x00, 0x00, 0x44, 0x44, 0xcc, 0xcc, 0xcc, 0xcc, 0x55, 0x55, 0x55, 0x55, 0x99, 0x99, 0xdd, 0xff,
    0x00, 0x22, 0x66, 0x66, 0xee, 0xaa, 0xee, 0xee, 0x77, 0x77, 0x77, 0x77, 0xff, 0xff, 0xff, 0xff,
    0x00, 0x00, 0x00, 0x00, 0x88, 0x88, 0x88, 0x88, 0x11, 0x11, 0x55, 0x11, 0x99, 0x99, 0xdd, 0xff,
    0x00, 0x22, 0x66, 0x66, 0xaa, 0xaa, 0xaa, 0xaa, 0x33, 0x33, 0x33, 0x33, 0xbb, 0xbb, 0xff, 0xff,
    0x00, 0x00, 0x44, 0x44, 0xcc, 0xcc, 0xcc, 0xcc, 0x11, 0x11, 0x55, 0x55, 0x99, 0x99, 0xdd, 0xdd,
    0x00, 0x22, 0x66, 0x66, 0xee, 0xaa, 0xee, 0xee, 0xff, 0xff, 0xff, 0x77, 0xff, 0xff, 0xff, 0xff,
];

/// `double_7_bits` : chaque bit `k` de `i` devient les bits `2k` et `2k + 1`.
fn double7(i: u8) -> u32 {
    (0..7).fold(0, |a, k| a | (u32::from(i >> k & 1) * (3 << (2 * k))))
}

/// `rotl4b` de MAME : rotation à gauche sur 4 bits (bits 4–6 = copie).
fn rotl4b(n: u32, count: u32) -> u32 {
    (n >> (count.wrapping_neg() & 3)) & 0x0f
}

/// Rendu d'une ligne de 40 octets en 560 index de palette (MAME `hgr_update`
/// puis `render_line_artifact_color`).
fn render_row(bytes: &[u8]) -> Vec<u8> {
    let mut words = [0u32; 40];
    let mut last = 0;
    for (col, &b) in bytes.iter().enumerate().take(40) {
        let mut word = double7(b & 0x7f);
        if b & 0x80 != 0 {
            word = (word * 2 + last) & 0x3fff;
        }
        words[col] = word;
        last = word >> 13;
    }
    let mut out = vec![0u8; 560];
    let mut w = words[0] << 3;
    for col in 0..40 {
        if col + 1 < 40 {
            w += words[col + 1] << 17;
        }
        for b in 0..14 {
            let x = col * 14 + b;
            out[x] = rotl4b(u32::from(LUT[(w & 0x7f) as usize]), x as u32) as u8;
            w >>= 1;
        }
    }
    out
}

/// Recherche de `apple2e.zip` (mêmes répertoires que pour le IIGS) et copie
/// dans le cache.
fn prepare_roms(cache: &Path) -> Result<PathBuf, String> {
    let roms = cache.join("roms");
    std::fs::create_dir_all(&roms).map_err(|e| e.to_string())?;
    if !roms.join("apple2e.zip").exists() {
        let src = crate::apple2gs::apple_rom_dirs()?
            .iter()
            .map(|d| d.join("apple2e.zip"))
            .find(|p| p.exists())
            .ok_or("apple2e.zip introuvable (variable APPLE_ROMPATH)")?;
        std::fs::copy(src, roms.join("apple2e.zip")).map_err(|e| e.to_string())?;
    }
    Ok(roms)
}

/// Projet de test : les 6 couleurs, un groupe par ligne (violet/vert sur les
/// lignes paires, bleu/orange sur les impaires), points transparents.
fn test_project() -> Result<Project, String> {
    let (_, mode) = find_mode("apple2e", "sw-hgr").ok_or("profil absent")?;
    let mut p = Project::new(
        "verif-a2",
        "apple2e",
        "sw-hgr",
        default_palette(mode),
        SIZE,
        0,
    )
    .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in SIZE.rect().points() {
        let group: [u32; 4] = if pt.y % 2 == 0 {
            [0, 5, 1, 2]
        } else {
            [0, 5, 3, 4]
        };
        f.paint(
            pt,
            Ink::Color(group[((pt.x + pt.y / 2) % 4) as usize]),
            Transparency::Mask,
        );
        if (pt.x * 3 + pt.y) % 7 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Exécute la vérification de l'Apple //e (haute résolution).
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let vasm = {
        let p = Path::new(&std::env::var("HOME").map_err(|e| e.to_string())?)
            .join("Logiciels/vbcc/bin/vasm6502_oldstyle");
        if crate::has("vasm6502_oldstyle") {
            "vasm6502_oldstyle".to_owned()
        } else if p.exists() {
            p.display().to_string()
        } else {
            return Err("vasm6502_oldstyle introuvable".into());
        }
    };
    let dir = work_dir("apple2")?;
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verify-cache/apple2");
    let roms = std::path::absolute(prepare_roms(&cache)?).map_err(|e| e.to_string())?;
    let project = test_project()?;
    let files = run_export(&project, "a2-hgr", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".a2h"))
        .ok_or("pas de .a2h")?
        .bytes;
    std::fs::write(dir.join("sprite.a2h"), data).map_err(|e| e.to_string())?;
    let wb = 2 * SIZE.width / 7;
    let example = A2Example {
        data: "sprite.a2h",
        fill: FILL,
        width_bytes: wb as u8,
        height: SIZE.height as u8,
        positions: &POSITIONS,
    };
    let frame_len = example.frame_len() as usize;
    std::fs::write(dir.join("verif.s"), a2_example(&example)).map_err(|e| e.to_string())?;
    let out = Command::new(&vasm)
        .args(["-quiet", "-Fbin", "-o", "verif.bin", "verif.s"])
        .current_dir(&dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }
    let bin = std::path::absolute(dir.join("verif.bin")).map_err(|e| e.to_string())?;

    // Modèle de la mémoire haute résolution ($2000–$3FFF).
    let mut mem: Vec<u8> = (0..8192)
        .map(|i| if i % 2 == 0 { FILL.0 } else { FILL.1 })
        .collect();
    let frame = data.get(..frame_len).ok_or("données incomplètes")?;
    for &(y0, c0) in &POSITIONS {
        for (row, line) in frame.chunks_exact(2 * wb as usize).enumerate() {
            let base =
                (hgr_line_address(u32::from(y0) + row as u32) - 0x2000) as usize + c0 as usize;
            for k in 0..wb as usize {
                mem[base + k] = (mem[base + k] & line[k]) | line[wb as usize + k];
            }
        }
    }

    // MAME.
    let run = dir.join("mame-apple2e");
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let lua = run.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(run.join("snap/apple2e/0000.png"));
    let status = Command::new("timeout")
        .args(["-k", "5", "120", "mame", "apple2e", "-sl4", "", "-sl6", ""])
        .args(["-noreadconfig", "-rompath"])
        .arg(&roms)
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
        .env("A2_BIN", &bin)
        .env("A2_BOOT", "2")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let cap = run.join("snap/apple2e/0000.png");
    let img = decode_png(
        &std::fs::read(&cap).map_err(|e| format!("capture MAME absente ({e}, {status})"))?,
    )
    .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (560, 192) {
        return Err(format!(
            "capture MAME de {}×{} au lieu de 560×192",
            img.size.width, img.size.height
        ));
    }
    let (mut mismatches, mut first) = (0, None);
    for y in 0..192u32 {
        let a = (hgr_line_address(y) - 0x2000) as usize;
        let row = render_row(&mem[a..a + 40]);
        for (x, &i) in row.iter().enumerate() {
            let (r, g, b) = MAME_PALETTE[i as usize];
            let got = img.get(x as u32, y).map(|c| (c.r, c.g, c.b));
            if got != Some((r, g, b)) {
                mismatches += 1;
                first.get_or_insert((x, y, i, got));
            }
        }
    }
    // Fidélité de l'affichage de l'éditeur : points opaques du sprite dont
    // les 4 colonnes capturées ont la couleur montrée par l'éditeur (les
    // autres sont des franges NTSC, aux transitions).
    let sprite = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let (mut faithful, mut opaque) = (0u32, 0u32);
    for &(y0, c0) in &POSITIONS {
        for pt in SIZE.rect().points() {
            if !sprite.is_opaque(pt, Transparency::Mask) {
                continue;
            }
            opaque += 1;
            let code = sprite.pixels.get(pt).unwrap_or(0);
            let want = PALETTE[code as usize].rgb;
            let x0 = (u32::from(c0) * 7 / 2 + pt.x as u32) * 4;
            let y = u32::from(y0) + pt.y as u32;
            if (0..4).all(|k| {
                img.get(x0 + k, y).map(|c| (c.r, c.g, c.b)) == Some((want.r, want.g, want.b))
            }) {
                faithful += 1;
            }
        }
    }
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![
        format!("émulateur : MAME {version}, pilote apple2e (slots 4 et 6 vides)"),
        format!(
            "sw-hgr : sprite {}×{} masqué (6 couleurs), positions (ligne, octet) {POSITIONS:?}, fond ${:02X}/${:02X}",
            SIZE.width, SIZE.height, FILL.0, FILL.1
        ),
        format!(
            "  écran MAME ↔ modèle rendu par l'algorithme de MAME (560×192) : {mismatches} colonne(s) différente(s)"
        ),
    ];
    if let Some(f) = first {
        details.push(format!(
            "  premier écart (x, y, index attendu, capturé) : {f:?}"
        ));
    }
    details.push(format!(
        "  points du sprite affichés dans la couleur de l'éditeur : {faithful} / {opaque} (les autres : franges NTSC aux transitions, information)"
    ));
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "apple2",
        ok: mismatches == 0,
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
    fn editor_colours_match_mame_inside_runs() {
        use sprite_core::{Frame, HwColor, Point};
        // Séries de 4 points logiques de chaque couleur d'un groupe (largeur
        // 140 = 40 octets), encodées par l'exporteur puis rendues par
        // l'algorithme de MAME : l'intérieur de chaque série (hors 1 point
        // à chaque bord) doit avoir la couleur annoncée par l'éditeur.
        let codes: Vec<HwColor> = (0..6).map(HwColor).collect();
        for runs in [[1u32, 2, 5, 0], [3, 4, 5, 0]] {
            let mut f = Frame::new(Size::new(140, 1), 0).unwrap();
            f.ensure_mask();
            for x in 0..140 {
                f.paint(
                    Point::new(x, 0),
                    Ink::Color(runs[(x as usize / 4) % 4]),
                    Transparency::Mask,
                );
            }
            let data = sprite_formats::native::apple2::encode_frame(&f, &codes, Transparency::Mask)
                .unwrap();
            let row = render_row(&data[40..80]);
            for x in 0..140usize {
                if x % 4 == 0 || x % 4 == 3 || !(4..136).contains(&x) {
                    continue;
                }
                let want = PALETTE[runs[(x / 4) % 4] as usize].rgb;
                for k in 0..4 {
                    let (r, g, b) = MAME_PALETTE[row[4 * x + k] as usize];
                    assert_eq!((r, g, b), (want.r, want.g, want.b), "{runs:?} point {x}");
                }
            }
        }
    }

    #[test]
    fn mame_rendering_basics() {
        // Octets $2A/$55 alternés (points impairs) : vert (index 12) au milieu.
        let row: Vec<u8> = (0..40)
            .map(|i| if i % 2 == 0 { 0x2A } else { 0x55 })
            .collect();
        let out = render_row(&row);
        assert!(out[20..540].iter().all(|&i| i == 12));
        assert_eq!(double7(0b101), 0b110011);
    }
}
