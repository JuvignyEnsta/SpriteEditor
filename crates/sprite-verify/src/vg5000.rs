//! Vérification Philips VG 5000 (ADR-094) : cassettes `.k7` produites par
//! l'export `vg5000-asm`, chargées par `CLOAD` dans **MAME** 0.264 sans
//! fenêtre (pilote `vg5k`, ROM 1.1 et 1.0), capture comparée pixel par
//! pixel à l'écran attendu.
//!
//! **ROM** : jeu de MAME `vg5k.zip` (`vg5k11.bin`, CRC `a6f4a0ea` ;
//! `vg5k10.bin`, CRC `57983260`, marqué `BAD_DUMP` ; `charset.rom`, CRC
//! `b2f49eb3`, `BAD_DUMP`), **lu en place** par `-rompath` dans
//! `VG5000_ROMPATH` ou `~/Emulations/Retrobios/retrobios/bios/Philips/VG5000`.
//! Aucune copie ni extraction. Les caractères de la ROM ne paraissent
//! jamais à l'écran comparé (toutes les cellules sont des caractères
//! redéfinis).
//!
//! **Configurations** : `-bios v11` ou `v10`, RAM de 16 Ko (défaut), 32 Ko
//! ou 48 Ko (`-ramsize`, extensions de 16 et 32 Ko).
//!
//! **Assemblage** : `exemple.asm` est assemblé par `sjasmplus
//! --raw=exemple.bin` et le binaire doit être **identique** aux octets de
//! `exemple.k7` (relus par `native::vg5000::read_k7`, somme vérifiée),
//! chargés en `$5000`.
//!
//! **Déroulement** (script Lua) : à 3 s de temps émulé, frappe de
//! `CLOAD"SPRITE"` et lecture de la cassette (le moteur est commandé par la
//! ROM) ; quand la somme de la zone chargée est celle du binaire, frappe de
//! `CALL 20672` ; dès que le Z80 atteint la boucle finale (interruptions
//! rétablies), 100 images d'attente (au moins 10 recopies possibles de
//! l'écran par la ROM, une toutes les 10 interruptions), puis contrôle : le
//! compteur de la ROM (`$4800`, incrémenté à chaque interruption) a avancé
//! d'au moins une unité par image (les interruptions tournent), le
//! bit 0 de `$47FB` est à 0, le processeur est dans la boucle ou dans la
//! routine d'interruption ; mémoire relue (comparée au binaire), capture et
//! sortie. Cas `recopie` : le bit 0 de `$47FB` est ensuite mis à 1 et la
//! capture, 30 images plus tard, doit **différer** du modèle (la ROM a
//! réécrit la page) : c'est la raison de la coupure.
//!
//! **Comparaison** : capture de 336×270 comparée **entièrement** (90 720
//! pixels) à l'écran attendu, calculé de deux façons qui doivent concorder :
//! modèle de l'EF9345 (`native::ef9345::Screen`, marge cyan) et peinture
//! directe de l'image éditée.
//!
//! Mode sonde (mise au point) : `VG5000_PROBE` = script Lua lancé tel quel,
//! `VG5000_BIOS` (`v11` ou `v10`), `VG5000_RAM` (`-ramsize`), `VG5000_CASS`
//! = cassette ; `VG5000_CASE` = préfixe des cas à exécuter.

use crate::alice::{
    case_bichrome, case_bichrome_odd, case_full_bichrome, case_full_quadrichrome,
    case_quadrichrome, compare, edge_positions,
};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::{
    VG5000_EXAMPLE_CODE, VG5000_EXAMPLE_LOOP, VG5000_EXAMPLE_START, Vg5000Example,
    vg5000_background, vg5000_example_binary, vg5000_example_source,
};
use sprite_formats::export::{ExportScope, VG5000_TAPE_NAME, alice_example_positions, run_export};
use sprite_formats::native::ef9345::{
    BLANK_CODE, COLUMNS, Charset, IMAGE_HEIGHT, IMAGE_WIDTH, SCREEN_ROWS, encode_frame,
};
use sprite_formats::native::vg5000::{ORG, k7_file, read_k7, screen as model_screen};
use sprite_hardware::ef9345::Sets;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::vg5000::{SPRITE_MAT, sets_of};
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Script Lua de pilotage (MAME 0.264). `@ORG@`, `@LEN@`, `@SUM@` : zone
/// chargée et somme attendue ; `@CALL@` : commande de lancement ;
/// `@LOOP@` : boucle finale ; `@DUMP@` : fichier de la mémoire relue ;
/// `@FORCE@` : 1 pour forcer ensuite la recopie de l'écran par la ROM.
const RUN_LUA: &str = r#"-- sprite-verify : cassette VG 5000.
S = S or { step = 0, f = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local function sum()
  local s = 0
  for a = @ORG@, @ORG@ + @LEN@ - 1 do s = (s + mem:read_u8(a)) % 65536 end
  return s
end
local function body()
  local t = manager.machine.time:as_double()
  S.f = S.f + 1
  if S.step == 0 and t >= 3.0 then
    manager.machine.natkeyboard.in_use = true
    manager.machine.natkeyboard:post('CLOAD"@NAME@"\r')
    for _, c in pairs(manager.machine.cassettes) do c:play() end
    S.step = 1
  elseif S.step == 1 and S.f % 25 == 0 and sum() == @SUM@ then
    S.step = 2; S.t = t
  elseif S.step == 2 and t >= S.t + 2.0 then
    print(string.format("chargé : t = %.1f s", t))
    manager.machine.natkeyboard:post('@CALL@\r')
    S.step = 3
  elseif S.step == 3 and cpu.state["PC"].value == @LOOP@ then
    S.step = 4; S.f0 = S.f; S.c = mem:read_u8(0x4800); S.irq = 0; S.t0 = t
  elseif S.step == 4 and S.f < S.f0 + 100 then
    local c = mem:read_u8(0x4800)
    S.irq = S.irq + (c - S.c) % 256; S.c = c
  elseif S.step == 4 then
    local pc = cpu.state["PC"].value
    local frames = S.irq
    print(string.format("fin : t = %.1f s, PC = %04X, boucle = %s, interruptions comptées = %d en %.2f s, 47FB = %02X",
      t, pc, tostring(pc == @LOOP@ or pc < 0x0200), frames, t - S.t0, mem:read_u8(0x47FB)))
    local f = io.open("@DUMP@", "wb")
    for a = @ORG@, @ORG@ + @LEN@ - 1 do f:write(string.char(mem:read_u8(a))) end
    f:close()
    manager.machine.video:snapshot()
    if @FORCE@ == 1 then
      mem:write_u8(0x47FB, 1)
      S.step = 5; S.f1 = S.f
    else
      manager.machine:exit()
    end
  elseif S.step == 5 and S.f >= S.f1 + 30 then
    print(string.format("recopie forcée : 47FB = %02X", mem:read_u8(0x47FB)))
    manager.machine.video:snapshot()
    manager.machine:exit()
  elseif t > 500 then
    print(string.format("délai dépassé à l'étape %d, PC = %04X", S.step, cpu.state["PC"].value))
    manager.machine.video:snapshot()
    manager.machine:exit()
  end
end
sub = emu.add_machine_frame_notifier(function()
  local ok, err = pcall(body)
  if not ok then print("ERREUR LUA : " .. tostring(err)); manager.machine:exit() end
end)
"#;

/// Répertoire des ROM (lues en place) : variable `VG5000_ROMPATH`, sinon
/// `~/Emulations/Retrobios/retrobios/bios/Philips/VG5000` ; il doit contenir
/// `vg5k.zip`.
pub(crate) fn rom_dir() -> Result<PathBuf, String> {
    let dir = match std::env::var("VG5000_ROMPATH") {
        Ok(p) => PathBuf::from(p),
        Err(_) => PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?)
            .join("Emulations/Retrobios/retrobios/bios/Philips/VG5000"),
    };
    if !dir.join("vg5k.zip").exists() {
        return Err(format!(
            "vg5k.zip introuvable dans {} (variable VG5000_ROMPATH)",
            dir.display()
        ));
    }
    Ok(dir)
}

/// Projet VG 5000 (`mode_id`) d'un sprite `size` (palette du mode : index =
/// code), pixels `paint(x, y)` (`None` = transparent) ; erreur s'il n'est
/// pas conforme.
pub(crate) fn project(
    mode_id: &str,
    size: Size,
    paint: impl Fn(i32, i32) -> Option<u32>,
) -> Result<Project, String> {
    let (_, mode) = find_mode("vg5000", mode_id).ok_or("profil vg5000 absent")?;
    let mut p = Project::new("VG5000", "vg5000", mode_id, default_palette(mode), size, 0)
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
    sets_of(&p.mode).ok_or_else(|| format!("mode {} : pas un mode du VG 5000", p.mode))
}

/// Table des caractères et frame de la première frame de `p`.
fn encode(p: &Project) -> Result<(Vec<u8>, Vec<u8>), String> {
    let (_, mode) = find_mode("vg5000", &p.mode).ok_or("profil vg5000 absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    let frame = &sprite.animations[0].frames[0];
    let cs =
        Charset::build(sets(p)?, Transparency::Mask, [(&cc, frame)]).map_err(|e| e.to_string())?;
    let data = encode_frame(&cs, &cc, frame, Transparency::Mask).map_err(|e| e.to_string())?;
    Ok((cs.table(), data))
}

fn example<'a>(s: Sets, positions: &'a [(u8, u8)], chars_len: usize) -> Vg5000Example<'a> {
    Vg5000Example {
        sets: s,
        chars: "x.vgc",
        frame: "x.vgf",
        chars_len,
        positions,
    }
}

/// Écran attendu (codes de couleur, 336×270) pour `positions`, calculé deux
/// fois (modèle de l'EF9345 et peinture directe) ; erreur si les deux
/// diffèrent.
fn expected(p: &Project, positions: &[(u8, u8)]) -> Result<Vec<u8>, String> {
    let s = sets(p)?;
    let (table, data) = encode(p)?;
    let bg = vg5000_background(&example(s, &[], 0));
    // Modèle : ce que fait le programme d'exemple.
    let mut screen = model_screen(s);
    screen.load_chars(&table).map_err(|e| e.to_string())?;
    let blank_b = s.b_bytes.first().copied().ok_or("aucun jeu")?;
    for row in 0..SCREEN_ROWS {
        let y = if row == 0 { 0 } else { 7 + row as u8 };
        for col in 0..COLUMNS {
            screen.krf(y, col as u8, [BLANK_CODE, blank_b, bg[(col + row) % 8]]);
        }
    }
    // Peinture directe : marge cyan, fond, puis pixels opaques du sprite.
    let (w, h) = (IMAGE_WIDTH as usize, IMAGE_HEIGHT as usize);
    let mut direct = vec![SPRITE_MAT & 7; w * h];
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

/// Assemble `exemple.asm` de `dir` (`sjasmplus --raw=exemple.bin`) et
/// vérifie que le binaire est celui de `exemple.k7` ; retourne ce binaire.
fn assemble(dir: &Path) -> Result<Vec<u8>, String> {
    let out = Command::new("sjasmplus")
        .args(["--nologo", "--raw=exemple.bin", "exemple.asm"])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }
    let bin = std::fs::read(dir.join("exemple.bin")).map_err(|e| e.to_string())?;
    let tape = read_k7(&std::fs::read(dir.join("exemple.k7")).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if tape.data != bin
        || tape.load != ORG
        || tape.name != VG5000_TAPE_NAME
        || tape.file_type != b'M'
    {
        return Err("exemple.k7 ne contient pas le binaire assemblé par sjasmplus".into());
    }
    if bin.get(..VG5000_EXAMPLE_CODE.len()) != Some(VG5000_EXAMPLE_CODE) {
        return Err("code de l'exemple différent de VG5000_EXAMPLE_CODE".into());
    }
    Ok(bin)
}

/// Positions `(colonne, rangée)` de la frame dans l'exemple.
type Positions = Vec<(u8, u8)>;

/// Exporte `p` par `vg5000-asm` dans `dir` et assemble ; retourne les
/// positions de l'exemple et le binaire.
fn build_export(dir: &Path, p: &Project) -> Result<(Positions, Vec<u8>), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let files = run_export(p, "vg5000-asm", &ExportScope::Project).map_err(|e| e.to_string())?;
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
    std::fs::write(dir.join("bords.vgc"), &table).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("bords.vgf"), &data).map_err(|e| e.to_string())?;
    let e = Vg5000Example {
        sets: sets(p)?,
        chars: "bords.vgc",
        frame: "bords.vgf",
        chars_len: table.len(),
        positions,
    };
    std::fs::write(dir.join("exemple.asm"), vg5000_example_source(&e))
        .map_err(|e| e.to_string())?;
    let bin = vg5000_example_binary(&e, &table, &data);
    let tape = k7_file(VG5000_TAPE_NAME, ORG, &bin).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("exemple.k7"), tape).map_err(|e| e.to_string())?;
    assemble(dir)
}

/// Machine émulée : ROM et RAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Machine {
    /// BASIC 1.1, 16 Ko.
    V11,
    /// BASIC 1.0 (`BAD_DUMP`), 16 Ko.
    V10,
    /// BASIC 1.1, extension de 16 Ko (32 Ko).
    V11x32,
    /// BASIC 1.1, extension de 32 Ko (48 Ko).
    V11x48,
    /// BASIC 1.0, extension de 32 Ko (48 Ko).
    V10x48,
}

impl Machine {
    pub(crate) fn args(self) -> &'static [&'static str] {
        match self {
            Self::V11 => &["-bios", "v11"],
            Self::V10 => &["-bios", "v10"],
            Self::V11x32 => &["-bios", "v11", "-ramsize", "32K"],
            Self::V11x48 => &["-bios", "v11", "-ramsize", "48K"],
            Self::V10x48 => &["-bios", "v10", "-ramsize", "48K"],
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::V11 => "vg5k BASIC 1.1, 16 Ko",
            Self::V10 => "vg5k BASIC 1.0, 16 Ko",
            Self::V11x32 => "vg5k BASIC 1.1, 32 Ko",
            Self::V11x48 => "vg5k BASIC 1.1, 48 Ko",
            Self::V10x48 => "vg5k BASIC 1.0, 48 Ko",
        }
    }
}

/// Lance `exemple.k7` de `dir` sur `machine` et compare à `screen` ;
/// `force` : recopie de l'écran forcée ensuite (la capture doit alors
/// différer). Retourne (succès, lignes du rapport).
fn run_tape(
    dir: &Path,
    roms: &Path,
    machine: Machine,
    screen: &[u8],
    bin: &[u8],
    force: bool,
) -> Result<(bool, Vec<String>), String> {
    let run = dir.join(format!("mame-{machine:?}").to_lowercase());
    // Exécution précédente éventuelle : à refaire (absence sans importance).
    let _ = std::fs::remove_dir_all(&run);
    std::fs::create_dir_all(&run).map_err(|e| e.to_string())?;
    let dump = std::path::absolute(run.join("memoire.bin")).map_err(|e| e.to_string())?;
    let sum = bin.iter().fold(0u32, |s, &b| (s + u32::from(b)) % 65536);
    let lua = RUN_LUA
        .replace("@NAME@", VG5000_TAPE_NAME)
        .replace("@CALL@", &format!("CALL {}", ORG + VG5000_EXAMPLE_START))
        .replace("@LOOP@", &(ORG + VG5000_EXAMPLE_LOOP).to_string())
        .replace("@ORG@", &ORG.to_string())
        .replace("@DUMP@", &dump.display().to_string())
        .replace("@LEN@", &bin.len().to_string())
        .replace("@SUM@", &sum.to_string())
        .replace("@FORCE@", if force { "1" } else { "0" });
    let start = std::time::Instant::now();
    let status = crate::dragon::launch(
        &run,
        roms,
        "vg5k",
        &lua,
        Some(&dir.join("exemple.k7")),
        machine.args(),
    )?;
    let text = std::fs::read_to_string(run.join("sortie.txt")).unwrap_or_default();
    let line = |prefix: &str| {
        text.lines()
            .find(|l| l.starts_with(prefix))
            .unwrap_or("absent")
            .to_owned()
    };
    let fin = line("fin");
    let loaded = std::fs::read(&dump).unwrap_or_default() == bin;
    let snap = run.join("snap/vg5k/0000.png");
    let (mismatches, first) = compare(&snap, screen).map_err(|e| format!("{e} ({status})"))?;
    let irq = fin
        .split("interruptions comptées = ")
        .nth(1)
        .and_then(|s| s.split(' ').next())
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    let mut lines = vec![format!(
        "  MAME {} : mémoire chargée {} ; capture ↔ modèle : {mismatches} pixel(s) différent(s) ({fin} ; {:.0} s)",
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
    // Au moins une interruption par image (MAME en compte environ trois : la
    // ligne reste active 100 µs, plus longtemps que la routine de la ROM).
    let looped = fin.contains("boucle = true") && fin.contains("47FB = 00") && irq >= 99;
    let mut ok = mismatches == 0 && loaded && looped;
    if force {
        let snap = run.join("snap/vg5k/0001.png");
        let (forced, _) = compare(&snap, screen).map_err(|e| format!("{e} ({status})"))?;
        let flag = line("recopie forcée");
        lines.push(format!(
            "  recopie de l'écran forcée (bit 0 de $47FB à 1) : {forced} pixel(s) différent(s) du modèle ({flag}) — attendu : page réécrite par la ROM"
        ));
        ok &= forced > 0 && flag.ends_with("47FB = 00");
    }
    Ok((ok, lines))
}

/// Un cas : identifiant, titre, projet, positions imposées, machines,
/// recopie forcée.
type Case = (
    String,
    String,
    Project,
    Option<Positions>,
    Vec<Machine>,
    bool,
);

fn cases() -> Result<Vec<Case>, String> {
    use Machine::{V10, V10x48, V11, V11x32, V11x48};
    let bichrome = project("sw-bichrome", Size::new(32, 20), case_bichrome)?;
    let quadrichrome = project("sw-quadrichrome", Size::new(12, 20), case_quadrichrome)?;
    let (be, qe) = (edge_positions(4, 2), edge_positions(3, 2));
    Ok(vec![
        (
            "bichrome-32".into(),
            "sw-bichrome : 32×20, paires (0,7) (1,6) (3,4) (2,5), motif et inverse, cellules unies et transparente".into(),
            bichrome.clone(),
            None,
            vec![V11, V10],
            false,
        ),
        (
            "bichrome-40".into(),
            "sw-bichrome : 40×30, diagonales, cellules transparentes".into(),
            project("sw-bichrome", Size::new(40, 30), case_bichrome_odd)?,
            None,
            vec![V11],
            false,
        ),
        (
            "quadrichrome-12".into(),
            "sw-quadrichrome : 12×20, 4 couleurs par cellule, cellule de 2 couleurs et transparente".into(),
            quadrichrome.clone(),
            None,
            vec![V11, V10],
            false,
        ),
        (
            "bichrome-bords".into(),
            format!("sw-bichrome : 32×20 aux cellules {be:?} (les deux dernières refusées)"),
            bichrome.clone(),
            Some(be),
            vec![V11],
            false,
        ),
        (
            "quadrichrome-bords".into(),
            format!("sw-quadrichrome : 12×20 aux cellules {qe:?} (les deux dernières refusées)"),
            quadrichrome,
            Some(qe),
            vec![V10],
            false,
        ),
        (
            "bichrome-plein".into(),
            "sw-bichrome : 320×240, 300 caractères (G'0, G'10, G'11 pleins) ; RAM étendue".into(),
            project("sw-bichrome", Size::new(320, 240), case_full_bichrome)?,
            None,
            vec![V11, V11x32, V11x48],
            false,
        ),
        (
            "quadrichrome-plein".into(),
            "sw-quadrichrome : 160×240, 400 caractères (Q4 à Q7 pleins) ; RAM étendue".into(),
            project("sw-quadrichrome", Size::new(160, 240), case_full_quadrichrome)?,
            None,
            vec![V11, V10x48],
            false,
        ),
        (
            "recopie".into(),
            "sw-bichrome : 32×20, puis recopie de l'écran par la ROM forcée (bit 0 de $47FB)".into(),
            bichrome,
            None,
            vec![V11],
            true,
        ),
    ])
}

/// Mode sonde : script Lua `VG5000_PROBE` lancé tel quel ; `VG5000_BIOS`
/// (`v11` par défaut, ou `v10`), `VG5000_RAM` (`-ramsize`), `VG5000_CASS`.
fn probe(roms: &Path, dir: &Path, lua_path: &str) -> Result<Outcome, String> {
    let lua = std::fs::read_to_string(lua_path).map_err(|e| e.to_string())?;
    let bios = std::env::var("VG5000_BIOS").unwrap_or_else(|_| "v11".into());
    let ram = std::env::var("VG5000_RAM").ok();
    let mut extra = vec!["-bios", bios.as_str()];
    if let Some(r) = ram.as_deref() {
        extra.extend(["-ramsize", r]);
    }
    let cass = std::env::var("VG5000_CASS").ok().map(PathBuf::from);
    let out = dir.join("sonde");
    let status = crate::dragon::launch(&out, roms, "vg5k", &lua, cass.as_deref(), &extra)?;
    let text = std::fs::read_to_string(out.join("sortie.txt")).unwrap_or_default();
    let mut details = vec![format!("sonde : {} ({status})", out.display())];
    details.extend(text.lines().map(str::to_owned));
    Ok(Outcome {
        name: "vg5000",
        ok: true,
        details,
    })
}

/// Cible `vg5000`.
pub fn run() -> Result<Outcome, String> {
    for tool in ["mame", "sjasmplus"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("vg5000")?;
    if let Ok(lua) = std::env::var("VG5000_PROBE") {
        return probe(&roms, &dir, &lua);
    }
    let only = std::env::var("VG5000_CASE").ok();
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, ROM lues en place dans {} ; CLOAD\"{VG5000_TAPE_NAME}\" puis CALL {}, cassette .k7",
        roms.display(),
        ORG + VG5000_EXAMPLE_START
    )];
    let mut ok = true;
    let mut runs = 0usize;
    for (tag, title, p, custom, machines, force) in cases()? {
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
            None => build_export(&d, &p)?,
        };
        let screen = expected(&p, &positions)?;
        let s = sets(&p)?;
        details.push(format!(
            "  positions {positions:?} ; {} octets chargés en ${ORG:04X} ; DOR = ${:02X}",
            bin.len(),
            s.dor
        ));
        for machine in machines {
            let (good, lines) = run_tape(&d, &roms, machine, &screen, &bin, force)?;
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
        name: "vg5000",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant_and_models_agree() {
        for (tag, _, p, custom, _, _) in cases().unwrap() {
            let s = sets(&p).unwrap();
            let size = p.sheets[0].sprites[0].size;
            let cell = s.kind.cell();
            let pos = custom.unwrap_or_else(|| {
                alice_example_positions(size.width / cell.width, size.height / cell.height)
            });
            let screen = expected(&p, &pos).unwrap();
            assert_eq!(screen.len(), (IMAGE_WIDTH * IMAGE_HEIGHT) as usize, "{tag}");
            let (table, data) = encode(&p).unwrap();
            let len = vg5000_example_binary(&example(s, &pos, table.len()), &table, &data).len();
            assert!(
                len <= usize::from(sprite_formats::native::vg5000::END - ORG),
                "{tag}"
            );
            let glyphs = (table.len() - 2) / 12;
            match tag.as_str() {
                "bichrome-plein" => assert_eq!(glyphs, 300),
                "quadrichrome-plein" => assert_eq!(glyphs, 400),
                "bichrome-32" => assert_eq!(glyphs, 4, "{tag}"),
                _ => {}
            }
        }
    }
}
