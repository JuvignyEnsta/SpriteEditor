//! Vérification Matra Alice 32 et Alice 90 (ADR-092) : cassettes `.c10`
//! produites par l'export `alice-asm`, chargées par `CLOADM` dans **MAME**
//! 0.264 sans fenêtre (pilotes `alice32` et `alice90`), capture comparée
//! pixel par pixel à l'écran attendu.
//!
//! **ROM** : jeu de MAME `alice32.zip` (`alice32.rom`, CRC `c3854ddf` ;
//! `charset.rom`, CRC `b2f49eb3`, marqué `BAD_DUMP` par MAME), **lu en
//! place** par `-rompath` dans `ALICE_ROMPATH` ou
//! `~/Emulations/Retrobios/retrobios/bios` ; le pilote `alice90` est un clone
//! qui lit les mêmes ROM. Aucune copie ni extraction. Les caractères de la
//! ROM ne paraissent jamais à l'écran comparé (toutes les cellules sont des
//! caractères redéfinis) : le `BAD_DUMP` est sans effet sur la vérification.
//!
//! **Configurations** : `alice32` (8 Ko, option `memoire=8`), `alice32`
//! avec `-ramsize 24K` (`memoire=24`), `alice90` (32 Ko ; `memoire=8`,
//! `memoire=24` et `memoire=32`).
//!
//! **Assemblage** : `exemple.s` est assemblé par `vasm6800_oldstyle -m6803
//! -Fbin` et le binaire doit être **identique** aux octets de
//! `exemple.c10` (relus par `native::dragon::read_cas`, sommes vérifiées),
//! chargés en `$3400`, entrée en `start`.
//!
//! **Déroulement** (script Lua) : à 4 s de temps émulé, frappe de
//! `CLOADM:EXEC` et lecture de la cassette (l'Alice, comme le MC-10, n'a
//! pas de télécommande du moteur) ; dès que le processeur tourne 10 images
//! de suite sur la boucle finale (`BRA *`), la mémoire chargée est relue
//! (comparée au binaire), puis capture et sortie.
//!
//! **Comparaison** : capture de 336×270 (40 cellules et la marge d'une
//! cellule de chaque côté ; rangée de service et 24 rangées du bulk, marge
//! d'une rangée en haut et en bas), comparée **entièrement** (90 720
//! pixels). Écran attendu calculé de deux façons qui doivent concorder :
//! modèle de l'EF9345 (`native::alice::Screen`, mémoire vidéo et registres
//! écrits comme le programme) et peinture directe de l'image éditée aux
//! positions acceptées sur le fond `(colonne + rangée) mod 8`.
//!
//! Mode sonde (mise au point) : `ALICE_PROBE` = script Lua lancé tel quel,
//! `ALICE_DRIVER` (`alice32` ou `alice90`), `ALICE_CASS` = cassette,
//! `ALICE_RAM` = taille de la RAM (`-ramsize`) ; `ALICE_CASE` = préfixe des
//! cas à exécuter.

use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::{
    ALICE_EXAMPLE_LOOP, ALICE_EXAMPLE_START, ALICE_VARIABLES, AliceExample, alice_background,
    alice_example_binary, alice_example_source,
};
use sprite_formats::export::{
    ALICE_TAPE_NAME, ExportOptions, ExportScope, alice_example_positions, run_export_with,
};
use sprite_formats::native::alice::{
    BLANK_CODE, COLUMNS, Charset, IMAGE_HEIGHT, IMAGE_WIDTH, Memory, SCREEN_ROWS, Screen,
    encode_frame,
};
use sprite_formats::native::dragon::{cas_file, read_cas};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::alice::{PALETTE, Sets, sets_of};
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Script Lua de pilotage (MAME 0.264). `@LOOP@` : adresse de la boucle
/// finale ; `@DUMP@` : fichier où écrire la mémoire chargée (`@LEN@`
/// octets depuis `@ORG@`).
const RUN_LUA: &str = r#"-- sprite-verify : cassette Alice.
S = S or { step = 0, n = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local function body()
  local t = manager.machine.time:as_double()
  if S.step == 0 and t >= 4.0 then
    print(string.format("S = %04X", cpu.state["S"].value))
    manager.machine.natkeyboard.in_use = true
    manager.machine.natkeyboard:post('CLOADM:EXEC\r')
    for _, c in pairs(manager.machine.cassettes) do c:play() end
    S.step = 1
  elseif S.step == 1 then
    local pc = cpu.state["PC"].value
    if pc == @LOOP@ then S.n = S.n + 1 else S.n = 0 end
    if S.n >= 10 or t > 500 then
      local f = io.open("@DUMP@", "wb")
      for a = @ORG@, @ORG@ + @LEN@ - 1 do f:write(string.char(mem:read_u8(a))) end
      f:close()
      print(string.format("fin : t = %.1f s, PC = %04X, boucle finale = %s", t, pc, tostring(S.n >= 10)))
      manager.machine.video:snapshot()
      manager.machine:exit()
    end
  end
end
sub = emu.add_machine_frame_notifier(function()
  local ok, err = pcall(body)
  if not ok then print("ERREUR LUA : " .. tostring(err)); manager.machine:exit() end
end)
"#;

/// Répertoire des ROM (lues en place) : variable `ALICE_ROMPATH`, sinon
/// `~/Emulations/Retrobios/retrobios/bios` ; il doit contenir
/// `alice32.zip` (le pilote `alice90` y trouve son parent `alice32`).
pub(crate) fn rom_dir() -> Result<PathBuf, String> {
    let dir = match std::env::var("ALICE_ROMPATH") {
        Ok(p) => PathBuf::from(p),
        Err(_) => PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?)
            .join("Emulations/Retrobios/retrobios/bios"),
    };
    if !dir.join("alice32.zip").exists() {
        return Err(format!(
            "alice32.zip introuvable dans {} (variable ALICE_ROMPATH)",
            dir.display()
        ));
    }
    Ok(dir)
}

/// Couleur MAME d'un code de la palette de l'Alice.
fn rgb_of(code: u8) -> Option<(u8, u8, u8)> {
    PALETTE
        .iter()
        .find(|p| p.code == u32::from(code))
        .map(|p| (p.rgb.r, p.rgb.g, p.rgb.b))
}

/// Projet Alice (`mode_id`) d'un sprite `size` (palette du mode : index =
/// code), pixels `paint(x, y)` (`None` = transparent) ; erreur s'il n'est
/// pas conforme.
pub(crate) fn project(
    mode_id: &str,
    size: Size,
    paint: impl Fn(i32, i32) -> Option<u32>,
) -> Result<Project, String> {
    let (_, mode) = find_mode("alice", mode_id).ok_or("profil alice absent")?;
    let mut p = Project::new("Alice", "alice", mode_id, default_palette(mode), size, 0)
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

fn sets(p: &Project) -> Result<Sets, String> {
    sets_of(&p.mode).ok_or_else(|| format!("mode {} : pas un mode de l'Alice", p.mode))
}

/// Table des caractères et frame de la première frame de `p`.
fn encode(p: &Project) -> Result<(Vec<u8>, Vec<u8>), String> {
    let (_, mode) = find_mode("alice", &p.mode).ok_or("profil alice absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    let frame = &sprite.animations[0].frames[0];
    let cs =
        Charset::build(sets(p)?, Transparency::Mask, [(&cc, frame)]).map_err(|e| e.to_string())?;
    let data = encode_frame(&cs, &cc, frame, Transparency::Mask).map_err(|e| e.to_string())?;
    Ok((cs.table(), data))
}

/// Écran attendu (codes de couleur, 336×270) pour `positions`, calculé deux
/// fois (modèle de l'EF9345 et peinture directe) ; erreur si les deux
/// diffèrent.
fn expected(p: &Project, positions: &[(u8, u8)]) -> Result<Vec<u8>, String> {
    let s = sets(p)?;
    let (table, data) = encode(p)?;
    let bg = alice_background(&AliceExample {
        memory: Memory::K8,
        sets: s,
        chars: "",
        frame: "",
        chars_len: 0,
        positions: &[],
    });
    // Modèle : ce que fait le programme d'exemple.
    let mut screen = Screen::new();
    screen.dor = s.dor;
    screen.ror = 0x08;
    screen.load_chars(&table).map_err(|e| e.to_string())?;
    let blank_b = s.b_bytes.first().copied().ok_or("aucun jeu")?;
    for row in 0..SCREEN_ROWS {
        let y = if row == 0 { 0 } else { 7 + row as u8 };
        for col in 0..COLUMNS {
            screen.krf(y, col as u8, [BLANK_CODE, blank_b, bg[(col + row) % 8]]);
        }
    }
    // Peinture directe : fond, puis pixels opaques du sprite.
    let (w, h) = (IMAGE_WIDTH as usize, IMAGE_HEIGHT as usize);
    let mut direct = vec![0u8; w * h];
    for row in 0..SCREEN_ROWS {
        for col in 0..COLUMNS {
            let c = ((col + row) % 8) as u8;
            for line in 0..10 {
                let y = (row + 1) * 10 + line;
                direct[y * w + (col + 1) * 8..y * w + (col + 2) * 8].fill(c);
            }
        }
    }
    let frame = &p.sheets[0].sprites[0].animations[0].frames[0];
    let size = frame.size();
    let cell = s.kind.cell();
    let dw = s.kind.dot_width() as usize;
    for &(col, row) in positions {
        let drawn = screen.draw(&data, col, row).map_err(|e| e.to_string())?;
        let accepted = u32::from(col) + size.width / cell.width <= 40
            && u32::from(row) + size.height / cell.height <= 24;
        if drawn != accepted {
            return Err(format!(
                "position ({col}, {row}) : modèle et règle de la routine diffèrent"
            ));
        }
        if !accepted {
            continue;
        }
        for pt in size.rect().points() {
            if frame.is_opaque(pt, Transparency::Mask) {
                let v = frame.pixels.get(pt).ok_or("pixel hors du sprite")? as u8;
                let y = 20 + 10 * usize::from(row) + pt.y as usize;
                let x = 8 + 8 * usize::from(col) + dw * pt.x as usize;
                direct[y * w + x..y * w + x + dw].fill(v);
            }
        }
    }
    let model = screen.render().map_err(|e| e.to_string())?;
    if let Some(i) = (0..model.len()).find(|&i| model[i] != direct[i]) {
        return Err(format!(
            "modèle et peinture directe diffèrent en ({}, {})",
            i % w,
            i / w
        ));
    }
    Ok(model)
}

/// Compare la capture `png` à l'écran attendu (codes de couleur) sur toute
/// la capture ; retourne le nombre de pixels différents et le premier écart.
pub(crate) fn compare(png: &Path, screen: &[u8]) -> Result<(usize, Option<String>), String> {
    let img = decode_png(&std::fs::read(png).map_err(|e| format!("capture MAME absente ({e})"))?)
        .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (IMAGE_WIDTH, IMAGE_HEIGHT) {
        return Err(format!(
            "capture MAME de {}×{} au lieu de {IMAGE_WIDTH}×{IMAGE_HEIGHT}",
            img.size.width, img.size.height
        ));
    }
    let mut mismatches = 0usize;
    let mut first = None;
    for y in 0..IMAGE_HEIGHT {
        for x in 0..IMAGE_WIDTH {
            let want = screen[(y * IMAGE_WIDTH + x) as usize];
            let got = img.get(x, y).map(|c| (c.r, c.g, c.b));
            if got.is_none() || got != rgb_of(want) {
                mismatches += 1;
                first.get_or_insert_with(|| {
                    format!("({x}, {y}) : code {want} attendu, RVB capturé {got:?}")
                });
            }
        }
    }
    Ok((mismatches, first))
}

/// vasm 6800 (`VASM6800`, `PATH`, puis `~/Logiciels/vbcc/bin`).
fn find_vasm6800() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("VASM6800") {
        return Some(p.into());
    }
    if crate::has("vasm6800_oldstyle") {
        return Some("vasm6800_oldstyle".into());
    }
    let p = PathBuf::from(std::env::var("HOME").ok()?).join("Logiciels/vbcc/bin/vasm6800_oldstyle");
    p.exists().then_some(p)
}

/// Assemble `exemple.s` de `dir` (`vasm6800_oldstyle -m6803 -Fbin`) et
/// vérifie que le binaire est celui de `exemple.c10` ; retourne ce binaire.
fn assemble(dir: &Path) -> Result<Vec<u8>, String> {
    let vasm = find_vasm6800().ok_or("vasm6800_oldstyle introuvable (variable VASM6800)")?;
    let out = Command::new(vasm)
        .args([
            "-m6803",
            "-quiet",
            "-Fbin",
            "-o",
            "exemple.bin",
            "exemple.s",
        ])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }
    let bin = std::fs::read(dir.join("exemple.bin")).map_err(|e| e.to_string())?;
    let tape = read_cas(&std::fs::read(dir.join("exemple.c10")).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if tape.data != bin
        || tape.load != Memory::ORG
        || tape.exec != Memory::ORG + ALICE_EXAMPLE_START
        || tape.name != ALICE_TAPE_NAME
        || tape.file_type != 2
    {
        return Err("exemple.c10 ne contient pas le binaire assemblé par vasm".into());
    }
    Ok(bin)
}

/// Positions `(colonne, rangée)` de la frame dans l'exemple.
type Positions = Vec<(u8, u8)>;

/// Exporte `p` par `alice-asm` (option `memoire`) dans `dir` et assemble ;
/// retourne les positions de l'exemple et le binaire.
fn build_export(dir: &Path, p: &Project, memory: Memory) -> Result<(Positions, Vec<u8>), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let opt = format!("memoire={}", memory.kib());
    let opts = ExportOptions::parse([opt.as_str()]).map_err(|e| e.to_string())?;
    let files =
        run_export_with(p, "alice-asm", &ExportScope::Project, &opts).map_err(|e| e.to_string())?;
    if !files.iter().any(|f| f.name == "exemple.c10") {
        return Err("pas de programme d'exemple (frame trop grande)".into());
    }
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    let bin = assemble(dir)?;
    let s = p.sheets[0].sprites[0].size;
    let cell = sets(p)?.kind.cell();
    Ok((
        alice_example_positions(s.width / cell.width, s.height / cell.height),
        bin,
    ))
}

/// Programme d'exemple à des positions choisies (cas des bords) : mêmes
/// générateurs que l'export.
fn build_custom(dir: &Path, p: &Project, positions: &[(u8, u8)]) -> Result<Vec<u8>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (table, data) = encode(p)?;
    std::fs::write(dir.join("bords.alc"), &table).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("bords.alf"), &data).map_err(|e| e.to_string())?;
    let e = AliceExample {
        memory: Memory::K8,
        sets: sets(p)?,
        chars: "bords.alc",
        frame: "bords.alf",
        chars_len: table.len(),
        positions,
    };
    std::fs::write(dir.join("exemple.s"), alice_example_source(&e)).map_err(|e| e.to_string())?;
    let bin = alice_example_binary(&e, &table, &data);
    let org = Memory::ORG;
    let tape = cas_file(ALICE_TAPE_NAME, org, org + ALICE_EXAMPLE_START, &bin)
        .map_err(|e| e.to_string())?;
    std::fs::write(dir.join("exemple.c10"), tape).map_err(|e| e.to_string())?;
    assemble(dir)
}

/// Machine émulée : pilote de MAME et taille de la RAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Machine {
    /// `alice32`, 8 Ko.
    Alice32,
    /// `alice32 -ramsize 24K`.
    Alice32x24,
    /// `alice90`, 32 Ko.
    Alice90,
}

impl Machine {
    fn driver(self) -> &'static str {
        match self {
            Self::Alice32 | Self::Alice32x24 => "alice32",
            Self::Alice90 => "alice90",
        }
    }

    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Alice32x24 => &["-ramsize", "24K"],
            Self::Alice32 | Self::Alice90 => &[],
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Alice32 => "alice32 (8 Ko)",
            Self::Alice32x24 => "alice32 -ramsize 24K",
            Self::Alice90 => "alice90 (32 Ko)",
        }
    }
}

/// Lance `exemple.c10` de `dir` sur `machine` et compare à `screen` ;
/// retourne (succès, lignes du rapport).
fn run_tape(
    dir: &Path,
    roms: &Path,
    machine: Machine,
    screen: &[u8],
    bin: &[u8],
) -> Result<(bool, Vec<String>), String> {
    let run = dir.join(format!("mame-{machine:?}").to_lowercase());
    // Exécution précédente éventuelle : à refaire (absence sans importance).
    let _ = std::fs::remove_dir_all(&run);
    std::fs::create_dir_all(&run).map_err(|e| e.to_string())?;
    let dump = std::path::absolute(run.join("memoire.bin")).map_err(|e| e.to_string())?;
    let org = Memory::ORG;
    let lua = RUN_LUA
        .replace("@LOOP@", &(org + ALICE_EXAMPLE_LOOP).to_string())
        .replace("@ORG@", &org.to_string())
        .replace("@DUMP@", &dump.display().to_string())
        .replace("@LEN@", &bin.len().to_string());
    let start = std::time::Instant::now();
    let status = crate::dragon::launch(
        &run,
        roms,
        machine.driver(),
        &lua,
        Some(&dir.join("exemple.c10")),
        machine.args(),
    )?;
    let text = std::fs::read_to_string(run.join("sortie.txt")).unwrap_or_default();
    let line = |prefix: &str| {
        text.lines()
            .find(|l| l.starts_with(prefix))
            .unwrap_or("absent")
            .to_owned()
    };
    let (fin, stack) = (line("fin"), line("S ="));
    // Mémoire relue = binaire, hors des variables que le programme modifie.
    let mut got = std::fs::read(&dump).unwrap_or_default();
    let mut want = bin.to_vec();
    for r in ALICE_VARIABLES {
        for v in [&mut got, &mut want] {
            if let Some(s) = v.get_mut(r.clone()) {
                s.fill(0);
            }
        }
    }
    let loaded = got == want;
    let snap = run.join(format!("snap/{}/0000.png", machine.driver()));
    let (mismatches, first) = compare(&snap, screen).map_err(|e| format!("{e} ({status})"))?;
    let mut lines = vec![format!(
        "  MAME {} ({stack}) : mémoire chargée {} (variables exclues) ; capture ↔ modèle : {mismatches} pixel(s) différent(s) ({fin} ; {:.0} s)",
        machine.label(),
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
    let looped = fin.contains("boucle finale = true");
    Ok((mismatches == 0 && loaded && looped, lines))
}

/// Bichrome 32×20 (4×2 cellules) : paires de couleurs (0, 7), (1, 6),
/// (3, 4), (2, 5) et son inverse (5, 2) qui partage son caractère, trois
/// motifs différents, deux cellules unies (caractère vide), une
/// transparente.
pub(crate) fn case_bichrome(x: i32, y: i32) -> Option<u32> {
    let (cx, cy) = (x / 8, y / 10);
    let (px, py) = (x % 8, y % 10);
    let pattern = |seed: i32| (px + 2 * py + seed) % 3 == 0 || px == 7;
    let pair = |seed: i32, a: u32, b: u32| Some(if pattern(seed) { a } else { b });
    match (cx, cy) {
        (0, 0) => pair(0, 0, 7),
        (1, 0) => pair(1, 1, 6),
        (2, 0) => pair(2, 3, 4),
        (3, 0) => Some(4),
        (0, 1) => pair(0, 2, 5),
        (1, 1) => pair(0, 5, 2),
        (2, 1) => None,
        _ => Some(7),
    }
}

/// Bichrome 40×30 (5×3 cellules) : diagonales, couleurs variées, cellules
/// transparentes en damier au centre.
pub(crate) fn case_bichrome_odd(x: i32, y: i32) -> Option<u32> {
    let (cx, cy) = (x / 8, y / 10);
    if cy == 1 && cx % 2 == 1 {
        return None;
    }
    let n = (cx + 5 * cy) as u32;
    let (fg, bg) = (n % 8, (n + 3) % 8);
    Some(if (x - y).rem_euclid(5) == 0 { fg } else { bg })
}

/// Quadrichrome 12×20 (3×2 cellules) : quatre couleurs par cellule, rangs
/// variés ; une cellule de deux couleurs, une transparente.
pub(crate) fn case_quadrichrome(x: i32, y: i32) -> Option<u32> {
    let (cx, cy) = (x / 4, y / 10);
    let n = (cx + 3 * cy) as u32;
    match n {
        4 => None,
        5 => Some(if y % 2 == 0 { 1 } else { 6 }),
        _ => {
            let set = [n % 8, (n + 1) % 8, (n + 3) % 8, (n + 6) % 8];
            Some(set[((x % 4) + (y % 10) + (x * y) % 3) as usize % 4])
        }
    }
}

/// Plein écran bichrome 320×240 : 299 cellules différentes (et le
/// caractère vide), qui remplissent les trois jeux G'0, G'10 et G'11.
pub(crate) fn case_full_bichrome(x: i32, y: i32) -> Option<u32> {
    let n = (x / 8 + 40 * (y / 10)) as u32;
    let g = n % 299 + 1;
    let k = (x % 8 + 8 * (y % 10)) as u32;
    let bg = n % 8;
    let fg = (bg + 1 + (n / 8) % 7) % 8;
    Some(if k < 9 && (g >> k) & 1 == 1 { fg } else { bg })
}

/// Plein écran quadrichrome 160×240 : 399 cellules différentes (et le
/// caractère vide), qui remplissent les jeux Q4 à Q7.
pub(crate) fn case_full_quadrichrome(x: i32, y: i32) -> Option<u32> {
    let n = (x / 4 + 40 * (y / 10)) as u32;
    let g = n % 399 + 1;
    let mut set = [n % 8, (n + 1) % 8, (n + 3) % 8, (n + 6) % 8];
    set.sort_unstable();
    let k = (x % 4 + 4 * (y % 10)) as u32;
    let rank = match k {
        0..5 => (g >> (2 * k)) & 3,
        5..9 => k - 5,
        _ => 0,
    };
    Some(set[rank as usize])
}

/// Positions du cas des bords (frame de `w`×`h` cellules) : quatre coins,
/// le centre, puis deux positions refusées (`colonne + W > 40`, `rangée +
/// H > 24`).
pub(crate) fn edge_positions(w: u8, h: u8) -> Vec<(u8, u8)> {
    let (r, b) = (40 - w, 24 - h);
    vec![
        (0, 0),
        (r, 0),
        (0, b),
        (r, b),
        (r / 2, b / 2),
        (r + 1, 3),
        (5, b + 1),
    ]
}

/// Un cas : identifiant, titre, projet, positions imposées, organisation
/// mémoire, machines.
type Case = (
    String,
    String,
    Project,
    Option<Positions>,
    Memory,
    Vec<Machine>,
);

fn cases() -> Result<Vec<Case>, String> {
    use Machine::{Alice32, Alice32x24, Alice90};
    let bichrome = project("sw-bichrome", Size::new(32, 20), case_bichrome)?;
    let quadrichrome = project("sw-quadrichrome", Size::new(12, 20), case_quadrichrome)?;
    let (be, qe) = (edge_positions(4, 2), edge_positions(3, 2));
    Ok(vec![
        (
            "bichrome-32".into(),
            "sw-bichrome : 32×20, paires (0,7) (1,6) (3,4) (2,5), motif et inverse, cellules unies et transparente, memoire=8".into(),
            bichrome.clone(),
            None,
            Memory::K8,
            vec![Alice32, Alice90],
        ),
        (
            "bichrome-40".into(),
            "sw-bichrome : 40×30, diagonales, cellules transparentes, memoire=8".into(),
            project("sw-bichrome", Size::new(40, 30), case_bichrome_odd)?,
            None,
            Memory::K8,
            vec![Alice32],
        ),
        (
            "quadrichrome-12".into(),
            "sw-quadrichrome : 12×20, 4 couleurs par cellule, cellule de 2 couleurs et transparente, memoire=8".into(),
            quadrichrome.clone(),
            None,
            Memory::K8,
            vec![Alice32, Alice90],
        ),
        (
            "bichrome-bords".into(),
            format!("sw-bichrome : 32×20 aux cellules {be:?} (les deux dernières refusées)"),
            bichrome,
            Some(be),
            Memory::K8,
            vec![Alice32],
        ),
        (
            "quadrichrome-bords".into(),
            format!("sw-quadrichrome : 12×20 aux cellules {qe:?} (les deux dernières refusées)"),
            quadrichrome,
            Some(qe),
            Memory::K8,
            vec![Alice90],
        ),
        (
            "bichrome-plein".into(),
            "sw-bichrome : 320×240, 300 caractères (G'0, G'10, G'11 pleins), trop grand pour memoire=8 ; memoire=24".into(),
            project("sw-bichrome", Size::new(320, 240), case_full_bichrome)?,
            None,
            Memory::K24,
            vec![Alice32x24, Alice90],
        ),
        (
            "quadrichrome-plein".into(),
            "sw-quadrichrome : 160×240, 400 caractères (Q4 à Q7 pleins), memoire=32".into(),
            project("sw-quadrichrome", Size::new(160, 240), case_full_quadrichrome)?,
            None,
            Memory::K32,
            vec![Alice90],
        ),
    ])
}

/// Mode sonde : script Lua `ALICE_PROBE` lancé tel quel ; `ALICE_DRIVER`
/// (défaut `alice32`), `ALICE_CASS` = cassette, `ALICE_RAM` = taille de la
/// RAM (`-ramsize`).
fn probe(roms: &Path, dir: &Path, lua_path: &str) -> Result<Outcome, String> {
    let lua = std::fs::read_to_string(lua_path).map_err(|e| e.to_string())?;
    let driver = match std::env::var("ALICE_DRIVER").as_deref() {
        Ok("alice90") => "alice90",
        _ => "alice32",
    };
    let cass = std::env::var("ALICE_CASS").ok().map(PathBuf::from);
    let out = dir.join("sonde");
    let ram = std::env::var("ALICE_RAM").ok();
    let extra: Vec<&str> = ram
        .as_deref()
        .map_or_else(Vec::new, |r| vec!["-ramsize", r]);
    let status = crate::dragon::launch(&out, roms, driver, &lua, cass.as_deref(), &extra)?;
    let text = std::fs::read_to_string(out.join("sortie.txt")).unwrap_or_default();
    let mut details = vec![format!("sonde : {} ({status})", out.display())];
    details.extend(text.lines().map(str::to_owned));
    Ok(Outcome {
        name: "alice",
        ok: true,
        details,
    })
}

/// Cible `alice`.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("alice")?;
    if let Ok(lua) = std::env::var("ALICE_PROBE") {
        return probe(&roms, &dir, &lua);
    }
    let only = std::env::var("ALICE_CASE").ok();
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, ROM lues en place dans {} ; CLOADM:EXEC, cassette .c10",
        roms.display()
    )];
    let mut ok = true;
    let mut runs = 0usize;
    for (tag, title, p, custom, memory, machines) in cases()? {
        if only.as_deref().is_some_and(|o| !tag.starts_with(o)) {
            continue;
        }
        details.push(format!("— {title} —"));
        let d = dir.join(&tag);
        let (positions, bin) = match custom {
            Some(pos) => {
                let bin = build_custom(&d, &p, &pos)?;
                (pos, bin)
            }
            None => build_export(&d, &p, memory)?,
        };
        let screen = expected(&p, &positions)?;
        let s = sets(&p)?;
        details.push(format!(
            "  positions {positions:?} ; {} octets chargés en ${:04X} ; DOR = ${:02X}",
            bin.len(),
            Memory::ORG,
            s.dor
        ));
        for machine in machines {
            let (good, lines) = run_tape(&d, &roms, machine, &screen, &bin)?;
            ok &= good;
            runs += 1;
            details.extend(lines);
        }
    }
    details.push(format!(
        "{runs} exécution(s) ; fichiers : {}",
        dir.display()
    ));
    Ok(Outcome {
        name: "alice",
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
            let s = sets(&p).unwrap();
            let size = p.sheets[0].sprites[0].size;
            let cell = s.kind.cell();
            let pos = custom.unwrap_or_else(|| {
                alice_example_positions(size.width / cell.width, size.height / cell.height)
            });
            let screen = expected(&p, &pos).unwrap();
            assert_eq!(screen.len(), (IMAGE_WIDTH * IMAGE_HEIGHT) as usize, "{tag}");
            let (table, data) = encode(&p).unwrap();
            let e = AliceExample {
                memory,
                sets: s,
                chars: "x",
                frame: "y",
                chars_len: table.len(),
                positions: &pos,
            };
            let len = alice_example_binary(&e, &table, &data).len();
            assert!(len <= usize::from(memory.end() - Memory::ORG), "{tag}");
            let glyphs = (table.len() - 2) / 12;
            match tag.as_str() {
                "bichrome-plein" => {
                    assert_eq!(glyphs, 300);
                    assert!(len > usize::from(Memory::K8.end() - Memory::ORG));
                }
                "quadrichrome-plein" => assert_eq!(glyphs, 400),
                "bichrome-32" => assert_eq!(glyphs, 4, "{tag}"),
                _ => {}
            }
        }
    }

    #[test]
    fn edge_positions_refuse_the_last_two() {
        let p = project("sw-bichrome", Size::new(32, 20), case_bichrome).unwrap();
        let (table, data) = encode(&p).unwrap();
        let mut screen = Screen::new();
        screen.load_chars(&table).unwrap();
        let drawn: Vec<bool> = edge_positions(4, 2)
            .iter()
            .map(|&(c, r)| screen.draw(&data, c, r).unwrap())
            .collect();
        assert_eq!(drawn, vec![true, true, true, true, true, false, false]);
    }
}
