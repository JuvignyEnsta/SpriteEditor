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
//!
//! Second cas, **palette par ligne** (`sw-shr320-scb`) : sprite dont chaque
//! ligne emploie une autre des 16 palettes (une ligne vide), dessiné en
//! trois positions par `gs_draw_scb` ; le modèle de l'écran comprend les
//! 200 SCB (0 au départ, puis le numéro de palette des lignes non vides du
//! sprite) et les 16 palettes : la couleur attendue d'un point est l'entrée
//! `16 × SCB(ligne) + index`.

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

/// Quartet de départ du remplissage pour chaque valeur de `SCB & $1F`
/// (MAME 0.264, `screen_update_GS`, table `fillmode_init`, établie par des
/// tests sur matériel d'après son commentaire) : la palette `n` démarre à
/// la couleur `n`, sauf la palette 0, qui démarre à la couleur 2.
const FILL_INIT: [u8; 32] = [
    2, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12,
    13, 14, 15,
];

/// Couleur affichée par MAME pour un code `$0RGB` (4 bits × 17).
fn mame_rgb(code: u32) -> Rgba8 {
    let c = |s: u32| ((code >> s & 15) * 17) as u8;
    Rgba8::rgb(c(8), c(4), c(0))
}

/// Projet de test à palette par ligne : 16 palettes distinctes, chaque
/// ligne dans une autre palette, ligne 7 vide, points transparents.
fn test_project_scb() -> Result<Project, String> {
    let (_, mode) = find_mode("apple2gs", "sw-shr320-scb").ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    for (i, e) in pal.entries.iter_mut().enumerate() {
        let (b, k) = ((i / 16) as u32, (i % 16) as u32);
        *e = HwColor(
            ((k * 7 + b * 3 + 3) % 16) << 8
                | ((k * 11 + b * 5 + 5) % 16) << 4
                | ((k * 13 + b) % 16),
        );
    }
    let mut p = Project::new("verif-iigs-scb", "apple2gs", "sw-shr320-scb", pal, SIZE, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in SIZE.rect().points() {
        let bank = ((pt.y * 5 + 3) % 16) as u32;
        f.paint(
            pt,
            Ink::Color(bank * 16 + ((pt.x * 3 + pt.y * 5) % 16) as u32),
            Transparency::Mask,
        );
        if pt.y == 7 || (pt.x + 2 * pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Écran attendu : octets de l'image, SCB des 200 lignes, codes des
/// entrées (16 × palette + index).
struct Expected<'a> {
    screen: &'a [u8],
    scb: &'a [u8],
    codes: &'a [u32],
    /// Sous-palettes du mode 640 retenues pour décider (première entrée par
    /// position de point dans l'octet).
    map640: [u32; 4],
    /// Seconde répartition comparée à titre d'information (libellé).
    alt640: Option<(&'static str, [u32; 4])>,
}

/// Répartition du mode 640 de la documentation d'Apple (et de l'éditeur).
const MAP640_APPLE: [u32; 4] = [8, 12, 0, 4];
/// Répartition du mode 640 de MAME 0.264 (`screen_update_GS`).
const MAP640_MAME: [u32; 4] = [0, 4, 8, 12];

fn run_driver(
    dir: &Path,
    roms: &Path,
    driver: &str,
    tag: &str,
    bin: &Path,
    want: &Expected<'_>,
) -> Result<(bool, Vec<String>), String> {
    let run = dir.join(format!("mame-{tag}-{driver}"));
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let lua = run.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(run.join(format!("snap/{driver}/0000.png")));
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
    let (mismatches, first) = compare(&img, want, want.map640);
    let mut details = vec![format!(
        "  {tag}, {driver} : écran MAME ↔ attendu (640 colonnes × 200) : {mismatches} point(s) différent(s)"
    )];
    if let Some(f) = first {
        details.push(format!(
            "  premier écart (colonne, ligne, entrée attendue, capturé) : {f:?}"
        ));
    }
    if let Some((label, alt)) = want.alt640 {
        let (n, f) = compare(&img, want, alt);
        details.push(format!(
            "  même capture comparée à la répartition {label} : {n} point(s) différent(s){}",
            f.map_or(String::new(), |f| format!(", premier {f:?}"))
        ));
    }
    Ok((mismatches == 0, details))
}

/// Premier écart : colonne, ligne, entrée attendue, couleur capturée.
type FirstMismatch = (u32, u32, u32, Option<Rgba8>);

/// Compare la capture à l'écran attendu, colonne par colonne de la vue
/// native (640 colonnes : un point du mode 640, la moitié d'un point du
/// mode 320) ; `map640` : première entrée de la sous-palette de chaque
/// position de point dans un octet en mode 640.
fn compare(
    img: &sprite_render::Image,
    want: &Expected<'_>,
    map640: [u32; 4],
) -> (usize, Option<FirstMismatch>) {
    let (mut mismatches, mut first) = (0, None);
    for y in 0..200u32 {
        let scb = want.scb[y as usize];
        let palette = u32::from(scb & 15) * 16;
        // Entrée affichée par chacune des 640 colonnes.
        let mut entries = Vec::with_capacity(640);
        if scb & 0x80 != 0 {
            for c in 0..160u32 {
                let b = want.screen[(y * 160 + c) as usize];
                for k in 0..4u32 {
                    let v = u32::from(b >> (6 - 2 * k) & 3);
                    entries.push(palette + map640[k as usize] + v);
                }
            }
        } else {
            // Remplissage (SCB bit 5) : un point 0 prend le dernier quartet
            // non nul de la ligne ; en début de ligne, `FILL_INIT[SCB & $1F]`.
            let mut last = FILL_INIT[usize::from(scb & 0x1F)];
            for x in 0..320u32 {
                let b = want.screen[(y * 160 + x / 2) as usize];
                let mut pixel = if x % 2 == 0 { b >> 4 } else { b & 15 };
                if scb & 0x20 != 0 && pixel == 0 {
                    pixel = last;
                } else {
                    last = pixel;
                }
                let e = palette + u32::from(pixel);
                entries.extend([e, e]);
            }
        }
        for (col, &e) in entries.iter().enumerate() {
            let colour = mame_rgb(want.codes.get(e as usize).copied().unwrap_or(0));
            let got = img.get(ORIGIN.0 + col as u32, ORIGIN.1 + y);
            if got.map(|c| (c.r, c.g, c.b)) != Some((colour.r, colour.g, colour.b)) {
                mismatches += 1;
                first.get_or_insert((col as u32, y, e, got));
            }
        }
    }
    (mismatches, first)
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
        scb: false,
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
    let scb = [0u8; 200];
    let want = Expected {
        screen: &screen,
        scb: &scb,
        codes: &codes,
        map640: MAP640_APPLE,
        alt640: None,
    };
    for driver in DRIVERS {
        let (good, d) = run_driver(&dir, &roms, driver, "shr320", &bin, &want)?;
        ok &= good;
        details.extend(d);
    }
    let (good, d) = run_scb(&dir, &roms)?;
    ok &= good;
    details.extend(d);
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "apple2gs",
        ok,
        details,
    })
}

/// Assemble `src` (ca65) et le lie (ld65) en `bin` dans `dir`.
fn assemble(dir: &Path, src: &str, stem: &str) -> Result<PathBuf, String> {
    std::fs::write(dir.join(format!("{stem}.s")), src).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{stem}.cfg")), GS_LD65_CFG).map_err(|e| e.to_string())?;
    let (s, o, c, b) = (
        format!("{stem}.s"),
        format!("{stem}.o"),
        format!("{stem}.cfg"),
        format!("{stem}.bin"),
    );
    for (tool, args) in [
        ("ca65", vec!["-o", o.as_str(), s.as_str()]),
        ("ld65", vec!["-C", c.as_str(), "-o", b.as_str(), o.as_str()]),
    ] {
        let out = Command::new(tool)
            .args(&args)
            .current_dir(dir)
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
    std::path::absolute(dir.join(b)).map_err(|e| e.to_string())
}

/// Projet de test en mode remplissage : nombreux points 0 (remplissage),
/// premier point de chaque suite coloré, ligne 7 vide.
fn test_project_fill() -> Result<Project, String> {
    let (_, mode) = find_mode("apple2gs", "sw-shr320-fill").ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    for (i, e) in pal.entries.iter_mut().enumerate() {
        let k = i as u32;
        *e = HwColor(((k * 7 + 3) % 16) << 8 | ((k * 11 + 5) % 16) << 4 | ((k * 13 + 1) % 16));
    }
    let mut p = Project::new(
        "verif-iigs-fill",
        "apple2gs",
        "sw-shr320-fill",
        pal,
        SIZE,
        0,
    )
    .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let t = Transparency::Mask;
    for y in 0..SIZE.height as i32 {
        let mut previous_opaque = false;
        for x in 0..SIZE.width as i32 {
            let pt = sprite_core::Point::new(x, y);
            let transparent = y == 7 || (x + 2 * y) % 7 == 0;
            let mut v = if (x + y) % 3 == 0 {
                0
            } else {
                ((x * 3 + y * 5) % 15 + 1) as u32
            };
            if !previous_opaque && v == 0 {
                v = 1 + (y as u32 % 15);
            }
            f.paint(pt, Ink::Color(v), t);
            if transparent {
                f.paint(pt, Ink::Erase, t);
            }
            previous_opaque = !transparent;
        }
    }
    Ok(p)
}

/// Mot de fond du cas « remplissage » (octets `$05`, `$3C` : index 0, 5, 3,
/// 12) : le premier point de chaque ligne vaut 0.
const FILL_FILL: u16 = 0x3C05;

/// Second et troisième cas : palette par ligne (`sw-shr320-scb`) et
/// remplissage (`sw-shr320-fill`), même format et même routine
/// `gs_draw_scb`.
fn run_scb(dir: &Path, roms: &Path) -> Result<(bool, Vec<String>), String> {
    let none = (MAP640_APPLE, None);
    let mut ok = true;
    let mut details = Vec::new();
    for (project, tag, fill, map) in [
        (test_project_scb()?, "scb", FILL, none),
        (test_project_fill()?, "fill", FILL_FILL, none),
        // Mode 640, palette standard (sous-palettes paires égales, impaires
        // égales) : les deux répartitions donnent la même image, la
        // comparaison est exacte quelle que soit la règle.
        (
            test_project_640(false)?,
            "640",
            FILL,
            (MAP640_APPLE, Some(("de MAME", MAP640_MAME))),
        ),
        // Mode 640, 16 couleurs distinctes : la comparaison retient la
        // répartition de MAME (octets et positions vérifiés) et mesure
        // l'écart avec celle d'Apple, que suit l'éditeur.
        (
            test_project_640(true)?,
            "640-distinct",
            FILL,
            (MAP640_MAME, Some(("d'Apple (éditeur)", MAP640_APPLE))),
        ),
    ] {
        let (good, d) = run_scb_case(dir, roms, project, tag, fill, map)?;
        ok &= good;
        details.extend(d);
    }
    Ok((ok, details))
}

/// Projet de test du mode 640 : palette standard (`distinct = false`) ou
/// 16 couleurs toutes différentes ; chaque point dans la sous-palette de sa
/// colonne (répartition d'Apple), points transparents, ligne 7 vide.
fn test_project_640(distinct: bool) -> Result<Project, String> {
    use sprite_hardware::profiles::apple2gs::shr640_base;
    let (_, mode) = find_mode("apple2gs", "sw-shr640").ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    if distinct {
        for (i, e) in pal.entries.iter_mut().enumerate() {
            let k = i as u32;
            *e = HwColor(((k * 7 + 3) % 16) << 8 | ((k * 11 + 5) % 16) << 4 | ((k * 13 + 1) % 16));
        }
    }
    let size = Size::new(32, 16);
    let mut p = Project::new("verif-iigs-640", "apple2gs", "sw-shr640", pal, size, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let v = shr640_base(pt.x as u32) + ((pt.x / 4 + pt.y * 3) % 4) as u32;
        f.paint(pt, Ink::Color(v), Transparency::Mask);
        if pt.y == 7 || (pt.x + 2 * pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

fn run_scb_case(
    dir: &Path,
    roms: &Path,
    project: Project,
    tag: &str,
    fill: u16,
    (map640, alt640): ([u32; 4], Option<(&'static str, [u32; 4])>),
) -> Result<(bool, Vec<String>), String> {
    let size = project.sheets[0].sprites[0].size;
    let ppb = sprite_hardware::profiles::apple2gs::pixels_per_byte(&project.mode)
        .ok_or("mode inconnu")?;
    let files = run_export(&project, "gs-shr", &ExportScope::Project).map_err(|e| e.to_string())?;
    let get = |ext: &str| {
        files
            .iter()
            .find(|f| f.name.ends_with(ext))
            .map(|f| f.bytes.clone())
            .ok_or(format!("pas de {ext}"))
    };
    let (data, pal) = (get(".gsc")?, get(".pal")?);
    let (data_name, pal_name) = (format!("sprite-{tag}.gsc"), format!("sprite-{tag}.pal"));
    std::fs::write(dir.join(&data_name), &data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(&pal_name), &pal).map_err(|e| e.to_string())?;
    let wb = size.width / ppb;
    let example = GsExample {
        data: &data_name,
        palette: &pal_name,
        fill,
        width_bytes: wb as u16,
        height: size.height as u16,
        positions: &POSITIONS,
        scb: true,
    };
    let frame_len = example.frame_len() as usize;
    let bin = assemble(dir, &gs_example(&example), &format!("verif-{tag}"))?;
    // Modèle : image, SCB, 16 palettes.
    let mut screen: Vec<u8> = (0..32000)
        .map(|i| {
            if i % 2 == 0 {
                fill as u8
            } else {
                (fill >> 8) as u8
            }
        })
        .collect();
    let mut scb = [0u8; 200];
    let frame = data.get(..frame_len).ok_or("données incomplètes")?;
    let per_line = 1 + 2 * wb as usize;
    for &(y0, c0) in &POSITIONS {
        for (row, line) in frame.chunks_exact(per_line).enumerate() {
            let y = usize::from(y0) + row;
            if line[0] != 0xFF {
                scb[y] = line[0];
            }
            for (c, pair) in line[1..].chunks_exact(2).enumerate() {
                let a = y * 160 + usize::from(c0) + c;
                screen[a] = (screen[a] & pair[0]) | pair[1];
            }
        }
    }
    let codes: Vec<u32> = pal
        .chunks_exact(2)
        .map(|w| u32::from(u16::from_le_bytes([w[0], w[1]])))
        .collect();
    let want = Expected {
        screen: &screen,
        scb: &scb,
        codes: &codes,
        map640,
        alt640,
    };
    let used: std::collections::BTreeSet<u8> = scb.iter().copied().collect();
    let mut details = vec![format!(
        "{} : sprite {}×{} (ligne 7 vide), positions {POSITIONS:?}, fond ${fill:04X}, {} valeur(s) de SCB distincte(s)",
        project.mode,
        size.width,
        size.height,
        used.len()
    )];
    let mut ok = true;
    for driver in DRIVERS {
        let (good, d) = run_driver(dir, roms, driver, tag, &bin, &want)?;
        ok &= good;
        details.extend(d);
    }
    Ok((ok, details))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_is_compliant() {
        let p = test_project().unwrap();
        assert!(!sprite_hardware::validate::validate_project(&p).has_errors());
        for p in [
            test_project_scb().unwrap(),
            test_project_fill().unwrap(),
            test_project_640(false).unwrap(),
            test_project_640(true).unwrap(),
        ] {
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{r:?}");
        }
    }

    #[test]
    fn mame_colours() {
        assert_eq!(mame_rgb(0xF70), Rgba8::rgb(255, 119, 0));
    }
}
