//! Vérification de l'export SmartBASIC du Coleco ADAM (`adam-smartbasic`,
//! ADR-080) dans **MAME** (pilote `adam`, sans fenêtre).
//!
//! SmartBASIC v1.0 (Coleco/LMI, 1983) n'est pas fourni par le dépôt : la
//! disquette `SmartBasic v1.0 (1983)(Coleco - LMI).dsk` est extraite de
//! l'archive TOSEC de l'utilisateur (variable `ADAM_TOSEC`, sinon
//! `~/Emulations/Coleco/Coleco_ColecoVision_ADAM_TOSEC_2012_04_23.zip`),
//! **elle seule**, dans un répertoire temporaire sous `target/verify/`,
//! supprimé à la fin de l'exécution (succès ou échec) ; son SHA-1 est
//! contrôlé. Les ROM de l'ADAM sont lues en place (comme la cible `adam`).
//!
//! `ADAM_SMARTBASIC_CASES=hw-sprite,g2` ne lance que ces cas (mise au
//! point ; le rapport le signale).
//!
//! Sonde : `ADAM_SMARTBASIC_PROBE=<texte>` démarre SmartBASIC (disquette en
//! lecteur 1, `ADAM_SMARTBASIC_FLOP2=<image>` en lecteur 2), tape le texte
//! (`~` : attente d'une seconde, `` ` `` : capture), attend
//! `ADAM_SMARTBASIC_AFTER` secondes émulées (10 par défaut), puis écrit
//! dans `target/verify/adam-smartbasic/sonde/` la capture, la mémoire vue
//! par le Z80 (`ram.bin`), la VRAM (`vram.bin`), le journal des écritures
//! sur le port de contrôle du VDP (`ctrl.log`) et les images de disquette
//! modifiées.

use crate::adam;
use crate::msx1_composite::{composed_screen, grid_project, test_project};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, Sprite, Transparency};
use sprite_formats::basic::adam as sb_adam;
use sprite_formats::export::{
    ExportOptions, ExportScope, composite_rom_layout, grid_rom_layout, run_export_with,
};
use sprite_formats::native::adam_dsk;
use sprite_formats::native::tms_graphic2::{Screen, encode_frame};
use sprite_formats::png_io::decode_png;
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::profiles::msx1::PALETTE;
use sprite_hardware::profiles::tms9918::segment_offset;
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Archive TOSEC de l'utilisateur (nom par défaut).
const TOSEC: &str = "Coleco_ColecoVision_ADAM_TOSEC_2012_04_23.zip";
/// Chemin de l'archive de SmartBASIC v1.0 dans l'archive TOSEC (crochets
/// protégés pour `unzip`, qui les lit comme des jokers).
const TOSEC_ENTRY: &str = "Coleco ColecoVision ADAM/Coleco ColecoVision ADAM - Applications - \\[DSK\\] (TOSEC-v2011-08-31_CM)/SmartBasic v1.0 (1983)(Coleco - LMI).zip";
/// Image de disquette de SmartBASIC v1.0 dans cette archive.
const DSK_NAME: &str = "SmartBasic v1.0 (1983)(Coleco - LMI).dsk";
/// SHA-1 attendu de l'image (160 Ko).
pub(crate) const DSK_SHA1: &str = "016b7544983bc1ccc26154729a52c6212b58e33c";

/// Copie temporaire de la disquette SmartBASIC, supprimée à la fin.
pub(crate) struct SmartBasic {
    /// Répertoire temporaire (supprimé par `Drop`).
    temp: PathBuf,
    /// Image extraite (lecture seule d'origine : chaque lancement en fait
    /// une copie).
    pub(crate) dsk: PathBuf,
}

impl Drop for SmartBasic {
    fn drop(&mut self) {
        // SmartBASIC ne doit pas survivre à l'exécution ; une erreur ici est
        // signalée sans interrompre.
        if let Err(e) = std::fs::remove_dir_all(&self.temp) {
            eprintln!(
                "adam-smartbasic : suppression de {} impossible : {e}",
                self.temp.display()
            );
        }
    }
}

/// Extrait la disquette SmartBASIC v1.0 (elle seule) de l'archive TOSEC
/// dans `dir/smartbasic-tmp` et contrôle son SHA-1.
pub(crate) fn prepare_smartbasic(dir: &Path) -> Result<SmartBasic, String> {
    let home = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?);
    let archive = std::env::var("ADAM_TOSEC")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home.join("Emulations/Coleco").join(TOSEC));
    if !archive.exists() {
        return Err(format!(
            "archive TOSEC introuvable : {} (variable ADAM_TOSEC)",
            archive.display()
        ));
    }
    let temp = std::path::absolute(dir.join("smartbasic-tmp")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
    let sb = SmartBasic {
        dsk: temp.join(DSK_NAME),
        temp,
    };
    let out = Command::new("unzip")
        .args(["-q", "-o", "-j", "-d"])
        .arg(&sb.temp)
        .arg(&archive)
        .arg(TOSEC_ENTRY)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "unzip (archive TOSEC) : {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let inner = sb.temp.join("SmartBasic v1.0 (1983)(Coleco - LMI).zip");
    let out = Command::new("unzip")
        .args(["-q", "-o", "-d"])
        .arg(&sb.temp)
        .arg(&inner)
        .arg(DSK_NAME)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "unzip (SmartBASIC) : {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let sum = sha1(&sb.dsk)?;
    if sum != DSK_SHA1 {
        return Err(format!(
            "disquette SmartBASIC de SHA-1 {sum} au lieu de {DSK_SHA1}"
        ));
    }
    Ok(sb)
}

/// SHA-1 d'un fichier (outil `sha1sum`).
fn sha1(path: &Path) -> Result<String, String> {
    let out = Command::new("sha1sum")
        .arg(path)
        .output()
        .map_err(|e| e.to_string())?;
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .map(str::to_owned)
        .ok_or_else(|| "sha1sum sans résultat".into())
}

/// Script Lua (MAME 0.264) : attend le démarrage de SmartBASIC, tape le
/// texte, attend, puis vide la mémoire, la VRAM et capture l'écran.
const RUN_LUA: &str = r#"-- sprite-verify : SmartBASIC du Coleco ADAM.
local out = os.getenv("SB_OUT")
local f = assert(io.open(os.getenv("SB_TXT"), "rb")); local text = f:read("*a"); f:close()
local boot = tonumber(os.getenv("SB_BOOT") or "25")
local after = tonumber(os.getenv("SB_AFTER") or "10")
local limit = tonumber(os.getenv("SB_LIMIT") or "3000")
local ckey = tonumber(os.getenv("SB_KEY") or "0.04")
local ccr = tonumber(os.getenv("SB_CR") or "0.4")
local mark = tonumber(os.getenv("SB_MARK") or "-1")
D = D or { step = 0, i = 1, wait = boot }
local kb = manager.machine.natkeyboard
local cpu = manager.machine.devices[":u1"]
local mem = cpu.spaces["program"]
local vram = manager.machine.devices[":tms9928a"].spaces["vram"]
local log = assert(io.open(out .. "/ctrl.log", "w"))
local function now() return manager.machine.time:as_double() end
wtap = cpu.spaces["io"]:install_write_tap(0x0000, 0xffff, "sbctl", function(offset, data, mask)
  local p = offset & 0xff
  if p >= 0xa0 and p <= 0xbf and p % 2 == 1 then
    log:write(string.format("%.6f W %02X %04X\n", now(), data & 0xff, cpu.state["PC"].value))
    -- Clignotement du curseur (R2 réécrit) : SmartBASIC attend une saisie.
    if (data & 0xff) == 0x82 then D.blink = now() end
  end
end)
rtap = cpu.spaces["io"]:install_read_tap(0x0000, 0xffff, "sbctr", function(offset, data, mask)
  local p = offset & 0xff
  if p >= 0xa0 and p <= 0xbf and p % 2 == 1 then log:write(string.format("%.6f R %04X\n", now(), cpu.state["PC"].value)) end
end)
local function dump()
  log:close()
  local o = assert(io.open(out .. "/ram.bin", "wb"))
  for a = 0, 0xFFFF do o:write(string.char(mem:read_u8(a))) end
  o:close()
  local v = assert(io.open(out .. "/vram.bin", "wb"))
  for a = 0, 0x3FFF do v:write(string.char(vram:read_u8(a))) end
  v:close()
  local t = assert(io.open(out .. "/temps.txt", "w"))
  t:write(string.format("%.2f %.2f %.2f\n", D.run or 0, D.seen or 0, now()))
  t:close()
  manager.machine.video:snapshot()
  manager.machine:exit()
end
sub = emu.add_machine_frame_notifier(function()
  local t = now()
  if t > limit then dump(); return end
  if D.step == 0 and t >= D.wait and not kb.is_posting then
    if D.i > #text then
      D.step = 1; D.wait = t + after; D.run = t; D.poll = t
    else
      local c = text:sub(D.i, D.i); D.i = D.i + 1
      if c == "~" then D.wait = t + 1
      elseif c == "`" then manager.machine.video:snapshot(); D.wait = t + 0.1
      elseif c == "\n" then kb:post("\r"); D.wait = t + ccr
      else kb:post(c); D.wait = t + ckey
      end
    end
  elseif D.step == 1 and mark >= 0 then
    if t >= D.poll then
      D.poll = t + 0.25
      if mem:read_u8(mark) == 77 then D.step = 2; D.seen = t; D.wait = t + 0.5 end
    end
  elseif D.step == 1 and t >= D.wait then dump()
  elseif D.step == 2 and t >= D.wait then dump()
  end
end)
"#;

/// Lance MAME (pilote `adam`) : `flop1` (et `flop2`) en lecteurs 1 et 2,
/// texte `text` tapé après `boot` secondes émulées ; sorties dans `out`.
pub(crate) fn launch(
    roms: &Path,
    out: &Path,
    flop1: &Path,
    flop2: Option<&Path>,
    text: &str,
    env: &[(&str, String)],
) -> Result<(), String> {
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(out.join(sub)).map_err(|e| e.to_string())?;
    }
    let out = std::path::absolute(out).map_err(|e| e.to_string())?;
    let lua = out.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let txt = out.join("saisie.txt");
    std::fs::write(&txt, text).map_err(|e| e.to_string())?;
    let mut cmd = Command::new("timeout");
    crate::headless(&mut cmd)
        .args([
            "-k",
            "5",
            "900",
            "mame",
            "adam",
            "-noreadconfig",
            "-rompath",
        ])
        .arg(roms)
        .arg("-cfg_directory")
        .arg(out.join("cfg"))
        .arg("-nvram_directory")
        .arg(out.join("nvram"))
        .arg("-snapshot_directory")
        .arg(out.join("snap"))
        .arg("-homepath")
        .arg(out.join("home"))
        .args([
            "-video",
            "none",
            "-sound",
            "none",
            "-skip_gameinfo",
            "-nothrottle",
        ])
        .arg("-flop1")
        .arg(flop1);
    if let Some(f2) = flop2 {
        cmd.arg("-flop2").arg(f2);
    }
    cmd.arg("-autoboot_script")
        .arg(&lua)
        .args(["-autoboot_delay", "0"])
        .env("SB_OUT", &out)
        .env("SB_TXT", &txt);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let log = std::fs::File::create(out.join("mame.log")).map_err(|e| e.to_string())?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    let status = cmd
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err))
        .status()
        .map_err(|e| e.to_string())?;
    if !out.join("ram.bin").exists() {
        return Err(format!("MAME n'a rien écrit ({status})"));
    }
    Ok(())
}

/// Répertoire des ROM de l'ADAM (lues en place).
fn adam_roms() -> Result<PathBuf, String> {
    let home = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?);
    let mut dirs: Vec<PathBuf> = std::env::var("ADAM_ROMPATH")
        .map(|p| vec![PathBuf::from(p)])
        .unwrap_or_default();
    dirs.extend([
        home.join("Emulations/Coleco"),
        home.join(".mame/roms"),
        home.join("mame/roms"),
    ]);
    let d = dirs
        .into_iter()
        .find(|d| d.join("adam.zip").exists())
        .ok_or("adam.zip introuvable (variable ADAM_ROMPATH)")?;
    std::path::absolute(d).map_err(|e| e.to_string())
}

/// Copie de travail de la disquette SmartBASIC (MAME y écrit).
fn work_copy(sb: &SmartBasic, to: &Path) -> Result<(), String> {
    std::fs::copy(&sb.dsk, to).map_err(|e| e.to_string())?;
    Ok(())
}

/// Exécute la vérification (ou la sonde).
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let dir = work_dir("adam-smartbasic")?;
    let roms = adam_roms()?;
    let sb = prepare_smartbasic(&dir)?;
    let mut details = vec![format!(
        "SmartBASIC v1.0 extrait de l'archive TOSEC (SHA-1 {DSK_SHA1}) dans un répertoire temporaire"
    )];
    if let Ok(probe) = std::env::var("ADAM_SMARTBASIC_PROBE") {
        let text = std::fs::read_to_string(&probe).map_err(|e| e.to_string())?;
        let out = dir.join("sonde");
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let flop1 = out.join("lecteur1.dsk");
        work_copy(&sb, &flop1)?;
        let flop2 = std::env::var("ADAM_SMARTBASIC_FLOP2").ok().map(|f| {
            let to = out.join("lecteur2.dsk");
            std::fs::copy(&f, &to).map(|_| to)
        });
        let flop2 = flop2.transpose().map_err(|e| e.to_string())?;
        let mut env = Vec::new();
        for (var, key) in [
            ("ADAM_SMARTBASIC_AFTER", "SB_AFTER"),
            ("ADAM_SMARTBASIC_BOOT", "SB_BOOT"),
            ("ADAM_SMARTBASIC_KEY", "SB_KEY"),
            ("ADAM_SMARTBASIC_CR", "SB_CR"),
        ] {
            if let Ok(v) = std::env::var(var) {
                env.push((key, v));
            }
        }
        launch(&roms, &out, &flop1, flop2.as_deref(), &text, &env)?;
        // Blocs EOS que SmartBASIC a modifiés sur sa disquette (programme
        // sauvé, répertoire) : extraits, puis la disquette est supprimée.
        let before = std::fs::read(&sb.dsk).map_err(|e| e.to_string())?;
        let after = std::fs::read(&flop1).map_err(|e| e.to_string())?;
        for b in 0..160 {
            let (x, y) = (
                adam_dsk::read_block(&before, b),
                adam_dsk::read_block(&after, b),
            );
            if x != y {
                std::fs::write(out.join(format!("bloc-{b:03}.bin")), y.unwrap_or_default())
                    .map_err(|e| e.to_string())?;
            }
        }
        std::fs::remove_file(&flop1).map_err(|e| e.to_string())?;
        details.push(format!("sonde : {}", out.display()));
        return Ok(Outcome {
            name: "adam-smartbasic",
            ok: true,
            details,
        });
    }
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    details.push(format!(
        "émulateur : MAME {version}, pilote adam, ROM lues en place dans {} ; SmartBASIC en lecteur 1 (D5), disquette exportée en lecteur 2 (D6)",
        roms.display()
    ));
    let mut ok = true;
    // ADAM_SMARTBASIC_CASES=tag,tag : sous-ensemble des cas (mise au point).
    let only = std::env::var("ADAM_SMARTBASIC_CASES").ok();
    for case in cases()? {
        if let Some(only) = &only
            && !only.split(',').any(|t| t == case.tag)
        {
            continue;
        }
        details.push(format!("— {} —", case.title));
        let (good, lines) = run_case(&dir, &roms, &sb, &case)?;
        ok &= good;
        details.extend(lines);
    }
    drop(sb);
    if let Some(only) = &only {
        details.push(format!("cas limités à : {only}"));
    }
    details.push("copie temporaire de SmartBASIC supprimée".into());
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "adam-smartbasic",
        ok,
        details,
    })
}

/// Un appel de la vérification : ce que les lignes ajoutées font.
#[derive(Debug, Clone, Copy)]
enum Op {
    /// Sprites matériels : `H`, `S`, `F`, `X`, `Y`, puis *afficher*.
    Show {
        h: i32,
        s: i32,
        f: i32,
        x: i32,
        y: i32,
    },
    /// Graphic II : `S`, `F`, `C`, `L`, `T`, puis *afficher*.
    Draw {
        s: i32,
        f: i32,
        c: i32,
        l: i32,
        t: i32,
    },
    /// Graphic II : `T`, puis *restaurer*.
    Restore { t: i32 },
}

/// Cas de vérification.
struct Case {
    /// Titre du rapport.
    title: String,
    /// Répertoire.
    tag: &'static str,
    /// Projet exporté.
    project: Project,
    /// Options d'export.
    options: Vec<(&'static str, String)>,
    /// Appels ajoutés au programme.
    ops: Vec<Op>,
    /// Écran attendu : code (1–15) de chaque pixel de l'écran actif.
    expected: Vec<u8>,
    /// Chargement du programme.
    load: Load,
}

/// Chargement du programme dans SmartBASIC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    /// Tapé au clavier.
    Typed,
    /// Disquette de test (programme exporté et lignes de test).
    Disk,
    /// Disquette exportée telle quelle (exemple).
    Exported,
}

/// Couleur de fond (R7 = `$01` de `HGR2`) et des pixels effacés par `HGR2`.
const BLACK: u8 = 1;
/// Taille de la capture native de MAME et position de l'écran actif.
const CAPTURE: (u32, u32) = (280, 216);
const ACTIVE: (u32, u32) = (12, 12);
/// Premier numéro des lignes ajoutées.
const TEST_LINE: u32 = 62000;

/// Numéros des lignes *afficher*, *restaurer* et `END` du programme
/// exporté (sans exemple), lus dans son texte.
fn program_lines(text: &str) -> Result<(u32, Option<u32>, Option<u32>), String> {
    let mut gosubs = Vec::new();
    let mut end = None;
    for line in text.lines() {
        let (n, rest) = line.split_once(' ').ok_or("ligne sans numéro")?;
        let n: u32 = n.parse().map_err(|_| format!("numéro « {n} »"))?;
        // REM d'en-tête : « … :GOSUB n » (afficher, puis restaurer).
        if rest.starts_with("REM")
            && let Some((_, g)) = rest.rsplit_once("GOSUB ")
        {
            gosubs.push(g.trim().parse::<u32>().map_err(|e| e.to_string())?);
        }
        if rest == "END" && end.is_none() {
            end = Some(n);
        }
    }
    let show = *gosubs.first().ok_or("ligne afficher introuvable")?;
    Ok((show, gosubs.get(1).copied(), end))
}

/// Lignes ajoutées : `END` remplacé par un saut, appels, `FRE(0)` et témoin
/// dans les octets libres de la routine, puis boucle.
fn test_lines(end: u32, show: u32, restore: Option<u32>, ops: &[Op]) -> String {
    let spare = sb_adam::SPARE;
    let mut out = format!("{end} GOTO {TEST_LINE}\n");
    let mut n = TEST_LINE;
    for op in ops {
        let text = match *op {
            Op::Show { h, s, f, x, y } => format!("H={h}:S={s}:F={f}:X={x}:Y={y}:GOSUB {show}"),
            Op::Draw { s, f, c, l, t } => format!("S={s}:F={f}:C={c}:L={l}:T={t}:GOSUB {show}"),
            Op::Restore { t } => format!("T={t}:GOSUB {}", restore.unwrap_or(show)),
        };
        out.push_str(&format!("{n} {text}\n"));
        n += 1;
    }
    out.push_str(&format!(
        "{n} M9=FRE(0):POKE {},M9-256*INT(M9/256):POKE {},INT(M9/256):POKE {spare},77\n",
        spare + 1,
        spare + 2
    ));
    out.push_str(&format!("{} GOTO {}\n", n + 1, n + 1));
    out
}

/// Exporte, lance SmartBASIC, charge (ou tape) le programme, ajoute les
/// lignes de vérification, l'exécute et compare la capture au modèle.
fn run_case(
    dir: &Path,
    roms: &Path,
    sb: &SmartBasic,
    case: &Case,
) -> Result<(bool, Vec<String>), String> {
    let out = dir.join(case.tag);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let report = sprite_hardware::validate::validate_project(&case.project);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    let mut options = ExportOptions::default();
    for (k, v) in &case.options {
        options.0.insert((*k).to_owned(), v.clone());
    }
    let files = run_export_with(
        &case.project,
        "adam-smartbasic",
        &ExportScope::Project,
        &options,
    )
    .map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(out.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    let bas = files
        .iter()
        .find(|f| f.name.ends_with(".bas"))
        .ok_or("pas de .bas")?;
    let dsk = files
        .iter()
        .find(|f| f.name.ends_with(".dsk"))
        .ok_or("pas de .dsk")?;
    let text = String::from_utf8_lossy(&bas.bytes).into_owned();
    let entries = adam_dsk::list(&dsk.bytes).map_err(|e| e.to_string())?;
    let file = entries.first().ok_or("disquette vide")?;
    let stored = adam_dsk::read_file(&dsk.bytes, &file.name, b'A').map_err(|e| e.to_string())?;
    let mut lines = vec![format!(
        "  {} : {} lignes, {} octets ; disquette : fichier {} (type A, {} octets, identique au .bas aux fins de ligne près : {})",
        bas.name,
        text.lines().count(),
        text.len(),
        file.name,
        file.len,
        stored == text.replace('\n', "\r").into_bytes()
    )];
    let (show, restore, end) = program_lines(&text)?;
    let tests = match (case.load, end) {
        (Load::Exported, _) => String::new(),
        (_, Some(end)) => test_lines(end, show, restore, &case.ops),
        (_, None) => return Err("END introuvable (programme sans exemple attendu)".into()),
    };
    // Programme complété : END remplacé par un saut vers les lignes de test
    // (une ligne retapée remplace l'ancienne, comme dans SmartBASIC).
    let completed = {
        let mut lines: Vec<String> = Vec::new();
        let replaced: Vec<(String, String)> = tests
            .lines()
            .filter_map(|l| l.split_once(' ').map(|(n, r)| (n.to_owned(), r.to_owned())))
            .collect();
        for l in text.lines() {
            let n = l.split_once(' ').map_or("", |(n, _)| n);
            if !replaced.iter().any(|(m, _)| m == n) {
                lines.push(l.to_owned());
            }
        }
        lines.extend(replaced.iter().map(|(n, r)| format!("{n} {r}")));
        lines.sort_by_key(|l| {
            l.split_once(' ')
                .map_or(0, |(n, _)| n.parse::<u32>().unwrap_or(0))
        });
        lines.join("\n") + "\n"
    };
    let (typed, disk) = match case.load {
        // Saisie au clavier du texte exporté puis des lignes de test.
        Load::Typed => (format!("{text}{tests}RUN\n"), dsk.bytes.clone()),
        // Disquette de test : le programme exporté complété, chargé et lancé
        // par RUN (une saisie juste après LOAD perd des touches).
        Load::Disk => {
            let disk = adam_dsk::build(
                &file.name,
                &[adam_dsk::EosFile {
                    name: file.name.clone(),
                    kind: b'A',
                    bytes: completed.replace('\n', "\r").into_bytes(),
                }],
            )
            .map_err(|e| e.to_string())?;
            (format!("RUN {},D6\n", file.name), disk)
        }
        // Disquette exportée telle quelle : son exemple tourne puis attend
        // une touche (GET).
        Load::Exported => (format!("RUN {},D6\n", file.name), dsk.bytes.clone()),
    };
    let flop1 = out.join("lecteur1.dsk");
    work_copy(sb, &flop1)?;
    let flop2 = out.join("lecteur2.dsk");
    std::fs::write(&flop2, &disk).map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("programme-teste.bas"),
        if case.load == Load::Typed {
            format!("{text}{tests}")
        } else {
            completed.clone()
        },
    )
    .map_err(|e| e.to_string())?;
    let run = launch(
        roms,
        &out,
        &flop1,
        Some(&flop2),
        &typed,
        &[
            (
                "SB_MARK",
                if case.load == Load::Exported {
                    "-1".into()
                } else {
                    sb_adam::SPARE.to_string()
                },
            ),
            ("SB_LIMIT", "1500".into()),
            ("SB_AFTER", "90".into()),
            ("SB_KEY", "0.04".into()),
            // Une ligne tapée trop tôt après la précédente perd son premier
            // caractère (relevé : « 280 … » devenu « 80 … ») : 1,5 s.
            ("SB_CR", "1.5".into()),
        ],
    );
    // La disquette SmartBASIC ne doit pas rester, même en cas d'échec.
    std::fs::remove_file(&flop1).map_err(|e| e.to_string())?;
    run?;
    let ram = std::fs::read(out.join("ram.bin")).map_err(|e| e.to_string())?;
    // La mémoire vue par le Z80 contient SmartBASIC : relue ici, jamais
    // gardée (seule la sonde la conserve, à la demande).
    std::fs::remove_file(out.join("ram.bin")).map_err(|e| e.to_string())?;
    let times = std::fs::read_to_string(out.join("temps.txt")).unwrap_or_default();
    let seen = ram.get(usize::from(sb_adam::SPARE)) == Some(&77);
    let fre = ram
        .get(usize::from(sb_adam::SPARE) + 1..usize::from(sb_adam::SPARE) + 3)
        .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    lines.push(format!(
        "  {} ; témoin {}{} ; temps émulé (saisie finie, témoin, fin) : {}",
        match case.load {
            Load::Typed => "programme exporté tapé au clavier (natkeyboard), lignes de test ajoutées",
            Load::Disk => "programme exporté complété des lignes de test, RUN NOM,D6 depuis une disquette EOS",
            Load::Exported => "disquette exportée telle quelle, RUN NOM,D6 : exemple, capture 90 s après",
        },
        match (case.load, seen) {
            (Load::Exported, _) => "sans objet",
            (_, true) => "atteint",
            (_, false) => "NON atteint",
        },
        if seen {
            format!(" ; FRE(0) après l'initialisation et les appels : {fre} octets")
        } else {
            String::new()
        },
        times.trim()
    ));
    // Mémoire : 25 944 − FRE(0) mesuré contre l'estimation de l'export
    // (sans sa marge) appliquée au programme complété des lignes de test.
    let mut memory_ok = true;
    if seen {
        let manifest = files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
            .unwrap_or_default();
        let number_after = |key: &str| -> Result<usize, String> {
            let rest = manifest
                .split(key)
                .nth(1)
                .ok_or(format!("« {key} » absent du manifeste"))?;
            rest.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .map_err(|e| format!("{key} : {e}"))
        };
        let reserved = number_after("zone réservée ")?;
        let variables = number_after("variables ")?;
        let program: usize = completed
            .lines()
            .map(|l| sb_adam::stored_size(l.split_once(' ').map_or("", |(_, r)| r)))
            .sum();
        // M9 : seule variable ajoutée par les lignes de test.
        let estimate = program + reserved + variables + 10;
        let measured = sb_adam::FREE_BYTES.saturating_sub(usize::from(fre));
        memory_ok = measured <= estimate;
        lines.push(format!(
            "  mémoire : utilisée {measured} octets (25 944 − FRE(0)) ; estimation de l'export sans marge {estimate} (programme complété {program}, zone réservée {reserved}, variables {variables} + 10) : {}",
            if memory_ok { "majorant correct" } else { "ESTIMATION TROP FAIBLE" }
        ));
    }
    let cap = out.join("snap/adam/0000.png");
    let img = decode_png(&std::fs::read(&cap).map_err(|e| format!("capture MAME absente ({e})"))?)
        .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != CAPTURE {
        return Err(format!(
            "capture MAME de {}×{} au lieu de {}×{}",
            img.size.width, img.size.height, CAPTURE.0, CAPTURE.1
        ));
    }
    let mut mismatches = 0usize;
    let mut first = None;
    for y in 0..CAPTURE.1 {
        for x in 0..CAPTURE.0 {
            let inside =
                (ACTIVE.0..ACTIVE.0 + 256).contains(&x) && (ACTIVE.1..ACTIVE.1 + 192).contains(&y);
            let want = if inside {
                case.expected[((y - ACTIVE.1) * 256 + x - ACTIVE.0) as usize]
            } else {
                BLACK
            };
            let rgb = PALETTE[usize::from(want)].rgb;
            let got = img.get(x, y).map(|c| (c.r, c.g, c.b));
            if got != Some((rgb.r, rgb.g, rgb.b)) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    lines.push(format!(
        "  capture {}×{} ↔ modèle (bordure comprise) : {mismatches} pixel(s) différent(s)",
        CAPTURE.0, CAPTURE.1
    ));
    if let Some(f) = first {
        lines.push(format!(
            "  premier écart (x, y de la capture, code attendu, RGB capturé) : {f:?}"
        ));
    }
    Ok((
        (seen || case.load == Load::Exported) && memory_ok && mismatches == 0,
        lines,
    ))
}

/// Projet `coleco-adam` Graphic II de trois sprites : 24×16 en deux frames
/// (la seconde retournée), 8×56 (franchit la ligne 64), bloc opaque 64×32
/// rayé servant de fond.
fn g2_project() -> Result<Project, String> {
    let mut p = adam::g2_project("coleco-adam", Size::new(24, 16), adam::g2_wide)?;
    p.name = "verif-sb-g2".into();
    let paint = |f: &mut sprite_core::Frame, size: Size, k: &dyn Fn(i32, i32) -> Option<u32>| {
        for pt in size.rect().points() {
            // Palette imposée : index = code − 1 ; booléen rendu sans intérêt.
            let _ = match k(pt.x, pt.y) {
                Some(code) => f.paint(pt, Ink::Color(code - 1), Transparency::Mask),
                None => f.paint(pt, Ink::Erase, Transparency::Mask),
            };
        }
    };
    // Frame 1 du sprite 0 : image retournée horizontalement.
    let mut second = p.sheets[0].sprites[0].animations[0].frames[0].clone();
    paint(&mut second, Size::new(24, 16), &|x, y| {
        adam::g2_wide(23 - x, y)
    });
    p.sheets[0].sprites[0].animations[0].frames.push(second);
    for (name, size, k) in [
        (
            "haut",
            Size::new(8, 56),
            &adam::g2_tall as &dyn Fn(i32, i32) -> Option<u32>,
        ),
        ("fond", Size::new(64, 32), &|x: i32, y: i32| {
            Some(if (x / 2 + y) % 4 < 2 { 4 } else { 14 })
        }),
    ] {
        let mut s = Sprite::new(name, size, 0).map_err(|e| e.to_string())?;
        s.id = p.next_sprite_id();
        paint(&mut s.animations[0].frames[0], size, k);
        p.sheets[0].sprites.push(s);
    }
    Ok(p)
}

/// Écran Graphic II attendu après `ops` sur l'écran effacé par `HGR2`
/// (motifs 0, couleurs `$11`) : mêmes contrôles et mêmes tampons que le
/// programme.
fn g2_expected(p: &Project, ops: &[Op], slots: usize) -> Result<Vec<u8>, String> {
    let (_, mode) = find_mode(&p.machine, &p.mode).ok_or("profil absent")?;
    let mut data = Vec::new();
    for s in &p.sheets[0].sprites {
        let ctx = ColorContext::for_sprite(mode, p, s);
        let frames = s.animations[0]
            .frames
            .iter()
            .map(|f| encode_frame(&ctx, f).map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        data.push((s.size.width / 8, s.size.height, frames));
    }
    let mut screen = Screen::filled([0, 0], 0x11, BLACK);
    // Tampon : octets (motif, couleur) des segments couverts, comme la
    // routine (qui ne sauve que le rectangle du sprite).
    let mut saved: Vec<Option<Vec<(usize, u8, u8)>>> = vec![None; slots];
    for op in ops {
        match *op {
            Op::Draw { s, f, c, l, t } => {
                let Some((cols, h, frames)) = usize::try_from(s).ok().and_then(|s| data.get(s))
                else {
                    continue;
                };
                let Some(frame) = usize::try_from(f).ok().and_then(|f| frames.get(f)) else {
                    continue;
                };
                if c < 0 || l < 0 || c as u32 + cols > 32 || l as u32 + h > 192 {
                    continue;
                }
                if let Some(slot) = usize::try_from(t).ok().and_then(|t| saved.get_mut(t)) {
                    let mut bytes = Vec::new();
                    for y in l as u32..l as u32 + h {
                        for x in c as u32..c as u32 + cols {
                            let o = segment_offset(x, y);
                            bytes.push((o, screen.patterns[o], screen.colours[o]));
                        }
                    }
                    *slot = Some(bytes);
                }
                screen.draw(frame, *cols, *h, c as u32, l as u32);
            }
            Op::Restore { t } => {
                if let Some(slot) = usize::try_from(t).ok().and_then(|t| saved.get_mut(t))
                    && let Some(bytes) = slot.take()
                {
                    for (o, pat, col) in bytes {
                        screen.patterns[o] = pat;
                        screen.colours[o] = col;
                    }
                }
            }
            Op::Show { .. } => {}
        }
    }
    let mut out = vec![0u8; 256 * 192];
    for y in 0..192 {
        for x in 0..256 {
            out[(y * 256 + x) as usize] = screen.code_at(x, y);
        }
    }
    Ok(out)
}

/// Projet Graphic II d'un sprite 16×16 de `frames` frames (frame k : motif
/// décalé de k), pour le plus long programme accepté.
fn g2_frames_project(frames: usize) -> Result<Project, String> {
    let mut p = adam::g2_project("coleco-adam", Size::new(16, 16), |x, y| {
        Some(if (x + y) % 3 == 0 { 9 } else { 2 })
    })?;
    p.name = "verif-sb-max".into();
    let base = p.sheets[0].sprites[0].animations[0].frames[0].clone();
    for k in 1..frames {
        let mut f = base.clone();
        for pt in Size::new(16, 16).rect().points() {
            let code = if (pt.x + pt.y + k as i32) % 3 == 0 {
                9
            } else {
                2
            };
            let _ = f.paint(pt, Ink::Color(code - 1), Transparency::Mask);
        }
        p.sheets[0].sprites[0].animations[0].frames.push(f);
    }
    Ok(p)
}

/// Options du plus long programme.
fn largest_options() -> Vec<(&'static str, String)> {
    vec![("exemple", "non".into()), ("fonds", "0".into())]
}

/// Plus long programme Graphic II accepté (frames ajoutées jusqu'au refus) ;
/// rend le projet et son nombre de frames.
fn largest_project() -> Result<(Project, usize), String> {
    let mut best = None;
    for frames in (8..200).step_by(2) {
        let p = g2_frames_project(frames)?;
        let mut options = ExportOptions::default();
        for (k, v) in largest_options() {
            options.0.insert(k.to_owned(), v);
        }
        match run_export_with(&p, "adam-smartbasic", &ExportScope::Project, &options) {
            Ok(_) => best = Some((p, frames)),
            Err(_) => break,
        }
    }
    best.ok_or_else(|| "aucun programme accepté".into())
}

/// Les cas : sprites matériels simples (tapé au clavier et chargé), plans
/// superposés, grille × couches, Graphic II masqué avec tampons, plus long
/// programme accepté.
fn cases() -> Result<Vec<Case>, String> {
    let mut out = Vec::new();
    let no_example = || vec![("exemple", "non".to_owned())];

    // Sprites matériels simples : positions de coleco-rom.
    let p = adam::simple_project()?;
    let positions: Vec<(u8, u8)> = (0..p.sprites().count())
        .map(|i| (8 + (i % 4) as u8 * 24, 8 + (i / 4) as u8 * 24))
        .collect();
    let expected = codes(&composed_screen(&p, &positions, u32::from(BLACK))?.0);
    let mut ops: Vec<Op> = positions
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| Op::Show {
            h: i as i32,
            s: i as i32,
            f: 0,
            x: i32::from(x),
            y: i32::from(y),
        })
        .collect();
    // Appels sans effet visible : objet caché (Y ≥ 192), sprite et frame
    // inexistants.
    ops.push(Op::Show {
        h: 10,
        s: 0,
        f: 0,
        x: 100,
        y: 200,
    });
    ops.push(Op::Show {
        h: 11,
        s: 9,
        f: 0,
        x: 100,
        y: 100,
    });
    ops.push(Op::Show {
        h: 12,
        s: 0,
        f: 3,
        x: 100,
        y: 100,
    });
    for load in [Load::Disk, Load::Typed] {
        out.push(Case {
            title: format!(
                "hw-sprite, cinq sprites 16×16 (4 par ligne) et trois appels sans effet, {}",
                if load == Load::Typed {
                    "programme tapé au clavier"
                } else {
                    "disquette"
                }
            ),
            tag: if load == Load::Typed {
                "hw-sprite-tape"
            } else {
                "hw-sprite"
            },
            project: p.clone(),
            options: no_example(),
            ops: ops.clone(),
            expected: expected.clone(),
            load,
        });
    }
    // Disquette exportée telle quelle : exemple (sprite 0 au centre).
    let side = 16u8;
    let centre = [
        ((256 - u32::from(side)) / 2) as u8,
        ((192 - u32::from(side)) / 2) as u8,
    ];
    out.push(Case {
        title: "hw-sprite, disquette exportée telle quelle (RUN), exemple : sprite 0 au centre"
            .into(),
        tag: "hw-exemple",
        expected: codes(&composed_screen(&p, &[(centre[0], centre[1])], u32::from(BLACK))?.0),
        project: p,
        options: Vec::new(),
        ops: Vec::new(),
        load: Load::Exported,
    });

    // Plans superposés (projet MSX1 converti).
    let p = to_adam(&test_project(16, [2, 1])?)?;
    let planes: Vec<usize> = p
        .sprites()
        .map(|(_, s)| s.layers.as_ref().map_or(1, sprite_core::LayerStack::len))
        .collect();
    let layout = composite_rom_layout(&planes, 16, 4);
    let expected = codes(&composed_screen(&p, &layout, u32::from(BLACK))?.0);
    let mut h = 0;
    let ops = layout
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            let op = Op::Show {
                h,
                s: i as i32,
                f: 0,
                x: i32::from(x),
                y: i32::from(y),
            };
            h += planes[i] as i32;
            op
        })
        .collect();
    out.push(Case {
        title: format!("hw-composite, plans superposés {planes:?} en {layout:?}"),
        tag: "hw-composite",
        project: p,
        options: no_example(),
        ops,
        expected,
        load: Load::Disk,
    });

    // Grille × couches.
    let p = to_adam(&grid_project()?)?;
    let (_, mode) = find_mode("coleco-adam", "hw-composite").ok_or("profil absent")?;
    let objects: Vec<(u32, Vec<usize>, usize)> = p
        .sprites()
        .map(|(_, s)| {
            (
                s.size.width,
                sprite_hardware::compose::channels_per_row(mode, s),
                sprite_hardware::compose::channels(mode, s),
            )
        })
        .collect();
    let layout = grid_rom_layout(&objects, 4);
    let expected = codes(&composed_screen(&p, &layout, u32::from(BLACK))?.0);
    let mut h = 0;
    let ops = layout
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| {
            let op = Op::Show {
                h,
                s: i as i32,
                f: 0,
                x: i32::from(x),
                y: i32::from(y),
            };
            h += objects[i].2 as i32;
            op
        })
        .collect();
    let counts: Vec<usize> = objects.iter().map(|o| o.2).collect();
    out.push(Case {
        title: format!(
            "hw-composite, grille × couches (carré 32×32, bande 64×16, zones 3 plans), sprites matériels {counts:?} en {layout:?}"
        ),
        tag: "hw-grid",
        project: p,
        options: no_example(),
        ops,
        expected,
        load: Load::Disk,
    });

    // Graphic II : fond opaque, sprites masqués, tampons, appels ignorés.
    let p = g2_project()?;
    let ops = vec![
        Op::Draw {
            s: 2,
            f: 0,
            c: 2,
            l: 8,
            t: -1,
        },
        Op::Draw {
            s: 0,
            f: 0,
            c: 3,
            l: 13,
            t: 0,
        },
        Op::Draw {
            s: 1,
            f: 0,
            c: 20,
            l: 60,
            t: 1,
        },
        Op::Draw {
            s: 0,
            f: 1,
            c: 12,
            l: 100,
            t: 2,
        },
        Op::Draw {
            s: 0,
            f: 1,
            c: 5,
            l: 30,
            t: -1,
        },
        Op::Restore { t: 1 },
        Op::Restore { t: 1 },
        Op::Draw {
            s: 1,
            f: 0,
            c: 26,
            l: 61,
            t: 1,
        },
        Op::Draw {
            s: 0,
            f: 0,
            c: 30,
            l: 0,
            t: -1,
        },
        Op::Draw {
            s: 0,
            f: 2,
            c: 0,
            l: 0,
            t: -1,
        },
        Op::Draw {
            s: 3,
            f: 0,
            c: 0,
            l: 0,
            t: -1,
        },
        Op::Draw {
            s: 1,
            f: 0,
            c: 0,
            l: 140,
            t: -1,
        },
        Op::Restore { t: 2 },
        Op::Restore { t: 0 },
    ];
    let expected = g2_expected(&p, &ops, 3)?;
    out.push(Case {
        title: "sw-graphic2 : fond opaque 64×32, sprites 24×16 (2 frames) et 8×56 masqués, 3 tampons, restaurations (dont une répétée), 4 appels ignorés".into(),
        tag: "g2",
        project: p,
        options: vec![("exemple", "non".into()), ("fonds", "3".into())],
        ops,
        expected,
        load: Load::Disk,
    });

    // Disquette exportée telle quelle, exemple Graphic II (tampon 0 :
    // chaque frame est effacée avant la suivante ; la dernière image est la
    // frame 0 au centre).
    let p = g2_project()?;
    let s0 = &p.sheets[0].sprites[0];
    let (c, l) = ((32 - s0.size.width / 8) / 2, (192 - s0.size.height) / 2);
    let expected = g2_expected(
        &p,
        &[Op::Draw {
            s: 0,
            f: 0,
            c: c as i32,
            l: l as i32,
            t: 0,
        }],
        1,
    )?;
    out.push(Case {
        title: "sw-graphic2, disquette exportée telle quelle (RUN), exemple : frames du sprite 0 au centre, fond restauré entre deux frames".into(),
        tag: "g2-exemple",
        project: p,
        options: Vec::new(),
        ops: Vec::new(),
        expected,
        load: Load::Exported,
    });

    // Programme du manuel utilisateur : examples/c64-multicolore.rsprite
    // converti en Graphic II avec réparation (comme `sprite-cli convert
    // --repair`), disquette exportée telle quelle avec les options par
    // défaut : le sprite au centre, colonne 15, ligne 85.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/c64-multicolore.rsprite");
    let c64 = sprite_formats::load_project(&path).map_err(|e| e.to_string())?;
    let p = convert_project(
        &c64,
        "coleco-adam",
        "sw-graphic2",
        ConversionOptions {
            repair_blocks: true,
        },
    )
    .map_err(|e| e.to_string())?
    .project;
    let expected = g2_expected(
        &p,
        &[Op::Draw {
            s: 0,
            f: 0,
            c: 15,
            l: 85,
            t: 0,
        }],
        1,
    )?;
    out.push(Case {
        title: "manuel utilisateur : examples/c64-multicolore.rsprite converti en Graphic II (réparé), disquette exportée telle quelle, options par défaut".into(),
        tag: "manuel",
        project: p,
        options: Vec::new(),
        ops: Vec::new(),
        expected,
        load: Load::Exported,
    });

    // Plus long programme accepté.
    let (p, frames) = largest_project()?;
    let ops = vec![
        Op::Draw {
            s: 0,
            f: frames as i32 - 1,
            c: 10,
            l: 80,
            t: -1,
        },
        Op::Draw {
            s: 0,
            f: 0,
            c: 20,
            l: 81,
            t: -1,
        },
    ];
    let expected = g2_expected(&p, &ops, 0)?;
    out.push(Case {
        title: format!(
            "plus long programme accepté : sprite Graphic II 16×16 de {frames} frames (fonds=0, exemple=non), première et dernière frames affichées"
        ),
        tag: "max",
        project: p,
        options: largest_options(),
        ops,
        expected,
        load: Load::Disk,
    });
    Ok(out)
}

/// Projet MSX1 converti vers l'ADAM (même VDP : conversion sans perte).
fn to_adam(p: &Project) -> Result<Project, String> {
    let c = convert_project(p, "coleco-adam", &p.mode, ConversionOptions::default())
        .map_err(|e| e.to_string())?;
    Ok(c.project)
}

/// Écran des codes TMS d'un `composed_screen`.
fn codes(screen: &[u32]) -> Vec<u8> {
    screen.iter().map(|&c| c as u8).collect()
}
