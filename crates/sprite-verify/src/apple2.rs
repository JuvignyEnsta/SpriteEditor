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
//! la **copie de l'algorithme de MAME 0.264** de
//! `sprite_hardware::profiles::apple2::ntsc_render_row` (`apple2video.cpp` :
//! `double_7_bits`, décalage du bit 7, `render_line_artifact_color` avec
//! `artifact_color_lut[0]`, réglage par défaut « Pixel-run (B&W bias) ») et
//! sa palette, puis comparé **exactement** à la capture. Ce contrôle établit
//! que la mémoire écrite par le programme est celle qu'attend le modèle, et
//! que les couleurs perçues sont celles de MAME, pas celles d'un téléviseur.
//!
//! Les modes basse et double basse résolution (`a2-lores`, blocs nets, sans
//! artefacts dans MAME) et double haute résolution (`a2-dhgr`, rendu par
//! [`ntsc_render_dhgr_row`], même algorithme en phase 80 colonnes) sont
//! vérifiés de la même façon, sur la page texte 1 ou la page haute
//! résolution 1 des mémoires principale et auxiliaire.

use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::{
    A2DhgrExample, A2Example, A2LoresExample, a2_dhgr_example, a2_example, a2_lores_example,
};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::apple2::{
    NTSC_PALETTE, PALETTE, hgr_line_address, ntsc_render_dhgr_row, ntsc_render_row,
    text_row_address,
};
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

/// Recherche de `apple2e.zip` (mêmes répertoires que pour le IIGS) et copie
/// dans le cache.
pub(crate) fn prepare_roms(cache: &Path) -> Result<PathBuf, String> {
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
pub(crate) fn test_project() -> Result<Project, String> {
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

/// Lance MAME (`apple2e`, slots 4 et 6 vides), injecte `bin` en `$6000`
/// et retourne la capture native 560×192.
fn mame_capture(
    dir: &Path,
    roms: &Path,
    tag: &str,
    bin: &Path,
) -> Result<sprite_render::Image, String> {
    let run = dir.join(format!("mame-{tag}"));
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let lua = run.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(run.join("snap/apple2e/0000.png"));
    let status = crate::headless(&mut Command::new("timeout"))
        .args(["-k", "5", "120", "mame", "apple2e", "-sl4", "", "-sl6", ""])
        .args(["-noreadconfig", "-rompath"])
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
        .env("A2_BIN", bin)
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
    Ok(img)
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

    let img = mame_capture(&dir, &roms, "hgr", &bin)?;
    let (mut mismatches, mut first) = (0, None);
    for y in 0..192u32 {
        let a = (hgr_line_address(y) - 0x2000) as usize;
        let row = ntsc_render_row(&mem[a..a + 40]);
        for (x, &i) in row.iter().enumerate() {
            let c = NTSC_PALETTE[i as usize];
            let (r, g, b) = (c.r, c.g, c.b);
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
    let mut ok = mismatches == 0;
    for mode_id in ["sw-lgr", "sw-dlgr"] {
        let (good, d) = run_lores(&dir, &roms, &vasm, mode_id)?;
        ok &= good;
        details.extend(d);
    }
    let (good, d) = run_dhgr(&dir, &roms, &vasm)?;
    ok &= good;
    details.extend(d);
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "apple2",
        ok,
        details,
    })
}

/// Positions de test basse résolution (rangée de texte, colonne d'octet).
const LORES_POSITIONS: [(u8, u8); 3] = [(2, 3), (12, 20), (21, 34)];

/// Projet de test basse résolution : les 16 couleurs, blocs transparents.
pub(crate) fn lores_project(mode_id: &str) -> Result<Project, String> {
    let (_, mode) = find_mode("apple2e", mode_id).ok_or("profil absent")?;
    let size = if mode_id == "sw-dlgr" {
        Size::new(8, 6)
    } else {
        Size::new(6, 6)
    };
    let mut p = Project::new(
        "verif-a2l",
        "apple2e",
        mode_id,
        default_palette(mode),
        size,
        0,
    )
    .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        f.paint(
            pt,
            Ink::Color(((pt.x * 5 + pt.y * 3) % 16) as u32),
            Transparency::Mask,
        );
        if (pt.x + 2 * pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Vérifie un mode basse résolution (LGR ou DLGR) : blocs nets, comparés
/// exactement (MAME : « Lores artifacts » désactivé, `lores_update`).
fn run_lores(
    dir: &Path,
    roms: &Path,
    vasm: &str,
    mode_id: &str,
) -> Result<(bool, Vec<String>), String> {
    let double = mode_id == "sw-dlgr";
    let tag = mode_id.trim_start_matches("sw-");
    let project = lores_project(mode_id)?;
    let size = project.sheets[0].sprites[0].size;
    let files =
        run_export(&project, "a2-lores", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".a2l"))
        .ok_or("pas de .a2l")?
        .bytes;
    let data_name = format!("sprite-{tag}.a2l");
    std::fs::write(dir.join(&data_name), data).map_err(|e| e.to_string())?;
    let wb = if double { size.width / 2 } else { size.width };
    let rows = size.height.div_ceil(2);
    let fill = (0x5A, 0x3C);
    let example = A2LoresExample {
        data: &data_name,
        double,
        fill,
        width_bytes: wb as u8,
        rows: rows as u8,
        positions: &LORES_POSITIONS,
    };
    let frame_len = example.frame_len() as usize;
    let src = format!("verif-{tag}.s");
    let bin_name = format!("verif-{tag}.bin");
    std::fs::write(dir.join(&src), a2_lores_example(&example)).map_err(|e| e.to_string())?;
    let out = Command::new(vasm)
        .args(["-quiet", "-Fbin", "-o", &bin_name, &src])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }
    let bin = std::path::absolute(dir.join(&bin_name)).map_err(|e| e.to_string())?;

    // Modèle des pages texte principale et auxiliaire ($0400–$07FF).
    let mut main = vec![fill.0; 1024];
    let mut aux = vec![fill.1; 1024];
    let frame = data.get(..frame_len).ok_or("données incomplètes")?;
    let per_row = frame_len / rows as usize;
    for &(r0, c0) in &LORES_POSITIONS {
        for (r, row) in frame.chunks_exact(per_row).enumerate() {
            let base = (text_row_address(u32::from(r0) + r as u32) - 0x400) as usize + c0 as usize;
            let w = wb as usize;
            let apply = |mem: &mut Vec<u8>, plane: &[u8]| {
                for k in 0..w {
                    mem[base + k] = (mem[base + k] & plane[k]) | plane[w + k];
                }
            };
            if double {
                apply(&mut aux, &row[..2 * w]);
                apply(&mut main, &row[2 * w..]);
            } else {
                apply(&mut main, row);
            }
        }
    }
    let img = mame_capture(dir, roms, tag, &bin)?;
    let (mut mismatches, mut first) = (0, None);
    for b in 0..48u32 {
        let (tr, shift) = (b / 2, 4 * (b % 2));
        for col in 0..40u32 {
            let a = (text_row_address(tr) - 0x400 + col) as usize;
            let nib = |m: &[u8]| (m[a] >> shift) & 0x0F;
            let cols: Vec<u8> = if double {
                let ca = nib(&aux);
                let ca = (ca << 1 | ca >> 3) & 0x0F;
                let cm = nib(&main);
                [vec![ca; 7], vec![cm; 7]].concat()
            } else {
                vec![nib(&main); 14]
            };
            for (k, &ci) in cols.iter().enumerate() {
                let want = NTSC_PALETTE[ci as usize];
                for dy in 0..4 {
                    let (x, y) = (col * 14 + k as u32, 4 * b + dy);
                    let got = img.get(x, y).map(|c| (c.r, c.g, c.b));
                    if got != Some((want.r, want.g, want.b)) {
                        mismatches += 1;
                        first.get_or_insert((x, y, ci, got));
                    }
                }
            }
        }
    }
    let mut details = vec![
        format!(
            "{mode_id} : sprite {}×{} blocs masqué (16 couleurs), positions (rangée, octet) {LORES_POSITIONS:?}, fond ${:02X}/${:02X}",
            size.width, size.height, fill.0, fill.1
        ),
        format!("  écran MAME ↔ blocs attendus (560×192) : {mismatches} point(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!(
            "  premier écart (x, y, couleur attendue, capturé) : {f:?}"
        ));
    }
    Ok((mismatches == 0, details))
}

/// Positions de test double haute résolution (ligne, colonne paire).
const DHGR_POSITIONS: [(u8, u8); 3] = [(10, 2), (90, 20), (176, 36)];

/// Projet de test double haute résolution : 14×16, les 16 couleurs,
/// points transparents.
fn dhgr_project() -> Result<Project, String> {
    let (_, mode) = find_mode("apple2e", "sw-dhgr").ok_or("profil absent")?;
    let size = Size::new(14, 16);
    let mut p = Project::new(
        "verif-a2d",
        "apple2e",
        "sw-dhgr",
        default_palette(mode),
        size,
        0,
    )
    .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        // Bandes de 2 points de même couleur : des points intérieurs aux
        // plages restent identifiables malgré les franges.
        let c = ((pt.x / 2) * 5 + pt.y * 3) % 16;
        f.paint(pt, Ink::Color(c as u32), Transparency::Mask);
        if (pt.x + 2 * pt.y) % 7 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Vérifie la double haute résolution : mémoires auxiliaire et principale
/// modélisées, rendues par l'algorithme de MAME, comparées exactement.
fn run_dhgr(dir: &Path, roms: &Path, vasm: &str) -> Result<(bool, Vec<String>), String> {
    let project = dhgr_project()?;
    let size = project.sheets[0].sprites[0].size;
    let files =
        run_export(&project, "a2-dhgr", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".a2d"))
        .ok_or("pas de .a2d")?
        .bytes;
    std::fs::write(dir.join("sprite.a2d"), data).map_err(|e| e.to_string())?;
    let cols = 2 * size.width / 7;
    // Fond : principal $D5 (bit 7 à 1, ignoré en double haute résolution),
    // auxiliaire $2A.
    let fill = (0xD5, 0x2A);
    let example = A2DhgrExample {
        data: "sprite.a2d",
        fill,
        columns: cols as u8,
        height: size.height as u8,
        positions: &DHGR_POSITIONS,
    };
    let frame_len = example.frame_len() as usize;
    std::fs::write(dir.join("verif-dhgr.s"), a2_dhgr_example(&example))
        .map_err(|e| e.to_string())?;
    let out = Command::new(vasm)
        .args(["-quiet", "-Fbin", "-o", "verif-dhgr.bin", "verif-dhgr.s"])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }
    let bin = std::path::absolute(dir.join("verif-dhgr.bin")).map_err(|e| e.to_string())?;

    // Modèle des pages haute résolution principale et auxiliaire.
    let mut main = vec![fill.0; 8192];
    let mut aux = vec![fill.1; 8192];
    let frame = data.get(..frame_len).ok_or("données incomplètes")?;
    let n = cols as usize;
    for &(y0, c0) in &DHGR_POSITIONS {
        for (row, line) in frame.chunks_exact(4 * n).enumerate() {
            let base =
                (hgr_line_address(u32::from(y0) + row as u32) - 0x2000) as usize + c0 as usize;
            for k in 0..n {
                aux[base + k] = (aux[base + k] & line[k]) | line[n + k];
                main[base + k] = (main[base + k] & line[2 * n + k]) | line[3 * n + k];
            }
        }
    }
    let img = mame_capture(dir, roms, "dhgr", &bin)?;
    let (mut mismatches, mut first) = (0, None);
    for y in 0..192u32 {
        let a = (hgr_line_address(y) - 0x2000) as usize;
        let row = ntsc_render_dhgr_row(&aux[a..a + 40], &main[a..a + 40]);
        for (x, &i) in row.iter().enumerate() {
            let c = NTSC_PALETTE[i as usize];
            let got = img.get(x as u32, y).map(|c| (c.r, c.g, c.b));
            if got != Some((c.r, c.g, c.b)) {
                mismatches += 1;
                first.get_or_insert((x, y, i, got));
            }
        }
    }
    // Fidélité de l'éditeur : points opaques dont les 4 colonnes capturées
    // ont la couleur dessinée (les autres : franges aux transitions).
    let sprite = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let (mut faithful, mut opaque) = (0u32, 0u32);
    for &(y0, c0) in &DHGR_POSITIONS {
        for pt in size.rect().points() {
            if !sprite.is_opaque(pt, Transparency::Mask) {
                continue;
            }
            opaque += 1;
            let want = NTSC_PALETTE[sprite.pixels.get(pt).unwrap_or(0) as usize];
            let x0 = (u32::from(c0) * 7 / 2 + pt.x as u32) * 4;
            let y = u32::from(y0) + pt.y as u32;
            if (0..4).all(|k| {
                img.get(x0 + k, y).map(|c| (c.r, c.g, c.b)) == Some((want.r, want.g, want.b))
            }) {
                faithful += 1;
            }
        }
    }
    let mut details = vec![
        format!(
            "sw-dhgr : sprite {}×{} masqué (16 couleurs), positions (ligne, colonne) {DHGR_POSITIONS:?}, fond ${:02X}/${:02X}",
            size.width, size.height, fill.0, fill.1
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
        "  points du sprite affichés dans la couleur de l'éditeur : {faithful} / {opaque} (les autres : franges aux transitions, information)"
    ));
    Ok((mismatches == 0, details))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_is_compliant() {
        let p = test_project().unwrap();
        assert!(!sprite_hardware::validate::validate_project(&p).has_errors());
        let p = dhgr_project().unwrap();
        assert!(!sprite_hardware::validate::validate_project(&p).has_errors());
        for m in ["sw-lgr", "sw-dlgr"] {
            let p = lores_project(m).unwrap();
            assert!(
                !sprite_hardware::validate::validate_project(&p).has_errors(),
                "{m}"
            );
        }
    }
}
